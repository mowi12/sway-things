// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window: the sidebar and the page beside it.

use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::apply::{Pending, Whole};
use sway_things_core::live::Until;
use sway_things_core::registry::{ConfigFile, Link, Page, Registry};

use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::widgets::dialog::confirm;
use crate::widgets::{
    BluetoothBus, Endpoints, GeneratedWindow, NetworkBus, OPEN_LINK, PageView, PrintService,
    RELOAD_SWAY, SHOW_BINDING, SHOW_GENERATED, SHOW_INSTRUCTIONS, ScanService, Sidebar,
    SoundServer, Welcome,
};
use sway_things_ui::ask::Weight;

/// The width below which only the icons of the sidebar stay, in pixels: the sidebar and the
/// widest of the pages side by side, wide enough that every row of the page has its controls
/// beside its text with the default fonts of Debian and of Arch Linux, which are
/// wider than most.
pub const NARROW_WIDTH: i32 = 960;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::subclass::prelude::*;
    use sway_things_core::registry::Page;

    use crate::model::Model;
    use crate::widgets::{PageView, Services, Sidebar, Welcome};

    #[derive(Debug, Default)]
    pub struct Window {
        pub sidebar: Sidebar,
        /// The page that is shown, or the welcome screen.
        pub scene: sway_things_ui::Scene,
        /// The pages built so far. Only the one shown is in the window: GTK restyles and measures
        /// every widget in it again when the text size or the theme changes, hidden ones too, which
        /// took most of a second with every page built.
        pub pages: RefCell<Vec<(Page, PageView)>>,
        /// The page that is shown. None while the welcome screen is.
        pub page: Cell<Option<Page>>,
        pub model: OnceCell<Model>,
        pub banner: gtk::Revealer,
        pub banner_text: gtk::Label,
        /// The welcome screen while the include line is missing.
        pub welcome: Welcome,
        /// Whether the user chose to look around instead of the welcome screen.
        pub welcome_dismissed: Cell<bool>,
        /// The banner with the include status: read-only, or a line that isn't last.
        pub status: gtk::Revealer,
        pub status_text: gtk::Label,
        pub status_button: gtk::Button,
        /// Whether the user dismissed the note that the line isn't last.
        pub note_dismissed: Cell<bool>,
        /// The page open last, to go back to from the welcome screen.
        pub last_page: Cell<Option<Page>>,
        /// Where the pages find the services of the system.
        pub services: Services,
        /// The banner of the safety net: keep or revert the risky change that waits.
        pub safety: gtk::Revealer,
        pub safety_text: gtk::Label,
        pub keep: gtk::Button,
        pub revert: gtk::Button,
        /// Updates the seconds left while the banner is shown.
        pub safety_tick: RefCell<Option<glib::SourceId>>,
        /// Set when the window was asked to close while a change waited: it closes once the
        /// change is reverted.
        pub closing: Cell<bool>,
        /// The banner for changes that wait for a reload of sway.
        pub reload: gtk::Revealer,
        pub reload_text: gtk::Label,
        pub reload_button: gtk::Button,
        /// The window of "Show generated config", while it is open.
        pub generated: RefCell<Option<crate::widgets::GeneratedWindow>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "StWindow";
        type Type = super::Window;
        type ParentType = gtk::ApplicationWindow;
    }

    impl ObjectImpl for Window {}

    impl WidgetImpl for Window {}
    impl WindowImpl for Window {}
    impl ApplicationWindowImpl for Window {}
}

