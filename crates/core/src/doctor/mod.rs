// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checking the setup: why a setting doesn't take effect, for `sway-things doctor` and the app.
//!
//! [`Checkup::diagnose`] looks at everything between a stored value and sway: the compositor,
//! the user's sway config and its include line, the settings files, the generated files (do they
//! hold the stored settings, did someone edit them, does sway accept them) and the lines of the
//! user's config that set the same thing. The [`Diagnosis`] is a list of [`Finding`]s, each with
//! a [`Severity`], a stable [`Code`], a message and a hint how to fix it.
//!
//! [`Checkup::fix`] writes the generated files again: those that are missing or out of date
//! (`90-effects.conf` after switching between sway and SwayFX), and those changed outside only
//! when asked to. Like every write, it needs the [`WriteAccess`] of an active
//! [`IncludeStatus`], and it never touches a file Sway Things didn't make.
//!
//! [`Checkup::diagnose_with`] also tells which [`Step`] it starts, so a front end can show
//! progress while sway validates the generated files.
//!
//! Without a session, the compositor is the installed one (`sway --version`), and the generated
//! files are still validated with `sway --validate`: that is how to find out from a TTY why sway
//! doesn't start. If `sway` can't be run either, validation is skipped, not failed.

pub mod apps;
mod bar;
mod capture;
mod daemon;
pub mod environment;
mod files;
mod finding;
mod found;
mod helpers;
mod kanshi;
mod lid;
pub mod report;
mod scanners;
mod services;

#[cfg(test)]
mod tests;
mod wallpaper;

pub use finding::{Code, Diagnosis, Finding, Fix, Section, Severity, Step};
pub use found::{FixError, Found, Installed};

pub use crate::shell::Snippet;

use std::path::Path;

use crate::conflict;
use crate::generate::{
    self, ConfigError, GeneratedFile, InvalidLine, Locations, Report, Source, Validate,
};
use crate::gsettings::{self, GSettingsError, GSettingsStore};
use crate::hook_program::HookProgram;
use crate::i18n::Text;
use crate::include::{IncludeStatus, Inclusion, WriteAccess};
use crate::packages::{self, Installer};
use crate::registry::ConfigFile;
use crate::state::{ProblemKind, State};
use crate::sway_config::{Diagnostic, DiagnosticKind};
use crate::version::{SwayFxVersion, SwayVersion};
use crate::{msg, msg_plural};
pub use daemon::DaemonLook;
pub use services::ServicesLook;

/// What the checkup looks at.
#[derive(Debug)]
pub struct Checkup<'a, V> {
    /// The compositor.
    pub found: &'a Found,
    /// The settings.
    pub state: &'a State,
    /// Where the generated files are.
    pub locations: &'a Locations,
    /// The user's sway config and its include line.
    pub status: &'a IncludeStatus,
    /// What validates the generated files: `sway --validate`.
    pub validator: &'a V,
    /// The outputs of the session, if one runs: a line of the user's that names an output by
    /// its connector competes with a value stored by its make, model and serial.
    pub outputs: Option<crate::sway_outputs::Outputs>,
    /// Who sets up the displays: with kanshi, no `output` lines are generated.
    pub displays: crate::sway_outputs::Displays,
    /// kanshi's files, if kanshi is installed: what is checked of them.
    pub kanshi: Option<crate::outputs::kanshi::KanshiFiles>,
    /// The notification daemon that runs and the files for it; `None` for a checkup that
    /// doesn't look at the machine.
    pub notifications: Option<DaemonLook>,
    /// The `$PATH` sway and kanshi run `sway-things` from for the hooks; `None` for a checkup
    /// that doesn't look at the machine.
    pub path: Option<std::ffi::OsString>,
    /// Where settings are copied to GSettings, checked for the stored ones.
    pub gsettings: &'a dyn GSettingsStore,
    /// The XDG directories and the session's systemd, for the default apps and the autostart
    /// entries; `None` for a checkup that doesn't look at the machine.
    pub apps: Option<apps::AppsCheck>,
    /// What this computer has for scanners; `None` for a checkup that doesn't look at the
    /// machine.
    pub scanners: Option<crate::scanners::Look>,
    /// Sway Things' files of the Environment page and the XDG desktop portals; `None` for a
    /// checkup that doesn't look at the machine.
    pub environment: Option<environment::EnvironmentCheck>,
    /// What logind does when the lid closes with another display on; `None` without logind or
    /// for a checkup that doesn't look at the machine.
    pub lid_docked: Option<crate::power::logind::Action>,
    /// What runs in the session and which themes are installed; `None` without a session or for
    /// a checkup that doesn't look at the machine.
    pub services: Option<ServicesLook>,
}

