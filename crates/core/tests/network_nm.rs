// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The NetworkManager backend against python-dbusmock's `networkmanager` template on a private
//! bus.
//!
//! These tests need `dbus-daemon` and python-dbusmock, so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored` in the containers, which have both.

use std::collections::HashMap;
use std::error::Error;
use std::future::Future;
use std::time::{Duration, Instant};

use async_io::{Timer, block_on};
use futures_lite::{StreamExt, future};
use sway_things_core::network::enterprise::{Enterprise, ServerCheck};
use sway_things_core::network::new_vpn;
use sway_things_core::network::stand_in::{self, FakeDialog, FakeSignIn, StandIn};
use sway_things_core::network::wireguard::{Peer, WireGuard};
use sway_things_core::network::{
    ActiveState, AgentEvent, Connectivity, DeviceKind, DeviceState, Error as NetError,
    NetworkManager, Secret, SecretPrompt, Security, SignIn, SignInStep, Snapshot, VpnField,
    VpnPrompt,
};
use zbus::{ObjectPath, OwnedVariant, Variant};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

const MANAGER: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
/// `NM_SECRET_AGENT_GET_SECRETS_FLAG_ALLOW_INTERACTION`.
const ALLOW_INTERACTION: u32 = 0x1;
/// `NM_SECRET_AGENT_GET_SECRETS_FLAG_REQUEST_NEW`.
const REQUEST_NEW: u32 = 0x2;

/// Runs a test, which fails instead of hanging if the stand-in doesn't answer.
fn run(test: impl Future<Output = Result<()>>) -> Result<()> {
    block_on(future::or(test, async {
        Timer::after(Duration::from_secs(30)).await;
        Err("the stand-in for NetworkManager didn't answer within 30 seconds".into())
    }))
}

/// The stand-in with the Wi-Fi device `wlan0`, which sees "Home" (WPA2, two access points) and
/// "Cafe" (open); our connection to it, and the device's path.
async fn with_wifi() -> Result<(StandIn, NetworkManager, String)> {
    let stand_in = StandIn::start().await?;
    let wlan = stand_in.add_wifi_device("wlan0", "wlan0").await?;
    stand_in
        .add_access_point(
            &wlan,
            "home1",
            "Home",
            "00:11:22:33:44:01",
            40,
            stand_in::WPA2,
        )
        .await?;
    stand_in
        .add_access_point(
            &wlan,
            "home2",
            "Home",
            "00:11:22:33:44:02",
            90,
            stand_in::WPA2,
        )
        .await?;
    stand_in
        .add_access_point(
            &wlan,
            "cafe",
            "Cafe",
            "00:11:22:33:44:03",
            60,
            stand_in::OPEN,
        )
        .await?;
    let nm = stand_in.network_manager().await?;
    Ok((stand_in, nm, wlan))
}

/// Waits until the snapshot satisfies `done`.
async fn until(nm: &NetworkManager, done: impl Fn(&Snapshot) -> bool) -> Result<Snapshot> {
    for _ in 0..50 {
        let snapshot = nm.snapshot().await?;
        if done(&snapshot) {
            return Ok(snapshot);
        }
        Timer::after(Duration::from_millis(100)).await;
    }
    Err(format!("the snapshot didn't change: {:?}", nm.snapshot().await?).into())
}

/// The next prompt of the agent.
async fn next_prompt(nm: &NetworkManager) -> Result<SecretPrompt> {
    match nm.agent_events().recv().await? {
        AgentEvent::Prompt(prompt) => Ok(prompt),
        other => Err(format!("not a Wi-Fi prompt: {other:?}").into()),
    }
}

/// The next VPN prompt of the agent.
async fn next_vpn_prompt(nm: &NetworkManager) -> Result<VpnPrompt> {
    match nm.agent_events().recv().await? {
        AgentEvent::Vpn(prompt) => Ok(prompt),
        other => Err(format!("not a VPN prompt: {other:?}").into()),
    }
}

/// A stand-in with the VPN "Office" and an agent that finds the fake plugin with `dialog` in the
/// returned directory: the stand-in, our connection, the VPN's path, the agent's name.
async fn with_vpn(
    dialog: FakeDialog,
) -> Result<(StandIn, NetworkManager, String, String, tempfile::TempDir)> {
    let (stand_in, nm, _) = with_wifi().await?;
    let vpn = stand_in.add_connection(&vpn_settings("Office")).await?;
    let plugins = tempfile::tempdir()?;
    stand_in::fake_vpn_plugin(plugins.path(), dialog)?;
    nm.use_vpn_plugin_dirs(vec![plugins.path().to_owned()]);
    let agent = nm.unique_name().ok_or("no unique name")?;
    Ok((stand_in, nm, vpn, agent, plugins))
}

/// Waits until the fake dialog wrote down the `QUIT` it got to `file`. The agent sends it before
/// it answers with the secrets, but the dialog, a process of its own, writes it down when it gets
/// to run, which on a busy machine can take seconds.
async fn quit_written(file: &std::path::Path) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let quit = std::fs::read_to_string(file);
        if quit.as_ref().is_ok_and(|quit| quit == "QUIT\n") {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(
                format!("the dialog got no QUIT within 20 seconds (quit.txt: {quit:?})").into(),
            );
        }
        Timer::after(Duration::from_millis(100)).await;
    }
}

/// The next sign-in of the agent.
async fn next_sign_in(nm: &NetworkManager) -> Result<SignIn> {
    match nm.agent_events().recv().await? {
        AgentEvent::SignIn(sign_in) => Ok(sign_in),
        other => Err(format!("not a sign-in: {other:?}").into()),
    }
}

/// The message and field of the next step of `sign_in`, which must ask.
async fn next_ask(sign_in: &SignIn) -> Result<(String, VpnField)> {
    match sign_in.next().await {
        Some(SignInStep::Ask { message, field, .. }) => Ok((message, field)),
        other => Err(format!("not a question: {other:?}").into()),
    }
}

/// The field of the next step of `sign_in`, which must ask, whether its answer is remembered
/// and whether it may be.
async fn next_field(sign_in: &SignIn) -> Result<(VpnField, bool, bool)> {
    match sign_in.next().await {
        Some(SignInStep::Ask {
            field,
            remembered,
            may_keep,
            ..
        }) => Ok((field, remembered, may_keep)),
        other => Err(format!("not a question: {other:?}").into()),
    }
}

