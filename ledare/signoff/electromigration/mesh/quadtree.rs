// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Piece-anchored, sparse, width-adaptive, 2:1-balanced quadtree refinement
//! (with exact scaled `i128` dyadic coordinates, centered `f64` fallback,
//! fixed physical halos, multi-pin bisection, synchronous-snapshot pin-`Face`
//! isolation, and orientation-symmetric no-size-refinement splitting).

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::Rect;

use super::clip::{initial_no_size_subrects, leaf_has_unshorted_cell_for_face};
use super::coords::{
    CoordSpace, Dyadic, ExactCoord, LineKey, MAX_EXACT_FRAC_BITS, MAX_EXACT_SCALED_MAG,
};
use super::strip_bvh::{
    BoundaryBvh, LocalIRect, LocalRectBvh, MOST_BOUNDARY_INDEX_ENTRIES, Point2dBvh, StripBvh,
    sort_step_cost,
};
use super::union_sweep::{BoundarySegment, PieceUnion};
use super::{MeshError, MeshMemoryError};
use crate::Raised;
use crate::exact::S384;

/// Local metal width factor: a node of side `H > h_fine` refines whenever
/// `w_local(Q) < W_FACTOR * H`.
pub(crate) const W_FACTOR: i128 = 4;

/// Coarse-to-fine quadtree size ratio exponent (`h_coarse = h_fine * 2^K`).
pub(crate) const QUADTREE_COARSE_LOG2: u8 = 3;

/// Hard pre-allocation cap on quadtree nodes visited/allocated for one piece.
pub const MOST_QUADTREE_NODES: usize = 1 << 25;

/// Optional test override shifting the piece-local quadtree root anchor for
/// isolated discretization phase-shift sweeps without altering geometry.
#[derive(Clone, Copy, Debug)]
pub struct RootAnchorOverride {
    pub shift_x: f64,
    pub shift_y: f64,
    pub pad_coarse: bool,
}

/// Piece-local geometry indexes and feature sets shared by quadtree
/// refinement, leaf clipping, and orthogonal cross-section extraction.
pub(crate) struct PieceFeatures {
    pub(crate) bound: Rect,
    pub(crate) h_bvh: StripBvh,
    pub(crate) v_bvh: StripBvh,
    pub(crate) v_clip_edges: BoundaryBvh,
    pub(crate) h_clip_edges: BoundaryBvh,
    pub(crate) cut_left_edges: BoundaryBvh,
    pub(crate) cut_right_edges: BoundaryBvh,
    pub(crate) cut_bottom_edges: BoundaryBvh,
    pub(crate) cut_top_edges: BoundaryBvh,
    pub(crate) v_face_edges: BoundaryBvh,
    pub(crate) h_face_edges: BoundaryBvh,
    pub(crate) raw_faces: Vec<LocalIRect>,
    pub(crate) concave_bvh: Point2dBvh,
    pub(crate) pin_bvh: Point2dBvh,
    pub(crate) pins: Vec<(i128, i128)>,
    pub(crate) x_crit_int: Vec<i128>,
    pub(crate) y_crit_int: Vec<i128>,
    pub(crate) shapes_count: usize,
    pub(crate) cuts_count: usize,
}

impl PieceFeatures {
    /// True iff any cut rectangle with `target_level < cur_level` overlaps the
    /// open halo box `(Q ± h_fine * 2^lvl)` without wholly containing `Q`.
    /// Evaluated as four directed cut-edge range queries in worst-case
    /// `O(log^2 N)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_cut_halo_scaled(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        h_fine_s: i128,
        sh: u32,
    ) -> bool {
        let mut visits = 0usize;
        self.any_cut_halo_scaled_counted(qx0, qy0, qx1, qy1, cur_level, h_fine_s, sh, &mut visits)
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn any_cut_halo_scaled_visits(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        h_fine_s: i128,
        sh: u32,
    ) -> (bool, usize) {
        let mut visits = 0usize;
        let hit = self.any_cut_halo_scaled_counted(
            qx0,
            qy0,
            qx1,
            qy1,
            cur_level,
            h_fine_s,
            sh,
            &mut visits,
        );
        (hit, visits)
    }

    #[allow(clippy::too_many_arguments)]
    fn any_cut_halo_scaled_counted(
        &self,
        qx0: i128,
        qy0: i128,
        qx1: i128,
        qy1: i128,
        cur_level: u8,
        h_fine_s: i128,
        sh: u32,
        visits: &mut usize,
    ) -> bool {
        self.cut_left_edges.any_cut_edge_in_scaled(
            qx0, qy0, qx1, qy1, cur_level, h_fine_s, true, false, true, sh, visits,
        ) || self.cut_right_edges.any_cut_edge_in_scaled(
            qx0, qy0, qx1, qy1, cur_level, h_fine_s, true, true, false, sh, visits,
        ) || self.cut_bottom_edges.any_cut_edge_in_scaled(
            qx0, qy0, qx1, qy1, cur_level, h_fine_s, false, false, true, sh, visits,
        ) || self.cut_top_edges.any_cut_edge_in_scaled(
            qx0, qy0, qx1, qy1, cur_level, h_fine_s, false, true, false, sh, visits,
        )
    }

    pub(crate) fn any_cut_halo_f64(
        &self,
        q: &[f64; 4],
        cur_level: u8,
        h_fine: f64,
        space: &CoordSpace,
    ) -> bool {
        self.cut_left_edges
            .any_cut_edge_in_f64(q, cur_level, h_fine, true, false, true, space)
            || self
                .cut_right_edges
                .any_cut_edge_in_f64(q, cur_level, h_fine, true, true, false, space)
            || self
                .cut_bottom_edges
                .any_cut_edge_in_f64(q, cur_level, h_fine, false, false, true, space)
            || self
                .cut_top_edges
                .any_cut_edge_in_f64(q, cur_level, h_fine, false, true, false, space)
    }
}

/// One final leaf box handed to leaf clipping, in either exact `2^-scale_shift`
/// piece-local scaled units (`origin`-relative) or centered `f64` coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LeafBox {
    Exact([i128; 4]),
    Float([f64; 4]),
}

/// Output of quadtree refinement (or the no-size-refinement path).
pub(crate) struct BuiltQuadtree {
    pub(crate) space: CoordSpace,
    pub(crate) leaves: Vec<LeafBox>,
    pub(crate) use_sliver_floor: bool,
    pub(crate) h_fine: f64,
    pub(crate) aspect: f64,
    pub(crate) odd_pin_x_flanks: Vec<LineKey>,
    pub(crate) odd_pin_y_flanks: Vec<LineKey>,
}

/// Size-adaptive target level `0 <= lvl <= max_k` satisfying
/// `W_FACTOR * h_fine * 2^lvl <= min_dim_nm`.
pub(crate) fn adaptive_target_level(
    min_dim_nm: i128,
    h_fine: f64,
    dyadic: Option<Dyadic>,
    max_k: u8,
) -> u8 {
    let mut best = 0u8;
    for lvl in 1..=max_k {
        let fits = match dyadic {
            Some(d) => {
                let lhs = S384::from_i128(W_FACTOR)
                    .mul(S384::from_i128(d.k))
                    .mul(S384::from_u64(1u64 << lvl));
                let rhs = S384::from_i128(min_dim_nm).mul(S384::from_i128(1i128 << d.m));
                lhs <= rhs
            }
            None => (W_FACTOR as f64) * (h_fine * (1u64 << lvl) as f64) <= min_dim_nm as f64,
        };
        if fits {
            best = lvl;
        } else {
            break;
        }
    }
    best
}

fn clamp_feature_rect(r: LocalIRect, lo_x: i128, hi_x: i128, lo_y: i128, hi_y: i128) -> LocalIRect {
    LocalIRect {
        x0: r.x0.clamp(lo_x, hi_x),
        y0: r.y0.clamp(lo_y, hi_y),
        x1: r.x1.clamp(lo_x, hi_x),
        y1: r.y1.clamp(lo_y, hi_y),
    }
}

fn feature_clamp_window(bound: Rect, h_fine: f64, max_k: u8) -> (i128, i128, i128, i128) {
    let w = i128::from(bound.x1) - i128::from(bound.x0);
    let h = i128::from(bound.y1) - i128::from(bound.y0);
    let max_span = w.max(h);
    let pad_h = if h_fine.is_finite() && h_fine > 0.0 {
        let hc = h_fine * (1u64 << max_k) as f64;
        if hc.is_finite() && hc < (i128::MAX / 8) as f64 {
            (hc.ceil() as i128).saturating_mul(4)
        } else {
            max_span.saturating_mul(2)
        }
    } else {
        0
    };
    let pad = max_span.max(pad_h).saturating_add(4);
    (-pad, w.saturating_add(pad), -pad, h.saturating_add(pad))
}

#[allow(clippy::too_many_arguments)]
fn feature_budget_err(bound: Rect, shapes_count: usize, cuts_count: usize) -> MeshError {
    MeshError::Memory(MeshMemoryError::QuadtreeNodes {
        nodes: MOST_QUADTREE_NODES + 1,
        bound,
        shapes: shapes_count,
        cuts: cuts_count,
    })
}

fn strip_overlaps_local_budgeted(
    local: LocalIRect,
    h_bvh: &StripBvh,
    v_bvh: &StripBvh,
    work_left: &mut usize,
) -> Result<bool, ()> {
    match v_bvh.len().cmp(&h_bvh.len()) {
        std::cmp::Ordering::Less => {
            v_bvh.overlaps_scaled_budgeted(local.x0, local.y0, local.x1, local.y1, 0, work_left)
        }
        std::cmp::Ordering::Greater => {
            h_bvh.overlaps_scaled_budgeted(local.x0, local.y0, local.x1, local.y1, 0, work_left)
        }
        std::cmp::Ordering::Equal => {
            let h_hit = h_bvh
                .overlaps_scaled_budgeted(local.x0, local.y0, local.x1, local.y1, 0, work_left)?;
            let v_hit = v_bvh
                .overlaps_scaled_budgeted(local.x0, local.y0, local.x1, local.y1, 0, work_left)?;
            Ok(h_hit || v_hit)
        }
    }
}

