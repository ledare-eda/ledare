// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schematic view's HTML, written with `maud` and [`view_common::html`]:
//! one self-contained Declarative Shadow DOM fragment (embedding the root and
//! each distinct drawn child module once) and a standalone page that holds one
//! fragment and Alpine.
//!
//! The root drawing and its zoom need no Alpine, so a host without it still
//! shows a drawing to pan and zoom. The panel (the inspector, the intents and
//! hierarchical navigation) is a `<template>` inside the Shadow Root that the
//! script mounts and initializes once Alpine is there, at once or on
//! `alpine:init`, so that Alpine initializes it once, whichever starts first.
//! Child modules wait in inert `<template class="level-tpl">` elements until
//! first visited.

use std::collections::BTreeMap;

use maud::{Markup, PreEscaped, html};
use serde::Serialize;

use crate::model::{
    ABSENT_GROUP, ChildLink, IntentView, Model, Net, NetRole, Part, PortGroupView, PortItem,
    PortView,
};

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

/// The schematic view's root element id and height override.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The root element id, or [`default_id`] when omitted.
    pub id: Option<String>,
    /// Explicit height in CSS pixels. Otherwise standalone browser pages
    /// fill the viewport, and embedded views use [`DEFAULT_HEIGHT`].
    pub height: Option<u32>,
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

/// One rendered module level of a view: the root, or a distinct drawn child
/// module embedded once in the same fragment.
pub struct Level<'a> {
    /// The module's view model.
    pub model: &'a Model,
    /// Display title for breadcrumbs and the head bar badge.
    pub title: &'a str,
    /// Cross-probing group (`<block>@<pdk>` or `<title>@<pdk>`).
    pub probe_group: String,
    /// Embedded SVG (`schematic_svg::render_embedded`).
    pub svg: &'a str,
    /// The SVG's `viewBox`, `[x, y, width, height]`.
    pub view_box: [f64; 4],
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
    let group = probe_group
        .map(str::to_owned)
        .unwrap_or_else(|| view_common::html::probe_group(&heading.title, &heading.pdk));
    let root = Level {
        model,
        title: &heading.title,
        probe_group: group,
        svg,
        view_box,
    };
    fragment_with_levels(&root, &[], heading, id, height, false)
}

