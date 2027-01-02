// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings state: what the user changed, in two TOML files.
//!
//! `settings.toml` holds the values shared between machines, `settings.d/<hostname>.toml` the
//! overlay of this machine, which wins key by key. Both are sparse: a key that isn't stored isn't
//! managed by Sway Things. Values for one input device are stored below `device."<identifier>"`,
//! at the same key as the value for all devices of the type; values for one output below
//! `display."<identifier>"`, at the same key as the value for every output:
//!
//! ```toml
//! version = 1
//!
//! [input.touchpad]
//! tap = true
//!
//! [device."1267:12377:ELAN1300:00_04F3:3059_Touchpad".input.touchpad]
//! tap = false
//!
//! [display."Dell Inc. DELL U2723QE ABC123".output]
//! scale = 1.5
//! position = "1920,0"
//! ```
//!
//! The files may be edited by hand. Loading reports what doesn't fit the registry as
//! [`Problem`]s and loads the rest; saving keeps comments, order and unknown keys.
//! [`State::reload`] picks up changes made outside, and every save first keeps the files it
//! replaces as a [`Snapshot`] that [`State::restore`] brings back. Saving needs a
//! [`WriteAccess`], which exists only while the user's sway config includes the generated files.
//!
//! ```
//! use sway_things_core::include::IncludeStatus;
//! use sway_things_core::registry::{Registry, Value};
//! use sway_things_core::paths::{Layer, Paths};
//! use sway_things_core::state::State;
//!
//! # let dir = tempfile::tempdir()?;
//! # let (config_dir, state_dir) = (&dir.path().join("config"), &dir.path().join("state"));
//! # let generated = config_dir.join("sway/sway-things");
//! # let locations = sway_things_core::generate::Locations::new(&generated, state_dir);
//! # let sway_config = config_dir.join("sway/config");
//! # std::fs::create_dir_all(config_dir.join("sway"))?;
//! # std::fs::write(&sway_config, format!("include {}/*.conf\n", generated.display()))?;
//! # let files = sway_things_core::sway_config::Disk;
//! let paths = Paths::new(config_dir, state_dir, "laptop")?;
//! let mut state = State::load(Registry::builtin(), paths);
//! state.set("windows.gaps.inner", None, Value::Integer(8), None)?;
//! let status = IncludeStatus::detect(Some(&sway_config), &files, &locations);
//! state.save(&status.write_access()?)?;
//!
//! assert_eq!(state.get("windows.gaps.inner", None), Some(&Value::Integer(8)));
//! assert_eq!(state.layer("windows.gaps.inner", None), Some(Layer::Shared));
//! assert_eq!(
//!     std::fs::read_to_string(config_dir.join("settings.toml"))?,
//!     "version = 1\n\n[windows.gaps]\ninner = 8\n"
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod bars;
mod file;
mod history;
mod read;
#[cfg(test)]
mod tests;
mod transfer;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::atomic;
use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::msg;
use crate::paths::{Layer, Paths};
use crate::registry::{DeviceError, Registry, Scope, Setting, Value, ValueError, Values};
use crate::shared::FileLock;
use crate::watch::{self, WatchError, Watcher};
use file::{FileError, SettingsFile};

pub use bars::{EarlierBar, StoredBar};
pub use history::{Snapshot, local_time};
pub use read::read_text;
pub use transfer::{Difference, Imported};

/// A stored value.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    /// The setting.
    pub setting: &'static Setting,
    /// The input device the value is for, or `None` for the whole session or input type.
    pub device: Option<&'a str>,
    /// The value in effect.
    pub value: &'a Value,
    /// The file the value comes from.
    pub layer: Layer,
}

/// Something in a settings file that Sway Things can't use. Nothing is dropped: the line stays in
/// the file, and the rest of the file still loads.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The file.
    pub layer: Layer,
    /// The path of the file.
    pub path: PathBuf,
    /// What is wrong.
    pub kind: ProblemKind,
}

