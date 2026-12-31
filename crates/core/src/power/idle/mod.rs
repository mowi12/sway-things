// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Locking the screen, turning the screens off and suspending after a while without input, with
//! swayidle.
//!
//! sway skips `exec` lines at a reload, so a line of a generated file would only take a change
//! at the next login. Sway Things starts swayidle like the night light's tool instead: detached
//! for the session (`setsid -f`), with `SWAY_THINGS_IDLE=<fingerprint of its arguments>` in its
//! environment, by `sway-things hook idle`, which `80-hooks.conf` runs at every start and reload
//! of sway while the switch is on, and the app and the command line when a setting changes.
//! [`sync_with`] makes it so that exactly the swayidle the settings ask for runs.
//!
//! swayidle runs each of its commands through `sh -c`, so it only ever gets fixed lines of ours
//! without any word from outside: `sway-things hook idle lock|screens-off|screens-on|suspend
//! --on battery|ac` ([`IdleAction::line`]). The hook does the work with argument arrays
//! ([`screens`], [`suspend_on`], [`lock`]). `-C /dev/null` keeps a swayidle config of the user's
//! out of it, which swayidle would otherwise read besides its arguments.
//!
//! A swayidle the user starts (a line of their config, a systemd unit) is never ended, and while
//! one runs or the config starts one, Sway Things starts none.

mod act;
pub mod awake;
pub mod handover;
mod locking;
#[cfg(any(test, feature = "test-support"))]
pub mod stand_in;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub use self::act::{power_source, screens, suspend, suspend_on};
pub use self::locking::{LockError, Locked, is_locked, lock};
pub use crate::command::{IdleAction, PowerSource};
use crate::delegate::find_program;
use crate::i18n::Text;
use crate::msg;
use crate::push;
pub use crate::registry::idle::{
    ENABLED, LOCK, LOCK_AFTER, LOCK_BEFORE_SLEEP, SCREEN_MINUTES, SCREENS_OFF, SCREENS_OFF_AFTER,
    SUSPEND_AC, SUSPEND_AC_AFTER, SUSPEND_BATTERY, SUSPEND_BATTERY_AFTER, SUSPEND_MINUTES,
};
use crate::registry::{Registry, Value};
use crate::session::note::Note;
use crate::session::process;
use crate::session::{Lock, LockError as SessionLockError};
use crate::state::State;
use crate::sway_config::{Directive, SwayConfig};

/// The environment variable that marks the swayidle Sway Things started; its value is the
/// fingerprint of its arguments.
pub const MARKER: &str = "SWAY_THINGS_IDLE";

/// The lock held while swayidle is started or ended.
const SYNC_LOCK: &str = "sway-things-idle.lock";

/// The idle manager's program.
pub const SWAYIDLE: &str = "swayidle";
/// The screen locker's program, also swaylock-effects'.
pub const SWAYLOCK: &str = "swaylock";

/// Every setting of the idle handling, whose change [`sync`] follows.
pub const KEYS: [&str; 10] = [
    ENABLED,
    LOCK,
    LOCK_AFTER,
    SCREENS_OFF,
    SCREENS_OFF_AFTER,
    SUSPEND_BATTERY,
    SUSPEND_BATTERY_AFTER,
    SUSPEND_AC,
    SUSPEND_AC_AFTER,
    LOCK_BEFORE_SLEEP,
];

/// Where `program` is installed, if it is.
fn find(program: &str) -> Option<PathBuf> {
    find_program(program, std::env::var_os("PATH").as_deref())
}

/// The note `name` of the sway session of `$SWAYSOCK`, or of sway's newest one for a program that
/// runs outside of it (a notification daemon systemd starts).
///
/// # Blocking
///
/// Looks for sway's socket where `$SWAYSOCK` isn't set.
fn session_note(name: &str) -> Option<Note> {
    let socket = std::env::var_os("SWAYSOCK")
        .filter(|socket| !socket.is_empty())
        .map(PathBuf::from)
        .or_else(crate::ipc::newest_socket)?;
    Some(Note::new(
        &Note::path_of(name)?,
        &socket.display().to_string(),
    ))
}

/// Whether swayidle is installed.
pub fn has_swayidle() -> bool {
    find(SWAYIDLE).is_some()
}

/// Whether swaylock (or swaylock-effects) is installed.
pub fn has_swaylock() -> bool {
    find(SWAYLOCK).is_some()
}

