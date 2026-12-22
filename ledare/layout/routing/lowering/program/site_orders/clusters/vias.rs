// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The vias and the cut groups of one arrayed cut layer among which
//! `cross_clusters` finds the arrays (`layer_vias`, `ClusterVia`): the
//! base's, those drawn before the routing and each live alternative's own.
//! And where each may stand (`Bounded`), its cuts' box's bounds from the
//! origin and from the rows' and the frames' anchors (`Anchors`), by which
//! two of them are shown to stand a distance apart wherever the solve puts
//! them, or not (`Near`).

use std::collections::{HashMap, HashSet};

use array_rule::DrawnGroup;
use constraints::Constraints;
use exact::Ordered;
use metric::Solver;
use placing::{Expr, Footprint};
use results::Before;

use super::{ArrayLayer, Probes, Setting};
use crate::Error;
use crate::site_orders::{Bounds, Boxed, precompute_boxes};

/// Relative `(anchor_idx, min_low, max_high)` of an axis interval against a
/// `$row.*` or `$frame.*` anchor.
pub(super) type AnchorRel = (usize, Option<i128>, Option<i128>);

/// One via or drawn-before-routing cut group on an arrayed cut layer, for
/// cross-orbit array-cluster detection and active-set projection.
pub(super) struct ClusterVia {
    pub(super) name: String,
    pub(super) owner_alt: Option<usize>,
    pub(super) orbit: Option<usize>,
    /// Orbits whose every live alternative overrides this base via's cuts on
    /// the layer with identical geometry, whose cuts this entry then has
    /// (`always_site`).
    always_orbits: Vec<usize>,
    /// Of a group drawn before the routing, the objects that hold its cuts
    /// and whether some of them are crowded; None of a via.
    pub(super) before: Option<Before>,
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
    /// `bbox` with the room that a second cut may take (`ArrayLayer::grow`).
    pub(super) grown_bbox: Footprint,
    pub(super) bounds: Bounded,
}

impl ClusterVia {
    /// True when this unconditional (`owner_alt: None`) entry replaces a base
    /// via whose cuts on the layer are overridden identically by every live
    /// alternative of at least one orbit. Unlike unchanged `D_uncond` vias,
    /// clusters involving an `always_site` via are not already enforced by
    /// `D_uncond`.
    pub(super) fn always_site(&self) -> bool {
        !self.always_orbits.is_empty()
    }

    pub(super) fn is_before(&self) -> bool {
        self.before.is_some()
    }

    /// The routing's via `name`, the base's or an alternative's, with `cuts` on
    /// the layer, whose boxes and their bounds are `placed`. It is made as the
    /// base's: a caller says which alternative or orbits it is of.
    fn routed<S: Solver + Clone>(
        setting: &Setting<'_, S>,
        layer: &ArrayLayer<'_>,
        name: &str,
        cuts: &[Footprint],
        placed: Placed,
    ) -> ClusterVia {
        let fixed_tight = array_rule::tight(cuts, layer.space);
        let can_be_two = cuts.len() == 1
            && setting
                .two_cuts
                .contains(&(name.to_string(), layer.name.to_string()));
        ClusterVia {
            name: name.to_string(),
            owner_alt: None,
            orbit: None,
            always_orbits: Vec::new(),
            before: None,
            cut_count: cuts.len() as i128,
            is_block: array_rule::is_block(cuts),
            is_array: array_rule::is_array_on(setting.among.tech, layer.name, cuts),
            fixed_tight,
            can_be_tight: fixed_tight || can_be_two,
            bbox: placed.bbox,
            grown_bbox: placed.grown_bbox,
            bounds: placed.bounds,
        }
    }

    /// The `k`th `group` of the cuts drawn before the routing on the layer.
    fn drawn(k: usize, group: DrawnGroup, placed: Placed) -> ClusterVia {
        ClusterVia {
            name: format!("$before:{k}"),
            owner_alt: None,
            orbit: None,
            always_orbits: Vec::new(),
            before: Some(Before {
                holders: group.holders,
                crowded: group.crowded,
            }),
            cut_count: group.footprints.len() as i128,
            is_block: array_rule::is_block(&group.footprints),
            is_array: group.is_array,
            fixed_tight: group.crowded,
            can_be_tight: group.crowded,
            bbox: placed.bbox,
            grown_bbox: placed.grown_bbox,
            bounds: placed.bounds,
        }
    }
}

