// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The architecture test: the rules of the module graph of `core`, `ui`, `cli` and `gui` (layers, front
//! ends, cycles, literals, stand-ins, blocking calls) match the baseline in `baseline.toml`. Also: the
//! gallery shows every component of `ui`, and every test file with ignored tests is run by `scripts/check-integration.sh`.
//!
//! Rewrite the baseline with `SWAY_THINGS_UPDATE_BASELINE=1 cargo test -p sway-things-architecture`,
//! then give every new entry its reason; see `wiki/Testing.md`, "Architecture tests".

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use architecture::baseline::{self, Entry};
use architecture::blocking::Analysis;
use architecture::doors;
use architecture::gallery;
use architecture::graph::Graph;
use architecture::own;
use architecture::rules::{self, Violation};
use architecture::workspace;
use sway_things_core::pushln;
use sway_things_core::registry::Registry;

const UPDATE: &str = "SWAY_THINGS_UPDATE_BASELINE";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn graph() -> Result<Graph, architecture::Error> {
    Graph::build(&workspace::units(&root()))
}

#[test]
fn every_top_level_module_of_the_core_has_a_layer() {
    let unplaced = rules::unplaced(&graph().unwrap());
    assert!(
        unplaced.is_empty(),
        "these top-level modules of the core have no layer: {}. Place each in CORE_LAYERS in \
         crates/architecture/src/rules.rs, in the lowest layer whose modules it may use, and in the layer table of \
         wiki/Architecture.md",
        unplaced.join(", ")
    );
}

#[test]
fn the_layer_table_of_the_wiki_matches_the_layers() {
    let page = fs::read_to_string(root().join("wiki/Architecture.md")).unwrap();
    let table: Vec<(String, Vec<String>)> = page
        .split("### Layers of the core")
        .nth(1)
        .expect("wiki/Architecture.md has no section \"### Layers of the core\"")
        .lines()
        .take_while(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut cells = line.strip_prefix("| ")?.split(" | ");
            let (number, name) = cells.next()?.split_once(' ')?;
            let number = number.parse::<usize>().ok()?;
            let modules = cells
                .next()?
                .trim_end_matches(" |")
                .split(", ")
                .map(|module| module.trim_matches('`').to_owned())
                .collect();
            Some((format!("{number} {name}"), modules))
        })
        .collect();
    let layers: Vec<(String, Vec<String>)> = rules::CORE_LAYERS
        .iter()
        .enumerate()
        .map(|(number, layer)| {
            let modules = layer.modules.iter().map(|module| (*module).to_owned());
            (format!("{number} {}", layer.name), modules.collect())
        })
        .collect();
    let sorted = |table: &[(String, Vec<String>)]| -> Vec<(String, BTreeSet<String>)> {
        table
            .iter()
            .map(|(name, modules)| (name.clone(), modules.iter().cloned().collect()))
            .collect()
    };
    assert_eq!(
        sorted(&table),
        sorted(&layers),
        "the layer table of wiki/Architecture.md (left) differs from CORE_LAYERS in \
         crates/architecture/src/rules.rs (right): make them list the same modules in the same layers"
    );
}