/// The idle settings in effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Whether the idle handling is on.
    pub on: bool,
    /// The minutes until the screen locks; `None` while it doesn't.
    pub lock: Option<u32>,
    /// The minutes until the screens turn off; `None` while they don't.
    pub screens_off: Option<u32>,
    /// The minutes until the computer suspends on battery; `None` while it doesn't.
    pub suspend_battery: Option<u32>,
    /// The minutes until the computer suspends when plugged in; `None` while it doesn't.
    pub suspend_ac: Option<u32>,
    /// Whether the screen locks before the computer sleeps.
    pub lock_before_sleep: bool,
}

/// The value of `key` in effect in `state`: the stored one, else the default.
fn value(state: &State, key: &str) -> Option<Value> {
    state.get(key, None).cloned().or_else(|| {
        Registry::builtin()
            .get(key)
            .map(crate::registry::Setting::default_value)
    })
}

impl Settings {
    /// The settings in effect in `state`.
    pub fn of(state: &State) -> Self {
        Self::read(|key| value(state, key))
    }

    /// The settings with the values `value` gives for the keys, the defaults where it gives
    /// none or a value of another type.
    pub fn read(value: impl Fn(&str) -> Option<Value>) -> Self {
        let default = |key: &str| {
            Registry::builtin()
                .get(key)
                .map(crate::registry::Setting::default_value)
        };
        let get = |key: &str| value(key).or_else(|| default(key));
        let on = |key: &str| match get(key) {
            Some(Value::Bool(on)) => on,
            _ => matches!(default(key), Some(Value::Bool(true))),
        };
        let minutes = |switch: &str, key: &str, (min, max): (i64, i64)| {
            on(switch).then(|| {
                let minutes = match get(key) {
                    Some(Value::Integer(minutes)) => minutes,
                    _ => min,
                };
                u32::try_from(minutes.clamp(min, max)).unwrap_or(1)
            })
        };
        Self {
            on: on(ENABLED),
            lock: minutes(LOCK, LOCK_AFTER, SCREEN_MINUTES),
            screens_off: minutes(SCREENS_OFF, SCREENS_OFF_AFTER, SCREEN_MINUTES),
            suspend_battery: minutes(SUSPEND_BATTERY, SUSPEND_BATTERY_AFTER, SUSPEND_MINUTES),
            suspend_ac: minutes(SUSPEND_AC, SUSPEND_AC_AFTER, SUSPEND_MINUTES),
            lock_before_sleep: on(LOCK_BEFORE_SLEEP),
        }
    }

    /// These settings while the computer is kept awake ([`awake`]): nothing happens after a while
    /// without input, and the lock before sleep stays.
    #[must_use]
    pub fn awake(self) -> Self {
        Self {
            lock: None,
            screens_off: None,
            suspend_battery: None,
            suspend_ac: None,
            ..self
        }
    }
}

/// How swayidle is started: its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Its arguments.
    pub args: Vec<String>,
}

impl Plan {
    /// What tells this plan from another: a hash of the arguments.
    pub fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(SWAYIDLE);
        for arg in &self.args {
            hash.update([0]);
            hash.update(arg);
        }
        hash.finalize()
            .iter()
            .take(8)
            .fold(String::new(), |mut text, byte| {
                push!(text, "{byte:02x}");
                text
            })
    }
}

/// The arguments that start swayidle as `settings` say, `None` while it is off or has nothing to
/// do. Without swaylock (`swaylock` false), nothing locks: the timeout that locks, the lock before
/// sleep and logind's `lock` event (`loginctl lock-session`) are left out.
///
/// `-w` has swayidle wait for each command, so the lock is in place before the computer sleeps:
/// the hook returns once swaylock locked the screen. A timeout counts from the last input.
pub fn plan(settings: &Settings, swaylock: bool) -> Option<Plan> {
    if !settings.on {
        return None;
    }
    let line = |action: IdleAction| action.line();
    let seconds = |minutes: u32| (u64::from(minutes) * 60).to_string();
    let mut events: Vec<String> = Vec::new();
    if let (Some(minutes), true) = (settings.lock, swaylock) {
        events.extend(["timeout".into(), seconds(minutes), line(IdleAction::Lock)]);
    }
    if let Some(minutes) = settings.screens_off {
        events.extend([
            "timeout".into(),
            seconds(minutes),
            line(IdleAction::ScreensOff),
            "resume".into(),
            line(IdleAction::ScreensOn),
        ]);
    }
    for (minutes, source) in [
        (settings.suspend_battery, PowerSource::Battery),
        (settings.suspend_ac, PowerSource::Ac),
    ] {
        if let Some(minutes) = minutes {
            events.extend([
                "timeout".into(),
                seconds(minutes),
                line(IdleAction::Suspend(source)),
            ]);
        }
    }
    if settings.lock_before_sleep && swaylock {
        events.extend(["before-sleep".into(), line(IdleAction::Lock)]);
    }
    if settings.screens_off.is_some() {
        // Screens turned off before a suspend come back with the computer.
        events.extend(["after-resume".into(), line(IdleAction::ScreensOn)]);
    }
    if swaylock {
        events.extend(["lock".into(), line(IdleAction::Lock)]);
    }
    if events.is_empty() {
        return None;
    }
    let mut args: Vec<String> = vec!["-w".into(), "-C".into(), "/dev/null".into()];
    args.extend(events);
    Some(Plan { args })
}

