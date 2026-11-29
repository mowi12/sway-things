// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What one `changed` of the model costs: in a debug build with `SWAY_THINGS_MEASURE_CHANGED`
//! set, each emission writes to stderr how many callbacks it ran and how long they took. A
//! release build measures nothing.

use std::cell::Cell;
use std::sync::OnceLock;
use std::time::Instant;

/// The environment variable that turns the measurement on.
const VARIABLE: &str = "SWAY_THINGS_MEASURE_CHANGED";

thread_local! {
    /// The callbacks the emission in progress has run so far.
    static CALLED: Cell<usize> = const { Cell::new(0) };
}

/// Whether `changed` is measured: only in a debug build, and only with the variable set.
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| cfg!(debug_assertions) && std::env::var_os(VARIABLE).is_some())
}

/// Counts a callback of `changed` that runs.
pub(super) fn called() {
    if on() {
        CALLED.with(|called| called.set(called.get() + 1));
    }
}

/// Runs `emit`, the emission of `changed`, and writes what it cost when measuring.
pub(super) fn emission(emit: impl FnOnce()) {
    if !on() {
        emit();
        return;
    }
    let before = CALLED.with(|called| called.replace(0));
    let start = Instant::now();
    emit();
    let took = start.elapsed();
    // An emission inside a callback counts its callbacks for the outer one too.
    let callbacks = CALLED.with(|called| called.replace(before + called.get()));
    eprintln!(
        "sway-things-gui: changed: {callbacks} callbacks, {} µs",
        took.as_micros()
    );
}
