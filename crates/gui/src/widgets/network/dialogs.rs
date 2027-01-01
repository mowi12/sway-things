// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialogs of the Network page: a Wi-Fi password (for a new network, or when the secret agent
//! asks again), a VPN's sign-in (the fields its plugin asks for, or the steps of an OpenConnect
//! sign-in), a hidden network, a connection's details, and forgetting a network.
//!
//! Network names and what a VPN plugin says are untrusted: they only ever go into label text,
//! window titles and dialog messages, which GTK shows as plain text.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::network::{Security, VpnField, check_password, check_ssid};

use crate::i18n::{Msg, msg, tr, trf};
use crate::style;
use crate::widgets::dialog::{Dialog, Opened, is_confirmed};
use crate::widgets::fields::{self, Typed, entry, labeled, secret};
use crate::widgets::message;
use sway_things_ui::ask::Weight;
use sway_things_ui::{Busy, Check, Password};

/// The securities the hidden network dialog offers, with their labels.
const HIDDEN_SECURITY: [(Security, Msg); 3] = [
    // TRANSLATORS: The security of a Wi-Fi network: none.
    (Security::Open, msg!("None")),
    (Security::Personal, msg!("WPA & WPA2 Personal")),
    (Security::Wpa3Personal, msg!("WPA3 Personal")),
];

/// What the password dialog shows.
pub struct PasswordSpec {
    /// The question.
    pub title: String,
    /// What to do, below it.
    pub body: &'static str,
    /// The network's security, which says which passwords it takes.
    pub security: Security,
    /// Whether to say that the password is saved for all users.
    pub saved_note: bool,
}

/// Asks for a Wi-Fi password; `done` gets it, or `None`.
pub fn password(
    parent: Option<&gtk::Window>,
    spec: &PasswordSpec,
    done: impl FnOnce(Option<String>) + 'static,
) -> Dialog<String> {
    let (dialog, content) = Dialog::new(parent, &spec.title, done);
    let body = gtk::Label::new(Some(spec.body));
    crate::widgets::text::wrap_centered(&body);
    body.set_max_width_chars(40);
    content.append(&body);
    let (password, hint) = password_field(&content, spec.security);
    let entry = password.entry().clone();
    if spec.saved_note {
        let note = gtk::Label::new(Some(tr(msg!("Saved for all users of this computer"))));
        note.set_xalign(0.0);
        note.add_css_class(style::DIM);
        content.append(&note);
    }
    let security = spec.security;
    if let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Connect")))) {
        let check = glib::clone!(
            #[weak]
            accept,
            #[weak]
            entry,
            #[weak]
            hint,
            move || {
                let valid = check_password(security, &entry.text()).is_ok();
                accept.set_sensitive(valid);
                show_validity(&hint, valid || entry.text().is_empty());
            }
        );
        check();
        entry.connect_changed(move |_| check());
        let answer = dialog.clone();
        accept.connect_clicked(glib::clone!(
            #[weak]
            entry,
            move |_| answer.finish(Some(entry.text().to_string()))
        ));
    }
    dialog.window().present();
    entry.grab_focus();
    dialog
}

/// Asks for the `fields` of a VPN plugin under `title`, with the plugin's `description` (may be
/// empty) above them; `done` gets their values in order, or `None`.
pub fn vpn(
    parent: Option<&gtk::Window>,
    title: &str,
    description: &str,
    fields: &[VpnField],
    remembered: &[bool],
    may_keep: &[bool],
    done: impl FnOnce(Option<(Vec<String>, Vec<bool>)>) + 'static,
) -> Dialog<(Vec<String>, Vec<bool>)> {
    let (dialog, content) = Dialog::new(parent, title, done);
    if !description.trim().is_empty() {
        let body = gtk::Label::new(Some(description.trim()));
        crate::widgets::text::wrap_centered(&body);
        body.set_max_width_chars(40);
        content.append(&body);
    }
    let mut choices = Vec::new();
    let entries: Vec<gtk::Editable> = fields
        .iter()
        .zip(remembered.iter().copied().chain(std::iter::repeat(false)))
        .zip(may_keep.iter().copied().chain(std::iter::repeat(false)))
        .map(|((field, remembered), may_keep)| {
            let Typed { entry, shown } = typed(field);
            labeled(&content, &field.label, &entry, &shown);
            let remember = may_keep.then(|| remember_choice(remembered));
            if let Some(remember) = &remember {
                content.append(remember);
            }
            choices.push(remember);
            entry
        })
        .collect();
    if let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Connect")))) {
        let answer = dialog.clone();
        let values = entries.clone();
        accept.connect_clicked(move |_| {
            answer.finish(Some((
                values
                    .iter()
                    .map(|entry| entry.text().to_string())
                    .collect(),
                choices
                    .iter()
                    .map(|choice| choice.as_ref().is_some_and(CheckButtonExt::is_active))
                    .collect(),
            )));
        });
    }
    dialog.window().present();
    if let Some(first) = entries
        .iter()
        .find(|entry| entry.text().is_empty())
        .or_else(|| entries.first())
    {
        first.grab_focus();
    }
    dialog
}

