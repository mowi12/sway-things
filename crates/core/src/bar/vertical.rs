// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A bar at the left or right edge: its items as they fit a narrow bar.
//!
//! The definitions are made for one line beside the others, which would make a vertical bar as
//! wide as the longest of them. So what the bar gets differs from what is stored: the parts of a
//! short text stand below each other (the icon above its value, day, date and time), a long text
//! (a window title, the name of a network) is turned by 90 degrees, and the members of a group
//! stand below each other. The stored definitions stay as they are, for the day the bar goes
//! back to the top.
//!
//! An item with a line break in its format, or with `rotate` or `justify`, was made for a
//! vertical bar and stays as it is. An import of a vertical bar marks its items so
//! ([`keep`]).

use serde_json::{Map, Value as Json};

use super::catalog;
use super::groups;
use super::modules::Modules;
use super::{kind_of, value};
use crate::registry::{Value, bar as keys};
use crate::state::State;

/// The side of the display a vertical bar stands at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The left edge.
    Left,
    /// The right edge.
    Right,
}

impl Side {
    /// The side `position` (a value of `bar.position`) names; none for the top and the bottom.
    pub fn named(position: &str) -> Option<Self> {
        match position {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    /// The side the bar of `state` stands at, if it is a vertical one.
    pub fn of(state: &State) -> Option<Self> {
        match value(state, keys::POSITION) {
            Value::Choice(position) => Self::named(&position),
            _ => None,
        }
    }

    /// How far a long text is turned, for waybar's `rotate`: read upward at the left edge and
    /// downward at the right one, with its feet toward the windows.
    pub const fn angle(self) -> u16 {
        match self {
            Self::Left => 90,
            Self::Right => 270,
        }
    }
}

/// What a long text is cut off at, in characters, where the item sets no `max-length`.
const LONGEST: u64 = 30;
/// The most characters of a line that still fits.
const WIDEST: usize = 6;

/// `modules` with the definitions of everything a bar with the items `lists` shows as they fit
/// at `side`.
pub fn fitted(modules: &Modules, lists: &[Vec<String>], side: Side) -> Modules {
    let mut fitted = modules.clone();
    for name in modules.shown(lists) {
        let definition = modules.definition(&name).unwrap_or_default();
        if let Some(definition) = fit(&name, &definition, side) {
            fitted.set(&name, definition);
        }
    }
    fitted
}

/// The `definition` of item `name` as it fits at `side`, if it has to change for that.
fn fit(name: &str, definition: &Map<String, Json>, side: Side) -> Option<Map<String, Json>> {
    if groups::is_group(name) {
        // Without an orientation, waybar puts the members across the bar.
        let across = definition
            .get("orientation")
            .and_then(Json::as_str)
            .is_none_or(|orientation| orientation == "horizontal");
        return across.then(|| {
            let mut fitted = definition.clone();
            fitted.insert("orientation".to_owned(), Json::from("inherit"));
            fitted
        });
    }
    let kind = catalog::find(name)?.name;
    // They stand below each other by themselves, or show no text.
    if matches!(
        kind,
        "sway/workspaces" | "tray" | "image" | "privacy" | "keyboard-state"
    ) {
        return None;
    }
    let mut formats: Vec<(String, String)> = definition
        .iter()
        .filter(|(key, _)| is_format(key))
        .filter_map(|(key, format)| Some((key.clone(), format.as_str()?.to_owned())))
        .collect();
    if definition.contains_key("rotate")
        || definition.contains_key("justify")
        || formats.iter().any(|(_, format)| format.contains('\n'))
    {
        return None;
    }
    if !formats.iter().any(|(key, _)| !is_other(key)) {
        let own = match kind {
            "custom" => "{}",
            "network" => "{ifname}",
            _ => catalog::built_in(name),
        };
        if own.is_empty() {
            return None;
        }
        formats.push(("format".to_owned(), own.to_owned()));
    }
    let mut fitted = definition.clone();
    // Room for the longest value, across the bar.
    fitted.remove("min-length");
    if formats
        .iter()
        .any(|(key, format)| !is_other(key) && is_long(name, kind, format))
    {
        fitted.insert("rotate".to_owned(), Json::from(side.angle()));
        if matches!(kind, "custom" | "mpris" | "mpd") {
            fitted
                .entry("max-length".to_owned())
                .or_insert_with(|| Json::from(LONGEST));
        }
        return Some(fitted);
    }
    let mut stacked = false;
    for (key, format) in formats {
        if is_other(&key) && is_long(name, kind, &format) {
            // What a click shows instead would widen the bar; the tooltip tells it too.
            fitted.remove(&key);
            continue;
        }
        let format = stack(kind, &format);
        stacked |= format.contains('\n');
        fitted.insert(key, Json::from(format));
    }
    if stacked {
        fitted.insert("justify".to_owned(), Json::from("center"));
        // It would put all lines in one.
        fitted.remove("max-length");
    }
    (fitted != *definition).then_some(fitted)
}

/// Marks the `definition` of item `name` of a bar that was made for the left or right edge, so
/// [`fitted`] leaves it as it is: with options that change nothing.
pub(super) fn keep(name: &str, definition: &mut Map<String, Json>) {
    if groups::is_group(name) {
        let orientation = definition.get("orientation").and_then(Json::as_str);
        if orientation.is_none_or(|orientation| orientation == "horizontal") {
            definition.insert("orientation".to_owned(), Json::from("orthogonal"));
        }
    } else {
        definition
            .entry("rotate".to_owned())
            .or_insert_with(|| Json::from(0));
    }
}

/// Whether option `key` holds what an item shows.
fn is_format(key: &str) -> bool {
    key.starts_with("format") && !matches!(key, "format-icons" | "format-time")
}

/// Whether format `key` only shows after a click.
fn is_other(key: &str) -> bool {
    key.starts_with("format-alt")
}

/// Whether `format` of item `name` shows a text that can't be broken into short lines.
fn is_long(name: &str, kind: &str, format: &str) -> bool {
    // The templates that show a sign, at most with a small number.
    let small = matches!(
        kind_of(name),
        "custom/notifications" | "custom/camera" | "custom/updates" | "custom/battery-notify"
    );
    let long = |placeholder: &str| {
        let (value, spec) = placeholder.split_once(':').unwrap_or((placeholder, ""));
        match kind {
            "clock" => ["%A", "%B", "%c", "%x"]
                .iter()
                .any(|name| spec.contains(name)),
            "custom" => matches!(value, "" | "text" | "alt") && !small,
            "sway/mode" | "sway/window" | "mpris" | "mpd" => true,
            _ => matches!(
                value,
                "essid"
                    | "ifname"
                    | "ipaddr"
                    | "gwaddr"
                    | "netmask"
                    | "bssid"
                    | "desc"
                    | "source_desc"
                    | "node_name"
                    | "device_alias"
                    | "device_address"
                    | "controller_alias"
                    | "status"
                    | "profile"
                    | "path"
                    | "long"
                    | "shortDescription"
                    | "time"
                    | "user"
            ),
        }
    };
    if pieces(format).any(|piece| matches!(piece, Piece::Value(value) if long(value))) {
        return true;
    }
    if kind == "clock" {
        return false;
    }
    let mut width = 0;
    for piece in pieces(format) {
        match piece {
            Piece::Text(" ") => width = 0,
            Piece::Text(_) => width += 1,
            Piece::Value(_) => width += 3,
            Piece::Markup(_) => {}
        }
        if width > WIDEST {
            return true;
        }
    }
    false
}

/// `format` with its parts below each other: a line per word, and of a clock per number.
fn stack(kind: &str, format: &str) -> String {
    let mut out = String::new();
    for piece in pieces(format) {
        match piece {
            Piece::Text(" ") => out.push('\n'),
            Piece::Value(spec) if kind == "clock" => {
                out.push('{');
                out.push_str(&stack_time(spec));
                out.push('}');
            }
            Piece::Value(value) => {
                out.push('{');
                out.push_str(value);
                out.push('}');
            }
            Piece::Text(text) | Piece::Markup(text) => out.push_str(text),
        }
    }
    let lines: Vec<&str> = out
        .trim_matches('\n')
        .split('\n')
        .map(|line| line.trim_end_matches(','))
        .collect();
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        // Two spaces of a clock keep the time apart from the date; more are no more.
        let gap = line.is_empty() && (kind != "clock" || out.ends_with("\n\n"));
        if gap {
            continue;
        }
        if index > 0 && !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

/// The time format `spec` (`:%a %e %b  %H:%M`, with the colon before it) with a line per part.
fn stack_time(spec: &str) -> String {
    let Some(spec) = spec.strip_prefix(':') else {
        return spec.to_owned();
    };
    let mut out = String::from(":");
    let mut chars = spec.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '%' => {
                let mut part = String::from('%');
                for next in chars.by_ref() {
                    part.push(next);
                    if !matches!(next, '-' | '_' | 'E' | 'O') {
                        break;
                    }
                }
                out.push_str(match part.as_str() {
                    "%R" => "%H\n%M",
                    "%T" => "%H\n%M\n%S",
                    "%F" => "%Y\n%m\n%d",
                    part => part,
                });
            }
            ' ' | ':' | '-' | '/' | '.' => out.push('\n'),
            other => out.push(other),
        }
    }
    out
}

/// A part of a format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece<'a> {
    /// One character shown as it is.
    Text(&'a str),
    /// What is between the braces of a placeholder.
    Value(&'a str),
    /// A tag of Pango markup, or an entity.
    Markup(&'a str),
}

/// The parts of `format`, in order.
fn pieces(format: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = format;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let to = |end: char| rest.find(end).map(|at| at + end.len_utf8());
        let (piece, end) = match first {
            '{' if !rest.starts_with("{{") => match to('}') {
                Some(end) => (Piece::Value(&rest[1..end - 1]), end),
                None => (Piece::Text(&rest[..1]), 1),
            },
            '<' => match to('>') {
                Some(end) => (Piece::Markup(&rest[..end]), end),
                None => (Piece::Text(&rest[..1]), 1),
            },
            other => (Piece::Text(&rest[..other.len_utf8()]), other.len_utf8()),
        };
        rest = &rest[end..];
        Some(piece)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The `definition` of item `name` as a bar at the left gets it.
    fn at_the_left(name: &str, definition: Json) -> Json {
        let Json::Object(definition) = definition else {
            panic!("{name}: not an object");
        };
        Json::Object(fit(name, &definition, Side::Left).unwrap_or(definition))
    }

    #[test]
    fn short_texts_stand_below_each_other() {
        assert_eq!(
            at_the_left(
                "battery",
                json!({"format": "{icon} {capacity}%", "format-plugged": "P  {capacity}% ",
                    "format-alt": "{icon} {time}", "format-icons": ["a b"], "min-length": 6})
            ),
            json!({"format": "{icon}\n{capacity}%", "format-plugged": "P\n{capacity}%",
                "format-icons": ["a b"], "justify": "center"})
        );
        assert_eq!(
            at_the_left("cpu", json!({"format": "<b color='red'>C</b> {usage}%"})),
            json!({"format": "<b color='red'>C</b>\n{usage}%", "justify": "center"})
        );
        // One part has nothing to break.
        let icon = json!({"format": "{icon}", "format-icons": ["a"]});
        assert_eq!(at_the_left("pulseaudio", icon.clone()), icon);
    }

    #[test]
    fn a_clock_has_a_line_per_part() {
        for (format, stacked) in [
            ("{:%H:%M}", "{:%H\n%M}"),
            ("{:%a %e %b  %H:%M}", "{:%a\n%e\n%b\n\n%H\n%M}"),
            ("{:L%a, %d.%m.}", "{:L%a\n%d\n%m\n}"),
            ("{:%F %T}", "{:%Y\n%m\n%d\n%H\n%M\n%S}"),
            ("T {:%-I:%M %p}", "T\n{:%-I\n%M\n%p}"),
        ] {
            assert_eq!(
                at_the_left("clock", json!({"format": format}))["format"],
                json!(stacked),
                "{format}"
            );
        }
        // Without a format it is waybar's own; a long one behind a click is left out.
        assert_eq!(
            at_the_left("clock", json!({"format-alt": "{:%A, %e %B}"})),
            json!({"format": "{:%H\n%M}", "justify": "center"})
        );
    }

    #[test]
    fn long_texts_are_turned() {
        assert_eq!(at_the_left("sway/window", json!({})), json!({"rotate": 90}));
        assert_eq!(
            at_the_left("network", json!({"format-wifi": "{essid} W"})),
            json!({"format-wifi": "{essid} W", "rotate": 90})
        );
        assert_eq!(
            at_the_left("custom/song", json!({"exec": "song", "format": "S {}"})),
            json!({"exec": "song", "format": "S {}", "rotate": 90, "max-length": 30})
        );
        assert_eq!(
            at_the_left("memory", json!({"format": "{used}G/{total}G"})),
            json!({"format": "{used}G/{total}G", "rotate": 90})
        );
        // At the right edge they read downward.
        let turned = fit("sway/mode", &Map::new(), Side::Right).unwrap();
        assert_eq!(turned["rotate"], json!(270));
        // A bell with a number is short, whatever its script says.
        let bell = json!({"exec": "bell", "format": "{icon}{text}"});
        assert_eq!(at_the_left("custom/notifications", bell.clone()), bell);
        let power = json!({"format": "P"});
        assert_eq!(at_the_left("custom/power", power.clone()), power);
    }

    #[test]
    fn groups_stand_along_the_bar() {
        for (orientation, along) in [
            (json!({"modules": []}), "inherit"),
            (json!({"orientation": "horizontal"}), "inherit"),
            (json!({"orientation": "orthogonal"}), "orthogonal"),
            (json!({"orientation": "vertical"}), "vertical"),
        ] {
            assert_eq!(
                at_the_left("group/a", orientation)["orientation"],
                json!(along)
            );
        }
    }

    #[test]
    fn what_was_made_for_a_vertical_bar_stays() {
        for definition in [
            json!({"format": "{icon}\n{volume}%"}),
            json!({"format": "{icon} {volume}%", "rotate": 90}),
            json!({"format": "{icon} {volume}%", "justify": "left"}),
        ] {
            assert_eq!(at_the_left("pulseaudio", definition.clone()), definition);
        }
        for (name, definition) in [
            ("clock", json!({"format": "{:%a %H:%M}"})),
            ("sway/window", json!({})),
            ("group/a", json!({"modules": ["clock"]})),
        ] {
            let Json::Object(mut kept) = definition else {
                panic!("{name}");
            };
            keep(name, &mut kept);
            assert_eq!(fit(name, &kept, Side::Left), None, "{name}");
        }
    }

    #[test]
    fn every_item_of_the_bar_and_its_members_are_fitted() {
        let mut modules = Modules::default();
        if let Json::Object(group) = json!({"modules": ["clock", "tray"]}) {
            modules.set("group/a", group);
        }
        let fitted = fitted(&modules, &[vec!["group/a".to_owned()]], Side::Left);
        assert_eq!(
            fitted.definition("group/a").unwrap()["orientation"],
            json!("inherit")
        );
        assert!(
            fitted.definition("clock").unwrap()["format"]
                .as_str()
                .unwrap()
                .contains('\n')
        );
        assert!(!fitted.is_stored("tray"));
        assert!(!modules.is_stored("clock"));
    }
}
