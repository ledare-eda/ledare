// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Piece-anchored, sparse, width-adaptive, 2:1-balanced quadtree refinement
//! in exact scaled `i128` dyadic coordinates (with fixed physical halos,
//! multi-pin bisection, synchronous-snapshot pin-`Face` isolation, and
//! orientation-symmetric no-size-refinement splitting).

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::Rect;

use super::clip::{initial_no_size_subrects, leaf_has_unshorted_cell_for_face};
use super::coords::{
    CoordSpace, Dyadic, ExactCoord, LineKey, MAX_EXACT_FRAC_BITS, MAX_EXACT_SCALED_MAG,
};
use super::strip_bvh::{
    BoundaryBvh, BoundaryIndexLimit, LocalIRect, LocalRectBvh, MOST_BOUNDARY_INDEX_ENTRIES,
    Point2dBvh, StripBvh, sort_step_cost,
};
use super::union_sweep::{BoundarySegment, PieceUnion};
use super::{MeshError, MeshMemoryError};
use crate::Raised;
use crate::exact::{S384, U384, symmetric_bvh_build_steps};

/// Local metal width factor: a node of side `H > h_fine` refines whenever
/// `w_local(Q) < W_FACTOR * H`.
pub(crate) const W_FACTOR: i128 = 4;

/// Coarse-to-fine quadtree size ratio exponent (`h_coarse = h_fine * 2^K`).
pub(crate) const QUADTREE_COARSE_LOG2: u8 = 3;

/// Hard pre-allocation cap on quadtree nodes visited/allocated for one piece.
pub const MOST_QUADTREE_NODES: usize = 1 << 25;

/// Maximum work budget for piece feature preparation (strip, concave, pin, and
/// boundary range-index construction).
pub(crate) const MOST_FEATURE_WORK: usize = 1 << 29;

/// Optional test override shifting the piece-local quadtree root anchor in
/// exact quarter-nanometre steps for isolated discretization anchor-shift
/// sweeps without altering geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootAnchorOverride {
    /// Piece-local X root shift in quarter-nanometres (`shift_nm = shift_x_qnm / 4`).
    pub shift_x_qnm: i64,
    /// Piece-local Y root shift in quarter-nanometres (`shift_nm = shift_y_qnm / 4`).
    pub shift_y_qnm: i64,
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
    pub(super) fn empty(bound: Rect, shapes_count: usize, cuts_count: usize) -> Self {
        Self {
            bound,
            h_bvh: StripBvh::default(),
            v_bvh: StripBvh::default(),
            v_clip_edges: BoundaryBvh::default(),
            h_clip_edges: BoundaryBvh::default(),
            cut_left_edges: BoundaryBvh::default(),
            cut_right_edges: BoundaryBvh::default(),
            cut_bottom_edges: BoundaryBvh::default(),
            cut_top_edges: BoundaryBvh::default(),
            v_face_edges: BoundaryBvh::default(),
            h_face_edges: BoundaryBvh::default(),
            raw_faces: Vec::new(),
            concave_bvh: Point2dBvh::default(),
            pin_bvh: Point2dBvh::default(),
            pins: Vec::new(),
            x_crit_int: Vec::new(),
            y_crit_int: Vec::new(),
            shapes_count,
            cuts_count,
        }
    }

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
}

/// One final leaf box handed to leaf clipping, in exact `2^-scale_shift`
/// piece-local scaled units relative to `origin`.
pub(crate) type LeafBox = [i128; 4];

/// Output of quadtree refinement (or the no-size-refinement path).
pub(crate) struct BuiltQuadtree {
    pub(crate) space: CoordSpace,
    pub(crate) leaves: Vec<LeafBox>,
    pub(crate) h_fine: Option<Dyadic>,
    pub(crate) aspect: f64,
    pub(crate) odd_pin_x_flanks: Vec<LineKey>,
    pub(crate) odd_pin_y_flanks: Vec<LineKey>,
}

