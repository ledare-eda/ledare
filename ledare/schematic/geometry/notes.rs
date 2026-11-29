// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Non-fatal style notes reported alongside a resolved `Scene`, plus shared
//! provisional text bounding-box helpers reused by the SVG renderer
//! (proposals/done/schematic_geometry.md, "Style notes").

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic::{self as scene_proto, LabelKind, StyleNoteKind};

use crate::check::{CheckedScene, ResolvedLabelKind};
use crate::coords::{Direction, FloatBox, GridBox, GridPoint, TextAnchor, Turn};
use crate::input::{DeviceKind, PartKind, PortRole, SourceSpan, WireStep};
use crate::symbols::passive_text_artwork_extent;
use crate::wire::Segment;

/// Fixed character width in grid steps used by `TEXT_OVERFLOW` and provisional
/// text bounds so no check depends on a font. At `0.27` steps per character
/// with [`PART_TEXT_PAD_GRID`] (`0.28`), a 3-step implicit-bulk MOSFET text
/// room holds up to 10 characters per line and a 4-step device text room holds
/// up to 13.
pub const CHAR_WIDTH_GRID: f64 = 0.27;

/// Provisional height of one line of schematic text in grid steps.
pub const TEXT_LINE_HEIGHT_GRID: f64 = 0.55;

/// Vertical step between stacked part annotation lines in grid steps.
pub const PART_LINE_STEP_GRID: f64 = 0.58;

/// Tighter vertical step used when part annotations share a side text room with
/// an attached bulk supply/ground elbow.
const PART_LINE_STEP_COMPACT_GRID: f64 = 0.56;

/// Horizontal padding (in grid steps) between a symbol's box edge and its
/// provisional part text block.
const PART_TEXT_PAD_GRID: f64 = 0.28;

/// Uniform clearance (in grid steps) between a 2-terminal passive or ideal
/// source symbol's artwork extent and its default part text block.
const PASSIVE_TEXT_CLEARANCE_GRID: f64 = 0.35;

/// Minimum clearance (in grid steps) between a 2-terminal passive or ideal
/// source symbol's artwork extent and the inner edge of its effective text
/// room when shifting text toward the symbol.
const PASSIVE_TEXT_MIN_CLEARANCE_GRID: f64 = 0.20;

/// Horizontal offset (in grid steps) separating a left/right net label's text
/// anchor from its attachment point.
const LABEL_TEXT_PAD_H_GRID: f64 = 0.28;

/// Vertical offset (in grid steps) separating an upward net label's text
/// centerline from its attachment point.
const LABEL_TEXT_OFFSET_UP_GRID: f64 = 0.44;

/// Vertical offset (in grid steps) separating a downward net label's text
/// centerline from its attachment point.
const LABEL_TEXT_OFFSET_DOWN_GRID: f64 = 0.46;

/// Horizontal elbow reach (in grid steps) for sideways supply and ground
/// labels before turning upright.
const LABEL_ELBOW_DX_GRID: f64 = 0.7;

/// Maximum clear orthogonal route length (in grid steps) at which a signal pin
/// connected only by label to another piece of its net triggers a
/// `SIGNAL_LABEL` note.
pub const SHORT_SIGNAL_LABEL_DISTANCE: i32 = 12;

/// Radius (in grid steps) of the upward semicircular crossing bridge drawn by
/// `schematic_svg` when a horizontal wire crosses an unconnected vertical wire
/// (`0.24` grid steps = `4.8 px` at `GRID_PITCH = 20`). Shared with
/// `TEXT_OVER_WIRE` so labels or part text clipped by a crossing bridge are
/// flagged consistently with the rendered drawing.
pub const WIRE_BRIDGE_RADIUS_GRID: f64 = 0.24;

/// Upper bound on candidate track-slice removals evaluated per wire in
/// `REDUNDANT_TRACK` checks so pathological wires remain fast.
const MAX_REDUNDANT_CANDIDATES: usize = 256;

/// Resolved placement and provisional bounding box for one line of part text.
///
/// Shared between `TEXT_OVER_WIRE` / `TEXT_OVERFLOW` checks and `schematic_svg`
/// so the style checks inspect the exact positions rendered to SVG.
#[derive(Clone, Debug, PartialEq)]
pub struct PartTextLine {
    /// Horizontal text anchor coordinate in grid units.
    pub x: f64,
    /// Vertical text centerline coordinate in grid units.
    pub y: f64,
    /// Horizontal alignment anchor (`Start`, `Middle`, or `End`).
    pub anchor: TextAnchor,
    /// Provisional bounding box in grid units covering the rendered text line.
    pub bounds: FloatBox,
}

/// Summary of a label or finite orthogonal wire segment touching a part's
/// `text_room`, used by [`layout_part_text`] so part text avoids overlapping
/// bulk supply/ground elbows, top/bottom supply bars, net labels drawn into
/// the room, or wire segments crossing the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartPinLabel {
    /// World grid coordinate of the label attachment point (or the start
    /// endpoint `a` of a wire segment when `wire_end` is `Some`).
    pub at: GridPoint,
    /// Outward direction of the pin the label attaches to, if known.
    pub pin_dir: Option<Direction>,
    /// Direction the label extends from `at` (unused for wire segments).
    pub side: Option<Direction>,
    /// Label kind (`NET`, `SUPPLY`, or `GROUND`; unused for wire segments).
    pub kind: LabelKind,
    /// Character length of the rendered label text (unused for wire segments),
    /// used to match [`layout_label`]'s exact provisional bounds.
    pub text_len: usize,
    /// `true` when a sideways `SUPPLY` or `GROUND` label draws with a
    /// horizontal elbow along `pin_dir` before turning upright (matching
    /// `SceneLabel.elbow`).
    pub elbow: bool,
    /// `true` when this label is attached directly to a pin of the part being
    /// laid out (used to restrict side-room bulk-elbow band shifting to the
    /// part's own side pins rather than neighboring parts' pins).
    pub own_pin: bool,
    /// `Some(b)` with `b != at` when this obstacle represents a finite
    /// orthogonal wire segment `at..b` intersecting `text_room`; `Some(at)`
    /// when it represents an upward semicircular crossing bridge of radius
    /// [`WIRE_BRIDGE_RADIUS_GRID`] centered at `at`; `None` for a drawn label.
    pub wire_end: Option<GridPoint>,
}

/// Returns the device class text displayed visibly beside a part.
///
/// Standard `"core"` MOSFETs omit the repetitive `"core"` line on the canvas
/// (while retaining `device_class` on `ScenePart` and in the SVG `<title>`
/// tooltip). Specialty flavors (`io`, `lvt`, `hvt`, `poly_high`, `mim`, etc.)
/// remain visible.
pub fn display_device_class<'a>(part_kind: &str, device_class: &'a str) -> &'a str {
    if matches!(part_kind, "nmos" | "pmos") && device_class == "core" {
        ""
    } else {
        device_class
    }
}

/// Returns the non-empty lines of text drawn beside a part (name, device class,
/// evaluated size, and child module name), in display order.
pub fn part_text_lines<'a>(
    name: &'a str,
    device_class: &'a str,
    size_text: &'a str,
    child_module: &'a str,
) -> Vec<&'a str> {
    [name, device_class, size_text, child_module]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

/// Returns `true` when non-degenerate orthogonal segment `a..b` intersects
/// `room` (including its boundary), used to collect wire obstacles for
/// [`layout_part_text`].
pub fn segment_intersects_box(a: GridPoint, b: GridPoint, room: GridBox) -> bool {
    if a == b || (a.x != b.x && a.y != b.y) {
        return false;
    }
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    max_x >= room.min_x && min_x <= room.max_x && max_y >= room.min_y && min_y <= room.max_y
}

/// If orthogonal segment `a..b` runs vertically along `pin_at.x` and enters a
/// top or bottom `text_room` in direction `dir` (`Up` or `Down`), returns the
/// point where the segment crosses the `text_room` boundary (handling both
/// perimeter pins and interior pins whose vertical wire crosses the boundary).
pub fn vertical_wire_room_entry(
    a: GridPoint,
    b: GridPoint,
    pin_at: GridPoint,
    dir: Direction,
    part_box: GridBox,
    text_room: GridBox,
) -> Option<GridPoint> {
    if a.x != pin_at.x || b.x != pin_at.x {
        return None;
    }
    if pin_at.x < text_room.min_x || pin_at.x > text_room.max_x {
        return None;
    }
    let is_right = text_room.min_x >= part_box.max_x;
    let is_left = text_room.max_x <= part_box.min_x;
    let is_above = !is_right && !is_left && text_room.max_y <= part_box.min_y;
    let is_below = !is_right && !is_left && text_room.min_y >= part_box.max_y;
    let lo = a.y.min(b.y);
    let hi = a.y.max(b.y);
    match dir {
        Direction::Up
            if is_above
                && lo < text_room.max_y
                && hi >= pin_at.y
                && pin_at.y >= text_room.max_y =>
        {
            Some(GridPoint::new(pin_at.x, text_room.max_y))
        }
        Direction::Down
            if is_below
                && hi > text_room.min_y
                && lo <= pin_at.y
                && pin_at.y <= text_room.min_y =>
        {
            Some(GridPoint::new(pin_at.x, text_room.min_y))
        }
        _ => None,
    }
}

/// Resolves the canonical outward direction of a label consistently across
/// obstacle collection, part-text layout, and SVG rendering.
///
/// Supply labels always draw upward, ground labels always draw downward, and
/// net labels use their explicit `side`, then their attached `pin_dir`,
/// defaulting to [`Direction::Right`] when neither is specified.
pub const fn effective_label_side(
    kind: LabelKind,
    side: Option<Direction>,
    pin_dir: Option<Direction>,
) -> Direction {
    match kind {
        LabelKind::SUPPLY => Direction::Up,
        LabelKind::GROUND => Direction::Down,
        LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => match side {
            Some(d) => d,
            None => match pin_dir {
                Some(d) => d,
                None => Direction::Right,
            },
        },
    }
}

/// Computes the effective floating-point text room for `symbol_id`.
///
/// The three outer edges always match `text_room`. For narrow built-in
/// 2-terminal passive symbols whose default `0.35`-step artwork clearance sits
/// inside the integer box boundary (`device:resistor_2t`,
/// `device:ideal_resistor`, `device:diode`, `device:inductor`), the box-facing
/// edge extends inward to `center ± (ext + 0.20)` so text stays inside the
/// effective room while remaining at least `0.20` grid steps clear of the
/// symbol artwork. For wider symbols (`device:capacitor`, `device:vsource`,
/// `device:isource`) and all non-passive symbols, the box-facing edge stays at
/// `text_room`'s integer boundary.
pub fn part_text_room_for_symbol(
    symbol_id: &str,
    part_box: GridBox,
    text_room: GridBox,
) -> FloatBox {
    let mut eff = FloatBox::new(
        f64::from(text_room.min_x),
        f64::from(text_room.min_y),
        f64::from(text_room.max_x),
        f64::from(text_room.max_y),
    );
    let Some(ext) = passive_text_artwork_extent(symbol_id) else {
        return eff;
    };
    let inner_dist = if ext + PASSIVE_TEXT_CLEARANCE_GRID >= 1.0 {
        1.0
    } else {
        ext + PASSIVE_TEXT_MIN_CLEARANCE_GRID
    };
    let is_right = text_room.min_x >= part_box.max_x;
    let is_left = text_room.max_x <= part_box.min_x;
    let is_above = !is_right && !is_left && text_room.max_y <= part_box.min_y;
    let is_below = !is_right && !is_left && text_room.min_y >= part_box.max_y;

    if is_right && text_room.min_x == part_box.max_x && part_box.width() == 2 {
        let center_x = (f64::from(part_box.min_x) + f64::from(part_box.max_x)) * 0.5;
        eff.min_x = center_x + inner_dist;
    } else if is_left && text_room.max_x == part_box.min_x && part_box.width() == 2 {
        let center_x = (f64::from(part_box.min_x) + f64::from(part_box.max_x)) * 0.5;
        eff.max_x = center_x - inner_dist;
    } else if is_above && text_room.max_y == part_box.min_y && part_box.height() == 2 {
        let center_y = (f64::from(part_box.min_y) + f64::from(part_box.max_y)) * 0.5;
        eff.max_y = center_y - inner_dist;
    } else if is_below && text_room.min_y == part_box.max_y && part_box.height() == 2 {
        let center_y = (f64::from(part_box.min_y) + f64::from(part_box.max_y)) * 0.5;
        eff.min_y = center_y + inner_dist;
    }
    eff
}

