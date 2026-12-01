// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! power-profiles-daemon on the system bus: the active profile, the ones the computer offers,
//! why performance is degraded, the apps that hold a profile, and whether the daemon saves power
//! on battery by itself. tuned-ppd offers the same interface.
//!
//! power-profiles-daemon 0.20 and later own `org.freedesktop.UPower.PowerProfiles`; older ones,
//! and newer ones for old clients, `net.hadess.PowerProfiles`. The newer name is asked first.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use futures_lite::{Stream, StreamExt};
use zbus::message::Type;
use zbus::proxy::MethodFlags;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

use super::{Bus, Error, call_failure, connect};
use crate::dbus::{Properties, text};
use crate::i18n::Text;
use crate::msg;

/// The standard interface for properties.
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Where the daemon is: its bus name, which is also its interface, and its object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Names {
    service: &'static str,
    path: &'static str,
}

/// The names of power-profiles-daemon, newest first.
const NAMES: [Names; 2] = [
    Names {
        service: "org.freedesktop.UPower.PowerProfiles",
        path: "/org/freedesktop/UPower/PowerProfiles",
    },
    Names {
        service: "net.hadess.PowerProfiles",
        path: "/net/hadess/PowerProfiles",
    },
];

/// A power profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Saves power: lower performance, cooler and quieter.
    PowerSaver,
    /// The default.
    Balanced,
    /// Full performance; not on every computer.
    Performance,
}

impl Profile {
    /// Every profile, from the least power to the most.
    pub const ALL: [Self; 3] = [Self::PowerSaver, Self::Balanced, Self::Performance];

    /// The daemon's name of the profile, as `powerprofilesctl` takes it.
    pub fn id(self) -> &'static str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    /// The profile named `id`; `None` for a name the daemon doesn't define.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|profile| profile.id() == id)
    }

    /// The profile's name, to show.
    pub fn title(self) -> crate::i18n::Msg {
        match self {
            Self::PowerSaver => msg!("Power Saver"),
            Self::Balanced => msg!("Balanced"),
            Self::Performance => msg!("Performance"),
        }
    }

    /// What the profile does, to show under its name.
    pub fn description(self) -> crate::i18n::Msg {
        match self {
            Self::PowerSaver => msg!("Lower performance and longer battery life"),
            Self::Balanced => msg!("Standard performance and power use"),
            Self::Performance => msg!("High performance and power use"),
        }
    }
}

/// An app that holds a profile while it runs, as a game holds _Performance_.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    /// The profile it holds.
    pub profile: Option<Profile>,
    /// Its application ID, as it gave it (untrusted).
    pub app: String,
    /// Why, as it said (untrusted).
    pub reason: String,
}

/// What the daemon reports, read at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profiles {
    /// The active profile; `None` for a name the daemon doesn't define.
    pub active: Option<Profile>,
    /// The profiles the computer offers, from the least power to the most.
    pub available: Vec<Profile>,
    /// Why _Performance_ runs below full speed (`lap-detected`, `high-operating-temperature`);
    /// `None` while it doesn't.
    pub degraded: Option<String>,
    /// The apps that hold a profile.
    pub holds: Vec<Hold>,
    /// Whether the daemon saves power by itself while on battery; `None` for a daemon without
    /// the setting (before 0.30).
    pub battery_aware: Option<bool>,
}

impl Profiles {
    /// Why _Performance_ runs below full speed, in plain words.
    pub fn degraded_text(&self) -> Option<Text> {
        self.degraded.as_deref().map(degraded_text)
    }
}

/// `reason`, a reason of the daemon for degraded performance, in plain words; one it doesn't
/// document as it is.
pub fn degraded_text(reason: &str) -> Text {
    match reason {
        "lap-detected" => {
            msg!("Performance is reduced because the computer is on your lap.").into()
        }
        "high-operating-temperature" => {
            msg!("Performance is reduced because the computer is too hot.").into()
        }
        other => Text::new(msg!("Performance is reduced: {reason}.")).arg("reason", other),
    }
}

/// A connection to power-profiles-daemon. Cheap to clone; every clone shares the connection.
#[derive(Debug, Clone)]
pub struct PowerProfiles {
    connection: Connection,
    /// Which of [`NAMES`] answered last; the newest until one has.
    names: Arc<Mutex<usize>>,
}

impl PowerProfiles {
    /// Connects to `bus`. Succeeds while the daemon isn't running too: the bus starts it on the
    /// first call.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without the bus.
    pub async fn connect(bus: &Bus) -> Result<Self, Error> {
        Ok(Self {
            connection: connect(bus, gone).await?,
            names: Arc::new(Mutex::new(0)),
        })
    }

