// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Candidate diagonal cross-section discovery directly from exact canonical
//! piece union geometry, using zero-allocation `D_4` canonicalization,
//! heavy-light corridor compression, and exact `ShadowEnvelope` strict-interior
//! visibility under the caller's single [`DiagonalBudget`].

use geometry::Rect;

use super::strip_bvh::sort_step_cost;
use super::union_sweep::{BoundarySegment, PieceConcaveCorners, PieceUnion};
use super::visibility::{Concave, TrapezoidMap, has_staggered_pair};
use super::{DiagonalBudget, LayerSections};
use crate::Raised;
use crate::exact::binary_search_steps;

/// One strictly visible opposing concave-corner diagonal candidate `(x0, y0) -> (x1, y1)`
/// (`x0 < x1`, `y0 != y1`) discovered directly from canonical union strips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiagonalCut {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
    pub(crate) rising: bool,
}

#[allow(clippy::too_many_arguments)]
fn emit_all_visible_in_direction(
    traps: &TrapezoidMap,
    left: &[Concave],
    right: &[Concave],
    rising: bool,
    gx: &[(usize, i128)],
    gy: &[(usize, i128)],
    budget: &mut DiagonalBudget,
    found: &mut Vec<DiagonalCut>,
) -> Result<(), Raised> {
    let index = traps.index_direction(left, right, rising, gx, gy, budget)?;
    traps.visit_visible(&index, gx, gy, rising, budget, |li, ri, budget| {
        let (p, q) = (left[li], right[ri]);
        budget.take_raw_diagonal()?;
        found.push(DiagonalCut {
            x0: p.x,
            y0: p.y,
            x1: q.x,
            y1: q.y,
            rising,
        });
        Ok(())
    })
}

fn emit_from_data(
    data: &super::visibility::StripVisibilityData,
    has_falling: bool,
    has_rising: bool,
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    let mut found = Vec::new();
    if has_falling {
        emit_all_visible_in_direction(
            &data.traps,
            &data.corners.nw_out,
            &data.corners.se_out,
            false,
            &data.gx,
            &data.gy,
            budget,
            &mut found,
        )?;
    }
    if has_rising {
        emit_all_visible_in_direction(
            &data.traps,
            &data.corners.sw_out,
            &data.corners.ne_out,
            true,
            &data.gx,
            &data.gy,
            budget,
            &mut found,
        )?;
    }
    budget.take_steps(sort_step_cost(found.len()))?;
    Ok(found)
}

fn find_diagonals_canonical(
    h_strips: &[Rect],
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    let data = TrapezoidMap::from_h_strips(h_strips, budget)?;
    if data.gx.len() < 3 || data.gy.len() < 3 {
        return Ok(Vec::new());
    }
    let has_falling =
        has_staggered_pair(&data.corners.nw_out, &data.corners.se_out, false, budget)?;
    let has_rising = has_staggered_pair(&data.corners.sw_out, &data.corners.ne_out, true, budget)?;
    if !has_falling && !has_rising {
        return Ok(Vec::new());
    }
    emit_from_data(&data, has_falling, has_rising, budget)
}

/// Element of `D_4` acting on a piece bounding box `[0, W] × [0, H]`:
/// optional transpose `(x, y) -> (y, x)` followed by optional X and Y flips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct D4Sym {
    transpose: bool,
    flip_x: bool,
    flip_y: bool,
}

type EdgeKey = (i128, i128, i128, bool);

/// Zero-allocation sorted iterator over a transformed canonical boundary edge
/// slice under `(flip_at, flip_perp)` in ascending `(at, lo, hi, pos)` order.
struct TransformedEdgeIter<'a> {
    segs: &'a [BoundarySegment],
    at_origin: i64,
    at_span: i128,
    perp_origin: i64,
    perp_span: i128,
    flip_at: bool,
    flip_perp: bool,
    run_start: usize,
    run_end: usize,
    cur: usize,
}

