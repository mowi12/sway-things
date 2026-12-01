// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A stand-in for power-profiles-daemon, UPower and logind, for tests: python-dbusmock's
//! `upower_power_profiles_daemon` template (or `power_profiles_daemon`, the old bus name), its
//! `upower` template and its `logind` template on a private bus, with methods to add batteries,
//! change properties and refuse changes as polkit does. Built with the `test-support` feature.
//!
//! It needs `dbus-daemon` and python-dbusmock (`python3 -m dbusmock`), which the integration
//! containers have; the tests that use it are ignored by a plain `cargo test`.

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use async_io::Timer;
use tempfile::TempDir;
use zbus::Connection;
use zbus::names::BusName;
use zbus::zvariant::{DynamicType, ObjectPath, Value};

use super::Bus;

/// The interface dbusmock puts on every object.
const DBUS_MOCK: &str = "org.freedesktop.DBus.Mock";
/// UPower's bus name and main object.
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
/// The interface of a UPower device.
const UPOWER_DEVICE: &str = "org.freedesktop.UPower.Device";
/// logind's bus name, main object and its interface.
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";

/// Which bus name the daemon's stand-in owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daemon {
    /// `org.freedesktop.UPower.PowerProfiles`, of power-profiles-daemon 0.20 and later.
    Current,
    /// `net.hadess.PowerProfiles`, of older ones.
    Old,
}

impl Daemon {
    /// The template, bus name and object.
    fn names(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Current => (
                "upower_power_profiles_daemon",
                "org.freedesktop.UPower.PowerProfiles",
                "/org/freedesktop/UPower/PowerProfiles",
            ),
            Self::Old => (
                "power_profiles_daemon",
                "net.hadess.PowerProfiles",
                "/net/hadess/PowerProfiles",
            ),
        }
    }
}

/// The error of a stand-in.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// A private bus with the stand-ins on it. Stops them when dropped.
#[derive(Debug)]
pub struct StandIn {
    address: String,
    connection: Connection,
    daemon: Child,
    profiles: Option<(Daemon, Child)>,
    upower: Option<Child>,
    logind: Option<Child>,
    dir: TempDir,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop_profiles();
        self.stop_upower();
        if let Some(mut child) = self.logind.take() {
            crate::child::end(&mut child);
        }
        crate::child::end(&mut self.daemon);
    }
}

impl StandIn {
    /// Starts a bus, without a stand-in on it yet.
    ///
    /// # Errors
    ///
    /// If `dbus-daemon` is missing.
    pub async fn start() -> Result<Self, Error> {
        let crate::dbus::TestBus {
            dir,
            address,
            daemon,
            connection,
        } = crate::dbus::TestBus::start().await?;
        Ok(Self {
            address,
            connection,
            daemon,
            profiles: None,
            upower: None,
            logind: None,
            dir,
        })
    }

    /// The bus, for [`super::PowerProfiles::connect`] and [`super::Upower::connect`].
    pub fn bus(&self) -> Bus {
        Bus::Address(self.address.clone())
    }

    /// Starts power-profiles-daemon's stand-in (again) under `daemon`'s name, with the three
    /// profiles and _Balanced_ active.
    ///
    /// # Errors
    ///
    /// If python-dbusmock is missing or doesn't come up within ten seconds.
    pub async fn start_profiles(&mut self, daemon: Daemon) -> Result<(), Error> {
        self.stop_profiles();
        let (template, name, _) = daemon.names();
        let child = self.spawn(template, "profiles.log")?;
        self.profiles = Some((daemon, child));
        self.wait_for(name, "profiles.log").await
    }

    /// Stops power-profiles-daemon's stand-in.
    pub fn stop_profiles(&mut self) {
        if let Some((_, mut child)) = self.profiles.take() {
            crate::child::end(&mut child);
        }
    }

