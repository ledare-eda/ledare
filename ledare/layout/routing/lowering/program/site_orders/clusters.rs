// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays that vias of several sites' alternatives, of the base and of
//! what is drawn before the routing make together (`cross_clusters`), which
//! neither the base's selection nor an alternative's own
//! (`array_rule::selected`) reads: the pairs of them that the arrays' rule
//! holds apart, each with the alternatives that it takes, held by rows of
//! the solve or handed to `cross_held`; and those of the alternatives that
//! the solve takes (`CrossClusters::project`).

mod vias;

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use constraints::{Constraints, row};
use exact::{Ordered, floor_div_wide};
use graph_order::UNHELD;
use graph_rust_proto::ledare::routing::SpatialOrder;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use metric::Solver;
use placing::{Expr, Footprint, Wide};
use results::{Before, Clusters, CutChoice, Way};
use shapes::Shape;
use tech::Tech;

use super::{Bounds, Boxed, Ordering, Taken, diff_terms, precompute_boxes};
use crate::Error;
use crate::site_locals::Local;
use crate::site_symmetry::{OWN, both};
use vias::{
    AnchorRel, ClusterVia, anchor_diffs, anchor_rel, anchors_apart, boxes_near, cuts_bbox,
    hull_anchor_rel, hull_boxed, intersect_anchor_rel, intersect_boxed, separated_by_diffs,
    via_compatible,
};

struct LayerClusters {
    layer: String,
    array_space: i64,
    past: i128,
    vias: Vec<ClusterVia>,
    /// Minimal non-empty active-alternative witness sets per triggered pair
    /// `(i, j)`. Empty-witness `(base, base)` / `(base, before)` pairs are
    /// already carried by `D_uncond`'s `orders.clustered`.
    witnesses: Vec<(usize, usize, Vec<BTreeSet<usize>>)>,
}

/// Cross-orbit array-cluster selection (`CrossClusters`): holds the held
/// `Clusters` table read by `cross_held` and `cross_orbit_relations`, and
/// retains per-layer via records so `project` can compute the exact winning
/// `Clusters` for the chosen active alternatives.
#[derive(Default)]
pub(crate) struct CrossClusters {
    pub held: Clusters,
    layers: Vec<LayerClusters>,
}

/// Emit a 4-side separation disjunction between cut bboxes `a` and `b` at
/// `gap` nm, optionally guarded by `guard` (and `taken_guards`), recording
/// taken `SpatialOrder` entries in `out`.
#[allow(clippy::too_many_arguments)]
fn separate_bbox_guarded<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &Footprint,
    ab: &Boxed,
    b: &Footprint,
    bb: &Boxed,
    gap: i128,
    guard: Option<&str>,
    taken_guards: &[String],
    names: &[String],
    out: &mut Ordering,
) -> Result<(), Error> {
    let sides: [(&Expr, Bounds, &Expr, Bounds, Direction, bool); 4] = [
        (&a.x1, ab[2], &b.x0, bb[0], Direction::LEFT_TO_RIGHT, true),
        (&b.x1, bb[2], &a.x0, ab[0], Direction::LEFT_TO_RIGHT, false),
        (&a.y1, ab[3], &b.y0, bb[1], Direction::BOTTOM_TO_TOP, true),
        (&b.y1, bb[3], &a.y0, ab[1], Direction::BOTTOM_TO_TOP, false),
    ];
    let mut open = Vec::new();
    for (low, (_, low_most), high, (high_least, _), direction, forward) in sides {
        if let (Some(h), Some(l)) = (high_least, low_most)
            && h - l >= gap
        {
            return Ok(());
        }
        open.push((low, high, direction, forward));
    }
    let can = [
        bb[0].1.zip(ab[2].0).is_none_or(|(h, l)| h - l >= gap),
        ab[0].1.zip(bb[2].0).is_none_or(|(h, l)| h - l >= gap),
        bb[1].1.zip(ab[3].0).is_none_or(|(h, l)| h - l >= gap),
        ab[1].1.zip(bb[3].0).is_none_or(|(h, l)| h - l >= gap),
    ];
    let open: Vec<_> = open
        .into_iter()
        .zip(can)
        .filter(|(_, can)| *can)
        .map(|(o, _)| o)
        .collect();
    let what = format!("{} and {} on {}", a.object(), b.object(), a.layer);
    if open.is_empty() {
        let Some(g) = guard else {
            return Err(Error::Layout(format!(
                "{what}: no array-spaced order keeps them apart"
            )));
        };
        constraints.add_row(row(
            vec![(g.to_string(), 1)],
            0,
            Some(0),
            &format!("{what}: no array-spaced order keeps them apart"),
            names,
            "",
            "",
        )?);
        return Ok(());
    }
    let n = out.made;
    out.made += 1;
    let mut one: Vec<(String, i128)> = Vec::new();
    for (k, (low, high, direction, forward)) in open.iter().enumerate() {
        let z = if open.len() == 1 {
            guard.map(str::to_string)
        } else {
            Some(format!("{OWN}array.{n}.{k}"))
        };
        let d = Wide::new(
            &low.variable,
            &high.variable,
            gap + low.offset - high.offset,
            &format!("{what}, array {gap} nm apart"),
            &[a.object(), b.object()],
        );
        let (x, y, units) = constraints.unpinned(&d.before, &d.after, d.distance);
        let terms = diff_terms(&x, &y);
        let mut r = row(terms, units, None, &d.reason, &d.names, "", "")?;
        if let Some(ref z_lit) = z {
            r = r.with_enforcement(z_lit.clone(), false);
        }
        constraints.add_row(r);
        let items = if *forward {
            vec![a.object().to_string(), b.object().to_string()]
        } else {
            vec![b.object().to_string(), a.object().to_string()]
        };
        let mut guards = taken_guards.to_vec();
        if open.len() > 1 {
            let z_lit = z.expect("disjunction indicator");
            guards.push(z_lit.clone());
            one.push((z_lit, 1));
        }
        // `SpatialOrder` only names graph items or placed objects, never the
        // reserved `"existing geometry"` holder of unheld pre-existing shapes.
        if a.object() != UNHELD && b.object() != UNHELD {
            out.taken.push(Taken {
                guards,
                order: SpatialOrder {
                    direction: EnumValue::from(*direction),
                    items,
                    layers: vec![a.layer.clone()],
                    own: true,
                    ..Default::default()
                },
            });
        }
    }
    if one.len() > 1 {
        out.ties
            .extend(one[1..].iter().rev().map(|(z, _)| z.clone()));
        if let Some(g) = guard {
            one.push((g.to_string(), -1));
            constraints.add_row(row(
                one,
                0,
                Some(0),
                &format!("{what}: one array-spaced order where active"),
                names,
                "",
                "",
            )?);
        } else {
            constraints.add_row(row(
                one,
                1,
                Some(1),
                &format!("{what}: one array-spaced order"),
                names,
                "",
                "",
            )?);
        }
    }
    Ok(())
}

