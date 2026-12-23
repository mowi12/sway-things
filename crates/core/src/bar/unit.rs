// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! waybar's systemd user unit: whether it is enabled, and by whom, so that Sway Things never runs
//! a second waybar next to the one systemd starts.
//!
//! A distribution may enable `waybar.service` for every user: Debian's preset links it in
//! `/etc/systemd/user/graphical-session.target.wants/`. systemd then starts it when the session's
//! target is reached, a moment after sway started its bars, so at login no waybar of the unit
//! runs yet when Sway Things looks. `systemctl --user is-enabled` says whether the unit is
//! enabled, but not where the package itself links it below `/usr/lib/systemd/user`: it calls that
//! `disabled` or `static`, and systemd starts the unit all the same, so the links count too. A link in the user's own unit folder says that the user enabled it, which
//! `systemctl --user disable` takes back; one elsewhere (`/etc`, `/usr/lib`) only goes for the
//! user when the unit is masked for them, which needs no root.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::starter::Commands;
use crate::i18n::Text;
use crate::msg;

/// The name of waybar's unit.
pub const SERVICE: &str = "waybar.service";

/// The folders where links enable a user unit for every user, in systemd's order
/// (`systemd-analyze --user unit-paths`).
const GLOBAL_DIRS: &[&str] = &[
    "/etc/xdg/systemd/user",
    "/etc/systemd/user",
    "/run/systemd/user",
    "/usr/local/share/systemd/user",
    "/usr/share/systemd/user",
    "/usr/local/lib/systemd/user",
    "/usr/lib/systemd/user",
    "/lib/systemd/user",
];

/// How long after sway started the waybar of an enabled unit may take to come up: at login
/// systemd starts it once the session's target is reached, which sway's `exec` lines bring about
/// right after sway started its bars.
pub const GRACE: Duration = Duration::from_secs(10);

/// Who enabled waybar's unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enabled {
    /// The user, with a link in their own unit folder only (`systemctl --user enable`).
    ByUser,
    /// The distribution or an administrator, for every user (`systemctl --global enable`, a
    /// preset), or something at runtime.
    ForAll,
}

/// waybar's systemd user unit as the user manager has it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnitFile {
    /// Who enabled it; `None` where it isn't enabled, is masked or isn't there.
    pub enabled: Option<Enabled>,
    /// The folder of drop-ins in the user's unit folder (`waybar.service.d`), if there is one.
    pub drop_in: Option<PathBuf>,
}

impl UnitFile {
    /// Asks the user manager whether waybar's unit is enabled (`systemctl --user is-enabled`,
    /// never waiting more than two seconds), and reads the unit folders off the executor.
    pub async fn read() -> Self {
        let state = crate::systemd::output(&["is-enabled", SERVICE])
            .await
            .unwrap_or_default();
        blocking::unblock(move || {
            let global: Vec<PathBuf> = GLOBAL_DIRS.iter().map(PathBuf::from).collect();
            Self::from_state(&state, user_dir().as_deref(), &global)
        })
        .await
    }

    /// [`Self::read`] on a thread that may block.
    ///
    /// # Blocking
    ///
    /// Waits for `systemctl` and reads the unit folders.
    pub fn read_blocking() -> Self {
        async_io::block_on(Self::read())
    }

    /// The unit as `systemctl --user is-enabled` printed its `state`, with the user's unit folder
    /// `user` and the folders `global` that enable it for every user.
    ///
    /// # Blocking
    ///
    /// Reads the unit folders.
    fn from_state(state: &str, user: Option<&Path>, global: &[PathBuf]) -> Self {
        let by_user = user.is_some_and(linked_in);
        let for_all = global.iter().any(|dir| linked_in(dir));
        let enabled = match state.trim() {
            "enabled" if by_user && !for_all => Some(Enabled::ByUser),
            "enabled" | "enabled-runtime" => Some(Enabled::ForAll),
            // A package's own link isn't an enablement for `is-enabled`, but systemd follows it.
            "disabled" | "static" | "indirect" if for_all => Some(Enabled::ForAll),
            _ => None,
        };
        let drop_in = user
            .map(|user| user.join(format!("{SERVICE}.d")))
            .filter(|dir| dir.is_dir());
        Self { enabled, drop_in }
    }
}

/// The user's own folder of systemd units: `$XDG_CONFIG_HOME/systemd/user`, or
/// `~/.config/systemd/user`.
fn user_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".config"))
        })
        .map(|config| config.join("systemd/user"))
}

