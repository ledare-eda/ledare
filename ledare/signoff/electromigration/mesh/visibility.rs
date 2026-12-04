// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Concave-corner discovery and horizontal trapezoidal visibility indexing
//! (including heavy-light corridor compression with convex portal hulls and
//! exact `ShadowEnvelope` pruning) for strictly visible opposing concave-corner
//! diagonals.

use std::cmp::Ordering;
use std::collections::HashMap;

#[cfg(test)]
use geometry::Rect;

use super::DiagonalBudget;
use crate::Raised;
use crate::exact::{
    Ray, S384, U384, binary_search_steps, bvh_build_steps, cmp_ray, cmp_signed_prod, mul_u65_u65,
    sort_budgeted_by,
};

/// A concave corner of the merged union on the coarse edge grid: its edge-grid
/// indices `(a, b)`, its mesh grid indices `(ix, iy)`, its exact coordinates
/// `(x, y)` in nm, and the far end of each of the two orthogonal cross-sections
/// of the union that end at it.
#[derive(Clone, Copy)]
pub(super) struct Concave {
    pub(super) a: usize,
    pub(super) b: usize,
    pub(super) ix: usize,
    pub(super) iy: usize,
    pub(super) x: i64,
    pub(super) y: i64,
    /// Far edge-grid index of the horizontal cross-section ending at this corner
    /// (`a_hi` for NW-out / SW-out; `a_lo` for SE-out / NE-out).
    pub(super) h_end: usize,
    /// Far edge-grid index of the vertical cross-section ending at this corner
    /// (`b_lo` for NW-out / NE-out; `b_hi` for SE-out / SW-out).
    pub(super) v_end: usize,
}

/// All four concave corner families on the coarse edge grid, each sorted
/// strictly ascending by `(a, b)`.
pub(super) struct ConcaveCorners {
    pub(super) nw_out: Vec<Concave>,
    pub(super) se_out: Vec<Concave>,
    pub(super) sw_out: Vec<Concave>,
    pub(super) ne_out: Vec<Concave>,
}

/// Visits every occupied coarse cell `(a, b)` in strict lexicographical
/// `(a, b)` order using `divided_blocks`, jumping across fine subdivisions
/// inside each coarse row in `O(K_a (log ny + log col))` and switching to a
/// linear column scan when a column becomes dense.
fn for_each_occupied_coarse_cell<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
    mut visit: impl FnMut(usize, usize),
) -> Result<(), Raised> {
    if divided_blocks.is_empty() {
        return Ok(());
    }
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let log_y = binary_search_steps(ny);
    let log_c = binary_search_steps(divided_blocks.len());
    let binary_col_steps = nx.saturating_mul(2 * log_c);
    let use_binary_col = divided_blocks.len() > binary_col_steps;
    if use_binary_col {
        budget.take_steps(binary_col_steps)?;
    } else {
        budget.take_steps(nx.saturating_add(divided_blocks.len()))?;
    }

    let mut pos = 0usize;
    for (a, &(ix, _)) in gx.iter().enumerate().take(nx) {
        if use_binary_col {
            pos += divided_blocks[pos..].partition_point(|&(i, _, _, _)| i < ix);
        } else {
            while pos < divided_blocks.len() && divided_blocks[pos].0 < ix {
                pos += 1;
            }
        }
        if pos >= divided_blocks.len() || divided_blocks[pos].0 != ix {
            continue;
        }
        let end = if use_binary_col {
            pos + divided_blocks[pos..].partition_point(|&(i, _, _, _)| i == ix)
        } else {
            let mut end = pos;
            while end < divided_blocks.len() && divided_blocks[end].0 == ix {
                end += 1;
            }
            end
        };
        let col = &divided_blocks[pos..end];
        pos = end;

        let log_col = binary_search_steps(col.len());
        let step_cost = log_y.saturating_add(log_col);
        let mut b = 0usize;
        let mut cpos = 0usize;
        let mut spent = 0usize;
        while cpos < col.len() && b < ny {
            if spent.saturating_mul(4) >= ny - b {
                budget.take_steps(ny - b)?;
                for bb in b..ny {
                    if cell(a, bb) {
                        visit(a, bb);
                    }
                }
                break;
            }
            budget.take_steps(step_cost)?;
            spent = spent.saturating_add(step_cost);
            let j = col[cpos].1;
            if j >= gy[ny].0 {
                break;
            }
            let off = gy[b..ny].partition_point(|item| item.0 <= j);
            if off == 0 {
                cpos += col[cpos..].partition_point(|&(_, jj, _, _)| jj < gy[b].0);
                continue;
            }
            let found_b = b + off - 1;
            if cell(a, found_b) {
                visit(a, found_b);
            }
            b = found_b + 1;
            if b >= ny {
                break;
            }
            let next_j = gy[b].0;
            cpos += col[cpos..].partition_point(|&(_, jj, _, _)| jj < next_j);
        }
    }
    Ok(())
}

fn make_concave(gx: &[(usize, i128)], gy: &[(usize, i128)], a: usize, b: usize) -> Concave {
    Concave {
        a,
        b,
        ix: gx[a].0,
        iy: gy[b].0,
        x: gx[a].1 as i64,
        y: gy[b].1 as i64,
        h_end: usize::MAX,
        v_end: usize::MAX,
    }
}

fn collect_concave_corners_dense<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    cell: &F,
    budget: &mut DiagonalBudget,
) -> Result<ConcaveCorners, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    budget.take_steps((nx - 1).saturating_mul(ny - 1))?;
    let mut nw_out = Vec::new();
    let mut se_out = Vec::new();
    let mut sw_out = Vec::new();
    let mut ne_out = Vec::new();
    for a in 1..nx {
        for b in 1..ny {
            let sw = cell(a - 1, b - 1);
            let se = cell(a, b - 1);
            let nw = cell(a - 1, b);
            let ne = cell(a, b);
            let c = make_concave(gx, gy, a, b);
            if !nw && sw && se && ne {
                nw_out.push(c);
            } else if !se && sw && nw && ne {
                se_out.push(c);
            } else if !sw && se && nw && ne {
                sw_out.push(c);
            } else if !ne && sw && se && nw {
                ne_out.push(c);
            }
        }
    }
    Ok(ConcaveCorners {
        nw_out,
        se_out,
        sw_out,
        ne_out,
    })
}

fn collect_concave_corners_sparse<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
) -> Result<ConcaveCorners, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let mut nw_out = Vec::new();
    let mut se_out = Vec::new();
    let mut sw_out = Vec::new();
    let mut ne_out = Vec::new();
    // Every concave corner has a unique diagonally-opposite occupied coarse
    // cell `(a, b)`, so visiting every occupied `(a, b)` in lexicographical
    // order produces the exact same four `(a, b)`-sorted lists.
    for_each_occupied_coarse_cell(gx, gy, divided_blocks, cell, budget, |a, b| {
        // NW-out at `(a, b + 1)`: `cell(a, b)` is its SE cell.
        if a > 0 && b + 1 < ny && !cell(a - 1, b + 1) && cell(a - 1, b) && cell(a, b + 1) {
            nw_out.push(make_concave(gx, gy, a, b + 1));
        }
        // SE-out at `(a + 1, b)`: `cell(a, b)` is its NW cell.
        if a + 1 < nx && b > 0 && !cell(a + 1, b - 1) && cell(a, b - 1) && cell(a + 1, b) {
            se_out.push(make_concave(gx, gy, a + 1, b));
        }
        // SW-out at `(a, b)`: `cell(a, b)` is its NE cell.
        if a > 0 && b > 0 && !cell(a - 1, b - 1) && cell(a, b - 1) && cell(a - 1, b) {
            sw_out.push(make_concave(gx, gy, a, b));
        }
        // NE-out at `(a + 1, b + 1)`: `cell(a, b)` is its SW cell.
        if a + 1 < nx && b + 1 < ny && !cell(a + 1, b + 1) && cell(a + 1, b) && cell(a, b + 1) {
            ne_out.push(make_concave(gx, gy, a + 1, b + 1));
        }
    })?;
    Ok(ConcaveCorners {
        nw_out,
        se_out,
        sw_out,
        ne_out,
    })
}

