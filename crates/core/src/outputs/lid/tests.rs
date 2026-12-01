// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use super::*;
use crate::command::Target;
use crate::outputs::mirror::{Mirror, Scaling};
use crate::outputs::profiles::Profile;
use crate::sway_config::{MemoryFiles, parse};

/// A display of sway's `GET_OUTPUTS`, on or off.
fn display(name: &str, active: bool) -> String {
    format!(
        r#"{{"name": "{name}", "active": {active}, "primary": false, "make": "Make",
           "model": "{name}", "serial": "S{name}", "scale": 1.0, "transform": "normal",
           "focused": false,
           "modes": [{{"width": 1920, "height": 1080, "refresh": 60000}}],
           "current_mode": {{"width": 1920, "height": 1080, "refresh": 60000}},
           "rect": {{"x": 0, "y": 0, "width": 1920, "height": 1080}}}}"#
    )
}

/// No panel, no note.
const NONE: [String; 0] = [];

fn outputs(displays: &[String]) -> Outputs {
    Outputs::new(&serde_json::from_str::<Vec<_>>(&format!("[{}]", displays.join(","))).unwrap())
}

#[test]
fn the_lines_bind_the_lid_on_the_lock_screen_and_the_closed_one_at_a_reload() {
    let lines: Vec<String> = bindings()
        .iter()
        .map(|command| command.render(Target::Config).unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "bindswitch --locked --no-warn --reload lid:on exec sway-things hook lid closed",
            "bindswitch --locked --no-warn lid:off exec sway-things hook lid open",
        ]
    );
    let unbound: Vec<String> = unbindings()
        .iter()
        .map(|command| command.render(Target::Ipc).unwrap())
        .collect();
    assert_eq!(
        unbound,
        [
            "unbindswitch --locked lid:on",
            "unbindswitch --locked lid:off"
        ]
    );
    assert!(unbindings()[0].render(Target::Config).is_err());
}

#[test]
fn the_users_own_bindings_of_the_lid_are_found_but_ours() {
    let files = MemoryFiles::new().file(
        "/home/me/.config/sway/config",
        "bindswitch lid:on output eDP-1 disable\n\
         bindswitch --reload --locked lid:toggle exec notify-send lid\n\
         bindswitch tablet:on exec squeekboard\n\
         bindswitch --locked --no-warn lid:off exec sway-things hook lid open\n",
    );
    let config = parse(Path::new("/home/me/.config/sway/config"), &files);
    let lines: Vec<usize> = own_lines(&config).iter().map(|line| line.line).collect();
    assert_eq!(lines, [1, 2]);
}

#[test]
fn the_panel_turns_off_only_while_another_display_is_on() {
    let panel = display("eDP-1", true);
    let monitor = display("DP-1", true);
    assert_eq!(
        panels_to_turn_off(&outputs(&[panel.clone(), monitor.clone()]), None),
        ["eDP-1"]
    );
    // The panel alone: logind decides.
    assert_eq!(
        panels_to_turn_off(&outputs(std::slice::from_ref(&panel)), None),
        NONE
    );
    // The other display is connected but off.
    assert_eq!(
        panels_to_turn_off(&outputs(&[panel, display("DP-1", false)]), None),
        NONE
    );
    // The panel is off already.
    assert_eq!(
        panels_to_turn_off(&outputs(&[display("eDP-1", false), monitor]), None),
        NONE
    );
}

#[test]
fn a_display_that_shows_the_panels_picture_counts_as_none() {
    let both = outputs(&[display("eDP-1", true), display("HDMI-A-1", true)]);
    let mut profile = Profile::capture(&both).unwrap();
    let panel = both.find("eDP-1").unwrap().identifier().to_owned();
    let projector = both.find("HDMI-A-1").unwrap().identifier().to_owned();
    assert!(profile.set_mirror(
        &projector,
        Some(Mirror {
            of: panel,
            scaling: Scaling::Fit,
            gathered: Vec::new(),
            session: String::new(),
        })
    ));
    let mut profiles = Profiles::empty(Path::new("/nonexistent/displays.toml"));
    profiles.remember(profile);
    assert_eq!(panels_to_turn_off(&both, Some(&profiles)), NONE);
    // Without the mirror, the projector shows a desktop of its own.
    assert_eq!(panels_to_turn_off(&both, None), ["eDP-1"]);
}

#[test]
fn the_note_is_of_one_session() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(NOTE);
    assert_eq!(noted_in(&path, "/run/user/1000/sway-ipc.1.sock"), NONE);
    note_in(
        &path,
        "/run/user/1000/sway-ipc.1.sock",
        &["eDP-1".to_owned()],
    );
    assert_eq!(noted_in(&path, "/run/user/1000/sway-ipc.1.sock"), ["eDP-1"]);
    // After another login, the note names other outputs.
    assert_eq!(noted_in(&path, "/run/user/1000/sway-ipc.2.sock"), NONE);
    note_in(&path, "/run/user/1000/sway-ipc.1.sock", &[]);
    assert!(!path.exists());
}
