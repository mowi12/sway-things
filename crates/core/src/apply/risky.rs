// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The safety net for settings that can lock the user out (a keyboard layout, a device switched
//! off): they are tried live, and stored only once the user keeps them.
//!
//! [`Applier::try_risky`] checks the change, refuses one that would leave no keyboard or no
//! pointing device, notes what is in effect now, sends the new value and returns a
//! [`Countdown`]. [`Applier::try_risky_reset`] does the same for removing the stored value: it
//! tries the value in effect without it. [`Applier::keep`] stores the value (or removes it) like
//! any other change; [`Applier::revert`], which the caller runs when the countdown has elapsed
//! too, sends the old one again. Nothing is stored before `keep`, so if the app or the command
//! line ends in between, the next reload of sway brings back the old value.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::{Applied, Applier, ApplyError, Effect, render};
use crate::command::input::InputType;
use crate::command::{SwayCmd, Target};
use crate::conflict::{Known, SessionOutputs};
use crate::devices::{Devices, Lockout, Sending};
use crate::generate::Validate;
use crate::include::{IncludeStatus, WriteAccess};
use crate::ipc::{Client, Compositor};
use crate::registry::input::{XKB_LAYOUT, XKB_OPTIONS, XKB_VARIANT};
use crate::registry::{Apply, Block, Scope, Setting, Value};
use crate::state::{State, StateError};
use crate::sway_outputs::Outputs;
use crate::view::{SettingView, Source};

/// The preference that says how long a risky change waits to be kept.
const TIMEOUT: &str = crate::registry::app::SAFETY_NET_TIMEOUT;

/// The settings of the keymap. Whoever changes one of them again can still use the computer, so that
/// keeps the change that waited ([`Applier::try_risky_all`]).
const KEYMAP: [&str; 3] = [XKB_LAYOUT, XKB_VARIANT, XKB_OPTIONS];

/// When a risky change that wasn't kept is reverted. It only measures time: the caller reverts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    deadline: Instant,
}

impl Countdown {
    /// A countdown that ends `after` from now.
    pub(super) fn starting(after: std::time::Duration) -> Self {
        Self {
            deadline: Instant::now() + after,
        }
    }

    /// When the change is reverted.
    pub fn deadline(self) -> Instant {
        self.deadline
    }

    /// The time left, for the banner or the prompt.
    pub fn remaining(self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// Waits until the deadline. It works with any executor (`async_io` keeps the time), so the
    /// app and the command line wait for it alike.
    pub async fn elapsed(self) {
        async_io::Timer::at(self.deadline).await;
    }
}

/// One setting of a risky change: its key, and the value it is tried with.
#[derive(Debug, Clone, PartialEq)]
pub struct TriedValue {
    /// The key of the setting.
    pub key: &'static str,
    /// The new value. For a reset, the value in effect without the stored one.
    pub value: Value,
    /// Whether the change removes the stored value.
    pub reset: bool,
}

/// What [`Applier::try_risky`] and its relatives did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tried {
    /// The change was sent and waits to be [kept](Applier::keep) or
    /// [reverted](Applier::revert).
    Waits(Trial),
    /// The change needed no safety net and was stored at once: it sends nothing (a value sway is
    /// to choose again, which it does at its next reload), or nothing could bring back what was
    /// before (the mode of an output that is off), or it only adds keyboard layouts after those
    /// there are.
    Stored(Applied),
    /// Nothing changes: only resets of settings without a stored value. Nothing was sent.
    Unchanged,
}

impl Tried {
    /// The trial, if the change waits to be kept or reverted.
    pub fn trial(self) -> Option<Trial> {
        match self {
            Self::Waits(trial) => Some(trial),
            Self::Stored(_) | Self::Unchanged => None,
        }
    }
}

/// A risky change that was sent and waits to be kept or reverted. It changes one setting, or
/// several of one device at once ([`Applier::try_risky_all`]).
#[derive(Debug, Clone)]
pub struct Pending {
    device: Option<String>,
    first: TriedValue,
    more: Vec<TriedValue>,
    sent: Vec<String>,
    undo: Vec<SwayCmd>,
    countdown: Countdown,
    /// The places the other displays got so the layout keeps together with the display's new
    /// size ([`Applier::move_along`]), by display: stored with the change, put back with it.
    along: Vec<(String, Value)>,
    /// For a restore or an import: what it is, the settings before it and what it changed.
    whole: Option<WholeTrial>,
    /// Whether sway reloaded its config since: it runs the old values again.
    pub(super) overtaken: bool,
}

/// What replaced the settings as a whole while the safety net waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whole {
    /// A snapshot of the history was restored.
    Restore,
    /// A file was imported.
    Import,
}

/// A restore or an import that waits to be kept or reverted.
#[derive(Debug, Clone)]
pub(super) struct WholeTrial {
    pub(super) kind: Whole,
    /// The settings before it, put back by a revert.
    pub(super) before: State,
    /// The settings whose value in effect it changed.
    pub(super) keys: Vec<crate::state::ChangedKey>,
}