/// Whether a `*.wants`, `*.requires` or `*.upholds` folder in `dir` links waybar's unit.
///
/// # Blocking
///
/// Reads `dir`.
fn linked_in(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let path = entry.path();
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| matches!(extension, "wants" | "requires" | "upholds"))
            && std::fs::symlink_metadata(path.join(SERVICE)).is_ok()
    })
}

/// The commands that turn waybar's unit off, and on again, for the user to run: `disable` where
/// they enabled it themselves, or where it isn't enabled and only runs; `mask` where it is
/// enabled for every user, which `disable` can't change without root.
pub fn commands(enabled: Option<Enabled>) -> Commands {
    match enabled {
        Some(Enabled::ForAll) => Commands {
            change: format!("systemctl --user mask --now {SERVICE}"),
            undo: format!("systemctl --user unmask {SERVICE} && systemctl --user start {SERVICE}"),
        },
        Some(Enabled::ByUser) | None => Commands {
            change: format!("systemctl --user disable --now {SERVICE}"),
            undo: format!("systemctl --user enable --now {SERVICE}"),
        },
    }
}

/// That waybar's unit, enabled by `enabled`, runs the bar, with the command that turns it off: for
/// sway's log, where Sway Things starts no waybar for it. It says who starts the bar, not what the
/// bar shows: a drop-in can point the unit at our files.
pub fn runs_the_bar(enabled: Option<Enabled>) -> Text {
    Text::new(msg!(
        "waybar's systemd service {unit} runs the bar. To have sway start the bar of the Bar page \
         instead, turn the service off with this command and reload sway: {command}"
    ))
    .text("unit", Text::data(SERVICE))
    .text("command", Text::data(commands(enabled).change))
}

/// How long ago sway started: the age of its IPC socket (`SWAYSOCK`, or else sway's newest one
/// in `$XDG_RUNTIME_DIR`, as hooks find it), which sway makes as it starts and never writes again:
/// what goes over it doesn't change the file. `None` outside sway.
///
/// # Blocking
///
/// Reads `$XDG_RUNTIME_DIR` for sway's sockets where `SWAYSOCK` isn't set.
pub fn session_age() -> Option<Duration> {
    let socket = std::env::var_os("SWAYSOCK")
        .filter(|socket| !socket.is_empty())
        .map(PathBuf::from)
        .or_else(crate::ipc::newest_socket)?;
    std::fs::metadata(socket)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
}

/// Whether waybar's unit failed since sway started at `started`: it doesn't come up then, and isn't
/// waited for any longer. A failure from before counts for nothing: the user manager can outlive a
/// session, whose waybar failed when its sway went, and the unit is started again with this one.
///
/// Only a failure ends the wait early, not a unit that is `inactive` with no start job. At login
/// that is every unit's state at first: sway starts its bars before it runs the `exec` lines
/// (`load_swaybars`, then `run_deferred_commands` in sway's `main.c`), and one of those starts the
/// session's target, which only then queues the unit. When that line comes to it isn't known, so a
/// unit that is still to start and one that never does look the same.
pub async fn failed_since(started: SystemTime) -> bool {
    crate::systemd::output(&[
        "--timestamp=unix",
        "show",
        "--property=ActiveState,StateChangeTimestamp",
        SERVICE,
    ])
    .await
    .is_some_and(|shown| failed_in(&shown, started))
}

/// Whether the properties `shown` (`Name=value` lines, times as `@` and seconds) are those of a
/// unit that failed since `started`.
fn failed_in(shown: &str, started: SystemTime) -> bool {
    let value = |name: &str| {
        shown
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    };
    let changed = value("StateChangeTimestamp")
        .and_then(|time| time.strip_prefix('@')?.trim().parse::<u64>().ok());
    // systemd gives whole seconds, so the start counts from its whole second too.
    let started = started
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    value("ActiveState") == Some("failed") && changed.is_some_and(|changed| changed >= started)
}

