// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Setting the default options of a print queue, for every user.
//!
//! A queue has its defaults in two places: in its driver file (PPD), which print dialogs and
//! `lp` read, and as options of the queue, which CUPS reports besides them. The driver's default
//! is changed; an option of the queue that was set for the same is then deleted, so the two never
//! contradict each other. Color or grayscale is the exception: CUPS only reports the option of the
//! queue for it, so that one is set as well.
//!
//! CUPS gets the changed driver file as a new driver. It starts the job it is printing over then,
//! so nothing is changed while the printer prints. That is checked right before the file is sent,
//! which leaves the moment until CUPS has taken it, and with cups-pk-helper the time until the
//! password is given. CUPS also forgets why the printer was stopped: a paused one is paused again.

use super::admin;
use super::cups::{ADMIN, CallError, Cups, READ_TIMEOUT, op, parse_printer, printer_attributes};
use super::ipp::{Value, tag};
use super::options::{COLOR_CHOICES, GRAY_CHOICES, OptionKind, Size, means, near};
use super::ppd::{Ppd, PpdError};
use super::{Error, Printer, PrinterState};
use crate::i18n::Text;
use crate::msg;

/// The longest line of a driver file cups-pk-helper reads as one: it would break a longer one
/// apart.
const HELPER_LINE: usize = 510;

/// The tag of an attribute to delete.
const DELETE: u8 = 0x16;

impl Cups {
    /// Makes `value`, one of the choices the printer `name` offers for `kind`, the default of the
    /// queue for every user.
    ///
    /// # Errors
    ///
    /// [`Error::Failed`] without changing anything if the printer is printing, doesn't offer
    /// `value`, or has a driver file that isn't as expected. Also if CUPS kept the earlier default,
    /// or if the driver has the new default and only an earlier one of the queue couldn't be
    /// replaced; the text says so. Else as any change.
    pub async fn set_option(&self, name: &str, kind: OptionKind, value: &str) -> Result<(), Error> {
        let printer = self.idle_printer(name).await?;
        let offered = printer.options.get(kind);
        if !offered.is_some_and(|offer| offer.choices.iter().any(|choice| choice == value)) {
            return Err(Error::Failed(PpdError::NoChoice.text()));
        }
        let mut repaused = Ok(());
        let file = self.driver_file(name).await?;
        if let Some(wanted) = read_choice(&file, kind, value)?
            && !wanted.is_default
        {
            self.send_driver(name, &file, &wanted).await?;
            if printer.paused() {
                repaused = self.pause(name).await;
            }
            let file = self.driver_file(name).await?;
            if !read_choice(&file, kind, value)?.is_some_and(|now| now.is_default) {
                return Err(Error::Failed(
                    msg!("CUPS kept the earlier default of the printer").into(),
                ));
            }
        }
        self.settle_queue(name, kind, value)
            .await
            .map_err(|error| {
                Error::Failed(
                    Text::new(msg!(
                        "The new default is saved, but some apps still use the earlier one. {error}"
                    ))
                    .text("error", error.text()),
                )
            })?;
        repaused.map_err(|error| {
            Error::Failed(
                Text::new(msg!(
                    "The new default is saved, but the printer may no longer show as paused. \
                     {error}"
                ))
                .text("error", error.text()),
            )
        })
    }

    /// The printer `name` as it is now.
    async fn printer(&self, name: &str) -> Result<Printer, Error> {
        let mut request = self.printer_request(op::GET_PRINTER_ATTRIBUTES, name);
        request.add(tag::OPERATION, "requested-attributes", printer_attributes());
        let response = self
            .call("/", request, READ_TIMEOUT)
            .await
            .map_err(Self::error)?;
        response
            .groups(tag::PRINTER)
            .find_map(|group| parse_printer(&group.attributes))
            .ok_or_else(|| Self::error(CallError::NotFound))
    }

    /// The printer `name`, unless it is printing.
    async fn idle_printer(&self, name: &str) -> Result<Printer, Error> {
        let printer = self.printer(name).await?;
        if printer.state == PrinterState::Processing {
            return Err(Error::Failed(
                msg!("The printer is printing. Change it when the printer is done.").into(),
            ));
        }
        Ok(printer)
    }

