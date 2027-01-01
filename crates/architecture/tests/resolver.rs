// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The resolver on small fixture crates: which paths become which edges.

use std::collections::BTreeMap;

use architecture::baseline::{self, Entry, PLACEHOLDER};
use architecture::blocking::Analysis;
use architecture::doors::{self, Door};
use architecture::gallery;
use architecture::graph::{Files, Graph, Unit};
use architecture::rules;

fn unit(name: &str, extern_name: Option<&str>, files: &[(&str, &str)]) -> Unit {
    Unit {
        name: name.to_owned(),
        extern_name: extern_name.map(str::to_owned),
        dir: format!("crates/{name}/src"),
        root: "lib.rs".to_owned(),
        files: Files::Memory(
            files
                .iter()
                .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
                .collect(),
        ),
    }
}

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn graph(files: &[(&str, &str)]) -> Result<Graph> {
    Ok(Graph::build(&[unit(
        "core",
        Some("sway_things_core"),
        files,
    )])?)
}

fn edges(graph: &Graph) -> Vec<(String, String)> {
    graph.edge_names().into_iter().collect()
}

fn edge(from: &str, to: &str) -> (String, String) {
    (from.to_owned(), to.to_owned())
}

#[test]
fn use_trees_with_groups_renames_and_self_resolve_to_the_defining_modules() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c;"),
        ("a.rs", "pub struct A; pub fn f() {}"),
        ("b.rs", "pub mod inner { pub const X: u8 = 1; }"),
        (
            "c.rs",
            "use crate::{a::{self, A as Renamed}, b::inner::X};\nfn g() { a::f(); }",
        ),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::c", "core::a"),
            edge("core::c", "core::b::inner")
        ]
    );
    Ok(())
}

#[test]
fn importing_a_module_is_no_edge_but_a_path_through_it_is() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c;"),
        ("a.rs", "pub fn f() {}"),
        ("b.rs", "pub fn f() {}"),
        ("c.rs", "use crate::a;\nuse crate::b;\nfn g() { b::f(); }"),
    ])?;
    assert_eq!(edges(&graph), [edge("core::c", "core::b")]);
    Ok(())
}

#[test]
fn super_and_nested_files_resolve() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a;"),
        ("a/mod.rs", "mod x; mod y; pub struct Shared;"),
        ("a/x.rs", "use super::Shared;\nfn f() { super::y::g(); }"),
        ("a/y.rs", "pub fn g() {}"),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::a::x", "core::a"),
            edge("core::a::x", "core::a::y")
        ]
    );
    Ok(())
}

#[test]
fn inline_modules_are_nodes_and_find_their_files() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b;"),
        (
            "a.rs",
            "mod inline { pub fn f() { crate::b::g(); } }\nmod nested { mod deep; }",
        ),
        ("a/nested/deep.rs", "fn h() { super::super::inline::f(); }"),
        ("b.rs", "pub fn g() {}"),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::a::inline", "core::b"),
            edge("core::a::nested::deep", "core::a::inline")
        ]
    );
    Ok(())
}

#[test]
fn re_exports_resolve_to_the_defining_module_also_when_chained() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod low; mod mid; mod top; mod user;"),
        ("low.rs", "pub const MODE: &str = \"mode\";"),
        ("mid.rs", "pub use crate::low::MODE;"),
        ("top.rs", "pub use crate::mid::MODE as TOP_MODE;"),
        (
            "user.rs",
            "use crate::top::TOP_MODE;\nfn f() -> &'static str { crate::mid::MODE }",
        ),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::mid", "core::low"),
            edge("core::top", "core::low"),
            edge("core::user", "core::low")
        ]
    );
    Ok(())
}

#[test]
fn globs_import_names_and_re_export_them() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c; mod d;"),
        ("a.rs", "pub struct A;"),
        ("b.rs", "pub use crate::a::*;\npub fn own() {}"),
        ("c.rs", "fn f() { let _ = crate::b::A; crate::b::own(); }"),
        ("d.rs", "use crate::b::*;"),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::b", "core::a"),
            edge("core::c", "core::a"),
            edge("core::c", "core::b"),
            edge("core::d", "core::b")
        ]
    );
    Ok(())
}

#[test]
fn import_loops_end() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c;"),
        ("a.rs", "pub use crate::b::*;"),
        ("b.rs", "pub use crate::a::*;"),
        ("c.rs", "fn f() { crate::a::Missing::new(); }"),
    ])?;
    assert!(edges(&graph).contains(&edge("core::c", "core::a")));
    Ok(())
}

#[test]
fn test_only_items_files_doc_comments_and_visibilities_are_skipped() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod stand_in_user; mod visibility;"),
        ("a.rs", "pub fn f() {}"),
        (
            "b.rs",
            "/// Calls [`crate::a::f`].\n\
             pub fn g() {}\n\
             #[cfg(test)]\nuse crate::a::f;\n\
             #[cfg(test)]\nmod tests;\n\
             #[cfg(any(test, feature = \"test-support\"))]\npub mod stand_in { pub fn s() { crate::a::f(); } }\n\
             #[cfg(doc)]\nuse crate::a::f as for_docs;\n\
             impl Foo { #[cfg(test)] fn t() { crate::a::f(); } }\n\
             struct Foo;",
        ),
        ("b/tests.rs", "use crate::a::f;"),
        (
            "stand_in_user.rs",
            "#[cfg(not(test))]\nfn f() { crate::a::f(); }",
        ),
        // A visibility limits who may use an item; it uses nothing.
        ("visibility.rs", "pub(in crate::a) fn v() {}"),
    ])?;
    assert_eq!(edges(&graph), [edge("core::stand_in_user", "core::a")]);
    assert!(graph.module("core::b::tests").is_none());
    assert!(graph.module("core::b::stand_in").is_none());
    Ok(())
}

#[test]
fn paths_in_macros_and_attributes_count() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c; mod d;"),
        ("a.rs", "pub fn f() -> u8 { 1 }"),
        ("b.rs", "pub fn g() -> u8 { 2 }"),
        (
            "c.rs",
            "use crate::b;\n\
             fn h() { println!(\"{} {}\", crate::a::f(), b::g()); }\n\
             macro_rules! m { ($name:ident) => { $name::x(); $crate::d::y(); } }",
        ),
        (
            "d.rs",
            "#[serde(with = \"x\")]\n#[my_attr(crate::a::f)]\npub fn y() {}",
        ),
    ])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::c", "core::a"),
            edge("core::c", "core::b"),
            edge("core::c", "core::d"),
            edge("core::d", "core::a")
        ]
    );
    Ok(())
}

