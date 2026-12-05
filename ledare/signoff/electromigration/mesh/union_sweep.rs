// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Incremental `O((N + S) log N)` exact integer union sweep into pairwise-
//! disjoint maximal horizontal and vertical strips (`canonical_union_strips`,
//! `build_piece_union`), exact boundary segments `∂U`, exact 270° concave
//! corners, and canonical per-piece minimum feature width (`least_piece`,
//! `canonical_min_feature_nm`).

use std::collections::BTreeMap;

use geometry::Rect;

use super::DiagonalBudget;
use super::strip_bvh::sort_step_cost;
use crate::Raised;
use crate::exact::binary_search_steps;

#[derive(Clone, Copy)]
struct CoverNode {
    cover: u32,
    full: bool,
    any: bool,
    uncovered_runs: u32,
    left_uncovered: bool,
    right_uncovered: bool,
}

const UNCOVERED_NODE: CoverNode = CoverNode {
    cover: 0,
    full: false,
    any: false,
    uncovered_runs: 1,
    left_uncovered: true,
    right_uncovered: true,
};

#[inline]
fn pull_cover_node(tree: &mut [CoverNode], node: usize, l: usize, r: usize) {
    if tree[node].cover > 0 {
        tree[node].full = true;
        tree[node].any = true;
        tree[node].uncovered_runs = 0;
        tree[node].left_uncovered = false;
        tree[node].right_uncovered = false;
    } else if r - l == 1 {
        tree[node].full = false;
        tree[node].any = false;
        tree[node].uncovered_runs = 1;
        tree[node].left_uncovered = true;
        tree[node].right_uncovered = true;
    } else {
        let left = tree[node * 2];
        let right = tree[node * 2 + 1];
        tree[node].full = left.full && right.full;
        tree[node].any = left.any || right.any;
        tree[node].left_uncovered = left.left_uncovered;
        tree[node].right_uncovered = right.right_uncovered;
        tree[node].uncovered_runs = left.uncovered_runs + right.uncovered_runs
            - u32::from(left.right_uncovered && right.left_uncovered);
    }
}

fn cover_increment(
    tree: &mut [CoverNode],
    node: usize,
    l: usize,
    r: usize,
    ql: usize,
    qr: usize,
    delta: i32,
) {
    if ql <= l && r <= qr {
        if delta > 0 {
            tree[node].cover += 1;
        } else {
            tree[node].cover -= 1;
        }
        pull_cover_node(tree, node, l, r);
        return;
    }
    let mid = l + (r - l) / 2;
    if ql < mid {
        cover_increment(tree, node * 2, l, mid, ql, qr, delta);
    }
    if qr > mid {
        cover_increment(tree, node * 2 + 1, mid, r, ql, qr, delta);
    }
    pull_cover_node(tree, node, l, r);
}

fn cover_count_uncovered(
    tree: &[CoverNode],
    node: usize,
    l: usize,
    r: usize,
    ql: usize,
    qr: usize,
) -> (usize, bool, bool) {
    let cur = tree[node];
    if cur.full {
        return (0, false, false);
    }
    if !cur.any {
        return (1, true, true);
    }
    if ql <= l && r <= qr {
        return (
            cur.uncovered_runs as usize,
            cur.left_uncovered,
            cur.right_uncovered,
        );
    }
    let mid = l + (r - l) / 2;
    if qr <= mid {
        return cover_count_uncovered(tree, node * 2, l, mid, ql, qr);
    }
    if ql >= mid {
        return cover_count_uncovered(tree, node * 2 + 1, mid, r, ql, qr);
    }
    let (lr, ll, lr_edge) = cover_count_uncovered(tree, node * 2, l, mid, ql, qr);
    let (rr, rl_edge, rr_edge) = cover_count_uncovered(tree, node * 2 + 1, mid, r, ql, qr);
    let merged = lr + rr - usize::from(lr_edge && rl_edge);
    (merged, ll, rr_edge)
}

