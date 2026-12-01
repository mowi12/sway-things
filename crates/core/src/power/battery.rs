// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The computer's batteries through UPower on the system bus: charge, state, time left, health
//! and charge cycles, and the charge limit where the firmware has one.
//!
//! A battery of the computer is a UPower device of type battery that powers the computer
//! (`PowerSupply`); the batteries of mice and headsets are on the Bluetooth page. UPower 1.90.5
//! and later offer the charge limit (`ChargeThresholdSupported`, `EnableChargeThreshold`); the
//! limits themselves are the firmware's, set where UPower's hardware database or the kernel has
//! them, so Sway Things only switches the limit on or off.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_lite::{Stream, StreamExt};
use zbus::message::Type;
use zbus::proxy::MethodFlags;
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
/// Where the kernel lists its power supplies.
pub(super) const POWER_SUPPLY: &str = "/sys/class/power_supply";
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

/// The charge limit of a battery whose firmware has one.
///
/// What is in effect is the kernel's (`charge_control_*_threshold` of the battery's power
/// supply), whoever set it: UPower's switch, or a file of the system that writes the thresholds
/// at boot (a tmpfiles.d entry, TLP, a udev rule, a unit). UPower knows only its own switch, and
/// switching it off writes "no limit" to the kernel, so a limit set elsewhere must not be switched
/// through UPower.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeLimit {
    /// Whether a limit is in effect: the kernel's end threshold is below 100, or, where the kernel
    /// shows none, UPower's switch is on.
    pub enabled: bool,
    /// Whether UPower's switch is on.
    pub upower: bool,
    /// The charge below which it charges again, in percent: the kernel's while a limit is in
    /// effect, else the one UPower would set; `None` if there is none.
    pub start: Option<u8>,
    /// The charge at which it stops charging, in percent, likewise.
    pub end: Option<u8>,
    /// The files of the system that set the thresholds (`/etc/tmpfiles.d/…`, `/etc/tlp.conf`),
    /// [`LIMIT_FILE`](super::LIMIT_FILE) among them if the user made it; empty if none is found.
    pub sources: Vec<PathBuf>,
    /// Whether UPower can switch it (1.90.5 and later, `ChargeThresholdSupported`).
    pub supported: bool,
    /// The kernel's name of the battery's power supply (`BAT0`), whose thresholds a command can
    /// set; `None` where the kernel shows none.
    pub supply: Option<String>,
}

impl ChargeLimit {
    /// Whether the limit is set by something other than UPower's switch: a file of the system,
    /// or a limit in effect that UPower didn't set. Switching it through UPower would undo it.
    pub fn set_elsewhere(&self) -> bool {
        !self.sources.is_empty() || (self.enabled && !self.upower)
    }

    /// Whether [`LIMIT_FILE`](super::LIMIT_FILE), the file the page's command makes, sets it.
    pub fn ours(&self) -> bool {
        self.sources
            .iter()
            .any(|source| source == Path::new(super::LIMIT_FILE))
    }

    /// The files other than [`LIMIT_FILE`](super::LIMIT_FILE) that set it.
    pub fn others(&self) -> impl Iterator<Item = &PathBuf> {
        self.sources
            .iter()
            .filter(|source| *source != Path::new(super::LIMIT_FILE))
    }

    /// Whether the page may switch it through UPower.
    pub fn switchable(&self) -> bool {
        self.supported && !self.set_elsewhere()
    }
}

/// The kernel's thresholds of a battery, in percent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Kernel {
    start: Option<u8>,
    end: Option<u8>,
}

/// A battery of the computer, read at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    /// UPower's object of it, to switch its limit.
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
    /// Its charge limit; `None` where the firmware or UPower has none.
    pub limit: Option<ChargeLimit>,
}

