// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The checkup as text: the system details, the findings section by section and the summary,
//! the same for `sway-things doctor` and the app's _Copy Report_.
//!
//! Each [`Line`] is a list of [`Span`]s with a [`Style`] that says what the text is (a heading, a
//! status word, a path, a command), not how it looks: the command line colors them on a
//! terminal, and [`plain`] joins them for the clipboard.

use std::path::Path;

use super::{Diagnosis, Finding, Fix, Section, Severity, Step};
use crate::i18n::{Msg, MsgPlural, ntrf, tr, trf};
use crate::system::{self, Details};
use crate::{msg, msg_plural};

/// What a piece of the report is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Text without anything special.
    Plain,
    /// A heading: the system details or a section of the findings.
    Heading,
    /// Worth less attention than the message: paths, details, hints.
    Dim,
    /// A command to run.
    Command,
    /// The status word before a finding.
    Status(Severity),
    /// A count of the summary, or _Everything is fine._ with [`Severity::Ok`].
    Summary(Severity),
}

/// A piece of text in a [`Style`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// What it is.
    pub style: Style,
    /// The text.
    pub text: String,
}

impl Span {
    fn new(style: Style, text: impl Into<String>) -> Self {
        Self {
            style,
            text: text.into(),
        }
    }
}

/// One line of the report; without spans, an empty line.
pub type Line = Vec<Span>;

/// The text of `lines`, one per line, each ending in a line break.
pub fn plain(lines: &[Line]) -> String {
    let mut text = String::new();
    for line in lines {
        for span in line {
            text.push_str(&span.text);
        }
        text.push('\n');
    }
    text
}

/// The status word of `severity`, padded to the width of the longest.
pub fn status_word(severity: Severity) -> String {
    let word = |severity| {
        tr(match severity {
            // TRANSLATORS: A status word of `sway-things doctor`, in a column before each finding.
            Severity::Ok => msg!("ok"),
            // TRANSLATORS: A status word of `sway-things doctor`, in a column before each finding.
            Severity::Warning => msg!("warning"),
            // TRANSLATORS: A status word of `sway-things doctor`, in a column before each finding.
            Severity::Problem => msg!("problem"),
        })
    };
    let width = [Severity::Ok, Severity::Warning, Severity::Problem]
        .into_iter()
        .map(|severity| word(severity).chars().count())
        .max()
        .unwrap_or_default();
    format!("{:width$}", word(severity))
}

/// What is being done while `step` runs, for a spinner.
pub fn step_text(step: Step) -> String {
    match step {
        Step::Section(Section::Compositor) => tr(msg!("Checking the compositor…")).to_owned(),
        Step::Section(Section::Config) => tr(msg!("Checking your sway config…")).to_owned(),
        Step::Section(Section::Settings) => tr(msg!("Checking the settings files…")).to_owned(),
        Step::Section(Section::Generated) => tr(msg!("Checking the generated files…")).to_owned(),
        Step::Validate(file) => trf(
            msg!("Validating {file} with sway…"),
            &[("file", &file.file_name())],
        ),
        Step::Section(Section::Conflicts) => {
            tr(msg!("Comparing your config with the stored settings…")).to_owned()
        }
        Step::Section(Section::Apps) => {
            tr(msg!("Checking the default apps and what starts at login…")).to_owned()
        }
        Step::Section(Section::Scanners) => tr(msg!("Checking what scanners need…")).to_owned(),
        Step::Section(Section::Environment) => {
            tr(msg!("Checking the environment and the portals…")).to_owned()
        }
    }
}

/// The indent of the lines below a finding's first: past its status word.
pub fn indent() -> String {
    " ".repeat(2 + status_word(Severity::Ok).chars().count() + 2)
}

/// The system details under their heading, a group heading each, then an empty line.
pub fn system_lines(details: &Details) -> Vec<Line> {
    let mut lines = vec![vec![Span::new(Style::Heading, tr(system::heading()))]];
    for group in details.groups() {
        lines.push(vec![Span::new(
            Style::Plain,
            format!("  {}", tr(group.title)),
        )]);
        for line in group.lines {
            lines.push(vec![Span::new(
                Style::Plain,
                format!(
                    "    {}: {}",
                    line.label.translated(),
                    line.value.text().translated()
                ),
            )]);
        }
    }
    lines.push(Line::new());
    lines
}

