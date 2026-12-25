// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The way of a slider's handle. GTK draws the handle within the track, but reads the pointer as if
//! the handle had no width: it would jump as soon as it is taken. So the pointer is followed here.
//!
//! All places are the middle of the handle, in pixels along the scale.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, graphene};

/// How far the pointer has to go until it drags the handle, in pixels, so a click moves nothing.
const STARTS: f64 = 3.0;

/// The pointer while its button is down.
#[derive(Debug, Clone, Copy)]
struct Drag {
    /// Where it was pressed, and where it is now.
    pressed: f64,
    pointer: f64,
    /// Where the handle was, if it was pressed there. A press elsewhere brings it to the pointer.
    taken: Option<f64>,
    /// Whether it went far enough to drag the handle.
    moves: bool,
}

impl Drag {
    fn new(pointer: f64, taken: Option<f64>) -> Self {
        Self {
            pressed: pointer,
            pointer,
            taken,
            moves: false,
        }
    }

    fn go(mut self, pointer: f64) -> Self {
        self.pointer = pointer;
        self.moves |= (pointer - self.pressed).abs() >= STARTS;
        self
    }

    /// Where the handle goes, unless it stays where it is.
    fn place(self) -> Option<f64> {
        match self.taken {
            Some(_) if !self.moves => None,
            Some(taken) => Some(taken + self.pointer - self.pressed),
            None => Some(self.pointer),
        }
    }
}

/// GTK's part of `scale` that is the handle.
pub fn handle(scale: &gtk::Scale) -> Option<gtk::Widget> {
    let mut part = scale.first_child();
    while let Some(widget) = part {
        if widget.css_name() == "slider" {
            return Some(widget);
        }
        part = widget
            .first_child()
            .filter(|_| widget.css_name() == "trough")
            .or_else(|| widget.next_sibling());
    }
    None
}

/// How much of the track the handle takes. Its margins may be negative, and then it is less than
/// its width.
pub fn length(scale: &gtk::Scale) -> f64 {
    let handle = handle(scale);
    let long = handle.map(|handle| handle.measure(gtk::Orientation::Horizontal, -1).1);
    f64::from(long.unwrap_or_default())
}

/// Where the handle is at `value`.
pub fn place(scale: &gtk::Scale, value: f64) -> Option<f64> {
    let adjustment = scale.adjustment();
    let whole = adjustment.upper() - adjustment.lower();
    if whole <= 0.0 {
        return None;
    }
    let (track, long) = (scale.range_rect(), length(scale));
    let part = (value - adjustment.lower()) / whole;
    let is_mirrored = scale.direction() == gtk::TextDirection::Rtl;
    let part = if is_mirrored { 1.0 - part } else { part };
    Some(f64::from(track.x()) + long / 2.0 + (f64::from(track.width()) - long) * part)
}

/// The value for the handle at `place`, in whole steps of `step`: the opposite of [`place`].
pub fn value(scale: &gtk::Scale, place: f64, step: f64) -> Option<f64> {
    let adjustment = scale.adjustment();
    let (low, high) = (adjustment.lower(), adjustment.upper());
    let (from, to) = (self::place(scale, low)?, self::place(scale, high)?);
    if (to - from).abs() < 1.0 {
        return None;
    }
    let value = low + (high - low) * (place - from) / (to - from);
    let value = if step > 0.0 {
        low + ((value - low) / step).round() * step
    } else {
        value
    };
    Some(value.clamp(low, high))
}

/// Where the handle is at the two ends, the left one first.
pub fn ends(scale: &gtk::Scale) -> Option<(f64, f64)> {
    let adjustment = scale.adjustment();
    let (low, high) = (
        place(scale, adjustment.lower())?,
        place(scale, adjustment.upper())?,
    );
    Some((low.min(high), low.max(high)))
}

