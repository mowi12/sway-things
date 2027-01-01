// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The displays' part of applying ([`crate::participant::Sessions`]): while kanshi sets up the
//! displays, the setup is remembered per combination of displays and written for kanshi; the
//! stored values follow the combination that is connected; and the operations of the Displays
//! and Workspaces pages (mirroring, forgetting a combination, placing the workspaces) run on the
//! part's [`Live`].

use std::time::{Duration, Instant};

use super::declared::{Declared, Turn};
use super::kanshi::{self, KanshiFiles};
use super::profiles::{Profile, Profiles};
use crate::best_effort::repeated_later;
use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::ipc::IpcError;
use crate::live::Live;
use crate::msg;
use crate::registry::output::{ENABLED, MODE, POSITION, SCALE, TRANSFORM};
use crate::registry::{Setting, Value, workspaces};
use crate::state::{State, StateError};
use crate::sway_outputs::{Displays, Outputs};

/// The display sync's state between changes: who sets up the displays, the remembered setups
/// and kanshi's files, and what was done and went wrong.
#[derive(Debug, Default)]
pub struct Session {
    /// Who sets up the displays: sway from our lines, or kanshi from the remembered setups.
    setup: Displays,
    /// The setups of the displays remembered per combination; `None` if `displays.toml` can't
    /// be read.
    profiles: Option<Profiles>,
    /// kanshi's config and our file for it, if kanshi is installed (not for tests).
    kanshi_files: Option<KanshiFiles>,
    /// Whether a setting of the displays changed since the setup was last remembered: only then
    /// is what they run with remembered for their combination.
    touched: bool,
    /// What went wrong with the remembered displays or kanshi's files, to tell the user once.
    problem: Option<Text>,
    /// While kanshi sets up the displays: the combination of displays (their names, sorted) the
    /// stored values of the displays were made for; `None` until known.
    combination: Option<Vec<String>>,
    /// When that combination came.
    combination_since: Option<Instant>,
    /// Whether sway was asked to start kanshi already ([`Session::remember_displays`]).
    kanshi_started: bool,
    /// Whether the file of ours for kanshi was missing (or empty) when the part opened: a kanshi
    /// started before rejected its whole config over it and gave up, so it is started once the
    /// file is there ([`Session::keep_kanshi_file`]).
    kanshi_file_missing: bool,
    /// The `wl-mirror` processes of the pictures.
    programs: crate::outputs::mirror::Programs,
}

/// Why an operation of the displays couldn't be done.
#[derive(Debug)]
pub enum DisplaysError {
    /// It needs a running sway session (and the remembered displays): `key` is the setting.
    NoSession {
        /// The setting the operation is for.
        key: &'static str,
    },
    /// A risky change waits to be kept or reverted: its setting.
    PendingChange {
        /// The setting of the risky change.
        key: &'static str,
    },
    /// The mirror would be part of a chain or a cycle.
    Mirror,
    /// sway refused a request or a command.
    Ipc(IpcError),
    /// A value can't be stored or the settings can't be saved.
    State(StateError),
    /// `displays.toml` can't be written.
    Write {
        /// The file.
        path: std::path::PathBuf,
        /// The system's error.
        source: std::io::Error,
    },
}

impl DisplaysError {
    /// What went wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::NoSession { key } => Text::new(msg!(
                "{key} can lock you out, so it is only tried in a running sway session, where it \
                 can be reverted"
            ))
            .arg("key", key),
            Self::PendingChange { key } => {
                Text::new(msg!("keep or revert the change of {key} first")).arg("key", key)
            }
            Self::Mirror => msg!(
                "a display can't show one that shows another display itself, or be shown \
                 elsewhere while it shows another"
            )
            .into(),
            Self::Ipc(error) => error.text(),
            Self::State(error) => error.text(),
            Self::Write { path, source } => Text::new(msg!("{file}: {error}"))
                .arg("file", path.display())
                .arg("error", source),
        }
    }
}

impl From<StateError> for DisplaysError {
    fn from(error: StateError) -> Self {
        Self::State(error)
    }
}

impl std::fmt::Display for DisplaysError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for DisplaysError {}

impl Session {
    /// The part for this user: the remembered setups in `state`'s files, and kanshi's files if
    /// kanshi is installed. A `displays.toml` that can't be read is the part's first problem.
    pub fn open(state: &State) -> Self {
        let mut session = Self::default();
        match Profiles::load(state.paths().displays()) {
            Ok(profiles) => session.profiles = Some(profiles),
            Err(error) => {
                session.problem = Some(
                    Text::new(msg!(
                        "{file}: {error}. Until it is fixed, the displays are set up from the sway \
                         config."
                    ))
                    .text("error", error.text())
                    .arg("file", state.paths().displays().display()),
                );
            }
        }
        session.kanshi_files = KanshiFiles::from_env().filter(|_| kanshi::installed());
        session.kanshi_file_missing = session
            .kanshi_files
            .as_ref()
            .is_some_and(|files| !files.ours_is_written());
        session
    }

    /// Who sets up the displays.
    pub fn setup(&self) -> Displays {
        self.setup
    }

    /// Has `setup` set up the displays from now on ([`crate::outputs::detect_displays`]); sway
    /// does while the remembered displays can't be read: kanshi would get nothing of what is set.
    pub fn set_setup(&mut self, setup: Displays) {
        let unreadable = self.profiles.is_none() && self.kanshi_files.is_some();
        self.setup = setup.with_profiles(!unreadable);
    }

    /// Whether kanshi sets up `setting`: kanshi sets up the displays and it is one of theirs.
    pub fn kanshi_sets_up(&self, setting: &Setting) -> bool {
        self.setup.is_kanshi() && setting.sets_up_display()
    }

