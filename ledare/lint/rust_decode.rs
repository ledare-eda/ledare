// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that Ledare's Rust decodes every protobuf input through
//! `//ledare:build_decode_rust`, which the `rust_decode` aspect runs on each
//! Rust target's sources (rust_decode.bzl; decisions/pdks_and_tools.md,
//! "Ledare's Rust decodes every protobuf input ..."). It reads each file with
//! rust-analyzer's parser (`ra_ap_syntax`), so that a comment, a string or a
//! character is a token of its own and never read as code, and refuses what
//! reads a message with buffa's own limits, which refuse a message of more than
//! 32 MiB of elements, and a layout of some 200,000 shapes makes one:
//!
//! - a message type's own `decode_from_slice`, `Type::decode_from_slice(bytes)`
//!   or `<M as Message>::decode_from_slice(bytes)`, which
//!   `build_decode::decode::<Type>(bytes)` replaces, and
//!   `build_decode::options().decode_from_slice::<Type>(bytes)` where a reader
//!   sets an option of its own;
//! - `DecodeOptions::new()` and `DecodeOptions::default()`, which
//!   `build_decode::options()` replaces;
//! - `DescriptorPool::decode(..)` and `DynamicMessage::decode(..)`, which
//!   `decode_with_options(.., &build_decode::options())` replace.
//!
//! A path is read by its last two names, the function's and its qualifier's
//! (a type anchor's type, as `M` of `<M as Message>`), in code and in a macro's
//! arguments alike. `buffa::UnknownFields::decode_from_slice`, a reader of raw
//! wire fields that takes no options, is the one that the rule allows, and
//! `build_decode.rs` is the one file that names `DecodeOptions`. What only a
//! test compiles isn't read, as the rule is the programs' (the decision): of
//! a crate, the files that a build without tests compiles are read, from its
//! root by each out-of-line `mod` that a file declares outside tests, as
//! rustc finds them, and in each, what `#[test]` or a `#[cfg(..)]` that holds
//! only in tests marks is skipped, inner attributes included. A file isn't
//! judged by its name: `block_under_test.rs` is a program, and
//! `reading_tests/` holds a judge that runs on users' blocks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use ra_ap_syntax::ast::{self, AstNode, HasName};
use ra_ap_syntax::{Edition, SourceFile, SyntaxKind, SyntaxNode, SyntaxToken, T, WalkEvent};

/// The file that holds the options.
const OPTIONS_FILE: &str = "ledare/build_decode.rs";

/// A place that decodes with buffa's own limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// Its line, from 1.
    pub line: usize,
    /// The form as the file writes it.
    pub form: String,
    /// Why it is refused, and what replaces it.
    pub fix: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: `{}` {}", self.line, self.form, self.fix)
    }
}

/// An out-of-line module, `mod name;`, that a file declares where a build
/// without tests compiles it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// Its name.
    pub name: String,
    /// Its `#[path = ".."]`, where it has one.
    pub path: Option<String>,
    /// The names of the inline modules, `mod a { .. }`, that it is in,
    /// outermost first.
    pub inline: Vec<String>,
    /// The line of its declaration, from 1.
    pub line: usize,
}

/// What the check reads of one file.
#[derive(Debug, Default)]
pub struct Read {
    /// Each place that decodes with buffa's own limits, in the order of the
    /// file.
    pub refusals: Vec<Refusal>,
    /// Each module that it declares out of line, outside tests.
    pub modules: Vec<Declared>,
}

/// Each place in `source`, the file `path`'s, that decodes with buffa's own
/// limits, in the order of the file.
pub fn refusals(path: &Path, source: &str) -> Vec<Refusal> {
    read(path, source).refusals
}

/// What the check reads of `source`, the file `path`'s.
pub fn read(path: &Path, source: &str) -> Read {
    let rules = Rules {
        options_file: path.ends_with(OPTIONS_FILE),
    };
    let file = SourceFile::parse(source, Edition::Edition2024).tree();
    let mut read = Read::default();
    // The inline modules that the walk is in, each with its node.
    let mut inline: Vec<(SyntaxNode, String)> = Vec::new();
    let mut walk = file.syntax().preorder();
    while let Some(event) = walk.next() {
        let node = match event {
            WalkEvent::Enter(node) => node,
            WalkEvent::Leave(node) => {
                if inline.last().is_some_and(|(it, _)| *it == node) {
                    inline.pop();
                }
                continue;
            }
        };
        if test_only(&node) {
            walk.skip_subtree();
        } else if let Some(module) = ast::Module::cast(node.clone()) {
            let name = module
                .name()
                .map(|it| it.text().to_string())
                .unwrap_or_default();
            if module.item_list().is_some() {
                inline.push((node, name));
            } else {
                read.modules.push(Declared {
                    name,
                    path: path_attribute(&node),
                    inline: inline.iter().map(|(_, name)| name.clone()).collect(),
                    line: line(source, node.text_range().start().into()),
                });
            }
        } else if let Some(path) = ast::Path::cast(node.clone()) {
            let found = rules.of_path(&path).map(|fix| refusal(source, &node, fix));
            read.refusals.extend(found);
        } else if node.kind() == SyntaxKind::TOKEN_TREE {
            read.refusals.extend(rules.of_token_tree(source, &node));
        }
    }
    read
}

