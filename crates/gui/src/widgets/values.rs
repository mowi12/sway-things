// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How a row shows a value in words: a number with its unit, a choice by its label, a theme by
//! its title. Shared by the setting rows, the group rows and the indicators, and below the pages
//! whose themes it names (Cursor & Tablet, Apps Look & Feel), which offer the same lists.

use sway_things_core::cursor::{self, CursorTheme, DEFAULT_THEME};
use sway_things_core::look::{self, Theme};
use sway_things_core::registry::{Kind, Setting, Value};
use sway_things_core::sway_config::Disk;

use crate::i18n::{msg, tr, trf};

/// The key of the cursor theme.
const CURSOR_THEME: &str = sway_things_core::registry::cursor::THEME;
/// The key of the GTK theme.
const GTK_THEME: &str = sway_things_core::registry::look::GTK_THEME;
/// The key of the icon theme.
const ICON_THEME: &str = sway_things_core::registry::look::ICON_THEME;

thread_local! {
    /// The installed cursor themes, read once.
    pub static CURSOR_THEMES: Vec<CursorTheme> = cursor::themes(&Disk);
    /// The installed GTK themes, read once.
    pub static GTK_THEMES: Vec<Theme> = look::gtk_themes(&Disk);
    /// The installed icon themes, read once.
    pub static ICON_THEMES: Vec<Theme> = look::icon_themes(&Disk);
}

/// `value` as the summary shows it.
pub fn value_text(setting: &Setting, value: &Value) -> String {
    if let (Some(unit), Value::Integer(_) | Value::Decimal(_)) = (setting.unit(), value) {
        // TRANSLATORS: A number and its unit symbol, such as "3 s" or "12 px".
        return trf(
            msg!("{value} {unit}"),
            &[("value", value), ("unit", &tr(unit.symbol()))],
        );
    }
    if let Some(label) = match value {
        Value::Text(text) => label(setting, text),
        _ => None,
    } {
        return label;
    }
    match (setting.kind(), value) {
        (Kind::Bool { .. }, Value::Bool(true)) => tr(msg!("On")).to_owned(),
        (Kind::Bool { .. }, Value::Bool(false)) => tr(msg!("Off")).to_owned(),
        (Kind::Choice { choices, .. }, Value::Choice(id)) => choices
            .iter()
            .find(|choice| choice.id == id)
            .map_or_else(|| id.clone(), |choice| tr(choice.label).to_owned()),
        _ => value.to_string(),
    }
}

/// How a summary shows the text `value` of `setting`: a theme by its title or the label of its
/// choice. `None` for other settings.
fn label(setting: &Setting, value: &str) -> Option<String> {
    cursor_label(setting, value).or_else(|| look_label(setting, value))
}

/// How a summary shows the text `value` of `setting`: a cursor theme by the label of its
/// choice ("Default", or the theme's title). `None` for other settings.
fn cursor_label(setting: &Setting, value: &str) -> Option<String> {
    (setting.key() == CURSOR_THEME).then(|| {
        cursor_theme_choices()
            .into_iter()
            .find(|(name, _)| name == value)
            .map_or_else(|| value.to_owned(), |(_, label)| label)
    })
}

/// Default first, then the installed themes by title. A theme called `default` is what Default
/// loads anyway, so it isn't listed twice.
pub fn cursor_theme_choices() -> Vec<(String, String)> {
    let mut choices = vec![(DEFAULT_THEME.to_owned(), tr(msg!("Default")).to_owned())];
    CURSOR_THEMES.with(|themes| {
        choices.extend(
            themes
                .iter()
                .filter(|theme| theme.name != DEFAULT_THEME)
                .map(|theme| (theme.name.clone(), theme.title.clone())),
        );
    });
    choices
}

/// The choices of a setting the page offers as a drop-down, each a value and its label: the
/// installed GTK themes and icon themes. `None` for other settings.
pub fn theme_choices(setting: &Setting) -> Option<Vec<(String, String)>> {
    let themes = |themes: &Vec<Theme>| {
        themes
            .iter()
            .map(|theme| (theme.name.clone(), theme.title.clone()))
            .collect()
    };
    match setting.key() {
        GTK_THEME => Some(GTK_THEMES.with(themes)),
        ICON_THEME => Some(ICON_THEMES.with(themes)),
        _ => None,
    }
}

/// How a summary shows the text `value` of `setting`: a theme by its title. `None` for other
/// settings.
fn look_label(setting: &Setting, value: &str) -> Option<String> {
    let title = |themes: &Vec<Theme>| {
        themes
            .iter()
            .find(|theme| theme.name == value)
            .map_or_else(|| value.to_owned(), |theme| theme.title.clone())
    };
    match setting.key() {
        GTK_THEME => Some(GTK_THEMES.with(title)),
        ICON_THEME => Some(ICON_THEMES.with(title)),
        _ => None,
    }
}
