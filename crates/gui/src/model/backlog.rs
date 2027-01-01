// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the model still has to do: the operation that runs and those that wait behind it, in the
//! order they were asked for. Operations that say the same are done once, as long as nothing
//! between them makes a difference.

use std::collections::VecDeque;

use sway_things_core::apply::{PageReset, StoredValue};
use sway_things_core::registry::{Page, Value};
use sway_things_core::state::State;
use sway_things_core::wallpaper::Collection;

use super::{Op, SessionOp};

/// The operation that runs and those that wait.
#[derive(Debug, Default)]
pub(super) struct Backlog {
    running: Option<Op>,
    waiting: VecDeque<Op>,
}

impl Backlog {
    /// Adds `op`, unless the same one waits already and no change stands behind it.
    /// Of several choices of the same thing only the last one counts.
    pub(super) fn add(&mut self, op: Op) {
        let since = self.waiting.iter().rposition(changes_settings);
        let mut at = 0;
        self.waiting.retain(|waiting| {
            let late = since.is_none_or(|since| at > since);
            at += 1;
            !(late && is_same_choice(waiting, &op))
        });
        if !counts_each_time(&op) {
            for waiting in self.waiting.iter().rev() {
                if *waiting == op {
                    return;
                }
                if changes_settings(waiting) {
                    break;
                }
            }
        }
        self.waiting.push_back(op);
    }

    /// Adds what the user decided about the change that waits, [`Op::Keep`] or [`Op::Revert`],
    /// before everything else: the safety net doesn't stand in line. The first decision counts.
    /// A revert also drops the tries that wait, which the user no longer wants.
    pub(super) fn decide(&mut self, op: Op) {
        let decided = |op: &Op| matches!(op, Op::Keep | Op::Revert);
        if self.waiting.iter().chain(&self.running).any(decided) {
            return;
        }
        if op == Op::Revert {
            self.drop_waiting(|waiting| matches!(waiting, Op::TryRiskyAll { .. }));
        }
        self.waiting.push_front(op);
    }

    /// Adds the change `op`, an [`Op::Set`]. It takes the place of a change of the same setting
    /// that waits, if only changes of other settings stand behind that one: a reset in between
    /// would take the new value away again.
    pub(super) fn change(&mut self, op: Op) {
        let same = self
            .waiting
            .iter_mut()
            .rev()
            .take_while(|waiting| matches!(waiting, Op::Set { .. }))
            .find(|waiting| is_same_setting(waiting, &op));
        match same {
            Some(waiting) => *waiting = op,
            None => self.waiting.push_back(op),
        }
    }

    /// Takes the next operation to run it. The one before is done.
    pub(super) fn next(&mut self) -> Option<Op> {
        self.running = self.waiting.pop_front();
        self.running.clone()
    }

    /// Notes that the running operation is done, whether it worked or not: from here on, the state
    /// says what is stored.
    pub(super) fn done(&mut self) {
        self.running = None;
    }

    /// Notes that the running operation couldn't change `key` for `device`: what is stored counts
    /// again.
    pub(super) fn failed(&mut self, key: &str, device: Option<&str>) {
        self.running.take_if(|op| sets(op, key, device));
    }

    /// Whether a new value of `key` for `device` waits or is being stored.
    pub(super) fn sets(&self, key: &str, device: Option<&str>) -> bool {
        self.running
            .iter()
            .chain(&self.waiting)
            .any(|op| sets(op, key, device))
    }

    /// Whether something to do changes settings it doesn't name: a page that is reset or put
    /// back, or a collection that gets another name.
    pub(super) fn changes_many(&self) -> bool {
        self.running.iter().chain(&self.waiting).any(|op| {
            matches!(
                op,
                Op::ResetPage(_)
                    | Op::UndoPageReset(_)
                    | Op::Session(SessionOp::RenameCollection(..))
            )
        })
    }

    /// Drops the operations that wait and are `unwanted`.
    pub(super) fn drop_waiting(&mut self, unwanted: impl Fn(&Op) -> bool) {
        self.waiting.retain(|op| !unwanted(op));
    }