fn cover_collect_uncovered_range(
    tree: &[CoverNode],
    node: usize,
    l: usize,
    r: usize,
    ql: usize,
    qr: usize,
    out: &mut Vec<(usize, usize)>,
) {
    let cur = tree[node];
    if cur.full {
        return;
    }
    if !cur.any {
        let a = l.max(ql);
        let b = r.min(qr);
        if let Some(last) = out.last_mut()
            && last.1 == a
        {
            last.1 = b;
        } else {
            out.push((a, b));
        }
        return;
    }
    let mid = l + (r - l) / 2;
    if ql < mid {
        cover_collect_uncovered_range(tree, node * 2, l, mid, ql, qr, out);
    }
    if qr > mid {
        cover_collect_uncovered_range(tree, node * 2 + 1, mid, r, ql, qr, out);
    }
}

fn merge_sorted_intervals(events: &[(i64, i32, usize, usize)], out: &mut Vec<(usize, usize)>) {
    out.clear();
    for &(_, _, i0, i1) in events {
        if let Some(last) = out.last_mut()
            && i0 <= last.1
        {
            last.1 = last.1.max(i1);
        } else {
            out.push((i0, i1));
        }
    }
}

fn count_uncovered_intervals(tree: &[CoverNode], nx: usize, intervals: &[(usize, usize)]) -> usize {
    let mut total = 0usize;
    for &(u0, u1) in intervals {
        total = total.saturating_add(cover_count_uncovered(tree, 1, 0, nx, u0, u1).0);
    }
    total
}

fn collect_uncovered_intervals(
    tree: &[CoverNode],
    nx: usize,
    intervals: &[(usize, usize)],
    out: &mut Vec<(usize, usize)>,
) {
    for &(u0, u1) in intervals {
        cover_collect_uncovered_range(tree, 1, 0, nx, u0, u1, out);
    }
}

type SweepEvents = (Vec<i64>, Vec<(i64, i32, usize, usize)>);

fn build_sweep_events(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Option<SweepEvents>, Raised> {
    budget.take_steps(rects.len().saturating_mul(2))?;
    let mut ex: Vec<i64> = Vec::with_capacity(rects.len().saturating_mul(2));
    let mut non_empty = 0usize;
    for r in rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            non_empty += 1;
        }
    }
    if non_empty == 0 {
        return Ok(None);
    }
    budget.take_steps(sort_step_cost(ex.len()))?;
    ex.sort_unstable();
    ex.dedup();
    if ex.len() < 2 {
        return Ok(None);
    }
    let search_cost = 2 * binary_search_steps(ex.len());
    budget.take_steps(non_empty.saturating_mul(search_cost))?;
    let mut events: Vec<(i64, i32, usize, usize)> = Vec::with_capacity(non_empty.saturating_mul(2));
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        let i0 = ex.binary_search(&r.x0).expect("x0 in ex");
        let i1 = ex.binary_search(&r.x1).expect("x1 in ex");
        events.push((r.y0, 1, i0, i1));
        events.push((r.y1, -1, i0, i1));
    }
    // Sort by `y` ascending, `+1` before `-1` at equal `y`, and ascending
    // `(i0, i1)` within each sign so interval merging into pairwise-disjoint
    // non-adjacent query spans runs in a single linear pass.
    budget.take_steps(sort_step_cost(events.len()))?;
    events.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
    });
    Ok(Some((ex, events)))
}

fn apply_removed_runs(
    removed: &[(usize, usize)],
    y_cur: i64,
    ex: &[i64],
    active: &mut BTreeMap<usize, (usize, i64)>,
    strips: &mut Vec<Rect>,
) {
    for &(rl, rr) in removed {
        let (&a0, &(a1, y_start)) = active
            .range(..=rl)
            .next_back()
            .expect("removed interval lies in an active run");
        debug_assert!(a0 <= rl && rr <= a1);
        active.remove(&a0);
        if y_start < y_cur {
            strips.push(Rect {
                x0: ex[a0],
                y0: y_start,
                x1: ex[a1],
                y1: y_cur,
            });
        }
        if a0 < rl {
            active.insert(a0, (rl, y_cur));
        }
        if rr < a1 {
            active.insert(rr, (a1, y_cur));
        }
    }
}