/// Computes the canonical upright placement and provisional bounding boxes for
/// each non-empty line of part text inside `text_room`, avoiding labels and
/// vertical wires attached to the part's own pins (such as a MOSFET bulk
/// `vdd`/`vss` elbow or an instance's top `vdd` supply bar or rail wire).
///
/// Convenience wrapper around [`layout_part_text_for_symbol`] with no
/// symbol-specific artwork offset.
pub fn layout_part_text(
    part_box: GridBox,
    text_room: GridBox,
    lines: &[&str],
    attached_labels: &[PartPinLabel],
) -> Vec<PartTextLine> {
    layout_part_text_for_symbol("", part_box, text_room, lines, attached_labels)
}

/// Computes the canonical upright placement and provisional bounding boxes for
/// each non-empty line of part text for `symbol_id` inside its effective text
/// room ([`part_text_room_for_symbol`]), avoiding labels, wires, and crossing
/// bridges touching the room.
///
/// Both `TEXT_OVER_WIRE` / `TEXT_OVERFLOW` and the SVG renderer call this exact
/// function so style checks cover the drawing the user sees.
pub fn layout_part_text_for_symbol(
    symbol_id: &str,
    part_box: GridBox,
    text_room: GridBox,
    lines: &[&str],
    attached_labels: &[PartPinLabel],
) -> Vec<PartTextLine> {
    let non_empty: Vec<&str> = lines.iter().copied().filter(|s| !s.is_empty()).collect();
    if non_empty.is_empty() {
        return Vec::new();
    }

    let is_right = text_room.min_x >= part_box.max_x;
    let is_left = text_room.max_x <= part_box.min_x;
    let is_above = !is_right && !is_left && text_room.max_y <= part_box.min_y;
    let is_below = !is_right && !is_left && text_room.min_y >= part_box.max_y;

    let passive_ext = passive_text_artwork_extent(symbol_id);
    let eff_room = part_text_room_for_symbol(symbol_id, part_box, text_room);

    let n = non_empty.len() as f64;
    let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;

    let (x, anchor, first_y, line_step) = if is_right || is_left {
        let (x, anchor) = if is_right {
            let x = if let Some(ext) = passive_ext
                && text_room.min_x == part_box.max_x
                && part_box.width() == 2
            {
                let center_x = (f64::from(part_box.min_x) + f64::from(part_box.max_x)) * 0.5;
                center_x + ext + PASSIVE_TEXT_CLEARANCE_GRID
            } else {
                f64::from(text_room.min_x) + PART_TEXT_PAD_GRID
            };
            (x, TextAnchor::Start)
        } else {
            let x = if let Some(ext) = passive_ext
                && text_room.max_x == part_box.min_x
                && part_box.width() == 2
            {
                let center_x = (f64::from(part_box.min_x) + f64::from(part_box.max_x)) * 0.5;
                center_x - ext - PASSIVE_TEXT_CLEARANCE_GRID
            } else {
                f64::from(text_room.max_x) - PART_TEXT_PAD_GRID
            };
            (x, TextAnchor::End)
        };

        // Check whether a label attached to this part enters this text_room
        // (e.g., a bulk `vss` or `vdd` elbow on a MOSFET's bulk side).
        let boundary_x = if is_right {
            text_room.min_x
        } else {
            text_room.max_x
        };
        let expected_pin_dir = if is_right {
            Direction::Right
        } else {
            Direction::Left
        };
        let mut has_upper_obstacle = false;
        let mut has_lower_obstacle = false;
        let mut obstacle_y: Option<f64> = None;
        let mut side_label_boxes: Vec<FloatBox> = Vec::new();
        let mut side_wire_segments: Vec<(GridPoint, GridPoint)> = Vec::new();
        let mut side_bridge_points: Vec<GridPoint> = Vec::new();

        for lbl in attached_labels {
            if let Some(end) = lbl.wire_end {
                if end == lbl.at {
                    side_bridge_points.push(lbl.at);
                } else if eff_room.intersects_segment(lbl.at, end) {
                    side_wire_segments.push((lbl.at, end));
                }
                continue;
            }
            if lbl.own_pin
                && lbl.at.x == boundary_x
                && lbl.pin_dir == Some(expected_pin_dir)
                && lbl.at.y >= text_room.min_y
                && lbl.at.y <= text_room.max_y
            {
                let ay = f64::from(lbl.at.y);
                match lbl.kind {
                    LabelKind::SUPPLY => {
                        has_upper_obstacle = true;
                        obstacle_y = Some(ay);
                    }
                    LabelKind::GROUND => {
                        has_lower_obstacle = true;
                        obstacle_y = Some(ay);
                    }
                    LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => {
                        has_lower_obstacle = true;
                        obstacle_y = Some(ay - 0.2);
                    }
                }
                continue;
            }
            let dir = effective_label_side(lbl.kind, lbl.side, lbl.pin_dir);
            let lb =
                layout_label_for_len(lbl.at, lbl.text_len, lbl.kind, dir, lbl.pin_dir, lbl.elbow)
                    .bounds;
            let ov_x = lb.max_x.min(eff_room.max_x) - lb.min_x.max(eff_room.min_x);
            let ov_y = lb.max_y.min(eff_room.max_y) - lb.min_y.max(eff_room.min_y);
            if ov_x > 1e-9 && ov_y > 1e-9 {
                side_label_boxes.push(lb);
            }
        }

        let (band_min_y, band_max_y, line_step) =
            match (has_upper_obstacle, has_lower_obstacle, obstacle_y) {
                (false, true, Some(oy)) => (
                    f64::from(text_room.min_y) + 0.05,
                    oy - 0.35,
                    PART_LINE_STEP_COMPACT_GRID,
                ),
                (true, false, Some(oy)) => (
                    oy + 0.35,
                    f64::from(text_room.max_y) - 0.05,
                    PART_LINE_STEP_COMPACT_GRID,
                ),
                _ => (
                    f64::from(text_room.min_y),
                    f64::from(text_room.max_y),
                    PART_LINE_STEP_GRID,
                ),
            };

        let default_cy = (band_min_y + band_max_y) * 0.5;
        let line_widths: Vec<f64> = non_empty
            .iter()
            .map(|line| (line.chars().count() as f64) * CHAR_WIDTH_GRID)
            .collect();
        let line_x_span = |cx: f64, w: f64| -> (f64, f64) {
            match anchor {
                TextAnchor::Start => (cx, cx + w),
                TextAnchor::End => (cx - w, cx),
                TextAnchor::Middle => (cx - w * 0.5, cx + w * 0.5),
            }
        };

        let default_hits_label = !side_label_boxes.is_empty()
            && line_widths.iter().enumerate().any(|(i, &w)| {
                let (min_x, max_x) = line_x_span(x, w);
                let y = default_cy + ((i as f64) - (n - 1.0) * 0.5) * line_step;
                let min_y = y - half_h;
                let max_y = y + half_h;
                side_label_boxes.iter().any(|ob| {
                    let ox = max_x.min(ob.max_x) - min_x.max(ob.min_x);
                    let oy = max_y.min(ob.max_y) - min_y.max(ob.min_y);
                    ox > 1e-9 && oy > 1e-9
                })
            });
        let default_hits_wire_or_bridge = passive_ext.is_some()
            && (!side_wire_segments.is_empty() || !side_bridge_points.is_empty())
            && line_widths.iter().enumerate().any(|(i, &w)| {
                let (min_x, max_x) = line_x_span(x, w);
                let y = default_cy + ((i as f64) - (n - 1.0) * 0.5) * line_step;
                let lb = FloatBox::new(min_x, y - half_h, max_x, y + half_h);
                side_wire_segments
                    .iter()
                    .any(|&(a, b)| lb.intersects_segment(a, b))
                    || side_bridge_points
                        .iter()
                        .any(|&bp| box_intersects_bridge_arc(lb, bp, WIRE_BRIDGE_RADIUS_GRID))
            });

        let (final_x, final_cy) = if !default_hits_label && !default_hits_wire_or_bridge {
            (x, default_cy)
        } else {
            let total_h = (n - 1.0) * line_step + TEXT_LINE_HEIGHT_GRID;
            let max_line_w = line_widths.iter().copied().fold(0.0_f64, f64::max);
            let cy_lo = band_min_y + total_h * 0.5;
            let cy_hi = band_max_y - total_h * 0.5;

            let score_side = |cx: f64,
                              cy: f64,
                              shifted: usize|
             -> (usize, usize, usize, usize, usize, i64, i64) {
                let mut overflows = 0usize;
                let line_boxes: Vec<FloatBox> = line_widths
                    .iter()
                    .enumerate()
                    .map(|(i, &w)| {
                        let (min_x, max_x) = line_x_span(cx, w);
                        let y = cy + ((i as f64) - (n - 1.0) * 0.5) * line_step;
                        let b = FloatBox::new(min_x, y - half_h, max_x, y + half_h);
                        if b.min_x < eff_room.min_x - 1e-9
                            || b.max_x > eff_room.max_x + 1e-9
                            || b.min_y < band_min_y - 1e-9
                            || b.max_y > band_max_y + 1e-9
                        {
                            overflows = 1;
                        }
                        b
                    })
                    .collect();

                let mut wire_crossings = 0usize;
                let mut wire_near_hits = 0usize;
                let mut overlap = 0.0_f64;
                for &(a, b) in &side_wire_segments {
                    if line_boxes.iter().any(|lb| lb.intersects_segment(a, b)) {
                        wire_crossings += 1;
                    }
                    let mut hit_near = false;
                    for lb in &line_boxes {
                        let pad = FloatBox::new(
                            lb.min_x - 0.10,
                            lb.min_y - 0.10,
                            lb.max_x + 0.10,
                            lb.max_y + 0.10,
                        );
                        if pad.intersects_segment(a, b) {
                            hit_near = true;
                            if a.x == b.x {
                                let ox = f64::from(a.x);
                                overlap +=
                                    (lb.max_x.min(ox + 0.10) - lb.min_x.max(ox - 0.10)).max(0.0);
                            } else {
                                let oy = f64::from(a.y);
                                overlap +=
                                    (lb.max_y.min(oy + 0.10) - lb.min_y.max(oy - 0.10)).max(0.0);
                            }
                        }
                    }
                    if hit_near {
                        wire_near_hits += 1;
                    }
                }

                let near_bridge_r = WIRE_BRIDGE_RADIUS_GRID + 0.10;
                for &bp in &side_bridge_points {
                    if line_boxes
                        .iter()
                        .any(|lb| box_intersects_bridge_arc(*lb, bp, WIRE_BRIDGE_RADIUS_GRID))
                    {
                        wire_crossings += 1;
                    }
                    let mut hit_near = false;
                    let bx = f64::from(bp.x);
                    let by = f64::from(bp.y);
                    for lb in &line_boxes {
                        if box_intersects_bridge_arc(*lb, bp, near_bridge_r) {
                            hit_near = true;
                            let top_y = lb.max_y.min(by);
                            let nx = bx.clamp(lb.min_x, lb.max_x);
                            let ny = by.clamp(lb.min_y, top_y);
                            let dist = ((nx - bx).powi(2) + (ny - by).powi(2)).sqrt();
                            overlap += (near_bridge_r - dist).max(0.0);
                        }
                    }
                    if hit_near {
                        wire_near_hits += 1;
                    }
                }

                let mut label_hits = 0usize;
                for &ob in &side_label_boxes {
                    let mut hit_lbl = false;
                    for lb in &line_boxes {
                        let ov_x = lb.max_x.min(ob.max_x) - lb.min_x.max(ob.min_x);
                        let ov_y = lb.max_y.min(ob.max_y) - lb.min_y.max(ob.min_y);
                        if ov_x > 1e-9 && ov_y > 1e-9 {
                            hit_lbl = true;
                            overlap += ov_x * ov_y;
                        }
                    }
                    if hit_lbl {
                        label_hits += 1;
                    }
                }

                let dist = ((cx - x).abs() + (cy - default_cy).abs()) * 1000.0;
                (
                    overflows,
                    wire_crossings,
                    label_hits,
                    shifted,
                    wire_near_hits,
                    (overlap * 1000.0).round() as i64,
                    dist.round() as i64,
                )
            };

            let mut cand_xs: Vec<f64> = vec![x];
            let mut push_cx = |cx: f64| {
                let fits = if is_right {
                    cx >= eff_room.min_x - 1e-9 && cx + max_line_w <= eff_room.max_x + 1e-9
                } else {
                    cx <= eff_room.max_x + 1e-9 && cx - max_line_w >= eff_room.min_x - 1e-9
                };
                if fits && !cand_xs.iter().any(|&prev| (prev - cx).abs() <= 1e-9) {
                    cand_xs.push(cx);
                }
            };

            // Collect all sorted horizontal obstacle breakpoints clamped to
            // `[eff_room.min_x, eff_room.max_x]` so any feasible gap `(lo, hi)`
            // wider than a line width `w` yields exact gap-centered, padded,
            // and flush horizontal anchor candidates.
            let mut x_breaks: Vec<f64> = vec![eff_room.min_x, eff_room.max_x];
            let clamp_x = |v: f64| v.clamp(eff_room.min_x, eff_room.max_x);
            for &ob in &side_label_boxes {
                x_breaks.push(clamp_x(ob.min_x));
                x_breaks.push(clamp_x(ob.max_x));
            }
            for &(a, b) in &side_wire_segments {
                x_breaks.push(clamp_x(f64::from(a.x.min(b.x))));
                x_breaks.push(clamp_x(f64::from(a.x.max(b.x))));
            }
            for &bp in &side_bridge_points {
                let bx = f64::from(bp.x);
                x_breaks.push(clamp_x(bx - WIRE_BRIDGE_RADIUS_GRID));
                x_breaks.push(clamp_x(bx + WIRE_BRIDGE_RADIUS_GRID));
            }
            x_breaks.sort_by(f64::total_cmp);
            x_breaks.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);

            let mut unique_widths: Vec<f64> = Vec::with_capacity(line_widths.len());
            for &w in &line_widths {
                if !unique_widths.iter().any(|&prev| (prev - w).abs() <= 1e-9) {
                    unique_widths.push(w);
                }
            }

            if is_right {
                push_cx(eff_room.min_x);
                for i in 0..x_breaks.len() {
                    let lo = x_breaks[i];
                    for &hi in &x_breaks[(i + 1)..] {
                        let gap = hi - lo;
                        for &w in &unique_widths {
                            if gap > w + 1e-9 {
                                push_cx((lo + hi - w) * 0.5);
                                push_cx(hi - w);
                                let pad15 = (lo + 0.15).min(hi - w);
                                if pad15 > lo + 1e-9 {
                                    push_cx(pad15);
                                }
                                let pad10 = (lo + 0.10).min(hi - w);
                                if pad10 > lo + 1e-9 {
                                    push_cx(pad10);
                                }
                                if hi - w - 0.15 > lo + 1e-9 {
                                    push_cx(hi - w - 0.15);
                                }
                                if hi - w - 0.10 > lo + 1e-9 {
                                    push_cx(hi - w - 0.10);
                                }
                            }
                        }
                    }
                }
                for &ob in &side_label_boxes {
                    push_cx(ob.max_x + 0.10);
                    push_cx((ob.min_x - 0.10 - max_line_w).max(eff_room.min_x));
                }
                for &(a, b) in &side_wire_segments {
                    let seg_min_x = f64::from(a.x.min(b.x));
                    let seg_max_x = f64::from(a.x.max(b.x));
                    push_cx(seg_max_x + 0.15);
                    push_cx(seg_max_x + 0.10);
                    push_cx((seg_min_x - 0.15 - max_line_w).max(eff_room.min_x));
                }
                for &bp in &side_bridge_points {
                    let bx = f64::from(bp.x);
                    push_cx(bx + WIRE_BRIDGE_RADIUS_GRID + 0.15);
                    push_cx(bx + WIRE_BRIDGE_RADIUS_GRID + 0.10);
                    push_cx((bx - WIRE_BRIDGE_RADIUS_GRID - 0.15 - max_line_w).max(eff_room.min_x));
                }
            } else {
                push_cx(eff_room.max_x);
                for i in 0..x_breaks.len() {
                    let lo = x_breaks[i];
                    for &hi in &x_breaks[(i + 1)..] {
                        let gap = hi - lo;
                        for &w in &unique_widths {
                            if gap > w + 1e-9 {
                                push_cx((lo + hi + w) * 0.5);
                                push_cx(lo + w);
                                let pad15 = (hi - 0.15).max(lo + w);
                                if pad15 < hi - 1e-9 {
                                    push_cx(pad15);
                                }
                                let pad10 = (hi - 0.10).max(lo + w);
                                if pad10 < hi - 1e-9 {
                                    push_cx(pad10);
                                }
                                if lo + w + 0.15 < hi - 1e-9 {
                                    push_cx(lo + w + 0.15);
                                }
                                if lo + w + 0.10 < hi - 1e-9 {
                                    push_cx(lo + w + 0.10);
                                }
                            }
                        }
                    }
                }
                for &ob in &side_label_boxes {
                    push_cx(ob.min_x - 0.10);
                    push_cx((ob.max_x + 0.10 + max_line_w).min(eff_room.max_x));
                }
                for &(a, b) in &side_wire_segments {
                    let seg_min_x = f64::from(a.x.min(b.x));
                    let seg_max_x = f64::from(a.x.max(b.x));
                    push_cx(seg_min_x - 0.15);
                    push_cx(seg_min_x - 0.10);
                    push_cx((seg_max_x + 0.15 + max_line_w).min(eff_room.max_x));
                }
                for &bp in &side_bridge_points {
                    let bx = f64::from(bp.x);
                    push_cx(bx - WIRE_BRIDGE_RADIUS_GRID - 0.15);
                    push_cx(bx - WIRE_BRIDGE_RADIUS_GRID - 0.10);
                    push_cx((bx + WIRE_BRIDGE_RADIUS_GRID + 0.15 + max_line_w).min(eff_room.max_x));
                }
            }

            let mut best_score = score_side(x, default_cy, 0);
            let mut best_pos = (x, default_cy);

            for cx in cand_xs {
                let mut cand_cys: Vec<f64> = vec![default_cy];
                let mut hard_forbidden: Vec<(f64, f64)> = Vec::new();
                let mut padded_forbidden: Vec<(f64, f64)> = Vec::new();

                for &ob in &side_label_boxes {
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, w);
                        if lx_max.min(ob.max_x) - lx_min.max(ob.min_x) <= 1e-9 {
                            continue;
                        }
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * line_step;
                        cand_cys.push((ob.min_y - 0.25) - half_h - y_offset);
                        cand_cys.push((ob.max_y + 0.25) + half_h - y_offset);
                        let interval = (ob.min_y - half_h - y_offset, ob.max_y + half_h - y_offset);
                        hard_forbidden.push(interval);
                        padded_forbidden.push(interval);
                    }
                }

                for &(a, b) in &side_wire_segments {
                    let seg_min_x = f64::from(a.x.min(b.x));
                    let seg_max_x = f64::from(a.x.max(b.x));
                    let seg_min_y = f64::from(a.y.min(b.y));
                    let seg_max_y = f64::from(a.y.max(b.y));
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, w);
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * line_step;
                        if lx_max >= seg_min_x - 1e-9 && lx_min <= seg_max_x + 1e-9 {
                            hard_forbidden.push((
                                seg_min_y - half_h - y_offset,
                                seg_max_y + half_h - y_offset,
                            ));
                        }
                        if lx_max >= seg_min_x - 0.10 - 1e-9 && lx_min <= seg_max_x + 0.10 + 1e-9 {
                            padded_forbidden.push((
                                seg_min_y - half_h - 0.10 - y_offset,
                                seg_max_y + half_h + 0.10 - y_offset,
                            ));
                        }
                    }
                }

                let near_bridge_r = WIRE_BRIDGE_RADIUS_GRID + 0.10;
                for &bp in &side_bridge_points {
                    let bx = f64::from(bp.x);
                    let by = f64::from(bp.y);
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, w);
                        let dx = (bx - bx.clamp(lx_min, lx_max)).abs();
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * line_step;
                        if dx <= WIRE_BRIDGE_RADIUS_GRID {
                            let dy_max = (WIRE_BRIDGE_RADIUS_GRID * WIRE_BRIDGE_RADIUS_GRID
                                - dx * dx)
                                .max(0.0)
                                .sqrt();
                            hard_forbidden
                                .push((by - dy_max - half_h - y_offset, by + half_h - y_offset));
                        }
                        if dx <= near_bridge_r {
                            let dy_max = (near_bridge_r * near_bridge_r - dx * dx).max(0.0).sqrt();
                            padded_forbidden
                                .push((by - dy_max - half_h - y_offset, by + half_h - y_offset));
                        }
                    }
                }

                let push_gap_centers = |mut intervals: Vec<(f64, f64)>, out: &mut Vec<f64>| {
                    if cy_lo > cy_hi + 1e-9 {
                        return;
                    }
                    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut cursor = cy_lo;
                    for (lo, hi) in intervals {
                        if lo > cursor + 1e-9 {
                            let gap_hi = lo.min(cy_hi);
                            if gap_hi >= cursor - 1e-9 {
                                out.push((cursor + gap_hi) * 0.5);
                            }
                        }
                        if hi > cursor {
                            cursor = hi;
                        }
                        if cursor > cy_hi + 1e-9 {
                            break;
                        }
                    }
                    if cursor <= cy_hi + 1e-9 {
                        out.push((cursor + cy_hi) * 0.5);
                    }
                };

                let mut cell_stops: Vec<f64> = Vec::new();
                if cy_lo <= cy_hi + 1e-9 {
                    cell_stops.push(cy_lo);
                    cell_stops.push(cy_hi);
                    for &(lo, hi) in hard_forbidden.iter().chain(&padded_forbidden) {
                        cell_stops.push(lo.clamp(cy_lo, cy_hi));
                        cell_stops.push(hi.clamp(cy_lo, cy_hi));
                    }
                    cell_stops.sort_by(f64::total_cmp);
                }

                push_gap_centers(padded_forbidden, &mut cand_cys);
                push_gap_centers(hard_forbidden, &mut cand_cys);
                if cy_lo <= cy_hi + 1e-9 {
                    cand_cys.push(cy_lo);
                    cand_cys.push(cy_hi);
                    for pair in cell_stops.windows(2) {
                        if pair[1] - pair[0] > 1e-9 {
                            cand_cys.push((pair[0] + pair[1]) * 0.5);
                        }
                    }
                }

                for cand_cy in cand_cys {
                    if cand_cy >= cy_lo - 1e-9 && cand_cy <= cy_hi + 1e-9 {
                        let shifted = usize::from(
                            (cx - x).abs() > 1e-9 || (cand_cy - default_cy).abs() > 1e-9,
                        );
                        let sc = score_side(cx, cand_cy, shifted);
                        if sc < best_score {
                            best_score = sc;
                            best_pos = (cx, cand_cy);
                        }
                    }
                }
            }

            best_pos
        };

        let first_y = final_cy - (n - 1.0) * line_step * 0.5;
        (final_x, anchor, first_y, line_step)
    } else {
        // Text room above or below the symbol (instances, or 90°/270° rotated
        // devices).
        let room_cx = (f64::from(text_room.min_x) + f64::from(text_room.max_x)) * 0.5;

        // Collect finite orthogonal wire segments, upward crossing bridges
        // intersecting `text_room`, and scene labels whose resolved
        // `layout_label_for_len` bounds overlap `eff_room` (including side-pin
        // supply/ground elbows and nearby wire-point labels). Every candidate
        // placement (unshifted or vertically shifted) is then scored against
        // these exact 2D shapes.
        let mut wire_segments: Vec<(GridPoint, GridPoint)> = Vec::new();
        let mut bridge_points: Vec<GridPoint> = Vec::new();
        let mut label_boxes: Vec<FloatBox> = Vec::new();
        for lbl in attached_labels {
            if let Some(end) = lbl.wire_end {
                if end == lbl.at {
                    bridge_points.push(lbl.at);
                } else if eff_room.intersects_segment(lbl.at, end) {
                    wire_segments.push((lbl.at, end));
                }
                continue;
            }
            let dir = effective_label_side(lbl.kind, lbl.side, lbl.pin_dir);
            let lb =
                layout_label_for_len(lbl.at, lbl.text_len, lbl.kind, dir, lbl.pin_dir, lbl.elbow)
                    .bounds;
            let ov_x = lb.max_x.min(eff_room.max_x) - lb.min_x.max(eff_room.min_x);
            let ov_y = lb.max_y.min(eff_room.max_y) - lb.min_y.max(eff_room.min_y);
            if ov_x > 1e-9 && ov_y > 1e-9 {
                label_boxes.push(lb);
            }
        }

        let line_widths: Vec<f64> = non_empty
            .iter()
            .map(|line| (line.chars().count() as f64) * CHAR_WIDTH_GRID)
            .collect();
        let max_line_w = line_widths.iter().copied().fold(0.0_f64, f64::max);
        let room_min = eff_room.min_x;
        let room_max = eff_room.max_x;
        let candidates = [
            (room_cx, TextAnchor::Middle),
            (room_min + 0.15, TextAnchor::Start),
            (room_max - 0.15, TextAnchor::End),
        ];

        let total_h = (n - 1.0) * PART_LINE_STEP_GRID + TEXT_LINE_HEIGHT_GRID;
        let room_min_y = eff_room.min_y;
        let room_max_y = eff_room.max_y;
        let default_cy = if is_above {
            let desired_bottom = if let Some(ext) = passive_ext
                && text_room.max_y == part_box.min_y
                && part_box.height() == 2
            {
                let center_y = (f64::from(part_box.min_y) + f64::from(part_box.max_y)) * 0.5;
                center_y - ext - PASSIVE_TEXT_CLEARANCE_GRID
            } else {
                room_max_y - 0.48
            };
            let desired_cy = desired_bottom - total_h * 0.5;
            let min_cy = room_min_y + total_h * 0.5 + 0.15;
            desired_cy.max(min_cy)
        } else if is_below {
            let desired_top = if let Some(ext) = passive_ext
                && text_room.min_y == part_box.max_y
                && part_box.height() == 2
            {
                let center_y = (f64::from(part_box.min_y) + f64::from(part_box.max_y)) * 0.5;
                center_y + ext + PASSIVE_TEXT_CLEARANCE_GRID
            } else {
                room_min_y + 0.48
            };
            let desired_cy = desired_top + total_h * 0.5;
            let max_cy = room_max_y - total_h * 0.5 - 0.15;
            desired_cy.min(max_cy)
        } else {
            (room_min_y + room_max_y) * 0.5
        };

        let line_x_span = |cx: f64, anc: TextAnchor, w: f64| -> (f64, f64) {
            match anc {
                TextAnchor::Start => (cx, cx + w),
                TextAnchor::Middle => (cx - w * 0.5, cx + w * 0.5),
                TextAnchor::End => (cx - w, cx),
            }
        };

        // Score any concrete `(cx, anc, cy)` placement against every line's
        // final 2D bounding box, finite wire segments (`intersects_segment`,
        // matching `TEXT_OVER_WIRE`), and resolved boundary label bounds.
        let score_placement = |cx: f64,
                               anc: TextAnchor,
                               cy: f64,
                               shifted: usize,
                               align_rank: usize|
         -> (usize, usize, usize, usize, usize, i64, usize) {
            let mut overflows = 0usize;
            let line_boxes: Vec<FloatBox> = line_widths
                .iter()
                .enumerate()
                .map(|(i, &w)| {
                    let (min_x, max_x) = line_x_span(cx, anc, w);
                    let y = cy + ((i as f64) - (n - 1.0) * 0.5) * PART_LINE_STEP_GRID;
                    let b = FloatBox::new(min_x, y - half_h, max_x, y + half_h);
                    if b.min_x < room_min - 1e-9
                        || b.max_x > room_max + 1e-9
                        || b.min_y < room_min_y - 1e-9
                        || b.max_y > room_max_y + 1e-9
                    {
                        overflows = 1;
                    }
                    b
                })
                .collect();

            let mut wire_crossings = 0usize;
            let mut wire_near_hits = 0usize;
            let mut overlap = 0.0_f64;
            for &(a, b) in &wire_segments {
                if line_boxes.iter().any(|lb| lb.intersects_segment(a, b)) {
                    wire_crossings += 1;
                }
                let mut hit_near = false;
                for lb in &line_boxes {
                    let pad = FloatBox::new(
                        lb.min_x - 0.10,
                        lb.min_y - 0.10,
                        lb.max_x + 0.10,
                        lb.max_y + 0.10,
                    );
                    if pad.intersects_segment(a, b) {
                        hit_near = true;
                        if a.x == b.x {
                            let ox = f64::from(a.x);
                            overlap += (lb.max_x.min(ox + 0.10) - lb.min_x.max(ox - 0.10)).max(0.0);
                        } else {
                            let oy = f64::from(a.y);
                            overlap += (lb.max_y.min(oy + 0.10) - lb.min_y.max(oy - 0.10)).max(0.0);
                        }
                    }
                }
                if hit_near {
                    wire_near_hits += 1;
                }
            }

            let near_bridge_r = WIRE_BRIDGE_RADIUS_GRID + 0.10;
            for &bp in &bridge_points {
                if line_boxes
                    .iter()
                    .any(|lb| box_intersects_bridge_arc(*lb, bp, WIRE_BRIDGE_RADIUS_GRID))
                {
                    wire_crossings += 1;
                }
                let mut hit_near = false;
                let bx = f64::from(bp.x);
                let by = f64::from(bp.y);
                for lb in &line_boxes {
                    if box_intersects_bridge_arc(*lb, bp, near_bridge_r) {
                        hit_near = true;
                        let top_y = lb.max_y.min(by);
                        let nx = bx.clamp(lb.min_x, lb.max_x);
                        let ny = by.clamp(lb.min_y, top_y);
                        let dist = ((nx - bx).powi(2) + (ny - by).powi(2)).sqrt();
                        overlap += (near_bridge_r - dist).max(0.0);
                    }
                }
                if hit_near {
                    wire_near_hits += 1;
                }
            }

            let mut label_hits = 0usize;
            for &ob in &label_boxes {
                let mut hit_lbl = false;
                for lb in &line_boxes {
                    let ov_x = lb.max_x.min(ob.max_x) - lb.min_x.max(ob.min_x);
                    let ov_y = lb.max_y.min(ob.max_y) - lb.min_y.max(ob.min_y);
                    if ov_x > 1e-9 && ov_y > 1e-9 {
                        hit_lbl = true;
                        overlap += ov_x;
                    }
                }
                if hit_lbl {
                    label_hits += 1;
                }
            }

            (
                overflows,
                wire_crossings,
                label_hits,
                shifted,
                wire_near_hits,
                (overlap * 1000.0).round() as i64,
                align_rank,
            )
        };

        struct Placement {
            score: (usize, usize, usize, usize, usize, i64, usize),
            x: f64,
            anchor: TextAnchor,
            cy: f64,
        }
        let mut best: Option<Placement> = None;
        let _ = max_line_w;
        for (align_rank, (cx, anc)) in candidates.into_iter().enumerate() {
            let unshifted_score = score_placement(cx, anc, default_cy, 0, align_rank);
            if best.as_ref().is_none_or(|b| unshifted_score < b.score) {
                best = Some(Placement {
                    score: unshifted_score,
                    x: cx,
                    anchor: anc,
                    cy: default_cy,
                });
            }

            // If this alignment crosses a wire or hits a boundary label at
            // `default_cy`, evaluate candidate vertical shifts:
            //   1. `shifted_cy_labels` (`±0.25` past horizontally-overlapping
            //      labels, preserving tight spacing near the symbol on ties),
            //   2. exact centers of every feasible gap in `cy`-space (computed
            //      from the complement of per-line forbidden intervals for all
            //      horizontally-overlapping labels and wires — both exact and
            //      `±0.10` wire-padded — so any usable gap between obstacles
            //      constraining different lines is found with maximal clearance).
            if unshifted_score.1 > 0 || unshifted_score.2 > 0 {
                let mut cand_cys: Vec<f64> = Vec::new();
                let cy_lo = room_min_y + total_h * 0.5;
                let cy_hi = room_max_y - total_h * 0.5;

                let mut shifted_cy_labels: Option<f64> = None;
                let mut hard_forbidden: Vec<(f64, f64)> = Vec::new();
                let mut padded_forbidden: Vec<(f64, f64)> = Vec::new();
                let mut wire_hard_forbidden: Vec<(f64, f64)> = Vec::new();
                let mut wire_padded_forbidden: Vec<(f64, f64)> = Vec::new();

                for &ob in &label_boxes {
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, anc, w);
                        if lx_max.min(ob.max_x) - lx_min.max(ob.min_x) <= 1e-9 {
                            continue;
                        }
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * PART_LINE_STEP_GRID;
                        if is_above {
                            let req_cy = (ob.min_y - 0.25) - half_h - y_offset;
                            shifted_cy_labels =
                                Some(shifted_cy_labels.map_or(req_cy, |p| p.min(req_cy)));
                        } else if is_below {
                            let req_cy = (ob.max_y + 0.25) + half_h - y_offset;
                            shifted_cy_labels =
                                Some(shifted_cy_labels.map_or(req_cy, |p| p.max(req_cy)));
                        }
                        let interval = (ob.min_y - half_h - y_offset, ob.max_y + half_h - y_offset);
                        hard_forbidden.push(interval);
                        padded_forbidden.push(interval);
                    }
                }
                if let Some(cy) = shifted_cy_labels {
                    cand_cys.push(cy);
                }

                for &(a, b) in &wire_segments {
                    let seg_min_x = f64::from(a.x.min(b.x));
                    let seg_max_x = f64::from(a.x.max(b.x));
                    let seg_min_y = f64::from(a.y.min(b.y));
                    let seg_max_y = f64::from(a.y.max(b.y));
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, anc, w);
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * PART_LINE_STEP_GRID;
                        if lx_max >= seg_min_x - 1e-9 && lx_min <= seg_max_x + 1e-9 {
                            let interval =
                                (seg_min_y - half_h - y_offset, seg_max_y + half_h - y_offset);
                            hard_forbidden.push(interval);
                            wire_hard_forbidden.push(interval);
                        }
                        if lx_max >= seg_min_x - 0.10 - 1e-9 && lx_min <= seg_max_x + 0.10 + 1e-9 {
                            let interval = (
                                seg_min_y - half_h - 0.10 - y_offset,
                                seg_max_y + half_h + 0.10 - y_offset,
                            );
                            padded_forbidden.push(interval);
                            wire_padded_forbidden.push(interval);
                        }
                    }
                }

                // Exact algebraic forbidden `cy` intervals for upward
                // semicircular crossing bridges (`r` and `r + 0.10`).
                let near_bridge_r = WIRE_BRIDGE_RADIUS_GRID + 0.10;
                for &bp in &bridge_points {
                    let bx = f64::from(bp.x);
                    let by = f64::from(bp.y);
                    for (i, &w) in line_widths.iter().enumerate() {
                        let (lx_min, lx_max) = line_x_span(cx, anc, w);
                        let dx = (bx - bx.clamp(lx_min, lx_max)).abs();
                        let y_offset = ((i as f64) - (n - 1.0) * 0.5) * PART_LINE_STEP_GRID;
                        if dx <= WIRE_BRIDGE_RADIUS_GRID {
                            let dy_max = (WIRE_BRIDGE_RADIUS_GRID * WIRE_BRIDGE_RADIUS_GRID
                                - dx * dx)
                                .max(0.0)
                                .sqrt();
                            let interval =
                                (by - dy_max - half_h - y_offset, by + half_h - y_offset);
                            hard_forbidden.push(interval);
                            wire_hard_forbidden.push(interval);
                        }
                        if dx <= near_bridge_r {
                            let dy_max = (near_bridge_r * near_bridge_r - dx * dx).max(0.0).sqrt();
                            let interval =
                                (by - dy_max - half_h - y_offset, by + half_h - y_offset);
                            padded_forbidden.push(interval);
                            wire_padded_forbidden.push(interval);
                        }
                    }
                }

                let push_gap_centers = |mut intervals: Vec<(f64, f64)>, out: &mut Vec<f64>| {
                    if cy_lo > cy_hi + 1e-9 {
                        return;
                    }
                    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut cursor = cy_lo;
                    for (lo, hi) in intervals {
                        if lo > cursor + 1e-9 {
                            let gap_hi = lo.min(cy_hi);
                            if gap_hi >= cursor - 1e-9 {
                                out.push((cursor + gap_hi) * 0.5);
                            }
                        }
                        if hi > cursor {
                            cursor = hi;
                        }
                        if cursor > cy_hi + 1e-9 {
                            break;
                        }
                    }
                    if cursor <= cy_hi + 1e-9 {
                        out.push((cursor + cy_hi) * 0.5);
                    }
                };
                // Also sample every elementary cell of the 1D forbidden-interval
                // arrangement (endpoints clamped to `[cy_lo, cy_hi]`) so even
                // partial fallbacks visit every distinct `(wire_crossings,
                // label_hits, wire_near_hits)` region in `[cy_lo, cy_hi]`.
                let mut cell_stops: Vec<f64> = Vec::new();
                if cy_lo <= cy_hi + 1e-9 {
                    cell_stops.push(cy_lo);
                    cell_stops.push(cy_hi);
                    for &(lo, hi) in hard_forbidden.iter().chain(&padded_forbidden) {
                        cell_stops.push(lo.clamp(cy_lo, cy_hi));
                        cell_stops.push(hi.clamp(cy_lo, cy_hi));
                    }
                    cell_stops.sort_by(f64::total_cmp);
                }

                push_gap_centers(padded_forbidden, &mut cand_cys);
                push_gap_centers(hard_forbidden, &mut cand_cys);
                push_gap_centers(wire_padded_forbidden, &mut cand_cys);
                push_gap_centers(wire_hard_forbidden, &mut cand_cys);
                if cy_lo <= cy_hi + 1e-9 {
                    cand_cys.push(cy_lo);
                    cand_cys.push(cy_hi);
                    for pair in cell_stops.windows(2) {
                        if pair[1] - pair[0] > 1e-9 {
                            cand_cys.push((pair[0] + pair[1]) * 0.5);
                        }
                    }
                }

                for cand_cy in cand_cys {
                    if cand_cy - total_h * 0.5 >= room_min_y - 1e-9
                        && cand_cy + total_h * 0.5 <= room_max_y + 1e-9
                    {
                        let shifted_score = score_placement(cx, anc, cand_cy, 1, align_rank);
                        if best.as_ref().is_none_or(|b| shifted_score < b.score) {
                            best = Some(Placement {
                                score: shifted_score,
                                x: cx,
                                anchor: anc,
                                cy: cand_cy,
                            });
                        }
                    }
                }
            }
        }

        let Placement { x, anchor, cy, .. } = best.unwrap_or(Placement {
            score: (0, 0, 0, 0, 0, 0, 0),
            x: room_cx,
            anchor: TextAnchor::Middle,
            cy: default_cy,
        });

        let first_y = cy - (n - 1.0) * PART_LINE_STEP_GRID * 0.5;
        (x, anchor, first_y, PART_LINE_STEP_GRID)
    };

    non_empty
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let y = first_y + (i as f64) * line_step;
            let line_w = (line.chars().count() as f64) * CHAR_WIDTH_GRID;
            let (min_x, max_x) = match anchor {
                TextAnchor::Start => (x, x + line_w),
                TextAnchor::Middle => (x - line_w * 0.5, x + line_w * 0.5),
                TextAnchor::End => (x - line_w, x),
            };
            PartTextLine {
                x,
                y,
                anchor,
                bounds: FloatBox::new(min_x, y - half_h, max_x, y + half_h),
            }
        })
        .collect()
}

