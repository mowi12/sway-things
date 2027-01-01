// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The printers of the Printers page: a line per print queue with its state, the default badge
//! and its ink or toner, live from CUPS; a click opens its details ([`details`]) with its jobs and
//! everything that can be done with it; _Add Printer…_ picks a driverless printer.
//!
//! While the page is on screen it asks CUPS every [`POLL`] whether anything changed, through a
//! subscription to CUPS's events ([`Watch`]), and reads a new snapshot only when something did;
//! where CUPS refuses the subscription, it reads one every time. It reads one at once when it
//! comes on screen and after each action, and updates its rows (and the open details) in place.
//! The subscription is cancelled when the page goes off screen. Changes
//! that need an administrator go to CUPS as the user, then to cups-pk-helper (polkit); when
//! neither may, the error says what to install or which group to join.
//!
//! Printer names, models, locations, job titles and owners come from printers and other users:
//! they are only ever set as plain label text.

mod actions;
mod defaults;
mod details;
mod dialogs;
mod rows;
mod scan;
mod scanners;
mod supplies;

pub use details::DetailsDialog;
pub use scan::ScanDialog;
pub use scanners::ScanService;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::delegate;
use sway_things_core::packages::{self, Installer};
use sway_things_core::printers::{
    Bus, Cups, Endpoint, Error, OptionKind, OwnOptions, START_COMMAND, Snapshot, Watch,
};
use sway_things_core::shell::Snippet;

use super::list::{heading, hint, labels_in, remove_row, section};
use super::live::{follow_screen, on_screen};
use super::{placeholder, search_button};
use crate::i18n::{Rich, msg, tr};
use crate::style;
use crate::widgets::message;
use crate::widgets::problem::Problem;
use sway_things_ui::{Busy, WaitButton};

/// How often the page asks CUPS whether its state changed while it is on screen.
const POLL: Duration = Duration::from_secs(2);

/// Where the page finds CUPS.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Service {
    /// The CUPS of this computer, with cups-pk-helper and Avahi on the system bus.
    #[default]
    System,
    /// A CUPS listening on `socket`, with stand-ins for cups-pk-helper and Avahi on the bus at
    /// `bus`, if given (tests).
    At {
        /// The domain socket of CUPS.
        socket: PathBuf,
        /// The address of the bus with cups-pk-helper and Avahi.
        bus: Option<String>,
    },
    /// No CUPS: the page shows it as unavailable (windows in tests that don't need it).
    Off,
    /// No CUPS, and it isn't installed either (tests).
    NotInstalled,
}

impl Service {
    /// Whether CUPS is installed there.
    fn is_installed(&self) -> bool {
        match self {
            Self::System => sway_things_core::printers::installed(),
            Self::At { .. } | Self::Off => true,
            Self::NotInstalled => false,
        }
    }

    /// The bus where cups-pk-helper and Avahi are.
    fn bus(&self) -> Bus {
        match self {
            Self::System => Bus::System,
            Self::At {
                bus: Some(address), ..
            } => Bus::Address(address.clone()),
            Self::At { bus: None, .. } | Self::Off | Self::NotInstalled => Bus::Off,
        }
    }
}

/// What the placeholder in place of the printers shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    icon: String,
    title: String,
    text: Rich,
    /// The command that helps, or a line for a config file, to copy.
    snippet: Option<Snippet>,
}

/// The widgets of the section of the scanners, and what it shows.
#[derive(Debug, Default)]
pub(super) struct ScanParts {
    /// The section, hidden without SANE to ask ([`ScanService::Off`]).
    root: gtk::Box,
    list: gtk::ListBox,
    /// What the search says: that it runs, or found nothing, or failed.
    status: gtk::Label,
    /// The hints for what is missing.
    hints: gtk::Box,
    again: sway_things_ui::TurnButton,
    /// _Open Document Scanner_, or another scan app.
    app: gtk::Button,
    searching: std::cell::Cell<bool>,
    /// What the last search found.
    found: std::cell::RefCell<Option<scanners::Searched>>,
    /// The scan dialog, while it is open.
    dialog: std::cell::RefCell<Option<ScanDialog>>,
}