fn apply_added_runs(
    added: &[(usize, usize)],
    y_cur: i64,
    ex: &[i64],
    active: &mut BTreeMap<usize, (usize, i64)>,
    strips: &mut Vec<Rect>,
) {
    for &(al, ar) in added {
        let mut new_l = al;
        let mut new_r = ar;
        if let Some((&prev_a0, &(prev_a1, prev_y))) = active.range(..al).next_back()
            && prev_a1 == al
        {
            active.remove(&prev_a0);
            if prev_y < y_cur {
                strips.push(Rect {
                    x0: ex[prev_a0],
                    y0: prev_y,
                    x1: ex[prev_a1],
                    y1: y_cur,
                });
            }
            new_l = prev_a0;
        }
        if let Some((next_a1, next_y)) = active.remove(&ar) {
            if next_y < y_cur {
                strips.push(Rect {
                    x0: ex[ar],
                    y0: next_y,
                    x1: ex[next_a1],
                    y1: y_cur,
                });
            }
            new_r = next_a1;
        }
        active.insert(new_l, (new_r, y_cur));
    }
}

#[allow(clippy::too_many_arguments)]
fn process_y_level(
    plus: &[(i64, i32, usize, usize)],
    minus: &[(i64, i32, usize, usize)],
    nx: usize,
    depth: usize,
    tree: &mut [CoverNode],
    q_plus: &mut Vec<(usize, usize)>,
    q_minus: &mut Vec<(usize, usize)>,
    added: &mut Vec<(usize, usize)>,
    removed: &mut Vec<(usize, usize)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    // Precharge the cost-calculation and interval-merge event scans (2x)
    // before touching any event on the level.
    let n_events = plus.len().saturating_add(minus.len());
    budget.take_steps(n_events.saturating_mul(2))?;
    let mut ev_pass_cost = 0usize;
    for &(_, _, i0, i1) in plus.iter().chain(minus) {
        let span = i1 - i0;
        let step = if span == nx {
            1
        } else if span == 1 {
            depth.saturating_add(1)
        } else {
            depth.saturating_mul(4)
        };
        ev_pass_cost = ev_pass_cost.saturating_add(step);
    }
    // Charge the baseline count + apply passes (2x) upfront; when uncovered
    // runs are present, charge the collection boundary pass (1x single-sided,
    // or 3x two-sided covering both collections plus undo/reapply) and
    // per-run interior traversal symmetrically before collecting.
    budget.take_steps(ev_pass_cost.saturating_mul(2))?;

    merge_sorted_intervals(plus, q_plus);
    merge_sorted_intervals(minus, q_minus);
    let added_runs = count_uncovered_intervals(tree, nx, q_plus);
    let run_unit = depth.saturating_mul(4);

    if minus.is_empty() {
        if added_runs > 0 {
            let extra = ev_pass_cost.saturating_add(added_runs.saturating_mul(run_unit));
            budget.take_steps(extra)?;
            collect_uncovered_intervals(tree, nx, q_plus, added);
        }
        for &(_, _, i0, i1) in plus {
            cover_increment(tree, 1, 0, nx, i0, i1, 1);
        }
        debug_assert_eq!(added.len(), added_runs);
        return Ok(());
    }
    if plus.is_empty() {
        for &(_, _, i0, i1) in minus {
            cover_increment(tree, 1, 0, nx, i0, i1, -1);
        }
        let removed_runs = count_uncovered_intervals(tree, nx, q_minus);
        if removed_runs > 0 {
            let extra = ev_pass_cost.saturating_add(removed_runs.saturating_mul(run_unit));
            budget.take_steps(extra)?;
            collect_uncovered_intervals(tree, nx, q_minus, removed);
        }
        debug_assert_eq!(removed.len(), removed_runs);
        return Ok(());
    }

    for &(_, _, i0, i1) in plus {
        cover_increment(tree, 1, 0, nx, i0, i1, 1);
    }
    for &(_, _, i0, i1) in minus {
        cover_increment(tree, 1, 0, nx, i0, i1, -1);
    }
    let removed_runs = count_uncovered_intervals(tree, nx, q_minus);
    let total_runs = added_runs.saturating_add(removed_runs);
    if total_runs > 0 {
        let extra = ev_pass_cost
            .saturating_mul(3)
            .saturating_add(total_runs.saturating_mul(run_unit));
        budget.take_steps(extra)?;
    }
    if removed_runs > 0 {
        collect_uncovered_intervals(tree, nx, q_minus, removed);
    }
    if added_runs > 0 {
        for &(_, _, i0, i1) in minus {
            cover_increment(tree, 1, 0, nx, i0, i1, 1);
        }
        for &(_, _, i0, i1) in plus {
            cover_increment(tree, 1, 0, nx, i0, i1, -1);
        }
        collect_uncovered_intervals(tree, nx, q_plus, added);
        for &(_, _, i0, i1) in plus {
            cover_increment(tree, 1, 0, nx, i0, i1, 1);
        }
        for &(_, _, i0, i1) in minus {
            cover_increment(tree, 1, 0, nx, i0, i1, -1);
        }
    }
    debug_assert_eq!(added.len(), added_runs);
    debug_assert_eq!(removed.len(), removed_runs);
    Ok(())
}

