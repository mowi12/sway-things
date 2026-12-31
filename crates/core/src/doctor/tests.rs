// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::shell::Snippet;
use std::cell::RefCell;
use std::fs;
use std::future::{Future, ready};
use std::io;
use std::path::{Path, PathBuf};

use super::{
    Checkup, Code, Diagnosis, Finding, Fix, FixError, Found, Installed, Section, Severity, Step,
};
use crate::generate::tests::{SWAY_1_10, SWAYFX_0_5, TOUCHPAD};
use crate::generate::{ConfigError, Locations, Outcome, Report, Validate};
use crate::gsettings::{GSettingsError, GSettingsStore, NoGSettings};
use crate::hook_program::HookProgram;
use crate::i18n::Text;
use crate::include::{IncludeStatus, WriteAccess};
use crate::ipc::Compositor;
use crate::manifest::HEADER;
use crate::paths::Paths;
use crate::registry::{ConfigFile, GSettingsKey, Registry, Value};
use crate::state::State;
use crate::sway_config::Disk;
use crate::version::SwayVersion;
use async_io::block_on;

/// Accepts every file, reports `errors` for each, or can't run at all; and records what it was
/// asked to validate.
#[derive(Default)]
pub(super) struct Validator {
    errors: Vec<ConfigError>,
    broken: bool,
    asked: RefCell<Vec<PathBuf>>,
}

impl Validate for Validator {
    fn validate(&self, staged: &Path) -> impl Future<Output = io::Result<Vec<ConfigError>>> {
        self.asked.borrow_mut().push(staged.to_owned());
        ready(if self.broken {
            Err(io::Error::new(io::ErrorKind::NotFound, "no sway here"))
        } else {
            Ok(self.errors.clone())
        })
    }
}

pub(super) const INCLUDE: &str = "include {dir}/config/sway/sway-things/*.conf\n";
const GAPS: &str = "version = 1\n\n[windows.gaps]\ninner = 8\n";
const EFFECTS: &str = "version = 1\n\n[effects]\ncorner_radius = 8\n";

pub(super) struct Setup {
    dir: tempfile::TempDir,
    state: State,
    locations: Locations,
    status: IncludeStatus,
    found: Found,
    validator: Validator,
}

impl Setup {
    /// `shared` as settings.toml and `config` as the sway config (`{dir}` stands for the
    /// temporary directory), in a session of sway 1.10.
    pub(super) fn new(shared: &str, config: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("config/sway-things/settings.d")).unwrap();
        fs::write(root.join("config/sway-things/settings.toml"), shared).unwrap();
        let main = root.join("config/sway/config");
        fs::create_dir_all(main.parent().unwrap()).unwrap();
        fs::write(&main, config.replace("{dir}", &root.display().to_string())).unwrap();
        let paths = Paths::new(
            &root.join("config/sway-things"),
            &root.join("state/sway-things"),
            "laptop",
        )
        .unwrap();
        let locations = Locations::new(
            &root.join("config/sway/sway-things"),
            &root.join("state/sway-things"),
        );
        let status = IncludeStatus::detect(Some(&main), &Disk, &locations);
        Self {
            state: State::load(Registry::builtin(), paths),
            locations,
            status,
            found: Found::Session(SWAY_1_10),
            validator: Validator::default(),
            dir,
        }
    }

    pub(super) fn checkup(&self) -> Checkup<'_, Validator> {
        Checkup {
            found: &self.found,
            state: &self.state,
            locations: &self.locations,
            status: &self.status,
            validator: &self.validator,
            outputs: None,
            displays: crate::sway_outputs::Displays::Sway,
            kanshi: None,
            notifications: None,
            path: None,
            gsettings: &NoGSettings,
            apps: None,
            scanners: None,
            environment: None,
            lid_docked: None,
            services: None,
        }
    }

    fn diagnose(&self) -> Diagnosis {
        block_on(self.checkup().diagnose())
    }

    fn fix(&self, overwrite: bool) -> Result<Report, FixError> {
        block_on(self.checkup().fix(overwrite, &WriteAccess::for_tests()))
    }

    fn path(&self, file: ConfigFile) -> PathBuf {
        self.locations.path(file)
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config/sway/config")
    }
}

/// The findings with `code`.
fn with(diagnosis: &Diagnosis, code: Code) -> Vec<&Finding> {
    diagnosis
        .findings()
        .iter()
        .filter(|finding| finding.code == code)
        .collect()
}

/// The one finding with `code`.
pub(super) fn one(diagnosis: &Diagnosis, code: Code) -> &Finding {
    let found = with(diagnosis, code);
    assert_eq!(found.len(), 1, "{code:?} in {diagnosis:#?}");
    found[0]
}

/// That there is no finding with `code`.
pub(super) fn none(diagnosis: &Diagnosis, code: Code) {
    assert_eq!(with(diagnosis, code).len(), 0, "{code:?} in {diagnosis:#?}");
}

fn codes(diagnosis: &Diagnosis) -> Vec<Code> {
    diagnosis
        .findings()
        .iter()
        .map(|finding| finding.code)
        .collect()
}

#[test]
fn progress_names_each_step_before_it_starts() {
    let setup = Setup::new(GAPS, INCLUDE);
    setup.fix(false).unwrap();
    let mut steps = Vec::new();
    let diagnosis = block_on(setup.checkup().diagnose_with(|step| steps.push(step)));
    assert_eq!(diagnosis, setup.diagnose());
    assert_eq!(
        steps,
        [
            Step::Section(Section::Compositor),
            Step::Section(Section::Config),
            Step::Section(Section::Settings),
            Step::Section(Section::Generated),
            Step::Validate(ConfigFile::Appearance),
            Step::Section(Section::Conflicts),
        ]
    );
}

#[test]
fn a_setup_that_works_is_fine() {
    let setup = Setup::new(GAPS, INCLUDE);
    setup.fix(false).unwrap();
    let diagnosis = setup.diagnose();
    assert_eq!(diagnosis.severity(), Severity::Ok, "{diagnosis:#?}");
    assert_eq!(
        codes(&diagnosis),
        [
            Code::Session,
            Code::MainConfig,
            Code::IncludeActive,
            Code::SettingsLoaded,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::FileCurrent,
            Code::FileValid,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::FileNotNeeded,
            Code::NoConflicts,
        ]
    );
    assert!(!diagnosis.can_fix(true));
    assert_eq!(
        one(&diagnosis, Code::Session).message.english(),
        "sway 1.10.1 runs in this session."
    );
    let main = one(&diagnosis, Code::MainConfig);
    assert_eq!(main.file.as_deref(), Some(setup.config().as_path()));
    assert!(
        main.message
            .english()
            .ends_with(" (loaded by the running sway)")
    );
    // Only the file that exists is validated, also after the fix validated it.
    assert_eq!(
        setup.validator.asked.borrow().last(),
        Some(&setup.path(ConfigFile::Appearance))
    );
    for finding in diagnosis.findings() {
        assert_eq!(finding.section(), finding.code.section());
    }
}

