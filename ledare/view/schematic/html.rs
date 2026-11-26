//! The schematic view's HTML, written with `maud` and [`view_common::html`]:
//! one self-contained Declarative Shadow DOM fragment and a standalone page
//! that holds one fragment and Alpine.
//!
//! The drawing and its zoom need no Alpine, so a host without it still shows
//! a drawing to pan and zoom. The panel (the inspector and the intents) is a
//! `<template>` inside the Shadow Root that the script mounts and initializes
//! once Alpine is there, at once or on `alpine:init`, so that Alpine
//! initializes it once, whichever starts first.

use maud::{Markup, PreEscaped, html};
use serde::Serialize;

use crate::model::{ABSENT_GROUP, IntentView, Model, Net, Part};

/// The view's esbuild-bundled inline IIFE script, which the fragment holds.
pub const SCRIPT: &str = include_str!(env!("SCHEMATIC_VIEW_SCRIPT"));

/// Schematic-view-specific Shadow DOM stylesheet layered on top of
/// [`view_common::html::CHROME_CSS`].
pub const CSS: &str = include_str!("schematic_view.css");

/// Alpine, at the version that package.json pins and pnpm-lock.yaml checks
/// by its integrity, which a whole page holds once.
pub const ALPINE: &str = view_common::html::ALPINE;

/// The view's height where none is given, in CSS pixels.
pub const DEFAULT_HEIGHT: u32 = 560;

/// What a fragment is written with: its root element's id, where one is
/// given ([`default_id`] otherwise), and its height in CSS pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// The root element's id.
    pub id: Option<String>,
    /// The height in CSS pixels.
    pub height: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            id: None,
            height: DEFAULT_HEIGHT,
        }
    }
}

/// The block or variant and the process, which the view's badge names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heading {
    /// The block or variant's name.
    pub title: String,
    /// The process's name, if given.
    pub pdk: String,
}

