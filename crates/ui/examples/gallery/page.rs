// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A page as the app would show it, with a sidebar, rows that work and the arrangement of the
//! displays: how the components look together.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::message::Kind;
use sway_things_ui::tip::empty;
use sway_things_ui::{Field, Glide, Message, Search, Slider, Switch, WaitButton, choices};

use super::Stage;
use super::find::{name_of, results};
use super::item::{add_badge, add_message, badge, card, content, folding, label, problem, row};

/// A switch the made-up system answers. A second click takes the change back, and the system then
/// needs a moment to cancel.
fn answered_switch(stage: &Rc<Stage>, switch: &Switch, problem: &Message) {
    let running: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let stage = Rc::clone(stage);
    let problem = problem.clone();
    switch.connect_state_set(move |switch, on| {
        problem.set_open(false);
        if let Some(source) = running.take() {
            source.remove();
        }
        let before = switch.state();
        let canceled = on == before;
        let source = stage.answer(glib::clone!(
            #[weak]
            switch,
            #[weak]
            problem,
            #[strong]
            running,
            move |worked| {
                running.take();
                switch.set_state(if worked || canceled { on } else { before });
                if !worked && !canceled {
                    problem.say(Kind::Error, "Couldn't connect. The server didn't answer.");
                }
            }
        ));
        running.replace(source);
        glib::Propagation::Stop
    });
}

/// A button that connects and disconnects. When it fails, `next` is the way on.
fn answered_button(stage: &Rc<Stage>, button: &WaitButton, problem: &Message, next: &gtk::Button) {
    let connected = Rc::new(Cell::new(false));
    let running: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let stage = Rc::clone(stage);
    // The next step is taken as the right password.
    let fixed = Rc::new(Cell::new(false));
    next.connect_clicked(glib::clone!(
        #[weak]
        button,
        #[strong]
        fixed,
        move |_| {
            fixed.set(true);
            button.emit_clicked();
        }
    ));
    let problem = problem.clone();
    button.connect_clicked(move |button| {
        let name = |connected: bool| if connected { "Disconnect" } else { "Connect" };
        problem.set_open(false);
        // A click while it waits cancels.
        if button.is_waiting() {
            if let Some(source) = running.take() {
                source.remove();
            }
            button.finish(name(connected.get()));
            return;
        }
        button.begin();
        let source = stage.answer(glib::clone!(
            #[weak]
            button,
            #[weak]
            problem,
            #[strong]
            connected,
            #[strong]
            running,
            #[strong]
            fixed,
            move |worked| {
                running.take();
                let worked = worked || fixed.take();
                connected.set(connected.get() != worked);
                button.finish(name(connected.get()));
                if !worked {
                    problem.say(Kind::Error, "Couldn't connect. The password is wrong.");
                }
            }
        ));
        running.replace(source);
    });
}

/// Several lines, such as the arguments of a program.
fn lines_row() -> gtk::Box {
    let buffer = gtk::TextBuffer::new(None);
    buffer.set_text("--format\n%H:%M");
    let field = sway_things_ui::field::lines(&buffer, "Arguments", 72);
    field.set_size_request(220, -1);
    row("Arguments", "One per line", "", &field)
}

/// A name that can't have spaces: the message goes by itself once it is right.
fn name_row() -> gtk::Box {
    let entry = gtk::Entry::builder()
        .placeholder_text("thinkpad")
        .width_chars(18)
        .build();
    let item = row(
        "Name on the network",
        "Other computers see it",
        "",
        &Field::new(&entry),
    );
    let message = Message::new(Kind::Error, sway_things_ui::message::Placement::Row, "");
    message.set_about(&entry);
    add_message(&item, &message);
    entry.connect_changed(move |entry| {
        let wrong = entry.text().contains(' ');
        if !wrong {
            entry.remove_css_class("error");
            message.set_open(false);
        } else if !message.open() {
            entry.add_css_class("error");
            message.say(Kind::Error, "A name can't have spaces. Use - instead.");
        }
    });
    item
}