    /// Whether a change of `key` for `device` waits or runs.
    pub(super) fn changes(&self, key: &str, device: Option<&str>) -> bool {
        self.running.iter().chain(&self.waiting).any(|op| {
            matches!(op, Op::Set { key: set, device: of, .. } | Op::Reset { key: set, device: of }
                if *set == key && of.as_deref() == device)
        })
    }

    /// Puts into `state` what it stores once the changes of settings are done. One that can't be
    /// stored changes nothing. `before_reset` is what the last resets of pages removed.
    pub(super) fn foresee(&self, state: &mut State, before_reset: &[(Page, Vec<StoredValue>)]) {
        let mut before = before_reset.to_vec();
        for op in self.running.iter().chain(&self.waiting) {
            match op {
                Op::Set { key, device, value } => {
                    state.set(key, device.as_deref(), value.clone(), None).ok();
                }
                Op::Reset { key, device } => {
                    state.reset(key, device.as_deref()).ok();
                }
                Op::TryRiskyAll { device, changes } => {
                    for (key, value) in changes {
                        match value {
                            Some(value) => {
                                state.set(key, device.as_deref(), value.clone(), None).ok();
                            }
                            None => {
                                state.reset(key, device.as_deref()).ok();
                            }
                        }
                    }
                }
                Op::ResetPage(page) => {
                    let removed = PageReset::plan(state, *page).removed;
                    for was in &removed {
                        state.reset(was.key, was.device.as_deref()).ok();
                    }
                    before.retain(|(of, _)| of != page);
                    before.push((*page, removed));
                }
                Op::UndoPageReset(page) => {
                    let at = before.iter().position(|(of, _)| of == page);
                    let removed = at.map(|at| before.swap_remove(at).1).unwrap_or_default();
                    for was in removed {
                        let device = was.device.as_deref();
                        if state.get(was.key, device).is_none() {
                            state.set(was.key, device, was.value, Some(was.layer)).ok();
                        }
                    }
                }
                Op::Session(SessionOp::RenameCollection(old, new)) => {
                    Collection::rename(state, old, new).ok();
                }
                _ => {}
            }
        }
    }

    /// The items the list setting `key` of `device` has once everything is done, or `None` if
    /// nothing to do changes it.
    pub(super) fn list(&self, key: &str, device: Option<&str>) -> Option<Vec<String>> {
        let mut last_first = self.waiting.iter().rev().chain(&self.running);
        last_first.find_map(|op| match op {
            Op::Set {
                key: changed,
                device: of,
                value: Value::List(items),
            } if *changed == key && of.as_deref() == device => Some(items.clone()),
            Op::Reset {
                key: changed,
                device: of,
            } if *changed == key && of.as_deref() == device => Some(Vec::new()),
            Op::TryRiskyAll {
                device: of,
                changes,
            } if of.as_deref() == device => changes
                .iter()
                .find(|(changed, _)| *changed == key)
                .map(|(_, value)| match value {
                    Some(Value::List(items)) => items.clone(),
                    _ => Vec::new(),
                }),
            _ => None,
        })
    }
}

/// Whether both change the same setting of the same device.
fn is_same_setting(one: &Op, other: &Op) -> bool {
    match (one, other) {
        (
            Op::Set { key, device, .. },
            Op::Set {
                key: other_key,
                device: other_device,
                ..
            },
        ) => key == other_key && device == other_device,
        _ => false,
    }
}

/// Whether `op` gives `key` of `device` a new value.
fn sets(op: &Op, key: &str, device: Option<&str>) -> bool {
    match op {
        Op::Set {
            key: set,
            device: of,
            ..
        } => *set == key && of.as_deref() == device,
        Op::TryRiskyAll {
            device: of,
            changes,
        } => of.as_deref() == device && changes.iter().any(|(set, _)| *set == key),
        _ => false,
    }
}

/// Whether both choose one of the same things, the layout of a keyboard or the picture of a
/// display: then only the last one counts.
fn is_same_choice(one: &Op, other: &Op) -> bool {
    match (one, other) {
        (Op::SwitchLayout { device: of, .. }, Op::SwitchLayout { device, .. }) => of == device,
        (
            Op::Session(SessionOp::ShowPicture(of, _)),
            Op::Session(SessionOp::ShowPicture(output, _)),
        ) => of == output,
        _ => false,
    }
}

