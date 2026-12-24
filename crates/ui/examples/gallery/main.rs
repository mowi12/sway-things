// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The gallery: every component of `sway-things-ui` in every state, to judge it before a page uses
//! it. Start it with `just gallery`.
//!
//! Everything it shows is made up. It reads and changes no setting and talks to no service; only a
//! click on the button that picks a color from the screen takes a picture of it, with grim. The
//! stylesheets are read from `crates/ui/src/css/` and again whenever one of them is saved. The tools
//! at the side keep their own look, so they never move or change with what is shown.

mod controls;
mod find;
mod item;
mod messages;
mod page;
mod pickers;
mod screen;
mod sidebar;
mod states;
mod tools;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use sway_things_core::command::Color;
use sway_things_ui::message::{Kind, Placement};
use sway_things_ui::style::{self, Sheet};
use sway_things_ui::tokens::Wishes;
use sway_things_ui::{Message, motion};

/// How the made-up system answers a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// At once, like a setting of sway.
    Instant,
    /// After a moment.
    Slow,
    /// After a moment, with an error.
    Fails,
}

impl Answer {
    /// How long it takes.
    pub const WAIT: Duration = Duration::from_millis(2500);
}

/// The names of the pages, in their order.
const PAGES: [&str; 6] = [
    "Sample page",
    "Sidebar",
    "Controls",
    "Pickers",
    "Messages",
    "Every state",
];

/// How long a risky change waits to be kept, and a note stays.
const KEEP: u32 = 10;

/// A risky change that waits: what hears whether it is kept, and its timer.
struct Risk {
    decided: Box<dyn Fn(bool)>,
    timer: glib::SourceId,
}

/// A button that can't be used while a risky change waits, and whether it can be otherwise.
type Waits = (glib::WeakRef<gtk::Button>, Rc<Cell<bool>>);

/// What is shown, and what the tools at the side say about it.
pub struct Stage {
    /// What has the look: everything but the tools.
    shown: gtk::Box,
    banner: Message,
    note: Message,
    note_timer: RefCell<Option<glib::SourceId>>,
    waits: RefCell<Vec<Waits>>,
    risk: RefCell<Option<Risk>>,
    sheet: Sheet,
    wishes: Cell<Wishes>,
    slow_motion: Cell<bool>,
    /// The size of the text, in percent.
    text_size: Cell<u32>,
    answer: Cell<Answer>,
    /// Watch the stylesheets for as long as the window is open.
    monitors: RefCell<Vec<gio::FileMonitor>>,
}

impl Stage {
    /// Where the stylesheets of the library and of the gallery are.
    fn directories() -> [PathBuf; 2] {
        let library = Path::new(env!("CARGO_MANIFEST_DIR"));
        [library.join("src/css"), library.join("examples/gallery")]
    }

    /// Shows the look again, from the files as they are now.
    fn refresh(&self) {
        let wishes = self.wishes.get();
        motion::set_slowdown(if self.slow_motion.get() { 5.0 } else { 1.0 });
        let [library, gallery] = Self::directories();
        let read = |name: &str| std::fs::read_to_string(library.join(name));
        let rules: Result<Vec<String>, _> = style::FILES.into_iter().map(read).collect();
        let own = std::fs::read_to_string(gallery.join("gallery.css"));
        if let (Ok(rules), Ok(own)) = (rules, own) {
            let rules = format!(
                "{}\n{own}\n.{} {{ font-size: {}%; }}\n",
                states::forced(&rules.concat()),
                style::ROOT,
                self.text_size.get()
            );
            self.sheet.show_with(wishes, &rules);
        } else {
            // Started somewhere else than in the repository.
            self.sheet.show(wishes);
        }
        if let Some(settings) = gtk::Settings::default() {
            follow_scheme(&settings, wishes.dark);
        }
    }

    /// Greys `button` out while a risky change waits, as it would offer to undo something at the
    /// same time. Otherwise it is greyed out unless it is `usable`.
    pub fn not_while_risky(&self, button: &gtk::Button, usable: Rc<Cell<bool>>) {
        self.waits.borrow_mut().push((button.downgrade(), usable));
    }

    /// Whether a risky change waits.
    pub fn is_risky(&self) -> bool {
        self.risk.borrow().is_some()
    }

