// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Golden files of the idle handling: the sample settings in `ci/integration/settings/` in,
//! `ci/integration/generated/idle/swayidle.args` out, one argument per line, as
//! `sway-things hook idle` starts swayidle with them, and `generated/idle/swaylock.config`, the
//! lock screen's look as the hook writes it for one display.
//!
//! After changing what the idle settings give swayidle or swaylock, regenerate them with
//! `SWAY_THINGS_UPDATE_FIXTURES=1 cargo test -p sway-things-core`.

mod common;

use std::path::PathBuf;

use common::{Result, header, push_line};
use sway_things_core::paths::Paths;
use sway_things_core::power::idle::{Settings, plan};
use sway_things_core::power::lock_screen::{Display, Look};
use sway_things_core::registry::Registry;
use sway_things_core::state::State;

#[test]
fn swayidle_arguments_and_swaylock_s_config_are_up_to_date() -> Result<()> {
    let settings = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ci/integration/settings");
    let state_dir = tempfile::tempdir()?;
    let state = State::load(
        Registry::builtin(),
        Paths::new(&settings, state_dir.path(), "ci")?,
    );
    assert_eq!(state.problems(), []);
    let plan = plan(&Settings::of(&state), true).ok_or("the sample settings have idle on")?;
    let mut out = header("idle_fixtures.rs", false);
    for arg in &plan.args {
        push_line(&mut out, arg);
    }
    let display = Display {
        name: "HEADLESS-1".into(),
        identifier: "HEADLESS-1".into(),
        focused: true,
    };
    let look = Look::of(&state, None, &[display], false).config();
    common::check(
        "idle_fixtures.rs",
        &[
            ("generated/idle/swayidle.args", out),
            ("generated/idle/swaylock.config", look),
        ],
    )
}
