// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hooks generated config runs: `gsettings`, `wallpaper` and `waybar` in the session,
//! `displays`, `workspaces`, `mirror` and `new-display` through
//! [`sway_things_core::outputs::hooks`], `clipboard` through
//! [`sway_things_core::capture::clipboard`], `launch` and `autostart` through
//! [`sway_things_core::apps`], which need neither the settings nor sway, `timezone` through
//! [`sway_things_core::region::geo`], and the hooks of the notification daemon through
//! [`notify::run_notification_hook`].

use crate::Stream;

use sway_things_core::apps;
use sway_things_core::bar::{self, process};
use sway_things_core::capture::clipboard::{self, Synced};
use sway_things_core::capture::{self as capture, HISTORY, Settings};
use sway_things_core::generate::Validate;
use sway_things_core::i18n::{Text, trf};
use sway_things_core::ipc::Client;
use sway_things_core::msg;
use sway_things_core::outputs::hooks::{self, HookEnv};
use sway_things_core::paths::Paths;
use sway_things_core::region::geo::{self, Detected};
use sway_things_core::region::{Bus as RegionBus, Timedate};
use sway_things_core::registry::region::AUTOMATIC_TIMEZONE;
use sway_things_core::registry::{Registry, Value};
use sway_things_core::state::State;

use super::{Exit, Hook, Io, Session, fail_with, notify};

