// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use async_io::block_on;

use super::{Applied, Applier, ApplyError, Effect, SAVE_DELAY};
use crate::devices::Lockout;
use crate::generate::tests::{FakeValidator, SWAY_1_10, SWAYFX_0_5, TOUCHPAD, state};
use crate::generate::{ConfigError, Locations, Outcome};
use crate::gsettings::{GSettingsError, GSettingsStore};
use crate::include::WriteAccess;
use crate::ipc::tests::{FakeSway, message, obedient};
use crate::ipc::{IpcError, Unmet};
use crate::manifest::HEADER;
use crate::paths::Layer;
use crate::registry::{ConfigFile, GSettingsKey, Value};
use crate::state::{ChangedKey, StateError};
use crate::version::SwayFxVersion;

const SWAY: &str = crate::ipc::tests::SWAY_1_10;
const GAPS: &str = "windows.gaps.inner";
const LAYOUT: &str = "input.keyboard.xkb_layout";
const RADIUS: &str = "effects.corner_radius";

/// An applier on settings files with the given contents, with the directory they are in.
struct Setup {
    dir: tempfile::TempDir,
    applier: Applier<FakeValidator>,
    access: WriteAccess,
}

impl Setup {
    fn parts(shared: &str) -> (tempfile::TempDir, crate::state::State, Locations) {
        let (dir, state) = state(shared, "version = 1\n");
        let locations = Locations::new(
            &dir.path().join("config/sway/sway-things"),
            &dir.path().join("state"),
        );
        (dir, state, locations)
    }

    /// In the session of `sway`.
    fn live(sway: &FakeSway, shared: &str) -> Self {
        let (dir, state, locations) = Self::parts(shared);
        Self {
            dir,
            applier: Applier::with_session(
                state,
                locations,
                FakeValidator::default(),
                sway.connect(),
            ),
            access: WriteAccess::for_tests(),
        }
    }

    /// Without a session.
    fn offline(shared: &str) -> Self {
        let (dir, state, locations) = Self::parts(shared);
        Self {
            dir,
            applier: Applier::without_session(
                state,
                locations,
                FakeValidator::default(),
                SWAY_1_10,
            ),
            access: WriteAccess::for_tests(),
        }
    }

    fn set(&mut self, key: &str, value: Value) -> Result<Applied, ApplyError> {
        block_on(self.applier.set(key, None, value, &self.access))
    }

    fn reset(&mut self, key: &str) -> Result<Applied, ApplyError> {
        block_on(self.applier.reset(key, None, &self.access))
    }

    fn persist(&mut self, overwrite: &[ConfigFile]) -> super::Persisted {
        block_on(self.applier.persist(overwrite, &self.access)).unwrap()
    }

    fn settings(&self) -> PathBuf {
        self.dir.path().join("config/settings.toml")
    }

    fn generated(&self, file: ConfigFile) -> String {
        fs::read_to_string(self.applier.locations().path(file)).unwrap_or_default()
    }
}

fn live(commands: &[&str]) -> Effect {
    Effect::Live {
        commands: commands
            .iter()
            .map(|command| (*command).to_owned())
            .collect(),
    }
}

#[test]
fn a_change_is_sent_stored_saved_and_generated() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let result = setup.set(GAPS, Value::Integer(8)).unwrap();
    assert_eq!(
        result,
        Applied {
            changed: true,
            effect: live(&["gaps inner 8", "gaps inner all set 8"]),
            not_copied: Vec::new(),
        }
    );
    assert_eq!(sway.commands(), ["gaps inner 8", "gaps inner all set 8"]);
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
    // Nothing is on disk before `persist`.
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n"
    );
    assert_eq!(setup.generated(ConfigFile::Appearance), "");

    let persisted = setup.persist(&[]);
    assert!(persisted.saved);
    assert!(persisted.is_complete());
    assert_eq!(
        persisted.files,
        [
            (ConfigFile::Input, Outcome::NotCreated),
            (ConfigFile::Output, Outcome::NotCreated),
            (ConfigFile::Appearance, Outcome::Written),
            (ConfigFile::Behavior, Outcome::NotCreated),
            (ConfigFile::Bindings, Outcome::NotCreated),
            (ConfigFile::Autostart, Outcome::NotCreated),
            (ConfigFile::Bar, Outcome::NotCreated),
            (ConfigFile::Hooks, Outcome::NotCreated),
            (ConfigFile::Effects, Outcome::NotCreated),
        ]
    );
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n\n[windows.gaps]\ninner = 8\n"
    );
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!("{HEADER}gaps inner 8\n")
    );

    // The same value again: sent, but there is nothing to save.
    let result = setup.set(GAPS, Value::Integer(8)).unwrap();
    assert!(!result.changed);
    assert_eq!(setup.applier.save_due(), None);
    let persisted = setup.persist(&[]);
    assert!(!persisted.saved);
    assert_eq!(
        persisted.files[2],
        (ConfigFile::Appearance, Outcome::Unchanged)
    );
}

#[test]
fn a_rejected_command_changes_nothing() {
    let sway = FakeSway::with_version(SWAY, |kind, payload| {
        let reply = if payload.starts_with("gaps inner 12") {
            r#"[{"success": false, "error": "No"}]"#
        } else {
            r#"[{"success": true}]"#
        };
        message(kind, reply)
    });
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    match setup.set(GAPS, Value::Integer(12)) {
        Err(ApplyError::Ipc(IpcError::CommandFailed { command, .. })) => {
            assert_eq!(command, "gaps inner 12");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
    assert!(!setup.applier.state().is_dirty());
    assert_eq!(setup.applier.save_due(), None);
    // Nothing was sent before the failure, so nothing is undone.
    assert_eq!(sway.commands(), ["gaps inner 12"]);
}

#[test]
fn commands_sent_before_a_failure_are_undone() {
    let sway = FakeSway::with_version(SWAY, |kind, payload| {
        let reply = if payload == "gaps inner all set 12" {
            r#"[{"success": false, "error": "No"}]"#
        } else {
            r#"[{"success": true}]"#
        };
        message(kind, reply)
    });
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    assert!(matches!(
        setup.set(GAPS, Value::Integer(12)),
        Err(ApplyError::Ipc(IpcError::CommandFailed { .. }))
    ));
    assert_eq!(
        sway.commands(),
        [
            "gaps inner 12",
            "gaps inner all set 12",
            "gaps inner 8",
            "gaps inner all set 8"
        ]
    );
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
}

#[test]
fn without_a_session_the_value_is_saved_and_generated() {
    let mut setup = Setup::offline("version = 1\n");
    let result = setup.set(GAPS, Value::Integer(8)).unwrap();
    assert_eq!(result.effect, Effect::NoSession);
    assert!(setup.persist(&[]).is_complete());
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!("{HEADER}gaps inner 8\n")
    );
}

#[test]
fn what_doesnt_fit_the_registry_is_refused() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    assert!(matches!(
        setup.set("windows.gaps.diagonal", Value::Integer(8)),
        Err(ApplyError::State(StateError::UnknownKey { .. }))
    ));
    assert!(matches!(
        setup.set(GAPS, Value::Integer(-1)),
        Err(ApplyError::State(StateError::InvalidValue { .. }))
    ));
    assert!(matches!(
        block_on(
            setup
                .applier
                .set(GAPS, Some(TOUCHPAD), Value::Integer(8), &setup.access)
        ),
        Err(ApplyError::State(StateError::NotPerDevice { .. }))
    ));
    // The builders reject a backslash, which the value type allows.
    assert!(matches!(
        setup.set("windows.font", Value::Text("Back\\slash 10".to_owned())),
        Err(ApplyError::Render(_))
    ));
    assert_eq!(sway.commands(), [] as [&str; 0]);
    assert!(!setup.applier.state().is_dirty());
    assert_eq!(setup.applier.state().entries().len(), 0);
}

#[test]
fn a_setting_for_the_config_only_needs_a_reload() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let result = setup
        .set(
            "behavior.workspace_layout",
            Value::Choice("tabbed".to_owned()),
        )
        .unwrap();
    assert_eq!(result.effect, Effect::AfterReload);
    assert_eq!(sway.commands(), [] as [&str; 0]);
    setup.persist(&[]);
    assert_eq!(
        setup.generated(ConfigFile::Behavior),
        format!("{HEADER}workspace_layout tabbed\n")
    );
}

#[test]
fn risky_settings_are_left_to_the_safety_net() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"de\"]\n",
    );
    let layouts = Value::List(vec!["us".to_owned()]);
    assert!(matches!(
        setup.set(LAYOUT, layouts),
        Err(ApplyError::Risky { key: LAYOUT })
    ));
    assert!(matches!(
        setup.reset(LAYOUT),
        Err(ApplyError::Risky { key: LAYOUT })
    ));
    assert_eq!(sway.commands(), [] as [&str; 0]);
    assert!(setup.applier.state().get(LAYOUT, None).is_some());
}

#[test]
fn what_the_compositor_doesnt_support_is_refused_but_can_be_reset() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[effects]\ncorner_radius = 8\n");
    match setup.set(RADIUS, Value::Integer(4)) {
        Err(ApplyError::Unsupported { key, unmet }) => {
            assert_eq!(key, RADIUS);
            assert_eq!(
                unmet,
                Unmet::SwayFx {
                    needed: SwayFxVersion::OLDEST_SUPPORTED
                }
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        setup.applier.state().get(RADIUS, None),
        Some(&Value::Integer(8))
    );

    let result = setup.reset(RADIUS).unwrap();
    assert!(result.changed);
    assert!(matches!(result.effect, Effect::Unsupported(_)));
    assert_eq!(setup.applier.state().get(RADIUS, None), None);
    assert_eq!(sway.commands(), [] as [&str; 0]);

    // SwayFX takes it.
    let (_dir, state, locations) = Setup::parts("version = 1\n");
    let mut applier =
        Applier::without_session(state, locations, FakeValidator::default(), SWAYFX_0_5);
    let result = block_on(applier.set(RADIUS, None, Value::Integer(4), &setup.access)).unwrap();
    assert_eq!(result.effect, Effect::NoSession);
}

#[test]
fn a_value_moves_between_the_files_without_sending_anything() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    let moved = setup
        .applier
        .move_to(GAPS, None, Layer::Host, &setup.access)
        .unwrap();
    assert!(moved);
    assert_eq!(setup.applier.state().layer(GAPS, None), Some(Layer::Host));
    assert!(setup.applier.save_due().is_some());
    assert_eq!(sway.commands(), [] as [&str; 0]);
    setup.persist(&[]);
    let host = fs::read_to_string(setup.dir.path().join("config/settings.d/laptop.toml")).unwrap();
    assert!(host.contains("inner = 8"), "{host}");
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n"
    );

    // A value that isn't stored has nothing to move.
    let moved = setup
        .applier
        .move_to(RADIUS, None, Layer::Shared, &setup.access)
        .unwrap();
    assert!(!moved);
}

#[test]
fn a_reset_sends_the_default_and_removes_the_value() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows.gaps]\ninner = 8\n\n[windows.focused]\ntext = \"#000000\"\n\
         child_border = \"#3b6e4f\"\n",
    );
    setup.persist(&[]);
    let result = setup.reset(GAPS).unwrap();
    assert_eq!(
        result,
        Applied {
            changed: true,
            effect: live(&["gaps inner 0", "gaps inner all set 0"]),
            not_copied: Vec::new(),
        }
    );
    // One value of a directive: the others stay as stored.
    let result = setup.reset("windows.focused.text").unwrap();
    assert_eq!(
        result.effect,
        live(&["client.focused #4c7899 #285577 #ffffff #2e9ef4 #3b6e4f"])
    );
    let persisted = setup.persist(&[]);
    assert!(persisted.saved);
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n\n[windows.focused]\nchild_border = \"#3b6e4f\"\n"
    );
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!("{HEADER}client.focused #4c7899 #285577 #ffffff #2e9ef4 #3b6e4f\n")
    );

    // What isn't stored isn't ours to change.
    let sent = sway.commands().len();
    let result = setup.reset(GAPS).unwrap();
    assert_eq!(
        result,
        Applied {
            changed: false,
            effect: Effect::NotStored,
            not_copied: Vec::new(),
        }
    );
    assert_eq!(sway.commands().len(), sent);
    assert_eq!(setup.applier.save_due(), None);
}

#[test]
fn a_value_for_one_device_goes_to_that_device() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[input.touchpad]\ntap = true\n");
    let tap = "input.touchpad.tap";
    let result = block_on(setup.applier.set(
        tap,
        Some(TOUCHPAD),
        Value::Bool(false),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(
        result.effect,
        live(&[&format!("input \"{TOUCHPAD}\" tap disabled")])
    );
    assert_eq!(
        setup.applier.state().layer(tap, Some(TOUCHPAD)),
        Some(Layer::Host)
    );
    setup.persist(&[]);
    assert_eq!(
        setup.generated(ConfigFile::Input),
        format!("{HEADER}input type:touchpad tap enabled\ninput \"{TOUCHPAD}\" tap disabled\n")
    );

    // Without a value of its own, the device follows its type again.
    let result = block_on(setup.applier.reset(tap, Some(TOUCHPAD), &setup.access)).unwrap();
    assert_eq!(
        result.effect,
        live(&[&format!("input \"{TOUCHPAD}\" tap enabled")])
    );
}

#[test]
fn a_workspace_gets_its_gaps_now_if_it_is_open_and_keeps_them_after_a_change_for_all() {
    const WORKSPACE_GAPS: &str = "workspace.gaps.inner";
    // Workspace 3 is open, with windows; workspace 4 isn't.
    let sway = FakeSway::with_version(SWAY, |kind, payload| {
        let reply = if payload.starts_with("[workspace=\"^4") {
            r#"[{"success": false, "error": "No matching node."}]"#
        } else {
            r#"[{"success": true}]"#
        };
        message(kind, reply)
    });
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    for workspace in ["3", "4"] {
        block_on(setup.applier.set(
            WORKSPACE_GAPS,
            Some(workspace),
            Value::Integer(20),
            &setup.access,
        ))
        .unwrap();
    }
    assert_eq!(
        sway.commands(),
        [
            "workspace \"3\" gaps inner 20",
            "[workspace=\"^3\\z\"] gaps inner current set 20",
            "workspace \"4\" gaps inner 20",
            "[workspace=\"^4\\z\"] gaps inner current set 20",
        ]
    );
    setup.persist(&[]);
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n\n[windows.gaps]\ninner = 8\n\n[workspace.3.gaps]\ninner = 20\n\n\
         [workspace.4.gaps]\ninner = 20\n"
    );
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!(
            "{HEADER}gaps inner 8\nworkspace \"3\" gaps inner 20\nworkspace \"4\" gaps inner 20\n"
        )
    );

    // The gaps of every open workspace change, then those with their own get them back.
    let result = setup.set(GAPS, Value::Integer(4)).unwrap();
    assert_eq!(
        result.effect,
        live(&[
            "gaps inner 4",
            "gaps inner all set 4",
            "[workspace=\"^3\\z\"] gaps inner current set 20",
        ])
    );

    // Without gaps of its own, the workspace gets those of every workspace again.
    let before = sway.commands().len();
    block_on(
        setup
            .applier
            .reset(WORKSPACE_GAPS, Some("3"), &setup.access),
    )
    .unwrap();
    assert_eq!(
        sway.commands()[before..],
        [
            "workspace \"3\" gaps inner 4",
            "[workspace=\"^3\\z\"] gaps inner current set 4",
        ]
    );
}