    /// Whether a setting of the displays changed since they were last remembered.
    pub fn touched_displays(&self) -> bool {
        self.touched
    }

    /// Notes that `setting` changed, so the displays are remembered at the next save if it is
    /// one of theirs.
    pub fn touched(&mut self, setting: &Setting) {
        if setting.sets_up_display() {
            self.touched = true;
        }
    }

    /// Notes `problem`, to be told at [`Session::take_problem`].
    pub(crate) fn note_problem(&mut self, problem: Text) {
        self.problem = Some(problem);
    }

    /// What went wrong with the remembered displays or kanshi's files since last asked.
    pub fn take_problem(&mut self) -> Option<Text> {
        self.problem.take()
    }

    /// What the part does before the generated files are written: remembers the displays and
    /// keeps kanshi's file.
    pub(crate) async fn before_write(&mut self, live: &mut Live<'_>) {
        self.remember_displays(live).await;
        self.keep_kanshi_file(live).await;
    }

    /// After a change of the placement of the workspaces: kanshi's profiles are written again
    /// (they run the hook only while it places) and the workspaces are placed now. Best effort:
    /// the hook places them again when sway starts or reloads.
    pub(crate) async fn placement_changed(&mut self, live: &mut Live<'_>) {
        self.write_profiles_for_kanshi(live).await;
        repeated_later(self.place_now(live).await);
    }

    /// While kanshi sets up the displays: has the file of ours for kanshi there and saying what
    /// the remembered displays do, whatever changed or didn't. kanshi rejects its whole config
    /// over an include it can't find, so the file must be there before anything else works, also
    /// when no display was ever set up here; and one that someone emptied is filled again.
    pub(crate) async fn keep_kanshi_file(&mut self, live: &mut Live<'_>) {
        if !self.setup.is_kanshi() {
            return;
        }
        let places = crate::outputs::workspaces::Placing::of(live.state);
        let lid = crate::outputs::lid::is_on(live.state);
        let (Some(files), Some(profiles)) = (self.kanshi_files.as_ref(), self.profiles.as_ref())
        else {
            return;
        };
        if let Some(problem) = Self::write_kanshi(Some(files), profiles, places, lid).await {
            self.problem = Some(problem);
            return;
        }
        // kanshi gave up over a missing file of ours: it can read its config now. Started once,
        // also where the user's config starts it (that is only at login).
        let ready = files.ours_is_written() && files.inclusion() == kanshi::Inclusion::Included;
        if self.kanshi_file_missing && ready {
            self.kanshi_file_missing = false;
            self.start_kanshi_once(live).await;
        }
    }

    /// Has sway start kanshi ([`kanshi::start`]), once per applier: a kanshi the user stopped,
    /// or one that ends at once, isn't started again and again.
    async fn start_kanshi_once(&mut self, live: &mut Live<'_>) {
        if self.kanshi_started {
            return;
        }
        if let Some(client) = live.client.as_deref_mut() {
            self.kanshi_started = kanshi::start(client).await;
        }
    }