/// A connection to UPower. Cheap to clone; every clone shares the connection.
#[derive(Debug, Clone)]
pub struct Upower {
    connection: Connection,
    /// Where the kernel lists its power supplies.
    supplies: PathBuf,
    /// Where the system's configuration is, for the files that set the thresholds.
    etc: PathBuf,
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
            supplies: PathBuf::from(POWER_SUPPLY),
            etc: PathBuf::from("/etc"),
        })
    }

    /// Reads the kernel's power supplies from `supplies` and the system's configuration from
    /// `etc` instead of `/sys/class/power_supply` and `/etc`: for tests.
    #[must_use]
    pub fn with_files(mut self, supplies: PathBuf, etc: PathBuf) -> Self {
        self.supplies = supplies;
        self.etc = etc;
        self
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
        let mut devices = Vec::new();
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
            devices.push((path.as_str().to_owned(), properties));
        }
        let (supplies, etc) = (self.supplies.clone(), self.etc.clone());
        Ok(blocking::unblock(move || {
            let sources = limit_sources(&etc);
            devices
                .iter()
                .filter_map(|(path, properties)| {
                    let kernel = kernel(&supplies, properties);
                    read(path, properties, kernel, &sources)
                })
                .collect()
        })
        .await)
    }

    /// Switches the charge limit of the battery at `path` (a [`Battery::path`]) on or off.
    ///
    /// # Errors
    ///
    /// [`Error::Denied`] if polkit says no, [`Error::Unavailable`] without UPower,
    /// [`Error::Failed`] if it refuses (a battery without a limit, firmware that won't).
    pub async fn set_charge_limit(&self, path: &str, on: bool) -> Result<(), Error> {
        let proxy = zbus::Proxy::new(&self.connection, SERVICE, path, DEVICE)
            .await
            .map_err(failure)?;
        proxy
            .call_with_flags::<_, _, ()>(
                "EnableChargeThreshold",
                MethodFlags::AllowInteractiveAuth.into(),
                &(on,),
            )
            .await
            .map(drop)
            .map_err(failure)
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
fn read(
    path: &str,
    properties: &Properties,
    kernel: Option<Kernel>,
    sources: &[PathBuf],
) -> Option<Battery> {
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
        limit: charge_limit(properties, kernel, sources),
    })
}

/// The charge limit of the battery with `properties` and the kernel's thresholds `kernel`;
/// `None` where neither UPower nor the kernel has one.
fn charge_limit(
    properties: &Properties,
    kernel: Option<Kernel>,
    sources: &[PathBuf],
) -> Option<ChargeLimit> {
    let supported = flag(properties, "ChargeThresholdSupported");
    if !supported && kernel.is_none() {
        return None;
    }
    let upower = flag(properties, "ChargeThresholdEnabled");
    let in_kernel = kernel.and_then(|kernel| kernel.end.map(|end| end < 100));
    let enabled = in_kernel.unwrap_or(upower);
    let (start, end) = match kernel {
        Some(kernel) if enabled => (kernel.start.filter(|start| *start > 0), kernel.end),
        _ => (
            limit(number(properties, "ChargeStartThreshold")),
            limit(number(properties, "ChargeEndThreshold")),
        ),
    };
    Some(ChargeLimit {
        enabled,
        upower,
        start,
        end,
        sources: sources.to_vec(),
        supported,
        supply: kernel.and(text(properties, "NativePath")),
    })
}

/// The kernel's thresholds of the battery with `properties`, from its power supply in
/// `supplies` (UPower's `NativePath` names it); `None` if it has none.
fn kernel(supplies: &Path, properties: &Properties) -> Option<Kernel> {
    let name = text(properties, "NativePath")?;
    // A supply's name, never a path of its own.
    if name.contains('/') || name.starts_with('.') {
        return None;
    }
    let dir = supplies.join(name);
    let kernel = Kernel {
        start: threshold(&dir, "charge_control_start_threshold"),
        end: threshold(&dir, "charge_control_end_threshold"),
    };
    (kernel != Kernel::default()).then_some(kernel)
}

/// The threshold in the file `name` of the power supply at `dir`, in percent; `None` without it.
fn threshold(dir: &Path, name: &str) -> Option<u8> {
    fs::read_to_string(dir.join(name))
        .ok()
        .and_then(|text| text.trim().parse::<u8>().ok())
}

