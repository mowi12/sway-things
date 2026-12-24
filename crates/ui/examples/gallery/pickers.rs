// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The page with what is picked from a lot, and with the small parts around it.

use std::cell::Cell;

use gtk::prelude::*;
use gtk::{gdk, glib, pango};
use sway_things_core::command::Color;
use sway_things_ui::code::Language;
use sway_things_ui::color_picker::{self, color_button};
use sway_things_ui::date::{self, TimeNames, time};
use sway_things_ui::font_picker::{self, font_button};
use sway_things_ui::name::{self, emoji_button, name};
use sway_things_ui::tile::{keep_shape, pick, picks_one, tile, titled};
use sway_things_ui::tip::{chip, empty, tip};
use sway_things_ui::{
    Code, ColorPicker, DatePicker, Field, FontPicker, Pinned, Search, Shortcut, copy_button, number,
};

use crate::item::{card, content, label, row, section};
use crate::screen;

const READY: [(&str, Color); 16] = [
    ("Red", Color::rgb(0xd9, 0x3a, 0x3a)),
    ("Orange", Color::rgb(0xe8, 0x7a, 0x25)),
    ("Yellow", Color::rgb(0xe3, 0xb5, 0x2c)),
    ("Green", Color::rgb(0x3f, 0x9e, 0x57)),
    ("Teal", Color::rgb(0x21, 0x96, 0x92)),
    ("Blue", Color::rgb(0x2f, 0x74, 0xd0)),
    ("Violet", Color::rgb(0x7b, 0x57, 0xc9)),
    ("Pink", Color::rgb(0xcf, 0x4b, 0x8f)),
    ("White", Color::rgb(0xff, 0xff, 0xff)),
    ("Light gray", Color::rgb(0xd5, 0xd7, 0xdb)),
    ("Gray", Color::rgb(0x8d, 0x92, 0x9b)),
    ("Dark gray", Color::rgb(0x4a, 0x4f, 0x59)),
    ("Night", Color::rgb(0x1f, 0x24, 0x30)),
    ("Black", Color::rgb(0x00, 0x00, 0x00)),
    ("Sand", Color::rgb(0xd8, 0xc3, 0xa5)),
    ("Brown", Color::rgb(0x7a, 0x55, 0x3a)),
];

const STEPS: number::Names = number::Names {
    less: "Smaller",
    more: "Larger",
};

/// A color picker with made-up ready colors.
fn colors(color: Color) -> ColorPicker {
    let names = color_picker::Names {
        shade: "Shade",
        hue: "Hue",
        opacity: "Opacity",
        code: "Code",
        before: "Back to the color from before",
        copy: "Copy",
        copied: "Copied",
        format: "Format",
        screen: "Pick from the screen",
    };
    let picker = ColorPicker::new(names, &READY, color);
    picker.set_from_screen(screen::pick);
    picker
}

fn fonts(font: &str, monospace: bool) -> gtk::MenuButton {
    let names = font_picker::Names {
        search: "Search fonts",
        clear: "Clear",
        fonts: "Fonts",
        style: "Style",
        size: "Size",
        steps: STEPS,
        sample: "The quick brown fox jumps over the lazy dog",
        nothing: "No font has this name",
    };
    let font = pango::FontDescription::from_string(font);
    font_button(&FontPicker::new(names, &font, monospace), "Font")
}

/// A shortcut that takes the keys pressed after a click.
fn shortcut() -> Shortcut {
    let button = Shortcut::new("Shortcut", &["Super", "Shift", "F"]);
    button.connect_clicked(|button| {
        if !button.listens() {
            button.listen("Press the keys…");
        }
    });
    let pressed = gtk::EventControllerKey::new();
    pressed.set_propagation_phase(gtk::PropagationPhase::Capture);
    pressed.connect_key_pressed(glib::clone!(
        #[weak]
        button,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |event, key, _, state| {
            let is_modifier = event
                .current_event()
                .and_then(|event| event.downcast::<gdk::KeyEvent>().ok())
                .is_some_and(|event| event.is_modifier());
            if !button.listens() || is_modifier {
                return glib::Propagation::Proceed;
            }
            let name = key.to_upper().name().unwrap_or_default();
            let mut names: Vec<&str> = [
                (gdk::ModifierType::SUPER_MASK, "Super"),
                (gdk::ModifierType::CONTROL_MASK, "Ctrl"),
                (gdk::ModifierType::ALT_MASK, "Alt"),
                (gdk::ModifierType::SHIFT_MASK, "Shift"),
            ]
            .into_iter()
            .filter_map(|(mask, name)| state.contains(mask).then_some(name))
            .collect();
            names.push(&name);
            button.show_keys(&names);
            glib::Propagation::Stop
        }
    ));
    button.add_controller(pressed);
    button
}

