// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The `sway-things` that sway and kanshi run for the hooks. They run it by name, so it is the
//! first one in `$PATH`: maybe an installed one of another version than the one running.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

use crate::child::{SHORT, output_within_blocking};
use crate::delegate::find_program;

/// The name it is run by.
pub const NAME: &str = "sway-things";

/// The program the hooks run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookProgram {
    /// Where it is.
    pub path: PathBuf,
    /// Its version, as `--version` says it; `None` if it doesn't.
    pub version: Option<String>,
}

impl HookProgram {
    /// The one in the directories of `path` (a `PATH` value), asked for its version. `None` if
    /// there is none.
    ///
    /// # Blocking
    ///
    /// Waits for `sway-things --version`.
    pub fn find(path: Option<&OsStr>) -> Option<Self> {
        let program = find_program(NAME, path)?;
        let mut asked = Command::new(&program);
        asked.arg("--version");
        let version = output_within_blocking(asked, SHORT)
            .ok()
            .and_then(|output| version_in(&String::from_utf8_lossy(&output.stdout)));
        Some(Self {
            path: program,
            version,
        })
    }

    /// The one in `$PATH` ([`HookProgram::find`]).
    ///
    /// # Blocking
    ///
    /// Waits for `sway-things --version`.
    pub fn in_path() -> Option<Self> {
        Self::find(std::env::var_os("PATH").as_deref())
    }

    /// Its version, if that is another one than the version running now.
    pub fn other_version(&self) -> Option<&str> {
        self.version
            .as_deref()
            .filter(|version| *version != env!("CARGO_PKG_VERSION"))
    }
}

/// The version in what `sway-things --version` printed: `sway-things 0.13.0`.
fn version_in(text: &str) -> Option<String> {
    let mut words = text.lines().next()?.split_whitespace();
    (words.next() == Some(NAME)).then_some(())?;
    words
        .next()
        .filter(|version| version.starts_with(|first: char| first.is_ascii_digit()))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_what_it_prints() {
        assert_eq!(
            version_in("sway-things 0.13.0\n").as_deref(),
            Some("0.13.0")
        );
        assert_eq!(version_in("sway-things\n"), None);
        assert_eq!(version_in("something 1.0\n"), None);
        assert_eq!(version_in(""), None);
    }

    #[test]
    fn only_another_version_is_told_apart() {
        let program = |version: Option<&str>| HookProgram {
            path: "/usr/bin/sway-things".into(),
            version: version.map(str::to_owned),
        };
        assert_eq!(program(Some("0.1.0")).other_version(), Some("0.1.0"));
        let ours = program(Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(ours.other_version(), None);
        assert_eq!(program(None).other_version(), None);
    }
}