/// Computes the exact canonical horizontal trapezoidal decomposition of the
/// union of `rects` via a budgeted `O((N + S) log N)` incremental y-sweep.
/// At each distinct `y`, `+1` and `-1` intervals are merged into disjoint
/// query spans, exact uncovered-run counts are queried in `O(log N)` and
/// charged against `budget` before traversing or storing flipped runs, and
/// only affected runs in `active` are updated so buried shapes or persistent
/// comb teeth never rescan unchanged intervals.
pub(crate) fn canonical_union_strips(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Vec<Rect>, Raised> {
    let Some((ex, events)) = build_sweep_events(rects, budget)? else {
        return Ok(Vec::new());
    };
    let nx = ex.len() - 1;
    let tree_size = nx.saturating_mul(4).max(4);
    // Precharge cover-tree allocation plus the full level-grouping scan across
    // `events` before touching any event in the sweep loop.
    budget.take_steps(tree_size.saturating_add(events.len()))?;
    let depth = ((usize::BITS - nx.saturating_sub(1).leading_zeros()) as usize).max(1);
    let mut tree = vec![UNCOVERED_NODE; tree_size];
    // Disjoint, non-adjacent active maximal covered runs `a0 -> (a1, y_start)`.
    let mut active: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    let mut q_plus: Vec<(usize, usize)> = Vec::new();
    let mut q_minus: Vec<(usize, usize)> = Vec::new();
    let mut added: Vec<(usize, usize)> = Vec::new();
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut strips: Vec<Rect> = Vec::new();

    let mut idx = 0usize;
    while idx < events.len() {
        let y_cur = events[idx].0;
        let plus_start = idx;
        while idx < events.len() && events[idx].0 == y_cur && events[idx].1 > 0 {
            idx += 1;
        }
        let plus_end = idx;
        let minus_start = idx;
        while idx < events.len() && events[idx].0 == y_cur {
            idx += 1;
        }
        let minus_end = idx;
        added.clear();
        removed.clear();
        process_y_level(
            &events[plus_start..plus_end],
            &events[minus_start..minus_end],
            nx,
            depth,
            &mut tree,
            &mut q_plus,
            &mut q_minus,
            &mut added,
            &mut removed,
            budget,
        )?;
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        debug_assert!(removed.windows(2).all(|w| w[0].1 < w[1].0));
        debug_assert!(added.windows(2).all(|w| w[0].1 < w[1].0));
        apply_removed_runs(&removed, y_cur, &ex, &mut active, &mut strips);
        apply_added_runs(&added, y_cur, &ex, &mut active, &mut strips);
    }
    debug_assert!(active.is_empty());
    Ok(strips)
}

/// Canonical minimum orthogonal feature width of the exact integer union of
/// `rects`: the minimum over every maximal horizontal run's width and every
/// maximal vertical run's height. Invariant to splitting rectangles, adding
/// buried shapes, or small corner overlaps, used as the fallback mesh size when
/// a layer has no configured `min_width_nm` at or past `2^53` nm.
#[cfg(test)]
pub(crate) fn canonical_min_feature_nm(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Option<i128>, Raised> {
    let h_strips = canonical_union_strips(rects, budget)?;
    if h_strips.is_empty() {
        return Ok(None);
    }
    budget.take_steps(h_strips.len().saturating_mul(2))?;
    let min_h = h_strips
        .iter()
        .map(|r| i128::from(r.x1) - i128::from(r.x0))
        .min()
        .expect("non-empty h_strips");
    let transposed: Vec<Rect> = h_strips
        .iter()
        .map(|r| Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        })
        .collect();
    let v_strips = canonical_union_strips(&transposed, budget)?;
    budget.take_steps(v_strips.len())?;
    let min_v = v_strips
        .iter()
        .map(|r| i128::from(r.x1) - i128::from(r.x0))
        .min()
        .unwrap_or(min_h);
    Ok(Some(min_h.min(min_v)))
}

/// One maximal orthogonal boundary segment of `∂U`: at coordinate `at`,
/// spanning `[lo, hi]`, with metal on the positive side (`+x` or `+y`) iff
/// `positive_inside` is true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoundarySegment {
    pub(crate) at: i64,
    pub(crate) lo: i64,
    pub(crate) hi: i64,
    pub(crate) positive_inside: bool,
}

