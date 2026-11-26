//! Shared HTML helpers for Ledare's layout/GDS viewer: GDS default ids,
//! inline GDS renderer script composition, and re-exports of
//! [`view_common::html`].

use std::path::Path;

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

/// A whole page, titled `title`, that holds `fragment`.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page(title, fragment)
}
