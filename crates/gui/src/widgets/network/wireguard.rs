// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Adding a VPN on the Network page: the choice of its type, and the WireGuard form, empty or
//! filled from an imported `.conf` file.
//!
//! What an imported file holds is untrusted: it only goes into entries and label text, which GTK
//! shows as plain text, and from there, checked, to NetworkManager.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::network::NetworkManager;
use sway_things_core::network::wireguard::{
    self, ALL_TRAFFIC, Field, Import, Peer, Routing, WireGuard,
};

use super::form::{Input, error_label, input};
use crate::i18n::{msg, tr, trf};
use crate::style;
use crate::widgets::dialog::Dialog;
use crate::widgets::fields::{boxed, entry, labeled, secret};
use crate::widgets::message;

/// The WireGuard file named `file_name` with the `text`: what it holds with the suggested name,
/// or the message why it can't be used.
pub fn imported(file_name: &str, text: &str) -> Result<Import, String> {
    let mut import = wireguard::parse(text).map_err(|error| {
        trf(
            msg!("“{file}” can't be imported: {error}"),
            &[("file", &file_name), ("error", &error.text().translated())],
        )
    })?;
    import.wireguard.name = wireguard::suggested_name(file_name);
    Ok(import)
}

/// What the form starts with.
#[derive(Debug, Clone, Default)]
pub struct Start {
    /// The connection to fill in.
    pub wireguard: WireGuard,
    /// The keys of an imported file that are left out.
    pub ignored: Vec<String>,
    /// Whether it comes from a file, which holds the private key.
    pub imported: bool,
}

impl Start {
    /// An empty form: one peer that takes all traffic.
    pub fn empty() -> Self {
        Self {
            wireguard: WireGuard {
                peers: vec![Peer {
                    allowed_ips: wireguard::list(ALL_TRAFFIC),
                    ..Peer::default()
                }],
                ..WireGuard::default()
            },
            ..Self::default()
        }
    }

    /// The form for the imported file `import`.
    pub fn imported(import: Import) -> Self {
        Self {
            wireguard: import.wireguard,
            ignored: import.ignored,
            imported: true,
        }
    }
}

/// The fields of the form.
#[derive(Clone)]
struct Form {
    name: Input,
    private_key: Input,
    public_key: gtk::Label,
    public_key_line: gtk::Box,
    addresses: Input,
    dns: Input,
    peer_key: Input,
    endpoint: Input,
    allowed: Input,
    routing: gtk::Label,
    preshared: Input,
    keepalive: gtk::SpinButton,
    /// What is wrong with the other peers of a file, which have no fields.
    others: gtk::Label,
    /// Which DNS servers can't be used.
    unused_dns: gtk::Label,
    /// The connection as it started, for what the form doesn't show.
    start: Rc<WireGuard>,
}

impl Form {
    /// The connection as the fields have it.
    fn wireguard(&self) -> WireGuard {
        let optional = |input: &Input| Some(input.text()).filter(|text| !text.is_empty());
        let mut peers = vec![Peer {
            public_key: self.peer_key.text(),
            endpoint: optional(&self.endpoint),
            allowed_ips: wireguard::list(&self.allowed.text()),
            preshared_key: optional(&self.preshared).map(Into::into),
            keepalive: u16::try_from(self.keepalive.value_as_int())
                .ok()
                .filter(|seconds| *seconds > 0),
        }];
        peers.extend(self.start.peers.iter().skip(1).cloned());
        WireGuard {
            name: self.name.text(),
            private_key: self.private_key.text().into(),
            addresses: wireguard::list(&self.addresses.text()),
            dns: wireguard::list(&self.dns.text()),
            listen_port: self.start.listen_port,
            mtu: self.start.mtu,
            peers,
        }
    }