impl Pending {
    /// The key of the setting, the first one for a change of several.
    pub fn key(&self) -> &'static str {
        self.first.key
    }

    /// The device the change is for, or `None` for the whole session or input type.
    pub fn device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    /// The new value of the first setting. For a reset, the value in effect without the stored
    /// one.
    pub fn value(&self) -> &Value {
        &self.first.value
    }

    /// Whether the change of the first setting removes the stored value
    /// ([`Applier::try_risky_reset`]).
    pub fn is_reset(&self) -> bool {
        self.first.reset
    }

    /// Every setting the change tries, the first one first.
    pub fn values(&self) -> impl Iterator<Item = &TriedValue> {
        std::iter::once(&self.first).chain(&self.more)
    }

    /// When it is reverted unless it is kept.
    pub fn countdown(&self) -> Countdown {
        self.countdown
    }

    /// For a restore or an import that waits: which one it is.
    pub fn whole(&self) -> Option<Whole> {
        self.whole.as_ref().map(|whole| whole.kind)
    }

    /// The pending change for a restore or an import: everything it changed waits.
    pub(super) fn of_whole(
        trial: WholeTrial,
        first: TriedValue,
        sent: Vec<String>,
        countdown: Countdown,
    ) -> Self {
        Self {
            device: None,
            first,
            more: Vec::new(),
            sent,
            undo: Vec::new(),
            countdown,
            along: Vec::new(),
            whole: Some(trial),
            overtaken: false,
        }
    }

    /// The place a display got along with the change ([`Applier::move_along`]), if it got one.
    pub fn along(&self, device: &str) -> Option<&Value> {
        self.along
            .iter()
            .find(|(moved, _)| moved == device)
            .map(|(_, place)| place)
    }
}

/// What [`Applier::try_risky`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trial {
    /// The commands that were sent, as sent over IPC.
    pub commands: Vec<String>,
    /// When the change is reverted unless it is kept.
    pub countdown: Countdown,
}

impl<V: Validate> Applier<V> {
    /// The risky change that waits to be kept or reverted, if there is one.
    pub fn pending(&self) -> Option<&Pending> {
        self.pending.as_ref()
    }

    /// Tries `value` for the risky setting `key`, for the whole session or input type, or for
    /// one input `device`: sends it to the session without storing it, and returns when it is
    /// reverted unless [kept](Applier::keep). What is in effect now (as in
    /// [`SettingView`], with the user's config from `status`) is what [`Applier::revert`]
    /// restores.
    ///
    /// # Errors
    ///
    /// Nothing was sent then:
    /// [`ApplyError::NotRisky`] for a setting without the safety net (use [`Applier::set`]),
    /// [`ApplyError::PendingChange`] while another change waits to be kept or reverted,
    /// [`ApplyError::NoSession`] without a session to try it in, [`ApplyError::Lockout`] if it
    /// would leave no keyboard, no pointing device or no output that is on, and the errors of
    /// [`Applier::set`]. If a command fails, the commands sent before it are undone.
    pub async fn try_risky(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        status: &IncludeStatus,
        access: &WriteAccess,
    ) -> Result<Tried, ApplyError> {
        self.try_risky_all(device, &[(key, Some(value))], status, access)
            .await
    }

    /// Tries removing the stored value of the risky setting `key`, for the whole session or input
    /// type, or for one input `device`: sends the value in effect without it, as a row would show
    /// it then (what the user's config sets, else the default; for one device, the value of its
    /// type), and returns when it is reverted unless [kept](Applier::keep). Keeping removes the
    /// stored value. [`Tried::Unchanged`] if no value is stored: nothing was sent then.
    ///
    /// # Errors
    ///
    /// Like [`Applier::try_risky`].
    pub async fn try_risky_reset(
        &mut self,
        key: &str,
        device: Option<&str>,
        status: &IncludeStatus,
        access: &WriteAccess,
    ) -> Result<Tried, ApplyError> {
        self.try_risky_all(device, &[(key, None)], status, access)
            .await
    }

    /// Tries several risky settings of one input `device` (or of the whole session or input
    /// type) as one change, which is kept or reverted as a whole: the layouts with their
    /// variants. `changes` gives each key its new value, or `None` to remove the stored value as
    /// [`Applier::try_risky_reset`] does. The directives are sent in the order of the registry;
    /// a setting that [clears another one first](Setting::clears_first) that is in the change
    /// too sends that one at its default before. `None` if nothing changes (only resets of
    /// settings without a stored value): nothing was sent then.
    ///
    /// Another value for what waits takes its place, and a revert goes back to what was before the
    /// first. Only for the keymap (layouts, variants and options) the change that waited is kept
    /// instead, so a revert takes back the last one alone. Layouts added after those there are
    /// can't lock anyone out, so they are stored at once.
    ///
    /// # Errors
    ///
    /// Like [`Applier::try_risky`], for any of the settings.
    pub async fn try_risky_all(
        &mut self,
        device: Option<&str>,
        changes: &[(&str, Option<Value>)],
        status: &IncludeStatus,
        access: &WriteAccess,
    ) -> Result<Tried, ApplyError> {
        self.whole_waits()?;
        let keys: Vec<&str> = changes.iter().map(|(key, _)| *key).collect();
        self.follow_combination(&keys).await;
        let placed = self.placed_when_on(device, changes).await;
        let changes = placed.as_deref().unwrap_or(changes);
        let Some(earlier) = self.pending.take() else {
            return self.try_fresh(device, changes, status, access, false).await;
        };
        // Another value for what waits (a second mode or rotation before keeping the first):
        // tried in its place, and a revert still brings back what was before the first.
        let same_keys = earlier.device.as_deref() == device
            && changes.iter().all(|(key, _)| {
                *key == crate::outputs::POSITION || earlier.values().any(|tried| tried.key == *key)
            })
            // The place a display switched on got along with it isn't asked for again.
            && earlier.values().all(|tried| {
                tried.key == crate::outputs::POSITION
                    || changes.iter().any(|(key, _)| tried.key == *key)
            });
        let again = same_keys
            && changes.iter().all(|(key, change)| {
                earlier.values().any(|tried| {
                    tried.key == *key
                        && match change {
                            Some(value) => !tried.reset && *value == tried.value,
                            None => tried.reset,
                        }
                })
            });
        if again {
            let trial = Trial {
                commands: earlier.sent.clone(),
                countdown: earlier.countdown,
            };
            self.pending = Some(earlier);
            return Ok(Tried::Waits(trial));
        }
        let is_keymap = |key: &str| KEYMAP.contains(&key);
        if earlier.values().all(|tried| is_keymap(tried.key))
            && changes.iter().all(|(key, _)| is_keymap(key))
        {
            return self
                .keep_and_try(earlier, device, changes, status, access)
                .await;
        }
        if !same_keys {
            let key = earlier.key();
            self.pending = Some(earlier);
            return Err(ApplyError::PendingChange { key });
        }
        let before = (self.state.clone(), self.waiting.clone(), self.unsaved_since);
        match self.try_fresh(device, changes, status, access, true).await {
            Ok(Tried::Waits(trial)) => {
                if let Some(pending) = &mut self.pending {
                    pending.undo = earlier.undo;
                    pending.along = earlier.along;
                }
                Ok(Tried::Waits(trial))
            }
            Ok(other) => {
                // Stored without a trial, or nothing to change: what was tried before goes back
                // first. If sway can't take it back, nothing is stored and the trial still waits.
                self.pending = Some(earlier);
                let waiting = self.pending.clone();
                if let Err(error) = self.revert().await {
                    (self.state, self.waiting, self.unsaved_since) = before;
                    self.pending = waiting;
                    return Err(error);
                }
                Ok(other)
            }
            Err(error) => {
                self.pending = Some(earlier);
                Err(error)
            }
        }
    }