/// A swayidle that runs and that Sway Things didn't start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    /// Its process number.
    pub pid: u32,
    /// Its arguments, as the kernel has them.
    pub args: Vec<String>,
}

/// A swayidle of this session that Sway Things didn't start, if one runs.
pub fn foreign() -> Option<Foreign> {
    process::find(SWAYIDLE, MARKER)
        .into_iter()
        .find(|found| found.marker.is_none())
        .map(|found| Foreign {
            pid: found.pid,
            args: found
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
        })
}

/// Whether the swayidle Sway Things started runs in this session.
pub fn running() -> bool {
    !process::marked(SWAYIDLE, MARKER).is_empty()
}

/// The `exec` and `exec_always` lines of `config` that start swayidle, also inside a shell
/// command. A line that runs Sway Things is ours.
pub fn own_lines(config: &SwayConfig) -> Vec<&Directive> {
    config
        .directives
        .iter()
        .filter(|directive| {
            directive.block.is_empty()
                && (directive.name.eq_ignore_ascii_case("exec")
                    || directive.name.eq_ignore_ascii_case("exec_always"))
        })
        .filter(|directive| {
            directive
                .args
                .iter()
                .flat_map(|arg| arg.split(is_separator))
                .take_while(|word| word.rsplit('/').next() != Some("sway-things"))
                .any(|word| program_of(word) == SWAYIDLE)
        })
        .collect()
}

/// Whether `character` ends a word of a shell command.
fn is_separator(character: char) -> bool {
    character.is_whitespace() || matches!(character, ';' | '&' | '|' | '(' | ')')
}

/// The program `word` names, without quotes and folders.
fn program_of(word: &str) -> &str {
    let word = word.trim_matches(|character| matches!(character, '"' | '\''));
    word.rsplit('/').next().unwrap_or(word)
}

/// Why [`sync`] did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncError {
    /// No `XDG_RUNTIME_DIR` or no `WAYLAND_DISPLAY`: not in a session, so nothing is started or
    /// ended.
    NoSession,
    /// Another command kept the lock for longer than a few seconds.
    Busy,
}

impl SyncError {
    /// What is wrong, to show.
    pub fn text(self) -> Text {
        match self {
            Self::NoSession => Text::new(msg!(
                "Not in a sway session, because XDG_RUNTIME_DIR or WAYLAND_DISPLAY isn't set. \
                 swayidle is neither started nor ended."
            )),
            Self::Busy => Text::new(msg!("Another command of Sway Things is starting swayidle")),
        }
    }
}

/// Why the idle handling that is on doesn't run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// swayidle isn't installed.
    NoSwayidle,
    /// Every step is off, or the only one left needs swaylock, which isn't installed.
    NothingToDo,
    /// swayidle ended at once; the last line it wrote says why.
    Ended(String),
}

impl Problem {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoSwayidle => Text::new(msg!("swayidle isn't installed. Install it.")),
            Self::NothingToDo => Text::new(msg!(
                "Nothing is set to happen. Turn on at least one step, or install swaylock to lock \
                 the screen."
            )),
            Self::Ended(said) if said.is_empty() => {
                Text::new(msg!("swayidle ended right after it started"))
            }
            Self::Ended(said) => {
                Text::new(msg!("swayidle ended right after it started: {error}")).arg("error", said)
            }
        }
    }
}

/// What [`sync`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Synced {
    /// How many of the swayidles Sway Things started were ended.
    pub ended: usize,
    /// Whether swayidle was started.
    pub started: bool,
    /// Whether the swayidle that runs already was kept, as it runs as set.
    pub kept: bool,
    /// A swayidle of the user's own that runs; then Sway Things runs none.
    pub foreign: Option<Foreign>,
    /// Why the idle handling that is on doesn't run.
    pub problem: Option<Problem>,
}

