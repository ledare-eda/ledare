//! Non-fatal style notes reported alongside a resolved `Scene`, plus shared
//! provisional text bounding-box helpers reused by the SVG renderer
//! (proposals/schematic_geometry.md, "Style notes").

use std::collections::{BTreeSet, VecDeque};

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic::{self as scene_proto, LabelKind, StyleNoteKind};

use crate::check::{CheckedScene, ResolvedLabelKind};
use crate::coords::{Direction, FloatBox, GridBox, GridPoint, Turn};
use crate::input::{DeviceKind, PartKind, PortRole, SourceSpan, WireStep};
use crate::wire::Segment;

/// Fixed character width in grid steps used by `TEXT_OVERFLOW` and provisional
/// text bounds so no check depends on a font. At `0.3` steps per character, a
/// 4-step device text room comfortably holds up to 13 characters per line.
pub const CHAR_WIDTH_GRID: f64 = 0.3;

/// Provisional height of one line of schematic text in grid steps.
pub const TEXT_LINE_HEIGHT_GRID: f64 = 0.75;

/// Horizontal padding (in grid steps) between a symbol's box edge and its
/// provisional part text block.
const PART_TEXT_PAD_GRID: f64 = 0.2;

/// Offset (in grid steps) separating a net label's provisional text box from
/// its attachment coordinate so the wire or pin it sits on does not trigger
/// `TEXT_OVER_WIRE`.
const LABEL_TEXT_PAD_GRID: f64 = 0.25;

/// Maximum clear orthogonal route length (in grid steps) at which a signal pin
/// connected only by label to another piece of its net triggers a
/// `SIGNAL_LABEL` note.
pub const SHORT_SIGNAL_LABEL_DISTANCE: i32 = 12;

/// Upper bound on candidate track-slice removals evaluated per wire in
/// `REDUNDANT_TRACK` checks so pathological wires remain fast.
const MAX_REDUNDANT_CANDIDATES: usize = 256;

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

