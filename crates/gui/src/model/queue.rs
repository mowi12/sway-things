// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The queue of the model's operations: each change runs with the applier in turn, on the main
//! loop, and its outcome is said through the model's signals.
use std::time::Instant;

use gtk::glib;
use gtk::subclass::prelude::*;
use sway_things_core::apply::{
    Applier, ApplyError, Countdown, PageReset, Pending, SAVE_DELAY, StoredValue,
};
use sway_things_core::bar::trial;
use sway_things_core::command::input::{InputSelector, XkbSwitch};
use sway_things_core::conflict::Known;
use sway_things_core::devices::Devices;
use sway_things_core::gsettings::GSettingsError;
use sway_things_core::include::{IncludeStatus, ReadOnly, WriteAccess};
use sway_things_core::registry::{ConfigFile, Page, Value};
use sway_things_core::state::State;
use sway_things_core::sway_outputs::Outputs;
use sway_things_core::wallpaper::{COLLECTION, Collection, Moment, PICTURES};

use super::{BarOp, Changed, Model, Op, SessionOp, Start, explained, is_risky};

/// How long the settings stand still before what follows a change of them runs.
const SETTLE: std::time::Duration = std::time::Duration::from_millis(800);
use crate::i18n::{msg, tr, trf};

impl Model {
    /// Changes `key` for `device` to `value`; a risky setting is tried with the safety net.
    pub(super) async fn set_now(
        &self,
        applier: &mut Applier,
        key: &'static str,
        device: Option<&str>,
        value: Value,
        status: &IncludeStatus,
        access: &WriteAccess,
    ) {
        let result = if is_risky(applier, key) {
            applier
                .try_risky(key, device, value, status, access)
                .await
                .map(|_| Vec::new())
        } else {
            applier
                .set(key, device, value, access)
                .await
                .map(|applied| applied.not_copied)
        };
        self.report_change(key, device, result);
    }

    /// Removes the stored value of `key` for `device`: back to the user's line where one sets
    /// it ([`Applier::reset_to_config`]); a risky setting is tried with the safety net.
    pub(super) async fn reset_now(
        &self,
        applier: &mut Applier,
        key: &'static str,
        device: Option<&str>,
        status: &IncludeStatus,
        access: &WriteAccess,
    ) {
        let result = if is_risky(applier, key) {
            applier
                .try_risky_reset(key, device, status, access)
                .await
                .map(|_| Vec::new())
        } else {
            // Copies, so nothing stays borrowed while the reset runs.
            let Some((devices, outputs)) = self.known_copies() else {
                return;
            };
            let known = Known {
                devices: Some(&devices),
                outputs: Some(&outputs),
            };
            applier
                .reset_to_config(key, device, status, known, access)
                .await
                .map(|applied| applied.not_copied)
        };
        self.report_change(key, device, result);
    }

    /// Copies of the known input devices and outputs, for a [`Known`]; `None` before the model
    /// has a core.
    fn known_copies(&self) -> Option<(Devices, Outputs)> {
        let core = self.imp().core.borrow();
        let core = core.as_ref()?;
        Some((core.devices.clone(), core.outputs.clone()))
    }

    /// Reports a change of `key` that failed, or that was made but couldn't reach GSettings, so
    /// the apps that read it there keep their own value.
    pub(super) fn report_change(
        &self,
        key: &'static str,
        device: Option<&str>,
        result: Result<Vec<GSettingsError>, ApplyError>,
    ) {
        match result {
            Err(error) => self.emit_failed(key, device, &error.text().translated()),
            Ok(not_copied) => {
                if let Some(error) = not_copied.first() {
                    self.emit_failed(key, device, &error.text().translated());
                }
            }
        }
    }

