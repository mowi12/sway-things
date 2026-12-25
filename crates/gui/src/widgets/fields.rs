// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What everything to type in and to choose from has around it: the outline that closes around a
//! field, the buttons of a number, the lines of a drop-down.
//!
//! A page works with GTK's own widget and puts what these functions return on the page.

use gtk::prelude::*;
use sway_things_ui::number::{Names, number};
use sway_things_ui::{Field, Password, Search};

use crate::i18n::{msg, tr};

/// `spin` with its buttons.
pub fn boxed(spin: &gtk::SpinButton) -> gtk::Box {
    let whole = number(
        spin,
        Names {
            less: tr(msg!("Less")),
            more: tr(msg!("More")),
        },
    );
    follow(spin, &whole);
    whole
}

/// `entry` with its outline.
pub fn framed(entry: &gtk::Entry) -> Field {
    let field = Field::new(entry);
    follow(entry, &field);
    field
}

/// Lets `whole`, which is around `child`, take its place: aligned as it was, and hidden with it.
fn follow(child: &impl IsA<gtk::Widget>, whole: &impl IsA<gtk::Widget>) {
    whole.set_halign(child.halign());
    whole.set_valign(child.valign());
    child.set_halign(gtk::Align::Fill);
    child.set_valign(gtk::Align::Fill);
    child
        .bind_property("visible", whole.as_ref(), "visible")
        .sync_create()
        .build();
}

/// A drop-down of `labels`.
pub fn drop_down(labels: &[&str]) -> gtk::DropDown {
    let dropdown = gtk::DropDown::from_strings(labels);
    sway_things_ui::choices(&dropdown);
    dropdown
}

/// A drop-down of the texts in `labels` with a field that finds them by a part of their text.
pub fn searched_drop_down(labels: &gtk::StringList) -> gtk::DropDown {
    let text = gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        gtk::Expression::NONE,
        "string",
    );
    let dropdown = gtk::DropDown::new(Some(labels.clone()), Some(text));
    dropdown.set_enable_search(true);
    dropdown.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    sway_things_ui::choices(&dropdown);
    dropdown
}

/// What can be typed in, and what is put on the page for it.
#[derive(Debug, Clone)]
pub struct Typed {
    /// GTK's entry, with the text and its signals.
    pub entry: gtk::Editable,
    /// The entry with what is around it.
    pub shown: gtk::Widget,
}

impl Typed {
    /// The same with the widget name `name`, by which tests find the entry.
    pub fn named(self, name: &str) -> Self {
        self.entry.set_widget_name(name);
        self
    }
}

/// An entry with `text`, in which Enter does what the dialog is for.
pub fn entry(text: &str) -> Typed {
    let entry = gtk::Entry::builder()
        .text(text)
        .activates_default(true)
        .build();
    Typed {
        shown: framed(&entry).upcast(),
        entry: entry.upcast(),
    }
}

/// The same for something secret: a password or a key.
pub fn secret(text: &str) -> Typed {
    let password = password();
    password.entry().set_text(text);
    Typed {
        entry: password.entry().clone().upcast(),
        shown: password.upcast(),
    }
}

/// Puts `label` above `shown` in `content`, as the name of `spoken` for screen readers: the field
/// in it, or itself.
pub fn labeled(
    content: &gtk::Box,
    label: &str,
    spoken: &impl IsA<gtk::Widget>,
    shown: &impl IsA<gtk::Widget>,
) {
    let label = gtk::Label::new(Some(label));
    label.set_xalign(0.0);
    label.add_css_class(crate::style::DIM);
    spoken
        .upcast_ref::<gtk::Widget>()
        .update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
    content.append(&label);
    content.append(shown);
}

/// A field for a password.
pub fn password() -> Password {
    let password = Password::new();
    password.set_eye_name(tr(msg!("Show the password")));
    password.entry().set_activates_default(true);
    password
}

/// A search field that says `text`, which is what it finds.
pub fn search(text: &str) -> Search {
    Search::new(&[text], tr(msg!("Clear the search")))
}
