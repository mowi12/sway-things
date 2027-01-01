// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Locking the screen with swaylock, and knowing that it is locked.
//!
//! A swaylock that runs says nothing: it reads its pictures before it asks sway for the lock, so
//! one that waits for a network drive leaves the screen open. What counts is that `swaylock -f`
//! returned with success, which it does only once sway locked the screen. That is noted with the
//! process that holds the lock ([`Note`]). A swaylock started elsewhere isn't in the note, but
//! sway gives a second one no lock, and that one then ends with [`REFUSED`].

use std::ffi::OsString;
use std::fs::File;
use std::os::unix::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{MARKER, SWAYLOCK, find};
use crate::i18n::Text;
use crate::msg;
use crate::session::Lock;
use crate::session::detached::last_line;
use crate::session::note::Note;
use crate::session::process;

/// How long swaylock may take to lock the screen. Below the five seconds logind waits before it
/// suspends all the same.
const LIMIT: Duration = Duration::from_secs(3);

/// swaylock's exit code if sway refuses it the lock, as another program holds it.
const REFUSED: i32 = 2;

/// The note of the swaylock that locked the screen, in `$XDG_RUNTIME_DIR`.
const NOTE: &str = "sway-things-locked";

/// The note of why the screen wasn't locked, until it is.
const FAILURE_NOTE: &str = "sway-things-not-locked";

/// The lock held while swaylock is started.
const START_LOCK: &str = "sway-things-locking.lock";

/// The config of a swaylock that gets none: neither ours nor the user's, whose pictures might
/// not answer either.
const NO_CONFIG: &str = "/dev/null";

/// What [`lock`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locked {
    /// The screen is locked now.
    Now,
    /// The screen was locked already.
    Already,
}

/// Why [`lock`] couldn't lock the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// swaylock isn't installed.
    NoSwaylock,
    /// swaylock ended without locking; the last line it wrote says why.
    Failed(String),
    /// swaylock didn't lock in time.
    TimedOut,
}

impl LockError {
    /// The lines that say it in a note.
    fn lines(&self) -> Vec<String> {
        match self {
            Self::NoSwaylock => vec!["missing".to_owned()],
            Self::Failed(said) => vec!["failed".to_owned(), said.clone()],
            Self::TimedOut => vec!["late".to_owned()],
        }
    }

    /// What [`LockError::lines`] wrote.
    fn from_lines(lines: &[String]) -> Option<Self> {
        match lines.first()?.as_str() {
            "missing" => Some(Self::NoSwaylock),
            "failed" => Some(Self::Failed(lines.get(1).cloned().unwrap_or_default())),
            "late" => Some(Self::TimedOut),
            _ => None,
        }
    }

    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoSwaylock => Text::new(msg!("swaylock isn't installed. Install it.")),
            Self::Failed(said) if said.is_empty() => {
                Text::new(msg!("swaylock didn't lock the screen"))
            }
            Self::Failed(said) => {
                Text::new(msg!("swaylock didn't lock the screen: {error}")).arg("error", said)
            }
            Self::TimedOut => Text::new(msg!("swaylock didn't lock the screen in time")),
        }
    }
}

/// Whether swaylock is known to have locked the screen of this session.
///
/// # Blocking
///
/// Reads `/proc`.
pub fn is_locked() -> bool {
    Locker::here(PathBuf::new()).is_locked()
}

/// Locks the screen with swaylock, reading `config` (`-C`) if given, and returns once it is
/// locked. If swaylock doesn't manage that in [`LIMIT`], or fails, it is ended and started once
/// more with `plain`, a config without pictures, or none at all. Nothing is started while the
/// screen is locked already, so the timeout, the lock before sleep and logind's `lock` event
/// never start a second one, and one that comes while another is about to lock waits for it.
///
/// # Blocking
///
/// Waits until swaylock locked the screen or ended, for each of the two at most [`LIMIT`].
///
/// # Errors
///
/// [`LockError::NoSwaylock`] if it isn't installed, else why the last one didn't lock.
pub fn lock(config: Option<&Path>, plain: Option<&Path>) -> Result<Locked, LockError> {
    let result = find(SWAYLOCK)
        .ok_or(LockError::NoSwaylock)
        .and_then(|program| {
            let locker = Locker::here(program);
            if locker.is_locked() {
                return Ok(Locked::Already);
            }
            // Without the lock the screen is locked all the same: at worst a second swaylock
            // gets none.
            let _turn = Lock::wait(START_LOCK, LIMIT * 2).ok();
            locker.lock(config, plain)
        });
    if let Some(note) = super::session_note(FAILURE_NOTE) {
        remember(&note, &result);
    }
    result
}

