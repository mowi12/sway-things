// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The hooks that generated config runs, so nothing of Sway Things has to keep running:
//! `sway-things hook displays`, `hook workspaces`, `hook mirror`, `hook new-display` and `hook lid`. The
//! command line only connects and prints; what each hook does is here, so the user's run and the
//! tests run the same code.
//!
//! A hook reads the settings files and the remembered displays from [`HookEnv`] and talks to sway
//! over the client it is given. It never writes the settings; it writes only kanshi's file of
//! ours ([`KanshiFiles::refresh`]) and the remembered displays (the workspaces a picture took
//! along).

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::command::{Hook, LidAction};
use crate::i18n::Text;
use crate::ipc::{Client, IpcError};
use crate::msg;
use crate::outputs::declared::{Declared, Turn};
use crate::outputs::kanshi::{self, Inclusion, KanshiFiles};
use crate::outputs::new_display::{self, Asked, Decision};
use crate::outputs::profiles::{Profile, Profiles};
use crate::outputs::{self, lid, mirror, workspaces};
use crate::paths::Paths;
use crate::registry::Registry;
use crate::state::State;
use crate::sway_outputs::Outputs;

/// What a hook reads besides sway: the settings files (for the placement rule and the
/// remembered displays) and kanshi's files.
#[derive(Debug, Clone)]
pub struct HookEnv {
    /// The settings files of the user; without them, a hook does only what needs none.
    pub paths: Option<Paths>,
    /// kanshi's config and our file for it, if kanshi is installed. Without them a hook leaves
    /// kanshi out entirely, also a kanshi that runs, so a test never reaches the machine's.
    pub kanshi: Option<KanshiFiles>,
    /// Whether the laptop's lid is closed (logind's `LidClosed`), which the command line reads
    /// for `hook displays` and `hook lid`; `None` if it can't be told.
    pub lid_closed: Option<bool>,
    /// The `wl-mirror` processes of the pictures.
    pub programs: mirror::Programs,
    /// Whether sway just started or read its config again (`hook workspaces --started`): then it
    /// knows no displays of workspaces.
    pub started: bool,
    /// The note of the displays sway was told for the workspaces ([`super::declared`]); `None`
    /// leaves it out, and sway isn't reloaded for them.
    pub declared: Option<PathBuf>,
    /// The note of the panels turned off for the lid ([`lid`]); `None` leaves it out, and
    /// opening the lid turns none on.
    pub lid_note: Option<PathBuf>,
}

impl HookEnv {
    /// The files of the user who runs the hook, from the environment as the app finds them.
    pub fn from_env() -> Self {
        Self {
            paths: Paths::from_env().ok(),
            kanshi: KanshiFiles::from_env().filter(|_| kanshi::installed()),
            lid_closed: None,
            programs: mirror::Programs::Session,
            started: false,
            declared: Declared::path(),
            lid_note: lid::note_path(),
        }
    }

    fn profiles(&self) -> Option<Profiles> {
        self.paths
            .as_ref()
            .and_then(|paths| Profiles::load(paths.displays()).ok())
    }

    /// Whether kanshi sets up the displays: installed, as far as the hook knows, and running.
    fn kanshi_runs(&self) -> bool {
        self.kanshi.is_some() && outputs::kanshi_runs()
    }

    /// Whether kanshi's config includes ours, so a kanshi that isn't there right after sway started
    /// or reloaded is about to come and move the displays. Many sway configs start it again at
    /// every start and reload (`pkill kanshi; sleep 0.2; exec kanshi`). Reads kanshi's config.
    fn kanshi_expected(&self) -> bool {
        self.kanshi
            .as_ref()
            .is_some_and(|files| files.inclusion() == Inclusion::Included)
    }

    fn state(&self) -> Option<State> {
        self.paths
            .clone()
            .map(|paths| State::load(Registry::builtin(), paths))
    }
}

/// What a hook of the displays did, for the command line to say.
#[derive(Debug)]
pub enum Ran {
    /// `hook displays`: the display it switched on because none was on.
    SwitchedOn(Option<String>),
    /// `hook new-display`.
    NewDisplay(NewDisplay),
    /// `hook workspaces` or `hook mirror`, or a hook that isn't one of the displays: nothing to
    /// say.
    Done,
}

