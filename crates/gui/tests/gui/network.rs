// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Network page against NetworkManager's stand-in.

use super::*;
/// The NetworkManager manager object.
pub(crate) const NM_MANAGER: &str = "/org/freedesktop/NetworkManager";

/// A stand-in for NetworkManager with a Wi-Fi adapter that sees a saved network ("Home", WPA2),
/// a new one ("Office", WPA2), an open one ("Cafe") and an 802.1X one ("eduroam"), a saved
/// network that isn't around ("Attic"), a wired device with a saved connection and a VPN; the
/// path of the Wi-Fi device too.
pub(crate) fn network_stand_in() -> Result<(NmStandIn, String), String> {
    async_io::block_on(async {
        let stand_in = NmStandIn::start().await?;
        let wlan = stand_in.add_wifi_device("wlan0", "wlan0").await?;
        for (name, ssid, strength, security) in [
            ("home", "Home", 90, nm_stand_in::WPA2),
            ("office", "Office", 70, nm_stand_in::WPA2),
            ("cafe", "Cafe", 40, nm_stand_in::OPEN),
            ("eduroam", "eduroam", 60, 0x200),
        ] {
            stand_in
                .add_access_point(&wlan, name, ssid, "00:11:22:33:44:55", strength, security)
                .await?;
        }
        stand_in.add_wifi_connection(&wlan, "home", "Home").await?;
        let value = |text: &str| zbus::Variant::from(text.to_owned());
        let settings = |id: &str, kind: &str| {
            std::collections::HashMap::from([(
                "connection",
                std::collections::HashMap::from([("id", value(id)), ("type", value(kind))]),
            )])
        };
        let mut attic = settings("Attic", "802-11-wireless");
        attic.insert(
            "802-11-wireless",
            std::collections::HashMap::from([("ssid", zbus::Variant::from(b"Attic".to_vec()))]),
        );
        stand_in.add_connection(&attic).await?;
        let eth = stand_in
            .add_ethernet_device("eth0", "eth0", nm_stand_in::DISCONNECTED)
            .await?;
        let wired = stand_in
            .add_connection(&settings("Wired", "802-3-ethernet"))
            .await?;
        stand_in.make_available(&eth, &wired).await?;
        let mut vpn = settings("Office VPN", "vpn");
        vpn.insert(
            "vpn",
            std::collections::HashMap::from([(
                "service-type",
                value("org.freedesktop.NetworkManager.openvpn"),
            )]),
        );
        stand_in.add_connection(&vpn).await?;
        Ok::<_, nm_stand_in::Error>((stand_in, wlan))
    })
    .map_err(|error| format!("  NetworkManager's stand-in: {error}"))
}

/// The Network page against the stand-in: the networks in their lists, scans and the agent while
/// it is shown, connecting to a saved network and to a new one with its password, the agent's
/// dialog for a wrong password, the dialog with a VPN plugin's fields, the wired device and the
/// VPN, the captive portal note, and switching Wi-Fi off.
pub(crate) fn check_network() -> Outcome {
    let (stand_in, wlan) = network_stand_in()?;
    let page = NetworkPage::new(&NetworkBus::Address(stand_in.address().to_owned()));
    let window = gtk::Window::new();
    window.set_default_size(720, 900);
    window.set_child(Some(&page));
    window.present();
    settle(&window)?;
    let rows = |list: &str| page.rows(list);
    let row = |name: &str, status: &str, control: &str| {
        (name.to_owned(), status.to_owned(), control.to_owned())
    };
    ensure(
        run_until(Duration::from_secs(10), || {
            rows("known").len() == 2 && rows("others").len() == 3
        }),
        &format!(
            "  the networks didn't show: {:?} / {:?}",
            rows("known"),
            rows("others")
        ),
    )?;
    ensure(
        rows("known")
            == [
                row("Home", "Saved \u{b7} WPA2", "Connect"),
                row("Attic", "Not in range", ""),
            ],
        &format!("  known networks: {:?}", rows("known")),
    )?;
    ensure(
        rows("others")
            == [
                row("eduroam", "Enterprise (802.1X)", "Connect"),
                row("Office", "WPA2", "Connect"),
                row("Cafe", "Open, not encrypted", "Connect"),
            ],
        &format!("  other networks: {:?}", rows("others")),
    )?;
    ensure(
        rows("wired") == [row("Wired", "Off", "off")],
        &format!("  wired: {:?}", rows("wired")),
    )?;
    ensure(
        rows("vpns") == [row("Office VPN", "OpenVPN \u{b7} Off", "off")],
        &format!("  VPN: {:?}", rows("vpns")),
    )?;
    check_network_while_shown(&page, &stand_in, &wlan)?;

    page.row_button("Home")
        .ok_or("  no button for Home")?
        .emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            rows("known").first().is_some_and(|(_, status, button)| {
                status.starts_with("Connected") && button == "Disconnect"
            })
        }),
        &format!(
            "  Home didn't connect: {:?}; error: {}",
            rows("known"),
            page.error_text()
        ),
    )?;

    check_network_password(&page, &stand_in)?;
    check_network_agent(&page, &stand_in)?;
    check_network_vpn_agent(&page, &stand_in)?;

    check_network_wired_vpn(&page, &stand_in)?;
    check_network_wireguard(&page, &stand_in)?;
    check_network_enterprise(&page, &stand_in)?;

    page.wifi_switch().set_active(false);
    ensure(
        run_until(Duration::from_secs(5), || !page.wifi_switch().state()),
        "  Wi-Fi didn't turn off",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || !page.is_searching()),
        "  the page kept scanning with Wi-Fi off",
    )?;
    check_network_wifi_off(&page, &stand_in)?;
    window.destroy();
    Ok(())
}

