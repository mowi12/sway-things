// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What logind does when the lid closes and when the power button is pressed: its Manager's
//! `HandleLidSwitch`, `HandleLidSwitchExternalPower`, `HandleLidSwitchDocked` and
//! `HandlePowerKey`, and `HandlePowerKeyLongPress`, which is only shown, read on the system bus.
//!
//! They are the system's settings, in `logind.conf` and its drop-ins, which are root's. Sway
//! Things never writes them: [`drop_in_command`] builds the command that writes a drop-in of its
//! own, [`DROP_IN`], and has systemd-logind read its files again, for the user to run in a
//! terminal; [`remove_command`] takes it away again. Only where systemd-logind runs: elogind
//! reads its drop-ins from [`ELOGIND_DROP_INS`] and is only read.

use std::collections::HashMap;
use std::path::Path;
use std::pin::Pin;

use zbus::OwnedVariant;

use super::{Bus, Error, call_failure, connect};
use crate::i18n::Text;
use crate::msg;

/// logind's bus name, main object and its interface.
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";

/// The drop-in the command writes. Drop-ins are read in the order of their names, whichever
/// directory they are in, and the last one wins: a high number, after the ones of the
/// distributions.
pub const DROP_IN: &str = "/etc/systemd/logind.conf.d/90-sway-things.conf";
/// Its directory, which the command makes if it is missing.
const DROP_IN_DIR: &str = "/etc/systemd/logind.conf.d";
/// Where elogind reads its drop-ins.
pub const ELOGIND_DROP_INS: &str = "/etc/elogind/logind.conf.d";
/// Exists while systemd runs the computer (`sd_booted`).
const SYSTEMD_RUNS: &str = "/run/systemd/system";

/// What logind does at an [`Event`]: a value of its `Handle*=` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `ignore`.
    Ignore,
    /// `poweroff`.
    PowerOff,
    /// `reboot`.
    Reboot,
    /// `halt`.
    Halt,
    /// `kexec`.
    Kexec,
    /// `soft-reboot`.
    SoftReboot,
    /// `suspend`.
    Suspend,
    /// `hibernate`.
    Hibernate,
    /// `hybrid-sleep`.
    HybridSleep,
    /// `suspend-then-hibernate`.
    SuspendThenHibernate,
    /// `sleep`.
    Sleep,
    /// `lock`.
    Lock,
    /// `factory-reset`.
    FactoryReset,
    /// `secure-attention-key`.
    SecureAttentionKey,
    /// A value this version doesn't know, as logind says it (untrusted text).
    Other(String),
}

impl Action {
    /// The actions the dialog offers, where the computer can do them ([`Logind::offered`]):
    /// the others restart or reset the computer, which nobody wants from a lid.
    pub const OFFERED: [Self; 8] = [
        Self::Ignore,
        Self::Lock,
        Self::Suspend,
        Self::Hibernate,
        Self::HybridSleep,
        Self::SuspendThenHibernate,
        Self::Sleep,
        Self::PowerOff,
    ];

    /// The action logind's value `name` names.
    pub fn from_name(name: &str) -> Self {
        match name {
            "ignore" => Self::Ignore,
            "poweroff" => Self::PowerOff,
            "reboot" => Self::Reboot,
            "halt" => Self::Halt,
            "kexec" => Self::Kexec,
            "soft-reboot" => Self::SoftReboot,
            "suspend" => Self::Suspend,
            "hibernate" => Self::Hibernate,
            "hybrid-sleep" => Self::HybridSleep,
            "suspend-then-hibernate" => Self::SuspendThenHibernate,
            "sleep" => Self::Sleep,
            "lock" => Self::Lock,
            "factory-reset" => Self::FactoryReset,
            "secure-attention-key" => Self::SecureAttentionKey,
            other => Self::Other(other.to_owned()),
        }
    }

    /// logind's value.
    pub fn name(&self) -> &str {
        match self {
            Self::Ignore => "ignore",
            Self::PowerOff => "poweroff",
            Self::Reboot => "reboot",
            Self::Halt => "halt",
            Self::Kexec => "kexec",
            Self::SoftReboot => "soft-reboot",
            Self::Suspend => "suspend",
            Self::Hibernate => "hibernate",
            Self::HybridSleep => "hybrid-sleep",
            Self::SuspendThenHibernate => "suspend-then-hibernate",
            Self::Sleep => "sleep",
            Self::Lock => "lock",
            Self::FactoryReset => "factory-reset",
            Self::SecureAttentionKey => "secure-attention-key",
            Self::Other(name) => name,
        }
    }

