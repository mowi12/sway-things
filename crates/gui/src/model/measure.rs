// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What one `changed` of the model costs: in a debug build with `SWAY_THINGS_MEASURE_CHANGED`
//! set, each emission writes to stderr how many callbacks it ran and how long they took, followed
//! by its slowest callbacks with the place they subscribed; a page can time steps of its own
//! work with [`part`]. A release build measures nothing.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::panic::Location;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The environment variable that turns the measurement on.
const VARIABLE: &str = "SWAY_THINGS_MEASURE_CHANGED";

/// How many of the slowest callbacks an emission names.
const SLOWEST: usize = 5;

thread_local! {
    /// The callbacks the emission in progress has run so far: where each subscribed, and how
    /// long it took.
    static CALLED: RefCell<Vec<(&'static Location<'static>, Duration)>> =
        const { RefCell::new(Vec::new()) };
}

/// Whether `changed` is measured: only in a debug build, and only with the variable set.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(debug_assertions) && std::env::var_os(VARIABLE).is_some())
}

/// Runs `callback`, a callback of `changed` that subscribed at `subscribed`, and times it when
/// measuring.
pub(super) fn called(subscribed: &'static Location<'static>, callback: impl FnOnce()) {
    if !on() {
        callback();
        return;
    }
    let start = Instant::now();
    callback();
    let took = start.elapsed();
    CALLED.with(|called| called.borrow_mut().push((subscribed, took)));
}

/// Runs `step`, a part of the work of a page, and writes how long it took as part `name` when
/// measuring; inside an emission, before the emission's own lines.
pub(crate) fn part<T>(name: &str, step: impl FnOnce() -> T) -> T {
    if !on() {
        return step();
    }
    let start = Instant::now();
    let result = step();
    eprintln!(
        "sway-things-gui: changed: part {name}, {} µs",
        start.elapsed().as_micros()
    );
    result
}

/// Runs `emit`, the emission of `changed`, and writes what it cost when measuring.
pub(super) fn emission(emit: impl FnOnce()) {
    if !on() {
        emit();
        return;
    }
    let outer = CALLED.with(RefCell::take);
    let start = Instant::now();
    emit();
    let took = start.elapsed();
    let mut called = CALLED.with(|called| called.replace(Vec::new()));
    let callbacks = called.len();
    eprintln!(
        "sway-things-gui: changed: {callbacks} callbacks, {} µs",
        took.as_micros()
    );
    for (subscribed, took) in slowest(&mut called) {
        eprintln!(
            "sway-things-gui: changed: callback {subscribed}, {} µs",
            took.as_micros()
        );
    }
    // An emission inside a callback counts its callbacks for the outer one too.
    let mut all = outer;
    all.append(&mut called);
    CALLED.with(|inner| inner.replace(all));
}

/// The slowest of `called`, the slowest first, at most [`SLOWEST`] of them.
fn slowest<'a>(
    called: &'a mut [(&'static Location<'static>, Duration)],
) -> &'a [(&'static Location<'static>, Duration)] {
    called.sort_by_key(|(_, took)| Reverse(*took));
    let shown = called.len().min(SLOWEST);
    called.get(..shown).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::panic::Location;
    use std::time::Duration;

    use super::{SLOWEST, slowest};

    #[test]
    fn the_slowest_callbacks_come_first_and_are_few() {
        let here = Location::caller();
        let mut called: Vec<_> = (0..8u64)
            .map(|micros| (here, Duration::from_micros(micros)))
            .collect();
        let shown: Vec<_> = slowest(&mut called).iter().map(|(_, took)| *took).collect();
        assert_eq!(shown.len(), SLOWEST);
        assert_eq!(shown.first(), Some(&Duration::from_micros(7)));
        assert_eq!(shown.last(), Some(&Duration::from_micros(3)));
        assert_eq!(slowest(&mut []), []);
    }
}