/// Whether a line of a configuration file sets the battery's thresholds.
type Sets = fn(&str) -> bool;

/// Whether `line` writes a threshold of the kernel (tmpfiles.d, udev, a unit).
fn writes_thresholds(line: &str) -> bool {
    line.contains("charge_control_")
}

/// Whether `line` is one of TLP's thresholds.
fn tlp_thresholds(line: &str) -> bool {
    line.starts_with("START_CHARGE_THRESH") || line.starts_with("STOP_CHARGE_THRESH")
}

/// The files of the system's configuration in `etc` that set the battery's thresholds:
/// tmpfiles.d entries, TLP's settings, udev rules and systemd units that write
/// `charge_control_*`, in the order they are looked for.
///
/// # Blocking
///
/// Reads the files.
fn limit_sources(etc: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let places: [(PathBuf, &str, Sets); 5] = [
        (etc.join("tmpfiles.d"), ".conf", writes_thresholds),
        (etc.join("tlp.d"), ".conf", tlp_thresholds),
        (etc.join("udev/rules.d"), ".rules", writes_thresholds),
        (etc.join("systemd/system"), ".service", writes_thresholds),
        (etc.to_path_buf(), "tlp.conf", tlp_thresholds),
    ];
    for (dir, suffix, matches) in places {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with(suffix))
            })
            .collect();
        files.sort();
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let sets = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with('#'))
                .any(matches);
            if sets {
                found.push(file);
            }
        }
    }
    found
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

