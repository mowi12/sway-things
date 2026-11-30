// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A watch on the main context: the checks run the main loop one dispatch at a time
//! ([`iterate`], from `run_until`), and each dispatch is one source's callback, so one that takes
//! long is a blocking call on the main context, which the static analysis of the architecture test
//! may miss (a method call it can't follow, say). Each group of checks reports its slowest
//! dispatches ([`checked`]).
//!
//! The checks' own code runs between the dispatches and isn't timed, so it is never blamed. The
//! dispatches while a window that is shown hasn't painted its first frame don't count: GTK lays
//! out and draws the whole window then.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;

use super::Outcome;

/// How long a dispatch takes before it is noted.
const NOTED: Duration = Duration::from_millis(50);

/// How long a dispatch may take: longer is a blocking call on the main context. Generous for debug
/// builds drawing with the CPU in the containers; 100 ms would fail now and then.
const LIMIT: Duration = Duration::from_millis(250);

/// How many of the slowest dispatches a group reports.
const REPORTED: usize = 3;

thread_local! {
    /// The dispatches since the last [`checked`] that took [`NOTED`] or longer.
    static SLOW: RefCell<Vec<Duration>> = const { RefCell::new(Vec::new()) };
    /// The windows that painted a frame since they were first seen shown.
    static PAINTED: RefCell<Vec<glib::WeakRef<gtk::Window>>> = const { RefCell::new(Vec::new()) };
    /// The windows whose first frame is awaited.
    static AWAITED: RefCell<Vec<glib::WeakRef<gtk::Window>>> = const { RefCell::new(Vec::new()) };
}

/// Runs one dispatch of `context` and notes how long it took.
pub(crate) fn iterate(context: &glib::MainContext) {
    let first_frame = awaits_first_frame();
    let started = Instant::now();
    context.iteration(false);
    let took = started.elapsed();
    if took >= NOTED && !first_frame {
        SLOW.with(|slow| slow.borrow_mut().push(took));
    }
}

/// Whether a window that is shown hasn't painted its first frame yet; a window seen shown for the
/// first time is watched for it.
fn awaits_first_frame() -> bool {
    let mut awaits = false;
    for window in gtk::Window::list_toplevels() {
        let Ok(window) = window.downcast::<gtk::Window>() else {
            continue;
        };
        if !window.is_mapped() || listed(&PAINTED, &window) {
            continue;
        }
        awaits = true;
        if listed(&AWAITED, &window) {
            continue;
        }
        let Some(clock) = window.frame_clock() else {
            continue;
        };
        AWAITED.with(|awaited| awaited.borrow_mut().push(window.downgrade()));
        let painted = window.downgrade();
        let handler = std::rc::Rc::new(RefCell::new(None::<glib::SignalHandlerId>));
        let once = std::rc::Rc::clone(&handler);
        let id = clock.connect_after_paint(move |clock| {
            if let Some(window) = painted.upgrade() {
                PAINTED.with(|list| list.borrow_mut().push(window.downgrade()));
            }
            if let Some(id) = once.borrow_mut().take() {
                clock.disconnect(id);
            }
        });
        handler.replace(Some(id));
    }
    awaits
}

/// Whether `window` is in `list`.
fn listed(
    list: &'static std::thread::LocalKey<RefCell<Vec<glib::WeakRef<gtk::Window>>>>,
    window: &gtk::Window,
) -> bool {
    list.with(|list| {
        list.borrow()
            .iter()
            .any(|known| known.upgrade().as_ref() == Some(window))
    })
}

/// The slowest dispatches since the last call, slowest first.
fn take() -> Vec<Duration> {
    let mut slow = SLOW.with(|slow| std::mem::take(&mut *slow.borrow_mut()));
    slow.sort_unstable_by(|a, b| b.cmp(a));
    slow
}

/// What the dispatches of the checks of `group` took: a line with the slowest on stderr, and
/// the group's check of the main context, which fails if one took longer than [`LIMIT`].
pub(crate) fn checked(group: &str) -> (String, Outcome) {
    let slow = take();
    if !slow.is_empty() {
        let listed: Vec<String> = slow
            .iter()
            .take(REPORTED)
            .map(|took| format!("{} ms", took.as_millis()))
            .collect();
        eprintln!(
            "main context: the slowest dispatches of {group}: {}",
            listed.join(", ")
        );
    }
    let blocked: Vec<String> = slow
        .iter()
        .filter(|took| **took > LIMIT)
        .map(|took| format!("{} ms", took.as_millis()))
        .collect();
    let outcome = if blocked.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "  a callback on the main context took longer than {} ms: {}. Find the blocking call \
             (a file read, a process, a lock) and move it into gio::spawn_blocking",
            LIMIT.as_millis(),
            blocked.join(", ")
        ))
    };
    (
        format!("{group}: no callback blocks the main context"),
        outcome,
    )
}
