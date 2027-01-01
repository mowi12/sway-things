// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Snapshots of the settings files.
//!
//! A snapshot is a directory named after the time it was taken, with the settings files at the
//! same relative paths as in the config directory:
//!
//! ```text
//! history/
//! ├── 20261110T142355Z/
//! │   ├── settings.toml
//! │   └── settings.d/laptop.toml
//! └── 20261110T143102Z/
//!     └── settings.toml
//! ```
//!
//! A file that didn't exist at that time is missing from the snapshot.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::best_effort::repeated_later;

/// How many snapshots are kept. Older ones are deleted, except those of the last bars
/// ([`super::bars`]).
pub(super) const LIMIT: usize = 50;

/// How long after a snapshot for the bar's items the settings that go with them are saved at the
/// latest: the save waits for the changes to stand still, and waybar reads its files in between.
const ONE_CHANGE: Duration = Duration::from_secs(10);

/// A file of a snapshot: its path relative to the config directory, and its content if it
/// existed.
pub(super) type File = (PathBuf, Option<String>);

/// A snapshot of the settings files, taken before a save replaced them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    id: String,
    taken_at: SystemTime,
}

impl Snapshot {
    /// The name of the snapshot, e.g. `20261110T142355Z`: the UTC time it was taken, with a
    /// counter (`-02`) if several were taken within a second. Newer snapshots sort after older
    /// ones.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// When the snapshot was taken, to the second.
    pub fn taken_at(&self) -> SystemTime {
        self.taken_at
    }
}

