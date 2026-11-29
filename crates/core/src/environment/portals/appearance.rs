// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The desktop's light/dark preference as the XDG Settings portal reports it
//! (`org.freedesktop.appearance` `color-scheme`), which is how GTK 4, libadwaita and the browsers
//! learn it: read once ([`Appearance::color_scheme`]) and followed through the portal's
//! `SettingChanged` ([`Appearance::changes`]).

use futures_lite::{Stream, StreamExt};
use zbus::message::Type;
use zbus::zvariant::{OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream};

use crate::dbus::Endpoint;

/// The portal's bus name.
pub(crate) const SERVICE: &str = "org.freedesktop.portal.Desktop";
/// The portal's object.
pub(crate) const PATH: &str = "/org/freedesktop/portal/desktop";
/// The interface of the portal's settings.
pub(crate) const INTERFACE: &str = "org.freedesktop.portal.Settings";
/// The namespace of the setting.
pub(crate) const NAMESPACE: &str = "org.freedesktop.appearance";
/// The setting.
pub(crate) const KEY: &str = "color-scheme";

/// The desktop's light/dark preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    /// No preference: the app decides.
    Default,
    /// Dark.
    Dark,
    /// Light.
    Light,
}

impl ColorScheme {
    /// The scheme of the portal's number: 1 dark, 2 light, anything else no preference.
    pub fn from_portal(value: u32) -> Self {
        match value {
            1 => Self::Dark,
            2 => Self::Light,
            _ => Self::Default,
        }
    }

    /// The portal's number of the scheme.
    pub fn to_portal(self) -> u32 {
        match self {
            Self::Default => 0,
            Self::Dark => 1,
            Self::Light => 2,
        }
    }

    /// Whether the scheme asks for dark; `None` without a preference.
    pub fn prefers_dark(self) -> Option<bool> {
        match self {
            Self::Default => None,
            Self::Dark => Some(true),
            Self::Light => Some(false),
        }
    }
}

/// The XDG Settings portal on a bus.
#[derive(Debug, Clone)]
pub struct Appearance {
    connection: Connection,
}

impl Appearance {
    /// Connects to the bus at `endpoint`: the session bus for the real portal. `None` for
    /// [`Endpoint::Off`].
    ///
    /// # Errors
    ///
    /// The error of zbus if the bus can't be reached.
    pub async fn connect(endpoint: &Endpoint) -> Option<zbus::Result<Self>> {
        Some(
            endpoint
                .connect()
                .await?
                .map(|connection| Self { connection }),
        )
    }

    /// The `color-scheme` the portal reports now: through `ReadOne` (portal version 2), else
    /// the older `Read`, which wraps the value in one more variant. `None` without a portal or a
    /// backend of it that has the setting.
    pub async fn color_scheme(&self) -> Option<ColorScheme> {
        let reply = match self.call("ReadOne").await {
            Ok(reply) => reply,
            Err(_) => self.call("Read").await.ok()?,
        };
        let value: OwnedValue = reply.body().deserialize().ok()?;
        scheme_of(&value)
    }

    /// Calls `method` of the portal's settings for the setting.
    async fn call(&self, method: &str) -> zbus::Result<zbus::Message> {
        self.connection
            .call_method(
                Some(SERVICE),
                PATH,
                Some(INTERFACE),
                method,
                &(NAMESPACE, KEY),
            )
            .await
    }

    /// The `color-scheme` each time the portal says it changed, for as long as the connection
    /// lasts. Subscribe before [`Appearance::color_scheme`], so a change in between isn't
    /// missed.
    ///
    /// # Errors
    ///
    /// The error of zbus if the bus doesn't take the match rule.
    pub async fn changes(&self) -> zbus::Result<impl Stream<Item = ColorScheme> + Unpin + use<>> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(INTERFACE)?
            .member("SettingChanged")?
            .path(PATH)?
            .build();
        let stream = MessageStream::for_match_rule(rule, &self.connection, None).await?;
        Ok(stream.filter_map(|message| {
            let message = message.ok()?;
            let (namespace, key, value): (String, String, OwnedValue) =
                message.body().deserialize().ok()?;
            (namespace == NAMESPACE && key == KEY)
                .then(|| scheme_of(&value))
                .flatten()
        }))
    }
}

/// The scheme in `value`, a number inside any number of variants.
fn scheme_of(value: &Value<'_>) -> Option<ColorScheme> {
    match value {
        Value::Value(inner) => scheme_of(inner),
        Value::U32(number) => Some(ColorScheme::from_portal(*number)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::Value;

    use super::{ColorScheme, scheme_of};

    #[test]
    fn the_portals_number_maps_to_dark_light_or_no_preference() {
        assert_eq!(ColorScheme::from_portal(1).prefers_dark(), Some(true));
        assert_eq!(ColorScheme::from_portal(2).prefers_dark(), Some(false));
        assert_eq!(ColorScheme::from_portal(0).prefers_dark(), None);
        assert_eq!(ColorScheme::from_portal(7).prefers_dark(), None);
        for scheme in [ColorScheme::Default, ColorScheme::Dark, ColorScheme::Light] {
            assert_eq!(ColorScheme::from_portal(scheme.to_portal()), scheme);
        }
    }

    #[test]
    fn the_number_is_found_inside_the_variants_read_wraps_it_in() {
        let once = Value::Value(Box::new(Value::U32(1)));
        let twice = Value::Value(Box::new(once.clone()));
        assert_eq!(scheme_of(&Value::U32(2)), Some(ColorScheme::Light));
        assert_eq!(scheme_of(&once), Some(ColorScheme::Dark));
        assert_eq!(scheme_of(&twice), Some(ColorScheme::Dark));
        assert_eq!(scheme_of(&Value::from("dark")), None);
    }
}
