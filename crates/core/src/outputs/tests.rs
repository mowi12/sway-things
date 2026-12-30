// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use async_io::block_on;

use crate::command::output::{Mode, Transform};
use crate::devices::Lockout;
use crate::ipc::tests::with_outputs;
use crate::ipc::types;
use crate::paths::Paths;
use crate::registry::{Registry, Value};
use crate::state::State;
use crate::sway_outputs::{Change, OutputWatch, Outputs, Rect};

const LAPTOP: &str = "InfoVision Optoelectronics (Kunshan) Co.,Ltd China 0x057D Unknown";
const LEFT: &str = "Samsung Electric Company LF27T850 H4LR303241";
const RIGHT: &str = "Samsung Electric Company LF27T850 H4LR100370";

/// A laptop panel at scale 1.3 right of two monitors, and a switched-off projector, as sway 1.12
/// reports them (shortened to the fields that are read, plus some that aren't).
const DESK: &str = r#"[
  {"id": 3, "type": "output", "name": "eDP-1", "active": true, "dpms": true, "power": true,
   "primary": false, "make": "InfoVision Optoelectronics (Kunshan) Co.,Ltd", "model": "China",
   "serial": "0x057D Unknown", "scale": 1.2999999523162842, "transform": "normal",
   "focused": false, "current_workspace": "3", "subpixel_hinting": "unknown",
   "modes": [{"width": 1920, "height": 1080, "refresh": 60010}],
   "current_mode": {"width": 1920, "height": 1080, "refresh": 60010},
   "rect": {"x": 5120, "y": 304, "width": 1476, "height": 830}},
  {"id": 4, "type": "output", "name": "DP-5", "active": true, "dpms": true, "power": true,
   "primary": false, "make": "Samsung Electric Company", "model": "LF27T850",
   "serial": "H4LR100370", "scale": 1.0, "transform": "normal", "focused": true,
   "modes": [{"width": 2560, "height": 1440, "refresh": 59951},
             {"width": 1920, "height": 1080, "refresh": 60000},
             {"width": 1920, "height": 1080, "refresh": 60000}],
   "current_mode": {"width": 2560, "height": 1440, "refresh": 59951},
   "rect": {"x": 2560, "y": 0, "width": 2560, "height": 1440}},
  {"id": 5, "type": "output", "name": "DP-4", "active": true, "dpms": true, "power": true,
   "primary": false, "make": "Samsung Electric Company", "model": "LF27T850",
   "serial": "H4LR303241", "scale": 1.0, "transform": "90", "focused": false,
   "modes": [{"width": 2560, "height": 1440, "refresh": 59951}],
   "current_mode": {"width": 2560, "height": 1440, "refresh": 59951},
   "rect": {"x": 0, "y": 0, "width": 1440, "height": 2560}},
  {"type": "output", "name": "HDMI-A-1", "active": false, "dpms": false, "power": false,
   "primary": false, "make": "Unknown", "model": "Unknown", "serial": "Unknown",
   "non_desktop": false, "current_workspace": null,
   "modes": [{"width": 1280, "height": 720, "refresh": 60000}],
   "rect": {"x": 0, "y": 0, "width": 0, "height": 0}},
  {"type": "output", "name": "DP-9", "primary": false, "make": "Valve", "model": "Index",
   "serial": "X", "non_desktop": true, "modes": []}
]"#;

fn outputs(json: &str) -> Vec<types::Output> {
    serde_json::from_str(json).unwrap()
}

fn desk() -> Outputs {
    Outputs::new(&outputs(DESK))
}

#[test]
fn outputs_are_read_from_sway() {
    let desk = desk();
    let names: Vec<&str> = desk.iter().map(crate::sway_outputs::Output::name).collect();
    // The VR headset isn't a desktop.
    assert_eq!(names, ["eDP-1", "DP-5", "DP-4", "HDMI-A-1"]);

    let laptop = desk.get(LAPTOP).unwrap();
    assert_eq!(laptop.name(), "eDP-1");
    assert_eq!(
        laptop.label(),
        "InfoVision Optoelectronics (Kunshan) Co.,Ltd China"
    );
    assert!(laptop.is_connected() && laptop.is_enabled() && !laptop.is_focused());
    assert_eq!(
        laptop.mode(),
        Some(Mode::new(1920, 1080, Some(60_010)).unwrap())
    );
    assert_eq!(
        laptop.rect(),
        Some(Rect {
            x: 5120,
            y: 304,
            width: 1476,
            height: 830
        })
    );
    assert_eq!(laptop.transform(), Some(Transform::Normal));

    let right = desk.get(RIGHT).unwrap();
    assert!(right.is_focused());
    // A mode that sway lists twice is offered once.
    assert_eq!(right.modes().len(), 2);
    assert_eq!(desk.get(LEFT).unwrap().transform(), Some(Transform::R90));

    // Without make, model and serial an output is stored by its name, and shown by it.
    let projector = desk.get("HDMI-A-1").unwrap();
    assert_eq!(projector.identifier(), "HDMI-A-1");
    assert_eq!(projector.label(), "HDMI-A-1");
    assert!(projector.is_connected() && !projector.is_enabled());
    assert_eq!(
        (projector.mode(), projector.rect(), projector.scale()),
        (None, None, None)
    );
    assert_eq!(projector.modes().len(), 1);

    let enabled: Vec<&str> = desk
        .enabled()
        .map(crate::sway_outputs::Output::name)
        .collect();
    assert_eq!(enabled, ["eDP-1", "DP-5", "DP-4"]);
}

