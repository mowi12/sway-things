// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changing a setting end to end: in the running session, in the settings files and in the
//! generated sway config.
//!
//! An [`Applier`] owns the [`State`] and, in a sway session, the connection to the compositor.
//! [`Applier::set`] and [`Applier::reset`] check the change, send the commands over IPC and update
//! the state in memory. [`Applier::persist`] saves the settings files, generates the sway config
//! files and writes them. The command line calls it right after a change; the app waits until
//! [`Applier::save_due`], so dragging a slider saves once.
//!
//! Every change needs the [`WriteAccess`] of an active
//! [`IncludeStatus`](crate::include::IncludeStatus), so nothing changes while the user's sway
//! config doesn't include the generated files.
//!
//! ```no_run
//! use sway_things_core::apply::Applier;
//! use sway_things_core::generate::Locations;
//! use sway_things_core::include::IncludeStatus;
//! use sway_things_core::registry::{Registry, Value};
//! use sway_things_core::paths::Paths;
//! use sway_things_core::state::State;
//! use sway_things_core::sway_config::{Disk, default_path};
//!
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! let locations = Locations::from_env()?;
//! let status = IncludeStatus::detect(default_path(&Disk).as_deref(), &Disk, &locations);
//! let access = status.write_access()?;
//!
//! let state = State::load(Registry::builtin(), Paths::from_env()?);
//! let mut applier = Applier::connect(state, locations).await?;
//! let applied = applier.set("windows.gaps.inner", None, Value::Integer(8), &access).await?;
//! println!("{:?}", applied.effect);
//! let persisted = applier.persist(&[], &access).await?;
//! assert!(persisted.is_complete());
//! # Ok(())
//! # }
//! ```

/// The [`Live`] an applier lends its stateful parts, made of its own fields, which stay
/// borrowed apart from `sessions`.
macro_rules! live {
    ($applier:expr) => {
        crate::live::Live {
            client: $applier.client.as_mut(),
            state: &mut $applier.state,
            waiting: &mut $applier.waiting,
            pending: $applier.pending.as_ref().map(crate::apply::Pending::key),
            generated: $applier.locations.directory(),
        }
    };
}

#[cfg(test)]
mod bench;
mod error;
mod page;
mod risky;
#[cfg(test)]
mod tests;
mod together;
mod view;
mod whole;

use crate::live::{Until, Waiting};
use crate::participant::{self, Done, FollowUp};
pub use error::ApplyError;
pub use page::{PageReset, PageResetErrors, StoredValue, resets_to_users_line};
pub use risky::{Countdown, Pending, Trial, Tried, TriedValue, Whole, safety_net_timeout};
pub use view::{InEffect, in_effect};

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::command::{SwayCmd, Target};
use crate::conflict;
use crate::generate::{self, GeneratedFile, Locations, Outcome, Report, SwayValidator, Validate};
use crate::gsettings::{self, GSettingsError, GSettingsStore, Gio, NoGSettings};
use crate::i18n::Text;
use crate::include::{IncludeStatus, MainConfig, WriteAccess};
use crate::ipc::{Client, Compositor, IpcError, Unmet};
use crate::paths::{Layer, Paths};
use crate::registry::look::{STYLE, follows_the_time};
use crate::registry::{
    Apply, ConfigFile, Registry, Scope, Setting, SwayMapping, Value, Values, workspaces,
};
use crate::state::{ChangedKey, Changes, State, StateError};
use crate::sway_outputs::Outputs;

/// How long the app waits after the last change before it saves, so a burst of changes (a slider
/// being dragged) is saved once.
pub const SAVE_DELAY: Duration = Duration::from_millis(500);

/// How a change takes or took effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// The running session was changed with these commands, as sent.
    Live {
        /// The commands, as sent over IPC.
        commands: Vec<String>,
    },
    /// There is no session to change. The value is in effect once sway loads the generated files.
    NoSession,
    /// sway only honors the setting while it loads its config: the value is in effect after a
    /// `reload` ([`command::reload`](crate::command::reload)), which the caller runs when it
    /// suits. A risky setting that changed in the settings files is reported like this too,
    /// because it is never applied live without the safety net.
    AfterReload,
    /// The tool behind the setting has to reload its config.
    AfterToolReload,
    /// The value is in effect after the next login.
    AfterRelogin,
    /// The setting is a preference of Sway Things itself, and there is nothing to send to sway.
    Preference,
    /// A reset of a setting that wasn't stored: nothing changed.
    NotStored,
    /// The compositor doesn't support the setting, so nothing was sent. A reset still removes the
    /// stored value.
    Unsupported(Unmet),
}

/// What [`Applier::set`] or [`Applier::reset`] did. The settings files and the generated files
/// are written by [`Applier::persist`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// Whether the stored value changed.
    pub changed: bool,
    /// How the change takes effect.
    pub effect: Effect,
    /// The GSettings keys the change couldn't be copied to
    /// ([`gsettings`](crate::gsettings)). The change itself is made.
    pub not_copied: Vec<GSettingsError>,
}

/// What [`Applier::persist`] did.
#[derive(Debug)]
pub struct Persisted {
    /// Whether a settings file was written.
    pub saved: bool,
    /// What happened to each generated file.
    pub files: Report,
    /// The files of other programs that couldn't be written or deleted
    /// ([`crate::manifest`]): someone else's file, or one changed outside.
    pub others: Vec<crate::manifest::Problem>,
    /// What followed the files of other programs that changed
    /// ([`Participant::when_written`](crate::participant::Participant::when_written)): a
    /// service read them again. Best effort: a service that isn't there reads them when it
    /// starts.
    pub followed: Vec<Done>,
}

impl Persisted {
    /// Whether every generated file is in place with its new content.
    pub fn is_complete(&self) -> bool {
        self.problems().next().is_none()
    }

    /// The generated files that weren't written: changed outside (ask the user, then persist
    /// again with the file in `overwrite`), not generated by Sway Things, or rejected by sway.
    pub fn problems(&self) -> impl Iterator<Item = (ConfigFile, &Outcome)> {
        self.files
            .iter()
            .filter(|(_, outcome)| {
                matches!(
                    outcome,
                    Outcome::EditedOutside { .. } | Outcome::Foreign | Outcome::Invalid(_)
                )
            })
            .map(|(file, outcome)| (*file, outcome))
    }
}

/// What [`Applier::reload`] did.
#[derive(Debug)]
pub struct Reloaded {
    /// What changed in the settings files.
    pub changes: Changes,
    /// Each changed directive with how its new value takes effect, or why it couldn't be sent.
    /// Settings that are values of one directive are listed once, under the first changed key.
    pub applied: Vec<(ChangedKey, Result<Effect, ApplyError>)>,
    /// The GSettings keys the changes couldn't be copied to.
    pub not_copied: Vec<GSettingsError>,
}

/// The directives sent to the session with their effect, and the GSettings keys that couldn't be
/// copied, as in [`Reloaded`].
type Sent = (
    Vec<(ChangedKey, Result<Effect, ApplyError>)>,
    Vec<GSettingsError>,
);

