// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared HTML, Declarative Shadow DOM fragment, and standalone page helpers
//! for Ledare's interactive viewers.
//!
//! Every fragment encapsulates its `<style>` and markup (inside a `.shell`
//! flex container) within an open Declarative Shadow DOM
//! `<template shadowrootmode="open">` so viewer rules never leak into the host
//! page and host resets (including `div { display: block }`) never collapse
//! viewer chrome, while `:root` CSS theme variables inherit across the shadow
//! boundary.
//!
//! The inline `<script type="application/json">` and viewer `<script>` remain
//! direct children of the light-DOM host element so `document.currentScript`
//! resolves the host reliably. When a fragment is embedded statically in HTML,
//! modern browsers attach the Declarative Shadow Root and run the inline
//! script automatically. When a host inserts a fragment dynamically via
//! `innerHTML` into light DOM, HTML5 leaves `<script>` elements inert and does
//! not parse `<template shadowrootmode>`, so the host replaces the fragment's
//! executable `<script>` child with a fresh `<script>` element (which upgrades
//! `<template shadowrootmode="open">` into an open Shadow Root and mounts the
//! viewer). When a host activates a fragment inside an outer Shadow Root
//! (where HTML5 sets `document.currentScript` to `null`), the host can pass a
//! distinct `--id` or invoke the script bound to the exact host element via
//! `new Function(script.textContent).call(host)` so even identical copies in
//! separate Shadow Roots bind unambiguously without globals.

use maud::{DOCTYPE, Markup, PreEscaped, html};
use sha2::{Digest, Sha256};

/// Shared Shadow DOM chrome CSS embedded before each viewer's own stylesheet.
pub const CHROME_CSS: &str = include_str!("chrome.css");

/// Shared Shadow DOM floating tooltip CSS (`.tip`), paired with `js/tip.mjs`.
pub const TIP_CSS: &str = include_str!("tip.css");

/// Alpine's self-contained build for a standalone page (`ledare/view/common/alpine`).
pub const ALPINE: &str = alpine_js::ALPINE;

/// Derives a deterministic root id `<prefix>-<sanitized-stem>-<digest[..8]>`.
#[must_use]
pub fn default_id(prefix: &str, stem: &str, digest: &str) -> String {
    let clean: String = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("{prefix}-{clean}-{}", &digest[..8.min(digest.len())])
}

/// Computes a length-framed SHA-256 hex digest over `parts`.
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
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

/// Returns whether `id` is a valid HTML/CSS identifier: an ASCII letter
/// followed by ASCII letters, digits, `-`, or `_`.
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

/// Derives the cross-probing group identifier shared by views of the same
/// block/variant and process (`"<identity>@<pdk>"` when both are non-empty,
/// `"<identity>"` when only `identity` is given, or empty when ungrouped).
///
/// Bazel rules pass the canonical block or variant label (such as
/// `"//blocks/ota:ota"`) as `identity` so same-named targets in different
/// packages (`//a:ota` vs `//b:ota`) never collide.
#[must_use]
pub fn probe_group(identity: &str, pdk: &str) -> String {
    match (identity.trim(), pdk.trim()) {
        ("", _) => String::new(),
        (id, "") => id.to_owned(),
        (id, p) => format!("{id}@{p}"),
    }
}

/// Formats a viewer's top-bar pill: `"<title> · <pdk>"` when `pdk` is
/// non-empty, or `title` alone otherwise.
#[must_use]
pub fn badge(title: &str, pdk: &str) -> String {
    if pdk.is_empty() {
        title.to_owned()
    } else {
        format!("{title} \u{b7} {pdk}")
    }
}