#[test]
fn the_pixels_of_an_output_are_turned_like_it() {
    let desk = desk();
    let pixels = |identifier| {
        desk.get(identifier)
            .and_then(crate::sway_outputs::Output::pixels)
    };
    assert_eq!(pixels(LAPTOP), Some((1920, 1080)));
    // Turned a quarter: as tall as the mode is wide.
    assert_eq!(pixels(LEFT), Some((1440, 2560)));
}

#[test]
fn outputs_are_found_by_name_or_identifier() {
    let desk = desk();
    assert_eq!(desk.find("DP-4").unwrap().identifier(), LEFT);
    assert_eq!(desk.find(LEFT).unwrap().name(), "DP-4");
    assert!(desk.find("DP-1").is_none());
    // The identifier is case-sensitive, as in sway.
    assert!(desk.find(&LEFT.to_lowercase()).is_none());
}

#[test]
fn twins_without_serial_are_stored_by_name() {
    let twins = r#"[
      {"name": "DP-1", "active": true, "primary": false, "make": "Acme", "model": "One",
       "serial": "Unknown", "modes": []},
      {"name": "DP-2", "active": true, "primary": false, "make": "Acme", "model": "One",
       "serial": "Unknown", "modes": []},
      {"name": "DP-3", "active": true, "primary": false, "make": "Acme", "model": "Two",
       "serial": "Unknown", "modes": []}
    ]"#;
    let list = Outputs::new(&outputs(twins));
    let identifiers: Vec<&str> = list
        .iter()
        .map(crate::sway_outputs::Output::identifier)
        .collect();
    assert_eq!(identifiers, ["DP-1", "DP-2", "DP-3"]);
}

#[test]
fn an_identifier_too_long_for_sway_is_the_name() {
    let long = format!(
        r#"[{{"name": "DP-1", "active": true, "primary": false, "make": "{}", "model": "M",
            "serial": "S", "modes": []}}]"#,
        "A".repeat(124)
    );
    let list = Outputs::new(&outputs(&long));
    assert_eq!(list.iter().next().unwrap().identifier(), "DP-1");
}

#[test]
fn session_values_are_what_sway_runs_with() {
    let desk = desk();
    let laptop = desk.get(LAPTOP).unwrap();
    assert_eq!(
        laptop.session_value("output.mode"),
        Some(Value::Text("1920x1080@60.01Hz".to_owned()))
    );
    assert_eq!(
        laptop.session_value("output.position"),
        Some(Value::Text("5120,304".to_owned()))
    );
    // sway reports 1.3 as the 32-bit float 1.2999999523: it is the scale that was set.
    assert_eq!(
        laptop.session_value("output.scale"),
        Some(Value::Decimal(1.3))
    );
    assert_eq!(
        desk.get(LEFT).unwrap().session_value("output.transform"),
        Some(Value::Choice("90".to_owned()))
    );
    assert_eq!(
        laptop.session_value("output.enabled"),
        Some(Value::Bool(true))
    );
    assert_eq!(laptop.session_value("input.touchpad.tap"), None);

    let projector = desk.get("HDMI-A-1").unwrap();
    assert_eq!(
        projector.session_value("output.enabled"),
        Some(Value::Bool(false))
    );
    assert_eq!(projector.session_value("output.mode"), None);
}

#[test]
fn every_session_value_fits_its_setting() {
    let registry = Registry::builtin();
    let desk = desk();
    for output in desk.iter() {
        for key in [
            super::MODE,
            super::POSITION,
            super::SCALE,
            super::TRANSFORM,
            super::ENABLED,
        ] {
            let setting = registry.get(key).unwrap();
            if let Some(value) = output.session_value(key) {
                setting.check(&value).unwrap();
            }
        }
    }
}

#[test]
fn the_last_output_that_is_on_cant_be_switched_off() {
    let desk = desk();
    assert_eq!(desk.lockout(None, false), Some(Lockout::Display));
    assert_eq!(desk.lockout(None, true), None);
    assert_eq!(desk.lockout(Some(LAPTOP), false), None);
    assert!(!desk.is_last_enabled(LAPTOP));

    let single = r#"[
      {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "modes": []},
      {"name": "HDMI-A-1", "active": false, "primary": false, "make": "D", "model": "E",
       "serial": "F", "modes": []}
    ]"#;
    let single = Outputs::new(&outputs(single));
    assert!(single.is_last_enabled("A B C"));
    for name in ["A B C", "eDP-1"] {
        assert_eq!(single.lockout(Some(name), false), Some(Lockout::Display));
    }
    assert_eq!(single.lockout(Some("D E F"), false), None);
    assert_eq!(single.lockout(Some("A B C"), true), None);

    // A session without outputs has nothing to lose.
    assert_eq!(Outputs::new(&[]).lockout(None, false), None);

    assert_eq!(
        Outputs::lockout_unknown(None, false),
        Some(Lockout::Display)
    );
    assert_eq!(Outputs::lockout_unknown(Some("eDP-1"), false), None);
    assert_eq!(Outputs::lockout_unknown(None, true), None);
}

