// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Leaf-local canonical `∂U` / `∂B_k` / `∂F_k` Cartesian clipping, single-pin
//! critical-chord splitting, local sliver aspect subdivision, checked world
//! `f64` cell emission, and unified internal + inter-leaf FVM face generation.

use std::collections::BTreeMap;

use super::coords::{CoordSpace, Dyadic, ExactCoord, LineKey, LocalCell, LocalCellBvh};
use super::quadtree::{BuiltQuadtree, LeafBox, MOST_QUADTREE_NODES, PieceFeatures};
use super::strip_bvh::sort_step_cost;
use super::{Axis, CellCount, CellCountAccum, Mesh, MeshError, MeshMemoryError};
use crate::Raised;
use crate::exact::{U384, binary_search_steps};

/// Piece-local geometric metadata of one emitted FVM face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FaceGeom {
    pub(crate) axis: Axis,
    pub(crate) at: LineKey,
    pub(crate) lo: LineKey,
    pub(crate) hi: LineKey,
}

/// Result of leaf clipping and FVM face construction before post-cut
/// cross-section extraction.
pub(crate) struct ClippedMesh {
    pub(crate) mesh: Mesh,
    pub(crate) face_geom: Vec<FaceGeom>,
    pub(crate) x_line_faces: BTreeMap<LineKey, Vec<usize>>,
    pub(crate) y_line_faces: BTreeMap<LineKey, Vec<usize>>,
}

/// Exact aspect-ratio subdivision count `ceil(long_s / (aspect * short_s))`
/// when `long_s > aspect * short_s` (else `1`), using exact `U384` arithmetic
/// over the exact IEEE-754 binary rational value of `aspect` so lengths past
/// `2^53` never lose precision before the aspect check.
pub(super) fn exact_divisions(
    long_s: U384,
    short_s: U384,
    aspect: f64,
) -> Result<CellCount, Raised> {
    if aspect.is_nan() {
        return Err(Raised::Value(
            "cannot convert float NaN to integer".to_string(),
        ));
    }
    if aspect.is_infinite() {
        return Ok(CellCount::Exact(U384::ONE));
    }
    if aspect == 0.0 {
        return Err(Raised::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ));
    }
    let bits = aspect.to_bits();
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (raw_mant, raw_e) = if raw_exp == 0 {
        (frac, -1074)
    } else {
        ((1u64 << 52) | frac, raw_exp - 1075)
    };
    let tz = raw_mant.trailing_zeros();
    let mant = raw_mant >> tz;
    let exp = raw_e + tz as i32;
    let denom_base = short_s.mul(U384::from_u64(mant));
    if exp >= 0 {
        let sh = exp as u32;
        if denom_base.bit_len().saturating_add(sh) >= 383 {
            return Ok(CellCount::Exact(U384::ONE));
        }
        let denom = denom_base.shl(sh);
        if long_s <= denom {
            Ok(CellCount::Exact(U384::ONE))
        } else {
            Ok(CellCount::Exact(long_s.div_ceil(denom)))
        }
    } else {
        let k = (-exp) as u32;
        if long_s.bit_len().saturating_add(k) <= 384 {
            let num = long_s.shl(k);
            if num <= denom_base {
                Ok(CellCount::Exact(U384::ONE))
            } else {
                Ok(CellCount::Exact(num.div_ceil(denom_base)))
            }
        } else {
            // Exact integer lower bound: `long_s >= 2^(L - 1)` and
            // `denom_base <= 2^D - 1` (tightened to `2^(D - 1)` when
            // `denom_base` is an exact power of two).
            let d_bits = denom_base.bit_len();
            let lb_exp = if denom_base == U384::ONE.shl(d_bits - 1) {
                long_s.bit_len().saturating_add(k).saturating_sub(d_bits)
            } else {
                long_s
                    .bit_len()
                    .saturating_add(k)
                    .saturating_sub(d_bits.saturating_add(1))
            };
            Ok(CellCount::at_least_pow2(lb_exp))
        }
    }
}

/// Exact aspect-ratio subdivision counts `(p, q)` for a scaled subrectangle of
/// integer dimensions `dx / 2^sh` by `dy / 2^sh`.
fn subrect_divisions_exact(
    dx: i128,
    dy: i128,
    sh: u32,
    h_fine: Option<Dyadic>,
    aspect: f64,
) -> Result<(CellCount, CellCount), Raised> {
    let (w_s, h_s, eff_h, eff_w) = match h_fine {
        Some(d) => {
            let common = sh.max(d.m);
            let w_s = U384::from_u128(dx as u128).shl(common - sh);
            let h_s = U384::from_u128(dy as u128).shl(common - sh);
            let hf_s = U384::from_u128(d.k as u128).shl(common - d.m);
            (w_s, h_s, h_s.max(hf_s), w_s.max(hf_s))
        }
        None => {
            let w_s = U384::from_u128(dx as u128);
            let h_s = U384::from_u128(dy as u128);
            (w_s, h_s, h_s, w_s)
        }
    };
    Ok((
        exact_divisions(w_s, eff_h, aspect)?,
        exact_divisions(h_s, eff_w, aspect)?,
    ))
}

fn closest_pin_chords(
    crit: &[i128],
    lo_int_strict: i128,
    hi_int_strict: i128,
    pin_d2: i128,
) -> (Option<i128>, Option<i128>) {
    // Largest x_c in `crit` with lo_int_strict < x_c and 2 * x_c < pin_d2.
    let mut left = None;
    let mut right = None;
    let split = crit.partition_point(|&v| 2 * v < pin_d2);
    if split > 0 {
        let cand = crit[split - 1];
        if cand > lo_int_strict {
            left = Some(cand);
        }
    }
    let after = crit.partition_point(|&v| 2 * v <= pin_d2);
    if after < crit.len() {
        let cand = crit[after];
        if cand < hi_int_strict {
            right = Some(cand);
        }
    }
    (left, right)
}

fn collect_pin_chords_exact_budgeted(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    xs: &mut Vec<i128>,
    ys: &mut Vec<i128>,
    work_left: &mut usize,
) -> bool {
    let mut hit = Vec::new();
    if !features.pin_bvh.collect_in_closed_scaled_budgeted(
        q[0],
        q[1],
        q[2],
        q[3],
        sh - 1,
        &mut hit,
        work_left,
    ) {
        return false;
    }
    if hit.len() != 1 {
        return true;
    }
    let crit_search = binary_search_steps(features.x_crit_int.len())
        .saturating_add(binary_search_steps(features.y_crit_int.len()))
        .saturating_mul(2);
    if crit_search > *work_left {
        *work_left = 0;
        return false;
    }
    *work_left -= crit_search;
    let (dx2, dy2) = features.pins[hit[0]];
    let x_lo = q[0].div_euclid(1i128 << sh);
    let x_hi = (q[2] - 1).div_euclid(1i128 << sh) + 1;
    let (xl, xr) = closest_pin_chords(&features.x_crit_int, x_lo - 1, x_hi + 1, dx2);
    for c in xl.into_iter().chain(xr) {
        let cs = c << sh;
        if q[0] < cs && cs < q[2] {
            xs.push(cs);
        }
    }
    let y_lo = q[1].div_euclid(1i128 << sh);
    let y_hi = (q[3] - 1).div_euclid(1i128 << sh) + 1;
    let (yd, yu) = closest_pin_chords(&features.y_crit_int, y_lo - 1, y_hi + 1, dy2);
    for c in yd.into_iter().chain(yu) {
        let cs = c << sh;
        if q[1] < cs && cs < q[3] {
            ys.push(cs);
        }
    }
    true
}