/// Computes the deterministic provisional bounding box of each non-empty line of
/// part text inside `text_room` when no pin label intrudes on `text_room`.
///
/// Convenience wrapper around [`layout_part_text`].
pub fn part_text_line_bounds(
    part_box: GridBox,
    text_room: GridBox,
    lines: &[&str],
) -> Vec<FloatBox> {
    layout_part_text(part_box, text_room, lines, &[])
        .into_iter()
        .map(|line| line.bounds)
        .collect()
}

/// Computes the deterministic provisional bounding envelope of a part's text
/// lines inside `text_room` (the union of [`part_text_line_bounds`]).
///
/// Returns `None` when `lines` is empty or contains only empty strings.
pub fn part_text_bounds(part_box: GridBox, text_room: GridBox, lines: &[&str]) -> Option<FloatBox> {
    let boxes = part_text_line_bounds(part_box, text_room, lines);
    let first = *boxes.first()?;
    Some(boxes.into_iter().skip(1).fold(first, |acc, b| {
        FloatBox::new(
            acc.min_x.min(b.min_x),
            acc.min_y.min(b.min_y),
            acc.max_x.max(b.max_x),
            acc.max_y.max(b.max_y),
        )
    }))
}

/// Canonical placement and provisional bounding box for a net, supply, or
/// ground label, shared between `TEXT_OVER_WIRE` checks and `schematic_svg`.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelLayout {
    /// Text anchor x coordinate in grid units.
    pub text_x: f64,
    /// Text centerline y coordinate in grid units.
    pub text_y: f64,
    /// Horizontal text alignment anchor.
    pub anchor: TextAnchor,
    /// For `SUPPLY` or `GROUND`: horizontal center `cx` of the bar(s) in grid
    /// units (`at.x` when upright, `at.x ± 0.7` when elbowed).
    pub symbol_cx: f64,
    /// For `SUPPLY`: bar y coordinate; for `GROUND`: top (widest) bar y
    /// coordinate; unused for `NET`.
    pub bar_y: f64,
    /// For `GROUND`: bottom (narrowest) bar y coordinate; equals `bar_y` for
    /// `SUPPLY` and unused for `NET`.
    pub bar_end_y: f64,
    /// Half-width of the supply bar or widest ground bar in grid units.
    pub half_bar: f64,
    /// Provisional bounding box in grid units used by `TEXT_OVER_WIRE`.
    pub bounds: FloatBox,
}

