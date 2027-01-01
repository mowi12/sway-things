// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The processes Sway Things starts for the session (the clipboard history's watcher, a
//! recorder, the night light), found in `/proc` again.
//!
//! A process counts only if it belongs to this sway session: the same `XDG_RUNTIME_DIR` and
//! `WAYLAND_DISPLAY` in its environment. A caller without either (a TTY, ssh) finds nothing, so
//! it can never end the watcher or the recorder of another session.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A process of this session, found in `/proc`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its process number.
    pub pid: u32,
    /// Its arguments, without the program, byte for byte.
    pub args: Vec<OsString>,
    /// The value of the marker looked for, if it has it.
    pub marker: Option<String>,
}

/// The session this process belongs to: `XDG_RUNTIME_DIR` and `WAYLAND_DISPLAY`, as entries of
/// an environment; `None` without either.
pub(crate) fn session() -> Option<[Vec<u8>; 2]> {
    let entry = |variable: &str| {
        let value = std::env::var_os(variable).filter(|value| !value.is_empty())?;
        let mut entry = OsString::from(format!("{variable}="));
        entry.push(value);
        Some(entry.into_vec())
    };
    Some([entry("XDG_RUNTIME_DIR")?, entry("WAYLAND_DISPLAY")?])
}

/// The processes named `name` of this user in this session, each with the value of `marker`
/// in its environment if it has it. Nothing without a session ([`session`]). Reads `/proc`;
/// nothing is run.
pub fn find(name: &str, marker: &str) -> Vec<Found> {
    find_in(session(), name, marker)
}

/// The processes of this user in this session named one of `names`, each with its name, as
/// [`find`] finds them, in one pass over `/proc`.
pub fn find_any(names: &[&str], marker: &str) -> Vec<(String, Found)> {
    scan(session(), names, marker)
}

/// [`find`] for the session `session` (the two entries of the environment that make it); nothing
/// for `None`, never every session.
pub(crate) fn find_in(session: Option<[Vec<u8>; 2]>, name: &str, marker: &str) -> Vec<Found> {
    scan(session, &[name], marker)
        .into_iter()
        .map(|(_, found)| found)
        .collect()
}

/// The processes of `session` named one of `names`, with their names.
fn scan(session: Option<[Vec<u8>; 2]>, names: &[&str], marker: &str) -> Vec<(String, Found)> {
    use std::os::unix::fs::MetadataExt as _;
    let Some(session) = session else {
        return Vec::new();
    };
    let Ok(me) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return Vec::new();
    };
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let prefix = format!("{marker}=");
    processes
        .filter_map(Result::ok)
        .filter_map(|process| {
            let pid: u32 = process.file_name().to_str()?.parse().ok()?;
            let path = process.path();
            if process.metadata().ok()?.uid() != me {
                return None;
            }
            let comm = std::fs::read_to_string(path.join("comm")).ok()?;
            let name = comm.trim_end();
            if !names.contains(&name) {
                return None;
            }
            let name = name.to_owned();
            let environ = std::fs::read(path.join("environ")).ok()?;
            let mut entries = environ.split(|byte| *byte == 0);
            if !session
                .iter()
                .all(|wanted| entries.clone().any(|entry| entry == wanted.as_slice()))
            {
                return None;
            }
            let marker = entries
                .find_map(|entry| entry.strip_prefix(prefix.as_bytes()))
                .map(|value| String::from_utf8_lossy(value).into_owned());
            let cmdline = std::fs::read(path.join("cmdline")).ok()?;
            let args = cmdline
                .split(|byte| *byte == 0)
                .skip(1)
                .filter(|arg| !arg.is_empty())
                .map(|arg| OsString::from_vec(arg.to_vec()))
                .collect();
            Some((name, Found { pid, args, marker }))
        })
        .collect()
}

/// The process of this user with `entry` (`NAME=value`) in its environment, and its name. A
/// program inherits the entry from what started it, so this finds what a start began.
///
/// # Blocking
///
/// Reads `/proc`.
pub(crate) fn with_entry(entry: &str) -> Option<(u32, String)> {
    use std::os::unix::fs::MetadataExt as _;
    let me = std::fs::metadata("/proc/self").ok()?.uid();
    let processes = std::fs::read_dir("/proc").ok()?;
    processes.filter_map(Result::ok).find_map(|process| {
        let pid: u32 = process.file_name().to_str()?.parse().ok()?;
        if process.metadata().ok()?.uid() != me {
            return None;
        }
        let environ = std::fs::read(process.path().join("environ")).ok()?;
        if !environ
            .split(|byte| *byte == 0)
            .any(|have| have == entry.as_bytes())
        {
            return None;
        }
        let name = std::fs::read_to_string(process.path().join("comm")).ok()?;
        Some((pid, name.trim_end().to_owned()))
    })
}

/// The processes of [`find`] that have `marker`: those Sway Things started.
pub fn marked(name: &str, marker: &str) -> Vec<Found> {
    find(name, marker)
        .into_iter()
        .filter(|process| process.marker.is_some())
        .collect()
}

/// Sends `signal` (`TERM`, `INT`) to the processes `pids` with `kill`. A process that ended
/// meanwhile gets nothing, which is what was asked for.
///
/// # Blocking
///
/// Waits for `kill`.
pub fn signal(pids: &[u32], signal: &str) {
    if pids.is_empty() {
        return;
    }
    #[allow(
        clippy::let_underscore_must_use,
        reason = "kill fails only for a process that ended already, or when it can't run, and then \
                  there is nothing else to end it with"
    )]
    let _ = Command::new("kill")
        .args(["-s", signal])
        .args(pids.iter().map(ToString::to_string))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Whether the process `pid` still runs. One that ended stays in `/proc` until its parent asks
/// for its result, which in a container without an init process may be never: it doesn't count.
pub fn runs(pid: u32) -> bool {
    let Ok(stat) = std::fs::read(format!("/proc/{pid}/stat")) else {
        return false;
    };
    // `pid (name) state …`, where the name may have brackets itself.
    let state = stat
        .iter()
        .rposition(|byte| *byte == b')')
        .and_then(|end| stat.get(end + 2));
    !matches!(state, Some(b'Z' | b'X'))
}

/// Ends the processes `pids` and waits up to three seconds for them, then kills those left.
///
/// # Blocking
///
/// Waits up to three seconds for the processes to end.
pub fn end(pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    signal(pids, "TERM");
    let start = Instant::now();
    while pids.iter().any(|pid| runs(*pid)) && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let left: Vec<u32> = pids.iter().copied().filter(|pid| runs(*pid)).collect();
    signal(&left, "KILL");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_ended_but_wasnt_waited_for_doesnt_run() {
        assert!(runs(std::process::id()));
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        assert!(runs(child.id()));
        // Nobody asks for its result before `wait`.
        end(&[child.id()]);
        assert!(std::path::Path::new(&format!("/proc/{}", child.id())).exists());
        assert!(!runs(child.id()));
        child.wait().unwrap();
        assert!(!runs(child.id()));
    }
}