/// Discovers all four concave corner families (`nw_out`, `se_out`, `sw_out`,
/// `ne_out`) on the coarse edge grid, each sorted strictly ascending by `(a, b)`.
/// Uses a dense `(nx - 1) * (ny - 1)` vertex scan when the coarse grid is
/// smaller than `divided_blocks`, and otherwise visits only occupied coarse
/// cells via `divided_blocks` so sparse nets never pay `O(nx * ny)` steps.
pub(super) fn collect_concave_corners<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
) -> Result<ConcaveCorners, Raised> {
    if divided_blocks.is_empty() {
        return Ok(ConcaveCorners {
            nw_out: Vec::new(),
            se_out: Vec::new(),
            sw_out: Vec::new(),
            ne_out: Vec::new(),
        });
    }
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let dense_steps = (nx - 1).saturating_mul(ny - 1);
    if dense_steps <= divided_blocks.len() {
        collect_concave_corners_dense(gx, gy, cell, budget)
    } else {
        collect_concave_corners_sparse(gx, gy, divided_blocks, cell, budget)
    }
}

#[derive(Clone, Copy)]
struct Trap {
    a0: usize,
    a1: usize,
    b0: usize,
    b1: usize,
}

#[derive(Clone, Copy)]
struct Portal {
    upper: usize,
    lower: usize,
    a0: usize,
    a1: usize,
    b: usize,
}

#[derive(Clone, Copy)]
struct DirPortal {
    a0: usize,
    a1: usize,
    b: usize,
    next: usize,
}

struct PortalHull {
    /// Upper-right convex hull of `(L_i, y_i)` (strictly increasing `L` and
    /// distance from the corridor's entry edge), maximizing `(L - x_p) / |y - y_p|`.
    left_hull: Vec<(i128, i128)>,
    /// Lower-left convex hull of `(R_i, y_i)` (strictly increasing `R` and
    /// distance from the corridor's entry edge), minimizing `(R - x_p) / |y - y_p|`.
    right_hull: Vec<(i128, i128)>,
}

fn build_left_hull(pts: impl Iterator<Item = (i128, i128)>) -> Vec<(i128, i128)> {
    let mut left_hull: Vec<(i128, i128)> = Vec::new();
    for (l, y) in pts {
        if let Some(&(prev_l, _)) = left_hull.last()
            && l <= prev_l
        {
            continue;
        }
        while left_hull.len() >= 2 {
            let (la, ya) = left_hull[left_hull.len() - 2];
            let (lb, yb) = left_hull[left_hull.len() - 1];
            let lhs = mul_u65_u65(lb.abs_diff(la), y.abs_diff(yb));
            let rhs = mul_u65_u65(l.abs_diff(lb), yb.abs_diff(ya));
            if lhs <= rhs {
                left_hull.pop();
            } else {
                break;
            }
        }
        left_hull.push((l, y));
    }
    left_hull
}

fn build_right_hull(pts_rev: impl Iterator<Item = (i128, i128)>) -> Vec<(i128, i128)> {
    let mut right_filtered: Vec<(i128, i128)> = Vec::new();
    for (r, y) in pts_rev {
        if let Some(&(next_r, _)) = right_filtered.last()
            && r >= next_r
        {
            continue;
        }
        right_filtered.push((r, y));
    }
    right_filtered.reverse();
    let mut right_hull: Vec<(i128, i128)> = Vec::new();
    for (r, y) in right_filtered {
        while right_hull.len() >= 2 {
            let (ra, ya) = right_hull[right_hull.len() - 2];
            let (rb, yb) = right_hull[right_hull.len() - 1];
            let lhs = mul_u65_u65(rb.abs_diff(ra), y.abs_diff(yb));
            let rhs = mul_u65_u65(r.abs_diff(rb), yb.abs_diff(ya));
            if lhs >= rhs {
                right_hull.pop();
            } else {
                break;
            }
        }
        right_hull.push((r, y));
    }
    right_hull
}

fn build_portal_hull(rows: &[CorridorRow]) -> PortalHull {
    PortalHull {
        left_hull: build_left_hull(rows.iter().map(|r| (r.l, r.y))),
        right_hull: build_right_hull(rows.iter().rev().map(|r| (r.r, r.y))),
    }
}

/// Exact linear lower bound `L(D) = (c_num - dx * D) / dt` (`dt > 0`) on source
/// coordinate `x_p` (or `-x_p` for right targets) as a function of positive
/// distance `D = |y_ref - y_p| > 0` before a corridor subtree's reference row.
/// A target clears all earlier corridor walls in its scope iff `x_p > L(D)`.
#[derive(Clone, Copy)]
struct ShadowLine {
    dx: i128,
    dt: u128,
    c_num: S384,
}

fn cmp_shadow_line_at(a: &ShadowLine, b: &ShadowLine, d: u128) -> Ordering {
    let val_a = a
        .c_num
        .sub(S384::from_i128(a.dx).mul_u384(U384::from_u128(d)));
    let val_b = b
        .c_num
        .sub(S384::from_i128(b.dx).mul_u384(U384::from_u128(d)));
    val_a
        .mul_u384(U384::from_u128(b.dt))
        .cmp(&val_b.mul_u384(U384::from_u128(a.dt)))
}

/// Exact lower envelope of `ShadowLine`s over `D > 0` (`y_ref.abs_diff(y_p)`).
/// Tests in `O(log |lines|)` exact steps whether any covered target clears every
/// earlier portal wall in the envelope's scope.
struct ShadowEnvelope {
    y_ref: i128,
    lines: Vec<ShadowLine>,
}

impl ShadowEnvelope {
    fn empty(y_ref: i128) -> Self {
        Self {
            y_ref,
            lines: Vec::new(),
        }
    }