/// A crate's source file, as the check is given it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A file of the source tree, which the check reads.
    Read,
    /// A file that the build writes, which a module may be and the check
    /// doesn't read.
    Generated,
}

/// Each place in the crate of `root`, whose files are `sources`, that decodes
/// with buffa's own limits, with its file: the files that a build without
/// tests compiles, from the root by each out-of-line module that it declares
/// outside tests, as rustc finds them. `read_file` reads a file of the source
/// tree.
///
/// # Errors
///
/// A module that none of `sources` is, which the check can't follow, and
/// what `read_file` fails with.
pub fn crate_refusals(
    root: &Path,
    sources: &BTreeMap<PathBuf, Source>,
    mut read_file: impl FnMut(&Path) -> Result<String, String>,
) -> Result<Vec<(PathBuf, Refusal)>, String> {
    let sources: BTreeMap<PathBuf, (&PathBuf, Source)> = sources
        .iter()
        .map(|(path, kind)| (normal(path), (path, *kind)))
        .collect();
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    // Each file to read, as it is given, with the directory of the modules
    // that it declares.
    let root_directory = parent(&normal(root));
    let mut pending = vec![(root.to_path_buf(), root_directory)];
    while let Some((file, directory)) = pending.pop() {
        if !seen.insert(normal(&file)) {
            continue;
        }
        let read = read(&file, &read_file(&file)?);
        found.extend(read.refusals.into_iter().map(|it| (file.clone(), it)));
        let file_directory = parent(&normal(&file));
        for module in read.modules {
            let nested = module
                .inline
                .iter()
                .fold(directory.clone(), |at, it| at.join(it));
            let candidates = match &module.path {
                Some(path) if module.inline.is_empty() => vec![file_directory.join(path)],
                Some(path) => vec![nested.join(path)],
                None => vec![
                    nested.join(format!("{}.rs", module.name)),
                    nested.join(&module.name).join("mod.rs"),
                ],
            };
            let Some((given, kind)) = candidates.iter().find_map(|it| sources.get(&normal(it)))
            else {
                return Err(format!(
                    "{}:{}: the module `{}` is none of the target's sources ({})",
                    file.display(),
                    module.line,
                    module.name,
                    candidates
                        .iter()
                        .map(|it| it.display().to_string())
                        .collect::<Vec<_>>()
                        .join(" or "),
                ));
            };
            if *kind == Source::Generated {
                continue;
            }
            // A file of `#[path]` or a `mod.rs` holds its modules beside
            // it; any other, in the directory of its own name.
            let given_normal = normal(given);
            let child_directory = if module.path.is_some() || given_normal.ends_with("mod.rs") {
                parent(&given_normal)
            } else {
                given_normal.with_extension("")
            };
            pending.push(((*given).clone(), child_directory));
        }
    }
    Ok(found)
}

/// `path` without `.` and with each `..` taken against what precedes it.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The directory that `path` is in.
fn parent(path: &Path) -> PathBuf {
    path.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// The value of `node`'s `#[path = ".."]`, where it has one.
fn path_attribute(node: &SyntaxNode) -> Option<String> {
    attributes(node).find_map(|meta| {
        let ast::Meta::KeyValueMeta(meta) = meta else {
            return None;
        };
        if meta.path()?.syntax().text() != "path" {
            return None;
        }
        let ast::Expr::Literal(literal) = meta.expr()? else {
            return None;
        };
        let ast::LiteralKind::String(text) = literal.kind() else {
            return None;
        };
        text.value().ok().map(|it| it.to_string())
    })
}

/// The attributes of `node`, outer and inner, that it holds directly.
fn attributes(node: &SyntaxNode) -> impl Iterator<Item = ast::Meta> {
    node.children()
        .filter_map(ast::Attr::cast)
        .filter_map(|attr| attr.meta())
}

/// Whether only a test compiles `node`: an attribute of its, outer or inner, is
/// `#[test]`, or a `#[cfg(..)]` whose predicate holds only where `test` does.
/// The attributes are read off the node itself, as every node that can hold
/// one holds it as a child: ra_ap_syntax's `AnyHasAttrs` misses some, such
/// as a macro's call as an expression and a struct's literal.
fn test_only(node: &SyntaxNode) -> bool {
    attributes(node).any(|meta| match meta {
        ast::Meta::PathMeta(meta) => meta
            .path()
            .is_some_and(|path| path.syntax().text() == "test"),
        ast::Meta::CfgMeta(meta) => meta.cfg_predicate().is_some_and(|it| implies_test(&it)),
        _ => false,
    })
}

/// Whether `predicate` holds only where `test` does: `test`, an `all` of which
/// one part does, or an `any` of which every part does.
fn implies_test(predicate: &ast::CfgPredicate) -> bool {
    match predicate {
        ast::CfgPredicate::CfgAtom(atom) => {
            atom.eq_token().is_none() && atom.ident_token().is_some_and(|it| it.text() == "test")
        }
        ast::CfgPredicate::CfgComposite(composite) => {
            let parts: Vec<ast::CfgPredicate> = composite.cfg_predicates().collect();
            match composite.keyword().as_ref().map(SyntaxToken::text) {
                Some("all") => parts.iter().any(implies_test),
                Some("any") => !parts.is_empty() && parts.iter().all(implies_test),
                _ => false,
            }
        }
    }
}

/// The tokens directly under `node` that are code: neither whitespace nor a
/// comment.
fn code(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !token.kind().is_trivia())
}

