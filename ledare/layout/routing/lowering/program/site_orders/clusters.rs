// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The arrays that vias of several sites' alternatives, of the base and of
//! what is drawn before the routing make together (`cross_clusters`), which
//! neither the base's selection nor an alternative's own
//! (`array_rule::selected`) reads. On each arrayed cut layer: its vias and
//! where each may stand (`vias`); the pairs of them that the arrays' rule
//! holds apart, each with the alternatives that it takes (`witnesses`); and
//! those pairs held by rows of the solve (`Holding`) or handed to
//! `cross_held`. After the solve, the pairs of the alternatives that it
//! takes (`CrossClusters::project`).

mod vias;
mod witnesses;

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use constraints::{Constraints, row};
use exact::{Ordered, floor_div_wide};
use graph_order::UNHELD;
use graph_rust_proto::ledare::routing::SpatialOrder;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use metric::Solver;
use placing::{Expr, Footprint, Wide};
use results::{Clusters, CutChoice, Way};
use shapes::Shape;
use tech::Tech;

use super::{Bounds, Boxed, Ordering, Taken, diff_terms, merge_before};
use crate::Error;
use crate::site_locals::Local;
use crate::site_symmetry::{OWN, both};
use vias::{AnchorRel, Anchors, ClusterVia, layer_vias};
use witnesses::{Witness, Witnesses, witnesses};

/// What `cross_clusters` finds the arrays among.
pub(crate) struct Among<'a, S: Solver + Clone> {
    pub tech: &'a Tech,
    /// Where each row and frame stands, by its anchor's name.
    pub rows_at: &'a Ordered<String, i64>,
    /// The base's footprints, and its cuts drawn before the routing.
    pub base_footprints: &'a [Footprint],
    pub base_before: &'a [(Footprint, Shape)],
    /// What the base's own selection holds apart already.
    pub base_clusters: &'a Clusters,
    pub locals: &'a [Local<S>],
    /// The alternatives that may be taken, by their places in `locals`.
    pub live: &'a [usize],
    /// The choices of the vias' cuts, the base's and the alternatives'.
    pub all_choices: &'a [CutChoice],
}

/// The models of differences that `cross_clusters` asks for bounds: the
/// base's, which hold whatever is taken (`uncond`), and each live
/// alternative's (`each`, at the place that `probe_of` gives it).
pub(crate) struct Probes<'a, S: Solver + Clone> {
    pub uncond: &'a mut Constraints<S>,
    pub each: &'a mut [Constraints<S>],
    pub probe_of: &'a HashMap<usize, usize>,
}

impl<S: Solver + Clone> Probes<'_, S> {
    /// The live alternative `n`'s.
    fn of(&mut self, n: usize) -> &mut Constraints<S> {
        &mut self.each[self.probe_of[&n]]
    }
}

/// `among` as every layer reads it.
struct Setting<'a, S: Solver + Clone> {
    among: &'a Among<'a, S>,
    live_by_orbit: Ordered<usize, Vec<usize>>,
    /// The vias, each with a cut layer, of whose cuts there a choice may take
    /// two.
    two_cuts: HashSet<(String, String)>,
    /// The frames' anchors, in x, and the rows', in y.
    frames: Anchors<'a>,
    rows: Anchors<'a>,
}

impl<'a, S: Solver + Clone> Setting<'a, S> {
    fn of(among: &'a Among<'a, S>, uncond: &mut Constraints<S>) -> Result<Self, Error> {
        let mut live_by_orbit: Ordered<usize, Vec<usize>> = Ordered::new();
        for &n in among.live {
            live_by_orbit
                .setdefault(among.locals[n].orbit, Vec::new)
                .push(n);
        }
        Ok(Setting {
            among,
            live_by_orbit,
            two_cuts: two_cuts(among),
            frames: Anchors::of(among.rows_at, "$frame.", uncond)?,
            rows: Anchors::of(among.rows_at, "$row.", uncond)?,
        })
    }

    /// The live alternatives of `orbit`, one that has some.
    fn alternatives_of(&self, orbit: usize) -> &[usize] {
        self.live_by_orbit.get(&orbit).expect("live orbit")
    }

    /// The bounds of the box `grown` from the frames' anchors, in x, and from
    /// the rows', in y, by `probe`.
    fn anchored(
        &self,
        probe: &mut Constraints<S>,
        grown: &Footprint,
    ) -> Result<(Vec<AnchorRel>, Vec<AnchorRel>), Error> {
        Ok((
            self.frames.rel(probe, &grown.x0, &grown.x1)?,
            self.rows.rel(probe, &grown.y0, &grown.y1)?,
        ))
    }
}

