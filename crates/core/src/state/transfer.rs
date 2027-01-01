// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings as one file to export and import, and what an earlier snapshot would change.
//!
//! The file is TOML: a comment at the top, `version`, the shared settings under `[shared]` and
//! this machine's overlay under `[host]`, each laid out as in its settings file:
//!
//! ```toml
//! # Sway Things settings, exported 2026-11-30 14:23 from laptop
//! version = 1
//!
//! [shared.windows.gaps]
//! inner = 8
//!
//! [host.display."Dell Inc. U2723QE 7XYZ"]
//! "output.scale" = 1.5
//! ```
//!
//! An import replaces both files, like a restore: `[shared]` becomes `settings.toml` and
//! `[host]` this machine's overlay, wherever the file was exported. What the registry doesn't
//! know is left out and reported.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table};

use super::file::{SettingsFile, VERSION};
use super::{ChangedKey, Changes, Layer, State, StateError};
use crate::i18n::Text;
use crate::registry::Value;

const SHARED: &str = "shared";
const HOST: &str = "host";
const VERSION_KEY: &str = "version";

/// A setting whose value in effect differs between now and a snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// The setting and the device or output it is for.
    pub key: ChangedKey,
    /// Its value now; `None` while nothing is stored.
    pub now: Option<Value>,
    /// Its value in the snapshot; `None` if nothing was stored then.
    pub then: Option<Value>,
}

/// What an import changed in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// What changed.
    pub changes: Changes,
    /// What the file sets that the registry doesn't know or that doesn't fit its setting,
    /// left out, each as its problem says.
    pub ignored: Vec<Text>,
}

impl State {
    /// Whether restoring the snapshot `id` would bring back other definitions of the bar's items.
    ///
    /// # Errors
    ///
    /// The errors of [`State::restore`].
    pub fn restores_bar_items(&self, id: &str) -> Result<bool, StateError> {
        let mut then = self.clone();
        then.restore(id)?;
        Ok(then.brings_bar_items())
    }

    /// The settings whose value in effect would change if the snapshot `id` were restored, with
    /// their value now and then. Nothing changes.
    ///
    /// # Errors
    ///
    /// The errors of [`State::restore`].
    pub fn differences(&self, id: &str) -> Result<Vec<Difference>, StateError> {
        let mut then = self.clone();
        let changes = then.restore(id)?;
        Ok(changes
            .keys
            .into_iter()
            .map(|key| Difference {
                now: self.get(key.key, key.device.as_deref()).cloned(),
                then: then.get(key.key, key.device.as_deref()).cloned(),
                key,
            })
            .collect())
    }

    /// Whether the change `key` of an import or a restore, already in this state, brings a value
    /// that holds commands ([`Setting::runs_commands`](crate::registry::Setting::runs_commands)).
    pub fn brings_commands(&self, key: &ChangedKey) -> bool {
        let runs = |setting: &crate::registry::Setting| setting.runs_commands();
        self.registry.get(key.key).is_some_and(runs)
            && self.get(key.key, key.device.as_deref()).is_some()
    }

    /// Writes [`State::export`] to `path`, a place the user picked.
    ///
    /// # Errors
    ///
    /// The I/O error; a file that was there is unchanged then.
    ///
    /// # Blocking
    ///
    /// Writes the file, synced to the disk.
    pub fn export_to(&self, path: &Path, exported: &str) -> std::io::Result<()> {
        crate::atomic::export(path, &self.export(exported))
    }

    /// The settings as one file to export, with `exported` (a local time) and the host name in
    /// its first line.
    pub fn export(&self, exported: &str) -> String {
        let host = self
            .paths
            .path(Layer::Host)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut document = DocumentMut::new();
        document.insert(VERSION_KEY, toml_edit::value(VERSION));
        for (name, layer) in [(SHARED, Layer::Shared), (HOST, Layer::Host)] {
            let mut table = self
                .file(layer)
                .text()
                .and_then(|text| text.parse::<DocumentMut>().ok())
                .map(|parsed| parsed.as_table().clone())
                .unwrap_or_default();
            table.remove(VERSION_KEY);
            // Only the settings: the comments stay in the files.
            table.decor_mut().clear();
            clear_comments(&mut table);
            // An empty one is written: an import takes only a file that says something of them.
            table.set_implicit(!table.is_empty());
            document.insert(name, Item::Table(table));
        }
        format!("# Sway Things settings, exported {exported} from {host}\n{document}")
    }

