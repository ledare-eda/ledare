// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Leaf-local canonical `∂U` / `∂B_k` / `∂F_k` Cartesian clipping, single-pin
//! critical-chord splitting, local sliver aspect subdivision, checked world
//! `f64` cell emission, and unified internal + inter-leaf FVM face generation.

use std::collections::BTreeMap;

use super::coords::{CoordSpace, ExactCoord, LineKey, LocalCell, LocalCellBvh};
use super::quadtree::{BuiltQuadtree, LeafBox, PieceFeatures};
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

fn collect_pin_chords_exact(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    xs: &mut Vec<i128>,
    ys: &mut Vec<i128>,
) {
    let mut hit = Vec::new();
    features
        .pin_bvh
        .collect_in_closed_scaled(q[0], q[1], q[2], q[3], sh - 1, &mut hit);
    if hit.len() != 1 {
        return;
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
}

fn collect_pin_chords_f64(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    xs: &mut Vec<f64>,
    ys: &mut Vec<f64>,
) {
    let mut hit = Vec::new();
    features
        .pin_bvh
        .collect_in_closed_f64(&q, true, space, &mut hit);
    if hit.len() != 1 {
        return;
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
}

fn merge_index_runs(runs: &mut Vec<(usize, usize)>) {
    if runs.len() <= 1 {
        return;
    }
    runs.sort_unstable();
    let mut write = 0usize;
    for i in 0..runs.len() {
        let (lo, hi) = runs[i];
        if write > 0 && runs[write - 1].1 >= lo {
            runs[write - 1].1 = runs[write - 1].1.max(hi);
        } else {
            runs[write] = (lo, hi);
            write += 1;
        }
    }
    runs.truncate(write);
}

fn occupied_subrects_from_strips_exact(
    xs: &[i128],
    ys: &[i128],
    sh: u32,
    strips: &[usize],
    features: &PieceFeatures,
    max_subrects: Option<usize>,
) -> Result<Vec<[i128; 4]>, usize> {
    let nx = xs.len() - 1;
    let ny = ys.len() - 1;
    let mut row_runs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ny];
    for &si in strips {
        let s = features.h_bvh.strip(si);
        let sx0 = s.x0 << sh;
        let sx1 = s.x1 << sh;
        let sy0 = s.y0 << sh;
        let sy1 = s.y1 << sh;
        let ix0 = xs.partition_point(|&x| x <= sx0).saturating_sub(1);
        let ix1 = xs.partition_point(|&x| x < sx1).min(nx);
        if ix0 >= ix1 {
            continue;
        }
        let iy0 = ys.partition_point(|&y| y <= sy0).saturating_sub(1);
        let iy1 = ys.partition_point(|&y| y < sy1).min(ny);
        for row in row_runs.iter_mut().take(iy1).skip(iy0) {
            row.push((ix0, ix1));
        }
    }
    let mut total = 0usize;
    for row in &mut row_runs {
        merge_index_runs(row);
        for &(a, b) in row.iter() {
            total = total.saturating_add(b - a);
            if let Some(cap) = max_subrects
                && total > cap
            {
                return Err(total);
            }
        }
    }
    let mut out = Vec::with_capacity(total);
    for (iy, row) in row_runs.into_iter().enumerate() {
        let (y0, y1) = (ys[iy], ys[iy + 1]);
        for (a, b) in row {
            for ix in a..b {
                out.push([xs[ix], y0, xs[ix + 1], y1]);
            }
        }
    }
    Ok(out)
}

fn occupied_subrects_from_strips_f64(
    xs: &[f64],
    ys: &[f64],
    space: &CoordSpace,
    strips: &[usize],
    features: &PieceFeatures,
    max_subrects: Option<usize>,
) -> Result<Vec<[f64; 4]>, usize> {
    let nx = xs.len() - 1;
    let ny = ys.len() - 1;
    let mut row_runs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ny];
    for &si in strips {
        let b = features.h_bvh.strip(si).to_centered_f64(space);
        let ix0 = xs.partition_point(|&x| x <= b[0]).saturating_sub(1);
        let ix1 = xs.partition_point(|&x| x < b[2]).min(nx);
        if ix0 >= ix1 {
            continue;
        }
        let iy0 = ys.partition_point(|&y| y <= b[1]).saturating_sub(1);
        let iy1 = ys.partition_point(|&y| y < b[3]).min(ny);
        for row in row_runs.iter_mut().take(iy1).skip(iy0) {
            row.push((ix0, ix1));
        }
    }
    let mut total = 0usize;
    for row in &mut row_runs {
        merge_index_runs(row);
        for &(a, b) in row.iter() {
            total = total.saturating_add(b - a);
            if let Some(cap) = max_subrects
                && total > cap
            {
                return Err(total);
            }
        }
    }
    let mut out = Vec::with_capacity(total);
    for (iy, row) in row_runs.into_iter().enumerate() {
        let (y0, y1) = (ys[iy], ys[iy + 1]);
        for (a, b) in row {
            for ix in a..b {
                out.push([xs[ix], y0, xs[ix + 1], y1]);
            }
        }
    }
    Ok(out)
}

