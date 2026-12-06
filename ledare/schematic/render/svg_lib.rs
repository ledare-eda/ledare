// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic SVG renderer for resolved schematic scenes (`schematic_svg`;
//! proposals/done/schematic_geometry.md, "The SVG" and step 2).
//!
//! Reads a [`scene_proto::Scene`] and writes a self-contained SVG whose styling
//! lives entirely in one `<style>` element (no inline `stroke`, `fill`,
//! `color`, `font*`, or `style` attributes on any drawn element), with circuit
//! names carried as `data-*` attributes and `<title>` tooltips, and all text
//! kept upright regardless of part flip or turn.
//!
//! [`render_embedded`] draws the same scene for an HTML page, an interactive
//! view's (ledare/view/schematic): its rules scoped under the view's element
//! and coloured by the host page's theme, with targets for a pointer and no
//! tooltips, so that the file's output, which the golden SVGs hold, stays as
//! it is.

#![deny(missing_docs)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::io;
use std::ops::Bound::Excluded;

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic::{
    LabelKind, NamedSymbol, PinRef, PortDirection, ResolvedPin, Scene, SceneFlag, SceneJunction,
    SceneLabel, ScenePart, SceneWire, StyleNote, StyleNoteKind,
};
use schematic_geometry::{
    BridgeIndex, Direction, FloatBox, GridBox, GridPoint, LabelLayout, PartPinLabel, Point,
    TextAnchor, Transform, Turn, WIRE_BRIDGE_RADIUS_GRID, display_device_class,
    effective_label_side, layout_label, layout_part_text_for_symbol, part_text_room_for_symbol,
    segment_intersects_box, validate_symbol,
};
use symbol_rust_proto::ledare::schematic::{
    self as symbol_proto, Symbol, SymbolPin, path_segment, shape,
};

/// Pixels per schematic grid step in SVG user coordinates.
///
/// At 20 px per step, a 4-step MOSFET is 80 px tall and a 6×6 amplifier
/// triangle is 120 × 120 px. World grid coordinate `(gx, gy)` maps directly to
/// SVG user coordinate `(gx * GRID_PITCH, gy * GRID_PITCH)`.
pub const GRID_PITCH: f64 = 20.0;

/// Minimum permitted width or height of a [`GridWindow`] in grid steps
/// (`0.01` grid steps = `0.2` SVG px). Enforced consistently across SVG and
/// PNG rendering so sub-millipixel windows cannot distort aspect ratios or
/// collapse in `f32` rasterization.
pub const MIN_WINDOW_SPAN_GRID: f64 = 0.01;

/// Maximum permitted SVG coordinate magnitude in pixels (`1e12 px = 5e10` grid
/// steps). Covers the full `i32` grid coordinate range with >20× headroom while
/// guaranteeing coordinate formatting never overflows.
const MAX_SVG_COORD: f64 = 1.0e12;

/// Maximum number of integer grid intervals emitted along either axis when
/// `--grid` is enabled, bounding memory and SVG element count on extreme inputs.
const MAX_GRID_SPAN: i64 = 4_096;

/// Radius of a wire junction dot in SVG pixels.
const JUNCTION_RADIUS_PX: f64 = 3.2;

/// Radius of the upward semicircle bridge hop drawn on a horizontal wire where
/// it crosses an unconnected vertical wire, in SVG pixels (`4.8 px`).
///
/// Derived from [`WIRE_BRIDGE_RADIUS_GRID`] so rendered arcs match
/// `TEXT_OVER_WIRE` checks identically, and strictly below `GRID_PITCH / 2.0`
/// (`10 px`) so crossings on adjacent integer grid columns leave straight wire
/// between hops.
const WIRE_BRIDGE_RADIUS_PX: f64 = WIRE_BRIDGE_RADIUS_GRID * GRID_PITCH;

/// Invisible interactive hit-target radius for part pins in SVG pixels.
const PIN_HIT_RADIUS_PX: f64 = 4.0;

/// Clean outer margin around content when rendering without `--grid` or
/// `--window`, in grid steps.
const PLAIN_MARGIN_GRID: f64 = 1.5;

/// Distance past a port flag's attachment point where its port name begins (the
/// flag polygon extends 1.8 steps away from its attachment point).
const FLAG_TEXT_OFFSET_H_GRID: f64 = 2.1;

/// Vertical distance past a top/bottom-facing port flag's attachment point
/// where its centered port name sits.
const FLAG_TEXT_OFFSET_V_GRID: f64 = 2.25;

/// A crop region in schematic grid coordinates (`x1 < x2`, `y1 < y2`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridWindow {
    /// Left edge in grid units.
    pub x1: f64,
    /// Top edge in grid units.
    pub y1: f64,
    /// Right edge in grid units.
    pub x2: f64,
    /// Bottom edge in grid units.
    pub y2: f64,
}

impl GridWindow {
    /// Creates and validates a [`GridWindow`].
    pub fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Result<Self, RenderError> {
        if !x1.is_finite() || !y1.is_finite() || !x2.is_finite() || !y2.is_finite() {
            return Err(RenderError::new("window coordinates must be finite"));
        }
        if x1 >= x2 || y1 >= y2 {
            return Err(RenderError::new(format!(
                "window must satisfy x1 < x2 and y1 < y2, got ({x1}, {y1}, {x2}, {y2})"
            )));
        }
        let span_x = x2 - x1;
        let span_y = y2 - y1;
        let tol_x = 2.0 * f64::EPSILON * x1.abs().max(x2.abs()).max(1.0);
        let tol_y = 2.0 * f64::EPSILON * y1.abs().max(y2.abs()).max(1.0);
        if !span_x.is_finite()
            || !span_y.is_finite()
            || span_x <= 0.0
            || span_y <= 0.0
            || span_x + tol_x < MIN_WINDOW_SPAN_GRID
            || span_y + tol_y < MIN_WINDOW_SPAN_GRID
        {
            return Err(RenderError::new(format!(
                "window width and height must be at least {MIN_WINDOW_SPAN_GRID} grid steps, got ({span_x}, {span_y})"
            )));
        }
        let px1 = x1 * GRID_PITCH;
        let py1 = y1 * GRID_PITCH;
        let px2 = x2 * GRID_PITCH;
        let py2 = y2 * GRID_PITCH;
        let pw = span_x * GRID_PITCH;
        let ph = span_y * GRID_PITCH;
        for (name, val) in [
            ("x1", px1),
            ("y1", py1),
            ("x2", px2),
            ("y2", py2),
            ("width", pw),
            ("height", ph),
        ] {
            if !val.is_finite() || val.abs() > MAX_SVG_COORD {
                return Err(RenderError::new(format!(
                    "window {name} overflows supported SVG coordinate range"
                )));
            }
        }
        Ok(Self { x1, y1, x2, y2 })
    }

    /// Parses `"x1,y1,x2,y2"` in grid units.
    pub fn parse(raw: &str) -> Result<Self, RenderError> {
        let parts: Vec<&str> = raw.split(',').collect();
        if parts.len() != 4 {
            return Err(RenderError::new(format!(
                "invalid --window `{raw}`: expected `x1,y1,x2,y2`"
            )));
        }
        let parse_num = |s: &str, name: &str| -> Result<f64, RenderError> {
            s.trim().parse::<f64>().map_err(|_| {
                RenderError::new(format!(
                    "invalid --window `{raw}`: `{name}` is not a finite number"
                ))
            })
        };
        let x1 = parse_num(parts[0], "x1")?;
        let y1 = parse_num(parts[1], "y1")?;
        let x2 = parse_num(parts[2], "x2")?;
        let y2 = parse_num(parts[3], "y2")?;
        Self::new(x1, y1, x2, y2)
    }
}

/// Options controlling SVG rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SvgOptions {
    /// When true, draws faint coordinate grid lines and integer axis numbers
    /// along the top and left edges (`--grid`).
    pub show_grid: bool,
    /// Optional crop region in grid units (`--window=x1,y1,x2,y2`).
    pub window: Option<GridWindow>,
}

/// An error reported while rendering a [`Scene`] to SVG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderError {
    /// Human-readable diagnostic message.
    pub message: String,
}

