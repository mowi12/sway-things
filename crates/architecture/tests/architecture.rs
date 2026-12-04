// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The architecture test: the rules of the module graph of `core`, `cli` and `gui` (layers, front ends,
//! cycles, literals, stand-ins, blocking calls) match the baseline in `baseline.toml`.
//!
//! Rewrite the baseline with `SWAY_THINGS_UPDATE_BASELINE=1 cargo test -p sway-things-architecture`,
//! then give every new entry its reason; see `wiki/Testing.md`, "Architecture tests".

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use architecture::baseline::{self, Entry};
use architecture::blocking::Analysis;
use architecture::graph::Graph;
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
fn the_rules_match_the_baseline() {
    let graph = graph().unwrap();
    let keys: BTreeSet<String> = Registry::builtin()
        .iter()
        .map(|setting| setting.key().to_owned())
        .collect();
    let mut violations: Vec<Violation> = rules::layers(&graph);
    violations.extend(rules::module_cycles(&graph));
    violations.extend(rules::participants(&graph));
    violations.extend(rules::front_ends(&graph));
    violations.extend(rules::file_cycles(&graph));
    violations.extend(rules::key_literals(&graph, &keys));
    violations.extend(rules::hook_literals(&graph));
    violations.extend(rules::stand_ins(&graph));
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
