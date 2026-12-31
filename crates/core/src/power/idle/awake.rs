// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeping the computer awake for a while, from the button of swaync's panel: the swayidle Sway
//! Things started runs without its timeouts until it is switched off again or the user logs out.
//!
//! A note of the session says so, which [`super::sync_with`] reads, so a reload of sway or a change
//! of the settings leaves it on, and the next login doesn't.

use super::{MARKER, SWAYIDLE, Settings, SyncError, session_note, sync_with};
use crate::session::process;

/// The note's name in `$XDG_RUNTIME_DIR`.
const NOTE: &str = "sway-things-awake";

/// What the note says when Sway Things ran swayidle as it was switched on.
const RAN: &str = "swayidle ran";

/// Whether the computer is kept awake in this session.
///
/// # Blocking
///
/// Reads the note.
pub fn is_on() -> bool {
    session_note(NOTE).is_some_and(|note| note.lines().is_some())
}

/// Keeps the computer awake, or no longer. A swayidle Sway Things started is started again
/// without its timeouts, or with them as `settings` say; where it runs none, none is started.
///
/// # Blocking
///
/// Like [`sync_with`].
///
/// # Errors
///
/// Those of [`sync_with`]; [`SyncError::NoSession`] if the note can't be written.
pub fn set(on: bool, settings: impl FnOnce() -> Settings) -> Result<(), SyncError> {
    let note = session_note(NOTE).ok_or(SyncError::NoSession)?;
    let noted = note.lines();
    if on == noted.is_some() {
        return Ok(());
    }
    let ran = if on {
        let runs = !process::marked(SWAYIDLE, MARKER).is_empty();
        let lines = if runs {
            vec![RAN.to_owned()]
        } else {
            Vec::new()
        };
        note.write(&lines).map_err(|_| SyncError::NoSession)?;
        runs
    } else {
        note.remove().map_err(|_| SyncError::NoSession)?;
        noted.is_some_and(|lines| lines.iter().any(|line| line == RAN))
    };
    if ran {
        sync_with(settings, false)?;
    }
    Ok(())
}
