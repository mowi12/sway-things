// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tooltips with our look, which can say the shortcut too, and keys as they look on a keyboard.

use gtk::prelude::*;
use gtk::{glib, pango};

use crate::appear;

/// How wide a text gets before it wraps, in characters.
const WIDE: i32 = 44;

/// Has `widget` say `text` when the pointer rests on it, and which `keys` do the same, if any. Call
/// it once per widget. Screen readers hear both.
///
/// A tooltip set with GTK's own `set_tooltip_text` looks the same, without keys. Returns what is in
/// the tooltip, in CSS `.st-tip`.
pub fn tip(widget: &impl IsA<gtk::Widget>, text: &str, keys: &[&str]) -> gtk::Box {
    let label = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .max_width_chars(WIDE)
        .xalign(0.0)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.add_css_class("st-tip");
    content.append(&label);
    if !keys.is_empty() {
        content.append(&self::keys(keys));
    }
    appear(&content);
    let widget = widget.as_ref();
    widget.update_property(&[gtk::accessible::Property::Description(text)]);
    if !keys.is_empty() {
        let keys = keys.join("+");
        widget.update_property(&[gtk::accessible::Property::KeyShortcuts(&keys)]);
    }
    widget.set_has_tooltip(true);
    let shown = content.clone();
    widget.connect_query_tooltip(move |_, _, _, _, tooltip| {
        tooltip.set_custom(Some(&shown));
        true
    });
    content
}

/// The `names` of keys that are pressed together, each as a key. In CSS they are `.st-keys` with
/// `.st-key`.
pub fn keys(names: &[&str]) -> gtk::Box {
    let keys = gtk::Box::builder().valign(gtk::Align::Center).build();
    keys.add_css_class("st-keys");
    for name in names {
        // The minus of the keyboard is too short to be read as a key.
        let key = gtk::Label::new(Some(if *name == "-" { "\u{2212}" } else { name }));
        key.add_css_class("st-key");
        keys.append(&key);
    }
    keys
}

/// A filter that is on or off, whose tick opens beside its name. In CSS it is `button.st-chip`.
pub fn chip(name: &str) -> gtk::ToggleButton {
    let tick = crate::check::Tick::default();
    tick.add_css_class("st-copied");
    let opens = gtk::Revealer::builder()
        .child(&tick)
        .transition_type(gtk::RevealerTransitionType::SlideRight)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.append(&opens);
    content.append(&gtk::Label::new(Some(name)));
    let chip = gtk::ToggleButton::builder().child(&content).build();
    chip.add_css_class("st-chip");
    chip.update_property(&[gtk::accessible::Property::Label(name)]);
    chip.connect_toggled(glib::clone!(
        #[weak]
        opens,
        #[weak]
        tick,
        move |chip| {
            let time = crate::motion::STATE.mul_f64(crate::motion::slowdown());
            opens.set_transition_duration(u32::try_from(time.as_millis()).unwrap_or(0));
            opens.set_reveal_child(chip.is_active());
            tick.draw(chip.is_active());
        }
    ));
    chip
}

/// What stands where there is nothing yet: a large icon, what is missing and what to do about it.
/// More, such as a button, can be appended. In CSS it is `.st-empty`.
pub fn empty(icon: &str, title: &str, text: &str) -> gtk::Box {
    let empty = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    empty.add_css_class("st-empty");
    let image = gtk::Image::from_icon_name(icon);
    image.set_halign(gtk::Align::Center);
    image.add_css_class("st-empty-icon");
    empty.append(&image);
    for (text, class) in [(title, "st-empty-title"), (text, "st-dim")] {
        let label = gtk::Label::builder()
            .label(text)
            .wrap(true)
            .max_width_chars(WIDE)
            .justify(gtk::Justification::Center)
            .build();
        label.add_css_class(class);
        empty.append(&label);
    }
    appear(&empty);
    empty
}