impl RenderError {
    /// Creates a [`RenderError`].
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RenderError {}

/// The CSS of the single `<style>` element of every rendered SVG, each
/// `{token}` in it a colour or the font of a [`Palette`]: a file's are fixed
/// ([`FILE_PALETTE`]), a page's the host's ([`PAGE_PALETTE`]).
///
/// A block's outline, a port flag and an inversion bubble (`inst-body`,
/// `flag-body`, `mark-bubble`) are hollow, so that whatever is behind the
/// drawing shows through them, as a panel of a colour of its own does; no
/// drawing counts on a body to hide what is under it (a wire to a pin
/// that a custom symbol puts inside its outline shows across it). They
/// take the pointer over their insides all the same, as a flag has no
/// target of its own.
const SVG_STYLESHEET: &str = "\
.bg { fill: {paper}; }
.grid-minor { fill: none; stroke: {grid-minor}; stroke-width: 0.75; }
.grid-major { fill: none; stroke: {grid-major}; stroke-width: 1.05; }
.grid-label { fill: {muted}; stroke: none; font-family: {font}; font-size: 9.5px; font-weight: 400; }
.wire { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.junction { fill: {ink}; stroke: none; }
.outline { fill: none; stroke: {ink}; stroke-width: 1.9; stroke-linecap: round; stroke-linejoin: round; }
.inst-body { fill: none; stroke: {ink}; stroke-width: 1.9; stroke-linecap: round; stroke-linejoin: round; pointer-events: all; }
.pin { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.thin { fill: none; stroke: {ink}; stroke-width: 1.25; stroke-linecap: round; stroke-linejoin: round; }
.fill { fill: {ink}; stroke: {ink}; stroke-width: 0.6; stroke-linejoin: round; }
.mark { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.mark-bubble { fill: none; stroke: {ink}; stroke-width: 1.75; pointer-events: all; }
.mark-text { fill: {ink}; stroke: none; font-family: {font}; font-size: 13px; font-weight: 700; }
.art-label { fill: {ink}; stroke: none; font-family: {font}; font-size: 12.5px; font-weight: 700; }
.pin-label { fill: {soft}; stroke: none; font-family: {font}; font-size: 10px; font-weight: 400; }
.pin-sign { fill: {ink}; stroke: none; font-family: {font}; font-size: 13.5px; font-weight: 700; }
.pin-hit { fill: none; stroke: none; pointer-events: all; }
.part-name { fill: {ink}; stroke: none; font-family: {font}; font-size: 12px; font-weight: 700; }
.part-class { fill: {muted}; stroke: none; font-family: {font}; font-size: 9.5px; font-weight: 400; }
.part-size { fill: {muted}; stroke: none; font-family: {font}; font-size: 10px; font-weight: 400; }
.part-module { fill: {muted}; stroke: none; font-family: {font}; font-size: 10px; font-weight: 400; }
.net-label { fill: {ink}; stroke: none; font-family: {font}; font-size: 11px; font-weight: 700; }
.supply-stem { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.supply-bar { fill: none; stroke: {ink}; stroke-width: 2.6; stroke-linecap: round; }
.supply-text { fill: {ink}; stroke: none; font-family: {font}; font-size: 11px; font-weight: 700; }
.ground-stem { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; }
.ground-bar { fill: none; stroke: {ink}; stroke-width: 1.8; stroke-linecap: round; }
.ground-text { fill: {dim}; stroke: none; font-family: {font}; font-size: 9.5px; font-weight: 400; }
.flag-body { fill: none; stroke: {ink}; stroke-width: 1.75; stroke-linecap: round; stroke-linejoin: round; pointer-events: all; }
.flag-text { fill: {ink}; stroke: none; font-family: {font}; font-size: 11.5px; font-weight: 700; }
.legend-text { fill: {muted}; stroke: none; font-family: {font}; font-size: 9.5px; font-weight: 400; }
.ta-start { text-anchor: start; }
.ta-middle { text-anchor: middle; }
.ta-end { text-anchor: end; }";

/// What a page's SVG adds to [`SVG_STYLESHEET`]: the targets that a pointer
/// finds a wire and a part by, which draw nothing ([`render_embedded`]).
const EMBEDDED_STYLESHEET: &str = "\
.wire-hit { fill: none; stroke: none; stroke-width: 10; stroke-linecap: round; stroke-linejoin: round; pointer-events: stroke; }
.part-hit { fill: none; stroke: none; pointer-events: all; }";

/// The colours and the font that [`SVG_STYLESHEET`]'s tokens stand for.
struct Palette {
    /// A file's background, which a page doesn't draw.
    paper: &'static str,
    /// Lines, fills and most text.
    ink: &'static str,
    /// A part's class, size and module, the legend and the grid's numbers.
    muted: &'static str,
    /// A pin's label.
    soft: &'static str,
    /// A ground's name.
    dim: &'static str,
    /// The grid's minor lines.
    grid_minor: &'static str,
    /// The grid's major lines.
    grid_major: &'static str,
    /// Every text's font.
    font: &'static str,
}

/// A file's palette, whose colours are fixed: so a rendered SVG and PNG look
/// the same anywhere, and the golden files hold every colour.
const FILE_PALETTE: Palette = Palette {
    paper: "#ffffff",
    ink: "#111827",
    muted: "#6b7280",
    soft: "#374151",
    dim: "#4b5563",
    grid_minor: "#f1f5f9",
    grid_major: "#cbd5e1",
    font: "'Roboto', sans-serif",
};

/// A page's palette: the host page's theme, the CSS variables that T3 Code
/// and shadcn/ui-styled pages define, each with a fallback of the system's
/// colours, which follow the page's `color-scheme`. Its greys are the ink
/// mixed into the paper, so that they keep their weight in a dark theme.
const PAGE_PALETTE: Palette = Palette {
    paper: "var(--background, Canvas)",
    ink: "var(--foreground, CanvasText)",
    muted: "var(--muted-foreground, color-mix(in srgb, var(--foreground, CanvasText) 58%, var(--background, Canvas)))",
    soft: "color-mix(in srgb, var(--foreground, CanvasText) 78%, var(--background, Canvas))",
    dim: "color-mix(in srgb, var(--foreground, CanvasText) 68%, var(--background, Canvas))",
    grid_minor: "color-mix(in srgb, var(--foreground, CanvasText) 6%, transparent)",
    grid_major: "color-mix(in srgb, var(--foreground, CanvasText) 20%, transparent)",
    font: "var(--font-sans, system-ui, sans-serif)",
};

/// [`SVG_STYLESHEET`]'s rules in `palette`, each under `scope` where one is
/// given (a selector, `#view`), with [`EMBEDDED_STYLESHEET`]'s after them
/// then, one a line, each line indented by four spaces.
fn stylesheet(palette: &Palette, scope: Option<&str>) -> String {
    let sheet = SVG_STYLESHEET
        .replace("{paper}", palette.paper)
        .replace("{ink}", palette.ink)
        .replace("{muted}", palette.muted)
        .replace("{soft}", palette.soft)
        .replace("{dim}", palette.dim)
        .replace("{grid-minor}", palette.grid_minor)
        .replace("{grid-major}", palette.grid_major)
        .replace("{font}", palette.font);
    let mut out = String::with_capacity(sheet.len() + 512);
    let rules = sheet
        .lines()
        .chain(scope.map_or("", |_| EMBEDDED_STYLESHEET).lines());
    for rule in rules {
        out.push_str("    ");
        if let Some(scope) = scope {
            out.push_str(scope);
            out.push(' ');
        }
        out.push_str(rule);
        out.push('\n');
    }
    out
}

/// Formats a [`StyleNote`] into a single human-readable diagnostic line.
pub fn format_style_note(source_path: &str, note: &StyleNote) -> String {
    let kind = match note.kind.as_known() {
        Some(StyleNoteKind::CURRENT_FLOW) => "CURRENT_FLOW",
        Some(StyleNoteKind::PAIR_ALIGNMENT) => "PAIR_ALIGNMENT",
        Some(StyleNoteKind::SIGNAL_LABEL) => "SIGNAL_LABEL",
        Some(StyleNoteKind::REDUNDANT_TRACK) => "REDUNDANT_TRACK",
        Some(StyleNoteKind::FOUR_WAY_JUNCTION) => "FOUR_WAY_JUNCTION",
        Some(StyleNoteKind::TEXT_OVER_WIRE) => "TEXT_OVER_WIRE",
        Some(StyleNoteKind::TEXT_OVERFLOW) => "TEXT_OVERFLOW",
        Some(StyleNoteKind::STYLE_NOTE_KIND_UNSPECIFIED) | None => "STYLE_NOTE",
    };
    if let Some(span) = note.source.as_option()
        && span.line > 0
    {
        if !source_path.is_empty() {
            return format!(
                "note [{kind}] {source_path}:{}:{}: {}",
                span.line, span.column, note.message
            );
        }
        return format!(
            "note [{kind}] {}:{}: {}",
            span.line, span.column, note.message
        );
    }
    if !source_path.is_empty() {
        return format!("note [{kind}] {source_path}: {}", note.message);
    }
    format!("note [{kind}]: {}", note.message)
}

/// Writes all non-fatal style notes recorded on `scene` to `out`, one per line.
pub fn report_style_notes(scene: &Scene, out: &mut impl io::Write) -> io::Result<()> {
    for note in &scene.notes {
        writeln!(out, "{}", format_style_note(&scene.source_path, note))?;
    }
    Ok(())
}

/// Returns true if `scene` is completely empty (no module name, parts, wires,
/// labels, or flags).
pub fn is_empty_scene(scene: &Scene) -> bool {
    scene.module.is_empty()
        && scene.parts.is_empty()
        && scene.wires.is_empty()
        && scene.labels.is_empty()
        && scene.flags.is_empty()
}

/// Wraps a standalone block [`Symbol`] into a single-part [`Scene`] suitable
/// for rendering `<block>_<pdk>_symbol.svg` and `.png`
/// (proposals/done/schematic_geometry.md, "The build").
///
/// The symbol is validated, placed cleanly on the positive grid at `turn = 0`
/// and `flip = false` with the block's name above it. When none of the
/// symbol's pins carry an interior outline label (as for custom `drawn(...)`
/// symbols), external net labels are attached to each pin so every port name
/// is visible in the preview.
pub fn symbol_preview_scene(symbol: &Symbol, module: &str) -> Result<Scene, RenderError> {
    if let Err(errs) = validate_symbol(symbol, None) {
        let msgs: Vec<String> = errs.into_iter().map(|e| e.message).collect();
        return Err(RenderError::new(format!(
            "invalid symbol: {}",
            msgs.join("; ")
        )));
    }
    let display_name = if module.is_empty() { "symbol" } else { module };
    let base_box = GridBox::from_proto(
        symbol
            .r#box
            .as_option()
            .ok_or_else(|| RenderError::new("symbol is missing `box`"))?,
    );
    let base_tr = GridBox::from_proto(
        symbol
            .text_room
            .as_option()
            .ok_or_else(|| RenderError::new("symbol is missing `text_room`"))?,
    );
    let min_x = base_box.min_x.min(base_tr.min_x);
    let min_y = base_box.min_y.min(base_tr.min_y);
    let at_x = 4i64.saturating_sub(i64::from(min_x)).max(4);
    let at_y = 4i64.saturating_sub(i64::from(min_y)).max(4);
    let at = GridPoint::new(
        i32::try_from(at_x).map_err(|_| RenderError::new("symbol x overflows grid"))?,
        i32::try_from(at_y).map_err(|_| RenderError::new("symbol y overflows grid"))?,
    );
    let tf = Transform::new(at, false, Turn::D0);
    let box_world = tf
        .apply_box(base_box)
        .ok_or_else(|| RenderError::new("symbol box overflows grid"))?;
    let tr_world = tf
        .apply_box(base_tr)
        .ok_or_else(|| RenderError::new("symbol text_room overflows grid"))?;

    let show_external_pin_labels =
        !symbol.pins.is_empty() && symbol.pins.iter().all(|pin| !pin.has_label);
    let mut resolved_pins = Vec::with_capacity(symbol.pins.len());
    let mut labels = Vec::new();
    for pin in &symbol.pins {
        let local_at = GridPoint::from_proto(
            pin.at
                .as_option()
                .ok_or_else(|| RenderError::new(format!("pin `{}` is missing `at`", pin.name)))?,
        );
        let dir = pin
            .direction
            .as_known()
            .and_then(Direction::from_proto)
            .ok_or_else(|| RenderError::new(format!("pin `{}` has invalid direction", pin.name)))?;
        let world_at = tf
            .apply_grid(local_at)
            .ok_or_else(|| RenderError::new(format!("pin `{}` overflows grid", pin.name)))?;
        resolved_pins.push(ResolvedPin {
            name: pin.name.clone(),
            at: MessageField::some(world_at.to_proto()),
            direction: EnumValue::from(dir.to_proto()),
            net: pin.name.clone(),
            ..Default::default()
        });
        if show_external_pin_labels {
            let inside = box_world.strictly_contains(world_at);
            let label_at = if inside {
                box_world.ray_to_edge(world_at, dir)
            } else {
                world_at
            };
            labels.push(SceneLabel {
                net: pin.name.clone(),
                at: MessageField::some(label_at.to_proto()),
                kind: EnumValue::from(LabelKind::NET),
                side: EnumValue::from(dir.to_proto()),
                pin: MessageField::some(PinRef {
                    part: display_name.to_string(),
                    pin: pin.name.clone(),
                    ..Default::default()
                }),
                stub_from: if inside {
                    MessageField::some(world_at.to_proto())
                } else {
                    MessageField::none()
                },
                has_stub: inside,
                elbow: false,
                ..Default::default()
            });
        }
    }

    let sym_id = format!("module:{display_name}");
    Ok(Scene {
        module: display_name.to_string(),
        doc: format!("Symbol preview for `{display_name}`."),
        symbols: vec![NamedSymbol {
            id: sym_id.clone(),
            symbol: MessageField::some(symbol.clone()),
            ..Default::default()
        }],
        parts: vec![ScenePart {
            name: display_name.to_string(),
            kind: "instance".to_string(),
            symbol_id: sym_id,
            at: MessageField::some(at.to_proto()),
            flip: false,
            turn: 0,
            r#box: MessageField::some(box_world.to_proto()),
            text_room: MessageField::some(tr_world.to_proto()),
            pins: resolved_pins,
            ..Default::default()
        }],
        labels,
        ..Default::default()
    })
}

/// Renders `scene` into a deterministic, self-contained SVG document string.
pub fn render_svg(scene: &Scene, options: &SvgOptions) -> Result<String, RenderError> {
    render(scene, options, None).map(|(svg, _)| svg)
}

/// A scene drawn for an HTML page ([`render_embedded`]): the `<svg>` element
/// and the box that its `viewBox` shows, in SVG user units.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddedSvg {
    /// The `<svg>` element, with no XML declaration.
    pub svg: String,
    /// The `viewBox`'s left, top, width and height, as it writes them.
    pub view_box: [f64; 4],
}

/// Renders `scene` as an element of an HTML page, for an interactive view
/// (ledare/view/schematic): the drawing of [`render_svg`]'s file at the same
/// coordinates, with the same `data-*` names, but its style rules each under
/// `scope`, a CSS selector of the element that holds it (`#view`), so that
/// they style nothing else of the page, and in the host's colours and font,
/// its CSS variables with fallbacks of the system's colours, so that it
/// follows a light or a dark theme. It has no XML declaration, no size of its
/// own, for the page to size it, no background, no `<title>`s, which the
/// view's own panel replaces, and a target under each wire and part that a
/// pointer finds it by: `wire-hit`, a wide stroke along the wire's points
/// with its `data-net`, before the parts, and `part-hit`, its box, the first
/// element of its part's group. A file's output is unchanged, so its golden
/// SVGs keep holding it.
pub fn render_embedded(scene: &Scene, scope: &str) -> Result<EmbeddedSvg, RenderError> {
    if scope.is_empty() || scope.contains(['{', '}', '<', '>', ';', '\n']) {
        return Err(RenderError::new(format!(
            "invalid style scope `{scope}`: a CSS selector without braces, angle brackets, semicolons or line breaks"
        )));
    }
    let (svg, frame) = render(scene, &SvgOptions::default(), Some(scope))?;
    // The box as the `viewBox` writes it, so that what is drawn over the
    // drawing in its units stands where the drawing does.
    let written = |value: f64, what: &str| -> Result<f64, RenderError> {
        try_fmt_precise(value, what)?
            .parse()
            .map_err(|_| RenderError::new(format!("{what} doesn't read back")))
    };
    Ok(EmbeddedSvg {
        svg,
        view_box: [
            written(frame.vb_x, "viewBox x")?,
            written(frame.vb_y, "viewBox y")?,
            written(frame.vb_w, "viewBox width")?,
            written(frame.vb_h, "viewBox height")?,
        ],
    })
}

/// The SVG of `scene` and its frame: a file's where `scope` is none, else a
/// page's under `scope` ([`render_embedded`]).
fn render(
    scene: &Scene,
    options: &SvgOptions,
    scope: Option<&str>,
) -> Result<(String, Frame), RenderError> {
    let page = scope.is_some();
    if let Some(win) = options.window {
        // Re-validate in case a caller constructed GridWindow fields directly.
        GridWindow::new(win.x1, win.y1, win.x2, win.y2)?;
    }

    validate_scene_strings(scene)?;

    let symbols: BTreeMap<&str, &Symbol> = scene
        .symbols
        .iter()
        .filter_map(|ns| Some((ns.id.as_str(), ns.symbol.as_option()?)))
        .collect();

    let pin_dirs = collect_pin_directions(scene);

    // Pre-compute part-text placements so viewport bounds match rendered text.
    let bridges = BridgeIndex::from_scene_wires(&scene.wires, &scene.junctions);
    let part_placements: Vec<Vec<TextPlacement>> = scene
        .parts
        .iter()
        .map(|part| {
            compute_part_text_placements(part, &scene.labels, &scene.wires, &bridges, &pin_dirs)
        })
        .collect();

    let frame = compute_frame(scene, &symbols, &pin_dirs, &part_placements, options)?;

    let mut out = String::with_capacity(8192);
    let vb_x = try_fmt_precise(frame.vb_x, "viewBox x")?;
    let vb_y = try_fmt_precise(frame.vb_y, "viewBox y")?;
    let vb_w = try_fmt_precise(frame.vb_w, "viewBox width")?;
    let vb_h = try_fmt_precise(frame.vb_h, "viewBox height")?;
    if page {
        let _ = writeln!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" class="schematic" viewBox="{vb_x} {vb_y} {vb_w} {vb_h}">"#,
        );
    } else {
        out.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
        out.push('\n');
        let _ = writeln!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{vb_x} {vb_y} {vb_w} {vb_h}" width="{vb_w}" height="{vb_h}">"#,
        );
    }
    if !page && !scene.module.is_empty() {
        out.push_str("  <title>");
        push_xml_escaped(&mut out, &scene.module);
        if !scene.doc.is_empty() {
            out.push_str(" — ");
            push_xml_escaped(&mut out, scene.doc.trim());
        }
        out.push_str("</title>\n");
    }
    out.push_str("  <style>\n");
    out.push_str(&stylesheet(
        if page { &PAGE_PALETTE } else { &FILE_PALETTE },
        scope,
    ));
    out.push_str("  </style>\n");

    if let Some((cx, cy, cw, ch)) = frame.window_clip {
        out.push_str("  <defs>\n");
        let _ = writeln!(
            out,
            r#"    <clipPath id="window-clip"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath>"#,
            try_fmt_precise(cx, "window clip x")?,
            try_fmt_precise(cy, "window clip y")?,
            try_fmt_precise(cw, "window clip width")?,
            try_fmt_precise(ch, "window clip height")?,
        );
        out.push_str("  </defs>\n");
    }

    // Solid white canvas background covering the viewBox; a page's shows
    // the page's own.
    if !page {
        let _ = writeln!(
            out,
            r#"  <rect class="bg" x="{vb_x}" y="{vb_y}" width="{vb_w}" height="{vb_h}"/>"#,
        );
    }

    if options.show_grid {
        write_grid(&mut out, &frame)?;
    }

    if frame.window_clip.is_some() {
        out.push_str("  <g class=\"scene-content\" clip-path=\"url(#window-clip)\">\n");
    }

    if !scene.wires.is_empty() {
        let wire_index = WireCrossingIndex::build(&scene.wires, &scene.junctions);
        out.push_str("  <g class=\"wires\">\n");
        for wire in &scene.wires {
            write_wire(&mut out, wire, &wire_index, page)?;
        }
        out.push_str("  </g>\n");
    }

    if !scene.junctions.is_empty() {
        out.push_str("  <g class=\"junctions\">\n");
        for junction in &scene.junctions {
            write_junction(&mut out, junction, page)?;
        }
        out.push_str("  </g>\n");
    }

    if page && !scene.wires.is_empty() {
        out.push_str("  <g class=\"wire-hits\">\n");
        for wire in &scene.wires {
            write_wire_hit(&mut out, wire)?;
        }
        out.push_str("  </g>\n");
    }

    if !scene.parts.is_empty() {
        let sizes_in_um = sizes_in_um(scene);
        out.push_str("  <g class=\"parts\">\n");
        for (part, placements) in scene.parts.iter().zip(&part_placements) {
            write_part(&mut out, part, &symbols, placements, sizes_in_um, page)?;
        }
        out.push_str("  </g>\n");
    }

    if !scene.labels.is_empty() {
        out.push_str("  <g class=\"labels\">\n");
        for label in &scene.labels {
            write_label(&mut out, label, &pin_dirs, page)?;
        }
        out.push_str("  </g>\n");
    }

    if !scene.flags.is_empty() {
        out.push_str("  <g class=\"flags\">\n");
        for flag in &scene.flags {
            write_flag(&mut out, flag, &symbols, page)?;
        }
        out.push_str("  </g>\n");
    }

    if let Some((lx, ly, ref text)) = frame.legend {
        out.push_str("  <g class=\"legend\">\n");
        write_text(
            &mut out,
            "    ",
            "legend-text",
            TextAnchor::Start,
            lx * GRID_PITCH,
            ly * GRID_PITCH,
            text,
        )?;
        out.push_str("  </g>\n");
    }

    if frame.window_clip.is_some() {
        out.push_str("  </g>\n");
    }

    out.push_str("</svg>\n");
    Ok((out, frame))
}

/// Whether `scene`'s MOSFET sizes are in µm, which its legend says.
fn sizes_in_um(scene: &Scene) -> bool {
    scene.legend.iter().any(|entry| entry.trim() == "W/L in µm")
}

/// A part's size as its drawing's tooltip gives it, with the unit of a
/// MOSFET's where its scene's legend gives that alone: `2/0.15 µm ×4`; empty
/// for a part without a size, as a child block.
pub fn part_size(scene: &Scene, part: &ScenePart) -> String {
    if part.size_text.trim().is_empty() {
        return String::new();
    }
    size_text(part, sizes_in_um(scene))
}

/// `part`'s size text, which isn't empty, with the unit of a MOSFET's where
/// `sizes_in_um`.
fn size_text(part: &ScenePart, sizes_in_um: bool) -> String {
    let trimmed = part.size_text.trim();
    if !(sizes_in_um && matches!(part.kind.as_str(), "nmos" | "pmos") && !trimmed.contains('µ')) {
        return part.size_text.clone();
    }
    let split_idx = trimmed
        .find(' ')
        .filter(|&i| {
            let rest = trimmed[i + 1..].trim_start();
            rest.starts_with('×') || rest.starts_with("f=")
        })
        .or_else(|| trimmed.find('×'));
    if let Some(idx) = split_idx {
        let wl = trimmed[..idx].trim_end();
        let rest = trimmed[idx..].trim_start();
        format!("{wl} µm {rest}")
    } else {
        format!("{trimmed} µm")
    }
}

/// A page's target for a pointer to find `wire` by: a stroke along its
/// points, without its bridges, which draws nothing ([`render_embedded`]).
fn write_wire_hit(out: &mut String, wire: &SceneWire) -> Result<(), RenderError> {
    if wire.points.len() < 2 {
        return Ok(());
    }
    let mut pts = String::new();
    for (i, pt) in wire.points.iter().enumerate() {
        if i > 0 {
            pts.push(' ');
        }
        let x = try_fmt_grid(f64::from(pt.x), "wire hit x")?;
        let y = try_fmt_grid(f64::from(pt.y), "wire hit y")?;
        let _ = write!(pts, "{x},{y}");
    }
    out.push_str(r#"    <polyline class="wire-hit" data-net=""#);
    push_xml_escaped(out, &wire.net);
    out.push_str(r#"" points=""#);
    out.push_str(&pts);
    out.push_str("\"/>\n");
    Ok(())
}

/// ViewBox, optional integer grid range, optional artwork clip rect, and
/// optional bottom-left schematic legend placement.
struct Frame {
    vb_x: f64,
    vb_y: f64,
    vb_w: f64,
    vb_h: f64,
    grid_min_x: i64,
    grid_max_x: i64,
    grid_min_y: i64,
    grid_max_y: i64,
    grid_x0_px: f64,
    grid_x1_px: f64,
    grid_y0_px: f64,
    grid_y1_px: f64,
    window_clip: Option<(f64, f64, f64, f64)>,
    legend: Option<(f64, f64, String)>,
}

fn checked_f64_to_i64(v: f64, context: &str) -> Result<i64, RenderError> {
    let limit = MAX_SVG_COORD / GRID_PITCH;
    if !v.is_finite() || v.abs() > limit {
        return Err(RenderError::new(format!(
            "{context} ({v}) overflows supported grid coordinate range"
        )));
    }
    Ok(v as i64)
}

fn check_grid_span(min_v: i64, max_v: i64, axis: &str) -> Result<(), RenderError> {
    if max_v >= min_v {
        let span = max_v.saturating_sub(min_v);
        if span > MAX_GRID_SPAN {
            return Err(RenderError::new(format!(
                "--grid {axis} span ({span} grid steps) exceeds maximum of {MAX_GRID_SPAN}"
            )));
        }
    }
    Ok(())
}

fn validate_frame_box(vb_x: f64, vb_y: f64, vb_w: f64, vb_h: f64) -> Result<(), RenderError> {
    for (name, val) in [
        ("viewBox x", vb_x),
        ("viewBox y", vb_y),
        ("viewBox width", vb_w),
        ("viewBox height", vb_h),
    ] {
        if !val.is_finite() || val.abs() > MAX_SVG_COORD {
            return Err(RenderError::new(format!(
                "{name} ({val}) overflows supported SVG coordinate range"
            )));
        }
    }
    if vb_w < 0.001 || vb_h < 0.001 {
        return Err(RenderError::new(format!(
            "viewBox dimensions must be at least 0.001 px, got ({vb_w}, {vb_h})"
        )));
    }
    Ok(())
}

fn legend_line(scene: &Scene) -> Option<String> {
    let items: Vec<&str> = scene
        .legend
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() {
        None
    } else {
        Some(items.join(" · "))
    }
}

/// Conservative width estimate in grid units for `.legend-text` (`9.5px`
/// Roboto Regular at `GRID_PITCH = 20.0`), sized per glyph class so even
/// all-`W`, Roman numerals, or the widest glyph in bundled Roboto (`⸻`,
/// `20.26 px` = `1.013` grid steps) never clip at the right frame edge.
fn legend_width_grid(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            'W' | 'M' | 'w' | 'm' | '@' | '%' | 'µ' | 'μ' | '×' | '−' | '±' | '°' | 'Ω' => {
                0.45
            }
            '·' | ' ' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' | 'i' | 'l' | 'j' | 'f' | 't'
            | 'r' | 'I' | '(' | ')' | '[' | ']' => 0.22,
            c if !c.is_ascii() => 1.05,
            'A'..='Z' => 0.36,
            _ => 0.31,
        })
        .sum()
}

fn compute_frame(
    scene: &Scene,
    symbols: &BTreeMap<&str, &Symbol>,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
    part_placements: &[Vec<TextPlacement>],
    options: &SvgOptions,
) -> Result<Frame, RenderError> {
    let (content_min_x, content_min_y, mut content_max_x, mut content_max_y, legend) =
        if let Some(win) = options.window {
            // Keep any scene legend at its full-sheet coordinates so windowed
            // SVG, grid SVG, `--scene --window` PNG, and `--svg --window` PNG
            // agree identically on every window (including windows overlapping
            // the footer), while leaving the requested window bounds unchanged.
            let legend = if let Some(text) = legend_line(scene) {
                let bounds = compute_scene_bounds(scene, symbols, pin_dirs, part_placements)?;
                Some((bounds.min_x, bounds.max_y + 1.05, text))
            } else {
                None
            };
            (win.x1, win.y1, win.x2, win.y2, legend)
        } else {
            let bounds = compute_scene_bounds(scene, symbols, pin_dirs, part_placements)?;
            let legend = legend_line(scene).map(|text| (bounds.min_x, bounds.max_y + 1.05, text));
            (
                bounds.min_x,
                bounds.min_y,
                bounds.max_x,
                bounds.max_y,
                legend,
            )
        };

    if options.window.is_none()
        && let Some((lx, ly, ref text)) = legend
    {
        content_max_x = content_max_x.max(lx + legend_width_grid(text));
        content_max_y = content_max_y.max(ly + 0.35);
    }

    if options.show_grid {
        // Reserve clean ruler gutters on top and left for axis labels, and a
        // modest border on right and bottom.
        let left_gutter = 2.0;
        let top_gutter = 1.7;
        if let Some(win) = options.window {
            // Preserve the exact requested content window and clip artwork to
            // it so schematic content never draws into the ruler gutters.
            let gx_min = checked_f64_to_i64(win.x1.ceil(), "grid x1")?;
            let gx_max = checked_f64_to_i64(win.x2.floor(), "grid x2")?;
            let gy_min = checked_f64_to_i64(win.y1.ceil(), "grid y1")?;
            let gy_max = checked_f64_to_i64(win.y2.floor(), "grid y2")?;
            check_grid_span(gx_min, gx_max, "x")?;
            check_grid_span(gy_min, gy_max, "y")?;

            let grid_x0_px = win.x1 * GRID_PITCH;
            let grid_x1_px = win.x2 * GRID_PITCH;
            let grid_y0_px = win.y1 * GRID_PITCH;
            let grid_y1_px = win.y2 * GRID_PITCH;
            let clip_w = (win.x2 - win.x1) * GRID_PITCH;
            let clip_h = (win.y2 - win.y1) * GRID_PITCH;
            if clip_w < 0.001 || clip_h < 0.001 {
                return Err(RenderError::new(format!(
                    "window dimensions must be at least 0.001 px, got ({clip_w}, {clip_h})"
                )));
            }
            let right_pad = 0.4;
            let bottom_pad = 0.4;
            let vb_x = (win.x1 - left_gutter) * GRID_PITCH;
            let vb_y = (win.y1 - top_gutter) * GRID_PITCH;
            let vb_w = ((win.x2 - win.x1) + left_gutter + right_pad) * GRID_PITCH;
            let vb_h = ((win.y2 - win.y1) + top_gutter + bottom_pad) * GRID_PITCH;
            validate_frame_box(vb_x, vb_y, vb_w, vb_h)?;
            Ok(Frame {
                vb_x,
                vb_y,
                vb_w,
                vb_h,
                grid_min_x: gx_min,
                grid_max_x: gx_max,
                grid_min_y: gy_min,
                grid_max_y: gy_max,
                grid_x0_px,
                grid_x1_px,
                grid_y0_px,
                grid_y1_px,
                window_clip: Some((grid_x0_px, grid_y0_px, clip_w, clip_h)),
                legend,
            })
        } else {
            let raw_min_x = checked_f64_to_i64((content_min_x - 0.8).floor(), "grid min_x")?;
            let raw_min_y = checked_f64_to_i64((content_min_y - 0.8).floor(), "grid min_y")?;
            let gx_min = if content_min_x >= 0.0 {
                raw_min_x.max(0)
            } else {
                raw_min_x
            };
            let gy_min = if content_min_y >= 0.0 {
                raw_min_y.max(0)
            } else {
                raw_min_y
            };
            let gx_max = checked_f64_to_i64((content_max_x + 0.8).ceil(), "grid max_x")?;
            let gy_max = checked_f64_to_i64((content_max_y + 0.8).ceil(), "grid max_y")?;
            check_grid_span(gx_min, gx_max, "x")?;
            check_grid_span(gy_min, gy_max, "y")?;

            let right_pad = 0.8;
            let bottom_pad = 0.8;
            let grid_x0_px = (gx_min as f64) * GRID_PITCH;
            let grid_x1_px = (gx_max as f64) * GRID_PITCH;
            let grid_y0_px = (gy_min as f64) * GRID_PITCH;
            let grid_y1_px = (gy_max as f64) * GRID_PITCH;
            let vb_x = (gx_min as f64 - left_gutter) * GRID_PITCH;
            let vb_y = (gy_min as f64 - top_gutter) * GRID_PITCH;
            let vb_max_x = (gx_max as f64 + right_pad) * GRID_PITCH;
            let vb_max_y = (gy_max as f64 + bottom_pad) * GRID_PITCH;
            let vb_w = (vb_max_x - vb_x).max(GRID_PITCH);
            let vb_h = (vb_max_y - vb_y).max(GRID_PITCH);
            validate_frame_box(vb_x, vb_y, vb_w, vb_h)?;
            Ok(Frame {
                vb_x,
                vb_y,
                vb_w,
                vb_h,
                grid_min_x: gx_min,
                grid_max_x: gx_max,
                grid_min_y: gy_min,
                grid_max_y: gy_max,
                grid_x0_px,
                grid_x1_px,
                grid_y0_px,
                grid_y1_px,
                window_clip: None,
                legend,
            })
        }
    } else if let Some(win) = options.window {
        let vb_x = win.x1 * GRID_PITCH;
        let vb_y = win.y1 * GRID_PITCH;
        let vb_w = (win.x2 - win.x1) * GRID_PITCH;
        let vb_h = (win.y2 - win.y1) * GRID_PITCH;
        validate_frame_box(vb_x, vb_y, vb_w, vb_h)?;
        Ok(Frame {
            vb_x,
            vb_y,
            vb_w,
            vb_h,
            grid_min_x: 0,
            grid_max_x: -1,
            grid_min_y: 0,
            grid_max_y: -1,
            grid_x0_px: 0.0,
            grid_x1_px: 0.0,
            grid_y0_px: 0.0,
            grid_y1_px: 0.0,
            window_clip: None,
            legend,
        })
    } else {
        let vb_x = (content_min_x - PLAIN_MARGIN_GRID) * GRID_PITCH;
        let vb_y = (content_min_y - PLAIN_MARGIN_GRID) * GRID_PITCH;
        let vb_max_x = (content_max_x + PLAIN_MARGIN_GRID) * GRID_PITCH;
        let vb_max_y = (content_max_y + PLAIN_MARGIN_GRID) * GRID_PITCH;
        let vb_w = (vb_max_x - vb_x).max(GRID_PITCH);
        let vb_h = (vb_max_y - vb_y).max(GRID_PITCH);
        validate_frame_box(vb_x, vb_y, vb_w, vb_h)?;
        Ok(Frame {
            vb_x,
            vb_y,
            vb_w,
            vb_h,
            grid_min_x: 0,
            grid_max_x: -1,
            grid_min_y: 0,
            grid_max_y: -1,
            grid_x0_px: 0.0,
            grid_x1_px: 0.0,
            grid_y0_px: 0.0,
            grid_y1_px: 0.0,
            window_clip: None,
            legend,
        })
    }
}

/// Accumulates a floating-point bounding envelope in grid units.
struct BoundsAcc {
    bounds: Option<FloatBox>,
}

impl BoundsAcc {
    fn new() -> Self {
        Self { bounds: None }
    }

    fn include_point(&mut self, x: f64, y: f64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.bounds = Some(match self.bounds {
            None => FloatBox::new(x, y, x, y),
            Some(b) => FloatBox::new(
                b.min_x.min(x),
                b.min_y.min(y),
                b.max_x.max(x),
                b.max_y.max(y),
            ),
        });
    }

    fn include_box(&mut self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) {
        self.include_point(min_x, min_y);
        self.include_point(max_x, max_y);
    }

    fn include_grid_box(&mut self, b: GridBox) {
        self.include_box(
            f64::from(b.min_x),
            f64::from(b.min_y),
            f64::from(b.max_x),
            f64::from(b.max_y),
        );
    }

    fn include_text(&mut self, x: f64, y: f64, anchor: TextAnchor, text: &str, char_w: f64) {
        let w = (text.chars().count() as f64) * char_w;
        let half_h = 0.38;
        match anchor {
            TextAnchor::Start => self.include_box(x, y - half_h, x + w, y + half_h),
            TextAnchor::Middle => {
                self.include_box(x - w * 0.5, y - half_h, x + w * 0.5, y + half_h);
            }
            TextAnchor::End => self.include_box(x - w, y - half_h, x, y + half_h),
        }
    }

    fn finish(self) -> FloatBox {
        self.bounds
            .unwrap_or_else(|| FloatBox::new(0.0, 0.0, 10.0, 10.0))
    }
}

fn compute_scene_bounds(
    scene: &Scene,
    symbols: &BTreeMap<&str, &Symbol>,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
    part_placements: &[Vec<TextPlacement>],
) -> Result<FloatBox, RenderError> {
    let mut acc = BoundsAcc::new();

    for (part, placements) in scene.parts.iter().zip(part_placements) {
        if let Some(b) = part.r#box.as_option() {
            acc.include_grid_box(GridBox::from_proto(b));
        }
        if let Some(at) = part.at.as_option() {
            acc.include_point(f64::from(at.x), f64::from(at.y));
        }
        for p in &part.pins {
            if let Some(at) = p.at.as_option() {
                acc.include_point(f64::from(at.x), f64::from(at.y));
            }
        }
        for tp in placements {
            acc.include_text(tp.x, tp.y, tp.anchor, &tp.text, 0.34);
        }
        if let Some(sym) = symbols.get(part.symbol_id.as_str()) {
            let tf = part_transform(part)?;
            for shape in &sym.shapes {
                validate_raw_shape(shape)?;
                let ts = tf.apply_shape(shape).ok_or_else(|| {
                    RenderError::new(format!(
                        "non-finite transformed shape on part `{}`",
                        part.name
                    ))
                })?;
                include_shape_bounds(&mut acc, &ts);
            }
            for txt in &sym.texts {
                let tt = tf.apply_symbol_text(txt).ok_or_else(|| {
                    RenderError::new(format!(
                        "non-finite transformed text on part `{}`",
                        part.name
                    ))
                })?;
                let anchor = tt
                    .anchor
                    .as_known()
                    .and_then(TextAnchor::from_proto)
                    .unwrap_or(TextAnchor::Start);
                acc.include_text(tt.x, tt.y, anchor, &tt.text, 0.34);
            }
        }
    }

    for wire in &scene.wires {
        for pt in &wire.points {
            acc.include_point(f64::from(pt.x), f64::from(pt.y));
        }
    }

    for j in &scene.junctions {
        if let Some(at) = j.at.as_option() {
            acc.include_box(
                f64::from(at.x) - 0.25,
                f64::from(at.y) - 0.25,
                f64::from(at.x) + 0.25,
                f64::from(at.y) + 0.25,
            );
        }
    }

    for label in &scene.labels {
        let Some(at_p) = label.at.as_option() else {
            continue;
        };
        let at = GridPoint::from_proto(at_p);
        let ax = f64::from(at.x);
        let ay = f64::from(at.y);
        acc.include_point(ax, ay);
        if label.has_stub
            && let Some(sf) = label.stub_from.as_option()
        {
            acc.include_point(f64::from(sf.x), f64::from(sf.y));
        }
        let kind = label.kind.as_known().unwrap_or(LabelKind::NET);
        let lay = resolved_label_layout(label, at, pin_dirs);
        match kind {
            LabelKind::SUPPLY => {
                acc.include_box(
                    lay.symbol_cx - lay.half_bar,
                    lay.bar_y,
                    lay.symbol_cx + lay.half_bar,
                    ay,
                );
                acc.include_text(lay.text_x, lay.text_y, lay.anchor, &label.net, 0.34);
            }
            LabelKind::GROUND => {
                acc.include_box(
                    lay.symbol_cx - lay.half_bar,
                    ay.min(lay.bar_y),
                    lay.symbol_cx + lay.half_bar,
                    lay.bar_end_y,
                );
                acc.include_text(lay.text_x, lay.text_y, lay.anchor, &label.net, 0.30);
            }
            LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => {
                acc.include_text(lay.text_x, lay.text_y, lay.anchor, &label.net, 0.35);
            }
        }
    }

    for flag in &scene.flags {
        if let Some(b) = flag.r#box.as_option() {
            acc.include_grid_box(GridBox::from_proto(b));
        }
        if flag.has_stub
            && let Some(sf) = flag.stub_from.as_option()
        {
            acc.include_point(f64::from(sf.x), f64::from(sf.y));
        }
        if let Some(at_p) = flag.at.as_option() {
            let ax = f64::from(at_p.x);
            let ay = f64::from(at_p.y);
            let facing = flag
                .facing
                .as_known()
                .and_then(Direction::from_proto)
                .unwrap_or(Direction::Right);
            let (tx, ty, anchor) = flag_text_position(ax, ay, facing);
            acc.include_text(tx, ty, anchor, &flag.port, 0.36);
        }
    }

