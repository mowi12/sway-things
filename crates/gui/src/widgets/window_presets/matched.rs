// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! _From the wallpaper_, below the color presets: a few colors taken from the picture a display
//! shows as its wallpaper (`theme::palette`), each a button with a focused window drawn in it. A
//! click makes it the focused window's colors (`palette::focused_values`), with the presets'
//! _Undo_; the button of the color in effect is checked. With displays that show different
//! pictures, a drop-down picks the display. The colors are taken again each time the page shows
//! and when the wallpaper changes on the model; the picture is read off the main loop.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::command::Color;
use sway_things_core::registry::Value;
use sway_things_core::registry::wallpaper::{COLLECTION, IMAGE};
use sway_things_core::registry::windows::{FOCUSED_CHILD_BORDER, FOCUSED_TEXT};
use sway_things_core::theme::palette;

use super::{Step, drawing, select, snapshot, value};
use crate::i18n::{msg, tr};
use crate::model::Model;
use crate::widgets::note::{Note, not_while_risky};
use crate::widgets::wallpaper::{palette_of, pictures_shown};

/// How many colors are offered at most.
const MOST: usize = 5;

/// The unfocused window in each drawing: a neutral gray, so the focused one stands out.
const UNFOCUSED: Color = Color::rgb(0x4a, 0x4a, 0x4a);

/// The part of the presets section with the colors of the wallpaper.
pub(super) struct Matched {
    pub(super) root: gtk::Box,
    displays: gtk::DropDown,
    flow: gtk::FlowBox,
    empty: gtk::Label,
    /// The displays with a picture, as the drop-down lists them.
    shown: RefCell<Vec<(String, PathBuf)>>,
    /// The buttons and their colors.
    buttons: RefCell<Vec<(Color, gtk::Button)>>,
    /// Counts the readings of a picture, so only the last one's colors are shown.
    reading: Cell<u64>,
    model: Model,
    before: Rc<RefCell<Option<Step>>>,
    note: Note,
}

