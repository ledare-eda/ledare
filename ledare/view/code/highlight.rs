// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Syntax highlighting via Arborium, split into balanced per-line HTML
//! fragments, and file-format detection driven by a compiled
//! `ledare.view.code.Formats` table.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use arborium::advanced::{CompiledGrammar, GrammarConfig};
use arborium::{Config, GrammarStore, Highlighter, HtmlFormat};
use buffa::Message;
use formats_rust_proto::ledare::view::code::Formats;

const STARLARK_HIGHLIGHTS_QUERY: &str = include_str!(env!("STARLARK_HIGHLIGHTS_QUERY"));

/// Shared grammar store with Ledare's Starlark highlights query registered over
/// `arborium-starlark`'s default query.
fn grammar_store() -> Arc<GrammarStore> {
    static STORE: OnceLock<Arc<GrammarStore>> = OnceLock::new();
    Arc::clone(STORE.get_or_init(|| {
        let store = GrammarStore::new();
        let grammar = CompiledGrammar::new(GrammarConfig {
            language: arborium::lang_starlark::language().into(),
            highlights_query: STARLARK_HIGHLIGHTS_QUERY,
            injections_query: arborium::lang_starlark::INJECTIONS_QUERY,
            locals_query: arborium::lang_starlark::LOCALS_QUERY,
        })
        .expect("Starlark highlights query must compile");
        store.insert("starlark", Arc::new(grammar));
        Arc::new(store)
    }))
}

/// Resolved file format: GUI badge label paired with an optional Arborium
/// grammar name (`None` for plain text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Format {
    /// Human-readable badge shown in the header bar (e.g. `"Stick Diagram"`).
    pub label: String,
    /// Arborium grammar name (e.g. `"python"`, `"rust"`, `"starlark"`), or
    /// `None` for plain text with no syntax highlighting.
    pub grammar: Option<String>,
}

impl Format {
    /// Constructs a format with an explicit badge `label` and optional Arborium
    /// `grammar`.
    #[must_use]
    pub fn new(label: impl Into<String>, grammar: Option<impl Into<String>>) -> Self {
        Self {
            label: label.into(),
            grammar: grammar.map(Into::into),
        }
    }

    /// Fallback format for unrecognized or plain-text files.
    #[must_use]
    pub fn plain() -> Self {
        Self {
            label: "Plain".to_owned(),
            grammar: None,
        }
    }

    /// Builds a format from an explicit `--language` grammar name (`"plain"` or
    /// `"text"` selects plain text; any other name is passed to Arborium with a
    /// capitalized badge label).
    #[must_use]
    pub fn from_grammar(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower.is_empty() || matches!(lower.as_str(), "plain" | "text" | "txt") {
            return Self::plain();
        }
        let mut chars = lower.chars();
        let label = match chars.next() {
            Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
            None => "Plain".to_owned(),
        };
        Self {
            label,
            grammar: Some(lower),
        }
    }

    /// Grammar identifier written to the root element's `data-language`.
    #[must_use]
    pub fn data_language(&self) -> &str {
        self.grammar.as_deref().unwrap_or("plain")
    }
}

/// Table mapping exact file names and suffixes to GUI badge labels and Arborium
/// grammar names, decoded from a binary `ledare.view.code.Formats`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormatTable {
    exact_names: BTreeMap<String, Format>,
    /// Lowercased suffixes with their resolved format; checked by longest match.
    suffixes: BTreeMap<String, Format>,
}

