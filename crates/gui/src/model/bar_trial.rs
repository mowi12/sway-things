// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Setting up a bar in place of the user's own, and back, without editing their config.
//!
//! Where the user's sway config starts their bar in a `bar { … }` block before our include,
//! [`BarController::try_out`] stores the bar with the IDs of theirs (`bar.take_over`) and reloads
//! sway, which then runs Sway Things' waybar as their first bar and nothing for the others
//! ([`sway_things_core::bar::takeover`]). The new bar waits to be kept: the window's banner says
//! that it starts, then asks for 15 seconds once Sway Things' waybar runs, on whichever page the
//! user is. Without _Keep_ everything of the bar is as before again. It goes back at once if
//! Sway Things' waybar ends, or doesn't run 6 seconds after the reload, and the Bar page says
//! why ([`SwitchedBack`]), with what waybar wrote ([`takeover::log_errors`]), or with the commands
//! that turn waybar's systemd service off where that runs the bar and ours gave way to it.

use std::time::{Duration, Instant, SystemTime};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::bar::{Modules, WaybarFiles, process, takeover};
use sway_things_core::registry::{Value, bar as keys};

use super::{BarController, Changed};
use crate::i18n::{Msg, msg};

/// How long a new bar waits to be kept.
const KEEP_FOR: Duration = Duration::from_secs(15);
/// How long after the reload Sway Things' waybar must run.
const STARTS_WITHIN: Duration = Duration::from_secs(6);
/// How long a reload may take to start: after that, an idle model counts as reloaded.
const RELOAD_STARTS: Duration = Duration::from_secs(2);
/// How often what runs is looked at meanwhile.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// A change of the bar: settings, each with what is stored for it (`None` for the default), and
/// the module definitions where they change too.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BarChange {
    /// The settings.
    pub values: Vec<(&'static str, Option<Value>)>,
    /// The module definitions.
    pub modules: Option<Modules>,
}

/// Where a new bar that waits to be kept stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarTrial {
    /// sway reloads, and Sway Things' waybar doesn't run yet.
    Starting,
    /// It runs since then and can be kept.
    Running(Instant),
}

impl BarTrial {
    /// How long it can still be kept, once Sway Things' waybar runs.
    pub fn left(self) -> Option<Duration> {
        match self {
            Self::Starting => None,
            Self::Running(since) => Some(KEEP_FOR.saturating_sub(since.elapsed())),
        }
    }
}

/// Why the bar before came back without the user's asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchedBack {
    /// The reason.
    pub why: Msg,
    /// What waybar wrote.
    pub log: Vec<String>,
    /// The commands for waybar's systemd service, where Sway Things' waybar gave way to it.
    pub service: Option<process::Commands>,
}

/// A new bar that waits to be kept.
#[derive(Debug, Clone)]
struct Trial {
    /// When it started, by the clock of the main loop and of the files.
    started: Instant,
    started_at: SystemTime,
    /// Whether the model was seen busy with the reload.
    busy_seen: bool,
    /// When sway was done reloading, once it was.
    reloaded: Option<Instant>,
    /// Since when Sway Things' waybar runs, once it does.
    running: Option<Instant>,
    /// The bar before.
    before: BarChange,
}

/// The trial part of the model.
#[derive(Debug, Default)]
pub(super) struct Trials {
    /// The bar that waits to be kept.
    now: Option<Trial>,
    /// Why the last one wasn't.
    back: Option<SwitchedBack>,
    /// What couldn't be taken over from the user's waybar config.
    notes: Vec<String>,
    /// The bar before one that was kept, for the Bar page to take back.
    replaced: Option<BarChange>,
}

/// What runs while a new bar waits to be kept.
#[derive(Debug, Default)]
struct Seen {
    /// Whether a waybar with the config of Sway Things runs.
    ours: bool,
    /// Where none does and waybar's systemd service runs one: the commands that turn the service
    /// off and on again. Sway Things' waybar gives way to that one.
    service: Option<process::Commands>,
}

