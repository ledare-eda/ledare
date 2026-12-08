// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! HTML generation for the sign-off view using `maud` and [`view_common::html`]:
//! one self-contained Declarative Shadow DOM fragment (combining shared
//! [`view_common::html::CHROME_CSS`] with `signoff_view.css`), a static no-JS
//! fallback holding every line of the data with its check, result words, what
//! checked it, rating and inline resting words, an Alpine.js live template,
//! and a standalone page wrapper that embeds Alpine once after the fragment.
//!
//! All user-facing prose, backtick runs, and label concatenations are
//! precomputed in Rust (`model.rs`) or JS component methods (`js/component.mjs`)
//! so Alpine attribute expressions contain no inline string concatenation and
//! backtick parsing lives in one place.

use maud::{Markup, PreEscaped, html};

use crate::model::{FoldedDeckLine, PageModel, RichText, RowModel};

/// Esbuild-bundled inline browser IIFE script for the sign-off view.
pub const SCRIPT: &str = include_str!(env!("SIGNOFF_VIEW_SCRIPT"));

/// Sign-off-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`].
pub const STYLE: &str = include_str!("signoff_view.css");

/// Additional CSS layered onto `STYLE` only when at least one row carries a
/// post-layout subset clause (`PageModel.has_subsets`), keeping pages without
/// subsets byte-identical.
const SUBSET_STYLE: &str = "\
.lines col.c-rate{width:140px}\
.rate-sub{display:block;font-size:10.5px;line-height:13.5px;font-weight:400;white-space:normal;overflow-wrap:break-word;margin-top:1px}";

/// Fragment options: optional explicit root id, height in CSS pixels (none for
/// natural document height), cross-probing group override, and optional
/// embedded layout view fragment (enabling the "On the layout" tab).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    /// Explicit HTML/CSS root element id; derived from content hash when `None`.
    pub id: Option<String>,
    /// Explicit viewport height in CSS pixels; `None` sizes naturally to content.
    pub height: Option<u32>,
    /// Cross-probing group override; defaults to `"<block_label>@<pdk>"`.
    pub probe_group: Option<String>,
    /// Optional `gds_view` fragment HTML placed in the host's light DOM and
    /// moved into the "On the layout" tab when first shown.
    pub layout: Option<String>,
}

/// Deterministic root id derived from `block`, `pdk`, and a content `digest`
/// ([`view_common::html::default_id`]).
#[must_use]
pub fn default_id(block: &str, pdk: &str, digest: &str) -> String {
    view_common::html::default_id("signoff-view", &format!("{block}-{pdk}"), digest)
}

/// Length-framed SHA-256 hex digest over `parts` ([`view_common::html::digest`]).
#[must_use]
pub fn digest(parts: &[&[u8]]) -> String {
    view_common::html::digest(parts)
}

/// Validates a CSS/HTML identifier ([`view_common::html::valid_id`]).
#[must_use]
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// Wraps `fragment` in a standalone HTML5 page that embeds Alpine once after
/// the fragment ([`view_common::html::page_with_alpine`]).
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page_with_alpine(title, fragment)
}

/// Renders pre-parsed [`RichText`] runs as safe static HTML (`<code>` for code
/// runs, escaped text otherwise).
fn render_rich(rich: &RichText) -> Markup {
    html! {
        @for run in &rich.0 {
            @if run.code {
                code { (run.text) }
            } @else {
                (run.text)
            }
        }
    }
}

/// Prose shared by the live and static "Not listed" section inside the bottom
/// "Left out of checks that pass" disclosure panel.
const NOT_LISTED_WORDS: &str = "What is the chip's (pads, ESD, I/O latch-up, the seal ring, fill and density, die corners), and checks the PDK can't support in what the block has.";

/// Renders the page's concise legend definition list (only what explains the
/// page's marks and words: ratings, Share, strip marks in live, `Note` when
/// any line carries `Rating::NOTE`, `≈` when any line carries it, and own
/// transients when any line holds transients to the block's own figure).
fn legend_dl(static_flags: Option<(bool, bool)>, has_notes: bool, has_inherited: bool) -> Markup {
    html! {
        dl.legend-dl {
            div.legend-item {
                dt { span.rate.ok { "OK" } }
                dd { "the check found no issue." }
            }
            div.legend-item {
                dt { span.rate.notok { "Not OK" } }
                dd { "a rule's check found one, also one that the block accepts." }
            }
            div.legend-item {
                dt { span.rate.notf { "Not followed" } }
                dd { "a guideline's check found one, also a guideline the block declines and cuts it states remain single." }
            }
            div.legend-item {
                dt { span.rate.unch { "Unchecked" } }
                dd { "the block leaves it unchecked, has no layout or spec for it, or its spec states no limit for a spec-held guideline." }
            }
            div.legend-item {
                dt { span.rate.unsup { "Unsupported" } }
                dd { "Ledare can't check it yet." }
            }
            div.legend-item {
                dt { "Share" }
                dd { "how much of its figure an item uses (value against figure, or for a least, figure against value); past 1 it falls short." }
            }
            @if static_flags.is_none() {
                template x-for="ls in legendStrips" x-bind:key="ls.id" {
                    div.legend-item.legend-strip-row {
                        dt {
                            div.legend-strip x-effect="mountStaticStrip($el, ls.strip)" {}
                        }
                        dd {
                            span.legend-strip-name x-text="ls.label" {}
                            " \u{2014} "
                            span x-text="ls.description" {}
                        }
                    }
                }
            }
            @if has_notes {
                div.legend-item {
                    dt { span.rate.quiet { "Note" } }
                    dd { "an ungraded observation (not a pass or failure), left out of the heading's counts." }
                }
            }
            @if has_inherited {
                div.legend-item {
                    dt { "Inherited" }
                    dd { "rests on the placed child's own sign-off; run the block's _signoff_tree test to sign off the whole hierarchy." }
                }
            }
            @match static_flags {
                Some((has_est, has_tr)) => {
                    @if has_est {
                        div.legend-item {
                            dt { span.est.legend-est { "\u{2248}" } }
                            dd { "held to the PDK package's estimate or the block's own figure, which the PDK doesn't publish; not the foundry's sign-off." }
                        }
                    }
                    @if has_tr {
                        div.legend-item {
                            dt { "Own transients" }
                            dd { "transients past DC voltage figures held to the block's own peak and duration figure; the block's judgment, not the foundry's." }
                        }
                    }
                }
                None => {
                    template x-if="hasEstimates" {
                        div.legend-item {
                            dt { span.est.legend-est { "\u{2248}" } }
                            dd { "held to the PDK package's estimate or the block's own figure, which the PDK doesn't publish; not the foundry's sign-off." }
                        }
                    }
                    template x-if="hasOwnTransients" {
                        div.legend-item {
                            dt { "Own transients" }
                            dd { "transients past DC voltage figures held to the block's own peak and duration figure; the block's judgment, not the foundry's." }
                        }
                    }
                }
            }
        }
    }
}