/// What a sign-in dialog asks with, and what is put in the dialog for it.
struct Shown {
    widget: gtk::Widget,
    shown: gtk::Widget,
}

/// Reads the answer of the field a sign-in dialog shows.
type Reading = Rc<RefCell<Option<(String, Box<dyn Fn() -> String>, Option<Check>)>>>;

/// The sign-in to an OpenConnect VPN: one dialog that walks through the steps, showing the field
/// openconnect asks for with the server's message, then a ring until the next one.
#[derive(Clone)]
pub struct SignInDialog {
    dialog: Dialog<()>,
    message: gtk::Label,
    fields: gtk::Box,
    status: gtk::Box,
    status_label: gtk::Label,
    accept: gtk::Button,
    /// The label of the field shown, how to read its answer, and the choice to remember it.
    current: Reading,
    /// Whether to remember the answer, by field label; the last choice for a field asked twice.
    chosen: Rc<RefCell<HashMap<String, bool>>>,
}

impl SignInDialog {
    /// A sign-in dialog titled `title`: `answer` gets each answer, `done` gets `None` when it is
    /// canceled (Cancel, Escape, closing it) and `Some` when it was [`finish`](Self::finish)ed.
    pub fn new(
        parent: Option<&gtk::Window>,
        title: &str,
        answer: impl Fn(String) + 'static,
        done: impl FnOnce(Option<()>) + 'static,
    ) -> Self {
        let (dialog, content) = Dialog::new(parent, title, done);
        let message = gtk::Label::new(None);
        crate::widgets::text::wrap_centered(&message);
        message.set_max_width_chars(40);
        message.set_visible(false);
        content.append(&message);
        let fields = gtk::Box::new(gtk::Orientation::Vertical, 12);
        content.append(&fields);
        let status = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        status.set_halign(gtk::Align::Center);
        let busy = Busy::default();
        busy.set_valign(gtk::Align::Center);
        let status_label = gtk::Label::new(None);
        status_label.add_css_class(style::DIM);
        status.append(&busy);
        status.append(&status_label);
        content.append(&status);
        let accept = dialog
            .buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Continue"))))
            .unwrap_or_default();
        let current: Reading = Rc::default();
        let sign_in = Self {
            dialog,
            message,
            fields,
            status,
            status_label,
            accept,
            current,
            chosen: Rc::default(),
        };
        let answering = sign_in.clone();
        sign_in.accept.connect_clicked(move |_| {
            let read = answering.current.borrow_mut().take();
            if let Some((label, read, remember)) = read {
                answering
                    .chosen
                    .borrow_mut()
                    .insert(label, remember.is_some_and(|choice| choice.is_active()));
                let value = read();
                answering.working();
                answer(value);
            }
        });
        sign_in.working();
        sign_in.dialog.window().present();
        sign_in
    }

