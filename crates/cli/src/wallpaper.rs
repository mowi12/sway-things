// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `hook wallpaper` and `wallpaper next`, which change the picture of a wallpaper collection,
//! and `wallpaper download`, which downloads the Sway Things wallpaper photos. What they do is
//! [`sway_things_core::wallpaper`]; this only connects it to the session and reports.

use std::io::{self, BufRead, IsTerminal};
use std::path::Path;

use sway_things_core::command::output::OutputSelector;
use sway_things_core::generate::Validate;
use sway_things_core::home;
use sway_things_core::i18n::{ntrf, tr, trf};
use sway_things_core::state::StateError;
use sway_things_core::wallpaper::{self, Moment, photos};
use sway_things_core::{msg, msg_plural};

use super::change::fail;
use super::displays::Displays;
use super::prompt::is_yes;
use super::spinner::Spinner;
use super::{Exit, Io, Session, Stream, WallpaperCommand, color_for, error_line};

/// `hook wallpaper`, run by the generated config when sway starts: the next picture of every
/// display's collection whose time has come, and their timers ([`wallpaper::login`]). Outside a
/// sway session there is nothing to do.
pub(super) async fn hook_wallpaper<V: Validate>(
    session: &mut Session<V>,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    let mut sessions = session.applier.sessions_mut();
    let mut cycle = sessions.wallpaper();
    if !cycle.in_session() {
        return Exit::Ok;
    }
    let program = wallpaper::has_timers().then(wallpaper::program);
    let failed = cycle.login(program.as_deref()).await;
    for error in &failed {
        io.error(error.text().translated());
    }
    if failed.is_empty() {
        Exit::Ok
    } else {
        Exit::Failure
    }
}

/// `wallpaper next`, for the display of `--device` (one named by its name is the one stored by
/// its identifier) or, without one, for the collection of every display. With `--due` (the
/// timer), only if its time has come; the timer of a display that no longer shows a collection,
/// or of a session that ended, is stopped.
pub(super) async fn wallpaper<V: Validate>(
    session: &mut Session<V>,
    command: &WallpaperCommand,
    displays: &Displays,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    if let Some(name) = command
        .device()
        .filter(|name| OutputSelector::output(name).is_err())
    {
        let error = StateError::InvalidDevice {
            device: name.to_owned(),
        };
        return fail(io, &error.into());
    }
    let device = displays.resolve(Some(wallpaper::COLLECTION), command.device());
    let device = device.as_deref();
    let WallpaperCommand::Next { due, .. } = command else {
        // `wallpaper download` needs no session and runs alone.
        return Exit::Failure;
    };
    let moment = if *due { Moment::Timer } else { Moment::Now };
    if !session.applier.in_session() {
        if moment == Moment::Timer {
            // The session the timer was started for has ended.
            wallpaper::unschedule(device).await;
            return Exit::Ok;
        }
        io.error(tr(msg!("not in a sway session")));
        return Exit::Failure;
    }
    let shown = wallpaper::shown_on(session.applier.state(), device);
    let next = session
        .applier
        .sessions_mut()
        .wallpaper()
        .next(device, moment)
        .await;
    match next {
        Ok(_) => Exit::Ok,
        Err(_) if moment == Moment::Timer && shown.is_none() => {
            // The display no longer shows a collection.
            wallpaper::unschedule(device).await;
            Exit::Ok
        }
        Err(error) => {
            io.error(error.text().translated());
            Exit::Failure
        }
    }
}

