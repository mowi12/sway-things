// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Named placeholders in translated strings.
//!
//! `format!` needs its format string as a literal, so it can't take a translation. A message with
//! values in it names them instead (`{count} problems in {file}`), and [`fill`] puts the values in
//! after the lookup. Translators can move the placeholders around, and xgettext flags such a
//! string as `rust-format`.

use std::fmt;
use std::ops::Range;

use crate::push;

/// A value for a placeholder: its name (without the braces) and what to put in.
pub type Arg<'a> = (&'a str, &'a dyn fmt::Display);

/// The placeholders whose values are shown verbatim: paths, commands, lines of a config, names
/// of packages, programs and options. Their values are typed as they are, so the app sets them
/// apart from the words around them.
const VERBATIM: &[&str] = &[
    "command",
    "commands",
    "config",
    "dir",
    "directory",
    "file",
    "files",
    "format",
    "home",
    "id",
    "key",
    "line",
    "names",
    "option",
    "package",
    "packages",
    "path",
    "pattern",
    "place",
    "places",
    "program",
    "programs",
    "schema",
    "style",
    "variable",
];

/// Whether the value of the placeholder `name` is shown verbatim: one of [`VERBATIM`], or a name
/// that ends in one of them after an underscore, such as `resume_command`.
pub fn is_verbatim(name: &str) -> bool {
    VERBATIM.contains(&name)
        || name
            .rsplit_once('_')
            .is_some_and(|(_, last)| VERBATIM.contains(&last))
}

/// A text with the parts that are shown verbatim: the values of [verbatim](is_verbatim)
/// placeholders and what a message puts in backticks, without the backticks. The app shows these
/// parts in a monospace font; elsewhere the text is plain.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Rich {
    text: String,
    verbatim: Vec<Range<usize>>,
}

impl Rich {
    /// `text` with no verbatim part.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            verbatim: Vec::new(),
        }
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The byte ranges of [`Rich::text`] that are shown verbatim, in order, not overlapping.
    pub fn verbatim(&self) -> &[Range<usize>] {
        &self.verbatim
    }

    /// The whole text, without the verbatim parts marked.
    pub fn into_text(self) -> String {
        self.text
    }

    /// Adds `text`, verbatim or not.
    pub fn push(&mut self, text: &str, verbatim: bool) {
        let start = self.text.len();
        self.text.push_str(text);
        if verbatim {
            self.mark(start..self.text.len());
        }
    }

    /// Adds `other` with its verbatim parts, or all of it verbatim.
    pub fn append(&mut self, other: &Self, verbatim: bool) {
        let start = self.text.len();
        self.text.push_str(&other.text);
        if verbatim {
            self.mark(start..self.text.len());
        } else {
            for range in &other.verbatim {
                self.mark(range.start + start..range.end + start);
            }
        }
    }

    /// Marks `range` verbatim, merged with the ranges before it that it touches.
    fn mark(&mut self, mut range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        while let Some(last) = self.verbatim.last() {
            if last.end < range.start {
                break;
            }
            range = last.start.min(range.start)..last.end.max(range.end);
            self.verbatim.pop();
        }
        self.verbatim.push(range);
    }
}

