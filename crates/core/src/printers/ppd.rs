// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The driver file (PPD) of a print queue: the choices it has for a few options, and changing
//! which of them is the default.
//!
//! CUPS keeps a PPD even for a driverless printer, and print dialogs take their defaults from it.
//! The changed file goes back to CUPS as the printer's driver, so [`Ppd::with_default`] replaces
//! the values of the `*Default…` lines it is asked for and nothing else: no line is moved, added
//! or encoded anew, and bytes that aren't UTF-8 stay. A file that isn't as expected is refused
//! rather than guessed at. Its content comes from printers and drivers, so it is untrusted.

use std::ops::Range;

use crate::i18n::{Msg, Text};
use crate::msg;

/// The largest driver file that is read: those with every language of a large office printer are
/// about 1 MiB.
pub const MAX_SIZE: usize = 3 * 1024 * 1024;
/// The longest name of a choice: the specification allows 40 characters.
const MAX_CHOICE: usize = 127;

/// The paper size.
pub const PAGE_SIZE: &str = "PageSize";
/// The keywords that go with the paper size: each has a default of its own, which is the same.
const PAGE_SIZE_TOO: [&str; 3] = ["PageRegion", "ImageableArea", PAPER_DIMENSION];
/// The width and height of each paper size, in points.
const PAPER_DIMENSION: &str = "PaperDimension";
/// The names drivers have for two-sided printing, in the order CUPS looks for them.
pub const DUPLEX: [&str; 5] = [
    "Duplex",
    "EFDuplex",
    "EFDuplexing",
    "KD03Duplex",
    "JCLDuplex",
];
/// Color or grayscale.
pub const COLOR_MODEL: &str = "ColorModel";

/// Why a driver file isn't changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PpdError {
    /// It doesn't begin as a PPD does.
    NotPpd,
    /// It is larger than [`MAX_SIZE`].
    TooLarge,
    /// It has no such option or choice.
    NoChoice,
    /// It has no line with the default of the option, several, or one that can't be read.
    BadDefault,
}

impl PpdError {
    /// Why, to show.
    pub fn text(self) -> Text {
        let msg: Msg = match self {
            Self::NotPpd => msg!("The printer has no usable driver file"),
            Self::TooLarge => msg!("The printer's driver file is too large"),
            Self::NoChoice => msg!("The printer's driver file doesn't have this choice"),
            Self::BadDefault => msg!("The default in the printer's driver file can't be read"),
        };
        msg.into()
    }
}

/// A choice of an option.
#[derive(Debug)]
struct Entry {
    keyword: &'static str,
    choice: String,
    /// What the quoted value says, up to the end of the line.
    value: String,
}

/// A paper size a driver has.
#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    /// The name of the choice.
    pub choice: String,
    /// Its width and height in points.
    pub size: (f64, f64),
}

/// A driver file, taken apart as far as it is needed.
#[derive(Debug)]
pub struct Ppd<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry>,
    /// The lines with a default: the keyword and where the value is, if it can be read.
    defaults: Vec<(&'static str, Option<Range<usize>>)>,
    longest_line: usize,
}

impl<'a> Ppd<'a> {
    /// Takes `bytes` apart.
    ///
    /// # Errors
    ///
    /// [`PpdError::TooLarge`] or [`PpdError::NotPpd`].
    pub fn read(bytes: &'a [u8]) -> Result<Self, PpdError> {
        if bytes.len() > MAX_SIZE {
            return Err(PpdError::TooLarge);
        }
        if !bytes.starts_with(b"*PPD-Adobe") {
            return Err(PpdError::NotPpd);
        }
        let mut ppd = Self {
            bytes,
            entries: Vec::new(),
            defaults: Vec::new(),
            longest_line: 0,
        };
        let mut start = 0;
        let mut quoted = false;
        // A line ends with LF, CR LF or CR; the LF of a CR LF makes an empty line here.
        for line in bytes.split(|byte| matches!(byte, b'\n' | b'\r')) {
            ppd.longest_line = ppd.longest_line.max(line.len());
            ppd.line(line, start, &mut quoted);
            start += line.len() + 1;
        }
        Ok(ppd)
    }

