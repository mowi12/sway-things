// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What only one module of the app may do, because it does it right for all of them (R13): each
//! [`Door`] names the calls and the modules that may make them. In code and in macro bodies; the
//! items the module graph leaves out (`#[cfg(test)]`, `test-support`, `tests.rs`) are left out
//! here too.

use std::collections::BTreeSet;

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{Expr, ImplItem, Item, Lit, TraitItem};

use crate::graph::{self, Graph};
use crate::rules::{DOORS, Violation};

/// Something only the modules `through` may do.
#[derive(Debug, Clone, Copy)]
pub struct Door {
    /// The calls, by their last two names (`Connection::session`), as a method (`.call_method`),
    /// or with the program they start (`Command::new("setsid")`).
    pub calls: &'static [&'static str],
    /// The modules that may, with everything in them.
    pub through: &'static [&'static str],
    /// What to do instead, and why.
    pub instead: &'static str,
}

/// The doors of the app.
pub const ALL: &[Door] = &[
    Door {
        calls: &[".is_mapped"],
        through: &[
            "ui",
            "gui::widgets::live",
            // Whether something is laid out or shows on the page, not whether the user sees it.
            "gui::widgets::bar::lanes::drag",
            "gui::widgets::bluetooth::search",
            "gui::widgets::network",
            "gui::widgets::page_view",
            "gui::widgets::setting_row::indicators",
            "gui::widgets::wallpaper::trouble",
            "gui::widgets::welcome",
        ],
        instead: "Take `live::on_screen` or `live::follow_screen`. A window on a hidden workspace \
              stays mapped, so what runs while the page is seen would go on",
    },
    Door {
        calls: &["Command::new(\"setsid\")"],
        through: &["core::session::detached"],
        instead: "Take `core::session::detached`, which looks whether the program runs and says why \
              not. `setsid -f` says that all went well even if there is no such program",
    },
    Door {
        calls: &[
            "Command::new(\"sh\")",
            "Command::new(\"bash\")",
            "Command::new(\"/bin/sh\")",
        ],
        through: &[],
        instead: "Give the program its arguments one by one. A shell would read what is in them",
    },
    Door {
        calls: &[
            "File::create",
            "File::create_new",
            "File::options",
            "OpenOptions::new",
            "fs::copy",
            "fs::rename",
            "fs::write",
        ],
        through: &[
            "core::atomic",
            // Files of the session in `$XDG_RUNTIME_DIR`: notes, locks and logs, gone at logout.
            "core::bar::process",
            "core::bar::takeover",
            "core::capture::record",
            "core::outputs::declared",
            "core::outputs::names",
            "core::outputs::new_display",
            "core::power::idle::locking",
            "core::power::lock_screen::background",
            "core::session::detached",
            "core::session::lock",
            "core::session::note",
            // Devices.
            "core::bluetooth::rfkill",
            "core::brightness::ddc",
            // New files only, which never replace one, and files made whole before they are renamed.
            "core::capture::name",
            "core::notifications::files",
            "core::outputs::kanshi",
            "core::state::history",
            "core::wallpaper::cycle",
            "core::wallpaper::photos::download",
            "gui::widgets::shortcuts::sheet",
        ],
        instead: "Take `core::atomic`, or `core::shared` for a file others change too: a file \
                  written in place is half there after a crash, and a link of the user's is lost",
    },
    Door {
        calls: &[
            ".call_method",
            ".call_noreply",
            ".call_with_flags",
            "Builder::address",
            "Builder::session",
            "Builder::system",
            "Connection::session",
            "Connection::system",
            "DBusProxy::new",
            "MessageStream::for_match_rule",
            "Proxy::new",
        ],
        through: &["core::dbus"],
        instead: "Take `core::dbus`: `call` for everything a service answers on its own, `call_patient` \
              or `call_asking` for what may wait for the user, `signals` to follow it. zbus waits \
              for an answer without a limit",
    },
];

/// The calls of `doors` made elsewhere, once per module and call.
pub fn bypassed(graph: &Graph, doors: &[Door]) -> Vec<Violation> {
    let modules = graph.modules();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for (index, call, line) in made(graph) {
        let module = &modules[index];
        let Some(door) = doors
            .iter()
            .find(|door| door.calls.contains(&call.as_str()))
        else {
            continue;
        };
        let inside = door.through.iter().any(|through| {
            module
                .name
                .strip_prefix(through)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
        });
        if inside || !seen.insert((index, call.clone())) {
            continue;
        }
        found.push(Violation {
            rule: DOORS,
            from: module.name.clone(),
            location: format!("{}:{line}", module.file),
            message: format!("{} uses `{call}`. {}", module.name, door.instead),
            to: call,
        });
    }
    found
}

/// Every call of the modules, as a [`Door`] names it, with the index of its module and its line.
fn made(graph: &Graph) -> Vec<(usize, String, usize)> {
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
    found: Vec<(usize, String, usize)>,
}

impl Collector {
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            if let TokenTree::Group(group) = token {
                self.tokens(group.stream());
            }
            let TokenTree::Ident(name) = token else {
                continue;
            };
            let punct = |back: usize| match index.checked_sub(back).and_then(|i| tokens.get(i)) {
                Some(TokenTree::Punct(punct)) => Some(punct.as_char()),
                _ => None,
            };
            let args = match tokens.get(index + 1) {
                Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => {
                    Some(group.stream())
                }
                _ => None,
            };
            let before = index.checked_sub(3).and_then(|i| tokens.get(i));
            let call = if punct(1) == Some('.') {
                format!(".{name}")
            } else if let (Some(':'), Some(':'), Some(TokenTree::Ident(of))) =
                (punct(1), punct(2), before)
            {
                format!("{of}::{name}")
            } else {
                continue;
            };
            let line = graph::line(name.span());
            if let Some(TokenTree::Literal(first)) = args.and_then(|args| args.into_iter().next()) {
                self.found
                    .push((self.module, format!("{call}({first})"), line));
            }
            self.found.push((self.module, call, line));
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

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let line = graph::line(call.method.span());
        self.found
            .push((self.module, format!(".{}", call.method), line));
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let (Expr::Path(path), Some(Expr::Lit(first))) = (&*call.func, call.args.first())
            && let Lit::Str(text) = &first.lit
            && let Some((name, line)) = last_two(&path.path)
        {
            self.found
                .push((self.module, format!("{name}({:?})", text.value()), line));
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        if let Some((name, line)) = last_two(&path.path) {
            self.found.push((self.module, name, line));
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.tokens(mac.tokens.clone());
    }
}

/// The last two names of `path` (`Connection::session`), and its line.
fn last_two(path: &syn::Path) -> Option<(String, usize)> {
    let mut names = path.segments.iter().rev().map(|segment| &segment.ident);
    let (last, of) = (names.next()?, names.next()?);
    Some((format!("{of}::{last}"), graph::line(last.span())))
}
