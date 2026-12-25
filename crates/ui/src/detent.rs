// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A place on a track that holds what is dragged over it.
//!
//! A handle that jumps to a mark makes the values next to it unreachable. Here the pointer has to
//! go a little way before the handle leaves the mark, and then the handle catches up with it. So
//! it is held at the mark, never jumps, and can stop everywhere.

/// How far the pointer goes before the handle leaves the mark, and how far from the mark the
/// handle is below the pointer again, in pixels.
const HOLDS: f64 = 9.0;
const CATCHES_UP: f64 = 48.0;

/// A mark on a track, all in pixels along it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detent {
    /// Where the mark is.
    pub mark: f64,
    /// Where the track starts and ends.
    pub start: f64,
    pub end: f64,
}

impl Detent {
    /// How far it holds and where the handle has caught up, on the side of `away` from the mark.
    /// Near an end of the track there is less room for both.
    fn reach(self, away: f64) -> (f64, f64) {
        let side = if away < 0.0 {
            self.mark - self.start
        } else {
            self.end - self.mark
        };
        let caught_up = CATCHES_UP.min(side.max(0.0));
        (HOLDS.min(caught_up / 3.0), caught_up)
    }

    /// Where the handle is while the pointer is at `pointer`.
    pub fn handle(self, pointer: f64) -> f64 {
        let away = pointer - self.mark;
        let (holds, caught_up) = self.reach(away);
        if away.abs() >= caught_up {
            return pointer;
        }
        let left = (away.abs() - holds).max(0.0) * caught_up / (caught_up - holds);
        self.mark + left.copysign(away)
    }

    /// Where the pointer is while the handle is at `handle`; at the mark that is the mark itself.
    pub fn pointer(self, handle: f64) -> f64 {
        let away = handle - self.mark;
        let (holds, caught_up) = self.reach(away);
        if away.abs() >= caught_up || away.abs() < 1e-6 {
            return handle;
        }
        let left = holds + away.abs() * (caught_up - holds) / caught_up;
        self.mark + left.copysign(away)
    }

    /// Where the handle goes that was taken at `taken` and is now dragged to `to`. Taking it moves
    /// nothing, and both ends stay within reach.
    pub fn dragged(self, taken: f64, to: f64) -> f64 {
        let ahead = self.pointer(taken) - taken;
        let end = if to < taken { self.start } else { self.end };
        let whole = (end - taken).abs();
        // What the pointer was ahead by goes away until the end.
        let left = if whole > 0.0 {
            ((end - to) / (end - taken)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.handle(to + ahead * left).clamp(self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::Detent;

    const MIDDLE: Detent = Detent {
        mark: 100.0,
        start: 0.0,
        end: 200.0,
    };

    fn is(found: f64, expected: f64) {
        assert!((found - expected).abs() < 1e-6, "{found}, not {expected}");
    }

    #[test]
    fn it_holds_at_the_mark_and_lets_go() {
        for pointer in [91.0, 95.0, 100.0, 104.0, 109.0] {
            is(MIDDLE.handle(pointer), 100.0);
        }
        assert!(MIDDLE.handle(110.0) > 100.0);
        is(MIDDLE.handle(148.0), 148.0);
        is(MIDDLE.handle(20.0), 20.0);
    }

    #[test]
    fn the_handle_never_jumps_and_can_stop_everywhere() {
        for mark in [0.0, 4.0, 30.0, 100.0, 197.0, 200.0] {
            let detent = Detent { mark, ..MIDDLE };
            for taken in [0.0, 60.0, 96.0, 100.0, 103.0, 200.0] {
                for tenth in 0..2000_u16 {
                    let pointer = f64::from(tenth) / 10.0;
                    let step =
                        detent.dragged(taken, pointer + 0.1) - detent.dragged(taken, pointer);
                    assert!(
                        (-1e-9..0.2).contains(&step),
                        "{mark} {taken} {pointer}: {step}"
                    );
                }
                is(detent.dragged(taken, 0.0), 0.0);
                is(detent.dragged(taken, 200.0), 200.0);
            }
        }
    }

    #[test]
    fn taking_the_handle_moves_nothing() {
        for taken in [0.0, 58.0, 97.0, 100.0, 101.0, 130.0, 200.0] {
            is(MIDDLE.dragged(taken, taken), taken);
        }
    }
}
