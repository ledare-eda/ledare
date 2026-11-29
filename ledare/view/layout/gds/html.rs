// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared HTML helpers for Ledare's layout/GDS viewer: GDS default ids and
//! re-exports of [`view_common::html`].

use std::path::Path;

/// The styles that the script draws in, the first the default: how an edge,
/// a line, a fill and a label are drawn is the style's alone, which the
/// script reads in one place ("The look is a style, apart from the data").
pub const STYLES: &[&str] = &["klayout"];

/// What a fragment is written with: its root element's id, where one is
/// given ([`default_id`] otherwise), its height in CSS pixels and the style
/// that its script draws in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub id: Option<String>,
    pub height: u32,
    pub style: String,
}

/// The id of a view of the file at `path` where none is given: `gds-view-`,
/// the file's name without its extension, each character but a letter, a
/// digit, `-` and `_` written `-`, and the first eight hexadecimal digits
/// of `digest`.
#[must_use]
pub fn default_id(path: &Path, digest: &str) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    view_common::html::default_id("gds-view", &stem, digest)
}

/// A hash of what a view shows and how: the SHA-256 of `parts`, each its
/// length and then its bytes, in hexadecimal.
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
    view_common::html::digest(parts)
}

/// Whether `id` may name a view's root: a letter, then letters, digits, `-`
/// and `_`.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// A whole page, titled `title`, that holds `fragment` and Alpine after
/// it, the views' shared frame.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page_with_alpine(title, fragment)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{default_id, digest, page, valid_id};

    #[test]
    fn page_wraps_fragment_and_escapes_title() {
        let rendered = page("square.gds", "<div id=\"v\"></div>");
        assert!(rendered.starts_with("<!DOCTYPE html><html lang=\"en\">"));
        assert!(rendered.contains("<title>square.gds</title>"));
        // The fragment, then Alpine once, the views' shared frame's.
        assert!(rendered.contains("<body><div id=\"v\"></div><script>"));
        assert_eq!(
            rendered
                .matches("Alpine has already been initialized")
                .count(),
            1
        );
        // The title is escaped as HTML text.
        let escaped = page("a < b & \"c\"", "");
        assert!(
            escaped.contains("<title>a &lt; b &amp; &quot;c&quot;</title>"),
            "{escaped}"
        );
    }

    #[test]
    fn ids_by_the_file_and_a_hash_unless_given() {
        assert_eq!(
            default_id(
                Path::new("bazel-bin/blocks/ota/ota_sky130A.gds"),
                "0123456789abcdef"
            ),
            "gds-view-ota_sky130A-01234567"
        );
        assert_eq!(
            default_id(Path::new("a b.c.gds"), "fedcba98"),
            "gds-view-a-b-c-fedcba98"
        );
        assert_eq!(digest(&[b"a", b"bc"]).len(), 64);
        assert_ne!(digest(&[b"a", b"bc"]), digest(&[b"ab", b"c"]));
        assert!(valid_id("view-1_a"));
        for invalid in ["", "1view", "a b", "a:b", "-a"] {
            assert!(!valid_id(invalid), "{invalid}");
        }
    }
}