/// Applies changes of settings: live, to the settings files and to the generated files.
#[derive(Debug)]
pub struct Applier<V = SwayValidator> {
    state: State,
    locations: Locations,
    validator: V,
    client: Option<Client>,
    compositor: Compositor,
    /// When the state last changed without being persisted.
    unsaved_since: Option<Instant>,
    /// How many saves in a row failed: the next try waits longer each time.
    failed_saves: u32,
    /// The risky change that waits to be kept or reverted.
    pending: Option<Pending>,
    /// The stored changes that wait for a reload of sway or the next login.
    waiting: Waiting,
    /// Where settings with a GSettings key are copied to.
    gsettings: Rc<dyn GSettingsStore>,
    /// The user's sway config, with the index of the first directive sway reads after the
    /// generated files: what a change of the bindings is worked out against, and what the
    /// follow-ups of a change read (a night light the config starts itself). `None` until
    /// [`Applier::follow`]; bindings then change with a reload.
    user_config: Option<IncludeStatus>,
    /// Whether [`Applier::after_change`] runs the follow-ups in the session: only for an
    /// applier of the user ([`Applier::open`]), so one made for tests starts and ends no
    /// program of the session it runs in.
    runs_follow_ups: bool,
    /// The follow-ups [`Applier::after_change`] ran last, one of each kind: one that would do
    /// the same again is left out, so a change of the fit of a picture leaves the collections'
    /// timers running.
    followed: Vec<crate::participant::FollowUp>,
    /// The XDG directories the files of other programs go to ([`crate::apps::files`],
    /// [`crate::environment`]); `None` for an applier made for tests, which writes none.
    apps_dirs: Option<crate::paths::Dirs>,
    /// The stateful parts of the features (the notification daemon), which work on a [`Live`]
    /// lent from the fields above; for an applier made for tests they write and ask nothing.
    sessions: crate::participant::Sessions,
}

/// What [`Applier::open`] made: an applier ready for every operation, and what it read to get
/// there.
#[derive(Debug)]
pub struct Opened {
    /// The applier, following [`Opened::status`] and the displays it found.
    pub applier: Applier<SwayValidator>,
    /// The include status of the user's main sway config.
    pub status: IncludeStatus,
    /// The main sway config: the one the running sway loaded, or without a session the one sway
    /// would find. The app watches it ([`crate::include::IncludeWatch::starting_from`]).
    pub main: MainConfig,
}

impl Applier<SwayValidator> {
    /// Loads this user's settings and connects like [`Applier::connect`], with the files in
    /// their usual places ([`Paths::from_env`], [`Locations::from_env`]), and makes the applier
    /// ready for every operation: it reads the [`IncludeStatus`] of the main sway config and
    /// follows it ([`Applier::follow`]), and generates for whoever sets up the displays
    /// ([`crate::sway_outputs::Displays::detect`]). The app and the command line start with this.
    ///
    /// # Errors
    ///
    /// [`ApplyError::Paths`] if the directories of the files can't be found, and the errors of
    /// [`Applier::connect`].
    pub async fn open() -> Result<Opened, ApplyError> {
        let paths = Paths::from_env().map_err(ApplyError::Paths)?;
        let locations = Locations::from_env().map_err(ApplyError::Paths)?;
        let state = State::load(Registry::builtin(), paths);
        let mut applier = Self::connect(state, locations).await?;
        applier.apps_dirs = crate::paths::Dirs::from_env();
        applier.runs_follow_ups = true;
        applier.sessions = crate::participant::Sessions::open(&applier.state).await;
        let main = match applier.client() {
            Some(client) => match client.version().await {
                Ok(version) if !version.loaded_config_file_name.is_empty() => {
                    MainConfig::Path(version.loaded_config_file_name.into())
                }
                _ => MainConfig::Default,
            },
            None => MainConfig::Default,
        };
        let (looked_up, locations) = (main.clone(), applier.locations().clone());
        let status = blocking::unblock(move || {
            IncludeStatus::detect_on_disk(looked_up.path().as_deref(), &locations)
        })
        .await;
        // While kanshi sets up the displays, no output lines of ours contradict it.
        applier
            .sessions
            .detect_displays(&status, &applier.locations);
        applier.follow(&status);
        let every: Vec<&str> = Registry::builtin().iter().map(Setting::key).collect();
        applier.followed = applier
            .follow_ups(&every)
            .into_iter()
            .filter(FollowUp::in_place_at_start)
            .collect();
        Ok(Opened {
            applier,
            status,
            main,
        })
    }

    /// An applier for this user: connected to the session in `$SWAYSOCK`, or without a session
    /// if there is none. Then the compositor to generate for is the installed `sway`. Settings
    /// with a GSettings key are copied to the user's GSettings ([`Gio`]).
    ///
    /// # Errors
    ///
    /// [`ApplyError::Ipc`] if sway runs but can't be talked to (also if it is too old), and
    /// [`ApplyError::NoCompositor`] if there is no session and no `sway` to ask either.
    pub async fn connect(state: State, locations: Locations) -> Result<Self, ApplyError> {
        let validator = SwayValidator::new();
        let mut applier = match Client::connect().await {
            Ok(client) => Self::with_session(state, locations, validator, client),
            Err(IpcError::NoSession | IpcError::NotRunning { .. }) => {
                let compositor = validator
                    .compositor()
                    .await
                    .map_err(|source| ApplyError::NoCompositor(Some(source)))?
                    .ok_or(ApplyError::NoCompositor(None))?;
                Self::without_session(state, locations, validator, compositor)
            }
            Err(error) => return Err(ApplyError::Ipc(error)),
        };
        applier.set_gsettings(Box::new(Gio));
        Ok(applier)
    }
}

impl<V: Validate> Applier<V> {
    /// An applier that changes the session of `client`. It copies nothing to GSettings until
    /// [`Applier::set_gsettings`] says where to.
    pub fn with_session(state: State, locations: Locations, validator: V, client: Client) -> Self {
        Self {
            compositor: client.compositor(),
            client: Some(client),
            state,
            locations,
            validator,
            unsaved_since: None,
            failed_saves: 0,
            pending: None,
            waiting: Waiting::default(),
            gsettings: Rc::new(NoGSettings),
            user_config: None,
            runs_follow_ups: false,
            followed: Vec::new(),
            apps_dirs: None,
            sessions: crate::participant::Sessions::for_tests(),
        }
    }

    /// An applier without a session, e.g. for the command line at login: changes are saved and
    /// generated for `compositor`, and nothing is sent. Like [`Applier::with_session`], it copies
    /// nothing to GSettings until told where to.
    pub fn without_session(
        state: State,
        locations: Locations,
        validator: V,
        compositor: Compositor,
    ) -> Self {
        Self {
            compositor,
            client: None,
            state,
            locations,
            validator,
            unsaved_since: None,
            failed_saves: 0,
            pending: None,
            waiting: Waiting::default(),
            gsettings: Rc::new(NoGSettings),
            user_config: None,
            runs_follow_ups: false,
            followed: Vec::new(),
            apps_dirs: None,
            sessions: crate::participant::Sessions::for_tests(),
        }
    }

