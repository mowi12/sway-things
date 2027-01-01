// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The displays feature: what Sway Things sets up for the outputs beyond sway's lines. kanshi's
//! profiles per combination of displays ([`profiles`], [`kanshi`]), mirroring ([`mirror`]), the
//! placement of the workspaces ([`workspaces`]) and their keys ([`keys`]), the hooks kanshi and sway run ([`hooks`]), and
//! the guard that switches a display on when none is.
//!
//! The outputs as sway reports them are in [`crate::sway_outputs`].

mod declared;
pub mod hooks;
pub mod kanshi;
pub mod kanshi_config;
pub mod keys;
pub mod layout;
pub mod lid;
pub mod mirror;
pub mod modes;
pub mod names;
pub mod new_display;
pub(crate) mod place;
pub mod profiles;
mod session;

#[cfg(test)]
mod tests;
pub mod workspaces;

pub use session::{DisplaySync, DisplaysError, Session};

use crate::ipc::types::{Event, EventType};
use crate::ipc::{Client, Events, IpcError};
use crate::sway_outputs::{Displays, Outputs};

pub use crate::registry::output::{ENABLED, MODE, POSITION, SCALE, TRANSFORM};

/// The command the generated config runs at every start and reload of sway while Sway Things
/// stores anything for an output: `exec_always sway-things hook displays` ([`ensure_one_on`]).
pub(crate) fn guard_command() -> crate::command::SwayCmd {
    crate::command::hook(crate::command::Hook::Displays)
}

/// Switches an output on if none is on but one is connected, so an output stored as off never
/// leaves the user without a display: a laptop's panel, switched off at the dock, when sway
/// starts without the dock. The first connected output in sway's order is switched on, for this
/// session only; nothing is stored. Returns the name of the output switched on, or `None` if one
/// is on, comes on, or none comes.
///
/// While none is on, it waits until sway has reported no change of its outputs for
/// [`QUIET`]: at a login at the dock, sway reports the panel (off) before the dock's monitors,
/// which come a few seconds later, and switching the panel on meanwhile would undo what the user
/// stored. While sway reports no output at all, it waits for at most [`WAIT_FOR_OUTPUTS`]; while
/// sway keeps reporting changes, it switches one on after that time anyway. It ends with sway.
///
/// # Errors
///
/// The errors of [`Client::subscribe`], [`Client::outputs`] and [`Client::run`].
pub(crate) async fn ensure_one_on(client: &mut Client) -> Result<Option<String>, IpcError> {
    // First the subscription, so an output that comes meanwhile isn't missed.
    let events = client.subscribe(&[EventType::Output]).await?;
    // One wait for the next event across the loop: a wait given up halfway through reading an
    // event would leave the rest of it in the stream.
    let mut next = Box::pin(next_output_event(events));
    let started = std::time::Instant::now();
    let mut quiet = false;
    loop {
        let outputs = Outputs::new(&client.outputs().await?);
        if outputs.enabled().next().is_some() {
            return Ok(None);
        }
        let usable = outputs
            .iter()
            .filter(|output| output.is_connected())
            .find_map(|output| {
                let selector =
                    crate::command::output::OutputSelector::output(output.name()).ok()?;
                Some((output.name().to_owned(), selector))
            });
        let Some((name, selector)) = usable else {
            // Nothing connected (any more): the outputs that come must settle again.
            quiet = false;
            let Some(left) = WAIT_FOR_OUTPUTS.checked_sub(started.elapsed()) else {
                return Ok(None);
            };
            match wait_for(&mut next, left).await? {
                Some(events) => next = Box::pin(next_output_event(events)),
                // sway is gone, or no output came at all.
                None => return Ok(None),
            }
            continue;
        };
        // sway reports changes all the time: it has had enough time to settle.
        if quiet || started.elapsed() >= WAIT_FOR_OUTPUTS {
            client
                .run(&crate::command::output::Output::new(selector).enable(true))
                .await?;
            return Ok(Some(name));
        }
        // Wait for sway to settle: a quiet moment without changes of its outputs.
        let timer = async {
            async_io::Timer::after(QUIET).await;
            Waited::Quiet
        };
        let event = async { Waited::Changed((&mut next).await) };
        match futures_lite::future::or(event, timer).await {
            Waited::Quiet => quiet = true,
            Waited::Changed((_, Ok(false))) => return Ok(None),
            Waited::Changed((_, Err(error))) => return Err(error),
            Waited::Changed((events, Ok(true))) => next = Box::pin(next_output_event(events)),
        }
    }
}

/// The next `output` event of `events`, then `events` again: `Ok(false)` when sway is gone.
async fn next_output_event(mut events: Events) -> (Events, Result<bool, IpcError>) {
    loop {
        let result = match events.next().await {
            None => Ok(false),
            Some(Ok(Event::Output(_))) => Ok(true),
            Some(Ok(_) | Err(IpcError::InvalidReply { .. })) => continue,
            Some(Err(error)) => Err(error),
        };
        return (events, result);
    }
}