    fn let_wait(&self, waits: bool) {
        for (button, usable) in self.waits.borrow().iter() {
            let Some(button) = button.upgrade() else {
                continue;
            };
            button.set_sensitive(!waits && usable.get());
            let why = waits.then_some("Keep or revert the change first");
            button.set_tooltip_text(why);
        }
    }

    /// Says `text` over the bottom of the page for a while, with a way back.
    pub fn note(self: &Rc<Self>, text: &str) {
        self.note.say(Kind::Plain, text);
        let stage = Rc::downgrade(self);
        let timer = glib::timeout_add_seconds_local_once(KEEP, move || {
            if let Some(stage) = stage.upgrade() {
                stage.note_timer.take();
                stage.note.set_open(false);
            }
        });
        if let Some(old) = self.note_timer.replace(Some(timer)) {
            old.remove();
        }
    }

    /// Asks above the page whether a risky change is kept, and says it to `decided`. Without an
    /// answer it isn't.
    pub fn risky(self: &Rc<Self>, decided: impl Fn(bool) + 'static) {
        self.decide(false);
        self.note.set_open(false);
        self.let_wait(true);
        let text = |left: u32| {
            format!("Keep the change to Displays › Built-in display? It goes back in {left} s.")
        };
        self.banner.say(Kind::Warning, &text(KEEP));
        self.banner
            .count_down(Some(Duration::from_secs(u64::from(KEEP))));
        let left = Cell::new(KEEP);
        let stage = Rc::downgrade(self);
        let timer = glib::timeout_add_seconds_local(1, move || {
            let Some(stage) = stage.upgrade() else {
                return glib::ControlFlow::Break;
            };
            left.set(left.get().saturating_sub(1));
            if left.get() > 0 {
                stage.banner.set_text(&text(left.get()));
                return glib::ControlFlow::Continue;
            }
            // The timer ends with this call.
            if let Some(risk) = stage.risk.take() {
                stage.banner.set_open(false);
                (risk.decided)(false);
                stage.let_wait(false);
            }
            glib::ControlFlow::Break
        });
        self.risk.replace(Some(Risk {
            decided: Box::new(decided),
            timer,
        }));
    }

    /// Ends the wait of a risky change, if there is one.
    fn decide(self: &Rc<Self>, kept: bool) {
        if let Some(risk) = self.risk.take() {
            risk.timer.remove();
            self.banner.set_open(false);
            (risk.decided)(kept);
            self.let_wait(false);
        }
    }

    fn change(&self, change: impl FnOnce(&mut Wishes)) {
        let mut wishes = self.wishes.get();
        change(&mut wishes);
        self.wishes.set(wishes);
        self.refresh();
    }

    /// Answers a change after a while, or at once: calls `done` with whether it worked.
    pub fn answer(&self, done: impl FnOnce(bool) + 'static) -> Option<glib::SourceId> {
        match self.answer.get() {
            Answer::Instant => {
                done(true);
                None
            }
            answer => Some(glib::timeout_add_local_once(Answer::WAIT, move || {
                done(answer != Answer::Fails);
            })),
        }
    }
}

/// GTK's own theme in light or dark, for the parts the stylesheet leaves to it.
fn follow_scheme(settings: &gtk::Settings, dark: bool) {
    let scheme = settings
        .find_property("gtk-interface-color-scheme")
        .and_then(|property| glib::EnumClass::with_type(property.value_type()))
        .and_then(|values| values.to_value_by_nick(if dark { "dark" } else { "light" }));
    if let Some(scheme) = scheme {
        settings.set_property_from_value("gtk-interface-color-scheme", &scheme);
    } else {
        settings.set_gtk_application_prefer_dark_theme(dark);
    }
}