fn strip_closed_contains_doubled_budgeted(
    dx2: i128,
    dy2: i128,
    h_bvh: &StripBvh,
    v_bvh: &StripBvh,
    work_left: &mut usize,
) -> Result<bool, ()> {
    match v_bvh.len().cmp(&h_bvh.len()) {
        std::cmp::Ordering::Less => v_bvh.closed_contains_doubled_budgeted(dx2, dy2, work_left),
        std::cmp::Ordering::Greater => h_bvh.closed_contains_doubled_budgeted(dx2, dy2, work_left),
        std::cmp::Ordering::Equal => {
            let h_hit = h_bvh.closed_contains_doubled_budgeted(dx2, dy2, work_left)?;
            let v_hit = v_bvh.closed_contains_doubled_budgeted(dx2, dy2, work_left)?;
            Ok(h_hit || v_hit)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_feature_rects(
    rects: &[Rect],
    bound: Rect,
    origin: (i64, i64),
    h_bvh: &StripBvh,
    v_bvh: &StripBvh,
    clamp: (i128, i128, i128, i128),
    h_fine: f64,
    dyadic: Option<Dyadic>,
    coarse_log2: u8,
    x_crit_int: &mut Vec<i128>,
    y_crit_int: &mut Vec<i128>,
    mut raw_out: Option<&mut Vec<LocalIRect>>,
    work_left: &mut usize,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<Vec<(LocalIRect, u8)>, MeshError> {
    let w = i128::from(bound.x1) - i128::from(bound.x0);
    let h = i128::from(bound.y1) - i128::from(bound.y0);
    let (cl_x0, cl_x1, cl_y0, cl_y1) = clamp;
    let mut unique: Vec<LocalIRect> = rects
        .iter()
        .filter(|r| r.overlaps(&bound))
        .map(|r| LocalIRect::from_world(r, origin))
        .collect();
    let prep_cost = rects.len().saturating_add(sort_step_cost(unique.len()));
    if prep_cost > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= prep_cost;
    unique.sort_unstable();
    unique.dedup();
    let mut entries = Vec::with_capacity(unique.len());
    for local in unique {
        let overlaps = strip_overlaps_local_budgeted(local, h_bvh, v_bvh, work_left)
            .map_err(|()| feature_budget_err(bound, shapes_count, cuts_count))?;
        if !overlaps {
            continue;
        }
        let min_dim = (local.x1 - local.x0).min(local.y1 - local.y0);
        let lvl = if h_fine.is_finite() && h_fine > 0.0 {
            adaptive_target_level(min_dim, h_fine, dyadic, coarse_log2)
        } else {
            0
        };
        if 0 < local.x0 && local.x0 < w {
            x_crit_int.push(local.x0);
        }
        if 0 < local.x1 && local.x1 < w {
            x_crit_int.push(local.x1);
        }
        if 0 < local.y0 && local.y0 < h {
            y_crit_int.push(local.y0);
        }
        if 0 < local.y1 && local.y1 < h {
            y_crit_int.push(local.y1);
        }
        if let Some(ref mut raw) = raw_out {
            raw.push(local);
        }
        entries.push((clamp_feature_rect(local, cl_x0, cl_x1, cl_y0, cl_y1), lvl));
    }
    Ok(entries)
}

#[allow(clippy::too_many_arguments)]
fn build_clip_boundaries(
    v_edges: &[BoundarySegment],
    h_edges: &[BoundarySegment],
    cut_entries: &[(LocalIRect, u8)],
    face_entries: &[(LocalIRect, u8)],
    origin: (i64, i64),
    slots_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<(BoundaryBvh, BoundaryBvh), MeshError> {
    let mut v_segs =
        Vec::with_capacity(v_edges.len() + 2 * (cut_entries.len() + face_entries.len()));
    let mut h_segs =
        Vec::with_capacity(h_edges.len() + 2 * (cut_entries.len() + face_entries.len()));
    for s in v_edges {
        v_segs.push((
            i128::from(s.at) - i128::from(origin.0),
            i128::from(s.lo) - i128::from(origin.1),
            i128::from(s.hi) - i128::from(origin.1),
        ));
    }
    for s in h_edges {
        h_segs.push((
            i128::from(s.at) - i128::from(origin.1),
            i128::from(s.lo) - i128::from(origin.0),
            i128::from(s.hi) - i128::from(origin.0),
        ));
    }
    for &(r, _) in cut_entries.iter().chain(face_entries.iter()) {
        v_segs.push((r.x0, r.y0, r.y1));
        v_segs.push((r.x1, r.y0, r.y1));
        h_segs.push((r.y0, r.x0, r.x1));
        h_segs.push((r.y1, r.x0, r.x1));
    }
    let map_err = |()| feature_budget_err(bound, shapes_count, cuts_count);
    BoundaryBvh::build_merged_pair_budgeted(v_segs, h_segs, slots_left).map_err(map_err)
}

fn build_face_edge_bvhs(
    face_entries: &[(LocalIRect, u8)],
    slots_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<(BoundaryBvh, BoundaryBvh), MeshError> {
    let mut v_segs = Vec::with_capacity(face_entries.len().saturating_mul(2));
    let mut h_segs = Vec::with_capacity(face_entries.len().saturating_mul(2));
    for &(r, lvl) in face_entries {
        v_segs.push((r.x0, r.y0, r.y1, lvl));
        v_segs.push((r.x1, r.y0, r.y1, lvl));
        h_segs.push((r.y0, r.x0, r.x1, lvl));
        h_segs.push((r.y1, r.x0, r.x1, lvl));
    }
    let map_err = |()| feature_budget_err(bound, shapes_count, cuts_count);
    let [v_bvh, h_bvh] =
        BoundaryBvh::build_merged_with_levels_many_budgeted([v_segs, h_segs], slots_left)
            .map_err(map_err)?;
    Ok((v_bvh, h_bvh))
}

fn build_cut_edge_bvhs(
    cut_entries: &[(LocalIRect, u8)],
    slots_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<[BoundaryBvh; 4], MeshError> {
    let cap = cut_entries.len();
    let mut left_segs = Vec::with_capacity(cap);
    let mut right_segs = Vec::with_capacity(cap);
    let mut bottom_segs = Vec::with_capacity(cap);
    let mut top_segs = Vec::with_capacity(cap);
    for &(r, lvl) in cut_entries {
        left_segs.push((r.x0, r.y0, r.y1, lvl));
        right_segs.push((r.x1, r.y0, r.y1, lvl));
        bottom_segs.push((r.y0, r.x0, r.x1, lvl));
        top_segs.push((r.y1, r.x0, r.x1, lvl));
    }
    let map_err = |()| feature_budget_err(bound, shapes_count, cuts_count);
    BoundaryBvh::build_merged_with_levels_many_budgeted(
        [left_segs, right_segs, bottom_segs, top_segs],
        slots_left,
    )
    .map_err(map_err)
}

/// Builds piece-local BVH and range-segment indexes and critical coordinate
/// lists from exact piece union geometry and piece-overlapping cuts, faces,
/// and doubled pins under explicit work and pre-allocation index budgets.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_piece_features(
    union: &PieceUnion,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    h_fine: f64,
    coarse_log2: u8,
    shapes_count: usize,
) -> Result<PieceFeatures, MeshError> {
    let mut work_left = MOST_QUADTREE_NODES;
    let mut index_slots_left = MOST_BOUNDARY_INDEX_ENTRIES;
    build_piece_features_with_budgets(
        union,
        cuts,
        faces,
        world_pins_doubled,
        h_fine,
        coarse_log2,
        shapes_count,
        &mut work_left,
        &mut index_slots_left,
    )
}

#[allow(clippy::too_many_arguments)]
fn collect_feature_pins(
    world_pins_doubled: &[(i128, i128)],
    bound: Rect,
    origin: (i64, i64),
    w: i128,
    h: i128,
    h_bvh: &StripBvh,
    v_bvh: &StripBvh,
    x_crit_int: &mut Vec<i128>,
    y_crit_int: &mut Vec<i128>,
    work_left: &mut usize,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<Vec<(i128, i128)>, MeshError> {
    let mut unique_pins: Vec<(i128, i128)> = world_pins_doubled
        .iter()
        .map(|&(x2, y2)| (x2 - 2 * i128::from(origin.0), y2 - 2 * i128::from(origin.1)))
        .filter(|&(dx2, dy2)| 0 <= dx2 && dx2 <= 2 * w && 0 <= dy2 && dy2 <= 2 * h)
        .collect();
    let pin_prep = world_pins_doubled
        .len()
        .saturating_add(sort_step_cost(unique_pins.len()));
    if pin_prep > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= pin_prep;
    unique_pins.sort_unstable();
    unique_pins.dedup();
    let mut pins = Vec::with_capacity(unique_pins.len());
    for (dx2, dy2) in unique_pins {
        let inside = strip_closed_contains_doubled_budgeted(dx2, dy2, h_bvh, v_bvh, work_left)
            .map_err(|()| feature_budget_err(bound, shapes_count, cuts_count))?;
        if inside {
            pins.push((dx2, dy2));
        }
    }
    for &(dx2, dy2) in &pins {
        if dx2 % 2 == 0 {
            let x = dx2 / 2;
            if 0 < x && x < w {
                x_crit_int.push(x);
            }
        }
        if dy2 % 2 == 0 {
            let y = dy2 / 2;
            if 0 < y && y < h {
                y_crit_int.push(y);
            }
        }
    }
    Ok(pins)
}

struct FeatureBoundaryIndexes {
    v_clip: BoundaryBvh,
    h_clip: BoundaryBvh,
    cut_left: BoundaryBvh,
    cut_right: BoundaryBvh,
    cut_bottom: BoundaryBvh,
    cut_top: BoundaryBvh,
    v_face: BoundaryBvh,
    h_face: BoundaryBvh,
}

#[allow(clippy::too_many_arguments)]
fn build_feature_boundary_indexes(
    union: &PieceUnion,
    cut_entries: &[(LocalIRect, u8)],
    face_entries: &[(LocalIRect, u8)],
    origin: (i64, i64),
    slots_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<FeatureBoundaryIndexes, MeshError> {
    let (v_clip, h_clip) = build_clip_boundaries(
        &union.v_edges,
        &union.h_edges,
        cut_entries,
        face_entries,
        origin,
        slots_left,
        bound,
        shapes_count,
        cuts_count,
    )?;
    let [cut_left, cut_right, cut_bottom, cut_top] =
        build_cut_edge_bvhs(cut_entries, slots_left, bound, shapes_count, cuts_count)?;
    let (v_face, h_face) =
        build_face_edge_bvhs(face_entries, slots_left, bound, shapes_count, cuts_count)?;
    Ok(FeatureBoundaryIndexes {
        v_clip,
        h_clip,
        cut_left,
        cut_right,
        cut_bottom,
        cut_top,
        v_face,
        h_face,
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_piece_features_with_budgets(
    union: &PieceUnion,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    h_fine: f64,
    coarse_log2: u8,
    shapes_count: usize,
    work_left: &mut usize,
    index_slots_left: &mut usize,
) -> Result<PieceFeatures, MeshError> {
    let bound = union.bound;
    let origin = (bound.x0, bound.y0);
    let w = i128::from(bound.x1) - i128::from(bound.x0);
    let h = i128::from(bound.y1) - i128::from(bound.y0);
    let dyadic = Dyadic::from_positive_f64(h_fine);
    let clamp = feature_clamp_window(bound, h_fine, coarse_log2);
    let cuts_count = cuts.len();

    let h_bvh = StripBvh::build(&union.h_strips, origin, true);
    let v_bvh = StripBvh::build(&union.v_strips, origin, false);

    let mut x_crit_int: Vec<i128> = union
        .v_edges
        .iter()
        .map(|seg| i128::from(seg.at) - i128::from(origin.0))
        .collect();
    let mut y_crit_int: Vec<i128> = union
        .h_edges
        .iter()
        .map(|seg| i128::from(seg.at) - i128::from(origin.1))
        .collect();

    let cut_entries = collect_feature_rects(
        cuts,
        bound,
        origin,
        &h_bvh,
        &v_bvh,
        clamp,
        h_fine,
        dyadic,
        coarse_log2,
        &mut x_crit_int,
        &mut y_crit_int,
        None,
        work_left,
        shapes_count,
        cuts_count,
    )?;
    let mut raw_faces = Vec::with_capacity(faces.len());
    let face_entries = collect_feature_rects(
        faces,
        bound,
        origin,
        &h_bvh,
        &v_bvh,
        clamp,
        h_fine,
        dyadic,
        coarse_log2,
        &mut x_crit_int,
        &mut y_crit_int,
        Some(&mut raw_faces),
        work_left,
        shapes_count,
        cuts_count,
    )?;
    let boundaries = build_feature_boundary_indexes(
        union,
        &cut_entries,
        &face_entries,
        origin,
        index_slots_left,
        bound,
        shapes_count,
        cuts_count,
    )?;
    let concave_pts: Vec<(i128, i128)> = union
        .concave
        .all()
        .map(|pt| {
            (
                i128::from(pt.x) - i128::from(origin.0),
                i128::from(pt.y) - i128::from(origin.1),
            )
        })
        .collect();
    let pins = collect_feature_pins(
        world_pins_doubled,
        bound,
        origin,
        w,
        h,
        &h_bvh,
        &v_bvh,
        &mut x_crit_int,
        &mut y_crit_int,
        work_left,
        shapes_count,
        cuts_count,
    )?;

    x_crit_int.sort_unstable();
    x_crit_int.dedup();
    y_crit_int.sort_unstable();
    y_crit_int.dedup();

    Ok(PieceFeatures {
        bound,
        h_bvh,
        v_bvh,
        v_clip_edges: boundaries.v_clip,
        h_clip_edges: boundaries.h_clip,
        cut_left_edges: boundaries.cut_left,
        cut_right_edges: boundaries.cut_right,
        cut_bottom_edges: boundaries.cut_bottom,
        cut_top_edges: boundaries.cut_top,
        v_face_edges: boundaries.v_face,
        h_face_edges: boundaries.h_face,
        raw_faces,
        concave_bvh: Point2dBvh::build(&concave_pts),
        pin_bvh: Point2dBvh::build(&pins),
        pins,
        x_crit_int,
        y_crit_int,
        shapes_count,
        cuts_count,
    })
}

fn validate_size_and_aspect(max_span: i128, h_fine: f64, aspect: f64) -> Result<(), Raised> {
    if h_fine == 0.0 {
        return Err(Raised::ZeroDivision("float division by zero".to_string()));
    }
    if h_fine.is_nan() {
        return Err(Raised::Value(
            "cannot convert float NaN to integer".to_string(),
        ));
    }
    if h_fine.is_finite() && ((max_span as f64) / h_fine).is_infinite() {
        return Err(Raised::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ));
    }
    if aspect < 0.0 {
        return Err(Raised::Value(format!("a mesh's aspect of {aspect}")));
    }
    Ok(())
}

/// Sound pre-allocation cell lower bound over `H_strips` and `V_strips`:
/// every cell overlapping a strip `s` has area `<= h_max(w(s))^2`, so
/// `max(sum_{H} area / h_max^2, sum_{V} area / h_max^2) <= #emitted_cells`.
fn strip_cell_lower_bound(union: &PieceUnion, h_fine: f64, coarse_log2: u8) -> f64 {
    let dyadic = Dyadic::from_positive_f64(h_fine);
    let mut lb_h = 0.0f64;
    for r in &union.h_strips {
        let wx = i128::from(r.x1) - i128::from(r.x0);
        let dy = i128::from(r.y1) - i128::from(r.y0);
        let lvl = adaptive_target_level(wx, h_fine, dyadic, coarse_log2);
        let h_max = h_fine * (1u64 << lvl) as f64;
        lb_h += (wx as f64 / h_max) * (dy as f64 / h_max);
    }
    let mut lb_v = 0.0f64;
    for r in &union.v_strips {
        let dx = i128::from(r.x1) - i128::from(r.x0);
        let wy = i128::from(r.y1) - i128::from(r.y0);
        let lvl = adaptive_target_level(wy, h_fine, dyadic, coarse_log2);
        let h_max = h_fine * (1u64 << lvl) as f64;
        lb_v += (dx as f64 / h_max) * (wy as f64 / h_max);
    }
    lb_h.max(lb_v).ceil()
}

fn p_bound_for(h_fine: f64) -> u32 {
    if 2.0 * h_fine < 1.0 {
        0
    } else {
        (2.0 * h_fine).log2().floor() as u32 + 1
    }
}

/// Root coordinate frame for positive finite `h_fine`, supporting `O(1)`
/// dynamic rescaling of exact `i128` coordinates as `p_max` grows and `O(1)`
/// fallback to centered `f64` if exact headroom is exceeded.
#[derive(Clone, Debug)]
struct QuadtreeFrame {
    space: CoordSpace,
    root_depth: u32,
    coarse_log2: u8,
    h_fine: f64,
    p_max: u32,
    p_bound: u32,
    exact: Option<ExactFrame>,
    shift_x_f64: f64,
    shift_y_f64: f64,
}

#[derive(Clone, Copy, Debug)]
struct ExactFrame {
    dyadic: Dyadic,
    scale_shift: u32,
    h_fine_s: i128,
    side_s: i128,
    rx0_s: i128,
    ry0_s: i128,
}

fn exact_shift_at_scale(shift: f64, scale_shift: u32) -> Option<i128> {
    if shift == 0.0 {
        return Some(0);
    }
    if !shift.is_finite() {
        return None;
    }
    let abs = shift.abs();
    let d = Dyadic::from_positive_f64(abs)?;
    if d.m > scale_shift {
        return None;
    }
    let mag = d.k.checked_shl(scale_shift - d.m)?;
    if mag >= MAX_EXACT_SCALED_MAG / 4 {
        return None;
    }
    Some(if shift < 0.0 { -mag } else { mag })
}

fn root_depth_exact(max_span: i128, d: Dyadic, coarse_log2: u8, pad_coarse: bool) -> Option<u32> {
    let base = S384::from_i128(max_span).mul(S384::from_i128(1i128 << d.m));
    let req = if pad_coarse {
        let extra = S384::from_i128(d.k).mul(S384::from_u64(1u64 << (coarse_log2 + 1)));
        base.add(extra)
    } else {
        base
    };
    let mut k_pow = S384::from_i128(d.k);
    for depth in 0..=62u32 {
        if k_pow >= req {
            return Some(depth);
        }
        k_pow = k_pow.add(k_pow);
    }
    None
}

fn root_depth_f64(
    max_span: i128,
    h_fine: f64,
    coarse_log2: u8,
    pad_coarse: bool,
) -> Result<u32, Raised> {
    let h_coarse = h_fine * (1u64 << coarse_log2) as f64;
    let req = if pad_coarse {
        max_span as f64 + 2.0 * h_coarse
    } else {
        max_span as f64
    };
    if !req.is_finite() {
        return Err(Raised::Overflow(
            "cannot convert float infinity to integer".to_string(),
        ));
    }
    let mut depth = 0u32;
    loop {
        let side = h_fine * 2.0_f64.powi(depth as i32);
        if !side.is_finite() {
            return Err(Raised::Overflow(
                "cannot convert float infinity to integer".to_string(),
            ));
        }
        if side >= req {
            return Ok(depth);
        }
        if depth >= 120 {
            return Err(Raised::Overflow(
                "cannot convert float infinity to integer".to_string(),
            ));
        }
        depth += 1;
    }
}

impl QuadtreeFrame {
    fn new(
        bound: Rect,
        h_fine: f64,
        coarse_log2: u8,
        anchor: Option<RootAnchorOverride>,
    ) -> Result<Self, Raised> {
        let w = i128::from(bound.x1) - i128::from(bound.x0);
        let h = i128::from(bound.y1) - i128::from(bound.y0);
        let max_span = w.max(h);
        let (shift_x, shift_y, pad_coarse) = match anchor {
            Some(a) => (a.shift_x, a.shift_y, a.pad_coarse),
            None => (0.0, 0.0, false),
        };
        let p_bound = p_bound_for(h_fine);

        if let Some(d) = Dyadic::from_positive_f64(h_fine)
            && d.m <= MAX_EXACT_FRAC_BITS
            && let Some(root_depth) = root_depth_exact(max_span, d, coarse_log2, pad_coarse)
        {
            let sh = d.m + 2;
            if let (Some(sx), Some(sy), Some(h_fine_s)) = (
                exact_shift_at_scale(shift_x, sh),
                exact_shift_at_scale(shift_y, sh),
                d.k.checked_shl(2),
            ) && let Some(side_s) = h_fine_s.checked_shl(root_depth)
                && let Some(cx_s) = w.checked_shl(sh - 1)
                && let Some(cy_s) = h.checked_shl(sh - 1)
                && let Some(span_s) = max_span.checked_shl(sh)
            {
                let rx0_s = cx_s - (side_s >> 1) + sx;
                let ry0_s = cy_s - (side_s >> 1) + sy;
                let max_mag = rx0_s
                    .unsigned_abs()
                    .max((rx0_s + side_s).unsigned_abs())
                    .max(ry0_s.unsigned_abs())
                    .max((ry0_s + side_s).unsigned_abs())
                    .max(span_s.unsigned_abs());
                if max_mag <= (MAX_EXACT_SCALED_MAG as u128) {
                    return Ok(Self {
                        space: CoordSpace::new_exact(bound, sh),
                        root_depth,
                        coarse_log2,
                        h_fine,
                        p_max: 0,
                        p_bound,
                        exact: Some(ExactFrame {
                            dyadic: d,
                            scale_shift: sh,
                            h_fine_s,
                            side_s,
                            rx0_s,
                            ry0_s,
                        }),
                        shift_x_f64: shift_x,
                        shift_y_f64: shift_y,
                    });
                }
            }
        }

        let root_depth = root_depth_f64(max_span, h_fine, coarse_log2, pad_coarse)?;
        Ok(Self {
            space: CoordSpace::new_float(bound),
            root_depth,
            coarse_log2,
            h_fine,
            p_max: 0,
            p_bound,
            exact: None,
            shift_x_f64: shift_x,
            shift_y_f64: shift_y,
        })
    }

    /// Ensures coordinates at `depth` (including its midpoint) are representable
    /// in exact `i128`, rescaling `p_max` by `<<= 1` or falling back cleanly to
    /// centered `f64` when exact headroom is exceeded.
    fn ensure_depth(&mut self, depth: u32) {
        if depth <= self.root_depth + self.p_max {
            return;
        }
        let need_p = depth - self.root_depth;
        let delta = need_p - self.p_max;
        self.p_max = need_p;
        if let Some(ex) = self.exact {
            let new_m_p = ex.dyadic.m + self.p_max;
            let new_sh = ex.scale_shift + delta;
            let span_ok = self
                .space
                .width
                .max(self.space.height)
                .checked_shl(new_sh)
                .is_some_and(|v| v <= MAX_EXACT_SCALED_MAG);
            let shifted = (|| {
                let h_fine_s = ex.h_fine_s.checked_shl(delta)?;
                let side_s = ex.side_s.checked_shl(delta)?;
                let rx0_s = ex.rx0_s.checked_shl(delta)?;
                let ry0_s = ex.ry0_s.checked_shl(delta)?;
                let max_mag = rx0_s
                    .unsigned_abs()
                    .max((rx0_s + side_s).unsigned_abs())
                    .max(ry0_s.unsigned_abs())
                    .max((ry0_s + side_s).unsigned_abs());
                (max_mag <= MAX_EXACT_SCALED_MAG as u128).then_some(ExactFrame {
                    dyadic: ex.dyadic,
                    scale_shift: new_sh,
                    h_fine_s,
                    side_s,
                    rx0_s,
                    ry0_s,
                })
            })();
            if new_m_p <= MAX_EXACT_FRAC_BITS
                && span_ok
                && let Some(next_ex) = shifted
            {
                self.exact = Some(next_ex);
                self.space.scale_shift = Some(new_sh);
            } else {
                self.exact = None;
                self.space.scale_shift = None;
            }
        }
    }

    fn leaf_box(&self, depth: u32, gx: u128, gy: u128) -> LeafBox {
        if let Some(ex) = self.exact {
            let h_s = ex.side_s >> depth;
            let qx0 = ex.rx0_s + (gx as i128) * h_s;
            let qy0 = ex.ry0_s + (gy as i128) * h_s;
            LeafBox::Exact([qx0, qy0, qx0 + h_s, qy0 + h_s])
        } else {
            let exp = self.root_depth as i32 - depth as i32;
            let h = self.h_fine * 2.0_f64.powi(exp);
            let (qx0, qx1, qy0, qy1) = if depth == 0 {
                let half = 0.5 * h;
                (-half, half, -half, half)
            } else {
                let half = 1u128 << (depth - 1);
                let x0 = ((gx as i128 - half as i128) as f64) * h;
                let x1 = ((gx as i128 + 1 - half as i128) as f64) * h;
                let y0 = ((gy as i128 - half as i128) as f64) * h;
                let y1 = ((gy as i128 + 1 - half as i128) as f64) * h;
                (x0, x1, y0, y1)
            };
            LeafBox::Float([
                qx0 + self.shift_x_f64,
                qy0 + self.shift_y_f64,
                qx1 + self.shift_x_f64,
                qy1 + self.shift_y_f64,
            ])
        }
    }

    fn overlaps_u(&self, depth: u32, gx: u128, gy: u128, features: &PieceFeatures) -> bool {
        match self.leaf_box(depth, gx, gy) {
            LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
                let sh = self.exact.expect("exact").scale_shift;
                features.h_bvh.overlaps_scaled(qx0, qy0, qx1, qy1, sh)
            }
            LeafBox::Float(q) => features.h_bvh.overlaps_centered_f64(&q, &self.space),
        }
    }

    fn needs_top_down_refine(
        &self,
        depth: u32,
        gx: u128,
        gy: u128,
        features: &PieceFeatures,
    ) -> bool {
        if depth >= self.root_depth {
            return false;
        }
        let lvl = self.root_depth - depth;
        if lvl > u32::from(self.coarse_log2) {
            return true;
        }
        let cur_level = lvl as u8;
        match self.leaf_box(depth, gx, gy) {
            LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
                let ex = self.exact.expect("exact");
                let sh = ex.scale_shift;
                let hf = ex.h_fine_s;
                let h_s = qx1 - qx0;
                if features.pin_bvh.any_in_open_scaled(
                    qx0 - hf,
                    qy0 - hf,
                    qx1 + hf,
                    qy1 + hf,
                    sh - 1,
                ) {
                    return true;
                }
                if features.concave_bvh.any_in_open_scaled(
                    qx0 - hf,
                    qy0 - hf,
                    qx1 + hf,
                    qy1 + hf,
                    sh,
                ) {
                    return true;
                }
                if features.any_cut_halo_scaled(qx0, qy0, qx1, qy1, cur_level, hf, sh) {
                    return true;
                }
                if features
                    .v_face_edges
                    .any_vertical_in_scaled(qx0, qy0, qx1, qy1, cur_level, sh)
                    || features
                        .h_face_edges
                        .any_horizontal_in_scaled(qx0, qy0, qx1, qy1, cur_level, sh)
                {
                    return true;
                }
                let w_limit = W_FACTOR * h_s;
                features
                    .h_bvh
                    .has_width_below_scaled(qx0, qy0, qx1, qy1, sh, w_limit)
                    || features
                        .v_bvh
                        .has_width_below_scaled(qx0, qy0, qx1, qy1, sh, w_limit)
            }
            LeafBox::Float(q) => {
                let hf = self.h_fine;
                let h_nm = q[2] - q[0];
                if features.pin_bvh.any_in_open_f64(
                    q[0] - hf,
                    q[1] - hf,
                    q[2] + hf,
                    q[3] + hf,
                    true,
                    &self.space,
                ) {
                    return true;
                }
                if features.concave_bvh.any_in_open_f64(
                    q[0] - hf,
                    q[1] - hf,
                    q[2] + hf,
                    q[3] + hf,
                    false,
                    &self.space,
                ) {
                    return true;
                }
                if features.any_cut_halo_f64(&q, cur_level, hf, &self.space) {
                    return true;
                }
                if features
                    .v_face_edges
                    .any_vertical_in_f64(&q, cur_level, &self.space)
                    || features
                        .h_face_edges
                        .any_horizontal_in_f64(&q, cur_level, &self.space)
                {
                    return true;
                }
                let w_limit = (W_FACTOR as f64) * h_nm;
                features.h_bvh.has_width_below_f64(&q, &self.space, w_limit)
                    || features.v_bvh.has_width_below_f64(&q, &self.space, w_limit)
            }
        }
    }
}

fn node_budget_err(allocated: usize, features: &PieceFeatures) -> MeshError {
    MeshError::Memory(MeshMemoryError::QuadtreeNodes {
        nodes: allocated,
        bound: features.bound,
        shapes: features.shapes_count,
        cuts: features.cuts_count,
    })
}

fn charge_nodes(
    allocated: &mut usize,
    add: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    let next = allocated.saturating_add(add);
    if next > MOST_QUADTREE_NODES {
        return Err(node_budget_err(next, features));
    }
    *allocated = next;
    Ok(())
}

type QtKey = (u32, u128, u128);

fn top_down_leaves(
    frame: &QuadtreeFrame,
    features: &PieceFeatures,
    allocated: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    let mut stack = vec![(0u32, 0u128, 0u128)];
    charge_nodes(allocated, 1, features)?;
    let mut leaves = Vec::new();
    while let Some((d, gx, gy)) = stack.pop() {
        if frame.needs_top_down_refine(d, gx, gy, features) {
            let cd = d + 1;
            for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
                if frame.overlaps_u(cd, cx, cy, features) {
                    charge_nodes(allocated, 1, features)?;
                    stack.push((cd, cx, cy));
                }
            }
        } else {
            leaves.push((d, gx, gy));
        }
    }
    Ok(leaves)
}

fn leaf_closed_contains_pin(leaf: LeafBox, pin: (i128, i128), space: &CoordSpace) -> bool {
    match leaf {
        LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
            let sh = space.scale_shift.expect("exact scale");
            let px = pin.0 << (sh - 1);
            let py = pin.1 << (sh - 1);
            qx0 <= px && px <= qx1 && qy0 <= py && py <= qy1
        }
        LeafBox::Float(q) => {
            let px = (pin.0 - space.width) as f64 * 0.5;
            let py = (pin.1 - space.height) as f64 * 0.5;
            q[0] <= px && px <= q[2] && q[1] <= py && py <= q[3]
        }
    }
}

fn leaf_overlaps_face_and_u(
    leaf: LeafBox,
    face: LocalIRect,
    space: &CoordSpace,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let budget_err = |()| node_budget_err(MOST_QUADTREE_NODES + 1, features);
    match leaf {
        LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
            let sh = space.scale_shift.expect("exact scale");
            let ix0 = qx0.max(face.x0 << sh);
            let iy0 = qy0.max(face.y0 << sh);
            let ix1 = qx1.min(face.x1 << sh);
            let iy1 = qy1.min(face.y1 << sh);
            if ix0 >= ix1 || iy0 >= iy1 {
                return Ok(false);
            }
            match features.v_bvh.len().cmp(&features.h_bvh.len()) {
                std::cmp::Ordering::Less => features
                    .v_bvh
                    .overlaps_scaled_budgeted(ix0, iy0, ix1, iy1, sh, work_left)
                    .map_err(budget_err),
                std::cmp::Ordering::Greater => features
                    .h_bvh
                    .overlaps_scaled_budgeted(ix0, iy0, ix1, iy1, sh, work_left)
                    .map_err(budget_err),
                std::cmp::Ordering::Equal => {
                    let h_hit = features
                        .h_bvh
                        .overlaps_scaled_budgeted(ix0, iy0, ix1, iy1, sh, work_left)
                        .map_err(budget_err)?;
                    let v_hit = features
                        .v_bvh
                        .overlaps_scaled_budgeted(ix0, iy0, ix1, iy1, sh, work_left)
                        .map_err(budget_err)?;
                    Ok(h_hit || v_hit)
                }
            }
        }
        LeafBox::Float(q) => {
            let f = face.to_centered_f64(space);
            let ix0 = q[0].max(f[0]);
            let iy0 = q[1].max(f[1]);
            let ix1 = q[2].min(f[2]);
            let iy1 = q[3].min(f[3]);
            if ix0 >= ix1 || iy0 >= iy1 {
                return Ok(false);
            }
            let iq = [ix0, iy0, ix1, iy1];
            match features.v_bvh.len().cmp(&features.h_bvh.len()) {
                std::cmp::Ordering::Less => features
                    .v_bvh
                    .overlaps_centered_f64_budgeted(&iq, space, work_left)
                    .map_err(budget_err),
                std::cmp::Ordering::Greater => features
                    .h_bvh
                    .overlaps_centered_f64_budgeted(&iq, space, work_left)
                    .map_err(budget_err),
                std::cmp::Ordering::Equal => {
                    let h_hit = features
                        .h_bvh
                        .overlaps_centered_f64_budgeted(&iq, space, work_left)
                        .map_err(budget_err)?;
                    let v_hit = features
                        .v_bvh
                        .overlaps_centered_f64_budgeted(&iq, space, work_left)
                        .map_err(budget_err)?;
                    Ok(h_hit || v_hit)
                }
            }
        }
    }
}

/// Symmetrically refines any `h_fine` leaf whose closed box holds a pin exit
/// by one level (`h_fine / 2`), halving the pin-corner vs pin-interior shorted
/// footprint jump without widening `q_tree = m + max(1, p_max)` or triggering
/// 2:1 balance ripples outside the `h_fine` pin halo.
fn refine_pin_exit_leaves(
    frame: &mut QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if features.pins.is_empty() || frame.root_depth == 0 || frame.root_depth >= 126 {
        return Ok(leaves);
    }
    let target_d = frame.root_depth + 1;
    let mut out = Vec::with_capacity(leaves.len() + features.pins.len() * 4);
    let mut hit = Vec::new();
    for (d, gx, gy) in leaves {
        if d != frame.root_depth {
            out.push((d, gx, gy));
            continue;
        }
        hit.clear();
        match frame.leaf_box(d, gx, gy) {
            LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
                let sh = frame.exact.expect("exact").scale_shift;
                features
                    .pin_bvh
                    .collect_in_closed_scaled(qx0, qy0, qx1, qy1, sh - 1, &mut hit);
            }
            LeafBox::Float(q) => {
                features
                    .pin_bvh
                    .collect_in_closed_f64(&q, true, &frame.space, &mut hit);
            }
        }
        if !hit.is_empty() {
            frame.ensure_depth(target_d);
            for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
                if frame.overlaps_u(target_d, cx, cy, features) {
                    charge_nodes(allocated, 1, features)?;
                    out.push((target_d, cx, cy));
                }
            }
        } else {
            out.push((d, gx, gy));
        }
    }
    Ok(out)
}

fn bisect_multi_pin_leaves(
    frame: &mut QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if features.pins.len() < 2 {
        return Ok(leaves);
    }
    let max_depth = (frame.root_depth + frame.p_bound + 2).min(126);
    let mut stack = leaves;
    let mut out = Vec::with_capacity(stack.len());
    let mut hit = Vec::new();
    while let Some((d, gx, gy)) = stack.pop() {
        hit.clear();
        match frame.leaf_box(d, gx, gy) {
            LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
                let sh = frame.exact.expect("exact").scale_shift;
                features
                    .pin_bvh
                    .collect_in_closed_scaled(qx0, qy0, qx1, qy1, sh - 1, &mut hit);
            }
            LeafBox::Float(q) => {
                features
                    .pin_bvh
                    .collect_in_closed_f64(&q, true, &frame.space, &mut hit);
            }
        }
        if hit.len() >= 2 && d < max_depth {
            let cd = d + 1;
            frame.ensure_depth(cd);
            for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
                if frame.overlaps_u(cd, cx, cy, features) {
                    charge_nodes(allocated, 1, features)?;
                    stack.push((cd, cx, cy));
                }
            }
        } else {
            out.push((d, gx, gy));
        }
    }
    Ok(out)
}

fn charge_isolation_work(
    work_left: &mut usize,
    count: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if count > *work_left {
        return Err(node_budget_err(MOST_QUADTREE_NODES + 1, features));
    }
    *work_left -= count;
    Ok(())
}

type PinFacePair = ((i128, i128), usize);

/// Collects all `(pin, face_idx)` pairs where `pin` lies in the closed face
/// box using `features.pin_bvh` in `O(F log P + |pairs|)` under `work_left`.
fn collect_pin_face_pairs(
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<Vec<PinFacePair>, MeshError> {
    let mut pairs: Vec<PinFacePair> = Vec::new();
    let mut hit: Vec<usize> = Vec::new();
    for (fi, &face) in features.raw_faces.iter().enumerate() {
        hit.clear();
        if !features.pin_bvh.collect_in_closed_scaled_budgeted(
            face.x0 << 1,
            face.y0 << 1,
            face.x1 << 1,
            face.y1 << 1,
            0,
            &mut hit,
            work_left,
        ) {
            return Err(node_budget_err(MOST_QUADTREE_NODES + 1, features));
        }
        charge_isolation_work(work_left, hit.len(), features)?;
        hit.sort_unstable();
        for &pi in &hit {
            pairs.push((features.pins[pi], fi));
        }
    }
    Ok(pairs)
}

fn collect_box_overlapping_faces(
    lb: LeafBox,
    space: &CoordSpace,
    face_bvh: &LocalRectBvh,
    out: &mut Vec<usize>,
    work_left: &mut usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    out.clear();
    let ok = match lb {
        LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
            let sh = space.scale_shift.expect("exact scale");
            face_bvh.collect_overlapping_scaled_budgeted(qx0, qy0, qx1, qy1, sh, out, work_left)
        }
        LeafBox::Float(q) => face_bvh.collect_overlapping_f64_budgeted(&q, space, out, work_left),
    };
    if !ok {
        return Err(node_budget_err(MOST_QUADTREE_NODES + 1, features));
    }
    charge_isolation_work(work_left, out.len(), features)
}

#[allow(clippy::too_many_arguments)]
fn split_marked_quadtree_leaves(
    frame: &mut QuadtreeFrame,
    leaf_set: &mut BTreeSet<QtKey>,
    marked: &BTreeSet<QtKey>,
    face_leaves: &mut HashMap<usize, Vec<QtKey>>,
    leaf_faces: &mut HashMap<QtKey, Vec<usize>>,
    features: &PieceFeatures,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<(), MeshError> {
    let max_cd = marked.iter().map(|k| k.0 + 1).max().unwrap_or(0);
    frame.ensure_depth(max_cd);

    let mut replacement: HashMap<QtKey, Vec<QtKey>> = HashMap::with_capacity(marked.len());
    let mut affected_faces: BTreeSet<usize> = BTreeSet::new();
    for &k in marked {
        leaf_set.remove(&k);
        if let Some(fids) = leaf_faces.remove(&k) {
            affected_faces.extend(fids);
        }
        let cd = k.0 + 1;
        let mut kids = Vec::with_capacity(4);
        for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
            let (cx, cy) = ((k.1 << 1) | ix, (k.2 << 1) | iy);
            if frame.overlaps_u(cd, cx, cy, features) {
                charge_nodes(allocated, 1, features)?;
                let ck = (cd, cx, cy);
                leaf_set.insert(ck);
                kids.push(ck);
            }
        }
        replacement.insert(k, kids);
    }

    for fi in affected_faces {
        let face = features.raw_faces[fi];
        let Some(touching) = face_leaves.get_mut(&fi) else {
            continue;
        };
        charge_isolation_work(work_left, touching.len().max(1), features)?;
        let mut next_t = Vec::with_capacity(touching.len());
        for &k in touching.iter() {
            if let Some(kids) = replacement.get(&k) {
                for &ck in kids {
                    let lb = frame.leaf_box(ck.0, ck.1, ck.2);
                    if leaf_overlaps_face_and_u(lb, face, &frame.space, features, work_left)? {
                        next_t.push(ck);
                        leaf_faces.entry(ck).or_default().push(fi);
                    }
                }
            } else {
                next_t.push(k);
            }
        }
        *touching = next_t;
    }
    Ok(())
}

fn isolate_pin_faces_quadtree(
    frame: &mut QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    aspect: f64,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if features.pins.is_empty() || features.raw_faces.is_empty() {
        return Ok(leaves);
    }
    let pairs = collect_pin_face_pairs(features, work_left)?;
    if pairs.is_empty() {
        return Ok(leaves);
    }

    let max_depth = (frame.root_depth + frame.p_bound + 2).min(126);
    let mut active_faces: Vec<usize> = pairs.iter().map(|&(_, fi)| fi).collect();
    active_faces.sort_unstable();
    active_faces.dedup();
    let active_face_bvh = LocalRectBvh::build(
        active_faces
            .iter()
            .map(|&fi| features.raw_faces[fi])
            .collect(),
    );
    let mut face_leaves: HashMap<usize, Vec<QtKey>> =
        active_faces.iter().map(|&fi| (fi, Vec::new())).collect();
    let mut leaf_faces: HashMap<QtKey, Vec<usize>> = HashMap::new();
    let mut hit: Vec<usize> = Vec::new();
    for &key in &leaves {
        let lb = frame.leaf_box(key.0, key.1, key.2);
        collect_box_overlapping_faces(
            lb,
            &frame.space,
            &active_face_bvh,
            &mut hit,
            work_left,
            features,
        )?;
        for &local_i in &hit {
            let fi = active_faces[local_i];
            if leaf_overlaps_face_and_u(
                lb,
                features.raw_faces[fi],
                &frame.space,
                features,
                work_left,
            )? {
                face_leaves.get_mut(&fi).expect("active face").push(key);
                leaf_faces.entry(key).or_default().push(fi);
            }
        }
    }

    let mut leaf_set: BTreeSet<QtKey> = leaves.into_iter().collect();
    let mut active_pairs = pairs;
    loop {
        let mut marked: BTreeSet<QtKey> = BTreeSet::new();
        let mut next_pairs = Vec::with_capacity(active_pairs.len());
        for &(pin, fi) in &active_pairs {
            let face = features.raw_faces[fi];
            let touching = &face_leaves[&fi];
            charge_isolation_work(work_left, touching.len().max(1), features)?;
            if touching.is_empty()
                || !touching.iter().all(|&k| {
                    leaf_closed_contains_pin(frame.leaf_box(k.0, k.1, k.2), pin, &frame.space)
                })
            {
                continue;
            }
            let mut has_unshorted = false;
            for &k in touching {
                let lb = frame.leaf_box(k.0, k.1, k.2);
                if leaf_has_unshorted_cell_for_face(
                    lb,
                    &frame.space,
                    features,
                    face,
                    pin,
                    frame.h_fine,
                    aspect,
                    true,
                    work_left,
                )? {
                    has_unshorted = true;
                    break;
                }
            }
            if has_unshorted {
                continue;
            }
            let mut any_splittable = false;
            for &k in touching {
                if k.0 < max_depth {
                    marked.insert(k);
                    any_splittable = true;
                }
            }
            if any_splittable {
                next_pairs.push((pin, fi));
            }
        }
        if marked.is_empty() {
            break;
        }
        split_marked_quadtree_leaves(
            frame,
            &mut leaf_set,
            &marked,
            &mut face_leaves,
            &mut leaf_faces,
            features,
            allocated,
            work_left,
        )?;
        active_pairs = next_pairs;
    }

    Ok(leaf_set.into_iter().collect())
}

fn edge_crosses_u(frame: &QuadtreeFrame, leaf: QtKey, dir: u8, features: &PieceFeatures) -> bool {
    match frame.leaf_box(leaf.0, leaf.1, leaf.2) {
        LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
            let sh = frame.exact.expect("exact").scale_shift;
            match dir {
                0 => features
                    .h_bvh
                    .crosses_vertical_edge_scaled(qx0, qy0, qy1, sh),
                1 => features
                    .h_bvh
                    .crosses_vertical_edge_scaled(qx1, qy0, qy1, sh),
                2 => features
                    .v_bvh
                    .crosses_horizontal_edge_scaled(qy0, qx0, qx1, sh),
                _ => features
                    .v_bvh
                    .crosses_horizontal_edge_scaled(qy1, qx0, qx1, sh),
            }
        }
        LeafBox::Float(q) => match dir {
            0 => features
                .h_bvh
                .crosses_vertical_edge_f64(q[0], q[1], q[3], &frame.space),
            1 => features
                .h_bvh
                .crosses_vertical_edge_f64(q[2], q[1], q[3], &frame.space),
            2 => features
                .v_bvh
                .crosses_horizontal_edge_f64(q[1], q[0], q[2], &frame.space),
            _ => features
                .v_bvh
                .crosses_horizontal_edge_f64(q[3], q[0], q[2], &frame.space),
        },
    }
}

