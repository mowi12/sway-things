// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The dot that opens into a turning ring, drawn: what every control that waits has in common.
//!
//! On the way from the dot to the ring it gets smaller first, so it seems to gather before it
//! opens, and the same way back. One shape does it all: an arc whose stroke is as wide as its
//! radius fills a disc, and a thin one with a gap is a ring.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use gtk::prelude::*;
use gtk::{gdk, graphene, gsk};

/// How much of its size the dot loses halfway to the ring.
const GATHER: f64 = 0.45;
/// The width of the ring's line, of its radius.
const LINE: f64 = 0.28;
/// The gap of the open ring, of a full turn.
const GAP: f64 = 0.3;

/// The shape between a dot and a ring.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shape {
    /// The outer radius.
    radius: f64,
    /// The width of the line: as wide as the radius, it fills the disc.
    line: f64,
    /// How far around the line goes, in radians.
    sweep: f64,
}

impl Shape {
    /// The shape `open` (0 … 1) of the way from a dot of the radius `dot` to a ring of `ring`.
    fn new(dot: f64, ring: f64, open: f64) -> Self {
        let open = open.clamp(0.0, 1.0);
        let radius = (dot + (ring - dot) * open) * (1.0 - GATHER * (PI * open).sin());
        // The first half gathers, the second opens.
        let half = ((open - 0.5) * 2.0).clamp(0.0, 1.0);
        let ease = half * half * (3.0 - 2.0 * half);
        Self {
            radius,
            line: radius * (1.0 - (1.0 - LINE) * ease),
            sweep: TAU * (1.0 - GAP * ease),
        }
    }

    fn is_disc(self) -> bool {
        TAU - self.sweep < 0.01
    }
}

/// Where and how large a dot or ring is drawn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ring {
    /// Its center.
    pub center: (f64, f64),
    /// The radius of the dot.
    pub dot: f64,
    /// The outer radius of the open ring.
    pub opened: f64,
    /// 0 for the dot, 1 for the ring.
    pub open: f64,
    /// How far the ring has turned, in turns.
    pub turned: f64,
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "pixels of a small control, far below where f32 loses a pixel"
)]
fn point(x: f64, y: f64) -> graphene::Point {
    graphene::Point::new(x as f32, y as f32)
}

impl Ring {
    /// Draws it in `color`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "pixels of a small control, far below where f32 loses a pixel"
    )]
    pub(crate) fn draw(self, snapshot: &gtk::Snapshot, color: &gdk::RGBA) {
        let shape = Shape::new(self.dot, self.opened, self.open);
        let (x, y) = self.center;
        let path = gsk::PathBuilder::new();
        if shape.is_disc() {
            path.add_circle(&point(x, y), shape.radius as f32);
            snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, color);
            return;
        }
        let radius = shape.radius - shape.line / 2.0;
        let at = |angle: f64| (x + radius * angle.cos(), y + radius * angle.sin());
        let start = self.turned * TAU - FRAC_PI_2;
        let (from, to) = (at(start), at(start + shape.sweep));
        path.move_to(from.0 as f32, from.1 as f32);
        path.svg_arc_to(
            radius as f32,
            radius as f32,
            0.0,
            shape.sweep > PI,
            true,
            to.0 as f32,
            to.1 as f32,
        );
        let stroke = gsk::Stroke::new(shape.line as f32);
        stroke.set_line_cap(gsk::LineCap::Round);
        snapshot.append_stroke(&path.to_path(), &stroke, color);
    }
}

/// Draws three dots in the place of a ring: the sign of a wait where nothing may move.
#[expect(
    clippy::cast_possible_truncation,
    reason = "pixels of a small control, far below where f32 loses a pixel"
)]
pub(crate) fn draw_still(
    snapshot: &gtk::Snapshot,
    center: (f64, f64),
    radius: f64,
    color: &gdk::RGBA,
) {
    let path = gsk::PathBuilder::new();
    for step in [-1.0, 0.0, 1.0] {
        path.add_circle(
            &point(center.0 + step * radius * 0.8, center.1),
            (radius * 0.26) as f32,
        );
    }
    snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, color);
}

/// Draws a knob as wide as `wide` with three dots cut out of it: a control that is on or off and
/// waits where nothing may move.
#[expect(
    clippy::cast_possible_truncation,
    reason = "pixels of a small control, far below where f32 loses a pixel"
)]
pub(crate) fn draw_still_knob(
    snapshot: &gtk::Snapshot,
    (x, y): (f64, f64),
    wide: f64,
    radius: f64,
    color: &gdk::RGBA,
) {
    let area = graphene::Rect::new(
        (x - wide / 2.0) as f32,
        (y - radius) as f32,
        wide as f32,
        (radius * 2.0) as f32,
    );
    let path = gsk::PathBuilder::new();
    path.add_rounded_rect(&gsk::RoundedRect::from_rect(area, radius as f32));
    for step in [-1.0, 0.0, 1.0] {
        path.add_circle(&point(x + step * radius * 0.68, y), (radius * 0.23) as f32);
    }
    snapshot.append_fill(&path.to_path(), gsk::FillRule::EvenOdd, color);
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::Shape;

    #[test]
    fn it_starts_as_a_disc_gathers_and_ends_as_a_ring_with_a_gap() {
        let dot = Shape::new(8.0, 7.0, 0.0);
        assert!(dot.is_disc());
        assert!((dot.radius - 8.0).abs() < 1e-9 && (dot.line - dot.radius).abs() < 1e-9);
        let half = Shape::new(8.0, 7.0, 0.5);
        assert!(half.is_disc() && half.radius < 5.0, "{half:?}");
        let ring = Shape::new(8.0, 7.0, 1.0);
        assert!(!ring.is_disc() && ring.sweep < 0.8 * TAU, "{ring:?}");
        assert!(
            (ring.radius - 7.0).abs() < 1e-9 && ring.line < 2.5,
            "{ring:?}"
        );
    }

    #[test]
    fn it_never_leaves_the_control_or_vanishes() {
        for step in 0..=100 {
            let shape = Shape::new(8.0, 7.0, f64::from(step) / 100.0);
            assert!(shape.radius > 3.0 && shape.radius <= 8.0, "{shape:?}");
            assert!(shape.line > 0.0 && shape.line <= shape.radius, "{shape:?}");
        }
    }
}
