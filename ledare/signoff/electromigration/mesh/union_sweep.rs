// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Incremental `O((N + S) log N)` exact integer union sweep into pairwise-
//! disjoint maximal horizontal strips (`canonical_union_strips`), canonical
//! minimum feature width (`canonical_min_feature_nm`), and coordinate-compressed
//! exact union construction (`ExactUnion`, `build_exact_union`) for layouts at
//! or past `2^53` nm where `f64` loses nanometre precision.

use std::collections::{BTreeMap, HashSet};

use geometry::Rect;

use super::visibility::TrapezoidMap;
use super::{DiagonalBudget, MOST_PREFIX_ENTRIES};
use crate::Raised;
use crate::exact::{binary_search_steps, sort_budgeted_by};

#[derive(Clone, Copy, Default)]
struct CoverNode {
    cover: u32,
    full: bool,
    any: bool,
}

fn cover_collect_uncovered(
    tree: &[CoverNode],
    node: usize,
    l: usize,
    r: usize,
    out: &mut Vec<(usize, usize)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    budget.take_step()?;
    let cur = tree[node];
    if cur.full {
        return Ok(());
    }
    if !cur.any {
        if let Some(last) = out.last_mut()
            && last.1 == l
        {
            last.1 = r;
        } else {
            out.push((l, r));
        }
        return Ok(());
    }
    let mid = l + (r - l) / 2;
    cover_collect_uncovered(tree, node * 2, l, mid, out, budget)?;
    cover_collect_uncovered(tree, node * 2 + 1, mid, r, out, budget)
}

#[allow(clippy::too_many_arguments)]
fn cover_update(
    tree: &mut [CoverNode],
    node: usize,
    l: usize,
    r: usize,
    ql: usize,
    qr: usize,
    delta: i32,
    anc_covered: bool,
    flipped: &mut Vec<(usize, usize)>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    budget.take_step()?;
    if ql <= l && r <= qr {
        if delta > 0 {
            if !anc_covered && tree[node].cover == 0 && !tree[node].full {
                cover_collect_uncovered(tree, node, l, r, flipped, budget)?;
            }
            tree[node].cover += 1;
            tree[node].full = true;
            tree[node].any = true;
        } else {
            tree[node].cover -= 1;
            if tree[node].cover > 0 {
                tree[node].full = true;
                tree[node].any = true;
            } else if r - l == 1 {
                tree[node].full = false;
                tree[node].any = false;
            } else {
                let left = tree[node * 2];
                let right = tree[node * 2 + 1];
                tree[node].full = left.full && right.full;
                tree[node].any = left.any || right.any;
            }
            if !anc_covered && tree[node].cover == 0 && !tree[node].full {
                cover_collect_uncovered(tree, node, l, r, flipped, budget)?;
            }
        }
        return Ok(());
    }
    let child_anc = anc_covered || tree[node].cover > 0;
    let mid = l + (r - l) / 2;
    if ql < mid {
        cover_update(
            tree,
            node * 2,
            l,
            mid,
            ql,
            qr,
            delta,
            child_anc,
            flipped,
            budget,
        )?;
    }
    if qr > mid {
        cover_update(
            tree,
            node * 2 + 1,
            mid,
            r,
            ql,
            qr,
            delta,
            child_anc,
            flipped,
            budget,
        )?;
    }
    if tree[node].cover > 0 {
        tree[node].full = true;
        tree[node].any = true;
    } else {
        let left = tree[node * 2];
        let right = tree[node * 2 + 1];
        tree[node].full = left.full && right.full;
        tree[node].any = left.any || right.any;
    }
    Ok(())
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
    sort_budgeted_by(&mut ex, Ord::cmp, || budget.take_step())?;
    ex.dedup();
    if ex.len() < 2 {
        return Ok(None);
    }
    let search_cost = 2 * binary_search_steps(ex.len());
    let mut events: Vec<(i64, i32, usize, usize)> = Vec::with_capacity(non_empty.saturating_mul(2));
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        budget.take_steps(search_cost)?;
        let i0 = ex.binary_search(&r.x0).expect("x0 in ex");
        let i1 = ex.binary_search(&r.x1).expect("x1 in ex");
        events.push((r.y0, 1, i0, i1));
        events.push((r.y1, -1, i0, i1));
    }
    // Sort by `y` ascending, `+1` before `-1` at equal `y` so abutting or
    // overlapping entries and exits never spuriously flip coverage, then
    // tie-break deterministically by `(i0, i1)`.
    sort_budgeted_by(
        &mut events,
        |a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        },
        || budget.take_step(),
    )?;
    Ok(Some((ex, events)))
}