    fn build(
        y_ref: i128,
        mut lines: Vec<ShadowLine>,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        if lines.is_empty() {
            return Ok(Self::empty(y_ref));
        }
        sort_budgeted_by(
            &mut lines,
            |a, b| {
                cmp_signed_prod(a.dx, b.dt, b.dx, a.dt).then_with(|| {
                    a.c_num
                        .mul_u384(U384::from_u128(b.dt))
                        .cmp(&b.c_num.mul_u384(U384::from_u128(a.dt)))
                })
            },
            || budget.take_step(),
        )?;
        budget.take_steps(lines.len().saturating_mul(2))?;
        let mut env: Vec<ShadowLine> = Vec::with_capacity(lines.len());
        for line in lines {
            if let Some(&last) = env.last()
                && cmp_signed_prod(last.dx, line.dt, line.dx, last.dt) == Ordering::Equal
            {
                continue;
            }
            loop {
                let n = env.len();
                if n == 0 {
                    break;
                }
                let b = env[n - 1];
                let num_bl = line
                    .c_num
                    .mul_u384(U384::from_u128(b.dt))
                    .sub(b.c_num.mul_u384(U384::from_u128(line.dt)));
                if num_bl <= S384::ZERO {
                    env.pop();
                    continue;
                }
                if n < 2 {
                    break;
                }
                let a = env[n - 2];
                let num_ab = b
                    .c_num
                    .mul_u384(U384::from_u128(a.dt))
                    .sub(a.c_num.mul_u384(U384::from_u128(b.dt)));
                let den_ab = S384::from_i128(b.dx)
                    .mul_u384(U384::from_u128(a.dt))
                    .sub(S384::from_i128(a.dx).mul_u384(U384::from_u128(b.dt)));
                let den_bl = S384::from_i128(line.dx)
                    .mul_u384(U384::from_u128(b.dt))
                    .sub(S384::from_i128(b.dx).mul_u384(U384::from_u128(line.dt)));
                if num_bl.mul(den_ab) <= num_ab.mul(den_bl) {
                    env.pop();
                } else {
                    break;
                }
            }
            env.push(line);
        }
        Ok(Self { y_ref, lines: env })
    }

    fn any_clears(
        &self,
        x_p: i128,
        y_p: i128,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if self.lines.is_empty() {
            return Ok(false);
        }
        let d = self.y_ref.abs_diff(y_p);
        budget.take_steps(binary_search_steps(self.lines.len()))?;
        let mut lo = 0usize;
        let mut hi = self.lines.len() - 1;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if cmp_shadow_line_at(&self.lines[mid + 1], &self.lines[mid], d) == Ordering::Less {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let best = self.lines[lo];
        let lhs = S384::from_i128(x_p).mul_u384(U384::from_u128(best.dt));
        let rhs = best
            .c_num
            .sub(S384::from_i128(best.dx).mul_u384(U384::from_u128(d)));
        Ok(lhs > rhs)
    }
}

/// Appends `(t, w)` (strictly increasing `t`) to the upper convex hull of
/// earlier portal walls (strictly decreasing edge slopes).
fn push_upper_hull(hull: &mut Vec<(u128, i128)>, t: u128, w: i128) {
    while hull.len() >= 2 {
        let (t1, w1) = hull[hull.len() - 2];
        let (t2, w2) = hull[hull.len() - 1];
        if cmp_signed_prod(w2 - w1, t - t2, w - w2, t2 - t1) != Ordering::Greater {
            hull.pop();
        } else {
            break;
        }
    }
    hull.push((t, w));
}

/// Finds `(t_j, w_j)` on the non-empty upper convex hull `hull` (`t_j < t`)
/// minimizing the slope `(x - w_j) / (t - t_j)` in `O(log |hull|)` steps.
fn min_tangent_on_upper_hull(
    hull: &[(u128, i128)],
    t: u128,
    x: i128,
    budget: &mut DiagonalBudget,
) -> Result<(u128, i128), Raised> {
    budget.take_steps(binary_search_steps(hull.len()))?;
    let mut lo = 0usize;
    let mut hi = hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (t0, w0) = hull[mid];
        let (t1, w1) = hull[mid + 1];
        if cmp_signed_prod(x - w1, t - t0, x - w0, t - t1) == Ordering::Less {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    Ok(hull[lo])
}

struct CorridorRow {
    tid: usize,
    l: i128,
    r: i128,
    y: i128,
    max_target_a: usize,
    left_target: Option<(i128, i128)>,
    right_target: Option<(i128, i128)>,
}

struct CorridorNode {
    start: usize,
    end: usize,
    left: usize,
    right: usize,
    hull: PortalHull,
    max_target_a: usize,
    first_left: Option<(i128, i128)>,
    first_right: Option<(i128, i128)>,
    left_target_hull: Vec<(i128, i128)>,
    right_target_hull: Vec<(i128, i128)>,
    /// Lower envelope of shadow bounds for rows `[start + 1 .. end)` against
    /// portals in `[start .. k)`, used when `offset` starts inside `node`'s
    /// left sibling (or `node` is a left child / root).
    own_left_shadow: ShadowEnvelope,
    own_right_shadow: ShadowEnvelope,
    /// Lower envelope of shadow bounds for right-child rows `[start .. end)`
    /// against portals in `[parent.start .. k)`, used whenever traversal passed
    /// through all of `parent.left` (`from_left_sibling == true`).
    parent_left_shadow: ShadowEnvelope,
    parent_right_shadow: ShadowEnvelope,
}

impl CorridorNode {
    fn may_hit_left_target(
        &self,
        x_p: i128,
        y_p: i128,
        min_ray: Ray,
        from_left_sibling: bool,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        let hit_left_hull =
            if let Some(cand) = left_hull_max_ray(&self.left_target_hull, x_p, y_p, budget)? {
                cmp_ray(cand, min_ray) == Ordering::Greater
            } else {
                false
            };
        if !hit_left_hull {
            return Ok(false);
        }
        if from_left_sibling {
            return self.parent_left_shadow.any_clears(x_p, y_p, budget);
        }
        let first_ok = self.first_left.is_some_and(|(x_t, y_t)| {
            x_t > x_p
                && cmp_ray((x_t.abs_diff(x_p), y_t.abs_diff(y_p)), min_ray) == Ordering::Greater
        });
        Ok(first_ok || self.own_left_shadow.any_clears(x_p, y_p, budget)?)
    }

    fn may_hit_right_target(
        &self,
        x_p: i128,
        y_p: i128,
        max_ray: Option<Ray>,
        from_left_sibling: bool,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        let hit_right_hull = if self.right_target_hull.is_empty() {
            false
        } else if let Some(mr) = max_ray {
            if self.right_target_hull[0].0 <= x_p {
                true
            } else {
                let cand = right_hull_min_ray(&self.right_target_hull, x_p, y_p, budget)?;
                cmp_ray(cand, mr) == Ordering::Less
            }
        } else {
            true
        };
        if !hit_right_hull {
            return Ok(false);
        }
        if from_left_sibling {
            return self.parent_right_shadow.any_clears(-x_p, y_p, budget);
        }
        let first_ok = self.first_right.is_some_and(|(x_t, y_t)| {
            x_t <= x_p
                || match max_ray {
                    None => true,
                    Some(mr) => {
                        cmp_ray((x_t.abs_diff(x_p), y_t.abs_diff(y_p)), mr) == Ordering::Less
                    }
                }
        });
        Ok(first_ok || self.own_right_shadow.any_clears(-x_p, y_p, budget)?)
    }

    #[allow(clippy::too_many_arguments)]
    fn may_have_visible_target(
        &self,
        pa: usize,
        x_p: i128,
        y_p: i128,
        min_ray: Ray,
        max_ray: Option<Ray>,
        from_left_sibling: bool,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        if pa >= self.max_target_a {
            return Ok(false);
        }
        if self.may_hit_left_target(x_p, y_p, min_ray, from_left_sibling, budget)? {
            return Ok(true);
        }
        self.may_hit_right_target(x_p, y_p, max_ray, from_left_sibling, budget)
    }
}

struct NodeShadowLines {
    own_left: Vec<ShadowLine>,
    own_right: Vec<ShadowLine>,
    right_parent_left: Vec<ShadowLine>,
    right_parent_right: Vec<ShadowLine>,
}

fn build_node_shadow_lines(
    slice: &[CorridorRow],
    y_ref: i128,
    rel_mid: usize,
    budget: &mut DiagonalBudget,
) -> Result<NodeShadowLines, Raised> {
    let any_later_left = slice.len() > 1 && slice[1..].iter().any(|r| r.left_target.is_some());
    let any_later_right = slice.len() > 1 && slice[1..].iter().any(|r| r.right_target.is_some());
    let mut own_left = Vec::new();
    let mut own_right = Vec::new();
    let mut right_parent_left = Vec::new();
    let mut right_parent_right = Vec::new();

    if !any_later_left && !any_later_right {
        return Ok(NodeShadowLines {
            own_left,
            own_right,
            right_parent_left,
            right_parent_right,
        });
    }

    budget.take_steps(slice.len().saturating_mul(4))?;
    let mut left_wall_hull: Vec<(u128, i128)> = Vec::new();
    let mut right_wall_hull: Vec<(u128, i128)> = Vec::new();
    for (k, row) in slice.iter().enumerate() {
        let t_k = row.y.abs_diff(y_ref);
        if k > 0 {
            if any_later_left && let Some((x_t, _)) = row.left_target {
                let (t_j, l_j) = min_tangent_on_upper_hull(&left_wall_hull, t_k, x_t, budget)?;
                let dx = x_t - l_j;
                // Left targets require `x_p < x_t`; if `l_j >= x_t` then
                // `ray(l_j) > ray(x_t)` for every `x_p < x_t`, permanently
                // shadowing this target for all sources at or before `start`.
                if dx > 0 {
                    let dt = t_k - t_j;
                    let c_num = S384::from_i128(l_j)
                        .mul_u384(U384::from_u128(t_k))
                        .sub(S384::from_i128(x_t).mul_u384(U384::from_u128(t_j)));
                    let line = ShadowLine { dx, dt, c_num };
                    own_left.push(line);
                    if k >= rel_mid {
                        right_parent_left.push(line);
                    }
                }
            }
            if any_later_right && let Some((x_t, _)) = row.right_target {
                let nx_t = -x_t;
                let (t_j, nr_j) = min_tangent_on_upper_hull(&right_wall_hull, t_k, nx_t, budget)?;
                let dx = nx_t - nr_j;
                let dt = t_k - t_j;
                let c_num = S384::from_i128(nr_j)
                    .mul_u384(U384::from_u128(t_k))
                    .sub(S384::from_i128(nx_t).mul_u384(U384::from_u128(t_j)));
                let line = ShadowLine { dx, dt, c_num };
                own_right.push(line);
                if k >= rel_mid {
                    right_parent_right.push(line);
                }
            }
        }
        if any_later_left {
            push_upper_hull(&mut left_wall_hull, t_k, row.l);
        }
        if any_later_right {
            push_upper_hull(&mut right_wall_hull, t_k, -row.r);
        }
    }

    Ok(NodeShadowLines {
        own_left,
        own_right,
        right_parent_left,
        right_parent_right,
    })
}

/// Segment tree of portal, target, and exact shadow-tangent envelopes over a
/// heavy path of out-degree-1 trapezoids. Because every right child also carries
/// its shadow envelope against its full parent prefix, an internal node with
/// zero visible targets can descend into at most one child, keeping traversal
/// polylogarithmic in `len` per source even under arbitrary shadowed blockers.
struct CorridorTree {
    dest: usize,
    chain_nodes: Vec<usize>,
    nodes: Vec<CorridorNode>,
}

struct TraverseCtx<'a> {
    pa: usize,
    x_p: i128,
    y_p: i128,
    targets: &'a [Vec<(usize, usize)>],
    active_out: &'a [Vec<DirPortal>],
    gx: &'a [(usize, i128)],
    gy: &'a [(usize, i128)],
}

impl CorridorTree {
    fn build(
        rows: &[CorridorRow],
        dest: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        budget.take_steps(bvh_build_steps(rows.len()).saturating_mul(8))?;
        let chain_nodes = rows.iter().map(|r| r.tid).collect();
        let mut nodes = Vec::with_capacity(rows.len().saturating_mul(2));
        Self::build_node(
            rows,
            0,
            rows.len(),
            &mut nodes,
            ShadowEnvelope::empty(rows[0].y),
            ShadowEnvelope::empty(rows[0].y),
            budget,
        )?;
        Ok(Self {
            dest,
            chain_nodes,
            nodes,
        })
    }

