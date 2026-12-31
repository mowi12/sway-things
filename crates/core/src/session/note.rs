// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Sway Things notes about the running session: a file in `$XDG_RUNTIME_DIR` whose first
//! line names the sway session it is of (its IPC socket).
//!
//! `$XDG_RUNTIME_DIR` isn't enough to end a note with its session: it stays while another session
//! of the user is open, with lingering, and for some seconds after a logout. So a note of another
//! session counts as none.

use std::io;
use std::path::{Path, PathBuf};

/// A note of one session. What it holds is lines, which have no line breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Note {
    path: PathBuf,
    session: String,
}

impl Note {
    /// The note at `path` of the sway session with the socket `session`.
    pub(crate) fn new(path: &Path, session: &str) -> Self {
        Self {
            path: path.to_path_buf(),
            session: session.to_owned(),
        }
    }

    /// Where the note `name` is: in `$XDG_RUNTIME_DIR`.
    pub(crate) fn path_of(name: &str) -> Option<PathBuf> {
        std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join(name))
    }

    /// The lines noted, or `None` if nothing is, or only something of another session.
    pub(crate) fn lines(&self) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let mut lines = text.lines();
        (lines.next() == Some(self.session.as_str())).then(|| lines.map(str::to_owned).collect())
    }

    /// Notes `lines`, in place of what was noted.
    ///
    /// # Errors
    ///
    /// The I/O error if the file can't be written.
    pub(crate) fn write(&self, lines: &[String]) -> io::Result<()> {
        let mut text = format!("{}\n", self.session);
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(&self.path, text)
    }

    /// Removes the note.
    ///
    /// # Errors
    ///
    /// The I/O error if the file is there and can't be removed.
    pub(crate) fn remove(&self) -> io::Result<()> {
        match std::fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Note;

    #[test]
    fn a_note_counts_only_in_its_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note");
        let note = Note::new(&path, "/run/user/1000/sway-ipc.1.sock");
        assert_eq!(note.lines(), None);
        note.remove().unwrap();
        note.write(&[]).unwrap();
        assert_eq!(note.lines(), Some(Vec::new()));
        note.write(&["one".to_owned(), "two".to_owned()]).unwrap();
        assert_eq!(note.lines().unwrap(), ["one", "two"]);
        let next = Note::new(&path, "/run/user/1000/sway-ipc.2.sock");
        assert_eq!(next.lines(), None);
        note.remove().unwrap();
        assert!(!path.exists());
    }
}
