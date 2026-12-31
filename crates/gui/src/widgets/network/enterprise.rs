// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog for a WPA Enterprise (802.1X) network: how to sign in, the account or the
//! certificate, and how the network's server is checked.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;
use sway_things_core::network::enterprise::{
    Enterprise, Field, FieldError, Inner, Method, ServerCheck,
};

use crate::i18n::{msg, tr, trf};
use crate::style;
use crate::widgets::dialog::Dialog;
use crate::widgets::fields::{Typed, entry, labeled, secret};
use crate::widgets::message;

/// The sign-in methods, as the drop-down offers them: their own names.
const METHODS: [(Method, &str); 3] = [
    (Method::Peap, "PEAP"),
    (Method::Ttls, "TTLS"),
    (Method::Tls, "TLS"),
];

/// The ways a password goes inside the tunnel, as the drop-down offers them.
const INNER: [(Inner, &str); 2] = [(Inner::Mschapv2, "MSCHAPv2"), (Inner::Pap, "PAP")];

/// The ways the server is checked, by index in the drop-down.
const SYSTEM: u32 = 0;
const FILE: u32 = 1;
const NONE: u32 = 2;

/// A field with its entry and the error below it.
#[derive(Clone)]
struct Input {
    entry: gtk::Editable,
    error: gtk::Label,
}

impl Input {
    /// The entry's text, trimmed.
    fn text(&self) -> String {
        self.entry.text().trim().to_owned()
    }

    /// Shows `error` below the field, or nothing. An empty field shows none: it only keeps
    /// "Connect" off.
    fn show(&self, error: Option<&FieldError>) {
        let error = error.filter(|_| !self.text().is_empty());
        self.error.set_visible(error.is_some());
        if let Some(error) = error {
            self.error.set_text(&error.text().translated());
        }
    }
}

/// A button that chooses a file and then shows its name.
#[derive(Clone)]
struct FilePick {
    button: gtk::Button,
    path: Rc<RefCell<Option<PathBuf>>>,
}

impl FilePick {
    /// The chosen file.
    fn path(&self) -> Option<PathBuf> {
        self.path.borrow().clone()
    }

    /// Opens the file chooser on a click; `changed` is called once a file is chosen.
    fn on_click(&self, title: &'static str, changed: impl Fn() + Clone + 'static) {
        let pick = self.clone();
        self.button.connect_clicked(move |button| {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(tr(msg!("Certificates and keys"))));
            for suffix in ["pem", "crt", "cer", "der", "key", "p12", "pfx"] {
                filter.add_suffix(suffix);
            }
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            let chooser = gtk::FileDialog::builder()
                .title(title)
                .modal(true)
                .filters(&filters)
                .build();
            let pick = pick.clone();
            let changed = changed.clone();
            let window = button.root().and_downcast::<gtk::Window>();
            chooser.open(window.as_ref(), gio::Cancellable::NONE, move |result| {
                if let Some(path) = result.ok().and_then(|file| file.path()) {
                    pick.set(path);
                    changed();
                }
            });
        });
    }

    /// Takes `path` as the chosen file.
    fn set(&self, path: PathBuf) {
        // Untrusted: plain text, never markup.
        let name = path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        );
        self.button.set_label(&name);
        self.button.set_tooltip_text(Some(&path.to_string_lossy()));
        self.path.replace(Some(path));
    }
}

/// The fields of the dialog.
#[derive(Clone)]
struct Form {
    method: gtk::DropDown,
    identity: Input,
    anonymous: Input,
    password_part: gtk::Box,
    inner: gtk::DropDown,
    password: Input,
    certificate_part: gtk::Box,
    client_cert: FilePick,
    private_key: FilePick,
    key_password: Input,
    server: gtk::DropDown,
    ca_part: gtk::Box,
    ca_cert: FilePick,
    domain: Input,
    domain_hint: gtk::Label,
    unchecked: gtk::Widget,
    files_note: gtk::Widget,
}

impl Form {
    /// The chosen method.
    fn method(&self) -> Method {
        pick(&METHODS, &self.method).unwrap_or_default()
    }

