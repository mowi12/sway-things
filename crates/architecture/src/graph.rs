// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The module graph: one node per module (a file or an inline `mod x { … }`), one edge per module
//! that a module uses.
//!
//! Edges come from `use` items (groups, globs, renames, `self`, `super`, `crate`), from paths of two
//! or more segments in expressions, types, patterns and attributes, and from `sway_things_core::…`
//! and the other crates' names. A path resolves to the module that *defines* the item: a
//! `pub use crate::…` re-export is followed, transitively, so reaching an item through a module
//! that re-exports it is an edge to the defining module. Importing a module (`use crate::state;`)
//! is no edge by itself; the paths through it (`state::load`) are.
//!
//! Skipped: items behind `#[cfg(test)]`, `#[cfg(doc)]` or the `test-support` feature, `tests.rs`
//! files, and doc comments. Macro bodies are token streams, not syntax: they are scanned for
//! `a::b` sequences that resolve to a module of the workspace, best effort (a path built by the
//! macro itself is missed).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, ImplItem, Item, Meta, TraitItem, UseTree};

use crate::Error;

/// Where the source files of a [`Unit`] come from.
#[derive(Debug, Clone)]
pub enum Files {
    /// Read from this directory.
    Disk(PathBuf),
    /// In memory, by path relative to the source directory (fixtures of the resolver's tests).
    Memory(BTreeMap<String, String>),
}

impl Files {
    fn read(&self, path: &str) -> Option<String> {
        match self {
            Self::Disk(dir) => fs::read_to_string(dir.join(path)).ok(),
            Self::Memory(files) => files.get(path).cloned(),
        }
    }
}

/// One crate root: a library or a binary.
#[derive(Debug, Clone)]
pub struct Unit {
    /// The short name that starts the names of its modules, e.g. `core` for `core::state::file`.
    pub name: String,
    /// The name other crates use for it (`sway_things_core`); `None` for a binary.
    pub extern_name: Option<String>,
    /// The source directory relative to the workspace, for messages, e.g. `crates/core/src`.
    pub dir: String,
    /// The root file relative to the source directory, e.g. `lib.rs`.
    pub root: String,
    /// The source files.
    pub files: Files,
}

/// A module of the graph.
pub struct Module {
    /// The full name: the unit's name and the module path, e.g. `core::state::file`.
    pub name: String,
    /// Index of the unit in the list given to [`Graph::build`].
    pub unit: usize,
    /// The module path below the crate root; empty for the root.
    pub path: Vec<String>,
    /// The file that holds it, relative to the workspace.
    pub file: String,
    /// The parent module; `None` for a crate root.
    pub parent: Option<usize>,
    children: BTreeMap<String, usize>,
    defined: BTreeSet<String>,
    imports: BTreeMap<String, Vec<String>>,
    globs: Vec<Vec<String>>,
    items: Vec<Item>,
    declarations: Vec<Declaration>,
}

impl Module {
    /// The top-level module this module belongs to (its first path segment); `None` for the root.
    pub fn top(&self) -> Option<&str> {
        self.path.first().map(String::as_str)
    }

    /// The module that declares it; `None` for the root.
    pub fn parent(&self) -> Option<usize> {
        self.parent
    }

    /// Its items, without the modules it declares and without the items the normal build leaves
    /// out (`#[cfg(test)]`, `test-support`).
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The modules it declares (`mod x;`, `mod x { … }`), also those the normal build leaves out.
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }
}

/// A `mod` item.
#[derive(Debug, Clone)]
pub struct Declaration {
    /// The module's name.
    pub name: String,
    /// The line of `mod`.
    pub line: usize,
    /// Whether it is declared behind `#[cfg(any(test, feature = "test-support"))]` (in either order).
    pub test_support: bool,
    /// Whether it is `pub mod`, and not only visible inside the crate.
    pub public: bool,
}

