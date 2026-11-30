// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which functions block: a call graph over the functions of the workspace, seeded with the
//! primitives that wait for something.
//!
//! **Nodes** are the functions with a body: free functions, associated functions and methods
//! (named after the type, `core::session::lock::Lock::wait`), and the default methods of traits;
//! and the initializers of the `static`s and `thread_local!`s of a module, named after the static
//! (`gui::widgets::apps::DIRS`), but a `const { … }` one: what runs on the static's first use.
//! Functions and statics nested in a body and the items the module graph leaves out
//! (`#[cfg(test)]`, `test-support`) are none.
//!
//! **Primitives** ([`Primitive`]):
//! - `std::thread::sleep`;
//! - `std::fs::read_dir`, and every method call `.read_dir()` (`Path::read_dir`);
//! - `block_on` of an executor (`async_io::block_on`, `futures_lite::future::block_on`, …);
//! - synchronous `std::process`: a method call `.status()`, `.output()`, `.wait()` or
//!   `.wait_with_output()` in a function that names `std::process::Command` or
//!   `std::process::Child` (also imported). Methods can't be resolved without types, so this is a
//!   heuristic: a function that only gets a `Command` from another one and runs it is missed, and
//!   one that names a `std::process::Command` and calls `.output()` on something else counts;
//! - `core::session::lock::Lock::wait`, which waits for another process to give up a lock;
//! - `core::sway_config::files::Disk`, named anywhere in a signature or body (also through a
//!   re-export): the real file system behind the `Files` trait, which lists directories and reads
//!   files through methods the analysis can't follow. A function that hands it to the parser or
//!   a reader blocks.
//!
//! Whole-file reads and writes with `std::fs` are no primitives: they are mostly short and local.
//! The functions given to [`Analysis::build_with`] as reading (a read of the user's files that may
//! be large or on a slow file system, such as their sway config) block like a primitive
//! ([`Primitive::Read`]). The functions given as exempt (fast, bounded scans) never block.
//!
//! **Calls** are paths that name a function node: `a::b::f(..)`, `Type::f(..)`, `Self::f(..)`,
//! `f(..)` after `use a::b::f`, and such a path passed as a value (`.map(Self::read)`), and a method
//! called on `self` (`self.f()`, as `Self::f`). A use of a static calls its initializer: its path,
//! or its name alone when written in upper case (`APPS.with(..)`), which a local never is. Other
//! method calls (`x.f()`, `self.field.f()`) are not followed: without types their receiver is
//! unknown. Calls inside macro bodies that parse as expressions (`format!`, `glib::clone!`) count.
//!
//! A function **blocks** when its body uses a primitive or calls a function that blocks. What runs
//! in the closure (or the function) given to `gio::spawn_blocking`, `blocking::unblock` or
//! `std::thread::spawn` runs on another thread and doesn't count; closures given to anything else
//! run as part of the body.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ImplItem, Item, TraitItem};

use crate::graph::{self, Graph, Named};

/// Something that waits, the start of every chain of blocking calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Primitive {
    /// `std::thread::sleep`.
    Sleep,
    /// `std::fs::read_dir` or `Path::read_dir`.
    ReadDir,
    /// `block_on` of an executor.
    BlockOn,
    /// `status`, `output`, `wait` or `wait_with_output` of `std::process`.
    Process,
    /// `core::session::lock::Lock::wait`.
    LockWait,
    /// A use of `core::sway_config::files::Disk`.
    Disk,
    /// A function given to [`Analysis::build_with`] as reading: it reads a file of the user's
    /// that may be large or on a slow file system.
    Read,
}

impl Primitive {
    /// How a violation names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sleep => "std::thread::sleep",
            Self::ReadDir => "read_dir",
            Self::BlockOn => "block_on",
            Self::Process => "std::process (synchronous)",
            Self::LockWait => "core::session::lock::Lock::wait",
            Self::Disk => "core::sway_config::files::Disk",
            Self::Read => "a read of the user's files",
        }
    }
}

