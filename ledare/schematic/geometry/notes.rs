//! Non-fatal style notes reported alongside a resolved `Scene`, plus shared
//! provisional text bounding-box helpers reused by the SVG renderer
//! (proposals/schematic_geometry.md, "Style notes").

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic::{self as scene_proto, LabelKind, StyleNoteKind};

use crate::check::{CheckedScene, ResolvedLabelKind};
use crate::coords::{Direction, FloatBox, GridBox, GridPoint, TextAnchor, Turn};
use crate::input::{DeviceKind, PartKind, PortRole, SourceSpan, WireStep};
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

/// Summary of a label or vertical pin wire entering a part's `text_room`, used
/// by [`layout_part_text`] so part text avoids overlapping bulk supply/ground
/// elbows, top/bottom supply bars, net labels drawn into the room, or vertical
/// wires leaving pins across the room boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartPinLabel {
    /// World grid coordinate of the label attachment point (or the boundary
    /// point where a vertical pin wire enters an above/below `text_room`).
    pub at: GridPoint,
    /// Outward direction of the pin the label attaches to, if known.
    pub pin_dir: Option<Direction>,
    /// Direction the label or wire extends from `at` (rendered `side` for a
    /// label, or `Up`/`Down` for a vertical wire entering a top/bottom room).
    pub side: Option<Direction>,
    /// Label kind (`NET`, `SUPPLY`, or `GROUND`).
    pub kind: LabelKind,
    /// `true` when this obstacle represents a vertical wire leaving a pin into
    /// an above/below `text_room` rather than a drawn label.
    pub is_wire: bool,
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

