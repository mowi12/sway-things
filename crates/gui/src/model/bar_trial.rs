// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Setting up another bar, which waits to be kept.
//!
//! [`BarController::try_out`] stores the new bar. The window's banner says that it starts, then
//! asks once it is saved and shows, on whichever page the user is, for as long as the safety net
//! waits ([`safety_net_timeout`]). Without _Keep_ everything of the bar is as before again. It goes
//! back at once if the new bar ends, or doesn't show 6 seconds after it was set up, and the Bar
//! page says why ([`SwitchedBack`]), with what waybar wrote ([`takeover::log_errors`]), or with the
//! commands that turn waybar's systemd service off where that runs the bar and ours gave way to it.
//!
//! If the app ends meanwhile, its next start takes the new bar back ([`sway_things_core::bar::trial`]).
//!
//! A bar can also show in place of the user's own, without editing their config. Where the user's sway config starts their bar in a `bar { … }` block before our include,
//! [`BarController::apply`] stores the bar with the IDs of theirs (`bar.take_over`) and reloads
//! sway, which then runs Sway Things' waybar as their first bar and nothing for the others
//! ([`sway_things_core::bar::takeover`]).

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use sway_things_core::apply::safety_net_timeout;
use sway_things_core::bar::trial::Unfinished;
use sway_things_core::bar::{Modules, WaybarFiles, process, swaybar, takeover};
use sway_things_core::registry::{Value, bar as keys};
use sway_things_core::state::StoredBar;

use super::{BarController, BarOp, Changed, Op, SessionOp};
use crate::i18n::{Msg, msg};

/// How long after it was set up the new bar must show.
const STARTS_WITHIN: Duration = Duration::from_secs(6);
/// How long a reload may take to start: after that, an idle model counts as reloaded.
const RELOAD_STARTS: Duration = Duration::from_secs(2);
/// How long the new bar may take to be saved, once nothing else is done.
const SAVED_WITHIN: Duration = Duration::from_secs(10);
/// How many looks in a row must miss a swaybar that showed: a reload of sway makes it anew.
const SWAYBAR_MISSED: u32 = 3;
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
    /// It isn't saved or doesn't show yet.
    Starting,
    /// It shows and can be kept until then.
    Running(Instant),
}

impl BarTrial {
    /// How long it can still be kept, once it shows.
    pub fn left(self) -> Option<Duration> {
        match self {
            Self::Starting => None,
            Self::Running(until) => Some(until.saturating_duration_since(Instant::now())),
        }
    }
}

/// What shows again without the new bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarBefore {
    /// The bar the user's sway config starts.
    Own,
    /// Another bar set up here.
    Here,
    /// None of Sway Things, and none it knows of.
    Nothing,
}

impl BarBefore {
    /// What a `change` from `before` replaces.
    fn of(change: &BarChange, before: &BarChange) -> Self {
        let value = |of: &BarChange, key| {
            let found = of.values.iter().find(|(name, _)| *name == key);
            found.and_then(|(_, value)| value.clone())
        };
        if value(change, keys::TAKE_OVER).is_some() {
            return Self::Own;
        }
        match value(before, keys::BACKEND) {
            Some(Value::Choice(program)) if program != "none" => Self::Here,
            _ => Self::Nothing,
        }
    }

    /// That it is back.
    fn is_back(self) -> Msg {
        match self {
            Self::Own => msg!("Your own bar is back."),
            Self::Here => msg!("The bar from before is back."),
            Self::Nothing => msg!("The new bar is gone again."),
        }
    }
}

/// Why the bar before came back without the user's asking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchedBack {
    /// What shows again.
    pub what: Msg,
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
    /// When it was saved and sway was done reloading, once it was.
    set_up: Option<Instant>,
    /// Until when it can be kept, once it shows.
    until: Option<Instant>,
    /// How many looks in a row missed it since.
    missed: u32,
    /// How long it waits to be kept.
    keep_for: Duration,
    /// Whether swaybar shows it, not waybar.
    swaybar: bool,
    /// What it replaces.
    replaces: BarBefore,
    /// Whether the user kept it, which is being written down.
    kept: bool,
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
    /// The bar as it was stored before another one was set up, for the history.
    noted: Option<StoredBar>,
}

