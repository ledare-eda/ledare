// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Post-cut exact final-root orthogonal-split KCL pruning for diagonal
//! cross-sections.
//!
//! Certifies a diagonal candidate `(x0, y0) -> (x1, y1)` against actually
//! emitted full-chord root-clean `Span::Axis` sections along a single strictly
//! collinear split line (`x = x_s` or `y = y_s`) plus the diagonal box's
//! opposite boundary chords (strictly collinear or source-free single-cell
//! coboundary chords staying inside the box on their inward side), computing
//! the exact vertical and horizontal separating intervals `[L_max, R_min]` in
//! a single pass over a static 2D BVH of all sourced/merged final electrical
//! roots (`SourcedTree`) and verifying exact corner containment so no cell in
//! the difference region touches an ambiguous exterior quadrant. Bounded by
//! orientation- and reflection-invariant piece-level cardinality pre-checks,
//! completely isolated from `DiagonalBudget`.

use std::collections::HashMap;

use geometry::Rect;

use super::coords::{CoordSpace, ExactCoord, LineKey, LocalDiagLine};
use super::discovery::DiagonalCut;
use super::finalize::{OutsideSide, cell_outside_box_side, spec_side_of_diagonal};
use super::ortho::{
    CleanChordMeta, RootGraph, axis_chord_reported_length, line_key_from_local_int,
};
use super::pruning::MAX_PRUNE_INDEX_FACES;
use super::quadtree::PieceFeatures;
use super::{Axis, MOST_RAW_DIAGONALS, Mesh, SpecialNode};
use crate::Raised;
use crate::exact::{next_up_pos, sign_side_doubled};

/// Piece-level diagonal-count gate for orthogonal-split pruning.
const MAX_SPLIT_PRUNED_DIAGONALS: usize = MOST_RAW_DIAGONALS;

/// Piece-level sourced/merged root-count gate for building `SourcedTree`.
const MAX_SPLIT_SOURCED_ROOTS: usize = 32_768;

/// Piece-level clean axis-chord count gate for orthogonal-split indexing.
const MAX_SPLIT_CLEAN_CHORDS: usize = MAX_PRUNE_INDEX_FACES;

/// Per-diagonal cap on merged-root member (cell + pin) inspections during
/// `SourcedTree` window classification; exceeding it declines optional pruning
/// in `O(1)` while remaining orientation- and reflection-invariant.
const MAX_SPLIT_MEMBER_VISITS: usize = 4_096;

/// Per-candidate-probe cap on range-filtered strip-BVH visits and chord merges
/// during orthogonal-split certification, keeping optional pruning sublinear
/// with zero whole-line caching and `D_4`-invariant budget behavior.
const MAX_SPLIT_PROBE_VISITS: usize = 4_096;

fn cutset_fits_u128(w: u128, factor: f64, diag_len: f64) -> bool {
    if !factor.is_finite() || factor < 1.0 || !diag_len.is_finite() || diag_len <= 0.0 {
        return false;
    }
    if w == 0 {
        return true;
    }
    let w_f = if w <= (1u128 << 53) {
        w as f64
    } else {
        let f = w as f64;
        if !f.is_finite() {
            return false;
        }
        let up = if (f as u128) < w { next_up_pos(f) } else { f };
        next_up_pos(up)
    };
    let scaled = if factor == 1.0 {
        w_f
    } else {
        next_up_pos(w_f * factor)
    };
    scaled <= diag_len
}

