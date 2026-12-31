// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `history`, `export` and `import`: the snapshots of the settings files and their restore, and
//! the settings as one file.
//!
//! A restore and an import print what they change, then replace the settings as a whole: in a
//! session behind the safety net (kept with the terminal's countdown, or at once with `--yes`),
//! without one at once. A kept one is saved, which first takes a snapshot of the files it
//! replaces, so it can be undone from the history.

use std::path::Path;
use std::time::SystemTime;

use serde_json::{Value as Json, json};
use sway_things_core::apply::Tried;
use sway_things_core::generate::Validate;
use sway_things_core::i18n::{ntrf, tr, trf};
use sway_things_core::include::WriteAccess;
use sway_things_core::registry::Value;
use sway_things_core::state::{ChangedKey, Difference, State, local_time};
use sway_things_core::{msg, msg_plural};

use super::change::{fail, persist, write_access};
use super::{Exit, Io, Prompt, Session, after_change, output};

/// `history`: the snapshots, newest first, each with how many settings differ from now.
pub(super) fn list<V: Validate>(session: &Session<V>, json: bool, io: &mut Io<'_, '_, '_>) -> Exit {
    let state = session.applier.state();
    let snapshots = match state.snapshots() {
        Ok(snapshots) => snapshots,
        Err(error) => return fail(io, &error.into()),
    };
    let mut entries = Vec::new();
    for snapshot in &snapshots {
        // A snapshot that can't be read or loaded is listed without its differences.
        let differences = state.differences(snapshot.id()).ok();
        entries.push((snapshot, differences));
    }
    if json {
        let list: Vec<Json> = entries
            .iter()
            .map(|(snapshot, differences)| {
                json!({
                    "id": snapshot.id(),
                    "taken_at": local_time(snapshot.taken_at()),
                    "differences": differences.as_ref().map(|differences| {
                        differences.iter().map(difference_json).collect::<Vec<_>>()
                    }),
                })
            })
            .collect();
        io.out(Json::Array(list));
        return Exit::Ok;
    }
    if entries.is_empty() {
        io.note(tr(msg!(
            "The history is empty. A snapshot is taken each time the settings are saved."
        )));
    }
    for (snapshot, differences) in entries {
        let summary = match differences {
            None => tr(msg!("can't be read")).to_owned(),
            Some(differences) if differences.is_empty() => tr(msg!("same as now")).to_owned(),
            Some(differences) => ntrf(
                msg_plural!("{count} setting differs", "{count} settings differ"),
                differences.len(),
                &[("count", &differences.len())],
            ),
        };
        io.out(format_args!(
            "{}  {}  {summary}",
            snapshot.id(),
            local_time(snapshot.taken_at())
        ));
    }
    Exit::Ok
}

fn difference_json(difference: &Difference) -> Json {
    json!({
        "key": difference.key.key,
        "device": difference.key.device,
        "now": difference.now.as_ref().map(crate::output::value),
        "then": difference.then.as_ref().map(crate::output::value),
    })
}

/// `export`: the settings as one file, to `file` or to stdout.
pub(super) fn export<V: Validate>(
    session: &Session<V>,
    file: Option<&Path>,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    let state = session.applier.state();
    let exported = local_time(SystemTime::now());
    match file {
        None => {
            io.out(state.export(&exported).trim_end());
            Exit::Ok
        }
        // The file the user named: rule 1 lets Sway Things write it.
        Some(file) => match state.export_to(file, &exported) {
            Ok(()) => {
                io.note(trf(
                    msg!("Exported the settings to {file}."),
                    &[("file", &file.display())],
                ));
                Exit::Ok
            }
            Err(error) => {
                io.error(format_args!("{}: {error}", file.display()));
                Exit::Failure
            }
        },
    }
}