fn sidebar(pages: &gtk::Stack) -> gtk::Box {
    let list = gtk::ListBox::new();
    list.add_css_class("st-nav");
    for (icon, name) in [
        ("input-mouse-symbolic", "Mouse & Touchpad"),
        ("input-keyboard-symbolic", "Keyboard"),
        ("audio-volume-high-symbolic", "Sound"),
        ("network-wireless-symbolic", "Network"),
        ("bluetooth-active-symbolic", "Bluetooth"),
        ("video-display-symbolic", "Displays"),
        ("preferences-desktop-wallpaper-symbolic", "Wallpaper"),
        ("preferences-system-notifications-symbolic", "Notifications"),
    ] {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        line.append(&gtk::Image::from_icon_name(icon));
        line.append(&gtk::Label::new(Some(name)));
        list.append(&line);
    }
    list.connect_row_selected(glib::clone!(
        #[weak]
        pages,
        move |_, row| {
            let name = row.map(name_of).unwrap_or_default();
            if pages.child_by_name(&name).is_some() {
                pages.set_visible_child_name(&name);
            } else {
                pages.set_visible_child_name("");
            }
        }
    ));
    list.select_row(list.row_at_index(3).as_ref());
    let texts = [
        "Search settings",
        "Try “pointer speed”",
        "Try “scrolling”",
        "Try “cursor”",
    ];
    let search = Search::new(&texts, "Clear");
    let side = gtk::Box::new(gtk::Orientation::Vertical, 10);
    side.add_css_class("st-sidebar");
    side.set_width_request(220);
    side.append(&search);
    side.append(&results(&search, &list, &Glide::new(&list), pages));
    side
}

/// A value of a page: whether it isn't the default, and how it gets that again.
struct Value {
    is_changed: Box<dyn Fn() -> bool>,
    reset: Box<dyn Fn()>,
}

/// The button that resets a page. It is always there, but greyed out while nothing is changed.
struct Reset {
    stage: Rc<Stage>,
    button: gtk::Button,
    values: RefCell<Vec<Value>>,
    usable: Rc<Cell<bool>>,
}

impl Reset {
    fn new(stage: &Rc<Stage>) -> Rc<Self> {
        let button = gtk::Button::with_label("Reset Page");
        button.set_valign(gtk::Align::Start);
        button.set_sensitive(false);
        let reset = Rc::new(Self {
            stage: Rc::clone(stage),
            button,
            values: RefCell::default(),
            usable: Rc::default(),
        });
        stage.not_while_risky(&reset.button, Rc::clone(&reset.usable));
        reset.button.connect_clicked(glib::clone!(
            #[weak]
            reset,
            move |_| {
                let changed = reset.changed();
                for value in reset.values.borrow().iter() {
                    (value.reset)();
                }
                reset.stage.note(&match changed {
                    1 => "1 setting of this page was reset.".to_owned(),
                    more => format!("{more} settings of this page were reset."),
                });
            }
        ));
        reset
    }

    /// How many values aren't the default.
    fn changed(&self) -> usize {
        let values = self.values.borrow();
        values.iter().filter(|value| (value.is_changed)()).count()
    }

    fn follow(&self) {
        self.usable.set(self.changed() > 0);
        self.button
            .set_sensitive(self.usable.get() && !self.stage.is_risky());
    }

    /// Counts the property `name` of `widget`, whose value now is its default.
    fn add(self: &Rc<Self>, widget: &impl IsA<glib::Object>, name: &str) {
        let object = widget.upcast_ref::<glib::Object>();
        let default = object.property_value(name);
        // Values can't be compared, but their texts can.
        let text = |value: &glib::Value| format!("{value:?}");
        let (before, property) = (text(&default), name.to_owned());
        let is_changed = glib::clone!(
            #[weak]
            object,
            #[upgrade_or]
            false,
            move || text(&object.property_value(&property)) != before
        );
        let property = name.to_owned();
        let reset = glib::clone!(
            #[weak]
            object,
            move || object.set_property_from_value(&property, &default)
        );
        self.values.borrow_mut().push(Value {
            is_changed: Box::new(is_changed),
            reset: Box::new(reset),
        });
        let all = Rc::clone(self);
        object.connect_notify_local(Some(name), move |_, _| all.follow());
    }
}

