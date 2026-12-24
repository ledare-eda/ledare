// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! HTML generation for the layout view using `maud` and [`view_common::html`]:
//! one self-contained Declarative Shadow DOM fragment (combining shared
//! [`view_common::html::CHROME_CSS`] with `layout_view.css`) and a standalone
//! page wrapper that embeds Alpine once after the fragment.
//!
//! The Canvas 2D stage, zoom/pan/fit controls, coordinate readout, and mode
//! switcher run in plain script so headless PNG rendering and hosts without
//! Alpine still draw and navigate the layout. The interactive chrome (the
//! sidebar's tabs and lists, 2-column inspector, compact swatch tooltip, and
//! `ledare:select` cross-probing) waits in a `<template class="chrome">` inside
//! the Shadow Root that the script mounts once Alpine is available.

use std::path::Path;

use maud::{Markup, PreEscaped, html};

/// Esbuild-bundled inline browser IIFE script that draws Logical /
/// Proportional / Mask Canvas 2D scenes, animates morphs, renders margin
/// headers, vias, constraint overlays, and mounts the Alpine chrome.
pub const SCRIPT: &str = include_str!(env!("LAYOUT_VIEW_SCRIPT"));

/// Layout-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`].
pub const CSS: &str = include_str!("layout_view.css");

/// Alpine's self-contained build for a standalone page (`ledare/view/common/alpine`).
pub const ALPINE: &str = view_common::html::ALPINE;

/// The layout view's root element id and height override.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub id: Option<String>,
    /// Explicit height in CSS pixels. Otherwise standalone browser pages
    /// fill the viewport, and inline views use [`crate::DEFAULT_HEIGHT`].
    pub height: Option<u32>,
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