/// [`sync_with`] for the settings of `state`; `external` says whether the user's config starts
/// swayidle ([`own_lines`]).
///
/// # Blocking
///
/// Waits up to five seconds for another process's change of swayidle to end.
///
/// # Errors
///
/// Those of [`sync_with`].
pub fn sync(state: &State, external: bool) -> Result<Synced, SyncError> {
    let settings = Settings::of(state);
    sync_with(|| settings, external)
}

/// The log of swayidle's standard error, for the reason it ended.
fn log_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join("sway-things-idle.log"))
}

/// Has exactly the swayidle run that the settings ask for: none while the switch is off, while
/// the user's config starts one (`external`) or one of the user's own runs, without swayidle or
/// while nothing is set to happen; else one with the arguments of [`plan`]. Ends the others Sway
/// Things started in this session, which turns screens it turned off on again (swayidle runs its
/// `resume` commands when it ends). `settings` is read once the lock is held, so of the hook and
/// the app running at once the second acts on what is set by then.
///
/// # Blocking
///
/// Waits up to five seconds for another process's change of swayidle to end.
///
/// # Errors
///
/// [`SyncError::NoSession`] outside a sway session, [`SyncError::Busy`] if the lock stays held
/// for five seconds.
pub fn sync_with(settings: impl FnOnce() -> Settings, external: bool) -> Result<Synced, SyncError> {
    let in_session = ["XDG_RUNTIME_DIR", "WAYLAND_DISPLAY"]
        .iter()
        .all(|variable| std::env::var_os(variable).is_some_and(|value| !value.is_empty()));
    if !in_session {
        return Err(SyncError::NoSession);
    }
    let _lock = Lock::wait(SYNC_LOCK, Duration::from_secs(5)).map_err(|error| match error {
        SessionLockError::NoRuntimeDir => SyncError::NoSession,
        SessionLockError::Busy => SyncError::Busy,
    })?;
    let kept_awake = awake::is_on();
    let settings = if kept_awake {
        settings().awake()
    } else {
        settings()
    };
    let ours = process::marked(SWAYIDLE, MARKER);
    let mut synced = Synced {
        foreign: foreign(),
        ..Synced::default()
    };
    let wanted = if !settings.on || external || synced.foreign.is_some() {
        None
    } else if !has_swayidle() {
        synced.problem = Some(Problem::NoSwayidle);
        None
    } else {
        let plan = plan(&settings, has_swaylock());
        if plan.is_none() && !kept_awake {
            synced.problem = Some(Problem::NothingToDo);
        }
        plan
    };
    let fingerprint = wanted.as_ref().map(Plan::fingerprint);
    let mut unwanted = Vec::new();
    for found in ours {
        let same = fingerprint.is_some() && found.marker.as_deref() == fingerprint.as_deref();
        if same && !synced.kept {
            synced.kept = true;
        } else {
            unwanted.push(found.pid);
        }
    }
    process::end(&unwanted);
    synced.ended = unwanted.len();
    if let (Some(plan), Some(fingerprint), false) = (wanted, fingerprint, synced.kept) {
        match start(&plan, &fingerprint) {
            Ok(()) => synced.started = true,
            Err(problem) => synced.problem = Some(problem),
        }
    }
    Ok(synced)
}

/// Starts swayidle with `plan` detached, marked with `fingerprint`, and checks a moment later
/// that it still runs: a swayidle built without logind ends at once when asked for
/// `before-sleep` or `lock`, and says so.
///
/// # Blocking
///
/// Waits for `setsid` to start swayidle, and half a second after.
fn start(plan: &Plan, fingerprint: &str) -> Result<(), Problem> {
    let path = find(SWAYIDLE).ok_or(Problem::NoSwayidle)?;
    let log = log_path();
    let stderr = log
        .as_ref()
        .and_then(|log| std::fs::File::create(log).ok())
        .map_or_else(Stdio::null, Stdio::from);
    let started = Command::new("setsid")
        .arg("-f")
        .arg(path)
        .args(&plan.args)
        .env(MARKER, fingerprint)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        .status()
        .is_ok_and(|status| status.success());
    if !started {
        return Err(Problem::Ended(String::new()));
    }
    std::thread::sleep(Duration::from_millis(500));
    if running() {
        return Ok(());
    }
    Err(Problem::Ended(
        log.map(|log| last_line(&log)).unwrap_or_default(),
    ))
}

/// The last line of the file `path` that isn't empty, or nothing.
fn last_line(path: &std::path::Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| {
            text.lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .map(ToOwned::to_owned)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
