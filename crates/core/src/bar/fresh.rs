// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar a user starts with: one calm bar in the look _Simple_ with the workspaces at the
//! start, day, date and time in the center, and at the end what the computer does (volume,
//! network, battery, the tray) and the notifications with the power menu, each a group, so the
//! looks with islands have few of them.
//!
//! It is stored like any other bar when the user sets one up ([`fresh`]). The defaults of the
//! settings stay those of waybar's own bar, so a bar that is set up already, of which only the
//! changes are stored, doesn't change.
//!
//! The icons come before their values, from the part of Font Awesome 4 every icon font has
//! ([`super::icon_fonts`]).

use serde_json::{Map, Value as Json, json};

use super::catalog::{self, Present, Works};
use super::modules::{Modules, default_definition};
use super::style::{in_preview, preset_values};
use super::templates::{self, Template};
use super::{WaybarFiles, kind_of};
use crate::notifications::Daemon;
use crate::registry::{Registry, Value, bar as keys};
use crate::state::State;

/// The look of a new bar, one of [`super::style::PRESETS`].
const LOOK: &str = "simple";
/// The group of what the computer does.
const CONTROLS: &str = "group/controls";
/// The group of the notifications and the power menu.
const SESSION: &str = "group/session";

/// The settings that aren't part of how the bar looks and what it shows: which program shows it,
/// in place of which bars, and swaybar's own command.
const NOT_THE_BAR: &[&str] = &[keys::BACKEND, keys::TAKE_OVER, keys::STATUS_COMMAND];

/// A bar to set up: every setting of the bar ([`settings`]) with its value, `None` for the
/// default, the module definitions, and the templates whose files it needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    /// The settings, each with what is stored for it.
    pub values: Vec<(&'static str, Option<Value>)>,
    /// The module definitions.
    pub modules: Modules,
    /// The templates to install ([`Template::install`]).
    pub templates: Vec<&'static Template>,
}

impl Setup {
    /// A bar with `values` and `modules`; settings `values` doesn't name get their default, so
    /// nothing of an earlier bar is left.
    pub fn of(values: Vec<(&'static str, Value)>, modules: Modules) -> Self {
        let mut values: std::collections::HashMap<_, _> = values.into_iter().collect();
        Self {
            values: settings().map(|key| (key, values.remove(key))).collect(),
            modules,
            templates: Vec::new(),
        }
    }

    /// `state` with this bar set up in memory, for a preview of it.
    pub fn shown_in(&self, state: &State) -> State {
        let mut state = state.clone();
        for (key, value) in &self.values {
            in_preview(match value {
                Some(value) => state.set(key, None, value.clone(), None),
                None => state.reset(key, None).map(|_| ()),
            });
        }
        state
    }

    /// `state` with this bar set up in memory as a small picture shows it: at the top, which it has
    /// room for.
    pub fn on_card(&self, state: &State) -> State {
        let mut state = self.shown_in(state);
        in_preview(state.reset(keys::POSITION, None).map(|_| ()));
        state
    }
}

/// The settings of the bar a [`Setup`] stores: all but the program that shows it, the bars it
/// replaces and swaybar's status command.
pub fn settings() -> impl Iterator<Item = &'static str> {
    Registry::builtin()
        .iter()
        .map(crate::registry::Setting::key)
        .filter(|key| key.starts_with("bar.") && !NOT_THE_BAR.contains(key))
}

/// Whether `state` or `modules` hold a bar: a setting of it was changed, or an item it shows
/// without that. Definitions of other items are left of an earlier bar.
pub fn is_set_up(state: &State, modules: Option<&Modules>) -> bool {
    let shows = |name: &str| {
        [keys::MODULES_LEFT, keys::MODULES_CENTER, keys::MODULES_RIGHT]
            .into_iter()
            .filter_map(|key| Registry::builtin().get(key))
            .any(|setting| {
                matches!(setting.default_value(), Value::List(items) if items.iter().any(|item| item == name))
            })
    };
    settings().any(|key| state.get(key, None).is_some())
        || modules.is_some_and(|modules| modules.stored().any(shows))
}

