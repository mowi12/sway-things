// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The place of a small bar: a bar at its real size, scaled down and cut to the width there is, over
//! the wallpaper.

use gtk::glib;
use gtk::prelude::*;

/// How wide a small bar is drawn at least before it is scaled down, in pixels; it fills its place.
const BAR_WIDTH: i32 = 400;
/// How much smaller than the real bar a small one is shown.
const SCALE: f64 = 0.55;

/// The rule that scales the small bars down, for the stylesheet that draws them.
pub fn scale_rule() -> String {
    format!(".st-bar-scale {{ transform: scale({SCALE}); transform-origin: 0 0; }}\n")
}

/// The place of a small bar that is `height` pixels high at real size with its margins, or as high as
/// its items need without: the box it goes in at real size, scaled down by [`scale_rule`] and cut to
/// the place, over the wallpaper's area. Returns the place, the box and the area.
pub fn thumbnail(height: Option<i32>) -> (gtk::Overlay, gtk::Box, gtk::DrawingArea) {
    // At real size in `holder`, scaled down by the rule of `.st-bar-scale`, and cut to the
    // place by `clip`, over a slice of the wallpaper.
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
    clip.set_min_content_width(scaled(BAR_WIDTH));
    let cut = move |clip: &gtk::ScrolledWindow, height: i32| {
        // The least may never be above the most.
        clip.set_max_content_height(-1);
        clip.set_min_content_height(scaled(height));
        clip.set_max_content_height(scaled(height));
    };
    cut(&clip, height.unwrap_or(0));
    clip.set_child(Some(&holder));
    // The bar is as wide as its place once scaled down.
    let width = std::cell::Cell::new(0);
    let needed = std::cell::Cell::new(0);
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
        if height.is_none()
            && let Some(holder) = fill.upgrade()
        {
            let now = holder.measure(gtk::Orientation::Vertical, -1).1.min(400);
            if needed.replace(now) != now {
                cut(clip, now);
            }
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