#[test]
fn an_apps_opacity_reaches_its_open_windows_at_best_and_its_new_ones() {
    const OPACITY: &str = "app_rule.opacity";
    // foot has a Wayland window open; nothing matches by class.
    let sway = FakeSway::with_version(SWAY, |kind, payload| {
        let reply = if payload.starts_with("[class=") {
            r#"[{"success": false, "error": "No matching node."}]"#
        } else {
            r#"[{"success": true}]"#
        };
        message(kind, reply)
    });
    let mut setup = Setup::live(&sway, "version = 1\n");
    let result = block_on(setup.applier.set(
        OPACITY,
        Some("foot"),
        Value::Decimal(0.8),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(
        result.effect,
        live(&[
            r#"for_window [app_id="^foot\z"] opacity 0.8"#,
            r#"for_window [class="^foot\z"] opacity 0.8"#,
            r#"[app_id="^foot\z"] opacity 0.8"#,
        ])
    );
    setup.persist(&[]);
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!(
            "{HEADER}for_window [app_id=\"^foot\\\\z\"] opacity 0.8\n\
             for_window [class=\"^foot\\\\z\"] opacity 0.8\n"
        )
    );

    // Without a value of its own, the app's windows get the one of all windows: opaque.
    let result = block_on(setup.applier.reset(OPACITY, Some("foot"), &setup.access)).unwrap();
    assert_eq!(
        result.effect,
        live(&[
            r#"for_window [app_id="^foot\z"] opacity 1"#,
            r#"for_window [class="^foot\z"] opacity 1"#,
            r#"[app_id="^foot\z"] opacity 1"#,
        ])
    );
}

#[test]
fn an_apps_opacity_wins_over_the_one_of_all_windows() {
    const ALL: &str = "windows.opacity";
    const APP: &str = "app_rule.opacity";
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[app_rule.foot]\nopacity = 0.8\n");
    // sway runs the rules of a new window in order, so the app's comes again after the new one.
    let result = setup.set(ALL, Value::Decimal(0.9)).unwrap();
    assert_eq!(
        result.effect,
        live(&[
            "for_window [all] opacity 0.9",
            r#"for_window [app_id="^foot\z"] opacity 0.8"#,
            r#"for_window [class="^foot\z"] opacity 0.8"#,
            "[all] opacity 0.9",
            r#"[app_id="^foot\z"] opacity 0.8"#,
            r#"[class="^foot\z"] opacity 0.8"#,
        ])
    );
    setup.persist(&[]);
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!(
            "{HEADER}for_window [all] opacity 0.9\n\
             for_window [app_id=\"^foot\\\\z\"] opacity 0.8\n\
             for_window [class=\"^foot\\\\z\"] opacity 0.8\n"
        )
    );

    // Without a value of its own, the app's windows get the one of all windows.
    let result = block_on(setup.applier.reset(APP, Some("foot"), &setup.access)).unwrap();
    assert_eq!(
        result.effect,
        live(&[
            r#"for_window [app_id="^foot\z"] opacity 0.9"#,
            r#"for_window [class="^foot\z"] opacity 0.9"#,
            r#"[app_id="^foot\z"] opacity 0.9"#,
            r#"[class="^foot\z"] opacity 0.9"#,
        ])
    );
}

/// sway skips a runtime `for_window` rule equal to one it has, so a value sent again in the same
/// session has to be a new rule to win for the app's new windows (issue #459).
#[test]
fn an_apps_new_windows_get_the_opacity_set_last_also_when_it_was_set_before() {
    const OPACITY: &str = "app_rule.opacity";
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let last_rule = |sway: &FakeSway| {
        sway.window_rules()
            .into_iter()
            .rfind(|rule| rule.starts_with(r#"for_window [app_id="^foot\z"] "#))
            .unwrap()
    };
    for value in [Some(0.9), None, Some(0.8), Some(0.9), None] {
        match value {
            Some(value) => block_on(setup.applier.set(
                OPACITY,
                Some("foot"),
                Value::Decimal(value),
                &setup.access,
            ))
            .map(drop)
            .unwrap(),
            None => block_on(setup.applier.reset(OPACITY, Some("foot"), &setup.access))
                .map(drop)
                .unwrap(),
        }
    }
    let rule = last_rule(&sway);
    assert!(
        rule.starts_with(r#"for_window [app_id="^foot\z"] opacity 1 "," nop st-"#),
        "{rule}"
    );
    block_on(
        setup
            .applier
            .set(OPACITY, Some("foot"), Value::Decimal(0.8), &setup.access),
    )
    .unwrap();
    let rule = last_rule(&sway);
    assert!(
        rule.starts_with(r#"for_window [app_id="^foot\z"] opacity 0.8 "," nop st-"#),
        "{rule}"
    );
    // Every rule sent was appended, by app_id and by class.
    let sent = sway
        .commands()
        .into_iter()
        .filter(|command| command.starts_with("for_window "))
        .count();
    assert_eq!(sent, 12);
    assert_eq!(sway.window_rules().len(), sent);
}

#[test]
fn a_preference_of_the_app_is_only_saved() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let result = setup
        .set("app.safety_net_timeout", Value::Integer(30))
        .unwrap();
    assert_eq!(result.effect, Effect::Preference);
    let persisted = setup.persist(&[]);
    assert!(persisted.saved);
    assert!(
        persisted
            .files
            .iter()
            .all(|(_, outcome)| *outcome == Outcome::NotCreated)
    );
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

#[test]
fn saving_is_due_half_a_second_after_the_last_change() {
    let mut setup = Setup::offline("version = 1\n");
    assert_eq!(setup.applier.save_due(), None);
    let before = Instant::now();
    setup.set(GAPS, Value::Integer(8)).unwrap();
    let first = setup.applier.save_due().unwrap();
    assert!(first >= before + SAVE_DELAY);
    setup.set(GAPS, Value::Integer(9)).unwrap();
    assert!(setup.applier.save_due().unwrap() >= first);
    // A change that failed doesn't count.
    let due = setup.applier.save_due();
    assert!(setup.set(GAPS, Value::Integer(-1)).is_err());
    assert_eq!(setup.applier.save_due(), due);

    setup.persist(&[]);
    assert_eq!(setup.applier.save_due(), None);
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n\n[windows.gaps]\ninner = 9\n"
    );
}

#[test]
fn files_that_cant_be_written_are_reported() {
    let mut setup = Setup::offline("version = 1\n\n[windows.gaps]\ninner = 8\n");
    setup.persist(&[]);
    let appearance = setup.applier.locations().path(ConfigFile::Appearance);
    fs::write(&appearance, format!("{HEADER}gaps inner 30\n")).unwrap();

    setup.set(GAPS, Value::Integer(9)).unwrap();
    let persisted = setup.persist(&[]);
    assert!(persisted.saved);
    assert!(!persisted.is_complete());
    assert_eq!(
        persisted.problems().collect::<Vec<_>>(),
        [(
            ConfigFile::Appearance,
            &Outcome::EditedOutside { waits: true }
        )]
    );
    // After the user agreed.
    let persisted = setup.persist(&[ConfigFile::Appearance]);
    assert!(!persisted.saved);
    assert!(persisted.is_complete());
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!("{HEADER}gaps inner 9\n")
    );

    // sway rejects the file: the old one stays, and the error names the setting.
    let (_dir, state, locations) = Setup::parts("version = 1\n");
    let validator = FakeValidator {
        errors: vec![ConfigError {
            line: 3,
            message: "Invalid".to_owned(),
        }],
        ..FakeValidator::default()
    };
    let mut applier = Applier::without_session(state, locations, validator, SWAY_1_10);
    block_on(applier.set(GAPS, None, Value::Integer(8), &setup.access)).unwrap();
    let persisted = block_on(applier.persist(&[], &setup.access)).unwrap();
    match persisted.problems().next() {
        Some((ConfigFile::Appearance, Outcome::Invalid(lines))) => {
            assert_eq!(lines[0].source.as_ref().unwrap().keys, [GAPS]);
        }
        other => panic!("{other:?}"),
    }

    // Without sway to validate, the settings are saved and no file is replaced.
    let (dir, state, locations) = Setup::parts("version = 1\n");
    let validator = FakeValidator {
        missing: true,
        ..FakeValidator::default()
    };
    let mut applier = Applier::without_session(state, locations, validator, SWAY_1_10);
    block_on(applier.set(GAPS, None, Value::Integer(8), &setup.access)).unwrap();
    assert!(matches!(
        block_on(applier.persist(&[], &setup.access)),
        Err(ApplyError::Write(_))
    ));
    assert!(!applier.state().is_dirty());
    assert!(
        fs::read_to_string(dir.path().join("config/settings.toml"))
            .unwrap()
            .contains("inner = 8")
    );
}

#[test]
fn changes_on_disk_are_sent_and_regenerated_except_risky_ones() {
    let sway = FakeSway::with_version(SWAY, |kind, payload| {
        let reply = if payload.starts_with("client.focused") {
            r#"[{"success": false, "error": "No"}]"#
        } else {
            r#"[{"success": true}]"#
        };
        message(kind, reply)
    });
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    setup.persist(&[]);
    assert_eq!(
        block_on(setup.applier.reload(&setup.access)).applied.len(),
        0
    );
    assert_eq!(setup.applier.save_due(), None);

    fs::write(
        setup.settings(),
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"de\"]\n\n[windows.focused]\n\
         text = \"#000000\"\nborder = \"#111111\"\n",
    )
    .unwrap();
    let reloaded = block_on(setup.applier.reload(&setup.access));
    assert_eq!(reloaded.changes.layers, [Layer::Shared]);
    let key = |key| ChangedKey { device: None, key };
    let result = &reloaded.applied;
    assert_eq!(result.len(), 3, "{result:?}");
    // The risky layout waits for a reload of sway.
    assert_eq!(result[0].0, key(LAYOUT));
    assert!(matches!(result[0].1, Ok(Effect::AfterReload)));
    // The two colors are one directive; its command fails, and the file still wins.
    assert_eq!(result[1].0, key("windows.focused.border"));
    assert!(matches!(result[1].1, Err(ApplyError::Ipc(_))));
    // The removed gaps are back at the default.
    assert_eq!(result[2].0, key(GAPS));
    assert_eq!(
        result[2].1.as_ref().unwrap(),
        &live(&["gaps inner 0", "gaps inner all set 0"])
    );
    assert!(
        !sway
            .commands()
            .iter()
            .any(|command| command.contains("xkb"))
    );

    assert!(setup.applier.save_due().is_some());
    let persisted = setup.persist(&[]);
    assert!(!persisted.saved);
    assert_eq!(
        setup.generated(ConfigFile::Input),
        format!("{HEADER}input type:keyboard xkb_layout \"de\"\n")
    );
    assert_eq!(
        setup.generated(ConfigFile::Appearance),
        format!("{HEADER}client.focused #111111 #285577 #000000 #2e9ef4 #285577\n")
    );
}

/// The conflict report of `key` for a user's config with these lines and the include at the end.
fn users(key: &str, lines: &str) -> crate::conflict::Report {
    let setting = crate::registry::Registry::builtin().get(key).unwrap();
    crate::conflict::Report::check(
        &users_config(lines),
        setting,
        None,
        crate::conflict::Known::default(),
    )
    .unwrap()
}

/// A user's config with `lines` and then the include line, as read.
fn users_config(lines: &str) -> crate::include::IncludeStatus {
    let main = "/home/me/.config/sway/config";
    let files = crate::sway_config::MemoryFiles::new()
        .var("HOME", "/home/me")
        .file(
            main,
            format!("{lines}include ~/.config/sway/sway-things/*.conf\n"),
        );
    let locations = Locations::new(
        std::path::Path::new("/home/me/.config/sway/sway-things"),
        std::path::Path::new("/home/me/.local/state/sway-things"),
    );
    crate::include::IncludeStatus::detect(Some(std::path::Path::new(main)), &files, &locations)
}

impl Setup {
    fn let_config_win(&mut self, report: &crate::conflict::Report) -> Result<Applied, ApplyError> {
        block_on(self.applier.let_config_win(report, &self.access))
    }
}

#[test]
fn a_page_reset_sends_the_users_values_and_else_the_defaults() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows]\nsmart_gaps = \"on\"\n\n[windows.gaps]\ninner = 8\n",
    );
    let errors = block_on(setup.applier.reset_page(
        crate::registry::Page::Windows,
        &users_config("gaps inner 4\n"),
        crate::conflict::Known::default(),
        &setup.access,
    ));
    assert!(errors.failed.is_empty() && errors.displays.is_none());
    let mut sent = sway.commands();
    sent.sort();
    // The user's gaps, and sway's default for what their config doesn't set.
    assert_eq!(
        sent,
        ["gaps inner 4", "gaps inner all set 4", "smart_gaps off"]
    );
    assert_eq!(setup.applier.state().get(GAPS, None), None);
    assert_eq!(setup.applier.state().get("windows.smart_gaps", None), None);
}