    fn build_node(
        rows: &[CorridorRow],
        start: usize,
        end: usize,
        nodes: &mut Vec<CorridorNode>,
        parent_left_shadow: ShadowEnvelope,
        parent_right_shadow: ShadowEnvelope,
        budget: &mut DiagonalBudget,
    ) -> Result<usize, Raised> {
        let idx = nodes.len();
        let slice = &rows[start..end];
        let hull = build_portal_hull(slice);
        let max_target_a = slice.iter().map(|r| r.max_target_a).max().unwrap_or(0);
        let left_target_hull = build_left_hull(slice.iter().filter_map(|r| r.left_target));
        let right_target_hull = build_right_hull(slice.iter().rev().filter_map(|r| r.right_target));
        let y_ref = slice[0].y;
        let rel_mid = (end - start) / 2;

        let shadows = build_node_shadow_lines(slice, y_ref, rel_mid, budget)?;
        let own_left_shadow = ShadowEnvelope::build(y_ref, shadows.own_left, budget)?;
        let own_right_shadow = ShadowEnvelope::build(y_ref, shadows.own_right, budget)?;
        let right_parent_left_shadow = if end - start > 1 {
            ShadowEnvelope::build(y_ref, shadows.right_parent_left, budget)?
        } else {
            ShadowEnvelope::empty(y_ref)
        };
        let right_parent_right_shadow = if end - start > 1 {
            ShadowEnvelope::build(y_ref, shadows.right_parent_right, budget)?
        } else {
            ShadowEnvelope::empty(y_ref)
        };

        nodes.push(CorridorNode {
            start,
            end,
            left: usize::MAX,
            right: usize::MAX,
            hull,
            max_target_a,
            first_left: slice[0].left_target,
            first_right: slice[0].right_target,
            left_target_hull,
            right_target_hull,
            own_left_shadow,
            own_right_shadow,
            parent_left_shadow,
            parent_right_shadow,
        });
        if end - start > 1 {
            let mid = start + rel_mid;
            let left = Self::build_node(
                rows,
                start,
                mid,
                nodes,
                ShadowEnvelope::empty(y_ref),
                ShadowEnvelope::empty(y_ref),
                budget,
            )?;
            let right = Self::build_node(
                rows,
                mid,
                end,
                nodes,
                right_parent_left_shadow,
                right_parent_right_shadow,
                budget,
            )?;
            nodes[idx].left = left;
            nodes[idx].right = right;
        }
        Ok(idx)
    }

