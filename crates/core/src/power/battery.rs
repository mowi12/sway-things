// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The computer's batteries through UPower on the system bus: charge, state, time left, health
//! and charge cycles.
//!
//! A battery of the computer is a UPower device of type battery that powers the computer
//! (`PowerSupply`); the batteries of mice and headsets are on the Bluetooth page.

use std::time::Duration;

use futures_lite::{Stream, StreamExt};
use zbus::message::Type;
use zbus::zvariant::OwnedObjectPath;
use zbus::{Connection, MatchRule, MessageStream};

use super::{Bus, Error, call_failure, connect};
use crate::dbus::{Properties, flag, number, text};
use crate::i18n::Text;
use crate::msg;

/// UPower's bus name.
const SERVICE: &str = "org.freedesktop.UPower";
/// Its main object, which lists the devices and reports new and removed ones.
const PATH: &str = "/org/freedesktop/UPower";
/// Where its devices are.
const DEVICES: &str = "/org/freedesktop/UPower/devices";
/// The interface of a device.
const DEVICE: &str = "org.freedesktop.UPower.Device";
/// The standard interface for properties.
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// UPower's device type of a battery.
const TYPE_BATTERY: u32 = 2;

/// Whether a battery charges.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    /// UPower doesn't know.
    #[default]
    Unknown,
    /// It charges.
    Charging,
    /// The computer runs on it.
    Discharging,
    /// It is empty.
    Empty,
    /// It is full and the charger is plugged in.
    Full,
    /// The charger is plugged in but it doesn't charge: held at the charge limit, or waiting.
    NotCharging,
}

impl State {
    /// UPower's `State`.
    fn from_upower(value: u32) -> Self {
        match value {
            1 => Self::Charging,
            2 | 6 => Self::Discharging,
            3 => Self::Empty,
            4 => Self::Full,
            5 => Self::NotCharging,
            _ => Self::Unknown,
        }
    }

    /// The state in plain words.
    pub fn title(self) -> crate::i18n::Msg {
        match self {
            Self::Unknown => msg!("Unknown"),
            Self::Charging => msg!("Charging"),
            Self::Discharging => msg!("On battery"),
            Self::Empty => msg!("Empty"),
            Self::Full => msg!("Fully charged"),
            Self::NotCharging => msg!("Plugged in, not charging"),
        }
    }
}

/// What a battery is made of.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Technology {
    /// UPower doesn't know.
    #[default]
    Unknown,
    /// Lithium ion.
    LithiumIon,
    /// Lithium polymer.
    LithiumPolymer,
    /// Lithium iron phosphate.
    LithiumIronPhosphate,
    /// Lead acid.
    LeadAcid,
    /// Nickel cadmium.
    NickelCadmium,
    /// Nickel metal hydride.
    NickelMetalHydride,
}

impl Technology {
    /// UPower's `Technology`.
    fn from_upower(value: u32) -> Self {
        match value {
            1 => Self::LithiumIon,
            2 => Self::LithiumPolymer,
            3 => Self::LithiumIronPhosphate,
            4 => Self::LeadAcid,
            5 => Self::NickelCadmium,
            6 => Self::NickelMetalHydride,
            _ => Self::Unknown,
        }
    }

    /// Its name, to show; `None` if unknown.
    pub fn title(self) -> Option<crate::i18n::Msg> {
        Some(match self {
            Self::Unknown => return None,
            Self::LithiumIon => msg!("Lithium ion"),
            Self::LithiumPolymer => msg!("Lithium polymer"),
            Self::LithiumIronPhosphate => msg!("Lithium iron phosphate"),
            Self::LeadAcid => msg!("Lead acid"),
            Self::NickelCadmium => msg!("Nickel cadmium"),
            Self::NickelMetalHydride => msg!("Nickel metal hydride"),
        })
    }
}

/// A battery of the computer, read at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    /// UPower's object of it.
    pub path: String,
    /// Its maker and model (untrusted, cleaned); empty if UPower has neither.
    pub name: String,
    /// How full it is, 0 to 100.
    pub percent: u8,
    /// Whether it charges.
    pub state: State,
    /// How long it lasts at the current rate, while discharging; `None` if UPower doesn't say.
    pub to_empty: Option<Duration>,
    /// How long until it is full, while charging; `None` if UPower doesn't say.
    pub to_full: Option<Duration>,
    /// How much it holds when full, against when new, in percent; `None` without the numbers.
    /// More than 100 for a battery that holds more than its design says.
    pub health: Option<u8>,
    /// How many times it was charged fully, as its firmware counts; `None` if it doesn't.
    pub cycles: Option<u32>,
    /// What it is made of.
    pub technology: Technology,
}

