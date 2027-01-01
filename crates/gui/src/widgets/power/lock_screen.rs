// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Style section of the Lock Screen page: the look of swaylock, rows built from the registry. A
//! preview drawn in GTK comes first and follows every change ([`super::preview`]). _Look_ and
//! _Background_ always show, the rows of the blurred screen and of the folder while that is the
//! background; the rows of the custom look only while _Custom_ is chosen, and the indicator's size
//! only while it shows. The extras of swaylock-effects (blur, clock) show only when it is the
//! swaylock installed, the clock only with the indicator. _Lock Now to Try_ comes next and locks
//! the screen with the look shown; below it are the keys that lock. Without swaylock, the command
//! that installs it, and the rows locked.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::packages;
use sway_things_core::power::lock_screen::{
    self, BACKGROUND, BLUR, CLOCK, FOLDER, IMAGE, INDICATOR, INDICATOR_SIZE, KEYS, LOOK,
    SCREEN_BLUR, SCREEN_DARKEN, SHUFFLE,
};
use sway_things_core::registry::{Registry, Setting, Value};
use sway_things_core::sway_config::bindings::Action;

use super::preview::Preview;
use crate::i18n::{msg, tr};
use crate::model::Model;
use crate::widgets::SettingRow;
use crate::widgets::list::{heading, list_row, section};
use crate::widgets::live::on_screen;
use crate::widgets::message;
use crate::widgets::missing;
use crate::widgets::shortcuts::ActionRow;
use sway_things_ui::Message;

/// The Lock Screen section.
#[derive(Clone)]
pub struct LockScreenSection {
    inner: Rc<Inner>,
}

struct Inner {
    model: glib::WeakRef<Model>,
    /// The rows of the settings, with the list rows they are in.
    rows: Vec<(gtk::ListBoxRow, SettingRow)>,
    /// The note for the blurred screen without grim.
    no_grim: Message,
    /// Whether the swaylock installed is swaylock-effects, once it is known.
    effects: Cell<bool>,
    /// The preview, and the button that tries the look.
    preview: Preview,
    /// The list rows of the button and of the shortcut that locks.
    lock_rows: [gtk::ListBoxRow; 2],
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
        let title = tr(msg!("Style"));
        content.append(&heading(title, false));
        let no_grim = crate::widgets::message::install(
            message::Kind::Warning,
            tr(msg!(
                "The picture of the screen needs grim. Until it is installed, the background of \
                 the look shows."
            )),
            &[&packages::GRIM],
        );
        no_grim.set_margin_bottom(8);
        no_grim.set_visible(false);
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
        let shortcut = ActionRow::new(model, msg!("Shortcut to lock the screen"), Action::Lock);
        let shortcut_row = list_row(shortcut.widget());
        list.append(&shortcut_row);
        // The rows of the settings all need swaylock, and so do the two below them.
        let own = rows.iter().map(|(_, row): &(_, SettingRow)| row.clone());
        let missing = missing::above(
            model,
            &own.collect::<Vec<_>>(),
            Some(msg!(
                "The lock screen is swaylock's. Install it to lock the screen:"
            )),
        );
        content.append(&missing);
        content.append(&no_grim);
        content.append(&list);
        let inner = Rc::new(Inner {
            model: model.downgrade(),
            rows,
            no_grim,
            effects: Cell::new(false),
            preview,
            lock_rows: [try_row, shortcut_row],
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
            if inner.rows.first().is_some_and(|(item, _)| on_screen(item))
                && let Some(model) = inner.model.upgrade()
            {
                model.look_for_helpers();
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
        let background = match value(BACKGROUND) {
            Some(Value::Choice(background)) => background,
            _ => String::new(),
        };
        let screen = background == "screen";
        let folder = background == "folder";
        let indicator = value(INDICATOR) != Some(Value::Bool(false));
        let swaylock = model.has_helper("swaylock");
        self.no_grim
            .set_visible(swaylock && screen && !model.has_helper("grim"));
        for row in &self.lock_rows {
            row.set_sensitive(swaylock);
        }
        if let Some((look, focused)) = look_of(&model, self.effects.get()) {
            self.preview.show(look, focused.as_deref());
        }
        for (item, row) in &self.rows {
            let Some(key) = row.setting().map(Setting::key) else {
                continue;
            };
            let effects = self.effects.get();
            item.set_visible(match key {
                LOOK | BACKGROUND => true,
                SCREEN_BLUR | SCREEN_DARKEN => screen,
                FOLDER | SHUFFLE => folder,
                BLUR => effects && !screen,
                CLOCK => effects,
                IMAGE => custom && background == "look",
                _ => custom,
            });
            let needs_indicator = key == INDICATOR_SIZE || (key == CLOCK && custom);
            item.set_sensitive(!needs_indicator || indicator);
        }
    }
}