/// Computes the canonical geometry and provisional bounding box of a net,
/// supply, or ground label at `at` with outward direction `side`.
///
/// For `LabelKind::SUPPLY` or `LabelKind::GROUND` with `elbow == true`,
/// `elbow_dir` gives the horizontal direction (`Left` or `Right`) that the
/// short elbow extends along before turning upright.
///
/// Both `TEXT_OVER_WIRE` and `schematic_svg` call this exact function so
/// collision notes match the rendered drawing.
pub fn layout_label(
    at: GridPoint,
    net: &str,
    kind: LabelKind,
    side: Direction,
    elbow_dir: Option<Direction>,
    elbow: bool,
) -> LabelLayout {
    layout_label_for_len(at, net.chars().count(), kind, side, elbow_dir, elbow)
}

fn layout_label_for_len(
    at: GridPoint,
    text_len: usize,
    kind: LabelKind,
    side: Direction,
    elbow_dir: Option<Direction>,
    elbow: bool,
) -> LabelLayout {
    let ax = f64::from(at.x);
    let ay = f64::from(at.y);
    let text_w = ((text_len as f64) * CHAR_WIDTH_GRID).max(CHAR_WIDTH_GRID);
    let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;
    let elbow_sign = match elbow_dir {
        Some(Direction::Left) => -1.0,
        _ => 1.0,
    };

    match kind {
        LabelKind::SUPPLY => {
            let (cx, bar_y, text_y, half_bar) = if elbow {
                (
                    ax + elbow_sign * LABEL_ELBOW_DX_GRID,
                    ay - 0.55,
                    ay - 0.98,
                    0.42,
                )
            } else {
                (ax, ay - 0.65, ay - 1.1, 0.52)
            };
            let half_w = (text_w * 0.5).max(half_bar);
            LabelLayout {
                text_x: cx,
                text_y,
                anchor: TextAnchor::Middle,
                symbol_cx: cx,
                bar_y,
                bar_end_y: bar_y,
                half_bar,
                bounds: FloatBox::new(cx - half_w, text_y - half_h, cx + half_w, bar_y),
            }
        }
        LabelKind::GROUND => {
            let (cx, b1_y, b3_y, text_y, half_bar) = if elbow {
                (
                    ax + elbow_sign * LABEL_ELBOW_DX_GRID,
                    ay + 0.48,
                    ay + 0.88,
                    ay + 1.24,
                    0.44,
                )
            } else {
                (ax, ay + 0.55, ay + 0.99, ay + 1.38, 0.52)
            };
            let half_w = (text_w * 0.5).max(half_bar);
            LabelLayout {
                text_x: cx,
                text_y,
                anchor: TextAnchor::Middle,
                symbol_cx: cx,
                bar_y: b1_y,
                bar_end_y: b3_y,
                half_bar,
                bounds: FloatBox::new(cx - half_w, b1_y, cx + half_w, text_y + half_h),
            }
        }
        LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => {
            let (tx, ty, anchor) = match side {
                Direction::Right => (ax + LABEL_TEXT_PAD_H_GRID, ay, TextAnchor::Start),
                Direction::Left => (ax - LABEL_TEXT_PAD_H_GRID, ay, TextAnchor::End),
                Direction::Up => (ax, ay - LABEL_TEXT_OFFSET_UP_GRID, TextAnchor::Middle),
                Direction::Down => (ax, ay + LABEL_TEXT_OFFSET_DOWN_GRID, TextAnchor::Middle),
            };
            let (min_x, max_x) = match anchor {
                TextAnchor::Start => (tx, tx + text_w),
                TextAnchor::Middle => (tx - text_w * 0.5, tx + text_w * 0.5),
                TextAnchor::End => (tx - text_w, tx),
            };
            LabelLayout {
                text_x: tx,
                text_y: ty,
                anchor,
                symbol_cx: ax,
                bar_y: ay,
                bar_end_y: ay,
                half_bar: 0.0,
                bounds: FloatBox::new(min_x, ty - half_h, max_x, ty + half_h),
            }
        }
    }
}

