// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Lock Screen section of Power & Lock: the look of swaylock, rows built from the registry.
//! A preview drawn in GTK comes first and follows every change ([`super::preview`]). _Look_
//! always shows; the rows of the custom look only while _Custom_ is chosen, and the indicator's
//! size only while it shows. The extras of swaylock-effects (blur, clock) show only when it is
//! the swaylock installed, the clock only with the indicator. _Lock Now to Try_ comes last and
//! locks the screen with the look shown. Without swaylock, the command that installs it, and the
//! rows locked.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::power::idle::{self, SWAYLOCK};
use sway_things_core::power::lock_screen::{
    self, BLUR, CLOCK, INDICATOR, INDICATOR_SIZE, KEYS, LOOK,
};
use sway_things_core::registry::{Registry, Setting, Value};

use super::preview::Preview;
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
    /// Whether the swaylock installed is swaylock-effects, once it is known.
    effects: Cell<bool>,
    /// Whether swaylock is installed, once it is known: searching `PATH` happens off the main
    /// context.
    swaylock: Cell<Option<bool>>,
    /// The preview, and the button that tries the look.
    preview: Preview,
    /// The list row of the button.
    try_row: gtk::ListBoxRow,
}

/// The look `model` asks for now, on the displays that are on, and the focused one's name.
fn look_of(model: &Model, effects: bool) -> Option<(lock_screen::Look, Option<String>)> {
    let state = model.state()?;
    let displays = model
        .outputs()
        .map(|outputs| lock_screen::Display::of(&outputs))
        .unwrap_or_default();
    let focused = displays
        .iter()
        .find(|display| display.focused)
        .or_else(|| displays.first())
        .map(|display| display.name.clone());
    let status = model.status();
    let look = lock_screen::Look::of(
        &state,
        status
            .as_ref()
            .map(sway_things_core::include::IncludeStatus::config),
        &displays,
        effects,
    );
    Some((look, focused))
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
        let effects = Rc::new(Cell::new(false));
        let preview = {
            let (model, effects) = (model.downgrade(), Rc::clone(&effects));
            Preview::new(move || look_of(&model.upgrade()?, effects.get()).map(|(look, _)| look))
        };
        list.append(&list_row(&preview.picture_row));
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
        let try_row = list_row(&preview.action_row);
        list.append(&try_row);
        content.append(&list);
        let inner = Rc::new(Inner {
            model: model.downgrade(),
            rows,
            missing,
            effects: Cell::new(false),
            swaylock: Cell::new(None),
            preview,
            try_row,
        });
        let shared = effects;
        // `swaylock --help` tells swaylock-effects apart: off the main loop.
        let weak = Rc::downgrade(&inner);
        glib::spawn_future_local(async move {
            let effects = gtk::gio::spawn_blocking(lock_screen::is_effects)
                .await
                .unwrap_or(false);
            if let Some(inner) = weak.upgrade() {
                inner.effects.set(effects);
                shared.set(effects);
                inner.refresh();
            }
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
                inner.find_swaylock();
            }
            glib::ControlFlow::Continue
        });
        inner.refresh();
        inner.find_swaylock();
        Self { inner }
    }

    /// The rows of the settings, for search and deep links.
    pub fn rows(&self) -> Vec<SettingRow> {
        self.inner.rows.iter().map(|(_, row)| row.clone()).collect()
    }

    /// Whether the swaylock installed is swaylock-effects, as far as the section knows.
    pub fn is_effects(&self) -> bool {
        self.inner.effects.get()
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
    /// Looks for swaylock off the main context, then refreshes if that changed.
    fn find_swaylock(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok(swaylock) = gtk::gio::spawn_blocking(idle::has_swaylock).await else {
                return;
            };
            if let Some(inner) = weak.upgrade() {
                if inner.swaylock.replace(Some(swaylock)) != Some(swaylock) {
                    inner.refresh();
                }
            }
        });
    }

    /// Shows the rows of the look chosen, and locks them without swaylock. Until it is known
    /// whether swaylock is installed, the rows count it as installed.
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
        let swaylock = self.swaylock.get().unwrap_or(true);
        self.missing.set_visible(!swaylock);
        self.try_row.set_sensitive(swaylock);
        if let Some((look, focused)) = look_of(&model, self.effects.get()) {
            self.preview.show(look, focused.as_deref());
        }
        for (item, row) in &self.rows {
            let Some(key) = row.setting().map(Setting::key) else {
                continue;
            };
            let effects = self.effects.get();
            item.set_visible(match key {
                LOOK => true,
                BLUR | CLOCK => effects,
                _ => custom,
            });
            let needs_indicator = key == INDICATOR_SIZE || (key == CLOCK && custom);
            item.set_sensitive(swaylock && (!needs_indicator || indicator));
        }
    }
}