    /// Asks for `field`, filled in with its value, with the server's `message` (may be empty)
    /// above it. `remember` is the choice to remember the answer, on or off; `None` offers
    /// none (a one-time code).
    pub fn ask(&self, message: &str, field: &VpnField, remember: Option<bool>) {
        self.message.set_text(message.trim());
        self.message.set_visible(!message.trim().is_empty());
        while let Some(child) = self.fields.first_child() {
            self.fields.remove(&child);
        }
        let (Shown { widget, shown }, read): (_, Box<dyn Fn() -> String>) =
            if field.choices.is_empty() {
                let Typed { entry, shown } = typed(field);
                let reading = entry.clone();
                let widget = entry.upcast();
                (
                    Shown { widget, shown },
                    Box::new(move || reading.text().to_string()),
                )
            } else {
                let labels: Vec<&str> = field.choices.iter().map(String::as_str).collect();
                let choice = crate::widgets::fields::drop_down(&labels);
                if let Some(at) = field
                    .choices
                    .iter()
                    .position(|choice| *choice == field.value)
                    .and_then(|at| u32::try_from(at).ok())
                {
                    choice.set_selected(at);
                }
                let choices = field.choices.clone();
                let reading = choice.clone();
                let widget = choice.upcast::<gtk::Widget>();
                let shown = widget.clone();
                (
                    Shown { widget, shown },
                    Box::new(move || {
                        usize::try_from(reading.selected())
                            .ok()
                            .and_then(|i| choices.get(i))
                            .cloned()
                            .unwrap_or_default()
                    }),
                )
            };
        labeled(&self.fields, &field.label, &widget, &shown);
        let remember = remember.map(remember_choice);
        if let Some(remember) = &remember {
            self.fields.append(remember);
        }
        self.current
            .replace(Some((field.label.clone(), read, remember)));
        self.fields.set_visible(true);
        self.status.set_visible(false);
        self.accept.set_sensitive(true);
        widget.grab_focus();
    }

    /// Says that the sign-in continues in the browser.
    pub fn browser(&self) {
        self.waiting(tr(msg!("Continue the sign-in in your browser…")));
    }

    /// Shows the ring while openconnect works.
    fn working(&self) {
        self.waiting(tr(msg!("Signing in…")));
    }

    fn waiting(&self, text: &str) {
        self.current.replace(None);
        self.message.set_visible(false);
        self.fields.set_visible(false);
        self.status_label.set_text(text);
        self.status.set_visible(true);
        self.accept.set_sensitive(false);
    }

    /// Closes the dialog once the sign-in ended.
    pub fn finish(&self) {
        self.dialog.finish(Some(()));
    }

    /// The dialog, to close it or find its window.
    pub fn opened(&self) -> Opened {
        self.dialog.opened()
    }

    /// Whether the user chose to remember each answer, by field label.
    pub fn chosen(&self) -> HashMap<String, bool> {
        self.chosen.borrow().clone()
    }
}

/// The choice to remember the answer of the field above it, on if it is `remembered`.
fn remember_choice(remembered: bool) -> Check {
    let remember = Check::new(tr(msg!("Remember")));
    remember.set_active(remembered);
    remember.add_css_class("st-vpn-remember");
    remember
}

/// The hidden network a user typed in: its SSID, security and password.
pub type Hidden = (String, Security, Option<String>);

/// Asks for a hidden network; `done` gets it, or `None`.
pub fn hidden(
    parent: Option<&gtk::Window>,
    done: impl FnOnce(Option<Hidden>) + 'static,
) -> Dialog<Hidden> {
    let (dialog, content) = Dialog::new(parent, tr(msg!("Connect to Hidden Network")), done);
    let Typed { entry: ssid, shown } = entry("");
    labeled(&content, tr(msg!("Network name")), &ssid, &shown);
    let labels: Vec<&str> = HIDDEN_SECURITY
        .iter()
        .map(|(_, label)| tr(*label))
        .collect();
    let security = crate::widgets::fields::drop_down(&labels);
    security.set_selected(1);
    labeled(&content, tr(msg!("Security")), &security, &security);
    let password_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&password_box);
    let (password, hint) = password_field(&password_box, Security::Personal);
    let entry = password.entry().clone();
    let chosen = |dropdown: &gtk::DropDown| {
        usize::try_from(dropdown.selected())
            .ok()
            .and_then(|i| HIDDEN_SECURITY.get(i))
            .map_or(Security::Personal, |(security, _)| *security)
    };
    if let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Connect")))) {
        let check = glib::clone!(
            #[weak]
            accept,
            #[weak]
            ssid,
            #[weak]
            security,
            #[weak]
            entry,
            #[weak]
            hint,
            #[weak]
            password_box,
            #[weak]
            password,
            move || {
                let kind = chosen(&security);
                password_box.set_visible(kind.needs_password());
                password.set_needed(needed(kind));
                hint.set_text(password_hint(kind));
                let password_ok =
                    !kind.needs_password() || check_password(kind, &entry.text()).is_ok();
                show_validity(&hint, password_ok || entry.text().is_empty());
                accept.set_sensitive(check_ssid(&ssid.text()).is_ok() && password_ok);
            }
        );
        check();
        let on_ssid = check.clone();
        ssid.connect_changed(move |_| on_ssid());
        let on_password = check.clone();
        entry.connect_changed(move |_| on_password());
        security.connect_selected_notify(move |_| check());
        let answer = dialog.clone();
        accept.connect_clicked(glib::clone!(
            #[weak]
            ssid,
            #[weak]
            security,
            #[weak]
            entry,
            move |_| {
                let kind = chosen(&security);
                let password = kind.needs_password().then(|| entry.text().to_string());
                answer.finish(Some((ssid.text().to_string(), kind, password)));
            }
        ));
    }
    dialog.window().present();
    ssid.grab_focus();
    dialog
}

