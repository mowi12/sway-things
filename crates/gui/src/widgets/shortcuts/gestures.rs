// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The "Touchpad Gestures" section of the Keyboard Shortcuts page: one line per gesture, what it
//! does on the left and the gesture in words on the right, with a lock for one that can't be
//! changed here and a button that puts back the user's gesture that Sway Things changed or
//! removes. A click on a line opens its dialog ([`GestureDialog`]), _Add Gesture…_ a new one.
//! While no gesture is bound, a line offers the three-finger swipes between workspaces.
//! Changes go through the items of `shortcuts.gestures`
//! ([`sway_things_core::bindings::gestures`]), never into the user's file.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bindings::gestures::{
    self, GESTURES, GestureListing, GestureRow, GestureRowKind,
};
use sway_things_core::registry::Value;

use super::gesture_dialog::GestureDialog;
use crate::i18n::{msg, tr};
use crate::model::Model;
use crate::style;
use crate::widgets::message;
use sway_things_ui::Message;

/// The list of gestures, following the model.
#[derive(Debug, Clone)]
pub struct GestureList {
    root: gtk::Box,
    suggestion: Message,
    list: gtk::ListBox,
    add: gtk::Button,
    /// What the list was built from: the listing and whether it can be changed.
    built: Rc<RefCell<Option<(GestureListing, bool)>>>,
}

impl GestureList {
    /// The list, following `model` until it is gone.
    pub fn new(model: &Model) -> Self {
        let offer = gtk::Button::with_label(tr(msg!("Add Gestures")));
        let suggestion = message::line(
            message::Kind::Info,
            tr(msg!(
                "Swipe left or right with three fingers to go to the next or previous workspace"
            )),
            &[&offer],
        );
        suggestion.add_css_class("st-gesture-suggestion");
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.add_css_class("st-section");
        list.add_css_class("st-shortcut-list");
        list.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Touchpad Gestures"
        )))]);
        let add = gtk::Button::new();
        let add_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        add_content.append(&gtk::Image::from_icon_name("list-add-symbolic"));
        add_content.append(&gtk::Label::new(Some(tr(msg!("Add Gesture…")))));
        add.set_child(Some(&add_content));
        add.set_halign(gtk::Align::Start);
        add.update_property(&[gtk::accessible::Property::Label(tr(msg!("Add Gesture…")))]);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.add_css_class("st-gestures");
        root.append(&suggestion);
        root.append(&list);
        root.append(&add);
        let shown = Self {
            root,
            suggestion,
            list,
            add,
            built: Rc::default(),
        };
        shown.connect(model, &offer);
        shown.update(model);
        let weak = shown.root.downgrade();
        let following = shown.clone();
        let handler = RefCell::new(Some(model.connect_changed(move |model| {
            if weak.upgrade().is_some() {
                following.update(model);
            }
        })));
        shown.root.connect_destroy(glib::clone!(
            #[weak]
            model,
            move |_| {
                if let Some(handler) = handler.take() {
                    model.disconnect(handler);
                }
            }
        ));
        shown
    }

    /// The widget to show.
    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    /// The button _Add Gesture…_.
    pub fn add_button(&self) -> &gtk::Button {
        &self.add
    }

    /// The line that offers the suggested gestures.
    pub fn suggestion(&self) -> &Message {
        &self.suggestion
    }

    /// The rows shown, in order.
    pub fn rows(&self) -> Vec<gtk::ListBoxRow> {
        let mut rows = Vec::new();
        let mut child = self.list.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if let Ok(row) = widget.downcast::<gtk::ListBoxRow>() {
                rows.push(row);
            }
        }
        rows
    }

    /// Follows the buttons and the rows.
    fn connect(&self, model: &Model, offer: &gtk::Button) {
        offer.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |_| store(&model, gestures::add_suggested)
        ));
        self.add.connect_clicked(glib::clone!(
            #[weak]
            model,
            move |button| GestureDialog::open(button, &model, None)
        ));
        self.list.connect_row_activated(glib::clone!(
            #[weak]
            model,
            move |_, item| {
                if let Ok(index) = usize::try_from(item.index()) {
                    GestureDialog::open(item, &model, Some(index));
                }
            }
        ));
    }

    /// Builds the list again if the gestures or whether they can be changed changed.
    fn update(&self, model: &Model) {
        let listing = model.gestures().unwrap_or_default();
        let writable = model.status().is_some_and(|status| status.is_active());
        let now = (listing, writable);
        if self.built.borrow().as_ref() == Some(&now) {
            return;
        }
        let (listing, writable) = &now;
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for row in listing.rows() {
            self.list.append(&build_row(model, row, *writable));
        }
        self.list.set_visible(!listing.rows().is_empty());
        self.suggestion
            .set_visible(*writable && !listing.rows().iter().any(|row| row.in_effect));
        self.add.set_sensitive(*writable);
        self.built.replace(Some(now));
    }
}