/// Makes `GetSecrets` of the connection at `vpn` say no agent had them while it keeps none, as
/// NetworkManager does: it asks the agents of the caller's session too.
async fn no_secrets_when_none_kept(stand_in: &StandIn, vpn: &str) -> Result<()> {
    stand_in
        .add_method(
            vpn,
            "org.freedesktop.NetworkManager.Settings.Connection",
            "GetSecrets",
            "s",
            "a{sa{sv}}",
            "if not self.settings.get(args[0], {}).get('secrets'):\n    \
             raise dbus.exceptions.DBusException('No agents were available for this \
             request.', name='org.freedesktop.NetworkManager.AgentManager.NoSecrets')\n\
             ret = self.ConnectionGetSecrets(self, args[0])",
        )
        .await?;
    Ok(())
}

/// A stand-in with the OpenConnect VPN "Uni" and a fake openconnect that signs in as `kind`
/// says, in the returned directory: the stand-in, our connection, the VPN's path, the agent's
/// name.
async fn with_openconnect(
    kind: FakeSignIn,
) -> Result<(StandIn, NetworkManager, String, String, tempfile::TempDir)> {
    let (stand_in, nm, _) = with_wifi().await?;
    let vpn = stand_in
        .add_connection(&openconnect_settings("Uni"))
        .await?;
    let dir = tempfile::tempdir()?;
    nm.use_openconnect(stand_in::fake_openconnect(dir.path(), kind)?);
    let agent = nm.unique_name().ok_or("no unique name")?;
    Ok((stand_in, nm, vpn, agent, dir))
}

/// The data of the `vpn` setting of the saved connection at `path`.
async fn connection_data(stand_in: &StandIn, path: &str) -> Result<HashMap<String, String>> {
    let settings: HashMap<String, HashMap<String, OwnedVariant>> = stand_in
        .connection()
        .call_method(
            Some("org.freedesktop.NetworkManager"),
            path,
            Some("org.freedesktop.NetworkManager.Settings.Connection"),
            "GetSettings",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    let data = settings
        .get("vpn")
        .and_then(|vpn| vpn.get("data"))
        .ok_or("no vpn data")?
        .try_clone()?;
    Ok(data.try_into()?)
}

/// Makes the stand-in's `ActivateConnection` start the active connection that `FailVpn` (see
/// [`fail_vpn`]) ends for want of secrets; its path.
async fn failing_vpn(stand_in: &StandIn) -> Result<&'static str> {
    let active = "/org/freedesktop/NetworkManager/ActiveConnection/99";
    let interface = "org.freedesktop.NetworkManager.Connection.Active";
    stand_in
        .add_method(
            MANAGER,
            "org.freedesktop.NetworkManager",
            "ActivateConnection",
            "ooo",
            "o",
            &format!(
                "self.AddObject('{active}', '{interface}', \
                 {{'State': dbus.UInt32(1)}}, [])\n\
                 ret = dbus.ObjectPath('{active}')\n"
            ),
        )
        .await?;
    // NetworkManager gives up for want of secrets (reason 9) and the active connection goes.
    stand_in
        .add_method(
            MANAGER,
            "org.freedesktop.NetworkManager.Test",
            "FailVpn",
            "",
            "",
            &format!(
                "objects['{active}'].EmitSignal('{interface}', 'StateChanged', 'uu', \
                 [dbus.UInt32(4), dbus.UInt32(9)])\n\
                 self.RemoveObject('{active}')\n"
            ),
        )
        .await?;
    Ok(active)
}

/// Ends the VPN of [`failing_vpn`] for want of secrets.
async fn fail_vpn(stand_in: &StandIn) -> Result<()> {
    stand_in
        .connection()
        .call_method(
            Some("org.freedesktop.NetworkManager"),
            MANAGER,
            Some("org.freedesktop.NetworkManager.Test"),
            "FailVpn",
            &(),
        )
        .await?;
    Ok(())
}

/// Waits until `ActivateConnection` was called: NetworkManager asks the agent for a VPN's
/// secrets only once the connection is activating, so a test asks then too, not before.
async fn activating(stand_in: &StandIn) -> Result<()> {
    for _ in 0..200 {
        if !stand_in
            .calls(MANAGER, "ActivateConnection")
            .await?
            .is_empty()
        {
            return Ok(());
        }
        Timer::after(Duration::from_millis(50)).await;
    }
    Err("the connection wasn't activated".into())
}

/// Makes the stand-in's `ActivateConnection` start an active connection that ends for want of
/// secrets (reason 9) at once, before the method returns.
async fn vpn_failing_at_once(stand_in: &StandIn) -> Result<()> {
    let active = "/org/freedesktop/NetworkManager/ActiveConnection/98";
    let interface = "org.freedesktop.NetworkManager.Connection.Active";
    stand_in
        .add_method(
            MANAGER,
            "org.freedesktop.NetworkManager",
            "ActivateConnection",
            "ooo",
            "o",
            &format!(
                "self.AddObject('{active}', '{interface}', \
                 {{'State': dbus.UInt32(1)}}, [])\n\
                 objects['{active}'].EmitSignal('{interface}', 'StateChanged', 'uu', \
                 [dbus.UInt32(4), dbus.UInt32(9)])\n\
                 self.RemoveObject('{active}')\n\
                 ret = dbus.ObjectPath('{active}')\n"
            ),
        )
        .await?;
    Ok(())
}

