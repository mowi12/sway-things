// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scrolls along with a part of a page that grows, so all of it can be seen.

use gtk::prelude::*;

/// What stays free above the part, for the heading over it, and below it, in pixels.
const ABOVE: f64 = 48.0;
const BELOW: f64 = 16.0;

/// How far to scroll for a part from `top` to `bottom` in an area that is `height` high: as little
/// as shows its end, and never so far that its start or the heading above leave the area.
fn needed(top: f64, bottom: f64, height: f64) -> f64 {
    (bottom + BELOW - height).min(top - ABOVE).max(0.0)
}

/// The way of the scrolled area around a part that grows.
#[derive(Debug)]
pub struct Follow {
    adjustment: gtk::Adjustment,
    from: f64,
    by: f64,
    last: f64,
}

impl Follow {
    /// The way for a part that starts with `head` and will end `more` pixels below the start of
    /// `body`. `None` if all of it is in view already, if nothing around it scrolls, or if `head`
    /// is out of view: then the user looks at something else and stays there.
    pub fn new(head: &gtk::Widget, body: &gtk::Widget, more: i32) -> Option<Self> {
        let area = body
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()?;
        let head = head.compute_bounds(&area)?;
        let (top, middle) = (f64::from(head.y()), f64::from(head.center().y()));
        let bottom = f64::from(body.compute_bounds(&area)?.y()) + f64::from(more);
        let adjustment = area.vadjustment();
        if !(0.0..=adjustment.page_size()).contains(&middle) {
            return None;
        }
        let by = needed(top, bottom, adjustment.page_size());
        let from = adjustment.value();
        (by >= 1.0).then_some(Self {
            adjustment,
            from,
            by,
            last: from,
        })
    }

    /// Goes to `part` of the way, for which the growing part must have its room already. Returns
    /// false once the user scrolls: then the way is theirs.
    pub fn go(&mut self, part: f64) -> bool {
        if (self.adjustment.value() - self.last).abs() > 1.0 {
            return false;
        }
        self.adjustment.set_value(self.from + self.by * part);
        self.last = self.adjustment.value();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::needed;

    fn is(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-9, "{found}, not {expected}");
    }

    #[test]
    fn what_is_in_view_stays_where_it_is() {
        is(needed(300.0, 500.0, 800.0), 0.0);
    }

    #[test]
    fn it_scrolls_only_as_far_as_the_end() {
        is(needed(600.0, 900.0, 800.0), 116.0);
    }

    #[test]
    fn the_heading_stays_when_the_part_is_higher_than_the_area() {
        is(needed(600.0, 2000.0, 800.0), 552.0);
        is(needed(20.0, 2000.0, 800.0), 0.0);
    }
}
