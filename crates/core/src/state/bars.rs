// SPDX-FileCopyrightText: 2027 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bars in the history: which of its snapshots hold a bar to go back to.
//!
//! Every save takes a snapshot, so trying five opacities leaves five nearly equal bars. A bar to go
//! back to is one that was in use for a while ([`USED`]) or that another one replaced as a whole
//! ([`State::note_replaced_bar`]). The last [`BARS`] different ones stay in the history even when
//! newer snapshots, of any page, push out the others.
//!
//! A snapshot holds what was in effect until it was taken. Since when says a file of its own in it,
//! as the snapshots from before may be gone later:
//!
//! ```text
//! history/20261110T142355Z/
//! ├── settings.toml
//! ├── bar.jsonc
//! ├── bar-since      # seconds since 1970; only with a bar
//! └── bar-replaced   # empty; only where another bar replaced this one as a whole
//! ```
//!
//! A snapshot of an older version has neither. Its `bar-since` is worked out from the snapshots
//! before it, while they are there, and added with the next save.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::file::SettingsFile;
use super::{Disk, State, StateError, history};
use crate::atomic;
use crate::best_effort::repeated_later;
use crate::paths::Layer;
use crate::registry::{Registry, Setting, Value, bar as keys};

/// How many different bars to go back to there are at most.
const BARS: usize = 10;
/// How long a bar was in use at least to go back to it.
const USED: Duration = Duration::from_secs(10 * 60);
/// The file of a snapshot that says since when its bar was in use.
const SINCE: &str = "bar-since";
/// The file of a snapshot whose bar another one replaced as a whole.
const REPLACED: &str = "bar-replaced";
/// The second line of [`SINCE`] in a snapshot from before the history kept the bar's items.
const NO_ITEMS: &str = "without items";

/// The bar as the settings and the file of its items hold it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoredBar {
    /// The stored settings of the bar. One that isn't there has its default.
    pub values: BTreeMap<&'static str, Value>,
    /// The definitions of its items, the text of `bar.jsonc`, empty without one. `None` where
    /// they aren't known: a snapshot from before the history kept them.
    pub items: Option<String>,
}

/// The settings of the bar in `registry`.
fn settings(registry: &'static Registry) -> impl Iterator<Item = &'static str> {
    registry
        .iter()
        .map(Setting::key)
        .filter(|key| key.starts_with("bar."))
}

impl StoredBar {
    /// Whether Sway Things shows a bar with these settings, not the user's sway config.
    pub fn shows(&self) -> bool {
        matches!(self.values.get(keys::BACKEND), Some(Value::Choice(program)) if program != "none")
    }

    /// Whether both look and work the same. In place of which bars of the user's they show doesn't
    /// count, nor items that aren't known.
    pub fn is_same(&self, other: &Self) -> bool {
        let of = |bar: &Self| {
            let mut values = bar.values.clone();
            values.remove(keys::TAKE_OVER);
            values
        };
        let items = match (&self.items, &other.items) {
            (Some(items), Some(others)) => items == others,
            _ => true,
        };
        items && of(self) == of(other)
    }
}

/// A bar of the history to go back to.
#[derive(Debug, Clone, PartialEq)]
pub struct EarlierBar {
    /// Until when it was in use.
    pub until: SystemTime,
    /// The bar.
    pub bar: StoredBar,
}

/// A snapshot with what it says about the bar.
struct Held {
    id: String,
    until: SystemTime,
    bar: StoredBar,
    /// Since when the bar was in use, in seconds since 1970.
    since: u64,
    /// Whether the snapshot says so itself.
    noted: bool,
    replaced: bool,
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

impl Held {
    /// Whether it is a bar to go back to.
    fn counts(&self) -> bool {
        let used = seconds(self.until).saturating_sub(self.since);
        self.bar.shows() && (self.replaced || used >= USED.as_secs())
    }

    /// Since when `bar`, in effect after this snapshot was taken, was in use.
    fn since_of(&self, bar: &StoredBar) -> u64 {
        if self.bar.shows() && self.bar.is_same(bar) {
            self.since
        } else {
            seconds(self.until)
        }
    }

    /// What [`SINCE`] says in a snapshot of `bar`, in use since `since`.
    fn note(bar: &StoredBar, since: u64) -> String {
        match bar.items {
            Some(_) => format!("{since}\n"),
            None => format!("{since}\n{NO_ITEMS}\n"),
        }
    }
}

/// The first `count` different bars of `held`, newest first, to go back to from `now`.
fn different<'a>(held: &'a [Held], now: Option<&StoredBar>, count: usize) -> Vec<&'a Held> {
    let mut bars: Vec<&Held> = Vec::new();
    for one in held.iter().rev().filter(|one| one.counts()) {
        if bars.len() == count {
            break;
        }
        let known = now.is_some_and(|now| now.is_same(&one.bar))
            || bars.iter().any(|newer| newer.bar.is_same(&one.bar));
        if !known {
            bars.push(one);
        }
    }
    bars
}

