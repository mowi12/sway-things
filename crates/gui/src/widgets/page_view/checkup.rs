// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The "Checkup" section of About & Maintenance: the core's checkup, the same as
//! `sway-things doctor`, run each time the section shows and with _Check Again_.
//!
//! A summary line comes first, then only the warnings and problems by the doctor's sections, each
//! with what can be done about it here: _Regenerate_ a generated file that is missing or out of
//! date, _Overwrite…_ one changed outside, _Show Instructions_ while the include line is
//! missing, and for a line of the user's config a ⋮ menu with _Go to Setting_, _Open in Editor_
//! and _Copy Line_. The ok findings wait behind _Show all checks_. Then _Reload sway_ and
//! _Copy Report_, which copies the system details and every finding as `doctor` prints them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::doctor::report;
use sway_things_core::doctor::{
    Checkup, Code, Diagnosis, Finding, Fix, Found, Installed, Section as Part, Severity,
};
use sway_things_core::generate::Locations;
use sway_things_core::ipc::Compositor;
use sway_things_core::registry::{ConfigFile, Msg, Page};
use sway_things_core::system::Details;

use super::Section;
use super::about::read_details;
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::style;
use crate::widgets::Services;
use crate::widgets::list::list_row;

/// The label of the button that copies the report.
const COPY_REPORT: Msg = msg!("Copy Report");
/// Its label right after a click.
const COPIED: Msg = msg!("Copied");
/// How long it says so.
const COPIED_FOR: Duration = Duration::from_secs(2);

/// The widgets of the section and what it knows of the last run. The list's `map` handler holds
/// it, so it lives as long as the list; it holds the list only weakly, so that is no cycle.
struct Ui {
    model: glib::WeakRef<Model>,
    services: Services,
    list: glib::WeakRef<gtk::ListBox>,
    icon: gtk::Image,
    spinner: gtk::Spinner,
    summary: gtk::Label,
    again: gtk::Button,
    /// The rows of the last run, between the summary and _Reload sway_.
    rows: RefCell<Vec<gtk::ListBoxRow>>,
    reload_row: gtk::ListBoxRow,
    reload: gtk::Button,
    copy: gtk::Button,
    /// The text _Copy Report_ copies.
    report: RefCell<Option<String>>,
    /// Whether a checkup runs.
    running: Cell<bool>,
    /// Whether to check once the model is done: with a fix or a reload asked for here, or
    /// loading the settings.
    after_change: Cell<bool>,
}

/// The "Checkup" section of About & Maintenance, after "About".
pub(super) fn checkup_section(model: &Model, body: &gtk::Box, services: &Services) -> Section {
    let title = msg!("Checkup");
    let section = Section::new(model, Page::About, title.msgid(), tr(title), false);
    body.append(&section.header);
    body.append(&section.body);
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("st-section");
    list.update_property(&[gtk::accessible::Property::Label(tr(title))]);

    let icon = gtk::Image::new();
    icon.set_valign(gtk::Align::Center);
    icon.set_accessible_role(gtk::AccessibleRole::Presentation);
    let spinner = gtk::Spinner::new();
    spinner.set_valign(gtk::Align::Center);
    let summary = gtk::Label::new(None);
    summary.set_xalign(0.0);
    summary.set_hexpand(true);
    summary.set_wrap(true);
    summary.add_css_class("st-row-title");
    let again = gtk::Button::with_label(tr(msg!("Check Again")));
    again.set_valign(gtk::Align::Center);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    top.append(&icon);
    top.append(&spinner);
    top.append(&summary);
    top.append(&again);
    list.append(&list_row(&top));

    let (reload_box, reload) = reload_row();
    let reload_row = list_row(&reload_box);
    reload_row.set_visible(false);
    list.append(&reload_row);
    section.body.append(&list);
    let weak_list = list.downgrade();

    let copy = gtk::Button::with_label(tr(COPY_REPORT));
    copy.set_halign(gtk::Align::Center);
    copy.add_css_class("st-about-copy");
    copy.set_sensitive(false);
    section.body.append(&copy);

    let ui = Rc::new(Ui {
        model: model.downgrade(),
        services: services.clone(),
        list: weak_list,
        icon,
        spinner,
        summary,
        again,
        rows: RefCell::new(Vec::new()),
        reload_row,
        reload,
        copy,
        report: RefCell::new(None),
        running: Cell::new(false),
        after_change: Cell::new(false),
    });
    ui.show_checking();
    ui.connect(&list);
    section
}

