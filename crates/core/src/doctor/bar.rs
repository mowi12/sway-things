// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bar's part of the checkup: the files Sway Things writes for waybar, whether waybar is
//! installed and runs them, and bars of the user's own config next to ours. Nothing is reported
//! while Sway Things doesn't set up a bar.

use super::{Checkup, Code, Finding, Fix, Severity};
use crate::bar::icon_fonts::{self, Families, FcList, Missing};
use crate::bar::process::{self, Starter, UnitFile};
use crate::bar::style::Desktop;
use crate::bar::{Backend, BarError, Modules, WaybarFiles, waybar};
use crate::command::Hook;
use crate::generate::Validate;
use crate::i18n::Text;
use crate::include::WriteAccess;
use crate::msg;
use crate::packages::{self, Installer};

/// What the checks of the bar read of the user's files: their sway config's bars and the module
/// definitions, read on the blocking pool ([`Checkup::bar_reads`]).
struct BarReads {
    /// The bars of the user's config ([`crate::bar::takeover::bars`]).
    bars: Vec<crate::bar::takeover::Bar>,
    /// The bar blocks of the user's config that start swaybar ([`process::swaybars`]).
    swaybars: Vec<(std::path::PathBuf, usize)>,
    /// The module definitions; `None` without a settings directory.
    modules: Option<Result<Modules, crate::bar::ModulesError>>,
    /// The icon fonts the bar needs that aren't installed; empty unless the checkup looks at
    /// the machine.
    icon_fonts: Vec<Missing>,
    /// The fonts waybar's stylesheet names; `None` unless the checkup looks at the machine.
    families: Option<Families>,
}

