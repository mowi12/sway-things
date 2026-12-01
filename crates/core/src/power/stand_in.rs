// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A stand-in for power-profiles-daemon, for tests: python-dbusmock's
//! `upower_power_profiles_daemon` template (or `power_profiles_daemon`, the old bus name) on a
//! private bus, with methods to change its properties and refuse changes as polkit does. Built
//! with the `test-support` feature.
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
    dir: TempDir,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.stop_profiles();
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
            dir,
        })
    }

    /// The bus, for [`super::PowerProfiles::connect`].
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

    /// Starts python-dbusmock with `template` on the bus, logging to `log` in our directory.
    fn spawn(&self, template: &str, log: &str) -> Result<Child, Error> {
        Ok(Command::new("python3")
            .args(["-m", "dbusmock", "--session", "--template", template])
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