#[test]
fn a_missing_include_line_comes_with_the_instructions() {
    let setup = Setup::new(GAPS, "gaps inner 4\n");
    let diagnosis = setup.diagnose();
    assert_eq!(diagnosis.severity(), Severity::Problem);
    let include = one(&diagnosis, Code::IncludeMissing);
    assert_eq!(include.severity, Severity::Problem);
    assert_eq!(
        include.snippets,
        [Snippet::Line(format!(
            "include {}/*.conf",
            setup.locations.directory().display()
        ))]
    );
    assert_eq!(include.file.as_deref(), Some(setup.config().as_path()));
    // Nothing generated is in effect, so nothing conflicts with it.
    none(&diagnosis, Code::NoConflicts);
    none(&diagnosis, Code::ConfigWins);
    // The file is still missing, and fixing would write it once the line is there.
    assert_eq!(
        one(&diagnosis, Code::FileMissing).fix,
        Some(Fix::Regenerate)
    );

    let setup = Setup::new(
        GAPS,
        "include {dir}/config/sway/sway-things/10-input.conf\n",
    );
    let diagnosis = setup.diagnose();
    assert_eq!(
        one(&diagnosis, Code::IncludePartial).severity,
        Severity::Problem
    );
    let setup = Setup::new(GAPS, "include $(pwd)/*.conf\n");
    let diagnosis = setup.diagnose();
    one(&diagnosis, Code::IncludeUnknown);
    let unresolved = one(&diagnosis, Code::ConfigDiagnostic);
    assert_eq!(unresolved.severity, Severity::Warning);
    assert_eq!(unresolved.line, Some(1));
    assert!(
        unresolved
            .message
            .english()
            .contains(":1: include $(pwd)/*.conf can't be followed: "),
        "{}",
        unresolved.message.english()
    );
}

#[test]
fn lines_after_the_include_and_conflicts_are_listed() {
    let setup = Setup::new(
        GAPS,
        &format!("gaps inner 2\n{INCLUDE}gaps inner 4\nfocus_follows_mouse no\n"),
    );
    setup.fix(false).unwrap();
    let diagnosis = setup.diagnose();
    // Warnings only: the settings still work where the user's lines don't touch them.
    assert_eq!(diagnosis.severity(), Severity::Warning, "{diagnosis:#?}");
    let config = setup.config().display().to_string();
    let after = one(&diagnosis, Code::IncludeNotLast);
    assert!(after.message.english().contains(" 2 of your config lines "));
    assert_eq!(
        after.details.iter().map(Text::english).collect::<Vec<_>>(),
        [
            format!("{config}:3: gaps inner 4"),
            format!("{config}:4: focus_follows_mouse no")
        ]
    );
    assert_eq!(after.line, Some(2));
    assert!(
        matches!(after.snippets.as_slice(), [Snippet::Line(line)] if line.starts_with("include "))
    );

    let wins = one(&diagnosis, Code::ConfigWins);
    assert_eq!(wins.severity, Severity::Warning);
    assert_eq!(wins.key, Some("windows.gaps.inner"));
    assert_eq!(
        (wins.file.as_deref(), wins.line),
        (Some(setup.config().as_path()), Some(3))
    );
    assert_eq!(
        wins.message.english(),
        format!(
            "windows.gaps.inner: your config wins: {config}:3 comes after the generated file \
             (gaps inner 4)."
        )
    );
    let dead = one(&diagnosis, Code::ConfigLineDead);
    assert_eq!(dead.severity, Severity::Ok);
    assert_eq!(dead.line, Some(1));
    none(&diagnosis, Code::NoConflicts);
}

#[test]
fn a_line_for_one_device_that_comes_back_at_login_is_a_warning() {
    let setup = Setup::new(
        "[input.touchpad]\ntap = true\n",
        &format!("input 1:2:Touchpad tap disabled\n{INCLUDE}"),
    );
    let back = one(&setup.diagnose(), Code::ConfigBackAtLogin).clone();
    assert_eq!(back.severity, Severity::Warning);
    assert_eq!(back.key, Some("input.touchpad.tap"));
    assert_eq!(back.line, Some(1));
    assert!(back.message.english().contains("1:2:Touchpad"));
}

#[test]
fn many_lines_after_the_include_are_cut_short() {
    let lines: String = (1..=12).fold(String::new(), |lines, gap| {
        lines + &format!("gaps outer {gap}\n")
    });
    let setup = Setup::new(GAPS, &format!("{INCLUDE}{lines}"));
    let diagnosis = setup.diagnose();
    let after = one(&diagnosis, Code::IncludeNotLast);
    assert_eq!(after.details.len(), 11);
    assert_eq!(after.details[10].english(), "… and 2 more");
}

#[test]
fn per_device_conflicts_name_the_device() {
    let setup = Setup::new(
        &format!("version = 1\n\n[device.\"{TOUCHPAD}\".input.touchpad]\ntap = true\n"),
        &format!("{INCLUDE}input \"{TOUCHPAD}\" tap disabled\n"),
    );
    let diagnosis = setup.diagnose();
    let wins = one(&diagnosis, Code::ConfigWins);
    assert_eq!(wins.device.as_deref(), Some(TOUCHPAD));
    assert!(
        wins.message.english().starts_with(&format!(
            "input.touchpad.tap (device {TOUCHPAD}): your config wins: "
        )),
        "{}",
        wins.message.english()
    );
}

#[test]
fn a_line_naming_a_display_by_its_connector_competes_with_its_identifier() {
    let setup = Setup::new(
        "version = 1\n\n[display.\"A B C\".output]\nscale = 1.5\n",
        &format!("{INCLUDE}output DP-4 scale 2\n"),
    );
    let json = r#"[{"name": "DP-4", "active": true, "primary": false, "make": "A",
        "model": "B", "serial": "C", "modes": []}]"#;
    let outputs = crate::sway_outputs::Outputs::new(&serde_json::from_str::<Vec<_>>(json).unwrap());
    let checkup = Checkup {
        outputs: Some(outputs),
        ..setup.checkup()
    };
    let diagnosis = block_on(checkup.diagnose());
    let wins = one(&diagnosis, Code::ConfigWins);
    assert_eq!(wins.device.as_deref(), Some("A B C"));
    // Without the session's outputs, the line can't be told to be about that display.
    none(&setup.diagnose(), Code::ConfigWins);
}