impl fmt::Display for Rich {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<&str> for Rich {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}

impl From<String> for Rich {
    fn from(text: String) -> Self {
        Self::plain(text)
    }
}

impl From<&String> for Rich {
    fn from(text: &String) -> Self {
        Self::plain(text.as_str())
    }
}

impl From<&Self> for Rich {
    fn from(rich: &Self) -> Self {
        rich.clone()
    }
}

impl From<Rich> for String {
    fn from(rich: Rich) -> Self {
        rich.text
    }
}

/// `text` with every `{name}` replaced by the value of the argument `name`, in one pass: a value
/// is never searched for placeholders itself, so device names and file names stay as they are.
/// `{{` and `}}` are literal braces. A placeholder without an argument is left as it is, and an
/// argument the text doesn't name is left out, so a faulty translation can't fail. Backticks stay,
/// as plain text shows what is verbatim with them.
pub fn fill(text: &str, args: &[Arg<'_>]) -> String {
    fill_args(text, args, false).into_text()
}

/// [`fill`], with the verbatim parts marked: the values of [verbatim](is_verbatim) placeholders
/// and what stands between two backticks, which are left out. A backtick without a second one is
/// kept as it is.
pub fn fill_rich(text: &str, args: &[Arg<'_>]) -> Rich {
    fill_args(text, args, true)
}

/// [`fill_with`] for display values.
fn fill_args(text: &str, args: &[Arg<'_>], backticks: bool) -> Rich {
    fill_with(text, backticks, |name, filled, verbatim| {
        let (_, value) = args.iter().find(|(arg, _)| *arg == name)?;
        let mut value_text = String::new();
        // Writing to a String can't fail.
        push!(value_text, "{value}");
        filled.push(&value_text, verbatim || is_verbatim(name));
        Some(())
    })
}

/// Fills `text`, with `value` writing the value of a placeholder into the text, verbatim if its
/// third argument is set. `value` gives `None` for a name it has no value for, which leaves the
/// placeholder as it is. With `backticks`, a pair of backticks marks what is between them as
/// verbatim and is left out; without, backticks are text.
pub(super) fn fill_with(
    text: &str,
    backticks: bool,
    mut value: impl FnMut(&str, &mut Rich, bool) -> Option<()>,
) -> Rich {
    let mut filled = Rich::default();
    let mut code: Option<usize> = None;
    let mut rest = text;
    let special: &[char] = if backticks {
        &['{', '}', '`']
    } else {
        &['{', '}']
    };
    while let Some(start) = rest.find(special) {
        filled.push(&rest[..start], false);
        let tail = &rest[start..];
        if let Some(after) = tail.strip_prefix('`') {
            if let Some(opened) = code.take() {
                filled.mark(opened..filled.text.len());
            } else if after.contains('`') {
                code = Some(filled.text.len());
            } else {
                filled.push("`", false);
            }
            rest = after;
            continue;
        }
        if let Some(after) = tail.strip_prefix("{{").or_else(|| tail.strip_prefix("}}")) {
            filled.push(&tail[..1], false);
            rest = after;
            continue;
        }
        let placeholder = tail
            .strip_prefix('{')
            .and_then(|inner| inner.split_once('}'));
        let known =
            placeholder.filter(|(name, _)| value(name, &mut filled, code.is_some()).is_some());
        if let Some((_, after)) = known {
            rest = after;
        } else {
            filled.push(&tail[..1], false);
            rest = &tail[1..];
        }
    }
    filled.push(rest, false);
    filled
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use std::ops::Range;

    use super::{fill, fill_rich, is_verbatim};

    #[test]
    fn fills_named_placeholders_in_any_order() {
        assert_eq!(
            fill(
                "{count} problems in {file}",
                &[("file", &"config"), ("count", &2)]
            ),
            "2 problems in config"
        );
        assert_eq!(
            fill("in {file}: {count}", &[("count", &2), ("file", &"config")]),
            "in config: 2"
        );
        assert_eq!(fill("{a}{a}", &[("a", &1)]), "11");
    }

    #[test]
    fn doubled_braces_are_literal() {
        assert_eq!(
            fill("{{count}} is {count}", &[("count", &3)]),
            "{count} is 3"
        );
        assert_eq!(fill("}} {{", &[]), "} {");
    }

    #[test]
    fn values_are_not_filled_again() {
        assert_eq!(
            fill(
                "{name} and {other}",
                &[("name", &"{other}"), ("other", &"x")]
            ),
            "{other} and x"
        );
    }

    #[test]
    fn faulty_texts_stay_as_they_are() {
        assert_eq!(fill("{unknown} {count}", &[("count", &1)]), "{unknown} 1");
        assert_eq!(fill("open { brace", &[]), "open { brace");
        assert_eq!(fill("trailing {", &[]), "trailing {");
        assert_eq!(fill("lone } brace", &[]), "lone } brace");
        assert_eq!(fill("no value", &[("count", &1)]), "no value");
    }

    #[test]
    fn backticks_mark_what_is_verbatim_and_are_left_out() {
        let rich = fill_rich("Run `systemctl start {unit}` now", &[("unit", &"cups")]);
        assert_eq!(rich.text(), "Run systemctl start cups now");
        assert_eq!(
            &rich.text()[rich.verbatim()[0].clone()],
            "systemctl start cups"
        );
        assert_eq!(rich.verbatim().len(), 1);
        assert_eq!(fill_rich("a lone ` stays", &[]).text(), "a lone ` stays");
        assert_eq!(fill_rich("`a` and `b", &[]).text(), "a and `b");
        // Plain text keeps its backticks.
        assert_eq!(fill("Run `x`", &[]), "Run `x`");
    }

    #[test]
    fn values_of_paths_and_commands_are_verbatim() {
        let rich = fill_rich(
            "{name} reads {file}",
            &[("name", &"Office"), ("file", &"/etc/cups.conf")],
        );
        assert_eq!(rich.text(), "Office reads /etc/cups.conf");
        assert_eq!(rich.verbatim(), &[Range { start: 13, end: 27 }]);
        assert!(is_verbatim("command"));
        assert!(is_verbatim("resume_command"));
        assert!(!is_verbatim("name"));
    }

    #[test]
    fn verbatim_parts_that_touch_are_one() {
        let rich = fill_rich("at {file}{line}", &[("file", &"config:"), ("line", &3)]);
        assert_eq!(rich.verbatim(), &[Range { start: 3, end: 11 }]);
        let rich = fill_rich("`run {command}`", &[("command", &"x")]);
        assert_eq!(rich.verbatim(), &[Range { start: 0, end: 5 }]);
    }

    proptest! {
        #[test]
        fn verbatim_ranges_lie_on_char_boundaries(text in ".*", value in ".*") {
            let rich = fill_rich(&text, &[("file", &value)]);
            for range in rich.verbatim() {
                prop_assert!(rich.text().get(range.clone()).is_some());
            }
        }

        #[test]
        fn text_without_braces_is_unchanged(text in "[^{}]*") {
            prop_assert_eq!(fill(&text, &[("a", &1)]), text);
        }

        #[test]
        fn any_text_is_filled_without_a_panic(text in ".*", value in ".*") {
            let _ = fill(&text, &[("a", &value), ("b", &1)]);
        }
    }
}
