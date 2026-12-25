// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether the gallery shows every component of the UI library (R11).
//!
//! A component is what a page can take from `crates/ui`: a public widget or a public function,
//! outside [`NOT_COMPONENTS`]. The gallery shows it when it uses it by name, or uses a component
//! that has it inside: a message shows the line that counts down in it. A module that is used
//! counts as used whole, so what its own functions use is shown too. That can't tell whether the
//! gallery shows a component in every state.

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use syn::{Item, UseTree, Visibility};

use crate::graph::{Graph, Module, Named};

/// The top-level modules of the UI library that hold no component: how things move, wait and look.
pub const NOT_COMPONENTS: &[&str] = &["motion", "style", "tokens", "wait"];

/// What the gallery doesn't name although a page can take it, each with where it is seen.
pub const SEEN_IN: &[(&str, &str)] = &[
    (
        "ui::font_picker::Sample",
        "the font picker and its button, which make it",
    ),
    (
        "ui::loupe::Loupe",
        "`loupe::pick`, which opens one per screen",
    ),
    (
        "ui::name::show_emoji",
        "`emoji_button`, which calls it for each emoji that is picked",
    ),
    ("ui::tile::Tile", "`tile::tile`, which makes it"),
    (
        "ui::tile::is_picked",
        "`tile::picks_one`, whose mark it asks for",
    ),
];

/// A public widget or function of the UI library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    /// Its name with that of its module, e.g. `ui::tip::chip`.
    pub name: String,
    /// Where it is defined: `file:line`.
    pub location: String,
    module: usize,
    item: String,
}

/// The components of the UI library.
pub fn components(graph: &Graph) -> Vec<Component> {
    let Some(root) = graph.module("ui") else {
        return Vec::new();
    };
    let modules = graph.modules();
    let exported = exported(graph, root);
    let mut found = Vec::new();
    for (index, module) in modules.iter().enumerate() {
        let is_part = module.unit == modules[root].unit
            && module
                .top()
                .is_none_or(|top| !NOT_COMPONENTS.contains(&top));
        if !is_part {
            continue;
        }
        let is_public = is_public(graph, index);
        for (item, line) in module.items().iter().filter_map(takeable) {
            if is_public || exported.contains(&(index, item.clone())) {
                found.push(Component {
                    name: format!("{}::{item}", module.name),
                    location: format!("{}:{line}", module.file),
                    module: index,
                    item,
                });
            }
        }
    }
    found
}

/// The components that the unit `gallery` doesn't show, also those of [`SEEN_IN`].
pub fn missing(graph: &Graph) -> Vec<Component> {
    let shown = shown(graph);
    components(graph)
        .into_iter()
        .filter(|component| !shown.contains(&(component.module, component.item.clone())))
        .collect()
}

/// The items the gallery uses, and those that the modules of these use in turn.
fn shown(graph: &Graph) -> BTreeSet<(usize, String)> {
    let modules = graph.modules();
    let uses = graph.uses();
    let mut items = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut open: Vec<usize> = (0..modules.len())
        .filter(|&index| modules[index].name.split("::").next() == Some("gallery"))
        .collect();
    while let Some(from) = open.pop() {
        if !seen.insert(from) {
            continue;
        }
        // A function with the name of its module: the graph takes `use crate::choices` for the
        // module.
        for path in imports(&modules[from], false) {
            let (Some(Named::Module(to)), Some(name)) =
                (graph.resolve_named(from, &path), path.last())
            else {
                continue;
            };
            if graph.defines(&modules[to].name, name) {
                items.insert((to, name.clone()));
                open.push(to);
            }
        }
        for used in uses.iter().filter(|used| used.from == from) {
            // The root only hands everything on, and a part that names the widget it belongs to
            // doesn't show it.
            let to = &modules[used.to];
            let is_around = modules[from].name.starts_with(&format!("{}::", to.name));
            if to.path.is_empty() || is_around {
                continue;
            }
            if let Some(item) = &used.item {
                items.insert((used.to, item.clone()));
            }
            open.push(used.to);
        }
    }
    items
}

/// Whether every module on the way to this one is public.
fn is_public(graph: &Graph, module: usize) -> bool {
    let mut current = Some(module);
    while let Some(index) = current {
        let module = &graph.modules()[index];
        current = module.parent();
        if let (Some(parent), Some(name)) = (current, module.path.last()) {
            let declared = graph.modules()[parent].declarations();
            if !declared.iter().any(|one| one.name == *name && one.public) {
                return false;
            }
        }
    }
    true
}

/// What the root re-exports, by the module that defines it.
fn exported(graph: &Graph, root: usize) -> BTreeSet<(usize, String)> {
    imports(&graph.modules()[root], true)
        .iter()
        .filter_map(|path| match graph.resolve_named(root, path)? {
            Named::Item(module, path) => Some((module, path.first()?.clone())),
            Named::Module(_) => None,
        })
        .collect()
}

/// The paths that the `use` items of `module` name, or only the public ones.
fn imports(module: &Module, only_public: bool) -> Vec<Vec<String>> {
    let mut paths = Vec::new();
    for item in module.items() {
        let Item::Use(item) = item else { continue };
        if !only_public || matches!(item.vis, Visibility::Public(_)) {
            leaves(&item.tree, &mut Vec::new(), &mut paths);
        }
    }
    paths
}

/// The paths a `use` names.
fn leaves(tree: &UseTree, before: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    let mut leaf = |name: String| {
        let mut path = before.clone();
        path.push(name);
        out.push(path);
    };
    match tree {
        UseTree::Name(name) => leaf(name.ident.to_string()),
        UseTree::Rename(name) => leaf(name.ident.to_string()),
        UseTree::Path(path) => {
            before.push(path.ident.to_string());
            leaves(&path.tree, before, out);
            before.pop();
        }
        UseTree::Group(group) => {
            for tree in &group.items {
                leaves(tree, before, out);
            }
        }
        UseTree::Glob(_) => {}
    }
}

/// The public function or widget an item defines, with its line.
fn takeable(item: &Item) -> Option<(String, usize)> {
    match item {
        Item::Fn(function) if matches!(function.vis, Visibility::Public(_)) => Some((
            function.sig.ident.to_string(),
            function.sig.ident.span().start().line,
        )),
        Item::Macro(item) => {
            let name = &item.mac.path.segments.last()?.ident;
            if name != "wrapper" {
                return None;
            }
            Some((wrapped(&item.mac.tokens)?, name.span().start().line))
        }
        _ => None,
    }
}

/// The name of the public type in the body of a `glib::wrapper!`.
fn wrapped(body: &TokenStream) -> Option<String> {
    let tokens: Vec<TokenTree> = body.clone().into_iter().collect();
    tokens.windows(3).find_map(|three| match three {
        [
            TokenTree::Ident(public),
            TokenTree::Ident(kind),
            TokenTree::Ident(name),
        ] if public == "pub" && kind == "struct" => Some(name.to_string()),
        _ => None,
    })
}