#[test]
fn updates_report_what_changed() {
    let mut list = desk();
    let without_projector = DESK.replace(r#""name": "HDMI-A-1""#, r#""name": "gone""#);
    let mut fewer = outputs(&without_projector);
    fewer.retain(|output| output.name != "gone");
    for output in &mut fewer {
        if output.name == "DP-5" {
            output.focused = false;
        }
    }
    let changes = list.update(&fewer);
    assert_eq!(
        changes,
        [
            Change::Removed("HDMI-A-1".to_owned()),
            Change::Changed(RIGHT.to_owned())
        ]
    );
    assert_eq!(list.update(&fewer), [] as [crate::sway_outputs::Change; 0]);
    assert_eq!(
        list.update(&outputs(DESK)),
        [
            Change::Changed(RIGHT.to_owned()),
            Change::Added("HDMI-A-1".to_owned())
        ]
    );
}

#[test]
fn outputs_with_stored_values_stay_listed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("settings.toml"),
        "[display.\"Dell Inc. DELL U2723QE ABC\".output]\nscale = 1.5\n",
    )
    .unwrap();
    let state = State::load(
        Registry::builtin(),
        Paths::new(dir.path(), dir.path(), "host").unwrap(),
    );
    let mut list = desk();
    assert!(list.set_stored(&state));
    assert!(!list.set_stored(&state));
    let dell = list.get("Dell Inc. DELL U2723QE ABC").unwrap();
    assert!(!dell.is_connected() && !dell.is_enabled());
    assert_eq!(dell.label(), "Dell Inc. DELL U2723QE ABC");
    assert_eq!(dell.session_value("output.enabled"), None);
    assert_eq!(list.iter().count(), 5);
}

#[test]
fn the_watch_reads_the_outputs_again_after_each_event() {
    const ONE: &str = r#"[{"name": "eDP-1", "active": true, "primary": false, "make": "A",
        "model": "B", "serial": "C", "modes": []}]"#;
    const TWO: &str = r#"[{"name": "eDP-1", "active": true, "primary": false, "make": "A",
        "model": "B", "serial": "C", "modes": []},
        {"name": "DP-1", "active": true, "primary": false, "make": "D", "model": "E",
        "serial": "F", "modes": []}]"#;
    let sway = with_outputs(&[ONE, ONE, TWO]);
    block_on(async {
        let client = sway.connect();
        let mut watch = OutputWatch::start(&client).await.unwrap();
        assert_eq!(watch.outputs().iter().count(), 1);
        // The first event changes nothing and is skipped.
        assert_eq!(
            watch.changed().await.unwrap().unwrap(),
            Change::Added("D E F".to_owned())
        );
    });
}

#[test]
fn an_output_is_switched_on_when_none_is() {
    const ALL_OFF: &str = r#"[
      {"name": "eDP-1", "active": false, "primary": false, "make": "A", "model": "B",
       "serial": "C", "modes": []},
      {"name": "HDMI-A-1", "active": false, "primary": false, "make": "D", "model": "E",
       "serial": "F", "modes": []}
    ]"#;
    let sway = with_outputs(&[ALL_OFF]);
    let switched = block_on(super::ensure_one_on(&mut sway.connect())).unwrap();
    assert_eq!(switched.as_deref(), Some("eDP-1"));
    assert_eq!(sway.commands(), [r#"output "eDP-1" enable"#]);

    // One is on: nothing to do.
    let sway = with_outputs(&[DESK]);
    let switched = block_on(super::ensure_one_on(&mut sway.connect())).unwrap();
    assert_eq!(switched, None);
    assert_eq!(sway.commands(), [] as [&str; 0]);

    // Nothing connected at first: the output that comes with the next event is switched on.
    let sway = with_outputs(&["[]", ALL_OFF]);
    let switched = block_on(super::ensure_one_on(&mut sway.connect())).unwrap();
    assert_eq!(switched.as_deref(), Some("eDP-1"));
}

#[test]
fn the_panel_stays_off_when_the_docks_monitor_comes_a_moment_later() {
    // At a login at the dock: first only the panel (off), then the dock's monitor (on).
    const PANEL: &str = r#"[{"name": "eDP-1", "active": false, "primary": false, "make": "A",
        "model": "B", "serial": "C", "modes": []}]"#;
    const DOCKED: &str = r#"[{"name": "eDP-1", "active": false, "primary": false, "make": "A",
        "model": "B", "serial": "C", "modes": []},
        {"name": "DP-4", "active": true, "primary": false, "make": "D", "model": "E",
        "serial": "F", "modes": []}]"#;
    let sway = with_outputs(&[PANEL, DOCKED]);
    let switched = block_on(super::ensure_one_on(&mut sway.connect())).unwrap();
    assert_eq!(switched, None);
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

#[test]
fn the_guard_runs_the_hook_at_every_start() {
    assert_eq!(
        super::guard_command()
            .render(crate::command::Target::Config)
            .unwrap(),
        "exec_always sway-things hook displays"
    );
}

/// Settings files in `dir` with `shared` in settings.toml, for a hook without kanshi.
fn hook_env(dir: &std::path::Path, shared: &str) -> super::hooks::HookEnv {
    std::fs::write(dir.join("settings.toml"), shared).unwrap();
    super::hooks::HookEnv {
        paths: Some(Paths::new(dir, dir, "host").unwrap()),
        kanshi: None,
        lid_closed: None,
        programs: super::mirror::Programs::Session,
        started: false,
        declared: None,
        lid_note: None,
    }
}

/// A sway with the outputs of [`DESK`] and no open workspace, on which every command succeeds.
fn desk_sway() -> crate::ipc::tests::FakeSway {
    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    FakeSway::with_version(SWAY_1_10, |kind, _| match kind {
        wire::GET_OUTPUTS => message(kind, DESK),
        wire::GET_WORKSPACES => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    })
}

