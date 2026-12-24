// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the desktop prefers as the XDG Settings portal reports it (`org.freedesktop.appearance`),
//! which is how GTK 4, libadwaita and the browsers learn it: light or dark (`color-scheme`) and
//! more contrast (`contrast`). Read once ([`Appearance::color_scheme`],
//! [`Appearance::high_contrast`]) and followed through the portal's `SettingChanged`
//! ([`Appearance::changes`]).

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
/// The namespace of the settings.
pub(crate) const NAMESPACE: &str = "org.freedesktop.appearance";
/// The setting for light or dark.
pub(crate) const COLOR_SCHEME: &str = "color-scheme";
/// The setting for more contrast.
pub(crate) const CONTRAST: &str = "contrast";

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

/// A preference the desktop changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Light or dark.
    ColorScheme(ColorScheme),
    /// Whether more contrast is preferred.
    HighContrast(bool),
}

impl Change {
    /// The preference `key` with the portal's number; `None` for another setting.
    fn from_portal(key: &str, value: u32) -> Option<Self> {
        match key {
            COLOR_SCHEME => Some(Self::ColorScheme(ColorScheme::from_portal(value))),
            CONTRAST => Some(Self::HighContrast(value == 1)),
            _ => None,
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

    /// The `color-scheme` the portal reports now. `None` without a portal or a backend of it that
    /// has the setting.
    pub async fn color_scheme(&self) -> Option<ColorScheme> {
        self.read(COLOR_SCHEME).await.map(ColorScheme::from_portal)
    }

    /// Whether the portal reports that more contrast is preferred: 1 is more, anything else no
    /// preference. `None` as for [`Appearance::color_scheme`].
    pub async fn high_contrast(&self) -> Option<bool> {
        self.read(CONTRAST).await.map(|value| value == 1)
    }

    /// The number of the setting `key`: through `ReadOne` (portal version 2), else the older
    /// `Read`, which wraps the value in one more variant.
    async fn read(&self, key: &str) -> Option<u32> {
        let reply = match self.call("ReadOne", key).await {
            Ok(reply) => reply,
            Err(_) => self.call("Read", key).await.ok()?,
        };
        let value: OwnedValue = reply.body().deserialize().ok()?;
        number_of(&value)
    }

    /// Calls `method` of the portal's settings for the setting `key`.
    async fn call(&self, method: &str, key: &str) -> zbus::Result<zbus::Message> {
        self.connection
            .call_method(
                Some(SERVICE),
                PATH,
                Some(INTERFACE),
                method,
                &(NAMESPACE, key),
            )
            .await
    }

    /// The preferences each time the portal says one changed, for as long as the connection
    /// lasts. Subscribe before reading them, so a change in between isn't missed.
    ///
    /// # Errors
    ///
    /// The error of zbus if the bus doesn't take the match rule.
    pub async fn changes(&self) -> zbus::Result<impl Stream<Item = Change> + Unpin + use<>> {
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
            if namespace != NAMESPACE {
                return None;
            }
            Change::from_portal(&key, number_of(&value)?)
        }))
    }
}

/// The number in `value`, inside any number of variants.
fn number_of(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::Value(inner) => number_of(inner),
        Value::U32(number) => Some(*number),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::Value;

    use super::{COLOR_SCHEME, CONTRAST, Change, ColorScheme, number_of};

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
        assert_eq!(number_of(&Value::U32(2)), Some(2));
        assert_eq!(number_of(&once), Some(1));
        assert_eq!(number_of(&twice), Some(1));
        assert_eq!(number_of(&Value::from("dark")), None);
    }

    #[test]
    fn a_change_is_known_by_its_setting_and_an_unknown_contrast_is_the_usual_one() {
        assert_eq!(
            Change::from_portal(COLOR_SCHEME, 1),
            Some(Change::ColorScheme(ColorScheme::Dark))
        );
        assert_eq!(
            Change::from_portal(CONTRAST, 1),
            Some(Change::HighContrast(true))
        );
        assert_eq!(
            Change::from_portal(CONTRAST, 9),
            Some(Change::HighContrast(false))
        );
        assert_eq!(Change::from_portal("accent-color", 1), None);
    }
}
