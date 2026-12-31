// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the rows do: connect, switch on and off, forget, edit and show the details of a network,
//! a cable or a VPN, with the dialogs that ask first.
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use sway_things_core::delegate;
use sway_things_core::network::{
    ActiveState, Device, DeviceState, Network, NetworkManager, Security, band, new_vpn,
    signal_level,
};
use sway_things_ui::WaitButton;

use super::dialogs::PasswordSpec;
use super::text::{
    away_key, device_details, failed, ip_details, network_key, security_name, signal_quality,
    vpn_kind,
};
use super::{
    HIDDEN, NetworkPage, Target, Work, add_vpn, dialogs, enterprise, plugin_vpn, refresh,
    set_running, wireguard,
};
use crate::i18n::{msg, tr, trf};
use crate::widgets::problem::Problem;
use crate::widgets::system_switch::Answer;

impl NetworkPage {
    /// What the row with `key` stands for now.
    pub(super) fn target(&self, key: &str) -> Option<Target> {
        let imp = self.imp();
        let snapshot = imp.snapshot.borrow();
        let snapshot = snapshot.as_ref()?;
        if let Some(path) = key.strip_prefix("wired:") {
            return snapshot.device(path).cloned().map(Target::Wired);
        }
        if let Some(path) = key.strip_prefix("vpn:") {
            let vpn = snapshot.connection(path)?.clone();
            let active = snapshot.active_of(path).cloned();
            return Some(Target::Vpn(vpn, active));
        }
        let device = snapshot.device(imp.selected.borrow().as_deref()?)?.clone();
        if key.starts_with("net:") {
            return snapshot
                .networks(&device.path)
                .into_iter()
                .find(|n| network_key(n) == key)
                .map(|network| Target::Network(network, device));
        }
        snapshot
            .networks_away(&device.path)
            .into_iter()
            .find(|n| away_key(n) == key)
            .map(Target::Away)
    }

    /// The UUID of the saved connection the active connection at `active` uses.
    pub(super) fn connection_of(&self, active: Option<&str>) -> Option<String> {
        let snapshot = self.imp().snapshot.borrow();
        let snapshot = snapshot.as_ref()?;
        let active = snapshot.active_connection(active?)?;
        snapshot
            .connection(&active.connection)
            .map(|c| c.uuid.clone())
    }

    /// The UUID of the first of the saved connections at `paths`.
    pub(super) fn uuid_of(&self, paths: &[String]) -> Option<String> {
        let snapshot = self.imp().snapshot.borrow();
        let snapshot = snapshot.as_ref()?;
        paths
            .iter()
            .find_map(|path| snapshot.connection(path))
            .map(|c| c.uuid.clone())
    }

    /// What a network row's button does: connect (asking for a password if needed), cancel that
    /// while it runs, disconnect, or set up a network the page can't connect to by itself.
    pub(super) fn main_action(&self, key: &str) {
        let Some(Target::Network(network, device)) = self.target(key) else {
            return;
        };
        match self.running(key) {
            Some(Work::Connect) => {
                self.cancel(key);
                return;
            }
            Some(_) => return,
            None => {}
        }
        if network.active.is_some() {
            let name = network.name.clone();
            self.run(key, Work::Disconnect, move |nm| async move {
                nm.disconnect_device(&device.path).await.map_err(|error| {
                    failed(
                        msg!("Couldn't disconnect from “{network}”: {error}"),
                        &name,
                        &error,
                    )
                })
            });
        } else if network.saved.is_empty() && network.security == Security::Enterprise {
            self.ask_enterprise(key, network, device);
        } else if network.saved.is_empty() && !network.security.supported() {
            self.open_editor(delegate::NEW_WIFI);
        } else if network.saved.is_empty() && network.security.needs_password() {
            self.ask_password(key, network, device);
        } else {
            self.connect(key, network, device, None);
        }
    }