#[test]
fn the_program_the_hooks_run_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let hooks = |path: &std::path::Path, this: &std::path::Path| {
        let mut findings = Vec::new();
        super::Checkup::<Validator>::hook_program(
            HookProgram::find(Some(path.as_os_str())).as_ref(),
            Some(this),
            &mut findings,
        );
        findings
    };
    let bin = dir.path().join("bin");
    let build = dir.path().join("build");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let this = build.join("sway-things");
    // Not in `$PATH`: sway and kanshi can't run the hooks at all.
    let missing = hooks(&bin, &this);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].severity, Severity::Problem);
    // Another build in `$PATH` than the one running.
    for file in [bin.join("sway-things"), this.clone()] {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let other = hooks(&bin, &this);
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].severity, Severity::Warning);
    // The one running is the one in `$PATH`; the app is another program and isn't compared.
    assert_eq!(hooks(&build, &this).len(), 0);
    assert_eq!(hooks(&bin, &build.join("sway-things-gui")).len(), 0);
}

#[test]
fn another_version_that_runs_the_hooks_is_named_also_in_the_app() {
    let installed = |version: &str| HookProgram {
        path: "/usr/bin/sway-things".into(),
        version: Some(version.to_owned()),
    };
    let app = std::path::Path::new("/opt/bin/sway-things-gui");
    let hooks = |found: &HookProgram| {
        let mut findings = Vec::new();
        super::Checkup::<Validator>::hook_program(Some(found), Some(app), &mut findings);
        findings
    };
    let old = hooks(&installed("0.1.0"));
    assert_eq!(old.len(), 1);
    assert_eq!(old[0].severity, Severity::Warning);
    let message = old[0].message.english();
    assert!(
        message.contains("version 0.1.0 of sway-things (/usr/bin/sway-things)")
            && message.contains(env!("CARGO_PKG_VERSION")),
        "{message}"
    );
    assert_eq!(hooks(&installed(env!("CARGO_PKG_VERSION"))).len(), 0);
}

#[test]
fn problems_of_the_settings_files_are_reported() {
    let setup = Setup::new("version = 1\n[windows.gaps\n", INCLUDE);
    let diagnosis = setup.diagnose();
    let unusable = one(&diagnosis, Code::SettingsUnusable);
    assert_eq!(unusable.severity, Severity::Problem);
    assert!(
        unusable.message.english().contains("not valid TOML"),
        "{}",
        unusable.message.english()
    );
    none(&diagnosis, Code::SettingsLoaded);

    let setup = Setup::new(
        "version = 1\n\n[windows.gaps]\ninner = \"wide\"\nwide = 3\n",
        INCLUDE,
    );
    let diagnosis = setup.diagnose();
    let entries = with(&diagnosis, Code::SettingsEntry);
    assert_eq!(entries.len(), 2, "{diagnosis:#?}");
    assert!(
        entries
            .iter()
            .all(|entry| entry.severity == Severity::Warning)
    );
    assert!(
        entries[0]
            .file
            .as_deref()
            .unwrap()
            .ends_with("settings.toml")
    );
    assert_eq!(diagnosis.severity(), Severity::Warning);
}

#[test]
fn files_that_are_missing_or_out_of_date_are_fixed() {
    let setup = Setup::new(GAPS, INCLUDE);
    let diagnosis = setup.diagnose();
    let missing = one(&diagnosis, Code::FileMissing);
    assert_eq!(missing.severity, Severity::Problem);
    assert_eq!(missing.fix, Some(Fix::Regenerate));
    assert_eq!(
        missing.file.as_deref(),
        Some(setup.path(ConfigFile::Appearance).as_path())
    );
    assert!(diagnosis.can_fix(false));

    let report = setup.fix(false).unwrap();
    assert!(report.contains(&(ConfigFile::Appearance, Outcome::Written)));
    assert!(report.contains(&(ConfigFile::Input, Outcome::NotCreated)));
    assert_eq!(setup.diagnose().severity(), Severity::Ok);

    // Changed in the settings file while Sway Things didn't run.
    fs::write(
        setup.dir.path().join("config/sway-things/settings.toml"),
        "version = 1\n\n[windows.gaps]\ninner = 9\n",
    )
    .unwrap();
    let setup = Setup {
        state: State::load(Registry::builtin(), setup.state.paths().clone()),
        ..setup
    };
    let diagnosis = setup.diagnose();
    let stale = one(&diagnosis, Code::FileOutOfDate);
    assert_eq!(stale.fix, Some(Fix::Regenerate));
    assert!(
        stale
            .message
            .english()
            .ends_with("from the stored settings for sway 1.10.1."),
        "{}",
        stale.message.english()
    );
    setup.fix(false).unwrap();
    assert!(
        fs::read_to_string(setup.path(ConfigFile::Appearance))
            .unwrap()
            .ends_with("\ngaps inner 9\n")
    );
    assert_eq!(setup.diagnose().severity(), Severity::Ok);
}

#[test]
fn switching_from_swayfx_to_sway_is_detected_and_fixed() {
    let mut setup = Setup::new(EFFECTS, INCLUDE);
    setup.found = Found::Session(SWAYFX_0_5);
    setup.fix(false).unwrap();
    let effects = setup.path(ConfigFile::Effects);
    assert!(
        fs::read_to_string(&effects)
            .unwrap()
            .ends_with("\ncorner_radius 8\n")
    );
    assert_eq!(setup.diagnose().severity(), Severity::Ok);

    // sway is back: the file still holds the SwayFX directive, which sway rejects.
    setup.found = Found::NoSession {
        reason: Text::data("SWAYSOCK isn't set"),
        installed: Installed::Version(SWAY_1_10),
    };
    setup.validator.errors = vec![ConfigError {
        line: 3,
        message: "Unknown/invalid command 'corner_radius'".to_owned(),
    }];
    let diagnosis = setup.diagnose();
    assert_eq!(
        one(&diagnosis, Code::NoSession).message.english(),
        "No sway session runs (SWAYSOCK isn't set). The installed compositor is sway 1.10.1."
    );
    assert_eq!(
        one(&diagnosis, Code::FileOutOfDate).fix,
        Some(Fix::Regenerate)
    );
    let invalid = one(&diagnosis, Code::FileInvalid);
    assert_eq!(invalid.severity, Severity::Problem);
    assert_eq!(invalid.fix, Some(Fix::Regenerate));
    // The file isn't what would be generated now, so its lines can't be traced to settings.
    assert_eq!(
        invalid
            .details
            .iter()
            .map(Text::english)
            .collect::<Vec<_>>(),
        ["line 3: Unknown/invalid command 'corner_radius'"]
    );
    let skipped = one(&diagnosis, Code::SettingSkipped);
    assert_eq!(skipped.key, Some("effects.corner_radius"));
    assert_eq!(
        skipped.message.english(),
        "effects.corner_radius has no effect: requires SwayFX 0.5 or newer."
    );

    setup.validator.errors.clear();
    let report = setup.fix(false).unwrap();
    assert!(report.contains(&(ConfigFile::Effects, Outcome::Written)));
    assert_eq!(
        fs::read_to_string(&effects).unwrap(),
        format!("{HEADER}# effects.corner_radius: requires SwayFX 0.5 or newer\n")
    );
    let diagnosis = setup.diagnose();
    assert_eq!(diagnosis.severity(), Severity::Warning, "{diagnosis:#?}");
    one(&diagnosis, Code::FileCurrent);
}