impl<'a, V: Validate> Checkup<'a, V> {
    /// The checkup for the user who runs Sway Things, which also looks at the machine: the
    /// outputs of the running sway, who sets up the displays, kanshi's files, the notification
    /// daemon, the `$PATH` the hooks run from, the user's GSettings, the XDG directories and
    /// systemd, the scanners and the XDG desktop portals. What isn't there (a session, a session
    /// bus, a home directory, a companion tool) is left out, so it works at a TTY too.
    pub async fn for_user(
        found: &'a Found,
        state: &'a State,
        locations: &'a Locations,
        status: &'a IncludeStatus,
        validator: &'a V,
    ) -> Self {
        let outputs = match crate::ipc::Client::connect().await {
            Ok(mut client) => client
                .outputs()
                .await
                .ok()
                .map(|found| crate::sway_outputs::Outputs::new(&found)),
            Err(_) => None,
        };
        // They read `/proc`, the user's files and `/sys/bus/usb/devices`: on the blocking pool.
        let (displays, kanshi, scanners, services) = {
            let (status, locations, profiles, state) = (
                status.clone(),
                locations.clone(),
                state.paths().displays().to_path_buf(),
                matches!(found, Found::Session(_)).then(|| state.clone()),
            );
            blocking::unblock(move || {
                let displays = crate::outputs::detect_displays(&status, &locations)
                    .with_profiles(crate::outputs::profiles::Profiles::load(&profiles).is_ok());
                let services =
                    state.map(|state| ServicesLook::read(&state, &status, locations.directory()));
                (
                    displays,
                    kanshi::files(),
                    crate::scanners::Look::read(),
                    services,
                )
            })
            .await
        };
        Self {
            found,
            state,
            locations,
            status,
            validator,
            outputs,
            displays,
            kanshi,
            notifications: DaemonLook::for_user().await,
            path: std::env::var_os("PATH"),
            gsettings: &gsettings::Gio,
            apps: apps::AppsCheck::for_user().await,
            scanners: Some(scanners),
            environment: environment::EnvironmentCheck::for_user().await,
            lid_docked: crate::power::logind::docked_action(&crate::power::Bus::System).await,
            services,
        }
    }
}

impl<'a, V: Validate> Checkup<'a, V> {
    /// The checkup of an open session, as the command line has it: the settings, files and
    /// validator of `applier`, the outputs of its session, who sets up the displays and kanshi's
    /// files as it found them, and the include status `status`. Unlike [`Checkup::for_user`], it
    /// looks at nothing else of the machine.
    pub async fn for_session(
        found: &'a Found,
        applier: &'a mut crate::apply::Applier<V>,
        status: &'a IncludeStatus,
    ) -> Self {
        let outputs = applier.outputs().await.ok().flatten();
        let applier: &'a crate::apply::Applier<V> = applier;
        let displays = applier.sessions().displays();
        Self {
            found,
            state: applier.state(),
            locations: applier.locations(),
            status,
            validator: applier.validator(),
            outputs,
            displays: displays.setup(),
            kanshi: displays.kanshi_files().cloned(),
            notifications: None,
            path: None,
            gsettings: applier.gsettings_store(),
            apps: None,
            scanners: None,
            environment: None,
            lid_docked: None,
            services: None,
        }
    }
}

