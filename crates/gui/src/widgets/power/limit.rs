// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dialog that changes a battery's charge limit: where charging stops and where it starts
//! again, and the command that sets them for the user to run in a terminal.
//!
//! Sway Things can't write the kernel's thresholds (they are root's), so the dialog only builds
//! the command ([`sway_things_core::power::limit`]) and shows it with _Copy_; the page reads the
//! limit again when the dialog closes.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::power::{ChargeLimit, LIMIT_FILE, limit};

use crate::i18n::{msg, tr, trf};
use crate::style;

/// Where charging stops by default, when the kernel has no limit.
const DEFAULT_END: u8 = 80;
/// Where it starts again by default.
const DEFAULT_START: u8 = 75;

/// Opens the dialog over `parent` for the battery whose power supply is `supply`, with its
/// `limit`; `closed` runs when it closes.
pub fn open(
    parent: Option<&gtk::Window>,
    supply: &str,
    limit: &ChargeLimit,
    closed: impl Fn() + 'static,
) -> gtk::Window {
    let (window, content) = crate::widgets::region::dialog(parent, tr(msg!("Charge limit")), false);
    window.set_default_width(560);

    let intro = text(&trf(
        msg!(
            "Sway Things can't change the system's charge limit itself. Run the command below \
             in a terminal: it writes {file}, which sets the limit now and at every start."
        ),
        &[("file", &LIMIT_FILE)],
    ));
    content.append(&intro);

    let (start_now, end_now) = if limit.enabled {
        (limit.start, limit.end)
    } else {
        (None, None)
    };
    let end = spin(
        50,
        100,
        end_now.unwrap_or(DEFAULT_END),
        tr(msg!("Stop charging at")),
    );
    let start = spin(
        1,
        99,
        start_now.unwrap_or(DEFAULT_START),
        tr(msg!("Start charging again below")),
    );
    content.append(&fields(&end, &start));

    if let Some(warning) = others_warning(limit) {
        content.append(&warning);
    }

    let command = Command::new();
    content.append(&command.root);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_margin_top(8);
    buttons.set_halign(gtk::Align::End);
    let remove = gtk::ToggleButton::with_label(tr(msg!("Remove Limit")));
    remove.set_visible(limit.ours());
    remove.set_tooltip_text(Some(tr(msg!(
        "The command removes the file instead and lets the battery charge fully"
    ))));
    let close = gtk::Button::with_label(tr(msg!("Close")));
    buttons.append(&remove);
    buttons.append(&close);
    content.append(&buttons);
    window.set_default_widget(Some(&close));

    let now = (start_now, end_now);
    let supply = supply.to_owned();
    let update = Rc::new(glib::clone!(
        #[weak]
        start,
        #[weak]
        end,
        #[weak]
        remove,
        #[strong]
        command,
        move || {
            let built = if remove.is_active() {
                limit::remove_command(&supply)
            } else {
                limit::set_command(&supply, now, value(&start), value(&end))
            };
            command.show(built.map_err(|error| error.translated()));
            start.set_sensitive(!remove.is_active());
            end.set_sensitive(!remove.is_active());
        }
    ));
    for button in [&start, &end] {
        let update = Rc::clone(&update);
        button.connect_value_changed(move |_| update());
    }
    let toggled = Rc::clone(&update);
    remove.connect_toggled(move |_| toggled());
    update();

    close.connect_clicked(glib::clone!(
        #[weak]
        window,
        move |_| window.close()
    ));
    window.connect_close_request(move |_| {
        closed();
        glib::Propagation::Proceed
    });
    window.present();
    window
}

/// The fields of the limits, each with its name and the percent sign.
fn fields(end: &gtk::SpinButton, start: &gtk::SpinButton) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(12);
    for (row, (title, button)) in [
        (tr(msg!("Stop charging at")), end),
        (tr(msg!("Start charging again below")), start),
    ]
    .into_iter()
    .enumerate()
    {
        let label = gtk::Label::new(Some(title));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        let row = i32::try_from(row).unwrap_or(0);
        grid.attach(&label, 0, row, 1, 1);
        grid.attach(button, 1, row, 1, 1);
        grid.attach(&gtk::Label::new(Some("%")), 2, row, 1, 1);
    }
    grid
}

/// The warning about the other files that set the limit; `None` without any.
fn others_warning(limit: &ChargeLimit) -> Option<gtk::Label> {
    let others: Vec<String> = limit
        .others()
        .map(|file| file.display().to_string())
        .collect();
    if others.is_empty() {
        return None;
    }
    let warning = text(&trf(
        msg!(
            "{files} sets the limit too. Remove it, or both are applied at every start and the \
             last one wins."
        ),
        &[("files", &others.join(", "))],
    ));
    warning.add_css_class("warning");
    Some(warning)
}

/// A wrapped label for the text of the dialog.
fn text(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(60);
    label
}

/// A field for a percentage from `min` to `max`, at `value`, named `name` for screen readers.
fn spin(min: u8, max: u8, value: u8, name: &str) -> gtk::SpinButton {
    let button = gtk::SpinButton::with_range(f64::from(min), f64::from(max), 1.0);
    button.set_value(f64::from(value.clamp(min, max)));
    button.set_numeric(true);
    button.set_valign(gtk::Align::Center);
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// The percentage in `button`.
fn value(button: &gtk::SpinButton) -> u8 {
    u8::try_from(button.value_as_int().clamp(0, 100)).unwrap_or(0)
}

/// The command to run, with _Copy_, or why there is none.
#[derive(Clone)]
struct Command {
    root: gtk::Box,
    line: gtk::Label,
    copy: gtk::Button,
    error: gtk::Label,
    copied: Rc<RefCell<String>>,
}

impl Command {
    fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let line = gtk::Label::new(None);
        line.set_xalign(0.0);
        line.set_hexpand(true);
        line.set_wrap(true);
        line.set_wrap_mode(gtk::pango::WrapMode::Char);
        line.set_selectable(true);
        line.add_css_class("monospace");
        let copy = gtk::Button::with_label(tr(msg!("Copy")));
        copy.set_valign(gtk::Align::Center);
        copy.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Copy the command"
        )))]);
        row.append(&line);
        row.append(&copy);
        let error = gtk::Label::new(None);
        error.set_xalign(0.0);
        error.set_wrap(true);
        error.add_css_class("error");
        error.set_visible(false);
        root.append(&row);
        root.append(&error);
        let copied: Rc<RefCell<String>> = Rc::default();
        let text = Rc::clone(&copied);
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&text.borrow());
            button.set_label(tr(msg!("Copied")));
        });
        Self {
            root,
            line,
            copy,
            error,
            copied,
        }
    }

    /// Shows `command`, or why there is none.
    fn show(&self, command: Result<String, String>) {
        match command {
            Ok(command) => {
                self.line.set_text(&command);
                self.line.remove_css_class(style::DIM);
                command.clone_into(&mut self.copied.borrow_mut());
                self.copy.set_sensitive(true);
                self.error.set_visible(false);
            }
            Err(why) => {
                self.line.add_css_class(style::DIM);
                self.copy.set_sensitive(false);
                self.error.set_text(&why);
                self.error.set_visible(true);
            }
        }
        self.copy.set_label(tr(msg!("Copy")));
    }
}