    /// The driver file of the printer `name`.
    async fn driver_file(&self, name: &str) -> Result<Vec<u8>, Error> {
        let request = self.printer_request(op::CUPS_GET_PPD, name);
        match self.call("/", request, READ_TIMEOUT).await {
            Ok(response) => Ok(response.data),
            Err(CallError::NotFound) => Err(Error::Failed(PpdError::NotPpd.text())),
            Err(error) => Err(Self::error(error)),
        }
    }

    /// Sends the driver file `file` of the printer `name` back with `wanted` as a default. Only
    /// the file goes with the request: what it leaves out (sharing, the login, the description,
    /// whether the printer takes jobs) stays.
    async fn send_driver(
        &self,
        name: &str,
        file: &[u8],
        wanted: &DriverChoice,
    ) -> Result<(), Error> {
        let ppd = Ppd::read(file).map_err(refused)?;
        let mut request = self.printer_request(op::CUPS_ADD_MODIFY_PRINTER, name);
        request.data = ppd
            .with_default(wanted.keyword, &wanted.choice)
            .map_err(refused)?;
        let fits_helper = ppd.longest_line() <= HELPER_LINE;
        self.idle_printer(name).await?;
        self.change(request, ADMIN, READ_TIMEOUT, || async move {
            if !fits_helper {
                return Err(Error::Failed(
                    Text::new(msg!(
                        "cups-pk-helper can't change the driver file of this printer. Ask to be \
                         added to the group “{group}”."
                    ))
                    .arg("group", admin::authorization().group),
                ));
            }
            self.idle_printer(name).await?;
            let values = [wanted.choice.as_str()];
            let args = (name, wanted.keyword, &values[..]);
            admin::call(&self.admin, "PrinterAddOption", &args).await
        })
        .await
    }

    /// Makes the queue's own default of `kind` agree with `value`, which the driver has.
    async fn settle_queue(&self, name: &str, kind: OptionKind, value: &str) -> Result<(), Error> {
        let agrees = |printer: &Printer| {
            let offer = printer.options.get(kind);
            offer.is_some_and(|offer| !offer.doubled && offer.default.as_deref() == Some(value))
        };
        if agrees(&self.printer(name).await?) {
            return Ok(());
        }
        let color = kind == OptionKind::Color;
        let mut request = self.printer_request(op::CUPS_ADD_MODIFY_PRINTER, name);
        request.add(
            tag::PRINTER,
            &kind.default_attribute(),
            vec![if color {
                Value::Keyword(value.to_owned())
            } else {
                Value::OutOfBand(DELETE)
            }],
        );
        self.change(request, ADMIN, READ_TIMEOUT, || async move {
            if color {
                let values = [value];
                let args = (name, kind.ipp(), &values[..]);
                admin::call(&self.admin, "PrinterAddOptionDefault", &args).await
            } else {
                let args = (name, kind.ipp());
                admin::call(&self.admin, "PrinterDeleteOptionDefault", &args).await
            }
        })
        .await?;
        if agrees(&self.printer(name).await?) {
            Ok(())
        } else {
            Err(Error::Failed(
                msg!("CUPS kept the earlier default of the printer").into(),
            ))
        }
    }
}

/// The error of a driver file that isn't changed.
fn refused(error: PpdError) -> Error {
    Error::Failed(error.text())
}

/// The driver's choice for `value` in the driver file `file`.
fn read_choice(file: &[u8], kind: OptionKind, value: &str) -> Result<Option<DriverChoice>, Error> {
    let ppd = Ppd::read(file).map_err(refused)?;
    driver_choice(&ppd, kind, value).map_err(refused)
}

/// The driver's option and choice for a value.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DriverChoice {
    /// The option (`Duplex`).
    keyword: &'static str,
    /// The choice (`DuplexNoTumble`).
    choice: String,
    /// Whether it is the default already.
    is_default: bool,
}