/// What a gesture row does, in words: its description, or its command.
pub(super) fn title_of(row: &GestureRow) -> String {
    row.description().map_or_else(
        || row.line.command.clone().unwrap_or_default(),
        |text| text.translated(),
    )
}

/// The line of the gesture `row`.
fn build_row(model: &Model, row: &GestureRow, writable: bool) -> gtk::ListBoxRow {
    let title = title_of(row);
    let title_label = gtk::Label::new(Some(&title));
    title_label.set_xalign(0.0);
    title_label.set_hexpand(true);
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.add_css_class("st-shortcut-title");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.add_css_class("st-gesture-row");
    content.append(&title_label);
    let removed = matches!(row.kind, GestureRowKind::Removed { .. });
    let mut said = Vec::new();
    if removed {
        let tag = gtk::Label::new(Some(tr(msg!("Removed"))));
        tag.add_css_class(style::DIM);
        content.append(&tag);
    } else if !row.in_effect {
        let sign = message::icon(message::Kind::Warning);
        let text = tr(msg!("Another gesture takes its place"));
        sign.set_tooltip_text(Some(text));
        said.push(text.to_owned());
        content.append(&sign);
    }
    if let Some(lock) = row.lock() {
        let reason = lock.text().translated();
        let icon = gtk::Image::from_icon_name("changes-prevent-symbolic");
        icon.add_css_class("st-shortcut-lock");
        icon.add_css_class(style::DIM);
        icon.set_tooltip_text(Some(&reason));
        content.append(&icon);
        said.push(reason);
    }
    if matches!(
        row.kind,
        GestureRowKind::Changed { .. } | GestureRowKind::Removed { .. }
    ) {
        content.append(&restore_button(model, row, writable));
    }
    let gesture = row.line.gesture.label().translated();
    let gesture_label = gtk::Label::new(Some(&gesture));
    gesture_label.add_css_class(style::DIM);
    gesture_label.add_css_class("st-gesture-label");
    content.append(&gesture_label);
    let item = gtk::ListBoxRow::new();
    item.set_child(Some(&content));
    item.set_activatable(true);
    item.add_css_class("st-shortcut-item");
    let mut name = format!("{title}, {gesture}");
    if removed {
        name.push_str(", ");
        name.push_str(tr(msg!("Removed")));
    }
    item.update_property(&[gtk::accessible::Property::Label(&name)]);
    if !said.is_empty() {
        item.update_property(&[gtk::accessible::Property::Description(&said.join(" "))]);
    }
    item
}

/// The button that puts back the user's gesture that Sway Things changed or removes.
fn restore_button(model: &Model, row: &GestureRow, writable: bool) -> gtk::Button {
    let button = sway_things_ui::TurnButton::back();
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.set_sensitive(writable);
    let title = tr(msg!("Back to Your Config's Gesture"));
    button.set_tooltip_text(Some(title));
    button.update_property(&[gtk::accessible::Property::Label(title)]);
    let row = row.clone();
    button.connect_clicked(glib::clone!(
        #[weak]
        model,
        move |_| change_row(&model, &row, gestures::restore)
    ));
    button.upcast()
}

/// Stores the items `change` makes for `row`, a row of the list as shown, unless the gesture
/// changed since.
pub(super) fn change_row(
    model: &Model,
    row: &GestureRow,
    change: fn(&[String], &GestureRow) -> Vec<String>,
) {
    store(model, |listing, items| {
        let now = listing.index_of(row).and_then(|at| listing.rows().get(at));
        now.map_or_else(|| items.to_vec(), |now| change(items, now))
    });
}

/// Stores the items `change` makes of the items stored now, for the gestures of `model` with the
/// changes in progress done.
pub(super) fn store(model: &Model, change: impl FnOnce(&GestureListing, &[String]) -> Vec<String>) {
    let Some(listing) = model.upcoming_gestures() else {
        return;
    };
    let items = model.list(GESTURES);
    let new = change(&listing, &items);
    if new != items {
        model.set(GESTURES, None, Value::List(new));
    }
}
