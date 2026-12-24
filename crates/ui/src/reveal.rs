// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Brings a row that was searched into the middle of its page, and lets it stand out for a moment.

use std::cell::Cell;

use gtk::glib;
use gtk::prelude::*;

use crate::Unfold;
use crate::motion::{self, Spring, Ticker};

/// The class of the row while it stands out.
const FOUND: &str = "st-found";

/// What stays free above a part that is higher than the page, in pixels.
const ABOVE: f64 = 16.0;

/// Where to scroll to for a part from `top` that is `high`, both on a page of `whole` of which
/// `shown` can be seen. It is in the middle, as far as the page goes on beyond it.
fn centered(top: f64, high: f64, shown: f64, whole: f64) -> f64 {
    let free = ((shown - high) / 2.0).max(ABOVE);
    // Whole pixels keep the texts sharp.
    (top - free).clamp(0.0, (whole - shown).max(0.0)).round()
}

/// Scrolls to `part` and lets it stand out. It may be on a page that is only about to be shown, or
/// in a section that is about to open. Once the user scrolls, the way is theirs.
pub fn reveal(part: &impl IsA<gtk::Widget>) {
    let part = part.as_ref();
    let way: Cell<Option<Spring>> = Cell::default();
    let last: Cell<Option<f64>> = Cell::default();
    let is_first = Cell::new(true);
    // It gets its frames only once it can be seen.
    Ticker::default().run(part, move |part, passed| {
        // In the first one, what opened or changed may not have its place yet.
        if is_first.replace(false) {
            stand_out(part);
            return glib::ControlFlow::Continue;
        }
        let area = part
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>();
        let place = area.as_ref().map(gtk::ScrolledWindow::vadjustment);
        let content = area
            .and_then(|area| area.child())
            .and_downcast::<gtk::Viewport>()
            .and_then(|view| view.child());
        // Where it is on the page, not in the window: that would change with each step on the way.
        let bounds = content.and_then(|content| {
            let bounds = part.compute_bounds(&content)?;
            Some((
                f64::from(bounds.y()) + f64::from(content.margin_top()),
                f64::from(bounds.height()),
            ))
        });
        let (Some(place), Some((top, high))) = (place, bounds) else {
            return glib::ControlFlow::Break;
        };
        let opens = part
            .ancestor(Unfold::static_type())
            .and_downcast::<Unfold>()
            .is_some_and(|fold| fold.is_moving());
        let is_theirs = last
            .get()
            .is_some_and(|last| (last - place.value()).abs() > 1.0);
        if is_theirs && !opens {
            return glib::ControlFlow::Break;
        }
        let to = centered(top, high, place.page_size(), place.upper());
        let mut spring = way
            .get()
            .unwrap_or_else(|| Spring::new(place.value(), motion::MOVE));
        if motion::enabled(part) {
            spring.aim(to);
            spring.step(passed);
        } else {
            spring.jump(to);
        }
        way.set(Some(spring));
        place.set_value(spring.value());
        last.set(Some(place.value()));
        if spring.at_rest() && !opens {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn stand_out(part: &gtk::Widget) {
    part.add_css_class(FOUND);
    let part = part.downgrade();
    glib::timeout_add_local_once(motion::FOUND_MARK.mul_f64(motion::slowdown()), move || {
        if let Some(part) = part.upgrade() {
            part.remove_css_class(FOUND);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::centered;

    fn is(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-9, "{found}, not {expected}");
    }

    #[test]
    fn a_row_comes_to_the_middle() {
        is(centered(1000.0, 50.0, 600.0, 3000.0), 725.0);
    }

    #[test]
    fn the_first_and_the_last_rows_stay_where_the_page_ends() {
        is(centered(100.0, 50.0, 600.0, 3000.0), 0.0);
        is(centered(2900.0, 50.0, 600.0, 3000.0), 2400.0);
        is(centered(300.0, 50.0, 600.0, 500.0), 0.0);
    }

    #[test]
    fn a_part_higher_than_the_page_shows_its_start() {
        is(centered(1000.0, 900.0, 600.0, 3000.0), 984.0);
    }
}