/// `time` in the local time zone, as `2026-11-30 14:23`; empty for a time jiff can't hold.
pub fn local_time(time: SystemTime) -> String {
    Timestamp::try_from(time).map_or_else(
        |_| String::new(),
        |timestamp| {
            timestamp
                .to_zoned_datetime(TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

/// Saves `files` as a snapshot taken at `now`, with `notes` about it beside them. Returns whether it
/// was: not if no file exists, or if the newest snapshot holds the same contents.
pub(super) fn take(
    history: &Path,
    files: &[File],
    notes: &[File],
    now: SystemTime,
) -> io::Result<bool> {
    if files.iter().all(|(_, content)| content.is_none()) {
        return Ok(false);
    }
    if list(history)?
        .first()
        .is_some_and(|newest| holds(history, newest, files))
    {
        return Ok(false);
    }

    // Written under another name first, so a snapshot is complete or not there.
    // Only for the user, as the settings it copies may be.
    fs::create_dir_all(history)?;
    fs::set_permissions(history, fs::Permissions::from_mode(0o700))?;
    let temporary = history.join(format!(".{}.tmp", std::process::id()));
    if temporary.exists() {
        fs::remove_dir_all(&temporary)?;
    }
    for (path, content) in files.iter().chain(notes) {
        if let Some(content) = content {
            let path = temporary.join(path);
            if let Some(directory) = path.parent() {
                fs::create_dir_all(directory)?;
            }
            fs::write(path, content)?;
        }
    }
    let timestamp = timestamp(now);
    let id = (1..100)
        .map(|counter| match counter {
            1 => timestamp.clone(),
            _ => format!("{timestamp}-{counter:02}"),
        })
        .find(|id| !history.join(id).exists())
        .ok_or_else(|| io::Error::other("too many snapshots within one second"))?;
    fs::rename(&temporary, history.join(id))?;
    Ok(true)
}

/// Deletes the oldest snapshots beyond `limit`, except those in `spared`.
pub(super) fn prune(history: &Path, limit: usize, spared: &BTreeSet<String>) -> io::Result<()> {
    for old in list(history)?.iter().skip(limit) {
        if !spared.contains(old.id()) {
            // The new one is there: an old one that stays doesn't make the save fail. Another
            // process may delete it at the same time, and the next save tries again.
            repeated_later(fs::remove_dir_all(history.join(old.id())));
        }
    }
    Ok(())
}

/// Whether `snapshot` holds exactly `files`; not one that can't be read, which never keeps a save
/// from taking another.
fn holds(history: &Path, snapshot: &Snapshot, files: &[File]) -> bool {
    let paths: Vec<&Path> = files.iter().map(|(path, _)| path.as_path()).collect();
    read(history, snapshot.id(), &paths)
        .is_ok_and(|contents| contents.iter().eq(files.iter().map(|(_, content)| content)))
}

/// Whether the newest snapshot holds `files` and was taken less than [`ONE_CHANGE`] before `now`.
pub(super) fn just_taken(history: &Path, files: &[File], now: SystemTime) -> io::Result<bool> {
    let snapshots = list(history)?;
    let Some(newest) = snapshots.first().filter(|newest| {
        now.duration_since(newest.taken_at)
            .is_ok_and(|age| age < ONE_CHANGE)
    }) else {
        return Ok(false);
    };
    Ok(holds(history, newest, files))
}

/// The snapshots, newest first. Anything else in the directory is ignored.
pub(super) fn list(history: &Path) -> io::Result<Vec<Snapshot>> {
    let entries = match fs::read_dir(history) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut snapshots = Vec::new();
    for entry in entries {
        let entry = entry?;
        let snapshot = entry.file_name().to_str().and_then(parse_id);
        if let Some(snapshot) = snapshot.filter(|_| entry.path().is_dir()) {
            snapshots.push(snapshot);
        }
    }
    snapshots.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(snapshots)
}

/// The contents of the files at `paths` in the snapshot `id`; `None` for a file that didn't
/// exist when the snapshot was taken.
///
/// # Errors
///
/// `NotFound` if there is no such snapshot. `id` is checked to be a snapshot name, so it can't
/// point anywhere else.
pub(super) fn read(history: &Path, id: &str, paths: &[&Path]) -> io::Result<Vec<Option<String>>> {
    let snapshot = history.join(id);
    if parse_id(id).is_none() || !snapshot.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no such snapshot"));
    }
    paths
        .iter()
        .map(|path| match super::read_text(&snapshot.join(path)) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        })
        .collect()
}

/// The format of a snapshot's time: `YYYYMMDDTHHMMSSZ`, in UTC.
const FORMAT: &str = "%Y%m%dT%H%M%SZ";

/// `time` as [`FORMAT`] has it. A time before 1970 counts as 1970.
fn timestamp(time: SystemTime) -> String {
    Timestamp::try_from(time.max(UNIX_EPOCH))
        .unwrap_or(Timestamp::UNIX_EPOCH)
        .strftime(FORMAT)
        .to_string()
}

/// Reads a snapshot name: a timestamp as written by [`timestamp`], and an optional counter.
fn parse_id(id: &str) -> Option<Snapshot> {
    let (stamp, counter) = match id.split_once('-') {
        Some((stamp, counter)) => (stamp, Some(counter)),
        None => (id, None),
    };
    if counter.is_some_and(|counter| {
        counter.len() != 2 || !counter.bytes().all(|byte| byte.is_ascii_digit())
    }) {
        return None;
    }
    // Exactly the digits and letters `timestamp` writes: `%Y` alone would take a sign or more
    // digits.
    let bytes = stamp.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_digit))
    };
    if bytes.len() != 16 || bytes[8] != b'T' || bytes[15] != b'Z' || !digits(0..8) || !digits(9..15)
    {
        return None;
    }
    let taken = DateTime::strptime(FORMAT, stamp)
        .ok()?
        .to_zoned_datetime(TimeZone::UTC)
        .ok()?
        .timestamp();
    if taken < Timestamp::UNIX_EPOCH {
        return None;
    }
    Some(Snapshot {
        id: id.to_owned(),
        taken_at: SystemTime::try_from(taken).ok()?,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::{File, just_taken, list, parse_id, prune, read, take, timestamp};

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn files(shared: Option<&str>, host: Option<&str>) -> [File; 2] {
        [
            (PathBuf::from("settings.toml"), shared.map(Into::into)),
            (
                PathBuf::from("settings.d/laptop.toml"),
                host.map(Into::into),
            ),
        ]
    }

    fn ids(history: &Path) -> Vec<String> {
        list(history)
            .unwrap()
            .iter()
            .map(|snapshot| snapshot.id().to_owned())
            .collect()
    }

    #[test]
    fn timestamps_are_utc_dates() {
        for (seconds, expected) in [
            (0, "19700101T000000Z"),
            (951_782_400, "20000229T000000Z"),
            (1_709_251_199, "20240229T235959Z"),
            (1_709_251_200, "20240301T000000Z"),
            (1_794_320_635, "20261110T142355Z"),
            (4_102_444_799, "20991231T235959Z"),
        ] {
            assert_eq!(timestamp(at(seconds)), expected);
            let snapshot = parse_id(expected).unwrap();
            assert_eq!(snapshot.taken_at(), at(seconds));
            assert_eq!(snapshot.id(), expected);
        }
        assert_eq!(
            timestamp(UNIX_EPOCH - Duration::from_secs(5)),
            "19700101T000000Z"
        );
    }

    proptest::proptest! {
        /// Every second from 1970 to 2999 is written as a name that reads back as that second.
        #[test]
        fn a_timestamp_reads_back_as_its_second(seconds in 0..32_503_680_000_u64) {
            let stamp = timestamp(at(seconds));
            let snapshot = parse_id(&stamp);
            proptest::prop_assert_eq!(snapshot.map(|snapshot| snapshot.taken_at()), Some(at(seconds)));
        }
    }

    #[test]
    fn only_snapshot_names_are_ids() {
        assert_eq!(
            parse_id("20261110T142355Z-02").unwrap().taken_at(),
            at(1_794_320_635)
        );
        for id in [
            "",
            "..",
            "../20261110T142355Z",
            "20261110T142355",
            "20261110 142355Z",
            "20261310T142355Z",
            "20261100T142355Z",
            "20260231T142355Z",
            "20261110T242355Z",
            "19691231T235959Z",
            "20261110T142355Z-2",
            "20261110T142355Z-0a",
            "20261110T142355Z-02-03",
            "2026111٠T142355Z",
            ".1234.tmp",
        ] {
            assert_eq!(parse_id(id), None, "{id:?}");
        }
    }

    #[test]
    fn a_snapshot_holds_the_files_that_existed() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path().join("state/history");
        assert_eq!(ids(&history), Vec::<String>::new());

        // Nothing existed: nothing to keep.
        take(&history, &files(None, None), &[], at(1_794_320_635)).unwrap();
        assert!(!history.exists());

        take(
            &history,
            &files(Some("a = 1\n"), None),
            &[],
            at(1_794_320_635),
        )
        .unwrap();
        take(
            &history,
            &files(Some("a = 2\n"), Some("b = 1\n")),
            &[],
            at(1_794_321_062),
        )
        .unwrap();
        assert_eq!(ids(&history), ["20261110T143102Z", "20261110T142355Z"]);
        assert_eq!(
            fs::read_to_string(history.join("20261110T143102Z/settings.d/laptop.toml")).unwrap(),
            "b = 1\n"
        );
        assert!(!history.join("20261110T142355Z/settings.d").exists());

        let paths = [
            Path::new("settings.toml"),
            Path::new("settings.d/laptop.toml"),
        ];
        assert_eq!(
            read(&history, "20261110T142355Z", &paths).unwrap(),
            [Some("a = 1\n".to_owned()), None]
        );
        assert_eq!(
            read(&history, "20261110T143102Z", &paths).unwrap(),
            [Some("a = 2\n".to_owned()), Some("b = 1\n".to_owned())]
        );
        for id in ["20251110T143102Z", "../history/20261110T143102Z", ""] {
            assert_eq!(
                read(&history, id, &paths).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
        }
    }

    #[test]
    fn the_same_contents_are_kept_once() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path();
        take(history, &files(Some("a = 1\n"), None), &[], at(100)).unwrap();
        take(history, &files(Some("a = 1\n"), None), &[], at(200)).unwrap();
        assert_eq!(ids(history), ["19700101T000140Z"]);
        // A file that appears makes it a new state, even if empty.
        take(history, &files(Some("a = 1\n"), Some("")), &[], at(300)).unwrap();
        // Going back to an older state is a new snapshot too.
        take(history, &files(Some("a = 1\n"), None), &[], at(400)).unwrap();
        assert_eq!(ids(history).len(), 3);
    }

    #[test]
    fn only_a_snapshot_from_a_moment_ago_belongs_to_the_same_change() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path();
        let now = files(Some("a = 1\n"), None);
        assert!(!just_taken(history, &now, at(100)).unwrap());
        take(history, &now, &[], at(100)).unwrap();
        assert!(just_taken(history, &now, at(101)).unwrap());
        assert!(!just_taken(history, &now, at(110)).unwrap());
        // The clock was set back: nothing says how long ago that was.
        assert!(!just_taken(history, &now, at(99)).unwrap());
        let other = files(Some("a = 2\n"), None);
        assert!(!just_taken(history, &other, at(101)).unwrap());
    }

    #[test]
    fn snapshots_within_a_second_get_a_counter() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path();
        for content in ["a = 1\n", "a = 2\n", "a = 3\n"] {
            take(history, &files(Some(content), None), &[], at(100)).unwrap();
        }
        assert_eq!(
            ids(history),
            [
                "19700101T000140Z-03",
                "19700101T000140Z-02",
                "19700101T000140Z"
            ]
        );
    }

    #[test]
    fn the_oldest_snapshots_beyond_the_limit_are_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path();
        // Not ours: never listed, never deleted.
        fs::write(history.join("notes.txt"), "keep").unwrap();
        fs::create_dir(history.join("backup")).unwrap();
        fs::write(history.join("20261110T142355Z"), "a file, not a snapshot").unwrap();

        for second in 0..5 {
            let content = format!("a = {second}\n");
            take(history, &files(Some(&content), None), &[], at(second)).unwrap();
            prune(history, 3, &BTreeSet::new()).unwrap();
        }
        assert_eq!(
            ids(history),
            ["19700101T000004Z", "19700101T000003Z", "19700101T000002Z"]
        );
        let mut names: Vec<_> = fs::read_dir(history)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "19700101T000002Z",
                "19700101T000003Z",
                "19700101T000004Z",
                "20261110T142355Z",
                "backup",
                "notes.txt"
            ]
        );
    }

    #[test]
    fn a_time_is_shown_with_its_date_and_minute() {
        let time = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
        let shown = super::local_time(time);
        let read = jiff::civil::DateTime::strptime("%Y-%m-%d %H:%M", &shown).unwrap();
        // 2027-01-15 08:00 UTC, at most a day off in any time zone.
        let utc = jiff::civil::date(2027, 1, 15).at(8, 0, 0, 0);
        assert!(read.duration_since(utc).as_hours().abs() <= 14, "{shown}");
    }
}