/// A new bar for this computer: without the items `present` says can't work here, with the bell
/// for the notification `daemon` in use, if it is one of them. `modules` are the definitions
/// now: the items of its own replace those of the same name, the others stay to be used again.
/// `files` is where the scripts and menus of its templates are.
pub fn fresh(
    present: &Present,
    daemon: Option<Daemon>,
    modules: &Modules,
    files: &WaybarFiles,
) -> Setup {
    let mut modules = modules.clone();
    // Options an import passed through belong to the bar of the import.
    modules.set_bar_options(Map::new());
    let mut wanted: Vec<&'static Template> = Vec::new();
    let mut session = Vec::new();
    let bell = match daemon {
        Some(Daemon::Swaync | Daemon::Mako) => templates::find("notifications"),
        _ => None,
    };
    for template in [bell, templates::find("power")].into_iter().flatten() {
        let template = template.for_daemon(daemon);
        if !present.missing(template.needs).is_empty() {
            continue;
        }
        for (name, mut definition) in template.definitions(files, "") {
            with_icons(&name, &mut definition);
            modules.set(&name, definition);
        }
        session.push(template.module_name());
        wanted.push(template);
    }
    let controls: Vec<String> = ["pulseaudio", "network", "battery", "tray"]
        .into_iter()
        .filter(|name| {
            catalog::find(name).is_none_or(|module| present.works(module.need) == Works::Yes)
        })
        .map(ToOwned::to_owned)
        .collect();
    for name in std::iter::once("clock").chain(controls.iter().map(String::as_str)) {
        if let Some(definition) = definition(name) {
            modules.set(name, definition);
        }
    }
    let mut end = Vec::new();
    for (group, members) in [(CONTROLS, controls), (SESSION, session)] {
        if members.is_empty() {
            continue;
        }
        if let Json::Object(definition) = json!({"orientation": "inherit", "modules": members}) {
            modules.set(group, definition);
        }
        end.push(group.to_owned());
    }
    let mut values = preset_values(LOOK);
    let list = |names: &[&str]| Value::List(names.iter().map(|&name| name.to_owned()).collect());
    values.push((keys::MODULES_LEFT, list(&["sway/workspaces", "sway/mode"])));
    values.push((keys::MODULES_CENTER, list(&["clock"])));
    values.push((keys::MODULES_RIGHT, Value::List(end)));
    Setup {
        templates: wanted,
        ..Setup::of(values, modules)
    }
}

/// The definition of item `name` of the new bar: waybar's default with the icon before the value.
/// `None` where waybar's default is right as it is.
fn definition(name: &str) -> Option<Map<String, Json>> {
    let changes = match name {
        // The day and the date with the time; a click shows the week too.
        "clock" => json!({
            "format": "{:%a %e %b  %H:%M}",
            "format-alt": "{:%A, %e %B %Y  (%V)}",
        }),
        "pulseaudio" => json!({
            "format": "{icon} {volume}%",
            "format-bluetooth": "{icon} {volume}% \u{f294}",
            "format-bluetooth-muted": "\u{f026} \u{f294}",
            "format-muted": "\u{f026}",
            "format-icons": {
                "headphone": "\u{f025}",
                "headset": "\u{f025}",
                "hands-free": "\u{f025}",
                "default": ["\u{f026}", "\u{f027}", "\u{f028}"],
            },
        }),
        "network" => json!({
            "format-wifi": "\u{f1eb}",
            "format-ethernet": "\u{f0e8}",
            "format-linked": "\u{f0e8}",
            "format-disconnected": "\u{f127}",
            "format-alt": "{ifname} {ipaddr}",
            "tooltip-format": "{ifname}\n{ipaddr}/{cidr}",
            "tooltip-format-wifi": "{essid} ({signalStrength}%)\n{ipaddr}/{cidr}",
        }),
        "battery" => json!({
            "format": "{icon} {capacity}%",
            "format-full": "{icon} {capacity}%",
            "format-charging": "\u{f0e7} {capacity}%",
            "format-plugged": "\u{f1e6} {capacity}%",
            "format-alt": "{icon} {time}",
            "format-icons": ["\u{f244}", "\u{f243}", "\u{f242}", "\u{f241}", "\u{f240}"],
        }),
        _ => return None,
    };
    let mut definition = default_definition(name).cloned().unwrap_or_default();
    // Its microphone is an item of its own.
    for gone in ["format-source", "format-source-muted"] {
        definition.remove(gone);
    }
    if let Json::Object(changes) = changes {
        definition.extend(changes);
    }
    Some(definition)
}