impl<V: Validate> Checkup<'_, V> {
    /// Reads what the checks of the bar need of the user's files, on the blocking pool.
    async fn bar_reads(&self) -> BarReads {
        let config = self.status.config().clone();
        let generated = self.locations.directory().to_path_buf();
        let path = Modules::path_of(self.state);
        // Only a checkup that looks at the machine asks for its fonts.
        let fonts = self.path.as_deref().map(|path| FcList::new(Some(path)));
        let font = match self.state.get(crate::registry::bar::FONT, None) {
            Some(crate::registry::Value::Text(font)) => Some(font.clone()),
            _ => None,
        };
        blocking::unblock(move || {
            let modules = path.map(|path| Modules::load(&path));
            let icon_fonts = match (&fonts, &modules) {
                (Some(fonts), Some(Ok(modules))) => {
                    icon_fonts::missing(modules, font.as_deref(), fonts)
                }
                (Some(fonts), None) => {
                    icon_fonts::missing(&Modules::default(), font.as_deref(), fonts)
                }
                _ => Vec::new(),
            };
            BarReads {
                families: fonts.is_some().then(Families::read),
                bars: crate::bar::takeover::bars(&config, &generated),
                swaybars: process::swaybars(&config, &generated),
                modules,
                icon_fonts,
            }
        })
        .await
    }

    /// The findings about the bar.
    pub(super) async fn bar(&self, findings: &mut Vec<Finding>) {
        let backend = Backend::of(self.state);
        if backend == Backend::None {
            return;
        }
        let reads = self.bar_reads().await;
        for (file, line) in reads.swaybars.iter().cloned() {
            findings.push(
                Finding::new(
                    Code::BarOther,
                    Severity::Warning,
                    msg!(
                        "Your sway config sets up a swaybar of its own, next to the bar of Sway \
                         Things."
                    ),
                )
                .at(&file, line)
                .with_hint(msg!(
                    "Remove that bar block, or set the bar program to “Not set up here”."
                )),
            );
        }
        if backend == Backend::Waybar {
            self.bars_taken(&reads.bars, findings);
        }
        if backend == Backend::Swaybar {
            findings.push(Finding::new(
                Code::BarRunning,
                Severity::Ok,
                msg!("swaybar is set up in 75-bar.conf."),
            ));
            return;
        }
        // Only a checkup that looks at the machine asks for programs and processes.
        let looks = self.path.is_some();
        if looks && crate::delegate::find_program("waybar", self.path.as_deref()).is_none() {
            findings.push(
                Finding::new(
                    Code::BarWaybarMissing,
                    Severity::Problem,
                    msg!("waybar is the bar, but it isn't installed."),
                )
                .with_install_after(
                    msg!("Choose swaybar on the Bar page, or install Waybar."),
                    &Installer::detect().install(&[&packages::WAYBAR]),
                ),
            );
        }
        for missing in &reads.icon_fonts {
            findings.push(icon_font_finding(missing, Installer::detect()));
        }
        let Some(files) = WaybarFiles::of(self.state) else {
            return;
        };
        if !self.bar_files(&files, reads.modules, reads.families.as_ref(), findings) {
            return;
        }
        if !looks || !matches!(self.found, super::Found::Session(_)) {
            return;
        }
        self.bar_running(&files, findings).await;
    }

    /// The bars of the user's that Sway Things' waybar shows in place of, and stored ones their
    /// config doesn't make before our include.
    fn bars_taken(&self, bars: &[crate::bar::takeover::Bar], findings: &mut Vec<Finding>) {
        let stored = match self.state.get(crate::registry::bar::TAKE_OVER, None) {
            Some(crate::registry::Value::List(ids)) => ids.clone(),
            _ => return,
        };
        for id in stored {
            match bars.iter().find(|bar| bar.id == id && bar.can_take()) {
                Some(bar) => findings.push(
                    Finding::new(
                        Code::BarRunning,
                        Severity::Ok,
                        Text::new(msg!(
                            "Sway Things' bar shows in place of your bar {id}, and your config \
                             stays as it is."
                        ))
                        .text("id", Text::data(id.clone())),
                    )
                    .at(&bar.file, bar.line)
                    .with_hint(msg!(
                        "“Your own bar” under “Change…” on the Bar page brings yours back, and so does this \
                         command:"
                    ))
                    .with_command(back()),
                ),
                None => findings.push(
                    Finding::new(
                        Code::BarOther,
                        Severity::Warning,
                        Text::new(msg!(
                            "Sway Things takes over the bar {id}, but your sway config doesn't set \
                             it up before the include of Sway Things."
                        ))
                        .text("id", Text::data(id.clone())),
                    )
                    .with_hint(msg!(
                        "Set up the bar on the Bar page again, or switch back with this command:"
                    ))
                    .with_command(back()),
                ),
            }
        }
    }

    /// Which waybar runs, what went wrong when it was last started, and a line that may start
    /// it. `/proc` is read for the running waybar processes off the executor.
    async fn bar_running(&self, files: &WaybarFiles, findings: &mut Vec<Finding>) {
        let running = process::running_unblocked().await;
        let ours = running.iter().filter(|waybar| waybar.runs(files)).count();
        let starter = {
            let (config, generated) = (
                self.status.config().clone(),
                self.locations.directory().to_path_buf(),
            );
            let (running, files) = (running.clone(), files.clone());
            blocking::unblock(move || Starter::detect(&config, &generated, &running, &files)).await
        };
        // What went wrong earlier is over once ours runs.
        if let Some(problem) = process::last_problem().filter(|_| ours == 0) {
            findings.push(
                Finding::new(Code::BarRunning, Severity::Problem, problem.text())
                    .with_hint(msg!("This command starts it again:"))
                    .with_command(Hook::Waybar.command_line(&[])),
            );
        }
        let unit = process::UnitFile::read().await;
        findings.extend(unit_finding(&unit, &starter));
        if let Starter::Maybe(line) = &starter {
            findings.push(
                Finding::new(
                    Code::BarRunning,
                    Severity::Warning,
                    msg!(
                        "A line of your sway config may start waybar. Sway Things can't tell, so \
                         it doesn't start a second one."
                    ),
                )
                .at(&line.file, line.line)
                .with_hint(msg!(
                    "To use the bar of the Bar page there, write the line like this:"
                ))
                .with_line(process::handover(&starter, files).unwrap_or_default()),
            );
        }
        if ours > 0 && running.len() > 1 {
            findings.push(
                Finding::new(
                    Code::BarOther,
                    Severity::Warning,
                    msg!("Another waybar runs next to the one of Sway Things."),
                )
                .with_hint(msg!(
                    "If you don't want two bars, take out what starts the other one, such as a \
                     line of your sway config."
                )),
            );
        }
        let finding = if ours > 0 {
            Finding::new(
                Code::BarRunning,
                Severity::Ok,
                msg!("waybar runs with the config of Sway Things."),
            )
        } else if running.is_empty() {
            Finding::new(Code::BarRunning, Severity::Warning, msg!("No waybar runs."))
                .with_hint(msg!("It starts with sway. This command starts it now:"))
                .with_command(Hook::Waybar.command_line(&[]))
        } else {
            other_config_finding(&unit, &starter, files)
        };
        findings.push(finding);
    }

    /// The findings about the files for waybar, with the module definitions as read; `false` if
    /// they can't be read.
    fn bar_files(
        &self,
        files: &WaybarFiles,
        modules: Option<Result<Modules, crate::bar::ModulesError>>,
        families: Option<&Families>,
        findings: &mut Vec<Finding>,
    ) -> bool {
        let modules = match modules {
            Some(Ok(modules)) => modules,
            Some(Err(error)) => {
                findings.push(Finding::new(Code::BarFile, Severity::Problem, error.text()));
                return false;
            }
            None => Modules::default(),
        };
        let desktop = Desktop {
            sway: Some(self.status.config()),
            families,
        };
        for (path, comment, text) in waybar::texts(files, self.state, &modules, desktop) {
            let finding = match std::fs::read_to_string(&path) {
                Ok(old) if old == text => Finding::new(
                    Code::BarFile,
                    Severity::Ok,
                    Text::new(msg!("{file} is up to date.")).arg("file", path.display()),
                ),
                Ok(_) if !WaybarFiles::is_ours_or_missing(&path, comment) => Finding::new(
                    Code::BarFile,
                    Severity::Problem,
                    Text::new(msg!(
                        "{file} wasn't written by Sway Things, so waybar doesn't get the bar of \
                         the Bar page."
                    ))
                    .arg("file", path.display()),
                )
                .with_hint(msg!("Move it away, so Sway Things can write it.")),
                Ok(_) => Finding::new(
                    Code::BarFile,
                    Severity::Warning,
                    Text::new(msg!("{file} doesn't hold the bar as it is set."))
                        .arg("file", path.display()),
                )
                .fixed_by(Some(Fix::Regenerate)),
                Err(_) => Finding::new(
                    Code::BarFile,
                    Severity::Warning,
                    Text::new(msg!("{file} is missing.")).arg("file", path.display()),
                )
                .fixed_by(Some(Fix::Regenerate)),
            };
            findings.push(finding.in_file(&path));
        }
        true
    }

    /// Writes the files for waybar, while waybar is the bar (for `--fix`). Modules that can't
    /// be read are a finding of the check, not of the fix: then nothing is written.
    ///
    /// # Errors
    ///
    /// The first file that isn't ours or can't be written; the others are still written.
    pub(super) async fn fix_bar(&self, access: &WriteAccess) -> Result<(), BarError> {
        if Backend::of(self.state) != Backend::Waybar {
            return Ok(());
        }
        let (Some(files), Some(path)) = (WaybarFiles::of(self.state), Modules::path_of(self.state))
        else {
            return Ok(());
        };
        let Ok(modules) = blocking::unblock(move || Modules::load(&path)).await else {
            return Ok(());
        };
        let families = if self.path.is_some() {
            Some(blocking::unblock(Families::read).await)
        } else {
            None
        };
        let desktop = Desktop {
            sway: Some(self.status.config()),
            families: families.as_ref(),
        };
        waybar::write_unblocked(&files, self.state, &modules, desktop, access)
            .await
            .map(|_| ())
    }
}