/// The placeholder of `page` while Wi-Fi is off: it replaces the known and other networks, the
/// wired and VPN sections stay, a hardware block says so, and turning Wi-Fi back on with the
/// switch brings the networks back.
pub(crate) fn check_network_wifi_off(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    let texts = page
        .off_placeholder()
        .ok_or("  no placeholder while Wi-Fi is off")?;
    ensure(
        texts.first().map(String::as_str) == Some("Wi-Fi is off"),
        &format!("  placeholder: {texts:?}"),
    )?;
    ensure(
        !page
            .row_button("Home")
            .is_some_and(|button| button.is_drawable()),
        "  the known networks still show while Wi-Fi is off",
    )?;
    ensure(
        page.rows("wired").len() == 1 && !page.rows("vpns").is_empty(),
        "  the wired and VPN sections went with Wi-Fi",
    )?;

    let hardware = |enabled: bool| {
        async_io::block_on(stand_in.update(
            NM_MANAGER,
            "org.freedesktop.NetworkManager",
            &[("WirelessHardwareEnabled", zbus::Variant::from(enabled))],
        ))
        .map_err(|error| format!("  {error}"))
    };
    hardware(false)?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.off_placeholder()
                .is_some_and(|texts| texts.iter().any(|text| text.contains("hardware switch")))
        }),
        &format!("  hardware block: {:?}", page.off_placeholder()),
    )?;
    hardware(true)?;
    ensure(
        run_until(Duration::from_secs(5), || page.wifi_switch().is_sensitive()),
        "  the switch stayed locked once the hardware block went",
    )?;
    page.wifi_switch().set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.wifi_switch().state() && page.off_placeholder().is_none()
        }),
        "  turning Wi-Fi on didn't remove the placeholder",
    )?;
    Ok(())
}

/// The Network page as it scans by itself and as it scans only on request.
pub(crate) fn check_network_pages() -> Vec<(String, Outcome)> {
    vec![
        (
            "network: without its service, the command that starts it".to_owned(),
            offers_command(
                &NetworkPage::new(&NetworkBus::Off),
                "sudo systemctl enable --now NetworkManager",
            ),
        ),
        (
            "network: networks, passwords, wired, VPN and Wi-Fi".to_owned(),
            check_network(),
        ),
        (
            "network: a slow connection waits, and a second click takes it back".to_owned(),
            check_network_waits(),
        ),
        (
            "network: a hidden network waits, is canceled and says why it was refused".to_owned(),
            check_network_hidden(),
        ),
        (
            "network: a refusal shows at its row, and a service that stops ends the wait"
                .to_owned(),
            check_network_fails(),
        ),
        (
            "network: an OpenConnect sign-in walks through its steps".to_owned(),
            check_network_openconnect(),
        ),
        (
            "network: adding and importing the VPNs of plugins".to_owned(),
            check_network_plugin_vpns(),
        ),
        (
            "network: scanning only with the Search button".to_owned(),
            check_network_manual(false),
        ),
        (
            "network: scanning only with the Search button (dark)".to_owned(),
            check_network_manual(true),
        ),
    ]
}

/// A window with the Network page against [`network_stand_in`], once it shows the saved networks.
fn network_window() -> Result<(NmStandIn, NetworkPage, gtk::Window), String> {
    let (stand_in, _) = network_stand_in()?;
    let page = NetworkPage::new(&NetworkBus::Address(stand_in.address().to_owned()));
    let window = gtk::Window::new();
    window.set_default_size(720, 900);
    window.set_child(Some(&page));
    window.present();
    settle(&window)?;
    ensure(
        run_until(Duration::from_secs(10), || {
            page.rows("known").len() == 2 && page.row_switch("Office VPN").is_some()
        }),
        "  the networks didn't show",
    )?;
    Ok((stand_in, page, window))
}

/// Whether `switch` stands still, `on` or off.
fn rests(switch: &Switch, on: bool) -> bool {
    !switch.waiting() && switch.state() == on && switch.active() == on
}

/// What the row of `list` named `name` says and its button or switch reads.
fn row_of(page: &NetworkPage, list: &str, name: &str) -> Option<(String, String)> {
    page.rows(list)
        .into_iter()
        .find(|(row, _, _)| row == name)
        .map(|(_, status, control)| (status, control))
}

/// A VPN, a cable and a network that take long to connect: the switch is on only once they are up,
/// the button and the switch say they wait, and a second click takes the change back at once and
/// without an error.
pub(crate) fn check_network_waits() -> Outcome {
    let (stand_in, page, window) = network_window()?;
    let waits = |wait| {
        async_io::block_on(stand_in.connect_waits(wait)).map_err(|error| format!("  {error}"))
    };
    let vpn = page.row_switch("Office VPN").ok_or("  no VPN")?;
    waits(Duration::from_secs(1))?;
    vpn.set_active(true);
    ensure(
        run_until(Duration::from_secs(1), || {
            row_of(&page, "vpns", "Office VPN")
                .is_some_and(|(status, _)| status.ends_with("Connecting…"))
        }),
        "  the VPN's row doesn't say that it connects",
    )?;
    ensure(
        vpn.waiting() && vpn.active() && !vpn.state(),
        "  the VPN is on before it is up",
    )?;
    shoot(&window, "network-waits")?;
    ensure(
        run_until(Duration::from_secs(5), || rests(&vpn, true)),
        "  the VPN didn't turn on once it was up",
    )?;
    vpn.set_active(false);
    ensure(
        run_until(Duration::from_secs(5), || rests(&vpn, false)),
        "  the VPN didn't turn off",
    )?;

    // Longer than the test: only the second click can end it.
    waits(Duration::from_secs(600))?;
    for (list, name) in [("vpns", "Office VPN"), ("wired", "Wired")] {
        let switch = page.row_switch(name).ok_or("  no switch")?;
        switch.set_active(true);
        ensure(
            run_until(Duration::from_secs(5), || {
                row_of(&page, list, name).is_some_and(|(status, _)| status.ends_with("Connecting…"))
            }),
            &format!("  {name}: {:?}", row_of(&page, list, name)),
        )?;
        run_until(Duration::from_millis(300), || false);
        ensure(switch.waiting(), &format!("  {name} doesn't wait"))?;
        switch.set_active(false);
        ensure(
            run_until(Duration::from_secs(5), || rests(&switch, false)),
            &format!("  {name}: the second click didn't take it back"),
        )?;
        ensure(
            run_until(Duration::from_secs(5), || {
                row_of(&page, list, name).is_some_and(|(status, _)| status.ends_with("Off"))
            }),
            &format!("  {name}: {:?}", row_of(&page, list, name)),
        )?;
    }
    let home = page.row_button("Home").ok_or("  no button for Home")?;
    home.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            row_of(&page, "known", "Home")
                .is_some_and(|(status, does)| status.starts_with("Connecting…") && does == "Cancel")
        }),
        &format!("  Home: {:?}", row_of(&page, "known", "Home")),
    )?;
    run_until(Duration::from_millis(300), || false);
    home.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            row_of(&page, "known", "Home")
                .is_some_and(|(status, does)| status.starts_with("Saved") && does == "Connect")
        }),
        &format!("  Home after Cancel: {:?}", row_of(&page, "known", "Home")),
    )?;

    // Nothing can cancel turning Wi-Fi off, so it goes through and is turned on again.
    let wifi = page.wifi_switch();
    wifi.set_active(false);
    wifi.set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || rests(wifi, true)),
        "  Wi-Fi didn't come back",
    )?;
    let enabled = async_io::block_on(async {
        Ok::<_, nm_stand_in::Error>(
            stand_in
                .network_manager()
                .await?
                .snapshot()
                .await?
                .wifi_enabled,
        )
    })
    .map_err(|error| format!("  {error}"))?;
    ensure(enabled, "  the switch says Wi-Fi is on while it is off")?;
    ensure(page.error_text().is_empty(), &page.error_text())?;
    window.destroy();
    Ok(())
}

