// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use tempfile::TempDir;

use super::file::SettingsFile;
use super::{ChangedKey, Changes, ProblemKind, State, StateError};
use crate::command::{Color, Target};
use crate::include::WriteAccess;
use crate::paths::{Layer, Paths};
use crate::registry::{Page, Registry, Setting, Value, ValueError, Values};

const TOUCHPAD: &str = "1267:12377:ELAN1300:00_04F3:3059_Touchpad";
const TAP: &str = "input.touchpad.tap";
const GAPS: &str = "windows.gaps.inner";

/// A config directory with the given contents of the shared file and the host overlay.
struct Fixture {
    dir: TempDir,
    state_dir: TempDir,
}

impl Fixture {
    fn new(shared: Option<&str>, host: Option<&str>) -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
            state_dir: tempfile::tempdir().unwrap(),
        };
        if let Some(shared) = shared {
            fs::write(fixture.path(Layer::Shared), shared).unwrap();
        }
        if let Some(host) = host {
            fs::create_dir(fixture.dir.path().join("settings.d")).unwrap();
            fs::write(fixture.path(Layer::Host), host).unwrap();
        }
        fixture
    }

    fn paths(&self) -> Paths {
        Paths::new(self.dir.path(), self.state_dir.path(), "laptop").unwrap()
    }

    fn path(&self, layer: Layer) -> std::path::PathBuf {
        self.paths().path(layer).to_owned()
    }

    fn load(&self) -> State {
        State::load(Registry::builtin(), self.paths())
    }

    fn text(&self, layer: Layer) -> String {
        fs::read_to_string(self.path(layer)).unwrap()
    }
}

fn problems(state: &State) -> Vec<(Layer, ProblemKind)> {
    state
        .problems()
        .into_iter()
        .map(|problem| (problem.layer, problem.kind))
        .collect()
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn missing_files_are_an_empty_state() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    assert_eq!(state.problems(), []);
    assert!(state.entries().is_empty());
    assert_eq!(state.get(TAP, None), None);
    assert!(!state.is_dirty());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(file_names(fixture.dir.path()), Vec::<String>::new());
}

#[test]
fn the_overlay_overrides_key_by_key() {
    let fixture = Fixture::new(
        Some("version = 1\n[input.touchpad]\ntap = true\npointer_accel = 0.5\n"),
        Some("version = 1\n[input.touchpad]\ntap = false\n[windows.gaps]\ninner = 4\n"),
    );
    let state = fixture.load();
    assert_eq!(state.problems(), []);
    assert_eq!(state.get(TAP, None), Some(&Value::Bool(false)));
    assert_eq!(state.layer(TAP, None), Some(Layer::Host));
    assert_eq!(
        state.get("input.touchpad.pointer_accel", None),
        Some(&Value::Decimal(0.5))
    );
    assert_eq!(
        state.layer("input.touchpad.pointer_accel", None),
        Some(Layer::Shared)
    );
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(4)));
    assert_eq!(state.get("windows.font", None), None);
    assert_eq!(state.layer("windows.font", None), None);

    let entries: Vec<_> = state
        .entries()
        .into_iter()
        .map(|entry| (entry.setting.key(), entry.device, entry.layer))
        .collect();
    assert_eq!(
        entries,
        [
            ("input.touchpad.pointer_accel", None, Layer::Shared),
            (TAP, None, Layer::Host),
            (GAPS, None, Layer::Host),
        ]
    );
}

#[test]
fn every_value_type_loads() {
    let fixture = Fixture::new(
        Some(
            r##"
[input.touchpad]
tap = true
pointer_accel = 1

[input.keyboard]
repeat_delay = 300
xkb_layout = ["us", "de"]

[windows]
font = "Inter 11"
focused.child_border = "#3B6E4Fcc"

[behavior]
focus_follows_mouse = "always"
"##,
        ),
        None,
    );
    let state = fixture.load();
    assert_eq!(state.problems(), []);
    let get = |key| state.get(key, None).cloned();
    assert_eq!(get(TAP), Some(Value::Bool(true)));
    // A whole number is fine for a decimal setting.
    assert_eq!(
        get("input.touchpad.pointer_accel"),
        Some(Value::Decimal(1.0))
    );
    assert_eq!(
        get("input.keyboard.repeat_delay"),
        Some(Value::Integer(300))
    );
    assert_eq!(
        get("input.keyboard.xkb_layout"),
        Some(Value::List(vec!["us".to_owned(), "de".to_owned()]))
    );
    assert_eq!(
        get("windows.font"),
        Some(Value::Text("Inter 11".to_owned()))
    );
    assert_eq!(
        get("windows.focused.child_border"),
        Some(Value::Color(Color::rgba(0x3b, 0x6e, 0x4f, 0xcc)))
    );
    assert_eq!(
        get("behavior.focus_follows_mouse"),
        Some(Value::Choice("always".to_owned()))
    );
}

#[test]
fn unknown_keys_and_invalid_values_are_reported_and_the_rest_loads() {
    let fixture = Fixture::new(
        Some(
            r##"
version = 1
theme = "red"

[input.touchpad]
tap = "yes"
pointer_accel = 1.5
natural = true

[input.keyboard]
repeat_delay = 300
xkb_layout = ["us", 3]

[windows.focused]
border = "blue"
text = "#ffffff"

[behavior]
focus_follows_mouse = "sometimes"

[effects]
corner_radius = 100

[nothing]
"##,
        ),
        None,
    );
    let state = fixture.load();
    let unknown = |key: &str| {
        (
            Layer::Shared,
            ProblemKind::UnknownKey {
                key: key.to_owned(),
                device: None,
            },
        )
    };
    let invalid = |key, error| {
        (
            Layer::Shared,
            ProblemKind::InvalidValue {
                key,
                device: None,
                error,
            },
        )
    };
    let wrong_type = |expected, found| ValueError::WrongType { expected, found };
    let found = problems(&state);
    let focus_choices = match &found[6].1 {
        ProblemKind::InvalidValue {
            error: ValueError::UnknownChoice { choices },
            ..
        } => *choices,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        found,
        [
            unknown("theme"),
            invalid(TAP, wrong_type("boolean", "string")),
            invalid(
                "input.touchpad.pointer_accel",
                ValueError::DecimalOutOfRange {
                    min: -1.0,
                    max: 1.0
                }
            ),
            unknown("input.touchpad.natural"),
            invalid("input.keyboard.xkb_layout", wrong_type("list", "array")),
            invalid("windows.focused.border", ValueError::NotAColor),
            invalid(
                "behavior.focus_follows_mouse",
                ValueError::UnknownChoice {
                    choices: focus_choices
                }
            ),
            invalid(
                "effects.corner_radius",
                ValueError::IntegerOutOfRange { min: 0, max: 99 }
            ),
            unknown("nothing"),
        ]
    );
    assert_eq!(
        state.problems()[1].to_string(),
        format!(
            "{}: input.touchpad.tap: expected a boolean value, found a string value",
            fixture.path(Layer::Shared).display()
        )
    );

    // An invalid value counts as not stored.
    assert_eq!(state.get(TAP, None), None);
    assert_eq!(
        state.get("input.keyboard.repeat_delay", None),
        Some(&Value::Integer(300))
    );
    assert_eq!(
        state.get("windows.focused.text", None),
        Some(&Value::Color(Color::rgb(0xff, 0xff, 0xff)))
    );
}