impl Trials {
    /// Notes `bar`, which another one is about to replace.
    pub(super) fn note(&mut self, bar: Option<StoredBar>) {
        self.noted = bar;
    }

    /// The new bar that waits is kept: the one before is for the Bar page to take back.
    pub(super) fn kept(&mut self) {
        if let Some(trial) = self.now.take() {
            self.replaced = Some(trial.before);
        }
    }

    /// The bar noted last, once.
    pub(super) fn noted(&mut self) -> Option<StoredBar> {
        self.noted.take()
    }
}

/// What runs while a new bar waits to be kept.
#[derive(Debug, Default)]
struct Seen {
    /// Whether the new bar shows: a waybar with the config of Sway Things runs, or sway shows the
    /// swaybar of Sway Things.
    ours: bool,
    /// Whether waybar ended when it read its files again.
    ended: bool,
    /// Where none does and waybar's systemd service runs one: the commands that turn the service
    /// off and on again. Sway Things' waybar gives way to that one.
    service: Option<process::Commands>,
}

impl Seen {
    /// Looks for swaybar where that is the program (`swaybar`), in the session on `socket`, else for
    /// waybars, ours with the config `files`.
    async fn look(swaybar: bool, files: Option<WaybarFiles>, socket: Option<PathBuf>) -> Self {
        if swaybar {
            return Self {
                ours: match socket {
                    Some(socket) => swaybar::shows(socket).await,
                    None => false,
                },
                ..Self::default()
            };
        }
        gtk::gio::spawn_blocking(move || Self::read(files.as_ref()))
            .await
            .unwrap_or_default()
    }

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
        let ended = !ours && process::last_problem() == Some(process::ProcessError::Ended);
        Self {
            ours,
            ended,
            service,
        }
    }
}