/// Notes in `note` why the screen isn't locked, or that it is.
fn remember(note: &Note, result: &Result<Locked, LockError>) {
    let noted = match result {
        Ok(_) => note.remove(),
        Err(error) => note.write(&error.lines()),
    };
    #[allow(
        clippy::let_underscore_must_use,
        reason = "the note only tells the checkup; whoever locks shows the error itself"
    )]
    let _ = noted;
}

/// Why the last try to lock the screen of this session failed, if it did.
///
/// # Blocking
///
/// Looks for sway's socket where `$SWAYSOCK` isn't set.
pub fn last_failure() -> Option<LockError> {
    LockError::from_lines(&super::session_note(FAILURE_NOTE)?.lines()?)
}

/// What it takes to lock one session.
#[derive(Debug)]
pub(super) struct Locker {
    /// swaylock.
    pub(super) program: PathBuf,
    /// The entries of the environment that make the session ([`process::session`]).
    pub(super) session: Option<[Vec<u8>; 2]>,
    /// The note of the swaylock that locked.
    pub(super) note: Option<Note>,
    /// Where swaylock's standard error goes.
    pub(super) log: Option<PathBuf>,
    /// How long one swaylock may take.
    pub(super) limit: Duration,
}

impl Locker {
    /// For the session this process runs in.
    ///
    /// # Blocking
    ///
    /// Looks for sway's socket where `$SWAYSOCK` isn't set.
    fn here(program: PathBuf) -> Self {
        Self {
            program,
            session: process::session(),
            note: super::session_note(NOTE),
            // Read for the reason swaylock didn't lock.
            log: Note::path_of("sway-things-lock.log"),
            limit: LIMIT,
        }
    }

    /// The numbers of the swaylocks that run in the session.
    fn running(&self) -> Vec<String> {
        process::find_in(self.session.clone(), SWAYLOCK, MARKER)
            .iter()
            .map(|found| found.pid.to_string())
            .collect()
    }

    /// Whether a swaylock that locked the screen still runs.
    pub(super) fn is_locked(&self) -> bool {
        let Some(holders) = self.note.as_ref().and_then(Note::lines) else {
            return false;
        };
        self.running().iter().any(|pid| holders.contains(pid))
    }

    /// See [`lock`].
    ///
    /// # Blocking
    ///
    /// Waits for swaylock, twice the limit at most.
    pub(super) fn lock(
        &self,
        config: Option<&Path>,
        plain: Option<&Path>,
    ) -> Result<Locked, LockError> {
        if self.is_locked() {
            return Ok(Locked::Already);
        }
        self.attempt(config)
            .or_else(|_| self.attempt(Some(plain.unwrap_or(Path::new(NO_CONFIG)))))
    }

    /// Starts one swaylock and waits until it locked, at most the limit; then it is ended.
    ///
    /// # Blocking
    ///
    /// Waits for swaylock.
    fn attempt(&self, config: Option<&Path>) -> Result<Locked, LockError> {
        let before = self.running();
        // A file, not a pipe: swaylock keeps its standard error after it detaches, so reading a
        // pipe to its end would wait until the screen is unlocked.
        let stderr = self
            .log
            .as_ref()
            .and_then(|log| File::create(log).ok())
            .map_or_else(Stdio::null, Stdio::from);
        let mut command = Command::new(&self.program);
        command.arg("-f");
        if let Some(config) = config {
            command.arg("-C").arg(config);
        }
        for entry in self.session.iter().flatten() {
            let mut parts = entry.splitn(2, |byte| *byte == b'=');
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                command.env(
                    OsString::from_vec(name.to_vec()),
                    OsString::from_vec(value.to_vec()),
                );
            }
        }
        let failed = || {
            let said = self.log.as_ref().and_then(|log| std::fs::read(log).ok());
            let said = said.map(|said| last_line(&said)).unwrap_or_default();
            LockError::Failed(said)
        };
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .map_err(|_| failed())?;
        let until = Instant::now() + self.limit;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) | Err(_) => {
                    // Not waited for: a read that hangs in the kernel can hold back its end too.
                    std::thread::spawn(move || crate::child::end(&mut child));
                    return Err(LockError::TimedOut);
                }
            }
        };
        if status.code() == Some(REFUSED) {
            return Ok(Locked::Already);
        }
        if !status.success() {
            return Err(failed());
        }
        let holders: Vec<String> = self
            .running()
            .into_iter()
            .filter(|pid| !before.contains(pid))
            .collect();
        if let Some(note) = &self.note {
            #[allow(
                clippy::let_underscore_must_use,
                reason = "without the note the next lock starts a swaylock, which sway refuses while this one runs"
            )]
            let _ = note.write(&holders);
        }
        Ok(Locked::Now)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::{LockError, Locked, Locker};
    use crate::session::note::Note;

    /// Behaves like `swaylock -f -C <config>`: reads the pictures of the config, then leaves a
    /// process of its own behind that holds the lock while the file `held` is there. A config
    /// with `refused` gets no lock from sway, one with `broken` is one swaylock can't read.
    const SWAYLOCK: &str = r#"#!/bin/sh
