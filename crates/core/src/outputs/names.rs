// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The names of the workspaces: what `workspace.name` gives a workspace number, and how the name
//! sticks.
//!
//! sway's name of a named workspace is `<number>:<name>` (`1:web`), the number first: sway reads
//! the number of `1:web` as 1, so `workspace number 1` reaches it and the bars sort by it. A name
//! sticks only through the commands that create the workspace: `workspace number 1` creates a
//! plain `1` when no workspace 1 is open, and sway looks no name up by number. So Sway Things binds
//! sway's default keys of each named workspace itself ([`file_lines`]): `$mod+1` to `workspace
//! number "1:web"` and `$mod+Shift+1` to `move container to workspace number "1:web"`, which reach
//! any open workspace 1 and create `1:web` otherwise, with `--no-warn` like the terminal's keys.
//! Workspaces that are open get their name with `rename` ([`renames`]), at once and by the hook at
//! every start and reload of sway. Other keys of the user's that reach a named workspace by its
//! number open it without the name: [`unnamed_keys`] finds them.

use std::collections::BTreeMap;

use crate::command::{SwayCmd, SwayText, Target, TextError};
use crate::ipc::types::Workspace;
use crate::registry::Value;
use crate::state::State;
use crate::sway_config::bindings::keys::{self, Modifiers};
use crate::sway_config::bindings::{BindCommand, DEFAULT_MODE, FileLine, Flags, Line, Origin};

pub use crate::registry::workspaces::{MAX_COUNT, MAX_NAME, NAME, check_name};

/// The highest number with a key of sway's default config: `$mod+0` is workspace 10.
pub const KEYED: u32 = 10;

/// The names stored in `state`, by workspace number, from 1 to [`MAX_COUNT`]; empty ones left
/// out.
pub fn names(state: &State) -> BTreeMap<u32, String> {
    (1..=u32::try_from(MAX_COUNT).unwrap_or(20))
        .filter_map(|number| match state.get(NAME, Some(&number.to_string())) {
            Some(Value::Text(name)) if !name.is_empty() => Some((number, name.clone())),
            _ => None,
        })
        .collect()
}

/// How many workspaces the Workspaces page offers names for: 1 to 10, the keys of sway's default
/// config, or as many as a placement rule places when that is more; 20 while the keys for
/// workspaces 11 to 20 are on ([`super::keys`]).
pub fn offered(state: &State) -> u32 {
    if super::keys::is_on(state, super::keys::MORE_KEYS) {
        return super::keys::MORE;
    }
    let placed = if super::workspaces::Rule::of(state).places() {
        u32::try_from(super::workspaces::count(state)).unwrap_or(KEYED)
    } else {
        0
    };
    placed.max(KEYED)
}

/// The icon `name` starts with ([`with_icon`]), if it does.
pub fn icon_of(name: &str) -> Option<&str> {
    let first = name.split_whitespace().next()?;
    (!first.chars().any(char::is_alphanumeric)).then_some(first)
}

/// `name` without the icon it starts with.
pub fn without_icon(name: &str) -> String {
    let rest = icon_of(name).and_then(|icon| name.trim_start().strip_prefix(icon));
    rest.unwrap_or(name).trim().to_owned()
}

/// `name` with `icon` in front, as the emoji button gives it: in place of the first word if
/// that is an icon already (no letter or digit in it), else before the name with a space.
pub fn with_icon(name: &str, icon: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        return icon.to_owned();
    }
    let (first, rest) = name.split_once(' ').unwrap_or((name, ""));
    if first.chars().any(char::is_alphanumeric) {
        return format!("{icon} {name}");
    }
    if rest.is_empty() {
        icon.to_owned()
    } else {
        format!("{icon} {}", rest.trim_start())
    }
}

/// sway's name of workspace `number` with the name `name`: `1:web`, or `1` without one.
pub fn full_name(number: u32, name: &str) -> String {
    if name.is_empty() {
        number.to_string()
    } else {
        format!("{number}:{name}")
    }
}