#[cfg_attr(test, derive(Clone, Copy, Debug, PartialEq, Eq))]
pub(crate) enum ClipLimit {
    Cells(usize),
    Work,
}

fn charge_subrect_work(work_left: &mut usize, cost: usize) -> Result<(), ClipLimit> {
    if cost > *work_left {
        *work_left = 0;
        Err(ClipLimit::Work)
    } else {
        *work_left -= cost;
        Ok(())
    }
}

/// Incremental exact-count tracker of occupied `(ix, iy)` grid cells across a
/// leaf's clipping grid. Stores disjoint merged half-open runs along the longer
/// grid axis so `D_4`-rotated grids allocate and charge identically, and
/// enforces `max_subrects` immediately as occupied cells accumulate so a comb
/// cannot accumulate quadratic runs before failing the cell cap.
struct OccupiedSlices {
    transpose: bool,
    slices: BTreeMap<usize, BTreeMap<usize, usize>>,
    total: usize,
}

impl OccupiedSlices {
    fn new(nx: usize, ny: usize) -> Self {
        Self {
            transpose: nx < ny,
            slices: BTreeMap::new(),
            total: 0,
        }
    }

    /// Inserts one snapped grid strip whose strip-area work has already been
    /// pre-charged as part of its `D_4`-invariant symmetry bucket.
    fn insert_rect_paid(&mut self, ix0: usize, ix1: usize, iy0: usize, iy1: usize) {
        let (p0, p1, s0, s1) = if self.transpose {
            (ix0, ix1, iy0, iy1)
        } else {
            (iy0, iy1, ix0, ix1)
        };
        let mut absorbed_keys = Vec::new();
        for p in p0..p1 {
            let runs = self.slices.entry(p).or_default();
            let mut lo = s0;
            let mut hi = s1;
            if let Some((&prev_a, &prev_b)) = runs.range(..=s0).next_back()
                && prev_b >= s0
            {
                lo = prev_a;
            }
            absorbed_keys.clear();
            let mut removed_cells = 0usize;
            for (&a, &b) in runs.range(lo..=s1) {
                absorbed_keys.push(a);
                removed_cells = removed_cells.saturating_add(b - a);
                hi = hi.max(b);
            }
            for &k in &absorbed_keys {
                runs.remove(&k);
            }
            runs.insert(lo, hi);
            let added = (hi - lo).saturating_sub(removed_cells);
            self.total = self.total.saturating_add(added);
        }
    }
}

#[derive(Clone, Copy)]
struct GridStrip {
    cells: usize,
    max_dim: usize,
    d_lo: usize,
    d_hi: usize,
    ix0: usize,
    ix1: usize,
    iy0: usize,
    iy1: usize,
}

impl GridStrip {
    fn new(nx: usize, ny: usize, ix0: usize, ix1: usize, iy0: usize, iy1: usize) -> Self {
        let w = ix1 - ix0;
        let h = iy1 - iy0;
        let dx = (ix0 + ix1).abs_diff(nx);
        let dy = (iy0 + iy1).abs_diff(ny);
        Self {
            cells: w.saturating_mul(h),
            max_dim: w.max(h),
            d_lo: dx.min(dy),
            d_hi: dx.max(dy),
            ix0,
            ix1,
            iy0,
            iy1,
        }
    }

    fn bucket_key(
        self,
    ) -> (
        std::cmp::Reverse<usize>,
        std::cmp::Reverse<usize>,
        usize,
        usize,
    ) {
        (
            std::cmp::Reverse(self.cells),
            std::cmp::Reverse(self.max_dim),
            self.d_lo,
            self.d_hi,
        )
    }
}

fn finalize_grid_strips(
    nx: usize,
    ny: usize,
    mut boxes: Vec<(usize, usize, usize, usize)>,
) -> (usize, Vec<GridStrip>) {
    boxes.sort_unstable();
    boxes.dedup();
    let mut cost = boxes.len();
    let mut out = Vec::with_capacity(boxes.len());
    for (ix0, ix1, iy0, iy1) in boxes {
        let g = GridStrip::new(nx, ny, ix0, ix1, iy0, iy1);
        cost = cost.saturating_add(g.cells.max(1));
        out.push(g);
    }
    out.sort_unstable_by_key(|g| g.bucket_key());
    (cost, out)
}

fn exact_grid_strips_prep_cost(xs_len: usize, ys_len: usize, strips_len: usize) -> usize {
    if strips_len == 0 {
        return 0;
    }
    let lookup_per_strip = binary_search_steps(xs_len)
        .saturating_add(binary_search_steps(ys_len))
        .saturating_mul(2)
        .saturating_add(1);
    strips_len
        .saturating_mul(lookup_per_strip)
        .saturating_add(sort_step_cost(strips_len).saturating_mul(2))
}

fn build_exact_grid_strips(
    xs: &[i128],
    ys: &[i128],
    sh: u32,
    strip_bvh: &super::strip_bvh::StripBvh,
    strips: &[usize],
) -> (usize, Vec<GridStrip>) {
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let mut boxes = Vec::with_capacity(strips.len());
    for &si in strips {
        let s = strip_bvh.strip(si);
        let ix0 = xs.partition_point(|&x| x <= (s.x0 << sh)).saturating_sub(1);
        let ix1 = xs.partition_point(|&x| x < (s.x1 << sh)).min(nx);
        if ix0 >= ix1 {
            continue;
        }
        let iy0 = ys.partition_point(|&y| y <= (s.y0 << sh)).saturating_sub(1);
        let iy1 = ys.partition_point(|&y| y < (s.y1 << sh)).min(ny);
        if iy0 >= iy1 {
            continue;
        }
        boxes.push((ix0, ix1, iy0, iy1));
    }
    finalize_grid_strips(nx, ny, boxes)
}