#[test]
fn front_ends_reach_the_core_by_its_crate_name() -> Result {
    let core = unit(
        "core",
        Some("sway_things_core"),
        &[
            ("lib.rs", "pub mod state; pub mod outputs;"),
            ("state.rs", "pub fn load() {}"),
            ("outputs.rs", "pub use crate::state::load;"),
        ],
    );
    let gui = unit(
        "gui",
        Some("sway_things_gui"),
        &[
            ("lib.rs", "mod window;"),
            (
                "window.rs",
                "use sway_things_core::outputs::load;\nfn f() { ::sway_things_core::state::load(); }",
            ),
        ],
    );
    let graph = Graph::build(&[core, gui])?;
    assert_eq!(
        edges(&graph),
        [
            edge("core::outputs", "core::state"),
            edge("gui::window", "core::state")
        ]
    );
    Ok(())
}

#[test]
fn edges_know_their_lines() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b;"),
        ("a.rs", "pub fn f() {}"),
        ("b.rs", "\n\nfn g() {\n    crate::a::f();\n}"),
    ])?;
    let edge = graph.edges().into_iter().next().unwrap();
    assert_eq!(edge.lines, [4]);
    Ok(())
}

#[test]
fn a_file_that_doesnt_parse_is_an_error_with_its_place() {
    let error = Graph::build(&[unit(
        "core",
        None,
        &[("lib.rs", "mod a;"), ("a.rs", "fn (")],
    )])
    .err()
    .unwrap();
    assert!(
        error.to_string().starts_with("crates/core/src/a.rs:1:"),
        "{error}"
    );
}

fn layered(files: &[(&str, &str)]) -> Result<Vec<(String, String, String)>> {
    let graph = graph(files)?;
    let mut found: Vec<_> = rules::layers(&graph)
        .into_iter()
        .chain(rules::module_cycles(&graph))
        .chain(rules::file_cycles(&graph))
        .map(|violation| (violation.rule.to_owned(), violation.from, violation.to))
        .collect();
    found.sort();
    Ok(found)
}

fn found(rule: &str, from: &str, to: &str) -> (String, String, String) {
    (rule.to_owned(), from.to_owned(), to.to_owned())
}

#[test]
fn an_edge_to_a_higher_layer_breaks_the_layers_but_no_cycle_rule() -> Result {
    let violations = layered(&[
        ("lib.rs", "mod registry; mod outputs;"),
        (
            "registry.rs",
            "pub const MODE: u8 = 0;\nfn f() { crate::outputs::g(); }",
        ),
        ("outputs.rs", "pub fn g() -> u8 { crate::registry::MODE }"),
    ])?;
    assert_eq!(
        violations,
        [found(rules::LAYERS, "core::registry", "core::outputs")]
    );
    Ok(())
}

#[test]
fn apply_and_generate_reach_a_feature_only_through_the_participants() -> Result {
    let graph = graph(&[
        (
            "lib.rs",
            "mod apply; mod doctor; mod generate; mod participant; mod outputs; mod state;",
        ),
        (
            "apply.rs",
            "fn a() { crate::participant::lines(); crate::outputs::g(); crate::state::s(); }",
        ),
        ("doctor.rs", "fn d() { crate::outputs::g(); }"),
        ("generate.rs", "fn g() { crate::outputs::g(); }"),
        ("participant.rs", "pub fn lines() { crate::outputs::g(); }"),
        ("outputs.rs", "pub fn g() {}"),
        ("state.rs", "pub fn s() {}"),
    ])?;
    let mut reported = violations(rules::participants(&graph));
    reported.sort();
    assert_eq!(
        reported,
        [
            found(rules::PARTICIPANTS, "core::apply", "core::outputs"),
            found(rules::PARTICIPANTS, "core::generate", "core::outputs"),
        ]
    );
    Ok(())
}

#[test]
fn apply_and_generate_may_not_name_the_keys_a_feature_passes_on() -> Result {
    let graph = graph(&[
        (
            "lib.rs",
            "mod apply; mod generate; mod participant; mod outputs; mod registry;",
        ),
        (
            "apply.rs",
            "use crate::registry::output::{PLACE as P, OTHER}; fn a() { b(P, OTHER, crate::registry::Setting); }",
        ),
        ("generate.rs", "fn g() { crate::outputs::PLACE; }"),
        (
            "participant.rs",
            "pub const ALONG: &str = crate::outputs::PLACE;",
        ),
        (
            "outputs.rs",
            "pub use crate::registry::output::PLACE; pub use crate::registry::Setting; \
             use crate::registry::output::OTHER;",
        ),
        ("registry.rs", "pub mod output; pub struct Setting;"),
        (
            "registry/output.rs",
            "pub const PLACE: &str = \"\"; pub const OTHER: &str = \"\";",
        ),
    ])?;
    let mut reported = violations(rules::feature_keys(&graph));
    reported.sort();
    assert_eq!(
        reported,
        ["core::apply", "core::generate"].map(|from| found(
            rules::PARTICIPANTS,
            from,
            "core::registry::output::PLACE"
        ))
    );
    Ok(())
}

#[test]
fn a_feature_the_checkup_forgets_is_reported() -> Result {
    let graph = graph(&[
        (
            "lib.rs",
            "mod doctor; mod outputs; mod sound; mod bar; mod state;",
        ),
        (
            "doctor.rs",
            "fn d() { crate::outputs::g(); crate::bar::g(); }",
        ),
        ("outputs.rs", "pub fn g() {}"),
        ("bar.rs", "pub fn g() {}"),
        ("sound.rs", ""),
        ("state.rs", ""),
    ])?;
    let found = rules::unchecked(&graph, &[("bar", "none"), ("gone", "none")]);
    assert_eq!(
        found,
        [
            "bar has a reason in NOT_CHECKED, but the checkup uses it",
            "the checkup doesn't look at sound",
            "gone in NOT_CHECKED is no feature",
        ]
    );
    assert_eq!(
        rules::unchecked(&graph, &[("sound", "none")]),
        Vec::<String>::new()
    );
    Ok(())
}