/// The number a workspace's name starts with, as sway reads it: 1 for `1:web` and `1`, `None`
/// for `web`.
pub fn number_of(name: &str) -> Option<u32> {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The number and the name of a sway name `<number>:<name>` (`1:web`); `None` for one without a
/// name after the number and its colon.
pub fn split(full: &str) -> Option<(u32, &str)> {
    let number = number_of(full)?;
    let rest = full.get(number_digits(full)..)?.strip_prefix(':')?;
    (!rest.is_empty()).then_some((number, rest))
}

/// How many bytes the number at the start of `name` takes.
fn number_digits(name: &str) -> usize {
    name.chars().take_while(char::is_ascii_digit).count()
}

/// The key of workspace `number` in sway's default config: `1` to `9`, and `0` for 10.
fn key_of(number: u32) -> Option<u32> {
    match number {
        1..=9 => Some(number),
        KEYED => Some(0),
        _ => None,
    }
}

/// The bindings of the named workspaces with a default key, as lines of `50-bindings.conf`:
/// `$mod+N` to go there and `$mod+Shift+N` to move the window there, each by the full name.
pub fn file_lines(state: &State) -> Vec<FileLine> {
    let modifier =
        crate::registry::shortcuts::modifier(state.get(crate::registry::shortcuts::MODIFIER, None));
    names(state)
        .into_iter()
        .filter_map(|(number, name)| Some((key_of(number)?, full_name(number, &name))))
        .flat_map(|(key, full)| {
            [
                (format!("$mod+{key}"), go_to(&full)),
                (format!("$mod+Shift+{key}"), move_to(&full)),
            ]
        })
        .filter_map(|(keys_text, command)| {
            let command = command.ok()?;
            let line = line(&keys_text, &command, modifier)?;
            Some(FileLine {
                origin: Origin::Fixed(NAME),
                line: Ok(line),
                no_warn: true,
            })
        })
        .collect()
}

/// `workspace number "<full>"`.
pub(super) fn go_to(full: &str) -> Result<String, TextError> {
    SwayCmd::new("workspace")
        .keyword("number")
        .text(SwayText::new(full)?)
        .render(Target::Config)
        .map_err(|_| TextError::Empty)
}

/// `move container to workspace number "<full>"`.
pub(super) fn move_to(full: &str) -> Result<String, TextError> {
    SwayCmd::new("move")
        .keyword("container")
        .keyword("to")
        .keyword("workspace")
        .keyword("number")
        .text(SwayText::new(full)?)
        .render(Target::Config)
        .map_err(|_| TextError::Empty)
}

/// The binding of `keys_text` (with `$mod`) to `command`.
pub(super) fn line(keys_text: &str, command: &str, modifier: Modifiers) -> Option<Line> {
    let resolved = keys::with_mod(keys_text, modifier);
    let combo = keys::parse(&resolved, false, false).ok()?;
    let command = BindCommand::new(command).ok()?;
    Some(Line {
        mode: DEFAULT_MODE.to_owned(),
        unbind: false,
        code: false,
        flags: Flags::default(),
        input: None,
        keys: resolved,
        combo,
        command: Some(command.as_str().to_owned()),
    })
}

/// The commands that give the open workspaces of `open` the names of `names`, and the plain number
/// back to those that had a name of `before` that is gone: `rename workspace "1" to "1:web"`. A
/// workspace whose name is right, or with a name of the user's own (one `before` didn't give it),
/// is left alone. sway refuses a name another open workspace has; the caller sends them at best.
///
/// # Errors
///
/// [`TextError`] if a name can't be put into a command.
pub fn renames(
    names: &BTreeMap<u32, String>,
    before: &BTreeMap<u32, String>,
    open: &[Workspace],
) -> Result<Vec<SwayCmd>, TextError> {
    let mut commands = Vec::new();
    for workspace in open {
        let Some(number) = number_of(&workspace.name) else {
            continue;
        };
        let wanted = if let Some(name) = names.get(&number) {
            full_name(number, name)
        } else {
            // Only a name Sway Things gave goes again: the user's own stay.
            let ours = before
                .get(&number)
                .is_some_and(|name| full_name(number, name) == workspace.name);
            if !ours {
                continue;
            }
            number.to_string()
        };
        if wanted != workspace.name {
            commands.push(rename(&workspace.name, &wanted)?);
        }
    }
    Ok(commands)
}

/// `rename workspace "<from>" to "<to>"`.
fn rename(from: &str, to: &str) -> Result<SwayCmd, TextError> {
    Ok(SwayCmd::new("rename")
        .keyword("workspace")
        .text(SwayText::new(from)?)
        .keyword("to")
        .text(SwayText::new(to)?))
}

/// The note of the names Sway Things gave the open workspaces, in `$XDG_RUNTIME_DIR`: a name
/// that is gone goes again only from a workspace that has it from Sway Things.
const NOTE: &str = "sway-things-workspace-names";

/// Gives the open workspaces the names stored in `state`, and the plain number back to those
/// whose name from Sway Things is gone ([`renames`]); for the hook and a change of a name. A
/// rename sway refuses (another workspace has the name) is skipped. Returns how many were sent.
///
/// # Errors
///
/// The IPC errors of asking sway for the workspaces, and of a connection that broke.
pub(crate) async fn name_open(
    client: &mut crate::ipc::Client,
    state: &State,
) -> Result<usize, crate::ipc::IpcError> {
    name_open_with(client, &names(state)).await
}

/// [`name_open`] with the names `names`.
///
/// # Errors
///
/// As [`name_open`].
pub(crate) async fn name_open_with(
    client: &mut crate::ipc::Client,
    names: &BTreeMap<u32, String>,
) -> Result<usize, crate::ipc::IpcError> {
    name_open_noted(client, names, note_path().as_deref()).await
}

/// [`name_open_with`] with the note at `path`.
async fn name_open_noted(
    client: &mut crate::ipc::Client,
    names: &BTreeMap<u32, String>,
    path: Option<&std::path::Path>,
) -> Result<usize, crate::ipc::IpcError> {
    let session = client.socket().display().to_string();
    let before = path
        .map(|path| noted_in(path, &session))
        .unwrap_or_default();
    if names.is_empty() && before.is_empty() {
        return Ok(0);
    }
    let open = client.workspaces().await?;
    let Ok(commands) = renames(names, &before, &open) else {
        return Ok(0);
    };
    for result in client.run_all(&commands).await {
        match result {
            Ok(()) | Err(crate::ipc::IpcError::CommandFailed { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    if let Some(path) = path {
        note_in(path, &session, names);
    }
    Ok(commands.len())
}

/// [`noted`] from the note at `path`: the session on the first line, then a full name a line.
fn noted_in(path: &std::path::Path, session: &str) -> BTreeMap<u32, String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let mut lines = text.lines();
    if lines.next() != Some(session) {
        return BTreeMap::new();
    }
    lines
        .filter_map(split)
        .map(|(number, name)| (number, name.to_owned()))
        .collect()
}

/// Notes `names` as given in `session` at `path`, or removes the note for none.
fn note_in(path: &std::path::Path, session: &str, names: &BTreeMap<u32, String>) {
    let noted = if names.is_empty() {
        std::fs::remove_file(path)
    } else {
        let mut text = format!("{session}\n");
        for (number, name) in names {
            text.push_str(&full_name(*number, name));
            text.push('\n');
        }
        std::fs::write(path, text)
    };
    #[allow(
        clippy::let_underscore_must_use,
        reason = "without the note, a name that is gone stays on its open workspace until it closes, as after a new login"
    )]
    let _ = noted;
}

/// Where the note is: in `$XDG_RUNTIME_DIR`, which a new login empties.
fn note_path() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(|dir| std::path::PathBuf::from(dir).join(NOTE))
}

/// The names the user's own config gives workspaces through its bindings, by number: the target
/// of a `workspace [number] 1:web` or `move … to workspace [number] 1:web` binding (`commands`, as
/// sway runs them, its variables replaced). The first one of a number counts.
pub fn in_config<'a>(commands: impl IntoIterator<Item = &'a str>) -> BTreeMap<u32, String> {
    let mut found = BTreeMap::new();
    for command in commands {
        if let Some((number, name)) = target(command).as_deref().and_then(split) {
            found.entry(number).or_insert_with(|| name.to_owned());
        }
    }
    found
}