    Ok(acc.finish())
}

fn include_shape_bounds(acc: &mut BoundsAcc, s: &symbol_proto::Shape) {
    let Some(kind) = &s.kind else {
        return;
    };
    match kind {
        shape::Kind::Path(p) => {
            for seg in &p.segments {
                match seg.kind.as_ref() {
                    Some(path_segment::Kind::MoveTo(m)) => {
                        if let Some(pt) = m.to.as_option() {
                            acc.include_point(pt.x, pt.y);
                        }
                    }
                    Some(path_segment::Kind::LineTo(l)) => {
                        if let Some(pt) = l.to.as_option() {
                            acc.include_point(pt.x, pt.y);
                        }
                    }
                    Some(path_segment::Kind::CubicTo(c)) => {
                        for pt in [c.c1.as_option(), c.c2.as_option(), c.to.as_option()]
                            .into_iter()
                            .flatten()
                        {
                            acc.include_point(pt.x, pt.y);
                        }
                    }
                    Some(path_segment::Kind::QuadTo(q)) => {
                        for pt in [q.c.as_option(), q.to.as_option()].into_iter().flatten() {
                            acc.include_point(pt.x, pt.y);
                        }
                    }
                    Some(path_segment::Kind::ArcTo(a)) => {
                        if let Some(pt) = a.to.as_option() {
                            acc.include_point(pt.x, pt.y);
                        }
                    }
                    Some(path_segment::Kind::Close(_)) | None => {}
                }
            }
        }
        shape::Kind::Line(l) => {
            if let Some(pt) = l.from.as_option() {
                acc.include_point(pt.x, pt.y);
            }
            if let Some(pt) = l.to.as_option() {
                acc.include_point(pt.x, pt.y);
            }
        }
        shape::Kind::Polyline(p) => {
            for pt in &p.points {
                acc.include_point(pt.x, pt.y);
            }
        }
        shape::Kind::Polygon(p) => {
            for pt in &p.points {
                acc.include_point(pt.x, pt.y);
            }
        }
        shape::Kind::Rect(r) => {
            acc.include_box(r.x, r.y, r.x + r.width, r.y + r.height);
        }
        shape::Kind::Circle(c) => {
            acc.include_box(c.cx - c.r, c.cy - c.r, c.cx + c.r, c.cy + c.r);
        }
        shape::Kind::Ellipse(e) => {
            acc.include_box(e.cx - e.rx, e.cy - e.ry, e.cx + e.rx, e.cy + e.ry);
        }
    }
}

fn collect_pin_directions(scene: &Scene) -> BTreeMap<(&str, &str), Direction> {
    let mut map = BTreeMap::new();
    for part in &scene.parts {
        for pin in &part.pins {
            if let Some(dir) = pin.direction.as_known().and_then(Direction::from_proto) {
                map.insert((part.name.as_str(), pin.name.as_str()), dir);
            }
        }
    }
    map
}

fn part_transform(part: &ScenePart) -> Result<Transform, RenderError> {
    let at = part
        .at
        .as_option()
        .map(GridPoint::from_proto)
        .unwrap_or_default();
    let turn = Turn::from_degrees(part.turn).ok_or_else(|| {
        RenderError::new(format!(
            "part `{}` has invalid turn `{}` (expected 0, 90, 180, or 270)",
            part.name, part.turn
        ))
    })?;
    Ok(Transform::new(at, part.flip, turn))
}

fn flag_turn(facing: Direction) -> Turn {
    match facing {
        Direction::Right => Turn::D0,
        Direction::Up => Turn::D90,
        Direction::Left => Turn::D180,
        Direction::Down => Turn::D270,
    }
}

/// One positioned text line belonging to a part annotation.
struct TextPlacement {
    x: f64,
    y: f64,
    anchor: TextAnchor,
    css_class: &'static str,
    text: String,
}

/// Computes crisp upright placements for a part's text lines inside its
/// `text_room` by calling [`schematic_geometry::layout_part_text_for_symbol`],
/// keeping the rendered positions identical to the boxes checked by
/// `TEXT_OVER_WIRE` and `TEXT_OVERFLOW`.
fn compute_part_text_placements(
    part: &ScenePart,
    labels: &[SceneLabel],
    wires: &[SceneWire],
    bridges: &BridgeIndex<'_>,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
) -> Vec<TextPlacement> {
    let shown_class = display_device_class(part.kind.as_str(), part.device_class.as_str());
    let entries: Vec<(&'static str, &str)> = [
        ("part-name", part.name.as_str()),
        ("part-class", shown_class),
        ("part-size", part.size_text.as_str()),
        ("part-module", part.child_module.as_str()),
    ]
    .into_iter()
    .filter(|(_, text)| !text.is_empty())
    .collect();

    if entries.is_empty() {
        return Vec::new();
    }

    let part_box = part
        .r#box
        .as_option()
        .map(GridBox::from_proto)
        .unwrap_or_default();
    let room = part
        .text_room
        .as_option()
        .map(GridBox::from_proto)
        .unwrap_or(part_box);

    let is_right = room.min_x >= part_box.max_x;
    let is_left = room.max_x <= part_box.min_x;
    let eff_room = part_text_room_for_symbol(&part.symbol_id, part_box, room);

    let mut attached: Vec<PartPinLabel> = labels
        .iter()
        .filter_map(|lbl| {
            let at = lbl.at.as_option().map(GridPoint::from_proto)?;
            let pin_dir = lbl.pin.as_option().and_then(|pin_ref| {
                pin_dirs
                    .get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
                    .copied()
            });
            let kind = lbl.kind.as_known().unwrap_or(LabelKind::NET);
            let explicit_side = lbl.side.as_known().and_then(Direction::from_proto);
            let dir = effective_label_side(kind, explicit_side, pin_dir);
            let lb = layout_label(at, &lbl.net, kind, dir, pin_dir, lbl.elbow).bounds;
            let ov_x = lb.max_x.min(eff_room.max_x) - lb.min_x.max(eff_room.min_x);
            let ov_y = lb.max_y.min(eff_room.max_y) - lb.min_y.max(eff_room.min_y);
            let own_pin = lbl
                .pin
                .as_option()
                .is_some_and(|pin_ref| pin_ref.part == part.name);
            let is_own_side_pin = (is_right || is_left) && own_pin;
            if !is_own_side_pin && (ov_x <= 1e-9 || ov_y <= 1e-9) {
                return None;
            }
            Some(PartPinLabel {
                at,
                pin_dir,
                side: Some(dir),
                kind,
                text_len: lbl.net.chars().count(),
                elbow: lbl.elbow,
                own_pin,
                wire_end: None,
            })
        })
        .collect();

    for w in wires {
        for pair in w.points.windows(2) {
            let a = GridPoint::from_proto(&pair[0]);
            let b = GridPoint::from_proto(&pair[1]);
            if segment_intersects_box(a, b, room) {
                attached.push(PartPinLabel {
                    at: a,
                    pin_dir: None,
                    side: None,
                    kind: LabelKind::NET,
                    text_len: 0,
                    elbow: false,
                    own_pin: false,
                    wire_end: Some(b),
                });
            }
        }
    }

    for bp in bridges.points_in_box(room, WIRE_BRIDGE_RADIUS_GRID + 0.10) {
        attached.push(PartPinLabel {
            at: bp,
            pin_dir: None,
            side: None,
            kind: LabelKind::NET,
            text_len: 0,
            elbow: false,
            own_pin: false,
            wire_end: Some(bp),
        });
    }

    let texts: Vec<&str> = entries.iter().map(|(_, t)| *t).collect();
    let laid_out = layout_part_text_for_symbol(&part.symbol_id, part_box, room, &texts, &attached);
    entries
        .into_iter()
        .zip(laid_out)
        .map(|((css_class, text), placed)| TextPlacement {
            x: placed.x,
            y: placed.y,
            anchor: placed.anchor,
            css_class,
            text: text.to_string(),
        })
        .collect()
}