#[test]
fn a_front_end_may_use_the_values_of_the_sway_layer_but_not_its_client_or_the_seam() -> Result {
    let core = unit(
        "core",
        Some("sway_things_core"),
        &[
            (
                "lib.rs",
                "pub mod ipc; pub mod command; pub mod participant; pub mod outputs;",
            ),
            ("ipc.rs", "pub struct Client; pub mod compositor;"),
            ("ipc/compositor.rs", "pub enum Compositor { Sway }"),
            ("command.rs", "pub mod color;\npub use color::Color;"),
            ("command/color.rs", "pub struct Color;"),
            ("participant.rs", "pub fn follow_ups() {}"),
            (
                "outputs.rs",
                "pub fn load() { let _ = crate::ipc::Client; }",
            ),
        ],
    );
    let gui = unit(
        "gui",
        Some("sway_things_gui"),
        &[
            ("lib.rs", "mod watch; mod page;"),
            (
                "watch.rs",
                "use sway_things_core::ipc::Client;\nfn f(_: Client) { sway_things_core::outputs::load(); }",
            ),
            (
                "page.rs",
                "use sway_things_core::command::Color;\nuse sway_things_core::ipc::compositor::*;\n\
                 fn f(_: Color) { sway_things_core::participant::follow_ups(); }",
            ),
        ],
    );
    let graph = Graph::build(&[core, gui])?;
    assert_eq!(
        violations(rules::front_ends(&graph)),
        [
            found(rules::FRONT_ENDS, "gui::page", "core::ipc::compositor"),
            found(
                rules::FRONT_ENDS,
                "gui::page",
                "core::participant::follow_ups"
            ),
            found(rules::FRONT_ENDS, "gui::watch", "core::ipc::Client"),
        ]
    );
    Ok(())
}

/// The components of `ui`, a library of `files`, that a gallery with the source `gallery` misses.
fn missing_in(files: &[(&str, &str)], gallery: &str) -> Result<Vec<String>> {
    let graph = Graph::build(&[
        unit("ui", Some("sway_things_ui"), files),
        unit("gallery", None, &[("lib.rs", gallery)]),
    ])?;
    Ok(gallery::missing(&graph)
        .into_iter()
        .map(|component| component.name)
        .collect())
}

#[test]
fn a_component_that_the_gallery_does_not_use_is_missing() -> Result {
    let files = [
        (
            "lib.rs",
            "mod switch; pub mod tip; pub mod tokens; mod track;\npub use switch::Switch;",
        ),
        (
            "switch.rs",
            "mod imp { use super::Switch; }\n\
             glib::wrapper! { /// Docs.\n pub struct Switch(ObjectSubclass<imp::Switch>) @extends gtk::Widget; }",
        ),
        (
            "tip.rs",
            "pub fn chip() {}\npub fn keys() {}\nfn inner() {}\npub(crate) fn part() {}",
        ),
        ("tokens.rs", "pub fn css() {}"),
        ("track.rs", "pub fn length() {}"),
    ];
    assert_eq!(
        missing_in(&files, "fn main() {}")?,
        ["ui::switch::Switch", "ui::tip::chip", "ui::tip::keys"]
    );
    // One function of a module doesn't stand for the others.
    assert_eq!(
        missing_in(
            &files,
            "use sway_things_ui::{Switch, tip::keys};\nfn main() { Switch::new(); keys(); }"
        )?,
        ["ui::tip::chip"]
    );
    Ok(())
}

#[test]
fn a_component_inside_another_one_is_in_the_gallery() -> Result {
    let files = [
        (
            "lib.rs",
            "mod drain; mod message; pub mod tabs;\n\
             pub use drain::Drain; pub use message::Message; pub use tabs::tabs;",
        ),
        (
            "drain.rs",
            "glib::wrapper! { pub struct Drain(ObjectSubclass<imp::Drain>); }",
        ),
        (
            "message.rs",
            "mod imp { use crate::Drain; fn f(_: Drain) {} }\n\
             glib::wrapper! { pub struct Message(ObjectSubclass<imp::Message>); }",
        ),
        // It has the name of its module.
        ("tabs.rs", "pub fn tabs() {}"),
    ];
    assert_eq!(
        missing_in(&files, "use sway_things_ui::{Message, tabs};\nfn main() {}")?,
        Vec::<String>::new()
    );
    assert_eq!(
        missing_in(&files, "use sway_things_ui::Drain;\nfn main() {}")?,
        ["ui::message::Message", "ui::tabs::tabs"]
    );
    Ok(())
}

#[test]
fn the_ui_library_uses_only_the_colors_of_the_core() -> Result {
    let core = unit(
        "core",
        Some("sway_things_core"),
        &[
            ("lib.rs", "pub mod command; pub mod state; pub mod theme;"),
            (
                "command.rs",
                "pub mod color;\npub use color::Color;\npub struct Command;",
            ),
            ("command/color.rs", "pub struct Color;"),
            ("state.rs", "pub struct State;"),
            ("theme.rs", "pub mod palette;\npub struct Rgb;"),
            ("theme/palette.rs", "pub fn pick() {}"),
        ],
    );
    let ui = unit(
        "ui",
        Some("sway_things_ui"),
        &[
            ("lib.rs", "pub mod tokens; pub mod switch;"),
            (
                "tokens.rs",
                "use sway_things_core::command::Color;\nuse sway_things_core::theme::Rgb;\n\
                 fn f(_: Color, _: Rgb) { sway_things_core::theme::palette::pick(); }",
            ),
            (
                "switch.rs",
                "use crate::tokens;\nuse sway_things_core::command::Command;\n\
                 fn f(_: Command) { let _ = sway_things_core::state::State; }",
            ),
        ],
    );
    let graph = Graph::build(&[core, ui])?;
    assert_eq!(
        violations(rules::ui_library(&graph)),
        [
            found(rules::UI_LIBRARY, "ui::switch", "core::command::Command"),
            found(rules::UI_LIBRARY, "ui::switch", "core::state::State"),
        ]
    );
    Ok(())
}

