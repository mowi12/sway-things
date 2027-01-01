// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copying settings to GSettings, for the apps that read it instead of asking sway: GTK apps take
//! their cursor theme and size, their theme, icons, fonts and light or dark style from
//! `org.gnome.desktop.interface`.
//!
//! A setting with a [`GSettingsKey`] is copied after each change ([`copy`]): a stored value is
//! written, and once nothing is stored the key is reset to its schema default. At login and at
//! each reload of sway, `sway-things hook gsettings` writes the stored values again
//! ([`copy_stored`]), so a `settings.toml` synced from another machine reaches GSettings too.
//! That one only writes: a key Sway Things doesn't store stays as the user set it elsewhere.
//! Where nothing is stored for a setting without a sway directive, the app shows the value
//! GSettings has now ([`current`]), so a theme picked with another tool is what the row says.
//!
//! [`Gio`] writes through GIO, so the schema and the backend are those of the desktop (dconf).
//! It looks the schema up first, so a missing schema is an error instead of an abort.
//!
//! ```
//! use sway_things_core::gsettings::{self, MemoryGSettings};
//! use sway_things_core::registry::{Registry, Value};
//!
//! let store = MemoryGSettings::default();
//! let size = Registry::builtin().get("cursor.size").ok_or("no such setting")?;
//! gsettings::copy(&store, size, Some(&Value::Integer(48)))?;
//! assert_eq!(
//!     store.get("org.gnome.desktop.interface", "cursor-size"),
//!     Some(Value::Integer(48))
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use gio::prelude::*;

use crate::i18n::Text;
use crate::msg;
use crate::registry::{GSettingsKey, Kind, Setting, Value};
use crate::state::State;

pub use crate::registry::accessibility::A11Y_INTERFACE;
pub use crate::registry::look::INTERFACE;
use crate::registry::look::{STYLE, follows_the_time};

/// Where settings are copied to.
pub trait GSettingsStore: fmt::Debug {
    /// Sets `key` to `value`: a text to a string key, a whole number to an integer key, a switch
    /// to a boolean key.
    ///
    /// # Errors
    ///
    /// A [`GSettingsError`] if the key can't take the value.
    fn set(&self, key: GSettingsKey, value: &Value) -> Result<(), GSettingsError>;

    /// Resets `key` to its schema default.
    ///
    /// # Errors
    ///
    /// A [`GSettingsError`] if the key can't be found or written.
    fn reset(&self, key: GSettingsKey) -> Result<(), GSettingsError>;

    /// The value `key` has now, set by anyone or its schema default: a string as a text, an
    /// integer as a whole number, a double as a decimal, a boolean as a switch's value. `None` if
    /// it can't be read.
    fn value(&self, key: GSettingsKey) -> Option<Value>;

    /// Checks that `key` can take `value`, without writing it.
    ///
    /// # Errors
    ///
    /// The [`GSettingsError`] a write would give: no schema, no key, another type, locked, a
    /// value outside the key's range, or nothing that keeps it.
    fn check(&self, key: GSettingsKey, value: &Value) -> Result<(), GSettingsError>;
}

/// The value GSettings has for `setting` now, read as the setting's type: an enum key's string
/// as a choice. `None` for a setting without a key, or if the store's value doesn't fit the
/// setting.
pub fn current(store: &dyn GSettingsStore, setting: &Setting) -> Option<Value> {
    let value = match (store.value(setting.gsettings()?)?, setting.kind()) {
        (Value::Text(id), Kind::Choice { .. }) => Value::Choice(id),
        (value, _) => value,
    };
    setting.check(&value).is_ok().then_some(value)
}

/// Copies the value of `setting` to its GSettings key: `value` if one is stored, the schema
/// default if not. Nothing for a setting without a key.
///
/// # Errors
///
/// The error of the store.
pub fn copy(
    store: &dyn GSettingsStore,
    setting: &Setting,
    value: Option<&Value>,
) -> Result<(), GSettingsError> {
    let Some(key) = setting.gsettings() else {
        return Ok(());
    };
    match value {
        Some(value) => store.set(key, value),
        None => store.reset(key),
    }
}

/// The value stored for `setting` that GSettings gets as it is, if one is.
pub(crate) fn stored<'a>(state: &'a State, setting: &Setting) -> Option<&'a Value> {
    let key = setting.key();
    (!follows_the_time(key, state.get(STYLE, None)))
        .then(|| state.get(key, None))
        .flatten()
}

