// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::html`]: stylesheet and script safety, Declarative
//! Shadow DOM encapsulation, light-DOM panel slotting, escaping, active-tab
//! selection, and standalone Alpine page wrapping.

use super::{ALPINE, CSS, Options, SCRIPT, default_id, digest, valid_id};
use crate::{Tab, render};

#[test]
fn css_script_and_alpine_hold_no_closing_tags_or_external_assets() {
    assert!(!CSS.to_ascii_lowercase().contains("</style"));
    for forbidden in [" src=", " href=", "@import", "url(", "<script", "vh"] {
        assert!(!CSS.contains(forbidden), "unexpected `{forbidden}` in CSS");
    }
    assert!(!SCRIPT.to_ascii_lowercase().contains("</script"));
    assert!(!SCRIPT.contains("<!--"));
    assert!(!ALPINE.contains("</script"));
}

#[test]
fn ids_validate_and_default_from_title_and_digest() {
    assert!(valid_id("tab_1-a"));
    assert!(!valid_id("1tab"));
    assert!(!valid_id("a b"));
    assert_eq!(
        default_id("Schematic · Layout", "0123456789abcdef"),
        "tab-view-Schematic---Layout-01234567"
    );
    assert_ne!(digest(&[b"ab", b"c"]), digest(&[b"a", b"bc"]));
}

#[test]
fn fragment_slots_panels_in_light_dom_and_encapsulates_tab_bar() {
    let tabs = [
        Tab {
            title: "Schematic",
            fragment: r#"<div id="s1" class="ledare-view schematic-view">S</div>"#,
        },
        Tab {
            title: "Layout",
            fragment: r#"<div id="l1" class="ledare-view layout-view">L</div>"#,
        },
        Tab {
            title: "Spec",
            fragment: r#"<div id="b1" class="ledare-view bench-view">B</div>"#,
        },
    ];
    let frag = render(
        &tabs,
        Some("Miller OTA"),
        true,
        &Options {
            id: Some("tv-1".to_owned()),
            active: 1,
        },
    )
    .unwrap();

    assert!(frag.starts_with(
        r#"<div id="tv-1" class="ledare-view tab-view" style="display:block"><template shadowrootmode="open"><style>"#
    ));
    let tpl_end = frag.find("</template>").expect("closing shadow template");
    let shadow = &frag[..tpl_end];
    let light = &frag[tpl_end..];

    assert_eq!(shadow.matches("<style>").count(), 1);
    assert!(shadow.contains(r#"role="tablist""#));
    assert!(shadow.contains(
        r#"id="tab-0" type="button" role="tab" data-tab="0" aria-selected="false" aria-controls="panel-0" tabindex="-1"><span class="tab-label">Schematic</span>"#
    ));
    assert!(shadow.contains(
        r#"id="tab-1" type="button" role="tab" data-tab="1" aria-selected="true" aria-controls="panel-1" tabindex="0"><span class="tab-label">Layout</span>"#
    ));
    assert!(shadow.contains(
        r#"id="tab-2" type="button" role="tab" data-tab="2" aria-selected="false" aria-controls="panel-2" tabindex="-1"><span class="tab-label">Spec</span>"#
    ));
    assert!(shadow.contains(
        r#"<div class="tab-panel" id="panel-0" role="tabpanel" data-tab="0" aria-labelledby="tab-0" tabindex="0" hidden><slot name="panel-0"></slot></div>"#
    ));
    assert!(shadow.contains(
        r#"<div class="tab-panel" id="panel-1" role="tabpanel" data-tab="1" aria-labelledby="tab-1" tabindex="0"><slot name="panel-1"></slot></div>"#
    ));
    assert!(shadow.contains(
        r#"<div class="tab-panel" id="panel-2" role="tabpanel" data-tab="2" aria-labelledby="tab-2" tabindex="0" hidden><slot name="panel-2"></slot></div>"#
    ));
    assert!(shadow.contains("--tv-radius: 4px;"));
    assert!(shadow.contains("--primary"));
    assert!(shadow.contains("--foreground"));
    assert!(shadow.contains("--muted-foreground"));
    assert!(shadow.contains("--border"));

    // Child fragments live in light DOM, projected through per-tab named slots.
    assert!(light.contains(
        r#"<div slot="panel-0" class="tab-pane" data-tab="0" hidden><div id="s1" class="ledare-view schematic-view">S</div></div>"#
    ));
    assert!(light.contains(
        r#"<div slot="panel-1" class="tab-pane" data-tab="1"><div id="l1" class="ledare-view layout-view">L</div></div>"#
    ));
    assert!(light.contains(
        r#"<div slot="panel-2" class="tab-pane" data-tab="2" hidden><div id="b1" class="ledare-view bench-view">B</div></div>"#
    ));
    assert!(light.ends_with(r#"(this&&this.nodeType===1?this:null,"tv-1");</script></div>"#));
    assert!(!frag.contains("Alpine has already been initialized"));
}

#[test]
fn standalone_page_wraps_fragment_and_embeds_alpine_once_after_fragment() {
    let tabs = [
        Tab {
            title: "Schematic",
            fragment: "<div>s</div>",
        },
        Tab {
            title: "Layout",
            fragment: "<div>l</div>",
        },
    ];
    let page = render(&tabs, None, false, &Options::default()).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.contains("<title>Schematic \u{b7} Layout</title>"));
    assert_eq!(
        page.matches("Alpine has already been initialized").count(),
        1
    );
    let at_tab_view = page.find("class=\"ledare-view tab-view\"").unwrap();
    let at_alpine = page.find("Alpine has already been initialized").unwrap();
    assert!(at_tab_view < at_alpine);
    let (head, _) = page.split_once("</head>").unwrap();
    assert!(head.contains(":root:not(:has(#t3-theme)):has("));
    assert!(head.contains(".tab-pane:not([hidden])"));
    assert!(
        head.contains(":is(.schematic-view, .layout-view):only-child:not([data-fixed-height])")
    );
    let fragment = render(&tabs, None, true, &Options::default()).unwrap();
    assert!(!fragment.contains("#t3-theme"));
}

#[test]
fn titles_are_escaped_against_html_and_asset_scanner_patterns() {
    let tabs = [Tab {
        title: "<script>`/a/b.png` URL(/c/d.svg)\0\"'</script>",
        fragment: "<div>ok</div>",
    }];
    let page = render(
        &tabs,
        Some("`/x.png` url(/y.svg)"),
        false,
        &Options::default(),
    )
    .unwrap();
    assert!(!page.contains('\0'));
    assert!(!page.contains("`/a/b.png`"));
    assert!(!page.contains("`/x.png`"));
    assert!(!page.to_ascii_lowercase().contains("url(/"));
    assert!(page.contains(
        "&lt;script&gt;&#96;/a/b.png&#96; URL&#40;/c/d.svg)\u{FFFD}&quot;&#39;&lt;/script&gt;"
    ));
}
