// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The main window: the sidebar and the page beside it.

use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::apply::{Pending, Whole};
use sway_things_core::hook_program::HookProgram;
use sway_things_core::live::Until;
use sway_things_core::registry::{ConfigFile, Link, Page, Registry};

use crate::i18n::{msg, msg_plural, ntrf, tr, trf};
use crate::model::Model;
use crate::names;
use crate::widgets::banners::text_of;
use crate::widgets::beneath::Beneath;
use crate::widgets::dialog::confirm;
use crate::widgets::{
    BluetoothBus, Endpoints, GeneratedWindow, NetworkBus, OPEN_LINK, PageView, PrintService,
    RELOAD_SWAY, SHOW_BINDING, SHOW_GENERATED, SHOW_HELPER, SHOW_INSTRUCTIONS, ScanService,
    Sidebar, SoundServer, Welcome, pickers,
};
use sway_things_ui::Message;
use sway_things_ui::ask::Weight;
use sway_things_ui::message::Kind;

/// The width below which only the icons of the sidebar stay, in pixels: the sidebar and the
/// widest of the pages side by side, wide enough that every row of the page has its controls
/// beside its text with the default fonts of Debian and of Arch Linux, which are
/// wider than most.
pub const NARROW_WIDTH: i32 = 960;

/// How long the closed window waits for what is still to be saved or reverted.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk::glib;
    use gtk::subclass::prelude::*;
    use sway_things_core::apply::Countdown;
    use sway_things_core::hook_program::HookProgram;
    use sway_things_core::registry::Page;

    use crate::model::Model;
    use crate::widgets::banners::Banners;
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
        /// The messages above the page.
        pub banners: Banners,
        /// The welcome screen while the include line is missing.
        pub welcome: Welcome,
        /// Whether the user chose to look around instead of the welcome screen.
        pub welcome_dismissed: Cell<bool>,
        pub status_button: gtk::Button,
        /// Whether the user dismissed the note that the line isn't last.
        pub note_dismissed: Cell<bool>,
        /// The `sway-things` that runs the hooks, as looked up last.
        pub hook_program: RefCell<Option<HookProgram>>,
        /// The version of it whose banner the user dismissed.
        pub hooks_dismissed: RefCell<Option<String>>,
        /// The page the window was opened directly at, as long as it shows no other one.
        pub opened_at: Cell<Option<Page>>,
        /// The page open last, to go back to from the welcome screen.
        pub last_page: Cell<Option<Page>>,
        /// Where the pages find the services of the system.
        pub services: Services,
        pub keep: gtk::Button,
        pub revert: gtk::Button,
        /// The countdown the banner of the safety net shows.
        pub countdown: Cell<Option<Countdown>>,
        /// Updates the seconds left while the banner is shown.
        pub safety_tick: RefCell<Option<glib::SourceId>>,
        /// Set when the window was asked to close while the model had something left to do: it is
        /// hidden, and closes once that is done.
        pub closing: Cell<bool>,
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
        imp.banners.problem.set_closable(tr(msg!("Dismiss")));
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
        imp.banners.status.add_button(&imp.status_button);

        self.build_actions();
        self.build_safety_net(model);
        crate::widgets::ask_to_keep_bar(self.upcast_ref(), &self.imp().banners.bar, model);
        self.build_reload(model);
        self.build_hooks();
        crate::theme::follow(model);

        imp.welcome.set_model(model);
        pickers::remember_format(model);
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
        // Scrolled away, a page is still seen beneath the round corners of a banner.
        imp.scene.set_overflow(gtk::Overflow::Visible);
        content.append(&Beneath::new(&imp.banners.stack(), &imp.scene));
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
        let escape = gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("Escape"),
            Some(gtk::CallbackAction::new(|widget, _| {
                widget
                    .downcast_ref::<Self>()
                    .is_some_and(Self::escape)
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

    /// Opens Helper Programs at the row of the program `name`, pointed to like the row of a link.
    pub fn show_helper(&self, name: &str) {
        let page = Page::HelperPrograms;
        self.show_page(page);
        if let Some(view) = self.view_of(page) {
            view.point_to_part(name);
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
            if let Some(row) = view.row_or_cause(setting.key()) {
                view.point_to(&row);
            } else {
                view.point_to_part(setting.key());
            }
        }
    }

    /// Opens what `link` points to for something outside the app, such as an item of a bar. If that
    /// opened the window too, Esc closes it ([`Window::escape`]) until it shows another page of
    /// the user's choice.
    pub fn open_from_outside(&self, link: &Link, is_new: bool) {
        let is_direct = is_new || self.is_opened_directly();
        self.open_link(link);
        self.imp().opened_at.set(is_direct.then(|| link.page()));
    }

    /// Whether the window was opened directly at the page it shows.
    pub fn is_opened_directly(&self) -> bool {
        self.imp().opened_at.get().is_some()
    }

    /// What Esc does: on the page it goes back to the sidebar, in the sidebar it ends the search. A
    /// window that was opened directly at its page is closed, once there is no search to end and no
    /// list of pages over the page. Returns whether it did anything.
    pub fn escape(&self) -> bool {
        let sidebar = self.sidebar();
        if self.is_opened_directly() && !sidebar.is_searching() && !sidebar.view().is_open() {
            self.close();
            return true;
        }
        self.back_to_sidebar() || sidebar.stop_search()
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
        if imp.opened_at.get() != Some(page) {
            imp.opened_at.set(None);
        }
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
        text_of(&self.imp().banners.status)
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
                let text = status.explanation().translated();
                imp.banners.status.set_text(&text);
                imp.status_button.set_label(tr(msg!("Dismiss")));
            }
            imp.banners.status.set_open(note);
            return;
        }
        imp.welcome.update(&status);
        if imp.welcome_dismissed.get() {
            imp.banners.status.set_text(tr(msg!(
                "Not set up yet. Add one line to your sway config to change settings."
            )));
            imp.status_button.set_label(tr(msg!("Show Instructions")));
            imp.banners.status.set_open(true);
        } else {
            imp.banners.status.set_open(false);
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
        imp.banners.safety.add_button(&imp.keep);
        imp.banners.safety.add_button(&imp.revert);
        model.connect_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.follow_safety_net()
        ));
        // What is on trial is reverted and everything is saved before the window closes.
        self.connect_close_request(|window| {
            if window.imp().closing.get() {
                return glib::Propagation::Stop;
            }
            // First: a field that loses the focus and a row that is hidden send what they hold.
            GtkWindowExt::set_focus(window, None::<&gtk::Widget>);
            window.set_visible(false);
            let Some(model) = window.model().filter(|model| !model.is_settled()) else {
                return glib::Propagation::Proceed;
            };
            window.imp().closing.set(true);
            model.settle();
            window.close_when_settled();
            glib::Propagation::Stop
        });
    }

    /// Keeps the window if it is closing: the user started the app again meanwhile.
    pub fn stay(&self) {
        self.imp().closing.set(false);
    }

    /// Closes the hidden window once its model has nothing left to do, or after [`CLOSE_LIMIT`]
    /// if something hangs.
    fn close_when_settled(&self) {
        let until = Instant::now() + CLOSE_LIMIT;
        glib::timeout_add_local(
            Duration::from_millis(20),
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if !window.imp().closing.get() {
                        return glib::ControlFlow::Break;
                    }
                    if let Some(model) = window.model().filter(|model| !model.is_settled()) {
                        if Instant::now() < until {
                            // The revert of a new bar, say, leaves something to save.
                            if !model.is_busy() {
                                model.settle();
                            }
                            return glib::ControlFlow::Continue;
                        }
                        glib::g_warning!(
                            "sway-things",
                            "closed before everything was saved or reverted"
                        );
                    }
                    window.destroy();
                    glib::ControlFlow::Break
                }
            ),
        );
    }

    /// Shows the banner of the safety net while a risky change waits.
    fn follow_safety_net(&self) {
        let imp = self.imp();
        let Some(model) = imp.model.get() else { return };
        let Some(pending) = model.pending_change() else {
            imp.banners.safety.set_open(false);
            imp.countdown.take();
            if let Some(tick) = imp.safety_tick.take() {
                tick.remove();
            }
            return;
        };
        let text = safety_text(model, &pending);
        let safety = &imp.banners.safety;
        safety.set_text(&text);
        safety.set_tooltip_text(safety_detail(model, &pending).as_deref());
        let countdown = pending.countdown();
        if imp.countdown.replace(Some(countdown)) != Some(countdown) {
            safety.count_down(Some(countdown.remaining()));
        }
        if safety.open() {
            return;
        }
        safety.set_open(true);
        // Revert has the focus, so a stray key press undoes the change instead of keeping it.
        GtkWindowExt::set_focus(self, Some(&imp.revert));
        sway_things_ui::announce(safety, &text, gtk::AccessibleAnnouncementPriority::High);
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
                        imp.banners.safety.set_text(&safety_text(model, &pending));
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

    /// The banner that another version of `sway-things` runs the hooks, until it is dismissed.
    fn build_hooks(&self) {
        let banner = &self.imp().banners.hooks;
        banner.set_closable(tr(msg!("Dismiss")));
        banner.connect_dismissed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                let imp = window.imp();
                let program = imp.hook_program.borrow();
                let version = program.as_ref().and_then(HookProgram::other_version);
                imp.hooks_dismissed.replace(version.map(str::to_owned));
            }
        ));
    }

    /// Says in a banner if `program`, the `sway-things` sway finds for its hooks, is another
    /// version than the app: it may drop settings it doesn't know. Nothing while no hook runs.
    pub fn set_hook_program(&self, program: Option<HookProgram>) {
        let imp = self.imp();
        let version = program.as_ref().and_then(HookProgram::other_version);
        let runs = || {
            let model = imp.model.get();
            model.is_some_and(|model| {
                model.status().is_some_and(|status| status.is_active()) && model.runs_hooks()
            })
        };
        let text = version
            .filter(|version| imp.hooks_dismissed.borrow().as_deref() != Some(*version))
            .filter(|_| runs())
            .zip(program.as_ref())
            .map(|(version, program)| {
                trf(
                    msg!(
                        "Sway runs {program} in version {version}, but this app is version \
                         {app_version}. Settings that one of them doesn't know may not work or \
                         get lost. Install the same version of both."
                    ),
                    &[
                        ("program", &program.path.display()),
                        ("version", &version),
                        ("app_version", &env!("CARGO_PKG_VERSION")),
                    ],
                )
            });
        let banner = &imp.banners.hooks;
        match text {
            Some(text) if !banner.open() => banner.say(Kind::Warning, &text),
            Some(text) => banner.set_text(&text),
            None => banner.set_open(false),
        }
        imp.hook_program.replace(program);
    }

    /// The banner that another version runs the hooks.
    pub fn hooks_banner(&self) -> &Message {
        &self.imp().banners.hooks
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
        imp.banners.reload.add_button(&imp.reload_button);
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
            imp.banners.reload.set_text(&reload_text(count));
        }
        imp.banners.reload.set_open(count > 0 && active);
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
        text_of(&self.imp().banners.reload)
    }

    /// The button of the reload banner.
    pub fn reload_button(&self) -> &gtk::Button {
        &self.imp().reload_button
    }

    /// The text of the safety-net banner, if it is shown.
    pub fn safety_banner(&self) -> Option<String> {
        text_of(&self.imp().banners.safety)
    }

    /// The banner that asks whether to keep a new bar.
    pub fn bar_banner(&self) -> &Message {
        &self.imp().banners.bar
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
    /// ([`crate::widgets::show_binding`]), show the row of a program
    /// ([`crate::widgets::show_helper`]).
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
        let show_helper = gtk::gio::ActionEntry::builder(SHOW_HELPER)
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate(|window: &Self, _, parameter| {
                if let Some(name) = parameter.and_then(glib::Variant::get::<String>) {
                    window.show_helper(&name);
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
            show_helper,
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
        self.imp().banners.problem.say(Kind::Error, message);
    }

    /// The text of the banner above the page, if it is shown.
    pub fn problem(&self) -> Option<String> {
        text_of(&self.imp().banners.problem)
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

    /// What [`Window::escape`] does on the page: moves the focus back to the open page in the
    /// sidebar, or to its group's icon in a narrow window, or to the search result that was opened.
    /// Returns whether the focus was on the page.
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

/// The name of the input device `identifier`, if it is one.
fn device_name(model: &Model, identifier: &str) -> Option<String> {
    let devices = model.devices()?;
    Some(devices.get(identifier)?.name().to_owned())
}

/// The whole name of the display the change that waits is for: the tooltip of the question, which
/// has only the short one.
fn safety_detail(model: &Model, pending: &Pending) -> Option<String> {
    let outputs = model.outputs()?;
    let output = outputs.get(pending.device()?)?;
    Some(if output.label() == output.name() {
        output.label()
    } else {
        format!("{} ({})", output.label(), output.name())
    })
}

/// "Keep the change to Section › Title? Reverting in N s", with the seconds rounded up. The
/// section says which type of device a title like "Enabled" is about; a change for one device
/// or output names it too ("Mouse › MX Master 3 › Enabled", "Display › Dell › Resolution and
/// refresh rate"), an output by the short name of its tile.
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
            Some(crate::widgets::displays_short_label(
                model.outputs()?.get(identifier)?,
            ))
        };
        device_name(model, identifier)
            .or_else(output)
            .unwrap_or_else(|| identifier.to_owned())
    });
    let name = Registry::builtin().get(pending.key()).map_or_else(
        || pending.key().to_owned(),
        |setting| names::with_place(setting, device.as_deref()),
    );
    trf(
        msg!("Keep the change to {setting}? Reverting in {seconds} s"),
        &[("setting", &name), ("seconds", &seconds)],
    )
}