/// Computes the canonical upright placement and provisional bounding boxes for
/// each non-empty line of part text inside `text_room`, avoiding labels and
/// vertical wires attached to the part's own pins (such as a MOSFET bulk
/// `vdd`/`vss` elbow or an instance's top `vdd` supply bar or rail wire).
///
/// Both `TEXT_OVER_WIRE` / `TEXT_OVERFLOW` and the SVG renderer call this exact
/// function so style checks cover the drawing the user sees.
pub fn layout_part_text(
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

    let n = non_empty.len() as f64;
    let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;

    let (x, anchor, first_y, line_step) = if is_right || is_left {
        let (x, anchor) = if is_right {
            (
                f64::from(text_room.min_x) + PART_TEXT_PAD_GRID,
                TextAnchor::Start,
            )
        } else {
            (
                f64::from(text_room.max_x) - PART_TEXT_PAD_GRID,
                TextAnchor::End,
            )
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

        for lbl in attached_labels {
            if lbl.is_wire || lbl.at.x != boundary_x || lbl.pin_dir != Some(expected_pin_dir) {
                continue;
            }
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

        let cy = (band_min_y + band_max_y) * 0.5;
        let first_y = cy - (n - 1.0) * line_step * 0.5;
        (x, anchor, first_y, line_step)
    } else {
        // Text room above or below the symbol (instances, or 90°/270° rotated
        // devices).
        let room_cx = (f64::from(text_room.min_x) + f64::from(text_room.max_x)) * 0.5;
        let boundary_y = if is_above {
            Some(text_room.max_y)
        } else if is_below {
            Some(text_room.min_y)
        } else {
            None
        };

        let expected_dir = if is_above {
            Some(Direction::Up)
        } else if is_below {
            Some(Direction::Down)
        } else {
            None
        };

        // Collect horizontal occupied intervals `[ox - hw, ox + hw]` along the
        // room boundary for labels drawing into the room and vertical wires
        // crossing into the room.
        let obstacles: Vec<(f64, f64, bool)> = boundary_y
            .map(|by| {
                attached_labels
                    .iter()
                    .filter(|lbl| {
                        lbl.at.y == by
                            && expected_dir
                                .is_none_or(|ed| lbl.side.or(lbl.pin_dir).is_none_or(|d| d == ed))
                    })
                    .map(|lbl| {
                        let ox = f64::from(lbl.at.x);
                        let hw = if lbl.is_wire { 0.10 } else { 0.60 };
                        (ox - hw, ox + hw, lbl.is_wire)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let max_line_w = non_empty
            .iter()
            .map(|line| (line.chars().count() as f64) * CHAR_WIDTH_GRID)
            .fold(0.0_f64, f64::max);
        let room_min = f64::from(text_room.min_x);
        let room_max = f64::from(text_room.max_x);
        let candidates = [
            (
                room_cx,
                TextAnchor::Middle,
                room_cx - max_line_w * 0.5,
                room_cx + max_line_w * 0.5,
            ),
            (
                room_min + 0.15,
                TextAnchor::Start,
                room_min + 0.15,
                room_min + 0.15 + max_line_w,
            ),
            (
                room_max - 0.15,
                TextAnchor::End,
                room_max - 0.15 - max_line_w,
                room_max - 0.15,
            ),
        ];

        let score_candidate = |c_min: f64, c_max: f64| -> (usize, usize, usize, i64) {
            let overflows = usize::from(c_min < room_min - 1e-9 || c_max > room_max + 1e-9);
            let mut wire_hits = 0usize;
            let mut label_hits = 0usize;
            let mut overlap_sum = 0.0_f64;
            for &(o_min, o_max, is_wire) in &obstacles {
                let ov = c_max.min(o_max) - c_min.max(o_min);
                if ov > 1e-9 {
                    if is_wire {
                        wire_hits += 1;
                    } else {
                        label_hits += 1;
                    }
                    overlap_sum += ov;
                }
            }
            (
                overflows,
                wire_hits,
                label_hits,
                (overlap_sum * 1000.0).round() as i64,
            )
        };

        let (x, anchor) = candidates
            .into_iter()
            .min_by_key(|&(_, _, c_min, c_max)| score_candidate(c_min, c_max))
            .map(|(cx, anc, _, _)| (cx, anc))
            .unwrap_or((room_cx, TextAnchor::Middle));

        let total_h = (n - 1.0) * PART_LINE_STEP_GRID + TEXT_LINE_HEIGHT_GRID;
        let cy = if is_above {
            let desired_bottom = f64::from(text_room.max_y) - 0.48;
            let desired_cy = desired_bottom - total_h * 0.5;
            let min_cy = f64::from(text_room.min_y) + total_h * 0.5 + 0.15;
            desired_cy.max(min_cy)
        } else if is_below {
            let desired_top = f64::from(text_room.min_y) + 0.48;
            let desired_cy = desired_top + total_h * 0.5;
            let max_cy = f64::from(text_room.max_y) - total_h * 0.5 - 0.15;
            desired_cy.min(max_cy)
        } else {
            (f64::from(text_room.min_y) + f64::from(text_room.max_y)) * 0.5
        };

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
    let ax = f64::from(at.x);
    let ay = f64::from(at.y);
    let text_w = ((net.chars().count() as f64) * CHAR_WIDTH_GRID).max(CHAR_WIDTH_GRID);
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
    check_current_flow(scene, &mut notes);
    check_pair_alignment(scene, &mut notes);
    check_signal_labels(scene, &mut notes);
    check_redundant_tracks(scene, &mut notes);
    check_four_way_junctions(scene, &mut notes);
    check_text_over_wire(scene, &mut notes);
    check_text_overflow(scene, &mut notes);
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

/// Collects the labels and vertically-wired pins attached to `part_idx`'s own
/// pins so [`layout_part_text`] reproduces the exact avoidance shifts drawn by
/// `schematic_svg` (including top/bottom rail wires leaving an instance's
/// `text_room` boundary).
fn attached_pin_labels(scene: &CheckedScene<'_>, part_idx: usize) -> Vec<PartPinLabel> {
    let part = &scene.parts[part_idx];
    let mut obstacles: Vec<PartPinLabel> = scene
        .labels
        .iter()
        .filter_map(|label| {
            if label.implicit {
                return None;
            }
            let pin_ref = label.pin.as_ref()?;
            if pin_ref.part != part.name {
                return None;
            }
            let kind = match label.kind {
                ResolvedLabelKind::Net => LabelKind::NET,
                ResolvedLabelKind::Supply => LabelKind::SUPPLY,
                ResolvedLabelKind::Ground => LabelKind::GROUND,
            };
            Some(PartPinLabel {
                at: label.at,
                pin_dir: label.pin_dir,
                side: Some(label.side),
                kind,
                is_wire: false,
            })
        })
        .collect();

    for (pin_i, pin) in part.pins.iter().enumerate() {
        if !pin.direction.is_vertical() {
            continue;
        }
        let pin_net = scene.pin_nets[part_idx][pin_i].1.as_str();
        let entry = scene.wires.iter().find_map(|w| {
            if w.net != pin_net {
                return None;
            }
            w.segments.iter().find_map(|s| {
                vertical_wire_room_entry(
                    s.a,
                    s.b,
                    pin.at,
                    pin.direction,
                    part.box_world,
                    part.text_room_world,
                )
            })
        });
        if let Some(entry_pt) = entry {
            obstacles.push(PartPinLabel {
                at: entry_pt,
                pin_dir: Some(pin.direction),
                side: Some(pin.direction),
                kind: LabelKind::NET,
                is_wire: true,
            });
        }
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

/// Indexed horizontal and vertical wire spans used by `TEXT_OVER_WIRE` to query
/// upward crossing bridges on demand inside each text box's local integer
/// neighborhood, avoiding any `H * V` scan on dense crossing grids.
struct BridgeIndex<'a> {
    horiz_by_y: BTreeMap<i32, Vec<(&'a str, i32, i32)>>,
    vert_by_x: BTreeMap<i32, Vec<(&'a str, i32, i32)>>,
    vert_by_net_x: BTreeMap<(&'a str, i32), Vec<(i32, i32)>>,
    junctions: BTreeSet<GridPoint>,
}

impl<'a> BridgeIndex<'a> {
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
            junctions: scene.junctions.iter().map(|j| j.at).collect(),
        }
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
fn check_text_over_wire(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    let bridges = BridgeIndex::build(scene);

    for (idx, part) in scene.parts.iter().enumerate() {
        let part_in = &scene.input.parts[idx];
        let shown_class = display_device_class(part.kind.as_str(), part_in.device_class.as_str());
        let lines = part_text_lines(
            part_in.name.as_str(),
            shown_class,
            part_in.size_text.as_str(),
            part_in.child_module.as_str(),
        );
        let attached = attached_pin_labels(scene, idx);
        let placed = layout_part_text(part.box_world, part.text_room_world, &lines, &attached);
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
fn check_text_overflow(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let room = part.text_room_world;
        let room_min_x = f64::from(room.min_x);
        let room_max_x = f64::from(room.max_x);
        let room_min_y = f64::from(room.min_y);
        let room_max_y = f64::from(room.max_y);
        let room_width = room.width() as f64;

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
        let attached = attached_pin_labels(scene, idx);
        let placed = layout_part_text(part.box_world, room, &texts, &attached);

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