    /// Copies settings with a GSettings key to `store` from now on.
    pub fn set_gsettings(&mut self, store: Box<dyn GSettingsStore>) {
        self.gsettings = Rc::from(store);
    }

    /// Where settings are copied to GSettings, shared, e.g. to read what GSettings has now
    /// ([`SettingView::with_desktop`](crate::view::SettingView::with_desktop)).
    pub fn gsettings(&self) -> Rc<dyn GSettingsStore> {
        Rc::clone(&self.gsettings)
    }

    /// Where settings are copied to GSettings, borrowed.
    pub fn gsettings_store(&self) -> &dyn GSettingsStore {
        self.gsettings.as_ref()
    }

    /// Copies the settings of the directive of `setting` that have a GSettings key: the stored
    /// value for the whole session, or the schema default once nothing is stored. Returns the keys
    /// that couldn't be written.
    ///
    /// What follows the time of day isn't copied as it is stored: a participant says what GSettings
    /// gets instead, and what else changes with `setting` ([`participant::gsettings`]).
    fn copy_to_gsettings(&self, setting: &Setting) -> Vec<GSettingsError> {
        let store = self.gsettings.as_ref();
        let registry = self.state.registry();
        let style = self.state.get(STYLE, None);
        let own = registry
            .group(setting)
            .filter(|member| !follows_the_time(member.key(), style))
            .map(|member| gsettings::copy(store, member, self.state.get(member.key(), None)));
        let others = participant::gsettings(setting.key(), &self.state);
        let others = others
            .iter()
            .filter_map(|(key, value)| Some((registry.get(key)?, value)))
            .map(|(other, value)| gsettings::copy(store, other, Some(value)));
        own.chain(others).filter_map(Result::err).collect()
    }

    /// Writes every stored value of a setting with a GSettings key to the store, as
    /// `sway-things hook gsettings` does ([`gsettings::copy_stored`]). Returns the keys that
    /// couldn't be written.
    pub fn copy_stored_to_gsettings(&self) -> Vec<(&'static str, GSettingsError)> {
        gsettings::copy_stored(&self.state, self.gsettings.as_ref())
    }

    /// The settings, with the changes that aren't persisted yet.
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Where the generated files are.
    pub fn locations(&self) -> &Locations {
        &self.locations
    }

    /// What validates the generated files before they are written.
    pub fn validator(&self) -> &V {
        &self.validator
    }

    /// The compositor the settings are checked against and generated for.
    pub fn compositor(&self) -> Compositor {
        self.compositor
    }

    /// The connection to the session. Only the core holds a client: the front ends go through
    /// the applier's operations and those it lends (`sessions_mut()`).
    pub(crate) fn client(&mut self) -> Option<&mut Client> {
        self.client.as_mut()
    }

    /// The connection to the session, for the core's tests against a running sway.
    #[cfg(feature = "test-support")]
    pub fn client_for_tests(&mut self) -> Option<&mut Client> {
        self.client.as_mut()
    }

    /// Whether the applier changes a running session.
    pub fn in_session(&self) -> bool {
        self.client.is_some()
    }

    /// The socket of the session the applier changes, for a watch of its own
    /// ([`crate::devices::DeviceWatch::connect`]); `None` without a session.
    pub fn socket(&self) -> Option<PathBuf> {
        self.client
            .as_ref()
            .map(|client| client.socket().to_path_buf())
    }

    /// The outputs of the session as sway reports them now; `None` without a session.
    ///
    /// # Errors
    ///
    /// [`ApplyError::Ipc`] if sway can't be asked.
    pub async fn outputs(&mut self) -> Result<Option<Outputs>, ApplyError> {
        let Some(client) = self.client.as_mut() else {
            return Ok(None);
        };
        let found = client.outputs().await.map_err(ApplyError::Ipc)?;
        Ok(Some(Outputs::new(&found)))
    }

    /// Replaces the connection, e.g. after it broke, or drops it with `None`.
    pub fn set_client(&mut self, client: Option<Client>) {
        if let Some(client) = &client {
            self.compositor = client.compositor();
        }
        self.client = client;
    }

    /// The contents of the generated files for the current settings, without writing them.
    pub fn generate(&self) -> Vec<GeneratedFile> {
        generate::generate_for(
            self.state.registry(),
            &self.state,
            self.compositor,
            self.sessions.displays_setup(),
        )
    }

    /// Follows the user's config in `status` from now on; call it again when the config changes.
    /// A change of the bindings is worked out against it, so it is sent to sway at once
    /// ([`crate::bindings::live::commands`]), and the bar's style follows the colors it sets for the
    /// windows, which also says what starts waybar. [`Applier::open`] follows the status it read;
    /// an applier made for tests follows none until this is called: a change of the bindings
    /// then takes effect with a reload of sway.
    pub fn follow(&mut self, status: &IncludeStatus) {
        self.user_config = Some(status.clone());
        self.sessions.follow(status.config());
    }

    /// Writes the files of other programs for `dirs` from now on (default apps, switched-off
    /// autostart entries, the systemd unit of the runner, the environment.d file):
    /// [`Applier::open`] takes
    /// the user's directories, other appliers write none until this is called.
    pub fn set_apps_dirs(&mut self, dirs: Option<crate::paths::Dirs>) {
        self.apps_dirs = dirs;
    }

    /// Notes that `setting` changed, for the stateful parts (the displays are remembered at the
    /// next save if it is one of theirs).
    pub(crate) fn touch(&mut self, setting: &Setting) {
        self.sessions.touched(setting);
    }

    /// The stateful parts of the features, such as `sessions().daemon().bus()`.
    pub fn sessions(&self) -> &crate::participant::Sessions {
        &self.sessions
    }