/// Computes the deterministic provisional bounding box of a net, supply, or
/// ground label at `at` with outward direction `side`.
///
/// Convenience wrapper around [`layout_label`].
pub fn label_text_bounds(
    at: GridPoint,
    net: &str,
    kind: LabelKind,
    side: Direction,
    elbow_dir: Option<Direction>,
    elbow: bool,
) -> FloatBox {
    layout_label(at, net, kind, side, elbow_dir, elbow).bounds
}

fn make_note(
    kind: StyleNoteKind,
    message: String,
    source: Option<SourceSpan>,
) -> scene_proto::StyleNote {
    scene_proto::StyleNote {
        kind: EnumValue::from(kind),
        message,
        source: source
            .map(|s| MessageField::some(s.to_proto()))
            .unwrap_or_default(),
        ..Default::default()
    }
}

/// Computes all style notes for a validated [`CheckedScene`].
pub(crate) fn compute_notes(scene: &CheckedScene<'_>) -> Vec<scene_proto::StyleNote> {
    let mut notes = Vec::new();
    let bridges = BridgeIndex::build(scene);
    check_current_flow(scene, &mut notes);
    check_pair_alignment(scene, &mut notes);
    check_signal_labels(scene, &mut notes);
    check_redundant_tracks(scene, &mut notes);
    check_four_way_junctions(scene, &mut notes);
    check_text_over_wire(scene, &bridges, &mut notes);
    check_text_overflow(scene, &bridges, &mut notes);
    notes
}