    /// Asks for the password of `network` and connects to it.
    pub(super) fn ask_password(&self, key: &str, network: Network, device: Device) {
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let id = key.to_owned();
        let spec = PasswordSpec {
            title: trf(
                msg!("Connect to “{network}”"),
                &[("network", &network.name)],
            ),
            body: tr(msg!("Enter the password of the Wi-Fi network")),
            security: network.security,
            saved_note: true,
        };
        let dialog = dialogs::password(window.as_ref(), &spec, move |password| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            if let Some(password) = password {
                page.connect(&id, network, device, Some(password));
            }
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Asks how to sign in to the 802.1X `network` and connects to it.
    fn ask_enterprise(&self, key: &str, network: Network, device: Device) {
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let id = key.to_owned();
        let title = network.name.clone();
        let dialog = enterprise::form(window.as_ref(), &title, move |enterprise| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            let Some(enterprise) = enterprise else {
                return;
            };
            let name = network.name.clone();
            page.run_connection(&id, &device.path.clone(), move |nm| async move {
                let active = nm.connect_enterprise(&device, &network, &enterprise).await;
                let result = match active {
                    Ok(active) => nm.wait_connected(&active, Some(&device.path)).await,
                    Err(error) => Err(error),
                };
                result.map_err(|error| {
                    failed(
                        msg!("Couldn't connect to “{network}”: {error}"),
                        &name,
                        &error,
                    )
                })
            });
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Connects `device` to `network`, with `password` for a new one, and waits until it is
    /// connected or fails.
    pub(super) fn connect(
        &self,
        key: &str,
        network: Network,
        device: Device,
        password: Option<String>,
    ) {
        let name = network.name.clone();
        self.run_connection(key, &device.path.clone(), move |nm| async move {
            let active = nm
                .connect_network(&device, &network, password.as_deref())
                .await;
            let result = match active {
                Ok(active) => nm.wait_connected(&active, Some(&device.path)).await,
                Err(error) => Err(error),
            };
            result.map_err(|error| {
                failed(
                    msg!("Couldn't connect to “{network}”: {error}"),
                    &name,
                    &error,
                )
            })
        });
    }

    /// Asks for a hidden network, or cancels the connection to the one asked for.
    pub(super) fn hidden_clicked(&self) {
        if self.running(HIDDEN).is_some() {
            self.cancel(HIDDEN);
        } else {
            self.ask_hidden();
        }
    }

    /// Asks for a hidden network and connects to it.
    pub(super) fn ask_hidden(&self) {
        let Some(device) = self.imp().selected.borrow().clone() else {
            return;
        };
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let dialog = dialogs::hidden(window.as_ref(), move |hidden| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            let Some((ssid, security, password)) = hidden else {
                return;
            };
            page.show_hidden(Some(&ssid));
            page.run_connection(HIDDEN, &device.clone(), move |nm| async move {
                let active = nm
                    .connect_hidden(&device, &ssid, security, password.as_deref())
                    .await;
                let result = match active {
                    Ok(active) => nm.wait_connected(&active, Some(&device)).await,
                    Err(error) => Err(error),
                };
                result.map_err(|error| {
                    failed(
                        msg!("Couldn't connect to “{network}”: {error}"),
                        &ssid,
                        &error,
                    )
                })
            });
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Asks which kind of VPN to add, then for its settings: WireGuard, the plugins' that are
    /// installed, or a file.
    pub(super) fn ask_add_vpn(&self) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        // A second click while it looks for the plugins opens no second dialog.
        if self.imp().choosing_vpn.replace(true) {
            return;
        }
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let installed = gio::spawn_blocking(move || {
                [
                    (add_vpn::Kind::OpenConnect, new_vpn::OPENCONNECT),
                    (add_vpn::Kind::OpenVpn, new_vpn::OPENVPN),
                ]
                .into_iter()
                .filter(|(_, service)| nm.has_vpn_plugin(service))
                .map(|(kind, _)| kind)
                .collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().choosing_vpn.set(false);
            let mut kinds = vec![add_vpn::Kind::WireGuard];
            kinds.extend(installed);
            kinds.push(add_vpn::Kind::Import);
            page.choose_vpn_kind(kinds);
        });
    }

    /// Asks which of the `kinds` of VPN to add, then for its settings.
    fn choose_vpn_kind(&self, kinds: Vec<add_vpn::Kind>) {
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let dialog = add_vpn::choose_kind(window.as_ref(), kinds, move |kind| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            match kind {
                Some(add_vpn::Kind::WireGuard) => {
                    page.ask_wireguard(&wireguard::Start::empty());
                }
                Some(kind @ (add_vpn::Kind::OpenConnect | add_vpn::Kind::OpenVpn)) => {
                    page.ask_plugin_vpn(kind);
                }
                Some(add_vpn::Kind::Import) => {
                    let window = page.root().and_downcast::<gtk::Window>();
                    let weak = page.downgrade();
                    add_vpn::choose_file(window.as_ref(), move |path| {
                        if let Some(page) = weak.upgrade() {
                            page.import_file(path);
                        }
                    });
                }
                None => {}
            }
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Opens the form of an OpenConnect or OpenVPN connection.
    fn ask_plugin_vpn(&self, kind: add_vpn::Kind) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        self.show_error("");
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let refresh_nm = nm.clone();
        let done = move |added: Option<()>| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            if added.is_some() {
                let weak = page.downgrade();
                glib::spawn_future_local(async move {
                    refresh(&weak, &refresh_nm).await;
                });
            }
        };
        let dialog = if kind == add_vpn::Kind::OpenConnect {
            plugin_vpn::openconnect(window.as_ref(), nm, done)
        } else {
            plugin_vpn::openvpn(window.as_ref(), nm, done)
        };
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Imports the VPN file at `path`: a WireGuard file opens the form with what it holds,
    /// another goes to the plugin it is for, through nmcli. What goes wrong shows at the top.
    /// The file chooser calls it, and tests do.
    pub fn import_file(&self, path: std::path::PathBuf) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        self.show_error("");
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let read = add_vpn::read_file(path.clone()).await;
            let result = match read {
                Ok((name, text)) => match new_vpn::file_kind(&name, &text) {
                    Some(new_vpn::FileKind::WireGuard) => match wireguard::imported(&name, &text) {
                        Ok(import) => {
                            if let Some(page) = weak.upgrade() {
                                page.ask_wireguard(&wireguard::Start::imported(import));
                            }
                            return;
                        }
                        Err(error) => Err(error),
                    },
                    Some(new_vpn::FileKind::Plugin(importer)) => {
                        import_with(&nm, importer, &name, path).await
                    }
                    None => Err(trf(
                        msg!("“{file}” isn't a WireGuard, OpenVPN, vpnc or Libreswan file"),
                        &[("file", &name)],
                    )),
                },
                Err(error) => Err(error),
            };
            let Some(page) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(()) => {
                    refresh(&weak, &nm).await;
                }
                Err(error) => page.show_error(&error),
            }
        });
    }

    /// Opens the WireGuard form with `start`.
    pub(super) fn ask_wireguard(&self, start: &wireguard::Start) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        self.show_error("");
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let refresh_nm = nm.clone();
        let dialog = wireguard::form(window.as_ref(), nm, start, move |added| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            page.imp().dialog.replace(None);
            if added.is_some() {
                let weak = page.downgrade();
                glib::spawn_future_local(async move {
                    refresh(&weak, &refresh_nm).await;
                });
            }
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// What runs on the row with `key`.
    fn running(&self, key: &str) -> Option<Work> {
        self.imp().running.on(key)
    }

    /// Cancels the connection to the network of the row with `key`, on the device it runs on.
    /// [`run_connection`](Self::run_connection) drops its result.
    fn cancel(&self, key: &str) {
        let imp = self.imp();
        let Some(nm) = imp.nm.borrow().clone() else {
            return;
        };
        let device = imp.connecting.borrow().get(key).cloned();
        if let Some(device) = device.filter(|_| imp.running.cancel(key)) {
            glib::spawn_future_local(async move { stop(&nm, &device).await });
        }
    }

    /// Ends the connection that the switch of the row with `key` is starting. If it is too early
    /// for that, the switch turns it off once it is up.
    pub(super) fn cancel_switch(&self, key: &str) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        if self.running(key) != Some(Work::Connect) {
            return;
        }
        match self.target(key) {
            Some(Target::Wired(device)) => {
                glib::spawn_future_local(async move { stop(&nm, &device.path).await });
            }
            Some(Target::Vpn(vpn, _)) => {
                glib::spawn_future_local(async move {
                    // Asked now: it may have started after the page last looked.
                    let Ok(snapshot) = nm.snapshot().await else {
                        return;
                    };
                    if let Some(active) = snapshot.active_of(&vpn.path) {
                        #[allow(
                            clippy::let_underscore_must_use,
                            reason = "it may have ended meanwhile, and the connection reports what came of it"
                        )]
                        let _ = nm.deactivate(&active.path).await;
                    }
                });
            }
            _ => {}
        }
    }

