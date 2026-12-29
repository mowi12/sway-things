// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What waybar's `privacy` module watches: its option `modules`, a list of objects with a
//! `type`. Without the option, or with an empty list, waybar watches the screen and the
//! microphone, so a list that watches nothing can't be written.

use serde_json::{Value, json};

/// Something the module shows while an app uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watched {
    /// The screen, while it is shared or recorded.
    Screen,
    /// The microphone, while an app records.
    Microphone,
    /// Any app that plays sound.
    Playback,
}

impl Watched {
    /// Everything the module can watch, in the order of the form.
    pub const ALL: [Self; 3] = [Self::Screen, Self::Microphone, Self::Playback];

    /// Its `type` in the list.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Screen => "screenshare",
            Self::Microphone => "audio-in",
            Self::Playback => "audio-out",
        }
    }
}

/// The entries of `modules` as waybar reads it: its default for none.
fn entries(modules: Option<&Value>) -> Vec<Value> {
    match modules.and_then(Value::as_array) {
        Some(entries) if !entries.is_empty() => entries.clone(),
        _ => [Watched::Screen, Watched::Microphone]
            .map(|watched| json!({"type": watched.id()}))
            .to_vec(),
    }
}

/// Whether `entry` of the list is for `watched`.
fn is_for(entry: &Value, watched: Watched) -> bool {
    entry.get("type").and_then(Value::as_str) == Some(watched.id())
}

/// Whether the module with the option `modules` watches `watched`.
pub fn watches(modules: Option<&Value>, watched: Watched) -> bool {
    entries(modules).iter().any(|entry| is_for(entry, watched))
}

/// The option `modules` with `watched` on or off, the other entries as they are; `None` if it
/// would watch nothing.
pub fn with(modules: Option<&Value>, watched: Watched, on: bool) -> Option<Value> {
    let mut entries = entries(modules);
    if !on {
        entries.retain(|entry| !is_for(entry, watched));
    } else if !entries.iter().any(|entry| is_for(entry, watched)) {
        entries.push(json!({"type": watched.id()}));
    }
    Watched::ALL
        .into_iter()
        .any(|kind| entries.iter().any(|entry| is_for(entry, kind)))
        .then_some(Value::Array(entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watched(modules: Option<&Value>) -> Vec<Watched> {
        Watched::ALL
            .into_iter()
            .filter(|kind| watches(modules, *kind))
            .collect()
    }

    #[test]
    fn without_a_list_the_screen_and_the_microphone_are_watched() {
        let default = [Watched::Screen, Watched::Microphone];
        assert_eq!(watched(None), default);
        assert_eq!(watched(Some(&json!([]))), default);
        assert_eq!(watched(Some(&json!("audio-out"))), default);
        assert_eq!(
            watched(Some(&json!([{"type": "audio-out"}]))),
            [Watched::Playback]
        );
    }

    #[test]
    fn one_kind_changes_and_the_other_entries_keep_their_options() {
        let list = json!([{"type": "screenshare", "tooltip-icon-size": 32}, {"type": "audio-in"}]);
        let less = with(Some(&list), Watched::Microphone, false).unwrap();
        assert_eq!(
            less,
            json!([{"type": "screenshare", "tooltip-icon-size": 32}])
        );
        assert_eq!(
            with(Some(&less), Watched::Playback, true),
            Some(json!([
                {"type": "screenshare", "tooltip-icon-size": 32},
                {"type": "audio-out"}
            ]))
        );
        // On already, and from waybar's default.
        assert_eq!(with(Some(&less), Watched::Screen, true), Some(less.clone()));
        assert_eq!(
            with(None, Watched::Screen, false),
            Some(json!([{"type": "audio-in"}]))
        );
    }

    #[test]
    fn the_last_kind_stays() {
        let one = json!([{"type": "audio-in"}]);
        assert_eq!(with(Some(&one), Watched::Microphone, false), None);
        // An entry waybar doesn't know shows nothing.
        let unknown = json!([{"type": "audio-in"}, {"type": "camera"}]);
        assert_eq!(with(Some(&unknown), Watched::Microphone, false), None);
    }
}