/// A hidden network that takes long to connect: its row says so, a second click cancels it, and
/// one that is refused says why below the row.
pub(crate) fn check_network_hidden() -> Outcome {
    let (stand_in, page, window) = network_window()?;
    let connect = || -> Outcome {
        page.hidden_row().emit_activate();
        let dialog = page.open_dialog().ok_or("  no dialog")?;
        let ssid = all::<gtk::Entry>(dialog.upcast_ref())
            .into_iter()
            .next()
            .ok_or("  no field for the name")?;
        ssid.set_text("Cellar");
        all::<gtk::DropDown>(dialog.upcast_ref())
            .first()
            .ok_or("  no choice of the security")?
            .set_selected(0);
        button_in(dialog.upcast_ref(), "Connect")
            .ok_or("  no Connect")?
            .emit_clicked();
        Ok(())
    };
    let offers = || page.hidden_says() == ("Connect to Hidden Network…".to_owned(), false);
    ensure(offers(), "  the row doesn't offer it")?;
    async_io::block_on(stand_in.connect_waits(Duration::from_secs(600)))
        .map_err(|error| format!("  {error}"))?;
    connect()?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.hidden_says() == ("Connecting to “Cellar”…".to_owned(), true)
        }),
        &format!("  while it connects the row says {:?}", page.hidden_says()),
    )?;
    run_until(Duration::from_millis(300), || false);
    page.hidden_row().emit_activate();
    ensure(
        run_until(Duration::from_secs(5), offers),
        "  the second click didn't cancel it",
    )?;
    ensure(page.error_text().is_empty(), &page.error_text())?;
    async_io::block_on(stand_in.connect_refuses()).map_err(|error| format!("  {error}"))?;
    connect()?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.error_text()
                .starts_with("Couldn't connect to “Cellar”")
        }),
        &format!("  a refusal says {:?}", page.error_text()),
    )?;
    ensure(offers(), "  the row still waits after the refusal")?;
    window.destroy();
    Ok(())
}

/// A VPN NetworkManager refuses: its row says why until the next try. NetworkManager stopping
/// while a VPN connects ends the wait.
pub(crate) fn check_network_fails() -> Outcome {
    let (mut stand_in, page, window) = network_window()?;
    async_io::block_on(stand_in.connect_refuses()).map_err(|error| format!("  {error}"))?;
    let vpn = page.row_switch("Office VPN").ok_or("  no VPN")?;
    vpn.set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.row_problem("Office VPN")
                .starts_with("Couldn't connect")
        }),
        &format!("  the row says {:?}", page.row_problem("Office VPN")),
    )?;
    ensure(rests(&vpn, false), "  the switch didn't go back")?;
    shoot(&window, "network-refused")?;
    async_io::block_on(stand_in.connect_waits(Duration::from_secs(600)))
        .map_err(|error| format!("  {error}"))?;
    vpn.set_active(true);
    ensure(
        page.row_problem("Office VPN").is_empty(),
        "  the old error stays while it tries again",
    )?;
    run_until(Duration::from_millis(500), || false);
    ensure(vpn.waiting(), "  the VPN doesn't wait")?;
    stand_in.stop_nm();
    ensure(
        run_until(Duration::from_secs(5), || rests(&vpn, false)),
        "  the switch still waits without NetworkManager",
    )?;
    window.destroy();
    Ok(())
}

/// The Network page with scans only on request: no scan until _Search_, one after it, and the
/// search ends once NetworkManager has the new list.
pub(crate) fn check_network_manual(dark: bool) -> Outcome {
    let style = if dark { "dark" } else { "light" };
    let settings = gtk::Settings::default().ok_or("  no GTK settings")?;
    set_dark(&settings, dark);
    let (stand_in, wlan) = network_stand_in()?;
    let page = NetworkPage::new(&NetworkBus::Address(stand_in.address().to_owned()));
    page.set_manual_search(true);
    let window = gtk::Window::new();
    window.set_default_size(720, 900);
    window.set_child(Some(&page));
    window.present();
    settle(&window)?;
    let scans =
        || async_io::block_on(stand_in.calls(&wlan, "RequestScan")).map_or(0, |calls| calls.len());
    ensure(
        run_until(Duration::from_secs(10), || page.rows("others").len() == 3),
        "  the networks didn't show",
    )?;
    ensure(
        !run_until(Duration::from_secs(2), || scans() > 0),
        "  the page asked for a scan without Search",
    )?;
    ensure(!page.is_searching(), "  a ring without a search")?;
    ensure(page.search_button().is_visible(), "  no Search button")?;
    shoot(&window, &format!("network-manual-idle-{style}"))?;
    page.search_button().emit_clicked();
    ensure(
        page.search_text() == "Stop" && page.is_searching(),
        "  no ring and Stop while searching",
    )?;
    shoot(&window, &format!("network-manual-running-{style}"))?;
    ensure(
        run_until(Duration::from_secs(5), || scans() == 1),
        "  Search didn't ask for a scan",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.search_text() == "Search" && !page.is_searching()
        }),
        "  the search didn't end with the new list",
    )?;
    ensure(scans() == 1, "  more than one scan for one Search")?;
    // Switched to automatic, the button goes and the page scans by itself.
    page.set_manual_search(false);
    ensure(
        !page.search_button().is_visible(),
        "  the Search button stayed in automatic mode",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || scans() > 1),
        "  automatic mode didn't scan",
    )?;
    window.destroy();
    set_dark(&settings, false);
    Ok(())
}