#[test]
fn a_front_end_may_not_call_a_core_function_that_hands_over_a_sway_client() -> Result {
    let core = unit(
        "core",
        Some("sway_things_core"),
        &[
            (
                "lib.rs",
                "pub mod ipc; pub mod outputs; pub mod sway_config;",
            ),
            ("ipc.rs", "pub struct Client; pub struct IpcError;"),
            (
                "sway_config.rs",
                "pub mod parse;\npub use parse::SwayConfig;",
            ),
            ("sway_config/parse.rs", "pub struct SwayConfig;"),
            (
                "outputs.rs",
                "use crate::ipc::{Client, IpcError};\n\
                 pub fn ensure(_: &mut Client) -> Result<(), IpcError> { Ok(()) }\n\
                 pub fn run() -> Result<(), IpcError> { Ok(()) }\n\
                 pub fn lines(_: &crate::sway_config::SwayConfig) {}\n\
                 pub struct Watch;\n\
                 impl Watch { pub fn client(&self) -> Option<Client> { None } }",
            ),
        ],
    );
    let gui = unit(
        "gui",
        Some("sway_things_gui"),
        &[
            ("lib.rs", "mod page;"),
            (
                "page.rs",
                "use sway_things_core::outputs::{self, Watch};\n\
                 fn f(watch: &Watch) {\n\
                     let mut client = Watch::client(watch).unwrap();\n\
                     let _ = outputs::ensure(&mut client);\n\
                     let _ = outputs::run();\n\
                     outputs::lines(&sway_things_core::sway_config::SwayConfig);\n\
                 }",
            ),
        ],
    );
    let graph = Graph::build(&[core, gui])?;
    let analysis = Analysis::build(&graph, &[]);
    // `IpcError` and `SwayConfig` are values the front ends may use; a client is not, also where
    // the front end never names its type.
    assert_eq!(
        violations(rules::front_end_calls(&graph, &analysis)),
        [
            found(
                rules::FRONT_ENDS,
                "gui::page",
                "core::outputs::Watch::client"
            ),
            found(rules::FRONT_ENDS, "gui::page", "core::outputs::ensure"),
        ]
    );
    Ok(())
}

#[test]
fn a_cycle_between_top_level_modules_is_reported_but_not_one_between_siblings() -> Result {
    let violations = layered(&[
        ("lib.rs", "mod apps; mod bindings; mod network;"),
        ("apps.rs", "pub fn a() { crate::bindings::b(); }"),
        ("bindings.rs", "pub fn b() { crate::apps::a(); }"),
        ("network/mod.rs", "mod agent; mod nm;"),
        (
            "network/agent.rs",
            "pub fn a() { super::nm::snapshot::s(); }",
        ),
        ("network/nm/mod.rs", "pub mod snapshot;"),
        (
            "network/nm/snapshot.rs",
            "pub fn s() { crate::network::agent::a(); }",
        ),
    ])?;
    assert_eq!(
        violations,
        [
            found(rules::FILE_CYCLES, "core::apps", "core::bindings"),
            found(rules::FILE_CYCLES, "core::bindings", "core::apps"),
            found(rules::MODULE_CYCLES, "core::apps", "core::bindings"),
            found(rules::MODULE_CYCLES, "core::bindings", "core::apps"),
        ]
    );
    Ok(())
}

#[test]
fn a_module_cycle_needs_no_cycle_between_files() -> Result {
    let violations = layered(&[
        ("lib.rs", "mod apps; mod bindings;"),
        ("apps/mod.rs", "mod x; mod y;"),
        ("apps/x.rs", "pub fn x() { crate::bindings::z::z(); }"),
        ("apps/y.rs", "pub fn y() {}"),
        ("bindings/mod.rs", "pub mod z; mod w;"),
        ("bindings/z.rs", "pub fn z() {}"),
        ("bindings/w.rs", "fn w() { crate::apps::y::y(); }"),
    ])?;
    assert_eq!(
        violations,
        [
            found(rules::MODULE_CYCLES, "core::apps", "core::bindings"),
            found(rules::MODULE_CYCLES, "core::bindings", "core::apps"),
        ]
    );
    Ok(())
}

#[test]
fn the_baseline_keeps_reasons_and_refuses_placeholders() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod registry; mod outputs; mod apps;"),
        (
            "registry.rs",
            "fn f() { crate::outputs::g(); crate::apps::h(); }",
        ),
        ("outputs.rs", "pub fn g() {}"),
        ("apps.rs", "pub fn h() {}"),
    ])?;
    let violations = rules::layers(&graph);
    let old = vec![
        Entry {
            rule: rules::LAYERS.to_owned(),
            from: "core::registry".to_owned(),
            to: "core::outputs".to_owned(),
            why: "Moves down with the output names.".to_owned(),
        },
        Entry {
            rule: rules::LAYERS.to_owned(),
            from: "core::registry".to_owned(),
            to: "core::gone".to_owned(),
            why: "Repaired already.".to_owned(),
        },
    ];
    let comparison = baseline::compare(&old, &violations);
    assert_eq!(
        comparison
            .new
            .iter()
            .map(|violation| violation.to.as_str())
            .collect::<Vec<_>>(),
        ["core::apps"]
    );
    assert_eq!(
        comparison
            .stale
            .iter()
            .map(|entry| entry.to.as_str())
            .collect::<Vec<_>>(),
        ["core::gone"]
    );

    let updated = baseline::update(&old, &violations);
    let text = baseline::render(&updated);
    let parsed = baseline::parse(&text).unwrap();
    let whys: BTreeMap<_, _> = parsed
        .iter()
        .map(|entry| (entry.to.as_str(), entry.why.as_str()))
        .collect();
    assert_eq!(
        whys,
        BTreeMap::from([
            ("core::apps", PLACEHOLDER),
            ("core::outputs", "Moves down with the output names.")
        ])
    );
    let comparison = baseline::compare(&parsed, &violations);
    assert!(comparison.new.is_empty() && comparison.stale.is_empty());
    assert_eq!(
        comparison
            .unexplained
            .iter()
            .map(|entry| entry.to.as_str())
            .collect::<Vec<_>>(),
        ["core::apps"]
    );
    Ok(())
}

