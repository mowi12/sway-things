// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings of the idle handling on the Lock Screen page: whether Sway Things locks the screen,
//! turns the screens off and suspends after a while without input, and after how many minutes.
//!
//! None of them has a sway directive: `sway-things hook idle` in `80-hooks.conf` starts swayidle
//! with them while the switch is on ([`crate::power::idle`]). Each step has its own switch and
//! its minutes; every timeout counts from the last input, so their order is free.
//!
//! The keys are defined here and re-exported by [`crate::power::idle`], so the registry stays
//! the bottom layer.

use super::{Page, Setting, Unit, When};
use crate::msg;

/// The key of the switch of the idle handling.
pub const ENABLED: &str = "idle.enabled";
/// The key of whether the screen locks after a while.
pub const LOCK: &str = "idle.lock";
/// The key of the minutes until the screen locks.
pub const LOCK_AFTER: &str = "idle.lock_after";
/// The key of whether the screens turn off after a while.
pub const SCREENS_OFF: &str = "idle.screens_off";
/// The key of the minutes until the screens turn off.
pub const SCREENS_OFF_AFTER: &str = "idle.screens_off_after";
/// The key of whether the computer suspends after a while on battery.
pub const SUSPEND_BATTERY: &str = "idle.suspend_battery";
/// The key of the minutes until the computer suspends on battery.
pub const SUSPEND_BATTERY_AFTER: &str = "idle.suspend_battery_after";
/// The key of whether the computer suspends after a while when plugged in.
pub const SUSPEND_AC: &str = "idle.suspend_ac";
/// The key of the minutes until the computer suspends when plugged in.
pub const SUSPEND_AC_AFTER: &str = "idle.suspend_ac_after";
/// The key of whether the screen locks before the computer sleeps.
pub const LOCK_BEFORE_SLEEP: &str = "idle.lock_before_sleep";

/// The fewest and most minutes until the screen locks or the screens turn off.
pub const SCREEN_MINUTES: (i64, i64) = (1, 120);
/// The fewest and most minutes until the computer suspends.
pub const SUSPEND_MINUTES: (i64, i64) = (5, 240);

/// The title of the section, also of the switch's row.
const SECTION: crate::i18n::Msg = msg!("Lock and Turn Off");

pub(super) fn settings() -> Vec<Setting> {
    let page = Page::LockScreen;
    let minutes = |key: &'static str, default: i64, (min, max): (i64, i64), step: &'static str| {
        Setting::integer(key, page, default, min, max)
            .section(SECTION)
            .unit(Unit::Minutes)
            .requires_tools(&["swayidle"])
            .depends_on(step, When::On)
    };
    let step = |key: &'static str, default: bool| {
        Setting::toggle(key, page, default)
            .section(SECTION)
            .requires_tools(&["swayidle"])
            .depends_on(ENABLED, When::On)
    };
    vec![
        Setting::toggle(ENABLED, page, false)
            .section(SECTION)
            .title(msg!("Lock and Turn Off Automatically"))
            .subtitle(msg!(
                "After a while without input, with swayidle. An app that plays a video or is full \
                 screen can hold it off."
            ))
            .requires_tools(&["swayidle"])
            .keywords(&[
                msg!("idle"),
                msg!("swayidle"),
                msg!("timeout"),
                msg!("screen saver"),
                msg!("blank"),
            ])
            .build(),
        step(LOCK, true)
            .title(msg!("Lock the screen"))
            .subtitle(msg!("With swaylock. Your password unlocks it."))
            .keywords(&[msg!("lock"), msg!("swaylock"), msg!("password")])
            .build(),
        minutes(LOCK_AFTER, 5, SCREEN_MINUTES, LOCK)
            .title(msg!("Lock after"))
            .subtitle(msg!("Minutes without input"))
            .keywords(&[msg!("lock"), msg!("minutes"), msg!("timeout")])
            .build(),
        step(SCREENS_OFF, true)
            .title(msg!("Turn the screens off"))
            .subtitle(msg!("They come back at the next key press or mouse move"))
            .keywords(&[
                msg!("screens"),
                msg!("blank"),
                msg!("dpms"),
                msg!("power off"),
            ])
            .build(),
        minutes(SCREENS_OFF_AFTER, 10, SCREEN_MINUTES, SCREENS_OFF)
            .title(msg!("Turn off after"))
            .subtitle(msg!("Minutes without input"))
            .keywords(&[msg!("screens"), msg!("minutes"), msg!("timeout")])
            .build(),
        step(SUSPEND_BATTERY, false)
            .title(msg!("Suspend on battery"))
            .subtitle(msg!("While the computer runs on battery"))
            .keywords(&[msg!("suspend"), msg!("sleep"), msg!("battery")])
            .build(),
        minutes(SUSPEND_BATTERY_AFTER, 15, SUSPEND_MINUTES, SUSPEND_BATTERY)
            .title(msg!("Suspend on battery after"))
            .subtitle(msg!("Minutes without input"))
            .keywords(&[msg!("suspend"), msg!("minutes"), msg!("battery")])
            .build(),
        step(SUSPEND_AC, false)
            .title(msg!("Suspend when plugged in"))
            .subtitle(msg!("While the computer is plugged in, or has no battery"))
            .keywords(&[msg!("suspend"), msg!("sleep"), msg!("plugged in")])
            .build(),
        minutes(SUSPEND_AC_AFTER, 60, SUSPEND_MINUTES, SUSPEND_AC)
            .title(msg!("Suspend when plugged in after"))
            .subtitle(msg!("Minutes without input"))
            .keywords(&[msg!("suspend"), msg!("minutes"), msg!("plugged in")])
            .build(),
        step(LOCK_BEFORE_SLEEP, true)
            .title(msg!("Lock before sleep"))
            .subtitle(msg!(
                "Locks the screen before the computer suspends, however it is sent to sleep"
            ))
            .keywords(&[msg!("lock"), msg!("suspend"), msg!("sleep"), msg!("lid")])
            .build(),
    ]
}