/// The functions that are primitives themselves, by their node's name.
const PRIMITIVE_FUNCTIONS: &[(&str, Primitive)] =
    &[("core::session::lock::Lock::wait", Primitive::LockWait)];

/// The real file system behind the sway config parser's `Files`: its module and its name.
const DISK: (&str, &str) = ("core::sway_config::files", "Disk");

/// The crates whose `block_on` runs a future to its end on the calling thread.
const EXECUTORS: &[&str] = &[
    "async_io",
    "futures_lite",
    "futures",
    "futures_executor",
    "pollster",
    "glib",
    "gio",
    "gtk",
    "blocking",
];

/// What a use in a body targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A primitive.
    Primitive(Primitive),
    /// A function: its module and path inside it, the key of [`Analysis::by_key`].
    Function(usize, Vec<String>),
}

/// One use of a primitive or a function in a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// What it uses.
    pub target: Target,
    /// Its line.
    pub line: usize,
    /// Whether it is inside what is given to `spawn_blocking`, `unblock` or `thread::spawn`.
    pub off_thread: bool,
}

/// What a function node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A free function, an associated function or method of a type, or a default method of a
    /// trait.
    Function,
    /// A method that implements a trait method (`impl Trait for Type`).
    TraitImpl,
    /// The initializer of a `static` or a `thread_local!`, named after the static: what runs on
    /// its first use.
    Static,
}

/// A function node.
#[derive(Debug, Clone)]
pub struct Function {
    /// Its module, an index into the graph's modules.
    pub module: usize,
    /// The module that defines its type or itself, and its path there, e.g. `["Lock", "wait"]`.
    pub key: (usize, Vec<String>),
    /// Its full name, e.g. `core::session::lock::Lock::wait`.
    pub name: String,
    /// The file and line of its signature.
    pub location: String,
    /// Whether it is an `async fn`.
    pub is_async: bool,
    /// What it is: a function, a method of a trait impl, or the initializer of a static.
    pub origin: Origin,
    /// Whether its doc comment has a `# Blocking` section.
    pub documented: bool,
    /// The primitives and functions its body uses.
    pub uses: Vec<Use>,
    /// The items its signature names in its inputs and its output (not `self`), each by the
    /// module that defines it and its name there, e.g. `(ipc, "Client")`: what a caller hands it
    /// or gets back.
    pub signature: Vec<(usize, String)>,
}

/// The call graph and which of its functions block.
pub struct Analysis {
    /// The function nodes.
    pub functions: Vec<Function>,
    /// The nodes per key; several for one key when the same name is defined twice (trait impls).
    pub by_key: BTreeMap<(usize, Vec<String>), Vec<usize>>,
    /// Per node, why it blocks: the index of the use in its `uses` that does; `None` when it doesn't.
    pub blocking: Vec<Option<usize>>,
    /// Per node, its uses by other nodes: the using node and the index into its `uses`.
    pub callers: Vec<Vec<(usize, usize)>>,
}

impl Analysis {
    /// Builds the call graph of every module of the graph and finds the functions that block.
    /// The functions named in `exempt` (full names, e.g. `core::state::history::list`) never
    /// block: what they wait for is short and bounded.
    pub fn build(graph: &Graph, exempt: &[&str]) -> Self {
        Self::build_with(graph, exempt, &[])
    }

    /// [`Analysis::build`], with the functions named in `reads` (full names) blocking like a
    /// primitive: they read a file of the user's ([`Primitive::Read`]).
    pub fn build_with(graph: &Graph, exempt: &[&str], reads: &[&str]) -> Self {
        let mut functions = Vec::new();
        for (index, module) in graph.modules().iter().enumerate() {
            collect(graph, index, module.items(), &mut functions);
        }
        let mut by_key: BTreeMap<(usize, Vec<String>), Vec<usize>> = BTreeMap::new();
        for (index, function) in functions.iter().enumerate() {
            by_key.entry(function.key.clone()).or_default().push(index);
        }
        // Drop the uses that name no node: a type's constructor, a variant, a constant.
        for function in &mut functions {
            function.uses.retain(|used| match &used.target {
                Target::Primitive(_) => true,
                Target::Function(module, path) => by_key.contains_key(&(*module, path.clone())),
            });
        }
        let mut callers = vec![Vec::new(); functions.len()];
        for (caller, function) in functions.iter().enumerate() {
            for (index, used) in function.uses.iter().enumerate() {
                if let Target::Function(module, path) = &used.target {
                    for &callee in by_key.get(&(*module, path.clone())).into_iter().flatten() {
                        callers[callee].push((caller, index));
                    }
                }
            }
        }
        let mut analysis = Self {
            blocking: vec![None; functions.len()],
            functions,
            by_key,
            callers,
        };
        analysis.propagate(exempt, reads);
        analysis
    }