    /// Forgets the saved network of the row with `key`, or removes its VPN, asking first.
    pub(super) fn forget(&self, key: &str) {
        let (name, saved) = match self.target(key) {
            Some(Target::Network(network, _)) => (network.name, network.saved),
            Some(Target::Away(network)) => (network.name, network.saved),
            Some(Target::Vpn(vpn, _)) => {
                self.remove_vpn(key, vpn.name, vpn.path);
                return;
            }
            _ => return,
        };
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let id = key.to_owned();
        glib::spawn_future_local(async move {
            if !dialogs::confirm_forget(&name, window.as_ref()).await {
                return;
            }
            if let Some(page) = weak.upgrade() {
                page.run(&id, Work::Forget, move |nm| async move {
                    nm.forget(&saved).await.map_err(|error| {
                        failed(msg!("Couldn't forget “{network}”: {error}"), &name, &error)
                    })
                });
            }
        });
    }

    /// Asks whether to remove the VPN `name` (the row with `key`), saved at `path`, and deletes
    /// it on yes; while it is on, it ends.
    fn remove_vpn(&self, key: &str, name: String, path: String) {
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let id = key.to_owned();
        glib::spawn_future_local(async move {
            if !dialogs::confirm_remove_vpn(&name, window.as_ref()).await {
                return;
            }
            if let Some(page) = weak.upgrade() {
                page.run(&id, Work::Remove, move |nm| async move {
                    nm.forget(&[path]).await.map_err(|error| {
                        failed(msg!("Couldn't remove “{vpn}”: {error}"), &name, &error)
                    })
                });
            }
        });
    }

