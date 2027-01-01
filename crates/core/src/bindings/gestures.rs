// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Touchpad gestures: every `bindgesture` of the user's config and of Sway Things, read the way
//! sway reads them, the lines Sway Things writes for the items of `shortcuts.gestures`, the
//! changes the page makes to them, and the IPC commands that apply a change without a reload.
//!
//! They work as the keys do ([`super::ours`], [`super::edit`]): a gesture of the user's is
//! removed with an `unbindgesture` item after a placeholder of the same gesture, so the unbind
//! can't fail, and changed with a change item. The user's file is never touched.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::table::{DEFAULT_MODE, Source, binding_parts};
use crate::command::SwayCmd;
use crate::i18n::Text;
use crate::include::IncludeStatus;
use crate::manifest::HEADER;
use crate::msg;
use crate::registry::{ConfigFile, Value};
use crate::state::State;
use crate::sway_config::Directive;
use crate::sway_config::bindings::gesture::{Direction, Kind};
use crate::sway_config::bindings::{
    Category, Gesture, GestureError, GestureIdentity, GestureLine, Origin, describe,
};

pub use crate::registry::shortcuts::GESTURES;
pub use crate::registry::shortcuts::gesture_item::{
    GestureItem, gesture_text, parse_gesture, parse_gesture_strict,
};

/// The items of `shortcuts.gestures` stored in `state`, as written.
pub fn items(state: &State) -> Vec<String> {
    match state.get(GESTURES, None) {
        Some(Value::List(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// The suggested gestures: a three-finger swipe left for the next workspace and right for the
/// previous one, as in sway's manual.
pub fn suggested() -> [GestureLine; 2] {
    [
        GestureLine::bind(
            Gesture::new(Kind::Swipe, 3, &[Direction::Left]),
            "workspace next",
        ),
        GestureLine::bind(
            Gesture::new(Kind::Swipe, 3, &[Direction::Right]),
            "workspace prev",
        ),
    ]
}

/// A line of `50-bindings.conf` for a gesture of Sway Things.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GestureFileLine {
    /// Where it comes from: an item of `shortcuts.gestures` or the placeholder of its unbind.
    pub origin: Origin,
    /// The line; `Err` for an item that can't be written, which becomes a comment.
    pub line: Result<GestureLine, GestureError>,
    /// Whether it is written with `--no-warn`.
    pub no_warn: bool,
}

impl GestureFileLine {
    /// The command for the generated file.
    ///
    /// # Errors
    ///
    /// The [`GestureError`] of a line that can't be written.
    pub fn command(&self) -> Result<SwayCmd, GestureError> {
        let line = self.line.as_ref().map_err(Clone::clone)?;
        line.sway_cmd(self.no_warn)
    }
}

/// The gesture lines of `50-bindings.conf` for `state`, in order: the unbinds of the user's
/// gestures, each after its placeholder, then the bindings of the items.
pub fn file_lines(state: &State) -> Vec<GestureFileLine> {
    let parsed: Vec<Result<GestureItem, GestureError>> = items(state)
        .iter()
        .map(|item| parse_gesture_strict(item))
        .collect();
    let mut lines = Vec::new();
    for (index, item) in parsed.iter().enumerate() {
        match item {
            Ok(item) => {
                if let Some(unbind) = item.unbinding() {
                    let placeholder = GestureLine {
                        unbind: false,
                        command: Some("nop".to_owned()),
                        ..unbind.clone()
                    };
                    lines.push(GestureFileLine {
                        origin: Origin::Placeholder(index),
                        line: Ok(placeholder),
                        no_warn: true,
                    });
                    lines.push(GestureFileLine {
                        origin: Origin::Item(index),
                        line: Ok(unbind.clone()),
                        no_warn: false,
                    });
                }
            }
            Err(error) => lines.push(GestureFileLine {
                origin: Origin::Item(index),
                line: Err(error.clone()),
                no_warn: false,
            }),
        }
    }
    for (index, item) in parsed.iter().enumerate() {
        if let Some(binding) = item.as_ref().ok().and_then(GestureItem::binding) {
            lines.push(GestureFileLine {
                origin: Origin::Item(index),
                line: Ok(binding.clone()),
                no_warn: false,
            });
        }
    }
    lines
}

/// A gesture line and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GestureBound {
    /// The line, with its mode.
    pub line: GestureLine,
    /// Where it is.
    pub source: Source,
}

/// The gesture lines of the user's `directives`; `after` is the index of the first one sway
/// reads after the generated files.
fn user_lines(directives: &[Directive], after: Option<usize>) -> Vec<GestureBound> {
    directives
        .iter()
        .enumerate()
        .filter_map(|(index, directive)| {
            let (mode, name, args) = binding_parts(directive)?;
            let line = GestureLine {
                mode,
                ..GestureLine::read(name, args).ok()?
            };
            Some(GestureBound {
                line,
                source: Source {
                    file: Arc::clone(&directive.file),
                    line: directive.line,
                    text: directive.text.clone(),
                    origin: Origin::User,
                    after_ours: after.is_some_and(|after| index >= after),
                },
            })
        })
        .collect()
}

/// The lines of the generated file at `path` as sway reads them. They come after the key
/// bindings' lines, whose count `offset` is.
fn our_lines(lines: &[GestureFileLine], path: &Arc<Path>, offset: usize) -> Vec<GestureBound> {
    let header = HEADER.lines().count();
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, file_line)| {
            let line = file_line.line.as_ref().ok()?;
            let text = file_line
                .command()
                .ok()?
                .render(crate::command::Target::Config)
                .ok()?;
            Some(GestureBound {
                line: line.clone(),
                source: Source {
                    file: Arc::clone(path),
                    line: header + offset + index + 1,
                    text,
                    origin: file_line.origin,
                    after_ours: false,
                },
            })
        })
        .collect()
}