    fn propagate(&mut self, exempt: &[&str], reads: &[&str]) {
        let exempt: Vec<bool> = self
            .functions
            .iter()
            .map(|function| exempt.contains(&function.name.as_str()))
            .collect();
        for (index, function) in self.functions.iter().enumerate() {
            if PRIMITIVE_FUNCTIONS
                .iter()
                .any(|(name, _)| *name == function.name)
                || reads.contains(&function.name.as_str())
            {
                // Its own uses explain it, if it has one; else it is the primitive.
                self.blocking[index] = Some(usize::MAX);
            }
        }
        loop {
            let mut changed = false;
            for (index, &exempt) in exempt.iter().enumerate() {
                if self.blocking[index].is_some() || exempt {
                    continue;
                }
                let found = self.functions[index]
                    .uses
                    .iter()
                    .position(|used| !used.off_thread && self.target_blocks(&used.target));
                if found.is_some() {
                    self.blocking[index] = found;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Whether a target is a primitive or a function that blocks.
    pub fn target_blocks(&self, target: &Target) -> bool {
        match target {
            Target::Primitive(_) => true,
            Target::Function(module, path) => self
                .by_key
                .get(&(*module, path.clone()))
                .is_some_and(|nodes| nodes.iter().any(|&node| self.blocking[node].is_some())),
        }
    }

    /// Whether a node blocks.
    pub fn blocks(&self, node: usize) -> bool {
        self.blocking[node].is_some()
    }

    /// How a target is named in a violation: the primitive, or the function's name.
    pub fn target_name(&self, graph: &Graph, target: &Target) -> String {
        match target {
            Target::Primitive(primitive) => primitive.name().to_owned(),
            Target::Function(module, path) => {
                format!("{}::{}", graph.modules()[*module].name, path.join("::"))
            }
        }
    }

    /// Why a target blocks, as the chain down to a primitive: `a → b → std::thread::sleep`.
    pub fn chain(&self, graph: &Graph, target: &Target) -> String {
        let mut parts = vec![self.target_name(graph, target)];
        let mut seen = BTreeSet::new();
        let mut current = target.clone();
        while let Target::Function(module, path) = &current {
            let Some(node) = self
                .by_key
                .get(&(*module, path.clone()))
                .and_then(|nodes| nodes.iter().copied().find(|&node| self.blocks(node)))
            else {
                break;
            };
            if !seen.insert(node) {
                break;
            }
            let Some(next) = self.blocking[node]
                .and_then(|index| self.functions[node].uses.get(index))
                .map(|used| used.target.clone())
            else {
                let primitive = PRIMITIVE_FUNCTIONS
                    .iter()
                    .find(|(name, _)| *name == self.functions[node].name)
                    .map_or(Primitive::Read, |(_, primitive)| *primitive);
                parts.push(primitive.name().to_owned());
                break;
            };
            parts.push(self.target_name(graph, &next));
            current = next;
        }
        parts.dedup();
        parts.join(" → ")
    }
}

/// Whether doc attributes have a `# Blocking` heading.
fn documented(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let syn::Meta::NameValue(pair) = &attr.meta else {
            return false;
        };
        let Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
        }) = &pair.value
        else {
            return false;
        };
        attr.path().is_ident("doc") && text.value().lines().any(|line| line.trim() == "# Blocking")
    })
}