impl Problem {
    /// The file and what is wrong in it, to show.
    pub fn text(&self) -> Text {
        Text::new(msg!("{file}: {problem}"))
            .arg("file", self.path.display())
            .text("problem", self.kind.text())
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

/// What is wrong in a settings file.
#[derive(Debug, Clone, PartialEq)]
pub enum ProblemKind {
    /// The file can't be read. Nothing in it is loaded, and it isn't written.
    Unreadable {
        /// The error of the operating system.
        message: String,
    },
    /// The file isn't valid TOML. Nothing in it is loaded, and it isn't written.
    Syntax {
        /// The parser's message, with line and column.
        message: String,
    },
    /// The file's `version` isn't one this build knows. Nothing in it is loaded, and it isn't
    /// written.
    UnsupportedVersion {
        /// The version as written in the file.
        found: String,
    },
    /// No setting has this key.
    UnknownKey {
        /// The key.
        key: String,
        /// The device table the key is in, if any.
        device: Option<String>,
    },
    /// The value doesn't fit the setting.
    InvalidValue {
        /// The key.
        key: &'static str,
        /// The device table the key is in, if any.
        device: Option<String>,
        /// What is wrong with the value.
        error: ValueError,
    },
    /// An entry of the `device` table isn't a table named after a device identifier.
    InvalidDevice {
        /// The name of the entry.
        device: String,
    },
    /// A device table holds a setting that can't be set per device.
    NotPerDevice {
        /// The key.
        key: &'static str,
        /// The device.
        device: String,
    },
    /// A setting that is only stored for one device or output stands outside their tables.
    OneAtATime {
        /// The key.
        key: &'static str,
    },
    /// An entry of the `display` table isn't a table named after an output.
    InvalidOutput {
        /// The name of the entry.
        output: String,
    },
    /// An output table holds a setting that can't be set per output.
    NotPerOutput {
        /// The key.
        key: &'static str,
        /// The output.
        output: String,
    },
    /// An entry of the `collection` table isn't a table named after a collection.
    InvalidCollection {
        /// The name of the entry.
        collection: String,
    },
    /// A collection table holds a setting that isn't one of a collection.
    NotPerCollection {
        /// The key.
        key: &'static str,
        /// The collection.
        collection: String,
    },
    /// An entry of the `workspace` table isn't a table named after a workspace.
    InvalidWorkspace {
        /// The name of the entry.
        workspace: String,
    },
    /// A workspace table holds a setting that isn't one of a workspace.
    NotPerWorkspace {
        /// The key.
        key: &'static str,
        /// The workspace.
        workspace: String,
    },
    /// An entry of the `app_rule` table isn't a table named after an app.
    InvalidApp {
        /// The name of the entry.
        app: String,
    },
    /// An app table holds a setting that isn't one of an app.
    NotPerApp {
        /// The key.
        key: &'static str,
        /// The app.
        app: String,
    },
}

impl ProblemKind {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        let place = |key: &str, device: &Option<String>| match device {
            Some(device) => Text::new(msg!("{key} (device {device})"))
                .arg("key", key)
                .arg("device", device),
            None => Text::data(key),
        };
        match self {
            Self::Unreadable { message } => {
                Text::new(msg!("can't be read: {error}")).arg("error", message)
            }
            Self::Syntax { message } => {
                Text::new(msg!("not valid TOML: {error}")).arg("error", message.trim_end())
            }
            Self::UnsupportedVersion { found } => Text::new(msg!(
                "version {found} is not supported (this Sway Things reads version {version})"
            ))
            .arg("found", found)
            .arg("version", file::VERSION),
            Self::UnknownKey { key, device } => {
                Text::new(msg!("unknown setting {setting}")).text("setting", place(key, device))
            }
            Self::InvalidValue { key, device, error } => Text::new(msg!("{setting}: {error}"))
                .text("setting", place(key, device))
                .text("error", error.text()),
            Self::InvalidDevice { device } => Text::new(msg!(
                "device.{device} is not a table for a device identifier"
            ))
            .arg("device", format!("{device:?}")),
            Self::NotPerDevice { key, device } => Text::new(msg!(
                "{key} can't be set for a single device (device {device})"
            ))
            .arg("key", key)
            .arg("device", device),
            Self::OneAtATime { key } => Text::new(msg!(
                "{key} is only set for one display, below `display.\"<name>\"`"
            ))
            .arg("key", key),
            Self::InvalidOutput { output } => {
                Text::new(msg!("display.{output} is not a table for a display"))
                    .arg("output", format!("{output:?}"))
            }
            Self::NotPerOutput { key, output } => Text::new(msg!(
                "{key} can't be set for a single display (display {output})"
            ))
            .arg("key", key)
            .arg("output", output),
            Self::InvalidCollection { collection } => Text::new(msg!(
                "collection.{collection} is not a table for a collection name"
            ))
            .arg("collection", format!("{collection:?}")),
            Self::NotPerCollection { key, collection } => Text::new(msg!(
                "{key} isn't a setting of a collection (collection {collection})"
            ))
            .arg("key", key)
            .arg("collection", collection),
            Self::InvalidWorkspace { workspace } => Text::new(msg!(
                "workspace.{workspace} is not a table for a workspace name"
            ))
            .arg("workspace", format!("{workspace:?}")),
            Self::NotPerWorkspace { key, workspace } => Text::new(msg!(
                "{key} isn't a setting of a workspace (workspace {workspace})"
            ))
            .arg("key", key)
            .arg("workspace", workspace),
            Self::InvalidApp { app } => Text::new(msg!("app_rule.{app} is not a table for an app"))
                .arg("app", format!("{app:?}")),
            Self::NotPerApp { key, app } => {
                Text::new(msg!("{key} isn't a setting of an app (app {app})"))
                    .arg("key", key)
                    .arg("app", app)
            }
        }
    }
}

impl fmt::Display for ProblemKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

/// The settings the user changed, from the shared file and the host overlay.
#[derive(Debug, Clone)]
pub struct State {
    registry: &'static Registry,
    paths: Paths,
    /// See [`State::take_arrived`].
    arrived: BTreeSet<ChangedKey>,
    shared: SettingsFile,
    host: SettingsFile,
    shared_disk: Disk,
    host_disk: Disk,
    /// The definitions of the bar's items that a restore brings back, until they are saved.
    bar_items: Option<String>,
}

/// What was on disk when a file was last loaded or saved.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Disk {
    Missing,
    Text(String),
    Unreadable(String),
}

/// Whose value counts for a setting that was changed here and in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wins {
    /// The one made here, not saved yet.
    Here,
    /// The one in the file.
    Disk,
}

/// No other process of Sway Things saves while this lasts ([`State::start_saving`]).
#[derive(Debug)]
pub(crate) struct Saving(#[expect(dead_code, reason = "held for its drop")] FileLock);

impl Saving {
    /// Waits for the lock of `directory`, the one of the history and the manifest.
    ///
    /// # Errors
    ///
    /// Those of [`FileLock::wait`].
    pub(crate) async fn start(directory: &Path) -> io::Result<Self> {
        let directory = directory.to_owned();
        blocking::unblock(move || FileLock::wait(&directory).map(Self)).await
    }
}

impl Disk {
    fn read(path: &Path) -> Self {
        match read_text(path) {
            Ok(text) => Self::Text(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::Missing,
            Err(error) => Self::Unreadable(error.to_string()),
        }
    }

    /// The text, if the file is there and can be read.
    fn content(self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text),
            Self::Missing | Self::Unreadable(_) => None,
        }
    }

    fn parse(&self, registry: &'static Registry) -> SettingsFile {
        match self {
            Self::Missing => SettingsFile::empty(),
            Self::Text(text) => SettingsFile::parse(text, registry),
            Self::Unreadable(message) => SettingsFile::unusable(ProblemKind::Unreadable {
                message: message.clone(),
            }),
        }
    }
}