/// The findings section by section, an empty line, the summary and, with `fix_hint`, how to have
/// `doctor --fix` write the generated files again when it can.
pub fn findings_lines(diagnosis: &Diagnosis, fix_hint: bool) -> Vec<Line> {
    let indent = indent();
    let mut lines = Vec::new();
    for section in Section::ALL {
        let findings: Vec<&Finding> = diagnosis
            .findings()
            .iter()
            .filter(|finding| finding.section() == section)
            .collect();
        if findings.is_empty() {
            continue;
        }
        if !lines.is_empty() {
            lines.push(Line::new());
        }
        lines.push(vec![Span::new(Style::Heading, tr(section.title()))]);
        for finding in findings {
            finding_lines(finding, &indent, &mut lines);
        }
    }
    lines.push(Line::new());
    lines.push(summary(diagnosis));
    if fix_hint && diagnosis.can_fix(true) {
        lines.push(placed(
            tr(msg!("Run `{command}` to write the generated files again.")),
            Style::Plain,
            Span::new(Style::Command, "sway-things doctor --fix"),
        ));
    }
    lines
}

/// The last line of the report: how many problems and warnings there are.
pub fn summary(diagnosis: &Diagnosis) -> Line {
    let problems = diagnosis.count(Severity::Problem);
    let warnings = diagnosis.count(Severity::Warning);
    if problems == 0 && warnings == 0 {
        return vec![Span::new(
            Style::Summary(Severity::Ok),
            tr(msg!("Everything is fine.")),
        )];
    }
    let counted = |count: usize, none: Msg, some: MsgPlural, severity: Severity| {
        if count == 0 {
            Span::new(Style::Plain, tr(none))
        } else {
            Span::new(
                Style::Summary(severity),
                ntrf(some, count, &[("count", &count)]),
            )
        }
    };
    let problems = counted(
        problems,
        msg!("no problems"),
        msg_plural!("{count} problem", "{count} problems"),
        Severity::Problem,
    );
    let warnings = counted(
        warnings,
        msg!("no warnings"),
        msg_plural!("{count} warning", "{count} warnings"),
        Severity::Warning,
    );
    // TRANSLATORS: The summary of `sway-things doctor`: "2 problems, no warnings."
    let template = tr(msg!("{problems}, {warnings}."));
    let mut line = Line::new();
    let mut rest = template;
    loop {
        let next = [("{problems}", &problems), ("{warnings}", &warnings)]
            .into_iter()
            .filter_map(|(name, span)| rest.find(name).map(|at| (at, name, span)))
            .min_by_key(|(at, _, _)| *at);
        let Some((at, name, span)) = next else { break };
        push_text(&mut line, Style::Plain, &rest[..at]);
        line.push(span.clone());
        rest = &rest[at + name.len()..];
    }
    push_text(&mut line, Style::Plain, rest);
    line
}

/// The lines of one finding: its status word and message, then the rest of the message, the
/// details, the hint with what it says to run or to write, and the command that fixes it, indented.
fn finding_lines(finding: &Finding, indent: &str, lines: &mut Vec<Line>) {
    let message = finding.message.translated();
    let mut rest = message.lines();
    let status = status_word(finding.severity);
    let (word, padding) = status.split_at(status.trim_end().len());
    let mut first = vec![
        Span::new(Style::Plain, "  "),
        Span::new(Style::Status(finding.severity), word),
        Span::new(Style::Plain, format!("{padding}  ")),
    ];
    first.extend(with_path(
        rest.next().unwrap_or_default(),
        finding.file.as_deref(),
    ));
    lines.push(first);
    for line in rest {
        lines.push(indented(indent, line, Style::Plain));
    }
    for detail in &finding.details {
        lines.push(indented(
            &format!("{indent}  "),
            &detail.translated(),
            Style::Dim,
        ));
    }
    if let Some(hint) = &finding.hint {
        for line in hint.translated().lines() {
            lines.push(indented(indent, line, Style::Dim));
        }
    }
    for snippet in &finding.snippets {
        for line in snippet.text().lines() {
            lines.push(indented(&format!("{indent}  "), line, Style::Command));
        }
    }
    let (command, text) = match finding.fix {
        // TRANSLATORS: Before a command that fixes a finding of `sway-things doctor`.
        Some(Fix::Regenerate) => ("sway-things doctor --fix", msg!("Fix: {command}")),
        Some(Fix::Overwrite) => (
            "sway-things doctor --fix --overwrite",
            msg!("Fix: {command}. Your changes to the file are lost."),
        ),
        None => return,
    };
    let mut line = vec![Span::new(Style::Plain, indent)];
    line.extend(placed(
        tr(text),
        Style::Dim,
        Span::new(Style::Command, command),
    ));
    lines.push(line);
}

