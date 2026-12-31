// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The laptop's lid with another display on: while the switch is on, closing the lid turns the
//! built-in panels off, and sway moves their workspaces to the other displays; opening it turns
//! on again the panels it turned off, and sway moves the workspaces back.
//!
//! `80-hooks.conf` binds the lid's switch ([`bindings`]): `bindswitch --locked --reload lid:on`
//! runs `sway-things hook lid closed`, `--locked lid:off` runs `hook lid open`. `--locked` lets
//! them run on the lock screen too; `--reload` runs the closed one again at a reload while the lid
//! is closed, as the reload switches the panel on again. With no other display on, the hook does
//! nothing, so logind's action stays the only one; logind ignores the lid by default while
//! another display is on (docked).
//!
//! The panels the hook turned off are noted in `$XDG_RUNTIME_DIR` for the sway session
//! ([`note`]): opening the lid turns on only those, so a panel switched off on purpose stays off,
//! and the Displays page shows a noted panel as off for the lid, keeping what is stored for it.
//! kanshi's profiles and `hook displays` run [`check`] after setting up the displays, which
//! applies the lid as it is (logind's `LidClosed`), so a display plugged in while the lid is
//! closed doesn't bring the panel back.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use crate::command::output::{Output as OutputCmd, OutputSelector};
use crate::command::{LidAction, SwayCmd};
use crate::ipc::{Client, IpcError};
use crate::outputs::profiles::Profiles;
use crate::session::Lock;
use crate::session::note::Note;
use crate::state::State;
use crate::sway_config::{Directive, SwayConfig};
use crate::sway_outputs::Outputs;

pub use crate::registry::lid::ENABLED;

/// The keys of the settings of the lid.
pub const KEYS: [&str; 1] = [ENABLED];

/// The note of the panels the hook turned off, in `$XDG_RUNTIME_DIR`.
const NOTE: &str = "sway-things-lid";
/// The lock held while the panels are turned off or on and noted.
const LOCK: &str = "sway-things-lid.lock";
/// How long a hook waits for the other one: longer than sway takes for the panels.
const TURN: Duration = Duration::from_secs(5);

/// Whether the switch is on in `state`.
pub fn is_on(state: &State) -> bool {
    state.get(ENABLED, None) == Some(&crate::registry::Value::Bool(true))
}

/// The lines that bind the lid's switch to the hook, for the generated file and for sway at once:
/// `bindswitch --locked --no-warn --reload lid:on exec sway-things hook lid closed` and
/// `bindswitch --locked --no-warn lid:off exec sway-things hook lid open`. sway tells switch
/// bindings apart by the switch, its state and `--locked`, so these replace each other only.
pub fn bindings() -> [SwayCmd; 2] {
    let bind = |reload: bool, state: &'static str, action: LidAction| {
        let mut command = SwayCmd::new("bindswitch")
            .keyword("--locked")
            .keyword("--no-warn");
        if reload {
            command = command.keyword("--reload");
        }
        command
            .keyword(state)
            .keyword("exec")
            .keyword("sway-things")
            .keyword("hook")
            .keyword("lid")
            .keyword(action.name())
    };
    [
        bind(true, "lid:on", LidAction::Closed),
        bind(false, "lid:off", LidAction::Open),
    ]
}

/// The commands that remove [`bindings`] from the running sway, for when the switch goes off.
pub fn unbindings() -> [SwayCmd; 2] {
    let unbind = |state: &'static str| {
        SwayCmd::new("unbindswitch")
            .keyword("--locked")
            .keyword(state)
            .runtime_only()
    };
    [unbind("lid:on"), unbind("lid:off")]
}

/// The lines of the user's config that bind the lid (`bindswitch lid:…`), not ours: while one
/// does, theirs wins over ours (sway prefers a binding without `--locked` while unlocked, and
/// one read later replaces one with the same flags), so the switch is locked and the hook does
/// nothing.
pub fn own_lines(config: &SwayConfig) -> Vec<&Directive> {
    config
        .directives
        .iter()
        .filter(|directive| directive.name.eq_ignore_ascii_case("bindswitch"))
        .filter(|directive| {
            directive
                .args
                .iter()
                .find(|arg| !arg.starts_with("--"))
                .is_some_and(|switch| switch.starts_with("lid:"))
        })
        .filter(|directive| !directive.args.iter().any(|arg| arg == "sway-things"))
        .collect()
}