    /// What it does, in words.
    pub fn text(&self) -> Text {
        match self {
            Self::Ignore => msg!("Do nothing").into(),
            Self::PowerOff => msg!("Power off").into(),
            Self::Reboot => msg!("Restart").into(),
            Self::Halt => msg!("Halt").into(),
            Self::Kexec => msg!("Restart with kexec").into(),
            Self::SoftReboot => msg!("Restart the system's services").into(),
            Self::Suspend => msg!("Suspend").into(),
            Self::Hibernate => msg!("Hibernate").into(),
            Self::HybridSleep => msg!("Suspend, ready to hibernate (hybrid sleep)").into(),
            Self::SuspendThenHibernate => msg!("Suspend, then hibernate").into(),
            Self::Sleep => msg!("Sleep, as the system's sleep settings say").into(),
            Self::Lock => msg!("Lock the screen").into(),
            Self::FactoryReset => msg!("Reset to factory settings").into(),
            Self::SecureAttentionKey => msg!("Secure attention key").into(),
            Self::Other(name) => Text::data(name.clone()),
        }
    }

    /// The `Can*` method of logind that says whether the computer can do it; `None` for an
    /// action it can always do.
    fn can(&self) -> Option<&'static str> {
        match self {
            Self::Suspend => Some("CanSuspend"),
            Self::Hibernate => Some("CanHibernate"),
            Self::HybridSleep => Some("CanHybridSleep"),
            Self::SuspendThenHibernate => Some("CanSuspendThenHibernate"),
            Self::Sleep => Some("CanSleep"),
            _ => None,
        }
    }
}

/// When logind acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The lid closes on battery (and, without [`Event::LidExternalPower`], also plugged in).
    Lid,
    /// The lid closes while plugged in.
    LidExternalPower,
    /// The lid closes while docked: another display is on (or the hardware reports a dock).
    LidDocked,
    /// The power button is pressed.
    PowerKey,
}

impl Event {
    /// Every event, in the order the page shows them.
    pub const ALL: [Self; 4] = [
        Self::Lid,
        Self::LidExternalPower,
        Self::LidDocked,
        Self::PowerKey,
    ];

    /// The name of logind's property and of the setting in `logind.conf`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Lid => "HandleLidSwitch",
            Self::LidExternalPower => "HandleLidSwitchExternalPower",
            Self::LidDocked => "HandleLidSwitchDocked",
            Self::PowerKey => "HandlePowerKey",
        }
    }
}

/// What logind does at each [`Event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actions {
    /// The lid closes on battery.
    pub lid: Action,
    /// The lid closes while plugged in; `None` while unset: then logind does
    /// [`Actions::lid`] plugged in too.
    pub lid_external_power: Option<Action>,
    /// The lid closes while docked.
    pub lid_docked: Action,
    /// The power button is pressed.
    pub power_key: Action,
    /// The power button is held down; only shown.
    pub power_key_long_press: Action,
}

impl Default for Actions {
    /// logind's defaults.
    fn default() -> Self {
        Self {
            lid: Action::Suspend,
            lid_external_power: None,
            lid_docked: Action::Ignore,
            power_key: Action::PowerOff,
            power_key_long_press: Action::Ignore,
        }
    }
}

impl Actions {
    /// What logind does at `event`.
    pub fn get(&self, event: Event) -> &Action {
        match event {
            Event::Lid => &self.lid,
            Event::LidExternalPower => self.lid_external_power.as_ref().unwrap_or(&self.lid),
            Event::LidDocked => &self.lid_docked,
            Event::PowerKey => &self.power_key,
        }
    }

    /// Whether `event` does what another one says rather than a value of its own: plugged in
    /// while unset.
    pub fn follows(&self, event: Event) -> bool {
        event == Event::LidExternalPower && self.lid_external_power.is_none()
    }

    /// Sets what logind is to do at `event`.
    pub fn set(&mut self, event: Event, action: Action) {
        match event {
            Event::Lid => self.lid = action,
            Event::LidExternalPower => self.lid_external_power = Some(action),
            Event::LidDocked => self.lid_docked = action,
            Event::PowerKey => self.power_key = action,
        }
    }

