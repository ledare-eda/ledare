// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! HTML generation for Ledare's top-level tab view using `maud` and
//! [`view_common::html`]: a self-contained Declarative Shadow DOM fragment
//! (whose tab bar and `role="tabpanel"` wrappers stay encapsulated while each
//! child view fragment remains in light DOM via its own named
//! `<slot name="panel-<i>">`) and a standalone page wrapper that supplies
//! Alpine once after the fragment.

use maud::{PreEscaped, html};

use crate::Tab;

/// Esbuild-bundled inline zero-global browser IIFE script that drives tab
/// switching and WAI-ARIA keyboard navigation.
pub const SCRIPT: &str = include_str!(env!("TAB_VIEW_SCRIPT"));

/// Tab-view Shadow DOM stylesheet.
pub const CSS: &str = include_str!("tab_view.css");

/// Alpine's self-contained build for a standalone page (`ledare/view/common/alpine`).
pub const ALPINE: &str = view_common::html::ALPINE;

/// Options controlling how a tab view fragment is rendered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Explicit root element id (`default_id` is used when `None`).
    pub id: Option<String>,
    /// Zero-based index of the initially active tab (default `0`).
    pub active: usize,
}

/// Derives a stable, CSS-safe root id from `title` and a hex content `digest`:
/// `tab-view-<sanitized-title>-<8-hex-digits>`.
#[must_use]
pub fn default_id(title: &str, digest: &str) -> String {
    view_common::html::default_id("tab-view", title, digest)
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

/// Renders the self-contained Declarative Shadow DOM tab view fragment.
///
/// The tab buttons and semantic `role="tabpanel"` wrappers live inside the same
/// open Declarative Shadow Root so `aria-controls` and `aria-labelledby` link
/// across the same ID scope and static panels remain keyboard-reachable via
/// `tabindex="0"`. Each child fragment sits in light DOM projected through its
/// own named `<slot name="panel-<i>">` so every child fragment's Declarative
/// Shadow DOM, `document.currentScript`, Alpine component, and `ledare:select`
/// cross-probing work natively.
///
/// Internal to the crate so every public caller enters through
/// [`crate::render`], which validates `tabs`, `id`, and `active`.
#[must_use]
pub(crate) fn fragment(tabs: &[Tab<'_>], id: &str, active: usize) -> String {
    debug_assert!(!tabs.is_empty(), "tab view requires at least one tab");
    debug_assert!(active < tabs.len(), "active tab index out of range");
    debug_assert!(valid_id(id), "fragment id must be validated: `{id}`");
    debug_assert!(
        !CSS.to_ascii_lowercase().contains("</style"),
        "CSS would end its style element"
    );
    debug_assert!(
        !SCRIPT.to_ascii_lowercase().contains("</script"),
        "script would end its script element"
    );
    let host_id_json = view_common::json::to_script_json(id);
    let script = SCRIPT.trim_end();
    html! {
        div id=(id) class="ledare-view tab-view" style="display:block" {
            template shadowrootmode="open" {
                style { (PreEscaped(CSS)) }
                div.shell {
                    div.tab-bar role="tablist" aria-label="Views" {
                        @for (index, tab) in tabs.iter().enumerate() {
                            @let selected = index == active;
                            @let label = view_common::html::escape_safe_text(tab.title);
                            @let tab_id = format!("tab-{index}");
                            @let panel_id = format!("panel-{index}");
                            button.tab id=(tab_id) type="button" role="tab"
                                data-tab=(index)
                                aria-selected=(if selected { "true" } else { "false" })
                                aria-controls=(panel_id)
                                tabindex=(if selected { "0" } else { "-1" }) {
                                span.tab-label { (PreEscaped(label)) }
                            }
                        }
                        span.tab-rail aria-hidden="true" {}
                    }
                    div.tab-stage {
                        @for index in 0..tabs.len() {
                            @let selected = index == active;
                            @let tab_id = format!("tab-{index}");
                            @let panel_id = format!("panel-{index}");
                            div.tab-panel id=(panel_id) role="tabpanel"
                                data-tab=(index)
                                aria-labelledby=(tab_id)
                                tabindex="0"
                                hidden[!selected] {
                                slot name=(panel_id) {}
                            }
                        }
                    }
                }
            }
            @for (index, tab) in tabs.iter().enumerate() {
                @let selected = index == active;
                @let slot_name = format!("panel-{index}");
                div slot=(slot_name) class="tab-pane"
                    data-tab=(index)
                    hidden[!selected] {
                    (PreEscaped(tab.fragment))
                }
            }
            script {
                (PreEscaped("(function(__ledareHost,__ledareHostId){"))
                (PreEscaped(script))
                (PreEscaped("\n})(this&&this.nodeType===1?this:null,"))
                (PreEscaped(&host_id_json))
                (PreEscaped(");"))
            }
        }
    }
    .into_string()
}

/// Wraps `fragment` in a standalone HTML5 page titled `title` and supplies
/// Alpine once after the fragment via [`view_common::html::page_with_alpine`].
/// The page reserves its scrollbar's room, as the spec view's own page does,
/// whose figures it may hold.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    let reserved = format!("<style>html{{scrollbar-gutter:stable}}</style>{fragment}");
    view_common::html::page_with_alpine(title, &reserved)
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