fn path_segments(path: &syn::Path) -> Vec<String> {
    let mut segments = Vec::new();
    if path.leading_colon.is_some() {
        segments.push("::".to_owned());
    }
    segments.extend(
        path.segments
            .iter()
            .map(|segment| segment.ident.to_string()),
    );
    segments
}

/// The functions of one module's items.
fn collect(graph: &Graph, module: usize, items: &[Item], out: &mut Vec<Function>) {
    for item in items {
        if graph::test_only(graph::item_attrs(item)) {
            continue;
        }
        match item {
            Item::Fn(function) => out.push(node(
                graph,
                module,
                None,
                &function.sig,
                &function.block,
                &function.attrs,
                Origin::Function,
            )),
            Item::Static(item) => {
                out.extend(initializer(
                    graph,
                    module,
                    &item.ident,
                    &item.attrs,
                    &item.expr,
                ));
            }
            Item::Macro(item) => {
                for local in graph::thread_locals(&item.mac) {
                    if !graph::test_only(&local.attrs) {
                        out.extend(initializer(
                            graph,
                            module,
                            &local.ident,
                            &local.attrs,
                            &local.init,
                        ));
                    }
                }
            }
            Item::Impl(implementation) => {
                let Some(owner) = self_type(graph, module, &implementation.self_ty) else {
                    continue;
                };
                let origin = if implementation.trait_.is_some() {
                    Origin::TraitImpl
                } else {
                    Origin::Function
                };
                for item in &implementation.items {
                    if let ImplItem::Fn(function) = item {
                        if !graph::test_only(&function.attrs) {
                            out.push(node(
                                graph,
                                module,
                                Some(&owner),
                                &function.sig,
                                &function.block,
                                &function.attrs,
                                origin,
                            ));
                        }
                    }
                }
            }
            Item::Trait(definition) => {
                let owner = (module, vec![definition.ident.to_string()]);
                for item in &definition.items {
                    if let TraitItem::Fn(function) = item {
                        if let (Some(block), false) =
                            (&function.default, graph::test_only(&function.attrs))
                        {
                            out.push(node(
                                graph,
                                module,
                                Some(&owner),
                                &function.sig,
                                block,
                                &function.attrs,
                                Origin::Function,
                            ));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// The node of a function of `module` with a body: a free one, or one of the type or trait
/// `owner` (its module and path).
fn node(
    graph: &Graph,
    module: usize,
    owner: Option<&(usize, Vec<String>)>,
    signature: &syn::Signature,
    block: &syn::Block,
    attrs: &[Attribute],
    origin: Origin,
) -> Function {
    let (defining, mut path) = owner.cloned().unwrap_or((module, Vec::new()));
    path.push(signature.ident.to_string());
    let key = (defining, path);
    Function {
        module,
        name: format!("{}::{}", graph.modules()[key.0].name, key.1.join("::")),
        key,
        location: format!(
            "{}:{}",
            graph.modules()[module].file,
            graph::line(signature.ident.span())
        ),
        is_async: signature.asyncness.is_some(),
        origin,
        documented: documented(attrs),
        uses: body_uses(graph, module, owner, |body| {
            body.visit_signature(signature);
            body.visit_block(block);
        }),
        signature: signature_items(graph, module, signature),
    }
}

/// The items `signature` names in its inputs and output, resolved in `module`; `self` and the
/// paths that leave the workspace are left out.
fn signature_items(
    graph: &Graph,
    module: usize,
    signature: &syn::Signature,
) -> Vec<(usize, String)> {
    let mut types = SignatureTypes {
        graph,
        module,
        named: BTreeSet::new(),
    };
    for input in &signature.inputs {
        if let syn::FnArg::Typed(typed) = input {
            types.visit_type(&typed.ty);
        }
    }
    types.visit_return_type(&signature.output);
    types.named.into_iter().collect()
}

/// Collects the items the types of a signature name.
struct SignatureTypes<'g> {
    graph: &'g Graph,
    module: usize,
    named: BTreeSet<(usize, String)>,
}

impl<'ast> Visit<'ast> for SignatureTypes<'_> {
    fn visit_type_path(&mut self, path: &'ast syn::TypePath) {
        if path.qself.is_none() {
            let segments = path_segments(&path.path);
            if let Some(Named::Item(module, item)) =
                self.graph.resolve_named(self.module, &segments)
            {
                if let Some(name) = item.first() {
                    self.named.insert((module, name.clone()));
                }
            }
        }
        visit::visit_type_path(self, path);
    }
}

/// The node of the initializer `init` of the static `ident` of `module`: what runs on its first
/// use. `None` for a `const { … }` initializer, which runs at compile time.
fn initializer(
    graph: &Graph,
    module: usize,
    ident: &syn::Ident,
    attrs: &[Attribute],
    init: &Expr,
) -> Option<Function> {
    if matches!(init, Expr::Const(_)) {
        return None;
    }
    let key = (module, vec![ident.to_string()]);
    Some(Function {
        module,
        name: format!("{}::{ident}", graph.modules()[module].name),
        key,
        location: format!(
            "{}:{}",
            graph.modules()[module].file,
            graph::line(ident.span())
        ),
        is_async: false,
        origin: Origin::Static,
        documented: documented(attrs),
        uses: body_uses(graph, module, None, |body| body.visit_expr(init)),
        signature: Vec::new(),
    })
}

/// The module and path that define the type of an `impl`.
fn self_type(graph: &Graph, module: usize, ty: &syn::Type) -> Option<(usize, Vec<String>)> {
    let syn::Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segments = path_segments(&path.path);
    match graph.resolve_named(module, &segments) {
        Some(Named::Item(owner, path)) => Some((owner, path)),
        _ => Some((module, vec![segments.last()?.clone()])),
    }
}

/// The uses of a body, which `fill` visits.
fn body_uses<'g>(
    graph: &'g Graph,
    module: usize,
    owner: Option<&'g (usize, Vec<String>)>,
    fill: impl FnOnce(&mut Body<'g>),
) -> Vec<Use> {
    let mut body = Body {
        graph,
        module,
        owner,
        off_thread: false,
        uses: Vec::new(),
        names_process: false,
        process_calls: Vec::new(),
    };
    fill(&mut body);
    let mut uses = body.uses;
    if body.names_process {
        uses.extend(
            body.process_calls
                .into_iter()
                .map(|(line, off_thread)| Use {
                    target: Target::Primitive(Primitive::Process),
                    line,
                    off_thread,
                }),
        );
    }
    uses.sort_by_key(|used| used.line);
    uses
}

/// Collects the uses of one body.
struct Body<'g> {
    graph: &'g Graph,
    module: usize,
    owner: Option<&'g (usize, Vec<String>)>,
    off_thread: bool,
    uses: Vec<Use>,
    names_process: bool,
    process_calls: Vec<(usize, bool)>,
}

impl Body<'_> {
    fn push(&mut self, target: Target, span: Span) {
        self.uses.push(Use {
            target,
            line: graph::line(span),
            off_thread: self.off_thread,
        });
    }

    /// A path in an expression: a primitive, a function, or nothing to record.
    fn expr_path(&mut self, path: &syn::Path) {
        let segments = path_segments(path);
        let span = path
            .segments
            .first()
            .map_or_else(Span::call_site, |segment| segment.ident.span());
        let expanded = self.graph.expand(self.module, &segments);
        if let Some(primitive) = primitive(&expanded) {
            self.push(Target::Primitive(primitive), span);
            return;
        }
        let named = if segments.first().is_some_and(|first| first == "Self") {
            self.owner.map(|(owner, path)| {
                let mut path = path.clone();
                path.extend(segments.iter().skip(1).cloned());
                Named::Item(*owner, path)
            })
        } else {
            self.graph.resolve_named(self.module, &segments)
        };
        if let Some(Named::Item(module, path)) = named {
            self.push(Target::Function(module, path), span);
        }
    }

    /// Whether a path names the real file system of the sway config parser, or an item of it
    /// (`Disk`, `sway_config::Disk`, `Disk::default`).
    fn names_disk(&self, path: &syn::Path) -> bool {
        let (module, item) = DISK;
        matches!(
            self.graph.resolve_named(self.module, &path_segments(path)),
            Some(Named::Item(found, path))
                if self.graph.modules()[found].name == module
                    && path.first().is_some_and(|first| first == item)
        )
    }

    /// Whether a called path runs what it is given on another thread.
    fn spawns(&self, path: &syn::Path) -> bool {
        let expanded = self.graph.expand(self.module, &path_segments(path));
        let tail: Vec<&str> = expanded.iter().map(String::as_str).collect();
        tail.ends_with(&["gio", "spawn_blocking"])
            || tail == ["blocking", "unblock"]
            || tail == ["std", "thread", "spawn"]
            || tail == ["thread", "spawn"]
    }

    fn macro_body(&mut self, mac: &syn::Macro) {
        if let Ok(exprs) = mac.parse_body_with(Punctuated::<Expr, syn::Token![,]>::parse_terminated)
        {
            for expr in &exprs {
                self.visit_expr(expr);
            }
        } else if let Ok(statements) = mac.parse_body_with(syn::Block::parse_within) {
            for statement in &statements {
                self.visit_stmt(statement);
            }
        }
    }
}

/// The primitive a path outside the workspace names, if any.
fn primitive(path: &[String]) -> Option<Primitive> {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    match path.as_slice() {
        ["std", "thread", "sleep"] => Some(Primitive::Sleep),
        ["std", "fs", "read_dir"] => Some(Primitive::ReadDir),
        [first, .., "block_on"] if EXECUTORS.contains(first) => Some(Primitive::BlockOn),
        _ => None,
    }
}

/// Whether a name is written in upper case, as statics and constants are (`APPS`, `MAX_2`).
fn is_upper_case(ident: &syn::Ident) -> bool {
    let name = ident.to_string();
    name.chars().any(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn names_process(path: &[String]) -> bool {
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    matches!(path.as_slice(), ["std", "process", "Command" | "Child", ..])
}

impl<'ast> Visit<'ast> for Body<'_> {
    // A nested function, impl or module is no part of the body.
    fn visit_item(&mut self, _: &'ast Item) {}

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        let spawns = matches!(&*call.func, Expr::Path(path) if self.spawns(&path.path));
        match &*call.func {
            Expr::Path(path) if path.qself.is_none() && path.path.segments.len() == 1 => {
                self.expr_path(&path.path);
            }
            func => self.visit_expr(func),
        }
        let outer = self.off_thread;
        if spawns {
            self.off_thread = true;
        }
        for arg in &call.args {
            self.visit_expr(arg);
        }
        self.off_thread = outer;
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        // A single name is a function only when called: `x` alone is mostly a local variable,
        // which may share the name of a function. A name in upper case (`APPS`) is a static or a
        // constant, never a local: its use runs the static's initializer.
        if path.qself.is_none()
            && (path.path.segments.len() > 1
                || path.path.leading_colon.is_some()
                || path.path.get_ident().is_some_and(is_upper_case))
        {
            self.expr_path(&path.path);
        }
        visit::visit_expr_path(self, path);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        let line = graph::line(call.method.span());
        match method.as_str() {
            "read_dir" => self.push(Target::Primitive(Primitive::ReadDir), call.method.span()),
            "status" | "output" | "wait" | "wait_with_output" => {
                self.process_calls.push((line, self.off_thread));
            }
            _ => {}
        }
        // `self.f()` calls `Self::f`; on any other receiver the type is unknown.
        if let (Expr::Path(receiver), Some((owner, path))) = (&*call.receiver, self.owner) {
            if receiver.qself.is_none() && receiver.path.is_ident("self") {
                let mut path = path.clone();
                path.push(method);
                self.push(Target::Function(*owner, path), call.method.span());
            }
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        if self.names_disk(path) {
            let span = path
                .segments
                .first()
                .map_or_else(Span::call_site, |segment| segment.ident.span());
            self.push(Target::Primitive(Primitive::Disk), span);
        }
        if names_process(&self.graph.expand(self.module, &path_segments(path))) {
            self.names_process = true;
        }
        visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        self.macro_body(mac);
        visit::visit_macro(self, mac);
    }
}