/// The vias with a cut layer of whose cuts there a choice may take two
/// (`Setting::two_cuts`).
fn two_cuts<S: Solver + Clone>(among: &Among<'_, S>) -> HashSet<(String, String)> {
    let mut found: HashSet<(String, String)> = HashSet::new();
    for c in among.all_choices {
        for (v, cuts) in &c.members {
            for cut_name in cuts {
                if !array_rule::arrayed(among.tech, cut_name) {
                    continue;
                }
                let can_two = c.options.iter().any(|opt| {
                    opt.iter().any(|(cut, w)| {
                        cut == cut_name && *w != Way::One && !c.left_out.contains(w)
                    })
                });
                if can_two {
                    found.insert((v.clone(), cut_name.clone()));
                }
            }
        }
    }
    found
}

/// The arrays' rule on one arrayed cut layer, `name`, in nm.
struct ArrayLayer<'a> {
    name: &'a str,
    /// The space that it asks between the cuts of an array.
    space: i64,
    reach: i128,
    /// A grid step past its reach.
    past: i128,
    /// The cuts of an array of `n * n`.
    full: i128,
    /// By how much the box of a single cut reaches further on each side for
    /// the second cut that its via may take.
    second: i128,
}

impl<'a> ArrayLayer<'a> {
    fn of(tech: &Tech, name: &'a str) -> Result<ArrayLayer<'a>, Error> {
        let cut = tech.cut(name)?;
        let (n, reach) = (i128::from(cut.array_cuts), i128::from(cut.array_reach_nm));
        Ok(ArrayLayer {
            name,
            space: cut.array_space_nm,
            reach,
            past: reach + i128::from(tech.grid()),
            full: n * n,
            second: floor_div_wide(i128::from(cut.size_nm) + i128::from(cut.space_nm) + 1, 2),
        })
    }

    /// By how much the box of a routed via's `cuts` is grown on each side.
    fn grow(&self, cuts: &[Footprint]) -> i128 {
        if cuts.len() == 1 { self.second } else { 0 }
    }
}

/// One layer's vias and the pairs of them that the rule holds apart.
struct LayerClusters {
    layer: String,
    array_space: i64,
    past: i128,
    vias: Vec<ClusterVia>,
    /// Minimal non-empty active-alternative witness sets per triggered pair
    /// `(i, j)`. Empty-witness `(base, base)` / `(base, before)` pairs are
    /// already carried by `D_uncond`'s `orders.clustered`.
    witnesses: Vec<(usize, usize, Vec<Witness>)>,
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

/// Detect array-rule clusters across base vias, cuts drawn before the routing,
/// and all live site alternatives (`cross_clusters`), building the held
/// `Clusters` table for `cross_held` / `cross_orbit_relations` and emitting
/// guarded array-spacing disjunctions for any newly-triggered `(base/before,
/// site)` or `(base, base)` pair not already enforced by single-orbit or base
/// `array_rule::selected`.
pub(crate) fn cross_clusters<S: Solver + Clone>(
    among: &Among<'_, S>,
    constraints: &mut Constraints<S>,
    probes: &mut Probes<'_, S>,
    out: &mut Ordering,
) -> Result<CrossClusters, Error> {
    let arrayed_layers: BTreeSet<&str> = among
        .base_footprints
        .iter()
        .chain(among.live.iter().flat_map(|&n| &among.locals[n].footprints))
        .map(|f| f.layer.as_str())
        .filter(|layer| array_rule::arrayed(among.tech, layer))
        .collect();
    if arrayed_layers.is_empty() {
        return Ok(CrossClusters::default());
    }
    let setting = Setting::of(among, probes.uncond)?;
    let mut holding = Holding {
        among,
        constraints,
        out,
        conjunctions: HashMap::new(),
        held: Clusters::default(),
    };
    let mut layers = Vec::new();
    for name in arrayed_layers {
        let layer = ArrayLayer::of(among.tech, name)?;
        let vias = layer_vias(&setting, &layer, probes)?;
        let found = witnesses(&setting, &layer, &vias, probes)?;
        let witnesses = holding.layer_held(&layer, &vias, &found)?;
        layers.push(LayerClusters {
            layer: name.to_string(),
            array_space: layer.space,
            past: layer.past,
            vias,
            witnesses,
        });
    }
    Ok(CrossClusters {
        held: holding.held,
        layers,
    })
}

/// Whether `clusters` hold the entries `a` and `b` on `layer` apart.
fn pair_held(clusters: &Clusters, layer: &str, a: &ClusterVia, b: &ClusterVia) -> bool {
    let (before, routed) = if a.is_before() { (a, b) } else { (b, a) };
    match &before.before {
        Some(before) => clusters
            .before
            .get(&(routed.name.clone(), layer.to_string()))
            .is_some_and(|b| before.holders.is_subset(&b.holders)),
        None => clusters.pairs.contains(&named_pair(layer, a, b)),
    }
}

/// The vias `a` and `b` on `layer`, as `Clusters::pairs` names them.
fn named_pair(layer: &str, a: &ClusterVia, b: &ClusterVia) -> (String, BTreeSet<String>) {
    (
        layer.to_string(),
        BTreeSet::from([a.name.clone(), b.name.clone()]),
    )
}

/// The pairs that the rule holds apart, held layer by layer in the solve's
/// `constraints` and the orders `out`.
struct Holding<'a, S: Solver + Clone> {
    among: &'a Among<'a, S>,
    constraints: &'a mut Constraints<S>,
    out: &'a mut Ordering,
    /// The binaries made that are 1 where each of three or more alternatives
    /// is taken, by the alternatives.
    conjunctions: HashMap<Vec<usize>, String>,
    /// What `cross_held` holds apart (`CrossClusters::held`).
    held: Clusters,
}

impl<S: Solver + Clone> Holding<'_, S> {
    /// The pairs `found` among `vias`, those of `layer`, held apart; and each
    /// of them with its sets of alternatives, as `CrossClusters` keeps it.
    fn layer_held(
        &mut self,
        layer: &ArrayLayer<'_>,
        vias: &[ClusterVia],
        found: &Witnesses<'_>,
    ) -> Result<Vec<(usize, usize, Vec<Witness>)>, Error> {
        let mut held_vias: HashSet<&str> = HashSet::new();
        let mut projected: Vec<(usize, usize, Vec<Witness>)> = Vec::new();
        for (&(i, j), witnessed) in found.pairs.iter() {
            let pair = (&vias[i], &vias[j]);
            if witnessed.always {
                let (a, b) = pair;
                let already = !a.always_site()
                    && !b.always_site()
                    && pair_held(self.among.base_clusters, layer.name, a, b);
                if !already {
                    let names = [a.name.clone(), b.name.clone()];
                    self.apart(layer, pair, None, &[], &names)?;
                }
                projected.push((i, j, vec![Witness::new()]));
                continue;
            }
            // Unconditional base/before pair: already held by `D_uncond`.
            let sets: Vec<Witness> = witnessed
                .sets
                .iter()
                .filter(|w| !w.is_empty())
                .cloned()
                .collect();
            for witness in &sets {
                if self.held_already(layer, pair) {
                    continue;
                }
                if self.left_to_cross_held(layer, pair, witness) {
                    self.held
                        .pairs
                        .insert(named_pair(layer.name, pair.0, pair.1));
                    held_vias.extend([pair.0.name.as_str(), pair.1.name.as_str()]);
                    continue;
                }
                self.apart_where(layer, pair, witness)?;
            }
            if !sets.is_empty() {
                projected.push((i, j, sets));
            }
        }
        if !held_vias.is_empty() {
            let gaps = (layer.space, layer.past);
            self.held.gaps.insert(layer.name.to_string(), gaps);
            for v in vias {
                if !v.is_before() && v.can_be_tight && held_vias.contains(v.name.as_str()) {
                    let tight = (v.name.clone(), layer.name.to_string());
                    self.held.tight.insert(tight);
                }
            }
        }
        Ok(projected)
    }