/// The gesture lines sway reads, in order: the user's before the generated files, ours, the
/// user's after them. Without the generated files included, ours aren't read.
pub fn sequence_of(
    directives: &[Directive],
    position: Option<usize>,
    state: &State,
    path: &Path,
) -> Vec<GestureBound> {
    let user = user_lines(directives, position);
    if position.is_none() {
        return user;
    }
    let path: Arc<Path> = path.into();
    let split = user
        .iter()
        .position(|bound| bound.source.after_ours)
        .unwrap_or(user.len());
    let mut lines = user;
    let after = lines.split_off(split);
    let offset = super::ours::file_lines(state).len();
    lines.extend(our_lines(&file_lines(state), &path, offset));
    lines.extend(after);
    lines
}

/// What became of a gesture line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fate {
    /// sway has it.
    InEffect,
    /// A later line with the same gesture took its place: the entry at this index.
    Replaced(usize),
    /// An unbind removed it.
    Removed,
}

/// A gesture line and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    bound: GestureBound,
    fate: Fate,
    replaces: Vec<usize>,
}

/// The gesture bindings of `lines` in the order sway reads them, as sway keeps them
/// (`gesture_binding_add`, `gesture_binding_remove`): one with the identity of an earlier one
/// takes its place, an unbind removes the one with its identity.
fn table(lines: Vec<GestureBound>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut active: HashMap<GestureIdentity, usize> = HashMap::new();
    for bound in lines {
        let identity = bound.line.identity();
        if bound.line.unbind {
            if let Some(index) = active.remove(&identity)
                && let Some(entry) = entries.get_mut(index)
            {
                entry.fate = Fate::Removed;
            }
            continue;
        }
        let index = entries.len();
        let mut replaces = Vec::new();
        if let Some(old) = active.insert(identity, index) {
            if let Some(entry) = entries.get_mut(old) {
                entry.fate = Fate::Replaced(index);
            }
            replaces.push(old);
        }
        entries.push(Entry {
            bound,
            fate: Fate::InEffect,
            replaces,
        });
    }
    entries
}

