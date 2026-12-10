// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text that wraps. Every page builds its wrapping labels here, so they align and wrap alike,
//! also within long words such as paths.

/// A label with `text` that wraps, aligned to the start.
pub fn wrapped(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    wrap(&label);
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
