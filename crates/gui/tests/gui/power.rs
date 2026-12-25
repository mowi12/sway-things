// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Power & Battery page against the stand-ins for power-profiles-daemon and UPower.

use zbus::zvariant::Value as DbusValue;

use sway_things_core::power::lock_screen::{
    BACKGROUND, FOLDER, IMAGE, LOOK, SCREEN_BLUR, SCREEN_DARKEN, SHUFFLE,
};

use super::*;

pub(crate) fn check_power_pages() -> Vec<(String, Outcome)> {
    vec![
        (
            "power: the profiles, saving power on battery and polkit's refusal".to_owned(),
            check_power_profiles(),
        ),
        (
            "power: the battery and its charge limit".to_owned(),
            check_power_battery(),
        ),
        (
            "power: without the daemons".to_owned(),
            check_power_without_daemons(),
        ),
        (
            "power: what logind does with the lid and the power button".to_owned(),
            check_power_logind(),
        ),
        (
            "power: the lock screen shows the rows of its background".to_owned(),
            check_lock_screen_rows(),
        ),
    ]
}

/// The Power Mode section: the three profiles with _Balanced_ active, a click reaching the
/// daemon, a change elsewhere showing, saving power on battery once the daemon has it, a reduced
/// performance explained, and a refusal of polkit putting the buttons back.
pub(crate) fn check_power_profiles() -> Outcome {
    let mut stand_in = async_io::block_on(PowerStandIn::start())
        .map_err(|error| format!("  the stand-in: {error}"))?;
    async_io::block_on(stand_in.start_profiles(PowerDaemon::Current))
        .map_err(|error| format!("  power-profiles-daemon's stand-in: {error}"))?;
    let page = PowerBatteryPage::new(&stand_in.bus(), None);
    let window = gtk::Window::new();
    window.set_default_size(720, 700);
    window.set_child(Some(&scrolled(&page)));
    window.present();
    settle(&window)?;
    let section = page.profile_section().ok_or("  no Power Mode section")?;
    let balanced = vec![
        (Profile::PowerSaver, false),
        (Profile::Balanced, true),
        (Profile::Performance, false),
    ];
    ensure(
        run_until(Duration::from_secs(10), || section.shown() == balanced),
        &format!("  the profiles: {:?}", section.shown()),
    )?;
    ensure(
        section.battery_aware().is_none(),
        "  Save power on battery shows for a daemon without it",
    )?;
    let daemon = async_io::block_on(PowerProfiles::connect(&stand_in.bus()))
        .map_err(|error| format!("  {error}"))?;
    let active = || {
        async_io::block_on(daemon.profiles())
            .ok()
            .and_then(|profiles| profiles.active)
    };
    section.choose(Profile::PowerSaver);
    ensure(
        run_until(Duration::from_secs(5), || {
            active() == Some(Profile::PowerSaver)
        }),
        "  choosing Power Saver didn't reach the daemon",
    )?;
    async_io::block_on(stand_in.update_profiles(&[
        ("ActiveProfile", DbusValue::from("performance")),
        ("PerformanceDegraded", DbusValue::from("lap-detected")),
        ("BatteryAware", DbusValue::from(false)),
    ]))
    .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            section.shown().contains(&(Profile::Performance, true))
                && section.battery_aware().is_some()
        }),
        &format!("  a change elsewhere: {:?}", section.shown()),
    )?;
    ensure(
        section
            .texts()
            .iter()
            .any(|text| text.contains("on your lap")),
        &format!("  the reduced performance: {:?}", section.texts()),
    )?;
    let aware = section
        .battery_aware()
        .ok_or("  no Save power on battery")?;
    aware.set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            async_io::block_on(daemon.profiles())
                .is_ok_and(|profiles| profiles.battery_aware == Some(true))
        }),
        "  Save power on battery didn't reach the daemon",
    )?;
    shoot(&window, "power-profiles")?;
    async_io::block_on(stand_in.deny_profiles()).map_err(|error| format!("  {error}"))?;
    section.choose(Profile::Balanced);
    ensure(
        run_until(Duration::from_secs(5), || {
            section
                .texts()
                .iter()
                .any(|text| text.starts_with("Not allowed"))
                && section.shown().contains(&(Profile::Performance, true))
        }),
        &format!(
            "  polkit's refusal: {:?}, {:?}",
            section.texts(),
            section.shown()
        ),
    )?;
    stand_in.stop_profiles();
    window.destroy();
    Ok(())
}