/// Current runs down the page: no upside-down MOSFET or BJT, no supply label at
/// a down-pointing pin, and no ground label at an up-pointing pin.
fn check_current_flow(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let kind_label = match part.kind {
            PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos) => Some("MOSFET"),
            PartKind::Device(DeviceKind::Npn | DeviceKind::Pnp) => Some("BJT"),
            _ => None,
        };
        if let Some(kind_label) = kind_label
            && part.transform.turn == Turn::D180
        {
            notes.push(make_note(
                StyleNoteKind::CURRENT_FLOW,
                format!(
                    "{kind_label} `{}` is turned upside down (`turn = 180`): current should run down the page",
                    part.name
                ),
                scene.input.parts[idx].source,
            ));
        }
    }

    for label in &scene.labels {
        if label.implicit {
            continue;
        }
        let (Some(pin_ref), Some(pin_dir)) = (&label.pin, label.pin_dir) else {
            continue;
        };
        if label.kind == ResolvedLabelKind::Supply && pin_dir == Direction::Down {
            notes.push(make_note(
                StyleNoteKind::CURRENT_FLOW,
                format!(
                    "supply label `{}` is at down-pointing pin `{pin_ref}`",
                    label.net
                ),
                label.source,
            ));
        }
        if label.kind == ResolvedLabelKind::Ground && pin_dir == Direction::Up {
            notes.push(make_note(
                StyleNoteKind::CURRENT_FLOW,
                format!(
                    "ground label `{}` is at up-pointing pin `{pin_ref}`",
                    label.net
                ),
                label.source,
            ));
        }
    }
}

/// Declared pairs (`mirrored` / `symmetric`) stand in one row, opposite
/// flip, matching mirror turn, and vertically stacked pairs (on different rows
/// with overlapping horizontal spans) share one vertical axis.
fn check_pair_alignment(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    struct AlignedPair<'a> {
        a: &'a str,
        b: &'a str,
        row_y: i32,
        axis_2x: i64,
        x_lo: i32,
        x_hi: i32,
        source: Option<SourceSpan>,
    }

    let mut aligned: Vec<AlignedPair<'_>> = Vec::new();
    for pair in &scene.input.pairs {
        let (Some(&idx_a), Some(&idx_b)) =
            (scene.part_index.get(&pair.a), scene.part_index.get(&pair.b))
        else {
            continue;
        };
        let pa = &scene.parts[idx_a];
        let pb = &scene.parts[idx_b];
        let same_row = pa.transform.at.y == pb.transform.at.y;
        let opp_flip = pa.transform.flip != pb.transform.flip;
        let matching_turn = pb.transform.turn == pa.transform.turn.mirror_companion();

        if !(same_row && opp_flip && matching_turn) {
            let mut reasons = Vec::new();
            if !same_row {
                reasons.push(format!(
                    "different rows (y = {} vs y = {})",
                    pa.transform.at.y, pb.transform.at.y
                ));
            }
            if !opp_flip {
                reasons.push(format!("same flip ({})", pa.transform.flip));
            }
            if !matching_turn {
                reasons.push(format!(
                    "unmatched turns ({}° vs {}°)",
                    pa.transform.turn.degrees(),
                    pb.transform.turn.degrees()
                ));
            }
            notes.push(make_note(
                StyleNoteKind::PAIR_ALIGNMENT,
                format!(
                    "{} pair (`{}`, `{}`) is not drawn as a mirrored pair: {}",
                    pair.kind.as_str(),
                    pair.a,
                    pair.b,
                    reasons.join(", ")
                ),
                pair.source,
            ));
        } else {
            aligned.push(AlignedPair {
                a: &pair.a,
                b: &pair.b,
                row_y: pa.transform.at.y,
                axis_2x: i64::from(pa.transform.at.x) + i64::from(pb.transform.at.x),
                x_lo: pa.box_world.min_x.min(pb.box_world.min_x),
                x_hi: pa.box_world.max_x.max(pb.box_world.max_x),
                source: pair.source,
            });
        }
    }

    // Pairs stacked vertically above one another (different rows with
    // overlapping horizontal spans) should share their vertical mirror axis.
    // Side-by-side stages or interleaved pairs on the same row keep their own
    // axes.
    for i in 0..aligned.len() {
        for j in (i + 1)..aligned.len() {
            let p1 = &aligned[i];
            let p2 = &aligned[j];
            let different_row = p1.row_y != p2.row_y;
            let horiz_overlap = p1.x_lo <= p2.x_hi && p2.x_lo <= p1.x_hi;
            if different_row && horiz_overlap && p1.axis_2x != p2.axis_2x {
                notes.push(make_note(
                    StyleNoteKind::PAIR_ALIGNMENT,
                    format!(
                        "stacked pairs (`{}`, `{}`) (axis x = {}) and (`{}`, `{}`) (axis x = {}) do not share one vertical axis",
                        p1.a,
                        p1.b,
                        format_half(p1.axis_2x),
                        p2.a,
                        p2.b,
                        format_half(p2.axis_2x),
                    ),
                    p2.source,
                ));
            }
        }
    }
}

pub(crate) fn format_half(doubled: i64) -> String {
    if doubled % 2 == 0 {
        format!("{}", doubled / 2)
    } else {
        let half = doubled / 2;
        if doubled < 0 && half == 0 {
            "-0.5".to_string()
        } else {
            format!("{half}.5")
        }
    }
}

/// Wires for the signal path, labels for the rest: flag signal pins that are
/// connected only by label when an obstacle-aware clear orthogonal grid route
/// to another piece of the same net is at most [`SHORT_SIGNAL_LABEL_DISTANCE`]
/// steps long.
fn check_signal_labels(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    let max_dist = i64::from(SHORT_SIGNAL_LABEL_DISTANCE);

    let is_obstacle = |pt: GridPoint| -> bool {
        scene.parts.iter().any(|p| p.box_world.contains(pt))
            || scene.flags.iter().any(|f| f.box_world.contains(pt))
    };

    for label in &scene.labels {
        if label.implicit {
            continue;
        }
        let Some(ref pin_ref) = label.pin else {
            continue;
        };
        if !is_signal_net(scene, &label.net) {
            continue;
        }
        // If a wire of this net already connects to this pin, the label is
        // merely annotating a wired connection.
        let pin_has_wire = scene.wires.iter().any(|w| {
            w.net == label.net
                && (w.start_pin.as_ref() == Some(pin_ref) || w.end_pin.as_ref() == Some(pin_ref))
        });
        if pin_has_wire {
            continue;
        }

        let Some(&p_idx) = scene.part_index.get(&pin_ref.part) else {
            continue;
        };
        let Some(pin) = scene.parts[p_idx]
            .pins
            .iter()
            .find(|p| p.name == pin_ref.pin)
        else {
            continue;
        };

        // Collect all OTHER pieces of `label.net`.
        let target_segments: Vec<Segment> = scene
            .wires
            .iter()
            .filter(|w| w.net == label.net)
            .flat_map(|w| w.segments.iter().copied())
            .collect();

        let mut target_pins: Vec<(GridPoint, Direction, i64)> = Vec::new();
        for (other_idx, part) in scene.parts.iter().enumerate() {
            for (pin_i, other_pin) in part.pins.iter().enumerate() {
                if scene.pin_nets[other_idx][pin_i].1 != label.net {
                    continue;
                }
                if part.name == pin_ref.part && other_pin.name == pin_ref.pin {
                    continue;
                }
                let stub_len = other_pin.at.manhattan(other_pin.box_edge);
                target_pins.push((other_pin.box_edge, other_pin.direction, stub_len));
            }
        }

        let target_flags: Vec<GridPoint> = scene
            .flags
            .iter()
            .filter(|f| f.port == label.net && f.pin.as_ref() != Some(pin_ref))
            .map(|f| f.at)
            .collect();

        // Fast Manhattan lower-bound check before running BFS.
        let mut lb: Option<i64> = None;
        let mut bump_lb = |d: i64| lb = Some(lb.map_or(d, |cur| cur.min(d)));
        for s in &target_segments {
            bump_lb(s.distance_to_point(pin.at));
        }
        for &(edge, _, stub_len) in &target_pins {
            bump_lb(edge.manhattan(pin.at) + stub_len);
        }
        for &ft in &target_flags {
            bump_lb(ft.manhattan(pin.at));
        }
        if lb.is_none_or(|d| d > max_dist) {
            continue;
        }

        // Foreign-net obstacles: a legal wire for `label.net` may cross a
        // foreign wire strictly perpendicularly (going straight through its
        // interior), but may never overlap a foreign segment, land on a foreign
        // wire vertex/label/flag, or bend on a foreign wire.
        let foreign_segments: Vec<Segment> = scene
            .wires
            .iter()
            .filter(|w| w.net != label.net)
            .flat_map(|w| w.segments.iter().copied())
            .collect();
        let mut foreign_vertices: BTreeSet<GridPoint> = BTreeSet::new();
        for w in &scene.wires {
            if w.net != label.net {
                foreign_vertices.extend(w.points.iter().copied());
            }
        }
        for l in &scene.labels {
            if !l.implicit && l.net != label.net {
                foreign_vertices.insert(l.at);
            }
        }
        for f in &scene.flags {
            if f.port != label.net {
                foreign_vertices.insert(f.at);
            }
        }

        let step_hits_foreign = |cur: GridPoint,
                                 next: GridPoint,
                                 prev_dir: Option<Direction>,
                                 dir: Direction|
         -> bool {
            if foreign_vertices.contains(&next) {
                return true;
            }
            if foreign_segments
                .iter()
                .any(|s| s.contains_point(cur) && s.contains_point(next))
            {
                return true;
            }
            if let Some(prev) = prev_dir
                && prev != dir
                && foreign_segments.iter().any(|s| s.contains_point(cur))
            {
                return true;
            }
            false
        };

        let Some(first_pt) = pin.box_edge.step(pin.direction) else {
            continue;
        };
        if first_pt.x < 0 || first_pt.y < 0 {
            continue;
        }
        if step_hits_foreign(pin.box_edge, first_pt, None, pin.direction) {
            continue;
        }
        let d0 = pin.at.manhattan(first_pt);
        if d0 > max_dist {
            continue;
        }

        let check_goal = |pt: GridPoint, step_dir: Direction, dist: i64| -> Option<i64> {
            let mut best: Option<i64> = None;
            let mut consider = |d: i64| {
                if d <= max_dist {
                    best = Some(best.map_or(d, |cur| cur.min(d)));
                }
            };
            if !is_obstacle(pt)
                && !foreign_segments.iter().any(|s| s.contains_point(pt))
                && target_segments.iter().any(|s| s.contains_point(pt))
            {
                consider(dist);
            }
            if target_flags.contains(&pt) {
                consider(dist);
            }
            for &(edge, dir, stub_len) in &target_pins {
                if pt == edge && step_dir == dir.opposite() {
                    consider(dist + stub_len);
                }
            }
            best
        };

        let mut best_dist: Option<i64> = check_goal(first_pt, pin.direction, d0);
        let mut visited: BTreeSet<(GridPoint, Direction)> = BTreeSet::new();
        let mut queue: VecDeque<(GridPoint, Direction, i64)> = VecDeque::new();

        if !is_obstacle(first_pt) && d0 < max_dist {
            visited.insert((first_pt, pin.direction));
            queue.push_back((first_pt, pin.direction, d0));
        }

        const DIRS: [Direction; 4] = [
            Direction::Left,
            Direction::Right,
            Direction::Up,
            Direction::Down,
        ];

        while let Some((cur, prev_dir, dist)) = queue.pop_front() {
            if let Some(best) = best_dist
                && dist >= best
            {
                continue;
            }
            let next_dist = dist + 1;
            if next_dist > max_dist {
                continue;
            }
            for dir in DIRS {
                if dir == prev_dir.opposite() {
                    continue;
                }
                let Some(next) = cur.step(dir) else {
                    continue;
                };
                if next.x < 0 || next.y < 0 {
                    continue;
                }
                if step_hits_foreign(cur, next, Some(prev_dir), dir) {
                    continue;
                }
                if let Some(hit) = check_goal(next, dir, next_dist) {
                    best_dist = Some(best_dist.map_or(hit, |b| b.min(hit)));
                }
                if next_dist < max_dist && !is_obstacle(next) && visited.insert((next, dir)) {
                    queue.push_back((next, dir, next_dist));
                }
            }
        }

        if let Some(dist) = best_dist
            && dist <= max_dist
        {
            notes.push(make_note(
                StyleNoteKind::SIGNAL_LABEL,
                format!(
                    "signal pin `{pin_ref}` on net `{}` is connected by label, though another piece of `{}` is only {dist} step(s) away: consider a wire",
                    label.net, label.net
                ),
                label.source,
            ));
        }
    }
}