#[test]
fn in_the_gui_each_widget_module_is_a_unit_of_its_own() -> Result {
    let gui = unit(
        "gui",
        Some("sway_things_gui"),
        &[
            ("lib.rs", "mod widgets;"),
            ("widgets/mod.rs", "mod apps; mod keyboard; mod xkb_options;"),
            ("widgets/apps/mod.rs", "mod autostart; mod dialogs;"),
            (
                "widgets/apps/autostart.rs",
                "pub fn a() { super::dialogs::d(); }",
            ),
            (
                "widgets/apps/dialogs.rs",
                "pub fn d() { super::autostart::a(); }",
            ),
            (
                "widgets/keyboard.rs",
                "pub fn k() { super::xkb_options::x(); }",
            ),
            (
                "widgets/xkb_options.rs",
                "pub fn x() { super::keyboard::k(); }",
            ),
        ],
    );
    let graph = Graph::build(&[gui])?;
    let units: Vec<_> = [
        "gui::widgets",
        "gui::widgets::apps::dialogs",
        "gui::widgets::keyboard",
    ]
    .iter()
    .map(|name| {
        graph
            .module(name)
            .and_then(|module| rules::cycle_unit(&graph.modules()[module]))
            .map(|unit| unit.join("::"))
    })
    .collect();
    assert_eq!(
        units,
        [
            Some("widgets".to_owned()),
            Some("widgets::apps".to_owned()),
            Some("widgets::keyboard".to_owned())
        ]
    );
    let found: Vec<_> = rules::file_cycles(&graph)
        .into_iter()
        .map(|violation| (violation.from, violation.to))
        .collect();
    assert_eq!(
        found,
        [
            edge("gui::widgets::keyboard", "gui::widgets::xkb_options"),
            edge("gui::widgets::xkb_options", "gui::widgets::keyboard")
        ]
    );
    Ok(())
}

fn violations(found: Vec<rules::Violation>) -> Vec<(String, String, String)> {
    let mut found: Vec<_> = found
        .into_iter()
        .map(|violation| (violation.rule.to_owned(), violation.from, violation.to))
        .collect();
    found.sort();
    found
}

#[test]
fn a_registry_key_as_a_literal_is_reported_outside_the_registry_only() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod registry; mod theme; mod view;"),
        (
            "registry.rs",
            "pub const ACCENT: &str = \"windows.accent\";\nfn s() -> &'static str { \"cursor.size\" }",
        ),
        (
            "theme.rs",
            "/// Reads \"windows.accent\" in its docs.\nconst KEY: &str = \"windows.accent\";\n\
             fn f() -> String { format!(\"{}\", \"cursor.size\") }\nfn g() -> &'static str { \"windows\" }",
        ),
        (
            "view.rs",
            "fn f() -> &'static str { crate::registry::ACCENT }\n\
             #[cfg(test)]\nmod tests { const K: &str = \"windows.accent\"; }",
        ),
    ])?;
    let keys = ["windows.accent", "cursor.size"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        violations(rules::key_literals(&graph, &keys)),
        [
            found(rules::KEY_LITERALS, "core::theme", "cursor.size"),
            found(rules::KEY_LITERALS, "core::theme", "windows.accent")
        ]
    );
    Ok(())
}

#[test]
fn a_command_in_a_text_of_the_checkup_is_reported() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod doctor; mod outputs;"),
        ("outputs.rs", "const A: &str = \"Run {command} again\";"),
        (
            "doctor.rs",
            "const RUN: &str = \"Run {command} again\";\n\
             const SET: &str = \"Turn it on with sway-things set a true.\";\n\
             const COMMAND: &str = \"sway-things set a true\";\n\
             const FACT: &str = \"{place}: {command}\";",
        ),
    ])?;
    assert_eq!(
        violations(rules::copied_commands(&graph)),
        [
            found(rules::COPIED_COMMANDS, "core::doctor", "run {command}"),
            found(rules::COPIED_COMMANDS, "core::doctor", "sway-things set"),
        ]
    );
    Ok(())
}

#[test]
fn a_spelled_out_hook_is_reported_by_module_and_hook_outside_command() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod command; mod outputs;"),
        (
            "command.rs",
            "pub fn hook(name: &str) -> String { format!(\"exec sway-things hook {name}\") }",
        ),
        (
            "outputs.rs",
            "const A: &str = \"exec sway-things hook workspaces\";\n\
             fn b() -> String { format!(\"    exec sway-things hook workspaces\\n\") }\n\
             fn c() -> String { format!(\"sway-things hook quick {}\", 1) }",
        ),
    ])?;
    assert_eq!(
        violations(rules::hook_literals(&graph)),
        [
            found(
                rules::HOOK_LITERALS,
                "core::outputs",
                "sway-things hook quick"
            ),
            found(
                rules::HOOK_LITERALS,
                "core::outputs",
                "sway-things hook workspaces"
            ),
            found(
                rules::HOOK_LITERALS,
                "core::outputs",
                "sway-things hook workspaces"
            )
        ]
    );
    Ok(())
}

#[test]
fn a_stand_in_must_be_behind_test_or_test_support() -> Result {
    let graph = graph(&[
        (
            "lib.rs",
            "mod a; mod b; mod c; mod d;\n\
             #[cfg(any(test, feature = \"test-support\"))]\npub mod stand_in {}",
        ),
        (
            "a.rs",
            "#[cfg(any(\n    feature = \"test-support\",\n    test,\n))]\npub mod stand_in {}",
        ),
        ("b.rs", "pub mod stand_in {}"),
        ("c.rs", "#[cfg(test)]\nmod stand_in {}"),
        (
            "d.rs",
            "#[cfg(feature = \"test-support\")]\npub mod stand_in {}",
        ),
    ])?;
    assert_eq!(
        violations(rules::stand_ins(&graph)),
        [
            found(rules::STAND_INS, "core::b", "core::b::stand_in"),
            found(rules::STAND_INS, "core::c", "core::c::stand_in"),
            found(rules::STAND_INS, "core::d", "core::d::stand_in")
        ]
    );
    Ok(())
}

/// The core and the GUI, from fixture files.
fn core_and_gui(core: &[(&str, &str)], gui: &[(&str, &str)]) -> Result<Graph> {
    Ok(Graph::build(&[
        unit("core", Some("sway_things_core"), core),
        unit("gui", Some("sway_things_gui"), gui),
    ])?)
}

