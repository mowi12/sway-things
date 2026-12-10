// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What swayidle has `sway-things hook idle` do: lock the screen with swaylock, turn the screens
//! off and on over sway's IPC, and suspend through logind while the computer runs on the power
//! source a timeout is for. Every program runs with an argument array; nothing goes through a
//! shell.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use zbus::zvariant::OwnedValue;

use super::{SWAYLOCK, find};
use crate::command::PowerSource;
use crate::command::output::{Output, OutputSelector};
use crate::i18n::Text;
use crate::ipc::{Client, IpcError};
use crate::msg;
use crate::power::{Bus, Error, call_failure, connect};
use crate::session::process;

/// logind's bus name, which `Suspend` is asked of.
const LOGIND: &str = "org.freedesktop.login1";
/// logind's main object.
const LOGIND_PATH: &str = "/org/freedesktop/login1";
/// The interface of logind's main object.
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
/// UPower's bus name and main object, which tells whether the computer runs on battery.
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";

/// Turns every screen on or off (`output * power on|off`) in the sway session of `$SWAYSOCK`.
///
/// # Errors
///
/// The error of connecting to sway or of the command.
pub async fn screens(on: bool) -> Result<(), IpcError> {
    let mut client = Client::connect().await?;
    client
        .run(&Output::new(OutputSelector::All).power(on))
        .await
}

/// Where the computer takes its power from: UPower's `OnBattery`, else what the kernel's power
/// supplies in `supplies` (`/sys/class/power_supply`) say. A computer without a battery, or one
/// that can't be told, counts as plugged in, so a timeout for battery never suspends it.
pub async fn power_source(bus: &Bus, supplies: &Path) -> PowerSource {
    if let Some(on_battery) = upower_on_battery(bus).await {
        return if on_battery {
            PowerSource::Battery
        } else {
            PowerSource::Ac
        };
    }
    let supplies = supplies.to_path_buf();
    blocking::unblock(move || kernel_source(&supplies)).await
}

/// UPower's `OnBattery`, if UPower answers.
async fn upower_on_battery(bus: &Bus) -> Option<bool> {
    let connection = bus.connect().await?.ok()?;
    let reply = connection
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(UPOWER, "OnBattery"),
        )
        .await
        .ok()?;
    let value: OwnedValue = reply.body().deserialize().ok()?;
    bool::try_from(value).ok()
}

/// What the kernel's power supplies in `supplies` say: plugged in if a charger (`Mains`, `USB`)
/// is online; on battery if a battery discharges, or if there are chargers and none is online.
///
/// # Blocking
///
/// Reads the files of the power supplies.
pub(super) fn kernel_source(supplies: &Path) -> PowerSource {
    let read = |path: PathBuf| {
        std::fs::read_to_string(path)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    };
    let Ok(entries) = std::fs::read_dir(supplies) else {
        return PowerSource::Ac;
    };
    let (mut chargers, mut online, mut discharging) = (false, false, false);
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        match read(path.join("type")).as_str() {
            "Mains" | "USB" => {
                chargers = true;
                online |= read(path.join("online")) == "1";
            }
            "Battery" => discharging |= read(path.join("status")) == "Discharging",
            _ => {}
        }
    }
    if online {
        PowerSource::Ac
    } else if discharging || (chargers && has_battery(supplies)) {
        PowerSource::Battery
    } else {
        PowerSource::Ac
    }
}

/// Whether the kernel lists a battery in `supplies`.
///
/// # Blocking
///
/// Reads the files of the power supplies.
fn has_battery(supplies: &Path) -> bool {
    std::fs::read_dir(supplies).is_ok_and(|entries| {
        entries.filter_map(Result::ok).any(|entry| {
            std::fs::read_to_string(entry.path().join("type"))
                .is_ok_and(|kind| kind.trim() == "Battery")
        })
    })
}

/// The text for a system without logind.
fn no_logind() -> Text {
    msg!("logind isn't there, so the computer can't be suspended").into()
}

/// Asks logind to suspend the computer (`Suspend`, not interactive): polkit lets the active
/// session do it without a password.
///
/// # Errors
///
/// [`Error::Unavailable`] without logind, [`Error::Denied`] if polkit refuses,
/// [`Error::Failed`] if logind does (an inhibitor that blocks it).
pub async fn suspend(bus: &Bus) -> Result<(), Error> {
    let connection = connect(bus, no_logind).await?;
    connection
        .call_method(
            Some(LOGIND),
            LOGIND_PATH,
            Some(LOGIND_MANAGER),
            "Suspend",
            &(false,),
        )
        .await
        .map(|_| ())
        .map_err(|error| {
            call_failure(error, no_logind, |other| {
                Text::new(msg!("logind didn't suspend: {error}")).arg("error", other)
            })
        })
}

/// Suspends through logind on `bus` if the computer runs on `source` ([`power_source`], with the
/// kernel's power supplies in `supplies`). Returns whether it asked.
///
/// # Errors
///
/// Those of [`suspend`].
pub async fn suspend_on(source: PowerSource, bus: &Bus, supplies: &Path) -> Result<bool, Error> {
    if power_source(bus, supplies).await != source {
        return Ok(false);
    }
    suspend(bus).await.map(|()| true)
}

/// What [`lock`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locked {
    /// The screen is locked now.
    Now,
    /// swaylock ran already: the screen was locked.
    Already,
}

/// Why [`lock`] couldn't lock the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// swaylock isn't installed.
    NoSwaylock,
    /// swaylock ended without locking; the last line it wrote says why.
    Failed(String),
}

impl LockError {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoSwaylock => Text::new(msg!("swaylock isn't installed. Install it.")),
            Self::Failed(said) if said.is_empty() => {
                Text::new(msg!("swaylock didn't lock the screen"))
            }
            Self::Failed(said) => {
                Text::new(msg!("swaylock didn't lock the screen: {error}")).arg("error", said)
            }
        }
    }
}

/// The log of swaylock's standard error, for the reason it didn't lock.
fn lock_log() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join("sway-things-lock.log"))
}

/// Locks the screen with swaylock, reading `config` (`-C`) if given, and returns once it is
/// locked: `swaylock -f` detaches only then. Nothing is started while swaylock runs in this
/// session already, so the timeout, the lock before sleep and logind's `lock` event never start
/// a second one.
///
/// # Blocking
///
/// Waits until swaylock locked the screen or ended.
///
/// # Errors
///
/// [`LockError::NoSwaylock`] if it isn't installed, [`LockError::Failed`] if it ended without
/// locking.
pub fn lock(config: Option<&Path>) -> Result<Locked, LockError> {
    if !process::find(SWAYLOCK, super::MARKER).is_empty() {
        return Ok(Locked::Already);
    }
    let program = find(SWAYLOCK).ok_or(LockError::NoSwaylock)?;
    let log = lock_log();
    // A file, not a pipe: swaylock keeps its standard error after it detaches, so reading a pipe
    // to its end would wait until the screen is unlocked.
    let stderr = log
        .as_ref()
        .and_then(|log| std::fs::File::create(log).ok())
        .map_or_else(Stdio::null, Stdio::from);
    let mut command = Command::new(program);
    command.arg("-f");
    if let Some(config) = config {
        command.arg("-C").arg(config);
    }
    let locked = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        .status()
        .is_ok_and(|status| status.success());
    if locked {
        Ok(Locked::Now)
    } else {
        Err(LockError::Failed(
            log.map(|log| super::last_line(&log)).unwrap_or_default(),
        ))
    }
}
