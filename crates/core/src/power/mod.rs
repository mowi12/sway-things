// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The services of the Power & Battery and Lock Screen pages: the power profile through power-profiles-daemon
//! ([`PowerProfiles`]; tuned-ppd offers the same interface) and the computer's batteries with
//! their charge limit through UPower ([`Upower`]), both on the system bus; locking, turning the
//! screens off and suspending after a while without input with swayidle ([`idle`]), the lock
//! screen's look ([`lock_screen`]), and what logind does with the lid and the power button
//! ([`logind`]), read only.
//!
//! Sway Things stores nothing of the profile and the limit: the daemons own them, and every
//! change is a D-Bus call that polkit guards (`allow_active`: the active session may, without a
//! password). Names and reasons come from the daemons and are only ever shown as plain text.
//! The idle settings are Sway Things' own, in the registry.

mod battery;
pub mod idle;
pub mod limit;
pub mod lock_screen;
pub mod logind;
mod profiles;

#[cfg(any(test, feature = "test-support"))]
pub mod stand_in;

use std::fmt;

use crate::dbus;
use crate::i18n::Text;
use crate::msg;

pub use battery::{Battery, ChargeLimit, State, Technology, Upower};
pub use limit::LIMIT_FILE;
pub use profiles::{Hold, PowerProfiles, Profile, Profiles};

/// Where the daemons are; with [`Endpoint::Off`](crate::dbus::Endpoint::Off), the page shows that
/// they aren't there.
pub type Bus = crate::dbus::Endpoint;

/// Why a daemon can't be read or didn't make a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No system bus, or the daemon isn't there. The text says which.
    Unavailable(Text),
    /// polkit didn't allow the change (a session that isn't the active one). The text is the
    /// daemon's, so untrusted.
    Denied(String),
    /// The daemon refused or failed: its message (untrusted text, as data), or what Sway Things
    /// makes of it.
    Failed(Text),
}

impl Error {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::Unavailable(reason) | Self::Failed(reason) => reason.clone(),
            Self::Denied(reason) => Text::new(msg!(
                "Not allowed: {reason}. Only the session in front of the computer may change it."
            ))
            .arg("reason", reason),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for Error {}

/// A connection to `bus`; `gone` says which daemon is missing with [`Bus::Off`].
async fn connect(bus: &Bus, gone: fn() -> Text) -> Result<zbus::Connection, Error> {
    match bus.connect().await {
        None => Err(Error::Unavailable(gone())),
        Some(Ok(connection)) => Ok(connection),
        Some(Err(error)) => Err(Error::Unavailable(
            Text::new(msg!("no bus ({error})")).arg("error", error),
        )),
    }
}

/// The error of a failed call to a daemon: `gone` for one that isn't there, `failed` for an
/// error that isn't the daemon's own.
fn call_failure(error: zbus::Error, gone: fn() -> Text, failed: fn(zbus::Error) -> Text) -> Error {
    match error {
        zbus::Error::MethodError(name, message, _) => {
            let name = name.as_str();
            let message = dbus::clean(&message.unwrap_or_default());
            if dbus::is_gone(name) || name == "org.freedesktop.DBus.Error.UnknownObject" {
                Error::Unavailable(gone())
            } else if name == "org.freedesktop.DBus.Error.AccessDenied"
                || name == "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired"
                || name.starts_with("org.freedesktop.PolicyKit1.Error")
            {
                Error::Denied(if message.is_empty() {
                    dbus::short_name(name).to_owned()
                } else {
                    message
                })
            } else if message.is_empty() {
                Error::Failed(Text::data(dbus::short_name(name)))
            } else {
                Error::Failed(Text::data(message))
            }
        }
        zbus::Error::FDO(error) => match *error {
            zbus::fdo::Error::ServiceUnknown(_)
            | zbus::fdo::Error::NameHasNoOwner(_)
            | zbus::fdo::Error::UnknownObject(_) => Error::Unavailable(gone()),
            zbus::fdo::Error::AccessDenied(message)
            | zbus::fdo::Error::InteractiveAuthorizationRequired(message) => {
                Error::Denied(dbus::clean(&message))
            }
            other => Error::Failed(failed(zbus::Error::FDO(Box::new(other)))),
        },
        other => Error::Failed(failed(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method_error(name: &'static str, message: &str) -> zbus::Error {
        let name = zbus::names::OwnedErrorName::try_from(name).unwrap();
        let reply = zbus::message::Message::method_call("/", "Ping")
            .unwrap()
            .build(&())
            .unwrap();
        zbus::Error::MethodError(name, Some(message.to_owned()), reply)
    }

    fn gone() -> Text {
        Text::data("gone")
    }

    fn failed(_: zbus::Error) -> Text {
        Text::data("failed")
    }

    #[test]
    fn errors_say_what_polkit_and_the_bus_said() {
        assert_eq!(
            call_failure(
                method_error("org.freedesktop.DBus.Error.ServiceUnknown", ""),
                gone,
                failed
            ),
            Error::Unavailable(gone())
        );
        assert_eq!(
            call_failure(
                method_error("org.freedesktop.DBus.Error.AccessDenied", "Not allowed\n"),
                gone,
                failed
            ),
            Error::Denied("Not allowed".to_owned())
        );
        assert_eq!(
            call_failure(
                method_error("org.freedesktop.UPower.PowerProfiles.Error", ""),
                gone,
                failed
            ),
            Error::Failed(Text::data("Error"))
        );
        assert_eq!(
            call_failure(
                method_error("org.freedesktop.DBus.Error.Failed", "No such profile"),
                gone,
                failed
            ),
            Error::Failed(Text::data("No such profile"))
        );
    }
}