#[test]
fn a_list_keeps_the_items_that_fit_when_one_is_refused() {
    use crate::registry::environment::{VARIABLES, VariableError};

    let fixture = Fixture::new(
        Some(
            r#"
version = 1

[environment]
variables = ["EDITOR=vi", "HOME=/tmp", "PAGER=less"]
"#,
        ),
        None,
    );
    let state = fixture.load();
    assert_eq!(
        problems(&state),
        [(
            Layer::Shared,
            ProblemKind::InvalidValue {
                key: VARIABLES,
                device: None,
                error: ValueError::NotAVariable(VariableError::Session),
            }
        )]
    );
    assert_eq!(
        state.get(VARIABLES, None).cloned(),
        Some(Value::List(vec![
            "EDITOR=vi".to_owned(),
            "PAGER=less".to_owned()
        ]))
    );
}

#[test]
fn device_tables_hold_per_device_values() {
    let fixture = Fixture::new(
        Some("[input.touchpad]\ntap = true\npointer_accel = 0.2\n"),
        Some(&format!(
            r#"
[device."{TOUCHPAD}".input.touchpad]
tap = false

[device."{TOUCHPAD}".windows.gaps]
inner = 3

[device.touchpad.input.touchpad]
tap = false

[device]
"1:2:x" = 5
"#
        )),
    );
    let state = fixture.load();
    assert_eq!(
        problems(&state),
        [
            (
                Layer::Host,
                ProblemKind::NotPerDevice {
                    key: GAPS,
                    device: TOUCHPAD.to_owned()
                }
            ),
            (
                Layer::Host,
                ProblemKind::InvalidDevice {
                    device: "touchpad".to_owned()
                }
            ),
            (
                Layer::Host,
                ProblemKind::InvalidDevice {
                    device: "1:2:x".to_owned()
                }
            ),
        ]
    );
    assert_eq!(state.get(TAP, None), Some(&Value::Bool(true)));
    assert_eq!(state.get(TAP, Some(TOUCHPAD)), Some(&Value::Bool(false)));
    assert_eq!(state.layer(TAP, Some(TOUCHPAD)), Some(Layer::Host));
    // Only what is stored for the device itself.
    assert_eq!(
        state.get("input.touchpad.pointer_accel", Some(TOUCHPAD)),
        None
    );

    let entries: Vec<_> = state
        .entries()
        .into_iter()
        .map(|entry| (entry.setting.key(), entry.device))
        .collect();
    assert_eq!(
        entries,
        [
            ("input.touchpad.pointer_accel", None),
            (TAP, None),
            (TAP, Some(TOUCHPAD)),
        ]
    );
}

