// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The vias and the cut groups of one arrayed cut layer, base, drawn before
//! the routing and of the sites' alternatives, among which `cross_clusters`
//! finds the arrays (`ClusterVia`), and where each may stand: its cuts' box's
//! bounds from the origin, and from the rows' and the frames' anchors
//! (`anchor_rel`), of which two show that they stand a space apart
//! (`boxes_near`, `anchors_apart`, `separated_by_diffs`).

use std::collections::BTreeSet;

use constraints::Constraints;
use metric::Solver;
use placing::{Expr, Footprint};

use crate::site_orders::{Bounds, Boxed};

/// Relative `(anchor_idx, min_low, max_high)` of an axis interval against a
/// `$row.*` or `$frame.*` anchor.
pub(super) type AnchorRel = (usize, Option<i128>, Option<i128>);

/// One via or drawn-before-routing cut group on an arrayed cut layer, for
/// cross-orbit array-cluster detection and active-set projection.
pub(super) struct ClusterVia {
    pub(super) name: String,
    pub(super) owner_alt: Option<usize>,
    pub(super) orbit: Option<usize>,
    /// True when this unconditional (`owner_alt: None`) entry replaces a base
    /// via whose cuts on `layer` are overridden identically by every live
    /// alternative of at least one orbit. Unlike unchanged `D_uncond` vias,
    /// clusters involving an `always_site` via are not already enforced by
    /// `D_uncond`.
    pub(super) always_site: bool,
    /// Orbits whose every live alternative overrides this base via's cuts on
    /// `layer` with identical geometry (non-empty iff `always_site`).
    pub(super) always_orbits: Vec<usize>,
    pub(super) is_before: bool,
    pub(super) before_holders: BTreeSet<String>,
    pub(super) before_crowded: bool,
    pub(super) cut_count: i128,
    pub(super) is_block: bool,
    pub(super) is_array: bool,
    /// Tight by its fixed cut footprints alone (matching `array_rule::tight`),
    /// which `project` exports to `decided.clusters.tight`; open cut choices
    /// are marked tight by `draw_pass`'s `Clusters::held(chosen_choices)` only
    /// when Decide actually selects a 2-cut option.
    pub(super) fixed_tight: bool,
    /// Tight either by fixed footprints or because an allowed 2-cut option of
    /// its `CutChoice` can make it tight, used for sound enforcement of newly
    /// triggered cross-orbit / bridged array pairs during Decide.
    pub(super) can_be_tight: bool,
    pub(super) bbox: Footprint,
    pub(super) grown_bbox: Footprint,
    pub(super) bbox_bounds: Boxed,
    pub(super) grown_bounds: Boxed,
    /// Relative bounds of `grown_bbox` on X against `$frame.*` anchors and on Y
    /// against `$row.*` anchors, for proving cross-orbit separation across
    /// moving rows/frames without CP-SAT.
    pub(super) x_rel: Vec<AnchorRel>,
    pub(super) y_rel: Vec<AnchorRel>,
}

/// Bounding box of `fs` (all sharing one `(x, y)` variable pair), optionally
/// grown by `grow` nm on all four sides.
pub(super) fn cuts_bbox(fs: &[Footprint], grow: i128) -> Footprint {
    let f = &fs[0];
    let low = |e: fn(&Footprint) -> i128| fs.iter().map(e).min().expect("cuts");
    let high = |e: fn(&Footprint) -> i128| fs.iter().map(e).max().expect("cuts");
    Footprint {
        x0: Expr::new(&f.x0.variable, low(|g| g.x0.offset) - grow),
        y0: Expr::new(&f.y0.variable, low(|g| g.y0.offset) - grow),
        x1: Expr::new(&f.x1.variable, high(|g| g.x1.offset) + grow),
        y1: Expr::new(&f.y1.variable, high(|g| g.y1.offset) + grow),
        ..f.clone()
    }
}

pub(super) fn via_compatible(a: &ClusterVia, b: &ClusterVia) -> bool {
    if !a.is_before && !b.is_before && a.name == b.name {
        return false;
    }
    !(a.owner_alt.is_some()
        && b.owner_alt.is_some()
        && a.orbit == b.orbit
        && a.owner_alt != b.owner_alt)
}

pub(super) fn boxes_near(ab: &Boxed, bb: &Boxed, space: i128) -> bool {
    let apart = bb[0].0.zip(ab[2].1).is_some_and(|(h, l)| h - l >= space)
        || ab[0].0.zip(bb[2].1).is_some_and(|(h, l)| h - l >= space)
        || bb[1].0.zip(ab[3].1).is_some_and(|(h, l)| h - l >= space)
        || ab[1].0.zip(bb[3].1).is_some_and(|(h, l)| h - l >= space);
    !apart
}

/// Union (conservative hull) of two coordinate intervals `a` and `b`.
fn hull_interval(a: Bounds, b: Bounds) -> Bounds {
    (
        a.0.zip(b.0).map(|(x, y)| x.min(y)),
        a.1.zip(b.1).map(|(x, y)| x.max(y)),
    )
}

