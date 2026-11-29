// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! HTML rendering for Ledare's Parameters & Requirements view using `maud`,
//! [`view_common::html`], [`view_fold::FOLD_CSS`], and
//! [`code_view::html::SYNTAX_CSS`].
//!
//! Produces one self-contained Declarative Shadow DOM fragment holding a
//! declarative Alpine.js live template (`<template class="live">`) with inline
//! fold drawers (Option 1), base-vs-variant Diff tab, and Arborium-highlighted
//! `.txtpb` tab.

use maud::{Markup, PreEscaped, html};

use crate::model::{MessageSectionModel, PageModel, RawFileModel};

/// Esbuild-bundled inline browser IIFE script for the parameters view.
pub const SCRIPT: &str = include_str!(env!("PARAMETERS_VIEW_SCRIPT"));

/// Parameters-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`], [`view_fold::FOLD_CSS`],
/// [`view_common::html::TIP_CSS`], and [`code_view::html::SYNTAX_CSS`].
pub const STYLE: &str = include_str!("parameters_view.css");

/// Fragment rendering options.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    /// Explicit HTML/CSS root element id; derived from content hash when `None`.
    pub id: Option<String>,
    /// Explicit viewport height in CSS pixels; `None` sizes naturally to content.
    pub height: Option<u32>,
    /// Cross-probing group override; defaults to `"<block_label>@<pdk>"`.
    pub probe_group: Option<String>,
}

/// Deterministic root id derived from `name`, `pdk`, and a content `digest`.
#[must_use]
pub fn default_id(name: &str, pdk: &str, digest: &str) -> String {
    view_common::html::default_id("parameters-view", &format!("{name}-{pdk}"), digest)
}

/// Length-framed SHA-256 hex digest over `parts`.
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
    view_common::html::digest(parts)
}

/// Validates a CSS/HTML identifier.
#[must_use]
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// Wraps `fragment` in a standalone HTML5 page embedding Alpine once after the
/// fragment.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page_with_alpine(title, fragment)
}

fn chev_svg() -> Markup {
    html! {
        svg.chev-icon width="7" height="7" viewBox="0 0 7 7" aria-hidden="true" {
            path d="M2.25 1L4.75 3.5L2.25 6" {}
        }
    }
}

fn summary_tri_svg() -> Markup {
    html! {
        svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
            path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
        }
    }
}

/// Renders the complete Declarative Shadow DOM fragment for `model`.
#[must_use]
pub fn fragment(model: &PageModel, id: &str, options: &Options) -> String {
    let extra_css = format!(
        "{}\n{}\n{}\n{STYLE}",
        view_fold::FOLD_CSS,
        view_common::html::TIP_CSS,
        code_view::html::SYNTAX_CSS,
    );
    let host_style = match options.height {
        Some(px) => format!("display:block;height:{px}px"),
        None => "display:block".to_owned(),
    };
    let json = view_common::json::to_script_json(model);
    view_common::html::shadow_fragment_hosted(
        id,
        "parameters-view",
        &model.probe_group,
        &host_style,
        None,
        &extra_css,
        live(model),
        &json,
        Some(SCRIPT),
    )
}

fn max_child_depth(sec: &MessageSectionModel) -> usize {
    sec.children
        .iter()
        .map(|c| 1 + max_child_depth(&c.body))
        .max()
        .unwrap_or(0)
}

/// Renders one Arborium syntax-highlighted `.txtpb` code card for the live
/// `.txtpb` tab with zero `innerHTML`.
fn render_raw_file(rf: &RawFileModel) -> Markup {
    let title = view_common::html::escape_safe_text(&rf.title);
    let subtitle = view_common::html::escape_safe_text(&rf.subtitle);
    html! {
        div.panel {
            div.panel-head {
                span { (PreEscaped(title)) }
                span.sub { (PreEscaped(subtitle)) }
                span.type-pill { (rf.line_count) " lines" }
            }
            div.code-grid style=(format!("--pv-digits:{}", rf.digits)) {
                div.code-gutter aria-hidden="true" {
                    @for idx in 1..=rf.line_count {
                        span.ln data-line=(idx) {}
                    }
                }
                pre.code {
                    code {
                        @for (i, line) in rf.highlighted_lines.iter().enumerate() {
                            @if i > 0 { "\n" }
                            (PreEscaped(line))
                        }
                    }
                }
            }
        }
    }
}

