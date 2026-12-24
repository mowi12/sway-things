// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The controls of a page: what is picked, typed or dragged, bars, menus, and icons that change.

use std::cell::Cell;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::ask::{Question, Weight, ask, choose, tell};
use sway_things_ui::glyph::Shape;
use sway_things_ui::number::{Names, number};
use sway_things_ui::{
    Check, Folding, Glyph, Meter, Password, Radio, Segments, Switch, Toggle, appear, choices,
    fades_in, open_inward, tabs, tabs_and_pages,
};

use super::item::{card, content, label, row, section};
use super::page::{scale, slider};

fn radios() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    let first = Radio::new("Every display", None);
    let second = Radio::new("Only this one", Some(&first));
    first.set_active(true);
    line.append(&first);
    line.append(&second);
    line
}

fn sizes() -> Segments {
    let sizes = Segments::new(&["Small", "Medium", "Large"]);
    sizes.show(None);
    if let Some(large) = sizes.option(2) {
        large.set_sensitive(false);
        large.set_tooltip_text(Some("Doesn't fit the screen"));
    }
    sizes
}

/// A value with its way back to the default beside the title, once it isn't the default.
fn way_back() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label("Natural scrolling", "st-name");
    let reset = gtk::Button::from_icon_name("edit-undo-symbolic");
    reset.add_css_class("flat");
    reset.set_tooltip_text(Some("Reset to default"));
    reset.set_visible(false);
    fades_in(&reset);
    let switch = Switch::new();
    switch.set_valign(gtk::Align::Center);
    switch.update_property(&[gtk::accessible::Property::Label("Natural scrolling")]);
    switch.connect_active_notify(glib::clone!(
        #[weak]
        reset,
        move |switch| reset.set_visible(switch.active())
    ));
    reset.connect_clicked(glib::clone!(
        #[weak]
        switch,
        move |_| switch.set_active(false)
    ));
    // As tall as the button, so the line keeps its height.
    line.set_size_request(-1, 36);
    line.append(&switch);
    line.append(&title);
    line.append(&reset);
    line
}

/// Buttons that stay pressed.
fn toggles() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let speaker = Glyph::new(Shape::Speaker, 1.0);
    let mute = Toggle::new("Mute", &speaker);
    mute.connect_toggled(move |mute| speaker.set_level(if mute.is_active() { -1.0 } else { 1.0 }));
    let machine = Toggle::new(
        "This machine only",
        &gtk::Image::from_icon_name("computer-symbolic"),
    );
    machine.set_active(true);
    for (toggle, tip) in [(mute, "Mute"), (machine, "This machine only")] {
        toggle.add_css_class("image-button");
        toggle.set_tooltip_text(Some(tip));
        line.append(&toggle);
    }
    line
}

fn menu() -> gtk::MenuButton {
    let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let popover = gtk::Popover::builder()
        .child(&items)
        .has_arrow(false)
        .build();
    appear(&popover);
    for name in ["Details…", "Rename…", "", "Forget…"] {
        if name.is_empty() {
            items.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            continue;
        }
        let text = gtk::Label::builder().label(name).xalign(0.0).build();
        let button = gtk::Button::builder().child(&text).build();
        button.add_css_class("st-item-button");
        button.connect_clicked(glib::clone!(
            #[weak]
            popover,
            move |_| popover.popdown()
        ));
        items.append(&button);
    }
    let menu = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .popover(&popover)
        .build();
    open_inward(&menu);
    menu.update_property(&[gtk::accessible::Property::Label("More Actions")]);
    menu
}

/// Made-up settings of three devices, each with a different number of rows.
fn device_tabs() -> gtk::Box {
    let pages = [
        (
            "All devices",
            &[
                ("Pointer speed", "Counts for every mouse and touchpad"),
                ("Natural scrolling", "The page follows the fingers"),
                ("Left-handed", "Swaps the two buttons"),
            ][..],
        ),
        (
            "MX Master 3",
            &[("Pointer speed", "This mouse has a speed of its own")],
        ),
        (
            "Touchpad",
            &[
                ("Tap to click", "One finger clicks, two open the menu"),
                ("Natural scrolling", "Two fingers move the page"),
                ("Click method", "By area or by the number of fingers"),
                ("While typing", "The touchpad rests"),
                ("Drag lock", "A lifted finger doesn’t drop at once"),
            ],
        ),
    ]
    .map(|(name, rows)| {
        let rows: Vec<gtk::Box> = rows
            .iter()
            .map(|(title, hint)| row(title, hint, "", &Switch::new()))
            .collect();
        let card = card(&rows);
        card.set_margin_top(14);
        (name, card)
    });
    let pages: Vec<(&str, &gtk::Widget)> = pages
        .iter()
        .map(|(name, page)| (*name, page.upcast_ref()))
        .collect();
    tabs(&pages)
}

