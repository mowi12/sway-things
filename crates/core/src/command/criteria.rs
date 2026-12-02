// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use super::Target;

/// A window property that criteria can match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CriteriaKey {
    /// `app_id` (Wayland windows).
    AppId,
    /// `class` (Xwayland windows).
    Class,
    /// `instance` (Xwayland windows).
    Instance,
    /// `title`.
    Title,
    /// `shell` (`xdg_shell` or `xwayland`).
    Shell,
    /// `window_role` (Xwayland windows).
    WindowRole,
    /// `con_mark`.
    ConMark,
    /// `workspace`: the name of the workspace the window is on.
    Workspace,
}

impl CriteriaKey {
    const fn name(self) -> &'static str {
        match self {
            Self::AppId => "app_id",
            Self::Class => "class",
            Self::Instance => "instance",
            Self::Title => "title",
            Self::Shell => "shell",
            Self::WindowRole => "window_role",
            Self::ConMark => "con_mark",
            Self::Workspace => "workspace",
        }
    }
}

/// Window criteria such as `[app_id="^firefox\z"]`. Every value matches the property exactly.
///
/// sway compiles criteria values as PCRE2 regexes. A value is turned into an anchored regex in
/// which every character except ASCII letters, digits and `_` is written as `\x{…}`, so the
/// rendered criteria contain no quote, `$`, `]` or whitespace, whatever the value is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Criteria {
    all: bool,
    con_id: Option<i64>,
    matches: Vec<(CriteriaKey, String)>,
}

impl Criteria {
    /// Criteria without matches. Add at least one with [`Criteria::exact`] before rendering.
    pub fn new() -> Self {
        Self::default()
    }

    /// `[all]`: every window.
    pub fn all() -> Self {
        Self {
            all: true,
            con_id: None,
            matches: Vec::new(),
        }
    }

    /// `[con_id=<id>]`: the container with this id from `GET_TREE`. sway reads it as a number.
    pub fn con_id(id: i64) -> Self {
        Self {
            all: false,
            con_id: Some(id),
            matches: Vec::new(),
        }
    }

    /// Adds a match: the window's `key` property equals `value` exactly. Any string is allowed.
    #[must_use]
    pub fn exact(mut self, key: CriteriaKey, value: impl Into<String>) -> Self {
        self.matches.push((key, value.into()));
        self
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.all && self.con_id.is_none() && self.matches.is_empty()
    }

    /// Renders the criteria as one argument. Config lines are unescaped by sway, so their
    /// backslashes are doubled.
    pub(super) fn render(&self, target: Target) -> String {
        let backslash = match target {
            Target::Ipc => "\\",
            Target::Config => "\\\\",
        };
        let mut out = String::from("[");
        if self.all {
            out.push_str("all");
        }
        if let Some(id) = self.con_id {
            out.push_str("con_id=");
            out.push_str(&id.to_string());
        }
        let lead = self.all || self.con_id.is_some();
        for (index, (key, value)) in self.matches.iter().enumerate() {
            if lead || index > 0 {
                out.push(' ');
            }
            out.push_str(key.name());
            out.push_str("=\"^");
            for character in value.chars() {
                if character.is_ascii_alphanumeric() || character == '_' {
                    out.push(character);
                } else {
                    let code = format!("{:x}", u32::from(character));
                    out.push_str(backslash);
                    out.push_str("x{");
                    out.push_str(&code);
                    out.push('}');
                }
            }
            out.push_str(backslash);
            out.push_str("z\"");
        }
        out.push(']');
        out
    }
}

/// The app that criteria of a config line name, if they name exactly one: a single `app_id` or
/// `class` whose value is a plain name, optionally anchored (`[app_id="foot"]`,
/// `[class="^Steam$"]`, `[app_id="^foot\z"]`). Escapes as these builders write them
/// (`\x{3a}`) and a backslash before any other character count as that character. Criteria with
/// more tokens or a value with other regex syntax match more or less than one app: `None`.
///
/// `raw` is the criteria argument as sway's command handler gets it, with its brackets.
pub fn single_app(raw: &str) -> Option<String> {
    let inner = raw.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let (key, value) = inner.split_once('=')?;
    if !matches!(key.trim(), "app_id" | "class") {
        return None;
    }
    let value = value.trim();
    let value = match value.strip_prefix('"') {
        Some(quoted) => {
            let quoted = quoted.strip_suffix('"')?;
            // A quote that isn't escaped ends the value: another token follows.
            let mut escaped = false;
            for character in quoted.chars() {
                if character == '"' && !escaped {
                    return None;
                }
                escaped = character == '\\' && !escaped;
            }
            quoted.replace("\\\"", "\"")
        }
        None if value.contains(' ') => return None,
        None => value.to_owned(),
    };
    literal(&value)
}

/// The text a regex matches, if it is a plain text: anchors at both ends are left out, escapes
/// become their character.
fn literal(regex: &str) -> Option<String> {
    let regex = regex.strip_prefix('^').unwrap_or(regex);
    let regex = regex
        .strip_suffix("\\z")
        .or_else(|| regex.strip_suffix('$'))
        .unwrap_or(regex);
    let mut out = String::new();
    let mut chars = regex.chars();
    while let Some(character) = chars.next() {
        match character {
            '\\' => match chars.next()? {
                'x' => {
                    if chars.next()? != '{' {
                        return None;
                    }
                    let hex: String = chars.by_ref().take_while(|&digit| digit != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                escaped if escaped.is_ascii_alphanumeric() => return None,
                escaped => out.push(escaped),
            },
            '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' => {
                return None;
            }
            _ => out.push(character),
        }
    }
    (!out.is_empty()).then_some(out)
}