/// What a [`State::reload`] or a [`State::restore`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// The files that were replaced in memory. Their [problems](State::problems) may have
    /// changed.
    pub layers: Vec<Layer>,
    /// The settings whose value in effect changed, was added or was removed, ordered by device
    /// (those without one first) and key.
    pub keys: Vec<ChangedKey>,
}

impl Changes {
    /// Whether no file was replaced.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

/// A setting whose stored value changed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChangedKey {
    /// The input device the value is for, or `None` for the whole session or input type.
    pub device: Option<String>,
    /// The key of the setting.
    pub key: &'static str,
}

impl State {
    /// Loads both files. A file that doesn't exist is empty; whatever can't be used is in
    /// [`State::problems`].
    pub fn load(registry: &'static Registry, paths: Paths) -> Self {
        let shared_disk = Disk::read(paths.path(Layer::Shared));
        let host_disk = Disk::read(paths.path(Layer::Host));
        Self {
            registry,
            shared: shared_disk.parse(registry),
            host: host_disk.parse(registry),
            shared_disk,
            host_disk,
            bar_items: None,
            paths,
            arrived: BTreeSet::new(),
        }
    }

    /// Loads the files that changed on disk since they were last loaded or saved, e.g. after a
    /// hand edit or a `git pull` of the dotfiles, and returns what changed. A file this state
    /// wrote itself hasn't changed, so a reload after [`State::save`] does nothing.
    ///
    /// The file on disk wins: a change that wasn't saved yet stays only if the file has the same
    /// value as before for it. Where it is dropped, its key is among the changed ones.
    pub fn reload(&mut self) -> Changes {
        let before = self.in_effect();
        let mut layers = Vec::new();
        for layer in Layer::ALL {
            let disk = Disk::read(self.paths.path(layer));
            if disk != *self.disk(layer) {
                *self.file_mut(layer) = self.on_top_of(layer, &disk, Wins::Disk);
                *self.disk_mut(layer) = disk;
                layers.push(layer);
            }
        }
        if layers.is_empty() {
            return Changes::default();
        }
        Changes {
            layers,
            keys: self.changed_since(&before),
        }
    }

