// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use async_io::block_on;

use super::ServicesLook;
use crate::doctor::tests::{INCLUDE, Setup, none, one};
use crate::doctor::{Checkup, Code, Diagnosis, Severity};
use crate::night_light::{Foreign, PlanError, Problem};
use crate::power::idle::LockError;
use crate::shell::Snippet;
use crate::swayosd::Server;

/// A session where everything runs.
fn all_well() -> ServicesLook {
    ServicesLook {
        night_light: true,
        other_night_light: None,
        night_light_problem: None,
        idle: true,
        other_idle: None,
        idle_wanted: true,
        osd: Server::Runs,
        not_locked: None,
        missing_themes: Vec::new(),
    }
}

fn diagnose(setup: &Setup, look: ServicesLook) -> Diagnosis {
    block_on(
        Checkup {
            services: Some(look),
            ..setup.checkup()
        }
        .diagnose(),
    )
}

const ON: &str = "version = 1\n[night_light]\nenabled = true\n[idle]\nenabled = true\n\
                  [shortcuts.media]\nvolume = true\nvolume_osd = true\n";

const CODES: [Code; 5] = [
    Code::NightLightNotRunning,
    Code::IdleNotRunning,
    Code::OsdNotRunning,
    Code::ScreenNotLocked,
    Code::ThemeMissing,
];

#[test]
fn nothing_is_reported_while_everything_runs_or_is_off() {
    let stopped = ServicesLook {
        night_light: false,
        idle: false,
        osd: Server::Missing,
        ..all_well()
    };
    for (settings, look) in [(ON, all_well()), ("version = 1\n", stopped)] {
        let diagnosis = diagnose(&Setup::new(settings, INCLUDE), look);
        for code in CODES {
            none(&diagnosis, code);
        }
    }
}

#[test]
fn what_is_on_but_does_not_run_comes_with_the_command_that_starts_it() {
    let look = ServicesLook {
        night_light: false,
        idle: false,
        osd: Server::Missing,
        ..all_well()
    };
    let diagnosis = diagnose(&Setup::new(ON, INCLUDE), look);
    for (code, severity, snippet) in [
        (
            Code::NightLightNotRunning,
            Severity::Warning,
            Snippet::Command("sway-things hook night-light".to_owned()),
        ),
        (
            Code::IdleNotRunning,
            Severity::Problem,
            Snippet::Command("sway-things hook idle".to_owned()),
        ),
        (
            Code::OsdNotRunning,
            Severity::Problem,
            Snippet::Line("exec swayosd-server".to_owned()),
        ),
    ] {
        let finding = one(&diagnosis, code);
        assert_eq!(finding.severity, severity);
        assert_eq!(finding.snippets, [snippet]);
        assert!(finding.key.is_some());
    }
}

#[test]
fn a_program_the_user_starts_is_named_with_its_line() {
    let config = format!("exec wlsunset -l 1 -L 1\nexec swayidle -w\n{INCLUDE}");
    let look = ServicesLook {
        night_light: false,
        idle: false,
        ..all_well()
    };
    let diagnosis = diagnose(&Setup::new(ON, &config), look);
    for (code, line) in [(Code::NightLightNotRunning, 1), (Code::IdleNotRunning, 2)] {
        let finding = one(&diagnosis, code);
        assert_eq!(finding.severity, Severity::Warning);
        assert_eq!(finding.line, Some(line));
    }
    // Started somewhere else.
    let look = ServicesLook {
        night_light: false,
        other_night_light: Some(Foreign {
            program: "gammastep".to_owned(),
            pid: 7,
        }),
        idle: false,
        other_idle: Some(8),
        ..all_well()
    };
    let diagnosis = diagnose(&Setup::new(ON, INCLUDE), look);
    assert!(
        one(&diagnosis, Code::NightLightNotRunning)
            .message
            .english()
            .contains("gammastep")
    );
    one(&diagnosis, Code::IdleNotRunning);
}

#[test]
fn why_the_night_light_cannot_run_is_said_but_a_missing_program_only_once() {
    let look = |problem| ServicesLook {
        night_light: false,
        night_light_problem: Some(problem),
        ..all_well()
    };
    let setup = Setup::new(ON, INCLUDE);
    let diagnosis = diagnose(&setup, look(Problem::Plan(PlanError::TimesOrder)));
    assert_eq!(
        one(&diagnosis, Code::NightLightNotRunning).severity,
        Severity::Problem
    );
    // The check of the helper programs reports it.
    none(
        &diagnose(&setup, look(Problem::NoTool)),
        Code::NightLightNotRunning,
    );
}

#[test]
fn a_failed_lock_and_a_missing_theme_are_reported() {
    let look = ServicesLook {
        not_locked: Some(LockError::TimedOut),
        missing_themes: vec![("cursor.theme", "Bibata".to_owned())],
        ..all_well()
    };
    let diagnosis = diagnose(&Setup::new("version = 1\n", INCLUDE), look);
    let failed = one(&diagnosis, Code::ScreenNotLocked);
    assert_eq!(failed.severity, Severity::Problem);
    assert!(failed.message.english().contains("in time"));
    let theme = one(&diagnosis, Code::ThemeMissing);
    assert_eq!(theme.key, Some("cursor.theme"));
    assert!(theme.message.english().contains("Bibata"));
}
