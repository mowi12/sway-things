// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Programs that outlive Sway Things: the night light, swayidle, a recorder, `wl-mirror`, the
//! bar. They start in a session of their own (`setsid -f`), so they neither end with the caller
//! nor stay behind as a child nobody waits for.
//!
//! `setsid -f` returns before the program starts, and says that all went well even if there is
//! no such program. So each start is marked in the program's environment with [`TOKEN`], and
//! whoever starts one looks a moment later whether something with that mark runs
//! ([`Launched::after`]). If not, the last line the program wrote says why.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::process;
use crate::i18n::Text;
use crate::msg;

/// The variable that marks what one start began, with a value no other start has.
const TOKEN: &str = "SWAY_THINGS_START";

/// How long a program gets to end by itself before it counts as started. One that can't do its
/// work (no session, an option it doesn't know) ends at once.
pub const MOMENT: Duration = Duration::from_millis(500);

/// A program to start.
#[derive(Debug, Clone)]
pub struct Detached {
    program: OsString,
    args: Vec<OsString>,
    marker: Option<(&'static str, String)>,
    log: Option<PathBuf>,
    inherits_output: bool,
}

/// Why a program doesn't run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// `setsid` can't be run.
    NoSetsid,
    /// The program ended at once, or isn't there. With the last line it wrote, untrusted text;
    /// empty if it said nothing or nothing kept it.
    Ended(String),
}

impl StartError {
    /// Why `program` doesn't run, to show.
    pub fn text(&self, program: &str) -> Text {
        match self {
            Self::NoSetsid => msg!("setsid can't be run").into(),
            Self::Ended(said) if said.is_empty() => {
                Text::new(msg!("{program} ended right after it started")).arg("program", program)
            }
            Self::Ended(said) => Text::new(msg!("{program} ended right after it started: {said}"))
                .arg("program", program)
                .arg("said", said),
        }
    }
}

impl Detached {
    /// `program`, a path or a name in `PATH`, without arguments.
    pub fn new(program: impl Into<OsString>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            marker: None,
            log: None,
            inherits_output: false,
        }
    }

    /// With `args` after the others.
    #[must_use]
    pub fn args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        let args = args.into_iter().map(|arg| arg.as_ref().to_owned());
        self.args.extend(args);
        self
    }

    /// With `variable` set to `value` in its environment, by which [`process::marked`] finds it
    /// later on.
    #[must_use]
    pub fn marked(mut self, variable: &'static str, value: impl Into<String>) -> Self {
        self.marker = Some((variable, value.into()));
        self
    }

    /// With what it writes to its standard error kept in the file `name` of the runtime
    /// directory, from which the reason is read if it ends.
    #[must_use]
    pub fn logged(mut self, name: &str) -> Self {
        self.log = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|dir| !dir.is_empty())
            .map(|dir| PathBuf::from(dir).join(name));
        self
    }

    /// With its output where ours goes (sway's log, for a hook).
    #[must_use]
    pub fn inherits_output(mut self) -> Self {
        self.inherits_output = true;
        self
    }

    /// Starts it, without looking whether it runs: whoever calls this asks [`Launched`] later.
    ///
    /// # Errors
    ///
    /// [`StartError::NoSetsid`].
    ///
    /// # Blocking
    ///
    /// Waits for `setsid`, which returns at once.
    pub fn launch_apart(&self) -> Result<Launched, StartError> {
        let token = token();
        let output = || {
            if self.inherits_output {
                Stdio::inherit()
            } else {
                Stdio::null()
            }
        };
        let errors = self
            .log
            .as_ref()
            .and_then(|log| std::fs::File::create(log).ok())
            .map_or_else(output, Stdio::from);
        let mut command = Command::new("setsid");
        command
            .arg("-f")
            .arg(&self.program)
            .args(&self.args)
            .env(TOKEN, &token);
        if let Some((variable, value)) = &self.marker {
            command.env(variable, value);
        }
        let status = command
            .stdin(Stdio::null())
            .stdout(output())
            .stderr(errors)
            .status();
        if !status.is_ok_and(|status| status.success()) {
            return Err(StartError::NoSetsid);
        }
        Ok(Launched {
            token: Some(token),
            log: self.log.clone(),
            at: Instant::now(),
        })
    }

    /// Starts it and says after [`MOMENT`] whether it runs, with its process.
    ///
    /// # Errors
    ///
    /// A [`StartError`].
    ///
    /// # Blocking
    ///
    /// Waits [`MOMENT`].
    pub fn start_apart(&self) -> Result<u32, StartError> {
        self.launch_apart()?.after(MOMENT)
    }
}

/// What [`Detached::launch_apart`] began.
#[derive(Debug, Clone)]
pub struct Launched {
    /// The value of [`TOKEN`]; `None` for a stand-in of the tests, which always runs.
    token: Option<String>,
    log: Option<PathBuf>,
    at: Instant,
}

impl Launched {
    /// One that a test only notes.
    #[cfg(test)]
    pub(crate) fn noted() -> Self {
        Self {
            token: None,
            log: None,
            at: Instant::now(),
        }
    }

    /// The process of the program, `wait` after it was launched; one that is that old already is
    /// looked for at once.
    ///
    /// # Errors
    ///
    /// [`StartError::Ended`] if it doesn't run any more.
    ///
    /// # Blocking
    ///
    /// Waits for the rest of `wait`.
    pub fn after(&self, wait: Duration) -> Result<u32, StartError> {
        let Some(token) = &self.token else {
            return Ok(0);
        };
        let entry = format!("{TOKEN}={token}");
        std::thread::sleep(wait.saturating_sub(self.at.elapsed()));
        while let Some((pid, name)) = process::with_entry(&entry) {
            // On a busy computer, the program may not have taken over from `setsid` yet.
            if name != "setsid" {
                return Ok(pid);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let log = self.log.as_ref();
        let said = log
            .and_then(|log| std::fs::read(log).ok())
            .map(|log| last_line(&log))
            .unwrap_or_default();
        Err(StartError::Ended(said))
    }
}

/// The last line of `text` that isn't blank, without control characters.
pub(crate) fn last_line(text: &[u8]) -> String {
    String::from_utf8_lossy(text)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// A value no other start has: this process, the time and a count.
fn token() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{now}-{count}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_stays_is_found_by_its_process() {
        let started = Detached::new("sleep").args(["30"]).start_apart().unwrap();
        assert!(process::runs(started));
        process::end(&[started]);
        assert!(!process::runs(started));
    }

    #[test]
    fn a_program_that_ends_or_isnt_there_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let mut ends = Detached::new("ls").args(["--no-such-option"]);
        ends.log = Some(dir.path().join("log"));
        let Err(StartError::Ended(said)) = ends.start_apart() else {
            panic!("it runs");
        };
        assert_ne!(said, "");
        let mut missing = Detached::new("/nonexistent/program");
        missing.log = Some(dir.path().join("log"));
        let Err(StartError::Ended(said)) = missing.start_apart() else {
            panic!("it runs");
        };
        assert!(said.contains("/nonexistent/program"), "{said}");
        // Without a log there is no reason, but still an error.
        let quiet = Detached::new("true").start_apart();
        assert_eq!(quiet, Err(StartError::Ended(String::new())));
    }
}
