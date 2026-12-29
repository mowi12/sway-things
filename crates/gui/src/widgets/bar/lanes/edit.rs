// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What changes the lanes and the groups: a step with the keyboard, a move, a group made, renamed
//! or taken apart, an item added or removed. Each is one step of Ctrl+Z, and a screen reader hears it.

use std::rc::Rc;

use sway_things_core::bar::groups::{self, Drawer, Place};
use sway_things_core::bar::{Modules, catalog};
use sway_things_core::registry::{Page, Value};

use super::focus::{Focus, focus_next};
use super::folding::is_folded;
use super::menus::{Entry, popup};
use super::{FOCUS, LANES, RENAME, lane_index, lists};
use crate::i18n::{Msg, msg, tr, trf};
use crate::widgets::bar::Ctx;
use crate::widgets::bar::preview::{group_title, item_title};
use crate::widgets::note::Note;

/// Said after a move.
const MOVED: Msg = msg!("{item} moved to {lane}, position {position} of {count}");
/// Said after a move into a group.
const MOVED_INTO: Msg = msg!("{item} moved into group {group}, {position} of {count}");
/// Shown after a removal.
const REMOVED: Msg = msg!("Removed {item} from the bar");
/// Said when a group is made.
const GROUPED: Msg = msg!("{first} and {second} are now group {group}, one pill on the bar");

/// Stores a change of the lanes and the groups as one step of Ctrl+Z: `lists` and `modules`
/// as they are after it, `before` the definitions before it. The definitions go first, so a
/// list never names a group they don't define yet.
fn commit(ctx: &Ctx, before: Modules, lists: &[Vec<String>], modules: Modules) {
    let keys: Vec<&'static str> = LANES.iter().map(|(key, _)| *key).collect();
    let old = self::lists(ctx);
    let changed_modules = modules != before;
    ctx.remember_with(ctx.snapshot(&keys), changed_modules.then_some(before));
    if changed_modules {
        ctx.model().bar().set_modules(modules);
    }
    // Lists that gain items first, then those that lose them: an item is never missing.
    let mut order: Vec<usize> = (0..LANES.len()).collect();
    order.sort_by_key(|lane| old[*lane].len() >= lists[*lane].len());
    for lane in order {
        if old[lane] != lists[lane] {
            ctx.model()
                .set(LANES[lane].0, None, Value::List(lists[lane].clone()));
        }
    }
}

/// Where one step up (`-1`) or down (`1`) takes the item at `place`, as the rows show it: into
/// a group it passes (a group itself passes groups), out of a group at its ends.
fn step_target(
    lists: &[Vec<String>],
    modules: &Modules,
    place: Place,
    direction: isize,
) -> Option<Place> {
    let name = groups::at(lists, modules, place)?;
    let moving_group = groups::is_group(&name);
    match place {
        Place::Lane(lane, index) => {
            let list = lists.get(lane)?;
            if direction < 0 {
                let previous = list.get(index.checked_sub(1)?)?;
                if groups::is_group(previous) && !moving_group {
                    let count = groups::members_of(modules, previous).len();
                    Some(Place::Member(lane, index - 1, count))
                } else {
                    Some(Place::Lane(lane, index - 1))
                }
            } else {
                let next = list.get(index + 1)?;
                if groups::is_group(next) && !moving_group {
                    Some(Place::Member(lane, index + 1, 0))
                } else {
                    Some(Place::Lane(lane, index + 2))
                }
            }
        }
        Place::Member(lane, group, member) => {
            let group_name = lists.get(lane)?.get(group)?;
            let count = groups::members_of(modules, group_name).len();
            if direction < 0 {
                Some(match member.checked_sub(1) {
                    Some(up) => Place::Member(lane, group, up),
                    None => Place::Lane(lane, group),
                })
            } else if member + 1 < count {
                Some(Place::Member(lane, group, member + 2))
            } else {
                Some(Place::Lane(lane, group + 1))
            }
        }
    }
}

/// Moves the item at `place` one step up (`-1`) or down (`1`).
pub(super) fn step(ctx: &Rc<Ctx>, place: Place, direction: isize) {
    let lists = lists(ctx);
    let modules = ctx.modules();
    if let Some(to) = step_target(&lists, &modules, place, direction) {
        move_to(ctx, place, to);
    }
}