#[test]
fn every_function_that_may_not_block_exists() {
    let graph = graph().unwrap();
    let analysis = Analysis::build(&graph, &[]);
    let missing: Vec<&str> = rules::NOT_BLOCKING
        .iter()
        .chain(rules::BLOCKING_READS)
        .map(|(name, _)| *name)
        .filter(|name| {
            !analysis
                .functions
                .iter()
                .any(|function| function.name == *name)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "these functions of NOT_BLOCKING or BLOCKING_READS in crates/architecture/src/rules.rs no longer \
         exist: {}. Remove or rename them there and in wiki/Testing.md",
        missing.join(", ")
    );
}

#[test]
fn every_value_the_front_ends_may_use_exists() {
    let graph = graph().unwrap();
    let missing: Vec<&str> = rules::FRONT_END_VALUES
        .iter()
        .copied()
        .filter(|path| {
            path.rsplit_once("::")
                .is_none_or(|(module, item)| !graph.defines(module, item))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "these items of FRONT_END_VALUES in crates/architecture/src/rules.rs aren't defined there (any more): {}. \
         Name each by the module that defines it, or remove it",
        missing.join(", ")
    );
}

#[test]
fn every_use_the_participant_rule_allows_occurs() {
    let graph = graph().unwrap();
    let edges = graph.edge_names();
    let missing: Vec<String> = rules::PARTICIPANT_EXCEPTIONS
        .iter()
        .filter(|(from, to, _)| !edges.contains(&((*from).to_owned(), (*to).to_owned())))
        .map(|(from, to, _)| format!("{from} → {to}"))
        .collect();
    assert!(
        missing.is_empty(),
        "these uses of PARTICIPANT_EXCEPTIONS in crates/architecture/src/rules.rs no longer occur: {}. Remove \
         them",
        missing.join(", ")
    );
}

#[test]
fn the_checkup_looks_at_every_feature_or_says_why_not() {
    let unchecked = rules::unchecked(&graph().unwrap(), rules::NOT_CHECKED);
    assert!(
        unchecked.is_empty(),
        "add a check to core::doctor for what can go wrong there, or a reason to NOT_CHECKED in \
         crates/architecture/src/rules.rs: {}",
        unchecked.join(", ")
    );
}

#[test]
fn every_call_the_component_rule_allows_occurs() {
    let graph = graph().unwrap();
    let modules = graph.modules();
    let calls = architecture::calls::calls(&graph);
    let missing: Vec<String> = rules::COMPONENT_EXCEPTIONS
        .iter()
        .filter(|(module, method, _)| {
            !calls
                .iter()
                .any(|call| modules[call.module].name == *module && call.method == *method)
        })
        .map(|(module, method, _)| format!("{module}: {method}"))
        .collect();
    assert!(
        missing.is_empty(),
        "these calls of COMPONENT_EXCEPTIONS in crates/architecture/src/rules.rs no longer occur: {}. Remove \
         them",
        missing.join(", ")
    );
}

#[test]
fn every_control_the_component_rule_allows_occurs() {
    let graph = graph().unwrap();
    let modules = graph.modules();
    let named = architecture::controls::named(&graph);
    for (module, control, _) in rules::CONTROL_EXCEPTIONS {
        assert!(
            named
                .iter()
                .any(|named| modules[named.module].name == *module && named.name == *control),
            "{module} no longer uses gtk::{control}: remove it from CONTROL_EXCEPTIONS in \
             crates/architecture/src/rules.rs"
        );
    }
}

#[test]
fn what_the_app_builds_itself_is_listed() {
    let graph = Graph::build(&workspace::units(&root())).unwrap();
    let found = own::own_parts(&graph);
    let mut report = String::new();
    for (module, why) in &found {
        if !own::OWN_PARTS.iter().any(|(name, _)| name == module) {
            pushln!(report, "{module}: {why}");
        }
    }
    assert!(
        report.is_empty(),
        "these modules build a part of their own, which the gallery can't show:\n\n{report}\n\
         Make it a component of crates/ui with every state in the gallery (wiki/UI-Gallery.md). If \
         only this page can have it, add it to OWN_PARTS in crates/architecture/src/own.rs"
    );
    for (name, _) in own::OWN_PARTS {
        assert!(
            found.contains_key(*name),
            "{name} no longer builds a part of its own: remove it from OWN_PARTS in \
             crates/architecture/src/own.rs"
        );
    }
}

#[test]
fn every_component_is_in_the_gallery() {
    let graph = Graph::build(&workspace::gallery(&root())).unwrap();
    let components = gallery::components(&graph);
    assert!(
        components
            .iter()
            .any(|component| component.name == "ui::switch::Switch"),
        "found no components in crates/ui: {components:?}"
    );
    let missing = gallery::missing(&graph);
    let mut report = String::new();
    for component in &missing {
        if !gallery::SEEN_IN
            .iter()
            .any(|(name, _)| *name == component.name)
        {
            pushln!(report, "{}: {}", component.location, component.name);
        }
    }
    assert!(
        report.is_empty(),
        "the gallery doesn't show these components:\n\n{report}\nShow each in every state in \
         crates/ui/examples/gallery/ before a page uses it (wiki/UI-Gallery.md). If no page takes it, make it \
         `pub(crate)`"
    );
    for (name, _) in gallery::SEEN_IN {
        assert!(
            missing.iter().any(|component| component.name == *name),
            "{name} of SEEN_IN in crates/architecture/src/gallery.rs is gone, or the gallery names it now: remove it"
        );
    }
}

#[test]
fn the_rules_match_the_baseline() {
    let graph = graph().unwrap();
    let keys: BTreeSet<String> = Registry::builtin()
        .iter()
        .map(|setting| setting.key().to_owned())
        .collect();
    let mut violations: Vec<Violation> = rules::layers(&graph);
    violations.extend(rules::module_cycles(&graph));
    violations.extend(rules::participants(&graph));
    violations.extend(rules::feature_keys(&graph));
    violations.extend(rules::front_ends(&graph));
    violations.extend(rules::ui_library(&graph));
    violations.extend(rules::file_cycles(&graph));
    violations.extend(rules::key_literals(&graph, &keys));
    violations.extend(rules::hook_literals(&graph));
    violations.extend(rules::copied_commands(&graph));
    violations.extend(rules::stand_ins(&graph));
    violations.extend(rules::hand_built(&graph));
    violations.extend(rules::gtk_controls(&graph));
    violations.extend(doors::bypassed(&graph, doors::ALL));
    let sheets = workspace::stylesheets(&root()).unwrap();
    violations.extend(rules::durations(&graph, &sheets));
    let analysis = Analysis::build_with(&graph, &rules::not_blocking(), &rules::blocking_reads());
    violations.extend(rules::blocking_docs(&graph, &analysis));
    violations.extend(rules::blocking_calls(&graph, &analysis));
    violations.extend(rules::front_end_calls(&graph, &analysis));

    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("baseline.toml");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let entries = match baseline::parse(&text) {
        Ok(entries) => entries,
        Err(error) => panic!("{error}"),
    };
    let entries: Vec<Entry> = if std::env::var_os(UPDATE).is_some_and(|value| value == "1") {
        let updated = baseline::update(&entries, &violations);
        fs::write(&path, baseline::render(&updated)).unwrap();
        updated
    } else {
        entries
    };

    let comparison = baseline::compare(&entries, &violations);
    if comparison.is_clean() {
        return;
    }
    let mut report = String::new();
    for violation in &comparison.new {
        pushln!(
            report,
            "{}: {}: {} → {}\n  {}.\n  If it can't be repaired now, add it to the baseline with a reason: \
             {UPDATE}=1 cargo test -p sway-things-architecture, then write its `why`.\n",
            violation.rule,
            violation.location,
            violation.from,
            violation.to,
            violation.message
        );
    }
    for entry in &comparison.stale {
        pushln!(
            report,
            "{}: {} → {} no longer occurs: remove it from crates/architecture/baseline.toml (or rewrite the file \
             with {UPDATE}=1).\n",
            entry.rule,
            entry.from,
            entry.to
        );
    }
    for entry in &comparison.unexplained {
        pushln!(
            report,
            "{}: {} → {} has no reason: write in its `why` in crates/architecture/baseline.toml why it is \
             accepted and how it will be repaired.\n",
            entry.rule,
            entry.from,
            entry.to
        );
    }
    panic!("the code doesn't match the baseline:\n\n{report}");
}

#[test]
fn every_ignored_test_runs_in_the_integration_script() {
    // The test files of each package the script runs: the `--test` names of every `cargo test`
    // array in it, by its `--package`.
    let script = fs::read_to_string(root().join("scripts/check-integration.sh")).unwrap();
    let mut run = BTreeSet::new();
    for array in script.split("_tests=(cargo test ").skip(1) {
        let words: Vec<&str> = array
            .split(')')
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        let package = words
            .windows(2)
            .find(|pair| pair[0] == "--package")
            .map(|pair| pair[1])
            .expect("a cargo test array of scripts/check-integration.sh names no --package");
        for pair in words.windows(2).filter(|pair| pair[0] == "--test") {
            run.insert((package.to_owned(), pair[1].to_owned()));
        }
    }
    assert!(
        !run.is_empty(),
        "found no `cargo test` arrays (`…_tests=(cargo test …)`) in scripts/check-integration.sh"
    );
    let mut missing = Vec::new();
    for crate_dir in fs::read_dir(root().join("crates")).unwrap() {
        let crate_dir = crate_dir.unwrap().path();
        let Ok(manifest) = fs::read_to_string(crate_dir.join("Cargo.toml")) else {
            continue;
        };
        let package = manifest
            .lines()
            .find_map(|line| line.strip_prefix("name = \""))
            .and_then(|rest| rest.strip_suffix('"'))
            .expect("a crate's Cargo.toml has no package name");
        let Ok(entries) = fs::read_dir(crate_dir.join("tests")) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            // A test is a file of `tests/`, or a directory of it with a `main.rs`.
            let (name, source) = if path.is_dir() {
                (path.file_name(), path.join("main.rs"))
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                (path.file_stem(), path.clone())
            } else {
                continue;
            };
            let Ok(text) = fs::read_to_string(&source) else {
                continue;
            };
            let name = name.unwrap().to_string_lossy().into_owned();
            let ignored = text
                .lines()
                .any(|line| line.trim_start().starts_with("#[ignore"));
            if ignored && !run.contains(&(package.to_owned(), name.clone())) {
                let source = source
                    .strip_prefix(root())
                    .unwrap_or(&source)
                    .display()
                    .to_string();
                missing.push(source);
            }
        }
    }
    assert!(
        missing.is_empty(),
        "these test files have ignored tests, which run only in scripts/check-integration.sh, but the \
         script doesn't run them: {}. Add each as `--test NAME` to the test array of its package and \
         container there (sway_tests, cli_tests, dbus_tests or gui_tests)",
        missing.join(", ")
    );
}
