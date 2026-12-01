// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Golden file of swayidle's arguments: the sample settings in `ci/integration/settings/` in,
//! `ci/integration/generated/idle/swayidle.args` out, one argument per line, as
//! `sway-things hook idle` starts swayidle with them. `scripts/check-integration.sh` starts a
//! swayidle with them in a real sway session.
//!
//! After changing what the idle settings give swayidle, regenerate it with
//! `SWAY_THINGS_UPDATE_FIXTURES=1 cargo test -p sway-things-core`.

mod common;

use std::path::PathBuf;

use common::{Result, header, push_line};
use sway_things_core::paths::Paths;
use sway_things_core::power::idle::{Settings, plan};
use sway_things_core::registry::Registry;
use sway_things_core::state::State;

#[test]
fn swayidle_arguments_are_up_to_date() -> Result<()> {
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
    common::check(&[("generated/idle/swayidle.args", out)])
}
