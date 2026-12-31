// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What should run in the session, and what it draws with: the night light and swayidle while
//! their switches are on, the server of the on-screen display, the last try to lock the screen,
//! and the themes that are set.

use super::{Checkup, Code, Finding, Severity, place};
use crate::bindings::ours::GROUPS;
use crate::command::Hook;
use crate::generate::Validate;
use crate::i18n::Text;
use crate::msg;
use crate::power::idle::{self, IdleAction, LockError};
use crate::registry::{Value, cursor, look};
use crate::state::State;
use crate::sway_config::Directive;
use crate::{night_light, swayosd};

/// What runs in the session and which themes are installed, read at one moment.
#[derive(Debug, Clone)]
pub struct ServicesLook {
    /// Whether the night light Sway Things started runs.
    pub night_light: bool,
    /// The night light of the user's own that runs.
    pub other_night_light: Option<night_light::Foreign>,
    /// Why the night light can't run as set.
    pub night_light_problem: Option<night_light::Problem>,
    /// Whether the swayidle Sway Things started runs.
    pub idle: bool,
    /// The process of a swayidle of the user's own that runs.
    pub other_idle: Option<u32>,
    /// Whether swayidle is installed and has something to do: a step is on, and the computer isn't
    /// kept awake.
    pub idle_wanted: bool,
    /// Whether the server of the on-screen display runs, or what starts it.
    pub osd: swayosd::Server,
    /// Why the screen wasn't locked when it last should have been.
    pub not_locked: Option<LockError>,
    /// The themes set that aren't installed, with their settings.
    pub missing_themes: Vec<(&'static str, String)>,
}

impl ServicesLook {
    /// What runs in this session, and the themes `state` sets.
    ///
    /// # Blocking
    ///
    /// Reads `/proc`, the systemd user unit directories and the theme directories.
    pub fn read(
        state: &State,
        status: &crate::include::IncludeStatus,
        generated: &std::path::Path,
    ) -> Self {
        let night = night_light::Settings::of(state);
        let idle = idle::Settings::of(state);
        Self {
            night_light: night_light::running().is_some(),
            other_night_light: night_light::foreign(),
            night_light_problem: night_light::problem(&night),
            idle: idle::running(),
            other_idle: idle::foreign().map(|found| found.pid),
            idle_wanted: idle::has_swayidle()
                && idle::plan(&idle, idle::has_swaylock()).is_some()
                && !idle::awake::is_on(),
            osd: swayosd::server(status, generated),
            not_locked: idle::last_failure(),
            missing_themes: missing_themes(state),
        }
    }
}

/// The themes `state` sets that aren't installed. The names that every program knows without a
/// directory are left out.
///
/// # Blocking
///
/// Lists the theme directories.
fn missing_themes(state: &State) -> Vec<(&'static str, String)> {
    type Installed = fn() -> Vec<String>;
    let gtk: Installed = || {
        crate::look::gtk_themes_on_disk()
            .into_iter()
            .map(|theme| theme.name)
            .chain(crate::look::BUILTIN_GTK_THEMES.map(str::to_owned))
            .collect()
    };
    let icons: Installed = || {
        crate::look::icon_themes_on_disk()
            .into_iter()
            .map(|theme| theme.name)
            .collect()
    };
    let cursors: Installed = || {
        crate::cursor::themes_on_disk()
            .into_iter()
            .map(|theme| theme.name)
            .chain([cursor::DEFAULT_THEME.to_owned()])
            .collect()
    };
    [
        (cursor::THEME, cursors),
        (look::ICON_THEME, icons),
        (look::GTK_THEME, gtk),
        (look::GTK_THEME_LIGHT, gtk),
        (look::GTK_THEME_DARK, gtk),
    ]
    .into_iter()
    .filter_map(|(key, installed)| {
        let name = match state.get(key, None)? {
            Value::Text(name) if !name.is_empty() => name,
            _ => return None,
        };
        (!installed().contains(name)).then(|| (key, name.clone()))
    })
    .collect()
}

impl<V: Validate> Checkup<'_, V> {
    /// The findings about what should run in the session. A program that isn't installed has a
    /// finding of its own ([`Checkup::helpers`]).
    pub(super) fn services(&self, look: &ServicesLook, findings: &mut Vec<Finding>) {
        self.night_light(look, findings);
        self.idle(look, findings);
        self.osd(&look.osd, findings);
        if let Some(error) = &look.not_locked {
            findings.push(
                Finding::new(
                    Code::ScreenNotLocked,
                    Severity::Problem,
                    Text::new(msg!(
                        "The screen wasn't locked when it last should have been: {error}."
                    ))
                    .text("error", error.text()),
                )
                .with_hint(msg!("This command tries it again:"))
                .with_command(IdleAction::Lock.line()),
            );
        }
        for (key, theme) in &look.missing_themes {
            findings.push(
                Finding::new(
                    Code::ThemeMissing,
                    Severity::Warning,
                    Text::new(msg!(
                        "{key} is {theme}, but no theme of that name is installed."
                    ))
                    .arg("key", *key)
                    .text("theme", Text::data(theme.clone())),
                )
                .with_hint(msg!("Install the theme or choose another one."))
                .for_setting(key, None),
            );
        }
    }