    /// The stateful parts of the features with what they may use of the applier, for their
    /// operations, such as `sessions_mut().bar().reload()` or
    /// `sessions_mut().daemon().set_files(…)`.
    pub fn sessions_mut(&mut self) -> crate::participant::SessionsMut<'_> {
        crate::participant::SessionsMut::new(&mut self.sessions, live!(self))
    }

    /// What went wrong on the side since last asked, each told once: in the stateful parts of
    /// the features (the remembered displays and kanshi's files, the notification daemon's
    /// files, the bar).
    pub fn problems(&mut self) -> Vec<Text> {
        self.sessions.problems()
    }

    /// Puts `workspace` on `display` (by its name in the settings) in the placement as it is now
    /// for the displays connected, remembers that as their fixed placement, saved at once, and
    /// makes the rule fixed, which places the workspaces. The displays' part does the first;
    /// changing the rule is a change of a setting like any other.
    ///
    /// # Errors
    ///
    /// [`ApplyError::Displays`] if the displays' part can't do its part, and the errors of the
    /// change of the rule.
    pub async fn fix_placement(
        &mut self,
        workspace: &str,
        display: &str,
        access: &WriteAccess,
    ) -> Result<(), ApplyError> {
        let rule_to_fix = self
            .sessions
            .fix_placement(&mut live!(self), workspace, display)
            .await
            .map_err(ApplyError::Displays)?;
        if rule_to_fix {
            let fixed = Value::Choice("fixed".to_owned());
            self.set(workspaces::PLACEMENT, None, fixed, access).await?;
        }
        Ok(())
    }

    /// When to call [`Applier::persist`]: [`SAVE_DELAY`] after the last change that isn't
    /// persisted yet, and longer after each save that failed, up to about a minute. `None` if there
    /// is nothing to persist, or a restore or an import waits to be kept: it isn't saved before.
    /// Each change moves it, so wait for it with a timer of the main loop and ask again when that
    /// fires.
    pub fn save_due(&self) -> Option<Instant> {
        if self.whole_waits().is_err() {
            return None;
        }
        let delay = SAVE_DELAY * 2_u32.pow(self.failed_saves.min(7));
        self.unsaved_since.map(|since| since + delay)
    }

    /// Refuses while a restore or an import waits to be kept or reverted: it is in the settings
    /// already, so a save would keep it, and a revert would drop a change made meanwhile.
    fn whole_waits(&self) -> Result<(), ApplyError> {
        match &self.pending {
            Some(pending) if pending.whole().is_some() => {
                Err(ApplyError::PendingChange { key: pending.key() })
            }
            _ => Ok(()),
        }
    }

    /// Sets `key` to `value`, for the whole session or input type, or for one `device`: checks
    /// the value, sends the commands to the session and stores the value in memory. A new value
    /// goes to the [default file](crate::paths::Layer::default_for) of the setting, a changed one
    /// stays where it is.
    ///
    /// # Errors
    ///
    /// Nothing is stored then, and the session is as before (after a command failed, the commands
    /// sent before it are undone as far as sway allows):
    /// [`ApplyError::State`] if the arguments don't fit the registry, [`ApplyError::Risky`] for a
    /// setting that needs the safety net, [`ApplyError::Unsupported`] if the compositor doesn't
    /// support the setting or the value, [`ApplyError::Render`] or [`ApplyError::Command`] if the
    /// value can't be turned into a command, and [`ApplyError::Ipc`] if sway rejects a command or
    /// can't be reached.
    pub async fn set(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        self.whole_waits()?;
        self.displays_need_session(key)?;
        self.follow_combination(&[key]).await;
        // While kanshi sets up the displays, each one's values are stored for the combination:
        // a value for every display is one for each display connected now, else their own
        // values would win over it.
        if let Some(each) = self.each_display(key, device).await? {
            let mut commands = Vec::new();
            let mut changed = false;
            let mut not_copied = Vec::new();
            for output in &each {
                let applied = self
                    .set_one(key, Some(output), value.clone(), access)
                    .await?;
                changed |= applied.changed;
                not_copied.extend(applied.not_copied);
                if let Effect::Live { commands: sent } = applied.effect {
                    commands.extend(sent);
                }
            }
            // One stored for every display before kanshi set them up would say something else
            // now: under kanshi a value stands for the displays connected, not for all.
            if self.state.reset(key, None)? {
                changed = true;
                self.unsaved_since = Some(Instant::now());
            }
            return Ok(Applied {
                changed,
                effect: Effect::Live { commands },
                not_copied,
            });
        }
        self.set_one(key, device, value, access).await
    }

    /// Before a change of one of `keys` that kanshi sets up: the stored values of the displays
    /// follow the combination connected now, so the change is remembered for it with the rest as
    /// kanshi set it up. Best effort: what went wrong is one of [`Applier::problems`].
    pub(crate) async fn follow_combination(&mut self, keys: &[&str]) {
        let kanshi = keys.iter().any(|key| {
            self.setting(key)
                .is_ok_and(|setting| self.sessions.kanshi_sets_up(setting))
        });
        if kanshi {
            self.sessions.follow_combination(&mut live!(self)).await;
        }
    }

    /// Refuses a change of the display setting `key` while kanshi sets up the displays and no
    /// session runs: it would be stored, but neither sway's lines nor a profile of kanshi's
    /// would take it, and the next look at the displays would put back what they run with.
    fn displays_need_session(&self, key: &str) -> Result<(), ApplyError> {
        let setting = self.setting(key)?;
        if self.sessions.kanshi_sets_up(setting) && self.client.is_none() {
            return Err(ApplyError::DisplaysNeedSession { key: setting.key() });
        }
        Ok(())
    }

    /// The displays connected now, for a value of the display setting `key` for every display
    /// (`device` is `None`) while kanshi sets them up; `None` otherwise, or without a session.
    async fn each_display(
        &mut self,
        key: &str,
        device: Option<&str>,
    ) -> Result<Option<Vec<String>>, ApplyError> {
        let setting = self.setting(key)?;
        // A position, a mode or switching off is for one display at a time anyway.
        let for_each = device.is_none()
            && self.sessions.displays_setup().is_kanshi()
            && setting.sets_up_display()
            && !setting.is_one_at_a_time();
        let Some(client) = self.client.as_mut().filter(|_| for_each) else {
            return Ok(None);
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(ApplyError::Ipc)?);
        Ok(Some(
            outputs
                .iter()
                .filter(|output| output.is_connected() && output.is_enabled())
                .map(|output| output.identifier().to_owned())
                .collect(),
        ))
    }

    /// [`Applier::set`] for one `device`, or the whole session or input type.
    async fn set_one(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        _access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        let setting = self.setting(key)?;
        let requirements = setting.requirements();
        self.compositor
            .check(requirements.min_sway, requirements.min_swayfx)
            .map_err(|unmet| ApplyError::Unsupported {
                key: setting.key(),
                unmet,
            })?;
        self.touch(setting);
        let before = self.state.clone();
        let was = before.get(key, device).cloned();
        // A value that is stored already is sent again, but leaves nothing to save.
        let changed = was.as_ref() != Some(&value);
        if changed {
            self.keep_neighbors(setting, device)?;
            self.state.set(key, device, value, None)?;
        }
        let applied = self.finish(setting, device, changed, before).await?;
        self.note(setting, device, &applied.effect, was);
        Ok(applied)
    }

    /// Before the first value of a directive with several settings (the style and the width of
    /// `default_border`) is stored: stores what the user's line sets for the others. Sway Things
    /// writes the whole line, and it would have sway's defaults for them.
    fn keep_neighbors(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
    ) -> Result<(), ApplyError> {
        let Some(status) = &self.user_config else {
            return Ok(());
        };
        let registry = self.state.registry();
        let stored = |member: &Setting| {
            self.state.get(member.key(), device).is_some()
                || self.state.get(member.key(), None).is_some()
        };
        if registry.group(setting).any(stored) {
            return Ok(());
        }
        let mut neighbors = Vec::new();
        for member in registry.group(setting) {
            let report =
                conflict::Report::check(status, member, device, conflict::Known::default());
            let line = report.as_ref().and_then(conflict::Report::user_value);
            if let Some(Ok(value)) = line.map(|line| &line.value)
                && member.key() != setting.key()
                && *value != member.default_value()
            {
                neighbors.push((member.key(), value.clone()));
            }
        }
        for (key, value) in neighbors {
            self.state.set(key, device, value, None)?;
        }
        Ok(())
    }

    /// Removes the stored value of `key`, so Sway Things no longer manages the setting, and sends
    /// its default to the session (for one device: the value of its type), whatever the user's
    /// own config sets. A reload of sway doesn't always bring the user's value back (`gaps inner`
    /// in the config sets only the default of new workspaces), so a reset the user asks for goes
    /// through [`Applier::reset_to_config`], which sends the user's value.
    ///
    /// # Errors
    ///
    /// Like [`Applier::set`], except that a setting the compositor doesn't support can always be
    /// reset.
    pub async fn reset(
        &mut self,
        key: &str,
        device: Option<&str>,
        access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        self.whole_waits()?;
        self.displays_need_session(key)?;
        self.follow_combination(&[key]).await;
        // As for [`Applier::set`]: under kanshi, the value of every display is each one's.
        if let Some(each) = self.each_display(key, device).await? {
            // With one stored for every display before kanshi set them up, which goes too.
            let dropped = self.state.reset(key, None)?;
            if dropped {
                self.unsaved_since = Some(Instant::now());
            }
            let mut applied = Applied {
                changed: dropped,
                effect: Effect::NotStored,
                not_copied: Vec::new(),
            };
            for output in &each {
                let one = self.reset_one(key, Some(output), access).await?;
                if one.changed {
                    let mut not_copied = applied.not_copied;
                    not_copied.extend(one.not_copied);
                    applied = Applied {
                        changed: true,
                        effect: merged(applied.effect, one.effect),
                        not_copied,
                    };
                }
            }
            return Ok(applied);
        }
        self.reset_one(key, device, access).await
    }

    /// [`Applier::reset`] for one `device`, or the whole session or input type.
    async fn reset_one(
        &mut self,
        key: &str,
        device: Option<&str>,
        _access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        let setting = self.setting(key)?;
        self.touch(setting);
        let before = self.state.clone();
        let was = before.get(key, device).cloned();
        if !self.state.reset(key, device)? {
            return Ok(Applied {
                changed: false,
                effect: Effect::NotStored,
                not_copied: Vec::new(),
            });
        }
        let applied = self.finish(setting, device, true, before).await?;
        self.note(setting, device, &applied.effect, was);
        Ok(applied)
    }

    /// Moves the stored value of `key` to the settings file `layer`: the host overlay for "this
    /// machine only", or the shared file. Nothing is sent and the generated files stay the same;
    /// [`Applier::persist`] saves the files. Returns whether there was a value to move.
    ///
    /// # Errors
    ///
    /// [`ApplyError::State`] if the arguments don't fit the registry or the file can't take the
    /// value; nothing changed then.
    pub fn move_to(
        &mut self,
        key: &str,
        device: Option<&str>,
        layer: Layer,
        _access: &WriteAccess,
    ) -> Result<bool, ApplyError> {
        self.whole_waits()?;
        let moved = self.state.move_to(key, device, layer)?;
        if self.state.is_dirty() {
            self.unsaved_since = Some(Instant::now());
        }
        Ok(moved)
    }

    /// "Let My Config Win": removes the stored values of the setting in `report`, so the user's
    /// own config decides it, and sends the user's value to the session. One line of the user's
    /// sets every setting of a directive (the five colors of `client.focused`), so they are all
    /// removed together.
    ///
    /// The value sent is the one `report` read from the user's config
    /// ([`conflict::Report::user_value`]); without a line there, sway's default. If a setting of the group
    /// can't be read from that line, nothing is sent and the effect is [`Effect::AfterReload`]:
    /// the caller reloads sway, which reads the user's line itself.
    ///
    /// # Errors
    ///
    /// Like [`Applier::reset`].
    pub async fn let_config_win(
        &mut self,
        report: &conflict::Report,
        _access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        self.whole_waits()?;
        let setting = self.setting(report.key())?;
        let device = report.device();
        let registry = self.state.registry();
        let before = self.state.clone();
        let mut removed = false;
        for member in registry.group(setting) {
            removed |= self.state.reset(member.key(), device)?;
        }
        if !removed {
            return Ok(Applied {
                changed: false,
                effect: Effect::NotStored,
                not_copied: Vec::new(),
            });
        }
        let mut users = BTreeMap::new();
        if let Some(line) = report.user_value() {
            for member in registry.group(setting) {
                let Some(Ok(value)) = member.read(&line.directive) else {
                    self.unsaved_since = Some(Instant::now());
                    for member in registry.group(setting) {
                        let was = before.get(member.key(), device).cloned();
                        self.note(member, device, &Effect::AfterReload, was);
                    }
                    return Ok(Applied {
                        changed: true,
                        effect: Effect::AfterReload,
                        not_copied: self.copy_to_gsettings(setting),
                    });
                };
                users.insert(member.key().to_owned(), value);
            }
        }
        match self
            .apply_live(setting, device, Some(&before), &users)
            .await
        {
            Ok(effect) => {
                self.unsaved_since = Some(Instant::now());
                for member in registry.group(setting) {
                    let was = before.get(member.key(), device).cloned();
                    self.note(member, device, &effect, was);
                }
                Ok(Applied {
                    changed: true,
                    effect,
                    not_copied: self.copy_to_gsettings(setting),
                })
            }
            Err(error) => {
                self.state = before;
                Err(error)
            }
        }
    }

    /// The setting `key`, if it can be changed here.
    fn setting(&self, key: &str) -> Result<&'static Setting, ApplyError> {
        let setting = self
            .state
            .registry()
            .get(key)
            .ok_or_else(|| StateError::UnknownKey {
                key: key.to_owned(),
            })?;
        if setting.apply() == Apply::Risky {
            return Err(ApplyError::Risky { key: setting.key() });
        }
        Ok(setting)
    }

    /// The live step after the state changed in memory; `before` comes back if it fails.
    async fn finish(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        changed: bool,
        before: State,
    ) -> Result<Applied, ApplyError> {
        let live = if crate::participant::binds(setting.key()) {
            self.apply_bindings(&before).await
        } else {
            self.apply_live(setting, device, Some(&before), &BTreeMap::new())
                .await
        };
        match live {
            Ok(Effect::Unsupported(unmet)) if self.state.get(setting.key(), device).is_some() => {
                // A value needs more than its setting: `set` refuses that too.
                self.state = before;
                Err(ApplyError::Unsupported {
                    key: setting.key(),
                    unmet,
                })
            }
            Ok(effect) => {
                if self.state.is_dirty() {
                    self.unsaved_since = Some(Instant::now());
                }
                let places = [workspaces::PLACEMENT, workspaces::ORDER, workspaces::COUNT];
                if places.contains(&setting.key()) {
                    self.sessions.placement_changed(&mut live!(self)).await;
                }
                let not_copied = self.copy_to_gsettings(setting);
                Ok(Applied {
                    changed,
                    effect,
                    not_copied,
                })
            }
            Err(error) => {
                self.state = before;
                Err(error)
            }
        }
    }

    /// Brings the bindings of the session from those of `before` to those of the state: only
    /// what differs is sent. Without the user's config ([`Applier::follow`]), or with
    /// a binding that can't be sent exactly, the change waits for a reload. After a command
    /// failed, the bindings of `before` are put back as far as sway allows.
    async fn apply_bindings(&mut self, before: &State) -> Result<Effect, ApplyError> {
        use crate::bindings::live::{commands as binding_commands, gesture_commands};
        if self.client.is_none() {
            return Ok(Effect::NoSession);
        }
        let Some(status) = &self.user_config else {
            return Ok(Effect::AfterReload);
        };
        let directives = &status.config().directives;
        let position = status.position(ConfigFile::Bindings);
        let (Ok(mut commands), Ok(gestures)) = (
            binding_commands(directives, position, before, &self.state),
            gesture_commands(directives, position, before, &self.state),
        ) else {
            return Ok(Effect::AfterReload);
        };
        commands.extend(gestures);
        let mut undo =
            binding_commands(directives, position, &self.state, before).unwrap_or_default();
        undo.extend(
            gesture_commands(directives, position, &self.state, before).unwrap_or_default(),
        );
        let Some(client) = &mut self.client else {
            return Ok(Effect::NoSession);
        };
        let mut sent = Vec::with_capacity(commands.len());
        for command in &commands {
            if let Err(error) = client.run(command).await {
                if !sent.is_empty() {
                    // Best effort: the error of the command that failed is what counts.
                    let _ = client.run_all(&undo).await;
                }
                return Err(ApplyError::Ipc(error));
            }
            sent.push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
        }
        Ok(Effect::Live { commands: sent })
    }

    /// [`crate::participant::prepare`] on the blocking pool: what the lines name exists before
    /// they are written or sent (the links of the wallpaper collections point at a picture).
    async fn prepare_lines(&self) {
        let state = self.state.clone();
        blocking::unblock(move || crate::participant::prepare(&state)).await;
    }

    /// Brings the session to the values in the state for the directive of `setting`, with those
    /// in `over` in place of the state's. After a command failed, the commands for `previous`
    /// undo those that were sent before it.
    async fn apply_live(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        previous: Option<&State>,
        over: &BTreeMap<String, Value>,
    ) -> Result<Effect, ApplyError> {
        self.apply_live_as(setting, device, previous, over, false)
            .await
    }

    /// [`Applier::apply_live`], which also sends a risky setting with `risky`: for a restore or
    /// an import that the safety net guards as a whole.
    async fn apply_live_as(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        previous: Option<&State>,
        over: &BTreeMap<String, Value>,
        risky: bool,
    ) -> Result<Effect, ApplyError> {
        if setting.sway().is_none() {
            // A setting a hook sends (the placement of the workspaces) can need a reload, and so
            // can one a participant says only a reload applies (swaybar's font taken away).
            let key = setting.key();
            let now = over.get(key).or_else(|| self.state.get(key, device));
            let before = previous.and_then(|state| state.get(key, device));
            if crate::participant::waits_for_reload(setting, &self.state, now, before) {
                return Ok(Effect::AfterReload);
            }
            return Ok(match setting.apply() {
                Apply::Reload => Effect::AfterReload,
                // A program's settings (the notification daemon's, the bar's): it reads them
                // again when they are saved.
                Apply::ToolReload => Effect::AfterToolReload,
                // An environment variable: sway and its apps get it at the next login.
                Apply::Relogin => Effect::AfterRelogin,
                _ => Effect::Preference,
            });
        }
        let requirements = setting.requirements();
        if let Err(unmet) = self
            .compositor
            .check(requirements.min_sway, requirements.min_swayfx)
        {
            return Ok(Effect::Unsupported(unmet));
        }
        // What a line names must exist (the `bg` line of a collection names the link to its
        // current picture): only after a change of a setting that changes such a line.
        if crate::participant::prepares_for(setting) {
            self.prepare_lines().await;
        }
        // What goes into the generated file must be a command too.
        let config = render(&self.state, over, setting, device, Target::Config)?;
        if let Some(unmet) = config
            .iter()
            .find_map(|command| self.compositor.supports(command).err())
        {
            return Ok(Effect::Unsupported(unmet));
        }
        match setting.apply() {
            Apply::Live => {}
            Apply::Risky if risky => {}
            // Never live without the safety net.
            Apply::Reload | Apply::Risky => return Ok(Effect::AfterReload),
            Apply::ToolReload => return Ok(Effect::AfterToolReload),
            Apply::Relogin => return Ok(Effect::AfterRelogin),
        }
        let commands = render(&self.state, over, setting, device, Target::Ipc)?;
        if commands.is_empty() && setting.sets_up_display() {
            // sway has no command that hands an output's mode, position or scale back to its own
            // choice: that happens when it reads its config again.
            return Ok(Effect::AfterReload);
        }
        let undo = match previous {
            Some(previous) => {
                render(previous, &BTreeMap::new(), setting, device, Target::Ipc).unwrap_or_default()
            }
            None => Vec::new(),
        };
        // A value for every output (`output * scale 2`) takes the place of each output's own one
        // in sway, unlike in the generated file, where the outputs' own lines come after: they
        // are sent again, so the session is as sway will read the file.
        let own: Vec<SwayCmd> = if setting.scope() == Scope::PerOutput && device.is_none() {
            let outputs: Vec<String> = self
                .state
                .entries()
                .into_iter()
                .filter(|entry| entry.setting.key() == setting.key())
                .filter_map(|entry| entry.device.map(ToOwned::to_owned))
                .collect();
            let mut own = Vec::new();
            for output in &outputs {
                own.extend(render(
                    &self.state,
                    over,
                    setting,
                    Some(output),
                    Target::Ipc,
                )?);
            }
            own
        } else {
            self.later_rules(over, setting)?
        };
        let open = self.open_commands(over, setting, device)?;
        let Some(client) = &mut self.client else {
            return Ok(Effect::NoSession);
        };
        let mut sent = Vec::with_capacity(commands.len() + own.len() + open.len());
        for command in &commands {
            if let Err(error) = client.run(command).await {
                if !sent.is_empty() {
                    // Best effort: the error of the command that failed is what counts.
                    let _ = client.run_all(&undo).await;
                }
                return Err(ApplyError::Ipc(error));
            }
            sent.push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
        }
        for command in &own {
            // Best effort: the value for every output is in effect either way.
            if client.run(command).await.is_ok() {
                sent.push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
            }
        }
        for command in &open {
            // Best effort: sway reports a failure for a workspace that isn't open.
            if client.run(command).await.is_ok() {
                sent.push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
            }
        }
        Ok(Effect::Live { commands: sent })
    }

    /// The rules of the apps with a value of their own, to send after a changed rule for every
    /// window (`for_window [all] opacity`): a new window runs the rules in the order sway got them,
    /// so the one for every window would win until sway reads the generated file again.
    fn later_rules(
        &self,
        over: &BTreeMap<String, Value>,
        setting: &Setting,
    ) -> Result<Vec<SwayCmd>, ApplyError> {
        let mut rules = Vec::new();
        for entry in self.state.entries() {
            if entry.setting.scope() == Scope::PerApp
                && entry.setting.overrides() == Some(setting.key())
            {
                rules.extend(render(
                    &self.state,
                    over,
                    entry.setting,
                    entry.device,
                    Target::Ipc,
                )?);
            }
        }
        Ok(rules)
    }

    /// The commands that bring open instances up to date after a change of `setting`, to send at
    /// best: an open instance isn't reached by the setting's own commands (`workspace 3 gaps`),
    /// and a value for every instance (`gaps inner all set`) reaches the open ones that have their
    /// own, which get those again.
    fn open_commands(
        &self,
        over: &BTreeMap<String, Value>,
        setting: &Setting,
        device: Option<&str>,
    ) -> Result<Vec<SwayCmd>, ApplyError> {
        let mut open = render_open(&self.state, over, setting, device)?;
        for overriding in self
            .state
            .registry()
            .iter()
            .filter(|other| other.overrides() == Some(setting.key()))
        {
            for entry in self.state.entries() {
                if entry.setting.key() == overriding.key() {
                    open.extend(render_open(&self.state, over, overriding, entry.device)?);
                }
            }
        }
        Ok(open)
    }

    /// Saves the settings files, generates the sway config files and writes them. Files that
    /// didn't change are left alone, so this is cheap to call when in doubt.
    ///
    /// A generated file that was changed outside is left alone and reported, unless it is listed
    /// in `overwrite` (after asking the user).
    ///
    /// # Errors
    ///
    /// [`ApplyError::PendingChange`] while a restore or an import waits to be kept.
    /// [`ApplyError::State`] if a settings file can't be saved; nothing is generated then.
    /// [`ApplyError::Write`] if a generated file or the manifest can't be written, or sway can't
    /// be run to validate. The settings are saved then. After the last two, a save is due again
    /// ([`Applier::save_due`]).
    pub async fn persist(
        &mut self,
        overwrite: &[ConfigFile],
        access: &WriteAccess,
    ) -> Result<Persisted, ApplyError> {
        self.whole_waits()?;
        let persisted = self.write_all(overwrite, access).await;
        if persisted.is_ok() {
            self.unsaved_since = None;
            self.failed_saves = 0;
        } else {
            self.unsaved_since = Some(Instant::now());
            self.failed_saves = self.failed_saves.saturating_add(1);
        }
        persisted
    }

    /// Writes everything, as [`Applier::persist`] says.
    async fn write_all(
        &mut self,
        overwrite: &[ConfigFile],
        access: &WriteAccess,
    ) -> Result<Persisted, ApplyError> {
        let saved = self.state.is_dirty();
        self.state.save_unblocked(access).await?;
        self.prepare_lines().await;
        self.sessions.before_write(&mut live!(self)).await;
        // From here on no other process saves, and what one saved since is taken over: the files
        // are made of the settings that are on disk.
        let before = self.state.clone();
        let saving = self.state.start_saving().await?;
        self.state.save_within(&saving, access).await?;
        let files = self.generate();
        let written = generate::write_within(
            &saving,
            &files,
            &self.locations,
            &self.validator,
            overwrite,
            access,
        );
        let files = written.await?;
        // The participants may read the user's directories: on the blocking pool.
        let (state, dirs, locations) = (
            self.state.clone(),
            self.apps_dirs.clone(),
            self.locations.clone(),
        );
        let (others, follow_ups) =
            blocking::unblock(move || keep_other_files(&state, dirs.as_ref(), &locations)).await;
        drop(saving);
        let arrived = self.state.take_arrived();
        self.send_arrived(&before, &arrived).await;
        let mut followed = Vec::with_capacity(follow_ups.len());
        for follow_up in follow_ups {
            followed.push(follow_up.run().await);
        }
        let persisted = Persisted {
            saved,
            files,
            others,
            followed,
        };
        self.sessions.after_write(&mut live!(self), access).await;
        let unwritten: Vec<ConfigFile> = persisted.problems().map(|(file, _)| file).collect();
        self.waiting.written(&unwritten);
        Ok(persisted)
    }

    /// Runs what has to follow a change of `keys` in the running session, of every participant
    /// ([`Participant::follow_ups`](crate::participant::Participant::follow_ups)): the clipboard
    /// history's watcher, the night light's tool and the timers of the wallpaper collections
    /// follow the settings. Returns what each did, to report. The command line calls it after a
    /// change; the app once the settings stood still, and once for every setting when it starts.
    ///
    /// Only in a session, and only for an applier of the user ([`Applier::open`]): one made for
    /// tests runs none. A follow-up that would do the same as the last one of its kind is left
    /// out.
    pub async fn after_change(&mut self, keys: &[&str]) -> Vec<Done> {
        if !self.runs_follow_ups || self.client.is_none() {
            return Vec::new();
        }
        let follow_ups = self.follow_ups(keys);
        let mut done = Vec::new();
        for follow_up in not_followed(&mut self.followed, follow_ups) {
            done.push(follow_up.run().await);
        }
        done
    }

    /// What has to follow a change of `keys` ([`Applier::after_change`]), worked out on the
    /// settings now and the user's config.
    pub(crate) fn follow_ups(&self, keys: &[&str]) -> Vec<FollowUp> {
        let change = crate::participant::Change {
            keys,
            state: &self.state,
            config: self.user_config.as_ref().map(IncludeStatus::config),
        };
        crate::participant::follow_ups(&change)
    }

    /// The stored changes that wait for a reload of sway or the next login.
    pub fn waiting(&self) -> &Waiting {
        &self.waiting
    }

    /// Persists the changes ([`Applier::persist`]) and asks sway to reload its config, so the
    /// changes that wait for a reload take effect. A reload starts the bars again and runs the
    /// `exec_always` lines, so the caller asks the user first.
    ///
    /// # Errors
    ///
    /// Nothing is sent then: [`ApplyError::PendingChange`] while a risky change waits (a reload
    /// would put the stored value back), [`ApplyError::ReloadWithoutSession`] without a session,
    /// the errors of [`Applier::persist`], and [`ApplyError::Unwritten`] if a generated file with
    /// a waiting change couldn't be written. [`ApplyError::Ipc`] if sway refuses the reload or
    /// can't be reached.
    pub async fn reload_sway(&mut self, access: &WriteAccess) -> Result<Persisted, ApplyError> {
        if let Some(pending) = &self.pending {
            return Err(ApplyError::PendingChange { key: pending.key() });
        }
        if self.client.is_none() {
            return Err(ApplyError::ReloadWithoutSession);
        }
        let persisted = self.persist(&[], access).await?;
        let unwritten = self.waiting.unwritten();
        if !unwritten.is_empty() {
            return Err(ApplyError::Unwritten { files: unwritten });
        }
        let Some(client) = &mut self.client else {
            return Err(ApplyError::ReloadWithoutSession);
        };
        client
            .run(&crate::command::reload())
            .await
            .map_err(ApplyError::Ipc)?;
        self.waiting.reloaded();
        Ok(persisted)
    }

    /// Notes that sway reloaded its config, also when something else asked for it (sway's
    /// `workspace` event with the change `reload`): the waiting changes that are in the generated
    /// files are in effect now, and a risky change that waits no longer is.
    pub fn reloaded(&mut self) {
        self.waiting.reloaded();
        if let Some(pending) = &mut self.pending {
            pending.overtaken = true;
        }
    }

    /// Notes a change of `setting` for `device` that took `effect`, with `was` its stored value
    /// before, if it waits for a reload or the next login in the running session. Then drops the
    /// waiting changes that are undone.
    fn note(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        effect: &Effect,
        was: Option<Value>,
    ) {
        // Without a session, sway reads the generated files when it starts.
        if self.client.is_none() {
            return;
        }
        let until = match effect {
            Effect::AfterReload => Until::Reload,
            Effect::AfterRelogin => Until::Relogin,
            _ => {
                self.waiting.settle(&self.state);
                return;
            }
        };
        let file = setting.sway().map(SwayMapping::file);
        self.waiting.note(setting.key(), device, until, file, was);
        self.waiting.settle(&self.state);
    }

    /// Loads the settings files that changed on disk (a hand edit, a `git pull` of the dotfiles;
    /// call it on each report of [`State::watch`]) and sends the changed settings to the session.
    /// Call [`Applier::persist`] afterwards to regenerate the files.
    ///
    /// The file on disk wins, so a command that fails undoes nothing; its error is in the result.
    /// Risky settings aren't sent: they are in effect after the next reload of sway
    /// ([`Effect::AfterReload`]).
    pub async fn reload(&mut self, _access: &WriteAccess) -> Reloaded {
        let before = self.state.clone();
        let changes = self.state.reload();
        let (applied, not_copied) = self.send_arrived(&before, &changes.keys).await;
        if !changes.is_empty() {
            self.unsaved_since = Some(Instant::now());
        }
        Reloaded {
            changes,
            applied,
            not_copied,
        }
    }

    /// Sends the settings `keys`, which were changed on disk by someone else, to the session, as
    /// [`Applier::reload`] says. `before` has the values they had here.
    async fn send_arrived(&mut self, before: &State, keys: &[ChangedKey]) -> Sent {
        let registry = self.state.registry();
        let mut seen = BTreeSet::new();
        let mut applied = Vec::new();
        let mut not_copied = Vec::new();
        for changed in keys {
            let Some(setting) = registry.get(changed.key) else {
                continue;
            };
            self.touch(setting);
            let directive = registry.group(setting).next().map(Setting::key);
            if !seen.insert((changed.device.clone(), directive)) {
                continue;
            }
            let effect = self
                .apply_live(setting, changed.device.as_deref(), None, &BTreeMap::new())
                .await;
            // A risky value from disk isn't offered for a reload: that would skip the safety net.
            if let Ok(effect) = &effect
                && setting.apply() != Apply::Risky
            {
                for member in registry.group(setting) {
                    let device = changed.device.as_deref();
                    let was = before.get(member.key(), device).cloned();
                    self.note(member, device, effect, was);
                }
            }
            if changed.device.is_none() {
                not_copied.extend(self.copy_to_gsettings(setting));
            }
            applied.push((changed.clone(), effect));
        }
        (applied, not_copied)
    }
}