impl<V: Validate> Checkup<'_, V> {
    /// Checks everything. Nothing is written; the only program run is the validator.
    pub async fn diagnose(&self) -> Diagnosis {
        self.diagnose_with(|_| {}).await
    }

    /// Checks everything like [`Checkup::diagnose`], and calls `progress` with each [`Step`]
    /// before it starts.
    pub async fn diagnose_with(&self, mut progress: impl FnMut(Step)) -> Diagnosis {
        let mut findings = Vec::new();
        progress(Step::Section(Section::Compositor));
        self.compositor(&mut findings);
        progress(Step::Section(Section::Config));
        self.config(&mut findings);
        self.swaybg(&mut findings);
        self.kanshi(&mut findings);
        self.notification_daemon(&mut findings);
        let generated = self.found.compositor().map(|compositor| {
            generate::generate_for(self.state.registry(), self.state, compositor, self.displays)
        });
        // Only where something runs a hook: a line of the generated config, or kanshi's profiles.
        let hooks = generate::run_hooks(generated.as_deref().unwrap_or_default(), self.displays);
        if let Some(path) = self.path.clone().filter(|_| hooks) {
            let found = blocking::unblock(move || HookProgram::find(Some(&path))).await;
            Self::hook_program(
                found.as_ref(),
                std::env::current_exe().ok().as_deref(),
                &mut findings,
            );
        }
        progress(Step::Section(Section::Settings));
        self.settings(generated.as_deref(), &mut findings);
        Self::tools(
            crate::capture::tools::missing_for(
                self.state,
                crate::capture::tools::Program::installed,
            ),
            self.environment
                .as_ref()
                .map(|check| check.installer)
                .unwrap_or_default(),
            &mut findings,
        );
        if let Some(path) = self.path.clone() {
            let look = blocking::unblock(move || crate::helpers::Look::read(Some(&path))).await;
            self.helpers(&look, &mut findings);
        }
        self.history_twice(&mut findings);
        self.lid(&mut findings);
        if let Some(look) = &self.services {
            self.services(look, &mut findings);
        }
        progress(Step::Section(Section::Generated));
        self.files(generated.as_deref(), &mut findings, &mut progress)
            .await;
        self.bar(&mut findings).await;
        progress(Step::Section(Section::Conflicts));
        self.conflicts(&mut findings);
        if let Some(check) = &self.apps {
            progress(Step::Section(Section::Apps));
            // They list the application and autostart directories: on the blocking pool.
            let (check, state, status, locations) = (
                check.clone(),
                self.state.clone(),
                self.status.clone(),
                self.locations.clone(),
            );
            findings.extend(
                blocking::unblock(move || {
                    let mut found = Vec::new();
                    apps::findings(&check, &state, &status, &locations, &mut found);
                    found
                })
                .await,
            );
        }
        if let Some(look) = &self.scanners {
            progress(Step::Section(Section::Scanners));
            scanners::findings(look, &mut findings);
        }
        if let Some(check) = &self.environment {
            progress(Step::Section(Section::Environment));
            environment::findings(check, self.state, self.locations, &mut findings);
        }
        Diagnosis { findings }
    }

    /// Writes the generated files for the compositor in [`Checkup::found`], each validated before
    /// it replaces the old one: those that are missing or out of date, and with `overwrite` those
    /// that were changed outside Sway Things. Files Sway Things didn't make are never written, and
    /// neither are the settings files.
    ///
    /// # Errors
    ///
    /// [`FixError::NoCompositor`] if it isn't known what to generate for,
    /// [`FixError::Write`] if a file can't be written or sway can't be run to validate it, and
    /// [`FixError::Bar`] if the generated files were written but a file of waybar's wasn't.
    pub async fn fix(&self, overwrite: bool, access: &WriteAccess) -> Result<Report, FixError> {
        let compositor = self.found.compositor().ok_or(FixError::NoCompositor)?;
        let files =
            generate::generate_for(self.state.registry(), self.state, compositor, self.displays);
        let overwrite: &[ConfigFile] = if overwrite { &ConfigFile::ALL } else { &[] };
        let bar = self.fix_bar(access).await;
        let report = generate::write(&files, self.locations, self.validator, overwrite, access)
            .await
            .map_err(FixError::Write)?;
        bar.map_err(|error| FixError::Bar(error.text()))?;
        Ok(report)
    }

    fn compositor(&self, findings: &mut Vec<Finding>) {
        let supported = Text::new(msg!(
            "Sway Things needs sway {sway} or SwayFX {swayfx} or newer."
        ))
        .arg("sway", SwayVersion::OLDEST_SUPPORTED)
        .arg("swayfx", SwayFxVersion::OLDEST_SUPPORTED);
        let installed = match self.found {
            Found::Session(compositor) => {
                findings.push(Finding::new(
                    Code::Session,
                    Severity::Ok,
                    Text::new(msg!("{compositor} runs in this session."))
                        .text("compositor", compositor.text()),
                ));
                return;
            }
            Found::Unusable { error, installed } => {
                findings.push(
                    Finding::new(
                        Code::SessionUnusable,
                        Severity::Problem,
                        Text::new(msg!("The running sway can't be used: {error}."))
                            .text("error", error.clone()),
                    )
                    .with_hint(supported.clone()),
                );
                installed
            }
            Found::NoSession { reason, installed } => {
                let finding = match installed {
                    Installed::Version(compositor) => Finding::new(
                        Code::NoSession,
                        Severity::Ok,
                        Text::new(msg!(
                            "No sway session runs ({reason}). The installed compositor is \
                             {compositor}."
                        ))
                        .text("reason", reason.clone())
                        .text("compositor", compositor.text()),
                    ),
                    Installed::Unknown => Finding::new(
                        Code::VersionUnknown,
                        Severity::Warning,
                        Text::new(msg!(
                            "No sway session runs ({reason}), and `sway --version` names no \
                             version of sway or SwayFX."
                        ))
                        .text("reason", reason.clone()),
                    )
                    .with_hint(msg!(
                        "Without the version, the generated files can't be checked against the \
                         compositor. Check which program `sway` is on your PATH."
                    )),
                    Installed::Missing(error) => Finding::new(
                        Code::SwayMissing,
                        Severity::Problem,
                        Text::new(msg!(
                            "No sway session runs ({reason}), and sway can't be run: {error}."
                        ))
                        .text("reason", reason.clone())
                        .text("error", error.clone()),
                    )
                    .with_hint(msg!(
                        "Install sway or SwayFX, or check your PATH. Without it, the generated \
                         files can't be validated."
                    )),
                };
                findings.push(finding);
                installed
            }
        };
        if let Installed::Version(compositor) = installed
            && let Err(unmet) = compositor.check_supported()
        {
            findings.push(
                Finding::new(
                    Code::InstalledUnsupported,
                    Severity::Problem,
                    Text::new(msg!(
                        "The installed {compositor} is not supported: Sway Things \
                             {requirement}."
                    ))
                    .text("compositor", compositor.text())
                    .text("requirement", unmet.text()),
                )
                .with_hint(supported),
            );
        }
    }

    fn config(&self, findings: &mut Vec<Finding>) {
        let status = self.status;
        match status.main() {
            Some(main) => {
                let message = if matches!(self.found, Found::Session(_)) {
                    msg!("Main config: {file} (loaded by the running sway)")
                } else {
                    msg!("Main config: {file}")
                };
                findings.push(
                    Finding::new(
                        Code::MainConfig,
                        Severity::Ok,
                        Text::new(message).arg("file", main.display()),
                    )
                    .in_file(main),
                );
            }
            None => findings.push(Finding::new(
                Code::NoConfig,
                Severity::Problem,
                msg!("sway finds no config file, so it starts with its defaults."),
            )),
        }
        let first = status.lines().first();
        let include = include_finding(status);
        let include = match first {
            Some(line) => include.at(&line.file, line.line),
            None => include.in_file(status.instructions().config()),
        };
        findings.push(include);
        for diagnostic in &status.config().diagnostics {
            findings.push(diagnostic_finding(diagnostic));
        }
    }

    fn settings(&self, generated: Option<&[GeneratedFile]>, findings: &mut Vec<Finding>) {
        let problems = self.state.problems();
        if problems.is_empty() {
            findings.push(Finding::new(Code::SettingsLoaded, Severity::Ok, {
                let count = self.state.entries().len();
                Text::count(
                    msg_plural!(
                        "The settings files load without problems ({count} stored value).",
                        "The settings files load without problems ({count} stored values)."
                    ),
                    count,
                )
                .arg("count", count)
            }));
        }
        for problem in problems {
            let finding = match problem.kind {
                ProblemKind::Unreadable { .. }
                | ProblemKind::Syntax { .. }
                | ProblemKind::UnsupportedVersion { .. } => Finding::new(
                    Code::SettingsUnusable,
                    Severity::Problem,
                    problem.text(),
                )
                .with_hint(msg!(
                    "Nothing in this file is in effect, and Sway Things doesn't write it until it \
                     is fixed."
                )),
                _ => Finding::new(Code::SettingsEntry, Severity::Warning, problem.text())
                    .with_hint(msg!(
                        "The entry is ignored and stays in the file. Fix or remove it."
                    )),
            };
            findings.push(finding.in_file(&problem.path));
        }
        let skipped = generated
            .into_iter()
            .flatten()
            .flat_map(GeneratedFile::lines)
            .filter_map(|line| Some((&line.source, line.skipped.as_deref()?)));
        for (source, reason) in skipped {
            let Some(&key) = source.keys.first() else {
                continue;
            };
            findings.push(
                Finding::new(
                    Code::SettingSkipped,
                    Severity::Warning,
                    Text::new(msg!("{setting} has no effect: {reason}."))
                        .text("setting", setting_name(source))
                        .arg("reason", reason),
                )
                .with_hint(msg!(
                    "The value stays stored and is a comment in the generated file. It takes \
                     effect on a compositor that supports it. Reset the setting to remove it."
                ))
                .for_setting(key, source.device.as_deref()),
            );
        }
        for (key, error) in gsettings::check_stored(self.state, self.gsettings) {
            findings.push(
                Finding::new(
                    Code::SettingNotCopied,
                    Severity::Warning,
                    Text::new(msg!("{setting}: {reason}."))
                        .arg("setting", key)
                        .text("reason", error.text()),
                )
                .with_gsettings_hint(&error)
                .for_setting(key, None),
            );
        }
    }

    fn conflicts(&self, findings: &mut Vec<Finding>) {
        if self.status.lines().is_empty() {
            // Nothing generated is in effect, so nothing of the user's competes with it.
            return;
        }
        let before = findings.len();
        for entry in self.state.entries() {
            // kanshi sets up the displays: no line of ours competes with the user's.
            if self.displays.is_kanshi() && entry.setting.sets_up_display() {
                continue;
            }
            let Some(report) = conflict::Report::check(
                self.status,
                entry.setting,
                entry.device,
                conflict::Known {
                    devices: None,
                    outputs: self
                        .outputs
                        .as_ref()
                        .map(|outputs| outputs as &dyn conflict::SessionOutputs),
                },
            ) else {
                continue;
            };
            let name = match entry.device {
                Some(device) => Text::new(msg!("{key} (device {device})"))
                    .arg("key", entry.setting.key())
                    .arg("device", device),
                None => Text::data(entry.setting.key()),
            };
            if let Some(line) = report.overriding() {
                findings.push(
                    Finding::new(
                        Code::ConfigWins,
                        Severity::Warning,
                        Text::new(msg!(
                            "{setting}: your config wins: {place} comes after the generated file \
                             ({line})."
                        ))
                        .text("setting", name.clone())
                        .arg("place", place(line.file(), line.line()))
                        .arg("line", line.text()),
                    )
                    .with_hint(msg!(
                        "Remove or change that line, or reset the setting to let your config \
                         decide it."
                    ))
                    .at(line.file(), line.line())
                    .with_text(line.text())
                    .for_setting(entry.setting.key(), entry.device),
                );
            }
            for line in report.back_at_login(self.state) {
                if let conflict::Reach::Device(device) = &line.reach {
                    findings.push(back_at_login(&name, line, device, &entry));
                }
            }
            for line in report.overridden() {
                findings.push(
                    Finding::new(
                        Code::ConfigLineDead,
                        Severity::Ok,
                        Text::new(msg!(
                            "{setting}: {place} ({line}) has no effect while Sway Things stores \
                             the setting."
                        ))
                        .text("setting", name.clone())
                        .arg("place", place(line.file(), line.line()))
                        .arg("line", line.text()),
                    )
                    .with_hint(msg!(
                        "Remove the line, or reset the setting to let the line take effect again."
                    ))
                    .at(line.file(), line.line())
                    .with_text(line.text())
                    .for_setting(entry.setting.key(), entry.device),
                );
            }
        }
        if findings.len() == before {
            findings.push(Finding::new(
                Code::NoConflicts,
                Severity::Ok,
                msg!("No line of your config sets a stored setting."),
            ));
        }
    }
}

