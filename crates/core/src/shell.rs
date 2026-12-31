// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text quoted for a shell: for the commands Sway Things shows, which the user runs in a
//! terminal, and for the lines of config files that a program gives to a shell. Sway Things
//! itself runs no shell.

use std::path::Path;

/// Something the user runs or writes themselves, as a text to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Snippet {
    /// A command for a terminal.
    Command(String),
    /// A line for a config file, or several.
    Line(String),
}

impl Snippet {
    /// `command` or `line`.
    pub fn id(&self) -> &'static str {
        match self {
            Self::Command(_) => "command",
            Self::Line(_) => "line",
        }
    }

    /// The text to copy.
    pub fn text(&self) -> &str {
        match self {
            Self::Command(text) | Self::Line(text) => text,
        }
    }
}

/// `text` in single quotes for a shell.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Whether `text` has only characters that mean nothing to a POSIX shell, so it needs no quotes.
pub fn is_plain(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|char| char.is_ascii_alphanumeric() || "_./-+,:@%=".contains(char))
}

/// `text` as one word for a POSIX shell: as it is where it [is plain](is_plain), else in single
/// quotes.
pub fn word(text: &str) -> String {
    if is_plain(text) {
        text.to_owned()
    } else {
        quoted(text)
    }
}

/// `path` for a POSIX shell: `~/` and the rest where it is in the home directory, quoted where
/// it needs to be.
pub fn path(path: &Path) -> String {
    let text = crate::home::tilde(path);
    match text.strip_prefix("~/") {
        Some(relative) => format!("~/{}", word(relative)),
        None if text == "~" => text,
        None => word(&text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_needs_quotes_gets_them() {
        assert_eq!(path(Path::new("/a-b/c.conf")), "/a-b/c.conf");
        assert_eq!(path(Path::new("/a b/c")), "'/a b/c'");
        assert_eq!(path(Path::new("/it's")), "'/it'\\''s'");
        assert_eq!(quoted("$x"), "'$x'");
    }
}
