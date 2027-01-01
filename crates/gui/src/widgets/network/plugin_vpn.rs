// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The forms to add an OpenConnect VPN or an OpenVPN connection: only what is needed to reach
//! the server. Passwords are asked when the VPN connects, where the sign-in offers to remember
//! them.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use sway_things_core::network::NetworkManager;
use sway_things_core::network::new_vpn::{
    self, Authentication, NewVpn, OpenConnect, OpenVpn, Protocol,
};

use super::form::{Input, error_label, input};
use crate::i18n::{msg, tr, trf};
use crate::style;
use crate::widgets::dialog::Dialog;
use crate::widgets::fields::{entry, labeled};
use crate::widgets::message;

/// The fields of a form: the VPN they make, and how they show what is wrong.
trait Fields: Clone + 'static {
    /// The VPN as the fields have it.
    fn vpn(&self) -> NewVpn;
    /// Checks every field and shows its error; whether the VPN can be added.
    fn check(&self) -> bool;
    /// Calls `check` whenever a field changes.
    fn on_change(&self, check: &Rc<dyn Fn()>);
    /// The field to start in.
    fn first(&self) -> gtk::Widget;
}

/// The fields of the OpenConnect form.
#[derive(Clone)]
struct OpenConnectFields {
    name: Input,
    server: Input,
    protocol: gtk::DropDown,
}

impl Fields for OpenConnectFields {
    fn vpn(&self) -> NewVpn {
        let protocol = usize::try_from(self.protocol.selected())
            .ok()
            .and_then(|index| Protocol::ALL.get(index))
            .copied()
            .unwrap_or_default();
        NewVpn::OpenConnect(OpenConnect {
            name: self.name.text(),
            server: self.server.text(),
            protocol,
        })
    }

    fn check(&self) -> bool {
        self.name.show(new_vpn::check_name(&self.name.text()).err());
        self.server
            .show(new_vpn::check_server(&self.server.text()).err());
        self.vpn().check().is_ok()
    }

    fn on_change(&self, check: &Rc<dyn Fn()>) {
        for input in [&self.name, &self.server] {
            let check = Rc::clone(check);
            input.entry.connect_changed(move |_| check());
        }
        let check = Rc::clone(check);
        self.protocol.connect_selected_notify(move |_| check());
    }

    fn first(&self) -> gtk::Widget {
        self.name.entry.clone().upcast()
    }
}

/// The fields of the OpenVPN form; those the authentication doesn't use are hidden.
#[derive(Clone)]
struct OpenVpnFields {
    name: Input,
    server: Input,
    ca: Input,
    authentication: gtk::DropDown,
    password: gtk::Box,
    username: Input,
    certificates: gtk::Box,
    certificate: Input,
    key: Input,
}

impl OpenVpnFields {
    fn authentication(&self) -> Authentication {
        usize::try_from(self.authentication.selected())
            .ok()
            .and_then(|index| Authentication::ALL.get(index))
            .copied()
            .unwrap_or_default()
    }
}

impl Fields for OpenVpnFields {
    fn vpn(&self) -> NewVpn {
        NewVpn::OpenVpn(OpenVpn {
            name: self.name.text(),
            server: self.server.text(),
            ca: self.ca.text(),
            authentication: self.authentication(),
            username: self.username.text(),
            certificate: self.certificate.text(),
            key: self.key.text(),
        })
    }

    fn check(&self) -> bool {
        let authentication = self.authentication();
        self.password.set_visible(authentication.has_password());
        self.certificates
            .set_visible(authentication.has_certificates());
        self.name.show(new_vpn::check_name(&self.name.text()).err());
        self.server
            .show(new_vpn::check_server(&self.server.text()).err());
        for file in [&self.ca, &self.certificate, &self.key] {
            file.show(new_vpn::check_file(&file.text()).err());
        }
        self.vpn().check().is_ok()
    }

    fn on_change(&self, check: &Rc<dyn Fn()>) {
        for input in [
            &self.name,
            &self.server,
            &self.ca,
            &self.username,
            &self.certificate,
            &self.key,
        ] {
            let check = Rc::clone(check);
            input.entry.connect_changed(move |_| check());
        }
        let check = Rc::clone(check);
        self.authentication
            .connect_selected_notify(move |_| check());
    }

    fn first(&self) -> gtk::Widget {
        self.name.entry.clone().upcast()
    }
}

/// Asks for an OpenConnect VPN and adds it through `nm`; `done` gets `Some` once it is added,
/// `None` if the form was closed.
pub fn openconnect(
    parent: Option<&gtk::Window>,
    nm: NetworkManager,
    done: impl FnOnce(Option<()>) + 'static,
) -> Dialog<()> {
    run(
        parent,
        nm,
        tr(msg!("Add OpenConnect VPN")),
        |fields| {
            let name = input(fields, tr(msg!("Name")), entry("").named("name"), None);
            let server = input(
                fields,
                tr(msg!("Server")),
                entry("").named("server"),
                Some(tr(msg!("For example vpn.example.org"))),
            );
            let labels: Vec<&str> = Protocol::ALL.iter().map(|p| p.label()).collect();
            let protocol = crate::widgets::fields::drop_down(&labels);
            protocol.set_widget_name("protocol");
            labeled(fields, tr(msg!("Protocol")), &protocol, &protocol);
            fields.append(&message::new(
                message::Kind::Plain,
                tr(msg!(
                    "The server asks for your user name and password when the VPN connects"
                )),
            ));
            OpenConnectFields {
                name,
                server,
                protocol,
            }
        },
        done,
    )
}