/// Declarative Alpine template for the sidebar's tabs and lists, 2-column
/// inspector, and compact swatch tooltip, mounted once Alpine is ready on the
/// host page.
///
/// A list's rows form a tree beside the stage: a row with rows under it
/// carries a chevron (`.pg-toggle`) before it, a row without one keeps the
/// chevron's column (`.tree-leaf`), and each row is indented by its depth
/// (`--depth`), with a guide line down each of its ancestors' columns. `.open`
/// on `.sidebar` shows the list where it is a drawer under the tabs.
///
/// `.sidebar` precedes `.inspector` in DOM order (grid areas preserve the
/// visual layout at both wide and compact widths) so sequential Tab flows from
/// the toolbar through the sidebar tabs and list before reaching pinned
/// inspector controls (`net-jump` chips and `Unpin (Esc)`).
fn chrome_template() -> Markup {
    html! {
        template.chrome {
            div.chrome x-data="$el.ledareLayoutChrome()" {
                div.sidebar x-bind:class="{ open: panelShown }" {
                    div.tabs role="tablist" aria-label="Layout panels"
                        x-on:keydown="onTabsKey($event)" {
                        template x-for="tab in tabs" x-bind:key="tab.id" {
                            button.tab type="button" role="tab"
                                x-bind:data-tab="tab.id"
                                x-bind:aria-selected="tabSelected(tab.id)"
                                x-bind:tabindex="tabTabIndex(tab.id)"
                                x-bind:class="{ active: tabActive(tab.id), hidden: tab.hidden }"
                                x-text="tab.label"
                                x-on:click="onTabClick(tab.id)" {}
                        }
                    }
                    ul.panel
                        x-on:keydown="onPanelKey($event)"
                        x-on:mouseleave="onPanelLeave()"
                        x-on:scroll="hideTip()" {
                        template x-for="entry in (activeTab === 'layers' ? layerEntries : [])" x-bind:key="entry.key" {
                            li x-bind:class="entry.groupHeading ? 'layer-group' : (entry.grouped ? 'layer-member' : '')" {
                                template x-if="entry.groupHeading" {
                                    span x-text="entry.label" {}
                                }
                                template x-if="!entry.groupHeading" {
                                    label.layer-row
                                        x-bind:class="{ empty: entry.layer.empty, hidden: entry.layer.empty || !isLayerVisible(entry.index) }"
                                        x-bind:title="compact ? null : entry.tipLabel"
                                        x-on:mousedown="$event.preventDefault()"
                                        x-on:click="onLayerClick($event, $el)"
                                        x-on:mouseenter="onLayerEnter($el, entry.index)"
                                        x-on:mouseleave="onLayerLeave($el, entry.index)" {
                                        input type="checkbox"
                                            x-bind:data-layer-index="entry.index"
                                            x-bind:aria-label="entry.tipLabel"
                                            x-bind:checked="isLayerVisible(entry.index) && !entry.layer.empty"
                                            x-bind:disabled="entry.layer.empty"
                                            x-bind:tabindex="layerTabIndex(entry)"
                                            x-on:change="onLayerChange($event, $el.parentElement, entry.index)"
                                            x-on:focus="onLayerFocus($event.target, $el.parentElement, entry.index)"
                                            x-on:blur="onLayerBlur($el.parentElement, entry.index)";
                                        span.swatch x-effect="mountSwatch($el, entry.swatchKey, entry.layer)" {}
                                        span.name x-text="entry.layer.name" {}
                                        template x-if="entry.layer.empty" {
                                            span.empty-tag { "empty" }
                                        }
                                    }
                                }
                            }
                        }
                        template x-for="item in (activeTab === 'layers' ? [] : listItems)" x-bind:key="item.key" {
                            li x-bind:class="{ 'tree-row': item.tree, 'tree-parent': item.isGroup, 'port-nested': item.nested, 'port-group-row': item.isGroup, 'iface-section': item.sectionHeading }"
                                x-bind:style="{ '--depth': item.depth || 0 }" {
                                template x-if="item.sectionHeading" {
                                    span x-text="item.mainText" {}
                                }
                                template x-if="!item.sectionHeading && item.isGroup" {
                                    button.pg-toggle type="button"
                                        tabindex="-1"
                                        x-bind:data-toggle-group="item.groupKey || item.mainText"
                                        x-bind:aria-label="'Toggle group ' + item.mainText"
                                        x-bind:aria-expanded="String(!item.collapsed)"
                                        x-on:click="togglePortGroup(item.groupKey || item.mainText)" {}
                                }
                                template x-if="item.tree && !item.isGroup" {
                                    span.tree-leaf aria-hidden="true" {}
                                }
                                template x-if="!item.sectionHeading" {
                                    button.row-btn type="button"
                                        x-bind:data-kind="item.kind"
                                        x-bind:data-index="item.index"
                                        x-bind:data-sel-occ="item.sel ? item.sel.occurrencePath : null"
                                        x-bind:data-sel-kind="item.sel ? item.sel.resourceKind : null"
                                        x-bind:data-sel-key="item.sel ? item.sel.publicKey : null"
                                        x-bind:aria-pressed="itemPressed(item)"
                                        x-bind:tabindex="itemTabIndex(item)"
                                        x-bind:class="rowBtnClass(item)"
                                        x-bind:title="item.title"
                                        x-on:focus="onItemFocus(item)"
                                        x-on:mouseenter="onItemEnter(item)"
                                        x-on:mouseleave="onItemLeave(item)"
                                        x-on:click="onItemClick(item)" {
                                        template x-if="item.dotColor" {
                                            span.dot x-bind:style="{ background: item.dotColor }" {}
                                        }
                                        template x-if="item.badge" {
                                            span.pill x-bind:class="item.badgeClass" x-bind:title="item.badgeTitle || null" x-text="item.badge" {}
                                        }
                                        span.main-lbl x-text="item.mainText" {}
                                        template x-if="item.subText" {
                                            span.sub x-bind:class="{ 'missing-pin': item.missing }" x-text="item.subText" {}
                                        }
                                        template x-if="item.statusBadge" {
                                            span.st-pill x-bind:class="item.statusClass" x-text="item.statusBadge" {}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div.inspector aria-live="polite" {
                    div.head {
                        span.title x-text="insp.title" {}
                        template x-for="(tag, ti) in insp.tags" x-bind:key="ti" {
                            span.tag x-text="tag" {}
                        }
                        template x-if="insp.netChips.length > 0" {
                            span.net-chips {
                                template x-for="chip in insp.netChips" x-bind:key="chip.index" {
                                    button.net-jump type="button"
                                        x-bind:title="'Jump to net ' + chip.name"
                                        x-text="chip.name"
                                        x-on:click="jumpNet(chip.index)" {}
                                }
                            }
                        }
                        template x-if="insp.loc" {
                            span.loc x-text="insp.loc" {}
                        }
                        template x-if="insp.pinned" {
                            button.unpin type="button" x-on:click="unpin()" { "Unpin (Esc)" }
                        }
                    }
                    template x-if="insp.iconKey.length > 0" {
                        div.icon-key {
                            template x-for="item in insp.iconKey" x-bind:key="item.key" {
                                span x-effect="mountIconKey($el, item)" {}
                            }
                        }
                    }
                    template x-if="insp.cols" {
                        div.cols {
                            div {
                                div.col-k x-text="insp.cols.leftTitle || 'Held by'" {}
                                ul {
                                    template x-for="(item, hi) in insp.cols.heldBy" x-bind:key="hi" {
                                        li x-effect="mountFormatted($el, item)" {}
                                    }
                                }
                            }
                            div {
                                div.col-k x-text="insp.cols.rightTitle || 'Left open'" {}
                                ul {
                                    template x-for="(item, oi) in insp.cols.leftOpen" x-bind:key="oi" {
                                        li x-effect="mountFormatted($el, item)" {}
                                    }
                                }
                            }
                        }
                    }
                    template x-if="insp.desc" {
                        div.desc x-effect="mountFormatted($el, insp.desc)" {}
                    }
                    template x-if="insp.why" {
                        div.why x-effect="mountFormatted($el, insp.why)" {}
                    }
                }
                div.swatch-tip role="tooltip"
                    x-bind:class="{ visible: tip.visible && compact, hidden: tip.dimmed }"
                    x-bind:aria-hidden="tip.visible && compact ? 'false' : 'true'"
                    x-bind:style="{ left: tip.left + 'px', top: tip.top + 'px' }" {
                    template x-if="tip.visible && compact" {
                        span.tip-name x-text="tip.name" {}
                    }
                    template x-if="tip.visible && compact && tip.tag" {
                        span.tip-tag x-text="tip.tag" {}
                    }
                }
            }
        }
    }
}

/// Renders the self-contained layout view fragment with Declarative Shadow DOM
/// style encapsulation and zero globals.
#[must_use]
pub fn fragment(
    json: &str,
    id: &str,
    probe_group: &str,
    height: u32,
    fixed_height: bool,
) -> String {
    // Each entry names what it explains (`data-legend`): the script shows the
    // entries that the view's scenes hold and hides the rest.
    let legend_html = concat!(
        "<span data-legend=\"anchored\"><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"currentColor\"/></svg>anchored</span>",
        "<span data-legend=\"slot\"><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/><path d=\"M6 2.6 A3.4 3.4 0 0 0 6 9.4 Z\" fill=\"currentColor\"/></svg>slot</span>",
        "<span data-legend=\"free\"><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/></svg>free</span>",
        "<span data-legend=\"via\"><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>via</span>",
        "<span data-legend=\"free-via\"><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\" stroke-dasharray=\"2 1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>free via</span>",
        "<span data-legend=\"hard\"><i class=\"sw sw-hard\"></i>hard limit</span>",
        "<span data-legend=\"nbr\"><i class=\"sw sw-nbr\"></i>order only</span>",
        "<span data-legend=\"list\"><i class=\"sw sw-list\"></i>list</span>",
        "<span data-legend=\"unord\"><i class=\"sw sw-unord\"></i>unordered</span>",
        "<span data-legend=\"sym\"><i class=\"sw sw-sym\"></i>symmetry</span>",
        "<span data-legend=\"cuts\">· 1-cut / ·· 2×X / : 2×Y</span>",
        "<span data-legend=\"attach\"><i class=\"sw sw-attach\"></i>attachment</span>"
    );
    let interface_legend_html = concat!(
        "<span data-legend=\"abut\"><i class=\"sw sw-abut\"></i>abut edge</span>",
        "<span data-legend=\"landmark\"><i class=\"sw sw-landmark\"></i>landmark</span>",
        "<span data-legend=\"offer\"><i class=\"sw sw-offer\"></i>reaches</span>",
        "<span data-legend=\"cont\"><i class=\"sw sw-cont\"></i>continuable →</span>",
        "<span data-legend=\"opt\"><i class=\"sw sw-opt\"></i>optional pin</span>",
        "<span data-legend=\"incidental\"><i class=\"sw sw-incidental\"></i>incidental</span>",
        "<span data-legend=\"attach\"><i class=\"sw sw-attach\"></i>attachment</span>",
        "<span data-legend=\"viol\"><i class=\"sw sw-viol\"></i>violated</span>"
    );
    let shadow_body = html! {
        div.bar {
            div.seg.mode {
                // In the order of their keys (1 to 4), the three modes that
                // share a camera side by side.
                button.mode-logical.active type="button" data-mode="logical" { "Logical" }
                button.mode-prop type="button" data-mode="prop" { "Proportional" }
                button.mode-mask type="button" data-mode="mask" { "Mask" }
                button.mode-interface.hidden type="button" data-mode="interface" { "Interface" }
            }
            (view_common::html::zoom_controls())
            // The pointer's coordinates before the title, so that the title
            // stays at the bar's end as they come and go.
            div.meta {
                span.readout {}
                span.badge.title-badge {}
            }
        }
        div.body {
            div.frame {
                canvas {}
                div.decl-banner hidden {}
                div.scroller {
                    div.spacer {}
                }
            }
            div.legend {
                span.legend-routing { (PreEscaped(legend_html)) }
                span.legend-interface { (PreEscaped(interface_legend_html)) }
            }
            (chrome_template())
        }
    };
    // Omit `tabindex` on the shadow host (matching `signoff_view` and
    // `bench_view`): setting `tabindex="-1"` on a shadow host excludes its
    // shadow tree from sequential Tab navigation in Chromium. Programmatic
    // focus for pointer clicks on the canvas targets `.shell` inside the shadow
    // root (`tabindex="-1"`), which keeps `ownsKeyEvent` scoping intact.
    view_common::html::shadow_fragment_hosted_with_light(
        id,
        "layout-view",
        probe_group,
        &format!("display:block;height:{height}px"),
        None,
        fixed_height,
        CSS,
        shadow_body,
        json,
        None,
        Some(SCRIPT),
    )
}

/// A whole page with the fragment and Alpine. When `fill_viewport` is set,
/// the view fills the browser viewport and retains its inline height in T3 Code.
#[must_use]
pub fn page(title: &str, fragment: &str, fill_viewport: bool) -> String {
    view_common::html::viewer_page(title, fragment, fill_viewport)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ALPINE, CSS, SCRIPT, default_id, valid_id};

    #[test]
    fn script_css_and_alpine_hold_no_closing_tags_or_html_comments() {
        assert!(!SCRIPT.to_ascii_lowercase().contains("</script"));
        assert!(!SCRIPT.contains("<!--"));
        assert!(!CSS.to_ascii_lowercase().contains("</style"));
        assert!(!ALPINE.contains("</script"));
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