#[test]
fn a_rejected_file_names_the_settings_behind_its_lines() {
    let mut setup = Setup::new(GAPS, INCLUDE);
    setup.fix(false).unwrap();
    setup.validator.errors = vec![ConfigError {
        line: 3,
        message: "no".to_owned(),
    }];
    let diagnosis = setup.diagnose();
    let invalid = one(&diagnosis, Code::FileInvalid);
    assert_eq!(
        invalid
            .details
            .iter()
            .map(Text::english)
            .collect::<Vec<_>>(),
        ["line 3: no (from windows.gaps.inner)"]
    );
    assert_eq!(invalid.fix, None);
    assert!(
        invalid
            .hint
            .as_ref()
            .map(Text::english)
            .unwrap()
            .contains("report this as a bug")
    );
}

#[test]
fn files_changed_outside_are_only_overwritten_when_asked() {
    let setup = Setup::new(GAPS, INCLUDE);
    setup.fix(false).unwrap();
    let appearance = setup.path(ConfigFile::Appearance);
    fs::write(&appearance, format!("{HEADER}gaps inner 1\n")).unwrap();
    let diagnosis = setup.diagnose();
    let edited = one(&diagnosis, Code::FileEdited);
    assert_eq!(edited.fix, Some(Fix::Overwrite));
    assert!(!diagnosis.can_fix(false));
    assert!(diagnosis.can_fix(true));

    let report = setup.fix(false).unwrap();
    assert!(report.contains(&(
        ConfigFile::Appearance,
        Outcome::EditedOutside { waits: false }
    )));
    assert!(
        fs::read_to_string(&appearance)
            .unwrap()
            .ends_with("gaps inner 1\n")
    );
    let report = setup.fix(true).unwrap();
    assert!(report.contains(&(ConfigFile::Appearance, Outcome::Written)));
    assert_eq!(setup.diagnose().severity(), Severity::Ok);
}

#[test]
fn files_sway_things_didnt_make_are_never_touched() {
    let setup = Setup::new(GAPS, INCLUDE);
    let behavior = setup.path(ConfigFile::Behavior);
    fs::create_dir_all(behavior.parent().unwrap()).unwrap();
    fs::write(&behavior, "focus_follows_mouse no\n").unwrap();
    let diagnosis = setup.diagnose();
    let foreign = one(&diagnosis, Code::FileForeign);
    assert_eq!(foreign.severity, Severity::Problem);
    assert_eq!(foreign.fix, None);
    // Not ours, so not validated either.
    assert!(!setup.validator.asked.borrow().contains(&behavior));

    let report = setup.fix(true).unwrap();
    assert!(report.contains(&(ConfigFile::Behavior, Outcome::Foreign)));
    assert_eq!(
        fs::read_to_string(&behavior).unwrap(),
        "focus_follows_mouse no\n"
    );
}

#[test]
fn without_sway_validation_is_skipped_not_failed() {
    let mut setup = Setup::new(GAPS, INCLUDE);
    setup.fix(false).unwrap();
    setup.found = Found::NoSession {
        reason: Text::data("SWAYSOCK isn't set"),
        installed: Installed::Missing(Text::data("No such file or directory (os error 2)")),
    };
    setup.validator.asked.borrow_mut().clear();
    let diagnosis = setup.diagnose();
    let missing = one(&diagnosis, Code::SwayMissing);
    assert_eq!(missing.severity, Severity::Problem);
    let skipped = one(&diagnosis, Code::ValidationSkipped);
    assert_eq!(skipped.severity, Severity::Warning);
    none(&diagnosis, Code::FileInvalid);
    assert_eq!(*setup.validator.asked.borrow(), [] as [PathBuf; 0]);
    // Without a compositor, a file of ours can't be compared.
    assert_eq!(
        one(&diagnosis, Code::FileUnchecked).severity,
        Severity::Warning
    );
    assert!(matches!(setup.fix(false), Err(FixError::NoCompositor)));

    // In a session sway is tried, and a failure to run it is a skip as well.
    setup.found = Found::Session(SWAY_1_10);
    setup.validator.broken = true;
    let diagnosis = setup.diagnose();
    let skipped = one(&diagnosis, Code::ValidationSkipped);
    assert!(
        skipped.message.english().contains(": no sway here"),
        "{}",
        skipped.message.english()
    );
    assert_eq!(diagnosis.severity(), Severity::Warning);
}

#[test]
fn compositors_sway_things_cant_use_are_problems() {
    let mut setup = Setup::new(GAPS, INCLUDE);
    setup.found = Found::Unusable {
        error: Text::data("sway 1.9 is not supported: Sway Things requires sway 1.10 or newer"),
        installed: Installed::Unknown,
    };
    let diagnosis = setup.diagnose();
    assert_eq!(
        one(&diagnosis, Code::SessionUnusable).severity,
        Severity::Problem
    );
    assert_eq!(one(&diagnosis, Code::FileMissing).fix, None);

    setup.found = Found::NoSession {
        reason: Text::data("SWAYSOCK isn't set"),
        installed: Installed::Unknown,
    };
    let diagnosis = setup.diagnose();
    assert_eq!(
        one(&diagnosis, Code::VersionUnknown).severity,
        Severity::Warning
    );

    let old = Compositor::Sway {
        version: SwayVersion::new(1, 9, 0),
    };
    setup.found = Found::NoSession {
        reason: Text::data("SWAYSOCK isn't set"),
        installed: Installed::Version(old),
    };
    let diagnosis = setup.diagnose();
    one(&diagnosis, Code::NoSession);
    assert_eq!(
        one(&diagnosis, Code::InstalledUnsupported)
            .message
            .english(),
        "The installed sway 1.9 is not supported: Sway Things requires sway 1.10 or newer."
    );
}

