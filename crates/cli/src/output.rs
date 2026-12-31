// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What `get` prints: a line per setting for people, JSON for scripts.

use crate::Stream;
use std::path::PathBuf;

use serde_json::{Value as Json, json};
use sway_things_core::conflict::{Known, Report};
use sway_things_core::generate::InvalidLine;
use sway_things_core::i18n::{tr, trf};
use sway_things_core::include::IncludeStatus;
use sway_things_core::msg;
use sway_things_core::paths::{Layer, Paths};
use sway_things_core::registry::{Registry, Scope, Setting, Value};
use sway_things_core::view::{Locked, SettingView, Source};

/// A setting as `get` shows it: what a row of the app shows, and the line of the user's config
/// that wins over the stored value, if one does.
pub(crate) struct Shown {
    key: &'static str,
    device: Option<String>,
    view: SettingView,
    overriding: Option<(PathBuf, usize)>,
}

impl Shown {
    /// `view` of `setting` (for `device`) with the user's line that wins over a stored value.
    pub(crate) fn of(
        setting: &'static Setting,
        device: Option<&str>,
        view: SettingView,
        status: &IncludeStatus,
        known: Known<'_>,
    ) -> Self {
        let overriding = if matches!(view.source, Source::Stored { .. }) {
            Report::check(status, setting, device, known).and_then(|report| {
                report
                    .overriding()
                    .map(|line| (line.file().to_owned(), line.line()))
            })
        } else {
            None
        };
        Self {
            key: setting.key(),
            device: device.map(str::to_owned),
            view,
            overriding,
        }
    }

    /// `key = value  (where it comes from)`.
    pub(crate) fn text(&self, paths: &Paths) -> String {
        format!(
            "{} = {}  ({})",
            name(self.key, self.device.as_deref()),
            self.view.value,
            self.notes(paths).join("; ")
        )
    }

    /// The same without the device, for a list grouped by device.
    fn text_in_group(&self, paths: &Paths) -> String {
        format!(
            "{} = {}  ({})",
            self.key,
            self.view.value,
            self.notes(paths).join("; ")
        )
    }

    fn notes(&self, paths: &Paths) -> Vec<String> {
        let mut notes = vec![match &self.view.source {
            Source::Stored { layer, for_type } => {
                let file = paths.relative(*layer).display().to_string();
                if *for_type && for_displays(self.key) {
                    // TRANSLATORS: Where `sway-things get` found a value: a settings file, with
                    // the value for every display.
                    trf(msg!("{file}, for every display"), &[("file", &file)])
                } else if *for_type {
                    // TRANSLATORS: Where `sway-things get` found a value: a settings file, with
                    // the value for every device of the input type.
                    trf(msg!("{file}, for the input type"), &[("file", &file)])
                } else {
                    file
                }
            }
            Source::Config { file, line } => trf(
                // TRANSLATORS: Where `sway-things get` found a value: a line of the user's config.
                msg!("your config: {file}:{line}"),
                &[("file", &file.display()), ("line", line)],
            ),
            // TRANSLATORS: Where `sway-things get` found a value: nowhere, it is the default.
            Source::Default => tr(msg!("default")).to_owned(),
            // TRANSLATORS: Where `sway-things get` found a value: nothing sets it, so it is what
            // sway chose for the display (its preferred mode, its place, a scale).
            Source::Session => tr(msg!("chosen by sway")).to_owned(),
            // TRANSLATORS: Where `sway-things get` found a value: what GSettings has now, set by
            // another tool or its default.
            Source::Desktop => tr(msg!("GSettings")).to_owned(),
        }];
        if let Some((file, line)) = &self.overriding {
            notes.push(trf(
                msg!("your config wins: {file}:{line}"),
                &[("file", &file.display()), ("line", line)],
            ));
        }
        if let Some(Locked::Unsupported(unmet)) = &self.view.locked {
            notes.push(unmet.text().translated());
        }
        if let Some(Locked::Missing(lack)) = &self.view.locked {
            notes.push(lack.text().translated());
        }
        notes
    }