/// What `page` does while it is shown: it asks the Wi-Fi device `wlan` for scans, with the
/// ring, and registers the agent.
pub(crate) fn check_network_while_shown(
    page: &NetworkPage,
    stand_in: &NmStandIn,
    wlan: &str,
) -> Outcome {
    let calls = |path: &str, method: &str| {
        async_io::block_on(stand_in.calls(path, method)).map_or(0, |calls| calls.len())
    };
    ensure(
        run_until(Duration::from_secs(5), || calls(wlan, "RequestScan") > 0),
        "  the page didn't ask for a scan while shown",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || page.is_searching()),
        "  no turning ring while scanning",
    )?;
    ensure(
        !page.search_button().is_visible(),
        "  a Search button while the page scans by itself",
    )?;
    ensure(
        run_until(Duration::from_secs(5), || {
            calls(stand_in.agent_manager(), "RegisterWithCapabilities") > 0
        }),
        "  the agent wasn't registered while the page is shown",
    )?;
    Ok(())
}

/// The wired device and the VPN on `page`, switched on, and the captive portal note.
pub(crate) fn check_network_wired_vpn(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    page.row_switch("Wired")
        .ok_or("  no switch for the wired device")?
        .set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("wired")
                .first()
                .is_some_and(|(_, status, on)| status.starts_with("Connected") && on == "on")
        }),
        &format!("  the cable didn't connect: {:?}", page.rows("wired")),
    )?;
    page.row_switch("Office VPN")
        .ok_or("  no switch for the VPN")?
        .set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("vpns")
                .first()
                .is_some_and(|(_, status, on)| status == "OpenVPN \u{b7} Connected" && on == "on")
        }),
        &format!("  the VPN didn't connect: {:?}", page.rows("vpns")),
    )?;

    // Unplugged: nothing to switch, the row only says so.
    async_io::block_on(stand_in.update(
        "/org/freedesktop/NetworkManager/Devices/eth0",
        "org.freedesktop.NetworkManager.Device",
        &[("State", zbus::Variant::from(20u32))],
    ))
    .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("wired")
                == [(
                    "Wired".to_owned(),
                    "Cable unplugged".to_owned(),
                    String::new(),
                )]
        }),
        &format!("  the unplugged cable: {:?}", page.rows("wired")),
    )?;

    ensure(
        page.portal_note() == (false, false),
        "  a portal note without a portal",
    )?;
    async_io::block_on(async {
        stand_in
            .add_properties(
                NM_MANAGER,
                "org.freedesktop.NetworkManager",
                &[(
                    "ConnectivityCheckUri",
                    zbus::Variant::from("http://check.invalid/"),
                )],
            )
            .await?;
        stand_in
            .update(
                NM_MANAGER,
                "org.freedesktop.NetworkManager",
                &[("Connectivity", zbus::Variant::from(2u32))],
            )
            .await
    })
    .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.portal_note() == (true, true)
        }),
        "  no note and login button behind a captive portal",
    )?;
    Ok(())
}

/// Connecting to the new network "Office" on `page`: the password dialog takes no short
/// password, and the one given goes to NetworkManager.
pub(crate) fn check_network_password(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    page.row_button("Office")
        .ok_or("  no button for Office")?
        .emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  connecting to Office didn't ask for a password",
    )?;
    let dialog = page.open_dialog().ok_or("  no dialog")?;
    let entry = find::<gtk::PasswordEntry>(dialog.upcast_ref()).ok_or("  no password field")?;
    let gone = (dialog.downgrade(), entry.downgrade());
    let connect =
        button_labeled(dialog.upcast_ref(), "Connect").ok_or("  the dialog has no Connect")?;
    entry.set_text("short");
    ensure(!connect.is_sensitive(), "  a short password was taken")?;
    entry.set_text("password1");
    ensure(connect.is_sensitive(), "  a good password wasn't taken")?;
    connect.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("known")
                .iter()
                .any(|(name, status, _)| name == "Office" && status.starts_with("Connected"))
        }),
        &format!(
            "  Office didn't connect: {:?}; error: {}",
            page.rows("known"),
            page.error_text()
        ),
    )?;
    let calls = async_io::block_on(stand_in.calls(NM_MANAGER, "AddAndActivateConnection"))
        .map_err(|error| format!("  {error}"))?;
    let sent = format!("{calls:?}");
    ensure(
        sent.contains("password1"),
        &format!("  the password didn't reach NetworkManager: {sent}"),
    )?;
    ensure(page.open_dialog().is_none(), "  the dialog stayed open")?;
    // Nor does it stay in memory, with the password in it.
    drop((dialog, entry, connect));
    ensure(
        run_until(Duration::from_secs(5), || {
            gone.0.upgrade().is_none() && gone.1.upgrade().is_none()
        }),
        "  the closed dialog stays in memory",
    )?;
    Ok(())
}