#[test]
fn no_config_and_unreadable_files_are_problems() {
    let mut setup = Setup::new(GAPS, INCLUDE);
    setup.status = IncludeStatus::detect(None, &Disk, &setup.locations);
    let diagnosis = setup.diagnose();
    one(&diagnosis, Code::NoConfig);
    one(&diagnosis, Code::IncludeMissing);

    let main = setup.dir.path().join("config/sway/gone");
    setup.status = IncludeStatus::detect(Some(&main), &Disk, &setup.locations);
    let diagnosis = setup.diagnose();
    let unreadable = one(&diagnosis, Code::ConfigDiagnostic);
    assert_eq!(unreadable.severity, Severity::Problem);

    // A directory in the place of the config isn't read.
    let main = setup.dir.path().join("config/sway");
    setup.status = IncludeStatus::detect(Some(&main), &Disk, &setup.locations);
    let diagnosis = setup.diagnose();
    let not_a_file = one(&diagnosis, Code::ConfigDiagnostic);
    assert_eq!(not_a_file.severity, Severity::Problem);
    assert!(
        not_a_file
            .message
            .english()
            .ends_with("/config/sway: isn't a regular file, so it wasn't read."),
        "{}",
        not_a_file.message.english()
    );
    assert!(not_a_file.hint.is_some());

    // A directory in the place of a generated file.
    fs::create_dir_all(setup.path(ConfigFile::Input)).unwrap();
    let diagnosis = setup.diagnose();
    one(&diagnosis, Code::FileUnreadable);
}

#[test]
fn a_swaybg_command_that_draws_no_wallpaper_is_a_problem() {
    const WALLPAPER: &str = "version = 1\n\n[wallpaper]\ncolor = \"#285577\"\n";
    let config = setup_config("swaybg_command -");
    let setup = Setup::new(WALLPAPER, &config);
    let diagnosis = setup.diagnose();
    let found = one(&diagnosis, Code::SwaybgCommand);
    assert_eq!(found.severity, Severity::Problem);
    assert_eq!(
        (found.file.as_deref(), found.line),
        (Some(setup.config().as_path()), Some(2))
    );
    assert!(
        found
            .message
            .english()
            .starts_with("Your config sets swaybg_command - ("),
        "{}",
        found.message.english()
    );

    // A program that isn't in $PATH, for a checkup that looks at the machine.
    let setup = Setup::new(WALLPAPER, &setup_config("swaybg_command no-such-swaybg"));
    let dir = setup.dir.path().as_os_str().to_owned();
    let checkup = Checkup {
        path: Some(dir),
        ..setup.checkup()
    };
    let diagnosis = block_on(checkup.diagnose());
    assert!(
        one(&diagnosis, Code::SwaybgCommand)
            .message
            .english()
            .contains("swaybg_command no-such-swaybg (")
    );

    // Nothing without a stored wallpaper, and nothing for a later line that names swaybg.
    let setup = Setup::new(GAPS, &setup_config("swaybg_command -"));
    none(&setup.diagnose(), Code::SwaybgCommand);
    let setup = Setup::new(
        WALLPAPER,
        &setup_config("swaybg_command -\nswaybg_command /usr/bin/env"),
    );
    none(&setup.diagnose(), Code::SwaybgCommand);
}

/// A sway config with `lines` after the include line.
fn setup_config(lines: &str) -> String {
    format!("{INCLUDE}{lines}\n")
}

#[test]
fn ids_are_stable() {
    assert_eq!(Code::FileOutOfDate.id(), "file_out_of_date");
    assert_eq!(Code::ConfigWins.section().id(), "conflicts");
    assert_eq!(Severity::Problem.id(), "problem");
    assert_eq!(Fix::Overwrite.id(), "overwrite");
    assert!(Severity::Ok < Severity::Warning && Severity::Warning < Severity::Problem);
}

/// A GSettings store without the schema.
#[derive(Debug)]
struct NoSchema;