impl Seen {
    /// Looks for waybars, ours with the config `files`.
    ///
    /// # Blocking
    ///
    /// Reads `/proc`, and asks systemd about waybar's unit where one of it runs.
    fn read(files: Option<&WaybarFiles>) -> Self {
        let running = process::running();
        let ours = files.is_some_and(|files| running.iter().any(|waybar| waybar.runs(files)));
        let service = (!ours && running.iter().any(|waybar| waybar.unit))
            .then(|| process::unit_commands(process::UnitFile::read_blocking().enabled));
        Self { ours, service }
    }
}

/// Why Sway Things' waybar doesn't run after the reload: it `ended` right after it started, it
/// gave way to waybar's systemd `service`, or it didn't start.
fn why_not_running(ended: bool, service: bool) -> Msg {
    if ended {
        msg!(
            "Your own bar is back, because Sway Things' Waybar ended right after it started. What \
             Waybar said is below."
        )
    } else if service {
        msg!("Your own bar is back, because waybar's systemd service runs the bar")
    } else {
        msg!("Your own bar is back, because Sway Things' Waybar didn't start. Is waybar installed?")
    }
}

impl BarController {
    /// The bars of the user's sway config that Sway Things' can show in place of.
    pub fn takeable(&self) -> Vec<String> {
        self.bars()
            .iter()
            .filter(|bar| bar.can_take())
            .map(|bar| bar.id.clone())
            .collect()
    }

    /// Stores `change`. Where it changes which bars of the user's Sway Things' shows in place of,
    /// sway reloads after it, as only that starts and ends them.
    pub fn apply(&self, change: BarChange) {
        self.set_import_notes(Vec::new());
        // The definitions first: the lists may name groups only they define.
        if let Some(modules) = change.modules {
            self.set_modules(modules);
        }
        let reloads = change.values.iter().any(|(key, _)| *key == keys::TAKE_OVER);
        for (key, value) in change.values {
            match value {
                Some(value) => self.model.set(key, None, value),
                None => self.model.reset(key, None),
            }
        }
        if reloads {
            self.model.reload_sway();
        }
    }

    /// Stores `change`, a bar that shows in place of the user's own, and has it wait to be kept;
    /// `before` is what it changes, as it is now.
    pub fn try_out(&self, change: BarChange, before: BarChange) {
        self.apply(change);
        {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            trials.back = None;
            trials.now = Some(Trial {
                started: Instant::now(),
                started_at: SystemTime::now(),
                busy_seen: false,
                reloaded: None,
                running: None,
                before,
            });
        }
        self.model.changed(Changed::nothing());
        self.look_again();
    }

    /// The new bar that waits to be kept.
    pub fn trial(&self) -> Option<BarTrial> {
        let trials = self.model.imp().bar_trials.borrow();
        let trial = trials.now.as_ref()?;
        Some(trial.running.map_or(BarTrial::Starting, BarTrial::Running))
    }

    /// Why the bar before came back by itself, until the next one is set up.
    pub fn switched_back(&self) -> Option<SwitchedBack> {
        self.model.imp().bar_trials.borrow().back.clone()
    }

    /// What couldn't be taken over from the user's waybar config, until the next change.
    pub fn import_notes(&self) -> Vec<String> {
        self.model.imp().bar_trials.borrow().notes.clone()
    }

    /// Notes what couldn't be taken over from the user's waybar config.
    pub fn set_import_notes(&self, notes: Vec<String>) {
        self.model.imp().bar_trials.borrow_mut().notes = notes;
        self.model.changed(Changed::nothing());
    }

    /// Keeps the new bar.
    pub fn keep(&self) {
        {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            trials.replaced = trials.now.take().map(|trial| trial.before);
        }
        self.model.changed(Changed::nothing());
    }

    /// The bar that a new one replaced for good since the last call, to take that back.
    pub fn take_replaced(&self) -> Option<BarChange> {
        self.model.imp().bar_trials.borrow_mut().replaced.take()
    }

    /// Goes back to the bar before the new one that waits.
    pub fn revert(&self) {
        self.go_back(None);
    }