/// The secret agent on `page`: NetworkManager asks again for the password of "Home", and the
/// dialog's answer goes back.
pub(crate) fn check_network_agent(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    let name = page.bus_name().ok_or("  the page has no bus name")?;
    let home = "/org/freedesktop/NetworkManager/Settings/home";
    // Allowed to ask, and the old password failed.
    async_io::block_on(stand_in.ask_secrets(&name, home, 0x1 | 0x2))
        .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  the agent didn't ask for the password again",
    )?;
    let dialog = page.open_dialog().ok_or("  no dialog")?;
    ensure(
        dialog.title().as_deref() == Some("Wrong password for “Home”"),
        &format!("  the dialog is titled {:?}", dialog.title()),
    )?;
    find::<gtk::PasswordEntry>(dialog.upcast_ref())
        .ok_or("  no password field")?
        .set_text("new password");
    button_labeled(dialog.upcast_ref(), "Connect")
        .ok_or("  the dialog has no Connect")?
        .emit_clicked();
    let reply =
        async_io::block_on(stand_in.secrets_reply()).map_err(|error| format!("  {error}"))?;
    ensure(
        reply == Ok("new password".to_owned()),
        &format!("  the agent answered {reply:?}"),
    )?;
    ensure(page.open_dialog().is_none(), "  the dialog stayed open")?;
    Ok(())
}

/// The secret agent on `page` for the VPN "Office VPN", whose plugin's auth dialog describes its
/// fields (external UI mode): the page asks for them, and the answers go back.
pub(crate) fn check_network_vpn_agent(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    let plugins = tempfile::tempdir().map_err(|error| format!("  {error}"))?;
    nm_stand_in::fake_vpn_plugin(plugins.path(), nm_stand_in::FakeDialog::ExternalUi)
        .map_err(|error| format!("  {error}"))?;
    page.use_vpn_plugin_dirs(vec![plugins.path().to_owned()]);
    let name = page.bus_name().ok_or("  the page has no bus name")?;
    let vpn = async_io::block_on(connection_named(stand_in, "Office VPN"))
        .map_err(|error| format!("  {error}"))?;
    async_io::block_on(stand_in.ask_secrets_of(&name, &vpn, "vpn", 0x1))
        .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  the agent didn't ask for the VPN's fields",
    )?;
    let dialog = page.open_dialog().ok_or("  no dialog")?;
    ensure(
        dialog.title().as_deref() == Some("Sign in to VPN “Office VPN”"),
        &format!("  the dialog is titled {:?}", dialog.title()),
    )?;
    ensure(
        all::<gtk::Label>(dialog.upcast_ref())
            .iter()
            .any(|label| label.text() == "Sign in to Office"),
        "  the plugin's description isn't shown",
    )?;
    let username = find::<gtk::Entry>(dialog.upcast_ref()).ok_or("  no username field")?;
    ensure(
        username.text() == "alice",
        &format!("  the username field holds {:?}", username.text()),
    )?;
    find::<gtk::PasswordEntry>(dialog.upcast_ref())
        .ok_or("  no password field")?
        .set_text("123456");
    button_labeled(dialog.upcast_ref(), "Connect")
        .ok_or("  the dialog has no Connect")?
        .emit_clicked();
    let reply =
        async_io::block_on(stand_in.secrets_reply()).map_err(|error| format!("  {error}"))?;
    ensure(
        reply == Ok("cert-pass=known;password=123456;username=alice".to_owned()),
        &format!("  the agent answered {reply:?}"),
    )?;
    ensure(page.open_dialog().is_none(), "  the dialog stayed open")?;
    Ok(())
}

/// The path of the saved connection called `id` in the stand-in.
async fn connection_named(stand_in: &NmStandIn, id: &str) -> Result<String, nm_stand_in::Error> {
    let bus = stand_in.connection();
    let service = Some("org.freedesktop.NetworkManager");
    let paths: Vec<zbus::OwnedObjectPath> = bus
        .call_method(
            service,
            "/org/freedesktop/NetworkManager/Settings",
            Some("org.freedesktop.NetworkManager.Settings"),
            "ListConnections",
            &(),
        )
        .await?
        .body()
        .deserialize()?;
    for path in paths {
        let settings: std::collections::HashMap<
            String,
            std::collections::HashMap<String, zbus::OwnedVariant>,
        > = bus
            .call_method(
                service,
                path.as_str(),
                Some("org.freedesktop.NetworkManager.Settings.Connection"),
                "GetSettings",
                &(),
            )
            .await?
            .body()
            .deserialize()?;
        let named = settings
            .get("connection")
            .and_then(|connection| connection.get("id"))
            .and_then(|value| <&str>::try_from(value).ok())
            == Some(id);
        if named {
            return Ok(path.to_string());
        }
    }
    Err(format!("no connection called {id}").into())
}

