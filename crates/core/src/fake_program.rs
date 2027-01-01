// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Programs for tests that behave as the real ones do on a bad day.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

/// What a [`fake_program`] does, whatever its arguments are.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Behavior {
    /// Prints this and ends well.
    Succeeds(&'static str),
    /// Says this on standard error and fails.
    Fails(&'static str),
    /// Never ends on its own.
    Hangs,
    /// Ends well at once, but leaves a process behind that holds its output open for a while.
    LeavesChildBehind,
}

/// Writes a program `name` into `dir` that behaves like `behavior`, and returns its path.
pub(crate) fn fake_program(dir: &Path, name: &str, behavior: Behavior) -> PathBuf {
    let does = match behavior {
        Behavior::Succeeds(says) => format!("cat <<'END'\n{says}END\n"),
        Behavior::Fails(says) => format!("cat >&2 <<'END'\n{says}\nEND\nexit 1\n"),
        Behavior::Hangs => "exec sleep 20\n".to_owned(),
        Behavior::LeavesChildBehind => "sleep 5 &\n".to_owned(),
    };
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{does}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}