fn box_union_f64(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn spans_from_boxes(
    local_box: [f64; 4],
    exact_box: Option<[ExactCoord; 4]>,
) -> ((LineKey, LineKey), (LineKey, LineKey)) {
    if let Some(eb) = exact_box {
        (
            (LineKey::Exact(eb[0]), LineKey::Exact(eb[2])),
            (LineKey::Exact(eb[1]), LineKey::Exact(eb[3])),
        )
    } else {
        (
            (
                LineKey::from_f64(local_box[0]),
                LineKey::from_f64(local_box[2]),
            ),
            (
                LineKey::from_f64(local_box[1]),
                LineKey::from_f64(local_box[3]),
            ),
        )
    }
}

struct SourcedRoot {
    local_box: [f64; 4],
    span_x: (LineKey, LineKey),
    span_y: (LineKey, LineKey),
    special_idx: Option<usize>,
    single_cell: usize,
    any_pin: bool,
}

struct SourcedTreeNode {
    bbox: [f64; 4],
    span_x: (LineKey, LineKey),
    span_y: (LineKey, LineKey),
    any_pin: bool,
    left: usize,
    right: usize,
    item: usize,
}

struct SourcedTree {
    roots: Vec<SourcedRoot>,
    nodes: Vec<SourcedTreeNode>,
}

impl SourcedTree {
    fn build(mesh: &Mesh, graph: &RootGraph, specials: &[SpecialNode]) -> Option<Self> {
        let mut special_by_local: HashMap<usize, usize> = HashMap::with_capacity(specials.len());
        for (si, spec) in specials.iter().enumerate() {
            if let Some(&local_r) = graph.global_to_local.get(&spec.root) {
                special_by_local.insert(local_r, si);
            }
        }
        let mut first_cell = vec![usize::MAX; graph.num_roots];
        for (c, &u) in graph.cell_root.iter().enumerate() {
            if first_cell[u] == usize::MAX {
                first_cell[u] = c;
            }
        }
        let mut roots = Vec::new();
        for (u, &c) in first_cell.iter().enumerate() {
            let special_opt = special_by_local.get(&u).copied();
            if !graph.sourced[u] && special_opt.is_none() {
                continue;
            }
            if roots.len() >= MAX_SPLIT_SOURCED_ROOTS {
                return None;
            }
            if let Some(si) = special_opt {
                let spec = &specials[si];
                let (span_x, span_y) = spans_from_boxes(spec.local_box, spec.exact_box);
                roots.push(SourcedRoot {
                    local_box: spec.local_box,
                    span_x,
                    span_y,
                    special_idx: Some(si),
                    single_cell: 0,
                    any_pin: !spec.pins.is_empty(),
                });
            } else {
                let local_box = mesh.local_cells[c].local_f64_box(&mesh.space);
                let exact_box = mesh.local_cells[c].exact_bounds(&mesh.space);
                let (span_x, span_y) = spans_from_boxes(local_box, exact_box);
                roots.push(SourcedRoot {
                    local_box,
                    span_x,
                    span_y,
                    special_idx: None,
                    single_cell: c,
                    any_pin: false,
                });
            }
        }
        let mut order: Vec<usize> = (0..roots.len()).collect();
        let mut nodes = Vec::with_capacity(roots.len().saturating_mul(2));
        if !order.is_empty() {
            Self::build_slice(&roots, &mut order, &mut nodes, 0);
        }
        Some(Self { roots, nodes })
    }

    fn build_slice(
        roots: &[SourcedRoot],
        order: &mut [usize],
        nodes: &mut Vec<SourcedTreeNode>,
        depth: usize,
    ) -> usize {
        if order.len() == 1 {
            let item = order[0];
            let r = &roots[item];
            let idx = nodes.len();
            nodes.push(SourcedTreeNode {
                bbox: r.local_box,
                span_x: r.span_x,
                span_y: r.span_y,
                any_pin: r.any_pin,
                left: 0,
                right: 0,
                item,
            });
            return idx;
        }
        let first = &roots[order[0]];
        let mut bbox = first.local_box;
        let mut span_x = first.span_x;
        let mut span_y = first.span_y;
        let mut any_pin = first.any_pin;
        let (mut min_cx, mut max_cx) = (bbox[0] + bbox[2], bbox[0] + bbox[2]);
        let (mut min_cy, mut max_cy) = (bbox[1] + bbox[3], bbox[1] + bbox[3]);
        for &k in &order[1..] {
            let r = &roots[k];
            bbox = box_union_f64(&bbox, &r.local_box);
            span_x.0 = span_x.0.min(r.span_x.0);
            span_x.1 = span_x.1.max(r.span_x.1);
            span_y.0 = span_y.0.min(r.span_y.0);
            span_y.1 = span_y.1.max(r.span_y.1);
            any_pin |= r.any_pin;
            let cx = r.local_box[0] + r.local_box[2];
            let cy = r.local_box[1] + r.local_box[3];
            min_cx = min_cx.min(cx);
            max_cx = max_cx.max(cx);
            min_cy = min_cy.min(cy);
            max_cy = max_cy.max(cy);
        }
        let sx = max_cx - min_cx;
        let sy = max_cy - min_cy;
        let split_x = if sx != sy {
            sx > sy
        } else {
            depth.is_multiple_of(2)
        };
        let mid = order.len() / 2;
        order.select_nth_unstable_by(mid, |&a, &b| {
            let (ba, bb) = (roots[a].local_box, roots[b].local_box);
            let ka = if split_x {
                ba[0] + ba[2]
            } else {
                ba[1] + ba[3]
            };
            let kb = if split_x {
                bb[0] + bb[2]
            } else {
                bb[1] + bb[3]
            };
            ka.total_cmp(&kb)
        });
        let idx = nodes.len();
        nodes.push(SourcedTreeNode {
            bbox,
            span_x,
            span_y,
            any_pin,
            left: 0,
            right: 0,
            item: usize::MAX,
        });
        let (l, r) = order.split_at_mut(mid);
        let left = Self::build_slice(roots, l, nodes, depth + 1);
        let right = Self::build_slice(roots, r, nodes, depth + 1);
        nodes[idx].left = left;
        nodes[idx].right = right;
        idx
    }
}

fn line_key_window_to_local_ints(
    a: LineKey,
    b: LineKey,
    trans_is_x: bool,
    space: &CoordSpace,
) -> (i128, i128) {
    match (a, b) {
        (LineKey::Exact(ea), LineKey::Exact(eb)) => {
            let lo = ea.num.div_euclid(ea.den);
            let hi = -((-eb.num).div_euclid(eb.den));
            (lo, hi)
        }
        (LineKey::Float(ba), LineKey::Float(bb)) => {
            let span = if trans_is_x {
                space.width
            } else {
                space.height
            };
            let half = (span as f64) * 0.5;
            let pad = ((span as f64) * 4.0 * f64::EPSILON).ceil() as i128 + 2;
            let fa = f64::from_bits(ba) + half;
            let fb = f64::from_bits(bb) + half;
            let lo = if fa.is_finite() && fa.abs() < (1i128 << 100) as f64 {
                (fa.floor() as i128).saturating_sub(pad)
            } else {
                i128::MIN / 2
            };
            let hi = if fb.is_finite() && fb.abs() < (1i128 << 100) as f64 {
                (fb.ceil() as i128).saturating_add(pad)
            } else {
                i128::MAX / 2
            };
            (lo, hi)
        }
        _ => (i128::MIN / 2, i128::MAX / 2),
    }
}

/// Queries every maximal interior chord along `at` overlapping `(a, b)` via a
/// range-filtered closed-window `StripBvh` traversal under `probe_steps_left`,
/// requiring every such chord to lie wholly inside `[tight_lo, tight_hi]` and
/// be an emitted full-chord root-clean `Span::Axis` section.
#[allow(clippy::too_many_arguments)]
fn query_clean_contained_window(
    axis: Axis,
    at: LineKey,
    a: LineKey,
    b: LineKey,
    tight_lo: LineKey,
    tight_hi: LineKey,
    mesh: &Mesh,
    features: &PieceFeatures,
    full_clean: &HashMap<(LineKey, i128, i128), CleanChordMeta>,
    probe_steps_left: &mut usize,
) -> Option<(u128, usize, CleanChordMeta)> {
    if a >= b {
        return Some((0, 0, CleanChordMeta::collinear(at)));
    }
    let trans_is_x = axis == Axis::Y;
    let (win_lo, win_hi) = line_key_window_to_local_ints(a, b, trans_is_x, &mesh.space);
    let mut take = |n: usize| -> Result<(), Raised> {
        if n > *probe_steps_left {
            *probe_steps_left = 0;
            Err(Raised::Memory(String::new()))
        } else {
            *probe_steps_left -= n;
            Ok(())
        }
    };
    let raw = match (axis, at) {
        (Axis::X, LineKey::Exact(c)) => features
            .h_bvh
            .interior_chords_closed_window_x_exact_budgeted(c, win_lo, win_hi, &mut take),
        (Axis::Y, LineKey::Exact(c)) => features
            .v_bvh
            .interior_chords_closed_window_y_exact_budgeted(c, win_lo, win_hi, &mut take),
        (Axis::X, LineKey::Float(bits)) => {
            features.h_bvh.interior_chords_closed_window_x_f64_budgeted(
                f64::from_bits(bits),
                win_lo,
                win_hi,
                &mesh.space,
                &mut take,
            )
        }
        (Axis::Y, LineKey::Float(bits)) => {
            features.v_bvh.interior_chords_closed_window_y_f64_budgeted(
                f64::from_bits(bits),
                win_lo,
                win_hi,
                &mesh.space,
                &mut take,
            )
        }
    }
    .ok()?;
    let mut total_w = 0u128;
    let mut count = 0usize;
    let mut out = CleanChordMeta::collinear(at);
    for (lo_int, hi_int) in raw {
        let lo_key = line_key_from_local_int(lo_int, trans_is_x, &mesh.space);
        let hi_key = line_key_from_local_int(hi_int, trans_is_x, &mesh.space);
        if hi_key <= a || lo_key >= b {
            continue;
        }
        if lo_key < tight_lo || hi_key > tight_hi {
            return None;
        }
        let rep_len = axis_chord_reported_length(lo_int, hi_int);
        if !rep_len.is_finite()
            || rep_len <= 0.0
            || rep_len.fract() != 0.0
            || rep_len >= (1u128 << 100) as f64
        {
            return None;
        }
        let &meta = full_clean.get(&(at, lo_int, hi_int))?;
        total_w = total_w.checked_add(rep_len as u128)?;
        out.body.0 = out.body.0.min(meta.body.0);
        out.body.1 = out.body.1.max(meta.body.1);
        if lo_key == tight_lo {
            out.at_lo = meta.at_lo;
        }
        if hi_key == tight_hi {
            out.at_hi = meta.at_hi;
        }
        count += 1;
    }
    Some((total_w, count, out))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeafSide {
    Outside,
    Side(i8),
    Impossible,
}

/// Exact `O(1)` side classification for a pin-free `SourcedRoot` whose bbox
/// overlaps `B = [x0, x1] × [y0, y1]`, crosses at most one unambiguous exterior
/// half-plane, is guaranteed to have a cell inside `B` (one axis wholly inside
/// `B`), and lies strictly on one side of the diagonal line.
fn leaf_unambiguous_side(
    sr: &SourcedRoot,
    box_keys: [LineKey; 4],
    line: &LocalDiagLine,
    rising: bool,
) -> Option<i8> {
    if sr.any_pin {
        return None;
    }
    let [x0, y0, x1, y1] = box_keys;
    if rising {
        if sr.span_x.1 <= x1
            && sr.span_y.0 >= y0
            && (sr.span_x.0 >= x0 || sr.span_y.1 <= y1)
            && line.box_strictly_low(&sr.local_box)
        {
            return Some(-1);
        }
        if sr.span_x.0 >= x0
            && sr.span_y.1 <= y1
            && (sr.span_x.1 <= x1 || sr.span_y.0 >= y0)
            && line.box_strictly_high(&sr.local_box)
        {
            return Some(1);
        }
    } else {
        if sr.span_x.1 <= x1
            && sr.span_y.1 <= y1
            && (sr.span_x.0 >= x0 || sr.span_y.0 >= y0)
            && line.box_strictly_low(&sr.local_box)
        {
            return Some(-1);
        }
        if sr.span_x.0 >= x0
            && sr.span_y.0 >= y0
            && (sr.span_x.1 <= x1 || sr.span_y.1 <= y1)
            && line.box_strictly_high(&sr.local_box)
        {
            return Some(1);
        }
    }
    None
}

fn classify_sourced_leaf(
    sr: &SourcedRoot,
    mesh: &Mesh,
    diag: &DiagonalCut,
    b_rect: &Rect,
    specials: &[SpecialNode],
    member_budget: &mut usize,
) -> LeafSide {
    if let Some(si) = sr.special_idx {
        let spec = &specials[si];
        let cost = spec.cells.len().saturating_add(spec.pins.len()).max(1);
        if cost > *member_budget {
            return LeafSide::Impossible;
        }
        *member_budget -= cost;
        let (mut in_box, mut has_low_ext, mut has_high_ext) = (false, false, false);
        for &c in &spec.cells {
            if mesh.local_cells[c].overlaps_world_rect(b_rect, &mesh.space) {
                in_box = true;
            } else {
                match cell_outside_box_side(mesh, c, diag) {
                    OutsideSide::Ambiguous => return LeafSide::Impossible,
                    OutsideSide::Low => has_low_ext = true,
                    OutsideSide::High => has_high_ext = true,
                }
            }
        }
        if !in_box {
            return LeafSide::Outside;
        }
        let (mut has_low_pin, mut has_high_pin) = (false, false);
        for &(px2, py2) in &spec.pins {
            let s = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
            if s < 0 {
                has_low_pin = true;
            } else if s > 0 {
                has_high_pin = true;
            }
        }
        if has_low_pin && has_high_pin {
            return LeafSide::Impossible;
        }
        let target = if has_low_pin {
            if has_high_ext {
                return LeafSide::Impossible;
            }
            -1
        } else if has_high_pin {
            if has_low_ext {
                return LeafSide::Impossible;
            }
            1
        } else if has_low_ext && has_high_ext {
            return LeafSide::Impossible;
        } else if has_low_ext {
            -1
        } else if has_high_ext {
            1
        } else {
            let s = spec_side_of_diagonal(spec, diag, mesh);
            if s == 0 {
                return LeafSide::Impossible;
            }
            s
        };
        LeafSide::Side(target)
    } else {
        if *member_budget == 0 {
            return LeafSide::Impossible;
        }
        *member_budget -= 1;
        if !mesh.local_cells[sr.single_cell].overlaps_world_rect(b_rect, &mesh.space) {
            return LeafSide::Outside;
        }
        let s = mesh.local_cells[sr.single_cell].side_of_diagonal(
            diag.x0,
            diag.y0,
            diag.x1,
            diag.y1,
            diag.rising,
            &mesh.space,
        );
        if s == 0 {
            LeafSide::Impossible
        } else {
            LeafSide::Side(s)
        }
    }
}

struct SplitWindows {
    x_lo: LineKey,
    x_hi: LineKey,
    y_lo: LineKey,
    y_hi: LineKey,
}

impl SplitWindows {
    fn update_side(
        &mut self,
        target: i8,
        span_x: (LineKey, LineKey),
        span_y: (LineKey, LineKey),
        rising: bool,
    ) {
        if target < 0 {
            self.x_lo = self.x_lo.max(span_x.1);
            if rising {
                self.y_hi = self.y_hi.min(span_y.0);
            } else {
                self.y_lo = self.y_lo.max(span_y.1);
            }
        } else {
            self.x_hi = self.x_hi.min(span_x.0);
            if rising {
                self.y_lo = self.y_lo.max(span_y.1);
            } else {
                self.y_hi = self.y_hi.min(span_y.0);
            }
        }
    }

    fn both_empty(&self) -> bool {
        self.x_lo > self.x_hi && self.y_lo > self.y_hi
    }
}

/// Computes the exact separating split intervals `[x_lo, x_hi]` and
/// `[y_lo, y_hi]` across all sourced/merged roots overlapping `b_rect` in a
/// single BVH pass.
#[allow(clippy::too_many_arguments)]
fn compute_split_windows(
    tree: &SourcedTree,
    mesh: &Mesh,
    diag: &DiagonalCut,
    b_rect: &Rect,
    line: &LocalDiagLine,
    specials: &[SpecialNode],
    box_keys: [LineKey; 4],
) -> Option<SplitWindows> {
    let mut win = SplitWindows {
        x_lo: box_keys[0],
        x_hi: box_keys[2],
        y_lo: box_keys[1],
        y_hi: box_keys[3],
    };
    if tree.nodes.is_empty() {
        return Some(win);
    }
    let mut member_budget = MAX_SPLIT_MEMBER_VISITS;
    let mut stack = Vec::with_capacity(64);
    stack.push(0usize);
    while let Some(idx) = stack.pop() {
        let node = &tree.nodes[idx];
        if !(node.span_x.0 < box_keys[2]
            && box_keys[0] < node.span_x.1
            && node.span_y.0 < box_keys[3]
            && box_keys[1] < node.span_y.1)
        {
            continue;
        }
        let wholly_in_b = box_keys[0] <= node.span_x.0
            && node.span_x.1 <= box_keys[2]
            && box_keys[1] <= node.span_y.0
            && node.span_y.1 <= box_keys[3];
        if !node.any_pin && wholly_in_b {
            if line.box_strictly_low(&node.bbox) {
                win.update_side(-1, node.span_x, node.span_y, diag.rising);
                if win.both_empty() {
                    return None;
                }
                continue;
            }
            if line.box_strictly_high(&node.bbox) {
                win.update_side(1, node.span_x, node.span_y, diag.rising);
                if win.both_empty() {
                    return None;
                }
                continue;
            }
        }
        if node.item != usize::MAX {
            let sr = &tree.roots[node.item];
            if let Some(target) = leaf_unambiguous_side(sr, box_keys, line, diag.rising) {
                if member_budget == 0 {
                    return None;
                }
                member_budget -= 1;
                win.update_side(target, sr.span_x, sr.span_y, diag.rising);
                if win.both_empty() {
                    return None;
                }
                continue;
            }
            match classify_sourced_leaf(sr, mesh, diag, b_rect, specials, &mut member_budget) {
                LeafSide::Outside => continue,
                LeafSide::Impossible => return None,
                LeafSide::Side(target) => {
                    win.update_side(target, sr.span_x, sr.span_y, diag.rising);
                    if win.both_empty() {
                        return None;
                    }
                }
            }
        } else {
            stack.push(node.right);
            stack.push(node.left);
        }
    }
    Some(win)
}

/// Verifies that no mesh cell overlapping `b_rect` near either diagonal
/// endpoint corner shares a face with an `OutsideSide::Ambiguous` outside cell
/// (SW/NE for a rising diagonal; NW/SE for a falling diagonal), which `D`
/// excludes from its initial face cutset.
fn corners_clean_for_split(
    mesh: &Mesh,
    graph: &RootGraph,
    diag: &DiagonalCut,
    b_rect: &Rect,
    box_keys: [LineKey; 4],
    corner_cands: &mut Vec<usize>,
) -> bool {
    let [x0_key, y0_key, x1_key, y1_key] = box_keys;
    let corners: [(LineKey, LineKey, bool, bool); 2] = if diag.rising {
        [(x0_key, y0_key, true, true), (x1_key, y1_key, false, false)]
    } else {
        [(x0_key, y1_key, true, false), (x1_key, y0_key, false, true)]
    };
    for (cx_key, cy_key, check_lo_x, check_lo_y) in corners {
        let (cx, cy) = (cx_key.to_local_f64(), cy_key.to_local_f64());
        let pad = (cx.abs().max(cy.abs()) * 1e-11).max(1e-9);
        let q = [cx - pad, cy - pad, cx + pad, cy + pad];
        corner_cands.clear();
        mesh.cell_bvh.collect_touching(&q, corner_cands);
        for &c in corner_cands.iter() {
            if !mesh.local_cells[c].overlaps_world_rect(b_rect, &mesh.space) {
                continue;
            }
            let local_box = mesh.local_cells[c].local_f64_box(&mesh.space);
            let exact_box = mesh.local_cells[c].exact_bounds(&mesh.space);
            let ((sx0, sx1), (sy0, sy1)) = spans_from_boxes(local_box, exact_box);
            let touches_corner = sx0 <= cx_key && cx_key <= sx1 && sy0 <= cy_key && cy_key <= sy1;
            if !touches_corner {
                continue;
            }
            let spills_x = if check_lo_x {
                sx0 < x0_key
            } else {
                sx1 > x1_key
            };
            let spills_y = if check_lo_y {
                sy0 < y0_key
            } else {
                sy1 > y1_key
            };
            if spills_x || spills_y {
                for &f in graph.cell_faces(c) {
                    let nb = if mesh.a[f] == c { mesh.b[f] } else { mesh.a[f] };
                    if !mesh.local_cells[nb].overlaps_world_rect(b_rect, &mesh.space)
                        && cell_outside_box_side(mesh, nb, diag) == OutsideSide::Ambiguous
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn symmetric_probe_indices(lo: usize, hi: usize) -> Vec<usize> {
    let count = hi - lo + 1;
    if count <= 16 {
        return (lo..=hi).collect();
    }
    let mut out = Vec::with_capacity(14);
    for i in lo..lo + 6 {
        out.push(i);
    }
    for i in (hi - 5)..=hi {
        out.push(i);
    }
    let m1 = lo + (count - 1) / 2;
    let m2 = lo + count / 2;
    if !out.contains(&m1) {
        out.push(m1);
    }
    if !out.contains(&m2) {
        out.push(m2);
    }
    out
}

/// Piece-level post-cut orthogonal-split pruner backed by `SourcedTree` and
/// lazily cached `LineChordIndex`es over emitted full-chord root-clean
/// sections.
pub(super) struct OrthoSplitPruner<'a> {
    mesh: &'a Mesh,
    features: &'a PieceFeatures,
    graph: &'a RootGraph,
    specials: &'a [SpecialNode],
    sourced_tree: SourcedTree,
    full_clean_x: &'a HashMap<(LineKey, i128, i128), CleanChordMeta>,
    full_clean_y: &'a HashMap<(LineKey, i128, i128), CleanChordMeta>,
    clean_x_lines: Vec<LineKey>,
    clean_y_lines: Vec<LineKey>,
    corner_cands: Vec<usize>,
    #[cfg(test)]
    total_probe_steps: usize,
}

impl<'a> OrthoSplitPruner<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn build(
        mesh: &'a Mesh,
        features: &'a PieceFeatures,
        graph: &'a RootGraph,
        specials: &'a [SpecialNode],
        full_clean_x: &'a HashMap<(LineKey, i128, i128), CleanChordMeta>,
        full_clean_y: &'a HashMap<(LineKey, i128, i128), CleanChordMeta>,
        piece_diagonals: usize,
    ) -> Option<Self> {
        if piece_diagonals == 0
            || piece_diagonals > MAX_SPLIT_PRUNED_DIAGONALS
            || full_clean_x.len().saturating_add(full_clean_y.len()) > MAX_SPLIT_CLEAN_CHORDS
        {
            return None;
        }
        let sourced_tree = SourcedTree::build(mesh, graph, specials)?;
        let mut clean_x_lines: Vec<LineKey> = full_clean_x.keys().map(|&(k, _, _)| k).collect();
        clean_x_lines.sort_unstable();
        clean_x_lines.dedup();
        let mut clean_y_lines: Vec<LineKey> = full_clean_y.keys().map(|&(k, _, _)| k).collect();
        clean_y_lines.sort_unstable();
        clean_y_lines.dedup();
        Some(Self {
            mesh,
            features,
            graph,
            specials,
            sourced_tree,
            full_clean_x,
            full_clean_y,
            clean_x_lines,
            clean_y_lines,
            corner_cands: Vec::new(),
            #[cfg(test)]
            total_probe_steps: 0,
        })
    }

    #[cfg(test)]
    pub(super) fn total_probe_steps(&self) -> usize {
        self.total_probe_steps
    }

    #[allow(clippy::too_many_arguments)]
    fn query_full(
        &mut self,
        axis: Axis,
        at: LineKey,
        a: LineKey,
        b: LineKey,
        tight_lo: LineKey,
        tight_hi: LineKey,
        probe_steps_left: &mut usize,
    ) -> Option<(u128, usize, CleanChordMeta)> {
        let full_clean = match axis {
            Axis::X => self.full_clean_x,
            Axis::Y => self.full_clean_y,
        };
        let before = *probe_steps_left;
        let res = query_clean_contained_window(
            axis,
            at,
            a,
            b,
            tight_lo,
            tight_hi,
            self.mesh,
            self.features,
            full_clean,
            probe_steps_left,
        );
        #[cfg(test)]
        {
            self.total_probe_steps += before - *probe_steps_left;
        }
        let _ = before;
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn query_boundary(
        &mut self,
        axis: Axis,
        at: LineKey,
        a: LineKey,
        b: LineKey,
        tight_lo: LineKey,
        tight_hi: LineKey,
        inward_limit: LineKey,
        check_inward_upper: bool,
        probe_steps_left: &mut usize,
    ) -> Option<(u128, usize)> {
        let (w, n, meta) = self.query_full(axis, at, a, b, tight_lo, tight_hi, probe_steps_left)?;
        if check_inward_upper {
            if meta.body.1 > inward_limit {
                return None;
            }
        } else if meta.body.0 < inward_limit {
            return None;
        }
        Some((w, n))
    }

    fn probe_vertical_window(
        &mut self,
        diag: &DiagonalCut,
        box_keys: [LineKey; 4],
        win_lo: LineKey,
        win_hi: LineKey,
        diag_len: f64,
        multi_factor: f64,
    ) -> bool {
        if win_lo > win_hi {
            return false;
        }
        let [x0_key, y0_key, x1_key, y1_key] = box_keys;
        let lo_v = self.clean_x_lines.partition_point(|&k| k < win_lo);
        let hi_end = self.clean_x_lines.partition_point(|&k| k <= win_hi);
        if lo_v >= hi_end {
            return false;
        }
        let probes: Vec<LineKey> = symmetric_probe_indices(lo_v, hi_end - 1)
            .into_iter()
            .map(|i| self.clean_x_lines[i])
            .collect();
        for x_s in probes {
            let mut probe_budget = MAX_SPLIT_PROBE_VISITS;
            let Some((w_v, n_v, v_st)) = self.query_full(
                Axis::X,
                x_s,
                y0_key,
                y1_key,
                y0_key,
                y1_key,
                &mut probe_budget,
            ) else {
                continue;
            };
            if v_st.body.0 < x0_key || v_st.body.1 > x1_key {
                continue;
            }
            // Expand each boundary search range across any cell straddling
            // `x_s` at `y0`/`y1` while keeping containment strictly on the
            // far side of that straddling cell, proving its `y0`/`y1` edge is
            // exterior `∂U` with zero leaking exits.
            let ((s_a, s_b, s_tlo, s_thi), (n_a, n_b, n_tlo, n_thi)) = if diag.rising {
                (
                    (x0_key, v_st.at_lo.1, x0_key, v_st.at_lo.0),
                    (v_st.at_hi.0, x1_key, v_st.at_hi.1, x1_key),
                )
            } else {
                (
                    (v_st.at_lo.0, x1_key, v_st.at_lo.1, x1_key),
                    (x0_key, v_st.at_hi.1, x0_key, v_st.at_hi.0),
                )
            };
            let Some((w_s, n_s)) = self.query_boundary(
                Axis::Y,
                y0_key,
                s_a,
                s_b,
                s_tlo,
                s_thi,
                y1_key,
                true,
                &mut probe_budget,
            ) else {
                continue;
            };
            let Some((w_n, n_n)) = self.query_boundary(
                Axis::Y,
                y1_key,
                n_a,
                n_b,
                n_tlo,
                n_thi,
                y0_key,
                false,
                &mut probe_budget,
            ) else {
                continue;
            };
            let total_n = n_v + n_s + n_n;
            if total_n == 0 {
                continue;
            }
            if let Some(total_w) = w_v.checked_add(w_s).and_then(|w| w.checked_add(w_n))
                && cutset_fits_u128(total_w, multi_factor, diag_len)
            {
                return true;
            }
        }
        false
    }

    fn probe_horizontal_window(
        &mut self,
        diag: &DiagonalCut,
        box_keys: [LineKey; 4],
        win_lo: LineKey,
        win_hi: LineKey,
        diag_len: f64,
        multi_factor: f64,
    ) -> bool {
        if win_lo > win_hi {
            return false;
        }
        let [x0_key, y0_key, x1_key, y1_key] = box_keys;
        let lo_h = self.clean_y_lines.partition_point(|&k| k < win_lo);
        let hi_end = self.clean_y_lines.partition_point(|&k| k <= win_hi);
        if lo_h >= hi_end {
            return false;
        }
        let probes: Vec<LineKey> = symmetric_probe_indices(lo_h, hi_end - 1)
            .into_iter()
            .map(|i| self.clean_y_lines[i])
            .collect();
        for y_s in probes {
            let mut probe_budget = MAX_SPLIT_PROBE_VISITS;
            let Some((w_h, n_h, h_st)) = self.query_full(
                Axis::Y,
                y_s,
                x0_key,
                x1_key,
                x0_key,
                x1_key,
                &mut probe_budget,
            ) else {
                continue;
            };
            if h_st.body.0 < y0_key || h_st.body.1 > y1_key {
                continue;
            }
            let ((w_a, w_b, w_tlo, w_thi), (e_a, e_b, e_tlo, e_thi)) = if diag.rising {
                (
                    (y0_key, h_st.at_lo.1, y0_key, h_st.at_lo.0),
                    (h_st.at_hi.0, y1_key, h_st.at_hi.1, y1_key),
                )
            } else {
                (
                    (h_st.at_lo.0, y1_key, h_st.at_lo.1, y1_key),
                    (y0_key, h_st.at_hi.1, y0_key, h_st.at_hi.0),
                )
            };
            let Some((w_w, n_w)) = self.query_boundary(
                Axis::X,
                x0_key,
                w_a,
                w_b,
                w_tlo,
                w_thi,
                x1_key,
                true,
                &mut probe_budget,
            ) else {
                continue;
            };
            let Some((w_e, n_e)) = self.query_boundary(
                Axis::X,
                x1_key,
                e_a,
                e_b,
                e_tlo,
                e_thi,
                x0_key,
                false,
                &mut probe_budget,
            ) else {
                continue;
            };
            let total_n = n_h + n_w + n_e;
            if total_n == 0 {
                continue;
            }
            if let Some(total_w) = w_h.checked_add(w_w).and_then(|w| w.checked_add(w_e))
                && cutset_fits_u128(total_w, multi_factor, diag_len)
            {
                return true;
            }
        }
        false
    }

    /// Returns `true` iff `diag` is certified by an exact source-free
    /// orthogonal-split KCL cutset of emitted full-chord root-clean
    /// `Span::Axis` sections.
    pub(super) fn prunes(
        &mut self,
        diag: &DiagonalCut,
        b_rect: &Rect,
        line: &LocalDiagLine,
        diag_len: f64,
        multi_factor: f64,
    ) -> bool {
        let box_keys = [
            line_key_from_local_int(
                i128::from(b_rect.x0) - i128::from(self.mesh.space.origin.0),
                true,
                &self.mesh.space,
            ),
            line_key_from_local_int(
                i128::from(b_rect.y0) - i128::from(self.mesh.space.origin.1),
                false,
                &self.mesh.space,
            ),
            line_key_from_local_int(
                i128::from(b_rect.x1) - i128::from(self.mesh.space.origin.0),
                true,
                &self.mesh.space,
            ),
            line_key_from_local_int(
                i128::from(b_rect.y1) - i128::from(self.mesh.space.origin.1),
                false,
                &self.mesh.space,
            ),
        ];
        let Some(win) = compute_split_windows(
            &self.sourced_tree,
            self.mesh,
            diag,
            b_rect,
            line,
            self.specials,
            box_keys,
        ) else {
            return false;
        };
        if !corners_clean_for_split(
            self.mesh,
            self.graph,
            diag,
            b_rect,
            box_keys,
            &mut self.corner_cands,
        ) {
            return false;
        }
        if self.probe_vertical_window(diag, box_keys, win.x_lo, win.x_hi, diag_len, multi_factor) {
            return true;
        }
        self.probe_horizontal_window(diag, box_keys, win.y_lo, win.y_hi, diag_len, multi_factor)
    }
}