/// What a path names: a module, or an item defined in a module with the path inside it (`["f"]`
/// for a function, `["Type", "f"]` for an associated function).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// A module.
    Module(usize),
    /// An item of this module and its path below the module.
    Item(usize, Vec<String>),
}

impl Named {
    /// The module that defines what the path names, or the module itself.
    pub fn module(&self) -> usize {
        match self {
            Self::Module(module) | Self::Item(module, _) => *module,
        }
    }

    /// The name of the item as its module defines it (`Type` for `Type::f`); `None` for a module.
    pub fn item(&self) -> Option<&str> {
        match self {
            Self::Module(_) => None,
            Self::Item(_, path) => path.first().map(String::as_str),
        }
    }
}

/// An edge: `from` uses something defined in `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// The using module.
    pub from: usize,
    /// The module that defines what is used.
    pub to: usize,
    /// The lines in `from`'s file where it is used, sorted; 0 where unknown.
    pub lines: Vec<usize>,
}

/// One item that a module uses from another module: the finer grain of an [`Edge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The using module.
    pub from: usize,
    /// The module that defines the item.
    pub to: usize,
    /// The item's name as `to` defines it (`Type` for `Type::f`); `None` where the module itself is
    /// used: a glob import, or a public re-export of the module.
    pub item: Option<String>,
    /// The lines in `from`'s file where it is used, sorted; 0 where unknown.
    pub lines: Vec<usize>,
}

/// The module graph of a set of units.
pub struct Graph {
    modules: Vec<Module>,
    roots: Vec<usize>,
    externs: BTreeMap<String, usize>,
    edges: BTreeMap<(usize, usize), BTreeSet<usize>>,
    uses: BTreeMap<(usize, usize, Option<String>), BTreeSet<usize>>,
}

/// The `(module, name)` lookups a resolution has made, so an import or glob loop ends.
type Seen = BTreeSet<(usize, String)>;

impl Graph {
    /// Reads and parses the units and resolves every path.
    ///
    /// # Errors
    ///
    /// When a root file is missing or a file doesn't parse.
    pub fn build(units: &[Unit]) -> Result<Self, Error> {
        let mut graph = Self {
            modules: Vec::new(),
            roots: Vec::new(),
            externs: BTreeMap::new(),
            edges: BTreeMap::new(),
            uses: BTreeMap::new(),
        };
        for (index, unit) in units.iter().enumerate() {
            let text = unit
                .files
                .read(&unit.root)
                .ok_or_else(|| Error::new(format!("{}/{} is missing", unit.dir, unit.root)))?;
            let file = parse(unit, &unit.root, &text)?;
            let root = graph.add_module(unit, index, &[], &unit.root, None, file.items, "")?;
            graph.roots.push(root);
            if let Some(name) = &unit.extern_name {
                graph.externs.insert(name.clone(), root);
            }
        }
        for module in 0..graph.modules.len() {
            let mut collector = Edges {
                graph: &graph,
                from: module,
                found: Vec::new(),
            };
            for item in &graph.modules[module].items {
                collector.visit_item(item);
            }
            let found = collector.found;
            for (to, item, line) in found {
                if to != module {
                    graph.edges.entry((module, to)).or_default().insert(line);
                    graph
                        .uses
                        .entry((module, to, item))
                        .or_default()
                        .insert(line);
                }
            }
        }
        Ok(graph)
    }

    /// All modules; an edge's `from` and `to` index into it.
    pub fn modules(&self) -> &[Module] {
        &self.modules
    }

    /// The module with this full name.
    pub fn module(&self, name: &str) -> Option<usize> {
        self.modules.iter().position(|module| module.name == name)
    }

    /// All edges, sorted by `from` and `to`.
    pub fn edges(&self) -> Vec<Edge> {
        self.edges
            .iter()
            .map(|(&(from, to), lines)| Edge {
                from,
                to,
                lines: lines.iter().copied().collect(),
            })
            .collect()
    }

    /// Whether the module with the full name `module` defines an item `name` itself.
    pub fn defines(&self, module: &str, name: &str) -> bool {
        self.module(module)
            .is_some_and(|module| self.modules[module].defined.contains(name))
    }