/// Asks for an OpenVPN connection and adds it through `nm`; `done` gets `Some` once it is
/// added, `None` if the form was closed.
pub fn openvpn(
    parent: Option<&gtk::Window>,
    nm: NetworkManager,
    done: impl FnOnce(Option<()>) + 'static,
) -> Dialog<()> {
    run(
        parent,
        nm,
        tr(msg!("Add OpenVPN Connection")),
        openvpn_fields,
        done,
    )
}

/// Puts the fields of the OpenVPN form into `fields`.
fn openvpn_fields(fields: &gtk::Box) -> OpenVpnFields {
    let name = input(fields, tr(msg!("Name")), entry("").named("name"), None);
    let server = input(
        fields,
        tr(msg!("Server")),
        entry("").named("server"),
        Some(tr(msg!("For example vpn.example.org:1194"))),
    );
    let ca = file_input(fields, tr(msg!("CA Certificate")), "ca", None);
    let labels: Vec<String> = Authentication::ALL
        .iter()
        .map(|kind| kind.text().translated())
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let authentication = crate::widgets::fields::drop_down(&labels);
    authentication.set_widget_name("authentication");
    labeled(
        fields,
        tr(msg!("Authentication")),
        &authentication,
        &authentication,
    );

    let password = gtk::Box::new(gtk::Orientation::Vertical, 12);
    fields.append(&password);
    let username = input(
        &password,
        tr(msg!("User Name")),
        entry("").named("username"),
        Some(tr(msg!("The password is asked when the VPN connects"))),
    );
    let certificates = gtk::Box::new(gtk::Orientation::Vertical, 12);
    fields.append(&certificates);
    let certificate = file_input(&certificates, tr(msg!("Certificate")), "certificate", None);
    let key = file_input(
        &certificates,
        tr(msg!("Private Key")),
        "key",
        Some(tr(msg!(
            "Its password, if it has one, is asked when the VPN connects"
        ))),
    );
    OpenVpnFields {
        name,
        server,
        ca,
        authentication,
        password,
        username,
        certificates,
        certificate,
        key,
    }
}

/// A field for a file, labeled `label` and named `name`: its path, typed in or chosen with
/// "Choose…", with `hint` below it if given.
fn file_input(fields: &gtk::Box, label: &str, name: &str, hint: Option<&str>) -> Input {
    let path = entry("").named(name);
    let (path, shown) = (path.entry, path.shown);
    path.set_hexpand(true);
    let choose = gtk::Button::with_label(tr(msg!("Choose…")));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&shown);
    line.append(&choose);
    let title = gtk::Label::new(Some(label));
    title.set_xalign(0.0);
    title.add_css_class(style::DIM);
    path.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])]);
    fields.append(&title);
    fields.append(&line);
    if let Some(hint) = hint {
        let hint = gtk::Label::new(Some(hint));
        hint.set_xalign(0.0);
        hint.add_css_class(style::DIM);
        fields.append(&hint);
    }
    let error = error_label(fields);
    let chosen = path.clone();
    let heading = label.to_owned();
    choose.connect_clicked(move |button| {
        let window = button.root().and_downcast::<gtk::Window>();
        let chooser = gtk::FileDialog::builder()
            .title(heading.as_str())
            .modal(true)
            .build();
        let chosen = chosen.clone();
        chooser.open(window.as_ref(), gio::Cancellable::NONE, move |result| {
            if let Some(path) = result.ok().and_then(|file| file.path()) {
                chosen.set_text(&path_text(&path));
            }
        });
    });
    Input { entry: path, error }
}

/// `path` as the field shows it.
fn path_text(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Shows a form titled `title` with the fields `build` puts in, and adds the VPN they make
/// through `nm`.
fn run<F: Fields>(
    parent: Option<&gtk::Window>,
    nm: NetworkManager,
    title: &str,
    build: impl FnOnce(&gtk::Box) -> F,
    done: impl FnOnce(Option<()>) + 'static,
) -> Dialog<()> {
    let (dialog, content) = Dialog::new(parent, title, done);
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
    let form = build(&fields);

    let failure = gtk::Label::new(None);
    failure.set_visible(false);
    content.append(&message::wrap(message::Kind::Error, &failure));
    let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(tr(msg!("Add")))) else {
        return dialog;
    };
    let saving = Rc::new(Cell::new(false));
    let check: Rc<dyn Fn()> = {
        let form = form.clone();
        let accept = accept.clone();
        let saving = Rc::clone(&saving);
        Rc::new(move || accept.set_sensitive(form.check() && !saving.get()))
    };
    check();
    form.on_change(&check);

    let answer = dialog.clone();
    let parent = parent.cloned();
    let first = form.first();
    accept.connect_clicked(move |accept| {
        let vpn = form.vpn();
        saving.set(true);
        accept.set_sensitive(false);
        accept.set_label(tr(msg!("Adding…")));
        failure.set_visible(false);
        let nm = nm.clone();
        let answer = answer.clone();
        let parent = parent.clone();
        let failure = failure.clone();
        let saving = Rc::clone(&saving);
        let accept = accept.clone();
        let check = Rc::clone(&check);
        glib::spawn_future_local(async move {
            match nm.add_vpn(&vpn).await {
                Ok(_) => answer.finish(Some(())),
                Err(error) => {
                    let text = trf(
                        msg!("Couldn't add the VPN: {error}"),
                        &[("error", &error.text().translated())],
                    );
                    answer.tell_if_closed(parent.as_ref(), &text);
                    failure.set_text(&text);
                    failure.set_visible(true);
                    saving.set(false);
                    accept.set_label(tr(msg!("Add")));
                    check();
                }
            }
        });
    });
    dialog.window().present();
    first.grab_focus();
    dialog
}