    /// Forgets the remembered user name and password of the VPN of the row with `key`.
    pub(super) fn forget_sign_in(&self, key: &str) {
        let Some(Target::Vpn(vpn, _)) = self.target(key) else {
            return;
        };
        let (name, path) = (vpn.name, vpn.path);
        self.imp().keep.borrow_mut().remove(&path);
        self.run(key, Work::Forget, move |nm| async move {
            nm.forget_sign_in(&path).await.map_err(|error| {
                failed(
                    msg!("Couldn't forget the sign-in of “{vpn}”: {error}"),
                    &name,
                    &error,
                )
            })
        });
    }

    /// Keeps or forgets the sign-in of each VPN that came up since it was answered
    /// ([`Keep`](sway_things_core::network::Keep)), and drops what waits for a VPN that didn't come up.
    pub(super) fn keep_sign_ins(&self) {
        let imp = self.imp();
        let Some(nm) = imp.nm.borrow().clone() else {
            return;
        };
        let snapshot = imp.snapshot.borrow();
        let Some(snapshot) = snapshot.as_ref() else {
            return;
        };
        let mut ready = Vec::new();
        imp.keep.borrow_mut().retain(|path, keep| {
            let state = snapshot
                .active
                .iter()
                .find(|active| active.connection == *path)
                .map(|active| active.state);
            match state {
                Some(ActiveState::Activated) => {
                    ready.push((path.clone(), keep.clone()));
                    false
                }
                Some(ActiveState::Activating | ActiveState::Unknown) => true,
                Some(ActiveState::Deactivating | ActiveState::Deactivated) | None => false,
            }
        });
        for (path, keep) in ready {
            let nm = nm.clone();
            glib::spawn_future_local(async move {
                // The VPN is up; a sign-in that couldn't be kept is asked for next time.
                if let Err(error) = nm.remember_sign_in(&path, &keep).await {
                    glib::g_warning!("sway-things", "Keeping a VPN's sign-in failed: {error}");
                }
            });
        }
    }