impl Matched {
    /// The part, applied through `model`; `before` and `note` are the presets', for _Undo_.
    pub(super) fn new(model: &Model, before: Rc<RefCell<Option<Step>>>, note: Note) -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.add_css_class("st-window-match");
        root.set_margin_top(12);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let title = gtk::Label::new(Some(tr(msg!("From the wallpaper"))));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        let displays = crate::widgets::fields::drop_down(&[]);
        displays.set_valign(gtk::Align::Center);
        displays.set_visible(false);
        displays.update_property(&[gtk::accessible::Property::Label(tr(msg!("Display")))]);
        head.append(&title);
        head.append(&displays);
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(true);
        flow.set_min_children_per_line(2);
        flow.set_max_children_per_line(5);
        flow.set_column_spacing(8);
        flow.set_row_spacing(8);
        flow.update_property(&[gtk::accessible::Property::Label(tr(msg!(
            "Colors of the wallpaper"
        )))]);
        let empty = crate::widgets::text::wrapped(tr(msg!(
            "Set a picture as the wallpaper to take its colors"
        )));
        empty.add_css_class(crate::style::DIM);
        empty.set_visible(false);
        root.append(&head);
        root.append(&flow);
        not_while_risky(model, &flow);
        root.append(&empty);
        let matched = Rc::new(Self {
            root,
            displays,
            flow,
            empty,
            shown: RefCell::new(Vec::new()),
            buttons: RefCell::new(Vec::new()),
            reading: Cell::new(0),
            model: model.clone(),
            before,
            note,
        });
        let weak = Rc::downgrade(&matched);
        matched.displays.connect_selected_notify(move |_| {
            if let Some(matched) = weak.upgrade() {
                matched.read();
            }
        });
        // Taken each time the page shows, so a collection's picture that changed since (by
        // _Next Picture_ or its timer) brings its colors.
        let weak = Rc::downgrade(&matched);
        matched.root.connect_map(move |_| {
            if let Some(matched) = weak.upgrade() {
                matched.refresh();
            }
        });
        // The wallpaper changes on its page, or by a reset.
        let weak = Rc::downgrade(&matched);
        let handler = RefCell::new(Some(model.connect_changed_reading(
            BTreeSet::from([IMAGE, COLLECTION]),
            move |_| {
                if let Some(matched) = weak.upgrade() {
                    matched.refresh();
                }
            },
        )));
        matched.root.connect_destroy(glib::clone!(
            #[weak]
            model,
            move |_| {
                if let Some(handler) = handler.take() {
                    model.disconnect(handler);
                }
            }
        ));
        matched
    }

    /// Lists the displays with a picture again, then takes the colors of the one picked.
    fn refresh(self: &Rc<Self>) {
        let shown = pictures_shown(&self.model);
        if *self.shown.borrow() == shown && !shown.is_empty() {
            return;
        }
        let mut pictures: Vec<&PathBuf> = shown.iter().map(|(_, picture)| picture).collect();
        pictures.sort();
        pictures.dedup();
        let names: Vec<&str> = shown.iter().map(|(name, _)| name.as_str()).collect();
        let picked = self.displays.selected();
        self.shown.replace(shown.clone());
        self.displays.set_model(Some(&gtk::StringList::new(&names)));
        // The drop-down only where the displays show different pictures.
        self.displays.set_visible(pictures.len() > 1);
        let index = if picked < u32::try_from(names.len()).unwrap_or(0) {
            picked
        } else {
            0
        };
        // Setting it reads the picture through the handler; setting the same index doesn't.
        if self.displays.selected() == index {
            self.read();
        } else {
            self.displays.set_selected(index);
        }
    }

    /// Takes the colors of the picked display's picture, off the main loop.
    fn read(self: &Rc<Self>) {
        let index = usize::try_from(self.displays.selected()).unwrap_or(0);
        let picture = {
            let shown = self.shown.borrow();
            shown
                .get(index)
                .or_else(|| shown.first())
                .map(|(_, picture)| picture.clone())
        };
        let reading = self.reading.get() + 1;
        self.reading.set(reading);
        let Some(picture) = picture else {
            self.show(&[]);
            return;
        };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let colors = palette_of(picture, MOST).await;
            if let Some(matched) = weak.upgrade() {
                if matched.reading.get() == reading {
                    matched.show(&colors);
                }
            }
        });
    }

    /// Shows a button for each of `colors`, or the hint without any.
    fn show(self: &Rc<Self>, colors: &[Color]) {
        self.flow.remove_all();
        let mut buttons = Vec::new();
        for color in colors {
            let button = self.button(*color);
            let child = gtk::FlowBoxChild::new();
            child.set_focusable(false);
            child.set_child(Some(&button));
            self.flow.append(&child);
            buttons.push((*color, button));
        }
        self.buttons.replace(buttons);
        self.flow.set_visible(!colors.is_empty());
        self.empty.set_visible(colors.is_empty());
        self.mark();
    }

    /// The button of `color`: a focused window drawn in its colors.
    fn button(self: &Rc<Self>, color: Color) -> gtk::Button {
        let values = palette::focused_values(color);
        let text = values
            .iter()
            .find_map(|(key, value)| match value {
                Value::Color(text) if *key == FOCUSED_TEXT => Some(*text),
                _ => None,
            })
            .unwrap_or(Color::rgb(0xff, 0xff, 0xff));
        let button = gtk::Button::new();
        button.add_css_class("st-window-preset");
        button.set_child(Some(&drawing([color, color, text, UNFOCUSED])));
        button.set_tooltip_text(Some(&color.to_string()));
        button.update_property(&[
            gtk::accessible::Property::Label(&color.to_string()),
            gtk::accessible::Property::Description(tr(msg!(
                "Sets the focused window's colors to this color of the wallpaper"
            ))),
        ]);
        let weak = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            let Some(matched) = weak.upgrade() else {
                return;
            };
            matched.before.replace(Some(snapshot(&matched.model)));
            for (key, value) in palette::focused_values(color) {
                matched.model.set(key, None, value);
            }
            matched.note.show(tr(msg!(
                "Applied a color of the wallpaper to the focused window"
            )));
        });
        button
    }

    /// Checks the button of the color the focused window's border has.
    pub(super) fn mark(&self) {
        let current = match value(&self.model, FOCUSED_CHILD_BORDER) {
            Some(Value::Color(color)) => Some(color),
            _ => None,
        };
        for (color, button) in self.buttons.borrow().iter() {
            select(button, current == Some(*color));
        }
    }
}