/// Lets the handle of `scale` go where the pointer goes. `held` may give another value than that at
/// a place: it gets where the handle was taken, if it was, and the place.
pub fn follow_pointer(
    scale: &gtk::Scale,
    held: impl Fn(Option<f64>, f64) -> Option<f64> + 'static,
) {
    let drag: Rc<Cell<Option<Drag>>> = Rc::default();
    let events = gtk::EventControllerLegacy::new();
    events.set_propagation_phase(gtk::PropagationPhase::Capture);
    events.connect_event(glib::clone!(
        #[weak]
        scale,
        #[strong]
        drag,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, event| {
            note(&scale, event, &drag);
            glib::Propagation::Proceed
        }
    ));
    scale.add_controller(events);
    scale.connect_change_value(move |scale, scroll, wanted| {
        // The keys change it as GTK does.
        let (gtk::ScrollType::Jump, Some((start, end))) = (scroll, ends(scale)) else {
            return glib::Propagation::Proceed;
        };
        let (taken, to) = if let Some(now) = drag.get() {
            let Some(to) = now.place() else {
                return glib::Propagation::Stop;
            };
            (now.taken, to.clamp(start, end))
        } else if let Some(to) = place(scale, wanted) {
            // Something else than the pointer, such as the wheel, whose way may be less than a step.
            let Some(value) = held(None, to) else {
                return glib::Propagation::Proceed;
            };
            scale.set_value(value);
            return glib::Propagation::Stop;
        } else {
            return glib::Propagation::Proceed;
        };
        if let Some(value) =
            held(taken, to).or_else(|| value(scale, to, scale.adjustment().step_increment()))
        {
            scale.set_value(value);
        }
        glib::Propagation::Stop
    });
}

/// Keeps `drag` at what the pointer or a finger does.
fn note(scale: &gtk::Scale, event: &gdk::Event, drag: &Cell<Option<Drag>>) {
    use gdk::EventType as Type;
    match event.event_type() {
        Type::ButtonRelease | Type::TouchEnd | Type::TouchCancel | Type::GrabBroken => {
            drag.set(None);
        }
        Type::ButtonPress | Type::TouchBegin => {
            let Some(pointer) = pointer(scale, event) else {
                return;
            };
            let is_on_handle = handle(scale)
                .and_then(|handle| handle.compute_bounds(scale))
                .is_some_and(|area| {
                    let (start, wide) = (f64::from(area.x()), f64::from(area.width()));
                    (start..=start + wide).contains(&pointer)
                });
            let taken = place(scale, scale.value()).filter(|_| is_on_handle);
            drag.set(Some(Drag::new(pointer, taken)));
        }
        Type::MotionNotify | Type::TouchUpdate => {
            if let Some((now, pointer)) = drag.get().zip(pointer(scale, event)) {
                drag.set(Some(now.go(pointer)));
            }
        }
        _ => {}
    }
}

/// Where the pointer is along `scale`.
fn pointer(scale: &gtk::Scale, event: &gdk::Event) -> Option<f64> {
    let ((x, y), native) = event.position().zip(scale.native())?;
    let (left, top) = native.surface_transform();
    #[expect(clippy::cast_possible_truncation, reason = "a place in pixels")]
    let point = graphene::Point::new((x - left) as f32, (y - top) as f32);
    let point = native.compute_point(scale, &point)?;
    Some(f64::from(point.x()))
}

#[cfg(test)]
mod tests {
    use super::Drag;

    #[test]
    fn a_click_on_the_handle_moves_nothing() {
        let drag = Drag::new(108.0, Some(100.0));
        assert_eq!(drag.place(), None);
        assert_eq!(drag.go(110.0).place(), None);
    }

    #[test]
    fn a_taken_handle_goes_as_far_as_the_pointer_and_back() {
        let drag = Drag::new(108.0, Some(100.0)).go(128.0);
        assert_eq!(drag.place(), Some(120.0));
        assert_eq!(drag.go(108.0).place(), Some(100.0));
    }

    #[test]
    fn a_press_beside_the_handle_brings_it_to_the_pointer() {
        let drag = Drag::new(40.0, None);
        assert_eq!(drag.place(), Some(40.0));
        assert_eq!(drag.go(41.0).place(), Some(41.0));
    }
}
