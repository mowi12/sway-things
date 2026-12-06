// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The config parser against a real sway.
//!
//! `ci/integration/parser.conf` defines binding modes with the constructs that are easy to read
//! differently from sway: variables, continued lines, a brace on the next line, and includes
//! with globs and relative paths. sway reports its modes over IPC, so the parser must find the
//! same names in the same order.
//!
//! This test needs a running sway, so a plain `cargo test` skips it;
//! `scripts/check-integration.sh` runs it with `--ignored`.

use std::error::Error;
use std::path::Path;

use async_io::block_on;
use sway_things_core::ipc::Client;
use sway_things_core::sway_config::{DiagnosticKind, Disk, parse};

#[test]
#[ignore = "needs a running sway; run scripts/check-integration.sh"]
fn the_parser_finds_the_modes_sway_has() -> Result<(), Box<dyn Error>> {
    block_on(async {
        let mut sway = Client::connect().await?;
        let loaded = sway.version().await?.loaded_config_file_name;
        let config = parse(Path::new(&loaded), &Disk);

        // The modes in the order they are first defined, by a `mode` block or a one-line
        // `mode <name> bindsym …` (the binding fixtures). sway removes the quotes around a name.
        let mut parsed: Vec<String> = vec!["default".to_owned()];
        let mut of_parser_conf = Vec::new();
        for directive in &config.directives {
            let name = match (directive.block.as_slice(), directive.args.as_slice()) {
                ([block, name], _) if block == "mode" => name,
                ([], [name, _, ..]) if directive.name == "mode" => name,
                _ => continue,
            };
            let name = name.trim_matches('"').to_owned();
            let file = directive
                .file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            if !file.starts_with("bindings") && !of_parser_conf.contains(&name) {
                of_parser_conf.push(name.clone());
            }
            if !parsed.contains(&name) {
                parsed.push(name);
            }
        }
        assert_eq!(parsed, sway.binding_modes().await?);
        assert_eq!(
            of_parser_conf,
            [
                "one",
                "two words",
                "continued",
                "yx",
                "from-variable",
                "in-a",
                "in-c",
                "in-b-from-a",
                "in-d",
                "after-from-a"
            ]
        );

        // What sway skipped is what the parser reports. The includes of the directories the
        // tests write generated files into match only once a test has written there.
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default();
        let kinds: Vec<&str> = config
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                !matches!(&diagnostic.kind, DiagnosticKind::IncludeNotFound { path }
                    if !runtime.is_empty() && path.starts_with(&runtime))
            })
            .map(|diagnostic| match &diagnostic.kind {
                DiagnosticKind::AlreadyIncluded { .. } => "already included",
                DiagnosticKind::IncludeNotFound { .. } => "not found",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["already included", "not found"]);
        Ok(())
    })
}
