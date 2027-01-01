// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Feeds `State::import` a file, in memory only. What it took must be settings Sway Things would
//! write itself: exported and imported again, nothing is left out and nothing changes.

#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use sway_things_core::paths::Paths;
use sway_things_core::registry::Registry;
use sway_things_core::state::State;

fuzz_target!(|data: &[u8]| {
    // A directory that isn't there: no settings yet, and nothing is saved.
    let nowhere = Path::new("/nonexistent");
    let Ok(paths) = Paths::new(nowhere, nowhere, "host") else {
        return;
    };
    let mut state = State::load(Registry::builtin(), paths);
    if state.import(&String::from_utf8_lossy(data)).is_err() {
        return;
    }
    let exported = state.export("now");
    let mut again = state.clone();
    match again.import(&exported) {
        Ok(imported) => {
            assert!(
                imported.ignored.is_empty(),
                "left out of our own export: {exported}"
            );
            assert!(
                imported.changes.keys.is_empty(),
                "changed by our own export: {exported}"
            );
        }
        Err(error) => unreachable!("our own export isn't read: {error}: {exported}"),
    }
});
