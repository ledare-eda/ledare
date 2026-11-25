//! The view's HTML, written with maud: a fragment, the view alone, and a
//! whole page that holds one fragment and Alpine.
//!
//! The fragment's contract is the layout view's (ledare/view/layout/gds/html.rs,
//! `gds_view::html`): its style applies under its root element alone, whose
//! id is the program's to give; its script finds that root from where it
//! stands and defines no global name; it sets no style on the host's `html`
//! or `body`; it takes the host's width and a height in pixels of its own,
//! as T3 Code's frame refuses a height in `vh` or `100%`; and its colours are
//! the host's CSS variables, each with a fallback. It holds no Alpine: the
//! page includes Alpine once, and a host that composes fragments supplies it
//! (decisions/schematics.md, "The schematic view is a fragment that its host
//! supplies Alpine to, ...").
//!
//! The drawing and its zoom need no Alpine, so a host without it still shows
//! a drawing to pan and zoom. The panel, the inspector and the intents, is a
//! `<template>` that the script mounts once Alpine is there, at once or on
//! `alpine:init`, so that Alpine initializes it once, whichever starts first.

use std::fmt::Write as _;

use maud::{DOCTYPE, Markup, PreEscaped, html};

use crate::model::{ABSENT_GROUP, IntentView, Model, Net, Part};

/// The view's script, which the fragment holds inline.
pub const SCRIPT: &str = include_str!("schematic_view.js");

/// Alpine, at the version that package.json pins and pnpm-lock.yaml checks
/// by its integrity, which a whole page holds once.
pub const ALPINE: &str = alpine_js::ALPINE;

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

/// The id of a view of `title` where none is given: `schematic-view-`, the
/// title with each character but a letter, a digit, `-` and `_` written `-`,
/// and the first eight hexadecimal digits of `digest`, a hash of what the
/// view shows and how, so that two views of one block, as of two variants,
/// have ids of their own.
///
/// A copy of `gds_view::html::default_id` (ledare/view/layout/gds/html.rs), its
/// prefix aside, until the views share their HTML's helpers.
#[must_use]
pub fn default_id(title: &str, digest: &str) -> String {
    let stem: String = title
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    format!("schematic-view-{stem}-{}", &digest[..8.min(digest.len())])
}

/// A hash of what a view shows and how: the SHA-256 of `parts`, each its
/// length and then its bytes, in hexadecimal.
///
/// A copy of `gds_view::html::digest` (ledare/view/layout/gds/html.rs).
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
///
/// A copy of `gds_view::html::valid_id` (ledare/view/layout/gds/html.rs).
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

/// What the fragment says the drawing is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// The block or variant, `strongarm`.
    pub title: String,
    /// The process, `sky130A`.
    pub pdk: String,
}

/// The fragment of `model`, whose drawing is `svg`, the renderer's for a
/// page under `#id` ([`schematic_svg::render_embedded`]), which shows
/// `view_box`.
#[must_use]
pub fn fragment(
    model: &Model,
    heading: &Heading,
    svg: &str,
    view_box: [f64; 4],
    id: &str,
    height: u32,
) -> String {
    let style = style(id, height);
    let script = format!("{}\n", SCRIPT.trim_end());
    let present = model.intents.iter().filter(|intent| intent.present).count();
    let badge = if heading.pdk.is_empty() {
        heading.title.clone()
    } else {
        format!("{} \u{b7} {}", heading.title, heading.pdk)
    };
    html! {
        div id=(id) class="schematic-view" tabindex="-1" {
            style { (PreEscaped(style)) }
            div.bar {
                div.seg.zoom {
                    button.zoom-out type="button" title="Zoom out" aria-label="Zoom out" {
                        "\u{2212}"
                    }
                    button.fit type="button" title="Fit to view" { "Fit" }
                    button.zoom-in type="button" title="Zoom in" aria-label="Zoom in" { "+" }
                }
                div.meta {
                    span.badge { (badge) }
                }
            }
            div.body {
                div.frame {
                    div.scroller {
                        div.content {
                            (PreEscaped(svg))
                            (marks(model, view_box))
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
            script type="application/json" { (PreEscaped(json(model))) }
            script { (PreEscaped(script)) }
        }
    }
    .into_string()
}

/// A whole page, titled `title`, that holds `fragment` and Alpine, after
/// it, which starts once the page's fragments have run their scripts. Its
/// colour scheme is the reader's, light or dark, which the fragment's
/// fallbacks follow where no host gives its colours.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                title { (title) }
                style { (PreEscaped(
                    ":root{color-scheme:light dark}\
                     body{margin:8px;background:var(--background,Canvas);\
                     color:var(--foreground,CanvasText);\
                     font-family:var(--font-sans,system-ui,sans-serif)}"
                )) }
            }
            body {
                (PreEscaped(fragment))
                script { (PreEscaped(alpine())) }
            }
        }
    }
    .into_string()
}