#[test]
fn display_tables_hold_per_output_values() {
    const DELL: &str = "Dell Inc. DELL U2723QE ABC";
    let fixture = Fixture::new(
        Some("[output]\nscale = 2.0\n"),
        Some(&format!(
            r#"
[display."{DELL}".output]
scale = 1.5
position = "1920,0"

[display."{DELL}".input.touchpad]
tap = true

[display."*".output]
scale = 1.0

[device."{TOUCHPAD}".output]
scale = 1.0

[display]
"DP-1" = 5
"#
        )),
    );
    let state = fixture.load();
    assert_eq!(
        problems(&state),
        [
            (
                Layer::Host,
                ProblemKind::NotPerDevice {
                    key: "output.scale",
                    device: TOUCHPAD.to_owned()
                }
            ),
            (
                Layer::Host,
                ProblemKind::NotPerOutput {
                    key: TAP,
                    output: DELL.to_owned()
                }
            ),
            (
                Layer::Host,
                ProblemKind::InvalidOutput {
                    output: "*".to_owned()
                }
            ),
            (
                Layer::Host,
                ProblemKind::InvalidOutput {
                    output: "DP-1".to_owned()
                }
            ),
        ]
    );
    // The value for every output, and the one of a single output.
    assert_eq!(state.get("output.scale", None), Some(&Value::Decimal(2.0)));
    assert_eq!(
        state.get("output.scale", Some(DELL)),
        Some(&Value::Decimal(1.5))
    );
    assert_eq!(
        state.values(Some("DP-4")).get("output.scale"),
        Some(&Value::Decimal(2.0))
    );

    // A new value for an output goes below `display` in the host overlay.
    let mut state = fixture.load();
    state
        .set("output.scale", Some("DP-4"), Value::Decimal(1.25), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(
        fixture
            .text(Layer::Host)
            .contains("[display.DP-4.output]\nscale = 1.25\n"),
        "{}",
        fixture.text(Layer::Host)
    );
    assert!(state.reset("output.scale", Some("DP-4")).unwrap());
    assert_eq!(state.get("output.scale", Some("DP-4")), None);
    assert!(matches!(
        state.set("output.scale", Some("*"), Value::Decimal(1.0), None),
        Err(StateError::InvalidDevice { .. })
    ));
    assert!(matches!(
        state.set(TAP, Some(DELL), Value::Bool(true), None),
        Err(StateError::InvalidDevice { .. })
    ));
}

#[test]
fn a_position_mode_or_switch_is_only_for_one_display() {
    let fixture = Fixture::new(
        Some("[output]\nposition = \"0,0\"\nscale = 2.0\nenabled = false\n"),
        None,
    );
    let mut state = fixture.load();
    assert_eq!(
        problems(&state),
        [
            (
                Layer::Shared,
                ProblemKind::OneAtATime {
                    key: "output.position"
                }
            ),
            (
                Layer::Shared,
                ProblemKind::OneAtATime {
                    key: "output.enabled"
                }
            ),
        ]
    );
    // The scale for every display still loads.
    assert_eq!(state.get("output.scale", None), Some(&Value::Decimal(2.0)));
    for key in ["output.position", "output.mode", "output.enabled"] {
        let value = match key {
            "output.enabled" => Value::Bool(false),
            _ => Value::Text(String::new()),
        };
        assert!(
            matches!(
                state.set(key, None, value.clone(), None),
                Err(StateError::OneAtATime { .. })
            ),
            "{key}"
        );
        state.set(key, Some("DP-4"), value, None).unwrap();
    }
}

#[test]
fn collection_tables_hold_the_settings_of_a_collection() {
    const PICTURES: &str = "collection.pictures";
    const ORDER: &str = "collection.order";
    let fixture = Fixture::new(
        Some(
            r#"
[collection.Nature]
pictures = ["~/Pictures/Nature", "~/Pictures/lake.jpg"]
order = "in_order"

[collection." spaced "]
order = "shuffle"

[collection.Cities]
image = "~/a.png"
"#,
        ),
        None,
    );
    let mut state = fixture.load();
    assert_eq!(
        problems(&state),
        [
            (
                Layer::Shared,
                ProblemKind::InvalidCollection {
                    collection: " spaced ".to_owned()
                }
            ),
            (
                Layer::Shared,
                ProblemKind::UnknownKey {
                    key: "collection.image".to_owned(),
                    device: Some("Cities".to_owned())
                }
            ),
        ]
    );
    assert_eq!(
        state.get(PICTURES, Some("Nature")).cloned(),
        Some(Value::List(vec![
            "~/Pictures/Nature".to_owned(),
            "~/Pictures/lake.jpg".to_owned()
        ]))
    );
    assert_eq!(
        state.get(ORDER, Some("Nature")).cloned(),
        Some(Value::Choice("in_order".to_owned()))
    );

    // A collection's settings are shared, and always for one collection.
    let setting = Registry::builtin().get(ORDER).unwrap();
    assert_eq!(Layer::default_for(setting, Some("Space")), Layer::Shared);
    assert!(matches!(
        state.set(ORDER, None, Value::Choice("shuffle".to_owned()), None),
        Err(StateError::NoCollection { .. })
    ));
    assert!(matches!(
        state.set(ORDER, Some(""), Value::Choice("shuffle".to_owned()), None),
        Err(StateError::InvalidCollection { .. })
    ));
    state
        .set(
            ORDER,
            Some("Space"),
            Value::Choice("shuffle".to_owned()),
            None,
        )
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(
        fixture
            .text(Layer::Shared)
            .contains("\n[collection.Space]\norder = \"shuffle\"\n"),
        "{}",
        fixture.text(Layer::Shared)
    );
    assert!(state.reset(ORDER, Some("Space")).unwrap());
    assert_eq!(state.get(ORDER, Some("Space")), None);
}

#[test]
fn workspace_tables_hold_the_gaps_of_a_workspace() {
    const INNER: &str = "workspace.gaps.inner";
    let fixture = Fixture::new(
        Some(
            r#"
[workspace."3: mail".gaps]
inner = 12
outer = -4

[workspace.output.gaps]
inner = 1

[workspace.4.windows.gaps]
inner = 2
"#,
        ),
        None,
    );
    let mut state = fixture.load();
    assert_eq!(
        problems(&state),
        [
            (
                Layer::Shared,
                ProblemKind::InvalidWorkspace {
                    workspace: "output".to_owned()
                }
            ),
            (
                Layer::Shared,
                ProblemKind::UnknownKey {
                    key: "workspace.windows.gaps.inner".to_owned(),
                    device: Some("4".to_owned())
                }
            ),
        ]
    );
    assert_eq!(
        state.get(INNER, Some("3: mail")).cloned(),
        Some(Value::Integer(12))
    );
    assert_eq!(
        state.get("workspace.gaps.outer", Some("3: mail")).cloned(),
        Some(Value::Integer(-4))
    );

    // A workspace's gaps are shared, and always for one workspace.
    let setting = Registry::builtin().get(INNER).unwrap();
    assert_eq!(Layer::default_for(setting, Some("5")), Layer::Shared);
    assert!(matches!(
        state.set(INNER, None, Value::Integer(8), None),
        Err(StateError::NoWorkspace { .. })
    ));
    assert!(matches!(
        state.set(INNER, Some("gaps"), Value::Integer(8), None),
        Err(StateError::InvalidWorkspace { .. })
    ));
    state
        .set(INNER, Some("5"), Value::Integer(8), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(
        fixture
            .text(Layer::Shared)
            .contains("\n[workspace.5.gaps]\ninner = 8\n"),
        "{}",
        fixture.text(Layer::Shared)
    );
    assert!(state.reset(INNER, Some("5")).unwrap());
    assert_eq!(state.get(INNER, Some("5")), None);
}

#[test]
fn app_tables_hold_the_rules_of_an_app() {
    const OPACITY: &str = "app_rule.opacity";
    let fixture = Fixture::new(
        Some(
            r#"
[app]
safety_net_timeout = 20

[app_rule.foot]
opacity = 0.85

[app_rule."org.gnome.Nautilus"]
opacity = 0.05
"#,
        ),
        None,
    );
    let mut state = fixture.load();
    assert_eq!(
        problems(&state),
        [(
            Layer::Shared,
            ProblemKind::InvalidValue {
                key: OPACITY,
                device: Some("org.gnome.Nautilus".to_owned()),
                error: ValueError::DecimalOutOfRange { min: 0.1, max: 1.0 },
            }
        )]
    );
    assert_eq!(
        state.get(OPACITY, Some("foot")).cloned(),
        Some(Value::Decimal(0.85))
    );
    // The preferences of Sway Things stay in `app`.
    assert_eq!(
        state.get("app.safety_net_timeout", None).cloned(),
        Some(Value::Integer(20))
    );
    assert!(matches!(
        state.set(OPACITY, None, Value::Decimal(0.9), None),
        Err(StateError::NoApp { .. })
    ));
    assert!(matches!(
        state.set(OPACITY, Some(""), Value::Decimal(0.9), None),
        Err(StateError::InvalidApp { .. })
    ));
    state
        .set(OPACITY, Some("kitty"), Value::Decimal(0.9), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(
        fixture
            .text(Layer::Shared)
            .contains("\n[app_rule.kitty]\nopacity = 0.9\n"),
        "{}",
        fixture.text(Layer::Shared)
    );
}

/// Settings whose keys start like the tables of collections, workspaces and apps but that hold
/// one value for the whole session. The built-in registry has none of these.
static GLOBAL_UNDER_A_TABLE_NAME: LazyLock<Registry> = LazyLock::new(|| {
    Registry::new(
        ["collection.global", "workspace.global", "app_rule.global"]
            .map(|key| Setting::toggle(key, Page::Workspaces, false).build())
            .into(),
    )
});

#[test]
fn a_setting_in_a_table_of_another_kind_names_that_table() {
    let file = SettingsFile::parse(
        r#"
[collection.Nature]
global = true

[workspace."3: mail"]
global = true

[app_rule.foot]
global = true
"#,
        &GLOBAL_UNDER_A_TABLE_NAME,
    );
    assert_eq!(
        file.problems(),
        [
            ProblemKind::NotPerCollection {
                key: "collection.global",
                collection: "Nature".to_owned(),
            },
            ProblemKind::NotPerWorkspace {
                key: "workspace.global",
                workspace: "3: mail".to_owned(),
            },
            ProblemKind::NotPerApp {
                key: "app_rule.global",
                app: "foot".to_owned(),
            },
        ]
    );
    assert!(file.values().is_empty() && file.devices().is_empty());
}

#[test]
fn values_render_through_the_registry() {
    let fixture = Fixture::new(
        Some("[input.touchpad]\ntap = true\n[windows.focused]\nchild_border = \"#3b6e4f\"\n"),
        Some(&format!(
            "[device.\"{TOUCHPAD}\".input.touchpad]\ntap = false\n"
        )),
    );
    let state = fixture.load();
    let registry = Registry::builtin();
    let render = |key: &str, device: Option<&str>| {
        registry
            .render(
                registry.get(key).unwrap(),
                &state.values(device),
                device,
                Target::Config,
            )
            .unwrap()
            .iter()
            .map(|command| command.render(Target::Config).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(render(TAP, None), ["input type:touchpad tap enabled"]);
    assert_eq!(
        render(TAP, Some(TOUCHPAD)),
        [format!("input \"{TOUCHPAD}\" tap disabled")]
    );
    assert_eq!(
        render("windows.focused.border", None),
        ["client.focused #4c7899 #285577 #ffffff #2e9ef4 #3b6e4f"]
    );
    // A device without a value of its own shows the value of its type.
    let other = "1:1:Other_Touchpad";
    assert_eq!(state.values(Some(other)).get(TAP), Some(&Value::Bool(true)));
}

#[test]
fn a_file_of_another_version_is_reported_and_left_alone() {
    for (text, found) in [
        ("version = 2\n[input.touchpad]\ntap = true\n", "2"),
        ("version = \"1\"\n", "\"1\""),
        ("version = 0\n", "0"),
    ] {
        let fixture = Fixture::new(Some(text), None);
        let mut state = fixture.load();
        assert_eq!(
            problems(&state),
            [(
                Layer::Shared,
                ProblemKind::UnsupportedVersion {
                    found: found.to_owned()
                }
            )]
        );
        assert_eq!(state.get(TAP, None), None);
        assert!(matches!(
            state.set(TAP, None, Value::Bool(false), None),
            Err(StateError::Unusable { path }) if path == fixture.path(Layer::Shared)
        ));
        // The overlay still works.
        state
            .set(TAP, None, Value::Bool(false), Some(Layer::Host))
            .unwrap();
        state.save(&WriteAccess::for_tests()).unwrap();
        assert_eq!(fixture.text(Layer::Shared), text);
        assert_eq!(
            fixture.text(Layer::Host),
            "version = 1\n\n[input.touchpad]\ntap = false\n"
        );
    }
}

#[test]
fn a_file_with_a_syntax_error_is_reported_and_left_alone() {
    let text = "[input.touchpad\ntap = true\n";
    let fixture = Fixture::new(None, Some(text));
    let mut state = fixture.load();
    let found = problems(&state);
    assert!(
        matches!(
            &found[..],
            [(Layer::Host, ProblemKind::Syntax { message })] if message.contains("line 1")
        ),
        "{found:?}"
    );
    assert!(matches!(
        state.set(TAP, Some(TOUCHPAD), Value::Bool(true), None),
        Err(StateError::Unusable { .. })
    ));
    assert!(!state.is_dirty());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(fixture.text(Layer::Host), text);
}

#[test]
fn a_new_value_goes_to_the_file_of_its_scope() {
    let registry = Registry::builtin();
    let default = |key: &str, device| Layer::default_for(registry.get(key).unwrap(), device);
    assert_eq!(default(GAPS, None), Layer::Shared);
    assert_eq!(default(TAP, None), Layer::Shared);
    assert_eq!(default(TAP, Some(TOUCHPAD)), Layer::Host);

    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.set(TAP, None, Value::Bool(true), None).unwrap();
    state
        .set(TAP, Some(TOUCHPAD), Value::Bool(false), None)
        .unwrap();
    assert!(state.is_dirty());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(!state.is_dirty());
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[windows.gaps]\ninner = 8\n\n[input.touchpad]\ntap = true\n"
    );
    assert_eq!(
        fixture.text(Layer::Host),
        format!("version = 1\n\n[device.\"{TOUCHPAD}\".input.touchpad]\ntap = false\n")
    );
    assert_eq!(
        file_names(fixture.dir.path()),
        ["settings.d", "settings.toml"]
    );
    assert_eq!(
        file_names(&fixture.dir.path().join("settings.d")),
        ["laptop.toml"]
    );

    // What was saved loads again.
    let reloaded = fixture.load();
    assert_eq!(reloaded.problems(), []);
    assert_eq!(reloaded.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(reloaded.get(TAP, Some(TOUCHPAD)), Some(&Value::Bool(false)));
}

#[test]
fn a_wallpaper_for_every_display_is_shared_and_one_for_a_display_this_machines() {
    const IMAGE: &str = "wallpaper.image";
    const LAPTOP: &str = "eDP-1";
    let registry = Registry::builtin();
    let default = |key: &str, device| Layer::default_for(registry.get(key).unwrap(), device);
    assert_eq!(default(IMAGE, None), Layer::Shared);
    assert_eq!(default(IMAGE, Some(LAPTOP)), Layer::Host);
    // The scale of every display fits this machine's displays.
    assert_eq!(default("output.scale", None), Layer::Host);

    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    let text = |path: &str| Value::Text(path.to_owned());
    state.set(IMAGE, None, text("~/a.png"), None).unwrap();
    state
        .set(IMAGE, Some(LAPTOP), text("~/b.png"), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[wallpaper]\nimage = \"~/a.png\"\n"
    );
    assert_eq!(
        fixture.text(Layer::Host),
        "version = 1\n\n[display.eDP-1.wallpaper]\nimage = \"~/b.png\"\n"
    );
    let reloaded = fixture.load();
    assert_eq!(reloaded.problems(), []);
    assert_eq!(reloaded.get(IMAGE, None), Some(&text("~/a.png")));
    assert_eq!(reloaded.get(IMAGE, Some(LAPTOP)), Some(&text("~/b.png")));
}

#[test]
fn app_preferences_are_stored_under_app() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    state
        .set("app.show_directives", None, Value::Bool(true), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[app]\nshow_directives = true\n"
    );
}

#[test]
fn a_changed_value_stays_in_its_file() {
    let fixture = Fixture::new(
        Some("version = 1\n[input.touchpad]\ntap = true\n"),
        Some("version = 1\n[windows.gaps]\ninner = 4\n"),
    );
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(6), None).unwrap();
    state.set(TAP, None, Value::Bool(false), None).unwrap();
    assert_eq!(state.layer(GAPS, None), Some(Layer::Host));
    assert_eq!(state.layer(TAP, None), Some(Layer::Shared));
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Host),
        "version = 1\n[windows.gaps]\ninner = 6\n"
    );
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n[input.touchpad]\ntap = false\n"
    );
}