/// Runs the hook of the displays `hook` (`displays`, `workspaces`, `mirror`, `new-display`) for
/// the user who runs it, with the files of `env`: in the session of `$SWAYSOCK` or, for a hook
/// kanshi runs without it (a systemd unit, say), sway's newest socket in `$XDG_RUNTIME_DIR`.
/// Another hook does nothing.
///
/// # Errors
///
/// The error of connecting, and those of the hook.
///
/// What couldn't be done on the side is added to `problems`.
pub async fn run(hook: Hook, env: &HookEnv, problems: &mut Vec<Text>) -> Result<Ran, IpcError> {
    let mut client = Client::connect_for_hook().await?;
    run_on(&mut client, hook, env, problems).await
}

/// [`run`] on `client`.
pub(crate) async fn run_on(
    client: &mut Client,
    hook: Hook,
    env: &HookEnv,
    problems: &mut Vec<Text>,
) -> Result<Ran, IpcError> {
    Ok(match hook {
        Hook::Displays => Ran::SwitchedOn(displays(client, env, problems).await?),
        Hook::NewDisplay => Ran::NewDisplay(new_display(client, env).await?),
        Hook::Workspaces => {
            workspaces(client, env, problems).await?;
            Ran::Done
        }
        Hook::Mirror => {
            mirror(client, env, problems).await?;
            Ran::Done
        }
        // Its action and the lid come from the command line: [`lid`].
        Hook::Lid
        | Hook::Gsettings
        | Hook::Wallpaper
        | Hook::Clipboard
        | Hook::NightLight
        | Hook::Style
        | Hook::Idle
        | Hook::Timezone
        | Hook::Launch
        | Hook::Autostart
        | Hook::NotificationClick
        | Hook::NotificationDaemon
        | Hook::Panel
        | Hook::Quick
        | Hook::Waybar => Ran::Done,
    })
}

/// `hook displays`, run by `20-output.conf` at every start and reload of sway: makes sure
/// kanshi can read its config and applies its profile again, switches a display on if none is
/// on, and starts the mirrors again. Returns the display it switched on.
///
/// # Errors
///
/// The IPC error of switching a display on; the other steps are best effort.
pub(crate) async fn displays(
    client: &mut Client,
    env: &HookEnv,
    problems: &mut Vec<Text>,
) -> Result<Option<String>, IpcError> {
    // The file of ours for kanshi is there before anything else: kanshi rejects its whole config
    // over an include it can't find, and then sets up nothing at all. Where it was missing (or
    // emptied) and kanshi gave up over it, kanshi is started now that it can read its config.
    if let Some(profiles) = env.profiles()
        && refresh_kanshi(env, &profiles).await
    {
        async_io::Timer::after(Duration::from_millis(500)).await;
        if kanshi::start(client).await {
            async_io::Timer::after(Duration::from_millis(500)).await;
        }
    }
    // Then, sway having just read its config: kanshi applies its profile again over whatever
    // the config set for the displays. Best effort ([`kanshi::reload`]).
    if env.kanshi_runs() {
        kanshi::reload().await;
    }
    // A display is on in the end, whatever kanshi did.
    let ensured = outputs::ensure_one_on(client).await;
    // The mirrors may be gone: started again (nothing changes where kanshi's profile did it
    // already). The workspaces are placed by `hook workspaces`, which runs at the same time.
    // Its IPC errors are those of a picture that doesn't start: a display is on all the same.
    crate::best_effort::repeated_later(mirror(client, env, problems).await);
    // The reload switched a panel turned off for the lid on again; the lid's own `--reload`
    // binding runs only while sway reads its config, before the displays stand.
    crate::best_effort::repeated_later(lid_on(client, None, env, env.lid_closed).await);
    ensured
}

