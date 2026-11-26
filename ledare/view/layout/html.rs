//! HTML generation for the layout view using `maud` and [`view_common::html`]:
//! one self-contained Declarative Shadow DOM fragment (combining shared
//! [`view_common::html::CHROME_CSS`] with `layout_view.css`) and a standalone
//! page wrapper around it.

use std::path::Path;

use gds_view::html as gds_html;
use maud::{PreEscaped, html};

/// Inline browser script that draws Logical / Proportional / Mask Canvas 2D
/// scenes, animates morphs, renders margin headers, vias, constraint overlays,
/// and runs the 4-tab + 2-column inspector.
pub const SCRIPT: &str = include_str!("layout_view.js");

/// Layout-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`].
pub const CSS: &str = include_str!("layout_view.css");

/// Fragment options: optional explicit root id and height in CSS pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub id: Option<String>,
    pub height: u32,
}

/// Default root id derived from `path` and a content `digest`.
#[must_use]
pub fn default_id(path: &Path, digest: &str) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    view_common::html::default_id("layout-view", &stem, digest)
}

/// Validates a CSS/HTML identifier ([`view_common::html::valid_id`]).
#[must_use]
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// Renders the self-contained layout view fragment with Declarative Shadow DOM
/// style encapsulation and zero globals.
#[must_use]
pub fn fragment(json: &str, id: &str, options: &Options) -> String {
    let legend_html = concat!(
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"currentColor\"/></svg>anchored</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/><path d=\"M6 2.6 A3.4 3.4 0 0 0 6 9.4 Z\" fill=\"currentColor\"/></svg>slot</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/></svg>free</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>via</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\" stroke-dasharray=\"2 1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>free via</span>",
        "<span><i class=\"sw sw-hard\"></i>hard wall</span>",
        "<span><i class=\"sw sw-nbr\"></i>coupled free</span>",
        "<span><i class=\"sw sw-unord\"></i>unordered</span>",
        "<span><i class=\"sw sw-sym\"></i>symmetry</span>",
        "<span>· 1-cut / ·· 2×X / : 2×Y</span>"
    );
    let script = gds_html::compose_script(SCRIPT);
    let shadow_body = html! {
        div.bar {
            div.seg.mode {
                button.mode-logical.active type="button" data-mode="logical" { "Logical" }
                button.mode-prop type="button" data-mode="prop" { "Proportional" }
                button.mode-mask type="button" data-mode="mask" { "Mask" }
            }
            (view_common::html::zoom_controls())
            div.meta {
                span.badge.title-badge {}
                span.readout {}
            }
        }
        div.body {
            div.stage-col {
                div.frame {
                    canvas {}
                    div.scroller {
                        div.spacer {}
                    }
                }
                div.legend { (PreEscaped(legend_html)) }
                div.inspector {}
            }
            div.sidebar {
                div.tabs role="tablist" {
                    button.tab.active type="button" role="tab" data-tab="layers" { "Layers" }
                    button.tab type="button" role="tab" data-tab="devices" { "Devices" }
                    button.tab type="button" role="tab" data-tab="nets" { "Nets" }
                    button.tab type="button" role="tab" data-tab="statements" { "Stmts" }
                }
                ul.panel {}
            }
            div.swatch-tip role="tooltip" aria-hidden="true" {}
        }
    };
    view_common::html::shadow_fragment(
        id,
        "layout-view",
        options.height,
        CSS,
        shadow_body,
        json,
        &script,
    )
}

/// Wraps `fragment` in a standalone HTML5 page.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page(title, fragment)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{CSS, SCRIPT, default_id, valid_id};

    #[test]
    fn script_and_css_hold_no_closing_tags_or_html_comments() {
        assert!(!SCRIPT.to_ascii_lowercase().contains("</script"));
        assert!(!SCRIPT.contains("<!--"));
        assert!(!CSS.to_ascii_lowercase().contains("</style"));
    }

    #[test]
    fn ids_validate_and_default_from_stem_and_digest() {
        assert!(valid_id("layout_1-a"));
        assert!(!valid_id("1layout"));
        assert!(!valid_id("a b"));
        assert_eq!(
            default_id(Path::new("blocks/ota/ota.stk"), "0123456789abcdef"),
            "layout-view-ota-01234567"
        );
    }
}
