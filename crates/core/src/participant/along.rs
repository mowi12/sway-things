// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What goes along with a risky change without being asked for: the place of a display. The
//! applier tries, keeps and reverts it with the change, and knows no more about it.

use crate::outputs;
use crate::registry::Value;
use crate::state::State;
use crate::sway_outputs::Outputs;

/// The setting that can go along with a risky change, for the same device or for others.
pub const ALONG: &str = outputs::POSITION;

/// What goes along with `changes` of `device`, for the displays `outputs`: a value for
/// [`ALONG`]. `None` if nothing does.
pub fn along(
    state: &State,
    device: &str,
    changes: &[(&str, Option<Value>)],
    outputs: &Outputs,
) -> Option<Value> {
    outputs::place::when_switched_on(state, device, changes, outputs)
}