    /// All uses of an item (or a module) of another module, sorted by `from`, `to` and the item.
    pub fn uses(&self) -> Vec<Use> {
        self.uses
            .iter()
            .map(|((from, to, item), lines)| Use {
                from: *from,
                to: *to,
                item: item.clone(),
                lines: lines.iter().copied().collect(),
            })
            .collect()
    }

    /// The constants of other modules that the modules `which` picks re-export by name
    /// (`pub use crate::registry::output::POSITION`), as the defining module and the name there.
    pub fn passed_on(&self, which: impl Fn(&Module) -> bool) -> BTreeSet<(usize, String)> {
        let mut found = BTreeSet::new();
        for (index, module) in self.modules.iter().enumerate() {
            if !which(module) {
                continue;
            }
            for item in &module.items {
                let Item::Use(item) = item else { continue };
                if matches!(item.vis, syn::Visibility::Inherited) || test_only(&item.attrs) {
                    continue;
                }
                for leaf in use_leaves(item) {
                    let Leaf::Named { segments, .. } = leaf else {
                        continue;
                    };
                    if let Some(Named::Item(to, path)) = self.resolve_named(index, &segments)
                        && let [name] = path.as_slice()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                    {
                        found.insert((to, name.clone()));
                    }
                }
            }
        }
        found
    }

    /// The edges as pairs of module names, for tests.
    pub fn edge_names(&self) -> BTreeSet<(String, String)> {
        self.edges
            .keys()
            .map(|&(from, to)| {
                (
                    self.modules[from].name.clone(),
                    self.modules[to].name.clone(),
                )
            })
            .collect()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the position of a module in the tree has these parts"
    )]
    fn add_module(
        &mut self,
        unit: &Unit,
        unit_index: usize,
        path: &[String],
        file: &str,
        parent: Option<usize>,
        items: Vec<Item>,
        child_dir: &str,
    ) -> Result<usize, Error> {
        let id = self.modules.len();
        let name = if path.is_empty() {
            unit.name.clone()
        } else {
            format!("{}::{}", unit.name, path.join("::"))
        };
        self.modules.push(Module {
            name,
            unit: unit_index,
            path: path.to_vec(),
            file: format!("{}/{file}", unit.dir),
            parent,
            children: BTreeMap::new(),
            defined: BTreeSet::new(),
            imports: BTreeMap::new(),
            globs: Vec::new(),
            items: Vec::new(),
            declarations: Vec::new(),
        });
        let mut kept = Vec::new();
        for item in items {
            if let Item::Mod(module) = &item {
                self.modules[id].declarations.push(Declaration {
                    name: module.ident.to_string(),
                    line: line(module.mod_token.span),
                    test_support: test_support_gate(&module.attrs),
                    public: matches!(module.vis, syn::Visibility::Public(_)),
                });
            }
            if test_only(item_attrs(&item)) {
                continue;
            }
            let Item::Mod(module) = item else {
                if let Some(defined) = item_name(&item) {
                    self.modules[id].defined.insert(defined);
                }
                if let Item::Macro(mac) = &item {
                    for local in thread_locals(&mac.mac) {
                        self.modules[id].defined.insert(local.ident.to_string());
                    }
                }
                kept.push(item);
                continue;
            };
            let child_name = module.ident.to_string();
            let mut child_path = path.to_vec();
            child_path.push(child_name.clone());
            let dir = join(child_dir, &child_name);
            let child = if let Some((_, inner)) = module.content {
                Some(self.add_module(unit, unit_index, &child_path, file, Some(id), inner, &dir)?)
            } else {
                let flat = format!("{dir}.rs");
                let nested = format!("{dir}/mod.rs");
                let found = [flat, nested]
                    .into_iter()
                    .find_map(|path| unit.files.read(&path).map(|text| (path, text)));
                match found {
                    // A file of tests only, kept out like the `#[cfg(test)]` items.
                    Some((path, _)) if path.ends_with("/tests.rs") || path == "tests.rs" => None,
                    Some((child_file, text)) => {
                        let parsed = parse(unit, &child_file, &text)?;
                        Some(self.add_module(
                            unit,
                            unit_index,
                            &child_path,
                            &child_file,
                            Some(id),
                            parsed.items,
                            &dir,
                        )?)
                    }
                    // Generated or included from elsewhere: no source to read.
                    None => None,
                }
            };
            if let Some(child) = child {
                self.modules[id].children.insert(child_name, child);
            }
        }
        let mut uses = Uses::default();
        for item in &kept {
            uses.visit_item(item);
        }
        let module = &mut self.modules[id];
        for (local, segments) in uses.named {
            module.imports.entry(local).or_insert(segments);
        }
        module.globs = uses.globs;
        module.items = kept;
        Ok(id)
    }
}

