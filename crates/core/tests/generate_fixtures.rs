// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Golden files for the generators: the sample settings in `ci/integration/settings/` in, the
//! exact files in `ci/integration/generated/` out, once for the oldest supported sway and once
//! for the oldest supported SwayFX, and Sway Things' environment.d file, portal configuration and
//! output chooser of xdg-desktop-portal-wlr.
//! `scripts/check-integration.sh` feeds the sway files to a real sway: every file must pass
//! `sway --validate` on its own, and the sample configs include them.
//!
//! After changing the registry, the builders or the generator, regenerate the files with
//! `SWAY_THINGS_UPDATE_FIXTURES=1 cargo test -p sway-things-core`.

#[expect(
    dead_code,
    reason = "these fixtures are whole files, so only `check` is used"
)]
mod common;

use std::path::PathBuf;

use common::Result;
use sway_things_core::environment;
use sway_things_core::generate::generate;
use sway_things_core::ipc::Compositor;
use sway_things_core::paths::Paths;
use sway_things_core::registry::Registry;
use sway_things_core::state::State;
use sway_things_core::version::{SwayFxVersion, SwayVersion};

#[test]
fn fixtures_are_up_to_date() -> Result<()> {
    let settings = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ci/integration/settings");
    // Loading only reads; the state directory is never touched.
    let state_dir = tempfile::tempdir()?;
    let registry = Registry::builtin();
    let state = State::load(registry, Paths::new(&settings, state_dir.path(), "ci")?);
    assert_eq!(state.problems(), []);

    let base = SwayVersion::OLDEST_SUPPORTED;
    let compositors = [
        ("sway", Compositor::Sway { version: base }),
        (
            "swayfx",
            Compositor::SwayFx {
                version: SwayFxVersion::OLDEST_SUPPORTED,
                base,
            },
        ),
    ];
    let mut fixtures = Vec::new();
    // Not a sway file, but generated from the same settings: Sway Things' environment.d file.
    if let Some(text) = environment::text(&environment::variables(registry, &state)) {
        fixtures.push((
            format!("generated/environment/{}", environment::FILE_NAME),
            text,
        ));
    }
    // The same for the portal configuration, while it is on.
    if environment::portals::enabled(&state) {
        fixtures.push((
            format!("generated/environment/{}", environment::portals::FILE_NAME),
            environment::portals::text(),
        ));
    }
    // And xdg-desktop-portal-wlr's file, for a home without programs or files of the user's.
    let home = tempfile::tempdir()?;
    let dirs = sway_things_core::paths::Dirs::with(|name| {
        (name == "HOME").then(|| home.path().display().to_string())
    });
    if let Some(text) = dirs.and_then(|dirs| environment::screencast::text(&state, &dirs)) {
        fixtures.push((
            "generated/environment/xdg-desktop-portal-wlr-sway".to_owned(),
            text,
        ));
    }
    for (directory, compositor) in compositors {
        for file in generate(registry, &state, compositor) {
            let name = format!("generated/{directory}/{}", file.file().file_name());
            fixtures.push((name, file.text()));
        }
    }
    let fixtures: Vec<(&str, String)> = fixtures
        .iter()
        .map(|(name, text)| (name.as_str(), text.clone()))
        .collect();
    common::check("generate_fixtures.rs", &fixtures)
}
