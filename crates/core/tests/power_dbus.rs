// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The power profile, the batteries and logind's actions for the lid and the power button against
//! python-dbusmock's `upower_power_profiles_daemon`, `power_profiles_daemon`, `upower` and
//! `logind` templates on a private bus.
//!
//! These tests need `dbus-daemon` and python-dbusmock, so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored` in the containers, which have both.

use std::error::Error;
use std::future::Future;
use std::time::Duration;

use async_io::{Timer, block_on};
use futures_lite::{StreamExt, future};
use sway_things_core::power::logind::{Action, Event, Logind};
use sway_things_core::power::stand_in::{Daemon, StandIn};
use sway_things_core::power::{
    Bus, ChargeLimit, Error as PowerError, PowerProfiles, Profile, State, Upower,
};
use zbus::zvariant::Value;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// Runs a test, which fails instead of hanging if a stand-in doesn't answer.
fn run(test: impl Future<Output = Result<()>>) -> Result<()> {
    block_on(future::or(test, async {
        Timer::after(Duration::from_secs(30)).await;
        Err("a stand-in didn't answer within 30 seconds".into())
    }))
}

/// Waits until `read` gives what `done` wants.
async fn until<T: std::fmt::Debug, F: Future<Output = std::result::Result<T, PowerError>>>(
    read: impl Fn() -> F,
    done: impl Fn(&T) -> bool,
) -> Result<T> {
    for _ in 0..50 {
        let value = read().await?;
        if done(&value) {
            return Ok(value);
        }
        Timer::after(Duration::from_millis(100)).await;
    }
    Err(format!("it didn't change: {:?}", read().await?).into())
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn profiles_are_read_and_switched() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        stand_in.start_profiles(Daemon::Current).await?;
        let profiles = PowerProfiles::connect(&stand_in.bus()).await?;
        let read = profiles.profiles().await?;
        assert_eq!(read.active, Some(Profile::Balanced));
        assert_eq!(read.available, Profile::ALL.to_vec());
        assert_eq!(read.degraded, None);
        assert_eq!(read.battery_aware, None);

        let mut changes = profiles.changes().await?;
        profiles.set_profile(Profile::PowerSaver).await?;
        changes.next().await;
        until(
            || profiles.profiles(),
            |read| read.active == Some(Profile::PowerSaver),
        )
        .await?;

        stand_in
            .update_profiles(&[
                ("PerformanceDegraded", Value::from("lap-detected")),
                ("BatteryAware", Value::from(true)),
            ])
            .await?;
        let read = until(
            || profiles.profiles(),
            |read| read.battery_aware == Some(true),
        )
        .await?;
        assert_eq!(read.degraded.as_deref(), Some("lap-detected"));
        profiles.set_battery_aware(false).await?;
        until(
            || profiles.profiles(),
            |read| read.battery_aware == Some(false),
        )
        .await?;
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn the_old_bus_name_and_a_missing_daemon() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        let profiles = PowerProfiles::connect(&stand_in.bus()).await?;
        assert!(matches!(
            profiles.profiles().await,
            Err(PowerError::Unavailable(_))
        ));
        let mut changes = profiles.changes().await?;
        stand_in.start_profiles(Daemon::Old).await?;
        changes.next().await;
        let read = profiles.profiles().await?;
        assert_eq!(read.active, Some(Profile::Balanced));
        profiles.set_profile(Profile::Performance).await?;
        until(
            || profiles.profiles(),
            |read| read.active == Some(Profile::Performance),
        )
        .await?;
        assert!(matches!(
            PowerProfiles::connect(&Bus::Off).await,
            Err(PowerError::Unavailable(_))
        ));
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_refused_change_says_so() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        stand_in.start_profiles(Daemon::Current).await?;
        stand_in.deny_profiles().await?;
        let profiles = PowerProfiles::connect(&stand_in.bus()).await?;
        profiles.profiles().await?;
        assert!(matches!(
            profiles.set_profile(Profile::PowerSaver).await,
            Err(PowerError::Denied(_))
        ));
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn batteries_and_their_charge_limit() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        stand_in.start_upower().await?;
        let files = tempfile::tempdir()?;
        let upower = Upower::connect(&stand_in.bus())
            .await?
            .with_files(files.path().join("sys"), files.path().join("etc"));
        assert_eq!(upower.batteries().await?, []);

        let mut changes = upower.changes().await?;
        let path = stand_in
            .add_battery(
                "battery_BAT0",
                &[
                    ("Percentage", Value::from(80.0)),
                    ("State", Value::from(5u32)),
                    ("EnergyFull", Value::from(48.0)),
                    ("EnergyFullDesign", Value::from(60.0)),
                    ("ChargeCycles", Value::from(312i32)),
                    ("ChargeThresholdSupported", Value::from(true)),
                    ("ChargeThresholdEnabled", Value::from(false)),
                    ("ChargeStartThreshold", Value::from(75u32)),
                    ("ChargeEndThreshold", Value::from(80u32)),
                ],
            )
            .await?;
        changes.next().await;
        let batteries = upower.batteries().await?;
        let [battery] = batteries.as_slice() else {
            return Err(format!("one battery expected: {batteries:?}").into());
        };
        assert_eq!(battery.path, path);
        assert_eq!(battery.percent, 80);
        assert_eq!(battery.state, State::NotCharging);
        assert_eq!(battery.health, Some(80));
        assert_eq!(battery.cycles, Some(312));
        assert_eq!(
            battery.limit,
            Some(ChargeLimit {
                enabled: false,
                upower: false,
                start: Some(75),
                end: Some(80),
                sources: Vec::new(),
                supported: true,
                supply: None,
            })
        );

        upower.set_charge_limit(&path, true).await?;
        until(
            || upower.batteries(),
            |batteries| {
                batteries
                    .first()
                    .and_then(|battery| battery.limit.as_ref())
                    .is_some_and(|limit| limit.upower && limit.enabled)
            },
        )
        .await?;

        stand_in
            .update_battery(
                &path,
                &[
                    ("State", Value::from(2u32)),
                    ("TimeToEmpty", Value::from(3600i64)),
                ],
            )
            .await?;
        changes.next().await;
        let batteries = until(
            || upower.batteries(),
            |batteries| {
                batteries
                    .first()
                    .is_some_and(|b| b.state == State::Discharging)
            },
        )
        .await?;
        assert_eq!(
            batteries.first().and_then(|battery| battery.to_empty),
            Some(Duration::from_secs(3600))
        );

        stand_in.deny_charge_limit(&path).await?;
        assert!(matches!(
            upower.set_charge_limit(&path, false).await,
            Err(PowerError::Denied(_))
        ));

        stand_in.stop_upower();
        until(
            || async { Ok::<_, PowerError>(upower.batteries().await.is_err()) },
            |gone| *gone,
        )
        .await?;
        assert!(matches!(
            upower.batteries().await,
            Err(PowerError::Unavailable(_))
        ));
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn a_mouse_is_no_battery_of_the_computer() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        stand_in.start_upower().await?;
        stand_in
            .add_battery(
                "mouse_hidpp_battery_0",
                &[
                    ("PowerSupply", Value::from(false)),
                    ("Type", Value::from(5u32)),
                ],
            )
            .await?;
        let files = tempfile::tempdir()?;
        let upower = Upower::connect(&stand_in.bus())
            .await?
            .with_files(files.path().join("sys"), files.path().join("etc"));
        assert_eq!(upower.batteries().await?, []);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon and python-dbusmock; run scripts/check-integration.sh"]
fn logind_says_what_the_lid_and_the_power_button_do() -> Result<()> {
    run(async {
        let mut stand_in = StandIn::start().await?;
        stand_in
            .start_logind(
                &[("CanHibernate", "na"), ("CanHybridSleep", "no")],
                &[
                    ("HandleLidSwitch", "suspend"),
                    ("HandleLidSwitchExternalPower", ""),
                    ("HandleLidSwitchDocked", "ignore"),
                    ("HandlePowerKey", "poweroff"),
                ],
            )
            .await?;
        let logind = Logind::connect(&stand_in.bus()).await?;
        let actions = logind.actions().await?;
        assert_eq!(actions.get(Event::Lid), &Action::Suspend);
        // Unset, plugged in does what the lid does on battery.
        assert!(actions.follows(Event::LidExternalPower));
        assert_eq!(actions.get(Event::LidExternalPower), &Action::Suspend);
        assert_eq!(actions.get(Event::LidDocked), &Action::Ignore);
        assert_eq!(actions.get(Event::PowerKey), &Action::PowerOff);
        // No hibernation without a place to hibernate to; "no" (polkit) still lets logind do it.
        let offered = logind.offered().await;
        assert!(!offered.contains(&Action::Hibernate), "{offered:?}");
        assert!(offered.contains(&Action::HybridSleep), "{offered:?}");
        assert!(offered.contains(&Action::Suspend), "{offered:?}");
        // The template has no `CanSleep`, as logind before systemd 256.
        assert!(!offered.contains(&Action::Sleep), "{offered:?}");

        stand_in
            .start_logind(&[], &[("HandleLidSwitchExternalPower", "lock")])
            .await?;
        let actions = Logind::connect(&stand_in.bus()).await?.actions().await?;
        assert!(!actions.follows(Event::LidExternalPower));
        assert_eq!(actions.get(Event::LidExternalPower), &Action::Lock);
        // What logind leaves out is its default.
        assert_eq!(actions.get(Event::PowerKey), &Action::PowerOff);
        Ok(())
    })
}
