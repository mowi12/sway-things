// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The parts of the page's forms to add a VPN: labeled fields with room for an error below.

use gtk::prelude::*;
use sway_things_core::i18n::Text;
use sway_things_core::network::{new_vpn, wireguard};

use crate::style;
use crate::widgets::fields::{Typed, labeled};
use crate::widgets::message;

/// An error of a field, as the form shows it.
pub(super) trait FieldText {
    /// What is wrong.
    fn text(&self) -> Text;
}

impl FieldText for wireguard::FieldError {
    fn text(&self) -> Text {
        wireguard::FieldError::text(self)
    }
}

impl FieldText for new_vpn::FieldError {
    fn text(&self) -> Text {
        new_vpn::FieldError::text(self)
    }
}

/// A field of the form: its entry and the error below it.
#[derive(Clone)]
pub(super) struct Input {
    pub(super) entry: gtk::Editable,
    pub(super) error: gtk::Label,
}

impl Input {
    /// The entry's text.
    pub(super) fn text(&self) -> String {
        self.entry.text().trim().to_owned()
    }

    /// Shows `error` below the field, or nothing. An empty field shows none: it only keeps
    /// "Add" off.
    pub(super) fn show(&self, error: Option<impl FieldText>) {
        let error = error.filter(|_| !self.text().is_empty());
        self.error.set_visible(error.is_some());
        if let Some(error) = error {
            self.error.set_text(&error.text().translated());
        }
    }
}

/// Puts `field`, labeled `label`, with `hint` below it if given and room for its error, into
/// `fields`.
pub(super) fn input(fields: &gtk::Box, label: &str, field: Typed, hint: Option<&str>) -> Input {
    labeled(fields, label, &field.entry, &field.shown);
    if let Some(hint) = hint {
        let hint = gtk::Label::new(Some(hint));
        hint.set_xalign(0.0);
        hint.add_css_class(style::DIM);
        fields.append(&hint);
    }
    let error = error_label(fields);
    Input {
        entry: field.entry,
        error,
    }
}

/// An error message below a field, hidden.
pub(super) fn error_label(fields: &gtk::Box) -> gtk::Label {
    let error = gtk::Label::new(None);
    error.set_visible(false);
    fields.append(&message::wrap(message::Kind::Error, &error));
    error
}