/// An OpenConnect sign-in on the page: NetworkManager asks for the VPN "Uni", and one dialog walks
/// through a fake openconnect's username, password and TOTP, whose answers go back.
pub(crate) fn check_network_openconnect() -> Outcome {
    let (stand_in, _) = network_stand_in()?;
    let settings = openconnect_vpn("Uni", &[("gateway", "vpn.example.org")]);
    let vpn = async_io::block_on(stand_in.add_connection(&settings))
        .map_err(|error| format!("  {error}"))?;
    let dir = tempfile::tempdir().map_err(|error| format!("  {error}"))?;
    let program = nm_stand_in::fake_openconnect(dir.path(), nm_stand_in::FakeSignIn::Totp)
        .map_err(|error| format!("  {error}"))?;
    let page = NetworkPage::new(&NetworkBus::Address(stand_in.address().to_owned()));
    page.use_openconnect(program);
    let window = gtk::Window::new();
    window.set_child(Some(&page));
    window.present();
    settle(&window)?;
    ensure(
        run_until(Duration::from_secs(10), || page.bus_name().is_some()),
        "  the page didn't reach NetworkManager",
    )?;
    let name = page.bus_name().ok_or("  the page has no bus name")?;
    async_io::block_on(stand_in.ask_secrets_of(&name, &vpn, "vpn", 0x1))
        .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.open_dialog()
                .is_some_and(|d| find::<gtk::Entry>(d.upcast_ref()).is_some_and(|e| e.is_mapped()))
        }),
        "  the sign-in didn't ask for the username",
    )?;
    let dialog = page.open_dialog().ok_or("  no dialog")?;
    ensure(
        dialog.title().as_deref() == Some("Sign in to VPN “Uni”"),
        &format!("  the dialog is titled {:?}", dialog.title()),
    )?;
    let continue_button =
        button_labeled(dialog.upcast_ref(), "Continue").ok_or("  the dialog has no Continue")?;
    // Remembering is a choice for each field, off until made.
    let remember = remember_choice(&dialog)?;
    ensure(!remember.is_active(), "  remembering starts on")?;
    remember.set_active(true);
    find::<gtk::Entry>(dialog.upcast_ref())
        .ok_or("  no username field")?
        .set_text("alice");
    continue_button.emit_clicked();
    let password = || find::<gtk::PasswordEntry>(dialog.upcast_ref()).filter(WidgetExt::is_mapped);
    ensure(
        run_until(Duration::from_secs(5), || password().is_some()),
        "  the sign-in didn't ask for the password",
    )?;
    password().ok_or("  no password field")?.set_text("secret");
    continue_button.emit_clicked();
    let message = || {
        all::<gtk::Label>(dialog.upcast_ref()).iter().any(|label| {
            label.is_mapped() && label.text() == "MFA: Enter your TOTP as the second factor"
        })
    };
    ensure(
        run_until(Duration::from_secs(5), || message() && password().is_some()),
        "  the sign-in didn't show the server's TOTP question",
    )?;
    ensure(remember_choice(&dialog).is_err(), "  a TOTP to remember")?;
    password().ok_or("  no TOTP field")?.set_text("123456");
    continue_button.emit_clicked();
    let reply =
        async_io::block_on(stand_in.secrets_reply()).map_err(|error| format!("  {error}"))?;
    ensure(
        reply
            == Ok(
                "cookie=webvpn=fake;gateway=https://vpn.example.org/;gwcert=pin-sha256:fake="
                    .to_owned(),
            ),
        &format!("  the agent answered {reply:?}"),
    )?;
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_none()),
        "  the dialog stayed open after signing in",
    )?;
    // Kept once the VPN is up, so a refused answer isn't.
    ensure(
        page.keeps_sign_in(&vpn),
        "  the sign-in isn't kept for when the VPN is up",
    )?;
    ensure(
        !page.row_menu("Uni").contains(&"Forget Sign-In".to_owned()),
        "  a VPN without a remembered sign-in offers to forget it",
    )?;
    // A VPN whose user name NetworkManager keeps offers to forget it.
    let lab = openconnect_vpn(
        "Lab",
        &[
            ("gateway", "lab.example.org"),
            ("form:sway-things:Username-flags", "0"),
        ],
    );
    async_io::block_on(stand_in.add_connection(&lab)).map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            page.row_menu("Lab").contains(&"Forget Sign-In".to_owned())
        }),
        &format!("  the remembered VPN's menu: {:?}", page.row_menu("Lab")),
    )?;
    window.destroy();
    Ok(())
}

/// The choice to remember the answer of the field the sign-in `dialog` shows.
fn remember_choice(dialog: &gtk::Window) -> Result<sway_things_ui::Check, String> {
    all::<sway_things_ui::Check>(dialog.upcast_ref())
        .into_iter()
        .find(|check| check.has_css_class("st-vpn-remember") && check.is_mapped())
        .ok_or_else(|| "  the sign-in doesn't offer to remember".to_owned())
}

/// The settings of the OpenConnect VPN `name` with the VPN `data`.
fn openconnect_vpn(
    name: &str,
    data: &[(&str, &str)],
) -> std::collections::HashMap<
    &'static str,
    std::collections::HashMap<&'static str, zbus::Variant<'static>>,
> {
    let value = |text: &str| zbus::Variant::from(text.to_owned());
    let data: std::collections::HashMap<String, String> = data
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    std::collections::HashMap::from([
        (
            "connection",
            std::collections::HashMap::from([("id", value(name)), ("type", value("vpn"))]),
        ),
        (
            "vpn",
            std::collections::HashMap::from([
                (
                    "service-type",
                    value("org.freedesktop.NetworkManager.openconnect"),
                ),
                ("data", zbus::Variant::from(data)),
            ]),
        ),
    ])
}

/// The widget named `name` in `window`.
fn named<T: IsA<gtk::Widget>>(window: &gtk::Window, name: &str) -> Result<T, String> {
    all::<gtk::Widget>(window.upcast_ref())
        .into_iter()
        .find(|widget| widget.widget_name() == name)
        .and_then(|widget| widget.downcast::<T>().ok())
        .ok_or_else(|| format!("  no {name} in the dialog"))
}