    /// The names that answered last.
    fn names(&self) -> Names {
        let index = *self.names.lock().unwrap_or_else(PoisonError::into_inner);
        NAMES.get(index).copied().unwrap_or(NAMES[0])
    }

    /// The profiles, read at once.
    ///
    /// # Errors
    ///
    /// [`Error::Unavailable`] without the daemon, [`Error::Failed`] if it doesn't answer.
    pub async fn profiles(&self) -> Result<Profiles, Error> {
        let first = *self.names.lock().unwrap_or_else(PoisonError::into_inner);
        let mut last = Error::Unavailable(gone());
        for offset in 0..NAMES.len() {
            let index = (first + offset) % NAMES.len();
            let names = NAMES[index];
            match self.properties(names).await {
                Ok(properties) => {
                    *self.names.lock().unwrap_or_else(PoisonError::into_inner) = index;
                    return Ok(read(&properties));
                }
                Err(error @ Error::Unavailable(_)) => last = error,
                Err(error) => return Err(error),
            }
        }
        Err(last)
    }

    /// Switches to `profile`.
    ///
    /// # Errors
    ///
    /// [`Error::Denied`] if polkit says no, [`Error::Unavailable`] without the daemon,
    /// [`Error::Failed`] if it refuses (a profile the computer doesn't offer).
    pub async fn set_profile(&self, profile: Profile) -> Result<(), Error> {
        self.set("ActiveProfile", Value::from(profile.id())).await
    }

    /// Turns saving power on battery on or off.
    ///
    /// # Errors
    ///
    /// As [`PowerProfiles::set_profile`]; also [`Error::Failed`] for a daemon without it.
    pub async fn set_battery_aware(&self, on: bool) -> Result<(), Error> {
        self.set("BatteryAware", Value::from(on)).await
    }

    /// The daemon's properties at `names`.
    async fn properties(&self, names: Names) -> Result<Properties, Error> {
        let reply = self
            .connection
            .call_method(
                Some(names.service),
                names.path,
                Some(PROPERTIES),
                "GetAll",
                &(names.service,),
            )
            .await
            .map_err(failure)?;
        reply.body().deserialize().map_err(failure)
    }

    /// Sets the property `name` to `value`, allowing polkit to ask.
    async fn set(&self, name: &str, value: Value<'_>) -> Result<(), Error> {
        let names = self.names();
        let proxy = zbus::Proxy::new(&self.connection, names.service, names.path, PROPERTIES)
            .await
            .map_err(failure)?;
        proxy
            .call_with_flags::<_, _, ()>(
                "Set",
                MethodFlags::AllowInteractiveAuth.into(),
                &(names.service, name, value),
            )
            .await
            .map(drop)
            .map_err(failure)
    }

    /// A stream that yields whenever the daemon's properties change, made here or elsewhere
    /// (`powerprofilesctl`, a key, a bar), and when it starts or stops.
    ///
    /// # Errors
    ///
    /// [`Error::Failed`] if the bus doesn't take the match rules.
    pub async fn changes(&self) -> Result<impl Stream<Item = ()> + Unpin + use<>, Error> {
        let [newest, oldest] = NAMES;
        let [a, b] = self.watch(newest).await?;
        let [c, d] = self.watch(oldest).await?;
        Ok(a.or(b)
            .or(c)
            .or(d)
            .filter_map(|message| message.ok().map(drop)))
    }

    /// The streams of the property changes at `names` and of its owner coming and going.
    async fn watch(&self, names: Names) -> Result<[MessageStream; 2], Error> {
        let changed = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(PROPERTIES)
            .and_then(|rule| rule.member("PropertiesChanged"))
            .and_then(|rule| rule.path(names.path))
            .map_err(failure)?
            .build();
        let owner = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender("org.freedesktop.DBus")
            .and_then(|rule| rule.interface("org.freedesktop.DBus"))
            .and_then(|rule| rule.member("NameOwnerChanged"))
            .and_then(|rule| rule.add_arg(names.service))
            .map_err(failure)?
            .build();
        Ok([
            MessageStream::for_match_rule(changed, &self.connection, None)
                .await
                .map_err(failure)?,
            MessageStream::for_match_rule(owner, &self.connection, None)
                .await
                .map_err(failure)?,
        ])
    }
}

