// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Binding modes as the Keyboard Shortcuts page adds and removes them. A new one has a name, the
//! keys that enter it from the default mode, Escape and Enter to leave it, and what it starts
//! with (nothing, or the resize keys of sway's sample config).
//!
//! A mode is nothing but its bindings: the items `mode "<name>" bindsym …` of
//! `shortcuts.bindings` and the binding of the default mode that enters it
//! (`bindsym <keys> mode "<name>"`). Each is added like any new binding ([`edit::add`]), so a
//! binding of the user's on the same keys is changed, never edited in their file. Removing a mode
//! removes its bindings and those that enter it the same way ([`edit::remove`]): sway has no
//! command that deletes a mode, and one without bindings is left with no way out.

use super::edit;
use super::listing::{Listing, Row, RowKind};
use super::ours::{self, item_text};
use crate::sway_config::bindings::{
    BindCommand, DEFAULT_MODE, Keymap, Line, LineError, is_mode_name,
};
use crate::sway_config::line::{split_args, strip_quotes};

/// What a new mode starts with, besides the keys that leave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// No bindings.
    Nothing,
    /// The resize keys of sway's sample config: H, J, K, L and the arrows shrink or grow the
    /// window by 10 px.
    Resize,
}

/// The name sway's sample config gives its resize mode.
pub const RESIZE: &str = "resize";

/// The keys sway's sample config enters the resize mode with.
pub const RESIZE_KEYS: &str = "$mod+r";

/// The resize keys of sway's sample config, without the keys that leave the mode.
const RESIZE_BINDINGS: [(&str, &str); 8] = [
    ("h", "resize shrink width 10px"),
    ("j", "resize grow height 10px"),
    ("k", "resize shrink height 10px"),
    ("l", "resize grow width 10px"),
    ("Left", "resize shrink width 10px"),
    ("Down", "resize grow height 10px"),
    ("Up", "resize shrink height 10px"),
    ("Right", "resize grow width 10px"),
];

/// The keys that leave a mode, as in sway's sample config.
const LEAVE_KEYS: [&str; 2] = ["Return", "Escape"];

/// Why a mode can't be added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeError {
    /// The name can't be written, or is the default mode's.
    Name,
    /// A mode of that name exists already.
    Exists,
    /// A binding can't be written.
    Line(LineError),
}

impl From<LineError> for ModeError {
    fn from(error: LineError) -> Self {
        Self::Line(error)
    }
}

/// A binding of the mode `mode` on `keys` that runs `command`.
fn binding(mode: &str, keys: &str, command: &str) -> Result<Line, LineError> {
    ours::parse_item(&format!("mode \"{mode}\" bindsym {keys} {command}"))
}

/// The items with a new mode `name` added: `enter` (a binding of the default mode, whose
/// command is replaced) enters it, Escape and Enter leave it if `leave`, and `start` gives it
/// its first bindings.
///
/// # Errors
///
/// [`ModeError::Name`] for a name that can't be written or is `default`, [`ModeError::Exists`]
/// for a mode the listing has, and [`ModeError::Line`] for keys that can't be written.
pub fn add(
    listing: &Listing,
    items: &[String],
    name: &str,
    enter: &Line,
    leave: bool,
    start: Start,
    keymap: Option<&dyn Keymap>,
) -> Result<Vec<String>, ModeError> {
    let name = name.trim();
    if !is_mode_name(name) || name.eq_ignore_ascii_case(DEFAULT_MODE) {
        return Err(ModeError::Name);
    }
    if listing.modes().iter().any(|mode| mode == name) {
        return Err(ModeError::Exists);
    }
    let command = BindCommand::checked(&format!("mode \"{name}\""))
        .map_err(|error| ModeError::Line(error.into()))?;
    let enter = Line {
        mode: DEFAULT_MODE.to_owned(),
        unbind: false,
        command: Some(command.as_str().to_owned()),
        ..enter.clone()
    };
    let mut lines = Vec::new();
    if start == Start::Resize {
        for (keys, command) in RESIZE_BINDINGS {
            lines.push(binding(name, keys, command)?);
        }
    }
    if leave {
        for keys in LEAVE_KEYS {
            lines.push(binding(name, keys, "mode \"default\"")?);
        }
    }
    let mut items = edit::add(listing, items, &enter, keymap);
    // The mode's own bindings can't clash with anything: the mode is new.
    items.extend(lines.iter().map(ours::item_text));
    Ok(items)
}

/// The bindings in effect that removing the mode `name` concerns, by their index in the listing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removal {
    /// The bindings of the mode that Sway Things can remove.
    pub bindings: Vec<usize>,
    /// The bindings of the default mode that enter it (`mode "<name>"`) and can be removed.
    pub entries: Vec<usize>,
    /// Those of both kinds that can't be removed here: read after the generated files, or
    /// bound by another setting.
    pub kept: Vec<usize>,
}

impl Removal {
    /// Whether there is anything to remove.
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty() && self.entries.is_empty()
    }
}

/// Whether `command` is exactly `mode <name>`, quoted or not.
fn enters(command: &str, name: &str) -> bool {
    let words = split_args(command.as_bytes());
    match words.as_slice() {
        [verb, mode] => {
            verb.eq_ignore_ascii_case(b"mode") && strip_quotes(mode).as_slice() == name.as_bytes()
        }
        _ => false,
    }
}

/// Whether Sway Things can remove the binding of `row`.
fn removable(row: &Row) -> bool {
    match row.kind {
        RowKind::Hand => row.editable(),
        RowKind::Added { .. } | RowKind::Changed { .. } => true,
        RowKind::Removed { .. }
        | RowKind::Group { .. }
        | RowKind::Feature { .. }
        | RowKind::App { .. } => false,
    }
}

/// What removing the mode `name` of `listing` removes and what stays.
pub fn removal(listing: &Listing, name: &str) -> Removal {
    let mut removal = Removal::default();
    for (index, row) in listing.rows().iter().enumerate() {
        if !row.in_effect {
            continue;
        }
        let entry = row.mode() == DEFAULT_MODE
            && row
                .line
                .command
                .as_deref()
                .is_some_and(|command| enters(command, name));
        if row.mode() != name && !entry {
            continue;
        }
        match (removable(row), entry) {
            (false, _) => removal.kept.push(index),
            (true, true) => removal.entries.push(index),
            (true, false) => removal.bindings.push(index),
        }
    }
    removal
}

/// The items without the mode `name`: what [`removal`] says goes is removed like a single
/// binding by [`edit::remove`], all at once.
pub fn remove(listing: &Listing, items: &[String], name: &str) -> Vec<String> {
    let removal = removal(listing, name);
    let mut items = items.to_vec();
    let mut gone = Vec::new();
    let mut unbinds = Vec::new();
    for index in removal.bindings.iter().chain(&removal.entries) {
        let Some(row) = listing.rows().get(*index) else {
            continue;
        };
        match &row.kind {
            RowKind::Hand => unbinds.push(item_text(&row.line.unbinding())),
            RowKind::Added { item } => gone.push(*item),
            RowKind::Changed { item, original } => {
                if let Some(slot) = items.get_mut(*item) {
                    *slot = item_text(&original.unbinding());
                }
            }
            RowKind::Removed { .. }
            | RowKind::Group { .. }
            | RowKind::Feature { .. }
            | RowKind::App { .. } => {}
        }
    }
    let mut items = edit::without(&items, &gone);
    items.extend(unbinds);
    items
}