/// Moves the item at `from` to the place before `to` (counted before the move), as one step of
/// Ctrl+Z, and says where it went. Whether it is at another place then.
pub(crate) fn move_to(ctx: &Rc<Ctx>, from: Place, to: Place) -> bool {
    let mut lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let Some(name) = groups::at(&lists, &modules, from) else {
        return false;
    };
    // A group goes into no group.
    if groups::is_group(&name) && matches!(to, Place::Member(..)) {
        return false;
    }
    let Some(landed) = groups::move_item(&mut lists, &mut modules, from, to) else {
        return false;
    };
    focus_next(&lists, &modules, landed);
    let title = item_title(&modules, &name);
    let said = match landed {
        Place::Lane(lane, index) => trf(
            MOVED,
            &[
                ("item", &title),
                ("lane", &tr(LANES[lane].1)),
                ("position", &(index + 1)),
                ("count", &lists[lane].len()),
            ],
        ),
        Place::Member(lane, group, member) => {
            let group = lists[lane].get(group).cloned().unwrap_or_default();
            trf(
                MOVED_INTO,
                &[
                    ("item", &title),
                    ("group", &group_title(&group)),
                    ("position", &(member + 1)),
                    ("count", &groups::members_of(&modules, &group).len()),
                ],
            )
        }
    };
    commit(ctx, before, &lists, modules);
    ctx.announce(&said);
    landed != from
}

/// A name for a group of `members`: the category they share (Network & Sound), else the first
/// one's name.
fn default_title(modules: &Modules, members: &[String]) -> String {
    let categories: Vec<catalog::Category> = members
        .iter()
        .map(|member| catalog::category(member))
        .collect();
    match categories.first() {
        Some(first)
            if categories.iter().all(|category| category == first)
                && *first != catalog::Category::Custom =>
        {
            tr(first.title()).to_owned()
        }
        _ => members
            .first()
            .map(|member| item_title(modules, member))
            .unwrap_or_default(),
    }
}

/// Makes the item at `from` and the item at `onto` (both in lanes) one group, at the place of
/// `onto`, with a name from them that is edited at once. Whether that worked.
pub(crate) fn combine(ctx: &Rc<Ctx>, from: Place, onto: Place) -> bool {
    let (Place::Lane(lane, target_index), Place::Lane(..)) = (onto, from) else {
        return false;
    };
    let mut lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let (Some(target), Some(moved)) = (
        groups::at(&lists, &modules, onto),
        groups::at(&lists, &modules, from),
    ) else {
        return false;
    };
    if target == moved || groups::is_group(&target) || groups::is_group(&moved) {
        return false;
    }
    // The dragged item next to the one it was dropped on (unless it is there), then both as
    // one group.
    if from != Place::Lane(lane, target_index + 1)
        && groups::move_item(
            &mut lists,
            &mut modules,
            from,
            Place::Lane(lane, target_index + 1),
        )
        .is_none()
    {
        return false;
    }
    let Some(at) = lists[lane].iter().position(|item| *item == target) else {
        return false;
    };
    let members = vec![target.clone(), moved.clone()];
    let title = default_title(&modules, &members);
    let name = groups::free_name(&lists, &modules, &title);
    if !groups::group(&mut lists, &mut modules, lane, &[at, at + 1], &name, None) {
        return false;
    }
    // A group of this name that Ctrl+Z took back may have left its fold.
    ctx.model().set_collapsed(Page::Bar, &name, false);
    focus_next(&lists, &modules, Place::Lane(lane, at));
    RENAME.with(|rename| rename.replace(Some(name.clone())));
    let said = trf(
        GROUPED,
        &[
            ("first", &item_title(&modules, &target)),
            ("second", &item_title(&modules, &moved)),
            ("group", &group_title(&name)),
        ],
    );
    commit(ctx, before, &lists, modules);
    ctx.announce(&said);
    true
}