/// The Battery section: charge, state and health in its rows, the limit with the firmware's
/// numbers, switched on through UPower, and a battery that changes shown in place.
pub(crate) fn check_power_battery() -> Outcome {
    let mut stand_in = async_io::block_on(PowerStandIn::start())
        .map_err(|error| format!("  the stand-in: {error}"))?;
    async_io::block_on(stand_in.start_upower())
        .map_err(|error| format!("  UPower's stand-in: {error}"))?;
    let path = async_io::block_on(stand_in.add_battery(
        "battery_BAT0",
        &[
            ("Percentage", DbusValue::from(62.0)),
            ("State", DbusValue::from(2u32)),
            ("TimeToEmpty", DbusValue::from(5400i64)),
            ("EnergyFull", DbusValue::from(52.2)),
            ("EnergyFullDesign", DbusValue::from(60.0)),
            ("ChargeCycles", DbusValue::from(212i32)),
            ("ChargeThresholdSupported", DbusValue::from(true)),
            ("ChargeThresholdEnabled", DbusValue::from(false)),
            ("ChargeStartThreshold", DbusValue::from(75u32)),
            ("ChargeEndThreshold", DbusValue::from(80u32)),
        ],
    ))
    .map_err(|error| format!("  {error}"))?;
    let page = PowerBatteryPage::new(&stand_in.bus(), None);
    let window = gtk::Window::new();
    window.set_default_size(720, 700);
    window.set_child(Some(&scrolled(&page)));
    window.present();
    settle(&window)?;
    let section = page.battery_section().ok_or("  no Battery section")?;
    let has = |wanted: &str| section.texts().iter().any(|text| text == wanted);
    ensure(
        run_until(Duration::from_secs(10), || {
            has("62 %") && has("On battery · 1 h 30 min left")
        }),
        &format!("  the charge: {:?}", section.texts()),
    )?;
    ensure(
        has("87 % of its original capacity · 212 charge cycles")
            && has("Stops charging at 80 % and charges again below 75 %"),
        &format!("  the health and the limit: {:?}", section.texts()),
    )?;
    let limit = section.limit().ok_or("  no charge limit")?;
    ensure(!limit.active(), "  the limit shows on while it is off")?;
    limit.set_active(true);
    ensure(
        run_until(Duration::from_secs(5), || {
            section.limit().is_some_and(|limit| limit.state())
        }),
        "  switching the limit on didn't reach UPower",
    )?;
    async_io::block_on(stand_in.update_battery(
        &path,
        &[
            ("Percentage", DbusValue::from(80.0)),
            ("State", DbusValue::from(5u32)),
        ],
    ))
    .map_err(|error| format!("  {error}"))?;
    ensure(
        run_until(Duration::from_secs(5), || {
            has("80 %") && has("Plugged in, not charging")
        }),
        &format!("  the charge after a change: {:?}", section.texts()),
    )?;
    shoot(&window, "power-battery")?;
    stand_in.stop_upower();
    window.destroy();
    Ok(())
}