    /// Reads `line`, which begins at `start`; `quoted` says whether it is inside a value that
    /// goes over several lines.
    fn line(&mut self, line: &[u8], start: usize, quoted: &mut bool) {
        if line.trim_ascii_end() == b"*End" {
            *quoted = false;
            return;
        }
        if !*quoted && line.starts_with(b"*%") {
            return;
        }
        let inside = *quoted;
        for byte in line {
            *quoted ^= *byte == b'"';
        }
        if inside {
            return;
        }
        let Some(rest) = line.strip_prefix(b"*") else {
            return;
        };
        let (keyword, rest) = token(rest);
        if let Some(of) = keyword.strip_prefix(b"Default") {
            if let Some(keyword) = known(of) {
                let value = default_value(rest).map(|(at, len)| {
                    let at = start + line.len() - rest.len() + at;
                    at..at + len
                });
                self.defaults.push((keyword, value));
            }
        } else if let Some(keyword) = known(keyword) {
            let (choice, value) = token(rest.trim_ascii_start());
            if let Some(choice) = plain(choice) {
                let value = value.split(|byte| *byte == b'"').nth(1).unwrap_or_default();
                self.entries.push(Entry {
                    keyword,
                    choice: choice.to_owned(),
                    value: String::from_utf8_lossy(value).into_owned(),
                });
            }
        }
    }

    /// The length of the longest line, in bytes.
    pub fn longest_line(&self) -> usize {
        self.longest_line
    }

    /// The names of the choices of `keyword`, in the driver's order.
    pub fn choices<'b>(&'b self, keyword: &'b str) -> impl Iterator<Item = &'b str> {
        self.entries
            .iter()
            .filter(move |entry| entry.keyword == keyword)
            .map(|entry| entry.choice.as_str())
    }

    /// The paper sizes with their measurements, in the driver's order.
    pub fn papers(&self) -> Vec<Paper> {
        let size = |choice: &str| {
            let entry = self
                .entries
                .iter()
                .find(|entry| entry.keyword == PAPER_DIMENSION && entry.choice == choice)?;
            let mut numbers = entry.value.split_whitespace().map(str::parse::<f64>);
            Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
        };
        self.choices(PAGE_SIZE)
            .filter_map(|choice| {
                Some(Paper {
                    choice: choice.to_owned(),
                    size: size(choice)?,
                })
            })
            .collect()
    }

    /// The choice of `keyword` that is the default.
    ///
    /// # Errors
    ///
    /// [`PpdError::BadDefault`] unless exactly one line says so.
    pub fn default(&self, keyword: &str) -> Result<&str, PpdError> {
        let at = self.default_at(keyword)?;
        self.bytes
            .get(at)
            .and_then(|value| std::str::from_utf8(value).ok())
            .ok_or(PpdError::BadDefault)
    }

    /// Where the default of `keyword` is.
    fn default_at(&self, keyword: &str) -> Result<Range<usize>, PpdError> {
        let mut lines = self.defaults.iter().filter(|(of, _)| *of == keyword);
        match (lines.next(), lines.next()) {
            (Some((_, Some(at))), None) => Ok(at.clone()),
            _ => Err(PpdError::BadDefault),
        }
    }

    /// The file with `choice` as the default of `keyword`; for the paper size, also of the
    /// keywords that go with it. Every byte outside of those values stays as it is.
    ///
    /// # Errors
    ///
    /// [`PpdError::NoChoice`] if the file doesn't have that choice, [`PpdError::BadDefault`]
    /// unless exactly one line has the default of each keyword.
    pub fn with_default(&self, keyword: &str, choice: &str) -> Result<Vec<u8>, PpdError> {
        let mut places = vec![self.place(keyword, choice)?];
        if keyword == PAGE_SIZE {
            for too in PAGE_SIZE_TOO {
                let mentioned = self.choices(too).next().is_some()
                    || self.defaults.iter().any(|(of, _)| *of == too);
                if mentioned {
                    places.push(self.place(too, choice)?);
                }
            }
        }
        places.sort_by_key(|place| place.start);
        let mut out = Vec::with_capacity(self.bytes.len() + places.len() * choice.len());
        let mut from = 0;
        for place in places {
            out.extend_from_slice(self.bytes.get(from..place.start).unwrap_or_default());
            out.extend_from_slice(choice.as_bytes());
            from = place.end;
        }
        out.extend_from_slice(self.bytes.get(from..).unwrap_or_default());
        Ok(out)
    }

    /// Where the default of `keyword` is, if `choice` is one of its choices.
    fn place(&self, keyword: &str, choice: &str) -> Result<Range<usize>, PpdError> {
        if !self.choices(keyword).any(|other| other == choice) {
            return Err(PpdError::NoChoice);
        }
        self.default_at(keyword)
    }
}

/// The keyword `name` is, if it is one of those needed.
fn known(name: &[u8]) -> Option<&'static str> {
    [PAGE_SIZE, COLOR_MODEL]
        .into_iter()
        .chain(PAGE_SIZE_TOO)
        .chain(DUPLEX)
        .find(|keyword| keyword.as_bytes() == name)
}

/// The start of `text` up to a colon, a slash or a space, and the rest.
fn token(text: &[u8]) -> (&[u8], &[u8]) {
    let end = text
        .iter()
        .position(|byte| matches!(byte, b':' | b'/') || byte.is_ascii_whitespace())
        .unwrap_or(text.len());
    text.split_at(end)
}

