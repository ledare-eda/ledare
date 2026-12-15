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
//! `build_decode.rs` is the one file that names `DecodeOptions`. Neither the
//! code that only a test compiles (what `#[cfg(test)]` or `#[test]` marks,
//! inner attributes included) nor a file of tests, or one that only tests use
//! (a name or a directory of `test`, `tests`, `testing`, or one that ends
//! `_test`, `_tests`, `_testing`: `a_tests.rs`, `testing.rs`,
//! `reading_tests/files.rs`), is read: the rule is the programs' (the
//! decision).

use std::fmt;
use std::path::Path;

use ra_ap_syntax::ast::{self, AstNode, HasAttrs};
use ra_ap_syntax::{Edition, SourceFile, SyntaxKind, SyntaxNode, SyntaxToken, T, WalkEvent};

/// The file that holds the options.
const OPTIONS_FILE: &str = "ledare/build_decode.rs";

/// The names that a file of tests, or a directory of them, has or ends with.
const TEST_NAMES: [&str; 3] = ["test", "tests", "testing"];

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

/// Whether the file holds tests, or what only tests use, alone: its own name
/// (without its extension), or that of a directory that it is in, is `test`,
/// `tests` or `testing`, or ends with `_test`, `_tests` or `_testing`.
pub fn is_test_file(path: &Path) -> bool {
    let stem = path.file_stem();
    let directories = path.parent().into_iter().flat_map(Path::iter);
    directories.chain(stem).any(|part| {
        let part = part.to_string_lossy();
        TEST_NAMES
            .iter()
            .any(|name| part == *name || part.ends_with(&format!("_{name}")))
    })
}

/// Each place in `source`, the file `path`'s, that decodes with buffa's own
/// limits, in the order of the file.
pub fn refusals(path: &Path, source: &str) -> Vec<Refusal> {
    if is_test_file(path) {
        return Vec::new();
    }
    let rules = Rules {
        options_file: path.ends_with(OPTIONS_FILE),
    };
    let file = SourceFile::parse(source, Edition::Edition2024).tree();
    let mut found = Vec::new();
    let mut walk = file.syntax().preorder();
    while let Some(event) = walk.next() {
        let WalkEvent::Enter(node) = event else {
            continue;
        };
        if ast::AnyHasAttrs::cast(node.clone()).is_some_and(|it| test_only(&it)) {
            walk.skip_subtree();
        } else if let Some(path) = ast::Path::cast(node.clone()) {
            found.extend(rules.of_path(&path).map(|fix| refusal(source, &node, fix)));
        } else if node.kind() == SyntaxKind::TOKEN_TREE {
            found.extend(rules.of_token_tree(source, &node));
        }
    }
    found
}

/// Whether only a test compiles `node`: an attribute of its, outer or inner, is
/// `#[test]`, or a `#[cfg(..)]` whose predicate holds only where `test` does.
fn test_only(node: &impl HasAttrs) -> bool {
    node.attrs()
        .filter_map(|attr| attr.meta())
        .any(|meta| match meta {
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
                SyntaxKind::IDENT => qualifier.text(),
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