fn build_occupied_slices(
    nx: usize,
    ny: usize,
    grid_strips: &[GridStrip],
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<OccupiedSlices, ClipLimit> {
    if let Some(cap) = max_subrects
        && let Some(first) = grid_strips.first()
        && first.cells > cap
    {
        return Err(ClipLimit::Cells(first.cells));
    }
    charge_subrect_work(work_left, sort_step_cost(grid_strips.len()))?;
    let mut occ = OccupiedSlices::new(nx, ny);
    let mut idx = 0usize;
    while idx < grid_strips.len() {
        // Each `bucket_key()` equivalence class contains at most 16 distinct
        // grid rectangles (`D_4` images of one `(w, h, dx, dy)` box). Charging
        // and inserting each bucket atomically keeps `Cells` vs `Work` and
        // `occ.total` strictly invariant under reflection and 90° rotation.
        let key = grid_strips[idx].bucket_key();
        let start = idx;
        while idx < grid_strips.len() && grid_strips[idx].bucket_key() == key {
            idx += 1;
        }
        let chunk = &grid_strips[start..idx];
        let unit = 1usize.saturating_add(chunk[0].cells.max(1));
        charge_subrect_work(work_left, chunk.len().saturating_mul(unit))?;
        for g in chunk {
            occ.insert_rect_paid(g.ix0, g.ix1, g.iy0, g.iy1);
        }
        if let Some(cap) = max_subrects
            && occ.total > cap
        {
            return Err(ClipLimit::Cells(occ.total));
        }
    }
    charge_subrect_work(
        work_left,
        occ.total.saturating_add(sort_step_cost(occ.total)),
    )?;
    Ok(occ)
}

fn build_occupied_slices_symmetric(
    nx: usize,
    ny: usize,
    h: (usize, Vec<GridStrip>),
    v: (usize, Vec<GridStrip>),
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<OccupiedSlices, ClipLimit> {
    let ord =
        v.0.cmp(&h.0)
            .then_with(|| v.1.iter().map(|g| g.cells).cmp(h.1.iter().map(|g| g.cells)));
    match ord {
        std::cmp::Ordering::Less => build_occupied_slices(nx, ny, &v.1, max_subrects, work_left),
        std::cmp::Ordering::Greater => build_occupied_slices(nx, ny, &h.1, max_subrects, work_left),
        std::cmp::Ordering::Equal => {
            // Exact tie on total strip area and descending strip-size profile:
            // evaluate both covers under an even split of `work_left` and
            // combine outcomes commutatively so transposing the piece cannot
            // flip `Cells` vs `Work` or change remaining work.
            let rem = *work_left;
            let half = rem / 2;
            let mut w_h = half;
            let mut w_v = half;
            let res_h = build_occupied_slices(nx, ny, &h.1, max_subrects, &mut w_h);
            let res_v = build_occupied_slices(nx, ny, &v.1, max_subrects, &mut w_v);
            match (res_h, res_v) {
                (Ok(occ_h), Ok(_)) => {
                    *work_left = (rem & 1) + w_h + w_v;
                    Ok(occ_h)
                }
                (Err(ClipLimit::Cells(a)), Err(ClipLimit::Cells(b))) => {
                    *work_left = (rem & 1) + w_h + w_v;
                    Err(ClipLimit::Cells(a.max(b)))
                }
                (Err(ClipLimit::Cells(c)), _) | (_, Err(ClipLimit::Cells(c))) => {
                    *work_left = (rem & 1) + w_h + w_v;
                    Err(ClipLimit::Cells(c))
                }
                (Ok(_), Err(ClipLimit::Work))
                | (Err(ClipLimit::Work), Ok(_))
                | (Err(ClipLimit::Work), Err(ClipLimit::Work)) => {
                    *work_left = 0;
                    Err(ClipLimit::Work)
                }
            }
        }
    }
}

fn emit_occupied_subrects_exact(xs: &[i128], ys: &[i128], occ: OccupiedSlices) -> Vec<[i128; 4]> {
    let mut out = Vec::with_capacity(occ.total);
    if occ.transpose {
        for (ix, runs) in occ.slices {
            let (x0, x1) = (xs[ix], xs[ix + 1]);
            for (a, b) in runs {
                for iy in a..b {
                    out.push([x0, ys[iy], x1, ys[iy + 1]]);
                }
            }
        }
        out.sort_unstable_by_key(|r| (r[1], r[0]));
    } else {
        for (iy, runs) in occ.slices {
            let (y0, y1) = (ys[iy], ys[iy + 1]);
            for (a, b) in runs {
                for ix in a..b {
                    out.push([xs[ix], y0, xs[ix + 1], y1]);
                }
            }
        }
    }
    out
}

enum ExactLeafSubrects {
    Single(LeafBox),
    Grid {
        xs: Vec<i128>,
        ys: Vec<i128>,
        occ: OccupiedSlices,
    },
}

impl ExactLeafSubrects {
    fn count(&self) -> usize {
        match self {
            Self::Single(_) => 1,
            Self::Grid { occ, .. } => occ.total,
        }
    }

    fn needs_plan_sort(&self) -> bool {
        matches!(self, Self::Grid { occ, .. } if occ.transpose)
    }

    fn try_for_each<E>(&self, mut f: impl FnMut(LeafBox) -> Result<(), E>) -> Result<(), E> {
        match self {
            &Self::Single(q) => f(q),
            Self::Grid { xs, ys, occ } => {
                if occ.transpose {
                    for (&ix, runs) in &occ.slices {
                        let (x0, x1) = (xs[ix], xs[ix + 1]);
                        for (&a, &b) in runs {
                            for iy in a..b {
                                f([x0, ys[iy], x1, ys[iy + 1]])?;
                            }
                        }
                    }
                } else {
                    for (&iy, runs) in &occ.slices {
                        let (y0, y1) = (ys[iy], ys[iy + 1]);
                        for (&a, &b) in runs {
                            for ix in a..b {
                                f([xs[ix], y0, xs[ix + 1], y1])?;
                            }
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn into_vec(self) -> Vec<LeafBox> {
        match self {
            Self::Single(q) => vec![q],
            Self::Grid { xs, ys, occ } => emit_occupied_subrects_exact(&xs, &ys, occ),
        }
    }
}

fn clip_leaf_exact_subrects_raw(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<ExactLeafSubrects, ClipLimit> {
    let (xs, ys) = collect_leaf_grid_lines_exact(q, sh, features, include_pin_chords, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return Ok(ExactLeafSubrects::Single(q));
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let [qx0, qy0, qx1, qy1] = q;
    let occ = match features.v_bvh.len().cmp(&features.h_bvh.len()) {
        std::cmp::Ordering::Less => {
            let mut strips = Vec::new();
            if !features.v_bvh.collect_overlapping_scaled_budgeted(
                qx0,
                qy0,
                qx1,
                qy1,
                sh,
                &mut strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            charge_subrect_work(
                work_left,
                exact_grid_strips_prep_cost(xs.len(), ys.len(), strips.len()),
            )?;
            let (_, grid_strips) = build_exact_grid_strips(&xs, &ys, sh, &features.v_bvh, &strips);
            build_occupied_slices(nx, ny, &grid_strips, max_subrects, work_left)?
        }
        std::cmp::Ordering::Greater => {
            let mut strips = Vec::new();
            if !features.h_bvh.collect_overlapping_scaled_budgeted(
                qx0,
                qy0,
                qx1,
                qy1,
                sh,
                &mut strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            charge_subrect_work(
                work_left,
                exact_grid_strips_prep_cost(xs.len(), ys.len(), strips.len()),
            )?;
            let (_, grid_strips) = build_exact_grid_strips(&xs, &ys, sh, &features.h_bvh, &strips);
            build_occupied_slices(nx, ny, &grid_strips, max_subrects, work_left)?
        }
        std::cmp::Ordering::Equal => {
            let mut h_strips = Vec::new();
            let mut v_strips = Vec::new();
            if !features.h_bvh.collect_overlapping_scaled_budgeted(
                qx0,
                qy0,
                qx1,
                qy1,
                sh,
                &mut h_strips,
                work_left,
            ) || !features.v_bvh.collect_overlapping_scaled_budgeted(
                qx0,
                qy0,
                qx1,
                qy1,
                sh,
                &mut v_strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            let prep_cost =
                exact_grid_strips_prep_cost(xs.len(), ys.len(), h_strips.len()).saturating_add(
                    exact_grid_strips_prep_cost(xs.len(), ys.len(), v_strips.len()),
                );
            charge_subrect_work(work_left, prep_cost)?;
            let h = build_exact_grid_strips(&xs, &ys, sh, &features.h_bvh, &h_strips);
            let v = build_exact_grid_strips(&xs, &ys, sh, &features.v_bvh, &v_strips);
            build_occupied_slices_symmetric(nx, ny, h, v, max_subrects, work_left)?
        }
    };
    Ok(ExactLeafSubrects::Grid { xs, ys, occ })
}

fn clip_leaf_exact_subrects(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<Vec<[i128; 4]>, ClipLimit> {
    clip_leaf_exact_subrects_raw(q, sh, features, include_pin_chords, max_subrects, work_left)
        .map(ExactLeafSubrects::into_vec)
}

#[cfg(test)]
pub(crate) fn clip_leaf_exact_subrects_for_test(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<Vec<[i128; 4]>, ClipLimit> {
    clip_leaf_exact_subrects(q, sh, features, include_pin_chords, max_subrects, work_left)
}

/// Initial canonical `∂U`/`∂B_k`/`∂F_k` decomposition of the whole piece
/// bounding box for the no-size-refinement path (`MeshSize::Unbounded`),
/// enforcing `most` before materializing any quadratic clipping grid.
pub(crate) fn initial_no_size_subrects(
    space: &CoordSpace,
    features: &PieceFeatures,
    most: usize,
    work_left: &mut usize,
) -> Result<Vec<LeafBox>, MeshError> {
    let cap = most.min(MOST_QUADTREE_NODES);
    let map_err = |err: ClipLimit| match err {
        ClipLimit::Cells(counted) => MeshError::Memory(MeshMemoryError::Cells {
            most: cap,
            counted: super::CellCount::from_usize(counted),
            leaves: 0,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }),
        ClipLimit::Work => MeshError::Memory(MeshMemoryError::ClipWork {
            limit: MOST_QUADTREE_NODES,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }),
    };
    let sh = space.scale_shift;
    let q = [0, 0, space.width << sh, space.height << sh];
    clip_leaf_exact_subrects(q, sh, features, false, Some(cap), work_left).map_err(map_err)
}

fn isolation_budget_err(features: &PieceFeatures) -> MeshError {
    MeshError::Memory(MeshMemoryError::RefinementWork {
        bound: features.bound,
        shapes: features.shapes_count,
        cuts: features.cuts_count,
    })
}

fn clip_work_err(features: &PieceFeatures) -> MeshError {
    MeshError::Memory(MeshMemoryError::ClipWork {
        limit: MOST_CLIP_WORK,
        bound: features.bound,
        shapes: features.shapes_count,
        cuts: features.cuts_count,
    })
}

fn charge_isolation_work(
    work_left: &mut usize,
    cost: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if cost > *work_left {
        *work_left = 0;
        return Err(isolation_budget_err(features));
    }
    *work_left -= cost;
    Ok(())
}

fn charge_clip_work(
    work_left: &mut usize,
    cost: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if cost > *work_left {
        *work_left = 0;
        return Err(clip_work_err(features));
    }
    *work_left -= cost;
    Ok(())
}

fn collect_leaf_grid_lines_exact(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    work_left: &mut usize,
) -> Result<(Vec<i128>, Vec<i128>), ClipLimit> {
    let [qx0, qy0, qx1, qy1] = q;
    let mut xs = vec![qx0, qx1];
    let mut ys = vec![qy0, qy1];
    if !features
        .v_clip_edges
        .collect_vertical_in_scaled_budgeted(qx0, qy0, qx1, qy1, sh, &mut xs, work_left)
        || !features
            .h_clip_edges
            .collect_horizontal_in_scaled_budgeted(qx0, qy0, qx1, qy1, sh, &mut ys, work_left)
    {
        return Err(ClipLimit::Work);
    }
    if include_pin_chords
        && !collect_pin_chords_exact_budgeted(q, sh, features, &mut xs, &mut ys, work_left)
    {
        return Err(ClipLimit::Work);
    }
    charge_subrect_work(
        work_left,
        sort_step_cost(xs.len())
            .saturating_add(xs.len())
            .saturating_add(sort_step_cost(ys.len()))
            .saturating_add(ys.len()),
    )?;
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    Ok((xs, ys))
}

fn collect_leaf_grid_lines_exact_budgeted(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<(Vec<i128>, Vec<i128>), MeshError> {
    collect_leaf_grid_lines_exact(q, sh, features, true, work_left)
        .map_err(|_| isolation_budget_err(features))
}

#[allow(clippy::too_many_arguments)]
fn exact_subrect_has_unshorted(
    sub: [i128; 4],
    sh: u32,
    space: &CoordSpace,
    face: super::strip_bvh::LocalIRect,
    world_face: &geometry::Rect,
    world_px2: i128,
    world_py2: i128,
    h_fine: Option<Dyadic>,
    aspect: f64,
) -> Result<bool, MeshError> {
    let [x0, y0, x1, y1] = sub;
    if !face.overlaps_scaled(x0, y0, x1, y1, sh) {
        return Ok(false);
    }
    let (pc, qc) = subrect_divisions_exact(x1 - x0, y1 - y0, sh, h_fine, aspect)?;
    if pc.exceeds_usize(2) || qc.exceeds_usize(2) {
        return Ok(true);
    }
    let p = pc.to_usize_exact().expect("<= 2") as u32;
    let qn = qc.to_usize_exact().expect("<= 2") as u32;
    for s in 0..p {
        for t in 0..qn {
            let cell = LocalCell {
                base_x: x0,
                span_x: x1 - x0,
                s,
                p,
                base_y: y0,
                span_y: y1 - y0,
                t,
                q: qn,
            };
            if cell.overlaps_world_rect(world_face, space)
                && !cell.contains_exact_doubled(world_px2, world_py2, space)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn select_probe_strips_exact<'a>(
    fx0: i128,
    fy0: i128,
    fx1: i128,
    fy1: i128,
    sh: u32,
    features: &'a PieceFeatures,
    work_left: &mut usize,
) -> Result<(&'a super::strip_bvh::StripBvh, Vec<usize>), MeshError> {
    match features.v_bvh.len().cmp(&features.h_bvh.len()) {
        std::cmp::Ordering::Less => {
            let mut strips = Vec::new();
            if !features.v_bvh.collect_overlapping_scaled_budgeted(
                fx0,
                fy0,
                fx1,
                fy1,
                sh,
                &mut strips,
                work_left,
            ) {
                return Err(isolation_budget_err(features));
            }
            Ok((&features.v_bvh, strips))
        }
        std::cmp::Ordering::Greater => {
            let mut strips = Vec::new();
            if !features.h_bvh.collect_overlapping_scaled_budgeted(
                fx0,
                fy0,
                fx1,
                fy1,
                sh,
                &mut strips,
                work_left,
            ) {
                return Err(isolation_budget_err(features));
            }
            Ok((&features.h_bvh, strips))
        }
        std::cmp::Ordering::Equal => {
            let mut h_strips = Vec::new();
            let mut v_strips = Vec::new();
            if !features.h_bvh.collect_overlapping_scaled_budgeted(
                fx0,
                fy0,
                fx1,
                fy1,
                sh,
                &mut h_strips,
                work_left,
            ) || !features.v_bvh.collect_overlapping_scaled_budgeted(
                fx0,
                fy0,
                fx1,
                fy1,
                sh,
                &mut v_strips,
                work_left,
            ) {
                return Err(isolation_budget_err(features));
            }
            if v_strips.len() < h_strips.len() {
                Ok((&features.v_bvh, v_strips))
            } else {
                Ok((&features.h_bvh, h_strips))
            }
        }
    }
}

/// Checks whether clipping `leaf` (including `∂U`, `∂B_k`, `∂F_k`, pin chord
/// splits, and `aspect` subdivisions) produces at least one cell overlapping
/// `face` that does NOT contain `pin` in its closed box, without materializing
/// the leaf's full Cartesian subrectangle grid.
///
/// For each occupied strip overlapping `leaf ∩ face`, testing only the at most
/// four corner grid cells `{c_ix0, c_ix1 - 1} × {c_iy0, c_iy1 - 1}` is exact:
/// a single point `pin` can lie in the closed span of at most two consecutive
/// grid intervals along each axis.
#[allow(clippy::too_many_arguments)]
pub(crate) fn leaf_has_unshorted_cell_for_face(
    q: LeafBox,
    space: &CoordSpace,
    features: &PieceFeatures,
    face: super::strip_bvh::LocalIRect,
    pin: (i128, i128),
    h_fine: Option<Dyadic>,
    aspect: f64,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let world_face = geometry::Rect {
        x0: (i128::from(space.origin.0) + face.x0) as i64,
        y0: (i128::from(space.origin.1) + face.y0) as i64,
        x1: (i128::from(space.origin.0) + face.x1) as i64,
        y1: (i128::from(space.origin.1) + face.y1) as i64,
    };
    let world_px2 = pin.0 + 2 * i128::from(space.origin.0);
    let world_py2 = pin.1 + 2 * i128::from(space.origin.1);
    let sh = space.scale_shift;
    let (xs, ys) = collect_leaf_grid_lines_exact_budgeted(q, sh, features, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return exact_subrect_has_unshorted(
            q,
            sh,
            space,
            face,
            &world_face,
            world_px2,
            world_py2,
            h_fine,
            aspect,
        );
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let fx0 = q[0].max(face.x0 << sh);
    let fy0 = q[1].max(face.y0 << sh);
    let fx1 = q[2].min(face.x1 << sh);
    let fy1 = q[3].min(face.y1 << sh);
    if fx0 >= fx1 || fy0 >= fy1 {
        return Ok(false);
    }
    let lookup_cost = binary_search_steps(xs.len())
        .saturating_add(binary_search_steps(ys.len()))
        .saturating_mul(2);
    charge_isolation_work(work_left, lookup_cost, features)?;
    let f_ix0 = xs.partition_point(|&x| x <= fx0).saturating_sub(1);
    let f_ix1 = xs.partition_point(|&x| x < fx1).min(nx);
    let f_iy0 = ys.partition_point(|&y| y <= fy0).saturating_sub(1);
    let f_iy1 = ys.partition_point(|&y| y < fy1).min(ny);
    if f_ix0 >= f_ix1 || f_iy0 >= f_iy1 {
        return Ok(false);
    }
    let (strip_bvh, strips) =
        select_probe_strips_exact(fx0, fy0, fx1, fy1, sh, features, work_left)?;
    // Charge all overlapping strip endpoint lookups and corner checks up front
    // so accept/refuse budgets remain invariant to strip order and witness
    // position under D_4.
    charge_isolation_work(
        work_left,
        strips.len().saturating_mul(lookup_cost.saturating_add(4)),
        features,
    )?;
    for &si in &strips {
        let s = strip_bvh.strip(si);
        let ix0 = xs
            .partition_point(|&x| x <= (s.x0 << sh))
            .saturating_sub(1)
            .max(f_ix0);
        let ix1 = xs.partition_point(|&x| x < (s.x1 << sh)).min(f_ix1);
        let iy0 = ys
            .partition_point(|&y| y <= (s.y0 << sh))
            .saturating_sub(1)
            .max(f_iy0);
        let iy1 = ys.partition_point(|&y| y < (s.y1 << sh)).min(f_iy1);
        if ix0 >= ix1 || iy0 >= iy1 {
            continue;
        }
        for &ix in &[ix0, ix1 - 1] {
            for &iy in &[iy0, iy1 - 1] {
                if exact_subrect_has_unshorted(
                    [xs[ix], ys[iy], xs[ix + 1], ys[iy + 1]],
                    sh,
                    space,
                    face,
                    &world_face,
                    world_px2,
                    world_py2,
                    h_fine,
                    aspect,
                )? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[derive(Clone, Copy, Debug)]
struct KeptSubRect {
    box_geom: LeafBox,
    p: u32,
    q: u32,
    first_cell: usize,
    cell_w: f64,
    cell_h: f64,
}

impl KeptSubRect {
    fn cell_index(&self, s: u32, t: u32) -> usize {
        self.first_cell + (s as usize) * (self.q as usize) + (t as usize)
    }

    fn x_key(&self, s: u32, space: &CoordSpace) -> LineKey {
        let [x0, _, x1, _] = self.box_geom;
        ExactCoord::from_sub_edge(x0, x1 - x0, s, self.p, space.scale_shift)
    }

    fn y_key(&self, t: u32, space: &CoordSpace) -> LineKey {
        let [_, y0, _, y1] = self.box_geom;
        ExactCoord::from_sub_edge(y0, y1 - y0, t, self.q, space.scale_shift)
    }
}

struct SubRectPlan {
    box_geom: LeafBox,
    p: u32,
    q: u32,
    cell_w: f64,
    cell_h: f64,
}

enum LeafClipErr {
    Raised(Raised),
    Cells(CellCount),
    Work,
}

fn leaf_bucket_key(leaf: LeafBox, space: &CoordSpace) -> (u128, u128, u128, u128) {
    let [x0, y0, x1, y1] = leaf;
    let sh = space.scale_shift;
    let w = (x1 - x0) as u128;
    let h = (y1 - y0) as u128;
    let dx = ((x0 + x1) - (space.width << sh)).unsigned_abs();
    let dy = ((y0 + y1) - (space.height << sh)).unsigned_abs();
    (w.max(h), w.min(h), dx.min(dy), dx.max(dy))
}

fn clip_one_leaf(
    leaf: LeafBox,
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    leaf_cap: usize,
    retain_budget: usize,
    work_left: &mut usize,
) -> Result<(Vec<SubRectPlan>, usize), LeafClipErr> {
    let map_clip = |err: ClipLimit| match err {
        ClipLimit::Cells(extra) => LeafClipErr::Cells(CellCount::from_usize(extra)),
        ClipLimit::Work => LeafClipErr::Work,
    };
    let shift = qt.space.scale_shift;
    let subs = clip_leaf_exact_subrects_raw(leaf, shift, features, true, Some(leaf_cap), work_left)
        .map_err(map_clip)?;
    // Charge both streamed aspect-division counting and plan materialization
    // up front so neither pass runs once `work_left` reaches zero and refusal
    // budgets stay invariant to `retain_budget` under `D_4`.
    charge_subrect_work(work_left, subs.count().saturating_mul(2)).map_err(map_clip)?;
    let mut leaf_cells = CellCountAccum::ZERO;
    subs.try_for_each(|sub| {
        let (pc, qc) = subrect_divisions_exact(
            sub[2] - sub[0],
            sub[3] - sub[1],
            shift,
            qt.h_fine,
            qt.aspect,
        )
        .map_err(LeafClipErr::Raised)?;
        leaf_cells.add(pc.mul(qc));
        Ok(())
    })?;
    let leaf_cells = leaf_cells.finish();
    if leaf_cells.exceeds_usize(leaf_cap) {
        return Err(LeafClipErr::Cells(leaf_cells));
    }
    let cells = leaf_cells.to_usize_exact().expect("<= leaf_cap");
    if cells > retain_budget {
        return Ok((Vec::new(), cells));
    }
    let mut plans = Vec::with_capacity(subs.count());
    subs.try_for_each(|sub| {
        let (pc, qc) = subrect_divisions_exact(
            sub[2] - sub[0],
            sub[3] - sub[1],
            shift,
            qt.h_fine,
            qt.aspect,
        )
        .map_err(LeafClipErr::Raised)?;
        let p = u32::try_from(pc.to_usize_exact().expect("<= leaf_cap")).unwrap_or(u32::MAX);
        let qn = u32::try_from(qc.to_usize_exact().expect("<= leaf_cap")).unwrap_or(u32::MAX);
        let cell_w = python_format::true_divide_wide(sub[2] - sub[0], i128::from(p) << shift);
        let cell_h = python_format::true_divide_wide(sub[3] - sub[1], i128::from(qn) << shift);
        plans.push(SubRectPlan {
            box_geom: sub,
            p,
            q: qn,
            cell_w,
            cell_h,
        });
        Ok(())
    })?;
    if subs.needs_plan_sort() {
        plans.sort_unstable_by_key(|p| (p.box_geom[1], p.box_geom[0]));
    }
    Ok((plans, cells))
}

#[allow(clippy::too_many_arguments)]
fn clip_leaf_bucket(
    bucket: &[usize],
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    confirmed_cells: &mut usize,
    retained_subrects: &mut usize,
    work_left: &mut usize,
    per_leaf: &mut [Vec<SubRectPlan>],
) -> Result<(), MeshError> {
    let mut pending: Vec<usize> = bucket.to_vec();
    let mut logical_rem = *work_left;
    let mut prev_share = 0usize;
    loop {
        let r = pending.len();
        let share = logical_rem / r;
        if prev_share > 0 && share <= prev_share {
            *work_left = 0;
            return Err(clip_work_err(features));
        }
        let rem_cells = most.saturating_sub(*confirmed_cells);
        let mut next_pending = Vec::new();
        let mut raised_err: Option<Raised> = None;
        let mut max_cells_err: Option<CellCount> = None;
        let mut pass_done_cells = 0usize;
        let mut pass_total_spent = 0usize;
        let mut pass_plans: Vec<(usize, Vec<SubRectPlan>)> = Vec::new();
        for &li in &pending {
            // Every leaf overlaps `U` (>= 1 cell), so once `pass_done_cells`
            // already reached `rem_cells`, any further leaf exceeds the cap;
            // drop retained plans before allocating the next leaf's subrects.
            if pass_done_cells >= rem_cells {
                pass_plans.clear();
                pass_plans.shrink_to_fit();
            }
            let retain_budget = if raised_err.is_none() && max_cells_err.is_none() {
                rem_cells.saturating_sub(pass_done_cells)
            } else {
                0
            };
            let mut w = share;
            match clip_one_leaf(
                qt.leaves[li],
                qt,
                features,
                rem_cells,
                retain_budget,
                &mut w,
            ) {
                Ok((plans, cells)) => {
                    pass_done_cells = pass_done_cells.saturating_add(cells);
                    pass_total_spent = pass_total_spent.saturating_add(share - w);
                    if raised_err.is_none()
                        && max_cells_err.is_none()
                        && pass_done_cells <= rem_cells
                    {
                        pass_plans.push((li, plans));
                    } else {
                        pass_plans.clear();
                        pass_plans.shrink_to_fit();
                    }
                }
                Err(LeafClipErr::Raised(e)) => {
                    pass_total_spent = pass_total_spent.saturating_add(share - w);
                    if raised_err.is_none() {
                        raised_err = Some(e);
                    }
                    pass_plans.clear();
                    pass_plans.shrink_to_fit();
                }
                Err(LeafClipErr::Cells(extra)) => {
                    pass_total_spent = pass_total_spent.saturating_add(share - w);
                    max_cells_err = Some(max_cells_err.map_or(extra, |m| m.max(extra)));
                    pass_plans.clear();
                    pass_plans.shrink_to_fit();
                }
                Err(LeafClipErr::Work) => {
                    pass_total_spent = pass_total_spent.saturating_add(share);
                    next_pending.push(li);
                }
            }
        }
        if let Some(e) = raised_err {
            return Err(MeshError::Raised(e));
        }
        let next_confirmed = confirmed_cells.saturating_add(pass_done_cells);
        if let Some(extra) = max_cells_err {
            let reported = extra
                .add_usize(*confirmed_cells)
                .max(CellCount::from_usize(next_confirmed));
            return Err(MeshError::Memory(MeshMemoryError::Cells {
                most,
                counted: reported,
                leaves: qt.leaves.len(),
                bound: features.bound,
                shapes: features.shapes_count,
                cuts: features.cuts_count,
            }));
        }
        if next_confirmed > most {
            return Err(MeshError::Memory(MeshMemoryError::Cells {
                most,
                counted: super::CellCount::from_usize(next_confirmed),
                leaves: qt.leaves.len(),
                bound: features.bound,
                shapes: features.shapes_count,
                cuts: features.cuts_count,
            }));
        }
        for (li, plans) in pass_plans {
            *retained_subrects = retained_subrects.saturating_add(plans.len());
            per_leaf[li] = plans;
        }
        *confirmed_cells = next_confirmed;
        logical_rem = logical_rem.saturating_sub(pass_total_spent);
        if next_pending.is_empty() {
            *work_left = logical_rem;
            return Ok(());
        }
        if next_pending.len() == r {
            *work_left = 0;
            return Err(clip_work_err(features));
        }
        prev_share = share;
        pending = next_pending;
    }
}

#[cfg(test)]
pub(crate) const SUBRECT_PLAN_BYTES_FOR_TEST: usize = std::mem::size_of::<SubRectPlan>();

#[cfg(test)]
pub(crate) fn clip_leaf_bucket_retained_len_for_test(
    bucket: &[usize],
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    work_left: &mut usize,
) -> (Result<(), MeshError>, usize) {
    let mut confirmed_cells = 0usize;
    let mut retained_subrects = 0usize;
    let mut per_leaf: Vec<Vec<SubRectPlan>> = (0..qt.leaves.len()).map(|_| Vec::new()).collect();
    let res = clip_leaf_bucket(
        bucket,
        qt,
        features,
        most,
        &mut confirmed_cells,
        &mut retained_subrects,
        work_left,
        &mut per_leaf,
    );
    (res, retained_subrects)
}

fn collect_kept_subrects(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    work_left: &mut usize,
) -> Result<(Vec<KeptSubRect>, usize), MeshError> {
    let order_cost = sort_step_cost(qt.leaves.len()).max(qt.leaves.len());
    if order_cost > *work_left {
        *work_left = 0;
        return Err(clip_work_err(features));
    }
    *work_left -= order_cost;
    let mut order: Vec<((u128, u128, u128, u128), usize)> = qt
        .leaves
        .iter()
        .enumerate()
        .map(|(i, &leaf)| (leaf_bucket_key(leaf, &qt.space), i))
        .collect();
    order.sort_unstable_by_key(|&(k, _)| k);
    let mut per_leaf: Vec<Vec<SubRectPlan>> = (0..qt.leaves.len()).map(|_| Vec::new()).collect();
    let mut confirmed_cells = 0usize;
    let mut retained_subrects = 0usize;
    let mut bucket: Vec<usize> = Vec::with_capacity(16);
    let mut idx = 0usize;
    while idx < order.len() {
        let key = order[idx].0;
        bucket.clear();
        while idx < order.len() && order[idx].0 == key {
            bucket.push(order[idx].1);
            idx += 1;
        }
        clip_leaf_bucket(
            &bucket,
            qt,
            features,
            most,
            &mut confirmed_cells,
            &mut retained_subrects,
            work_left,
            &mut per_leaf,
        )?;
    }
    charge_clip_work(
        work_left,
        qt.leaves.len().saturating_add(retained_subrects),
        features,
    )?;
    let mut kept = Vec::with_capacity(retained_subrects);
    let mut first_cell = 0usize;
    for plans in per_leaf {
        for plan in plans {
            kept.push(KeptSubRect {
                box_geom: plan.box_geom,
                p: plan.p,
                q: plan.q,
                first_cell,
                cell_w: plan.cell_w,
                cell_h: plan.cell_h,
            });
            first_cell += (plan.p as usize) * (plan.q as usize);
        }
    }
    Ok((kept, first_cell))
}

fn emit_cells(
    kept: &[KeptSubRect],
    total_cells: usize,
    space: &CoordSpace,
    check_world_edges: bool,
) -> Result<(Vec<[f64; 4]>, Vec<LocalCell>), Raised> {
    let mut world_cells = Vec::with_capacity(total_cells);
    let mut local_cells = Vec::with_capacity(total_cells);
    for sr in kept {
        let [x0, y0, x1, y1] = sr.box_geom;
        let (span_x, span_y) = (x1 - x0, y1 - y0);
        for s in 0..sr.p {
            for t in 0..sr.q {
                let lc = LocalCell {
                    base_x: x0,
                    span_x,
                    s,
                    p: sr.p,
                    base_y: y0,
                    span_y,
                    t,
                    q: sr.q,
                };
                let world_box = if check_world_edges {
                    lc.to_world_f64_checked(space)?
                } else {
                    lc.to_world_f64_unchecked(space)
                };
                world_cells.push(world_box);
                local_cells.push(lc);
            }
        }
    }
    Ok((world_cells, local_cells))
}

type InternalSectionMeta<'a> = (
    &'a mut Vec<FaceGeom>,
    &'a mut BTreeMap<LineKey, Vec<usize>>,
    &'a mut BTreeMap<LineKey, Vec<usize>>,
);

type AxisSectionMeta<'a> = (&'a mut Vec<FaceGeom>, &'a mut BTreeMap<LineKey, Vec<usize>>);

fn emit_internal_faces(
    kept: &[KeptSubRect],
    space: &CoordSpace,
    mesh: &mut Mesh,
    mut section_meta: Option<InternalSectionMeta<'_>>,
) {
    for sr in kept {
        if sr.p > 1 {
            let factor = sr.cell_h / sr.cell_w;
            for s in 0..sr.p - 1 {
                if let Some((face_geom, x_line_faces, _)) = section_meta.as_mut() {
                    let at = sr.x_key(s + 1, space);
                    let bucket = x_line_faces.entry(at).or_default();
                    for t in 0..sr.q {
                        let f = mesh.face(sr.cell_index(s, t), sr.cell_index(s + 1, t), factor);
                        let lo = sr.y_key(t, space);
                        let hi = sr.y_key(t + 1, space);
                        face_geom.push(FaceGeom {
                            axis: Axis::X,
                            at,
                            lo,
                            hi,
                        });
                        bucket.push(f);
                    }
                } else {
                    for t in 0..sr.q {
                        mesh.face(sr.cell_index(s, t), sr.cell_index(s + 1, t), factor);
                    }
                }
            }
        }
        if sr.q > 1 {
            let factor = sr.cell_w / sr.cell_h;
            for t in 0..sr.q - 1 {
                if let Some((face_geom, _, y_line_faces)) = section_meta.as_mut() {
                    let at = sr.y_key(t + 1, space);
                    let bucket = y_line_faces.entry(at).or_default();
                    for s in 0..sr.p {
                        let f = mesh.face(sr.cell_index(s, t), sr.cell_index(s, t + 1), factor);
                        let lo = sr.x_key(s, space);
                        let hi = sr.x_key(s + 1, space);
                        face_geom.push(FaceGeom {
                            axis: Axis::Y,
                            at,
                            lo,
                            hi,
                        });
                        bucket.push(f);
                    }
                } else {
                    for s in 0..sr.p {
                        mesh.face(sr.cell_index(s, t), sr.cell_index(s, t + 1), factor);
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct SideRun {
    lo: LineKey,
    hi: LineKey,
    sr_idx: usize,
}

fn emit_inter_subrect_faces_axis(
    kept: &[KeptSubRect],
    space: &CoordSpace,
    axis: Axis,
    mesh: &mut Mesh,
    mut section_meta: Option<AxisSectionMeta<'_>>,
) {
    let mut neg_sides: BTreeMap<LineKey, Vec<SideRun>> = BTreeMap::new();
    let mut pos_sides: BTreeMap<LineKey, Vec<SideRun>> = BTreeMap::new();
    for (sr_idx, sr) in kept.iter().enumerate() {
        let (at_neg, at_pos, lo, hi) = match axis {
            Axis::X => (
                sr.x_key(sr.p, space),
                sr.x_key(0, space),
                sr.y_key(0, space),
                sr.y_key(sr.q, space),
            ),
            Axis::Y => (
                sr.y_key(sr.q, space),
                sr.y_key(0, space),
                sr.x_key(0, space),
                sr.x_key(sr.p, space),
            ),
        };
        neg_sides
            .entry(at_neg)
            .or_default()
            .push(SideRun { lo, hi, sr_idx });
        pos_sides
            .entry(at_pos)
            .or_default()
            .push(SideRun { lo, hi, sr_idx });
    }

    for (at, mut left_runs) in neg_sides {
        let Some(mut right_runs) = pos_sides.remove(&at) else {
            continue;
        };
        left_runs.sort_unstable_by_key(|a| a.lo);
        right_runs.sort_unstable_by_key(|a| a.lo);
        let (mut li, mut ca) = (0usize, 0u32);
        let (mut ri, mut cb) = (0usize, 0u32);
        let mut bucket = section_meta
            .as_mut()
            .map(|(fg, lf)| (&mut **fg, lf.entry(at).or_default()));
        while li < left_runs.len() && ri < right_runs.len() {
            let lr = left_runs[li];
            let rr = right_runs[ri];
            if lr.hi <= rr.lo {
                li += 1;
                ca = 0;
                continue;
            }
            if rr.hi <= lr.lo {
                ri += 1;
                cb = 0;
                continue;
            }
            let sr_a = &kept[lr.sr_idx];
            let sr_b = &kept[rr.sr_idx];
            let gap = match axis {
                Axis::X => (sr_a.cell_w + sr_b.cell_w) * 0.5,
                Axis::Y => (sr_a.cell_h + sr_b.cell_h) * 0.5,
            };
            let (na, nb) = match axis {
                Axis::X => (sr_a.q, sr_b.q),
                Axis::Y => (sr_a.p, sr_b.p),
            };
            while ca < na && cb < nb {
                let (a_lo, a_hi, b_lo, b_hi) = match axis {
                    Axis::X => (
                        sr_a.y_key(ca, space),
                        sr_a.y_key(ca + 1, space),
                        sr_b.y_key(cb, space),
                        sr_b.y_key(cb + 1, space),
                    ),
                    Axis::Y => (
                        sr_a.x_key(ca, space),
                        sr_a.x_key(ca + 1, space),
                        sr_b.x_key(cb, space),
                        sr_b.x_key(cb + 1, space),
                    ),
                };
                if a_hi <= b_lo {
                    ca += 1;
                    continue;
                }
                if b_hi <= a_lo {
                    cb += 1;
                    continue;
                }
                let ov_lo = a_lo.max(b_lo);
                let ov_hi = a_hi.min(b_hi);
                if ov_lo < ov_hi {
                    let shared = LineKey::span_f64(ov_lo, ov_hi);
                    let (cell_a, cell_b) = match axis {
                        Axis::X => (sr_a.cell_index(sr_a.p - 1, ca), sr_b.cell_index(0, cb)),
                        Axis::Y => (sr_a.cell_index(ca, sr_a.q - 1), sr_b.cell_index(cb, 0)),
                    };
                    let f = mesh.face(cell_a, cell_b, shared / gap);
                    if let Some((face_geom, line_bucket)) = bucket.as_mut() {
                        face_geom.push(FaceGeom {
                            axis,
                            at,
                            lo: ov_lo,
                            hi: ov_hi,
                        });
                        line_bucket.push(f);
                    }
                }
                if a_hi < b_hi {
                    ca += 1;
                } else if b_hi < a_hi {
                    cb += 1;
                } else {
                    ca += 1;
                    cb += 1;
                }
            }
            if lr.hi < rr.hi {
                li += 1;
                ca = 0;
            } else if rr.hi < lr.hi {
                ri += 1;
                cb = 0;
            } else {
                li += 1;
                ca = 0;
                ri += 1;
                cb = 0;
            }
        }
    }
}

/// Maximum leaf-clipping, cell-emission, BVH, and face-indexing work budget per
/// piece (`64 * MOST_CELLS`).
pub(crate) const MOST_CLIP_WORK: usize = 1 << 30;

/// Clips all quadtree leaves against canonical `∂U`, `∂B_k`, `∂F_k`, and
/// single-pin critical chords, applies local aspect subdivision, checks world
/// `f64` cell edge monotonicity, and builds all internal and inter-leaf FVM
/// faces plus the `LocalCellBvh`. When `record_sections` is false, section
/// geometry (`face_geom`, `x_line_faces`, `y_line_faces`) is left empty while
/// emitting identical electrical FVM faces.
pub(crate) fn clip_and_build_mesh(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    record_sections: bool,
    check_world_edges: bool,
) -> Result<ClippedMesh, MeshError> {
    let mut work_left = MOST_CLIP_WORK;
    clip_and_build_mesh_inner(
        qt,
        features,
        most,
        record_sections,
        check_world_edges,
        &mut work_left,
    )
}

pub(crate) fn mesh_emission_work_cost(total_cells: usize, subrects: usize) -> usize {
    // Covers cell emission (`total_cells`), full `LocalCellBvh::build` item
    // visits and rank partitioning (`symmetric_bvh_build_steps(total_cells)`),
    // internal and inter-subrect face sweeps (`<= 4 * total_cells`), and
    // two-axis inter-subrect boundary sorting.
    crate::exact::symmetric_bvh_build_steps(total_cells)
        .saturating_add(total_cells.saturating_mul(5))
        .saturating_add(sort_step_cost(subrects).saturating_mul(2))
}

#[cfg(test)]
pub(crate) fn clip_and_build_mesh_with_work(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    record_sections: bool,
    work_left: &mut usize,
) -> Result<ClippedMesh, MeshError> {
    clip_and_build_mesh_inner(qt, features, most, record_sections, false, work_left)
}

fn clip_and_build_mesh_inner(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    record_sections: bool,
    check_world_edges: bool,
    work_left: &mut usize,
) -> Result<ClippedMesh, MeshError> {
    let (kept, total_cells) = collect_kept_subrects(qt, features, most, work_left)?;
    charge_clip_work(
        work_left,
        mesh_emission_work_cost(total_cells, kept.len()),
        features,
    )?;
    let (world_cells, local_cells) =
        emit_cells(&kept, total_cells, &qt.space, check_world_edges).map_err(MeshError::Raised)?;
    let cell_bvh = LocalCellBvh::build(&local_cells, &qt.space);
    let mut mesh = Mesh {
        origin: qt.space.origin,
        cells: world_cells,
        a: Vec::new(),
        b: Vec::new(),
        factor: Vec::new(),
        sections: Vec::new(),
        space: qt.space,
        local_cells,
        cell_bvh,
    };
    let mut face_geom = Vec::new();
    let mut x_line_faces: BTreeMap<LineKey, Vec<usize>> = BTreeMap::new();
    let mut y_line_faces: BTreeMap<LineKey, Vec<usize>> = BTreeMap::new();
    if record_sections {
        emit_internal_faces(
            &kept,
            &qt.space,
            &mut mesh,
            Some((&mut face_geom, &mut x_line_faces, &mut y_line_faces)),
        );
        emit_inter_subrect_faces_axis(
            &kept,
            &qt.space,
            Axis::X,
            &mut mesh,
            Some((&mut face_geom, &mut x_line_faces)),
        );
        emit_inter_subrect_faces_axis(
            &kept,
            &qt.space,
            Axis::Y,
            &mut mesh,
            Some((&mut face_geom, &mut y_line_faces)),
        );
        let line_sort_cost: usize = x_line_faces
            .values()
            .chain(y_line_faces.values())
            .fold(0usize, |acc, v| acc.saturating_add(sort_step_cost(v.len())));
        charge_clip_work(work_left, line_sort_cost, features)?;
        for faces in x_line_faces.values_mut() {
            faces.sort_unstable_by(|&fa, &fb| face_geom[fa].lo.cmp(&face_geom[fb].lo));
        }
        for faces in y_line_faces.values_mut() {
            faces.sort_unstable_by(|&fa, &fb| face_geom[fa].lo.cmp(&face_geom[fb].lo));
        }
    } else {
        emit_internal_faces(&kept, &qt.space, &mut mesh, None);
        emit_inter_subrect_faces_axis(&kept, &qt.space, Axis::X, &mut mesh, None);
        emit_inter_subrect_faces_axis(&kept, &qt.space, Axis::Y, &mut mesh, None);
    }
    Ok(ClippedMesh {
        mesh,
        face_geom,
        x_line_faces,
        y_line_faces,
    })
}