    /// The file `layer` as it is on `disk` now, with the changes made here and not saved yet on
    /// top. `wins` decides about a setting that both changed.
    fn on_top_of(&self, layer: Layer, disk: &Disk, wins: Wins) -> SettingsFile {
        let mut file = disk.parse(self.registry);
        let loaded = self.disk(layer).parse(self.registry);
        for (setting, device) in self.file(layer).differences(&loaded, self.registry) {
            let (key, device) = (setting.key(), device.as_deref());
            let theirs = file.get(key, device);
            let mine = self.file(layer).get(key, device);
            if theirs == mine || (wins == Wins::Disk && theirs != loaded.get(key, device)) {
                continue;
            }
            match mine.cloned() {
                Some(value) => {
                    #[allow(
                        clippy::let_underscore_must_use,
                        reason = "a file that can't take the value is reported as a problem, and \
                                  nothing is written over it"
                    )]
                    let _ = file.set(setting, device, value);
                }
                None => {
                    file.remove(setting, device);
                }
            }
        }
        file
    }

    /// Takes over what other processes and the user wrote to the files since they were read, so
    /// a save doesn't undo it. The changes made here stay on top. What came in is in
    /// [`State::take_arrived`].
    ///
    /// # Errors
    ///
    /// [`StateError::Unusable`] if a file can't be read as settings now: it isn't written over.
    fn catch_up(&mut self) -> Result<(), StateError> {
        let before = self.in_effect();
        let mut found = false;
        for layer in Layer::ALL {
            let disk = Disk::read(self.paths.path(layer));
            if disk == *self.disk(layer) {
                continue;
            }
            let file = self.on_top_of(layer, &disk, Wins::Here);
            if !file.is_usable() {
                return Err(self.unusable(layer));
            }
            *self.file_mut(layer) = file;
            *self.disk_mut(layer) = disk;
            found = true;
        }
        if found {
            let arrived = self.changed_since(&before);
            self.arrived.extend(arrived);
        }
        Ok(())
    }

    /// The settings that saves found changed by someone else, once: they aren't in effect in the
    /// session yet, unless whoever changed them saw to it.
    pub(crate) fn take_arrived(&mut self) -> Vec<ChangedKey> {
        std::mem::take(&mut self.arrived).into_iter().collect()
    }

    /// The settings whose value in effect differs from the one in `before`.
    fn changed_since(&self, before: &BTreeMap<ChangedKey, Value>) -> Vec<ChangedKey> {
        let after = self.in_effect();
        before
            .iter()
            .filter(|(key, value)| after.get(*key) != Some(*value))
            .chain(after.iter().filter(|(key, _)| !before.contains_key(*key)))
            .map(|(key, _)| key.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Watches both files for changes made outside, e.g. a hand edit or a `git pull` of the
    /// dotfiles. Call [`State::reload`] on each report; it tells apart real changes from the
    /// state's own saves, which the watcher reports too.
    ///
    /// # Errors
    ///
    /// [`WatchError`] if the system refuses to watch.
    pub fn watch(&self) -> Result<Watcher, WatchError> {
        Watcher::new(
            Layer::ALL.map(|layer| self.paths.path(layer).to_owned()),
            watch::DEBOUNCE,
        )
    }

    /// The values in effect, by device and key.
    fn in_effect(&self) -> BTreeMap<ChangedKey, Value> {
        self.entries()
            .into_iter()
            .map(|entry| {
                let key = ChangedKey {
                    device: entry.device.map(ToOwned::to_owned),
                    key: entry.setting.key(),
                };
                (key, entry.value.clone())
            })
            .collect()
    }

    fn disk(&self, layer: Layer) -> &Disk {
        match layer {
            Layer::Shared => &self.shared_disk,
            Layer::Host => &self.host_disk,
        }
    }

    fn disk_mut(&mut self, layer: Layer) -> &mut Disk {
        match layer {
            Layer::Shared => &mut self.shared_disk,
            Layer::Host => &mut self.host_disk,
        }
    }

    /// The registry the files are checked against.
    pub fn registry(&self) -> &'static Registry {
        self.registry
    }

    /// The paths of the two files.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    fn file(&self, layer: Layer) -> &SettingsFile {
        match layer {
            Layer::Shared => &self.shared,
            Layer::Host => &self.host,
        }
    }

    fn file_mut(&mut self, layer: Layer) -> &mut SettingsFile {
        match layer {
            Layer::Shared => &mut self.shared,
            Layer::Host => &mut self.host,
        }
    }

    /// What couldn't be used in the two files, the shared file first.
    pub fn problems(&self) -> Vec<Problem> {
        Layer::ALL
            .into_iter()
            .flat_map(|layer| {
                self.file(layer).problems().iter().map(move |kind| Problem {
                    layer,
                    path: self.paths.path(layer).to_owned(),
                    kind: kind.clone(),
                })
            })
            .collect()
    }

    /// The stored value of `key`: the one in the host overlay, else the one in the shared file.
    /// With a `device`, only the value stored for that device; the value for its type is
    /// `get(key, None)`.
    pub fn get(&self, key: &str, device: Option<&str>) -> Option<&Value> {
        self.host
            .get(key, device)
            .or_else(|| self.shared.get(key, device))
    }

    /// The file the value of [`State::get`] comes from.
    pub fn layer(&self, key: &str, device: Option<&str>) -> Option<Layer> {
        if self.host.get(key, device).is_some() {
            Some(Layer::Host)
        } else if self.shared.get(key, device).is_some() {
            Some(Layer::Shared)
        } else {
            None
        }
    }

    /// Every stored value in effect, ordered by device (those without one first) and key.
    pub fn entries(&self) -> Vec<Entry<'_>> {
        let mut entries = Vec::new();
        self.collect(None, &mut entries);
        let mut devices: Vec<&str> = Layer::ALL
            .into_iter()
            .flat_map(|layer| self.file(layer).devices().keys().map(String::as_str))
            .collect();
        devices.sort_unstable();
        devices.dedup();
        for device in devices {
            self.collect(Some(device), &mut entries);
        }
        entries
    }

    /// Adds the values in effect for `device`, ordered by key.
    fn collect<'a>(&'a self, device: Option<&'a str>, entries: &mut Vec<Entry<'a>>) {
        let values = |layer| {
            let file = self.file(layer);
            match device {
                Some(device) => file.devices().get(device),
                None => Some(file.values()),
            }
            .into_iter()
            .flatten()
        };
        let mut merged: Vec<_> = values(Layer::Host)
            .map(|(key, value)| (*key, value, Layer::Host))
            .chain(
                values(Layer::Shared)
                    .filter(|(key, _)| self.host.get(key, device).is_none())
                    .map(|(key, value)| (*key, value, Layer::Shared)),
            )
            .collect();
        merged.sort_by_key(|(key, ..)| *key);
        entries.extend(merged.into_iter().filter_map(|(key, value, layer)| {
            Some(Entry {
                setting: self.registry.get(key)?,
                device,
                value,
                layer,
            })
        }));
    }

    /// The values to render settings from with [`Registry::render`]: for the whole session and
    /// the input types, or for one `device`. A device falls back to the value of its type, so the
    /// settings of one directive render complete.
    pub fn values<'a>(&'a self, device: Option<&'a str>) -> impl Values + 'a {
        View {
            state: self,
            device,
        }
    }

    fn setting(&self, key: &str, device: Option<&str>) -> Result<&'static Setting, StateError> {
        let setting = self
            .registry
            .get(key)
            .ok_or_else(|| StateError::UnknownKey {
                key: key.to_owned(),
            })?;
        if device.is_none() && setting.is_one_at_a_time() {
            return Err(StateError::OneAtATime { key: setting.key() });
        }
        if device.is_none() && setting.scope() == Scope::PerCollection {
            return Err(StateError::NoCollection { key: setting.key() });
        }
        if device.is_none() && setting.scope() == Scope::PerWorkspace {
            return Err(StateError::NoWorkspace { key: setting.key() });
        }
        if device.is_none() && setting.scope() == Scope::PerApp {
            return Err(StateError::NoApp { key: setting.key() });
        }
        if let Some(device) = device {
            match setting.check_device(device) {
                Ok(()) => {}
                Err(DeviceError::NotPerDevice) => {
                    return Err(StateError::NotPerDevice { key: setting.key() });
                }
                Err(DeviceError::Invalid) if setting.scope() == Scope::PerCollection => {
                    return Err(StateError::InvalidCollection {
                        collection: device.to_owned(),
                    });
                }
                Err(DeviceError::Invalid) if setting.scope() == Scope::PerWorkspace => {
                    return Err(StateError::InvalidWorkspace {
                        workspace: device.to_owned(),
                    });
                }
                Err(DeviceError::Invalid) if setting.scope() == Scope::PerApp => {
                    return Err(StateError::InvalidApp {
                        app: device.to_owned(),
                    });
                }
                Err(DeviceError::Invalid) => {
                    return Err(StateError::InvalidDevice {
                        device: device.to_owned(),
                    });
                }
            }
        }
        Ok(setting)
    }

    /// Stores `value` for `key`, for the whole session or input type, or for one `device`.
    ///
    /// `layer` is the file to store it in. `None` keeps the value where it is, and stores a new
    /// one in the [default file](Layer::default_for) of the setting. A value stored in the shared
    /// file replaces one in the host overlay, which would hide it otherwise.
    ///
    /// Nothing is written to disk until [`State::save`].
    ///
    /// # Errors
    ///
    /// [`StateError::UnknownKey`], [`StateError::InvalidValue`], [`StateError::NotPerDevice`] or
    /// [`StateError::InvalidDevice`] if the arguments don't fit the registry;
    /// [`StateError::Unusable`] if the file couldn't be loaded (it is never changed, and nothing
    /// in it is in effect), and [`StateError::NotATable`] if something else is in the file where
    /// a table of the key must be.
    pub fn set(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        layer: Option<Layer>,
    ) -> Result<(), StateError> {
        let setting = self.setting(key, device)?;
        let key = setting.key();
        setting
            .check(&value)
            .map_err(|error| StateError::InvalidValue { key, error })?;
        let layer = layer
            .or_else(|| self.layer(key, device))
            .unwrap_or_else(|| Layer::default_for(setting, device));
        self.file_mut(layer)
            .set(setting, device, value)
            .map_err(|error| match error {
                FileError::Unusable => self.unusable(layer),
                FileError::NotATable => StateError::NotATable {
                    key,
                    path: self.paths.path(layer).to_owned(),
                },
            })?;
        if layer == Layer::Shared {
            self.host.remove(setting, device);
        }
        Ok(())
    }

    fn unusable(&self, layer: Layer) -> StateError {
        StateError::Unusable {
            path: self.paths.path(layer).to_owned(),
        }
    }

    /// Moves the stored value of `key` to the file `layer` ("this machine only" on or off).
    /// Returns whether there was a value to move.
    ///
    /// # Errors
    ///
    /// Like [`State::set`].
    pub fn move_to(
        &mut self,
        key: &str,
        device: Option<&str>,
        layer: Layer,
    ) -> Result<bool, StateError> {
        let setting = self.setting(key, device)?;
        let key = setting.key();
        let Some(value) = self.get(key, device).cloned() else {
            return Ok(false);
        };
        let other = match layer {
            Layer::Shared => Layer::Host,
            Layer::Host => Layer::Shared,
        };
        self.set(key, device, value, Some(layer))?;
        self.file_mut(other).remove(setting, device);
        Ok(true)
    }

    /// Removes `key` from both files, so Sway Things no longer manages the setting. Returns
    /// whether it was stored. This also removes a value that was reported as invalid.
    ///
    /// # Errors
    ///
    /// [`StateError::UnknownKey`], [`StateError::NotPerDevice`] or [`StateError::InvalidDevice`]
    /// if the arguments don't fit the registry.
    pub fn reset(&mut self, key: &str, device: Option<&str>) -> Result<bool, StateError> {
        let setting = self.setting(key, device)?;
        let shared = self.shared.remove(setting, device);
        let host = self.host.remove(setting, device);
        Ok(shared || host)
    }

    /// Whether there are changes that [`State::save`] would write.
    pub fn is_dirty(&self) -> bool {
        self.shared.is_dirty() || self.host.is_dirty() || self.bar_items.is_some()
    }

    /// Writes the changed files. Each file is replaced atomically, so a crash leaves the old or
    /// the new one. A file that is a symbolic link (into a dotfiles repository) stays one; its
    /// target is replaced.
    ///
    /// Before anything is replaced, both files as they are on disk go to the history as one
    /// [`Snapshot`], unless the newest snapshot already holds the same contents. The history
    /// keeps the newest 50 snapshots, and those of the last bars ([`State::earlier_bars`]).
    ///
    /// What another process or the user wrote to a file since it was read stays: only the
    /// changes made here are put on top of it.
    ///
    /// Saving needs the [`WriteAccess`] of an
    /// [`IncludeStatus`](crate::include::IncludeStatus): while the user's sway config doesn't
    /// include the generated files, nothing is saved.
    ///
    /// # Errors
    ///
    /// [`StateError::Unusable`] if a file can't be read as settings any more.
    /// [`StateError::Io`] if the snapshot or a file can't be written. Without the snapshot
    /// nothing is replaced; files written before a failing one stay written. The state stays
    /// dirty.
    ///
    /// # Blocking
    ///
    /// Writes the snapshot and the files, each synced to the disk (`fsync`), which waits as
    /// long as the disk is busy. [`State::save_unblocked`] does it on the blocking pool.
    pub fn save(&mut self, _access: &WriteAccess) -> Result<(), StateError> {
        if !self.is_dirty() {
            return Ok(());
        }
        let _lock = FileLock::wait(self.lock_directory()).map_err(|error| self.busy(error))?;
        self.write_changed()
    }

    /// [`State::save`] on the blocking pool, so an executor that polls it, such as the app's
    /// main context, isn't blocked while the disk is busy. The state is the same afterwards as
    /// after [`State::save`].
    ///
    /// # Errors
    ///
    /// Those of [`State::save`].
    pub async fn save_unblocked(&mut self, access: &WriteAccess) -> Result<(), StateError> {
        if !self.is_dirty() {
            return Ok(());
        }
        let saving = self.start_saving().await?;
        self.save_within(&saving, access).await
    }

    /// Keeps every other process of Sway Things from saving until the result is dropped: the
    /// settings, the generated files made of them and the manifest belong together.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if another process doesn't finish.
    pub(crate) async fn start_saving(&self) -> Result<Saving, StateError> {
        let saving = Saving::start(self.lock_directory()).await;
        saving.map_err(|error| self.busy(error))
    }

    /// [`State::save_unblocked`] while `_saving` lasts. Takes over what others saved also if
    /// nothing changed here.
    ///
    /// # Errors
    ///
    /// Those of [`State::save`].
    pub(crate) async fn save_within(
        &mut self,
        _saving: &Saving,
        _access: &WriteAccess,
    ) -> Result<(), StateError> {
        let mut state = self.clone();
        let (state, result) = blocking::unblock(move || {
            let result = state.write_changed();
            (state, result)
        })
        .await;
        *self = state;
        result
    }

    /// Writes the changed files after a snapshot, as [`State::save`] says.
    ///
    /// # Blocking
    ///
    /// Writes and syncs the files.
    fn write_changed(&mut self) -> Result<(), StateError> {
        self.catch_up()?;
        if !self.is_dirty() {
            return Ok(());
        }
        // The items of the bar, written just before the settings that go with them, are part of
        // the same change: the snapshot taken then holds what was before both.
        if !self.items_just_changed()? {
            self.take_snapshot()?;
        }
        self.write_bar_items()?;
        for layer in Layer::ALL {
            if !self.file(layer).is_dirty() {
                continue;
            }
            let Some(text) = self.file(layer).text() else {
                continue;
            };
            let path = self.paths.path(layer);
            atomic::write(path, &text).map_err(|source| StateError::Io {
                path: path.to_owned(),
                source,
            })?;
            self.file_mut(layer).mark_saved();
            *self.disk_mut(layer) = Disk::Text(text);
        }
        Ok(())
    }

    /// Copies the settings files and the definitions of the bar's items as they are on disk into the
    /// history.
    ///
    /// # Blocking
    ///
    /// Writes and syncs the snapshot.
    fn take_snapshot(&self) -> Result<(), StateError> {
        self.copy_unreadable()?;
        self.take_snapshot_at(SystemTime::now())
            .map_err(|source| self.history_error(source))
    }

    /// [`State::take_snapshot`] as of `now`. The oldest beyond [`history::LIMIT`] go, but not the
    /// last bars to go back to ([`State::spared_snapshots`]).
    ///
    /// # Blocking
    ///
    /// Writes and syncs the snapshot.
    fn take_snapshot_at(&self, now: SystemTime) -> io::Result<()> {
        let mut on_disk = self.settings_on_disk();
        on_disk.push((
            self.bar_items_name(),
            Disk::read(self.paths.bar_items()).content(),
        ));
        let note = self.bar_note(&self.bar_on_disk(&on_disk))?;
        if history::take(self.paths.history(), &on_disk, note.as_slice(), now)? {
            history::prune(
                self.paths.history(),
                history::LIMIT,
                &self.spared_snapshots()?,
            )?;
        }
        Ok(())
    }

    /// The settings files as they are on disk, as a snapshot holds them.
    fn settings_on_disk(&self) -> Vec<history::File> {
        Layer::ALL
            .map(|layer| {
                let content = Disk::read(self.paths.path(layer)).content();
                (self.paths.relative(layer), content)
            })
            .to_vec()
    }

    /// Whether a snapshot from a moment ago holds the settings files as they are on disk now: it
    /// was taken for a change of the bar's items ([`State::snapshot_unblocked`]), which are
    /// written before the settings that go with them. Another one now would pair the old settings
    /// with the new items, a bar that never was. Not while this save replaces the items itself.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if the history can't be read.
    fn items_just_changed(&self) -> Result<bool, StateError> {
        if self.bar_items.is_some() {
            return Ok(false);
        }
        history::just_taken(
            self.paths.history(),
            &self.settings_on_disk(),
            SystemTime::now(),
        )
        .map_err(|source| self.history_error(source))
    }

    /// Copies a settings file that isn't text beside the history, which holds only text, before an
    /// import replaces it: `unreadable-settings.toml`.
    ///
    /// # Blocking
    ///
    /// Writes and syncs the copy.
    fn copy_unreadable(&self) -> Result<(), StateError> {
        for layer in Layer::ALL {
            let path = self.paths.path(layer);
            let (Disk::Unreadable(_), Some(name)) = (Disk::read(path), path.file_name()) else {
                continue;
            };
            let mut copy = std::ffi::OsString::from("unreadable-");
            copy.push(name);
            let copy = self.paths.history().with_file_name(copy);
            let copied = std::fs::read(path).and_then(|bytes| atomic::write_bytes(&copy, &bytes));
            copied.map_err(|source| StateError::Io {
                path: path.to_owned(),
                source,
            })?;
        }
        Ok(())
    }

    /// Takes a snapshot before something else than the settings that the history keeps is
    /// replaced: the definitions of the bar's items.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if it can't be written.
    pub(crate) async fn snapshot_unblocked(&self) -> Result<(), StateError> {
        let _saving = self.start_saving().await?;
        let state = self.clone();
        blocking::unblock(move || state.take_snapshot()).await
    }

    /// The name of the file with the bar's items, in the config directory and in a snapshot.
    fn bar_items_name(&self) -> PathBuf {
        self.paths
            .bar_items()
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_default()
    }

    /// Whether a restore brings back other definitions of the bar's items than there are now.
    pub fn brings_bar_items(&self) -> bool {
        self.bar_items.is_some()
    }

    /// Writes the definitions of the bar's items that a restore brings back, unless the file there
    /// is another program's: ours start with the same line.
    ///
    /// # Blocking
    ///
    /// Writes and syncs the file.
    fn write_bar_items(&mut self) -> Result<(), StateError> {
        let Some(items) = &self.bar_items else {
            return Ok(());
        };
        let path = self.paths.bar_items();
        let is_ours = match Disk::read(path) {
            Disk::Missing => true,
            Disk::Text(now) => now.lines().next() == items.lines().next(),
            Disk::Unreadable(_) => false,
        };
        if is_ours {
            atomic::write(path, items).map_err(|source| StateError::Io {
                path: path.to_owned(),
                source,
            })?;
        }
        // Not before: a save that failed is tried again.
        self.bar_items = None;
        Ok(())
    }

    /// The directory whose lock covers the settings, their history, the generated files and the
    /// manifest.
    fn lock_directory(&self) -> &Path {
        self.paths.history().parent().unwrap_or(Path::new("."))
    }

    fn busy(&self, source: io::Error) -> StateError {
        StateError::Io {
            path: self.lock_directory().to_owned(),
            source,
        }
    }

    fn history_error(&self, source: io::Error) -> StateError {
        StateError::Io {
            path: self.paths.history().to_owned(),
            source,
        }
    }

    /// The snapshots in the history, newest first.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if the history can't be read.
    pub fn snapshots(&self) -> Result<Vec<Snapshot>, StateError> {
        history::list(self.paths.history()).map_err(|source| self.history_error(source))
    }

    /// Replaces both files in memory with their contents in the snapshot `id`, comments and
    /// unknown keys included, and returns what changed. A file that didn't exist when the
    /// snapshot was taken becomes empty.
    ///
    /// The definitions of the bar's items (`bar.jsonc`) come back with them.
    ///
    /// Like any other change, the restore is written by [`State::save`], which first takes a
    /// snapshot of the files it replaces. So a restore can be undone by restoring that one.
    ///
    /// # Errors
    ///
    /// [`StateError::UnknownSnapshot`] if there is no snapshot `id`,
    /// [`StateError::UnusableSnapshot`] if it holds a file that can't be loaded (it was taken
    /// of a file with a syntax error or another version), [`StateError::Io`] if it can't be
    /// read. The state is unchanged then.
    pub fn restore(&mut self, id: &str) -> Result<Changes, StateError> {
        let mut relative = Layer::ALL.map(|layer| self.paths.relative(layer)).to_vec();
        relative.push(self.bar_items_name());
        let paths: Vec<&Path> = relative.iter().map(PathBuf::as_path).collect();
        let mut contents = history::read(self.paths.history(), id, &paths).map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                StateError::UnknownSnapshot { id: id.to_owned() }
            } else {
                self.history_error(source)
            }
        })?;
        // Without them, the snapshot is from before the history kept them: those of now stay.
        let bar_items = contents.pop().flatten().filter(
            |then| !matches!(Disk::read(self.paths.bar_items()), Disk::Text(now) if now == *then),
        );
        let changes = self.replace(contents, || StateError::UnusableSnapshot {
            id: id.to_owned(),
        })?;
        self.bar_items = bar_items;
        Ok(changes)
    }

    /// Replaces both files in memory with `contents` (the shared file's, then this host's;
    /// `None` for an empty file) and returns what changed; a file whose contents differ from
    /// the file on disk is saved by the next [`State::save`]. `unusable` is the error if one of
    /// them can't be loaded; the state is unchanged then.
    fn replace(
        &mut self,
        contents: Vec<Option<String>>,
        unusable: impl Fn() -> StateError,
    ) -> Result<Changes, StateError> {
        let mut files = Vec::new();
        for (layer, content) in Layer::ALL.into_iter().zip(contents) {
            let mut file = SettingsFile::parse(content.as_deref().unwrap_or(""), self.registry);
            if !file.is_usable() {
                return Err(unusable());
            }
            let same_as_disk = match self.disk(layer) {
                Disk::Missing => content.is_none(),
                Disk::Text(text) => content.as_ref() == Some(text),
                Disk::Unreadable(_) => false,
            };
            if !same_as_disk {
                file.mark_dirty();
            }
            files.push((layer, file));
        }
        let before = self.in_effect();
        for (layer, file) in files {
            *self.file_mut(layer) = file;
        }
        Ok(Changes {
            layers: Layer::ALL.to_vec(),
            keys: self.changed_since(&before),
        })
    }
}