impl GSettingsStore for NoSchema {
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
fn a_stored_value_gsettings_cant_take_is_reported() {
    let setup = Setup::new(
        "version = 1\n\n[cursor]\ntheme = \"Bibata\"\n\n[windows.gaps]\ninner = 8\n",
        INCLUDE,
    );
    none(&setup.diagnose(), Code::SettingNotCopied);
    let checkup = Checkup {
        gsettings: &NoSchema,
        ..setup.checkup()
    };
    let diagnosis = block_on(checkup.diagnose());
    let finding = one(&diagnosis, Code::SettingNotCopied);
    assert_eq!(finding.severity, Severity::Warning);
    assert_eq!(
        finding.message.english(),
        "cursor.theme: GTK apps keep their own setting, because the GSettings schema \
         org.gnome.desktop.interface isn't installed."
    );
    assert!(
        finding
            .hint
            .as_ref()
            .is_some_and(|hint| hint.english().contains("gsettings-desktop-schemas"))
    );
}

#[test]
fn what_the_copies_of_the_users_kanshi_profiles_cant_cover_is_reported() {
    let setup = Setup::new(
        "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\n",
        INCLUDE,
    );
    let kanshi = setup.dir.path().join("config/kanshi");
    fs::create_dir_all(&kanshi).unwrap();
    let files = crate::outputs::kanshi::KanshiFiles::in_dir(&kanshi);
    fs::write(
        &files.config,
        format!(
            "include {}\nprofile Desk {{\n    output eDP-1 disable\n    exec swaymsg workspace 1 \
             output eDP-1\n    exec ~/bin/arrange-workspaces\n    exec notify-send docked\n}}\n\
             include ~/.config/kanshi/more\n",
            files.ours.display()
        ),
    )
    .unwrap();
    let checkup = |displays| {
        let mut checkup = setup.checkup();
        checkup.displays = displays;
        checkup.kanshi = Some(crate::outputs::kanshi::KanshiFiles::in_dir(&kanshi));
        block_on(checkup.diagnose())
    };
    let diagnosis = checkup(crate::sway_outputs::Displays::Kanshi { start: false });
    let found = with(&diagnosis, Code::KanshiProfileCopy);
    assert_eq!(found.len(), 2, "{diagnosis:#?}");
    assert!(
        found
            .iter()
            .all(|finding| finding.severity == Severity::Warning)
    );
    // The script may place workspaces; swaymsg is left out of the copy, notify-send is harmless.
    let script = found[0].message.english();
    assert!(
        script.contains("Desk") && script.contains("exec ~/bin/arrange-workspaces"),
        "{script}"
    );
    let include = found[1].message.english();
    assert!(
        include.contains("include ~/.config/kanshi/more"),
        "{include}"
    );
    // Without kanshi setting up the displays, nothing is copied, so nothing is reported.
    none(
        &checkup(crate::sway_outputs::Displays::Sway),
        Code::KanshiProfileCopy,
    );
}

#[test]
fn the_default_apps_and_the_autostart_runner_are_checked() {
    use super::apps::AppsCheck;
    use crate::apps::autostart::Systemd;
    use crate::paths::Dirs;

    let setup = Setup::new(
        "version = 1\n\n[apps.default]\nbrowser = \"firefox.desktop\"\n",
        &format!("{INCLUDE}exec dex -a\n"),
    );
    let root = setup.dir.path();
    let autostart = root.join("etc/xdg/autostart");
    fs::create_dir_all(&autostart).unwrap();
    fs::write(
        autostart.join("sh.desktop"),
        "[Desktop Entry]\nType=Application\nName=Shell\nExec=sh -c true\n",
    )
    .unwrap();
    let dirs = |desktops: &[&str]| Dirs {
        config_home: root.join("config"),
        config_dirs: vec![root.join("etc/xdg")],
        data_home: root.join("share"),
        data_dirs: Vec::new(),
        desktops: desktops.iter().map(|name| (*name).to_owned()).collect(),
        path: Some("/bin:/usr/bin".into()),
        languages: Vec::new(),
    };
    let diagnose = |check: &AppsCheck, setup: &Setup| {
        block_on(
            Checkup {
                apps: Some(check.clone()),
                scanners: None,
                environment: None,
                lid_docked: None,
                ..setup.checkup()
            }
            .diagnose(),
        )
    };
    let check = AppsCheck {
        dirs: dirs(&["GNOME"]),
        systemd: Systemd::default(),
    };
    let diagnosis = diagnose(&check, &setup);
    let desktop = one(&diagnosis, Code::DesktopNotSway);
    assert_eq!(desktop.severity, Severity::Warning);
    assert_eq!(desktop.section(), Section::Apps);
    let runner = one(&diagnosis, Code::AutostartRunner);
    assert!(
        runner
            .message
            .english()
            .starts_with("Your config starts the XDG autostart entries at ")
    );
    assert!(
        runner
            .details
            .iter()
            .any(|line| line.english().starts_with("XDG autostart: Shell"))
    );

    // Without the user's line and with systemd's target there, systemd is offered.
    let without = Setup::new("version = 1\n", INCLUDE);
    let check = AppsCheck {
        dirs: dirs(&["sway"]),
        systemd: Systemd {
            available: true,
            active: false,
            ours_active: false,
        },
    };
    let diagnosis = diagnose(&check, &without);
    none(&diagnosis, Code::DesktopSway);
    let missing = one(&diagnosis, Code::AutostartNoRunner);
    assert_eq!(
        missing.snippets,
        [Snippet::Command(
            "sway-things set autostart.runner systemd".to_owned()
        )]
    );
    // Both the session and Sway Things' dex: twice.
    let twice = Setup::new("version = 1\n\n[autostart]\nrunner = \"dex\"\n", INCLUDE);
    let check = AppsCheck {
        dirs: dirs(&["sway"]),
        systemd: Systemd {
            available: true,
            active: true,
            ours_active: false,
        },
    };
    one(&diagnose(&check, &twice), Code::AutostartTwice);
}

/// What a checkup of `setup` sees of the notification daemon: `server` runs (`None`: none),
/// mako is installed, nothing is activatable, and its files are below the setup's directory.
fn daemon_look(setup: &Setup, server: Option<crate::notifications::Daemon>) -> super::DaemonLook {
    use crate::notifications::{Daemon, Server, files::Files};
    let files = Files::new(
        Some(setup.dir.path().to_owned()),
        &setup.dir.path().join("config"),
    );
    let server = server.map(|daemon| Server {
        daemon,
        name: daemon.program().to_owned(),
        version: "1.0".to_owned(),
        owner: zbus::names::OwnedUniqueName::try_from(":1.7").unwrap(),
        pid: None,
    });
    super::DaemonLook {
        files,
        server,
        installed: vec![Daemon::Mako],
        activatable: Vec::new(),
        running_config: None,
        swaync_unit: false,
        silent: None,
    }
}

fn diagnose_with(setup: &Setup, look: super::DaemonLook) -> Diagnosis {
    let mut checkup = setup.checkup();
    checkup.notifications = Some(look);
    block_on(checkup.diagnose())
}

fn with_daemon(setup: &Setup, server: Option<crate::notifications::Daemon>) -> Diagnosis {
    diagnose_with(setup, daemon_look(setup, server))
}

const MAKO_CHOSEN: &str = "version = 1\n\n[notifications]\nstart = \"mako\"\n";

#[test]
fn a_missing_notification_daemon_is_reported() {
    let setup = Setup::new("", INCLUDE);
    let diagnosis = with_daemon(&setup, None);
    assert_eq!(
        one(&diagnosis, Code::NoNotificationDaemon).severity,
        Severity::Warning
    );
    // One the config starts is on its way.
    let setup = Setup::new("", &format!("exec mako\n{INCLUDE}"));
    let diagnosis = with_daemon(&setup, None);
    none(&diagnosis, Code::NoNotificationDaemon);
    // Stopping or restarting one starts none.
    let setup = Setup::new("", &format!("exec pkill mako\n{INCLUDE}"));
    let diagnosis = with_daemon(&setup, None);
    one(&diagnosis, Code::NoNotificationDaemon);
    // One the bus starts with the first notification is fine.
    let mut look = daemon_look(&setup, None);
    look.activatable = vec![crate::notifications::Daemon::Mako];
    let diagnosis = diagnose_with(&setup, look);
    none(&diagnosis, Code::NoNotificationDaemon);
    assert!(
        one(&diagnosis, Code::NotificationDaemon)
            .message
            .english()
            .contains("The bus starts mako")
    );
}

#[test]
fn two_notification_daemons_started_are_reported_with_their_lines() {
    let setup = Setup::new(MAKO_CHOSEN, &format!("exec swaync\n{INCLUDE}"));
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Swaync));
    let two = one(&diagnosis, Code::TwoNotificationDaemons);
    assert!(
        two.message
            .english()
            .contains("mako, SwayNotificationCenter")
    );
    assert_eq!(two.details.len(), 1);
    let running = one(&diagnosis, Code::NotificationDaemon);
    assert!(
        running.message.english().contains("started by"),
        "{running:?}"
    );
    // Ending one and starting it again is one.
    let setup = Setup::new(
        "",
        &format!("exec_always killall swaync; swaync\n{INCLUDE}"),
    );
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Swaync));
    none(&diagnosis, Code::TwoNotificationDaemons);
}

