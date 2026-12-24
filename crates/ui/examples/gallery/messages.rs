// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every kind of message in every place, with the empty and loading states.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::code::Language;
use sway_things_ui::copy_button::Names;
use sway_things_ui::message::{Kind, Placement};
use sway_things_ui::{Busy, Code, Field, Message, Switch};

use super::Stage;
use super::item::{add_message, badge, card, content, label, row, section};

fn text_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Plain => "The volume keys change this output.",
        Kind::Info => "Your sway config sets this too. Your value here wins.",
        Kind::Tip => "Drag a display to where it stands on your desk.",
        Kind::Success => "The photos are complete.",
        Kind::Warning => "Two displays overlap, so the pointer jumps between them.",
        Kind::Error => {
            "Couldn't write ~/.config/sway/sway-things/50-input.conf. The disk is full, so sway \
             still uses the old file."
        }
    }
}

fn button(label: &str) -> gtk::Button {
    gtk::Button::with_label(label)
}

/// A command to copy.
fn command(text: &str) -> Code {
    let names = Names {
        copy: "Copy Command".to_owned(),
        copied: "Copied".to_owned(),
    };
    Code::new("Command", text, Language::Command, names)
}

/// A page or list without content: an icon or the ring, a title, a text and a button.
fn empty(icon: Option<&str>, title: &str, text: &str, next: Option<&str>) -> gtk::Box {
    let part = gtk::Box::new(gtk::Orientation::Vertical, 0);
    part.add_css_class("st-empty");
    part.set_hexpand(true);
    if let Some(icon) = icon {
        part.append(&gtk::Image::from_icon_name(icon));
    } else {
        let busy = Busy::default();
        busy.set_halign(gtk::Align::Center);
        part.append(&busy);
    }
    for (text, class) in [(title, "st-heading"), (text, "st-dim")] {
        let line = label(text, class);
        line.set_xalign(0.5);
        line.set_justify(gtk::Justification::Center);
        part.append(&line);
    }
    if let Some(next) = next {
        let next = button(next);
        next.set_halign(gtk::Align::Center);
        part.append(&next);
    }
    part
}

fn at_rows(all: &mut Vec<Message>) -> gtk::Box {
    let mut items = Vec::new();
    for (kind, title) in [
        (Kind::Error, "Night light"),
        (Kind::Warning, "Built-in display"),
        (Kind::Info, "Natural scrolling"),
        (Kind::Success, "Desktop photos"),
    ] {
        let switch = Switch::new();
        switch.set_active(kind != Kind::Error);
        let item = row(title, "", "", &switch);
        let message = Message::new(kind, Placement::Row, text_of(kind));
        if kind == Kind::Error {
            message.add_button(&button("Open in Editor"));
        }
        message.set_closable("Dismiss");
        add_message(&item, &message);
        items.push(item);
        all.push(message);
    }
    card(&items)
}

fn on_page(all: &mut Vec<Message>) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for kind in Kind::ALL {
        let message = Message::new(kind, Placement::Page, text_of(kind));
        match kind {
            Kind::Tip => message.set_closable("Dismiss"),
            Kind::Warning => message.add_button(&button("Arrange")),
            _ => {}
        }
        message.set_margin_bottom(8);
        column.append(&message);
        all.push(message);
    }
    column
}

fn above_page(all: &mut Vec<Message>) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    for (kind, text, next) in [
        (
            Kind::Info,
            "Not set up yet. Add one line to your sway config to change settings.",
            "Show Instructions",
        ),
        (
            Kind::Info,
            "2 changes apply after sway reloads its config.",
            "Reload sway…",
        ),
    ] {
        let message = Message::new(kind, Placement::Banner, text);
        message.add_button(&button(next));
        column.append(&message);
        all.push(message);
    }
    column
}