/// Renders the static no-JS fallback strictly from [`PageModel`]: the badge,
/// the closed "Legend" disclosure, every line of the table (unfolded) holding
/// what the markdown table holds (Check, Result words, What checked it,
/// Rating, and what the rating rests on readable inline without hovering), and
/// the closed "Left out of checks that pass" disclosure (including "Not listed").
#[must_use]
pub fn fallback(model: &PageModel) -> Markup {
    html! {
        div.static {
            div.bar {
                div.meta {
                    span.badge { (model.badge) }
                }
            }
            details.legend-panel.inspector {
                summary.head {
                    svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                        path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                    }
                    span.title { "Legend" }
                }
                (legend_dl(Some((model.has_estimates, model.has_own_transients)), model.has_notes, model.has_inherited))
            }
            div.frame.tframe {
                table.lines.static-lines {
                    thead {
                        tr {
                            th.st-check { "Check" }
                            th.st-result { "Result" }
                            th.st-by { "What checked it" }
                            th.n.st-rate { "Rating" }
                        }
                    }
                    @for part in &model.parts {
                        tbody {
                            tr.group {
                                td colspan="4" {
                                    span.gtitle { (part.title) }
                                    @if !part.summary.is_empty() {
                                        span.dim.gsummary { (part.summary) }
                                    }
                                }
                            }
                            @for row in &part.rows {
                                @if row.folded {
                                    @for member in &row.deck_lines {
                                        (fallback_folded_member(member))
                                    }
                                } @else {
                                    (fallback_row(row))
                                }
                            }
                        }
                    }
                }
            }
            details.left-out.inspector {
                summary.head {
                    svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                        path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                    }
                    span.title { "Left out of checks that pass" }
                    @if !model.left_out_ok.is_empty() {
                        span.count { (model.left_out_ok.len()) }
                    }
                }
                @if !model.left_out_ok.is_empty() {
                    dl.rest {
                        @for entry in &model.left_out_ok {
                            dt { (entry.check) }
                            dd {
                                @for (i, item) in entry.entries.iter().enumerate() {
                                    @if i > 0 { ". " }
                                    (render_rich(&item.words))
                                }
                            }
                        }
                    }
                }
                @if !model.unimplemented.is_empty() {
                    div.unchecked-pdk {
                        h5 { "Unchecked by the PDK" }
                        dl.rest {
                            @for entry in &model.unimplemented {
                                dt { (entry.check) }
                                dd { (render_rich(&entry.reason)) }
                            }
                        }
                    }
                }
                div.not-listed {
                    h5 { "Not listed" }
                    p { (NOT_LISTED_WORDS) }
                }
            }
        }
    }
}

fn fallback_row(row: &RowModel) -> Markup {
    html! {
        tr.row {
            td.check {
                (row.check)
                @if row.estimate_mark {
                    span.est { "\u{2248}" }
                }
                @if !row.held_to.is_empty() {
                    div.dim.static-held { (row.held_to) }
                }
            }
            td.words {
                div { (render_rich(&row.result_rich)) }
                @if !row.resting_rich.is_empty() {
                    div.dim.static-rest {
                        "Rests on: "
                        (render_rich(&row.resting_rich))
                    }
                }
            }
            td.static-by { (render_rich(&row.by)) }
            td.n.rate-cell {
                span class=(row.rate_class) { (row.rating) }
                @if !row.subset_clause.is_empty() {
                    span.dim.rate-sub { (render_rich(&row.subset_clause)) }
                }
            }
        }
    }
}

fn fallback_folded_member(member: &FoldedDeckLine) -> Markup {
    html! {
        tr.row {
            td.check { (member.check) }
            td.words { (render_rich(&member.result_rich)) }
            td.static-by { (render_rich(&member.by)) }
            td.n.rate-cell {
                span.rate.ok { "OK" }
            }
        }
    }
}

/// Declarative Alpine.js template for the live view, mounted into the Shadow
/// Root once Alpine is available.
#[must_use]
pub fn live() -> Markup {
    live_with_flags(false, false, false)
}