/// A search that finds nothing.
fn search() -> Search {
    let texts = [
        "Search settings",
        "Try “night light”",
        "Try “wallpaper”",
        "Try “keyboard”",
    ];
    let search = Search::new(&texts, "Clear");
    search.entry().set_width_request(240);
    search
}

fn chips() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for (index, name) in ["Photos", "Colors", "Downloaded"].into_iter().enumerate() {
        let chip = chip(name);
        chip.set_active(index == 0);
        line.append(&chip);
    }
    line
}

/// Gradients in the place of pictures.
fn gradient(index: i32) -> gtk::Box {
    let picture = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    picture.add_css_class("picture");
    picture.add_css_class(&format!("picture-{index}"));
    picture
}

/// Pictures with their name, which keep their shape.
fn titled_tiles() -> gtk::FlowBox {
    let tiles = gtk::FlowBox::builder()
        .min_children_per_line(3)
        .max_children_per_line(3)
        .homogeneous(true)
        .build();
    let names = [
        ("Nature", "12 pictures"),
        ("Evening", "4 pictures"),
        (
            "A collection with a name that is too long for its place",
            "1 picture",
        ),
    ];
    for (index, (name, detail)) in (2..).zip(names) {
        let tile = titled(&gradient(index), name, detail);
        keep_shape(&tile, (160, 100));
        tiles.append(&tile);
    }
    picks_one(&tiles, |_| ());
    tiles
}

/// Pictures alone.
fn tiles() -> gtk::FlowBox {
    let tiles = gtk::FlowBox::builder()
        .column_spacing(14)
        .row_spacing(14)
        .min_children_per_line(4)
        .max_children_per_line(4)
        .homogeneous(true)
        .build();
    for index in 0..8 {
        tiles.append(&tile(&gradient(index), &format!("Picture {}", index + 1)));
    }
    picks_one(&tiles, |_| ());
    if let Some(tile) = tiles.child_at_index(1) {
        pick(&tiles, Some(&tile));
    }
    tiles
}

/// A list that scrolls below a head that stays.
fn pinned() -> gtk::ScrolledWindow {
    let head = gtk::Box::new(gtk::Orientation::Vertical, 0);
    head.append(&gradient(2));
    let rest = gtk::Box::new(gtk::Orientation::Vertical, 10);
    rest.set_margin_top(10);
    for index in 1..12 {
        let line = gtk::Button::with_label(&format!("Row {index}"));
        rest.append(&line);
    }
    let area = gtk::ScrolledWindow::builder()
        .child(&Pinned::new(&head, &rest))
        .height_request(300)
        .build();
    area.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    area
}

/// A name to change.
fn named(text: &str) -> Field {
    let names = name::Names {
        change: "Change the name".to_owned(),
        done: "Done".to_owned(),
    };
    name(&gtk::EditableLabel::new(text), names)
}

const SWAY: &str = "# Written by Sway Things\nset $mod Mod4\nbindsym $mod+Return exec foot\n\
                    client.focused #2f74d0 #2f74d0 #ffffff\ngaps inner 8\n\
                    output \"DP-1\" scale 1.25";

/// The text of a file.
fn file(name: &str, language: Language, text: &str) -> Code {
    let names = copy_button::Names {
        copy: "Copy contents".to_owned(),
        copied: "Copied".to_owned(),
    };
    let code = Code::new(name, text, language, names);
    code.set_title(name);
    code
}

