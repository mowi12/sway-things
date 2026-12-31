// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Apply, Block, ConfigFile, Defaults, Font, Kind, Page, ReadError, Registry, RenderError, Scope,
    Setting, SwayMapping, Value, ValueError, When,
};
use crate::command::{Availability, Color, SwayCmd, Target};

fn registry() -> &'static Registry {
    Registry::builtin()
}

fn setting(key: &str) -> &'static Setting {
    registry()
        .get(key)
        .unwrap_or_else(|| panic!("no setting {key}"))
}

fn sway_settings() -> impl Iterator<Item = (&'static Setting, &'static SwayMapping)> {
    registry()
        .iter()
        .filter_map(|setting| setting.sway().map(|mapping| (setting, mapping)))
}

/// The default and the corners of the value type: both booleans, the limits of a number, every
/// choice.
fn samples(setting: &Setting) -> Vec<Value> {
    let mut samples = vec![setting.default_value()];
    match setting.kind() {
        Kind::Bool { .. } => samples.extend([Value::Bool(false), Value::Bool(true)]),
        Kind::Integer { min, max, .. } => {
            samples.extend([Value::Integer(*min), Value::Integer(*max)]);
        }
        Kind::Decimal { min, max, .. } => {
            samples.extend([Value::Decimal(*min), Value::Decimal(*max)]);
        }
        Kind::Choice { choices, .. } => {
            samples.extend(
                choices
                    .iter()
                    .map(|choice| Value::Choice(choice.id.to_owned())),
            );
        }
        Kind::Color { alpha: true, .. } => samples.push(Value::Color(Color::rgba(1, 2, 3, 4))),
        Kind::Color { alpha: false, .. } => samples.push(Value::Color(Color::rgb(1, 2, 3))),
        Kind::Text { .. } | Kind::List { .. } => {}
    }
    // Texts whose default is "sway decides" also need a value that renders.
    match setting.key() {
        "output.mode" => samples.extend([
            Value::Text("2560x1440@59.951Hz".to_owned()),
            Value::Text("1920x1080".to_owned()),
        ]),
        "output.position" => samples.extend([
            Value::Text("1920,0".to_owned()),
            Value::Text("-1280,-304".to_owned()),
        ]),
        _ => {}
    }
    samples
}

/// `value` for `setting`, and for the setting it depends on a value under which it matters, so
/// that its value reaches the commands.
fn stored(setting: &Setting, value: Value) -> BTreeMap<String, Value> {
    let mut values = BTreeMap::from([(setting.key().to_owned(), value)]);
    if let Some(dependency) = setting.dependency() {
        values.insert(
            dependency.key.to_owned(),
            holding(dependency.key, dependency.when),
        );
    }
    values
}

/// A value of the setting `key` that meets `when`.
fn holding(key: &str, when: When) -> Value {
    let value = match (when, setting(key).kind()) {
        (When::On, _) => Value::Bool(true),
        (When::OneOf(ids), _) => Value::Choice(ids[0].to_owned()),
        (When::NoneOf(ids), Kind::Choice { choices, .. }) => Value::Choice(
            choices
                .iter()
                .find(|choice| !ids.contains(&choice.id))
                .map(|choice| choice.id.to_owned())
                .unwrap_or_default(),
        ),
        (When::NoneOf(_), kind) => panic!("{key}: NoneOf for {kind:?}"),
        (When::Above(_), Kind::Decimal { max, .. }) => Value::Decimal(*max),
        (When::Above(_), Kind::Integer { max, .. }) => Value::Integer(*max),
        (When::Above(_), kind) => panic!("{key}: Above for {kind:?}"),
        (When::Set, _) => Value::Text("/usr/share/backgrounds/default.png".to_owned()),
    };
    assert!(when.holds(&value), "{key}: {value:?}");
    value
}

/// Values that render no line for `target`: off leaves the user's own `inhibit_idle` rules alone,
/// automatic leaves the mapping of a tablet or touchscreen to sway in a config file, and an empty
/// mode or position of an output leaves the choice to sway.
fn renders_nothing(setting: &Setting, value: &Value, target: Target) -> bool {
    match setting.key() {
        "behavior.inhibit_idle_fullscreen" | "environment.pass_session_variables" => {
            *value == Value::Bool(false)
        }
        // Automatic: sway maps the device by itself. Over IPC it maps to the whole desktop, to end
        // an earlier mapping.
        "input.tablet_tool.map_to_output" | "input.touch.map_to_output" => {
            target == Target::Config && *value == Value::Text(String::new())
        }
        "output.mode" | "output.position" => *value == Value::Text(String::new()),
        _ => false,
    }
}

/// The instance a setting renders for in the tests that render every setting: a workspace or an
/// app for a setting of one, which has no value for all of them.
fn instance(setting: &Setting) -> Option<&'static str> {
    match setting.scope() {
        Scope::PerWorkspace => Some("3: mail"),
        Scope::PerApp => Some("org.gnome.Nautilus"),
        _ => None,
    }
}

fn commands(setting: &Setting, value: &Value, target: Target) -> Vec<SwayCmd> {
    registry()
        .render(
            setting,
            &stored(setting, value.clone()),
            instance(setting),
            target,
        )
        .unwrap_or_else(|error| panic!("{} = {value:?} for {target:?}: {error}", setting.key()))
}

fn lines(setting: &Setting, value: &Value, target: Target) -> Vec<String> {
    commands(setting, value, target)
        .iter()
        .map(|command| {
            command.render(target).unwrap_or_else(|error| {
                panic!("{} = {value:?} for {target:?}: {error}", setting.key())
            })
        })
        .collect()
}

#[test]
fn keys_are_unique_toml_paths() {
    let mut keys = BTreeSet::new();
    for setting in registry().iter() {
        let key = setting.key();
        assert!(keys.insert(key), "duplicate key {key}");
        let segments: Vec<&str> = key.split('.').collect();
        assert!(segments.len() >= 2, "{key} needs a table");
        for segment in segments {
            assert!(
                segment.starts_with(|first: char| first.is_ascii_lowercase())
                    && segment.bytes().all(|byte| byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'_'),
                "{key}: segments are lowercase words with digits and underscores"
            );
        }
    }
    // A key can't be a value and a table at once.
    for key in &keys {
        let table = format!("{key}.");
        assert!(
            !keys.iter().any(|other| other.starts_with(&table)),
            "{key} is also a table"
        );
    }
}

#[test]
fn texts_are_filled_in() {
    for setting in registry().iter() {
        let key = setting.key();
        assert!(!setting.title().msgid().is_empty(), "{key} has no title");
        if let Some(subtitle) = setting.subtitle() {
            assert!(!subtitle.msgid().is_empty(), "{key}: empty subtitle");
        }
        for keyword in setting.keywords() {
            assert!(!keyword.msgid().is_empty(), "{key}: empty keyword");
        }
        if let Kind::Choice { choices, .. } = setting.kind() {
            let ids: BTreeSet<_> = choices.iter().map(|choice| choice.id).collect();
            assert_eq!(ids.len(), choices.len(), "{key}: duplicate choice");
            for choice in *choices {
                assert!(!choice.id.is_empty(), "{key}: empty choice id");
                assert!(!choice.label.msgid().is_empty(), "{key}: empty label");
            }
        }
    }
}

#[test]
fn defaults_and_samples_fit_their_type() {
    for setting in registry().iter() {
        for sample in samples(setting) {
            assert_eq!(
                setting.check(&sample),
                Ok(()),
                "{} = {sample:?}",
                setting.key()
            );
        }
    }
}

#[test]
fn every_sway_setting_renders_for_config() {
    for (setting, _) in sway_settings() {
        for sample in samples(setting) {
            assert_eq!(
                lines(setting, &sample, Target::Config).is_empty(),
                renders_nothing(setting, &sample, Target::Config),
                "{} = {sample:?}",
                setting.key()
            );
        }
    }
}

#[test]
fn every_live_setting_renders_for_ipc() {
    for (setting, _) in sway_settings() {
        if setting.apply().is_live() {
            for sample in samples(setting) {
                assert_eq!(
                    lines(setting, &sample, Target::Ipc).is_empty(),
                    renders_nothing(setting, &sample, Target::Ipc),
                    "{} = {sample:?}",
                    setting.key()
                );
            }
        }
    }
}

/// SwayFX 0.6 crashes (scenefx 0.5, `wlr_scene_blur_set_transparency_mask_source` with no
/// source) at the next frame after a mapped layer surface loses `blur_ignore_transparent`, sent
/// over IPC or read from the config when sway reloads. That took down a whole session when the
/// Bar page's presets switched blur off.
#[test]
fn nothing_takes_blur_ignore_transparent_away() {
    for (setting, _) in sway_settings() {
        let mut targets = vec![Target::Config];
        if setting.apply().is_live() {
            targets.push(Target::Ipc);
        }
        for target in targets {
            for sample in samples(setting) {
                for line in lines(setting, &sample, target) {
                    let words: Vec<&str> = line.split_whitespace().collect();
                    assert!(
                        !(words.first() == Some(&"layer_effects")
                            && words.contains(&"blur_ignore_transparent")
                            && words.last() != Some(&"enable")),
                        "{} = {sample:?} for {target:?}: {line}",
                        setting.key()
                    );
                }
            }
        }
    }
}

#[test]
fn blur_behind_the_bar_is_only_switched_off() {
    let blur = setting("bar.blur");
    for target in [Target::Config, Target::Ipc] {
        assert_eq!(
            lines(blur, &Value::Bool(true), target),
            [
                "layer_effects waybar blur enable",
                "layer_effects waybar blur_ignore_transparent enable"
            ]
        );
        assert_eq!(
            lines(blur, &Value::Bool(false), target),
            ["layer_effects waybar blur disable"]
        );
    }
}