impl<'a> TransformedEdgeIter<'a> {
    fn new(
        segs: &'a [BoundarySegment],
        at_origin: i64,
        at_span: i128,
        perp_origin: i64,
        perp_span: i128,
        flip_at: bool,
        flip_perp: bool,
    ) -> Self {
        let n = segs.len();
        let (run_start, run_end, cur) = if flip_at { (n, n, n) } else { (0, 0, 0) };
        Self {
            segs,
            at_origin,
            at_span,
            perp_origin,
            perp_span,
            flip_at,
            flip_perp,
            run_start,
            run_end,
            cur,
        }
    }

    fn map_seg(&self, s: BoundarySegment) -> EdgeKey {
        let at_local = i128::from(s.at) - i128::from(self.at_origin);
        let lo_local = i128::from(s.lo) - i128::from(self.perp_origin);
        let hi_local = i128::from(s.hi) - i128::from(self.perp_origin);
        let (at, pos) = if self.flip_at {
            (self.at_span - at_local, !s.positive_inside)
        } else {
            (at_local, s.positive_inside)
        };
        let (lo, hi) = if self.flip_perp {
            (self.perp_span - hi_local, self.perp_span - lo_local)
        } else {
            (lo_local, hi_local)
        };
        (at, lo, hi, pos)
    }

    fn has_in_current_run(&self) -> bool {
        if self.flip_perp {
            self.cur > self.run_start
        } else {
            self.cur < self.run_end
        }
    }

    fn has_more_runs(&self) -> bool {
        if self.flip_at {
            self.run_start > 0
        } else {
            self.run_end < self.segs.len()
        }
    }

    fn has_remaining(&self) -> bool {
        self.has_in_current_run() || self.has_more_runs()
    }

    fn needs_new_run(&self) -> bool {
        !self.has_in_current_run() && self.has_more_runs()
    }

    fn next(&mut self) -> Option<EdgeKey> {
        if !self.has_in_current_run() {
            if !self.has_more_runs() {
                return None;
            }
            if !self.flip_at {
                let at = self.segs[self.run_end].at;
                let len = self.segs[self.run_end..].partition_point(|s| s.at == at);
                self.run_start = self.run_end;
                self.run_end = self.run_start + len;
            } else {
                let at = self.segs[self.run_start - 1].at;
                let start = self.segs[..self.run_start].partition_point(|s| s.at < at);
                self.run_end = self.run_start;
                self.run_start = start;
            }
            self.cur = if self.flip_perp {
                self.run_end
            } else {
                self.run_start
            };
        }
        let idx = if self.flip_perp {
            self.cur -= 1;
            self.cur
        } else {
            let i = self.cur;
            self.cur += 1;
            i
        };
        Some(self.map_seg(self.segs[idx]))
    }
}

struct TransformedUnionEdges<'a> {
    first: TransformedEdgeIter<'a>,
    second: TransformedEdgeIter<'a>,
}

impl<'a> TransformedUnionEdges<'a> {
    fn needs_new_run(&self) -> bool {
        if self.first.has_remaining() {
            self.first.needs_new_run()
        } else {
            self.second.needs_new_run()
        }
    }

    fn next(&mut self) -> Option<EdgeKey> {
        self.first.next().or_else(|| self.second.next())
    }
}

impl D4Sym {
    fn dims(self, w: i128, h: i128) -> (i128, i128) {
        if self.transpose { (h, w) } else { (w, h) }
    }

    fn l_key(self, c: &PieceConcaveCorners) -> (usize, usize) {
        let (mut nw, mut se, mut sw, mut ne) = (
            c.nw_out.len(),
            c.se_out.len(),
            c.sw_out.len(),
            c.ne_out.len(),
        );
        if self.transpose {
            std::mem::swap(&mut nw, &mut se);
        }
        if self.flip_x {
            std::mem::swap(&mut nw, &mut ne);
            std::mem::swap(&mut sw, &mut se);
        }
        if self.flip_y {
            std::mem::swap(&mut nw, &mut sw);
            std::mem::swap(&mut ne, &mut se);
        }
        (nw + sw, nw.max(sw))
    }

