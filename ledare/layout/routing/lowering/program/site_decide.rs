// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The decide pass of a graph of sites, in one solve
//! (proposals/lowering_construction_choices.md, §2; decisions/routing.md,
//! "A graph's sites are chosen in the decide pass's one solve, ..."): the
//! graph without sites assembled once, its differences frozen (`D_uncond`);
//! each orbit's alternative's own model, assembled once against it
//! (`site_locals`); the sites' binaries, one of each site's 1 and an
//! orbit's sites' alike (`site_symmetry`); each alternative's own rows held
//! where its binary is 1, its private coordinates 0 where it isn't, its
//! wire length and extent counted where it is; the one keep-off of the
//! graph's footprints and every alternative's (`keep_off::kept_off_guarded`),
//! the graph's arrays and open orders as the decide pass states them, each
//! alternative's orders held where it is taken, two orbits' alternatives'
//! where both are (`site_orders`), every via's choice of its cuts, a
//! site's via's taken exactly where its alternative is, and every pad's
//! side (`via_rows::choose_cuts_guarded`); and one solve under the
//! objective's levels, the tiers of the alternatives below every other
//! term, the sites' binaries' ties before every other binary's. What it
//! decided is given of the graph that its choice of alternatives makes
//! (`Projected`), each value of that graph's, which `passes` draws or carries
//! in its decision, unchanged.

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, row};
use exact::Ordered;
use graph_footprints::{assembled, natural_single_cuts};
use graph_order::Holders;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use keep_off::{Before, Guarded, GuardedFootprint, Moves, classifying, kept_off_guarded};
use metric::Solver;
use placing::{Footprint, Wide};
use reading::RowsHeld;
use request::Request;
use results::{Clusters, Crossing, CutChoice, DecidedBounds, SideDecided, SideTaken};
use shapes::Shape;
use sites::Sites;
use statements::{single_nets, single_vias};
use tech::Tech;
use via_rows::{CoupledGroup, Guards, OptionRows, Pick, choose_cuts_guarded};

pub use crate::site_locals::Given;
use crate::site_locals::{DeadKind, Local, NearLocal, Uncond, local, own_landings};
use crate::site_orders::{
    Boxed, Inactive, Ordering, Side, Spacing, cross_clusters, cross_held, cross_orbit_relations,
    offered_held, precompute_boxes,
};
use crate::site_symmetry::{one_of_each, orbits_bound, tiers};
use crate::{Decided, Discovery, Error, How};

/// What the decide pass of a graph of sites decided (`Projected`), of the
/// graph that its choice of alternatives makes: each site's alternative,
/// by the site's name, in the sites' order; what it decided, every value of
/// that graph's (the choices' options, the orders, the bounds, the
/// clusters, the crossings, the sides and the point); the un-expanded
/// choices of the taken alternatives' vias' cuts (to append to the base
/// census's choices); and the alternatives' vias that those offer, with
/// their cuts, and that a statement keeps at one cut.
pub struct Projected {
    pub site_choices: Ordered<String, String>,
    pub decided: Box<Decided>,
    pub choices: Vec<CutChoice>,
    pub coupled: Vec<CoupledGroup>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
}

/// Every via of `graph` that joins two conductors and is not on a net kept
/// single whole (`fallback_targets`), with its cut layers and which of them
/// a statement keeps at one cut: used when the base single-cut census cannot
/// hold (or restricted via `only` to base vias on `site_nets` that the
/// single-cut census did not already pick up).
#[allow(clippy::type_complexity)]
pub fn fallback_targets(
    request: &Request,
    graph: &Graph,
    tech: &Tech,
    only: Option<(&BTreeSet<String>, &BTreeSet<String>)>,
) -> Result<(Ordered<String, BTreeSet<String>>, BTreeSet<String>), Error> {
    let read = reading::read(
        request,
        graph,
        &request.pins,
        request.objects.as_ref(),
        tech,
    )?;
    let single = single_nets(&request.stated);
    let named: BTreeSet<String> = single_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut targets: Ordered<String, BTreeSet<String>> = Ordered::new();
    let mut stated: BTreeSet<String> = BTreeSet::new();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let net = read.nets.get(via.name.as_str());
        if net.is_some_and(|net| single.contains(net)) {
            continue;
        }
        if let Some((nets, known)) = only
            && (known.contains(&via.name) || !net.is_some_and(|net| nets.contains(net)))
        {
            continue;
        }
        let cuts = natural_single_cuts(&read, &request.pins, via)?;
        if cuts.is_empty() {
            continue;
        }
        if named.contains(&via.name) {
            stated.insert(via.name.clone());
        }
        targets.insert(via.name.clone(), cuts);
    }
    Ok((targets, stated))
}

/// The nets of the base graph `base` that any site alternative of `sites`
/// touches (`site_nets`): every base node named as a segment end, an access
/// pin, or a via's `at` or `on` track end.
pub fn site_nets(
    request: &Request,
    base: &Graph,
    sites: &Sites<'_>,
    tech: &Tech,
) -> Result<BTreeSet<String>, Error> {
    let read = reading::read(request, base, &request.pins, request.objects.as_ref(), tech)?;
    let mut named: BTreeSet<&str> = BTreeSet::new();
    for alternative in sites.graph.sites.iter().flat_map(|s| &s.alternatives) {
        for s in &alternative.segments {
            named.extend([s.start.as_str(), s.end.as_str()]);
        }
        for a in &alternative.accesses {
            named.insert(&a.pin);
        }
        for n in &alternative.nodes {
            if let Some(Kind::Via(v)) = &n.kind {
                named.extend(v.at.iter().map(String::as_str));
                if let Some(on) = v.on.as_option() {
                    named.extend([on.first.as_str(), on.second.as_str()]);
                }
            }
        }
    }
    Ok(named
        .into_iter()
        .filter_map(|n| read.nets.get(n).cloned())
        .collect())
}

/// The fault of a model whose solve took no alternative of a site, which
/// its one-hot row holds.
fn fault(text: String) -> Error {
    Error::Metric(metric::Error::Fault(text))
}

/// Whether the solve's `point` sets the binary `b`.
fn set(point: &HashMap<String, i128>, b: &str) -> bool {
    point.get(b).copied().unwrap_or(0) > 0
}