/// Without power-profiles-daemon the section says what is missing, and without UPower (or a
/// battery) no Battery section shows.
pub(crate) fn check_power_without_daemons() -> Outcome {
    let stand_in = async_io::block_on(PowerStandIn::start())
        .map_err(|error| format!("  the stand-in: {error}"))?;
    let page = PowerBatteryPage::new(&stand_in.bus(), None);
    let window = gtk::Window::new();
    window.set_default_size(720, 500);
    window.set_child(Some(&scrolled(&page)));
    window.present();
    settle(&window)?;
    let profiles = page.profile_section().ok_or("  no Power Mode section")?;
    ensure(
        run_until(Duration::from_secs(10), || {
            profiles
                .texts()
                .iter()
                .any(|text| text.contains("power-profiles-daemon"))
        }),
        &format!("  without the daemon: {:?}", profiles.texts()),
    )?;
    ensure(
        profiles.shown().is_empty(),
        "  profiles show without the daemon",
    )?;
    let batteries = page.battery_section().ok_or("  no Battery section")?;
    ensure(
        batteries.texts().is_empty(),
        &format!("  a battery shows without UPower: {:?}", batteries.texts()),
    )?;
    let logind = page
        .logind_section()
        .ok_or("  no Lid and Power Button section")?;
    ensure(!logind.is_shown(), "  the lid shows without logind")?;
    window.destroy();
    Ok(())
}

/// The Lid and Power Button section: logind's actions in words, plugged in following the lid
/// on battery while unset.
pub(crate) fn check_power_logind() -> Outcome {
    let mut stand_in = async_io::block_on(PowerStandIn::start())
        .map_err(|error| format!("  the stand-in: {error}"))?;
    async_io::block_on(stand_in.start_logind(
        &[],
        &[
            ("HandleLidSwitch", "lock"),
            ("HandleLidSwitchExternalPower", ""),
            ("HandleLidSwitchDocked", "ignore"),
            ("HandlePowerKey", "suspend"),
        ],
    ))
    .map_err(|error| format!("  logind's stand-in: {error}"))?;
    let page = PowerBatteryPage::new(&stand_in.bus(), None);
    let window = gtk::Window::new();
    window.set_default_size(720, 900);
    window.set_child(Some(&scrolled(&page)));
    window.present();
    settle(&window)?;
    let logind = page
        .logind_section()
        .ok_or("  no Lid and Power Button section")?;
    ensure(
        run_until(Duration::from_secs(10), || logind.is_shown()),
        "  the section doesn't show with logind",
    )?;
    let values: Vec<String> = logind.values().into_iter().map(|(_, text)| text).collect();
    ensure(
        values
            == [
                "Lock the screen",
                "Lock the screen (as on battery)",
                "Do nothing",
                "Suspend",
            ],
        &format!("  the actions: {values:?}"),
    )?;
    ensure(
        logind.held() == "Do nothing",
        &format!("  held down: {}", logind.held()),
    )?;
    window.destroy();
    Ok(())
}

/// The rows of the blurred screen and of the folder show only for that background.
pub(crate) fn check_lock_screen_rows() -> Outcome {
    let fixture = fixture(SWAY, "version = 1\n", USERS, true)?;
    let window = open(&fixture, Page::LockScreen)?;
    let shown = |background: &str, look: &str| -> Result<Vec<&'static str>, String> {
        for (key, value) in [(BACKGROUND, background), (LOOK, look)] {
            fixture
                .model
                .set(key, None, Value::Choice(value.to_owned()));
        }
        wait_for_model(&fixture.model)?;
        settle(&window)?;
        let page = widget::<sway_things_gui::widgets::LockScreenPage>(&window)?;
        let section = page
            .lock_screen_section()
            .ok_or("  no section of the lock screen")?;
        Ok(section.shown_keys())
    };
    for (background, look, expected) in [
        ("look", "theme", vec![LOOK, BACKGROUND]),
        (
            "screen",
            "theme",
            vec![LOOK, BACKGROUND, SCREEN_BLUR, SCREEN_DARKEN],
        ),
        ("folder", "theme", vec![LOOK, BACKGROUND, FOLDER, SHUFFLE]),
    ] {
        let keys = shown(background, look)?;
        ensure(keys == expected, &format!("  {background}: {keys:?}"))?;
    }
    // The picture of the custom look has no place while something else stands there.
    ensure(
        shown("look", "custom")?.contains(&IMAGE) && !shown("screen", "custom")?.contains(&IMAGE),
        "  the picture's row",
    )?;
    window.destroy();
    Ok(())
}