/// The profiles in `properties`.
fn read(properties: &Properties) -> Profiles {
    let offered: Vec<Profile> = list(properties, "Profiles")
        .iter()
        .filter_map(|entry| text(entry, "Profile"))
        .filter_map(|id| Profile::from_id(&id))
        .collect();
    let available = Profile::ALL
        .into_iter()
        .filter(|profile| offered.contains(profile))
        .collect();
    Profiles {
        active: text(properties, "ActiveProfile").and_then(|id| Profile::from_id(&id)),
        available,
        degraded: text(properties, "PerformanceDegraded"),
        holds: list(properties, "ActiveProfileHolds")
            .iter()
            .map(|entry| Hold {
                profile: text(entry, "Profile").and_then(|id| Profile::from_id(&id)),
                app: text(entry, "ApplicationId").unwrap_or_default(),
                reason: text(entry, "Reason").unwrap_or_default(),
            })
            .collect(),
        battery_aware: properties
            .get("BatteryAware")
            .and_then(|value| bool::try_from(value).ok()),
    }
}

/// The list of dictionaries `name` (`aa{sv}`); empty if missing.
fn list(properties: &Properties, name: &str) -> Vec<Properties> {
    properties
        .get(name)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<HashMap<String, OwnedValue>>::try_from(value).ok())
        .unwrap_or_default()
}

/// The text for a system without the daemon.
fn gone() -> Text {
    msg!("power-profiles-daemon isn't running").into()
}

/// The error of a failed call.
fn failure(error: impl Into<zbus::Error>) -> Error {
    call_failure(error.into(), gone, |other| {
        Text::new(msg!("power-profiles-daemon failed: {error}")).arg("error", other)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pairs: &[(&str, &str)]) -> Value<'static> {
        let map: HashMap<String, Value<'static>> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), Value::from((*value).to_owned())))
            .collect();
        Value::from(map)
    }

    fn owned(value: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    #[test]
    fn reads_what_the_daemon_reports() {
        let mut properties = Properties::new();
        properties.insert("ActiveProfile".to_owned(), owned(Value::from("balanced")));
        properties.insert(
            "Profiles".to_owned(),
            owned(Value::from(vec![
                entry(&[("Profile", "performance"), ("Driver", "platform_profile")]),
                entry(&[("Profile", "power-saver")]),
                entry(&[("Profile", "balanced")]),
                entry(&[("Profile", "turbo")]),
            ])),
        );
        properties.insert(
            "PerformanceDegraded".to_owned(),
            owned(Value::from("lap-detected")),
        );
        properties.insert(
            "ActiveProfileHolds".to_owned(),
            owned(Value::from(vec![entry(&[
                ("Profile", "performance"),
                ("ApplicationId", "com.example.Game\n"),
                ("Reason", "Playing"),
            ])])),
        );
        let profiles = read(&properties);
        assert_eq!(profiles.active, Some(Profile::Balanced));
        assert_eq!(profiles.available, Profile::ALL.to_vec());
        assert_eq!(profiles.degraded.as_deref(), Some("lap-detected"));
        assert_eq!(
            profiles.holds,
            [Hold {
                profile: Some(Profile::Performance),
                app: "com.example.Game".to_owned(),
                reason: "Playing".to_owned(),
            }]
        );
        assert_eq!(profiles.battery_aware, None);
    }

    #[test]
    fn without_performance_and_with_battery_awareness() {
        let mut properties = Properties::new();
        properties.insert(
            "ActiveProfile".to_owned(),
            owned(Value::from("power-saver")),
        );
        properties.insert(
            "Profiles".to_owned(),
            owned(Value::from(vec![
                entry(&[("Profile", "power-saver")]),
                entry(&[("Profile", "balanced")]),
            ])),
        );
        properties.insert("PerformanceDegraded".to_owned(), owned(Value::from("")));
        properties.insert("BatteryAware".to_owned(), owned(Value::from(true)));
        let profiles = read(&properties);
        assert_eq!(profiles.available, [Profile::PowerSaver, Profile::Balanced]);
        assert_eq!(profiles.degraded, None);
        assert_eq!(profiles.battery_aware, Some(true));
    }

    #[test]
    fn profiles_by_their_names() {
        for profile in Profile::ALL {
            assert_eq!(Profile::from_id(profile.id()), Some(profile));
        }
        assert_eq!(Profile::from_id("turbo"), None);
        assert_eq!(
            degraded_text("high-operating-temperature").english(),
            "Performance is reduced because the computer is too hot."
        );
        assert_eq!(
            degraded_text("something-new").english(),
            "Performance is reduced: something-new."
        );
    }
}
