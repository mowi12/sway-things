// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The _Search_ button of the Bluetooth and Network pages: a flat button with an icon and a label
//! at the right of the heading of the other devices or networks. While a search runs, a ring takes the
//! icon's place and the label reads _Stop_, at the same width.

use crate::i18n::{msg, tr};
use gtk::prelude::*;
use sway_things_ui::Busy;

/// The names of the labels in their stack.
const SEARCH: &str = "search";
const STOP: &str = "stop";
const ICON: &str = "icon";
const BUSY: &str = "busy";
/// The room for the ring of the focus around the button.
const RING: i32 = 4;

/// Makes `button` a _Search_ button.
pub fn setup(button: &gtk::Button) {
    let icons = gtk::Stack::new();
    icons.add_named(
        &gtk::Image::from_icon_name("view-refresh-symbolic"),
        Some(ICON),
    );
    let busy = Busy::default();
    busy.set_valign(gtk::Align::Center);
    busy.set_halign(gtk::Align::Center);
    icons.add_named(&busy, Some(BUSY));
    let labels = gtk::Stack::builder().hhomogeneous(true).build();
    for (name, text) in [(SEARCH, msg!("Search")), (STOP, msg!("Stop"))] {
        labels.add_named(&gtk::Label::new(Some(tr(text))), Some(name));
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&icons);
    content.append(&labels);
    button.set_child(Some(&content));
    button.add_css_class("st-heading-button");
}

/// `line`, the heading line with the margins of every heading line, and `button` over it: centered
/// on `heading`, at the right end. The button may reach up into the empty space above the heading
/// but never below the line, so it doesn't make the line taller and never covers the list below,
/// however tall the theme draws buttons.
pub fn over(line: &gtk::Box, heading: &gtk::Label, button: &gtk::Button) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(line));
    overlay.add_overlay(button);
    let heading = heading.clone();
    let below = line.margin_bottom();
    overlay.connect_get_child_position(move |overlay, child| {
        let (_, natural) = child.preferred_size();
        let (width, height) = (natural.width(), natural.height());
        let bottom = overlay.height();
        // The heading fills the line between its margins, its text centered.
        let center = bottom - below - heading.height() / 2;
        let y = (center - height / 2).min(bottom - height - RING);
        Some(gtk::gdk::Rectangle::new(
            overlay.width() - width - RING,
            y,
            width,
            height,
        ))
    });
    overlay
}

/// The stacks of the icon and of the label.
fn stacks(button: &gtk::Button) -> Option<(gtk::Stack, gtk::Stack)> {
    let content = button.child()?;
    let icons = content.first_child().and_downcast::<gtk::Stack>()?;
    let labels = icons.next_sibling().and_downcast::<gtk::Stack>()?;
    Some((icons, labels))
}

/// Shows the ring and _Stop_ while a search runs, the icon and _Search_ otherwise; `tooltip`
/// says what the button does.
pub fn set_running(button: &gtk::Button, running: bool, tooltip: &str) {
    let text = if running { STOP } else { SEARCH };
    if let Some((icons, labels)) = stacks(button) {
        icons.set_visible_child_name(if running { BUSY } else { ICON });
        labels.set_visible_child_name(text);
    }
    button.update_property(&[gtk::accessible::Property::Label(text)]);
    button.set_tooltip_text((!tooltip.is_empty()).then_some(tooltip));
}

/// What the button reads: _Search_ or _Stop_.
pub fn text(button: &gtk::Button) -> String {
    stacks(button)
        .and_then(|(_, labels)| labels.visible_child().and_downcast::<gtk::Label>())
        .map(|label| label.text().to_string())
        .unwrap_or_default()
}

/// Whether the button shows a turning ring.
pub fn is_busy(button: &gtk::Button) -> bool {
    stacks(button).is_some_and(|(icons, _)| icons.visible_child_name().as_deref() == Some(BUSY))
}
