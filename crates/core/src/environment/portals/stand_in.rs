// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A stand-in for the XDG Settings portal, for tests: a private `dbus-daemon` and, on it, a
//! service that owns `org.freedesktop.portal.Desktop` and reports a `color-scheme` and a
//! `contrast`. Built with the `test-support` feature; it needs `dbus-daemon`.

use std::sync::{Arc, Mutex, MutexGuard};

use zbus::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedValue, Value};

use super::appearance::{
    Appearance, COLOR_SCHEME, CONTRAST, ColorScheme, NAMESPACE, PATH, SERVICE,
};
use crate::dbus::Endpoint;

/// The error of a stand-in.
pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// What the stand-in reports.
#[derive(Debug, Clone, Copy)]
struct Shared {
    /// The `color-scheme`, `None` for a backend that doesn't have it.
    scheme: Option<ColorScheme>,
    /// Whether more contrast is preferred, `None` for a backend that doesn't have it.
    high_contrast: Option<bool>,
    /// Whether it answers `ReadOne`, as portals from version 2 on do.
    read_one: bool,
}

/// The portal's settings on the stand-in's bus.
struct Settings {
    shared: Arc<Mutex<Shared>>,
}

impl Settings {
    /// The value of `namespace` `key`, or the portal's error for one it doesn't have.
    fn value(&self, namespace: &str, key: &str) -> zbus::fdo::Result<u32> {
        let shared = *lock(&self.shared);
        let value = match key {
            COLOR_SCHEME => shared.scheme.map(ColorScheme::to_portal),
            CONTRAST => shared.high_contrast.map(u32::from),
            _ => None,
        };
        value.filter(|_| namespace == NAMESPACE).ok_or_else(|| {
            zbus::fdo::Error::Failed(format!("Requested setting not found: {namespace} {key}"))
        })
    }
}

#[zbus::interface(name = "org.freedesktop.portal.Settings")]
impl Settings {
    /// The value of `namespace` `key`; a portal before version 2 doesn't know the call.
    fn read_one(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
        if !lock(&self.shared).read_one {
            return Err(zbus::fdo::Error::UnknownMethod("ReadOne".to_owned()));
        }
        Ok(OwnedValue::from(self.value(namespace, key)?))
    }

    /// The older call: the value wrapped in one more variant.
    fn read(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
        let inner = Value::from(self.value(namespace, key)?);
        OwnedValue::try_from(Value::Value(Box::new(inner)))
            .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
    }

    /// Says that `namespace` `key` changed to `value`.
    #[zbus(signal)]
    async fn setting_changed(
        emitter: &SignalEmitter<'_>,
        namespace: &str,
        key: &str,
        value: Value<'_>,
    ) -> zbus::Result<()>;
}

/// A private bus with the portal's stand-in on it. Stops both when dropped.
pub struct StandIn {
    bus: crate::dbus::TestBus,
    server: Option<Connection>,
    shared: Arc<Mutex<Shared>>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.server = None;
        crate::child::end(&mut self.bus.daemon);
    }
}

impl StandIn {
    /// Starts a bus and the portal on it, reporting `scheme` (`None`: a backend without the
    /// setting); `read_one` says whether it answers `ReadOne` (portal version 2 and later).
    ///
    /// # Errors
    ///
    /// If `dbus-daemon` can't be started or the name can't be taken.
    pub async fn start(scheme: Option<ColorScheme>, read_one: bool) -> Result<Self, Error> {
        let bus = crate::dbus::TestBus::start().await?;
        let shared = Arc::new(Mutex::new(Shared {
            scheme,
            high_contrast: None,
            read_one,
        }));
        let server = zbus::connection::Builder::address(bus.address.as_str())?
            .name(SERVICE)?
            .serve_at(
                PATH,
                Settings {
                    shared: Arc::clone(&shared),
                },
            )?
            .build()
            .await?;
        Ok(Self {
            bus,
            server: Some(server),
            shared,
        })
    }

    /// Where the code under test finds the portal.
    pub fn endpoint(&self) -> Endpoint {
        Endpoint::Address(self.bus.address.clone())
    }

    /// The portal as the code under test finds it.
    ///
    /// # Errors
    ///
    /// If the bus can't be reached.
    pub async fn appearance(&self) -> Result<Appearance, Error> {
        Ok(Appearance::connect(&self.endpoint())
            .await
            .ok_or("no endpoint")??)
    }

    /// Changes the `color-scheme` as the desktop would, and reports the change.
    ///
    /// # Errors
    ///
    /// If the change can't be signaled.
    pub async fn set(&self, scheme: ColorScheme) -> Result<(), Error> {
        lock(&self.shared).scheme = Some(scheme);
        self.signal(COLOR_SCHEME, scheme.to_portal()).await
    }

    /// Changes the `contrast` as the desktop would, and reports the change.
    ///
    /// # Errors
    ///
    /// If the change can't be signaled.
    pub async fn set_high_contrast(&self, high: bool) -> Result<(), Error> {
        lock(&self.shared).high_contrast = Some(high);
        self.signal(CONTRAST, u32::from(high)).await
    }

    /// Says that the setting `key` is `value` now.
    async fn signal(&self, key: &str, value: u32) -> Result<(), Error> {
        let server = self.server.as_ref().ok_or("the stand-in was stopped")?;
        let interface = server
            .object_server()
            .interface::<_, Settings>(PATH)
            .await?;
        Settings::setting_changed(
            interface.signal_emitter(),
            NAMESPACE,
            key,
            Value::from(value),
        )
        .await?;
        Ok(())
    }
}

/// The shared record, also after a panic while it was held.
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