/// Bottom-up 2:1 face-neighbor balance ripple pass: ensures every pair of
/// leaves sharing a positive-length segment strictly inside `U` differs by at
/// most one quadtree level (`H_a / H_b ∈ {1/2, 1, 2}`).
fn balance_2_to_1(
    frame: &QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    let max_d = leaves.iter().map(|k| k.0).max().unwrap_or(0) as usize;
    if max_d < 2 {
        return Ok(leaves);
    }
    let mut leaf_set: HashSet<QtKey> = leaves.iter().copied().collect();
    let mut by_depth: Vec<Vec<QtKey>> = vec![Vec::new(); max_d + 1];
    for &k in &leaves {
        by_depth[k.0 as usize].push(k);
    }

    for d in (2..=max_d).rev() {
        let limit = 1u128 << d;
        let current = std::mem::take(&mut by_depth[d]);
        for key in current {
            if !leaf_set.contains(&key) {
                continue;
            }
            let (kd, gx, gy) = key;
            let neighbors: [(u8, Option<(u128, u128)>); 4] = [
                (0, gx.checked_sub(1).map(|nx| (nx, gy))),
                (1, (gx + 1 < limit).then_some((gx + 1, gy))),
                (2, gy.checked_sub(1).map(|ny| (gx, ny))),
                (3, (gy + 1 < limit).then_some((gx, gy + 1))),
            ];
            for (dir, opt) in neighbors {
                let Some((ngx, ngy)) = opt else { continue };
                let mut found_ad: Option<u32> = None;
                for ad in (0..=kd - 2).rev() {
                    let shift = kd - ad;
                    if leaf_set.contains(&(ad, ngx >> shift, ngy >> shift)) {
                        found_ad = Some(ad);
                        break;
                    }
                }
                let Some(mut ad) = found_ad else { continue };
                if !edge_crosses_u(frame, key, dir, features) {
                    continue;
                }
                while ad <= kd - 2 {
                    let shift = kd - ad;
                    let coarse = (ad, ngx >> shift, ngy >> shift);
                    if !leaf_set.remove(&coarse) {
                        break;
                    }
                    let cd = ad + 1;
                    for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                        let (cx, cy) = ((coarse.1 << 1) | ix, (coarse.2 << 1) | iy);
                        if frame.overlaps_u(cd, cx, cy, features) {
                            charge_nodes(allocated, 1, features)?;
                            let child = (cd, cx, cy);
                            leaf_set.insert(child);
                            by_depth[cd as usize].push(child);
                        }
                    }
                    ad = cd;
                }
            }
        }
    }

    let mut out: Vec<QtKey> = leaf_set.into_iter().collect();
    out.sort_unstable();
    Ok(out)
}

