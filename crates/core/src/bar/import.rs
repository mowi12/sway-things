// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Import as starting point": the user's own waybar config read into the settings and the
//! module definitions. Nothing is written here and nothing is run.
//!
//! The config is found as waybar finds it without `-c` (`config`, then `config.jsonc`, in
//! `$WAYBAR_CONFIG_DIR`, `$XDG_CONFIG_HOME/waybar`, `~/.config/waybar`, `~/waybar`; the
//! system's default config isn't the user's), and read as waybar reads it: JSON with comments, and `include`s merged so
//! that the first definition of a key wins, objects merged key by key (`Config::mergeConfig` in
//! waybar 0.16). A config with several bars gives its first one, on every display
//! rather than only on its own. Include paths are expanded like
//! `wordexp` without a shell, relative to the including file, then in waybar's directories; one
//! that needs a shell is left out and noted.
//!
//! What has a setting becomes its value; every module definition (all objects, also unused
//! ones) and every other option of the bar are kept as they are, so nothing is lost. The
//! stylesheet next to the config is offered as the user's own, imported after ours.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json};

use super::jsonc;
use super::modules::Modules;
use super::vertical::Side;
use crate::i18n::Text;
use crate::msg;
use crate::registry::{Registry, Value, bar as keys};
use crate::sway_config::{Disk, Files};

/// waybar's directories of the user, as `Config::CONFIG_DIRS` (0.16) has them, after
/// `$WAYBAR_CONFIG_DIR`. The system's (`/etc/xdg/waybar`) holds waybar's default config, which
/// is the default bar here anyway, so it is no config of the user's to import.
const DIRS: &[&str] = &[
    "$XDG_CONFIG_HOME/waybar",
    "$HOME/.config/waybar",
    "$HOME/waybar",
];

/// Options of the bar that an import can't keep: modes of the user's own, and what a signal does
/// that Sway Things sends for a reload.
const NOT_KEPT: [&str; 2] = ["modes", "on-sigusr2"];

/// The most files read, so includes can't make the work grow without end. Every level of
/// includes reads a file, so this also limits how deep they go.
const MAX_FILES: usize = 64;
/// The most bytes read from all files together.
const MAX_TOTAL: usize = 16 * 1024 * 1024;

/// The user's waybar files, as waybar finds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The config.
    pub config: PathBuf,
    /// The stylesheet next to it, if there is one.
    pub style: Option<PathBuf>,
}

/// The directories waybar looks in, with the variables of `files` replaced; those whose
/// variable isn't set are left out.
fn dirs(files: &dyn Files) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = files.env("WAYBAR_CONFIG_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    let home = files.env("HOME").filter(|home| home.starts_with('/'));
    let config_home = files
        .env("XDG_CONFIG_HOME")
        .filter(|dir| dir.starts_with('/'))
        .or_else(|| home.as_ref().map(|home| format!("{home}/.config")));
    for dir in DIRS {
        let expanded = if let Some(rest) = dir.strip_prefix("$XDG_CONFIG_HOME") {
            config_home.as_ref().map(|base| format!("{base}{rest}"))
        } else if let Some(rest) = dir.strip_prefix("$HOME") {
            home.as_ref().map(|base| format!("{base}{rest}"))
        } else {
            Some((*dir).to_owned())
        };
        if let Some(dir) = expanded {
            let dir = PathBuf::from(dir);
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

/// [`find`] on disk.
///
/// # Blocking
///
/// Looks through the directories waybar finds its config in.
pub fn find_on_disk(ours: &Path) -> Option<Found> {
    find(&Disk, ours)
}

/// [`read`] from disk.
///
/// # Blocking
///
/// Reads the waybar config and its stylesheet.
///
/// # Errors
///
/// Those of [`read`].
pub fn read_on_disk(found: &Found) -> Result<Imported, ImportError> {
    read(found, &Disk)
}

/// The user's waybar config and stylesheet, as waybar without `-c` finds them, leaving out
/// `ours` (the directory Sway Things writes to). `None` if there is none.
pub fn find(files: &dyn Files, ours: &Path) -> Option<Found> {
    for dir in dirs(files) {
        if dir.starts_with(ours) {
            continue;
        }
        for name in ["config", "config.jsonc"] {
            let config = dir.join(name);
            if files.is_file(&config).unwrap_or(false) {
                let style = dir.join("style.css");
                let style = files.is_file(&style).unwrap_or(false).then_some(style);
                return Some(Found { config, style });
            }
        }
    }
    None
}

/// What an import gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// The values of the bar settings, each checked against its setting.
    pub values: Vec<(&'static str, Value)>,
    /// The module definitions and the options of the bar without settings.
    pub modules: Modules,
    /// The files read, the config first.
    pub read: Vec<PathBuf>,
    /// What couldn't be taken over as it is.
    pub notes: Vec<Text>,
}

/// Why the config can't be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// It can't be read.
    Io(PathBuf, String),
    /// It isn't a config waybar can read.
    Broken(PathBuf, Text),
}

impl ImportError {
    /// What is wrong, to show.
    pub fn text(&self) -> Text {
        match self {
            Self::Io(path, error) => Text::new(msg!("Can't read {path}: {error}"))
                .text("path", Text::data(path.display().to_string()))
                .text("error", Text::data(error.clone())),
            Self::Broken(path, reason) => Text::new(msg!("Can't read {path}: {reason}"))
                .text("path", Text::data(path.display().to_string()))
                .text("reason", reason.clone()),
        }
    }
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text().english())
    }
}