    /// Keeps `earlier`, which waited, and tries `changes` after it. If that doesn't work, `earlier`
    /// still waits.
    async fn keep_and_try(
        &mut self,
        earlier: Pending,
        device: Option<&str>,
        changes: &[(&str, Option<Value>)],
        status: &IncludeStatus,
        access: &WriteAccess,
    ) -> Result<Tried, ApplyError> {
        let before = (self.state.clone(), self.waiting.clone(), self.unsaved_since);
        self.pending = Some(earlier.clone());
        self.keep(access)?;
        let tried = self.try_fresh(device, changes, status, access, false).await;
        if matches!(tried, Err(_) | Ok(Tried::Unchanged)) {
            (self.state, self.waiting, self.unsaved_since) = before;
            self.pending = Some(earlier);
        }
        tried
    }

    /// [`Applier::try_risky_all`] while nothing waits, or `replacing` the change that waited: then
    /// a value the output runs with already (the one tried before) is still a trial, since a
    /// revert has to bring back what was before the first.
    async fn try_fresh(
        &mut self,
        device: Option<&str>,
        changes: &[(&str, Option<Value>)],
        status: &IncludeStatus,
        _access: &WriteAccess,
        replacing: bool,
    ) -> Result<Tried, ApplyError> {
        let (tried, settings_changed) = self.as_tried(device, changes)?;
        for (setting, _) in &settings_changed {
            self.touch(setting);
        }
        if settings_changed.is_empty() {
            return Ok(Tried::Unchanged);
        }
        for (setting, _) in &settings_changed {
            self.check_supported(setting)?;
        }
        let settings: Vec<&'static Setting> = settings_changed
            .iter()
            .map(|(setting, _)| *setting)
            .collect();
        let key = settings.first().map_or("", |setting| setting.key());
        let outputs = self.live_outputs(key, &settings).await?;
        let known = Known {
            devices: None,
            outputs: outputs
                .as_ref()
                .map(|outputs| outputs as &dyn SessionOutputs),
        };
        let (values, over) = targets(
            &settings_changed,
            device,
            &tried,
            status,
            self.compositor,
            known,
        );
        let (session, runs_as_tried) =
            as_running(&self.state, &settings_changed, device, outputs.as_ref());
        let mut snapshot = snapshot(&settings, device, &session, status, self.compositor, known);
        drop_leftover_variants(&mut snapshot, &session, device);
        let now = (&session, &snapshot);
        let then = (&tried, &over);
        let commands = sequence(now, then, &settings, device)?;
        let undo = sequence(then, now, &settings, device)?;
        let runs_as_tried = runs_as_tried && !replacing;
        if runs_as_tried || commands.is_empty() {
            // Nothing to try: the output runs with the new values already, or nothing changes
            // in the session (a mode sway chose is no longer stored), which then takes effect
            // after a reload of sway. The change is stored.
            let effect = if runs_as_tried {
                Effect::Live {
                    commands: Vec::new(),
                }
            } else {
                Effect::AfterReload
            };
            self.store_untried(tried, &settings_changed, device, &effect);
            return Ok(Tried::Stored(Applied {
                changed: true,
                effect,
                not_copied: Vec::new(),
            }));
        }
        let switches = settings_changed.iter().find_map(|(setting, _)| {
            let value = values.iter().find(|value| value.key == setting.key())?;
            switches(setting, &value.value)
        });
        let adds_layouts = self.only_adds_layouts(&settings_changed, device, &tried, status);
        let Some(client) = &mut self.client else {
            return Err(ApplyError::NoSession { key });
        };
        let sent = send_guarded(client, key, device, switches, &commands, &undo).await?;
        if undo.is_empty() || adds_layouts {
            // Nothing can bring back what was before (the mode of an output that is off, which
            // sway doesn't report): there is nothing to revert to, and nothing the change could
            // lock the user out of. Or the layouts the user types with are still there. It is
            // stored at once.
            let effect = Effect::Live { commands: sent };
            self.store_untried(tried, &settings_changed, device, &effect);
            return Ok(Tried::Stored(Applied {
                changed: true,
                effect,
                not_copied: Vec::new(),
            }));
        }

        let countdown = Countdown {
            deadline: Instant::now() + self.timeout(),
        };
        let mut values = values.into_iter();
        let Some(first) = values.next() else {
            return Ok(Tried::Unchanged);
        };
        self.pending = Some(Pending {
            device: device.map(str::to_owned),
            first,
            more: values.collect(),
            sent: sent.clone(),
            undo,
            countdown,
            along: Vec::new(),
            whole: None,
            overtaken: false,
        });
        Ok(Tried::Waits(Trial {
            commands: sent,
            countdown,
        }))
    }