/// Offers the items and groups of the lane of `place` to group the item there with.
pub(super) fn group_with(ctx: &Rc<Ctx>, anchor: &gtk::Widget, place: Place) {
    let Place::Lane(lane, index) = place else {
        return;
    };
    let lists = lists(ctx);
    let modules = ctx.modules();
    let moving_group = lists[lane]
        .get(index)
        .is_some_and(|name| groups::is_group(name));
    if moving_group {
        return;
    }
    let mut entries = Vec::new();
    for (other, name) in lists[lane].iter().enumerate() {
        if other == index {
            continue;
        }
        if groups::is_group(name) {
            let count = groups::members_of(&modules, name).len();
            entries.push(Entry::new(
                &trf(msg!("Add to {group}"), &[("group", &group_title(name))]),
                true,
                Box::new(move |ctx, _| {
                    move_to(ctx, place, Place::Member(lane, other, count));
                }),
            ));
        } else {
            entries.push(Entry::new(
                &trf(
                    msg!("Group With {item}"),
                    &[("item", &item_title(&modules, name))],
                ),
                true,
                Box::new(move |ctx, _| {
                    combine(ctx, place, Place::Lane(lane, other));
                }),
            ));
        }
    }
    if !entries.is_empty() {
        popup(ctx, anchor, entries);
    }
}

/// Gives group `name` a new name made from `title`.
pub(super) fn rename(ctx: &Rc<Ctx>, name: &str, title: &str) {
    let mut lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let Some(definition) = modules.definition(name) else {
        return;
    };
    let others: Vec<Vec<String>> = lists
        .iter()
        .map(|list| list.iter().filter(|item| *item != name).cloned().collect())
        .collect();
    let mut without = modules.clone();
    without.reset(name);
    let new = groups::free_name(&others, &without, title);
    if new == name {
        return;
    }
    for list in &mut lists {
        for item in list.iter_mut() {
            if item == name {
                new.clone_into(item);
            }
        }
    }
    modules.reset(name);
    modules.set(&new, definition);
    let place = lists.iter().enumerate().find_map(|(lane, list)| {
        list.iter()
            .position(|item| *item == new)
            .map(|index| Place::Lane(lane, index))
    });
    if let Some(place) = place {
        focus_next(&lists, &modules, place);
    }
    // A folded group stays folded under its new name, and an open one open: a group that had
    // the new name before may have left its fold.
    let folded = is_folded(ctx, name);
    ctx.model().set_collapsed(Page::Bar, name, false);
    ctx.model().set_collapsed(Page::Bar, &new, folded);
    commit(ctx, before, &lists, modules);
    ctx.announce(&trf(
        msg!("Group renamed {group}"),
        &[("group", &group_title(&new))],
    ));
}

/// Makes group `name` a drawer like `drawer`, or a plain pill.
pub(super) fn set_drawer(ctx: &Rc<Ctx>, name: &str, drawer: Option<Drawer>) {
    let lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let Some(mut definition) = modules.definition(name) else {
        return;
    };
    groups::set_drawer(&mut definition, drawer);
    modules.set(name, definition);
    commit(ctx, before, &lists, modules);
}

/// Puts the members of the group at `place` back into its lane.
pub(super) fn ungroup(ctx: &Rc<Ctx>, place: Place) {
    let Place::Lane(lane, index) = place else {
        return;
    };
    let mut lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let name = lists[lane].get(index).cloned().unwrap_or_default();
    if !groups::ungroup(&mut lists, &mut modules, lane, index) {
        return;
    }
    ctx.model().set_collapsed(Page::Bar, &name, false);
    focus_next(&lists, &modules, place);
    commit(ctx, before, &lists, modules);
    ctx.announce(&trf(
        msg!("Group {group} ungrouped. Its items are in the lane again."),
        &[("group", &group_title(&name))],
    ));
}