    /// What the fields have.
    fn enterprise(&self) -> Enterprise {
        let domain = self.domain.text();
        let server = match self.server.selected() {
            FILE => ServerCheck::File {
                ca: self.ca_cert.path().unwrap_or_default(),
                domain,
            },
            NONE => ServerCheck::None,
            _ => ServerCheck::System { domain },
        };
        Enterprise {
            method: self.method(),
            identity: self.identity.text(),
            anonymous_identity: self.anonymous.text(),
            inner: pick(&INNER, &self.inner).unwrap_or_default(),
            // Passwords as typed: spaces may belong to them.
            password: self.password.entry.text().to_string().into(),
            client_cert: self.client_cert.path(),
            private_key: self.private_key.path(),
            key_password: self.key_password.entry.text().to_string().into(),
            server,
        }
    }

    /// Shows the fields the choices need and the errors; whether it can connect.
    fn check(&self) -> bool {
        let method = self.method();
        self.password_part.set_visible(method.uses_password());
        self.certificate_part.set_visible(!method.uses_password());
        let server = self.server.selected();
        self.ca_part.set_visible(server == FILE);
        self.domain.entry.set_visible(server != NONE);
        self.domain_hint.set_visible(server != NONE);
        self.domain_hint.set_text(if server == FILE {
            tr(msg!(
                "Optional, the end of the server's name, like example.org"
            ))
        } else {
            tr(msg!("The end of the server's name, like example.org"))
        });
        self.unchecked.set_visible(server == NONE);
        self.files_note
            .set_visible(!method.uses_password() || server == FILE);
        let result = self.enterprise().check();
        let error = result.as_ref().err();
        self.domain.show(
            error
                .filter(|(field, _)| *field == Field::Domain)
                .map(|(_, error)| error),
        );
        if server == NONE {
            self.domain.error.set_visible(false);
        }
        result.is_ok()
    }