    /// Whether `changed`, which makes the state `tried`, only adds keyboard layouts after those in
    /// effect, which keep their variants.
    fn only_adds_layouts(
        &self,
        changed: &[(&'static Setting, Option<Value>)],
        device: Option<&str>,
        tried: &State,
        status: &IncludeStatus,
    ) -> bool {
        let is_layouts = |setting: &Setting| [XKB_LAYOUT, XKB_VARIANT].contains(&setting.key());
        if !changed.iter().all(|(setting, _)| is_layouts(setting)) {
            return false;
        }
        let known = Known {
            devices: None,
            outputs: None,
        };
        let list = |state: &State, key: &str| {
            let setting = state.registry().get(key)?;
            let view = SettingView::of(setting, device, state, status, self.compositor, known);
            match view.value {
                Value::List(items) => Some(items),
                _ => None,
            }
        };
        let lists = |state: &State| Some((list(state, XKB_LAYOUT)?, list(state, XKB_VARIANT)?));
        let (Some((before, variants_before)), Some((after, variants_after))) =
            (lists(&self.state), lists(tried))
        else {
            return false;
        };
        let variant =
            |variants: &[String], index: usize| variants.get(index).cloned().unwrap_or_default();
        after.len() > before.len()
            && after.starts_with(&before)
            && (0..before.len())
                .all(|index| variant(&variants_before, index) == variant(&variants_after, index))
    }

    /// The state as it would be with `changes`, which also checks the keys, the device and the
    /// values, and the settings that change.
    #[allow(
        clippy::type_complexity,
        reason = "a state and the changes that make it, used once"
    )]
    fn as_tried(
        &self,
        device: Option<&str>,
        changes: &[(&str, Option<Value>)],
    ) -> Result<(State, Vec<(&'static Setting, Option<Value>)>), ApplyError> {
        let mut tried = self.state.clone();
        let mut settings_changed = Vec::new();
        for (index, (key, change)) in changes.iter().enumerate() {
            // The first is risky; a position can come along with it (a display switched on gets
            // its place in the same trial).
            let setting = if index > 0 && *key == crate::outputs::POSITION {
                self.state
                    .registry()
                    .get(key)
                    .ok_or_else(|| StateError::UnknownKey {
                        key: (*key).to_owned(),
                    })?
            } else {
                self.risky_setting(key)?
            };
            match change {
                Some(value) => {
                    tried.set(key, device, value.clone(), None)?;
                    settings_changed.push((setting, Some(value.clone())));
                }
                None => {
                    if tried.reset(key, device)? {
                        settings_changed.push((setting, None));
                    }
                }
            }
        }
        Ok((tried, settings_changed))
    }

    /// The outputs of the session, if one of `settings` is a setting of outputs: a value of an
    /// output that nothing sets is what the output runs with. `None` for other settings.
    ///
    /// # Errors
    ///
    /// [`ApplyError::NoSession`] without a session, [`ApplyError::Ipc`] if sway can't list its
    /// outputs.
    async fn live_outputs(
        &mut self,
        key: &'static str,
        settings: &[&'static Setting],
    ) -> Result<Option<Outputs>, ApplyError> {
        if !settings.iter().any(|setting| setting.sets_up_display()) {
            return Ok(None);
        }
        let Some(client) = &mut self.client else {
            return Err(ApplyError::NoSession { key });
        };
        let found = client.outputs().await.map_err(ApplyError::Ipc)?;
        Ok(Some(Outputs::new(&found)))
    }

    /// Stores a risky change that needs no safety net, as [`Applier::keep`] would, and notes how
    /// it takes `effect`: there is nothing to keep or revert.
    fn store_untried(
        &mut self,
        tried: State,
        changed: &[(&'static Setting, Option<Value>)],
        device: Option<&str>,
        effect: &Effect,
    ) {
        let before = std::mem::replace(&mut self.state, tried);
        self.unsaved_since = Some(Instant::now());
        for (setting, _) in changed {
            let was = before.get(setting.key(), device).cloned();
            if effect != &Effect::AfterReload {
                self.waiting.forget(setting.key(), device);
            }
            self.note(setting, device, effect, was);
        }
    }

    /// Keeps the pending risky change: stores its value (or for a reset, removes the stored one)
    /// like any other change, to be saved with [`Applier::persist`]. Nothing is sent; the value
    /// is in effect already.
    ///
    /// # Errors
    ///
    /// [`ApplyError::NothingPending`] if no change waits, and [`ApplyError::State`] if the value
    /// can't be stored (the change still waits then).
    pub fn keep(&mut self, _access: &WriteAccess) -> Result<Applied, ApplyError> {
        let pending = self.pending.take().ok_or(ApplyError::NothingPending)?;
        if let Some(whole) = &pending.whole {
            // The settings are in the state already: saved by the next persist.
            self.unsaved_since = Some(Instant::now());
            for key in &whole.keys {
                let device = key.device.as_deref();
                let was = whole.before.get(key.key, device).cloned();
                self.kept(key.key, device, was, pending.overtaken);
            }
            return Ok(Applied {
                changed: true,
                effect: kept_effect(pending.sent, pending.overtaken),
                not_copied: Vec::new(),
            });
        }
        let device = pending.device.as_deref();
        let mut state = self.state.clone();
        let stored = pending.values().try_for_each(|tried| {
            if tried.reset {
                state.reset(tried.key, device).map(drop)
            } else {
                state.set(tried.key, device, tried.value.clone(), None)
            }
        });
        let stored = stored.and_then(|()| {
            pending.along.iter().try_for_each(|(moved, place)| {
                state.set(crate::outputs::POSITION, Some(moved), place.clone(), None)
            })
        });
        if let Err(error) = stored {
            self.pending = Some(pending);
            return Err(error.into());
        }
        let before = std::mem::replace(&mut self.state, state);
        self.unsaved_since = Some(Instant::now());
        for tried in pending.values() {
            let was = before.get(tried.key, device).cloned();
            self.kept(tried.key, device, was, pending.overtaken);
        }
        Ok(Applied {
            changed: true,
            effect: kept_effect(pending.sent, pending.overtaken),
            not_copied: Vec::new(),
        })
    }

    /// Notes that the tried value of `key` was kept: it is in effect now, whatever waited for a
    /// reload before, unless sway reloaded meanwhile (`overtaken`) and runs the old value, `was`,
    /// until its next reload.
    fn kept(
        &mut self,
        key: &'static str,
        device: Option<&str>,
        was: Option<Value>,
        overtaken: bool,
    ) {
        self.waiting.forget(key, device);
        if overtaken && let Some(setting) = self.state.registry().get(key) {
            self.note(setting, device, &Effect::AfterReload, was);
        }
    }

    /// Moves other displays along with the risky change of a display's size that waits (a mode
    /// or a rotation), to `places` ("x,y" by display), so the layout keeps together while the
    /// user decides: sent now, stored when the change is kept, put back when it is reverted.
    ///
    /// # Errors
    ///
    /// [`ApplyError::NothingPending`] if no change waits, [`ApplyError::NoSession`] without a
    /// session, and the errors of rendering and sending the commands.
    pub async fn move_along(&mut self, places: &[(String, Value)]) -> Result<(), ApplyError> {
        let mut pending = self.pending.take().ok_or(ApplyError::NothingPending)?;
        let moved = self.send_along(&mut pending, places).await;
        self.pending = Some(pending);
        moved
    }

    async fn send_along(
        &mut self,
        pending: &mut Pending,
        places: &[(String, Value)],
    ) -> Result<(), ApplyError> {
        use crate::outputs::POSITION;
        let position =
            self.state
                .registry()
                .get(POSITION)
                .ok_or_else(|| StateError::UnknownKey {
                    key: POSITION.to_owned(),
                })?;
        let Some(client) = &mut self.client else {
            return Err(ApplyError::NoSession { key: POSITION });
        };
        let outputs = Outputs::new(&client.outputs().await.map_err(ApplyError::Ipc)?);
        for (device, place) in places {
            let mut moved = self.state.clone();
            moved.set(POSITION, Some(device), place.clone(), None)?;
            let commands = render(
                &moved,
                &BTreeMap::new(),
                position,
                Some(device),
                Target::Ipc,
            )?;
            // The first move of a display: Revert puts it back where it ran.
            let first = pending.along.iter().all(|(known, _)| known != device);
            let was = outputs
                .find(device)
                .and_then(|output| output.session_value(POSITION));
            if let (true, Some(was)) = (first, was) {
                let mut before = self.state.clone();
                before.set(POSITION, Some(device), was, None)?;
                pending.undo.extend(render(
                    &before,
                    &BTreeMap::new(),
                    position,
                    Some(device),
                    Target::Ipc,
                )?);
            }
            for command in &commands {
                client.run(command).await.map_err(ApplyError::Ipc)?;
                pending
                    .sent
                    .push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
            }
            pending.along.retain(|(known, _)| known != device);
            pending.along.push((device.clone(), place.clone()));
        }
        Ok(())
    }

    /// Reverts the pending risky change: sends the value that was in effect before it again.
    /// Call it when the user says so and when the [`Countdown`] has elapsed.
    ///
    /// # Errors
    ///
    /// [`ApplyError::NothingPending`] if no change waits, [`ApplyError::NoSession`] if the
    /// session is gone, and the first [`ApplyError::Ipc`] if sway rejects a command, after the
    /// others were sent too; the change no longer waits then, and a reload of sway brings back
    /// the stored value.
    pub async fn revert(&mut self) -> Result<Effect, ApplyError> {
        let pending = self.pending.take().ok_or(ApplyError::NothingPending)?;
        if let Some(whole) = pending.whole {
            return Ok(self.revert_whole(whole).await);
        }
        let Some(client) = &mut self.client else {
            return Err(ApplyError::NoSession {
                key: pending.first.key,
            });
        };
        let mut sent = Vec::with_capacity(pending.undo.len());
        let mut failed = None;
        for command in &pending.undo {
            let undone = match client.run(command).await {
                Ok(()) => command.render(Target::Ipc).map_err(ApplyError::Command),
                Err(error) => Err(ApplyError::Ipc(error)),
            };
            match undone {
                Ok(command) => sent.push(command),
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        // The trial marked the displays as changed here, which keeps their values from following
        // the combination until they are remembered: the next save does that (to what it was).
        if self.sessions.touched_displays() {
            self.unsaved_since.get_or_insert_with(Instant::now);
        }
        if let Some(error) = failed {
            return Err(error);
        }
        Ok(Effect::Live { commands: sent })
    }

    /// Changes the risky setting `key` without the safety net, for `sway-things set --yes` in
    /// scripts: sends the value if there is a session, and stores it. The lockout protection
    /// still applies: against the connected devices, or without a session, to switching off a
    /// whole type of keyboards or pointing devices.
    ///
    /// # Errors
    ///
    /// [`ApplyError::NotRisky`], [`ApplyError::PendingChange`] and [`ApplyError::Lockout`] as for
    /// [`Applier::try_risky`], and the errors of [`Applier::set`]. Nothing is stored if sway
    /// rejects the value.
    pub async fn set_risky_unchecked(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        _access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        self.nothing_pending()?;
        let setting = self.risky_setting(key)?;
        self.touch(setting);
        let mut changed = self.state.clone();
        changed.set(key, device, value.clone(), None)?;
        self.check_supported(setting)?;
        let commands = render(&changed, &BTreeMap::new(), setting, device, Target::Ipc)?;
        let effect = self
            .send_unchecked(setting, device, &value, &commands)
            .await?;
        let differs = self.state.get(key, device) != Some(&value);
        if differs {
            self.state = changed;
            self.unsaved_since = Some(Instant::now());
        }
        Ok(Applied {
            changed: differs,
            effect,
            not_copied: Vec::new(),
        })
    }

    /// Removes the stored value of the risky setting `key` without the safety net, for
    /// `sway-things reset --yes` in scripts: sends the value in effect without it if there is a
    /// session (as [`Applier::try_risky_reset`] would try it), and removes it. The lockout
    /// protection applies as for [`Applier::set_risky_unchecked`]. A setting the compositor
    /// doesn't support is removed without sending anything.
    ///
    /// # Errors
    ///
    /// Like [`Applier::set_risky_unchecked`]. Nothing is removed if sway rejects the value.
    pub async fn reset_risky_unchecked(
        &mut self,
        key: &str,
        device: Option<&str>,
        status: &IncludeStatus,
        _access: &WriteAccess,
    ) -> Result<Applied, ApplyError> {
        self.nothing_pending()?;
        let setting = self.risky_setting(key)?;
        self.touch(setting);
        let mut changed = self.state.clone();
        if !changed.reset(key, device)? {
            return Ok(Applied {
                changed: false,
                effect: Effect::NotStored,
                not_copied: Vec::new(),
            });
        }
        let effect =
            if let Err(ApplyError::Unsupported { unmet, .. }) = self.check_supported(setting) {
                Effect::Unsupported(unmet)
            } else {
                let outputs = match self.client {
                    Some(_) => self.live_outputs(setting.key(), &[setting]).await?,
                    None => None,
                };
                let known = Known {
                    devices: None,
                    outputs: outputs
                        .as_ref()
                        .map(|outputs| outputs as &dyn SessionOutputs),
                };
                let over = in_effect(
                    setting,
                    device,
                    &changed,
                    status,
                    self.compositor,
                    known,
                    Session::Ignored,
                );
                let value = over
                    .get(setting.key())
                    .cloned()
                    .unwrap_or_else(|| setting.default_value());
                let commands = render(&changed, &over, setting, device, Target::Ipc)?;
                self.send_unchecked(setting, device, &value, &commands)
                    .await?
            };
        self.state = changed;
        self.unsaved_since = Some(Instant::now());
        Ok(Applied {
            changed: true,
            effect,
            not_copied: Vec::new(),
        })
    }

    /// Sends `commands`, which set `setting` to `value`, without the safety net: guarded against
    /// a lockout, and without a session only checked against it.
    async fn send_unchecked(
        &mut self,
        setting: &'static Setting,
        device: Option<&str>,
        value: &Value,
        commands: &[SwayCmd],
    ) -> Result<Effect, ApplyError> {
        let switches = switches(setting, value);
        let Some(client) = &mut self.client else {
            if let Some(lockout) = switches.and_then(|switch| switch.lockout_unknown(device)) {
                return Err(ApplyError::Lockout {
                    key: setting.key(),
                    lockout,
                });
            }
            return Ok(Effect::NoSession);
        };
        let undo =
            render(&self.state, &BTreeMap::new(), setting, device, Target::Ipc).unwrap_or_default();
        if commands.is_empty() {
            // Nothing sway has a command for, such as a mode it is to choose again: the change
            // takes effect at the next reload.
            return Ok(Effect::AfterReload);
        }
        let sent = send_guarded(client, setting.key(), device, switches, commands, &undo).await?;
        Ok(Effect::Live { commands: sent })
    }

    /// Refuses a risky change while another one waits.
    pub(super) fn nothing_pending(&self) -> Result<(), ApplyError> {
        match &self.pending {
            Some(pending) => Err(ApplyError::PendingChange { key: pending.key() }),
            None => Ok(()),
        }
    }

    /// Refuses a setting the compositor doesn't support.
    fn check_supported(&self, setting: &'static Setting) -> Result<(), ApplyError> {
        let requirements = setting.requirements();
        self.compositor
            .check(requirements.min_sway, requirements.min_swayfx)
            .map_err(|unmet| ApplyError::Unsupported {
                key: setting.key(),
                unmet,
            })
    }

    /// `changes` with a place for the display `device` if they switch it on while it is off and
    /// don't place it themselves: right of the displays that are on, at the top of the one
    /// furthest right. sway would put it at 0,0, over another one. `None` to leave them as they
    /// are, also without a session.
    async fn placed_when_on<'a>(
        &mut self,
        device: Option<&str>,
        changes: &[(&'a str, Option<Value>)],
    ) -> Option<Vec<(&'a str, Option<Value>)>> {
        use crate::outputs::{ENABLED, POSITION};
        let device = device?;
        let switches_on = changes
            .iter()
            .any(|(key, value)| *key == ENABLED && *value == Some(Value::Bool(true)));
        // A place it has (in the settings, or in the change) is where it goes.
        let places = changes.iter().any(|(key, _)| *key == POSITION)
            || self.state.get(POSITION, Some(device)).is_some();
        if !switches_on || places {
            return None;
        }
        let client = self.client.as_mut()?;
        let outputs = Outputs::new(&client.outputs().await.ok()?);
        if outputs.find(device)?.is_enabled() {
            return None;
        }
        let furthest = outputs
            .enabled()
            .filter_map(crate::sway_outputs::Output::rect)
            .max_by_key(|rect| (rect.right(), std::cmp::Reverse(rect.y)))?;
        let mut with_place = changes.to_vec();
        with_place.push((
            POSITION,
            Some(Value::Text(format!("{},{}", furthest.right(), furthest.y))),
        ));
        Some(with_place)
    }

    /// The risky setting `key`.
    fn risky_setting(&self, key: &str) -> Result<&'static Setting, ApplyError> {
        let setting = self
            .state
            .registry()
            .get(key)
            .ok_or_else(|| StateError::UnknownKey {
                key: key.to_owned(),
            })?;
        if setting.apply() == Apply::Risky {
            Ok(setting)
        } else {
            Err(ApplyError::NotRisky { key: setting.key() })
        }
    }

    /// How long a risky change waits to be kept: the user's preference, or its default.
    pub(super) fn timeout(&self) -> Duration {
        let seconds = self.state.get(TIMEOUT, None).cloned().or_else(|| {
            self.state
                .registry()
                .get(TIMEOUT)
                .map(Setting::default_value)
        });
        match seconds {
            Some(Value::Integer(seconds)) => {
                Duration::from_secs(u64::try_from(seconds).unwrap_or(0))
            }
            _ => Duration::from_secs(15),
        }
    }
}

/// The effect of keeping what was `sent`: live, unless sway reloaded since (`overtaken`).
fn kept_effect(sent: Vec<String>, overtaken: bool) -> Effect {
    if overtaken {
        Effect::AfterReload
    } else {
        Effect::Live { commands: sent }
    }
}

/// What is in effect now for every setting of the directives of `settings`, which a revert
/// restores. Where nothing sets an output's value, that is what the output runs with (the mode
/// sway chose).
fn snapshot(
    settings: &[&'static Setting],
    device: Option<&str>,
    state: &State,
    status: &IncludeStatus,
    compositor: Compositor,
    known: Known<'_>,
) -> BTreeMap<String, Value> {
    settings
        .iter()
        .flat_map(|setting| {
            in_effect(
                setting,
                device,
                state,
                status,
                compositor,
                known,
                Session::Counts,
            )
        })
        .collect()
}

/// Drops the variants in `values` that have no layout (in `values`, else in `state`): they are left
/// over from a layout that is gone, have no effect, and sway couldn't be sent them.
fn drop_leftover_variants(
    values: &mut BTreeMap<String, Value>,
    state: &State,
    device: Option<&str>,
) {
    let stored = || {
        let of_device = device.and_then(|device| state.get(XKB_LAYOUT, Some(device)));
        of_device
            .or_else(|| state.get(XKB_LAYOUT, None))
            .cloned()
            .or_else(|| state.registry().get(XKB_LAYOUT).map(Setting::default_value))
    };
    let layouts = match values.get(XKB_LAYOUT).cloned().or_else(stored) {
        Some(Value::List(layouts)) => layouts.len(),
        _ => return,
    };
    if let Some(Value::List(variants)) = values.get_mut(XKB_VARIANT) {
        variants.truncate(layouts);
    }
}

/// `state` as the session runs: where an output runs with something else than what is stored
/// (an output stored as off that `hook displays` switched on), what it runs with, so a revert
/// brings that back and never the stored value. And whether the output runs with every value of
/// `changed` already.
fn as_running(
    state: &State,
    changed: &[(&'static Setting, Option<Value>)],
    device: Option<&str>,
    outputs: Option<&Outputs>,
) -> (State, bool) {
    let mut session = state.clone();
    let mut runs_as_tried = true;
    for (setting, change) in changed {
        let live = device
            .and_then(|device| outputs?.find(device))
            .and_then(|output| output.session_value(setting.key()));
        if let (Some(live), Some(stored)) = (&live, session.get(setting.key(), device)) {
            // A value sway reports that the state can't hold is left out: the stored one stays.
            if live != stored {
                #[allow(
                    clippy::let_underscore_must_use,
                    reason = "a value the state can't hold leaves the stored one, which is what counts here"
                )]
                let _ = session.set(setting.key(), device, live.clone(), None);
            }
        }
        runs_as_tried &= live.is_some() && live.as_ref() == change.as_ref();
    }
    (session, runs_as_tried)
}

/// The value each setting of a risky change is tried with, and the values in effect of the
/// directives of the settings whose stored value is removed: what the user's config sets, else
/// the default. Without the stored value, sway chooses again at its next reload, so what an output
/// runs with now doesn't count.
fn targets(
    changed: &[(&'static Setting, Option<Value>)],
    device: Option<&str>,
    tried: &State,
    status: &IncludeStatus,
    compositor: Compositor,
    known: Known<'_>,
) -> (Vec<TriedValue>, BTreeMap<String, Value>) {
    let mut over = BTreeMap::new();
    let mut values = Vec::with_capacity(changed.len());
    for (setting, change) in changed {
        let value = if let Some(value) = change {
            value.clone()
        } else {
            let effect = in_effect(
                setting,
                device,
                tried,
                status,
                compositor,
                known,
                Session::Ignored,
            );
            let value = effect
                .get(setting.key())
                .cloned()
                .unwrap_or_else(|| setting.default_value());
            over.extend(effect);
            value
        };
        values.push(TriedValue {
            key: setting.key(),
            value,
            reset: change.is_none(),
        });
    }
    (values, over)
}

/// Whether what an output runs with now counts as the value in effect where nothing sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    /// It does: the value to go back to.
    Counts,
    /// It doesn't: the value without a stored one, which sway chooses again at its next reload.
    Ignored,
}

/// The value in effect for each setting of the directive of `setting` in `state`, as a row shows
/// it ([`SettingView`]).
fn in_effect(
    setting: &'static Setting,
    device: Option<&str>,
    state: &State,
    status: &IncludeStatus,
    compositor: Compositor,
    known: Known<'_>,
    session: Session,
) -> BTreeMap<String, Value> {
    state
        .registry()
        .group(setting)
        .map(|member| {
            let view = SettingView::of(member, device, state, status, compositor, known);
            let value = if session == Session::Ignored && view.source == Source::Session {
                member.default_value()
            } else {
                view.value
            };
            (member.key().to_owned(), value)
        })
        .collect()
}

/// A state, and the values to use in place of its own.
type Values<'a> = (&'a State, &'a BTreeMap<String, Value>);

/// The commands that change `settings` from the values in `from` to those in `to`: each
/// directive once, in the order of the registry. A setting that [clears another one
/// first](Setting::clears_first) that is among them sends that one at its default before, as it
/// fits the values in `from`.
fn sequence(
    (from, from_over): Values<'_>,
    (to, to_over): Values<'_>,
    settings: &[&'static Setting],
    device: Option<&str>,
) -> Result<Vec<SwayCmd>, ApplyError> {
    let registry = to.registry();
    let among = |key: &str| settings.iter().any(|setting| setting.key() == key);
    let mut commands = Vec::new();
    for setting in settings {
        let Some(cleared) = setting
            .clears_first()
            .filter(|key| among(key))
            .and_then(|key| registry.get(key))
        else {
            continue;
        };
        let mut over = from_over.clone();
        over.insert(cleared.key().to_owned(), cleared.default_value());
        commands.extend(render(from, &over, cleared, device, Target::Ipc)?);
    }
    let mut sent: Vec<&str> = Vec::new();
    for setting in registry.iter().filter(|setting| among(setting.key())) {
        if sent.contains(&setting.key()) {
            continue;
        }
        sent.extend(registry.group(setting).map(Setting::key));
        commands.extend(render(to, to_over, setting, device, Target::Ipc)?);
    }
    Ok(commands)
}

/// Refuses a change that `switches` devices or outputs if it would leave the session without a
/// keyboard, a pointing device or an output that is on, then sends `commands`. After a command failed, `undo` restores what was
/// sent before it, as far as sway allows. Returns the commands as sent.
async fn send_guarded(
    client: &mut Client,
    key: &'static str,
    device: Option<&str>,
    switches: Option<Switch>,
    commands: &[SwayCmd],
    undo: &[SwayCmd],
) -> Result<Vec<String>, ApplyError> {
    let lockout = match switches {
        Some(Switch::Inputs(kind, sending)) => {
            let devices = Devices::new(&client.inputs().await.map_err(ApplyError::Ipc)?);
            devices.lockout(kind, device, sending)
        }
        Some(Switch::Outputs(enabled)) => {
            let outputs = Outputs::new(&client.outputs().await.map_err(ApplyError::Ipc)?);
            outputs.lockout(device, enabled)
        }
        None => None,
    };
    if let Some(lockout) = lockout {
        return Err(ApplyError::Lockout { key, lockout });
    }
    let mut sent = Vec::with_capacity(commands.len());
    for command in commands {
        if let Err(error) = client.run(command).await {
            if !sent.is_empty() {
                // Best effort: the error of the command that failed is what counts.
                let _ = client.run_all(undo).await;
            }
            return Err(ApplyError::Ipc(error));
        }
        sent.push(command.render(Target::Ipc).map_err(ApplyError::Command)?);
    }
    Ok(sent)
}

/// What a change switches on or off, for the lockout protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Switch {
    /// Input devices of a type, to a sending mode (sway's `events` option).
    Inputs(InputType, Sending),
    /// Outputs, on or off.
    Outputs(bool),
}

impl Switch {
    /// What the change could leave the user without when the session's devices and outputs
    /// aren't known.
    fn lockout_unknown(self, device: Option<&str>) -> Option<Lockout> {
        match self {
            Self::Inputs(kind, sending) => Lockout::without_devices(kind, device, sending),
            Self::Outputs(enabled) => Outputs::lockout_unknown(device, enabled),
        }
    }
}

/// What `value` of `setting` switches on or off: input devices (sway's `events` option) or
/// outputs (`enable`, `disable`).
fn switches(setting: &Setting, value: &Value) -> Option<Switch> {
    let mapping = setting.sway()?;
    let directive = mapping.directive();
    if directive.block == Block::Output && directive.name == "enable" {
        return match value {
            Value::Bool(enabled) => Some(Switch::Outputs(*enabled)),
            _ => None,
        };
    }
    if directive.block != Block::Input || directive.name != "events" {
        return None;
    }
    let Scope::PerDevice(kind) = setting.scope() else {
        return None;
    };
    let sending = match value {
        Value::Bool(true) => Sending::Enabled,
        Value::Bool(false) => Sending::Disabled,
        Value::Choice(id) => match id.as_str() {
            "disabled" => Sending::Disabled,
            "disabled_on_external_mouse" => Sending::DisabledOnExternalMouse,
            _ => Sending::Enabled,
        },
        _ => return None,
    };
    Some(Switch::Inputs(kind, sending))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Countdown;

    #[test]
    fn a_countdown_elapses_at_its_deadline() {
        let countdown = Countdown {
            deadline: Instant::now() + Duration::from_millis(20),
        };
        assert!(countdown.remaining() > Duration::ZERO);
        async_io::block_on(countdown.elapsed());
        assert_eq!(countdown.remaining(), Duration::ZERO);
        assert!(Instant::now() >= countdown.deadline());
    }
}