/// The rows of `local`, an alternative's own, that `D_uncond` lacks
/// (`local_rows`): each difference that names a variable that `D_uncond`
/// lacks, or that its differences don't prove; each row that names one, or
/// that `D_uncond`'s rows don't hold as it stands; each held where the
/// alternative's binary is 1. Its private variables, `private`, 0 where it
/// is 0. Its wire length's and extent's terms beyond `D_uncond`'s, each
/// one variable of the solve's own, equal to them where it is 1 and 0
/// where it isn't. Its coordinates' ties after `D_uncond`'s.
fn local_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    local: &mut Local<S>,
    private: &BTreeSet<String>,
    n: usize,
) -> Result<(), Error> {
    let g = local.guard.clone();
    let site = local.choice[0].0.clone();
    let grid = i128::from(constraints.grid);
    let pinned = constraints.pinned.clone();
    let mut probe = local.probe.take();
    let mut var_bounds_cache: HashMap<String, (Option<i128>, Option<i128>)> = HashMap::new();
    let mut var_grid_bounds = |v: &str| -> Result<(Option<i128>, Option<i128>), Error> {
        if v == "$zero" {
            return Ok((Some(0), Some(0)));
        }
        if let Some(&at) = pinned.get(v) {
            let u = exact::floor_div_wide(i128::from(at), grid);
            return Ok((Some(u), Some(u)));
        }
        if let Some(&found) = var_bounds_cache.get(v) {
            return Ok(found);
        }
        let found = match probe.as_mut() {
            Some(p) => {
                let (lo, hi) = p.between("$zero", v)?;
                (
                    lo.map(|nm| -exact::floor_div_wide(-nm, grid)),
                    hi.map(|nm| exact::floor_div_wide(nm, grid)),
                )
            }
            None => (None, None),
        };
        var_bounds_cache.insert(v.to_string(), found);
        Ok(found)
    };
    let is_zero_when_off = |v: &str| v == "$zero" || private.contains(v);
    for e in &local.edges {
        let known = |v: &str| v == "$zero" || uncond.variables.contains(v);
        if known(&e.before) && known(&e.after) {
            let key = (e.before.clone(), e.after.clone());
            if uncond.edges.get(&key).is_some_and(|d| *d >= e.distance) {
                continue;
            }
            let (least, _) = frozen.between(&e.before, &e.after)?;
            if least.is_some_and(|l| l >= i128::from(e.distance)) {
                continue;
            }
        }
        let (a, b, units) = constraints.unpinned(&e.before, &e.after, i128::from(e.distance));
        let mut terms: Vec<(String, i128)> = Vec::new();
        if a != b {
            if b != "$zero" {
                terms.push((b.clone(), 1));
            }
            if a != "$zero" {
                terms.push((a.clone(), -1));
            }
        }
        // When both endpoints vanish whenever `g == 0` (private variables or
        // `$zero`), `b - a - units * g >= 0` is 100% equivalent to
        // `g => b - a >= units` AND stays unconditional in CP-SAT's LP
        // relaxation.
        if is_zero_when_off(&a) && is_zero_when_off(&b) {
            let mut lp_terms = terms.clone();
            if units != 0 {
                lp_terms.push((g.clone(), -units));
            }
            match row(lp_terms, 0, None, &e.reason, &e.names, "", &e.source) {
                Ok(made) => {
                    constraints.add_row(made);
                    continue;
                }
                Err(metric::Error::Refused(_)) => {}
                Err(err) => return Err(err.into()),
            }
        }
        constraints.add_row(
            row(terms, units, None, &e.reason, &e.names, "", &e.source)?
                .with_enforcement(g.clone(), false),
        );
    }
    for r in &local.sums {
        let known = r.terms.iter().all(|(v, _)| uncond.variables.contains(v));
        if known && uncond.sums.contains(&crate::site_locals::row_key(r)) {
            continue;
        }
        let mut made = r.clone();
        if made.enforcement.is_some() {
            return Err(fault(format!(
                "{}: an alternative's row enforced before its site's binary: a fault of the \
                 lowering's own, not of the request",
                r.reason
            )));
        }
        made.enforcement = Some((g.clone(), false));
        constraints.add_row(made);
    }
    for v in private {
        if metric::binary(v) {
            continue;
        }
        let (lo, hi) = var_grid_bounds(v)?;
        let mut bounded = false;
        if let (Some(lo), Some(hi)) = (lo, hi) {
            if lo == hi {
                let mut terms = vec![(v.clone(), 1)];
                if lo != 0 {
                    terms.push((g.clone(), -lo));
                }
                if let Ok(made) = row(
                    terms,
                    0,
                    Some(0),
                    &format!("{v} at {lo} when drawn, 0 otherwise"),
                    std::slice::from_ref(&site),
                    "",
                    "",
                ) {
                    constraints.add_row(made);
                    bounded = true;
                }
            } else {
                let mut lo_terms = vec![(v.clone(), 1)];
                if lo != 0 {
                    lo_terms.push((g.clone(), -lo));
                }
                let mut hi_terms = vec![(v.clone(), -1)];
                if hi != 0 {
                    hi_terms.push((g.clone(), hi));
                }
                if let (Ok(r_lo), Ok(r_hi)) = (
                    row(
                        lo_terms,
                        0,
                        None,
                        &format!("{v} lower bound when drawn, 0 otherwise"),
                        std::slice::from_ref(&site),
                        "",
                        "",
                    ),
                    row(
                        hi_terms,
                        0,
                        None,
                        &format!("{v} upper bound when drawn, 0 otherwise"),
                        std::slice::from_ref(&site),
                        "",
                        "",
                    ),
                ) {
                    constraints.add_row(r_lo);
                    constraints.add_row(r_hi);
                    bounded = true;
                }
            }
        }
        if !bounded {
            constraints.add_row(
                row(
                    vec![(v.clone(), 1)],
                    0,
                    Some(0),
                    &format!("{v} at 0 where its alternative isn't drawn"),
                    std::slice::from_ref(&site),
                    "",
                    "",
                )?
                .with_enforcement(g.clone(), true),
            );
        }
    }
    // Its wire length and extent beyond D_uncond's, the cell's box's terms
    // the graph's own (`box_terms`). Substitute any pinned variables into a
    // constant offset and emit unconditional LP-visible bounds
    // `lo_tot * g <= total <= hi_tot * g` from `probe` so CP-SAT's LP
    // relaxation sees each site alternative's wirelength tightly at the root.
    for (which, own, base) in [
        ("length", &local.objective, &uncond.objective),
        ("extent", &local.extent, &uncond.extent),
    ] {
        let mut terms: Vec<(String, i128)> = Vec::new();
        let mut fixed: i128 = 0;
        let mut names: BTreeSet<&String> = own.iter().map(|(v, _)| v).collect();
        names.extend(base.iter().map(|(v, _)| v));
        for v in names {
            if v.starts_with("$box.") {
                continue;
            }
            let d = own.get(v.as_str()).copied().unwrap_or(0)
                - base.get(v.as_str()).copied().unwrap_or(0);
            if d == 0 {
                continue;
            }
            if let Some(&at) = constraints.pinned.get(v.as_str()) {
                fixed += i128::from(d) * i128::from(at);
            } else {
                terms.push((v.clone(), -i128::from(d)));
            }
        }
        let fixed_units = exact::floor_div_wide(fixed, grid);
        if terms.is_empty() && fixed_units == 0 {
            continue;
        }
        // Compute tight active bounds `[lo_tot, hi_tot]` in grid units for
        // `sum d_i * v_i + fixed_units` (note `terms` stores `-d_i`).
        let mut lo_tot: Option<i128> = Some(fixed_units);
        let mut hi_tot: Option<i128> = Some(fixed_units);
        for (v, neg_d) in &terms {
            let d = -*neg_d;
            let (v_lo, v_hi) = var_grid_bounds(v)?;
            let (t_lo, t_hi) = if d > 0 {
                (v_lo.map(|x| x * d), v_hi.map(|x| x * d))
            } else {
                (v_hi.map(|x| x * d), v_lo.map(|x| x * d))
            };
            lo_tot = lo_tot.zip(t_lo).map(|(a, b)| a + b);
            hi_tot = hi_tot.zip(t_hi).map(|(a, b)| a + b);
        }
        let total = format!("$site_{which}.{n}");
        let row_names = [site.clone()];
        let mut total_bounded = false;
        if let (Some(lo), Some(hi)) = (lo_tot, hi_tot) {
            if lo == hi {
                let mut eq_terms = vec![(total.clone(), 1)];
                if lo != 0 {
                    eq_terms.push((g.clone(), -lo));
                }
                if let Ok(made) = row(
                    eq_terms,
                    0,
                    Some(0),
                    &format!("the {which} that site {site}'s alternative adds"),
                    &row_names,
                    "",
                    "",
                ) {
                    constraints.add_row(made);
                    total_bounded = true;
                }
            } else {
                let mut lo_terms = vec![(total.clone(), 1)];
                if lo != 0 {
                    lo_terms.push((g.clone(), -lo));
                }
                let mut hi_terms = vec![(total.clone(), -1)];
                if hi != 0 {
                    hi_terms.push((g.clone(), hi));
                }
                if let (Ok(r_lo), Ok(r_hi)) = (
                    row(
                        lo_terms,
                        0,
                        None,
                        &format!("lower bound on {which} that site {site}'s alternative adds"),
                        &row_names,
                        "",
                        "",
                    ),
                    row(
                        hi_terms,
                        0,
                        None,
                        &format!("upper bound on {which} that site {site}'s alternative adds"),
                        &row_names,
                        "",
                        "",
                    ),
                ) {
                    constraints.add_row(r_lo);
                    constraints.add_row(r_hi);
                    total_bounded = true;
                }
            }
        }
        if !total_bounded || lo_tot != hi_tot {
            terms.push((total.clone(), 1));
            constraints.add_row(
                row(
                    terms,
                    fixed_units,
                    Some(fixed_units),
                    &format!("the {which} that site {site}'s alternative adds"),
                    &row_names,
                    "",
                    "",
                )?
                .with_enforcement(g.clone(), false),
            );
        }
        if !total_bounded {
            constraints.add_row(
                row(
                    vec![(total.clone(), 1)],
                    0,
                    Some(0),
                    &format!("no {which} where site {site}'s alternative isn't drawn"),
                    &row_names,
                    "",
                    "",
                )?
                .with_enforcement(g.clone(), true),
            );
        }
        constraints.auxiliary.insert(total.clone());
        let map = if which == "length" {
            &mut constraints.objective
        } else {
            &mut constraints.extent
        };
        *map.setdefault(total, || 0) += 1;
    }
    local.probe = probe;
    // The cell's box, which every alternative shares: its terms where the
    // graph without sites has none.
    if constraints.cell_box.is_empty() && !local.cell_box.is_empty() {
        constraints.cell_box = local.cell_box.clone();
        for (map, own) in [
            (&mut constraints.objective, &local.objective),
            (&mut constraints.extent, &local.extent),
        ] {
            for (v, k) in own.iter() {
                if v.starts_with("$box.") && !map.contains_key(v.as_str()) {
                    map.insert(v.clone(), *k);
                }
            }
        }
        for (v, _) in local.cell_box.iter() {
            constraints.variables.insert(v.clone());
        }
    }
    let have: HashSet<String> = constraints.ties.iter().cloned().collect();
    for t in &local.ties {
        if !have.contains(t) {
            constraints.ties.push(t.clone());
        }
    }
    Ok(())
}