impl Graph {
    /// What a path written in module `ctx` names, with the item's name as it is defined (an import
    /// `use a::f as g` makes `g` name `f` of `a`). `None` for a path that leaves the workspace.
    pub fn resolve_named(&self, ctx: usize, segments: &[String]) -> Option<Named> {
        self.resolve_named_in(ctx, segments, &mut Seen::new())
    }

    fn resolve_named_in(&self, ctx: usize, segments: &[String], seen: &mut Seen) -> Option<Named> {
        let (first, mut rest) = segments.split_first()?;
        let unit = self.modules[ctx].unit;
        let mut current = match first.as_str() {
            "::" => {
                let (name, after) = rest.split_first()?;
                rest = after;
                Named::Module(*self.externs.get(name)?)
            }
            "crate" => Named::Module(*self.roots.get(unit)?),
            "self" => Named::Module(ctx),
            "super" => Named::Module(self.modules[ctx].parent?),
            name => match self.lookup_named(ctx, name, seen) {
                Some(named) => named,
                None => Named::Module(*self.externs.get(name)?),
            },
        };
        for segment in rest {
            current = match current {
                Named::Module(module) => match segment.as_str() {
                    "self" => Named::Module(module),
                    "super" => Named::Module(self.modules[module].parent?),
                    name => self
                        .lookup_named(module, name, seen)
                        .unwrap_or_else(|| Named::Item(module, vec![name.to_owned()])),
                },
                Named::Item(module, mut path) => {
                    path.push(segment.clone());
                    Named::Item(module, path)
                }
            };
        }
        Some(current)
    }

    fn lookup_named(&self, module: usize, name: &str, seen: &mut Seen) -> Option<Named> {
        if !seen.insert((module, name.to_owned())) {
            return None;
        }
        let data = &self.modules[module];
        if let Some(&child) = data.children.get(name) {
            return Some(Named::Module(child));
        }
        if let Some(segments) = data.imports.get(name) {
            return self.resolve_named_in(module, segments, seen);
        }
        if data.defined.contains(name) {
            return Some(Named::Item(module, vec![name.to_owned()]));
        }
        // The path of a glob is resolved with its own copy of the lookups made so far: the
        // lookups it makes itself (`sway_things_core`, `ipc`) would otherwise count as made when
        // the path that asked for `name` goes on to the same modules.
        data.globs.iter().find_map(|glob| {
            match self.resolve_named_in(module, glob, &mut seen.clone()) {
                Some(Named::Module(source)) if source != module => {
                    self.lookup_named(source, name, seen)
                }
                _ => None,
            }
        })
    }