/// The _Reload sway_ row and its button.
fn reload_row() -> (gtk::Box, gtk::Button) {
    let title = gtk::Label::new(Some(tr(msg!("Reload sway"))));
    title.set_xalign(0.0);
    title.add_css_class("st-row-title");
    let subtitle = gtk::Label::new(Some(tr(msg!(
        "Reads your config and Sway Things’ files again"
    ))));
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);
    subtitle.add_css_class(style::DIM);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&subtitle);
    let button = gtk::Button::with_label(tr(msg!("Reload…")));
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(tr(msg!("Reload sway")))]);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&text);
    row.append(&button);
    (row, button)
}

impl Ui {
    /// Runs the checkup when the section shows and on _Check Again_, and again after a fix or a
    /// reload asked for here.
    fn connect(self: &Rc<Self>, list: &gtk::ListBox) {
        let weak = Rc::downgrade(self);
        // The one strong reference: the section lives as long as its list.
        let ui = Rc::clone(self);
        list.connect_map(move |_| ui.run());
        self.again.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |_| {
                if let Some(ui) = weak.upgrade() {
                    ui.run();
                }
            }
        ));
        self.reload.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |button| {
                if let Some(ui) = weak.upgrade() {
                    ui.after_change.set(true);
                }
                crate::widgets::confirm_reload(button);
            }
        ));
        self.copy.connect_clicked(glib::clone!(
            #[strong]
            weak,
            move |button| {
                if let Some(ui) = weak.upgrade() {
                    ui.copy_report(button);
                }
            }
        ));
        if let Some(model) = self.model.upgrade() {
            self.reload.set_sensitive(model.pending_change().is_none());
            model.connect_changed(move |model| {
                let Some(ui) = weak.upgrade() else { return };
                ui.reload.set_sensitive(model.pending_change().is_none());
                let mapped = ui.list.upgrade().is_some_and(|list| list.is_mapped());
                if ui.after_change.get() && !model.is_busy() && mapped {
                    ui.after_change.set(false);
                    ui.run();
                }
            });
        }
    }

    /// Runs the checkup, unless one runs, and shows what it found.
    fn run(self: &Rc<Self>) {
        let Some(model) = self.model.upgrade() else {
            return;
        };
        if self.running.get() {
            return;
        }
        self.show_checking();
        let (Some(state), Some(locations), Some(status), Some(validator)) = (
            model.state(),
            model.locations(),
            model.status(),
            model.validator(),
        ) else {
            // The settings are still loading: the model says `changed` once they are.
            self.after_change.set(true);
            return;
        };
        self.running.set(true);
        let compositor = model.compositor();
        let sway = model.socket();
        let endpoints = self.services.endpoints();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (found, _) = Found::detect(&validator).await;
            let found = with_known(found, compositor);
            let checkup = Checkup::for_user(&found, &state, &locations, &status, &validator).await;
            let diagnosis = checkup
                .diagnose_with(|step| {
                    if let Some(ui) = weak.upgrade() {
                        ui.summary.set_text(&report::step_text(step));
                    }
                })
                .await;
            let details = read_details(compositor, sway, endpoints).await;
            if let Some(ui) = weak.upgrade() {
                let done = Done {
                    diagnosis: &diagnosis,
                    details: &details,
                    locations: &locations,
                    in_session: matches!(found, Found::Session(_)),
                    writable: status.is_active(),
                };
                ui.show(&done);
            }
        });
    }

    /// Shows that the checkup runs, or waits for the settings to load.
    fn show_checking(&self) {
        self.again.set_sensitive(false);
        self.copy.set_sensitive(false);
        self.icon.set_visible(false);
        self.spinner.set_visible(true);
        self.spinner.start();
        self.summary.set_text(tr(msg!("Checking…")));
    }

    /// Shows what a checkup found.
    fn show(self: &Rc<Self>, done: &Done<'_>) {
        self.running.set(false);
        self.again.set_sensitive(true);
        self.spinner.stop();
        self.spinner.set_visible(false);
        self.icon
            .set_icon_name(Some(severity_icon(done.diagnosis.severity())));
        self.icon.set_visible(true);
        let summary = report::plain(&[report::summary(done.diagnosis)]);
        self.summary.set_text(summary.trim_end());

        let Some(list) = self.list.upgrade() else {
            return;
        };
        for row in self.rows.take() {
            list.remove(&row);
        }
        let mut rows = Vec::new();
        let findings = done.diagnosis.findings();
        for part in Part::ALL {
            let shown: Vec<&Finding> = findings
                .iter()
                .filter(|finding| finding.section() == part && finding.severity != Severity::Ok)
                .collect();
            if shown.is_empty() {
                continue;
            }
            let heading = gtk::Label::new(Some(tr(part.title())));
            heading.set_xalign(0.0);
            heading.add_css_class("st-checkup-part");
            heading.add_css_class(style::DIM);
            rows.push(list_row(&heading));
            for finding in shown {
                rows.push(list_row(&self.finding_row(finding, done)));
            }
        }
        let ok: Vec<&Finding> = findings
            .iter()
            .filter(|finding| finding.severity == Severity::Ok)
            .collect();
        if !ok.is_empty() {
            rows.push(list_row(&all_checks(&ok)));
        }
        for (index, row) in rows.iter().enumerate() {
            let position = i32::try_from(index + 1).unwrap_or(i32::MAX);
            list.insert(row, position);
        }
        self.rows.replace(rows);
        self.reload_row.set_visible(done.in_session);

        let mut text = report::plain(&report::system_lines(done.details));
        text.push_str(&report::plain(&report::findings_lines(
            done.diagnosis,
            true,
        )));
        self.report.replace(Some(text));
        self.copy.set_sensitive(true);
    }

    /// The row of a warning or a problem: its icon, message, details, hint and place, and what
    /// can be done about it.
    fn finding_row(self: &Rc<Self>, finding: &Finding, done: &Done<'_>) -> gtk::Box {
        let icon = gtk::Image::from_icon_name(severity_icon(finding.severity));
        icon.set_valign(gtk::Align::Start);
        icon.add_css_class(match finding.severity {
            Severity::Problem => "st-checkup-problem",
            Severity::Warning | Severity::Ok => "st-checkup-warning",
        });
        icon.update_property(&[gtk::accessible::Property::Label(
            report::status_word(finding.severity).trim_end(),
        )]);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.append(&wrapped(&finding.message.translated(), &[]));
        for detail in &finding.details {
            text.append(&wrapped(&detail.translated(), &["monospace", style::DIM]));
        }
        if let Some(hint) = &finding.hint {
            text.append(&wrapped(&hint.translated(), &[style::DIM]));
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&icon);
        row.append(&text);
        for control in self.controls(finding, done) {
            control.set_valign(gtk::Align::Center);
            row.append(&control);
        }
        row
    }

    /// What can be done about `finding` here.
    fn controls(self: &Rc<Self>, finding: &Finding, done: &Done<'_>) -> Vec<gtk::Widget> {
        let mut controls = Vec::new();
        let read_only = tr(msg!("Add the include line to change settings"));
        match finding.fix {
            Some(Fix::Regenerate) => {
                let button = gtk::Button::with_label(tr(msg!("Regenerate")));
                button.set_sensitive(done.writable);
                if !done.writable {
                    button.set_tooltip_text(Some(read_only));
                }
                let weak = Rc::downgrade(self);
                button.connect_clicked(move |_| {
                    let Some(ui) = weak.upgrade() else { return };
                    if let Some(model) = ui.model.upgrade() {
                        ui.after_change.set(true);
                        model.regenerate();
                    }
                });
                controls.push(button.upcast());
            }
            Some(Fix::Overwrite) => {
                let file = finding.file.as_deref().and_then(|path| {
                    ConfigFile::ALL
                        .into_iter()
                        .find(|file| done.locations.path(*file) == path)
                });
                if let Some(file) = file {
                    let button = gtk::Button::with_label(tr(msg!("Overwrite…")));
                    button.set_sensitive(done.writable);
                    if !done.writable {
                        button.set_tooltip_text(Some(read_only));
                    }
                    let weak = Rc::downgrade(self);
                    button.connect_clicked(move |button| {
                        let Some(ui) = weak.upgrade() else { return };
                        if let Some(model) = ui.model.upgrade() {
                            ui.after_change.set(true);
                            crate::widgets::confirm_overwrite(button, &model, file);
                        }
                    });
                    controls.push(button.upcast());
                }
            }
            None => {}
        }
        let instructions = matches!(
            finding.code,
            Code::IncludeMissing | Code::IncludePartial | Code::IncludeUnknown | Code::NoConfig
        );
        if instructions && !done.writable {
            let button = gtk::Button::with_label(tr(msg!("Show Instructions")));
            button.connect_clicked(crate::widgets::show_instructions);
            controls.push(button.upcast());
        }
        if matches!(finding.section(), Part::Config | Part::Conflicts) && finding.file.is_some() {
            controls.push(self.menu(finding).upcast());
        }
        controls
    }

    /// The ⋮ menu of a finding in a file of the user's: _Go to Setting_ when it is about one,
    /// _Open in Editor_ at its line, and _Copy Line_ when the line is known.
    fn menu(self: &Rc<Self>, finding: &Finding) -> gtk::MenuButton {
        let popover = gtk::Popover::new();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let mut buttons = Vec::new();
        if let Some(key) = finding.key {
            let button = gtk::Button::with_label(tr(msg!("Go to Setting")));
            button.connect_clicked(glib::clone!(
                #[weak]
                popover,
                move |button| {
                    popover.popdown();
                    crate::widgets::open_link(button, key);
                }
            ));
            buttons.push(button);
        }
        if let Some(file) = finding.file.clone() {
            let line = finding.line;
            let button = gtk::Button::with_label(tr(msg!("Open in Editor")));
            let weak = Rc::downgrade(self);
            button.connect_clicked(glib::clone!(
                #[weak]
                popover,
                move |button| {
                    popover.popdown();
                    let model = weak.upgrade().and_then(|ui| ui.model.upgrade());
                    let told = model.clone();
                    crate::editor::open(button, model.as_ref(), &file, line, move |message| {
                        if let (Some(message), Some(model)) = (message, told.as_ref()) {
                            model.emit_problem(message);
                        }
                    });
                }
            ));
            buttons.push(button);
        }
        if let Some(text) = finding.text.clone() {
            let button = gtk::Button::with_label(tr(msg!("Copy Line")));
            button.connect_clicked(glib::clone!(
                #[weak]
                popover,
                move |button| {
                    popover.popdown();
                    button.clipboard().set_text(&text);
                }
            ));
            buttons.push(button);
        }
        for button in &buttons {
            button.add_css_class("flat");
            if let Some(label) = button.child().and_downcast::<gtk::Label>() {
                label.set_xalign(0.0);
            }
            content.append(button);
        }
        popover.set_child(Some(&content));
        let menu = gtk::MenuButton::new();
        menu.set_icon_name("view-more-symbolic");
        menu.add_css_class("flat");
        menu.set_tooltip_text(Some(tr(msg!("More"))));
        menu.update_property(&[gtk::accessible::Property::Label(tr(msg!("More")))]);
        menu.set_popover(Some(&popover));
        menu
    }

    /// Copies the report and says so for a moment.
    fn copy_report(&self, button: &gtk::Button) {
        let Some(text) = self.report.borrow().clone() else {
            return;
        };
        button.clipboard().set_text(&text);
        button.set_label(tr(COPIED));
        glib::timeout_add_local_once(
            COPIED_FOR,
            glib::clone!(
                #[weak]
                button,
                move || button.set_label(tr(COPY_REPORT))
            ),
        );
    }
}

