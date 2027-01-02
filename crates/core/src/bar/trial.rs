// SPDX-FileCopyrightText: 2027 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The note of a new bar that waits to be kept (`bar-trial.json` next to the history): if the app
//! ends before the user said whether to keep it, the next start brings the bar before back.
//!
//! The order of the writes is what it rests on:
//!
//! 1. [`begin`] writes the note, with the bar before and the new one, before anything of the new
//!    one is written.
//! 2. The new bar is written, the items first, the settings a moment later.
//! 3. Kept: [`end`] removes the note, and only then the bar counts as kept. Not kept: the bar
//!    before is written, and [`end`] removes the note after that.
//!
//! So a note says that nobody kept the new bar, whatever of it is on the disk. [`recover`]
//! brings back only what the new bar changed, and nothing at all if one of those was changed to
//! something else since, by hand or from the command line: then it is the user's bar.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde::{Deserialize, Serialize};

use super::Modules;
use crate::atomic;
use crate::best_effort::repeated_later;
use crate::registry::{Value, bar as keys};
use crate::state::{State, StoredBar};

/// The format of the note. Another one is none of ours.
const VERSION: u32 = 1;

/// A change of settings, each with its stored value, `None` for the default.
pub type Values = Vec<(&'static str, Option<Value>)>;

/// The bar before and the new one, as the note has them.
#[derive(Debug, Serialize, Deserialize)]
struct Note {
    version: u32,
    before: Bar,
    after: Bar,
}

/// A bar in the note: its stored settings, as they are typed on the command line, and the text of
/// `bar.jsonc`.
#[derive(Debug, Serialize, Deserialize)]
struct Bar {
    settings: BTreeMap<String, String>,
    items: String,
}

impl Bar {
    fn of(values: &BTreeMap<&'static str, Value>, items: String) -> Self {
        Self {
            settings: values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.to_string()))
                .collect(),
            items,
        }
    }

    /// The stored settings; `None` if one isn't a setting of the bar or has no such value.
    fn values(&self, state: &State) -> Option<BTreeMap<&'static str, Value>> {
        self.settings
            .iter()
            .filter(|(key, _)| key.starts_with("bar."))
            .map(|(key, text)| {
                let setting = state.registry().get(key)?;
                Some((setting.key(), setting.kind().parse(text).ok()?))
            })
            .collect()
    }
}

/// A new bar nobody kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Unfinished {
    /// What it changed, and the bar program.
    pub after: Values,
    /// The same as before it.
    pub before: Values,
    /// The items before it and as they are now, where it changed them.
    pub modules: Option<(Modules, Modules)>,
}