    /// Read from logind's `properties`; a missing or empty one is logind's default, an empty
    /// `HandleLidSwitchExternalPower` unset.
    fn read(properties: &HashMap<String, OwnedVariant>) -> Self {
        let value = |key: &str| {
            properties
                .get(key)
                .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
                .filter(|name| !name.is_empty())
                .map(|name| Action::from_name(&name))
        };
        let default = Self::default();
        Self {
            lid: value(Event::Lid.key()).unwrap_or(default.lid),
            lid_external_power: value(Event::LidExternalPower.key()),
            lid_docked: value(Event::LidDocked.key()).unwrap_or(default.lid_docked),
            power_key: value(Event::PowerKey.key()).unwrap_or(default.power_key),
            power_key_long_press: value("HandlePowerKeyLongPress")
                .unwrap_or(default.power_key_long_press),
        }
    }
}

/// A connection to logind.
#[derive(Debug, Clone)]
pub struct Logind {
    connection: zbus::Connection,
}

impl Logind {
    /// Connects to `bus`.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without the bus.
    pub async fn connect(bus: &Bus) -> Result<Self, Error> {
        Ok(Self {
            connection: connect(bus, gone).await?,
        })
    }

    /// What logind does at each event.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without logind, [`Error::Failed`] if it doesn't answer.
    pub async fn actions(&self) -> Result<Actions, Error> {
        let reply = self
            .connection
            .call_method(
                Some(LOGIND),
                LOGIND_PATH,
                Some("org.freedesktop.DBus.Properties"),
                "GetAll",
                &(LOGIND_MANAGER,),
            )
            .await
            .map_err(failure)?;
        let properties: HashMap<String, OwnedVariant> =
            reply.body().deserialize().map_err(failure)?;
        Ok(Actions::read(&properties))
    }

    /// The actions of [`Action::OFFERED`] the computer can do: logind's `Can*` says `na` for a
    /// sleep state it doesn't have (no swap to hibernate to). One it doesn't answer for counts
    /// as possible, but `sleep`: a logind without `CanSleep` (before systemd 256, elogind)
    /// doesn't know it.
    pub async fn offered(&self) -> Vec<Action> {
        let mut offered = Vec::new();
        for action in Action::OFFERED {
            let possible = match action.can() {
                None => true,
                Some(method) => match self.can(method).await {
                    Some(answer) => answer != "na",
                    None => action != Action::Sleep,
                },
            };
            if possible {
                offered.push(action);
            }
        }
        offered
    }

    /// logind's answer to the `Can*` method `method`.
    async fn can(&self, method: &str) -> Option<String> {
        let reply = self
            .connection
            .call_method(Some(LOGIND), LOGIND_PATH, Some(LOGIND_MANAGER), method, &())
            .await
            .ok()?;
        reply.body().deserialize().ok()
    }
}

/// Whether the laptop's lid is closed, as logind says (`LidClosed`, false without a lid); `None`
/// without logind.
pub async fn lid_closed(bus: &Bus) -> Option<bool> {
    let connection = bus.connect().await?.ok()?;
    let reply = connection
        .call_method(
            Some(LOGIND),
            LOGIND_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(LOGIND_MANAGER, "LidClosed"),
        )
        .await
        .ok()?;
    let value: OwnedVariant = reply.body().deserialize().ok()?;
    bool::try_from(value).ok()
}

/// [`lid_closed`] on the system bus, for the hooks of the lid, which ask more than once.
pub fn ask_lid() -> Pin<Box<dyn Future<Output = Option<bool>>>> {
    Box::pin(lid_closed(&Bus::System))
}

/// What logind does when the lid closes while another display is on, read on `bus`; `None`
/// without logind. The lid's switch of the Displays page says so when it isn't _Do nothing_, as
/// the computer would then sleep or lock as the panel turns off.
pub async fn docked_action(bus: &Bus) -> Option<Action> {
    let logind = Logind::connect(bus).await.ok()?;
    logind
        .actions()
        .await
        .ok()
        .map(|actions| actions.lid_docked)
}

/// Whether systemd-logind is the one to give a drop-in: systemd runs the computer.
pub fn takes_drop_in() -> bool {
    Path::new(SYSTEMD_RUNS).is_dir()
}

/// Whether [`DROP_IN`] is there, so the command that removes it is offered.
pub fn has_drop_in() -> bool {
    Path::new(DROP_IN).is_file()
}