    pub(crate) fn json(&self, paths: &Paths) -> Json {
        let source = match &self.view.source {
            Source::Stored { layer, for_type } => json!({
                "kind": match layer {
                    Layer::Shared => "shared",
                    Layer::Host => "host",
                },
                "file": paths.path(*layer).display().to_string(),
                "for_type": for_type,
            }),
            Source::Config { file, line } => json!({
                "kind": "config",
                "file": file.display().to_string(),
                "line": line,
            }),
            Source::Default => json!({ "kind": "default" }),
            Source::Session => json!({ "kind": "session" }),
            Source::Desktop => json!({ "kind": "gsettings" }),
        };
        let overridden_by = self
            .overriding
            .as_ref()
            .map(|(file, line)| json!({ "file": file.display().to_string(), "line": line }));
        let unsupported = match &self.view.locked {
            Some(Locked::Unsupported(unmet)) => Some(unmet.to_string()),
            _ => None,
        };
        let missing: Vec<&str> = match &self.view.locked {
            Some(Locked::Missing(lack)) => lack
                .all
                .iter()
                .chain(&lack.one_of)
                .map(|helper| helper.name)
                .collect(),
            _ => Vec::new(),
        };
        json!({
            "key": self.key,
            "device": self.device,
            "value": value(&self.view.value),
            "source": source,
            "line": self.view.line,
            "overridden_by": overridden_by,
            "unsupported": unsupported,
            "missing": missing,
        })
    }
}

/// Every setting of `all`, those of the whole session first, then those of each device under it.
pub(crate) fn list(all: &[Shown], paths: &Paths, out: &mut Stream<'_>) {
    let mut device = None;
    for shown in all {
        if shown.device != device {
            device.clone_from(&shown.device);
            if let Some(device) = &device {
                let heading = if of_collection(shown.key) {
                    // TRANSLATORS: The heading of a wallpaper collection's settings in
                    // `sway-things get`.
                    trf(msg!("collection {collection}"), &[("collection", device)])
                } else if of_workspace(shown.key) {
                    // TRANSLATORS: The heading of a workspace's settings in `sway-things get`.
                    trf(msg!("workspace {workspace}"), &[("workspace", device)])
                } else if of_scope(shown.key, Scope::PerApp) {
                    // TRANSLATORS: The heading of an app's settings in `sway-things get`.
                    trf(msg!("app {app}"), &[("app", device)])
                } else if for_displays(shown.key) {
                    // TRANSLATORS: The heading of a display's settings in `sway-things get`.
                    trf(msg!("display {display}"), &[("display", device)])
                } else {
                    // TRANSLATORS: The heading of a device's settings in `sway-things get`.
                    trf(msg!("device {device}"), &[("device", device)])
                };
                writeln!(out, "\n{heading}");
            }
        }
        if shown.device.is_some() {
            writeln!(out, "  {}", shown.text_in_group(paths));
        } else {
            writeln!(out, "{}", shown.text(paths));
        }
    }
}

/// The setting `key` as the user names it: with `--device`, `--collection`, `--workspace` or
/// `--app`, if it is for one.
pub(crate) fn name(key: &str, device: Option<&str>) -> String {
    match device {
        Some(collection) if of_collection(key) => format!("{key} --collection {collection}"),
        Some(workspace) if of_workspace(key) => format!("{key} --workspace {workspace}"),
        Some(app) if of_scope(key, Scope::PerApp) => format!("{key} --app {app}"),
        Some(device) => format!("{key} --device {device}"),
        None => key.to_owned(),
    }
}

/// Whether the setting `key` is set per display, so its values for one are a display's, not an
/// input device's.
fn for_displays(key: &str) -> bool {
    Registry::builtin()
        .get(key)
        .is_some_and(|setting| setting.scope() == Scope::PerOutput)
}

/// Whether the setting `key` is one of a wallpaper collection.
fn of_collection(key: &str) -> bool {
    Registry::builtin()
        .get(key)
        .is_some_and(|setting| setting.scope() == Scope::PerCollection)
}

/// Whether the setting `key` is one of a workspace.
fn of_workspace(key: &str) -> bool {
    of_scope(key, Scope::PerWorkspace)
}

/// Whether the setting `key` has the scope `scope`.
fn of_scope(key: &str, scope: Scope) -> bool {
    Registry::builtin()
        .get(key)
        .is_some_and(|setting| setting.scope() == scope)
}

/// A line of a generated file that sway rejected, with the settings it comes from.
pub(crate) fn invalid_line(line: &InvalidLine) -> String {
    let place = match line.line {
        0 => String::new(),
        number => trf(msg!("line {number}: "), &[("number", &number)]),
    };
    let source = line
        .source
        .as_ref()
        .map(|source| {
            let keys = source.keys.join(", ");
            // TRANSLATORS: After a line of a generated file: the settings it comes from.
            trf(
                msg!(" (from {settings})"),
                &[("settings", &name(&keys, source.device.as_deref()))],
            )
        })
        .unwrap_or_default();
    format!("{place}{}{source}", line.message)
}

/// A value as JSON: a boolean, a number, a list of strings, or a string for the others.
pub(super) fn value(value: &Value) -> Json {
    match value {
        Value::Bool(value) => json!(value),
        Value::Integer(value) => json!(value),
        Value::Decimal(value) => json!(value),
        Value::List(items) => json!(items),
        Value::Choice(_) | Value::Color(_) | Value::Text(_) => json!(value.to_string()),
    }
}