impl FormatTable {
    /// Decodes and validates a binary `ledare.view.code.Formats` message.
    ///
    /// Every non-empty `grammar` is checked against the grammars compiled into
    /// Arborium so typos or missing features fail immediately.
    ///
    /// # Errors
    ///
    /// Returns an error if the protobuf fails to decode, or if any entry has an
    /// empty label, an unsupported grammar, no patterns, an empty pattern, or a
    /// duplicate exact name or suffix.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let proto =
            Formats::decode_from_slice(bytes).map_err(|error| format!("formats: {error:?}"))?;
        let mut table = Self::default();
        for (index, entry) in proto.formats.iter().enumerate() {
            if entry.label.trim().is_empty() {
                return Err(format!("formats[{index}]: missing label"));
            }
            let grammar = if entry.grammar.is_empty() {
                None
            } else {
                if arborium::get_language(&entry.grammar).is_none() {
                    return Err(format!(
                        "formats[{index}] ({}): unsupported Arborium grammar `{}`",
                        entry.label, entry.grammar
                    ));
                }
                Some(entry.grammar.clone())
            };
            if entry.exact_names.is_empty() && entry.suffixes.is_empty() {
                return Err(format!(
                    "formats[{index}] ({}): must specify at least one exact_name or suffix",
                    entry.label
                ));
            }
            let format = Format {
                label: entry.label.clone(),
                grammar,
            };
            for name in &entry.exact_names {
                if name.is_empty() {
                    return Err(format!(
                        "formats[{index}] ({}): empty exact_name",
                        entry.label
                    ));
                }
                if table
                    .exact_names
                    .insert(name.clone(), format.clone())
                    .is_some()
                {
                    return Err(format!("formats: duplicate exact_name `{name}`"));
                }
            }
            for suffix in &entry.suffixes {
                if suffix.is_empty() {
                    return Err(format!("formats[{index}] ({}): empty suffix", entry.label));
                }
                let lower = suffix.to_ascii_lowercase();
                if table.suffixes.insert(lower, format.clone()).is_some() {
                    return Err(format!("formats: duplicate suffix `{suffix}`"));
                }
            }
        }
        Ok(table)
    }

    /// Detects the [`Format`] for `path` using exact base-name matches first,
    /// then the longest matching ASCII case-insensitive base-name suffix, and
    /// falling back to [`Format::plain`].
    #[must_use]
    pub fn detect(&self, path: &Path) -> Format {
        let Some(name) = path.file_name().map(|value| value.to_string_lossy()) else {
            return Format::plain();
        };
        if let Some(format) = self.exact_names.get(name.as_ref()) {
            return format.clone();
        }
        let lower = name.to_ascii_lowercase();
        let mut best: Option<(usize, &Format)> = None;
        for (suffix, format) in &self.suffixes {
            if lower.ends_with(suffix.as_str())
                && best.is_none_or(|(best_len, _)| suffix.len() > best_len)
            {
                best = Some((suffix.len(), format));
            }
        }
        best.map(|(_, format)| format.clone())
            .unwrap_or_else(Format::plain)
    }
}

/// Highlights `source` with the named Arborium `grammar` (or escapes it as
/// plain text when `None`) and returns one HTML-escaped, tag-balanced HTML
/// string per source line.
///
/// An empty string yields an empty `Vec`. A single trailing newline is treated
/// as the line terminator of the final line rather than an extra empty line;
/// additional trailing blank lines are preserved. Line endings (`\r\n` and
/// `\r`) are normalized to `\n`, and NUL characters (`\0`) are replaced with
/// `U+FFFD` (`\u{FFFD}`) so HTML parsers do not silently drop them.
///
/// # Errors
///
/// Returns an error if `grammar` is not supported by Arborium or highlighting
/// fails.
pub fn highlight_lines(source: &str, grammar: Option<&str>) -> Result<Vec<String>, String> {
    if source.is_empty() {
        if let Some(name) = grammar {
            let mut highlighter = Highlighter::with_store(grammar_store());
            highlighter
                .highlight(name, "")
                .map_err(|error| format!("highlight ({name}): {error}"))?;
        }
        return Ok(Vec::new());
    }
    let normalized = normalize_source(source);
    let body = normalized.strip_suffix('\n').unwrap_or(&normalized);
    let trimmed = body.trim_end_matches('\n');
    let trailing_empty = body.len() - trimmed.len();

    if trimmed.is_empty() {
        if let Some(name) = grammar {
            let mut highlighter = Highlighter::with_store(grammar_store());
            highlighter
                .highlight(name, "")
                .map_err(|error| format!("highlight ({name}): {error}"))?;
        }
        // `body` consisted solely of empty lines (`""` -> 1, `"\n"` -> 2, ...).
        return Ok(vec![String::new(); trailing_empty + 1]);
    }

    let mut lines = match grammar {
        Some(name) => {
            let config = Config {
                html_format: HtmlFormat::CustomElements,
                ..Config::default()
            };
            let mut highlighter = Highlighter::with_store_and_config(grammar_store(), config);
            let highlighted = highlighter
                .highlight(name, trimmed)
                .map_err(|error| format!("highlight ({name}): {error}"))?;
            split_highlighted_lines(&highlighted)
        }
        None => trimmed
            .split('\n')
            .map(view_common::html::escape_safe_text)
            .collect(),
    };

    for _ in 0..trailing_empty {
        lines.push(String::new());
    }
    Ok(lines)
}

