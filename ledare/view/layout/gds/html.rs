//! Shared HTML helpers for Ledare's layout viewer: id generation, content
//! digesting, inline script composition, and the standalone HTML5 page
//! wrapper around a self-contained fragment (rendered by
//! `ledare/view/layout`).
//!
//! A fragment names nothing globally: its style applies under its root
//! element alone, whose id is the program's to give, its script finds that
//! root from where it stands and defines no global name, and it sets no
//! style on the host's `html` or `body`. It takes the host's width and a
//! height in pixels of its own, as T3 Code's frame refuses a height in `vh`
//! or `100%`.

use std::path::Path;

use maud::{DOCTYPE, PreEscaped, html};

/// Shared KLayout-accurate GDS Canvas 2D renderer and SVG swatch builder,
/// composed inline with the unified viewer script (`layout_view.js`) without
/// defining any global names.
pub const RENDER_SCRIPT: &str = include_str!("gds_render.js");

/// Composes a viewer script factory `(function (gdsRenderFactory) { ... })` with
/// [`RENDER_SCRIPT`] into one zero-global self-executing script string.
#[must_use]
pub fn compose_script(viewer_script: &str) -> String {
    let viewer = viewer_script.trim().trim_end_matches(';').trim_end();
    let render = RENDER_SCRIPT.trim().trim_end_matches(';').trim_end();
    format!("({viewer})({render});")
}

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
/// of `digest`, a hash of what the view shows and how ([`digest`]), so that
/// two views of files of one name, or of one file at two heights, have ids
/// of their own. Two views of one file with the same options have one id,
/// and the same style; a page that holds both and needs to tell them apart
/// gives each its own `--id`.
#[must_use]
pub fn default_id(path: &Path, digest: &str) -> String {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem: String = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("gds-view-{stem}-{}", &digest[..8.min(digest.len())])
}

/// A hash of what a view shows and how: the SHA-256 of `parts`, each its
/// length and then its bytes, in hexadecimal.
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
        hasher.update(part);
    }
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `id` may name a view's root: a letter, then letters, digits, `-`
/// and `_`, which a CSS selector `#id` takes as it is.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    let mut characters = id.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
}

/// A whole page, titled `title`, that holds `fragment`.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) }
            }
            body {
                (PreEscaped(fragment))
            }
        }
    }
    .into_string()
}