fn files() -> gtk::Box {
    let files = [
        ("~/.config/sway/config", Language::Sway, SWAY),
        (
            "~/.config/waybar/config.jsonc",
            Language::Json,
            "{\n  // The bar on top\n  \"layer\": \"top\",\n  \"height\": 30,\n  \"reload\": true\n}",
        ),
        (
            "~/.config/waybar/style.css",
            Language::Css,
            "/* The clock */\n#clock {\n  color: #e3b52c;\n  padding: 0 8px;\n}",
        ),
        ("What the script says", Language::Plain, "21 °C, light rain"),
    ];
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 14);
    for (name, language, text) in files {
        whole.append(&file(name, language, text));
    }
    whole
}

/// A list that is empty until its button is clicked, and again.
fn nothing_yet() -> gtk::Box {
    let empty = empty(
        "bluetooth-symbolic",
        "No devices yet",
        "Turn on the device you want to add and keep it close",
    );
    let search = gtk::Button::with_label("Search for Devices");
    search.set_halign(gtk::Align::Center);
    search.add_css_class("suggested-action");
    search.set_margin_top(8);
    empty.append(&search);
    let frame = card(&[]);
    empty.set_halign(gtk::Align::Fill);
    frame.append(&empty);
    frame
}

/// Counts its clicks, so the tooltip has something to belong to.
fn with_tip() -> gtk::Button {
    let button = gtk::Button::with_label("Rest Here");
    let clicks = Cell::new(0);
    button.connect_clicked(move |button| {
        clicks.set(clicks.get() + 1);
        button.set_label(&format!("Clicked {}", clicks.get()));
    });
    tip(&button, "Search all settings", &["Ctrl", "F"]);
    button
}

/// The page.
pub fn page() -> gtk::Box {
    let border = colors(Color::rgb(0x2f, 0x74, 0xd0));
    let shadow = colors(Color::rgba(0x1f, 0x24, 0x30, 0xb0));
    let picked = card(&[
        row(
            "Border of the window in use",
            "",
            "",
            &color_button(&border, "Border"),
        ),
        row(
            "Shadow",
            "This one can be seen through",
            "",
            &color_button(&shadow, "Shadow"),
        ),
        row("Font of the bar", "", "", &fonts("Sans 11", false)),
        row(
            "Font of the terminal",
            "Only fonts whose letters are all as wide",
            "",
            &fonts("Monospace 12", true),
        ),
        row(
            "Emoji",
            "",
            "",
            &emoji_button("Emoji", "No Emoji", Some("🌲"), |_| ()),
        ),
        row(
            "Emoji, none picked yet",
            "The same button, also after No Emoji in its menu",
            "",
            &emoji_button("Emoji", "No Emoji", None, |_| ()),
        ),
    ]);
    let day = DatePicker::new(date::Names {
        previous: "Before",
        next: "After",
        months: "Pick a month",
        years: "Pick a year",
    });
    let clock = time(
        9,
        5,
        TimeNames {
            hour: "Hour",
            minute: "Minute",
            later: "Later",
            earlier: "Earlier",
        },
    );
    let when = gtk::Box::new(gtk::Orientation::Horizontal, 40);
    when.set_halign(gtk::Align::Center);
    when.set_margin_top(16);
    when.set_margin_bottom(16);
    clock.widget.set_valign(gtk::Align::Center);
    when.append(&day);
    when.append(&clock.widget);
    let date = card(&[]);
    date.append(&when);
    let name = named("Desk at home");
    let small = card(&[
        row("Tooltip", "Rest the pointer on the button", "", &with_tip()),
        row("Shortcut", "Click it and press some keys", "", &shortcut()),
        row("Search", "", "", &search()),
        row("Name to change", "", "", &name),
        row("Filters", "", "", &chips()),
    ]);
    let content = content();
    content.append(&label("Pickers and small parts", "st-title"));
    content.append(&section("Colors, fonts and emojis", &[picked.upcast_ref()]));
    content.append(&section("Date and time", &[date.upcast_ref()]));
    content.append(&section("Small parts", &[small.upcast_ref()]));
    content.append(&section(
        "Pictures to pick one from",
        &[tiles().upcast_ref(), titled_tiles().upcast_ref()],
    ));
    content.append(&section(
        "Stays in view while the rest scrolls",
        &[pinned().upcast_ref()],
    ));
    content.append(&section("Text of a file", &[files().upcast_ref()]));
    content.append(&section("Nothing here yet", &[nothing_yet().upcast_ref()]));
    content
}