/// `wallpaper download`: the Sway Things wallpaper photos that aren't there yet, after asking
/// unless `yes`. Fails if a photo couldn't be downloaded; the others are kept.
pub(super) fn download(yes: bool, out: &mut Stream<'_>, err: &mut Stream<'_>) -> Exit {
    let index = match photos::Index::builtin() {
        Ok(index) => index,
        Err(error) => {
            writeln!(err, "{}", error_line(&error));
            return Exit::Failure;
        }
    };
    let Some(folder) = photos::folder() else {
        writeln!(
            err,
            "{}",
            error_line(&tr(msg!("neither XDG_DATA_HOME nor HOME is set")))
        );
        return Exit::Failure;
    };
    let shown_folder = home::tilde(&folder);
    let Some(curl) = photos::CURL.find() else {
        writeln!(
            err,
            "{}",
            error_line(&photos::Failure::NoCurl.text().translated())
        );
        return Exit::Failure;
    };
    let missing = photos::missing(&index, &folder);
    if missing.is_empty() {
        writeln!(
            out,
            "{}",
            ntrf(
                msg_plural!(
                    "The {count} photo is in {folder} already.",
                    "All {count} photos are in {folder} already."
                ),
                index.photos.len(),
                &[("count", &index.photos.len()), ("folder", &shown_folder)],
            )
        );
        return Exit::Ok;
    }
    if !yes {
        let megabytes = photos::megabytes(photos::bytes_of(&missing));
        if let Some(exit) = ask(missing.len(), megabytes, &shown_folder, err) {
            return exit;
        }
    }
    fetch(&index, &missing, &folder, &curl, &shown_folder, out, err)
}

/// Asks on the terminal whether to download `count` photos of `megabytes` to `folder`; the exit
/// if not.
fn ask(count: usize, megabytes: u64, folder: &str, err: &mut Stream<'_>) -> Option<Exit> {
    let terminal = io::stdin().is_terminal() && io::stderr().is_terminal();
    if !terminal {
        writeln!(
            err,
            "{}",
            error_line(&tr(msg!(
                "the photos are only downloaded after you agree in a terminal. Pass --yes to \
                 download them without asking."
            )))
        );
        return Some(Exit::Refused);
    }
    // TRANSLATORS: Asked before the wallpaper photos are downloaded. The answers that mean yes
    // are translated separately; English "y" and "yes" always work too.
    let question = ntrf(
        msg_plural!(
            "Download {count} photo, {megabytes} MB, from github.com to {folder}? [y/N] ",
            "Download {count} photos, {megabytes} MB, from github.com to {folder}? [y/N] "
        ),
        count,
        &[
            ("count", &count),
            ("megabytes", &megabytes),
            ("folder", &folder),
        ],
    );
    write!(err, "{question}");
    err.flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() || !is_yes(&line) {
        return Some(Exit::Refused);
    }
    None
}

/// Downloads `missing` of `index` to `folder` with `curl`, with a spinner, and reports.
fn fetch(
    index: &photos::Index,
    missing: &[&photos::Photo],
    folder: &Path,
    curl: &Path,
    shown_folder: &str,
    out: &mut Stream<'_>,
    err: &mut Stream<'_>,
) -> Exit {
    let spinner = Spinner::stderr(color_for(&io::stderr()));
    let mut downloaded = 0;
    let mut failed = 0;
    for (number, photo) in missing.iter().enumerate() {
        spinner.say(trf(
            // TRANSLATORS: Shown while a wallpaper photo is downloaded, e.g. "3/11 Lake".
            msg!("{number}/{count} {title}"),
            &[
                ("number", &(number + 1)),
                ("count", &missing.len()),
                ("title", &photo.title),
            ],
        ));
        match photos::download(index, photo, folder, curl) {
            Ok(()) => downloaded += 1,
            Err(failure) => {
                spinner.clear();
                failed += 1;
                // TRANSLATORS: A photo that couldn't be downloaded and why.
                let line = trf(
                    msg!("{title}: {reason}"),
                    &[
                        ("title", &photo.title),
                        ("reason", &failure.text().translated()),
                    ],
                );
                writeln!(err, "{}", error_line(&line));
                if failure == photos::Failure::NoCurl {
                    break;
                }
            }
        }
    }
    spinner.clear();
    if downloaded > 0 {
        writeln!(
            out,
            "{}",
            ntrf(
                msg_plural!(
                    "Downloaded {count} photo to {folder}.",
                    "Downloaded {count} photos to {folder}."
                ),
                downloaded,
                &[("count", &downloaded), ("folder", &shown_folder)],
            )
        );
    }
    if failed > 0 {
        writeln!(
            err,
            "{}",
            tr(msg!(
                "Run the command again to download the photos that are missing."
            ))
        );
        return Exit::Failure;
    }
    Exit::Ok
}
