// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Leaf-local canonical `∂U` / `∂B_k` / `∂F_k` Cartesian clipping, single-pin
//! critical-chord splitting, local sliver aspect subdivision, checked world
//! `f64` cell emission, and unified internal + inter-leaf FVM face generation.

use std::collections::BTreeMap;

use super::coords::{CoordSpace, ExactCoord, LineKey, LocalCell, LocalCellBvh};
use super::quadtree::{BuiltQuadtree, LeafBox, MOST_QUADTREE_NODES, PieceFeatures};
use super::strip_bvh::sort_step_cost;
use super::{Axis, Mesh, MeshError, MeshMemoryError};
use crate::Raised;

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

/// Python's `math.ceil` semantics for subdivision counts.
pub(crate) fn ceil_count(value: f64) -> Result<f64, Raised> {
    if value.is_nan() {
        Err(Raised::Value(
            "cannot convert float NaN to integer".to_string(),
        ))
    } else if value.is_infinite() {
        Err(Raised::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ))
    } else {
        Ok(value.ceil())
    }
}

/// Number of aspect-ratio subdivisions along `long` given `short` and `aspect`.
pub(crate) fn divisions(long: f64, short: f64, aspect: f64) -> Result<f64, Raised> {
    if long > aspect * short {
        ceil_count(long / (aspect * short))
    } else {
        Ok(1.0)
    }
}