/// Declarative Alpine.js live template mounted into the Shadow Root once
/// Alpine initializes.
#[must_use]
pub fn live(model: &PageModel) -> Markup {
    let max_depth = max_child_depth(&model.parameters)
        .max(model.requirements.as_ref().map_or(0, max_child_depth));
    html! {
        template.live {
            div.pv-root x-bind:aria-label="label" x-data="$el.ledareParametersView()"
                x-on:click="onClick($event)"
                x-on:keydown="onKey($event)"
                x-on:mousemove="onHover($event)"
                x-on:mouseleave="onUnhover()" {
                div.bar {
                    template x-if="tabs.length > 1" {
                        div.seg.mode role="tablist" aria-label="View mode" {
                            template x-for="t in tabs" x-bind:key="t.id" {
                                button type="button" role="tab"
                                    x-bind:id="'pv-tab-' + t.id"
                                    x-bind:aria-controls="'pv-panel-' + t.id"
                                    x-bind:tabindex="tabTabIndex(t.id)"
                                    x-bind:data-tab="t.id"
                                    x-bind:class="{ active: isTab(t.id) }"
                                    x-bind:aria-selected="tabSelected(t.id)"
                                    x-on:click="setTab(t.id)"
                                    x-on:keydown="onTabKey(t.id, $event)" {
                                    template x-if="t.has_dot" {
                                        span.delta-dot aria-hidden="true" {}
                                    }
                                    span x-text="t.label" {}
                                }
                            }
                        }
                    }
                    div.meta {
                        template x-if="variantReadout" {
                            span.readout.variant-ref x-text="variantReadout" {}
                        }
                        span.badge x-text="badge" {}
                    }
                }

                // Tab 1: Overview
                div.pv-stack id="pv-panel-overview" role="tabpanel" tabindex="0" aria-labelledby="pv-tab-overview" data-panel="overview" x-show="isTab('overview')" {
                    template x-if="parameters" {
                        (live_message_section("parameters", false, 0, max_depth))
                    }
                    template x-if="requirements" {
                        (live_message_section("requirements", true, 0, max_depth))
                    }
                }

                // Tab 2: Diff vs <base>
                template x-if="variantOf" {
                    div.pv-stack id="pv-panel-diff" role="tabpanel" tabindex="0" aria-labelledby="pv-tab-diff" data-panel="diff" x-show="isTab('diff')" {
                        div.panel {
                            div.panel-head {
                                span {
                                    "Changes over "
                                    code x-text="variantOf" {}
                                }
                                span.sub x-text="diffSummary" {}
                            }
                            template x-if="diffs.length === 0" {
                                div.empty-note style="border:0;border-radius:0" {
                                    "No parameter or requirement values differ from "
                                    code x-text="variantOf" {}
                                    "."
                                }
                            }
                            template x-for="d in diffs" x-bind:key="d.id" {
                                div.diff-item {
                                    div.diff-top {
                                        span.tag.dim x-text="d.section" {}
                                        span.diff-name x-text="d.name" {}
                                        span.diff-old x-text="d.old_text" {}
                                        span { "\u{2192}" }
                                        span.diff-new x-text="d.new_text" {}
                                        span.diff-tags {
                                            span.tag.variant x-text="d.origin_label" {}
                                            template x-if="d.variant_api" {
                                                span.tag.dim { "variant API" }
                                            }
                                        }
                                    }
                                    template x-if="d.doc" {
                                        div.diff-doc x-text="d.doc" {}
                                    }
                                    template x-if="d.note" {
                                        div.diff-note x-text="d.note" {}
                                    }
                                }
                            }
                        }
                    }
                }

                // Tab 3: Syntax-highlighted canonical .txtpb (rendered server-side by maud)
                @if !model.raw_files.is_empty() {
                    div.pv-stack id="pv-panel-raw" role="tabpanel" tabindex="0" aria-labelledby="pv-tab-raw" data-panel="raw" x-show="isTab('raw')" {
                        @for rf in &model.raw_files {
                            (render_raw_file(rf))
                        }
                    }
                }

                div.tip x-text="tip.text" x-bind:style="tipStyle()" {}
            }
        }
    }
}

