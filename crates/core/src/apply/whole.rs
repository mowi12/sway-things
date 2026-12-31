// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A restore of the history or an import, which replace the settings as a whole, behind the
//! safety net: everything they change is sent at once, risky settings too, and waits to be kept
//! or reverted like a single risky change. Nothing is saved until it is kept; a revert puts the
//! settings from before back and sends the same settings again.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use super::risky::{Countdown, Pending, Trial, Tried, TriedValue, Whole, WholeTrial};
use super::{Applied, Applier, ApplyError, Effect};
use crate::generate::Validate;
use crate::i18n::Text;
use crate::registry::{Apply, Setting, Value};
use crate::state::{ChangedKey, Changes, State};

impl<V: Validate> Applier<V> {
    /// Restores the snapshot `id` of the history ([`State::restore`]): in a session, behind the
    /// safety net like [`Applier::try_risky`] ([`Tried::Waits`]): nothing is saved until it is
    /// [kept](Applier::keep). Without a session, stored at once, for sway to read when it starts.
    ///
    /// # Errors
    ///
    /// [`ApplyError::PendingChange`] while another change waits, and the errors of
    /// [`State::restore`]. Nothing changed then.
    pub async fn try_restore(&mut self, id: &str) -> Result<Tried, ApplyError> {
        self.nothing_pending()?;
        let before = self.state.clone();
        let changes = self.state.restore(id)?;
        Ok(self.try_whole(Whole::Restore, before, changes).await)
    }

    /// Imports the exported file `text` ([`State::import`]), like [`Applier::try_restore`].
    /// Also returns what the file sets that was left out.
    ///
    /// # Errors
    ///
    /// [`ApplyError::PendingChange`] while another change waits, and the errors of
    /// [`State::import`]. Nothing changed then.
    pub async fn try_import(&mut self, text: &str) -> Result<(Tried, Vec<Text>), ApplyError> {
        self.nothing_pending()?;
        let before = self.state.clone();
        let imported = self.state.import(text)?;
        let tried = self
            .try_whole(Whole::Import, before, imported.changes)
            .await;
        Ok((tried, imported.ignored))
    }

    /// Sends what `changes` changed, with the settings `before` them for the commands that undo
    /// a failed one, and has it wait for a keep or a revert.
    async fn try_whole(&mut self, kind: Whole, before: State, changes: Changes) -> Tried {
        if changes.keys.is_empty() || self.client.is_none() {
            // Nothing to try (the files may still differ in comments), or nothing that could
            // lock the user out: stored at once.
            if self.state.is_dirty() {
                self.unsaved_since = Some(Instant::now());
            }
        }
        if changes.keys.is_empty() {
            return Tried::Unchanged;
        }
        if self.client.is_none() {
            return Tried::Stored(Applied {
                changed: true,
                effect: Effect::NoSession,
                not_copied: Vec::new(),
            });
        }
        let sent = self.send_all(&changes.keys, &before).await;
        let first = &changes.keys[0];
        let value = self.state.get(first.key, first.device.as_deref()).cloned();
        let first = TriedValue {
            key: first.key,
            reset: value.is_none(),
            value: value.unwrap_or(Value::Bool(false)),
        };
        let countdown = Countdown::starting(self.timeout());
        let trial = WholeTrial {
            kind,
            before,
            keys: changes.keys,
        };
        self.pending = Some(Pending::of_whole(trial, first, sent.clone(), countdown));
        Tried::Waits(Trial {
            commands: sent,
            countdown,
        })
    }

    /// Puts the settings from before the restore or import `whole` back and sends what it
    /// changed again. A command sway rejects is skipped: the stored values are in effect after
    /// the next reload of sway either way.
    pub(super) async fn revert_whole(&mut self, whole: WholeTrial) -> Effect {
        let tried = std::mem::replace(&mut self.state, whole.before);
        // What wasn't saved before the trial still isn't.
        if self.state.is_dirty() {
            self.unsaved_since.get_or_insert_with(Instant::now);
        }
        let commands = self.send_all(&whole.keys, &tried).await;
        Effect::Live { commands }
    }

    /// Sends the values in effect of `keys` to the session, risky settings too, once per
    /// directive; `previous` is what was in effect before, for the commands that undo a
    /// failed one. Returns the commands that were sent.
    async fn send_all(&mut self, keys: &[ChangedKey], previous: &State) -> Vec<String> {
        let registry = self.state.registry();
        let mut seen = BTreeSet::new();
        let mut sent = Vec::new();
        for changed in keys {
            let Some(setting) = registry.get(changed.key) else {
                continue;
            };
            self.touch(setting);
            let device = changed.device.as_deref();
            let directive = registry.group(setting).next().map(Setting::key);
            if !seen.insert((changed.device.clone(), directive)) {
                continue;
            }
            let effect = self
                .apply_live_as(setting, device, Some(previous), &BTreeMap::new(), true)
                .await;
            match &effect {
                Ok(Effect::Live { commands }) => sent.extend(commands.iter().cloned()),
                Ok(effect) if setting.apply() != Apply::Risky => {
                    for member in registry.group(setting) {
                        let was = previous.get(member.key(), device).cloned();
                        self.note(member, device, effect, was);
                    }
                }
                Ok(_) | Err(_) => {}
            }
            if device.is_none() {
                // Best effort, as for a reload of the files: a failure shows in the doctor.
                drop(self.copy_to_gsettings(setting));
            }
        }
        sent
    }
}