    #[allow(clippy::too_many_arguments)]
    fn traverse_suffix(
        &self,
        node_idx: usize,
        offset: usize,
        min_ray: Ray,
        max_ray: Option<Ray>,
        from_left_sibling: bool,
        ctx: &TraverseCtx<'_>,
        budget: &mut DiagonalBudget,
        visit_target: &mut impl FnMut(usize, &mut DiagonalBudget) -> Result<(), Raised>,
    ) -> Result<Option<(Ray, Option<Ray>)>, Raised> {
        budget.take_step()?;
        let node = &self.nodes[node_idx];
        if offset <= node.start {
            if !node.may_have_visible_target(
                ctx.pa,
                ctx.x_p,
                ctx.y_p,
                min_ray,
                max_ray,
                from_left_sibling,
                budget,
            )? {
                return narrow_hull_wedge(&node.hull, ctx.x_p, ctx.y_p, min_ray, max_ray, budget);
            }
            if node.end - node.start == 1 {
                let tid = self.chain_nodes[node.start];
                let e = ctx.active_out[tid][0];
                let dy = ctx.gy[e.b].1.abs_diff(ctx.y_p);
                visit_row_targets(
                    &ctx.targets[tid],
                    ctx.x_p,
                    dy,
                    min_ray,
                    max_ray,
                    ctx.gx,
                    budget,
                    visit_target,
                )?;
                return Ok(narrow_single_portal(
                    ctx.gx[e.a0].1,
                    ctx.gx[e.a1].1,
                    ctx.x_p,
                    dy,
                    min_ray,
                    max_ray,
                ));
            }
            let Some((lmin, lmax)) = self.traverse_suffix(
                node.left,
                offset,
                min_ray,
                max_ray,
                false,
                ctx,
                budget,
                visit_target,
            )?
            else {
                return Ok(None);
            };
            return self.traverse_suffix(
                node.right,
                offset,
                lmin,
                lmax,
                true,
                ctx,
                budget,
                visit_target,
            );
        }
        let mid = node.start + (node.end - node.start) / 2;
        if offset >= mid {
            return self.traverse_suffix(
                node.right,
                offset,
                min_ray,
                max_ray,
                false,
                ctx,
                budget,
                visit_target,
            );
        }
        let Some((lmin, lmax)) = self.traverse_suffix(
            node.left,
            offset,
            min_ray,
            max_ray,
            false,
            ctx,
            budget,
            visit_target,
        )?
        else {
            return Ok(None);
        };
        self.traverse_suffix(
            node.right,
            mid,
            lmin,
            lmax,
            false,
            ctx,
            budget,
            visit_target,
        )
    }
}

pub(super) struct DirectionIndex {
    sources: Vec<(usize, usize, usize, usize)>,
    targets: Vec<Vec<(usize, usize)>>,
    active_out: Vec<Vec<DirPortal>>,
    max_target_a: Vec<usize>,
    corridors: Vec<CorridorTree>,
    corridor_ref: Vec<Option<(usize, usize)>>,
}

struct ReachabilityDag {
    sources: Vec<(usize, usize, usize, usize)>,
    targets: Vec<Vec<(usize, usize)>>,
    active_out: Vec<Vec<DirPortal>>,
    max_target_a: Vec<usize>,
}

fn collect_row_runs<F: Fn(usize, usize) -> bool>(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    divided_blocks: &[(usize, usize, usize, usize)],
    cell: &F,
    budget: &mut DiagonalBudget,
) -> Result<Vec<(usize, usize, usize)>, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let mut row_runs: Vec<(usize, usize, usize)> = Vec::new();
    let dense_cells = nx.saturating_mul(ny);
    if dense_cells <= divided_blocks.len() {
        budget.take_steps(dense_cells)?;
        for b in 0..ny {
            let mut a = 0usize;
            while a < nx {
                if !cell(a, b) {
                    a += 1;
                    continue;
                }
                let a0 = a;
                a += 1;
                while a < nx && cell(a, b) {
                    a += 1;
                }
                row_runs.push((b, a0, a));
            }
        }
    } else {
        let mut open_start: HashMap<usize, usize> = HashMap::new();
        for_each_occupied_coarse_cell(gx, gy, divided_blocks, cell, budget, |a, b| {
            if a == 0 || !cell(a - 1, b) {
                open_start.insert(b, a);
            }
            if a + 1 == nx || !cell(a + 1, b) {
                let a0 = open_start.remove(&b).expect("open horizontal run");
                row_runs.push((b, a0, a + 1));
            }
        })?;
        sort_budgeted_by(&mut row_runs, Ord::cmp, || budget.take_step())?;
    }
    Ok(row_runs)
}

fn merge_row_into_traps(
    b: usize,
    cur_runs: &[(usize, usize, usize)],
    prev_row: &[usize],
    traps: &mut Vec<Trap>,
    portals: &mut Vec<Portal>,
    by_b0: &mut HashMap<usize, Vec<usize>>,
    by_b1: &mut HashMap<usize, Vec<usize>>,
) -> Vec<usize> {
    let mut merged = vec![false; prev_row.len()];
    let mut cur_row: Vec<usize> = Vec::with_capacity(cur_runs.len());
    let mut p = 0usize;
    for &(_, a0, a1) in cur_runs {
        while p < prev_row.len() && traps[prev_row[p]].a1 <= a0 {
            p += 1;
        }
        if p < prev_row.len() && traps[prev_row[p]].a0 == a0 && traps[prev_row[p]].a1 == a1 {
            let tid = prev_row[p];
            traps[tid].b1 = b + 1;
            merged[p] = true;
            cur_row.push(tid);
            p += 1;
            continue;
        }
        let tid = traps.len();
        traps.push(Trap {
            a0,
            a1,
            b0: b,
            b1: b + 1,
        });
        by_b0.entry(b).or_default().push(tid);
        cur_row.push(tid);
        while p < prev_row.len() && traps[prev_row[p]].a0 < a1 {
            let lower = prev_row[p];
            let ol = a0.max(traps[lower].a0);
            let or = a1.min(traps[lower].a1);
            if ol < or {
                portals.push(Portal {
                    upper: tid,
                    lower,
                    a0: ol,
                    a1: or,
                    b,
                });
            }
            if traps[lower].a1 <= a1 {
                p += 1;
            } else {
                break;
            }
        }
    }
    if !prev_row.is_empty() {
        let ended = by_b1.entry(b).or_default();
        for (&tid, &was_merged) in prev_row.iter().zip(&merged) {
            if !was_merged {
                ended.push(tid);
            }
        }
    }
    cur_row
}

struct HeavyLightCorridors {
    corridors: Vec<CorridorTree>,
    corridor_ref: Vec<Option<(usize, usize)>>,
}

#[allow(clippy::too_many_arguments)]
fn build_heavy_light_corridors(
    n: usize,
    rising: bool,
    active_out: &[Vec<DirPortal>],
    targets: &[Vec<(usize, usize)>],
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    right_len: usize,
    budget: &mut DiagonalBudget,
) -> Result<HeavyLightCorridors, Raised> {
    // Heavy-light decomposition of the out-degree-1 forest: every node with
    // `active_out[u].len() == 1` lies on a unique heavy path compressed into
    // a target-aware `CorridorTree`. Any root-to-branch path crosses at most
    // `floor(log2(n))` light transitions between corridors.
    budget.take_steps(n.saturating_mul(2).saturating_add(right_len))?;
    let mut sub_size = vec![1usize; n];
    let mut heavy_child = vec![usize::MAX; n];
    for step in 0..n {
        let u = if rising { step } else { n - 1 - step };
        if active_out[u].len() != 1 {
            continue;
        }
        let p = active_out[u][0].next;
        if active_out[p].len() == 1 {
            sub_size[p] += sub_size[u];
            if heavy_child[p] == usize::MAX || sub_size[u] > sub_size[heavy_child[p]] {
                heavy_child[p] = u;
            }
        }
    }
    let mut corridors: Vec<CorridorTree> = Vec::new();
    let mut corridor_ref: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut chain_rows: Vec<CorridorRow> = Vec::new();
    for start in 0..n {
        if active_out[start].len() != 1 || heavy_child[start] != usize::MAX {
            continue;
        }
        chain_rows.clear();
        let mut cur = start;
        let dest = loop {
            let e = active_out[cur][0];
            let y = gy[e.b].1;
            let tgts = &targets[cur];
            let row_max_a = tgts.last().map_or(0, |&(qa, _)| qa);
            let mut left_target = None;
            let mut right_target = None;
            for &(qa, _) in tgts {
                if qa < e.a0 {
                    left_target = Some((gx[qa].1, y));
                } else {
                    debug_assert!(qa >= e.a1);
                    if right_target.is_none() {
                        right_target = Some((gx[qa].1, y));
                    }
                }
            }
            chain_rows.push(CorridorRow {
                tid: cur,
                l: gx[e.a0].1,
                r: gx[e.a1].1,
                y,
                max_target_a: row_max_a,
                left_target,
                right_target,
            });
            let next = e.next;
            if active_out[next].len() == 1 && heavy_child[next] == cur {
                cur = next;
            } else {
                break next;
            }
        };
        if chain_rows.len() < 2 {
            continue;
        }
        let cid = corridors.len();
        corridors.push(CorridorTree::build(&chain_rows, dest, budget)?);
        for (offset, row) in chain_rows.iter().enumerate() {
            corridor_ref[row.tid] = Some((cid, offset));
        }
    }
    Ok(HeavyLightCorridors {
        corridors,
        corridor_ref,
    })
}