fn build(app: &gtk::Application) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    if let Some(settings) = gtk::Settings::default() {
        // GTK's own theme as the base, whatever the desktop uses. For this process only.
        settings.set_gtk_theme_name(Some("Default"));
    }
    let sheet = Sheet::install(&display);
    sheet.provider().connect_parsing_error(|_, section, error| {
        eprintln!("gallery: {}: {error}", section.to_str());
    });
    let shown = gtk::Box::new(gtk::Orientation::Vertical, 0);
    shown.add_css_class(style::ROOT);
    shown.set_hexpand(true);
    let stage = Rc::new(Stage {
        shown,
        banner: Message::new(Kind::Warning, Placement::Banner, ""),
        note: Message::new(Kind::Plain, Placement::Note, ""),
        note_timer: RefCell::default(),
        waits: RefCell::default(),
        risk: RefCell::default(),
        sheet,
        wishes: Cell::new(Wishes {
            dark: true,
            high_contrast: false,
            accent: Color::rgb(0x28, 0x55, 0x77),
        }),
        slow_motion: Cell::new(false),
        text_size: Cell::new(100),
        answer: Cell::new(Answer::Slow),
        monitors: RefCell::default(),
    });
    // The app's own icons, from its resources.
    let icons =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../gui/resources/icons/scalable/actions");
    gtk::IconTheme::for_display(&display).add_search_path(icons);
    stage.refresh();
    watch(&stage);
    add_tools_style(&display);

    let banner_buttons = [("Keep", true), ("Revert", false)].map(|(name, kept)| {
        let button = gtk::Button::with_label(name);
        button.connect_clicked(glib::clone!(
            #[strong]
            stage,
            move |_| stage.decide(kept)
        ));
        button
    });
    for button in &banner_buttons {
        stage.banner.add_button(button);
    }
    stage.banner.set_margin_top(12);
    stage.banner.set_margin_start(28);
    stage.banner.set_margin_end(28);
    let undo = gtk::Button::with_label("Undo");
    undo.connect_clicked(glib::clone!(
        #[strong]
        stage,
        move |_| stage.note.set_open(false)
    ));
    stage.note.add_button(&undo);
    stage.note.set_closable("Dismiss");
    stage.note.set_halign(gtk::Align::Center);
    stage.note.set_valign(gtk::Align::End);

    let pages = gtk::Stack::new();
    let shown = [
        page::page(&stage),
        sidebar::page(),
        controls::page(),
        pickers::page(),
        messages::page(&stage),
        states::states(),
    ];
    for (name, page) in PAGES.into_iter().zip(shown) {
        let scroller = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&page)
            .build();
        pages.add_named(&scroller, Some(name));
    }
    let overlay = gtk::Overlay::builder().child(&pages).build();
    overlay.add_overlay(&stage.note);
    stage.shown.append(&stage.banner);
    stage.shown.append(&overlay);

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&stage.shown);
    body.append(&tools(&stage, &pages));
    gtk::ApplicationWindow::builder()
        .application(app)
        .title("Sway Things Gallery")
        .default_width(1360)
        .default_height(860)
        .child(&body)
        .build()
        .present();
}

/// The tools at the side: which page is shown, and how.
fn tools(stage: &Rc<Stage>, pages: &gtk::Stack) -> gtk::ScrolledWindow {
    let show = tools::choice(&PAGES, 0, {
        let pages = pages.clone();
        move |index| {
            if let Some(name) = PAGES.get(index) {
                pages.set_visible_child_name(name);
            }
        }
    });
    show.set_orientation(gtk::Orientation::Vertical);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 14);
    column.append(&tools::titled("Show", &show));
    column.append(&tools::preview(stage));
    let tools = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .width_request(340)
        .hexpand(false)
        .child(&column)
        .build();
    tools.add_css_class("tools");
    tools
}

/// The style of the tools: built in, as nobody tunes it.
fn add_tools_style(display: &gdk::Display) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("tools.css"));
    gtk::style_context_add_provider_for_display(
        display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
    );
}

/// Loads the stylesheets again when one of them changes.
fn watch(stage: &Rc<Stage>) {
    for directory in Stage::directories() {
        let monitor = gio::File::for_path(directory)
            .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE);
        let Ok(monitor) = monitor else {
            continue;
        };
        monitor.connect_changed(glib::clone!(
            #[weak]
            stage,
            move |_, _, _, event| {
                if event == gio::FileMonitorEvent::ChangesDoneHint {
                    stage.refresh();
                }
            }
        ));
        stage.monitors.borrow_mut().push(monitor);
    }
}

fn main() -> glib::ExitCode {
    // A window of its own each time, and nothing on the session bus.
    let app = gtk::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(build);
    app.run()
}
