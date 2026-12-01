// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;
use std::path::Path;

use super::act::kernel_source;
use super::{PowerSource, Settings, own_lines, plan};
use crate::registry::Value;
use crate::sway_config::{MemoryFiles, parse};

fn settings(values: &[(&str, Value)]) -> Settings {
    let values: BTreeMap<String, Value> = values
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect();
    Settings::read(|key| values.get(key).cloned())
}

#[test]
fn nothing_runs_until_the_switch_is_on() {
    let defaults = settings(&[]);
    assert!(!defaults.on);
    assert_eq!(defaults.lock, Some(5));
    assert_eq!(defaults.screens_off, Some(10));
    assert_eq!(
        (defaults.suspend_battery, defaults.suspend_ac),
        (None, None)
    );
    assert!(defaults.lock_before_sleep);
    assert_eq!(plan(&defaults, true), None);
}

#[test]
fn the_defaults_lock_turn_the_screens_off_and_lock_before_sleep() {
    let on = settings(&[("idle.enabled", Value::Bool(true))]);
    let plan = plan(&on, true).unwrap();
    assert_eq!(
        plan.args,
        [
            "-w",
            "-C",
            "/dev/null",
            "timeout",
            "300",
            "sway-things hook idle lock",
            "timeout",
            "600",
            "sway-things hook idle screens-off",
            "resume",
            "sway-things hook idle screens-on",
            "before-sleep",
            "sway-things hook idle lock",
            "after-resume",
            "sway-things hook idle screens-on",
            "lock",
            "sway-things hook idle lock",
        ]
    );
}

#[test]
fn a_timeout_per_power_source_suspends() {
    let suspend = settings(&[
        ("idle.enabled", Value::Bool(true)),
        ("idle.lock", Value::Bool(false)),
        ("idle.screens_off", Value::Bool(false)),
        ("idle.lock_before_sleep", Value::Bool(false)),
        ("idle.suspend_battery", Value::Bool(true)),
        ("idle.suspend_ac", Value::Bool(true)),
        ("idle.suspend_ac_after", Value::Integer(90)),
    ]);
    let plan = plan(&suspend, false).unwrap();
    assert_eq!(
        plan.args,
        [
            "-w",
            "-C",
            "/dev/null",
            "timeout",
            "900",
            "sway-things hook idle suspend --on battery",
            "timeout",
            "5400",
            "sway-things hook idle suspend --on ac",
        ]
    );
}

#[test]
fn without_swaylock_nothing_locks() {
    let on = settings(&[
        ("idle.enabled", Value::Bool(true)),
        ("idle.screens_off", Value::Bool(false)),
    ]);
    assert_eq!(plan(&on, false), None);
    let with_screens = settings(&[("idle.enabled", Value::Bool(true))]);
    let args = plan(&with_screens, false).unwrap().args;
    assert!(!args.iter().any(|arg| arg.ends_with(" lock")), "{args:?}");
    assert!(args.contains(&"sway-things hook idle screens-off".to_owned()));
}

#[test]
fn minutes_out_of_range_are_clamped_and_the_order_is_free() {
    let odd = settings(&[
        ("idle.enabled", Value::Bool(true)),
        ("idle.lock_after", Value::Integer(500)),
        ("idle.screens_off_after", Value::Integer(1)),
    ]);
    assert_eq!((odd.lock, odd.screens_off), (Some(120), Some(1)));
}

#[test]
fn a_new_setting_is_a_new_fingerprint() {
    let on = settings(&[("idle.enabled", Value::Bool(true))]);
    let longer = settings(&[
        ("idle.enabled", Value::Bool(true)),
        ("idle.lock_after", Value::Integer(6)),
    ]);
    let (first, second) = (plan(&on, true).unwrap(), plan(&longer, true).unwrap());
    assert_eq!(first.fingerprint(), plan(&on, true).unwrap().fingerprint());
    assert_ne!(first.fingerprint(), second.fingerprint());
    assert_eq!(first.fingerprint().len(), 16);
}

#[test]
fn lines_that_start_swayidle_are_found_also_in_a_shell_command() {
    let files = MemoryFiles::new().file(
        "/home/me/.config/sway/config",
        "exec swayidle -w timeout 300 'swaylock -f'\n\
         exec_always sh -c 'pkill swayidle; /usr/bin/swayidle -w'\n\
         exec sway-things hook idle\n\
         exec swaylock\n\
         bindsym $mod+l exec swayidle\n",
    );
    let config = parse(Path::new("/home/me/.config/sway/config"), &files);
    let lines: Vec<usize> = own_lines(&config).iter().map(|line| line.line).collect();
    assert_eq!(lines, [1, 2]);
}

#[test]
fn the_kernel_tells_battery_from_ac() {
    let dir = tempfile::tempdir().unwrap();
    let supply = |name: &str, files: &[(&str, &str)]| {
        let path = dir.path().join(name);
        std::fs::create_dir_all(&path).unwrap();
        for (file, text) in files {
            std::fs::write(path.join(file), format!("{text}\n")).unwrap();
        }
    };
    // A desktop without power supplies.
    assert_eq!(kernel_source(dir.path()), PowerSource::Ac);
    supply("BAT0", &[("type", "Battery"), ("status", "Discharging")]);
    supply("AC", &[("type", "Mains"), ("online", "0")]);
    assert_eq!(kernel_source(dir.path()), PowerSource::Battery);
    supply("BAT0", &[("type", "Battery"), ("status", "Not charging")]);
    assert_eq!(kernel_source(dir.path()), PowerSource::Battery);
    supply("AC", &[("type", "Mains"), ("online", "1")]);
    assert_eq!(kernel_source(dir.path()), PowerSource::Ac);
    assert_eq!(kernel_source(&dir.path().join("missing")), PowerSource::Ac);
}
