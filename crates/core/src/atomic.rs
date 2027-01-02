// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Atomic file writes.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Replaces the contents of `path` with `text`: writes a temporary file next to it and renames
/// that over it, so a crash leaves the old or the new contents, never a mix. Missing parent
/// directories are created.
///
/// If `path` is a symbolic link, the file it points to is replaced and the link stays, so a
/// file that lives in a dotfiles repository keeps living there.
///
/// # Blocking
///
/// Writes the file and syncs it and its directory to the disk (`fsync`).
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    stage(path, text, "tmp")?.commit()
}

/// Replaces the contents of `path` with `bytes`, as [`write`] does with text.
///
/// # Blocking
///
/// Writes the file and syncs it and its directory to the disk (`fsync`).
pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    stage_bytes(path, bytes, "tmp")?.commit()
}

/// Removes the file `path`, for good: it doesn't come back if the computer goes off right after. One
/// that isn't there is no failure.
///
/// # Blocking
///
/// Syncs the directory to the disk (`fsync`).
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    sync_directory(path);
    Ok(())
}

/// Creates the file `path` with `text`, only if nothing is there: no file, and no symbolic
/// link, not even a dangling one. The text is staged next to it ([`stage`]) and then linked into
/// place ([`Staged::commit_new`]), which fails if `path` appeared meanwhile, so nothing is ever
/// replaced. Missing parent directories are created.
///
/// # Errors
///
/// `AlreadyExists` if something is at `path`, and any I/O error.
///
/// # Blocking
///
/// Writes the file and syncs it and its directory to the disk (`fsync`).
pub(crate) fn create_new(path: &Path, text: &str) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "something is there already",
        ));
    }
    stage(path, text, "new")?.commit_new()
}

/// `text` written to a hidden temporary file next to the file it is to replace, and synced, so
/// it can be checked before it replaces that file ([`Staged::commit`]). Dropped without a commit,
/// it is removed.
#[derive(Debug)]
pub(crate) struct Staged {
    temporary: PathBuf,
    target: PathBuf,
    committed: bool,
}

/// Stages `text` for `path` ([`Staged`]), as `.<name>.<pid>.<suffix>` in the directory of the
/// file `path` is or points to; missing directories are created. A file of that name that a
/// crashed process with the same id left behind is removed first, so it never blocks a write.
///
/// # Blocking
///
/// Writes the temporary file and syncs it to the disk (`fsync`).
pub(crate) fn stage(path: &Path, text: &str, suffix: &str) -> io::Result<Staged> {
    stage_bytes(path, text.as_bytes(), suffix)
}

/// Stages `bytes` for `path`, as [`stage`] does with text.
///
/// # Blocking
///
/// Writes the temporary file and syncs it to the disk (`fsync`).
fn stage_bytes(path: &Path, bytes: &[u8], suffix: &str) -> io::Result<Staged> {
    let target = target(path)?;
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "not a file path");
    let directory = target.parent().ok_or_else(invalid)?;
    let name = target.file_name().ok_or_else(invalid)?;
    fs::create_dir_all(directory)?;

    let mut temporary_name = OsString::from(".");
    temporary_name.push(name);
    temporary_name.push(format!(".{}.{suffix}", std::process::id()));
    let temporary = directory.join(temporary_name);
    // No live process has this id, so a file of this name is a leftover. Removing a link
    // removes the link, not what it points to.
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }

    let staged = Staged {
        temporary,
        target,
        committed: false,
    };
    // `create_new` never follows a link or reuses a file someone else put there meanwhile.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged.temporary)?;
    // Before anything is in it: a file the user made private stays so.
    if let Ok(old) = fs::metadata(&staged.target) {
        file.set_permissions(old.permissions())?;
    }
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(staged)
}

/// Writes `text` to `path`, a place the user picked: atomically if a file is or will be there, and
/// straight into anything else, such as a pipe or `/dev/stdout`.
///
/// # Errors
///
/// The I/O error; a file that was there is unchanged then.
///
/// # Blocking
///
/// Writes the file, synced to the disk.
pub fn export(path: &Path, text: &str) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|there| !there.is_file()) {
        fs::write(path, text)
    } else {
        write(path, text)
    }
}

/// The file a write to `path` replaces: what a symbolic link points to, also if nothing is there
/// yet (a dotfiles repository that isn't complete), so the link stays; else `path`.
fn target(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_owned();
    // As many links in a row as Linux follows.
    for _ in 0..40 {
        match fs::read_link(&target) {
            Ok(to) => {
                let directory = target.parent().map(Path::to_owned).unwrap_or_default();
                target = directory.join(to);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidInput
                ) =>
            {
                return Ok(target);
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("too many symbolic links"))
}

impl Staged {
    /// The temporary file, to check before the commit.
    pub(crate) fn path(&self) -> &Path {
        &self.temporary
    }

    /// Renames the temporary file over the file it replaces, so exactly the bytes that were
    /// checked are in place.
    ///
    /// # Blocking
    ///
    /// Syncs the directory to the disk (`fsync`).
    pub(crate) fn commit(mut self) -> io::Result<()> {
        fs::rename(&self.temporary, &self.target)?;
        self.committed = true;
        sync_directory(&self.target);
        Ok(())
    }

    /// Links the temporary file into place only if nothing is at the file it is for: `link`
    /// fails with `AlreadyExists` where `rename` would replace. The temporary name goes either
    /// way.
    ///
    /// # Blocking
    ///
    /// Syncs the directory to the disk (`fsync`).
    pub(crate) fn commit_new(self) -> io::Result<()> {
        fs::hard_link(&self.temporary, &self.target)?;
        sync_directory(&self.target);
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.committed {
            remove_leftover(&self.temporary);
        }
    }
}

/// Makes the new name of `target` durable by syncing its directory. Not every file system can
/// sync a directory, and the data is in place already, so a failure is none of the write's.
///
/// # Blocking
///
/// Syncs the directory to the disk (`fsync`).
fn sync_directory(target: &Path) {
    if let Some(directory) = target.parent()
        && let Ok(directory) = File::open(directory)
    {
        #[allow(
            clippy::let_underscore_must_use,
            reason = "the data is in place already; the sync only makes its new name durable sooner"
        )]
        let _ = directory.sync_all();
    }
}