    /// Replaces both files in memory with the settings in the exported file `text`, like a
    /// restore, and returns what changed and what was left out. Saved by the next
    /// [`State::save`], which first takes a snapshot of the files it replaces.
    ///
    /// # Errors
    ///
    /// [`StateError::NotAnExport`] if `text` isn't what [`State::export`] writes,
    /// [`StateError::ImportSyntax`] if it isn't TOML or `[shared]` or `[host]` isn't a
    /// table, [`StateError::ImportVersion`] if it is of another version. The state is unchanged
    /// then.
    pub fn import(&mut self, text: &str) -> Result<Imported, StateError> {
        let document = text
            .parse::<DocumentMut>()
            .map_err(|error| StateError::ImportSyntax {
                message: error.to_string(),
            })?;
        match document.get(VERSION_KEY) {
            None => return Err(StateError::NotAnExport),
            Some(item) if item.as_integer() == Some(VERSION) => {}
            Some(item) => {
                return Err(StateError::ImportVersion {
                    found: item.to_string().trim().to_owned(),
                });
            }
        }
        // An import replaces everything, so a file that says nothing about the settings, or a
        // `settings.toml`, whose settings aren't under `shared`, isn't taken for an empty one.
        let known = [VERSION_KEY, SHARED, HOST];
        if document.iter().any(|(name, _)| !known.contains(&name))
            || (document.get(SHARED).is_none() && document.get(HOST).is_none())
        {
            return Err(StateError::NotAnExport);
        }
        let mut contents = Vec::new();
        let mut ignored = Vec::new();
        for name in [SHARED, HOST] {
            let table = match document.get(name) {
                None => Table::new(),
                Some(item) => item
                    .as_table()
                    .cloned()
                    .ok_or_else(|| StateError::ImportSyntax {
                        message: format!("`{name}` isn't a table"),
                    })?,
            };
            let mut part = DocumentMut::new();
            *part.as_table_mut() = table;
            part.remove(VERSION_KEY);
            let read = SettingsFile::parse(&part.to_string(), self.registry);
            ignored.extend(read.problems().iter().map(super::ProblemKind::text));
            // Built again from what loaded: what doesn't fit is left out of the file.
            let mut clean = SettingsFile::empty();
            for (key, value) in read.values() {
                if let Some(setting) = self.registry.get(key) {
                    clean.set(setting, None, value.clone()).map_err(|_| {
                        StateError::ImportSyntax {
                            message: format!("`{key}` doesn't fit in a table"),
                        }
                    })?;
                }
            }
            for (device, values) in read.devices() {
                for (key, value) in values {
                    if let Some(setting) = self.registry.get(key) {
                        clean
                            .set(setting, Some(device), value.clone())
                            .map_err(|_| StateError::ImportSyntax {
                                message: format!("`{key}` doesn't fit in a table"),
                            })?;
                    }
                }
            }
            let text = clean.text().filter(|text| !text.trim().is_empty());
            contents.push(text);
        }
        let changes = self.replace(contents, || StateError::ImportSyntax {
            message: "a part can't be loaded".to_owned(),
        })?;
        Ok(Imported { changes, ignored })
    }
}

/// Removes the comments before and after every table and value in `table`.
fn clear_comments(table: &mut Table) {
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(inner) => {
                inner.decor_mut().clear();
                clear_comments(inner);
            }
            Item::Value(value) => value.decor_mut().clear(),
            Item::ArrayOfTables(_) | Item::None => {}
        }
    }
}