fn collect_odd_pin_flanks(
    leaves: &[LeafBox],
    space: &CoordSpace,
    features: &PieceFeatures,
) -> (Vec<LineKey>, Vec<LineKey>) {
    let mut x_flanks = Vec::new();
    let mut y_flanks = Vec::new();
    if features.pins.is_empty() {
        return (x_flanks, y_flanks);
    }
    let mut hit = Vec::new();
    for &leaf in leaves {
        hit.clear();
        match leaf {
            LeafBox::Exact([qx0, qy0, qx1, qy1]) => {
                let sh = space.scale_shift.expect("exact scale");
                features
                    .pin_bvh
                    .collect_in_closed_scaled(qx0, qy0, qx1, qy1, sh - 1, &mut hit);
                if !hit.is_empty() {
                    x_flanks.push(LineKey::Exact(ExactCoord::from_scaled(qx0, sh)));
                    x_flanks.push(LineKey::Exact(ExactCoord::from_scaled(qx1, sh)));
                    y_flanks.push(LineKey::Exact(ExactCoord::from_scaled(qy0, sh)));
                    y_flanks.push(LineKey::Exact(ExactCoord::from_scaled(qy1, sh)));
                }
            }
            LeafBox::Float(q) => {
                features
                    .pin_bvh
                    .collect_in_closed_f64(&q, true, space, &mut hit);
                if !hit.is_empty() {
                    x_flanks.push(LineKey::from_f64(q[0]));
                    x_flanks.push(LineKey::from_f64(q[2]));
                    y_flanks.push(LineKey::from_f64(q[1]));
                    y_flanks.push(LineKey::from_f64(q[3]));
                }
            }
        }
    }
    x_flanks.sort_unstable();
    x_flanks.dedup();
    y_flanks.sort_unstable();
    y_flanks.dedup();
    (x_flanks, y_flanks)
}