dir=${0%/*}
if [ "$1" = hold ]; then
  while [ -e "$dir/held" ]; do sleep 0.05; done
  exit 0
fi
while IFS= read -r line; do
  case $line in
    image=*) cat "${line#image=}" >/dev/null ;;
    refused) exit 2 ;;
    broken) echo "unknown option" >&2; exit 1 ;;
  esac
done <"$3"
: >"$dir/held"
"$0" hold </dev/null >/dev/null 2>&1 &
"#;

    struct Setup {
        dir: tempfile::TempDir,
        locker: Locker,
    }

    impl Setup {
        fn new() -> Self {
            use std::os::unix::fs::PermissionsExt as _;
            let dir = tempfile::tempdir().unwrap();
            let program = dir.path().join("swaylock");
            std::fs::write(&program, SWAYLOCK).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let runtime = format!("XDG_RUNTIME_DIR={}", dir.path().display());
            let locker = Locker {
                program,
                session: Some([runtime.into_bytes(), b"WAYLAND_DISPLAY=wayland-t".to_vec()]),
                note: Some(Note::new(&dir.path().join("note"), "sway-ipc.1.sock")),
                log: Some(dir.path().join("log")),
                limit: Duration::from_millis(1500),
            };
            Self { dir, locker }
        }

        fn config(&self, name: &str, text: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            std::fs::write(&path, format!("{text}\n")).unwrap();
            path
        }

        fn unlock(&self) {
            std::fs::remove_file(self.dir.path().join("held")).unwrap();
            let until = Instant::now() + Duration::from_secs(5);
            while !self.locker.running().is_empty() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn the_screen_is_locked_once_swaylock_said_so() {
        let setup = Setup::new();
        let config = setup.config("config", "color=000000");
        assert!(!setup.locker.is_locked());
        let lock = || setup.locker.lock(Some(&config), None);
        assert_eq!(lock(), Ok(Locked::Now));
        assert!(setup.locker.is_locked());
        assert_eq!(lock(), Ok(Locked::Already));
        setup.unlock();
        assert!(!setup.locker.is_locked());
    }

    #[test]
    fn a_swaylock_that_hangs_isn_t_a_locked_screen() {
        let setup = Setup::new();
        let stuck = setup.dir.path().join("stuck.png");
        let made = std::process::Command::new("mkfifo").arg(&stuck).status();
        assert!(made.is_ok_and(|status| status.success()));
        let config = setup.config("config", &format!("image={}", stuck.display()));
        let plain = setup.config("plain", "color=000000");
        std::thread::scope(|scope| {
            let first = scope.spawn(|| setup.locker.lock(Some(&config), Some(&plain)));
            let until = Instant::now() + Duration::from_secs(1);
            while setup.locker.running().is_empty() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            // It runs, and the screen is open.
            assert!(!setup.locker.is_locked());
            assert_eq!(first.join().unwrap(), Ok(Locked::Now));
        });
        assert!(setup.locker.is_locked());
        // Lets the reader of the stand-in go.
        drop(std::fs::File::options().write(true).open(&stuck));
        setup.unlock();
    }

    #[test]
    fn a_refused_lock_is_one_of_another_program_and_a_failed_one_says_why() {
        let setup = Setup::new();
        let refused = setup.config("refused", "refused");
        assert_eq!(setup.locker.lock(Some(&refused), None), Ok(Locked::Already));
        let broken = setup.config("broken", "broken");
        assert_eq!(
            setup.locker.lock(Some(&broken), Some(&broken)),
            Err(LockError::Failed("unknown option".to_owned()))
        );
        // A config that is broken doesn't leave the screen open.
        assert_eq!(
            setup
                .locker
                .lock(Some(&broken), Some(Path::new("/dev/null"))),
            Ok(Locked::Now)
        );
        setup.unlock();
    }

    #[test]
    fn why_the_screen_was_not_locked_is_noted_until_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let note = Note::new(&dir.path().join("note"), "/run/sway.sock");
        let noted = || note.lines().and_then(|lines| LockError::from_lines(&lines));
        assert_eq!(noted(), None);
        for error in [
            LockError::NoSwaylock,
            LockError::TimedOut,
            LockError::Failed(String::new()),
            LockError::Failed("no such file".to_owned()),
        ] {
            super::remember(&note, &Err(error.clone()));
            assert_eq!(noted(), Some(error));
        }
        super::remember(&note, &Ok(Locked::Already));
        assert_eq!(noted(), None);
    }
}