#[test]
fn this_machine_only_moves_the_value() {
    let fixture = Fixture::new(Some("version = 1\n[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    assert!(state.move_to(GAPS, None, Layer::Host).unwrap());
    assert_eq!(state.layer(GAPS, None), Some(Layer::Host));
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(4)));
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(fixture.text(Layer::Shared), "version = 1\n");
    assert_eq!(
        fixture.text(Layer::Host),
        "version = 1\n\n[windows.gaps]\ninner = 4\n"
    );

    assert!(state.move_to(GAPS, None, Layer::Shared).unwrap());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[windows.gaps]\ninner = 4\n"
    );
    assert_eq!(fixture.text(Layer::Host), "version = 1\n");
    assert!(!state.move_to(TAP, None, Layer::Host).unwrap());
    assert!(!state.is_dirty());
}

#[test]
fn a_value_for_the_shared_file_replaces_the_one_in_the_overlay() {
    let fixture = Fixture::new(
        Some("[windows.gaps]\ninner = 4\n"),
        Some("[windows.gaps]\ninner = 6\n"),
    );
    let mut state = fixture.load();
    state
        .set(GAPS, None, Value::Integer(8), Some(Layer::Shared))
        .unwrap();
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(state.layer(GAPS, None), Some(Layer::Shared));
    // A value for the overlay leaves the shared one for the other machines.
    state
        .set(GAPS, None, Value::Integer(2), Some(Layer::Host))
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[windows.gaps]\ninner = 8\n"
    );
    assert_eq!(
        fixture.text(Layer::Host),
        "version = 1\n\n[windows.gaps]\ninner = 2\n"
    );
}

