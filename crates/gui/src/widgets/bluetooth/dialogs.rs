// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialogs of the Bluetooth page: the questions of the pairing agent, renaming a device and
//! forgetting one.
//!
//! Device names are untrusted: they only ever go into label text and dialog messages, which GTK
//! shows as plain text.

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bluetooth::passkey_text;

use crate::i18n::{msg, tr, trf};
use crate::style;

/// The style class of the digits of a passkey already typed on the device.
const TYPED: &str = "st-passkey-typed";

/// A text field in a dialog.
pub struct Field {
    /// Its label.
    pub label: &'static str,
    /// What it starts with.
    pub text: String,
    /// Whether a text can be accepted.
    pub valid: fn(&str) -> bool,
}

/// What a dialog shows.
pub struct Spec {
    /// The question, in bold.
    pub title: String,
    /// What to do or check.
    pub body: String,
    /// A code to compare or type, large.
    pub code: Option<String>,
    /// A text field.
    pub field: Option<Field>,
    /// A dim line below.
    pub note: Option<String>,
    /// The label of the button that accepts; `None` for a dialog that only shows something.
    pub accept: Option<&'static str>,
}

/// An open dialog. It answers with the field's text (empty without one) on accept.
#[derive(Clone)]
pub struct Dialog {
    question: crate::widgets::dialog::Dialog<String>,
    typed: gtk::Label,
    untyped: gtk::Label,
    note: gtk::Label,
}

impl Dialog {
    /// Opens a dialog with `spec` over `parent`. `done` gets the answer once; closing the dialog
    /// any way but the accept button counts as no.
    pub fn open(
        parent: Option<&gtk::Window>,
        spec: &Spec,
        done: impl FnOnce(Option<String>) + 'static,
    ) -> Self {
        let (dialog, content) = crate::widgets::dialog::Dialog::new(parent, &spec.title, done);
        content.append(&centered(&spec.body));

        let typed = gtk::Label::new(None);
        typed.add_css_class(TYPED);
        let untyped = gtk::Label::new(None);
        if let Some(code) = &spec.code {
            untyped.set_text(code);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            line.set_halign(gtk::Align::Center);
            line.add_css_class("st-passkey");
            line.append(&typed);
            line.append(&untyped);
            content.append(&line);
        }

        let entry = spec.field.as_ref().map(|field| {
            let label = gtk::Label::new(Some(field.label));
            label.set_xalign(0.0);
            label.add_css_class(style::DIM);
            let entry = gtk::Entry::builder()
                .text(&field.text)
                .activates_default(true)
                .build();
            entry.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
            content.append(&label);
            content.append(&crate::widgets::fields::framed(&entry));
            (entry, field.valid)
        });

        let note = centered(spec.note.as_deref().unwrap_or_default());
        note.add_css_class(style::DIM);
        note.set_visible(spec.note.is_some());
        content.append(&note);

        if let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), spec.accept) {
            if let Some((entry, valid)) = &entry {
                let valid = *valid;
                accept.set_sensitive(valid(&entry.text()));
                entry.connect_changed(glib::clone!(
                    #[weak]
                    accept,
                    move |entry| accept.set_sensitive(valid(&entry.text()))
                ));
            }
            let text = entry.as_ref().map(|(entry, _)| entry.clone());
            let answer = dialog.clone();
            accept.connect_clicked(move |_| {
                let text = text.as_ref().map(|entry| entry.text().to_string());
                answer.finish(Some(text.unwrap_or_default()));
            });
        }
        dialog.window().present();
        if let Some((entry, _)) = &entry {
            entry.grab_focus();
        }
        Self {
            question: dialog,
            typed,
            untyped,
            note,
        }
    }

    /// Shows that `entered` digits of the code are typed on the device.
    pub fn set_typed(&self, passkey: u32, entered: u16) {
        let (typed, untyped) = split_typed(passkey, entered);
        self.typed.set_text(&typed);
        self.untyped.set_text(&untyped);
        self.note.set_text(&trf(
            msg!("{count} of 6 digits typed"),
            &[("count", &entered.min(6))],
        ));
        self.note.set_visible(true);
    }

    /// Closes the dialog without an answer, as when BlueZ cancels.
    pub fn close(&self) {
        self.question.close();
    }

    /// The dialog's window.
    pub fn window(&self) -> &gtk::Window {
        self.question.window()
    }
}

/// A centered label that wraps, for plain text.
fn centered(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    crate::widgets::text::wrap_centered(&label);
    label.set_max_width_chars(40);
    label
}

/// `passkey` as a device shows it, in two groups of three digits (`012 345`).
pub fn grouped(passkey: u32) -> String {
    let digits = passkey_text(passkey);
    let (first, second) = digits.split_at(digits.len().saturating_sub(3));
    format!("{first} {second}")
}

/// [`grouped`] split after the first `entered` digits.
fn split_typed(passkey: u32, entered: u16) -> (String, String) {
    let code = grouped(passkey);
    let mut digits = 0;
    let at = code
        .char_indices()
        .find(|(_, c)| {
            if c.is_ascii_digit() {
                digits += 1;
            }
            digits > usize::from(entered)
        })
        .map_or(code.len(), |(at, _)| at);
    let (typed, untyped) = code.split_at(at);
    (typed.to_owned(), untyped.to_owned())
}

/// Asks whether to forget the device `name`.
pub async fn confirm_forget(name: &str, window: Option<&gtk::Window>) -> bool {
    crate::widgets::live::confirm_forget(
        &trf(msg!("Forget “{device}”?"), &[("device", &name)]),
        tr(msg!(
            "The pairing is removed. To use the device again, pair it again."
        )),
        window,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passkeys_are_grouped_and_split_after_the_typed_digits() {
        assert_eq!(grouped(12_345), "012 345");
        assert_eq!(
            split_typed(481_520, 0),
            (String::new(), "481 520".to_owned())
        );
        assert_eq!(
            split_typed(481_520, 2),
            ("48".to_owned(), "1 520".to_owned())
        );
        assert_eq!(
            split_typed(481_520, 3),
            ("481 ".to_owned(), "520".to_owned())
        );
        assert_eq!(
            split_typed(481_520, 6),
            ("481 520".to_owned(), String::new())
        );
        assert_eq!(
            split_typed(481_520, 9),
            ("481 520".to_owned(), String::new())
        );
    }
}
