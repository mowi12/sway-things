// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Files several processes change: the app, a command and the hooks of sway and kanshi may save
//! at the same time, and the user edits some of them by hand. Whoever saves takes the
//! [`FileLock`] of the directory, reads the file again, and puts only its own changes on top of
//! what is there now ([`take_over`]). Writing what is in memory would undo what others wrote.

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long [`FileLock::wait`] waits for another process.
const LIMIT: Duration = Duration::from_secs(10);

/// How long it waits between two tries.
const RETRY: Duration = Duration::from_millis(20);

/// The lock of a directory's files, until it is dropped or the process ends. It is a lock on the
/// directory itself (`flock`), so no file of it lies among those of the user.
#[derive(Debug)]
pub(crate) struct FileLock {
    /// `None` on a file system without locks, where saving goes on without.
    _directory: Option<File>,
}

impl FileLock {
    /// Takes the lock of `directory`, which is made if it isn't there, once the process that has
    /// it lets go. A second lock of the same directory in this process waits too.
    ///
    /// # Errors
    ///
    /// [`io::ErrorKind::TimedOut`] if another process keeps it, and the errors of making and
    /// opening the directory.
    ///
    /// # Blocking
    ///
    /// Waits for the other process, at most ten seconds.
    pub(crate) fn wait(directory: &Path) -> io::Result<Self> {
        Self::wait_at_most(directory, LIMIT)
    }

    /// [`FileLock::wait`] for at most `limit`.
    ///
    /// # Blocking
    ///
    /// Waits for the other process.
    fn wait_at_most(directory: &Path, limit: Duration) -> io::Result<Self> {
        std::fs::create_dir_all(directory)?;
        let file = File::open(directory)?;
        let until = Instant::now() + limit;
        loop {
            match file.try_lock() {
                Ok(()) => {
                    return Ok(Self {
                        _directory: Some(file),
                    });
                }
                Err(TryLockError::WouldBlock) if Instant::now() < until => {
                    std::thread::sleep(RETRY);
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "another process of Sway Things keeps it",
                    ));
                }
                Err(TryLockError::Error(_)) => return Ok(Self { _directory: None }),
            }
        }
    }
}

/// Puts the changes between `loaded` and `mine` on top of `theirs`, which is what the file holds
/// now: what `mine` added or changed is taken over, what it removed goes, and everything else
/// stays as others left it.
pub(crate) fn take_over<K, V>(
    loaded: &BTreeMap<K, V>,
    mine: &BTreeMap<K, V>,
    theirs: &mut BTreeMap<K, V>,
) where
    K: Ord + Clone,
    V: PartialEq + Clone,
{
    for (key, value) in mine {
        if loaded.get(key) != Some(value) {
            theirs.insert(key.clone(), value.clone());
        }
    }
    for key in loaded.keys().filter(|key| !mine.contains_key(*key)) {
        theirs.remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time_and_free_again_when_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("made");
        let short = Duration::from_millis(60);
        let held = FileLock::wait(&path).unwrap();
        let busy = FileLock::wait_at_most(&path, short).unwrap_err();
        assert_eq!(busy.kind(), io::ErrorKind::TimedOut);
        drop(held);
        FileLock::wait_at_most(&path, short).unwrap();
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
    }

    #[test]
    fn only_own_changes_are_put_on_top() {
        let map = |entries: &[(&'static str, i32)]| entries.iter().copied().collect();
        let loaded: BTreeMap<_, _> = map(&[("same", 1), ("changed", 1), ("removed", 1)]);
        let mine = map(&[("same", 1), ("changed", 2), ("added", 2)]);
        let mut theirs = map(&[("same", 7), ("changed", 7), ("removed", 7), ("other", 7)]);
        take_over(&loaded, &mine, &mut theirs);
        assert_eq!(
            theirs,
            map(&[("same", 7), ("changed", 2), ("added", 2), ("other", 7)])
        );
    }
}
