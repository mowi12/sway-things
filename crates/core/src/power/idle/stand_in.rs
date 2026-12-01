// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A stand-in for logind's manager and UPower, for the tests of the idle hook: a private
//! `dbus-daemon` and, on it, a service that owns `org.freedesktop.login1` and notes each
//! `Suspend`, and, if asked for, `org.freedesktop.UPower` with its `OnBattery`. Built with the
//! `test-support` feature; it needs `dbus-daemon`.

use std::sync::{Arc, Mutex};

use zbus::Connection;

use super::super::Bus;

/// The error of a stand-in.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// logind's manager on the stand-in's bus.
struct Manager {
    /// The `interactive` argument of each `Suspend`.
    calls: Arc<Mutex<Vec<bool>>>,
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn suspend(&self, interactive: bool) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push(interactive);
        }
    }
}

/// UPower's main object on the stand-in's bus.
struct Upower {
    on_battery: bool,
}

#[zbus::interface(name = "org.freedesktop.UPower")]
impl Upower {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.on_battery
    }
}

/// A private bus with logind's (and UPower's) stand-in on it. Stops both when dropped.
pub struct StandIn {
    bus: crate::dbus::TestBus,
    server: Option<Connection>,
    calls: Arc<Mutex<Vec<bool>>>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.server = None;
        crate::child::end(&mut self.bus.daemon);
    }
}

impl StandIn {
    /// Starts a bus with logind's manager on it and, with `on_battery`, UPower saying so.
    ///
    /// # Errors
    ///
    /// If `dbus-daemon` can't be started or the names can't be taken.
    pub async fn start(on_battery: Option<bool>) -> Result<Self, Error> {
        let bus = crate::dbus::TestBus::start().await?;
        let calls = Arc::new(Mutex::new(Vec::new()));
        let mut builder = zbus::connection::Builder::address(bus.address.as_str())?
            .name("org.freedesktop.login1")?
            .serve_at(
                "/org/freedesktop/login1",
                Manager {
                    calls: Arc::clone(&calls),
                },
            )?;
        if let Some(on_battery) = on_battery {
            builder = builder
                .name("org.freedesktop.UPower")?
                .serve_at("/org/freedesktop/UPower", Upower { on_battery })?;
        }
        let server = builder.build().await?;
        Ok(Self {
            bus,
            server: Some(server),
            calls,
        })
    }

    /// The bus, as the code under test is given it.
    pub fn bus(&self) -> Bus {
        Bus::Address(self.bus.address.clone())
    }

    /// The `interactive` argument of each `Suspend` so far, in order.
    pub fn suspends(&self) -> Vec<bool> {
        self.calls
            .lock()
            .map(|calls| calls.clone())
            .unwrap_or_default()
    }
}
