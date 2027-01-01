// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The place of a small bar: a bar at its real size, scaled down and cut to the width there is, over
//! the wallpaper.

use gtk::glib;
use gtk::prelude::*;
use sway_things_core::bar::style::{Preset, preset_values};
use sway_things_core::registry::{Value, bar as keys};

/// How wide a card's bar is drawn at least before it is scaled down, in pixels; it fills the
/// card.
const BAR_WIDTH: i32 = 400;
/// How much smaller a card's bar is shown.
pub const SCALE: f64 = 0.55;

/// The integer `key` of `preset`, else `default`.
pub fn preset_integer(preset: &Preset, key: &str, default: i64) -> i64 {
    preset_values(preset.id)
        .iter()
        .find(|(preset_key, _)| *preset_key == key)
        .and_then(|(_, value)| match value {
            Value::Integer(number) => Some(*number),
            _ => None,
        })
        .unwrap_or(default)
}

/// The small bar of a card of `preset`: the box it goes in at real size, scaled down by the
/// rule of `.st-bar-scale` and cut to the card, over the wallpaper's area. Returns the thumbnail,
/// the box and the area.
pub fn thumbnail(preset: &Preset) -> (gtk::Overlay, gtk::Box, gtk::DrawingArea) {
    // At real size in `holder`, scaled down by the rule of `.st-bar-scale`, and cut to the
    // card by `clip`, over a slice of the wallpaper.
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
    holder.add_css_class("st-bar-scale");
    holder.set_halign(gtk::Align::Start);
    holder.set_valign(gtk::Align::Start);
    let clip = gtk::ScrolledWindow::new();
    clip.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
    clip.set_has_frame(false);
    clip.set_can_target(false);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "small pixel sizes, far below i32::MAX"
    )]
    let scaled = |pixels: i32| (f64::from(pixels) * SCALE).round() as i32;
    let height = [keys::MARGIN_TOP, keys::MARGIN_BOTTOM]
        .iter()
        .map(|key| preset_integer(preset, key, 0))
        .sum::<i64>()
        + preset_integer(preset, keys::HEIGHT, 30);
    let height = i32::try_from(height.clamp(0, 400)).unwrap_or(30);
    clip.set_min_content_width(scaled(BAR_WIDTH));
    clip.set_min_content_height(scaled(height));
    clip.set_max_content_height(scaled(height));
    clip.set_child(Some(&holder));
    // The bar is as wide as the card once scaled down.
    let width = std::cell::Cell::new(0);
    let fill = holder.downgrade();
    clip.add_tick_callback(move |clip, _| {
        let now = clip.width();
        if now > 0
            && width.replace(now) != now
            && let Some(holder) = fill.upgrade()
        {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a widget's width, far below i32::MAX"
            )]
            holder.set_size_request((f64::from(now) / SCALE).round() as i32, -1);
        }
        glib::ControlFlow::Continue
    });
    let wallpaper = gtk::DrawingArea::new();
    let stage = gtk::Overlay::new();
    stage.add_css_class("st-bar-backdrop");
    stage.add_css_class("st-bar-thumb");
    stage.set_overflow(gtk::Overflow::Hidden);
    stage.set_child(Some(&wallpaper));
    let over = gtk::Box::new(gtk::Orientation::Vertical, 0);
    over.append(&clip);
    stage.add_overlay(&over);
    stage.set_measure_overlay(&over, true);
    (stage, holder, wallpaper)
}