fn subrect_divisions(
    w: f64,
    h: f64,
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
) -> Result<(f64, f64), Raised> {
    let eff_h = if use_sliver_floor { h.max(h_fine) } else { h };
    let eff_w = if use_sliver_floor { w.max(h_fine) } else { w };
    Ok((divisions(w, eff_h, aspect)?, divisions(h, eff_w, aspect)?))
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

fn collect_pin_chords_f64_budgeted(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    xs: &mut Vec<f64>,
    ys: &mut Vec<f64>,
    work_left: &mut usize,
) -> bool {
    let mut hit = Vec::new();
    if !features
        .pin_bvh
        .collect_in_closed_f64_budgeted(&q, true, space, &mut hit, work_left)
    {
        return false;
    }
    if hit.len() != 1 {
        return true;
    }
    let (dx2, dy2) = features.pins[hit[0]];
    let (xl, xr) = closest_pin_chords(&features.x_crit_int, i128::MIN / 2, i128::MAX / 2, dx2);
    for c in xl.into_iter().chain(xr) {
        let cf = space.local_int_to_centered_f64(c, true);
        if q[0] < cf && cf < q[2] {
            xs.push(cf);
        }
    }
    let (yd, yu) = closest_pin_chords(&features.y_crit_int, i128::MIN / 2, i128::MAX / 2, dy2);
    for c in yd.into_iter().chain(yu) {
        let cf = space.local_int_to_centered_f64(c, false);
        if q[1] < cf && cf < q[3] {
            ys.push(cf);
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

fn build_f64_grid_strips(
    xs: &[f64],
    ys: &[f64],
    space: &CoordSpace,
    strip_bvh: &super::strip_bvh::StripBvh,
    strips: &[usize],
) -> (usize, Vec<GridStrip>) {
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let mut boxes = Vec::with_capacity(strips.len());
    for &si in strips {
        let b = strip_bvh.strip(si).to_centered_f64(space);
        let ix0 = xs.partition_point(|&x| x <= b[0]).saturating_sub(1);
        let ix1 = xs.partition_point(|&x| x < b[2]).min(nx);
        if ix0 >= ix1 {
            continue;
        }
        let iy0 = ys.partition_point(|&y| y <= b[1]).saturating_sub(1);
        let iy1 = ys.partition_point(|&y| y < b[3]).min(ny);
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

fn emit_occupied_subrects_f64(xs: &[f64], ys: &[f64], occ: OccupiedSlices) -> Vec<[f64; 4]> {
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
        out.sort_unstable_by(|a, b| a[1].total_cmp(&b[1]).then_with(|| a[0].total_cmp(&b[0])));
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

fn clip_leaf_exact_subrects(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<Vec<[i128; 4]>, ClipLimit> {
    let (xs, ys) = collect_leaf_grid_lines_exact(q, sh, features, include_pin_chords, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return Ok(vec![q]);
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
            charge_subrect_work(work_left, sort_step_cost(strips.len()))?;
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
            charge_subrect_work(work_left, sort_step_cost(strips.len()))?;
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
            charge_subrect_work(
                work_left,
                sort_step_cost(h_strips.len()).saturating_add(sort_step_cost(v_strips.len())),
            )?;
            let h = build_exact_grid_strips(&xs, &ys, sh, &features.h_bvh, &h_strips);
            let v = build_exact_grid_strips(&xs, &ys, sh, &features.v_bvh, &v_strips);
            build_occupied_slices_symmetric(nx, ny, h, v, max_subrects, work_left)?
        }
    };
    Ok(emit_occupied_subrects_exact(&xs, &ys, occ))
}

fn clip_leaf_f64_subrects(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
    work_left: &mut usize,
) -> Result<Vec<[f64; 4]>, ClipLimit> {
    let (xs, ys) = collect_leaf_grid_lines_f64(q, space, features, include_pin_chords, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return Ok(vec![q]);
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let occ = match features.v_bvh.len().cmp(&features.h_bvh.len()) {
        std::cmp::Ordering::Less => {
            let mut strips = Vec::new();
            if !features.v_bvh.collect_overlapping_centered_f64_budgeted(
                &q,
                space,
                &mut strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            charge_subrect_work(work_left, sort_step_cost(strips.len()))?;
            let (_, grid_strips) = build_f64_grid_strips(&xs, &ys, space, &features.v_bvh, &strips);
            build_occupied_slices(nx, ny, &grid_strips, max_subrects, work_left)?
        }
        std::cmp::Ordering::Greater => {
            let mut strips = Vec::new();
            if !features.h_bvh.collect_overlapping_centered_f64_budgeted(
                &q,
                space,
                &mut strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            charge_subrect_work(work_left, sort_step_cost(strips.len()))?;
            let (_, grid_strips) = build_f64_grid_strips(&xs, &ys, space, &features.h_bvh, &strips);
            build_occupied_slices(nx, ny, &grid_strips, max_subrects, work_left)?
        }
        std::cmp::Ordering::Equal => {
            let mut h_strips = Vec::new();
            let mut v_strips = Vec::new();
            if !features.h_bvh.collect_overlapping_centered_f64_budgeted(
                &q,
                space,
                &mut h_strips,
                work_left,
            ) || !features.v_bvh.collect_overlapping_centered_f64_budgeted(
                &q,
                space,
                &mut v_strips,
                work_left,
            ) {
                return Err(ClipLimit::Work);
            }
            charge_subrect_work(
                work_left,
                sort_step_cost(h_strips.len()).saturating_add(sort_step_cost(v_strips.len())),
            )?;
            let h = build_f64_grid_strips(&xs, &ys, space, &features.h_bvh, &h_strips);
            let v = build_f64_grid_strips(&xs, &ys, space, &features.v_bvh, &v_strips);
            build_occupied_slices_symmetric(nx, ny, h, v, max_subrects, work_left)?
        }
    };
    Ok(emit_occupied_subrects_f64(&xs, &ys, occ))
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
/// bounding box for the no-size-refinement path (`h_fine < 0.0` or `±inf`),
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
            most,
            counted: counted as f64,
            leaves: 0,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }),
        ClipLimit::Work => isolation_budget_err(features),
    };
    match space.scale_shift {
        Some(sh) => {
            let q = [0, 0, space.width << sh, space.height << sh];
            let subs = clip_leaf_exact_subrects(q, sh, features, false, Some(cap), work_left)
                .map_err(map_err)?;
            Ok(subs.into_iter().map(LeafBox::Exact).collect())
        }
        None => {
            let q = [
                space.local_int_to_centered_f64(0, true),
                space.local_int_to_centered_f64(0, false),
                space.local_int_to_centered_f64(space.width, true),
                space.local_int_to_centered_f64(space.height, false),
            ];
            let subs = clip_leaf_f64_subrects(q, space, features, false, Some(cap), work_left)
                .map_err(map_err)?;
            Ok(subs.into_iter().map(LeafBox::Float).collect())
        }
    }
}

fn symmetric_f64_edge(lo: f64, hi: f64, idx: u32, count: u32) -> f64 {
    if idx == 0 {
        lo
    } else if idx == count {
        hi
    } else {
        ((count - idx) as f64 * lo + idx as f64 * hi) / (count as f64)
    }
}

fn isolation_budget_err(features: &PieceFeatures) -> MeshError {
    MeshError::Memory(MeshMemoryError::QuadtreeNodes {
        nodes: MOST_QUADTREE_NODES + 1,
        bound: features.bound,
        shapes: features.shapes_count,
        cuts: features.cuts_count,
    })
}

fn charge_clip_work(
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

fn collect_leaf_grid_lines_f64(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    include_pin_chords: bool,
    work_left: &mut usize,
) -> Result<(Vec<f64>, Vec<f64>), ClipLimit> {
    let mut xs = vec![q[0], q[2]];
    let mut ys = vec![q[1], q[3]];
    if !features
        .v_clip_edges
        .collect_vertical_in_f64_budgeted(&q, space, &mut xs, work_left)
        || !features
            .h_clip_edges
            .collect_horizontal_in_f64_budgeted(&q, space, &mut ys, work_left)
    {
        return Err(ClipLimit::Work);
    }
    if include_pin_chords
        && !collect_pin_chords_f64_budgeted(q, space, features, &mut xs, &mut ys, work_left)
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
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| a.to_bits() == b.to_bits());
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| a.to_bits() == b.to_bits());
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

fn collect_leaf_grid_lines_f64_budgeted(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<(Vec<f64>, Vec<f64>), MeshError> {
    collect_leaf_grid_lines_f64(q, space, features, true, work_left)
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
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
) -> Result<bool, MeshError> {
    let [x0, y0, x1, y1] = sub;
    if !face.overlaps_scaled(x0, y0, x1, y1, sh) {
        return Ok(false);
    }
    let w = python_format::true_divide_wide(x1 - x0, 1i128 << sh);
    let h = python_format::true_divide_wide(y1 - y0, 1i128 << sh);
    let (pf, qf) = subrect_divisions(w, h, h_fine, aspect, use_sliver_floor)?;
    let p = (pf as u64).min(u32::MAX as u64) as u32;
    let qn = (qf as u64).min(u32::MAX as u64) as u32;
    if p > 2 || qn > 2 {
        return Ok(true);
    }
    for s in 0..p {
        for t in 0..qn {
            let cell = LocalCell::Exact {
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

#[allow(clippy::too_many_arguments)]
fn f64_subrect_has_unshorted(
    sub: [f64; 4],
    space: &CoordSpace,
    face: super::strip_bvh::LocalIRect,
    world_face: &geometry::Rect,
    world_px2: i128,
    world_py2: i128,
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
) -> Result<bool, MeshError> {
    let [x0, y0, x1, y1] = sub;
    if !face.overlaps_centered_f64(&sub, space) {
        return Ok(false);
    }
    let (pf, qf) = subrect_divisions(x1 - x0, y1 - y0, h_fine, aspect, use_sliver_floor)?;
    let p = (pf as u64).min(u32::MAX as u64) as u32;
    let qn = (qf as u64).min(u32::MAX as u64) as u32;
    if p > 2 || qn > 2 {
        return Ok(true);
    }
    for s in 0..p {
        let cx0 = symmetric_f64_edge(x0, x1, s, p);
        let cx1 = symmetric_f64_edge(x0, x1, s + 1, p);
        for t in 0..qn {
            let cy0 = symmetric_f64_edge(y0, y1, t, qn);
            let cy1 = symmetric_f64_edge(y0, y1, t + 1, qn);
            let cell = LocalCell::Float([cx0, cy0, cx1, cy1]);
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

fn select_probe_strips_f64<'a>(
    fq: &[f64; 4],
    space: &CoordSpace,
    features: &'a PieceFeatures,
    work_left: &mut usize,
) -> Result<(&'a super::strip_bvh::StripBvh, Vec<usize>), MeshError> {
    match features.v_bvh.len().cmp(&features.h_bvh.len()) {
        std::cmp::Ordering::Less => {
            let mut strips = Vec::new();
            if !features.v_bvh.collect_overlapping_centered_f64_budgeted(
                fq,
                space,
                &mut strips,
                work_left,
            ) {
                return Err(isolation_budget_err(features));
            }
            Ok((&features.v_bvh, strips))
        }
        std::cmp::Ordering::Greater => {
            let mut strips = Vec::new();
            if !features.h_bvh.collect_overlapping_centered_f64_budgeted(
                fq,
                space,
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
            if !features.h_bvh.collect_overlapping_centered_f64_budgeted(
                fq,
                space,
                &mut h_strips,
                work_left,
            ) || !features.v_bvh.collect_overlapping_centered_f64_budgeted(
                fq,
                space,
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

#[allow(clippy::too_many_arguments)]
fn exact_leaf_has_unshorted_for_face(
    q: [i128; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    face: super::strip_bvh::LocalIRect,
    world_face: &geometry::Rect,
    world_px2: i128,
    world_py2: i128,
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let sh = space.scale_shift.expect("exact scale");
    let (xs, ys) = collect_leaf_grid_lines_exact_budgeted(q, sh, features, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return exact_subrect_has_unshorted(
            q,
            sh,
            space,
            face,
            world_face,
            world_px2,
            world_py2,
            h_fine,
            aspect,
            use_sliver_floor,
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
    let f_ix0 = xs.partition_point(|&x| x <= fx0).saturating_sub(1);
    let f_ix1 = xs.partition_point(|&x| x < fx1).min(nx);
    let f_iy0 = ys.partition_point(|&y| y <= fy0).saturating_sub(1);
    let f_iy1 = ys.partition_point(|&y| y < fy1).min(ny);
    if f_ix0 >= f_ix1 || f_iy0 >= f_iy1 {
        return Ok(false);
    }
    let (strip_bvh, strips) =
        select_probe_strips_exact(fx0, fy0, fx1, fy1, sh, features, work_left)?;
    // Charge all overlapping strip probes up front so accept/refuse budgets
    // remain invariant to strip order and witness position under D_4.
    charge_clip_work(work_left, strips.len(), features)?;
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
                    world_face,
                    world_px2,
                    world_py2,
                    h_fine,
                    aspect,
                    use_sliver_floor,
                )? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn f64_leaf_has_unshorted_for_face(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    face: super::strip_bvh::LocalIRect,
    world_face: &geometry::Rect,
    world_px2: i128,
    world_py2: i128,
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let (xs, ys) = collect_leaf_grid_lines_f64_budgeted(q, space, features, work_left)?;
    if xs.len() == 2 && ys.len() == 2 {
        return f64_subrect_has_unshorted(
            q,
            space,
            face,
            world_face,
            world_px2,
            world_py2,
            h_fine,
            aspect,
            use_sliver_floor,
        );
    }
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    let fb = face.to_centered_f64(space);
    let fq = [
        q[0].max(fb[0]),
        q[1].max(fb[1]),
        q[2].min(fb[2]),
        q[3].min(fb[3]),
    ];
    if fq[0] >= fq[2] || fq[1] >= fq[3] {
        return Ok(false);
    }
    let f_ix0 = xs.partition_point(|&x| x <= fq[0]).saturating_sub(1);
    let f_ix1 = xs.partition_point(|&x| x < fq[2]).min(nx);
    let f_iy0 = ys.partition_point(|&y| y <= fq[1]).saturating_sub(1);
    let f_iy1 = ys.partition_point(|&y| y < fq[3]).min(ny);
    if f_ix0 >= f_ix1 || f_iy0 >= f_iy1 {
        return Ok(false);
    }
    let (strip_bvh, strips) = select_probe_strips_f64(&fq, space, features, work_left)?;
    charge_clip_work(work_left, strips.len(), features)?;
    for &si in &strips {
        let sb = strip_bvh.strip(si).to_centered_f64(space);
        let ix0 = xs
            .partition_point(|&x| x <= sb[0])
            .saturating_sub(1)
            .max(f_ix0);
        let ix1 = xs.partition_point(|&x| x < sb[2]).min(f_ix1);
        let iy0 = ys
            .partition_point(|&y| y <= sb[1])
            .saturating_sub(1)
            .max(f_iy0);
        let iy1 = ys.partition_point(|&y| y < sb[3]).min(f_iy1);
        if ix0 >= ix1 || iy0 >= iy1 {
            continue;
        }
        for &ix in &[ix0, ix1 - 1] {
            for &iy in &[iy0, iy1 - 1] {
                if f64_subrect_has_unshorted(
                    [xs[ix], ys[iy], xs[ix + 1], ys[iy + 1]],
                    space,
                    face,
                    world_face,
                    world_px2,
                    world_py2,
                    h_fine,
                    aspect,
                    use_sliver_floor,
                )? {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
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
    leaf: LeafBox,
    space: &CoordSpace,
    features: &PieceFeatures,
    face: super::strip_bvh::LocalIRect,
    pin: (i128, i128),
    h_fine: f64,
    aspect: f64,
    use_sliver_floor: bool,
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
    match leaf {
        LeafBox::Exact(q) => exact_leaf_has_unshorted_for_face(
            q,
            space,
            features,
            face,
            &world_face,
            world_px2,
            world_py2,
            h_fine,
            aspect,
            use_sliver_floor,
            work_left,
        ),
        LeafBox::Float(q) => f64_leaf_has_unshorted_for_face(
            q,
            space,
            features,
            face,
            &world_face,
            world_px2,
            world_py2,
            h_fine,
            aspect,
            use_sliver_floor,
            work_left,
        ),
    }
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
        match self.box_geom {
            LeafBox::Exact([x0, _, x1, _]) => {
                let sh = space.scale_shift.expect("exact scale");
                LineKey::Exact(ExactCoord::from_sub_edge(x0, x1 - x0, s, self.p, sh))
            }
            LeafBox::Float([x0, _, x1, _]) => {
                LineKey::from_f64(symmetric_f64_edge(x0, x1, s, self.p))
            }
        }
    }

    fn y_key(&self, t: u32, space: &CoordSpace) -> LineKey {
        match self.box_geom {
            LeafBox::Exact([_, y0, _, y1]) => {
                let sh = space.scale_shift.expect("exact scale");
                LineKey::Exact(ExactCoord::from_sub_edge(y0, y1 - y0, t, self.q, sh))
            }
            LeafBox::Float([_, y0, _, y1]) => {
                LineKey::from_f64(symmetric_f64_edge(y0, y1, t, self.q))
            }
        }
    }
}

fn collect_kept_subrects(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    work_left: &mut usize,
) -> Result<(Vec<KeptSubRect>, usize), MeshError> {
    let mut kept = Vec::with_capacity(qt.leaves.len());
    let mut counted = 0.0f64;
    let mut first_cell = 0usize;
    let sh = qt.space.scale_shift;
    let map_clip_err = |err: ClipLimit, cur: f64| match err {
        ClipLimit::Cells(extra) => MeshError::Memory(MeshMemoryError::Cells {
            most,
            counted: cur + extra as f64,
            leaves: qt.leaves.len(),
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }),
        ClipLimit::Work => isolation_budget_err(features),
    };
    for &leaf in &qt.leaves {
        match leaf {
            LeafBox::Exact(q) => {
                let shift = sh.expect("exact scale");
                let rem = most.saturating_sub(first_cell);
                let subs = clip_leaf_exact_subrects(q, shift, features, true, Some(rem), work_left)
                    .map_err(|err| map_clip_err(err, counted))?;
                for sub in subs {
                    let w = python_format::true_divide_wide(sub[2] - sub[0], 1i128 << shift);
                    let h = python_format::true_divide_wide(sub[3] - sub[1], 1i128 << shift);
                    let (pf, qf) =
                        subrect_divisions(w, h, qt.h_fine, qt.aspect, qt.use_sliver_floor)
                            .map_err(MeshError::Raised)?;
                    counted += pf * qf;
                    if counted > most as f64 {
                        return Err(MeshError::Memory(MeshMemoryError::Cells {
                            most,
                            counted,
                            leaves: qt.leaves.len(),
                            bound: features.bound,
                            shapes: features.shapes_count,
                            cuts: features.cuts_count,
                        }));
                    }
                    let (p, qn) = (pf as u32, qf as u32);
                    let cell_w =
                        python_format::true_divide_wide(sub[2] - sub[0], i128::from(p) << shift);
                    let cell_h =
                        python_format::true_divide_wide(sub[3] - sub[1], i128::from(qn) << shift);
                    kept.push(KeptSubRect {
                        box_geom: LeafBox::Exact(sub),
                        p,
                        q: qn,
                        first_cell,
                        cell_w,
                        cell_h,
                    });
                    first_cell += (p as usize) * (qn as usize);
                }
            }
            LeafBox::Float(q) => {
                let rem = most.saturating_sub(first_cell);
                let subs =
                    clip_leaf_f64_subrects(q, &qt.space, features, true, Some(rem), work_left)
                        .map_err(|err| map_clip_err(err, counted))?;
                for sub in subs {
                    let (w, h) = (sub[2] - sub[0], sub[3] - sub[1]);
                    let (pf, qf) =
                        subrect_divisions(w, h, qt.h_fine, qt.aspect, qt.use_sliver_floor)
                            .map_err(MeshError::Raised)?;
                    counted += pf * qf;
                    if counted > most as f64 {
                        return Err(MeshError::Memory(MeshMemoryError::Cells {
                            most,
                            counted,
                            leaves: qt.leaves.len(),
                            bound: features.bound,
                            shapes: features.shapes_count,
                            cuts: features.cuts_count,
                        }));
                    }
                    let (p, qn) = (pf as u32, qf as u32);
                    kept.push(KeptSubRect {
                        box_geom: LeafBox::Float(sub),
                        p,
                        q: qn,
                        first_cell,
                        cell_w: w / (p as f64),
                        cell_h: h / (qn as f64),
                    });
                    first_cell += (p as usize) * (qn as usize);
                }
            }
        }
    }
    Ok((kept, first_cell))
}

fn emit_cells(
    kept: &[KeptSubRect],
    total_cells: usize,
    space: &CoordSpace,
) -> Result<(Vec<[f64; 4]>, Vec<LocalCell>), Raised> {
    let mut world_cells = Vec::with_capacity(total_cells);
    let mut local_cells = Vec::with_capacity(total_cells);
    for sr in kept {
        match sr.box_geom {
            LeafBox::Exact([x0, y0, x1, y1]) => {
                let (span_x, span_y) = (x1 - x0, y1 - y0);
                for s in 0..sr.p {
                    for t in 0..sr.q {
                        let lc = LocalCell::Exact {
                            base_x: x0,
                            span_x,
                            s,
                            p: sr.p,
                            base_y: y0,
                            span_y,
                            t,
                            q: sr.q,
                        };
                        world_cells.push(lc.to_world_f64_checked(space)?);
                        local_cells.push(lc);
                    }
                }
            }
            LeafBox::Float([x0, y0, x1, y1]) => {
                for s in 0..sr.p {
                    let cx0 = symmetric_f64_edge(x0, x1, s, sr.p);
                    let cx1 = symmetric_f64_edge(x0, x1, s + 1, sr.p);
                    for t in 0..sr.q {
                        let cy0 = symmetric_f64_edge(y0, y1, t, sr.q);
                        let cy1 = symmetric_f64_edge(y0, y1, t + 1, sr.q);
                        let lc = LocalCell::Float([cx0, cy0, cx1, cy1]);
                        world_cells.push(lc.to_world_f64_checked(space)?);
                        local_cells.push(lc);
                    }
                }
            }
        }
    }
    Ok((world_cells, local_cells))
}

fn emit_internal_faces(
    kept: &[KeptSubRect],
    space: &CoordSpace,
    mesh: &mut Mesh,
    face_geom: &mut Vec<FaceGeom>,
    x_line_faces: &mut BTreeMap<LineKey, Vec<usize>>,
    y_line_faces: &mut BTreeMap<LineKey, Vec<usize>>,
) {
    for sr in kept {
        if sr.p > 1 {
            let factor = sr.cell_h / sr.cell_w;
            for s in 0..sr.p - 1 {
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
            }
        }
        if sr.q > 1 {
            let factor = sr.cell_w / sr.cell_h;
            for t in 0..sr.q - 1 {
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

#[allow(clippy::too_many_arguments)]
fn emit_inter_subrect_faces_axis(
    kept: &[KeptSubRect],
    space: &CoordSpace,
    axis: Axis,
    mesh: &mut Mesh,
    face_geom: &mut Vec<FaceGeom>,
    line_faces: &mut BTreeMap<LineKey, Vec<usize>>,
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
        let bucket = line_faces.entry(at).or_default();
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
                    face_geom.push(FaceGeom {
                        axis,
                        at,
                        lo: ov_lo,
                        hi: ov_hi,
                    });
                    bucket.push(f);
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

/// Clips all quadtree leaves against canonical `∂U`, `∂B_k`, `∂F_k`, and
/// single-pin critical chords, applies local aspect subdivision, checks world
/// `f64` cell edge monotonicity, and builds all internal and inter-leaf FVM
/// faces plus the `LocalCellBvh`.
pub(crate) fn clip_and_build_mesh(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
) -> Result<ClippedMesh, MeshError> {
    let mut work_left = MOST_QUADTREE_NODES;
    clip_and_build_mesh_with_work(qt, features, most, &mut work_left)
}

pub(crate) fn clip_and_build_mesh_with_work(
    qt: &BuiltQuadtree,
    features: &PieceFeatures,
    most: usize,
    work_left: &mut usize,
) -> Result<ClippedMesh, MeshError> {
    let (kept, total_cells) = collect_kept_subrects(qt, features, most, work_left)?;
    let (world_cells, local_cells) =
        emit_cells(&kept, total_cells, &qt.space).map_err(MeshError::Raised)?;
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
    emit_internal_faces(
        &kept,
        &qt.space,
        &mut mesh,
        &mut face_geom,
        &mut x_line_faces,
        &mut y_line_faces,
    );
    emit_inter_subrect_faces_axis(
        &kept,
        &qt.space,
        Axis::X,
        &mut mesh,
        &mut face_geom,
        &mut x_line_faces,
    );
    emit_inter_subrect_faces_axis(
        &kept,
        &qt.space,
        Axis::Y,
        &mut mesh,
        &mut face_geom,
        &mut y_line_faces,
    );
    for faces in x_line_faces.values_mut() {
        faces.sort_unstable_by(|&fa, &fb| face_geom[fa].lo.cmp(&face_geom[fb].lo));
    }
    for faces in y_line_faces.values_mut() {
        faces.sort_unstable_by(|&fa, &fb| face_geom[fa].lo.cmp(&face_geom[fb].lo));
    }
    Ok(ClippedMesh {
        mesh,
        face_geom,
        x_line_faces,
        y_line_faces,
    })
}