/// What a row of the list of gestures is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GestureRowKind {
    /// A gesture of the user's.
    Hand,
    /// A gesture Sway Things adds: the item at this index.
    Added {
        /// The index of the item.
        item: usize,
    },
    /// A gesture of the user's that Sway Things changed: the change item at this index.
    Changed {
        /// The index of the change item.
        item: usize,
        /// The user's gesture, as their config has it.
        original: GestureLine,
    },
    /// A gesture of the user's that Sway Things removes: the item at this index.
    Removed {
        /// The index of the item.
        item: usize,
    },
}

/// A row of the list of gestures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GestureRow {
    /// The gesture as it is now: for a changed one, the new gesture and command.
    pub line: GestureLine,
    /// Where it is: the user's line, or the line of the generated file.
    pub source: Source,
    /// What it is.
    pub kind: GestureRowKind,
    /// Whether sway has it.
    pub in_effect: bool,
    /// Where the line is that took its place, if a later one did.
    pub replaced_by: Option<Source>,
    /// Where the lines are whose place it took.
    pub replaces: Vec<Source>,
}

/// Why a gesture can't be changed on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// sway reads it after Sway Things' file.
    AfterOurs,
    /// It is in a mode; the page binds gestures in the default mode.
    Mode,
    /// It has more than one direction, which the page doesn't make.
    Directions,
    /// It is for one device, `--exact`, or can't be written back.
    Options,
}

impl Lock {
    /// Why, to show.
    pub fn text(self) -> Text {
        match self {
            Self::AfterOurs => {
                msg!("Read after Sway Things' file, so it can only be changed in your config")
                    .into()
            }
            Self::Mode => msg!("In a mode, so it can only be changed in your config").into(),
            Self::Directions => {
                msg!("Has more than one direction, so it can only be changed in your config").into()
            }
            Self::Options => {
                msg!("Has options this page doesn't set, so it can only be changed in your config")
                    .into()
            }
        }
    }
}

impl GestureRow {
    /// Whether `other` is this gesture in another listing, whatever changed around it.
    fn is_same(&self, other: &Self) -> bool {
        self.line == other.line
            && match (&self.kind, &other.kind) {
                (GestureRowKind::Hand, GestureRowKind::Hand) => self.source == other.source,
                (GestureRowKind::Added { .. }, GestureRowKind::Added { .. })
                | (GestureRowKind::Removed { .. }, GestureRowKind::Removed { .. }) => true,
                (
                    GestureRowKind::Changed { original, .. },
                    GestureRowKind::Changed {
                        original: other, ..
                    },
                ) => original == other,
                _ => false,
            }
    }

    /// What kind of thing it does.
    pub fn category(&self) -> Category {
        self.line
            .command
            .as_deref()
            .map_or(Category::Other, Category::of)
    }

    /// What it does in words, if it is a common command.
    pub fn description(&self) -> Option<Text> {
        self.line.command.as_deref().and_then(describe)
    }

    /// Why it can't be changed here, if it can't: only what the page's dialog makes can be
    /// changed, a gesture of the default mode for every device with one direction or any.
    pub fn lock(&self) -> Option<Lock> {
        match self.kind {
            GestureRowKind::Removed { .. } => return None,
            GestureRowKind::Hand if self.source.after_ours => return Some(Lock::AfterOurs),
            _ => {}
        }
        if self.line.mode != DEFAULT_MODE {
            Some(Lock::Mode)
        } else if self.line.gesture.directions().len() > 1 {
            Some(Lock::Directions)
        } else if self.line.exact
            || self.line.input.is_some()
            || self.line.unbinding().config(false).is_err()
        {
            Some(Lock::Options)
        } else {
            None
        }
    }

