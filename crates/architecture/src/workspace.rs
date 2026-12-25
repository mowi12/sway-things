// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The crates of the workspace that the architecture tests read.

use std::path::Path;
use std::{fs, io};

use crate::graph::{Files, Unit};

/// The stylesheets of the UI library and the app, each with its path from `root`.
///
/// # Errors
///
/// If a directory or a file can't be read.
pub fn stylesheets(root: &Path) -> io::Result<Vec<(String, String)>> {
    let mut sheets = Vec::new();
    for dir in ["crates/gui/src", "crates/ui/src/css"] {
        for entry in fs::read_dir(root.join(dir))? {
            let path = entry?.path();
            if path.extension().is_some_and(|kind| kind == "css") {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                sheets.push((format!("{dir}/{name}"), fs::read_to_string(&path)?));
            }
        }
    }
    sheets.sort();
    Ok(sheets)
}

/// The UI library, and the gallery as the unit `gallery`, read from the workspace at `root`. They
/// are a graph of their own: the rules for the code of the app don't count for the gallery.
pub fn gallery(root: &Path) -> Vec<Unit> {
    let mut units: Vec<Unit> = units(root)
        .into_iter()
        .filter(|unit| unit.name == "ui")
        .collect();
    let dir = "crates/ui/examples/gallery";
    units.push(Unit {
        name: "gallery".to_owned(),
        extern_name: None,
        dir: dir.to_owned(),
        root: "main.rs".to_owned(),
        files: Files::Disk(root.join(dir)),
    });
    units
}

/// The libraries and binaries of `core`, `ui`, `cli` and `gui`, read from the workspace at `root`.
pub fn units(root: &Path) -> Vec<Unit> {
    let unit = |name: &str, extern_name: Option<&str>, dir: &str, file: &str| Unit {
        name: name.to_owned(),
        extern_name: extern_name.map(str::to_owned),
        dir: dir.to_owned(),
        root: file.to_owned(),
        files: Files::Disk(root.join(dir)),
    };
    vec![
        unit(
            "core",
            Some("sway_things_core"),
            "crates/core/src",
            "lib.rs",
        ),
        unit("ui", Some("sway_things_ui"), "crates/ui/src", "lib.rs"),
        unit("cli", Some("sway_things_cli"), "crates/cli/src", "lib.rs"),
        unit("cli-bin", None, "crates/cli/src", "main.rs"),
        unit("gui", Some("sway_things_gui"), "crates/gui/src", "lib.rs"),
        unit("gui-bin", None, "crates/gui/src", "main.rs"),
    ]
}