#[test]
fn mako_without_the_include_is_reported_with_the_line() {
    // Not about mako as long as it isn't chosen and nothing is set for it.
    let setup = Setup::new("", INCLUDE);
    let mako = setup.dir.path().join("config/mako/config");
    fs::create_dir_all(mako.parent().unwrap()).unwrap();
    fs::write(&mako, "font=x\n[urgency=low]\ninvisible=1\n").unwrap();
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Mako));
    none(&diagnosis, Code::MakoIncludeMissing);
    let setup = Setup::new(MAKO_CHOSEN, INCLUDE);
    let mako = setup.dir.path().join("config/mako/config");
    fs::create_dir_all(mako.parent().unwrap()).unwrap();
    fs::write(&mako, "font=x\n[urgency=low]\ninvisible=1\n").unwrap();
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Mako));
    let missing = one(&diagnosis, Code::MakoIncludeMissing);
    assert!(missing.message.english().contains("Do Not Disturb"));
    assert_eq!(
        missing.snippets,
        [
            Snippet::Line("include=~/config/mako/sway-things".to_owned()),
            Snippet::Command("makoctl reload".to_owned()),
        ]
    );
    fs::write(&mako, "include = ~/config/mako/sway-things\n").unwrap();
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Mako));
    assert!(
        one(&diagnosis, Code::MakoIncludeMissing)
            .message
            .english()
            .contains("refuses")
    );
    fs::write(
        &mako,
        "font=x\ninclude=~/config/mako/sway-things\n[urgency=low]\n",
    )
    .unwrap();
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Mako));
    none(&diagnosis, Code::MakoIncludeMissing);
    // A mako started with `-c` reads that config, which includes ours.
    fs::write(&mako, "font=x\n").unwrap();
    let given = setup.dir.path().join("given.conf");
    fs::write(&given, "include=~/config/mako/sway-things\n").unwrap();
    let mut look = daemon_look(&setup, Some(crate::notifications::Daemon::Mako));
    look.running_config = Some(given);
    let diagnosis = diagnose_with(&setup, look);
    none(&diagnosis, Code::MakoIncludeMissing);
}

#[test]
fn a_notification_daemon_that_hangs_is_told() {
    let setup = Setup::new("version = 1\n", INCLUDE);
    let mut look = daemon_look(&setup, None);
    look.silent = Some(crate::i18n::Text::data("no answer"));
    let diagnosis = diagnose_with(&setup, look);
    let finding = one(&diagnosis, Code::NotificationDaemon);
    assert_eq!(finding.severity, Severity::Warning);
    none(&diagnosis, Code::NoNotificationDaemon);
}

#[test]
fn swaync_without_our_files_is_reported_while_something_is_set_for_it() {
    let setup = Setup::new(
        "version = 1\n\n[notifications.swaync]\ntimeout = 3\n",
        &format!("exec swaync\n{INCLUDE}"),
    );
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Swaync));
    let finding = one(&diagnosis, Code::SwayncNotHandedOver);
    let place = format!("{}:1 starts swaync.", setup.config().display());
    let hint = finding.hint.as_ref().unwrap().english();
    assert!(hint.starts_with(&place), "{hint}");
    let [Snippet::Line(line), Snippet::Command(restart)] = finding.snippets.as_slice() else {
        panic!("{:?}", finding.snippets);
    };
    assert!(
        line.starts_with("exec swaync -c ~/config/sway-things/swaync/config.json"),
        "{line}"
    );
    assert!(restart.starts_with("pkill -x swaync; "), "{restart}");
    // With its unit there, the drop-in comes first.
    let mut look = daemon_look(&setup, Some(crate::notifications::Daemon::Swaync));
    look.swaync_unit = true;
    let diagnosis = diagnose_with(&setup, look);
    let kinds: Vec<&str> = one(&diagnosis, Code::SwayncNotHandedOver)
        .snippets
        .iter()
        .map(Snippet::id)
        .collect();
    assert_eq!(kinds, ["line", "command", "line", "command"]);
    // Running with ours, as its command line says, it is fine.
    let mut look = daemon_look(&setup, Some(crate::notifications::Daemon::Swaync));
    look.running_config = Some(look.files.swaync_config.clone());
    let diagnosis = diagnose_with(&setup, look);
    none(&diagnosis, Code::SwayncNotHandedOver);
    // Choosing it to start alone sets nothing for it.
    let setup = Setup::new(
        "version = 1\n\n[notifications]\nstart = \"swaync\"\n",
        &format!("exec swaync\n{INCLUDE}"),
    );
    let diagnosis = with_daemon(&setup, Some(crate::notifications::Daemon::Swaync));
    none(&diagnosis, Code::SwayncNotHandedOver);
}

#[test]
fn a_swaync_config_of_the_user_s_left_out_is_reported() {
    let setup = Setup::new(
        "version = 1\n\n[notifications]\nstart = \"swaync\"\n",
        INCLUDE,
    );
    let mut look = daemon_look(&setup, Some(crate::notifications::Daemon::Swaync));
    look.running_config = Some(look.files.swaync_config.clone());
    let user = look.files.swaync_user_config.clone();
    fs::create_dir_all(user.parent().unwrap()).unwrap();
    fs::write(&user, "{}").unwrap();
    let diagnosis = diagnose_with(&setup, look.clone());
    assert_eq!(
        one(&diagnosis, Code::SwayncOwnConfigUnused).snippets,
        [Snippet::Command(
            "sway-things notifications import-swaync".to_owned()
        )]
    );
    let setup = Setup::new(
        "version = 1\n\n[notifications]\nstart = \"swaync\"\n\n[notifications.swaync]\nother = \"{}\"\n",
        INCLUDE,
    );
    let diagnosis = diagnose_with(&setup, look);
    none(&diagnosis, Code::SwayncOwnConfigUnused);
}

#[test]
fn a_file_of_waybars_that_cant_be_written_fails_the_fix_after_the_generated_files() {
    let setup = Setup::new("version = 1\n\n[bar]\nbackend = \"waybar\"\n", INCLUDE);
    // The user's own waybar config, where Sway Things would write its own.
    let config = setup
        .dir
        .path()
        .join("config/sway-things/waybar/config.jsonc");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "{}\n").unwrap();
    let fixed = setup.fix(false);
    let expected = crate::bar::BarError::Foreign(config.clone()).text();
    assert!(
        matches!(&fixed, Err(FixError::Bar(why)) if *why == expected),
        "{fixed:?}"
    );
    // The generated files were written all the same, and the user's file is left alone.
    assert!(setup.path(ConfigFile::Bar).exists());
    assert_eq!(fs::read_to_string(&config).unwrap(), "{}\n");
}

