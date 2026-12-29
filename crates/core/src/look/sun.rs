// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! When the sun rises and sets, worked out on this computer.
//!
//! The position of the sun is the low-precision formula of the Astronomical Almanac (0.01° from
//! 1950 to 2050), and it is down once its upper edge is below the horizon with the usual refraction,
//! 0.833° below. That is within a minute or two of the published times.

use jiff::{SignedDuration, Timestamp};

use crate::night_light::Coordinates;

/// How high the middle of the sun is when it rises or sets, in degrees.
const HORIZON: f64 = -0.833;

/// 2000-01-01 12:00 UTC, which the formula counts days from, in seconds since 1970.
const EPOCH: f64 = 946_728_000.0;

/// How far apart the sun is looked at to find a rise or set. A shorter day or night, at the edge of
/// the polar regions, may be missed.
const STEP: SignedDuration = SignedDuration::from_mins(10);

/// How high the sun is at `place` at `time`, in degrees.
fn elevation(place: Coordinates, time: Timestamp) -> f64 {
    let days = (time.as_duration().as_secs_f64() - EPOCH) / 86_400.0;
    let anomaly = (357.529 + 0.985_600_28 * days).to_radians();
    let mean = 280.459 + 0.985_647_36 * days;
    let longitude = (mean + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let tilt = (23.439 - 0.000_000_36 * days).to_radians();
    let ascension = (tilt.cos() * longitude.sin()).atan2(longitude.cos());
    let declination = (tilt.sin() * longitude.sin()).asin();
    let sidereal = (280.460_618_37 + 360.985_647_366_29 * days + place.longitude).to_radians();
    let latitude = place.latitude.to_radians();
    let height = latitude.sin() * declination.sin()
        + latitude.cos() * declination.cos() * (sidereal - ascension).cos();
    height.asin().to_degrees()
}

/// Whether the sun is up at `place` at `time`.
pub fn is_up(place: Coordinates, time: Timestamp) -> bool {
    elevation(place, time) > HORIZON
}

/// When the sun next rises or sets at `place` after `time`, to the second. `None` if it does
/// neither within a day, as in the polar summer and winter.
pub fn next(place: Coordinates, time: Timestamp) -> Option<Timestamp> {
    let up = is_up(place, time);
    let mut before = time;
    for _ in 0..=24 * 6 {
        let mut after = before.checked_add(STEP).ok()?;
        if is_up(place, after) == up {
            before = after;
            continue;
        }
        while after.duration_since(before) > SignedDuration::from_secs(1) {
            let middle = before.checked_add(after.duration_since(before) / 2).ok()?;
            if is_up(place, middle) == up {
                before = middle;
            } else {
                after = middle;
            }
        }
        return Some(after);
    }
    None
}

#[cfg(test)]
mod tests {
    use jiff::{SignedDuration, Timestamp};

    use super::{is_up, next};
    use crate::night_light::Coordinates;

    fn at(latitude: f64, longitude: f64) -> Coordinates {
        Coordinates {
            latitude,
            longitude,
        }
    }

    fn time(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    /// The sun next rises or sets after `from` within three minutes of `expected`.
    fn turns(place: Coordinates, from: &str, expected: &str) {
        let found = next(place, time(from)).unwrap();
        let off = found.duration_since(time(expected)).abs();
        assert!(
            off < SignedDuration::from_mins(3),
            "{found}, not {expected}"
        );
    }

    #[test]
    fn the_sun_rises_and_sets_when_the_almanacs_say() {
        let berlin = at(52.5, 13.37);
        turns(berlin, "2026-06-21T00:00Z", "2026-06-21T02:43Z");
        turns(berlin, "2026-06-21T12:00Z", "2026-06-21T19:33Z");
        turns(berlin, "2026-12-21T00:00Z", "2026-12-21T07:15Z");
        turns(berlin, "2026-12-21T12:00Z", "2026-12-21T14:54Z");
        // South and far east, where the day begins before midnight in UTC.
        let sydney = at(-33.87, 151.21);
        turns(sydney, "2026-12-21T12:00Z", "2026-12-21T18:41Z");
        turns(sydney, "2026-12-22T00:00Z", "2026-12-22T09:05Z");
    }

    #[test]
    fn it_is_up_by_day_and_down_at_night() {
        let berlin = at(52.5, 13.37);
        assert!(is_up(berlin, time("2026-12-21T11:00Z")));
        assert!(!is_up(berlin, time("2026-12-21T17:00Z")));
        // The moment found is after the change, so nothing is still as before then.
        let set = next(berlin, time("2026-12-21T11:00Z")).unwrap();
        assert!(!is_up(berlin, set));
    }

    #[test]
    fn it_neither_rises_nor_sets_in_the_polar_summer_and_winter() {
        let tromso = at(69.65, 18.96);
        assert_eq!(next(tromso, time("2026-06-21T12:00Z")), None);
        assert!(is_up(tromso, time("2026-06-21T23:00Z")));
        assert_eq!(next(tromso, time("2026-12-21T12:00Z")), None);
        assert!(!is_up(tromso, time("2026-12-21T11:00Z")));
    }
}