    /// Calls `check` whenever a field changes.
    fn on_change(&self, check: &(impl Fn() + Clone + 'static)) {
        for input in [
            &self.identity,
            &self.anonymous,
            &self.password,
            &self.key_password,
            &self.domain,
        ] {
            let check = check.clone();
            input.entry.connect_changed(move |_| check());
        }
        for dropdown in [&self.method, &self.inner, &self.server] {
            let check = check.clone();
            dropdown.connect_selected_notify(move |_| check());
        }
        self.client_cert
            .on_click(tr(msg!("Choose Your Certificate")), check.clone());
        self.private_key
            .on_click(tr(msg!("Choose Your Private Key")), check.clone());
        self.ca_cert
            .on_click(tr(msg!("Choose the CA Certificate")), check.clone());
    }
}

/// The value chosen in `dropdown` of `choices`.
fn pick<T: Copy>(choices: &[(T, &str)], dropdown: &gtk::DropDown) -> Option<T> {
    usize::try_from(dropdown.selected())
        .ok()
        .and_then(|index| choices.get(index))
        .map(|(value, _)| *value)
}

/// Asks how to sign in to the 802.1X network `network`; `done` gets it, or `None`.
pub fn form(
    parent: Option<&gtk::Window>,
    network: &str,
    done: impl FnOnce(Option<Enterprise>) + 'static,
) -> Dialog<Enterprise> {
    let (dialog, content) = Dialog::new(
        parent,
        &trf(msg!("Connect to “{network}”"), &[("network", &network)]),
        done,
    );
    dialog
        .window()
        .set_default_width(crate::widgets::dialog::Width::Medium.pixels());
    let fields = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(560)
        .child(&fields)
        .build();
    content.append(&scrolled);
    let form = build_fields(&fields);
    let saved = gtk::Label::new(Some(tr(msg!("Saved only for you on this computer"))));
    saved.set_xalign(0.0);
    saved.add_css_class(style::DIM);
    content.append(&saved);

    let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Connect"))))
    else {
        return dialog;
    };
    let check = {
        let form = form.clone();
        let accept = accept.clone();
        move || accept.set_sensitive(form.check())
    };
    check();
    form.on_change(&check);
    let answer = dialog.clone();
    let identity = form.identity.entry.clone();
    accept.connect_clicked(move |_| answer.finish(Some(form.enterprise())));
    dialog.window().present();
    identity.grab_focus();
    dialog
}

/// Puts the fields into `fields`: the method and account, the password or the certificate, and
/// the server check.
fn build_fields(fields: &gtk::Box) -> Form {
    let method = dropdown(&METHODS.map(|(_, label)| label), "method");
    labeled(fields, tr(msg!("Sign-in method")), &method, &method);
    let identity = input(
        fields,
        tr(msg!("User name")),
        entry("").named("identity"),
        None,
    );
    let anonymous = input(
        fields,
        tr(msg!("Anonymous identity")),
        entry("").named("anonymous-identity"),
        Some(tr(msg!(
            "Optional, sent before the connection is encrypted"
        ))),
    );

    let password_part = gtk::Box::new(gtk::Orientation::Vertical, 12);
    fields.append(&password_part);
    let inner = dropdown(&INNER.map(|(_, label)| label), "inner");
    labeled(
        &password_part,
        tr(msg!("Inner authentication")),
        &inner,
        &inner,
    );
    let password = input(
        &password_part,
        tr(msg!("Password")),
        secret("").named("password"),
        None,
    );

    let certificate_part = gtk::Box::new(gtk::Orientation::Vertical, 12);
    fields.append(&certificate_part);
    let client_cert = file_pick("client-cert");
    labeled(
        &certificate_part,
        tr(msg!("Your certificate")),
        &client_cert.button,
        &client_cert.button,
    );
    let private_key = file_pick("private-key");
    labeled(
        &certificate_part,
        tr(msg!("Your private key")),
        &private_key.button,
        &private_key.button,
    );
    let key_password = input(
        &certificate_part,
        tr(msg!("Password of the private key")),
        secret("").named("key-password"),
        Some(tr(msg!("Optional"))),
    );

    let (server, ca_part, ca_cert) = server_fields(fields);
    let domain = input(fields, tr(msg!("Domain")), entry("").named("domain"), None);
    let domain_hint = hint(fields, "");
    let unchecked = message::new(
        message::Kind::Warning,
        tr(msg!(
            "The server isn't checked. Anyone nearby could pose as this network and get your password."
        )),
    );
    fields.append(&unchecked);
    let files_note = message::new(
        message::Kind::Info,
        tr(msg!(
            "The connection reads the files where they are. Keep them there."
        )),
    );
    fields.append(&files_note);
    Form {
        method,
        identity,
        anonymous,
        password_part,
        inner,
        password,
        certificate_part,
        client_cert,
        private_key,
        key_password,
        server,
        ca_part,
        ca_cert,
        domain,
        domain_hint,
        unchecked: unchecked.upcast(),
        files_note: files_note.upcast(),
    }
}

/// The choice of how the server is checked and the CA file's part, in `fields`.
fn server_fields(fields: &gtk::Box) -> (gtk::DropDown, gtk::Box, FilePick) {
    let mut choices = [""; 3];
    choices[SYSTEM as usize] = tr(msg!("With the system's certificates"));
    choices[FILE as usize] = tr(msg!("With a CA certificate"));
    choices[NONE as usize] = tr(msg!("Don't check"));
    let server = dropdown(&choices, "server-check");
    labeled(fields, tr(msg!("Check the server")), &server, &server);
    let ca_part = gtk::Box::new(gtk::Orientation::Vertical, 12);
    fields.append(&ca_part);
    let ca_cert = file_pick("ca-cert");
    labeled(
        &ca_part,
        tr(msg!("CA certificate")),
        &ca_cert.button,
        &ca_cert.button,
    );
    (server, ca_part, ca_cert)
}

/// A drop-down of `labels`, with the widget name `name` by which tests find it.
fn dropdown(labels: &[&str], name: &str) -> gtk::DropDown {
    let dropdown = crate::widgets::fields::drop_down(labels);
    dropdown.set_widget_name(name);
    dropdown
}

/// A button that chooses a file, named `name`.
fn file_pick(name: &str) -> FilePick {
    let button = gtk::Button::with_label(tr(msg!("Choose File…")));
    button.set_widget_name(name);
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    }
    FilePick {
        button,
        path: Rc::new(RefCell::new(None)),
    }
}

/// A dim hint saying `text` below a field in `fields`.
fn hint(fields: &gtk::Box, text: &str) -> gtk::Label {
    let hint = gtk::Label::new(Some(text));
    crate::widgets::text::wrap(&hint);
    hint.add_css_class(style::DIM);
    fields.append(&hint);
    hint
}

/// Puts `field`, labeled `label`, with `note` below it if given and room for its error, into
/// `fields`.
fn input(fields: &gtk::Box, label: &str, field: Typed, note: Option<&str>) -> Input {
    labeled(fields, label, &field.entry, &field.shown);
    if let Some(note) = note {
        hint(fields, note);
    }
    let error = gtk::Label::new(None);
    error.set_visible(false);
    fields.append(&message::wrap(message::Kind::Error, &error));
    Input {
        entry: field.entry,
        error,
    }
}