glib::wrapper! {
    /// The main window of Sway Things.
    pub struct Window(ObjectSubclass<imp::Window>)
        @extends gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gtk::gio::ActionGroup, gtk::gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Window {
    /// The main window of `app` for the settings of `model`, showing the first page.
    pub fn new(app: &gtk::Application, model: &Model) -> Self {
        let window: Self = glib::Object::builder().property("application", app).build();
        crate::stalls::part(|| "building the window".to_owned(), || window.build(model));
        window
    }

    /// A main window for the settings of `model` that belongs to no application, e.g. in tests.
    /// Its Bluetooth and Network pages talk to no bus until
    /// [`use_bluetooth_bus`](Self::use_bluetooth_bus) and
    /// [`use_network_bus`](Self::use_network_bus), its Sound page to no server until
    /// [`use_sound_server`](Self::use_sound_server).
    pub fn with_model(model: &Model) -> Self {
        let window: Self = glib::Object::new();
        window
            .imp()
            .services
            .change(|endpoints| *endpoints = Endpoints::off());
        window.build(model);
        window
    }

    fn build(&self, model: &Model) {
        self.set_title(Some("Sway Things"));
        self.set_default_size(980, 700);

        let imp = self.imp();
        imp.sidebar.connect_page_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, page| window.show_page(page)
        ));
        imp.sidebar.connect_link_activated(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, link| window.open_link(&link)
        ));
        // Typing anywhere goes to the search field.
        imp.sidebar
            .search_entry()
            .set_key_capture_widget(Some(self));
        crate::cell::init(&imp.model, model.clone());
        imp.scene.set_hexpand(true);
        imp.scene.set_vexpand(true);

        // Problems that aren't one setting's: a generated file that couldn't be written, …
        let dismiss = gtk::Button::with_label(tr(msg!("Dismiss")));
        dismiss.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.imp().banner.set_reveal_child(false)
        ));
        let banner = crate::widgets::message::banner(
            crate::widgets::message::Kind::Error,
            &imp.banner_text,
            &[&dismiss],
        );
        imp.banner.set_child(Some(&banner));
        model.connect_problem(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, message| window.show_problem(message)
        ));

        // The include status: why everything is read-only, or that some of the user's lines win.
        imp.status_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.status_action()
        ));
        let status = crate::widgets::message::banner(
            crate::widgets::message::Kind::Info,
            &imp.status_text,
            &[&imp.status_button],
        );
        imp.status.set_child(Some(&status));

        self.build_actions();
        self.build_safety_net(model);
        self.build_reload(model);
        crate::theme::follow(model);

        imp.welcome.set_model(model);
        imp.welcome.connect_look_around(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.look_around()
        ));
        model.connect_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.follow_status()
        ));

        self.build_content();

        self.add_shortcuts();
        // The window of the generated files goes with the main window, which is unrealized when
        // it is destroyed.
        self.connect_unrealize(|window| {
            if let Some(generated) = window.imp().generated.take() {
                generated.destroy();
            }
        });

        if let Some(first) = Page::ALL.first() {
            self.open_page(*first);
        }
        self.follow_status();
    }

    /// The sidebar, and beside it the page with the banners above it.
    fn build_content(&self) {
        let imp = self.imp();
        let content = imp.sidebar.content();
        for banner in [&imp.safety, &imp.status, &imp.reload, &imp.banner] {
            content.append(banner);
        }
        content.append(&imp.scene);
        let view = imp.sidebar.view();
        view.set_least(NARROW_WIDTH);
        // A page scrolls sideways where it is narrower than its content, but beside the whole
        // sidebar it is only shown where its content fits, e.g. with a larger font.
        let scene = imp.scene.downgrade();
        view.set_page_needs(move || {
            scene
                .upgrade()
                .and_then(|scene| scene.page())
                .and_downcast::<PageView>()
                .map_or(0, |page| page.content_minimum())
        });
        self.set_child(Some(&imp.sidebar));
    }

    /// The shortcuts of the window: Esc and Ctrl+F.
    fn add_shortcuts(&self) {
        // Esc on the page goes back to the sidebar, in the sidebar it ends the search.
        let escape = gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(gtk::CallbackAction::new(|widget, _| {
                widget
                    .downcast_ref::<Self>()
                    .is_some_and(|window| {
                        window.back_to_sidebar() || window.sidebar().stop_search()
                    })
                    .into()
            })),
        );
        let search = gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::CallbackAction::new(|widget, _| {
                widget
                    .downcast_ref::<Self>()
                    .is_some_and(|window| window.sidebar().focus_search())
                    .into()
            })),
        );
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.add_shortcut(escape);
        shortcuts.add_shortcut(search);
        self.add_controller(shortcuts);
    }

    /// Opens Keyboard Shortcuts at the binding whose keys are the setting `key` of another page,
    /// pointed to like the row of a link.
    pub fn show_binding(&self, key: &str) {
        let page = Page::KeyboardShortcuts;
        self.show_page(page);
        if let Some(view) = self.view_of(page) {
            view.point_to_binding(key);
        }
    }

    /// Opens `page` and marks it in the sidebar. Opening a page from the welcome screen counts as
    /// looking around. If the list of pages lies over the page in a narrow window, it goes back to
    /// its icons, and the page gets the keyboard focus.
    pub fn show_page(&self, page: Page) {
        if self.is_welcome_shown() {
            self.imp().welcome_dismissed.set(true);
        }
        self.open_page(page);
        self.follow_status();
        self.imp().sidebar.view().leave_to_page();
    }

    /// Opens what `link` points to: its page, and with a setting, the setting's row, scrolled into
    /// view, focused and tinted for a moment. A setting without a row shown, like one of an input
    /// type without devices, only opens the page.
    pub fn open_link(&self, link: &Link) {
        let page = link.page();
        self.show_page(page);
        let Some(setting) = link.setting() else {
            return;
        };
        if let Some(view) = self.view_of(page) {
            if let Some(row) = view.row(setting.key()) {
                view.point_to(&row);
            }
        }
    }

    /// Opens `page` and marks it in the sidebar. A page built before comes back as it was left.
    fn open_page(&self, page: Page) {
        let imp = self.imp();
        let view = self.view_of(page).unwrap_or_else(|| {
            let view = crate::stalls::part(
                || format!("building the page {}", page.id()),
                || self.build_page(page),
            );
            imp.pages.borrow_mut().push((page, view.clone()));
            view
        });
        imp.scene.change_to(&view);
        imp.page.set(Some(page));
        if let Some(model) = imp.model.get() {
            model.showing(page);
        }
        imp.sidebar.select(page);
        imp.last_page.set(Some(page));
    }

    /// The widget of `page`, if it was built.
    fn view_of(&self, page: Page) -> Option<PageView> {
        let pages = self.imp().pages.borrow();
        let (_, view) = pages.iter().find(|(built, _)| *built == page)?;
        Some(view.clone())
    }

    /// Whether the welcome screen takes the place of the page.
    pub fn is_welcome_shown(&self) -> bool {
        self.imp().scene.page().as_ref() == Some(self.imp().welcome.upcast_ref())
    }

    /// The welcome screen.
    pub fn welcome(&self) -> &Welcome {
        &self.imp().welcome
    }

    /// The text of the banner with the include status, if it is shown.
    pub fn status_banner(&self) -> Option<String> {
        let imp = self.imp();
        imp.status
            .reveals_child()
            .then(|| imp.status_text.text().to_string())
    }

    /// The button of the banner with the include status.
    pub fn status_button(&self) -> &gtk::Button {
        &self.imp().status_button
    }

    /// Leaves the welcome screen for the page that was open, with the banner above it.
    pub fn look_around(&self) {
        let imp = self.imp();
        imp.welcome_dismissed.set(true);
        let page = imp.last_page.get().or_else(|| Page::ALL.first().copied());
        if let Some(page) = page {
            self.show_page(page);
        }
    }

    /// What the button of the status banner does: shows the instructions again while read-only,
    /// and dismisses the note that the line isn't last otherwise.
    fn status_action(&self) {
        let imp = self.imp();
        let read_only = self.read_only_status().is_some();
        if read_only {
            imp.welcome_dismissed.set(false);
        } else {
            imp.note_dismissed.set(true);
        }
        self.follow_status();
    }

    /// The include status, if Sway Things is read-only.
    fn read_only_status(&self) -> Option<sway_things_core::include::IncludeStatus> {
        self.imp()
            .model
            .get()
            .and_then(Model::status)
            .filter(|status| !status.is_active())
    }

    /// Shows the welcome screen or the banner as the include status asks: the welcome screen
    /// while read-only (unless the user chose to look around), a banner with a way back to it,
    /// and once the line is there, a note if some of the user's lines come after it.
    fn follow_status(&self) {
        let imp = self.imp();
        let Some(status) = imp.model.get().and_then(Model::status) else {
            return;
        };
        if status.is_active() {
            if self.is_welcome_shown() {
                // The line is there: on to the page that was open.
                imp.welcome_dismissed.set(true);
                if let Some(page) = imp.last_page.get().or_else(|| Page::ALL.first().copied()) {
                    self.open_page(page);
                }
            }
            let note = !status.is_last() && !imp.note_dismissed.get();
            if note {
                imp.status_text.set_text(&status.explanation().translated());
                imp.status_button.set_label(tr(msg!("Dismiss")));
            }
            imp.status.set_reveal_child(note);
            return;
        }
        imp.welcome.update(&status);
        if imp.welcome_dismissed.get() {
            imp.status_text.set_text(tr(msg!(
                "Not set up yet. Add one line to your sway config to change settings."
            )));
            imp.status_button.set_label(tr(msg!("Show instructions")));
            imp.status.set_reveal_child(true);
        } else {
            imp.status.set_reveal_child(false);
            if !self.is_welcome_shown() {
                imp.scene.change_to(&imp.welcome);
                imp.page.set(None);
                // The keyboard starts on the welcome screen.
                GtkWindowExt::set_focus(self, Some(&imp.welcome.first_button()));
                imp.sidebar.unselect();
            }
        }
    }

    /// The banner of the safety net, and the close of the window while a change waits.
    fn build_safety_net(&self, model: &Model) {
        let imp = self.imp();
        imp.revert.set_label(tr(msg!("Revert")));
        imp.keep.set_label(tr(msg!("Keep")));
        imp.revert.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |_| model.revert()
        ));
        imp.keep.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |_| model.keep()
        ));
        let safety = crate::widgets::message::banner(
            crate::widgets::message::Kind::Warning,
            &imp.safety_text,
            &[&imp.revert, &imp.keep],
        );
        imp.safety.set_child(Some(&safety));
        model.connect_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.follow_safety_net()
        ));
        // A change that waits is reverted before the window closes.
        self.connect_close_request(|window| {
            let Some(model) = window.model() else {
                return glib::Propagation::Proceed;
            };
            if model.pending_change().is_none() {
                return glib::Propagation::Proceed;
            }
            window.imp().closing.set(true);
            model.revert();
            glib::Propagation::Stop
        });
    }

    /// Shows the banner of the safety net while a risky change waits, and closes the window if
    /// that was asked for once the change is reverted.
    fn follow_safety_net(&self) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else { return };
        let Some(pending) = model.pending_change() else {
            imp.safety.set_reveal_child(false);
            if let Some(tick) = imp.safety_tick.take() {
                tick.remove();
            }
            if imp.closing.replace(false) {
                // After the model has finished the revert that sent this.
                glib::idle_add_local_once(glib::clone!(
                    #[weak(rename_to = window)]
                    self,
                    move || window.close()
                ));
            }
            return;
        };
        let text = safety_text(model, &pending);
        imp.safety_text.set_text(&text);
        if imp.safety.reveals_child() {
            return;
        }
        imp.safety.set_reveal_child(true);
        // Revert has the focus, so a stray key press undoes the change instead of keeping it.
        GtkWindowExt::set_focus(self, Some(&imp.revert));
        imp.safety
            .announce(&text, gtk::AccessibleAnnouncementPriority::High);
        let tick = glib::timeout_add_local(
            Duration::from_millis(250),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    let imp = window.imp();
                    let model = imp.model.get();
                    if let Some((model, pending)) =
                        model.and_then(|model| Some((model, model.pending_change()?)))
                    {
                        imp.safety_text.set_text(&safety_text(model, &pending));
                        glib::ControlFlow::Continue
                    } else {
                        imp.safety_tick.take();
                        glib::ControlFlow::Break
                    }
                }
            ),
        );
        if let Some(old) = imp.safety_tick.replace(Some(tick)) {
            old.remove();
        }
    }

    /// The banner for changes that wait for a reload of sway, with its button that asks first.
    fn build_reload(&self, model: &Model) {
        let imp = self.imp();
        imp.reload_button.set_label(tr(msg!("Reload sway…")));
        imp.reload_button.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.confirm_reload()
        ));
        let reload = crate::widgets::message::banner(
            crate::widgets::message::Kind::Info,
            &imp.reload_text,
            &[&imp.reload_button],
        );
        imp.reload.set_child(Some(&reload));
        model.connect_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.follow_reload()
        ));
    }

    /// Shows the reload banner while changes wait for a reload of sway. Its button waits while a
    /// risky change waits, since a reload would put the stored value back.
    fn follow_reload(&self) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else { return };
        let count = model
            .waiting()
            .map_or(0, |waiting| waiting.until(Until::Reload).count());
        let active = model.status().is_some_and(|status| status.is_active());
        if count > 0 && active {
            imp.reload_text.set_text(&reload_text(count));
        }
        imp.reload.set_reveal_child(count > 0 && active);
        imp.reload_button
            .set_sensitive(model.pending_change().is_none());
    }

    /// Asks whether to reload sway, and reloads it on yes.
    fn confirm_reload(&self) {
        let Some(model) = self.imp().model.get() else {
            return;
        };
        let relogin: Vec<String> = model
            .waiting()
            .map(|waiting| {
                waiting
                    .until(Until::Relogin)
                    .filter_map(|change| Registry::builtin().get(change.key))
                    .map(|setting| tr(setting.title()).to_owned())
                    .collect()
            })
            .unwrap_or_default();
        let mut detail = tr(msg!(
            "Sway reads its config again. Open windows stay, the bars start again and exec_always \
             lines run again."
        ))
        .to_owned();
        if !relogin.is_empty() {
            let relogin_text = ntrf(
                msg_plural!(
                    "{settings} changed, which sway only reads at login. Until you log in again, \
                     sway reports its line as an error after the reload.",
                    "{settings} changed, which sway only reads at login. Until you log in again, \
                     sway reports their lines as an error after the reload."
                ),
                relogin.len(),
                &[("settings", &relogin.join(", "))],
            );
            detail = format!("{detail}\n\n{relogin_text}");
        }
        confirm(
            Some(self.upcast_ref()),
            (tr(msg!("Reload sway?")), &detail),
            tr(msg!("Reload")),
            Weight::Careful,
            glib::clone!(
                #[weak]
                model,
                move || model.reload_sway()
            ),
        );
    }

    /// Opens the window of "Show generated config", or brings it to the front, at the tab of
    /// `file` if given.
    pub fn show_generated(&self, file: Option<ConfigFile>) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else { return };
        let existing = imp.generated.borrow().clone();
        let generated = existing.unwrap_or_else(|| {
            let generated = GeneratedWindow::new(model);
            if let Some(app) = self.application() {
                generated.set_application(Some(&app));
            }
            generated.connect_close_request(glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_| {
                    window.imp().generated.take();
                    glib::Propagation::Proceed
                }
            ));
            imp.generated.replace(Some(generated.clone()));
            generated
        });
        if let Some(file) = file {
            generated.show_file(file);
        }
        generated.present();
    }

    /// The window of "Show generated config", if it is open.
    pub fn generated(&self) -> Option<GeneratedWindow> {
        self.imp().generated.borrow().clone()
    }

    /// The text of the reload banner, if it is shown.
    pub fn reload_banner(&self) -> Option<String> {
        let imp = self.imp();
        imp.reload
            .reveals_child()
            .then(|| imp.reload_text.text().to_string())
    }

    /// The button of the reload banner.
    pub fn reload_button(&self) -> &gtk::Button {
        &self.imp().reload_button
    }

    /// The text of the safety-net banner, if it is shown.
    pub fn safety_banner(&self) -> Option<String> {
        let imp = self.imp();
        imp.safety
            .reveals_child()
            .then(|| imp.safety_text.text().to_string())
    }

    /// The Keep button of the safety-net banner.
    pub fn keep_button(&self) -> &gtk::Button {
        &self.imp().keep
    }

    /// The Revert button of the safety-net banner.
    pub fn revert_button(&self) -> &gtk::Button {
        &self.imp().revert
    }

    /// Points the Bluetooth page at another bus than the system bus, for tests. Takes effect
    /// when the page is built next.
    pub fn use_bluetooth_bus(&self, bus: BluetoothBus) {
        self.imp()
            .services
            .change(|endpoints| endpoints.bluetooth = bus);
    }

    /// Points the Network page at another bus than the system bus, for tests. Takes effect when
    /// the page is built next.
    pub fn use_network_bus(&self, bus: NetworkBus) {
        self.imp()
            .services
            .change(|endpoints| endpoints.network = bus);
    }

    /// Points the Sound page at another sound server than the session's, for tests. Takes effect
    /// when the page is built next.
    pub fn use_sound_server(&self, server: SoundServer) {
        self.imp()
            .services
            .change(|endpoints| endpoints.sound = server);
    }

    /// Points Region & Time at another bus than the system bus, for tests. Takes effect when the
    /// page is built next.
    pub fn use_region_bus(&self, bus: sway_things_core::region::Bus) {
        self.imp()
            .services
            .change(|endpoints| endpoints.region = bus);
    }

    /// Points Printers & Scanners at another CUPS than this computer's, for tests. Takes effect
    /// when the page is built next.
    pub fn use_print_service(&self, service: PrintService) {
        self.imp()
            .services
            .change(|endpoints| endpoints.print = service);
    }

    /// Points Printers & Scanners at another SANE than this computer's, for tests. Takes effect
    /// when the page is built next.
    pub fn use_scan_service(&self, service: ScanService) {
        self.imp()
            .services
            .change(|endpoints| endpoints.scan = service);
    }

    /// Where Printers & Scanners finds CUPS; the About section asks it there too.
    pub fn print_service(&self) -> PrintService {
        self.imp().services.endpoints().print
    }

    /// Where the Sound page finds the sound server; the About section asks it there too.
    pub fn sound_server(&self) -> SoundServer {
        self.imp().services.endpoints().sound
    }

    /// Where the Bluetooth page finds BlueZ; the About section asks UPower there too.
    pub fn bluetooth_bus(&self) -> BluetoothBus {
        self.imp().services.endpoints().bluetooth
    }

    /// Where the Network page finds NetworkManager; the About section asks it there too.
    pub fn network_bus(&self) -> NetworkBus {
        self.imp().services.endpoints().network
    }

    /// The actions the pages ask the window for, so none of them reaches for it: show the
    /// generated config ([`crate::widgets::show_generated`]), open a link
    /// ([`crate::widgets::open_link`]), open the binding of a setting
    /// ([`crate::widgets::show_binding`]).
    fn build_actions(&self) {
        let show_generated = gtk::gio::ActionEntry::builder(SHOW_GENERATED)
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(|window: &Self, _, parameter| {
                let name = parameter
                    .and_then(glib::Variant::get::<String>)
                    .unwrap_or_default();
                let file = ConfigFile::ALL
                    .into_iter()
                    .find(|file| file.file_name() == name);
                window.show_generated(file);
            })
            .build();
        let open_link = gtk::gio::ActionEntry::builder(OPEN_LINK)
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(|window: &Self, _, parameter| {
                let Some(text) = parameter.and_then(glib::Variant::get::<String>) else {
                    return;
                };
                if let Ok(link) = Link::parse(&text, Registry::builtin()) {
                    window.open_link(&link);
                }
            })
            .build();
        let show_binding = gtk::gio::ActionEntry::builder(SHOW_BINDING)
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(|window: &Self, _, parameter| {
                if let Some(key) = parameter.and_then(glib::Variant::get::<String>) {
                    window.show_binding(&key);
                }
            })
            .build();
        let reload_sway = gtk::gio::ActionEntry::builder(RELOAD_SWAY)
            .activate(|window: &Self, _, _| window.confirm_reload())
            .build();
        let show_instructions = gtk::gio::ActionEntry::builder(SHOW_INSTRUCTIONS)
            .activate(|window: &Self, _, _| {
                if window.read_only_status().is_some() {
                    window.imp().welcome_dismissed.set(false);
                    window.follow_status();
                }
            })
            .build();
        self.add_action_entries([
            show_generated,
            open_link,
            show_binding,
            reload_sway,
            show_instructions,
        ]);
    }

    fn build_page(&self, page: Page) -> PageView {
        let model = self.imp().model.get();
        let build = || crate::widgets::build_page(page, model, &self.imp().services);
        match model {
            Some(model) => model.building(page, build),
            None => build(),
        }
    }

    /// Shows `message` in the banner above the page.
    pub fn show_problem(&self, message: &str) {
        let imp = self.imp();
        imp.banner_text.set_text(message);
        imp.banner.set_reveal_child(true);
    }

    /// The text of the banner above the page, if it is shown.
    pub fn problem(&self) -> Option<String> {
        let imp = self.imp();
        imp.banner
            .reveals_child()
            .then(|| imp.banner_text.text().to_string())
    }

    /// The settings of the window.
    pub fn model(&self) -> Option<&Model> {
        self.imp().model.get()
    }

    /// The open page.
    pub fn page(&self) -> Option<Page> {
        self.imp().page.get()
    }

    /// The sidebar.
    pub fn sidebar(&self) -> &Sidebar {
        &self.imp().sidebar
    }

    /// The widget beside the sidebar: the open page, or the welcome screen.
    pub fn content(&self) -> Option<gtk::Widget> {
        self.imp().scene.page()
    }

    /// Whether a page is still on its way.
    pub fn is_page_moving(&self) -> bool {
        self.imp().scene.is_moving()
    }

    /// What Esc on the page does: moves the focus back to the open page in the sidebar, or to its
    /// group's icon in a narrow window, or to the search result that was opened. Returns whether
    /// the focus was on the page.
    pub fn back_to_sidebar(&self) -> bool {
        let imp = self.imp();
        let on_page = GtkWindowExt::focus(self).is_some_and(|focus| focus.is_ancestor(&imp.scene));
        on_page && imp.sidebar.focus_selected()
    }
}

