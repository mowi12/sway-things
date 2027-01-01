// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The options a print queue has a default for: the paper size, two-sided printing, and color or
//! grayscale. What CUPS reports about them, their names, the driver's choice for each, and what
//! the user set for themselves in an `lpoptions` file, which many apps use instead.

use std::path::{Path, PathBuf};

use super::clean;
use super::ipp::Attribute;
use super::ppd::{COLOR_MODEL, DUPLEX, PAGE_SIZE};
use crate::i18n::{Msg, Text};
use crate::msg;

/// The most choices of an option that are read: far more than any printer has paper sizes.
const MAX_CHOICES: usize = 500;

/// An option with a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    /// The paper size (`media`).
    Paper,
    /// Two-sided printing (`sides`).
    Sides,
    /// Color or grayscale (`print-color-mode`).
    Color,
}

impl OptionKind {
    /// Every option, in the order they show.
    pub const ALL: [Self; 3] = [Self::Paper, Self::Sides, Self::Color];

    /// Its name in IPP.
    pub fn ipp(self) -> &'static str {
        match self {
            Self::Paper => "media",
            Self::Sides => "sides",
            Self::Color => "print-color-mode",
        }
    }

    /// The attribute with its default.
    pub(super) fn default_attribute(self) -> String {
        format!("{}-default", self.ipp())
    }

    /// What it is called.
    pub fn title(self) -> Msg {
        match self {
            Self::Paper => msg!("Paper size"),
            Self::Sides => msg!("Two-sided"),
            Self::Color => msg!("Color"),
        }
    }

    /// The names the driver files have for it.
    pub(super) fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::Paper => &[PAGE_SIZE],
            Self::Sides => &DUPLEX,
            Self::Color => &[COLOR_MODEL],
        }
    }
}

/// What a printer offers for an option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The values, IPP keywords, in the order to show them.
    pub choices: Vec<String>,
    /// The value that is the default, if it is one of them.
    pub default: Option<String>,
    /// Whether CUPS reports a default set for the queue besides the one of its driver.
    pub doubled: bool,
}

/// What a printer offers for each option; nothing for a queue without a driver file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    paper: Option<Offer>,
    sides: Option<Offer>,
    color: Option<Offer>,
}

impl Options {
    /// Reads them from the attributes of a printer.
    pub(super) fn from_attributes(attributes: &[Attribute]) -> Self {
        let offer = |kind| offer(attributes, kind);
        Self {
            paper: offer(OptionKind::Paper),
            sides: offer(OptionKind::Sides),
            color: offer(OptionKind::Color),
        }
    }

    /// What the printer offers for `kind`, if it says so.
    pub fn get(&self, kind: OptionKind) -> Option<&Offer> {
        match kind {
            OptionKind::Paper => self.paper.as_ref(),
            OptionKind::Sides => self.sides.as_ref(),
            OptionKind::Color => self.color.as_ref(),
        }
    }
}

/// The attributes [`Options::from_attributes`] reads.
pub(super) const ATTRIBUTES: [&str; 6] = [
    "media-supported",
    "media-default",
    "sides-supported",
    "sides-default",
    "print-color-mode-supported",
    "print-color-mode-default",
];

/// The values of `sides`, in the order to show them.
const SIDES: [&str; 3] = ["one-sided", "two-sided-long-edge", "two-sided-short-edge"];
/// The values of `print-color-mode` that are offered: CUPS reports no others for a queue with a
/// driver file.
const COLORS: [&str; 2] = ["color", "monochrome"];
/// The paper sizes that come first.
const COMMON: [&str; 5] = [
    "iso_a4_210x297mm",
    "na_letter_8.5x11in",
    "iso_a5_148x210mm",
    "iso_a6_105x148mm",
    "na_legal_8.5x14in",
];