struct View<'a> {
    state: &'a State,
    device: Option<&'a str>,
}

impl Values for View<'_> {
    fn get(&self, key: &str) -> Option<&Value> {
        self.device
            .and_then(|device| self.state.get(key, Some(device)))
            .or_else(|| self.state.get(key, None))
    }

    fn wallpaper_picture(&self, output: Option<&str>) -> Option<PathBuf> {
        self.state.paths.wallpaper_picture(output)
    }
}

/// Why the state can't be changed or saved.
#[derive(Debug)]
pub enum StateError {
    /// No setting has this key.
    UnknownKey {
        /// The key.
        key: String,
    },
    /// The value doesn't fit the setting.
    InvalidValue {
        /// The key.
        key: &'static str,
        /// What is wrong with the value.
        error: ValueError,
    },
    /// The setting can't be set for a single device or output.
    NotPerDevice {
        /// The key.
        key: &'static str,
    },
    /// The setting is stored for one device or output at a time, but none was named.
    OneAtATime {
        /// The key.
        key: &'static str,
    },
    /// The string isn't an input device's identifier or an output's name, as the setting needs.
    InvalidDevice {
        /// The string.
        device: String,
    },
    /// A collection is named, but the setting isn't one of a collection.
    NotPerCollection {
        /// The key.
        key: &'static str,
    },
    /// The setting is one of a collection, and no collection is named.
    NoCollection {
        /// The key.
        key: &'static str,
    },
    /// The string can't be the name of a collection.
    InvalidCollection {
        /// The string.
        collection: String,
    },
    /// A workspace is named, but the setting isn't one of a workspace.
    NotPerWorkspace {
        /// The key.
        key: &'static str,
    },
    /// The setting is one of a workspace, and no workspace is named.
    NoWorkspace {
        /// The key.
        key: &'static str,
    },
    /// The string can't be the name of a workspace in a `workspace <name> gaps` line.
    InvalidWorkspace {
        /// The string.
        workspace: String,
    },
    /// An app is named, but the setting isn't one of an app.
    NotPerApp {
        /// The key.
        key: &'static str,
    },
    /// The setting is one of an app, and no app is named.
    NoApp {
        /// The key.
        key: &'static str,
    },
    /// The string can't be the `app_id` or `class` of an app.
    InvalidApp {
        /// The string.
        app: String,
    },
    /// The file couldn't be loaded (see [`State::problems`]), so it isn't changed.
    Unusable {
        /// The file.
        path: PathBuf,
    },
    /// The file has a value where a table of the key's path must be, e.g. `input = 1`.
    NotATable {
        /// The key.
        key: &'static str,
        /// The file.
        path: PathBuf,
    },
    /// The history has no snapshot with this id.
    UnknownSnapshot {
        /// The id.
        id: String,
    },
    /// The snapshot holds a file that can't be loaded.
    UnusableSnapshot {
        /// The id.
        id: String,
    },
    /// The file to import is TOML, but not an export.
    NotAnExport,
    /// The file to import isn't TOML.
    ImportSyntax {
        /// The parser's message, with line and column.
        message: String,
    },
    /// The file to import was written by a newer Sway Things.
    ImportVersion {
        /// The version as written in the file.
        found: String,
    },
    /// A settings file can't be written, or the history can't be read or written.
    Io {
        /// The file.
        path: PathBuf,
        /// The error of the operating system.
        source: io::Error,
    },
}

