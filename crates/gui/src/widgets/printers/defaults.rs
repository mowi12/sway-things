// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The _Defaults_ of a printer in its details: the paper size, two-sided printing, and color or
//! grayscale, a drop-down each with what the printer offers. A choice is saved at once, for every
//! user. An option the printer has one value for shows it as text, and one it doesn't report
//! has no row; without any, the section is gone.
//!
//! While the printer prints, the rows are locked: CUPS would start the job over.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use sway_things_core::printers::{Offer, OptionKind, OwnOptions, Printer, PrinterState, labels};
use sway_things_ui::Busy;

use super::details::fact_name;
use crate::i18n::{Text, msg, tr};
use crate::widgets::fields;
use crate::widgets::list::{heading, hint, set_hint, set_rich_hint};
use crate::widgets::problem::Problem;

/// From how many choices on the list has a search field.
const SEARCHED: usize = 10;

/// The section.
#[derive(Debug)]
pub(super) struct Defaults {
    root: gtk::Box,
    hint: gtk::Label,
    rows: [Rc<Row>; 3],
}

/// The row of an option.
#[derive(Debug)]
struct Row {
    kind: OptionKind,
    name: gtk::Label,
    /// Everything beside the name.
    beside: gtk::Box,
    /// The choices, with the ring that turns while one is saved.
    line: gtk::Box,
    labels: gtk::StringList,
    dropdown: gtk::DropDown,
    busy: Busy,
    /// The value, if there is only one.
    only: gtk::Label,
    /// What the user set for themselves instead.
    note: gtk::Label,
    trouble: Problem,
    /// The values behind the labels.
    choices: RefCell<Vec<String>>,
    /// Whether the page fills the row, so the selection isn't the user's.
    filling: Cell<bool>,
}

impl Defaults {
    /// The section, empty until [`update`](Self::update).
    pub(super) fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_visible(false);
        let title = heading(tr(msg!("Defaults")), false);
        title.set_margin_top(8);
        title.set_margin_bottom(0);
        root.append(&title);
        let note = gtk::Label::new(None);
        hint(&note);
        root.append(&note);
        let grid = gtk::Grid::builder()
            .column_spacing(16)
            .row_spacing(8)
            .build();
        grid.add_css_class("st-device-facts");
        let rows = OptionKind::ALL.map(|kind| Rc::new(Row::new(kind)));
        for (row, line) in rows.iter().zip(0..) {
            grid.attach(&row.name, 0, line, 1, 1);
            grid.attach(&row.beside, 1, line, 1, 1);
        }
        root.append(&grid);
        Self {
            root,
            hint: note,
            rows,
        }
    }

    /// The section, to put into the dialog.
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// Calls `chosen` with the option and the value the user chose.
    pub(super) fn connect(&self, chosen: impl Fn(OptionKind, &str) + 'static) {
        let chosen = Rc::new(chosen);
        for row in &self.rows {
            let chosen = Rc::clone(&chosen);
            let weak = Rc::downgrade(row);
            row.dropdown.connect_selected_notify(move |_| {
                if let Some(row) = weak.upgrade().filter(|row| !row.filling.get())
                    && let Some(value) = row.selected()
                {
                    chosen(row.kind, &value);
                }
            });
        }
    }

    /// Shows the defaults of `printer`, and what `own` has instead. `saving` is the option that is
    /// being saved, which keeps the user's choice; while it or anything else runs (`busy`), no
    /// other can be chosen.
    pub(super) fn update(
        &self,
        printer: &Printer,
        own: &OwnOptions,
        busy: bool,
        saving: Option<OptionKind>,
    ) {
        let printing = printer.state == PrinterState::Processing;
        let mut shown = false;
        let mut choosable = false;
        for row in &self.rows {
            let offer = printer.options.get(row.kind);
            row.name.set_visible(offer.is_some());
            row.beside.set_visible(offer.is_some());
            let Some(offer) = offer else { continue };
            shown = true;
            choosable |= offer.choices.len() > 1;
            let saving = saving == Some(row.kind);
            row.fill(offer, saving);
            row.busy.set_visible(saving);
            row.dropdown.set_sensitive(!printing && !busy);
            let instead = own
                .instead_of(&printer.name, row.kind, offer.default.as_deref())
                .map(|(value, file)| {
                    Text::new(msg!("Some apps use “{value}” from {file} instead"))
                        .text("value", value)
                        .arg("file", file)
                        .rich()
                });
            set_rich_hint(&row.note, instead.as_ref());
        }
        self.root.set_visible(shown);
        let text = if printing {
            tr(msg!("Can be changed when the printer is done"))
        } else {
            tr(msg!("Changes apply to every user of this computer"))
        };
        set_hint(&self.hint, choosable.then_some(text));
    }

    /// Where to say what went wrong with `kind`.
    pub(super) fn trouble(&self, kind: OptionKind) -> Option<Problem> {
        let row = self.rows.iter().find(|row| row.kind == kind)?;
        Some(row.trouble.clone())
    }

    /// The drop-down of `kind`, if the printer has several values for it; for tests.
    pub(super) fn dropdown(&self, kind: OptionKind) -> Option<gtk::DropDown> {
        let row = self.rows.iter().find(|row| row.kind == kind)?;
        (row.beside.is_visible() && row.line.is_visible()).then(|| row.dropdown.clone())
    }

    /// What the section says above the rows, empty if nothing; for tests.
    pub(super) fn hint_text(&self) -> String {
        if self.root.is_visible() && self.hint.is_visible() {
            self.hint.text().into()
        } else {
            String::new()
        }
    }
}

