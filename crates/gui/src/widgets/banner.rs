// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A banner above the page: something about the whole app, such as a problem, the include
//! status, the safety net or changes that wait for a reload. Every banner is drawn the same way:
//! an icon where it adds meaning, the text, and its buttons at the end.

use gtk::prelude::*;

/// A banner with `icon` in front, if any, then `text` and `buttons`.
pub fn banner(icon: Option<&gtk::Image>, text: &gtk::Label, buttons: &[&gtk::Button]) -> gtk::Box {
    let banner = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    banner.add_css_class("st-banner");
    if let Some(icon) = icon {
        icon.set_valign(gtk::Align::Center);
        icon.set_accessible_role(gtk::AccessibleRole::Presentation);
        banner.append(icon);
    }
    text.set_xalign(0.0);
    text.set_hexpand(true);
    text.set_wrap(true);
    text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    banner.append(text);
    for button in buttons {
        button.set_valign(gtk::Align::Center);
        banner.append(*button);
    }
    banner
}
