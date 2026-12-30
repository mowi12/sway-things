// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The participants that write whole files or parts of them beyond the registry's lines: the
//! bindings, the autostart entries, the bar, and the wallpaper's start line.

use super::{Change, Context, FollowUp, Line, Participant, Source};
use crate::command::Target;
use crate::registry::{ConfigFile, Page, Setting, Value};
use crate::state::State;
use crate::sway_config::bindings::Origin;
use crate::sway_outputs::Displays as SetUpBy;

/// The bindings of the Keyboard Shortcuts page in `50-bindings.conf`
/// ([`crate::bindings::ours::file_lines`]), then its gestures. An item that can't be written becomes a comment.
pub(super) struct Bindings;

impl Participant for Bindings {
    fn binds(&self, key: &str) -> bool {
        crate::registry::shortcuts::KEYS.contains(&key)
            || crate::capture::shortcuts::KEYS.contains(&key)
            || crate::apps::launchers::KEYS.contains(&key)
            || key == crate::registry::workspaces::NAME
            || crate::outputs::keys::KEYS.contains(&key)
    }

    fn lines(&self, ctx: &Context<'_>) -> Vec<(ConfigFile, Line)> {
        let items = crate::bindings::ours::items(ctx.state);
        crate::bindings::ours::file_lines(ctx.state)
            .into_iter()
            .map(|file_line| {
                // An item that can't be written is named, so the comment and `doctor` say which.
                let item = match file_line.origin {
                    Origin::Item(index) => items.get(index),
                    _ => None,
                };
                let source = Source::of(vec![crate::bindings::ours::key(&file_line)]);
                let text = file_line
                    .command()
                    .map_err(|error| match item {
                        Some(item) => format!("{item}: {}", error.text().english()),
                        None => error.text().english(),
                    })
                    .and_then(|command| {
                        command
                            .render(Target::Config)
                            .map_err(|error| error.to_string())
                    });
                let line = match text {
                    Ok(text) => Line::plain(text, source),
                    Err(reason) => Line::comment(reason, source),
                };
                (ConfigFile::Bindings, line)
            })
            .chain(gesture_lines(ctx.state))
            .collect()
    }
}

/// The gesture lines of `50-bindings.conf`, after the keys' ([`crate::bindings::gestures`]).
fn gesture_lines(state: &State) -> Vec<(ConfigFile, Line)> {
    use crate::bindings::gestures::{self, GESTURES};
    let items = gestures::items(state);
    gestures::file_lines(state)
        .into_iter()
        .map(|file_line| {
            let item = match file_line.origin {
                Origin::Item(index) => items.get(index),
                _ => None,
            };
            let source = Source::of(vec![GESTURES]);
            let text = file_line
                .command()
                .map_err(|error| match item {
                    Some(item) => format!("{item}: {}", error.text().english()),
                    None => error.text().english(),
                })
                .and_then(|command| {
                    command
                        .render(Target::Config)
                        .map_err(|error| error.to_string())
                });
            let line = match text {
                Ok(text) => Line::plain(text, source),
                Err(reason) => Line::comment(reason, source),
            };
            (ConfigFile::Bindings, line)
        })
        .collect()
}

/// The runner of the XDG autostart entries and the entries of the Apps & Autostart page in
/// `70-autostart.conf` ([`crate::apps::autostart::file_lines`]). An item that can't be written
/// becomes a comment.
pub(super) struct Autostart;

impl Participant for Autostart {
    fn lines(&self, ctx: &Context<'_>) -> Vec<(ConfigFile, Line)> {
        crate::apps::autostart::file_lines(ctx.state)
            .into_iter()
            .map(|file_line| {
                let source = Source::of(vec![file_line.key]);
                (ConfigFile::Autostart, Line::of(file_line.command, source))
            })
            .collect()
    }
}

/// The end of `20-output.conf`, after the settings of the outputs: with kanshi, what starts and
/// serves it, and the display guard. First of the participants, so these lines come right after
/// the outputs' own.
pub(super) struct Displays;