impl std::error::Error for ImportError {}

/// Reads the config at `found`, with its includes, into the settings and module definitions.
/// The stylesheet, if found, becomes the user's own stylesheet with no look of ours under it.
///
/// # Errors
///
/// [`ImportError`] if the config itself can't be read or isn't JSON with comments. Includes
/// that can't be read are noted instead.
pub fn read(found: &Found, files: &dyn Files) -> Result<Imported, ImportError> {
    let mut reader = Reader {
        files,
        read: Vec::new(),
        notes: Vec::new(),
        total: 0,
    };
    let bar = reader.load(&found.config, 0)?;
    let mut imported = settings(bar, &mut reader.notes);
    if let Some(style) = &found.style
        && let Some(text) = style.to_str()
    {
        imported
            .values
            .push((keys::EXTRA_CSS, Value::Text(text.to_owned())));
        imported
            .values
            .push((keys::THEME, Value::Choice("plain".to_owned())));
        imported
            .values
            .push((keys::EXTRA_CSS_ON, Value::Bool(true)));
    }
    imported.read = reader.read;
    imported.notes.append(&mut reader.notes);
    // Every value is one its setting takes.
    let registry = Registry::builtin();
    let mut notes = Vec::new();
    imported.values.retain(|(key, value)| {
        let Some(setting) = registry.get(key) else {
            return false;
        };
        let fits = setting.check(value).is_ok();
        if !fits {
            notes.push(unfit(setting.title(), &value.to_string()));
        }
        fits
    });
    imported.notes.append(&mut notes);
    Ok(imported)
}

/// Says that `option` has a `value` it can't have here.
fn unfit(option: impl Into<Text>, value: &str) -> Text {
    Text::new(msg!(
        "{option} can't be {value} here, so it has its default"
    ))
    .text("option", option)
    .text("value", Text::data(value.to_owned()))
}

/// Whether a value of an option can be taken over.
type Fits<'a> = &'a dyn Fn(&Json) -> bool;

/// The options of the bar with a setting whose value waybar takes in another form, or not at all.
fn unfit_options(bar: &Map<String, Json>, across: &str) -> Vec<Text> {
    let number = |value: &Json| value.as_i64().is_some_and(|number| number >= 0);
    let margin = |value: &Json| match value {
        Json::String(text) => {
            let words = text.split_whitespace();
            let numbers = words.clone().all(|word| word.parse::<u32>().is_ok());
            numbers && (1..=4).contains(&words.count())
        }
        other => number(other),
    };
    let names = |value: &Json| match value {
        Json::Array(names) => names.iter().all(Json::is_string),
        other => other.is_string(),
    };
    let sides = ["margin-top", "margin-right", "margin-bottom", "margin-left"];
    let mut checks: Vec<(&str, Fits)> = vec![
        ("position", &Json::is_string),
        ("layer", &Json::is_string),
        (across, &number),
        ("exclusive", &Json::is_boolean),
        ("spacing", &number),
        ("margin", &margin),
        ("output", &names),
    ];
    checks.extend(sides.map(|side| (side, &number as Fits)));
    checks
        .into_iter()
        .filter_map(|(option, fits)| {
            let value = bar.get(option).filter(|value| !fits(value))?;
            Some(unfit(Text::data(option.to_owned()), &value.to_string()))
        })
        .collect()
}