fn rescale_exact_leaf_box(b: &mut LeafBox, old_space: CoordSpace, new_sh: Option<u32>) {
    let LeafBox::Exact([ax0, ay0, ax1, ay1]) = *b else {
        return;
    };
    if new_sh.is_some() {
        *b = LeafBox::Exact([ax0 << 1, ay0 << 1, ax1 << 1, ay1 << 1]);
    } else {
        let sh = old_space.scale_shift.expect("exact scale");
        let to_cf = |v: i128, along_x: bool| -> f64 {
            let span = if along_x {
                old_space.width
            } else {
                old_space.height
            };
            let num = 2 * v - (span << sh);
            python_format::true_divide_wide(num, 2i128 << sh)
        };
        *b = LeafBox::Float([
            to_cf(ax0, true),
            to_cf(ay0, false),
            to_cf(ax1, true),
            to_cf(ay1, false),
        ]);
    }
}

fn advance_scale_if_odd(b: LeafBox, space: &mut CoordSpace) -> Option<(CoordSpace, Option<u32>)> {
    let LeafBox::Exact([x0, y0, x1, y1]) = b else {
        return None;
    };
    let w = x1 - x0;
    let h = y1 - y0;
    let split_x = w >= h;
    let split_y = h >= w;
    if (!split_x || w % 2 == 0) && (!split_y || h % 2 == 0) {
        return None;
    }
    let old_space = *space;
    let sh = old_space.scale_shift.expect("exact scale");
    let new_sh = sh + 1;
    let max_span = old_space.width.max(old_space.height);
    let can_scale = new_sh <= MAX_EXACT_FRAC_BITS + 2
        && max_span
            .checked_shl(new_sh)
            .is_some_and(|v| v <= MAX_EXACT_SCALED_MAG);
    space.scale_shift = can_scale.then_some(new_sh);
    Some((old_space, space.scale_shift))
}