    /// Whether `words` (in lowercase) are all in its gesture, label, command or description.
    pub fn matches(&self, words: &[String]) -> bool {
        let mut haystack = vec![
            self.line.gesture.text(),
            self.line.gesture.label().translated().to_lowercase(),
            self.line.gesture.label().english().to_lowercase(),
            self.line.command.clone().unwrap_or_default().to_lowercase(),
        ];
        if let Some(description) = self.description() {
            haystack.push(description.translated().to_lowercase());
            haystack.push(description.english().to_lowercase());
        }
        words
            .iter()
            .all(|word| haystack.iter().any(|text| text.contains(word.as_str())))
    }
}

/// Every gesture of the user's config and of Sway Things.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GestureListing {
    rows: Vec<GestureRow>,
}

impl GestureListing {
    /// The gestures of the user's config in `status` and of the settings in `state`, whose
    /// generated file is at `path`.
    pub fn new(status: &IncludeStatus, state: &State, path: &Path) -> Self {
        Self::of(
            &status.config().directives,
            status.position(ConfigFile::Bindings),
            state,
            path,
        )
    }

    /// [`GestureListing::new`] for the user's `directives`, of which sway reads those from
    /// `position` on after the generated file.
    pub fn of(
        directives: &[Directive],
        position: Option<usize>,
        state: &State,
        path: &Path,
    ) -> Self {
        let entries = table(sequence_of(directives, position, state, path));
        let items: Vec<Option<GestureItem>> = items(state)
            .iter()
            .map(|item| parse_gesture(item).ok())
            .collect();
        Self {
            rows: rows(&entries, &items),
        }
    }

    /// The index of `row`, a row of an earlier listing, in this one, like
    /// [`Listing::index_of`](super::Listing::index_of).
    pub fn index_of(&self, row: &GestureRow) -> Option<usize> {
        self.rows.iter().position(|other| row.is_same(other))
    }

    /// The rows, in the order sway reads the gestures.
    pub fn rows(&self) -> &[GestureRow] {
        &self.rows
    }
}

/// The index of the entry the placeholder of each unbind item replaced: the user's gesture the
/// item removes.
fn removed_by_item(entries: &[Entry]) -> HashMap<usize, usize> {
    let mut removed = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Fate::Replaced(by) = entry.fate
            && let Some(Origin::Placeholder(item)) =
                entries.get(by).map(|entry| entry.bound.source.origin)
        {
            removed.insert(item, index);
        }
    }
    removed
}

/// The rows of `entries`, with the `items` of `shortcuts.gestures`.
fn rows(entries: &[Entry], items: &[Option<GestureItem>]) -> Vec<GestureRow> {
    let removed = removed_by_item(entries);
    let is_change = |item: usize| matches!(items.get(item), Some(Some(GestureItem::Change { .. })));
    let entry_of = |origin: Origin| {
        entries
            .iter()
            .position(|entry| entry.bound.source.origin == origin)
    };
    let row = |index: usize, kind: GestureRowKind| -> Option<GestureRow> {
        let entry = entries.get(index)?;
        let replaced_by = match entry.fate {
            Fate::Replaced(by) => entries.get(by).map(|other| other.bound.source.clone()),
            _ => None,
        };
        Some(GestureRow {
            line: entry.bound.line.clone(),
            source: entry.bound.source.clone(),
            kind,
            in_effect: entry.fate == Fate::InEffect,
            replaced_by,
            replaces: entry
                .replaces
                .iter()
                .filter_map(|old| entries.get(*old))
                .map(|old| old.bound.source.clone())
                .collect(),
        })
    };
    let mut rows = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let source = &entry.bound.source;
        let made = match source.origin {
            Origin::Placeholder(_)
            | Origin::Group(_)
            | Origin::Feature(_)
            | Origin::Fixed(_)
            | Origin::App(_) => {
                continue;
            }
            Origin::Item(item) if is_change(item) && removed.contains_key(&item) => continue,
            Origin::Item(item) => row(index, GestureRowKind::Added { item }),
            Origin::User => {
                let unbind = removed
                    .iter()
                    .find(|(_, user)| **user == index)
                    .map(|(item, _)| *item);
                match unbind {
                    Some(item) if is_change(item) => {
                        let Some(new) = entry_of(Origin::Item(item)) else {
                            continue;
                        };
                        let kind = GestureRowKind::Changed {
                            item,
                            original: entry.bound.line.clone(),
                        };
                        row(new, kind).map(|made| GestureRow {
                            source: source.clone(),
                            ..made
                        })
                    }
                    Some(item) => {
                        row(index, GestureRowKind::Removed { item }).map(|made| GestureRow {
                            in_effect: false,
                            replaced_by: None,
                            ..made
                        })
                    }
                    None => row(index, GestureRowKind::Hand),
                }
            }
        };
        rows.extend(made);
    }
    rows
}