#[test]
fn a_page_reset_can_be_taken_back() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows]\nsmart_gaps = \"on\"\n\n[windows.gaps]\ninner = 8\nouter = 2\n",
    );
    setup
        .applier
        .move_to(GAPS, None, Layer::Host, &setup.access)
        .unwrap();
    let windows = crate::registry::Page::Windows;
    let removed = crate::apply::PageReset::plan(setup.applier.state(), windows).removed;
    assert_eq!(removed.len(), 3);
    let errors = block_on(setup.applier.reset_page(
        windows,
        &users_config("gaps inner 4\n"),
        crate::conflict::Known::default(),
        &setup.access,
    ));
    assert!(errors.failed.is_empty() && errors.displays.is_none());
    // Changed after the reset, so it stays.
    block_on(
        setup
            .applier
            .set("windows.gaps.outer", None, Value::Integer(5), &setup.access),
    )
    .unwrap();
    let before = sway.commands().len();
    let failed = block_on(setup.applier.put_back(removed, &setup.access));
    assert!(failed.is_empty());
    let mut sent = sway.commands().split_off(before);
    sent.sort();
    assert_eq!(
        sent,
        ["gaps inner 8", "gaps inner all set 8", "smart_gaps on"]
    );
    let state = setup.applier.state();
    assert_eq!(state.get(GAPS, None), Some(&Value::Integer(8)));
    assert_eq!(state.layer(GAPS, None), Some(Layer::Host));
    assert_eq!(
        state.get("windows.gaps.outer", None),
        Some(&Value::Integer(5))
    );
}

#[test]
fn letting_the_config_win_sends_the_users_value_and_removes_ours() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    let result = setup
        .let_config_win(&users(GAPS, "gaps inner 4\n"))
        .unwrap();
    assert_eq!(
        result,
        Applied {
            changed: true,
            effect: live(&["gaps inner 4", "gaps inner all set 4"]),
            not_copied: Vec::new(),
        }
    );
    assert_eq!(setup.applier.state().get(GAPS, None), None);
    assert!(setup.applier.save_due().is_some());
    setup.persist(&[]);
    assert_eq!(
        fs::read_to_string(setup.settings()).unwrap(),
        "version = 1\n"
    );
    assert_eq!(setup.generated(ConfigFile::Appearance), "");
}

#[test]
fn letting_the_config_win_removes_every_value_of_the_directive() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows.focused]\ntext = \"#000000\"\nchild_border = \"#3b6e4f\"\n",
    );
    let report = users(
        "windows.focused.text",
        "client.focused #111111 #222222 #333333\n",
    );
    let result = setup.let_config_win(&report).unwrap();
    // sway's default indicator, and the background as child border, as sway reads the line.
    assert_eq!(
        result.effect,
        live(&["client.focused #111111 #222222 #333333 #2e9ef4 #222222"])
    );
    assert_eq!(
        setup
            .applier
            .state()
            .get("windows.focused.child_border", None),
        None
    );
    assert_eq!(
        setup.applier.state().get("windows.focused.text", None),
        None
    );
}

#[test]
fn without_a_line_of_the_user_the_default_is_sent() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    let result = setup.let_config_win(&users(GAPS, "")).unwrap();
    assert_eq!(
        result.effect,
        live(&["gaps inner 0", "gaps inner all set 0"])
    );
}

#[test]
fn a_value_that_cant_be_read_is_left_to_a_reload() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nrepeat_delay = 300\n",
    );
    let report = users(
        "input.keyboard.repeat_delay",
        "input * repeat_delay 70000\n",
    );
    let result = setup.let_config_win(&report).unwrap();
    assert_eq!(
        result,
        Applied {
            changed: true,
            effect: Effect::AfterReload,
            not_copied: Vec::new(),
        }
    );
    assert_eq!(sway.commands(), Vec::<String>::new());
    assert_eq!(
        setup
            .applier
            .state()
            .get("input.keyboard.repeat_delay", None),
        None
    );
}

#[test]
fn letting_the_config_win_needs_a_stored_value_and_no_safety_net() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let result = setup
        .let_config_win(&users(GAPS, "gaps inner 4\n"))
        .unwrap();
    assert_eq!(
        result,
        Applied {
            changed: false,
            effect: Effect::NotStored,
            not_copied: Vec::new(),
        }
    );
    assert_eq!(sway.commands(), Vec::<String>::new());
    assert!(matches!(
        setup.let_config_win(&users(LAYOUT, "input * xkb_layout de\n")),
        Err(ApplyError::Risky { .. })
    ));
}

impl Setup {
    fn reset_to_config(&mut self, key: &str, users_lines: &str) -> Result<Applied, ApplyError> {
        block_on(self.applier.reset_to_config(
            key,
            None,
            &users_config(users_lines),
            crate::conflict::Known::default(),
            &self.access,
        ))
    }
}

#[test]
fn resetting_a_setting_sends_the_users_value() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 12\n");
    let result = setup.reset_to_config(GAPS, "gaps inner 8\n").unwrap();
    // Sent to every workspace: the config's line sets only the default of new ones.
    assert_eq!(
        result,
        Applied {
            changed: true,
            effect: live(&["gaps inner 8", "gaps inner all set 8"]),
            not_copied: Vec::new(),
        }
    );
    assert_eq!(setup.applier.state().get(GAPS, None), None);
}

#[test]
fn resetting_a_setting_without_a_line_of_the_user_sends_the_default() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 12\n");
    let result = setup.reset_to_config(GAPS, "gaps outer 8\n").unwrap();
    assert_eq!(
        result.effect,
        live(&["gaps inner 0", "gaps inner all set 0"])
    );
    assert_eq!(setup.applier.state().get(GAPS, None), None);
}

#[test]
fn resetting_a_setting_to_the_users_line_resets_its_whole_directive() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows.focused]\ntext = \"#000000\"\nchild_border = \"#3b6e4f\"\n",
    );
    let result = setup
        .reset_to_config(
            "windows.focused.text",
            "client.focused #111111 #222222 #333333\n",
        )
        .unwrap();
    assert_eq!(
        result.effect,
        live(&["client.focused #111111 #222222 #333333 #2e9ef4 #222222"])
    );
    let state = setup.applier.state();
    assert_eq!(state.get("windows.focused.text", None), None);
    assert_eq!(state.get("windows.focused.child_border", None), None);
}

#[test]
fn resetting_a_setting_that_isnt_stored_leaves_its_directive_alone() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[windows.focused]\nchild_border = \"#3b6e4f\"\n",
    );
    let result = setup
        .reset_to_config(
            "windows.focused.text",
            "client.focused #111111 #222222 #333333\n",
        )
        .unwrap();
    assert_eq!(
        result,
        Applied {
            changed: false,
            effect: Effect::NotStored,
            not_copied: Vec::new(),
        }
    );
    assert_eq!(sway.commands(), Vec::<String>::new());
    assert!(
        setup
            .applier
            .state()
            .get("windows.focused.child_border", None)
            .is_some()
    );
}

#[test]
fn a_devices_reset_goes_to_the_value_stored_for_all_rather_than_the_users_line() {
    let sway = obedient(SWAY);
    let setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nrepeat_delay = 300\n",
    );
    let key = "input.keyboard.repeat_delay";
    let setting = crate::registry::Registry::builtin().get(key).unwrap();
    let report = users(key, "input * repeat_delay 400\n");
    let state = setup.applier.state();
    assert!(super::resets_to_users_line(state, setting, None, &report));
    assert!(!super::resets_to_users_line(
        state,
        setting,
        Some("1:1:Keyboard"),
        &report
    ));
    // A risky setting is reset through the safety net only.
    let layout = crate::registry::Registry::builtin().get(LAYOUT).unwrap();
    let report = users(LAYOUT, "input * xkb_layout de\n");
    assert!(!super::resets_to_users_line(state, layout, None, &report));
}

#[test]
fn letting_the_config_win_undoes_everything_if_sway_rejects_it() {
    let sway = FakeSway::with_version(SWAY, |kind, _| {
        message(kind, r#"[{"success": false, "error": "No"}]"#)
    });
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    let result = setup.let_config_win(&users(GAPS, "gaps inner 4\n"));
    assert!(matches!(result, Err(ApplyError::Ipc(_))));
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
}

/// The include status of a user's config with these lines and the include at the end.
fn include_status(lines: &str) -> crate::include::IncludeStatus {
    let main = "/home/me/.config/sway/config";
    let files = crate::sway_config::MemoryFiles::new()
        .var("HOME", "/home/me")
        .file(
            main,
            format!("{lines}include ~/.config/sway/sway-things/*.conf\n"),
        );
    let locations = Locations::new(
        std::path::Path::new("/home/me/.config/sway/sway-things"),
        std::path::Path::new("/home/me/.local/state/sway-things"),
    );
    crate::include::IncludeStatus::detect(Some(std::path::Path::new(main)), &files, &locations)
}

const KEYBOARD_DEVICE: &str = "1:1:AT_Translated_Set_2_keyboard";
const KEYBOARD_EVENTS: &str = "input.keyboard.events";
const TOUCHPAD_EVENTS: &str = "input.touchpad.events";

/// A laptop's sway: one keyboard, one touchpad and the power button, and every command succeeds.
fn laptop() -> FakeSway {
    let replies = laptop_replies();
    FakeSway::with_version(SWAY, move |kind, _| replies(kind))
}

/// What the laptop's sway answers to a message of a kind.
fn laptop_replies() -> impl Fn(u32) -> Vec<u8> + Send + Sync + 'static {
    let inputs = format!(
        r#"[{{"identifier": "{KEYBOARD_DEVICE}", "name": "AT keyboard", "type": "keyboard",
              "libinput": {{"send_events": "enabled"}}}},
            {{"identifier": "{TOUCHPAD}", "name": "Touchpad", "type": "touchpad",
              "libinput": {{"send_events": "enabled"}}}},
            {{"identifier": "0:1:Power_Button", "name": "Power Button", "type": "keyboard",
              "libinput": {{"send_events": "enabled"}}}}]"#
    );
    move |kind| {
        if kind == crate::ipc::wire::GET_INPUTS {
            message(kind, &inputs)
        } else {
            message(kind, r#"[{"success": true}]"#)
        }
    }
}

impl Setup {
    fn try_risky(
        &mut self,
        key: &str,
        device: Option<&str>,
        value: Value,
        users: &str,
    ) -> Result<super::Trial, ApplyError> {
        block_on(
            self.applier
                .try_risky(key, device, value, &include_status(users), &self.access),
        )
        .map(|tried| tried.trial().expect("the change waits to be kept"))
    }
}

impl Setup {
    fn try_risky_reset(
        &mut self,
        key: &str,
        device: Option<&str>,
        users: &str,
    ) -> Result<Option<super::Trial>, ApplyError> {
        block_on(
            self.applier
                .try_risky_reset(key, device, &include_status(users), &self.access),
        )
        .map(super::Tried::trial)
    }

    fn reset_risky_unchecked(
        &mut self,
        key: &str,
        device: Option<&str>,
        users: &str,
    ) -> Result<Applied, ApplyError> {
        block_on(self.applier.reset_risky_unchecked(
            key,
            device,
            &include_status(users),
            &self.access,
        ))
    }
}

fn layouts(layouts: &[&str]) -> Value {
    Value::List(layouts.iter().map(|layout| (*layout).to_owned()).collect())
}

#[test]
fn a_risky_change_is_tried_and_stored_only_when_kept() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let trial = setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    assert_eq!(trial.commands, [r#"input type:keyboard xkb_layout "de""#]);
    assert_eq!(sway.commands(), [r#"input type:keyboard xkb_layout "de""#]);
    // Nothing is stored yet.
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    assert_eq!(setup.applier.save_due(), None);
    let pending = setup.applier.pending().unwrap();
    assert_eq!(
        (pending.key(), pending.value()),
        (LAYOUT, &layouts(&["de"]))
    );
    // The default timeout of the safety net.
    let left = trial.countdown.remaining();
    assert!(
        left <= Duration::from_secs(15) && left > Duration::from_secs(14),
        "{left:?}"
    );

    let kept = setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        kept.effect,
        live(&[r#"input type:keyboard xkb_layout "de""#])
    );
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["de"]))
    );
    assert!(setup.applier.pending().is_none());
    assert!(setup.applier.save_due().is_some());
    // Keeping sent nothing more.
    assert_eq!(sway.commands().len(), 1);
}

#[test]
fn a_change_kept_after_sway_reloaded_waits_for_the_next_reload() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.try_risky(LAYOUT, None, layouts(&["fr"]), "").unwrap();
    setup.applier.reloaded();
    let kept = setup.applier.keep(&setup.access).unwrap();
    assert_eq!(kept.effect, Effect::AfterReload);
    assert_eq!(
        waiting(&setup.applier, crate::live::Until::Reload),
        [LAYOUT]
    );
    block_on(setup.applier.persist(&[], &setup.access)).unwrap();
    setup.applier.reloaded();
    assert!(!setup.applier.waiting().any(crate::live::Until::Reload));
}

#[test]
fn a_revert_sends_the_rest_if_a_command_fails() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let failing = Arc::new(AtomicBool::new(false));
    let fails = Arc::clone(&failing);
    let laptop = laptop_replies();
    let sway = FakeSway::with_version(SWAY, move |kind, payload| {
        if kind == crate::ipc::wire::RUN_COMMAND
            && fails.load(Ordering::Relaxed)
            && payload.contains("xkb_layout")
        {
            return message(kind, r#"[{"success": false, "error": "No"}]"#);
        }
        laptop(kind)
    });
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"us\", \"de\"]\nxkb_variant = [\"dvorak\", \"nodeadkeys\"]\n",
    );
    setup
        .try_risky_all(
            &[
                (LAYOUT, Some(layouts(&["de", "us"]))),
                (VARIANT, Some(layouts(&["nodeadkeys", "dvorak"]))),
            ],
            "",
        )
        .unwrap()
        .unwrap();
    failing.store(true, Ordering::Relaxed);
    let before = sway.commands().len();
    assert!(matches!(
        block_on(setup.applier.revert()),
        Err(ApplyError::Ipc(_))
    ));
    let sent = sway.commands().split_off(before);
    assert!(
        sent.last()
            .is_some_and(|last| last.contains("dvorak,nodeadkeys")),
        "{sent:?}"
    );
}

