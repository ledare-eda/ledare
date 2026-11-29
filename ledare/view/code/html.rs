// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The code view's HTML, written with `maud` and [`view_common::html`]: one
//! self-contained Declarative Shadow DOM fragment (combining shared
//! [`view_common::html::CHROME_CSS`] with `code_view.css`) and a standalone
//! HTML5 page that wraps one fragment.
//!
//! - Every style and node lives inside an open Declarative Shadow Root so
//!   viewer rules never leak into the host page and host resets never disturb
//!   viewer chrome.
//! - The fragment loads no external assets, embeds no JavaScript, and uses no
//!   `vh` units.
//! - Every surface, typography, and syntax-token colour inherits the host's
//!   CSS theme variables (T3 Code / shadcn `:root` tokens) with `light-dark()`
//!   and system-colour fallbacks so standalone pages adapt to both light and
//!   dark appearances.

use maud::{PreEscaped, html};

use crate::highlight::Format;

/// Shared Arborium syntax-token palette and `<a-*>` rules, usable by any view
/// that embeds Arborium-highlighted code inside a Shadow DOM.
pub const SYNTAX_CSS: &str = include_str!("syntax.css");

/// Code-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`] and [`SYNTAX_CSS`].
pub const CSS: &str = include_str!("code_view.css");

/// Minimum supported fixed height in CSS pixels when [`Options::height`] is
/// `Some`, leaving room for the header bar and visible source lines (and
/// matching T3 Code's `html_render` minimum frame height).
pub const MIN_HEIGHT: u32 = 80;

/// Escapes an HTML double-quoted attribute value, additionally encoding
/// backticks, `url(` openings, `/` and `\` as numeric entities so host asset
/// scanners never mistake a tooltip (`title="/assets/foo.svg"`) for a local
/// image reference.
fn escape_attr_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '`' => out.push_str("&#96;"),
            '(' if out.len() >= 3
                && out.as_bytes()[out.len() - 3..].eq_ignore_ascii_case(b"url") =>
            {
                out.push_str("&#40;");
            }
            '/' => out.push_str("&#47;"),
            '\\' => out.push_str("&#92;"),
            '\0' => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
    out
}

/// Options controlling how a code view fragment is rendered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Explicit root element id (`default_id` is used when `None`).
    pub id: Option<String>,
    /// Optional fixed height in CSS pixels. When `None`, the view sizes to its
    /// content naturally.
    pub height: Option<u32>,
    /// Whether to display the line-number gutter (default `true`).
    pub line_numbers: bool,
    /// Whether to display the top header bar with title and language badge
    /// (default `true`).
    pub header: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            id: None,
            height: None,
            line_numbers: true,
            header: true,
        }
    }
}

/// Derives a stable, CSS-safe root id from `title` and a hex content `digest`:
/// `code-view-<sanitized-title>-<8-hex-digits>`.
#[must_use]
pub fn default_id(title: &str, digest: &str) -> String {
    view_common::html::default_id("code-view", title, digest)
}

/// Content hash over `parts`, each length-prefixed, as lowercase hexadecimal
/// SHA-256.
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
    view_common::html::digest(parts)
}

/// Whether `id` may name a view's root: an ASCII letter followed by ASCII
/// letters, digits, `-`, or `_`.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// Renders the self-contained Declarative Shadow DOM code view fragment.
///
/// Internal to the crate so every public caller enters through [`crate::render`],
/// which validates `id` and `options.height` before rendering.
#[must_use]
pub(crate) fn fragment(
    title: &str,
    format: &Format,
    lines: &[String],
    trailing_newline: bool,
    id: &str,
    options: &Options,
) -> String {
    debug_assert!(valid_id(id), "fragment id must be validated: `{id}`");
    debug_assert!(
        options.height.is_none_or(|px| px >= MIN_HEIGHT),
        "fragment height must be at least {MIN_HEIGHT}px"
    );
    let title_text = view_common::html::escape_safe_text(title);
    let title_attr = escape_attr_value(title);
    let label_text = view_common::html::escape_safe_text(&format.label);
    let line_count = if lines.len() == 1 {
        "1 line".to_owned()
    } else {
        format!("{} lines", lines.len())
    };
    let shadow_body = html! {
        @if options.header {
            div.bar {
                span.title title=(PreEscaped(title_attr)) { (PreEscaped(title_text)) }
                div.meta {
                    span.count { (line_count) }
                    span.badge { (PreEscaped(label_text)) }
                }
            }
        }
        div.frame {
            @if lines.is_empty() {
                div.empty { "Empty file." }
            } @else {
                div.grid {
                    @if options.line_numbers {
                        @let digits = lines.len().max(1).to_string().len().max(2);
                        @let gutter_style = format!("--cv-digits:{digits}");
                        div.gutter aria-hidden="true" style=(gutter_style) {
                            @for index in 0..lines.len() {
                                span.ln data-line=(index + 1) {}
                            }
                        }
                    }
                    pre.code.no-ln[!options.line_numbers] {
                        code {
                            @for (index, line) in lines.iter().enumerate() {
                                span.line data-line=(index + 1) {
                                    (PreEscaped(line))
                                    @if index + 1 < lines.len() || trailing_newline {
                                        "\n"
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    let extra_css = format!("{SYNTAX_CSS}\n{CSS}");
    view_common::html::static_shadow_fragment(
        id,
        "code-view",
        Some(format.data_language()),
        options.height,
        &extra_css,
        shadow_body,
    )
}

/// Wraps `fragment` in a standalone HTML5 page titled `title`.
///
/// Declares `color-scheme: light dark` and uses host CSS variables with system
/// fallbacks via [`view_common::html::page`].
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page(title, fragment)
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