/// The keys of the stored settings GSettings can't take, each with why: what `doctor` reports.
pub fn check_stored(
    state: &State,
    store: &dyn GSettingsStore,
) -> Vec<(&'static str, GSettingsError)> {
    state
        .registry()
        .iter()
        .filter_map(|setting| {
            let value = stored(state, setting)?;
            let error = store.check(setting.gsettings()?, value).err()?;
            Some((setting.key(), error))
        })
        .collect()
}

/// Writes every stored value of a setting with a GSettings key, as `sway-things hook gsettings`
/// does. Keys without a stored value are left alone, and so are the style and the GTK theme while
/// they follow the time of day, which `sway-things hook style` writes. Returns the keys that
/// couldn't be written.
pub fn copy_stored(
    state: &State,
    store: &dyn GSettingsStore,
) -> Vec<(&'static str, GSettingsError)> {
    let mut failed = Vec::new();
    for setting in state.registry().iter() {
        if setting.gsettings().is_none() {
            continue;
        }
        if let Some(value) = stored(state, setting)
            && let Err(error) = copy(store, setting, Some(value))
        {
            failed.push((setting.key(), error));
        }
    }
    failed
}

/// Writes through GIO, to the desktop's GSettings backend.
#[derive(Debug, Clone, Copy, Default)]
pub struct Gio;

impl Gio {
    /// The settings of the schema of `key`, after checking the schema has the key, that it can
    /// be written and that something keeps it, and the key's schema entry.
    fn open(key: GSettingsKey) -> Result<(gio::Settings, gio::SettingsSchemaKey), GSettingsError> {
        let schema = gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(key.schema, true))
            .ok_or(GSettingsError::NoSchema { key })?;
        if !schema.has_key(key.key) {
            return Err(GSettingsError::NoKey { key });
        }
        if !Self::keeps_values() {
            return Err(GSettingsError::NotKept { key });
        }
        let settings = gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, None::<&str>);
        if !settings.is_writable(key.key) {
            return Err(GSettingsError::NotWritable { key });
        }
        Ok((settings, schema.key(key.key)))
    }

    /// Whether GSettings keeps what is written. Without dconf, GIO falls back to keeping values
    /// in memory: a write works and is gone when the program ends.
    pub fn keeps_values() -> bool {
        gio::SettingsBackend::default().type_().name() != "GMemorySettingsBackend"
    }

    /// The value a variant read from a key holds: a text, a whole number, a decimal or a switch.
    fn value_of(variant: &gio::glib::Variant) -> Option<Value> {
        variant
            .str()
            .map(|text| Value::Text(text.to_owned()))
            .or_else(|| {
                variant
                    .get::<i32>()
                    .map(|number| Value::Integer(number.into()))
            })
            .or_else(|| variant.get::<f64>().map(Value::Decimal))
            .or_else(|| variant.get::<bool>().map(Value::Bool))
    }

    /// `value` as the variant `key` holds, checked against the key's range (an enum's values).
    fn variant(
        key: GSettingsKey,
        schema_key: &gio::SettingsSchemaKey,
        value: &Value,
    ) -> Result<gio::glib::Variant, GSettingsError> {
        let value_type = schema_key.value_type();
        let variant = match value {
            Value::Text(text) | Value::Choice(text)
                if value_type == *gio::glib::VariantTy::STRING =>
            {
                text.to_variant()
            }
            Value::Integer(number) if value_type == *gio::glib::VariantTy::INT32 => {
                i32::try_from(*number)
                    .map_err(|_| GSettingsError::WrongType { key })?
                    .to_variant()
            }
            Value::Decimal(number) if value_type == *gio::glib::VariantTy::DOUBLE => {
                number.to_variant()
            }
            Value::Bool(on) if value_type == *gio::glib::VariantTy::BOOLEAN => on.to_variant(),
            _ => return Err(GSettingsError::WrongType { key }),
        };
        if !schema_key.range_check(&variant) {
            return Err(GSettingsError::Rejected { key });
        }
        Ok(variant)
    }
}

impl GSettingsStore for Gio {
    fn set(&self, key: GSettingsKey, value: &Value) -> Result<(), GSettingsError> {
        let (settings, schema_key) = Self::open(key)?;
        let variant = Self::variant(key, &schema_key, value)?;
        settings
            .set_value(key.key, &variant)
            .map_err(|_| GSettingsError::Rejected { key })?;
        gio::Settings::sync();
        Ok(())
    }

    fn reset(&self, key: GSettingsKey) -> Result<(), GSettingsError> {
        let (settings, _) = Self::open(key)?;
        settings.reset(key.key);
        gio::Settings::sync();
        Ok(())
    }

    fn check(&self, key: GSettingsKey, value: &Value) -> Result<(), GSettingsError> {
        let (_, schema_key) = Self::open(key)?;
        Self::variant(key, &schema_key, value).map(|_| ())
    }