#[test]
fn reverting_sends_what_was_in_effect() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[app]\nsafety_net_timeout = 5\n\n[input.keyboard]\nxkb_layout = [\"us\", \"de\"]\n",
    );
    let trial = setup.try_risky(LAYOUT, None, layouts(&["fr"]), "").unwrap();
    assert!(trial.countdown.remaining() <= Duration::from_secs(5));
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(
        reverted,
        live(&[r#"input type:keyboard xkb_layout "us,de""#])
    );
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["us", "de"]))
    );
    assert!(setup.applier.pending().is_none());

    // Without a stored value, what the user's config sets comes back.
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .try_risky(
            LAYOUT,
            None,
            layouts(&["fr"]),
            "input type:keyboard xkb_layout de\n",
        )
        .unwrap();
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"input type:keyboard xkb_layout "de""#]));
    assert_eq!(setup.applier.save_due(), None);
}

#[test]
fn one_risky_change_waits_at_a_time() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    assert!(matches!(
        setup.try_risky(
            TOUCHPAD_EVENTS,
            None,
            Value::Choice("enabled".to_owned()),
            ""
        ),
        Err(ApplyError::PendingChange { key: LAYOUT })
    ));
    // A reload would put the stored layout back under the safety net's feet.
    assert!(matches!(
        block_on(setup.applier.reload_sway(&setup.access)),
        Err(ApplyError::PendingChange { key: LAYOUT })
    ));
    block_on(setup.applier.revert()).unwrap();
    assert!(matches!(
        setup.applier.keep(&setup.access),
        Err(ApplyError::NothingPending)
    ));
    assert!(matches!(
        block_on(setup.applier.revert()),
        Err(ApplyError::NothingPending)
    ));
}

#[test]
fn only_risky_settings_go_through_the_safety_net_and_only_in_a_session() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    assert!(matches!(
        setup.try_risky(GAPS, None, Value::Integer(4), ""),
        Err(ApplyError::NotRisky { .. })
    ));
    assert!(matches!(
        setup.set(KEYBOARD_EVENTS, Value::Bool(false)),
        Err(ApplyError::Risky { .. })
    ));
    let mut offline = Setup::offline("version = 1\n");
    let error = offline
        .try_risky(LAYOUT, None, layouts(&["de"]), "")
        .unwrap_err();
    assert!(matches!(error, ApplyError::NoSession { key: LAYOUT }));
    assert_eq!(
        error.to_string(),
        "input.keyboard.xkb_layout can lock you out, so it is only tried in a running sway \
         session, where it can be reverted"
    );
}

#[test]
fn switching_off_the_last_keyboard_or_touchpad_is_refused() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let error = setup
        .try_risky(KEYBOARD_EVENTS, None, Value::Bool(false), "")
        .unwrap_err();
    assert!(matches!(
        error,
        ApplyError::Lockout {
            lockout: Lockout::Keyboard,
            ..
        }
    ));
    assert_eq!(
        error.to_string(),
        "input.keyboard.events wasn't changed: this would turn off the last keyboard you can type with"
    );
    assert!(matches!(
        setup.try_risky(
            KEYBOARD_EVENTS,
            Some(KEYBOARD_DEVICE),
            Value::Bool(false),
            ""
        ),
        Err(ApplyError::Lockout { .. })
    ));
    assert!(matches!(
        setup.try_risky(
            TOUCHPAD_EVENTS,
            None,
            Value::Choice("disabled".to_owned()),
            ""
        ),
        Err(ApplyError::Lockout {
            lockout: Lockout::PointingDevice,
            ..
        })
    ));
    assert_eq!(sway.commands(), Vec::<String>::new());
    // Off while a mouse is connected leaves the touchpad usable without one.
    let trial = setup
        .try_risky(
            TOUCHPAD_EVENTS,
            Some(TOUCHPAD),
            Value::Choice("disabled_on_external_mouse".to_owned()),
            "",
        )
        .unwrap();
    assert_eq!(
        trial.commands,
        [format!(
            r#"input "{TOUCHPAD}" events disabled_on_external_mouse"#
        )]
    );
}

#[test]
fn an_unchecked_risky_change_is_stored_but_still_protected() {
    // In a session: sent and stored at once.
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let applied = block_on(setup.applier.set_risky_unchecked(
        LAYOUT,
        None,
        layouts(&["de"]),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(
        applied.effect,
        live(&[r#"input type:keyboard xkb_layout "de""#])
    );
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["de"]))
    );
    assert!(matches!(
        block_on(setup.applier.set_risky_unchecked(
            KEYBOARD_EVENTS,
            None,
            Value::Bool(false),
            &setup.access
        )),
        Err(ApplyError::Lockout { .. })
    ));

    // Without a session the devices aren't known: a whole type can't be switched off, one
    // device can.
    let mut offline = Setup::offline("version = 1\n");
    assert!(matches!(
        block_on(offline.applier.set_risky_unchecked(
            KEYBOARD_EVENTS,
            None,
            Value::Bool(false),
            &offline.access
        )),
        Err(ApplyError::Lockout {
            lockout: Lockout::Keyboard,
            ..
        })
    ));
    let applied = block_on(offline.applier.set_risky_unchecked(
        KEYBOARD_EVENTS,
        Some(KEYBOARD_DEVICE),
        Value::Bool(false),
        &offline.access,
    ))
    .unwrap();
    assert_eq!(applied.effect, Effect::NoSession);
    assert_eq!(
        offline
            .applier
            .state()
            .get(KEYBOARD_EVENTS, Some(KEYBOARD_DEVICE)),
        Some(&Value::Bool(false))
    );
}

#[test]
fn a_risky_reset_is_tried_and_removes_the_value_only_when_kept() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"de\"]\n",
    );
    let trial = setup.try_risky_reset(LAYOUT, None, "").unwrap().unwrap();
    assert_eq!(trial.commands, [r#"input type:keyboard xkb_layout "us""#]);
    // Nothing is removed yet.
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["de"]))
    );
    assert_eq!(setup.applier.save_due(), None);
    let pending = setup.applier.pending().unwrap();
    assert!(pending.is_reset());
    assert_eq!(pending.value(), &layouts(&["us"]));

    let kept = setup.applier.keep(&setup.access).unwrap();
    assert!(kept.changed);
    assert_eq!(
        kept.effect,
        live(&[r#"input type:keyboard xkb_layout "us""#])
    );
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    assert!(setup.applier.save_due().is_some());
    assert_eq!(sway.commands().len(), 1);

    // Nothing stored, nothing to try.
    assert!(setup.try_risky_reset(LAYOUT, None, "").unwrap().is_none());
    assert!(setup.applier.pending().is_none());
    assert_eq!(sway.commands().len(), 1);
}

#[test]
fn a_risky_reset_tries_what_the_users_config_sets_and_reverts_to_the_stored_value() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"us\"]\n",
    );
    let trial = setup
        .try_risky_reset(LAYOUT, None, "input type:keyboard xkb_layout de\n")
        .unwrap()
        .unwrap();
    assert_eq!(trial.commands, [r#"input type:keyboard xkb_layout "de""#]);
    assert_eq!(
        setup.applier.pending().map(super::Pending::value),
        Some(&layouts(&["de"]))
    );
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"input type:keyboard xkb_layout "us""#]));
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["us"]))
    );
    assert!(setup.applier.pending().is_none());
}

#[test]
fn a_risky_reset_of_one_device_tries_the_value_of_its_type() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        &format!(
            "version = 1\n\n[input.keyboard]\nxkb_layout = [\"fr\"]\n\n\
             [device.\"{KEYBOARD_DEVICE}\".input.keyboard]\nxkb_layout = [\"de\"]\n"
        ),
    );
    let trial = setup
        .try_risky_reset(LAYOUT, Some(KEYBOARD_DEVICE), "")
        .unwrap()
        .unwrap();
    assert_eq!(
        trial.commands,
        [format!(r#"input "{KEYBOARD_DEVICE}" xkb_layout "fr""#)]
    );
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get(LAYOUT, Some(KEYBOARD_DEVICE)),
        None
    );
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["fr"]))
    );
}

#[test]
fn a_risky_reset_is_refused_like_a_risky_change() {
    // The user's config switches the keyboards off, so removing the stored value would too.
    let sway = laptop();
    let stored = "version = 1\n\n[input.keyboard]\nevents = true\n";
    let users = "input type:keyboard events disabled\n";
    let mut setup = Setup::live(&sway, stored);
    assert!(matches!(
        setup.try_risky_reset(KEYBOARD_EVENTS, None, users),
        Err(ApplyError::Lockout {
            lockout: Lockout::Keyboard,
            ..
        })
    ));
    assert!(matches!(
        setup.reset_risky_unchecked(KEYBOARD_EVENTS, None, users),
        Err(ApplyError::Lockout { .. })
    ));
    assert_eq!(sway.commands(), Vec::<String>::new());
    assert_eq!(
        setup.applier.state().get(KEYBOARD_EVENTS, None),
        Some(&Value::Bool(true))
    );

    // One change at a time, only risky settings, only in a session.
    setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    assert!(matches!(
        setup.try_risky_reset(KEYBOARD_EVENTS, None, ""),
        Err(ApplyError::PendingChange { key: LAYOUT })
    ));
    assert!(matches!(
        setup.reset_risky_unchecked(KEYBOARD_EVENTS, None, ""),
        Err(ApplyError::PendingChange { key: LAYOUT })
    ));
    block_on(setup.applier.revert()).unwrap();
    assert!(matches!(
        setup.try_risky_reset(GAPS, None, ""),
        Err(ApplyError::NotRisky { .. })
    ));
    let mut offline = Setup::offline(stored);
    assert!(matches!(
        offline.try_risky_reset(KEYBOARD_EVENTS, None, ""),
        Err(ApplyError::NoSession { .. })
    ));
}

#[test]
fn an_unchecked_risky_reset_removes_the_value_but_is_still_protected() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"de\"]\n",
    );
    let applied = setup
        .reset_risky_unchecked(LAYOUT, None, "input type:keyboard xkb_layout fr\n")
        .unwrap();
    assert!(applied.changed);
    assert_eq!(
        applied.effect,
        live(&[r#"input type:keyboard xkb_layout "fr""#])
    );
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    assert!(setup.applier.save_due().is_some());
    let applied = setup.reset_risky_unchecked(LAYOUT, None, "").unwrap();
    assert_eq!(
        applied,
        Applied {
            changed: false,
            effect: Effect::NotStored,
            not_copied: Vec::new(),
        }
    );

    // Without a session the devices aren't known: what would switch off a whole type is
    // refused.
    let mut offline = Setup::offline("version = 1\n\n[input.keyboard]\nevents = true\n");
    assert!(matches!(
        offline.reset_risky_unchecked(
            KEYBOARD_EVENTS,
            None,
            "input type:keyboard events disabled\n"
        ),
        Err(ApplyError::Lockout {
            lockout: Lockout::Keyboard,
            ..
        })
    ));
    let applied = offline
        .reset_risky_unchecked(KEYBOARD_EVENTS, None, "")
        .unwrap();
    assert_eq!(applied.effect, Effect::NoSession);
    assert_eq!(offline.applier.state().get(KEYBOARD_EVENTS, None), None);
}

const VARIANT: &str = "input.keyboard.xkb_variant";

impl Setup {
    fn try_risky_all(
        &mut self,
        changes: &[(&str, Option<Value>)],
        users: &str,
    ) -> Result<Option<super::Trial>, ApplyError> {
        block_on(
            self.applier
                .try_risky_all(None, changes, &include_status(users), &self.access),
        )
        .map(super::Tried::trial)
    }
}

#[test]
fn layouts_and_variants_are_tried_kept_and_reverted_as_one_change() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"us\", \"de\"]\nxkb_variant = [\"dvorak\", \"nodeadkeys\"]\n",
    );
    // Swapped: the variants are cleared first, so no command pairs a layout with a variant
    // of the other one.
    let trial = setup
        .try_risky_all(
            &[
                (LAYOUT, Some(layouts(&["de", "us"]))),
                (VARIANT, Some(layouts(&["nodeadkeys", "dvorak"]))),
            ],
            "",
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        trial.commands,
        [
            r#"input type:keyboard xkb_variant ",""#,
            r#"input type:keyboard xkb_layout "de,us""#,
            r#"input type:keyboard xkb_variant "nodeadkeys,dvorak""#,
        ]
    );
    let pending = setup.applier.pending().unwrap();
    let keys: Vec<&str> = pending.values().map(|value| value.key).collect();
    assert_eq!((pending.key(), keys), (LAYOUT, vec![LAYOUT, VARIANT]));
    // Another risky change waits for this one.
    assert!(matches!(
        setup.try_risky(KEYBOARD_EVENTS, None, Value::Bool(true), ""),
        Err(ApplyError::PendingChange { key: LAYOUT })
    ));

    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(
        reverted,
        live(&[
            r#"input type:keyboard xkb_variant ",""#,
            r#"input type:keyboard xkb_layout "us,de""#,
            r#"input type:keyboard xkb_variant "dvorak,nodeadkeys""#,
        ])
    );

    // A layout removed with its variant, then kept: both are stored.
    let trial = setup
        .try_risky_all(
            &[
                (LAYOUT, Some(layouts(&["de"]))),
                (VARIANT, Some(layouts(&["nodeadkeys"]))),
            ],
            "",
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        trial.commands,
        [
            r#"input type:keyboard xkb_variant ",""#,
            r#"input type:keyboard xkb_layout "de""#,
            r#"input type:keyboard xkb_variant "nodeadkeys""#,
        ]
    );
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["de"]))
    );
    assert_eq!(
        setup.applier.state().get(VARIANT, None),
        Some(&layouts(&["nodeadkeys"]))
    );
}

