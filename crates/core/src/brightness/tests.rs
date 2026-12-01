// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::path::Path;

use super::ddc::{self, Access, Monitor};
use super::{Device, Kind, Level, device_in, devices_in, percent_of, raw_of, screen_in};

fn write_device(root: &Path, class: &str, name: &str, kind: Option<&str>, value: u32, max: u32) {
    let dir = root.join(class).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("brightness"), format!("{value}\n")).unwrap();
    std::fs::write(dir.join("max_brightness"), format!("{max}\n")).unwrap();
    if let Some(kind) = kind {
        std::fs::write(dir.join("type"), format!("{kind}\n")).unwrap();
    }
}

#[test]
fn devices_are_the_backlights_by_preference_then_the_keyboard() {
    let root = tempfile::tempdir().unwrap();
    write_device(
        root.path(),
        "backlight",
        "intel_backlight",
        Some("raw"),
        600,
        1200,
    );
    write_device(
        root.path(),
        "backlight",
        "acpi_video0",
        Some("firmware"),
        5,
        10,
    );
    write_device(root.path(), "backlight", "broken", Some("raw"), 5, 0);
    write_device(root.path(), "leds", "tpacpi::kbd_backlight", None, 1, 2);
    write_device(root.path(), "leds", "input0::capslock", None, 0, 1);
    let found = devices_in(root.path());
    let names: Vec<(&str, Kind)> = found
        .iter()
        .map(|device| (device.name.as_str(), device.kind))
        .collect();
    assert_eq!(
        names,
        [
            ("acpi_video0", Kind::Firmware),
            ("intel_backlight", Kind::Raw),
            ("tpacpi::kbd_backlight", Kind::Keyboard),
        ]
    );
    assert_eq!(found[1].percent(), Some(50));
    assert_eq!(found[2].kind.subsystem(), "leds");
}

#[test]
fn a_backlight_never_goes_below_one_percent_but_the_keyboard_goes_off() {
    let panel = Device {
        name: "amdgpu_bl1".into(),
        kind: Kind::Raw,
        brightness: Level::Raw(49150),
        max: 65535,
    };
    assert_eq!(panel.min_raw(), 655);
    assert_eq!(panel.raw_for(0), 655);
    assert_eq!(panel.raw_for(100), 65535);
    assert_eq!(panel.raw_for(150), 65535);
    // A small range still keeps one step lit.
    let small = Device {
        name: "acpi_video0".into(),
        kind: Kind::Firmware,
        brightness: Level::Raw(1),
        max: 7,
    };
    assert_eq!(small.min_raw(), 1);
    assert_eq!(small.stepped(false), Some(1));
    assert_eq!(small.stepped(true), Some(2));
    let keyboard = Device {
        name: "tpacpi::kbd_backlight".into(),
        kind: Kind::Keyboard,
        brightness: Level::Raw(1),
        max: 2,
    };
    assert_eq!(keyboard.raw_for(0), 0);
    assert_eq!(keyboard.stepped(false), Some(0));
    assert_eq!(keyboard.stepped(true), Some(2));
}

#[test]
fn a_keyboard_light_above_its_maximum_is_auto_and_a_backlight_is_capped() {
    // As thinkpad_acpi reads in auto mode: `brightness` 3 of `max_brightness` 2.
    let root = tempfile::tempdir().unwrap();
    write_device(root.path(), "leds", "tpacpi::kbd_backlight", None, 3, 2);
    write_device(
        root.path(),
        "backlight",
        "acpi_video0",
        Some("firmware"),
        12,
        10,
    );
    let keyboard = device_in(root.path(), "tpacpi::kbd_backlight").unwrap();
    assert_eq!(keyboard.brightness, Level::Auto);
    assert!(keyboard.is_auto());
    assert_eq!(keyboard.raw(), None);
    assert_eq!(keyboard.percent(), None);
    assert_eq!(keyboard.stepped(true), None);
    assert_eq!(keyboard.stepped(false), None);
    // A step can still be chosen.
    assert_eq!(keyboard.raw_for(50), 1);
    let screen = screen_in(root.path()).unwrap();
    assert_eq!(screen.brightness, Level::Raw(10));
    assert_eq!(screen.percent(), Some(100));
}

#[test]
fn percent_and_raw_round_to_the_nearest() {
    assert_eq!(percent_of(49150, 65535), 75);
    assert_eq!(percent_of(0, 0), 0);
    assert_eq!(percent_of(20, 10), 100);
    assert_eq!(raw_of(75, 65535), 49151);
    assert_eq!(raw_of(50, 7), 4);
    for max in [1, 7, 100, 255, 1200, 65535, 120_000] {
        for percent in 0..=100 {
            let back = percent_of(raw_of(percent, max), max);
            assert!(
                back.abs_diff(percent) <= 100 / max.min(100) + 1,
                "{max} {percent}"
            );
        }
    }
}

const DETECT: &str = "\
Display 1
   I2C bus:          /dev/i2c-6
   DRM connector:    card1-DP-1
   drm_connector_id: 101
   Monitor:          DEL:DELL U2720Q:ABC123

Invalid display
   I2C bus:          /dev/i2c-2
   DRM connector:    card1-eDP-1
   Monitor:          LEN:TL140ADXP22:

Display 2
   I2C bus:          /dev/i2c-7
   DRM_connector:    card1-HDMI-A-1
   Monitor:          GSM::

Display 3
   I2C bus:          /dev/i2c-3
   DRM connector:    card0-eDP-1
   Monitor:          BOE:NE135:
";

#[test]
fn detect_finds_the_external_monitors_by_bus() {
    assert_eq!(
        ddc::parse_detect(DETECT),
        [
            Monitor {
                bus: 6,
                name: "DELL U2720Q".into(),
                connector: Some("DP-1".into()),
            },
            Monitor {
                bus: 7,
                name: "GSM".into(),
                connector: Some("HDMI-A-1".into()),
            },
        ]
    );
    assert_eq!(ddc::parse_detect("No displays found.\n"), []);
}

#[test]
fn a_brightness_answer_is_current_and_max() {
    assert_eq!(
        ddc::parse_level("VCP 10 C 40 100\n"),
        Some(ddc::Level {
            current: 40,
            max: 100
        })
    );
    assert_eq!(ddc::parse_level("VCP 10 ERR\n"), None);
    assert_eq!(ddc::parse_level("VCP 10 C 40 0\n"), None);
    assert_eq!(ddc::parse_level("VCP 12 C 40 100\n"), None);
    assert_eq!(
        ddc::parse_level("VCP 10 C 40 100\n").map(ddc::Level::percent),
        Some(40)
    );
}

#[test]
fn access_tells_missing_buses_from_missing_rights() {
    let dev = tempfile::tempdir().unwrap();
    assert_eq!(ddc::access_in(dev.path()), Access::NoBuses);
    // Regular files stand in for the buses: one that can be opened is enough.
    std::fs::write(dev.path().join("i2c-3"), "").unwrap();
    assert_eq!(ddc::access_in(dev.path()), Access::Granted);
}