/// Horizontal trapezoidal decomposition of the coarse-grid union: maximal
/// horizontal runs merged across identical consecutive rows, plus the planar
/// DAG of horizontal portals between vertically adjacent trapezoids.
pub(super) struct TrapezoidMap {
    traps: Vec<Trap>,
    portals: Vec<Portal>,
    by_b0: HashMap<usize, Vec<usize>>,
    by_b1: HashMap<usize, Vec<usize>>,
}

impl TrapezoidMap {
    pub(super) fn build<F: Fn(usize, usize) -> bool>(
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        divided_blocks: &[(usize, usize, usize, usize)],
        cell: &F,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        let row_runs = collect_row_runs(gx, gy, divided_blocks, cell, budget)?;
        budget.take_steps(row_runs.len().saturating_mul(5))?;
        let mut traps: Vec<Trap> = Vec::new();
        let mut portals: Vec<Portal> = Vec::new();
        let mut by_b0: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut by_b1: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut prev_row: Vec<usize> = Vec::new();
        let mut prev_b: Option<usize> = None;

        let mut i = 0usize;
        while i < row_runs.len() {
            let b = row_runs[i].0;
            let row_start = i;
            while i < row_runs.len() && row_runs[i].0 == b {
                i += 1;
            }
            if let Some(pb) = prev_b
                && b != pb + 1
            {
                by_b1.entry(pb + 1).or_default().extend(&prev_row);
                prev_row.clear();
            }
            prev_row = merge_row_into_traps(
                b,
                &row_runs[row_start..i],
                &prev_row,
                &mut traps,
                &mut portals,
                &mut by_b0,
                &mut by_b1,
            );
            prev_b = Some(b);
        }
        if let Some(pb) = prev_b {
            by_b1.entry(pb + 1).or_default().extend(&prev_row);
        }
        Ok(Self {
            traps,
            portals,
            by_b0,
            by_b1,
        })
    }