/// How long to look yet for the waybar of a unit that is enabled (`enabled`), with sway started
/// `age` ago: what is left of [`GRACE`]. Nothing where the unit isn't enabled or sway's start
/// isn't known. Later in the session, an enabled unit that doesn't run was stopped or failed,
/// and doesn't come by itself. A unit that comes up only after [`GRACE`] runs next to ours until
/// the next reload of sway, whose hook ends ours ([`super::process::surplus`]).
pub fn wait_left(enabled: bool, age: Option<Duration>) -> Duration {
    match (enabled, age) {
        (true, Some(age)) => GRACE.saturating_sub(age),
        _ => Duration::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_enabled_the_unit_is_told_by_its_links() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let user = dir.path().join("user");
        let global = dir.path().join("global");
        let wants = |base: &Path| -> std::io::Result<()> {
            let wants = base.join("graphical-session.target.wants");
            std::fs::create_dir_all(&wants)?;
            std::os::unix::fs::symlink("/usr/lib/systemd/user/waybar.service", wants.join(SERVICE))
        };
        let read =
            |state: &str| UnitFile::from_state(state, Some(&user), std::slice::from_ref(&global));
        // Enabled by a preset: no link of the user's, `disable` would do nothing.
        wants(&global)?;
        assert_eq!(read("enabled\n").enabled, Some(Enabled::ForAll));
        // Linked by the package itself: systemd starts it, whatever `is-enabled` calls that.
        for state in ["disabled\n", "static\n"] {
            assert_eq!(read(state).enabled, Some(Enabled::ForAll), "{state:?}");
        }
        // Masked or not there, or systemctl gave no answer: not enabled.
        for state in ["masked\n", "masked-runtime\n", "", "not-found\n"] {
            assert_eq!(read(state).enabled, None, "{state:?}");
        }
        // The user's link too: the global one stays after `disable`.
        wants(&user)?;
        assert_eq!(read("enabled\n").enabled, Some(Enabled::ForAll));
        std::fs::remove_dir_all(&global)?;
        assert_eq!(read("enabled\n").enabled, Some(Enabled::ByUser));
        // Enabled at runtime only: in /run, which `disable` without `--runtime` leaves.
        assert_eq!(read("enabled-runtime\n").enabled, Some(Enabled::ForAll));
        // Off, with no link that starts it.
        std::fs::remove_dir_all(&user)?;
        for state in ["disabled\n", "static\n"] {
            assert_eq!(read(state).enabled, None, "{state:?}");
        }
        Ok(())
    }

    #[test]
    fn the_drop_in_folder_of_the_user_is_found() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        assert_eq!(
            UnitFile::from_state("disabled", Some(dir.path()), &[]).drop_in,
            None
        );
        let drop_in = dir.path().join("waybar.service.d");
        std::fs::create_dir(&drop_in)?;
        assert_eq!(
            UnitFile::from_state("disabled", Some(dir.path()), &[]).drop_in,
            Some(drop_in)
        );
        Ok(())
    }

    #[test]
    fn the_commands_fit_who_enabled_the_unit() {
        let mine = commands(Some(Enabled::ByUser));
        assert_eq!(mine.change, "systemctl --user disable --now waybar.service");
        assert_eq!(mine.undo, "systemctl --user enable --now waybar.service");
        assert_eq!(commands(None), mine);
        let all = commands(Some(Enabled::ForAll));
        assert_eq!(all.change, "systemctl --user mask --now waybar.service");
        assert_eq!(
            all.undo,
            "systemctl --user unmask waybar.service && systemctl --user start waybar.service"
        );
    }

    #[test]
    fn who_runs_the_bar_is_said_with_the_command_that_changes_it() {
        assert_eq!(
            runs_the_bar(Some(Enabled::ForAll)).english(),
            "waybar's systemd service waybar.service runs the bar. To have sway start the bar of \
             the Bar page instead, turn the service off with this command and reload sway: \
             systemctl --user mask --now waybar.service"
        );
    }

    #[test]
    fn an_enabled_unit_is_waited_for_only_while_sway_starts() {
        let secs = Duration::from_secs;
        assert_eq!(wait_left(true, Some(secs(1))), secs(9));
        assert_eq!(wait_left(true, Some(secs(60))), Duration::ZERO);
        assert_eq!(wait_left(true, None), Duration::ZERO);
        assert_eq!(wait_left(false, Some(Duration::ZERO)), Duration::ZERO);
    }

    #[test]
    fn only_a_failure_since_sway_started_ends_the_wait() {
        let started = SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_500);
        let shown = |state: &str, changed: &str| {
            format!("ActiveState={state}\nStateChangeTimestamp={changed}\n")
        };
        assert!(failed_in(&shown("failed", "@1000"), started));
        assert!(failed_in(&shown("failed", "@1003"), started));
        // The waybar of the session before, which ended with its sway.
        assert!(!failed_in(&shown("failed", "@999"), started));
        // Not started yet, or never: both look like this.
        assert!(!failed_in(&shown("inactive", ""), started));
        assert!(!failed_in(&shown("activating", "@1003"), started));
        assert!(!failed_in("", started));
    }
}