/// The driver's choice for the value `value` of `kind`; `None` if the driver doesn't have the
/// option at all.
///
/// # Errors
///
/// [`PpdError::NoChoice`] if the driver has the option, but no such choice, and
/// [`PpdError::BadDefault`] if its default can't be read.
fn driver_choice(
    ppd: &Ppd<'_>,
    kind: OptionKind,
    value: &str,
) -> Result<Option<DriverChoice>, PpdError> {
    let mut keywords = kind.keywords().iter().copied();
    let Some(keyword) = keywords.find(|keyword| ppd.choices(keyword).next().is_some()) else {
        return Ok(None);
    };
    let default = ppd.default(keyword)?;
    let fits = |choice: &str| means(kind, choice) == Some(value);
    let choice = match kind {
        OptionKind::Paper => paper_choice(ppd, value),
        // One that means the same stays: a driver may have several for color.
        _ if fits(default) => Some(default.to_owned()),
        OptionKind::Sides => ppd.choices(keyword).find(|c| fits(c)).map(str::to_owned),
        OptionKind::Color => COLOR_CHOICES
            .iter()
            .chain(&GRAY_CHOICES)
            .filter(|name| fits(name))
            .find_map(|name| ppd.choices(keyword).find(|c| c.eq_ignore_ascii_case(name)))
            .map(str::to_owned),
    };
    let choice = choice.ok_or(PpdError::NoChoice)?;
    Ok(Some(DriverChoice {
        keyword,
        is_default: choice == default,
        choice,
    }))
}