fn blocking(graph: &Graph, exempt: &[&str]) -> Vec<String> {
    let analysis = Analysis::build(graph, exempt);
    let mut names: Vec<String> = analysis
        .functions
        .iter()
        .enumerate()
        .filter(|&(node, _)| analysis.blocks(node))
        .map(|(_, function)| function.name.clone())
        .collect();
    names.sort();
    names
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn primitives_block() -> Result {
    let graph = graph(&[(
        "lib.rs",
        "use std::thread;\nuse std::process::Command;\nuse std::fs;\n\
             pub fn sleeps() { thread::sleep(D); }\n\
             pub fn lists() { let _ = fs::read_dir(\"/x\"); }\n\
             pub fn lists_a_path(path: &Path) { let _ = path.read_dir(); }\n\
             pub fn runs() { let _ = Command::new(\"kill\").status(); }\n\
             pub fn waits(child: &mut std::process::Child) { let _ = child.wait(); }\n\
             pub fn spawns_async() { let _ = async_process::Command::new(\"kill\").status(); }\n\
             pub fn blocks_on() { futures_lite::future::block_on(f()); }\n\
             pub fn reads() { let _ = fs::read_to_string(\"/x\"); }\n\
             pub fn syncs(file: &fs::File) { let _ = file.sync_all(); }\n\
             pub fn syncs_data(file: &fs::File) { let _ = file.sync_data(); }\n\
             mod session { pub struct Lock; impl Lock {\n\
             pub fn wait(name: &str) -> Self { Lock }\n\
             pub async fn wait_for(name: &str) -> Self { Lock } } }\n\
             pub fn locks() { let _ = session::Lock::wait(\"x\"); }\n\
             pub async fn locks_async() { let _ = session::Lock::wait_for(\"x\").await; }",
    )])?;
    // `Lock::wait` is a primitive by name; the fixture's has no body that waits.
    assert_eq!(
        blocking(&graph, &[]),
        names(&[
            "core::blocks_on",
            "core::lists",
            "core::lists_a_path",
            "core::runs",
            "core::sleeps",
            "core::syncs",
            "core::syncs_data",
            "core::waits"
        ])
    );
    Ok(())
}

#[test]
fn blocking_follows_path_calls_and_calls_on_self_and_its_fields() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod a; mod b; mod c;"),
        (
            "a.rs",
            "pub fn scan() { let _ = std::fs::read_dir(\"/x\"); }\n\
             pub struct Folder { inner: Inner, maybe: Option<Inner> }\nimpl Folder {\n\
             pub fn pictures(&self) { scan(); }\n\
             pub fn new() -> Self { Self::open(); Folder }\n\
             fn open() { crate::a::scan(); }\n\
             pub fn shown(&self) { self.pictures(); }\n\
             pub fn label(&self) { self.name(); self.inner.pictures(); }\n\
             pub fn title(&self) { self.maybe.pictures(); }\n\
             fn name(&self) {} }\n\
             pub struct Inner;\nimpl Inner { pub fn pictures(&self) { scan(); } }",
        ),
        (
            "b.rs",
            "use crate::a::scan as list;\n\
             pub fn by_import() { list(); }\n\
             pub fn by_type() { let _ = crate::a::Folder::new(); }\n\
             pub fn by_value() { let _ = [1].iter().map(crate::a::Folder::new); }\n\
             pub fn shadowed() { let scan = 1; let _ = scan; }",
        ),
        ("c.rs", "fn exempt() { crate::a::scan(); }"),
    ])?;
    assert_eq!(blocking(&graph, &["core::a::scan"]), Vec::<String>::new());
    assert_eq!(
        blocking(&graph, &[]),
        names(&[
            "core::a::Folder::label",
            "core::a::Folder::new",
            "core::a::Folder::open",
            "core::a::Folder::pictures",
            "core::a::Folder::shown",
            "core::a::Folder::title",
            "core::a::Inner::pictures",
            "core::a::scan",
            "core::b::by_import",
            "core::b::by_type",
            "core::b::by_value",
            "core::c::exempt"
        ])
    );
    Ok(())
}

#[test]
fn a_call_on_an_unknown_type_blocks_if_every_method_by_its_name_does() -> Result {
    let core = [(
        "lib.rs",
        "pub fn scan() { let _ = std::fs::read_dir(\"/x\"); }\n\
         pub struct Folder;\nimpl Folder {\n\
         pub fn pictures(&self, home: &str) { scan(); }\n\
         pub fn save(&self) { scan(); }\n\
         pub fn size(&self) { scan(); }\n\
         pub fn write(&self, text: &str) { scan(); } }\n\
         pub struct Other;\nimpl Other {\n\
         pub fn pictures(&self) {}\n\
         pub fn save(&self) { scan(); }\n\
         pub fn size(&self) {} }\n\
         pub fn by_all(folder: &Folder) { folder.save(); }\n\
         pub fn by_arguments(folder: &Folder) { folder.pictures(\"~\"); }\n\
         pub fn by_a_closure(all: &[Folder]) { all.iter().for_each(|one| one.save()); }\n\
         pub fn other_arguments(other: &Other) { other.pictures(); }\n\
         pub fn ambiguous(folder: &Folder) { folder.size(); }\n\
         pub fn of_std(options: &mut OpenOptions) { options.write(true); }",
    )];
    // The core can't have a value of the GUI's `Page`, so its `save` says nothing about the core's.
    let gui = [(
        "lib.rs",
        "pub struct Page;\nimpl Page { pub fn save(&self) {} }\n\
         pub fn ambiguous(page: &Page) { page.save(); }\n\
         pub fn by_arguments(folder: &sway_things_core::Folder) { folder.pictures(\"~\"); }",
    )];
    let graph = core_and_gui(&core, &gui)?;
    assert_eq!(
        blocking(&graph, &[]),
        names(&[
            "core::Folder::pictures",
            "core::Folder::save",
            "core::Folder::size",
            "core::Folder::write",
            "core::Other::save",
            "core::by_a_closure",
            "core::by_all",
            "core::by_arguments",
            "core::scan",
            "gui::by_arguments"
        ])
    );
    // The GUI may only call it off the main context.
    let reported: Vec<(String, String)> = calls(&graph)
        .into_iter()
        .map(|(_, from, to)| (from, to))
        .collect();
    assert_eq!(
        reported,
        [(
            "gui::by_arguments".to_owned(),
            "core::Folder::pictures".to_owned()
        )]
    );
    Ok(())
}