/// The command that gives the user their own bar back.
fn back() -> String {
    super::apps::set_command(crate::registry::bar::BACKEND, "none")
}

/// The finding about an icon font the bar needs that isn't installed.
fn icon_font_finding(missing: &Missing, installer: Installer) -> Finding {
    Finding::new(
        Code::BarIconFontMissing,
        Severity::Warning,
        missing.describe(),
    )
    .with_install(&installer.install(&[missing.font.package()]))
}

/// The finding about waybar's systemd unit: a warning where it is enabled, with the command that
/// turns it off, since systemd's waybar is the bar then; a note where a drop-in for it is left
/// while nothing starts it (`starter`).
fn unit_finding(unit: &UnitFile, starter: &Starter) -> Option<Finding> {
    if unit.enabled.is_some() {
        return Some(
            Finding::new(
                Code::BarUnitEnabled,
                Severity::Warning,
                Text::new(msg!(
                    "waybar's systemd service {unit} is turned on, so systemd starts the bar at \
                     login."
                ))
                .text("unit", Text::data(crate::bar::unit::SERVICE)),
            )
            .with_hint(msg!(
                "To have sway start the bar of the Bar page instead, turn the service off with \
                 this command and reload sway:"
            ))
            .with_command(process::unit_commands(unit.enabled).change),
        );
    }
    let drop_in = unit
        .drop_in
        .as_ref()
        .filter(|_| !matches!(starter, Starter::Unit | Starter::UnitStart(_)))?;
    Some(Finding::new(
        Code::BarUnitDropIn,
        Severity::Ok,
        Text::new(msg!(
            "The drop-in folder {folder} of waybar's systemd service is left over. \
             Nothing uses it while the service is off, and you can remove it."
        ))
        .text("folder", Text::data(drop_in.display().to_string())),
    ))
}