/// Why the new bar doesn't show: with `swaybar`, sway made none; else Sway Things' waybar `ended`
/// right after it started, it gave way to waybar's systemd `service`, or it didn't start.
fn why_not_running(swaybar: bool, ended: bool, service: bool) -> Msg {
    if swaybar {
        msg!("Sway didn't show the new bar.")
    } else if ended {
        msg!("Sway Things' Waybar ended right after it started.")
    } else if service {
        msg!("waybar's systemd service runs the bar.")
    } else {
        msg!("Sway Things' Waybar didn't start. Is waybar installed?")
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

    /// Stores `change`, another bar than now, and has it wait to be kept; `before` is what it
    /// changes, as it is now.
    pub fn try_out(&self, change: BarChange, before: BarChange) {
        let swaybar = change.values.iter().any(|(key, value)| {
            *key == keys::BACKEND && *value == Some(Value::Choice("swaybar".to_owned()))
        });
        let replaces = BarBefore::of(&change, &before);
        let keep_for = self.keeps_for();
        let note = SessionOp::Bar(BarOp::Note(Some(change.clone())));
        self.model.queue(Op::Session(note));
        self.apply_anew(change);
        {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            trials.back = None;
            trials.now = Some(Trial {
                started: Instant::now(),
                started_at: SystemTime::now(),
                busy_seen: false,
                set_up: None,
                until: None,
                missed: 0,
                keep_for,
                swaybar,
                replaces,
                kept: false,
                before,
            });
        }
        self.model.changed(Changed::nothing());
        self.look_again();
    }

    /// How long a new bar waits to be kept.
    pub fn keeps_for(&self) -> Duration {
        self.model
            .with_state(safety_net_timeout)
            .unwrap_or_default()
    }

    /// Stores `change`, another bar than now, for good: without a question, as it doesn't show yet or
    /// is the user's own.
    pub fn replace(&self, change: BarChange) {
        self.model
            .queue(Op::Session(SessionOp::Bar(BarOp::Note(None))));
        self.apply_anew(change);
        self.model
            .queue(Op::Session(SessionOp::Bar(BarOp::Replaced)));
    }

    /// Stores `change`, another bar as a whole: its waybar starts even if the one of before ended.
    fn apply_anew(&self, change: BarChange) {
        self.model
            .queue(Op::Session(SessionOp::Bar(BarOp::StartAnew)));
        self.apply(change);
    }

    /// The new bar that waits to be kept.
    pub fn trial(&self) -> Option<BarTrial> {
        let trials = self.model.imp().bar_trials.borrow();
        let trial = trials.now.as_ref()?;
        Some(trial.until.map_or(BarTrial::Starting, BarTrial::Running))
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

    /// Keeps the new bar. It waits no longer once that is on the disk ([`BarOp::Keep`]), so
    /// what the user sees kept also is if the app ends.
    pub fn keep(&self) {
        let keeps = {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            let trial = trials.now.as_mut();
            trial.is_some_and(|trial| !std::mem::replace(&mut trial.kept, true))
        };
        if keeps {
            self.model.queue(Op::Session(SessionOp::Bar(BarOp::Keep)));
        }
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
            if trials.now.as_ref().is_some_and(|trial| trial.kept) {
                return;
            }
            trials.back = why;
            trials.now.take()
        };
        if let Some(trial) = trial {
            self.apply_anew(trial.before);
            self.model
                .queue(Op::Session(SessionOp::Bar(BarOp::Reverted)));
        }
        self.model.changed(Changed::nothing());
    }

    /// Takes back a new bar that nobody kept before the app ended.
    pub(super) fn take_back(&self, unfinished: Unfinished) {
        let change = |values| BarChange {
            values,
            modules: None,
        };
        let (after, mut before) = (change(unfinished.after), change(unfinished.before));
        let what = BarBefore::of(&after, &before).is_back();
        if let Some((items, now)) = unfinished.modules {
            before.modules = Some(items);
            // What they are a change of, also before the first read.
            self.know_modules(now);
        }
        self.model.imp().bar_trials.borrow_mut().back = Some(SwitchedBack {
            what,
            why: msg!("Sway Things ended before you kept the new one."),
            log: Vec::new(),
            service: None,
        });
        self.apply_anew(before);
        self.model
            .queue(Op::Session(SessionOp::Bar(BarOp::Reverted)));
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
            let socket = model.socket();
            let trials = model.imp().bar_trials.borrow();
            let swaybar = trials.now.as_ref().is_some_and(|trial| trial.swaybar);
            drop(trials);
            let model = model.downgrade();
            glib::spawn_future_local(async move {
                let seen = Seen::look(swaybar, files, socket).await;
                if let Some(model) = model.upgrade() {
                    model.bar().check_trial(seen);
                    model.bar().look_again();
                }
            });
        });
    }

    /// Follows the new bar with what was `seen` to run: notes when it is set up and when it shows,
    /// and goes back when the time to keep it is up, when it ends, when it can't be saved, or when
    /// it doesn't show [`STARTS_WITHIN`] after it was set up (at once if waybar ended).
    fn check_trial(&self, seen: Seen) {
        let busy = self.model.is_busy();
        // Kept, it must be on the disk: what is only in memory ends with the app.
        let saved = self.model.save_wanted().is_none();
        let trial = {
            let mut trials = self.model.imp().bar_trials.borrow_mut();
            let Some(trial) = trials.now.as_mut().filter(|trial| !trial.kept) else {
                return;
            };
            trial.busy_seen |= busy;
            if trial.set_up.is_none()
                && !busy
                && saved
                && (trial.busy_seen || trial.started.elapsed() >= RELOAD_STARTS)
            {
                trial.set_up = Some(Instant::now());
            }
            trial.missed = if seen.ours { 0 } else { trial.missed + 1 };
            // Before that it can only be one that ran already.
            let shows = seen.ours && trial.set_up.is_some() && trial.until.is_none();
            if shows {
                trial.until = Some(Instant::now() + trial.keep_for);
            }
            let now = trial.clone();
            drop(trials);
            if shows {
                self.model.changed(Changed::nothing());
            }
            now
        };
        let back = |why, service| SwitchedBack {
            what: trial.replaces.is_back(),
            why,
            log: Vec::new(),
            service,
        };
        let errors = || {
            if trial.swaybar {
                Vec::new()
            } else {
                takeover::log_errors(trial.started_at, 8)
            }
        };
        let missed = if trial.swaybar { SWAYBAR_MISSED } else { 1 };
        let back = match (trial.until, trial.set_up) {
            (Some(_), _) if trial.missed >= missed => SwitchedBack {
                log: errors(),
                ..back(msg!("The new one ended."), None)
            },
            (Some(until), _) if until <= Instant::now() => {
                back(msg!("The new one wasn't kept."), None)
            }
            (None, Some(set_up)) => {
                // sway ran the launcher (it wrote its log), but no waybar of ours runs a moment
                // later: it ended at once.
                let launched = !trial.swaybar
                    && takeover::log_written(trial.started_at).is_some_and(|written| {
                        written
                            .elapsed()
                            .is_ok_and(|elapsed| elapsed >= Duration::from_secs(1))
                    });
                let ended = launched || seen.ended;
                if !ended && set_up.elapsed() < STARTS_WITHIN {
                    return;
                }
                let service = seen.service.filter(|_| !ended);
                SwitchedBack {
                    log: errors(),
                    ..back(
                        why_not_running(trial.swaybar, ended, service.is_some()),
                        service,
                    )
                }
            }
            (None, None) if !busy && !saved && trial.started.elapsed() >= SAVED_WITHIN => {
                back(msg!("The new one couldn't be saved."), None)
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
        let service = tr(why_not_running(false, false, true));
        assert!(service.contains("systemd service"), "{service}");
        // Ours started and ended: that is why, whatever else runs.
        assert_eq!(
            why_not_running(false, true, true),
            why_not_running(false, true, false)
        );
        let missing = tr(why_not_running(false, false, false));
        assert!(missing.contains("Is waybar installed?"), "{missing}");
    }

    #[test]
    fn a_new_bar_can_be_kept_once_it_shows() {
        assert_eq!(BarTrial::Starting.left(), None);
        let wait = Duration::from_secs(15);
        let left = BarTrial::Running(Instant::now() + wait).left();
        assert!(left.is_some_and(|left| left <= wait && left > wait / 2));
    }

    #[test]
    fn what_comes_back_is_the_bar_that_was_replaced() {
        let bar = |program: Option<&str>, take_over: Option<&[&str]>| BarChange {
            values: [
                Some((
                    keys::BACKEND,
                    program.map(|program| Value::Choice(program.to_owned())),
                )),
                take_over.map(|bars| {
                    let bars = bars.iter().map(|&bar| bar.to_owned()).collect();
                    (keys::TAKE_OVER, Some(Value::List(bars)))
                }),
            ]
            .into_iter()
            .flatten()
            .collect(),
            modules: None,
        };
        let replaced = |change: &BarChange, before| BarBefore::of(change, &before);
        let (waybar, theirs) = (
            bar(Some("waybar"), None),
            bar(Some("waybar"), Some(&["bar-0"])),
        );
        assert_eq!(replaced(&theirs, bar(None, None)), BarBefore::Own);
        // Set up here, but theirs showed.
        assert_eq!(replaced(&theirs, waybar.clone()), BarBefore::Own);
        assert_eq!(
            replaced(&waybar, bar(Some("swaybar"), None)),
            BarBefore::Here
        );
        assert_eq!(
            replaced(&waybar, bar(Some("none"), None)),
            BarBefore::Nothing
        );
        assert_eq!(replaced(&waybar, bar(None, None)), BarBefore::Nothing);
    }
}