    fn night_light(&self, look: &ServicesLook, findings: &mut Vec<Finding>) {
        let key = night_light::ENABLED;
        if !night_light::Settings::of(self.state).on || look.night_light {
            return;
        }
        if let Some(line) = night_light::own_lines(self.status.config()).first() {
            findings.push(starts_itself(Code::NightLightNotRunning, key, line));
        } else if let Some(other) = &look.other_night_light {
            findings.push(
                Finding::new(
                    Code::NightLightNotRunning,
                    Severity::Warning,
                    Text::new(msg!(
                        "{key} is on, but a {program} Sway Things didn't start runs already."
                    ))
                    .arg("key", key)
                    .arg("program", &other.program),
                )
                .with_hint(msg!("End it to use this one, or turn the setting off."))
                .for_setting(key, None),
            );
        } else if let Some(problem) = &look.night_light_problem {
            // A missing program is a finding of its own.
            if *problem == night_light::Problem::NoTool {
                return;
            }
            findings.push(
                Finding::new(
                    Code::NightLightNotRunning,
                    Severity::Problem,
                    Text::new(msg!("The night light is on, but can't run: {problem}."))
                        .text("problem", problem.text()),
                )
                .for_setting(key, None),
            );
        } else {
            findings.push(
                Finding::new(
                    Code::NightLightNotRunning,
                    Severity::Warning,
                    msg!("The night light is on, but it doesn't run."),
                )
                .with_hint(msg!("This command starts it:"))
                .with_command(Hook::NightLight.command_line(&[]))
                .for_setting(key, None),
            );
        }
    }

    fn idle(&self, look: &ServicesLook, findings: &mut Vec<Finding>) {
        let key = idle::ENABLED;
        if !idle::Settings::of(self.state).on || look.idle {
            return;
        }
        if let Some(line) = idle::own_lines(self.status.config()).first() {
            findings.push(starts_itself(Code::IdleNotRunning, key, line));
        } else if look.other_idle.is_some() {
            findings.push(
                Finding::new(
                    Code::IdleNotRunning,
                    Severity::Warning,
                    Text::new(msg!(
                        "{key} is on, but a swayidle Sway Things didn't start runs already."
                    ))
                    .arg("key", key),
                )
                .with_hint(msg!("End it to use this one, or turn the setting off."))
                .for_setting(key, None),
            );
        } else if look.idle_wanted {
            findings.push(
                Finding::new(
                    Code::IdleNotRunning,
                    Severity::Problem,
                    msg!(
                        "swayidle doesn't run, so the screen isn't locked and nothing turns off \
                         by itself."
                    ),
                )
                .with_hint(msg!("This command starts it:"))
                .with_command(Hook::Idle.command_line(&[]))
                .for_setting(key, None),
            );
        }
    }

    /// Keys that show an on-screen display do nothing without its server.
    fn osd(&self, server: &swayosd::Server, findings: &mut Vec<Finding>) {
        let on = GROUPS.into_iter().find(|group| {
            group.osd_on(self.state) && self.state.get(group.key, None) == Some(&Value::Bool(true))
        });
        let Some(group) = on.filter(|_| *server != swayosd::Server::Runs) else {
            return;
        };
        let finding = Finding::new(
            Code::OsdNotRunning,
            Severity::Problem,
            Text::new(msg!(
                "{key} is on, but {program} doesn't run, so these keys do nothing."
            ))
            .arg("key", group.osd)
            .arg("program", swayosd::SERVER),
        )
        .for_setting(group.osd, None);
        findings.push(match server {
            swayosd::Server::Missing => finding
                .with_hint(msg!("Add this line to your sway config:"))
                .with_line(format!("exec {}", swayosd::SERVER)),
            _ => finding.with_hint(msg!("It starts with your next login.")),
        });
    }
}

/// The finding `code` that `line` of the user's config starts what `key` would.
fn starts_itself(code: Code, key: &'static str, line: &Directive) -> Finding {
    Finding::new(
        code,
        Severity::Warning,
        Text::new(msg!(
            "{key} is on, but your config starts a program for it itself at {place}, so Sway \
             Things starts none."
        ))
        .arg("key", key)
        .arg("place", place(&line.file, line.line)),
    )
    .with_hint(msg!("Remove that line, or turn the setting off."))
    .at(&line.file, line.line)
    .for_setting(key, None)
}

#[cfg(test)]
mod tests;