#[test]
fn reset_removes_the_key_from_both_files() {
    let fixture = Fixture::new(
        Some("version = 1\n\n[windows.gaps]\ninner = 4\n\n[windows.focused]\ntext = \"#000000\"\n"),
        Some(&format!(
            "version = 1\n\n[windows.gaps]\ninner = \"wide\"\n\n[device.\"{TOUCHPAD}\".input.touchpad]\ntap = true\n"
        )),
    );
    let mut state = fixture.load();
    assert_eq!(state.problems().len(), 1);
    assert!(state.reset(GAPS, None).unwrap());
    assert!(state.reset(TAP, Some(TOUCHPAD)).unwrap());
    assert!(!state.reset(TAP, None).unwrap());
    assert_eq!(state.problems(), []);
    assert_eq!(state.get(GAPS, None), None);
    assert!(state.entries().iter().all(|entry| entry.device.is_none()));
    state.save(&WriteAccess::for_tests()).unwrap();
    // Tables that are empty now go away too.
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n\n[windows.focused]\ntext = \"#000000\"\n"
    );
    assert_eq!(fixture.text(Layer::Host), "version = 1\n");
}

#[test]
fn hand_edited_files_keep_their_comments_order_and_unknown_keys() {
    let text = r##"# My sway settings, shared between laptop and desktop.

[windows.gaps]
inner = 4 # roomy

# Colors from my theme
[windows.focused]
child_border = "#3b6e4f"
text = "#ffffff"   # keep readable

[input]
touchpad.tap = true
keyboard = { repeat_delay = 300 }

[future]
setting = "kept"
"##;
    let fixture = Fixture::new(Some(text), None);
    let mut state = fixture.load();
    assert_eq!(state.problems().len(), 1);
    assert_eq!(state.get(TAP, None), Some(&Value::Bool(true)));
    assert_eq!(
        state.get("input.keyboard.repeat_delay", None),
        Some(&Value::Integer(300))
    );

    // Nothing changed: nothing is written, not even the version.
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(fixture.text(Layer::Shared), text);

    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state
        .set(
            "windows.focused.text",
            None,
            Value::Color(Color::rgb(0xee, 0xee, 0xee)),
            None,
        )
        .unwrap();
    state.set(TAP, None, Value::Bool(false), None).unwrap();
    state
        .set(
            "input.keyboard.repeat_delay",
            None,
            Value::Integer(250),
            None,
        )
        .unwrap();
    state.reset("windows.focused.child_border", None).unwrap();
    state
        .set(
            "windows.font",
            None,
            Value::Text("Inter 11".to_owned()),
            None,
        )
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        r##"# My sway settings, shared between laptop and desktop.
version = 1

[windows]
font = "Inter 11"

[windows.gaps]
inner = 8 # roomy

# Colors from my theme
[windows.focused]
text = "#eeeeee"   # keep readable

[input]
touchpad.tap = false
keyboard = { repeat_delay = 250 }

[future]
setting = "kept"
"##
    );
    assert_eq!(fixture.load().problems().len(), 1);
}

#[test]
fn a_value_in_the_way_of_a_table_is_an_error() {
    let fixture = Fixture::new(Some("input = 1\n"), None);
    let mut state = fixture.load();
    assert!(matches!(
        state.set(TAP, None, Value::Bool(true), None),
        Err(StateError::NotATable { key: TAP, .. })
    ));
    assert!(!state.is_dirty());
}

#[test]
fn changes_are_checked_against_the_registry() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    assert!(matches!(
        state.set("input.touchpad.tapp", None, Value::Bool(true), None),
        Err(StateError::UnknownKey { key }) if key == "input.touchpad.tapp"
    ));
    assert!(matches!(
        state.set(GAPS, None, Value::Integer(-1), None),
        Err(StateError::InvalidValue {
            key: GAPS,
            error: ValueError::IntegerOutOfRange { .. }
        })
    ));
    assert!(matches!(
        state.set(GAPS, Some(TOUCHPAD), Value::Integer(1), None),
        Err(StateError::NotPerDevice { key: GAPS })
    ));
    assert!(matches!(
        state.set(TAP, Some("type:touchpad"), Value::Bool(true), None),
        Err(StateError::InvalidDevice { .. })
    ));
    assert!(matches!(
        state.reset("nope", None),
        Err(StateError::UnknownKey { .. })
    ));
    assert!(!state.is_dirty());
    assert_eq!(
        StateError::InvalidValue {
            key: GAPS,
            error: ValueError::IntegerOutOfRange { min: 0, max: 32767 }
        }
        .to_string(),
        "windows.gaps.inner: must be between 0 and 32767"
    );
}

#[test]
fn a_linked_file_stays_a_link() {
    let fixture = Fixture::new(None, None);
    let dotfiles = tempfile::tempdir().unwrap();
    let real = dotfiles.path().join("settings.toml");
    fs::write(&real, "version = 1\n").unwrap();
    std::os::unix::fs::symlink(&real, fixture.path(Layer::Shared)).unwrap();

    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(
        fs::symlink_metadata(fixture.path(Layer::Shared))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "version = 1\n\n[windows.gaps]\ninner = 8\n"
    );
    // No temporary file is left behind.
    assert_eq!(file_names(dotfiles.path()), ["settings.toml"]);
    assert_eq!(file_names(fixture.dir.path()), ["settings.toml"]);
}

#[test]
fn a_failed_save_keeps_the_state_dirty() {
    let fixture = Fixture::new(None, None);
    // A directory is where the file should be.
    fs::create_dir(fixture.path(Layer::Shared)).unwrap();
    let mut state = fixture.load();
    assert!(matches!(
        &problems(&state)[..],
        [(Layer::Shared, ProblemKind::Unreadable { .. })]
    ));
    assert!(matches!(
        state.set(GAPS, None, Value::Integer(8), None),
        Err(StateError::Unusable { .. })
    ));

    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    fs::create_dir(fixture.path(Layer::Shared)).unwrap();
    assert!(matches!(
        state.save(&WriteAccess::for_tests()),
        Err(StateError::Unusable { .. })
    ));
    assert!(state.is_dirty());
    assert_eq!(file_names(fixture.dir.path()), ["settings.toml"]);
}

fn changed(device: Option<&str>, key: &'static str) -> ChangedKey {
    ChangedKey {
        device: device.map(ToOwned::to_owned),
        key,
    }
}

#[test]
fn a_reload_reports_the_keys_that_changed_on_disk() {
    let fixture = Fixture::new(
        Some("version = 1\n[input.touchpad]\ntap = true\n[windows.gaps]\ninner = 4\n"),
        None,
    );
    let mut state = fixture.load();
    assert_eq!(state.reload(), Changes::default());

    // A hand edit of the shared file, and an overlay that appears.
    fs::write(
        fixture.path(Layer::Shared),
        "version = 1\n[input.touchpad]\ntap = true\n[windows.gaps]\ninner = 8\n[windows]\nfont = 3\n",
    )
    .unwrap();
    fs::create_dir(fixture.dir.path().join("settings.d")).unwrap();
    fs::write(
        fixture.path(Layer::Host),
        format!("[device.\"{TOUCHPAD}\".input.touchpad]\ntap = false\n"),
    )
    .unwrap();
    let changes = state.reload();
    assert!(!changes.is_empty());
    assert_eq!(changes.layers, [Layer::Shared, Layer::Host]);
    assert_eq!(
        changes.keys,
        [changed(None, GAPS), changed(Some(TOUCHPAD), TAP)]
    );
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(state.get(TAP, Some(TOUCHPAD)), Some(&Value::Bool(false)));
    // The invalid value is reported, not dropped.
    assert_eq!(state.problems().len(), 1);
    assert_eq!(state.reload(), Changes::default());

    // The overlay now hides a shared value; then it goes away again.
    fs::write(fixture.path(Layer::Host), "[windows.gaps]\ninner = 8\n").unwrap();
    let changes = state.reload();
    assert_eq!(changes.layers, [Layer::Host]);
    assert_eq!(changes.keys, [changed(Some(TOUCHPAD), TAP)]);
    fs::remove_file(fixture.path(Layer::Host)).unwrap();
    let changes = state.reload();
    assert_eq!(changes.layers, [Layer::Host]);
    assert_eq!(changes.keys, []);
    assert_eq!(state.layer(GAPS, None), Some(Layer::Shared));
}