#[test]
fn a_use_of_the_parsers_disk_blocks() -> Result {
    let graph = graph(&[
        ("lib.rs", "pub mod sway_config; pub mod theme; mod state;"),
        (
            "sway_config/mod.rs",
            "pub mod files;\npub use files::{Disk, Files};\npub fn parse(files: &dyn Files) {}",
        ),
        (
            "sway_config/files.rs",
            "pub trait Files { fn list(&self); }\n\
             #[derive(Default)]\npub struct Disk;\n\
             impl Files for Disk { fn list(&self) {} }",
        ),
        (
            "theme.rs",
            "use crate::sway_config::{Disk, Files, parse};\n\
             pub fn on_disk() { parse(&Disk); }\n\
             pub fn by_path() { crate::sway_config::files::Disk.list(); }\n\
             pub fn by_default() { parse(&crate::sway_config::Disk::default()); }\n\
             pub fn takes(files: &Disk) { files.list(); }\n\
             pub fn caller() { on_disk(); }\n\
             pub fn generic(files: &dyn Files) { files.list(); parse(files); }",
        ),
        (
            "state.rs",
            "enum Disk { Missing }\nfn other() -> Disk { Disk::Missing }",
        ),
    ])?;
    // The parser and its trait take any `Files`; only naming the real one blocks, not the
    // state's own `Disk`.
    assert_eq!(
        blocking(&graph, &[]),
        names(&[
            "core::theme::by_default",
            "core::theme::by_path",
            "core::theme::caller",
            "core::theme::on_disk",
            "core::theme::takes"
        ])
    );
    Ok(())
}

fn calls(graph: &Graph) -> Vec<(String, String, String)> {
    let analysis = Analysis::build(graph, &[]);
    violations(rules::blocking_calls(graph, &analysis))
}

#[test]
fn the_gui_may_block_only_inside_spawn_blocking() -> Result {
    let graph = core_and_gui(
        &[
            ("lib.rs", "pub mod files;"),
            (
                "files.rs",
                "pub fn list() { let _ = std::fs::read_dir(\"/x\"); }\npub fn name() {}",
            ),
        ],
        &[
            ("lib.rs", "mod page; mod worker;"),
            (
                "page.rs",
                "use sway_things_core::files;\n\
                 fn build() { button.connect_clicked(move |_| files::list()); files::name(); }\n\
                 fn off() { let _ = gtk::gio::spawn_blocking(move || files::list()); }\n\
                 fn by_value() { let _ = gio::spawn_blocking(files::list); }\n\
                 fn helper() { files::list(); }\n\
                 fn uses_helper() { helper(); }\n\
                 fn in_thread() { std::thread::spawn(|| crate::worker::work()); }",
            ),
            (
                "worker.rs",
                "pub fn work() { let _ = std::fs::read_dir(\"/y\"); deeper(); }\n\
                 fn deeper() { sway_things_core::files::list(); }",
            ),
        ],
    )?;
    // `helper` is called by path outside spawn_blocking, so it reports where it reaches the core;
    // `uses_helper` isn't reported: the place where the GUI reaches the core is. `work` and
    // `deeper` run only in a thread.
    assert_eq!(
        calls(&graph),
        [
            found(
                rules::BLOCKING_CALLS,
                "gui::page::build",
                "core::files::list"
            ),
            found(
                rules::BLOCKING_CALLS,
                "gui::page::helper",
                "core::files::list"
            )
        ]
    );
    Ok(())
}

#[test]
fn an_async_fn_of_the_core_may_not_block_but_the_cli_may() -> Result {
    let graph = Graph::build(&[
        unit(
            "core",
            Some("sway_things_core"),
            &[(
                "lib.rs",
                "pub fn list() { let _ = std::fs::read_dir(\"/x\"); }\n\
                 pub async fn check() { list(); }\n\
                 pub async fn unblocked() { blocking::unblock(move || list()).await; }\n\
                 pub async fn by_value() { blocking::unblock(list).await; }\n\
                 pub fn sync_check() { list(); }",
            )],
        ),
        unit(
            "cli",
            Some("sway_things_cli"),
            &[("lib.rs", "pub async fn run() { sway_things_core::list(); }")],
        ),
    ])?;
    assert_eq!(
        calls(&graph),
        [found(rules::BLOCKING_CALLS, "core::check", "core::list")]
    );
    Ok(())
}

#[test]
fn a_core_function_says_blocking_exactly_when_it_blocks() -> Result {
    let graph = graph(&[(
        "lib.rs",
        "/// Lists.\n///\n/// # Blocking\n///\n/// Reads a directory.\n\
         pub fn documented() { let _ = std::fs::read_dir(\"/x\"); }\n\
         /// Lists.\npub fn undocumented() { let _ = std::fs::read_dir(\"/x\"); }\n\
         /// # Blocking\n///\n/// Not really.\npub fn needless() {}\n\
         struct S;\nimpl std::fmt::Display for S {\n\
         fn fmt(&self, f: &mut F) -> R { let _ = std::fs::read_dir(\"/x\"); Ok(()) } }",
    )])?;
    let analysis = Analysis::build(&graph, &[]);
    assert_eq!(
        violations(rules::blocking_docs(&graph, &analysis)),
        [
            found(
                rules::BLOCKING_DOCS,
                "core::needless",
                "needless # Blocking"
            ),
            found(
                rules::BLOCKING_DOCS,
                "core::undocumented",
                "missing # Blocking"
            )
        ]
    );
    Ok(())
}

#[test]
fn a_use_of_a_static_runs_its_initializer() -> Result {
    let graph = core_and_gui(
        &[
            ("lib.rs", "pub mod files;"),
            (
                "files.rs",
                "/// Lists.\n///\n/// # Blocking\n///\n/// Reads a directory.\n\
                 pub fn list() -> u8 { let _ = std::fs::read_dir(\"/x\"); 0 }\n\
                 pub static NAMES: LazyLock<u8> = LazyLock::new(|| list());\n\
                 /// Names.\npub fn names() -> u8 { *NAMES }",
            ),
        ],
        &[
            ("lib.rs", "mod lists; mod page;"),
            (
                "lists.rs",
                "use sway_things_core::files;\n\
                 thread_local! {\n\
                 /// Listed once.\n\
                 pub static LISTED: Vec<u8> = vec![files::list()];\n\
                 static EMPTY: Cell<u8> = const { Cell::new(0) }\n\
                 }\n\
                 pub static LAZY: LazyLock<u8> = LazyLock::new(|| files::list());\n\
                 static PLAIN: OnceLock<u8> = OnceLock::new();\n\
                 pub fn count() -> usize { LISTED.with(Vec::len) }\n\
                 fn quiet() { EMPTY.with(Cell::get); let _ = PLAIN.get(); }\n\
                 fn local() { let listed = 1; let _ = listed; }\n\
                 fn off() { let _ = gtk::gio::spawn_blocking(|| *LAZY); }",
            ),
            (
                "page.rs",
                "fn build() { crate::lists::LISTED.with(|_| ()); }",
            ),
        ],
    )?;
    assert_eq!(
        blocking(&graph, &[]),
        names(&[
            "core::files::NAMES",
            "core::files::list",
            "core::files::names",
            "gui::lists::LAZY",
            "gui::lists::LISTED",
            "gui::lists::count",
            "gui::page::build"
        ])
    );
    // The initializer reaches the core on the main context; `LAZY` is used only in a thread.
    assert_eq!(
        calls(&graph),
        [found(
            rules::BLOCKING_CALLS,
            "gui::lists::LISTED",
            "core::files::list"
        )]
    );
    // The function that uses the static says it blocks, not the static.
    let analysis = Analysis::build(&graph, &[]);
    assert_eq!(
        violations(rules::blocking_docs(&graph, &analysis)),
        [found(
            rules::BLOCKING_DOCS,
            "core::files::names",
            "missing # Blocking"
        )]
    );
    Ok(())
}