/// Notes that `values` and `modules` are about to replace those of the bar `before`, and wait to be
/// kept. Call it before anything of them is written.
///
/// # Errors
///
/// The I/O error. The new bar would stay then if the app ended.
///
/// # Blocking
///
/// Writes the note, synced to the disk.
pub fn begin(
    state: &State,
    before: &StoredBar,
    values: &[(&'static str, Option<Value>)],
    modules: Option<&Modules>,
) -> io::Result<()> {
    let items = before.items.clone().unwrap_or_default();
    let mut after = before.values.clone();
    for (key, value) in values {
        match value {
            Some(value) => after.insert(key, value.clone()),
            None => after.remove(key),
        };
    }
    let note = Note {
        version: VERSION,
        after: Bar::of(&after, modules.map_or_else(|| items.clone(), Modules::text)),
        before: Bar::of(&before.values, items),
    };
    let text = serde_json::to_string(&note).map_err(io::Error::other)?;
    atomic::write(state.paths().bar_trial(), &text)
}

/// Removes the note: the new bar is kept from now on, or the one before is back on the disk.
///
/// # Errors
///
/// The I/O error; the next start would bring the bar before back then.
///
/// # Blocking
///
/// Removes the note and syncs its directory to the disk.
pub fn end(state: &State) -> io::Result<()> {
    atomic::remove(state.paths().bar_trial())
}

/// The new bar that nobody kept before the app ended, to be taken back: call [`end`] once that is
/// saved. A note with nothing to take back is removed.
///
/// # Blocking
///
/// Reads the note and the definitions of the items, or removes the note.
pub fn recover(state: &State) -> Option<Unfinished> {
    let found = unfinished(state);
    if found.is_none() {
        // One that stays is looked at again with the next start.
        repeated_later(end(state));
    }
    found
}

/// The new bar that nobody kept before the app ended, if the disk still has any of it.
fn unfinished(state: &State) -> Option<Unfinished> {
    let text = std::fs::read_to_string(state.paths().bar_trial()).ok()?;
    let note: Note = serde_json::from_str(&text).ok()?;
    if note.version != VERSION {
        return None;
    }
    let (before, after) = (note.before.values(state)?, note.after.values(state)?);
    let now = state.bar_values();
    let changed: BTreeSet<&'static str> = before
        .keys()
        .chain(after.keys())
        .copied()
        .filter(|key| before.get(key) != after.get(key))
        .collect();
    let of = |bar: &BTreeMap<&'static str, Value>, key| bar.get(key).cloned();
    let others = changed
        .iter()
        .any(|key| now.get(key) != before.get(key) && now.get(key) != after.get(key));
    if others {
        return None;
    }
    let items_before = Modules::from_text(&note.before.items).ok()?;
    let items_after = Modules::from_text(&note.after.items).ok()?;
    let items_now = Modules::from_text(&state.bar().items?).ok()?;
    let modules = if items_before.same(&items_after) || items_now.same(&items_before) {
        None
    } else if items_now.same(&items_after) {
        Some((items_before, items_now))
    } else {
        return None;
    };
    if modules.is_none() && changed.iter().all(|key| now.get(key) == before.get(key)) {
        return None;
    }
    let mut named = changed;
    named.insert(keys::BACKEND);
    let values = |bar| named.iter().map(|key| (*key, of(bar, key))).collect();
    Some(Unfinished {
        after: values(&after),
        before: values(&before),
        modules,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::paths::Paths;
    use crate::registry::Registry;

    /// The settings and the items of the bar before, and of the new one.
    const BEFORE: &str = "version = 1\n[bar]\nbackend = \"swaybar\"\nheight = 24\n";
    const AFTER: &str =
        "version = 1\n[bar]\nbackend = \"waybar\"\nmodules_left = [\"a,b\", \"c\"]\n";

    fn items(format: &str) -> Modules {
        let mut modules = Modules::default();
        let definition = json!({ "format": format });
        modules.set("clock", definition.as_object().unwrap().clone());
        modules
    }

    fn state(dir: &Path) -> State {
        let paths = Paths::new(dir, &dir.join("state"), "laptop").unwrap();
        State::load(Registry::builtin(), paths)
    }

    fn write(dir: &Path, settings: &str, items: &Modules) {
        fs::write(dir.join("settings.toml"), settings).unwrap();
        fs::write(dir.join("bar.jsonc"), items.text()).unwrap();
    }

    /// The new bar of [`AFTER`] as a change of [`BEFORE`].
    fn change() -> Values {
        let list = ["a,b", "c"].map(ToOwned::to_owned).to_vec();
        vec![
            (keys::BACKEND, Some(Value::Choice("waybar".to_owned()))),
            (keys::MODULES_LEFT, Some(Value::List(list))),
            (keys::HEIGHT, None),
        ]
    }

    /// The bar before on the disk, and the note of the new one.
    fn begun() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), BEFORE, &items("before"));
        let state = state(dir.path());
        begin(&state, &state.bar(), &change(), Some(&items("after"))).unwrap();
        dir
    }

    /// Puts what [`unfinished`] says back, as the app does.
    fn taken_back(dir: &Path) -> bool {
        let mut state = state(dir);
        let Some(found) = unfinished(&state) else {
            return false;
        };
        for (key, value) in found.before {
            match value {
                Some(value) => state.set(key, None, value, None).unwrap(),
                None => {
                    state.reset(key, None).unwrap();
                }
            }
        }
        let access = crate::include::WriteAccess::for_tests();
        state.save(&access).unwrap();
        if let Some((before, now)) = found.modules {
            let path = state.paths().bar_items().to_owned();
            before.changed_from(&now).save(&path, &access).unwrap();
        }
        true
    }

    #[test]
    fn whatever_was_written_when_the_app_ended_the_bar_before_comes_back() {
        // Nothing yet, the items alone, both, and the settings alone: already undone by half.
        for (settings, now, back) in [
            (BEFORE, "before", false),
            (BEFORE, "after", true),
            (AFTER, "after", true),
            (AFTER, "before", true),
        ] {
            let dir = begun();
            let was = state(dir.path()).bar();
            write(dir.path(), settings, &items(now));
            assert_eq!(taken_back(dir.path()), back, "{settings} {now}");
            let bar = state(dir.path()).bar();
            assert_eq!(bar.values, was.values, "{settings} {now}");
            let text = bar.items.unwrap();
            assert!(Modules::from_text(&text).unwrap().same(&items("before")));
        }
    }

    #[test]
    fn a_kept_bar_stays_also_if_the_app_ends_right_after() {
        let dir = begun();
        write(dir.path(), AFTER, &items("after"));
        // The first thing _Keep_ does; nothing it does later matters.
        end(&state(dir.path())).unwrap();
        assert_eq!(unfinished(&state(dir.path())), None);
        // Nor is a note that is gone already a failure.
        end(&state(dir.path())).unwrap();
    }

    #[test]
    fn a_bar_changed_since_is_the_users() {
        let dir = begun();
        write(
            dir.path(),
            &AFTER.replace("waybar", "none"),
            &items("after"),
        );
        assert_eq!(unfinished(&state(dir.path())), None);
        write(dir.path(), AFTER, &items("by hand"));
        assert_eq!(unfinished(&state(dir.path())), None);
        // What the new bar didn't change stays as it is now.
        let other = format!("{AFTER}spacing = 9\n[windows.gaps]\ninner = 3\n");
        write(dir.path(), &other, &items("after"));
        assert!(taken_back(dir.path()));
        let state = state(dir.path());
        assert_eq!(state.get(keys::SPACING, None), Some(&Value::Integer(9)));
        assert_eq!(state.get(keys::HEIGHT, None), Some(&Value::Integer(24)));
        assert_eq!(state.get(keys::MODULES_LEFT, None), None);
    }

    #[test]
    fn a_note_that_cannot_be_read_changes_nothing() {
        let dir = begun();
        write(dir.path(), AFTER, &items("after"));
        let note = state(dir.path()).paths().bar_trial().to_owned();
        let text = fs::read_to_string(&note).unwrap();
        for broken in [
            "",
            "{",
            &text.replace("\"version\":1", "\"version\":2"),
            &text.replace("bar.height", "bar.no_such"),
        ] {
            fs::write(&note, broken).unwrap();
            assert_eq!(super::recover(&state(dir.path())), None, "{broken}");
            assert!(!note.exists());
        }
        assert_eq!(super::recover(&state(dir.path())), None);
    }
}