    /// Opens the saved connection of the row with `key` in nm-connection-editor.
    pub(super) fn edit(&self, key: &str) {
        let uuid = match self.target(key) {
            Some(Target::Network(network, _)) => self.uuid_of(&network.saved),
            Some(Target::Away(network)) => self.uuid_of(&network.saved),
            Some(Target::Wired(device)) => self.connection_of(device.active_connection.as_deref()),
            Some(Target::Vpn(vpn, _)) => Some(vpn.uuid),
            None => None,
        };
        match uuid.as_deref().and_then(delegate::edit_connection) {
            Some([option, uuid]) => self.open_editor(&[option.as_str(), uuid.as_str()]),
            None => self.show_error(tr(msg!(
                "This connection can't be opened in nm-connection-editor"
            ))),
        }
    }

    /// Shows the details of the connection of the row with `key`.
    pub(super) fn show_details(&self, key: &str) {
        let (title, rows) = match self.target(key) {
            Some(Target::Network(network, device)) => {
                let ap = self.imp().snapshot.borrow().as_ref().and_then(|s| {
                    s.access_points
                        .iter()
                        .find(|ap| ap.path == network.access_point)
                        .cloned()
                });
                let mut rows = vec![(
                    tr(msg!("Signal")),
                    trf(
                        msg!("{quality} ({percent} %)"),
                        &[
                            ("quality", &signal_quality(signal_level(network.strength))),
                            ("percent", &network.strength),
                        ],
                    ),
                )];
                if let Some(band) = ap.as_ref().and_then(|ap| band(ap.frequency)) {
                    rows.push((tr(msg!("Frequency")), band.to_owned()));
                }
                rows.push((
                    tr(msg!("Security")),
                    security_name(network.security).to_owned(),
                ));
                rows.extend(device_details(&device));
                (format!("“{}”", network.name), rows)
            }
            Some(Target::Wired(device)) => (tr(msg!("Wired")).to_owned(), device_details(&device)),
            Some(Target::Vpn(vpn, active)) => {
                let mut rows = vec![(tr(msg!("Type")), vpn_kind(&vpn.kind).to_owned())];
                if let Some(active) = active {
                    rows.extend(ip_details(active.ip4.as_ref(), active.ip6.as_ref()));
                }
                (vpn.name, rows)
            }
            _ => return,
        };
        let window = self.root().and_downcast::<gtk::Window>();
        let weak = self.downgrade();
        let dialog = dialogs::details(window.as_ref(), &title, &rows);
        dialog.window().connect_destroy(move |_| {
            if let Some(page) = weak.upgrade() {
                page.imp().dialog.replace(None);
            }
        });
        self.imp().dialog.replace(Some(dialog.window().clone()));
    }

    /// Runs `action` for the row with `key`, which shows that `work` runs meanwhile. What goes
    /// wrong shows below the row.
    pub(super) fn run<F, Fut>(&self, key: &str, work: Work, action: F)
    where
        F: FnOnce(NetworkManager) -> Fut + 'static,
        Fut: Future<Output = Result<(), String>> + 'static,
    {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        self.clear_problem(key);
        let weak = self.downgrade();
        let key = key.to_owned();
        glib::spawn_future_local(async move {
            let result = follow_work(&weak, &nm, &key, work, action(nm.clone())).await;
            if let Some(page) = weak.upgrade().filter(|_| key == HIDDEN) {
                page.show_hidden(None);
            }
            if let (Err(error), Some(page)) = (result, weak.upgrade()) {
                page.say_problem(&key, error);
            }
        });
    }