#[test]
fn another_change_of_the_keymap_keeps_the_one_that_waits() {
    const OPTIONS: &str = "input.keyboard.xkb_options";
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"us\", \"de\", \"fr\"]\n",
    );
    let stored = |setup: &Setup| setup.applier.state().get(LAYOUT, None).cloned();
    setup
        .try_risky(LAYOUT, None, layouts(&["us", "de"]), "")
        .unwrap();
    // The same again still waits.
    setup
        .try_risky(LAYOUT, None, layouts(&["us", "de"]), "")
        .unwrap();
    assert_eq!(stored(&setup), Some(layouts(&["us", "de", "fr"])));

    setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    assert_eq!(stored(&setup), Some(layouts(&["us", "de"])));
    assert_eq!(setup.applier.pending().unwrap().value(), &layouts(&["de"]));
    // Only the last one goes back.
    assert_eq!(
        block_on(setup.applier.revert()).unwrap(),
        live(&[r#"input type:keyboard xkb_layout "us,de""#])
    );
    assert_eq!(stored(&setup), Some(layouts(&["us", "de"])));

    // The same between two settings of the keymap.
    setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    setup
        .try_risky(OPTIONS, None, layouts(&["ctrl:nocaps"]), "")
        .unwrap();
    assert_eq!(stored(&setup), Some(layouts(&["de"])));
    assert_eq!(setup.applier.pending().unwrap().key(), OPTIONS);
}

#[test]
fn the_change_that_waits_isnt_kept_if_the_next_one_fails() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.try_risky(LAYOUT, None, layouts(&["de"]), "").unwrap();
    let too_many = Value::List(vec!["nodeadkeys".to_owned(); 2]);
    assert!(setup.try_risky(VARIANT, None, too_many, "").is_err());
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    assert_eq!(setup.applier.save_due(), None);
    assert_eq!(setup.applier.pending().unwrap().value(), &layouts(&["de"]));
}

#[test]
fn a_layout_added_after_the_others_is_stored_at_once() {
    let sway = laptop();
    // A variant is left over from a layout that is gone.
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_variant = [\"\", \"dvorak\"]\n",
    );
    let users = "input type:keyboard xkb_layout de\n";
    let waits = setup
        .try_risky_all(
            &[
                (LAYOUT, Some(layouts(&["de", "us"]))),
                (VARIANT, Some(layouts(&[]))),
            ],
            users,
        )
        .unwrap();
    assert!(waits.is_none());
    assert!(setup.applier.pending().is_none());
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["de", "us"]))
    );
    assert_eq!(
        setup.applier.state().get(VARIANT, None),
        Some(&layouts(&[]))
    );
    assert_eq!(
        sway.commands().last().map(String::as_str),
        Some(r#"input type:keyboard xkb_variant ",""#)
    );

    // It keeps what waits, and isn't lost with it.
    setup
        .try_risky(LAYOUT, None, layouts(&["us", "de"]), users)
        .unwrap();
    let waits = setup.try_risky_all(&[(LAYOUT, Some(layouts(&["us", "de", "fr"])))], users);
    assert!(waits.unwrap().is_none());
    assert_eq!(
        setup.applier.state().get(LAYOUT, None),
        Some(&layouts(&["us", "de", "fr"]))
    );

    // Before the others, or with another variant for one of them, it waits.
    for changes in [
        vec![(LAYOUT, Some(layouts(&["gb", "us", "de", "fr"])))],
        vec![
            (LAYOUT, Some(layouts(&["us", "de", "fr", "gb"]))),
            (VARIANT, Some(layouts(&["dvorak"]))),
        ],
    ] {
        assert!(setup.try_risky_all(&changes, users).unwrap().is_some());
        block_on(setup.applier.revert()).unwrap();
    }
}

#[test]
fn layouts_and_variants_are_reset_together() {
    let sway = laptop();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[input.keyboard]\nxkb_layout = [\"us\", \"de\"]\nxkb_variant = [\"\", \"nodeadkeys\"]\n",
    );
    let trial = setup
        .try_risky_all(
            &[(LAYOUT, None), (VARIANT, None)],
            "input type:keyboard xkb_layout fr\n",
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        trial.commands,
        [
            r#"input type:keyboard xkb_variant ",""#,
            r#"input type:keyboard xkb_layout "fr""#,
            r#"input type:keyboard xkb_variant """#,
        ]
    );
    let pending = setup.applier.pending().unwrap();
    assert!(pending.values().all(|value| value.reset));
    assert_eq!(pending.value(), &layouts(&["fr"]));
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    assert_eq!(setup.applier.state().get(VARIANT, None), None);

    // Nothing stored, nothing to try.
    assert!(
        setup
            .try_risky_all(&[(LAYOUT, None), (VARIANT, None)], "")
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_change_of_several_settings_is_refused_like_one() {
    let sway = laptop();
    let mut setup = Setup::live(&sway, "version = 1\n");
    assert!(matches!(
        setup.try_risky_all(
            &[
                (LAYOUT, Some(layouts(&["de"]))),
                (GAPS, Some(Value::Integer(4)))
            ],
            ""
        ),
        Err(ApplyError::NotRisky { key: GAPS })
    ));
    let mut offline = Setup::offline("version = 1\n");
    assert!(matches!(
        offline.try_risky_all(&[(LAYOUT, Some(layouts(&["de"])))], ""),
        Err(ApplyError::NoSession { key: LAYOUT })
    ));
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

const WORKSPACE_LAYOUT: &str = "behavior.workspace_layout";
const XWAYLAND: &str = "behavior.xwayland";

fn choice(id: &str) -> Value {
    Value::Choice(id.to_owned())
}

fn waiting(applier: &Applier<FakeValidator>, until: super::Until) -> Vec<&'static str> {
    applier
        .waiting()
        .until(until)
        .map(|change| change.key)
        .collect()
}

#[test]
fn a_change_for_the_config_only_waits_for_a_reload_of_sway() {
    use super::Until;
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.set(GAPS, Value::Integer(8)).unwrap();
    assert!(!setup.applier.waiting().any(Until::Reload));

    setup.set(WORKSPACE_LAYOUT, choice("tabbed")).unwrap();
    setup.set(WORKSPACE_LAYOUT, choice("stacking")).unwrap();
    assert_eq!(waiting(&setup.applier, Until::Reload), [WORKSPACE_LAYOUT]);
    assert_eq!(
        setup.applier.waiting().get(WORKSPACE_LAYOUT, None),
        Some(Until::Reload)
    );
    // Back to what sway runs with: nothing waits.
    setup.reset(WORKSPACE_LAYOUT).unwrap();
    assert!(!setup.applier.waiting().any(Until::Reload));

    // The reload writes the files first, then asks sway.
    setup.set(WORKSPACE_LAYOUT, choice("tabbed")).unwrap();
    block_on(setup.applier.reload_sway(&setup.access)).unwrap();
    assert_eq!(sway.commands().last().map(String::as_str), Some("reload"));
    assert_eq!(
        setup.generated(ConfigFile::Behavior),
        format!("{HEADER}workspace_layout tabbed\n")
    );
    assert!(!setup.applier.waiting().any(Until::Reload));

    // Back to the default is a change too now, since sway runs with tabbed.
    setup.reset(WORKSPACE_LAYOUT).unwrap();
    assert_eq!(waiting(&setup.applier, Until::Reload), [WORKSPACE_LAYOUT]);
}

#[test]
fn a_change_for_the_next_login_outlasts_a_reload() {
    use super::Until;
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let applied = setup.set(XWAYLAND, choice("disable")).unwrap();
    assert_eq!(applied.effect, Effect::AfterRelogin);
    assert_eq!(waiting(&setup.applier, Until::Relogin), [XWAYLAND]);
    assert!(!setup.applier.waiting().any(Until::Reload));
    block_on(setup.applier.reload_sway(&setup.access)).unwrap();
    assert_eq!(waiting(&setup.applier, Until::Relogin), [XWAYLAND]);
}

#[test]
fn a_reload_from_elsewhere_only_counts_for_written_changes() {
    use super::Until;
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.set(WORKSPACE_LAYOUT, choice("tabbed")).unwrap();
    // Not saved yet: sway read the old file.
    setup.applier.reloaded();
    assert_eq!(waiting(&setup.applier, Until::Reload), [WORKSPACE_LAYOUT]);
    setup.persist(&[]);
    setup.applier.reloaded();
    assert!(!setup.applier.waiting().any(Until::Reload));
}

#[test]
fn a_reload_of_sway_is_refused_when_it_couldnt_apply_the_changes() {
    let mut setup = Setup::offline("version = 1\n");
    setup.set(WORKSPACE_LAYOUT, choice("tabbed")).unwrap();
    // Nothing waits: sway reads the files when it starts.
    assert!(!setup.applier.waiting().any(super::Until::Reload));
    assert!(matches!(
        block_on(setup.applier.reload_sway(&setup.access)),
        Err(ApplyError::ReloadWithoutSession)
    ));

    // A generated file that was changed outside isn't replaced, so sway wouldn't read the change.
    let sway = obedient(SWAY);
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[behavior]\nworkspace_layout = \"stacking\"\n",
    );
    setup.persist(&[]);
    let behavior = setup.applier.locations().path(ConfigFile::Behavior);
    fs::write(&behavior, format!("{HEADER}workspace_layout default\n")).unwrap();
    setup.set(WORKSPACE_LAYOUT, choice("tabbed")).unwrap();
    match block_on(setup.applier.reload_sway(&setup.access)) {
        Err(ApplyError::Unwritten { files }) => assert_eq!(files, [ConfigFile::Behavior]),
        other => panic!("{other:?}"),
    }
    assert!(!sway.commands().iter().any(|command| command == "reload"));
}

#[test]
fn changes_on_disk_for_the_config_only_wait_for_a_reload_of_sway() {
    use super::Until;
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup.persist(&[]);
    fs::write(
        setup.settings(),
        "version = 1\n\n[behavior]\nworkspace_layout = \"tabbed\"\n\n[input.keyboard]\n\
         xkb_layout = [\"de\"]\n",
    )
    .unwrap();
    block_on(setup.applier.reload(&setup.access));
    // The risky layout is left to the safety net.
    assert_eq!(waiting(&setup.applier, Until::Reload), [WORKSPACE_LAYOUT]);
}

/// A GSettings store that refuses every value.
#[derive(Debug)]
struct Refusing;
impl GSettingsStore for Refusing {
    fn set(&self, key: GSettingsKey, _: &Value) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
    fn reset(&self, key: GSettingsKey) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
    fn value(&self, _: GSettingsKey) -> Option<Value> {
        None
    }
    fn check(&self, key: GSettingsKey, _: &Value) -> Result<(), GSettingsError> {
        Err(GSettingsError::NoSchema { key })
    }
}

#[test]
fn the_cursor_is_copied_to_gsettings_and_reset_there() {
    use crate::gsettings::MemoryGSettings;

    let store = MemoryGSettings::default();
    let mut setup = Setup::offline("version = 1\n");
    setup.applier.set_gsettings(Box::new(store.clone()));
    let theme = || store.get("org.gnome.desktop.interface", "cursor-theme");
    let size = || store.get("org.gnome.desktop.interface", "cursor-size");

    let applied = setup
        .set("cursor.theme", Value::Text("Bibata".to_owned()))
        .unwrap();
    assert_eq!(applied.not_copied, []);
    assert_eq!(theme(), Some(Value::Text("Bibata".to_owned())));
    // The size isn't stored, so its key stays at its default.
    assert_eq!(size(), None);
    setup.set("cursor.size", Value::Integer(48)).unwrap();
    assert_eq!(size(), Some(Value::Integer(48)));
    // Settings without a key aren't copied.
    setup.set(GAPS, Value::Integer(4)).unwrap();
    assert_eq!(theme(), Some(Value::Text("Bibata".to_owned())));

    setup.reset("cursor.theme").unwrap();
    assert_eq!(theme(), None);
    assert_eq!(size(), Some(Value::Integer(48)));

    // A store that refuses: the change is made and the key reported.
    setup.applier.set_gsettings(Box::new(Refusing));
    let applied = setup.set("cursor.size", Value::Integer(32)).unwrap();
    assert!(applied.changed);
    assert_eq!(applied.not_copied.len(), 2);
    assert_eq!(
        setup.applier.state().get("cursor.size", None),
        Some(&Value::Integer(32))
    );
}

/// A desk with two outputs, `A B C` on and `D E F` off, that records the commands.
fn desk() -> FakeSway {
    let outputs = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60000},
                 {"width": 1280, "height": 720, "refresh": 60000}],
       "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
       "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"name": "HDMI-A-1", "active": false, "primary": false, "make": "D", "model": "E",
       "serial": "F", "modes": [], "rect": {"x": 0, "y": 0, "width": 0, "height": 0}}
    ]"#;
    FakeSway::with_version(SWAY, move |kind, _| match kind {
        crate::ipc::wire::GET_OUTPUTS => message(kind, outputs),
        crate::ipc::wire::GET_INPUTS => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    })
}

const MODE: &str = "output.mode";
const ENABLED: &str = "output.enabled";
const SCALE: &str = "output.scale";
const PANEL: &str = "A B C";