#[test]
fn a_control_of_gtk_that_has_a_component_is_found_once_per_module() -> Result {
    let ui = unit(
        "ui",
        Some("sway_things_ui"),
        &[("lib.rs", "fn f() { gtk::Switch::new(); }")],
    );
    let gui = unit(
        "gui",
        None,
        &[
            (
                "lib.rs",
                "mod made; mod held; mod grouped; mod in_macro; mod fine;",
            ),
            (
                "made.rs",
                "fn f() { gtk::Switch::new(); gtk::Switch::new(); gtk::SearchEntry::new(); }",
            ),
            // A component has the entry inside, so its type may be named.
            (
                "held.rs",
                "struct S { bar: gtk::ProgressBar, entry: gtk::SearchEntry }",
            ),
            ("grouped.rs", "use gtk::{Label, Spinner};"),
            (
                "in_macro.rs",
                "fn f() { vec![gtk::Scale::new(), gtk::Label::new()]; }",
            ),
            (
                "fine.rs",
                "fn f() { gtk::Button::new(); sway_things_ui::Switch::new(); }\n#[cfg(test)]\nfn t() { gtk::Switch::new(); }",
            ),
        ],
    );
    let graph = Graph::build(&[ui, gui])?;
    let mut reported = violations(rules::gtk_controls(&graph));
    reported.sort();
    assert_eq!(
        reported,
        [
            found(rules::COMPONENTS, "gui::grouped", "gtk::Spinner"),
            found(rules::COMPONENTS, "gui::held", "gtk::ProgressBar"),
            found(rules::COMPONENTS, "gui::in_macro", "gtk::Scale"),
            found(rules::COMPONENTS, "gui::made", "gtk::SearchEntry"),
            found(rules::COMPONENTS, "gui::made", "gtk::Switch"),
        ]
    );
    Ok(())
}

#[test]
fn a_component_is_not_built_from_the_classes_of_its_parts() -> Result {
    let gui = unit(
        "gui",
        None,
        &[
            ("lib.rs", "mod by_hand; mod fine;"),
            (
                "by_hand.rs",
                r#"fn f() { name.add_css_class("st-row-title"); tag.set_css_classes(&["st-badge"]); }"#,
            ),
            // A class of the page itself, and a test that looks for a part.
            (
                "fine.rs",
                "fn f() { line.add_css_class(\"st-row-titles\"); }\n#[cfg(test)]\nfn t() { found(\"st-badge\"); }",
            ),
        ],
    );
    let graph = Graph::build(&[gui])?;
    let mut reported = violations(rules::hand_built(&graph));
    reported.sort();
    assert_eq!(
        reported,
        [
            found(rules::COMPONENTS, "gui::by_hand", "st-badge"),
            found(rules::COMPONENTS, "gui::by_hand", "st-row-title"),
        ]
    );
    Ok(())
}

#[test]
fn how_long_something_moves_is_said_only_in_the_motion_module() -> Result {
    let ui = unit(
        "ui",
        Some("sway_things_ui"),
        &[
            ("lib.rs", "pub mod motion; mod part;"),
            (
                "motion.rs",
                "fn f() { stack.set_transition_duration(150); }",
            ),
            (
                "part.rs",
                "fn f() { stack.set_transition_duration(150); stack.set_transition_duration(time); }",
            ),
        ],
    );
    let graph = Graph::build(&[ui])?;
    let sheet = "/* takes 1s\n   or 2s */ a { transition: color 150ms; }\n\
                 b { transition: color var(--st-state), top 1.5s; color: #1555ms; width: 20px; }\n\
                 .st-2s { animation: st-8s var(--st-move); }";
    let sheets = [("page.css".to_owned(), sheet.to_owned())];
    let all = rules::durations(&graph, &sheets);
    let lines: Vec<&str> = all.iter().map(|one| one.location.as_str()).collect();
    assert_eq!(
        lines,
        ["crates/ui/src/part.rs:1", "page.css:2", "page.css:3"]
    );
    assert_eq!(
        violations(all),
        [
            found(rules::MOTION, "page.css", "1.5s"),
            found(rules::MOTION, "page.css", "150ms"),
            found(rules::MOTION, "ui::part", "set_transition_duration"),
        ]
    );
    Ok(())
}

#[test]
fn a_door_is_found_in_code_and_macros_but_not_in_its_module_or_in_tests() -> Result {
    let graph = graph(&[
        ("lib.rs", "mod door; mod a; mod b;"),
        (
            "door.rs",
            "pub mod inner { fn f() { std::process::Command::new(\"setsid\"); } }",
        ),
        (
            "a.rs",
            "fn f() { Command::new(\"setsid\").arg(\"-f\"); Command::new(\"other\"); }\n\
             fn g(bus: Bus) { log!(\"{}\", bus.call_method(1)); }\n\
             #[cfg(test)] mod tests { fn t() { Command::new(\"setsid\"); } }",
        ),
        (
            "b.rs",
            "fn f() { run!(Command::new(\"setsid\")); let open = fs::write; }",
        ),
    ])?;
    let doors = [Door {
        calls: &["Command::new(\"setsid\")", ".call_method", "fs::write"],
        through: &["core::door"],
        instead: "Take the door",
    }];
    let found: Vec<(String, String)> = doors::bypassed(&graph, &doors)
        .into_iter()
        .map(|violation| (violation.from, violation.to))
        .collect();
    assert_eq!(
        found,
        [
            edge("core::a", "Command::new(\"setsid\")"),
            edge("core::a", ".call_method"),
            edge("core::b", "Command::new(\"setsid\")"),
            edge("core::b", "fs::write"),
        ]
    );
    Ok(())
}
