// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a swayidle of the user's own does, to show read-only while it runs instead of ours: its
//! events, read from the `exec` line of their sway config that starts it, or from the arguments
//! of the process that runs, and from the swayidle config it reads where neither names one.
//!
//! The words are split like a shell splits them, without expanding anything; a command inside
//! `sh -c '…'` is split again. Every word is the user's, so the page shows it only as plain text.

use std::path::{Path, PathBuf};

use super::{SWAYIDLE, program_of};
use crate::registry::words::split;
use crate::sway_config::Directive;

/// An event of swayidle, with the commands it runs as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// `timeout <seconds> <command> [resume <command>]`.
    Timeout {
        /// The seconds without input.
        seconds: u64,
        /// What runs then.
        command: String,
        /// What runs at the next input.
        resume: Option<String>,
    },
    /// `before-sleep <command>`.
    BeforeSleep(String),
    /// `after-resume <command>`.
    AfterResume(String),
    /// `lock <command>`: logind's lock of the session.
    Lock(String),
    /// `unlock <command>`.
    Unlock(String),
    /// `idlehint <seconds>`.
    IdleHint(u64),
}

/// What a swayidle of the user's does: its events and the config it reads, if any.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    /// The events of its arguments, then of its config.
    pub events: Vec<Event>,
    /// The config file it reads: the one of `-C`, else the first of swayidle's default files
    /// that exists.
    pub config: Option<PathBuf>,
}

/// The events and the `-C` file of swayidle's arguments `args` (without the program).
pub fn parse_args(args: &[String]) -> (Vec<Event>, Option<PathBuf>) {
    let mut events = Vec::new();
    let mut config = None;
    let mut words = args.iter().map(String::as_str).peekable();
    while let Some(word) = words.next() {
        match word {
            "-C" => config = words.next().map(PathBuf::from),
            "timeout" => {
                let (Some(seconds), Some(command)) = (
                    words.next().and_then(|seconds| seconds.parse().ok()),
                    words.next(),
                ) else {
                    break;
                };
                let resume = if words.peek() == Some(&"resume") {
                    words.next();
                    words.next().map(ToOwned::to_owned)
                } else {
                    None
                };
                events.push(Event::Timeout {
                    seconds,
                    command: command.to_owned(),
                    resume,
                });
            }
            "before-sleep" | "after-resume" | "lock" | "unlock" => {
                let Some(command) = words.next().map(ToOwned::to_owned) else {
                    break;
                };
                events.push(match word {
                    "before-sleep" => Event::BeforeSleep(command),
                    "after-resume" => Event::AfterResume(command),
                    "lock" => Event::Lock(command),
                    _ => Event::Unlock(command),
                });
            }
            "idlehint" => {
                if let Some(seconds) = words.next().and_then(|seconds| seconds.parse().ok()) {
                    events.push(Event::IdleHint(seconds));
                }
            }
            // `-w`, `-d`, `-S <seat>`: nothing to show.
            "-S" => {
                words.next();
            }
            _ => {}
        }
    }
    (events, config)
}

/// The events of a swayidle config's text: a line per event, `#` for a comment.
pub fn parse_config(text: &str) -> Vec<Event> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| split(line).ok())
        .flat_map(|words| parse_args(&words).0)
        .collect()
}

/// Whether `word` ends a command of a shell line.
fn ends_command(word: &str) -> bool {
    matches!(word, ";" | "&&" | "||" | "|" | "&")
}

/// The words of a shell command; the script of `sh -c '…'` is split again.
fn shell_words(command: &str) -> Vec<String> {
    let Ok(words) = split(command) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(words.len());
    let mut script = false;
    for word in words {
        if script {
            out.extend(shell_words(&word));
        } else {
            script = word == "-c";
            out.push(word);
        }
    }
    out
}

/// swayidle's arguments in the `exec` line `directive`: the words after the program up to the
/// end of its command.
pub fn line_args(directive: &Directive) -> Vec<String> {
    let words = shell_words(&directive.args.join(" "));
    let Some(start) = words.iter().position(|word| program_of(word) == SWAYIDLE) else {
        return Vec::new();
    };
    let mut args = Vec::new();
    for word in words.iter().skip(start + 1) {
        if ends_command(word) {
            break;
        }
        if let Some(last) = word.strip_suffix(';') {
            args.push(last.to_owned());
            break;
        }
        args.push(word.clone());
    }
    args
}