fn apply_removed_runs(
    removed: &[(usize, usize)],
    y_cur: i64,
    ex: &[i64],
    active: &mut BTreeMap<usize, (usize, i64)>,
    strips: &mut Vec<Rect>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    for &(rl, rr) in removed {
        let op_cost = binary_search_steps(active.len().max(1))
            .saturating_mul(3)
            .max(1);
        budget.take_steps(op_cost)?;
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
    Ok(())
}

fn apply_added_runs(
    added: &[(usize, usize)],
    y_cur: i64,
    ex: &[i64],
    active: &mut BTreeMap<usize, (usize, i64)>,
    strips: &mut Vec<Rect>,
    budget: &mut DiagonalBudget,
) -> Result<(), Raised> {
    for &(al, ar) in added {
        let op_cost = binary_search_steps(active.len().max(1))
            .saturating_mul(3)
            .max(1);
        budget.take_steps(op_cost)?;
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
    Ok(())
}

/// Computes the exact canonical horizontal trapezoidal decomposition of the
/// union of `rects` via a budgeted `O((N + S) log N)` incremental y-sweep.
/// At each distinct `y`, `+1` events run before `-1` events so `added` and
/// `removed` capture the exact symmetric difference `C_after \ C_before` and
/// `C_before \ C_after` with zero cancellation, updating only the affected runs
/// in `active` so buried shapes or persistent comb teeth never rescan unchanged
/// intervals.
pub(crate) fn canonical_union_strips(
    rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Vec<Rect>, Raised> {
    let Some((ex, events)) = build_sweep_events(rects, budget)? else {
        return Ok(Vec::new());
    };
    let nx = ex.len() - 1;
    let tree_size = nx.saturating_mul(4).max(4);
    budget.take_steps(tree_size)?;
    let mut tree = vec![CoverNode::default(); tree_size];
    // Disjoint, non-adjacent active maximal covered runs `a0 -> (a1, y_start)`.
    let mut active: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    let mut added: Vec<(usize, usize)> = Vec::new();
    let mut removed: Vec<(usize, usize)> = Vec::new();
    let mut strips: Vec<Rect> = Vec::new();

    let mut idx = 0usize;
    while idx < events.len() {
        let y_cur = events[idx].0;
        added.clear();
        removed.clear();
        while idx < events.len() && events[idx].0 == y_cur {
            let (_, delta, i0, i1) = events[idx];
            let flipped = if delta > 0 { &mut added } else { &mut removed };
            cover_update(&mut tree, 1, 0, nx, i0, i1, delta, false, flipped, budget)?;
            idx += 1;
        }
        if added.is_empty() && removed.is_empty() {
            continue;
        }
        apply_removed_runs(&removed, y_cur, &ex, &mut active, &mut strips, budget)?;
        apply_added_runs(&added, y_cur, &ex, &mut active, &mut strips, budget)?;
    }
    debug_assert!(active.is_empty());
    Ok(strips)
}

/// Canonical minimum orthogonal feature width of the exact integer union of
/// `rects`: the minimum over every maximal horizontal run's width and every
/// maximal vertical run's height. Invariant to splitting rectangles, adding
/// buried shapes, or small corner overlaps, used as the fallback mesh size when
/// a layer has no configured `min_width_nm` at or past `2^53` nm.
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

enum ExactGrid {
    Dense { ny: usize, inside: Vec<bool> },
    Sparse(HashSet<(usize, usize)>),
}

/// Exact `i64` coordinate-compressed union of pairwise-disjoint canonical
/// strips and its horizontal trapezoidal decomposition, used for exact
/// concave-corner visibility discovery when any edge rounds in `f64`.
pub(super) struct ExactUnion {
    pub(super) ex: Vec<i64>,
    pub(super) ey: Vec<i64>,
    pub(super) egx: Vec<(usize, i128)>,
    pub(super) egy: Vec<(usize, i128)>,
    exact_grid: ExactGrid,
    pub(super) exact_blocks: Vec<(usize, usize, usize, usize)>,
    pub(super) traps: Option<TrapezoidMap>,
}

impl ExactUnion {
    pub(super) fn cell(&self, a: usize, b: usize) -> bool {
        match &self.exact_grid {
            ExactGrid::Dense { ny, inside } => inside[a * *ny + b],
            ExactGrid::Sparse(set) => set.contains(&(a, b)),
        }
    }
}

type RasterizedGrid = (ExactGrid, Vec<(usize, usize, usize, usize)>);

fn rasterize_exact_grid(
    disjoint_rects: &[Rect],
    ex: &[i64],
    ey: &[i64],
    budget: &mut DiagonalBudget,
) -> Result<RasterizedGrid, Raised> {
    let (enx, eny) = (ex.len() - 1, ey.len() - 1);
    let grid_cells = enx.saturating_mul(eny);
    let mut exact_grid = if grid_cells <= MOST_PREFIX_ENTRIES {
        budget.take_steps(grid_cells)?;
        ExactGrid::Dense {
            ny: eny,
            inside: vec![false; grid_cells],
        }
    } else {
        ExactGrid::Sparse(HashSet::new())
    };
    let mut exact_blocks: Vec<(usize, usize, usize, usize)> = Vec::new();
    let rect_search = 2 * binary_search_steps(ex.len()) + 2 * binary_search_steps(ey.len());
    for r in disjoint_rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        budget.take_steps(rect_search)?;
        let i0 = ex.binary_search(&r.x0).expect("x0 in ex");
        let i1 = ex.binary_search(&r.x1).expect("x1 in ex");
        let j0 = ey.binary_search(&r.y0).expect("y0 in ey");
        let j1 = ey.binary_search(&r.y1).expect("y1 in ey");
        budget.take_steps((i1 - i0).saturating_mul(j1 - j0))?;
        match &mut exact_grid {
            ExactGrid::Dense { ny, inside } => {
                for i in i0..i1 {
                    for j in j0..j1 {
                        let slot = &mut inside[i * *ny + j];
                        if !*slot {
                            *slot = true;
                            exact_blocks.push((i, j, 1, 1));
                        }
                    }
                }
            }
            ExactGrid::Sparse(set) => {
                for i in i0..i1 {
                    for j in j0..j1 {
                        if set.insert((i, j)) {
                            exact_blocks.push((i, j, 1, 1));
                        }
                    }
                }
            }
        }
    }
    sort_budgeted_by(
        &mut exact_blocks,
        |a, b| (a.0, a.1).cmp(&(b.0, b.1)),
        || budget.take_step(),
    )?;
    Ok((exact_grid, exact_blocks))
}

pub(super) fn build_exact_union(
    disjoint_rects: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<ExactUnion, Raised> {
    budget.take_steps(disjoint_rects.len().saturating_mul(2))?;
    let mut ex: Vec<i64> = Vec::with_capacity(disjoint_rects.len().saturating_mul(2));
    let mut ey: Vec<i64> = Vec::with_capacity(disjoint_rects.len().saturating_mul(2));
    for r in disjoint_rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            ey.push(r.y0);
            ey.push(r.y1);
        }
    }
    sort_budgeted_by(&mut ex, Ord::cmp, || budget.take_step())?;
    ex.dedup();
    sort_budgeted_by(&mut ey, Ord::cmp, || budget.take_step())?;
    ey.dedup();
    if ex.len() < 2 || ey.len() < 2 {
        return Ok(ExactUnion {
            ex,
            ey,
            egx: Vec::new(),
            egy: Vec::new(),
            exact_grid: ExactGrid::Dense {
                ny: 0,
                inside: Vec::new(),
            },
            exact_blocks: Vec::new(),
            traps: None,
        });
    }
    let (exact_grid, exact_blocks) = rasterize_exact_grid(disjoint_rects, &ex, &ey, budget)?;
    budget.take_steps(ex.len().saturating_add(ey.len()))?;
    let egx: Vec<(usize, i128)> = ex
        .iter()
        .enumerate()
        .map(|(a, &x)| (a, i128::from(x)))
        .collect();
    let egy: Vec<(usize, i128)> = ey
        .iter()
        .enumerate()
        .map(|(b, &y)| (b, i128::from(y)))
        .collect();
    let traps = if exact_blocks.is_empty() {
        None
    } else {
        let cell = |a: usize, b: usize| -> bool {
            match &exact_grid {
                ExactGrid::Dense { ny, inside } => inside[a * *ny + b],
                ExactGrid::Sparse(set) => set.contains(&(a, b)),
            }
        };
        Some(TrapezoidMap::build(
            &egx,
            &egy,
            &exact_blocks,
            &cell,
            budget,
        )?)
    };
    Ok(ExactUnion {
        ex,
        ey,
        egx,
        egy,
        exact_grid,
        exact_blocks,
        traps,
    })
}

#[cfg(test)]
#[path = "union_sweep_tests.rs"]
mod tests;
