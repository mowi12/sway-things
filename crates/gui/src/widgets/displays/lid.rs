// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Laptop Lid section of the Displays page: the switch from the registry, hidden on a
//! computer without a built-in panel, and below it the notes:
//!
//! - while the user's config binds the lid itself, its line and how to hand over, the switch
//!   locked (it stays usable while on, so it can be switched off);
//! - while the switch is on and logind does something else than nothing when the lid closes with
//!   another display on, that the computer would do that too, read from logind;
//! - while the panel is off for the closed lid, that its settings stay as they are.
//!
//! The lid's switch is bound in sway at once ([`sway_things_core::outputs::lid`]), through the
//! model's follow-up; nothing here talks to sway.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::outputs::lid;
use sway_things_core::power::Bus;
use sway_things_core::power::logind::{self, Action};
use sway_things_core::registry::{ConfigFile, Page, Setting};
use sway_things_core::sway_outputs::Output;

use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::widgets::notice::{self, Tone};
use crate::widgets::setting_row::tilde;
use crate::widgets::{CopyBlock, SettingRow};

/// The generated files the lid's switch writes to, for the page's footer.
pub fn files(page: Page) -> Vec<ConfigFile> {
    if page == Page::Displays {
        vec![ConfigFile::Hooks]
    } else {
        Vec::new()
    }
}

/// What goes below the lid's switch.
pub fn below(model: &Model, row: &SettingRow) -> Vec<gtk::Widget> {
    if row.setting().map(Setting::key) == Some(lid::ENABLED) {
        vec![Ui::widget(model, row)]
    } else {
        Vec::new()
    }
}

/// A line of the user's config that binds the lid.
#[derive(Clone, PartialEq, Eq)]
struct BindLine {
    file: std::path::PathBuf,
    number: usize,
    text: String,
}

/// What the notes show, to rebuild them only when it changes.
#[derive(Clone, PartialEq, Eq)]
struct Shown {
    external: Option<BindLine>,
    /// What logind does with the lid while docked, while the switch is on and that isn't
    /// nothing.
    docked: Option<Action>,
    /// Whether a panel is off for the closed lid now.
    lid_off: bool,
}

/// The notes below the switch and what they follow.
struct Ui {
    model: glib::WeakRef<Model>,
    row: glib::WeakRef<SettingRow>,
    notes: gtk::Box,
    shown: RefCell<Option<Shown>>,
    /// What logind does with the lid while docked, as last read; `None` without logind.
    docked: RefCell<Option<Action>>,
    /// Whether a read of logind runs.
    reading: Cell<bool>,
}