/// The built-in panels to turn off for a closed lid among `outputs`: those that are on, while a
/// display that isn't built in is on too and doesn't show a panel's picture (a mirror the
/// profile of the combination in `profiles` starts). Nothing while no other display is on.
pub fn panels_to_turn_off(outputs: &Outputs, profiles: Option<&Profiles>) -> Vec<String> {
    let connected: Vec<&str> = outputs
        .iter()
        .filter(|output| output.is_connected())
        .map(crate::sway_outputs::Output::identifier)
        .collect();
    let profile = profiles.and_then(|profiles| profiles.of(&connected));
    let shows_panel = |identifier: &str| {
        profile.is_some_and(|profile| {
            profile.mirror_runs(identifier)
                && profile.outputs().any(|(target, setup)| {
                    target == identifier
                        && setup.mirror.as_ref().is_some_and(|mirror| {
                            outputs
                                .get(&mirror.of)
                                .is_some_and(crate::sway_outputs::Output::is_built_in)
                        })
                })
        })
    };
    let other_on = outputs
        .enabled()
        .any(|output| !output.is_built_in() && !shows_panel(output.identifier()));
    if !other_on {
        return Vec::new();
    }
    outputs
        .enabled()
        .filter(|output| output.is_built_in())
        .map(|output| output.name().to_owned())
        .collect()
}

/// The panels noted as turned off for the lid in the sway session `session` (its IPC socket).
pub fn noted(session: &str) -> Vec<String> {
    note_path().map_or_else(Vec::new, |path| noted_in(&path, session))
}

/// [`noted`] for the sway session of `$SWAYSOCK`, where the app runs.
pub fn noted_in_session() -> Vec<String> {
    std::env::var_os("SWAYSOCK")
        .filter(|socket| !socket.is_empty())
        .map_or_else(Vec::new, |socket| {
            noted(&std::path::Path::new(&socket).display().to_string())
        })
}

/// [`noted`] from the note at `path`.
fn noted_in(path: &Path, session: &str) -> Vec<String> {
    let mut panels = Note::new(path, session).lines().unwrap_or_default();
    panels.retain(|panel| !panel.is_empty());
    panels
}

/// Notes `panels` as turned off for the lid in `session` at `path`, or removes the note for
/// none.
fn note_in(path: &Path, session: &str, panels: &[String]) {
    let note = Note::new(path, session);
    let noted = if panels.is_empty() {
        note.remove()
    } else {
        note.write(panels)
    };
    #[allow(
        clippy::let_underscore_must_use,
        reason = "without the note, opening the lid turns nothing on, as after a new login; sway runs the hook with nobody to tell"
    )]
    let _ = noted;
}

/// Asks whether the lid is closed; `None` if that can't be told.
pub type AskLid = fn() -> Pin<Box<dyn Future<Output = Option<bool>>>>;

/// For where nobody can tell whether the lid is closed.
pub fn unknown() -> Pin<Box<dyn Future<Output = Option<bool>>>> {
    Box::pin(std::future::ready(None))
}

/// Holds back the other hook of the lid, as the lid can open while the panels of the closed one
/// turn off. Without a `note` there is nothing they could get wrong.
async fn turn(note: Option<&Path>) -> Option<Lock> {
    Lock::wait_for_in(note?.parent()?, LOCK, TURN).await
}

/// Where the note is: in `$XDG_RUNTIME_DIR`, which a new login empties.
pub(crate) fn note_path() -> Option<PathBuf> {
    Note::path_of(NOTE)
}

/// The session of `client`, as the note names it.
fn session_of(client: &Client) -> String {
    client.socket().display().to_string()
}

