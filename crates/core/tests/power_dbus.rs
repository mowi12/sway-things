// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The power profile against python-dbusmock's `upower_power_profiles_daemon` and
//! `power_profiles_daemon` templates on a private bus.
//!
//! These tests need `dbus-daemon` and python-dbusmock, so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored` in the containers, which have both.

use std::error::Error;
use std::future::Future;
use std::time::Duration;

use async_io::{Timer, block_on};
use futures_lite::{StreamExt, future};
use sway_things_core::power::stand_in::{Daemon, StandIn};
use sway_things_core::power::{Bus, Error as PowerError, PowerProfiles, Profile};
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
