// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A badge: a short word next to a title, such as _Default_ or _In use_, in a pill. Every page
//! draws it the same way: outlined, or filled with the accent for a hint while dragging, with an
//! optional icon; one that needs attention has its outline and icon in the warning color.

use gtk::prelude::*;

/// How a badge is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Outlined: a fact about the thing it is next to.
    Outline,
    /// Filled with the accent: a hint for the moment, such as what a drop does.
    Accent,
}

/// A badge saying `text`, drawn as `look`, with `icon` in front, if any. One that needs
/// `attention` gets the warning color and, without an icon of its own, the warning icon.
pub fn badge(text: &str, icon: Option<&str>, look: Look, attention: bool) -> gtk::Box {
    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    badge.add_css_class("st-badge");
    badge.set_valign(gtk::Align::Center);
    badge.set_halign(gtk::Align::Start);
    if look == Look::Accent {
        badge.add_css_class("st-accent");
    }
    if attention {
        badge.add_css_class("st-attention");
    }
    let icon = icon.or(attention.then_some("dialog-warning-symbolic"));
    if let Some(icon) = icon {
        // The icon at the size of the text; a symbolic icon is drawn sharp at whole pixels.
        let image = gtk::Image::builder()
            .icon_name(icon)
            .pixel_size(12)
            .valign(gtk::Align::Center)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        badge.append(&image);
    }
    badge.append(&gtk::Label::new(Some(text)));
    badge
}
