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

/// The remembered profiles with `profile`, whose display `target` shows `source`.
fn mirrored(mut profile: Profile, target: &str, source: &str) -> Profile {
    assert!(profile.set_mirror(
        target,
        Some(Mirror {
            of: source.to_owned(),
            scaling: Scaling::Fit,
            gathered: Vec::new(),
            session: String::new(),
        })
    ));
    profile
}

#[test]
fn only_a_picture_of_the_panel_that_runs_counts() {
    let id = |outputs: &Outputs, name: &str| outputs.find(name).unwrap().identifier().to_owned();
    // The profile turns the panel off, so the projector's picture of it doesn't run.
    let off = outputs(&[display("eDP-1", false), display("HDMI-A-1", true)]);
    let profile = mirrored(
        Profile::capture(&off).unwrap(),
        &id(&off, "HDMI-A-1"),
        &id(&off, "eDP-1"),
    );
    let mut profiles = Profiles::empty(Path::new("/nonexistent/displays.toml"));
    profiles.remember(profile);
    let both = outputs(&[display("eDP-1", true), display("HDMI-A-1", true)]);
    assert_eq!(panels_to_turn_off(&both, Some(&profiles)), ["eDP-1"]);

    // One display shows the panel, the projector shows the monitor, which is off now: the
    // projector still shows a desktop, though not the panel's.
    let names = ["eDP-1", "DP-1", "DP-2", "HDMI-A-1"];
    let all = outputs(&names.map(|name| display(name, true)));
    let profile = mirrored(
        Profile::capture(&all).unwrap(),
        &id(&all, "DP-2"),
        &id(&all, "eDP-1"),
    );
    let profile = mirrored(profile, &id(&all, "HDMI-A-1"), &id(&all, "DP-1"));
    let mut profiles = Profiles::empty(Path::new("/nonexistent/displays.toml"));
    profiles.remember(profile);
    let monitor_off = outputs(&names.map(|name| display(name, name != "DP-1")));
    assert_eq!(panels_to_turn_off(&monitor_off, Some(&profiles)), ["eDP-1"]);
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

#[test]
fn the_outputs_count_once_sway_reported_the_same_for_half_a_second() {
    use std::time::{Duration, Instant};
    let asked = |sway: &crate::ipc::stand_in::FakeSway| {
        sway.requests()
            .iter()
            .filter(|(kind, _)| *kind == crate::ipc::wire::GET_OUTPUTS)
            .count()
    };
    let one = format!("[{}]", display("eDP-1", true));
    let two = format!("[{},{}]", display("eDP-1", true), display("DP-1", true));

    // The same names from the start: asked every 100 ms until half a second passed.
    let sway = crate::ipc::stand_in::with_outputs(&[&one]);
    let started = Instant::now();
    let found = async_io::block_on(settled(&mut sway.connect())).unwrap();
    let took = started.elapsed();
    assert_eq!(found.len(), 1);
    assert!(asked(&sway) >= 3, "asked {} times", asked(&sway));
    assert!(
        took >= Duration::from_millis(500) && took < Duration::from_secs(3),
        "{took:?}"
    );

    // A display that wakes up starts the half second again, and counts.
    let sway = crate::ipc::stand_in::with_outputs(&[&one, &two]);
    let started = Instant::now();
    let found = async_io::block_on(settled(&mut sway.connect())).unwrap();
    assert_eq!(found.len(), 2);
    assert!(started.elapsed() >= Duration::from_millis(600));
}

/// What the lid is, as the next question is answered.
fn says(closed: Option<bool>) -> Pin<Box<dyn Future<Output = Option<bool>>>> {
    Box::pin(std::future::ready(closed))
}

#[test]
fn a_lid_opened_while_the_displays_settle_keeps_its_panel_on() {
    let dir = tempfile::tempdir().unwrap();
    let note = dir.path().join(NOTE);
    let docked = format!("[{},{}]", display("eDP-1", true), display("DP-1", true));
    let sway = crate::ipc::stand_in::with_outputs(&[&docked]);
    let mut client = sway.connect();
    let run = |client: &mut Client, ask: AskLid| {
        async_io::block_on(closed(client, None, ask, Some(&note))).unwrap()
    };
    // Open again: nothing is turned off, and nothing noted.
    assert_eq!(run(&mut client, || says(Some(false))), NONE);
    assert_eq!(sway.commands(), NONE);
    assert!(!note.exists());
    // Still closed, or nobody to ask: off, and on again once it opens.
    for ask in [(|| says(Some(true))) as AskLid, unknown] {
        assert_eq!(run(&mut client, ask), ["eDP-1"]);
        let on = async_io::block_on(open(&mut client, Some(&note))).unwrap();
        assert_eq!(on, ["eDP-1"]);
        assert!(!note.exists());
    }
}

#[test]
fn opening_the_lid_waits_for_the_hook_that_turns_the_panel_off() {
    let dir = tempfile::tempdir().unwrap();
    let note = dir.path().join(NOTE);
    let docked = format!("[{},{}]", display("eDP-1", true), display("DP-1", true));
    let sway = crate::ipc::stand_in::with_outputs(&[&docked]);
    let mut client = sway.connect();
    let session = session_of(&client);
    let closing = Lock::take_in(dir.path(), LOCK).unwrap();
    let opened = async_io::block_on(futures_lite::future::zip(
        open(&mut client, Some(&note)),
        async {
            async_io::Timer::after(Duration::from_millis(250)).await;
            note_in(&note, &session, &["eDP-1".to_owned()]);
            drop(closing);
        },
    ));
    assert_eq!(opened.0.unwrap(), ["eDP-1"]);
}