#[test]
fn the_displays_hook_switches_a_display_on_and_starts_no_mirror_without_profiles() {
    const ALL_OFF: &str = r#"[
      {"name": "eDP-1", "active": false, "primary": false, "make": "A", "model": "B",
       "serial": "C", "modes": []}
    ]"#;
    let dir = tempfile::tempdir().unwrap();
    let env = hook_env(dir.path(), "version = 1\n");
    let sway = with_outputs(&[ALL_OFF]);
    let switched = block_on(super::hooks::displays(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    assert_eq!(switched.as_deref(), Some("eDP-1"));
    assert_eq!(sway.commands(), [r#"output "eDP-1" enable"#]);
    // Nothing of kanshi's was written: the hook had no kanshi files.
    assert!(!dir.path().join("displays.toml").exists());

    // Without settings files, only the display is seen to.
    let env = super::hooks::HookEnv {
        paths: None,
        kanshi: None,
        lid_closed: None,
        programs: super::mirror::Programs::Session,
        started: false,
        declared: None,
        lid_note: None,
    };
    let sway = with_outputs(&[ALL_OFF]);
    let switched = block_on(super::hooks::displays(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    assert_eq!(switched.as_deref(), Some("eDP-1"));
}

#[test]
fn the_workspaces_hook_places_by_the_rule_and_leaves_sway_alone_without_one() {
    let dir = tempfile::tempdir().unwrap();

    // sway places the workspaces itself (the default): nothing is asked or sent.
    let env = hook_env(dir.path(), "version = 1\n");
    let sway = desk_sway();
    let placed = block_on(super::hooks::workspaces(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    assert_eq!(placed, 0);
    assert_eq!(sway.commands(), [] as [&str; 0]);

    // Round robin over the three desktops, left to right: workspace 1 goes on the leftmost.
    let env = hook_env(
        dir.path(),
        "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\ncount = 3\n",
    );
    let sway = desk_sway();
    block_on(super::hooks::workspaces(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    // One message, each workspace with the other displays to fall back to.
    assert_eq!(
        sway.commands(),
        [concat!(
            r#"workspace "1" output "DP-4" "DP-5" "eDP-1"; "#,
            r#"workspace "2" output "DP-5" "DP-4" "eDP-1"; "#,
            r#"workspace "3" output "eDP-1" "DP-4" "DP-5""#
        )]
    );
}

#[test]
fn the_workspaces_hook_reloads_sway_where_it_kept_the_displays_of_before() {
    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    let dir = tempfile::tempdir().unwrap();
    let mut env = hook_env(
        dir.path(),
        "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\ncount = 2\n",
    );
    let note = dir.path().join("note");
    env.declared = Some(note.clone());
    let sway = FakeSway::with_version(SWAY_1_10, |kind, _| match kind {
        wire::GET_OUTPUTS => message(kind, DESK),
        wire::GET_WORKSPACES => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    let mut client = sway.connect();
    let session = client.socket().display().to_string();
    let mut run = |env: &super::hooks::HookEnv| {
        let before = sway.commands().len();
        block_on(super::hooks::workspaces(&mut client, env, &mut Vec::new())).unwrap();
        sway.commands().split_off(before)
    };
    let placed = concat!(
        r#"workspace "1" output "DP-4" "DP-5" "eDP-1"; "#,
        r#"workspace "2" output "DP-5" "DP-4" "eDP-1""#,
    );
    assert_eq!(run(&env), [placed]);
    // The same displays again: what leads is right.
    assert_eq!(run(&env), [placed]);
    // Told while another combination was connected: 2 would open on the laptop's panel.
    std::fs::write(&note, format!("{session}\n\n2\teDP-1\tDP-4\n")).unwrap();
    assert_eq!(run(&env), ["reload", placed]);
    assert_eq!(run(&env), [placed]);
    // sway just read its config, so whatever is noted is gone.
    std::fs::write(&note, format!("{session}\n\n2\teDP-1\tDP-4\n")).unwrap();
    env.started = true;
    assert_eq!(run(&env), [placed]);
}

#[test]
fn the_workspaces_hook_after_a_start_waits_for_the_kanshi_that_sway_starts_again() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    use crate::outputs::profiles::{Profile, Profiles};
    let dir = tempfile::tempdir().unwrap();
    let mut env = hook_env(
        dir.path(),
        "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\ncount = 2\n",
    );
    // The panel stands left before kanshi moved the displays, right as remembered.
    let before = DESK
        .replace(r#""rect": {"x": 5120,"#, r#""rect": {"x": -1476,"#)
        .replace(r#""rect": {"x": 2560,"#, r#""rect": {"x": 1440,"#);
    let mut profiles = Profiles::load(env.paths.as_ref().unwrap().displays()).unwrap();
    profiles.remember(Profile::capture(&desk()).unwrap());
    profiles.save().unwrap();
    // The user's config includes ours, which says what the hook would write: nothing is written,
    // so the kanshi of the machine isn't told to read its config.
    let files = super::kanshi::KanshiFiles::in_dir(dir.path());
    std::fs::write(&files.config, format!("include {}\n", files.ours.display())).unwrap();
    let state = State::load(Registry::builtin(), env.paths.clone().unwrap());
    let placing = super::workspaces::Placing::of(&state);
    files
        .write(&files.config_for(&profiles, placing, super::lid::is_on(&state)))
        .unwrap();
    env.kanshi = Some(files);
    env.started = true;
    // kanshi moves the displays only after sway was asked for them a few times.
    let asked = AtomicUsize::new(0);
    let sway = FakeSway::with_version(SWAY_1_10, move |kind, _| match kind {
        wire::GET_OUTPUTS if asked.fetch_add(1, Ordering::SeqCst) < 3 => message(kind, &before),
        wire::GET_OUTPUTS => message(kind, DESK),
        wire::GET_WORKSPACES => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    block_on(super::hooks::workspaces(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    assert_eq!(
        sway.commands(),
        [concat!(
            r#"workspace "1" output "DP-4" "DP-5" "eDP-1"; "#,
            r#"workspace "2" output "DP-5" "DP-4" "eDP-1""#,
        )]
    );
}

#[test]
fn a_setting_changed_while_the_workspaces_hook_waits_is_the_one_that_counts() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    use crate::outputs::profiles::{Profile, Profiles};
    let dir = tempfile::tempdir().unwrap();
    let settings = |order: &str| {
        format!(
            "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\ncount = 2\norder = \
             \"{order}\"\n"
        )
    };
    let mut env = hook_env(dir.path(), &settings("right_to_left"));
    let paths = env.paths.clone().unwrap();
    let mut profiles = Profiles::load(paths.displays()).unwrap();
    profiles.remember(Profile::capture(&desk()).unwrap());
    profiles.save().unwrap();
    // The file for kanshi is as the hook would write it in the end, so the kanshi of the machine
    // isn't told to read its config.
    let files = super::kanshi::KanshiFiles::in_dir(dir.path());
    std::fs::write(&files.config, format!("include {}\n", files.ours.display())).unwrap();
    let state = State::load(Registry::builtin(), paths.clone());
    let placing = super::workspaces::Placing::of(&state);
    files
        .write(&files.config_for(&profiles, placing, super::lid::is_on(&state)))
        .unwrap();
    env.kanshi = Some(files);
    std::fs::write(
        paths.path(crate::paths::Layer::Shared),
        settings("left_to_right"),
    )
    .unwrap();
    env.started = true;
    // The displays don't stand yet when the hook looks first, and the order changes then.
    let before = DESK.replace(r#""rect": {"x": 5120,"#, r#""rect": {"x": -1476,"#);
    let (asked, changed) = (AtomicUsize::new(0), settings("right_to_left"));
    let sway = FakeSway::with_version(SWAY_1_10, move |kind, _| match kind {
        wire::GET_OUTPUTS if asked.fetch_add(1, Ordering::SeqCst) < 3 => {
            std::fs::write(paths.path(crate::paths::Layer::Shared), &changed).unwrap();
            message(kind, &before)
        }
        wire::GET_OUTPUTS => message(kind, DESK),
        wire::GET_WORKSPACES => message(kind, "[]"),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    block_on(super::hooks::workspaces(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    let commands = sway.commands();
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert!(
        commands[0].starts_with(r#"workspace "1" output "eDP-1" "#),
        "{commands:?}"
    );
}

#[test]
fn displays_without_a_profile_of_ours_stand_only_once_kanshi_is_there() {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use super::workspaces::settled;
    // kanshi starts later than the displays must stand still for.
    let sway = with_outputs(&[DESK]);
    let started = Instant::now();
    let came = Cell::new(None);
    let to_come = || {
        if came.get().is_none() && started.elapsed() >= Duration::from_millis(1200) {
            came.set(Some(started.elapsed()));
        }
        came.get().is_none()
    };
    block_on(settled(&mut sway.connect(), None, to_come)).unwrap();
    let came = came.get().expect("the hook didn't wait for kanshi");
    // From then on they stood still for a while, in which kanshi may move them.
    assert!(started.elapsed() >= came + Duration::from_millis(500));

    // A kanshi that never starts holds the workspaces up for a few seconds only.
    let started = Instant::now();
    block_on(settled(&mut sway.connect(), None, || true)).unwrap();
    assert!(started.elapsed() >= Duration::from_secs(4));
}

#[test]
fn the_mirror_hook_does_nothing_without_a_profile_that_mirrors() {
    let dir = tempfile::tempdir().unwrap();
    let env = hook_env(dir.path(), "version = 1\n");
    let sway = desk_sway();
    let started = block_on(super::hooks::mirror(
        &mut sway.connect(),
        &env,
        &mut Vec::new(),
    ))
    .unwrap();
    assert_eq!(started, 0);
    assert_eq!(sway.commands(), [] as [&str; 0]);
}

#[test]
fn an_output_has_the_brand_people_know_and_says_whether_it_is_built_in() {
    let list = desk();
    let panel = list.find("eDP-1").unwrap();
    assert!(panel.is_built_in());
    assert_eq!(panel.brand().as_deref(), Some("InfoVision"));
    let samsung = list.find("DP-5").unwrap();
    assert!(!samsung.is_built_in());
    assert_eq!(samsung.brand().as_deref(), Some("Samsung"));
    // A make that doesn't say: no brand.
    assert_eq!(list.find("HDMI-A-1").unwrap().brand(), None);
    // EDID names some makes after the company behind the brand.
    let lg = Outputs::new(&outputs(
        r#"[{"name": "DP-1", "active": true, "primary": false, "make": "Goldstar Company Ltd",
             "model": "LG ULTRAFINE", "serial": "1", "modes": []}]"#,
    ));
    assert_eq!(lg.find("DP-1").unwrap().brand().as_deref(), Some("LG"));
}

#[test]
fn modes_are_offered_a_size_at_a_time_then_a_rate_at_a_time() {
    use super::modes;
    let list = desk();
    let samsung = list.find("DP-5");
    let size = |mode: &Mode| (mode.width(), mode.height(), mode.refresh());
    // A mode per size, largest first, each the fastest of its size.
    let sizes: Vec<_> = modes::sizes(samsung, None).iter().map(size).collect();
    assert_eq!(
        sizes,
        [(2560, 1440, Some(59951)), (1920, 1080, Some(60000))]
    );
    // The mode in use stands for its size, also when the output doesn't list it.
    let slow = Mode::parse("1920x1080@50Hz").unwrap();
    let sizes: Vec<_> = modes::sizes(samsung, Some(slow)).iter().map(size).collect();
    assert_eq!(sizes[1], (1920, 1080, Some(50000)));
    // The rates of one size, each once, fastest first.
    let rates: Vec<_> = modes::rates(samsung, slow).iter().map(size).collect();
    assert_eq!(
        rates,
        [(1920, 1080, Some(60000)), (1920, 1080, Some(50000))]
    );
}

#[test]
fn a_profile_of_the_users_after_ours_sets_up_the_displays_it_matches() {
    let dir = tempfile::tempdir().unwrap();
    let files = super::kanshi::KanshiFiles::in_dir(dir.path());
    let ours = files.ours.display().to_string();
    let with = |profiles: &str| {
        std::fs::write(&files.config, format!("include {ours}\n{profiles}")).unwrap();
        files.sets_up(&desk())
    };
    // Only the panel: the monitors are connected too, so it doesn't match.
    assert!(!with("profile Laptop {\n    output eDP-1 enable\n}\n"));
    // Any number of displays matches whatever is connected.
    assert!(with("profile Any {\n    ...output * enable\n}\n"));
    // Before ours it isn't one of those whose displays Sway Things leaves to it.
    std::fs::write(
        &files.config,
        format!("profile Any {{\n    ...output * enable\n}}\ninclude {ours}\n"),
    )
    .unwrap();
    assert!(!files.sets_up(&desk()));
}

/// The laptop's panel and a projector (no serials, so named by their connectors).
const PROJECTOR: &str = r#"[
  {"name": "eDP-1", "active": true, "primary": false, "make": "A", "model": "Panel",
   "serial": "Unknown", "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
   "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
  {"name": "HDMI-A-1", "active": true, "primary": false, "make": "B", "model": "Projector",
   "serial": "Unknown", "modes": [{"width": 1920, "height": 1080, "refresh": 60000}],
   "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
]"#;

/// A sway with [`PROJECTOR`], workspace 2 with a window on the projector and none focused (so
/// nothing waits for the focus), on which every command succeeds.
fn projector_sway() -> crate::ipc::tests::FakeSway {
    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    const WORKSPACES: &str = r#"[
      {"id": 2, "num": 2, "name": "2", "layout": "splith", "visible": true, "focused": false,
       "urgent": false, "representation": "H[foot]", "orientation": "horizontal",
       "output": "HDMI-A-1", "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    const TREE: &str = r#"{
      "id": 1, "name": "root", "type": "root", "border": "none", "current_border_width": 0,
      "layout": "splith", "orientation": "horizontal", "percent": null,
      "rect": {"x": 0, "y": 0, "width": 3840, "height": 1080},
      "window_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
      "deco_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
      "geometry": {"x": 0, "y": 0, "width": 0, "height": 0},
      "urgent": false, "focused": false, "focus": [], "sticky": false,
      "floating_nodes": [], "nodes": []
    }"#;
    FakeSway::with_version(SWAY_1_10, |kind, _| match kind {
        wire::GET_OUTPUTS => message(kind, PROJECTOR),
        wire::GET_WORKSPACES => message(kind, WORKSPACES),
        wire::GET_TREE => message(kind, TREE),
        _ => message(kind, r#"[{"success": true}]"#),
    })
}

/// The projector showing the panel's picture, as `wl-mirror` is asked for it.
fn projector_picture() -> Vec<String> {
    [
        "--fullscreen-output",
        "HDMI-A-1",
        "--scaling",
        "fit",
        "--title",
        super::mirror::TITLE,
        "eDP-1",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn panel_mirror() -> super::mirror::Mirror {
    super::mirror::Mirror {
        of: "eDP-1".to_owned(),
        scaling: super::mirror::Scaling::Fit,
        gathered: Vec::new(),
        session: String::new(),
    }
}

#[test]
fn the_mirror_hook_starts_the_picture_a_profile_asks_for_once() {
    use super::mirror::StandIn;
    use super::profiles::{Profile, Profiles};
    let dir = tempfile::tempdir().unwrap();
    let mut env = hook_env(dir.path(), "version = 1\n");
    let (programs, stand_in) = StandIn::programs();
    env.programs = programs;
    let mut profile = Profile::capture(&Outputs::new(&outputs(PROJECTOR))).unwrap();
    assert!(profile.set_mirror("HDMI-A-1", Some(panel_mirror())));
    let mut profiles = Profiles::empty(env.paths.as_ref().unwrap().displays());
    profiles.remember(profile);
    profiles.save().unwrap();

    let sway = projector_sway();
    let mut problems = Vec::new();
    let started = block_on(super::hooks::mirror(
        &mut sway.connect(),
        &env,
        &mut problems,
    ));
    assert_eq!(started.unwrap(), 1);
    assert_eq!(problems, []);
    assert_eq!(stand_in.noted().started, [projector_picture()]);
    // The workspace on the projector went to the panel first.
    let commands = sway.commands().join("\n");
    assert!(
        commands.contains(r#"workspace "2" output "eDP-1""#),
        "{commands}"
    );
    // It runs: once more, nothing starts.
    let started = block_on(super::hooks::mirror(
        &mut sway.connect(),
        &env,
        &mut problems,
    ));
    assert_eq!(started.unwrap(), 0);
    assert_eq!(stand_in.noted().started.len(), 1);
}

#[test]
fn a_picture_set_for_a_display_starts_and_ends_and_its_display_goes_back() {
    use super::mirror::StandIn;
    use super::profiles::Profiles;
    use crate::live::{Live, Waiting};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("settings.toml"), "version = 1\n").unwrap();
    let mut state = State::load(
        Registry::builtin(),
        Paths::new(dir.path(), dir.path(), "host").unwrap(),
    );
    let displays = dir.path().join("displays.toml");
    let mut session = super::Session::default();
    session.set_profiles(Profiles::empty(&displays));
    let (programs, stand_in) = StandIn::programs();
    session.set_programs(programs);
    let sway = projector_sway();
    let mut client = sway.connect();
    let mut waiting = Waiting::default();
    let mut live = Live {
        client: Some(&mut client),
        state: &mut state,
        waiting: &mut waiting,
        pending: None,
        generated: dir.path(),
    };

    // A display that isn't connected: nothing to end, and no picture to start.
    block_on(session.set_mirror(&mut live, "DP-7", None)).unwrap();
    assert!(matches!(
        block_on(session.set_mirror(&mut live, "DP-7", Some(panel_mirror()))),
        Err(super::DisplaysError::Mirror)
    ));
    assert_eq!(stand_in.noted().started, [] as [Vec<String>; 0]);

    // The projector shows the panel: remembered, and started.
    block_on(session.set_mirror(&mut live, "HDMI-A-1", Some(panel_mirror()))).unwrap();
    assert_eq!(stand_in.noted().started, [projector_picture()]);
    let saved = Profiles::load(&displays).unwrap();
    assert!(saved.iter().any(super::profiles::Profile::mirrors));

    // Its own content again: the picture ends, and the projector goes back where it stood.
    block_on(session.set_mirror(&mut live, "HDMI-A-1", None)).unwrap();
    assert_eq!(stand_in.noted().ended, ["1"]);
    assert_eq!(stand_in.noted().running, [] as [(String, Vec<String>); 0]);
    assert!(
        sway.commands()
            .contains(&r#"output "HDMI-A-1" pos 1920 0"#.to_owned()),
        "{:?}",
        sway.commands()
    );
}

/// Profiles at `path` in which the projector of [`PROJECTOR`] shows the panel.
fn projector_profiles(path: &std::path::Path) -> super::profiles::Profiles {
    use super::profiles::{Profile, Profiles};
    let mut profile = Profile::capture(&Outputs::new(&outputs(PROJECTOR))).unwrap();
    assert!(profile.set_mirror("HDMI-A-1", Some(panel_mirror())));
    let mut profiles = Profiles::empty(path);
    profiles.remember(profile);
    profiles
}

#[test]
fn a_picture_that_doesn_t_run_is_started_again_and_only_then() {
    use super::mirror::StandIn;
    let dir = tempfile::tempdir().unwrap();
    let (programs, stand_in) = StandIn::programs();
    let sway = projector_sway();
    let mut client = sway.connect();
    let found = Outputs::new(&outputs(PROJECTOR));
    let mut heal = |profiles: &mut super::profiles::Profiles| {
        block_on(super::mirror::heal(
            &mut client,
            &programs,
            profiles,
            &mut Vec::new(),
        ))
        .unwrap()
    };

    // Nothing mirrors: nothing to start, nothing asked.
    let mut none = super::profiles::Profiles::empty(&dir.path().join("none.toml"));
    assert_eq!(heal(&mut none), 0);
    assert_eq!(sway.requests(), []);

    let mut profiles = projector_profiles(&dir.path().join("displays.toml"));
    assert!(super::mirror::missing(&programs, &profiles, &found));
    assert_eq!(heal(&mut profiles), 1);
    assert_eq!(stand_in.noted().started, [projector_picture()]);
    assert!(!super::mirror::missing(&programs, &profiles, &found));
    // It runs: nothing is sent, and nothing starts.
    let sent = sway.commands().len();
    assert_eq!(heal(&mut profiles), 0);
    assert_eq!(sway.commands().len(), sent);
    assert_eq!(stand_in.noted().started.len(), 1);
}

#[test]
fn a_display_shows_a_workspace_of_its_own_again_only_when_its_picture_ended() {
    use super::mirror::StandIn;
    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    const ENDED: &str = r#"[
      {"id": 1, "num": 1, "name": "1", "layout": "splith", "visible": true, "focused": true,
       "urgent": false, "representation": null, "orientation": "horizontal",
       "output": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"id": 2, "num": -1, "name": "Mirror HDMI-A-1", "layout": "splith", "visible": true,
       "focused": false, "urgent": false, "representation": null,
       "orientation": "horizontal", "output": "HDMI-A-1",
       "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    let dir = tempfile::tempdir().unwrap();
    let (programs, _stand_in) = StandIn::programs();
    let profiles = super::profiles::Profiles::empty(&dir.path().join("displays.toml"));
    // No picture's workspace: nothing to do.
    let sway = projector_sway();
    let left = block_on(super::mirror::leave_ended(
        &mut sway.connect(),
        &programs,
        &profiles,
    ));
    assert_eq!(left.unwrap(), 0);
    assert_eq!(sway.commands(), [] as [&str; 0]);

    // The projector still shows the workspace of a picture no profile asks for any more.
    let sway = FakeSway::with_version(SWAY_1_10, |kind, _| match kind {
        wire::GET_OUTPUTS => message(kind, PROJECTOR),
        wire::GET_WORKSPACES => message(kind, ENDED),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    let left = block_on(super::mirror::leave_ended(
        &mut sway.connect(),
        &programs,
        &profiles,
    ));
    assert_eq!(left.unwrap(), 3);
    assert_eq!(
        sway.commands(),
        [concat!(
            r#"focus output "HDMI-A-1"; workspace --no-auto-back-and-forth "2"; "#,
            r#"workspace --no-auto-back-and-forth "1""#
        )]
    );
}

#[test]
fn a_starting_picture_gives_the_focus_back_to_the_workspace_that_had_it() {
    use super::mirror::StandIn;
    use crate::ipc::tests::{FakeSway, SWAY_1_10, message};
    use crate::ipc::wire;
    use std::sync::atomic::{AtomicUsize, Ordering};
    /// The panel's workspaces, 3 focused, before the picture starts.
    const BEFORE: &str = r#"[
      {"id": 1, "num": 1, "name": "1", "layout": "splith", "visible": false, "focused": false,
       "urgent": false, "representation": null, "orientation": "horizontal",
       "output": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"id": 3, "num": 3, "name": "3", "layout": "splith", "visible": true, "focused": true,
       "urgent": false, "representation": null, "orientation": "horizontal",
       "output": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    /// Then the picture's window took the focus.
    const AFTER: &str = r#"[
      {"id": 1, "num": 1, "name": "1", "layout": "splith", "visible": false, "focused": false,
       "urgent": false, "representation": null, "orientation": "horizontal",
       "output": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"id": 3, "num": 3, "name": "3", "layout": "splith", "visible": true, "focused": false,
       "urgent": false, "representation": null, "orientation": "horizontal",
       "output": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1920, "height": 1080}},
      {"id": 4, "num": -1, "name": "Mirror HDMI-A-1", "layout": "splith", "visible": true,
       "focused": true, "urgent": false, "representation": null,
       "orientation": "horizontal", "output": "HDMI-A-1",
       "rect": {"x": 1920, "y": 0, "width": 1920, "height": 1080}}
    ]"#;
    const TREE: &str = r#"{
      "id": 1, "name": "root", "type": "root", "border": "none", "current_border_width": 0,
      "layout": "splith", "orientation": "horizontal", "percent": null,
      "rect": {"x": 0, "y": 0, "width": 3840, "height": 1080},
      "window_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
      "deco_rect": {"x": 0, "y": 0, "width": 0, "height": 0},
      "geometry": {"x": 0, "y": 0, "width": 0, "height": 0},
      "urgent": false, "focused": false, "focus": [], "sticky": false,
      "floating_nodes": [], "nodes": []
    }"#;
    let asked = AtomicUsize::new(0);
    let sway = FakeSway::with_version(SWAY_1_10, move |kind, _| match kind {
        wire::GET_WORKSPACES if asked.fetch_add(1, Ordering::SeqCst) == 0 => message(kind, BEFORE),
        wire::GET_WORKSPACES => message(kind, AFTER),
        wire::GET_TREE => message(kind, TREE),
        _ => message(kind, r#"[{"success": true}]"#),
    });
    let dir = tempfile::tempdir().unwrap();
    let (programs, _stand_in) = StandIn::programs();
    let profiles = projector_profiles(&dir.path().join("displays.toml"));
    let started = block_on(super::mirror::apply_keeping_focus(
        &mut sway.connect(),
        &programs,
        &profiles,
        &Outputs::new(&outputs(PROJECTOR)),
    ));
    assert_eq!(started.unwrap(), 1);
    assert_eq!(
        sway.commands(),
        [r#"workspace --no-auto-back-and-forth "3""#]
    );
}

#[test]
fn the_lid_hook_turns_the_panel_off_only_while_its_switch_is_on() {
    use crate::command::LidAction;
    let dir = tempfile::tempdir().unwrap();
    let note = dir.path().join("lid");
    let mut env = hook_env(dir.path(), "version = 1\n\n[lid]\npanel_off = true\n");
    env.lid_note = Some(note.clone());
    let sway = desk_sway();
    let lid = |action: LidAction, env: &super::hooks::HookEnv| {
        let before = sway.commands().len();
        block_on(super::hooks::lid_on(
            &mut sway.connect(),
            Some(action),
            env,
            None,
        ))
        .unwrap();
        sway.commands().split_off(before)
    };
    // The monitors are on: the panel goes off, and is noted.
    assert_eq!(lid(LidAction::Closed, &env), [r#"output "eDP-1" disable"#]);
    assert!(
        std::fs::read_to_string(&note)
            .unwrap()
            .ends_with("\neDP-1\n")
    );
    // Opened, it comes back.
    assert_eq!(lid(LidAction::Open, &env), [r#"output "eDP-1" enable"#]);
    assert!(!note.exists());
    // With the switch off, closing the lid does nothing.
    let mut off = hook_env(dir.path(), "version = 1\n");
    off.lid_note = Some(note.clone());
    assert_eq!(lid(LidAction::Closed, &off), [] as [&str; 0]);
    assert!(!note.exists());
}

#[test]
fn a_display_that_is_off_or_has_no_scale_reports_none() {
    let outputs = Outputs::new(
        &serde_json::from_str::<Vec<_>>(
            r#"[{"name": "DP-1", "active": false, "primary": false, "make": "A", "model": "B",
                 "serial": "1", "scale": 1.5, "modes": []},
                {"name": "DP-2", "active": true, "primary": false, "make": "A", "model": "B",
                 "serial": "2", "scale": 0.0, "modes": []},
                {"name": "DP-3", "active": true, "primary": false, "make": "A", "model": "B",
                 "serial": "3", "scale": 1.5, "modes": []}]"#,
        )
        .unwrap(),
    );
    let scale = |identifier: &str| outputs.get(identifier).unwrap().scale();
    assert_eq!(scale("A B 1"), None);
    assert_eq!(scale("A B 2"), None);
    assert_eq!(scale("A B 3"), Some(1.5));
}