impl Ui {
    /// The notes below `row`, the switch, following `model`.
    fn widget(model: &Model, row: &SettingRow) -> gtk::Widget {
        let notes = gtk::Box::new(gtk::Orientation::Vertical, 6);
        notes.add_css_class("st-capture-note");
        let ui = Rc::new(Self {
            model: model.downgrade(),
            row: row.downgrade(),
            notes: notes.clone(),
            shown: RefCell::new(None),
            docked: RefCell::new(None),
            reading: Cell::new(false),
        });
        let weak = Rc::downgrade(&ui);
        model.connect_changed(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.refresh();
            }
        });
        // Once the switch is in its list, the section can be hidden.
        let weak = Rc::downgrade(&ui);
        notes.connect_parent_notify(move |_| {
            let weak = weak.clone();
            glib::idle_add_local_once(move || {
                if let Some(ui) = weak.upgrade() {
                    ui.refresh();
                }
            });
        });
        // logind's settings and the lid change elsewhere: read again while the page shows.
        let weak = Rc::downgrade(&ui);
        notes.connect_map(move |_| {
            if let Some(ui) = weak.upgrade() {
                ui.read_logind();
            }
        });
        let weak: Weak<Self> = Rc::downgrade(&ui);
        glib::timeout_add_seconds_local(3, move || {
            let Some(ui) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if ui.notes.is_mapped() {
                ui.refresh();
            }
            glib::ControlFlow::Continue
        });
        // The closures hold the notes' state weakly; the widget keeps it until it goes.
        notes.connect_destroy(move |_| {
            let _ = &ui;
        });
        notes.upcast()
    }

    /// Reads what logind does with the lid while docked, off the main context, then refreshes.
    fn read_logind(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let docked = logind::docked_action(&Bus::System).await;
            if let Some(ui) = weak.upgrade() {
                ui.reading.set(false);
                ui.docked.replace(docked);
                ui.refresh();
            }
        });
    }

    /// Hides the section without a built-in panel, locks the switch while the user's config
    /// binds the lid, and rebuilds the notes if what they say changed.
    fn refresh(&self) {
        let (Some(model), Some(row)) = (self.model.upgrade(), self.row.upgrade()) else {
            return;
        };
        let panel = model.outputs().is_some_and(|outputs| {
            outputs
                .iter()
                .any(|output| output.is_connected() && output.is_built_in())
        });
        show_section(&self.notes, panel);
        let on = row
            .setting()
            .and_then(|setting| model.view(setting, None))
            .is_some_and(|view| view.value == sway_things_core::registry::Value::Bool(true));
        let external = model.status().and_then(|status| {
            lid::own_lines(status.config())
                .first()
                .map(|directive| BindLine {
                    file: directive.file.to_path_buf(),
                    number: directive.line,
                    text: directive.text.clone(),
                })
        });
        row.set_sensitive(external.is_none() || on);
        let docked = self
            .docked
            .borrow()
            .clone()
            .filter(|action| on && *action != Action::Ignore);
        let lid_off = on
            && model.outputs().is_some_and(|outputs| {
                let noted = lid::noted_in_session();
                outputs
                    .iter()
                    .filter(|output| output.is_built_in())
                    .any(|output| noted.iter().any(|name| name == Output::name(output)))
            });
        let shown = Shown {
            external,
            docked,
            lid_off,
        };
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        while let Some(child) = self.notes.first_child() {
            self.notes.remove(&child);
        }
        if let Some(line) = &shown.external {
            self.notes.append(&external_notice(&model, line));
        }
        if let Some(action) = &shown.docked {
            let text = notice::text(&trf(
                msg!(
                    "When the lid closes with another display on, the system also does this: \
                     {action}. Set it to Do nothing under Lid and Power Button on the Power & Lock \
                     page, or the computer won't stay on with the lid closed."
                ),
                &[("action", &action.text().translated())],
            ));
            self.notes
                .append(&notice::notice(Tone::Warning, &text, None));
        }
        if shown.lid_off {
            let label = gtk::Label::new(Some(tr(msg!(
                "The built-in display is off while the lid is closed. Its settings stay as they \
                 are; it comes back when the lid opens."
            ))));
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.add_css_class(crate::style::DIM);
            self.notes.append(&label);
        }
        self.notes.set_visible(self.notes.first_child().is_some());
        if let Some(item) = self.notes.parent() {
            item.set_visible(self.notes.is_visible());
        }
        self.shown.replace(Some(shown));
    }
}

/// Shows or hides the section the notes are in: its list and its header before it.
fn show_section(notes: &gtk::Box, shown: bool) {
    let Some(list) = notes.parent().and_then(|item| item.parent()) else {
        return;
    };
    let Some(body) = list.parent() else {
        return;
    };
    if let Some(header) = body.prev_sibling() {
        header.set_visible(shown);
    }
    list.set_visible(shown);
}

/// The notice for a line of the user's config that binds the lid, with how to hand over.
fn external_notice(model: &Model, line: &BindLine) -> gtk::Widget {
    let place = format!("{}:{}", tilde(&line.file), line.number);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let text = notice::text(&trf(
        // TRANSLATORS: {place} is a file and line such as ~/.config/sway/config:12.
        msg!(
            "Your sway config binds the lid itself ({place}), and sway runs only one of the two, \
             so the switch here waits. To set it up here, remove that line or put # in front of \
             it; it is not a command for a terminal:"
        ),
        &[("place", &place)],
    ));
    content.append(&text);
    content.append(CopyBlock::line(&line.text).widget());
    let open = gtk::Button::with_label(tr(msg!("Open in Editor")));
    open.set_halign(gtk::Align::Start);
    let (file, number) = (line.file.clone(), line.number);
    let weak_model = model.downgrade();
    let weak_text = text.downgrade();
    open.connect_clicked(move |button| {
        let Some(model) = weak_model.upgrade() else {
            return;
        };
        let weak_text = weak_text.clone();
        crate::editor::open(button, Some(&model), &file, Some(number), move |message| {
            if let (Some(message), Some(text)) = (message, weak_text.upgrade()) {
                text.set_text(message);
            }
        });
    });
    content.append(&open);
    notice::notice(Tone::Warning, &content, None).upcast()
}