    /// Runs `action`, a connection on `device` the page starts, for the row with `key`. Nothing is
    /// said if it was canceled.
    pub(super) fn run_connection<F, Fut>(&self, key: &str, device: &str, action: F)
    where
        F: FnOnce(NetworkManager) -> Fut + 'static,
        Fut: Future<Output = Result<(), String>> + 'static,
    {
        let weak = self.downgrade();
        let id = key.to_owned();
        let device = device.to_owned();
        let mut connecting = self.imp().connecting.borrow_mut();
        connecting.insert(id.clone(), device.clone());
        drop(connecting);
        self.run(key, Work::Connect, move |nm| async move {
            let result = action(nm.clone()).await;
            let canceled = weak
                .upgrade()
                .is_some_and(|page| page.imp().running.is_canceled(&id));
            if !canceled {
                return result;
            }
            if result.is_ok() {
                // It was up before the cancel arrived.
                stop(&nm, &device).await;
            }
            Ok(())
        });
    }

    /// Says below the row with `key` what went wrong with it, or at the top without such a row.
    fn say_problem(&self, key: &str, text: String) {
        if key == HIDDEN {
            self.imp().hidden_problem.say(&text.into());
        } else if let Some(row) = self.imp().rows.borrow().get(key) {
            row.problem.say(&text.into());
        } else {
            self.show_error(&text);
        }
    }

    /// Folds away what went wrong with the row with `key`: another try begins.
    fn clear_problem(&self, key: &str) {
        self.show_error("");
        if key == HIDDEN {
            self.imp().hidden_problem.clear();
        } else if let Some(row) = self.imp().rows.borrow().get(key) {
            row.problem.clear();
        }
    }

    /// Turns networking back on, as `button` asks; `problem` says why it failed.
    pub(super) fn turn_on_networking(&self, button: &WaitButton, problem: &Problem) {
        let Some(nm) = self.imp().nm.borrow().clone() else {
            return;
        };
        if button.is_waiting() {
            return;
        }
        problem.clear();
        button.begin();
        let weak = self.downgrade();
        let (button, problem) = (button.clone(), problem.clone());
        glib::spawn_future_local(async move {
            let result = nm.set_networking_enabled(true).await;
            refresh(&weak, &nm).await;
            button.finish(tr(msg!("Turn On")));
            if let Err(error) = result {
                let text = trf(
                    msg!("Couldn't turn networking on: {error}"),
                    &[("error", &error.text().translated())],
                );
                problem.say(&text.into());
            }
        });
    }
}

/// Awaits `action`, during which `work` runs on the row with `key`, and reads the network again
/// before the row shows that it is over. Our agent stays registered while something connects, so
/// it can ask for a password again.
async fn follow_work(
    weak: &glib::WeakRef<NetworkPage>,
    nm: &NetworkManager,
    key: &str,
    work: Work,
    action: impl Future<Output = Result<(), String>>,
) -> Result<(), String> {
    let connects = work == Work::Connect;
    if let (true, Some(page)) = (connects, weak.upgrade()) {
        let pending = &page.imp().pending;
        pending.set(pending.get() + 1);
        page.update_agent();
    }
    set_running(weak, key, Some(work));
    let result = action.await;
    if let (true, Some(page)) = (connects, weak.upgrade()) {
        let pending = &page.imp().pending;
        pending.set(pending.get().saturating_sub(1));
        page.update_agent();
    }
    refresh(weak, nm).await;
    set_running(weak, key, None);
    result
}

/// Ends what runs on `device`: a connection, or the way there.
async fn stop(nm: &NetworkManager, device: &str) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "it may have ended meanwhile, and the connection reports what came of it"
    )]
    let _ = nm.disconnect_device(device).await;
}

