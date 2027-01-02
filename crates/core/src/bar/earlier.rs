// SPDX-FileCopyrightText: 2027 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The earlier bars, to go back to: what the history holds of the bar ([`State::earlier_bars`]),
//! as a bar to set up. Only the bar comes back, no setting of another page.
//!
//! Which bars of the user's it showed in place of isn't part of it: that follows from their sway
//! config as it is now, as for a new bar.

use std::time::SystemTime;

use super::fresh::{Setup, settings};
use super::templates::{self, Template};
use super::{Backend, Modules};
use crate::notifications::Daemon;
use crate::registry::{Value, bar as keys};
use crate::state::{EarlierBar, State, StateError};

/// A bar of the history as one to set up.
#[derive(Debug, Clone, PartialEq)]
pub struct Earlier {
    /// Until when it was in use.
    pub until: SystemTime,
    /// The program that showed it.
    pub program: Backend,
    /// The bar.
    pub setup: Setup,
}

/// The earlier bars of `state`, newest first. One whose items can't be read is left out.
///
/// # Errors
///
/// [`StateError::Io`] if the history can't be read.
///
/// # Blocking
///
/// Reads the history and the definitions of the items now.
pub fn earlier(state: &State) -> Result<Vec<Earlier>, StateError> {
    let bars = state.earlier_bars()?;
    // The items of a bar from before the history kept them: those of now.
    let now = Modules::load(state.paths().bar_items()).unwrap_or_default();
    Ok(bars
        .into_iter()
        .filter_map(|bar| Earlier::of(bar, &now))
        .collect())
}

impl Earlier {
    /// `bar` as one to set up, with the items `now` where its own aren't known.
    fn of(bar: EarlierBar, now: &Modules) -> Option<Self> {
        let EarlierBar { until, mut bar } = bar;
        let modules = match bar.items.as_deref() {
            Some(text) => Modules::from_text(text).ok()?,
            None => now.clone(),
        };
        let program = match bar.values.get(keys::BACKEND) {
            Some(Value::Choice(program)) if program == "waybar" => Backend::Waybar,
            Some(Value::Choice(program)) if program == "swaybar" => Backend::Swaybar,
            _ => return None,
        };
        let templates = templates_of(&modules, &bar.values);
        let values = settings()
            .chain([keys::STATUS_COMMAND])
            .map(|key| (key, bar.values.remove(key)))
            .collect();
        Some(Self {
            until,
            program,
            setup: Setup {
                values,
                modules,
                templates,
            },
        })
    }
}

/// The templates whose script or menu the items run that a bar with `values` and `modules` shows:
/// the files may be gone since.
fn templates_of(
    modules: &Modules,
    values: &std::collections::BTreeMap<&'static str, Value>,
) -> Vec<&'static Template> {
    let lists = [
        keys::MODULES_LEFT,
        keys::MODULES_CENTER,
        keys::MODULES_RIGHT,
    ]
    .map(|key| match values.get(key) {
        Some(Value::List(items)) => items.clone(),
        _ => Vec::new(),
    });
    let mut found: Vec<&'static Template> = Vec::new();
    for name in modules.shown(&lists) {
        let (Some(template), Some(definition)) =
            (templates::of_item(&name), modules.definition(&name))
        else {
            continue;
        };
        let definition = serde_json::Value::Object(definition).to_string();
        // The bell has one template per notification daemon.
        let used = [template, template.for_daemon(Some(Daemon::Mako))]
            .into_iter()
            .find(|template| {
                let files = template.script.iter().chain(&template.menu);
                files.into_iter().any(|(file, _)| definition.contains(file))
            });
        if let Some(used) = used.filter(|used| !found.contains(used)) {
            found.push(used);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::bar::WaybarFiles;
    use crate::paths::Paths;
    use crate::registry::Registry;

    /// A history with the bar `settings` and `items`, in use for a day.
    fn history(dir: &std::path::Path, settings: &str, items: Option<&str>) -> State {
        let snapshot = dir.join("state/history/20270101T120000Z");
        fs::create_dir_all(&snapshot).unwrap();
        fs::write(snapshot.join("settings.toml"), settings).unwrap();
        if let Some(items) = items {
            fs::write(snapshot.join("bar.jsonc"), items).unwrap();
        }
        fs::write(snapshot.join("bar-since"), "1798700000\n").unwrap();
        let paths = Paths::new(dir, &dir.join("state"), "laptop").unwrap();
        State::load(Registry::builtin(), paths)
    }

    #[test]
    fn an_earlier_bar_is_one_to_set_up() {
        let dir = tempfile::tempdir().unwrap();
        let files = WaybarFiles::in_config_dir(dir.path());
        let power = templates::find("power").unwrap();
        let mut modules = Modules::default();
        for (name, definition) in power.definitions(&files, "") {
            modules.set(&name, definition);
        }
        let list = format!("modules_right = [\"clock\", \"{}\"]", power.module_name());
        let settings = format!(
            "version = 1\n[windows.gaps]\ninner = 9\n[bar]\nbackend = \"waybar\"\n\
             take_over = [\"bar-0\"]\nheight = 41\n{list}\n"
        );
        let state = history(dir.path(), &settings, Some(&modules.text()));
        let found = earlier(&state).unwrap();
        assert_eq!(found.len(), 1);
        let bar = &found[0];
        assert_eq!(bar.program, Backend::Waybar);
        assert_eq!(bar.until, UNIX_EPOCH + Duration::from_secs(1_798_804_800));
        assert_eq!(bar.setup.modules, modules);
        assert_eq!(bar.setup.templates, [power]);
        let value = |key: &str| {
            let found = bar.setup.values.iter().find(|(name, _)| *name == key);
            found.map(|(_, value)| value.clone())
        };
        assert_eq!(value(keys::HEIGHT), Some(Some(Value::Integer(41))));
        // What it didn't set goes back to the default, and the swaybar command with it.
        assert_eq!(value(keys::SPACING), Some(None));
        assert_eq!(value(keys::STATUS_COMMAND), Some(None));
        // Set up anew, as the user's sway config needs it now.
        assert_eq!(value(keys::TAKE_OVER), None);
        assert!(
            bar.setup
                .values
                .iter()
                .all(|(key, _)| key.starts_with("bar."))
        );
    }

    #[test]
    fn a_bar_whose_items_cannot_be_read_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let settings = "version = 1\n[bar]\nbackend = \"swaybar\"\n";
        let state = history(dir.path(), settings, Some("{ broken"));
        assert_eq!(earlier(&state).unwrap(), []);
        let state = history(dir.path(), settings, Some(""));
        assert_eq!(earlier(&state).unwrap()[0].program, Backend::Swaybar);
    }
}