/// Tabs that share their row with a button.
fn tabs_beside() -> gtk::Box {
    let pages = ["What is in the folder", "What was put together"].map(|text| {
        let text = label(text, "st-dim");
        text.set_xalign(0.0);
        text.set_margin_top(12);
        text
    });
    let (tabs, pages) = tabs_and_pages(&[
        ("Pictures", pages[0].upcast_ref()),
        ("Collections", pages[1].upcast_ref()),
    ]);
    tabs.set_hexpand(true);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.append(&tabs);
    line.append(&gtk::Button::with_label("New Collection…"));
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
    whole.append(&line);
    whole.append(&pages);
    whole
}

/// A button with an icon that changes with each click.
fn changing(name: &str, shape: Shape, levels: &'static [f64]) -> gtk::Button {
    let glyph = Glyph::new(shape, levels.first().copied().unwrap_or_default());
    let button = gtk::Button::builder().child(&glyph).build();
    button.add_css_class("image-button");
    button.set_tooltip_text(Some(name));
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    let step = Cell::new(0);
    button.connect_clicked(move |_| {
        if shape == Shape::Reset {
            glyph.turn();
            return;
        }
        step.set((step.get() + 1) % levels.len().max(1));
        glyph.set_level(levels.get(step.get()).copied().unwrap_or_default());
    });
    button
}

fn icons() -> gtk::Box {
    let rows = [
        (
            "Mute",
            "The waves close, and a cross is drawn",
            Shape::Speaker,
            &[1.0, -1.0][..],
        ),
        (
            "Volume",
            "Silent, half, loud",
            Shape::Speaker,
            &[0.0, 0.5, 1.0],
        ),
        (
            "Microphone",
            "Struck out, silent, half, loud",
            Shape::Microphone,
            &[-1.0, 0.0, 0.5, 1.0],
        ),
        (
            "Wi-Fi strength",
            "Each click is a step",
            Shape::Signal,
            &[1.0, 0.25, 0.5, 0.75],
        ),
        (
            "Battery",
            "Each click is a step",
            Shape::Battery,
            &[1.0, 0.1, 0.4, 0.7],
        ),
        (
            "Record the screen",
            "The dot becomes a square to stop",
            Shape::Record,
            &[0.0, 1.0],
        ),
        (
            "Unfold",
            "Also at the headings of the sample page",
            Shape::Chevron,
            &[0.0, 1.0],
        ),
        (
            "Add or close",
            "The plus turns into a cross",
            Shape::Plus,
            &[0.0, 1.0],
        ),
        ("Reset", "Turns back once", Shape::Reset, &[0.0]),
    ]
    .map(|(name, hint, shape, levels)| row(name, hint, "", &changing(name, shape, levels)));
    card(&rows)
}

/// Asks before something is removed, in a window of its own.
fn question(button: &gtk::Button) {
    let parent = button.root().and_downcast::<gtk::Window>();
    ask(
        parent.as_ref(),
        Question {
            title: "Forget “Office”?",
            text: "You need its key again to connect later",
            cancel: "Cancel",
            action: "Forget",
            weight: Weight::Removes,
        },
        |_| {},
    );
}

/// Asks before something that can be done again, but not at once.
fn careful_question(button: &gtk::Button) {
    let parent = button.root().and_downcast::<gtk::Window>();
    ask(
        parent.as_ref(),
        Question {
            title: "Reload sway?",
            text: "Displays can flicker for a moment, and a mode that is active ends",
            cancel: "Cancel",
            action: "Reload",
            weight: Weight::Careful,
        },
        |_| {},
    );
}

/// Asks which of several ways it goes on.
fn choice(button: &gtk::Button) {
    let parent = button.root().and_downcast::<gtk::Window>();
    choose(
        parent.as_ref(),
        (
            "These keys belong to “Open Terminal”",
            "Choose new keys for it, or replace it and leave it without keys",
        ),
        &["Replace", "Choose New Keys…"],
        1,
        "Cancel",
        |_| {},
    );
}

/// Says something that has no place on a page.
fn notice(button: &gtk::Button) {
    let parent = button.root().and_downcast::<gtk::Window>();
    tell(
        parent.as_ref(),
        "Nothing to import",
        "The file has the same settings as this computer",
        "Close",
    );
}

/// Check boxes that are off, on, and on for some of what they are about.
fn checks() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    for (name, on) in [("Left", true), ("Middle", false), ("Right", true)] {
        let check = Check::new(name);
        check.set_active(on);
        line.append(&check);
    }
    let some = Check::new("Some");
    some.set_inconsistent(true);
    some.connect_toggled(|some| some.set_inconsistent(false));
    line.append(&some);
    line
}

fn password(text: &str) -> Password {
    let password = Password::new();
    password.entry().set_text(text);
    password.set_eye_name("Show Password");
    password.set_width_request(200);
    password
}