fn ensure_even_span(boxes: &mut [LeafBox], space: &mut CoordSpace, target_idx: usize) {
    if let Some((old_space, new_sh)) = advance_scale_if_odd(boxes[target_idx], space) {
        for b in boxes.iter_mut() {
            rescale_exact_leaf_box(b, old_space, new_sh);
        }
    }
}

fn ensure_even_span_slots(
    slots: &mut [Option<LeafBox>],
    space: &mut CoordSpace,
    target_idx: usize,
) {
    let Some(target) = slots[target_idx] else {
        return;
    };
    if let Some((old_space, new_sh)) = advance_scale_if_odd(target, space) {
        for b in slots.iter_mut().flatten() {
            rescale_exact_leaf_box(b, old_space, new_sh);
        }
    }
}

fn symmetric_split_box(b: LeafBox) -> Vec<LeafBox> {
    match b {
        LeafBox::Exact([x0, y0, x1, y1]) => {
            let w = x1 - x0;
            let h = y1 - y0;
            match w.cmp(&h) {
                std::cmp::Ordering::Greater => {
                    let xm = x0 + (w >> 1);
                    vec![
                        LeafBox::Exact([x0, y0, xm, y1]),
                        LeafBox::Exact([xm, y0, x1, y1]),
                    ]
                }
                std::cmp::Ordering::Less => {
                    let ym = y0 + (h >> 1);
                    vec![
                        LeafBox::Exact([x0, y0, x1, ym]),
                        LeafBox::Exact([x0, ym, x1, y1]),
                    ]
                }
                std::cmp::Ordering::Equal => {
                    let xm = x0 + (w >> 1);
                    let ym = y0 + (h >> 1);
                    vec![
                        LeafBox::Exact([x0, y0, xm, ym]),
                        LeafBox::Exact([xm, y0, x1, ym]),
                        LeafBox::Exact([x0, ym, xm, y1]),
                        LeafBox::Exact([xm, ym, x1, y1]),
                    ]
                }
            }
        }
        LeafBox::Float([x0, y0, x1, y1]) => {
            let w = x1 - x0;
            let h = y1 - y0;
            if w > h {
                let xm = (x0 + x1) * 0.5;
                vec![
                    LeafBox::Float([x0, y0, xm, y1]),
                    LeafBox::Float([xm, y0, x1, y1]),
                ]
            } else if h > w {
                let ym = (y0 + y1) * 0.5;
                vec![
                    LeafBox::Float([x0, y0, x1, ym]),
                    LeafBox::Float([x0, ym, x1, y1]),
                ]
            } else {
                let xm = (x0 + x1) * 0.5;
                let ym = (y0 + y1) * 0.5;
                vec![
                    LeafBox::Float([x0, y0, xm, ym]),
                    LeafBox::Float([xm, y0, x1, ym]),
                    LeafBox::Float([x0, ym, xm, y1]),
                    LeafBox::Float([xm, ym, x1, y1]),
                ]
            }
        }
    }
}