/// `items` without the item at `index`.
fn without(items: &[String], index: usize) -> Vec<String> {
    items
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != index)
        .map(|(_, item)| item.clone())
        .collect()
}

/// Makes room in `items` for a gesture with `identity`, as for the keys ([`super::edit`]): a
/// gesture in effect with it, other than the row at `skip`, goes, so sway never warns about one
/// that replaces another. The user's are unbound with `unbinds`, Sway Things' items dropped, and
/// a change keeps only its unbind.
fn displace(
    listing: &GestureListing,
    items: &mut [Option<String>],
    unbinds: &mut Vec<String>,
    identity: &GestureIdentity,
    skip: Option<usize>,
) {
    for (index, row) in listing.rows().iter().enumerate() {
        if !row.in_effect || Some(index) == skip || row.line.identity() != *identity {
            continue;
        }
        match &row.kind {
            GestureRowKind::Hand if row.lock().is_none() => {
                unbinds.push(gesture_text(&row.line.unbinding()));
            }
            GestureRowKind::Added { item } => {
                if let Some(slot) = items.get_mut(*item) {
                    *slot = None;
                }
            }
            GestureRowKind::Changed { item, original } => {
                if let Some(slot) = items.get_mut(*item) {
                    *slot = Some(gesture_text(&original.unbinding()));
                }
            }
            _ => {}
        }
    }
}

/// The items after saving `line` as the gesture of the row at `edited`, or as a new one with
/// `None`. One of the user's is changed with a change item.
pub fn save(
    listing: &GestureListing,
    items: &[String],
    edited: Option<usize>,
    line: &GestureLine,
) -> Vec<String> {
    let mut slots: Vec<Option<String>> = items.iter().cloned().map(Some).collect();
    let mut unbinds = Vec::new();
    displace(listing, &mut slots, &mut unbinds, &line.identity(), edited);
    let new = gesture_text(line);
    let change = |original: &GestureLine| {
        format!(
            "{} {} {new}",
            gesture_text(&original.unbinding()),
            super::ours::CHANGE
        )
    };
    let edited_row = edited.and_then(|index| listing.rows().get(index));
    match edited_row.map(|row| (&row.kind, &row.line)) {
        Some((GestureRowKind::Hand, original)) => slots.push(Some(change(original))),
        Some((GestureRowKind::Added { item }, _)) => {
            if let Some(slot) = slots.get_mut(*item) {
                *slot = Some(new);
            }
        }
        Some((GestureRowKind::Changed { item, original }, _)) => {
            if let Some(slot) = slots.get_mut(*item) {
                *slot = Some(change(original));
            }
        }
        Some((GestureRowKind::Removed { .. }, _)) | None => slots.push(Some(new)),
    }
    unbinds.extend(slots.into_iter().flatten());
    unbinds
}