/// Where a via's cuts may stand: their box's edges' bounds from the origin,
/// as drawn (`bbox`) and grown (`grown`).
pub(super) struct Bounded {
    pub(super) bbox: Boxed,
    grown: Boxed,
    /// Relative bounds of the grown box on X against `$frame.*` anchors and on
    /// Y against `$row.*` anchors, for proving cross-orbit separation across
    /// moving rows/frames without CP-SAT.
    x_rel: Vec<AnchorRel>,
    y_rel: Vec<AnchorRel>,
}

impl Bounded {
    /// The bounds that hold where either `self`'s or `other`'s do, of two
    /// alternatives of one orbit.
    fn hull(&self, other: &Bounded) -> Bounded {
        Bounded {
            bbox: hull_boxed(&self.bbox, &other.bbox),
            grown: hull_boxed(&self.grown, &other.grown),
            x_rel: hull_anchor_rel(&self.x_rel, &other.x_rel),
            y_rel: hull_anchor_rel(&self.y_rel, &other.y_rel),
        }
    }

    /// `self` tightened by `more`, which hold too.
    fn intersect(&mut self, more: &Bounded) {
        self.bbox = intersect_boxed(&self.bbox, &more.bbox);
        self.grown = intersect_boxed(&self.grown, &more.grown);
        intersect_anchor_rel(&mut self.x_rel, &more.x_rel);
        intersect_anchor_rel(&mut self.y_rel, &more.y_rel);
    }
}

/// A via's cuts' boxes, as drawn and grown, with their bounds.
struct Placed {
    bbox: Footprint,
    grown_bbox: Footprint,
    bounds: Bounded,
}

/// The boxes of several vias' cuts, as drawn and grown, whose bounds are read
/// together (`precompute_boxes`).
#[derive(Default)]
struct CutBoxes {
    drawn: Vec<(Footprint, bool)>,
    grown: Vec<(Footprint, bool)>,
}

impl CutBoxes {
    fn push(&mut self, cuts: &[Footprint], grow: i128) {
        self.drawn.push((cuts_bbox(cuts, 0), false));
        self.grown.push((cuts_bbox(cuts, grow), false));
    }

    /// Each via's boxes, bounded from the origin by `probe` and by no anchor.
    fn placed<S: Solver + Clone>(self, probe: &mut Constraints<S>) -> Result<Vec<Placed>, Error> {
        let drawn = precompute_boxes(probe, &self.drawn)?;
        let grown = precompute_boxes(probe, &self.grown)?;
        let boxes = self.drawn.into_iter().zip(self.grown);
        Ok(boxes
            .zip(drawn.into_iter().zip(grown))
            .map(|(((bbox, _), (grown_bbox, _)), (drawn, grown))| Placed {
                bbox,
                grown_bbox,
                bounds: Bounded {
                    bbox: drawn,
                    grown,
                    x_rel: Vec::new(),
                    y_rel: Vec::new(),
                },
            })
            .collect())
    }
}

/// The vias and the cut groups on `layer` (`ClusterVia`): the base's vias,
/// one whose cuts there every live alternative of an orbit draws over alike
/// as they draw it (`always_overrides`); the groups drawn before the routing;
/// and each live alternative's private vias, and the base's vias whose cuts
/// it draws over otherwise.
pub(super) fn layer_vias<S: Solver + Clone>(
    setting: &Setting<'_, S>,
    layer: &ArrayLayer<'_>,
    probes: &mut Probes<'_, S>,
) -> Result<Vec<ClusterVia>, Error> {
    let among = setting.among;
    let base = cuts_by_via(on_layer(among.base_footprints, layer));
    let always = always_overrides(setting, layer, &base);
    let mut vias = base_vias(setting, layer, &base, &always, probes)?;
    for &n in among.live {
        alternative_vias(setting, layer, n, &always, probes, &mut vias)?;
    }
    Ok(vias)
}