/// Connects or disconnects the cable or the VPN of the row with `key`, for its switch.
pub(super) async fn switch_row(weak: glib::WeakRef<NetworkPage>, key: String, on: bool) -> Answer {
    let found = weak.upgrade().and_then(|page| {
        let nm = page.imp().nm.borrow().clone()?;
        Some((nm, page.target(&key)?))
    });
    let Some((nm, target)) = found else {
        return Err(tr(msg!("The connection is gone")).to_owned().into());
    };
    let work = if on { Work::Connect } else { Work::Disconnect };
    let result = match target {
        Target::Wired(device) => {
            follow_work(&weak, &nm, &key, work, switch_cable(&nm, &device, on)).await
        }
        Target::Vpn(vpn, active) => {
            let change = async {
                match active {
                    _ if on => nm.connect_vpn(&vpn.path).await.map_err(|error| {
                        failed(msg!("Couldn't connect “{vpn}”: {error}"), &vpn.name, &error)
                    }),
                    Some(active) => nm.deactivate(&active.path).await.map_err(|error| {
                        failed(
                            msg!("Couldn't disconnect “{vpn}”: {error}"),
                            &vpn.name,
                            &error,
                        )
                    }),
                    None => Ok(()),
                }
            };
            follow_work(&weak, &nm, &key, work, change).await
        }
        Target::Network(..) | Target::Away(_) => Ok(()),
    };
    result.map_err(Into::into)
}

/// Connects the cable in `device` and waits until it is up, or disconnects it.
async fn switch_cable(nm: &NetworkManager, device: &Device, on: bool) -> Result<(), String> {
    if on {
        let result = match nm.connect_device(&device.path).await {
            Ok(active) => nm.wait_connected(&active, Some(&device.path)).await,
            Err(error) => Err(error),
        };
        return result
            .map_err(|error| failed(msg!("Couldn't connect the cable: {error}"), "", &error));
    }
    if !matches!(
        device.state,
        DeviceState::Connected | DeviceState::Connecting | DeviceState::NeedAuth
    ) {
        return Ok(());
    }
    nm.disconnect_device(&device.path)
        .await
        .map_err(|error| failed(msg!("Couldn't disconnect the cable: {error}"), "", &error))
}

/// Turns Wi-Fi on or off, for its switch.
pub(super) async fn switch_wifi(weak: glib::WeakRef<NetworkPage>, on: bool) -> Answer {
    let Some(nm) = weak
        .upgrade()
        .and_then(|page| page.imp().nm.borrow().clone())
    else {
        return Err(tr(msg!("The connection is gone")).to_owned().into());
    };
    let result = nm.set_wifi_enabled(on).await;
    refresh(&weak, &nm).await;
    result.map_err(|error| {
        trf(
            if on {
                msg!("Couldn't turn Wi-Fi on: {error}")
            } else {
                msg!("Couldn't turn Wi-Fi off: {error}")
            },
            &[("error", &error.text().translated())],
        )
        .into()
    })
}

/// Imports the file `name` at `path` with the plugin `importer` through `nm`, if the plugin is
/// installed; why not, to show.
async fn import_with(
    nm: &NetworkManager,
    importer: new_vpn::Importer,
    name: &str,
    path: std::path::PathBuf,
) -> Result<(), String> {
    let checking = nm.clone();
    let installed = gio::spawn_blocking(move || checking.has_vpn_plugin(importer.service))
        .await
        .unwrap_or(false);
    if !installed {
        return Err(trf(
            msg!("Importing “{file}” needs NetworkManager's {plugin} plugin"),
            &[("file", &name), ("plugin", &importer.label)],
        ));
    }
    nm.import_vpn(importer, &path).await.map_err(|error| {
        trf(
            msg!("Couldn't import “{file}”: {error}"),
            &[("file", &name), ("error", &error.text().translated())],
        )
    })
}