    fn primary_key(self, union: &PieceUnion) -> ((usize, usize), i128, i128, usize, usize) {
        let w = i128::from(union.bound.x1) - i128::from(union.bound.x0);
        let h = i128::from(union.bound.y1) - i128::from(union.bound.y0);
        let (wc, hc) = self.dims(w, h);
        let (v_len, h_len) = if self.transpose {
            (union.h_edges.len(), union.v_edges.len())
        } else {
            (union.v_edges.len(), union.h_edges.len())
        };
        (self.l_key(&union.concave), wc, hc, v_len, h_len)
    }

    fn edge_iter<'a>(self, union: &'a PieceUnion) -> TransformedUnionEdges<'a> {
        let bx0 = union.bound.x0;
        let by0 = union.bound.y0;
        let w = i128::from(union.bound.x1) - i128::from(bx0);
        let h = i128::from(union.bound.y1) - i128::from(by0);
        if !self.transpose {
            TransformedUnionEdges {
                first: TransformedEdgeIter::new(
                    &union.v_edges,
                    bx0,
                    w,
                    by0,
                    h,
                    self.flip_x,
                    self.flip_y,
                ),
                second: TransformedEdgeIter::new(
                    &union.h_edges,
                    by0,
                    h,
                    bx0,
                    w,
                    self.flip_y,
                    self.flip_x,
                ),
            }
        } else {
            TransformedUnionEdges {
                first: TransformedEdgeIter::new(
                    &union.h_edges,
                    by0,
                    h,
                    bx0,
                    w,
                    self.flip_x,
                    self.flip_y,
                ),
                second: TransformedEdgeIter::new(
                    &union.v_edges,
                    bx0,
                    w,
                    by0,
                    h,
                    self.flip_y,
                    self.flip_x,
                ),
            }
        }
    }

    fn transform_strips(self, union: &PieceUnion) -> Vec<Rect> {
        let bx0 = i128::from(union.bound.x0);
        let by0 = i128::from(union.bound.y0);
        let w = i128::from(union.bound.x1) - bx0;
        let h = i128::from(union.bound.y1) - by0;
        let (wc, hc) = self.dims(w, h);
        let base_x = -(wc - i128::from(i64::MAX)).max(0);
        let base_y = -(hc - i128::from(i64::MAX)).max(0);
        let src = if self.transpose {
            &union.v_strips
        } else {
            &union.h_strips
        };
        let mut out = Vec::with_capacity(src.len());
        for r in src {
            let (lx0, ly0, lx1, ly1) = (
                i128::from(r.x0) - bx0,
                i128::from(r.y0) - by0,
                i128::from(r.x1) - bx0,
                i128::from(r.y1) - by0,
            );
            let (u0, v0, u1, v1) = if self.transpose {
                (ly0, lx0, ly1, lx1)
            } else {
                (lx0, ly0, lx1, ly1)
            };
            let (x0, x1) = if self.flip_x {
                (wc - u1, wc - u0)
            } else {
                (u0, u1)
            };
            let (y0, y1) = if self.flip_y {
                (hc - v1, hc - v0)
            } else {
                (v0, v1)
            };
            out.push(Rect {
                x0: (x0 + base_x) as i64,
                y0: (y0 + base_y) as i64,
                x1: (x1 + base_x) as i64,
                y1: (y1 + base_y) as i64,
            });
        }
        out.sort_unstable_by_key(|r| (r.y0, r.x0));
        out
    }

    fn invert_point(self, x: i64, y: i64, bound: Rect) -> (i64, i64) {
        let bx0 = i128::from(bound.x0);
        let by0 = i128::from(bound.y0);
        let w = i128::from(bound.x1) - bx0;
        let h = i128::from(bound.y1) - by0;
        let (wc, hc) = self.dims(w, h);
        let base_x = -(wc - i128::from(i64::MAX)).max(0);
        let base_y = -(hc - i128::from(i64::MAX)).max(0);
        let xp = i128::from(x) - base_x;
        let yp = i128::from(y) - base_y;
        let u = if self.flip_x { wc - xp } else { xp };
        let v = if self.flip_y { hc - yp } else { yp };
        let (lx, ly) = if self.transpose { (v, u) } else { (u, v) };
        ((bx0 + lx) as i64, (by0 + ly) as i64)
    }

    fn invert_diagonals(self, diags: &mut [DiagonalCut], bound: Rect) {
        for d in diags.iter_mut() {
            let p = self.invert_point(d.x0, d.y0, bound);
            let q = self.invert_point(d.x1, d.y1, bound);
            let ((x0, y0), (x1, y1)) = if p.0 < q.0 { (p, q) } else { (q, p) };
            *d = DiagonalCut {
                x0,
                y0,
                x1,
                y1,
                rising: y1 > y0,
            };
        }
        diags.sort_unstable_by_key(|a| (a.x0, a.y0, a.x1, a.y1));
    }
}

