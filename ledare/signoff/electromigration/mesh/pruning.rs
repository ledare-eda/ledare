// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Sound KCL orthogonal-cutset pruning certificates, coarse edge-grid crossing
//! sums, solid-box overhang walks, and post-cut final-node pruning rules
//! (single-node inlet, subtree-pruned orthogonal split, and stacked-cut wire
//! pad) for diagonal cross-sections.

use std::collections::HashMap;

use geometry::Rect;

use super::trees::{LazyRectTree, RectTree, SpecialTree, rects_overlap};
use super::visibility::{Concave, TrapezoidMap};
use super::{DiagonalBudget, MOST_PREFIX_ENTRIES, Mesh, RawMesh, Span, SpecialNode, searchsorted};
use crate::Raised;
use crate::exact::{
    binary_search_steps, bvh_build_steps, is_exact_f64, next_up_pos, sign_side_doubled,
    sort_budgeted_by,
};

/// Upper-bound conversion of `w: u128` to `f64` (rounding toward `+∞`).
fn u128_to_f64_up(w: u128) -> f64 {
    let f = w as f64;
    if !f.is_finite() {
        return f64::INFINITY;
    }
    if (f as u128) < w { next_up_pos(f) } else { f }
}

/// Sound upper-bound test guaranteeing `factor * sum_i Span::Axis::length(S_i) <= diag_len`,
/// where `w_reported` is the exact integer sum of `high - low` across the
/// cutset's reported mesh lines (`xs`/`ys`, each exact integers as `i128`).
pub(super) fn cutset_fits(w_reported: u128, factor: f64, diag_len: f64) -> bool {
    if !factor.is_finite() || factor < 1.0 || !diag_len.is_finite() || diag_len <= 0.0 {
        return false;
    }
    if w_reported == 0 {
        return true;
    }
    let w_f = if w_reported <= (1u128 << 53) {
        w_reported as f64
    } else {
        next_up_pos(u128_to_f64_up(w_reported))
    };
    let scaled = if factor == 1.0 {
        w_f
    } else {
        next_up_pos(w_f * factor)
    };
    scaled <= diag_len
}

/// A geometrically closed region on one side of a diagonal bounded by
/// orthogonal cross-sections of total width `<= |pq|`, in both rounded mesh
/// coordinates and mesh grid indices.
#[derive(Clone, Copy)]
pub(crate) struct CertBox {
    pub frect: [f64; 4],
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
}

impl CertBox {
    pub(super) fn new(xs: &[f64], ys: &[f64], i0: usize, i1: usize, j0: usize, j1: usize) -> Self {
        Self {
            frect: [xs[i0], ys[j0], xs[i1], ys[j1]],
            i0,
            i1,
            j0,
            j1,
        }
    }

    fn contains(self, bi: usize, bj: usize) -> bool {
        self.i0 <= bi && bi < self.i1 && self.j0 <= bj && bj < self.j1
    }

    fn wholly_contains(self, s: &SpecialNode) -> bool {
        self.i0 <= s.i_min && s.i_max < self.i1 && self.j0 <= s.j_min && s.j_max < self.j1
    }

    fn overlaps_bbox(self, s: &SpecialNode) -> bool {
        s.i_min < self.i1 && self.i0 <= s.i_max && s.j_min < self.j1 && self.j0 <= s.j_max
    }

    fn query_rect(self) -> Rect {
        Rect {
            x0: self.i0 as i64,
            y0: self.j0 as i64,
            x1: self.i1 as i64,
            y1: self.j1 as i64,
        }
    }
}

/// A straight wire segment with dead-end pad enclosure lips on both sides
/// whose full pad width is `<= |pq|`.
#[derive(Clone, Copy)]
pub(crate) struct PadCert {
    pub box_: CertBox,
    pub horizontal_wire: bool,
}

/// Coarse edge-grid lines `(mesh_idx, reported_nm)` and cached reported-width
/// crossing prefix sums retained on a `RawMesh` only when it has candidate
/// diagonals, for O(1) post-cut KCL orthogonal-split pruning.
pub(crate) struct SplitGrid {
    pub(super) gx: Vec<(usize, i128)>,
    pub(super) gy: Vec<(usize, i128)>,
    pub(super) v_pre: HashMap<usize, Vec<u128>>,
    pub(super) h_pre: HashMap<usize, Vec<u128>>,
}

impl SplitGrid {
    fn v_sum(
        &self,
        a: usize,
        b0: usize,
        b1: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if b0 >= b1 {
            return Ok(0);
        }
        if let Some(pre) = self.v_pre.get(&a) {
            return Ok(pre[b1] - pre[b0]);
        }
        let mut sum = 0u128;
        for b in b0..b1 {
            budget.take_step()?;
            if cell(a - 1, b) && cell(a, b) {
                sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
            }
        }
        Ok(sum)
    }

    fn h_sum(
        &self,
        b: usize,
        a0: usize,
        a1: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if a0 >= a1 {
            return Ok(0);
        }
        if let Some(pre) = self.h_pre.get(&b) {
            return Ok(pre[a1] - pre[a0]);
        }
        let mut sum = 0u128;
        for a in a0..a1 {
            budget.take_step()?;
            if cell(a, b - 1) && cell(a, b) {
                sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
            }
        }
        Ok(sum)
    }
}

/// A diagonal cross-section between two opposing concave corners, by their
/// coarse edge-grid indices `(ap, bp)`, `(aq, bq)`, mesh grid indices `(ip, jp)`
/// and `(iq, jq)` with `ip < iq`, and exact mesh-grid integer coordinates
/// `(x0, y0) -> (x1, y1)`. `rising` is true for `SW-out -> NE-out` (`jp < jq`)
/// and false for `NW-out -> SE-out` (`jp > jq`).
#[derive(Clone, Copy)]
pub(crate) struct DiagonalCut {
    pub ap: usize,
    pub bp: usize,
    pub aq: usize,
    pub bq: usize,
    pub ip: usize,
    pub jp: usize,
    pub iq: usize,
    pub jq: usize,
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
    pub rising: bool,
    pub low_cert: Option<CertBox>,
    pub high_cert: Option<CertBox>,
    pub pad_cert: Option<PadCert>,
}

/// Cached midpoint-relative box geometry for a `DiagonalCut`, shared across
/// post-cut pruning (`pruning.rs`) and cut finalization (`finalize.rs`).
#[derive(Clone, Copy)]
pub(super) struct DiagGeom {
    pub(super) ip: usize,
    pub(super) iq: usize,
    pub(super) j_lo: usize,
    pub(super) j_hi: usize,
    pub(super) x_p: f64,
    pub(super) x_q: f64,
    pub(super) y_lo: f64,
    pub(super) y_hi: f64,
    pub(super) dx: f64,
    pub(super) h: f64,
    pub(super) rising: bool,
}

impl DiagGeom {
    pub(super) fn new(mesh: &Mesh, diag: &DiagonalCut) -> Self {
        let (x_p, x_q) = (mesh.xs[diag.ip], mesh.xs[diag.iq]);
        let (j_lo, j_hi) = (diag.jp.min(diag.jq), diag.jp.max(diag.jq));
        let (y_lo, y_hi) = (mesh.ys[j_lo], mesh.ys[j_hi]);
        Self {
            ip: diag.ip,
            iq: diag.iq,
            j_lo,
            j_hi,
            x_p,
            x_q,
            y_lo,
            y_hi,
            dx: x_q - x_p,
            h: y_hi - y_lo,
            rising: diag.rising,
        }
    }

    /// Evaluates the side of `(x, y)` relative to the diagonal box midpoint,
    /// avoiding cancellation at large coordinates.
    pub(super) fn eval_point(&self, x: f64, y: f64) -> f64 {
        let ox = (x - self.x_p) + (x - self.x_q);
        let oy = (y - self.y_lo) + (y - self.y_hi);
        if self.rising {
            ox * self.h - oy * self.dx
        } else {
            ox * self.h + oy * self.dx
        }
    }

    /// Whether cell rectangle `c` sits on the high side of the diagonal line.
    pub(super) fn rect_high(&self, c: [f64; 4]) -> bool {
        let ox = (c[0] - self.x_p) + (c[2] - self.x_q);
        let oy = (c[1] - self.y_lo) + (c[3] - self.y_hi);
        let value = if self.rising {
            ox * self.h - oy * self.dx
        } else {
            ox * self.h + oy * self.dx
        };
        value > 0.0
    }

