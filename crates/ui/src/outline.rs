// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! An outline that closes around something, from the middle of its start both ways.

use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};

/// How wide the line is, in pixels.
const WIDE: f32 = 2.0;

/// What the stylesheet says about the line. In CSS it is `.st-outline`: its color, and as its size
/// the radius of a control and that of a corner that touches another part.
#[derive(Debug)]
pub struct Line(gtk::Box);

impl Default for Line {
    fn default() -> Self {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line.add_css_class("st-outline");
        line.set_can_target(false);
        Self(line)
    }
}

impl Line {
    pub fn set_parent(&self, parent: &impl IsA<gtk::Widget>) {
        self.0.set_parent(parent);
    }

    pub fn unparent(&self) {
        self.0.unparent();
    }

    /// It has to be in the layout, but takes no part in it.
    pub fn allocate(&self) {
        let (wide, high) = self.sizes();
        self.0.allocate(wide, high, -1, None);
    }

    pub fn color(&self) -> gdk::RGBA {
        self.0.color()
    }

    #[expect(clippy::cast_precision_loss, reason = "a few pixels")]
    pub fn radii(&self) -> (f32, f32) {
        let (round, small) = self.sizes();
        (round as f32, small as f32)
    }

    fn sizes(&self) -> (i32, i32) {
        let size = |orientation| self.0.measure(orientation, -1).0;
        (
            size(gtk::Orientation::Horizontal),
            size(gtk::Orientation::Vertical),
        )
    }
}

/// Draws `part` (0 to 1) of the outline of `area`, whose corners have `radii`, clockwise from the
/// upper left one.
pub fn close_around(
    snapshot: &gtk::Snapshot,
    area: &graphene::Rect,
    radii: [f32; 4],
    part: f32,
    color: &gdk::RGBA,
) {
    if part <= 0.01 {
        return;
    }
    let half = WIDE / 2.0;
    let area = area.inset_r(half, half);
    let most = (area.height() / 2.0).min(area.width() / 2.0).max(0.5);
    let [upper_left, upper_right, lower_right, lower_left] =
        radii.map(|radius| (radius - half).clamp(0.5, most));
    let (left, top) = (area.x(), area.y());
    let (right, bottom) = (left + area.width(), top + area.height());
    let whole = gsk::PathBuilder::new();
    whole.move_to(left, area.center().y());
    for (radius, x, y, end_x, end_y) in [
        (upper_left, left, top + upper_left, left + upper_left, top),
        (
            upper_right,
            right - upper_right,
            top,
            right,
            top + upper_right,
        ),
        (
            lower_right,
            right,
            bottom - lower_right,
            right - lower_right,
            bottom,
        ),
        (
            lower_left,
            left + lower_left,
            bottom,
            left,
            bottom - lower_left,
        ),
    ] {
        whole.line_to(x, y);
        whole.svg_arc_to(radius, radius, 0.0, false, true, end_x, end_y);
    }
    whole.close();
    let whole = whole.to_path();
    let stroke = gsk::Stroke::new(WIDE);
    stroke.set_line_cap(gsk::LineCap::Round);
    if part >= 0.995 {
        snapshot.append_stroke(&whole, &stroke, color);
        return;
    }
    let measure = gsk::PathMeasure::new(&whole);
    let long = measure.length();
    let reached = long * part / 2.0;
    for (from, to) in [(0.0, reached), (long - reached, long)] {
        if let (Some(from), Some(to)) = (measure.point(from), measure.point(to)) {
            let piece = gsk::PathBuilder::new();
            piece.add_segment(&whole, &from, &to);
            snapshot.append_stroke(&piece.to_path(), &stroke, color);
        }
    }
}