/// A connection to UPower. Cheap to clone; every clone shares the connection.
#[derive(Debug, Clone)]
pub struct Upower {
    connection: Connection,
}

impl Upower {
    /// Connects to `bus`. Succeeds while UPower isn't running too: the bus starts it on the
    /// first call.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without the bus.
    pub async fn connect(bus: &Bus) -> Result<Self, Error> {
        Ok(Self {
            connection: connect(bus, gone).await?,
        })
    }

    /// The computer's batteries, by their objects; empty on a computer without one.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without UPower, [`Error::Failed`] if it doesn't answer.
    pub async fn batteries(&self) -> Result<Vec<Battery>, Error> {
        let reply = self
            .connection
            .call_method(Some(SERVICE), PATH, Some(SERVICE), "EnumerateDevices", &())
            .await
            .map_err(failure)?;
        let mut paths: Vec<OwnedObjectPath> = reply.body().deserialize().map_err(failure)?;
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        let mut batteries = Vec::new();
        for path in paths {
            let reply = self
                .connection
                .call_method(
                    Some(SERVICE),
                    path.as_str(),
                    Some(PROPERTIES),
                    "GetAll",
                    &(DEVICE,),
                )
                .await;
            // A device that went away in between is no battery any more.
            let Ok(reply) = reply else { continue };
            let Ok(properties) = reply.body().deserialize::<Properties>() else {
                continue;
            };
            if let Some(battery) = read(path.as_str(), &properties) {
                batteries.push(battery);
            }
        }
        Ok(batteries)
    }

    /// A stream that yields whenever a device changes, comes or goes, and when UPower starts or
    /// stops.
    ///
    /// # Errors
    ///
    /// [`Error::Failed`] if the bus doesn't take the match rules.
    pub async fn changes(&self) -> Result<impl Stream<Item = ()> + Unpin + use<>, Error> {
        let changed = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(PROPERTIES)
            .and_then(|rule| rule.member("PropertiesChanged"))
            .and_then(|rule| rule.path_namespace(DEVICES))
            .map_err(failure)?
            .build();
        let devices = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SERVICE)
            .and_then(|rule| rule.path(PATH))
            .map_err(failure)?
            .build();
        let owner = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")
            .and_then(|rule| rule.interface("org.freedesktop.DBus"))
            .and_then(|rule| rule.member("NameOwnerChanged"))
            .and_then(|rule| rule.add_arg(SERVICE))
            .map_err(failure)?
            .build();
        let mut streams = Vec::with_capacity(3);
        for rule in [changed, devices, owner] {
            streams.push(
                MessageStream::for_match_rule(rule, &self.connection, None)
                    .await
                    .map_err(failure)?,
            );
        }
        let [a, b, c]: [MessageStream; 3] = streams
            .try_into()
            .map_err(|_| Error::Failed(Text::data("match rules")))?;
        Ok(a.or(b).or(c).filter_map(|message| message.ok().map(drop)))
    }
}

/// The battery at `path` with `properties`; `None` for a device that isn't one of the
/// computer's batteries, or isn't there (an empty bay).
fn read(path: &str, properties: &Properties) -> Option<Battery> {
    if number(properties, "Type") != TYPE_BATTERY
        || !flag(properties, "PowerSupply")
        || !flag(properties, "IsPresent")
    {
        return None;
    }
    let name = [text(properties, "Vendor"), text(properties, "Model")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    Some(Battery {
        path: path.to_owned(),
        name,
        percent: percent(real(properties, "Percentage")),
        state: State::from_upower(number(properties, "State")),
        to_empty: seconds(properties, "TimeToEmpty"),
        to_full: seconds(properties, "TimeToFull"),
        health: health(properties),
        cycles: properties
            .get("ChargeCycles")
            .and_then(|value| i32::try_from(value).ok())
            .and_then(|cycles| u32::try_from(cycles).ok()),
        technology: Technology::from_upower(number(properties, "Technology")),
    })
}

/// The number property `name` with a fraction; 0 if missing.
fn real(properties: &Properties, name: &str) -> f64 {
    properties
        .get(name)
        .and_then(|value| f64::try_from(value).ok())
        .unwrap_or(0.0)
}

/// `value` as a whole percent, 0 to 100.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=100 first"
)]
fn percent(value: f64) -> u8 {
    value.round().clamp(0.0, 100.0) as u8
}