/// The values in `over`, and those of `under` for the other keys.
struct Over<'a, V> {
    over: &'a BTreeMap<String, Value>,
    under: V,
}

impl<V: Values> Values for Over<'_, V> {
    fn get(&self, key: &str) -> Option<&Value> {
        self.over.get(key).or_else(|| self.under.get(key))
    }

    fn wallpaper_picture(&self, output: Option<&str>) -> Option<PathBuf> {
        self.under.wallpaper_picture(output)
    }
}

/// The commands of two effects of one change, sent one after the other.
fn merged(first: Effect, then: Effect) -> Effect {
    match (first, then) {
        (Effect::Live { mut commands }, Effect::Live { commands: more }) => {
            commands.extend(more);
            Effect::Live { commands }
        }
        (_, then) => then,
    }
}

/// The commands that set the directive of `setting` to its values in `state`, with those in
/// `over` in place of the state's.
/// The commands that bring the open instance `device` of `setting` up to date
/// ([`Registry::render_open`](crate::registry::Registry::render_open)), with `over` in place of
/// the stored values.
fn render_open(
    state: &State,
    over: &BTreeMap<String, Value>,
    setting: &Setting,
    device: Option<&str>,
) -> Result<Vec<SwayCmd>, ApplyError> {
    Ok(state.registry().render_open(
        setting,
        &Over {
            over,
            under: state.values(device),
        },
        device,
    )?)
}