/// Adding a WireGuard VPN on `page`: "Add VPN…" offers the kinds, the form checks its fields,
/// says what is routed and makes a key pair, and the connection reaches NetworkManager. Then
/// [`check_network_wireguard_import`].
pub(crate) fn check_network_wireguard(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    ensure(page.add_vpn_row().is_visible(), "  no \"Add VPN…\" row")?;
    page.add_vpn_row().activate();
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  \"Add VPN…\" opened nothing",
    )?;
    let picker = page.open_dialog().ok_or("  no dialog")?;
    find::<gtk::ListBox>(picker.upcast_ref())
        .and_then(|list| list.row_at_index(0))
        .ok_or("  the dialog offers no kind")?
        .activate();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.open_dialog().is_some_and(|dialog| dialog != picker)
        }),
        "  choosing WireGuard opened no form",
    )?;
    let form = page.open_dialog().ok_or("  no form")?;
    let add = button_labeled(form.upcast_ref(), "Add").ok_or("  the form has no Add")?;
    ensure(!add.is_sensitive(), "  an empty form can be added")?;
    let text = |name: &str, value: &str| -> Outcome {
        named::<gtk::Editable>(&form, name)?.set_text(value);
        Ok(())
    };
    text("name", "Office WG")?;
    button_labeled(form.upcast_ref(), "Generate")
        .ok_or("  no Generate")?
        .emit_clicked();
    let public = named::<gtk::Label>(&form, "public-key")?;
    ensure(
        public.text().len() == 44 && public.is_visible(),
        &format!("  no public key after Generate: {:?}", public.text()),
    )?;
    text("addresses", "10.44.0.2/24")?;
    text("peer-key", "xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=")?;
    text("endpoint", "vpn.example.org")?;
    ensure(
        !add.is_sensitive(),
        "  an endpoint without a port was taken",
    )?;
    ensure(
        labels_in_window(&form)
            .iter()
            .any(|label| label.starts_with("The endpoint is a host and a port")),
        "  no error at the endpoint",
    )?;
    text("endpoint", "vpn.example.org:51820")?;
    let routing = named::<gtk::Label>(&form, "routing")?;
    ensure(
        routing.text() == "All traffic goes through this VPN",
        &format!("  routing for the default: {:?}", routing.text()),
    )?;
    text("allowed-ips", "10.44.0.0/24")?;
    ensure(
        routing.text() == "Only 10.44.0.0/24 goes through this VPN",
        &format!("  routing for one network: {:?}", routing.text()),
    )?;
    ensure(add.is_sensitive(), "  a complete form can't be added")?;
    add.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("vpns").iter().any(|(name, status, on)| {
                name == "Office WG" && status == "WireGuard \u{b7} Off" && on == "off"
            })
        }),
        &format!(
            "  the WireGuard VPN didn't show: {:?}; error: {}",
            page.rows("vpns"),
            page.error_text()
        ),
    )?;
    ensure(page.open_dialog().is_none(), "  the form stayed open")?;
    ensure(
        page.row_menu("Office WG")
            .last()
            .is_some_and(|item| item == "Remove…"),
        &format!("  the VPN's menu: {:?}", page.row_menu("Office WG")),
    )?;
    let calls = async_io::block_on(
        stand_in.calls("/org/freedesktop/NetworkManager/Settings", "AddConnection"),
    )
    .map_err(|error| format!("  {error}"))?;
    let sent = format!("{calls:?}");
    ensure(
        sent.contains("wg-office-wg") && sent.contains("vpn.example.org:51820"),
        &format!("  the connection didn't reach NetworkManager: {sent}"),
    )?;

    check_network_wireguard_import(page)
}

/// Connecting to the 802.1X network "eduroam" on `page`: its button opens the dialog, which
/// shows the fields of the method, needs a valid domain with the system's certificates, and
/// sends the connection to NetworkManager only for this user.
pub(crate) fn check_network_enterprise(page: &NetworkPage, stand_in: &NmStandIn) -> Outcome {
    page.row_button("eduroam")
        .ok_or("  no button for eduroam")?
        .emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  eduroam's button opened nothing",
    )?;
    let dialog = page.open_dialog().ok_or("  no dialog")?;
    let connect =
        button_labeled(dialog.upcast_ref(), "Connect").ok_or("  the dialog has no Connect")?;
    ensure(!connect.is_sensitive(), "  an empty form can connect")?;
    let text = |name: &str, value: &str| -> Outcome {
        named::<gtk::Editable>(&dialog, name)?.set_text(value);
        Ok(())
    };
    text("identity", "jane@uni.example")?;
    text("password", "secret")?;
    ensure(!connect.is_sensitive(), "  it connects without a domain")?;
    text("domain", "uni example")?;
    ensure(
        labels_in_window(&dialog)
            .iter()
            .any(|label| label.starts_with("“uni example” isn't a domain")),
        "  no error at the domain",
    )?;
    text("domain", "uni.example")?;
    ensure(connect.is_sensitive(), "  a complete form can't connect")?;
    let method = named::<gtk::DropDown>(&dialog, "method")?;
    method.set_selected(2);
    ensure(
        !named::<gtk::Widget>(&dialog, "password")?.is_visible() && !connect.is_sensitive(),
        "  TLS kept the password, or connects without its files",
    )?;
    method.set_selected(0);
    connect.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("known")
                .iter()
                .any(|(name, status, _)| name == "eduroam" && status.starts_with("Connected"))
        }),
        &format!(
            "  eduroam didn't connect: {:?}; error: {}",
            page.rows("known"),
            page.error_text()
        ),
    )?;
    ensure(page.open_dialog().is_none(), "  the dialog stayed open")?;
    let calls = async_io::block_on(stand_in.calls(NM_MANAGER, "AddAndActivateConnection"))
        .map_err(|error| format!("  {error}"))?;
    let sent = format!("{:?}", calls.last());
    ensure(
        sent.contains("uni.example") && sent.contains("wpa-eap") && sent.contains("user:"),
        &format!("  the connection didn't reach NetworkManager: {sent}"),
    )
}