/// The items after removing the gesture of `row`: one of the user's with an unbind, one of
/// Sway Things' by dropping its item; a changed one goes with its original.
pub fn remove(items: &[String], row: &GestureRow) -> Vec<String> {
    match &row.kind {
        GestureRowKind::Hand => {
            let mut items = items.to_vec();
            items.push(gesture_text(&row.line.unbinding()));
            items
        }
        GestureRowKind::Added { item } => without(items, *item),
        GestureRowKind::Changed { item, original } => {
            let mut items = items.to_vec();
            if let Some(slot) = items.get_mut(*item) {
                *slot = gesture_text(&original.unbinding());
            }
            items
        }
        GestureRowKind::Removed { .. } => items.to_vec(),
    }
}

/// The items after putting the user's gesture of `row` back as their config has it.
pub fn restore(items: &[String], row: &GestureRow) -> Vec<String> {
    match row.kind {
        GestureRowKind::Changed { item, .. } | GestureRowKind::Removed { item } => {
            without(items, item)
        }
        GestureRowKind::Hand | GestureRowKind::Added { .. } => items.to_vec(),
    }
}

/// The items with the [`suggested`] gestures added, each taking the place of one with the same
/// gesture.
pub fn add_suggested(listing: &GestureListing, items: &[String]) -> Vec<String> {
    let mut slots: Vec<Option<String>> = items.iter().cloned().map(Some).collect();
    let mut unbinds = Vec::new();
    let suggested = suggested();
    for line in &suggested {
        displace(listing, &mut slots, &mut unbinds, &line.identity(), None);
    }
    slots.extend(suggested.iter().map(|line| Some(gesture_text(line))));
    unbinds.extend(slots.into_iter().flatten());
    unbinds
}

/// The gestures in effect, in the order sway read them.
fn in_effect(entries: &[Entry]) -> Vec<(GestureIdentity, &GestureLine)> {
    entries
        .iter()
        .filter(|entry| entry.fate == Fate::InEffect)
        .map(|entry| (entry.bound.line.identity(), &entry.bound.line))
        .collect()
}

/// The IPC commands that change the gestures of a running sway from those of `before` to those
/// of `now`, as [`super::live::commands`] does for the keys.
///
/// # Errors
///
/// A [`GestureError`] if a gesture that changes can't be sent exactly: then a reload of sway is
/// the way.
pub fn live_commands(
    directives: &[Directive],
    position: Option<usize>,
    before: &State,
    now: &State,
) -> Result<Vec<SwayCmd>, GestureError> {
    let path = Path::new("50-bindings.conf");
    let old_entries = table(sequence_of(directives, position, before, path));
    let new_entries = table(sequence_of(directives, position, now, path));
    let old = in_effect(&old_entries);
    let new = in_effect(&new_entries);
    let old_by: HashMap<&GestureIdentity, &GestureLine> =
        old.iter().map(|(id, line)| (id, *line)).collect();
    let new_by: HashMap<&GestureIdentity, &GestureLine> =
        new.iter().map(|(id, line)| (id, *line)).collect();
    let mut commands = Vec::new();
    for (identity, line) in &old {
        if new_by.contains_key(identity) {
            continue;
        }
        let unbind = line.unbinding();
        let placeholder = GestureLine {
            unbind: false,
            command: Some("nop".to_owned()),
            ..unbind.clone()
        };
        commands.push(live(&placeholder, true)?);
        commands.push(live(&unbind, false)?);
    }
    for (identity, line) in &new {
        let same = old_by
            .get(identity)
            .is_some_and(|old| old.command == line.command);
        if !same {
            commands.push(live(line, true)?);
        }
    }
    Ok(commands)
}

/// `line` as a command for a running sway.
fn live(line: &GestureLine, no_warn: bool) -> Result<SwayCmd, GestureError> {
    match line.ipc(no_warn)? {
        Some(ipc) => Ok(SwayCmd::rendered_binding(line.config(no_warn)?, Some(ipc))),
        None => Err(GestureError::NotLive),
    }
}

#[cfg(test)]
mod tests;