/// Detect array-rule clusters across base vias, cuts drawn before the routing,
/// and all live site alternatives (`cross_clusters`), building the held
/// `Clusters` table for `cross_held` / `cross_orbit_relations` and emitting
/// guarded array-spacing disjunctions for any newly-triggered `(base/before,
/// site)` or `(base, base)` pair not already enforced by single-orbit or base
/// `array_rule::selected`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cross_clusters<S: Solver + Clone>(
    tech: &Tech,
    constraints: &mut Constraints<S>,
    uncond_probe: &mut Constraints<S>,
    rows_at: &Ordered<String, i64>,
    base_footprints: &[Footprint],
    base_before: &[(Footprint, Shape)],
    base_clusters: &Clusters,
    locals: &[Local<S>],
    live: &[usize],
    probes: &mut [Constraints<S>],
    probe_of: &HashMap<usize, usize>,
    all_choices: &[CutChoice],
    out: &mut Ordering,
) -> Result<CrossClusters, Error> {
    let mut arrayed_layers: BTreeSet<String> = BTreeSet::new();
    for f in base_footprints {
        if array_rule::arrayed(tech, &f.layer) {
            arrayed_layers.insert(f.layer.clone());
        }
    }
    for &n in live {
        for f in &locals[n].footprints {
            if array_rule::arrayed(tech, &f.layer) {
                arrayed_layers.insert(f.layer.clone());
            }
        }
    }
    if arrayed_layers.is_empty() {
        return Ok(CrossClusters::default());
    }
    let mut choice_can_two: HashSet<(String, String)> = HashSet::new();
    for c in all_choices {
        for (v, cuts) in &c.members {
            for cut_name in cuts {
                if !array_rule::arrayed(tech, cut_name) {
                    continue;
                }
                let can_two = c.options.iter().any(|opt| {
                    opt.iter().any(|(cut, w)| {
                        cut == cut_name && *w != Way::One && !c.left_out.contains(w)
                    })
                });
                if can_two {
                    choice_can_two.insert((v.clone(), cut_name.clone()));
                }
            }
        }
    }
    let x_anchors: Vec<&str> = rows_at
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| k.starts_with("$frame."))
        .collect();
    let y_anchors: Vec<&str> = rows_at
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| k.starts_with("$row."))
        .collect();
    let x_anchor_diff = anchor_diffs(uncond_probe, &x_anchors)?;
    let y_anchor_diff = anchor_diffs(uncond_probe, &y_anchors)?;
    let mut result = CrossClusters::default();
    let mut and_id = 0usize;
    let mut and_cache: HashMap<Vec<usize>, String> = HashMap::new();
    for layer in arrayed_layers {
        let cut = tech.cut(&layer)?;
        let array_cuts = i128::from(cut.array_cuts);
        let array_space = cut.array_space_nm;
        let past = i128::from(cut.array_reach_nm) + i128::from(tech.grid());
        let single_grow = floor_div_wide(i128::from(cut.size_nm) + i128::from(cut.space_nm) + 1, 2);
        let mut vias: Vec<ClusterVia> = Vec::new();

        // Base routed vias on `layer`.
        let mut base_by_via: Ordered<String, Vec<Footprint>> = Ordered::new();
        for f in base_footprints {
            if f.layer == layer {
                base_by_via
                    .setdefault(f.owner.clone(), Vec::new)
                    .push(f.clone());
            }
        }
        // Collapse base vias whose cuts on `layer` are overridden with the
        // exact same cut geometry by every live alternative of at least one
        // orbit (e.g., dense chains of M4/M5 sites that all form identical
        // `via3`/`via4` arrays) into unconditional `always_site` entries so
        // identical per-orbit cut states never expand the Cartesian product.
        type CutSig = Vec<(
            (String, i128),
            (String, i128),
            (String, i128),
            (String, i128),
        )>;
        let cut_sig = |fs: &[Footprint]| -> CutSig {
            let mut key: CutSig = fs
                .iter()
                .map(|f| {
                    (
                        (f.x0.variable.clone(), f.x0.offset),
                        (f.y0.variable.clone(), f.y0.offset),
                        (f.x1.variable.clone(), f.x1.offset),
                        (f.y1.variable.clone(), f.y1.offset),
                    )
                })
                .collect();
            key.sort();
            key
        };
        let mut live_by_orbit: Ordered<usize, Vec<usize>> = Ordered::new();
        for &n in live {
            live_by_orbit.setdefault(locals[n].orbit, Vec::new).push(n);
        }
        type AlwaysOverride = (CutSig, Vec<Footprint>, Vec<usize>);
        let mut always_base_override: HashMap<String, AlwaysOverride> = HashMap::new();
        let mut conflicted_base_override: HashSet<String> = HashSet::new();
        for (&orb, orb_alts) in live_by_orbit.iter() {
            let first = &locals[orb_alts[0]];
            for (name, fs) in first.changed_base_cuts.iter() {
                if !base_by_via.contains_key(name.as_str())
                    || conflicted_base_override.contains(name.as_str())
                {
                    continue;
                }
                let on_layer: Vec<Footprint> =
                    fs.iter().filter(|f| f.layer == layer).cloned().collect();
                if on_layer.is_empty() {
                    continue;
                }
                let sig = cut_sig(&on_layer);
                let all_match = orb_alts[1..].iter().all(|&m| {
                    locals[m]
                        .changed_base_cuts
                        .get(name.as_str())
                        .is_some_and(|other| {
                            let other_on: Vec<Footprint> =
                                other.iter().filter(|f| f.layer == layer).cloned().collect();
                            !other_on.is_empty() && cut_sig(&other_on) == sig
                        })
                });
                if !all_match {
                    continue;
                }
                if let Some((prev_sig, _, prev_orbs)) = always_base_override.get_mut(name.as_str())
                {
                    if prev_sig != &sig {
                        conflicted_base_override.insert(name.clone());
                    } else if !prev_orbs.contains(&orb) {
                        prev_orbs.push(orb);
                    }
                } else {
                    always_base_override.insert(name.clone(), (sig, on_layer, vec![orb]));
                }
            }
        }
        for name in &conflicted_base_override {
            always_base_override.remove(name.as_str());
        }
        let mut base_boxes_req: Vec<(Footprint, bool)> = Vec::new();
        let mut base_grown_req: Vec<(Footprint, bool)> = Vec::new();
        let mut base_meta: Vec<(String, Vec<Footprint>, Vec<usize>)> = Vec::new();
        for (name, orig_fs) in base_by_via.iter() {
            let (fs, always_orbits) =
                if let Some((_, ov_fs, orbs)) = always_base_override.get(name.as_str()) {
                    (ov_fs.clone(), orbs.clone())
                } else {
                    (orig_fs.clone(), Vec::new())
                };
            let grow = if fs.len() == 1 { single_grow } else { 0 };
            base_boxes_req.push((cuts_bbox(&fs, 0), false));
            base_grown_req.push((cuts_bbox(&fs, grow), false));
            base_meta.push((name.clone(), fs, always_orbits));
        }
        let drawn = array_rule::drawn_groups(tech, &layer, base_before)?;
        for g in &drawn {
            base_boxes_req.push((cuts_bbox(&g.footprints, 0), false));
            base_grown_req.push((cuts_bbox(&g.footprints, 0), false));
        }
        let base_bb = precompute_boxes(uncond_probe, &base_boxes_req)?;
        let base_gb = precompute_boxes(uncond_probe, &base_grown_req)?;
        for (idx, (name, fs, always_orbits)) in base_meta.into_iter().enumerate() {
            let always_site = !always_orbits.is_empty();
            let bbox = base_boxes_req[idx].0.clone();
            let grown_bbox = base_grown_req[idx].0.clone();
            let mut bbox_bounds = base_bb[idx];
            let mut grown_bounds = base_gb[idx];
            let mut x_rel = Vec::new();
            let mut y_rel = Vec::new();
            // For a collapsed `always_site` via, preserve bounds that hold in
            // every live alternative of each overriding orbit (hull across an
            // orbit's alternatives, intersected across orbits and `uncond_probe`).
            for &orb in &always_orbits {
                let orb_alts = live_by_orbit.get(&orb).expect("live orbit");
                let mut orb_bb: Option<Boxed> = None;
                let mut orb_gb: Option<Boxed> = None;
                let mut orb_x_rel: Option<Vec<AnchorRel>> = None;
                let mut orb_y_rel: Option<Vec<AnchorRel>> = None;
                let bb_req = [(bbox.clone(), false)];
                let gb_req = [(grown_bbox.clone(), false)];
                for &a in orb_alts {
                    let probe = &mut probes[probe_of[&a]];
                    let a_bb = precompute_boxes(probe, &bb_req)?[0];
                    let a_gb = precompute_boxes(probe, &gb_req)?[0];
                    let a_xr = anchor_rel(probe, &x_anchors, &grown_bbox.x0, &grown_bbox.x1)?;
                    let a_yr = anchor_rel(probe, &y_anchors, &grown_bbox.y0, &grown_bbox.y1)?;
                    orb_bb = Some(match orb_bb {
                        None => a_bb,
                        Some(acc) => hull_boxed(&acc, &a_bb),
                    });
                    orb_gb = Some(match orb_gb {
                        None => a_gb,
                        Some(acc) => hull_boxed(&acc, &a_gb),
                    });
                    orb_x_rel = Some(match orb_x_rel {
                        None => a_xr,
                        Some(acc) => hull_anchor_rel(&acc, &a_xr),
                    });
                    orb_y_rel = Some(match orb_y_rel {
                        None => a_yr,
                        Some(acc) => hull_anchor_rel(&acc, &a_yr),
                    });
                }
                if let Some(obb) = orb_bb {
                    bbox_bounds = intersect_boxed(&bbox_bounds, &obb);
                }
                if let Some(ogb) = orb_gb {
                    grown_bounds = intersect_boxed(&grown_bounds, &ogb);
                }
                if let Some(oxr) = orb_x_rel {
                    intersect_anchor_rel(&mut x_rel, &oxr);
                }
                if let Some(oyr) = orb_y_rel {
                    intersect_anchor_rel(&mut y_rel, &oyr);
                }
            }
            let fixed_tight = array_rule::tight(&fs, array_space);
            let can_be_tight = fixed_tight
                || (fs.len() == 1 && choice_can_two.contains(&(name.clone(), layer.clone())));
            vias.push(ClusterVia {
                name,
                owner_alt: None,
                orbit: None,
                always_site,
                always_orbits,
                is_before: false,
                before_holders: BTreeSet::new(),
                before_crowded: false,
                cut_count: fs.len() as i128,
                is_block: array_rule::is_block(&fs),
                is_array: array_rule::is_array_on(tech, &layer, &fs),
                fixed_tight,
                can_be_tight,
                bbox,
                grown_bbox,
                bbox_bounds,
                grown_bounds,
                x_rel,
                y_rel,
            });
        }
        let drawn_offset = vias.len();
        for (k, g) in drawn.into_iter().enumerate() {
            let idx = drawn_offset + k;
            let is_block = array_rule::is_block(&g.footprints);
            vias.push(ClusterVia {
                name: format!("$before:{k}"),
                owner_alt: None,
                orbit: None,
                always_site: false,
                always_orbits: Vec::new(),
                is_before: true,
                before_holders: g.holders,
                before_crowded: g.crowded,
                cut_count: g.footprints.len() as i128,
                is_block,
                is_array: g.is_array,
                fixed_tight: g.crowded,
                can_be_tight: g.crowded,
                bbox: base_boxes_req[idx].0.clone(),
                grown_bbox: base_grown_req[idx].0.clone(),
                bbox_bounds: base_bb[idx],
                grown_bounds: base_gb[idx],
                x_rel: Vec::new(),
                y_rel: Vec::new(),
            });
        }

        // Private routed vias (and base vias whose cuts changed in `l`) per
        // live alternative on `layer`.
        for &n in live {
            let l = &locals[n];
            let mut by_via: Ordered<String, Vec<Footprint>> = Ordered::new();
            for f in &l.footprints {
                if f.layer == layer && l.private.contains(&f.owner) {
                    by_via.setdefault(f.owner.clone(), Vec::new).push(f.clone());
                }
            }
            for (name, fs) in l.changed_base_cuts.iter() {
                let on_layer: Vec<Footprint> =
                    fs.iter().filter(|f| f.layer == layer).cloned().collect();
                if on_layer.is_empty() {
                    continue;
                }
                if let Some((always_sig, _, _)) = always_base_override.get(name.as_str())
                    && &cut_sig(&on_layer) == always_sig
                {
                    continue;
                }
                by_via.insert(name.clone(), on_layer);
            }
            if by_via.is_empty() {
                continue;
            }
            let mut req_bb: Vec<(Footprint, bool)> = Vec::new();
            let mut req_gb: Vec<(Footprint, bool)> = Vec::new();
            let mut meta: Vec<(String, Vec<Footprint>)> = Vec::new();
            for (name, fs) in by_via.iter() {
                let grow = if fs.len() == 1 { single_grow } else { 0 };
                req_bb.push((cuts_bbox(fs, 0), false));
                req_gb.push((cuts_bbox(fs, grow), false));
                meta.push((name.clone(), fs.clone()));
            }
            let probe = &mut probes[probe_of[&n]];
            let bb = precompute_boxes(probe, &req_bb)?;
            let gb = precompute_boxes(probe, &req_gb)?;
            for (idx, (name, fs)) in meta.into_iter().enumerate() {
                let fixed_tight = array_rule::tight(&fs, array_space);
                let can_be_tight = fixed_tight
                    || (fs.len() == 1 && choice_can_two.contains(&(name.clone(), layer.clone())));
                let grown = &req_gb[idx].0;
                let x_rel = anchor_rel(probe, &x_anchors, &grown.x0, &grown.x1)?;
                let y_rel = anchor_rel(probe, &y_anchors, &grown.y0, &grown.y1)?;
                vias.push(ClusterVia {
                    name,
                    owner_alt: Some(n),
                    orbit: Some(l.orbit),
                    always_site: false,
                    always_orbits: Vec::new(),
                    is_before: false,
                    before_holders: BTreeSet::new(),
                    before_crowded: false,
                    cut_count: fs.len() as i128,
                    is_block: array_rule::is_block(&fs),
                    is_array: array_rule::is_array_on(tech, &layer, &fs),
                    fixed_tight,
                    can_be_tight,
                    bbox: req_bb[idx].0.clone(),
                    grown_bbox: grown.clone(),
                    bbox_bounds: bb[idx],
                    grown_bounds: gb[idx],
                    x_rel,
                    y_rel,
                });
            }
        }

        let in_base_clusters = |va: &ClusterVia, vb: &ClusterVia| -> bool {
            if va.is_before || vb.is_before {
                let (before_v, routed_v) = if va.is_before { (va, vb) } else { (vb, va) };
                base_clusters
                    .before
                    .get(&(routed_v.name.clone(), layer.clone()))
                    .is_some_and(|b| before_v.before_holders.is_subset(&b.holders))
            } else {
                base_clusters.pairs.contains(&(
                    layer.clone(),
                    BTreeSet::from([va.name.clone(), vb.name.clone()]),
                ))
            }
        };
        let mut vias_within = |i: usize, j: usize, dist: i128| -> Result<bool, Error> {
            let (va, vb) = (&vias[i], &vias[j]);
            if !via_compatible(va, vb) || !boxes_near(&va.grown_bounds, &vb.grown_bounds, dist) {
                return Ok(false);
            }
            match (va.owner_alt, vb.owner_alt) {
                (None, None) => {
                    if separated_by_diffs(uncond_probe, &va.grown_bbox, &vb.grown_bbox, dist)? {
                        return Ok(false);
                    }
                    if va.always_site || vb.always_site {
                        if anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                            || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)
                        {
                            return Ok(false);
                        }
                        let check_orbs: Vec<usize> = match (va.always_site, vb.always_site) {
                            (true, true) => va
                                .always_orbits
                                .iter()
                                .copied()
                                .filter(|o| vb.always_orbits.contains(o))
                                .collect(),
                            (true, false) => va.always_orbits.clone(),
                            (false, true) => vb.always_orbits.clone(),
                            (false, false) => Vec::new(),
                        };
                        for orb in check_orbs {
                            let mut all_sep = true;
                            for &a in live_by_orbit.get(&orb).expect("live orbit") {
                                if !separated_by_diffs(
                                    &mut probes[probe_of[&a]],
                                    &va.grown_bbox,
                                    &vb.grown_bbox,
                                    dist,
                                )? {
                                    all_sep = false;
                                    break;
                                }
                            }
                            if all_sep {
                                return Ok(false);
                            }
                        }
                    }
                    Ok(true)
                }
                (Some(a), Some(b)) if a == b => Ok(!separated_by_diffs(
                    &mut probes[probe_of[&a]],
                    &va.grown_bbox,
                    &vb.grown_bbox,
                    dist,
                )?),
                (None, Some(a)) | (Some(a), None) => {
                    if separated_by_diffs(
                        &mut probes[probe_of[&a]],
                        &va.grown_bbox,
                        &vb.grown_bbox,
                        dist,
                    )? {
                        return Ok(false);
                    }
                    Ok(!(anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                        || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)))
                }
                (Some(_), Some(_)) => {
                    Ok(!(anchors_apart(&va.x_rel, &vb.x_rel, &x_anchor_diff, dist)
                        || anchors_apart(&va.y_rel, &vb.y_rel, &y_anchor_diff, dist)))
                }
            }
        };

        // Per pair `(i, j)`: `(always_new, witnesses)` where `always_new` is
        // true when an unconditional cluster involving at least one
        // `always_site` via triggers `(i, j)` (not already held by `D_uncond`).
        type PairWitnesses = Ordered<(usize, usize), (bool, Vec<BTreeSet<usize>>)>;
        let mut witnesses: PairWitnesses = Ordered::new();
        let record_witness = |witnesses: &mut PairWitnesses,
                              a: usize,
                              b: usize,
                              w: BTreeSet<usize>,
                              uses_always_site: bool| {
            let key = if a < b { (a, b) } else { (b, a) };
            let entry = witnesses.setdefault(key, || (false, Vec::new()));
            if entry.0 {
                return;
            }
            if w.is_empty() {
                if uses_always_site {
                    entry.0 = true;
                    entry.1.clear();
                    return;
                }
                // An empty witness whose pair is NOT in `D_uncond`'s
                // `base_clusters` (and involves no `always_site` via) is
                // unenforced in base lowering; never record it, lest
                // `∅ ⊆ W` subsume real non-empty bridge witnesses before
                // projection discards empty witnesses.
                if !in_base_clusters(&vias[key.0], &vias[key.1]) {
                    return;
                }
            }
            let list = &mut entry.1;
            if list.iter().any(|existing| existing.is_subset(&w)) {
                return;
            }
            list.retain(|existing| !w.is_subset(existing));
            list.push(w);
        };
        // Rule 1: `array` vs any compatible routed via within `past`.
        // Triggers iff both endpoints are active.
        for i in 0..vias.len() {
            if !vias[i].is_array {
                continue;
            }
            for j in 0..vias.len() {
                if i == j || (vias[i].is_before && vias[j].is_before) {
                    continue;
                }
                let uses_always = vias[i].always_site || vias[j].always_site;
                if vias[i].owner_alt.is_none()
                    && vias[j].owner_alt.is_none()
                    && !uses_always
                    && !in_base_clusters(&vias[i], &vias[j])
                {
                    continue;
                }
                if vias_within(i, j, past)? {
                    let mut w = BTreeSet::new();
                    if let Some(a) = vias[i].owner_alt {
                        w.insert(a);
                    }
                    if let Some(b) = vias[j].owner_alt {
                        w.insert(b);
                    }
                    record_witness(&mut witnesses, i, j, w, uses_always);
                }
            }
        }
        // Rule 2: exact co-active connected components of `blocks`
        // (`array_rule::is_block`), including non-block single-cut bridges
        // between distinct direct block components and completing non-bridge
        // neighbors (mirroring `array_rule::arrays_near`). Using the exact
        // same active-block BFS predicate as `project`: edge `(u, v)` triggers
        // under assignment `A` iff some recorded minimal witness `W` satisfies
        // `W ⊆ A`.
        let blocks: Vec<usize> = (0..vias.len()).filter(|&i| vias[i].is_block).collect();
        let non_blocks: Vec<usize> = (0..vias.len()).filter(|&i| !vias[i].is_block).collect();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (bi, &vi) in blocks.iter().enumerate() {
            for (bj, &vj) in blocks.iter().enumerate().skip(bi + 1) {
                if vias_within(vi, vj, past)? {
                    adj[bi].push(bj);
                    adj[bj].push(bi);
                }
            }
        }
        let mut nb_adj: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (bi, &vi) in blocks.iter().enumerate() {
            for &u in &non_blocks {
                if vias_within(vi, u, past)? {
                    nb_adj[bi].push(u);
                }
            }
        }
        let mut bridge_adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); blocks.len()];
        for &u in &non_blocks {
            let hits: Vec<usize> = (0..blocks.len())
                .filter(|&bi| nb_adj[bi].contains(&u))
                .collect();
            if hits.len() < 2 {
                continue;
            }
            let ub = &vias[u].grown_bbox;
            let u_span = (ub.x1.offset - ub.x0.offset).max(ub.y1.offset - ub.y0.offset);
            let bridge_space =
                2 * i128::from(cut.array_reach_nm) + u_span + i128::from(tech.grid());
            for (hi, &bi) in hits.iter().enumerate() {
                let vi = blocks[bi];
                for &bj in &hits[hi + 1..] {
                    let vj = blocks[bj];
                    if vias[vi].name == vias[vj].name {
                        continue;
                    }
                    if vias_within(vi, vj, bridge_space)? {
                        bridge_adj[bi].push((bj, u));
                        bridge_adj[bj].push((bi, u));
                    }
                }
            }
        }
        let mut comp_of: Vec<Option<usize>> = vec![None; blocks.len()];
        let mut comps: Vec<Vec<usize>> = Vec::new();
        for start in 0..blocks.len() {
            if comp_of[start].is_some() {
                continue;
            }
            let cid = comps.len();
            let mut stack = vec![start];
            comp_of[start] = Some(cid);
            let mut members = Vec::new();
            while let Some(u) = stack.pop() {
                members.push(u);
                for &w in &adj[u] {
                    if comp_of[w].is_none() {
                        comp_of[w] = Some(cid);
                        stack.push(w);
                    }
                }
                for &(w, _) in &bridge_adj[u] {
                    if comp_of[w].is_none() {
                        comp_of[w] = Some(cid);
                        stack.push(w);
                    }
                }
            }
            comps.push(members);
        }
        let threshold = array_cuts * array_cuts;
        let nb_cap = |u: usize| -> i128 {
            if vias[u].is_before {
                vias[u].cut_count
            } else {
                2
            }
        };
        for members in &comps {
            let mut by_orbit: Ordered<usize, BTreeSet<usize>> = Ordered::new();
            for &bi in members {
                if let (Some(orb), Some(alt)) = (vias[blocks[bi]].orbit, vias[blocks[bi]].owner_alt)
                {
                    by_orbit.setdefault(orb, BTreeSet::new).insert(alt);
                }
                for &(_, br) in &bridge_adj[bi] {
                    if let (Some(orb), Some(alt)) = (vias[br].orbit, vias[br].owner_alt) {
                        by_orbit.setdefault(orb, BTreeSet::new).insert(alt);
                    }
                }
            }
            let mut orbit_opts: Vec<Vec<Option<usize>>> = Vec::with_capacity(by_orbit.len());
            for (orb, alts) in by_orbit.iter() {
                let mut opts: Vec<Option<usize>> = Vec::new();
                if live
                    .iter()
                    .any(|&n| locals[n].orbit == *orb && !alts.contains(&n))
                {
                    opts.push(None);
                }
                for &a in alts {
                    opts.push(Some(a));
                }
                orbit_opts.push(opts);
            }
            let state_count: usize = orbit_opts
                .iter()
                .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
                .unwrap_or(usize::MAX);
            if state_count > 512 {
                return Err(Error::Layout(format!(
                    "{layer}: too many interacting site cut-array orbits ({}) in one reach group",
                    by_orbit.len()
                )));
            }
            let mut states: Vec<Vec<Option<usize>>> = vec![Vec::new()];
            for opts in &orbit_opts {
                let mut next = Vec::with_capacity(states.len() * opts.len());
                for prev in &states {
                    for &opt in opts {
                        let mut row = prev.clone();
                        row.push(opt);
                        next.push(row);
                    }
                }
                states = next;
            }
            let member_set: HashSet<usize> = members.iter().copied().collect();
            for state in &states {
                let active_alts: BTreeSet<usize> = state.iter().flatten().copied().collect();
                let overridden_names: HashSet<&str> = vias
                    .iter()
                    .filter(|v| v.owner_alt.is_some_and(|a| active_alts.contains(&a)))
                    .map(|v| v.name.as_str())
                    .collect();
                let is_via_active = |idx: usize| {
                    let v = &vias[idx];
                    match v.owner_alt {
                        Some(a) => active_alts.contains(&a),
                        None => v.is_before || !overridden_names.contains(v.name.as_str()),
                    }
                };
                // First find direct block components (over `adj` alone),
                // matching `parent` in `array_rule::arrays_near`, so a
                // non-block touching two already-adjacent blocks stays a
                // non-bridge neighbor rather than a bridge.
                let mut direct_comp: HashMap<usize, usize> = HashMap::new();
                let mut next_dc = 0usize;
                for &start in members {
                    if !is_via_active(blocks[start]) || direct_comp.contains_key(&start) {
                        continue;
                    }
                    let cid = next_dc;
                    next_dc += 1;
                    let mut stack = vec![start];
                    direct_comp.insert(start, cid);
                    while let Some(u) = stack.pop() {
                        for &nb in &adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && !direct_comp.contains_key(&nb)
                            {
                                direct_comp.insert(nb, cid);
                                stack.push(nb);
                            }
                        }
                    }
                }
                // Then merge distinct direct block components across active
                // single-non-block bridges (`bridge_adj`).
                let mut seen: HashSet<usize> = HashSet::new();
                for &start in members {
                    if !is_via_active(blocks[start]) || !seen.insert(start) {
                        continue;
                    }
                    let mut stack = vec![start];
                    let mut ac = Vec::new();
                    let mut ac_bridges: BTreeSet<usize> = BTreeSet::new();
                    let mut ac_bridge_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
                    // Deduplicate by via name so a base via changed by two
                    // co-active orbits (present in both orbits'
                    // `changed_base_cuts`) is never counted twice.
                    let mut block_cuts_by_name: HashMap<&str, i128> = HashMap::new();
                    let mut bridge_caps_by_name: HashMap<&str, i128> = HashMap::new();
                    while let Some(u) = stack.pop() {
                        ac.push(u);
                        let vu = &vias[blocks[u]];
                        let entry = block_cuts_by_name.entry(vu.name.as_str()).or_insert(0);
                        *entry = (*entry).max(vu.cut_count);
                        for &nb in &adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && seen.insert(nb)
                            {
                                stack.push(nb);
                            }
                        }
                        for &(nb, br) in &bridge_adj[u] {
                            if member_set.contains(&nb)
                                && is_via_active(blocks[nb])
                                && is_via_active(br)
                                && direct_comp.get(&u) != direct_comp.get(&nb)
                                && via_compatible(&vias[blocks[u]], &vias[br])
                                && via_compatible(&vias[blocks[nb]], &vias[br])
                            {
                                ac_bridges.insert(br);
                                ac_bridge_edges.insert((blocks[u], br));
                                ac_bridge_edges.insert((blocks[nb], br));
                                let vbr = &vias[br];
                                let entry =
                                    bridge_caps_by_name.entry(vbr.name.as_str()).or_insert(0);
                                *entry = (*entry).max(nb_cap(br));
                                if seen.insert(nb) {
                                    stack.push(nb);
                                }
                            }
                        }
                    }
                    let num_direct_comps = ac
                        .iter()
                        .filter_map(|bi| direct_comp.get(bi))
                        .collect::<HashSet<_>>()
                        .len();
                    let block_sum: i128 = block_cuts_by_name.values().sum();
                    let bridge_cap: i128 = if num_direct_comps >= 2 {
                        let mut caps: Vec<i128> = bridge_caps_by_name
                            .iter()
                            .filter(|(name, _)| !block_cuts_by_name.contains_key(*name))
                            .map(|(_, &cap)| cap)
                            .collect();
                        caps.sort_unstable_by(|a, b| b.cmp(a));
                        caps.into_iter().take(num_direct_comps - 1).sum()
                    } else {
                        0
                    };
                    let cut_sum = block_sum + bridge_cap;
                    if cut_sum + 2 < threshold {
                        continue;
                    }
                    let mut w: BTreeSet<usize> = ac
                        .iter()
                        .filter_map(|&bi| vias[blocks[bi]].owner_alt)
                        .collect();
                    for &br in &ac_bridges {
                        if let Some(a) = vias[br].owner_alt {
                            w.insert(a);
                        }
                    }
                    let ac_has_always = ac.iter().any(|&bi| vias[blocks[bi]].always_site)
                        || ac_bridges.iter().any(|&br| vias[br].always_site);
                    let ac_set: HashSet<usize> = ac.iter().copied().collect();
                    let record_ac = |witnesses: &mut PairWitnesses,
                                     wit: &BTreeSet<usize>,
                                     uses_always: bool| {
                        for &bi in &ac {
                            for &bj in &adj[bi] {
                                if bi < bj && ac_set.contains(&bj) {
                                    let (vi, vj) = (blocks[bi], blocks[bj]);
                                    if vias[vi].name != vias[vj].name
                                        && !(vias[vi].is_before && vias[vj].is_before)
                                    {
                                        record_witness(witnesses, vi, vj, wit.clone(), uses_always);
                                    }
                                }
                            }
                        }
                        for &(vi, br) in &ac_bridge_edges {
                            if vias[vi].name != vias[br].name
                                && !(vias[vi].is_before && vias[br].is_before)
                            {
                                record_witness(witnesses, vi, br, wit.clone(), uses_always);
                            }
                        }
                    };
                    if cut_sum >= threshold {
                        record_ac(&mut witnesses, &w, ac_has_always);
                        continue;
                    }
                    // Near-completion on bridged block components (mirroring
                    // `array_rule::arrays_near`): when `ac` stands within 2
                    // cuts of `n * n` and compatible non-bridge neighbors
                    // supply the remaining cuts, record `ac`'s pairs and its
                    // edges to those neighbors.
                    let mut near_u: Ordered<usize, Vec<usize>> = Ordered::new();
                    for &bi in &ac {
                        let vi = blocks[bi];
                        for &u in &nb_adj[bi] {
                            if ac_bridges.contains(&u) {
                                continue;
                            }
                            let vu = &vias[u];
                            if block_cuts_by_name.contains_key(vu.name.as_str())
                                || bridge_caps_by_name.contains_key(vu.name.as_str())
                            {
                                continue;
                            }
                            let ok = match (vu.orbit, vu.owner_alt) {
                                (Some(ou), Some(au)) => {
                                    !by_orbit.contains_key(&ou) || active_alts.contains(&au)
                                }
                                _ => vu.is_before || !overridden_names.contains(vu.name.as_str()),
                            };
                            if ok && via_compatible(&vias[vi], vu) {
                                near_u.setdefault(u, Vec::new).push(vi);
                            }
                        }
                    }
                    let mut in_state_u: Vec<usize> = Vec::new();
                    let mut in_state_cap_by_name: HashMap<&str, i128> = HashMap::new();
                    let mut extra_by_orbit: Ordered<usize, Vec<usize>> = Ordered::new();
                    for (&u, hits) in near_u.iter() {
                        let vu = &vias[u];
                        let cap = nb_cap(u);
                        if cut_sum + cap >= threshold {
                            let mut w_u = w.clone();
                            if let Some(au) = vu.owner_alt {
                                w_u.insert(au);
                            }
                            let uses_always = ac_has_always || vu.always_site;
                            record_ac(&mut witnesses, &w_u, uses_always);
                            for &vi in hits {
                                if !(vias[vi].is_before && vu.is_before) {
                                    record_witness(&mut witnesses, vi, u, w_u.clone(), uses_always);
                                }
                            }
                        }
                        match (vu.orbit, vu.owner_alt) {
                            (Some(ou), Some(au)) if !active_alts.contains(&au) => {
                                extra_by_orbit.setdefault(ou, Vec::new).push(u);
                            }
                            _ => {
                                in_state_u.push(u);
                                let e = in_state_cap_by_name.entry(vu.name.as_str()).or_insert(0);
                                *e = (*e).max(cap);
                            }
                        }
                    }
                    let in_state_cap: i128 = in_state_cap_by_name.values().sum();
                    let in_state_has_always =
                        ac_has_always || in_state_u.iter().any(|&u| vias[u].always_site);
                    if cut_sum + in_state_cap >= threshold {
                        record_ac(&mut witnesses, &w, in_state_has_always);
                        for &u in &in_state_u {
                            if let Some(hits) = near_u.get(&u) {
                                for &vi in hits {
                                    if !(vias[vi].is_before && vias[u].is_before) {
                                        record_witness(
                                            &mut witnesses,
                                            vi,
                                            u,
                                            w.clone(),
                                            in_state_has_always,
                                        );
                                    }
                                }
                            }
                        }
                    } else if !extra_by_orbit.is_empty() {
                        // Pick at most one extra-orbit alternative per orbit
                        // when combining with `in_state_u` reaches `threshold`.
                        let extra_lists: Vec<Vec<Option<usize>>> = extra_by_orbit
                            .iter()
                            .map(|(_, us)| {
                                let mut opts = vec![None];
                                opts.extend(us.iter().copied().map(Some));
                                opts
                            })
                            .collect();
                        let extra_count: usize = extra_lists
                            .iter()
                            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
                            .unwrap_or(usize::MAX);
                        if extra_count <= 64 {
                            let mut picks: Vec<Vec<Option<usize>>> = vec![Vec::new()];
                            for opts in &extra_lists {
                                let mut next = Vec::with_capacity(picks.len() * opts.len());
                                for prev in &picks {
                                    for &opt in opts {
                                        let mut row = prev.clone();
                                        row.push(opt);
                                        next.push(row);
                                    }
                                }
                                picks = next;
                            }
                            for pick in picks {
                                let chosen_u: Vec<usize> = pick.into_iter().flatten().collect();
                                if chosen_u.is_empty() {
                                    continue;
                                }
                                let mut cap_map = in_state_cap_by_name.clone();
                                for &u in &chosen_u {
                                    let e = cap_map.entry(vias[u].name.as_str()).or_insert(0);
                                    *e = (*e).max(nb_cap(u));
                                }
                                if cut_sum + cap_map.values().sum::<i128>() >= threshold {
                                    let mut w_ext = w.clone();
                                    for &u in &chosen_u {
                                        if let Some(au) = vias[u].owner_alt {
                                            w_ext.insert(au);
                                        }
                                    }
                                    let uses_always = in_state_has_always
                                        || chosen_u.iter().any(|&u| vias[u].always_site);
                                    record_ac(&mut witnesses, &w_ext, uses_always);
                                    for &u in in_state_u.iter().chain(chosen_u.iter()) {
                                        if let Some(hits) = near_u.get(&u) {
                                            for &vi in hits {
                                                if !(vias[vi].is_before && vias[u].is_before) {
                                                    record_witness(
                                                        &mut witnesses,
                                                        vi,
                                                        u,
                                                        w_ext.clone(),
                                                        uses_always,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut held_vias: HashSet<String> = HashSet::new();
        let mut projected_witnesses: Vec<(usize, usize, Vec<BTreeSet<usize>>)> = Vec::new();
        for (&(i, j), (always_enforced, wlist)) in witnesses.iter() {
            let (va, vb) = (&vias[i], &vias[j]);
            let req_gap =
                if va.can_be_tight || vb.can_be_tight || va.before_crowded || vb.before_crowded {
                    past
                } else {
                    i128::from(array_space)
                };
            if *always_enforced {
                let already = !va.always_site && !vb.always_site && in_base_clusters(va, vb);
                if !already {
                    let pair_names = vec![va.name.clone(), vb.name.clone()];
                    separate_bbox_guarded(
                        constraints,
                        &va.bbox,
                        &va.bbox_bounds,
                        &vb.bbox,
                        &vb.bbox_bounds,
                        req_gap,
                        None,
                        &[],
                        &pair_names,
                        out,
                    )?;
                }
                projected_witnesses.push((i, j, vec![BTreeSet::new()]));
                continue;
            }
            let mut non_empty: Vec<BTreeSet<usize>> = Vec::new();
            for w in wlist {
                if w.is_empty() {
                    // Unconditional base/before pair: already held by `D_uncond`.
                    continue;
                }
                non_empty.push(w.clone());
                // Check if already enforced in `D_uncond` or in a single local's
                // own clusters (so we never duplicate an existing array order).
                let already = match (va.owner_alt, vb.owner_alt) {
                    (None, None) => !va.always_site && !vb.always_site && in_base_clusters(va, vb),
                    (None, Some(a1)) | (Some(a1), None) => {
                        let (base_v, priv_v) = if va.owner_alt.is_none() {
                            (va, vb)
                        } else {
                            (vb, va)
                        };
                        if base_v.is_before {
                            locals[a1]
                                .clusters
                                .before
                                .get(&(priv_v.name.clone(), layer.clone()))
                                .is_some_and(|b| base_v.before_holders.is_subset(&b.holders))
                        } else {
                            !base_v.always_site
                                && locals[a1].clusters.pairs.contains(&(
                                    layer.clone(),
                                    BTreeSet::from([base_v.name.clone(), priv_v.name.clone()]),
                                ))
                        }
                    }
                    (Some(a1), Some(a2)) if a1 == a2 => locals[a1].clusters.pairs.contains(&(
                        layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    )),
                    _ => false,
                };
                if already {
                    continue;
                }
                // When a distinct-orbit pair triggers under exactly its two
                // endpoint alternatives, `cross_held` enforces the `b_both`
                // array spacing directly via `result.held.pairs`.
                if let (Some(a1), Some(a2)) = (va.owner_alt, vb.owner_alt)
                    && locals[a1].orbit != locals[a2].orbit
                    && w.len() == 2
                    && w.contains(&a1)
                    && w.contains(&a2)
                {
                    result.held.pairs.insert((
                        layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    ));
                    held_vias.insert(va.name.clone());
                    held_vias.insert(vb.name.clone());
                    continue;
                }
                let w_alts: Vec<usize> = w.iter().copied().collect();
                let w_guards: Vec<String> =
                    w_alts.iter().map(|&a| locals[a].guard.clone()).collect();
                let w_names: Vec<String> = w_alts
                    .iter()
                    .map(|&a| locals[a].choice[0].0.clone())
                    .collect();
                let trigger = match w_alts.as_slice() {
                    [a] => locals[*a].guard.clone(),
                    [a, b] => both(
                        constraints,
                        &mut out.boths,
                        &locals[*a].guard,
                        &locals[*b].guard,
                        &w_names,
                    )?,
                    _ => {
                        if let Some(existing) = and_cache.get(&w_alts) {
                            existing.clone()
                        } else {
                            let z = format!("{OWN}arr_and.{and_id}");
                            and_id += 1;
                            for g in &w_guards {
                                constraints.add_row(row(
                                    vec![(g.clone(), 1), (z.clone(), -1)],
                                    0,
                                    None,
                                    "array cluster conjunction upper bound",
                                    &w_names,
                                    "",
                                    "",
                                )?);
                            }
                            let mut lower_terms: Vec<(String, i128)> =
                                Vec::with_capacity(w_guards.len() + 1);
                            lower_terms.push((z.clone(), 1));
                            for g in &w_guards {
                                lower_terms.push((g.clone(), -1));
                            }
                            let k = i128::try_from(w_guards.len()).expect("a count");
                            constraints.add_row(row(
                                lower_terms,
                                1 - k,
                                None,
                                "array cluster conjunction lower bound",
                                &w_names,
                                "",
                                "",
                            )?);
                            and_cache.insert(w_alts, z.clone());
                            z
                        }
                    }
                };
                separate_bbox_guarded(
                    constraints,
                    &va.bbox,
                    &va.bbox_bounds,
                    &vb.bbox,
                    &vb.bbox_bounds,
                    req_gap,
                    Some(&trigger),
                    &w_guards,
                    &w_names,
                    out,
                )?;
            }
            if !non_empty.is_empty() {
                projected_witnesses.push((i, j, non_empty));
            }
        }
        if !held_vias.is_empty() {
            result.held.gaps.insert(layer.clone(), (array_space, past));
            for v in &vias {
                if !v.is_before && v.can_be_tight && held_vias.contains(&v.name) {
                    result.held.tight.insert((v.name.clone(), layer.clone()));
                }
            }
        }

        result.layers.push(LayerClusters {
            layer,
            array_space,
            past,
            vias,
            witnesses: projected_witnesses,
        });
    }
    Ok(result)
}

impl CrossClusters {
    /// Project only the winning active alternatives' array clusters into `out`
    /// so `decided.clusters` matches the materialized plain graph.
    pub(crate) fn project(&self, active_set: &HashSet<usize>, out: &mut Clusters) {
        for lc in &self.layers {
            let active_pairs: Vec<(usize, usize)> = lc
                .witnesses
                .iter()
                .filter_map(|(i, j, wlist)| {
                    wlist
                        .iter()
                        .any(|w| w.iter().all(|a| active_set.contains(a)))
                        .then_some((*i, *j))
                })
                .collect();
            if active_pairs.is_empty() {
                continue;
            }
            out.gaps.insert(lc.layer.clone(), (lc.array_space, lc.past));
            for v in &lc.vias {
                if !v.is_before
                    && v.fixed_tight
                    && v.owner_alt.is_none_or(|a| active_set.contains(&a))
                {
                    out.tight.insert((v.name.clone(), lc.layer.clone()));
                }
            }
            for (i, j) in active_pairs {
                let (va, vb) = (&lc.vias[i], &lc.vias[j]);
                if va.is_before || vb.is_before {
                    let (before_v, routed_v) = if va.is_before { (va, vb) } else { (vb, va) };
                    let key = (routed_v.name.clone(), lc.layer.clone());
                    let had = out.before.get(&key).cloned().unwrap_or_default();
                    let mut holders = had.holders;
                    holders.extend(before_v.before_holders.iter().cloned());
                    out.before.insert(
                        key,
                        Before {
                            holders,
                            crowded: had.crowded || before_v.before_crowded,
                        },
                    );
                } else {
                    out.pairs.insert((
                        lc.layer.clone(),
                        BTreeSet::from([va.name.clone(), vb.name.clone()]),
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "clusters_tests.rs"]
mod tests;
