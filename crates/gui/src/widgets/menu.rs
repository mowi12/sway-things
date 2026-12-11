// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The ⋮ menu of a row: a flat button with the icon of more actions that opens a popover of
//! flat, left-aligned buttons. Every row with more than one thing to do uses it.

use gtk::glib;
use gtk::prelude::*;

/// A ⋮ menu and the popover it opens.
#[derive(Debug, Clone)]
pub struct Menu {
    /// The ⋮ button that opens the popover.
    pub button: gtk::MenuButton,
    /// The popover of the items.
    pub popover: gtk::Popover,
    /// The column of the items.
    items: gtk::Box,
}

impl Menu {
    /// An empty ⋮ menu whose button says `tooltip`.
    pub fn new(tooltip: &str) -> Self {
        let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
        items.add_css_class("st-menu");
        let popover = gtk::Popover::new();
        popover.set_child(Some(&items));
        let button = gtk::MenuButton::builder()
            .icon_name("view-more-symbolic")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .tooltip_text(tooltip)
            .build();
        button.add_css_class("flat");
        Self {
            button,
            popover,
            items,
        }
    }

    /// Adds an item saying `label` that closes the menu and calls `clicked`; returned, to hide
    /// it or make it insensitive.
    pub fn item(&self, label: &str, clicked: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
        let item = gtk::Button::with_label(label);
        self.add(&item);
        item.connect_clicked(glib::clone!(
            #[weak(rename_to = popover)]
            self.popover,
            move |item| {
                popover.popdown();
                clicked(item);
            }
        ));
        item
    }

    /// Adds `item`, a button with its own handler, styled as an item.
    pub fn add(&self, item: &gtk::Button) {
        style_item(item);
        self.items.append(item);
    }
}

/// Styles `button` as an item of a menu: flat, its label at the start.
pub fn style_item(button: &gtk::Button) {
    button.add_css_class("flat");
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.0);
    }
}