/// Waits for `next` for at most `wait`: the events back after an `output` event, `None` when
/// sway is gone or the time is up.
async fn wait_for(
    next: &mut std::pin::Pin<
        Box<impl std::future::Future<Output = (Events, Result<bool, IpcError>)>>,
    >,
    wait: std::time::Duration,
) -> Result<Option<Events>, IpcError> {
    let timer = async {
        async_io::Timer::after(wait).await;
        Waited::Quiet
    };
    let event = async { Waited::Changed(next.await) };
    match futures_lite::future::or(event, timer).await {
        Waited::Quiet | Waited::Changed((_, Ok(false))) => Ok(None),
        Waited::Changed((_, Err(error))) => Err(error),
        Waited::Changed((events, Ok(true))) => Ok(Some(events)),
    }
}

/// How waiting for sway's outputs to settle ended.
enum Waited {
    /// sway reported something: the events back and whether it was a change of its outputs.
    Changed((Events, Result<bool, IpcError>)),
    /// Nothing changed for the time waited.
    Quiet,
}

/// How long [`ensure_one_on`] waits for sway to report an output at all.
pub const WAIT_FOR_OUTPUTS: std::time::Duration = std::time::Duration::from_secs(60);
/// How long sway's outputs must stay unchanged before [`ensure_one_on`] switches one on.
pub const QUIET: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether kanshi runs for this session: a process named `kanshi` of the same user, on the same
/// Wayland display as this one (`XDG_RUNTIME_DIR` and `WAYLAND_DISPLAY` in its environment), or
/// any kanshi of the user when this process has no Wayland display (the command line on a
/// TTY). Reads `/proc`; nothing is run and nothing is written.
pub fn kanshi_runs() -> bool {
    !session_processes("kanshi").is_empty()
}

/// Whether a kanshi of this session runs as a unit of its own (a systemd user service, say):
/// its control group is named after it. One that sway started stands in the group of the
/// session. Reads `/proc`; nothing is run.
pub fn kanshi_runs_as_unit() -> bool {
    session_processes("kanshi").iter().any(|process| {
        std::fs::read_to_string(process.join("cgroup")).is_ok_and(|groups| {
            groups
                .lines()
                .filter_map(|line| line.rsplit('/').next())
                .any(|unit| unit.contains("kanshi"))
        })
    })
}

/// The processes named `name` of this user in this session (the same `XDG_RUNTIME_DIR` and
/// `WAYLAND_DISPLAY` in their environment, as far as this process has them): their `/proc`
/// directories. Reads `/proc`; nothing is run.
pub(crate) fn session_processes(name: &str) -> Vec<std::path::PathBuf> {
    session_processes_where(|process| {
        std::fs::read_to_string(process.join("comm")).is_ok_and(|comm| comm.trim_end() == name)
    })
}

/// The processes of this user in this session for which `matches` holds, given their `/proc`
/// directory: their `/proc` directories. Reads `/proc`; nothing is run.
///
/// # Blocking
///
/// Reads `/proc`.
pub(crate) fn session_processes_where(
    matches: impl Fn(&std::path::Path) -> bool,
) -> Vec<std::path::PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let Ok(me) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return Vec::new();
    };
    let ours = ["XDG_RUNTIME_DIR", "WAYLAND_DISPLAY"].map(|variable| {
        std::env::var_os(variable).map(|value| {
            let mut entry = std::ffi::OsString::from(format!("{variable}="));
            entry.push(value);
            entry.into_encoded_bytes()
        })
    });
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    processes
        .filter_map(Result::ok)
        .filter(|process| {
            let path = process.path();
            let mine = process.metadata().is_ok_and(|meta| meta.uid() == me);
            mine && matches(&path)
                && std::fs::read(path.join("environ")).is_ok_and(|environ| {
                    ours.iter().flatten().all(|entry| {
                        environ
                            .split(|byte| *byte == 0)
                            .any(|variable| variable == entry.as_slice())
                    })
                })
        })
        .map(|process| process.path())
        .collect()
}

/// Who sets up the displays: kanshi if it is installed and its config includes ours (or there is none, so it is
/// created with the include), else sway. `status` is the user's sway config, which may start
/// kanshi itself; `locations` are our files in it. Reads files; nothing is run.
pub fn detect_displays(
    status: &crate::include::IncludeStatus,
    locations: &crate::paths::Locations,
) -> Displays {
    use self::kanshi;
    let Some(files) = kanshi::KanshiFiles::from_env() else {
        return Displays::Sway;
    };
    if !kanshi::installed() || files.inclusion() == kanshi::Inclusion::Missing {
        return Displays::Sway;
    }
    // Started by the user's sway config, or running from elsewhere (a systemd unit, say):
    // one kanshi is enough. A kanshi our own `exec kanshi` started keeps being started,
    // until one runs as a unit of its own: that one was set up since, and ours would be a
    // second one beside it.
    let ours_starts = std::fs::read_to_string(locations.path(crate::registry::ConfigFile::Output))
        .is_ok_and(|text| text.lines().any(|line| line.trim() == "exec kanshi"));
    Displays::Kanshi {
        start: !kanshi::started_by(status.config(), locations.directory())
            && !kanshi_runs_as_unit()
            && (ours_starts || !kanshi_runs()),
    }
}