/// `hook workspaces`: puts the workspaces on the displays by the rule of the Workspaces page,
/// as remembered for the displays connected now. Where sway was told other displays before and
/// would open a workspace there, it is reloaded first, which makes it forget them
/// ([`super::declared`]). Returns how many workspaces it moved.
///
/// # Errors
///
/// The IPC errors.
///
/// What couldn't be done on the side (the workspaces moved for a mirror noted) is added to
/// `problems`.
pub(crate) async fn workspaces(
    client: &mut Client,
    env: &HookEnv,
    problems: &mut Vec<Text>,
) -> Result<usize, IpcError> {
    let Some(state) = env.state() else {
        return Ok(0);
    };
    let session = client.socket().display().to_string();
    let load = || {
        env.declared
            .as_deref()
            .map(|path| Declared::load(path, &session))
            .unwrap_or_default()
    };
    let store = |declared: &Declared| {
        if let Some(path) = &env.declared {
            declared.store(path, &session);
        }
    };
    let turn = async || match &env.declared {
        Some(path) => Turn::wait(path).await,
        None => None,
    };
    if env.started {
        let _turn = turn().await;
        // At once: kanshi may run the hook too while this one waits for the displays.
        let mut declared = load();
        declared.clear();
        store(&declared);
    }
    // After a start or reload of sway, kanshi puts the displays in place a moment later: what
    // is left and right is read once they stand. Also while kanshi is started again: what sway
    // was told from the displays as it put them would mislead it until it reloads.
    let expected = env.started && env.kanshi_expected();
    if workspaces::Rule::of(&state).places() && (expected || env.kanshi_runs()) {
        let to_come = || expected && !env.kanshi_runs();
        workspaces::settled(client, env.profiles().as_ref(), to_come).await?;
    }
    let mut held = turn().await;
    // Read only now: a setting or the placement may have changed during the wait, and was applied
    // then. What stood before would undo it.
    let read = || Some((env.state()?, env.profiles()));
    let Some((mut state, mut profiles)) = read() else {
        return Ok(0);
    };
    let mut declared = load();
    if workspaces::Rule::of(&state).places()
        && workspaces::misled(client, &state, profiles.as_ref(), &declared).await?
        && declared.may_reload(SystemTime::now())
    {
        let before = declared.clone();
        declared.clear();
        store(&declared);
        if let Err(error) = client.run(&crate::command::reload()).await {
            // sway still has what it was told.
            store(&before);
            return Err(error);
        }
        // The reload runs this hook too, which has its turn meanwhile.
        drop(held);
        // The config may set up the displays otherwise until kanshi applied its profile again,
        // and may have ended kanshi to start it again.
        let expected = env.kanshi_expected();
        let to_come = || expected && !env.kanshi_runs();
        workspaces::settled(client, profiles.as_ref(), to_come).await?;
        held = turn().await;
        if let Some(now) = read() {
            (state, profiles) = now;
        }
        declared = load();
    }
    let placed = workspaces::apply(client, &state, profiles.as_ref(), &mut declared).await;
    store(&declared);
    drop(held);
    if let Some(mut profiles) = profiles {
        // A picture of this combination that went (its window closed, say) comes back.
        // Its IPC errors are those of a picture that doesn't start: the placement stands.
        crate::best_effort::repeated_later(
            mirror::heal(client, &env.programs, &mut profiles, problems).await,
        );
        // kanshi just applied a profile, maybe a copy of the user's own made before they
        // changed it: the copies are made again, and kanshi reads them if they changed (and
        // runs this hook once more, which then finds them as they are).
        let _ = refresh_kanshi(env, &profiles).await;
    }
    placed
}

/// `hook mirror`, run by kanshi after it set up a profile: ends the mirrors Sway Things started
/// and starts those of the displays connected now, as [`mirror::apply`]. Without remembered
/// profiles that mirror, nothing happens. Returns how many mirrors it started.
///
/// # Errors
///
/// The IPC errors of reading the outputs and of moving the workspaces of a mirrored display.
///
/// What couldn't be done on the side is added to `problems`, as with [`workspaces`].
pub(crate) async fn mirror(
    client: &mut Client,
    env: &HookEnv,
    problems: &mut Vec<Text>,
) -> Result<usize, IpcError> {
    let Some(mut profiles) = env.profiles() else {
        return Ok(0);
    };
    if !profiles.iter().any(Profile::mirrors) {
        return Ok(0);
    }
    // The workspaces of a display that shows another one's picture go to that one first, noted
    // so they come back when it shows its own content again.
    let started = mirror::start(client, &env.programs, &mut profiles, problems).await?;
    // Last: kanshi runs this hook again after reading its file, and finds everything noted.
    let _ = refresh_kanshi(env, &profiles).await;
    Ok(started)
}