/// The id of a view of `title` where none is given: `schematic-view-`,
/// sanitized `title`, and the first eight hexadecimal digits of `digest`.
#[must_use]
pub fn default_id(title: &str, digest: &str) -> String {
    view_common::html::default_id("schematic-view", title, digest)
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

/// The Declarative Shadow DOM fragment of `model`, whose drawing is `svg`
/// (`schematic_svg::render_embedded`) showing `view_box`.
///
/// When `probe_group` is `Some`, it is written verbatim to `data-probe-group`
/// (allowing Bazel rules to supply a package-qualified identity independently
/// of the display title); otherwise it defaults to
/// [`view_common::html::probe_group`] of `heading.title` and `heading.pdk`.
#[must_use]
pub fn fragment(
    model: &Model,
    heading: &Heading,
    probe_group: Option<&str>,
    svg: &str,
    view_box: [f64; 4],
    id: &str,
    height: u32,
) -> String {
    let script = format!("{}\n", SCRIPT.trim_end());
    let present = model.intents.iter().filter(|intent| intent.present).count();
    let badge = if heading.pdk.is_empty() {
        heading.title.clone()
    } else {
        format!("{} \u{b7} {}", heading.title, heading.pdk)
    };
    let shadow_body = html! {
        div.bar {
            (view_common::html::zoom_controls())
            div.meta {
                span.badge { (badge) }
            }
        }
        div.body {
            div.frame {
                div.scroller {
                    div.content {
                        (PreEscaped(svg))
                        (marks(model, view_box, id))
                    }
                }
            }
            template.panes {
                div.panes x-data="$el.ledareSchematicView()" x-effect="paint()" {
                    div.inspector aria-live="polite"
                        x-on:click="jump($event)"
                        x-on:pointerover="peek($event)"
                        x-on:pointerout="peek(null)" {
                        (idle(model))
                        @for part in &model.parts { (part_entry(model, part)) }
                        @for net in &model.nets { (net_entry(model, net)) }
                        @for (index, intent) in model.intents.iter().enumerate() {
                            (intent_entry(model, index, intent))
                        }
                    }
                    div.sidebar {
                        div.head {
                            span { "Intents" }
                            span.count { (present) }
                        }
                        @if model.intents.is_empty() {
                            p.none { "The schematic states no intents." }
                        } @else {
                            ul.panel {
                                @for group in &model.groups {
                                    li.group.absent[group.label == ABSENT_GROUP] {
                                        div.label { (group.label) }
                                        div.items {
                                            @for &index in &group.intents {
                                                (intent_row(index, &model.intents[index]))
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
    };
    let group = probe_group
        .map(str::to_owned)
        .unwrap_or_else(|| view_common::html::probe_group(&heading.title, &heading.pdk));
    view_common::html::shadow_fragment(
        id,
        "schematic-view",
        &group,
        height,
        CSS,
        shadow_body,
        &json(model),
        &script,
    )
}

/// A whole page, titled `title`, that holds `fragment` and Alpine after it.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    view_common::html::page_with_alpine(title, fragment)
}

/// The marks of each intent over the drawing: a dashed box around each of
/// its parts and a pair's axis, which the script shows for the intent that
/// is pointed at or pinned. Inside the boxes of the intents that are shown,
/// the drawing's wires and their junctions are drawn again in the intents'
/// colour, so that all within a dashed line is one colour: one group,
/// `frame-wires`, which the script fills with the drawing's wires once,
/// clipped to the clip path `inside`, whose rects are every intent's boxes,
/// each shown with its intent. One group for every intent, so that where two
/// shown intents' boxes overlap a wire is still drawn once. And so that a
/// copy isn't drawn over its wire, whose soft edge would show around it, the
/// same boxes are holes in the mask `outside`, which the script gives the
/// drawing's wires: inside a shown intent's boxes the copy alone is drawn.
fn marks(model: &Model, view_box: [f64; 4], id: &str) -> Markup {
    let [x, y, w, h] = view_box;
    let whole = [x, y, w, h].map(number);
    let view_box = format!("{x} {y} {w} {h}");
    let rect = |[bx, by, bw, bh]: [f64; 4]| {
        html! {
            rect x=(number(bx)) y=(number(by)) width=(number(bw)) height=(number(bh)) rx="6" {}
        }
    };
    let boxed = || {
        model
            .intents
            .iter()
            .enumerate()
            .filter(|(_, intent)| !intent.boxes.is_empty())
    };
    html! {
        svg.marks xmlns="http://www.w3.org/2000/svg" viewBox=(view_box) aria-hidden="true" {
            @if boxed().next().is_some() {
                @let inside = format!("{id}-inside");
                mask.outside id=(format!("{id}-outside")) maskUnits="userSpaceOnUse"
                    x=(whole[0]) y=(whole[1]) width=(whole[2]) height=(whole[3]) {
                    rect.whole x=(whole[0]) y=(whole[1]) width=(whole[2]) height=(whole[3]) {}
                    @for (index, intent) in boxed() {
                        g.hole data-intent=(index) {
                            @for b in &intent.boxes { (rect(*b)) }
                        }
                    }
                }
                // A clip path holds shapes alone, no groups: each box is
                // shown by itself.
                clipPath.inside id=(inside) {
                    @for (index, intent) in boxed() {
                        @for [bx, by, bw, bh] in &intent.boxes {
                            rect data-intent=(index) x=(number(*bx)) y=(number(*by))
                                width=(number(*bw)) height=(number(*bh)) rx="6" {}
                        }
                    }
                }
                g.frame-wires clip-path=(format!("url(#{inside})")) {}
            }
            @for (index, intent) in model.intents.iter().enumerate() {
                @if !intent.boxes.is_empty() || intent.axis.is_some() {
                    g data-intent=(index) {
                        @for b in &intent.boxes { (rect(*b)) }
                        @if let Some([x1, y1, x2, y2]) = intent.axis {
                            line x1=(number(x1)) y1=(number(y1)) x2=(number(x2)) y2=(number(y2)) {}
                        }
                    }
                }
            }
        }
    }
}

/// What the inspector shows where nothing is pointed at or selected.
fn idle(model: &Model) -> Markup {
    let doc = first_paragraph(&model.doc);
    html! {
        div.entry data-kind="idle" x-show="shows($el)" {
            @if !doc.is_empty() { div.desc { (doc) } }
            div.hint {
                "Point at a net or a part; click to select it. Pinch, or scroll with "
                kbd { "Ctrl" } " or " kbd { "\u{2318}" } ", to zoom."
            }
        }
    }
}

fn place(model: &Model, line: u32) -> String {
    if line == 0 {
        model.file_name.clone()
    } else {
        format!("{}:{line}", model.file_name)
    }
}

/// The intents that name `name`, a part or a net, as links.
fn intents_of(model: &Model, part: bool, name: &str) -> Markup {
    let named: Vec<(usize, &IntentView)> = model
        .intents
        .iter()
        .enumerate()
        .filter(|(_, intent)| {
            intent.present
                && if part {
                    intent.parts.iter().any(|p| p == name)
                } else {
                    intent.nets.iter().any(|n| n == name)
                }
        })
        .collect();
    html! {
        @if !named.is_empty() {
            div.row {
                span.k { "Intents" }
                span.chips {
                    @for (index, intent) in named {
                        button.jump type="button" data-intent=(index) title=(intent.kind) {
                            (short_kind(&intent.word)) " " (intent.label)
                        }
                    }
                }
            }
        }
    }
}

fn part_entry(model: &Model, part: &Part) -> Markup {
    let block = part.kind == "instance";
    html! {
        div.entry data-kind="part" data-name=(part.name) x-show="shows($el)" style="display:none" {
            div.head {
                span.title { (part.name) }
                @if block {
                    span.tag { "block" }
                    @if !part.module.is_empty() { span.tag { (part.module) } }
                } @else {
                    span.tag { (part.kind) }
                    @if !part.class.is_empty() { span.tag { (part.class) } }
                }
                @if !part.size.is_empty() { span.size { (part.size) } }
                span.loc { (place(model, part.line)) }
            }
            @if !part.formula.is_empty() {
                div.row { span.k { "Size" } code { (part.formula) } }
            }
            @if !part.doc.is_empty() { div.desc { (part.doc) } }
            @if !part.pins.is_empty() {
                div.row {
                    span.k { "Pins" }
                    span.chips {
                        @for (pin, net) in &part.pins {
                            span.pin-chip {
                                span.pin-name { (pin) }
                                button.jump type="button" data-net=(net) { (net) }
                            }
                        }
                    }
                }
            }
            (intents_of(model, true, &part.name))
        }
    }
}

fn net_entry(model: &Model, net: &Net) -> Markup {
    html! {
        div.entry data-kind="net" data-name=(net.name) x-show="shows($el)" style="display:none" {
            div.head {
                span.title { (net.name) }
                span.tag { (net.role.words()) }
                span.loc { (net.pins.len()) @if net.pins.len() == 1 { " pin" } @else { " pins" } }
            }
            @if net.pins.is_empty() {
                div.note { "No part's pin is on it." }
            } @else {
                div.row {
                    span.k { "Connects" }
                    span.chips {
                        @for (part, pin) in &net.pins {
                            button.jump type="button" data-part=(part) { (part) "." (pin) }
                        }
                    }
                }
            }
            (intents_of(model, false, &net.name))
        }
    }
}

fn intent_entry(model: &Model, index: usize, intent: &IntentView) -> Markup {
    html! {
        div.entry data-kind="intent" data-name=(index) x-show="shows($el)" style="display:none" {
            div.head {
                span.tag { (intent.kind) }
                span.title { (intent.label) }
                span.loc { (place(model, intent.line)) }
            }
            pre.decl { code { (intent.declaration) } }
            @if intent.reason.is_empty() {
                div.why.none { "Its declaration gives no reason." }
            } @else {
                @for paragraph in intent.reason.split("\n\n") {
                    div.why { (paragraph.split_whitespace().collect::<Vec<_>>().join(" ")) }
                }
            }
            @if !intent.present {
                div.note {
                    "This variant lacks it"
                    @if !intent.when.is_empty() {
                        ": its " code { "when" } ", " code { (intent.when) } ", is false here"
                    }
                    "."
                }
            }
            @if !intent.missing.is_empty() {
                div.note {
                    "It names " (intent.missing.join(", ")) ", which the drawing lacks."
                }
            }
        }
    }
}

fn intent_row(index: usize, intent: &IntentView) -> Markup {
    let accent = accent(&intent.word);
    html! {
        button.row-btn.(accent).absent[!intent.present] type="button" data-intent=(index)
                title=(intent.kind)
                x-bind:aria-pressed="pinned($el)"
                x-bind:class="{ pinned: pinned($el) }"
                x-on:mouseenter="point($el)"
                x-on:mouseleave="point(null)"
                x-on:focus="point($el)"
                x-on:blur="point(null)"
                x-on:click="pin($el)" {
            span.main-lbl { (intent.label) }
        }
    }
}

/// The accent of a row of the intents of `word`, as the layout view's rows
/// have one a kind.
fn accent(word: &str) -> &'static str {
    match word {
        "symmetric" | "mirrored" => "acc-pair",
        "precise_match" | "moderate_match" | "minimal_match" | "preset_match" => "acc-match",
        "parasitic_symmetry" => "acc-wires",
        "sensitive" | "aggressor" | "speed_critical" | "resistance_critical" => "acc-net",
        "aging_critical" | "forward_biased" | "dummy_switch" => "acc-device",
        _ => "acc-group",
    }
}

/// A word or two for the kind of the intents of `word`, which a link to one
/// starts with.
fn short_kind(word: &str) -> &str {
    match word {
        "symmetric" => "symmetric",
        "mirrored" => "mirrored",
        "precise_match" => "precise",
        "moderate_match" => "moderate",
        "minimal_match" => "minimal",
        "parasitic_symmetry" => "parasitics",
        "aging_critical" => "aging",
        "sensitive" => "sensitive",
        "aggressor" => "aggressor",
        "speed_critical" => "speed",
        "resistance_critical" => "resistance",
        "forward_biased" => "forward biased",
        "dummy_switch" => "dummy",
        other => other,
    }
}

/// The first paragraph of `doc`, its lines joined.
fn first_paragraph(doc: &str) -> String {
    doc.split("\n\n")
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `value` with at most three decimals, as the renderer writes its
/// coordinates.
fn number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let text = format!("{rounded:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

#[derive(Serialize)]
struct ScriptModel<'a> {
    parts: Vec<&'a str>,
    nets: Vec<&'a str>,
    intents: Vec<ScriptIntent<'a>>,
}

#[derive(Serialize)]
struct ScriptIntent<'a> {
    parts: &'a [String],
    nets: &'a [String],
    present: bool,
}

/// What the script reads of the model, in inline-script-safe JSON via
/// [`view_common::json::to_script_json`].
#[must_use]
pub fn json(model: &Model) -> String {
    let payload = ScriptModel {
        parts: model.parts.iter().map(|part| part.name.as_str()).collect(),
        nets: model.nets.iter().map(|net| net.name.as_str()).collect(),
        intents: model
            .intents
            .iter()
            .map(|intent| ScriptIntent {
                parts: &intent.parts,
                nets: &intent.nets,
                present: intent.present,
            })
            .collect(),
    };
    view_common::json::to_script_json(&payload)
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