/// The finding about the include line of `status`.
fn include_finding(status: &IncludeStatus) -> Finding {
    let first = status.lines().first();
    match status.inclusion() {
        Inclusion::Active if status.is_last() => {
            Finding::new(Code::IncludeActive, Severity::Ok, status.explanation())
        }
        Inclusion::Active => {
            const SHOWN: usize = 10;
            let after = status.after();
            let mut details: Vec<Text> = after
                .iter()
                .take(SHOWN)
                .map(|directive| {
                    Text::data(format!(
                        "{}: {}",
                        place(&directive.file, directive.line),
                        directive.text
                    ))
                })
                .collect();
            if after.len() > SHOWN {
                let more = after.len() - SHOWN;
                details.push(
                    Text::count(
                        msg_plural!("… and {count} more", "… and {count} more"),
                        more,
                    )
                    .arg("count", more),
                );
            }
            let hint = match first {
                Some(include) => Text::new(msg!(
                    "Unless those lines are meant to win, move this line to the end of {file}. The \
                     conflicts below name the settings they change."
                ))
                .arg("file", include.file.display()),
                None => msg!("Move the include line to the end of your config.").into(),
            };
            let finding = Finding::new(
                Code::IncludeNotLast,
                Severity::Warning,
                Text::count(
                    msg_plural!(
                        "The include line isn't last: {count} of your config lines comes \
                         after it and wins where it sets the same thing as Sway Things.",
                        "The include line isn't last: {count} of your config lines come after \
                         it and win where they set the same thing as Sway Things."
                    ),
                    after.len(),
                )
                .arg("count", after.len()),
            )
            .with_details(details)
            .with_hint(hint);
            match first {
                Some(include) => finding.with_line(format!("include {}", include.pattern)),
                None => finding,
            }
        }
        Inclusion::Partial { .. } => Finding::new(
            Code::IncludePartial,
            Severity::Problem,
            msg!("Sway Things is read-only: your config includes only some of its files."),
        )
        .with_hint(status.explanation())
        .with_line(status.instructions().line()),
        Inclusion::Unknown { .. } => Finding::new(
            Code::IncludeUnknown,
            Severity::Problem,
            msg!(
                "Sway Things is read-only: it can't follow part of your config to find the \
             include line."
            ),
        )
        .with_hint(status.explanation())
        .with_line(status.instructions().line()),
        Inclusion::Missing => Finding::new(
            Code::IncludeMissing,
            Severity::Problem,
            msg!(
                "Sway Things is read-only: your config doesn't include its files, so nothing it \
             generates is in effect."
            ),
        )
        .with_hint(status.explanation())
        .with_line(status.instructions().line()),
    }
}