/// The workspace a binding's command goes to or moves a window to, by the name or number it
/// gives (`1:web`, `1`), without quotes; `None` for another command (`workspace next`, `exec …`).
pub fn target(command: &str) -> Option<String> {
    let parts = BindCommand::new(command).ok()?.parts();
    let [words] = parts.as_slice() else {
        return None;
    };
    let words: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| !word.eq_ignore_ascii_case("--no-auto-back-and-forth"))
        .collect();
    let lower: Vec<String> = words.iter().map(|word| word.to_ascii_lowercase()).collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    let mut start = match lower.as_slice() {
        ["workspace", ..] => 1,
        ["move", "container" | "window", "to", "workspace", ..] => 4,
        ["move", "to", "workspace", ..] => 3,
        _ => return None,
    };
    if lower.get(start) == Some(&"number") {
        start += 1;
    }
    let rest = words.get(start..)?;
    if rest.is_empty() || lower.get(start).is_some_and(|word| is_special(word)) {
        return None;
    }
    Some(rest.join(" "))
}

/// The words of `workspace` that aren't a workspace's name.
fn is_special(word: &str) -> bool {
    matches!(
        word,
        "next"
            | "prev"
            | "next_on_output"
            | "prev_on_output"
            | "back_and_forth"
            | "current"
            | "output"
    )
}