/// Normalizes `\r\n` and bare `\r` to `\n`, and replaces NUL (`\0`) with
/// `U+FFFD` because HTML5 parsers drop raw NUL bytes in text content.
fn normalize_source(source: &str) -> String {
    if !source.contains(['\r', '\0']) {
        return source.to_owned();
    }
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\0' => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
    out
}

/// Appends an already HTML-escaped text segment from Arborium, additionally
/// escaping backticks, any raw quotes, and `url(` openings so host asset
/// scanners never mistake source code inside `<code>` for a local image path.
fn push_code_text(out: &mut String, chunk: &str) {
    for character in chunk.chars() {
        match character {
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '`' => out.push_str("&#96;"),
            '(' if ends_with_ascii_url(out) => out.push_str("&#40;"),
            other => out.push(other),
        }
    }
}

/// Whether `text` ends with ASCII `"url"` (case-insensitive).
fn ends_with_ascii_url(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b"url")
}

/// Splits Arborium's custom-element HTML (`<a-k>...</a-k>`) on newlines while
/// closing any open tags at line end and lazily reopening them on subsequent
/// non-empty lines so every line is independently well-formed HTML.
fn split_highlighted_lines(html: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut open_tags: Vec<&str> = Vec::new();
    // True after a newline when `open_tags` have not yet been emitted on the
    // new line; avoids emitting empty `<a-s></a-s>` wrappers on blank lines
    // inside multi-line strings.
    let mut pending_open = false;

    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'<' => {
                let Some(rel_end) = bytes[i..].iter().position(|&b| b == b'>') else {
                    if pending_open {
                        reopen(&mut current, &open_tags);
                    }
                    push_code_text(&mut current, &html[i..]);
                    break;
                };
                let end = i + rel_end;
                let inside = &html[i + 1..end];
                if let Some(tag_name) = inside.strip_prefix('/') {
                    if let Some(pos) = open_tags.iter().rposition(|&open| open == tag_name) {
                        open_tags.remove(pos);
                    }
                    if !pending_open {
                        current.push_str("</");
                        current.push_str(tag_name);
                        current.push('>');
                    }
                } else {
                    if pending_open {
                        reopen(&mut current, &open_tags);
                        pending_open = false;
                    }
                    open_tags.push(inside);
                    current.push('<');
                    current.push_str(inside);
                    current.push('>');
                }
                i = end + 1;
            }
            b'\n' => {
                if !pending_open {
                    for tag in open_tags.iter().rev() {
                        current.push_str("</");
                        current.push_str(tag);
                        current.push('>');
                    }
                }
                lines.push(std::mem::take(&mut current));
                pending_open = !open_tags.is_empty();
                i += 1;
            }
            _ => {
                let start = i;
                while i < bytes.len() && bytes[i] != b'<' && bytes[i] != b'\n' {
                    i += 1;
                }
                if pending_open {
                    reopen(&mut current, &open_tags);
                    pending_open = false;
                }
                push_code_text(&mut current, &html[start..i]);
            }
        }
    }

    lines.push(current);
    lines
}

fn reopen(out: &mut String, open_tags: &[&str]) {
    for tag in open_tags {
        out.push('<');
        out.push_str(tag);
        out.push('>');
    }
}

#[cfg(test)]
#[path = "highlight_tests.rs"]
mod tests;