#[test]
fn config_only_commands_force_a_reload() {
    let mut found = false;
    for (setting, _) in sway_settings() {
        let config_only = commands(setting, &setting.default_value(), Target::Config)
            .iter()
            .any(|command| command.availability() == Availability::ConfigOnly);
        if config_only {
            found = true;
            // Xwayland only starts or stops with sway.
            assert!(
                matches!(setting.apply(), Apply::Reload | Apply::Relogin),
                "{}",
                setting.key()
            );
        }
    }
    assert!(found, "no config-only setting to check");
}

#[test]
fn requirements_match_the_builders() {
    for (setting, mapping) in sway_settings() {
        let requirements = setting.requirements();
        let mut targets = vec![Target::Config];
        if setting.apply().is_live() {
            targets.push(Target::Ipc);
        }
        for target in targets {
            // The default needs what the setting declares; another value may need a newer
            // sway (sticky drag lock), which `Compositor::supports` checks per command.
            let default = setting.default_value();
            for sample in samples(setting) {
                for command in commands(setting, &sample, target) {
                    let needs = (command.min_sway(), command.min_swayfx());
                    let declared = (requirements.min_sway, requirements.min_swayfx);
                    if sample == default {
                        assert_eq!(needs, declared, "{} = {sample:?}", setting.key());
                    } else {
                        assert!(
                            needs.0 >= declared.0 && needs.1 >= declared.1,
                            "{} = {sample:?} needs less than its setting: {needs:?}",
                            setting.key()
                        );
                    }
                }
            }
        }
        // SwayFX directives must stay out of the files vanilla sway reads.
        assert_eq!(
            mapping.file() == ConfigFile::Effects,
            requirements.min_swayfx.is_some(),
            "{}",
            setting.key()
        );
    }
}

#[test]
fn settings_of_one_directive_agree() {
    for (setting, mapping) in sway_settings() {
        let defaults = |setting: &Setting| {
            registry()
                .render(setting, &Defaults, instance(setting), Target::Config)
                .unwrap()
                .iter()
                .map(|command| command.render(Target::Config).unwrap())
                .collect::<Vec<_>>()
        };
        let expected = defaults(setting);
        for member in registry().group(setting) {
            let member_mapping = member.sway().expect("grouped by directive");
            assert_eq!(member_mapping.file(), mapping.file());
            assert_eq!(member.scope(), setting.scope());
            assert_eq!(member.apply(), setting.apply());
            assert_eq!(member.requirements(), setting.requirements());
            assert_eq!(member.page(), setting.page());
            assert_eq!(
                defaults(member),
                expected,
                "{} and {} render differently",
                member.key(),
                setting.key()
            );
        }
    }
}

#[test]
fn settings_of_one_directive_form_a_group() {
    for setting in registry().iter() {
        let members: Vec<&str> = registry().group(setting).map(Setting::key).collect();
        // Without a directive, settings share a row only because they are read together.
        if let (None, Some(group)) = (setting.sway(), setting.group()) {
            let sharing: Vec<&Setting> = registry()
                .iter()
                .filter(|other| other.group() == Some(group))
                .collect();
            assert!(sharing.len() > 1, "{} is alone in its row", setting.key());
            assert!(
                sharing.iter().all(|other| other.sway().is_none()),
                "group {} mixes settings with and without a directive",
                group.id()
            );
            continue;
        }
        if members.len() == 1 {
            assert_eq!(
                setting.group(),
                None,
                "{} is alone in its group",
                setting.key()
            );
            continue;
        }
        let group = setting
            .group()
            .unwrap_or_else(|| panic!("{} shares its directive but has no group", setting.key()));
        let declared: Vec<&str> = registry()
            .iter()
            .filter(|other| other.group() == Some(group))
            .map(Setting::key)
            .collect();
        assert_eq!(declared, members, "group {}", group.id());
        assert!(!group.title().msgid().is_empty(), "group {}", group.id());
    }
}

#[test]
fn members_of_a_group_are_next_to_each_other_in_one_section() {
    let settings: Vec<&Setting> = registry().iter().collect();
    let mut seen = BTreeMap::new();
    for (index, setting) in settings.iter().enumerate() {
        let Some(group) = setting.group() else {
            continue;
        };
        let first = *seen.entry(group.id()).or_insert(index);
        let previous = settings[index - usize::from(index > first)];
        assert_eq!(
            previous.group(),
            Some(group),
            "{} isn't next to the other members of {}",
            setting.key(),
            group.id()
        );
        assert_eq!(previous.page(), setting.page(), "{}", setting.key());
        assert_eq!(previous.section(), setting.section(), "{}", setting.key());
    }
}

#[test]
fn group_ids_are_unique_and_no_keys() {
    let mut groups = BTreeMap::new();
    for setting in registry().iter() {
        let Some(group) = setting.group() else {
            continue;
        };
        let id = group.id();
        assert!(
            registry().get(id).is_none(),
            "group {id} is a setting's key"
        );
        assert!(
            id.split('.').all(|part| !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')),
            "group id {id}"
        );
        assert_eq!(
            *groups.entry(id).or_insert(group),
            group,
            "two groups have the id {id}"
        );
    }
}

#[test]
fn every_choice_renders_its_own_command() {
    for (setting, _) in sway_settings() {
        if let Kind::Choice { choices, .. } = setting.kind() {
            let rendered: BTreeSet<_> = choices
                .iter()
                .map(|choice| {
                    lines(
                        setting,
                        &Value::Choice(choice.id.to_owned()),
                        Target::Config,
                    )
                })
                .collect();
            assert_eq!(rendered.len(), choices.len(), "{}", setting.key());
        }
    }
}

#[test]
fn every_stored_value_changes_the_commands() {
    for (setting, _) in sway_settings() {
        for sample in samples(setting) {
            if sample != setting.default_value() {
                assert_ne!(
                    lines(setting, &sample, Target::Config),
                    lines(setting, &setting.default_value(), Target::Config),
                    "{} = {sample:?} isn't read by its render function",
                    setting.key()
                );
            }
        }
    }
}

#[test]
fn app_preferences_and_collections_have_no_sway_mapping() {
    for setting in registry().iter() {
        // The wallpaper folder only says which pictures the Wallpaper page offers; it keeps its
        // key from when it was a preference of the app.
        let is_folder = setting.key() == super::wallpaper::FOLDER;
        let is_app = setting.key().starts_with("app.") && !is_folder;
        // The placement of the workspaces depends on the displays connected: a hook sends it.
        // Their keys are lines of their own in 50-bindings.conf.
        let is_placement = setting.key().starts_with("workspaces.");
        // A workspace's name: its keys, the placement, the gaps and the bars use it, and a hook
        // renames the open workspaces.
        let is_name = setting.key() == super::workspaces::NAME;
        // The settings of Apps Look & Feel and Accessibility live in GSettings only, except the
        // look of Qt apps, which is environment variables.
        let is_gsettings_only = matches!(setting.page(), Page::AppsLookFeel | Page::Accessibility)
            && setting.environment().is_none();
        // What the automatic style goes by: a hook turns the two keys of GSettings.
        let is_schedule = [
            super::look::SCHEDULE,
            super::look::DARK_FROM,
            super::look::DARK_TO,
            super::look::GTK_THEME_LIGHT,
            super::look::GTK_THEME_DARK,
        ]
        .contains(&setting.key());
        // The settings of a wallpaper collection reach sway through the output that shows it.
        let is_collection = setting.scope() == Scope::PerCollection;
        assert_eq!(is_collection, setting.key().starts_with("collection."));
        // The bindings are lines of their own in 50-bindings.conf.
        let is_binding = setting.page() == Page::KeyboardShortcuts;
        // Screenshots, the clipboard history and recording: keys in 50-bindings.conf, a hook,
        // and what the command line reads when a key is pressed.
        let is_capture = setting.page() == Page::ScreenshotsClipboard;
        // The apps' settings are bindings, lines of 70-autostart.conf or files of other
        // programs.
        let is_apps = setting.page() == Page::AppsAutostart;
        // The settings of the notification daemon go to its files, except the blur on SwayFX.
        let is_daemon =
            setting.page() == Page::Notifications && setting.key() != super::notifications::BLUR;
        // The night light's tool is started by a hook with them.
        let is_night_light = setting.page() == Page::BrightnessNightLight;
        // Lock Screen: swayidle is started by a hook with them, swaylock reads our file.
        let is_lock_screen = setting.page() == Page::LockScreen;
        // The lid: a hook binds its switch while it is on.
        let is_lid = setting.key() == super::lid::ENABLED;
        // Environment variables go to Sway Things' environment.d file, the portal configuration
        // and the output chooser to files of the portals.
        let is_environment = setting.environment().is_some()
            || [
                super::environment::PORTAL_CONFIG,
                super::environment::SCREENCAST_CHOOSER,
                super::environment::SCREENCAST_OUTPUT,
            ]
            .contains(&setting.key());
        // Region & Time: the hook of the automatic time zone and, for the language and formats,
        // our environment.d file.
        let is_region = setting.page() == Page::RegionTime;
        // The bar's settings go to waybar's files or to swaybar's lines; only the blur behind
        // waybar is a sway directive.
        let is_bar = setting.page() == Page::Bar && setting.key() != "bar.blur";
        assert_eq!(
            setting.sway().is_none(),
            is_app
                || is_folder
                || is_placement
                || is_name
                || is_gsettings_only
                || is_collection
                || is_binding
                || is_capture
                || is_apps
                || is_daemon
                || is_night_light
                || is_lock_screen
                || is_lid
                || is_environment
                || is_region
                || is_bar,
            "{}",
            setting.key()
        );
        if is_placement {
            assert_eq!(setting.page(), Page::Workspaces);
            assert_eq!(registry().group(setting).count(), 1);
        }
        if is_gsettings_only {
            assert!(
                setting.key().starts_with("look.") || setting.key().starts_with("accessibility."),
                "{}",
                setting.key()
            );
            assert_eq!(
                setting.gsettings().is_none(),
                is_schedule,
                "{}",
                setting.key()
            );
            assert_eq!(setting.scope(), Scope::Global);
            assert_eq!(registry().group(setting).count(), 1);
        }
        if is_app {
            assert_eq!(setting.page(), Page::About);
            assert_eq!(setting.scope(), Scope::Global);
            assert_eq!(
                registry().render(setting, &Defaults, None, Target::Config),
                Err(RenderError::NotASwaySetting { key: setting.key() })
            );
            assert_eq!(registry().group(setting).count(), 1);
        }
    }
}

#[test]
fn the_directive_line_is_off_by_default() {
    let setting = setting("app.show_directives");
    assert_eq!(setting.kind(), &Kind::Bool { default: false });
    assert_eq!(setting.section().msgid(), "Sway Things");
}

#[test]
fn searches_for_devices_and_networks_are_automatic_by_default() {
    for key in ["app.bluetooth_search", "app.wifi_search"] {
        let setting = setting(key);
        assert!(
            matches!(setting.kind(), Kind::Choice { default: "automatic", choices }
                if choices.iter().map(|choice| choice.id).eq(["automatic", "manual"])),
            "{key}"
        );
        assert_eq!(setting.section().msgid(), "Sway Things");
    }
}

#[test]
fn the_editor_command_must_split_into_words() {
    let setting = setting("app.editor_command");
    assert_eq!(setting.kind(), &Kind::Text { default: "" });
    assert!(setting.sway().is_none());
    assert_eq!(setting.section().msgid(), "Sway Things");
    assert!(setting.placeholder().is_some());
    assert_eq!(setting.check(&Value::Text(String::new())), Ok(()));
    assert_eq!(
        setting.check(&Value::Text("foot nvim +{line} {file}".to_owned())),
        Ok(())
    );
    let error = setting
        .check(&Value::Text("'/opt/My Editor".to_owned()))
        .unwrap_err();
    assert_eq!(error.to_string(), "has a quote that isn't closed");
    assert_eq!(
        setting.check(&Value::Bool(true)),
        Err(ValueError::WrongType {
            expected: "text",
            found: "boolean"
        })
    );
}

#[test]
fn input_settings_are_per_device_and_output_settings_per_output_and_workspace() {
    const DEVICE: &str = "1267:12377:ELAN1300:00_04F3:3059_Touchpad";
    for (setting, mapping) in sway_settings() {
        let block = mapping.directive().block;
        let (instance, start) = match setting.scope() {
            Scope::PerDevice(_) => {
                assert_eq!(block, Block::Input, "{}", setting.key());
                (DEVICE, format!("input \"{DEVICE}\" "))
            }
            Scope::PerOutput => {
                assert_eq!(block, Block::Output, "{}", setting.key());
                ("HDMI-A-1", "output \"HDMI-A-1\" ".to_owned())
            }
            Scope::PerCollection => panic!("{} is a sway setting of a collection", setting.key()),
            Scope::PerWorkspace => {
                assert_eq!(block, Block::Workspace, "{}", setting.key());
                ("3: mail", "workspace \"3: mail\" ".to_owned())
            }
            Scope::PerApp => {
                assert_eq!(block, Block::App, "{}", setting.key());
                ("foot", "for_window [".to_owned())
            }
            Scope::Global | Scope::PerHost => {
                assert!(
                    matches!(block, Block::Top | Block::Seat),
                    "{}",
                    setting.key()
                );
                let rendered = registry().render(setting, &Defaults, Some(DEVICE), Target::Config);
                assert_eq!(
                    rendered,
                    Err(RenderError::NotPerDevice),
                    "{}",
                    setting.key()
                );
                continue;
            }
        };
        for command in registry()
            .render(setting, &Defaults, Some(instance), Target::Config)
            .unwrap()
        {
            let line = command.render(Target::Config).unwrap();
            assert!(line.starts_with(&start), "{line}");
        }
    }
}

#[test]
fn a_setting_cleared_first_is_a_risky_one_of_the_same_scope() {
    for setting in registry().iter() {
        let Some(key) = setting.clears_first() else {
            continue;
        };
        let cleared = registry()
            .get(key)
            .unwrap_or_else(|| panic!("{key} is unknown"));
        assert_eq!(setting.apply(), Apply::Risky, "{}", setting.key());
        assert_eq!(cleared.apply(), Apply::Risky, "{key}");
        assert_eq!(cleared.scope(), setting.scope(), "{key}");
        assert_ne!(cleared.key(), setting.key());
    }
    assert_eq!(
        setting("input.keyboard.xkb_layout").clears_first(),
        Some("input.keyboard.xkb_variant")
    );
}

#[test]
fn first_entries_cover_every_value_type_and_apply_mode() {
    let kinds: BTreeSet<_> = registry()
        .iter()
        .map(|setting| setting.kind().type_name())
        .collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "boolean", "choice", "color", "decimal", "integer", "list", "text"
        ])
    );
    for apply in [Apply::Live, Apply::Reload, Apply::Risky] {
        assert!(registry().iter().any(|setting| setting.apply() == apply));
    }
}