fn header(reset: &Reset, title: &str, about: &str) -> gtk::Box {
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 4);
    texts.set_hexpand(true);
    texts.append(&label(title, "st-title"));
    texts.append(&label(about, "st-dim"));
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    header.append(&texts);
    header.append(&reset.button);
    header
}

/// A scale from -1 to 1 for a [`slider`].
pub fn scale() -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, -1.0, 1.0, 0.01);
    scale.set_width_request(260);
    scale.set_value(0.2);
    scale
}

/// `scale` with its value on the handle and a mark in the middle.
pub fn slider(scale: &gtk::Scale) -> Slider {
    let slider = Slider::new(scale, |value| format!("{value:.2}"));
    slider.set_mark(0.0);
    slider
}

/// The displays on their canvas: one picked, one on, one off.
fn displays() -> gtk::Box {
    let canvas = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    canvas.add_css_class("st-canvas");
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    inner.set_halign(gtk::Align::Center);
    inner.set_hexpand(true);
    let mut group: Option<gtk::ToggleButton> = None;
    for (number, name, detail, width, height) in [
        ("1", "Samsung", "2560 × 1440", 160, 96),
        ("2", "Samsung", "2560 × 1440", 160, 96),
        ("3", "Built-in", "Off", 116, 72),
    ] {
        let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
        texts.set_valign(gtk::Align::Center);
        let badge = gtk::Label::new(Some(number));
        badge.add_css_class("st-number");
        badge.set_halign(gtk::Align::Center);
        texts.append(&badge);
        texts.append(&gtk::Label::new(Some(name)));
        texts.append(&gtk::Label::new(Some(detail)));
        let tile = gtk::ToggleButton::builder()
            .child(&texts)
            .width_request(width)
            .height_request(height)
            .valign(gtk::Align::End)
            .build();
        tile.add_css_class("st-tile");
        if detail == "Off" {
            tile.add_css_class("off");
        }
        tile.set_group(group.as_ref());
        tile.set_active(group.is_none());
        inner.append(&tile);
        group.get_or_insert(tile);
    }
    canvas.append(&inner);
    canvas
}

/// The connections, whose errors show at their rows.
fn connections(stage: &Rc<Stage>) -> gtk::Box {
    let vpn = Switch::new();
    let vpn_row = row("Office", "VPN, WireGuard", "", &vpn);
    let wrong = problem(&vpn);
    answered_switch(stage, &vpn, &wrong);
    add_message(&vpn_row, &wrong);

    let connect = WaitButton::new("Connect");
    let wifi_row = row("Café Müller", "Secured, strong signal", "", &connect);
    let wrong = problem(&connect);
    let next = gtk::Button::with_label("Enter Password…");
    wrong.add_button(&next);
    answered_button(stage, &connect, &wrong, &next);
    add_message(&wifi_row, &wrong);
    card(&[vpn_row, wifi_row, name_row(), lines_row()])
}

/// Turning the display off is a risky change: it goes back unless it is kept.
fn risky_row(stage: &Rc<Stage>) -> gtk::Box {
    let switch = Switch::new();
    switch.set_active(true);
    let item = row(
        "Built-in display",
        "Goes back by itself unless you keep it",
        "output eDP-1 enable",
        &switch,
    );
    // Set while the switch goes back by itself.
    let reverting = Rc::new(Cell::new(false));
    switch.connect_active_notify(glib::clone!(
        #[strong]
        stage,
        move |switch| {
            if reverting.get() {
                return;
            }
            stage.risky(glib::clone!(
                #[weak]
                switch,
                #[strong]
                reverting,
                move |kept| {
                    if !kept {
                        reverting.set(true);
                        switch.set_active(!switch.active());
                        reverting.set(false);
                    }
                }
            ));
        }
    ));
    item
}

/// The rows of another page, with a title and a hint each, below the headings of their sections.
type Sections = &'static [(&'static str, &'static [(&'static str, &'static str)])];