/// Shared sliding `.dwrap` -> `.dbox` drawer wrapper with header, diff banner,
/// docstring, and caller-supplied `extra_body`.
fn live_detail_drawer(
    detail_expr: &str,
    id_expr: &str,
    show_name: bool,
    extra_body: Markup,
) -> Markup {
    html! {
        div.dwrap.shut x-bind:data-field=(id_expr) x-effect=(format!("slideDrawer($el, {id_expr})")) {
            div.dbox {
                template x-if=(format!("isOpen({id_expr})")) {
                    div.dbody {
                        div.dbox-head {
                            @if show_name {
                                span.dbox-name x-text=(format!("{detail_expr}.name")) {}
                            }
                            span.dbox-type x-text=(format!("{detail_expr}.type_name")) {}
                            template x-for=(format!("(fl, fi) in {detail_expr}.flags")) x-bind:key="fi" {
                                span.tag.dim x-text="fl" {}
                            }
                            template x-if=(format!("{detail_expr}.location")) {
                                span.dbox-loc x-text=(format!("{detail_expr}.location")) {}
                            }
                        }
                        template x-if=(format!("{detail_expr}.changed")) {
                            div.dbox-diff {
                                strong x-text=(format!("{detail_expr}.diff_heading")) {}
                                span.old x-text=(format!("{detail_expr}.diff_old")) {}
                                span { "\u{2192}" }
                                span.new x-text=(format!("{detail_expr}.diff_new")) {}
                            }
                        }
                        template x-if=(format!("{detail_expr}.doc")) {
                            p.dbox-doc x-text=(format!("{detail_expr}.doc")) {}
                        }
                        (extra_body)
                    }
                }
            }
        }
    }
}

/// Renders the inline `.dbox` detail drawer for a standard parameter or
/// requirement row (derived metrics, schematic cross-probe chips, and raw
/// textproto).
fn live_detail_box(detail_expr: &str, id_expr: &str, show_name: bool) -> Markup {
    let extra = html! {
        template x-if=(format!("{detail_expr}.derived")) {
            div.dbox-derived x-text=(format!("{detail_expr}.derived")) {}
        }
        template x-if=(format!("{detail_expr}.probe_targets.length > 0")) {
            div.dbox-parts {
                span { "Schematic:" }
                template x-for=(format!("(pt, pi) in {detail_expr}.probe_targets")) x-bind:key="pi" {
                    button.part-chip type="button"
                        x-text="pt.name"
                        x-on:click="probeTarget(pt, $event)" {}
                }
            }
        }
        template x-if=(format!("{detail_expr}.diff_old_raw")) {
            div.dbox-raw.dbox-raw-old {
                span.dbox-raw-label { "Base" }
                span x-text=(format!("{detail_expr}.diff_old_raw")) {}
            }
        }
        template x-if=(format!("{detail_expr}.raw_text")) {
            div.dbox-raw x-text=(format!("{detail_expr}.raw_text")) {}
        }
    };
    live_detail_drawer(detail_expr, id_expr, show_name, extra)
}