impl State {
    /// The bar as it is set up now.
    pub fn bar(&self) -> StoredBar {
        let items = Disk::read(self.paths.bar_items()).content();
        StoredBar {
            values: self.bar_values(),
            items: Some(items.unwrap_or_default()),
        }
    }

    /// The stored settings of the bar.
    pub fn bar_values(&self) -> BTreeMap<&'static str, Value> {
        settings(self.registry)
            .filter_map(|key| Some((key, self.get(key, None)?.clone())))
            .collect()
    }

    /// The last different bars that were in use for a while or replaced as a whole, newest first,
    /// without the one set up now.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if the history can't be read. A snapshot that can't be is left out.
    pub fn earlier_bars(&self) -> Result<Vec<EarlierBar>, StateError> {
        let held = self
            .held_bars()
            .map_err(|source| self.history_error(source))?;
        Ok(different(&held, Some(&self.bar()), BARS)
            .into_iter()
            .map(|held| EarlierBar {
                until: held.until,
                bar: held.bar.clone(),
            })
            .collect())
    }

    /// Notes that another bar replaced `bar` as a whole, so it is one to go back to however short
    /// it was in use. Call it once the other one is saved: the newest snapshot with `bar` says so.
    ///
    /// # Errors
    ///
    /// [`StateError::Io`] if the history can't be read or written.
    ///
    /// # Blocking
    ///
    /// Reads the history and writes the note.
    pub fn note_replaced_bar(&self, bar: &StoredBar) -> Result<(), StateError> {
        if !bar.shows() {
            return Ok(());
        }
        let noted = self.held_bars().and_then(|held| {
            match held.iter().rev().find(|held| held.bar.is_same(bar)) {
                Some(held) => {
                    atomic::write(&self.paths.history().join(&held.id).join(REPLACED), "")
                }
                None => Ok(()),
            }
        });
        noted.map_err(|source| self.history_error(source))
    }

    /// The snapshots, oldest first, with the bar each holds.
    fn held_bars(&self) -> io::Result<Vec<Held>> {
        let mut all: Vec<Held> = Vec::new();
        for snapshot in history::list(self.paths.history())?.iter().rev() {
            let (bar, since, replaced) = self.held_by(snapshot.id());
            let noted = since.is_some();
            // Nothing says since when the first one was in use: as long as anyone remembers.
            let since =
                since.unwrap_or_else(|| all.last().map_or(0, |before| before.since_of(&bar)));
            all.push(Held {
                id: snapshot.id().to_owned(),
                until: snapshot.taken_at(),
                bar,
                since,
                noted,
                replaced,
            });
        }
        Ok(all)
    }

    /// The bar the snapshot `id` holds, since when it was in use, as the snapshot says, and whether
    /// it was replaced as a whole. No bar where it can't be read.
    fn held_by(&self, id: &str) -> (StoredBar, Option<u64>, bool) {
        let relative = [
            self.paths.relative(Layer::Shared),
            self.paths.relative(Layer::Host),
            self.bar_items_name(),
            PathBuf::from(SINCE),
            PathBuf::from(REPLACED),
        ];
        let paths = relative.each_ref().map(PathBuf::as_path);
        let Ok(contents) = history::read(self.paths.history(), id, &paths) else {
            return (StoredBar::default(), None, false);
        };
        let [shared, host, items, since, replaced] = contents.as_slice() else {
            return (StoredBar::default(), None, false);
        };
        let values = self.bar_values_in(shared.as_deref(), host.as_deref());
        let mut note = since.as_deref().unwrap_or_default().lines();
        let since = note.next().and_then(|since| since.parse().ok());
        // Without a file of items: none were defined, or the history didn't keep them yet.
        let known = since.is_some() && note.next() != Some(NO_ITEMS);
        let items = items.clone().or_else(|| known.then(String::new));
        (StoredBar { values, items }, since, replaced.is_some())
    }

    /// The settings of the bar that the texts of the two settings files store.
    fn bar_values_in(
        &self,
        shared: Option<&str>,
        host: Option<&str>,
    ) -> BTreeMap<&'static str, Value> {
        let layers =
            [host, shared].map(|text| SettingsFile::parse(text.unwrap_or_default(), self.registry));
        settings(self.registry)
            .filter_map(|key| {
                let value = layers.iter().find_map(|layer| layer.get(key, None))?;
                Some((key, value.clone()))
            })
            .collect()
    }

    /// The bar in `files`, those of a snapshot that is about to be taken: the shared settings, this
    /// machine's, and the definitions of the items.
    pub(super) fn bar_on_disk(&self, files: &[history::File]) -> StoredBar {
        let text = |at: usize| files.get(at).and_then(|(_, content)| content.as_deref());
        StoredBar {
            values: self.bar_values_in(text(0), text(1)),
            items: Some(text(2).unwrap_or_default().to_owned()),
        }
    }

    /// What a snapshot of `bar` taken now says about it: a file to go with the others.
    pub(super) fn bar_note(&self, bar: &StoredBar) -> io::Result<Option<history::File>> {
        if !bar.shows() {
            return Ok(None);
        }
        let held = self.held_bars()?;
        let since = held.last().map_or(0, |newest| newest.since_of(bar));
        Ok(Some((PathBuf::from(SINCE), Some(Held::note(bar, since)))))
    }

    /// The snapshots that stay however old they are: those of the bars to go back to. Snapshots of
    /// an older version get their note first.
    ///
    /// # Blocking
    ///
    /// Reads the history and writes the notes.
    pub(super) fn spared_snapshots(&self) -> io::Result<BTreeSet<String>> {
        let held = self.held_bars()?;
        for one in held.iter().filter(|one| one.bar.shows() && !one.noted) {
            let path = self.paths.history().join(&one.id).join(SINCE);
            // One that can't be written is worked out again with the next save.
            repeated_later(atomic::write(&path, &Held::note(&one.bar, one.since)));
        }
        // One more than are shown: the one set up now isn't, but may be again.
        Ok(different(&held, None, BARS + 1)
            .into_iter()
            .map(|held| held.id.clone())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;
    use crate::paths::Paths;

    /// A minute, in seconds.
    const MINUTE: u64 = 60;
    /// When the tests start.
    const START: u64 = 1_800_000_000;

    struct Fixture {
        dir: TempDir,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().unwrap(),
            }
        }

        fn state(&self) -> State {
            let paths = Paths::new(self.dir.path(), &self.dir.path().join("state"), "laptop");
            State::load(Registry::builtin(), paths.unwrap())
        }

        /// Has a save `minute` minutes after the start replace what is on disk, a bar of `height`
        /// (0: no bar) with the definitions `items` and gaps of `gaps`.
        fn replaced(&self, minute: u64, height: u64, items: &str, gaps: u64) {
            self.write(height, items, gaps);
            let now = UNIX_EPOCH + Duration::from_secs(START + minute * MINUTE);
            self.state().take_snapshot_at(now).unwrap();
        }

        fn write(&self, height: u64, items: &str, gaps: u64) {
            let bar = match height {
                0 => String::new(),
                _ => format!("[bar]\nbackend = \"waybar\"\nheight = {height}\n"),
            };
            let text = format!("version = 1\n[windows.gaps]\ninner = {gaps}\n{bar}");
            fs::write(self.dir.path().join("settings.toml"), text).unwrap();
            fs::write(self.dir.path().join("bar.jsonc"), items).unwrap();
        }

        /// A snapshot as version 0.15 took it: the settings alone.
        fn old(&self, minute: u64, height: u64, gaps: u64) {
            self.replaced(minute, height, "", gaps);
            let newest = self.snapshots().remove(0);
            for name in [SINCE, "bar.jsonc"] {
                fs::remove_file(newest.join(name)).unwrap_or_default();
            }
        }

        fn snapshots(&self) -> Vec<PathBuf> {
            let history = self.dir.path().join("state/history");
            let all = history::list(&history).unwrap();
            all.iter().map(|one| history.join(one.id())).collect()
        }

        /// The heights of the bars to go back to, and until which minute each was in use.
        fn earlier(&self) -> Vec<(i64, u64)> {
            self.state()
                .earlier_bars()
                .unwrap()
                .iter()
                .map(|earlier| {
                    let Some(Value::Integer(height)) = earlier.bar.values.get(keys::HEIGHT) else {
                        panic!("no height: {earlier:?}");
                    };
                    (*height, (seconds(earlier.until) - START) / MINUTE)
                })
                .collect()
        }
    }

    #[test]
    fn a_bar_to_go_back_to_was_in_use_for_a_while() {
        let fixture = Fixture::new();
        // No bar yet, then one that stays while other pages change.
        fixture.replaced(0, 0, "", 1);
        fixture.replaced(5, 30, "", 1);
        fixture.replaced(12, 30, "", 2);
        // Three heights tried within a minute each.
        for (minute, height) in [(13, 31), (14, 32), (15, 33)] {
            fixture.replaced(minute, height, "", 2);
        }
        fixture.replaced(40, 34, "", 2);
        fixture.write(35, "", 2);
        assert_eq!(fixture.earlier(), [(34, 40), (30, 12)]);
        // The one set up now isn't an earlier one.
        fixture.write(34, "", 2);
        assert_eq!(fixture.earlier(), [(30, 12)]);
        // Other definitions of the items make it another bar.
        fixture.write(34, "other", 2);
        assert_eq!(fixture.earlier(), [(34, 40), (30, 12)]);
    }

    #[test]
    fn a_bar_replaced_as_a_whole_counts_however_short_it_was_in_use() {
        let fixture = Fixture::new();
        fixture.replaced(0, 30, "", 1);
        fixture.replaced(1, 31, "", 1);
        fixture.replaced(2, 32, "", 1);
        fixture.write(33, "", 1);
        // Nothing says since when the first one was in use.
        assert_eq!(fixture.earlier(), [(30, 0)]);
        let state = fixture.state();
        let mut replaced = state.bar();
        replaced.values.insert(keys::HEIGHT, Value::Integer(31));
        // In place of which bars it showed makes no other bar of it.
        let others = Value::List(vec!["bar-0".to_owned()]);
        replaced.values.insert(keys::TAKE_OVER, others);
        state.note_replaced_bar(&replaced).unwrap();
        assert_eq!(fixture.earlier(), [(31, 1), (30, 0)]);
        // The user's own bar is none of the history.
        state.note_replaced_bar(&StoredBar::default()).unwrap();
        assert_eq!(fixture.earlier().len(), 2);
    }

    #[test]
    fn the_last_bars_stay_and_the_history_stays_small() {
        let fixture = Fixture::new();
        // A hundred bars, each used for an hour, the first ones gone for good.
        for bar in 0..100 {
            fixture.replaced(bar * MINUTE, 20 + bar, "", 1);
            assert!(fixture.snapshots().len() <= history::LIMIT + BARS + 1);
        }
        // Then only other pages change: the bars stay, however many changes there are.
        for change in 0..300 {
            fixture.replaced(100 * MINUTE + change, 200, "", change + 2);
            assert!(fixture.snapshots().len() <= history::LIMIT + BARS + 1);
        }
        let heights: Vec<i64> = fixture
            .earlier()
            .iter()
            .map(|(height, _)| *height)
            .collect();
        assert_eq!(heights, [119, 118, 117, 116, 115, 114, 113, 112, 111, 110]);
        // The same again once the bar of now isn't the one that fills the history.
        fixture.write(201, "", 1);
        assert_eq!(fixture.earlier()[0].0, 200);
        assert_eq!(fixture.earlier().len(), BARS);
    }

    #[test]
    fn bars_tried_for_a_moment_push_out_none() {
        let fixture = Fixture::new();
        fixture.replaced(0, 0, "", 1);
        fixture.replaced(60, 30, "", 1);
        // A slider moved for an hour and a half, and back to the same bars again and again.
        for second in 0..100 {
            fixture.replaced(61 + second, 40 + second % 7, "", 1);
        }
        assert_eq!(fixture.earlier(), [(30, 60)]);
        assert_eq!(fixture.snapshots().len(), history::LIMIT + 1);
    }

    #[test]
    fn a_snapshot_that_cannot_be_read_is_left_out_and_goes_in_time() {
        let fixture = Fixture::new();
        fixture.replaced(0, 30, "", 1);
        fixture.replaced(60, 31, "", 1);
        let broken = fixture.snapshots().remove(0);
        fs::write(broken.join("settings.toml"), b"\xff\xfe").unwrap();
        // One more with a broken note, which counts as none.
        fixture.replaced(120, 32, "", 1);
        fs::write(fixture.snapshots()[0].join(SINCE), "yesterday").unwrap();
        fixture.write(33, "", 1);
        assert_eq!(fixture.earlier(), [(32, 120), (30, 0)]);
        for change in 0..60 {
            fixture.replaced(200 + change, 33, "", change + 2);
        }
        assert!(!broken.exists());
        assert!(fixture.snapshots().len() <= history::LIMIT + 2);
        assert_eq!(fixture.earlier(), [(32, 120), (30, 0)]);
    }

    #[test]
    fn a_history_of_version_0_15_is_read_as_before() {
        let fixture = Fixture::new();
        fixture.old(0, 0, 1);
        fixture.old(5, 30, 1);
        fixture.old(30, 30, 2);
        fixture.old(31, 31, 2);
        fixture.old(90, 32, 2);
        fixture.write(33, "{}", 2);
        assert_eq!(fixture.earlier(), [(32, 90), (30, 30)]);
        // Nothing is known of the items then: a restore leaves those of now.
        let state = fixture.state();
        assert_eq!(state.earlier_bars().unwrap()[0].bar.items, None);
        let id = state.snapshots().unwrap()[0].id().to_owned();
        assert!(!state.restores_bar_items(&id).unwrap());
        assert_eq!(state.differences(&id).unwrap().len(), 1);

        // Fifty changes later, the ones they are measured by are gone, but nothing else changed.
        for change in 0..50 {
            fixture.replaced(100 + change, 33, "{}", change + 3);
        }
        assert_eq!(fixture.earlier(), [(32, 90), (30, 30)]);
        assert_eq!(fixture.state().earlier_bars().unwrap()[0].bar.items, None);
        assert_eq!(fixture.snapshots().len(), history::LIMIT + 2);
    }
}