    /// While kanshi sets up the displays: remembers how the connected ones are set up here (the
    /// stored values, and what they run with where nothing is stored) for their combination,
    /// writes the profiles for kanshi and has kanshi read them again. Not while a risky change
    /// waits (that isn't kept yet), nor without a session, nor for a combination other than the
    /// one the stored values were made for ([`Session::follow_combination`]). Best effort: what
    /// can't be written is tried again at the next save.
    pub(crate) async fn remember_displays(&mut self, live: &mut Live<'_>) {
        if !self.setup.is_kanshi() || live.pending.is_some() || !self.touched {
            return;
        }
        self.reread_profiles();
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_mut())
        else {
            return;
        };
        let Ok(found) = client.outputs().await else {
            return;
        };
        let outputs = Outputs::new(&found);
        if self
            .combination
            .as_ref()
            .is_some_and(|combination| *combination != combination_of(&outputs))
        {
            return;
        }
        if let Some(profile) = Profile::stored(&outputs, live.state)
            && profiles.remember(profile)
            && let Err(error) = profiles.save_unblocked().await
        {
            self.problem = Some(
                Text::new(msg!("the displays can't be remembered in {file}: {error}"))
                    .arg("file", profiles.path().display())
                    .arg("error", error),
            );
            return;
        }
        self.problem = Self::write_kanshi(
            self.kanshi_files.as_ref(),
            profiles,
            crate::outputs::workspaces::Placing::of(live.state),
            crate::outputs::lid::is_on(live.state),
        )
        .await;
        // The generated config starts kanshi, but it doesn't run yet (the displays are set up
        // here for the first time): sway starts it now, so the arrangement doesn't wait for the
        // next login to come back with the displays.
        let starts = matches!(self.setup, Displays::Kanshi { start: true });
        if self.problem.is_none() && starts {
            self.start_kanshi_once(live).await;
        }
        // Written: nothing more to remember until a setting of the displays changes; else tried
        // again at the next save.
        self.touched = self.problem.is_some();
    }

    /// While kanshi sets up the displays: has the stored values of the displays follow the
    /// combination that is connected, so the page shows what kanshi set up. When the
    /// combination changes, the values of its profile take the place of what was stored for the
    /// displays (for a combination never set up here: what the displays run with now), and the
    /// values of displays that aren't connected are removed. Until a setting of the displays
    /// changes here, the values keep following the combination's profile, or what the displays
    /// run with. Nothing is sent: kanshi sets the displays up. Not while a risky change waits.
    /// Returns whether the stored values changed.
    ///
    /// # Errors
    ///
    /// The IPC errors of asking sway, and [`DisplaysError::State`] if a value can't be stored.
    pub async fn follow_combination(&mut self, live: &mut Live<'_>) -> Result<bool, DisplaysError> {
        if !self.setup.is_kanshi() || live.pending.is_some() {
            return Ok(false);
        }
        let Some(client) = live.client.as_deref_mut() else {
            return Ok(false);
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(DisplaysError::Ipc)?);
        let session = client.socket().display().to_string();
        let combination = combination_of(&outputs);
        if combination.is_empty() {
            return Ok(false);
        }
        if self.combination.as_ref() == Some(&combination) {
            // Changed here, or long enough after the combination came that kanshi has set it up:
            // a change from elsewhere (`swaymsg`) is left as it is, as without kanshi.
            let settled = self
                .combination_since
                .is_none_or(|since| since.elapsed() > FOLLOW_TIME);
            if self.touched || settled {
                return Ok(false);
            }
        } else {
            self.combination_since = Some(Instant::now());
            // A change made here for the displays connected before, not remembered yet (the
            // combination changed within the delay before saving): remembered for theirs now,
            // before the values follow the new one.
            let before = self.combination.replace(combination.clone());
            if let Some(before) = before.filter(|_| self.touched) {
                self.remember_combination(live, &before).await;
            }
            self.touched = false;
        }
        let names: Vec<&str> = combination.iter().map(String::as_str).collect();
        // Only a combination whose displays were set up here: for one with only a placement of
        // its workspaces, what sets them up (a profile of the user's) is what runs.
        let profile = self
            .profiles
            .as_ref()
            .and_then(|profiles| profiles.arranged(&names))
            .cloned()
            .or_else(|| Profile::capture_in(&outputs, &session));
        let Some(profile) = profile else {
            return Ok(false);
        };
        let mut changed = false;
        let stale: Vec<(&'static str, String)> = live
            .state
            .entries()
            .into_iter()
            .filter(|entry| entry.setting.sets_up_display())
            .filter_map(|entry| Some((entry.setting.key(), entry.device?.to_owned())))
            .filter(|(_, device)| !combination.contains(device))
            // Only what a remembered combination holds: it comes back with it. The values of a
            // display set up before kanshi did it stay.
            .filter(|(_, device)| {
                self.profiles.as_ref().is_some_and(|profiles| {
                    profiles
                        .iter()
                        .any(|profile| profile.combination().contains(&device.as_str()))
                })
            })
            .collect();
        for (key, device) in &stale {
            changed |= live.state.reset(key, Some(device))?;
        }
        for (name, setup) in profile.outputs() {
            let values = setup.values();
            for key in [ENABLED, MODE, POSITION, SCALE, TRANSFORM] {
                let wanted = values
                    .iter()
                    .find(|(wanted, _)| *wanted == key)
                    .map(|(_, value)| value);
                match wanted {
                    Some(value) if live.state.get(key, Some(name)) != Some(value) => {
                        live.state.set(key, Some(name), value.clone(), None)?;
                        changed = true;
                    }
                    Some(_) => {}
                    None => changed |= live.state.reset(key, Some(name))?,
                }
            }
        }
        // Not saved for this alone: the values come back whenever the app follows again, and a
        // save per dock and undock would push the user's own changes out of the history.
        if changed {
            live.waiting.settle(live.state);
        }
        Ok(changed)
    }

    /// Remembers the stored values of the displays `names`, a combination that isn't connected
    /// any more, for that combination, and writes the profiles for kanshi. Best effort, like
    /// [`Session::remember_displays`].
    async fn remember_combination(&mut self, live: &mut Live<'_>, names: &[String]) {
        self.reread_profiles();
        let Some(profiles) = &mut self.profiles else {
            return;
        };
        let Some(profile) = Profile::stored_for(names, live.state) else {
            return;
        };
        if profiles.remember(profile)
            && let Err(error) = profiles.save_unblocked().await
        {
            self.problem = Some(
                Text::new(msg!("the displays can't be remembered in {file}: {error}"))
                    .arg("file", profiles.path().display())
                    .arg("error", error),
            );
            return;
        }
        self.problem = Self::write_kanshi(
            self.kanshi_files.as_ref(),
            profiles,
            crate::outputs::workspaces::Placing::of(live.state),
            crate::outputs::lid::is_on(live.state),
        )
        .await;
    }

    /// Reads the remembered displays again: `sway-things hook mirror`, run by kanshi, may have
    /// noted something in them since (the workspaces a picture took along), which a save from
    /// what was read before would drop. Kept as they are if the file can't be read now.
    fn reread_profiles(&mut self) {
        let fresh = self
            .profiles
            .as_ref()
            .and_then(|profiles| Profiles::load(profiles.path()).ok());
        if let Some(fresh) = fresh {
            self.profiles = Some(fresh);
        }
    }

    /// Writes the profiles for kanshi and has kanshi read them again, if anything changed.
    /// Returns what went wrong.
    async fn write_kanshi(
        files: Option<&KanshiFiles>,
        profiles: &Profiles,
        places: Option<crate::outputs::workspaces::Placing>,
        lid: bool,
    ) -> Option<Text> {
        files?
            .refresh(profiles, places, lid)
            .await
            .err()
            .map(|error| error.text())
    }

    /// Has the display `target` (by its name in the settings) show another one instead of its
    /// own content (`mirror`), or with `None` its own again, for the combination connected now.
    /// Saved at once, written for kanshi, and the mirrors are started or ended now.
    ///
    /// # Errors
    ///
    /// [`DisplaysError::NoSession`] without a session or profiles, and the IPC errors.
    pub async fn set_mirror(
        &mut self,
        live: &mut Live<'_>,
        target: &str,
        mirror: Option<crate::outputs::mirror::Mirror>,
    ) -> Result<(), DisplaysError> {
        self.reread_profiles();
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_mut())
        else {
            return Err(DisplaysError::NoSession {
                key: "displays.mirror",
            });
        };
        let programs = &self.programs;
        let outputs = Outputs::new(&client.outputs().await.map_err(DisplaysError::Ipc)?);
        let Some(captured) = Profile::stored(&outputs, live.state) else {
            return Ok(());
        };
        let combination: Vec<String> = captured
            .combination()
            .into_iter()
            .map(str::to_owned)
            .collect();
        // Where the display stands among the others, to go back to from apart.
        let place = captured
            .outputs()
            .find(|(name, _)| *name == target)
            .and_then(|(_, setup)| setup.position);
        let names: Vec<&str> = combination.iter().map(String::as_str).collect();
        // A picture is set up here with the displays: the combination is arranged here from now
        // on, also where only the placement of its workspaces was.
        if profiles.arranged(&names).is_none() {
            profiles.remember(captured);
        }
        let gone = !names.contains(&target);
        let ending = mirror.is_none();
        // The workspaces that left the display when its picture started, to give back.
        let session = client.socket().display().to_string();
        let given_back = profiles
            .of(&names)
            .map(|profile| profile.gathered(target, &session))
            .filter(|_| ending)
            .unwrap_or_default();
        let set = profiles
            .of_mut(&names)
            .is_some_and(|profile| profile.set_mirror(target, mirror.clone()));
        if !set {
            // A display that went meanwhile shows nothing to end.
            if gone && ending {
                return Ok(());
            }
            return Err(DisplaysError::Mirror);
        }
        // The workspaces of a display that shows another one's picture go to that one first, so
        // they stay within reach; noted (and saved before kanshi reads the profiles again and runs
        // its own hook), so they come back. Best effort, like the mirror itself.
        repeated_later(crate::outputs::mirror::gather_workspaces(client, programs, profiles).await);
        // Saved onto the file as it is now: kanshi's hook may have noted workspaces in it while
        // sway was asked.
        let noted = profiles
            .of(&names)
            .map(|profile| profile.gathered(target, &session))
            .unwrap_or_default();
        if let Ok(mut fresh) = Profiles::load(profiles.path()) {
            if fresh.of(&names).is_none()
                && let Some(profile) = profiles.of(&names)
            {
                fresh.remember(profile.clone());
            }
            if let Some(profile) = fresh.of_mut(&names) {
                profile.set_mirror(target, mirror);
                profile.note_gathered(target, &noted, &session);
            }
            *profiles = fresh;
        }
        let path = profiles.path().to_owned();
        profiles
            .save_unblocked()
            .await
            .map_err(|source| DisplaysError::Write { path, source })?;
        self.problem = Self::write_kanshi(
            self.kanshi_files.as_ref(),
            profiles,
            crate::outputs::workspaces::Placing::of(live.state),
            crate::outputs::lid::is_on(live.state),
        )
        .await;
        // The picture doesn't take the focus when it starts (the generated config says so from
        // the next reload of sway on).
        repeated_later(
            client
                .run(&crate::outputs::mirror::no_focus_command())
                .await,
        );
        // Idempotent: kanshi's own `hook mirror` after the reload changes nothing more.
        let mut problems = Vec::new();
        repeated_later(
            crate::outputs::mirror::apply_keeping_focus(
                client,
                programs,
                profiles,
                &outputs,
                &mut problems,
            )
            .await,
        );
        self.problem = self.problem.take().or_else(|| problems.pop());
        // Its own content again: its workspaces come back.
        if ending {
            repeated_later(
                crate::outputs::mirror::give_back_workspaces(client, target, &given_back, place)
                    .await,
            );
        }
        // No workspace named after a picture that ended stays behind on its display.
        repeated_later(crate::outputs::mirror::leave_ended(client, programs, profiles).await);
        self.place_anew(live).await;
        Ok(())
    }

    /// Places the workspaces anew after a display takes them again, or no longer. sway keeps the
    /// lists of displays it was told before until it reloads, so the workspaces that aren't open
    /// follow then.
    async fn place_anew(&mut self, live: &mut Live<'_>) {
        if crate::outputs::workspaces::Rule::of(live.state).places() {
            repeated_later(self.place_now(live).await);
            if let Some(setting) = live
                .state
                .registry()
                .get(crate::registry::workspaces::PLACEMENT)
            {
                let was = live.state.get(setting.key(), None).cloned();
                live.wait_for_reload(setting, None, was);
            }
        }
    }

    /// Starts a picture again that the combination connected now asks for but that doesn't run
    /// (its `wl-mirror` crashed or its window was closed), as [`crate::outputs::mirror::heal`];
    /// the app calls it when it opens and when displays come and go. Nothing happens while
    /// every picture runs. Says how many pictures it started.
    ///
    /// # Errors
    ///
    /// The IPC errors of asking sway and of the commands.
    pub async fn heal_mirrors(&mut self, live: &mut Live<'_>) -> Result<usize, DisplaysError> {
        self.reread_profiles();
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_mut())
        else {
            return Ok(0);
        };
        let mut problems = Vec::new();
        let started = crate::outputs::mirror::heal(client, &self.programs, profiles, &mut problems)
            .await
            .map_err(DisplaysError::Ipc);
        if let Some(problem) = problems.into_iter().next() {
            self.problem = Some(problem);
        }
        started
    }

    /// Forgets everything set here for the displays connected now, while kanshi sets them up:
    /// their stored values (the risky ones too), the profile of their combination with its
    /// pictures and its placement of the workspaces. kanshi's file is written without it and
    /// kanshi reads it again, so what set the displays up before Sway Things did applies again:
    /// a profile of the user's own for these displays, or what the displays run with. The
    /// pictures end and their workspaces come back. Says whether anything was forgotten.
    ///
    /// # Errors
    ///
    /// [`DisplaysError::PendingChange`] while a risky change waits, the IPC errors, and the errors
    /// of writing.
    pub async fn forget_displays(
        &mut self,
        live: &mut Live<'_>,
        access: &WriteAccess,
    ) -> Result<bool, DisplaysError> {
        if let Some(key) = live.pending {
            return Err(DisplaysError::PendingChange { key });
        }
        self.reread_profiles();
        let places = crate::outputs::workspaces::Placing::of(live.state);
        let lid = crate::outputs::lid::is_on(live.state);
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_mut())
        else {
            return Ok(false);
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(DisplaysError::Ipc)?);
        let connected: Vec<String> = outputs
            .iter()
            .filter(|output| output.is_connected())
            .map(|output| output.identifier().to_owned())
            .collect();
        let names: Vec<&str> = connected.iter().map(String::as_str).collect();
        let session = client.socket().display().to_string();
        // The workspaces each picture took along, to give back, and where its display stood.
        let pictures: Vec<Picture> = profiles
            .of(&names)
            .map(|profile| {
                profile
                    .outputs()
                    .filter(|(_, setup)| setup.mirror.is_some())
                    .map(|(name, setup)| {
                        (
                            name.to_owned(),
                            profile.gathered(name, &session),
                            setup.position,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut forgotten = profiles.forget(&names);
        if forgotten {
            let path = profiles.path().to_owned();
            profiles
                .save_unblocked()
                .await
                .map_err(|source| DisplaysError::Write { path, source })?;
        }
        // The stored values of these displays, whatever they are for.
        let stored: Vec<(&'static str, String)> = live
            .state
            .entries()
            .into_iter()
            .filter(|entry| entry.setting.sets_up_display())
            .filter_map(|entry| Some((entry.setting.key(), entry.device?.to_owned())))
            .filter(|(_, device)| connected.contains(device))
            .collect();
        for (key, device) in stored {
            forgotten |= live.state.reset(key, Some(&device))?;
        }
        let saved = live.state.save_unblocked(access).await;
        saved.map_err(DisplaysError::State)?;
        // Nothing made here is kept for this combination: it is read from the displays again
        // when it comes back.
        self.combination = None;
        self.touched = false;
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_ref())
        else {
            return Ok(forgotten);
        };
        // The pictures end, their displays go back among the others and take their workspaces.
        repeated_later(
            crate::outputs::mirror::apply_unblocked(&self.programs, profiles, &outputs).await,
        );
        for (target, gathered, place) in &pictures {
            repeated_later(
                crate::outputs::mirror::give_back_workspaces(client, target, gathered, *place)
                    .await,
            );
        }
        repeated_later(crate::outputs::mirror::leave_ended(client, &self.programs, profiles).await);
        // kanshi reads the file without the profile: another one that matches applies.
        self.problem = Self::write_kanshi(self.kanshi_files.as_ref(), profiles, places, lid).await;
        if let Some(client) = live.client.as_deref_mut() {
            repeated_later(crate::outputs::ensure_one_on(client).await);
        }
        Ok(forgotten)
    }

    /// kanshi's files, if kanshi is installed (not for an applier made for tests).
    pub fn kanshi_files(&self) -> Option<&KanshiFiles> {
        self.kanshi_files.as_ref()
    }

    /// Uses `profiles` as the setups of the displays remembered per combination.
    #[cfg(test)]
    pub(crate) fn set_profiles(&mut self, profiles: Profiles) {
        self.profiles = Some(profiles);
    }

    /// Finds, starts and ends the pictures' `wl-mirror` processes through `programs`.
    #[cfg(test)]
    pub(crate) fn set_programs(&mut self, programs: crate::outputs::mirror::Programs) {
        self.programs = programs;
    }

    /// The setups of the displays remembered per combination, if they could be loaded.
    pub fn profiles(&self) -> Option<&Profiles> {
        self.profiles.as_ref()
    }

    /// Puts `workspace` on `display` (by its name in the settings) in the placement as it is now
    /// for the displays connected, and remembers that as their fixed placement, saved at once.
    /// Says whether the rule still has to become fixed (a change of the setting, which places
    /// the workspaces; the applier makes it); if it was fixed, the workspaces are placed now.
    ///
    /// # Errors
    ///
    /// [`DisplaysError::NoSession`] without a session or profiles, a write error of `displays.toml`,
    /// and the errors of the change and the IPC.
    pub async fn fix_placement(
        &mut self,
        live: &mut Live<'_>,
        workspace: &str,
        display: &str,
    ) -> Result<bool, DisplaysError> {
        self.open_profiles(live);
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_mut())
        else {
            return Err(DisplaysError::NoSession {
                key: crate::registry::workspaces::PLACEMENT,
            });
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(DisplaysError::Ipc)?);
        // The move is made on the placement as it is now, so moves made one after the other
        // all count, however fast they come.
        let rule = crate::outputs::workspaces::Rule::of(live.state);
        let mirrors = crate::outputs::workspaces::mirrored(Some(profiles), &outputs);
        let mut placement = crate::outputs::workspaces::place(
            if rule.places() {
                rule
            } else {
                crate::outputs::workspaces::Rule::RoundRobin
            },
            &outputs,
            &crate::outputs::workspaces::sequence(live.state, Some(profiles), &outputs),
            &mirrors,
            crate::outputs::workspaces::count(live.state),
            &crate::outputs::workspaces::fixed(Some(profiles), &outputs),
        );
        placement.insert(workspace.to_owned(), display.to_owned());
        let theirs = self.is_theirs(&outputs);
        let changed = self
            .change_profile(live, &outputs, theirs, |profile| {
                profile.set_workspaces(placement);
            })
            .await?;
        if !changed {
            return Ok(false);
        }
        // The rule becomes fixed, which places them; or it was, and a reload settles the
        // workspaces that aren't open (sway only appends to their displays).
        let fixed = Value::Choice("fixed".to_owned());
        if live.state.get(workspaces::PLACEMENT, None) == Some(&fixed) {
            self.write_profiles_for_kanshi(live).await;
            self.place_now(live).await?;
            if let Some(setting) = live.state.registry().get(workspaces::PLACEMENT) {
                live.wait_for_reload(setting, None, Some(fixed));
            }
            Ok(false)
        } else {
            Ok(true)
        }
    }

    /// Has the placement of the workspaces of the combination in `before` be the one from before it
    /// was fixed, saved at once. The rule, whose change places them, is a setting like any other.
    ///
    /// # Errors
    ///
    /// [`DisplaysError::Write`] for `displays.toml`.
    pub async fn restore_fixed(
        &mut self,
        live: &Live<'_>,
        before: &crate::outputs::workspaces::Chosen,
    ) -> Result<(), DisplaysError> {
        self.open_profiles(live);
        let Some(profiles) = self.profiles.as_mut() else {
            return Ok(());
        };
        let names: Vec<&str> = before.displays.iter().map(String::as_str).collect();
        let Some(profile) = profiles.of_mut(&names) else {
            return Ok(());
        };
        profile.set_workspaces(before.fixed.clone());
        let path = profiles.path().to_owned();
        profiles
            .save_unblocked()
            .await
            .map_err(|source| DisplaysError::Write { path, source })
    }

    /// Makes the display `name` number `number` of those connected now, and gives its number to the
    /// one that had this one; remembered for the combination, saved at once. Workspaces
    /// that are placed by the numbers follow. Says whether anything changed.
    ///
    /// # Errors
    ///
    /// [`DisplaysError::NoSession`] without a session or profiles, a write error of `displays.toml`,
    /// and the errors of the IPC.
    pub async fn set_number(
        &mut self,
        live: &mut Live<'_>,
        name: &str,
        number: usize,
    ) -> Result<bool, DisplaysError> {
        self.change_order(live, |now, _| {
            crate::outputs::workspaces::renumbered(now, name, number)
        })
        .await
    }

    /// Forgets the numbers chosen for the displays connected now, which are numbered from left to
    /// right again; saved at once. Workspaces that are placed by the numbers follow. Says whether
    /// anything changed.
    ///
    /// # Errors
    ///
    /// Those of [`Session::set_number`].
    pub async fn reset_numbers(&mut self, live: &mut Live<'_>) -> Result<bool, DisplaysError> {
        self.change_order(live, |_, chosen| (!chosen.is_empty()).then(Vec::new))
            .await
    }

    /// Has `change` say the order of the numbers of the displays connected now, from the one now and
    /// the one chosen, or `None` to leave it. Says whether it changed.
    async fn change_order(
        &mut self,
        live: &mut Live<'_>,
        change: impl FnOnce(&[String], &[String]) -> Option<Vec<String>>,
    ) -> Result<bool, DisplaysError> {
        use crate::outputs::workspaces::{Order, Rule, numbered, order};
        self.open_profiles(live);
        let (Some(client), Some(profiles)) = (live.client.as_deref_mut(), self.profiles.as_ref())
        else {
            return Err(DisplaysError::NoSession { key: ENABLED });
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(DisplaysError::Ipc)?);
        let chosen = order(Some(profiles), &outputs);
        let now: Vec<String> = numbered(&outputs, &chosen)
            .into_iter()
            .filter(|output| output.is_connected())
            .map(|output| output.identifier().to_owned())
            .collect();
        let Some(order) = change(&now, &chosen) else {
            return Ok(false);
        };
        let theirs = self.is_theirs(&outputs);
        let changed = self
            .change_profile(live, &outputs, theirs, |profile| {
                profile.set_order(order);
            })
            .await?;
        if changed && Rule::of(live.state).places() && Order::of(live.state) == Order::Number {
            self.write_profiles_for_kanshi(live).await;
            self.place_now(live).await?;
            // sway only appends to the displays of a workspace: a reload settles those that aren't
            // open.
            let rule = live.state.get(workspaces::PLACEMENT, None).cloned();
            if let Some(setting) = live.state.registry().get(workspaces::PLACEMENT) {
                live.wait_for_reload(setting, None, rule);
            }
        }
        Ok(changed)
    }

    /// Reads what is remembered of the displays again. Without a file yet, one is made with the
    /// next change; one that can't be read stays as it is.
    fn open_profiles(&mut self, live: &Live<'_>) {
        self.reread_profiles();
        let path = live.state.paths().displays();
        if self.profiles.is_none() && !path.exists() {
            self.profiles = Some(Profiles::empty(path));
        }
    }

    /// Whether a profile of the user's own for kanshi sets `outputs` up.
    fn is_theirs(&self, outputs: &Outputs) -> bool {
        self.kanshi_files
            .as_ref()
            .is_some_and(|files| files.sets_up(outputs))
    }

    /// Lets `change` change what is remembered for the combination of `outputs`, and saves it. One
    /// seen for the first time is remembered as its displays are set up, so that a profile of ours
    /// brings the change back with them, but without them if a profile of the user's own sets them
    /// up (`theirs`), so that it stays what does. Says whether there is such a combination.
    async fn change_profile(
        &mut self,
        live: &Live<'_>,
        outputs: &Outputs,
        theirs: bool,
        change: impl FnOnce(&mut Profile),
    ) -> Result<bool, DisplaysError> {
        let Some(profiles) = self.profiles.as_mut() else {
            return Ok(false);
        };
        let Some(stored) = Profile::stored(outputs, live.state) else {
            return Ok(false);
        };
        let known = profiles.of(&stored.combination()).cloned();
        let mut profile = known.unwrap_or_else(|| {
            if theirs {
                stored.placement_only()
            } else {
                stored
            }
        });
        change(&mut profile);
        profiles.replace(profile);
        let path = profiles.path().to_owned();
        profiles
            .save_unblocked()
            .await
            .map_err(|source| DisplaysError::Write { path, source })?;
        Ok(true)
    }

    /// Writes kanshi's profiles again, after the placement of the workspaces changed: they run
    /// the hook only while it places.
    pub(crate) async fn write_profiles_for_kanshi(&mut self, live: &mut Live<'_>) {
        if let Some(profiles) = &self.profiles {
            let places = crate::outputs::workspaces::Placing::of(live.state);
            let lid = crate::outputs::lid::is_on(live.state);
            self.problem =
                Self::write_kanshi(self.kanshi_files.as_ref(), profiles, places, lid).await;
        }
    }

    /// Puts the workspaces on the displays connected now as the Workspaces page says
    /// ([`crate::outputs::workspaces::apply`]). Nothing without a session.
    ///
    /// # Errors
    ///
    /// The IPC errors.
    pub async fn place_now(&mut self, live: &mut Live<'_>) -> Result<(), DisplaysError> {
        let Some(client) = live.client.as_deref_mut() else {
            return Ok(());
        };
        // Noted as the hook does: until sway reloads, which the change only offers, it keeps what
        // it is told here too.
        let session = client.socket().display().to_string();
        let note = Declared::path_in(&session);
        let turn = match &note {
            Some(path) => Turn::wait(path).await,
            None => None,
        };
        let mut declared = note
            .as_deref()
            .map(|path| Declared::load(path, &session))
            .unwrap_or_default();
        let placed = crate::outputs::workspaces::apply(
            client,
            live.state,
            self.profiles.as_ref(),
            &mut declared,
        )
        .await;
        if let Some(path) = &note {
            declared.store(path, &session);
        }
        drop(turn);
        placed.map(drop).map_err(DisplaysError::Ipc)
    }
}

/// A display that showed a picture: its name in the settings, the workspaces the picture took
/// along, and where the display stood among the others.
type Picture = (String, Vec<String>, Option<(i32, i32)>);

/// How long after a combination of displays came the stored values follow what the displays
/// run with, while kanshi sets them up.
const FOLLOW_TIME: Duration = Duration::from_secs(10);

/// The names of the connected displays of `outputs`, sorted: their combination.
fn combination_of(outputs: &Outputs) -> Vec<String> {
    let mut names: Vec<String> = outputs
        .iter()
        .filter(|output| output.is_connected())
        .map(|output| output.identifier().to_owned())
        .collect();
    names.sort_unstable();
    names
}

/// The displays' part with what it may use of the applier, for the pages' operations
/// (`applier.sessions_mut().displays()`).
#[derive(Debug)]
pub struct DisplaySync<'a> {
    session: &'a mut Session,
    live: Live<'a>,
}

impl<'a> DisplaySync<'a> {
    /// The part `session` on `live`.
    pub fn new(session: &'a mut Session, live: Live<'a>) -> Self {
        Self { session, live }
    }

    /// The part itself, to read or set up.
    pub fn session(&mut self) -> &mut Session {
        self.session
    }

    /// [`Session::follow_combination`].
    ///
    /// # Errors
    ///
    /// As [`Session::follow_combination`].
    pub async fn follow_combination(&mut self) -> Result<bool, DisplaysError> {
        self.session.follow_combination(&mut self.live).await
    }

    /// Runs the hook of the displays `hook` in this session, with the settings files and
    /// kanshi's files the part has, as generated config runs it for the user
    /// ([`super::hooks::run`]). Nothing without a session.
    ///
    /// # Errors
    ///
    /// Those of the hook. What couldn't be done on the side is added to `problems`.
    pub async fn run_hook(
        &mut self,
        hook: crate::command::Hook,
        problems: &mut Vec<Text>,
    ) -> Result<super::hooks::Ran, IpcError> {
        let env = super::hooks::HookEnv {
            paths: Some(self.live.state.paths().clone()),
            kanshi: self.session.kanshi_files().cloned(),
            ask_lid: super::lid::unknown,
            programs: self.session.programs.clone(),
            started: false,
            declared: None,
            lid_note: super::lid::note_path(),
        };
        let Some(client) = self.live.client.as_deref_mut() else {
            return Ok(super::hooks::Ran::Done);
        };
        super::hooks::run_on(client, hook, &env, problems).await
    }

    /// [`Session::set_mirror`].
    ///
    /// # Errors
    ///
    /// As [`Session::set_mirror`].
    pub async fn set_mirror(
        &mut self,
        target: &str,
        mirror: Option<super::mirror::Mirror>,
    ) -> Result<(), DisplaysError> {
        self.session
            .set_mirror(&mut self.live, target, mirror)
            .await
    }

    /// [`Session::heal_mirrors`].
    ///
    /// # Errors
    ///
    /// As [`Session::heal_mirrors`].
    pub async fn heal_mirrors(&mut self) -> Result<usize, DisplaysError> {
        self.session.heal_mirrors(&mut self.live).await
    }

    /// Makes the display `name` number `number`: [`Session::set_number`].
    ///
    /// # Errors
    ///
    /// Those of [`Session::set_number`].
    pub async fn set_number(&mut self, name: &str, number: usize) -> Result<bool, DisplaysError> {
        self.session.set_number(&mut self.live, name, number).await
    }

    /// Numbers the displays from left to right again: [`Session::reset_numbers`].
    ///
    /// # Errors
    ///
    /// Those of [`Session::reset_numbers`].
    pub async fn reset_numbers(&mut self) -> Result<bool, DisplaysError> {
        self.session.reset_numbers(&mut self.live).await
    }

    /// [`Session::restore_fixed`].
    ///
    /// # Errors
    ///
    /// Those of [`Session::restore_fixed`].
    pub async fn restore_fixed(
        &mut self,
        before: &super::workspaces::Chosen,
    ) -> Result<(), DisplaysError> {
        self.session.restore_fixed(&self.live, before).await
    }

    /// [`Session::place_now`].
    ///
    /// # Errors
    ///
    /// As [`Session::place_now`].
    pub async fn place_now(&mut self) -> Result<(), DisplaysError> {
        self.session.place_now(&mut self.live).await
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use async_io::block_on;

    use super::Session;
    use crate::ipc::stand_in::with_outputs;
    use crate::live::{Live, Waiting};
    use crate::outputs::profiles::Profiles;
    use crate::paths::Paths;
    use crate::registry::output::{ENABLED, MODE};
    use crate::registry::{Registry, Value};
    use crate::state::State;
    use crate::sway_outputs::Displays;

    /// A laptop panel on its own, as sway 1.10 reports it.
    const PANEL: &str = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
       "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
       "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}}
    ]"#;

    #[test]
    fn the_stored_values_follow_a_combination_never_set_up_here_without_an_applier() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.toml"), "version = 1\n").unwrap();
        let paths = Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = State::load(Registry::builtin(), paths);
        let mut session = Session::default();
        session.set_profiles(Profiles::empty(&dir.path().join("displays.toml")));
        session.set_setup(Displays::Kanshi { start: false });
        let sway = with_outputs(&[PANEL]);
        let mut client = sway.connect();
        let mut waiting = Waiting::default();
        let mut follow = |session: &mut Session, state: &mut State| {
            let mut live = Live {
                client: Some(&mut client),
                state,
                waiting: &mut waiting,
                pending: None,
                generated: dir.path(),
            };
            block_on(session.follow_combination(&mut live)).unwrap()
        };

        // What the panel runs with is stored for it, and nothing is sent: kanshi sets it up.
        assert!(follow(&mut session, &mut state));
        assert_eq!(state.get(ENABLED, Some("A B C")), Some(&Value::Bool(true)));
        assert!(state.get(MODE, Some("A B C")).is_some());
        assert_eq!(sway.commands(), [] as [&str; 0]);
        // The same combination again: nothing more changes.
        assert!(!follow(&mut session, &mut state));
    }

    /// Two displays, the first one a little further left.
    const TWO: &str = r#"[
      {"name": "DP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "1", "modes": [], "rect": {"x": 0, "y": 0, "width": 2560, "height": 1440}},
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "2", "modes": [], "rect": {"x": 320, "y": 1440, "width": 1920, "height": 1080}}
    ]"#;

    #[test]
    fn a_number_is_swapped_and_remembered_for_the_combination() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.toml"), "version = 1\n").unwrap();
        let paths = Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = State::load(Registry::builtin(), paths);
        let mut session = Session::default();
        let sway = with_outputs(&[TWO]);
        let mut client = sway.connect();
        let mut waiting = Waiting::default();
        let mut set = |name: &str, number| {
            let mut live = Live {
                client: Some(&mut client),
                state: &mut state,
                waiting: &mut waiting,
                pending: None,
                generated: dir.path(),
            };
            block_on(session.set_number(&mut live, name, number)).unwrap()
        };
        assert!(set("A B 2", 1));
        assert!(!set("A B 2", 1), "it is that number already");
        assert!(!set("A B 2", 3), "there is no such number");
        assert!(!set("C D 9", 1), "it isn't connected");
        let mut stored = Profiles::load(&dir.path().join("displays.toml")).unwrap();
        let names = ["A B 1", "A B 2"];
        let order = stored.of(&names).unwrap().order().to_vec();
        assert_eq!(order, ["A B 2", "A B 1"]);
        let mut reset = || {
            let mut live = Live {
                client: Some(&mut client),
                state: &mut state,
                waiting: &mut waiting,
                pending: None,
                generated: dir.path(),
            };
            block_on(session.reset_numbers(&mut live)).unwrap()
        };
        assert!(reset());
        assert!(!reset(), "nothing is chosen any more");
        let after = Profiles::load(&dir.path().join("displays.toml")).unwrap();
        assert_eq!(after.of(&names).unwrap().order(), [] as [&str; 0]);
        // What is remembered of the displays later leaves the numbers as they are.
        let outputs = crate::sway_outputs::Outputs::from_reply(TWO);
        stored.remember(crate::outputs::profiles::Profile::capture(&outputs).unwrap());
        assert_eq!(stored.of(&names).unwrap().order(), order);
        stored.forget(&names);
        assert_eq!(stored.of(&names).unwrap().order(), order);
        assert!(stored.arranged(&names).is_none());
    }

    #[test]
    fn nothing_follows_while_a_risky_change_waits_or_sway_sets_up_the_displays() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("settings.toml"), "version = 1\n").unwrap();
        let paths = Paths::new(dir.path(), dir.path(), "host").unwrap();
        let mut state = State::load(Registry::builtin(), paths);
        let sway = with_outputs(&[PANEL]);
        let mut client = sway.connect();
        let mut waiting = Waiting::default();
        for (setup, pending) in [
            (Displays::Sway, None),
            (Displays::Kanshi { start: false }, Some(ENABLED)),
        ] {
            let mut session = Session::default();
            session.set_setup(setup);
            let mut live = Live {
                client: Some(&mut client),
                state: &mut state,
                waiting: &mut waiting,
                pending,
                generated: dir.path(),
            };
            assert!(!block_on(session.follow_combination(&mut live)).unwrap());
        }
        assert_eq!(state.get(ENABLED, Some("A B C")), None);
    }
}
