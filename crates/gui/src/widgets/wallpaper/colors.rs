// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Colors tab, and the conversions between the colors of sway and of GTK.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use sway_things_core::command::Color;
use sway_things_core::registry::Value;
use sway_things_core::registry::wallpaper::{COLOR, IMAGE};

use super::{COLORS, Look, SWATCH, Ui, index};
use crate::i18n::{msg, tr};
use crate::widgets::pickers::ColorPick;
use sway_things_ui::tile::{keep_shape, pick, picks_one, tile};

impl Ui {
    /// The colors to pick.
    pub(super) fn colors_tab(self: &Rc<Self>) -> gtk::Box {
        let tab = gtk::Box::new(gtk::Orientation::Vertical, 10);
        for color in COLORS {
            let swatch = gtk::Picture::for_paintable(&solid(color));
            swatch.set_content_fit(gtk::ContentFit::Fill);
            swatch.set_can_shrink(true);
            swatch.add_css_class("st-wallpaper-swatch");
            let child = tile(&swatch, &color.to_string());
            keep_shape(&child, SWATCH);
            child.set_tooltip_text(Some(&color.to_string()));
            self.colors.append(&child);
        }
        tab.append(&self.colors);
        let weak = Rc::downgrade(self);
        picks_one(&self.colors, move |child| {
            let color = index(child).and_then(|index| COLORS.get(index).copied());
            if let (Some(ui), Some(color)) = (weak.upgrade(), color) {
                ui.pick_color(color);
            }
        });
        tab
    }

    /// Marks the color `target` shows, if it is one of those offered and shows without a picture.
    pub(super) fn refresh_colors(&self, target: Option<&str>) {
        let shown = (self.look(target) == Look::Color && !self.own_keys(target).is_empty())
            .then(|| self.color_value(target));
        let child = COLORS
            .iter()
            .position(|color| Some(*color) == shown)
            .and_then(|index| i32::try_from(index).ok())
            .and_then(|index| self.colors.child_at_index(index));
        pick(&self.colors, child.as_ref());
    }

    /// _Other Color…_, beside the tabs.
    pub(super) fn color_actions(self: &Rc<Self>) -> gtk::MenuButton {
        let weak = Rc::downgrade(self);
        let other = ColorPick::labeled(tr(msg!("Other Color…")), move || {
            Some(weak.upgrade()?.color.color())
        });
        let weak = Rc::downgrade(self);
        other.connect_picked(move |color| {
            if let Some(ui) = weak.upgrade() {
                ui.pick_color(color);
            }
        });
        other.button
    }

    /// Fills the edited output with `color` alone.
    pub(super) fn pick_color(&self, color: Color) {
        self.set(COLOR, Value::Color(color));
        let target = self.target();
        if matches!(self.value(IMAGE, target.as_deref()), Some(Value::Text(image)) if !image.is_empty())
        {
            self.set(IMAGE, Value::Text(String::new()));
        }
        self.leave_collection();
    }
}

/// A texture of one pixel in `color`, which a picture stretches over its size.
pub(super) fn solid(color: Color) -> gdk::Texture {
    let bytes = glib::Bytes::from_owned(color.channels());
    gdk::MemoryTexture::new(1, 1, gdk::MemoryFormat::R8g8b8, &bytes, 3).upcast()
}