/// The driver's paper size for the IPP keyword `value`.
///
/// CUPS gives the first size with the measurements of a standard paper its standard name, and
/// another one (`A4.Borderless`) a name made from the driver's (`om_a-4.borderless_210x297mm`).
fn paper_choice(ppd: &Ppd<'_>, value: &str) -> Option<String> {
    let size = Size::of(value)?;
    let letters = |name: &str| -> String {
        let name = name.chars().filter(char::is_ascii_alphanumeric);
        name.map(|c| c.to_ascii_lowercase()).collect()
    };
    let close: Vec<_> = ppd
        .papers()
        .into_iter()
        .filter_map(|paper| Some((near(Some(paper.size), size.points())?, paper.choice)))
        .collect();
    let named = letters(size.name);
    if matches!(size.class, "om" | "oe")
        && let Some((_, choice)) = close.iter().find(|(_, choice)| letters(choice) == named)
    {
        return Some(choice.clone());
    }
    // The first of the closest ones.
    let (_, choice) = close
        .into_iter()
        .reduce(|best, next| if next.0 < best.0 { next } else { best })?;
    Some(choice)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::super::ipp::Message;
    use super::super::options::OptionKind::{Color, Paper, Sides};
    use super::super::ppd::{COLOR_MODEL, PAGE_SIZE};
    use super::super::stand_in::read_request;
    use super::super::{Bus, Endpoint, Loopback};
    use super::*;

    const EVERYWHERE: &str = include_str!("fixtures/everywhere.ppd");

    /// A CUPS with one printer, `Laser`, that keeps its driver file and options as the real one
    /// does (`scheduler/ipp.c` and `printers.c` of CUPS 2.4).
    #[allow(
        clippy::struct_excessive_bools,
        reason = "each is a way a CUPS can be, independent of the others"
    )]
    #[derive(Debug)]
    struct Fake {
        file: Vec<u8>,
        /// The options of the queue (`sides`).
        options: BTreeMap<String, String>,
        paused: bool,
        /// From which reading of the printer on it is printing.
        prints_from: usize,
        reads: usize,
        /// Whether the user may change printers.
        admin: bool,
        /// Whether it answers that it took a change, and keeps what it has.
        deaf: bool,
        /// Whether it refuses changes of the queue's options.
        refuses_options: bool,
        /// The changes it got.
        changes: Vec<Message>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Self {
                file: EVERYWHERE.into(),
                options: BTreeMap::new(),
                paused: false,
                prints_from: usize::MAX,
                reads: 0,
                admin: true,
                deaf: false,
                refuses_options: false,
                changes: Vec::new(),
            }
        }
    }

    impl Fake {
        fn answer(&mut self, request: Message) -> Message {
            let mut answer = Message::request(0, request.request_id);
            match request.code {
                op::GET_PRINTER_ATTRIBUTES => {
                    self.reads += 1;
                    self.describe(&mut answer);
                }
                op::CUPS_GET_PPD => answer.data.clone_from(&self.file),
                op::CUPS_ADD_MODIFY_PRINTER | op::PAUSE_PRINTER if !self.admin => {
                    answer.code = 0x0403;
                }
                op::PAUSE_PRINTER => self.paused = true,
                op::CUPS_ADD_MODIFY_PRINTER => {
                    let options: Vec<_> = request
                        .groups(tag::PRINTER)
                        .flat_map(|group| group.attributes.clone())
                        .collect();
                    if self.refuses_options && !options.is_empty() {
                        answer.code = 0x0500;
                    } else if !self.deaf {
                        for option in options {
                            let name = option.name.trim_end_matches("-default").to_owned();
                            match option.str() {
                                Some(value) => self.options.insert(name, value.to_owned()),
                                None => self.options.remove(&name),
                            };
                        }
                        if !request.data.is_empty() {
                            self.file.clone_from(&request.data);
                            self.paused = false;
                        }
                    }
                    self.changes.push(request);
                }
                _ => answer.code = 0x0501,
            }
            answer
        }

        /// The attributes of the printer.
        fn describe(&self, answer: &mut Message) {
            let ppd = Ppd::read(&self.file).unwrap();
            let sides = means(Sides, ppd.default("Duplex").unwrap()).unwrap();
            let media = match ppd.default(PAGE_SIZE).unwrap() {
                "A4" => "iso_a4_210x297mm",
                "Letter" => "na_letter_8.5x11in",
                _ => "om_a-4.borderless_210x297mm",
            };
            let state = match (self.reads >= self.prints_from, self.paused) {
                (true, _) => 4,
                (false, true) => 5,
                (false, false) => 3,
            };
            let reason = if self.paused { "paused" } else { "none" };
            let mut add = |name: &str, values: &[&str]| {
                let values = values.iter().map(|v| Value::Keyword((*v).to_owned()));
                answer.add(tag::PRINTER, name, values.collect());
            };
            add("printer-name", &["Laser"]);
            add("printer-state-reasons", &[reason]);
            for (name, value) in &self.options {
                add(&format!("{name}-default"), &[value.as_str()]);
            }
            if !self.options.contains_key("print-color-mode") {
                add("print-color-mode-default", &["color"]);
            }
            add("sides-default", &[sides]);
            add("media-default", &[media]);
            add("sides-supported", &["one-sided", "two-sided-long-edge"]);
            add(
                "media-supported",
                &["iso_a4_210x297mm", "na_letter_8.5x11in"],
            );
            add("print-color-mode-supported", &["monochrome", "color"]);
            answer.add(tag::PRINTER, "printer-state", vec![Value::Enum(state)]);
        }

        /// Sets an option of it; what came of it and how it is then.
        fn set(self, kind: OptionKind, value: &str) -> (Result<(), Error>, Self) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let fake = Arc::new(Mutex::new(self));
            let served = Arc::clone(&fake);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut writer = stream.unwrap();
                    let mut reader = BufReader::new(writer.try_clone().unwrap());
                    let Some(body) = read_request(&mut reader, &mut writer) else {
                        continue;
                    };
                    let request = Message::decode(&body).unwrap();
                    let answer = served.lock().unwrap().answer(request).encode();
                    write!(
                        writer,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                        answer.len()
                    )
                    .unwrap();
                    writer.write_all(&answer).unwrap();
                }
            });
            let cups = Cups::at(Endpoint::Loopback(Loopback::V4, port)).with_admin_bus(Bus::Off);
            let result = async_io::block_on(cups.set_option("Laser", kind, value));
            let after = std::mem::take(&mut *fake.lock().unwrap());
            (result, after)
        }

        fn default_of(&self, keyword: &str) -> String {
            let ppd = Ppd::read(&self.file).unwrap();
            ppd.default(keyword).unwrap().to_owned()
        }
    }

    fn option(name: &str, value: &str) -> BTreeMap<String, String> {
        BTreeMap::from([(name.to_owned(), value.to_owned())])
    }

    #[test]
    fn a_new_default_goes_into_the_driver_file_alone() {
        let (result, fake) = Fake::default().set(Sides, "two-sided-long-edge");
        result.unwrap();
        assert_eq!(fake.default_of("Duplex"), "DuplexNoTumble");
        assert_eq!(fake.changes.len(), 1);
        // Everything the request names would change: sharing, the login, the description.
        assert_eq!(fake.changes[0].groups(tag::PRINTER).count(), 0);
        let (result, fake) = Fake::default().set(Paper, "na_letter_8.5x11in");
        result.unwrap();
        assert_eq!(fake.default_of("PageRegion"), "Letter");
        assert_eq!(fake.changes.len(), 1);
        let (result, fake) = Fake::default().set(Paper, "iso_a4_210x297mm");
        result.unwrap();
        assert_eq!(fake.changes, [], "nothing to change");
    }

    #[test]
    fn color_is_an_option_of_the_queue_as_well() {
        let (result, fake) = Fake::default().set(Color, "monochrome");
        result.unwrap();
        assert_eq!(fake.default_of(COLOR_MODEL), "Gray");
        assert_eq!(fake.options, option("print-color-mode", "monochrome"));
        // A driver without the option.
        let file = EVERYWHERE.replace("ColorModel", "Other").into_bytes();
        let fake = Fake {
            file: file.clone(),
            ..Fake::default()
        };
        let (result, fake) = fake.set(Color, "monochrome");
        result.unwrap();
        assert_eq!(fake.options, option("print-color-mode", "monochrome"));
        assert_eq!(fake.file, file);
    }

    #[test]
    fn an_earlier_default_of_the_queue_goes_after_the_driver_has_the_new_one() {
        let earlier = option("sides", "one-sided");
        let fake = Fake {
            options: earlier.clone(),
            ..Fake::default()
        };
        let (result, fake) = fake.set(Sides, "two-sided-long-edge");
        result.unwrap();
        assert_eq!(fake.options, BTreeMap::new());
        assert_eq!(fake.changes[0].data, fake.file);
        assert_eq!(fake.changes[1].data, Vec::<u8>::new());

        // Only the first step works.
        let fake = Fake {
            options: earlier.clone(),
            refuses_options: true,
            ..Fake::default()
        };
        let (result, fake) = fake.set(Sides, "two-sided-long-edge");
        let error = result.unwrap_err().to_string();
        assert!(
            error.starts_with("The new default is saved, but"),
            "{error}"
        );
        assert_eq!(fake.default_of("Duplex"), "DuplexNoTumble");

        // The first one doesn't: the second isn't tried.
        let fake = Fake {
            options: earlier.clone(),
            deaf: true,
            ..Fake::default()
        };
        let (result, fake) = fake.set(Sides, "two-sided-long-edge");
        let error = result.unwrap_err().to_string();
        assert!(error.contains("kept the earlier default"), "{error}");
        assert_eq!(fake.options, earlier);
        assert_eq!(fake.changes.len(), 1);
    }

    #[test]
    fn a_printing_printer_is_left_alone() {
        // Before anything is read, and when it starts while the change is prepared.
        for prints_from in [1, 2] {
            let fake = Fake {
                prints_from,
                ..Fake::default()
            };
            let (result, fake) = fake.set(Sides, "two-sided-long-edge");
            let error = result.unwrap_err().to_string();
            assert!(error.starts_with("The printer is printing"), "{error}");
            assert_eq!(fake.reads, prints_from);
            assert_eq!(fake.changes, []);
        }
    }

    #[test]
    fn a_paused_printer_stays_paused() {
        let fake = Fake {
            paused: true,
            ..Fake::default()
        };
        let (result, fake) = fake.set(Sides, "two-sided-long-edge");
        result.unwrap();
        assert!(fake.paused);
    }

    #[test]
    fn what_cannot_be_changed_is_refused_without_a_change() {
        let refused = |fake: Fake, kind, value| {
            let (result, fake) = fake.set(kind, value);
            assert_eq!(fake.changes, []);
            result.unwrap_err()
        };
        // Not offered by the printer.
        refused(Fake::default(), Paper, "iso_a3_297x420mm");
        // Offered, and not in the driver file.
        let fake = Fake {
            file: EVERYWHERE
                .replace("Duplex DuplexNoTumble", "Duplex X")
                .into(),
            ..Fake::default()
        };
        refused(fake, Sides, "two-sided-long-edge");
        let fake = Fake {
            admin: false,
            ..Fake::default()
        };
        let error = refused(fake, Sides, "two-sided-long-edge");
        assert!(matches!(error, Error::NotAllowed(_)), "{error:?}");
        // cups-pk-helper would break the long line apart.
        let fake = Fake {
            admin: false,
            file: format!("{EVERYWHERE}*% {}\n", "x".repeat(HELPER_LINE)).into(),
            ..Fake::default()
        };
        let error = refused(fake, Sides, "two-sided-long-edge").to_string();
        assert!(error.starts_with("cups-pk-helper can't change"), "{error}");
    }

    #[test]
    fn a_value_is_found_in_the_driver_file() {
        let ppd = Ppd::read(EVERYWHERE.as_bytes()).unwrap();
        let choice = |kind, value| {
            driver_choice(&ppd, kind, value)
                .map(|choice| choice.map(|c| (c.keyword, c.choice, c.is_default)))
        };
        let some =
            |keyword, name: &str, is_default| Ok(Some((keyword, name.to_owned(), is_default)));
        assert_eq!(
            choice(Sides, "one-sided"),
            some("Duplex", "None", true),
            "off"
        );
        assert_eq!(
            choice(Sides, "two-sided-short-edge"),
            some("Duplex", "DuplexTumble", false)
        );
        assert_eq!(choice(Color, "color"), some(COLOR_MODEL, "RGB", true));
        assert_eq!(
            choice(Color, "monochrome"),
            some(COLOR_MODEL, "Gray", false)
        );
        assert_eq!(
            choice(Paper, "iso_a4_210x297mm"),
            some(PAGE_SIZE, "A4", true)
        );
        assert_eq!(
            choice(Paper, "na_letter_8.5x11in"),
            some(PAGE_SIZE, "Letter", false)
        );
        assert_eq!(
            choice(Paper, "om_a-4.borderless_210x297mm"),
            some(PAGE_SIZE, "A4.Borderless", false)
        );
        assert_eq!(
            choice(Paper, "iso_a3_297x420mm"),
            Err(PpdError::NoChoice),
            "a size the driver doesn't have"
        );
    }

    #[test]
    fn drivers_name_their_choices_differently() {
        let read = |text: &str, kind, value| {
            let text = format!("*PPD-Adobe: \"4.3\"\n{text}");
            let ppd = Ppd::read(text.as_bytes()).unwrap();
            driver_choice(&ppd, kind, value).map(|choice| choice.map(|c| (c.keyword, c.choice)))
        };
        let duplex =
            "*DefaultEFDuplex: False\n*EFDuplex False: \"\"\n*EFDuplex DuplexNoTumble: \"\"\n";
        assert_eq!(
            read(duplex, OptionKind::Sides, "two-sided-long-edge"),
            Ok(Some(("EFDuplex", "DuplexNoTumble".to_owned())))
        );
        // Another choice that is color as well stays.
        let color = "*DefaultColorModel: CMYK\n*ColorModel Gray: \"\"\n*ColorModel RGB: \"\"\n*ColorModel CMYK: \"\"\n";
        assert_eq!(
            read(color, OptionKind::Color, "color"),
            Ok(Some((COLOR_MODEL, "CMYK".to_owned())))
        );
        assert_eq!(read("", OptionKind::Color, "color"), Ok(None));
        assert_eq!(
            read(
                "*Duplex None: \"\"\n",
                OptionKind::Sides,
                "two-sided-long-edge"
            ),
            Err(PpdError::BadDefault)
        );
    }
}