/// `hook displays`: switches a display on if none is on ([`hooks::displays`]). Quiet when there
/// is nothing to do; it says on stderr which display it switched on, for sway's log.
pub(super) async fn hook_displays(
    client: &mut Client,
    env: &HookEnv,
    err: &mut Stream<'_>,
) -> Exit {
    let mut problems = Vec::new();
    let switched = hooks::displays(client, env, &mut problems).await;
    for problem in &problems {
        writeln!(err, "{}", super::error_line(&problem.translated()));
    }
    match switched {
        Ok(Some(name)) => {
            writeln!(
                err,
                "{}",
                trf(
                    // TRANSLATORS: `sway-things hook displays` switched on a display because no
                    // other one was on.
                    msg!("No display was on, so {display} was switched on."),
                    &[("display", &name)]
                )
            );
            Exit::Ok
        }
        Ok(None) => Exit::Ok,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// `hook new-display`: asks about a display plugged in to a combination set up here and
/// remembers the answer ([`hooks::new_display`]). Without an answer, nothing changes: the display
/// extends the desktop. Why it didn't ask goes to stderr, for kanshi's log.
async fn hook_new_display(client: &mut Client, env: &HookEnv, err: &mut Stream<'_>) -> Exit {
    match hooks::new_display(client, env).await {
        Ok(hooks::NewDisplay::Nothing | hooks::NewDisplay::Remembered) => Exit::Ok,
        Ok(hooks::NewDisplay::RememberedWith(problem)) => {
            writeln!(err, "{}", super::error_line(&problem.translated()));
            Exit::Ok
        }
        Ok(hooks::NewDisplay::NotAsked(text)) => {
            writeln!(err, "{}", text.translated());
            Exit::Ok
        }
        Ok(hooks::NewDisplay::NotRemembered) => Exit::Failure,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// `hook launch <ID>`: starts the installed app `id` as its desktop entry says, and returns at
/// once.
async fn hook_launch(id: &str, err: &mut Stream<'_>) -> Exit {
    let Some(dirs) = sway_things_core::paths::Dirs::from_env() else {
        return fail_with(err, &Text::from(msg!("HOME isn't set")));
    };
    match apps::launch::launch(&dirs, id).await {
        Ok(()) => Exit::Ok,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// `hook autostart`: starts the XDG autostart entries through the systemd user session.
async fn hook_autostart(err: &mut Stream<'_>) -> Exit {
    match apps::autostart::start_with_systemd().await {
        Ok(()) => Exit::Ok,
        Err(error) => {
            writeln!(err, "{}", super::error_line(&error));
            Exit::Failure
        }
    }
}

/// A hook of the apps (`launch`, `autostart`), which runs the same for the user and in a
/// session; `None` for the other hooks.
async fn run_app_hook(hook: &Hook, err: &mut Stream<'_>) -> Option<Exit> {
    match hook {
        Hook::Launch { id } => Some(hook_launch(id, err).await),
        Hook::Autostart => Some(hook_autostart(err).await),
        Hook::Gsettings
        | Hook::Displays
        | Hook::Workspaces
        | Hook::Mirror
        | Hook::NewDisplay
        | Hook::Clipboard
        | Hook::NightLight
        | Hook::Timezone
        | Hook::Wallpaper
        | Hook::NotificationClick { .. }
        | Hook::NotificationDaemon
        | Hook::Quick { .. }
        | Hook::Waybar => None,
    }
}

/// A hook that needs nothing loaded ([`Needs::Nothing`](sway_things_core::command::Needs::Nothing)), for the user
/// who runs `sway-things`: the apps' hooks, the clipboard history's watcher, the automatic time
/// zone and the notification daemon's hooks, each reading what it needs itself.
pub(super) async fn run_without_session(
    hook: &Hook,
    out: &mut Stream<'_>,
    err: &mut Stream<'_>,
) -> Exit {
    if let Some(exit) = run_app_hook(hook, err).await {
        return exit;
    }
    match hook {
        Hook::Clipboard => hook_clipboard(read_history, err),
        Hook::Timezone => hook_timezone(err).await,
        Hook::NotificationClick { .. } | Hook::NotificationDaemon | Hook::Quick { .. } => {
            super::notify::notification_hook_for_user(hook, out, err).await
        }
        Hook::Launch { .. }
        | Hook::Autostart
        | Hook::Gsettings
        | Hook::Displays
        | Hook::Workspaces
        | Hook::Mirror
        | Hook::NewDisplay
        | Hook::Wallpaper
        | Hook::NightLight
        | Hook::Waybar => Exit::Ok,
    }
}

/// A hook of the displays ([`Needs::Client`](sway_things_core::command::Needs::Client)) for the user who runs
/// `sway-things`: with their settings files and the session of `$SWAYSOCK` or, for a hook kanshi
/// runs, sway's newest socket ([`hooks::connect`]).
pub(super) async fn hook_for_user(hook: &Hook, err: &mut Stream<'_>) -> Exit {
    let mut client = match hooks::connect().await {
        Ok(client) => client,
        Err(error) => return fail_with(err, &error.text()),
    };
    run_display_hook(hook, &mut client, &HookEnv::from_env(), err).await
}

/// A hook of the displays (`displays`, `workspaces`, `mirror`, `new-display`) on `client` with
/// the files of `env`, as [`hooks`] runs it.
pub(super) async fn run_display_hook(
    hook: &Hook,
    client: &mut Client,
    env: &HookEnv,
    err: &mut Stream<'_>,
) -> Exit {
    let mut problems = Vec::new();
    let done = match hook {
        Hook::Displays => return hook_displays(client, env, err).await,
        Hook::NewDisplay => return hook_new_display(client, env, err).await,
        Hook::Workspaces => hooks::workspaces(client, env, &mut problems).await,
        Hook::Mirror => hooks::mirror(client, env, &mut problems).await,
        Hook::Gsettings
        | Hook::Wallpaper
        | Hook::Clipboard
        | Hook::NightLight
        | Hook::Timezone
        | Hook::Launch { .. }
        | Hook::Autostart
        | Hook::NotificationClick { .. }
        | Hook::NotificationDaemon
        | Hook::Quick { .. }
        | Hook::Waybar => {
            return Exit::Ok;
        }
    };
    // For sway's and kanshi's log.
    for problem in &problems {
        writeln!(err, "{}", super::error_line(&problem.translated()));
    }
    match done {
        Ok(_) => Exit::Ok,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// A hook in a session that runs already (as the tests do; for the user, `run_for_user` runs
/// them without loading the settings).
pub(super) async fn run_hook<V: Validate>(
    hook: &Hook,
    session: &mut Session<V>,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    match hook {
        Hook::Gsettings => return hook_gsettings(session, io),
        Hook::Wallpaper => return super::wallpaper::hook_wallpaper(session, io).await,
        // Asks the user through the notification server, or polkit for the password: only for
        // the user's session.
        Hook::NewDisplay | Hook::Timezone => return Exit::Ok,
        Hook::NotificationClick { .. } | Hook::NotificationDaemon | Hook::Quick { .. } => {
            let client = session.applier.client();
            return notify::run_notification_hook(hook, client, io.out, io.err).await;
        }
        Hook::NightLight => return super::light::hook_night_light(session, io),
        Hook::Waybar => return hook_waybar(session, io).await,
        Hook::Clipboard => {
            let state = session.applier.state();
            let history = (
                capture::is_on(state, HISTORY),
                Settings::of(state).max_entries,
            );
            return hook_clipboard(|| history, io.err);
        }
        Hook::Displays
        | Hook::Workspaces
        | Hook::Mirror
        | Hook::Launch { .. }
        | Hook::Autostart => {}
    }
    if let Some(exit) = run_app_hook(hook, io.err).await {
        return exit;
    }
    let env = HookEnv {
        paths: Some(session.applier.state().paths().clone()),
        kanshi: session
            .applier
            .sessions()
            .displays()
            .kanshi_files()
            .cloned(),
    };
    match session.applier.client() {
        Some(client) => run_display_hook(hook, client, &env, io.err).await,
        None => Exit::Ok,
    }
}

/// `hook timezone`: while the automatic time zone is on, sets the zone geoclue's location gives
/// if the system has another ([`geo::detect`]). Quiet when nothing changes; it says on stderr
/// which zone it set, or why it set none and the command that would, for sway's log.
pub(super) async fn hook_timezone(err: &mut Stream<'_>) -> Exit {
    let on = Paths::from_env().is_ok_and(|paths| {
        State::load(Registry::builtin(), paths).get(AUTOMATIC_TIMEZONE, None)
            == Some(&Value::Bool(true))
    });
    if !on {
        return Exit::Ok;
    }
    let timedate = match Timedate::connect(&RegionBus::System).await {
        Ok(timedate) => timedate,
        Err(error) => return fail_with(err, &error.text()),
    };
    match geo::detect(&RegionBus::System, &timedate).await {
        Ok(Detected::Same(_)) => Exit::Ok,
        Ok(Detected::Set(zone)) => {
            writeln!(
                err,
                "{}",
                trf(
                    // TRANSLATORS: `sway-things hook timezone` set the time zone where the
                    // computer is.
                    msg!("The time zone is now {zone}."),
                    &[("zone", &zone)],
                )
            );
            Exit::Ok
        }
        Err(error) => {
            let exit = fail_with(err, &error.text());
            if let Some(command) = error.command() {
                writeln!(err, "{command}");
            }
            exit
        }
    }
}

/// `hook gsettings`: writes every stored setting with a GSettings key to GSettings. Keys Sway
/// Things doesn't store stay as they are.
pub(super) fn hook_gsettings<V: Validate>(session: &Session<V>, io: &mut Io<'_, '_, '_>) -> Exit {
    let failed = session.applier.copy_stored_to_gsettings();
    for (_, error) in &failed {
        io.error(error.text().translated());
    }
    if failed.is_empty() {
        Exit::Ok
    } else {
        Exit::Failure
    }
}

/// The switch and the number of entries of the clipboard history in the settings files of the
/// user who runs `sway-things`; off if they can't be read.
pub(super) fn read_history() -> (bool, u32) {
    let settings = Settings::load();
    let on = Paths::from_env()
        .is_ok_and(|paths| capture::is_on(&State::load(Registry::builtin(), paths), HISTORY));
    (on, settings.max_entries)
}

/// `hook clipboard`: has the watcher of the history run as `history` says (the switch and the
/// number of entries), read once the lock is held ([`clipboard::sync_with`]). Says on stderr why
/// it starts none.
pub(super) fn hook_clipboard(history: impl FnOnce() -> (bool, u32), err: &mut Stream<'_>) -> Exit {
    match clipboard::sync_with(history) {
        Ok(Synced {
            foreign: Some(pid), ..
        }) => {
            writeln!(
                err,
                "{}",
                trf(
                    msg!(
                        "A clipboard history of your own runs already (wl-paste, process \
                         {pid}), so Sway Things starts none"
                    ),
                    &[("pid", &pid)],
                )
            );
            Exit::Ok
        }
        Ok(_) => Exit::Ok,
        Err(error) => fail_with(err, &error.text()),
    }
}

/// `hook waybar`: writes waybar's files of Sway Things (they may have come with the dotfiles
/// from another machine) and starts waybar with them, unless one runs with them already or the
/// user's sway config or a systemd unit starts waybar. A waybar it started goes when the user's
/// own waybar is back (their `bar` block, say) or the backend is no longer waybar, so two bars
/// never show. Quiet when there is nothing to do.
pub(super) async fn hook_waybar<V: Validate>(
    session: &mut Session<V>,
    io: &mut Io<'_, '_, '_>,
) -> Exit {
    let state = session.applier.state();
    let Some(files) = bar::WaybarFiles::of(state) else {
        return Exit::Ok;
    };
    if bar::Backend::of(state) != bar::Backend::Waybar {
        // A waybar Sway Things started stays no longer than its backend.
        if let Err(error) = process::stop_started(&files) {
            io.error(error.text().translated());
        }
        return Exit::Ok;
    }
    if let Ok(access) = session.status.write_access() {
        let modules = match bar::Session::modules(state) {
            Ok(modules) => modules,
            Err(error) => {
                io.error(error.text().translated());
                return Exit::Failure;
            }
        };
        if let Err(error) = bar::waybar::write(
            &files,
            state,
            &modules,
            Some(session.status.config()),
            &access,
        ) {
            io.error(error.text().translated());
        }
    }
    let starter = process::Starter::detect(
        session.status.config(),
        session.applier.locations().directory(),
        &process::running(),
        &files,
    );
    let handover = process::handover(&starter, &files).unwrap_or_default();
    match process::ensure(&files, &starter).await {
        Ok(process::Ensured::Other(pid)) => {
            // To sway's log: two bars would show.
            io.warn(trf(
                msg!(
                    "A waybar with another config runs (process {pid}), so Sway Things doesn't \
                     start a second one. To use the bar of the Bar page, start it with: {line}"
                ),
                &[
                    ("pid", &pid),
                    ("line", &format!("waybar {}", process::arguments(&files))),
                ],
            ));
            Exit::Ok
        }
        Ok(process::Ensured::Elsewhere) => {
            if let process::Starter::Maybe(line) = &starter {
                io.warn(trf(
                    msg!(
                        "{place} may start waybar, so Sway Things doesn't start a second one. To \
                         use the bar of the Bar page there, the line is: {line}"
                    ),
                    &[
                        ("place", &format!("{}:{}", line.file.display(), line.line)),
                        ("line", &handover),
                    ],
                ));
            }
            Exit::Ok
        }
        Ok(process::Ensured::Runs) if bar::hold_key(state).is_some() => {
            // After a reload of sway, the bar config waybar follows while a key is held may be
            // new: waybar only asks for it when it reads its files.
            if let Err(error) = process::reload(&files).await {
                io.error(error.text().translated());
            }
            Exit::Ok
        }
        Ok(_) => Exit::Ok,
        Err(error) => {
            io.error(error.text().translated());
            Exit::Failure
        }
    }
}