/// Strips `/* ... */` block comments from `css` and collapses runs of
/// whitespace to a single ASCII space.
#[must_use]
pub fn compact_css(css: &str) -> String {
    let mut kept = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Slices [`CHROME_CSS`]'s top-toolbar, segmented-control, and badge rules
/// and rewrites `.bar` to `selector` (compacted with [`compact_css`]), for
/// views whose top row carries a class other than `.bar`.
#[must_use]
pub fn chrome_bar_as(selector: &str) -> String {
    let bar = match (
        CHROME_CSS.find("/* Top toolbar"),
        CHROME_CSS.find("/* Native-scrolling"),
    ) {
        (Some(start), Some(end)) if start < end => &CHROME_CSS[start..end],
        _ => "",
    };
    let out = bar
        .replace(".bar > .seg", &format!("{selector} > .seg"))
        .replace(".bar > .meta", &format!("{selector} > .meta"))
        .replace(".bar {", &format!("{selector} {{"));
    compact_css(&out)
}

/// Renders the shared `− / Fit / +` segmented zoom control.
#[must_use]
pub fn zoom_controls() -> Markup {
    html! {
        div.seg.zoom {
            button.zoom-out type="button" title="Zoom out" aria-label="Zoom out" {
                "\u{2212}"
            }
            button.fit type="button" title="Fit to view" { "Fit" }
            button.zoom-in type="button" title="Zoom in" aria-label="Zoom in" {
                "+"
            }
        }
    }
}

/// Wraps a viewer's shadow markup, extra CSS, inline JSON payload, and inline
/// script into a self-contained Declarative Shadow DOM fragment.
///
/// The host `<div id="..." class="ledare-view <view_class>" tabindex="-1"
/// style="display:block;height:<height>px">` carries the inline box height so
/// stylesheets stay static, while `.shell` inside the Shadow Root owns the
/// flex column layout shielded from light-DOM host resets. When `probe_group`
/// is non-empty, `data-probe-group` is written on the host element to scope
/// `ledare:select` cross-probing to sibling views of the same circuit.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn shadow_fragment(
    id: &str,
    view_class: &str,
    probe_group: &str,
    height: u32,
    extra_css: &str,
    shadow_body: Markup,
    json: &str,
    script: &str,
) -> String {
    shadow_fragment_hosted(
        id,
        view_class,
        probe_group,
        &format!("display:block;height:{height}px"),
        Some("-1"),
        extra_css,
        shadow_body,
        json,
        Some(script),
    )
}

/// [`shadow_fragment`] with the host's inline style and optional `tabindex`
/// given explicitly, as a view whose height follows its drawing's proportion
/// gives `display:block`, a keyboard-navigable Shadow DOM view omits `tabindex`
/// so sequential Tab reaches into its shadow tree, and its script is left out
/// where a host that holds several views holds it once
/// (`schematic_view::html::shared`), which then mounts each.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn shadow_fragment_hosted(
    id: &str,
    view_class: &str,
    probe_group: &str,
    host_style: &str,
    host_tabindex: Option<&str>,
    extra_css: &str,
    shadow_body: Markup,
    json: &str,
    script: Option<&str>,
) -> String {
    shadow_fragment_hosted_with_light(
        id,
        view_class,
        probe_group,
        host_style,
        host_tabindex,
        false,
        extra_css,
        shadow_body,
        json,
        None,
        script,
    )
}

/// [`shadow_fragment_hosted`] with an optional `data-fixed-height="1"` host
/// marker and optional light-DOM markup inserted after `<script
/// type="application/json">` and before the viewer's inline `<script>` (for a
/// host view that embeds a child fragment in its light DOM, such as
/// `signoff_view` embedding `layout_view`).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn shadow_fragment_hosted_with_light(
    id: &str,
    view_class: &str,
    probe_group: &str,
    host_style: &str,
    host_tabindex: Option<&str>,
    fixed_height: bool,
    extra_css: &str,
    shadow_body: Markup,
    json: &str,
    light_extra: Option<Markup>,
    script: Option<&str>,
) -> String {
    debug_assert!(!json.contains("</script"), "JSON would end its script");
    debug_assert!(
        !script.is_some_and(|s| s.contains("</script")),
        "script would end itself"
    );
    let classes = format!("ledare-view {view_class}");
    let group_attr = (!probe_group.is_empty()).then_some(probe_group);
    let fixed_attr = fixed_height.then_some("1");
    let host_id_json = crate::json::to_script_json(id);
    html! {
        div id=(id) class=(classes) tabindex=[host_tabindex] style=(host_style) data-fixed-height=[fixed_attr] data-probe-group=[group_attr] {
            template shadowrootmode="open" {
                style {
                    (PreEscaped(CHROME_CSS))
                    @if !extra_css.is_empty() {
                        "\n"
                        (PreEscaped(extra_css))
                    }
                }
                div.shell {
                    (shadow_body)
                }
            }
            script type="application/json" { (PreEscaped(json)) }
            @if let Some(extra) = light_extra {
                (extra)
            }
            @if let Some(script) = script {
                script {
                    (PreEscaped("(function(__ledareHost,__ledareHostId){"))
                    (PreEscaped(script))
                    (PreEscaped("\n})(this&&this.nodeType===1?this:null,"))
                    (PreEscaped(&host_id_json))
                    (PreEscaped(");"))
                }
            }
        }
    }
    .into_string()
}