/// Size-adaptive target level `0 <= lvl <= max_k` satisfying
/// `W_FACTOR * h_fine * 2^lvl <= min_dim_nm`.
pub(crate) fn adaptive_target_level(min_dim_nm: i128, dyadic: Dyadic, max_k: u8) -> u8 {
    let rhs = S384::from_i128(min_dim_nm).mul(S384::from_i128(1i128 << dyadic.m));
    let mut best = 0u8;
    for lvl in 1..=max_k {
        let lhs = S384::from_i128(W_FACTOR)
            .mul(S384::from_i128(dyadic.k))
            .mul(S384::from_u64(1u64 << lvl));
        if lhs <= rhs {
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

fn feature_clamp_window(
    bound: Rect,
    h_fine: Option<Dyadic>,
    max_k: u8,
) -> (i128, i128, i128, i128) {
    let w = i128::from(bound.x1) - i128::from(bound.x0);
    let h = i128::from(bound.y1) - i128::from(bound.y0);
    let max_span = w.max(h);
    let pad_h = match h_fine {
        Some(d) => d.ceil_scaled_pow2(u32::from(max_k)).saturating_mul(4),
        None => 0,
    };
    let pad = max_span.max(pad_h).saturating_add(4);
    (-pad, w.saturating_add(pad), -pad, h.saturating_add(pad))
}

#[allow(clippy::too_many_arguments)]
fn feature_budget_err(bound: Rect, shapes_count: usize, cuts_count: usize) -> MeshError {
    MeshError::Memory(MeshMemoryError::FeatureWork {
        bound,
        shapes: shapes_count,
        cuts: cuts_count,
    })
}

fn boundary_slots_err(bound: Rect, shapes_count: usize, cuts_count: usize) -> MeshError {
    MeshError::Memory(MeshMemoryError::BoundaryIndexSlots {
        bound,
        shapes: shapes_count,
        cuts: cuts_count,
    })
}

fn map_boundary_index_err(
    limit: BoundaryIndexLimit,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> MeshError {
    match limit {
        BoundaryIndexLimit::Slots => boundary_slots_err(bound, shapes_count, cuts_count),
        BoundaryIndexLimit::Work => feature_budget_err(bound, shapes_count, cuts_count),
    }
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
    h_fine: Option<Dyadic>,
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
    if rects.len() > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= rects.len();
    let mut unique: Vec<LocalIRect> = rects
        .iter()
        .filter(|r| r.overlaps(&bound))
        .map(|r| LocalIRect::from_world(r, origin))
        .collect();
    let sort_cost = sort_step_cost(unique.len());
    if sort_cost > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= sort_cost;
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
        let lvl = match h_fine {
            Some(d) => adaptive_target_level(min_dim, d, coarse_log2),
            None => 0,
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

fn charge_feature_work(
    work_left: &mut usize,
    amount: usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<(), MeshError> {
    if amount > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= amount;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_clip_boundaries(
    v_edges: &[BoundarySegment],
    h_edges: &[BoundarySegment],
    cut_entries: &[(LocalIRect, u8)],
    face_entries: &[(LocalIRect, u8)],
    origin: (i64, i64),
    slots_left: &mut usize,
    work_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<(BoundaryBvh, BoundaryBvh), MeshError> {
    let extra = (cut_entries.len().saturating_add(face_entries.len())).saturating_mul(2);
    let nv = v_edges.len().saturating_add(extra);
    let nh = h_edges.len().saturating_add(extra);
    let prep_work = nv
        .saturating_add(nh)
        .saturating_add(sort_step_cost(nv))
        .saturating_add(sort_step_cost(nh));
    charge_feature_work(work_left, prep_work, bound, shapes_count, cuts_count)?;
    let mut v_segs = Vec::with_capacity(nv);
    let mut h_segs = Vec::with_capacity(nh);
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
    let map_err = |limit| map_boundary_index_err(limit, bound, shapes_count, cuts_count);
    BoundaryBvh::build_merged_pair_budgeted(v_segs, h_segs, slots_left, work_left).map_err(map_err)
}

fn build_face_edge_bvhs(
    face_entries: &[(LocalIRect, u8)],
    slots_left: &mut usize,
    work_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<(BoundaryBvh, BoundaryBvh), MeshError> {
    let nf2 = face_entries.len().saturating_mul(2);
    let prep_work = nf2
        .saturating_mul(2)
        .saturating_add(sort_step_cost(nf2).saturating_mul(2));
    charge_feature_work(work_left, prep_work, bound, shapes_count, cuts_count)?;
    let mut v_segs = Vec::with_capacity(nf2);
    let mut h_segs = Vec::with_capacity(nf2);
    for &(r, lvl) in face_entries {
        v_segs.push((r.x0, r.y0, r.y1, lvl));
        v_segs.push((r.x1, r.y0, r.y1, lvl));
        h_segs.push((r.y0, r.x0, r.x1, lvl));
        h_segs.push((r.y1, r.x0, r.x1, lvl));
    }
    let map_err = |limit| map_boundary_index_err(limit, bound, shapes_count, cuts_count);
    let [v_bvh, h_bvh] = BoundaryBvh::build_merged_with_levels_many_budgeted(
        [v_segs, h_segs],
        slots_left,
        work_left,
    )
    .map_err(map_err)?;
    Ok((v_bvh, h_bvh))
}

fn build_cut_edge_bvhs(
    cut_entries: &[(LocalIRect, u8)],
    slots_left: &mut usize,
    work_left: &mut usize,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
) -> Result<[BoundaryBvh; 4], MeshError> {
    let cap = cut_entries.len();
    let prep_work = cap
        .saturating_mul(4)
        .saturating_add(sort_step_cost(cap).saturating_mul(4));
    charge_feature_work(work_left, prep_work, bound, shapes_count, cuts_count)?;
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
    let map_err = |limit| map_boundary_index_err(limit, bound, shapes_count, cuts_count);
    BoundaryBvh::build_merged_with_levels_many_budgeted(
        [left_segs, right_segs, bottom_segs, top_segs],
        slots_left,
        work_left,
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
    h_fine: Option<Dyadic>,
    coarse_log2: u8,
    shapes_count: usize,
) -> Result<PieceFeatures, MeshError> {
    let mut work_left = MOST_FEATURE_WORK;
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
    if world_pins_doubled.len() > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= world_pins_doubled.len();
    let mut unique_pins: Vec<(i128, i128)> = world_pins_doubled
        .iter()
        .map(|&(x2, y2)| (x2 - 2 * i128::from(origin.0), y2 - 2 * i128::from(origin.1)))
        .filter(|&(dx2, dy2)| 0 <= dx2 && dx2 <= 2 * w && 0 <= dy2 && dy2 <= 2 * h)
        .collect();
    let sort_cost = sort_step_cost(unique_pins.len());
    if sort_cost > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= sort_cost;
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
    work_left: &mut usize,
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
        work_left,
        bound,
        shapes_count,
        cuts_count,
    )?;
    let [cut_left, cut_right, cut_bottom, cut_top] = build_cut_edge_bvhs(
        cut_entries,
        slots_left,
        work_left,
        bound,
        shapes_count,
        cuts_count,
    )?;
    let (v_face, h_face) = build_face_edge_bvhs(
        face_entries,
        slots_left,
        work_left,
        bound,
        shapes_count,
        cuts_count,
    )?;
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

fn charge_feature_setup_work(
    union: &PieceUnion,
    bound: Rect,
    shapes_count: usize,
    cuts_count: usize,
    work_left: &mut usize,
) -> Result<(), MeshError> {
    let concave_count = union.concave.nw_out.len()
        + union.concave.se_out.len()
        + union.concave.sw_out.len()
        + union.concave.ne_out.len();
    let setup_work = symmetric_bvh_build_steps(union.h_strips.len())
        .saturating_add(symmetric_bvh_build_steps(union.v_strips.len()))
        .saturating_add(union.v_edges.len())
        .saturating_add(union.h_edges.len())
        .saturating_add(concave_count)
        .saturating_add(symmetric_bvh_build_steps(concave_count));
    if setup_work > *work_left {
        *work_left = 0;
        return Err(feature_budget_err(bound, shapes_count, cuts_count));
    }
    *work_left -= setup_work;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_piece_features_with_budgets(
    union: &PieceUnion,
    cuts: &[Rect],
    faces: &[Rect],
    world_pins_doubled: &[(i128, i128)],
    h_fine: Option<Dyadic>,
    coarse_log2: u8,
    shapes_count: usize,
    work_left: &mut usize,
    index_slots_left: &mut usize,
) -> Result<PieceFeatures, MeshError> {
    let bound = union.bound;
    let origin = (bound.x0, bound.y0);
    let w = i128::from(bound.x1) - i128::from(bound.x0);
    let h = i128::from(bound.y1) - i128::from(bound.y0);
    let clamp = feature_clamp_window(bound, h_fine, coarse_log2);
    let cuts_count = cuts.len();
    charge_feature_setup_work(union, bound, shapes_count, cuts_count, work_left)?;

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
        coarse_log2,
        &mut x_crit_int,
        &mut y_crit_int,
        None,
        work_left,
        shapes_count,
        cuts_count,
    )?;
    let mut raw_faces = Vec::new();
    let face_entries = collect_feature_rects(
        faces,
        bound,
        origin,
        &h_bvh,
        &v_bvh,
        clamp,
        h_fine,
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
        work_left,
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

    let finalize_work = symmetric_bvh_build_steps(pins.len())
        .saturating_add(x_crit_int.len())
        .saturating_add(y_crit_int.len())
        .saturating_add(sort_step_cost(x_crit_int.len()))
        .saturating_add(sort_step_cost(y_crit_int.len()));
    charge_feature_work(work_left, finalize_work, bound, shapes_count, cuts_count)?;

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

pub(super) fn validate_aspect(aspect: f64) -> Result<(), Raised> {
    if aspect.is_nan() || aspect < 0.0 {
        return Err(Raised::Value(format!("a mesh's aspect of {aspect}")));
    }
    Ok(())
}

/// Outcome of checking the exact `U384` pre-allocation strip-area cell lower
/// bound against the caller's cell cap `most`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StripCellLowerBound {
    /// The lower bound is at most `most`.
    WithinLimit,
    /// The lower bound exceeds `most` and fits in `u64`.
    Exceeds(u64),
    /// The lower bound exceeds `most` and is at least `2^64`.
    ExceedsU64,
}

/// Exact `U384` pre-allocation cell lower bound over `H_strips` and `V_strips`:
/// every cell overlapping a strip `s` has area `<= h_max(w(s))^2`, so
/// `ceil(max(sum_H, sum_V) * 4^m / (k^2 * 4^K)) <= #emitted_cells`.
fn check_strip_cell_lower_bound(
    union: &PieceUnion,
    dyadic: Dyadic,
    coarse_log2: u8,
    most: usize,
) -> StripCellLowerBound {
    let mut sum_h = U384::ZERO;
    for r in &union.h_strips {
        let wx = (i128::from(r.x1) - i128::from(r.x0)) as u128;
        let dy = (i128::from(r.y1) - i128::from(r.y0)) as u128;
        let lvl = adaptive_target_level(wx as i128, dyadic, coarse_log2);
        let area = U384::from_u128(wx).mul(U384::from_u128(dy));
        sum_h = sum_h.add(area.shl(2 * u32::from(coarse_log2 - lvl)));
    }
    let mut sum_v = U384::ZERO;
    for r in &union.v_strips {
        let dx = (i128::from(r.x1) - i128::from(r.x0)) as u128;
        let wy = (i128::from(r.y1) - i128::from(r.y0)) as u128;
        let lvl = adaptive_target_level(wy as i128, dyadic, coarse_log2);
        let area = U384::from_u128(dx).mul(U384::from_u128(wy));
        sum_v = sum_v.add(area.shl(2 * u32::from(coarse_log2 - lvl)));
    }
    let max_sum = sum_h.max(sum_v);
    let lhs = max_sum.shl(2 * dyadic.m);
    let k = U384::from_u128(dyadic.k as u128);
    let den = k.mul(k).shl(2 * u32::from(coarse_log2));
    let rhs = U384::from_u64(most as u64).mul(den);
    if lhs <= rhs {
        return StripCellLowerBound::WithinLimit;
    }
    match lhs.div_ceil(den).to_u64() {
        Some(n) => StripCellLowerBound::Exceeds(n),
        None => StripCellLowerBound::ExceedsU64,
    }
}

/// Exact scaled-`i128` root coordinate frame for a dyadic `h_fine`, reusing
/// trailing zeros of `side_s` as `p_max` grows and rescaling on demand.
#[derive(Clone, Debug)]
struct QuadtreeFrame {
    space: CoordSpace,
    root_depth: u32,
    coarse_log2: u8,
    dyadic: Dyadic,
    p_max: u32,
    p_bound: u32,
    h_fine_s: i128,
    side_s: i128,
    rx0_s: i128,
    ry0_s: i128,
}

fn root_depth_exact(
    w: i128,
    h: i128,
    d: Dyadic,
    coarse_log2: u8,
    shift_x_qnm: i64,
    shift_y_qnm: i64,
    pad_coarse: bool,
) -> Option<u32> {
    let req_x_qnm = (w as u128)
        .checked_mul(4)?
        .checked_add(u128::from(shift_x_qnm.unsigned_abs()).checked_mul(2)?)?;
    let req_y_qnm = (h as u128)
        .checked_mul(4)?
        .checked_add(u128::from(shift_y_qnm.unsigned_abs()).checked_mul(2)?)?;
    let base_qnm = req_x_qnm.max(req_y_qnm);
    let scale_m = S384::from_i128(1i128 << d.m);
    let req_shift = S384::from_i128(i128::try_from(base_qnm).ok()?).mul(scale_m);
    let k4 = S384::from_i128(d.k.checked_mul(4)?);
    let req = if pad_coarse {
        let max_qnm = (w.max(h) as u128).checked_mul(4)?;
        let base_pad = S384::from_i128(i128::try_from(max_qnm).ok()?).mul(scale_m);
        let extra = k4.mul(S384::from_u64(1u64 << (coarse_log2 + 1)));
        let padded = base_pad.add(extra);
        if padded > req_shift {
            padded
        } else {
            req_shift
        }
    } else {
        req_shift
    };
    let mut k_pow = k4;
    for depth in 0..=62u32 {
        if k_pow >= req {
            return Some(depth);
        }
        k_pow = k_pow.add(k_pow);
    }
    None
}

impl QuadtreeFrame {
    fn new(
        bound: Rect,
        d: Dyadic,
        coarse_log2: u8,
        anchor: Option<RootAnchorOverride>,
    ) -> Result<Self, Raised> {
        let overflow = || {
            Raised::Overflow("a mesh's root coordinate frame exceeds exact headroom".to_string())
        };
        let w = i128::from(bound.x1) - i128::from(bound.x0);
        let h = i128::from(bound.y1) - i128::from(bound.y0);
        let max_span = w.max(h);
        let (shift_x_qnm, shift_y_qnm, pad_coarse) = match anchor {
            Some(a) => (a.shift_x_qnm, a.shift_y_qnm, a.pad_coarse),
            None => (0, 0, false),
        };
        if d.m > MAX_EXACT_FRAC_BITS {
            return Err(overflow());
        }
        let root_depth =
            root_depth_exact(w, h, d, coarse_log2, shift_x_qnm, shift_y_qnm, pad_coarse)
                .ok_or_else(overflow)?;
        let sh = d.m + 2;
        let sx = i128::from(shift_x_qnm)
            .checked_shl(sh - 2)
            .ok_or_else(overflow)?;
        let sy = i128::from(shift_y_qnm)
            .checked_shl(sh - 2)
            .ok_or_else(overflow)?;
        let h_fine_s = d.k.checked_shl(2).ok_or_else(overflow)?;
        let side_s = h_fine_s.checked_shl(root_depth).ok_or_else(overflow)?;
        let cx_s = w.checked_shl(sh - 1).ok_or_else(overflow)?;
        let cy_s = h.checked_shl(sh - 1).ok_or_else(overflow)?;
        let span_s = max_span.checked_shl(sh).ok_or_else(overflow)?;
        let rx0_s = cx_s
            .checked_sub(side_s >> 1)
            .and_then(|v| v.checked_add(sx))
            .ok_or_else(overflow)?;
        let ry0_s = cy_s
            .checked_sub(side_s >> 1)
            .and_then(|v| v.checked_add(sy))
            .ok_or_else(overflow)?;
        let rx1_s = rx0_s.checked_add(side_s).ok_or_else(overflow)?;
        let ry1_s = ry0_s.checked_add(side_s).ok_or_else(overflow)?;
        let max_mag = rx0_s
            .unsigned_abs()
            .max(rx1_s.unsigned_abs())
            .max(ry0_s.unsigned_abs())
            .max(ry1_s.unsigned_abs())
            .max(span_s.unsigned_abs());
        if max_mag > (MAX_EXACT_SCALED_MAG as u128) {
            return Err(overflow());
        }
        let w_s = w.checked_shl(sh).ok_or_else(overflow)?;
        let h_s = h.checked_shl(sh).ok_or_else(overflow)?;
        debug_assert!(rx0_s <= 0 && rx1_s >= w_s && ry0_s <= 0 && ry1_s >= h_s);
        Ok(Self {
            space: CoordSpace::new_exact(bound, sh),
            root_depth,
            coarse_log2,
            dyadic: d,
            p_max: 0,
            p_bound: d.p_bound(),
            h_fine_s,
            side_s,
            rx0_s,
            ry0_s,
        })
    }

    /// Ensures coordinates at `depth` (including its midpoint) remain exact
    /// multiples of 4 in scaled `i128`, reusing trailing zeros of `side_s`
    /// before shifting `scale_shift` up and refusing with `Overflow` if exact
    /// headroom is exceeded.
    fn ensure_depth(&mut self, depth: u32) -> Result<(), Raised> {
        if depth <= self.root_depth + self.p_max {
            return Ok(());
        }
        if depth >= 120 {
            return Err(Raised::Overflow(
                "a mesh's refinement depth exceeds exact coordinate headroom".to_string(),
            ));
        }
        let need_p = depth - self.root_depth;
        let need_tz = depth + 2;
        let have_tz = self.side_s.trailing_zeros();
        if need_tz <= have_tz {
            self.p_max = need_p;
            return Ok(());
        }
        let delta = need_tz - have_tz;
        let new_sh = self.space.scale_shift + delta;
        let span_ok = new_sh <= MAX_EXACT_FRAC_BITS + 2
            && self
                .space
                .width
                .max(self.space.height)
                .checked_shl(new_sh)
                .is_some_and(|v| v <= MAX_EXACT_SCALED_MAG);
        let shifted = (|| {
            let h_fine_s = self.h_fine_s.checked_shl(delta)?;
            let side_s = self.side_s.checked_shl(delta)?;
            let rx0_s = self.rx0_s.checked_shl(delta)?;
            let ry0_s = self.ry0_s.checked_shl(delta)?;
            let rx1_s = rx0_s.checked_add(side_s)?;
            let ry1_s = ry0_s.checked_add(side_s)?;
            let max_mag = rx0_s
                .unsigned_abs()
                .max(rx1_s.unsigned_abs())
                .max(ry0_s.unsigned_abs())
                .max(ry1_s.unsigned_abs());
            (max_mag <= MAX_EXACT_SCALED_MAG as u128).then_some((h_fine_s, side_s, rx0_s, ry0_s))
        })();
        let Some((h_fine_s, side_s, rx0_s, ry0_s)) = shifted.filter(|_| span_ok) else {
            return Err(Raised::Overflow(
                "a mesh's refined coordinates exceed exact headroom".to_string(),
            ));
        };
        self.p_max = need_p;
        self.h_fine_s = h_fine_s;
        self.side_s = side_s;
        self.rx0_s = rx0_s;
        self.ry0_s = ry0_s;
        self.space.scale_shift = new_sh;
        Ok(())
    }

    fn leaf_box(&self, depth: u32, gx: u128, gy: u128) -> LeafBox {
        let h_s = self.side_s >> depth;
        let qx0 = self.rx0_s + (gx as i128) * h_s;
        let qy0 = self.ry0_s + (gy as i128) * h_s;
        [qx0, qy0, qx0 + h_s, qy0 + h_s]
    }

    fn overlaps_u(
        &self,
        depth: u32,
        gx: u128,
        gy: u128,
        features: &PieceFeatures,
        work_left: &mut usize,
    ) -> Result<bool, MeshError> {
        let [qx0, qy0, qx1, qy1] = self.leaf_box(depth, gx, gy);
        let sh = self.space.scale_shift;
        let budget_err = |()| refinement_work_err(features);
        match features.h_bvh.len().cmp(&features.v_bvh.len()) {
            std::cmp::Ordering::Greater => features
                .v_bvh
                .overlaps_scaled_budgeted(qx0, qy0, qx1, qy1, sh, work_left)
                .map_err(budget_err),
            std::cmp::Ordering::Less => features
                .h_bvh
                .overlaps_scaled_budgeted(qx0, qy0, qx1, qy1, sh, work_left)
                .map_err(budget_err),
            std::cmp::Ordering::Equal => {
                let h_hit = features
                    .h_bvh
                    .overlaps_scaled_budgeted(qx0, qy0, qx1, qy1, sh, work_left)
                    .map_err(budget_err)?;
                let v_hit = features
                    .v_bvh
                    .overlaps_scaled_budgeted(qx0, qy0, qx1, qy1, sh, work_left)
                    .map_err(budget_err)?;
                Ok(h_hit || v_hit)
            }
        }
    }

    fn needs_top_down_refine(
        &self,
        depth: u32,
        gx: u128,
        gy: u128,
        features: &PieceFeatures,
        work_left: &mut usize,
    ) -> Result<bool, MeshError> {
        if depth >= self.root_depth {
            return Ok(false);
        }
        let lvl = self.root_depth - depth;
        if lvl > u32::from(self.coarse_log2) {
            return Ok(true);
        }
        let cur_level = lvl as u8;
        let [qx0, qy0, qx1, qy1] = self.leaf_box(depth, gx, gy);
        let sh = self.space.scale_shift;
        let hf = self.h_fine_s;
        let h_s = qx1 - qx0;
        let budget_err = |()| refinement_work_err(features);
        if features
            .pin_bvh
            .any_in_open_scaled_budgeted(qx0 - hf, qy0 - hf, qx1 + hf, qy1 + hf, sh - 1, work_left)
            .map_err(budget_err)?
        {
            return Ok(true);
        }
        if features
            .concave_bvh
            .any_in_open_scaled_budgeted(qx0 - hf, qy0 - hf, qx1 + hf, qy1 + hf, sh, work_left)
            .map_err(budget_err)?
        {
            return Ok(true);
        }
        let cut_work = features
            .cut_left_edges
            .any_query_work_bound(cur_level)
            .saturating_add(features.cut_right_edges.any_query_work_bound(cur_level))
            .saturating_add(features.cut_bottom_edges.any_query_work_bound(cur_level))
            .saturating_add(features.cut_top_edges.any_query_work_bound(cur_level));
        if cut_work > 0 {
            charge_isolation_work(work_left, cut_work, features)?;
            if features.any_cut_halo_scaled(qx0, qy0, qx1, qy1, cur_level, hf, sh) {
                return Ok(true);
            }
        }
        let face_work = features
            .v_face_edges
            .any_query_work_bound(cur_level)
            .saturating_add(features.h_face_edges.any_query_work_bound(cur_level));
        if face_work > 0 {
            charge_isolation_work(work_left, face_work, features)?;
            if features
                .v_face_edges
                .any_vertical_in_scaled(qx0, qy0, qx1, qy1, cur_level, sh)
                || features
                    .h_face_edges
                    .any_horizontal_in_scaled(qx0, qy0, qx1, qy1, cur_level, sh)
            {
                return Ok(true);
            }
        }
        let w_limit = W_FACTOR * h_s;
        match features.h_bvh.len().cmp(&features.v_bvh.len()) {
            std::cmp::Ordering::Less => {
                if features
                    .h_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)?
                {
                    return Ok(true);
                }
                features
                    .v_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)
            }
            std::cmp::Ordering::Greater => {
                if features
                    .v_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)?
                {
                    return Ok(true);
                }
                features
                    .h_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)
            }
            std::cmp::Ordering::Equal => {
                let h_low = features
                    .h_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)?;
                let v_low = features
                    .v_bvh
                    .has_width_below_scaled_budgeted(qx0, qy0, qx1, qy1, sh, w_limit, work_left)
                    .map_err(budget_err)?;
                Ok(h_low || v_low)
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

fn refinement_work_err(features: &PieceFeatures) -> MeshError {
    MeshError::Memory(MeshMemoryError::RefinementWork {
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
    work_left: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    let mut stack = vec![(0u32, 0u128, 0u128)];
    charge_nodes(allocated, 1, features)?;
    let mut leaves = Vec::new();
    while let Some((d, gx, gy)) = stack.pop() {
        if frame.needs_top_down_refine(d, gx, gy, features, work_left)? {
            let cd = d + 1;
            for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
                if frame.overlaps_u(cd, cx, cy, features, work_left)? {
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
    let [qx0, qy0, qx1, qy1] = leaf;
    let sh = space.scale_shift;
    let px = pin.0 << (sh - 1);
    let py = pin.1 << (sh - 1);
    qx0 <= px && px <= qx1 && qy0 <= py && py <= qy1
}

fn leaf_overlaps_face_and_u(
    leaf: LeafBox,
    face: LocalIRect,
    space: &CoordSpace,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let budget_err = |()| refinement_work_err(features);
    let [qx0, qy0, qx1, qy1] = leaf;
    let sh = space.scale_shift;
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

/// Symmetrically refines any `h_fine` leaf whose closed box holds a pin exit
/// by one level (`h_fine / 2`), halving the pin-corner vs pin-interior shorted
/// footprint jump without widening `q_tree = m + max(1, p_max)` or triggering
/// 2:1 balance ripples outside the `h_fine` pin halo.
fn refine_pin_exit_leaves(
    frame: &mut QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if features.pins.is_empty()
        || leaves.is_empty()
        || frame.root_depth == 0
        || frame.root_depth >= 119
    {
        return Ok(leaves);
    }
    charge_isolation_work(work_left, leaves.len(), features)?;
    let root_leaves = leaves.iter().filter(|k| k.0 == frame.root_depth).count();
    if root_leaves == 0 {
        return Ok(leaves);
    }
    // Charge the second leaf pass (`leaves.len()`) and ensure at least one
    // work unit per `root_depth` pin-BVH probe before allocating `out`.
    if leaves.len().saturating_add(root_leaves) > *work_left {
        *work_left = 0;
        return Err(refinement_work_err(features));
    }
    *work_left -= leaves.len();
    let target_d = frame.root_depth + 1;
    let mut out = Vec::with_capacity(leaves.len());
    let mut to_refine = Vec::new();
    let mut hit = Vec::new();
    for (d, gx, gy) in leaves {
        if d != frame.root_depth {
            out.push((d, gx, gy));
            continue;
        }
        hit.clear();
        let [qx0, qy0, qx1, qy1] = frame.leaf_box(d, gx, gy);
        let sh = frame.space.scale_shift;
        if !features.pin_bvh.collect_in_closed_scaled_budgeted(
            qx0,
            qy0,
            qx1,
            qy1,
            sh - 1,
            &mut hit,
            work_left,
        ) {
            return Err(refinement_work_err(features));
        }
        if !hit.is_empty() {
            to_refine.push((gx, gy));
        } else {
            out.push((d, gx, gy));
        }
    }
    if to_refine.is_empty() {
        return Ok(out);
    }
    let min_per_child = if features.h_bvh.len() == features.v_bvh.len() {
        2usize
    } else {
        1usize
    };
    let min_child_work = to_refine
        .len()
        .saturating_mul(4)
        .saturating_mul(min_per_child);
    if min_child_work > *work_left {
        *work_left = 0;
        return Err(refinement_work_err(features));
    }
    let rem_nodes = MOST_QUADTREE_NODES.saturating_sub(*allocated);
    if to_refine.len() > rem_nodes {
        return Err(node_budget_err(
            allocated.saturating_add(to_refine.len()),
            features,
        ));
    }
    out.reserve_exact(to_refine.len().saturating_mul(4).min(rem_nodes));
    frame.ensure_depth(target_d).map_err(MeshError::Raised)?;
    let mut found = 0usize;
    for (gx, gy) in to_refine {
        for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
            let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
            if frame.overlaps_u(target_d, cx, cy, features, work_left)? {
                found += 1;
                if found <= rem_nodes {
                    out.push((target_d, cx, cy));
                }
            }
        }
    }
    charge_nodes(allocated, found, features)?;
    Ok(out)
}

fn bisect_multi_pin_leaves(
    frame: &mut QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if features.pins.len() < 2 || leaves.is_empty() {
        return Ok(leaves);
    }
    let max_depth = frame
        .root_depth
        .saturating_add(frame.p_bound)
        .saturating_add(2)
        .min(119);
    let min_per_child = if features.h_bvh.len() == features.v_bvh.len() {
        2usize
    } else {
        1usize
    };
    let mut current = leaves;
    let mut out = Vec::new();
    let mut hit = Vec::new();
    while !current.is_empty() {
        if current.len() > *work_left {
            *work_left = 0;
            return Err(refinement_work_err(features));
        }
        let mut to_split = Vec::new();
        for (d, gx, gy) in current {
            hit.clear();
            let [qx0, qy0, qx1, qy1] = frame.leaf_box(d, gx, gy);
            let sh = frame.space.scale_shift;
            if !features.pin_bvh.collect_in_closed_scaled_budgeted(
                qx0,
                qy0,
                qx1,
                qy1,
                sh - 1,
                &mut hit,
                work_left,
            ) {
                return Err(refinement_work_err(features));
            }
            if hit.len() >= 2 && d < max_depth {
                to_split.push((d, gx, gy));
            } else {
                out.push((d, gx, gy));
            }
        }
        if to_split.is_empty() {
            break;
        }
        let min_child_work = to_split
            .len()
            .saturating_mul(4)
            .saturating_mul(min_per_child);
        if min_child_work > *work_left {
            *work_left = 0;
            return Err(refinement_work_err(features));
        }
        let rem_nodes = MOST_QUADTREE_NODES.saturating_sub(*allocated);
        if to_split.len() > rem_nodes {
            return Err(node_budget_err(
                allocated.saturating_add(to_split.len()),
                features,
            ));
        }
        let max_cd = to_split.iter().map(|k| k.0 + 1).max().unwrap_or(0);
        frame.ensure_depth(max_cd).map_err(MeshError::Raised)?;
        let mut next_wave = Vec::with_capacity(to_split.len().saturating_mul(4).min(rem_nodes));
        let mut found = 0usize;
        for (d, gx, gy) in to_split {
            let cd = d + 1;
            for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                let (cx, cy) = ((gx << 1) | ix, (gy << 1) | iy);
                if frame.overlaps_u(cd, cx, cy, features, work_left)? {
                    found = found.saturating_add(1);
                    if found <= rem_nodes {
                        next_wave.push((cd, cx, cy));
                    } else if !next_wave.is_empty() {
                        next_wave.clear();
                        next_wave.shrink_to_fit();
                    }
                }
            }
        }
        charge_nodes(allocated, found, features)?;
        current = next_wave;
    }
    Ok(out)
}

fn charge_isolation_work(
    work_left: &mut usize,
    count: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if count > *work_left {
        *work_left = 0;
        return Err(refinement_work_err(features));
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
            return Err(refinement_work_err(features));
        }
        charge_isolation_work(
            work_left,
            sort_step_cost(hit.len()).saturating_add(hit.len()),
            features,
        )?;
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
    let [qx0, qy0, qx1, qy1] = lb;
    let ok = face_bvh.collect_overlapping_scaled_budgeted(
        qx0,
        qy0,
        qx1,
        qy1,
        space.scale_shift,
        out,
        work_left,
    );
    if !ok {
        return Err(refinement_work_err(features));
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
    if marked.is_empty() {
        return Ok(());
    }
    let min_per_child = if features.h_bvh.len() == features.v_bvh.len() {
        2usize
    } else {
        1usize
    };
    let min_child_work = marked.len().saturating_mul(4).saturating_mul(min_per_child);
    if min_child_work > *work_left {
        *work_left = 0;
        return Err(refinement_work_err(features));
    }
    let rem_nodes = MOST_QUADTREE_NODES.saturating_sub(*allocated);
    if marked.len() > rem_nodes {
        return Err(node_budget_err(
            allocated.saturating_add(marked.len()),
            features,
        ));
    }
    let max_cd = marked.iter().map(|k| k.0 + 1).max().unwrap_or(0);
    frame.ensure_depth(max_cd).map_err(MeshError::Raised)?;

    let mut replacement: HashMap<QtKey, Vec<QtKey>> = HashMap::with_capacity(marked.len());
    let mut found_total = 0usize;
    for &k in marked {
        let cd = k.0 + 1;
        let mut kids = Vec::new();
        for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
            let (cx, cy) = ((k.1 << 1) | ix, (k.2 << 1) | iy);
            if frame.overlaps_u(cd, cx, cy, features, work_left)? {
                found_total = found_total.saturating_add(1);
                if found_total <= rem_nodes {
                    kids.push((cd, cx, cy));
                }
            }
        }
        if found_total <= rem_nodes {
            replacement.insert(k, kids);
        } else if !replacement.is_empty() {
            replacement.clear();
            replacement.shrink_to_fit();
        }
    }
    charge_nodes(allocated, found_total, features)?;

    let mut affected_faces: BTreeSet<usize> = BTreeSet::new();
    for (&k, kids) in &replacement {
        leaf_set.remove(&k);
        if let Some(fids) = leaf_faces.remove(&k) {
            affected_faces.extend(fids);
        }
        for &ck in kids {
            leaf_set.insert(ck);
        }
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

    let max_depth = frame
        .root_depth
        .saturating_add(frame.p_bound)
        .saturating_add(2)
        .min(119);
    charge_isolation_work(
        work_left,
        sort_step_cost(pairs.len()).saturating_add(pairs.len()),
        features,
    )?;
    let mut active_faces: Vec<usize> = pairs.iter().map(|&(_, fi)| fi).collect();
    active_faces.sort_unstable();
    active_faces.dedup();
    charge_isolation_work(
        work_left,
        symmetric_bvh_build_steps(active_faces.len()),
        features,
    )?;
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

    charge_isolation_work(
        work_left,
        sort_step_cost(leaves.len()).saturating_add(leaves.len()),
        features,
    )?;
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
            // Probe every touching leaf (at most 4 sharing `pin`) without
            // early exit so isolation work stays invariant under `D_4`.
            let mut has_unshorted = false;
            for &k in touching {
                let lb = frame.leaf_box(k.0, k.1, k.2);
                if leaf_has_unshorted_cell_for_face(
                    lb,
                    &frame.space,
                    features,
                    face,
                    pin,
                    Some(frame.dyadic),
                    aspect,
                    work_left,
                )? {
                    has_unshorted = true;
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

    charge_isolation_work(work_left, leaf_set.len(), features)?;
    Ok(leaf_set.into_iter().collect())
}

fn edge_crosses_u(
    frame: &QuadtreeFrame,
    leaf: QtKey,
    dir: u8,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<bool, MeshError> {
    let [qx0, qy0, qx1, qy1] = frame.leaf_box(leaf.0, leaf.1, leaf.2);
    let sh = frame.space.scale_shift;
    let budget_err = |()| refinement_work_err(features);
    match dir {
        0 => features
            .h_bvh
            .crosses_vertical_edge_scaled_budgeted(qx0, qy0, qy1, sh, work_left)
            .map_err(budget_err),
        1 => features
            .h_bvh
            .crosses_vertical_edge_scaled_budgeted(qx1, qy0, qy1, sh, work_left)
            .map_err(budget_err),
        2 => features
            .v_bvh
            .crosses_horizontal_edge_scaled_budgeted(qy0, qx0, qx1, sh, work_left)
            .map_err(budget_err),
        _ => features
            .v_bvh
            .crosses_horizontal_edge_scaled_budgeted(qy1, qx0, qx1, sh, work_left)
            .map_err(budget_err),
    }
}

fn leaf_balance_scan_cost(depth: u32) -> usize {
    if depth >= 2 {
        1usize.saturating_add((depth as usize - 1).saturating_mul(4))
    } else {
        1
    }
}

/// Bottom-up 2:1 face-neighbor balance ripple pass: ensures every pair of
/// leaves sharing a positive-length segment strictly inside `U` differs by at
/// most one quadtree level (`H_a / H_b ∈ {1/2, 1, 2}`). Each depth level probes
/// against an unmodified leaf snapshot before applying deduplicated coarse
/// splits so visit counts and refusal thresholds stay `D_4`-invariant.
fn balance_2_to_1(
    frame: &QuadtreeFrame,
    leaves: Vec<QtKey>,
    features: &PieceFeatures,
    allocated: &mut usize,
    work_left: &mut usize,
) -> Result<Vec<QtKey>, MeshError> {
    if leaves.len() <= 1 {
        return Ok(leaves);
    }
    charge_isolation_work(work_left, leaves.len(), features)?;
    let max_d = leaves.iter().map(|k| k.0).max().unwrap_or(0) as usize;
    if max_d < 2 {
        return Ok(leaves);
    }
    let extra_init_work: usize = leaves.iter().fold(0usize, |acc, k| {
        acc.saturating_add(leaf_balance_scan_cost(k.0) - 1)
    });
    charge_isolation_work(work_left, extra_init_work, features)?;
    let mut leaf_set: HashSet<QtKey> = leaves.iter().copied().collect();
    let mut by_depth: Vec<Vec<QtKey>> = vec![Vec::new(); max_d + 1];
    for &k in &leaves {
        by_depth[k.0 as usize].push(k);
    }

    for d in (2..=max_d).rev() {
        let limit = 1u128 << d;
        let current = std::mem::take(&mut by_depth[d]);
        let mut triggered_d1: HashSet<(u128, u128)> = HashSet::new();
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
                let has_coarse = (0..=kd - 2).rev().any(|ad| {
                    let shift = kd - ad;
                    leaf_set.contains(&(ad, ngx >> shift, ngy >> shift))
                });
                if !has_coarse {
                    continue;
                }
                if edge_crosses_u(frame, key, dir, features, work_left)? {
                    triggered_d1.insert((ngx >> 1, ngy >> 1));
                }
            }
        }
        if triggered_d1.is_empty() {
            continue;
        }
        for split_d in 0..=(d - 2) {
            let shift = (d - 1) - split_d;
            let mut to_split: HashSet<QtKey> = HashSet::new();
            for &(px, py) in &triggered_d1 {
                let coarse = (split_d as u32, px >> shift, py >> shift);
                if leaf_set.contains(&coarse) {
                    to_split.insert(coarse);
                }
            }
            if to_split.is_empty() {
                continue;
            }
            let cd = (split_d + 1) as u32;
            let per_coarse_min = if features.h_bvh.len() == features.v_bvh.len() {
                8usize
            } else {
                4usize
            };
            let min_child_work = to_split.len().saturating_mul(per_coarse_min);
            if min_child_work > *work_left {
                *work_left = 0;
                return Err(refinement_work_err(features));
            }
            let rem_nodes = MOST_QUADTREE_NODES.saturating_sub(*allocated);
            if to_split.len() > rem_nodes {
                return Err(node_budget_err(
                    allocated.saturating_add(to_split.len()),
                    features,
                ));
            }
            let mut new_children =
                Vec::with_capacity(to_split.len().saturating_mul(4).min(rem_nodes));
            let mut found_children = 0usize;
            for &coarse in &to_split {
                for (ix, iy) in [(0u128, 0u128), (1, 0), (0, 1), (1, 1)] {
                    let (cx, cy) = ((coarse.1 << 1) | ix, (coarse.2 << 1) | iy);
                    if frame.overlaps_u(cd, cx, cy, features, work_left)? {
                        found_children = found_children.saturating_add(1);
                        if found_children <= rem_nodes {
                            new_children.push((cd, cx, cy));
                        }
                    }
                }
            }
            charge_isolation_work(
                work_left,
                found_children.saturating_mul(leaf_balance_scan_cost(cd)),
                features,
            )?;
            charge_nodes(allocated, found_children, features)?;
            for coarse in to_split {
                leaf_set.remove(&coarse);
            }
            for child in new_children {
                leaf_set.insert(child);
                by_depth[cd as usize].push(child);
            }
        }
    }

    let final_work = leaf_set
        .len()
        .saturating_add(sort_step_cost(leaf_set.len()));
    charge_isolation_work(work_left, final_work, features)?;
    let mut out: Vec<QtKey> = leaf_set.into_iter().collect();
    out.sort_unstable();
    Ok(out)
}

fn collect_odd_pin_flanks(
    leaves: &[LeafBox],
    space: &CoordSpace,
    features: &PieceFeatures,
    work_left: &mut usize,
) -> Result<(Vec<LineKey>, Vec<LineKey>), MeshError> {
    let mut x_flanks = Vec::new();
    let mut y_flanks = Vec::new();
    if features.pins.is_empty() {
        return Ok((x_flanks, y_flanks));
    }
    let sh = space.scale_shift;
    let mut hit = Vec::new();
    for &[qx0, qy0, qx1, qy1] in leaves {
        hit.clear();
        if !features.pin_bvh.collect_in_closed_scaled_budgeted(
            qx0,
            qy0,
            qx1,
            qy1,
            sh - 1,
            &mut hit,
            work_left,
        ) {
            return Err(refinement_work_err(features));
        }
        if !hit.is_empty() {
            charge_isolation_work(work_left, 4, features)?;
            x_flanks.push(ExactCoord::from_scaled(qx0, sh));
            x_flanks.push(ExactCoord::from_scaled(qx1, sh));
            y_flanks.push(ExactCoord::from_scaled(qy0, sh));
            y_flanks.push(ExactCoord::from_scaled(qy1, sh));
        }
    }
    let sort_work = sort_step_cost(x_flanks.len())
        .saturating_add(x_flanks.len())
        .saturating_add(sort_step_cost(y_flanks.len()))
        .saturating_add(y_flanks.len());
    charge_isolation_work(work_left, sort_work, features)?;
    x_flanks.sort_unstable();
    x_flanks.dedup();
    y_flanks.sort_unstable();
    y_flanks.dedup();
    Ok((x_flanks, y_flanks))
}

fn box_needs_even_scale(b: LeafBox) -> bool {
    let [x0, y0, x1, y1] = b;
    let w = x1 - x0;
    let h = y1 - y0;
    (w >= h && w % 2 != 0) || (h >= w && h % 2 != 0)
}

fn advance_scale_once(space: &mut CoordSpace) -> Result<(), Raised> {
    let new_sh = space.scale_shift + 1;
    let max_span = space.width.max(space.height);
    if new_sh > MAX_EXACT_FRAC_BITS + 2
        || max_span
            .checked_shl(new_sh)
            .is_none_or(|v| v > MAX_EXACT_SCALED_MAG)
    {
        return Err(Raised::Overflow(
            "a mesh's refined coordinates exceed exact headroom".to_string(),
        ));
    }
    space.scale_shift = new_sh;
    Ok(())
}

fn symmetric_split_count(b: LeafBox) -> usize {
    if b[2] - b[0] == b[3] - b[1] { 4 } else { 2 }
}

fn symmetric_split_box(b: LeafBox) -> Vec<LeafBox> {
    let [x0, y0, x1, y1] = b;
    let w = x1 - x0;
    let h = y1 - y0;
    match w.cmp(&h) {
        std::cmp::Ordering::Greater => {
            let xm = x0 + (w >> 1);
            vec![[x0, y0, xm, y1], [xm, y0, x1, y1]]
        }
        std::cmp::Ordering::Less => {
            let ym = y0 + (h >> 1);
            vec![[x0, y0, x1, ym], [x0, ym, x1, y1]]
        }
        std::cmp::Ordering::Equal => {
            let xm = x0 + (w >> 1);
            let ym = y0 + (h >> 1);
            vec![
                [x0, y0, xm, ym],
                [xm, y0, x1, ym],
                [x0, ym, xm, y1],
                [xm, ym, x1, y1],
            ]
        }
    }
}

fn box_can_subdivide(b: LeafBox, space: &CoordSpace) -> bool {
    let [x0, y0, x1, y1] = b;
    let max_s = (x1 - x0).max(y1 - y0);
    // Guaranteed separated once span < 0.5 nm (`1 << (scale_shift - 1)`).
    max_s >= (1i128 << (space.scale_shift - 1))
}

fn check_no_size_live_cells(
    live: usize,
    most: usize,
    features: &PieceFeatures,
) -> Result<(), MeshError> {
    if live > most {
        return Err(MeshError::Memory(MeshMemoryError::Cells {
            most,
            counted: Some(live as u64),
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
    work_left: &mut usize,
) -> Result<Vec<LeafBox>, MeshError> {
    if features.pins.len() < 2 {
        return Ok(boxes);
    }
    let mut hit = Vec::new();
    loop {
        charge_isolation_work(work_left, boxes.len(), features)?;
        let mut to_split: Vec<usize> = Vec::new();
        for (idx, &[x0, y0, x1, y1]) in boxes.iter().enumerate() {
            if !box_can_subdivide([x0, y0, x1, y1], space) {
                continue;
            }
            hit.clear();
            if !features.pin_bvh.collect_in_closed_scaled_budgeted(
                x0,
                y0,
                x1,
                y1,
                space.scale_shift - 1,
                &mut hit,
                work_left,
            ) {
                return Err(refinement_work_err(features));
            }
            if hit.len() >= 2 {
                to_split.push(idx);
            }
        }
        if to_split.is_empty() {
            return Ok(boxes);
        }
        let total_kids: usize = to_split.iter().fold(0usize, |acc, &idx| {
            acc.saturating_add(symmetric_split_count(boxes[idx]))
        });
        let next_live = boxes
            .len()
            .saturating_sub(to_split.len())
            .saturating_add(total_kids);
        let needs_rescale = to_split.iter().any(|&idx| box_needs_even_scale(boxes[idx]));
        let rescale_work = if needs_rescale { boxes.len() } else { 0 };
        let split_work = next_live.saturating_add(rescale_work);
        check_no_size_live_cells(next_live, most, features)?;
        charge_nodes(allocated, total_kids, features)?;
        charge_isolation_work(work_left, split_work, features)?;
        if needs_rescale {
            advance_scale_once(space).map_err(MeshError::Raised)?;
            for b in boxes.iter_mut() {
                *b = [b[0] << 1, b[1] << 1, b[2] << 1, b[3] << 1];
            }
        }
        let split_set: HashSet<usize> = to_split.into_iter().collect();
        let mut next_boxes = Vec::with_capacity(next_live);
        for (idx, b) in boxes.into_iter().enumerate() {
            if split_set.contains(&idx) {
                next_boxes.extend(symmetric_split_box(b));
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
    let mut live_to_split = 0usize;
    let mut total_kids = 0usize;
    let mut needs_rescale = false;
    for &idx in marked {
        if let Some(b) = slots[idx] {
            live_to_split += 1;
            total_kids = total_kids.saturating_add(symmetric_split_count(b));
            if box_needs_even_scale(b) {
                needs_rescale = true;
            }
        }
    }
    let next_live = live_boxes
        .saturating_sub(live_to_split)
        .saturating_add(total_kids);
    let rescale_work = if needs_rescale { slots.len() } else { 0 };
    let split_work = total_kids.saturating_add(rescale_work);
    check_no_size_live_cells(next_live, most, features)?;
    charge_nodes(allocated, total_kids, features)?;
    charge_isolation_work(work_left, split_work, features)?;
    if needs_rescale {
        advance_scale_once(space).map_err(MeshError::Raised)?;
        for b in slots.iter_mut().flatten() {
            *b = [b[0] << 1, b[1] << 1, b[2] << 1, b[3] << 1];
        }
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
        let mut child_ids = Vec::with_capacity(kids.len());
        for kb in kids {
            let cid = slots.len();
            slots.push(Some(kb));
            child_ids.push(cid);
        }
        replacement.insert(idx, child_ids);
    }
    *live_boxes = next_live;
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
    charge_isolation_work(
        work_left,
        sort_step_cost(pairs.len()).saturating_add(pairs.len()),
        features,
    )?;
    let mut active_faces: Vec<usize> = pairs.iter().map(|&(_, fi)| fi).collect();
    active_faces.sort_unstable();
    active_faces.dedup();
    charge_isolation_work(
        work_left,
        symmetric_bvh_build_steps(active_faces.len()),
        features,
    )?;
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
    charge_isolation_work(work_left, live_boxes, features)?;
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
            // Probe every touching slot (at most 4 sharing `pin`) without
            // early exit so isolation work stays invariant under `D_4`.
            let mut has_unshorted = false;
            for &i in touching {
                if leaf_has_unshorted_cell_for_face(
                    slots[i].expect("live slot"),
                    space,
                    features,
                    face,
                    pin,
                    None,
                    aspect,
                    work_left,
                )? {
                    has_unshorted = true;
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
            charge_isolation_work(work_left, slots.len(), features)?;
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
    aspect: f64,
    most: usize,
    isolation_work_left: &mut usize,
) -> Result<BuiltQuadtree, MeshError> {
    let mut space = CoordSpace::new_exact(features.bound, 2);
    let boxes = initial_no_size_subrects(&space, features, most, isolation_work_left)?;
    let mut allocated = boxes.len();
    let boxes = bisect_no_size_multi_pins(
        boxes,
        &mut space,
        features,
        most,
        &mut allocated,
        isolation_work_left,
    )?;
    let boxes = isolate_no_size_pin_faces(
        boxes,
        &mut space,
        features,
        aspect,
        most,
        &mut allocated,
        isolation_work_left,
    )?;
    let (odd_pin_x_flanks, odd_pin_y_flanks) =
        collect_odd_pin_flanks(&boxes, &space, features, isolation_work_left)?;
    Ok(BuiltQuadtree {
        space,
        leaves: boxes,
        h_fine: None,
        aspect,
        odd_pin_x_flanks,
        odd_pin_y_flanks,
    })
}

/// Builds the locally refined, width-adaptive, 2:1-balanced quadtree (or the
/// no-size-refinement decomposition when `h_fine` is `None`) for one connected
/// piece in exact scaled `i128` coordinates.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_quadtree(
    union: &PieceUnion,
    features: &PieceFeatures,
    h_fine: Option<Dyadic>,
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
    h_fine: Option<Dyadic>,
    aspect: f64,
    most: usize,
    coarse_log2: u8,
    anchor: Option<RootAnchorOverride>,
    isolation_work_left: &mut usize,
) -> Result<BuiltQuadtree, MeshError> {
    validate_aspect(aspect).map_err(MeshError::Raised)?;

    let Some(dyadic) = h_fine else {
        return build_no_size_refinement(features, aspect, most, isolation_work_left);
    };

    let cells_err = |counted| {
        MeshError::Memory(MeshMemoryError::Cells {
            most,
            counted,
            leaves: 0,
            bound: features.bound,
            shapes: features.shapes_count,
            cuts: features.cuts_count,
        })
    };
    match check_strip_cell_lower_bound(union, dyadic, coarse_log2, most) {
        StripCellLowerBound::WithinLimit => {}
        StripCellLowerBound::Exceeds(n) => return Err(cells_err(Some(n))),
        StripCellLowerBound::ExceedsU64 => return Err(cells_err(None)),
    }

    let mut frame =
        QuadtreeFrame::new(union.bound, dyadic, coarse_log2, anchor).map_err(MeshError::Raised)?;
    let mut allocated = 0usize;
    let leaves = top_down_leaves(&frame, features, &mut allocated, isolation_work_left)?;
    let leaves = refine_pin_exit_leaves(
        &mut frame,
        leaves,
        features,
        &mut allocated,
        isolation_work_left,
    )?;
    let leaves = bisect_multi_pin_leaves(
        &mut frame,
        leaves,
        features,
        &mut allocated,
        isolation_work_left,
    )?;
    let leaves = isolate_pin_faces_quadtree(
        &mut frame,
        leaves,
        features,
        aspect,
        &mut allocated,
        isolation_work_left,
    )?;
    let leaves = balance_2_to_1(
        &frame,
        leaves,
        features,
        &mut allocated,
        isolation_work_left,
    )?;

    charge_isolation_work(isolation_work_left, leaves.len(), features)?;
    let leaf_boxes: Vec<LeafBox> = leaves
        .into_iter()
        .map(|(d, gx, gy)| frame.leaf_box(d, gx, gy))
        .collect();
    let (odd_pin_x_flanks, odd_pin_y_flanks) =
        collect_odd_pin_flanks(&leaf_boxes, &frame.space, features, isolation_work_left)?;

    Ok(BuiltQuadtree {
        space: frame.space,
        leaves: leaf_boxes,
        h_fine: Some(dyadic),
        aspect,
        odd_pin_x_flanks,
        odd_pin_y_flanks,
    })
}

#[cfg(test)]
#[path = "quadtree_tests.rs"]
mod tests;
