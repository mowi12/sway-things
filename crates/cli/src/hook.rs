// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hooks generated config runs: `gsettings`, `style`, `wallpaper` and `waybar` in the session,
//! `displays`, `workspaces`, `mirror` and `new-display` through
//! [`sway_things_core::outputs::hooks`], `clipboard` through
//! [`sway_things_core::capture::clipboard`], `launch` and `autostart` through
//! [`sway_things_core::apps`], which need neither the settings nor sway, `timezone` through
//! [`sway_things_core::region::geo`], the hooks of the notification daemon through
//! [`notify::run_notification_hook`], and swayidle's through [`super::idle`].

use crate::Stream;

use sway_things_core::apps;
use sway_things_core::bar::{self, process};
use sway_things_core::capture::clipboard::{self, Synced};
use sway_things_core::capture::{self as capture, HISTORY, Settings};
use sway_things_core::command::LidAction;
use sway_things_core::generate::Validate;
use sway_things_core::i18n::{Text, tr, trf};
use sway_things_core::ipc::IpcError;
use sway_things_core::look::schedule::{self, Schedule};
use sway_things_core::msg;
use sway_things_core::outputs::hooks::{self, HookEnv};
use sway_things_core::paths::Paths;
use sway_things_core::power::Bus as PowerBus;
use sway_things_core::power::logind;
use sway_things_core::region::geo::{self, Detected};
use sway_things_core::region::{Bus as RegionBus, Timedate};
use sway_things_core::registry::region::AUTOMATIC_TIMEZONE;
use sway_things_core::registry::{Registry, Value};
use sway_things_core::state::State;

use super::{Exit, Hook, Io, Session, fail_with, notify};

/// Says on `err` what a hook of the displays did ([`hooks::run`]), with what couldn't be done on
/// the side: which display `hook displays` switched on, for sway's log, and why `hook
/// new-display` didn't ask, for kanshi's. Quiet when there was nothing to do.
fn report_display_hook(
    ran: Result<hooks::Ran, IpcError>,
    problems: &[Text],
    err: &mut Stream<'_>,
) -> Exit {
    for problem in problems {
        writeln!(err, "{}", super::error_line(&problem.translated()));
    }
    match ran {
        Ok(hooks::Ran::SwitchedOn(Some(name))) => {
            writeln!(
                err,
                "{}",
                trf(
                    // TRANSLATORS: `sway-things hook displays` switched on a display because no
                    // other one was on.
                    msg!("No display was on, so {display} was turned on."),
                    &[("display", &name)]
                )
            );
            Exit::Ok
        }
        Ok(hooks::Ran::NewDisplay(hooks::NewDisplay::RememberedWith(problem))) => {
            writeln!(err, "{}", super::error_line(&problem.translated()));
            Exit::Ok
        }
        Ok(hooks::Ran::NewDisplay(hooks::NewDisplay::NotAsked(text))) => {
            writeln!(err, "{}", text.translated());
            Exit::Ok
        }
        // Without an answer nothing changes: the display extends the desktop.
        Ok(hooks::Ran::NewDisplay(hooks::NewDisplay::NotRemembered)) => Exit::Failure,
        Ok(
            hooks::Ran::SwitchedOn(None)
            | hooks::Ran::Done
            | hooks::Ran::NewDisplay(hooks::NewDisplay::Nothing | hooks::NewDisplay::Remembered),
        ) => Exit::Ok,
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
        | Hook::Workspaces { .. }
        | Hook::Mirror
        | Hook::NewDisplay
        | Hook::Lid { .. }
        | Hook::Clipboard
        | Hook::NightLight
        | Hook::Style
        | Hook::Idle { .. }
        | Hook::Timezone
        | Hook::Wallpaper
        | Hook::NotificationClick { .. }
        | Hook::NotificationDaemon
        | Hook::Panel { .. }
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
        Hook::Idle {
            action: Some(action),
        } => super::idle::hook_idle_action(*action, err).await,
        Hook::NotificationClick { .. }
        | Hook::NotificationDaemon
        | Hook::Panel { .. }
        | Hook::Quick { .. } => super::notify::notification_hook_for_user(hook, out, err).await,
        Hook::Launch { .. }
        | Hook::Autostart
        | Hook::Gsettings
        | Hook::Displays
        | Hook::Workspaces { .. }
        | Hook::Mirror
        | Hook::NewDisplay
        | Hook::Lid { .. }
        | Hook::Wallpaper
        | Hook::NightLight
        | Hook::Style
        | Hook::Idle { action: None }
        | Hook::Waybar => Exit::Ok,
    }
}