#[test]
fn a_type_setting_renders_for_all_devices_of_the_type() {
    let tap = setting("input.touchpad.tap");
    assert_eq!(
        lines(tap, &Value::Bool(true), Target::Ipc),
        ["input type:touchpad tap enabled"]
    );
    assert_eq!(
        lines(
            setting("input.keyboard.xkb_layout"),
            &Value::List(vec!["us".to_owned(), "de".to_owned()]),
            Target::Config
        ),
        ["input type:keyboard xkb_layout \"us,de\""]
    );
}

/// The commands of `key` for these stored values.
fn render_with(key: &str, values: &[(&str, Value)]) -> Result<Vec<String>, RenderError> {
    let values: BTreeMap<String, Value> = values
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect();
    Ok(registry()
        .render(setting(key), &values, None, Target::Config)?
        .iter()
        .map(|command| command.render(Target::Config).unwrap())
        .collect())
}

fn list(items: &[&str]) -> Value {
    Value::List(items.iter().map(|item| (*item).to_owned()).collect())
}

#[test]
fn variants_line_up_with_the_layouts() {
    const LAYOUT: &str = "input.keyboard.xkb_layout";
    const VARIANT: &str = "input.keyboard.xkb_variant";
    let layouts = (LAYOUT, list(&["us", "de", "fr"]));
    let variants =
        |items: &[&str]| render_with(VARIANT, &[layouts.clone(), (VARIANT, list(items))]);
    assert_eq!(
        variants(&["", "nodeadkeys", "bepo"]).unwrap(),
        [r#"input type:keyboard xkb_variant ",nodeadkeys,bepo""#]
    );
    // A shorter list leaves the other layouts as they are.
    assert_eq!(
        variants(&["dvorak"]).unwrap(),
        [r#"input type:keyboard xkb_variant "dvorak,,""#]
    );
    assert_eq!(
        variants(&[]).unwrap(),
        [r#"input type:keyboard xkb_variant ",,""#]
    );
    // With the default of one layout, no variant is an empty one.
    assert_eq!(
        render_with(VARIANT, &[]).unwrap(),
        [r#"input type:keyboard xkb_variant """#]
    );
    // A variant without its layout is refused, with the numbers in the message.
    let error = variants(&["", "nodeadkeys", "bepo", "dvorak"]).unwrap_err();
    assert_eq!(
        error,
        RenderError::TooManyVariants {
            key: VARIANT,
            variants: 4,
            layouts: 3
        }
    );
    assert!(
        error.to_string().contains("4 variants for 3 layouts"),
        "{error}"
    );
    assert!(matches!(
        variants(&["dvorak,colemak"]),
        Err(RenderError::Input(_))
    ));
}

#[test]
fn keyboard_lists_are_read_as_xkb_reads_them() {
    let ok = |key: &str, line: &str| match read(key, line) {
        Some(Ok(value)) => value,
        other => panic!("{key} from {line}: {other:?}"),
    };
    let variant = "input.keyboard.xkb_variant";
    assert_eq!(
        ok(variant, "input * xkb_variant ,nodeadkeys"),
        list(&["", "nodeadkeys"])
    );
    // Empty variants at the end are the padding rendering adds anyway.
    assert_eq!(
        ok(variant, "input * xkb_variant dvorak,,"),
        list(&["dvorak"])
    );
    assert_eq!(ok(variant, r#"input * xkb_variant """#), list(&[]));
    let options = "input.keyboard.xkb_options";
    assert_eq!(
        ok(options, "input * xkb_options ctrl:nocaps,,compose:ralt"),
        list(&["ctrl:nocaps", "compose:ralt"])
    );
    assert_eq!(ok(options, r#"input * xkb_options """#), list(&[]));
    assert_eq!(
        ok("input.keyboard.xkb_model", "input * xkb_model pc104"),
        Value::Text("pc104".to_owned())
    );
    // sway's parse_boolean(…, false): toggle turns the lock on.
    assert_eq!(
        ok("input.keyboard.xkb_numlock", "input * xkb_numlock toggle"),
        Value::Bool(true)
    );
    assert_eq!(
        ok("input.keyboard.xkb_capslock", "input * xkb_capslock off"),
        Value::Bool(false)
    );
    assert_eq!(
        ok("input.keyboard.repeat_rate", "input * repeat_rate 40/s"),
        Value::Integer(40)
    );
    assert!(matches!(
        read("input.keyboard.repeat_rate", "input * repeat_rate -1"),
        Some(Err(ReadError::Rejected(_)))
    ));
    // sway takes 0, which turns repeating off; the setting keeps at least one per second.
    assert!(matches!(
        read("input.keyboard.repeat_rate", "input * repeat_rate 0"),
        Some(Err(ReadError::Unsupported(_)))
    ));
}

#[test]
fn keyboard_settings_apply_as_their_effect_needs() {
    let apply = |key: &str| setting(key).apply();
    // What the keys produce: tried under the safety net.
    for key in [
        "input.keyboard.xkb_layout",
        "input.keyboard.xkb_variant",
        "input.keyboard.xkb_options",
    ] {
        assert_eq!(apply(key), Apply::Risky, "{key}");
    }
    for key in [
        "input.keyboard.xkb_model",
        "input.keyboard.repeat_delay",
        "input.keyboard.repeat_rate",
    ] {
        assert_eq!(apply(key), Apply::Live, "{key}");
    }
    // sway only reads the lock states from its config.
    for key in ["input.keyboard.xkb_numlock", "input.keyboard.xkb_capslock"] {
        assert_eq!(apply(key), Apply::Reload, "{key}");
    }
    assert_eq!(
        setting("input.keyboard.repeat_rate").check(&Value::Integer(0)),
        Err(ValueError::IntegerOutOfRange {
            min: 1,
            max: i64::from(u16::MAX)
        })
    );
    // Below 100 ms every key repeats almost at once.
    assert_eq!(
        setting("input.keyboard.repeat_delay").check(&Value::Integer(99)),
        Err(ValueError::IntegerOutOfRange {
            min: 100,
            max: i64::from(u16::MAX)
        })
    );
    assert_eq!(
        setting("input.keyboard.repeat_delay").check(&Value::Integer(100)),
        Ok(())
    );
    let rate = setting("input.keyboard.repeat_rate").slider().unwrap();
    assert_eq!((rate.min, rate.max, rate.step), (1.0, 100.0, 1.0));
}

#[test]
fn search_terms_find_the_keyboard_settings() {
    let index = super::SearchIndex::new(registry(), super::Msg::msgid);
    let finds = |query: &str| -> Vec<&'static str> {
        index
            .search(query)
            .iter()
            .filter_map(|hit| hit.setting().map(Setting::key))
            .collect()
    };
    for (query, key) in [
        ("caps lock", "input.keyboard.xkb_options"),
        ("compose", "input.keyboard.xkb_options"),
        ("dvorak", "input.keyboard.xkb_variant"),
        ("colemak", "input.keyboard.xkb_variant"),
        ("language", "input.keyboard.xkb_layout"),
        ("model", "input.keyboard.xkb_model"),
        ("key repeat", "input.keyboard.repeat_rate"),
        ("key repeat", "input.keyboard.repeat_delay"),
        ("numlock", "input.keyboard.xkb_numlock"),
        ("num lock", "input.keyboard.xkb_numlock"),
        ("caps lock", "input.keyboard.xkb_capslock"),
    ] {
        assert!(finds(query).contains(&key), "{query} doesn't find {key}");
    }
}

#[test]
fn a_live_gaps_change_also_reaches_open_workspaces() {
    let gaps = setting("windows.gaps.inner");
    assert_eq!(
        lines(gaps, &Value::Integer(8), Target::Config),
        ["gaps inner 8"]
    );
    assert_eq!(
        lines(gaps, &Value::Integer(8), Target::Ipc),
        ["gaps inner 8", "gaps inner all set 8"]
    );
}

#[test]
fn one_stored_color_renders_with_the_defaults_of_the_others() {
    let accent = setting("windows.focused.child_border");
    assert_eq!(registry().group(accent).count(), 5);
    let group = accent.group().unwrap();
    assert_eq!(
        (group.id(), group.title().msgid()),
        ("windows.focused", "Focused window")
    );
    assert_eq!(
        lines(
            accent,
            &Value::Color(Color::rgb(0x3b, 0x6e, 0x4f)),
            Target::Config
        ),
        ["client.focused #4c7899 #285577 #ffffff #2e9ef4 #3b6e4f"]
    );
    // Any member of the group renders the stored values of all of them.
    let border = setting("windows.focused.border");
    let values = stored(accent, Value::Color(Color::rgb(0x3b, 0x6e, 0x4f)));
    let commands = registry()
        .render(border, &values, None, Target::Config)
        .unwrap();
    assert_eq!(
        commands[0].render(Target::Config).unwrap(),
        "client.focused #4c7899 #285577 #ffffff #2e9ef4 #3b6e4f"
    );
}

#[test]
fn invalid_stored_values_are_reported_with_their_key() {
    let render = |key: &str, value: Value| {
        let setting = setting(key);
        registry().render(setting, &stored(setting, value), None, Target::Config)
    };
    assert_eq!(
        render("effects.corner_radius", Value::Integer(100)),
        Err(RenderError::InvalidValue {
            key: "effects.corner_radius",
            error: ValueError::IntegerOutOfRange { min: 0, max: 99 },
        })
    );
    assert_eq!(
        render("input.touchpad.pointer_accel", Value::Decimal(f64::NAN)),
        Err(RenderError::InvalidValue {
            key: "input.touchpad.pointer_accel",
            error: ValueError::DecimalOutOfRange {
                min: -1.0,
                max: 1.0
            },
        })
    );
    assert_eq!(
        render("input.touchpad.tap", Value::Integer(1)),
        Err(RenderError::InvalidValue {
            key: "input.touchpad.tap",
            error: ValueError::WrongType {
                expected: "boolean",
                found: "integer"
            },
        })
    );
    assert!(matches!(
        render(
            "behavior.focus_follows_mouse",
            Value::Choice("sometimes".to_owned())
        ),
        Err(RenderError::InvalidValue {
            error: ValueError::UnknownChoice { .. },
            ..
        })
    ));
    // What sway accepts in a text is up to the command builder.
    assert!(matches!(
        render("windows.font", Value::Text("pango:monospace 10".to_owned())),
        Err(RenderError::Window(_))
    ));
    assert!(matches!(
        render("input.keyboard.xkb_layout", Value::List(Vec::new())),
        Err(RenderError::Input(_))
    ));
}

#[test]
fn value_errors_read_well() {
    let error = setting("behavior.focus_follows_mouse")
        .check(&Value::Choice("sometimes".to_owned()))
        .unwrap_err();
    assert_eq!(error.to_string(), "must be one of: yes, no, always");
    assert_eq!(
        RenderError::InvalidValue {
            key: "effects.corner_radius",
            error: ValueError::IntegerOutOfRange { min: 0, max: 99 },
        }
        .to_string(),
        "effects.corner_radius: must be between 0 and 99"
    );
}

/// The directives of a config with these lines, as the parser reads them.
fn parsed(text: &str) -> Vec<crate::sway_config::Directive> {
    let files = crate::sway_config::MemoryFiles::new().file("/config", text);
    crate::sway_config::parse(std::path::Path::new("/config"), &files).directives
}

/// What `key` reads from the only directive of `line`.
fn read(key: &str, line: &str) -> Option<Result<Value, ReadError>> {
    let directives = parsed(line);
    assert_eq!(directives.len(), 1, "{line}");
    setting(key).read(&directives[0])
}

#[test]
fn every_setting_parses_back_the_values_it_shows() {
    for setting in registry().iter() {
        for value in samples(setting) {
            let text = value.to_string();
            assert_eq!(
                setting.kind().parse(&text).as_ref(),
                Ok(&value),
                "{} = {text}",
                setting.key()
            );
        }
    }
}

#[test]
fn values_are_parsed_as_typed_on_the_command_line() {
    let parse = |key: &str, text: &str| setting(key).kind().parse(text);
    assert_eq!(
        parse("input.keyboard.xkb_layout", "us, de,,"),
        Ok(Value::List(vec!["us".to_owned(), "de".to_owned()]))
    );
    assert_eq!(
        parse("input.keyboard.xkb_layout", ""),
        Ok(Value::List(Vec::new()))
    );
    // Empty items before others stay: a variant lines up with its layout.
    assert_eq!(
        parse("input.keyboard.xkb_variant", ", nodeadkeys,"),
        Ok(Value::List(vec![String::new(), "nodeadkeys".to_owned()]))
    );
    assert_eq!(
        parse("windows.focused.border", "#FFaa00"),
        Ok(Value::Color(Color::rgb(0xff, 0xaa, 0)))
    );
    assert_eq!(
        parse("windows.font", "pango:Sans, Bold 11"),
        Ok(Value::Text("pango:Sans, Bold 11".to_owned()))
    );

    let error = |key: &str, text: &str| parse(key, text).unwrap_err().to_string();
    assert_eq!(error("input.touchpad.tap", "yes"), "must be true or false");
    assert_eq!(error("windows.gaps.inner", "8.5"), "must be a whole number");
    assert_eq!(
        error("windows.gaps.inner", "-1"),
        "must be between 0 and 32767"
    );
    assert_eq!(
        error("input.touchpad.pointer_accel", "fast"),
        "must be a number"
    );
    assert_eq!(
        error("input.touchpad.pointer_accel", "NaN"),
        "must be between -1 and 1"
    );
    assert_eq!(
        error("windows.focused.border", "red"),
        "must be a color like #rrggbb or #rrggbbaa"
    );
    assert!(error("behavior.focus_follows_mouse", "maybe").starts_with("must be one of: "));
}

#[test]
fn every_sway_setting_reads_back_what_it_renders() {
    for (setting, _) in sway_settings() {
        let mut samples = samples(setting);
        if let Kind::List { .. } = setting.kind() {
            samples.push(Value::List(vec!["us".to_owned(), "de".to_owned()]));
        }
        for sample in samples {
            // Two layouts, so that two variants fit.
            let mut values = BTreeMap::from([(
                "input.keyboard.xkb_layout".to_owned(),
                Value::List(vec!["us".to_owned(), "de".to_owned()]),
            )]);
            values.extend(stored(setting, sample.clone()));
            let text = registry()
                .render(setting, &values, instance(setting), Target::Config)
                .unwrap()
                .iter()
                .map(|command| command.render(Target::Config).unwrap())
                .collect::<Vec<_>>()
                .join("\n");
            let read: Vec<_> = parsed(&text)
                .iter()
                .filter_map(|directive| setting.read(directive))
                .collect();
            // The rules of an app come twice: for its `app_id` and its `class`.
            let lines = if setting.scope() == Scope::PerApp {
                2
            } else {
                1
            };
            let expected = if renders_nothing(setting, &sample, Target::Config) {
                Vec::new()
            } else {
                vec![Ok(sample.clone()); lines]
            };
            assert_eq!(read, expected, "{}: {text}", setting.key());
        }
    }
}

#[test]
fn values_are_read_as_sway_reads_them() {
    let ok = |key: &str, line: &str| match read(key, line) {
        Some(Ok(value)) => value,
        other => panic!("{key} from {line}: {other:?}"),
    };
    let color = |red, green, blue| Value::Color(Color::rgb(red, green, blue));
    // sway's words for true, and everything else is false.
    assert_eq!(
        ok("input.touchpad.tap", "input * tap On"),
        Value::Bool(true)
    );
    assert_eq!(
        ok("input.touchpad.tap", "input type:touchpad tap toggle"),
        Value::Bool(false)
    );
    assert_eq!(
        ok(
            "input.touchpad.tap",
            "input type:touchpad {\n  tap maybe\n}"
        ),
        Value::Bool(false)
    );
    // Without indicator and child border, sway takes its default and the background.
    let line = "client.focused #111111 #222222 #333333";
    assert_eq!(
        ok("windows.focused.indicator", line),
        color(0x2e, 0x9e, 0xf4)
    );
    assert_eq!(
        ok("windows.focused.child_border", line),
        color(0x22, 0x22, 0x22)
    );
    assert_eq!(
        ok(
            "windows.focused.text",
            "client.focused 111111 222222 333333ff"
        ),
        color(0x33, 0x33, 0x33)
    );
    assert_eq!(
        ok("windows.gaps.inner", "gaps INNER 8px"),
        Value::Integer(8)
    );
    assert_eq!(ok("windows.gaps.inner", "gaps inner -4"), Value::Integer(0));
    assert_eq!(
        ok("windows.font", "font pango:Sans Bold 11"),
        Value::Text("Sans Bold 11".to_owned())
    );
    assert_eq!(
        ok("input.keyboard.repeat_delay", "input * repeat_delay 250ms"),
        Value::Integer(250)
    );
    assert_eq!(
        ok("behavior.workspace_layout", "Workspace_Layout TABBED"),
        Value::Choice("tabbed".to_owned())
    );
    assert_eq!(
        ok(
            "input.keyboard.xkb_layout",
            "input type:keyboard xkb_layout \"us,de\""
        ),
        Value::List(vec!["us".to_owned(), "de".to_owned()])
    );
}

#[test]
fn window_and_effect_lines_are_read_as_sway_and_swayfx_read_them() {
    let ok = |key: &str, line: &str| match read(key, line) {
        Some(Ok(value)) => value,
        other => panic!("{key} from {line}: {other:?}"),
    };
    let color = |red, green, blue| Value::Color(Color::rgb(red, green, blue));
    // A border line without a width leaves it as it was; `atoi` reads the start of one.
    assert_eq!(read("windows.border.width", "default_border pixel"), None);
    assert_eq!(read("windows.border.width", "new_window pixel"), None);
    assert_eq!(
        ok(
            "windows.floating_border.width",
            "default_floating_border normal 3px"
        ),
        Value::Integer(3)
    );
    // `smart` hides no edges: it turns on smart borders, a setting of its own.
    assert_eq!(
        ok("windows.hide_edge_borders", "hide_edge_borders --i3 smart"),
        Value::Choice("none".to_owned())
    );
    assert_eq!(
        ok("windows.hide_lone_tab", "hide_edge_borders --i3 both"),
        Value::Bool(true)
    );
    assert_eq!(
        ok("windows.smart_borders", "smart_borders enable"),
        Value::Choice("on".to_owned())
    );
    assert_eq!(
        ok("windows.smart_gaps", "smart_gaps inverse_outer"),
        Value::Choice("inverse_outer".to_owned())
    );
    assert_eq!(
        ok("windows.gaps.outer", "gaps outer -4"),
        Value::Integer(-4)
    );
    // One padding is both.
    assert_eq!(
        ok("windows.titlebar.padding_vertical", "titlebar_padding 6"),
        Value::Integer(6)
    );
    // Unset, the focused tab title is drawn like an inactive window; a line takes 3 to 5 colors.
    assert_eq!(
        ok(
            "windows.focused_tab_title.text",
            "client.focused_tab_title #111111 #222222 #333333 #444444"
        ),
        color(0x33, 0x33, 0x33)
    );
    assert_eq!(
        ok(
            "windows.urgent.indicator",
            "client.urgent #111111 #222222 #333333"
        ),
        color(0x90, 0, 0)
    );
    assert_eq!(
        ok("effects.shadow_offset_y", "shadow_offset 2 -4.5"),
        Value::Decimal(-4.5)
    );
    assert_eq!(ok("effects.blur", "blur on"), Value::Bool(true));
    // SwayFX reads the second argument of several.
    assert_eq!(
        ok(
            "effects.animation_duration_ms",
            "animation_duration_ms ignored 250"
        ),
        Value::Integer(250)
    );
}

#[test]
fn only_a_rule_for_all_windows_is_the_opacity_of_all() {
    let opacity = |line: &str| read("windows.opacity", line);
    assert!(matches!(
        opacity("for_window [all] opacity 0.9"),
        Some(Ok(Value::Decimal(0.9)))
    ));
    assert!(matches!(
        opacity(r#"for_window [app_id=".*"] opacity 0.9"#),
        Some(Ok(Value::Decimal(0.9)))
    ));
    assert_eq!(opacity(r#"for_window [app_id="foot"] opacity 0.9"#), None);
    assert!(matches!(
        opacity("for_window [all] opacity minus 0.1"),
        Some(Err(ReadError::Unsupported(_)))
    ));
    assert!(matches!(
        opacity("for_window [all] opacity 2"),
        Some(Err(ReadError::Rejected(_)))
    ));
}

#[test]
fn behavior_lines_are_read_as_sway_reads_them() {
    let ok = |key: &str, line: &str| match read(key, line) {
        Some(Ok(value)) => value,
        other => panic!("{key} from {line}: {other:?}"),
    };
    let choice = |id: &str| Value::Choice(id.to_owned());
    let unsupported = |key: &str, line: &str| {
        assert!(
            matches!(read(key, line), Some(Err(ReadError::Unsupported(_)))),
            "{key}: {line}"
        );
    };
    let rejected = |key: &str, line: &str| {
        assert!(
            matches!(read(key, line), Some(Err(ReadError::Rejected(_)))),
            "{key}: {line}"
        );
    };

    // `force` and `workspace` as `strcmp` compares them, otherwise a boolean.
    let wrapping = "behavior.focus_wrapping";
    assert_eq!(
        ok(wrapping, "focus_wrapping workspace"),
        choice("workspace")
    );
    assert_eq!(ok(wrapping, "focus_wrapping Force"), choice("no"));
    assert_eq!(ok(wrapping, "focus_wrapping on"), choice("yes"));
    assert_eq!(
        ok("behavior.mouse_warping", "mouse_warping Container"),
        choice("container")
    );

    // Modifiers by any of their names; `none` leaves the buttons alone.
    let (key, buttons) = (
        "behavior.floating_modifier.key",
        "behavior.floating_modifier.buttons",
    );
    assert_eq!(ok(key, "floating_modifier super"), choice("Mod4"));
    assert_eq!(ok(key, "floating_modifier Alt inverse"), choice("Mod1"));
    assert_eq!(ok(key, "floating_modifier Control normal"), choice("Ctrl"));
    assert_eq!(
        ok(buttons, "floating_modifier Mod4 Inverse"),
        choice("inverse")
    );
    assert_eq!(ok(buttons, "floating_modifier Mod4"), choice("normal"));
    assert_eq!(ok(buttons, "floating_modifier none"), choice("normal"));
    unsupported(key, "floating_modifier Mod5 normal");
    rejected(key, "floating_modifier Hyper");
    rejected(buttons, "floating_modifier Mod4 sideways");

    // Both sides of a size have the same kind of limit.
    let (mode, width, height) = (
        "behavior.floating_maximum_size.mode",
        "behavior.floating_maximum_size.width",
        "behavior.floating_maximum_size.height",
    );
    assert_eq!(ok(mode, "floating_maximum_size -1 x -1"), choice("none"));
    assert_eq!(ok(mode, "floating_maximum_size 0 x 0"), choice("automatic"));
    assert_eq!(
        ok(mode, "floating_maximum_size 800 x 600"),
        choice("custom")
    );
    assert_eq!(
        ok(width, "floating_maximum_size 800 x 600"),
        Value::Integer(800)
    );
    assert_eq!(
        ok(height, "floating_maximum_size 800 x 600"),
        Value::Integer(600)
    );
    assert_eq!(
        ok(width, "floating_maximum_size 0 x 0"),
        Value::Integer(1920)
    );
    unsupported(mode, "floating_maximum_size -1 x 600");
    unsupported(mode, "floating_maximum_size -5 x -5");
    rejected(mode, "floating_maximum_size 800x600");
    rejected(mode, "floating_maximum_size 800 by 600");
    rejected(mode, "floating_maximum_size 800px x 600");

    // Only `for_window [all] inhibit_idle` lines are the toggle's.
    let idle = "behavior.inhibit_idle_fullscreen";
    assert_eq!(
        ok(idle, "for_window [all] inhibit_idle fullscreen"),
        Value::Bool(true)
    );
    assert_eq!(
        ok(idle, "for_window [all] inhibit_idle none"),
        Value::Bool(false)
    );
    unsupported(idle, "for_window [all] inhibit_idle visible");
    rejected(idle, "for_window [all] inhibit_idle always");
    assert_eq!(read(idle, "for_window [all] border pixel 2"), None);
    assert_eq!(
        read(idle, r#"for_window [app_id="mpv"] inhibit_idle fullscreen"#),
        None
    );

    assert_eq!(ok("behavior.xwayland", "xwayland force"), choice("force"));
    assert_eq!(ok("behavior.xwayland", "xwayland false"), choice("disable"));
    assert_eq!(
        ok("behavior.tiling_drag_threshold", "tiling_drag_threshold 20"),
        Value::Integer(20)
    );
    rejected("behavior.tiling_drag_threshold", "tiling_drag_threshold -1");
}

#[test]
fn lines_sway_rejects_or_the_setting_cant_hold_are_errors() {
    let rejected = |key: &str, line: &str| {
        assert!(
            matches!(read(key, line), Some(Err(ReadError::Rejected(_)))),
            "{key}: {line}"
        );
    };
    rejected("behavior.focus_follows_mouse", "focus_follows_mouse Yes");
    rejected(
        "behavior.workspace_layout",
        "workspace_layout tabbed stacking",
    );
    rejected("windows.focused.border", "client.focused #111111 #222222");
    rejected(
        "windows.focused.border",
        "client.focused #111111 #222222 #333333 #444444 #555555 #666666",
    );
    rejected(
        "windows.focused.border",
        "client.focused #111111 #222222 red",
    );
    rejected("windows.gaps.inner", "gaps inner 8em");
    rejected("input.touchpad.pointer_accel", "input * pointer_accel 1.5");
    rejected("input.touchpad.pointer_accel", "input * pointer_accel fast");
    rejected("input.keyboard.repeat_delay", "input * repeat_delay -1");
    rejected("effects.corner_radius", "corner_radius 100");
    rejected("windows.border.style", "default_border Pixel 2");
    rejected("windows.hide_edge_borders", "hide_edge_borders --i3");
    rejected("windows.title_align", "title_align middle");
    rejected(
        "windows.titlebar.padding_horizontal",
        "titlebar_padding -1 4",
    );
    rejected(
        "windows.titlebar.border_thickness",
        "titlebar_border_thickness 2px",
    );
    rejected("effects.blur_passes", "blur_passes 11");
    rejected("effects.blur_noise", "blur_noise 1.5");
    rejected("effects.shadow_offset_x", "shadow_offset 100 0");
    rejected("effects.shadow_offset_x", "shadow_offset 1");
    rejected(
        "effects.animation_duration_ms",
        "animation_duration_ms 6000",
    );
    rejected("input.touchpad.tap", "input * tap");
    // sway accepts it, but the setting's range is narrower.
    assert!(matches!(
        read("input.keyboard.repeat_delay", "input * repeat_delay 70000"),
        Some(Err(ReadError::Unsupported(_)))
    ));
    assert!(matches!(
        read("input.keyboard.repeat_delay", "input * repeat_delay 50"),
        Some(Err(ReadError::Unsupported(_)))
    ));
}

#[test]
fn only_the_settings_own_directive_matches() {
    assert_eq!(read("windows.gaps.inner", "gaps outer 8"), None);
    assert_eq!(read("windows.gaps.inner", "gaps"), None);
    assert!(read("windows.gaps.inner", "gaps INNER 8").is_some());
    assert_eq!(read("input.touchpad.tap", "tap enabled"), None);
    assert_eq!(read("input.touchpad.tap", "bar {\n  tap enabled\n}"), None);
    assert_eq!(read("windows.font", "input * font monospace"), None);
    assert_eq!(read("app.safety_net_timeout", "gaps inner 8"), None);
}

#[test]
fn dependencies_name_an_earlier_setting_of_the_page_with_values_it_can_take() {
    let mut earlier: Vec<&Setting> = Vec::new();
    for setting in registry().iter() {
        if let Some(dependency) = setting.dependency() {
            let other = earlier
                .iter()
                .find(|other| other.key() == dependency.key)
                .unwrap_or_else(|| {
                    panic!(
                        "{} depends on {}, which isn't an earlier setting",
                        setting.key(),
                        dependency.key
                    )
                });
            assert_eq!(other.page(), setting.page(), "{}", setting.key());
            let fits = match (dependency.when, other.kind()) {
                (When::On, Kind::Bool { .. })
                | (When::Above(_), Kind::Integer { .. } | Kind::Decimal { .. })
                | (When::Set, Kind::Text { .. }) => true,
                (When::OneOf(ids) | When::NoneOf(ids), Kind::Choice { choices, .. }) => {
                    !ids.is_empty()
                        && ids
                            .iter()
                            .all(|id| choices.iter().any(|choice| choice.id == *id))
                }
                _ => false,
            };
            assert!(
                fits,
                "{}: {dependency:?} doesn't fit {}",
                setting.key(),
                other.key()
            );
        }
        earlier.push(setting);
    }
}

#[test]
fn a_dependency_holds_for_the_values_it_names() {
    assert!(When::On.holds(&Value::Bool(true)));
    assert!(!When::On.holds(&Value::Bool(false)));
    assert!(When::NoneOf(&["sway"]).holds(&Value::Choice("fixed".to_owned())));
    assert!(!When::NoneOf(&["sway"]).holds(&Value::Choice("sway".to_owned())));
    assert!(When::OneOf(&["pixel"]).holds(&Value::Choice("pixel".to_owned())));
    assert!(!When::OneOf(&["pixel"]).holds(&Value::Choice("none".to_owned())));
    assert!(When::Above(0.0).holds(&Value::Integer(1)));
    assert!(!When::Above(0.0).holds(&Value::Integer(0)));
    assert!(!When::Above(0.0).holds(&Value::Decimal(0.0)));
    // A value of another type never meets it.
    assert!(!When::On.holds(&Value::Integer(1)));
}

#[test]
fn every_setting_has_a_section_and_its_settings_are_together() {
    let mut seen = BTreeSet::new();
    let mut previous = None;
    for setting in registry().iter() {
        let section = (setting.page().id(), setting.section().msgid());
        assert!(!section.1.is_empty(), "{} has no section", setting.key());
        if previous != Some(section) {
            assert!(
                seen.insert(section),
                "{}: section {section:?} is split by another one",
                setting.key()
            );
        }
        previous = Some(section);
    }
}

#[test]
fn sliders_fit_the_values_their_setting_accepts() {
    for setting in registry().iter() {
        let slider = setting.slider();
        let range = match setting.kind() {
            #[expect(clippy::cast_precision_loss, reason = "test ranges are small")]
            Kind::Integer { min, max, .. } => Some((*min as f64, *max as f64)),
            Kind::Decimal { min, max, .. } => Some((*min, *max)),
            _ => None,
        };
        let key = setting.key();
        match (slider, range) {
            (None, None) => {}
            (Some(slider), Some((min, max))) => {
                assert!(min <= slider.min && slider.max <= max, "{key}: {slider:?}");
                assert!(
                    slider.min < slider.max && slider.step > 0.0,
                    "{key}: {slider:?}"
                );
                let steps = (slider.max - slider.min) / slider.step;
                assert!((steps - steps.round()).abs() < 1e-9, "{key}: {slider:?}");
                if matches!(setting.kind(), Kind::Integer { .. }) {
                    assert_eq!(slider.step.fract(), 0.0, "{key}: {slider:?}");
                }
            }
            (slider, _) => panic!("{key}: slider {slider:?} for {:?}", setting.kind()),
        }
    }
    let delay = setting("input.keyboard.repeat_delay").slider().unwrap();
    assert_eq!((delay.min, delay.max), (100.0, 2000.0));
    let radius = setting("effects.corner_radius").slider().unwrap();
    assert_eq!((radius.min, radius.max, radius.step), (0.0, 99.0, 1.0));
}

#[test]
fn the_config_line_shows_the_option_without_the_input_selector() {
    let line = |key: &str, value: Value, device: Option<&str>| {
        let setting = setting(key);
        registry()
            .config_line(setting, &stored(setting, value), device)
            .unwrap()
    };
    assert_eq!(
        line("input.touchpad.tap", Value::Bool(true), None),
        "tap enabled"
    );
    assert_eq!(
        line(
            "input.touchpad.pointer_accel",
            Value::Decimal(0.3),
            Some("1133:16500:Logitech_G305;quoted")
        ),
        "pointer_accel 0.3"
    );
    assert_eq!(
        line(
            "output.scale",
            Value::Decimal(1.5),
            Some("Dell Inc. DELL U2723QE ABC")
        ),
        "scale 1.5"
    );
    assert_eq!(
        line("windows.gaps.inner", Value::Integer(8), None),
        "gaps inner 8"
    );
    assert_eq!(
        line(
            "windows.focused.text",
            Value::Color(Color::rgb(0, 0, 0)),
            None
        ),
        "client.focused #4c7899 #285577 #000000 #2e9ef4 #285577"
    );
    assert!(matches!(
        registry().config_line(setting("app.safety_net_timeout"), &Defaults, None),
        Err(RenderError::NotASwaySetting { .. })
    ));
}

#[test]
fn the_cursor_renders_for_every_seat() {
    let values = BTreeMap::from([
        (
            "cursor.theme".to_owned(),
            Value::Text("Bibata Modern".to_owned()),
        ),
        ("cursor.size".to_owned(), Value::Integer(48)),
        ("cursor.hide".to_owned(), Value::Bool(true)),
        ("cursor.hide_after".to_owned(), Value::Decimal(2.5)),
    ]);
    let line = |key: &str| registry().config_line(setting(key), &values, None).unwrap();
    assert_eq!(line("cursor.size"), r#"xcursor_theme "Bibata Modern" 48"#);
    assert_eq!(line("cursor.hide_after"), "hide_cursor 2500");
    assert_eq!(
        lines(
            setting("cursor.theme"),
            &Value::Text("Adwaita".to_owned()),
            Target::Ipc
        ),
        [r#"seat * xcursor_theme "Adwaita" 24"#]
    );
    // Off sends 0, whatever the seconds.
    assert_eq!(
        lines(setting("cursor.hide"), &Value::Bool(false), Target::Config),
        ["seat * hide_cursor 0"]
    );
    assert_eq!(
        lines(
            setting("cursor.hide_when_typing"),
            &Value::Bool(true),
            Target::Config
        ),
        ["seat * hide_cursor when-typing enable"]
    );
    assert_eq!(
        setting("cursor.theme").check(&Value::Text("a\\b".to_owned())),
        Err(ValueError::NotSwayText(
            crate::command::TextError::Backslash { index: 1 }
        ))
    );
}

#[test]
fn cursor_lines_are_read_as_sway_reads_them() {
    let ok = |key: &str, line: &str| match read(key, line) {
        Some(Ok(value)) => value,
        other => panic!("{key} from {line}: {other:?}"),
    };
    assert_eq!(
        ok("cursor.theme", "seat * xcursor_theme Adwaita"),
        Value::Text("Adwaita".to_owned())
    );
    assert_eq!(
        ok("cursor.size", "seat seat0 xcursor_theme Adwaita"),
        Value::Integer(24)
    );
    assert_eq!(
        ok("cursor.size", "seat * xcursor_theme Adwaita 32"),
        Value::Integer(32)
    );
    assert!(matches!(
        read("cursor.size", "seat * xcursor_theme Adwaita big"),
        Some(Err(ReadError::Rejected(_)))
    ));
    // sway raises a timeout below 100 ms to 100.
    assert_eq!(
        ok("cursor.hide_after", "seat * hide_cursor 20"),
        Value::Decimal(0.1)
    );
    assert_eq!(
        ok("cursor.hide", "seat * hide_cursor 0"),
        Value::Bool(false)
    );
    assert_eq!(
        ok("cursor.hide", "seat * hide_cursor 3000"),
        Value::Bool(true)
    );
    // `hide_cursor when-typing` is another directive.
    assert_eq!(
        read("cursor.hide", "seat * hide_cursor when-typing enable"),
        None
    );
    assert_eq!(
        ok(
            "cursor.hide_when_typing",
            "seat * hide_cursor when-typing enable"
        ),
        Value::Bool(true)
    );
    assert_eq!(
        read("cursor.hide_when_typing", "seat * hide_cursor 3000"),
        None
    );
    // A line in a seat block, and an `input` line, which isn't a seat option.
    let directives = parsed("seat * {\n    xcursor_theme Adwaita 48\n}\n");
    assert_eq!(
        setting("cursor.size").read(&directives[0]),
        Some(Ok(Value::Integer(48)))
    );
    assert_eq!(read("cursor.theme", "input * xcursor_theme Adwaita"), None);
}

#[test]
fn the_cursor_conflicts_only_with_lines_for_every_seat_or_the_default_one() {
    use crate::conflict::{Known, Report};
    use crate::generate::Locations;
    use crate::include::IncludeStatus;
    use crate::sway_config::MemoryFiles;
    use std::path::Path;

    let locations = Locations::new(
        Path::new("/home/me/.config/sway/sway-things"),
        Path::new("/home/me/.local/state/sway-things"),
    );
    let files = MemoryFiles::new().var("HOME", "/home/me").file(
        "/home/me/.config/sway/config",
        "seat * xcursor_theme Adwaita\nseat seat1 xcursor_theme Other\n\
         include ~/.config/sway/sway-things/*.conf\nseat seat0 xcursor_theme Bibata 32\n",
    );
    let status = IncludeStatus::detect(
        Some(Path::new("/home/me/.config/sway/config")),
        &files,
        &locations,
    );
    let report = Report::check(&status, setting("cursor.theme"), None, Known::default()).unwrap();
    let lines: Vec<usize> = report
        .lines()
        .iter()
        .map(crate::conflict::UserLine::line)
        .collect();
    assert_eq!(lines, [1, 4]);
    assert_eq!(
        report.overriding().map(|line| line.value.clone()),
        Some(Ok(Value::Text("Bibata".to_owned())))
    );
}

#[test]
fn a_mapping_to_a_screen_renders_automatic_only_over_ipc() {
    let tablet = setting("input.tablet_tool.map_to_output");
    let automatic = Value::Text(String::new());
    assert_eq!(
        lines(tablet, &automatic, Target::Config),
        Vec::<String>::new()
    );
    assert_eq!(
        lines(tablet, &automatic, Target::Ipc),
        ["input type:tablet_tool map_to_output *"]
    );
    assert_eq!(
        lines(
            setting("input.touch.map_to_output"),
            &Value::Text("eDP-1".to_owned()),
            Target::Config
        ),
        [r#"input type:touch map_to_output "eDP-1""#]
    );
    assert_eq!(
        lines(tablet, &Value::Text("*".to_owned()), Target::Config),
        ["input type:tablet_tool map_to_output *"]
    );
    assert_eq!(
        lines(
            setting("input.tablet_tool.tool_mode"),
            &Value::Choice("relative".to_owned()),
            Target::Config
        ),
        ["input type:tablet_tool tool_mode * relative"]
    );
    // A line for one tool isn't the setting for all tools.
    assert_eq!(
        read(
            "input.tablet_tool.tool_mode",
            "input type:tablet_tool tool_mode pen relative"
        ),
        None
    );
    assert!(tablet.host_by_default());
    assert_eq!(
        crate::paths::Layer::default_for(tablet, None),
        crate::paths::Layer::Host
    );
}

#[test]
fn only_numbers_have_a_unit() {
    for setting in registry().iter().filter(|setting| setting.unit().is_some()) {
        assert!(
            matches!(setting.kind(), Kind::Integer { .. } | Kind::Decimal { .. }),
            "{} has a unit",
            setting.key()
        );
    }
    assert_eq!(
        setting("cursor.hide_after").unit(),
        Some(super::Unit::Seconds)
    );
}

#[test]
fn the_displays_of_the_bar_are_names_sway_can_take() {
    let outputs = setting(super::bar::OUTPUTS);
    let list = |names: &[&str]| Value::List(names.iter().map(|&name| name.to_owned()).collect());
    assert_eq!(
        outputs.check(&list(&["DP-1", "Dell Inc. DELL U2723QE ABC"])),
        Ok(())
    );
    for name in ["", "DP-1\n", "DP\\1"] {
        assert!(
            matches!(
                outputs.check(&list(&["DP-1", name])),
                Err(ValueError::NotSwayText(_))
            ),
            "{name:?}"
        );
    }
}

#[test]
fn font_settings_say_which_fonts_they_take() {
    assert_eq!(setting("look.document_font").font(), Some(Font::Any));
    assert_eq!(setting("look.monospace_font").font(), Some(Font::Monospace));
    assert_eq!(setting(super::look::GTK_THEME).font(), None);
}

#[test]
fn an_opaque_color_takes_no_translucent_one() {
    use std::str::FromStr as _;
    let opaque = Kind::Color {
        default: Color::rgb(0, 0, 0),
        alpha: false,
    };
    let color = |text: &str| Value::Color(Color::from_str(text).unwrap());
    assert_eq!(opaque.check(&color("#112233")), Ok(()));
    assert_eq!(opaque.check(&color("#112233ff")), Ok(()));
    assert_eq!(
        opaque.check(&color("#11223380")),
        Err(ValueError::Translucent)
    );
}

#[test]
fn the_wallpaper_changes_at_most_every_30_days() {
    let interval = setting(super::wallpaper::INTERVAL);
    assert_eq!(interval.check(&Value::Integer(30 * 24 * 60)), Ok(()));
    assert!(interval.check(&Value::Integer(30 * 24 * 60 + 1)).is_err());
}

#[test]
fn only_the_terminal_of_the_default_apps_says_what_it_opens() {
    for kind in super::apps::Kind::ALL {
        let subtitle = setting(kind.key())
            .subtitle()
            .map(|text| text.msgid().to_owned());
        assert_eq!(
            subtitle.is_some(),
            kind == super::apps::Kind::Terminal,
            "{}: {subtitle:?}",
            kind.key()
        );
    }
}

#[test]
fn the_bar_s_font_and_stylesheet_are_checked() {
    let font = setting(super::bar::FONT);
    assert_eq!(font.check(&Value::Text("a".repeat(512))), Ok(()));
    assert_eq!(
        font.check(&Value::Text("a".repeat(513))),
        Err(ValueError::NotAFont)
    );
    let css = setting(super::bar::EXTRA_CSS);
    assert_eq!(css.check(&Value::Text(String::new())), Ok(()));
    assert_eq!(
        css.check(&Value::Text("/home/me/bar.css".to_owned())),
        Ok(())
    );
    assert_eq!(
        css.check(&Value::Text("bar.css".to_owned())),
        Err(ValueError::NotAPath)
    );
}

#[test]
fn the_panel_s_widgets_are_names_swaync_knows() {
    let check = super::notifications::check_widget;
    assert_eq!(check("buttons-grid"), Ok(()));
    assert_eq!(check("menubar#power_menu"), Ok(()));
    for name in ["", "two words", "a#", "a#b#c", "a.b"] {
        assert_eq!(check(name), Err(ValueError::NotAWidget), "{name}");
    }
}

#[test]
fn a_broken_autostart_entry_and_a_font_that_is_none_are_refused() {
    let check = |key: &str, value: Value| setting(key).check(&value);
    assert!(
        check(
            "autostart.entries",
            Value::List(vec!["exec foot".to_owned()])
        )
        .is_ok()
    );
    assert!(check("autostart.entries", Value::List(vec!["foot".to_owned()])).is_err());
    // A font of the notification daemon, and its line of at most 255 characters.
    let font = |text: String| check("notifications.mako.font", Value::Text(text));
    assert_eq!(font("Noto Sans 11".to_owned()), Ok(()));
    assert_eq!(font(" ".to_owned()), Err(ValueError::NotAFont));
    assert_eq!(font("x".repeat(255)), Ok(()));
    assert_eq!(font("x".repeat(256)), Err(ValueError::NotDaemonText));
}

#[test]
fn an_opacity_too_low_to_offer_isnt_read_as_a_value() {
    let read = |line: &str| read("windows.opacity", line);
    assert_eq!(
        read("for_window [all] opacity 0.5"),
        Some(Ok(Value::Decimal(0.5)))
    );
    let Some(Err(ReadError::Unsupported(reason))) = read("for_window [all] opacity 0.05") else {
        panic!("read as a value");
    };
    assert_eq!(reason.english(), "below 0.1: 0.05");
}

#[test]
fn no_setting_takes_escape_codes_or_unexpected_line_breaks() {
    for setting in Registry::builtin().iter() {
        let values = |text: &str| match setting.kind() {
            Kind::Text { .. } => Some(Value::Text(text.to_owned())),
            Kind::List { .. } => Some(Value::List(vec![text.to_owned()])),
            _ => None,
        };
        for text in [
            "x\u{1b}[2Ky",
            "exec foot\u{1b}[A",
            "x\ny",
            "{\"x\":\"\u{7f}\"}",
        ] {
            if let Some(value) = values(text) {
                assert!(
                    setting.check(&value).is_err(),
                    "{}: {text:?}",
                    setting.key()
                );
            }
        }
    }
    assert_eq!(
        Value::Text("a\u{1b}[2K\nb".to_owned()).shown(),
        "a\\u{1b}[2K\\nb"
    );
}

/// The user's config with `lines` before the include line.
fn users_status(lines: &str) -> crate::include::IncludeStatus {
    let main = "/home/me/.config/sway/config";
    let files = crate::sway_config::MemoryFiles::new()
        .var("HOME", "/home/me")
        .file(
            main,
            format!("{lines}\ninclude ~/.config/sway/sway-things/*.conf\n"),
        );
    let locations = crate::paths::Locations::new(
        std::path::Path::new("/home/me/.config/sway/sway-things"),
        std::path::Path::new("/home/me/.local/state/sway-things"),
    );
    crate::include::IncludeStatus::detect(Some(main.as_ref()), &files, &locations)
}

/// Where one line of the user's sets several settings, changing one of them leaves the others as
/// the user has them.
#[test]
fn a_change_keeps_the_neighbors_of_the_user_s_line() {
    let mut groups = 0;
    for (first, mapping) in sway_settings() {
        let group: Vec<&Setting> = registry().group(first).collect();
        let device = instance(first);
        if group.len() < 2 || group[0].key() != first.key() {
            continue;
        }
        groups += 1;
        // The first of the values that isn't the default, and the last to change to.
        let users: BTreeMap<String, Value> = group
            .iter()
            .map(|member| {
                // One under which the others matter, if any does.
                let mut dependencies = group.iter().filter_map(|other| other.dependency());
                if let Some(needed) = dependencies.find(|needed| needed.key == member.key()) {
                    let value = holding(needed.key, needed.when);
                    if value != member.default_value() {
                        return (member.key().to_owned(), value);
                    }
                }
                let mut values = samples(member).into_iter();
                let value = values.find(|value| *value != member.default_value());
                // Texts have no other sample.
                let text = match member.key() {
                    "wallpaper.image" => "/home/me/a.png",
                    // No line of the user's names one.
                    "wallpaper.collection" => "",
                    _ => "Adwaita",
                };
                let value = value.unwrap_or_else(|| Value::Text(text.to_owned()));
                (member.key().to_owned(), value)
            })
            .collect();
        let line: Vec<String> = registry()
            .render(first, &users, device, Target::Config)
            .unwrap()
            .iter()
            .map(|command| command.render(Target::Config).unwrap())
            .collect();
        let status = users_status(&line.join("\n"));
        for changed in &group {
            let dir = tempfile::tempdir().unwrap();
            let paths = crate::paths::Paths::new(dir.path(), dir.path(), "host").unwrap();
            let mut applier = crate::apply::Applier::without_session(
                crate::state::State::load(registry(), paths),
                crate::paths::Locations::new(&dir.path().join("sway"), dir.path()),
                crate::generate::tests::FakeValidator::default(),
                crate::generate::tests::SWAYFX_0_5,
            );
            applier.follow(&status);
            let access = crate::include::WriteAccess::for_tests();
            let set = applier.set(changed.key(), device, changed.default_value(), &access);
            async_io::block_on(set).unwrap();
            for other in group.iter().filter(|other| other.key() != changed.key()) {
                let kept = applier
                    .state()
                    .get(other.key(), device)
                    .cloned()
                    .unwrap_or_else(|| other.default_value());
                assert_eq!(
                    Some(&kept),
                    users.get(other.key()),
                    "{} after {} changed ({})",
                    other.key(),
                    changed.key(),
                    mapping.directive().name,
                );
            }
        }
    }
    assert!(groups >= 9, "{groups} groups");
}

/// Lines that mean the same to sway set a setting to the same value.
#[test]
fn every_spelling_of_a_line_reads_the_same() {
    for (plain, other) in [
        ("default_border pixel 3", "new_window pixel 3"),
        ("default_floating_border none", "new_float none"),
        ("default_border pixel 3", "default_border {\npixel 3\n}"),
        ("smart_borders on", "hide_edge_borders smart"),
        (
            "smart_borders no_gaps",
            "hide_edge_borders --i3 smart_no_gaps",
        ),
        ("focus_wrapping force", "force_focus_wrapping yes"),
        ("focus_wrapping yes", "force_focus_wrapping no"),
        ("gaps inner 4", "GAPS {\ninner 4\n}"),
        (
            "input type:touchpad tap enabled",
            "input type:touchpad {\ntap enabled\n}",
        ),
        (
            "input type:touchpad tap enabled",
            "input {\ntype:touchpad tap enabled\n}",
        ),
        (
            "input type:touchpad tap enabled",
            "input {\ntype:touchpad {\ntap enabled\n}\n}",
        ),
        ("output * scale 2", "output {\n* scale 2\n}"),
        ("seat * hide_cursor 500", "seat * {\nhide_cursor 500\n}"),
        ("set $x 4\ngaps inner $x", "set {\n$x 4\n}\ngaps inner $x"),
    ] {
        let values = |text: &str| -> BTreeMap<&str, Value> {
            let status = users_status(text);
            sway_settings()
                .filter_map(|(setting, _)| {
                    let known = crate::conflict::Known::default();
                    let report = crate::conflict::Report::check(&status, setting, None, known)?;
                    Some((setting.key(), report.user_value()?.value.clone().ok()?))
                })
                .collect()
        };
        let (plain_values, mut other_values) = (values(plain), values(other));
        // `hide_edge_borders` sets two more.
        other_values.retain(|key, _| {
            plain_values.contains_key(key) || !other.starts_with("hide_edge_borders")
        });
        assert!(!plain_values.is_empty(), "{plain}");
        assert_eq!(plain_values, other_values, "{plain} | {other}");
    }
}

/// Those of sway 1.12, `handlers` and `config_handlers` in `sway/commands.c`.
const CONFIG_COMMANDS: &[&str] = &[
    "assign",
    "bar",
    "bindcode",
    "bindgesture",
    "bindswitch",
    "bindsym",
    "client.background",
    "client.focused",
    "client.focused_inactive",
    "client.focused_tab_title",
    "client.placeholder",
    "client.unfocused",
    "client.urgent",
    "default_border",
    "default_floating_border",
    "default_orientation",
    "exec",
    "exec_always",
    "floating_maximum_size",
    "floating_minimum_size",
    "floating_modifier",
    "focus",
    "focus_follows_mouse",
    "focus_on_window_activation",
    "focus_wrapping",
    "font",
    "for_window",
    "force_display_urgency_hint",
    "force_focus_wrapping",
    "fullscreen",
    "gaps",
    "hide_edge_borders",
    "include",
    "input",
    "mode",
    "mouse_warping",
    "new_float",
    "new_window",
    "no_focus",
    "output",
    "popup_during_fullscreen",
    "primary_selection",
    "seat",
    "set",
    "show_marks",
    "smart_borders",
    "smart_gaps",
    "swaybg_command",
    "swaynag_command",
    "tiling_drag",
    "tiling_drag_threshold",
    "title_align",
    "titlebar_border_thickness",
    "titlebar_padding",
    "unbindcode",
    "unbindgesture",
    "unbindswitch",
    "unbindsym",
    "workspace",
    "workspace_auto_back_and_forth",
    "workspace_layout",
    "xwayland",
];

/// Read elsewhere (bindings, the bar, workspaces), or not a setting of the session.
const NO_SETTINGS: &[&str] = &[
    "assign",
    "bar",
    "bindcode",
    "bindgesture",
    "bindswitch",
    "bindsym",
    "client.background",
    "client.placeholder",
    "exec_always",
    "focus",
    "force_display_urgency_hint",
    "fullscreen",
    "include",
    "mode",
    "no_focus",
    "primary_selection",
    "set",
    "show_marks",
    "swaybg_command",
    "swaynag_command",
    "unbindcode",
    "unbindgesture",
    "unbindswitch",
    "unbindsym",
];

/// Every command sway takes in its config is a setting, decides one, or is listed here as
/// neither. A new one of sway goes into the list of all.
#[test]
fn every_command_of_a_config_is_known() {
    let settings: BTreeSet<String> = registry()
        .iter()
        .flat_map(Setting::directives)
        .map(|directive| match directive.block {
            Block::Top => directive.name.to_lowercase(),
            block => format!("{block:?}").to_lowercase(),
        })
        .collect();
    let unknown: Vec<&&str> = CONFIG_COMMANDS
        .iter()
        .filter(|name| !settings.contains(**name) && !NO_SETTINGS.contains(name))
        .collect();
    assert_eq!(unknown, Vec::<&&str>::new());
    let twice: Vec<&&str> = NO_SETTINGS
        .iter()
        .filter(|name| settings.contains(**name) || !CONFIG_COMMANDS.contains(name))
        .collect();
    assert_eq!(twice, Vec::<&&str>::new());
}

#[test]
fn a_printed_list_can_be_read_again() {
    let kind = Kind::List { default: &[] };
    for items in [
        &["us", "de"][..],
        &["", "nodeadkeys"],
        &["Mod4+x exec a, b", "Mod4+y kill"],
        &["[class=\"x\"] kill"],
        &["last", ""],
        &[" blank "],
        &[],
    ] {
        let value = list(items);
        assert_eq!(kind.parse(&value.to_string()), Ok(value));
    }
    assert_eq!(list(&["us", "de"]).to_string(), "us,de");
}

/// A risky setting is sent alone, without the values the user's line has for others of the same
/// directive: so it may not share one.
#[test]
fn no_risky_setting_shares_its_line() {
    let registry = Registry::builtin();
    let sharing: Vec<&str> = registry
        .settings
        .iter()
        .filter(|setting| setting.apply() == Apply::Risky && registry.group(setting).count() > 1)
        .map(Setting::key)
        .collect();
    assert_eq!(sharing, Vec::<&str>::new());
}