    fn value(&self, key: GSettingsKey) -> Option<Value> {
        let schema = gio::SettingsSchemaSource::default()?.lookup(key.schema, true)?;
        if !schema.has_key(key.key) {
            return None;
        }
        let settings = gio::Settings::new_full(&schema, gio::SettingsBackend::NONE, None::<&str>);
        Self::value_of(&settings.value(key.key))
    }
}

/// Writes nothing: for an applier that mustn't touch the user's desktop, as in tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGSettings;

impl GSettingsStore for NoGSettings {
    fn set(&self, _key: GSettingsKey, _value: &Value) -> Result<(), GSettingsError> {
        Ok(())
    }

    fn reset(&self, _key: GSettingsKey) -> Result<(), GSettingsError> {
        Ok(())
    }

    fn value(&self, _key: GSettingsKey) -> Option<Value> {
        None
    }

    fn check(&self, _key: GSettingsKey, _value: &Value) -> Result<(), GSettingsError> {
        Ok(())
    }
}

/// Keeps the values in memory; clones share them. For tests: a reset key is absent.
#[derive(Debug, Clone, Default)]
pub struct MemoryGSettings {
    values: Rc<RefCell<BTreeMap<(String, String), Value>>>,
}

impl MemoryGSettings {
    /// The value of `key` in `schema`, unless it is at its default.
    pub fn get(&self, schema: &str, key: &str) -> Option<Value> {
        self.values
            .borrow()
            .get(&(schema.to_owned(), key.to_owned()))
            .cloned()
    }
}

impl GSettingsStore for MemoryGSettings {
    fn set(&self, key: GSettingsKey, value: &Value) -> Result<(), GSettingsError> {
        // As GSettings keeps them: a choice is the string of an enum key.
        let value = match value {
            Value::Choice(id) => Value::Text(id.clone()),
            Value::Text(_) | Value::Integer(_) | Value::Decimal(_) | Value::Bool(_) => {
                value.clone()
            }
            _ => return Err(GSettingsError::WrongType { key }),
        };
        self.values
            .borrow_mut()
            .insert((key.schema.to_owned(), key.key.to_owned()), value);
        Ok(())
    }

    fn reset(&self, key: GSettingsKey) -> Result<(), GSettingsError> {
        self.values
            .borrow_mut()
            .remove(&(key.schema.to_owned(), key.key.to_owned()));
        Ok(())
    }

    fn value(&self, key: GSettingsKey) -> Option<Value> {
        self.get(key.schema, key.key)
    }

    fn check(&self, _key: GSettingsKey, _value: &Value) -> Result<(), GSettingsError> {
        Ok(())
    }
}

/// Why a value couldn't be copied to GSettings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GSettingsError {
    /// The schema isn't installed (`gsettings-desktop-schemas`).
    NoSchema {
        /// The key.
        key: GSettingsKey,
    },
    /// The schema has no such key.
    NoKey {
        /// The key.
        key: GSettingsKey,
    },
    /// The key holds another type of value.
    WrongType {
        /// The key.
        key: GSettingsKey,
    },
    /// The key is locked down by the system administrator.
    NotWritable {
        /// The key.
        key: GSettingsKey,
    },
    /// The value is outside the key's range, or the backend refused it.
    Rejected {
        /// The key.
        key: GSettingsKey,
    },
    /// Nothing keeps the value: GIO found no backend like dconf and keeps values in memory.
    NotKept {
        /// The key.
        key: GSettingsKey,
    },
}

impl GSettingsError {
    /// The key the value was for.
    pub fn key(&self) -> GSettingsKey {
        match self {
            Self::NoSchema { key }
            | Self::NoKey { key }
            | Self::WrongType { key }
            | Self::NotWritable { key }
            | Self::Rejected { key }
            | Self::NotKept { key } => *key,
        }
    }

    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        let key = self.key();
        let message = match self {
            Self::NoSchema { .. } => msg!(
                "GTK apps keep their own setting, because the GSettings schema {schema} isn't \
                 installed"
            ),
            Self::NoKey { .. } => {
                msg!(
                    "GTK apps keep their own setting, because GSettings has no key {key} in \
                      {schema}"
                )
            }
            Self::WrongType { .. } => {
                msg!(
                    "GTK apps keep their own setting, because the GSettings key {key} in {schema} \
                     takes another type"
                )
            }
            Self::NotWritable { .. } => {
                msg!(
                    "GTK apps keep their own setting, because the GSettings key {key} in {schema} \
                      is locked"
                )
            }
            Self::Rejected { .. } => {
                msg!(
                    "GTK apps keep their own setting, because GSettings refused the value of {key} \
                     in {schema}"
                )
            }
            Self::NotKept { .. } => {
                msg!(
                    "GTK apps keep their own setting, because dconf isn't installed to keep \
                      GSettings values"
                )
            }
        };
        Text::new(message)
            .arg("schema", key.schema)
            .arg("key", key.key)
    }
}