/// What a checkup found, and what the rows need to know about the setup.
struct Done<'a> {
    diagnosis: &'a Diagnosis,
    details: &'a Details,
    locations: &'a Locations,
    /// Whether a sway session runs, which _Reload sway_ needs.
    in_session: bool,
    /// Whether Sway Things may write files: the include line is there.
    writable: bool,
}

/// `found`, with `known` as the installed compositor where `sway --version` named none: the
/// model knows the compositor the settings are checked against (the running one, else the
/// installed one), and without one the generated files can't be checked.
fn with_known(found: Found, known: Option<Compositor>) -> Found {
    let Some(known) = known.filter(|_| found.compositor().is_none()) else {
        return found;
    };
    match found {
        Found::NoSession { reason, .. } => Found::NoSession {
            reason,
            installed: Installed::Version(known),
        },
        Found::Unusable { error, .. } => Found::Unusable {
            error,
            installed: Installed::Version(known),
        },
        Found::Session(_) => found,
    }
}

/// The icon of `severity`.
fn severity_icon(severity: Severity) -> &'static str {
    match severity {
        Severity::Ok => "object-select-symbolic",
        Severity::Warning => "dialog-warning-symbolic",
        Severity::Problem => "dialog-error-symbolic",
    }
}

/// A label that wraps, also within paths, with the CSS classes `classes`.
fn wrapped(text: &str, classes: &[&str]) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    for class in classes {
        label.add_css_class(class);
    }
    label
}

/// _Show all checks (N)_: the ok findings, folded.
fn all_checks(ok: &[&Finding]) -> gtk::Expander {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    list.set_margin_top(8);
    for finding in ok {
        let icon = gtk::Image::from_icon_name(severity_icon(Severity::Ok));
        icon.set_valign(gtk::Align::Start);
        icon.add_css_class(style::DIM);
        icon.set_accessible_role(gtk::AccessibleRole::Presentation);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&icon);
        let text = wrapped(&finding.message.translated(), &[]);
        text.set_hexpand(true);
        row.append(&text);
        list.append(&row);
    }
    let expander = gtk::Expander::new(Some(&trf(
        msg!("Show all checks ({count})"),
        &[("count", &ok.len())],
    )));
    expander.set_child(Some(&list));
    expander
}