fn clip_leaf_exact_subrects(
    q: [i128; 4],
    sh: u32,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
) -> Result<Vec<[i128; 4]>, usize> {
    let [qx0, qy0, qx1, qy1] = q;
    let mut xs = vec![qx0, qx1];
    let mut ys = vec![qy0, qy1];
    features
        .v_bedges
        .collect_vertical_in_scaled(qx0, qy0, qx1, qy1, sh, &mut xs);
    features
        .h_bedges
        .collect_horizontal_in_scaled(qx0, qy0, qx1, qy1, sh, &mut ys);
    let mut rect_hits = Vec::new();
    features
        .cut_bvh
        .collect_overlapping_scaled(qx0, qy0, qx1, qy1, sh, &mut rect_hits);
    for &idx in &rect_hits {
        let r = features.cut_bvh.rect(idx);
        for v in [r.x0 << sh, r.x1 << sh] {
            if qx0 < v && v < qx1 {
                xs.push(v);
            }
        }
        for v in [r.y0 << sh, r.y1 << sh] {
            if qy0 < v && v < qy1 {
                ys.push(v);
            }
        }
    }
    rect_hits.clear();
    features
        .face_bvh
        .collect_overlapping_scaled(qx0, qy0, qx1, qy1, sh, &mut rect_hits);
    for &idx in &rect_hits {
        let r = features.face_bvh.rect(idx);
        for v in [r.x0 << sh, r.x1 << sh] {
            if qx0 < v && v < qx1 {
                xs.push(v);
            }
        }
        for v in [r.y0 << sh, r.y1 << sh] {
            if qy0 < v && v < qy1 {
                ys.push(v);
            }
        }
    }
    if include_pin_chords {
        collect_pin_chords_exact(q, sh, features, &mut xs, &mut ys);
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() == 2 && ys.len() == 2 {
        return Ok(vec![q]);
    }
    let mut strips = Vec::new();
    features
        .h_bvh
        .collect_overlapping_scaled(qx0, qy0, qx1, qy1, sh, &mut strips);
    occupied_subrects_from_strips_exact(&xs, &ys, sh, &strips, features, max_subrects)
}

fn clip_leaf_f64_subrects(
    q: [f64; 4],
    space: &CoordSpace,
    features: &PieceFeatures,
    include_pin_chords: bool,
    max_subrects: Option<usize>,
) -> Result<Vec<[f64; 4]>, usize> {
    let mut xs = vec![q[0], q[2]];
    let mut ys = vec![q[1], q[3]];
    features
        .v_bedges
        .collect_vertical_in_f64(&q, space, &mut xs);
    features
        .h_bedges
        .collect_horizontal_in_f64(&q, space, &mut ys);
    let mut rect_hits = Vec::new();
    features
        .cut_bvh
        .collect_overlapping_f64(&q, space, &mut rect_hits);
    for &idx in &rect_hits {
        let b = features.cut_bvh.rect(idx).to_centered_f64(space);
        for v in [b[0], b[2]] {
            if q[0] < v && v < q[2] {
                xs.push(v);
            }
        }
        for v in [b[1], b[3]] {
            if q[1] < v && v < q[3] {
                ys.push(v);
            }
        }
    }
    rect_hits.clear();
    features
        .face_bvh
        .collect_overlapping_f64(&q, space, &mut rect_hits);
    for &idx in &rect_hits {
        let b = features.face_bvh.rect(idx).to_centered_f64(space);
        for v in [b[0], b[2]] {
            if q[0] < v && v < q[2] {
                xs.push(v);
            }
        }
        for v in [b[1], b[3]] {
            if q[1] < v && v < q[3] {
                ys.push(v);
            }
        }
    }
    if include_pin_chords {
        collect_pin_chords_f64(q, space, features, &mut xs, &mut ys);
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| a.to_bits() == b.to_bits());
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| a.to_bits() == b.to_bits());
    if xs.len() == 2 && ys.len() == 2 {
        return Ok(vec![q]);
    }
    let mut strips = Vec::new();
    features
        .h_bvh
        .collect_overlapping_centered_f64(&q, space, &mut strips);
    occupied_subrects_from_strips_f64(&xs, &ys, space, &strips, features, max_subrects)
}