fn write_grid(out: &mut String, frame: &Frame) -> Result<(), RenderError> {
    out.push_str("  <g class=\"grid\">\n");
    let y0 = try_fmt_num(frame.grid_y0_px, "grid y0")?;
    let y1 = try_fmt_num(frame.grid_y1_px, "grid y1")?;
    let x0 = try_fmt_num(frame.grid_x0_px, "grid x0")?;
    let x1 = try_fmt_num(frame.grid_x1_px, "grid x1")?;

    // Minor lines first, then major lines on top for crisp intersections.
    if frame.grid_min_x <= frame.grid_max_x {
        for gx in frame.grid_min_x..=frame.grid_max_x {
            if gx.rem_euclid(5) != 0 {
                let x = try_fmt_grid(gx as f64, "grid minor x")?;
                let _ = writeln!(
                    out,
                    r#"    <line class="grid-minor" x1="{x}" y1="{y0}" x2="{x}" y2="{y1}"/>"#,
                );
            }
        }
    }
    if frame.grid_min_y <= frame.grid_max_y {
        for gy in frame.grid_min_y..=frame.grid_max_y {
            if gy.rem_euclid(5) != 0 {
                let y = try_fmt_grid(gy as f64, "grid minor y")?;
                let _ = writeln!(
                    out,
                    r#"    <line class="grid-minor" x1="{x0}" y1="{y}" x2="{x1}" y2="{y}"/>"#,
                );
            }
        }
    }
    if frame.grid_min_x <= frame.grid_max_x {
        for gx in frame.grid_min_x..=frame.grid_max_x {
            if gx.rem_euclid(5) == 0 {
                let x = try_fmt_grid(gx as f64, "grid major x")?;
                let _ = writeln!(
                    out,
                    r#"    <line class="grid-major" x1="{x}" y1="{y0}" x2="{x}" y2="{y1}"/>"#,
                );
            }
        }
    }
    if frame.grid_min_y <= frame.grid_max_y {
        for gy in frame.grid_min_y..=frame.grid_max_y {
            if gy.rem_euclid(5) == 0 {
                let y = try_fmt_grid(gy as f64, "grid major y")?;
                let _ = writeln!(
                    out,
                    r#"    <line class="grid-major" x1="{x0}" y1="{y}" x2="{x1}" y2="{y}"/>"#,
                );
            }
        }
    }

    let max_abs = frame
        .grid_min_x
        .unsigned_abs()
        .max(frame.grid_max_x.unsigned_abs())
        .max(frame.grid_min_y.unsigned_abs())
        .max(frame.grid_max_y.unsigned_abs());
    let label_step: i64 = if max_abs >= 1000 {
        5
    } else if max_abs >= 100 {
        2
    } else {
        1
    };

    let top_y = try_fmt_num(frame.grid_y0_px - 0.65 * GRID_PITCH, "grid top label y")?;
    if frame.grid_min_x <= frame.grid_max_x {
        for gx in frame.grid_min_x..=frame.grid_max_x {
            if gx.rem_euclid(label_step) == 0 {
                let x = try_fmt_grid(gx as f64, "grid top label x")?;
                let _ = writeln!(
                    out,
                    r#"    <text class="grid-label ta-middle" x="{x}" y="{top_y}" dy="0.35em">{gx}</text>"#,
                );
            }
        }
    }

    let left_x = try_fmt_num(frame.grid_x0_px - 0.5 * GRID_PITCH, "grid left label x")?;
    if frame.grid_min_y <= frame.grid_max_y {
        for gy in frame.grid_min_y..=frame.grid_max_y {
            if gy.rem_euclid(label_step) == 0 {
                let y = try_fmt_grid(gy as f64, "grid left label y")?;
                let _ = writeln!(
                    out,
                    r#"    <text class="grid-label ta-end" x="{left_x}" y="{y}" dy="0.35em">{gy}</text>"#,
                );
            }
        }
    }

    out.push_str("  </g>\n");
    Ok(())
}