/// The lid closed: turns off the panels of [`panels_to_turn_off`] once the displays stand, and
/// notes them with those noted before in the note at `note` ([`note_path`]). Returns the panels
/// it turned off. None if the lid is open again by then, as `ask` says.
///
/// # Errors
///
/// The IPC errors of reading the outputs and of turning a panel off.
pub async fn closed(
    client: &mut Client,
    profiles: Option<&Profiles>,
    ask: AskLid,
    note: Option<&Path>,
) -> Result<Vec<String>, IpcError> {
    let outputs = Outputs::new(&settled(client).await?);
    // From the answer to the note: opening the lid either comes before it, or finds the note.
    let _turn = turn(note).await;
    if ask().await == Some(false) {
        return Ok(Vec::new());
    }
    let panels = panels_to_turn_off(&outputs, profiles);
    let session = session_of(client);
    let mut noted = note.map_or_else(Vec::new, |path| noted_in(path, &session));
    for panel in &panels {
        let Ok(selector) = OutputSelector::output(panel) else {
            continue;
        };
        client.run(&OutputCmd::new(selector).enable(false)).await?;
        if !noted.contains(panel) {
            noted.push(panel.clone());
        }
    }
    if let Some(path) = note {
        note_in(path, &session, &noted);
    }
    Ok(panels)
}

/// The lid opened (or the switch went off): turns on the panels noted at `note` as turned off
/// for the lid and removes the note. Returns the panels it turned on.
///
/// # Errors
///
/// The IPC error of turning a panel on; the note stays then, so the next try finds it.
pub async fn open(client: &mut Client, note: Option<&Path>) -> Result<Vec<String>, IpcError> {
    let _turn = turn(note).await;
    let session = session_of(client);
    let panels = note.map_or_else(Vec::new, |path| noted_in(path, &session));
    for panel in &panels {
        let Ok(selector) = OutputSelector::output(panel) else {
            continue;
        };
        client.run(&OutputCmd::new(selector).enable(true)).await?;
    }
    if let Some(path) = note {
        note_in(path, &session, &[]);
    }
    Ok(panels)
}

/// Applies the lid as it is, for a hook that just set up the displays (kanshi's profiles, `hook
/// displays`): closed (as `ask` says) while the switch is on in `state`,
/// it turns the panels off as [`closed`]; else it turns on those it turned off, as [`open`],
/// with the note at `note`. Nothing while the lid can't be told (`None`).
///
/// # Errors
///
/// Those of [`closed`] and [`open`].
pub async fn check(
    client: &mut Client,
    state: &State,
    profiles: Option<&Profiles>,
    ask: AskLid,
    note: Option<&Path>,
) -> Result<(), IpcError> {
    match ask().await {
        Some(true) if is_on(state) => closed(client, profiles, ask, note).await.map(drop),
        Some(_) => open(client, note).await.map(drop),
        None => Ok(()),
    }
}

/// The switch went `on` or off: binds the lid's switch in the running sway of `$SWAYSOCK` (or
/// takes the bindings away), so the change works without a reload, then applies the lid as it
/// is (as `ask` says): closed while on, the panels turn off at once
/// ([`closed`]); off, those turned off for the lid come back ([`open`]).
///
/// # Errors
///
/// The error of connecting, of binding, and those of [`closed`] and [`open`].
pub async fn sync(on: bool, ask: AskLid, profiles: Option<&Profiles>) -> Result<(), IpcError> {
    let mut client = Client::connect().await?;
    if on {
        for binding in bindings() {
            client.run(&binding).await?;
        }
        if ask().await == Some(true) {
            closed(&mut client, profiles, ask, note_path().as_deref()).await?;
        }
        return Ok(());
    }
    for unbinding in unbindings() {
        // sway refuses to take away a binding it doesn't have, as after a reload that read the
        // file without them: nothing is bound then, as wanted.
        crate::best_effort::repeated_later(client.run(&unbinding).await);
    }
    open(&mut client, note_path().as_deref()).await.map(drop)
}

/// The outputs once sway has reported the same names for a moment: closing the lid at the dock
/// can come with displays waking up.
async fn settled(client: &mut Client) -> Result<Vec<crate::ipc::types::Output>, IpcError> {
    let names = |found: &[crate::ipc::types::Output]| {
        let mut names: Vec<(String, bool)> = found
            .iter()
            .map(|output| (output.name.clone(), output.active))
            .collect();
        names.sort_unstable();
        names
    };
    let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut found = client.outputs().await?;
    let mut since = std::time::Instant::now();
    while std::time::Instant::now() < until
        && since.elapsed() < std::time::Duration::from_millis(500)
    {
        async_io::Timer::after(std::time::Duration::from_millis(100)).await;
        let again = client.outputs().await?;
        if names(&again) != names(&found) {
            since = std::time::Instant::now();
        }
        found = again;
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