/// What sway said about the generated `file`: the `errors` it found, traced to the settings
/// behind each line if the file holds the `current` content. `fix` is what fixing the file does.
fn validated(
    file: ConfigFile,
    errors: Vec<ConfigError>,
    current: Option<&GeneratedFile>,
    fix: Option<Fix>,
) -> Finding {
    let name = file.file_name();
    if errors.is_empty() {
        return Finding::new(
            Code::FileValid,
            Severity::Ok,
            Text::new(msg!("sway --validate accepts {name}.")).arg("name", name),
        );
    }
    let details = errors
        .into_iter()
        .map(|error| {
            invalid_line(&InvalidLine {
                source: current
                    .and_then(|content| content.source_of_line(error.line))
                    .cloned(),
                line: error.line,
                message: error.message,
            })
        })
        .collect();
    let hint = if current.is_some() {
        msg!(
            "The file holds what Sway Things generates for the stored settings: reset the \
             settings named above, and please report this as a bug."
        )
    } else {
        msg!("Fixing the file replaces it with what Sway Things generates, if sway accepts that.")
    };
    Finding::new(
        Code::FileInvalid,
        Severity::Problem,
        Text::new(msg!(
            "sway --validate rejects {name}, so sway reports errors for it at every start."
        ))
        .arg("name", name),
    )
    .with_details(details)
    .with_hint(hint)
    .fixed_by(fix)
}