/// The widgets of a printer's row, kept across refreshes so focus and state stay.
#[derive(Debug, Clone)]
struct PrinterRow {
    row: gtk::ListBoxRow,
    title: gtk::Label,
    /// _Default_, shown on the default printer.
    badge: gtk::Box,
    /// The state in words.
    status: gtk::Label,
    /// The jobs waiting (_2 jobs_), shown while there are some: opens the print queue.
    jobs: gtk::Button,
    /// The sign before the status of a printer that can't print.
    problem: gtk::Image,
    /// The small bars of the ink or toner.
    levels: gtk::Box,
    resume: WaitButton,
    /// Turns while the page does something with the printer.
    busy: Busy,
    /// What went wrong with the printer, below its line.
    trouble: Problem,
}

mod imp {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;
    use sway_things_core::printers::{Cups, OwnOptions, Snapshot, Watch};

    use super::{PrinterRow, Service};
    use crate::widgets::live::Reader;

    #[derive(Default)]
    pub struct PrintersPage {
        /// The only child: holds the placeholder and the controls.
        pub content: gtk::Box,
        /// Shown instead of the controls while CUPS can't be reached.
        pub missing: gtk::Box,
        /// What the placeholder in `missing` was built with.
        pub missing_shown: RefCell<Option<super::Missing>>,
        /// The sections.
        pub controls: gtk::Box,
        /// The error of the last action that failed.
        pub error: gtk::Label,
        /// A note about the user's own default printer.
        pub note: gtk::Label,
        pub printers: gtk::ListBox,
        pub printers_hint: gtk::Label,
        pub add: gtk::Button,
        /// The "Advanced…" button for the page header.
        pub advanced: RefCell<Option<gtk::Button>>,

        pub service: RefCell<Service>,
        pub cups: RefCell<Option<Cups>>,
        /// What the page shows.
        pub snapshot: RefCell<Option<Snapshot>>,
        /// The rows of the printers, by name.
        pub(super) rows: RefCell<HashMap<String, PrinterRow>>,
        /// What runs on which printer or job (`job:ID`), as its row shows it.
        pub(super) running: RefCell<HashMap<String, &'static str>>,
        /// Reads CUPS, one read at a time.
        pub(super) reader: Rc<Reader>,
        /// Whether the next read takes the whole state, not only what CUPS says changed.
        pub whole: Cell<bool>,
        /// Asks CUPS for changes every few seconds while the page is on screen.
        pub poll: RefCell<Option<glib::SourceId>>,
        /// The subscription to CUPS's events while the page is on screen; taken out while a poll
        /// runs.
        pub watch: RefCell<Option<Watch>>,
        /// The user's own default printer from `~/.cups/lpoptions`, read when the page comes on
        /// screen rather than with every snapshot.
        pub own_default: RefCell<Option<String>>,
        /// The options from the user's own `lpoptions`, read at the same time.
        pub own_options: RefCell<OwnOptions>,
        /// The open details of a printer.
        pub(super) details: RefCell<Option<super::DetailsDialog>>,
        /// The dialog for adding a printer, while it is open.
        pub(super) adding: RefCell<Option<super::dialogs::AddDialog>>,
        /// Where the page finds SANE.
        pub(super) scan_service: RefCell<super::ScanService>,
        /// The section of the scanners.
        pub(super) scan: super::ScanParts,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PrintersPage {
        const NAME: &'static str = "StPrintersPage";
        type Type = super::PrintersPage;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("st-printers");
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for PrintersPage {
        fn constructed(&self) {
            self.parent_constructed();
            self.content.set_parent(&*self.obj());
            self.obj().build();
        }

        fn dispose(&self) {
            if let Some(poll) = self.poll.take() {
                poll.remove();
            }
            if let Some(watch) = self.watch.take() {
                glib::spawn_future_local(watch.stop());
            }
            if let Some(details) = self.details.take() {
                details.window.destroy();
            }
            if let Some(adding) = self.adding.take() {
                adding.window.destroy();
            }
            if let Some(dialog) = self.scan.dialog.take() {
                dialog.close();
            }
            self.content.unparent();
        }
    }

    impl WidgetImpl for PrintersPage {}
}

glib::wrapper! {
    /// The printers and their jobs, live from CUPS.
    pub struct PrintersPage(ObjectSubclass<imp::PrintersPage>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PrintersPage {
    /// The page for the CUPS of `service`, which reads it right away, without scanners.
    pub fn new(service: &Service) -> Self {
        Self::with_scanners(service, &ScanService::Off)
    }

    /// The page for the CUPS of `service` and the SANE of `scan`, which reads CUPS right away
    /// and SANE when the page comes on screen.
    pub fn with_scanners(service: &Service, scan: &ScanService) -> Self {
        let page: Self = glib::Object::new();
        page.imp().service.replace(service.clone());
        page.imp().scan_service.replace(scan.clone());
        page.imp().scan.root.set_visible(*scan != ScanService::Off);
        page.connect();
        page
    }

    /// The "Advanced…" button for the page header: it starts system-config-printer, or opens
    /// CUPS's web interface without it.
    pub fn advanced_button(&self) -> gtk::Button {
        let imp = self.imp();
        if let Some(button) = imp.advanced.borrow().as_ref() {
            return button.clone();
        }
        let button = gtk::Button::with_label(tr(msg!("Advanced…")));
        let tooltip = if delegate::SYSTEM_CONFIG_PRINTER.find().is_some() {
            msg!("Open system-config-printer for printers that need a driver, and more")
        } else {
            msg!("Open CUPS's web interface for printers that need a driver, and more")
        };
        button.set_tooltip_text(Some(tr(tooltip)));
        let weak = self.downgrade();
        button.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.open_advanced();
            }
        });
        imp.advanced.replace(Some(button.clone()));
        button
    }