fn is_signal_net(scene: &CheckedScene<'_>, net: &str) -> bool {
    if scene.input.ground_net.as_deref() == Some(net) {
        return false;
    }
    match scene.port_roles.get(net) {
        Some(PortRole::Supply | PortRole::Ground | PortRole::Bias | PortRole::Clock) => false,
        Some(PortRole::Signal) | None => true,
    }
}

/// Redundant tracks on a wire: any non-empty contiguous slice of tracks that
/// can be dropped while still passing every wire-chaining and picture check (a
/// diode connection's tracks around its own symbol cannot be dropped and are
/// not flagged).
fn check_redundant_tracks(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for (wire_pos, rw) in scene.wires.iter().enumerate() {
        let steps = &scene.input.wires[rw.wire_idx].steps;
        let ends_on_track = matches!(steps.last(), Some(WireStep::Track(_)));
        // Tracks occupy the contiguous range `1..track_end`.
        let track_end = if ends_on_track {
            steps.len()
        } else {
            steps.len().saturating_sub(1)
        };
        let track_count = track_end.saturating_sub(1);
        let min_remaining_tracks = usize::from(ends_on_track);
        if track_count <= min_remaining_tracks {
            continue;
        }

        let try_drop_unchecked = |start: usize, end: usize| -> bool {
            let remaining = steps.len() - (end - start);
            if remaining < 2 {
                return false;
            }
            // Fast O(1) parity pre-filter: dropping a slice between two
            // parallel tracks (`X` followed by `X`, or `Y` followed by `Y`) can
            // never chain legally.
            if start > 0
                && end < steps.len()
                && let (WireStep::Track(before), WireStep::Track(after)) =
                    (&steps[start - 1], &steps[end])
                && matches!(before, crate::input::Track::X(_))
                    == matches!(after, crate::input::Track::X(_))
            {
                return false;
            }
            let mut cand = Vec::with_capacity(remaining);
            cand.extend_from_slice(&steps[..start]);
            cand.extend_from_slice(&steps[end..]);
            scene.wire_replacement_passes_checks(wire_pos, &cand)
        };

        // Always allow the full-track removal (1 check) and both boundary
        // single-track removals (at most 2 checks) outside the interior slice
        // budget, so all `<= MAX_REDUNDANT_CANDIDATES` interior adjacent pairs
        // (including the final pair on a 256-track staircase) are still tried.
        let mut found_droppable = !ends_on_track && try_drop_unchecked(1, track_end);

        if !found_droppable
            && track_count >= 1
            && (try_drop_unchecked(1, 2)
                || (track_count >= 2 && try_drop_unchecked(track_end - 1, track_end)))
        {
            found_droppable = true;
        }

        // Then try adjacent-pair removals (`len = 2`), which preserve track
        // alternation in the interior of long wires, followed by any remaining
        // slice lengths (`len = 3..=track_count`), bounded by
        // `MAX_REDUNDANT_CANDIDATES`.
        let mut evaluated = 0usize;
        if !found_droppable {
            'outer: for len in 2..=track_count {
                if !ends_on_track && len == track_count {
                    continue;
                }
                for start in 1..=(track_end - len) {
                    if evaluated >= MAX_REDUNDANT_CANDIDATES {
                        break 'outer;
                    }
                    // Skip guaranteed-parallel slices without consuming budget.
                    let end = start + len;
                    if start > 0
                        && end < steps.len()
                        && let (WireStep::Track(before), WireStep::Track(after)) =
                            (&steps[start - 1], &steps[end])
                        && matches!(before, crate::input::Track::X(_))
                            == matches!(after, crate::input::Track::X(_))
                    {
                        continue;
                    }
                    evaluated += 1;
                    if try_drop_unchecked(start, end) {
                        found_droppable = true;
                        break 'outer;
                    }
                }
            }
        }

        if found_droppable {
            notes.push(make_note(
                StyleNoteKind::REDUNDANT_TRACK,
                format!(
                    "wire for net `{}` has track(s) that can be dropped while still passing all checks",
                    rw.net
                ),
                rw.source,
            ));
        }
    }
}

/// Four-way junction dot (`degree >= 4`).
fn check_four_way_junctions(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for j in &scene.junctions {
        if j.degree >= 4 {
            notes.push(make_note(
                StyleNoteKind::FOUR_WAY_JUNCTION,
                format!(
                    "four-way junction on net `{}` at {}: offset one branch into two three-way junctions",
                    j.net, j.at
                ),
                None,
            ));
        }
    }
}

