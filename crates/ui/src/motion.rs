// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How things move: the durations, the [`Spring`] and the [`Ticker`] that steps it once per frame.
//!
//! No other module names a duration of an animation. Input works during every movement, and a new
//! goal starts from where a thing is and how fast it moves. Without animations (the desktop's
//! setting, or its wish for reduced motion) a component jumps to its end.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

mod spring;

pub use spring::Spring;

/// Press and release.
pub const PRESS: Duration = Duration::from_millis(100);
/// Hover, a change of color, a small part that fades.
pub const STATE: Duration = Duration::from_millis(150);
/// Something that travels or changes its size.
pub const MOVE: Duration = Duration::from_millis(280);
/// The front edge of something that stretches on its way, and a line that draws itself.
pub const LEAD: Duration = Duration::from_millis(190);
/// A list that spreads out over the page, and goes back.
pub const SPREAD: Duration = Duration::from_millis(400);
/// How long a control waits for the system before it says so. An answer within it shows no ring.
pub const GRACE: Duration = Duration::from_millis(120);
/// One turn of the ring of a control that waits.
pub const TURN: Duration = Duration::from_millis(900);

/// A ring that goes out from a handle that clicks into place.
pub const RING: Duration = Duration::from_millis(450);
/// A page that fades out, and the next one that comes in after it.
pub const PAGE_OUT: Duration = Duration::from_millis(110);
/// See [`PAGE_OUT`].
pub const PAGE_IN: Duration = Duration::from_millis(380);
/// How long a tick stays that says that something was taken.
pub const SAID: Duration = Duration::from_millis(1400);

/// How long a row stands out that a search led to.
pub const FOUND: Duration = Duration::from_millis(1800);
/// How long it is marked, a little longer than it takes to fade.
pub const FOUND_MARK: Duration = Duration::from_millis(1900);

/// The longest step of a frame. After a pause (a hidden window, a blocked main loop) a movement
/// goes on from where it was, instead of jumping.
const LONGEST_STEP: Duration = Duration::from_millis(50);

thread_local! {
    static SLOWDOWN: Cell<f64> = const { Cell::new(1.0) };
}

/// `duration` in milliseconds as GTK's own transitions want it, with the slowdown.
pub fn milliseconds(duration: Duration) -> u32 {
    u32::try_from(duration.mul_f64(slowdown()).as_millis()).unwrap_or(0)
}

/// Makes every movement `factor` times as long, to tune it or to look at it closely in the gallery.
pub fn set_slowdown(factor: f64) {
    SLOWDOWN.set(factor.clamp(0.1, 20.0));
}

/// How many times as long a movement takes now: 1 outside the gallery.
pub fn slowdown() -> f64 {
    SLOWDOWN.get()
}

/// Whether `widget` may move: the desktop has animations on and doesn't ask for reduced motion
/// (which GTK knows since 4.22).
pub fn enabled(widget: &impl IsA<gtk::Widget>) -> bool {
    let settings = widget.as_ref().settings();
    if !settings.is_gtk_enable_animations() {
        return false;
    }
    if settings
        .find_property("gtk-interface-reduced-motion")
        .is_none()
    {
        return true;
    }
    let value = settings.property_value("gtk-interface-reduced-motion");
    glib::EnumValue::from_value(&value).is_none_or(|(_, value)| value.nick() != "reduce")
}

/// Calls a function of a widget once per frame while it moves, and not at all while it rests.
#[derive(Debug, Default)]
pub struct Ticker {
    running: Rc<Cell<bool>>,
}

impl Ticker {
    /// Whether frames are asked for now.
    pub fn is_running(&self) -> bool {
        self.running.get()
    }

    /// Calls `frame` with the time since the last frame until it breaks. Does nothing while an
    /// earlier call still runs.
    pub fn run<W: IsA<gtk::Widget>>(
        &self,
        widget: &W,
        frame: impl Fn(&W, Duration) -> glib::ControlFlow + 'static,
    ) {
        if self.running.replace(true) {
            return;
        }
        let running = Rc::clone(&self.running);
        let last = Cell::new(None);
        widget.add_tick_callback(move |widget, clock| {
            let now = clock.frame_time();
            let passed = last
                .replace(Some(now))
                .and_then(|last| u64::try_from(now - last).ok())
                .map_or(Duration::ZERO, Duration::from_micros)
                .min(LONGEST_STEP);
            let flow = frame(widget, passed.div_f64(slowdown()));
            running.set(flow.is_continue());
            flow
        });
    }
}