/// "1 change applies after sway reloads its config", or "N changes apply …".
fn reload_text(count: usize) -> String {
    ntrf(
        msg_plural!(
            "{count} change applies after sway reloads its config",
            "{count} changes apply after sway reloads its config"
        ),
        count,
        &[("count", &count)],
    )
}

/// "Keep the change to Section › Title? Reverting in N s", with the seconds rounded up. The
/// section says which type of device a title like "Enabled" is about; a change for one device
/// or output names it too ("Mouse › MX Master 3 › Enabled", "Display › Dell U2723QE (DP-4) ›
/// Resolution and refresh rate").
fn safety_text(model: &Model, pending: &Pending) -> String {
    let left = pending.countdown().remaining();
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    match pending.whole() {
        Some(Whole::Restore) => {
            return trf(
                msg!("Keep the restored settings? Reverting in {seconds} s"),
                &[("seconds", &seconds)],
            );
        }
        Some(Whole::Import) => {
            return trf(
                msg!("Keep the imported settings? Reverting in {seconds} s"),
                &[("seconds", &seconds)],
            );
        }
        None => {}
    }
    let device = pending.device().map(|identifier| {
        let output = || {
            let outputs = model.outputs()?;
            let output = outputs.get(identifier)?;
            Some(if output.label() == output.name() {
                output.label()
            } else {
                format!("{} ({})", output.label(), output.name())
            })
        };
        model
            .devices()
            .and_then(|devices| {
                devices
                    .get(identifier)
                    .map(|device| device.name().to_owned())
            })
            .or_else(output)
            .unwrap_or_else(|| identifier.to_owned())
    });
    let name = Registry::builtin().get(pending.key()).map_or_else(
        || pending.key().to_owned(),
        |setting| {
            let (section, title) = (tr(setting.section()), tr(setting.title()));
            let mut parts = vec![section];
            parts.extend(device.as_deref());
            if section != title {
                parts.push(title);
            }
            parts.join(" › ")
        },
    );
    trf(
        msg!("Keep the change to {setting}? Reverting in {seconds} s"),
        &[("setting", &name), ("seconds", &seconds)],
    )
}