fn merge_wire_intervals_by_key<'a>(
    mut raw: Vec<(&'a str, i32, i32, i32)>,
) -> BTreeMap<(&'a str, i32), Vec<(i32, i32)>> {
    raw.sort_unstable();
    let mut by_key: BTreeMap<(&'a str, i32), Vec<(i32, i32)>> = BTreeMap::new();
    for (net, coord, lo, hi) in raw {
        let entry = by_key.entry((net, coord)).or_default();
        if let Some(last) = entry.last_mut()
            && lo <= last.1
        {
            last.1 = last.1.max(hi);
        } else {
            entry.push((lo, hi));
        }
    }
    by_key
}

fn intervals_contain_strict(spans: &[(i32, i32)], val: i32) -> bool {
    let idx = spans.partition_point(|&(lo, _)| lo < val);
    idx > 0 && val < spans[idx - 1].1
}

fn intervals_contain_closed(spans: &[(i32, i32)], val: i32) -> bool {
    let idx = spans.partition_point(|&(lo, _)| lo <= val);
    idx > 0 && val <= spans[idx - 1].1
}

/// Precomputed merged horizontal/vertical wire spans indexed by net and grid
/// coordinate, plus junction coordinates, so bridge lookup scales smoothly on
/// dense crossing grids (including runs split across multiple `SceneWire`s).
struct WireCrossingIndex<'a> {
    horiz_by_net_y: BTreeMap<(&'a str, i32), Vec<(i32, i32)>>,
    vert_by_net_x: BTreeMap<(&'a str, i32), Vec<(i32, i32)>>,
    vert_by_x: BTreeMap<i32, Vec<(&'a str, i32, i32)>>,
    junctions: BTreeSet<(i32, i32)>,
}

impl<'a> WireCrossingIndex<'a> {
    fn build(wires: &'a [SceneWire], junctions: &[SceneJunction]) -> Self {
        let mut raw_h = Vec::new();
        let mut raw_v = Vec::new();
        for wire in wires {
            for pair in wire.points.windows(2) {
                let (a, b) = (&pair[0], &pair[1]);
                if a.y == b.y && a.x != b.x {
                    raw_h.push((wire.net.as_str(), a.y, a.x.min(b.x), a.x.max(b.x)));
                } else if a.x == b.x && a.y != b.y {
                    raw_v.push((wire.net.as_str(), a.x, a.y.min(b.y), a.y.max(b.y)));
                }
            }
        }
        let horiz_by_net_y = merge_wire_intervals_by_key(raw_h);
        let vert_by_net_x = merge_wire_intervals_by_key(raw_v);
        let mut vert_by_x: BTreeMap<i32, Vec<(&'a str, i32, i32)>> = BTreeMap::new();
        for (&(net, x), spans) in &vert_by_net_x {
            let col = vert_by_x.entry(x).or_default();
            for &(lo, hi) in spans {
                col.push((net, lo, hi));
            }
        }
        Self {
            horiz_by_net_y,
            vert_by_net_x,
            vert_by_x,
            junctions: junctions
                .iter()
                .filter_map(|j| j.at.as_option().map(|pt| (pt.x, pt.y)))
                .collect(),
        }
    }

    fn has_same_net_vertical(&self, net: &str, x: i32, y: i32) -> bool {
        self.vert_by_net_x
            .get(&(net, x))
            .is_some_and(|spans| intervals_contain_closed(spans, y))
    }

    fn has_other_net_vertical_strict(
        &self,
        net: &str,
        col_spans: &[(&str, i32, i32)],
        y: i32,
    ) -> bool {
        col_spans
            .iter()
            .any(|&(v_net, v_lo, v_hi)| v_net != net && v_lo < y && y < v_hi)
    }

    /// Returns true if horizontal `net` passes straight through `(x, y)` over a
    /// different-net vertical wire without a junction or a same-net vertical
    /// connection at `(x, y)`.
    fn is_bridge_crossing(&self, net: &str, x: i32, y: i32) -> bool {
        if self.junctions.contains(&(x, y)) || self.has_same_net_vertical(net, x, y) {
            return false;
        }
        let Some(col_spans) = self.vert_by_x.get(&x) else {
            return false;
        };
        if !self.has_other_net_vertical_strict(net, col_spans, y) {
            return false;
        }
        self.horiz_by_net_y
            .get(&(net, y))
            .is_some_and(|spans| intervals_contain_strict(spans, x))
    }

    /// Collects strictly interior crossing `x` columns along a horizontal run
    /// of `net` at row `y` between `x_min` and `x_max`, already in ascending
    /// order with no duplicates.
    fn interior_crossings(&self, net: &str, y: i32, x_min: i32, x_max: i32) -> Vec<i32> {
        let mut xs = Vec::new();
        for (&vx, col_spans) in self.vert_by_x.range((Excluded(x_min), Excluded(x_max))) {
            if !self.junctions.contains(&(vx, y))
                && !self.has_same_net_vertical(net, vx, y)
                && self.has_other_net_vertical_strict(net, col_spans, y)
            {
                xs.push(vx);
            }
        }
        xs
    }
}

/// Collapses strictly monotonic collinear intermediate vertices along a wire
/// polyline so a crossing sitting on a redundant collinear vertex is never
/// missed.
fn simplify_collinear_wire_points(points: &[symbol_proto::GridPoint]) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(points.len());
    for pt in points {
        let cur = (pt.x, pt.y);
        if out.last().copied() == Some(cur) {
            continue;
        }
        if out.len() >= 2 {
            let prev = out[out.len() - 1];
            let prev2 = out[out.len() - 2];
            let horiz_mono = prev2.1 == prev.1
                && prev.1 == cur.1
                && ((prev2.0 < prev.0 && prev.0 < cur.0) || (prev2.0 > prev.0 && prev.0 > cur.0));
            let vert_mono = prev2.0 == prev.0
                && prev.0 == cur.0
                && ((prev2.1 < prev.1 && prev.1 < cur.1) || (prev2.1 > prev.1 && prev.1 > cur.1));
            if horiz_mono || vert_mono {
                out.pop();
            }
        }
        out.push(cur);
    }
    out
}

/// Crossing bridges planned for one segment of a wire polyline.
struct SegmentBridges {
    start_split: bool,
    interior_xs: Vec<i32>,
    end_split: bool,
}

impl SegmentBridges {
    fn is_empty(&self) -> bool {
        !self.start_split && self.interior_xs.is_empty() && !self.end_split
    }
}

fn write_wire(
    out: &mut String,
    wire: &SceneWire,
    index: &WireCrossingIndex<'_>,
    page: bool,
) -> Result<(), RenderError> {
    if wire.points.len() < 2 {
        return Ok(());
    }
    let simplified = simplify_collinear_wire_points(&wire.points);

    let mut seg_bridges: Vec<SegmentBridges> = Vec::new();
    let mut has_any_crossing = false;
    if simplified.len() >= 2 {
        let seg_count = simplified.len() - 1;
        seg_bridges.reserve(seg_count);
        for i in 0..seg_count {
            let (ax, ay) = simplified[i];
            let (bx, by) = simplified[i + 1];
            if ay == by && ax != bx {
                let x_min = ax.min(bx);
                let x_max = ax.max(bx);
                let mut interior_xs = index.interior_crossings(&wire.net, ay, x_min, x_max);
                if ax > bx {
                    interior_xs.reverse();
                }

                let prev_horiz = i > 0 && simplified[i - 1].1 == ay && simplified[i - 1].0 != ax;
                let next_horiz =
                    i + 1 < seg_count && simplified[i + 2].1 == by && simplified[i + 2].0 != bx;
                let start_split =
                    (i == 0 || prev_horiz) && index.is_bridge_crossing(&wire.net, ax, ay);
                let end_split = (i + 1 == seg_count || next_horiz)
                    && index.is_bridge_crossing(&wire.net, bx, by);

                let plan = SegmentBridges {
                    start_split,
                    interior_xs,
                    end_split,
                };
                if !plan.is_empty() {
                    has_any_crossing = true;
                }
                seg_bridges.push(plan);
            } else {
                seg_bridges.push(SegmentBridges {
                    start_split: false,
                    interior_xs: Vec::new(),
                    end_split: false,
                });
            }
        }
    }

    if !has_any_crossing {
        let mut pts = String::new();
        for (i, pt) in wire.points.iter().enumerate() {
            if i > 0 {
                pts.push(' ');
            }
            let x = try_fmt_grid(f64::from(pt.x), "wire x")?;
            let y = try_fmt_grid(f64::from(pt.y), "wire y")?;
            let _ = write!(pts, "{x},{y}");
        }
        out.push_str(r#"    <polyline class="wire" data-net=""#);
        push_xml_escaped(out, &wire.net);
        out.push_str(r#"" points=""#);
        out.push_str(&pts);
        if page {
            out.push_str("\"/>\n");
        } else {
            out.push_str(r#""><title>net: "#);
            push_xml_escaped(out, &wire.net);
            out.push_str("</title></polyline>\n");
        }
        return Ok(());
    }

    let r_str = try_fmt_num(WIRE_BRIDGE_RADIUS_PX, "wire bridge radius")?;
    let mut d = String::new();
    let (x0, y0) = simplified[0];
    if seg_bridges[0].start_split {
        let _ = write!(
            d,
            "M{} {}",
            try_fmt_grid(f64::from(x0), "wire bridge start x")?,
            try_fmt_num(
                f64::from(y0) * GRID_PITCH - WIRE_BRIDGE_RADIUS_PX,
                "wire bridge start y",
            )?,
        );
    } else {
        let _ = write!(
            d,
            "M{} {}",
            try_fmt_grid(f64::from(x0), "wire x")?,
            try_fmt_grid(f64::from(y0), "wire y")?,
        );
    }
    for (pair, plan) in simplified.windows(2).zip(&seg_bridges) {
        let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
        if !plan.is_empty() {
            let left_to_right = ax < bx;
            let sweep = u8::from(left_to_right);
            let cy_px = f64::from(ay) * GRID_PITCH;
            let cy = try_fmt_num(cy_px, "wire bridge y")?;
            if plan.start_split {
                let ax_px = f64::from(ax) * GRID_PITCH;
                let exit_px = if left_to_right {
                    ax_px + WIRE_BRIDGE_RADIUS_PX
                } else {
                    ax_px - WIRE_BRIDGE_RADIUS_PX
                };
                let exit = try_fmt_num(exit_px, "wire bridge start exit x")?;
                let _ = write!(d, " A{r_str} {r_str} 0 0 {sweep} {exit} {cy}");
            }
            for &cx in &plan.interior_xs {
                let cx_px = f64::from(cx) * GRID_PITCH;
                let (enter_px, exit_px) = if left_to_right {
                    (cx_px - WIRE_BRIDGE_RADIUS_PX, cx_px + WIRE_BRIDGE_RADIUS_PX)
                } else {
                    (cx_px + WIRE_BRIDGE_RADIUS_PX, cx_px - WIRE_BRIDGE_RADIUS_PX)
                };
                let enter = try_fmt_num(enter_px, "wire bridge enter x")?;
                let exit = try_fmt_num(exit_px, "wire bridge exit x")?;
                let _ = write!(d, " L{enter} {cy} A{r_str} {r_str} 0 0 {sweep} {exit} {cy}");
            }
            if plan.end_split {
                let bx_px = f64::from(bx) * GRID_PITCH;
                let enter_px = if left_to_right {
                    bx_px - WIRE_BRIDGE_RADIUS_PX
                } else {
                    bx_px + WIRE_BRIDGE_RADIUS_PX
                };
                let enter = try_fmt_num(enter_px, "wire bridge end enter x")?;
                let apex_x = try_fmt_num(bx_px, "wire bridge end apex x")?;
                let apex_y = try_fmt_num(cy_px - WIRE_BRIDGE_RADIUS_PX, "wire bridge end apex y")?;
                let _ = write!(
                    d,
                    " L{enter} {cy} A{r_str} {r_str} 0 0 {sweep} {apex_x} {apex_y}"
                );
                continue;
            }
        }
        let _ = write!(
            d,
            " L{} {}",
            try_fmt_grid(f64::from(bx), "wire x")?,
            try_fmt_grid(f64::from(by), "wire y")?,
        );
    }

    out.push_str(r#"    <path class="wire" data-net=""#);
    push_xml_escaped(out, &wire.net);
    out.push_str(r#"" d=""#);
    out.push_str(&d);
    if page {
        out.push_str("\"/>\n");
    } else {
        out.push_str(r#""><title>net: "#);
        push_xml_escaped(out, &wire.net);
        out.push_str("</title></path>\n");
    }
    Ok(())
}

fn write_junction(
    out: &mut String,
    junction: &SceneJunction,
    page: bool,
) -> Result<(), RenderError> {
    let Some(at) = junction.at.as_option() else {
        return Ok(());
    };
    let cx = try_fmt_grid(f64::from(at.x), "junction cx")?;
    let cy = try_fmt_grid(f64::from(at.y), "junction cy")?;
    let r = try_fmt_num(JUNCTION_RADIUS_PX, "junction radius")?;
    out.push_str(r#"    <circle class="junction" data-net=""#);
    push_xml_escaped(out, &junction.net);
    if page {
        let _ = writeln!(out, r#"" cx="{cx}" cy="{cy}" r="{r}"/>"#);
    } else {
        let _ = write!(out, r#"" cx="{cx}" cy="{cy}" r="{r}"><title>net: "#);
        push_xml_escaped(out, &junction.net);
        out.push_str("</title></circle>\n");
    }
    Ok(())
}

fn write_part(
    out: &mut String,
    part: &ScenePart,
    symbols: &BTreeMap<&str, &Symbol>,
    placements: &[TextPlacement],
    sizes_in_um: bool,
    page: bool,
) -> Result<(), RenderError> {
    let sym = symbols.get(part.symbol_id.as_str()).ok_or_else(|| {
        RenderError::new(format!(
            "part `{}` references unknown symbol_id `{}`",
            part.name, part.symbol_id
        ))
    })?;
    let tf = part_transform(part)?;
    let kind_class = part_kind_css_class(&part.kind)?;

    out.push_str(r#"    <g class="part "#);
    out.push_str(kind_class);
    out.push_str(r#"" data-part=""#);
    push_xml_escaped(out, &part.name);
    out.push('"');
    if !part.child_module.is_empty() {
        out.push_str(r#" data-child-module=""#);
        push_xml_escaped(out, &part.child_module);
        out.push('"');
    }
    out.push_str(">\n");

    if page {
        // A page's target for a pointer to find the part by: its box, under
        // the symbol, so that its pins' targets stand above it.
        if let Some(b) = part.r#box.as_option() {
            let x = try_fmt_grid(f64::from(b.min_x), "part hit x")?;
            let y = try_fmt_grid(f64::from(b.min_y), "part hit y")?;
            let w = try_fmt_grid(f64::from(b.max_x) - f64::from(b.min_x), "part hit width")?;
            let h = try_fmt_grid(f64::from(b.max_y) - f64::from(b.min_y), "part hit height")?;
            let _ = writeln!(
                out,
                r#"      <rect class="part-hit" x="{x}" y="{y}" width="{w}" height="{h}"/>"#,
            );
        }
    } else {
        // Tooltip <title> with part name, kind, class, size/module, and doc.
        out.push_str("      <title>");
        push_xml_escaped(out, &format_part_tooltip(part, sizes_in_um));
        out.push_str("</title>\n");
    }

    // 1. Transformed symbol vector shapes.
    let is_instance = part.kind == "instance";
    for shape_proto in &sym.shapes {
        validate_raw_shape(shape_proto)?;
        let transformed = tf.apply_shape(shape_proto).ok_or_else(|| {
            RenderError::new(format!(
                "non-finite transformed shape on part `{}`",
                part.name
            ))
        })?;
        write_shape(out, &transformed, is_instance, false)?;
    }

    // 2. Upright symbol artwork texts.
    for txt in &sym.texts {
        let transformed = tf.apply_symbol_text(txt).ok_or_else(|| {
            RenderError::new(format!(
                "non-finite transformed text on part `{}`",
                part.name
            ))
        })?;
        let anchor = transformed
            .anchor
            .as_known()
            .and_then(TextAnchor::from_proto)
            .unwrap_or(TextAnchor::Start);
        let css = if transformed.css_class == "mark" {
            "mark-text"
        } else {
            "art-label"
        };
        write_text(
            out,
            "      ",
            css,
            anchor,
            transformed.x * GRID_PITCH,
            transformed.y * GRID_PITCH,
            &transformed.text,
        )?;
    }

    // 3. Upright outline pin labels (adjusted cleanly for quarter turns).
    for sym_pin in &sym.pins {
        if !sym_pin.has_label || sym_pin.label.is_empty() {
            continue;
        }
        let (lx, ly, anchor) = transform_pin_label(sym_pin, tf).ok_or_else(|| {
            RenderError::new(format!(
                "invalid or non-finite pin label geometry on part `{}` pin `{}`",
                part.name, sym_pin.name
            ))
        })?;
        let css = if is_sign_label(&sym_pin.label) {
            "pin-sign"
        } else {
            "pin-label"
        };
        write_text(
            out,
            "      ",
            css,
            anchor,
            lx * GRID_PITCH,
            ly * GRID_PITCH,
            &sym_pin.label,
        )?;
    }

    // 4. Interactive pin target groups (`data-pin`, `data-net`).
    for pin in &part.pins {
        let Some(at) = pin.at.as_option() else {
            continue;
        };
        let cx = try_fmt_grid(f64::from(at.x), "pin hit cx")?;
        let cy = try_fmt_grid(f64::from(at.y), "pin hit cy")?;
        let r = try_fmt_num(PIN_HIT_RADIUS_PX, "pin hit radius")?;
        out.push_str(r#"      <g class="pin-target" data-pin=""#);
        push_xml_escaped(out, &part.name);
        out.push('.');
        push_xml_escaped(out, &pin.name);
        out.push_str(r#"" data-net=""#);
        push_xml_escaped(out, &pin.net);
        if page {
            let _ = writeln!(
                out,
                r#""><circle class="pin-hit" cx="{cx}" cy="{cy}" r="{r}"/></g>"#,
            );
            continue;
        }
        let _ = write!(
            out,
            r#""><circle class="pin-hit" cx="{cx}" cy="{cy}" r="{r}"/><title>"#,
        );
        push_xml_escaped(out, &part.name);
        out.push('.');
        push_xml_escaped(out, &pin.name);
        if !pin.net.is_empty() {
            out.push_str(" (net: ");
            push_xml_escaped(out, &pin.net);
            out.push(')');
        }
        out.push_str("</title></g>\n");
    }

    // 5. Part annotations (name, device_class, size_text, child_module).
    for tp in placements {
        write_text(
            out,
            "      ",
            tp.css_class,
            tp.anchor,
            tp.x * GRID_PITCH,
            tp.y * GRID_PITCH,
            &tp.text,
        )?;
    }

    out.push_str("    </g>\n");
    Ok(())
}

/// Transforms a symbol pin's label while keeping text upright and clear of
/// symbol borders and stubs in all 8 flip × turn orientations, including 90°
/// and 270° quarter turns.
fn transform_pin_label(pin: &SymbolPin, tf: Transform) -> Option<(f64, f64, TextAnchor)> {
    let transformed = tf.apply_symbol_pin(pin)?;
    let pin_at = transformed.at.as_option().map(GridPoint::from_proto)?;
    let pin_dir = transformed
        .direction
        .as_known()
        .and_then(Direction::from_proto)?;
    let lbl_at = transformed.label_at.as_option().map(Point::from_proto)?;
    let base_anchor = transformed
        .label_anchor
        .as_known()
        .and_then(TextAnchor::from_proto)
        .unwrap_or(TextAnchor::Middle);

    if !tf.turn.is_quarter() {
        return Some((lbl_at.x, lbl_at.y, base_anchor));
    }

    let dx = lbl_at.x - f64::from(pin_at.x);
    let dy = lbl_at.y - f64::from(pin_at.y);

    // After a 90° or 270° turn, horizontal offsets become vertical and vice
    // versa. Choose the anchor from which side of the pin/stub the label now
    // stands on so text never crosses over a box edge or stub line.
    let anchor = if dx > 0.05 {
        TextAnchor::Start
    } else if dx < -0.05 {
        TextAnchor::End
    } else {
        TextAnchor::Middle
    };

    // Ensure enough vertical breathing room when a formerly horizontal 0.35
    // margin rotates onto a top/bottom edge (both on a `box` edge at `0.35`
    // from `pin_at` and on a 1-step-stubbed `triangle`/`trapezoid` flat edge
    // at `1.35` from `pin_at`) or above/below a horizontal stub.
    let y = if dx.abs() <= 0.05 && dy.abs() > 0.05 && dy.abs() < 0.55 {
        f64::from(pin_at.y) + dy.signum() * 0.55
    } else if dx.abs() <= 0.05 && dy.abs() > 1.20 && dy.abs() < 1.50 {
        f64::from(pin_at.y) + dy.signum() * 1.52
    } else if pin_dir.is_horizontal() && dy.abs() > 0.05 && dy.abs() < 0.42 {
        f64::from(pin_at.y) + dy.signum() * 0.42
    } else {
        lbl_at.y
    };

    // Keep box-edge horizontal padding consistent when a box's top/bottom pin
    // (0.55 vertical inset) rotates onto a left/right edge, without disturbing
    // interior trapezoid/triangle labels (`dx.abs() > 0.65`). For stub labels
    // beside a rotated horizontal stub (`pin_dir.is_horizontal()` and
    // `dy.abs() > 0.05`), tuck near the outer pin end (`0.18`) so text stays
    // clear of slanted triangle edges.
    let x = if dy.abs() <= 0.05 && dx.abs() > 0.45 && dx.abs() <= 0.65 {
        f64::from(pin_at.x) + dx.signum() * 0.35
    } else if pin_dir.is_horizontal() && dy.abs() > 0.05 && dx.abs() > 0.30 && dx.abs() <= 0.65 {
        f64::from(pin_at.x) + dx.signum() * 0.18
    } else {
        lbl_at.x
    };

    Some((x, y, anchor))
}

fn is_sign_label(text: &str) -> bool {
    matches!(text, "+" | "-" | "\u{2212}")
}

fn format_part_tooltip(part: &ScenePart, sizes_in_um: bool) -> String {
    let mut details = Vec::new();
    if !part.kind.is_empty() {
        details.push(part.kind.clone());
    }
    if !part.device_class.is_empty() {
        details.push(part.device_class.clone());
    }
    if !part.size_text.is_empty() {
        details.push(size_text(part, sizes_in_um));
    }
    if !part.child_module.is_empty() {
        details.push(format!("module: {}", part.child_module));
    }
    let mut tip = if details.is_empty() {
        part.name.clone()
    } else {
        format!("{} ({})", part.name, details.join(", "))
    };
    if !part.doc.is_empty() {
        tip.push_str(" — ");
        tip.push_str(part.doc.trim());
    }
    tip
}

fn write_shape(
    out: &mut String,
    s: &symbol_proto::Shape,
    is_instance: bool,
    is_flag: bool,
) -> Result<(), RenderError> {
    let Some(kind) = &s.kind else {
        return Ok(());
    };
    let css = shape_css_class(s, kind, is_instance, is_flag);
    match kind {
        shape::Kind::Path(path) => {
            let d = format_path_d(path)?;
            if d.is_empty() {
                return Ok(());
            }
            let _ = writeln!(out, r#"      <path class="{css}" d="{d}"/>"#);
        }
        shape::Kind::Line(line) => {
            let (Some(a), Some(b)) = (line.from.as_option(), line.to.as_option()) else {
                return Ok(());
            };
            let _ = writeln!(
                out,
                r#"      <line class="{css}" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                try_fmt_grid(a.x, "line x1")?,
                try_fmt_grid(a.y, "line y1")?,
                try_fmt_grid(b.x, "line x2")?,
                try_fmt_grid(b.y, "line y2")?,
            );
        }
        shape::Kind::Polyline(poly) => {
            if poly.points.len() < 2 {
                return Ok(());
            }
            let pts = format_points(&poly.points)?;
            let _ = writeln!(out, r#"      <polyline class="{css}" points="{pts}"/>"#);
        }
        shape::Kind::Polygon(poly) => {
            if poly.points.len() < 3 {
                return Ok(());
            }
            let pts = format_points(&poly.points)?;
            let _ = writeln!(out, r#"      <polygon class="{css}" points="{pts}"/>"#);
        }
        shape::Kind::Rect(rect) => {
            if rect.width < 0.0 || rect.height < 0.0 || rect.rx < 0.0 || rect.ry < 0.0 {
                return Err(RenderError::new("rect dimensions must be non-negative"));
            }
            let x = try_fmt_grid(rect.x, "rect x")?;
            let y = try_fmt_grid(rect.y, "rect y")?;
            let w = try_fmt_grid(rect.width, "rect width")?;
            let h = try_fmt_grid(rect.height, "rect height")?;
            let _ = try_fmt_grid(rect.x + rect.width, "rect max x")?;
            let _ = try_fmt_grid(rect.y + rect.height, "rect max y")?;
            let _ = write!(
                out,
                r#"      <rect class="{css}" x="{x}" y="{y}" width="{w}" height="{h}""#,
            );
            if rect.rx > 0.0 {
                let rx = try_fmt_grid(rect.rx, "rect rx")?;
                let _ = write!(out, r#" rx="{rx}""#);
            }
            if rect.ry > 0.0 {
                let ry = try_fmt_grid(rect.ry, "rect ry")?;
                let _ = write!(out, r#" ry="{ry}""#);
            }
            out.push_str("/>\n");
        }
        shape::Kind::Circle(c) => {
            if c.r < 0.0 {
                return Err(RenderError::new("circle radius must be non-negative"));
            }
            let _ = writeln!(
                out,
                r#"      <circle class="{css}" cx="{}" cy="{}" r="{}"/>"#,
                try_fmt_grid(c.cx, "circle cx")?,
                try_fmt_grid(c.cy, "circle cy")?,
                try_fmt_grid(c.r, "circle r")?,
            );
        }
        shape::Kind::Ellipse(e) => {
            if e.rx < 0.0 || e.ry < 0.0 {
                return Err(RenderError::new("ellipse radii must be non-negative"));
            }
            let _ = writeln!(
                out,
                r#"      <ellipse class="{css}" cx="{}" cy="{}" rx="{}" ry="{}"/>"#,
                try_fmt_grid(e.cx, "ellipse cx")?,
                try_fmt_grid(e.cy, "ellipse cy")?,
                try_fmt_grid(e.rx, "ellipse rx")?,
                try_fmt_grid(e.ry, "ellipse ry")?,
            );
        }
    }
    Ok(())
}

fn shape_css_class(
    s: &symbol_proto::Shape,
    kind: &shape::Kind,
    is_instance: bool,
    is_flag: bool,
) -> &'static str {
    if is_flag && s.css_class == "outline" {
        return "flag-body";
    }
    match s.css_class.as_str() {
        "outline" => {
            if is_instance && matches!(kind, shape::Kind::Rect(_) | shape::Kind::Polygon(_)) {
                "inst-body"
            } else {
                "outline"
            }
        }
        "pin" => "pin",
        "fill" => "fill",
        "thin" => "thin",
        "mark" => {
            if matches!(kind, shape::Kind::Circle(_) | shape::Kind::Ellipse(_)) {
                "mark-bubble"
            } else {
                "mark"
            }
        }
        "label" => "art-label",
        _ => "outline",
    }
}

fn format_points(points: &[symbol_proto::Point]) -> Result<String, RenderError> {
    let mut s = String::new();
    for (i, pt) in points.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        let x = try_fmt_grid(pt.x, "point x")?;
        let y = try_fmt_grid(pt.y, "point y")?;
        let _ = write!(s, "{x},{y}");
    }
    Ok(s)
}

fn format_path_d(path: &symbol_proto::Path) -> Result<String, RenderError> {
    let mut d = String::new();
    for seg in &path.segments {
        let Some(kind) = &seg.kind else {
            continue;
        };
        if !d.is_empty() {
            d.push(' ');
        }
        match kind {
            path_segment::Kind::MoveTo(m) => {
                if let Some(pt) = m.to.as_option() {
                    let _ = write!(
                        d,
                        "M{} {}",
                        try_fmt_grid(pt.x, "path M x")?,
                        try_fmt_grid(pt.y, "path M y")?,
                    );
                }
            }
            path_segment::Kind::LineTo(l) => {
                if let Some(pt) = l.to.as_option() {
                    let _ = write!(
                        d,
                        "L{} {}",
                        try_fmt_grid(pt.x, "path L x")?,
                        try_fmt_grid(pt.y, "path L y")?,
                    );
                }
            }
            path_segment::Kind::CubicTo(c) => {
                if let (Some(c1), Some(c2), Some(to)) =
                    (c.c1.as_option(), c.c2.as_option(), c.to.as_option())
                {
                    let _ = write!(
                        d,
                        "C{} {} {} {} {} {}",
                        try_fmt_grid(c1.x, "path C c1.x")?,
                        try_fmt_grid(c1.y, "path C c1.y")?,
                        try_fmt_grid(c2.x, "path C c2.x")?,
                        try_fmt_grid(c2.y, "path C c2.y")?,
                        try_fmt_grid(to.x, "path C to.x")?,
                        try_fmt_grid(to.y, "path C to.y")?,
                    );
                }
            }
            path_segment::Kind::QuadTo(q) => {
                if let (Some(c), Some(to)) = (q.c.as_option(), q.to.as_option()) {
                    let _ = write!(
                        d,
                        "Q{} {} {} {}",
                        try_fmt_grid(c.x, "path Q c.x")?,
                        try_fmt_grid(c.y, "path Q c.y")?,
                        try_fmt_grid(to.x, "path Q to.x")?,
                        try_fmt_grid(to.y, "path Q to.y")?,
                    );
                }
            }
            path_segment::Kind::ArcTo(a) => {
                if let Some(to) = a.to.as_option() {
                    let _ = write!(
                        d,
                        "A{} {} {} {} {} {} {}",
                        try_fmt_grid(a.rx, "path A rx")?,
                        try_fmt_grid(a.ry, "path A ry")?,
                        try_fmt_num(a.x_rotation, "path A x_rotation")?,
                        u8::from(a.large_arc),
                        u8::from(a.sweep),
                        try_fmt_grid(to.x, "path A to.x")?,
                        try_fmt_grid(to.y, "path A to.y")?,
                    );
                }
            }
            path_segment::Kind::Close(_) => d.push('Z'),
        }
    }
    Ok(d)
}

/// Validates non-negative dimensions on a raw symbol shape before `Transform`
/// normalizes rectangle corner ordering.
fn validate_raw_shape(s: &symbol_proto::Shape) -> Result<(), RenderError> {
    match &s.kind {
        Some(shape::Kind::Rect(rect))
            if !rect.width.is_finite()
                || !rect.height.is_finite()
                || rect.width < 0.0
                || rect.height < 0.0
                || !rect.rx.is_finite()
                || !rect.ry.is_finite()
                || rect.rx < 0.0
                || rect.ry < 0.0 =>
        {
            Err(RenderError::new(
                "rect dimensions must be finite and non-negative",
            ))
        }
        Some(shape::Kind::Circle(c)) if !c.r.is_finite() || c.r < 0.0 => Err(RenderError::new(
            "circle radius must be finite and non-negative",
        )),
        Some(shape::Kind::Ellipse(e))
            if !e.rx.is_finite() || !e.ry.is_finite() || e.rx < 0.0 || e.ry < 0.0 =>
        {
            Err(RenderError::new(
                "ellipse radii must be finite and non-negative",
            ))
        }
        _ => Ok(()),
    }
}

/// Resolves the horizontal elbow direction (`Left` or `Right`) for a sideways
/// supply or ground label.
fn elbow_direction(
    label: &SceneLabel,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
) -> Option<Direction> {
    if let Some(pin_ref) = label.pin.as_option()
        && let Some(&dir) = pin_dirs.get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
    {
        return match dir {
            Direction::Left => Some(Direction::Left),
            Direction::Right => Some(Direction::Right),
            _ => Some(Direction::Right),
        };
    }
    if label.has_stub
        && let (Some(at), Some(sf)) = (label.at.as_option(), label.stub_from.as_option())
        && at.x != sf.x
    {
        return Some(if at.x < sf.x {
            Direction::Left
        } else {
            Direction::Right
        });
    }
    Some(Direction::Right)
}

/// Computes canonical label geometry via [`schematic_geometry::layout_label`]
/// so rendered labels agree identically with `TEXT_OVER_WIRE` checks.
fn resolved_label_layout(
    label: &SceneLabel,
    at: GridPoint,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
) -> LabelLayout {
    let kind = label.kind.as_known().unwrap_or(LabelKind::NET);
    let pin_dir = label.pin.as_option().and_then(|pin_ref| {
        pin_dirs
            .get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
            .copied()
    });
    let explicit_side = label.side.as_known().and_then(Direction::from_proto);
    let side = effective_label_side(kind, explicit_side, pin_dir);
    let elbow_dir = elbow_direction(label, pin_dirs);
    layout_label(at, &label.net, kind, side, elbow_dir, label.elbow)
}

fn write_label(
    out: &mut String,
    label: &SceneLabel,
    pin_dirs: &BTreeMap<(&str, &str), Direction>,
    page: bool,
) -> Result<(), RenderError> {
    let Some(at_p) = label.at.as_option() else {
        return Ok(());
    };
    let at = GridPoint::from_proto(at_p);
    let ax = f64::from(at.x);
    let ay = f64::from(at.y);
    let kind = label.kind.as_known().unwrap_or(LabelKind::NET);
    let kind_class = match kind {
        LabelKind::SUPPLY => "supply",
        LabelKind::GROUND => "ground",
        LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => "net",
    };

    out.push_str(r#"    <g class="label "#);
    out.push_str(kind_class);
    out.push_str(r#"" data-net=""#);
    push_xml_escaped(out, &label.net);
    if page {
        out.push_str("\">\n");
    } else {
        out.push_str(r#""><title>"#);
        out.push_str(kind_class);
        out.push_str(": ");
        push_xml_escaped(out, &label.net);
        out.push_str("</title>\n");
    }

    if label.has_stub
        && let Some(sf) = label.stub_from.as_option()
    {
        let _ = writeln!(
            out,
            r#"      <line class="pin" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
            try_fmt_grid(f64::from(sf.x), "label stub x1")?,
            try_fmt_grid(f64::from(sf.y), "label stub y1")?,
            try_fmt_grid(ax, "label stub x2")?,
            try_fmt_grid(ay, "label stub y2")?,
        );
    }

    let lay = resolved_label_layout(label, at, pin_dirs);
    match kind {
        LabelKind::SUPPLY => {
            let cx = lay.symbol_cx;
            let bar_y = lay.bar_y;
            let half_bar = lay.half_bar;
            if label.elbow {
                let _ = writeln!(
                    out,
                    r#"      <polyline class="supply-stem" points="{},{} {},{} {},{}"/>"#,
                    try_fmt_grid(ax, "supply stem x0")?,
                    try_fmt_grid(ay, "supply stem y0")?,
                    try_fmt_grid(cx, "supply stem x1")?,
                    try_fmt_grid(ay, "supply stem y1")?,
                    try_fmt_grid(cx, "supply stem x2")?,
                    try_fmt_grid(bar_y, "supply stem y2")?,
                );
            } else {
                let _ = writeln!(
                    out,
                    r#"      <line class="supply-stem" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                    try_fmt_grid(ax, "supply stem x1")?,
                    try_fmt_grid(ay, "supply stem y1")?,
                    try_fmt_grid(cx, "supply stem x2")?,
                    try_fmt_grid(bar_y, "supply stem y2")?,
                );
            }
            let _ = writeln!(
                out,
                r#"      <line class="supply-bar" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                try_fmt_grid(cx - half_bar, "supply bar x1")?,
                try_fmt_grid(bar_y, "supply bar y1")?,
                try_fmt_grid(cx + half_bar, "supply bar x2")?,
                try_fmt_grid(bar_y, "supply bar y2")?,
            );
            write_text(
                out,
                "      ",
                "supply-text",
                lay.anchor,
                lay.text_x * GRID_PITCH,
                lay.text_y * GRID_PITCH,
                &label.net,
            )?;
        }
        LabelKind::GROUND => {
            let cx = lay.symbol_cx;
            let b1_y = lay.bar_y;
            let b3_y = lay.bar_end_y;
            let half_b1 = lay.half_bar;
            let b2_y = (b1_y + b3_y) * 0.5;
            let half_b2 = half_b1 * 0.62;
            let half_b3 = half_b1 * 0.27;

            if label.elbow {
                let _ = writeln!(
                    out,
                    r#"      <polyline class="ground-stem" points="{},{} {},{} {},{}"/>"#,
                    try_fmt_grid(ax, "ground stem x0")?,
                    try_fmt_grid(ay, "ground stem y0")?,
                    try_fmt_grid(cx, "ground stem x1")?,
                    try_fmt_grid(ay, "ground stem y1")?,
                    try_fmt_grid(cx, "ground stem x2")?,
                    try_fmt_grid(b1_y, "ground stem y2")?,
                );
            } else {
                let _ = writeln!(
                    out,
                    r#"      <line class="ground-stem" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                    try_fmt_grid(ax, "ground stem x1")?,
                    try_fmt_grid(ay, "ground stem y1")?,
                    try_fmt_grid(cx, "ground stem x2")?,
                    try_fmt_grid(b1_y, "ground stem y2")?,
                );
            }
            for (by, hw) in [(b1_y, half_b1), (b2_y, half_b2), (b3_y, half_b3)] {
                let _ = writeln!(
                    out,
                    r#"      <line class="ground-bar" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
                    try_fmt_grid(cx - hw, "ground bar x1")?,
                    try_fmt_grid(by, "ground bar y1")?,
                    try_fmt_grid(cx + hw, "ground bar x2")?,
                    try_fmt_grid(by, "ground bar y2")?,
                );
            }
            write_text(
                out,
                "      ",
                "ground-text",
                lay.anchor,
                lay.text_x * GRID_PITCH,
                lay.text_y * GRID_PITCH,
                &label.net,
            )?;
        }
        LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => {
            write_text(
                out,
                "      ",
                "net-label",
                lay.anchor,
                lay.text_x * GRID_PITCH,
                lay.text_y * GRID_PITCH,
                &label.net,
            )?;
        }
    }

    out.push_str("    </g>\n");
    Ok(())
}

fn flag_text_position(ax: f64, ay: f64, facing: Direction) -> (f64, f64, TextAnchor) {
    match facing {
        Direction::Left => (ax - FLAG_TEXT_OFFSET_H_GRID, ay, TextAnchor::End),
        Direction::Right => (ax + FLAG_TEXT_OFFSET_H_GRID, ay, TextAnchor::Start),
        Direction::Up => (ax, ay - FLAG_TEXT_OFFSET_V_GRID, TextAnchor::Middle),
        Direction::Down => (ax, ay + FLAG_TEXT_OFFSET_V_GRID, TextAnchor::Middle),
    }
}

fn write_flag(
    out: &mut String,
    flag: &SceneFlag,
    symbols: &BTreeMap<&str, &Symbol>,
    page: bool,
) -> Result<(), RenderError> {
    let Some(at_p) = flag.at.as_option() else {
        return Ok(());
    };
    let at = GridPoint::from_proto(at_p);
    let facing = flag
        .facing
        .as_known()
        .and_then(Direction::from_proto)
        .unwrap_or(Direction::Right);
    let dir_word = match flag.direction.as_known().unwrap_or(PortDirection::INOUT) {
        PortDirection::INPUT => "input",
        PortDirection::OUTPUT => "output",
        PortDirection::INOUT | PortDirection::PORT_DIRECTION_UNSPECIFIED => "inout",
    };

    let sym = symbols.get(flag.symbol_id.as_str()).ok_or_else(|| {
        RenderError::new(format!(
            "port flag `{}` references unknown symbol_id `{}`",
            flag.port, flag.symbol_id
        ))
    })?;
    let tf = Transform::new(at, false, flag_turn(facing));

    out.push_str(r#"    <g class="flag "#);
    out.push_str(dir_word);
    out.push_str(r#"" data-port=""#);
    push_xml_escaped(out, &flag.port);
    out.push_str(r#"" data-net=""#);
    push_xml_escaped(out, &flag.port);
    if page {
        out.push_str("\">\n");
    } else {
        out.push_str(r#""><title>port: "#);
        push_xml_escaped(out, &flag.port);
        out.push_str(" (");
        out.push_str(dir_word);
        out.push_str(")</title>\n");
    }

    if flag.has_stub
        && let Some(sf) = flag.stub_from.as_option()
    {
        let _ = writeln!(
            out,
            r#"      <line class="pin" x1="{}" y1="{}" x2="{}" y2="{}"/>"#,
            try_fmt_grid(f64::from(sf.x), "flag stub x1")?,
            try_fmt_grid(f64::from(sf.y), "flag stub y1")?,
            try_fmt_grid(f64::from(at.x), "flag stub x2")?,
            try_fmt_grid(f64::from(at.y), "flag stub y2")?,
        );
    }

    for shape_proto in &sym.shapes {
        validate_raw_shape(shape_proto)?;
        let transformed = tf.apply_shape(shape_proto).ok_or_else(|| {
            RenderError::new(format!(
                "non-finite transformed flag shape on port `{}`",
                flag.port
            ))
        })?;
        write_shape(out, &transformed, false, true)?;
    }

    let (tx, ty, anchor) = flag_text_position(f64::from(at.x), f64::from(at.y), facing);
    write_text(
        out,
        "      ",
        "flag-text",
        anchor,
        tx * GRID_PITCH,
        ty * GRID_PITCH,
        &flag.port,
    )?;

    out.push_str("    </g>\n");
    Ok(())
}

fn write_text(
    out: &mut String,
    indent: &str,
    css_class: &str,
    anchor: TextAnchor,
    x: f64,
    y: f64,
    text: &str,
) -> Result<(), RenderError> {
    let anchor_class = match anchor {
        TextAnchor::Start => "ta-start",
        TextAnchor::Middle => "ta-middle",
        TextAnchor::End => "ta-end",
    };
    let fx = try_fmt_num(x, "text x")?;
    let fy = try_fmt_num(y, "text y")?;
    let _ = write!(
        out,
        r#"{indent}<text class="{css_class} {anchor_class}" x="{fx}" y="{fy}" dy="0.35em">"#,
    );
    push_xml_escaped(out, text);
    out.push_str("</text>\n");
    Ok(())
}

/// Maps `ScenePart.kind` onto a fixed allowlist of semantic CSS classes so raw
/// scenes cannot inject reserved stylesheet classes such as `bg` or `wire`.
fn part_kind_css_class(kind: &str) -> Result<&'static str, RenderError> {
    match kind {
        "nmos" => Ok("nmos"),
        "pmos" => Ok("pmos"),
        "npn" => Ok("npn"),
        "pnp" => Ok("pnp"),
        "resistor" => Ok("resistor"),
        "capacitor" => Ok("capacitor"),
        "diode" => Ok("diode"),
        "vsource" => Ok("vsource"),
        "isource" => Ok("isource"),
        "inductor" => Ok("inductor"),
        "ideal_resistor" => Ok("ideal_resistor"),
        "switch" => Ok("switch"),
        "vcvs" => Ok("vcvs"),
        "vccs" => Ok("vccs"),
        "instance" => Ok("instance"),
        "" => Ok("device"),
        other => Err(RenderError::new(format!("unknown part kind `{other}`"))),
    }
}

/// Validates that `text` contains only characters permitted in XML 1.0
/// (rejecting NUL and disallowed control characters).
fn validate_xml_text(text: &str, context: &str) -> Result<(), RenderError> {
    for ch in text.chars() {
        let code = ch as u32;
        let valid = matches!(
            code,
            0x09 | 0x0A | 0x0D | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10_FFFF
        );
        if !valid {
            return Err(RenderError::new(format!(
                "{context} contains invalid XML 1.0 character U+{code:04X}"
            )));
        }
    }
    Ok(())
}

fn validate_scene_strings(scene: &Scene) -> Result<(), RenderError> {
    validate_xml_text(&scene.module, "scene.module")?;
    validate_xml_text(&scene.doc, "scene.doc")?;
    for sym in &scene.symbols {
        validate_xml_text(&sym.id, "symbol.id")?;
        if let Some(s) = sym.symbol.as_option() {
            for t in &s.texts {
                validate_xml_text(&t.text, "symbol.text")?;
            }
            for p in &s.pins {
                validate_xml_text(&p.name, "symbol.pin.name")?;
                validate_xml_text(&p.label, "symbol.pin.label")?;
            }
        }
    }
    for wire in &scene.wires {
        validate_xml_text(&wire.net, "wire.net")?;
    }
    for junction in &scene.junctions {
        validate_xml_text(&junction.net, "junction.net")?;
    }
    for part in &scene.parts {
        validate_xml_text(&part.name, "part.name")?;
        validate_xml_text(&part.kind, "part.kind")?;
        validate_xml_text(&part.device_class, "part.device_class")?;
        validate_xml_text(&part.size_text, "part.size_text")?;
        validate_xml_text(&part.child_module, "part.child_module")?;
        validate_xml_text(&part.doc, "part.doc")?;
        for pin in &part.pins {
            validate_xml_text(&pin.name, "part.pin.name")?;
            validate_xml_text(&pin.net, "part.pin.net")?;
        }
    }
    for label in &scene.labels {
        validate_xml_text(&label.net, "label.net")?;
    }
    for flag in &scene.flags {
        validate_xml_text(&flag.port, "flag.port")?;
    }
    for entry in &scene.legend {
        validate_xml_text(entry, "scene.legend")?;
    }
    Ok(())
}

fn push_xml_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
}

/// Scales a grid coordinate by [`GRID_PITCH`] and formats it deterministically,
/// returning an error if non-finite or outside [`MAX_SVG_COORD`].
fn try_fmt_grid(grid_val: f64, context: &str) -> Result<String, RenderError> {
    try_fmt_num(grid_val * GRID_PITCH, context)
}

/// Formats a finite floating-point SVG coordinate deterministically with at
/// most 3 decimal places, trimming trailing zeros and normalizing `-0` to `0`.
/// Rejects non-finite values or magnitudes exceeding [`MAX_SVG_COORD`].
fn try_fmt_num(v: f64, context: &str) -> Result<String, RenderError> {
    try_fmt_decimals(v, 3, context)
}

/// Formats a viewBox or clip coordinate with up to 6 decimal places (trimming
/// trailing zeros) so fractional `--window` dimensions are preserved accurately
/// without changing integer or <=3-decimal golden coordinates.
fn try_fmt_precise(v: f64, context: &str) -> Result<String, RenderError> {
    try_fmt_decimals(v, 6, context)
}

fn try_fmt_decimals(v: f64, decimals: usize, context: &str) -> Result<String, RenderError> {
    if !v.is_finite() || v.abs() > MAX_SVG_COORD {
        return Err(RenderError::new(format!(
            "{context} ({v}) overflows supported SVG coordinate range"
        )));
    }
    let clean = if v == 0.0 { 0.0 } else { v };
    let mut s = format!("{clean:.decimals$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    Ok(if s == "-0" { "0".to_string() } else { s })
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffa::{EnumValue, MessageField};
    use schematic_geometry::{
        DeviceKind, device_symbol, device_symbol_id, flag_symbol, flag_symbol_id,
    };

    fn sample_inverter_scene() -> Scene {
        use schematic_geometry::{
            LabelAt, LabelInput, PartInput, PartKind, PinRef, PortAt, PortDirection as GPortDir,
            PortInput, PortRole, SceneInput, Track, WireInput, WireStep, resolve,
        };
        let input = SceneInput {
            module: "inverter".into(),
            doc: "A CMOS inverter.".into(),
            ports: vec![
                PortInput {
                    name: "a".into(),
                    direction: GPortDir::Input,
                    role: PortRole::Signal,
                    at: Some(PortAt::Point(GridPoint::new(4, 10))),
                    no_connect: false,
                    source: None,
                },
                PortInput {
                    name: "y".into(),
                    direction: GPortDir::Output,
                    role: PortRole::Signal,
                    at: Some(PortAt::Point(GridPoint::new(18, 10))),
                    no_connect: false,
                    source: None,
                },
                PortInput {
                    name: "vdd".into(),
                    direction: GPortDir::Inout,
                    role: PortRole::Supply,
                    at: None,
                    no_connect: false,
                    source: None,
                },
                PortInput {
                    name: "vss".into(),
                    direction: GPortDir::Inout,
                    role: PortRole::Ground,
                    at: None,
                    no_connect: false,
                    source: None,
                },
            ],
            parts: vec![
                PartInput {
                    name: "MP".into(),
                    kind: PartKind::Device(DeviceKind::Pmos),
                    symbol_id: None,
                    symbol: None,
                    expected_ports: None,
                    at: GridPoint::new(12, 6),
                    flip: false,
                    turn: 0,
                    device_class: "core".into(),
                    size_text: "2µ/0.18µ".into(),
                    size_formula: String::new(),
                    child_module: String::new(),
                    doc: "Pull-up PMOS".into(),
                    source: None,
                },
                PartInput {
                    name: "MN".into(),
                    kind: PartKind::Device(DeviceKind::Nmos),
                    symbol_id: None,
                    symbol: None,
                    expected_ports: None,
                    at: GridPoint::new(12, 14),
                    flip: false,
                    turn: 0,
                    device_class: "core".into(),
                    size_text: "1µ/0.18µ".into(),
                    size_formula: String::new(),
                    child_module: String::new(),
                    doc: "Pull-down NMOS".into(),
                    source: None,
                },
            ],
            wires: vec![
                WireInput {
                    net: "a".into(),
                    steps: vec![
                        WireStep::Pin(PinRef::new("MP", "g")),
                        WireStep::Track(Track::X(8)),
                        WireStep::Pin(PinRef::new("MN", "g")),
                    ],
                    source: None,
                },
                WireInput {
                    net: "a".into(),
                    steps: vec![WireStep::Port("a".into()), WireStep::Track(Track::X(8))],
                    source: None,
                },
                WireInput {
                    net: "y".into(),
                    steps: vec![
                        WireStep::Pin(PinRef::new("MP", "d")),
                        WireStep::Pin(PinRef::new("MN", "d")),
                    ],
                    source: None,
                },
                WireInput {
                    net: "y".into(),
                    steps: vec![WireStep::Port("y".into()), WireStep::Track(Track::X(12))],
                    source: None,
                },
            ],
            labels: vec![
                LabelInput {
                    net: "vdd".into(),
                    at: LabelAt::Pin(PinRef::new("MP", "s")),
                    side: None,
                    source: None,
                },
                LabelInput {
                    net: "vdd".into(),
                    at: LabelAt::Pin(PinRef::new("MP", "b")),
                    side: None,
                    source: None,
                },
                LabelInput {
                    net: "vss".into(),
                    at: LabelAt::Pin(PinRef::new("MN", "s")),
                    side: None,
                    source: None,
                },
                LabelInput {
                    net: "vss".into(),
                    at: LabelAt::Pin(PinRef::new("MN", "b")),
                    side: None,
                    source: None,
                },
            ],
            check_nets_rule: true,
            ..Default::default()
        };
        resolve(&input).expect("inverter resolves").scene
    }

    #[test]
    fn svg_is_deterministic_and_has_no_inline_presentation_attributes() {
        let scene = sample_inverter_scene();
        let svg1 = render_svg(&scene, &SvgOptions::default()).expect("renders");
        let svg2 = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert_eq!(svg1, svg2);

        // Exactly one <style> block.
        assert_eq!(svg1.matches("<style>").count(), 1);
        assert_eq!(svg1.matches("</style>").count(), 1);

        // Outside <style>, no drawn element carries inline presentation
        // attributes (stroke=, fill=, color=, font-, style=, transform=).
        let after_style = svg1.split("</style>").nth(1).expect("closing style tag");
        for banned in [
            " stroke=",
            " fill=",
            " color=",
            " font-family=",
            " font-size=",
            " font-weight=",
            " style=",
            " transform=",
        ] {
            assert!(
                !after_style.contains(banned),
                "SVG element must not carry inline attribute `{banned}`:\n{after_style}"
            );
        }

        // Data attributes and tooltips are present.
        assert!(svg1.contains(r#"class="part pmos" data-part="MP""#));
        assert!(svg1.contains(r#"class="part nmos" data-part="MN""#));
        assert!(svg1.contains(r#"data-pin="MP.g" data-net="a""#));
        assert!(svg1.contains(r#"class="wire" data-net="a""#));
        assert!(svg1.contains(r#"class="junction" data-net="a""#));
        assert!(svg1.contains(r#"<circle class="junction" data-net="a""#));
        assert!(svg1.contains(r#"r="3.2"><title>net: a</title></circle>"#));
        assert!(svg1.contains(".pin-hit { fill: none; stroke: none; pointer-events: all; }"));
        assert!(svg1.contains(r#"class="label supply" data-net="vdd""#));
        assert!(svg1.contains(r#"class="label ground" data-net="vss""#));
        assert!(svg1.contains(r#"class="flag input" data-port="a" data-net="a""#));
        assert!(svg1.contains(r#"class="flag output" data-port="y" data-net="y""#));
        assert!(svg1.contains("<title>MP (pmos, core, 2µ/0.18µ) — Pull-up PMOS</title>"));
        // Standard "core" MOSFETs hide the repetitive "core" text line on the
        // canvas while keeping it in the <title> tooltip above.
        assert!(!svg1.contains(">core</text>"));
    }

    /// The set of `data-*="…"` attributes of `name` in `svg`.
    fn data_values(svg: &str, name: &str) -> BTreeSet<String> {
        let key = format!(r#"{name}=""#);
        svg.split(&key)
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap_or("").to_owned())
            .collect()
    }

    #[test]
    fn embedded_svg_is_scoped_host_coloured_and_draws_the_file_drawing() {
        let scene = sample_inverter_scene();
        let file = render_svg(&scene, &SvgOptions::default()).expect("file renders");
        let page = render_embedded(&scene, "#view-1").expect("page renders");
        assert_eq!(
            render_embedded(&scene, "#view-1").expect("again"),
            page,
            "deterministic"
        );
        let svg = &page.svg;

        // An element of a page: no declaration, no size, no background, no
        // tooltips, and the file's viewBox, which `view_box` gives.
        assert!(
            svg.starts_with(
                r#"<svg xmlns="http://www.w3.org/2000/svg" class="schematic" viewBox=""#
            )
        );
        assert!(!svg.contains("<?xml"));
        let open = svg.lines().next().expect("the svg element");
        assert!(
            !open.contains(" width=") && !open.contains(" height="),
            "{open}"
        );
        assert!(!svg.contains(r#"class="bg""#));
        assert!(!svg.contains("<title>"));
        let view_box = open
            .split(r#"viewBox=""#)
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("a viewBox");
        assert!(file.contains(&format!(r#"viewBox="{view_box}" width="#)));
        let numbers: Vec<f64> = view_box
            .split(' ')
            .map(|n| n.parse().expect("a number"))
            .collect();
        assert_eq!(numbers, page.view_box);

        // Every rule is under the scope, and no colour is fixed: each is the
        // host's variable, a system colour, or a mix of them.
        let style = svg
            .split("<style>")
            .nth(1)
            .and_then(|rest| rest.split("</style>").next())
            .expect("style");
        for rule in style.lines().map(str::trim).filter(|line| !line.is_empty()) {
            assert!(rule.starts_with("#view-1 ."), "unscoped rule `{rule}`");
            assert_eq!(rule.matches('#').count(), 1, "fixed colour in `{rule}`");
        }
        assert!(style.contains("stroke: var(--foreground, CanvasText)"));
        assert!(style.contains("#view-1 .flag-body { fill: none;"));
        assert!(style.contains("font-family: var(--font-sans, system-ui, sans-serif)"));
        assert!(style.contains("#view-1 .wire-hit {"));
        assert!(style.contains("#view-1 .part-hit {"));

        // The same parts, pins and nets as the file, with a target for each
        // wire and part.
        for name in ["data-part", "data-pin", "data-net", "data-port"] {
            assert_eq!(data_values(svg, name), data_values(&file, name), "{name}");
        }
        assert_eq!(
            svg.matches(r#"class="part-hit""#).count(),
            scene.parts.len()
        );
        assert_eq!(
            svg.matches(r#"<polyline class="wire-hit""#).count(),
            scene
                .wires
                .iter()
                .filter(|wire| wire.points.len() >= 2)
                .count()
        );
        assert!(svg.contains(r#"<polyline class="wire-hit" data-net="a" points=""#));
    }

    #[test]
    fn embedded_svg_refuses_a_scope_that_would_break_its_rules() {
        let scene = sample_inverter_scene();
        for scope in ["", "#a { }", "#a;", "#a\n", "</style>"] {
            assert!(render_embedded(&scene, scope).is_err(), "{scope:?}");
        }
    }

    #[test]
    fn a_file_keeps_its_fixed_colours() {
        let sheet = stylesheet(&FILE_PALETTE, None);
        assert!(sheet.starts_with("    .bg { fill: #ffffff; }\n"));
        assert!(sheet.contains(
            "    .pin-label { fill: #374151; stroke: none; font-family: 'Roboto', sans-serif;"
        ));
        assert!(!sheet.contains("var("));
        for token in [
            "{paper}", "{ink}", "{muted}", "{soft}", "{dim}", "{grid-", "{font}",
        ] {
            assert!(!sheet.contains(token), "{token} left in the sheet");
        }
        assert!(!sheet.contains(".wire-hit"));
    }

    /// A body painted in the page's colour shows as a patch of it on a
    /// panel of another colour, as the specs view's grey.
    #[test]
    fn bodies_are_hollow_and_only_a_file_s_background_is_paper() {
        let painted: Vec<&str> = SVG_STYLESHEET
            .lines()
            .filter(|rule| rule.contains("fill: {paper}"))
            .collect();
        assert_eq!(painted, [".bg { fill: {paper}; }"]);
        for (palette, scope) in [(&FILE_PALETTE, None), (&PAGE_PALETTE, Some("#v"))] {
            let sheet = stylesheet(palette, scope);
            for body in ["inst-body", "flag-body", "mark-bubble"] {
                let rule = sheet
                    .lines()
                    .find(|rule| rule.contains(&format!(".{body} {{")))
                    .unwrap_or_else(|| panic!("no rule for .{body}"));
                assert!(rule.contains(&format!(".{body} {{ fill: none;")), "{rule}");
                // Hollow, it would take the pointer on its stroke alone.
                assert!(rule.contains("pointer-events: all;"), "{rule}");
            }
        }
    }

    #[test]
    fn part_size_gives_a_mosfet_its_unit_where_the_legend_does() {
        let mut scene = sample_inverter_scene();
        scene.legend = vec!["W/L in µm".into()];
        let mut part = scene.parts[0].clone();
        part.kind = "nmos".into();
        part.size_text = "2/0.5 ×4".into();
        assert_eq!(part_size(&scene, &part), "2/0.5 µm ×4");
        part.size_text = "  ".into();
        assert_eq!(part_size(&scene, &part), "");
        scene.legend.clear();
        part.size_text = "2/0.5 ×4".into();
        assert_eq!(part_size(&scene, &part), "2/0.5 ×4");
    }

    #[test]
    fn specialty_mosfet_device_class_stays_visible() {
        let mut scene = sample_inverter_scene();
        scene.parts[0].device_class = "thick_oxide".into();
        let svg = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(svg.contains(">thick_oxide</text>"));
        assert!(!svg.contains(">core</text>"));
    }

    #[test]
    fn wire_crossing_bridges_different_nets_and_skips_same_net_or_junctions() {
        let mut scene = Scene::default();
        // Vertical net "v" split across two contiguous segments meeting at (5, 5).
        scene.wires.push(SceneWire {
            net: "v".into(),
            points: vec![
                GridPoint::new(5, 2).to_proto(),
                GridPoint::new(5, 5).to_proto(),
            ],
            ..Default::default()
        });
        scene.wires.push(SceneWire {
            net: "v".into(),
            points: vec![
                GridPoint::new(5, 5).to_proto(),
                GridPoint::new(5, 10).to_proto(),
            ],
            ..Default::default()
        });
        // Horizontal L->R wire on different net "h_lr" crossing "v" at (5, 5)
        // with a redundant collinear vertex right at (5, 5).
        scene.wires.push(SceneWire {
            net: "h_lr".into(),
            points: vec![
                GridPoint::new(2, 5).to_proto(),
                GridPoint::new(5, 5).to_proto(),
                GridPoint::new(8, 5).to_proto(),
            ],
            ..Default::default()
        });
        // Horizontal R->L wire on different net "h_rl" crossing "v" at (5, 7).
        scene.wires.push(SceneWire {
            net: "h_rl".into(),
            points: vec![
                GridPoint::new(8, 7).to_proto(),
                GridPoint::new(2, 7).to_proto(),
            ],
            ..Default::default()
        });
        // Horizontal wire on same net "v" crossing at (5, 8) -> no bridge.
        scene.wires.push(SceneWire {
            net: "v".into(),
            points: vec![
                GridPoint::new(2, 8).to_proto(),
                GridPoint::new(8, 8).to_proto(),
            ],
            ..Default::default()
        });
        // Horizontal wire on different net "h_junc" crossing at (5, 9) where an
        // explicit junction dot sits -> no bridge over a junction.
        scene.wires.push(SceneWire {
            net: "h_junc".into(),
            points: vec![
                GridPoint::new(2, 9).to_proto(),
                GridPoint::new(8, 9).to_proto(),
            ],
            ..Default::default()
        });
        scene.junctions.push(SceneJunction {
            net: "v".into(),
            at: MessageField::some(GridPoint::new(5, 9).to_proto()),
            ..Default::default()
        });

        let svg = render_svg(&scene, &SvgOptions::default()).expect("renders");
        // L->R bridge arches UP (`sweep = 1`) around x=100, y=100.
        assert!(
            svg.contains(
                r#"<path class="wire" data-net="h_lr" d="M40 100 L95.2 100 A4.8 4.8 0 0 1 104.8 100 L160 100">"#
            ),
            "expected L->R upward bridge arc:\n{svg}"
        );
        // R->L bridge arches UP (`sweep = 0`) around x=100, y=140.
        assert!(
            svg.contains(
                r#"<path class="wire" data-net="h_rl" d="M160 140 L104.8 140 A4.8 4.8 0 0 0 95.2 140 L40 140">"#
            ),
            "expected R->L upward bridge arc:\n{svg}"
        );
        // Same-net horizontal wire and junctioned wire remain plain polylines.
        assert!(svg.contains(r#"<polyline class="wire" data-net="v" points="40,160 160,160">"#));
        assert!(
            svg.contains(r#"<polyline class="wire" data-net="h_junc" points="40,180 160,180">"#)
        );

        // Horizontal run split across two separate SceneWire records at (5, 6)
        // bridges cleanly via two quarter-circle arcs meeting at the apex, and
        // a duplicate-point wire preserves its <polyline> element and metadata.
        let mut split_scene = Scene::default();
        split_scene.wires.push(SceneWire {
            net: "v".into(),
            points: vec![
                GridPoint::new(5, 2).to_proto(),
                GridPoint::new(5, 10).to_proto(),
            ],
            ..Default::default()
        });
        split_scene.wires.push(SceneWire {
            net: "h_split".into(),
            points: vec![
                GridPoint::new(2, 6).to_proto(),
                GridPoint::new(5, 6).to_proto(),
            ],
            ..Default::default()
        });
        split_scene.wires.push(SceneWire {
            net: "h_split".into(),
            points: vec![
                GridPoint::new(5, 6).to_proto(),
                GridPoint::new(8, 6).to_proto(),
            ],
            ..Default::default()
        });
        split_scene.wires.push(SceneWire {
            net: "h_split_rev".into(),
            points: vec![
                GridPoint::new(8, 8).to_proto(),
                GridPoint::new(5, 8).to_proto(),
            ],
            ..Default::default()
        });
        split_scene.wires.push(SceneWire {
            net: "h_split_rev".into(),
            points: vec![
                GridPoint::new(5, 8).to_proto(),
                GridPoint::new(2, 8).to_proto(),
            ],
            ..Default::default()
        });
        split_scene.wires.push(SceneWire {
            net: "dup".into(),
            points: vec![
                GridPoint::new(2, 5).to_proto(),
                GridPoint::new(2, 5).to_proto(),
            ],
            ..Default::default()
        });
        let split_svg = render_svg(&split_scene, &SvgOptions::default()).expect("renders");
        assert!(
            split_svg.contains(
                r#"<path class="wire" data-net="h_split" d="M40 120 L95.2 120 A4.8 4.8 0 0 1 100 115.2">"#
            ),
            "expected left half of split L->R bridge:\n{split_svg}"
        );
        assert!(
            split_svg.contains(
                r#"<path class="wire" data-net="h_split" d="M100 115.2 A4.8 4.8 0 0 1 104.8 120 L160 120">"#
            ),
            "expected right half of split L->R bridge:\n{split_svg}"
        );
        assert!(
            split_svg.contains(
                r#"<path class="wire" data-net="h_split_rev" d="M160 160 L104.8 160 A4.8 4.8 0 0 0 100 155.2">"#
            ),
            "expected right half of split R->L bridge:\n{split_svg}"
        );
        assert!(
            split_svg.contains(
                r#"<path class="wire" data-net="h_split_rev" d="M100 155.2 A4.8 4.8 0 0 0 95.2 160 L40 160">"#
            ),
            "expected left half of split R->L bridge:\n{split_svg}"
        );
        assert!(
            split_svg.contains(
                r#"<polyline class="wire" data-net="dup" points="40,100 40,100"><title>net: dup</title></polyline>"#
            ),
            "expected duplicate-point wire polyline preserved:\n{split_svg}"
        );
    }

    #[test]
    fn bjt_and_ideal_bench_devices_render_cleanly() {
        use scene_rust_proto::ledare::schematic::NamedSymbol;
        let mut scene = Scene::default();
        for (i, kind) in [
            DeviceKind::Npn,
            DeviceKind::Pnp,
            DeviceKind::Vsource,
            DeviceKind::Isource,
            DeviceKind::Inductor,
            DeviceKind::IdealResistor,
            DeviceKind::Switch,
            DeviceKind::Vcvs,
            DeviceKind::Vccs,
        ]
        .into_iter()
        .enumerate()
        {
            let sym_id = device_symbol_id(kind);
            scene.symbols.push(NamedSymbol {
                id: sym_id.into(),
                symbol: MessageField::some(device_symbol(kind)),
                ..Default::default()
            });
            scene.parts.push(ScenePart {
                name: format!("D{i}"),
                kind: kind.as_str().into(),
                symbol_id: sym_id.into(),
                at: MessageField::some(GridPoint::new((i as i32) * 8 + 4, 4).to_proto()),
                ..Default::default()
            });
        }
        let svg = render_svg(&scene, &SvgOptions::default()).expect("bjt & ideal devices render");
        for kind in [
            "npn",
            "pnp",
            "vsource",
            "isource",
            "inductor",
            "ideal_resistor",
            "switch",
            "vcvs",
            "vccs",
        ] {
            assert!(
                svg.contains(&format!(r#"class="part {kind}""#)),
                "missing part kind `{kind}` in svg"
            );
        }
    }

    #[test]
    fn grid_and_window_options_render_cleanly() {
        let scene = sample_inverter_scene();
        let grid_svg = render_svg(
            &scene,
            &SvgOptions {
                show_grid: true,
                window: None,
            },
        )
        .expect("grid renders");
        assert!(grid_svg.contains(r#"class="grid""#));
        assert!(grid_svg.contains(r#"class="grid-major""#));
        assert!(grid_svg.contains(r#"class="grid-label ta-middle""#));

        let win = GridWindow::parse("6,4,16,16").expect("valid window");
        let crop_svg = render_svg(
            &scene,
            &SvgOptions {
                show_grid: false,
                window: Some(win),
            },
        )
        .expect("window renders");
        assert!(crop_svg.contains(r#"viewBox="120 80 200 240" width="200" height="240""#));

        // Sub-grid windows preserve their exact requested extent without expanding to 1 grid step.
        let sub_win = GridWindow::parse("10,10,10.5,10.25").expect("valid sub-grid window");
        let sub_svg = render_svg(
            &scene,
            &SvgOptions {
                show_grid: false,
                window: Some(sub_win),
            },
        )
        .expect("sub-grid window renders");
        assert!(sub_svg.contains(r#"viewBox="200 200 10 5" width="10" height="5""#));

        // `--grid` combined with `--window` clips artwork to the exact window so
        // it cannot draw into the ruler gutters.
        let grid_crop = render_svg(
            &scene,
            &SvgOptions {
                show_grid: true,
                window: Some(GridWindow::parse("6.5,4.5,15.5,15.5").expect("valid")),
            },
        )
        .expect("grid+window renders");
        assert!(
            grid_crop.contains(
                r#"<clipPath id="window-clip"><rect x="130" y="90" width="180" height="220"/></clipPath>"#
            )
        );
        assert!(grid_crop.contains(r#"<g class="scene-content" clip-path="url(#window-clip)">"#));
    }

    #[test]
    fn grid_window_and_scene_reject_overflow_panics_and_malformed_fields() {
        assert!(GridWindow::parse("1,2,3").is_err());
        assert!(GridWindow::parse("5,0,5,10").is_err());
        assert!(GridWindow::parse("0,10,5,5").is_err());
        assert!(GridWindow::parse("NaN,0,5,5").is_err());
        assert!(GridWindow::parse("1e307,0,2e307,1").is_err());
        assert!(GridWindow::parse("0,0,0.00007,0.00005").is_err());
        assert!(GridWindow::parse("0,0,1e-38,1e-38").is_err());
        assert!(GridWindow::parse("0,0,1e-38,1").is_err());
        assert!(GridWindow::parse("0,0,0.00999,0.01").is_err());
        assert!(GridWindow::parse("40000000000,0,40000000000.0095,0.01").is_err());
        // Exact 0.01 minimum works regardless of decimal rounding at nonzero origin.
        assert!(GridWindow::parse("0,0,0.01,0.01").is_ok());
        assert!(GridWindow::parse("10,10,10.01,10.01").is_ok());
        assert!(GridWindow::parse("40000000000,0,40000000000.01,0.01").is_ok());

        let scene = sample_inverter_scene();

        // i32::MIN window with `--grid` must NOT panic on `.abs()`.
        let min_win = GridWindow::parse("-2147483648,0,-2147483645,2").expect("fits in i64");
        let min_svg = render_svg(
            &scene,
            &SvgOptions {
                show_grid: true,
                window: Some(min_win),
            },
        )
        .expect("i32::MIN grid window renders cleanly without panic");
        assert!(min_svg.contains("-2147483645"));

        // Huge `--grid` span must return an error rather than allocating billions of lines.
        let huge_win = GridWindow::parse("0,0,1000000,1").expect("finite window");
        assert!(
            render_svg(
                &scene,
                &SvgOptions {
                    show_grid: true,
                    window: Some(huge_win),
                },
            )
            .is_err()
        );

        // NUL character in module name must be rejected instead of producing invalid XML.
        let mut bad_xml = scene.clone();
        bad_xml.module = "bad\0mod".into();
        assert!(render_svg(&bad_xml, &SvgOptions::default()).is_err());

        // Unknown / stylesheet-colliding part kind must be rejected.
        let mut bad_kind = scene.clone();
        bad_kind.parts[0].kind = "bg".into();
        assert!(render_svg(&bad_kind, &SvgOptions::default()).is_err());

        // Extreme finite shape coordinate (`1e305`) must return an error, never `inf`.
        let mut huge_shape = Scene::default();
        let mut sym = device_symbol(DeviceKind::Nmos);
        sym.shapes.push(symbol_proto::Shape {
            css_class: "outline".into(),
            kind: Some(shape::Kind::Rect(Box::new(symbol_proto::Rect {
                x: 1.0e305,
                y: 0.0,
                width: 1.0,
                height: 1.0,
                ..Default::default()
            }))),
            ..Default::default()
        });
        huge_shape
            .symbols
            .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                id: "device:nmos".into(),
                symbol: MessageField::some(sym),
                ..Default::default()
            });
        huge_shape.parts.push(ScenePart {
            name: "M1".into(),
            kind: "nmos".into(),
            symbol_id: "device:nmos".into(),
            at: MessageField::some(GridPoint::new(4, 4).to_proto()),
            ..Default::default()
        });
        assert!(render_svg(&huge_shape, &SvgOptions::default()).is_err());

        // Negative rectangle width or height must be rejected before transform.
        for (w, h) in [(-2.0, 1.0), (1.0, -2.0)] {
            let mut neg_rect = Scene::default();
            let mut sym_neg = device_symbol(DeviceKind::Nmos);
            sym_neg.shapes.push(symbol_proto::Shape {
                css_class: "outline".into(),
                kind: Some(shape::Kind::Rect(Box::new(symbol_proto::Rect {
                    x: 0.0,
                    y: 0.0,
                    width: w,
                    height: h,
                    ..Default::default()
                }))),
                ..Default::default()
            });
            neg_rect
                .symbols
                .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                    id: "device:nmos".into(),
                    symbol: MessageField::some(sym_neg),
                    ..Default::default()
                });
            neg_rect.parts.push(ScenePart {
                name: "M1".into(),
                kind: "nmos".into(),
                symbol_id: "device:nmos".into(),
                at: MessageField::some(GridPoint::new(4, 4).to_proto()),
                ..Default::default()
            });
            assert!(
                render_svg(&neg_rect, &SvgOptions::default()).is_err(),
                "negative rect ({w}, {h}) must be rejected"
            );
        }

        // NaN pin label coordinate must return an error instead of being silently dropped.
        let mut nan_pin_lbl = Scene::default();
        let mut sym2 = device_symbol(DeviceKind::Nmos);
        sym2.pins[0].has_label = true;
        sym2.pins[0].label = "g".into();
        sym2.pins[0].label_at = MessageField::some(symbol_proto::Point {
            x: f64::NAN,
            y: 0.0,
            ..Default::default()
        });
        nan_pin_lbl
            .symbols
            .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                id: "device:nmos".into(),
                symbol: MessageField::some(sym2),
                ..Default::default()
            });
        nan_pin_lbl.parts.push(ScenePart {
            name: "M1".into(),
            kind: "nmos".into(),
            symbol_id: "device:nmos".into(),
            at: MessageField::some(GridPoint::new(4, 4).to_proto()),
            ..Default::default()
        });
        assert!(render_svg(&nan_pin_lbl, &SvgOptions::default()).is_err());
    }

    #[test]
    fn unknown_symbol_id_is_reported() {
        let mut scene = Scene::default();
        scene.parts.push(ScenePart {
            name: "M1".into(),
            kind: "nmos".into(),
            symbol_id: "device:missing".into(),
            at: MessageField::some(GridPoint::new(4, 4).to_proto()),
            ..Default::default()
        });
        let err = render_svg(&scene, &SvgOptions::default()).unwrap_err();
        assert!(err.message.contains("device:missing"));
    }

    #[test]
    fn standalone_symbol_and_flag_smoke() {
        use scene_rust_proto::ledare::schematic::NamedSymbol;
        let mut scene = Scene::default();
        scene.symbols.push(NamedSymbol {
            id: device_symbol_id(DeviceKind::Nmos).into(),
            symbol: MessageField::some(device_symbol(DeviceKind::Nmos)),
            ..Default::default()
        });
        scene.symbols.push(NamedSymbol {
            id: flag_symbol_id(schematic_geometry::PortDirection::Input).into(),
            symbol: MessageField::some(flag_symbol(schematic_geometry::PortDirection::Input)),
            ..Default::default()
        });
        scene.flags.push(SceneFlag {
            port: "in".into(),
            direction: EnumValue::from(PortDirection::INPUT),
            symbol_id: "flag:input".into(),
            at: MessageField::some(GridPoint::new(4, 4).to_proto()),
            facing: EnumValue::from(symbol_proto::Direction::LEFT),
            r#box: MessageField::some(GridBox::new(2, 3, 4, 5).to_proto()),
            ..Default::default()
        });
        let svg = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(svg.contains("flag:input") || svg.contains(r#"data-port="in""#));
    }

    #[test]
    fn symbol_preview_scene_renders_outline_and_drawn_symbols() {
        let ports = vec![
            schematic_geometry::PortSpec::new(
                "vin",
                schematic_geometry::PortDirection::Input,
                schematic_geometry::PortRole::Signal,
            ),
            schematic_geometry::PortSpec::new(
                "vout",
                schematic_geometry::PortDirection::Output,
                schematic_geometry::PortRole::Signal,
            ),
        ];
        let sym = schematic_geometry::default_box(&ports).expect("default box");
        let preview = symbol_preview_scene(&sym, "stage").expect("preview scene");
        assert!(!is_empty_scene(&preview));
        assert!(is_empty_scene(&Scene::default()));
        assert!(preview.labels.is_empty());
        let svg = render_svg(&preview, &SvgOptions::default()).expect("renders outline preview");
        assert!(svg.contains(r#"data-part="stage""#));
        assert!(svg.contains("vin"));
        assert!(svg.contains("vout"));

        let drawn_sym = schematic_geometry::drawn(
            GridPoint::new(-3, -2),
            GridPoint::new(3, 2),
            &[
                schematic_geometry::SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
                schematic_geometry::SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
                schematic_geometry::SymbolPinSpec::new("vdd", GridPoint::new(0, -1), "up"),
            ],
            r#"<polygon points="-2,-2 -2,2 2,0" class="outline"/>"#,
            Some(&["a", "y", "vdd"]),
        )
        .expect("drawn sym");
        let drawn_preview = symbol_preview_scene(&drawn_sym, "inv").expect("drawn preview");
        assert_eq!(drawn_preview.labels.len(), 3);
        assert!(
            drawn_preview
                .labels
                .iter()
                .any(|l| l.net == "vdd" && l.has_stub)
        );
        let drawn_svg =
            render_svg(&drawn_preview, &SvgOptions::default()).expect("renders drawn preview");
        assert!(drawn_svg.contains(r#"data-part="inv""#));
        assert!(drawn_svg.contains("vdd"));
    }

    #[test]
    fn legend_renders_consistently_and_expands_viewbox_for_wide_glyphs() {
        let mut scene = sample_inverter_scene();
        scene.legend = vec![
            "Bulk: PMOS = vdd, NMOS = vss (unless drawn)".into(),
            "W/L in µm".into(),
        ];
        let joined = "Bulk: PMOS = vdd, NMOS = vss (unless drawn) · W/L in µm";

        let svg_plain = render_svg(&scene, &SvgOptions::default()).expect("plain renders");
        assert!(svg_plain.contains(r#"<g class="legend">"#));
        assert!(svg_plain.contains(r#"class="legend-text ta-start""#));
        assert!(svg_plain.contains(joined));

        let svg_grid = render_svg(
            &scene,
            &SvgOptions {
                show_grid: true,
                window: None,
            },
        )
        .expect("grid renders");
        assert!(svg_grid.contains(r#"<g class="legend">"#));
        assert!(svg_grid.contains(joined));

        // Windowed SVG preserves the legend at its sheet coordinates (clipped by
        // viewBox or `#window-clip`) without expanding the requested window.
        let win = GridWindow::parse("6,4,16,16").expect("valid window");
        for show_grid in [false, true] {
            let svg_win = render_svg(
                &scene,
                &SvgOptions {
                    show_grid,
                    window: Some(win),
                },
            )
            .expect("window renders");
            assert!(
                svg_win.contains(r#"<g class="legend">"#),
                "windowed render (grid={show_grid}) keeps legend at sheet coordinates for parity"
            );
            if !show_grid {
                assert!(svg_win.contains(r#"viewBox="120 80 200 240""#));
            }
        }

        // Wide glyphs (40 × 'W') on a narrow scene expand the viewBox width well
        // past actual Roboto Regular advance (~337 px) so nothing clips.
        let mut narrow_no_legend = Scene::default();
        narrow_no_legend
            .symbols
            .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                id: device_symbol_id(DeviceKind::Nmos).into(),
                symbol: MessageField::some(device_symbol(DeviceKind::Nmos)),
                ..Default::default()
            });
        narrow_no_legend.parts.push(ScenePart {
            name: "M1".into(),
            kind: "nmos".into(),
            symbol_id: device_symbol_id(DeviceKind::Nmos).into(),
            at: MessageField::some(GridPoint::new(4, 4).to_proto()),
            r#box: MessageField::some(GridBox::new(2, 2, 5, 6).to_proto()),
            text_room: MessageField::some(GridBox::new(5, 2, 9, 6).to_proto()),
            ..Default::default()
        });
        let svg_no_leg = render_svg(&narrow_no_legend, &SvgOptions::default()).expect("no legend");
        let mut narrow_with_legend = narrow_no_legend;
        narrow_with_legend.legend = vec!["W".repeat(40)];
        let svg_with_leg =
            render_svg(&narrow_with_legend, &SvgOptions::default()).expect("with legend");
        let parse_width = |svg: &str| -> f64 {
            let marker = r#"width=""#;
            let start = svg.find(marker).unwrap() + marker.len();
            let end = start + svg[start..].find('"').unwrap();
            svg[start..end].parse::<f64>().unwrap()
        };
        assert!(
            parse_width(&svg_with_leg) >= 360.0 + 2.0 * PLAIN_MARGIN_GRID * GRID_PITCH - 1.0,
            "40 'W' glyphs must reserve at least 360 px + margins, got {}",
            parse_width(&svg_with_leg)
        );
        assert!(
            parse_width(&svg_with_leg) > parse_width(&svg_no_leg) + 200.0,
            "wide legend must expand viewBox width"
        );

        // Invalid XML control char in scene.legend is rejected.
        let mut bad = scene;
        bad.legend.push("bad\0legend".into());
        assert!(render_svg(&bad, &SvgOptions::default()).is_err());
    }

    #[test]
    fn part_tooltip_includes_explicit_um_units_when_sizes_in_um_legend_present() {
        let mut scene = sample_inverter_scene();
        scene.parts[0].size_text = "4/0.5".into();
        scene.parts[1].size_text = "2/0.5 ×4".into();
        // Whitespace-padded legend entry still matches canonical `W/L in µm`.
        scene.legend.push(" W/L in µm ".into());

        // Add a resistor whose explicit `L=10µ` must not get a duplicate `µm`.
        scene
            .symbols
            .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                id: device_symbol_id(DeviceKind::Resistor).into(),
                symbol: MessageField::some(device_symbol(DeviceKind::Resistor)),
                ..Default::default()
            });
        scene.parts.push(ScenePart {
            name: "R1".into(),
            kind: "resistor".into(),
            symbol_id: device_symbol_id(DeviceKind::Resistor).into(),
            at: MessageField::some(GridPoint::new(24, 6).to_proto()),
            device_class: "poly_high".into(),
            size_text: "L=10µ".into(),
            ..Default::default()
        });

        let svg = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(
            svg.contains("<title>MP (pmos, core, 4/0.5 µm) — Pull-up PMOS</title>"),
            "PMOS tooltip should include explicit µm:\n{svg}"
        );
        assert!(
            svg.contains("<title>MN (nmos, core, 2/0.5 µm ×4) — Pull-down NMOS</title>"),
            "NMOS tooltip should include explicit µm:\n{svg}"
        );
        assert!(
            svg.contains("<title>R1 (resistor, poly_high, L=10µ)</title>"),
            "resistor tooltip must stay unchanged:\n{svg}"
        );

        // Unspaced multiplier `2/0.5×4` and combined `f=` + `×` suffixes both
        // place `µm` immediately after `W/L`.
        scene.parts[1].size_text = "2/0.5×4".into();
        let svg_tight = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(
            svg_tight.contains("<title>MN (nmos, core, 2/0.5 µm ×4) — Pull-down NMOS</title>"),
            "unspaced multiplier should still insert µm before ×4:\n{svg_tight}"
        );
        scene.parts[1].size_text = "2.001/0.5 f=2 ×4".into();
        let svg_both = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(
            svg_both
                .contains("<title>MN (nmos, core, 2.001/0.5 µm f=2 ×4) — Pull-down NMOS</title>"),
            "combined f= and × suffixes must place µm right after W/L:\n{svg_both}"
        );

        // Without `W/L in µm` in legend, bare size text stays verbatim.
        scene.legend.clear();
        scene.parts[1].size_text = "2/0.5 ×4".into();
        let svg_no_um = render_svg(&scene, &SvgOptions::default()).expect("renders");
        assert!(svg_no_um.contains("<title>MP (pmos, core, 4/0.5) — Pull-up PMOS</title>"));
    }

    #[test]
    fn instance_top_text_shifts_left_for_wired_supply_pin() {
        let sym = schematic_geometry::drawn(
            GridPoint::new(-3, -2),
            GridPoint::new(3, 2),
            &[
                schematic_geometry::SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
                schematic_geometry::SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
                schematic_geometry::SymbolPinSpec::new("vdd", GridPoint::new(0, -2), "up"),
            ],
            r#"<polygon points="-2,-2 -2,2 2,0" class="outline"/>"#,
            None,
        )
        .expect("sym");
        let mut scene = Scene::default();
        scene
            .symbols
            .push(scene_rust_proto::ledare::schematic::NamedSymbol {
                id: "block:inv".into(),
                symbol: MessageField::some(sym),
                ..Default::default()
            });
        scene.parts.push(ScenePart {
            name: "X1".into(),
            kind: "instance".into(),
            symbol_id: "block:inv".into(),
            at: MessageField::some(GridPoint::new(10, 9).to_proto()),
            r#box: MessageField::some(GridBox::new(7, 7, 13, 11).to_proto()),
            text_room: MessageField::some(GridBox::new(7, 5, 13, 7).to_proto()),
            pins: vec![ResolvedPin {
                name: "vdd".into(),
                at: MessageField::some(GridPoint::new(10, 7).to_proto()),
                direction: EnumValue::Known(symbol_proto::Direction::UP),
                net: "vdd".into(),
                ..Default::default()
            }],
            child_module: "inverter".into(),
            ..Default::default()
        });
        // Without a wire on `X1.vdd`, text stays centered (`ta-middle`).
        let svg_unwired = render_svg(&scene, &SvgOptions::default()).expect("renders unwired");
        assert!(
            svg_unwired.contains(r#"class="part-name ta-middle""#),
            "unwired top pin should center instance text:\n{svg_unwired}"
        );
        // With a vertical rail wire leaving `X1.vdd` upward, text shifts left (`ta-start`).
        scene.wires.push(SceneWire {
            net: "vdd".into(),
            points: vec![
                GridPoint::new(10, 7).to_proto(),
                GridPoint::new(10, 4).to_proto(),
                GridPoint::new(20, 4).to_proto(),
            ],
            ..Default::default()
        });
        let svg_wired = render_svg(&scene, &SvgOptions::default()).expect("renders wired");
        assert!(
            svg_wired.contains(r#"class="part-name ta-start""#),
            "wired top supply pin should shift instance text left:\n{svg_wired}"
        );
        assert!(
            svg_wired.contains(r#"class="part-module ta-start""#),
            "wired top supply pin should shift module text left:\n{svg_wired}"
        );

        // Interior upward pin at (10, 8) whose wire crosses text_room boundary
        // y=7 up to y=4 must also shift text left (`ta-start`).
        scene.parts[0].pins[0].at = MessageField::some(GridPoint::new(10, 8).to_proto());
        scene.wires[0].points = vec![
            GridPoint::new(10, 8).to_proto(),
            GridPoint::new(10, 4).to_proto(),
            GridPoint::new(20, 4).to_proto(),
        ];
        let svg_interior = render_svg(&scene, &SvgOptions::default()).expect("renders interior");
        assert!(
            svg_interior.contains(r#"class="part-name ta-start""#),
            "interior upward pin wire crossing text_room must shift instance text left:\n{svg_interior}"
        );
    }
}