fn live_with_flags(has_notes: bool, has_inherited: bool, has_subsets: bool) -> Markup {
    html! {
        template.live {
            div.signoff tabindex="0" x-bind:aria-label="label" x-data="$el.ledareSignoffView()"
                x-on:click="onClick($event)"
                x-on:focusin="onFocusIn($event)"
                x-on:keydown="onKey($event)"
                x-on:mousemove="onHover($event)"
                x-on:mouseleave="onUnhover()" {
                div.bar {
                    // Tab switch (hidden when only one tab exists; V4 adds "On the layout").
                    template x-if="tabs.length > 1" {
                        div.seg.mode role="tablist" aria-label="View mode" {
                            template x-for="t in tabs" x-bind:key="t.id" {
                                button type="button" role="tab"
                                    x-bind:data-tab="t.id"
                                    x-bind:class="{ active: isTab(t.id) }"
                                    x-bind:aria-selected="tabSelected(t.id)"
                                    x-text="t.label"
                                    x-on:click="setTab(t.id)" {}
                            }
                        }
                    }
                    div.seg x-show="isTab('lines')" {
                        button type="button" data-order="table"
                            x-bind:class="{ active: isOrder('table') }"
                            x-bind:aria-pressed="orderPressed('table')"
                            x-on:click="setOrder('table')" { "Table order" }
                        button type="button" data-order="attention"
                            x-bind:class="{ active: isOrder('attention') }"
                            x-bind:aria-pressed="orderPressed('attention')"
                            x-on:click="setOrder('attention')" { "Attention first" }
                    }
                    div.seg.legend-seg x-show="isTab('lines')" {
                        button type="button" data-legend="toggle"
                            x-bind:class="{ active: legendOpen }"
                            x-bind:aria-expanded="legendExpanded()"
                            x-on:click="toggleLegend()" {
                            svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                                path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                            }
                            span { "Legend" }
                        }
                    }
                    div.meta {
                        span.badge x-text="badge" {}
                    }
                }
                div.tab-panel x-show="isTab('lines')" {
                    div.fwrap.lwrap.shut x-effect="slideLegend($el)" {
                        div.lpad {
                            template x-if="legendOpen" {
                                div.legend-box.inspector tabindex="-1" role="region" aria-label="Legend" {
                                    (legend_dl(None, has_notes, has_inherited))
                                }
                            }
                        }
                    }
                    div.frame.tframe {
                        table.lines {
                            colgroup {
                                col.c-chev;
                                col.c-check;
                                col.c-held;
                                col.c-share;
                                col.c-worst;
                                col.c-rate;
                            }
                            thead {
                                tr {
                                    th.chev {}
                                    th { "Check" }
                                    th.held { "Held to" }
                                    th { "Share of its figure used" }
                                    th.n { "Worst" }
                                    th.n { "Rating" }
                                }
                            }
                            template x-for="entry in entries()" x-bind:key="entry.key" {
                                tbody {
                                    template x-if="entry.head" {
                                        tr.group {
                                            td colspan="6" {
                                                span.gtitle x-text="entry.title" {}
                                                template x-if="entry.summary" {
                                                    span.dim.gsummary x-text="entry.summary" {}
                                                }
                                            }
                                        }
                                    }
                                    template x-if="!entry.head" {
                                        (live_row(has_subsets))
                                    }
                                    template x-if="!entry.head" {
                                        tr.drow x-bind:data-row="entry.row.id" {
                                            td colspan="6" {
                                                div.dwrap.shut x-effect="slideRow($el, entry.row.id)" {
                                                    div.dpad {
                                                        div.dbox {
                                                            template x-if="isOpen(entry.row.id)" {
                                                                (live_detail())
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    details.left-out.inspector {
                        summary.head {
                            svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                                path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                            }
                            span.title { "Left out of checks that pass" }
                            template x-if="leftOutOk.length > 0" {
                                span.count x-text="leftOutOk.length" {}
                            }
                        }
                        template x-if="leftOutOk.length > 0" {
                            dl.rest {
                                template x-for="lo in leftOutOk" x-bind:key="lo.row_id" {
                                    div.rest-item {
                                        dt {
                                            button.go-row type="button"
                                                x-text="lo.check"
                                                x-on:click="openRow(lo.row_id)" {}
                                        }
                                        dd {
                                            template x-for="(e, ei) in lo.entries" x-bind:key="ei" {
                                                div.lo-line x-effect="mountRich($el, e.words)" {}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        template x-if="unimplemented.length > 0" {
                            div.unchecked-pdk {
                                h5 { "Unchecked by the PDK" }
                                dl.rest {
                                    template x-for="u in unimplemented" x-bind:key="u.key" {
                                        div.rest-item {
                                            dt x-text="u.check" {}
                                            dd x-effect="mountRich($el, u.reason)" {}
                                        }
                                    }
                                }
                            }
                        }
                        div.not-listed {
                            h5 { "Not listed" }
                            p { (NOT_LISTED_WORDS) }
                        }
                    }
                }
                template x-if="hasLayout" {
                    (live_layout_tab())
                }
                div.tip x-text="tip.text" x-bind:style="tipStyle()" {}
            }
        }
    }
}

fn live_row(has_subsets: bool) -> Markup {
    html! {
        tr.row
            x-bind:data-row="entry.row.id"
            x-bind:data-folded="rowFoldedAttr(entry.row)"
            x-bind:class="{ open: isOpen(entry.row.id), folded: entry.row.folded }"
            x-bind:aria-expanded="rowExpanded(entry.row.id)"
            x-on:click="toggleRow(entry.row.id, $event)" {
            td.chev {
                button.disc type="button"
                    x-bind:aria-expanded="rowExpanded(entry.row.id)"
                    x-bind:aria-label="entry.row.check"
                    x-bind:tabindex="rowTabIndex(entry.row.id)" {
                    svg width="7" height="7" viewBox="0 0 7 7" aria-hidden="true" {
                        path d="M2.25 1L4.75 3.5L2.25 6" {}
                    }
                }
            }
            td.check {
                span.cname x-text="entry.row.check" {}
                template x-if="entry.row.estimate_mark" {
                    span.est x-bind:data-tip="entry.row.estimate_title" { "\u{2248}" }
                }
            }
            td.held {
                template x-if="entry.row.held_to" {
                    div.held-clamp x-bind:data-tip="entry.row.held_to" x-text="entry.row.held_to" {}
                }
            }
            td.sharecell x-bind:class="{ words: !entry.row.share, 'has-strip': Boolean(entry.row.share) }" {
                template x-if="entry.row.share" {
                    div.share-slot {
                        div.strip-slot x-effect="mountRowStrip($el, entry.row)" {}
                        template x-if="entry.row.share.caption_text" {
                            div.share-sub {
                                span x-bind:class="entry.row.share.caption_class"
                                    x-text="entry.row.share.caption_text" {}
                            }
                        }
                    }
                }
                template x-if="!entry.row.share" {
                    div.words-line x-bind:data-tip="entry.row.summary_plain" {
                        template x-if="entry.row.summary_over_count > 0" {
                            span.share-over {
                                b x-bind:class="{ bad: entry.row.summary_unaccepted_count > 0, warn: !(entry.row.summary_unaccepted_count > 0) }"
                                    x-text="entry.row.summary_over_text" {}
                            }
                        }
                        template x-if="entry.row.summary_over_count > 0 && entry.row.summary_words?.length > 0" {
                            span.dim { " \u{b7} " }
                        }
                        template x-if="entry.row.summary_words?.length > 0" {
                            span x-effect="mountRich($el, entry.row.summary_words)" {}
                        }
                    }
                }
            }
            td.n.worst {
                template x-if="entry.row.worst" {
                    span.wval {
                        b x-text="entry.row.worst.ratio_words" {}
                        template x-if="entry.row.worst.first_item" {
                            code x-bind:data-tip="entry.row.worst.first_item"
                                x-text="entry.row.worst.first_item" {}
                        }
                        template x-if="entry.row.worst.more_count > 0" {
                            span.dim x-bind:data-tip="entry.row.worst.more_tip"
                                x-text="entry.row.worst.more_text" {}
                        }
                    }
                }
            }
            td.n.rate-cell {
                span x-bind:class="entry.row.rate_class" x-text="entry.row.rating" {}
                @if has_subsets {
                    template x-if="entry.row.subset_clause?.length > 0" {
                        span.dim.rate-sub x-effect="mountRich($el, entry.row.subset_clause)" {}
                    }
                }
            }
        }
    }
}

fn live_detail() -> Markup {
    html! {
        div.dbody {
            template x-if="entry.row.folded" {
                div.deck {
                    template x-for="dl in entry.row.deck_lines" x-bind:key="dl.key" {
                        div.deck-member {
                            div.deck-head {
                                span.deck-title x-text="dl.check" {}
                                code.dim x-text="dl.deck_guideline" {}
                            }
                            template x-if="dl.notes?.length > 0" {
                                div.deck-notes {
                                    template x-for="(n, ni) in dl.notes" x-bind:key="ni" {
                                        span.deck-note x-effect="mountRich($el, n)" {}
                                    }
                                }
                            }
                            template x-if="dl.by?.length > 0" {
                                div.dim.deck-by x-effect="mountRich($el, dl.by)" {}
                            }
                        }
                    }
                }
            }
            template x-if="!entry.row.folded" {
                div.dcontent {
                    div.claim {
                        span {
                            span x-bind:class="entry.row.rate_class" x-text="entry.row.rating" {}
                            template x-if="entry.row.resting_inline?.length > 0" {
                                span.dim x-effect="mountRich($el, entry.row.resting_inline)" {}
                            }
                        }
                        span.chip x-text="entry.row.basis" {}
                        template x-if="entry.row.checked_by?.kind" {
                            span.chip x-text="entry.row.checked_by.kind" {}
                        }
                        template x-if="entry.row.checked_by?.purposes?.length > 0" {
                            span.chips {
                                template x-for="(p, pi) in entry.row.checked_by.purposes" x-bind:key="pi" {
                                    span.chip x-text="p.label" {}
                                }
                            }
                        }
                    }
                    template x-if="entry.row.rests_on?.length > 1" {
                        div.dsec {
                            h5 { "What it rests on" }
                            ul.plain {
                                template x-for="(r, ri) in entry.row.rests_on" x-bind:key="ri" {
                                    li x-effect="mountRich($el, r.words)" {}
                                }
                            }
                        }
                    }
                    template x-if="entry.row.unjoined_result?.length > 0" {
                        p.dpara x-effect="mountRich($el, entry.row.unjoined_result)" {}
                    }
                    template x-if="entry.row.failures?.length > 0" {
                        div.dsec.failbox {
                            h5 { "Fails" }
                            ul.plain {
                                template x-for="(f, fi) in entry.row.failures" x-bind:key="fi" {
                                    li x-effect="mountRich($el, f)" {}
                                }
                            }
                        }
                    }
                    template x-if="entry.row.unfinishing?.length > 0" {
                        div.dsec.unfin {
                            template x-for="(u, ui) in entry.row.unfinishing" x-bind:key="ui" {
                                p.dpara x-effect="mountRich($el, u)" {}
                            }
                        }
                    }
                    template x-if="entry.row.notes?.length > 0" {
                        div.dsec.notes-sec {
                            h5 { "Notes" }
                            ul.plain {
                                template x-for="(n, ni) in entry.row.notes" x-bind:key="ni" {
                                    li x-effect="mountRich($el, n)" {}
                                }
                            }
                        }
                    }
                    template x-if="entry.row.acceptances?.length > 0" {
                        div.dsec {
                            h5 { "The block accepts" }
                            div.acc {
                                template x-for="(a, ai) in entry.row.acceptances" x-bind:key="ai" {
                                    div.acc-entry {
                                        template x-if="a.counted" {
                                            div.acc-counted x-effect="mountRich($el, a.words)" {}
                                        }
                                        template x-if="!a.counted" {
                                            div.acc-row {
                                                div.items {
                                                    template x-for="(it, ii) in (a.items || [])" x-bind:key="ii" {
                                                        span.acc-item {
                                                            code x-text="it.item" {}
                                                            template x-if="it.note_text" {
                                                                small x-text="it.note_text" {}
                                                            }
                                                        }
                                                    }
                                                }
                                                div.why x-effect="mountRich($el, a.why)" {}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    template x-if="entry.row.left_out?.length > 0" {
                        div.dsec {
                            h5 { "Left out" }
                            ul.plain {
                                template x-for="(lo, li) in entry.row.left_out" x-bind:key="li" {
                                    li {
                                        span x-effect="mountRich($el, lo.words)" {}
                                        template x-if="lo.whose" {
                                            span.chip.whose x-text="lo.whose" {}
                                        }
                                    }
                                }
                            }
                        }
                    }
                    template x-if="entry.row.items?.length > 0" {
                        div.dsec {
                            h5 x-text="entry.row.items_heading" {}
                            div.items-wrap {
                                (live_items_table())
                            }
                            template x-if="pickedItem(entry.row)" {
                                (live_item_readout())
                            }
                            template x-if="entry.row.items?.length > 8" {
                                button.show-all type="button" data-toggle="all"
                                    x-text="moreItemsLabel(entry.row)"
                                    x-on:click="onToggleAll($event)" {}
                            }
                        }
                    }
                    template x-if="entry.row.by?.length > 0 || entry.row.checked_by?.chips?.length > 0 || entry.row.checked_by?.estimates?.length > 0" {
                        div.dsec {
                            h5 { "What checked it" }
                            template x-if="entry.row.by?.length > 0" {
                                p.dpara x-effect="mountRich($el, entry.row.by)" {}
                            }
                            template x-if="entry.row.checked_by?.chips?.length > 0" {
                                div.cb-chips {
                                    template x-for="(chip, ci) in entry.row.checked_by.chips" x-bind:key="ci" {
                                        span.chip x-text="chip" {}
                                    }
                                }
                            }
                            template x-if="entry.row.checked_by?.estimates?.length > 0" {
                                div.cb-meta {
                                    ul.plain.est-list {
                                        template x-for="(e, ei) in entry.row.checked_by.estimates" x-bind:key="ei" {
                                            li {
                                                code x-text="e.estimate" {}
                                                template x-if="e.summary_text" {
                                                    span.dim x-text="e.summary_text" {}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn live_items_table() -> Markup {
    html! {
        table.items
            x-bind:class="{ 'unheld-only': !entry.row.has_held_items }" {
            template x-if="entry.row.has_held_items" {
                colgroup {
                    col.ic-chev;
                    col.ic-name;
                    col.ic-strip;
                    col.ic-share;
                    col.ic-val-a;
                    col.ic-val-b;
                }
            }
            template x-if="!entry.row.has_held_items" {
                colgroup {
                    col.ic-unheld-name;
                    col.ic-unheld-note;
                }
            }
            thead {
                tr {
                    th.th-name x-bind:colspan="entry.row.has_held_items ? 2 : 1" { "Item" }
                    template x-if="entry.row.has_held_items" {
                        th.th-strip aria-label="Share on scale" {}
                    }
                    template x-if="entry.row.has_held_items" {
                        th.n.th-share { "Share" }
                    }
                    template x-if="entry.row.has_held_items" {
                        th.n.th-val colspan="2" { "Value of limit" }
                    }
                    template x-if="!entry.row.has_held_items" {
                        th.th-note { "Detail" }
                    }
                }
            }
            tbody {
                template x-for="(it, ii) in visibleItems(entry.row)" x-bind:key="ii" {
                    tr.item-row tabindex="0"
                        x-bind:data-item-index="ii"
                        x-bind:class="{ over: it.over, pick: isPicked(ii), unheld: !it.held }"
                        x-on:click="onPickItem($event, ii)"
                        x-on:keydown="onItemKey($event, ii)" {
                        td.it-name x-bind:colspan="entry.row.has_held_items ? 2 : 1" {
                            div.it-head {
                                code x-text="it.item" {}
                                template x-if="it.accepted_flag" {
                                    span.chip.acc-chip
                                        x-bind:data-tip="it.accepted_tip"
                                        x-text="it.accepted_label" {}
                                }
                            }
                            template x-if="it.where_text" {
                                div.dim.it-where
                                    x-bind:data-tip="it.where_text"
                                    x-text="it.where_text" {}
                            }
                        }
                        template x-if="entry.row.has_held_items && it.held" {
                            td.it-strip {
                                template x-if="it.strip" {
                                    div.item-strip x-effect="mountStaticStrip($el, it.strip)" {}
                                }
                            }
                        }
                        template x-if="entry.row.has_held_items && it.held" {
                            td.n.it-share {
                                b x-bind:class="{ bad: it.over && !it.accepted_flag, warn: it.over && it.accepted_flag, dim: !it.held }"
                                    x-text="it.share_text" {}
                            }
                        }
                        template x-if="entry.row.has_held_items && it.held" {
                            td.n.it-val colspan="2" x-text="it.value_limit_text" {}
                        }
                        template x-if="entry.row.has_held_items && !it.held" {
                            td.it-note colspan="4" {
                                div.it-note-clamp
                                    x-bind:data-tip="it.note_plain"
                                    x-effect="mountRich($el, it.note_text)" {}
                            }
                        }
                        template x-if="!entry.row.has_held_items" {
                            td.it-note {
                                div.it-note-clamp
                                    x-bind:data-tip="it.note_plain"
                                    x-effect="mountRich($el, it.note_text)" {}
                            }
                        }
                    }
                }
            }
        }
    }
}

fn live_item_readout() -> Markup {
    html! {
        div.item-readout {
            div.ir-head {
                code x-text="pickedItem(entry.row).item" {}
                template x-if="pickedItem(entry.row).value_limit_text" {
                    span {
                        " "
                        span x-text="pickedItem(entry.row).value_limit_text" {}
                    }
                }
                template x-if="pickedItem(entry.row).whole_text" {
                    span {
                        " "
                        span x-text="pickedItem(entry.row).whole_text" {}
                    }
                }
                template x-if="pickedItem(entry.row).where_text" {
                    span.dim {
                        " \u{b7} "
                        span x-text="pickedItem(entry.row).where_text" {}
                    }
                }
            }
            template x-if="pickedItem(entry.row).quantity_label" {
                div.ir-line.dim {
                    "quantity: "
                    span x-text="pickedItem(entry.row).quantity_label" {}
                }
            }
            template x-if="pickedItem(entry.row).role_label" {
                div.ir-line.dim {
                    "kind: "
                    span x-text="pickedItem(entry.row).role_label" {}
                }
            }
            template x-if="pickedItem(entry.row).places_first" {
                div.ir-line.ir-places {
                    div.ir-places-head.dim {
                        span x-text="pickedItem(entry.row).places_label" {}
                        span x-text="pickedItem(entry.row).places_first" {}
                    }
                    template x-if="pickedItem(entry.row).places_more_count > 0" {
                        div.ir-places-more-row {
                            button.f-more.ir-places-more type="button"
                                data-toggle="places-all"
                                x-bind:aria-expanded="placesExpandedAttr()"
                                x-text="placesToggleLabel(pickedItem(entry.row))"
                                x-on:click="onTogglePlaces(pickedItem(entry.row), $event)" {}
                        }
                    }
                    template x-if="pickedItem(entry.row).places_more_count > 0" {
                        div.ir-places-wrap {
                            template x-if="showRestPlaces(pickedItem(entry.row))" {
                                div.ir-places-rest.dim x-text="pickedItem(entry.row).places_rest" {}
                            }
                        }
                    }
                    template x-if="pickedItem(entry.row).places_cap_text" {
                        div.ir-places-cap.dim x-text="pickedItem(entry.row).places_cap_text" {}
                    }
                    template x-if="pickedItem(entry.row).places_variant_text" {
                        div.ir-places-variant.dim x-text="pickedItem(entry.row).places_variant_text" {}
                    }
                }
            }
            template x-if="pickedItem(entry.row).unchecked_text?.length > 0" {
                div.ir-line x-effect="mountRich($el, pickedItem(entry.row).unchecked_text)" {}
            }
            template x-if="pickedItem(entry.row).detail?.length > 0" {
                div.ir-line x-effect="mountRich($el, pickedItem(entry.row).detail)" {}
            }
            template x-if="!pickedItem(entry.row).held && !pickedItem(entry.row).whole_text && !pickedItem(entry.row).unchecked_text?.length && !pickedItem(entry.row).detail?.length && pickedItem(entry.row).note_text?.length > 0" {
                div.ir-line x-effect="mountRich($el, pickedItem(entry.row).note_text)" {}
            }
            template x-if="pickedItem(entry.row).estimate_line" {
                div.ir-line.dim x-text="pickedItem(entry.row).estimate_line" {}
            }
            template x-if="pickedItem(entry.row).accepted_flag" {
                div.ir-line.ir-acc {
                    span.chip.acc-chip x-text="pickedItem(entry.row).accepted_label" {}
                    template x-if="pickedItem(entry.row).accepted_as" {
                        span.dim.ir-meta {
                            "via "
                            code x-text="pickedItem(entry.row).accepted_as" {}
                        }
                    }
                    template x-if="pickedItem(entry.row).bound_words" {
                        span.chip.ir-bound x-text="pickedItem(entry.row).bound_words" {}
                    }
                    template x-if="pickedItem(entry.row).accepted_reason?.length > 0" {
                        span.ir-why x-effect="mountRich($el, pickedItem(entry.row).accepted_reason)" {}
                    }
                }
            }
            template x-if="hasLayout && pickedItem(entry.row).focus" {
                div.ir-actions {
                    button.go-layout type="button" data-action="show-on-layout"
                        x-on:click="showItemOnLayout(entry.row.id, pick, $event)" {
                        "Show on the layout"
                    }
                }
            }
        }
    }
}

fn live_layout_group(section: &str) -> Markup {
    html! {
        div.f-group x-bind:data-row="grp.row_id" data-section=(section) {
            div.f-ghead {
                div.f-gtop {
                    span.f-gcheck x-text="grp.check" {}
                    @if section == "within" {
                        span.rate.quiet x-text="grp.rating" {}
                    } @else {
                        span x-bind:class="grp.rate_class" x-text="grp.rating" {}
                    }
                }
                template x-if="grp.shortfall_text" {
                    div.f-gshort x-bind:class="grp.shortfall_class"
                        x-text="grp.shortfall_text" {}
                }
                template x-if="grp.summary_text" {
                    div.f-gshort.dim x-text="grp.summary_text" {}
                }
            }
            div.f-list-wrap {
                div.f-list {
                    template x-for="f in visibleGroupItems(grp)" x-bind:key="f.id" {
                        div.f-entry x-bind:class="{ pick: isFindingPicked(f.id), 'over-bad': f.over && !f.accepted_flag, 'over-warn': f.over && f.accepted_flag, 'f-folded': f.folded }" {
                            button.f-btn type="button"
                                x-bind:data-finding-id="f.id"
                                x-bind:class="{ pick: isFindingPicked(f.id), over: f.over }"
                                x-bind:aria-pressed="findingPressed(f.id)"
                                x-bind:tabindex="findingTabIndex(f.id)"
                                x-on:click="toggleFinding(f)" {
                                div.f-head {
                                    span.f-title {
                                        code.f-name x-text="f.item" {}
                                        template x-if="f.quantity_label" {
                                            span.dim.f-qty x-text="f.quantity_label" {}
                                        }
                                        template x-if="f.layer_tag" {
                                            span.dim.f-layer x-text="f.layer_tag" {}
                                        }
                                        template x-if="f.folded && f.count_text" {
                                            span.dim.f-fold-count
                                                x-bind:data-tip="f.count_tip"
                                                x-text="f.count_text" {}
                                        }
                                    }
                                    template x-if="f.held && f.share_text" {
                                        b.f-share
                                            x-bind:class="{ bad: f.over && !f.accepted_flag, warn: f.over && f.accepted_flag }"
                                            x-text="f.share_text" {}
                                    }
                                }
                                template x-if="f.over && f.accepted_flag" {
                                    div.f-sub {
                                        span.chip.acc-chip
                                            x-bind:data-tip="f.accepted_tip"
                                            x-text="f.accepted_label" {}
                                    }
                                }
                                template x-if="f.context_text" {
                                    div.dim.f-where
                                        x-bind:data-tip="f.context_text"
                                        x-text="f.context_text" {}
                                }
                                template x-if="f.places_cap_short" {
                                    div.dim.f-cap
                                        x-bind:data-tip="f.places_cap_text"
                                        x-text="f.places_cap_short" {}
                                }
                                template x-if="f.places_variant_short" {
                                    div.dim.f-variant
                                        x-bind:data-tip="f.places_variant_text"
                                        x-text="f.places_variant_short" {}
                                }
                            }
                            template x-if="isFindingPicked(f.id)" {
                                div.f-picked-meta {
                                    template x-if="pickedMissing" {
                                        div.f-missing role="status" x-text="pickedMissing" {}
                                    }
                                    div.f-actions {
                                        button.go-line type="button" data-action="open-line"
                                            x-on:click="openFindingLine(f, $event)" {
                                            "Open its line"
                                        }
                                    }
                                }
                            }
                            template x-if="f.openable" {
                                div.f-fold-row {
                                    button.f-more.f-fold-toggle type="button"
                                        data-toggle="fold-items"
                                        x-bind:data-fold-id="f.id"
                                        x-bind:aria-expanded="foldExpandedAttr(f.id)"
                                        x-text="foldToggleLabel(f)"
                                        x-on:click="onToggleFold(f, $event)" {}
                                }
                            }
                            template x-if="f.openable" {
                                div.f-fold-wrap {
                                    template x-if="isFoldMounted(f.id)" {
                                        div.f-fold-list {
                                            template x-for="m in f.members" x-bind:key="m.id" {
                                                div.f-entry.f-fold-child
                                                    x-bind:class="{ pick: isFindingPicked(m.id) }" {
                                                    button.f-btn type="button"
                                                        x-bind:data-finding-id="m.id"
                                                        x-bind:class="{ pick: isFindingPicked(m.id) }"
                                                        x-bind:aria-pressed="findingPressed(m.id)"
                                                        x-bind:tabindex="findingTabIndex(m.id)"
                                                        x-on:click="toggleFinding(m)" {
                                                        div.f-head {
                                                            span.f-title {
                                                                code.f-name x-text="m.item" {}
                                                                template x-if="m.quantity_label" {
                                                                    span.dim.f-qty x-text="m.quantity_label" {}
                                                                }
                                                                template x-if="m.layer_tag" {
                                                                    span.dim.f-layer x-text="m.layer_tag" {}
                                                                }
                                                                template x-if="m.count_text" {
                                                                    span.dim.f-fold-count
                                                                        x-bind:data-tip="m.count_tip"
                                                                        x-text="m.count_text" {}
                                                                }
                                                            }
                                                            template x-if="m.held && m.share_text" {
                                                                b.f-share x-text="m.share_text" {}
                                                            }
                                                        }
                                                        template x-if="m.context_text" {
                                                            div.dim.f-where
                                                                x-bind:data-tip="m.context_text"
                                                                x-text="m.context_text" {}
                                                        }
                                                        template x-if="m.places_cap_short" {
                                                            div.dim.f-cap
                                                                x-bind:data-tip="m.places_cap_text"
                                                                x-text="m.places_cap_short" {}
                                                        }
                                                        template x-if="m.places_variant_short" {
                                                            div.dim.f-variant
                                                                x-bind:data-tip="m.places_variant_text"
                                                                x-text="m.places_variant_short" {}
                                                        }
                                                    }
                                                    template x-if="isFindingPicked(m.id)" {
                                                        div.f-picked-meta {
                                                            template x-if="pickedMissing" {
                                                                div.f-missing role="status" x-text="pickedMissing" {}
                                                            }
                                                            div.f-actions {
                                                                button.go-line type="button" data-action="open-line"
                                                                    x-on:click="openFindingLine(m, $event)" {
                                                                    "Open its line"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            template x-if="grp.items.length > 8" {
                div.f-more-row {
                    button.f-more type="button" data-toggle="group-all"
                        x-bind:data-row="grp.row_id"
                        x-text="moreGroupItemsLabel(grp)"
                        x-on:click="onToggleGroupAll(grp, $event)" {}
                }
            }
        }
    }
}

fn live_layout_tab() -> Markup {
    html! {
        div.tab-panel.layout-panel x-show="isTab('layout')" {
            div.layout-grid {
                div.layout-slot x-effect="mountLayout($el)" {}
                div.findings-pane.frame role="region" aria-label="Sign-off items on the layout" {
                    div.fp-head {
                        span.fp-count x-text="layoutCountText" {}
                        // Always in the head, hidden while nothing is
                        // picked: appearing, it would wrap the count and
                        // move the list under the entry just picked.
                        button.fp-clear.idle type="button" data-action="clear-finding"
                            disabled
                            x-bind:class="{ idle: pickedFinding === null }"
                            x-bind:disabled="pickedFinding === null"
                            x-on:click="clearFinding()" { "Clear" }
                    }
                    div.fp-scroll {
                        template x-if="layoutVisited" {
                            div.fp-body {
                                template x-if="layoutShortfalls.length === 0 && layoutWithin.length === 0" {
                                    div.fp-empty {
                                        p.dim { "No items have a layout place." }
                                    }
                                }
                                template x-if="layoutShortfalls.length === 0 && layoutWithin.length > 0 && !layoutUnplaced" {
                                    div.fp-none-short { "No placed item falls short." }
                                }
                                template x-for="grp in layoutShortfalls" x-bind:key="grp.key" {
                                    (live_layout_group("shortfalls"))
                                }
                                template x-if="layoutUnplaced" {
                                    div.f-unplaced role="note" {
                                        span.f-unplaced-head x-text="layoutUnplaced.heading + ': '" {}
                                        span.f-unplaced-list {
                                            template x-for="(ul, ui) in layoutUnplaced.lines" x-bind:key="ul.row_id" {
                                                span.f-unplaced-item {
                                                    template x-if="ui > 0" {
                                                        span.f-unplaced-sep aria-hidden="true" { " \u{b7} " }
                                                    }
                                                    span.f-unplaced-pair {
                                                        button.go-line.f-unplaced-link type="button"
                                                            data-action="open-unplaced-line"
                                                            x-bind:data-row="ul.row_id"
                                                            x-on:click="openLineFromSummary(ul.row_id, $event)"
                                                            x-text="ul.check" {}
                                                        span.f-unplaced-n x-text="'\u{00a0}' + ul.count" {}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                template x-if="layoutWithin.length > 0" {
                                    details.f-within.inspector {
                                        summary.head {
                                            svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                                                path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                                            }
                                            span.title { "The rest" }
                                            span.count x-text="withinCountText" {}
                                        }
                                        div.f-within-body {
                                            template x-for="grp in layoutWithin" x-bind:key="grp.key" {
                                                (live_layout_group("within"))
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders the self-contained Declarative Shadow DOM fragment for one process
/// of a sign-off table. When `options.layout` is present, embeds the layout
/// view fragment in the host's light DOM (`div.layout-embed[hidden]`) after
/// the page's JSON script and before the sign-off view's own script.
#[must_use]
pub fn fragment(model: &PageModel, id: &str, options: &Options) -> String {
    let host_style = options.height.map_or_else(
        || "display:block".to_owned(),
        |px| format!("display:block;height:{px}px"),
    );
    let mut extra_css = format!(
        "{}\n{}\n{}\n{}",
        view_common::html::compact_css(view_fold::FOLD_CSS),
        view_common::html::compact_css(view_common::html::TIP_CSS),
        view_common::html::compact_css(view_strip::STRIP_CSS),
        view_common::html::compact_css(STYLE),
    );
    if model.has_subsets {
        extra_css.push('\n');
        extra_css.push_str(SUBSET_STYLE);
    }
    let json = view_common::json::to_script_json(model);
    let script = SCRIPT.trim();
    let shadow_body = html! {
        (fallback(model))
        (live_with_flags(model.has_notes, model.has_inherited, model.has_subsets))
    };
    let light_extra = options.layout.as_deref().map(|layout| {
        html! {
            div.layout-embed hidden { (PreEscaped(layout)) }
        }
    });
    // Omit `tabindex` on the shadow host (matching `bench_view::html::fragment`):
    // putting `tabindex="-1"` on a shadow host excludes its shadow tree from
    // sequential Tab navigation in Chromium.
    view_common::html::shadow_fragment_hosted_with_light(
        id,
        "signoff-view",
        &model.probe_group,
        &host_style,
        None,
        options.height.is_some(),
        &extra_css,
        shadow_body,
        &json,
        light_extra,
        Some(script),
    )
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