fn offer(attributes: &[Attribute], kind: OptionKind) -> Option<Offer> {
    let named = |name: String| attributes.iter().filter(move |attr| attr.name == name);
    let supported = named(format!("{}-supported", kind.ipp())).next()?;
    let mut offered: Vec<&str> = Vec::new();
    for value in supported.strs().take(MAX_CHOICES) {
        if clean(value) == value && !offered.contains(&value) {
            offered.push(value);
        }
    }
    let fixed = |order: &[&str]| -> Vec<String> {
        let offered = order.iter().filter(|value| offered.contains(value));
        offered.map(|value| (*value).to_owned()).collect()
    };
    let choices = match kind {
        OptionKind::Sides => fixed(&SIDES),
        OptionKind::Color => fixed(&COLORS),
        OptionKind::Paper => {
            let mut papers = fixed(&COMMON);
            let others = offered
                .iter()
                .filter(|value| !COMMON.contains(value) && Size::of(value).is_some());
            papers.extend(others.map(|value| (*value).to_owned()));
            papers
        }
    };
    if choices.is_empty() {
        return None;
    }
    // A default set for the queue itself comes before the one of the driver file, which print
    // dialogs and `lp` use: the last one counts.
    let defaults = named(kind.default_attribute());
    let default = defaults
        .clone()
        .next_back()
        .and_then(Attribute::str)
        .and_then(|value| choices.iter().find(|choice| *choice == value))
        .cloned();
    Some(Offer {
        doubled: defaults.count() > 1,
        choices,
        default,
    })
}

/// The measurements in a self-describing paper name (PWG 5101.1: `iso_a4_210x297mm`).
pub(super) struct Size<'a> {
    /// Who named it (`iso`, `na`, `om`, …).
    pub(super) class: &'a str,
    /// Its name there.
    pub(super) name: &'a str,
    width: &'a str,
    height: &'a str,
    inches: bool,
}

impl<'a> Size<'a> {
    /// The measurements of `keyword`; `None` for the limits of custom sizes, which are no sizes.
    pub(super) fn of(keyword: &'a str) -> Option<Self> {
        let mut parts = keyword.split('_');
        let (class, name, size) = (parts.next()?, parts.next()?, parts.next()?);
        if class == "custom" {
            return None;
        }
        let (size, inches) = match size.strip_suffix("in") {
            Some(size) => (size, true),
            None => (size.strip_suffix("mm")?, false),
        };
        let (width, height) = size.split_once('x')?;
        let number = |text: &str| {
            let plain = text.chars().all(|c| c.is_ascii_digit() || c == '.');
            plain && text.parse::<f64>().is_ok_and(|n| n > 0.0 && n < 1e5)
        };
        (number(width) && number(height)).then_some(Self {
            class,
            name,
            width,
            height,
            inches,
        })
    }

    /// Its width and height in points.
    pub(super) fn points(&self) -> Option<(f64, f64)> {
        let unit = if self.inches { 72.0 } else { 72.0 / 25.4 };
        let points = |text: &str| text.parse::<f64>().ok().map(|n| n * unit);
        Some((points(self.width)?, points(self.height)?))
    }

    /// The name people know it by, if it has one.
    fn known(&self) -> Option<Text> {
        let numbered = |letter: char| {
            let number = self.name.strip_prefix(letter)?;
            let fine = matches!(number.len(), 1 | 2) && number.bytes().all(|b| b.is_ascii_digit());
            fine.then(|| format!("{}{number}", letter.to_ascii_uppercase()))
        };
        let envelope = |name: &str| Text::new(msg!("Envelope {name}")).arg("name", name);
        Some(match (self.class, self.name) {
            ("iso", "dl") => envelope("DL"),
            ("iso", _) => {
                if let Some(name) = numbered('a') {
                    Text::data(name)
                } else if let Some(name) = numbered('b') {
                    Text::data(format!("{name} (ISO)"))
                } else {
                    envelope(&numbered('c')?)
                }
            }
            ("jis", _) => Text::data(format!("{} (JIS)", numbered('b')?)),
            ("na", "letter") => msg!("Letter").into(),
            ("na", "legal") => msg!("Legal").into(),
            ("na", "ledger") => msg!("Tabloid").into(),
            ("na", "executive") => msg!("Executive").into(),
            ("na", "invoice") => msg!("Statement").into(),
            ("na", "number-10") => envelope("#10"),
            ("na", "monarch") => envelope("Monarch"),
            ("jpn", "hagaki") => msg!("Postcard").into(),
            _ => return None,
        })
    }

    /// Its measurements in words.
    fn measurements(&self) -> Text {
        let msg = if self.inches {
            // TRANSLATORS: A paper size in inches, such as 4 × 6 in.
            msg!("{width} × {height} in")
        } else {
            msg!("{width} × {height} mm")
        };
        Text::new(msg)
            .arg("width", self.width)
            .arg("height", self.height)
    }
}

