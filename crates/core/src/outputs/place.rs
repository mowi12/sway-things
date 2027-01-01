// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a display goes that is switched on: beside the others, since sway would put it at 0,0,
//! over one of them.

use std::cmp::Reverse;

use super::{ENABLED, POSITION};
use crate::registry::Value;
use crate::state::State;
use crate::sway_outputs::{Output, Outputs};

/// The place for the display `device` if `changes` switch it on while it is off in `outputs`:
/// right of the displays that are on, at the top of the one furthest right. `None` if it isn't
/// switched on, or if the settings or `changes` place it already.
pub(crate) fn when_switched_on(
    state: &State,
    device: &str,
    changes: &[(&str, Option<Value>)],
    outputs: &Outputs,
) -> Option<Value> {
    let switches_on = changes
        .iter()
        .any(|(key, value)| *key == ENABLED && *value == Some(Value::Bool(true)));
    let placed = changes.iter().any(|(key, _)| *key == POSITION)
        || state.get(POSITION, Some(device)).is_some();
    if !switches_on || placed || outputs.find(device)?.is_enabled() {
        return None;
    }
    let furthest = outputs
        .enabled()
        .filter_map(Output::rect)
        .max_by_key(|rect| (rect.right(), Reverse(rect.y)))?;
    Some(Value::Text(format!("{},{}", furthest.right(), furthest.y)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Paths;
    use crate::registry::Registry;

    const DISPLAYS: &str = r#"[
      {"name": "DP-1", "active": true, "primary": false, "make": "A", "model": "B",
       "serial": "C", "modes": [], "rect": {"x": 0, "y": 40, "width": 1920, "height": 1080}},
      {"name": "eDP-1", "active": false, "primary": false, "make": "D", "model": "E",
       "serial": "F", "modes": [], "rect": {"x": 0, "y": 0, "width": 0, "height": 0}}
    ]"#;

    #[test]
    fn a_display_switched_on_goes_right_of_the_others_unless_it_has_a_place() {
        let outputs = Outputs::new(
            &serde_json::from_str::<Vec<crate::ipc::types::Output>>(DISPLAYS).expect("outputs"),
        );
        let nowhere = std::path::Path::new("/nowhere");
        let mut state = State::load(
            Registry::builtin(),
            Paths::new(nowhere, nowhere, "host").expect("paths"),
        );
        let on = (ENABLED, Some(Value::Bool(true)));
        let place = |state: &State, device: &str, changes: &[(&str, Option<Value>)]| {
            when_switched_on(state, device, changes, &outputs)
        };
        let right = Some(Value::Text("1920,40".to_owned()));
        assert_eq!(place(&state, "eDP-1", std::slice::from_ref(&on)), right);
        // It is on already, it is switched off, or the change places it.
        assert_eq!(place(&state, "DP-1", std::slice::from_ref(&on)), None);
        assert_eq!(
            place(&state, "eDP-1", &[(ENABLED, Some(Value::Bool(false)))]),
            None
        );
        let own = Value::Text("0,0".to_owned());
        assert_eq!(
            place(
                &state,
                "eDP-1",
                &[on.clone(), (POSITION, Some(own.clone()))]
            ),
            None
        );
        state
            .set(POSITION, Some("eDP-1"), own, None)
            .expect("a place");
        assert_eq!(place(&state, "eDP-1", &[on]), None);
    }
}