/// Those of `cuts` on `layer`.
fn on_layer(cuts: &[Footprint], layer: &ArrayLayer<'_>) -> Vec<Footprint> {
    cuts.iter()
        .filter(|f| f.layer == layer.name)
        .cloned()
        .collect()
}

/// `cuts` by the via that they are of.
fn cuts_by_via(cuts: Vec<Footprint>) -> Ordered<String, Vec<Footprint>> {
    let mut by_via: Ordered<String, Vec<Footprint>> = Ordered::new();
    for f in cuts {
        by_via.setdefault(f.owner.clone(), Vec::new).push(f);
    }
    by_via
}

/// Cuts' edges, sorted, by which two vias' cuts are the same geometry.
type CutSig = Vec<[(String, i128); 4]>;

fn cut_sig(fs: &[Footprint]) -> CutSig {
    let edge = |e: &Expr| (e.variable.clone(), e.offset);
    let mut key: CutSig = fs
        .iter()
        .map(|f| [edge(&f.x0), edge(&f.y0), edge(&f.x1), edge(&f.y1)])
        .collect();
    key.sort();
    key
}

/// The cuts that every live alternative of each of `orbits` gives a base via.
struct AlwaysOverride {
    sig: CutSig,
    cuts: Vec<Footprint>,
    orbits: Vec<usize>,
}

/// Collapse base vias (`base`) whose cuts on `layer` are overridden with the
/// exact same cut geometry by every live alternative of at least one
/// orbit (e.g., dense chains of M4/M5 sites that all form identical
/// `via3`/`via4` arrays) into unconditional `always_site` entries so
/// identical per-orbit cut states never expand the Cartesian product. A via
/// that two orbits override differently is none.
fn always_overrides<S: Solver + Clone>(
    setting: &Setting<'_, S>,
    layer: &ArrayLayer<'_>,
    base: &Ordered<String, Vec<Footprint>>,
) -> HashMap<String, AlwaysOverride> {
    let locals = setting.among.locals;
    let mut always: HashMap<String, AlwaysOverride> = HashMap::new();
    let mut conflicted: HashSet<String> = HashSet::new();
    for (&orbit, alternatives) in setting.live_by_orbit.iter() {
        let first = &locals[alternatives[0]];
        for (name, fs) in first.changed_base_cuts.iter() {
            if !base.contains_key(name.as_str()) || conflicted.contains(name.as_str()) {
                continue;
            }
            let cuts = on_layer(fs, layer);
            if cuts.is_empty() {
                continue;
            }
            let sig = cut_sig(&cuts);
            let all_match = alternatives[1..].iter().all(|&m| {
                locals[m]
                    .changed_base_cuts
                    .get(name.as_str())
                    .is_some_and(|other| cut_sig(&on_layer(other, layer)) == sig)
            });
            if !all_match {
                continue;
            }
            match always.get_mut(name.as_str()) {
                Some(found) if found.sig != sig => {
                    conflicted.insert(name.clone());
                }
                Some(found) => found.orbits.push(orbit),
                None => {
                    always.insert(
                        name.clone(),
                        AlwaysOverride {
                            sig,
                            cuts,
                            orbits: vec![orbit],
                        },
                    );
                }
            }
        }
    }
    always.retain(|name, _| !conflicted.contains(name));
    always
}