/// The time in seconds `name` (`x`); `None` if 0 (UPower doesn't know) or missing.
fn seconds(properties: &Properties, name: &str) -> Option<Duration> {
    properties
        .get(name)
        .and_then(|value| i64::try_from(value).ok())
        .and_then(|seconds| u64::try_from(seconds).ok())
        .filter(|seconds| *seconds > 0)
        .map(Duration::from_secs)
}

/// The battery's capacity when full against when new, in percent. UPower's `Capacity` caps it at
/// 100, so it is worked out from the energies where both are there.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first"
)]
fn health(properties: &Properties) -> Option<u8> {
    let full = real(properties, "EnergyFull");
    let design = real(properties, "EnergyFullDesign");
    let ratio = if full > 0.0 && design > 0.0 {
        full / design * 100.0
    } else {
        real(properties, "Capacity")
    };
    (ratio > 0.0).then(|| ratio.round().clamp(0.0, 255.0) as u8)
}

/// The text for a system without UPower.
fn gone() -> Text {
    msg!("UPower isn't running").into()
}

/// The error of a failed call.
fn failure(error: impl Into<zbus::Error>) -> Error {
    call_failure(error.into(), gone, |other| {
        Text::new(msg!("UPower failed: {error}")).arg("error", other)
    })
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::{OwnedValue, Value};

    use super::*;

    fn owned(value: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    /// A laptop's battery as UPower 1.91.5 reports it, plugged in and not charging.
    fn thinkpad() -> Properties {
        let mut properties = Properties::new();
        for (name, value) in [
            ("Type", Value::from(2u32)),
            ("PowerSupply", Value::from(true)),
            ("IsPresent", Value::from(true)),
            ("Vendor", Value::from("Sunwoda")),
            ("Model", Value::from("5B11M90046\n")),
            ("Percentage", Value::from(80.0)),
            ("State", Value::from(5u32)),
            ("TimeToEmpty", Value::from(0i64)),
            ("TimeToFull", Value::from(0i64)),
            ("EnergyFull", Value::from(65.52)),
            ("EnergyFullDesign", Value::from(64.0)),
            ("Capacity", Value::from(100.0)),
            ("ChargeCycles", Value::from(44i32)),
            ("Technology", Value::from(2u32)),
        ] {
            properties.insert(name.to_owned(), owned(value));
        }
        properties
    }

    #[test]
    fn reads_a_battery_of_the_computer() {
        let battery = read("/org/freedesktop/UPower/devices/battery_BAT0", &thinkpad()).unwrap();
        assert_eq!(battery.name, "Sunwoda 5B11M90046");
        assert_eq!(battery.percent, 80);
        assert_eq!(battery.state, State::NotCharging);
        assert_eq!(battery.to_empty, None);
        assert_eq!(battery.health, Some(102));
        assert_eq!(battery.cycles, Some(44));
        assert_eq!(battery.technology, Technology::LithiumPolymer);
    }

    #[test]
    fn leaves_out_what_the_battery_doesnt_report() {
        let mut properties = thinkpad();
        for (name, value) in [
            ("State", Value::from(2u32)),
            ("TimeToEmpty", Value::from(5400i64)),
            ("EnergyFull", Value::from(0.0)),
            ("Capacity", Value::from(87.4)),
            ("ChargeCycles", Value::from(-1i32)),
        ] {
            properties.insert(name.to_owned(), owned(value));
        }
        let battery = read("/b", &properties).unwrap();
        assert_eq!(battery.state, State::Discharging);
        assert_eq!(battery.to_empty, Some(Duration::from_secs(5400)));
        assert_eq!(battery.health, Some(87));
        assert_eq!(battery.cycles, None);
    }

    #[test]
    fn other_devices_are_no_batteries_of_the_computer() {
        let mut mouse = thinkpad();
        mouse.insert("PowerSupply".to_owned(), owned(Value::from(false)));
        assert_eq!(read("/m", &mouse), None);
        let mut ac = thinkpad();
        ac.insert("Type".to_owned(), owned(Value::from(1u32)));
        assert_eq!(read("/ac", &ac), None);
        let mut bay = thinkpad();
        bay.insert("IsPresent".to_owned(), owned(Value::from(false)));
        assert_eq!(read("/bay", &bay), None);
    }
}