impl fmt::Display for GSettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for GSettingsError {}

#[cfg(test)]
mod tests {
    use gio::prelude::*;

    use super::{GSettingsError, GSettingsKey, Gio, Value};

    const SCHEMA: &str = "org.swaythings.Test";

    /// A schema with a key of each type the settings use, and an enum.
    const SCHEMA_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<schemalist>
  <enum id="org.swaythings.Test.Style">
    <value nick="default" value="0"/>
    <value nick="prefer-dark" value="1"/>
  </enum>
  <schema id="org.swaythings.Test" path="/org/swaythings/test/">
    <key name="theme" type="s"><default>'Adwaita'</default></key>
    <key name="size" type="i">
      <range min="8" max="96"/>
      <default>24</default>
    </key>
    <key name="scale" type="d"><default>1.0</default></key>
    <key name="animations" type="b"><default>true</default></key>
    <key name="style" enum="org.swaythings.Test.Style"><default>'default'</default></key>
  </schema>
</schemalist>
"#;

    fn key(name: &'static str) -> GSettingsKey {
        GSettingsKey {
            schema: SCHEMA,
            key: name,
        }
    }

    /// The test schema, compiled into `dir`; `None` without `glib-compile-schemas`.
    fn schema(dir: &tempfile::TempDir) -> Option<gio::SettingsSchema> {
        std::fs::write(
            dir.path().join("org.swaythings.Test.gschema.xml"),
            SCHEMA_XML,
        )
        .unwrap();
        let Ok(status) = std::process::Command::new("glib-compile-schemas")
            .arg(dir.path())
            .status()
        else {
            // GitHub sets it: there the test may not pass without having run.
            assert!(
                std::env::var_os("CI").is_none(),
                "glib-compile-schemas isn't installed"
            );
            eprintln!("skipped: glib-compile-schemas isn't installed");
            return None;
        };
        assert!(status.success());
        let source = gio::SettingsSchemaSource::from_directory(dir.path(), None, false).unwrap();
        Some(source.lookup(SCHEMA, false).unwrap())
    }

    #[test]
    fn values_go_to_gsettings_as_the_type_of_their_key_and_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let Some(schema) = schema(&dir) else {
            return;
        };
        // Kept in memory: nothing reaches the desktop's dconf.
        let backend = gio::memory_settings_backend_new();
        let settings = gio::Settings::new_full(&schema, Some(&backend), None::<&str>);
        for (name, value) in [
            ("theme", Value::Text("Adwaita-dark".to_owned())),
            ("style", Value::Choice("prefer-dark".to_owned())),
            ("size", Value::Integer(48)),
            ("scale", Value::Decimal(1.25)),
            ("animations", Value::Bool(false)),
        ] {
            let variant = Gio::variant(key(name), &schema.key(name), &value).unwrap();
            settings.set_value(name, &variant).unwrap();
            let back = Gio::value_of(&settings.value(name));
            // A choice reads back as the text it is stored as.
            let expected = match value {
                Value::Choice(text) => Value::Text(text),
                other => other,
            };
            assert_eq!(back, Some(expected), "{name}");
        }
    }

    #[test]
    fn a_value_of_another_type_or_out_of_range_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let Some(schema) = schema(&dir) else {
            return;
        };
        let variant =
            |name: &'static str, value: Value| Gio::variant(key(name), &schema.key(name), &value);
        for (name, value) in [
            ("theme", Value::Integer(1)),
            ("size", Value::Text("48".to_owned())),
            ("size", Value::Decimal(48.0)),
            ("scale", Value::Bool(true)),
            ("animations", Value::Integer(1)),
        ] {
            assert_eq!(
                variant(name, value.clone()),
                Err(GSettingsError::WrongType { key: key(name) }),
                "{name}: {value:?}"
            );
        }
        // Past the range of the key, or of the integer it holds.
        assert_eq!(
            variant("size", Value::Integer(200)),
            Err(GSettingsError::Rejected { key: key("size") })
        );
        assert_eq!(
            variant("size", Value::Integer(i64::from(i32::MAX) + 1)),
            Err(GSettingsError::WrongType { key: key("size") })
        );
        // Not a value of the enum.
        assert_eq!(
            variant("style", Value::Choice("blue".to_owned())),
            Err(GSettingsError::Rejected { key: key("style") })
        );
    }
}
