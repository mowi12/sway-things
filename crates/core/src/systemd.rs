// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asking the systemd user manager: `systemctl --user` with an argument array, never a shell,
//! and never waiting for long. The drop-ins the user writes for a unit. And timers that run
//! `sway-things` ([`start_timer`]), as there is no daemon.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_lite::FutureExt;

/// The output of `systemctl --user <args>`, if it ran within two seconds.
pub(crate) async fn output(args: &[&str]) -> Option<String> {
    let run = async {
        let output = async_process::Command::new("systemctl")
            .arg("--user")
            .args(args)
            .stdin(async_process::Stdio::null())
            .stderr(async_process::Stdio::null())
            .output()
            .await
            .ok()?;
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let timeout = async {
        async_io::Timer::after(Duration::from_secs(2)).await;
        None
    };
    run.or(timeout).await
}

/// Whether a systemd user session answers and has the unit `name`.
pub(crate) async fn is_loaded(name: &str) -> bool {
    let load = output(&["show", "--property=LoadState", "--value", name]).await;
    load.as_deref().map(str::trim) == Some("loaded")
}

/// The drop-in that has a unit start `program` with `options`, each with its file, in place of what
/// the unit itself starts. A file in the home directory is written with `%h`.
pub(crate) fn starting(program: &Path, options: &[(&str, &Path)]) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut line = format!("ExecStart={}", program.display());
    for (option, file) in options {
        let in_home = home
            .as_deref()
            .and_then(|home| file.strip_prefix(home).ok());
        let file = in_home.map_or_else(
            || file.display().to_string(),
            |relative| format!("%h/{}", relative.display()),
        );
        line = format!("{line} {option} {file}");
    }
    format!("[Service]\nExecStart=\n{line}")
}

/// Runs `systemctl --user <args>` and waits for it, at most ten seconds.
///
/// # Errors
///
/// What `systemctl` reported, if it failed, couldn't be run or didn't answer.
pub(crate) async fn run(args: &[&str]) -> Result<(), String> {
    let run = async {
        let output = async_process::Command::new("systemctl")
            .arg("--user")
            .args(args)
            .stdin(async_process::Stdio::null())
            .output()
            .await
            .map_err(|error| format!("systemctl: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "systemctl --user {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            ))
        }
    };
    let timeout = async {
        async_io::Timer::after(Duration::from_secs(10)).await;
        Err(format!("systemctl --user {}: no answer", args.join(" ")))
    };
    run.or(timeout).await
}

/// Whether a systemd user manager runs for this user, so there can be timers.
pub fn has_timers() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .is_some_and(|dir| dir.join("systemd").join("private").exists())
}

/// The `sway-things` program for a timer: next to the running program, else from `PATH`.
pub fn program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("sway-things")))
        .filter(|program| program.is_file())
        .unwrap_or_else(|| PathBuf::from("sway-things"))
}

/// Stops the timers that match `pattern`, if any run.
pub(crate) async fn stop_timers(pattern: &str) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a timer that doesn't run is stopped already, and without systemd there is nothing to stop"
    )]
    let _ = async_process::Command::new("systemctl")
        .args(["--user", "stop", "--quiet", pattern])
        .output()
        .await;
}

/// What a command of a timer needs of this process, as it runs outside the session: sway's
/// socket, where the settings are and the time zone. The same for every timer, so none looks for
/// the settings in another folder than the app.
const VARIABLES: [&str; 4] = ["SWAYSOCK", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "TZ"];

/// The arguments of `systemd-run` for [`start_timer`], with the environment `variable` reads.
/// systemd is told to leave a `$` in the command alone, as in the name of a display.
fn timer_args(
    unit: &str,
    when: &[String],
    variable: impl Fn(&str) -> Option<OsString>,
    command: &[&OsStr],
) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["--user", "--quiet", "--collect", "--expand-environment=no"]
        .map(OsString::from)
        .to_vec();
    args.push(format!("--unit={unit}").into());
    args.extend(when.iter().map(OsString::from));
    args.push("--timer-property=AccuracySec=1s".into());
    for name in VARIABLES {
        if let Some(value) = variable(name) {
            let mut assignment = OsString::from(format!("--setenv={name}="));
            assignment.push(value);
            args.push(assignment);
        }
    }
    args.push("--".into());
    args.extend(command.iter().map(OsString::from));
    args
}

/// Starts the timer `unit`, which runs `command` (a program and its arguments) at the times
/// `when` says, options of `systemd-run`. It gets the [`VARIABLES`] of this process. The timer is transient: systemd forgets it when the user's
/// session ends, and no unit file is written.
///
/// # Errors
///
/// The message of `systemd-run`, or why it can't be run.
pub(crate) async fn start_timer(
    unit: &str,
    when: &[String],
    command: &[&OsStr],
) -> Result<(), String> {
    let finished = async_process::Command::new("systemd-run")
        .args(timer_args(
            unit,
            when,
            |name| std::env::var_os(name),
            command,
        ))
        .output()
        .await
        .map_err(|error| error.to_string())?;
    if finished.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&finished.stderr).trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::{OsStr, OsString};

    use super::timer_args;

    #[test]
    fn every_timer_finds_the_settings_and_gets_its_command_as_written() {
        let args = timer_args(
            "sway-things-wallpaper",
            &["--on-calendar=hourly".to_owned()],
            |name| (name != "TZ").then(|| OsString::from(format!("/{name}"))),
            &["sway-things", "--device", "Dell $HOME 1"].map(OsStr::new),
        );
        assert_eq!(
            args,
            [
                "--user",
                "--quiet",
                "--collect",
                "--expand-environment=no",
                "--unit=sway-things-wallpaper",
                "--on-calendar=hourly",
                "--timer-property=AccuracySec=1s",
                "--setenv=SWAYSOCK=/SWAYSOCK",
                "--setenv=XDG_CONFIG_HOME=/XDG_CONFIG_HOME",
                "--setenv=XDG_STATE_HOME=/XDG_STATE_HOME",
                "--",
                "sway-things",
                "--device",
                "Dell $HOME 1",
            ]
        );
    }
}