    /// Checks every field and shows its error; whether the connection can be added.
    fn check(&self) -> bool {
        let wireguard = self.wireguard();
        self.private_key
            .show(wireguard::check_key(&wireguard.private_key).err());
        let public = wireguard::public_key(&wireguard.private_key).ok();
        self.public_key_line.set_visible(public.is_some());
        self.public_key
            .set_text(public.as_deref().unwrap_or_default());
        self.addresses
            .show(wireguard::check_addresses(&wireguard.addresses).err());
        self.dns.show(wireguard::check_dns(&wireguard.dns).err());
        if let Some(peer) = wireguard.peers.first() {
            self.peer_key
                .show(wireguard::check_key(&peer.public_key).err());
            self.endpoint.show(
                peer.endpoint
                    .as_deref()
                    .and_then(|endpoint| wireguard::check_endpoint(endpoint).err()),
            );
            self.allowed
                .show(wireguard::check_allowed_ips(&peer.allowed_ips).err());
            self.routing
                .set_text(&Routing::of(&peer.allowed_ips).text().translated());
            self.preshared.show(
                peer.preshared_key
                    .as_deref()
                    .and_then(|key| wireguard::check_key(key).err()),
            );
        }
        let unused = wireguard.unused_dns().join(", ");
        self.unused_dns.set_visible(!unused.is_empty());
        self.unused_dns.set_text(&trf(
            msg!("Not used, because the VPN has no address of their IP version: {servers}"),
            &[("servers", &unused)],
        ));
        let checked = wireguard.check();
        let other = checked.as_ref().err().and_then(|(field, error)| {
            let (Field::PublicKey(peer)
            | Field::Endpoint(peer)
            | Field::AllowedIps(peer)
            | Field::PresharedKey(peer)) = field
            else {
                return None;
            };
            (*peer > 0).then(|| {
                trf(
                    msg!("Peer {number} of the file can't be used: {error}"),
                    &[
                        ("number", &(peer + 1)),
                        ("error", &error.text().translated()),
                    ],
                )
            })
        });
        self.others.set_visible(other.is_some());
        self.others.set_text(&other.unwrap_or_default());
        checked.is_ok()
    }

    /// Calls `check` whenever a field changes.
    fn on_change(&self, check: &(impl Fn() + Clone + 'static)) {
        for input in [
            &self.name,
            &self.private_key,
            &self.addresses,
            &self.dns,
            &self.peer_key,
            &self.endpoint,
            &self.allowed,
            &self.preshared,
        ] {
            let check = check.clone();
            input.entry.connect_changed(move |_| check());
        }
        let check = check.clone();
        self.keepalive.connect_value_changed(move |_| check());
    }
}

/// Makes `generate` put a new private key into `key`.
fn on_generate(generate: &gtk::Button, key: &Input) {
    let key = key.clone();
    generate.connect_clicked(move |_| match wireguard::generate_private_key() {
        Ok(new) => key.entry.set_text(&new),
        Err(error) => {
            key.error.set_text(&error.text().translated());
            key.error.set_visible(true);
        }
    });
}

/// Asks for a WireGuard connection, starting with `start`, and adds it through `nm`; `done`
/// gets `Some` once it is added, `None` if the form was closed.
pub fn form(
    parent: Option<&gtk::Window>,
    nm: NetworkManager,
    start: &Start,
    done: impl FnOnce(Option<()>) + 'static,
) -> Dialog<()> {
    let title = if start.imported {
        tr(msg!("Import WireGuard VPN"))
    } else {
        tr(msg!("Add WireGuard VPN"))
    };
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

    let (form, generate) = build_fields(&fields, start);

    let failure = gtk::Label::new(None);
    failure.set_visible(false);
    content.append(&message::wrap(message::Kind::Error, &failure));
    let add_label = if start.imported {
        tr(msg!("Import"))
    } else {
        tr(msg!("Add"))
    };
    let Some(accept) = dialog.buttons(&content, tr(msg!("Cancel")), Some(add_label)) else {
        return dialog;
    };
    let saving = Rc::new(Cell::new(false));
    let check = {
        let form = form.clone();
        let accept = accept.clone();
        let saving = Rc::clone(&saving);
        move || {
            let ok = form.check();
            accept.set_sensitive(ok && !saving.get());
        }
    };
    check();
    form.on_change(&check);
    on_generate(&generate, &form.private_key);

    let answer = dialog.clone();
    let parent = parent.cloned();
    let name_entry = form.name.entry.clone();
    accept.connect_clicked(move |accept| {
        let wireguard = form.wireguard();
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
        let check = check.clone();
        let label = add_label;
        glib::spawn_future_local(async move {
            match nm.add_wireguard(&wireguard).await {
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
                    accept.set_label(label);
                    check();
                }
            }
        });
    });
    dialog.window().present();
    name_entry.grab_focus();
    dialog
}