/// The finding about a waybar that runs with another config than ours, with what to change where it
/// is started (`starter`). None is given for a unit that is enabled: [`unit_finding`] says how
/// to have sway start ours instead.
fn other_config_finding(unit: &UnitFile, starter: &Starter, files: &WaybarFiles) -> Finding {
    let finding = Finding::new(
        Code::BarRunning,
        Severity::Warning,
        msg!("waybar runs, but with another config than the one of Sway Things."),
    );
    if *starter == Starter::Unit && unit.enabled.is_some() {
        return finding;
    }
    if let Starter::SwaybarCommand(line) = starter {
        return finding.with_hint(
            Text::new(msg!(
                "Choose “Change…” on the Bar page. It shows the bar of Sway Things in \
             place of the bar block with swaybar_command waybar at {place}, without changing your \
             config."
            ))
            .text(
                "place",
                Text::data(format!("{}:{}", line.file.display(), line.line)),
            ),
        );
    }
    match (starter, process::handover(starter, files)) {
        (Starter::Unit | Starter::UnitStart(_), Some(lines)) => finding
            .with_hint(msg!(
                "Its systemd service starts it. Open a drop-in for the service with this command, \
                 write the lines below into it, then log in again:"
            ))
            .with_command(process::UNIT_EDIT)
            .with_line(lines),
        (_, Some(line)) => finding
            .with_hint(msg!("Write the line that starts it like this:"))
            .with_line(line),
        (_, None) => finding
            .with_hint(msg!("Start waybar with this command instead:"))
            .with_command(format!("waybar {}", process::arguments(files))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bar::process::Enabled;
    use crate::doctor::Snippet;

    #[test]
    fn an_enabled_unit_is_a_warning_with_the_command_that_turns_it_off() {
        for (enabled, command) in [
            (Enabled::ByUser, "systemctl --user disable --now"),
            (Enabled::ForAll, "systemctl --user mask --now"),
        ] {
            let unit = UnitFile {
                enabled: Some(enabled),
                drop_in: Some("/c/systemd/user/waybar.service.d".into()),
            };
            // Whether it runs already or not.
            for starter in [Starter::Nothing, Starter::Unit] {
                let finding = unit_finding(&unit, &starter).unwrap();
                assert_eq!(finding.code, Code::BarUnitEnabled);
                assert_eq!(finding.severity, Severity::Warning);
                let [Snippet::Command(shown)] = finding.snippets.as_slice() else {
                    panic!("{:?}", finding.snippets);
                };
                assert!(shown.starts_with(command), "{shown}");
            }
        }
    }

    #[test]
    fn a_drop_in_is_a_note_while_nothing_starts_the_unit() {
        let left = UnitFile {
            enabled: None,
            drop_in: Some("/c/systemd/user/waybar.service.d".into()),
        };
        let finding = unit_finding(&left, &Starter::Nothing).unwrap();
        assert_eq!(finding.code, Code::BarUnitDropIn);
        assert_eq!(finding.severity, Severity::Ok);
        let message = finding.message.english();
        assert!(
            message.contains("/c/systemd/user/waybar.service.d"),
            "{message}"
        );
        // The unit runs all the same: the drop-in is in use.
        assert_eq!(unit_finding(&left, &Starter::Unit), None);
        assert_eq!(unit_finding(&UnitFile::default(), &Starter::Nothing), None);
    }

    #[test]
    fn an_enabled_unit_has_one_remedy() {
        let files = WaybarFiles {
            dir: "/c/sway-things/waybar".into(),
        };
        let enabled = UnitFile {
            enabled: Some(Enabled::ForAll),
            drop_in: None,
        };
        // Turning the service off, which the finding about the unit says.
        let finding = other_config_finding(&enabled, &Starter::Unit, &files);
        assert_eq!(finding.severity, Severity::Warning);
        assert_eq!((finding.hint, finding.snippets), (None, Vec::new()));
        // A unit that only runs isn't told how to be turned off elsewhere.
        let finding = other_config_finding(&UnitFile::default(), &Starter::Unit, &files);
        let [Snippet::Command(edit), Snippet::Line(drop_in)] = finding.snippets.as_slice() else {
            panic!("{:?}", finding.snippets);
        };
        assert_eq!(edit, "systemctl --user edit waybar.service");
        assert!(drop_in.contains("ExecStart="), "{drop_in}");
    }
}