/// `line` after `indent`, in `style`; an empty line stays empty.
fn indented(indent: &str, line: &str, style: Style) -> Line {
    if line.is_empty() {
        return Line::new();
    }
    vec![Span::new(Style::Plain, indent), Span::new(style, line)]
}

/// `text` in `style` with `{command}` replaced by `command`.
fn placed(text: &str, style: Style, command: Span) -> Line {
    let mut line = Line::new();
    match text.split_once("{command}") {
        Some((before, after)) => {
            push_text(&mut line, style, before);
            line.push(command);
            push_text(&mut line, style, after);
        }
        None => push_text(&mut line, style, text),
    }
    line
}

/// `text` with every mention of `file` dimmed, with the line number after it, if any.
fn with_path(text: &str, file: Option<&Path>) -> Line {
    let mut line = Line::new();
    let path = file
        .map(|file| file.display().to_string())
        .unwrap_or_default();
    if path.is_empty() {
        push_text(&mut line, Style::Plain, text);
        return line;
    }
    let mut rest = text;
    while let Some(start) = rest.find(&path) {
        let after = &rest[start + path.len()..];
        let digits = after.strip_prefix(':').map_or(0, |number| {
            number.bytes().take_while(u8::is_ascii_digit).count()
        });
        let end = start + path.len() + if digits > 0 { 1 + digits } else { 0 };
        push_text(&mut line, Style::Plain, &rest[..start]);
        push_text(&mut line, Style::Dim, &rest[start..end]);
        rest = &rest[end..];
    }
    push_text(&mut line, Style::Plain, rest);
    line
}

/// Adds `text` in `style` to `line`, unless it is empty.
fn push_text(line: &mut Line, style: Style, text: &str) {
    if !text.is_empty() {
        // Names of devices and lines of files can hold escape codes.
        let text: String = text
            .chars()
            .map(|char| if char.is_control() { '\u{fffd}' } else { char })
            .collect();
        line.push(Span::new(style, text));
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Style, findings_lines, plain, summary};
    use crate::doctor::{Code, Diagnosis, Finding, Fix, Severity};
    use crate::i18n::Text;

    fn diagnosis(findings: Vec<Finding>) -> Diagnosis {
        Diagnosis { findings }
    }

    #[test]
    fn the_summary_counts_problems_and_warnings() {
        let fine = diagnosis(vec![Finding::new(
            Code::Session,
            Severity::Ok,
            Text::data("sway 1.12 runs in this session."),
        )]);
        assert_eq!(plain(&[summary(&fine)]), "Everything is fine.\n");
        let found = diagnosis(vec![
            Finding::new(Code::FileMissing, Severity::Problem, Text::data("a")),
            Finding::new(Code::FileMissing, Severity::Problem, Text::data("b")),
        ]);
        let line = summary(&found);
        assert_eq!(
            plain(std::slice::from_ref(&line)),
            "2 problems, no warnings.\n"
        );
        assert_eq!(line[0].style, Style::Summary(Severity::Problem));
    }

    #[test]
    fn a_finding_has_its_status_its_dimmed_path_and_its_fix() {
        let file = PathBuf::from("/home/u/.config/sway/sway-things/10-input.conf");
        let finding = Finding::new(
            Code::FileOutOfDate,
            Severity::Problem,
            Text::data(format!("{}:3 is out of date.", file.display())),
        )
        .in_file(&file)
        .with_hint(Text::data("Write it again."))
        .fixed_by(Some(Fix::Regenerate));
        let lines = findings_lines(&diagnosis(vec![finding]), true);
        assert_eq!(
            plain(&lines),
            "Generated files\n\
             \x20 problem  /home/u/.config/sway/sway-things/10-input.conf:3 is out of date.\n\
             \x20          Write it again.\n\
             \x20          Fix: sway-things doctor --fix\n\
             \n\
             1 problem, no warnings.\n\
             Run `sway-things doctor --fix` to write the generated files again.\n"
        );
        let first = &lines[1];
        assert!(
            first
                .iter()
                .any(|span| span.style == Style::Status(Severity::Problem))
        );
        assert!(
            first
                .iter()
                .any(|span| span.style == Style::Dim && span.text.ends_with("10-input.conf:3"))
        );
    }
}
