// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text that wraps: the labels of messages, notes, steps and dialogs. Every page builds them
//! here, so they align and wrap alike, also within long words such as paths, and show the
//! verbatim parts of a [`Rich`] text, such as paths and commands, in monospace.

use gtk::prelude::*;

use crate::i18n::Rich;

/// A label with `text` that wraps, aligned to the start.
pub fn wrapped(text: impl Into<Rich>) -> gtk::Label {
    let label = super::verbatim::label(text);
    wrap(&label);
    label
}

/// A label with `text` in the dimmed secondary color that wraps, aligned to the start.
pub fn dim(text: impl Into<Rich>) -> gtk::Label {
    let label = wrapped(text);
    label.add_css_class(crate::style::DIM);
    label
}

/// Makes `label` wrap, also within long words, and aligns it to the start.
pub fn wrap(label: &gtk::Label) {
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
}

/// Makes `label` wrap, also within long words, with its lines centered.
pub fn wrap_centered(label: &gtk::Label) {
    label.set_justify(gtk::Justification::Center);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
}

/// Aligns the lines of `label` with each other as waybar's `justify` says: for a picture of the
/// bar, whose texts have line breaks of their own and don't wrap.
pub fn justify_like_waybar(label: &gtk::Label, justify: &str) {
    label.set_justify(match justify {
        "center" => gtk::Justification::Center,
        "right" => gtk::Justification::Right,
        _ => gtk::Justification::Left,
    });
}

/// A label with `text` that wraps, aligned to the start, with the style classes `classes`.
pub fn styled(text: impl Into<Rich>, classes: &[&str]) -> gtk::Label {
    let label = wrapped(text);
    for class in classes {
        label.add_css_class(class);
    }
    label
}