    /// Changes properties of power-profiles-daemon's stand-in (`ActiveProfile`,
    /// `PerformanceDegraded`, …), with `PropertiesChanged`; a property it doesn't have yet
    /// (`BatteryAware`) is added.
    ///
    /// # Errors
    ///
    /// If no stand-in runs or it refuses.
    pub async fn update_profiles(&self, properties: &[(&str, Value<'_>)]) -> Result<(), Error> {
        let Some((daemon, _)) = &self.profiles else {
            return Err("power-profiles-daemon's stand-in isn't running".into());
        };
        let (_, name, path) = daemon.names();
        for (property, value) in properties {
            let known = self
                .connection
                .call_method(
                    Some(name),
                    path,
                    Some("org.freedesktop.DBus.Properties"),
                    "Get",
                    &(name, *property),
                )
                .await
                .is_ok();
            if !known {
                self.call(name, path, "AddProperty", &(name, *property, value))
                    .await?;
            }
        }
        let all: HashMap<&str, &Value<'_>> = properties
            .iter()
            .map(|(property, value)| (*property, value))
            .collect();
        self.call(name, path, "UpdateProperties", &(name, all))
            .await
    }

    /// Makes power-profiles-daemon's stand-in refuse every change of its properties, as polkit
    /// does in a session that isn't the active one.
    ///
    /// # Errors
    ///
    /// If no stand-in runs or it refuses.
    pub async fn deny_profiles(&self) -> Result<(), Error> {
        let Some((daemon, _)) = &self.profiles else {
            return Err("power-profiles-daemon's stand-in isn't running".into());
        };
        let (_, name, path) = daemon.names();
        let code = "raise dbus.exceptions.DBusException('Not authorized', \
                    name='org.freedesktop.DBus.Error.AccessDenied')";
        self.call(
            name,
            path,
            "AddMethod",
            &("org.freedesktop.DBus.Properties", "Set", "ssv", "", code),
        )
        .await
    }

    /// Starts UPower's stand-in (again), with no device but the display device.
    ///
    /// # Errors
    ///
    /// If python-dbusmock is missing or doesn't come up within ten seconds.
    pub async fn start_upower(&mut self) -> Result<(), Error> {
        self.stop_upower();
        self.upower = Some(self.spawn("upower", "upower.log")?);
        self.wait_for(UPOWER, "upower.log").await
    }

    /// Stops UPower's stand-in.
    pub fn stop_upower(&mut self) {
        if let Some(mut child) = self.upower.take() {
            crate::child::end(&mut child);
        }
    }

    /// Adds a battery of the computer named `name` (`battery_BAT0`) with `properties` over the
    /// defaults (a present battery that powers the computer), announced with `DeviceAdded`. With
    /// a charge limit (`ChargeThresholdSupported`), `EnableChargeThreshold` switches
    /// `ChargeThresholdEnabled`. Its path.
    ///
    /// # Errors
    ///
    /// If the stand-in refuses.
    pub async fn add_battery(
        &self,
        name: &str,
        properties: &[(&str, Value<'_>)],
    ) -> Result<String, Error> {
        let path = format!("{UPOWER_PATH}/devices/{name}");
        let defaults = [
            ("Type", Value::from(2u32)),
            ("PowerSupply", Value::from(true)),
            ("IsPresent", Value::from(true)),
            ("State", Value::from(2u32)),
            ("Percentage", Value::from(50.0)),
            ("TimeToEmpty", Value::from(0i64)),
            ("TimeToFull", Value::from(0i64)),
        ];
        let mut all: HashMap<&str, &Value<'_>> = defaults
            .iter()
            .map(|(property, value)| (*property, value))
            .collect();
        all.extend(
            properties
                .iter()
                .map(|(property, value)| (*property, value)),
        );
        let code = "self.UpdateProperties('org.freedesktop.UPower.Device', \
                    {'ChargeThresholdEnabled': args[0]})";
        let methods = vec![("EnableChargeThreshold", "b", "", code)];
        self.call(
            UPOWER,
            UPOWER_PATH,
            "AddObject",
            &(path.as_str(), UPOWER_DEVICE, all, methods),
        )
        .await?;
        let args = vec![Value::from(ObjectPath::try_from(path.as_str())?)];
        self.call(
            UPOWER,
            UPOWER_PATH,
            "EmitSignal",
            &(UPOWER, "DeviceAdded", "o", args),
        )
        .await?;
        Ok(path)
    }

    /// Changes properties of the UPower device at `path`, with `PropertiesChanged`.
    ///
    /// # Errors
    ///
    /// If the stand-in refuses.
    pub async fn update_battery(
        &self,
        path: &str,
        properties: &[(&str, Value<'_>)],
    ) -> Result<(), Error> {
        let properties: HashMap<&str, &Value<'_>> = properties
            .iter()
            .map(|(property, value)| (*property, value))
            .collect();
        self.call(
            UPOWER,
            path,
            "UpdateProperties",
            &(UPOWER_DEVICE, properties),
        )
        .await
    }

    /// Makes the battery at `path` refuse to switch its limit, as polkit does in a session that
    /// isn't the active one.
    ///
    /// # Errors
    ///
    /// If the stand-in refuses.
    pub async fn deny_charge_limit(&self, path: &str) -> Result<(), Error> {
        let code = "raise dbus.exceptions.DBusException('Not authorized', \
                    name='org.freedesktop.DBus.Error.AccessDenied')";
        self.call(
            UPOWER,
            path,
            "AddMethod",
            &(UPOWER_DEVICE, "EnableChargeThreshold", "b", "", code),
        )
        .await
    }

    /// Starts logind's stand-in (again): `can` are the answers of its `Can*` methods over `yes`
    /// (`("CanHibernate", "na")`), `handles` its `Handle*` properties (`("HandleLidSwitch",
    /// "lock")`), of which it has none otherwise.
    ///
    /// # Errors
    ///
    /// If python-dbusmock is missing, doesn't come up within ten seconds or refuses.
    pub async fn start_logind(
        &mut self,
        can: &[(&str, &str)],
        handles: &[(&str, &str)],
    ) -> Result<(), Error> {
        if let Some(mut child) = self.logind.take() {
            crate::child::end(&mut child);
        }
        let parameters: HashMap<&str, &str> = can.iter().copied().collect();
        let parameters = serde_json::to_string(&parameters)?;
        self.logind = Some(self.spawn_with("logind", Some(&parameters), "logind.log")?);
        self.wait_for(LOGIND, "logind.log").await?;
        for (name, value) in handles {
            self.call(
                LOGIND,
                LOGIND_PATH,
                "AddProperty",
                &(LOGIND_MANAGER, *name, Value::from(*value)),
            )
            .await?;
        }
        Ok(())
    }

    /// Starts python-dbusmock with `template` on the bus, logging to `log` in our directory.
    fn spawn(&self, template: &str, log: &str) -> Result<Child, Error> {
        self.spawn_with(template, None, log)
    }

    /// [`StandIn::spawn`] with the template's `parameters` (JSON), if any.
    fn spawn_with(
        &self,
        template: &str,
        parameters: Option<&str>,
        log: &str,
    ) -> Result<Child, Error> {
        Ok(Command::new("python3")
            .args(["-m", "dbusmock", "--session", "--template", template])
            .args(
                parameters
                    .map(|parameters| ["--parameters", parameters])
                    .into_iter()
                    .flatten(),
            )
            .arg("--logfile")
            .arg(self.dir.path().join(log))
            .env("DBUS_SESSION_BUS_ADDRESS", &self.address)
            .env("DBUS_SYSTEM_BUS_ADDRESS", &self.address)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("can't start python3 -m dbusmock: {error}"))?)
    }

    /// Waits up to ten seconds for `name` on the bus; the stand-in logs to `log`.
    async fn wait_for(&self, name: &'static str, log: &str) -> Result<(), Error> {
        let dbus = zbus::fdo::DBusProxy::new(&self.connection).await?;
        for _ in 0..100 {
            if dbus.name_has_owner(BusName::from_static_str(name)?).await? {
                return Ok(());
            }
            Timer::after(Duration::from_millis(100)).await;
        }
        let log = std::fs::read_to_string(self.dir.path().join(log)).unwrap_or_default();
        Err(format!("the stand-in for {name} didn't start; its log:\n{log}").into())
    }

    /// Calls dbusmock's `method` at `path` of the stand-in that owns `service`.
    async fn call<B>(&self, service: &str, path: &str, method: &str, body: &B) -> Result<(), Error>
    where
        B: serde::Serialize + DynamicType,
    {
        self.connection
            .call_method(
                Some(service),
                ObjectPath::try_from(path)?,
                Some(DBUS_MOCK),
                method,
                body,
            )
            .await?;
        Ok(())
    }
}
