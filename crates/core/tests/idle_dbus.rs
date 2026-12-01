// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `sway-things hook idle suspend --on <source>` does, against a stand-in for logind's
//! manager and UPower on a private bus (`power::idle::stand_in`): it suspends only on the power
//! source its timeout is for, and asks logind without interaction.
//!
//! These tests need `dbus-daemon`, so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored` in the containers.

use std::error::Error;
use std::path::Path;

use async_io::block_on;
use sway_things_core::command::PowerSource;
use sway_things_core::power::idle::stand_in::StandIn;
use sway_things_core::power::idle::{power_source, suspend_on};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// No power supplies of the kernel: without UPower, the computer counts as plugged in.
const NO_SUPPLIES: &str = "/nonexistent";

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn on_battery_only_the_battery_timeout_suspends() -> Result<()> {
    block_on(async {
        let stand_in = StandIn::start(Some(true)).await?;
        let bus = stand_in.bus();
        let supplies = Path::new(NO_SUPPLIES);
        assert_eq!(power_source(&bus, supplies).await, PowerSource::Battery);
        assert!(!suspend_on(PowerSource::Ac, &bus, supplies).await?);
        assert_eq!(stand_in.suspends(), [] as [bool; 0]);
        assert!(suspend_on(PowerSource::Battery, &bus, supplies).await?);
        assert_eq!(stand_in.suspends(), [false]);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn plugged_in_only_the_ac_timeout_suspends() -> Result<()> {
    block_on(async {
        let stand_in = StandIn::start(Some(false)).await?;
        let bus = stand_in.bus();
        let supplies = Path::new(NO_SUPPLIES);
        assert!(!suspend_on(PowerSource::Battery, &bus, supplies).await?);
        assert!(suspend_on(PowerSource::Ac, &bus, supplies).await?);
        assert_eq!(stand_in.suspends(), [false]);
        Ok(())
    })
}

#[test]
#[ignore = "needs dbus-daemon; run scripts/check-integration.sh"]
fn without_upower_the_kernel_tells_the_source() -> Result<()> {
    block_on(async {
        let stand_in = StandIn::start(None).await?;
        let bus = stand_in.bus();
        let supplies = tempfile::tempdir()?;
        let battery = supplies.path().join("BAT0");
        std::fs::create_dir(&battery)?;
        std::fs::write(battery.join("type"), "Battery\n")?;
        std::fs::write(battery.join("status"), "Discharging\n")?;
        assert_eq!(
            power_source(&bus, supplies.path()).await,
            PowerSource::Battery
        );
        assert!(suspend_on(PowerSource::Battery, &bus, supplies.path()).await?);
        assert_eq!(stand_in.suspends(), [false]);
        Ok(())
    })
}