/// A form with a field that is wrong.
fn form(all: &mut Vec<Message>) -> gtk::Box {
    let field = gtk::Entry::builder().text("hunter").build();
    field.add_css_class("error");
    let name = label("Password", "st-dim");
    field.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
    let message = Message::new(
        Kind::Error,
        Placement::Field,
        "A Wi-Fi password has at least 8 characters.",
    );
    message.set_about(&field);
    let form = gtk::Box::new(gtk::Orientation::Vertical, 0);
    form.add_css_class("st-dialog");
    let title = label("Connect to “Café Müller”", "st-dialog-title");
    title.set_xalign(0.5);
    let fields = gtk::Box::new(gtk::Orientation::Vertical, 5);
    fields.append(&name);
    fields.append(&Field::new(&field));
    fields.append(&message);
    let buttons = gtk::Box::builder().homogeneous(true).build();
    buttons.add_css_class("st-dialog-buttons");
    let connect = button("Connect");
    connect.add_css_class("suggested-action");
    connect.set_sensitive(false);
    buttons.append(&button("Cancel"));
    buttons.append(&connect);
    form.append(&title);
    form.append(&fields);
    form.append(&buttons);
    all.push(message);
    let card = card(&[]);
    card.append(&form);
    card.set_width_request(360);
    card.set_halign(gtk::Align::Start);
    card
}

fn badges() -> gtk::Box {
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&badge(
        "dialog-warning-symbolic",
        "Your config wins",
        "attention",
    ));
    line.append(&badge(
        "view-refresh-symbolic",
        "Applies after re-login",
        "",
    ));
    line.append(&badge("changes-prevent-symbolic", "Requires SwayFX", ""));
    line.append(&badge("", "In use", "accent"));
    line
}

/// The page.
pub fn page(stage: &Rc<Stage>) -> gtk::Box {
    let mut all = Vec::new();
    let rows = at_rows(&mut all);
    let pages = on_page(&mut all);
    let banners = above_page(&mut all);
    let fields = form(&mut all);
    for message in &all {
        message.set_open(true);
    }
    let fold = button("Fold All");
    fold.set_halign(gtk::Align::Start);
    fold.connect_clicked(move |fold| {
        let open = !all.first().is_some_and(Message::open);
        for message in &all {
            message.set_open(open);
        }
        fold.set_label(if open { "Fold All" } else { "Unfold All" });
    });
    let note = button("Show a Note");
    note.connect_clicked(glib::clone!(
        #[strong]
        stage,
        move |_| stage.note("“Clock” was removed from the bar.")
    ));
    stage.not_while_risky(&note, Rc::new(Cell::new(true)));
    let risky = button("Try a Risky Change");
    risky.connect_clicked(glib::clone!(
        #[strong]
        stage,
        move |_| stage.risky(|_| {})
    ));
    let tries = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    tries.append(&fold);
    tries.append(&note);
    tries.append(&risky);

    let command = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let missing = Message::new(
        Kind::Warning,
        Placement::Page,
        "The night light needs wlsunset. Install it with this command.",
    );
    missing.set_open(true);
    command.append(&missing);
    command.append(&self::command("sudo zypper install wlsunset"));

    let empties = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    empties.set_homogeneous(true);
    for (part, failed) in [
        (
            empty(
                None,
                "Searching…",
                "Turn on the device to find it here.",
                None,
            ),
            false,
        ),
        (
            empty(
                Some("printer-symbolic"),
                "No printers",
                "Printers in your network show up by themselves.",
                Some("Add Printer…"),
            ),
            false,
        ),
        (
            empty(
                Some("dialog-error-symbolic"),
                "No answer from Bluetooth",
                "The Bluetooth service isn't running.",
                Some("Show Details"),
            ),
            true,
        ),
    ] {
        if failed {
            part.add_css_class("failed");
        }
        let card = card(&[]);
        card.append(&part);
        empties.append(&card);
    }

    let content = content();
    content.append(&label("Messages", "st-title"));
    content.append(&tries);
    content.append(&section("At the row it is about", &[rows.upcast_ref()]));
    content.append(&section("At a field of a form", &[fields.upcast_ref()]));
    content.append(&section(
        "Between the cards of a page",
        &[pages.upcast_ref()],
    ));
    content.append(&section("Above the page", &[banners.upcast_ref()]));
    content.append(&section("With a command to copy", &[command.upcast_ref()]));
    content.append(&section("Badges", &[badges().upcast_ref()]));
    content.append(&section(
        "Loading, empty and failed",
        &[empties.upcast_ref()],
    ));
    content
}