    /// The printers as listed: name, title, status and whether it is the default each; for
    /// tests.
    pub fn rows(&self) -> Vec<(String, String, String, bool)> {
        let imp = self.imp();
        let rows = imp.rows.borrow();
        let mut listed = Vec::new();
        let mut child = imp.printers.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if let Some((name, row)) = rows.iter().find(|(_, row)| widget == row.row) {
                listed.push((
                    name.clone(),
                    row.title.text().to_string(),
                    row.status.text().to_string(),
                    row.badge.is_visible(),
                ));
            }
        }
        listed
    }

    /// The tooltip of the ink or toner bars of the printer `name`; for tests.
    pub fn supplies(&self, name: &str) -> Option<String> {
        self.imp()
            .rows
            .borrow()
            .get(name)
            .and_then(|row| row.levels.tooltip_text())
            .map(|text| text.to_string())
    }

    /// The _Resume_ button of the printer `name`; for tests.
    pub fn resume_button(&self, name: &str) -> Option<gtk::Button> {
        self.imp()
            .rows
            .borrow()
            .get(name)
            .map(|row| row.resume.clone().upcast())
    }

    /// The button with the jobs waiting on the printer `name`; for tests.
    pub fn jobs_button(&self, name: &str) -> Option<gtk::Button> {
        self.imp()
            .rows
            .borrow()
            .get(name)
            .map(|row| row.jobs.clone())
    }

    /// Clicks the line of the printer `name`, which opens its details; for tests.
    pub fn activate_row(&self, name: &str) {
        let row = self
            .imp()
            .rows
            .borrow()
            .get(name)
            .map(|row| row.row.clone());
        if let Some(row) = row {
            self.imp()
                .printers
                .emit_by_name::<()>("row-activated", &[&row]);
        }
    }

    /// _Add Printer…_; for tests.
    pub fn add_button(&self) -> &gtk::Button {
        &self.imp().add
    }

    /// The open dialog for adding a printer; for tests.
    pub fn add_dialog(&self) -> Option<dialogs::AddDialog> {
        self.imp().adding.borrow().clone()
    }

    /// The open details of a printer; for tests.
    pub fn details_dialog(&self) -> Option<DetailsDialog> {
        self.imp().details.borrow().clone()
    }

    /// What went wrong, as the printers' lines or the top of the page say it; empty if nothing.
    pub fn error_text(&self) -> String {
        let imp = self.imp();
        let rows = imp.rows.borrow();
        let mut texts: Vec<String> = rows.values().map(|row| row.trouble.text()).collect();
        if imp.error.is_visible() {
            texts.push(imp.error.text().into());
        }
        texts.retain(|text| !text.is_empty());
        texts.join("\n")
    }

    /// The note about the default printer shown at the top; empty if none.
    pub fn note_text(&self) -> String {
        let note = &self.imp().note;
        if note.is_visible() {
            note.text().to_string()
        } else {
            String::new()
        }
    }

    /// The texts of the placeholder shown instead of the page; `None` while it shows printers.
    pub fn placeholder(&self) -> Option<Vec<String>> {
        let missing = &self.imp().missing;
        missing
            .is_visible()
            .then(|| labels_in(missing.upcast_ref()))
    }

