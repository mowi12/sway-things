// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspaces with gaps of their own, on the Windows page below the outer gaps: per
//! workspace a heading with a remove button and the rows of its inner and outer gaps, then a
//! field to add a workspace by its name.
//!
//! A workspace is added with the gaps in effect for every workspace, both stored, so it has its
//! lines right away; removing it resets both, and it gets the gaps of every workspace again.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::registry::windows::{WORKSPACE_GAPS_INNER, WORKSPACE_GAPS_OUTER};
use sway_things_core::registry::{Registry, Scope, Setting, Value};
use sway_things_core::state::State;

use super::SettingRow;
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::style;

/// The key of the outer gaps row the list goes below.
pub const BELOW: &str = sway_things_core::registry::windows::GAPS_OUTER;

/// The settings of one workspace, with the setting of every workspace each takes the place of.
const KEYS: [&str; 2] = [WORKSPACE_GAPS_INNER, WORKSPACE_GAPS_OUTER];

/// The list, applied through the model.
#[derive(Debug, Clone)]
pub struct WorkspaceGaps {
    root: gtk::Box,
    workspaces: gtk::Box,
    entry: gtk::Entry,
    error: gtk::Label,
    shown: Rc<RefCell<Vec<String>>>,
}

impl WorkspaceGaps {
    /// The list, following `model` until it is gone.
    pub fn new(model: &Model) -> Self {
        let workspaces = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some(tr(msg!("Workspace name, e.g. 3 or 3: mail"))));
        entry.set_hexpand(true);
        entry.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Name of the workspace to give gaps of its own"
        )))]);
        let add = gtk::Button::with_label(tr(msg!("Add workspace")));
        add.set_tooltip_text(Some(tr(msg!(
            "Give the workspace gaps of its own, starting from those of every workspace"
        ))));
        let field = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        field.append(&entry);
        field.append(&add);
        let error = gtk::Label::new(None);
        error.set_xalign(0.0);
        error.set_wrap(true);
        error.add_css_class("error");
        error.set_visible(false);
        let title = gtk::Label::new(Some(tr(msg!("Gaps per workspace"))));
        title.set_xalign(0.0);
        let hint = gtk::Label::new(Some(tr(msg!(
            "These workspaces get their own gaps in place of the ones above"
        ))));
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        hint.add_css_class(style::DIM);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.add_css_class("st-workspace-gaps");
        root.append(&title);
        root.append(&hint);
        root.append(&workspaces);
        root.append(&field);
        root.append(&error);
        let list = Self {
            root,
            workspaces,
            entry,
            error,
            shown: Rc::default(),
        };
        let shown = list.clone();
        let weak = model.downgrade();
        let on_add = move || {
            if let Some(model) = weak.upgrade() {
                shown.add(&model);
            }
        };
        let on_add = Rc::new(on_add);
        add.connect_clicked(glib::clone!(
            #[strong]
            on_add,
            move |_| on_add()
        ));
        list.entry.connect_activate(move |_| on_add());
        let cleared = list.error.clone();
        list.entry
            .connect_changed(move |_| cleared.set_visible(false));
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

    /// The workspaces shown, in order.
    pub fn shown(&self) -> Vec<String> {
        self.shown.borrow().clone()
    }

    /// The field for the name of a workspace to add.
    pub fn entry(&self) -> &gtk::Entry {
        &self.entry
    }

    /// Builds the workspaces of `model` again if they changed. The rows of a workspace follow
    /// its values themselves.
    fn update(&self, model: &Model) {
        let names = model.state().map(|state| names(&state)).unwrap_or_default();
        if *self.shown.borrow() == names {
            return;
        }
        while let Some(child) = self.workspaces.first_child() {
            self.workspaces.remove(&child);
        }
        for name in &names {
            self.workspaces.append(&workspace(model, name));
        }
        self.workspaces.set_visible(!names.is_empty());
        self.shown.replace(names);
    }

    /// Adds the workspace named in the field, with the gaps in effect for every workspace.
    fn add(&self, model: &Model) {
        let name = self.entry.text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let settings = KEYS.map(|key| Registry::builtin().get(key));
        if settings
            .iter()
            .flatten()
            .any(|setting| setting.check_device(&name).is_err())
        {
            self.error.set_text(&trf(
                msg!("{workspace} can't be the name of a workspace here"),
                &[("workspace", &format!("{name:?}"))],
            ));
            self.error.set_visible(true);
            return;
        }
        if !self.shown.borrow().contains(&name) {
            for (key, setting) in KEYS.into_iter().zip(settings) {
                if let Some(value) = setting.and_then(|setting| every(model, setting)) {
                    model.set(key, Some(&name), value);
                }
            }
        }
        self.entry.set_text("");
    }
}

/// The workspaces with gaps of their own in `state`, sorted.
fn names(state: &State) -> Vec<String> {
    let mut names: Vec<String> = state
        .entries()
        .into_iter()
        .filter(|entry| entry.setting.scope() == Scope::PerWorkspace)
        .filter_map(|entry| entry.device.map(ToOwned::to_owned))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The value in effect for every workspace of the setting `setting` takes the place of.
fn every(model: &Model, setting: &'static Setting) -> Option<Value> {
    let every = Registry::builtin().get(setting.overrides()?)?;
    model.view(every, None).map(|view| view.value)
}

/// The heading of the workspace `name` with its remove button, and the rows of its gaps.
fn workspace(model: &Model, name: &str) -> gtk::Box {
    let title = gtk::Label::new(Some(&trf(
        msg!("Workspace {workspace}"),
        &[("workspace", &name)],
    )));
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.add_css_class("heading");
    let remove = gtk::Button::from_icon_name("window-close-symbolic");
    remove.add_css_class("flat");
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some(tr(msg!("Use the gaps of every workspace again"))));
    remove.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Remove the gaps of workspace {workspace}"),
        &[("workspace", &name)],
    ))]);
    let owned = name.to_owned();
    remove.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| {
            for key in KEYS {
                model.reset(key, Some(&owned));
            }
        }
    ));
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    heading.append(&title);
    heading.append(&remove);
    let rows = gtk::ListBox::new();
    super::list::section(&rows, name);
    for key in KEYS {
        let row = Registry::builtin()
            .get(key)
            .and_then(|setting| SettingRow::new(model, setting, Some(name)));
        if let Some(row) = row {
            rows.append(&super::list::list_row(&row));
        }
    }
    let block = gtk::Box::new(gtk::Orientation::Vertical, 6);
    block.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Gaps of workspace {workspace}"),
        &[("workspace", &name)],
    ))]);
    block.append(&heading);
    block.append(&rows);
    block
}