/// The Declarative Shadow DOM fragment of `root` and its distinct drawn
/// `children` (embedded once each inside lazy `<template class="level-tpl">`
/// elements and navigated within the view's Alpine component).
///
/// When `children` is empty, emits a single-level fragment, with no
/// breadcrumb or hierarchy wrappers.
/// `fixed_height` records an explicit height that a tabbed page should honor.
#[must_use]
pub fn fragment_with_levels(
    root: &Level<'_>,
    children: &[Level<'_>],
    heading: &Heading,
    id: &str,
    height: u32,
    fixed_height: bool,
) -> String {
    let script = format!("{}\n", SCRIPT.trim_end());
    let has_hierarchy = !children.is_empty();
    let badge = if heading.pdk.is_empty() {
        heading.title.clone()
    } else {
        format!("{} \u{b7} {}", heading.title, heading.pdk)
    };
    let shadow_body = html! {
        div.bar {
            (view_common::html::zoom_controls())
            @if has_hierarchy {
                nav.crumbs aria-label="Hierarchy" hidden {}
            }
            div.meta {
                span.badge { (badge) }
            }
        }
        div.body {
            div.frame {
                div.scroller {
                    div.content data-module=[has_hierarchy.then_some(0usize)] {
                        (PreEscaped(root.svg))
                        (marks(root.model, root.view_box, id))
                    }
                }
            }
            template.panes {
                div.panes x-data="$el.ledareSchematicView()" x-effect="paint()" {
                    @if has_hierarchy {
                        div.level-pane data-module="0" {
                            (level_panels(root.model, false))
                        }
                    } @else {
                        (level_panels(root.model, false))
                    }
                }
            }
            @for (offset, child) in children.iter().enumerate() {
                @let module_index = offset + 1;
                @let marks_id = format!("{id}-m{module_index}");
                template.level-tpl data-module=(module_index) {
                    div.content data-module=(module_index) {
                        (PreEscaped(child.svg))
                        (marks(child.model, child.view_box, &marks_id))
                    }
                    div.level-pane data-module=(module_index) {
                        (level_panels(child.model, true))
                    }
                }
            }
        }
    };
    view_common::html::shadow_fragment_hosted_with_light(
        id,
        "schematic-view",
        &root.probe_group,
        &format!("display:block;height:{height}px"),
        Some("-1"),
        fixed_height,
        CSS,
        shadow_body,
        &json_with_levels(root, children, heading),
        None,
        Some(&script),
    )
}

fn level_panels(model: &Model, is_child: bool) -> Markup {
    let present = model.intents.iter().filter(|intent| intent.present).count();
    let port_count: usize = model
        .port_items
        .iter()
        .map(|item| match item {
            PortItem::Group(group) => group.ports.len(),
            PortItem::Port(_) => 1,
        })
        .sum();
    html! {
        div.inspector aria-live="polite"
            x-on:click="jump($event)"
            x-on:pointerover="peek($event)"
            x-on:pointerout="peek(null)" {
            (idle(model, is_child))
            @for part in &model.parts { (part_entry(model, part)) }
            @for net in &model.nets { (net_entry(model, net, is_child)) }
            @for item in &model.port_items {
                @if let PortItem::Group(group) = item {
                    (port_group_entry(model, group))
                }
            }
            @for (index, intent) in model.intents.iter().enumerate() {
                (intent_entry(model, index, intent))
            }
        }
        div.sidebar {
            div.head.tabs role="tablist" aria-label="Sidebar" {
                button.tab type="button" role="tab" data-tab="intents"
                    x-bind:class="{ active: tab === 'intents' }"
                    x-bind:aria-selected="tab === 'intents'"
                    x-on:click="setTab('intents')" {
                    "Intents " span.count { (present) }
                }
                button.tab type="button" role="tab" data-tab="ports"
                    x-bind:class="{ active: tab === 'ports' }"
                    x-bind:aria-selected="tab === 'ports'"
                    x-on:click="setTab('ports')" {
                    "Ports " span.count { (port_count) }
                }
            }
            @if model.intents.is_empty() {
                p.none x-show="tab === 'intents'" { "The schematic states no intents." }
            } @else {
                ul.panel.intents-panel x-show="tab === 'intents'" {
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
            @if model.port_items.is_empty() {
                p.none x-show="tab === 'ports'" style="display:none" {
                    "The schematic declares no ports."
                }
            } @else {
                ul.panel.ports-panel x-show="tab === 'ports'" style="display:none" {
                    @for item in &model.port_items {
                        @match item {
                            PortItem::Group(group) => { (port_group_row(group)) }
                            PortItem::Port(port) => {
                                li.port-item { (port_row(port, false)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Where a host's annotation stands in the drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum Anchor {
    /// A net, where the drawing shows it ([`crate::model::anchors`]).
    Net(String),
    /// A part, at the middle of its box's top.
    Part(String),
    /// A part's pin, at its end.
    Pin {
        /// The part.
        part: String,
        /// Its pin.
        pin: String,
    },
    /// A point of the drawing, in its user units.
    Point([f64; 2]),
}

/// A host's annotation of the drawing: `text` in a tag at its anchor, in
/// the drawing's coordinates, so that it pans and zooms with it, of the
/// classes `class`, which the host's style may colour; and where `mark` is
/// set, the net or the part that it stands at marked (`is-note`). A view's
/// script draws them, and a host may give others at any time
/// (`js/notes.mjs`, `annotate`).
#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    /// Where it stands.
    pub at: Anchor,
    /// What it says.
    pub text: String,
    /// Its classes, as a `class` attribute writes them.
    pub class: String,
    /// Whether the net or the part at it is marked.
    pub mark: bool,
}

/// How tall a view of a scene alone is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Height {
    /// A height in CSS pixels.
    Pixels(u32),
    /// The host's whole width, and the drawing's own proportion there, at
    /// most `most` CSS pixels and at least `least`; of a view that opens
    /// levels, the proportion of the tallest of its own drawing and the
    /// levels' ([`SceneOptions::level_boxes`]), so that its box keeps one
    /// width and one height at every level, and each level is fitted at
    /// least as large as its own proportion would draw it.
    Drawing {
        /// The least height.
        least: u32,
        /// The most height.
        most: u32,
    },
}

/// What a view of a scene alone ([`scene_fragment`]) is written with.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneOptions {
    /// Its height.
    pub height: Height,
    /// Whether it has zoom buttons and "Fit", over the drawing's corner.
    pub zoom_buttons: bool,
    /// Its annotations, which its script draws once it mounts.
    pub annotations: Vec<Annotation>,
    /// The names by which the page's other views know some of the
    /// drawing's nets and parts, each `net:<name>` or `part:<name>`: a
    /// bench's fixture's nets that the block under test's ports are on, by
    /// the ports' names. Where any is given, the view tells the page what is
    /// selected by its first name there, or tells nothing selected where it
    /// has none, and follows another view's selection by them.
    pub outside: Vec<(String, Vec<String>)>,
    /// The probe group of the views whose selection it tells and follows,
    /// `data-probe-group` ([`view_common::html::probe_group`]); none where
    /// empty.
    pub probe_group: String,
    /// Whether the fragment holds the script; a host that holds several
    /// views holds it once ([`shared`]).
    pub script: bool,
    /// What its breadcrumb calls its own drawing, where it has levels to
    /// open: a fixture's name, a block's.
    pub title: String,
    /// The parts that open a level of the levels that its host holds once
    /// ([`shared_levels`]), each by the level's index and title: a fixture's
    /// block under test, which opens the block's own drawing. A view with
    /// any has a breadcrumb in its frame, shown once the reader descends.
    pub children: Vec<SceneChild>,
    /// The view boxes of the levels that it may show besides its own
    /// drawing, `[x, y, width, height]`, whose tallest gives its box's
    /// height where it follows its drawing's proportion ([`Height::Drawing`]).
    pub level_boxes: Vec<[f64; 4]>,
}

/// A part of a view of a scene alone that opens a level that its host holds
/// once ([`shared_levels`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneChild {
    /// The part, an instance of a block.
    pub part: String,
    /// The level that it opens, by its index from 1.
    pub level: usize,
    /// The level's title, which the breadcrumb names.
    pub title: String,
}

impl Default for SceneOptions {
    fn default() -> Self {
        SceneOptions {
            height: Height::Pixels(DEFAULT_HEIGHT),
            zoom_buttons: true,
            annotations: Vec::new(),
            outside: Vec::new(),
            probe_group: String::new(),
            script: true,
            title: String::new(),
            children: Vec::new(),
            level_boxes: Vec::new(),
        }
    }
}

/// The fragment of a scene alone, of `model` ([`crate::model::scene_model`]),
/// as a bench's fixture is: its drawing, `svg`, the renderer's for a page
/// ([`schematic_svg::render_embedded`]), which shows `view_box`, to pan and
/// zoom, point at and select in, and its host's annotations; no bar, and no
/// panel, as it has no intents and its host says what its parts and nets
/// are to it.
#[must_use]
pub fn scene_fragment(
    model: &Model,
    svg: &str,
    view_box: [f64; 4],
    id: &str,
    options: &SceneOptions,
) -> String {
    scene_view(Some((model, svg)), None, view_box, id, options)
}

/// The fragment of a view of a scene alone whose drawing is the level
/// `level` of those that its host holds once ([`shared_levels`]), which
/// shows `view_box`, its parts' openings the level's own: a block's
/// drawing, which the block's fixtures' views open too, held once. The
/// script fills it in from the level's template when its host places it
/// (`js/main.mjs`, `place`); written without one, it shows nothing.
#[must_use]
pub fn level_fragment(
    level: usize,
    view_box: [f64; 4],
    id: &str,
    options: &SceneOptions,
) -> String {
    scene_view(None, Some(level), view_box, id, options)
}

fn scene_view(
    drawn: Option<(&Model, &str)>,
    level: Option<usize>,
    view_box: [f64; 4],
    id: &str,
    options: &SceneOptions,
) -> String {
    let script = format!("{}\n", SCRIPT.trim_end());
    let levels = level.is_some() || !options.children.is_empty();
    // The drawing's proportion at the host's width, within its heights, or
    // a height of its own.
    let (host, frame) = match options.height {
        Height::Pixels(height) => (
            format!("display:block;height:{height}px"),
            "height:100%".to_owned(),
        ),
        Height::Drawing { least, most } => {
            // The tallest proportion of every level that it may show, so
            // that its box neither narrows nor changes its height as the
            // reader descends; its width the host's, which a proportion
            // and a most height would otherwise narrow.
            let [w, h] = std::iter::once(&view_box)
                .chain(&options.level_boxes)
                .map(|[_, _, w, h]| [w.max(1.0), h.max(1.0)])
                .fold([1.0, 0.0], |tallest: [f64; 2], [w, h]| {
                    if h * tallest[0] > tallest[1] * w {
                        [w, h]
                    } else {
                        tallest
                    }
                });
            (
                "display:block".to_owned(),
                format!(
                    "width:100%;aspect-ratio:{} / {};min-height:{least}px;max-height:{most}px",
                    number(w),
                    number(h)
                ),
            )
        }
    };
    let [x, y, w, h] = view_box;
    let notes_box = format!("{x} {y} {w} {h}");
    let shadow_body = html! {
        div.body.alone {
            div.frame style=[(!frame.is_empty()).then_some(&frame)] {
                div.scroller {
                    @if let Some((model, svg)) = drawn {
                        div.content {
                            (PreEscaped(svg))
                            (marks(model, view_box, id))
                            svg.notes xmlns="http://www.w3.org/2000/svg" viewBox=(notes_box) aria-hidden="true" {}
                        }
                    } @else {
                        div.content data-level=[level] {}
                    }
                }
                @if levels {
                    nav.crumbs aria-label="Hierarchy" hidden {}
                }
                @if options.zoom_buttons {
                    div.float { (view_common::html::zoom_controls()) }
                }
            }
        }
    };
    view_common::html::shadow_fragment_hosted(
        id,
        "schematic-view",
        &options.probe_group,
        &host,
        Some("-1"),
        CSS,
        shadow_body,
        &match drawn {
            Some((model, _)) => json_with(model, options),
            None => json_of_level(level.unwrap_or_default(), options),
        },
        options.script.then_some(script.as_str()),
    )
}

/// Views written without their script ([`SceneOptions::script`]), which
/// their host holds once, in an element of the class `schematic-views`:
/// the views in a template, of which the script, after it, places copies
/// where the host asks (`js/main.mjs`, `place`), each with an id of its
/// own, so that one view may stand in several places of the page. Each
/// view's Shadow Root's template is held as `data-shadowrootmode`, which no
/// parser attaches inside the host's template and a copy then would lose;
/// `place` attaches it to the copy.
#[must_use]
pub fn shared(views: &[String]) -> String {
    shared_with_levels(views, "")
}

/// [`shared`], with the levels that its views open, `levels`
/// ([`shared_levels`]), held once however many views open them.
#[must_use]
pub fn shared_with_levels(views: &[String], levels: &str) -> String {
    let script = SCRIPT.trim_end();
    html! {
        div.schematic-views hidden {
            template {
                @for view in views {
                    (PreEscaped(view.replacen(
                        "<template shadowrootmode=\"open\">",
                        "<template data-shadowrootmode=\"open\">",
                        1,
                    )))
                }
            }
            (PreEscaped(levels))
            script {
                (PreEscaped("(function(__ledareHost,__ledareHostId){"))
                (PreEscaped(script))
                (PreEscaped("\n})(this&&this.nodeType===1?this:null,null);"))
            }
        }
    }
    .into_string()
}

/// The levels that the views of a [`shared_with_levels`] open, each once,
/// numbered from 1 in the order of `levels`: a block's drawing first, and
/// each distinct drawn module below it, as a [`crate::Hierarchy`] orders
/// them, so that an instance that the `i`th level's model links to the
/// child of index `m` opens the level `m + 1`. Each is an inert
/// `<template class="level-tpl">` of its drawing, its marks under the ids
/// `level-<index>`, and a layer for its host's annotations, of which the
/// script imports a copy into each view that opens it; and what the script
/// reads of each, in a `<script class="levels">`: its title, its probe
/// group, its parts, nets and intents, the levels that its instances open
/// and its anchors.
#[must_use]
pub fn shared_levels(levels: &[Level<'_>]) -> String {
    let modules: Vec<ScriptChildModule<'_>> = levels
        .iter()
        .map(|level| ScriptChildModule {
            title: level.title,
            probe_group: level.probe_group.as_str(),
            parts: level.model.parts.iter().map(|p| p.name.as_str()).collect(),
            nets: level.model.nets.iter().map(|n| n.name.as_str()).collect(),
            intents: script_intents(level.model),
            port_groups: script_port_groups(level.model),
            instances: script_instances(level.model, 1),
            anchors: script_anchors(level.model),
        })
        .collect();
    let json = view_common::json::to_script_json(&SharedLevels { modules });
    html! {
        @for (offset, level) in levels.iter().enumerate() {
            @let index = offset + 1;
            @let [x, y, w, h] = level.view_box;
            template.level-tpl data-module=(index) {
                div.content data-module=(index) {
                    (PreEscaped(level.svg))
                    (marks(level.model, level.view_box, &format!("level-{index}")))
                    svg.notes xmlns="http://www.w3.org/2000/svg" viewBox=(format!("{x} {y} {w} {h}")) aria-hidden="true" {}
                }
            }
        }
        script.levels type="application/json" { (PreEscaped(json)) }
    }
    .into_string()
}

#[derive(Serialize)]
struct SharedLevels<'a> {
    modules: Vec<ScriptChildModule<'a>>,
}

/// A whole page with the fragment and Alpine, sized to the browser viewport
/// unless an explicit height was requested or T3 Code supplies its inline theme.
#[must_use]
pub fn page(title: &str, fragment: &str, fill_viewport: bool) -> String {
    view_common::html::viewer_page(title, fragment, fill_viewport)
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
fn idle(model: &Model, is_child: bool) -> Markup {
    let doc = first_paragraph(&model.doc);
    let has_openable = model
        .parts
        .iter()
        .any(|part| matches!(part.child, Some(ChildLink::Drawn { .. })));
    html! {
        div.entry data-kind="idle" x-show="shows($el)" {
            @if !doc.is_empty() { div.desc { (doc) } }
            div.hint {
                "Point at a net or a part; click to select it."
                @if has_openable && is_child {
                    " Double-click a block to open it; press " kbd { "Backspace" } " to go up."
                } @else if has_openable {
                    " Double-click a block to open it."
                } @else if is_child {
                    " Press " kbd { "Backspace" } " to go up."
                }
                " Pinch, or scroll with "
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
    let tag_module = match &part.child {
        Some(ChildLink::Drawn { title, .. }) if !title.is_empty() => title.as_str(),
        Some(ChildLink::Undrawn { title, .. }) if !title.is_empty() => title.as_str(),
        _ => part.module.as_str(),
    };
    html! {
        div.entry data-kind="part" data-name=(part.name) x-show="shows($el)" style="display:none" {
            div.head {
                span.title { (part.name) }
                @if block {
                    span.tag { "block" }
                    @if !tag_module.is_empty() { span.tag { (tag_module) } }
                    @if matches!(part.child, Some(ChildLink::Drawn { .. })) {
                        button.open-btn type="button" data-open=(part.name)
                            title="Inspect this block (Enter)" {
                            "Open"
                        }
                    }
                } @else {
                    span.tag { (part.kind) }
                    @if !part.class.is_empty() { span.tag { (part.class) } }
                }
                @if !part.size.is_empty() { span.size { (part.size) } }
                span.loc { (place(model, part.line)) }
            }
            @if let Some(ChildLink::Undrawn { reason, .. }) = &part.child {
                div.note { (reason) }
            }
            @if !part.formula.is_empty() {
                div.row { span.k { "Size" } code { (part.formula) } }
            }
            @if !part.doc.is_empty() { div.desc { (part.doc) } }
            @if !part.pins.is_empty() {
                div.row {
                    span.k { (if block { "Ports" } else { "Terminals" }) }
                    span.chips {
                        @for (pin, net) in &part.pins {
                            span.pin-chip {
                                span.pin-name { (pin) }
                                @if net.is_empty() {
                                    span.pin-open { "open" }
                                } @else {
                                    button.jump type="button" data-net=(net) { (net) }
                                }
                            }
                        }
                    }
                }
            }
            @for pg in &part.port_groups {
                div.row.part-port-group data-child-port-group=(pg.name) {
                    span.k { "Group" }
                    span.chips {
                        span.tag { (pg.name) " (" (pg.members.len()) ")" }
                        @for (pin, net) in &pg.members {
                            span.pin-chip {
                                span.pin-name { (pin) "\u{2192}" }
                                @if net.is_empty() {
                                    span.pin-open { "open" }
                                } @else {
                                    button.jump type="button" data-net=(net) { (net) }
                                }
                            }
                        }
                    }
                }
            }
            (intents_of(model, true, &part.name))
        }
    }
}

fn net_entry(model: &Model, net: &Net, is_child: bool) -> Markup {
    html! {
        div.entry data-kind="net" data-name=(net.name) x-show="shows($el)" style="display:none" {
            div.head {
                span.title { (net.name) }
                span.tag { (net.role.words()) }
                span.loc {
                    (net.pins.len())
                    @if net.pins.len() == 1 { " pin" } @else { " pins" }
                    @if net.line > 0 {
                        " \u{b7} " (place(model, net.line))
                    }
                }
            }
            @if !net.group.is_empty() {
                div.row {
                    span.k { "Group" }
                    span.chips {
                        button.jump type="button" data-port-group=(net.group) { (net.group) }
                    }
                }
            }
            @if is_child && net.is_port {
                div.row.parent-net data-port=(net.name) x-show="parentNet($el)" style="display:none" {
                    span.k { "Parent" }
                    span.binding {
                        code { (net.name) }
                        " is "
                        code data-port=(net.name) x-text="parentNet($el)" {}
                        " in "
                        span x-text="parentName()" {}
                    }
                }
            }
            @if net.pins.is_empty() {
                div.note { "It joins no connection." }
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

fn port_group_entry(model: &Model, group: &PortGroupView) -> Markup {
    html! {
        div.entry data-kind="port-group" data-name=(group.name) x-show="shows($el)" style="display:none" {
            div.head {
                span.tag { "port group" }
                span.title { (group.name) }
                span.loc {
                    (group.ports.len())
                    @if group.ports.len() == 1 { " port" } @else { " ports" }
                    @if group.line > 0 {
                        " \u{b7} " (place(model, group.line))
                    }
                }
            }
            div.row {
                span.k { "Ports" }
                span.chips {
                    @for port in &group.ports {
                        button.jump type="button" data-net=(port.name) { (port.name) }
                    }
                }
            }
        }
    }
}

fn port_group_row(group: &PortGroupView) -> Markup {
    let key = &group.name;
    html! {
        li.port-group data-port-group-item=(key) {
            div.port-group-head {
                button.port-group-toggle type="button"
                    data-toggle-group=(key)
                    aria-label=(format!("Toggle group {}", group.name))
                    x-bind:aria-expanded="!isCollapsed($el.dataset.toggleGroup)"
                    x-text="isCollapsed($el.dataset.toggleGroup) ? '\u{25b8}' : '\u{25be}'"
                    x-on:click="toggleGroup($el.dataset.toggleGroup)" { "\u{25be}" }
                button.port-group-btn type="button" data-port-group=(key)
                    x-bind:aria-pressed="pinned($el)"
                    x-bind:class="{ pinned: pinned($el) }"
                    x-on:mouseenter="point($el)"
                    x-on:mouseleave="point(null)"
                    x-on:focus="point($el)"
                    x-on:blur="point(null)"
                    x-on:click="pin($el)" {
                    span.main-lbl { (group.name) }
                    span.count { (group.ports.len()) }
                }
            }
            ul.port-group-members
                data-group-members=(key)
                x-show="!isCollapsed($el.dataset.groupMembers)" {
                @for port in &group.ports {
                    li.port-item { (port_row(port, true)) }
                }
            }
        }
    }
}

fn port_row(port: &PortView, nested: bool) -> Markup {
    let role_short = match port.role {
        NetRole::Input => "in",
        NetRole::Output => "out",
        NetRole::Inout => "io",
        NetRole::Supply => "sup",
        NetRole::Ground => "gnd",
        NetRole::Internal => "",
    };
    html! {
        button.port-btn.nested[nested] type="button" data-net=(port.name)
            title=(port.role.words())
            x-bind:aria-pressed="pinned($el)"
            x-bind:class="{ pinned: pinned($el) }"
            x-on:mouseenter="point($el)"
            x-on:mouseleave="point(null)"
            x-on:focus="point($el)"
            x-on:blur="point(null)"
            x-on:click="pin($el)" {
            span.main-lbl { (port.name) }
            @if !role_short.is_empty() {
                span.role { (role_short) }
            }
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
        "symmetric" | "mirrored" | "differential_pair" => "acc-pair",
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
        "differential_pair" => "differential",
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
    #[serde(rename = "portGroups", skip_serializing_if = "BTreeMap::is_empty")]
    port_groups: BTreeMap<&'a str, Vec<&'a str>>,
    /// Where the drawing shows each net, part and pin, `net:<name>`,
    /// `part:<name>` and `pin:<part>.<pin>`, at which a host's annotation
    /// stands.
    anchors: BTreeMap<&'a str, [f64; 2]>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    outside: BTreeMap<&'a str, &'a [String]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<ScriptNote<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pdk: Option<&'a str>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    instances: BTreeMap<&'a str, ScriptInstance<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    modules: Vec<ScriptChildModule<'a>>,
    /// The level of its host's whose drawing is the view's own
    /// ([`level_fragment`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<usize>,
}

/// An annotation as the script reads it: `net`, `part`, `part` and `pin`,
/// or `point`, and its text, class and whether it marks what it stands at.
#[derive(Serialize)]
struct ScriptNote<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    net: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    part: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pin: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    point: Option<[f64; 2]>,
    text: &'a str,
    class: &'a str,
    mark: bool,
}

#[derive(Serialize)]
struct ScriptInstance<'a> {
    module: usize,
    title: &'a str,
    pins: BTreeMap<&'a str, &'a str>,
}

#[derive(Serialize)]
struct ScriptChildModule<'a> {
    title: &'a str,
    #[serde(rename = "probeGroup")]
    probe_group: &'a str,
    parts: Vec<&'a str>,
    nets: Vec<&'a str>,
    intents: Vec<ScriptIntent<'a>>,
    #[serde(rename = "portGroups", skip_serializing_if = "BTreeMap::is_empty")]
    port_groups: BTreeMap<&'a str, Vec<&'a str>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    instances: BTreeMap<&'a str, ScriptInstance<'a>>,
    /// Where its drawing shows each net, part and pin, where its host
    /// annotates it ([`shared_levels`]); none in a view of its own.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    anchors: BTreeMap<&'a str, [f64; 2]>,
}

#[derive(Serialize)]
struct ScriptIntent<'a> {
    parts: &'a [String],
    nets: &'a [String],
    present: bool,
}

fn script_intents(model: &Model) -> Vec<ScriptIntent<'_>> {
    model
        .intents
        .iter()
        .map(|intent| ScriptIntent {
            parts: &intent.parts,
            nets: &intent.nets,
            present: intent.present,
        })
        .collect()
}

fn script_port_groups(model: &Model) -> BTreeMap<&str, Vec<&str>> {
    model
        .port_items
        .iter()
        .filter_map(|item| match item {
            PortItem::Group(group) => Some((
                group.name.as_str(),
                group.ports.iter().map(|port| port.name.as_str()).collect(),
            )),
            PortItem::Port(_) => None,
        })
        .collect()
}

/// Each instance of `model` that opens a drawn child, the child's index
/// plus `offset` the level that it opens.
fn script_instances(model: &Model, offset: usize) -> BTreeMap<&str, ScriptInstance<'_>> {
    let mut instances = BTreeMap::new();
    for part in &model.parts {
        if let Some(ChildLink::Drawn {
            module_index,
            title,
        }) = &part.child
        {
            let pins: BTreeMap<&str, &str> = part
                .pins
                .iter()
                .filter(|(_, net)| !net.is_empty())
                .map(|(pin, net)| (pin.as_str(), net.as_str()))
                .collect();
            instances.insert(
                part.name.as_str(),
                ScriptInstance {
                    module: *module_index + offset,
                    title: title.as_str(),
                    pins,
                },
            );
        }
    }
    instances
}

fn script_anchors(model: &Model) -> BTreeMap<&str, [f64; 2]> {
    let rounded = |v: f64| (v * 1000.0).round() / 1000.0;
    model
        .anchors
        .iter()
        .map(|(key, [x, y])| (key.as_str(), [rounded(*x), rounded(*y)]))
        .collect()
}

/// What the script reads of the model, in inline-script-safe JSON via
/// [`view_common::json::to_script_json`].
#[must_use]
pub fn json(model: &Model) -> String {
    json_with(model, &SceneOptions::default())
}

/// [`json`], and of a scene's view the names by which the page's other
/// views know its nets and parts, its annotations, its title and the
/// levels that its parts open, where it has any ([`SceneOptions`]).
fn json_with(model: &Model, options: &SceneOptions) -> String {
    let outside = &options.outside;
    let notes = &options.annotations;
    let payload = ScriptModel {
        anchors: script_anchors(model),
        outside: outside
            .iter()
            .map(|(key, names)| (key.as_str(), names.as_slice()))
            .collect(),
        notes: script_notes(notes),
        parts: model.parts.iter().map(|part| part.name.as_str()).collect(),
        nets: model.nets.iter().map(|net| net.name.as_str()).collect(),
        intents: script_intents(model),
        port_groups: script_port_groups(model),
        title: (!options.title.is_empty()).then_some(options.title.as_str()),
        pdk: None,
        instances: scene_instances(model, &options.children),
        modules: Vec::new(),
        level: None,
    };
    view_common::json::to_script_json(&payload)
}

/// What the script reads of a view whose drawing is its host's level
/// `level` ([`level_fragment`]): the level, and the view's own names,
/// annotations and title; its parts, nets and openings are the level's.
fn json_of_level(level: usize, options: &SceneOptions) -> String {
    let payload = ScriptModel {
        parts: Vec::new(),
        nets: Vec::new(),
        intents: Vec::new(),
        port_groups: BTreeMap::new(),
        anchors: BTreeMap::new(),
        outside: options
            .outside
            .iter()
            .map(|(key, names)| (key.as_str(), names.as_slice()))
            .collect(),
        notes: script_notes(&options.annotations),
        title: (!options.title.is_empty()).then_some(options.title.as_str()),
        pdk: None,
        instances: BTreeMap::new(),
        modules: Vec::new(),
        level: Some(level),
    };
    view_common::json::to_script_json(&payload)
}

/// The annotations as the script reads them.
fn script_notes(notes: &[Annotation]) -> Vec<ScriptNote<'_>> {
    notes
        .iter()
        .map(|note| {
            let (net, part, pin, point) = match &note.at {
                Anchor::Net(net) => (Some(net.as_str()), None, None, None),
                Anchor::Part(part) => (None, Some(part.as_str()), None, None),
                Anchor::Pin { part, pin } => (None, Some(part.as_str()), Some(pin.as_str()), None),
                Anchor::Point(at) => (None, None, None, Some(*at)),
            };
            ScriptNote {
                net,
                part,
                pin,
                point,
                text: &note.text,
                class: &note.class,
                mark: note.mark,
            }
        })
        .collect()
}

/// The parts of `model` that open a level of its host's, `children`, each
/// with the level, its title and the part's pins' nets.
fn scene_instances<'a>(
    model: &'a Model,
    children: &'a [SceneChild],
) -> BTreeMap<&'a str, ScriptInstance<'a>> {
    children
        .iter()
        .filter_map(|child| {
            let part = model.parts.iter().find(|p| p.name == child.part)?;
            Some((
                part.name.as_str(),
                ScriptInstance {
                    module: child.level,
                    title: child.title.as_str(),
                    pins: part
                        .pins
                        .iter()
                        .filter(|(_, net)| !net.is_empty())
                        .map(|(pin, net)| (pin.as_str(), net.as_str()))
                        .collect(),
                },
            ))
        })
        .collect()
}

/// What the script reads of a hierarchical view (`root` plus distinct drawn
/// `children`), in inline-script-safe JSON. When `children` is empty, matches
/// [`json`] identically.
#[must_use]
pub fn json_with_levels(root: &Level<'_>, children: &[Level<'_>], heading: &Heading) -> String {
    if children.is_empty() {
        return json(root.model);
    }
    let modules = children
        .iter()
        .map(|child| ScriptChildModule {
            title: child.title,
            probe_group: child.probe_group.as_str(),
            parts: child
                .model
                .parts
                .iter()
                .map(|part| part.name.as_str())
                .collect(),
            nets: child
                .model
                .nets
                .iter()
                .map(|net| net.name.as_str())
                .collect(),
            intents: script_intents(child.model),
            port_groups: script_port_groups(child.model),
            instances: script_instances(child.model, 0),
            anchors: BTreeMap::new(),
        })
        .collect();
    let payload = ScriptModel {
        parts: root
            .model
            .parts
            .iter()
            .map(|part| part.name.as_str())
            .collect(),
        nets: root
            .model
            .nets
            .iter()
            .map(|net| net.name.as_str())
            .collect(),
        intents: script_intents(root.model),
        port_groups: script_port_groups(root.model),
        anchors: script_anchors(root.model),
        outside: BTreeMap::new(),
        notes: Vec::new(),
        title: Some(heading.title.as_str()),
        pdk: Some(heading.pdk.as_str()),
        instances: script_instances(root.model, 0),
        modules,
        level: None,
    };
    view_common::json::to_script_json(&payload)
}

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