impl Participant for Displays {
    fn lines(&self, ctx: &Context<'_>) -> Vec<(ConfigFile, Line)> {
        output_tail(ctx.state, ctx.displays)
            .into_iter()
            .map(|line| (ConfigFile::Output, line))
            .collect()
    }
}

/// The lines at the end of `20-output.conf`, after the settings of the outputs: with kanshi, what
/// starts and serves it, and the display guard.
fn output_tail(state: &State, displays: SetUpBy) -> Vec<Line> {
    let mut lines = Vec::new();
    let for_displays = state
        .entries()
        .iter()
        .any(|entry| entry.setting.sets_up_display());
    if displays.is_kanshi() && for_displays {
        lines.push(Line::plain(
            "# kanshi sets up the displays from ~/.config/kanshi/sway-things.conf.",
            Source::none(),
        ));
    }
    if displays == (SetUpBy::Kanshi { start: true })
        && let Ok(text) = crate::command::SwayCmd::new("exec")
            .keyword("kanshi")
            .render(Target::Config)
    {
        lines.push(Line::plain(text, Source::none()));
    }
    // The picture of another display doesn't take the focus when it starts.
    if displays.is_kanshi()
        && let Ok(text) = crate::outputs::mirror::no_focus_command().render(Target::Config)
    {
        lines.push(Line::plain(text, Source::none()));
    }
    // With kanshi, the hook also has kanshi apply its profile again and places the
    // workspaces after every reload, whatever is stored.
    let guard = display_guard(state).or_else(|| {
        displays.is_kanshi().then(|| {
            crate::outputs::guard_command()
                .render(Target::Config)
                .ok()
                .map(|text| Line::plain(text, Source::none()))
        })?
    });
    lines.extend(guard);
    lines
}

/// While Sway Things stores anything for an output, the line that runs `sway-things hook
/// displays` whenever sway starts or reloads: it switches an output on if none is on, so an
/// output that stays off never leaves the user without a display (a laptop's panel, switched off
/// at the dock, when sway starts without the dock), even where a line of the user's switches off
/// what is stored as on; and while kanshi runs, it has kanshi apply its profile again over the
/// lines sway just read.
fn display_guard(state: &State) -> Option<Line> {
    let entries = state.entries();
    let first = entries
        .iter()
        .find(|entry| entry.setting.sets_up_display())?;
    let text = crate::outputs::guard_command()
        .render(Target::Config)
        .ok()?;
    Some(Line::plain(
        text,
        Source {
            keys: vec![first.setting.key()],
            device: first.device.map(ToOwned::to_owned),
        },
    ))
}

/// `75-bar.conf`: with waybar, the hook that starts it with our config unless something else
/// starts it, the user's bars it takes over and the keys that show it; with swaybar, its
/// `bar sway-things …` lines.
pub(super) struct Bar;

impl Participant for Bar {
    /// swaybar has no font that means sway's own: one taken away applies when sway reloads.
    fn waits_for_reload(
        &self,
        setting: &Setting,
        state: &State,
        now: Option<&Value>,
        before: Option<&Value>,
    ) -> bool {
        use crate::bar::Backend;
        let empty = |value: Option<&Value>| {
            value.is_none_or(|value| matches!(value, Value::Text(text) if text.is_empty()))
        };
        setting.key() == crate::registry::bar::FONT
            && Backend::of(state) == Backend::Swaybar
            && empty(now)
            && !empty(before)
    }

