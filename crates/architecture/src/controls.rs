// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The GTK types that the modules name (`gtk::Switch::new()`, `&gtk::Switch`): in code and in
//! macro bodies (scanned token by token). The items the module graph leaves out (`#[cfg(test)]`,
//! `test-support`, `tests.rs`) are left out here too.

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{ImplItem, Item, TraitItem};

use crate::graph::{self, Graph};

/// One place that names a type of GTK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The module it is written in, an index into [`Graph::modules`].
    pub module: usize,
    /// Its line.
    pub line: usize,
    /// The type's name without the crate, e.g. `Switch`.
    pub name: String,
    /// Whether one is made there: a function of the type is named (`gtk::Switch::new`), not only
    /// the type.
    pub made: bool,
}

/// The GTK types that every module of the graph names, in the order of the modules.
pub fn named(graph: &Graph) -> Vec<Named> {
    let mut collector = Collector {
        module: 0,
        found: Vec::new(),
    };
    for (index, module) in graph.modules().iter().enumerate() {
        collector.module = index;
        for item in module.items() {
            collector.visit_item(item);
        }
    }
    collector.found
}

struct Collector {
    module: usize,
    found: Vec<Named>,
}

impl Collector {
    fn add(&mut self, name: &syn::Ident, made: bool) {
        self.found.push(Named {
            module: self.module,
            line: graph::line(name.span()),
            name: name.to_string(),
            made,
        });
    }

    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Ident(gtk) if gtk == "gtk" => {
                    let leads_on = |at: usize| {
                        let colon = |at| matches!(tokens.get(at), Some(TokenTree::Punct(sign)) if sign.as_char() == ':');
                        colon(at) && colon(at + 1)
                    };
                    let name = tokens.get(index + 3);
                    if let (true, Some(TokenTree::Ident(name))) = (leads_on(index + 1), name) {
                        self.add(name, leads_on(index + 4));
                    }
                }
                _ => {}
            }
        }
    }

    /// The names an import takes from GTK, at any depth of its groups.
    fn imported(&mut self, tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Name(name) => self.add(&name.ident, false),
            syn::UseTree::Rename(name) => self.add(&name.ident, false),
            syn::UseTree::Path(path) => self.add(&path.ident, false),
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.imported(tree);
                }
            }
            syn::UseTree::Glob(_) => {}
        }
    }
}

impl<'ast> Visit<'ast> for Collector {
    fn visit_item(&mut self, item: &'ast Item) {
        if !graph::test_only(graph::item_attrs(item)) && !matches!(item, Item::Mod(_)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if !graph::test_only(graph::impl_item_attrs(item)) {
            visit::visit_impl_item(self, item);
        }
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        if !graph::test_only(graph::trait_item_attrs(item)) {
            visit::visit_trait_item(self, item);
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let mut segments = path.segments.iter();
        if segments.next().is_some_and(|first| first.ident == "gtk") {
            if let Some(name) = segments.next() {
                let made = segments.next().is_some();
                self.add(&name.ident, made);
            }
        }
        visit::visit_path(self, path);
    }

    fn visit_use_path(&mut self, path: &'ast syn::UsePath) {
        if path.ident == "gtk" {
            self.imported(&path.tree);
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(mac.tokens.clone());
    }
}