/// What else of `bar` an import leaves out: items whose names can't be used, and options that
/// can't be kept.
fn left_out(bar: &Map<String, Json>) -> Vec<Text> {
    let mut names: Vec<String> = Vec::new();
    let mut take = |name: String| {
        if !names.contains(&name) {
            names.push(name);
        }
    };
    let lists = ["modules-left", "modules-center", "modules-right"]
        .iter()
        .filter_map(|list| bar.get(*list));
    let members = bar
        .iter()
        .filter(|(name, _)| super::groups::is_group(name))
        .filter_map(|(_, group)| group.get("modules"));
    for item in lists.chain(members).filter_map(Json::as_array).flatten() {
        match item.as_str() {
            Some(name) if super::is_module_name(name) => {}
            Some(name) => take(name.to_owned()),
            None => take(item.to_string()),
        }
    }
    for (name, _) in bar.iter().filter(|(_, value)| value.is_object()) {
        if !super::is_module_name(name) {
            take(name.clone());
        }
    }
    let mut notes = Vec::new();
    if !names.is_empty() {
        notes.push(
            Text::new(msg!(
                "The items {items} are left out, because an item can't have such a name here"
            ))
            .text("items", Text::data(names.join(", "))),
        );
    }
    let options: Vec<&str> = NOT_KEPT
        .into_iter()
        .filter(|option| bar.contains_key(*option))
        .collect();
    if !options.is_empty() {
        notes.push(
            Text::new(msg!("The options {options} of the bar can't be kept here"))
                .text("options", Text::data(options.join(", "))),
        );
    }
    notes
}

struct Reader<'a> {
    files: &'a dyn Files,
    read: Vec<PathBuf>,
    notes: Vec<Text>,
    /// The bytes read so far.
    total: usize,
}

impl Reader<'_> {
    /// The first bar of the file at `path` with its includes merged in.
    fn load(&mut self, path: &Path, depth: usize) -> Result<Map<String, Json>, ImportError> {
        let bytes = self
            .files
            .read_bounded(path, jsonc::MAX_SIZE)
            .map_err(|error| ImportError::Io(path.to_owned(), error.to_string()))?;
        self.total += bytes.len();
        if self.total > MAX_TOTAL {
            return Err(ImportError::Broken(
                path.to_owned(),
                msg!("the files read are larger than 16 MiB together").into(),
            ));
        }
        self.read.push(path.to_owned());
        let text = String::from_utf8_lossy(&bytes);
        let value = jsonc::parse(&text)
            .map_err(|error| ImportError::Broken(path.to_owned(), error.text()))?;
        let mut bar = match value {
            Json::Object(bar) => bar,
            Json::Array(bars) => {
                let count = bars.len();
                let mut first = bars
                    .into_iter()
                    .find_map(|bar| match bar {
                        Json::Object(bar) => Some(bar),
                        _ => None,
                    })
                    .unwrap_or_default();
                if count > 1 && depth == 0 {
                    // It would leave the displays of the others without a bar.
                    first.remove("output");
                    self.notes.push(
                        Text::new(msg!(
                            "The config has {count} bars. The first one is taken over and shows \
                             on every display."
                        ))
                        .arg("count", count),
                    );
                }
                first
            }
            _ => {
                return Err(ImportError::Broken(
                    path.to_owned(),
                    msg!("expected an object").into(),
                ));
            }
        };
        self.includes(&mut bar, path, depth);
        Ok(bar)
    }

    /// Merges the files `bar` includes into it, the first definition of a key winning.
    fn includes(&mut self, bar: &mut Map<String, Json>, path: &Path, depth: usize) {
        let names: Vec<String> = match bar.get("include") {
            Some(Json::String(name)) => vec![name.clone()],
            Some(Json::Array(names)) => names
                .iter()
                .filter_map(Json::as_str)
                .map(ToOwned::to_owned)
                .collect(),
            _ => Vec::new(),
        };
        let directory = path.parent().unwrap_or(Path::new("/"));
        for name in names {
            for include in self.resolve(&name, directory) {
                // Each file counts, also those of one pattern.
                if self.read.len() >= MAX_FILES {
                    self.notes.push(
                        Text::new(msg!(
                            "More than 64 files are included, so {file} isn't read"
                        ))
                        .text("file", Text::data(include.display().to_string())),
                    );
                    continue;
                }
                match self.load(&include, depth + 1) {
                    Ok(mut other) => merge(bar, &mut other),
                    Err(error) => self.notes.push(error.text()),
                }
            }
        }
    }

    /// The files an include of `name` stands for: expanded as `wordexp` does without a shell,
    /// relative to `directory`, else in waybar's directories.
    fn resolve(&mut self, name: &str, directory: &Path) -> Vec<PathBuf> {
        let existing = |paths: Vec<PathBuf>| -> Vec<PathBuf> {
            paths
                .into_iter()
                .filter(|path| self.files.is_file(path).unwrap_or(false))
                .collect()
        };
        let Ok(paths) = crate::sway_config::expand(name, directory, self.files) else {
            self.notes.push(
                Text::new(msg!(
                    "The include {name} needs a shell to be found, so it isn't read"
                ))
                .text("name", Text::data(name.to_owned())),
            );
            return Vec::new();
        };
        let found = existing(paths);
        if !found.is_empty() {
            return found;
        }
        for dir in dirs(self.files) {
            if let Ok(paths) = crate::sway_config::expand(name, &dir, self.files) {
                let found = existing(paths);
                if !found.is_empty() {
                    return found;
                }
            }
        }
        self.notes.push(
            Text::new(msg!("The include {name} wasn't found"))
                .text("name", Text::data(name.to_owned())),
        );
        Vec::new()
    }
}

