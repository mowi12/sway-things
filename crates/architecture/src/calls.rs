// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The method calls of the modules (`label.set_wrap(true)`), with the names in their arguments:
//! in code and in macro bodies (scanned token by token, a `.` with a name and parentheses). The
//! items the module graph leaves out (`#[cfg(test)]`, `test-support`, `tests.rs`) are left out
//! here too.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{ImplItem, Item, Lit, TraitItem};

use crate::graph::{self, Graph};

/// One method call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The module it is written in, an index into [`Graph::modules`].
    pub module: usize,
    /// Its line.
    pub line: usize,
    /// The method's name, e.g. `set_wrap`.
    pub method: String,
    /// The names in its arguments: the last segment of each path and each `true` or `false`, e.g.
    /// `WordChar` for `gtk::pango::WrapMode::WordChar`.
    pub names: Vec<String>,
    /// Whether a number is written in its arguments.
    pub numbers: bool,
}

/// The method calls of every module of the graph, in the order of the modules.
pub fn calls(graph: &Graph) -> Vec<Call> {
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
    found: Vec<Call>,
}

impl Collector {
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            if let TokenTree::Group(group) = token {
                self.tokens(group.stream());
            }
            let (
                Some(TokenTree::Punct(dot)),
                Some(TokenTree::Ident(method)),
                Some(TokenTree::Group(args)),
            ) = (Some(token), tokens.get(index + 1), tokens.get(index + 2))
            else {
                continue;
            };
            if dot.as_char() != '.' || args.delimiter() != Delimiter::Parenthesis {
                continue;
            }
            let mut names = Names::default();
            token_names(args.stream(), &mut names);
            self.found.push(Call {
                module: self.module,
                line: graph::line(method.span()),
                method: method.to_string(),
                names: names.found,
                numbers: names.numbers,
            });
        }
    }
}

/// The names in `stream`, nested groups too.
fn token_names(stream: TokenStream, names: &mut Names) {
    for token in stream {
        match token {
            TokenTree::Group(group) => token_names(group.stream(), names),
            TokenTree::Ident(ident) => names.found.push(ident.to_string()),
            TokenTree::Literal(literal) => {
                names.numbers |= is_number(&syn::Lit::new(literal));
            }
            TokenTree::Punct(_) => {}
        }
    }
}

fn is_number(literal: &Lit) -> bool {
    matches!(literal, Lit::Int(_) | Lit::Float(_))
}

/// The names in the arguments of a call, and whether there is a number.
#[derive(Default)]
struct Names {
    found: Vec<String>,
    numbers: bool,
}

impl<'ast> Visit<'ast> for Names {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        if let Some(last) = path.segments.last() {
            self.found.push(last.ident.to_string());
        }
        visit::visit_path(self, path);
    }

    fn visit_lit(&mut self, lit: &'ast Lit) {
        if let Lit::Bool(value) = lit {
            self.found.push(value.value.to_string());
        }
        self.numbers |= is_number(lit);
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

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let mut names = Names::default();
        for arg in &call.args {
            names.visit_expr(arg);
        }
        self.found.push(Call {
            module: self.module,
            line: graph::line(call.method.span()),
            method: call.method.to_string(),
            names: names.found,
            numbers: names.numbers,
        });
        visit::visit_expr_method_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(mac.tokens.clone());
    }
}