    pub(super) fn geom_high(&self, mesh: &Mesh, k: usize, bi: usize, bj: usize) -> bool {
        if self.ip <= bi && bi < self.iq && self.j_lo <= bj && bj < self.j_hi {
            self.rect_high(mesh.cells[k])
        } else if self.rising {
            if (bi < self.ip && bj >= self.j_lo) || (bi < self.iq && bj >= self.j_hi) {
                false
            } else if (bi >= self.iq && bj < self.j_hi) || (bi >= self.ip && bj < self.j_lo) {
                true
            } else {
                self.rect_high(mesh.cells[k])
            }
        } else if (bi < self.ip && bj < self.j_hi) || (bi < self.iq && bj < self.j_lo) {
            false
        } else if (bi >= self.iq && bj >= self.j_lo) || (bi >= self.ip && bj >= self.j_hi) {
            true
        } else {
            self.rect_high(mesh.cells[k])
        }
    }

    pub(super) fn in_ambiguous(&self, bi: usize, bj: usize) -> bool {
        if self.rising {
            (bi < self.ip && bj < self.j_lo) || (bi >= self.iq && bj >= self.j_hi)
        } else {
            (bi < self.ip && bj >= self.j_hi) || (bi >= self.iq && bj < self.j_lo)
        }
    }

    pub(super) fn box_frect(&self) -> [f64; 4] {
        [self.x_p, self.y_lo, self.x_q, self.y_hi]
    }

    pub(super) fn box_cert(&self) -> CertBox {
        CertBox {
            frect: self.box_frect(),
            i0: self.ip,
            i1: self.iq,
            j0: self.j_lo,
            j1: self.j_hi,
        }
    }

    pub(super) fn box_query(&self) -> Rect {
        Rect {
            x0: self.ip as i64,
            y0: self.j_lo as i64,
            x1: self.iq as i64,
            y1: self.j_hi as i64,
        }
    }

    /// Exact IEEE-754 monotonicity check guaranteeing every cell in `c` has
    /// `target_high == false` when the subtree is pin-free and wholly inside `B`.
    fn subtree_all_low(&self, c: [f64; 4]) -> bool {
        if self.rising {
            self.eval_point(c[2], c[1]) <= 0.0
        } else {
            self.eval_point(c[2], c[3]) <= 0.0
        }
    }

    /// Exact IEEE-754 monotonicity check guaranteeing every cell in `c` has
    /// `target_high == true` when the subtree is pin-free and wholly inside `B`.
    fn subtree_all_high(&self, c: [f64; 4]) -> bool {
        if self.rising {
            self.eval_point(c[0], c[3]) > 0.0
        } else {
            self.eval_point(c[0], c[1]) > 0.0
        }
    }
}

/// Each original edge mapped to its first index in `lines`, deduplicated so
/// mesh indices and reported mesh-line coordinates (`lines[idx] as i128`)
/// strictly increase. Also returns whether every input `i64` edge was
/// represented losslessly in `f64`. Charges `budget` before allocating or
/// binary searching.
pub(super) fn edge_grid(
    edges: &[i64],
    lines: &[f64],
    count: usize,
    budget: &mut DiagonalBudget,
) -> Result<(Vec<(usize, i128)>, bool), Raised> {
    budget.take_steps(
        edges
            .len()
            .saturating_mul(binary_search_steps(lines.len()).max(1)),
    )?;
    let mut all_exact = true;
    let mut grid: Vec<(usize, i128)> = Vec::new();
    for &e in edges {
        if !is_exact_f64(e) {
            all_exact = false;
        }
        let idx = searchsorted(lines, e as f64, false).min(count);
        if grid.last().is_none_or(|&(last_idx, _)| last_idx != idx) {
            grid.push((idx, lines[idx] as i128));
        }
    }
    Ok((grid, all_exact))
}

/// Lazily cached prefix-sum or budgeted direct-scan evaluator for coarse-grid
/// orthogonal cross-section reported lengths along `x = gx[a]` and `y = gy[b]`.
/// A grid line's prefix table is built on demand only once direct scans on that
/// line would exceed its length (capped at `MOST_PREFIX_ENTRIES` total entries),
/// so unqueried or single-cell lines never waste budget or evict hot lines.
pub(super) struct CrossingSums<'a, F: Fn(usize, usize) -> bool> {
    gx: &'a [(usize, i128)],
    gy: &'a [(usize, i128)],
    cell: &'a F,
    /// Cached prefix sums for hot vertical grid lines `a`.
    pub(super) v_pre: HashMap<usize, Vec<u128>>,
    /// Cached prefix sums for hot horizontal grid lines `b`.
    pub(super) h_pre: HashMap<usize, Vec<u128>>,
    /// Cumulative direct-scan cells evaluated per uncached vertical/horizontal line.
    v_work: HashMap<usize, usize>,
    h_work: HashMap<usize, usize>,
    entries_used: usize,
}

impl<'a, F: Fn(usize, usize) -> bool> CrossingSums<'a, F> {
    pub(super) fn new(gx: &'a [(usize, i128)], gy: &'a [(usize, i128)], cell: &'a F) -> Self {
        Self {
            gx,
            gy,
            cell,
            v_pre: HashMap::new(),
            h_pre: HashMap::new(),
            v_work: HashMap::new(),
            h_work: HashMap::new(),
            entries_used: 0,
        }
    }

    fn v_cross(&self, a: usize, b: usize) -> bool {
        (self.cell)(a - 1, b) && (self.cell)(a, b)
    }

    fn h_cross(&self, a: usize, b: usize) -> bool {
        (self.cell)(a, b - 1) && (self.cell)(a, b)
    }

    fn v_sum(
        &mut self,
        a: usize,
        b0: usize,
        b1: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if b0 >= b1 {
            return Ok(0);
        }
        if let Some(pre) = self.v_pre.get(&a) {
            return Ok(pre[b1] - pre[b0]);
        }
        let ny = self.gy.len() - 1;
        let span = b1 - b0;
        let work = self.v_work.entry(a).or_insert(0);
        *work = work.saturating_add(span);
        if *work >= ny && self.entries_used.saturating_add(ny + 1) <= MOST_PREFIX_ENTRIES {
            budget.take_steps(ny + 1)?;
            let mut pre = Vec::with_capacity(ny + 1);
            let mut sum = 0u128;
            pre.push(0);
            for b in 0..ny {
                if (self.cell)(a - 1, b) && (self.cell)(a, b) {
                    sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
                }
                pre.push(sum);
            }
            self.entries_used += ny + 1;
            let ans = pre[b1] - pre[b0];
            self.v_pre.insert(a, pre);
            return Ok(ans);
        }
        let mut sum = 0u128;
        for b in b0..b1 {
            budget.take_step()?;
            if self.v_cross(a, b) {
                sum += self.gy[b + 1].1.abs_diff(self.gy[b].1);
            }
        }
        Ok(sum)
    }

    fn h_sum(
        &mut self,
        b: usize,
        a0: usize,
        a1: usize,
        budget: &mut DiagonalBudget,
    ) -> Result<u128, Raised> {
        if a0 >= a1 {
            return Ok(0);
        }
        if let Some(pre) = self.h_pre.get(&b) {
            return Ok(pre[a1] - pre[a0]);
        }
        let nx = self.gx.len() - 1;
        let span = a1 - a0;
        let work = self.h_work.entry(b).or_insert(0);
        *work = work.saturating_add(span);
        if *work >= nx && self.entries_used.saturating_add(nx + 1) <= MOST_PREFIX_ENTRIES {
            budget.take_steps(nx + 1)?;
            let mut pre = Vec::with_capacity(nx + 1);
            let mut sum = 0u128;
            pre.push(0);
            for a in 0..nx {
                if (self.cell)(a, b - 1) && (self.cell)(a, b) {
                    sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
                }
                pre.push(sum);
            }
            self.entries_used += nx + 1;
            let ans = pre[a1] - pre[a0];
            self.h_pre.insert(b, pre);
            return Ok(ans);
        }
        let mut sum = 0u128;
        for a in a0..a1 {
            budget.take_step()?;
            if self.h_cross(a, b) {
                sum += self.gx[a + 1].1.abs_diff(self.gx[a].1);
            }
        }
        Ok(sum)
    }
}