/// The name of each of the values `choices` of `kind`, to show.
pub fn labels(kind: OptionKind, choices: &[String]) -> Vec<Text> {
    let labels: Vec<Text> = choices.iter().map(|value| label(kind, value)).collect();
    let shown: Vec<String> = labels.iter().map(Text::english).collect();
    // Two sizes that read the same, such as one for another tray: the printer's own names tell
    // them apart.
    labels
        .into_iter()
        .zip(choices)
        .zip(&shown)
        .map(|((label, value), text)| {
            let twins = shown.iter().filter(|other| *other == text).count() > 1;
            match Size::of(value) {
                Some(size) if twins && size.known().is_none() => {
                    Text::join(vec![label, Text::data(size.name)], " · ")
                }
                _ => label,
            }
        })
        .collect()
}

/// The name of the value `value` of `kind`.
fn label(kind: OptionKind, value: &str) -> Text {
    let msg: Msg = match (kind, value) {
        // TRANSLATORS: Two-sided printing is off.
        (OptionKind::Sides, "one-sided") => msg!("Off"),
        // TRANSLATORS: Two-sided printing with pages that turn like those of a book.
        (OptionKind::Sides, "two-sided-long-edge") => msg!("Long edge"),
        // TRANSLATORS: Two-sided printing with pages that turn like those of a wall calendar.
        (OptionKind::Sides, "two-sided-short-edge") => msg!("Short edge"),
        (OptionKind::Color, "color") => msg!("Color"),
        (OptionKind::Color, "monochrome") => msg!("Grayscale"),
        (OptionKind::Paper, _) => return paper_label(value),
        _ => return Text::data(clean(value)),
    };
    msg.into()
}

fn paper_label(value: &str) -> Text {
    let Some(size) = Size::of(value) else {
        return Text::data(clean(value));
    };
    if let Some(known) = size.known() {
        return known;
    }
    if size.name.contains("borderless") {
        // CUPS names such a size after the driver's choice, with the measurements of the paper.
        let same = COMMON.iter().filter_map(|common| Size::of(common));
        let paper = same
            .filter(|common| near(common.points(), size.points()).is_some())
            .find_map(|common| common.known())
            .unwrap_or_else(|| size.measurements());
        return Text::new(msg!("{paper}, borderless")).text("paper", paper);
    }
    size.measurements()
}

/// How far two sizes are apart, if it is at most the 5 points CUPS and Adobe forgive.
pub(super) fn near(one: Option<(f64, f64)>, other: Option<(f64, f64)>) -> Option<f64> {
    let (one, other) = (one?, other?);
    let (width, height) = ((one.0 - other.0).abs(), (one.1 - other.1).abs());
    (width <= 5.0 && height <= 5.0).then_some(width + height)
}

/// The value the driver's choice `choice` of `kind` means, by the names CUPS knows. For two-sided
/// printing, a few old drivers have others (`LongEdge`), which CUPS reports as `one-sided` once
/// they are the default: they aren't set, as the result couldn't be shown.
pub(super) fn means(kind: OptionKind, choice: &str) -> Option<&'static str> {
    let is = |names: &[&str]| names.iter().any(|name| name.eq_ignore_ascii_case(choice));
    match kind {
        OptionKind::Sides if is(&["None", "False"]) => Some(SIDES[0]),
        OptionKind::Sides if is(&["DuplexNoTumble"]) => Some(SIDES[1]),
        OptionKind::Sides if is(&["DuplexTumble"]) => Some(SIDES[2]),
        OptionKind::Color if is(&COLOR_CHOICES) => Some(COLORS[0]),
        OptionKind::Color if is(&GRAY_CHOICES) => Some(COLORS[1]),
        _ => None,
    }
}

/// The names of color in driver files, best first.
pub(super) const COLOR_CHOICES: [&str; 6] = [
    "RGB",
    "CMYK",
    "Color",
    "DeviceRGB",
    "DeviceCMYK",
    "AdobeRGB",
];
/// The names of grayscale in driver files, best first. CUPS takes the first three as
/// `monochrome` by itself.
pub(super) const GRAY_CHOICES: [&str; 8] = [
    "Gray",
    "DeviceGray",
    "FastGray",
    "Grayscale",
    "KGray",
    "Black",
    "Mono",
    "Gray16",
];
/// What the user set for themselves, or `/etc/cups/lpoptions` sets for everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Own {
    printer: String,
    kind: OptionKind,
    value: String,
    file: &'static str,
}