fn box_can_subdivide(b: LeafBox, space: &CoordSpace) -> bool {
    match b {
        LeafBox::Exact([x0, y0, x1, y1]) => {
            let sh = space.scale_shift.expect("exact scale");
            let max_s = (x1 - x0).max(y1 - y0);
            // Guaranteed separated once span < 0.5 nm (`1 << (sh - 1)`).
            max_s >= (1i128 << (sh - 1))
        }
        LeafBox::Float([x0, y0, x1, y1]) => (x1 - x0).max(y1 - y0) >= 0.5,
    }
}

fn check_no_size_live_cells(
    live: usize,
    most: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if live > most {
        return Err(MeshError::Memory(MeshMemoryError::Cells {
            most,
            counted: live as f64,
            leaves: live,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }));
    }
    Ok(())
}

fn bisect_no_size_multi_pins(
    mut boxes: Vec<LeafBox>,
    space: &mut CoordSpace,
    features: &PieceFeatures,
    most: usize,
    allocated: &mut usize,
) -> Result<Vec<LeafBox>, MeshError> {
    if features.pins.len() < 2 {
        return Ok(boxes);
    }
    let mut hit = Vec::new();
    loop {
        let mut to_split: Vec<usize> = Vec::new();
        for (idx, &b) in boxes.iter().enumerate() {
            if !box_can_subdivide(b, space) {
                continue;
            }
            hit.clear();
            match b {
                LeafBox::Exact([x0, y0, x1, y1]) => {
                    let sh = space.scale_shift.expect("exact scale");
                    features
                        .pin_bvh
                        .collect_in_closed_scaled(x0, y0, x1, y1, sh - 1, &mut hit);
                }
                LeafBox::Float(q) => {
                    features
                        .pin_bvh
                        .collect_in_closed_f64(&q, true, space, &mut hit);
                }
            }
            if hit.len() >= 2 {
                to_split.push(idx);
            }
        }
        if to_split.is_empty() {
            return Ok(boxes);
        }
        for &idx in &to_split {
            ensure_even_span(&mut boxes, space, idx);
        }
        let split_set: HashSet<usize> = to_split.into_iter().collect();
        let mut live = boxes.len();
        let mut next_boxes = Vec::with_capacity(boxes.len() + split_set.len() * 3);
        for (idx, b) in boxes.into_iter().enumerate() {
            if split_set.contains(&idx) {
                let kids = symmetric_split_box(b);
                live = live - 1 + kids.len();
                check_no_size_live_cells(live, most, features)?;
                charge_nodes(allocated, kids.len(), features)?;
                next_boxes.extend(kids);
            } else {
                next_boxes.push(b);
            }
        }
        boxes = next_boxes;
    }
}

