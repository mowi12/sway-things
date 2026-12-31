// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `doctor`: the core's checkup as text for people or JSON for scripts, and `--fix`.
//!
//! On a terminal, the text is colored and a spinner on stderr tells which check runs; see
//! [`Look`].

use crate::Stream;
use std::fmt;

use anstyle::{AnsiColor, Style};
use clap::Args;
use serde_json::{Value as Json, json};
use sway_things_core::doctor::report::{self, Line};
use sway_things_core::doctor::{Checkup, Diagnosis, Fix, FixError, Severity};
use sway_things_core::generate::{Outcome, Report, Validate};
use sway_things_core::helpers;
use sway_things_core::i18n::{Text, tr, trf};
use sway_things_core::msg;
use sway_things_core::system::{self, Details};

use crate::Exit;
use crate::spinner::Spinner;

/// The options of `doctor`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Args)]
pub struct DoctorArgs {
    /// Write the generated files that are missing or out of date. Never touches your own files
    #[arg(long)]
    pub fix: bool,
    /// With --fix, also replace generated files that were changed outside Sway Things
    #[arg(long, requires = "fix")]
    pub overwrite: bool,
    /// Print JSON for scripts
    #[arg(long)]
    pub json: bool,
}

/// What `--fix` did.
enum Fixed {
    /// Nothing could be fixed; `edited` if only files changed outside are left, which need
    /// `--overwrite`.
    Nothing { edited: bool },
    /// The include line is missing, so nothing is written.
    ReadOnly,
    /// The files were written, as far as sway accepted them.
    Done(Report),
    /// The files couldn't be written.
    Failed(FixError),
}

impl Fixed {
    /// The outcome as an id for scripts.
    fn id(&self) -> &'static str {
        match self {
            Self::Nothing { .. } => "nothing",
            Self::ReadOnly => "read_only",
            Self::Done(_) => "done",
            Self::Failed(_) => "failed",
        }
    }

    /// What happened, in a sentence, unless it is said per file.
    fn message(&self) -> Option<Text> {
        let text = match self {
            Self::Nothing { edited: true } => msg!(
                "Only generated files that were changed outside Sway Things are left. Add \
                 --overwrite to replace them."
            )
            .into(),
            Self::Nothing { edited: false } => msg!("Nothing for --fix to do.").into(),
            Self::ReadOnly => msg!(
                "Nothing was written, because Sway Things is read-only until your config includes \
                 its files."
            )
            .into(),
            Self::Done(_) => return None,
            Self::Failed(error) => {
                Text::new(msg!("The generated files couldn't be written: {error}."))
                    .text("error", error.text())
            }
        };
        Some(text)
    }
}

/// How the text report looks. The default is plain text without a spinner, as for a pipe.
#[derive(Debug, Default)]
pub struct Look {
    /// Color the headings, the status words, the summary and the commands, and dim paths,
    /// details and hints, with the 16 standard ANSI colors. Never for `--json`.
    pub color: bool,
    /// Tells which check runs, until the report is printed.
    pub spinner: Spinner,
}

/// Checks the setup of `checkup`, fixes what `args` asks for, and reports to `out` as plain text
/// or JSON, after the system details `system`, if given. Exits with [`Exit::Failure`] if the fix failed, [`Exit::Problems`] if a problem is
/// left, and [`Exit::Ok`] otherwise: warnings don't count.
pub async fn doctor<V: Validate>(
    checkup: &Checkup<'_, V>,
    system: Option<&Details>,
    args: &DoctorArgs,
    out: &mut Stream<'_>,
) -> Exit {
    doctor_with(checkup, system, args, out, &Look::default()).await
}

/// [`doctor`], with the text report as `look` says.
pub async fn doctor_with<V: Validate>(
    checkup: &Checkup<'_, V>,
    system: Option<&Details>,
    args: &DoctorArgs,
    out: &mut Stream<'_>,
    look: &Look,
) -> Exit {
    let spinner = &look.spinner;
    let fixed = if args.fix {
        Some(fix(checkup, args.overwrite, spinner).await)
    } else {
        None
    };
    let diagnosis = checkup
        .diagnose_with(|step| spinner.say(report::step_text(step)))
        .await;
    spinner.clear();
    if args.json {
        writeln!(out, "{}", json(&diagnosis, fixed.as_ref(), checkup, system));
    } else {
        let paint = Paint { color: look.color };
        if let Some(system) = system {
            system_text(system, paint, out);
        }
        text(&diagnosis, fixed.as_ref(), checkup, args, paint, out);
    }
    if matches!(fixed, Some(Fixed::Failed(_))) {
        Exit::Failure
    } else if diagnosis.severity() == Severity::Problem {
        Exit::Problems
    } else {
        Exit::Ok
    }
}