/// The variables of each alternative's model that no other alternative's
/// and not `D_uncond`'s name (`privates`), by the alternative's place:
/// its private items', which are 0 where it isn't drawn.
fn privates<S: Solver + Clone>(uncond: &Uncond, locals: &[Local<S>]) -> Vec<BTreeSet<String>> {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for l in locals.iter().filter(|l| l.dead.is_none()) {
        for v in l.variables.difference(&uncond.variables) {
            *count.entry(v.as_str()).or_default() += 1;
        }
    }
    locals
        .iter()
        .map(|l| {
            if l.dead.is_some() {
                return BTreeSet::new();
            }
            l.variables
                .difference(&uncond.variables)
                .filter(|v| count.get(v.as_str()) == Some(&1) && *v != "$zero")
                .cloned()
                .collect()
        })
        .collect()
}

/// `clusters` with `more`'s, a taken alternative's arrays' selection.
fn clusters_with(clusters: &mut Clusters, more: &Clusters) {
    clusters.pairs.extend(more.pairs.iter().cloned());
    for (layer, gap) in more.gaps.iter() {
        clusters.gaps.setdefault(layer.clone(), || *gap);
    }
    clusters.tight.extend(more.tight.iter().cloned());
    for (key, before) in more.before.iter() {
        let had = clusters.before.setdefault(key.clone(), Default::default);
        had.holders.extend(before.holders.iter().cloned());
        had.crowded |= before.crowded;
    }
}