    fn lines(&self, ctx: &Context<'_>) -> Vec<(ConfigFile, Line)> {
        use crate::bar::{Backend, swaybar};
        use crate::registry::bar as keys;
        let state = ctx.state;
        let lines = match Backend::of(state) {
            Backend::None => Vec::new(),
            Backend::Waybar => {
                let mut lines = vec![Line::rendered(
                    &crate::command::hook(crate::command::Hook::Waybar),
                    Source::of(vec![keys::BACKEND]),
                )];
                // The bar config waybar follows while a key is held comes first: a line that names a
                // bar leaves it the current one, and sway runs a line for an ID it doesn't know on
                // the current bar instead of making one. After the lines below, that would be the
                // user's bar, and its program would be `true`.
                if let Some(key) = crate::bar::hold_key(state) {
                    for command in crate::command::bar::waybar_hold(key) {
                        let source = Source::of(vec![keys::VISIBILITY, keys::MODIFIER]);
                        lines.push(match command.render(Target::Config) {
                            Ok(text) => Line::plain(text, source),
                            Err(error) => {
                                Line::comment_on(keys::VISIBILITY, error.to_string(), source)
                            }
                        });
                    }
                }
                // The user's bars it takes over: the first runs our waybar, the others nothing.
                let taken = match state.get(keys::TAKE_OVER, None) {
                    Some(crate::registry::Value::List(ids)) => ids.clone(),
                    _ => Vec::new(),
                };
                for (at, id) in taken.iter().enumerate() {
                    let command = if at == 0 {
                        crate::command::bar::take_over(id)
                    } else {
                        crate::command::bar::silence(id)
                    };
                    let source = Source::of(vec![keys::BACKEND, keys::TAKE_OVER]);
                    let rendered = command
                        .map_err(|error| error.to_string())
                        .and_then(|command| {
                            command
                                .render(Target::Config)
                                .map_err(|error| error.to_string())
                        });
                    lines.push(match rendered {
                        Ok(text) => Line::plain(text, source),
                        Err(error) => Line::comment_on(keys::TAKE_OVER, error, source),
                    });
                }
                lines
            }
            Backend::Swaybar => swaybar::lines(state, None)
                .into_iter()
                .map(|line| match line {
                    swaybar::Line::Command(key, command) => {
                        Line::rendered(&command, Source::of(vec![key]))
                    }
                    swaybar::Line::Skipped(key, reason) => {
                        Line::comment(reason, Source::of(vec![key]))
                    }
                })
                .collect(),
        };
        lines
            .into_iter()
            .map(|line| (ConfigFile::Bar, line))
            .collect()
    }
}

/// The line at the end of `20-output.conf` that starts the collections' wallpapers: one for every
/// output with a collection, naming none ([`crate::wallpaper::start_command`]).
pub(super) struct Wallpaper;

impl Participant for Wallpaper {
    fn prepares_for(&self, setting: &Setting) -> bool {
        setting.page() == Page::Wallpaper
    }

    /// After a change of a wallpaper or collection setting, the collections' timers start again,
    /// so they follow it.
    fn follow_ups(&self, change: &Change<'_>) -> Vec<FollowUp> {
        let registry = change.state.registry();
        let touched = change.keys.iter().any(|key| {
            registry
                .get(key)
                .is_some_and(|setting| self.prepares_for(setting))
        });
        if !touched {
            return Vec::new();
        }
        vec![FollowUp::RescheduleWallpaper {
            timers: crate::wallpaper::timers(change.state),
        }]
    }

    fn prepare(&self, state: &State) {
        #[allow(
            clippy::let_underscore_must_use,
            reason = "a link that can't be made leaves the color in place of the picture, and the doctor checks the link"
        )]
        let _ = crate::wallpaper::prepare(state);
    }

    fn lines(&self, ctx: &Context<'_>) -> Vec<(ConfigFile, Line)> {
        let Some(first) = crate::wallpaper::shown(ctx.state).into_iter().next() else {
            return Vec::new();
        };
        let Ok(text) = crate::wallpaper::start_command().render(Target::Config) else {
            return Vec::new();
        };
        let source = Source {
            keys: vec![crate::wallpaper::COLLECTION],
            device: first.output,
        };
        vec![(ConfigFile::Output, Line::plain(text, source))]
    }
}