/// `line` of the user's config decides again at login for `device`, over the value of `entry`.
fn back_at_login(
    name: &Text,
    line: &conflict::UserLine,
    device: &str,
    entry: &crate::state::Entry<'_>,
) -> Finding {
    Finding::new(
        Code::ConfigBackAtLogin,
        Severity::Warning,
        Text::new(msg!(
            "{setting}: at the next login {place} ({line}) decides again for \
                             {device}, as sway prefers a line for one device then."
        ))
        .text("setting", name.clone())
        .arg("place", place(line.file(), line.line()))
        .arg("line", line.text())
        .arg("device", device),
    )
    .with_hint(msg!(
        "Remove that line, or set the value for the device too."
    ))
    .at(line.file(), line.line())
    .with_text(line.text())
    .for_setting(entry.setting.key(), entry.device)
}

/// `file:line`, or the file alone for line 0.
fn place(file: &Path, line: usize) -> String {
    if line == 0 {
        file.display().to_string()
    } else {
        format!("{}:{line}", file.display())
    }
}

/// The settings behind a generated line: `windows.gaps.inner`, with the device if it is for one.
fn setting_name(source: &Source) -> Text {
    let keys = source.keys.join(", ");
    match &source.device {
        Some(device) => Text::new(msg!("{key} (device {device})"))
            .arg("key", keys)
            .arg("device", device),
        None => Text::data(keys),
    }
}