#[test]
fn switching_off_the_last_output_that_is_on_is_refused() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let error = setup
        .try_risky(ENABLED, Some(PANEL), Value::Bool(false), "")
        .unwrap_err();
    assert!(
        matches!(
            error,
            ApplyError::Lockout {
                lockout: Lockout::Display,
                ..
            }
        ),
        "{error}"
    );
    // Every output at once is never switched: one at a time.
    assert!(matches!(
        setup.try_risky(ENABLED, None, Value::Bool(false), ""),
        Err(ApplyError::State(StateError::OneAtATime { .. }))
    ));
    // The output that is off already can be switched off: stored, nothing to try.
    let tried = block_on(setup.applier.try_risky(
        ENABLED,
        Some("D E F"),
        Value::Bool(false),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert!(matches!(tried, super::Tried::Stored(_)), "{tried:?}");
    assert!(
        sway.commands()
            .iter()
            .all(|command| !command.contains("A B C"))
    );

    // Without a session, one output can be switched off.
    let mut offline = Setup::offline("version = 1\n");
    block_on(offline.applier.set_risky_unchecked(
        ENABLED,
        Some(PANEL),
        Value::Bool(false),
        &offline.access,
    ))
    .unwrap();
}

#[test]
fn a_mode_sway_chose_is_what_a_revert_restores() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let trial = setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    assert_eq!(trial.commands, [r#"output "A B C" mode 1280x720"#]);
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"output "A B C" mode 1920x1080@60Hz"#]));
    assert_eq!(setup.applier.state().get(MODE, Some(PANEL)), None);
}

#[test]
fn values_sway_has_no_command_for_wait_for_a_reload() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nscale = 1.5\nmode = \"1280x720\"\n",
    );
    // No command hands the scale back to sway's choice: it is removed and waits for a reload.
    let reset = block_on(setup.applier.reset(SCALE, Some(PANEL), &setup.access)).unwrap();
    assert_eq!(reset.effect, Effect::AfterReload);
    assert_eq!(setup.applier.state().get(SCALE, Some(PANEL)), None);
    // A mode sway is to choose again: nothing to try, so it is removed at once.
    let tried = block_on(setup.applier.try_risky_reset(
        MODE,
        Some(PANEL),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(
        tried,
        super::Tried::Stored(Applied {
            changed: true,
            effect: Effect::AfterReload,
            not_copied: Vec::new(),
        })
    );
    assert_eq!(setup.applier.pending().map(super::Pending::key), None);
    assert_eq!(setup.applier.state().get(MODE, Some(PANEL)), None);
    assert_eq!(waiting(&setup.applier, super::Until::Reload), [SCALE, MODE]);
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

#[test]
fn an_empty_mode_is_stored_without_a_trial_and_without_an_error() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nmode = \"1280x720\"\n",
    );
    let tried = block_on(setup.applier.try_risky(
        MODE,
        Some(PANEL),
        Value::Text(String::new()),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert!(matches!(
        tried,
        super::Tried::Stored(Applied {
            effect: Effect::AfterReload,
            ..
        })
    ));
    assert_eq!(
        setup.applier.state().get(MODE, Some(PANEL)),
        Some(&Value::Text(String::new()))
    );
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

#[test]
fn a_reset_mode_falls_back_to_the_users_line_for_the_outputs_name() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nmode = \"1920x1080\"\n",
    );
    // The user's config names the output by its connector; the reset tries that mode.
    let trial = setup
        .try_risky_reset(MODE, Some(PANEL), "output eDP-1 mode 1280x720\n")
        .unwrap()
        .unwrap();
    assert_eq!(trial.commands, [r#"output "A B C" mode 1280x720"#]);
    block_on(setup.applier.revert()).unwrap();
}

#[test]
fn the_mode_of_an_output_that_is_off_is_stored_at_once() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let tried = block_on(setup.applier.try_risky(
        MODE,
        Some("D E F"),
        Value::Text("1280x720".to_owned()),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(
        tried,
        super::Tried::Stored(Applied {
            changed: true,
            effect: live(&[r#"output "D E F" mode 1280x720"#]),
            not_copied: Vec::new(),
        })
    );
    assert!(setup.applier.pending().is_none());
    assert_eq!(
        setup.applier.state().get(MODE, Some("D E F")),
        Some(&Value::Text("1280x720".to_owned()))
    );
}

#[test]
fn a_kept_mode_no_longer_waits_for_a_reload() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nmode = \"1280x720\"\n",
    );
    setup.try_risky_reset(MODE, Some(PANEL), "").unwrap();
    assert_eq!(waiting(&setup.applier, super::Until::Reload), [MODE]);
    // The output runs with that mode already: stored at once, nothing to try.
    let tried = block_on(setup.applier.try_risky(
        MODE,
        Some(PANEL),
        Value::Text("1920x1080@60Hz".to_owned()),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert!(matches!(tried, super::Tried::Stored(_)), "{tried:?}");
    assert_eq!(
        waiting(&setup.applier, super::Until::Reload),
        [] as [&str; 0]
    );
}

#[test]
fn a_scale_for_every_display_keeps_each_displays_own_one() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nscale = 1.5\n",
    );
    let applied = setup.set(SCALE, Value::Decimal(2.0)).unwrap();
    assert_eq!(
        applied.effect,
        live(&["output * scale 2", r#"output "A B C" scale 1.5"#])
    );
}

#[test]
fn a_display_the_guard_switched_on_is_never_switched_off_by_a_revert() {
    // The panel is stored as off, but `hook displays` switched it on: it is the only one on.
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nenabled = false\n",
    );
    let tried = block_on(setup.applier.try_risky(
        ENABLED,
        Some(PANEL),
        Value::Bool(true),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    // It is on already: nothing to try, nothing a revert could switch off.
    assert!(matches!(tried, super::Tried::Stored(_)), "{tried:?}");
    assert!(matches!(
        block_on(setup.applier.revert()),
        Err(ApplyError::NothingPending)
    ));
    assert!(
        sway.commands()
            .iter()
            .all(|command| !command.contains("disable"))
    );
    assert_eq!(
        setup.applier.state().get(ENABLED, Some(PANEL)),
        Some(&Value::Bool(true))
    );
}

#[test]
fn a_revert_brings_back_the_mode_the_display_ran_with() {
    // Stored 1280x720, but the panel runs with 1920x1080 (set from elsewhere).
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nmode = \"1280x720@60Hz\"\n",
    );
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"output "A B C" mode 1920x1080@60Hz"#]));
}

#[test]
fn a_revert_switches_back_on_a_display_the_guard_switched_on() {
    // Both on; the panel is stored as off, but `hook displays` switched it on.
    let outputs = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "modes": [], "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"name": "HDMI-A-1", "active": true, "primary": false, "make": "D", "model": "E",
       "serial": "F", "modes": [], "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    let sway = FakeSway::with_version(SWAY, move |kind, _| match kind {
        crate::ipc::wire::GET_OUTPUTS => message(kind, outputs),
        crate::ipc::wire::GET_INPUTS => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nenabled = false\n",
    );
    setup
        .try_risky(ENABLED, Some(PANEL), Value::Bool(false), "")
        .unwrap();
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"output "A B C" enable"#]));
}

#[test]
fn resetting_a_display_the_guard_switched_on_never_switches_it_off_on_a_revert() {
    // The panel is stored as off, `hook displays` switched it on, and it is the only one on.
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\n[display.\"A B C\".output]\nenabled = false\n",
    );
    setup.try_risky_reset(ENABLED, Some(PANEL), "").unwrap();
    block_on(setup.applier.revert()).unwrap();
    assert!(
        sway.commands()
            .iter()
            .all(|command| !command.contains("disable")),
        "{:?}",
        sway.commands()
    );
}

#[test]
fn another_value_while_a_trial_waits_takes_its_place() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    // The same value again: the trial that waits, nothing sent.
    let sent = sway.commands().len();
    let again = setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    assert_eq!(again.commands, [r#"output "A B C" mode 1280x720"#]);
    assert_eq!(sway.commands().len(), sent);
    // Another one: tried in its place.
    let other = setup
        .try_risky(MODE, Some(PANEL), Value::Text("1920x1080".to_owned()), "")
        .unwrap();
    assert_eq!(other.commands, [r#"output "A B C" mode 1920x1080"#]);
    // A revert brings back what was before the first.
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"output "A B C" mode 1920x1080@60Hz"#]));
    // Another setting still waits for the first to be kept or reverted.
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    assert!(matches!(
        block_on(setup.applier.try_risky(
            ENABLED,
            Some("D E F"),
            Value::Bool(true),
            &include_status(""),
            &setup.access,
        )),
        Err(ApplyError::PendingChange { .. })
    ));
}

#[test]
fn a_value_that_runs_already_still_waits_when_it_replaces_a_trial() {
    // The stand-in keeps reporting 1920x1080@60Hz: as if the trial had gone back there.
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    let tried = block_on(setup.applier.try_risky(
        MODE,
        Some(PANEL),
        Value::Text("1920x1080@60Hz".to_owned()),
        &include_status(""),
        &setup.access,
    ))
    .unwrap();
    assert!(matches!(tried, super::Tried::Waits(_)), "{tried:?}");
    assert_eq!(setup.applier.state().get(MODE, Some(PANEL)), None);
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert_eq!(reverted, live(&[r#"output "A B C" mode 1920x1080@60Hz"#]));
}

#[test]
fn while_kanshi_sets_up_the_displays_their_changes_are_stored_as_always() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    let applied = block_on(setup.applier.set(
        SCALE,
        Some(PANEL),
        Value::Decimal(1.5),
        &setup.access,
    ))
    .unwrap();
    assert_eq!(applied.effect, live(&[r#"output "A B C" scale 1.5"#]));
    assert!(applied.changed);
    // Stored, so the page shows exactly it and the profile of the combination is made of it.
    assert_eq!(
        setup.applier.state().get(SCALE, Some(PANEL)),
        Some(&Value::Decimal(1.5))
    );
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get(MODE, Some(PANEL)),
        Some(&Value::Text("1280x720".to_owned()))
    );
    // None of it is in the generated file: kanshi sets the displays up.
    let output = setup
        .applier
        .generate()
        .into_iter()
        .find(|file| file.file() == crate::registry::ConfigFile::Output)
        .unwrap()
        .text();
    assert!(!output.contains("scale 1.5"), "{output}");
}

#[test]
fn while_kanshi_sets_up_the_displays_a_value_for_every_display_replaces_the_stored_one() {
    let sway = desk();
    // Stored for every display while sway set them up.
    let mut setup = Setup::live(&sway, "version = 1\n\n[output]\nscale = 2.0\n");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    let applied = setup.set(SCALE, Value::Decimal(1.5)).unwrap();
    assert!(applied.changed);
    // Each display has its own now, and the old one for all of them no longer says otherwise.
    assert_eq!(setup.applier.state().get(SCALE, None), None);
    assert_eq!(
        setup.applier.state().get(SCALE, Some(PANEL)),
        Some(&Value::Decimal(1.5))
    );
    let mut setup = Setup::live(&sway, "version = 1\n\n[output]\nscale = 2.0\n");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    assert!(setup.reset(SCALE).unwrap().changed);
    assert_eq!(setup.applier.state().get(SCALE, None), None);
}

#[test]
fn while_kanshi_sets_up_the_displays_they_change_only_in_a_session() {
    let mut setup = Setup::offline("version = 1\n");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    // Stored, it would reach neither sway's lines nor a profile of kanshi's.
    assert!(matches!(
        block_on(setup.applier.set(
            SCALE,
            Some(PANEL),
            Value::Decimal(1.5),
            &setup.access
        )),
        Err(ApplyError::DisplaysNeedSession { key }) if key == SCALE
    ));
    assert!(matches!(
        block_on(setup.applier.reset(SCALE, Some(PANEL), &setup.access)),
        Err(ApplyError::DisplaysNeedSession { .. })
    ));
    assert_eq!(setup.applier.state().get(SCALE, Some(PANEL)), None);
    // Other settings change as always.
    assert!(setup.set("windows.gaps.inner", Value::Integer(4)).is_ok());
}

#[test]
fn the_stored_displays_follow_the_combination_kanshi_set_up() {
    let sway = desk();
    // A value of another combination's display, and one of the panel kanshi changed since.
    let mut setup = Setup::live(
        &sway,
        "version = 1\n\
         [display.\"X Y Z\".output]\nscale = 2.0\n\
         [display.\"A B C\".output]\nscale = 1.5\n",
    );
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    // Never set up here: what the displays run with.
    assert!(block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    let state = setup.applier.state();
    // Held by no remembered combination: it stays.
    assert_eq!(state.get(SCALE, Some("X Y Z")), Some(&Value::Decimal(2.0)));
    assert_eq!(state.get(SCALE, Some(PANEL)), Some(&Value::Decimal(1.0)));
    assert_eq!(
        state.get(MODE, Some(PANEL)),
        Some(&Value::Text("1920x1080@60Hz".to_owned()))
    );
    assert_eq!(state.get(ENABLED, Some("D E F")), Some(&Value::Bool(false)));
    // Nothing more to follow.
    assert!(!block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    // Once a remembered combination holds the other display, its value goes: it comes back
    // with that combination.
    let other: Vec<crate::ipc::types::Output> = serde_json::from_str(
        r#"[{"name": "DP-9", "active": true, "primary": false, "make": "X", "model": "Y",
             "serial": "Z", "modes": []}]"#,
    )
    .unwrap();
    let mut profiles =
        crate::outputs::profiles::Profiles::empty(&setup.dir.path().join("displays.toml"));
    profiles.remember(
        crate::outputs::profiles::Profile::capture(&crate::sway_outputs::Outputs::new(&other))
            .unwrap(),
    );
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_profiles(profiles);
    assert!(block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    let state = setup.applier.state();
    assert_eq!(state.get(SCALE, Some("X Y Z")), None);
    assert_eq!(state.get(SCALE, Some(PANEL)), Some(&Value::Decimal(1.0)));
    // A change made here isn't undone before it is remembered.
    block_on(
        setup
            .applier
            .set(SCALE, Some(PANEL), Value::Decimal(1.25), &setup.access),
    )
    .unwrap();
    assert!(!block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    assert_eq!(
        setup.applier.state().get(SCALE, Some(PANEL)),
        Some(&Value::Decimal(1.25))
    );
}

#[test]
fn a_change_not_saved_yet_is_remembered_for_the_displays_that_went() {
    let desk = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
       "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
       "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"name": "HDMI-A-1", "active": true, "primary": false, "make": "D", "model": "E",
       "serial": "F", "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
       "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
       "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    let alone = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "scale": 1.0, "transform": "normal",
       "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
       "current_mode": {"width": 1920, "height": 1080, "refresh": 60000},
       "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    let connected = std::sync::Arc::new(std::sync::Mutex::new(desk));
    let reported = std::sync::Arc::clone(&connected);
    let sway = FakeSway::with_version(SWAY, move |kind, _| match kind {
        crate::ipc::wire::GET_OUTPUTS => message(kind, &reported.lock().unwrap()),
        crate::ipc::wire::GET_INPUTS => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    let mut setup = Setup::live(&sway, "version = 1\n");
    let path = setup.dir.path().join("displays.toml");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_profiles(crate::outputs::profiles::Profiles::empty(&path));
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap();
    block_on(
        setup
            .applier
            .set(SCALE, Some(PANEL), Value::Decimal(1.25), &setup.access),
    )
    .unwrap();
    // Unplugged before the change was saved.
    *connected.lock().unwrap() = alone;
    block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap();
    let profiles = setup.applier.sessions().displays().profiles().unwrap();
    let docked = profiles.of(&[PANEL, "D E F"]).unwrap();
    let panel = docked.outputs().find(|(name, _)| *name == PANEL).unwrap().1;
    assert_eq!(panel.scale, Some(1.25));
    // The panel alone runs as it does now.
    assert_eq!(
        setup.applier.state().get(SCALE, Some(PANEL)),
        Some(&Value::Decimal(1.0))
    );
}

#[test]
fn a_value_for_every_display_is_one_for_each_while_kanshi_sets_them_up() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap();
    let applied = block_on(
        setup
            .applier
            .set(SCALE, None, Value::Decimal(1.5), &setup.access),
    )
    .unwrap();
    assert_eq!(applied.effect, live(&[r#"output "A B C" scale 1.5"#]));
    let state = setup.applier.state();
    assert_eq!(state.get(SCALE, Some(PANEL)), Some(&Value::Decimal(1.5)));
    assert_eq!(state.get(SCALE, None), None);
    // Reset for every display: for each one.
    let reset = block_on(setup.applier.reset(SCALE, None, &setup.access)).unwrap();
    assert!(reset.changed);
    assert_eq!(setup.applier.state().get(SCALE, Some(PANEL)), None);
    // A position is for one display at a time, also here.
    assert!(
        block_on(setup.applier.set(
            "output.position",
            None,
            Value::Text("0,0".to_owned()),
            &setup.access,
        ))
        .is_err()
    );
}

#[test]
fn a_display_switched_on_is_placed_right_of_the_others() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let trial = setup
        .try_risky(ENABLED, Some("D E F"), Value::Bool(true), "")
        .unwrap();
    assert!(
        trial
            .commands
            .iter()
            .any(|command| command == r#"output "D E F" pos 1920 0"#),
        "{:?}",
        trial.commands
    );
    // Switched off again before deciding: tried in its place.
    setup
        .try_risky(ENABLED, Some("D E F"), Value::Bool(false), "")
        .unwrap();
    setup
        .try_risky(ENABLED, Some("D E F"), Value::Bool(true), "")
        .unwrap();
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get("output.position", Some("D E F")),
        Some(&Value::Text("1920,0".to_owned()))
    );
}

#[test]
fn other_displays_move_along_with_a_trial_and_back_with_its_revert() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    block_on(
        setup
            .applier
            .move_along(&[(PANEL.to_owned(), Value::Text("100,0".to_owned()))]),
    )
    .unwrap();
    assert_eq!(
        setup.applier.pending().unwrap().along(PANEL),
        Some(&Value::Text("100,0".to_owned()))
    );
    let reverted = block_on(setup.applier.revert()).unwrap();
    assert!(
        matches!(&reverted, Effect::Live { commands } if commands.iter().any(|command| command == r#"output "A B C" pos 0 0"#)),
        "{reverted:?}"
    );
    // Kept: stored with the change.
    setup
        .try_risky(MODE, Some(PANEL), Value::Text("1280x720".to_owned()), "")
        .unwrap();
    block_on(
        setup
            .applier
            .move_along(&[(PANEL.to_owned(), Value::Text("100,0".to_owned()))]),
    )
    .unwrap();
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get("output.position", Some(PANEL)),
        Some(&Value::Text("100,0".to_owned()))
    );
}

#[test]
fn a_remembered_combination_brings_its_values_back() {
    let sway = desk();
    let mut setup = Setup::live(&sway, "version = 1\n");
    let path = setup.dir.path().join("displays.toml");
    std::fs::write(
        &path,
        "version = 1\n\
         [[profile]]\n\
         [profile.output.\"A B C\"]\nenabled = true\nmode = \"1280x720@60Hz\"\n\
         position = \"0,0\"\nscale = 1.75\ntransform = \"normal\"\n\
         [profile.output.\"D E F\"]\nenabled = false\n",
    )
    .unwrap();
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_profiles(crate::outputs::profiles::Profiles::load(&path).unwrap());
    setup
        .applier
        .sessions_mut()
        .displays()
        .session()
        .set_setup(crate::sway_outputs::Displays::Kanshi { start: false });
    assert!(block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    let state = setup.applier.state();
    assert_eq!(state.get(SCALE, Some(PANEL)), Some(&Value::Decimal(1.75)));
    assert_eq!(
        state.get(MODE, Some(PANEL)),
        Some(&Value::Text("1280x720@60Hz".to_owned()))
    );
    assert_eq!(state.get(ENABLED, Some("D E F")), Some(&Value::Bool(false)));
}

#[test]
fn without_kanshi_the_stored_displays_stay_as_they_are() {
    let sway = desk();
    let mut setup = Setup::live(
        &sway,
        "version = 1\n[display.\"X Y Z\".output]\nscale = 2.0\n",
    );
    assert!(!block_on(setup.applier.sessions_mut().displays().follow_combination()).unwrap());
    assert_eq!(
        setup.applier.state().get(SCALE, Some("X Y Z")),
        Some(&Value::Decimal(2.0))
    );
}

#[test]
fn accessibility_switches_take_their_keys_as_they_are() {
    use crate::gsettings::{self, MemoryGSettings};

    let store = MemoryGSettings::default();
    let mut setup = Setup::offline("version = 1\n");
    setup.applier.set_gsettings(Box::new(store.clone()));

    // A switch goes to its boolean key as it is: turning off animations writes false.
    let applied = setup
        .set("accessibility.animations", Value::Bool(false))
        .unwrap();
    assert_eq!(applied.effect, Effect::Preference);
    assert_eq!(applied.not_copied, []);
    assert_eq!(
        store.get("org.gnome.desktop.interface", "enable-animations"),
        Some(Value::Bool(false))
    );
    setup
        .set("accessibility.high_contrast", Value::Bool(true))
        .unwrap();
    assert_eq!(
        store.get("org.gnome.desktop.a11y.interface", "high-contrast"),
        Some(Value::Bool(true))
    );

    // What GSettings has reads back as the switch's value.
    let blink = crate::registry::Registry::builtin()
        .get("accessibility.cursor_blink")
        .unwrap();
    assert_eq!(gsettings::current(&store, blink), None);
    gsettings::copy(&store, blink, Some(&Value::Bool(false))).unwrap();
    assert_eq!(gsettings::current(&store, blink), Some(Value::Bool(false)));
}

#[test]
fn apps_look_and_feel_lives_in_gsettings_only() {
    use crate::gsettings::MemoryGSettings;

    let store = MemoryGSettings::default();
    let mut setup = Setup::offline("version = 1\n");
    setup.applier.set_gsettings(Box::new(store.clone()));
    let key = |key: &str| store.get("org.gnome.desktop.interface", key);

    // A choice goes to its enum key as its id, a decimal to its double key; nothing is sent to
    // sway and nothing waits for a reload.
    let applied = setup
        .set("look.style", Value::Choice("prefer-dark".to_owned()))
        .unwrap();
    assert_eq!(applied.effect, Effect::Preference);
    assert_eq!(applied.not_copied, []);
    assert_eq!(
        key("color-scheme"),
        Some(Value::Text("prefer-dark".to_owned()))
    );
    setup.set("look.text_scale", Value::Decimal(1.25)).unwrap();
    assert_eq!(key("text-scaling-factor"), Some(Value::Decimal(1.25)));
    setup
        .set("look.font", Value::Text("Noto Sans 10".to_owned()))
        .unwrap();
    assert_eq!(
        key("font-name"),
        Some(Value::Text("Noto Sans 10".to_owned()))
    );
    assert_eq!(
        waiting(&setup.applier, super::Until::Reload),
        Vec::<&str>::new()
    );
    assert_eq!(
        waiting(&setup.applier, super::Until::Relogin),
        Vec::<&str>::new()
    );

    // A reset puts the key back to its schema default.
    setup.reset("look.style").unwrap();
    assert_eq!(key("color-scheme"), None);
    assert_eq!(key("text-scaling-factor"), Some(Value::Decimal(1.25)));

    // The hook writes the stored ones again.
    store
        .set(
            GSettingsKey {
                schema: "org.gnome.desktop.interface",
                key: "font-name",
            },
            &Value::Text("Cantarell 11".to_owned()),
        )
        .unwrap();
    assert_eq!(setup.applier.copy_stored_to_gsettings(), []);
    assert_eq!(
        key("font-name"),
        Some(Value::Text("Noto Sans 10".to_owned()))
    );
}

#[test]
fn the_automatic_style_gives_gsettings_what_it_is_time_for() {
    use crate::gsettings::MemoryGSettings;
    use crate::registry::look::{
        AUTOMATIC, DARK_FROM, DARK_TO, GTK_THEME, GTK_THEME_DARK, GTK_THEME_LIGHT, SCHEDULE, STYLE,
    };

    let text = |text: &str| Value::Text(text.to_owned());
    let store = MemoryGSettings::default();
    let mut setup = Setup::offline("version = 1\n");
    setup.applier.set_gsettings(Box::new(store.clone()));
    let written = || {
        ["color-scheme", "gtk-theme"].map(|key| {
            match store.get("org.gnome.desktop.interface", key) {
                Some(Value::Text(text)) => text,
                other => format!("{other:?}"),
            }
        })
    };
    setup.set(GTK_THEME, text("Mine")).unwrap();
    setup.set(GTK_THEME_LIGHT, text("Day")).unwrap();
    setup.set(GTK_THEME_DARK, text("Night")).unwrap();
    setup
        .set(SCHEDULE, Value::Choice("times".to_owned()))
        .unwrap();
    assert_eq!(written(), ["None", "Mine"]);

    // Dark for the hours around now, so the test doesn't depend on the time it runs at.
    let now = jiff::ZonedDateTime::now().time();
    let hours = |hours: i64| {
        let time = now.wrapping_add(jiff::SignedDuration::from_hours(hours));
        text(&time.strftime("%H:%M").to_string())
    };
    setup.set(DARK_FROM, hours(-6)).unwrap();
    setup.set(DARK_TO, hours(6)).unwrap();
    setup
        .set(STYLE, Value::Choice(AUTOMATIC.to_owned()))
        .unwrap();
    assert_eq!(written(), ["prefer-dark", "Night"]);

    // Every setting it goes by shows at once.
    setup.set(DARK_FROM, hours(3)).unwrap();
    assert_eq!(written(), ["prefer-light", "Day"]);
    setup.set(GTK_THEME_LIGHT, text("Noon")).unwrap();
    assert_eq!(written(), ["prefer-light", "Noon"]);

    // The hook of the stored values leaves both alone, and so does the theme of the other styles.
    assert_eq!(setup.applier.copy_stored_to_gsettings(), []);
    setup.set(GTK_THEME, text("Other")).unwrap();
    assert_eq!(written(), ["prefer-light", "Noon"]);

    // That theme comes back with a style that doesn't turn.
    setup
        .set(STYLE, Value::Choice("prefer-dark".to_owned()))
        .unwrap();
    assert_eq!(written(), ["prefer-dark", "Other"]);
}

#[test]
fn persisting_has_the_parts_of_the_session_keep_their_files_before_the_generated_ones() {
    use crate::notifications::files::Files;
    use crate::registry::notifications::POSITION;
    let mut setup = Setup::offline("version = 1\n");
    let home = setup.dir.path().join("home");
    let files = Files::new(Some(home.clone()), &home.join(".config"));
    // mako has a config, so its file is written whatever is installed.
    fs::create_dir_all(files.mako_config.parent().unwrap()).unwrap();
    fs::write(&files.mako_config, "font=x\n").unwrap();
    setup
        .applier
        .sessions_mut()
        .daemon()
        .set_files(files.clone(), None);
    setup
        .set(POSITION, Value::Choice("bottom-left".to_owned()))
        .unwrap();
    setup.persist(&[]);
    assert_eq!(setup.applier.problems(), []);
    let mako = fs::read_to_string(&files.mako_ours).unwrap();
    assert!(mako.contains("\nanchor=bottom-left\n"), "{mako}");
    // A file in our place that isn't ours is one of the problems, told once.
    fs::write(&files.mako_ours, "width=9\n").unwrap();
    setup
        .set(POSITION, Value::Choice("top-left".to_owned()))
        .unwrap();
    setup.persist(&[]);
    assert_eq!(setup.applier.problems().len(), 1);
    assert_eq!(setup.applier.problems(), []);
}

#[test]
fn swaybar_follows_its_settings_live_and_a_font_taken_away_waits_for_a_reload() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[bar]\nbackend = \"swaybar\"\n");
    let result = setup
        .set("bar.style.font", Value::Text("Noto Sans 11".to_owned()))
        .unwrap();
    assert_eq!(result.effect, Effect::AfterToolReload);
    setup.persist(&[]);
    let sent = sway.commands();
    assert!(
        sent.iter()
            .any(|command| command == "bar sway-things mode dock"),
        "{sent:?}"
    );
    // The displays start from every display, so one taken out leaves the running bar too.
    let all = sent
        .iter()
        .position(|command| command == "bar sway-things output *");
    assert!(all.is_some(), "{sent:?}");
    assert!(
        sent.iter()
            .any(|command| command == "bar sway-things font \"pango:Noto Sans 11\"")
    );
    let result = setup.reset("bar.style.font").unwrap();
    assert_eq!(result.effect, Effect::AfterReload);
    assert!(setup.applier.waiting().any(super::Until::Reload));
}

#[test]
fn only_a_wallpaper_change_points_the_link_of_a_collection_at_a_picture() {
    let pictures = tempfile::tempdir().unwrap();
    fs::write(pictures.path().join("lake.png"), b"").unwrap();
    let shared = format!(
        "version = 1\n\n[wallpaper]\ncollection = \"Nature\"\n\n[collection.Nature]\npictures = \
         [\"{}\"]\n",
        pictures.path().display()
    );
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, &shared);
    let link = setup.applier.state().paths().wallpaper_link(None);
    // Another page's change doesn't list the folders of the collections.
    setup.set(GAPS, Value::Integer(8)).unwrap();
    assert!(fs::symlink_metadata(&link).is_err());
    setup
        .set(
            crate::registry::wallpaper::FILL,
            Value::Choice("fit".to_owned()),
        )
        .unwrap();
    assert_eq!(
        fs::read_link(&link).unwrap(),
        pictures.path().join("lake.png")
    );
}

#[test]
fn a_binding_is_sent_at_once_only_while_the_applier_follows_the_user_s_config() {
    use crate::include::IncludeStatus;
    use crate::sway_config::MemoryFiles;
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    let bindings = Value::List(vec!["bindsym Mod4+p exec foot".to_owned()]);
    assert_eq!(
        setup
            .set(crate::registry::shortcuts::BINDINGS, bindings.clone())
            .unwrap()
            .effect,
        Effect::AfterReload
    );
    let main = "/home/me/.config/sway/config";
    let files = MemoryFiles::new().var("HOME", "/home/me").file(
        main,
        "bindsym Mod4+Return exec foot\ninclude ~/.config/sway/sway-things/*.conf\n",
    );
    let locations = Locations::new(
        std::path::Path::new("/home/me/.config/sway/sway-things"),
        std::path::Path::new("/home/me/.local/state/sway-things"),
    );
    let status = IncludeStatus::detect(Some(std::path::Path::new(main)), &files, &locations);
    setup.applier.follow(&status);
    let changed = Value::List(vec!["bindsym Mod4+q exec foot".to_owned()]);
    let effect = setup
        .set(crate::registry::shortcuts::BINDINGS, changed)
        .unwrap()
        .effect;
    assert!(
        matches!(&effect, Effect::Live { commands } if !commands.is_empty()),
        "{effect:?}"
    );
    // So is a gesture.
    let gestures = Value::List(vec!["bindgesture hold:3 kill".to_owned()]);
    let effect = setup
        .set(crate::registry::shortcuts::GESTURES, gestures)
        .unwrap()
        .effect;
    assert_eq!(
        effect,
        Effect::Live {
            commands: vec!["bindgesture --no-warn hold:3 \"kill\"".to_owned()]
        }
    );
}

#[test]
fn an_applier_made_for_tests_works_out_the_follow_ups_but_runs_none() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[clipboard]\nenabled = true\n");
    let keys = [crate::capture::HISTORY];
    assert_eq!(
        setup.applier.follow_ups(&keys),
        [crate::participant::FollowUp::SyncClipboard { on: true, max: 750 }]
    );
    assert!(block_on(setup.applier.after_change(&keys)).is_empty());
}

#[test]
fn a_follow_up_that_would_do_the_same_as_the_last_of_its_kind_is_left_out() {
    use crate::participant::FollowUp;
    let on = FollowUp::SyncClipboard { on: true, max: 750 };
    let off = FollowUp::SyncClipboard {
        on: false,
        max: 750,
    };
    let mut followed = Vec::new();
    assert_eq!(
        super::not_followed(&mut followed, vec![on.clone(), FollowUp::ReloadUserManager]),
        [on.clone(), FollowUp::ReloadUserManager]
    );
    assert_eq!(super::not_followed(&mut followed, vec![on.clone()]), []);
    assert_eq!(super::not_followed(&mut followed, vec![off.clone()]), [off]);
    assert_eq!(super::not_followed(&mut followed, vec![on.clone()]), [on]);
}

const IMPORTED: &str = "version = 1\n\n[shared.windows.gaps]\ninner = 2\n\n\
                        [shared.input.keyboard]\nxkb_layout = [\"de\"]\n";

#[test]
fn an_import_waits_behind_the_safety_net_and_a_revert_puts_everything_back() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    let (tried, ignored) = block_on(setup.applier.try_import(IMPORTED)).unwrap();
    assert_eq!(ignored, Vec::new());
    let trial = tried.trial().expect("the import waits");
    // Everything is sent at once, the risky layout too.
    assert!(
        trial
            .commands
            .iter()
            .any(|command| command.contains("gaps inner 2"))
    );
    assert!(
        trial
            .commands
            .iter()
            .any(|command| command.contains("xkb_layout \"de\""))
    );
    let pending = setup.applier.pending().expect("a change waits");
    assert_eq!(pending.whole(), Some(super::Whole::Import));
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(2))
    );
    // Nothing else can be tried meanwhile.
    assert!(matches!(
        block_on(setup.applier.try_restore("20261130T000000Z")),
        Err(ApplyError::PendingChange { .. })
    ));

    let reverted = block_on(setup.applier.revert()).unwrap();
    assert!(setup.applier.pending().is_none());
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
    assert_eq!(setup.applier.state().get(LAYOUT, None), None);
    let Effect::Live { commands } = reverted else {
        panic!("{reverted:?}");
    };
    assert!(
        commands
            .iter()
            .any(|command| command.contains("gaps inner 8"))
    );
    assert!(
        commands
            .iter()
            .any(|command| command.contains("xkb_layout"))
    );
    assert_eq!(setup.applier.save_due(), None);
}

#[test]
fn an_import_that_waits_is_neither_saved_nor_changed() {
    let sway = obedient(SWAY);
    let start = "version = 1\n\n[windows.gaps]\ninner = 8\n";
    let mut setup = Setup::live(&sway, start);
    // Not saved yet when the import starts.
    block_on(
        setup
            .applier
            .set("windows.gaps.outer", None, Value::Integer(5), &setup.access),
    )
    .unwrap();
    block_on(setup.applier.try_import(IMPORTED)).unwrap();
    assert_eq!(setup.applier.save_due(), None);
    let refused = |done: Result<(), ApplyError>| {
        assert!(
            matches!(done, Err(ApplyError::PendingChange { .. })),
            "{done:?}"
        );
    };
    refused(block_on(setup.applier.persist(&[], &setup.access)).map(drop));
    refused(
        block_on(
            setup
                .applier
                .set(GAPS, None, Value::Integer(3), &setup.access),
        )
        .map(drop),
    );
    refused(block_on(setup.applier.reset(GAPS, None, &setup.access)).map(drop));
    // The very setting the import changed isn't taken for another try of the same change.
    let french = Value::List(vec!["fr".to_owned()]);
    refused(setup.try_risky(LAYOUT, None, french, "").map(drop));
    assert_eq!(fs::read_to_string(setup.settings()).unwrap(), start);

    let Effect::Live { commands } = block_on(setup.applier.revert()).unwrap() else {
        panic!("nothing was sent");
    };
    assert!(commands.iter().any(|sent| sent.contains("xkb_layout")));
    // The change from before the import is still to be saved.
    assert!(setup.applier.save_due().is_some());
    setup.persist(&[]);
    let saved = fs::read_to_string(setup.settings()).unwrap();
    assert!(
        saved.contains("inner = 8") && saved.contains("outer = 5") && !saved.contains("\"de\""),
        "{saved}"
    );
}

#[test]
fn a_save_that_failed_is_due_again_and_later_each_time() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n");
    block_on(
        setup
            .applier
            .set(GAPS, None, Value::Integer(3), &setup.access),
    )
    .unwrap();
    // A file where the folder of the history belongs: the snapshot can't be taken.
    let history = setup.applier.state().paths().history().to_owned();
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(&history, "in the way").unwrap();
    let mut waits = Vec::new();
    for _ in 0..3 {
        block_on(setup.applier.persist(&[], &setup.access)).unwrap_err();
        let due = setup.applier.save_due().expect("a save is due again");
        waits.push(due.saturating_duration_since(std::time::Instant::now()));
    }
    assert!(waits[0] < waits[1] && waits[1] < waits[2], "{waits:?}");
    fs::remove_file(&history).unwrap();
    setup.persist(&[]);
    assert_eq!(setup.applier.save_due(), None);
    let saved = fs::read_to_string(setup.settings()).unwrap();
    assert!(saved.contains("inner = 3"), "{saved}");
}

#[test]
fn a_kept_import_is_saved_and_can_be_restored_from_the_history() {
    let sway = obedient(SWAY);
    let mut setup = Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\n");
    block_on(setup.applier.try_import(IMPORTED)).unwrap();
    setup.applier.keep(&setup.access).unwrap();
    assert!(setup.applier.pending().is_none());
    assert!(setup.applier.save_due().is_some());
    setup.persist(&[]);
    let saved = fs::read_to_string(setup.settings()).unwrap();
    assert!(saved.contains("inner = 2"), "{saved}");

    // The save took a snapshot of the settings before: restoring it undoes the import.
    let id = setup.applier.state().snapshots().unwrap()[0]
        .id()
        .to_owned();
    let tried = block_on(setup.applier.try_restore(&id)).unwrap();
    assert!(tried.trial().is_some());
    assert_eq!(
        setup.applier.pending().and_then(super::Pending::whole),
        Some(super::Whole::Restore)
    );
    setup.applier.keep(&setup.access).unwrap();
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(8))
    );
}

#[test]
fn without_a_session_an_import_is_stored_at_once() {
    let mut setup = Setup::offline("version = 1\n\n[windows.gaps]\ninner = 8\n");
    let (tried, _) = block_on(setup.applier.try_import(IMPORTED)).unwrap();
    assert!(matches!(tried, super::Tried::Stored(_)));
    assert!(setup.applier.pending().is_none());
    assert_eq!(
        setup.applier.state().get(GAPS, None),
        Some(&Value::Integer(2))
    );
}

#[test]
fn several_values_are_stored_together_or_not_at_all() {
    use crate::registry::wallpaper::{COLLECTION, PICTURES};

    let mut setup = Setup::offline("version = 1\n");
    let text = |text: &str| Value::Text(text.to_owned());
    let before = setup.applier.state().clone();
    let failed = setup.applier.store_together(
        |state| {
            state.set(COLLECTION, None, text("Work"), None)?;
            state.set(PICTURES, Some("Work"), Value::Bool(true), None)
        },
        &setup.access,
    );
    assert!(matches!(failed, Err(ApplyError::State(_))), "{failed:?}");
    assert_eq!(
        setup.applier.state().get(COLLECTION, None),
        before.get(COLLECTION, None)
    );
    assert_eq!(setup.applier.save_due(), None);
    setup
        .applier
        .store_together(
            |state| state.set(COLLECTION, None, text("Work"), None),
            &setup.access,
        )
        .unwrap();
    assert_eq!(
        setup.applier.state().get(COLLECTION, None),
        Some(&text("Work"))
    );
    assert!(setup.applier.save_due().is_some());
}

/// Something that happens to the settings, for [`settings_stay_as_told`].
#[derive(Debug, Clone, Copy)]
enum Step {
    Set(i64),
    /// An import of the settings as they are, with this inner gap.
    Import(i64),
    Keep,
    Revert,
    Save,
    /// A save that can't write the history.
    SaveFails,
    /// Another process sets the outer gap.
    OtherProcessSets(i64),
    /// The watcher reports the files.
    Reload,
}

fn any_step() -> impl proptest::strategy::Strategy<Value = Step> {
    use proptest::prelude::*;
    prop_oneof![
        (0..9_i64).prop_map(Step::Set),
        (0..9_i64).prop_map(Step::Import),
        Just(Step::Keep),
        Just(Step::Revert),
        Just(Step::Save),
        Just(Step::SaveFails),
        (0..9_i64).prop_map(Step::OtherProcessSets),
        Just(Step::Reload),
    ]
}

const INNER: &str = "windows.gaps.inner";
const OUTER: &str = "windows.gaps.outer";

/// What the user was told is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Told {
    inner: i64,
    outer: i64,
    /// The inner gap a revert brings back, while an import waits.
    before: Option<i64>,
}

impl Setup {
    /// The inner and the outer gap in `state`.
    fn gaps(state: &crate::state::State) -> (i64, i64) {
        let gap = |key| match state.get(key, None) {
            Some(Value::Integer(gap)) => *gap,
            other => panic!("{key} is {other:?}"),
        };
        (gap(INNER), gap(OUTER))
    }

    /// The settings on disk, read by someone else.
    fn read_again(&self) -> crate::state::State {
        let paths = self.applier.state().paths().clone();
        crate::state::State::load(crate::registry::Registry::builtin(), paths)
    }

    /// Does `step` and notes in `told` what the user is told of it.
    fn step(&mut self, step: Step, told: &mut Told) {
        match step {
            Step::Set(gap) => {
                if self.set(INNER, Value::Integer(gap)).is_ok() {
                    told.inner = gap;
                }
            }
            Step::Import(gap) => {
                let (_, outer) = Self::gaps(self.applier.state());
                let file = format!(
                    "version = 1\n\n[shared.windows.gaps]\ninner = {gap}\nouter = {outer}\n"
                );
                let waited = self.applier.pending().is_some();
                if block_on(self.applier.try_import(&file)).is_ok() {
                    assert!(!waited, "two imports at once");
                    told.before = self.applier.pending().is_some().then_some(told.inner);
                    told.inner = gap;
                }
            }
            Step::Keep => {
                if self.applier.keep(&self.access).is_ok() {
                    told.before = None;
                }
            }
            Step::Revert => {
                if block_on(self.applier.revert()).is_ok() {
                    told.inner = told.before.take().expect("something waited");
                }
            }
            Step::Save => {
                if block_on(self.applier.persist(&[], &self.access)).is_ok() {
                    assert_eq!(Self::gaps(&self.read_again()), (told.inner, told.outer));
                }
            }
            Step::SaveFails => {
                let history = self.applier.state().paths().history().to_owned();
                let aside = history.with_extension("aside");
                let had = fs::rename(&history, &aside).is_ok();
                fs::create_dir_all(history.parent().unwrap()).unwrap();
                fs::write(&history, "").unwrap();
                // It succeeds only if there is nothing to write, as after a change that was undone.
                if block_on(self.applier.persist(&[], &self.access)).is_ok() {
                    assert_eq!(Self::gaps(&self.read_again()), (told.inner, told.outer));
                }
                fs::remove_file(&history).unwrap();
                if had {
                    fs::rename(&aside, &history).unwrap();
                }
            }
            Step::OtherProcessSets(gap) => {
                let mut other = self.read_again();
                other.set(OUTER, None, Value::Integer(gap), None).unwrap();
                other.save(&self.access).unwrap();
                told.outer = gap;
            }
            // While an import waits, the app puts it off.
            Step::Reload if self.applier.pending().is_some() => {}
            Step::Reload => drop(block_on(self.applier.reload(&self.access))),
        }
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

    /// Memory, disk and what waits to be kept never drift apart, whatever the order: at the end
    /// the file has what the user was told. It is read again, not asked of the applier.
    #[test]
    fn settings_stay_as_told(steps in proptest::collection::vec(any_step(), 1..14)) {
        let sway = obedient(SWAY);
        let mut setup =
            Setup::live(&sway, "version = 1\n\n[windows.gaps]\ninner = 8\nouter = 3\n");
        let mut told = Told { inner: 8, outer: 3, before: None };
        for step in steps {
            setup.step(step, &mut told);
        }
        setup.step(Step::Revert, &mut told);
        if setup.applier.save_due().is_some() {
            setup.persist(&[]);
        }
        let read = setup.read_again();
        proptest::prop_assert_eq!(Setup::gaps(&read), (told.inner, told.outer));
    }
}