/// Adding the VPNs of plugins: "Add VPN…" offers the installed plugin (a fake OpenVPN) and
/// not the missing one, the OpenVPN form asks for what its authentication needs and adds the
/// VPN, and importing runs nmcli for an OpenVPN file, names a missing plugin and refuses a file
/// it doesn't know.
pub(crate) fn check_network_plugin_vpns() -> Outcome {
    let (stand_in, _) = network_stand_in()?;
    let dir = tempfile::tempdir().map_err(|error| format!("  {error}"))?;
    nm_stand_in::fake_vpn_plugin(dir.path(), nm_stand_in::FakeDialog::Missing)
        .map_err(|error| format!("  {error}"))?;
    let page = NetworkPage::new(&NetworkBus::Address(stand_in.address().to_owned()));
    page.use_vpn_plugin_dirs(vec![dir.path().to_owned()]);
    page.use_nmcli(nm_stand_in::fake_nmcli(dir.path(), false).map_err(|e| format!("  {e}"))?);
    let window = gtk::Window::new();
    window.set_child(Some(&page));
    window.present();
    settle(&window)?;
    ensure(
        run_until(Duration::from_secs(10), || page.bus_name().is_some()),
        "  the page didn't reach NetworkManager",
    )?;
    page.add_vpn_row().activate();
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  \"Add VPN…\" opened nothing",
    )?;
    let picker = page.open_dialog().ok_or("  no dialog")?;
    let kinds = labels_in_window(&picker);
    ensure(
        kinds.contains(&"OpenVPN".to_owned()) && !kinds.contains(&"OpenConnect".to_owned()),
        &format!("  the kinds offered: {kinds:?}"),
    )?;
    find::<gtk::ListBox>(picker.upcast_ref())
        .and_then(|list| list.row_at_index(1))
        .ok_or("  the dialog offers no second kind")?
        .activate();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.open_dialog().is_some_and(|dialog| dialog != picker)
        }),
        "  choosing OpenVPN opened no form",
    )?;
    check_openvpn_form(&page)?;

    let ovpn = dir.path().join("office.ovpn");
    std::fs::write(&ovpn, "client\nremote vpn.example.org 1194\n")
        .map_err(|error| format!("  {error}"))?;
    page.import_file(ovpn.clone());
    let args = dir.path().join("nmcli-args.txt");
    ensure(
        run_until(Duration::from_secs(5), || {
            std::fs::read_to_string(&args).is_ok_and(|text| {
                text == format!(
                    "connection\nimport\ntype\nopenvpn\nfile\n{}\n",
                    ovpn.display()
                )
            })
        }),
        "  the OpenVPN file didn't go to nmcli",
    )?;
    let pcf = dir.path().join("cisco.pcf");
    std::fs::write(&pcf, "[main]\nHost=vpn.example.org\n").map_err(|e| format!("  {e}"))?;
    page.import_file(pcf);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.error_text()
                .contains("needs NetworkManager's Cisco VPN (vpnc) plugin")
        }),
        &format!("  a missing plugin gave {:?}", page.error_text()),
    )?;
    let notes = dir.path().join("notes.txt");
    std::fs::write(&notes, "hello\n").map_err(|error| format!("  {error}"))?;
    page.import_file(notes);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.error_text()
                .contains("isn't a WireGuard, OpenVPN, vpnc or Libreswan file")
        }),
        &format!("  an unknown file gave {:?}", page.error_text()),
    )?;
    window.destroy();
    Ok(())
}

/// The OpenVPN form open on `page`: Add waits for the fields its authentication needs, then
/// the VPN shows switched off.
fn check_openvpn_form(page: &NetworkPage) -> Outcome {
    let form = page.open_dialog().ok_or("  no form")?;
    let add = button_labeled(form.upcast_ref(), "Add").ok_or("  the form has no Add")?;
    ensure(!add.is_sensitive(), "  an empty form can be added")?;
    let text = |name: &str, value: &str| -> Outcome {
        named::<gtk::Editable>(&form, name)?.set_text(value);
        Ok(())
    };
    text("name", "Office VPN")?;
    text("server", "vpn.example.org:1194")?;
    text("ca", "/etc/office/ca.crt")?;
    ensure(
        !add.is_sensitive(),
        "  a password VPN without a user name can be added",
    )?;
    text("username", "ada")?;
    ensure(add.is_sensitive(), "  a complete form can't be added")?;
    let authentication = named::<gtk::DropDown>(&form, "authentication")?;
    authentication.set_selected(1);
    ensure(
        !add.is_sensitive() && !named::<gtk::Editable>(&form, "username")?.is_mapped(),
        "  certificates were taken without their files, or the user name stayed",
    )?;
    text("certificate", "/etc/office/ada.crt")?;
    text("key", "/etc/office/ada.key")?;
    ensure(add.is_sensitive(), "  the certificates can't be added")?;
    add.emit_clicked();
    ensure(
        run_until(Duration::from_secs(5), || {
            page.rows("vpns").iter().any(|(name, status, on)| {
                name == "Office VPN" && status == "OpenVPN \u{b7} Off" && on == "off"
            })
        }),
        &format!(
            "  the OpenVPN connection didn't show: {:?}; error: {}",
            page.rows("vpns"),
            page.error_text()
        ),
    )?;
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_none()),
        "  the form stayed open",
    )
}

/// Importing a WireGuard file on `page`: the form is filled and lists what is left out; a broken
/// file says which line.
pub(crate) fn check_network_wireguard_import(page: &NetworkPage) -> Outcome {
    let dir = tempfile::tempdir().map_err(|error| format!("  {error}"))?;
    let file = dir.path().join("lanparty (1).conf");
    std::fs::write(
        &file,
        "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n\
         Address = 10.0.0.2/24\nPostUp = rm -rf ~\n\
         [Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\n\
         AllowedIPs = 10.0.0.0/24\nEndpoint = 192.0.2.1:51820\n\
         [Peer]\nPublicKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n",
    )
    .map_err(|error| format!("  {error}"))?;
    page.import_file(file);
    ensure(
        run_until(Duration::from_secs(5), || page.open_dialog().is_some()),
        "  the import opened no form",
    )?;
    let form = page.open_dialog().ok_or("  no form")?;
    ensure(
        named::<gtk::Editable>(&form, "name")?.text() == "lanparty (1)",
        "  the file name didn't suggest the name",
    )?;
    let labels = labels_in_window(&form);
    for expected in [
        "These lines of the file are left out and never run: PostUp",
        "Other Peers (1)",
        "The file holds your private key. You can delete it once the VPN works.",
    ] {
        ensure(
            labels.iter().any(|label| label == expected),
            &format!("  the imported form lacks {expected:?}: {labels:?}"),
        )?;
    }
    ensure(
        button_labeled(form.upcast_ref(), "Import").is_some_and(|b| b.is_sensitive()),
        "  the imported file can't be imported",
    )?;
    button_labeled(form.upcast_ref(), "Cancel")
        .ok_or("  no Cancel")?
        .emit_clicked();
    ensure(page.open_dialog().is_none(), "  Cancel left the form open")?;

    let broken = dir.path().join("page.conf");
    std::fs::write(&broken, "[Interface]\nPrivateKey\n").map_err(|error| format!("  {error}"))?;
    page.import_file(broken);
    ensure(
        run_until(Duration::from_secs(5), || {
            page.error_text().contains("Line 2")
        }),
        &format!("  a broken file gave {:?}", page.error_text()),
    )?;
    Ok(())
}