#[test]
fn swaybar_as_the_bar_is_reported_as_the_running_bar() {
    let setup = Setup::new("version = 1\n\n[bar]\nbackend = \"swaybar\"\n", INCLUDE);
    let diagnosis = block_on(setup.checkup().diagnose());
    assert_eq!(one(&diagnosis, Code::BarRunning).severity, Severity::Ok);
    none(&diagnosis, Code::BarUnitDropIn);
}

#[test]
fn the_lids_switch_is_checked_against_the_users_binding_and_logind() {
    let lid = "version = 1\n\n[lid]\npanel_off = true\n";
    let setup = Setup::new(
        lid,
        &format!("bindswitch lid:on output eDP-1 disable\n{INCLUDE}"),
    );
    let mut checkup = setup.checkup();
    checkup.lid_docked = Some(crate::power::logind::Action::Suspend);
    let diagnosis = block_on(checkup.diagnose());
    let twice = one(&diagnosis, Code::LidBoundTwice);
    assert_eq!(twice.severity, Severity::Warning);
    let docked = one(&diagnosis, Code::LidDocked);
    assert!(docked.message.english().ends_with("Suspend."), "{docked:?}");

    // Nothing while logind does nothing then, or while the switch is off.
    let setup = Setup::new(lid, INCLUDE);
    let mut checkup = setup.checkup();
    checkup.lid_docked = Some(crate::power::logind::Action::Ignore);
    let diagnosis = block_on(checkup.diagnose());
    none(&diagnosis, Code::LidBoundTwice);
    none(&diagnosis, Code::LidDocked);
    let setup = Setup::new("version = 1\n", INCLUDE);
    let mut checkup = setup.checkup();
    checkup.lid_docked = Some(crate::power::logind::Action::Suspend);
    none(&block_on(checkup.diagnose()), Code::LidDocked);
}

/// The findings about missing programs for `shared` and `config` with an empty `$PATH`: their
/// setting and message.
fn missing_programs(shared: &str, config: &str) -> Vec<(Option<&'static str>, String)> {
    let setup = Setup::new(shared, config);
    let mut checkup = setup.checkup();
    checkup.path = Some(setup.dir.path().join("no-programs").into());
    with(&block_on(checkup.diagnose()), Code::ToolMissing)
        .into_iter()
        .map(|finding| (finding.key, finding.message.english()))
        .collect()
}

#[test]
fn a_setting_without_its_program_is_a_problem() {
    let idle = "version = 1\n\n[idle]\nenabled = true\n";
    assert_eq!(
        missing_programs(idle, INCLUDE),
        [(
            Some("idle.enabled"),
            "idle.enabled needs swayidle, but it isn't installed.".to_owned()
        )]
    );
    // Nothing is said by a checkup that doesn't look at the machine.
    let setup = Setup::new(idle, INCLUDE);
    assert_eq!(with(&setup.diagnose(), Code::ToolMissing).len(), 0);
}

#[test]
fn a_wallpaper_needs_swaybg_or_what_the_config_names() {
    let color = "version = 1\n\n[wallpaper]\ncolor = \"#102030\"\n";
    assert_eq!(
        missing_programs(color, INCLUDE),
        [(
            Some("wallpaper.color"),
            "wallpaper.color needs swaybg, but it isn't installed.".to_owned()
        )]
    );
    let own = format!("swaybg_command -\n{INCLUDE}");
    assert_eq!(missing_programs(color, &own).len(), 0);
}

#[test]
fn the_copies_arent_checked_while_someone_elses_file_is_in_place_of_ours() {
    let setup = Setup::new(
        "version = 1\n\n[workspaces]\nplacement = \"round_robin\"\n",
        INCLUDE,
    );
    let kanshi = setup.dir.path().join("config/kanshi");
    fs::create_dir_all(&kanshi).unwrap();
    let files = crate::outputs::kanshi::KanshiFiles::in_dir(&kanshi);
    fs::write(
        &files.config,
        format!(
            "include {}\nprofile Desk {{\n    output eDP-1 disable\n    \
             exec ~/bin/arrange-workspaces\n}}\n",
            files.ours.display()
        ),
    )
    .unwrap();
    let found = || {
        let mut checkup = setup.checkup();
        checkup.displays = crate::sway_outputs::Displays::Kanshi { start: false };
        checkup.kanshi = Some(crate::outputs::kanshi::KanshiFiles::in_dir(&kanshi));
        with(&block_on(checkup.diagnose()), Code::KanshiProfileCopy).len()
    };
    assert_eq!(found(), 1);
    // Nothing is copied into a file that isn't ours.
    fs::write(&files.ours, "profile mine {}\n").unwrap();
    assert_eq!(found(), 0);
}

#[test]
fn a_second_clipboard_history_is_reported_only_while_ours_is_on() {
    let config = format!("exec wl-paste --watch cliphist store\n{INCLUDE}");
    let on = "version = 1\n\n[clipboard]\nenabled = true\n";
    let diagnosis = Setup::new(on, &config).diagnose();
    assert_eq!(
        one(&diagnosis, Code::HistoryTwice).severity,
        Severity::Warning
    );
    none(&Setup::new(on, INCLUDE).diagnose(), Code::HistoryTwice);
    none(
        &Setup::new("version = 1\n", &config).diagnose(),
        Code::HistoryTwice,
    );
}

#[test]
fn a_swaync_config_counts_for_the_daemon_that_runs_or_is_to_start() {
    use crate::notifications::Daemon;
    let left_out = |start: &str, server: Option<Daemon>| {
        let setup = Setup::new(
            &format!("version = 1\n\n[notifications]\nstart = \"{start}\"\n"),
            INCLUDE,
        );
        let look = daemon_look(&setup, server);
        let user = &look.files.swaync_user_config;
        fs::create_dir_all(user.parent().unwrap()).unwrap();
        fs::write(user, "{}").unwrap();
        with(&diagnose_with(&setup, look), Code::SwayncOwnConfigUnused).len()
    };
    // None runs yet: the one chosen counts.
    assert_eq!(left_out("swaync", None), 1);
    assert_eq!(left_out("mako", None), 0);
    // mako runs, so swaync's config doesn't matter.
    assert_eq!(left_out("swaync", Some(Daemon::Mako)), 0);
}