/// Gives the item `name` of a template icons of the same font as the others: the templates have
/// signs that show without an icon font, in the shape and color of whichever font has them.
fn with_icons(name: &str, definition: &mut Map<String, Json>) {
    match kind_of(name) {
        "custom/power" => {
            definition.insert("format".to_owned(), json!("\u{f011}"));
        }
        "custom/notifications" => {
            if let Some(Json::Object(icons)) = definition.get_mut("format-icons") {
                for (state, icon) in icons {
                    *icon = json!(if state == "default" {
                        "\u{f0f3}"
                    } else {
                        "\u{f1f6}"
                    });
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::icon_fonts::IconFont;
    use crate::bar::style;
    use crate::paths::Paths;
    use std::path::Path;

    fn files() -> WaybarFiles {
        WaybarFiles {
            dir: "/home/me/.config/sway-things/waybar".into(),
        }
    }

    /// A computer with a battery in `root` or without, and the programs `programs`.
    fn computer(battery: bool, programs: &[&str]) -> Present {
        use std::os::unix::fs::PermissionsExt as _;
        let root = tempfile::tempdir().unwrap();
        if battery {
            let supply = root.path().join("sys/class/power_supply/BAT0");
            std::fs::create_dir_all(&supply).unwrap();
            std::fs::write(supply.join("type"), "Battery\n").unwrap();
        }
        let bin = root.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for program in programs {
            let path = bin.join(program);
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Present::check_in(root.path(), Some(bin.as_os_str()), templates::programs())
    }

    fn list(setup: &Setup, key: &str) -> Vec<String> {
        match setup.values.iter().find(|(found, _)| *found == key) {
            Some((_, Some(Value::List(items)))) => items.clone(),
            other => panic!("{key}: {other:?}"),
        }
    }

    fn members(setup: &Setup, group: &str) -> Vec<String> {
        let definition = setup.modules.definition(group).unwrap_or_default();
        super::super::modules::members(&definition)
    }

    #[test]
    fn a_new_bar_has_what_works_on_the_computer() {
        let laptop = computer(true, &["swaync-client"]);
        let setup = fresh(&laptop, Some(Daemon::Swaync), &Modules::default(), &files());
        assert_eq!(
            list(&setup, keys::MODULES_LEFT),
            ["sway/workspaces", "sway/mode"]
        );
        assert_eq!(list(&setup, keys::MODULES_CENTER), ["clock"]);
        assert_eq!(list(&setup, keys::MODULES_RIGHT), [CONTROLS, SESSION]);
        assert!(members(&setup, CONTROLS).contains(&"battery".to_owned()));
        assert_eq!(
            members(&setup, SESSION),
            ["custom/notifications", "custom/power"]
        );
        let ids: Vec<_> = setup.templates.iter().map(|template| template.id).collect();
        assert_eq!(ids, ["notifications", "power"]);

        // A desktop without a battery and with a daemon there is no bell for.
        let desktop = computer(false, &[]);
        for daemon in [None, Some(Daemon::Dunst), Some(Daemon::Swaync)] {
            let setup = fresh(&desktop, daemon, &Modules::default(), &files());
            assert!(!members(&setup, CONTROLS).contains(&"battery".to_owned()));
            assert_eq!(members(&setup, SESSION), ["custom/power"], "{daemon:?}");
        }
    }

    #[test]
    fn a_new_bar_has_the_look_simple_and_nothing_of_the_bar_before() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::load(
            Registry::builtin(),
            Paths::new(
                &dir.path().join("config"),
                &dir.path().join("state"),
                "host",
            )
            .unwrap(),
        );
        assert!(!is_set_up(&state, Some(&Modules::default())));
        // What is left of an item no lane shows is no bar, an item the bar shows is.
        let defines = |name: &str| {
            let mut modules = Modules::default();
            modules.set(name, Map::new());
            modules
        };
        assert!(!is_set_up(&state, Some(&defines("custom/left"))));
        assert!(is_set_up(&state, Some(&defines("clock"))));
        for (key, value) in [
            (keys::POSITION, Value::Choice("left".to_owned())),
            (keys::FONT, Value::Text("Mono 20px".to_owned())),
            (keys::OUTPUTS, Value::List(vec!["DP-1".to_owned()])),
        ] {
            state.set(key, None, value, None).unwrap();
        }
        assert!(is_set_up(&state, None));
        let mut before = Modules::default();
        let mut own = Map::new();
        own.insert("exec".to_owned(), json!("date"));
        before.set("custom/mine", own);
        let mut options = Map::new();
        options.insert("name".to_owned(), json!("mine"));
        before.set_bar_options(options);

        let setup = fresh(&Present::default(), None, &before, &files());
        for (key, value) in setup.values {
            match value {
                Some(value) => state.set(key, None, value, None).unwrap(),
                None => {
                    state.reset(key, None).unwrap();
                }
            }
        }
        assert_eq!(style::current_preset(&state, false), Some(LOOK));
        for key in [keys::POSITION, keys::FONT, keys::OUTPUTS] {
            assert_eq!(state.get(key, None), None, "{key}");
        }
        // The items made before can be used again, the options of the bar are gone.
        assert!(setup.modules.is_stored("custom/mine"));
        assert!(setup.modules.bar_options().is_empty());
    }

    #[test]
    fn the_program_and_the_bars_it_replaces_are_no_part_of_a_bar() {
        assert!(settings().all(|key| !NOT_THE_BAR.contains(&key)));
        for key in style::PRESET_KEYS {
            assert!(settings().any(|setting| setting == *key), "{key}");
        }
    }

    #[test]
    fn every_icon_is_one_all_icon_fonts_have() {
        let setup = fresh(
            &Present::default(),
            Some(Daemon::Mako),
            &Modules::default(),
            &files(),
        );
        let text = setup.modules.text();
        let icons: Vec<char> = text
            .chars()
            .filter(|char| IconFont::of(*char).is_some())
            .collect();
        assert!(icons.len() > 10, "{text}");
        for icon in icons {
            // Font Awesome 4.7 ends there.
            assert!(('\u{f000}'..='\u{f2e0}').contains(&icon), "{icon:?}");
        }
        // Nothing of waybar's own icons is left in what it shows.
        assert!(!text.contains('\u{f0079}') && !text.contains('⚠'), "{text}");
        assert!(!text.contains('🔔') && !text.contains('⏻'), "{text}");
    }

    #[test]
    fn its_files_are_where_the_templates_put_them() {
        let setup = fresh(&Present::default(), None, &Modules::default(), &files());
        let power = setup.modules.definition("custom/power").unwrap();
        let menu = power["menu-file"].as_str().unwrap();
        assert!(Path::new(menu).starts_with(files().dir), "{menu}");
    }
}