/// Whether `op` asked for twice is to be done twice.
fn counts_each_time(op: &Op) -> bool {
    matches!(
        op,
        Op::Session(SessionOp::NextPicture(_) | SessionOp::PreviousPicture(_))
    )
}

/// Whether what comes after `op` may work with other settings than what came before it.
fn changes_settings(op: &Op) -> bool {
    match op {
        Op::Set { .. }
        | Op::TryRiskyAll { .. }
        | Op::Reset { .. }
        | Op::MoveTo { .. }
        | Op::LetConfigWin(_)
        | Op::ResetPage(_)
        | Op::UndoPageReset(_)
        | Op::Keep
        | Op::Revert
        | Op::Displays(_) => true,
        Op::SwitchLayout { .. } | Op::Persist | Op::AfterChange(_) => false,
        Op::Session(op) => matches!(
            op,
            SessionOp::Reload
                | SessionOp::BarModules(_)
                | SessionOp::RenameCollection(..)
                | SessionOp::TryRestore(_)
                | SessionOp::TryImport(_)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAPS: &str = "windows.gaps.inner";
    const ENTRIES: &str = "apps.autostart";

    fn set(key: &'static str, value: i64) -> Op {
        Op::Set {
            key,
            device: None,
            value: Value::Integer(value),
        }
    }

    fn set_list(device: Option<&str>, items: &[&str]) -> Op {
        Op::Set {
            key: ENTRIES,
            device: device.map(str::to_owned),
            value: Value::List(items.iter().map(|&item| item.to_owned()).collect()),
        }
    }

    fn reset(key: &'static str) -> Op {
        Op::Reset { key, device: None }
    }

    /// Everything that waits, taken one by one.
    fn all(mut backlog: Backlog) -> Vec<Op> {
        std::iter::from_fn(|| backlog.next()).collect()
    }

    #[test]
    fn the_next_edit_of_a_list_starts_from_the_one_that_waits() {
        let mut backlog = Backlog::default();
        assert_eq!(backlog.list(ENTRIES, None), None);
        backlog.add(set_list(None, &["one"]));
        backlog.add(Op::TryRiskyAll {
            device: None,
            changes: vec![
                (GAPS, Some(Value::Integer(4))),
                (ENTRIES, Some(Value::List(vec!["two".to_owned()]))),
            ],
        });
        assert_eq!(backlog.list(ENTRIES, None), Some(vec!["two".to_owned()]));
        assert_eq!(backlog.list(ENTRIES, Some("other")), None);
    }

    #[test]
    fn a_change_takes_the_place_of_the_one_before_it() {
        let mut backlog = Backlog::default();
        backlog.change(set(GAPS, 1));
        backlog.change(set("windows.gaps.outer", 5));
        backlog.change(set(GAPS, 2));
        assert_eq!(all(backlog), [set(GAPS, 2), set("windows.gaps.outer", 5)]);
    }

    #[test]
    fn a_change_after_a_reset_comes_after_it() {
        let mut backlog = Backlog::default();
        backlog.change(set(GAPS, 1));
        backlog.add(reset(GAPS));
        backlog.change(set(GAPS, 2));
        assert_eq!(all(backlog), [set(GAPS, 1), reset(GAPS), set(GAPS, 2)]);
    }

    #[test]
    fn a_reset_after_a_change_is_done_again() {
        let mut backlog = Backlog::default();
        backlog.add(reset(GAPS));
        backlog.add(reset(GAPS));
        backlog.change(set(GAPS, 1));
        backlog.add(reset(GAPS));
        assert_eq!(all(backlog), [reset(GAPS), set(GAPS, 1), reset(GAPS)]);
    }

    #[test]
    fn a_revert_goes_before_everything_that_waits() {
        let mut backlog = Backlog::default();
        backlog.add(Op::Persist);
        backlog.next();
        backlog.change(set(GAPS, 1));
        backlog.add(Op::TryRiskyAll {
            device: None,
            changes: Vec::new(),
        });
        backlog.decide(Op::Revert);
        assert_eq!(all(backlog), [Op::Revert, set(GAPS, 1)]);
    }

    #[test]
    fn the_first_decision_counts() {
        let mut backlog = Backlog::default();
        backlog.decide(Op::Keep);
        backlog.decide(Op::Revert);
        assert_eq!(all(backlog), [Op::Keep]);
    }

    #[test]
    fn what_changes_nothing_is_done_once() {
        let mut backlog = Backlog::default();
        backlog.add(Op::Persist);
        backlog.add(Op::AfterChange(vec![GAPS]));
        backlog.add(Op::Persist);
        assert_eq!(all(backlog), [Op::Persist, Op::AfterChange(vec![GAPS])]);
    }

    #[test]
    fn the_last_choice_of_a_layout_counts() {
        let switch = |index| Op::SwitchLayout {
            device: None,
            index,
        };
        let mut backlog = Backlog::default();
        backlog.add(Op::Persist);
        backlog.next();
        for index in [0, 1, 0] {
            backlog.add(switch(index));
        }
        assert_eq!(all(backlog), [switch(0)]);
        // One before a change of settings stays.
        let mut backlog = Backlog::default();
        backlog.add(switch(1));
        backlog.change(set(GAPS, 1));
        backlog.add(switch(0));
        assert_eq!(all(backlog), [switch(1), set(GAPS, 1), switch(0)]);
    }

    #[test]
    fn a_value_is_on_its_way_until_it_is_stored_or_fails() {
        let mut backlog = Backlog::default();
        backlog.change(set(GAPS, 1));
        backlog.next();
        assert!(backlog.sets(GAPS, None) && !backlog.sets(GAPS, Some("eDP-1")));
        backlog.failed("windows.gaps.outer", None);
        assert!(backlog.sets(GAPS, None));
        backlog.failed(GAPS, None);
        assert!(!backlog.sets(GAPS, None));
    }

    #[test]
    fn an_edit_after_a_page_reset_starts_from_the_reset_page() {
        const ITEMS: &str = "shortcuts.bindings";
        let dir = tempfile::tempdir().unwrap();
        let paths = sway_things_core::paths::Paths::new(dir.path(), dir.path(), "laptop").unwrap();
        let mut stored = State::load(sway_things_core::registry::Registry::builtin(), paths);
        let list = Value::List(vec!["bindsym Mod4+y nop".to_owned()]);
        stored.set(ITEMS, None, list.clone(), None).unwrap();
        let page = stored.registry().get(ITEMS).unwrap().page();
        let foreseen = |backlog: &Backlog| {
            let mut state = stored.clone();
            backlog.foresee(&mut state, &[]);
            state.get(ITEMS, None).cloned()
        };
        let mut backlog = Backlog::default();
        assert!(!backlog.changes_many());
        backlog.add(Op::ResetPage(page));
        assert!(backlog.changes_many());
        assert_eq!(foreseen(&backlog), None);
        backlog.add(Op::UndoPageReset(page));
        assert_eq!(foreseen(&backlog), Some(list));
    }

    #[test]
    fn every_click_on_next_picture_counts() {
        let next = || Op::Session(SessionOp::NextPicture(None));
        let mut backlog = Backlog::default();
        backlog.add(next());
        backlog.add(next());
        assert_eq!(all(backlog), [next(), next()]);
    }

    #[test]
    fn a_list_is_the_one_after_everything_that_runs_or_waits() {
        let mut backlog = Backlog::default();
        assert_eq!(backlog.list(ENTRIES, None), None);
        backlog.change(set_list(None, &["one"]));
        backlog.next();
        // It runs now, and what is edited next starts from it.
        assert_eq!(backlog.list(ENTRIES, None), Some(vec!["one".to_owned()]));
        assert_eq!(backlog.list(ENTRIES, Some("Nature")), None);
        backlog.change(set_list(Some("Nature"), &["two"]));
        assert_eq!(
            backlog.list(ENTRIES, Some("Nature")),
            Some(vec!["two".to_owned()])
        );
        backlog.add(reset(ENTRIES));
        assert_eq!(backlog.list(ENTRIES, None), Some(Vec::new()));
        backlog.next();
        backlog.next();
        assert_eq!(backlog.list(ENTRIES, None), Some(Vec::new()));
        backlog.done();
        assert_eq!(backlog.list(ENTRIES, None), None);
    }
}