    /// Check if already enforced in `D_uncond` or in a single local's
    /// own clusters (so we never duplicate an existing array order).
    fn held_already(&self, layer: &ArrayLayer<'_>, (a, b): (&ClusterVia, &ClusterVia)) -> bool {
        let clusters = match (a.owner_alt, b.owner_alt) {
            (None, None) => self.among.base_clusters,
            (None, Some(n)) | (Some(n), None) => &self.among.locals[n].clusters,
            (Some(n), Some(m)) if n == m => &self.among.locals[n].clusters,
            (Some(_), Some(_)) => return false,
        };
        !a.always_site() && !b.always_site() && pair_held(clusters, layer.name, a, b)
    }

    /// Whether `cross_held` holds the vias of the pair apart, by `held.pairs`,
    /// where `witness` is taken: exactly two alternatives, of two orbits, that
    /// draw one of the vias each, with every cut that it has there. Whether two
    /// vias need holding apart, `cross_held` reads off the shapes that the
    /// graph without sites lacks alone (`Local::footprints`), so not off the
    /// cuts of a base via that the alternative leaves where they are, as where
    /// it changes a pad of the via.
    fn left_to_cross_held(
        &self,
        layer: &ArrayLayer<'_>,
        (a, b): (&ClusterVia, &ClusterVia),
        witness: &Witness,
    ) -> bool {
        let (Some(n), Some(m)) = (a.owner_alt, b.owner_alt) else {
            return false;
        };
        let locals = self.among.locals;
        let draws_all = |n: usize, via: &ClusterVia| {
            let of_via = |f: &&Footprint| f.owner == via.name && f.layer == layer.name;
            locals[n].footprints.iter().filter(of_via).count() as i128 == via.cut_count
        };
        locals[n].orbit != locals[m].orbit
            && *witness == Witness::from([n, m])
            && draws_all(n, a)
            && draws_all(m, b)
    }