/// What replaces the settings: a snapshot or a file.
pub(super) enum Source<'a> {
    /// `history restore <id>`.
    Snapshot(&'a str),
    /// `import <file>`.
    File(&'a Path),
}

/// `history restore` and `import`: prints what changes, then replaces the settings and keeps
/// them, after asking in a session unless `yes`.
pub(super) async fn replace<V: Validate>(
    session: &mut Session<V>,
    source: Source<'_>,
    yes: bool,
    prompt: &mut impl Prompt,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    let Some(access) = write_access(session, io) else {
        return Exit::ReadOnly;
    };
    let text = match &source {
        Source::Snapshot(_) => None,
        Source::File(file) => match sway_things_core::state::read_text(file) {
            Ok(text) => Some(text),
            Err(error) => {
                io.error(format_args!("{}: {error}", file.display()));
                return Exit::Failure;
            }
        },
    };
    // What it would change, worked out on a copy.
    let mut preview = session.applier.state().clone();
    let before = preview.clone();
    let (keys, ignored) = match (&source, &text) {
        (Source::Snapshot(id), _) => match preview.restore(id) {
            Ok(changes) => (changes.keys, Vec::new()),
            Err(error) => return fail(io, &error.into()),
        },
        (Source::File(_), Some(text)) => match preview.import(text) {
            Ok(imported) => (imported.changes.keys, imported.ignored),
            Err(error) => return fail(io, &error.into()),
        },
        (Source::File(_), None) => return Exit::Failure,
    };
    for ignored in &ignored {
        io.warn(trf(
            msg!("left out: {problem}"),
            &[("problem", &ignored.translated())],
        ));
    }
    if keys.is_empty() && !preview.brings_bar_items() {
        io.note(tr(msg!("Nothing changes.")));
        return Exit::Ok;
    }
    list_changes(&keys, &before, &preview, io);
    if preview.brings_bar_items() {
        io.note(tr(msg!("The options of the bar's items change too.")));
    }
    let in_session = session.applier.in_session();
    if in_session && !yes && !prompt.is_interactive() {
        io.error(tr(msg!(
            "the change of the settings can lock you out, so it is only made after you keep it in \
             a terminal. Pass --yes to make it without asking."
        )));
        return Exit::Refused;
    }
    if in_session && !yes {
        prompt.prepare();
    }
    let tried = match &source {
        Source::Snapshot(id) => session.applier.try_restore(id).await,
        Source::File(_) => match &text {
            Some(text) => session
                .applier
                .try_import(text)
                .await
                .map(|(tried, _)| tried),
            None => return Exit::Failure,
        },
    };
    let exit = match tried {
        Err(error) => return fail(io, &error),
        Ok(Tried::Waits(trial)) if yes => {
            drop(trial);
            keep(session, &access, io)
        }
        Ok(Tried::Waits(trial)) => {
            io.note(tr(msg!(
                "The settings are replaced. They are reverted unless you keep them."
            )));
            if crate::change::is_kept(session, prompt, trial.countdown).await {
                keep(session, &access, io)
            } else {
                return revert(session, io).await;
            }
        }
        Ok(Tried::Stored(_) | Tried::Unchanged) => Exit::Ok,
    };
    if exit != Exit::Ok {
        return exit;
    }
    let exit = persist(session, false, &access, io).await;
    let changed: Vec<&str> = keys.iter().map(|key| key.key).collect();
    after_change(session, &changed, exit, io).await
}

/// Prints what the changes `keys` turn from `before` into `preview`, first those that bring
/// commands.
fn list_changes(keys: &[ChangedKey], before: &State, preview: &State, io: &mut Io<'_, '_, '_>) {
    let (commands, others): (Vec<_>, Vec<_>) =
        keys.iter().partition(|key| preview.brings_commands(key));
    if !commands.is_empty() {
        io.note(tr(msg!("These run commands:")));
    }
    for (index, key) in commands.iter().chain(&others).enumerate() {
        if index == commands.len() && index > 0 {
            io.note(tr(msg!("The other changes:")));
        }
        let device = key.device.as_deref();
        io.note(format_args!(
            "  {}: {} → {}",
            output::name(key.key, device),
            shown(before.get(key.key, device)),
            shown(preview.get(key.key, device)),
        ));
    }
}

/// Keeps the restore or import that waits.
fn keep<V: Validate>(
    session: &mut Session<V>,
    access: &WriteAccess,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    match session.applier.keep(access) {
        Ok(_) => Exit::Ok,
        Err(error) => fail(io, &error),
    }
}

/// Reverts the restore or import that waits.
async fn revert<V: Validate>(session: &mut Session<V>, io: &mut Io<'_, '_, '_>) -> Exit {
    match session.applier.revert().await {
        Ok(_) => {
            io.note(tr(msg!("Reverted the settings.")));
            Exit::Refused
        }
        Err(error) => {
            io.error(trf(
                msg!("{error}. The old settings come back when sway reloads its config."),
                &[("error", &error.text().translated())],
            ));
            Exit::Failure
        }
    }
}

/// A value as the list of changes shows it.
fn shown(value: Option<&Value>) -> String {
    value.map_or_else(
        // TRANSLATORS: In the list of what a restore or an import changes: no value is stored.
        || tr(msg!("not set")).to_owned(),
        Value::shown,
    )
}