impl StateError {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::UnknownKey { key } => Text::new(msg!("unknown setting {key}")).arg("key", key),
            Self::InvalidValue { key, error } => Text::new(msg!("{key}: {error}"))
                .arg("key", key)
                .text("error", error.text()),
            Self::NotPerDevice { key } => {
                Text::new(msg!("{key} can't be set for a single device or display")).arg("key", key)
            }
            Self::InvalidDevice { device } => {
                Text::new(msg!("{device} is not a device identifier or display name"))
                    .arg("device", format!("{device:?}"))
            }
            Self::Unusable { path } => {
                Text::new(msg!("{file} couldn't be loaded, so it is left unchanged"))
                    .arg("file", path.display())
            }
            Self::NotATable { key, path } => {
                Text::new(msg!("{file}: a value is in the way of the table for {key}"))
                    .arg("file", path.display())
                    .arg("key", key)
            }
            Self::UnknownSnapshot { id } => {
                Text::new(msg!("there is no snapshot {id}")).arg("id", id)
            }
            Self::OneAtATime { key } => Text::new(msg!(
                "{key} is set for one display at a time, so name it with --device"
            ))
            .arg("key", key),
            Self::NotPerCollection { key } => {
                Text::new(msg!("{key} isn't a setting of a collection")).arg("key", key)
            }
            Self::NoCollection { key } => Text::new(msg!(
                "{key} is a setting of a collection, so name it with --collection"
            ))
            .arg("key", key),
            Self::InvalidCollection { collection } => {
                Text::new(msg!("{collection} can't be the name of a collection"))
                    .arg("collection", format!("{collection:?}"))
            }
            Self::NotPerWorkspace { key } => {
                Text::new(msg!("{key} isn't a setting of a workspace")).arg("key", key)
            }
            Self::NoWorkspace { key } => Text::new(msg!(
                "{key} is a setting of a workspace, so name it with --workspace"
            ))
            .arg("key", key),
            Self::InvalidWorkspace { workspace } => {
                Text::new(msg!("{workspace} can't be the name of a workspace here"))
                    .arg("workspace", format!("{workspace:?}"))
            }
            Self::NotPerApp { key } => {
                Text::new(msg!("{key} isn't a setting of an app")).arg("key", key)
            }
            Self::NoApp { key } => {
                Text::new(msg!("{key} is a setting of an app, so name it with --app"))
                    .arg("key", key)
            }
            Self::InvalidApp { app } => {
                Text::new(msg!("{app} can't be the app_id or class of an app"))
                    .arg("app", format!("{app:?}"))
            }
            Self::UnusableSnapshot { id } => {
                Text::new(msg!("snapshot {id} holds a file that can't be loaded")).arg("id", id)
            }
            Self::ImportSyntax { message } => {
                Text::new(msg!("the file isn't a settings file: {error}")).arg("error", message)
            }
            Self::NotAnExport => msg!(
                "the file isn't an export of Sway Things. A copy of settings.toml goes to the \
                 folder of the settings instead."
            )
            .into(),
            Self::ImportVersion { found } => Text::new(msg!(
                "the file is of version {version}, which this Sway Things doesn't know, so update \
                 Sway Things to import it"
            ))
            .arg("version", found),
            Self::Io { path, source } => Text::new(msg!("{file}: {error}"))
                .arg("file", path.display())
                .arg("error", source),
        }
    }
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for StateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidValue { error, .. } => Some(error),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