/// `name` as the name of a choice: printable ASCII without spaces or quotes.
fn plain(name: &[u8]) -> Option<&str> {
    let fine = |byte: &u8| byte.is_ascii_graphic() && *byte != b'"';
    if name.is_empty() || name.len() > MAX_CHOICE || !name.iter().all(fine) {
        return None;
    }
    std::str::from_utf8(name).ok()
}

/// Where the value is in `rest`, what follows the keyword of a default (`: A4`), and its length.
fn default_value(rest: &[u8]) -> Option<(usize, usize)> {
    let after = rest.trim_ascii_start().strip_prefix(b":")?;
    let value = after.trim_ascii_start();
    let at = rest.len() - value.len();
    let value = plain(value.trim_ascii_end())?;
    Some((at, value.len()))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// A driver file as CUPS makes it for a driverless printer, shortened.
    const EVERYWHERE: &str = include_str!("fixtures/everywhere.ppd");

    fn changed(text: &str, keyword: &str, choice: &str) -> Result<String, PpdError> {
        let bytes = Ppd::read(text.as_bytes())?.with_default(keyword, choice)?;
        Ok(String::from_utf8(bytes).unwrap())
    }

    /// The lines of `new` that differ from those of `old`.
    fn differences<'a>(old: &str, new: &'a str) -> Vec<&'a str> {
        assert_eq!(old.lines().count(), new.lines().count());
        old.lines()
            .zip(new.lines())
            .filter(|(old, new)| old != new)
            .map(|(_, new)| new)
            .collect()
    }

    #[test]
    fn choices_and_defaults_are_read() {
        let ppd = Ppd::read(EVERYWHERE.as_bytes()).unwrap();
        let duplex: Vec<_> = ppd.choices("Duplex").collect();
        assert_eq!(duplex, ["None", "DuplexNoTumble", "DuplexTumble"]);
        assert_eq!(ppd.default("Duplex"), Ok("None"));
        assert_eq!(ppd.default(COLOR_MODEL), Ok("RGB"));
        assert_eq!(ppd.default("JCLDuplex"), Err(PpdError::BadDefault));
        let papers = ppd.papers();
        assert_eq!(papers[0].choice, "A4");
        assert!((papers[0].size.0 - 595.275_59).abs() < 0.001);
        assert_eq!(papers.len(), 3);
    }

    #[test]
    fn only_the_lines_of_the_default_change() {
        let two_sided = changed(EVERYWHERE, "Duplex", "DuplexNoTumble").unwrap();
        assert_eq!(
            differences(EVERYWHERE, &two_sided),
            ["*DefaultDuplex: DuplexNoTumble"]
        );
        let letter = changed(EVERYWHERE, PAGE_SIZE, "Letter").unwrap();
        assert_eq!(
            differences(EVERYWHERE, &letter),
            [
                "*DefaultPageSize: Letter",
                "*DefaultPageRegion: Letter",
                "*DefaultImageableArea: Letter",
                "*DefaultPaperDimension: Letter",
            ]
        );
        assert_eq!(
            changed(&letter, PAGE_SIZE, "A4").unwrap(),
            EVERYWHERE,
            "changing it back gives the same file"
        );
    }

    #[test]
    fn line_ends_spaces_and_other_encodings_stay() {
        for end in ["\n", "\r\n", "\r"] {
            let text = [
                "*PPD-Adobe: \"4.3\"",
                "*DefaultDuplex :  None \t",
                "*Duplex None/Aus: \"\"",
                "*Duplex DuplexTumble/Kurz: \"\"",
            ]
            .join(end);
            let mut bytes = text.into_bytes();
            bytes.extend_from_slice(b"*De.Translation Duplex/R\xfcckseite: \"\"\0");
            let ppd = Ppd::read(&bytes).unwrap();
            let new = ppd.with_default("Duplex", "DuplexTumble").unwrap();
            let at = bytes.windows(4).position(|w| w == b"None").unwrap();
            let mut expected = bytes[..at].to_vec();
            expected.extend_from_slice(b"DuplexTumble");
            expected.extend_from_slice(&bytes[at + 4..]);
            assert_eq!(new, expected);
        }
    }

    #[test]
    fn a_file_that_is_not_as_expected_is_refused() {
        let refused = |from: &str, to: &str| {
            assert!(EVERYWHERE.contains(from), "{from}");
            changed(&EVERYWHERE.replacen(from, to, 1), "Duplex", "DuplexTumble")
        };
        let line = "*DefaultDuplex: None\n";
        assert_eq!(refused(line, ""), Err(PpdError::BadDefault));
        assert_eq!(
            refused(line, "*DefaultDuplex: None\n*DefaultDuplex: None\n"),
            Err(PpdError::BadDefault)
        );
        for bad in ["", "two words", "\"None\"", "N\u{f6}ne"] {
            let bad = format!("*DefaultDuplex: {bad}\n");
            assert_eq!(refused(line, &bad), Err(PpdError::BadDefault), "{bad}");
        }
        // One inside of a value that goes over several lines is no default.
        assert_eq!(
            refused(line, "*Code: \"\n*DefaultDuplex: None\n\"\n*End\n"),
            Err(PpdError::BadDefault)
        );
        assert_eq!(
            refused("*Duplex DuplexTumble", "*Duplex Other"),
            Err(PpdError::NoChoice)
        );
        // Every keyword of the paper size has to have the choice.
        let without = EVERYWHERE.replace("*PageRegion Letter", "*PageRegion Other");
        assert_eq!(
            changed(&without, PAGE_SIZE, "Letter"),
            Err(PpdError::NoChoice)
        );
        assert_eq!(
            changed(EVERYWHERE, "Duplex", "None\n*Evil: x"),
            Err(PpdError::NoChoice)
        );
        assert_eq!(Ppd::read(b"<html>").err(), Some(PpdError::NotPpd));
        assert_eq!(Ppd::read(b"").err(), Some(PpdError::NotPpd));
        let mut large = b"*PPD-Adobe".to_vec();
        large.resize(MAX_SIZE, b' ');
        assert!(Ppd::read(&large).is_ok());
        large.push(b' ');
        assert_eq!(Ppd::read(&large).err(), Some(PpdError::TooLarge));
    }

    /// Lines that may be anywhere in a driver file, as bytes.
    fn other_line() -> impl Strategy<Value = Vec<u8>> {
        prop_oneof![
            // Without a quote, which could open a value the default is then inside of, and not a
            // line that says something about two-sided printing.
            proptest::collection::vec(any::<u8>(), 0..60)
                .prop_map(|mut line| {
                    line.retain(|byte| !matches!(byte, b'"' | b'\n' | b'\r'));
                    line
                })
                .prop_filter("another option", |line| {
                    !line.starts_with(b"*Duplex") && !line.starts_with(b"*DefaultDuplex")
                }),
            Just(b"*Code: \"first\nsecond\"\n*End".to_vec()),
            Just(b"*DefaultResolution: 600dpi".to_vec()),
            Just(b"*%DefaultDuplex: None".to_vec()),
        ]
    }

    proptest! {
            #[test]
            fn everything_but_the_default_stays(
                before in proptest::collection::vec(other_line(), 0..12),
                after in proptest::collection::vec(other_line(), 0..12),
                end in prop_oneof![Just("\n"), Just("\r\n"), Just("\r")],
            ) {
                let end = end.as_bytes();
                let mut head = b"*PPD-Adobe: \"4.3\"".to_vec();
                head.extend_from_slice(end);
                for line in &before {
                    head.extend_from_slice(line);
                    head.extend_from_slice(end);
                }
                head.extend_from_slice(b"*DefaultDuplex: ");
                let mut tail = end.to_vec();
                tail.extend_from_slice(b"*Duplex None: \"\"");
                tail.extend_from_slice(end);
                tail.extend_from_slice(b"*Duplex DuplexTumble: \"\"");
                for line in &after {
                    tail.extend_from_slice(end);
                    tail.extend_from_slice(line);
                }
                let file = [&head[..], b"None", &tail].concat();
                let wanted = [&head[..], b"DuplexTumble", &tail].concat();
                let ppd = Ppd::read(&file).unwrap();
                prop_assert_eq!(ppd.default("Duplex"), Ok("None"));
                let new = ppd.with_default("Duplex", "DuplexTumble").unwrap();
                prop_assert_eq!(&new, &wanted);
                let back = Ppd::read(&new).unwrap().with_default("Duplex", "None").unwrap();
                prop_assert_eq!(back, file);
            }

            #[test]
            fn any_bytes_are_read_without_panicking(
                bytes in proptest::collection::vec(any::<u8>(), 0..512),
                cut in any::<prop::sample::Index>(),
            ) {
                let file = [b"*PPD-Adobe", &bytes[..]].concat();
                let ppd = Ppd::read(&file).unwrap();
                prop_assert!(ppd.longest_line() <= file.len());
                // A cut-off file gives a changed one only if the whole choice and default are there.
                let cut = &EVERYWHERE.as_bytes()[..cut.index(EVERYWHERE.len())];
                if let Ok(ppd) = Ppd::read(cut) {
                    for keyword in ["Duplex", PAGE_SIZE, COLOR_MODEL] {
                        for choice in ["DuplexTumble", "Letter", "Gray"] {
                            if let Ok(new) = ppd.with_default(keyword, choice) {
                                let new = Ppd::read(&new).unwrap();
    prop_assert_eq!(new.default(keyword), Ok(choice));
                            }
                        }
                    }
                }
            }
        }
}
