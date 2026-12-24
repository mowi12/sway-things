// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A spring that comes to rest without swinging (critically damped), solved exactly: how far it
//! gets doesn't depend on how many frames the way takes.

use std::time::Duration;

/// `(1 + x) · e^-x` is 0.01 here: a spring has gone 99 % of its way.
const ARRIVED: f64 = 6.64;
/// The distance and the speed below which a spring rests. The values it moves go from 0 to 1, or
/// are pixels.
const NEAR: f64 = 0.001;
const SLOW: f64 = 0.02;

fn frequency(duration: Duration) -> f64 {
    ARRIVED / duration.as_secs_f64().max(0.001)
}

/// A value on its way to a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    value: f64,
    velocity: f64,
    target: f64,
    /// The angular frequency, in 1/s.
    frequency: f64,
}

impl Spring {
    /// A spring at rest at `value` that goes 99 % of a way in `duration`.
    pub fn new(value: f64, duration: Duration) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            frequency: frequency(duration),
        }
    }

    /// Changes how long a way takes, also for the one it is on.
    pub fn set_duration(&mut self, duration: Duration) {
        self.frequency = frequency(duration);
    }

    /// Where it is.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Where it goes.
    pub fn target(&self) -> f64 {
        self.target
    }

    /// Sends it to `target`, from where it is and as fast as it moves.
    pub fn aim(&mut self, target: f64) {
        self.target = target;
    }

    /// Puts it at `value`, at rest.
    pub fn jump(&mut self, value: f64) {
        self.value = value;
        self.velocity = 0.0;
        self.target = value;
    }

    /// Lets `passed` go by.
    pub fn step(&mut self, passed: Duration) {
        let time = passed.as_secs_f64();
        let distance = self.value - self.target;
        let slope = self.velocity + self.frequency * distance;
        let decay = (-self.frequency * time).exp();
        let left = distance + slope * time;
        self.value = self.target + left * decay;
        self.velocity = (slope - self.frequency * left) * decay;
        if (self.value - self.target).abs() < NEAR && self.velocity.abs() < SLOW {
            self.jump(self.target);
        }
    }

    /// Whether it has arrived.
    #[expect(
        clippy::float_cmp,
        reason = "`jump` sets both to the same number when it arrives"
    )]
    pub fn at_rest(&self) -> bool {
        self.velocity == 0.0 && self.value == self.target
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use proptest::prelude::*;

    use super::Spring;

    const WAY: Duration = Duration::from_millis(280);

    fn after(mut spring: Spring, frames: u32, frame: Duration) -> Spring {
        for _ in 0..frames {
            spring.step(frame);
        }
        spring
    }

    #[test]
    fn it_goes_99_percent_of_the_way_in_its_duration_and_then_rests() {
        let mut spring = Spring::new(0.0, WAY);
        assert!(spring.at_rest());
        spring.aim(1.0);
        assert!(!spring.at_rest());
        spring.step(WAY);
        assert!((spring.value() - 0.99).abs() < 0.001, "{spring:?}");
        assert!(after(spring, 60, Duration::from_millis(16)).at_rest());
    }

    #[test]
    fn a_new_target_keeps_the_place_and_the_speed() {
        let mut spring = Spring::new(0.0, WAY);
        spring.aim(1.0);
        spring.step(Duration::from_millis(60));
        let (value, velocity) = (spring.value, spring.velocity);
        assert!(velocity > 0.0);
        spring.aim(0.0);
        assert_eq!((spring.value, spring.velocity), (value, velocity));
        // It still moves on for a moment before it turns.
        spring.step(Duration::from_millis(1));
        assert!(spring.value() > value);
    }

    proptest! {
        #[test]
        fn from_rest_it_never_passes_its_target(target in -500.0..500.0_f64, frames in prop::collection::vec(0_u64..60, 1..80)) {
            let mut spring = Spring::new(0.0, WAY);
            spring.aim(target);
            let mut left = target.abs();
            for frame in frames {
                spring.step(Duration::from_millis(frame));
                let now = (target - spring.value()) * target.signum();
                prop_assert!(now >= -1e-9 && now <= left + 1e-9, "{now} after {left}");
                left = now;
            }
        }

        #[test]
        fn the_frame_rate_makes_no_difference(target in -1.0..1.0_f64, turn in -1.0..1.0_f64) {
            let mut spring = Spring::new(0.0, WAY);
            spring.aim(target);
            spring.step(Duration::from_millis(48));
            spring.aim(turn);
            let one = after(spring, 1, Duration::from_millis(120));
            let many = after(spring, 24, Duration::from_millis(5));
            prop_assert!((one.value() - many.value()).abs() < 0.005, "{one:?} {many:?}");
        }

        #[test]
        fn it_always_comes_to_rest(targets in prop::collection::vec((-1.0..1.0_f64, 0_u64..200), 1..20)) {
            let mut spring = Spring::new(0.0, WAY);
            for (target, pause) in targets {
                spring.aim(target);
                spring.step(Duration::from_millis(pause));
            }
            let end = spring.target();
            let spring = after(spring, 200, Duration::from_millis(16));
            prop_assert!(spring.at_rest());
            prop_assert!((spring.value() - end).abs() < f64::EPSILON);
        }
    }
}