/// Merges `other` into `bar` as waybar does: objects key by key, otherwise the value already
/// there wins.
fn merge(bar: &mut Map<String, Json>, other: &mut Map<String, Json>) {
    for (key, value) in std::mem::take(other) {
        match (bar.get_mut(&key), value) {
            (Some(Json::Object(mine)), Json::Object(mut theirs)) => merge(mine, &mut theirs),
            (Some(_), _) => {}
            (None, value) => {
                bar.insert(key, value);
            }
        }
    }
}

/// The settings and modules of a bar's config.
fn settings(mut bar: Map<String, Json>, notes: &mut Vec<Text>) -> Imported {
    let mut values: Vec<(&'static str, Value)> = Vec::new();
    let text = |value: Option<&Json>| value.and_then(Json::as_str).map(ToOwned::to_owned);
    let choice = |value: Option<String>, default: &str| {
        Value::Choice(value.unwrap_or_else(|| default.to_owned()))
    };
    values.push((keys::POSITION, choice(text(bar.get("position")), "top")));
    values.push((keys::LAYER, choice(text(bar.get("layer")), "bottom")));
    let side = bar
        .get("position")
        .and_then(Json::as_str)
        .and_then(Side::named);
    // Without one, waybar fits the bar to its modules.
    let across = if side.is_some() { "width" } else { "height" };
    let height = bar.get(across).and_then(Json::as_u64).unwrap_or(0);
    values.push((
        keys::HEIGHT,
        Value::Integer(i64::try_from(height).unwrap_or(0)),
    ));
    values.push((
        keys::EXCLUSIVE,
        Value::Bool(bar.get("exclusive").and_then(Json::as_bool).unwrap_or(true)),
    ));
    values.push((
        keys::SPACING,
        Value::Integer(bar.get("spacing").and_then(Json::as_i64).unwrap_or(0)),
    ));
    let margins = margins(&bar);
    for (key, margin) in [
        keys::MARGIN_TOP,
        keys::MARGIN_RIGHT,
        keys::MARGIN_BOTTOM,
        keys::MARGIN_LEFT,
    ]
    .into_iter()
    .zip(margins)
    {
        values.push((key, Value::Integer(margin)));
    }
    values.push((keys::OUTPUTS, Value::List(outputs(&bar, notes))));
    notes.extend(unfit_options(&bar, across));
    notes.extend(left_out(&bar));
    for (key, name) in [
        (keys::MODULES_LEFT, "modules-left"),
        (keys::MODULES_CENTER, "modules-center"),
        (keys::MODULES_RIGHT, "modules-right"),
    ] {
        let list: Vec<String> = bar
            .get(name)
            .and_then(Json::as_array)
            .map(|names| {
                names
                    .iter()
                    .filter_map(Json::as_str)
                    .filter(|name| super::is_module_name(name))
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        values.push((key, Value::List(list)));
    }
    let mut modules = Modules::default();
    let mut options = Map::new();
    for (key, value) in std::mem::take(&mut bar) {
        match value {
            Json::Object(_) if NOT_KEPT.contains(&key.as_str()) => {}
            Json::Object(mut definition) if super::is_module_name(&key) => {
                if side.is_some() {
                    super::vertical::keep(&key, &mut definition);
                }
                modules.set(&key, definition);
            }
            other => {
                options.insert(key, other);
            }
        }
    }
    modules.set_bar_options(options);
    define_named(&mut modules, &values, side);
    Imported {
        values,
        modules,
        read: Vec::new(),
        notes: Vec::new(),
    }
}

/// The displays the bar names. Those that can't be picked here are noted.
fn outputs(bar: &Map<String, Json>, notes: &mut Vec<Text>) -> Vec<String> {
    let outputs: Vec<String> = match bar.get("output") {
        Some(Json::String(output)) => vec![output.clone()],
        Some(Json::Array(outputs)) => outputs
            .iter()
            .filter_map(Json::as_str)
            .map(ToOwned::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    let (plain, special): (Vec<String>, Vec<String>) = outputs
        .into_iter()
        .partition(|output| !output.starts_with(['!', '*', '$']));
    if !special.is_empty() {
        notes.push(
            Text::new(msg!(
                "The displays {outputs} can't be picked here. The bar shows on the others named, \
                 or on all."
            ))
            .text("outputs", Text::data(special.join(", "))),
        );
    }
    plain
}

/// Gives an item the config only names an empty definition: it has waybar's built-in defaults.
/// Without a definition it would get the one of waybar's default config, which looks different.
fn define_named(modules: &mut Modules, values: &[(&'static str, Value)], side: Option<Side>) {
    let lists: Vec<Vec<String>> = values
        .iter()
        .filter(|(key, _)| {
            [
                keys::MODULES_LEFT,
                keys::MODULES_CENTER,
                keys::MODULES_RIGHT,
            ]
            .contains(key)
        })
        .filter_map(|(_, value)| match value {
            Value::List(list) => Some(list.clone()),
            _ => None,
        })
        .collect();
    for name in modules.shown(&lists) {
        if !modules.is_stored(&name) {
            let mut definition = Map::new();
            if side.is_some() {
                super::vertical::keep(&name, &mut definition);
            }
            modules.set(&name, definition);
        }
    }
}

/// The margins of a bar, top, right, bottom, left, as waybar reads them: `margin-*` numbers if
/// any is given, else `margin` as a number or as one to four numbers in a string.
fn margins(bar: &Map<String, Json>) -> [i64; 4] {
    let sides = ["margin-top", "margin-right", "margin-bottom", "margin-left"];
    if sides
        .iter()
        .any(|side| bar.get(*side).is_some_and(Json::is_i64))
    {
        return sides.map(|side| bar.get(side).and_then(Json::as_i64).unwrap_or(0).max(0));
    }
    match bar.get("margin") {
        Some(Json::Number(number)) => [number.as_i64().unwrap_or(0).max(0); 4],
        Some(Json::String(text)) => {
            let numbers: Vec<i64> = text
                .split_whitespace()
                .map(|word| word.parse::<i64>().unwrap_or(0).max(0))
                .collect();
            match numbers[..] {
                [all] => [all; 4],
                [vertical, horizontal] => [vertical, horizontal, vertical, horizontal],
                [top, horizontal, bottom] => [top, horizontal, bottom, horizontal],
                [top, right, bottom, left] => [top, right, bottom, left],
                _ => [0; 4],
            }
        }
        _ => [0; 4],
    }
}

/// The item of the user's own waybar config that shows the workspaces by their number only: its
/// format, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumbersOnly {
    /// The format, e.g. `{index}`.
    pub format: String,
    /// The file that sets it: the one of the files read whose `sway/workspaces` has a `format`,
    /// else the config.
    pub file: PathBuf,
    /// The line of the format in `file`, from 1, if it was found.
    pub line: Option<usize>,
}

/// Whether the `sway/workspaces` item of the user's own waybar config at `found` hides the
/// names of the workspaces: its format has neither `{name}` nor `{value}` (nor `{icon}`, whose
/// icons may stand for names). Without a format waybar shows the whole name. `None` also when
/// the config can't be read.
pub fn numbers_only(found: &Found, files: &dyn Files) -> Option<NumbersOnly> {
    let imported = read(found, files).ok()?;
    let definition = imported.modules.definition("sway/workspaces")?;
    let format = definition.get("format")?.as_str()?.to_owned();
    if ["{name}", "{value}", "{icon}"]
        .iter()
        .any(|shown| format.contains(shown))
    {
        return None;
    }
    let place = imported.read.iter().find_map(|path| {
        let bytes = files.read_bounded(path, jsonc::MAX_SIZE).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        let mut lines = text.lines().enumerate();
        lines.find(|(_, line)| line.contains("\"sway/workspaces\""))?;
        let (index, _) = lines
            .take_while(|(_, line)| !line.trim_start().starts_with('}'))
            .find(|(_, line)| line.trim_start().starts_with("\"format\""))?;
        Some((path.clone(), index + 1))
    });
    let (file, line) = match place {
        Some((file, line)) => (file, Some(line)),
        None => (found.config.clone(), None),
    };
    Some(NumbersOnly { format, file, line })
}

/// [`numbers_only`] on disk, for the user's config outside `ours`.
///
/// # Blocking
///
/// Looks for and reads the waybar config.
pub fn numbers_only_on_disk(ours: &Path) -> Option<NumbersOnly> {
    numbers_only(&find_on_disk(ours)?, &Disk)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sway_config::MemoryFiles;
    use serde_json::json;

    const RICH: &str = include_str!("fixtures/rich.jsonc");
    const EXTRA: &str = include_str!("fixtures/extra.jsonc");

    fn files() -> MemoryFiles {
        MemoryFiles::new()
            .var("HOME", "/home/u")
            .file("/home/u/.config/waybar/config.jsonc", RICH)
            .file("/home/u/.config/waybar/extra.jsonc", EXTRA)
            .file("/home/u/.config/waybar/style.css", "#clock { color: red; }")
    }

    fn value(imported: &Imported, key: &str) -> Value {
        imported
            .values
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, value)| value.clone())
            .unwrap()
    }

    #[test]
    fn the_user_s_config_is_found_but_not_ours() {
        let files = files();
        let found = find(&files, Path::new("/home/u/.config/sway-things/waybar")).unwrap();
        assert_eq!(
            found.config,
            Path::new("/home/u/.config/waybar/config.jsonc")
        );
        assert_eq!(
            found.style.as_deref(),
            Some(Path::new("/home/u/.config/waybar/style.css"))
        );
        assert_eq!(find(&files, Path::new("/home/u/.config/waybar")), None);
    }

    #[test]
    fn a_rich_config_loses_nothing() {
        let files = files();
        let found = find(&files, Path::new("/nowhere")).unwrap();
        let imported = read(&found, &files).unwrap();
        assert_eq!(imported.read.len(), 2, "the include was read");
        assert_eq!(value(&imported, keys::LAYER), Value::Choice("top".into()));
        assert_eq!(value(&imported, keys::HEIGHT), Value::Integer(30));
        assert_eq!(value(&imported, keys::MARGIN_TOP), Value::Integer(6));
        assert_eq!(value(&imported, keys::MARGIN_BOTTOM), Value::Integer(0));
        assert_eq!(value(&imported, keys::MARGIN_LEFT), Value::Integer(8));
        assert_eq!(
            value(&imported, keys::MODULES_CENTER),
            Value::List(vec!["group/time".into(), "mpris".into()])
        );
        assert_eq!(value(&imported, keys::THEME), Value::Choice("plain".into()));
        let modules = &imported.modules;
        // Nested groups with drawers, instances, images, privacy, calendar actions and custom
        // modules come over unchanged.
        let time = modules.definition("group/time").unwrap();
        assert_eq!(
            time["modules"],
            json!(["group/clock-drawer", "custom/pomodoro"])
        );
        let drawer = modules.definition("group/clock-drawer").unwrap();
        assert_eq!(drawer["drawer"]["transition-left-to-right"], json!(false));
        let date = modules.definition("clock#date").unwrap();
        assert_eq!(date["actions"]["on-scroll-up"], json!("shift_up"));
        assert_eq!(
            date["calendar"]["format"]["today"],
            json!("<b><u>{}</u></b>")
        );
        let privacy = modules.definition("privacy").unwrap();
        assert_eq!(privacy["modules"][0]["type"], json!("screenshare"));
        assert_eq!(
            modules.definition("image#expand").unwrap()["interval"],
            json!(86400)
        );
        let pomodoro = modules.definition("custom/pomodoro").unwrap();
        assert_eq!(pomodoro["on-click-middle"], json!("~/bin/timer skip"));
        assert_eq!(pomodoro["return-type"], json!("json"));
        // A module defined only in the include, and the include's value of a key the config
        // sets itself loses.
        assert_eq!(
            modules.definition("custom/from-include").unwrap()["exec"],
            json!("echo hi")
        );
        assert_eq!(modules.definition("clock").unwrap()["interval"], json!(1));
        assert_eq!(
            modules.definition("clock").unwrap()["tooltip"],
            json!(false)
        );
        // Unused definitions and options of the bar without settings stay.
        assert!(modules.definition("custom/unused").is_some());
        assert_eq!(modules.bar_options()["fixed-center"], json!(false));
        assert!(modules.bar_options().get("include").is_none());
        // Every module the bar shows has its definition, so the config waybar gets has them all.
        let lists: Vec<Vec<String>> = [
            keys::MODULES_LEFT,
            keys::MODULES_CENTER,
            keys::MODULES_RIGHT,
        ]
        .iter()
        .map(|key| match value(&imported, key) {
            Value::List(list) => list,
            _ => Vec::new(),
        })
        .collect();
        for name in modules.shown(&lists) {
            assert!(modules.is_stored(&name), "{name}");
        }
        assert_eq!(imported.notes, []);
    }

    #[test]
    fn what_an_import_changes_is_noted() {
        let imported = |config: &str| {
            let path = "/home/u/.config/waybar/config";
            let files = MemoryFiles::new().var("HOME", "/home/u").file(path, config);
            read(&find(&files, Path::new("/nowhere")).unwrap(), &files).unwrap()
        };
        // Only named: as waybar shows it on its own, not as its default config does.
        let named = imported(
            r#"{"modules-left": ["network", "group/a"], "group/a": {"modules": ["cpu"]}}"#,
        );
        assert_eq!(named.modules.definition("network"), Some(Map::new()));
        assert_eq!(named.modules.definition("cpu"), Some(Map::new()));
        assert_eq!(named.notes, []);

        for (config, said) in [
            (r#"{"layer": "sky"}"#, "sky"),
            (r#"{"height": "30"}"#, "height"),
            (r#"{"exclusive": "yes"}"#, "exclusive"),
            (r#"{"margin": "1 -2"}"#, "margin"),
            (r#"{"margin-left": -4}"#, "margin-left"),
            (r#"{"modules-left": ["my clock"]}"#, "my clock"),
            (
                r#"{"modules-left": ["group/a"], "group/a": {"modules": ["cpu", "a b"]}}"#,
                "a b",
            ),
            (r#"{"modes": {"dim": {"layer": "bottom"}}}"#, "modes"),
            (r#"{"on-sigusr2": "hide"}"#, "on-sigusr2"),
        ] {
            let notes: Vec<String> = imported(config).notes.iter().map(Text::english).collect();
            assert_eq!(notes.len(), 1, "{config}: {notes:?}");
            assert!(notes[0].contains(said), "{config}: {notes:?}");
        }
        assert!(!imported(r#"{"modes": {}}"#).modules.is_stored("modes"));
    }

    #[test]
    fn margins_are_read_as_css_reads_them() {
        let margins = |bar: serde_json::Value| margins(bar.as_object().unwrap());
        assert_eq!(margins(json!({"margin": 5})), [5; 4]);
        assert_eq!(margins(json!({"margin": "5"})), [5; 4]);
        assert_eq!(margins(json!({"margin": "1 2"})), [1, 2, 1, 2]);
        assert_eq!(margins(json!({"margin": "1 2 3"})), [1, 2, 3, 2]);
        assert_eq!(margins(json!({"margin": "1 2 3 4"})), [1, 2, 3, 4]);
        assert_eq!(margins(json!({"margin": "1 2 3 4 5"})), [0; 4]);
        assert_eq!(
            margins(json!({"margin": "9", "margin-left": 4})),
            [0, 0, 0, 4]
        );
    }

    #[test]
    fn several_bars_give_the_first_and_includes_that_need_a_shell_are_noted() {
        let files = MemoryFiles::new().var("HOME", "/home/u").file(
            "/home/u/.config/waybar/config",
            r#"[{"position": "bottom", "output": "DP-1", "include": "$(evil)", "margin": "1 2"},
                    {"position": "top", "output": "DP-2"}]"#,
        );
        let found = find(&files, Path::new("/nowhere")).unwrap();
        let imported = read(&found, &files).unwrap();
        assert_eq!(
            value(&imported, keys::POSITION),
            Value::Choice("bottom".into())
        );
        assert_eq!(value(&imported, keys::MARGIN_RIGHT), Value::Integer(2));
        assert_eq!(value(&imported, keys::MARGIN_BOTTOM), Value::Integer(1));
        assert_eq!(imported.notes.len(), 2, "{:?}", imported.notes);
        // The one bar shows on every display, not only on that of the first.
        assert_eq!(value(&imported, keys::OUTPUTS), Value::List(Vec::new()));
        assert!(
            !imported
                .values
                .iter()
                .any(|(key, _)| *key == keys::EXTRA_CSS)
        );
    }

    #[test]
    fn a_vertical_bar_is_imported_with_its_width_and_its_items_as_they_are() {
        let files = MemoryFiles::new().var("HOME", "/home/u").file(
            "/home/u/.config/waybar/config",
            r#"{"position": "left", "width": 44, "height": 900, "modules-left": ["cpu", "group/a"],
                "cpu": {"format": "C {usage}%"}, "group/a": {"modules": []}}"#,
        );
        let found = find(&files, Path::new("/nowhere")).unwrap();
        let imported = read(&found, &files).unwrap();
        assert_eq!(value(&imported, keys::HEIGHT), Value::Integer(44));
        let lists = [vec!["cpu".to_owned(), "group/a".to_owned()]];
        let fitted = super::super::vertical::fitted(&imported.modules, &lists, Side::Left);
        assert_eq!(fitted, imported.modules);
        assert_eq!(
            fitted.definition("cpu").unwrap()["format"],
            json!("C {usage}%")
        );
    }

    #[test]
    fn a_format_without_the_name_is_found_where_an_include_sets_it() {
        let config = |format: &str| {
            MemoryFiles::new()
                .var("HOME", "/home/u")
                .file(
                    "/home/u/.config/waybar/config.jsonc",
                    r#"{"include": ["modules.jsonc"], "modules-left": ["sway/workspaces"]}"#,
                )
                .file(
                    "/home/u/.config/waybar/modules.jsonc",
                    format!(
                        "{{\n    \"clock\": {{\n        \"format\": \"{{:%H}}\"\n    }},\n    \
                         \"sway/workspaces\": {{\n        \"all-outputs\": false,\n        \
                         \"format\": \"{format}\"\n    }}\n}}\n"
                    ),
                )
        };
        let files = config("{index}");
        let found = find(&files, Path::new("/nowhere")).unwrap();
        assert_eq!(
            numbers_only(&found, &files),
            Some(NumbersOnly {
                format: "{index}".to_owned(),
                file: PathBuf::from("/home/u/.config/waybar/modules.jsonc"),
                line: Some(7),
            })
        );
        for shows in ["{name}", "{index} {name}", "{value}", "{icon}"] {
            let files = config(shows);
            let found = find(&files, Path::new("/nowhere")).unwrap();
            assert_eq!(numbers_only(&found, &files), None, "{shows}");
        }
        // Without a format waybar shows the whole name.
        let files = MemoryFiles::new().var("HOME", "/home/u").file(
            "/home/u/.config/waybar/config",
            r#"{"sway/workspaces": {}}"#,
        );
        let found = find(&files, Path::new("/nowhere")).unwrap();
        assert_eq!(numbers_only(&found, &files), None);
    }

    #[test]
    fn files_of_a_pattern_count_one_by_one() {
        let mut files = MemoryFiles::new().var("HOME", "/home/u").file(
            "/home/u/.config/waybar/config",
            r#"{"include": "parts/*.jsonc"}"#,
        );
        for n in 0..100 {
            files = files.file(&format!("/home/u/.config/waybar/parts/{n:03}.jsonc"), "{}");
        }
        let found = find(&files, Path::new("/nowhere")).unwrap();
        let imported = read(&found, &files).unwrap();
        assert_eq!(imported.read.len(), MAX_FILES);
        assert_ne!(imported.notes.len(), 0);
    }

    #[test]
    fn a_broken_config_is_an_error_and_includes_end() {
        let files = MemoryFiles::new()
            .var("HOME", "/home/u")
            .file("/home/u/.config/waybar/config", "{ \"a\": ")
            .file("/home/u/loop.jsonc", r#"{"include": "/home/u/loop.jsonc"}"#);
        let found = find(&files, Path::new("/nowhere")).unwrap();
        assert!(matches!(read(&found, &files), Err(ImportError::Broken(..))));
        let found = Found {
            config: PathBuf::from("/home/u/loop.jsonc"),
            style: None,
        };
        let imported = read(&found, &files).unwrap();
        assert!(imported.read.len() <= MAX_FILES);
    }

    #[test]
    fn an_include_that_isnt_next_to_the_config_is_found_in_waybars_folders() {
        let files = MemoryFiles::new()
            .var("HOME", "/home/u")
            .file(
                "/home/u/bars/config.jsonc",
                r#"{"include": "shared.jsonc"}"#,
            )
            .file("/home/u/.config/waybar/shared.jsonc", r#"{"height": 31}"#);
        let found = Found {
            config: PathBuf::from("/home/u/bars/config.jsonc"),
            style: None,
        };
        let imported = read(&found, &files).unwrap();
        assert_eq!(value(&imported, keys::HEIGHT), Value::Integer(31));
        assert_eq!(imported.notes, Vec::<Text>::new());
    }

    #[test]
    fn a_display_given_alone_is_taken_like_a_list_of_one() {
        for output in [r#""DP-1""#, r#"["DP-1"]"#] {
            let files = MemoryFiles::new().var("HOME", "/home/u").file(
                "/home/u/.config/waybar/config",
                format!("{{\"output\": {output}}}"),
            );
            let found = find(&files, Path::new("/nowhere")).unwrap();
            let imported = read(&found, &files).unwrap();
            assert_eq!(
                value(&imported, keys::OUTPUTS),
                Value::List(vec!["DP-1".to_owned()]),
                "{output}"
            );
        }
    }
}
