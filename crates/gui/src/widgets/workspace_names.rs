// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The names of the workspaces, on the Workspaces page in place of the setting's row: a row per
//! number with the name and a button that puts an emoji in front of it
//! ([`sway_things_core::outputs::names`]).
//!
//! The numbers are 1 to 10, or as many as the placement places. A number the user's config names
//! through its keys (`workspace number 1:web`) shows that name until a name is given here. Keys
//! of the user's that reach a named workspace without its name are listed above the rows.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::outputs::names;
use sway_things_core::registry::{Registry, Value};
use sway_things_core::sway_config::bindings::Origin;

use super::SettingRow;
use crate::i18n::{msg, tr, trf};
use crate::model::Model;
use crate::style;

/// What the list shows, to build it again only when that changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Shown {
    /// How many numbers have a row.
    offered: u32,
    /// The names the user's config gives, by number.
    in_config: BTreeMap<u32, String>,
}

/// The list, applied through the model.
#[derive(Debug, Clone)]
pub struct WorkspaceNames {
    root: gtk::Box,
    rows: gtk::ListBox,
    warning: gtk::Label,
    shown: Rc<RefCell<Option<Shown>>>,
}

impl WorkspaceNames {
    /// The list, following `model` until it is gone.
    pub fn new(model: &Model) -> Self {
        let rows = gtk::ListBox::new();
        super::list::section(&rows, tr(msg!("Names")));
        let hint = gtk::Label::new(Some(tr(msg!(
            "The bar shows the name in place of the number. With a name, $mod+number and \
             $mod+Shift+number go to the named workspace; the order stays by number"
        ))));
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        hint.add_css_class(style::DIM);
        let warning = gtk::Label::new(None);
        warning.set_xalign(0.0);
        warning.set_wrap(true);
        warning.add_css_class("warning");
        warning.set_visible(false);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.add_css_class("st-workspace-names");
        root.append(&hint);
        root.append(&warning);
        root.append(&rows);
        let list = Self {
            root,
            rows,
            warning,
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

    /// The rows, one per number.
    pub fn rows(&self) -> &gtk::ListBox {
        &self.rows
    }

    /// The warning about keys that reach a named workspace without its name; empty without one.
    pub fn warning(&self) -> String {
        if self.warning.is_visible() {
            self.warning.text().to_string()
        } else {
            String::new()
        }
    }

    /// Builds the rows again if the numbers or the names of the user's config changed, and the
    /// warning. The rows follow their values themselves.
    fn update(&self, model: &Model) {
        let Some(state) = model.state() else {
            return;
        };
        let user = user_bindings(model);
        let commands = user.iter().map(|(_, command)| command.as_str());
        let shown = Shown {
            offered: names::offered(&state),
            in_config: names::in_config(commands),
        };
        self.warn(&names::names(&state), &user);
        if self.shown.borrow().as_ref() == Some(&shown) {
            return;
        }
        while let Some(child) = self.rows.first_child() {
            self.rows.remove(&child);
        }
        for number in 1..=shown.offered {
            if let Some(row) = name_row(model, number, shown.in_config.get(&number)) {
                self.rows.append(&row);
            }
        }
        self.shown.replace(Some(shown));
    }

    /// Shows which keys of `user` reach a workspace of `named` without its name, if any do.
    fn warn(&self, named: &BTreeMap<u32, String>, user: &[(String, String)]) {
        let found = names::unnamed_keys(
            named,
            user.iter()
                .map(|(keys, command)| (keys.as_str(), command.as_str())),
        );
        let Some((_, number)) = found.first() else {
            self.warning.set_visible(false);
            return;
        };
        let keys: Vec<&str> = found.iter().map(|(keys, _)| keys.as_str()).collect();
        let full = named
            .get(number)
            .map(|name| names::full_name(*number, name))
            .unwrap_or_default();
        self.warning.set_text(&trf(
            msg!(
                "Your config's {keys} reach a named workspace by its number only: they open it \
                 without its name while it isn't open. Bind them to workspace number \
                 \"{name}\" to keep the name"
            ),
            &[("keys", &keys.join(", ")), ("name", &full)],
        ));
        self.warning.set_visible(true);
    }
}

/// The bindings of the user's config in effect, as their keys and command.
fn user_bindings(model: &Model) -> Vec<(String, String)> {
    let Some(listing) = model.bindings(None) else {
        return Vec::new();
    };
    listing
        .rows()
        .iter()
        .filter(|row| row.in_effect && row.source.origin == Origin::User)
        .filter_map(|row| Some((row.line.keys.clone(), row.line.command.clone()?)))
        .collect()
}

/// The row of workspace `number`: its name, and the emoji button. `in_config` is the name the
/// user's config gives it, shown while it has none here.
fn name_row(model: &Model, number: u32, in_config: Option<&String>) -> Option<gtk::ListBoxRow> {
    let setting = Registry::builtin().get(names::NAME)?;
    let instance = number.to_string();
    let row = SettingRow::new(model, setting, Some(&instance))?;
    let title = trf(msg!("Workspace {number}"), &[("number", &instance)]);
    let subtitle = match in_config {
        Some(name) => trf(
            msg!("Named \u{201c}{name}\u{201d} in your config"),
            &[("name", name)],
        ),
        None => String::new(),
    };
    row.set_heading(&title, &subtitle);
    for control in row.controls() {
        control.update_property(&[gtk::accessible::Property::Label(&trf(
            msg!("Name of workspace {number}"),
            &[("number", &instance)],
        ))]);
        if let Some(entry) = control.downcast_ref::<gtk::Entry>() {
            entry.set_placeholder_text(Some(in_config.map_or(tr(msg!("No name")), String::as_str)));
        }
    }
    let chooser = gtk::EmojiChooser::new();
    let button = gtk::MenuButton::new();
    button.set_icon_name("face-smile-symbolic");
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.set_popover(Some(&chooser));
    button.set_tooltip_text(Some(tr(msg!("Put an emoji in front of the name"))));
    button.update_property(&[gtk::accessible::Property::Label(&trf(
        msg!("Choose an emoji for workspace {number}"),
        &[("number", &instance)],
    ))]);
    let picked = row.clone();
    chooser.connect_emoji_picked(move |_, emoji| {
        let name = match picked.value() {
            Some(Value::Text(name)) => name,
            _ => String::new(),
        };
        picked.change(Value::Text(names::with_icon(&name, emoji)));
    });
    row.add_control(&button);
    Some(super::list::list_row(&row))
}