    /// A path written in module `ctx` with its first segment replaced through the module's
    /// imports, for paths that leave the workspace: `thread::sleep` after `use std::thread;` is
    /// `std::thread::sleep`. A leading `::` is dropped.
    pub fn expand(&self, ctx: usize, segments: &[String]) -> Vec<String> {
        let mut path: Vec<String> = segments
            .iter()
            .skip_while(|segment| *segment == "::")
            .cloned()
            .collect();
        let imports = &self.modules[ctx].imports;
        for _ in 0..8 {
            let Some(first) = path.first() else {
                break;
            };
            if self.modules[ctx].children.contains_key(first) {
                break;
            }
            let Some(import) = imports.get(first) else {
                break;
            };
            if import.first() == Some(first) && import.len() == 1 {
                break;
            }
            let mut expanded: Vec<String> = import
                .iter()
                .skip_while(|segment| *segment == "::")
                .cloned()
                .collect();
            expanded.extend(path.into_iter().skip(1));
            path = expanded;
        }
        path
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

fn parse(unit: &Unit, file: &str, text: &str) -> Result<syn::File, Error> {
    syn::parse_file(text).map_err(|error| {
        let start = error.span().start();
        Error::new(format!(
            "{}/{file}:{}:{}: {error}",
            unit.dir,
            start.line,
            start.column + 1
        ))
    })
}

pub(crate) fn line(span: Span) -> usize {
    span.start().line
}

/// One leaf of a `use` tree.
enum Leaf {
    /// `use a::b::C;` or `use a::b::C as D;`: the full path and the local name, if any (`as _`).
    Named {
        segments: Vec<String>,
        local: Option<String>,
        line: usize,
    },
    /// `use a::b::*;`: the path of the module.
    Glob { segments: Vec<String>, line: usize },
}

fn leaves(tree: &UseTree, prefix: &mut Vec<String>, line: usize, out: &mut Vec<Leaf>) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            leaves(&path.tree, prefix, self::line(path.ident.span()), out);
            prefix.pop();
        }
        UseTree::Name(name) => {
            let ident = name.ident.to_string();
            let line = self::line(name.ident.span());
            if ident == "self" {
                let local = prefix.last().cloned();
                out.push(Leaf::Named {
                    segments: prefix.clone(),
                    local,
                    line,
                });
            } else {
                let mut segments = prefix.clone();
                segments.push(ident.clone());
                out.push(Leaf::Named {
                    segments,
                    local: Some(ident),
                    line,
                });
            }
        }
        UseTree::Rename(rename) => {
            let mut segments = prefix.clone();
            if rename.ident != "self" {
                segments.push(rename.ident.to_string());
            }
            let local = Some(rename.rename.to_string()).filter(|local| local != "_");
            out.push(Leaf::Named {
                segments,
                local,
                line: self::line(rename.ident.span()),
            });
        }
        UseTree::Glob(_) => out.push(Leaf::Glob {
            segments: prefix.clone(),
            line,
        }),
        UseTree::Group(group) => {
            for tree in &group.items {
                leaves(tree, prefix, line, out);
            }
        }
    }
}

fn use_leaves(item: &syn::ItemUse) -> Vec<Leaf> {
    let mut prefix = Vec::new();
    if item.leading_colon.is_some() {
        prefix.push("::".to_owned());
    }
    let mut out = Vec::new();
    leaves(&item.tree, &mut prefix, line(item.use_token.span), &mut out);
    out
}

/// Collects the `use` items of a module, also those inside function bodies.
#[derive(Default)]
struct Uses {
    named: Vec<(String, Vec<String>)>,
    globs: Vec<Vec<String>>,
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_item(&mut self, item: &'ast Item) {
        if !test_only(item_attrs(item)) && !matches!(item, Item::Mod(_)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if !test_only(impl_item_attrs(item)) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        if !test_only(trait_item_attrs(item)) {
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        for leaf in use_leaves(item) {
            match leaf {
                Leaf::Named {
                    segments,
                    local: Some(local),
                    ..
                } => self.named.push((local, segments)),
                Leaf::Named { local: None, .. } => {}
                Leaf::Glob { segments, .. } => self.globs.push(segments),
            }
        }
    }
}

/// Collects the edges of one module.
struct Edges<'g> {
    graph: &'g Graph,
    from: usize,
    found: Vec<(usize, Option<String>, usize)>,
}

impl Edges<'_> {
    fn path(&mut self, segments: &[String], line: usize) {
        if let Some(named) = self.graph.resolve_named(self.from, segments) {
            self.add(&named, line);
        }
    }

