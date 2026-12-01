// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Lock Screen section of Power & Lock: the look of swaylock, rows built from the registry.
//! _Look_ always shows; the rows of the custom look only while _Custom_ is chosen, and the
//! indicator's size only while it shows. Without swaylock, the command that installs it, and the
//! rows locked.

use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::power::idle::{self, SWAYLOCK};
use sway_things_core::power::lock_screen::{INDICATOR, INDICATOR_SIZE, KEYS, LOOK};
use sway_things_core::registry::{Registry, Setting, Value};

use crate::i18n::{msg, tr};
use crate::model::Model;
use crate::widgets::SettingRow;
use crate::widgets::brightness::{command_notice, install_line};
use crate::widgets::list::{heading, list_row, section};
use crate::widgets::notice::Tone;

/// The Lock Screen section.
#[derive(Clone)]
pub struct LockScreenSection {
    inner: Rc<Inner>,
}

struct Inner {
    model: glib::WeakRef<Model>,
    /// The rows of the settings, with the list rows they are in.
    rows: Vec<(gtk::ListBoxRow, SettingRow)>,
    /// The note without swaylock.
    missing: gtk::Box,
}

impl LockScreenSection {
    /// The section, appended to `content`, with the rows of `model`.
    pub fn new(content: &gtk::Box, model: &Model) -> Self {
        let title = tr(msg!("Lock Screen"));
        content.append(&heading(title, false));
        let missing = command_notice(
            Tone::Info,
            tr(msg!(
                "The lock screen is swaylock's. Install it to lock the screen:"
            )),
            &install_line(&[SWAYLOCK]),
        );
        missing.set_margin_bottom(8);
        missing.set_visible(false);
        content.append(&missing);
        let list = gtk::ListBox::new();
        section(&list, title);
        let mut rows = Vec::new();
        for key in KEYS {
            let Some(row) = Registry::builtin()
                .get(key)
                .and_then(|setting| SettingRow::new(model, setting, None))
            else {
                continue;
            };
            let item = list_row(&row);
            list.append(&item);
            rows.push((item, row));
        }
        content.append(&list);
        let inner = Rc::new(Inner {
            model: model.downgrade(),
            rows,
            missing,
        });
        let weak = Rc::downgrade(&inner);
        model.connect_changed(move |_| {
            if let Some(inner) = weak.upgrade() {
                inner.refresh();
            }
        });
        // swaylock installed meanwhile shows while the page is on screen.
        let weak: Weak<Inner> = Rc::downgrade(&inner);
        glib::timeout_add_seconds_local(3, move || {
            let Some(inner) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if inner.rows.first().is_some_and(|(item, _)| item.is_mapped()) {
                inner.refresh();
            }
            glib::ControlFlow::Continue
        });
        inner.refresh();
        Self { inner }
    }

    /// The rows of the settings, for search and deep links.
    pub fn rows(&self) -> Vec<SettingRow> {
        self.inner.rows.iter().map(|(_, row)| row.clone()).collect()
    }

    /// The keys of the rows that show, for tests.
    pub fn shown_keys(&self) -> Vec<&'static str> {
        self.inner
            .rows
            .iter()
            .filter(|(item, _)| item.is_visible())
            .filter_map(|(_, row)| row.setting().map(Setting::key))
            .collect()
    }
}

impl Inner {
    /// Shows the rows of the look chosen, and locks them without swaylock.
    fn refresh(&self) {
        let Some(model) = self.model.upgrade() else {
            return;
        };
        let value = |key: &str| {
            Registry::builtin()
                .get(key)
                .and_then(|setting| model.view(setting, None))
                .map(|view| view.value)
        };
        let custom = value(LOOK) == Some(Value::Choice("custom".into()));
        let indicator = value(INDICATOR) != Some(Value::Bool(false));
        let swaylock = idle::has_swaylock();
        self.missing.set_visible(!swaylock);
        for (item, row) in &self.rows {
            let Some(key) = row.setting().map(Setting::key) else {
                continue;
            };
            item.set_visible(key == LOOK || custom);
            item.set_sensitive(swaylock && (key != INDICATOR_SIZE || indicator));
        }
    }
}