/// The settings of the call `index` of `method` on the manager.
async fn sent_settings(
    stand_in: &StandIn,
    method: &str,
    index: usize,
) -> Result<HashMap<String, HashMap<String, OwnedVariant>>> {
    let calls = stand_in.calls(MANAGER, method).await?;
    let call = calls.get(index).ok_or("no such call")?;
    let settings = call.first().ok_or("no settings")?.try_clone()?;
    Ok(settings.try_into()?)
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_snapshot_has_devices_networks_and_connections() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let eth = stand_in
            .add_ethernet_device("eth0", "eth0", stand_in::UNAVAILABLE)
            .await?;
        let saved = stand_in.add_wifi_connection(&wlan, "home", "Home").await?;
        let vpn = stand_in.add_connection(&vpn_settings("Office")).await?;
        let snapshot = nm.snapshot().await?;

        assert!(snapshot.wifi_enabled && snapshot.wifi_hardware_enabled);
        assert_eq!(snapshot.connectivity, Connectivity::Full);
        let wifi: Vec<&str> = snapshot
            .wifi_devices()
            .map(|d| d.interface.as_str())
            .collect();
        assert_eq!(wifi, ["wlan0"]);
        let wired = snapshot
            .ethernet_devices()
            .next()
            .ok_or("no wired device")?;
        assert_eq!(
            (wired.path.as_str(), wired.kind, wired.state),
            (eth.as_str(), DeviceKind::Ethernet, DeviceState::Unavailable)
        );

        let networks = snapshot.networks(&wlan);
        let names: Vec<(&str, u8, Security)> = networks
            .iter()
            .map(|n| (n.name.as_str(), n.strength, n.security))
            .collect();
        assert_eq!(
            names,
            [
                ("Home", 90, Security::Personal),
                ("Cafe", 60, Security::Open)
            ]
        );
        assert_eq!(networks[0].saved, std::slice::from_ref(&saved));
        assert!(networks[0].access_point.ends_with("/home2"));

        let vpns: Vec<&str> = snapshot.vpns().map(|c| c.name.as_str()).collect();
        assert_eq!(vpns, ["Office"]);
        assert!(snapshot.connection(&vpn).is_some());
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn network_manager_going_away_and_coming_back_is_reported() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        let nm = stand_in.network_manager().await?;
        let first = nm.owner().await.ok_or("no owner")?;
        let version = nm.version().await.ok_or("no version")?;
        assert!(version.contains('.'), "{version}");
        let mut changes = nm.changes().await?;
        stand_in.stop_nm();
        changes.next().await.ok_or("the stream ended")?;
        assert!(matches!(nm.snapshot().await, Err(NetError::Unavailable(_))));
        assert_eq!(nm.owner().await, None);
        assert_eq!(nm.version().await, None);
        stand_in.start_nm().await?;
        changes.next().await.ok_or("the stream ended")?;
        // Another program now: our agent would have to register again.
        assert!(nm.owner().await.is_some_and(|owner| owner != first));
        let snapshot = nm.snapshot().await?;
        assert_eq!(snapshot.devices.len(), 0);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn wifi_is_switched_and_scans_are_requested() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        nm.set_wifi_enabled(false).await?;
        until(&nm, |s| !s.wifi_enabled).await?;
        nm.set_wifi_enabled(true).await?;
        until(&nm, |s| s.wifi_enabled).await?;
        let before = nm.last_scan(&wlan).await?;
        assert_eq!(before, -1);
        nm.request_scan(&wlan).await?;
        assert_eq!(stand_in.calls(&wlan, "RequestScan").await?.len(), 1);
        assert!(nm.last_scan(&wlan).await? > before);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_new_network_is_saved_with_its_password_for_everyone() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let snapshot = nm.snapshot().await?;
        let device = snapshot.device(&wlan).ok_or("no device")?.clone();
        let home = snapshot.networks(&wlan).remove(0);

        assert!(matches!(
            nm.connect_network(&device, &home, Some("short")).await,
            Err(NetError::Invalid(_))
        ));
        let active = nm
            .connect_network(&device, &home, Some("password1"))
            .await?;
        nm.wait_connected(&active, Some(&wlan)).await?;

        let settings = sent_settings(&stand_in, "AddAndActivateConnection", 0).await?;
        let security = &settings["802-11-wireless-security"];
        assert_eq!(security["key-mgmt"], Variant::from("wpa-psk").try_into()?);
        assert_eq!(security["psk"], Variant::from("password1").try_into()?);
        assert_eq!(security["psk-flags"], Variant::from(0u32).try_into()?);
        assert!(!settings["connection"].contains_key("permissions"));
        let calls = stand_in.calls(MANAGER, "AddAndActivateConnection").await?;
        assert_eq!(
            calls[0][2],
            Variant::from(ObjectPath::try_from(home.access_point.as_str())?).try_into()?
        );

        let snapshot = until(&nm, |s| {
            s.networks(&wlan)
                .first()
                .is_some_and(|n| n.active.is_some())
        })
        .await?;
        let home = &snapshot.networks(&wlan)[0];
        assert_eq!(home.name, "Home");
        assert_eq!(home.saved.len(), 1);
        assert_eq!(
            home.active.as_ref().map(|a| a.state),
            Some(ActiveState::Activated)
        );
        assert_eq!(
            snapshot.device(&wlan).map(|d| d.state),
            Some(DeviceState::Connected)
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn an_enterprise_network_is_saved_for_the_user_and_asks_again() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        stand_in
            .add_access_point(
                &wlan,
                "uni",
                "eduroam",
                "00:11:22:33:44:04",
                70,
                stand_in::WPA2_ENTERPRISE,
            )
            .await?;
        let named = |s: &Snapshot| s.networks(&wlan).into_iter().find(|n| n.name == "eduroam");
        let snapshot = until(&nm, |s| named(s).is_some()).await?;
        let device = snapshot.device(&wlan).ok_or("no device")?.clone();
        let eduroam = named(&snapshot).ok_or("no eduroam")?;
        assert_eq!(eduroam.security, Security::Enterprise);
        let mut enterprise = Enterprise {
            identity: "jane@uni.example".to_owned(),
            password: "secret".to_owned().into(),
            ..Enterprise::default()
        };
        // No domain: refused before NetworkManager hears of it.
        assert!(matches!(
            nm.connect_enterprise(&device, &eduroam, &enterprise).await,
            Err(NetError::Failed(_))
        ));
        enterprise.server = ServerCheck::System {
            domain: "uni.example".to_owned(),
        };
        let active = nm
            .connect_enterprise(&device, &eduroam, &enterprise)
            .await?;
        nm.wait_connected(&active, Some(&wlan)).await?;

        let settings = sent_settings(&stand_in, "AddAndActivateConnection", 0).await?;
        let user = gio::glib::user_name().to_string_lossy().into_owned();
        assert_eq!(
            settings["connection"]["permissions"],
            Variant::from(vec![format!("user:{user}:")]).try_into()?
        );
        assert_eq!(
            settings["802-11-wireless-security"]["key-mgmt"],
            Variant::from("wpa-eap").try_into()?
        );
        let eap = &settings["802-1x"];
        assert_eq!(eap["eap"], Variant::from(vec!["peap"]).try_into()?);
        assert_eq!(eap["password-flags"], Variant::from(0u32).try_into()?);
        assert_eq!(
            eap["domain-suffix-match"],
            Variant::from("uni.example").try_into()?
        );

        // A wrong or changed password: the agent asks for the account's.
        let snapshot = until(&nm, |s| named(s).is_some_and(|n| !n.saved.is_empty())).await?;
        let saved = named(&snapshot)
            .and_then(|n| n.saved.first().cloned())
            .ok_or("not saved")?;
        nm.register_agent().await?;
        let agent = nm.unique_name().ok_or("no unique name")?;
        stand_in
            .ask_secrets_of(&agent, &saved, "802-1x", ALLOW_INTERACTION | REQUEST_NEW)
            .await?;
        let prompt = next_prompt(&nm).await?;
        assert_eq!(prompt.network, "eduroam");
        assert!(prompt.retry && prompt.secret == Secret::Account);
        prompt.answer("new secret".to_owned());
        assert_eq!(
            stand_in.secrets_reply().await?,
            Ok("password=new secret".to_owned())
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_saved_network_is_activated_disconnected_and_forgotten() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let saved = stand_in.add_wifi_connection(&wlan, "home", "Home").await?;
        let snapshot = nm.snapshot().await?;
        let device = snapshot.device(&wlan).ok_or("no device")?.clone();
        let home = snapshot.networks(&wlan).remove(0);
        let active = nm.connect_network(&device, &home, None).await?;
        nm.wait_connected(&active, Some(&wlan)).await?;
        let calls = stand_in.calls(MANAGER, "ActivateConnection").await?;
        assert_eq!(
            calls[0][0],
            Variant::from(ObjectPath::try_from(saved.as_str())?).try_into()?
        );
        assert_eq!(
            stand_in
                .calls(MANAGER, "AddAndActivateConnection")
                .await?
                .len(),
            0
        );

        nm.disconnect_device(&wlan).await?;
        until(&nm, |s| {
            s.active.is_empty()
                && s.device(&wlan)
                    .is_some_and(|d| d.state == DeviceState::Disconnected)
        })
        .await?;

        nm.forget(&home.saved).await?;
        let snapshot = until(&nm, |s| s.connections.is_empty()).await?;
        assert_eq!(snapshot.networks(&wlan)[0].saved.len(), 0);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_hidden_network_is_added_by_its_name() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        assert!(matches!(
            nm.connect_hidden(&wlan, "", Security::Personal, Some("password1"))
                .await,
            Err(NetError::Invalid(_))
        ));
        let active = nm
            .connect_hidden(&wlan, "Lab", Security::Wpa3Personal, Some("secret"))
            .await?;
        nm.wait_connected(&active, Some(&wlan)).await?;
        let settings = sent_settings(&stand_in, "AddAndActivateConnection", 0).await?;
        assert_eq!(
            settings["802-11-wireless"]["hidden"],
            Variant::from(true).try_into()?
        );
        assert_eq!(
            settings["802-11-wireless"]["ssid"],
            Variant::from(b"Lab".to_vec()).try_into()?
        );
        assert_eq!(
            settings["802-11-wireless-security"]["key-mgmt"],
            Variant::from("sae").try_into()?
        );
        let calls = stand_in.calls(MANAGER, "AddAndActivateConnection").await?;
        assert_eq!(
            calls[0][2],
            Variant::from(ObjectPath::try_from("/")?).try_into()?
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_failed_connection_says_why() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        // NetworkManager gives up for want of a password: the device fails with reason 7 and
        // the active connection goes.
        stand_in
            .add_method(
                MANAGER,
                "org.freedesktop.NetworkManager",
                "AddAndActivateConnection",
                "a{sa{sv}}oo",
                "oo",
                &format!(
                    "objects['{wlan}'].Set('{DEVICE}', 'StateReason', \
                     dbus.Struct((dbus.UInt32(120), dbus.UInt32(7)), signature='uu'))\n\
                     ret = (dbus.ObjectPath('/org/freedesktop/NetworkManager/Settings/9'), \
                     dbus.ObjectPath('/org/freedesktop/NetworkManager/ActiveConnection/9'))\n"
                ),
            )
            .await?;
        let snapshot = nm.snapshot().await?;
        let device = snapshot.device(&wlan).ok_or("no device")?.clone();
        let home = snapshot.networks(&wlan).remove(0);
        let active = nm
            .connect_network(&device, &home, Some("password1"))
            .await?;
        assert_eq!(
            nm.wait_connected(&active, Some(&wlan)).await,
            Err(NetError::Connect(7))
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn wired_and_vpn_connections_are_switched() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let eth = stand_in
            .add_ethernet_device("eth0", "eth0", stand_in::DISCONNECTED)
            .await?;
        let wired = stand_in.add_connection(&ethernet_settings("Wired")).await?;
        stand_in.make_available(&eth, &wired).await?;
        let vpn = stand_in.add_connection(&vpn_settings("Office")).await?;

        let active = nm.connect_device(&eth).await?;
        nm.wait_connected(&active, Some(&eth)).await?;
        let snapshot = nm.snapshot().await?;
        assert_eq!(
            snapshot
                .active_connection(&active)
                .map(|a| a.connection.as_str()),
            Some(wired.as_str())
        );

        let tunnel = nm.activate(&vpn, None).await?;
        nm.wait_connected(&tunnel, None).await?;
        let snapshot = until(&nm, |s| s.active_of(&vpn).is_some()).await?;
        assert!(
            snapshot
                .active_of(&vpn)
                .is_some_and(|a| a.devices.is_empty())
        );

        nm.deactivate(&tunnel).await?;
        let snapshot = until(&nm, |s| s.active_of(&vpn).is_none()).await?;
        // Only the VPN went.
        assert_eq!(
            snapshot.device(&eth).map(|d| d.state),
            Some(DeviceState::Connected)
        );
        assert_eq!(
            snapshot.device(&wlan).map(|d| d.state),
            Some(DeviceState::Disconnected)
        );

        nm.disconnect_device(&eth).await?;
        until(&nm, |s| s.active_of(&wired).is_none()).await?;
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn openconnect_and_openvpn_connections_are_added_and_files_imported() -> Result<()> {
    use sway_things_core::network::new_vpn::{
        Authentication, IMPORTERS, NewVpn, OpenConnect, OpenVpn, Protocol,
    };
    run(async {
        let (stand_in, nm, _) = with_wifi().await?;
        let uni = NewVpn::OpenConnect(OpenConnect {
            name: "Uni".to_owned(),
            server: "vpn.example.org".to_owned(),
            protocol: Protocol::Pulse,
        });
        let path = nm.add_vpn(&uni).await?;
        let data = connection_data(&stand_in, &path).await?;
        assert_eq!(
            (
                data["gateway"].as_str(),
                data["protocol"].as_str(),
                data["cookie-flags"].as_str()
            ),
            ("vpn.example.org", "pulse", "2")
        );
        let office = NewVpn::OpenVpn(OpenVpn {
            name: "Office".to_owned(),
            server: "vpn.example.org:1194".to_owned(),
            ca: "/etc/office/ca.crt".to_owned(),
            authentication: Authentication::Password,
            username: "ada".to_owned(),
            ..OpenVpn::default()
        });
        let path = nm.add_vpn(&office).await?;
        let data = connection_data(&stand_in, &path).await?;
        assert_eq!(
            (data["username"].as_str(), data["password-flags"].as_str()),
            ("ada", "2")
        );
        until(&nm, |snapshot| {
            snapshot
                .connections
                .iter()
                .any(|connection| connection.path == path && connection.name == "Office")
        })
        .await?;
        // A VPN with a wrong field isn't sent.
        let unnamed = NewVpn::OpenVpn(OpenVpn::default());
        assert!(matches!(
            nm.add_vpn(&unnamed).await,
            Err(NetError::Failed(_))
        ));

        // The plugins: the fake one for OpenVPN is there, OpenConnect's isn't.
        let dir = tempfile::tempdir()?;
        stand_in::fake_vpn_plugin(dir.path(), FakeDialog::Missing)?;
        nm.use_vpn_plugin_dirs(vec![dir.path().to_owned()]);
        assert!(nm.has_vpn_plugin(new_vpn::OPENVPN));
        assert!(!nm.has_vpn_plugin(new_vpn::OPENCONNECT));

        // Importing runs nmcli with the type and the file, and shows its error.
        let file = dir.path().join("office.ovpn");
        nm.use_nmcli(stand_in::fake_nmcli(dir.path(), false)?);
        nm.import_vpn(IMPORTERS[0], &file).await?;
        assert_eq!(
            std::fs::read_to_string(dir.path().join("nmcli-args.txt"))?,
            format!(
                "connection\nimport\ntype\nopenvpn\nfile\n{}\n",
                file.display()
            )
        );
        nm.use_nmcli(stand_in::fake_nmcli(dir.path(), true)?);
        match nm.import_vpn(IMPORTERS[0], &file).await {
            Err(NetError::Failed(text)) => {
                assert_eq!(text.english(), "failed to import the file.");
            }
            other => return Err(format!("not a failure: {other:?}").into()),
        }
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_wireguard_connection_is_added_switched_off_with_a_free_interface() -> Result<()> {
    run(async {
        let (stand_in, nm, _) = with_wifi().await?;
        let mut taken = wireguard_settings("Old office");
        if let Some(connection) = taken.get_mut("connection") {
            connection.insert("interface-name", Variant::from("wg-office"));
        }
        stand_in.add_connection(&taken).await?;
        let mut wireguard = WireGuard {
            name: "Office".to_owned(),
            private_key: "yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk="
                .to_owned()
                .into(),
            addresses: vec!["10.44.0.2/24".to_owned()],
            peers: vec![Peer {
                public_key: "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=".to_owned(),
                endpoint: Some("vpn.example.org:51820".to_owned()),
                allowed_ips: vec!["10.44.0.0/24".to_owned()],
                ..Peer::default()
            }],
            ..WireGuard::default()
        };
        wireguard.private_key.push('x');
        assert!(matches!(
            nm.add_wireguard(&wireguard).await,
            Err(NetError::Failed(_))
        ));
        wireguard.private_key.pop();
        let path = nm.add_wireguard(&wireguard).await?;

        let calls = stand_in
            .calls("/org/freedesktop/NetworkManager/Settings", "AddConnection")
            .await?;
        let sent: HashMap<String, HashMap<String, OwnedVariant>> = calls
            .last()
            .and_then(|c| c.first())
            .ok_or("no call")?
            .try_clone()?
            .try_into()?;
        assert_eq!(
            sent["connection"]["interface-name"],
            Variant::from("wg-office-2").try_into()?
        );
        assert_eq!(
            sent["connection"]["type"],
            Variant::from("wireguard").try_into()?
        );
        assert_eq!(
            sent["connection"]["autoconnect"],
            Variant::from(false).try_into()?
        );
        assert_eq!(
            sent["ipv6"]["method"],
            Variant::from("disabled").try_into()?
        );
        let snapshot = until(&nm, |s| s.connection(&path).is_some()).await?;
        assert!(
            snapshot
                .connection(&path)
                .is_some_and(sway_things_core::network::Connection::is_vpn)
        );
        assert!(snapshot.active_of(&path).is_none(), "added switched off");
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn networking_is_turned_back_on() -> Result<()> {
    run(async {
        let (_stand_in, nm, _) = with_wifi().await?;
        nm.set_networking_enabled(false).await?;
        until(&nm, |s| !s.networking_enabled).await?;
        nm.set_networking_enabled(true).await?;
        until(&nm, |s| s.networking_enabled).await?;
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_vpn_without_its_password_says_so() -> Result<()> {
    run(async {
        let (stand_in, nm, _) = with_wifi().await?;
        let vpn = stand_in.add_connection(&vpn_settings("Office")).await?;
        let active = failing_vpn(&stand_in).await?;
        let path = nm.activate(&vpn, None).await?;
        assert_eq!(path, active);
        let (result, failed) = future::zip(nm.wait_connected(&path, None), async {
            Timer::after(Duration::from_millis(300)).await;
            fail_vpn(&stand_in).await
        })
        .await;
        failed?;
        assert_eq!(result, Err(NetError::Vpn(9)));

        // A VPN that ends before its activation returns still says why.
        vpn_failing_at_once(&stand_in).await?;
        assert_eq!(nm.connect_vpn(&vpn).await, Err(NetError::Vpn(9)));
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_vpn_whose_plugin_has_no_dialog_says_what_is_missing() -> Result<()> {
    run(async {
        let (stand_in, nm, vpn, agent, _plugins) = with_vpn(FakeDialog::Missing).await?;
        failing_vpn(&stand_in).await?;
        let (result, asked) = future::zip(nm.connect_vpn(&vpn), async {
            activating(&stand_in).await?;
            stand_in
                .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
                .await?;
            let reply = stand_in.secrets_reply().await?;
            fail_vpn(&stand_in).await?;
            Ok::<_, Box<dyn Error + Send + Sync>>(reply)
        })
        .await;
        assert_eq!(
            asked?,
            Err("org.freedesktop.NetworkManager.SecretAgent.NoSecrets".to_owned())
        );
        assert_eq!(result, Err(NetError::NoAuthDialog("openvpn".to_owned())));
        assert!(nm.agent_events().is_empty());
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn openconnect_remembers_the_chosen_answers() -> Result<()> {
    run(async {
        let (stand_in, nm, vpn, agent, dir) = with_openconnect(FakeSignIn::Totp).await?;
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name));
        no_secrets_when_none_kept(&stand_in, &vpn).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        for answer in ["alice", "secret", "123456"] {
            next_ask(&sign_in).await?;
            sign_in.answer(answer.to_owned());
        }
        assert_eq!(sign_in.next().await, None);
        assert!(stand_in.secrets_reply().await?.is_ok());
        // The name and the password chosen, the code not: the name and the password are kept.
        let chosen = std::collections::HashMap::from([
            ("Username".to_owned(), true),
            ("Password".to_owned(), true),
            ("Response".to_owned(), false),
        ]);
        let keep = sign_in.keep(&chosen);
        assert_eq!(
            keep.remember,
            [
                ("form:sway-things:Username".to_owned(), "alice".to_owned()),
                ("form:sway-things:Password".to_owned(), "secret".to_owned()),
            ]
        );
        assert_eq!(keep.forget, Vec::<String>::new());
        nm.remember_sign_in(&vpn, &keep).await?;
        // The next sign-in shows them filled in, and offers no choice for the code; the password
        // unchosen is forgotten.
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        let (field, remembered, may_keep) = next_field(&sign_in).await?;
        assert_eq!(
            (
                field.label.as_str(),
                field.value.as_str(),
                remembered,
                may_keep
            ),
            ("Username", "alice", true, true)
        );
        sign_in.answer(field.value);
        let (field, remembered, may_keep) = next_field(&sign_in).await?;
        assert_eq!(
            (
                field.label.as_str(),
                field.value.as_str(),
                remembered,
                may_keep
            ),
            ("Password", "secret", true, true)
        );
        sign_in.answer(field.value);
        let (field, remembered, may_keep) = next_field(&sign_in).await?;
        assert_eq!(
            (
                field.label.as_str(),
                field.value.as_str(),
                remembered,
                may_keep
            ),
            ("Response", "", false, false)
        );
        sign_in.answer("654321".to_owned());
        assert_eq!(sign_in.next().await, None);
        assert!(stand_in.secrets_reply().await?.is_ok());
        assert_eq!(read("answers.txt")?, "alice\nsecret\n654321\n");
        let chosen = std::collections::HashMap::from([("Username".to_owned(), true)]);
        let keep = sign_in.keep(&chosen);
        assert_eq!(keep.forget, ["form:sway-things:Password"]);
        nm.remember_sign_in(&vpn, &keep).await?;
        let data = connection_data(&stand_in, &vpn).await?;
        assert!(data.contains_key("form:sway-things:Username-flags"));
        assert!(!data.contains_key("form:sway-things:Password-flags"));
        // Forgotten, everything is asked again, empty.
        nm.forget_sign_in(&vpn).await?;
        let data = connection_data(&stand_in, &vpn).await?;
        assert!(!data.keys().any(|key| key.starts_with("form:")));
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        let (field, remembered, may_keep) = next_field(&sign_in).await?;
        assert_eq!(
            (
                field.label.as_str(),
                field.value.as_str(),
                remembered,
                may_keep
            ),
            ("Username", "", false, true)
        );
        drop(sign_in);
        assert!(stand_in.secrets_reply().await?.is_err());

        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn openconnect_signs_in_through_our_steps() -> Result<()> {
    run(async {
        let (stand_in, nm, vpn, agent, dir) = with_openconnect(FakeSignIn::Totp).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        assert_eq!(
            (sign_in.connection.as_str(), sign_in.name.as_str()),
            (vpn.as_str(), "Uni")
        );
        let (message, field) = next_ask(&sign_in).await?;
        assert_eq!(
            (message.as_str(), field.label.as_str(), field.secret),
            ("", "Username", false)
        );
        sign_in.answer("alice".to_owned());
        let (_, field) = next_ask(&sign_in).await?;
        assert_eq!((field.label.as_str(), field.secret), ("Password", true));
        sign_in.answer("secret".to_owned());
        let (message, field) = next_ask(&sign_in).await?;
        assert_eq!(message, "MFA: Enter your TOTP as the second factor");
        assert_eq!((field.label.as_str(), field.secret), ("Response", true));
        // A line break would answer a next question too: it is taken out.
        sign_in.answer("123\n456".to_owned());
        assert_eq!(sign_in.next().await, None);
        assert_eq!(
            stand_in.secrets_reply().await?,
            Ok(
                "cookie=webvpn=fake;gateway=https://vpn.example.org/;gwcert=pin-sha256:fake="
                    .to_owned()
            )
        );
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name));
        assert_eq!(read("answers.txt")?, "alice\nsecret\n123456\n");
        assert_eq!(
            read("openconnect-args.txt")?,
            "--authenticate\n--external-browser=xdg-open\n--protocol=anyconnect\n--\n\
             vpn.example.org\n"
        );

        // A choice.
        let (stand_in, nm, vpn, agent, dir) = with_openconnect(FakeSignIn::Group).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        let (_, field) = next_ask(&sign_in).await?;
        assert_eq!(field.choices, ["Students", "Staff"]);
        sign_in.answer("Staff".to_owned());
        assert_eq!(sign_in.next().await, None);
        assert!(stand_in.secrets_reply().await?.is_ok());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("answers.txt"))?,
            "Staff\n"
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_failed_or_canceled_openconnect_sign_in_says_why() -> Result<()> {
    run(async {
        let canceled = Err("org.freedesktop.NetworkManager.SecretAgent.UserCanceled".to_owned());
        let no_secrets = Err("org.freedesktop.NetworkManager.SecretAgent.NoSecrets".to_owned());

        // The server refuses: the switch says what it said.
        let (stand_in, nm, vpn, agent, _dir) = with_openconnect(FakeSignIn::Fails).await?;
        failing_vpn(&stand_in).await?;
        let (result, signed) = future::zip(nm.connect_vpn(&vpn), async {
            activating(&stand_in).await?;
            stand_in
                .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
                .await?;
            let sign_in = next_sign_in(&nm).await?;
            next_ask(&sign_in).await?;
            sign_in.answer("alice".to_owned());
            next_ask(&sign_in).await?;
            sign_in.answer("wrong".to_owned());
            assert_eq!(sign_in.next().await, None);
            let reply = stand_in.secrets_reply().await?;
            fail_vpn(&stand_in).await?;
            Ok::<_, Box<dyn Error + Send + Sync>>(reply)
        })
        .await;
        assert_eq!(signed?, no_secrets);
        assert_eq!(
            result.map_err(|error| error.text().english()),
            Err("The sign-in to the VPN failed: Login failed.".to_owned())
        );

        // The profile, made without the flags of the sign-in's secrets, got them first, so
        // NetworkManager keeps what the agent gives.
        let data = connection_data(&stand_in, &vpn).await?;
        for key in ["cookie", "gateway", "gwcert", "resolve"] {
            assert_eq!(
                data.get(&format!("{key}-flags")).map(String::as_str),
                Some("2"),
                "{key}"
            );
        }
        assert_eq!(
            data.get("gateway").map(String::as_str),
            Some("vpn.example.org")
        );

        // A certificate that failed verification is refused, never accepted.
        let (stand_in, nm, vpn, agent, dir) = with_openconnect(FakeSignIn::Certificate).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        assert_eq!(sign_in.next().await, None);
        assert_eq!(stand_in.secrets_reply().await?, no_secrets);
        assert!(!dir.path().join("answers.txt").exists());

        // The user cancels.
        let (stand_in, nm, vpn, agent, _dir) = with_openconnect(FakeSignIn::Totp).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let sign_in = next_sign_in(&nm).await?;
        next_ask(&sign_in).await?;
        drop(sign_in);
        assert_eq!(stand_in.secrets_reply().await?, canceled);

        // Without openconnect, no sign-in starts.
        let (stand_in, nm, vpn, agent, _dir) = with_openconnect(FakeSignIn::Totp).await?;
        nm.use_openconnect("/nonexistent/openconnect".into());
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        assert_eq!(stand_in.secrets_reply().await?, no_secrets);
        assert!(nm.agent_events().is_empty());
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_agent_runs_the_vpn_plugins_own_dialog() -> Result<()> {
    run(async {
        let (stand_in, nm, vpn, agent, plugins) = with_vpn(FakeDialog::Window).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION | REQUEST_NEW)
            .await?;
        assert_eq!(
            stand_in.secrets_reply().await?,
            Ok("password=hunter2".to_owned())
        );
        let read = |name: &str| std::fs::read_to_string(plugins.path().join(name));
        assert_eq!(
            read("args.txt")?,
            "-u\n2f6a1d8e-5c3b-4f0a-9e7d-1b2c3d4e5f60\n-n\nOffice\n-s\n\
             org.freedesktop.NetworkManager.openvpn\n-i\n-r\n"
        );
        assert_eq!(
            read("input.txt")?,
            "DATA_KEY=remote\nDATA_VAL=vpn.example.org\n\nDONE\n"
        );
        // The agent sent the dialog its QUIT before it answered; it may still be writing it down.
        quit_written(&plugins.path().join("quit.txt")).await?;
        // Nothing for the page to show.
        assert!(nm.agent_events().is_empty());
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_agent_asks_for_the_fields_of_an_external_ui_dialog() -> Result<()> {
    run(async {
        let (stand_in, nm, vpn, agent, plugins) = with_vpn(FakeDialog::ExternalUi).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let prompt = next_vpn_prompt(&nm).await?;
        assert_eq!(
            std::fs::read_to_string(plugins.path().join("args.txt"))?
                .lines()
                .nth(6),
            Some("--external-ui-mode")
        );
        assert_eq!(
            (prompt.connection.as_str(), prompt.name.as_str()),
            (vpn.as_str(), "Office")
        );
        assert_eq!(prompt.description, "Sign in to Office");
        assert!(!prompt.retry);
        assert_eq!(
            prompt.fields,
            [
                VpnField {
                    key: "username".to_owned(),
                    label: "Username".to_owned(),
                    value: "alice".to_owned(),
                    secret: false,
                    choices: Vec::new(),
                },
                VpnField {
                    key: "password".to_owned(),
                    label: "Password".to_owned(),
                    value: String::new(),
                    secret: true,
                    choices: Vec::new(),
                },
            ]
        );
        assert!(
            !prompt
                .fields
                .iter()
                .any(|field| prompt.is_remembered(field))
        );
        let answers = vec!["bob".to_owned(), "123456".to_owned()];
        let kept = prompt.keep(&answers, &[true, true]);
        assert_eq!(
            kept.remember,
            [
                ("username".to_owned(), "bob".to_owned()),
                ("password".to_owned(), "123456".to_owned()),
            ]
        );
        prompt.answer(answers);
        assert_eq!(
            stand_in.secrets_reply().await?,
            Ok("cert-pass=known;password=123456;username=bob".to_owned())
        );
        // Remembered, NetworkManager keeps them; forgotten, they are asked every time.
        nm.remember_sign_in(&vpn, &kept).await?;
        let data = connection_data(&stand_in, &vpn).await?;
        assert_eq!(
            (
                data["username-flags"].as_str(),
                data["password-flags"].as_str()
            ),
            ("0", "0")
        );
        until(&nm, |snapshot| {
            snapshot
                .connections
                .iter()
                .any(|connection| connection.path == vpn && connection.remembered)
        })
        .await?;
        nm.forget_sign_in(&vpn).await?;
        let data = connection_data(&stand_in, &vpn).await?;
        assert_eq!(data["password-flags"], "2");

        // Canceled by NetworkManager: the page hears of it; the dropped prompt says so.
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        let prompt = next_vpn_prompt(&nm).await?;
        stand_in.cancel_secrets(&agent, &vpn).await?;
        match nm.agent_events().recv().await? {
            AgentEvent::Cancel(connection) => assert_eq!(connection, vpn),
            other => return Err(format!("not a cancel: {other:?}").into()),
        }
        drop(prompt);
        assert_eq!(
            stand_in.secrets_reply().await?,
            Err("org.freedesktop.NetworkManager.SecretAgent.UserCanceled".to_owned())
        );

        // Without leave to ask, fields to fill in are no answer.
        stand_in.ask_secrets_of(&agent, &vpn, "vpn", 0).await?;
        assert_eq!(
            stand_in.secrets_reply().await?,
            Err("org.freedesktop.NetworkManager.SecretAgent.NoSecrets".to_owned())
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_canceled_or_stopped_vpn_dialog_cancels() -> Result<()> {
    run(async {
        let canceled = Err("org.freedesktop.NetworkManager.SecretAgent.UserCanceled".to_owned());
        let (stand_in, _nm, vpn, agent, _plugins) = with_vpn(FakeDialog::Canceled).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        assert_eq!(stand_in.secrets_reply().await?, canceled);

        // NetworkManager stops waiting while the dialog is open: it is ended.
        let (stand_in, _nm, vpn, agent, plugins) = with_vpn(FakeDialog::Hangs).await?;
        stand_in
            .ask_secrets_of(&agent, &vpn, "vpn", ALLOW_INTERACTION)
            .await?;
        while !plugins.path().join("args.txt").exists() {
            Timer::after(Duration::from_millis(50)).await;
        }
        stand_in.cancel_secrets(&agent, &vpn).await?;
        assert_eq!(stand_in.secrets_reply().await?, canceled);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn details_have_the_addresses() -> Result<()> {
    run(async {
        let (mut stand_in, nm, wlan) = with_wifi().await?;
        stand_in
            .set_ip4(&wlan, "192.168.1.20", 24, "192.168.1.1", "192.168.1.1")
            .await?;
        let snapshot = until(&nm, |s| s.device(&wlan).is_some_and(|d| d.ip4.is_some())).await?;
        let ip4 = snapshot
            .device(&wlan)
            .and_then(|d| d.ip4.clone())
            .ok_or("no IPv4")?;
        assert_eq!(ip4.addresses, ["192.168.1.20/24"]);
        assert_eq!(ip4.gateway.as_deref(), Some("192.168.1.1"));
        assert_eq!(ip4.dns, ["192.168.1.1"]);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_change_stream_skips_the_noise() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let ap = nm.snapshot().await?.access_points[0].path.clone();
        let mut changes = nm.changes().await?;
        let ap_interface = "org.freedesktop.NetworkManager.AccessPoint";
        stand_in
            .update(&ap, ap_interface, &[("LastSeen", Variant::from(42i32))])
            .await?;
        let quiet = future::or(async { changes.next().await.is_none() }, async {
            Timer::after(Duration::from_millis(500)).await;
            true
        })
        .await;
        assert!(quiet, "a change of LastSeen was reported");
        stand_in
            .update(&ap, ap_interface, &[("Strength", Variant::from(12u8))])
            .await?;
        changes.next().await.ok_or("the stream ended")?;
        let snapshot = nm.snapshot().await?;
        assert!(snapshot.access_points.iter().any(|a| a.strength == 12));
        drop(wlan);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_agent_asks_for_a_new_password() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let saved = stand_in.add_wifi_connection(&wlan, "home", "Home").await?;
        nm.register_agent().await?;
        let registered = stand_in
            .calls(stand_in.agent_manager(), "RegisterWithCapabilities")
            .await?;
        assert_eq!(
            registered[0],
            [
                Variant::from("io.github.mowi12.SwayThings").try_into()?,
                // NM_SECRET_AGENT_CAPABILITY_VPN_HINTS
                Variant::from(1_u32).try_into()?,
            ]
        );
        let agent = nm.unique_name().ok_or("no unique name")?;

        stand_in
            .ask_secrets(&agent, &saved, ALLOW_INTERACTION | REQUEST_NEW)
            .await?;
        let prompt = next_prompt(&nm).await?;
        assert_eq!(prompt.network, "Home");
        assert_eq!(prompt.connection, saved);
        assert!(prompt.retry && prompt.secret == Secret::Personal);
        prompt.answer("new password".to_owned());
        assert_eq!(
            stand_in.secrets_reply().await?,
            Ok("new password".to_owned())
        );

        // Canceled by NetworkManager: the page hears of it; the dropped prompt says so.
        stand_in
            .ask_secrets(&agent, &saved, ALLOW_INTERACTION)
            .await?;
        let prompt = next_prompt(&nm).await?;
        assert!(!prompt.retry);
        stand_in.cancel_secrets(&agent, &saved).await?;
        match nm.agent_events().recv().await? {
            AgentEvent::Cancel(connection) => assert_eq!(connection, saved),
            other => return Err(format!("not a cancel: {other:?}").into()),
        }
        drop(prompt);
        assert_eq!(
            stand_in.secrets_reply().await?,
            Err("org.freedesktop.NetworkManager.SecretAgent.UserCanceled".to_owned())
        );

        nm.unregister_agent().await?;
        assert_eq!(
            stand_in
                .calls(stand_in.agent_manager(), "Unregister")
                .await?
                .len(),
            1
        );
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_agent_leaves_other_questions_to_others() -> Result<()> {
    run(async {
        let (stand_in, nm, wlan) = with_wifi().await?;
        let saved = stand_in.add_wifi_connection(&wlan, "home", "Home").await?;
        let agent = nm.unique_name().ok_or("no unique name")?;
        let no_secrets = Err("org.freedesktop.NetworkManager.SecretAgent.NoSecrets".to_owned());

        // Without leave to ask the user.
        stand_in.ask_secrets(&agent, &saved, 0).await?;
        assert_eq!(stand_in.secrets_reply().await?, no_secrets);
        // An 802.1X password, a VPN's secrets of a Wi-Fi network, WireGuard keys.
        let wireguard = stand_in
            .add_connection(&wireguard_settings("Tunnel"))
            .await?;
        for (connection, setting) in [
            (&saved, "802-1x"),
            (&saved, "vpn"),
            (&wireguard, "vpn"),
            (&wireguard, "wireguard"),
        ] {
            stand_in
                .ask_secrets_of(&agent, connection, setting, ALLOW_INTERACTION)
                .await?;
            assert_eq!(stand_in.secrets_reply().await?, no_secrets, "{setting}");
        }
        assert!(nm.agent_events().is_empty());

        // Someone else than NetworkManager.
        let settings: HashMap<&str, HashMap<&str, Variant<'_>>> = HashMap::new();
        let hints: Vec<&str> = Vec::new();
        let result = stand_in
            .connection()
            .call_method(
                nm.unique_name().as_deref(),
                stand_in.agent_path(),
                Some("org.freedesktop.NetworkManager.SecretAgent"),
                "GetSecrets",
                &(
                    settings,
                    ObjectPath::try_from(saved.as_str())?,
                    "802-11-wireless-security",
                    hints,
                    ALLOW_INTERACTION,
                ),
            )
            .await;
        match result {
            Err(zbus::Error::MethodError(name, _, _)) => assert_eq!(
                name.as_str(),
                "org.freedesktop.NetworkManager.SecretAgent.PermissionDenied"
            ),
            other => return Err(format!("a stranger got an answer: {other:?}").into()),
        }
        assert!(nm.agent_events().is_empty());
        Ok(())
    })
}

/// The settings of a saved Ethernet connection called `name`.
fn ethernet_settings(name: &str) -> HashMap<&'static str, HashMap<&'static str, Variant<'static>>> {
    HashMap::from([(
        "connection",
        HashMap::from([
            ("id", Variant::from(name.to_owned())),
            ("type", Variant::from("802-3-ethernet")),
        ]),
    )])
}

/// The settings of a saved OpenConnect connection called `name` with Cisco's protocol.
fn openconnect_settings(
    name: &str,
) -> HashMap<&'static str, HashMap<&'static str, Variant<'static>>> {
    HashMap::from([
        (
            "connection",
            HashMap::from([
                ("id", Variant::from(name.to_owned())),
                ("type", Variant::from("vpn")),
            ]),
        ),
        (
            "vpn",
            HashMap::from([
                (
                    "service-type",
                    Variant::from("org.freedesktop.NetworkManager.openconnect"),
                ),
                (
                    "data",
                    Variant::from(HashMap::from([
                        ("gateway", "vpn.example.org"),
                        ("protocol", "anyconnect"),
                    ])),
                ),
            ]),
        ),
    ])
}

/// The settings of a saved WireGuard connection called `name`.
fn wireguard_settings(
    name: &str,
) -> HashMap<&'static str, HashMap<&'static str, Variant<'static>>> {
    HashMap::from([(
        "connection",
        HashMap::from([
            ("id", Variant::from(name.to_owned())),
            ("type", Variant::from("wireguard")),
        ]),
    )])
}

/// The settings of a saved OpenVPN connection called `name`.
fn vpn_settings(name: &str) -> HashMap<&'static str, HashMap<&'static str, Variant<'static>>> {
    HashMap::from([
        (
            "connection",
            HashMap::from([
                ("id", Variant::from(name.to_owned())),
                (
                    "uuid",
                    Variant::from("2f6a1d8e-5c3b-4f0a-9e7d-1b2c3d4e5f60"),
                ),
                ("type", Variant::from("vpn")),
            ]),
        ),
        (
            "vpn",
            HashMap::from([
                ("service-type", Variant::from(stand_in::OPENVPN)),
                (
                    "data",
                    Variant::from(HashMap::from([("remote", "vpn.example.org")])),
                ),
            ]),
        ),
    ])
}