/// The base's routed vias on `layer`, each with its cuts of `base` or those
/// that it `always` has instead, then the groups drawn before the routing.
fn base_vias<S: Solver + Clone>(
    setting: &Setting<'_, S>,
    layer: &ArrayLayer<'_>,
    base: &Ordered<String, Vec<Footprint>>,
    always: &HashMap<String, AlwaysOverride>,
    probes: &mut Probes<'_, S>,
) -> Result<Vec<ClusterVia>, Error> {
    let among = setting.among;
    let mut boxes = CutBoxes::default();
    let mut routed: Vec<(&str, &[Footprint], &[usize])> = Vec::new();
    for (name, own) in base.iter() {
        let (cuts, orbits): (&[Footprint], &[usize]) = match always.get(name.as_str()) {
            Some(found) => (&found.cuts, &found.orbits),
            None => (own, &[]),
        };
        boxes.push(cuts, layer.grow(cuts));
        routed.push((name, cuts, orbits));
    }
    let groups = array_rule::drawn_groups(among.tech, layer.name, among.base_before)?;
    for group in &groups {
        boxes.push(&group.footprints, 0);
    }
    let mut placed = boxes.placed(probes.uncond)?;
    let placed_groups = placed.split_off(routed.len());
    let mut vias = Vec::new();
    for ((name, cuts, orbits), mut placed) in routed.into_iter().zip(placed) {
        // For a collapsed `always_site` via, preserve bounds that hold in
        // every live alternative of each overriding orbit (hull across an
        // orbit's alternatives, intersected across orbits and `probes.uncond`).
        for &orbit in orbits {
            let more = bounds_over_orbit(setting, orbit, &placed, probes)?;
            placed.bounds.intersect(&more);
        }
        vias.push(ClusterVia {
            always_orbits: orbits.to_vec(),
            ..ClusterVia::routed(setting, layer, name, cuts, placed)
        });
    }
    for (k, (group, placed)) in groups.into_iter().zip(placed_groups).enumerate() {
        vias.push(ClusterVia::drawn(k, group, placed));
    }
    Ok(vias)
}

/// The bounds of the boxes of `placed` that hold whichever live alternative
/// of `orbit` is taken.
fn bounds_over_orbit<S: Solver + Clone>(
    setting: &Setting<'_, S>,
    orbit: usize,
    placed: &Placed,
    probes: &mut Probes<'_, S>,
) -> Result<Bounded, Error> {
    let bbox = [(placed.bbox.clone(), false)];
    let grown = [(placed.grown_bbox.clone(), false)];
    let mut over: Option<Bounded> = None;
    for &n in setting.alternatives_of(orbit) {
        let probe = probes.of(n);
        let bbox = precompute_boxes(probe, &bbox)?[0];
        let grown = precompute_boxes(probe, &grown)?[0];
        let (x_rel, y_rel) = setting.anchored(probe, &placed.grown_bbox)?;
        let here = Bounded {
            bbox,
            grown,
            x_rel,
            y_rel,
        };
        over = Some(match over {
            None => here,
            Some(over) => over.hull(&here),
        });
    }
    Ok(over.expect("a live alternative of the orbit"))
}

/// Private routed vias of the live alternative `n` on `layer`, and base vias
/// whose cuts changed in it, but as they `always` do, added to `vias`.
fn alternative_vias<S: Solver + Clone>(
    setting: &Setting<'_, S>,
    layer: &ArrayLayer<'_>,
    n: usize,
    always: &HashMap<String, AlwaysOverride>,
    probes: &mut Probes<'_, S>,
    vias: &mut Vec<ClusterVia>,
) -> Result<(), Error> {
    let local = &setting.among.locals[n];
    let mut private = on_layer(&local.footprints, layer);
    private.retain(|f| local.private.contains(&f.owner));
    let mut by_via = cuts_by_via(private);
    for (name, fs) in local.changed_base_cuts.iter() {
        let cuts = on_layer(fs, layer);
        if cuts.is_empty()
            || always
                .get(name.as_str())
                .is_some_and(|found| cut_sig(&cuts) == found.sig)
        {
            continue;
        }
        by_via.insert(name.clone(), cuts);
    }
    if by_via.is_empty() {
        return Ok(());
    }
    let mut boxes = CutBoxes::default();
    for (_, cuts) in by_via.iter() {
        boxes.push(cuts, layer.grow(cuts));
    }
    let probe = probes.of(n);
    let placed = boxes.placed(probe)?;
    for ((name, cuts), mut placed) in by_via.iter().zip(placed) {
        (placed.bounds.x_rel, placed.bounds.y_rel) = setting.anchored(probe, &placed.grown_bbox)?;
        vias.push(ClusterVia {
            owner_alt: Some(n),
            orbit: Some(local.orbit),
            ..ClusterVia::routed(setting, layer, name, cuts, placed)
        });
    }
    Ok(())
}

/// Bounding box of `fs` (all sharing one `(x, y)` variable pair), optionally
/// grown by `grow` nm on all four sides.
fn cuts_bbox(fs: &[Footprint], grow: i128) -> Footprint {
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

fn hull_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        hull_interval(a[0], b[0]),
        hull_interval(a[1], b[1]),
        hull_interval(a[2], b[2]),
        hull_interval(a[3], b[3]),
    ]
}