/// An exact 270° interior concave corner vertex of `∂U` in world nanometres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConcavePoint {
    pub(crate) x: i64,
    pub(crate) y: i64,
}

/// All four 270° concave corner families of `∂U`, each sorted by `(x, y)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PieceConcaveCorners {
    pub(crate) nw_out: Vec<ConcavePoint>,
    pub(crate) se_out: Vec<ConcavePoint>,
    pub(crate) sw_out: Vec<ConcavePoint>,
    pub(crate) ne_out: Vec<ConcavePoint>,
}

impl PieceConcaveCorners {
    pub(crate) fn all(&self) -> impl Iterator<Item = ConcavePoint> + '_ {
        self.nw_out
            .iter()
            .chain(&self.se_out)
            .chain(&self.sw_out)
            .chain(&self.ne_out)
            .copied()
    }
}

/// Exact canonical rectilinear union geometry of one connected metal piece:
/// maximal horizontal and vertical strips, exact union boundary segments `∂U`,
/// exact 270° concave corners, bounding box, and canonical minimum strip width
/// `least_piece`.
#[derive(Clone, Debug)]
pub(crate) struct PieceUnion {
    pub(crate) bound: Rect,
    pub(crate) h_strips: Vec<Rect>,
    pub(crate) v_strips: Vec<Rect>,
    pub(crate) v_edges: Vec<BoundarySegment>,
    pub(crate) h_edges: Vec<BoundarySegment>,
    pub(crate) concave: PieceConcaveCorners,
    pub(crate) least_piece: i128,
}

fn collect_and_merge_boundary_edges(strips: &[Rect], vertical: bool) -> Vec<BoundarySegment> {
    if strips.is_empty() {
        return Vec::new();
    }
    let mut segs = Vec::with_capacity(strips.len().saturating_mul(2));
    for r in strips {
        if vertical {
            segs.push(BoundarySegment {
                at: r.x0,
                lo: r.y0,
                hi: r.y1,
                positive_inside: true,
            });
            segs.push(BoundarySegment {
                at: r.x1,
                lo: r.y0,
                hi: r.y1,
                positive_inside: false,
            });
        } else {
            segs.push(BoundarySegment {
                at: r.y0,
                lo: r.x0,
                hi: r.x1,
                positive_inside: true,
            });
            segs.push(BoundarySegment {
                at: r.y1,
                lo: r.x0,
                hi: r.x1,
                positive_inside: false,
            });
        }
    }
    // Canonical union boundary segments at the same `at` have disjoint open
    // interiors, so touching collinear segments with identical `positive_inside`
    // are immediately adjacent in `(at, lo, hi, positive_inside)` order.
    segs.sort_unstable_by(|a, b| {
        a.at.cmp(&b.at)
            .then_with(|| a.lo.cmp(&b.lo))
            .then_with(|| a.hi.cmp(&b.hi))
            .then_with(|| a.positive_inside.cmp(&b.positive_inside))
    });
    let mut write = 0usize;
    for idx in 0..segs.len() {
        let cur = segs[idx];
        if write > 0 {
            let prev = &mut segs[write - 1];
            if prev.at == cur.at && prev.positive_inside == cur.positive_inside && prev.hi == cur.lo
            {
                prev.hi = cur.hi;
                continue;
            }
        }
        segs[write] = cur;
        write += 1;
    }
    segs.truncate(write);
    segs
}