/// Wraps a script-free viewer's shadow markup and extra CSS into a
/// self-contained Declarative Shadow DOM fragment.
///
/// Emits `<div id="..." class="ledare-view <view_class>"
/// data-language="..." style="display:block[;height:<px>px]">` with an open
/// Declarative Shadow Root holding [`CHROME_CSS`], `extra_css`, and a
/// `.shell` flex container, and no `<script>` elements. When `height` is
/// `None`, the fragment sizes naturally to its content.
#[must_use]
pub fn static_shadow_fragment(
    id: &str,
    view_class: &str,
    data_language: Option<&str>,
    height: Option<u32>,
    extra_css: &str,
    shadow_body: Markup,
) -> String {
    debug_assert!(
        !extra_css.to_ascii_lowercase().contains("</style"),
        "CSS would end its style element"
    );
    let classes = format!("ledare-view {view_class}");
    let host_style = match height {
        Some(px) => format!("display:block;height:{px}px"),
        None => "display:block".to_owned(),
    };
    html! {
        div id=(id) class=(classes) data-language=[data_language] style=(host_style) {
            template shadowrootmode="open" {
                style {
                    (PreEscaped(CHROME_CSS))
                    @if !extra_css.is_empty() {
                        "\n"
                        (PreEscaped(extra_css))
                    }
                }
                div.shell {
                    (shadow_body)
                }
            }
        }
    }
    .into_string()
}

/// Wraps `fragment` in a standalone HTML5 page that respects `light dark`
/// system themes when opened outside a host theme.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    page_inner(title, fragment, false, "")
}

/// Wraps `fragment` in a standalone HTML5 page and appends Alpine once after
/// the fragment.
#[must_use]
pub fn page_with_alpine(title: &str, fragment: &str) -> String {
    page_with_alpine_and_style(title, fragment, "")
}

/// Wraps a fragment and Alpine in a page with trusted document-level CSS.
#[must_use]
pub fn page_with_alpine_and_style(title: &str, fragment: &str, style: &str) -> String {
    page_inner(title, fragment, true, style)
}

/// A page with one interactive viewer. When `fill_viewport` is set, the viewer
/// fills the browser viewport and retains its inline height in T3 Code.
#[must_use]
pub fn viewer_page(title: &str, fragment: &str, fill_viewport: bool) -> String {
    // T3 Code injects #t3-theme and measures the in-flow content to size its frame.
    let style = if fill_viewport {
        "
        :root:not(:has(#t3-theme)) > body > .ledare-view {
            position: fixed;
            inset: 0;
            height: auto !important;
            padding: 8px;
            box-sizing: border-box;
        }"
    } else {
        ""
    };
    page_with_alpine_and_style(title, fragment, style)
}

/// Escapes HTML text/RCDATA content (including `<title>`), replacing literal
/// NUL bytes with `U+FFFD` and additionally encoding backticks, quotes, and
/// `url(` openings as numeric entities so host asset scanners (such as T3
/// Code's local-image inliner) never misread literal text as an image path.
#[must_use]
pub fn escape_safe_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '`' => out.push_str("&#96;"),
            '(' if ends_with_ascii_url(&out) => out.push_str("&#40;"),
            '\0' => out.push('\u{FFFD}'),
            other => out.push(other),
        }
    }
    out
}

fn ends_with_ascii_url(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b"url")
}