/// Removes the item at `place` (a group with its members), as one step of Ctrl+Z, with a note
/// to undo it.
pub(crate) fn remove(ctx: &Rc<Ctx>, place: Place, note: &Note) {
    let mut lists = lists(ctx);
    let before = ctx.modules();
    let mut modules = before.clone();
    let Some(name) = groups::at(&lists, &modules, place) else {
        return;
    };
    let title = if groups::is_group(&name) {
        group_title(&name)
    } else {
        item_title(&modules, &name)
    };
    match place {
        Place::Lane(lane, index) => {
            lists[lane].remove(index);
            if groups::is_group(&name) {
                modules.reset(&name);
                ctx.model().set_collapsed(Page::Bar, &name, false);
            }
            if let Some(last) = lists[lane].len().checked_sub(1) {
                focus_next(&lists, &modules, Place::Lane(lane, index.min(last)));
            }
        }
        Place::Member(lane, group, member) => {
            let group_name = lists[lane][group].clone();
            let mut members = groups::members_of(&modules, &group_name);
            members.remove(member);
            if let Some(last) = members.len().checked_sub(1) {
                groups::set_members(&mut modules, &group_name, &members);
                focus_next(
                    &lists,
                    &modules,
                    Place::Member(lane, group, member.min(last)),
                );
            } else {
                lists[lane].remove(group);
                modules.reset(&group_name);
                ctx.model().set_collapsed(Page::Bar, &group_name, false);
            }
        }
    }
    commit(ctx, before, &lists, modules);
    note.show(&trf(REMOVED, &[("item", &title)]));
}

/// Adds item `name` at the end of lane `key`, as one step of Ctrl+Z; the focus goes to it.
pub(crate) fn add_item(ctx: &Rc<Ctx>, key: &'static str, name: &str) {
    let mut list = ctx.list(key);
    ctx.remember(ctx.snapshot(&[key]));
    list.push(name.to_owned());
    // A group of this name that Ctrl+Z took back may have left its fold.
    ctx.model().set_collapsed(Page::Bar, name, false);
    let place = Place::Lane(lane_index(key), list.len() - 1);
    FOCUS.with(|focus| {
        focus.replace(Some(Focus {
            place,
            name: name.to_owned(),
            unfold: true,
        }))
    });
    ctx.model().set(key, None, Value::List(list));
}

/// A name for another item of `kind` that no lane or group has yet: `kind`, else `kind#2`,
/// `kind#3`, …; `kind-2`, `kind-3`, … for one that names an instance itself.
pub(crate) fn free_name(ctx: &Ctx, kind: &str) -> String {
    let taken = ctx.modules().shown(&lists(ctx));
    if !taken.iter().any(|name| name == kind) {
        return kind.to_owned();
    }
    let mark = if kind.contains('#') { '-' } else { '#' };
    (2..=taken.len() + 2)
        .map(|n| format!("{kind}{mark}{n}"))
        .find(|name| !taken.contains(name))
        .unwrap_or_else(|| kind.to_owned())
}

/// Whether a lane or a group has item `name`.
pub(crate) fn taken(ctx: &Ctx, name: &str) -> bool {
    ctx.modules()
        .shown(&lists(ctx))
        .iter()
        .any(|item| item == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_step_goes_into_and_out_of_groups() {
        let mut modules = Modules::default();
        modules.set(
            "group/g",
            json!({"modules": ["b", "c"]}).as_object().unwrap().clone(),
        );
        let lists = vec![vec!["a".to_owned(), "group/g".to_owned(), "d".to_owned()]];
        // a down: into the group, first
        assert_eq!(
            step_target(&lists, &modules, Place::Lane(0, 0), 1),
            Some(Place::Member(0, 1, 0))
        );
        // d up: into the group, last
        assert_eq!(
            step_target(&lists, &modules, Place::Lane(0, 2), -1),
            Some(Place::Member(0, 1, 2))
        );
        // b up: out, before the group; c down: out, after it
        assert_eq!(
            step_target(&lists, &modules, Place::Member(0, 1, 0), -1),
            Some(Place::Lane(0, 1))
        );
        assert_eq!(
            step_target(&lists, &modules, Place::Member(0, 1, 1), 1),
            Some(Place::Lane(0, 2))
        );
        // the group passes items, never goes into a group
        assert_eq!(
            step_target(&lists, &modules, Place::Lane(0, 1), -1),
            Some(Place::Lane(0, 0))
        );
        assert_eq!(step_target(&lists, &modules, Place::Lane(0, 0), -1), None);
    }
}