    /// Tries several risky settings of `device` as one change; a failure is reported for the
    /// first key.
    pub(super) async fn try_risky_all_now(
        &self,
        applier: &mut Applier,
        device: Option<&str>,
        changes: &[(&'static str, Option<Value>)],
        status: &IncludeStatus,
        access: Result<WriteAccess, ReadOnly>,
    ) {
        let Some((key, _)) = changes.first() else {
            return;
        };
        let result = match access {
            Ok(access) => applier
                .try_risky_all(device, changes, status, &access)
                .await
                .map(drop)
                .map_err(|error| error.text().translated()),
            Err(read_only) => Err(explained(&read_only)),
        };
        if let Err(message) = result {
            self.emit_failed(key, device, &message);
        }
    }

    /// Switches the active layout of the keyboard `device`, or of every keyboard, to the one at
    /// `index`. A failure is shown in the banner above the page.
    pub(super) async fn switch_layout_now(
        &self,
        applier: &mut Applier,
        device: Option<&str>,
        index: u8,
    ) {
        let selector = match device.map(InputSelector::device).transpose() {
            Ok(selector) => selector,
            Err(error) => {
                self.emit_problem(&trf(
                    msg!("The layout can't be switched: {error}"),
                    &[("error", &error.text().translated())],
                ));
                return;
            }
        };
        let mut sessions = applier.sessions_mut();
        let mut keyboards = sessions.keyboards();
        if !keyboards.in_session() {
            self.emit_problem(tr(msg!(
                "The layout can only be switched in a running sway session"
            )));
            return;
        }
        let switched = keyboards
            .switch_layout(selector.as_ref(), XkbSwitch::Index(index))
            .await;
        if let Err(error) = switched {
            self.emit_problem(&trf(
                msg!("The layout can't be switched: {error}"),
                &[("error", &error.text().translated())],
            ));
        }
    }

    /// Removes every stored value of `page`, except those of risky settings.
    pub(super) async fn reset_page_now(
        &self,
        applier: &mut Applier,
        page: Page,
        status: &IncludeStatus,
        access: &WriteAccess,
    ) {
        // Copies, so nothing stays borrowed while the reset runs.
        let Some((devices, outputs)) = self.known_copies() else {
            return;
        };
        let known = Known {
            devices: Some(&devices),
            outputs: Some(&outputs),
        };
        let removed = PageReset::plan(applier.state(), page).removed;
        let errors = applier.reset_page(page, status, known, access).await;
        self.take_before_reset(page);
        self.imp().before_reset.borrow_mut().push((page, removed));
        for (key, device, error) in errors.failed {
            self.emit_failed(key, device.as_deref(), &error.text().translated());
        }
        if let Some(error) = errors.displays {
            self.emit_problem(&trf(
                msg!("The displays weren\u{2019}t reset: {error}"),
                &[("error", &error.text().translated())],
            ));
        }
    }

    /// What the last reset of `page` removed; after this, there is nothing to put back.
    fn take_before_reset(&self, page: Page) -> Vec<StoredValue> {
        let mut before = self.imp().before_reset.borrow_mut();
        let at = before.iter().position(|(other, _)| *other == page);
        at.map(|at| before.swap_remove(at).1).unwrap_or_default()
    }

    /// Puts back what the last reset of `page` removed.
    async fn undo_page_reset_now(&self, applier: &mut Applier, page: Page, access: &WriteAccess) {
        let removed = self.take_before_reset(page);
        for (key, device, error) in applier.put_back(removed, access).await {
            self.emit_failed(key, device.as_deref(), &error.text().translated());
        }
    }

    /// Reverts the change that waits when `countdown` elapses, unless it was kept or reverted
    /// before.
    pub(super) fn revert_at(&self, countdown: Countdown) {
        glib::timeout_add_local_once(
            countdown.remaining(),
            glib::clone!(
                #[weak(rename_to = model)]
                self,
                move || {
                    let still = model
                        .pending_change()
                        .is_some_and(|pending| pending.countdown() == countdown);
                    if still {
                        model.revert();
                    }
                }
            ),
        );
    }

    /// Runs the follow-ups of a change of `keys` once the settings stood still for [`SETTLE`],
    /// with those of the changes before that still wait: dragging the night light's slider
    /// follows once. Not in tests ([`Core::autosave`](super::Core)).
    pub(super) fn plan_after_change(&self, keys: impl IntoIterator<Item = &'static str>) {
        let imp = self.imp();
        let follows = imp.core.borrow().as_ref().is_some_and(|core| core.autosave);
        if !follows {
            return;
        }
        imp.to_follow.borrow_mut().extend(keys);
        if imp.to_follow.borrow().is_empty() {
            return;
        }
        if let Some(source) = imp.follow_planned.borrow_mut().take() {
            source.remove();
        }
        let source = glib::timeout_add_local_once(
            SETTLE,
            glib::clone!(
                #[weak(rename_to = model)]
                self,
                move || {
                    // It has fired, so it must not be removed any more.
                    model.imp().follow_planned.borrow_mut().take();
                    model.follow_changes();
                }
            ),
        );
        imp.follow_planned.replace(Some(source));
    }

    /// Runs the follow-ups that wait for the settings to stand still at once.
    pub(super) fn follow_now(&self) {
        let planned = self.imp().follow_planned.borrow_mut().take();
        if let Some(source) = planned {
            source.remove();
            self.follow_changes();
        }
    }

    fn follow_changes(&self) {
        let keys = std::mem::take(&mut *self.imp().to_follow.borrow_mut());
        self.queue(Op::AfterChange(keys.into_iter().collect()));
    }

    /// When to save what isn't saved yet. `None` if there is nothing, or it can't be saved
    /// because the include line is missing.
    pub(super) fn save_wanted(&self) -> Option<Instant> {
        let core = self.imp().core.borrow();
        core.as_ref()
            .filter(|core| core.autosave && core.status.write_access().is_ok())
            .and_then(|core| core.applier.as_ref())
            .and_then(Applier::save_due)
    }

    /// Plans the save of the changes that aren't saved yet, unless one is planned.
    pub(super) fn plan_save(&self) {
        let imp = self.imp();
        let Some(due) = self.save_wanted() else {
            return;
        };
        if imp.save_planned.replace(true) {
            return;
        }
        let wait = due
            .saturating_duration_since(Instant::now())
            .max(SAVE_DELAY / 10);
        glib::timeout_add_local_once(
            wait,
            glib::clone!(
                #[weak(rename_to = model)]
                self,
                move || {
                    model.imp().save_planned.set(false);
                    model.queue(Op::Persist);
                }
            ),
        );
    }
}

impl Model {
    pub(super) fn queue(&self, op: Op) {
        self.imp().queue.borrow_mut().add(op);
        self.run_queue();
    }

    /// Has the change that waits kept or reverted next ([`Backlog::decide`]).
    ///
    /// [`Backlog::decide`]: super::backlog::Backlog::decide
    pub(super) fn decide(&self, op: Op) {
        self.imp().queue.borrow_mut().decide(op);
        self.run_queue();
    }

    /// Loads the settings files if they changed while that wasn't possible: without the include
    /// line, or while an import waited to be kept.
    pub(super) fn catch_up(&self) {
        let can = self.imp().core.borrow().as_ref().is_some_and(|core| {
            let whole_waits = core.pending.as_ref().and_then(Pending::whole).is_some();
            core.status.write_access().is_ok() && !whole_waits
        });
        if can && self.imp().reload_missed.replace(false) {
            self.queue(Op::Session(SessionOp::Reload));
        }
    }

    /// Runs the queued operations one by one, unless that is already happening.
    pub(super) fn run_queue(&self) {
        let imp = self.imp();
        if imp.busy.replace(true) {
            return;
        }
        glib::spawn_future_local(glib::clone!(
            #[strong(rename_to = model)]
            self,
            async move {
                loop {
                    let op = model.imp().queue.borrow_mut().next();
                    let Some(op) = op else { break };
                    model.run(op).await;
                }
                model.imp().busy.set(false);
                // Who waited for the queue to be done (`is_busy`) looks again.
                model.changed(Changed::nothing());
                model.plan_save();
            }
        ));
    }

    /// Takes the applier out of the core for one operation, with the include status it works with.
    fn take_applier(&self) -> Option<(Applier, IncludeStatus)> {
        let mut core = self.imp().core.borrow_mut();
        let core = core.as_mut()?;
        let applier = core.applier.take()?;
        Some((applier, core.status.clone()))
    }

    pub(super) async fn run(&self, op: Op) {
        // Named in the log of a blocked main context: the kind of operation, no values.
        let _doing = crate::stalls::doing(|| {
            let text = format!("{op:?}");
            text.split(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or_default()
                .to_owned()
        });
        let Some((mut applier, status)) = self.take_applier() else {
            return;
        };
        // The user's config as last read: the bindings and the bar follow it.
        applier.follow(&status);
        self.follow_displays(&mut applier, matches!(op, Op::Persist));
        let was_pending = applier.pending().map(Pending::countdown);
        match (op, status.write_access()) {
            (
                Op::Set { key, device, .. }
                | Op::Reset { key, device }
                | Op::MoveTo { key, device, .. },
                Err(read_only),
            ) => {
                self.emit_failed(key, device.as_deref(), &explained(&read_only));
            }
            (Op::TryRiskyAll { device, changes }, access) => {
                self.try_risky_all_now(&mut applier, device.as_deref(), &changes, &status, access)
                    .await;
            }
            // Switching the layout stores nothing, so it needs no include line.
            (Op::SwitchLayout { device, index }, _) => {
                self.switch_layout_now(&mut applier, device.as_deref(), index)
                    .await;
            }
            (Op::LetConfigWin(report), Err(read_only)) => {
                self.emit_failed(report.key(), report.device(), &explained(&read_only));
            }
            (Op::ResetPage(_) | Op::UndoPageReset(_), Err(read_only)) => {
                self.emit_problem(&explained(&read_only));
            }
            (Op::Reset { key, device }, Ok(access)) => {
                self.reset_now(&mut applier, key, device.as_deref(), &status, &access)
                    .await;
            }
            (Op::MoveTo { key, device, layer }, Ok(access)) => {
                if let Err(error) = applier.move_to(key, device.as_deref(), layer, &access) {
                    self.emit_failed(key, device.as_deref(), &error.text().translated());
                }
            }
            (Op::LetConfigWin(report), Ok(access)) => {
                if let Err(error) = applier.let_config_win(&report, &access).await {
                    self.emit_failed(report.key(), report.device(), &error.text().translated());
                }
            }
            (Op::ResetPage(page), Ok(access)) => {
                self.reset_page_now(&mut applier, page, &status, &access)
                    .await;
            }
            (Op::UndoPageReset(page), Ok(access)) => {
                self.undo_page_reset_now(&mut applier, page, &access).await;
            }
            (Op::Set { key, device, value }, Ok(access)) => {
                self.set_now(
                    &mut applier,
                    key,
                    device.as_deref(),
                    value,
                    &status,
                    &access,
                )
                .await;
            }
            (Op::Keep, Ok(access)) => {
                if let Err(error) = applier.keep(&access) {
                    self.emit_problem(&error.text().translated());
                }
            }
            // Without the include line nothing can be kept: back to the old value.
            (Op::Keep | Op::Revert, _) => match applier.revert().await {
                Ok(_) | Err(ApplyError::NothingPending) => {}
                Err(error) => self.emit_problem(&trf(
                    msg!("{error}. The old value comes back when sway reloads its config."),
                    &[("error", &error.text().translated())],
                )),
            },
            // Saved once the import that waits is kept or reverted.
            (Op::Persist, Ok(_)) if applier.pending().and_then(Pending::whole).is_some() => {}
            (Op::Persist, Ok(access)) => self.persist_now(&mut applier, &[], &access).await,
            // A follow-up stores nothing, so it needs no include line.
            (Op::AfterChange(keys), _) => {
                for done in applier.after_change(&keys).await {
                    self.emit_followed(done);
                }
            }
            // Nothing can be saved without the include line; it is shown elsewhere.
            (Op::Persist, Err(_)) => {}
            (Op::Displays(op), access) => self.displays_now(&mut applier, op, access).await,
            (Op::Session(op), access) => self.session_now(&mut applier, op, access).await,
        }
        self.give_back(applier, was_pending);
    }

    /// Runs an operation of the session: loading and writing the files, reloading sway, a
    /// command, the bar's module definitions and reloading waybar.
    async fn session_now(
        &self,
        applier: &mut Applier,
        op: SessionOp,
        access: Result<WriteAccess, ReadOnly>,
    ) {
        match (op, access) {
            (SessionOp::Reload, Ok(access))
                if applier.pending().and_then(Pending::whole).is_none() =>
            {
                applier.reload(&access).await;
            }
            // Nothing can be loaded without the include line, which is shown elsewhere, or while
            // an import waits: later ([`Model::catch_up`]).
            (SessionOp::Reload, _) => self.imp().reload_missed.set(true),
            (SessionOp::ReloadSway, Ok(access)) => self.reload_sway_now(applier, &access).await,
            (SessionOp::Overwrite(file), Ok(access)) => {
                self.persist_now(applier, &[file], &access).await;
            }
            (SessionOp::BarModules(modules), Ok(access)) => {
                if let Err(error) = applier
                    .sessions_mut()
                    .bar()
                    .set_modules(&modules, &access)
                    .await
                {
                    self.emit_problem(&error.text().translated());
                }
            }
            (SessionOp::TryRestore(id), Ok(_)) => {
                if let Err(error) = applier.try_restore(&id).await {
                    self.emit_problem(&trf(
                        msg!("The snapshot wasn’t restored: {error}"),
                        &[("error", &error.text().translated())],
                    ));
                }
            }
            (SessionOp::TryImport(text), Ok(_)) => {
                if let Err(error) = applier.try_import(&text).await {
                    self.emit_problem(&trf(
                        msg!("The settings weren’t imported: {error}"),
                        &[("error", &error.text().translated())],
                    ));
                }
            }
            (
                SessionOp::ReloadSway
                | SessionOp::Overwrite(_)
                | SessionOp::BarModules(_)
                | SessionOp::TryRestore(_)
                | SessionOp::TryImport(_),
                Err(read_only),
            ) => self.emit_problem(&explained(&read_only)),
            (SessionOp::SwayReloaded, _) => applier.reloaded(),
            (SessionOp::StartAutostart(start), access) => {
                self.start_now(applier, &start, access.ok()).await;
            }
            (SessionOp::Bar(op), access) => self.bar_now(applier, op, access).await,
            (SessionOp::ReloadBar, _) => applier.sessions_mut().bar().reload().await,
            // It stores nothing, so it needs no include line.
            (SessionOp::NextPicture(output), _) => {
                let shown = applier
                    .sessions_mut()
                    .wallpaper()
                    .next(output.as_deref(), Moment::Now)
                    .await;
                if let Err(error) = shown {
                    self.emit_failed(COLLECTION, output.as_deref(), &error.text().translated());
                }
            }
            (SessionOp::PreviousPicture(output), _) => {
                let shown = applier
                    .sessions_mut()
                    .wallpaper()
                    .previous(output.as_deref())
                    .await;
                if let Err(error) = shown {
                    self.emit_failed(COLLECTION, output.as_deref(), &error.text().translated());
                }
            }
            (SessionOp::RenameCollection(old, new), Ok(access)) => {
                let rename = |state: &mut State| Collection::rename(state, &old, &new);
                if let Err(error) = applier.store_together(rename, &access) {
                    self.emit_failed(PICTURES, Some(&old), &error.text().translated());
                }
            }
            (SessionOp::RenameCollection(old, _), Err(read_only)) => {
                self.emit_failed(PICTURES, Some(&old), &explained(&read_only));
            }
            (SessionOp::ShowPicture(output, entry), _) => {
                let shown = applier
                    .sessions_mut()
                    .wallpaper()
                    .show_picture(output.as_deref(), &entry)
                    .await;
                if let Err(error) = shown {
                    self.emit_failed(COLLECTION, output.as_deref(), &error.text().translated());
                }
            }
        }
    }

    /// Runs a step of setting up another bar.
    async fn bar_now(
        &self,
        applier: &mut Applier,
        op: BarOp,
        access: Result<WriteAccess, ReadOnly>,
    ) {
        match (op, access) {
            (BarOp::Note(change), access) => {
                // What is only in memory yet belongs to the bar of now.
                if let Ok(access) = &access {
                    self.save_if_due(applier, access).await;
                }
                let state = applier.state().clone();
                let noted = gtk::gio::spawn_blocking(move || {
                    let bar = state.bar();
                    let begun = change.map_or(Ok(()), |change| {
                        trial::begin(&state, &bar, &change.values, change.modules.as_ref())
                    });
                    (bar, begun)
                })
                .await;
                let (bar, begun) = noted.map_or((None, Ok(())), |(bar, begun)| (Some(bar), begun));
                self.imp().bar_trials.borrow_mut().note(bar);
                if let Err(error) = begun {
                    self.emit_problem(&trf(
                        msg!("If Sway Things ends before you choose, the new bar stays: {error}"),
                        &[("error", &error)],
                    ));
                }
            }
            (BarOp::Keep, access) => {
                // Kept once nothing would take it back any more.
                self.end_bar_trial(applier).await;
                self.imp().bar_trials.borrow_mut().kept();
                if let Ok(access) = &access {
                    self.bar_replaced_now(applier, access).await;
                }
            }
            (BarOp::Reverted, Ok(access)) => {
                // One that isn't saved is taken back at the next start.
                if self.save_if_due(applier, &access).await {
                    self.end_bar_trial(applier).await;
                }
            }
            (BarOp::Recover, Ok(_)) => {
                let state = applier.state().clone();
                let found = gtk::gio::spawn_blocking(move || trial::recover(&state)).await;
                if let Ok(Some(unfinished)) = found {
                    self.bar().take_back(unfinished);
                }
            }
            // Nothing can be stored without the include line: with the first start that has it.
            (BarOp::Reverted | BarOp::Recover, Err(_)) => {}
            (BarOp::Replaced, Ok(access)) => {
                self.bar_replaced_now(applier, &access).await;
            }
            (BarOp::StartAnew, _) => applier.sessions_mut().bar().start_anew(),
            (BarOp::Replaced, Err(read_only)) => self.emit_problem(&explained(&read_only)),
        }
    }

    /// Saves and writes the files, replacing the generated files `overwrite` changed outside.
    pub(super) async fn persist_now(
        &self,
        applier: &mut Applier,
        overwrite: &[ConfigFile],
        access: &WriteAccess,
    ) {
        match applier.persist(overwrite, access).await {
            Ok(persisted) => {
                self.imp().save_problem.replace(None);
                self.emit_persisted(&persisted);
            }
            Err(error) => {
                let problem = error.text().translated();
                let told = self.imp().save_problem.replace(Some(problem.clone()));
                if !overwrite.is_empty() || told.as_ref() != Some(&problem) {
                    self.emit_problem(&problem);
                }
            }
        }
    }

    /// Saves what isn't saved yet, unless saving is left to the user. Whether nothing is left to save
    /// here.
    async fn save_if_due(&self, applier: &mut Applier, access: &WriteAccess) -> bool {
        let autosave = self
            .imp()
            .core
            .borrow()
            .as_ref()
            .is_some_and(|core| core.autosave);
        if autosave && applier.save_due().is_some() {
            self.persist_now(applier, &[], access).await;
        }
        !autosave || applier.save_due().is_none()
    }

    /// Removes the note of the new bar that waited, so no start takes it back.
    async fn end_bar_trial(&self, applier: &Applier) {
        let state = applier.state().clone();
        let ended = gtk::gio::spawn_blocking(move || trial::end(&state)).await;
        if let Ok(Err(error)) = ended {
            self.emit_problem(&trf(
                msg!("The next start may bring the bar from before back: {error}"),
                &[("error", &error)],
            ));
        }
    }

    /// Has the history keep the noted bar, which another one replaced for good, once that one is
    /// saved.
    async fn bar_replaced_now(&self, applier: &mut Applier, access: &WriteAccess) {
        self.save_if_due(applier, access).await;
        let Some(bar) = self.imp().bar_trials.borrow_mut().noted() else {
            return;
        };
        let state = applier.state().clone();
        let noted = gtk::gio::spawn_blocking(move || state.note_replaced_bar(&bar)).await;
        if let Ok(Err(error)) = noted {
            self.emit_problem(&error.text().translated());
        }
    }

    /// Starts `start` in the session, after saving what isn't saved yet with `access`, and tells
    /// the window if it can't. With no runner stored, there is nothing to start.
    async fn start_now(&self, applier: &mut Applier, start: &Start, access: Option<WriteAccess>) {
        // The command may need what is only in memory yet: the unit of the systemd runner, an
        // entry just changed. Saved first, as before a reload, unless saving is left to the user.
        if let Some(access) = &access {
            self.save_if_due(applier, access).await;
        }
        let mut sessions = applier.sessions_mut();
        let mut autostart = sessions.autostart();
        if !autostart.in_session() {
            self.emit_problem(tr(msg!("Only in a running sway session")));
            return;
        }
        if let Err(error) = autostart.start(start).await {
            self.emit_problem(&error.translated());
        }
    }

    /// Saves and writes the files, and has sway reload its config.
    pub(super) async fn reload_sway_now(&self, applier: &mut Applier, access: &WriteAccess) {
        match applier.reload_sway(access).await {
            Ok(persisted) => self.emit_persisted(&persisted),
            Err(error) => self.emit_problem(&trf(
                msg!("Sway wasn’t reloaded: {error}"),
                &[("error", &error.text().translated())],
            )),
        }
    }

    /// Takes `applier` back after an operation: copies what the rows read, plans the revert of a
    /// risky change that started waiting (none waited with the countdown `was_pending`), and
    /// tells the rows.
    pub(super) fn give_back(&self, mut applier: Applier, was_pending: Option<Countdown>) {
        for problem in applier.problems() {
            self.emit_problem(&problem.translated());
        }
        let pending = applier.pending().cloned();
        if let Some(countdown) = pending.as_ref().map(Pending::countdown)
            && was_pending != Some(countdown)
        {
            self.revert_at(countdown);
        }
        self.imp().queue.borrow_mut().done();
        let mut change = Changed::All;
        let mut to_follow = std::collections::BTreeSet::new();
        if let Some(core) = self.imp().core.borrow_mut().as_mut() {
            let waiting = applier.waiting().clone();
            let profiles = applier.sessions().displays().profiles().cloned();
            // A change that waits locks other rows and shows its tried value: everything.
            let others_same = pending.is_none()
                && core.pending.is_none()
                && core.waiting == waiting
                && core.profiles == profiles;
            to_follow = changed_keys(&core.state, applier.state());
            if others_same {
                change = Changed::Keys(to_follow.clone());
            }
            core.state = applier.state().clone();
            core.devices.set_stored(&core.state);
            core.outputs.set_stored(&core.state);
            core.pending = pending;
            core.waiting = waiting;
            core.profiles = profiles;
            core.applier = Some(applier);
        }
        self.plan_after_change(to_follow);
        self.catch_up();
        self.changed(change);
    }
}

/// The settings whose stored value, or the file it is stored in, differs between `before` and
/// `after`, for any device.
fn changed_keys(
    before: &sway_things_core::state::State,
    after: &sway_things_core::state::State,
) -> std::collections::BTreeSet<&'static str> {
    use std::collections::BTreeMap;
    let stored = |state: &sway_things_core::state::State| {
        state
            .entries()
            .into_iter()
            .map(|entry| {
                (
                    (entry.device.map(str::to_owned), entry.setting.key()),
                    (entry.value.clone(), entry.layer),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let (before, after) = (stored(before), stored(after));
    before
        .iter()
        .filter(|(key, value)| after.get(*key) != Some(*value))
        .chain(after.iter().filter(|(key, _)| !before.contains_key(*key)))
        .map(|((_, key), _)| *key)
        .collect()
}