/// A line sway rejected: `line 3: message (from windows.gaps.inner)`.
fn invalid_line(line: &InvalidLine) -> Text {
    // sway's message stays as it is.
    let text = match (line.line, &line.source) {
        (0, None) => return Text::data(&line.message),
        (0, Some(_)) => Text::new(msg!("{message} (from {settings})")),
        (_, None) => Text::new(msg!("line {number}: {message}")),
        (_, Some(_)) => Text::new(msg!("line {number}: {message} (from {settings})")),
    };
    let text = text.arg("number", line.line).arg("message", &line.message);
    match &line.source {
        Some(source) => text.text("settings", setting_name(source)),
        None => text,
    }
}

/// What the parser couldn't follow in the user's config.
fn diagnostic_finding(diagnostic: &Diagnostic) -> Finding {
    let mut severity = Severity::Warning;
    let mut hint = None;
    let place = place(&diagnostic.file, diagnostic.line);
    let message = match &diagnostic.kind {
        DiagnosticKind::Unreadable { message } => {
            severity = Severity::Problem;
            Text::new(msg!("{place}: can't be read: {error}.")).arg("error", message)
        }
        DiagnosticKind::UnresolvedInclude { pattern, reason } => {
            hint = Some(msg!(
                "Sway Things never runs commands to read your config, so it doesn't know what \
                 that include sets."
            ));
            Text::new(msg!(
                "{place}: include {pattern} can't be followed: {reason}."
            ))
            .arg("pattern", pattern)
            .text("reason", reason.text())
        }
        DiagnosticKind::IncludeNotFound { path } => Text::new(msg!(
            "{place}: include: {path} doesn't exist, so sway skips it."
        ))
        .arg("path", path.display()),
        DiagnosticKind::AlreadyIncluded { path } => Text::new(msg!(
            "{place}: include: {path} was read already, so sway doesn't read it again."
        ))
        .arg("path", path.display()),
        DiagnosticKind::NotAFile => {
            severity = Severity::Problem;
            hint = Some(msg!(
                "Sway Things reads only regular files, as a device, FIFO or socket might never \
                 end, so it doesn't know what sway would read from it."
            ));
            msg!("{place}: isn't a regular file, so it wasn't read.").into()
        }
        DiagnosticKind::InvalidInclude => {
            msg!("{place}: include needs exactly one path, so sway rejects it.").into()
        }
        DiagnosticKind::TooDeep => {
            msg!("{place}: includes are nested too deeply to follow.").into()
        }
        DiagnosticKind::UnmatchedBrace => msg!("{place}: a }} closes no block.").into(),
        DiagnosticKind::UnclosedBlock => {
            msg!("{place}: a block is still open at the end of the file.").into()
        }
        DiagnosticKind::BlockTooDeep => msg!(
            "{place}: blocks are nested too deeply, so this one was skipped with all it holds."
        )
        .into(),
        DiagnosticKind::TooBig => {
            msg!("{place}: the config is too big, so the rest wasn't read.").into()
        }
    };
    let finding = Finding::new(
        Code::ConfigDiagnostic,
        severity,
        message.arg("place", place),
    )
    .at(&diagnostic.file, diagnostic.line);
    match hint {
        Some(hint) => finding.with_hint(hint),
        None => finding,
    }
}