    fn find_on_edge(
        &self,
        map: &HashMap<usize, Vec<usize>>,
        a: usize,
        b: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<usize, Raised> {
        let list = &map[&b];
        budget.take_steps(binary_search_steps(list.len()))?;
        let idx = list.partition_point(|&tid| self.traps[tid].a0 < a) - 1;
        Ok(list[idx])
    }

    fn build_reachability_dag(
        &self,
        left: &[Concave],
        right: &[Concave],
        rising: bool,
        budget: &mut DiagonalBudget,
    ) -> Result<ReachabilityDag, Raised> {
        let n = self.traps.len();
        budget.take_steps(
            n.saturating_mul(4)
                .saturating_add(self.portals.len().saturating_mul(2))
                .saturating_add(left.len())
                .saturating_add(right.len()),
        )?;

        let mut targets: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        let target_map = if rising { &self.by_b1 } else { &self.by_b0 };
        for (ri, q) in right.iter().enumerate() {
            let tid = self.find_on_edge(target_map, q.a, q.b, budget)?;
            targets[tid].push((q.a, ri));
        }

        let mut raw_out: Vec<Vec<DirPortal>> = vec![Vec::new(); n];
        for &p in &self.portals {
            if rising {
                raw_out[p.lower].push(DirPortal {
                    a0: p.a0,
                    a1: p.a1,
                    b: p.b,
                    next: p.upper,
                });
            } else {
                raw_out[p.upper].push(DirPortal {
                    a0: p.a0,
                    a1: p.a1,
                    b: p.b,
                    next: p.lower,
                });
            }
        }

        // `lower < upper` always holds in `traps`, so `0..n` is a valid
        // bottom-up topological order for falling and `(0..n).rev()` for rising.
        // Because every diagonal ray moves strictly right (`x_q > x_* > gx[e.a0]`),
        // a portal `e` can reach a target only when `e.a0 < max_target_a[e.next]`.
        let mut has_target = vec![false; n];
        let mut max_target_a = vec![0usize; n];
        let mut active_out: Vec<Vec<DirPortal>> = vec![Vec::new(); n];
        for step in 0..n {
            let tid = if rising { n - 1 - step } else { step };
            if let Some(&(last_a, _)) = targets[tid].last() {
                has_target[tid] = true;
                max_target_a[tid] = last_a;
            }
            let mut kept = Vec::new();
            for &e in &raw_out[tid] {
                if has_target[e.next] && e.a0 < max_target_a[e.next] {
                    has_target[tid] = true;
                    max_target_a[tid] = max_target_a[tid].max(max_target_a[e.next]);
                    kept.push(e);
                }
            }
            active_out[tid] = kept;
        }

        let mut sources: Vec<(usize, usize, usize, usize)> = Vec::new();
        let source_map = if rising { &self.by_b0 } else { &self.by_b1 };
        for (li, p) in left.iter().enumerate() {
            let tid = self.find_on_edge(source_map, p.a, p.b, budget)?;
            if has_target[tid] && p.a < max_target_a[tid] {
                sources.push((tid, p.a, p.b, li));
            }
        }

        Ok(ReachabilityDag {
            sources,
            targets,
            active_out,
            max_target_a,
        })
    }

    pub(super) fn index_direction(
        &self,
        left: &[Concave],
        right: &[Concave],
        rising: bool,
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        budget: &mut DiagonalBudget,
    ) -> Result<DirectionIndex, Raised> {
        let dag = self.build_reachability_dag(left, right, rising, budget)?;
        let HeavyLightCorridors {
            corridors,
            corridor_ref,
        } = build_heavy_light_corridors(
            self.traps.len(),
            rising,
            &dag.active_out,
            &dag.targets,
            gx,
            gy,
            right.len(),
            budget,
        )?;
        Ok(DirectionIndex {
            sources: dag.sources,
            targets: dag.targets,
            active_out: dag.active_out,
            max_target_a: dag.max_target_a,
            corridors,
            corridor_ref,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn visit_visible(
        &self,
        index: &DirectionIndex,
        gx: &[(usize, i128)],
        gy: &[(usize, i128)],
        rising: bool,
        budget: &mut DiagonalBudget,
        mut visit: impl FnMut(usize, usize, &mut DiagonalBudget) -> Result<(), Raised>,
    ) -> Result<(), Raised> {
        let mut stack: Vec<(usize, Ray, Option<Ray>)> = Vec::new();
        for &(start_tid, pa, pb, li) in &index.sources {
            let x_p = gx[pa].1;
            let y_p = gy[pb].1;
            stack.clear();
            stack.push((start_tid, (0u128, 1u128), None));
            while let Some((tid, min_ray, max_ray)) = stack.pop() {
                budget.take_step()?;
                if pa >= index.max_target_a[tid] {
                    continue;
                }
                if let Some((cid, offset)) = index.corridor_ref[tid] {
                    let corridor = &index.corridors[cid];
                    let ctx = TraverseCtx {
                        pa,
                        x_p,
                        y_p,
                        targets: &index.targets,
                        active_out: &index.active_out,
                        gx,
                        gy,
                    };
                    if let Some((nmin, nmax)) = corridor.traverse_suffix(
                        0,
                        offset,
                        min_ray,
                        max_ray,
                        false,
                        &ctx,
                        budget,
                        &mut |ri, budget| visit(li, ri, budget),
                    )? && pa < index.max_target_a[corridor.dest]
                    {
                        stack.push((corridor.dest, nmin, nmax));
                    }
                    continue;
                }
                let tgts = &index.targets[tid];
                if !tgts.is_empty() {
                    let y_t = gy[if rising {
                        self.traps[tid].b1
                    } else {
                        self.traps[tid].b0
                    }]
                    .1;
                    let dy = y_t.abs_diff(y_p);
                    visit_row_targets(
                        tgts,
                        x_p,
                        dy,
                        min_ray,
                        max_ray,
                        gx,
                        budget,
                        &mut |ri, budget| visit(li, ri, budget),
                    )?;
                }
                let portals = &index.active_out[tid];
                if portals.is_empty() {
                    continue;
                }
                let y_e = gy[portals[0].b].1;
                let dy = y_e.abs_diff(y_p);
                budget.take_steps(2 * binary_search_steps(portals.len()))?;
                let lo = portals.partition_point(|e| {
                    let r = gx[e.a1].1;
                    r <= x_p || cmp_ray((r.abs_diff(x_p), dy), min_ray) != Ordering::Greater
                });
                let hi = match max_ray {
                    None => portals.len(),
                    Some(mr) => {
                        lo + portals[lo..].partition_point(|e| {
                            let l = gx[e.a0].1;
                            l <= x_p || cmp_ray((l.abs_diff(x_p), dy), mr) == Ordering::Less
                        })
                    }
                };
                for e in &portals[lo..hi] {
                    budget.take_step()?;
                    if pa >= index.max_target_a[e.next] {
                        continue;
                    }
                    if let Some((nmin, nmax)) =
                        narrow_single_portal(gx[e.a0].1, gx[e.a1].1, x_p, dy, min_ray, max_ray)
                    {
                        stack.push((e.next, nmin, nmax));
                    }
                }
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn visit_row_targets(
    tgts: &[(usize, usize)],
    x_p: i128,
    dy: u128,
    min_ray: Ray,
    max_ray: Option<Ray>,
    gx: &[(usize, i128)],
    budget: &mut DiagonalBudget,
    visit_target: &mut impl FnMut(usize, &mut DiagonalBudget) -> Result<(), Raised>,
) -> Result<(), Raised> {
    if tgts.is_empty() {
        return Ok(());
    }
    budget.take_steps(2 * binary_search_steps(tgts.len()))?;
    let lo = tgts.partition_point(|&(qa, _)| {
        let xq = gx[qa].1;
        xq <= x_p || cmp_ray((xq.abs_diff(x_p), dy), min_ray) != Ordering::Greater
    });
    let hi = match max_ray {
        None => tgts.len(),
        Some(mr) => {
            lo + tgts[lo..].partition_point(|&(qa, _)| {
                let xq = gx[qa].1;
                cmp_ray((xq.abs_diff(x_p), dy), mr) == Ordering::Less
            })
        }
    };
    for &(_, ri) in &tgts[lo..hi] {
        budget.take_step()?;
        visit_target(ri, budget)?;
    }
    Ok(())
}

fn narrow_single_portal(
    l: i128,
    r: i128,
    x_p: i128,
    dy: u128,
    min_ray: Ray,
    max_ray: Option<Ray>,
) -> Option<(Ray, Option<Ray>)> {
    if r <= x_p {
        return None;
    }
    let nmin = if l > x_p {
        let cand = (l.abs_diff(x_p), dy);
        if cmp_ray(cand, min_ray) == Ordering::Greater {
            cand
        } else {
            min_ray
        }
    } else {
        min_ray
    };
    let r_ray = (r.abs_diff(x_p), dy);
    let nmax = Some(match max_ray {
        None => r_ray,
        Some(cur) if cmp_ray(r_ray, cur) == Ordering::Less => r_ray,
        Some(cur) => cur,
    });
    if let Some(mr) = nmax
        && cmp_ray(nmin, mr) == Ordering::Less
    {
        Some((nmin, nmax))
    } else {
        None
    }
}

fn left_hull_max_ray(
    left_hull: &[(i128, i128)],
    x_p: i128,
    y_p: i128,
    budget: &mut DiagonalBudget,
) -> Result<Option<Ray>, Raised> {
    let Some(&(last_l, _)) = left_hull.last() else {
        return Ok(None);
    };
    if last_l <= x_p {
        return Ok(None);
    }
    budget.take_steps(binary_search_steps(left_hull.len()))?;
    let mut lo = 0usize;
    let mut hi = left_hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (l0, y0) = left_hull[mid];
        let (l1, y1) = left_hull[mid + 1];
        let go_right = l1 <= x_p
            || l0 <= x_p
            || cmp_ray(
                (l1.abs_diff(x_p), y1.abs_diff(y_p)),
                (l0.abs_diff(x_p), y0.abs_diff(y_p)),
            ) == Ordering::Greater;
        if go_right {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let (l_best, y_best) = left_hull[lo];
    Ok(Some((l_best.abs_diff(x_p), y_best.abs_diff(y_p))))
}

fn right_hull_min_ray(
    right_hull: &[(i128, i128)],
    x_p: i128,
    y_p: i128,
    budget: &mut DiagonalBudget,
) -> Result<Ray, Raised> {
    budget.take_steps(binary_search_steps(right_hull.len()))?;
    let mut lo = 0usize;
    let mut hi = right_hull.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let (r0, y0) = right_hull[mid];
        let (r1, y1) = right_hull[mid + 1];
        if cmp_ray(
            (r1.abs_diff(x_p), y1.abs_diff(y_p)),
            (r0.abs_diff(x_p), y0.abs_diff(y_p)),
        ) == Ordering::Less
        {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let (r_best, y_best) = right_hull[lo];
    Ok((r_best.abs_diff(x_p), y_best.abs_diff(y_p)))
}

/// Narrows an open visibility wedge `(min_ray, max_ray)` from `(x_p, y_p)`
/// through a `PortalHull` via binary search on its left and right convex
/// hulls. Returns `None` if the narrowed open wedge is empty.
fn narrow_hull_wedge(
    hull: &PortalHull,
    x_p: i128,
    y_p: i128,
    mut min_ray: Ray,
    mut max_ray: Option<Ray>,
    budget: &mut DiagonalBudget,
) -> Result<Option<(Ray, Option<Ray>)>, Raised> {
    if hull.right_hull[0].0 <= x_p {
        return Ok(None);
    }
    if let Some(cand) = left_hull_max_ray(&hull.left_hull, x_p, y_p, budget)?
        && cmp_ray(cand, min_ray) == Ordering::Greater
    {
        min_ray = cand;
    }
    let cand = right_hull_min_ray(&hull.right_hull, x_p, y_p, budget)?;
    max_ray = Some(match max_ray {
        None => cand,
        Some(cur) if cmp_ray(cand, cur) == Ordering::Less => cand,
        Some(cur) => cur,
    });
    if let Some(mr) = max_ray
        && cmp_ray(min_ray, mr) != Ordering::Less
    {
        return Ok(None);
    }
    Ok(Some((min_ray, max_ray)))
}

/// Exact `O(L + R)` check for whether any staggered pair `(p, q)` exists with
/// `p.a < q.a` and `q.b > p.b` (`rising`) or `q.b < p.b` (`!rising`), given
/// `left` and `right` sorted ascending by `(a, b)`.
pub(super) fn has_staggered_pair(
    left: &[Concave],
    right: &[Concave],
    rising: bool,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    if left.is_empty() || right.is_empty() {
        return Ok(false);
    }
    if left[0].a >= right[right.len() - 1].a {
        return Ok(false);
    }
    budget.take_steps(left.len().saturating_add(right.len()))?;
    let mut r = right.len();
    let mut extreme_b: Option<usize> = None;
    for p in left.iter().rev() {
        while r > 0 && right[r - 1].a > p.a {
            r -= 1;
            let b = right[r].b;
            extreme_b = Some(match extreme_b {
                None => b,
                Some(cur) if rising => cur.max(b),
                Some(cur) => cur.min(b),
            });
        }
        if let Some(eb) = extreme_b
            && ((rising && eb > p.b) || (!rising && eb < p.b))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Reference brute-force strict-interior visibility check on the exact integer
/// union of `rects`, for test verification against [`TrapezoidMap::visit_visible`].
#[cfg(test)]
pub(crate) fn brute_force_visible_diagonals(
    rects: &[Rect],
    _size: f64,
    _aspect: f64,
) -> Vec<(i64, i64, i64, i64, bool)> {
    let mut ex: Vec<i64> = Vec::new();
    let mut ey: Vec<i64> = Vec::new();
    for r in rects {
        if r.x0 < r.x1 && r.y0 < r.y1 {
            ex.push(r.x0);
            ex.push(r.x1);
            ey.push(r.y0);
            ey.push(r.y1);
        }
    }
    ex.sort_unstable();
    ex.dedup();
    ey.sort_unstable();
    ey.dedup();
    if ex.len() < 3 || ey.len() < 3 {
        return Vec::new();
    }
    let (nx, ny) = (ex.len() - 1, ey.len() - 1);
    let mut inside = vec![false; nx * ny];
    for r in rects {
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            continue;
        }
        let i0 = ex.binary_search(&r.x0).expect("x0");
        let i1 = ex.binary_search(&r.x1).expect("x1");
        let j0 = ey.binary_search(&r.y0).expect("y0");
        let j1 = ey.binary_search(&r.y1).expect("y1");
        for i in i0..i1 {
            for j in j0..j1 {
                inside[i * ny + j] = true;
            }
        }
    }
    let gx: Vec<(usize, i128)> = ex
        .iter()
        .enumerate()
        .map(|(a, &x)| (a, i128::from(x)))
        .collect();
    let gy: Vec<(usize, i128)> = ey
        .iter()
        .enumerate()
        .map(|(b, &y)| (b, i128::from(y)))
        .collect();
    let cell = |a: usize, b: usize| -> bool { inside[a * ny + b] };
    let mut nw = Vec::new();
    let mut se = Vec::new();
    let mut sw = Vec::new();
    let mut ne = Vec::new();
    for a in 1..nx {
        for b in 1..ny {
            let (c_sw, c_se, c_nw, c_ne) = (
                cell(a - 1, b - 1),
                cell(a, b - 1),
                cell(a - 1, b),
                cell(a, b),
            );
            if !c_nw && c_sw && c_se && c_ne {
                nw.push((a, b));
            } else if !c_se && c_sw && c_nw && c_ne {
                se.push((a, b));
            } else if !c_sw && c_se && c_nw && c_ne {
                sw.push((a, b));
            } else if !c_ne && c_sw && c_se && c_nw {
                ne.push((a, b));
            }
        }
    }
    let mut out = Vec::new();
    for &(a0, b0) in &nw {
        for &(a1, b1) in &se {
            if a0 < a1 && b0 > b1 && visible_falling(&gx, &gy, &cell, a0, b0, a1, b1) {
                out.push((ex[a0], ey[b0], ex[a1], ey[b1], false));
            }
        }
    }
    for &(a0, b0) in &sw {
        for &(a1, b1) in &ne {
            if a0 < a1 && b0 < b1 && visible_rising(&gx, &gy, &cell, a0, b0, a1, b1) {
                out.push((ex[a0], ey[b0], ex[a1], ey[b1], true));
            }
        }
    }
    out.sort_unstable();
    out
}

/// Whether the open segment from `(a0, b0)` to `(a1, b1)` (`a0 < a1`,
/// `b0 > b1`) lies strictly inside the union on the edge grid.
#[cfg(test)]
fn visible_falling(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    cell: &impl Fn(usize, usize) -> bool,
    a0: usize,
    b0: usize,
    a1: usize,
    b1: usize,
) -> bool {
    let (x0, y0) = (gx[a0].1, gy[b0].1);
    let dx = gx[a1].1.abs_diff(x0);
    let dy = y0.abs_diff(gy[b1].1);
    let (mut i, mut j) = (a0, b0 - 1);
    while i < a1 - 1 || j > b1 {
        let lhs = mul_u65_u65(gx[i + 1].1.abs_diff(x0), dy);
        let rhs = mul_u65_u65(y0.abs_diff(gy[j].1), dx);
        match lhs.cmp(&rhs) {
            Ordering::Less => {
                i += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Greater => {
                j -= 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Equal => {
                if !cell(i + 1, j) || !cell(i, j - 1) || !cell(i + 1, j - 1) {
                    return false;
                }
                i += 1;
                j -= 1;
            }
        }
    }
    true
}

/// Whether the open segment from `(a0, b0)` to `(a1, b1)` (`a0 < a1`,
/// `b0 < b1`) lies strictly inside the union on the edge grid.
#[cfg(test)]
fn visible_rising(
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    cell: &impl Fn(usize, usize) -> bool,
    a0: usize,
    b0: usize,
    a1: usize,
    b1: usize,
) -> bool {
    let (x0, y0) = (gx[a0].1, gy[b0].1);
    let dx = gx[a1].1.abs_diff(x0);
    let dy = gy[b1].1.abs_diff(y0);
    let (mut i, mut j) = (a0, b0);
    while i < a1 - 1 || j < b1 - 1 {
        let lhs = mul_u65_u65(gx[i + 1].1.abs_diff(x0), dy);
        let rhs = mul_u65_u65(gy[j + 1].1.abs_diff(y0), dx);
        match lhs.cmp(&rhs) {
            Ordering::Less => {
                i += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Greater => {
                j += 1;
                if !cell(i, j) {
                    return false;
                }
            }
            Ordering::Equal => {
                if !cell(i + 1, j) || !cell(i, j + 1) || !cell(i + 1, j + 1) {
                    return false;
                }
                i += 1;
                j += 1;
            }
        }
    }
    true
}

#[cfg(test)]
#[path = "visibility_tests.rs"]
mod tests;