/// `hook lid [action]` for the user who runs it, with the files of `env`, in the session of
/// `$SWAYSOCK` (or sway's newest socket): what the lid's `bindswitch` lines run, and, without an
/// action, kanshi's profiles after setting up the displays. `lid_closed` is logind's `LidClosed`,
/// for a run without an action. Nothing while the switch is off, but turning on again the panels
/// turned off for the lid.
///
/// # Errors
///
/// The error of connecting, and those of [`lid::closed`] and [`lid::open`].
pub async fn lid(
    action: Option<LidAction>,
    env: &HookEnv,
    lid_closed: Option<bool>,
) -> Result<Ran, IpcError> {
    let mut client = Client::connect_for_hook().await?;
    lid_on(&mut client, action, env, lid_closed).await?;
    Ok(Ran::Done)
}

/// [`lid`] on `client`.
pub(crate) async fn lid_on(
    client: &mut Client,
    action: Option<LidAction>,
    env: &HookEnv,
    lid_closed: Option<bool>,
) -> Result<(), IpcError> {
    let Some(state) = env.state() else {
        return Ok(());
    };
    let profiles = env.profiles();
    let note = env.lid_note.as_deref();
    match action {
        Some(LidAction::Closed) if lid::is_on(&state) => {
            lid::closed(client, profiles.as_ref(), note).await.map(drop)
        }
        Some(LidAction::Closed) => Ok(()),
        Some(LidAction::Open) => lid::open(client, note).await.map(drop),
        None => lid::check(client, &state, profiles.as_ref(), lid_closed, note).await,
    }
}

/// What `hook new-display` did, for the command line to say.
#[derive(Debug)]
pub enum NewDisplay {
    /// Nothing to ask about, or no answer: nothing changed, the display extends the desktop.
    Nothing,
    /// The combination with the new display is remembered and set up.
    Remembered,
    /// Remembered and set up, but something on the side couldn't be done: one line for kanshi's
    /// log.
    RememberedWith(Text),
    /// The new display wasn't asked about, for this reason: one line for kanshi's log, as
    /// nothing is wrong with the displays.
    NotAsked(Text),
    /// The answer couldn't be remembered: `displays.toml` can't be read or written.
    NotRemembered,
}

/// `hook new-display`, run by kanshi when one display more than a combination set up here is
/// connected: once the displays stand, asks about the new display
/// ([`new_display::decide`]), remembers the answer for the new combination and sets it up.
/// Not where a profile of the user's own sets these displays up.
///
/// # Errors
///
/// The IPC errors of reading the outputs and of starting the pictures.
pub(crate) async fn new_display(
    client: &mut Client,
    env: &HookEnv,
) -> Result<NewDisplay, IpcError> {
    // A dock brings its displays one after the other: what is new is read once they all came.
    let found = settled_outputs(client).await?;
    let (Some(paths), Some(profiles)) = (&env.paths, env.profiles()) else {
        return Ok(NewDisplay::Nothing);
    };
    let now = Outputs::new(&found);
    // A profile of the user's own sets these displays up: theirs to decide.
    if env.kanshi.as_ref().is_some_and(|files| files.sets_up(&now)) {
        return Ok(NewDisplay::Nothing);
    }
    let profile = match new_display::decide(&profiles, &now) {
        Decision::Nothing => return Ok(NewDisplay::Nothing),
        Decision::Repeat(profile) => profile,
        Decision::Ask(question) => {
            // Asked once per plug-in: kanshi applies the profile again whenever it reads its
            // config.
            let id = now.get(&question.display).and_then(|output| {
                found
                    .iter()
                    .find(|found| found.name == output.name())
                    .and_then(|found| found.id)
            });
            let session = client.socket().display().to_string();
            // Plugged in again while the first question waits: that one counts.
            let Some(_asking) = new_display::asking(&session, &question.display) else {
                return Ok(NewDisplay::Nothing);
            };
            if id.is_none_or(|id| new_display::note_asked(&session, id)) {
                return Ok(NewDisplay::Nothing);
            }
            let answer = match new_display::ask(&question, new_display::WAIT).await {
                Ok(Asked::Answer(answer)) => answer,
                Ok(Asked::Nothing) => return Ok(NewDisplay::Nothing),
                Ok(Asked::NoActions) => {
                    return Ok(NewDisplay::NotAsked(Text::new(msg!(
                        "The new display wasn\u{2019}t asked about, because the notification \
                         server shows no buttons"
                    ))));
                }
                Err(error) => {
                    return Ok(NewDisplay::NotAsked(
                        Text::new(msg!(
                            "The new display wasn\u{2019}t asked about, because no notification \
                             server runs: {error}"
                        ))
                        .arg("error", error),
                    ));
                }
            };
            question.profile(answer)
        }
    };
    remember_new_combination(client, env, profile, paths.displays()).await
}