impl Finding {
    /// With what to do about a value GSettings can't take. Sway Things writes it again when sway
    /// starts or reloads.
    fn with_gsettings_hint(self, error: &GSettingsError) -> Self {
        let install = |package| Installer::detect().install(&[package]);
        match error {
            GSettingsError::NoSchema { .. } | GSettingsError::NoKey { .. } => self
                .with_install_after(
                    msg!(
                        "The package gsettings-desktop-schemas is missing or too old. Once it is \
                         there, Sway Things writes the value when sway starts or reloads."
                    ),
                    &install(&packages::DESKTOP_SCHEMAS),
                ),
            GSettingsError::NotWritable { .. } => self.with_hint(msg!(
                "The system's administrator locked the key. Reset the setting, or ask them to \
                 unlock it."
            )),
            GSettingsError::NotKept { .. } => self.with_install_after(
                msg!(
                    "Log in again after installing dconf. Sway Things writes the value when sway \
                     starts or reloads."
                ),
                &install(&packages::DCONF),
            ),
            GSettingsError::WrongType { .. } | GSettingsError::Rejected { .. } => {
                self.with_hint(msg!(
                    "The installed schema doesn't take this value. It may be older than Sway \
                     Things expects. Pick another value or reset the setting."
                ))
            }
        }
    }
}