/// Shows a made-up download on `meter`, over and over.
fn download(meter: &Meter) {
    const PHOTOS: u32 = 100;
    let done = Cell::new(40);
    meter.set(0.4, "40 of 100");
    let meter = meter.downgrade();
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let Some(meter) = meter.upgrade() else {
            return glib::ControlFlow::Break;
        };
        // It stays at the end for a moment.
        let next = if done.get() > PHOTOS + 12 {
            0
        } else {
            done.get() + 4
        };
        done.set(next);
        let shown = next.min(PHOTOS);
        let text = if shown == PHOTOS {
            "Done".to_owned()
        } else {
            format!("{shown} of {PHOTOS}")
        };
        meter.set(f64::from(shown) / f64::from(PHOTOS), &text);
        glib::ControlFlow::Continue
    });
}

/// Shows a made-up voice on `meter`.
fn speak(meter: &Meter) {
    let tick = Cell::new(0_u32);
    meter.set(0.3, "");
    let meter = meter.downgrade();
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let Some(meter) = meter.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let at = f64::from(tick.replace(tick.get().wrapping_add(1)));
        let loud = (at * 0.9).sin().abs() * (at * 0.13).sin().max(0.0);
        meter.set(loud * 0.8, "");
        glib::ControlFlow::Continue
    });
}

fn bars() -> gtk::Box {
    let [photos, black, cyan] = [(); 3].map(|()| {
        let meter = Meter::new();
        meter.set_width_request(260);
        meter
    });
    download(&photos);
    black.set(0.7, "70 %");
    cyan.set(0.1, "10 %, almost empty");
    cyan.add_css_class("low");
    let voice = Meter::bare();
    voice.set_width_request(260);
    speak(&voice);
    card(&[
        row("Downloading photos", "", "", &photos),
        row("Black toner", "", "", &black),
        row("Cyan toner", "", "", &cyan),
        row(
            "Microphone",
            "Too fast to read, so it has no number",
            "",
            &voice,
        ),
    ])
}

/// What is picked, typed or dragged.
fn fields() -> gtk::Box {
    let modes = gtk::DropDown::from_strings(&["Adaptive", "Flat", "As the device says"]);
    choices(&modes);
    let gap = gtk::SpinButton::with_range(0.0, 60.0, 1.0);
    gap.set_value(12.0);
    let steps = Names {
        less: "Less",
        more: "More",
    };
    let needed = password("");
    needed.set_needed(8);
    card(&[
        row("Buttons", "Check boxes pick any of several", "", &checks()),
        row("Wallpaper for", "Radio buttons pick one", "", &radios()),
        row(
            "Bar",
            "One of two or three",
            "",
            &Segments::new(&["Top", "Bottom", "Hidden"]),
        ),
        row(
            "Size",
            "What is set is none of them, and one can't be picked",
            "",
            &sizes(),
        ),
        row(
            "Pressed buttons",
            "They stay pressed while it is on",
            "",
            &toggles(),
        ),
        row("Acceleration", "One of several", "", &modes),
        row(
            "Gap",
            "The buttons go on while they are held",
            "",
            &number(&gap, steps),
        ),
        row(
            "Pointer speed",
            "Double-click the number to type another one",
            "",
            &slider(&scale()),
        ),
        row(
            "Password",
            "",
            "",
            &password("correct horse battery staple"),
        ),
        row("Wi-Fi password", "At least 8 characters", "", &needed),
    ])
}

/// The page.
pub fn page() -> gtk::Box {
    let dialog = gtk::Button::with_label("Forget…");
    dialog.connect_clicked(question);
    let careful = gtk::Button::with_label("Reload…");
    careful.connect_clicked(careful_question);
    let several = gtk::Button::with_label("Save…");
    several.connect_clicked(choice);
    let one = gtk::Button::with_label("Import…");
    one.connect_clicked(notice);
    let opens = card(&[
        row("Phone", "A menu with more actions", "", &menu()),
        row("Office", "A question in a window of its own", "", &dialog),
        row(
            "Reload sway",
            "A question about something that isn't removed",
            "",
            &careful,
        ),
        row("Shortcut", "A question with several answers", "", &several),
        row("Settings", "A message without a place on a page", "", &one),
    ]);
    let content = content();
    content.append(&label("Controls", "st-title"));
    content.append(&section("Choices and fields", &[fields().upcast_ref()]));
    content.append(&section("Bars", &[bars().upcast_ref()]));
    content.append(&section("Menus and dialogs", &[opens.upcast_ref()]));
    let details = Folding::new(
        "Details",
        &label(
            "What only some need stays folded until the title is clicked.",
            "st-dim",
        ),
    );
    content.append(&section("Details that unfold", &[details.upcast_ref()]));
    content.append(&section(
        "The way back to the default",
        &[way_back().upcast_ref()],
    ));
    content.append(&section("Icons that change", &[icons().upcast_ref()]));
    content.append(&section(
        "Tabs",
        &[device_tabs().upcast_ref(), tabs_beside().upcast_ref()],
    ));
    content
}
