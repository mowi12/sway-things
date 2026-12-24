// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pieces the pages of the gallery are put together from: labels, cards, and rows with a
//! message below them.

use gtk::prelude::*;
use gtk::{glib, pango};
use sway_things_ui::glyph::Shape;
use sway_things_ui::message::{Kind, Placement};
use sway_things_ui::{Glyph, Message, Unfold};

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .build();
    label.add_css_class(class);
    label
}

/// A badge with an icon and a short text.
pub fn badge(icon: &str, text: &str, class: &str) -> gtk::Box {
    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    badge.add_css_class("st-badge");
    if !class.is_empty() {
        badge.add_css_class(class);
    }
    badge.set_halign(gtk::Align::Start);
    badge.set_valign(gtk::Align::Center);
    if !icon.is_empty() {
        badge.append(&gtk::Image::from_icon_name(icon));
    }
    badge.append(&gtk::Label::new(Some(text)));
    badge
}

/// A row with its texts at the start and its control at the end.
pub fn row(title: &str, hint: &str, directive: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    texts.set_valign(gtk::Align::Center);
    let name = label(title, "st-name");
    texts.append(&name);
    if !hint.is_empty() {
        texts.append(&label(hint, "st-dim"));
    }
    if !directive.is_empty() {
        texts.append(&label(directive, "st-directive"));
    }
    control.set_valign(gtk::Align::Center);
    let widget: &gtk::Widget = control.upcast_ref();
    widget.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.add_css_class("st-row");
    row.append(&texts);
    row.append(control);
    item(&row)
}

fn item(row: &gtk::Box) -> gtk::Box {
    let item = gtk::Box::new(gtk::Orientation::Vertical, 0);
    item.add_css_class("st-item");
    item.append(row);
    item
}

/// Adds `badge` below the texts of `item`, made by [`row`].
pub fn add_badge(item: &gtk::Box, badge: &gtk::Box) {
    let texts = item.first_child().and_then(|row| row.first_child());
    if let Some(texts) = texts.and_downcast::<gtk::Box>() {
        badge.set_margin_top(4);
        texts.append(badge);
    }
}

/// Puts `message` below the row of `item`, which has the class of its kind while it shows.
pub fn add_message(item: &gtk::Box, message: &Message) {
    item.append(message);
    let follow = |item: &gtk::Box, message: &Message| {
        for kind in Kind::ALL {
            item.remove_css_class(&format!("has-{}", kind.class()));
        }
        if message.open() {
            item.add_css_class(&format!("has-{}", message.kind().class()));
        }
    };
    follow(item, message);
    message.connect_open_notify(glib::clone!(
        #[weak]
        item,
        move |message| follow(&item, message)
    ));
}

/// The message of a row that explains `control` and can be closed.
pub fn problem(control: &impl IsA<gtk::Widget>) -> Message {
    let message = Message::new(Kind::Error, Placement::Row, "");
    message.set_about(control);
    message.set_closable("Dismiss");
    message
}

pub fn card(items: &[gtk::Box]) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("st-card");
    card.set_overflow(gtk::Overflow::Hidden);
    for item in items {
        card.append(item);
    }
    card
}

/// A page of the gallery with its margins.
pub fn content() -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 20);
    content.set_hexpand(true);
    content.set_margin_top(24);
    content.set_margin_bottom(32);
    content.set_margin_start(28);
    content.set_margin_end(28);
    content
}

/// `parts` below a heading.
pub fn section(heading: &str, parts: &[&gtk::Widget]) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 10);
    section.append(&label(heading, "st-heading"));
    for part in parts {
        section.append(*part);
    }
    section
}

/// Like [`section`], but a click on the heading folds the parts away.
pub fn folding(heading: &str, parts: &[&gtk::Widget]) -> gtk::Box {
    let chevron = Glyph::new(Shape::Chevron, 1.0);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    line.append(&gtk::Label::new(Some(heading)));
    line.append(&chevron);
    let button = gtk::Button::builder()
        .child(&line)
        .halign(gtk::Align::Start)
        .build();
    button.add_css_class("st-heading-button");
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 10);
    inside.set_margin_top(8);
    for part in parts {
        inside.append(*part);
    }
    let unfold = Unfold::new(&inside);
    unfold.set_open(true);
    button.update_state(&[gtk::accessible::State::Expanded(Some(true))]);
    button.connect_clicked(glib::clone!(
        #[weak]
        unfold,
        move |button| {
            let open = !unfold.is_open();
            unfold.set_open(open);
            chevron.set_level(if open { 1.0 } else { 0.0 });
            button.update_state(&[gtk::accessible::State::Expanded(Some(open))]);
        }
    ));
    let section = gtk::Box::new(gtk::Orientation::Vertical, 0);
    section.append(&button);
    section.append(&unfold);
    section
}