/// The options set in the `lpoptions` files, which many apps use instead of the printer's
/// defaults. The files are only read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnOptions(Vec<Own>);

/// The user's own file, as it is shown.
const OWN_FILE: &str = "~/.cups/lpoptions";
/// The file for every user.
const SYSTEM_FILE: &str = "/etc/cups/lpoptions";

impl OwnOptions {
    /// Reads `~/.cups/lpoptions` and `/etc/cups/lpoptions`.
    pub fn read() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let own = home.map(|home| home.join(".cups/lpoptions"));
        let mut options = Self::default();
        // The user's file wins.
        for (path, file) in [
            (own.as_deref(), OWN_FILE),
            (Some(Path::new(SYSTEM_FILE)), SYSTEM_FILE),
        ] {
            if let Some(text) = path.and_then(|path| std::fs::read_to_string(path).ok()) {
                options.add(&text, file);
            }
        }
        options
    }

    /// Adds what `text` of the file shown as `file` says.
    fn add(&mut self, text: &str, file: &'static str) {
        for line in text.lines() {
            let mut words = words(line).into_iter();
            if !matches!(words.next().as_deref(), Some("Default" | "Dest")) {
                continue;
            }
            // `Name/instance` is a variant of the printer, which only some apps show.
            let Some(printer) = words.next().filter(|name| !name.contains('/')) else {
                continue;
            };
            for word in words {
                let Some((name, value)) = word.split_once('=') else {
                    continue;
                };
                let kind = OptionKind::ALL.into_iter().find(|kind| {
                    name == kind.ipp() || kind.keywords().contains(&name) || {
                        *kind == OptionKind::Paper && name == "PageRegion"
                    }
                });
                if let Some(kind) = kind {
                    self.0.push(Own {
                        printer: printer.clone(),
                        kind,
                        value: clean(value),
                        file,
                    });
                }
            }
        }
    }

    /// What is set for `kind` of the printer `name` and differs from its default `default`: the
    /// value to show, and the file it is in.
    pub fn instead_of(
        &self,
        name: &str,
        kind: OptionKind,
        default: Option<&str>,
    ) -> Option<(Text, &'static str)> {
        let own = self
            .0
            .iter()
            .find(|own| own.kind == kind && own.printer.eq_ignore_ascii_case(name))?;
        let value = means(kind, &own.value).unwrap_or(&own.value);
        let same = default.is_some_and(|default| {
            // `media` may also say `A4`, or add a tray: `iso_a4_210x297mm,tray-1`.
            let value = value.split(',').next().unwrap_or_default();
            value.eq_ignore_ascii_case(default)
                || kind == OptionKind::Paper
                    && paper_label(default).english().eq_ignore_ascii_case(value)
        });
        (!same).then(|| (label(kind, value), own.file))
    }
}