    fn add(&mut self, named: &Named, line: usize) {
        self.found
            .push((named.module(), named.item().map(str::to_owned), line));
    }

    /// Scans a token stream for `a::b…` sequences (macro bodies, attribute arguments).
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let mut index = 0;
        while let Some(token) = tokens.get(index) {
            match token {
                TokenTree::Group(group) => {
                    self.tokens(group.stream());
                    index += 1;
                }
                TokenTree::Ident(ident) => {
                    let mut segments = vec![ident.to_string()];
                    let mut next = index + 1;
                    while let (
                        Some(TokenTree::Punct(a)),
                        Some(TokenTree::Punct(b)),
                        Some(TokenTree::Ident(part)),
                    ) = (tokens.get(next), tokens.get(next + 1), tokens.get(next + 2))
                    {
                        if a.as_char() != ':' || b.as_char() != ':' {
                            break;
                        }
                        segments.push(part.to_string());
                        next += 3;
                    }
                    // A `$name::…` of a macro_rules body is a metavariable, not a path; `$crate` is.
                    let metavariable = index > 0
                        && matches!(tokens.get(index - 1), Some(TokenTree::Punct(p)) if p.as_char() == '$')
                        && segments[0] != "crate";
                    if segments.len() >= 2 && !metavariable {
                        self.path(&segments, line(ident.span()));
                    }
                    index = next;
                }
                TokenTree::Punct(_) | TokenTree::Literal(_) => index += 1,
            }
        }
    }
}

impl<'ast> Visit<'ast> for Edges<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        if !test_only(item_attrs(item)) && !matches!(item, Item::Mod(_)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if !test_only(impl_item_attrs(item)) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        if !test_only(trait_item_attrs(item)) {
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        let public = !matches!(item.vis, syn::Visibility::Inherited);
        for leaf in use_leaves(item) {
            match leaf {
                Leaf::Named { segments, line, .. } => {
                    match self.graph.resolve_named(self.from, &segments) {
                        // Importing a module is no edge by itself; the paths through it are. A
                        // public re-export of a module is part of this module's API, so it counts.
                        Some(named @ Named::Module(_)) if public => self.add(&named, line),
                        Some(Named::Module(_)) | None => {}
                        Some(named @ Named::Item(..)) => self.add(&named, line),
                    }
                }
                Leaf::Glob { segments, line } => self.path(&segments, line),
            }
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if path.segments.len() >= 2 || path.leading_colon.is_some() {
            let mut segments = Vec::new();
            if path.leading_colon.is_some() {
                segments.push("::".to_owned());
            }
            segments.extend(
                path.segments
                    .iter()
                    .map(|segment| segment.ident.to_string()),
            );
            let line = path
                .segments
                .first()
                .map_or(0, |segment| line(segment.ident.span()));
            self.path(&segments, line);
        }
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }

    fn visit_attribute(&mut self, attr: &'ast Attribute) {
        if attr.path().is_ident("doc") {
            return;
        }
        if let Meta::List(list) = &attr.meta {
            self.tokens(list.tokens.clone());
        }
        visit::visit_attribute(self, attr);
    }

    // `pub(in crate::widgets)` limits who may use an item; it uses nothing.
    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}
}

/// Whether attributes hold `#[cfg(any(test, feature = "test-support"))]`, in either order.
fn test_support_gate(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        let Ok(Meta::List(list)) = attr.parse_args::<Meta>() else {
            return false;
        };
        if !list.path.is_ident("any") {
            return false;
        }
        let Ok(args) = list.parse_args_with(Punctuated::<Meta, syn::Token![,]>::parse_terminated)
        else {
            return false;
        };
        let test = args.iter().any(|meta| matches!(meta, Meta::Path(path) if path.is_ident("test")));
        let support = args.iter().any(|meta| {
            matches!(meta, Meta::NameValue(pair) if pair.path.is_ident("feature")
                && matches!(&pair.value, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(value), .. })
                    if value.value() == "test-support"))
        });
        args.len() == 2 && test && support
    })
}

