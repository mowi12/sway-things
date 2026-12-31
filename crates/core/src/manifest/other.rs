// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The files of other programs Sway Things writes, such as the default apps list, the autostart
//! overrides or the environment.d file: each starts with the header of the generated files and is
//! recorded in the manifest with its hash, like the sway files. A file is created where none is,
//! replaced while it is as Sway Things wrote it, and deleted once it is no longer needed, only
//! then. A file someone else wrote, or one of Sway Things changed since, is left alone and
//! reported.

use std::path::{Path, PathBuf};

use super::{Manifest, Ownership};
use crate::i18n::Text;
use crate::msg;

/// A file Sway Things wants, or wants gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// Where it is.
    pub path: PathBuf,
    /// Its text; `None` for a file of Sway Things that is no longer needed.
    pub text: Option<String>,
}

/// Why a file wasn't written or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Someone else's file is there; Sway Things never writes it.
    Foreign(PathBuf),
    /// Sway Things wrote it, but it was changed since; it is left as it is.
    Edited(PathBuf),
    /// It couldn't be read, written or deleted.
    Io(PathBuf, String),
}

impl Problem {
    /// The file.
    pub fn path(&self) -> &Path {
        match self {
            Self::Foreign(path) | Self::Edited(path) | Self::Io(path, _) => path,
        }
    }

    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        let file = self.path().display().to_string();
        match self {
            Self::Foreign(_) => Text::new(msg!(
                "{file} is your own file and stays as it is, so the choice made here doesn't take \
                 effect"
            ))
            .arg("file", file),
            Self::Edited(_) => Text::new(msg!(
                "{file} was changed outside Sway Things and is left as it is. Delete it to have \
                 Sway Things write it again."
            ))
            .arg("file", file),
            Self::Io(_, error) => Text::new(msg!("{file} can't be written: {error}"))
                .arg("file", file)
                .arg("error", error.clone()),
        }
    }
}

/// Brings the files on disk to `wanted`, with `manifest` saying which are Sway Things' as it
/// wrote them, and records and saves there what it wrote, file by file. Returns what couldn't be
/// done.
///
/// # Blocking
///
/// Writes the files that are missing, each synced to the disk.
pub fn keep(wanted: &[Wanted], manifest: &mut Manifest) -> Vec<Problem> {
    let mut problems = Vec::new();
    for file in wanted {
        let path = &file.path;
        let io = |error: std::io::Error| Problem::Io(path.clone(), error.to_string());
        // A symbolic link is followed where it leads to a file, like the sway files; one that
        // leads nowhere is someone else's and never replaced.
        let link = std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
        if link && std::fs::metadata(path).is_err() {
            if file.text.is_some() {
                problems.push(Problem::Foreign(path.clone()));
            }
            continue;
        }
        let ownership = match manifest.ownership(path, file.text.as_deref().unwrap_or_default()) {
            Ok(ownership) => ownership,
            Err(error) => {
                problems.push(io(error));
                continue;
            }
        };
        match (&file.text, ownership) {
            // Created only if still nothing is there: a file that appears meanwhile stays.
            (Some(text), Ownership::Absent) => match crate::atomic::create_new(path, text) {
                Ok(()) => {
                    if let Err(error) = manifest.record(path, text) {
                        problems.push(io(error));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    problems.push(Problem::Foreign(path.clone()));
                }
                Err(error) => problems.push(io(error)),
            },
            (Some(text), Ownership::Ours) => {
                if let Err(error) = crate::atomic::write(path, text) {
                    problems.push(io(error));
                } else if let Err(error) = manifest.record(path, text) {
                    problems.push(io(error));
                }
            }
            (Some(text), Ownership::Current) => {
                if let Err(error) = manifest.record(path, text) {
                    problems.push(io(error));
                }
            }
            (Some(_), Ownership::Edited) => problems.push(Problem::Edited(path.clone())),
            (Some(_), Ownership::Foreign) => problems.push(Problem::Foreign(path.clone())),
            (None, Ownership::Absent) => manifest.forget(path),
            // A link of the user's to a file of ours stays; only a file of ours goes.
            (None, Ownership::Ours) if link => {}
            (None, Ownership::Ours) => match std::fs::remove_file(path) {
                Ok(()) => manifest.forget(path),
                Err(error) => problems.push(io(error)),
            },
            // An empty file of ours would be `Current`; one that isn't recorded with its hash is
            // left alone. Only a changed file of ours is worth telling.
            (None, Ownership::Edited) if manifest.contains(path) => {
                problems.push(Problem::Edited(path.clone()));
            }
            (None, _) => {}
        }
        // At once: a file that is in place but not recorded would look edited by the user.
        if let Err(error) = manifest.save() {
            problems.push(Problem::Io(manifest.path().to_owned(), error.to_string()));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{Problem, Wanted, keep};
    use crate::manifest::{HEADER, Manifest};

    fn wanted(path: &Path, text: Option<&str>) -> [Wanted; 1] {
        [Wanted {
            path: path.to_owned(),
            text: text.map(str::to_owned),
        }]
    }

    #[test]
    fn a_link_of_the_users_to_a_file_of_ours_stays() {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest = Manifest::load(&dir.path().join("manifest.toml"));
        let (file, link) = (
            dir.path().join("dotfiles.conf"),
            dir.path().join("ours.conf"),
        );
        let text = format!("{HEADER}one\n");
        fs::write(&file, &text).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        manifest.record(&link, &text).unwrap();
        assert_eq!(keep(&wanted(&link, None), &mut manifest), []);
        assert!(link.is_symlink() && file.is_file());
        // Without the link it is a file of ours, which goes.
        fs::remove_file(&link).unwrap();
        fs::write(&link, &text).unwrap();
        assert_eq!(keep(&wanted(&link, None), &mut manifest), []);
        assert!(!link.exists());
    }

    #[test]
    fn only_a_changed_file_that_is_recorded_is_told_of_when_it_should_go() {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest = Manifest::load(&dir.path().join("manifest.toml"));
        let path = dir.path().join("ours.conf");
        let text = format!("{HEADER}one\n");
        // It starts with our header, but came from another machine.
        fs::write(&path, &text).unwrap();
        assert_eq!(keep(&wanted(&path, None), &mut manifest), []);
        manifest.record(&path, "something else").unwrap();
        assert_eq!(
            keep(&wanted(&path, None), &mut manifest),
            [Problem::Edited(path.clone())]
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }

    #[test]
    fn a_file_that_cant_be_created_isnt_called_someone_elses() {
        let dir = tempfile::tempdir().unwrap();
        let mut manifest = Manifest::load(&dir.path().join("manifest.toml"));
        // Nobody can make a folder in /proc, not even root.
        let path = Path::new("/proc/sway-things-test/ours.conf");
        let problems = keep(&wanted(path, Some("text")), &mut manifest);
        assert!(
            matches!(problems.as_slice(), [Problem::Io(at, _)] if at == path),
            "{problems:?}"
        );
    }
}