/// Shows `rows` (a label and a value each) about the connection `title`. The values can be
/// selected, to copy them.
pub fn details(parent: Option<&gtk::Window>, title: &str, rows: &[(&str, String)]) -> Dialog<()> {
    let (dialog, content) = Dialog::new(parent, title, |_| {});
    let grid = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(6)
        .margin_top(4)
        .build();
    for (row, (label, value)) in (0..).zip(rows) {
        let name = gtk::Label::new(Some(label));
        name.set_xalign(0.0);
        name.set_yalign(0.0);
        name.add_css_class(style::DIM);
        let value = gtk::Label::new(Some(value));
        value.set_selectable(true);
        crate::widgets::text::wrap(&value);
        value.set_hexpand(true);
        value.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
        grid.attach(&name, 0, row, 1, 1);
        grid.attach(&value, 1, row, 1, 1);
    }
    content.append(&grid);
    dialog.buttons(&content, tr(msg!("Close")), None);
    dialog.window().present();
    dialog
}

/// Asks whether to forget the network `name`.
pub async fn confirm_forget(name: &str, window: Option<&gtk::Window>) -> bool {
    crate::widgets::live::confirm_forget(
        &trf(msg!("Forget “{network}”?"), &[("network", &name)]),
        tr(msg!(
            "Its password is removed from this computer, and it won't connect automatically anymore"
        )),
        window,
    )
    .await
}

/// Asks whether to remove the VPN `name`.
pub async fn confirm_remove_vpn(name: &str, window: Option<&gtk::Window>) -> bool {
    is_confirmed(
        window,
        (
            &trf(msg!("Remove VPN “{vpn}”?"), &[("vpn", &name)]),
            tr(msg!(
                "Its settings and keys are removed from this computer for all users"
            )),
        ),
        tr(msg!("Remove")),
        Weight::Removes,
    )
    .await
}

/// A labeled password field for `security` in `content`, with the hint below; both returned.
fn password_field(content: &gtk::Box, security: Security) -> (Password, gtk::Label) {
    let password = fields::password();
    password.set_needed(needed(security));
    labeled(content, tr(msg!("Password")), password.entry(), &password);
    let hint = gtk::Label::new(Some(password_hint(security)));
    hint.set_xalign(0.0);
    content.append(&message::wrap(message::Kind::Error, &hint));
    message::show_as(&hint, message::Kind::Plain);
    (password, hint)
}

/// How many characters a password for `security` has at least, as far as the field shows it.
fn needed(security: Security) -> u16 {
    match security {
        Security::Personal => 8,
        _ => 0,
    }
}

/// What can be typed in for `field`, filled in with its value.
fn typed(field: &VpnField) -> Typed {
    if field.secret {
        secret(&field.value)
    } else {
        entry(&field.value)
    }
}

/// What a password for `security` must be.
fn password_hint(security: Security) -> &'static str {
    match security {
        Security::Personal => tr(msg!("8 to 63 characters")),
        _ => tr(msg!("Not empty")),
    }
}

/// Shows `hint` as an error while the password isn't `valid`.
fn show_validity(hint: &gtk::Label, valid: bool) {
    message::show_as(
        hint,
        if valid {
            message::Kind::Plain
        } else {
            message::Kind::Error
        },
    );
}