fn intersect_boxed(a: &Boxed, b: &Boxed) -> Boxed {
    [
        intersect_interval(a[0], b[0]),
        intersect_interval(a[1], b[1]),
        intersect_interval(a[2], b[2]),
        intersect_interval(a[3], b[3]),
    ]
}

/// Conservative union of relative anchor bounds across two alternatives of one
/// orbit: retains only bounds valid in both `a` and `b`.
fn hull_anchor_rel(a: &[AnchorRel], b: &[AnchorRel]) -> Vec<AnchorRel> {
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
fn intersect_anchor_rel(dst: &mut Vec<AnchorRel>, more: &[AnchorRel]) {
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

/// The rows' or the frames' anchors, and by how much each stands past each
/// other at the least, whatever is taken (`diff`, by their places).
pub(super) struct Anchors<'a> {
    names: Vec<&'a str>,
    diff: Vec<Vec<Option<i128>>>,
}

impl<'a> Anchors<'a> {
    /// The anchors of `rows_at` whose names start with `prefix`, with the
    /// pairwise unconditional lower bounds that `uncond` gives them.
    pub(super) fn of<S: Solver + Clone>(
        rows_at: &'a Ordered<String, i64>,
        prefix: &str,
        uncond: &mut Constraints<S>,
    ) -> Result<Anchors<'a>, metric::Error> {
        let names: Vec<&str> = rows_at
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| k.starts_with(prefix))
            .collect();
        let n = names.len();
        let mut diff = vec![vec![None; n]; n];
        for (u, &au) in names.iter().enumerate() {
            diff[u][u] = Some(0);
            for (w, &aw) in names.iter().enumerate() {
                if u != w {
                    diff[u][w] = uncond.between(au, aw)?.0;
                }
            }
        }
        Ok(Anchors { names, diff })
    }

    /// `(anchor_idx, min_low, max_high)` of `[low, high]` relative to each
    /// anchor on `probe`.
    pub(super) fn rel<S: Solver + Clone>(
        &self,
        probe: &mut Constraints<S>,
        low: &Expr,
        high: &Expr,
    ) -> Result<Vec<AnchorRel>, metric::Error> {
        let mut out = Vec::new();
        for (idx, &anchor) in self.names.iter().enumerate() {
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

    /// Whether relative bounds against shared `$row.*` or `$frame.*` anchors
    /// prove `a_rel` and `b_rel` at least `space` nm apart via the triangle
    /// inequality `b_min + (anchor_b - anchor_a)_min - a_max >= space` (or
    /// symmetric).
    fn apart(&self, a_rel: &[AnchorRel], b_rel: &[AnchorRel], space: i128) -> bool {
        for &(u, a_min, a_max) in a_rel {
            for &(w, b_min, b_max) in b_rel {
                if let (Some(am), Some(bm), Some(d)) = (a_max, b_min, self.diff[u][w])
                    && bm + d - am >= space
                {
                    return true;
                }
                if let (Some(am), Some(bm), Some(d)) = (a_min, b_max, self.diff[w][u])
                    && am + d - bm >= space
                {
                    return true;
                }
            }
        }
        false
    }
}

/// Whether the pure difference graph of `constraints` proves `a` and `b` at
/// least `space` nm apart on some side (cancelling shared moving row/frame
/// offsets without invoking CP-SAT on guarded sum rows).
fn separated_by_diffs<S: Solver + Clone>(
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

/// Whether both `a` and `b` can be drawn, as two vias: not one via of two
/// entries, nor two alternatives of one orbit.
pub(super) fn via_compatible(a: &ClusterVia, b: &ClusterVia) -> bool {
    if !a.is_before() && !b.is_before() && a.name == b.name {
        return false;
    }
    !(a.owner_alt.is_some()
        && b.owner_alt.is_some()
        && a.orbit == b.orbit
        && a.owner_alt != b.owner_alt)
}

/// Whether the bounds of two boxes, `ab` and `bb`, leave them nearer than
/// `space`.
fn boxes_near(ab: &Boxed, bb: &Boxed, space: i128) -> bool {
    let apart = bb[0].0.zip(ab[2].1).is_some_and(|(h, l)| h - l >= space)
        || ab[0].0.zip(bb[2].1).is_some_and(|(h, l)| h - l >= space)
        || bb[1].0.zip(ab[3].1).is_some_and(|(h, l)| h - l >= space)
        || ab[1].0.zip(bb[3].1).is_some_and(|(h, l)| h - l >= space);
    !apart
}

/// What shows whether two of a layer's `vias` can stand near each other: the
/// bounds that each has, and the models of differences.
pub(super) struct Near<'a, 'p, S: Solver + Clone> {
    pub(super) setting: &'a Setting<'a, S>,
    pub(super) vias: &'a [ClusterVia],
    pub(super) probes: &'a mut Probes<'p, S>,
}

impl<S: Solver + Clone> Near<'_, '_, S> {
    /// Whether the vias `i` and `j` can both be drawn and nothing shows their
    /// grown boxes `distance` apart.
    pub(super) fn within(&mut self, i: usize, j: usize, distance: i128) -> Result<bool, Error> {
        let vias = self.vias;
        let (a, b) = (&vias[i], &vias[j]);
        if !via_compatible(a, b) || !boxes_near(&a.bounds.grown, &b.bounds.grown, distance) {
            return Ok(false);
        }
        match (a.owner_alt, b.owner_alt) {
            (None, None) => self.base_within(a, b, distance),
            (Some(n), Some(m)) if n == m => Ok(!self.apart_in(n, a, b, distance)?),
            (None, Some(n)) | (Some(n), None) => {
                Ok(!self.apart_in(n, a, b, distance)? && !self.anchored_apart(a, b, distance))
            }
            (Some(_), Some(_)) => Ok(!self.anchored_apart(a, b, distance)),
        }
    }

    /// `within` of two entries that no alternative holds: apart by the base's
    /// differences, or, where an orbit always overrides one of them, by the
    /// frames' or the rows' anchors or by the differences of every live
    /// alternative of an orbit that overrides them.
    fn base_within(
        &mut self,
        a: &ClusterVia,
        b: &ClusterVia,
        distance: i128,
    ) -> Result<bool, Error> {
        if separated_by_diffs(self.probes.uncond, &a.grown_bbox, &b.grown_bbox, distance)? {
            return Ok(false);
        }
        if !a.always_site() && !b.always_site() {
            return Ok(true);
        }
        if self.anchored_apart(a, b, distance) {
            return Ok(false);
        }
        let orbits: Vec<usize> = match (a.always_site(), b.always_site()) {
            (true, true) => {
                let mut both = a.always_orbits.clone();
                both.retain(|o| b.always_orbits.contains(o));
                both
            }
            (true, false) => a.always_orbits.clone(),
            (false, _) => b.always_orbits.clone(),
        };
        for orbit in orbits {
            if self.apart_over_orbit(orbit, a, b, distance)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether each live alternative of `orbit` holds `a` and `b` apart.
    fn apart_over_orbit(
        &mut self,
        orbit: usize,
        a: &ClusterVia,
        b: &ClusterVia,
        distance: i128,
    ) -> Result<bool, Error> {
        for &n in self.setting.alternatives_of(orbit) {
            if !self.apart_in(n, a, b, distance)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether the differences of the alternative `n` hold `a` and `b` apart.
    fn apart_in(
        &mut self,
        n: usize,
        a: &ClusterVia,
        b: &ClusterVia,
        distance: i128,
    ) -> Result<bool, Error> {
        let probe = self.probes.of(n);
        Ok(separated_by_diffs(
            probe,
            &a.grown_bbox,
            &b.grown_bbox,
            distance,
        )?)
    }

    /// Whether the frames' or the rows' anchors hold `a` and `b` apart.
    fn anchored_apart(&self, a: &ClusterVia, b: &ClusterVia, distance: i128) -> bool {
        let (a, b) = (&a.bounds, &b.bounds);
        self.setting.frames.apart(&a.x_rel, &b.x_rel, distance)
            || self.setting.rows.apart(&a.y_rel, &b.y_rel, distance)
    }
}

#[cfg(test)]
#[path = "vias_tests.rs"]
mod tests;