/// Whether the attributes keep an item out of the normal build: `#[cfg(test)]`, `#[cfg(doc)]`,
/// `#[cfg(feature = "test-support")]` and `any`/`all` combinations of them.
pub(crate) fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .parse_args::<Meta>()
                .is_ok_and(|meta| test_only_predicate(&meta))
    })
}

fn test_only_predicate(meta: &Meta) -> bool {
    match meta {
        Meta::Path(path) => path.is_ident("test") || path.is_ident("doc"),
        Meta::NameValue(pair) => {
            pair.path.is_ident("feature")
                && matches!(&pair.value, syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(value), .. }) if value.value() == "test-support")
        }
        Meta::List(list) => {
            let Ok(args) =
                list.parse_args_with(Punctuated::<Meta, syn::Token![,]>::parse_terminated)
            else {
                return false;
            };
            if list.path.is_ident("any") {
                !args.is_empty() && args.iter().all(test_only_predicate)
            } else {
                list.path.is_ident("all") && args.iter().any(test_only_predicate)
            }
        }
    }
}

pub(crate) fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => &[],
    }
}

pub(crate) fn impl_item_attrs(item: &ImplItem) -> &[Attribute] {
    match item {
        ImplItem::Const(item) => &item.attrs,
        ImplItem::Fn(item) => &item.attrs,
        ImplItem::Type(item) => &item.attrs,
        ImplItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

pub(crate) fn trait_item_attrs(item: &TraitItem) -> &[Attribute] {
    match item {
        TraitItem::Const(item) => &item.attrs,
        TraitItem::Fn(item) => &item.attrs,
        TraitItem::Type(item) => &item.attrs,
        TraitItem::Macro(item) => &item.attrs,
        _ => &[],
    }
}

/// A `static` declared in a `thread_local!`.
pub(crate) struct ThreadLocal {
    /// Its attributes, the doc comment among them.
    pub attrs: Vec<Attribute>,
    /// Its name.
    pub ident: syn::Ident,
    /// Its initializer, `const { … }` included.
    pub init: syn::Expr,
}

/// The statics a `thread_local!` (also `std::thread_local!`) declares; none for another macro or
/// a body that doesn't parse.
pub(crate) fn thread_locals(mac: &syn::Macro) -> Vec<ThreadLocal> {
    if mac
        .path
        .segments
        .last()
        .is_none_or(|segment| segment.ident != "thread_local")
    {
        return Vec::new();
    }
    mac.parse_body_with(|input: syn::parse::ParseStream<'_>| {
        let mut out = Vec::new();
        while !input.is_empty() {
            let attrs = input.call(Attribute::parse_outer)?;
            input.parse::<syn::Visibility>()?;
            input.parse::<syn::Token![static]>()?;
            let ident = input.parse()?;
            input.parse::<syn::Token![:]>()?;
            input.parse::<syn::Type>()?;
            input.parse::<syn::Token![=]>()?;
            let init = input.parse()?;
            if !input.is_empty() {
                input.parse::<syn::Token![;]>()?;
            }
            out.push(ThreadLocal { attrs, ident, init });
        }
        Ok(out)
    })
    .unwrap_or_default()
}

fn item_name(item: &Item) -> Option<String> {
    let ident = match item {
        Item::Const(item) => &item.ident,
        Item::Enum(item) => &item.ident,
        Item::Fn(item) => &item.sig.ident,
        Item::Macro(item) => item.ident.as_ref()?,
        Item::Static(item) => &item.ident,
        Item::Struct(item) => &item.ident,
        Item::Trait(item) => &item.ident,
        Item::TraitAlias(item) => &item.ident,
        Item::Type(item) => &item.ident,
        Item::Union(item) => &item.ident,
        _ => return None,
    };
    Some(ident.to_string())
}