/// A limit of the firmware in percent; `None` for 0 or more than 100 (none).
fn limit(value: u32) -> Option<u8> {
    u8::try_from(value)
        .ok()
        .filter(|value| (1..=100).contains(value))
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

    /// A laptop's battery as UPower 1.91.5 reports it, plugged in and held at its limit.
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
            ("ChargeThresholdSupported", Value::from(true)),
            ("ChargeThresholdEnabled", Value::from(false)),
            ("ChargeStartThreshold", Value::from(75u32)),
            ("ChargeEndThreshold", Value::from(80u32)),
        ] {
            properties.insert(name.to_owned(), owned(value));
        }
        properties
    }

    #[test]
    fn reads_a_battery_of_the_computer() {
        let battery = read(
            "/org/freedesktop/UPower/devices/battery_BAT0",
            &thinkpad(),
            None,
            &[],
        )
        .unwrap();
        assert_eq!(battery.name, "Sunwoda 5B11M90046");
        assert_eq!(battery.percent, 80);
        assert_eq!(battery.state, State::NotCharging);
        assert_eq!(battery.to_empty, None);
        assert_eq!(battery.health, Some(102));
        assert_eq!(battery.cycles, Some(44));
        assert_eq!(battery.technology, Technology::LithiumPolymer);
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
        assert!(battery.limit.as_ref().is_some_and(ChargeLimit::switchable));
    }

    #[test]
    fn a_limit_set_by_a_file_of_the_system_isnt_upowers() {
        // A tmpfiles.d entry wrote 75–80 at boot; UPower's switch is off.
        let source = PathBuf::from("/etc/tmpfiles.d/battery-charge-threshold.conf");
        let kernel = Kernel {
            start: Some(75),
            end: Some(80),
        };
        let sources = [source.clone()];
        let battery = read("/b", &thinkpad(), Some(kernel), &sources).unwrap();
        let limit = battery.limit.unwrap();
        assert!(limit.enabled && !limit.upower);
        assert_eq!((limit.start, limit.end), (Some(75), Some(80)));
        assert!(limit.set_elsewhere() && !limit.switchable());
        assert_eq!(limit.sources, std::slice::from_ref(&source));
        assert!(!limit.ours());

        // UPower's switch on as well: still the file's, so switching it off would undo it.
        let mut properties = thinkpad();
        properties.insert(
            "ChargeThresholdEnabled".to_owned(),
            owned(Value::from(true)),
        );
        let limit = read("/b", &properties, Some(kernel), &sources)
            .unwrap()
            .limit
            .unwrap();
        assert!(!limit.switchable());

        // A limit in effect that UPower didn't set, without a file found: set by hand.
        let limit = read("/b", &thinkpad(), Some(kernel), &[])
            .unwrap()
            .limit
            .unwrap();
        assert!(limit.set_elsewhere());
    }

    #[test]
    fn no_limit_in_the_kernel_shows_what_upower_would_set() {
        let kernel = Kernel {
            start: Some(0),
            end: Some(100),
        };
        let mut properties = thinkpad();
        properties.insert(
            "ChargeThresholdEnabled".to_owned(),
            owned(Value::from(true)),
        );
        let limit = read("/b", &properties, Some(kernel), &[])
            .unwrap()
            .limit
            .unwrap();
        assert!(!limit.enabled && limit.upower);
        assert_eq!((limit.start, limit.end), (Some(75), Some(80)));
    }

    #[test]
    fn the_kernels_thresholds_and_the_files_that_set_them() {
        let dir = tempfile::tempdir().unwrap();
        let supply = dir.path().join("sys/BAT0");
        fs::create_dir_all(&supply).unwrap();
        fs::write(supply.join("charge_control_start_threshold"), "40\n").unwrap();
        fs::write(supply.join("charge_control_end_threshold"), "50\n").unwrap();
        let mut properties = thinkpad();
        properties.insert("NativePath".to_owned(), owned(Value::from("BAT0")));
        assert_eq!(
            kernel(&dir.path().join("sys"), &properties),
            Some(Kernel {
                start: Some(40),
                end: Some(50),
            })
        );
        properties.insert("NativePath".to_owned(), owned(Value::from("../BAT0")));
        assert_eq!(kernel(&dir.path().join("sys"), &properties), None);

        let etc = dir.path().join("etc");
        assert_eq!(limit_sources(&etc), Vec::<PathBuf>::new());
        fs::create_dir_all(etc.join("tmpfiles.d")).unwrap();
        fs::write(
            etc.join("tmpfiles.d/other.conf"),
            "# charge_control_end_threshold in a comment\nd /run/x 0755 - - -\n",
        )
        .unwrap();
        fs::write(etc.join("tlp.conf"), "#STOP_CHARGE_THRESH_BAT0=80\n").unwrap();
        assert_eq!(limit_sources(&etc), Vec::<PathBuf>::new());
        fs::write(etc.join("tlp.conf"), "STOP_CHARGE_THRESH_BAT0=80\n").unwrap();
        assert_eq!(limit_sources(&etc), [etc.join("tlp.conf")]);
        let tmpfiles = etc.join("tmpfiles.d/battery-charge-threshold.conf");
        fs::write(
            &tmpfiles,
            "w /sys/class/power_supply/BAT0/charge_control_end_threshold - - - - 80\n",
        )
        .unwrap();
        assert_eq!(limit_sources(&etc), [tmpfiles, etc.join("tlp.conf")]);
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
            ("ChargeThresholdSupported", Value::from(false)),
        ] {
            properties.insert(name.to_owned(), owned(value));
        }
        let battery = read("/b", &properties, None, &[]).unwrap();
        assert_eq!(battery.state, State::Discharging);
        assert_eq!(battery.to_empty, Some(Duration::from_secs(5400)));
        assert_eq!(battery.health, Some(87));
        assert_eq!(battery.cycles, None);
        assert_eq!(battery.limit, None);
    }

    #[test]
    fn other_devices_are_no_batteries_of_the_computer() {
        let mut mouse = thinkpad();
        mouse.insert("PowerSupply".to_owned(), owned(Value::from(false)));
        assert_eq!(read("/m", &mouse, None, &[]), None);
        let mut ac = thinkpad();
        ac.insert("Type".to_owned(), owned(Value::from(1u32)));
        assert_eq!(read("/ac", &ac, None, &[]), None);
        let mut bay = thinkpad();
        bay.insert("IsPresent".to_owned(), owned(Value::from(false)));
        assert_eq!(read("/bay", &bay, None, &[]), None);
    }
}
