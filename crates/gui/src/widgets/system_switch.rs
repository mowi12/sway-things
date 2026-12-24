// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A switch for something of the system that takes a while: Wi-Fi, a VPN, the adapter of
//! Bluetooth, the time from the internet.
//!
//! The page says how to change it and shows what the system reports. One change runs at a time.
//! A click meanwhile takes the change back: the page cancels it if it can, and if it went through
//! anyway, the opposite follows. Every change ends with an answer, so the switch never waits
//! forever, and what the system reports in between doesn't end the wait too early. Why a change
//! failed shows below the switch's row.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use sway_things_ui::Switch;

use super::problem::{Problem, Trouble};

/// What came of a change.
pub type Answer = Result<(), Trouble>;

/// A [`Switch`] with the changes it runs and the place for what went wrong.
#[derive(Debug, Clone, Default)]
pub struct SystemSwitch {
    switch: Switch,
    problem: Problem,
    runs: Rc<Runs>,
}

/// What runs for a switch.
#[derive(Debug, Default)]
struct Runs {
    /// Whether a change of its own runs.
    now: Cell<bool>,
    /// What the change that runs is for.
    wanted: Cell<bool>,
    /// Whether it was clicked since that change began.
    clicked: Cell<bool>,
}

impl SystemSwitch {
    /// The switch itself, for its place, its name and the tests.
    pub fn widget(&self) -> &Switch {
        &self.switch
    }

    /// `line`, which holds the switch, with the place for what went wrong below it.
    pub fn row(&self, line: &gtk::Box) -> gtk::Box {
        self.problem.below(line, &self.switch)
    }

    /// What went wrong, for what the page finds out itself and for tests.
    pub fn problem(&self) -> &Problem {
        &self.problem
    }

    /// Whether a change of the switch runs.
    pub fn is_running(&self) -> bool {
        self.runs.now.get()
    }

    /// Shows that the system reports it `on`, unless a change of the switch still runs.
    pub fn show(&self, on: bool) {
        if !self.runs.now.get() {
            self.switch.set_state(on);
        }
    }

    /// Shows that something else is turning it `on` or off right now, unless a change of the
    /// switch still runs.
    pub fn show_going(&self, on: bool) {
        if !self.runs.now.get() {
            self.switch.expect(on);
        }
    }

    /// Has a click run `change` with what the user wants. A click meanwhile calls `cancel`, which
    /// may end the change early or do nothing. `done` hears once that it is over, after the switch
    /// shows what came of it. A failure shows below the row, unless the user took the change back.
    pub fn connect<F, Fut>(&self, change: F, cancel: impl Fn() + 'static, done: impl Fn() + 'static)
    where
        F: Fn(bool) -> Fut + 'static,
        Fut: Future<Output = Answer> + 'static,
    {
        let runs = Rc::clone(&self.runs);
        let problem = self.problem.clone();
        let calls = Rc::new((change, done));
        self.switch.connect_state_set(move |switch, on| {
            problem.clear();
            if runs.now.replace(true) {
                runs.clicked.set(true);
                if on != runs.wanted.get() {
                    cancel();
                }
                return glib::Propagation::Stop;
            }
            runs.wanted.set(on);
            let (switch, runs) = (switch.downgrade(), Rc::clone(&runs));
            let (problem, calls) = (problem.clone(), Rc::clone(&calls));
            glib::spawn_future_local(async move {
                let (change, done) = &*calls;
                let Some(answer) = run(&switch, &runs, change).await else {
                    return;
                };
                if let Err(trouble) = answer {
                    problem.say(&trouble);
                }
                done();
            });
            glib::Propagation::Stop
        });
    }
}

/// Runs changes until the system is as the user wants it, or one fails. `None` once the switch is
/// gone.
async fn run<F, Fut>(switch: &glib::WeakRef<Switch>, runs: &Runs, change: &F) -> Option<Answer>
where
    F: Fn(bool) -> Fut,
    Fut: Future<Output = Answer>,
{
    // What the system has, as far as the changes went through.
    let mut has = switch.upgrade()?.state();
    let answer = loop {
        let wanted = switch.upgrade()?.active();
        runs.wanted.set(wanted);
        runs.clicked.set(false);
        let answer = change(wanted).await;
        if answer.is_ok() {
            has = wanted;
        }
        let wants = switch.upgrade()?.active();
        if wants == has {
            // Done, or taken back before it went through.
            break if wants == wanted { answer } else { Ok(()) };
        }
        if wants == wanted && !runs.clicked.get() {
            break answer;
        }
    };
    runs.now.set(false);
    switch.upgrade()?.set_state(has);
    Some(answer)
}