fn select_canonical_symmetry(
    union: &PieceUnion,
    budget: &mut DiagonalBudget,
) -> Result<D4Sym, Raised> {
    let mut candidates = [D4Sym {
        transpose: false,
        flip_x: false,
        flip_y: false,
    }; 8];
    let mut n_cand = 0usize;
    let allow_h = union.h_strips.len() <= union.v_strips.len();
    let allow_v = union.v_strips.len() <= union.h_strips.len();
    for transpose in [false, true] {
        if (!transpose && !allow_h) || (transpose && !allow_v) {
            continue;
        }
        for flip_x in [false, true] {
            for flip_y in [false, true] {
                candidates[n_cand] = D4Sym {
                    transpose,
                    flip_x,
                    flip_y,
                };
                n_cand += 1;
            }
        }
    }
    let min_key = candidates[..n_cand]
        .iter()
        .map(|g| g.primary_key(union))
        .min()
        .expect("at least four D4 candidates");
    let mut active: [Option<(D4Sym, TransformedUnionEdges<'_>)>; 8] = std::array::from_fn(|_| None);
    let mut active_len = 0usize;
    for &g in &candidates[..n_cand] {
        if g.primary_key(union) == min_key {
            active[active_len] = Some((g, g.edge_iter(union)));
            active_len += 1;
        }
    }
    let run_probe = binary_search_steps(union.v_edges.len().max(union.h_edges.len()));
    while active_len > 1 {
        let mut new_runs = 0usize;
        for slot in &active[..active_len] {
            if slot.as_ref().expect("active candidate").1.needs_new_run() {
                new_runs += 1;
            }
        }
        budget.take_steps(active_len.saturating_add(new_runs.saturating_mul(run_probe)))?;
        let mut elems = [None; 8];
        for (slot, elem) in active[..active_len]
            .iter_mut()
            .zip(&mut elems[..active_len])
        {
            *elem = slot.as_mut().expect("active candidate").1.next();
        }
        let Some(min_elem) = elems[..active_len].iter().copied().flatten().min() else {
            break;
        };
        let mut write = 0usize;
        for (i, &elem) in elems.iter().enumerate().take(active_len) {
            if elem == Some(min_elem) {
                if write != i {
                    active.swap(write, i);
                }
                write += 1;
            }
        }
        active_len = write;
    }
    Ok(active[0].as_ref().expect("canonical candidate").0)
}

/// Discovers all strictly visible opposing concave-corner diagonal candidates
/// from `union`, canonicalizing to a unique `D_4` orientation via lockstep
/// boundary comparison before running a single discovery pass against the
/// caller's `budget`.
pub(super) fn find_diagonals_from_union(
    union: &PieceUnion,
    sections: LayerSections,
    budget: &mut DiagonalBudget,
) -> Result<Vec<DiagonalCut>, Raised> {
    if !sections.has_sections() || union.h_strips.len() < 2 || union.v_strips.len() < 2 {
        return Ok(Vec::new());
    }
    let c = &union.concave;
    let has_opposing = (!c.nw_out.is_empty() && !c.se_out.is_empty())
        || (!c.sw_out.is_empty() && !c.ne_out.is_empty());
    if !has_opposing {
        return Ok(Vec::new());
    }
    let sym = select_canonical_symmetry(union, budget)?;
    let m = union.h_strips.len().min(union.v_strips.len());
    budget.take_steps(m.saturating_add(sort_step_cost(m)))?;
    let canon_h = sym.transform_strips(union);
    let mut diags = find_diagonals_canonical(&canon_h, budget)?;
    sym.invert_diagonals(&mut diags, union.bound);
    Ok(diags)
}