/// 2D prefix sum of outside (`!cell(a, b)`) coarse-grid cells, giving `O(1)`
/// solid-box visibility checks whenever `(nx + 1) * (ny + 1) <= MOST_PREFIX_ENTRIES`.
pub(super) struct EmptyGrid {
    stride: usize,
    pre: Vec<u32>,
}

impl EmptyGrid {
    pub(super) fn build(
        nx: usize,
        ny: usize,
        cell: &impl Fn(usize, usize) -> bool,
        budget: &mut DiagonalBudget,
    ) -> Result<Self, Raised> {
        let stride = ny + 1;
        let entries = (nx + 1).saturating_mul(stride);
        if entries > MOST_PREFIX_ENTRIES {
            return Ok(Self {
                stride: 0,
                pre: Vec::new(),
            });
        }
        budget.take_steps(entries)?;
        let mut pre = vec![0u32; entries];
        for a in 0..nx {
            let mut row_sum = 0u32;
            let prev_row = a * stride;
            let cur_row = (a + 1) * stride;
            for b in 0..ny {
                row_sum += u32::from(!cell(a, b));
                pre[cur_row + b + 1] = pre[prev_row + b + 1] + row_sum;
            }
        }
        Ok(Self { stride, pre })
    }

    fn has_table(&self) -> bool {
        !self.pre.is_empty()
    }

    fn is_solid_box(&self, a0: usize, b0: usize, a1: usize, b1: usize) -> bool {
        if self.pre.is_empty() {
            return false;
        }
        let s = self.stride;
        let empty = self.pre[a1 * s + b1] + self.pre[a0 * s + b0]
            - self.pre[a0 * s + b1]
            - self.pre[a1 * s + b0];
        empty == 0
    }
}

pub(super) fn walk_down(
    a: usize,
    b: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = 0usize;
        let mut hi = b - 1;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo) / 2;
            if empty_grid.is_solid_box(a - 1, mid, a + 1, b) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return Ok(lo);
    }
    let mut b_lo = b - 1;
    while b_lo > 0 && cell(a - 1, b_lo - 1) && cell(a, b_lo - 1) {
        budget.take_step()?;
        b_lo -= 1;
    }
    Ok(b_lo)
}

pub(super) fn walk_up(
    a: usize,
    b: usize,
    ny: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = b + 1;
        let mut hi = ny;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo).div_ceil(2);
            if empty_grid.is_solid_box(a - 1, b, a + 1, mid) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return Ok(lo);
    }
    let mut b_hi = b + 1;
    while b_hi < ny && cell(a - 1, b_hi) && cell(a, b_hi) {
        budget.take_step()?;
        b_hi += 1;
    }
    Ok(b_hi)
}

pub(super) fn walk_left(
    a: usize,
    b: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = 0usize;
        let mut hi = a - 1;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo) / 2;
            if empty_grid.is_solid_box(mid, b - 1, a, b + 1) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return Ok(lo);
    }
    let mut a_lo = a - 1;
    while a_lo > 0 && cell(a_lo - 1, b - 1) && cell(a_lo - 1, b) {
        budget.take_step()?;
        a_lo -= 1;
    }
    Ok(a_lo)
}