fn collect_concave_corners_unsorted(strips: &[Rect]) -> PieceConcaveCorners {
    if strips.len() < 2 {
        return PieceConcaveCorners::default();
    }
    let mut starts: Vec<(i64, i64, i64)> = Vec::with_capacity(strips.len());
    let mut ends: Vec<(i64, i64, i64)> = Vec::with_capacity(strips.len());
    for r in strips {
        starts.push((r.y0, r.x0, r.x1));
        ends.push((r.y1, r.x0, r.x1));
    }
    debug_assert!(starts.windows(2).all(|w| w[0] <= w[1]));
    ends.sort_unstable();

    let mut corners = PieceConcaveCorners::default();
    let (mut si, mut ei) = (0usize, 0usize);
    while si < starts.len() && ei < ends.len() {
        let ys = starts[si].0;
        let ye = ends[ei].0;
        if ys < ye {
            si += 1;
            continue;
        }
        if ye < ys {
            ei += 1;
            continue;
        }
        let y = ys;
        let s_start = si;
        while si < starts.len() && starts[si].0 == y {
            si += 1;
        }
        let e_start = ei;
        while ei < ends.len() && ends[ei].0 == y {
            ei += 1;
        }
        let upper = &starts[s_start..si];
        let lower = &ends[e_start..ei];
        let (mut ui, mut li) = (0usize, 0usize);
        while ui < upper.len() && li < lower.len() {
            let (_, ux0, ux1) = upper[ui];
            let (_, lx0, lx1) = lower[li];
            if ux1 <= lx0 {
                ui += 1;
                continue;
            }
            if lx1 <= ux0 {
                li += 1;
                continue;
            }
            if ux0 > lx0 {
                corners.nw_out.push(ConcavePoint { x: ux0, y });
            } else if lx0 > ux0 {
                corners.sw_out.push(ConcavePoint { x: lx0, y });
            }
            if ux1 < lx1 {
                corners.ne_out.push(ConcavePoint { x: ux1, y });
            } else if lx1 < ux1 {
                corners.se_out.push(ConcavePoint { x: lx1, y });
            }
            if ux1 < lx1 {
                ui += 1;
            } else if lx1 < ux1 {
                li += 1;
            } else {
                ui += 1;
                li += 1;
            }
        }
    }
    corners
}