/// The command that writes [`DROP_IN`] with what logind is to do at each event, `wanted`, and
/// has systemd-logind read its files again (`reload`, which keeps every session). The values are
/// logind's own names, so nothing in the command comes from outside.
///
/// # Errors
///
/// A text for an action logind doesn't know.
pub fn drop_in_command(wanted: &Actions) -> Result<String, Text> {
    let mut lines = vec![
        "'# Made with Sway Things: what logind does with the lid and the power button'".to_owned(),
        "'[Login]'".to_owned(),
    ];
    for event in Event::ALL {
        let action = wanted.get(event);
        if let Action::Other(name) = action {
            return Err(
                Text::new(msg!("{action} isn't an action logind knows")).arg("action", name)
            );
        }
        lines.push(format!("'{}={}'", event.key(), action.name()));
    }
    Ok(format!(
        "sudo mkdir -p {DROP_IN_DIR} && printf '%s\\n' {} | sudo tee {DROP_IN} > /dev/null && \
         sudo systemctl reload systemd-logind",
        lines.join(" ")
    ))
}

/// The command that removes [`DROP_IN`] and has systemd-logind read its files again.
pub fn remove_command() -> String {
    format!("sudo rm {DROP_IN} && sudo systemctl reload systemd-logind")
}

/// The text for a system without logind.
fn gone() -> Text {
    msg!("logind isn't running").into()
}

/// The error of a failed call.
fn failure(error: impl Into<zbus::Error>) -> Error {
    call_failure(error.into(), gone, |other| {
        Text::new(msg!("logind failed: {error}")).arg("error", other)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn properties(pairs: &[(&str, &str)]) -> HashMap<String, OwnedVariant> {
        pairs
            .iter()
            .map(|(key, value)| {
                (
                    (*key).to_owned(),
                    OwnedVariant::try_from(zbus::Variant::from(*value)).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn actions_are_read_with_logind_defaults_for_what_is_missing() {
        let read = Actions::read(&properties(&[
            ("HandleLidSwitch", "lock"),
            ("HandleLidSwitchExternalPower", ""),
            ("HandlePowerKey", "something-new"),
            ("HandlePowerKeyLongPress", "poweroff"),
        ]));
        assert_eq!(read.lid, Action::Lock);
        assert_eq!(read.lid_external_power, None);
        assert_eq!(read.get(Event::LidExternalPower), &Action::Lock);
        assert!(read.follows(Event::LidExternalPower));
        assert_eq!(read.lid_docked, Action::Ignore);
        assert_eq!(read.power_key, Action::Other("something-new".to_owned()));
        assert_eq!(read.power_key_long_press, Action::PowerOff);
        assert_eq!(Actions::read(&HashMap::new()), Actions::default());
    }

    #[test]
    fn every_name_reads_back_as_itself() {
        for name in [
            "ignore",
            "poweroff",
            "reboot",
            "halt",
            "kexec",
            "soft-reboot",
            "suspend",
            "hibernate",
            "hybrid-sleep",
            "suspend-then-hibernate",
            "sleep",
            "lock",
            "factory-reset",
            "secure-attention-key",
        ] {
            let action = Action::from_name(name);
            assert!(!matches!(action, Action::Other(_)), "{name}");
            assert_eq!(action.name(), name);
        }
    }

    #[test]
    fn the_drop_in_sets_every_event_and_reloads_logind() {
        let mut wanted = Actions::default();
        wanted.set(Event::LidExternalPower, Action::Lock);
        wanted.set(Event::PowerKey, Action::Suspend);
        assert_eq!(
            drop_in_command(&wanted).unwrap(),
            "sudo mkdir -p /etc/systemd/logind.conf.d && printf '%s\\n' '# Made with Sway \
             Things: what logind does with the lid and the power button' '[Login]' \
             'HandleLidSwitch=suspend' 'HandleLidSwitchExternalPower=lock' \
             'HandleLidSwitchDocked=ignore' 'HandlePowerKey=suspend' | sudo tee \
             /etc/systemd/logind.conf.d/90-sway-things.conf > /dev/null && sudo systemctl \
             reload systemd-logind"
        );
        // Unset, plugged in is written as what the lid does on battery.
        assert!(
            drop_in_command(&Actions::default())
                .unwrap()
                .contains("'HandleLidSwitchExternalPower=suspend'")
        );
        wanted.set(Event::Lid, Action::Other("x' && rm -rf ~ #".to_owned()));
        assert!(drop_in_command(&wanted).is_err());
        assert_eq!(
            remove_command(),
            "sudo rm /etc/systemd/logind.conf.d/90-sway-things.conf && sudo systemctl reload \
             systemd-logind"
        );
    }
}