/// Alpine's text, which a `<script>` holds as it is.
fn alpine() -> &'static str {
    debug_assert!(!ALPINE.contains("</script"), "Alpine would end its script");
    ALPINE
}

/// The marks of each intent over the drawing: a dashed box around each of
/// its parts and a pair's axis, which the script shows for the intent that
/// is pointed at or pinned.
fn marks(model: &Model, view_box: [f64; 4]) -> Markup {
    // The drawing's box, each number as Rust writes it, which reads back
    // to the drawing's own (schematic_svg::EmbeddedSvg, `view_box`).
    let [x, y, w, h] = view_box;
    let view_box = format!("{x} {y} {w} {h}");
    html! {
        svg.marks xmlns="http://www.w3.org/2000/svg" viewBox=(view_box) aria-hidden="true" {
            @for (index, intent) in model.intents.iter().enumerate() {
                @if !intent.boxes.is_empty() || intent.axis.is_some() {
                    g data-intent=(index) {
                        // Each element closed, as an SVG's in HTML has no
                        // void elements: `<rect ...>` alone would hold the
                        // next.
                        @for [bx, by, bw, bh] in &intent.boxes {
                            rect x=(number(*bx)) y=(number(*by)) width=(number(*bw))
                                height=(number(*bh)) rx="6" {}
                        }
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

/// What the script reads of the model, in JSON that a `<script>` holds: the
/// parts' and the nets' names, which another view's selection is followed
/// by where the drawing has what it names, and each intent's parts and
/// nets, which pointing at or pinning it marks.
pub fn json(model: &Model) -> String {
    let parts: Vec<&str> = model.parts.iter().map(|part| part.name.as_str()).collect();
    let nets: Vec<&str> = model.nets.iter().map(|net| net.name.as_str()).collect();
    let mut out = String::from("{\"parts\":");
    strings(&mut out, &parts);
    out.push_str(",\"nets\":");
    strings(&mut out, &nets);
    out.push_str(",\"intents\":[");
    for (i, intent) in model.intents.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"parts\":");
        strings(&mut out, &intent.parts);
        out.push_str(",\"nets\":");
        strings(&mut out, &intent.nets);
        let _ = write!(out, ",\"present\":{}}}", intent.present);
    }
    out.push_str("]}");
    out
}

fn strings<S: AsRef<str>>(out: &mut String, values: &[S]) {
    out.push('[');
    for (i, value) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        string(out, value.as_ref());
    }
    out.push(']');
}

/// `value` as a JSON string that a `<script>` may hold: `<` escaped, so that
/// no `</script>` ends it.
///
/// A copy of `gds_view::json::write_string` (ledare/view/layout/gds/json.rs).
fn string(out: &mut String, value: &str) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// The fragment's style, every rule under `#id`. The bar, the zoom's
/// buttons, the inspector, the side panel and its rows are copies of the
/// layout view's (ledare/view/layout/html.rs, `fragment`), each
/// marked so, until the views share their style; the rest is the
/// schematic's own.
fn style(id: &str, height: u32) -> String {
    let border = "var(--border,rgba(128,128,128,.35))";
    let mono = "var(--font-mono,ui-monospace,monospace)";
    let mut css = String::new();
    // The root, and the colours of what is selected and of an intent's
    // marks, from the host's theme.
    let _ = write!(
        css,
        "#{id}{{--sv-select:var(--primary,#2563eb);--sv-intent:var(--warning,#d97706);\
         display:flex;flex-direction:column;height:{height}px;min-width:0;box-sizing:border-box;\
         font:12px/1.4 var(--font-sans,system-ui,sans-serif);color:inherit;direction:ltr;\
         touch-action:pan-x pan-y}}\
         #{id}:focus{{outline:none}}\
         #{id} *{{box-sizing:border-box}}"
    );
    // The bar and the zoom's buttons: a copy of the layout view's `.bar`.
    let _ = write!(
        css,
        "#{id}>.bar{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;\
         padding:0 0 6px;flex:none;touch-action:pan-x pan-y}}\
         #{id}>.bar>.seg{{display:inline-flex;border:1px solid {border};\
         border-radius:var(--radius,6px);overflow:hidden;\
         background:var(--secondary,rgba(128,128,128,.12))}}\
         #{id}>.bar>.seg>button{{appearance:none;border:0;background:transparent;\
         color:inherit;font:11.5px/1 var(--font-sans,system-ui,sans-serif);\
         padding:5px 9px;cursor:pointer;touch-action:manipulation}}\
         #{id}>.bar>.seg>button+button{{border-left:1px solid {border}}}\
         #{id}>.bar>.seg>button:hover:not(:disabled){{background:var(--accent-surface,rgba(128,128,128,.2))}}\
         #{id}>.bar>.seg>button:disabled{{opacity:.38;cursor:default}}\
         #{id}>.bar>.meta{{margin-left:auto;display:flex;gap:10px;align-items:center;\
         font-size:11.5px;min-width:0}}\
         #{id}>.bar>.meta>.badge{{padding:2px 6px;border-radius:4px;\
         background:var(--secondary,rgba(128,128,128,.16));font-weight:600;\
         white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}"
    );
    // The body: the drawing, the inspector below it and the intents beside
    // it where the view is wide; the intents beside the inspector below the
    // drawing where it is narrower, and a strip of them where it is
    // narrowest (the script sets `compact` and `narrow`).
    let _ = write!(
        css,
        "#{id}>.body{{flex:1;min-height:0;display:grid;gap:8px;\
         grid-template-columns:minmax(0,1fr) 268px;grid-template-rows:minmax(0,1fr) 116px;\
         grid-template-areas:\"stage side\" \"inspector side\"}}\
         #{id}.compact>.body{{grid-template-columns:minmax(0,5fr) minmax(0,7fr);\
         grid-template-rows:minmax(0,1fr) 128px;grid-template-areas:\"stage stage\" \"side inspector\"}}\
         #{id}.narrow>.body{{grid-template-columns:minmax(0,1fr);gap:6px;\
         grid-template-rows:minmax(0,1fr) 32px 120px;\
         grid-template-areas:\"stage\" \"side\" \"inspector\"}}\
         #{id}>.body>.panes{{display:contents}}"
    );
    // The drawing in a frame that scrolls natively, as the layout view's
    // `.scroller` does, so that a trackpad's pan keeps its inertia; the
    // marks of an intent over it.
    let _ = write!(
        css,
        "#{id}>.body>.frame{{grid-area:stage;position:relative;min-width:0;min-height:0;\
         border-radius:var(--radius,6px);overflow:hidden;border:1px solid {border}}}\
         #{id}>.body>.frame>.scroller{{position:absolute;inset:0;overflow:auto;\
         scrollbar-width:none;overscroll-behavior:auto;direction:ltr;touch-action:pan-x pan-y}}\
         #{id}>.body>.frame>.scroller::-webkit-scrollbar{{display:none}}\
         #{id}>.body>.frame>.scroller.pannable{{cursor:grab}}\
         #{id}>.body>.frame>.scroller.dragging{{cursor:grabbing}}\
         #{id}>.body>.frame>.scroller>.content{{position:relative;width:100%;height:100%}}\
         #{id}>.body>.frame>.scroller>.content>svg{{position:absolute;inset:0;width:100%;\
         height:100%;display:block;user-select:none;-webkit-user-select:none}}\
         #{id} svg.marks{{pointer-events:none;overflow:visible}}\
         #{id} svg.marks>g{{display:none}}\
         #{id} svg.marks>g.on{{display:inline}}\
         #{id} svg.marks rect{{fill:none;stroke:var(--sv-intent);stroke-width:1.5;\
         stroke-dasharray:5 3;vector-effect:non-scaling-stroke}}\
         #{id} svg.marks line{{stroke:var(--sv-intent);stroke-width:1.3;\
         stroke-dasharray:9 4 2 4;vector-effect:non-scaling-stroke}}"
    );
    // What is pointed at, selected or of an intent, in its colour over the
    // drawing's own style. Nothing else changes: no opacity, under which the
    // drawing's overlapping lines show through each other.
    let s = format!("#{id} svg.schematic");
    let _ = write!(
        css,
        "{s} [data-net],{s} [data-part]{{cursor:pointer}}\
         {s} .wire:is(.is-hover,.is-sel){{stroke:var(--sv-select);stroke-width:2.6}}\
         {s} .wire.is-intent{{stroke:var(--sv-intent);stroke-width:2.6}}\
         {s} .junction:is(.is-hover,.is-sel){{fill:var(--sv-select)}}\
         {s} .junction.is-intent{{fill:var(--sv-intent)}}\
         {s} .pin-target:is(.is-hover,.is-sel) .pin-hit{{fill:var(--sv-select)}}\
         {s} .pin-target.is-intent .pin-hit{{fill:var(--sv-intent)}}\
         {s} :is(.label,.flag):is(.is-hover,.is-sel) :is(line,polyline,.flag-body){{stroke:var(--sv-select)}}\
         {s} :is(.label,.flag):is(.is-hover,.is-sel) text{{fill:var(--sv-select)}}\
         {s} :is(.label,.flag).is-intent :is(line,polyline,.flag-body){{stroke:var(--sv-intent)}}\
         {s} :is(.label,.flag).is-intent text{{fill:var(--sv-intent)}}\
         {s} .part:is(.is-hover,.is-sel) :is(.outline,.inst-body,.pin,.thin,.mark,.mark-bubble){{stroke:var(--sv-select)}}\
         {s} .part:is(.is-hover,.is-sel) .fill{{fill:var(--sv-select);stroke:var(--sv-select)}}\
         {s} .part:is(.is-hover,.is-sel) .part-name{{fill:var(--sv-select)}}\
         {s} .part.is-sel :is(.outline,.inst-body){{stroke-width:2.6}}\
         {s} .part.is-intent :is(.outline,.inst-body,.pin,.thin,.mark,.mark-bubble){{stroke:var(--sv-intent)}}\
         {s} .part.is-intent .fill{{fill:var(--sv-intent);stroke:var(--sv-intent)}}\
         {s} .part.is-intent .part-name{{fill:var(--sv-intent)}}"
    );
    // The inspector: a copy of the layout view's `.inspector`, its head,
    // tags, place, reason and links.
    let _ = write!(
        css,
        "#{id} .inspector{{grid-area:inspector;min-width:0;min-height:0;overflow-y:auto;\
         padding:7px 10px;border-radius:var(--radius,6px);border:1px solid {border};\
         background:var(--card,rgba(128,128,128,.08));font-size:11.5px;line-height:1.38;\
         touch-action:pan-y}}\
         #{id} .inspector .head{{display:flex;gap:6px;align-items:center;flex-wrap:wrap;\
         margin-bottom:4px}}\
         #{id} .inspector .head>.title{{font-weight:600}}\
         #{id} .inspector .head>.tag{{padding:1px 5px;border-radius:4px;font-size:10px;\
         font-weight:600;font-family:{mono};background:var(--secondary,rgba(128,128,128,.2))}}\
         #{id} .inspector .head>.size{{font-family:{mono};font-size:10.5px}}\
         #{id} .inspector .head>.loc{{margin-left:auto;font-family:{mono};font-size:10.5px;\
         opacity:.7}}\
         #{id} .inspector .desc{{opacity:.9}}\
         #{id} .inspector .hint{{margin-top:4px;opacity:.65}}\
         #{id} .inspector kbd{{font:10px {mono};padding:0 3px;border-radius:3px;\
         border:1px solid {border}}}\
         #{id} .inspector .why{{margin-top:4px;padding:3px 7px;\
         border-left:2px solid var(--border,rgba(148,163,184,.55));opacity:.85;font-style:italic}}\
         #{id} .inspector .why.none{{opacity:.6}}\
         #{id} .inspector .note{{margin-top:4px;opacity:.75}}\
         #{id} .inspector code{{font:10.5px {mono};\
         background:var(--code-background,rgba(128,128,128,.2));padding:0 3px;border-radius:3px}}\
         #{id} .inspector pre.decl{{margin:2px 0 0;padding:4px 7px;border-radius:4px;\
         background:var(--code-background,rgba(128,128,128,.16));white-space:pre-wrap;\
         overflow-wrap:anywhere;font:10.5px/1.4 {mono}}}\
         #{id} .inspector pre.decl>code{{background:none;padding:0;font:inherit}}\
         #{id} .inspector .row{{display:flex;gap:8px;align-items:baseline;margin-top:3px}}\
         #{id} .inspector .k{{flex:none;width:54px;font-size:9.5px;text-transform:uppercase;\
         letter-spacing:.06em;opacity:.65}}\
         #{id} .inspector .chips{{display:inline-flex;gap:4px 8px;flex-wrap:wrap;\
         align-items:center;min-width:0}}\
         #{id} .inspector .pin-chip{{display:inline-flex;gap:3px;align-items:center}}\
         #{id} .inspector .pin-name{{font:10px {mono};opacity:.7}}\
         #{id} .inspector .jump{{appearance:none;font:10px/1.2 {mono};padding:1.5px 5px;\
         border:1px solid {border};border-radius:3px;\
         background:var(--code-background,rgba(128,128,128,.16));color:inherit;cursor:pointer}}\
         #{id} .inspector .jump:hover{{border-color:currentColor}}\
         #{id} .inspector .jump:focus-visible{{outline:2px solid var(--ring,#60a5fa);\
         outline-offset:1px}}"
    );
    // The intents: a copy of the layout view's `.sidebar`, its groups'
    // heads (`li.layer-group`) and its rows (`.row-btn`), their accents and
    // a pinned row's ring.
    let _ = write!(
        css,
        "#{id} .sidebar{{grid-area:side;display:flex;flex-direction:column;min-width:0;\
         min-height:0;border-radius:var(--radius,6px);border:1px solid {border};\
         background:var(--card,rgba(128,128,128,.06));overflow:hidden;touch-action:pan-x pan-y}}\
         #{id} .sidebar>.head{{flex:none;display:flex;gap:6px;align-items:center;\
         padding:6px 9px 5px;font-size:11px;font-weight:600;border-bottom:1px solid {border}}}\
         #{id} .sidebar>.head>.count{{font-weight:400;opacity:.6}}\
         #{id} .sidebar>.none{{margin:0;padding:8px 9px;opacity:.65}}\
         #{id} .sidebar>.panel{{flex:1;min-height:0;min-width:0;overflow-y:auto;\
         overflow-x:hidden;padding:4px;margin:0;list-style:none;touch-action:pan-y}}\
         #{id} .sidebar>.panel>li.group{{margin:0 0 4px;flex:none;min-width:0}}\
         #{id} .sidebar>.panel>li.group>.label{{font-size:10px;font-weight:600;opacity:.68;\
         padding:4px 4px 2px;letter-spacing:.03em;white-space:nowrap;overflow:hidden;\
         text-overflow:ellipsis}}\
         #{id} .sidebar>.panel>li.group>.items{{display:flex;flex-wrap:wrap;gap:3px;min-width:0}}\
         #{id} .sidebar .row-btn{{display:inline-flex;align-items:center;max-width:100%;\
         height:22px;padding:0 6px;border:1px solid var(--border,rgba(128,128,128,.25));\
         border-left:2.5px solid transparent;border-radius:4px;background:transparent;\
         color:inherit;font:11px/1 {mono};text-align:left;cursor:pointer;white-space:nowrap;\
         overflow:hidden;touch-action:manipulation}}\
         #{id} .sidebar .row-btn .main-lbl{{overflow:hidden;text-overflow:ellipsis}}\
         #{id} .sidebar .row-btn.acc-pair{{border-left-color:#93c5fd}}\
         #{id} .sidebar .row-btn.acc-match{{border-left-color:#c4b5fd}}\
         #{id} .sidebar .row-btn.acc-wires{{border-left-color:#6ee7b7}}\
         #{id} .sidebar .row-btn.acc-net{{border-left-color:#fbbf24}}\
         #{id} .sidebar .row-btn.acc-device{{border-left-color:#fb923c}}\
         #{id} .sidebar .row-btn.acc-group{{border-left-color:#818cf8}}\
         #{id} .sidebar .row-btn.absent{{border-left-color:transparent;opacity:.55}}\
         #{id} .sidebar .row-btn.absent .main-lbl{{text-decoration:line-through}}\
         #{id} .sidebar .row-btn:hover{{background:var(--accent-surface,rgba(128,128,128,.18))}}\
         #{id} .sidebar .row-btn.pinned{{background:var(--accent-surface,rgba(128,128,128,.28));\
         box-shadow:inset 0 0 0 1px var(--ring,#60a5fa)}}\
         #{id} .sidebar .row-btn:focus-visible{{outline:2px solid var(--ring,#60a5fa);\
         outline-offset:-2px}}\
         #{id}.narrow .sidebar{{flex-direction:row;align-items:center;padding:0 4px;gap:6px}}\
         #{id}.narrow .sidebar>.head{{border-bottom:0;border-right:1px solid {border};\
         padding:0 8px 0 4px;align-self:stretch}}\
         #{id}.narrow .sidebar>.panel{{display:flex;flex-direction:row;align-items:center;\
         gap:4px;overflow-x:auto;overflow-y:hidden;padding:0 2px;scrollbar-width:none;\
         touch-action:pan-x}}\
         #{id}.narrow .sidebar>.panel::-webkit-scrollbar{{display:none}}\
         #{id}.narrow .sidebar>.panel>li.group{{display:flex;align-items:center;gap:4px;\
         margin:0}}\
         #{id}.narrow .sidebar>.panel>li.group>.label{{padding:0 0 0 6px}}\
         #{id}.narrow .sidebar>.panel>li.group>.items{{flex-wrap:nowrap}}"
    );
    css
}