fn live_waiver_entries(w_var: &str) -> Markup {
    html! {
        div {
            template x-for=(format!("we in {w_var}.entries")) x-bind:key="we.id" {
                div.waiver-entry {
                    div.waiver-entry-head {
                        template x-for="(tg, ti) in we.targets" x-bind:key="ti" {
                            span.chip x-text="tg" {}
                        }
                        template x-if="we.targets.length === 0" {
                            span.tag x-text="we.targets_fallback" {}
                        }
                        template x-if="we.scope_pill" {
                            span.tag.dim x-text="we.scope_pill" {}
                        }
                    }
                    template x-if="we.why" {
                        p.waiver-entry-why x-text="we.why" {}
                    }
                    template x-if="we.at_vias.length > 0" {
                        div.via-chips {
                            template x-for="(via, vi) in visibleVias(we)" x-bind:key="vi" {
                                span.via-chip x-text="via" {}
                            }
                            template x-if="hasHiddenVias(we)" {
                                button.show-vias type="button"
                                    x-text="viasToggleLabel(we)"
                                    x-on:click="toggleVias(we.id, $event)" {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders one `MessageSectionModel` reactively for Alpine, recursing across
/// every collected child block level up to `max_depth`.
fn live_message_section(sec: &str, spaced: bool, depth: usize, max_depth: usize) -> Markup {
    let has_opt = format!("{sec}.options.length > 0");
    let has_ls = format!("({sec}.edge_pins.length > 0 || {sec}.waivers.length > 0)");
    let lt = format!("{sec}.lifetime");
    let r_var = format!("r{depth}");
    let q_var = format!("q{depth}");
    let ch_var = format!("ch{depth}");
    let u_var = format!("u{depth}");
    html! {
        div.pv-stack {
            @if depth == 0 {
                div class=(if spaced { "sec-label spaced" } else { "sec-label" }) {
                    span x-text=(format!("{sec}.heading")) {}
                    template x-if=(format!("{sec}.heading_hint")) {
                        span.sec-hint x-text=(format!("{sec}.heading_hint")) {}
                    }
                    template x-if=(format!("{sec}.short_name")) {
                        code x-text=(format!("{sec}.short_name")) {}
                    }
                    template x-if=(format!("{sec}.proto_file")) {
                        span.sec-proto x-text=(format!("{sec}.proto_file")) {}
                    }
                }
            }

            template x-if=(format!("{sec}.is_empty_message")) {
                div.empty-note x-text=(format!("{sec}.empty_note")) {}
            }

            // 1. MosfetSize matrix
            template x-if=(format!("{sec}.mosfets.length > 0")) {
                div.panel {
                    div.panel-head {
                        span { "Transistor sizes" }
                        span.sub x-text=(format!("{sec}.mosfet_sub")) {}
                        span.legend-mini {
                            template x-if=(format!("{sec}.has_mosfet_polarity")) {
                                span { i.sw.nmos {} "NMOS" }
                            }
                            template x-if=(format!("{sec}.has_mosfet_polarity")) {
                                span { i.sw.pmos {} "PMOS" }
                            }
                            span.type-pill { "ledare.MosfetSize" }
                        }
                    }
                    div.mos-scroll {
                        table.mos {
                            colgroup {
                                col.c-chev; col.c-role; col.c-w; col.c-l;
                                col.c-nf; col.c-m; col.c-weff; col.c-wl; col.c-bar;
                            }
                            thead {
                                tr {
                                    th {}
                                    th.th-role x-text=(format!("{sec}.has_mosfet_polarity ? 'Field / Parts' : 'Field'")) {}
                                    th { "W" }
                                    th { "L" }
                                    th { "nf" }
                                    th { "m" }
                                    th { "W_eff" }
                                    th { "W_eff/L" }
                                    th { "Relative W_eff" }
                                }
                            }
                            template x-for=(format!("{r_var} in {sec}.mosfets")) x-bind:key=(format!("{r_var}.id")) {
                                tbody {
                                    tr.mrow.pv-row
                                        x-bind:data-field=(format!("{r_var}.id"))
                                        x-bind:class=(format!("{{ 'is-open': isOpen({r_var}.id), changed: {r_var}.changed }}"))
                                        x-on:click=(format!("toggle({r_var}.id, $event)")) {
                                        td.td-chev {
                                            button.pv-disc type="button"
                                                x-bind:aria-expanded=(format!("expandedAttr({r_var}.id)"))
                                                x-bind:aria-label=(format!("{r_var}.name")) {
                                                (chev_svg())
                                            }
                                        }
                                        td.td-role {
                                            template x-if=(format!("{r_var}.pol_letter")) {
                                                span x-bind:class=(format!("'pol ' + {r_var}.pol_class"))
                                                    x-text=(format!("{r_var}.pol_letter")) {}
                                            }
                                            span.pname x-text=(format!("{r_var}.name")) {}
                                            template x-if=(format!("{r_var}.parts_text")) {
                                                span.parts x-text=(format!("{r_var}.parts_text")) {}
                                            }
                                        }
                                        td x-text=(format!("{r_var}.w_text")) {}
                                        td x-text=(format!("{r_var}.l_text")) {}
                                        td x-bind:class=(format!("{r_var}.nf_dim ? 'dim-num' : 'bold-num'"))
                                            x-text=(format!("{r_var}.nf")) {}
                                        td x-bind:class=(format!("{r_var}.m_dim ? 'dim-num' : 'bold-num'"))
                                            x-text=(format!("{r_var}.m")) {}
                                        td.bold-num x-text=(format!("{r_var}.w_eff_text")) {}
                                        td x-text=(format!("{r_var}.wl_text")) {}
                                        td {
                                            div.bar-track {
                                                div x-bind:class=(format!("'bar-fill ' + {r_var}.bar_class"))
                                                    x-bind:style=(format!("{{ width: {r_var}.bar_pct }}")) {}
                                            }
                                        }
                                    }
                                    tr.drow x-bind:data-field=(format!("{r_var}.id")) {
                                        td colspan="9" {
                                            (live_detail_box(&format!("{r_var}.detail"), &format!("{r_var}.id"), false))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 2. Lifetime strip
            template x-if=(format!("{lt}")) {
                div.lifetime-panel {
                    div.lifetime-row.pv-row
                        x-bind:data-field=(format!("{lt}.id"))
                        x-bind:class=(format!("{{ 'is-open': isOpen({lt}.id), changed: {lt}.changed }}"))
                        x-on:click=(format!("toggle({lt}.id, $event)")) {
                        button.pv-disc type="button"
                            x-bind:aria-expanded=(format!("expandedAttr({lt}.id)"))
                            x-bind:aria-label=(format!("{lt}.name")) {
                            (chev_svg())
                        }
                        div.lt-group {
                            span.lt-k { "Lifetime" }
                            span.lt-v x-text=(format!("{lt}.temp_text")) {}
                        }
                        div.lt-group {
                            span.lt-k { "Supplies" }
                            span.scale-chips x-bind:data-tip=(format!("{lt}.supply_note || null")) {
                                template x-for=(format!("(sc, si) in {lt}.scales")) x-bind:key="si" {
                                    span.scale-chip x-bind:class="{ nom: sc.is_nominal }" {
                                        span x-text="sc.scale_text" {}
                                        template x-if="sc.voltage_text" {
                                            span.scale-v x-text="sc.voltage_text" {}
                                        }
                                    }
                                }
                            }
                        }
                        div.lt-meta {
                            template x-if=(format!("{lt}.origin_badge")) {
                                span x-bind:class=(format!("{lt}.origin_class ? 'tag ' + {lt}.origin_class : 'tag'"))
                                    x-text=(format!("{lt}.origin_badge")) {}
                            }
                            span.tag.dim { "ledare.Lifetime" }
                        }
                    }
                    (live_detail_box(&format!("{lt}.detail"), &format!("{lt}.id"), false))
                }
            }

            // 3. 2-column Quantities grid with CSS-ordered full-width inline drawers
            template x-if=(format!("{sec}.quantities.length > 0")) {
                div.panel {
                    div.panel-head {
                        span { "Quantities" }
                        span.sub x-text=(format!("{sec}.quantities_sub")) {}
                        span.type-pill { "ledare.Quantity" }
                    }
                    div.req-grid {
                        template x-for=(format!("{q_var} in {sec}.quantities")) x-bind:key=(format!("{q_var}.id")) {
                            div.req-cell.pv-row
                                data-mord="1"
                                x-bind:style=(format!("{q_var}.cell_style"))
                                x-bind:data-field=(format!("{q_var}.id"))
                                x-bind:class=(format!("{{ 'first-row': {q_var}.first_row, 'col-r': {q_var}.is_right, 'is-open': isOpen({q_var}.id), changed: {q_var}.changed }}"))
                                x-on:click=(format!("toggle({q_var}.id, $event)")) {
                                button.pv-disc type="button"
                                    x-bind:aria-expanded=(format!("expandedAttr({q_var}.id)"))
                                    x-bind:aria-label=(format!("{q_var}.name")) {
                                    (chev_svg())
                                }
                                span.kv-name x-bind:title=(format!("{q_var}.name")) x-text=(format!("{q_var}.name")) {}
                                template x-if=(format!("{q_var}.old_value_text")) {
                                    span.kv-old x-text=(format!("{q_var}.old_value_text")) {}
                                }
                                span.kv-val x-text=(format!("{q_var}.value_text")) {}
                                template x-if=(format!("{q_var}.origin_badge")) {
                                    span x-bind:class=(format!("{q_var}.origin_class ? 'tag ' + {q_var}.origin_class : 'tag'"))
                                        x-text=(format!("{q_var}.origin_badge")) {}
                                }
                            }
                        }
                        template x-for=(format!("{q_var} in {sec}.quantities")) x-bind:key=(format!("'d:' + {q_var}.id")) {
                            div.req-drawer
                                data-mord="1"
                                x-bind:style=(format!("{q_var}.drawer_style")) {
                                (live_detail_box(&format!("{q_var}.detail"), &format!("{q_var}.id"), true))
                            }
                        }
                    }
                }
            }

            // 4. Companion panels: Options (Lengths / Ratios / Match / Scalars)
            //    and Pins & Layout State (EdgePin + Waivers) — 2-col when both exist.
            template x-if=(format!("{has_opt} && {has_ls}")) {
                div.grid-2 {
                    (live_options_panel(sec, depth))
                    (live_layout_state_panel(sec, depth))
                }
            }
            template x-if=(format!("{has_opt} && !({has_ls})")) {
                (live_options_panel(sec, depth))
            }
            template x-if=(format!("!({has_opt}) && {has_ls}")) {
                (live_layout_state_panel(sec, depth))
            }

            // 5. Recursive Child Blocks (every collected depth)
            @if depth < max_depth {
                template x-if=(format!("{sec}.children.length > 0")) {
                    div.child-grid
                        x-bind:class=(format!("{{ 'two-col': {sec}.children.length === 2 && !{sec}.children.some(c => c.body.mosfets.length > 0 || c.body.children.length > 0) }}")) {
                        template x-for=(format!("{ch_var} in {sec}.children")) x-bind:key=(format!("{ch_var}.id")) {
                            div.child-card x-bind:class=(format!("{{ 'is-variant': {ch_var}.is_variant }}")) {
                                div.child-head {
                                    span.child-field x-text=(format!("{ch_var}.field_name")) {}
                                    span.child-target x-text=(format!("{ch_var}.target")) {}
                                    template x-if=(format!("{ch_var}.variant_badge")) {
                                        span.tag.variant x-text=(format!("{ch_var}.variant_badge")) {}
                                    }
                                    span.type-pill style="margin-left:auto" x-text=(format!("{ch_var}.body.short_name")) {}
                                }
                                div.child-body {
                                    (live_message_section(&format!("{ch_var}.body"), false, depth + 1, max_depth))
                                }
                            }
                        }
                    }
                }
            }

            // 6. Unset optional fields disclosure
            template x-if=(format!("{sec}.unset_optional.length > 0")) {
                details.unset-opt.inspector {
                    summary.head {
                        (summary_tri_svg())
                        span.title { "Unset optional fields" }
                        span.count x-text=(format!("{sec}.unset_optional.length")) {}
                    }
                    dl.unset-list {
                        template x-for=(format!("{u_var} in {sec}.unset_optional")) x-bind:key=(format!("{u_var}.name")) {
                            div.unset-item {
                                dt {
                                    span x-text=(format!("{u_var}.name")) {}
                                    span.tag.dim x-text=(format!("{u_var}.type_name")) {}
                                    template x-if=(format!("{u_var}.variant_api")) {
                                        span.tag.variant { "variant API" }
                                    }
                                }
                                dd x-text=(format!("{u_var}.doc || 'Optional field, not set.'")) {}
                            }
                        }
                    }
                }
            }
        }
    }
}

fn live_options_panel(sec: &str, depth: usize) -> Markup {
    let x_var = format!("x{depth}");
    html! {
        div.panel {
            div.panel-head {
                span x-text=(format!("{sec}.options_title")) {}
                span.sub x-text=(format!("{sec}.options_sub")) {}
                template x-if=(format!("{sec}.options_type_pill")) {
                    span.type-pill x-text=(format!("{sec}.options_type_pill")) {}
                }
            }
            div.kv-list {
                template x-for=(format!("{x_var} in {sec}.options")) x-bind:key=(format!("{x_var}.id")) {
                    div.kv-wrap {
                        div.kv-row.pv-row
                            x-bind:data-field=(format!("{x_var}.id"))
                            x-bind:class=(format!("{{ 'is-open': isOpen({x_var}.id), changed: {x_var}.changed }}"))
                            x-on:click=(format!("toggle({x_var}.id, $event)")) {
                            button.pv-disc type="button"
                                x-bind:aria-expanded=(format!("expandedAttr({x_var}.id)"))
                                x-bind:aria-label=(format!("{x_var}.name")) {
                                (chev_svg())
                            }
                            template x-if=(format!("{x_var}.pol_letter")) {
                                span x-bind:class=(format!("'pol ' + {x_var}.pol_class"))
                                    x-text=(format!("{x_var}.pol_letter")) {}
                            }
                            span.kv-name x-bind:title=(format!("{x_var}.name")) {
                                span x-text=(format!("{x_var}.name")) {}
                                template x-if=(format!("{x_var}.parts_text")) {
                                    span.parts x-text=(format!("{x_var}.parts_text")) {}
                                }
                            }
                            span.kv-end {
                                template x-if=(format!("{x_var}.old_value_text")) {
                                    span.kv-old x-text=(format!("{x_var}.old_value_text")) {}
                                }
                                template x-if=(format!("{x_var}.kind === 'ratio'")) {
                                    span.ratio-chip x-text=(format!("{x_var}.value_text")) {}
                                }
                                template x-if=(format!("{x_var}.kind === 'match'")) {
                                    span x-bind:class=(format!("'match-pill ' + {x_var}.value_class"))
                                        x-text=(format!("{x_var}.value_text")) {}
                                }
                                template x-if=(format!("{x_var}.kind === 'bool'")) {
                                    span x-bind:class=(format!("'bool-pill ' + {x_var}.value_class"))
                                        x-text=(format!("{x_var}.value_text")) {}
                                }
                                template x-if=(format!("{x_var}.kind !== 'ratio' && {x_var}.kind !== 'match' && {x_var}.kind !== 'bool'")) {
                                    span.kv-val x-text=(format!("{x_var}.value_text")) {}
                                }
                                template x-if=(format!("{x_var}.origin_badge")) {
                                    span x-bind:class=(format!("{x_var}.origin_class ? 'tag ' + {x_var}.origin_class : 'tag'"))
                                        x-text=(format!("{x_var}.origin_badge")) {}
                                }
                            }
                        }
                        (live_detail_box(&format!("{x_var}.detail"), &format!("{x_var}.id"), false))
                    }
                }
            }
        }
    }
}

fn live_layout_state_panel(sec: &str, depth: usize) -> Markup {
    let ep_var = format!("ep{depth}");
    let w_var = format!("w{depth}");
    html! {
        div.panel {
            div.panel-head {
                span x-text=(format!("{sec}.layout_state_title")) {}
                span.sub x-text=(format!("{sec}.layout_state_sub")) {}
                template x-if=(format!("{sec}.layout_state_pill")) {
                    span.type-pill x-text=(format!("{sec}.layout_state_pill")) {}
                }
            }
            template x-for=(format!("{ep_var} in {sec}.edge_pins")) x-bind:key=(format!("{ep_var}.id")) {
                div.pin-block {
                    div.pin-strip.pv-row
                        x-bind:data-field=(format!("{ep_var}.id"))
                        x-bind:class=(format!("{{ 'is-open': isOpen({ep_var}.id), changed: {ep_var}.changed }}"))
                        x-on:click=(format!("toggle({ep_var}.id, $event)")) {
                        div.pin-head {
                            button.pv-disc type="button"
                                x-bind:aria-expanded=(format!("expandedAttr({ep_var}.id)"))
                                x-bind:aria-label=(format!("{ep_var}.name")) {
                                (chev_svg())
                            }
                            span.kv-name x-text=(format!("{ep_var}.name")) {}
                            template x-if=(format!("{ep_var}.edge_label")) {
                                span.tag.dim x-text=(format!("{ep_var}.edge_label")) {}
                            }
                            template x-if=(format!("{ep_var}.origin_badge")) {
                                span x-bind:class=(format!("{ep_var}.origin_class ? 'tag ' + {ep_var}.origin_class : 'tag'"))
                                    x-text=(format!("{ep_var}.origin_badge")) {}
                            }
                        }
                        div.pin-svg-slot x-effect=(format!("mountPinRuler($el, {ep_var})")) {}
                    }
                    (live_detail_box(&format!("{ep_var}.detail"), &format!("{ep_var}.id"), false))
                }
            }
            template x-for=(format!("{w_var} in {sec}.waivers")) x-bind:key=(format!("{w_var}.id")) {
                div.waiver-wrap {
                    div.waiver-box.pv-row
                        x-bind:data-field=(format!("{w_var}.id"))
                        x-bind:class=(format!("{{ 'is-open': isOpen({w_var}.id) }}"))
                        x-on:click=(format!("toggle({w_var}.id, $event)")) {
                        div.waiver-top {
                            button.pv-disc type="button"
                                x-bind:aria-expanded=(format!("expandedAttr({w_var}.id)"))
                                x-bind:aria-label=(format!("{w_var}.name")) {
                                (chev_svg())
                            }
                            span.kv-name x-text=(format!("{w_var}.name")) {}
                            span.kv-val x-text=(format!("{w_var}.summary")) {}
                            template x-if=(format!("{w_var}.origin_badge")) {
                                span x-bind:class=(format!("{w_var}.origin_class ? 'tag ' + {w_var}.origin_class : 'tag'"))
                                    x-text=(format!("{w_var}.origin_badge")) {}
                            }
                        }
                        template x-if=(format!("!isOpen({w_var}.id) && {w_var}.preview_why")) {
                            div.waiver-why x-text=(format!("{w_var}.preview_why")) {}
                        }
                    }
                    (live_detail_drawer(&format!("{w_var}.detail"), &format!("{w_var}.id"), false, live_waiver_entries(&w_var)))
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