/// The notes about an imported file: it holds the private key, and which of its lines are left
/// out.
fn import_notes(fields: &gtk::Box, start: &Start) {
    if start.imported {
        fields.append(&message::new(
            message::Kind::Info,
            tr(msg!(
                "The file holds your private key. You can delete it once the VPN works."
            )),
        ));
    }
    if !start.ignored.is_empty() {
        fields.append(&message::new(
            message::Kind::Warning,
            trf(
                msg!("These lines of the file are left out and never run: {keys}"),
                &[("keys", &start.ignored.join(", "))],
            ),
        ));
    }
}

/// Puts the fields of the form for `start` into `fields`: the notes about an imported file, the
/// interface, the first peer and the others. Returns the form and the button that generates a
/// key.
fn build_fields(fields: &gtk::Box, start: &Start) -> (Form, gtk::Button) {
    import_notes(fields, start);

    let wireguard = &start.wireguard;
    let first = wireguard.peers.first().cloned().unwrap_or_default();
    let name = input(
        fields,
        tr(msg!("Name")),
        entry(&wireguard.name).named("name"),
        None,
    );
    let (private_key, public_key, public_key_line, generate) = key_fields(fields, wireguard);
    let addresses = input(
        fields,
        tr(msg!("Addresses")),
        entry(&wireguard.addresses.join(", ")).named("addresses"),
        Some(tr(msg!("For example 10.0.0.2/24"))),
    );
    let dns = input(
        fields,
        tr(msg!("DNS Servers")),
        entry(&wireguard.dns.join(", ")).named("dns"),
        Some(tr(msg!("Optional"))),
    );

    let peer_heading = gtk::Label::new(Some(tr(msg!("Server"))));
    peer_heading.set_xalign(0.0);
    peer_heading.add_css_class("heading");
    peer_heading.set_margin_top(8);
    fields.append(&peer_heading);
    let peer_key = input(
        fields,
        tr(msg!("Public Key")),
        entry(&first.public_key).named("peer-key"),
        None,
    );
    let endpoint = input(
        fields,
        tr(msg!("Endpoint")),
        entry(first.endpoint.as_deref().unwrap_or_default()).named("endpoint"),
        Some(tr(msg!("For example vpn.example.org:51820"))),
    );
    let allowed = input(
        fields,
        tr(msg!("Allowed IPs")),
        entry(&first.allowed_ips.join(", ")).named("allowed-ips"),
        None,
    );
    let routing = crate::widgets::text::wrapped(String::new());
    routing.set_widget_name("routing");
    routing.add_css_class(style::DIM);
    fields.append(&routing);
    let preshared = input(
        fields,
        tr(msg!("Preshared Key")),
        secret(first.preshared_key.as_ref().map_or("", |key| key.as_str())).named("preshared-key"),
        Some(tr(msg!("Optional"))),
    );
    let keepalive = gtk::SpinButton::with_range(0.0, f64::from(u16::MAX), 1.0);
    keepalive.set_value(f64::from(first.keepalive.unwrap_or(0)));
    labeled(
        fields,
        tr(msg!("Keepalive in Seconds")),
        &keepalive,
        &boxed(&keepalive),
    );
    let keepalive_hint = gtk::Label::new(Some(tr(msg!("0 sends none"))));
    keepalive_hint.set_xalign(0.0);
    keepalive_hint.add_css_class(style::DIM);
    fields.append(&keepalive_hint);
    other_peers(fields, &wireguard.peers);

    let form = Form {
        name,
        private_key,
        public_key,
        public_key_line,
        addresses,
        dns,
        peer_key,
        endpoint,
        allowed,
        routing,
        preshared,
        keepalive,
        others: error_label(fields),
        unused_dns: {
            let unused = gtk::Label::new(None);
            unused.set_visible(false);
            fields.append(&message::wrap(message::Kind::Warning, &unused));
            unused
        },
        start: Rc::new(start.wireguard.clone()),
    };
    (form, generate)
}