#[test]
fn a_reload_after_our_own_save_does_nothing() {
    let fixture = Fixture::new(Some("version = 1\n"), None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state
        .set(TAP, Some(TOUCHPAD), Value::Bool(true), None)
        .unwrap();
    // Unsaved changes survive as long as the files on disk are the same.
    assert_eq!(state.reload(), Changes::default());
    assert!(state.is_dirty());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(state.reload(), Changes::default());
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
}

#[test]
fn the_file_on_disk_wins_over_unsaved_changes() {
    let fixture = Fixture::new(
        Some("version = 1\n[windows.gaps]\ninner = 4\n"),
        Some("version = 1\n"),
    );
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.set(TAP, None, Value::Bool(true), None).unwrap();
    state
        .set(TAP, Some(TOUCHPAD), Value::Bool(true), None)
        .unwrap();
    fs::write(
        fixture.path(Layer::Shared),
        "version = 1\n[windows.gaps]\ninner = 6\n",
    )
    .unwrap();
    let changes = state.reload();
    assert_eq!(changes.layers, [Layer::Shared]);
    assert_eq!(changes.keys, [changed(None, GAPS)]);
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(6)));
    // The file has nothing new for this one, so it waits to be saved.
    assert_eq!(state.get(TAP, None), Some(&Value::Bool(true)));
    // The overlay didn't change on disk, so its unsaved change is still there.
    assert_eq!(state.get(TAP, Some(TOUCHPAD)), Some(&Value::Bool(true)));
    assert!(state.is_dirty());
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        fixture.text(Layer::Shared),
        "version = 1\n[windows.gaps]\ninner = 6\n\n[input.touchpad]\ntap = true\n"
    );
}

#[test]
fn a_file_that_breaks_and_gets_fixed_reloads() {
    let fixture = Fixture::new(Some("version = 1\n[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    fs::write(fixture.path(Layer::Shared), "[windows.gaps\n").unwrap();
    let changes = state.reload();
    assert_eq!(changes.keys, [changed(None, GAPS)]);
    assert!(matches!(
        &problems(&state)[..],
        [(Layer::Shared, ProblemKind::Syntax { .. })]
    ));
    fs::write(
        fixture.path(Layer::Shared),
        "version = 1\n[windows.gaps]\ninner = 4\n",
    )
    .unwrap();
    assert_eq!(state.reload().keys, [changed(None, GAPS)]);
    assert_eq!(state.problems(), []);
}

fn snapshot_ids(state: &State) -> Vec<String> {
    state
        .snapshots()
        .unwrap()
        .iter()
        .map(|snapshot| snapshot.id().to_owned())
        .collect()
}

#[test]
fn a_save_keeps_the_replaced_files_in_the_history() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(4), None).unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    // There was nothing to replace.
    assert_eq!(snapshot_ids(&state), Vec::<String>::new());

    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state
        .set(TAP, Some(TOUCHPAD), Value::Bool(true), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 1);
    let snapshot = fixture.state_dir.path().join("history").join(&ids[0]);
    assert_eq!(
        fs::read_to_string(snapshot.join("settings.toml")).unwrap(),
        "version = 1\n\n[windows.gaps]\ninner = 4\n"
    );
    // The overlay didn't exist yet.
    assert_eq!(file_names(&snapshot), ["settings.toml"]);

    // Nothing to save, nothing to keep.
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(snapshot_ids(&state).len(), 1);

    state.reset(TAP, Some(TOUCHPAD)).unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 2);
    assert!(ids[0] > ids[1], "newest first: {ids:?}");
    let snapshot = fixture.state_dir.path().join("history").join(&ids[0]);
    assert_eq!(
        fs::read_to_string(snapshot.join("settings.d/laptop.toml")).unwrap(),
        format!("version = 1\n\n[device.\"{TOUCHPAD}\".input.touchpad]\ntap = true\n")
    );
}

#[test]
fn a_save_keeps_a_file_that_changed_outside() {
    let fixture = Fixture::new(Some("version = 1\n"), None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(4), None).unwrap();
    // A hand edit the state hasn't loaded: the save replaces it, the history has it.
    fs::write(fixture.path(Layer::Shared), "# by hand\nversion = 1\n").unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let ids = snapshot_ids(&state);
    assert_eq!(
        fs::read_to_string(
            fixture
                .state_dir
                .path()
                .join("history")
                .join(&ids[0])
                .join("settings.toml")
        )
        .unwrap(),
        "# by hand\nversion = 1\n"
    );
}

#[test]
fn a_snapshot_restores_both_files_and_can_be_undone() {
    let shared = "# mine\nversion = 1\n\n[windows.gaps]\ninner = 4 # roomy\n\n[future]\nkey = 1\n";
    let fixture = Fixture::new(Some(shared), None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.move_to(GAPS, None, Layer::Host).unwrap();
    state.set(TAP, None, Value::Bool(true), None).unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let after = (fixture.text(Layer::Shared), fixture.text(Layer::Host));
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 1);

    let changes = state.restore(&ids[0]).unwrap();
    assert_eq!(changes.layers, [Layer::Shared, Layer::Host]);
    assert_eq!(changes.keys, [changed(None, TAP), changed(None, GAPS)]);
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(4)));
    assert_eq!(state.layer(GAPS, None), Some(Layer::Shared));
    assert_eq!(state.get(TAP, None), None);
    assert!(state.is_dirty());
    // Nothing is on disk until the save.
    assert_eq!(fixture.text(Layer::Shared), after.0);
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(fixture.text(Layer::Shared), shared);
    // The overlay didn't exist in the snapshot, so it is empty now.
    assert_eq!(fixture.text(Layer::Host), "");
    assert_eq!(state.reload(), Changes::default());

    // The save kept what the restore replaced, so the restore can be undone.
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 2);
    let changes = state.restore(&ids[0]).unwrap();
    assert_eq!(changes.keys, [changed(None, TAP), changed(None, GAPS)]);
    state.save(&WriteAccess::for_tests()).unwrap();
    assert_eq!(
        (fixture.text(Layer::Shared), fixture.text(Layer::Host)),
        after
    );
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));

    // Restoring what is on disk already changes nothing.
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 3);
    state.restore(&ids[1]).unwrap();
    assert!(!state.is_dirty());
}