#[allow(clippy::too_many_arguments)]
fn split_marked_no_size_slots(
    slots: &mut Vec<Option<LeafBox>>,
    space: &mut CoordSpace,
    marked: &BTreeSet<usize>,
    face_boxes: &mut HashMap<usize, Vec<usize>>,
    box_faces: &mut HashMap<usize, Vec<usize>>,
    features: &PieceFeatures,
    most: usize,
    live_boxes: &mut usize,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<(), MeshError> {
    for &idx in marked {
        ensure_even_span_slots(slots, space, idx);
    }
    let mut replacement: HashMap<usize, Vec<usize>> = HashMap::with_capacity(marked.len());
    let mut affected_faces: BTreeSet<usize> = BTreeSet::new();
    for &idx in marked {
        let Some(b) = slots[idx].take() else {
            continue;
        };
        if let Some(fids) = box_faces.remove(&idx) {
            affected_faces.extend(fids);
        }
        let kids = symmetric_split_box(b);
        *live_boxes = *live_boxes - 1 + kids.len();
        check_no_size_live_cells(*live_boxes, most, features)?;
        charge_nodes(allocated, kids.len(), features)?;
        let mut child_ids = Vec::with_capacity(kids.len());
        for kb in kids {
            let cid = slots.len();
            slots.push(Some(kb));
            child_ids.push(cid);
        }
        replacement.insert(idx, child_ids);
    }
    for fi in affected_faces {
        let face = features.raw_faces[fi];
        let Some(touching) = face_boxes.get_mut(&fi) else {
            continue;
        };
        charge_isolation_work(work_left, touching.len().max(1), features)?;
        let mut next_t = Vec::with_capacity(touching.len());
        for &idx in touching.iter() {
            if let Some(cids) = replacement.get(&idx) {
                for &cid in cids {
                    let kb = slots[cid].expect("new child slot");
                    if leaf_overlaps_face_and_u(kb, face, space, features, work_left)? {
                        next_t.push(cid);
                        box_faces.entry(cid).or_default().push(fi);
                    }
                }
            } else {
                next_t.push(idx);
            }
        }
        *touching = next_t;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn isolate_no_size_pin_faces(
    boxes: Vec<LeafBox>,
    space: &mut CoordSpace,
    features: &PieceFeatures,
    h_fine: f64,
    aspect: f64,
    most: usize,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<Vec<LeafBox>, MeshError> {
    if features.pins.is_empty() || features.raw_faces.is_empty() {
        return Ok(boxes);
    }
    let pairs = collect_pin_face_pairs(features, work_left)?;
    if pairs.is_empty() {
        return Ok(boxes);
    }
    let mut active_faces: Vec<usize> = pairs.iter().map(|&(_, fi)| fi).collect();
    active_faces.sort_unstable();
    active_faces.dedup();
    let active_face_bvh = LocalRectBvh::build(
        active_faces
            .iter()
            .map(|&fi| features.raw_faces[fi])
            .collect(),
    );
    let mut face_boxes: HashMap<usize, Vec<usize>> =
        active_faces.iter().map(|&fi| (fi, Vec::new())).collect();
    let mut box_faces: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut hit: Vec<usize> = Vec::new();
    for (idx, &b) in boxes.iter().enumerate() {
        collect_box_overlapping_faces(b, space, &active_face_bvh, &mut hit, work_left, features)?;
        for &local_i in &hit {
            let fi = active_faces[local_i];
            if leaf_overlaps_face_and_u(b, features.raw_faces[fi], space, features, work_left)? {
                face_boxes.get_mut(&fi).expect("active face").push(idx);
                box_faces.entry(idx).or_default().push(fi);
            }
        }
    }

    let mut live_boxes = boxes.len();
    let mut slots: Vec<Option<LeafBox>> = boxes.into_iter().map(Some).collect();
    let mut active_pairs = pairs;
    loop {
        let mut marked: BTreeSet<usize> = BTreeSet::new();
        let mut next_pairs = Vec::with_capacity(active_pairs.len());
        for &(pin, fi) in &active_pairs {
            let face = features.raw_faces[fi];
            let touching = &face_boxes[&fi];
            charge_isolation_work(work_left, touching.len().max(1), features)?;
            if touching.is_empty()
                || !touching
                    .iter()
                    .all(|&i| leaf_closed_contains_pin(slots[i].expect("live slot"), pin, space))
            {
                continue;
            }
            let mut has_unshorted = false;
            for &i in touching {
                if leaf_has_unshorted_cell_for_face(
                    slots[i].expect("live slot"),
                    space,
                    features,
                    face,
                    pin,
                    h_fine,
                    aspect,
                    false,
                    work_left,
                )? {
                    has_unshorted = true;
                    break;
                }
            }
            if has_unshorted {
                continue;
            }
            let mut any_splittable = false;
            for &i in touching {
                if box_can_subdivide(slots[i].expect("live slot"), space) {
                    marked.insert(i);
                    any_splittable = true;
                }
            }
            if any_splittable {
                next_pairs.push((pin, fi));
            }
        }
        if marked.is_empty() {
            return Ok(slots.into_iter().flatten().collect());
        }
        split_marked_no_size_slots(
            &mut slots,
            space,
            &marked,
            &mut face_boxes,
            &mut box_faces,
            features,
            most,
            &mut live_boxes,
            allocated,
            work_left,
        )?;
        active_pairs = next_pairs;
    }
}

fn build_no_size_refinement(
    features: &PieceFeatures,
    h_fine: f64,
    aspect: f64,
    most: usize,
    isolation_work_left: &mut usize,
) -> Result<BuiltQuadtree, MeshError> {
    let w = i128::from(features.bound.x1) - i128::from(features.bound.x0);
    let h = i128::from(features.bound.y1) - i128::from(features.bound.y0);
    let mut space = if w
        .max(h)
        .checked_shl(2)
        .is_some_and(|v| v <= MAX_EXACT_SCALED_MAG)
    {
        CoordSpace::new_exact(features.bound, 2)
    } else {
        CoordSpace::new_float(features.bound)
    };
    let boxes = initial_no_size_subrects(&space, features, most, isolation_work_left)?;
    let mut allocated = boxes.len();
    let boxes = bisect_no_size_multi_pins(boxes, &mut space, features, most, &mut allocated)?;
    let boxes = isolate_no_size_pin_faces(
        boxes,
        &mut space,
        features,
        h_fine,
        aspect,
        most,
        &mut allocated,
        isolation_work_left,
    )?;
    let (odd_pin_x_flanks, odd_pin_y_flanks) = collect_odd_pin_flanks(&boxes, &space, features);
    Ok(BuiltQuadtree {
        space,
        leaves: boxes,
        use_sliver_floor: false,
        h_fine,
        aspect,
        odd_pin_x_flanks,
        odd_pin_y_flanks,
    })
}

/// Builds the locally refined, width-adaptive, 2:1-balanced quadtree (or the
/// no-size-refinement decomposition when `h_fine < 0.0` or `h_fine` is
/// infinite) for one connected piece.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_quadtree(
    union: &PieceUnion,
    features: &PieceFeatures,
    h_fine: f64,
    aspect: f64,
    most: usize,
    coarse_log2: u8,
    anchor: Option<RootAnchorOverride>,
) -> Result<BuiltQuadtree, MeshError> {
    let mut work_left = MOST_QUADTREE_NODES;
    build_quadtree_with_isolation_work(
        union,
        features,
        h_fine,
        aspect,
        most,
        coarse_log2,
        anchor,
        &mut work_left,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_quadtree_with_isolation_work(
    union: &PieceUnion,
    features: &PieceFeatures,
    h_fine: f64,
    aspect: f64,
    most: usize,
    coarse_log2: u8,
    anchor: Option<RootAnchorOverride>,
    isolation_work_left: &mut usize,
) -> Result<BuiltQuadtree, MeshError> {
    let w = i128::from(union.bound.x1) - i128::from(union.bound.x0);
    let h = i128::from(union.bound.y1) - i128::from(union.bound.y0);
    let max_span = w.max(h);
    validate_size_and_aspect(max_span, h_fine, aspect).map_err(MeshError::Raised)?;

    if h_fine < 0.0 || h_fine.is_infinite() {
        return build_no_size_refinement(features, h_fine, aspect, most, isolation_work_left);
    }

    let lb = strip_cell_lower_bound(union, h_fine, coarse_log2);
    if lb > most as f64 {
        return Err(MeshError::Memory(MeshMemoryError::Cells {
            most,
            counted: lb,
            leaves: 0,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        }));
    }

    let mut frame =
        QuadtreeFrame::new(union.bound, h_fine, coarse_log2, anchor).map_err(MeshError::Raised)?;
    let mut allocated = 0usize;
    let leaves = top_down_leaves(&frame, features, &mut allocated)?;
    let leaves = refine_pin_exit_leaves(&mut frame, leaves, features, &mut allocated)?;
    let leaves = bisect_multi_pin_leaves(&mut frame, leaves, features, &mut allocated)?;
    let leaves = isolate_pin_faces_quadtree(
        &mut frame,
        leaves,
        features,
        aspect,
        &mut allocated,
        isolation_work_left,
    )?;
    let leaves = balance_2_to_1(&frame, leaves, features, &mut allocated)?;

    let leaf_boxes: Vec<LeafBox> = leaves
        .into_iter()
        .map(|(d, gx, gy)| frame.leaf_box(d, gx, gy))
        .collect();
    let (odd_pin_x_flanks, odd_pin_y_flanks) =
        collect_odd_pin_flanks(&leaf_boxes, &frame.space, features);

    Ok(BuiltQuadtree {
        space: frame.space,
        leaves: leaf_boxes,
        use_sliver_floor: true,
        h_fine,
        aspect,
        odd_pin_x_flanks,
        odd_pin_y_flanks,
    })
}

#[cfg(test)]
#[path = "quadtree_tests.rs"]
mod tests;