const MOUSE: Sections = &[
    (
        "Mouse",
        &[
            ("Left-handed", "Swaps the left and the right button"),
            (
                "Middle click with both buttons",
                "Press left and right at once",
            ),
            ("Scroll by lines", "Off scrolls by pages"),
            (
                "Scroll while a button is held",
                "Moving the mouse then scrolls",
            ),
        ],
    ),
    (
        "Touchpad",
        &[
            ("Tap to click", "One finger clicks, two click right"),
            ("Tap and drag", "Tap, then hold and move"),
            ("Keep dragging", "Lifting the finger shortly doesn't let go"),
            ("Off while typing", "So the palm moves nothing"),
            ("Scroll with two fingers", ""),
            ("Scroll at the edge", ""),
            ("Off with a mouse", "While one is plugged in"),
        ],
    ),
    (
        "Cursor",
        &[
            ("Large cursor", "Twice as large"),
            ("Hide the cursor while typing", ""),
            (
                "Hide the cursor after a while",
                "It comes back when it moves",
            ),
            (
                "Cursor follows the focus",
                "It jumps to the window you switch to",
            ),
        ],
    ),
];

const KEYBOARD: Sections = &[
    (
        "Typing",
        &[
            ("Repeat keys", "While they are held"),
            ("Num Lock at the start", ""),
            ("Caps Lock is another Ctrl", ""),
        ],
    ),
    (
        "Layouts",
        &[
            ("One layout for all windows", "Off remembers it per window"),
            ("Switch with both Shift keys", ""),
        ],
    ),
];

/// A page with switches.
fn switches(stage: &Rc<Stage>, title: &str, about: &str, sections: Sections) -> gtk::Box {
    let content = content();
    let reset = Reset::new(stage);
    content.append(&header(&reset, title, about));
    for (heading, rows) in sections {
        let rows: Vec<gtk::Box> = rows
            .iter()
            .map(|(name, hint)| {
                let switch = Switch::new();
                reset.add(&switch, "active");
                row(name, hint, "", &switch)
            })
            .collect();
        content.append(&folding(heading, &[card(&rows).upcast_ref()]));
    }
    content
}

/// The page.
pub fn page(stage: &Rc<Stage>) -> gtk::Box {
    let instant = Switch::new();
    instant.set_active(true);
    let scrolling = row(
        "Natural scrolling",
        "Content moves with your fingers, like on a phone",
        "natural_scroll enabled",
        &instant,
    );
    add_badge(
        &scrolling,
        &badge("dialog-warning-symbolic", "Your config wins", "attention"),
    );
    let modes = gtk::DropDown::from_strings(&["Adaptive", "Flat", "As the device says"]);
    choices(&modes);
    let speed = scale();
    let reset = Reset::new(stage);
    reset.add(&instant, "active");
    reset.add(&speed.adjustment(), "value");
    reset.add(&modes, "selected");
    let pointer = card(&[
        scrolling,
        row(
            "Pointer speed",
            "Double-click the number to type another one",
            "pointer_accel 0.2",
            &slider(&speed),
        ),
        row(
            "Acceleration",
            "Adaptive moves farther the faster you move",
            "accel_profile adaptive",
            &modes,
        ),
    ]);
    let content = content();
    content.append(&header(&reset, "Network", "Wi-Fi, cables and VPNs"));
    content.append(&folding("Connections", &[connections(stage).upcast_ref()]));
    content.append(&folding("Pointer", &[pointer.upcast_ref()]));
    content.append(&folding(
        "Arrangement",
        &[
            displays().upcast_ref(),
            card(&[risky_row(stage)]).upcast_ref(),
        ],
    ));
    let mouse = switches(
        stage,
        "Mouse & Touchpad",
        "Buttons, scrolling and the cursor",
        MOUSE,
    );
    let keyboard = switches(stage, "Keyboard", "Keys and layouts", KEYBOARD);
    let nothing = empty(
        "applications-graphics-symbolic",
        "Not part of this sample",
        "Mouse & Touchpad, Keyboard and Network have rows",
    );
    let pages = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(150)
        .hexpand(true)
        .build();
    pages.add_named(&nothing, Some(""));
    for (name, content) in [
        ("Mouse & Touchpad", mouse),
        ("Keyboard", keyboard),
        ("Network", content),
    ] {
        // Each keeps its place, and the sidebar stays.
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&content)
            .build();
        pages.add_named(&scroller, Some(name));
    }
    let page = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    page.append(&sidebar(&pages));
    page.append(&pages);
    page
}