pub(super) fn walk_right(
    a: usize,
    b: usize,
    nx: usize,
    cell: &impl Fn(usize, usize) -> bool,
    empty_grid: &EmptyGrid,
    budget: &mut DiagonalBudget,
) -> Result<usize, Raised> {
    if empty_grid.has_table() {
        let mut lo = a + 1;
        let mut hi = nx;
        while lo < hi {
            budget.take_step()?;
            let mid = lo + (hi - lo).div_ceil(2);
            if empty_grid.is_solid_box(a, b - 1, mid, b + 1) {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        return Ok(lo);
    }
    let mut a_hi = a + 1;
    while a_hi < nx && cell(a_hi, b - 1) && cell(a_hi, b) {
        budget.take_step()?;
        a_hi += 1;
    }
    Ok(a_hi)
}

fn extend_up<F: Fn(usize, usize) -> bool>(
    a0: usize,
    a1: usize,
    mut b_top: usize,
    ny: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while b_top < ny && sums.h_sum(b_top, a0, a1, budget)? > 0 {
        budget.take_step()?;
        if sums.v_cross(a0, b_top) || sums.v_cross(a1, b_top) {
            return Ok(None);
        }
        b_top += 1;
    }
    Ok(Some(b_top))
}

fn extend_down<F: Fn(usize, usize) -> bool>(
    a0: usize,
    a1: usize,
    mut b_bot: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while b_bot > 0 && sums.h_sum(b_bot, a0, a1, budget)? > 0 {
        budget.take_step()?;
        if sums.v_cross(a0, b_bot - 1) || sums.v_cross(a1, b_bot - 1) {
            return Ok(None);
        }
        b_bot -= 1;
    }
    Ok(Some(b_bot))
}

fn extend_right<F: Fn(usize, usize) -> bool>(
    b0: usize,
    b1: usize,
    mut a_right: usize,
    nx: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while a_right < nx && sums.v_sum(a_right, b0, b1, budget)? > 0 {
        budget.take_step()?;
        if sums.h_cross(a_right, b0) || sums.h_cross(a_right, b1) {
            return Ok(None);
        }
        a_right += 1;
    }
    Ok(Some(a_right))
}

fn extend_left<F: Fn(usize, usize) -> bool>(
    b0: usize,
    b1: usize,
    mut a_left: usize,
    sums: &mut CrossingSums<'_, F>,
    budget: &mut DiagonalBudget,
) -> Result<Option<usize>, Raised> {
    while a_left > 0 && sums.v_sum(a_left, b0, b1, budget)? > 0 {
        budget.take_step()?;
        if sums.h_cross(a_left - 1, b0) || sums.h_cross(a_left - 1, b1) {
            return Ok(None);
        }
        a_left -= 1;
    }
    Ok(Some(a_left))
}

pub(super) struct PairCerts {
    pub(super) pruned: bool,
    pub(super) low_cert: Option<CertBox>,
    pub(super) high_cert: Option<CertBox>,
    pub(super) pad_cert: Option<PadCert>,
}

impl PairCerts {
    fn pruned() -> Self {
        Self {
            pruned: true,
            low_cert: None,
            high_cert: None,
            pad_cert: None,
        }
    }
}

struct CertRecorder<'a, 'b> {
    box_cert: CertBox,
    cut_tree: &'a RectTree,
    extra_obstacles: &'a mut LazyRectTree<'b>,
    low_cert: Option<CertBox>,
    high_cert: Option<CertBox>,
    box_touched: Option<bool>,
}

impl<'a, 'b> CertRecorder<'a, 'b> {
    fn new(
        box_cert: CertBox,
        cut_tree: &'a RectTree,
        extra_obstacles: &'a mut LazyRectTree<'b>,
    ) -> Self {
        Self {
            box_cert,
            cut_tree,
            extra_obstacles,
            low_cert: None,
            high_cert: None,
            box_touched: None,
        }
    }

    fn record(
        &mut self,
        is_high: bool,
        cert: CertBox,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        let touched = if self.box_touched == Some(true) {
            true
        } else {
            let hit = self.cut_tree.any_touches(&cert.frect, budget)?
                || self.extra_obstacles.any_touches(&cert.frect, budget)?;
            if cert.i0 == self.box_cert.i0
                && cert.i1 == self.box_cert.i1
                && cert.j0 == self.box_cert.j0
                && cert.j1 == self.box_cert.j1
            {
                self.box_touched = Some(hit);
            }
            hit
        };
        if !touched {
            return Ok(true);
        }
        let slot = if is_high {
            &mut self.high_cert
        } else {
            &mut self.low_cert
        };
        if slot.is_none() {
            *slot = Some(cert);
        }
        Ok(false)
    }

    fn finish(self, pad_cert: Option<PadCert>) -> PairCerts {
        PairCerts {
            pruned: false,
            low_cert: self.low_cert,
            high_cert: self.high_cert,
            pad_cert,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_pad_cert(
    first: Option<(CertBox, usize)>,
    second: Option<(CertBox, usize)>,
    axis_grid: &[(usize, i128)],
    horizontal_wire: bool,
    multi_factor: f64,
    diag_len: f64,
    xs: &[f64],
    ys: &[f64],
) -> Option<PadCert> {
    first.zip(second).and_then(|((a, end_a), (b, end_b))| {
        let w_rep = axis_grid[end_b].1.abs_diff(axis_grid[end_a].1);
        cutset_fits(w_rep, multi_factor, diag_len).then_some(PadCert {
            box_: CertBox::new(
                xs,
                ys,
                a.i0.min(b.i0),
                a.i1.max(b.i1),
                a.j0.min(b.j0),
                a.j1.max(b.j1),
            ),
            horizontal_wire,
        })
    })
}

/// Checks SW and NE box-boundary multi-section cutset certificates for a
/// falling diagonal (`p = NW-out`, `q = SE-out`, `q.b < p.b`). Returns `true`
/// if either box certificate already prunes `p -> q`.
#[allow(clippy::too_many_arguments)]
fn check_falling_box_certs<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    nx: usize,
    ny: usize,
    diag_len: f64,
    multi_factor: f64,
    sums: &mut CrossingSums<'_, F>,
    rec: &mut CertRecorder<'_, '_>,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    let box_cert = rec.box_cert;
    // 1. SW box-boundary multi-section cutset (low side).
    let west_contained = !(q.b > 0 && sums.v_cross(p.a, q.b - 1) && sums.v_cross(p.a, q.b));
    let south_contained = !(p.a > 0 && sums.h_cross(p.a - 1, q.b) && sums.h_cross(p.a, q.b));
    if west_contained && south_contained {
        let w = sums.v_sum(p.a, q.b, p.b, budget)? + sums.h_sum(q.b, p.a, q.a, budget)?;
        if cutset_fits(w, multi_factor, diag_len) && rec.record(false, box_cert, budget)? {
            return Ok(true);
        }
    }
    // 2. NE box-boundary multi-section cutset (high side).
    let north_contained = !(q.a < nx && sums.h_cross(q.a - 1, p.b) && sums.h_cross(q.a, p.b));
    let east_contained = !(p.b < ny && sums.v_cross(q.a, p.b - 1) && sums.v_cross(q.a, p.b));
    if north_contained && east_contained {
        let w = sums.h_sum(p.b, p.a, q.a, budget)? + sums.v_sum(q.a, q.b, p.b, budget)?;
        if cutset_fits(w, multi_factor, diag_len) && rec.record(true, box_cert, budget)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Checks West/South/North/East overhang certificates and dead-end pad
/// certificates for a falling diagonal (`p = NW-out`, `q = SE-out`).
#[allow(clippy::too_many_arguments)]
fn check_falling_overhang_and_pad_certs<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    diag_len: f64,
    multi_factor: f64,
    sums: &mut CrossingSums<'_, F>,
    mut rec: CertRecorder<'_, '_>,
    budget: &mut DiagonalBudget,
) -> Result<PairCerts, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    // 3. West overhang S_W = [p.v_end, p.b) on x = p.x (low side, same sign I_diag = +I_W).
    let mut west_cert: Option<(CertBox, usize)> = None;
    let w_west = gy[p.b].1.abs_diff(gy[p.v_end].1);
    if cutset_fits(w_west, 1.0, diag_len)
        && sums.v_sum(p.a, q.b, p.v_end, budget)? == 0
        && sums.v_sum(q.a, p.v_end, q.b, budget)? == 0
        && let Some(b_bot) = extend_down(p.a, q.a, p.v_end.min(q.b), sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, q.ix, gy[b_bot].0, p.iy);
        if rec.record(false, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        west_cert = Some((cert, b_bot));
    }
    // 4. South overhang S_S = [q.h_end, q.a) on y = q.y (low side, same sign I_diag = +I_S).
    let mut south_cert: Option<(CertBox, usize)> = None;
    let w_south = gx[q.a].1.abs_diff(gx[q.h_end].1);
    if cutset_fits(w_south, 1.0, diag_len)
        && sums.h_sum(q.b, p.a, q.h_end, budget)? == 0
        && sums.h_sum(p.b, q.h_end, p.a, budget)? == 0
        && let Some(a_left) = extend_left(q.b, p.b, q.h_end.min(p.a), sums, budget)?
    {
        let cert = CertBox::new(xs, ys, gx[a_left].0, q.ix, q.iy, p.iy);
        if rec.record(false, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        south_cert = Some((cert, a_left));
    }
    // 5. North overhang S_N = [p.a, p.h_end) on y = p.y (high side, same sign I_diag = +I_N).
    let mut north_cert: Option<(CertBox, usize)> = None;
    let w_north = gx[p.h_end].1.abs_diff(gx[p.a].1);
    if cutset_fits(w_north, 1.0, diag_len)
        && sums.h_sum(p.b, p.h_end, q.a, budget)? == 0
        && sums.h_sum(q.b, q.a, p.h_end, budget)? == 0
        && let Some(a_right) = extend_right(q.b, p.b, p.h_end.max(q.a), nx, sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, gx[a_right].0, q.iy, p.iy);
        if rec.record(true, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        north_cert = Some((cert, a_right));
    }
    // 6. East overhang S_E = [q.b, q.v_end) on x = q.x (high side, same sign I_diag = +I_E).
    let mut east_cert: Option<(CertBox, usize)> = None;
    let w_east = gy[q.v_end].1.abs_diff(gy[q.b].1);
    if cutset_fits(w_east, 1.0, diag_len)
        && sums.v_sum(q.a, q.v_end, p.b, budget)? == 0
        && sums.v_sum(p.a, p.b, q.v_end, budget)? == 0
        && let Some(b_top) = extend_up(p.a, q.a, q.v_end.max(p.b), ny, sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, q.ix, q.iy, gy[b_top].0);
        if rec.record(true, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        east_cert = Some((cert, b_top));
    }
    let h_pad = build_pad_cert(
        west_cert,
        east_cert,
        gy,
        true,
        multi_factor,
        diag_len,
        xs,
        ys,
    );
    let v_pad = build_pad_cert(
        south_cert,
        north_cert,
        gx,
        false,
        multi_factor,
        diag_len,
        xs,
        ys,
    );
    Ok(rec.finish(h_pad.or(v_pad)))
}

/// Checks NW and SE box-boundary multi-section cutset certificates for a
/// rising diagonal (`p = SW-out`, `q = NE-out`, `p.b < q.b`). Returns `true`
/// if either box certificate already prunes `p -> q`.
#[allow(clippy::too_many_arguments)]
fn check_rising_box_certs<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    nx: usize,
    ny: usize,
    diag_len: f64,
    multi_factor: f64,
    sums: &mut CrossingSums<'_, F>,
    rec: &mut CertRecorder<'_, '_>,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    let box_cert = rec.box_cert;
    // 1. NW box-boundary multi-section cutset (low side).
    let west_contained = !(q.b < ny && sums.v_cross(p.a, q.b - 1) && sums.v_cross(p.a, q.b));
    let north_contained = !(p.a > 0 && sums.h_cross(p.a - 1, q.b) && sums.h_cross(p.a, q.b));
    if west_contained && north_contained {
        let w = sums.v_sum(p.a, p.b, q.b, budget)? + sums.h_sum(q.b, p.a, q.a, budget)?;
        if cutset_fits(w, multi_factor, diag_len) && rec.record(false, box_cert, budget)? {
            return Ok(true);
        }
    }
    // 2. SE box-boundary multi-section cutset (high side).
    let south_contained = !(q.a < nx && sums.h_cross(q.a - 1, p.b) && sums.h_cross(q.a, p.b));
    let east_contained = !(p.b > 0 && sums.v_cross(q.a, p.b - 1) && sums.v_cross(q.a, p.b));
    if south_contained && east_contained {
        let w = sums.h_sum(p.b, p.a, q.a, budget)? + sums.v_sum(q.a, p.b, q.b, budget)?;
        if cutset_fits(w, multi_factor, diag_len) && rec.record(true, box_cert, budget)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Checks West/North/South/East overhang certificates and dead-end pad
/// certificates for a rising diagonal (`p = SW-out`, `q = NE-out`).
#[allow(clippy::too_many_arguments)]
fn check_rising_overhang_and_pad_certs<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    diag_len: f64,
    multi_factor: f64,
    sums: &mut CrossingSums<'_, F>,
    mut rec: CertRecorder<'_, '_>,
    budget: &mut DiagonalBudget,
) -> Result<PairCerts, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    // 3. West overhang S_W = [p.b, p.v_end) on x = p.x (low side, same sign I_diag = +I_W).
    let mut west_cert: Option<(CertBox, usize)> = None;
    let w_west = gy[p.v_end].1.abs_diff(gy[p.b].1);
    if cutset_fits(w_west, 1.0, diag_len)
        && sums.v_sum(p.a, p.v_end, q.b, budget)? == 0
        && sums.v_sum(q.a, q.b, p.v_end, budget)? == 0
        && let Some(b_top) = extend_up(p.a, q.a, p.v_end.max(q.b), ny, sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, q.ix, p.iy, gy[b_top].0);
        if rec.record(false, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        west_cert = Some((cert, b_top));
    }
    // 4. North overhang S_N = [q.h_end, q.a) on y = q.y (low side, opposite sign I_diag = -I_N).
    let mut north_cert: Option<(CertBox, usize)> = None;
    let w_north = gx[q.a].1.abs_diff(gx[q.h_end].1);
    if cutset_fits(w_north, multi_factor, diag_len)
        && sums.h_sum(q.b, p.a, q.h_end, budget)? == 0
        && sums.h_sum(p.b, q.h_end, p.a, budget)? == 0
        && let Some(a_left) = extend_left(p.b, q.b, q.h_end.min(p.a), sums, budget)?
    {
        let cert = CertBox::new(xs, ys, gx[a_left].0, q.ix, p.iy, q.iy);
        if rec.record(false, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        north_cert = Some((cert, a_left));
    }
    // 5. South overhang S_S = [p.a, p.h_end) on y = p.y (high side, opposite sign I_diag = -I_S).
    let mut south_cert: Option<(CertBox, usize)> = None;
    let w_south = gx[p.h_end].1.abs_diff(gx[p.a].1);
    if cutset_fits(w_south, multi_factor, diag_len)
        && sums.h_sum(p.b, p.h_end, q.a, budget)? == 0
        && sums.h_sum(q.b, q.a, p.h_end, budget)? == 0
        && let Some(a_right) = extend_right(p.b, q.b, p.h_end.max(q.a), nx, sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, gx[a_right].0, p.iy, q.iy);
        if rec.record(true, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        south_cert = Some((cert, a_right));
    }
    // 6. East overhang S_E = [q.v_end, q.b) on x = q.x (high side, same sign I_diag = +I_E).
    let mut east_cert: Option<(CertBox, usize)> = None;
    let w_east = gy[q.b].1.abs_diff(gy[q.v_end].1);
    if cutset_fits(w_east, 1.0, diag_len)
        && sums.v_sum(q.a, p.b, q.v_end, budget)? == 0
        && sums.v_sum(p.a, q.v_end, p.b, budget)? == 0
        && let Some(b_bot) = extend_down(p.a, q.a, q.v_end.min(p.b), sums, budget)?
    {
        let cert = CertBox::new(xs, ys, p.ix, q.ix, gy[b_bot].0, q.iy);
        if rec.record(true, cert, budget)? {
            return Ok(PairCerts::pruned());
        }
        east_cert = Some((cert, b_bot));
    }
    let h_pad = build_pad_cert(
        west_cert,
        east_cert,
        gy,
        true,
        multi_factor,
        diag_len,
        xs,
        ys,
    );
    let v_pad = build_pad_cert(
        north_cert,
        south_cert,
        gx,
        false,
        multi_factor,
        diag_len,
        xs,
        ys,
    );
    Ok(rec.finish(h_pad.or(v_pad)))
}

/// Evaluates the exact KCL orthogonal-cutset certificates for `p -> q` on both
/// sides (including dead-end pad-lip extensions) using the reported `Span::Axis`
/// widths and `multi_factor` for multi-section or sign-reversing cutsets.
/// Sets `pruned = true` whenever a certificate region is already free of all
/// cuts, faces, and pins; otherwise retains the geometric certificates for
/// post-cut final-node checks.
#[allow(clippy::too_many_arguments)]
pub(super) fn pair_certificates<F: Fn(usize, usize) -> bool>(
    p: Concave,
    q: Concave,
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    sums: &mut CrossingSums<'_, F>,
    cut_tree: &RectTree,
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
) -> Result<PairCerts, Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let diag_len = Span::Diagonal {
        x0: p.x,
        y0: p.y,
        x1: q.x,
        y1: q.y,
    }
    .length();
    let (j_lo, j_hi) = if rising { (p.iy, q.iy) } else { (q.iy, p.iy) };
    let box_cert = CertBox::new(xs, ys, p.ix, q.ix, j_lo, j_hi);
    let mut rec = CertRecorder::new(box_cert, cut_tree, extra_obstacles);
    if !rising {
        if check_falling_box_certs(p, q, nx, ny, diag_len, multi_factor, sums, &mut rec, budget)? {
            return Ok(PairCerts::pruned());
        }
        check_falling_overhang_and_pad_certs(
            p,
            q,
            gx,
            gy,
            xs,
            ys,
            diag_len,
            multi_factor,
            sums,
            rec,
            budget,
        )
    } else {
        if check_rising_box_certs(p, q, nx, ny, diag_len, multi_factor, sums, &mut rec, budget)? {
            return Ok(PairCerts::pruned());
        }
        check_rising_overhang_and_pad_certs(
            p,
            q,
            gx,
            gy,
            xs,
            ys,
            diag_len,
            multi_factor,
            sums,
            rec,
            budget,
        )
    }
}

/// Evaluates sound KCL orthogonal-cutset pruning on every strictly visible
/// diagonal pair emitted by the trapezoidal funnel, lazily building
/// `empty_grid`, `cut_tree`, and per-corner overhangs only for corners that
/// actually participate in a visible pair.
#[allow(clippy::too_many_arguments)]
pub(super) fn pair_visible_pruned<F: Fn(usize, usize) -> bool>(
    traps: &TrapezoidMap,
    left: &mut [Concave],
    right: &mut [Concave],
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    xs: &[f64],
    ys: &[f64],
    cell: &F,
    cuts: &[Rect],
    empty_grid: &mut Option<EmptyGrid>,
    cut_tree: &mut Option<RectTree>,
    sums: &mut CrossingSums<'_, F>,
    extra_obstacles: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    let (nx, ny) = (gx.len() - 1, gy.len() - 1);
    let index = traps.index_direction(left, right, rising, gx, gy, budget)?;
    traps.visit_visible(&index, gx, gy, rising, budget, |li, ri, budget| {
        if empty_grid.is_none() {
            *empty_grid = Some(EmptyGrid::build(nx, ny, cell, budget)?);
        }
        if cut_tree.is_none() {
            budget.take_steps(cuts.len().saturating_add(bvh_build_steps(cuts.len())))?;
            *cut_tree = Some(RectTree::build_precharged(
                cuts.iter()
                    .enumerate()
                    .map(|(i, r)| ([r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64], i))
                    .collect(),
            ));
        }
        let eg = empty_grid.as_ref().expect("initialized");
        if left[li].h_end == usize::MAX {
            left[li].v_end = if rising {
                walk_up(left[li].a, left[li].b, ny, cell, eg, budget)?
            } else {
                walk_down(left[li].a, left[li].b, cell, eg, budget)?
            };
            left[li].h_end = walk_right(left[li].a, left[li].b, nx, cell, eg, budget)?;
        }
        if right[ri].h_end == usize::MAX {
            right[ri].v_end = if rising {
                walk_down(right[ri].a, right[ri].b, cell, eg, budget)?
            } else {
                walk_up(right[ri].a, right[ri].b, ny, cell, eg, budget)?
            };
            right[ri].h_end = walk_left(right[ri].a, right[ri].b, cell, eg, budget)?;
        }
        let p = left[li];
        let q = right[ri];
        let certs = pair_certificates(
            p,
            q,
            rising,
            gx,
            gy,
            xs,
            ys,
            sums,
            cut_tree.as_ref().expect("initialized"),
            extra_obstacles,
            multi_factor,
            budget,
        )?;
        if !certs.pruned {
            budget.take_raw_diagonal()?;
            found.push(DiagonalCut {
                ap: p.a,
                bp: p.b,
                aq: q.a,
                bq: q.b,
                ip: p.ix,
                jp: p.iy,
                iq: q.ix,
                jq: q.iy,
                x0: p.x,
                y0: p.y,
                x1: q.x,
                y1: q.y,
                rising,
                low_cert: certs.low_cert,
                high_cert: certs.high_cert,
                pad_cert: certs.pad_cert,
            });
        }
        Ok(())
    })
}

fn special_overlaps_boxes(
    s: &SpecialNode,
    boxes: &[CertBox],
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    budget.take_step()?;
    if !boxes.iter().any(|&c| c.overlaps_bbox(s)) {
        return Ok(false);
    }
    if boxes.iter().any(|&c| c.wholly_contains(s)) {
        return Ok(true);
    }
    for &(_, bi, bj) in &s.cells {
        budget.take_step()?;
        if boxes.iter().any(|&c| c.contains(bi, bj)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn special_target_high(
    geom: &DiagGeom,
    mesh: &Mesh,
    s: &SpecialNode,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    let mut has_low_ext = false;
    let mut has_high_ext = false;
    for &(k, bi, bj) in &s.cells {
        budget.take_step()?;
        if !(geom.ip <= bi && bi < geom.iq && geom.j_lo <= bj && bj < geom.j_hi) {
            if geom.geom_high(mesh, k, bi, bj) {
                has_high_ext = true;
            } else {
                has_low_ext = true;
            }
        }
    }
    Ok(if has_low_ext && !has_high_ext {
        false
    } else if has_high_ext && !has_low_ext {
        true
    } else {
        geom.rect_high(s.bbox)
    })
}

/// Rule 1: Single-node-inlet KCL bound (stops as soon as 2 distinct specials
/// overlap `lo U hi`).
#[allow(clippy::too_many_arguments)]
fn pruned_by_single_inlet(
    diag: &DiagonalCut,
    lo: CertBox,
    hi: CertBox,
    specials: &[SpecialNode],
    special_tree: &SpecialTree,
    face_tree: &mut LazyRectTree<'_>,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    if face_tree.any_touches(&lo.frect, budget)? || face_tree.any_touches(&hi.frect, budget)? {
        return Ok(false);
    }
    let boxes = [lo, hi];
    let mut found_ids: Vec<usize> = Vec::with_capacity(2);
    for &c in &boxes {
        if found_ids.len() >= 2 {
            break;
        }
        special_tree.collect_up_to(&c.query_rect(), 2, &mut found_ids, budget, |idx, b| {
            special_overlaps_boxes(&specials[idx], &boxes, b)
        })?;
    }
    if found_ids.is_empty() {
        return Ok(true);
    }
    if found_ids.len() != 1 {
        return Ok(false);
    }
    let s = &specials[found_ids[0]];
    if !(lo.wholly_contains(s) || hi.wholly_contains(s)) {
        for &(_, bi, bj) in &s.cells {
            budget.take_step()?;
            if !(lo.contains(bi, bj) || hi.contains(bi, bj)) {
                return Ok(false);
            }
        }
    }
    let mut has_low_pin = false;
    let mut has_high_pin = false;
    for &(px2, py2) in &s.pin_points {
        budget.take_step()?;
        let side = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
        if side < 0 {
            has_low_pin = true;
        } else if side > 0 {
            has_high_pin = true;
        }
    }
    Ok(!(has_low_pin && has_high_pin))
}

#[derive(Clone, Copy)]
enum SplitCheck {
    Valid,
    /// Need split coordinate `>= req` (found a low-side special at `req - 1`).
    NeedUp(usize),
    /// Need split coordinate `<= req` (found a high-side special at `req`).
    NeedDown(usize),
    /// A special in B cannot be separated by any split line.
    Impossible,
}

fn classify_split_leaf(
    geom: &DiagGeom,
    mesh: &Mesh,
    diag: &DiagonalCut,
    box_cert: CertBox,
    s: &SpecialNode,
    budget: &mut DiagonalBudget,
) -> Result<Option<bool>, Raised> {
    let mut in_box = box_cert.wholly_contains(s);
    let mut has_low_ext = false;
    let mut has_high_ext = false;
    if !in_box {
        for &(k, bi, bj) in &s.cells {
            budget.take_step()?;
            if box_cert.contains(bi, bj) {
                in_box = true;
            } else {
                if geom.in_ambiguous(bi, bj) {
                    return Ok(None);
                }
                if geom.geom_high(mesh, k, bi, bj) {
                    has_high_ext = true;
                } else {
                    has_low_ext = true;
                }
            }
        }
        if !in_box {
            // Doesn't actually overlap B (only its bbox did); safe to ignore.
            return Ok(Some(false));
        }
    }
    let mut has_low_pin = false;
    let mut has_high_pin = false;
    for &(px2, py2) in &s.pin_points {
        budget.take_step()?;
        let side = sign_side_doubled(px2, py2, diag.x0, diag.y0, diag.x1, diag.y1);
        if side < 0 {
            has_low_pin = true;
        } else if side > 0 {
            has_high_pin = true;
        }
    }
    if has_low_pin && has_high_pin {
        return Ok(None);
    }
    let target_high = if has_low_pin {
        false
    } else if has_high_pin {
        true
    } else if has_low_ext && !has_high_ext {
        false
    } else if has_high_ext && !has_low_ext {
        true
    } else {
        geom.rect_high(s.bbox)
    };
    if (!target_high && has_high_ext) || (target_high && has_low_ext) {
        return Ok(None);
    }
    Ok(Some(target_high))
}

#[allow(clippy::too_many_arguments)]
fn check_axis_split(
    geom: &DiagGeom,
    mesh: &Mesh,
    diag: &DiagonalCut,
    box_cert: CertBox,
    box_query: Rect,
    specials: &[SpecialNode],
    special_tree: &SpecialTree,
    split: usize,
    vertical: bool,
    budget: &mut DiagonalBudget,
) -> Result<SplitCheck, Raised> {
    if special_tree.nodes.is_empty() {
        return Ok(SplitCheck::Valid);
    }
    let mut stack = vec![0usize];
    while let Some(idx) = stack.pop() {
        budget.take_step()?;
        let node = &special_tree.nodes[idx];
        if !rects_overlap(&node.bbox, &box_query) {
            continue;
        }
        let wholly_in_b = box_query.x0 <= node.bbox.x0
            && node.bbox.x1 <= box_query.x1
            && box_query.y0 <= node.bbox.y0
            && node.bbox.y1 <= box_query.y1;
        if !node.any_pin && wholly_in_b {
            let subtree_ok = if vertical {
                (node.bbox.x1 <= split as i64 && geom.subtree_all_low(node.cell_bbox))
                    || (node.bbox.x0 >= split as i64 && geom.subtree_all_high(node.cell_bbox))
            } else {
                let south_ok = node.bbox.y1 <= split as i64
                    && if diag.rising {
                        geom.subtree_all_high(node.cell_bbox)
                    } else {
                        geom.subtree_all_low(node.cell_bbox)
                    };
                let north_ok = node.bbox.y0 >= split as i64
                    && if diag.rising {
                        geom.subtree_all_low(node.cell_bbox)
                    } else {
                        geom.subtree_all_high(node.cell_bbox)
                    };
                south_ok || north_ok
            };
            if subtree_ok {
                continue;
            }
        }
        if node.item != usize::MAX {
            let s = &specials[node.item];
            if !box_cert.wholly_contains(s) && !special_overlaps_boxes(s, &[box_cert], budget)? {
                continue;
            }
            let Some(target_high) = classify_split_leaf(geom, mesh, diag, box_cert, s, budget)?
            else {
                return Ok(SplitCheck::Impossible);
            };
            if vertical {
                if target_high {
                    if s.i_min < split {
                        return Ok(SplitCheck::NeedDown(s.i_min));
                    }
                } else if s.i_max >= split {
                    return Ok(SplitCheck::NeedUp(s.i_max + 1));
                }
            } else {
                let wants_south = if diag.rising {
                    target_high
                } else {
                    !target_high
                };
                if wants_south {
                    if s.j_max >= split {
                        return Ok(SplitCheck::NeedUp(s.j_max + 1));
                    }
                } else if s.j_min < split {
                    return Ok(SplitCheck::NeedDown(s.j_min));
                }
            }
        } else {
            stack.push(node.left);
            stack.push(node.right);
        }
    }
    Ok(SplitCheck::Valid)
}

#[allow(clippy::too_many_arguments)]
fn v_split_cutset_ok(
    mesh: &Mesh,
    grid: &SplitGrid,
    diag: &DiagonalCut,
    a: usize,
    b_lo: usize,
    b_hi: usize,
    dy_rep: u128,
    multi_factor: f64,
    diag_len: f64,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    budget.take_step()?;
    let (nx, ny) = (grid.gx.len() - 1, grid.gy.len() - 1);
    let coarse_cell = |ca: usize, cb: usize| -> bool {
        mesh.blocks.contains_key(&(grid.gx[ca].0, grid.gy[cb].0))
    };
    let v_cross =
        |ca: usize, cb: usize| ca > 0 && ca < nx && coarse_cell(ca - 1, cb) && coarse_cell(ca, cb);
    let h_cross =
        |ca: usize, cb: usize| cb > 0 && cb < ny && coarse_cell(ca, cb - 1) && coarse_cell(ca, cb);
    let v_bot_ok = !(v_cross(a, b_lo - 1) && v_cross(a, b_lo));
    let v_top_ok = !(v_cross(a, b_hi - 1) && v_cross(a, b_hi));
    if !v_bot_ok || !v_top_ok {
        return Ok(false);
    }
    let (h_south_ok, h_north_ok) = if diag.rising {
        (
            a == diag.ap || !(h_cross(a - 1, b_lo) && h_cross(a, b_lo)),
            a == diag.aq || !(h_cross(a - 1, b_hi) && h_cross(a, b_hi)),
        )
    } else {
        (
            a == diag.aq || !(h_cross(a - 1, b_lo) && h_cross(a, b_lo)),
            a == diag.ap || !(h_cross(a - 1, b_hi) && h_cross(a, b_hi)),
        )
    };
    if !h_south_ok || !h_north_ok {
        return Ok(false);
    }
    let (w_south, w_north) = if diag.rising {
        (
            grid.h_sum(b_lo, diag.ap, a, &coarse_cell, budget)?,
            grid.h_sum(b_hi, a, diag.aq, &coarse_cell, budget)?,
        )
    } else {
        (
            grid.h_sum(b_lo, a, diag.aq, &coarse_cell, budget)?,
            grid.h_sum(b_hi, diag.ap, a, &coarse_cell, budget)?,
        )
    };
    let boundary = w_south + w_north;
    if cutset_fits(dy_rep + boundary, multi_factor, diag_len) {
        return Ok(true);
    }
    if b_hi - b_lo <= 64 || grid.v_pre.contains_key(&a) {
        let w_v = grid.v_sum(a, b_lo, b_hi, &coarse_cell, budget)?;
        if cutset_fits(w_v + boundary, multi_factor, diag_len) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn h_split_cutset_ok(
    mesh: &Mesh,
    grid: &SplitGrid,
    diag: &DiagonalCut,
    b: usize,
    b_lo: usize,
    b_hi: usize,
    dx_rep: u128,
    multi_factor: f64,
    diag_len: f64,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    budget.take_step()?;
    let (nx, ny) = (grid.gx.len() - 1, grid.gy.len() - 1);
    let coarse_cell = |ca: usize, cb: usize| -> bool {
        mesh.blocks.contains_key(&(grid.gx[ca].0, grid.gy[cb].0))
    };
    let v_cross =
        |ca: usize, cb: usize| ca > 0 && ca < nx && coarse_cell(ca - 1, cb) && coarse_cell(ca, cb);
    let h_cross =
        |ca: usize, cb: usize| cb > 0 && cb < ny && coarse_cell(ca, cb - 1) && coarse_cell(ca, cb);
    let h_left_ok = !(h_cross(diag.ap - 1, b) && h_cross(diag.ap, b));
    let h_right_ok = !(h_cross(diag.aq - 1, b) && h_cross(diag.aq, b));
    if !h_left_ok || !h_right_ok {
        return Ok(false);
    }
    let (v_west_ok, v_east_ok) = if diag.rising {
        (
            b == b_lo || !(v_cross(diag.ap, b - 1) && v_cross(diag.ap, b)),
            b == b_hi || !(v_cross(diag.aq, b - 1) && v_cross(diag.aq, b)),
        )
    } else {
        (
            b == b_hi || !(v_cross(diag.ap, b - 1) && v_cross(diag.ap, b)),
            b == b_lo || !(v_cross(diag.aq, b - 1) && v_cross(diag.aq, b)),
        )
    };
    if !v_west_ok || !v_east_ok {
        return Ok(false);
    }
    let (w_west, w_east) = if diag.rising {
        (
            grid.v_sum(diag.ap, b_lo, b, &coarse_cell, budget)?,
            grid.v_sum(diag.aq, b, b_hi, &coarse_cell, budget)?,
        )
    } else {
        (
            grid.v_sum(diag.ap, b, b_hi, &coarse_cell, budget)?,
            grid.v_sum(diag.aq, b_lo, b, &coarse_cell, budget)?,
        )
    };
    let boundary = w_west + w_east;
    if cutset_fits(dx_rep + boundary, multi_factor, diag_len) {
        return Ok(true);
    }
    if diag.aq - diag.ap <= 64 || grid.h_pre.contains_key(&b) {
        let w_h = grid.h_sum(b, diag.ap, diag.aq, &coarse_cell, budget)?;
        if cutset_fits(w_h + boundary, multi_factor, diag_len) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Binary searches a separating split line on `axis_grid[lo_init..=hi_init]`,
/// then probes up to 16 nearby grid lines if the first valid line hits a tap
/// stub. Returns `Ok(Some(true))` if pruned, `Ok(Some(false))` if impossible
/// for any split, or `Ok(None)` to try the other axis.
fn search_orthogonal_split(
    lo_init: usize,
    hi_init: usize,
    axis_grid: &[(usize, i128)],
    check_sep: &dyn Fn(usize, &mut DiagonalBudget) -> Result<SplitCheck, Raised>,
    cutset_ok: &dyn Fn(usize, &mut DiagonalBudget) -> Result<bool, Raised>,
    budget: &mut DiagonalBudget,
) -> Result<Option<bool>, Raised> {
    let (mut lo, mut hi) = (lo_init, hi_init);
    let mut valid_idx = None;
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        match check_sep(axis_grid[mid].0, budget)? {
            SplitCheck::Valid => {
                valid_idx = Some(mid);
                break;
            }
            SplitCheck::NeedUp(req) => {
                budget.take_steps(binary_search_steps(axis_grid.len()))?;
                let next = axis_grid.partition_point(|&(idx, _)| idx < req);
                lo = next.max(mid + 1);
            }
            SplitCheck::NeedDown(req) => {
                budget.take_steps(binary_search_steps(axis_grid.len()))?;
                let pos = axis_grid.partition_point(|&(idx, _)| idx <= req);
                if pos == 0 || mid == 0 {
                    break;
                }
                hi = (pos - 1).min(mid - 1);
            }
            SplitCheck::Impossible => return Ok(Some(false)),
        }
    }
    let Some(center) = valid_idx else {
        return Ok(None);
    };
    if cutset_ok(center, budget)? {
        return Ok(Some(true));
    }
    let (mut left_open, mut right_open) = (true, true);
    for step in 1..=16usize {
        if !left_open && !right_open {
            break;
        }
        if left_open {
            if center >= lo + step {
                let c = center - step;
                if cutset_ok(c, budget)? {
                    match check_sep(axis_grid[c].0, budget)? {
                        SplitCheck::Valid => return Ok(Some(true)),
                        SplitCheck::NeedUp(_) => left_open = false,
                        SplitCheck::Impossible => return Ok(Some(false)),
                        SplitCheck::NeedDown(_) => {}
                    }
                }
            } else {
                left_open = false;
            }
        }
        if right_open {
            if center + step <= hi {
                let c = center + step;
                if cutset_ok(c, budget)? {
                    match check_sep(axis_grid[c].0, budget)? {
                        SplitCheck::Valid => return Ok(Some(true)),
                        SplitCheck::NeedDown(_) => right_open = false,
                        SplitCheck::Impossible => return Ok(Some(false)),
                        SplitCheck::NeedUp(_) => {}
                    }
                }
            } else {
                right_open = false;
            }
        }
    }
    Ok(None)
}

/// Rule 2 (`O(log S)`): Orthogonal split cutset bound inside `B` via
/// subtree-pruned BVH binary search.
#[allow(clippy::too_many_arguments)]
fn pruned_by_orthogonal_split(
    mesh: &Mesh,
    grid: &SplitGrid,
    geom: &DiagGeom,
    diag: &DiagonalCut,
    specials: &[SpecialNode],
    special_tree: &SpecialTree,
    face_tree: &mut LazyRectTree<'_>,
    multi_factor: f64,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    if !multi_factor.is_finite() || diag.ap == 0 || diag.bp == 0 || diag.aq == 0 || diag.bq == 0 {
        return Ok(false);
    }
    if face_tree.any_touches(&geom.box_frect(), budget)? {
        return Ok(false);
    }
    let box_cert = geom.box_cert();
    let box_query = geom.box_query();
    let diag_len = Span::Diagonal {
        x0: diag.x0,
        y0: diag.y0,
        x1: diag.x1,
        y1: diag.y1,
    }
    .length();
    let (b_lo, b_hi) = (diag.bp.min(diag.bq), diag.bp.max(diag.bq));
    let dx_rep = grid.gx[diag.aq].1.abs_diff(grid.gx[diag.ap].1);
    let dy_rep = grid.gy[b_hi].1.abs_diff(grid.gy[b_lo].1);

    // Try the shorter cross-section axis first (vertical split for wide rails,
    // horizontal split for tall rails).
    let axes = if dx_rep >= dy_rep {
        [true, false]
    } else {
        [false, true]
    };
    for try_vertical in axes {
        let res = if try_vertical {
            let check_sep = |split, b: &mut DiagonalBudget| {
                check_axis_split(
                    geom,
                    mesh,
                    diag,
                    box_cert,
                    box_query,
                    specials,
                    special_tree,
                    split,
                    true,
                    b,
                )
            };
            let cutset_ok = |a, b: &mut DiagonalBudget| {
                v_split_cutset_ok(
                    mesh,
                    grid,
                    diag,
                    a,
                    b_lo,
                    b_hi,
                    dy_rep,
                    multi_factor,
                    diag_len,
                    b,
                )
            };
            search_orthogonal_split(diag.ap, diag.aq, &grid.gx, &check_sep, &cutset_ok, budget)?
        } else {
            let check_sep = |split, b: &mut DiagonalBudget| {
                check_axis_split(
                    geom,
                    mesh,
                    diag,
                    box_cert,
                    box_query,
                    specials,
                    special_tree,
                    split,
                    false,
                    b,
                )
            };
            let cutset_ok = |row, b: &mut DiagonalBudget| {
                h_split_cutset_ok(
                    mesh,
                    grid,
                    diag,
                    row,
                    b_lo,
                    b_hi,
                    dx_rep,
                    multi_factor,
                    diag_len,
                    b,
                )
            };
            search_orthogonal_split(b_lo, b_hi, &grid.gy, &check_sep, &cutset_ok, budget)?
        };
        match res {
            Some(true) => return Ok(true),
            Some(false) => break,
            None => {}
        }
    }
    Ok(false)
}

/// Rule 3: Stacked-cut wire-pad KCL bound. `special_tree` stores each special
/// node in a unique leaf, so a single-box query returns unique indices without
/// an extra sort/dedup pass.
#[allow(clippy::too_many_arguments)]
fn pruned_by_pad_cert(
    geom: &DiagGeom,
    mesh: &Mesh,
    diag: &DiagonalCut,
    pad: PadCert,
    specials: &[SpecialNode],
    special_tree: &SpecialTree,
    face_tree: &mut LazyRectTree<'_>,
    budget: &mut DiagonalBudget,
) -> Result<bool, Raised> {
    if face_tree.any_touches(&pad.box_.frect, budget)? {
        return Ok(false);
    }
    let mut hit_ids = Vec::new();
    special_tree.collect_overlapping(&pad.box_.query_rect(), &mut hit_ids, budget)?;
    let mut inlets: Vec<&SpecialNode> = Vec::new();
    for idx in hit_ids {
        if !special_overlaps_boxes(&specials[idx], &[pad.box_], budget)? {
            continue;
        }
        let s = &specials[idx];
        if !s.is_cut || !s.pin_points.is_empty() || !pad.box_.wholly_contains(s) {
            return Ok(false);
        }
        inlets.push(s);
    }
    let (start_side, end_side) = if pad.horizontal_wire {
        sort_budgeted_by(
            &mut inlets,
            |a, b| (a.i_min, a.i_max).cmp(&(b.i_min, b.i_max)),
            || budget.take_step(),
        )?;
        if !inlets.windows(2).all(|w| w[0].i_max < w[1].i_min) {
            return Ok(false);
        }
        (false, true)
    } else {
        sort_budgeted_by(
            &mut inlets,
            |a, b| (a.j_min, a.j_max).cmp(&(b.j_min, b.j_max)),
            || budget.take_step(),
        )?;
        if !inlets.windows(2).all(|w| w[0].j_max < w[1].j_min) {
            return Ok(false);
        }
        (diag.rising, !diag.rising)
    };
    let mut transitions = 0usize;
    let mut prev = start_side;
    for s in &inlets {
        let cur = special_target_high(geom, mesh, s, budget)?;
        if cur != prev {
            transitions += 1;
            prev = cur;
        }
    }
    if prev != end_side {
        transitions += 1;
    }
    Ok(transitions <= 1)
}

impl RawMesh {
    /// Post-cut sound KCL pruning using final electrical nodes:
    /// 1. Single-node-inlet bound: if both sides of `diag` have closed
    ///    orthogonal cutset regions `lo` and `hi` whose certificates already
    ///    passed their sign/bidirectional width checks, zero `Cell::faces`
    ///    touch `lo` or `hi`, and at most one electrical inlet/exit node
    ///    touches `lo U hi` (lying wholly inside it with no opposite-side
    ///    pins), then whichever side holds that node leaves the other side
    ///    source-free, guaranteeing every EM ratio on `diag` is `<=` the worst
    ///    on the orthogonal cutset.
    /// 2. Orthogonal split cutset bound: if zero `Cell::faces` touch `B`, no
    ///    special node touching `B` has exterior cells flipped or opposite-side
    ///    pins, and a coarse vertical line `x = gx[a]` or horizontal line
    ///    `y = gy[b]` separates all low-side special nodes in `B` from all
    ///    high-side special nodes in `B` with contained orthogonal cutsets
    ///    satisfying `cutset_fits(total_reported_width, multi_factor, |pq|)`,
    ///    then by KCL on the two source-free triangles between `diag` and the
    ///    split line, every EM ratio on `diag` is bounded by the cutset.
    ///    Uses subtree-pruned BVH binary search over `special_tree` so rails
    ///    with hundreds of centerline contacts prune in `O(log S)` steps per
    ///    candidate instead of scanning every contact in `B`.
    /// 3. Stacked-cut wire-pad bound: on a straight wire with dead-end pad
    ///    lips whose reported pad width satisfies the bidirectional-safe bound,
    ///    if zero faces/pins touch the pad and all cuts inside it lie wholly
    ///    inside the pad with strictly separated grid-line intervals and
    ///    monotone side assignment, then an orthogonal cross-section carries
    ///    the exact same current as `diag`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pruned_with_final_nodes(
        &self,
        diag: &DiagonalCut,
        specials: &[SpecialNode],
        special_tree: &SpecialTree,
        face_tree: &mut LazyRectTree<'_>,
        multi_factor: f64,
        budget: &mut DiagonalBudget,
    ) -> Result<bool, Raised> {
        let geom = DiagGeom::new(&self.mesh, diag);
        if let (Some(lo), Some(hi)) = (diag.low_cert, diag.high_cert)
            && pruned_by_single_inlet(diag, lo, hi, specials, special_tree, face_tree, budget)?
        {
            return Ok(true);
        }
        if let Some(grid) = &self.split_grid
            && pruned_by_orthogonal_split(
                &self.mesh,
                grid,
                &geom,
                diag,
                specials,
                special_tree,
                face_tree,
                multi_factor,
                budget,
            )?
        {
            return Ok(true);
        }
        if let Some(pad) = diag.pad_cert
            && pruned_by_pad_cert(
                &geom,
                &self.mesh,
                diag,
                pad,
                specials,
                special_tree,
                face_tree,
                budget,
            )?
        {
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
#[path = "pruning_tests.rs"]
mod tests;