/// Computes the deterministic provisional bounding box of each non-empty line of
/// part text inside `text_room`, anchored beside `part_box` (left-aligned when
/// `text_room` is to the right of `part_box`, right-aligned when to the left,
/// and horizontally centered when above or below).
///
/// Both `TEXT_OVER_WIRE` and `TEXT_OVERFLOW` read these exact per-line boxes,
/// and the SVG renderer shares the same placement.
pub fn part_text_line_bounds(
    part_box: GridBox,
    text_room: GridBox,
    lines: &[&str],
) -> Vec<FloatBox> {
    let non_empty: Vec<&str> = lines.iter().copied().filter(|s| !s.is_empty()).collect();
    if non_empty.is_empty() {
        return Vec::new();
    }

    let text_h = (non_empty.len() as f64) * TEXT_LINE_HEIGHT_GRID;
    let cy = (f64::from(text_room.min_y) + f64::from(text_room.max_y)) * 0.5;
    let top_y = cy - text_h * 0.5;

    let mut boxes = Vec::with_capacity(non_empty.len());
    for (i, line) in non_empty.iter().enumerate() {
        let line_w = (line.chars().count() as f64) * CHAR_WIDTH_GRID;
        let min_y = top_y + (i as f64) * TEXT_LINE_HEIGHT_GRID;
        let max_y = min_y + TEXT_LINE_HEIGHT_GRID;
        let (min_x, max_x) = if text_room.min_x >= part_box.max_x {
            // Text room is to the right of the symbol: left-align near the symbol.
            let x0 = f64::from(text_room.min_x) + PART_TEXT_PAD_GRID;
            (x0, x0 + line_w)
        } else if text_room.max_x <= part_box.min_x {
            // Text room is to the left of the symbol: right-align near the symbol.
            let x1 = f64::from(text_room.max_x) - PART_TEXT_PAD_GRID;
            (x1 - line_w, x1)
        } else {
            // Text room is above/below (or overlapping x): center horizontally.
            let cx = (f64::from(text_room.min_x) + f64::from(text_room.max_x)) * 0.5;
            (cx - line_w * 0.5, cx + line_w * 0.5)
        };
        boxes.push(FloatBox::new(min_x, min_y, max_x, max_y));
    }
    boxes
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

/// Computes the deterministic provisional bounding box of a net, supply, or
/// ground label at `at` with outward direction `side`.
///
/// For `LabelKind::SUPPLY` or `LabelKind::GROUND` with `elbow == true`,
/// `elbow_dir` gives the horizontal pin direction (`Left` or `Right`) that the
/// short elbow extends along before turning upright.
pub fn label_text_bounds(
    at: GridPoint,
    net: &str,
    kind: LabelKind,
    side: Direction,
    elbow_dir: Option<Direction>,
    elbow: bool,
) -> FloatBox {
    let ax = f64::from(at.x);
    let ay = f64::from(at.y);
    let text_w = ((net.chars().count() as f64) * CHAR_WIDTH_GRID).max(CHAR_WIDTH_GRID);
    let half_h = TEXT_LINE_HEIGHT_GRID * 0.5;

    match kind {
        LabelKind::SUPPLY => {
            let elbow_dx = if elbow {
                match elbow_dir {
                    Some(Direction::Left) => -1.0,
                    _ => 1.0,
                }
            } else {
                0.0
            };
            let cx = ax + elbow_dx;
            let half_w = text_w.max(1.0) * 0.5;
            FloatBox::new(cx - half_w, ay - 1.35, cx + half_w, ay - 0.35)
        }
        LabelKind::GROUND => {
            let elbow_dx = if elbow {
                match elbow_dir {
                    Some(Direction::Left) => -1.0,
                    _ => 1.0,
                }
            } else {
                0.0
            };
            let cx = ax + elbow_dx;
            let half_w = text_w.max(1.0) * 0.5;
            FloatBox::new(cx - half_w, ay + 0.35, cx + half_w, ay + 1.35)
        }
        LabelKind::NET | LabelKind::LABEL_KIND_UNSPECIFIED => match side {
            Direction::Right => FloatBox::new(
                ax + LABEL_TEXT_PAD_GRID,
                ay - half_h,
                ax + LABEL_TEXT_PAD_GRID + text_w,
                ay + half_h,
            ),
            Direction::Left => FloatBox::new(
                ax - LABEL_TEXT_PAD_GRID - text_w,
                ay - half_h,
                ax - LABEL_TEXT_PAD_GRID,
                ay + half_h,
            ),
            Direction::Up => FloatBox::new(
                ax - text_w * 0.5,
                ay - 0.75 - half_h,
                ax + text_w * 0.5,
                ay - 0.75 + half_h,
            ),
            Direction::Down => FloatBox::new(
                ax - text_w * 0.5,
                ay + 0.75 - half_h,
                ax + text_w * 0.5,
                ay + 0.75 + half_h,
            ),
        },
    }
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

/// Current runs down the page: no upside-down MOSFET, no supply label at a
/// down-pointing pin, and no ground label at an up-pointing pin.
fn check_current_flow(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let is_mos = matches!(
            part.kind,
            PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos)
        );
        if is_mos && part.transform.turn == Turn::D180 {
            notes.push(make_note(
                StyleNoteKind::CURRENT_FLOW,
                format!(
                    "MOSFET `{}` is turned upside down (`turn = 180`): current should run down the page",
                    part.name
                ),
                scene.input.parts[idx].source,
            ));
        }
    }

    for label in &scene.labels {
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
            if l.net != label.net {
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

/// Label or part text lying over a wire, using the shared per-line provisional
/// text bounding boxes ([`part_text_line_bounds`], [`label_text_bounds`]).
fn check_text_over_wire(scene: &CheckedScene<'_>, notes: &mut Vec<scene_proto::StyleNote>) {
    for (idx, part) in scene.parts.iter().enumerate() {
        let part_in = &scene.input.parts[idx];
        let lines = part_text_lines(
            part_in.name.as_str(),
            part_in.device_class.as_str(),
            part_in.size_text.as_str(),
            part_in.child_module.as_str(),
        );
        let line_boxes = part_text_line_bounds(part.box_world, part.text_room_world, &lines);
        if line_boxes.is_empty() {
            continue;
        }
        let mut hit_wire = None;
        for w in &scene.wires {
            if w.segments
                .iter()
                .any(|s| line_boxes.iter().any(|b| b.intersects_segment(s.a, s.b)))
            {
                hit_wire = Some(w.net.as_str());
                break;
            }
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
/// per-line provisional bounds ([`part_text_line_bounds`]) used by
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
        let entries: Vec<(&str, &str)> = [
            ("name", part_in.name.as_str()),
            ("device_class", part_in.device_class.as_str()),
            ("size", part_in.size_text.as_str()),
            ("module", part_in.child_module.as_str()),
        ]
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .collect();
        let texts: Vec<&str> = entries.iter().map(|(_, text)| *text).collect();
        let line_boxes = part_text_line_bounds(part.box_world, room, &texts);

        for ((role, text), lb) in entries.into_iter().zip(line_boxes) {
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