/// Initial canonical `∂U`/`∂B_k`/`∂F_k` decomposition of the whole piece
/// bounding box for the no-size-refinement path (`h_fine < 0.0` or `±inf`).
pub(crate) fn initial_no_size_subrects(
    space: &CoordSpace,
    features: &PieceFeatures,
    max_nodes: usize,
) -> Result<Vec<LeafBox>, MeshError> {
    match space.scale_shift {
        Some(sh) => {
            let q = [0, 0, space.width << sh, space.height << sh];
            let subs = clip_leaf_exact_subrects(q, sh, features, false, Some(max_nodes)).map_err(
                |nodes| {
                    MeshError::Memory(MeshMemoryError::QuadtreeNodes {
                        nodes,
                        bound: features.bound,
                        shapes: features.shapes_count,
                        cuts: features.cuts_count,
                    })
                },
            )?;
            Ok(subs.into_iter().map(LeafBox::Exact).collect())
        }
        None => {
            let q = [
                space.local_int_to_centered_f64(0, true),
                space.local_int_to_centered_f64(0, false),
                space.local_int_to_centered_f64(space.width, true),
                space.local_int_to_centered_f64(space.height, false),
            ];
            let subs = clip_leaf_f64_subrects(q, space, features, false, Some(max_nodes)).map_err(
                |nodes| {
                    MeshError::Memory(MeshMemoryError::QuadtreeNodes {
                        nodes,
                        bound: features.bound,
                        shapes: features.shapes_count,
                        cuts: features.cuts_count,
                    })
                },
            )?;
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

/// Checks whether clipping `leaf` (including `∂U`, `∂B_k`, `∂F_k`, pin chord
/// splits, and `aspect` subdivisions) produces at least one cell overlapping
/// `face` that does NOT contain `pin` in its closed box.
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
) -> Result<bool, Raised> {
    let world_face = geometry::Rect {
        x0: (i128::from(space.origin.0) + face.x0) as i64,
        y0: (i128::from(space.origin.1) + face.y0) as i64,
        x1: (i128::from(space.origin.0) + face.x1) as i64,
        y1: (i128::from(space.origin.1) + face.y1) as i64,
    };
    let world_px2 = pin.0 + 2 * i128::from(space.origin.0);
    let world_py2 = pin.1 + 2 * i128::from(space.origin.1);
    match leaf {
        LeafBox::Exact(q) => {
            let sh = space.scale_shift.expect("exact scale");
            for [x0, y0, x1, y1] in
                clip_leaf_exact_subrects(q, sh, features, true, None).unwrap_or_default()
            {
                if !face.overlaps_scaled(x0, y0, x1, y1, sh) {
                    continue;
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
                        if cell.overlaps_world_rect(&world_face, space)
                            && !cell.contains_exact_doubled(world_px2, world_py2, space)
                        {
                            return Ok(true);
                        }
                    }
                }
            }
            Ok(false)
        }
        LeafBox::Float(q) => {
            for [x0, y0, x1, y1] in
                clip_leaf_f64_subrects(q, space, features, true, None).unwrap_or_default()
            {
                if !face.overlaps_centered_f64(&[x0, y0, x1, y1], space) {
                    continue;
                }
                let (pf, qf) =
                    subrect_divisions(x1 - x0, y1 - y0, h_fine, aspect, use_sliver_floor)?;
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
                        if cell.overlaps_world_rect(&world_face, space)
                            && !cell.contains_exact_doubled(world_px2, world_py2, space)
                        {
                            return Ok(true);
                        }
                    }
                }
            }
            Ok(false)
        }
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
) -> Result<(Vec<KeptSubRect>, usize), MeshError> {
    let mut kept = Vec::with_capacity(qt.leaves.len());
    let mut counted = 0.0f64;
    let mut first_cell = 0usize;
    let sh = qt.space.scale_shift;
    for &leaf in &qt.leaves {
        match leaf {
            LeafBox::Exact(q) => {
                let shift = sh.expect("exact scale");
                let rem = most.saturating_sub(first_cell);
                let subs = clip_leaf_exact_subrects(q, shift, features, true, Some(rem)).map_err(
                    |extra| {
                        MeshError::Memory(MeshMemoryError::Cells {
                            most,
                            counted: counted + extra as f64,
                            leaves: qt.leaves.len(),
                            bound: features.bound,
                            shapes: features.shapes_count,
                            cuts: features.cuts_count,
                        })
                    },
                )?;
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
                let subs = clip_leaf_f64_subrects(q, &qt.space, features, true, Some(rem))
                    .map_err(|extra| {
                        MeshError::Memory(MeshMemoryError::Cells {
                            most,
                            counted: counted + extra as f64,
                            leaves: qt.leaves.len(),
                            bound: features.bound,
                            shapes: features.shapes_count,
                            cuts: features.cuts_count,
                        })
                    })?;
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
        let (mut li, mut ri) = (0usize, 0usize);
        let bucket = line_faces.entry(at).or_default();
        while li < left_runs.len() && ri < right_runs.len() {
            let lr = left_runs[li];
            let rr = right_runs[ri];
            if lr.hi <= rr.lo {
                li += 1;
                continue;
            }
            if rr.hi <= lr.lo {
                ri += 1;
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
            let (mut ca, mut cb) = (0u32, 0u32);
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
            } else if rr.hi < lr.hi {
                ri += 1;
            } else {
                li += 1;
                ri += 1;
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
    let (kept, total_cells) = collect_kept_subrects(qt, features, most)?;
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