/// The refusal of the form that `node` spans, with `fix`.
fn refusal(source: &str, node: &SyntaxNode, fix: String) -> Refusal {
    let range = node.text_range();
    Refusal {
        line: line(source, range.start().into()),
        form: node.text().to_string(),
        fix,
    }
}

/// The line, from 1, that the byte `offset` of `source` is on.
fn line(source: &str, offset: usize) -> usize {
    source[..offset].bytes().filter(|&b| b == b'\n').count() + 1
}

/// The rule, as it applies to one file.
struct Rules {
    /// Whether the file is the one that holds the options.
    options_file: bool,
}

impl Rules {
    /// Why the function `name` of `qualifier`, a type's or a trait's last name,
    /// is refused, and what replaces it; `None` where it is allowed.
    fn fix(&self, qualifier: &str, name: &str) -> Option<String> {
        match (qualifier, name) {
            ("UnknownFields", "decode_from_slice") => None,
            (_, "decode_from_slice") => Some(format!(
                "reads with buffa's own limits: `build_decode::decode::<{qualifier}>(bytes)`"
            )),
            ("DecodeOptions", "new" | "default") if !self.options_file => {
                Some("builds buffa's own options: `build_decode::options()`".to_string())
            }
            ("DescriptorPool" | "DynamicMessage", "decode") => Some(format!(
                "reads with buffa's own limits: \
                 `{qualifier}::decode_with_options(.., &build_decode::options())`"
            )),
            _ => None,
        }
    }

    /// Why `path`, the code's, is refused; `None` where it is allowed or has no
    /// qualifier.
    fn of_path(&self, path: &ast::Path) -> Option<String> {
        let name = path.segment()?.name_ref()?;
        let qualifier = last_name(&path.qualifier()?)?;
        self.fix(&qualifier, name.text())
    }

    /// Each refusal among the tokens directly under `tree`, a macro's
    /// arguments or body, which the parser leaves as tokens: a name, then `::`
    /// (one token, or two `:` that touch), then the function's name. A
    /// qualifier that is a type anchor's `>` is read as `T`, a type unnamed.
    fn of_token_tree(&self, source: &str, tree: &SyntaxNode) -> Vec<Refusal> {
        let tokens: Vec<SyntaxToken> = code(tree).collect();
        let mut found = Vec::new();
        for (i, name) in tokens.iter().enumerate() {
            if name.kind() != SyntaxKind::IDENT {
                continue;
            }
            let colons = match tokens[..i] {
                [.., ref first, ref second]
                    if first.kind() == T![:]
                        && second.kind() == T![:]
                        && first.text_range().end() == second.text_range().start() =>
                {
                    2
                }
                [.., ref both] if both.kind() == T![::] => 1,
                _ => continue,
            };
            let Some(qualifier) = i.checked_sub(colons + 1).map(|q| &tokens[q]) else {
                continue;
            };
            let qualifier_name = match qualifier.kind() {
                k if k == SyntaxKind::IDENT || k == T![Self] => qualifier.text(),
                T![>] => "T",
                _ => continue,
            };
            if let Some(fix) = self.fix(qualifier_name, name.text()) {
                let start = qualifier.text_range().start();
                let end = name.text_range().end();
                found.push(Refusal {
                    line: line(source, start.into()),
                    form: source[usize::from(start)..usize::from(end)].to_string(),
                    fix,
                });
            }
        }
        found
    }
}

/// The last name of `path`, a qualifier: its last segment's, or that of the
/// type that anchors it (`M` of `<M as Message>`), else the segment as written
/// (`Self`, `crate`, a type that isn't a path).
fn last_name(path: &ast::Path) -> Option<String> {
    let segment = path.segment()?;
    if let Some(name) = segment.name_ref() {
        return Some(name.text().to_string());
    }
    if let Some(ty) = segment.type_anchor().and_then(|anchor| anchor.ty()) {
        return match ty {
            ast::Type::PathType(ty) => last_name(&ty.path()?),
            other => Some(other.syntax().text().to_string()),
        };
    }
    Some(segment.syntax().text().to_string())
}

#[cfg(test)]
#[path = "rust_decode_tests.rs"]
mod tests;