fn page_inner(title: &str, fragment: &str, include_alpine: bool, extra_css: &str) -> String {
    debug_assert!(
        !include_alpine || !ALPINE.contains("</script"),
        "Alpine would end its script"
    );
    let safe_title = escape_safe_text(title);
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (PreEscaped(safe_title)) }
                style {
                    (PreEscaped(
                        ":root{color-scheme:light dark}\
                         body{margin:8px;background:var(--background,Canvas);\
                         color:var(--foreground,CanvasText);\
                         font-family:var(--font-sans,system-ui,sans-serif)}"
                    ))
                    (PreEscaped(extra_css))
                }
            }
            body {
                (PreEscaped(fragment))
                @if include_alpine {
                    script { (PreEscaped(ALPINE)) }
                }
            }
        }
    }
    .into_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_id_checks_identifier_syntax() {
        assert!(valid_id("a"));
        assert!(valid_id("layout-view_1"));
        assert!(!valid_id(""));
        assert!(!valid_id("1abc"));
        assert!(!valid_id("-abc"));
        assert!(!valid_id("a b"));
    }

    #[test]
    fn default_id_sanitizes_stem_and_truncates_digest() {
        assert_eq!(
            default_id("schematic-view", "latch bare", "0123456789abcdef"),
            "schematic-view-latch-bare-01234567"
        );
        assert_eq!(
            default_id("layout-view", "a/b.gds", "abcdef"),
            "layout-view-a-b-gds-abcdef"
        );
    }

    #[test]
    fn badge_compact_css_and_chrome_bar_as_work() {
        assert_eq!(badge("miller_ota", "sky130A"), "miller_ota \u{b7} sky130A");
        assert_eq!(badge("miller_ota", ""), "miller_ota");
        assert_eq!(
            compact_css("/* head */\n.a {\n  color: red; /* inline */\n}\n"),
            ".a { color: red; }"
        );
        let rtop = chrome_bar_as(".rtop");
        assert!(rtop.contains(".rtop {"), "{rtop}");
        assert!(rtop.contains(".rtop > .seg {"), "{rtop}");
        assert!(rtop.contains(".rtop > .meta {"), "{rtop}");
        assert!(!rtop.contains(".bar"), "{rtop}");
        assert!(!rtop.contains("/*"), "{rtop}");
    }

    #[test]
    fn digest_is_length_framed() {
        assert_ne!(digest(&[b"ab", b"c"]), digest(&[b"a", b"bc"]));
        assert_eq!(digest(&[b"hello"]).len(), 64);
    }

    #[test]
    fn shadow_fragment_encapsulates_styles_and_scripts() {
        assert_eq!(
            probe_group("//blocks/ota:ota", "sky130A"),
            "//blocks/ota:ota@sky130A"
        );
        assert_eq!(probe_group("ota", "sky130A"), "ota@sky130A");
        assert_eq!(probe_group("ota", ""), "ota");
        assert_eq!(probe_group("", "sky130A"), "");

        let frag = shadow_fragment(
            "demo-1",
            "layout-view",
            "//blocks/ota:ota@sky130A",
            640,
            ".extra{color:red}",
            html! { div.bar { (zoom_controls()) } },
            r#"{"ok":true}"#,
            "(()=>{})();",
        );
        assert!(frag.starts_with(
            r#"<div id="demo-1" class="ledare-view layout-view" tabindex="-1" style="display:block;height:640px" data-probe-group="//blocks/ota:ota@sky130A">"#
        ));
        assert!(frag.contains(r#"<template shadowrootmode="open"><style>"#));
        assert!(frag.contains(r#"</style><div class="shell"><div class="bar">"#));
        assert!(frag.contains(".extra{color:red}"));
        assert!(frag.contains(r#"<script type="application/json">{"ok":true}</script>"#));
        assert!(frag.ends_with(
            "<script>(function(__ledareHost,__ledareHostId){(()=>{})();\n})(this&&this.nodeType===1?this:null,\"demo-1\");</script></div>"
        ));

        let untabbed = shadow_fragment_hosted(
            "demo-2",
            "signoff-view",
            "",
            "display:block",
            None,
            TIP_CSS,
            html! { div { "ok" } },
            "{}",
            Some("(()=>{})();"),
        );
        assert!(untabbed.starts_with(
            r#"<div id="demo-2" class="ledare-view signoff-view" style="display:block"><template shadowrootmode="open"><style>"#
        ));
        assert!(untabbed.contains(".tip"));
        assert!(!untabbed.contains("data-fixed-height"));
        assert!(TIP_CSS.contains("white-space: normal;"), "{TIP_CSS}");
        assert!(TIP_CSS.contains("overflow-wrap: anywhere;"), "{TIP_CSS}");
        assert!(TIP_CSS.contains("max-width: min("), "{TIP_CSS}");
        assert!(!TIP_CSS.contains("white-space: nowrap"), "{TIP_CSS}");

        let with_light = shadow_fragment_hosted_with_light(
            "demo-3",
            "signoff-view",
            "//blocks/ota:ota@sky130A",
            "display:block;height:540px",
            None,
            true,
            ".a{}",
            html! { div { "ok" } },
            r#"{"v":1}"#,
            Some(html! { div.layout-embed hidden { "child" } }),
            Some("(()=>{})();"),
        );
        assert!(with_light.starts_with(
            r#"<div id="demo-3" class="ledare-view signoff-view" style="display:block;height:540px" data-fixed-height="1" data-probe-group="//blocks/ota:ota@sky130A">"#
        ));
        let json_at = with_light
            .find(r#"<script type="application/json">{"v":1}</script>"#)
            .unwrap();
        let light_at = with_light
            .find(r#"<div class="layout-embed" hidden>child</div>"#)
            .unwrap();
        let script_at = with_light.find("<script>(function(__ledareHost").unwrap();
        assert!(json_at < light_at && light_at < script_at);
    }

    #[test]
    fn static_shadow_fragment_encapsulates_styles_without_scripts() {
        let sized = static_shadow_fragment(
            "code-1",
            "code-view",
            Some("rust"),
            Some(320),
            ".code{color:inherit}",
            html! { div.frame { "ok" } },
        );
        assert!(sized.starts_with(
            r#"<div id="code-1" class="ledare-view code-view" data-language="rust" style="display:block;height:320px"><template shadowrootmode="open"><style>"#
        ));
        assert!(sized.contains(".code{color:inherit}"));
        assert!(sized.ends_with(
            r#"</style><div class="shell"><div class="frame">ok</div></div></template></div>"#
        ));
        assert!(!sized.contains("<script"));

        let natural = static_shadow_fragment(
            "code-2",
            "code-view",
            None,
            None,
            "",
            html! { div.frame {} },
        );
        assert!(natural.starts_with(
            r#"<div id="code-2" class="ledare-view code-view" style="display:block"><template shadowrootmode="open"><style>"#
        ));
        assert!(!natural.contains("data-language"));
        assert!(!natural.contains("<script"));
    }

    #[test]
    fn page_with_alpine_places_alpine_once_after_fragment() {
        let frag = shadow_fragment(
            "v1",
            "schematic-view",
            "",
            480,
            "",
            html! {},
            "{}",
            "(()=>{})();",
        );
        assert!(!frag.contains("data-probe-group"));
        let plain = page("Demo", &frag);
        assert!(plain.starts_with("<!DOCTYPE html>"));
        assert!(!plain.contains("Alpine has already been initialized"));

        let with_alpine = page_with_alpine("Demo", &frag);
        assert_eq!(
            with_alpine
                .matches("Alpine has already been initialized")
                .count(),
            1
        );
        let at_frag = with_alpine.find("id=\"v1\"").unwrap();
        let at_alpine = with_alpine
            .find("Alpine has already been initialized")
            .unwrap();
        assert!(at_frag < at_alpine);

        let tricky = page(
            "`/assets/a.svg` URL( /assets/b.svg ) file\0name",
            "<div>ok</div>",
        );
        assert!(!tricky.contains('\0'));
        assert!(!tricky.contains("`/assets/a.svg`"));
        assert!(!tricky.to_ascii_lowercase().contains("url("));
        assert!(tricky.contains(
            "<title>&#96;/assets/a.svg&#96; URL&#40; /assets/b.svg ) file\u{FFFD}name</title>"
        ));
    }
}