fn render(
    state: &State,
    over: &BTreeMap<String, Value>,
    setting: &Setting,
    device: Option<&str>,
    target: Target,
) -> Result<Vec<SwayCmd>, ApplyError> {
    if let Some(device) = device {
        setting
            .check_device(device)
            .map_err(|_| StateError::InvalidDevice {
                device: device.to_owned(),
            })?;
    }
    Ok(state.registry().render(
        setting,
        &Over {
            over,
            under: state.values(device),
        },
        device,
        target,
    )?)
}

/// Those of `follow_ups` that wouldn't do the same as the last one of their kind in `followed`,
/// which then holds them as the last of their kind.
fn not_followed(followed: &mut Vec<FollowUp>, follow_ups: Vec<FollowUp>) -> Vec<FollowUp> {
    let mut fresh = Vec::with_capacity(follow_ups.len());
    for follow_up in follow_ups {
        if followed.contains(&follow_up) {
            continue;
        }
        let kind = std::mem::discriminant(&follow_up);
        followed.retain(|last| std::mem::discriminant(last) != kind);
        followed.push(follow_up.clone());
        fresh.push(follow_up);
    }
    fresh
}

/// Brings the files of other programs of every participant in line with the settings,
/// recorded in the manifest: only files of Sway Things are written or deleted. Returns what
/// couldn't be done, and what has to follow the files that changed
/// ([`Participant::when_written`](crate::participant::Participant::when_written)).
///
/// A participant may read the user's directories to see what is there (a method call the
/// architecture test can't follow), so [`Applier::persist`] runs this on the blocking pool.
///
/// # Blocking
///
/// Writes the files of other programs, each synced to the disk.
fn keep_other_files(
    state: &State,
    dirs: Option<&crate::paths::Dirs>,
    locations: &Locations,
) -> (
    Vec<crate::manifest::Problem>,
    Vec<crate::participant::FollowUp>,
) {
    let Some(dirs) = dirs else {
        return (Vec::new(), Vec::new());
    };
    let read = |path: &std::path::Path| std::fs::read(path).ok();
    let mut wanted = Vec::new();
    // The files of each participant that wants to know when they changed, as they were.
    let mut watched = Vec::new();
    for participant in crate::participant::PARTICIPANTS {
        let files = participant.other_files(state, dirs);
        if let Some(follow_up) = participant.when_written() {
            let before: Vec<(std::path::PathBuf, Option<Vec<u8>>)> = files
                .iter()
                .map(|file| (file.path.clone(), read(&file.path)))
                .collect();
            watched.push((before, follow_up));
        }
        wanted.extend(files);
    }
    let mut manifest = crate::manifest::Manifest::load(locations.manifest());
    let problems = crate::manifest::keep(&wanted, &mut manifest);
    let follow_ups = watched
        .into_iter()
        .filter(|(before, _)| before.iter().any(|(path, was)| read(path) != *was))
        .map(|(_, follow_up)| follow_up)
        .collect();
    (problems, crate::participant::merged(follow_ups))
}
