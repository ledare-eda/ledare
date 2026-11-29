// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules that a KLayout DRC deck checked, of its report, `drc.lyrdb` in
//! DRC's action's files, as klayout_report.py's
//! `read_klayout_categories` reads them with `xml.etree.ElementTree`: every
//! category's path, "a.b" of a category within another, each once, in code
//! points' order, which DRC's verdict reads as the rules that a deck
//! checked (`answers_reading::drc_problems`'s `checked`).
//!
//! A category is a `category` child of the root's first `categories`
//! child, or of a category's, named by its first `name` child's text, as
//! ElementTree's `findtext` gives it: the character data before that
//! element's first child element, comments and processing instructions
//! left out, "" where there is none. Of XML that the Python read, only
//! UTF-8 is read here, the declaration's encoding UTF-8 or none: another is
//! refused, not read otherwise. So is a document type: this parser reads
//! one's default attributes and its entities' line ends otherwise than
//! ElementTree's does (a default `xmlns` names no namespace here, and an
//! entity's `&#13;` is a line feed), and no report of KLayout's has one.

use std::collections::BTreeSet;
use std::path::Path;

use roxmltree::{Document, Node, ParsingOptions};

#[cfg(test)]
#[path = "klayout_report_tests.rs"]
mod tests;

/// Every category's path of the report at `path` (`read_klayout_categories`),
/// or why it can't be read.
pub fn read_categories(path: &Path) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| format!("{}: KLayout's report isn't UTF-8: {error}", path.display()))?;
    categories(text).map_err(|why| format!("{}: {why}", path.display()))
}

/// Every category's path of a report's text, sorted, each once.
pub fn categories(text: &str) -> Result<Vec<String>, String> {
    // One byte order mark is skipped, as the Python's parser skips it; a
    // second isn't XML to that parser, and this one would skip it too.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.starts_with('\u{feff}') {
        return Err("it has a second byte order mark".to_string());
    }
    if let Some(encoding) = declared_encoding(text)
        && !matches!(encoding.to_ascii_lowercase().as_str(), "utf-8" | "utf8")
    {
        return Err(format!(
            "its encoding is {encoding}, and only UTF-8 is read"
        ));
    }
    let options = ParsingOptions {
        allow_dtd: false,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::DtdDetected => "it has a document type, which isn't read".to_string(),
        other => other.to_string(),
    })?;
    let mut found = BTreeSet::new();
    if let Some(top) = child(document.root_element(), "categories") {
        walk(top, "", &mut found);
    }
    Ok(found.into_iter().collect())
}

/// Each category of `categories` and of those within it, by its path after
/// `path`.
fn walk(categories: Node<'_, '_>, path: &str, found: &mut BTreeSet<String>) {
    for category in children(categories, "category") {
        let name = format!(
            "{path}{}",
            child(category, "name").map(text).unwrap_or_default()
        );
        if let Some(within) = child(category, "categories") {
            walk(within, &format!("{name}."), found);
        }
        found.insert(name);
    }
}

/// The element children of `node` named `name`, of no namespace, as
/// ElementTree's `findall(name)` finds them.
fn children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'a str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(move |n| {
        n.is_element() && n.tag_name().name() == name && n.tag_name().namespace().is_none()
    })
}

/// The first of them, as ElementTree's `find(name)` finds it.
fn child<'a, 'input>(node: Node<'a, 'input>, name: &'a str) -> Option<Node<'a, 'input>> {
    children(node, name).next()
}

/// An element's text, as ElementTree's `text` holds it: the character data
/// before its first child element, comments and processing instructions,
/// which its parser leaves out, joining what they part.
fn text(node: Node<'_, '_>) -> String {
    let mut found = String::new();
    for part in node.children() {
        if part.is_element() {
            break;
        }
        if part.is_text() {
            found.push_str(part.text().unwrap_or_default());
        }
    }
    found
}

/// The encoding that `text`'s XML declaration states, where it has one.
fn declared_encoding(text: &str) -> Option<&str> {
    let declaration = text.strip_prefix("<?xml")?;
    let declaration = &declaration[..declaration.find("?>")?];
    let at = declaration.find("encoding")?;
    let rest = declaration[at + "encoding".len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let value = &rest[1..];
    Some(&value[..value.find(quote)?])
}