/// The words of a line of an `lpoptions` file: a value may be in quotes, and a backslash takes the
/// next character as it is.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (_, '\\') => word.extend(chars.next()),
            (Some(open), c) if c == open => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            (_, c) => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::super::ipp::Value;
    use super::OptionKind::{Color, Paper, Sides};
    use super::*;

    fn attr(name: &str, values: &[&str]) -> Attribute {
        Attribute {
            name: name.to_owned(),
            values: values
                .iter()
                .map(|value| Value::Keyword((*value).to_owned()))
                .collect(),
        }
    }

    fn names(kind: OptionKind, choices: &[&str]) -> Vec<String> {
        let choices: Vec<String> = choices.iter().map(|c| (*c).to_owned()).collect();
        labels(kind, &choices).iter().map(Text::english).collect()
    }

    #[test]
    fn what_a_printer_offers_is_read_with_its_defaults() {
        let options = Options::from_attributes(&[
            attr("sides-default", &["two-sided-long-edge"]),
            attr("media-default", &["iso_a4_210x297mm"]),
            attr(
                "media-supported",
                &[
                    "om_small-photo_100x150mm",
                    "na_letter_8.5x11in",
                    "custom_min_76.2x127mm",
                    "custom_max_215.9x355.6mm",
                    "iso_a4_210x297mm",
                    "iso_a4_210x297mm",
                    "unknown",
                    "iso_a4\u{1b}_1x1mm",
                ],
            ),
            attr("sides-supported", &["two-sided-long-edge", "one-sided"]),
            attr("sides-default", &["one-sided"]),
            attr("print-color-mode-supported", &["monochrome", "color"]),
            attr("print-color-mode-default", &["auto"]),
        ]);
        let paper = options.get(OptionKind::Paper).unwrap();
        assert_eq!(
            paper.choices,
            [
                "iso_a4_210x297mm",
                "na_letter_8.5x11in",
                "om_small-photo_100x150mm"
            ]
        );
        assert_eq!(paper.default.as_deref(), Some("iso_a4_210x297mm"));
        assert!(!paper.doubled);
        // The queue's own default comes first, the one of the driver file counts.
        let sides = options.get(OptionKind::Sides).unwrap();
        assert_eq!(sides.choices, ["one-sided", "two-sided-long-edge"]);
        assert_eq!(sides.default.as_deref(), Some("one-sided"));
        assert!(sides.doubled);
        let color = options.get(OptionKind::Color).unwrap();
        assert_eq!(color.choices, ["color", "monochrome"]);
        assert_eq!(color.default, None);
    }

    #[test]
    fn a_printer_that_reports_nothing_offers_nothing() {
        assert_eq!(Options::from_attributes(&[]), Options::default());
        let options = Options::from_attributes(&[
            attr("media-supported", &["unknown"]),
            attr("sides-default", &["one-sided"]),
        ]);
        assert_eq!(options, Options::default());
    }

    #[test]
    fn values_have_names() {
        assert_eq!(
            names(
                OptionKind::Paper,
                &[
                    "iso_a4_210x297mm",
                    "na_letter_8.5x11in",
                    "jis_b5_182x257mm",
                    "iso_b5_176x250mm",
                    "iso_c5_162x229mm",
                    "na_number-10_4.125x9.5in",
                    "na_index-4x6_4x6in",
                    "om_a-4.borderless_210x297mm",
                    "om_small-photo_100x150mm",
                    "om_x.borderless_100x150mm",
                ]
            ),
            [
                "A4",
                "Letter",
                "B5 (JIS)",
                "B5 (ISO)",
                "Envelope C5",
                "Envelope #10",
                "4 × 6 in",
                "A4, borderless",
                "100 × 150 mm",
                "100 × 150 mm, borderless",
            ]
        );
        assert_eq!(
            names(
                OptionKind::Paper,
                &["om_tray-one_90x90mm", "om_tray-two_90x90mm"]
            ),
            ["90 × 90 mm · tray-one", "90 × 90 mm · tray-two"]
        );
        assert_eq!(names(OptionKind::Sides, &SIDES)[1], "Long edge");
        assert_eq!(names(OptionKind::Color, &COLORS), ["Color", "Grayscale"]);
    }

    #[test]
    fn the_users_own_options_are_found() {
        let mut own = OwnOptions::default();
        own.add(
            "Dest Office/draft sides=two-sided-short-edge\n\
             Default Office printer-info='The sides=x printer' sides=two-sided-long-edge media=A4\n\
             Dest Hall ColorModel=Gray copies=2\n",
            OWN_FILE,
        );
        own.add(
            "Dest Hall ColorModel=RGB PageSize=Letter.Odd\n",
            SYSTEM_FILE,
        );
        let instead = |name: &str, kind, default: &str| {
            own.instead_of(name, kind, Some(default))
                .map(|(value, file)| (value.english(), file))
        };
        assert_eq!(
            instead("office", Sides, "one-sided"),
            Some(("Long edge".to_owned(), OWN_FILE))
        );
        assert_eq!(instead("Office", Sides, "two-sided-long-edge"), None);
        assert_eq!(instead("Office", Paper, "iso_a4_210x297mm"), None);
        assert_eq!(
            instead("Office", Paper, "na_letter_8.5x11in"),
            Some(("A4".to_owned(), OWN_FILE))
        );
        assert_eq!(
            instead("Hall", Color, "color"),
            Some(("Grayscale".to_owned(), OWN_FILE))
        );
        assert_eq!(
            instead("Hall", Paper, "iso_a4_210x297mm"),
            Some(("Letter.Odd".to_owned(), SYSTEM_FILE))
        );
        assert_eq!(instead("Other", Color, "color"), None);
    }
}
