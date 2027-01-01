// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pictures an output showed before the current one, for the way back through a collection
//! that is shuffled. They are in a file of the state folder, the latest last, each path ended by a
//! NUL, the one byte no path has.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};

use crate::shared::FileLock;

/// How many pictures are remembered.
const MOST: usize = 50;

/// The pictures in `file`, the latest last. None if it can't be read.
fn read(file: &Path) -> Vec<PathBuf> {
    let bytes = std::fs::read(file).unwrap_or_default();
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .collect()
}

/// Writes the last [`MOST`] of `pictures` to `file`.
///
/// # Blocking
///
/// Writes the file.
fn write(file: &Path, pictures: &[PathBuf]) {
    let from = pictures.len().saturating_sub(MOST);
    let mut bytes = Vec::new();
    for picture in pictures.iter().skip(from) {
        bytes.extend_from_slice(picture.as_os_str().as_bytes());
        bytes.push(0);
    }
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| crate::atomic::write_bytes(file, &bytes));
    #[allow(
        clippy::let_underscore_must_use,
        reason = "without the file, there is no way back to an earlier picture, and all else works"
    )]
    let _ = written;
}

/// Has `change` change the pictures in `file`, and writes them if it did. The app, a timer and a
/// command may do it at the same time: one after the other.
///
/// # Blocking
///
/// Waits for another process that changes them, and writes the file.
fn update(file: &Path, change: impl FnOnce(&mut Vec<PathBuf>)) {
    // Without the lock, a picture less is remembered at worst.
    let _lock = file.parent().and_then(|folder| FileLock::wait(folder).ok());
    let was = read(file);
    let mut pictures = was.clone();
    change(&mut pictures);
    if pictures != was {
        write(file, &pictures);
    }
}

/// Adds `picture`, which another one took the place of, to those in `file`, off the executor.
pub(super) async fn remember(file: PathBuf, picture: Option<PathBuf>) {
    let Some(picture) = picture else { return };
    blocking::unblock(move || {
        update(&file, |pictures| pictures.push(picture));
    })
    .await;
}

/// The latest picture in `file` that `counts`.
pub(super) fn last(file: &Path, counts: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    read(file).into_iter().rfind(|picture| counts(picture))
}

/// Takes `picture`, which shows again, out of `file` with all that came after it, off the
/// executor.
pub(super) async fn forget_from(file: PathBuf, picture: PathBuf) {
    blocking::unblock(move || {
        update(&file, |pictures| {
            if let Some(at) = pictures.iter().rposition(|other| *other == picture) {
                pictures.truncate(at);
            }
        });
    })
    .await;
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use async_io::block_on;

    use super::{MOST, forget_from, last, read, remember};

    #[test]
    fn pictures_that_change_at_once_are_all_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("before/all");
        std::thread::scope(|scope| {
            for number in 0..8 {
                let file = file.clone();
                scope.spawn(move || {
                    block_on(remember(file, Some(PathBuf::from(number.to_string()))));
                });
            }
        });
        assert_eq!(read(&file).len(), 8);
    }

    #[test]
    fn the_way_back_goes_through_the_latest_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("before/all");
        assert_eq!(last(&file, |_| true), None);
        for name in ["a", "b\nwith a line", "c"] {
            block_on(remember(file.clone(), Some(PathBuf::from(name))));
        }
        block_on(remember(file.clone(), None));
        assert_eq!(last(&file, |_| true), Some(PathBuf::from("c")));
        // One that is gone from the collection is skipped.
        let before = last(&file, |picture| picture != Path::new("c")).unwrap();
        assert_eq!(before, Path::new("b\nwith a line"));
        block_on(forget_from(file.clone(), before));
        assert_eq!(read(&file), [PathBuf::from("a")]);
        for number in 0..MOST + 5 {
            block_on(remember(
                file.clone(),
                Some(PathBuf::from(number.to_string())),
            ));
        }
        assert_eq!(read(&file).len(), MOST);
        assert_eq!(read(&file).first(), Some(&PathBuf::from("5")));
    }
}