async fn fix<V: Validate>(checkup: &Checkup<'_, V>, overwrite: bool, spinner: &Spinner) -> Fixed {
    let before = checkup
        .diagnose_with(|step| spinner.say(report::step_text(step)))
        .await;
    if !before.can_fix(overwrite) {
        return Fixed::Nothing {
            edited: before.can_fix(true),
        };
    }
    let Ok(access) = checkup.status.write_access() else {
        return Fixed::ReadOnly;
    };
    spinner.say(tr(msg!(
        "Writing the generated files and validating them with sway…"
    )));
    match checkup.fix(overwrite, &access).await {
        Ok(report) => Fixed::Done(report),
        Err(error) => Fixed::Failed(error),
    }
}

/// Section headings.
const HEADING: Style = Style::new().bold();
/// Paths, details and hints: worth less attention than the message.
const DIM: Style = Style::new().dimmed();
/// A command to run.
const COMMAND: Style = AnsiColor::Cyan.on_default();

/// The style of a status word.
fn severity_style(severity: Severity) -> Style {
    match severity {
        Severity::Ok => AnsiColor::Green.on_default(),
        Severity::Warning => AnsiColor::Yellow.on_default(),
        Severity::Problem => AnsiColor::Red.on_default(),
    }
}

/// Styles text with ANSI escape codes, or leaves it as it is.
#[derive(Debug, Clone, Copy)]
struct Paint {
    color: bool,
}

impl Paint {
    fn paint(self, style: Style, text: &str) -> Painted<'_> {
        Painted {
            style: if self.color { style } else { Style::new() },
            text,
        }
    }
}

/// Text in a style; the plain style and empty text add no escape codes.
struct Painted<'a> {
    style: Style,
    text: &'a str,
}

impl fmt::Display for Painted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.text.is_empty() {
            return Ok(());
        }
        write!(
            f,
            "{}{}{}",
            self.style.render(),
            self.text,
            self.style.render_reset()
        )
    }
}

/// The system details, under their heading, then a blank line.
fn system_text(system: &Details, paint: Paint, out: &mut Stream<'_>) {
    write_lines(&report::system_lines(system), paint, out);
}

/// The system details for scripts: a value or `null` each, the hardware (the displays and the
/// input devices `null` without a session), whether each tool is installed, and the command that
/// installs each missing one the distribution packages.
fn system_json(system: &Details) -> Json {
    let look = &system.helpers;
    let tools: serde_json::Map<String, Json> = helpers::all()
        .map(|helper| (helper.name.to_owned(), Json::Bool(look.has(helper))))
        .collect();
    let install: serde_json::Map<String, Json> = helpers::all()
        .filter(|helper| !look.has(helper))
        .filter_map(|helper| {
            let install = look.installer.install(&[helper.package]);
            let command = install.snippet()?.text().to_owned();
            Some((helper.name.to_owned(), Json::String(command)))
        })
        .collect();
    let gpus: Vec<Json> = system
        .gpus
        .iter()
        .map(|gpu| {
            json!({
                "vendor": gpu.vendor,
                "model": gpu.model,
                "ids": gpu.ids,
                "driver": gpu.driver,
                "drives_displays": gpu.drives_displays,
            })
        })
        .collect();
    let displays = system.displays.as_ref().map(|displays| {
        displays
            .iter()
            .map(|display| {
                json!({
                    "connector": display.connector,
                    "name": display.name,
                    "mode": display.mode,
                    "scale": display.scale,
                    "active": display.active,
                })
            })
            .collect::<Vec<_>>()
    });
    let inputs = system.inputs.as_ref().map(|inputs| {
        inputs
            .iter()
            .map(|input| json!({"name": input.name, "kinds": input.kinds, "ids": input.ids}))
            .collect::<Vec<_>>()
    });
    json!({
        "sway_things": system::SWAY_THINGS_VERSION,
        "compositor": system.compositor.map(|compositor| compositor.to_string()),
        "gtk": system.gtk,
        "distribution": system.distribution,
        "network_manager": system.network_manager,
        "sound_server": system.sound_server,
        "upower": system.upower,
        "cups": system.cups,
        "cups_pk_helper": system.cups_pk_helper,
        "kernel": system.kernel,
        "gpus": gpus,
        "displays": displays,
        "inputs": inputs,
        "tools": tools,
        "install": install,
    })
}

