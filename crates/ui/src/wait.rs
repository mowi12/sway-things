// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a control that is on or off shows between a click and the answer of the system.
//!
//! The control knows two things: what the user wants, and what the system confirmed. Only an answer
//! ([`Wait::settle`]) ends a wait, and it always does, whichever way it went. A second click while
//! it waits takes the change back: the ring leans to the side it came from until the answer is
//! there.

use std::time::Duration;

use crate::motion::GRACE;

/// How far from the center the ring stands while a change is taken back.
const LEAN: f64 = 0.2;

/// A control that is on or off, and may be waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wait {
    wanted: bool,
    confirmed: bool,
    waiting: bool,
}

/// Where a control should go now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    /// The place of the knob: 0 is off, 1 is on.
    pub position: f64,
    /// 0 for a knob, 1 for a turning ring.
    pub open: f64,
    /// Whether the ring turns backwards, as a change is taken back.
    pub back: bool,
}

impl Wait {
    /// A control at rest.
    pub fn new(on: bool) -> Self {
        Self {
            wanted: on,
            confirmed: on,
            waiting: false,
        }
    }

    /// What the user wants.
    pub fn wanted(self) -> bool {
        self.wanted
    }

    /// What the system confirmed.
    pub fn confirmed(self) -> bool {
        self.confirmed
    }

    /// Whether the system still has to answer.
    pub fn is_waiting(self) -> bool {
        self.waiting
    }

    /// The user wants the other side: waits for the answer from now on.
    pub fn ask(&mut self) {
        self.wanted = !self.wanted;
        self.waiting = true;
    }

    /// The system is on its way to `on` without being asked here.
    pub fn expect(&mut self, on: bool) {
        self.wanted = on;
        self.waiting = true;
    }

    /// The system's answer: it is `on` now. After a failure that is what it was before.
    pub fn settle(&mut self, on: bool) {
        *self = Self::new(on);
    }

    /// Where the control goes after waiting for `waited`.
    pub fn goal(self, waited: Duration) -> Goal {
        let side = |on: bool| if on { 1.0 } else { 0.0 };
        if !self.waiting {
            return Goal {
                position: side(self.wanted),
                open: 0.0,
                back: false,
            };
        }
        let back = self.wanted == self.confirmed;
        let lean = if back {
            LEAN * (2.0 * side(self.confirmed) - 1.0)
        } else {
            0.0
        };
        Goal {
            position: 0.5 + lean,
            open: side(waited >= GRACE),
            back,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use proptest::prelude::*;

    use super::{Goal, Wait};
    use crate::motion::GRACE;

    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn it_waits_in_the_center_and_opens_after_a_moment() {
        let mut wait = Wait::new(false);
        wait.ask();
        assert!(wait.wanted() && !wait.confirmed() && wait.is_waiting());
        let goal = |position, open| Goal {
            position,
            open,
            back: false,
        };
        assert_eq!(wait.goal(Duration::ZERO), goal(0.5, 0.0));
        assert_eq!(wait.goal(GRACE), goal(0.5, 1.0));
        wait.settle(true);
        assert_eq!(wait.goal(LONG), goal(1.0, 0.0));
    }

    #[test]
    fn a_failure_goes_back_to_where_it_came_from() {
        let mut wait = Wait::new(true);
        wait.ask();
        wait.settle(true);
        assert_eq!(wait, Wait::new(true));
    }

    #[test]
    fn a_second_click_leans_back_but_waits_for_the_answer() {
        let mut wait = Wait::new(false);
        wait.ask();
        wait.ask();
        assert!(!wait.wanted() && wait.is_waiting());
        let goal = wait.goal(LONG);
        assert!(goal.back && goal.position < 0.5 && goal.position > 0.0);
        assert!((goal.open - 1.0).abs() < f64::EPSILON);
        // Canceling came too late: the system is on, and that is what shows.
        wait.settle(true);
        assert_eq!(wait, Wait::new(true));
    }

    proptest! {
        #[test]
        fn every_order_of_clicks_and_answers_ends_as_the_system_says(
            start: bool,
            steps in prop::collection::vec(prop::option::of(any::<bool>()), 0..30),
            last: bool,
        ) {
            let mut wait = Wait::new(start);
            let mut system = start;
            for step in steps {
                if let Some(on) = step {
                    system = on;
                    wait.settle(on);
                } else {
                    wait.ask();
                }
                // It never says something the system didn't.
                prop_assert_eq!(wait.confirmed(), system);
            }
            wait.settle(last);
            prop_assert_eq!(wait, Wait::new(last));
            prop_assert!(!wait.is_waiting());
        }
    }
}