    /// Reads CUPS's state now; for tests, which don't wait for the next poll.
    pub fn refresh(&self) {
        let Some(cups) = self.imp().cups.borrow().clone() else {
            return;
        };
        let imp = self.imp();
        imp.whole.set(true);
        let reader = Rc::clone(&imp.reader);
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            reader.read(|| read_and_show(&weak, &cups)).await;
        });
    }

    /// Asks CUPS whether its state changed, and shows it if it did.
    fn poll(&self) {
        let imp = self.imp();
        let Some(cups) = imp.cups.borrow().clone() else {
            return;
        };
        let reader = Rc::clone(&imp.reader);
        if reader.is_reading() {
            return;
        }
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            reader.read(|| read_and_show(&weak, &cups)).await;
        });
    }

    /// Lays out the widgets.
    fn build(&self) {
        let imp = self.imp();
        self.connect_map(|page| {
            page.read_own_default();
            page.search_scanners();
        });
        let page = self.downgrade();
        follow_screen(self, move || {
            if let Some(page) = page.upgrade() {
                page.update_poll();
            }
        });
        imp.content.set_orientation(gtk::Orientation::Vertical);
        imp.content.append(&imp.controls);
        imp.missing.set_orientation(gtk::Orientation::Vertical);
        imp.missing.set_visible(false);
        imp.controls.set_orientation(gtk::Orientation::Vertical);

        imp.error.set_visible(false);
        let error = message::wrap(message::Kind::Error, &imp.error);
        error.set_margin_bottom(12);
        imp.controls.append(&error);
        crate::widgets::text::wrap(&imp.note);
        imp.note.set_margin_bottom(12);
        imp.note.add_css_class(style::DIM);
        imp.note.set_visible(false);
        imp.controls.append(&imp.note);

        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.set_margin_bottom(8);
        let title = heading(tr(msg!("Printers")), true);
        title.set_margin_top(0);
        title.set_margin_bottom(0);
        line.append(&title);
        let add = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        add.append(&gtk::Image::from_icon_name("list-add-symbolic"));
        add.append(&gtk::Label::new(Some(tr(msg!("Add Printer…")))));
        imp.add.set_child(Some(&add));
        imp.add.add_css_class("flat");
        imp.add
            .update_property(&[gtk::accessible::Property::Label(tr(msg!("Add Printer…")))]);
        let weak = self.downgrade();
        imp.add.connect_clicked(move |_| {
            if let Some(page) = weak.upgrade() {
                page.open_add_dialog();
            }
        });
        let overlay = search_button::over(&line, &title, &imp.add);
        imp.controls.append(&overlay);
        imp.controls.append(&imp.missing);
        section(&imp.printers, tr(msg!("Printers")));
        imp.printers.add_css_class("st-device-list");
        imp.printers.set_activate_on_single_click(true);
        let weak = self.downgrade();
        imp.printers.connect_row_activated(move |_, row| {
            if let Some(page) = weak.upgrade() {
                page.show_details(&row.widget_name());
            }
        });
        imp.controls.append(&imp.printers);
        hint(&imp.printers_hint);
        imp.controls.append(&imp.printers_hint);
        self.build_scanners();
    }

    /// Reads the user's own default printer and options, and shows them with the state read last.
    fn read_own_default(&self) {
        let page = self.downgrade();
        glib::spawn_future_local(async move {
            let read = || {
                (
                    sway_things_core::printers::own_default(),
                    OwnOptions::read(),
                )
            };
            let read = gio::spawn_blocking(read).await;
            let (Some(page), Ok((own, options))) = (page.upgrade(), read) else {
                return;
            };
            let imp = page.imp();
            if *imp.own_default.borrow() == own && *imp.own_options.borrow() == options {
                return;
            }
            imp.own_options.replace(options);
            imp.own_default.replace(own.clone());
            let shows = imp.snapshot.borrow_mut().as_mut().map(|snapshot| {
                snapshot.set_user_default(own.as_deref());
            });
            if shows.is_some() {
                page.render();
            }
        });
    }

    /// Finds CUPS and reads its state.
    fn connect(&self) {
        self.read_own_default();
        let service = self.imp().service.borrow().clone();
        let cups = match &service {
            Service::System => Cups::local(),
            Service::At { socket, .. } => {
                Ok(Cups::at(Endpoint::Socket(socket.clone())).with_admin_bus(service.bus()))
            }
            Service::Off | Service::NotInstalled => Err(Error::Unavailable(msg!("no CUPS").into())),
        };
        match cups {
            Ok(cups) => {
                self.imp().cups.replace(Some(cups));
                self.refresh();
            }
            Err(error) => self.show(Err(error)),
        }
    }

    /// Asks CUPS for changes every [`POLL`] while the page is on screen: mapped, in a window
    /// that isn't suspended on a hidden workspace. Off screen, the subscription is cancelled.
    fn update_poll(&self) {
        let imp = self.imp();
        let wanted = on_screen(self) && imp.cups.borrow().is_some();
        if wanted == imp.poll.borrow().is_some() {
            return;
        }
        if let Some(poll) = imp.poll.take() {
            poll.remove();
            if let Some(watch) = imp.watch.take() {
                glib::spawn_future_local(watch.stop());
            }
            return;
        }
        let weak = self.downgrade();
        let source = glib::timeout_add_local(POLL, move || {
            if let Some(page) = weak.upgrade() {
                page.poll();
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        imp.poll.replace(Some(source));
        // The first poll subscribes and reads the state.
        self.poll();
    }

    /// Shows `snapshot`, or why there is none.
    fn show(&self, snapshot: Result<Snapshot, Error>) {
        let imp = self.imp();
        match snapshot {
            Ok(mut snapshot) => {
                snapshot.set_user_default(imp.own_default.borrow().as_deref());
                imp.snapshot.replace(Some(snapshot));
                imp.missing.set_visible(false);
                imp.add.set_visible(true);
                self.render();
            }
            Err(error) => {
                imp.snapshot.replace(None);
                let mut snippet = None;
                let (icon, title, text): (_, _, Rich) = match &error {
                    Error::Unavailable(_) if !imp.service.borrow().is_installed() => {
                        let install = Installer::detect().install(&[&packages::CUPS]);
                        snippet = install.snippet().cloned();
                        (
                            "printer-error-symbolic",
                            tr(msg!("CUPS isn't installed")),
                            install
                                .hint_after(msg!(
                                    "CUPS is the service that prints. This page updates \
                                     automatically once it is installed."
                                ))
                                .rich(),
                        )
                    }
                    Error::Unavailable(_) => {
                        snippet = Some(Snippet::Command(START_COMMAND.to_owned()));
                        (
                            "printer-error-symbolic",
                            tr(msg!("CUPS isn't running")),
                            tr(msg!(
                                "CUPS is the service that prints. This command makes it ready now and \
                                 after every restart. This page updates automatically."
                            ))
                            .into(),
                        )
                    }
                    Error::Remote(_) => (
                        "printer-network-symbolic",
                        tr(msg!("Printers are on another computer")),
                        error.text().rich(),
                    ),
                    _ => (
                        "printer-error-symbolic",
                        tr(msg!("The printers can't be read")),
                        error.text().rich(),
                    ),
                };
                self.show_missing(icon, title, text, snippet);
            }
        }
    }

    /// Shows the placeholder with `icon`, `title`, `text` and the `snippet` that helps instead of
    /// the printers; the scanners stay. It is only built again when one of them changes, so every
    /// poll doesn't make a screen reader read it again.
    pub(super) fn show_missing(
        &self,
        icon: &str,
        title: &str,
        text: impl Into<Rich>,
        snippet: Option<Snippet>,
    ) {
        let imp = self.imp();
        let wanted = Missing {
            icon: icon.to_owned(),
            title: title.to_owned(),
            text: text.into(),
            snippet,
        };
        if imp.missing_shown.borrow().as_ref() != Some(&wanted) {
            while let Some(child) = imp.missing.first_child() {
                imp.missing.remove(&child);
            }
            let placeholder = placeholder::new(icon, title, wanted.text.clone());
            if let Some(snippet) = &wanted.snippet {
                placeholder::add_snippet(&placeholder, snippet);
            }
            placeholder.set_hexpand(true);
            imp.missing.append(&placeholder);
            imp.missing_shown.replace(Some(wanted));
        }
        imp.missing.set_visible(true);
        imp.add.set_visible(false);
        imp.printers.set_visible(false);
        imp.printers_hint.set_visible(false);
        imp.note.set_visible(false);
        for row in imp.rows.borrow().values() {
            remove_row(&row.row);
        }
        imp.rows.borrow_mut().clear();
        if let Some(details) = imp.details.take() {
            details.window.destroy();
        }
    }

    /// Shows `message` at the top, or hides it when empty.
    pub(super) fn show_error(&self, message: &str) {
        let error = &self.imp().error;
        error.set_text(message);
        error.set_visible(!message.is_empty());
    }

    /// Says what went wrong with `key` (a printer's name, or `job:ID`) at its line, and in the
    /// open details, which cover the line. It is at the top if the line is gone. An empty `text`
    /// folds it away: another try begins.
    pub(super) fn say_trouble(&self, key: &str, text: &str) {
        let imp = self.imp();
        let (rows, details) = (imp.rows.borrow(), imp.details.borrow());
        let at_job = details.as_ref().and_then(|details| details.trouble(key));
        let at_printer = rows.get(key).map(|row| row.trouble.clone());
        if at_job.is_none()
            && let Some(details) = details.as_ref()
        {
            details.show_error(text);
        }
        match at_job.or(at_printer) {
            Some(trouble) if text.is_empty() => trouble.clear(),
            Some(trouble) => trouble.say(&text.to_owned().into()),
            None => self.show_error(text),
        }
        if text.is_empty() {
            self.show_error("");
        }
    }

    /// What runs on `key` (a printer's name, or `job:ID`), as its line says.
    pub(super) fn running_on(&self, key: &str) -> Option<&'static str> {
        self.imp().running.borrow().get(key).copied()
    }

    /// Shows the open details as the snapshot has their printer, or closes them once it is
    /// gone.
    pub(super) fn update_details(&self) {
        let imp = self.imp();
        let Some(open) = imp.details.borrow().clone() else {
            return;
        };
        let snapshot = imp.snapshot.borrow();
        let Some(snapshot) = snapshot.as_ref() else {
            return;
        };
        if let Some(printer) = snapshot.printer(&open.name) {
            let is_default = snapshot
                .effective_default()
                .is_some_and(|name| name.eq_ignore_ascii_case(&printer.name));
            let jobs: Vec<_> = snapshot.jobs_of(&printer.name).collect();
            let running_on = |kind: &OptionKind| {
                let key = details::option_key(&printer.name, *kind);
                self.running_on(&key)
            };
            let saving = OptionKind::ALL
                .into_iter()
                .find(|kind| running_on(kind).is_some());
            let running = self
                .running_on(&printer.name)
                .or_else(|| running_on(&saving?));
            let own = imp.own_options.borrow();
            open.update(printer, is_default, &jobs, running, (saving, &own));
        } else {
            imp.details.replace(None);
            open.window.destroy();
        }
    }

    /// Forgets the details in `window`, which close.
    pub(super) fn details_closed(&self, window: &gtk::Window) {
        let imp = self.imp();
        let open = imp
            .details
            .borrow()
            .as_ref()
            .is_some_and(|details| &details.window == window);
        if open {
            imp.details.replace(None);
        }
    }
}

/// The title of the printer `name` in `snapshot`, or the name.
pub(super) fn title_of(snapshot: &Snapshot, name: &str) -> String {
    snapshot
        .printer(name)
        .map_or_else(|| name.to_owned(), |printer| printer.title().to_owned())
}

/// Adds or removes the style class `class` of `widget`.
pub(super) fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

/// Reads the state of CUPS and shows it: all of it if that was asked for, else what changed since
/// the last time. False once the page is gone.
async fn read_and_show(page: &glib::WeakRef<PrintersPage>, cups: &Cups) -> bool {
    let whole = page.upgrade().map(|page| page.imp().whole.take());
    if whole != Some(false) {
        let snapshot = cups.snapshot().await;
        return page.upgrade().map(|page| page.show(snapshot)).is_some();
    }
    let Some(watch) = page.upgrade().map(|page| page.imp().watch.take()) else {
        return false;
    };
    let mut watch = watch.unwrap_or_else(|| Watch::new(cups.clone()));
    let changed = watch.poll().await;
    let Some(page) = page.upgrade() else {
        watch.stop().await;
        return false;
    };
    // The page may have gone off screen meanwhile.
    if page.imp().poll.borrow().is_none() {
        watch.stop().await;
    } else {
        page.imp().watch.replace(Some(watch));
    }
    match changed {
        Ok(Some(snapshot)) => page.show(Ok(snapshot)),
        Ok(None) => {}
        Err(error) => page.show(Err(error)),
    }
    true
}