impl Row {
    fn new(kind: OptionKind) -> Self {
        let name = fact_name(tr(kind.title()));
        // Beside the first line, whatever is below it.
        name.set_valign(gtk::Align::Start);
        name.set_margin_top(6);
        let labels = gtk::StringList::new(&[]);
        let dropdown = fields::searched_drop_down(&labels);
        dropdown.set_hexpand(true);
        let busy = Busy::default();
        busy.set_visible(false);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&dropdown);
        line.append(&busy);
        let only = crate::widgets::text::wrapped("");
        only.set_margin_top(6);
        for value in [dropdown.upcast_ref::<gtk::Widget>(), only.upcast_ref()] {
            value.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
        }
        let note = gtk::Label::new(None);
        hint(&note);
        let trouble = Problem::default();
        let beside = trouble.below(&line, &dropdown);
        beside.insert_child_after(&only, Some(&line));
        beside.insert_child_after(&note, Some(&only));
        Self {
            kind,
            name,
            beside,
            line,
            labels,
            dropdown,
            busy,
            only,
            note,
            trouble,
            choices: RefCell::default(),
            filling: Cell::new(false),
        }
    }

    /// The value that is selected.
    fn selected(&self) -> Option<String> {
        let at = usize::try_from(self.dropdown.selected()).ok()?;
        self.choices.borrow().get(at).cloned()
    }

    /// Shows `offer`; the selection stays as it is while the user's choice is `saving`.
    fn fill(&self, offer: &Offer, saving: bool) {
        self.filling.set(true);
        if *self.choices.borrow() != offer.choices {
            self.choices.replace(offer.choices.clone());
            let names: Vec<String> = labels(self.kind, &offer.choices)
                .iter()
                .map(Text::translated)
                .collect();
            let strings: Vec<&str> = names.iter().map(String::as_str).collect();
            self.labels.splice(0, self.labels.n_items(), &strings);
            self.dropdown.set_enable_search(names.len() > SEARCHED);
            let several = names.len() > 1;
            self.line.set_visible(several);
            self.only.set_visible(!several);
            self.only.set_text(match offer.choices.first() {
                Some(only) if only == "one-sided" => tr(msg!("Not supported")),
                Some(only) if only == "monochrome" => tr(msg!("Grayscale only")),
                _ => names.first().map_or("", String::as_str),
            });
        }
        if !saving {
            let at = offer.default.as_ref().and_then(|default| {
                let at = offer.choices.iter().position(|choice| choice == default)?;
                u32::try_from(at).ok()
            });
            self.dropdown
                .set_selected(at.unwrap_or(gtk::INVALID_LIST_POSITION));
        }
        self.filling.set(false);
    }
}