/// Collects the labels, wires, and crossing bridges touching `part_idx`'s
/// text room so [`layout_part_text_for_symbol`] reproduces the exact avoidance
/// shifts drawn by `schematic_svg`.
///
/// Forwards every non-implicit scene label whose resolved bounds overlap
/// `eff_room`, plus (for left/right side rooms) any label attached to
/// `part_idx`'s own pins so boundary bulk-elbow avoidance remains unchanged.
fn attached_pin_labels(
    scene: &CheckedScene<'_>,
    part_idx: usize,
    bridges: &BridgeIndex<'_>,
) -> Vec<PartPinLabel> {
    let part = &scene.parts[part_idx];
    let room = part.text_room_world;
    let is_right = room.min_x >= part.box_world.max_x;
    let is_left = room.max_x <= part.box_world.min_x;
    let eff_room = part_text_room_for_symbol(&part.symbol_id, part.box_world, room);

    let mut obstacles: Vec<PartPinLabel> = scene
        .labels
        .iter()
        .filter_map(|label| {
            if label.implicit {
                return None;
            }
            let kind = match label.kind {
                ResolvedLabelKind::Net => LabelKind::NET,
                ResolvedLabelKind::Supply => LabelKind::SUPPLY,
                ResolvedLabelKind::Ground => LabelKind::GROUND,
            };
            let text_len = label.net.chars().count();
            let dir = effective_label_side(kind, Some(label.side), label.pin_dir);
            let lb =
                layout_label_for_len(label.at, text_len, kind, dir, label.pin_dir, label.elbow)
                    .bounds;
            let ov_x = lb.max_x.min(eff_room.max_x) - lb.min_x.max(eff_room.min_x);
            let ov_y = lb.max_y.min(eff_room.max_y) - lb.min_y.max(eff_room.min_y);
            let own_pin = label
                .pin
                .as_ref()
                .is_some_and(|pin_ref| pin_ref.part == part.name);
            let is_own_side_pin = (is_right || is_left) && own_pin;
            if !is_own_side_pin && (ov_x <= 1e-9 || ov_y <= 1e-9) {
                return None;
            }
            Some(PartPinLabel {
                at: label.at,
                pin_dir: label.pin_dir,
                side: Some(dir),
                kind,
                text_len,
                elbow: label.elbow,
                own_pin,
                wire_end: None,
            })
        })
        .collect();

    for w in &scene.wires {
        for s in &w.segments {
            if segment_intersects_box(s.a, s.b, part.text_room_world) {
                obstacles.push(PartPinLabel {
                    at: s.a,
                    pin_dir: None,
                    side: None,
                    kind: LabelKind::NET,
                    text_len: 0,
                    elbow: false,
                    own_pin: false,
                    wire_end: Some(s.b),
                });
            }
        }
    }

    for bp in bridges.points_in_box(part.text_room_world, WIRE_BRIDGE_RADIUS_GRID + 0.10) {
        obstacles.push(PartPinLabel {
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

    obstacles
}

fn merge_intervals_by_key<'a>(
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

fn intervals_contain_closed(spans: &[(i32, i32)], val: i32) -> bool {
    let idx = spans.partition_point(|&(lo, _)| lo <= val);
    idx > 0 && val <= spans[idx - 1].1
}

/// Indexed horizontal and vertical wire spans used by `TEXT_OVER_WIRE`,
/// [`layout_part_text`], and `schematic_svg` to query upward crossing bridges
/// on demand inside a local integer neighborhood, avoiding any `H * V` scan on
/// dense crossing grids.
pub struct BridgeIndex<'a> {
    horiz_by_y: BTreeMap<i32, Vec<(&'a str, i32, i32)>>,
    vert_by_x: BTreeMap<i32, Vec<(&'a str, i32, i32)>>,
    vert_by_net_x: BTreeMap<(&'a str, i32), Vec<(i32, i32)>>,
    junctions: BTreeSet<GridPoint>,
}

impl<'a> BridgeIndex<'a> {
    fn from_raw(
        raw_h: Vec<(&'a str, i32, i32, i32)>,
        raw_v: Vec<(&'a str, i32, i32, i32)>,
        junctions: BTreeSet<GridPoint>,
    ) -> Self {
        let horiz_by_net_y = merge_intervals_by_key(raw_h);
        let vert_by_net_x = merge_intervals_by_key(raw_v);

        let mut horiz_by_y: BTreeMap<i32, Vec<(&'a str, i32, i32)>> = BTreeMap::new();
        for (&(net, y), spans) in &horiz_by_net_y {
            let row = horiz_by_y.entry(y).or_default();
            for &(lo, hi) in spans {
                row.push((net, lo, hi));
            }
        }
        let mut vert_by_x: BTreeMap<i32, Vec<(&'a str, i32, i32)>> = BTreeMap::new();
        for (&(net, x), spans) in &vert_by_net_x {
            let col = vert_by_x.entry(x).or_default();
            for &(lo, hi) in spans {
                col.push((net, lo, hi));
            }
        }
        Self {
            horiz_by_y,
            vert_by_x,
            vert_by_net_x,
            junctions,
        }
    }

    fn build(scene: &'a CheckedScene<'_>) -> Self {
        let mut raw_h = Vec::new();
        let mut raw_v = Vec::new();
        for w in &scene.wires {
            for s in &w.segments {
                if s.a.y == s.b.y && s.a.x != s.b.x {
                    raw_h.push((w.net.as_str(), s.a.y, s.a.x.min(s.b.x), s.a.x.max(s.b.x)));
                } else if s.a.x == s.b.x && s.a.y != s.b.y {
                    raw_v.push((w.net.as_str(), s.a.x, s.a.y.min(s.b.y), s.a.y.max(s.b.y)));
                }
            }
        }
        Self::from_raw(raw_h, raw_v, scene.junctions.iter().map(|j| j.at).collect())
    }

    /// Builds a bridge index directly from serialized `Scene` wires and
    /// junctions so `schematic_svg` discovers the exact same crossing bridges
    /// as `TEXT_OVER_WIRE`.
    pub fn from_scene_wires(
        wires: &'a [scene_proto::SceneWire],
        junctions: &[scene_proto::SceneJunction],
    ) -> Self {
        let mut raw_h = Vec::new();
        let mut raw_v = Vec::new();
        for w in wires {
            for pair in w.points.windows(2) {
                let a = GridPoint::from_proto(&pair[0]);
                let b = GridPoint::from_proto(&pair[1]);
                if a.y == b.y && a.x != b.x {
                    raw_h.push((w.net.as_str(), a.y, a.x.min(b.x), a.x.max(b.x)));
                } else if a.x == b.x && a.y != b.y {
                    raw_v.push((w.net.as_str(), a.x, a.y.min(b.y), a.y.max(b.y)));
                }
            }
        }
        let jset = junctions
            .iter()
            .filter_map(|j| j.at.as_option().map(GridPoint::from_proto))
            .collect();
        Self::from_raw(raw_h, raw_v, jset)
    }

    /// Returns all upward crossing bridge centers whose semicircle of `radius`
    /// can intersect `room`.
    pub fn points_in_box(&self, room: GridBox, radius: f64) -> Vec<GridPoint> {
        let b = FloatBox::new(
            f64::from(room.min_x),
            f64::from(room.min_y),
            f64::from(room.max_x),
            f64::from(room.max_y),
        );
        let y_lo = (b.min_y.floor() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let y_hi = ((b.max_y + radius).ceil() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let x_lo = ((b.min_x - radius).floor() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let x_hi = ((b.max_x + radius).ceil() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        if y_lo > y_hi || x_lo > x_hi {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (&by, row_spans) in self.horiz_by_y.range(y_lo..=y_hi) {
            for (&bx, col_spans) in self.vert_by_x.range(x_lo..=x_hi) {
                let at = GridPoint::new(bx, by);
                if self.junctions.contains(&at) || !box_intersects_bridge_arc(b, at, radius) {
                    continue;
                }
                let is_crossing = row_spans.iter().any(|&(h_net, h_lo, h_hi)| {
                    h_lo < bx
                        && bx < h_hi
                        && !self
                            .vert_by_net_x
                            .get(&(h_net, bx))
                            .is_some_and(|spans| intervals_contain_closed(spans, by))
                        && col_spans
                            .iter()
                            .any(|&(v_net, v_lo, v_hi)| v_net != h_net && v_lo < by && by < v_hi)
                });
                if is_crossing {
                    out.push(at);
                }
            }
        }
        out
    }

    fn hit_net(&self, b: FloatBox, radius: f64) -> Option<&'a str> {
        let y_lo = (b.min_y.floor() as i64).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let y_hi = ((b.max_y + radius).ceil() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let x_lo = ((b.min_x - radius).floor() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let x_hi = ((b.max_x + radius).ceil() as i64)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        if y_lo > y_hi || x_lo > x_hi {
            return None;
        }
        for (&by, row_spans) in self.horiz_by_y.range(y_lo..=y_hi) {
            for (&bx, col_spans) in self.vert_by_x.range(x_lo..=x_hi) {
                let at = GridPoint::new(bx, by);
                if self.junctions.contains(&at) || !box_intersects_bridge_arc(b, at, radius) {
                    continue;
                }
                for &(h_net, h_lo, h_hi) in row_spans {
                    if !(h_lo < bx && bx < h_hi) {
                        continue;
                    }
                    let has_same_v = self
                        .vert_by_net_x
                        .get(&(h_net, bx))
                        .is_some_and(|spans| intervals_contain_closed(spans, by));
                    if has_same_v {
                        continue;
                    }
                    let has_other_v = col_spans
                        .iter()
                        .any(|&(v_net, v_lo, v_hi)| v_net != h_net && v_lo < by && by < v_hi);
                    if has_other_v {
                        return Some(h_net);
                    }
                }
            }
        }
        None
    }
}

/// Returns true if axis-aligned `b` overlaps the closed upward semicircular
/// bridge region `{ (x, y) : y <= at.y, (x - at.x)^2 + (y - at.y)^2 <= r^2 }`.
fn box_intersects_bridge_arc(b: FloatBox, at: GridPoint, radius: f64) -> bool {
    let cx = f64::from(at.x);
    let cy = f64::from(at.y);
    let top_y = b.max_y.min(cy);
    if b.min_y > top_y {
        return false;
    }
    let nx = cx.clamp(b.min_x, b.max_x);
    let ny = cy.clamp(b.min_y, top_y);
    let dx = nx - cx;
    let dy = ny - cy;
    dx * dx + dy * dy <= radius * radius
}

/// Label or part text lying over a wire (including upward crossing bridges),
/// using the shared per-line placement and provisional text bounding boxes
/// ([`layout_part_text`], [`label_text_bounds`]).
fn check_text_over_wire(
    scene: &CheckedScene<'_>,
    bridges: &BridgeIndex<'_>,
    notes: &mut Vec<scene_proto::StyleNote>,
) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let part_in = &scene.input.parts[idx];
        let shown_class = display_device_class(part.kind.as_str(), part_in.device_class.as_str());
        let lines = part_text_lines(
            part_in.name.as_str(),
            shown_class,
            part_in.size_text.as_str(),
            part_in.child_module.as_str(),
        );
        let attached = attached_pin_labels(scene, idx, bridges);
        let placed = layout_part_text_for_symbol(
            &part.symbol_id,
            part.box_world,
            part.text_room_world,
            &lines,
            &attached,
        );
        if placed.is_empty() {
            continue;
        }
        let mut hit_wire = None;
        for w in &scene.wires {
            if w.segments
                .iter()
                .any(|s| placed.iter().any(|p| p.bounds.intersects_segment(s.a, s.b)))
            {
                hit_wire = Some(w.net.as_str());
                break;
            }
        }
        if hit_wire.is_none() {
            hit_wire = placed
                .iter()
                .find_map(|p| bridges.hit_net(p.bounds, WIRE_BRIDGE_RADIUS_GRID));
        }
        if let Some(net) = hit_wire {
            notes.push(make_note(
                StyleNoteKind::TEXT_OVER_WIRE,
                format!(
                    "part `{}`'s text lies over a wire of net `{net}`",
                    part.name
                ),
                part_in.source,
            ));
        }
    }

    for label in &scene.labels {
        if label.implicit {
            continue;
        }
        let proto_kind = match label.kind {
            ResolvedLabelKind::Net => LabelKind::NET,
            ResolvedLabelKind::Supply => LabelKind::SUPPLY,
            ResolvedLabelKind::Ground => LabelKind::GROUND,
        };
        let bounds = label_text_bounds(
            label.at,
            &label.net,
            proto_kind,
            label.side,
            label.pin_dir,
            label.elbow,
        );
        let mut hit_wire = None;
        for w in &scene.wires {
            if w.segments
                .iter()
                .any(|s| bounds.intersects_segment(s.a, s.b))
            {
                hit_wire = Some(w.net.as_str());
                break;
            }
        }
        if hit_wire.is_none() {
            hit_wire = bridges.hit_net(bounds, WIRE_BRIDGE_RADIUS_GRID);
        }
        if let Some(net) = hit_wire {
            notes.push(make_note(
                StyleNoteKind::TEXT_OVER_WIRE,
                format!(
                    "label `{}` at {} lies over a wire of net `{net}`",
                    label.net, label.at
                ),
                label.source,
            ));
        }
    }
}

/// Text extending outside its `text_room`, evaluated with the exact same
/// per-line placement and provisional bounds ([`layout_part_text`]) used by
/// [`check_text_over_wire`] and the renderer.
fn check_text_overflow(
    scene: &CheckedScene<'_>,
    bridges: &BridgeIndex<'_>,
    notes: &mut Vec<scene_proto::StyleNote>,
) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let room = part.text_room_world;
        let eff_room = part_text_room_for_symbol(&part.symbol_id, part.box_world, room);
        let room_min_x = eff_room.min_x;
        let room_max_x = eff_room.max_x;
        let room_min_y = eff_room.min_y;
        let room_max_y = eff_room.max_y;
        let room_width = eff_room.max_x - eff_room.min_x;

        let part_in = &scene.input.parts[idx];
        let shown_class = display_device_class(part.kind.as_str(), part_in.device_class.as_str());
        let entries: Vec<(&str, &str)> = [
            ("name", part_in.name.as_str()),
            ("device_class", shown_class),
            ("size", part_in.size_text.as_str()),
            ("module", part_in.child_module.as_str()),
        ]
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .collect();
        let texts: Vec<&str> = entries.iter().map(|(_, text)| *text).collect();
        let attached = attached_pin_labels(scene, idx, bridges);
        let placed =
            layout_part_text_for_symbol(&part.symbol_id, part.box_world, room, &texts, &attached);

        for ((role, text), line) in entries.into_iter().zip(placed) {
            let lb = line.bounds;
            let exceeds_x = lb.min_x < room_min_x - 1e-9 || lb.max_x > room_max_x + 1e-9;
            let exceeds_y = lb.min_y < room_min_y - 1e-9 || lb.max_y > room_max_y + 1e-9;
            if exceeds_x || exceeds_y {
                let needed = lb.max_x - lb.min_x;
                notes.push(make_note(
                    StyleNoteKind::TEXT_OVERFLOW,
                    format!(
                        "part `{}` {role} text `{text}` ({needed:.1} steps) overflows its text room ({room_width:.1} steps wide)",
                        part.name,
                    ),
                    part_in.source,
                ));
            }
        }
    }
}
