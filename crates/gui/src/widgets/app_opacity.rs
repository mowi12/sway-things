// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The apps with an opacity of their own, on the Windows page in place of the setting's row: per
//! app a row with its name, the opacity and a remove button, then _Add App…_
//! ([`AppPicker`]).
//!
//! An app is added at the opacity of all windows and keeps its value while it is listed: its
//! reset button sets the one of all windows again. Removing it resets its value, and its open
//! windows follow the opacity of all windows.
//!
//! Below the blur switch a note says that blur needs see-through windows while there are none
//! ([`blur_note`]).

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::registry::effects::BLUR;
use sway_things_core::registry::windows::{APP_OPACITY, OPACITY};
use sway_things_core::registry::{Registry, Scope, Setting, Value};
use sway_things_core::state::State;

use super::app_picker::{AppPicker, label};
use super::message;
use super::{SettingRow, open_link};
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::style;

/// The list, applied through the model.
#[derive(Debug, Clone)]
pub struct AppOpacity {
    root: gtk::Box,
    apps: gtk::ListBox,
    picker: Option<AppPicker>,
    shown: Rc<RefCell<Vec<String>>>,
}

impl AppOpacity {
    /// The list, following `model` until it is gone.
    pub fn new(model: &Model) -> Self {
        let apps = gtk::ListBox::new();
        super::list::section(&apps, tr(msg!("Opacity per App")));
        let weak = model.downgrade();
        let setting = Registry::builtin().get(APP_OPACITY);
        let picker = setting.map(|setting| {
            AppPicker::new(model, setting, move |id| {
                if let Some(model) = weak.upgrade() {
                    add(&model, id);
                }
            })
        });
        let hint = gtk::Label::new(Some(tr(msg!(
            "These apps have an opacity of their own, matched by their app_id or class"
        ))));
        crate::widgets::text::wrap(&hint);
        hint.add_css_class(style::DIM);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.add_css_class("st-app-opacity");
        root.append(&hint);
        root.append(&apps);
        if let Some(picker) = &picker {
            root.append(picker.widget());
        }
        let list = Self {
            root,
            apps,
            picker,
            shown: Rc::default(),
        };
        list.update(model);
        let weak = list.root.downgrade();
        let shown = list.clone();
        let handler = RefCell::new(Some(model.connect_changed(move |model| {
            if weak.upgrade().is_some() {
                shown.update(model);
            }
        })));
        list.root.connect_destroy(glib::clone!(
            #[weak]
            model,
            move |_| {
                if let Some(handler) = handler.take() {
                    model.disconnect(handler);
                }
            }
        ));
        list
    }

    /// The widget to show.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The apps shown, in order.
    pub fn shown(&self) -> Vec<String> {
        self.shown.borrow().clone()
    }

    /// The picker that adds an app.
    pub fn picker(&self) -> Option<&AppPicker> {
        self.picker.as_ref()
    }

    /// Builds the apps of `model` again if they changed. The row of an app follows its value
    /// itself.
    fn update(&self, model: &Model) {
        let ids = model.state().map(|state| ids(&state)).unwrap_or_default();
        if *self.shown.borrow() == ids {
            return;
        }
        while let Some(child) = self.apps.first_child() {
            self.apps.remove(&child);
        }
        for id in &ids {
            if let Some(row) = app_row(model, id) {
                self.apps.append(&row);
            }
        }
        self.apps.set_visible(!ids.is_empty());
        self.shown.replace(ids);
    }
}

/// Gives the app `id` an opacity of its own, unless it has one.
fn add(model: &Model, id: &str) {
    let has = model
        .state()
        .is_some_and(|state| ids(&state).iter().any(|shown| shown == id));
    if has {
        return;
    }
    if let Some(setting) = Registry::builtin().get(APP_OPACITY) {
        let value = super::setting_row::every_instance(model, setting)
            .unwrap_or_else(|| setting.default_value());
        model.set(APP_OPACITY, Some(id), value);
    }
}

/// The note below the blur switch, while blur is on and no opacity set here makes a window
/// see-through: there is nothing to see then, as if the switch did nothing.
pub(super) fn blur_note(model: &Model, row: &SettingRow) -> Option<gtk::Widget> {
    row.setting().filter(|setting| setting.key() == BLUR)?;
    let button = gtk::Button::with_label(tr(msg!("Set Opacity…")));
    button.connect_clicked(|button| open_link(button, OPACITY));
    let notes = message::notes();
    notes.append(&message::line(
        message::Kind::Info,
        tr(msg!(
            "Blur only shows behind see-through windows. Make all windows or single apps \
             see-through to see it."
        )),
        &[&button],
    ));
    let sync = |notes: &gtk::Box, model: &Model| notes.set_visible(blurs_nothing(model));
    sync(&notes, model);
    let weak = notes.downgrade();
    let handler = RefCell::new(Some(model.connect_changed(move |model| {
        if let Some(notes) = weak.upgrade() {
            sync(&notes, model);
        }
    })));
    notes.connect_destroy(glib::clone!(
        #[weak]
        model,
        move |_| {
            if let Some(handler) = handler.take() {
                model.disconnect(handler);
            }
        }
    ));
    Some(notes.upcast())
}

/// Whether blur is on while every window is opaque as far as the settings go.
fn blurs_nothing(model: &Model) -> bool {
    let value = |key| {
        let setting = Registry::builtin().get(key)?;
        model.view(setting, None).map(|view| view.value)
    };
    value(BLUR) == Some(Value::Bool(true))
        && value(OPACITY).is_none_or(|value| is_opaque(&value))
        && model.state().is_none_or(|state| {
            state
                .entries()
                .into_iter()
                .filter(|entry| Setting::key(entry.setting) == APP_OPACITY)
                .all(|entry| is_opaque(entry.value))
        })
}

/// Whether `value` is the opacity of a window nothing shows through.
fn is_opaque(value: &Value) -> bool {
    !matches!(value, Value::Decimal(opacity) if *opacity < 1.0)
}

/// The apps with an opacity of their own in `state`, sorted.
fn ids(state: &State) -> Vec<String> {
    let mut ids: Vec<String> = state
        .entries()
        .into_iter()
        .filter(|entry| entry.setting.scope() == Scope::PerApp)
        .filter_map(|entry| entry.device.map(ToOwned::to_owned))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The row of the app `id`: its opacity, titled with its name, and a remove button.
fn app_row(model: &Model, id: &str) -> Option<gtk::ListBoxRow> {
    let setting = Registry::builtin().get(APP_OPACITY)?;
    let row = SettingRow::new(model, setting, Some(id))?;
    let (name, _) = label(id);
    row.set_heading(&name, id);
    row.set_control_name(&trf(msg!("Opacity of {app}"), &[("app", &name)]));
    let remove = gtk::Button::from_icon_name("window-close-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some(tr(msg!("Use the opacity of all windows again"))));
    remove.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Remove the opacity of {app}"),
        &[("app", &name)],
    ))]);
    let owned = id.to_owned();
    remove.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| model.reset(APP_OPACITY, Some(&owned))
    ));
    row.add_control(&remove);
    Some(super::list::list_row(&row))
}