/// The keys of the user's bindings `bound` (their keys as written, and the command as sway runs
/// it) that reach a workspace of `names` by its number but don't give it its name: they open a
/// plain `1` while workspace 1 isn't open, beside `1:web` once it is. Each with the number.
pub fn unnamed_keys<'a>(
    names: &BTreeMap<u32, String>,
    bound: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<(String, u32)> {
    bound
        .into_iter()
        .filter_map(|(keys, command)| {
            let target = target(command)?;
            let number = number_of(&target)?;
            let name = names.get(&number)?;
            (target != full_name(number, name)).then(|| (keys.to_owned(), number))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(pairs: &[(u32, &str)]) -> BTreeMap<u32, String> {
        pairs
            .iter()
            .map(|(number, name)| (*number, (*name).to_owned()))
            .collect()
    }

    fn open(names: &[&str]) -> Vec<Workspace> {
        let items: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(id, name)| {
                format!(
                    r#"{{"id": {id}, "num": 1, "name": "{name}", "layout": "splith",
                        "visible": false, "focused": false, "urgent": false,
                        "representation": "", "orientation": "horizontal", "output": "eDP-1",
                        "rect": {{"x": 0, "y": 0, "width": 0, "height": 0}}}}"#
                )
            })
            .collect();
        serde_json::from_str(&format!("[{}]", items.join(","))).unwrap()
    }

    fn rendered(commands: &[SwayCmd]) -> Vec<String> {
        commands
            .iter()
            .map(|command| command.render(Target::Ipc).unwrap())
            .collect()
    }

    /// The state of a settings file with `text`.
    fn state(dir: &tempfile::TempDir, text: &str) -> State {
        std::fs::write(dir.path().join("settings.toml"), text).unwrap();
        State::load(
            crate::registry::Registry::builtin(),
            crate::paths::Paths::new(dir.path(), dir.path(), "host").unwrap(),
        )
    }

    #[test]
    fn the_stored_names_leave_out_the_empty_ones() {
        let dir = tempfile::tempdir().unwrap();
        let state = state(
            &dir,
            "[workspace.1]\nname = \"web\"\n[workspace.2]\nname = \"\"\n[workspace.20]\nname = \"last\"\n",
        );
        assert_eq!(names(&state), named(&[(1, "web"), (20, "last")]));
    }

    #[test]
    fn names_are_offered_for_the_keyed_workspaces_or_as_many_as_are_placed() {
        let dir = tempfile::tempdir().unwrap();
        let offered_with = |text: &str| offered(&state(&dir, text));
        assert_eq!(offered_with(""), KEYED);
        // sway places them: the count doesn't matter.
        assert_eq!(offered_with("[workspaces]\ncount = 14\n"), KEYED);
        assert_eq!(
            offered_with("[workspaces]\nplacement = \"round_robin\"\ncount = 14\n"),
            14
        );
        assert_eq!(
            offered_with("[workspaces]\nplacement = \"blocks\"\ncount = 4\n"),
            KEYED
        );
        assert_eq!(
            offered_with("[workspaces]\nmore_keys = true\ncount = 4\n"),
            20
        );
    }

    #[test]
    fn a_name_comes_after_the_number_and_a_colon() {
        assert_eq!(full_name(1, "web"), "1:web");
        assert_eq!(full_name(3, ""), "3");
        assert_eq!(number_of("12:mail"), Some(12));
        assert_eq!(number_of("1"), Some(1));
        assert_eq!(number_of("web"), None);
        assert_eq!(split("1:\u{1f310} web"), Some((1, "\u{1f310} web")));
        assert_eq!(split("1"), None);
        assert_eq!(split("1:"), None);
        assert_eq!(split("1 web"), None);
        assert_eq!(split("web:1"), None);
    }

    #[test]
    fn an_icon_goes_in_front_or_takes_the_place_of_the_one_there() {
        assert_eq!(with_icon("", "\u{1f310}"), "\u{1f310}");
        assert_eq!(with_icon("web", "\u{1f310}"), "\u{1f310} web");
        assert_eq!(with_icon("\u{1f4e7} web", "\u{1f310}"), "\u{1f310} web");
        assert_eq!(with_icon("\u{1f4e7}", "\u{1f310}"), "\u{1f310}");
        assert_eq!(with_icon("2 code", "\u{1f310}"), "\u{1f310} 2 code");
    }

    #[test]
    fn an_icon_is_found_and_taken_away() {
        assert_eq!(icon_of("\u{1f310} web"), Some("\u{1f310}"));
        assert_eq!(icon_of("web"), None);
        assert_eq!(icon_of(""), None);
        assert_eq!(without_icon("\u{1f310} web"), "web");
        assert_eq!(without_icon("\u{1f310}"), "");
        assert_eq!(without_icon("web mail"), "web mail");
    }

    #[test]
    fn open_workspaces_get_their_names_and_lose_only_ours() {
        let names = named(&[(1, "web"), (2, "code")]);
        let before = named(&[(3, "chat"), (4, "old")]);
        let sent = rendered(
            &renames(
                &names,
                &before,
                &open(&["1", "2:code", "3:chat", "4:mine", "music"]),
            )
            .unwrap(),
        );
        assert_eq!(
            sent,
            [
                r#"rename workspace "1" to "1:web""#,
                r#"rename workspace "3:chat" to "3""#,
            ]
        );
    }

    #[test]
    fn the_note_keeps_the_names_of_its_session_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NOTE);
        note_in(&path, "/run/sway-1.sock", &named(&[(1, "web"), (3, "a:b")]));
        assert_eq!(
            noted_in(&path, "/run/sway-1.sock"),
            named(&[(1, "web"), (3, "a:b")])
        );
        assert!(noted_in(&path, "/run/sway-2.sock").is_empty());
        note_in(&path, "/run/sway-1.sock", &BTreeMap::new());
        assert!(!path.exists());
    }

    #[test]
    fn the_open_workspaces_are_renamed_and_a_name_that_went_goes_from_them() {
        use crate::ipc::stand_in::{FakeSway, SWAY_1_10, message};
        use crate::ipc::wire;
        let sway = FakeSway::with_version(SWAY_1_10, |kind, _| match kind {
            wire::GET_WORKSPACES => {
                let names = ["1", "2:code", "3"];
                let open: Vec<String> = names
                    .iter()
                    .enumerate()
                    .map(|(id, name)| {
                        format!(
                            r#"{{"id": {id}, "num": 1, "name": "{name}", "layout": "splith",
                                "visible": false, "focused": false, "urgent": false,
                                "representation": "", "orientation": "horizontal",
                                "output": "eDP-1",
                                "rect": {{"x": 0, "y": 0, "width": 0, "height": 0}}}}"#
                        )
                    })
                    .collect();
                message(kind, &format!("[{}]", open.join(",")))
            }
            _ => message(kind, r#"[{"success": true}]"#),
        });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NOTE);
        let mut client = sway.connect();
        // Nothing named, nothing noted: sway isn't even asked.
        let sent = async_io::block_on(name_open_noted(&mut client, &BTreeMap::new(), Some(&path)));
        assert_eq!(sent.unwrap(), 0);
        assert_eq!(sway.requests(), []);

        let names = named(&[(1, "web"), (2, "code")]);
        let sent = async_io::block_on(name_open_noted(&mut client, &names, Some(&path)));
        assert_eq!(sent.unwrap(), 1);
        assert_eq!(sway.commands(), [r#"rename workspace "1" to "1:web""#]);
        let session = sway.socket().display().to_string();
        assert_eq!(noted_in(&path, &session), names);

        // 2's name went: the workspace that has it from Sway Things is a plain 2 again.
        let sent = async_io::block_on(name_open_noted(
            &mut client,
            &named(&[(1, "web")]),
            Some(&path),
        ));
        assert_eq!(sent.unwrap(), 2);
        assert_eq!(
            sway.commands()[1..],
            [
                r#"rename workspace "1" to "1:web""#,
                r#"rename workspace "2:code" to "2""#,
            ]
        );
    }

    #[test]
    fn the_names_in_the_users_config_come_from_their_keys() {
        let found = in_config([
            "workspace number 1:web",
            "move container to workspace number 1:other",
            "workspace \"2: code\"",
            "workspace --no-auto-back-and-forth number 5:x",
            "workspace number 3",
            "workspace next",
            "exec foot",
            "move to workspace 4:x",
        ]);
        assert_eq!(
            found,
            named(&[(1, "web"), (2, " code"), (4, "x"), (5, "x")])
        );
    }

    #[test]
    fn keys_that_reach_a_named_workspace_without_its_name_are_found() {
        let names = named(&[(1, "web")]);
        let found = unnamed_keys(
            &names,
            [
                ("$mod+1", "workspace number 1"),
                ("$mod+F1", "workspace 1"),
                ("$mod+Shift+1", "move container to workspace number 1:web"),
                ("$mod+2", "workspace number 2"),
                ("$mod+n", "workspace next"),
            ],
        );
        assert_eq!(found, [("$mod+1".to_owned(), 1), ("$mod+F1".to_owned(), 1)]);
    }
}