#[test]
fn a_snapshot_brings_the_bar_s_items_back_with_the_settings() {
    const OURS: &str = "// Written by Sway Things.\n";
    let fixture = Fixture::new(Some("version = 1\n[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    let path = state.paths().bar_items().to_owned();
    let write = |text: &str| std::fs::write(&path, format!("{OURS}{text}")).unwrap();
    let access = WriteAccess::for_tests();
    write("before");
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.save(&access).unwrap();
    write("after");

    let id = snapshot_ids(&state)[0].clone();
    assert!(state.restores_bar_items(&id).unwrap());
    let changes = state.restore(&id).unwrap();
    assert_eq!(changes.keys, [changed(None, GAPS)]);
    // Nothing is on disk until the save, which keeps what it replaces.
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("{OURS}after")
    );
    state.save(&access).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("{OURS}before")
    );
    let newest = snapshot_ids(&state)[0].clone();
    assert!(state.restores_bar_items(&newest).unwrap());

    // A file there that isn't ours stays.
    std::fs::write(&path, "mine").unwrap();
    state.restore(&newest).unwrap();
    state.save(&access).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn a_change_of_the_bar_s_items_and_its_settings_is_one_snapshot() {
    let fixture = Fixture::new(Some("version = 1\n[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    let path = state.paths().bar_items().to_owned();
    let access = WriteAccess::for_tests();
    fs::write(&path, "old").unwrap();
    // As the bar stores its items: a snapshot, the items, and the settings a moment later.
    async_io::block_on(state.snapshot_unblocked()).unwrap();
    fs::write(&path, "new").unwrap();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.save(&access).unwrap();
    let items_of = |state: &State, id: &str| {
        fs::read_to_string(state.paths().history().join(id).join("bar.jsonc")).unwrap()
    };
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 1, "the old settings with the new items: {ids:?}");
    assert_eq!(items_of(&state, &ids[0]), "old");

    // The next change is one of its own.
    state.set(GAPS, None, Value::Integer(9), None).unwrap();
    state.save(&access).unwrap();
    let ids = snapshot_ids(&state);
    assert_eq!(ids.len(), 2);
    assert_eq!(items_of(&state, &ids[0]), "new");
}

#[test]
fn an_import_keeps_a_copy_of_a_file_that_is_not_text() {
    let fixture = Fixture::new(Some(""), None);
    let path = fixture.load().paths().path(Layer::Shared).to_owned();
    std::fs::write(&path, b"version = 1\n# old\xe9\n").unwrap();
    let mut state = fixture.load();
    state.import("version = 1\n[shared]\n").unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let copy = state
        .paths()
        .history()
        .with_file_name("unreadable-settings.toml");
    assert_eq!(std::fs::read(copy).unwrap(), b"version = 1\n# old\xe9\n");
    assert!(!std::fs::read_to_string(&path).unwrap().contains("old"));
}

#[test]
fn a_snapshot_that_cannot_be_restored_leaves_the_state_alone() {
    let fixture = Fixture::new(Some("version = 1\n[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    for id in ["20200101T000000Z", "../history", ""] {
        assert!(matches!(
            state.restore(id),
            Err(StateError::UnknownSnapshot { id: unknown }) if unknown == id
        ));
    }

    // A file broken by hand is in the history, but there is nothing in it to restore.
    let broken = fixture.state_dir.path().join("history/20260101T000000Z");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("settings.toml"), "[windows.gaps\n").unwrap();
    let ids = snapshot_ids(&state);
    assert!(matches!(
        state.restore(&ids[0]),
        Err(StateError::UnusableSnapshot { .. })
    ));
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(4)));
    assert!(!state.is_dirty());
}

#[test]
fn without_a_snapshot_nothing_is_replaced() {
    let fixture = Fixture::new(Some("version = 1\n"), None);
    // A file is where the history directory should be.
    fs::write(fixture.state_dir.path().join("history"), "").unwrap();
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    assert!(matches!(
        state.save(&WriteAccess::for_tests()),
        Err(StateError::Io { path, .. }) if path == fixture.state_dir.path().join("history")
    ));
    assert!(state.is_dirty());
    assert_eq!(fixture.text(Layer::Shared), "version = 1\n");
    assert!(matches!(state.snapshots(), Err(StateError::Io { .. })));
}

#[test]
fn the_watcher_reports_outside_changes_and_our_own_saves() {
    let fixture = Fixture::new(Some("version = 1\n"), None);
    let mut state = fixture.load();
    let watcher = state.watch().unwrap();

    // Our own save is reported, but the reload finds nothing new. The watcher batches events by
    // time, so the two files may come in one report or several, and a file may come twice.
    state.set(GAPS, None, Value::Integer(4), None).unwrap();
    state
        .set(TAP, Some(TOUCHPAD), Value::Bool(true), None)
        .unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let ours = BTreeSet::from([fixture.path(Layer::Host), fixture.path(Layer::Shared)]);
    let mut reported = BTreeSet::new();
    while reported != ours {
        reported.extend(watcher.changed_blocking().unwrap());
        assert!(reported.is_subset(&ours));
        assert_eq!(state.reload(), Changes::default());
    }

    // A hand edit is reported, and the reload picks it up. A late report of our own save may come
    // with it; the reload tells it apart.
    fs::write(
        fixture.path(Layer::Shared),
        "version = 1\n[windows.gaps]\ninner = 8\n",
    )
    .unwrap();
    let mut reported = BTreeSet::new();
    while !reported.contains(&fixture.path(Layer::Shared)) {
        reported.extend(watcher.changed_blocking().unwrap());
        assert!(reported.is_subset(&ours));
    }
    assert_eq!(state.reload().keys, [changed(None, GAPS)]);
}

#[test]
fn a_snapshot_lists_what_it_would_change() {
    let fixture = Fixture::new(Some("[windows.gaps]\ninner = 4\n"), None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(8), None).unwrap();
    state.save(&WriteAccess::for_tests()).unwrap();
    let id = snapshot_ids(&state).remove(0);
    let differences = state.differences(&id).unwrap();
    assert_eq!(differences.len(), 1);
    assert_eq!(differences[0].key, changed(None, GAPS));
    assert_eq!(differences[0].now, Some(Value::Integer(8)));
    assert_eq!(differences[0].then, Some(Value::Integer(4)));
    // Nothing changed.
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
    assert!(!state.is_dirty());
}

#[test]
fn an_export_without_settings_can_be_imported() {
    let state = Fixture::new(None, None).load();
    let mut target = Fixture::new(Some("[windows.gaps]\ninner = 2\n"), None).load();
    let imported = target.import(&state.export("now")).unwrap();
    assert_eq!(imported.changes.keys, [changed(None, GAPS)]);
}

proptest::proptest! {
    #[test]
    fn what_an_import_takes_is_exported_and_imported_unchanged(
        values in proptest::collection::vec(
            (
                proptest::sample::select(Registry::builtin().iter().collect::<Vec<_>>()),
                proptest::sample::select(vec![
                    "true", "-1", "24", "1.5", "nan", "\"\"", "\"flat\"", "\"a \\\"b\\\" $c\"", "\"éé…\"",
                    "\"#102030\"", "[]", "[\"a\", \"é\\u0007\"]", "[\"bindsym é…é exec x\"]", "{ a = 1 }",
                ]),
                proptest::bool::ANY,
            ),
            0..12,
        ),
    ) {
        let mut text = "version = 1\n[shared]\n[host]\n".to_owned();
        let mut seen = std::collections::BTreeSet::new();
        for (setting, value, host) in values {
            let key = setting.key();
            // A key twice isn't TOML.
            if seen.insert(key) {
                let (table, name) = key.rsplit_once('.').unwrap();
                let part = if host { "host" } else { "shared" };
                if seen.insert(table) {
                    crate::push!(text, "[{part}.{table}]\n{name} = {value}\n");
                }
            }
        }
        let mut state = Fixture::new(None, None).load();
        if state.import(&text).is_ok() {
            let exported = state.export("now");
            let again = state.clone().import(&exported).unwrap();
            proptest::prop_assert!(again.ignored.is_empty(), "{}", exported);
            proptest::prop_assert!(again.changes.keys.is_empty(), "{}", exported);
        }
    }
}