/// The decide pass of a graph of sites (`decided`; module docs): what it
/// decided, of the graph that its choice of alternatives makes. Refused as
/// the decide pass refuses its graph; a conflict of its rows, the sites'
/// among them, where no choice of alternatives holds.
pub fn decided<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Projected, Error> {
    let tech = given.tech;
    // D_uncond: the graph without sites, assembled once.
    let mut read = reading::read(given.base, given.graph, given.pins, given.objects, tech)?;
    let held_rows = reading::rows_held(given.base, &read.graph, given.pins, &read.objects, true)?;
    let mut found = assembled(
        &mut read,
        &held_rows,
        given.pins,
        given.every,
        None,
        true,
        false,
        true,
        None,
        solver.clone(),
    )?;
    let read = found.read;
    let placed = crate::placed_in_solve(&held_rows);
    row_places::discovered(
        &mut found.constraints,
        placed,
        &held_rows.row_names,
        given.alike,
    )?;
    found.constraints.check_differences()?;
    let uncond = Uncond::of(
        &found.constraints,
        &found.footprints,
        &found.pad_sets.rooms(),
        &found.option_rows,
    );
    // D_uncond's differences, frozen, which bound what an alternative not
    // taken leaves of the graph's coordinates.
    let mut frozen = found.constraints.copy_of_differences();
    // Each orbit's alternative, once.
    let mut locals: Vec<Local<S>> = Vec::new();
    for (o, orbit) in given.sites.orbits.iter().enumerate() {
        for k in 0..orbit.alternatives.len() {
            locals.push(local(given, &uncond, o, k, solver.clone())?);
        }
    }
    // Short-circuit with a structural refusal only when EVERY alternative of
    // an orbit is structurally excluded; if any alternative was excluded by
    // geometry (e.g. pinned rows), let the solver emit a `Constraint` failure
    // carrying the dead-alternative rows.
    for (o, orbit) in given.sites.orbits.iter().enumerate() {
        let orbit_locals: Vec<&Local<S>> = locals.iter().filter(|l| l.orbit == o).collect();
        let all_structural = orbit_locals.iter().all(|l| {
            l.dead
                .as_ref()
                .is_some_and(|d| d.kind == DeadKind::Structural)
        });
        if all_structural {
            let first = &given.sites.graph.sites[orbit.sites[0]];
            let why: Vec<String> = orbit_locals
                .iter()
                .map(|l| {
                    format!(
                        "{}: {}",
                        l.choice[0].1,
                        l.dead.as_ref().map_or("", |d| d.why.as_str())
                    )
                })
                .collect();
            return Err(Error::Layout(format!(
                "site {}: none of its alternatives can be drawn: {}",
                first.name,
                why.join("; ")
            )));
        }
    }
    let private = privates(&uncond, &locals);
    let c = &mut found.constraints;
    // The sites' binaries.
    one_of_each(c, given.sites)?;
    orbits_bound(c, given.sites)?;
    for (n, l) in locals.iter_mut().enumerate() {
        match &l.dead {
            Some(dead) => c.add_row(row(
                vec![(l.guard.clone(), 1)],
                0,
                Some(0),
                &format!(
                    "site {}'s alternative {}: {}",
                    l.choice[0].0, l.choice[0].1, dead.why
                ),
                &[l.choice[0].0.clone()],
                "",
                "",
            )?),
            None => local_rows(c, &mut frozen, &uncond, l, &private[n], n)?,
        }
    }
    // The keep-off, of the graph's footprints and every alternative's.
    let crossings = classifying(
        &read.graph,
        None,
        &held_rows.row_names,
        &held_rows.free_rows,
    );
    let mut routing = found.footprints.clone();
    routing.extend(found.pad_sets.rooms());
    let before = Before {
        shapes: &read.base_shapes,
        moves: Moves {
            rows: &held_rows.shape_rows,
            tops: &held_rows.shape_tops,
            frames: &held_rows.shape_frames,
        },
        rows_at: &held_rows.rows_at,
        objects: &read.objects,
    };
    let live: Vec<usize> = (0..locals.len())
        .filter(|&n| locals[n].dead.is_none())
        .collect();
    let mut probes: Vec<Constraints<S>> = Vec::new();
    let mut probe_of: HashMap<usize, usize> = HashMap::new();
    for &n in &live {
        probe_of.insert(n, probes.len());
        probes.push(
            locals[n]
                .probe
                .take()
                .expect("a live alternative's differences"),
        );
    }
    let shapes_of = |l: &Local<S>| -> Vec<(Footprint, bool)> {
        l.footprints
            .iter()
            .map(|f| (f.clone(), false))
            .chain(l.rooms.iter().map(|f| (f.clone(), true)))
            .collect()
    };
    let owned: Vec<(usize, Vec<(Footprint, bool)>)> =
        live.iter().map(|&n| (n, shapes_of(&locals[n]))).collect();
    let kept = {
        let mut footprints = Vec::new();
        for (n, shapes) in &owned {
            for (f, _) in shapes {
                footprints.push(GuardedFootprint {
                    footprint: f,
                    guard: &locals[*n].guard,
                    site: &locals[*n].choice[0].0,
                    context: probe_of[n],
                });
            }
        }
        let mut guarded = Guarded {
            footprints,
            probes: &mut probes,
        };
        kept_off_guarded(
            read.request,
            &read.graph,
            &mut found.constraints,
            &routing,
            &mut guarded,
            &before,
            crossings,
            tech,
        )?
    };
    if let Some(conflict) = &kept.kept.ruled_out {
        return Err(match metric::Error::of(conflict.clone()) {
            error @ metric::Error::Constraint { .. } => Error::Constraint {
                error,
                orders: Vec::new(),
                crossings: None,
                unheld: kept.kept.unheld.clone(),
            },
            error => Error::from(error),
        });
    }
    let mut shapes: Vec<Shape> = read.base_shapes.clone();
    shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
    let big = placing::big(&shapes);
    let in_solve = row_places::rows_in_solve(&mut found.constraints, placed, &held_rows.row_names)?;
    let discovery = Discovery {
        kept: kept.kept.clone(),
        big,
        in_solve,
    };
    // The graph's arrays and open orders, as the decide pass states them.
    let how = How {
        choices: given.every,
        free_gaps: true,
        alike: given.alike,
        completing: true,
        ..How::default()
    };
    let orders = crate::orders_opened(read, &held_rows, &mut found, &discovery, &how)?;
    // Each alternative's orders, where it is taken, cross-orbit array clusters,
    // and two orbits' shapes and authored relations.
    let mut ordering = Ordering::default();
    let cross_cl = {
        {
            let mut inactive = Inactive {
                uncond: &mut frozen,
                known: &uncond.variables,
                cache: HashMap::new(),
            };
            for &n in &live {
                let l = &locals[n];
                offered_held(
                    &mut found.constraints,
                    &mut probes[probe_of[&n]],
                    &mut inactive,
                    &l.guard,
                    &l.choice[0].0,
                    &private[n],
                    &l.offered,
                    &mut ordering,
                )?;
            }
        }
        let holders = Holders::of(&read.objects, &read.places);
        let base_before_cuts: Vec<(Footprint, Shape)> = read
            .base_shapes
            .iter()
            .filter(|s| read.tech.is_cut(&s.layer))
            .map(|s| (found.moving(&held_rows, holders.holder(s), s), s.clone()))
            .collect();
        let mut all_choices_for_clusters: Vec<CutChoice> = given.every.to_vec();
        for &n in &live {
            all_choices_for_clusters.extend(locals[n].choices.iter().map(CutChoice::every_way));
        }
        let cross_cl = cross_clusters(
            tech,
            &mut found.constraints,
            &mut frozen,
            &found.footprints,
            &base_before_cuts,
            &orders.clustered,
            &locals,
            &live,
            &mut probes,
            &probe_of,
            &all_choices_for_clusters,
            &mut ordering,
        )?;
        let spacing = Spacing {
            tech,
            spaced: &read.spaced,
        };
        let mut live_boxes: Vec<Vec<Boxed>> = Vec::with_capacity(live.len());
        for (x, &n) in live.iter().enumerate() {
            live_boxes.push(precompute_boxes(&mut probes[probe_of[&n]], &owned[x].1)?);
        }
        for (x, &n) in live.iter().enumerate() {
            for (y, &m) in live.iter().enumerate().skip(x + 1) {
                if locals[n].orbit == locals[m].orbit {
                    continue;
                }
                let shapes_n: Vec<(&Footprint, bool)> =
                    owned[x].1.iter().map(|(f, r)| (f, *r)).collect();
                let shapes_m: Vec<(&Footprint, bool)> =
                    owned[y].1.iter().map(|(f, r)| (f, *r)).collect();
                let first = Side {
                    guard: &locals[n].guard,
                    site: &locals[n].choice[0].0,
                    shapes: shapes_n,
                    boxes: &live_boxes[x],
                    clusters: &locals[n].clusters,
                    widths: locals[n].widths.as_ref().expect("live widths"),
                };
                let second = Side {
                    guard: &locals[m].guard,
                    site: &locals[m].choice[0].0,
                    shapes: shapes_m,
                    boxes: &live_boxes[y],
                    clusters: &locals[m].clusters,
                    widths: locals[m].widths.as_ref().expect("live widths"),
                };
                cross_held(
                    &mut found.constraints,
                    &spacing,
                    &first,
                    &second,
                    &cross_cl.held,
                    &mut ordering,
                )?;
            }
        }
        cross_orbit_relations(
            &mut found.constraints,
            given.sites,
            &given.request.stated,
            read,
            &held_rows,
            &spacing,
            &cross_cl.held,
            &locals,
            &live,
            &owned,
            &mut ordering,
            solver,
        )?;
        cross_cl
    };
    // The pads' sides, the accesses' bounds and the choices of the vias'
    // cuts, the graph's and the alternatives', as the decide pass states
    // them (`solved`).
    let base = crate::base_footprints(read, &held_rows, &found);
    let mut near = if given.every.is_empty() {
        Vec::new()
    } else {
        let found_near =
            crate::near_pairs(read, &mut found, &base, given.every, &orders.clustered)?;
        let spaces = sides::Spaces {
            tech,
            spaced: &read.spaced,
            clustered: &orders.clustered,
            widths: &found.order_spaces.widths,
        };
        sides::without_dominated(
            found_near,
            &found.footprints,
            &orders.opened.choice_bounds,
            &found.constraints.pinned,
            &spaces,
            &found.pad_sets.kind_pads,
        )?
    };
    row_places::later(
        &mut found.constraints,
        tech,
        placed,
        &held_rows.row_names,
        big,
        false,
    )?;
    let (_, read_bounds) = crate::bounds_by_option(&mut found)?;
    if crate::stating_sides(read) {
        let held = crate::held_sides(read, &mut found, &base, &orders.clustered, &[])?;
        for pair in &mut near {
            let (place, _) = crate::side_key(read, &found, &base, pair)?;
            pair.stated = held.contains(&crate::key_of(pair, place));
        }
    }
    let base_near = near.len();
    let mut near_guards: Vec<Option<String>> = vec![None; base_near];
    let mut choices: Vec<CutChoice> = given.every.to_vec();
    let mut guard_of: Ordered<String, String> = Ordered::new();
    let mut option_rows: OptionRows = found.option_rows.clone();
    let mut guarded_joint: Vec<(String, Pick, Vec<Wide>)> = Vec::new();
    let mut guarded_barred: Vec<(String, Pick, String)> = Vec::new();
    let mut coupled: Vec<CoupledGroup> = Vec::new();
    let mut single_all: BTreeSet<String> = single_vias(&given.base.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut edges = found.pad_sets.edge_vars.clone();
    let mut ordered = read.graph.clone();
    for &n in &live {
        let l = &locals[n];
        for c in &l.choices {
            guard_of.insert(c.name.clone(), l.guard.clone());
            choices.push(c.every_way());
        }
        coupled.extend(l.coupled.iter().cloned());
        single_all.extend(l.stated.iter().cloned());
        for (name, options) in l.option_rows.by.iter() {
            option_rows.by.insert(name.clone(), options.clone());
        }
        for (name, dropped) in l.option_rows.dropped.iter() {
            option_rows.dropped.insert(name.clone(), dropped.clone());
        }
        option_rows
            .joint
            .extend(l.option_rows.joint.iter().cloned());
        option_rows
            .barred
            .extend(l.option_rows.barred.iter().cloned());
        guarded_joint.extend(l.guarded_joint.iter().cloned());
        guarded_barred.extend(l.guarded_barred.iter().cloned());
        for (via, vars) in l.edge_vars.iter() {
            edges.insert(via.clone(), vars.clone());
        }
        for local_near in &l.near {
            near.push(local_near.pair.clone());
            near_guards.push(Some(l.guard.clone()));
        }
        // The alternatives' nodes, in the graph's order, after the graph's.
        for (site, alternative) in &l.choice {
            let s = &given.sites.graph.sites[given.sites.place(site).expect("a site")];
            let a = s
                .alternatives
                .iter()
                .find(|a| &a.name == alternative)
                .expect("an alternative");
            ordered.nodes.extend(a.nodes.iter().cloned());
        }
    }
    // If any live alternative changes a base choice's `$room.*` or `$pad.*`
    // edge-variable binding for `(base_choice, k)` (e.g. a site attaches a
    // segment to a base via, changing its G13 end-pad room), move `D_uncond`'s
    // stale binding out of `option_rows.by` and guard it by the untouched live
    // alternatives of the touching orbit(s) so active alternatives never
    // contradict `D_uncond`.
    fn edge_var_of(d: &Wide) -> Option<&str> {
        if d.before.starts_with("$room.") || d.before.starts_with("$pad.") {
            Some(d.before.as_str())
        } else if d.after.starts_with("$room.") || d.after.starts_with("$pad.") {
            Some(d.after.as_str())
        } else {
            None
        }
    }
    let mut overridden: Ordered<(String, usize, String), BTreeSet<usize>> = Ordered::new();
    for &n in &live {
        for (_, pick, diffs) in &locals[n].guarded_joint {
            if let [(base_name, k)] = pick.as_slice() {
                for d in diffs {
                    if let Some(ev) = edge_var_of(d) {
                        overridden
                            .setdefault((base_name.clone(), *k, ev.to_string()), BTreeSet::new)
                            .insert(n);
                    }
                }
            }
        }
    }
    for ((base_name, k, ev), touching) in overridden.iter() {
        let Some(opts) = option_rows.by.get_mut(base_name.as_str()) else {
            continue;
        };
        let Some(base_slot) = opts.get_mut(*k) else {
            continue;
        };
        let mut moved: Vec<Wide> = Vec::new();
        let mut kept: Vec<Wide> = Vec::with_capacity(base_slot.len());
        for d in base_slot.drain(..) {
            if edge_var_of(&d) == Some(ev.as_str()) {
                moved.push(d);
            } else {
                kept.push(d);
            }
        }
        *base_slot = kept;
        if moved.is_empty() {
            continue;
        }
        let orbits: BTreeSet<usize> = touching.iter().map(|&n| locals[n].orbit).collect();
        if orbits.len() == 1 {
            let o = *orbits.iter().next().expect("one orbit");
            for &m in &live {
                if locals[m].orbit == o && !touching.contains(&m) {
                    guarded_joint.push((
                        locals[m].guard.clone(),
                        vec![(base_name.clone(), *k)],
                        moved.clone(),
                    ));
                }
            }
        }
    }
    let mut decision = choose_cuts_guarded(
        &mut found.constraints,
        &ordered,
        &choices,
        &option_rows,
        &edges,
        &near,
        big,
        &Guards {
            choices: Some(&guard_of),
            near: &near_guards,
            single: Some(&single_all),
            guarded_joint: &guarded_joint,
            guarded_barred: &guarded_barred,
            coupled: &coupled,
        },
    )?;
    // The objective: the alternatives' tiers below the cuts' preference;
    // the sites' binaries' ties first, then the cuts', then the
    // alternatives' orders' and their sides of the gates'.
    let (preference, site_ties) = tiers(given.sites, &decision.preference);
    decision.preference = preference;
    let mut ties = site_ties;
    ties.extend(decision.ties.iter().cloned());
    ties.extend(ordering.ties.iter().cloned());
    ties.extend(kept.binaries.iter().cloned());
    decision.ties = ties;
    let solved = solve(
        &mut found.constraints,
        &choices,
        &decision,
        &discovery,
        &orders,
        &held_rows,
        &kept.kept.crossed,
    )?;
    let (mut decided, point) = solved;
    decided.found = orders.found.clone();
    // Each site's alternative.
    let mut site_choices: Ordered<String, String> = Ordered::new();
    for (s, site) in given.sites.graph.sites.iter().enumerate() {
        let taken: Vec<usize> = (0..site.alternatives.len())
            .filter(|&k| set(&point, &sites::binary(&site.name, k)))
            .collect();
        let [k] = taken.as_slice() else {
            return Err(fault(format!(
                "site {}: the solve took {} of its alternatives, where its row takes one",
                site.name,
                taken.len()
            )));
        };
        let _ = s;
        site_choices.insert(site.name.clone(), site.alternatives[*k].name.clone());
    }
    let active: Vec<usize> = live
        .iter()
        .copied()
        .filter(|&n| set(&point, &locals[n].guard))
        .collect();
    let active_set: HashSet<usize> = active.iter().copied().collect();
    // The un-expanded choices of the taken alternatives' vias, plus the full
    // set of active choice names (base + taken alternatives) for filtering
    // `decided.chosen`.
    let mut kept_choices: Vec<CutChoice> = Vec::new();
    let mut active_coupled: Vec<CoupledGroup> = Vec::new();
    let mut targets = Ordered::new();
    let mut stated = BTreeSet::new();
    let mut names: HashSet<String> = given.every.iter().map(|c| c.name.clone()).collect();
    for &n in &active {
        let l = &locals[n];
        kept_choices.extend(l.choices.iter().cloned());
        active_coupled.extend(l.coupled.iter().cloned());
        names.extend(l.choices.iter().map(|c| c.name.clone()));
        for (v, cuts) in l.targets.iter() {
            targets.insert(v.clone(), cuts.clone());
        }
        stated.extend(l.stated.iter().cloned());
    }
    let mut chosen: Ordered<String, usize> = Ordered::new();
    for (name, k) in decided.chosen.iter() {
        if names.contains(name) {
            chosen.insert(name.clone(), *k);
        }
    }
    decided.chosen = chosen;
    // The bounds: the graph's, as read, and the taken alternatives'
    // landings and rooms of their own vias.
    let mut bounds = crate::decided_bounds(&read_bounds, &decided.chosen, &found.pad_sets);
    for &n in &active {
        let l = &locals[n];
        if let Some(read) = &l.read_bounds {
            let (fixed, by_pick) = own_landings(read, &l.private);
            bounds.landings.extend(fixed);
            for (pick, found) in by_pick {
                if pick
                    .iter()
                    .all(|(name, k)| decided.chosen.get(name.as_str()) == Some(k))
                {
                    bounds.landings.extend(found);
                }
            }
        }
        if let Some(pads) = &l.pads {
            let own = crate::decided_bounds(&crate::ReadBounds::default(), &decided.chosen, pads);
            for (via, shape) in own.rooms {
                if l.private.contains(&via) {
                    bounds.rooms.push((via, shape));
                } else if let Some((_, existing)) = bounds
                    .rooms
                    .iter_mut()
                    .find(|(v, s)| v == &via && s.layer == shape.layer)
                {
                    existing.rect = geometry::Rect::new(
                        existing.rect.x0.min(shape.rect.x0),
                        existing.rect.y0.min(shape.rect.y0),
                        existing.rect.x1.max(shape.rect.x1),
                        existing.rect.y1.max(shape.rect.y1),
                    );
                } else {
                    bounds.rooms.push((via, shape));
                }
            }
        }
    }
    decided.bounds = DecidedBounds {
        landings: bounds.landings,
        rooms: bounds.rooms,
    };
    // The sides: the graph's pads', and the taken alternatives'.
    let point_ref: HashMap<&str, i128> = point.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let base_sides: Vec<(usize, Vec<(usize, String)>)> = decision
        .sides
        .iter()
        .filter(|(i, _)| *i < base_near)
        .cloned()
        .collect();
    let mut sides = crate::sides_decided(
        read,
        &found,
        &base,
        &orders.clustered,
        (&near[..base_near], &base_sides),
        &point_ref,
    )?;
    let mut clusters = orders.clustered.clone();
    for &n in &active {
        clusters_with(&mut clusters, &locals[n].clusters);
    }
    cross_cl.project(&active_set, &mut clusters);
    array_rule::gaps_held(&clusters)?;
    let mut at = base_near;
    let mut offsets: HashMap<usize, usize> = HashMap::new();
    for &n in &live {
        offsets.insert(n, at);
        at += locals[n].near.len();
    }
    for &n in &active {
        let l = &locals[n];
        let widths = l.widths.clone().expect("a live alternative's widths");
        let spaces = sides::Spaces {
            tech,
            spaced: &read.spaced,
            clustered: &clusters,
            widths: &widths,
        };
        for (
            j,
            NearLocal {
                pair,
                key,
                pads,
                shapes,
            },
        ) in l.near.iter().enumerate()
        {
            let i = offsets[&n] + j;
            let Some((_, binaries)) = decision.sides.iter().find(|(k, _)| *k == i) else {
                continue;
            };
            if !binaries.iter().any(|(_, b)| set(&point, b)) {
                continue;
            }
            let pads: Vec<&Footprint> = pads.iter().collect();
            let shapes: Vec<(&Footprint, bool)> = shapes.iter().map(|(f, b)| (f, *b)).collect();
            let relation = match sides::key_relation(&pads, &shapes, &point_ref, &spaces)? {
                Some(relation) => relation,
                None => sides::side_at(pair, &point_ref).ok_or_else(|| {
                    fault(format!(
                        "the metric solve's point stands on no side of {}, though it meets \
                         every row: a fault of the solver, not contradictory geometry",
                        pair.why
                    ))
                })?,
            };
            let (via, layer, other, place) = key.clone();
            if sides
                .iter()
                .any(|s| s.side.via == via && s.side.layer == layer && s.side.other == other)
            {
                continue;
            }
            sides.push(SideDecided {
                side: SideTaken {
                    via,
                    layer,
                    other,
                    relation,
                    shape: place.map(|k| i64::try_from(k).expect("a place")),
                },
                open: binaries.len() > 1,
            });
        }
    }
    decided.sides = sides;
    // The orders: the graph's taken, and the alternatives' taken.
    let mut orders_taken: Vec<SpatialOrder> = decided.orders.clone();
    for taken in &ordering.taken {
        if taken.guards.iter().all(|g| set(&point, g))
            && !orders_taken.iter().any(|o| {
                o.direction == taken.order.direction
                    && o.items == taken.order.items
                    && o.layers == taken.order.layers
            })
        {
            orders_taken.push(taken.order.clone());
        }
    }
    decided.orders = orders_taken;
    decided.clusters = clusters;
    let mut crossed: BTreeSet<Crossing> = kept.kept.crossed.clone();
    for (g, crossing) in &kept.crossed {
        if set(&point, g) {
            crossed.insert(crossing.clone());
        }
    }
    decided.crossings = crossed;
    // The point, of the graph that the choice makes: no variable that only
    // alternatives not taken name.
    let mut taken_vars: HashSet<&str> = uncond.variables.iter().map(String::as_str).collect();
    for &n in &active {
        taken_vars.extend(locals[n].variables.iter().map(String::as_str));
    }
    let mut kept_point = Ordered::new();
    for (name, value) in decided.point.iter() {
        let inactive = locals.iter().enumerate().any(|(n, _)| {
            !active_set.contains(&n) && private.get(n).is_some_and(|p| p.contains(name))
        });
        if inactive || !taken_vars.contains(name.as_str()) {
            continue;
        }
        kept_point.insert(name.clone(), *value);
    }
    decided.point = kept_point;
    Ok(Projected {
        site_choices,
        decided: Box::new(decided),
        choices: kept_choices,
        coupled: active_coupled,
        targets,
        stated,
    })
}

/// Replace constituent base and private cut choices with their combined
/// `CutChoice` for every active [`CoupledGroup`], remapping `chosen` to the
/// matching cut way in the combined choice's expanded options so `draw_pass`
/// and `levels_at` see the same grouping as the materialized plain graph.
pub fn merge_coupled_choices(
    choices: &mut Vec<CutChoice>,
    chosen: &mut Ordered<String, usize>,
    coupled: &[CoupledGroup],
) {
    for cg in coupled {
        let target_vias: BTreeSet<&str> = cg
            .combined
            .members
            .iter()
            .map(|(v, _)| v.as_str())
            .collect();
        let mut target_names: BTreeSet<&str> = cg.base_choices.iter().map(String::as_str).collect();
        if let Some(p) = &cg.priv_choice {
            target_names.insert(p.as_str());
        }
        let mut removed: Vec<CutChoice> = Vec::new();
        let mut kept: Vec<CutChoice> = Vec::with_capacity(choices.len());
        for c in choices.drain(..) {
            let hit = target_names.contains(c.name.as_str())
                || c.members
                    .iter()
                    .any(|(v, _)| target_vias.contains(v.as_str()));
            if hit {
                removed.push(c);
            } else {
                kept.push(c);
            }
        }
        *choices = kept;
        let solved_way = removed.iter().find_map(|c| {
            let k = *chosen.get(c.name.as_str())?;
            let expanded = c.every_way();
            expanded.options.get(k).map(|o| results::way(o))
        });
        let mut merged = cg.combined.clone();
        for c in &removed {
            for (v, cuts) in &c.members {
                if !merged.members.iter().any(|(mv, _)| mv == v) {
                    merged.members.push((v.clone(), cuts.clone()));
                }
            }
        }
        // Ensure `merged.options` covers every cut across all merged members.
        let all_cuts: BTreeSet<String> = merged
            .members
            .iter()
            .flat_map(|(_, cuts)| cuts.iter().cloned())
            .collect();
        merged.options = merged
            .options
            .iter()
            .map(|opt| {
                let w = results::way(opt);
                all_cuts.iter().map(|cut| (cut.clone(), w)).collect()
            })
            .collect();
        let removed_names: HashSet<String> = removed.into_iter().map(|c| c.name).collect();
        let mut next_chosen: Ordered<String, usize> = Ordered::new();
        for (name, k) in chosen.iter() {
            if !removed_names.contains(name) {
                next_chosen.insert(name.clone(), *k);
            }
        }
        if let Some(w) = solved_way {
            let expanded = merged.every_way();
            let k_comb = expanded
                .options
                .iter()
                .position(|opt| results::way(opt) == w)
                .unwrap_or(0);
            next_chosen.insert(merged.name.clone(), k_comb);
        }
        *chosen = next_chosen;
        choices.push(merged);
    }
}

/// The one solve of a graph of sites (`solve`), as the decide pass's
/// (`crate::decide`), but that it always solves, as the sites' binaries are
/// open wherever nothing else is: its levels, the rows between a passive
/// row's bound, the lengths, the extent and the preference, its ties, then
/// the coordinates'; what it decided and its point.
#[allow(clippy::too_many_arguments)]
fn solve<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    choices: &[CutChoice],
    decision: &via_rows::Decision,
    discovery: &Discovery,
    orders: &crate::Orders,
    held_rows: &RowsHeld<'_>,
    crossed: &BTreeSet<Crossing>,
) -> Result<(Decided, HashMap<String, i128>), Error> {
    if let Some(placed) = crate::placed_in_solve(held_rows) {
        row_places::span_held(placed)?;
    }
    let mut levels: Vec<(String, Vec<(String, i64)>)> = decision
        .levels
        .iter()
        .map(|(name, terms)| {
            (
                name.clone(),
                terms.iter().map(|(n, k)| (n.clone(), *k)).collect(),
            )
        })
        .collect();
    levels.extend(discovery.in_solve.between.iter().cloned());
    let own = &discovery.in_solve.own;
    if !constraints.cell_box.is_empty() && own.iter().any(|v| v == "$floor") {
        constraints.add(
            "$box.bottom",
            "$floor",
            0,
            "the frames' floor within the cell's box",
            &[],
            "",
        )?;
    }
    let preference: Vec<(String, i64)> = decision
        .preference
        .iter()
        .map(|(n, k)| (n.clone(), *k))
        .collect();
    let mut ties: Vec<String> = decision.ties.clone();
    ties.extend(orders.ties.iter().cloned());
    ties.extend(discovery.in_solve.ties.iter().cloned());
    for (_, sides) in &decision.sides {
        ties.extend(sides.iter().skip(1).rev().map(|(_, b)| b.clone()));
    }
    let solved = constraints.decide(&levels, &preference, &ties, true)?;
    let decided: HashMap<String, i128> = solved.iter().cloned().collect();
    let mut chosen: Ordered<String, usize> = Ordered::new();
    for c in choices {
        let options = decision.options.get(&c.name).expect("a choice's options");
        let k = options
            .iter()
            .find(|(_, (b, _))| decided.get(b).copied().unwrap_or(0) > 0)
            .or_else(|| options.iter().next())
            .map(|(k, _)| *k)
            .expect("a choice's option");
        chosen.insert(c.name.clone(), k);
    }
    let levels = crate::decided_levels(constraints, &decided)?;
    let mut found = crate::decided_pass(
        chosen,
        &decided,
        levels,
        &orders.opened,
        held_rows,
        (&orders.clustered, crossed),
    )?;
    found.point = crate::decided_point(constraints, &solved, &held_rows.free_rows, own);
    Ok((found, decided))
}