/// The first of swayidle's default configs in `config_home` (`$XDG_CONFIG_HOME`) and `home`
/// that exists: `swayidle/config`, `~/.swayidle/config`, `/etc/swayidle/config`.
fn default_config(config_home: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    [
        config_home.map(|dir| dir.join("swayidle/config")),
        home.map(|home| home.join(".swayidle/config")),
        Some(PathBuf::from("/etc/swayidle/config")),
    ]
    .into_iter()
    .flatten()
    .find(|path| path.is_file())
}

/// What a swayidle with the arguments `args` does: their events, then those of the config it
/// reads (the one of `-C`, else a default one; `/dev/null` reads nothing).
pub fn plan_of(args: &[String]) -> Plan {
    let (mut events, config) = parse_args(args);
    let config = config.or_else(|| {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| home.as_ref().map(|home| home.join(".config")));
        default_config(config_home.as_deref(), home.as_deref())
    });
    if let Some(text) = config
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
    {
        events.extend(parse_config(&text));
    }
    Plan {
        events,
        config: config.filter(|path| path != Path::new("/dev/null")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sway_config::{MemoryFiles, parse};

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(ToOwned::to_owned).collect()
    }

    #[test]
    fn the_events_of_the_man_page_s_example_are_read() {
        let (events, config) = parse_args(&[
            "-w".into(),
            "timeout".into(),
            "300".into(),
            "swaylock -f -c 000000".into(),
            "timeout".into(),
            "600".into(),
            "swaymsg \"output * power off\"".into(),
            "resume".into(),
            "swaymsg \"output * power on\"".into(),
            "before-sleep".into(),
            "swaylock -f -c 000000".into(),
        ]);
        assert_eq!(config, None);
        assert_eq!(
            events,
            [
                Event::Timeout {
                    seconds: 300,
                    command: "swaylock -f -c 000000".into(),
                    resume: None
                },
                Event::Timeout {
                    seconds: 600,
                    command: "swaymsg \"output * power off\"".into(),
                    resume: Some("swaymsg \"output * power on\"".into())
                },
                Event::BeforeSleep("swaylock -f -c 000000".into()),
            ]
        );
        assert_eq!(
            parse_args(&words("-C /home/me/idle lock x idlehint 60 timeout")),
            (
                vec![Event::Lock("x".into()), Event::IdleHint(60)],
                Some(PathBuf::from("/home/me/idle"))
            )
        );
    }

    #[test]
    fn a_line_of_the_sway_config_gives_swayidle_s_arguments() {
        let files = MemoryFiles::new().file(
            "/c",
            "exec swayidle -w timeout 300 'swaylock -f' before-sleep \"swaylock -f\"\n\
             exec_always sh -c 'pkill swayidle; swayidle -w timeout 60 \"swaymsg exit\"'\n\
             exec swayidle\n",
        );
        let config = parse(Path::new("/c"), &files);
        let lines = super::super::own_lines(&config);
        assert_eq!(
            line_args(lines[0]),
            [
                "-w",
                "timeout",
                "300",
                "swaylock -f",
                "before-sleep",
                "swaylock -f"
            ]
        );
        assert_eq!(line_args(lines[1]), ["-w", "timeout", "60", "swaymsg exit"]);
        assert_eq!(line_args(lines[2]), [] as [String; 0]);
    }

    #[test]
    fn a_config_has_an_event_per_line() {
        assert_eq!(
            parse_config(
                "# lock\ntimeout 300 'swaylock -f'\n\nbefore-sleep 'swaylock -f'\nbogus\n"
            ),
            [
                Event::Timeout {
                    seconds: 300,
                    command: "swaylock -f".into(),
                    resume: None
                },
                Event::BeforeSleep("swaylock -f".into()),
            ]
        );
        let dir = tempfile::tempdir().unwrap();
        let system = Some(PathBuf::from("/etc/swayidle/config")).filter(|path| path.is_file());
        assert_eq!(default_config(Some(dir.path()), None), system);
        std::fs::create_dir(dir.path().join("swayidle")).unwrap();
        std::fs::write(dir.path().join("swayidle/config"), "lock 'swaylock'\n").unwrap();
        assert_eq!(
            default_config(Some(dir.path()), None),
            Some(dir.path().join("swayidle/config"))
        );
    }
}