#[test]
fn an_export_holds_both_layers_and_an_import_puts_them_back() {
    let fixture = Fixture::new(
        Some("# my gaps\n[windows.gaps]\ninner = 8 # wide\n"),
        Some(&format!(
            "[device.\"{TOUCHPAD}\".input.touchpad]\ntap = false\n"
        )),
    );
    let state = fixture.load();
    let exported = state.export("2026-11-30 14:23");
    assert!(
        exported.starts_with(
            "# Sway Things settings, exported 2026-11-30 14:23 from laptop\nversion = 1\n"
        ),
        "{exported}"
    );
    assert!(
        exported.contains("[shared.windows.gaps]\ninner = 8\n"),
        "{exported}"
    );
    assert!(exported.contains("[host.device."), "{exported}");
    assert!(
        !exported.contains("wide") && !exported.contains("my gaps"),
        "{exported}"
    );

    // On another machine with other settings: the file replaces both of its files.
    let other = Fixture::new(Some("[windows.gaps]\ninner = 2\n"), None);
    let mut target = other.load();
    target
        .set("windows.gaps.outer", None, Value::Integer(6), None)
        .unwrap();
    let imported = target.import(&exported).unwrap();
    assert_eq!(imported.ignored, Vec::new());
    assert_eq!(target.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(target.get("windows.gaps.outer", None), None);
    assert_eq!(target.get(TAP, Some(TOUCHPAD)), Some(&Value::Bool(false)));
    let keys: BTreeSet<ChangedKey> = imported.changes.keys.into_iter().collect();
    assert!(keys.contains(&changed(None, GAPS)));
    assert!(keys.contains(&changed(None, "windows.gaps.outer")));
    assert!(target.is_dirty());
    target.save(&WriteAccess::for_tests()).unwrap();
    assert!(other.text(Layer::Host).contains("tap = false"));
}

#[test]
fn an_import_says_which_changes_bring_commands() {
    let mut state = Fixture::new(None, None).load();
    let imported = state
        .import(
            "version = 1\n[shared.windows.gaps]\ninner = 8\n[shared.shortcuts]\n\
             bindings = [\"bindsym $mod+Return exec foot\"]\n",
        )
        .unwrap();
    let commands: Vec<&str> = imported
        .changes
        .keys
        .iter()
        .filter(|key| state.brings_commands(key))
        .map(|key| key.key)
        .collect();
    assert_eq!(commands, ["shortcuts.bindings"]);
}

#[test]
fn an_import_leaves_out_what_it_doesnt_know_and_refuses_a_newer_version() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    let imported = state
        .import("version = 1\n[shared.windows.gaps]\ninner = 8\n[shared.windows.nonsense]\nx = 1\n")
        .unwrap();
    assert_eq!(imported.ignored.len(), 1);
    assert!(imported.ignored[0].english().contains("windows.nonsense"));
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
    state.save(&WriteAccess::for_tests()).unwrap();
    assert!(!fixture.text(Layer::Shared).contains("nonsense"));

    let before = state.get(GAPS, None).cloned();
    assert!(matches!(
        state.import("version = 99\n[shared.windows.gaps]\ninner = 2\n"),
        Err(StateError::ImportVersion { .. })
    ));
    assert!(matches!(
        state.import("not toml ="),
        Err(StateError::ImportSyntax { .. })
    ));
    assert!(matches!(
        state.import("version = 1\nshared = 3\n"),
        Err(StateError::ImportSyntax { .. })
    ));
    for other in [
        "",
        "version = 1\n",
        "name = \"something else\"\n",
        "[shared.windows.gaps]\ninner = 2\n",
        "version = 1\n[windows.gaps]\ninner = 2\n",
        "version = 1\n[shared.windows.gaps]\ninner = 2\n[package]\nname = \"x\"\n",
    ] {
        assert!(
            matches!(state.import(other), Err(StateError::NotAnExport)),
            "{other:?}"
        );
    }
    assert_eq!(state.get(GAPS, None).cloned(), before);
}

#[test]
fn a_save_keeps_what_another_process_saved() {
    let access = WriteAccess::for_tests();
    let fixture = Fixture::new(
        Some("version = 1\n# mine\n[windows.gaps]\ninner = 4\nouter = 2\n"),
        None,
    );
    let mut app = fixture.load();
    let mut command = fixture.load();
    command.set(TAP, None, Value::Bool(true), None).unwrap();
    command.reset("windows.gaps.outer", None).unwrap();
    command.save(&access).unwrap();
    app.set(GAPS, None, Value::Integer(8), None).unwrap();
    app.save(&access).unwrap();

    let saved = fixture.load();
    assert_eq!(saved.get(TAP, None), Some(&Value::Bool(true)));
    assert_eq!(saved.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(saved.get("windows.gaps.outer", None), None);
    assert!(fixture.text(Layer::Shared).contains("# mine"));
    // The app knows it now, and what it has to send to the session.
    assert_eq!(app.entries().len(), saved.entries().len());
    assert_eq!(app.get(TAP, None), saved.get(TAP, None));
    let arrived: Vec<_> = app.take_arrived().into_iter().map(|key| key.key).collect();
    assert_eq!(arrived, [TAP, "windows.gaps.outer"]);
    assert_eq!(app.take_arrived(), []);
}

#[test]
fn the_last_save_of_the_same_setting_counts() {
    let access = WriteAccess::for_tests();
    let fixture = Fixture::new(None, None);
    let (mut first, mut second) = (fixture.load(), fixture.load());
    first.set(GAPS, None, Value::Integer(1), None).unwrap();
    second.set(GAPS, None, Value::Integer(2), None).unwrap();
    second.save(&access).unwrap();
    first.save(&access).unwrap();
    assert_eq!(fixture.load().get(GAPS, None), Some(&Value::Integer(1)));
}

#[test]
fn many_processes_at_once_lose_nothing() {
    let fixture = Fixture::new(None, None);
    std::thread::scope(|scope| {
        for number in 0..8 {
            let fixture = &fixture;
            scope.spawn(move || {
                let device = format!("1:{number}:Touchpad");
                let mut state = fixture.load();
                state
                    .set(TAP, Some(&device), Value::Bool(true), None)
                    .unwrap();
                state.save(&WriteAccess::for_tests()).unwrap();
            });
        }
    });
    assert_eq!(fixture.load().entries().len(), 8);
}

#[test]
fn a_file_broken_meanwhile_is_not_written_over() {
    let fixture = Fixture::new(None, None);
    let mut state = fixture.load();
    state.set(GAPS, None, Value::Integer(1), None).unwrap();
    fs::write(fixture.path(Layer::Shared), "half a [line").unwrap();
    assert!(state.save(&WriteAccess::for_tests()).is_err());
    assert_eq!(fixture.text(Layer::Shared), "half a [line");
    assert!(state.is_dirty());
}