/// Remembers `profile` for its combination in the profiles at `path` and sets it up: kanshi
/// reads its file with the new profile and applies it, and the pictures start. Not if the
/// displays changed meanwhile, or the combination was set up elsewhere meanwhile (the app).
async fn remember_new_combination(
    client: &mut Client,
    env: &HookEnv,
    profile: Profile,
    path: &std::path::Path,
) -> Result<NewDisplay, IpcError> {
    let now = Outputs::new(&client.outputs().await?);
    let mut connected: Vec<&str> = now
        .iter()
        .filter(|output| output.is_connected())
        .map(crate::sway_outputs::Output::identifier)
        .collect();
    connected.sort_unstable();
    if profile.combination() != connected {
        return Ok(NewDisplay::Nothing);
    }
    let Ok(mut profiles) = Profiles::load(path) else {
        return Ok(NewDisplay::NotRemembered);
    };
    if profiles.of(&connected).is_some() {
        return Ok(NewDisplay::Nothing);
    }
    profiles.remember(profile);
    if profiles.save_unblocked().await.is_err() {
        return Ok(NewDisplay::NotRemembered);
    }
    // kanshi applies the new profile, which runs the hooks of the workspaces and the pictures;
    // the pictures start here too, in case kanshi doesn't run its hooks (or isn't there).
    let _ = refresh_kanshi(env, &profiles).await;
    let mut problems = Vec::new();
    mirror::start(client, &env.programs, &mut profiles, &mut problems).await?;
    Ok(match problems.into_iter().next() {
        Some(problem) => NewDisplay::RememberedWith(problem),
        None => NewDisplay::Remembered,
    })
}

/// The outputs once they stand: unchanged for 1.5 seconds, at most ten seconds.
async fn settled_outputs(client: &mut Client) -> Result<Vec<crate::ipc::types::Output>, IpcError> {
    let names = |found: &[crate::ipc::types::Output]| {
        let mut names: Vec<String> = found.iter().map(|output| output.name.clone()).collect();
        names.sort_unstable();
        names
    };
    let until = std::time::Instant::now() + Duration::from_secs(10);
    let mut found = client.outputs().await?;
    let mut since = std::time::Instant::now();
    while std::time::Instant::now() < until && since.elapsed() < Duration::from_millis(1500) {
        async_io::Timer::after(Duration::from_millis(250)).await;
        let again = client.outputs().await?;
        if names(&again) != names(&found) {
            since = std::time::Instant::now();
        }
        found = again;
    }
    Ok(found)
}

/// Writes kanshi's file of ours again if it says something else than `profiles` do now, and has
/// kanshi read it: `wl-mirror` came or went since it was written, so a display stands apart for
/// a picture or no longer does, or the file was missing or emptied. Only a file of ours, where it
/// is there already or the user's kanshi config includes it. Returns whether it wrote the file.
async fn refresh_kanshi(env: &HookEnv, profiles: &Profiles) -> bool {
    let Some(files) = &env.kanshi else {
        return false;
    };
    // Where the user's config includes ours, the file must be there: kanshi rejects its whole
    // config over an include it can't find.
    if !files.ours.is_file() && files.inclusion() != Inclusion::Included {
        return false;
    }
    // With the hook for the workspaces while a rule places them, as the app writes it.
    let Some(state) = env.state() else {
        return false;
    };
    matches!(
        files
            .refresh(
                profiles,
                workspaces::Placing::of(&state),
                lid::is_on(&state),
            )
            .await,
        Ok(true)
    )
}