/// Intersection (tighter bound) of two coordinate intervals `a` and `b`.
fn intersect_interval(a: Bounds, b: Bounds) -> Bounds {
    let lo = match (a.0, b.0) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) | (None, x) => x,
    };
    let hi = match (a.1, b.1) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) | (None, x) => x,
    };
    (lo, hi)
}

pub(super) fn hull_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        hull_interval(a[0], b[0]),
        hull_interval(a[1], b[1]),
        hull_interval(a[2], b[2]),
        hull_interval(a[3], b[3]),
    ]
}

pub(super) fn intersect_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        intersect_interval(a[0], b[0]),
        intersect_interval(a[1], b[1]),
        intersect_interval(a[2], b[2]),
        intersect_interval(a[3], b[3]),
    ]
}

/// Conservative union of relative anchor bounds across two alternatives of one
/// orbit: retains only bounds valid in both `a` and `b`.
pub(super) fn hull_anchor_rel(a: &[AnchorRel], b: &[AnchorRel]) -> Vec<AnchorRel> {
    let mut out = Vec::new();
    for &(idx, a_lo, a_hi) in a {
        if let Some(&(_, b_lo, b_hi)) = b.iter().find(|&&(j, _, _)| j == idx) {
            let (lo, hi) = hull_interval((a_lo, a_hi), (b_lo, b_hi));
            if lo.is_some() || hi.is_some() {
                out.push((idx, lo, hi));
            }
        }
    }
    out
}

/// Tighten `dst` with anchor bounds from `more` (valid across another
/// guaranteed orbit).
pub(super) fn intersect_anchor_rel(dst: &mut Vec<AnchorRel>, more: &[AnchorRel]) {
    for &(idx, m_lo, m_hi) in more {
        if let Some(entry) = dst.iter_mut().find(|(j, _, _)| *j == idx) {
            let (lo, hi) = intersect_interval((entry.1, entry.2), (m_lo, m_hi));
            entry.1 = lo;
            entry.2 = hi;
        } else {
            dst.push((idx, m_lo, m_hi));
        }
    }
}

/// Whether the pure difference graph of `constraints` proves `a` and `b` at
/// least `space` nm apart on some side (cancelling shared moving row/frame
/// offsets without invoking CP-SAT on guarded sum rows).
pub(super) fn separated_by_diffs<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    b: &Footprint,
    space: i128,
) -> Result<bool, metric::Error> {
    for (low, high) in [
        (&a.x1, &b.x0),
        (&b.x1, &a.x0),
        (&a.y1, &b.y0),
        (&b.y1, &a.y0),
    ] {
        let (least, _) = constraints.between(&low.variable, &high.variable)?;
        if least.is_some_and(|l| l + high.offset - low.offset >= space) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether relative bounds against shared `$row.*` or `$frame.*` anchors prove
/// `a_rel` and `b_rel` at least `space` nm apart via the triangle inequality
/// `b_min + (anchor_b - anchor_a)_min - a_max >= space` (or symmetric).
pub(super) fn anchors_apart(
    a_rel: &[AnchorRel],
    b_rel: &[AnchorRel],
    diff: &[Vec<Option<i128>>],
    space: i128,
) -> bool {
    for &(u, a_min, a_max) in a_rel {
        for &(w, b_min, b_max) in b_rel {
            if let (Some(am), Some(bm), Some(d)) = (a_max, b_min, diff[u][w])
                && bm + d - am >= space
            {
                return true;
            }
            if let (Some(am), Some(bm), Some(d)) = (a_min, b_max, diff[w][u])
                && am + d - bm >= space
            {
                return true;
            }
        }
    }
    false
}

/// Precompute pairwise unconditional lower bounds `anchors[w] - anchors[u]` on
/// `constraints`.
pub(super) fn anchor_diffs<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    anchors: &[&str],
) -> Result<Vec<Vec<Option<i128>>>, metric::Error> {
    let n = anchors.len();
    let mut diff = vec![vec![None; n]; n];
    for (u, &au) in anchors.iter().enumerate() {
        diff[u][u] = Some(0);
        for (w, &aw) in anchors.iter().enumerate() {
            if u != w {
                diff[u][w] = constraints.between(au, aw)?.0;
            }
        }
    }
    Ok(diff)
}

/// Precompute `(anchor_idx, min_low, max_high)` of `[low, high]` relative to
/// each anchor in `anchors` on `probe`.
pub(super) fn anchor_rel<S: Solver + Clone>(
    probe: &mut Constraints<S>,
    anchors: &[&str],
    low: &Expr,
    high: &Expr,
) -> Result<Vec<AnchorRel>, metric::Error> {
    let mut out = Vec::new();
    for (idx, &anchor) in anchors.iter().enumerate() {
        let min_lo = probe
            .between(anchor, &low.variable)?
            .0
            .map(|d| d + low.offset);
        let max_hi = probe
            .between(anchor, &high.variable)?
            .1
            .map(|d| d + high.offset);
        if min_lo.is_some() || max_hi.is_some() {
            out.push((idx, min_lo, max_hi));
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "vias_tests.rs"]
mod tests;