fn text<V>(
    diagnosis: &Diagnosis,
    fixed: Option<&Fixed>,
    checkup: &Checkup<'_, V>,
    args: &DoctorArgs,
    paint: Paint,
    out: &mut Stream<'_>,
) {
    let indent = report::indent();
    if let Some(fixed) = fixed {
        // TRANSLATORS: The heading of what `sway-things doctor --fix` did.
        writeln!(out, "{}", paint.paint(HEADING, tr(msg!("Fix"))));
        if let Some(message) = fixed.message() {
            writeln!(out, "  {}", message.translated());
        }
        if let Fixed::Done(report) = fixed {
            for (file, outcome) in report {
                let path = checkup.locations.path(*file);
                let line = match outcome {
                    Outcome::Written => {
                        let path = path.display().to_string();
                        trf(msg!("wrote {file}"), &[("file", &paint.paint(DIM, &path))])
                    }
                    Outcome::Unchanged | Outcome::NotCreated => continue,
                    _ => outcome.problem(*file).map_or_else(
                        || file.file_name().to_owned(),
                        |problem| problem.translated(),
                    ),
                };
                writeln!(out, "  {line}");
                if let Outcome::Invalid(lines) = outcome {
                    for invalid in lines {
                        let invalid = crate::output::invalid_line(invalid);
                        writeln!(out, "{indent}{}", paint.paint(DIM, &invalid));
                    }
                }
            }
        }
        writeln!(out);
    }

    write_lines(&report::findings_lines(diagnosis, !args.fix), paint, out);
}

/// `lines` with their styles, as `paint` says.
fn write_lines(lines: &[Line], paint: Paint, out: &mut Stream<'_>) {
    for line in lines {
        let text: String = line
            .iter()
            .map(|span| paint.paint(style_of(span.style), &span.text).to_string())
            .collect();
        writeln!(out, "{text}");
    }
}

/// How a piece of the report looks on a terminal.
fn style_of(style: report::Style) -> Style {
    match style {
        report::Style::Plain => Style::new(),
        report::Style::Heading => HEADING,
        report::Style::Dim => DIM,
        report::Style::Command => COMMAND,
        report::Style::Status(severity) => severity_style(severity),
        report::Style::Summary(Severity::Ok) => AnsiColor::Green.on_default().bold(),
        report::Style::Summary(Severity::Warning) => AnsiColor::Yellow.on_default().bold(),
        report::Style::Summary(Severity::Problem) => AnsiColor::Red.on_default().bold(),
    }
}

fn json<V>(
    diagnosis: &Diagnosis,
    fixed: Option<&Fixed>,
    checkup: &Checkup<'_, V>,
    system: Option<&Details>,
) -> Json {
    let findings: Vec<Json> = diagnosis
        .findings()
        .iter()
        .map(|finding| {
            json!({
                "section": finding.section().id(),
                "code": finding.code.id(),
                "status": finding.severity.id(),
                "message": finding.message.english(),
                "details": finding.details.iter().map(Text::english).collect::<Vec<_>>(),
                "hint": finding.hint.as_ref().map(Text::english),
                "copy": finding
                    .snippets
                    .iter()
                    .map(|snippet| json!({"kind": snippet.id(), "text": snippet.text()}))
                    .collect::<Vec<_>>(),
                "file": finding.file.as_ref().map(|file| file.display().to_string()),
                "line": finding.line,
                "key": finding.key,
                "device": finding.device,
                "fix": finding.fix.map(Fix::id),
            })
        })
        .collect();
    let fix = fixed.map(|fixed| {
        let files: Vec<Json> = match fixed {
            Fixed::Done(report) => report
                .iter()
                .map(|(file, outcome)| {
                    let errors: Vec<String> = match outcome {
                        Outcome::Invalid(lines) => {
                            lines.iter().map(crate::output::invalid_line).collect()
                        }
                        _ => Vec::new(),
                    };
                    json!({
                        "file": checkup.locations.path(*file).display().to_string(),
                        "outcome": outcome_id(outcome),
                        "errors": errors,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        json!({
            "result": fixed.id(),
            "message": fixed.message().as_ref().map(Text::english),
            "files": files,
        })
    });
    json!({
        "system": system.map(system_json),
        "status": diagnosis.severity().id(),
        "problems": diagnosis.count(Severity::Problem),
        "warnings": diagnosis.count(Severity::Warning),
        "findings": findings,
        "fix": fix,
    })
}

fn outcome_id(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Written => "written",
        Outcome::Unchanged => "unchanged",
        Outcome::NotCreated => "not_created",
        Outcome::EditedOutside { .. } => "edited_outside",
        Outcome::Foreign => "foreign",
        Outcome::Invalid(_) => "invalid",
    }
}
