//! The view as HTML: a fragment, one element with its style, its data and
//! its script, for another page to embed, and a whole page, which is the
//! fragment in a page's skeleton, so that there is one view
//! (docs/proposals/layout_in_rust.md, "A page or a fragment").
//!
//! A fragment names nothing globally: its style applies under its root
//! element alone, whose id is the program's to give, its script finds that
//! root from where it stands and defines no global name, and it sets no
//! style on the host's `html` or `body`. It takes the host's width and a
//! height in pixels of its own, as T3 Code's frame refuses a height in `vh`
//! or `100%`.

use std::path::Path;

/// The script that draws the view, a file of its own beside the program,
/// which the page holds inline.
pub const SCRIPT: &str = include_str!("gds_view.js");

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

/// The view alone: its root element, whose id is `id`, holding its style, its controls, its
/// canvas, its layers' list, its data, `json`, and its script.
#[must_use]
pub fn fragment(json: &str, id: &str, options: &Options) -> String {
    let height = options.height;
    let style = format!(
        "#{id}{{display:grid;grid-template-columns:minmax(0,1fr) auto;\
         grid-template-rows:auto minmax(0,1fr);height:{height}px;\
         font:12px/1.4 system-ui,sans-serif;color:inherit}}\
         #{id}>.bar{{grid-column:1/3;display:flex;gap:8px;align-items:center;\
         padding:0 0 4px}}\
         #{id}>.bar>.readout{{font-variant-numeric:tabular-nums}}\
         #{id}>.frame{{position:relative;min-width:0;min-height:0}}\
         #{id}>.frame>canvas{{position:absolute;inset:0;width:100%;height:100%;\
         display:block;cursor:grab}}\
         #{id}>.layers{{overflow:auto;margin:0;padding:0 0 0 8px;list-style:none}}\
         #{id}>.layers label{{display:flex;gap:4px;align-items:center;\
         white-space:nowrap;cursor:pointer}}\
         #{id}>.layers .swatch{{display:inline-block;width:10px;height:10px;\
         border:1px solid}}\
         #{id}>.layers>.group{{font-weight:600;padding-top:4px}}\
         #{id}>.layers>.member{{padding-left:12px}}"
    );
    format!(
        "<div id=\"{id}\" class=\"gds-view\">\
         <style>{style}</style>\
         <div class=\"bar\"><button type=\"button\" class=\"fit\">Fit</button>\
         <span class=\"readout\"></span></div>\
         <div class=\"frame\"><canvas></canvas></div>\
         <ul class=\"layers\"></ul>\
         <script type=\"application/json\">{json}</script>\
         <script>{SCRIPT}</script>\
         </div>"
    )
}

/// A whole page, titled `title`, that holds `fragment`.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    let title = escape(title);
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n</head>\n<body>\n{fragment}\n</body>\n</html>\n"
    )
}

/// Text as HTML writes it in an element or an attribute.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}