/// The private key with its button that makes a new one, and the public key that goes with it,
/// to copy to the server; the field, the public key's label and line, and the button.
fn key_fields(
    fields: &gtk::Box,
    wireguard: &WireGuard,
) -> (Input, gtk::Label, gtk::Box, gtk::Button) {
    let key = secret(&wireguard.private_key).named("private-key");
    let generate = gtk::Button::with_label(tr(msg!("Generate")));
    generate.set_tooltip_text(Some(tr(msg!("Make a new key pair"))));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let (key, shown) = (key.entry, key.shown);
    key.set_hexpand(true);
    line.append(&shown);
    line.append(&generate);
    let label = gtk::Label::new(Some(tr(msg!("Private Key"))));
    label.set_xalign(0.0);
    label.add_css_class(style::DIM);
    key.update_relation(&[gtk::accessible::Relation::LabelledBy(&[label.upcast_ref()])]);
    fields.append(&label);
    fields.append(&line);
    let error = error_label(fields);

    let public = gtk::Label::new(None);
    public.set_widget_name("public-key");
    public.set_selectable(true);
    public.set_xalign(0.0);
    public.set_hexpand(true);
    public.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    public.add_css_class("monospace");
    let public_name = gtk::Label::new(Some(tr(msg!("Public key"))));
    public_name.add_css_class(style::DIM);
    public.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
        public_name.upcast_ref()
    ])]);
    let copy_source = public.clone();
    let copy = sway_things_ui::copy_button::copy_button(
        crate::widgets::copy_block::copy_names(tr(msg!("Copy the public key for the server"))),
        move |button| button.clipboard().set_text(&copy_source.text()),
    );
    let public_line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    public_line.append(&public_name);
    public_line.append(&public);
    public_line.append(&copy);
    fields.append(&public_line);
    (
        Input {
            entry: key.upcast(),
            error,
        },
        public,
        public_line,
        generate,
    )
}

/// The peers after the first, which the form saves as they are.
fn other_peers(fields: &gtk::Box, peers: &[Peer]) {
    let others = peers.get(1..).unwrap_or_default();
    if others.is_empty() {
        return;
    }
    let heading = gtk::Label::new(Some(&trf(
        msg!("Other Peers ({count})"),
        &[("count", &others.len())],
    )));
    heading.set_xalign(0.0);
    heading.add_css_class("heading");
    heading.set_margin_top(8);
    fields.append(&heading);
    fields.append(&message::new(
        message::Kind::Plain,
        tr(msg!(
            "They are saved as they are. Change them later with “Edit…”."
        )),
    ));
    for peer in others {
        let text = match &peer.endpoint {
            Some(endpoint) => format!("{} · {endpoint}", peer.public_key),
            None => peer.public_key.clone(),
        };
        let line = gtk::Label::new(Some(&text));
        line.set_xalign(0.0);
        line.set_selectable(true);
        line.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        line.add_css_class("monospace");
        fields.append(&line);
    }
}