/// A hook of the displays ([`Needs::Client`](sway_things_core::command::Needs::Client)) for the
/// user who runs `sway-things`, with their settings files ([`hooks::run`], [`hooks::lid`]).
/// `hook displays` and `hook lid` without an action get the lid as logind says it is.
pub(super) async fn hook_for_user(hook: &Hook, err: &mut Stream<'_>) -> Exit {
    let mut problems = Vec::new();
    let mut env = HookEnv::from_env();
    if matches!(hook, Hook::Displays | Hook::Lid { action: None }) {
        env.lid_closed = logind::lid_closed(&PowerBus::System).await;
    }
    env.started = matches!(hook, Hook::Workspaces { started: true });
    let ran = match hook {
        Hook::Lid { action } => hooks::lid(action.map(LidArg::action), &env, env.lid_closed).await,
        _ => hooks::run(hook.name(), &env, &mut problems).await,
    };
    report_display_hook(ran, &problems, err)
}

/// What the lid did, as sway's `bindswitch` lines name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum LidArg {
    /// The lid closed
    Closed,
    /// The lid opened
    Open,
}

impl LidArg {
    /// The core's action this one is.
    pub fn action(self) -> LidAction {
        match self {
            Self::Closed => LidAction::Closed,
            Self::Open => LidAction::Open,
        }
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
        Hook::NotificationClick { .. }
        | Hook::NotificationDaemon
        | Hook::Panel { .. }
        | Hook::Quick { .. } => {
            let socket = session.applier.socket();
            return notify::run_notification_hook(hook, socket.as_deref(), io.out, io.err).await;
        }
        Hook::NightLight => return super::light::hook_night_light(session, io),
        Hook::Style => return hook_style(session, io).await,
        Hook::Idle { action: None } => return super::idle::hook_idle(session, io),
        Hook::Idle {
            action: Some(action),
        } => return super::idle::hook_idle_action(*action, io.err).await,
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
        | Hook::Lid { .. }
        | Hook::Workspaces { .. }
        | Hook::Mirror
        | Hook::Launch { .. }
        | Hook::Autostart => {}
    }
    if let Some(exit) = run_app_hook(hook, io.err).await {
        return exit;
    }
    let mut problems = Vec::new();
    let ran = session
        .applier
        .sessions_mut()
        .displays()
        .run_hook(hook.name(), &mut problems)
        .await;
    report_display_hook(ran, &problems, io.err)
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

/// `hook style`: writes the style and the GTK theme it is time for to GSettings and starts the timer
/// for the next turn ([`schedule::follow`]). Quiet, unless darkman runs, which turns the style
/// itself, or the style can't follow the time. Once the sway that started the timer is gone, it
/// only stops it.
pub(super) async fn hook_style<V: Validate>(session: &Session<V>, io: &mut Io<'_, '_, '_>) -> Exit {
    let program = sway_things_core::systemd::program();
    let mut wanted = Schedule::of(session.applier.state());
    if wanted.is_some() && schedule::session_is_gone().await {
        wanted = None;
    } else if wanted.is_some() && schedule::darkman_runs().await {
        io.warn(tr(msg!(
            "darkman runs and turns the style itself, so Sway Things leaves it alone"
        )));
        wanted = None;
    }
    let mut exit = Exit::Ok;
    // One moment for both, so a turn between them isn't missed.
    let now = schedule::clock();
    if let Some(schedule) = &wanted {
        for error in schedule.write(session.applier.gsettings_store(), &now) {
            io.error(error.text().translated());
            exit = Exit::Failure;
        }
    }
    if let Err(error) = schedule::follow(wanted.as_ref(), &program, &now).await {
        io.error(error.translated());
        exit = Exit::Failure;
    }
    exit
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
                        "A clipboard history of your own already runs as wl-paste, process {pid}, \
                         so Sway Things starts none"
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
/// user's sway config or a systemd unit starts waybar, also one that is enabled and comes up a
/// moment after sway started, which it says on stderr. A waybar it started goes when the user's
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
        let families = bar::icon_fonts::Families::read();
        let desktop = bar::style::Desktop {
            sway: Some(session.status.config()),
            families: Some(&families),
        };
        if let Err(error) = bar::waybar::write(&files, state, &modules, desktop, &access) {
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
    let unit = process::UnitFile::read().await;
    match process::ensure(&files, &starter, &unit).await {
        Ok(process::Ensured::Other(pid)) => {
            // To sway's log: two bars would show. Ours never started, or ended again when theirs
            // came up right after.
            io.warn(trf(
                msg!(
                    "A waybar with another config runs as process {pid}, so the waybar of Sway \
                     Things doesn't run beside it. To use the bar of the Bar page, start it with: \
                     {line}"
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
            } else if matches!(starter, process::Starter::Unit | process::Starter::Nothing) {
                // To sway's log: the unit runs the bar, not Sway Things.
                io.warn(bar::unit::runs_the_bar(unit.enabled).translated());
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