    /// Goes back to the bar before, noting why, if it wasn't the user.
    fn go_back(&self, why: Option<SwitchedBack>) {
        let trial = {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            trials.back = why;
            trials.now.take()
        };
        if let Some(trial) = trial {
            self.apply(trial.before);
        }
        self.model.changed(Changed::nothing());
    }

    /// Looks at what runs in a moment, and again while a new bar waits.
    fn look_again(&self) {
        let model = self.model.downgrade();
        glib::timeout_add_local_once(LOOK_EVERY, move || {
            let Some(model) = model
                .upgrade()
                .filter(|model| model.bar().trial().is_some())
            else {
                return;
            };
            let files = model.bar().waybar_files();
            let model = model.downgrade();
            glib::spawn_future_local(async move {
                let seen = gtk::gio::spawn_blocking(move || Seen::read(files.as_ref()))
                    .await
                    .unwrap_or_default();
                if let Some(model) = model.upgrade() {
                    model.bar().check_trial(seen);
                    model.bar().look_again();
                }
            });
        });
    }

    /// Follows the new bar with what was `seen` to run: notes when sway reloaded and when Sway
    /// Things' waybar runs, and goes back when the time to keep it is up, when it ends, or when
    /// it doesn't run [`STARTS_WITHIN`] after the reload (at once if the launcher says it can't
    /// run waybar).
    fn check_trial(&self, seen: Seen) {
        let busy = self.model.is_busy();
        let (started_at, running, reloaded) = {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            let Some(trial) = trials.now.as_mut() else {
                return;
            };
            trial.busy_seen |= busy;
            if trial.reloaded.is_none()
                && !busy
                && (trial.busy_seen || trial.started.elapsed() >= RELOAD_STARTS)
            {
                trial.reloaded = Some(Instant::now());
            }
            // Before the reload it can only be one that ran already, which ends then.
            if seen.ours && trial.reloaded.is_some() && trial.running.is_none() {
                trial.running = Some(Instant::now());
                self.model.changed(Changed::nothing());
            }
            (trial.started_at, trial.running, trial.reloaded)
        };
        let errors = || takeover::log_errors(started_at, 8);
        let back = match (running, reloaded) {
            (Some(_), _) if !seen.ours => SwitchedBack {
                why: msg!("Your own bar is back, because Sway Things' Waybar ended"),
                log: errors(),
                service: None,
            },
            (Some(since), _) if since.elapsed() >= KEEP_FOR => SwitchedBack {
                why: msg!("Your own bar is back, because the new one wasn't kept"),
                log: Vec::new(),
                service: None,
            },
            (None, Some(reloaded)) => {
                // sway ran the launcher (it wrote its log), but no waybar of ours runs a moment
                // later: it ended at once.
                let ended = takeover::log_written(started_at).is_some_and(|written| {
                    written
                        .elapsed()
                        .is_ok_and(|elapsed| elapsed >= Duration::from_secs(1))
                });
                if !ended && reloaded.elapsed() < STARTS_WITHIN {
                    return;
                }
                SwitchedBack {
                    why: why_not_running(ended, seen.service.is_some()),
                    log: errors(),
                    service: seen.service.filter(|_| !ended),
                }
            }
            _ => return,
        };
        self.go_back(Some(back));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::tr;

    #[test]
    fn a_switch_that_gave_way_to_the_service_says_so() {
        let service = tr(why_not_running(false, true));
        assert!(service.contains("systemd service"), "{service}");
        // Ours started and ended: that is why, whatever else runs.
        assert_eq!(why_not_running(true, true), why_not_running(true, false));
        let missing = tr(why_not_running(false, false));
        assert!(missing.contains("Is waybar installed?"), "{missing}");
    }

    #[test]
    fn a_new_bar_can_be_kept_once_it_runs() {
        assert_eq!(BarTrial::Starting.left(), None);
        let left = BarTrial::Running(Instant::now()).left();
        assert!(left.is_some_and(|left| left <= KEEP_FOR && left > KEEP_FOR / 2));
    }
}