fn build_boundary_edges_budgeted(
    h_strips: &[Rect],
    v_strips: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<(Vec<BoundarySegment>, Vec<BoundarySegment>), Raised> {
    let nh2 = h_strips.len().saturating_mul(2);
    let nv2 = v_strips.len().saturating_mul(2);
    let total = nh2
        .saturating_mul(2)
        .saturating_add(sort_step_cost(nh2))
        .saturating_add(nv2.saturating_mul(2))
        .saturating_add(sort_step_cost(nv2));
    if budget.steps_left < total {
        return Err(budget.exhaust_steps());
    }
    budget.steps_left -= total;
    let v_edges = collect_and_merge_boundary_edges(h_strips, true);
    let h_edges = collect_and_merge_boundary_edges(v_strips, false);
    Ok((v_edges, h_edges))
}

fn build_concave_corners_budgeted(
    h_strips: &[Rect],
    v_strips: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<PieceConcaveCorners, Raised> {
    if h_strips.len() < 2 || v_strips.len() < 2 {
        return Ok(PieceConcaveCorners::default());
    }
    let use_h = h_strips.len() <= v_strips.len();
    let m = h_strips.len().min(v_strips.len());
    let prep = m.saturating_mul(4).saturating_add(sort_step_cost(m));
    if budget.steps_left < prep {
        return Err(budget.exhaust_steps());
    }
    budget.steps_left -= prep;
    let mut concave = if use_h {
        collect_concave_corners_unsorted(h_strips)
    } else {
        let transposed_v: Vec<Rect> = v_strips
            .iter()
            .map(|r| Rect {
                x0: r.y0,
                y0: r.x0,
                x1: r.y1,
                y1: r.x1,
            })
            .collect();
        let mut c = collect_concave_corners_unsorted(&transposed_v);
        for list in [&mut c.nw_out, &mut c.se_out, &mut c.sw_out, &mut c.ne_out] {
            for p in list.iter_mut() {
                std::mem::swap(&mut p.x, &mut p.y);
            }
        }
        std::mem::swap(&mut c.nw_out, &mut c.se_out);
        c
    };
    let corner_sort = sort_step_cost(concave.nw_out.len())
        .saturating_add(sort_step_cost(concave.se_out.len()))
        .saturating_add(sort_step_cost(concave.sw_out.len()))
        .saturating_add(sort_step_cost(concave.ne_out.len()));
    if budget.steps_left < corner_sort {
        return Err(budget.exhaust_steps());
    }
    budget.steps_left -= corner_sort;
    for list in [
        &mut concave.nw_out,
        &mut concave.se_out,
        &mut concave.sw_out,
        &mut concave.ne_out,
    ] {
        list.sort_unstable();
    }
    Ok(concave)
}

fn build_sorted_axis_strips(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Vec<Rect>, Raised> {
    let mut strips = canonical_union_strips(rects, budget)?;
    if strips.is_empty() {
        return Ok(strips);
    }
    budget
        .take_steps(sort_step_cost(strips.len()).saturating_add(strips.len().saturating_mul(2)))?;
    strips.sort_unstable_by(|a, b| a.y0.cmp(&b.y0).then_with(|| a.x0.cmp(&b.x0)));
    Ok(strips)
}

/// Builds the exact canonical union geometry (`H_strips`, `V_strips`, `∂U`
/// boundary edges, 270° concave corners, and per-piece `least_piece`) of one
/// connected metal piece directly from its drawn rectangles without allocating
/// any dense Cartesian grid. Runs both horizontal and vertical covers against
/// the caller's single `budget` (never exceeding `1x` caller work) and
/// normalizes step exhaustion so refusal details stay invariant across all 8
/// `D_4` orientations and transpositions.
pub(crate) fn build_piece_union(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<PieceUnion, Raised> {
    let min_one = rects.len().saturating_mul(2);
    if budget.steps_left < min_one {
        return Err(budget.exhaust_steps());
    }
    if !rects.iter().any(|r| r.x0 < r.x1 && r.y0 < r.y1) {
        budget.take_steps(min_one)?;
        let bound = Rect::bounding(rects.iter().copied()).unwrap_or(Rect::new(0, 0, 0, 0));
        return Ok(PieceUnion {
            bound,
            h_strips: Vec::new(),
            v_strips: Vec::new(),
            v_edges: Vec::new(),
            h_edges: Vec::new(),
            concave: PieceConcaveCorners::default(),
            least_piece: 0,
        });
    }
    let min_both = rects.len().saturating_mul(5);
    if budget.steps_left < min_both {
        return Err(budget.exhaust_steps());
    }
    let h_strips = match build_sorted_axis_strips(rects, budget) {
        Ok(h) => h,
        Err(Raised::Memory(_)) => return Err(budget.exhaust_steps()),
        Err(other) => return Err(other),
    };
    if budget.steps_left < rects.len().saturating_add(min_one) {
        return Err(budget.exhaust_steps());
    }
    budget
        .take_steps(rects.len())
        .map_err(|_| budget.exhaust_steps())?;
    let transposed: Vec<Rect> = rects
        .iter()
        .map(|r| Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        })
        .collect();
    let mut v_strips = match build_sorted_axis_strips(&transposed, budget) {
        Ok(v) => v,
        Err(Raised::Memory(_)) => return Err(budget.exhaust_steps()),
        Err(other) => return Err(other),
    };
    drop(transposed);
    budget
        .take_steps(h_strips.len().saturating_add(v_strips.len()))
        .map_err(|_| budget.exhaust_steps())?;
    let bound = Rect::bounding(h_strips.iter().copied()).expect("non-empty h_strips");
    let min_h = h_strips
        .iter()
        .map(|r| i128::from(r.x1) - i128::from(r.x0))
        .min()
        .expect("non-empty h_strips");
    for r in &mut v_strips {
        *r = Rect {
            x0: r.y0,
            y0: r.x0,
            x1: r.y1,
            y1: r.x1,
        };
    }
    let min_v = v_strips
        .iter()
        .map(|r| i128::from(r.y1) - i128::from(r.y0))
        .min()
        .unwrap_or(min_h);
    let least_piece = min_h.min(min_v);
    let (v_edges, h_edges) = build_boundary_edges_budgeted(&h_strips, &v_strips, budget)?;
    let concave = build_concave_corners_budgeted(&h_strips, &v_strips, budget)?;
    Ok(PieceUnion {
        bound,
        h_strips,
        v_strips,
        v_edges,
        h_edges,
        concave,
        least_piece,
    })
}

#[cfg(test)]
#[path = "union_sweep_tests.rs"]
mod tests;