/// Removes the directory `path` and what is in it, a leftover as [`remove_leftover`] says: a
/// temporary directory, one a process that is gone left behind.
pub(crate) fn remove_leftover_dir(path: &Path) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a leftover that can't be removed changes nothing about the step it is left from"
    )]
    let _ = fs::remove_dir_all(path);
}

/// Removes `path`, which only a step that didn't finish, or a lock let go, leaves behind: a
/// temporary file, a lock, a file a failed step had started. What counts is the error or the
/// result that led here, so a file that is gone already, or can't be removed, is no failure of
/// its own.
pub(crate) fn remove_leftover(path: &Path) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a leftover that can't be removed changes nothing about the step it is left from"
    )]
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::{create_new, export, stage, write};

    /// The names in `dir`, sorted.
    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_file_is_written_with_its_directories_and_no_temporary_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/file.conf");
        write(&path, "one\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
        write(&path, "two\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
        assert_eq!(names(&dir.path().join("a/b")), ["file.conf"]);
    }

    #[test]
    fn a_symbolic_link_stays_and_its_target_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("dotfiles")).unwrap();
        let real = dir.path().join("dotfiles/settings.toml");
        fs::write(&real, "old\n").unwrap();
        let link = dir.path().join("settings.toml");
        symlink(&real, &link).unwrap();

        write(&link, "new\n").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "new\n");
        assert_eq!(names(&dir.path().join("dotfiles")), ["settings.toml"]);
    }

    #[test]
    fn a_link_to_nothing_stays_and_the_file_is_made_where_it_points() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("settings.toml");
        symlink("dotfiles/settings.toml", &link).unwrap();
        write(&link, "new\n").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        let real = dir.path().join("dotfiles/settings.toml");
        assert_eq!(fs::read_to_string(real).unwrap(), "new\n");
    }

    #[test]
    fn an_export_replaces_a_file_and_writes_into_a_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("export.toml");
        export(&path, "one\n").unwrap();
        export(&path, "two\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two\n");
        export(std::path::Path::new("/dev/null"), "gone\n").unwrap();
        assert!(export(dir.path(), "a directory\n").is_err());
    }

    #[test]
    fn a_private_file_stays_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, "old\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        write(&path, "new\n").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_leftover_of_a_crashed_process_with_the_same_id_doesnt_block_the_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.conf");
        let leftover = dir
            .path()
            .join(format!(".file.conf.{}.tmp", std::process::id()));
        fs::write(&leftover, "half written").unwrap();

        write(&path, "whole\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "whole\n");
        assert_eq!(names(dir.path()), ["file.conf"]);
    }

    #[test]
    fn a_leftover_link_is_removed_and_what_it_points_to_is_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = dir.path().join("elsewhere");
        fs::write(&elsewhere, "keep\n").unwrap();
        let leftover = dir
            .path()
            .join(format!(".file.conf.{}.tmp", std::process::id()));
        symlink(&elsewhere, &leftover).unwrap();

        write(&dir.path().join("file.conf"), "new\n").unwrap();
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "keep\n");
        assert_eq!(names(dir.path()), ["elsewhere", "file.conf"]);
    }

    #[test]
    fn a_staged_file_replaces_the_old_one_only_when_committed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.conf");
        fs::write(&path, "old\n").unwrap();

        // Checked and dropped: the old file stays and the staged one is gone.
        let staged = stage(&path, "rejected\n", "staged").unwrap();
        assert_eq!(fs::read_to_string(staged.path()).unwrap(), "rejected\n");
        drop(staged);
        assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
        assert_eq!(names(dir.path()), ["file.conf"]);

        // Committed: exactly the staged bytes are in place.
        let staged = stage(&path, "accepted\n", "staged").unwrap();
        staged.commit().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "accepted\n");
        assert_eq!(names(dir.path()), ["file.conf"]);
    }

    #[test]
    fn a_failed_rename_leaves_the_target_and_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        // A directory with something in it can't be replaced by a file.
        let path = dir.path().join("taken");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), "").unwrap();

        assert!(write(&path, "text").is_err());
        assert!(path.is_dir());
        assert_eq!(names(dir.path()), ["taken"]);
    }

    #[test]
    fn create_new_never_replaces_a_file_or_a_dangling_link() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/new.desktop");
        create_new(&path, "one\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");
        assert_eq!(names(&dir.path().join("a")), ["new.desktop"]);

        let error = create_new(&path, "two\n").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\n");

        let dangling = dir.path().join("dangling.desktop");
        symlink(dir.path().join("nowhere"), &dangling).unwrap();
        let error = create_new(&dangling, "three\n").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(!dir.path().join("nowhere").exists());
        assert_eq!(names(dir.path()), ["a", "dangling.desktop"]);
    }

    #[test]
    fn a_path_without_a_file_name_is_refused() {
        let error = write(std::path::Path::new("/"), "text").unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
}