    /// The vias of `pair` held apart where each alternative of `witness` is
    /// taken.
    fn apart_where(
        &mut self,
        layer: &ArrayLayer<'_>,
        pair: (&ClusterVia, &ClusterVia),
        witness: &Witness,
    ) -> Result<(), Error> {
        let taken = || witness.iter().map(|&n| &self.among.locals[n]);
        let guards: Vec<String> = taken().map(|l| l.guard.clone()).collect();
        let names: Vec<String> = taken().map(|l| l.choice[0].0.clone()).collect();
        let trigger = match guards.as_slice() {
            [a] => a.clone(),
            [a, b] => both(self.constraints, &mut self.out.boths, a, b, &names)?,
            _ => self.each_taken(witness, &guards, &names)?,
        };
        self.apart(layer, pair, Some(&trigger), &guards, &names)
    }

    /// The binary that is 1 exactly where each alternative of `witness`,
    /// whose binaries are `guards`, is taken: one for each such set.
    fn each_taken(
        &mut self,
        witness: &Witness,
        guards: &[String],
        names: &[String],
    ) -> Result<String, Error> {
        let key: Vec<usize> = witness.iter().copied().collect();
        if let Some(existing) = self.conjunctions.get(&key) {
            return Ok(existing.clone());
        }
        let z = format!("{OWN}arr_and.{}", self.conjunctions.len());
        for g in guards {
            self.constraints.add_row(row(
                vec![(g.clone(), 1), (z.clone(), -1)],
                0,
                None,
                "array cluster conjunction upper bound",
                names,
                "",
                "",
            )?);
        }
        let mut lower_terms: Vec<(String, i128)> = vec![(z.clone(), 1)];
        lower_terms.extend(guards.iter().map(|g| (g.clone(), -1)));
        let k = i128::try_from(guards.len()).expect("a count");
        self.constraints.add_row(row(
            lower_terms,
            1 - k,
            None,
            "array cluster conjunction lower bound",
            names,
            "",
            "",
        )?);
        self.conjunctions.insert(key, z.clone());
        Ok(z)
    }

    /// The vias of `pair` held as far apart as the rule asks where `guard`
    /// is 1, or always (`separate_bbox_guarded`).
    fn apart(
        &mut self,
        layer: &ArrayLayer<'_>,
        (a, b): (&ClusterVia, &ClusterVia),
        guard: Option<&str>,
        taken_guards: &[String],
        names: &[String],
    ) -> Result<(), Error> {
        let gap = if a.can_be_tight || b.can_be_tight {
            layer.past
        } else {
            i128::from(layer.space)
        };
        separate_bbox_guarded(
            self.constraints,
            &a.bbox,
            &a.bounds.bbox,
            &b.bbox,
            &b.bounds.bbox,
            gap,
            guard,
            taken_guards,
            names,
            self.out,
        )
    }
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
                if !v.is_before()
                    && v.fixed_tight
                    && v.owner_alt.is_none_or(|a| active_set.contains(&a))
                {
                    out.tight.insert((v.name.clone(), lc.layer.clone()));
                }
            }
            for (i, j) in active_pairs {
                let (va, vb) = (&lc.vias[i], &lc.vias[j]);
                let (before, routed) = if va.is_before() { (va, vb) } else { (vb, va) };
                if let Some(before) = &before.before {
                    let key = (routed.name.clone(), lc.layer.clone());
                    merge_before(out, key, before);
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
