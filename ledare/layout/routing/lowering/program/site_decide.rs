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

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, Edge, row};
use exact::Ordered;
use graph_footprints::{Pads, assembled, natural_single_cuts};
use graph_order::Holders;
use graph_rows::Pair;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, SpatialOrder};
use keep_off::{Before, Guarded, GuardedFootprint, Moves, classifying, kept_off_guarded};
use metric::Solver;
use open_orders::{Offered, Opening, offered_pairs};
use placing::{Footprint, Wide};
use reading::RowsHeld;
use request::Request;
use results::{Clusters, Crossing, CutChoice, DecidedBounds, SideDecided, SideTaken};
use shapes::Shape;
use sites::Sites;
use statements::single_vias;
use tech::Tech;
use via_rows::{
    CoupledGroup, Guards, OptionRows, Pick, choose_cuts_guarded, merge_coupled_component,
};

use crate::site_diagnosis::{Tried, diagnosed};
pub use crate::site_locals::Given;
use crate::site_locals::{
    BaseOrder, ComboTargets, DeadKind, Local, NearLocal, Uncond, base_orders, base_stated,
    combo_targets_check, local, narrowed_base_choices, own_landings,
};
use crate::site_orders::{
    Boxed, Inactive, Ordering, Side, Spacing, cross_clusters, cross_held, cross_orbit_relations,
    offered_held, precompute_boxes,
};
use crate::site_symmetry::{OWN, both, one_of_each, orbits_bound, tiers};
use crate::{Decided, Discovery, Error, How};

#[derive(Default)]
struct GuardCache {
    none: HashMap<Vec<usize>, String>,
    or: HashMap<Vec<String>, String>,
    and: HashMap<Vec<String>, String>,
    id: usize,
}

impl GuardCache {
    fn or_alts<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        locals: &[Local<S>],
        alts: &[usize],
        reason: &str,
    ) -> Result<String, Error> {
        match alts {
            [] => unreachable!("or_alts requires at least one alternative"),
            [one] => Ok(locals[*one].guard.clone()),
            _ => {
                let key = alts.to_vec();
                if let Some(existing) = self.none.get(&key) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_none.{}", self.id);
                self.id += 1;
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(alts.len() + 1);
                terms.push((z.clone(), 1));
                for &m in alts {
                    terms.push((locals[m].guard.clone(), -1));
                }
                let names = vec![locals[alts[0]].choice[0].0.clone()];
                constraints.add_row(row(terms, 0, Some(0), reason, &names, "", "")?);
                self.none.insert(key, z.clone());
                Ok(z)
            }
        }
    }

    fn or_disjoint<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        lits: &[String],
        reason: &str,
        names: &[String],
    ) -> Result<String, Error> {
        match lits {
            [] => unreachable!("or_disjoint requires at least one literal"),
            [one] => Ok(one.clone()),
            _ => {
                let key = lits.to_vec();
                if let Some(existing) = self.or.get(&key) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_or.{}", self.id);
                self.id += 1;
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
                terms.push((z.clone(), 1));
                for lit in lits {
                    terms.push((lit.clone(), -1));
                }
                constraints.add_row(row(terms, 0, Some(0), reason, names, "", "")?);
                self.or.insert(key, z.clone());
                Ok(z)
            }
        }
    }

    fn and_lits<S: Solver + Clone>(
        &mut self,
        constraints: &mut Constraints<S>,
        boths: &mut Ordered<(String, String), String>,
        lits: &[String],
        reason: &str,
        names: &[String],
    ) -> Result<String, Error> {
        let mut uniq: Vec<String> = Vec::with_capacity(lits.len());
        for lit in lits {
            if !uniq.contains(lit) {
                uniq.push(lit.clone());
            }
        }
        match uniq.as_slice() {
            [] => unreachable!("and_lits requires at least one literal"),
            [one] => Ok(one.clone()),
            [a, b] => both(constraints, boths, a, b, names),
            _ => {
                if let Some(existing) = self.and.get(&uniq) {
                    return Ok(existing.clone());
                }
                let z = format!("{OWN}ov_and.{}", self.id);
                self.id += 1;
                for lit in &uniq {
                    constraints.add_row(row(
                        vec![(lit.clone(), 1), (z.clone(), -1)],
                        0,
                        None,
                        &format!("{reason} upper bound"),
                        names,
                        "",
                        "",
                    )?);
                }
                let mut lower_terms: Vec<(String, i128)> = Vec::with_capacity(uniq.len() + 1);
                lower_terms.push((z.clone(), 1));
                for lit in &uniq {
                    lower_terms.push((lit.clone(), -1));
                }
                let cnt = i128::try_from(uniq.len()).expect("a count");
                constraints.add_row(row(
                    lower_terms,
                    1 - cnt,
                    None,
                    &format!("{reason} lower bound"),
                    names,
                    "",
                    "",
                )?);
                self.and.insert(uniq, z.clone());
                Ok(z)
            }
        }
    }
}

struct CondJoin {
    join_alts: BTreeSet<usize>,
    orbit_not_joined: Ordered<usize, String>,
    g_disjoint: String,
    site: String,
}

fn order_label(order: &SpatialOrder) -> String {
    if !order.label.is_empty() {
        return order.label.clone();
    }
    if order.name.is_empty() {
        "orders[0]".to_string()
    } else {
        format!("order {}", order.name)
    }
}

fn rebuild_offered_layers(
    spaces: &graph_rows::OrderSpaces<'_>,
    rels: &Offered,
    layers: &[String],
) -> Result<Offered, Error> {
    let mut out = Vec::with_capacity(rels.len());
    for (o, _) in rels {
        let updated = SpatialOrder {
            layers: layers.to_vec(),
            ..o.clone()
        };
        let label = order_label(&updated);
        let diffs = graph_rows::order_differences(spaces, &updated, &label)?;
        out.push((updated, diffs));
    }
    Ok(out)
}

fn add_guarded_wide_row<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    lit: &str,
    negated: bool,
    d: &Wide,
) -> Result<(), Error> {
    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    if a == b && units <= 0 {
        return Ok(());
    }
    let mut terms: Vec<(String, i128)> = Vec::new();
    if a != b {
        if b != "$zero" {
            terms.push((b, 1));
        }
        if a != "$zero" {
            terms.push((a, -1));
        }
    }
    constraints.add_row(
        row(terms, units, None, &d.reason, &d.names, "", "")?
            .with_enforcement(lit.to_string(), negated),
    );
    Ok(())
}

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
    pub dropped_choices: BTreeSet<String>,
    pub dropped_targets: Ordered<String, BTreeSet<String>>,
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
    let named: BTreeSet<String> = single_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let mut natural_single: HashMap<String, BTreeSet<String>> = HashMap::new();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        let cuts = natural_single_cuts(&read, &request.pins, via)?;
        if !cuts.is_empty() {
            natural_single.insert(via.name.clone(), cuts);
        }
    }
    let raw_targets = via_choices::targets_from(
        tech,
        graph,
        &nodes,
        &request.pins,
        &|via| read.nets.get(via).map(String::as_str),
        &|via, cut| natural_single.get(via).is_some_and(|s| s.contains(cut)),
        request,
    )
    .map_err(|e| match e {
        via_choices::Error::Layout(text) => Error::Layout(text),
        via_choices::Error::Rules(e) => Error::Rules(e),
    })?;
    let mut targets: Ordered<String, BTreeSet<String>> = Ordered::new();
    let mut stated: BTreeSet<String> = BTreeSet::new();
    for (via_name, cuts) in raw_targets.iter() {
        let net = read.nets.get(via_name.as_str());
        if let Some((nets, known)) = only
            && (known.contains(via_name) || !net.is_some_and(|net| nets.contains(net)))
        {
            continue;
        }
        if named.contains(via_name) {
            stated.insert(via_name.clone());
        }
        targets.insert(via_name.clone(), cuts.clone());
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

/// `e`, a difference of the alternative whose binary is `g`, held where `g`
/// is 1 (`guarded_edge`), unless `D_uncond` holds it as it stands: its two
/// variables `D_uncond`'s, and its differences (`uncond`) or its frozen
/// copy (`frozen`) proving it. Where both its ends are 0 where `g` is 0,
/// its private variables (`private`) or `$zero`, as `b - a - units * g >=
/// 0`, which CP-SAT's relaxation sees, else enforced by `g`.
fn guarded_edge<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    g: &str,
    private: &BTreeSet<String>,
    e: &Edge,
) -> Result<(), Error> {
    let known = |v: &str| v == "$zero" || uncond.variables.contains(v);
    if known(&e.before) && known(&e.after) {
        let key = (e.before.clone(), e.after.clone());
        if uncond.edges.get(&key).is_some_and(|d| *d >= e.distance) {
            return Ok(());
        }
        let (least, _) = frozen.between(&e.before, &e.after)?;
        if least.is_some_and(|l| l >= i128::from(e.distance)) {
            return Ok(());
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
    let is_zero_when_off = |v: &str| v == "$zero" || private.contains(v);
    if is_zero_when_off(&a) && is_zero_when_off(&b) {
        let mut lp_terms = terms.clone();
        if units != 0 {
            lp_terms.push((g.to_string(), -units));
        }
        match row(lp_terms, 0, None, &e.reason, &e.names, "", &e.source) {
            Ok(made) => {
                constraints.add_row(made);
                return Ok(());
            }
            Err(metric::Error::Refused(_)) => {}
            Err(err) => return Err(err.into()),
        }
    }
    constraints.add_row(
        row(terms, units, None, &e.reason, &e.names, "", &e.source)?
            .with_enforcement(g.to_string(), false),
    );
    Ok(())
}

/// The layout's orders of base items, `orders`, as a model of a choice of
/// alternatives stands them (`site_locals::base_orders`), held where its
/// literal `g` is 1 (`base_orders_held`): each in the form in which the draw
/// pass holds it (`open_orders::held_as_drawn`), of its items' own shapes
/// where `D_uncond`'s completion holds the statement by a relation of its
/// own of the same pair, side and layers (`held`, `Opened.held`), which
/// the decision carries, else whole; each
/// difference that `D_uncond` doesn't hold as it stands, as `guarded_edge`
/// holds it, `private` the variables that are 0 where `g` is 0.
fn base_orders_held<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    held: &[(SpatialOrder, Option<SpatialOrder>)],
    g: &str,
    private: &BTreeSet<String>,
    orders: &[BaseOrder],
) -> Result<(), Error> {
    for b in orders {
        let own = held.iter().any(|(stated, found)| {
            open_orders::same_side(stated, &b.order)
                && found
                    .as_ref()
                    .is_some_and(|f| f.own && open_orders::same_side(f, stated))
        });
        for e in if own { &b.own } else { &b.whole } {
            guarded_edge(constraints, frozen, uncond, g, private, e)?;
        }
    }
    Ok(())
}

/// The rows of `local`, an alternative's own, that `D_uncond` lacks
/// (`local_rows`): each difference that names a variable that `D_uncond`
/// lacks, or that its differences don't prove; each row that names one, or
/// that `D_uncond`'s rows don't hold as it stands; each held where the
/// alternative's binary is 1. Its private variables, `private`, 0 where it
/// is 0 and within their bounds where it is 1, each by rows that CP-SAT's
/// relaxation sees (`lo * g <= v <= hi * g`): the bounds that its own
/// model proves, or on a side that it proves none, `reach`, past every
/// coordinate of the solve (`reach_of`). Its wire length's and extent's
/// terms beyond `D_uncond`'s, each one variable of the solve's own, equal
/// to them where it is 1 and 0 where it isn't. Its coordinates' ties after
/// `D_uncond`'s.
fn local_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    frozen: &mut Constraints<S>,
    uncond: &Uncond,
    local: &mut Local<S>,
    private: &BTreeSet<String>,
    n: usize,
    reach: i128,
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
    for e in &local.edges {
        // Base-via `$room.*`/`$pad.*` `edge_bounds` are superseded by the
        // exact reconciled option equalities and widened bounds installed
        // after merging all site overrides, so a single orbit's tighter bound
        // cannot contradict a co-active multi-orbit override.
        if e.reason.ends_with(" by its cuts")
            && (((e.before.starts_with("$room.") || e.before.starts_with("$pad."))
                && !private.contains(&e.before))
                || ((e.after.starts_with("$room.") || e.after.starts_with("$pad."))
                    && !private.contains(&e.after)))
        {
            continue;
        }
        guarded_edge(constraints, frozen, uncond, &g, private, e)?;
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
        // A side that the probe doesn't bound is held at `reach`, as an
        // enforced `v == 0` alone leaves the relaxation, which drops a row
        // of one variable under a literal, the variable's whole domain: a
        // search led by it can walk that domain a value at a time where
        // the objective's first level is a lone binary.
        let (lo, hi) = match var_grid_bounds(v)? {
            (Some(lo), Some(hi)) => (lo, hi),
            (Some(lo), None) => (lo, reach.max(lo)),
            (None, Some(hi)) => ((-reach).min(hi), hi),
            (None, None) => (-reach, reach),
        };
        let mut bounded = false;
        // Keep `kBox + |bound| < kMostActivity (2^62)` in cpsat.cc so the
        // unenforced row cannot trigger CP-SAT's row-activity check.
        const MAX_LP_BOUND: i128 = 1i128 << 60;
        let fits_activity = lo.abs() <= MAX_LP_BOUND && hi.abs() <= MAX_LP_BOUND;
        if fits_activity && lo == hi {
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
        } else if fits_activity {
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

/// More than any coordinate of a lowering's solve, in grid steps, rounded up
/// (`reach_of`): `placing::big`, more than any distance between two of its
/// coordinates, past the farthest edge from the origin of the shapes,
/// terminals, placed objects and row/frame envelopes that it draws on, plus
/// any explicit row/frame gap or latch-up margins (`extra_nm`); exact, in 128
/// bits. A room's build, whose rows and frames are free, includes those gap
/// margins as well as `placing::big`.
fn reach_of(shapes: &[Shape], extra_nm: i128, grid: i64) -> i128 {
    let farthest = shapes
        .iter()
        .flat_map(|s| [s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1])
        .map(|edge| i128::from(edge).abs())
        .max()
        .unwrap_or(0);
    let span = placing::big(shapes)
        .saturating_add(farthest)
        .saturating_add(extra_nm.max(0));
    -exact::floor_div_wide(-span, i128::from(grid))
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
/// among them, where no choice of alternatives holds, with why each
/// alternative of the one site that it implicates fails alone
/// (`site_diagnosis::diagnosed`).
pub fn decided<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Projected, Error> {
    match made(given, solver)? {
        Made::Projected(projected) => Ok(*projected),
        Made::Built(_) => unreachable!("a decide pass that isn't a room's build solves"),
    }
}

/// The constraints of a room of a graph of sites (`built`;
/// decisions/routing.md, "A room of a graph of sites keeps its sites and
/// their cuts open, ..."): the decide pass's model, every row of the
/// solve's own among them, built as `decided` builds it with the room's
/// rows and frames free from the start (`Given.room`), so that every
/// derived exclusion is made with them free; every site's choice and every
/// admitted way of every via's cuts open; but without the bounds that
/// statements give the gaps and the rows' span in the solve, which the
/// room's solve holds its own way (`least_gaps::least_room`), and no solve.
pub fn built<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Constraints<S>, Error> {
    match made(given, solver)? {
        Made::Built(constraints) => Ok(*constraints),
        Made::Projected(_) => unreachable!("a room's build solves nothing"),
    }
}

/// What `made` gives: what the decide pass decided, or a room's
/// constraints (`Given.room`).
enum Made<S: Solver + Clone> {
    Projected(Box<Projected>),
    Built(Box<Constraints<S>>),
}

/// `decided`, or with `Given.room`, `built`.
fn made<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Made<S>, Error> {
    let tech = given.tech;
    let room = given.room.is_some();
    // D_uncond: the graph without sites, assembled once.
    let mut read = reading::read(given.base, given.graph, given.pins, given.objects, tech)?;
    let mut held_rows =
        reading::rows_held(given.base, &read.graph, given.pins, &read.objects, true)?;
    crate::site_locals::room_freed(&mut held_rows, given.room);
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
    if let Err(error) = found.constraints.check_differences() {
        return Err(match error {
            error @ metric::Error::Constraint { .. } => Error::Constraint {
                error,
                orders: Vec::new(),
                crossings: Some(BTreeSet::new()),
                unheld: None,
            },
            other => Error::from(other),
        });
    }
    let uncond = Uncond::of(
        &found.constraints,
        &found.footprints,
        &found.pad_sets.rooms(),
        &found.option_rows,
        &read.joined,
        tech,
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
    let reach = {
        let mut shapes: Vec<Shape> = read.base_shapes.clone();
        shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
        shapes.extend(read.objects.iter().map(|(_, o)| Shape::new("", o.rect, "")));
        if let Some(placed) = placed {
            for r in &placed.rows {
                shapes.push(Shape::new("", r.envelope, ""));
            }
            for f in &placed.frames {
                shapes.push(Shape::new("", f.envelope, ""));
                shapes.push(Shape::new("", f.extent, ""));
            }
        }
        reach_of(
            &shapes,
            placed.map_or(0, lowered_rows::Rows::reach_margin),
            found.constraints.grid,
        )
    };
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
                // A geometric exclusion asks a room's request for room
                // (`least_gaps::site_room_asked`); a structural one doesn't.
                if dead.kind == DeadKind::Geometry {
                    conflicts::SITE_GEOMETRY
                } else {
                    ""
                },
            )?),
            None => local_rows(c, &mut frozen, &uncond, l, &private[n], n, reach)?,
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
    // Reconcile any live base-via `$room.*`/`$pad.*` overrides and relax
    // `D_uncond`'s stale `edge_bounds` on BOTH `found.constraints` and
    // `frozen` BEFORE `keep_off_guarded`, `orders_opened`, and `offered_held`
    // so every clearance proof, open-order discovery, and big-M bound sees the
    // widened union of all reachable room states.
    let mut ordering = Ordering::default();
    let mut guarded_joint: Vec<(String, Pick, Vec<Wide>)> = Vec::new();
    for &n in &live {
        guarded_joint.extend(locals[n].guarded_joint.iter().cloned());
    }
    fn edge_var_of(d: &Wide) -> Option<&str> {
        if d.before.starts_with("$room.") || d.before.starts_with("$pad.") {
            Some(d.before.as_str())
        } else if d.after.starts_with("$room.") || d.after.starts_with("$pad.") {
            Some(d.after.as_str())
        } else {
            None
        }
    }
    fn via_layer_of(ev: &str) -> Option<(String, String)> {
        let rest = ev
            .strip_prefix("$room.")
            .or_else(|| ev.strip_prefix("$pad."))?;
        let mut parts = rest.rsplitn(3, '.');
        let _edge = parts.next()?;
        let layer = parts.next()?;
        let via = parts.next()?;
        Some((via.to_string(), layer.to_string()))
    }
    let mut overridden: Ordered<(String, usize, String), BTreeSet<usize>> = Ordered::new();
    let mut overridden_vias: Ordered<(String, String), BTreeSet<usize>> = Ordered::new();
    for &n in &live {
        for (_, pick, diffs) in &locals[n].guarded_joint {
            if let [(base_name, k)] = pick.as_slice() {
                for d in diffs {
                    if let Some(ev) = edge_var_of(d) {
                        overridden
                            .setdefault((base_name.clone(), *k, ev.to_string()), BTreeSet::new)
                            .insert(n);
                        if let Some(vl) = via_layer_of(ev) {
                            overridden_vias.setdefault(vl, BTreeSet::new).insert(n);
                        }
                    }
                }
            }
        }
    }
    let guard_to_local: HashMap<String, usize> =
        live.iter().map(|&n| (locals[n].guard.clone(), n)).collect();
    let mut guards = GuardCache::default();
    // Snapshot `D_uncond`'s `Way::One` `$pad.*`/`$room.*` edge differences for
    // each base choice BEFORE `overridden` drains `found.option_rows.by`, so
    // any base choice dropped when a site alternative turns its via into a
    // natural array (or parallel via) can pin its stale base edge variables to
    // `Way::One` (always within `D_uncond`'s `edge_bounds` and contained
    // inside any natural array).
    let mut base_one_edge_diffs: HashMap<String, Vec<Wide>> = HashMap::new();
    let mut base_one_index: HashMap<String, usize> = HashMap::new();
    for bc in given.every {
        if let Some(k_one) = bc
            .options
            .iter()
            .position(|o| results::way(o) == results::Way::One)
        {
            base_one_index.insert(bc.name.clone(), k_one);
            if let Some(slot) = found
                .option_rows
                .by
                .get(bc.name.as_str())
                .and_then(|opts| opts.get(k_one))
            {
                let diffs: Vec<Wide> = slot
                    .iter()
                    .filter(|d| edge_var_of(d).is_some())
                    .cloned()
                    .collect();
                base_one_edge_diffs.insert(bc.name.clone(), diffs);
            }
        }
    }
    // Check multi-orbit combinations on shared choice nets so target losses
    // and `two_cuts` refusals that arise only when alternatives from distinct
    // orbits coexist (e.g., an M4 site and an M5 site forming parallel vias
    // across `via4`, or opposing stated-width segments forming a natural
    // array) match the materialized graph.
    let mut always_dropped_choices: BTreeSet<String> = BTreeSet::new();
    let mut base_keep_guard: Ordered<String, String> = Ordered::new();
    let mut combo_base_keep_guards: Ordered<String, Vec<String>> = Ordered::new();
    let mut always_dropped_priv_choices: BTreeSet<String> = BTreeSet::new();
    let mut priv_keep_guard: Ordered<String, String> = Ordered::new();
    let mut priv_drop_combo_lits: Ordered<String, Vec<String>> = Ordered::new();
    let mut joint_dropped_choices: Vec<(Vec<usize>, BTreeSet<String>)> = Vec::new();
    type CutDrops = Ordered<String, BTreeSet<String>>;
    let mut joint_dropped_cuts: Vec<(Vec<usize>, CutDrops)> = Vec::new();
    {
        // Build the super-graph `G_all` (base connectivity + every live
        // alternative's private edges) once in O(M * A) to identify ONLY the
        // small sets of orbits that can actually interact on a cut choice:
        // (A) form a parallel-via cycle across a cut layer, (B) directly touch
        // the same base via on a `width`-sized net, (C) each partially drop
        // cuts on the same base choice, or (D) directly touch the same
        // `two_cuts`-stated base via. Independent leaf sites on a shared net
        // (e.g. 12–16 sites on one collector track) never trigger combinations.
        let mut base_standing: HashMap<&str, &str> = HashMap::new();
        for n in &read.graph.nodes {
            let name = proofs::name(n);
            let at = match &n.kind {
                Some(Kind::Via(v)) => match &v.at {
                    Some(at) if !at.is_empty() => at.as_str(),
                    _ => name,
                },
                _ => name,
            };
            base_standing.insert(name, at);
        }
        let standing_base =
            |name: &str| -> String { base_standing.get(name).copied().unwrap_or(name).to_string() };
        let mut parent: HashMap<(String, String), (String, String)> = HashMap::new();
        fn uf_find(
            parent: &mut HashMap<(String, String), (String, String)>,
            mut key: (String, String),
        ) -> (String, String) {
            loop {
                let up = parent
                    .entry(key.clone())
                    .or_insert_with(|| key.clone())
                    .clone();
                if up == key {
                    return key;
                }
                key = up;
            }
        }
        let mut layer_edges: HashMap<String, Vec<(String, String, Option<usize>)>> = HashMap::new();
        let mut add_uf_edge = |layer: String, a: String, b: String, orbit: Option<usize>| {
            if a == b {
                return;
            }
            let ra = uf_find(&mut parent, (a.clone(), layer.clone()));
            let rb = uf_find(&mut parent, (b.clone(), layer.clone()));
            parent.insert(ra, rb);
            layer_edges.entry(layer).or_default().push((a, b, orbit));
        };
        for s in &read.graph.segments {
            add_uf_edge(
                s.layer.clone(),
                standing_base(&s.start),
                standing_base(&s.end),
                None,
            );
        }
        for n in &read.graph.nodes {
            if let Some(Kind::Via(v)) = &n.kind
                && let Some(on) = v.on.as_option()
                && let Some(layer) = read
                    .tracks
                    .get(v.name.as_str())
                    .and_then(|t| {
                        t.run
                            .as_ref()
                            .and_then(|r| r.first())
                            .map(|s| s.layer.as_str())
                    })
                    .or_else(|| (!on.layer.is_empty()).then_some(on.layer.as_str()))
            {
                add_uf_edge(
                    layer.to_string(),
                    standing_base(&v.name),
                    standing_base(&on.first),
                    None,
                );
            }
        }
        for g in &read.graph.copper_groups {
            let mut points =
                g.members.iter().map(
                    |m| match read.graph.segments.iter().find(|s| s.name == *m) {
                        Some(s) => standing_base(&s.start),
                        None => standing_base(m),
                    },
                );
            if let Some(first) = points.next() {
                for p in points {
                    add_uf_edge(g.layer.clone(), first.clone(), p, None);
                }
            }
        }
        for a in &read.graph.accesses {
            if let Some(n) = read
                .graph
                .nodes
                .iter()
                .find(|n| proofs::name(n) == a.pin.as_str())
                && let Some(Kind::Pin(pin)) = &n.kind
                && let Some(window) = given.pins.get(pin.source.as_str())
            {
                add_uf_edge(
                    window.layer.clone(),
                    standing_base(&a.pin),
                    standing_base(&a.landing),
                    None,
                );
            }
        }
        let pin_pieces = proofs::pin_pieces(&read.terminals, &read.base_shapes, &[]).0;
        let mut piece_first: HashMap<(String, usize), String> = HashMap::new();
        for n in &read.graph.nodes {
            if let Some(Kind::Pin(pin)) = &n.kind
                && let Some(window) = given.pins.get(pin.source.as_str())
                && let Some(&piece) = pin_pieces.get(pin.name.as_str())
            {
                let key = (window.layer.clone(), piece);
                if let Some(first) = piece_first.get(&key) {
                    add_uf_edge(window.layer.clone(), first.clone(), pin.name.clone(), None);
                } else {
                    piece_first.insert(key, pin.name.clone());
                }
            }
        }
        let mut standing_touching_orbits: HashMap<&str, BTreeSet<usize>> = HashMap::new();
        for &n in &live {
            let o = locals[n].orbit;
            for (layer, a, b) in &locals[n].priv_edges {
                add_uf_edge(layer.clone(), a.clone(), b.clone(), Some(o));
                standing_touching_orbits
                    .entry(a.as_str())
                    .or_default()
                    .insert(o);
                standing_touching_orbits
                    .entry(b.as_str())
                    .or_default()
                    .insert(o);
            }
        }
        let mut active_choice_cuts: HashSet<(String, String)> = HashSet::new();
        let mut base_choice_by_cut: HashMap<(String, String), &str> = HashMap::new();
        for bc in given.every {
            for (v, cuts) in &bc.members {
                for cut in cuts {
                    active_choice_cuts.insert((v.clone(), cut.clone()));
                    base_choice_by_cut.insert((v.clone(), cut.clone()), bc.name.as_str());
                }
            }
        }
        for &n in &live {
            for pc in &locals[n].choices {
                for (v, cuts) in &pc.members {
                    for cut in cuts {
                        active_choice_cuts.insert((v.clone(), cut.clone()));
                    }
                }
            }
        }
        let mut alt_layers: HashMap<usize, HashSet<&str>> = HashMap::new();
        for &n in &live {
            let entry = alt_layers.entry(n).or_default();
            for (layer, _, _) in &locals[n].priv_edges {
                entry.insert(layer.as_str());
            }
        }
        let mut rule_a_sets: Vec<BTreeSet<usize>> = Vec::new();
        let mut by_base_choice: Ordered<&str, BTreeSet<usize>> = Ordered::new();
        // Rule A: parallel-via buckets in `G_all` touching an active choice cut,
        // filtered by Tarjan 2-edge-connected components on `G_comb`. Orbits
        // whose live alternatives never add edges on both `low` and `high` in
        // one alternative contribute at most one edge per vertex pair in
        // `G_comb`, so by Menger's theorem any bridge of `G_comb` (such as
        // every link in a chain of M4/M5 sites) cannot lie on both a `low` and
        // a `high` path in any valid single-alternative-per-orbit assignment.
        struct GVia {
            name: String,
            standing: String,
            orbit: Option<usize>,
        }
        type UfNode = (String, String);
        type ParKey = (String, String, String, UfNode, UfNode);
        let mut par_buckets: Ordered<ParKey, Vec<GVia>> = Ordered::new();
        let cuts_spec = &tech.pdk().layout.cuts;
        let single_nets = statements::single_nets(&given.request.stated);
        for n in &read.graph.nodes {
            if let Some(Kind::Via(v)) = &n.kind {
                if read
                    .nets
                    .get(v.name.as_str())
                    .is_some_and(|net| single_nets.contains(net))
                {
                    continue;
                }
                let st = standing_base(&v.name);
                let mut bottom = v.bottom.clone();
                for idx in tech.stack(&v.bottom, &v.top)? {
                    let cut = &cuts_spec[idx];
                    let low = std::mem::replace(&mut bottom, cut.above.clone());
                    let r_low = uf_find(&mut parent, (st.clone(), low.clone()));
                    let r_high = uf_find(&mut parent, (st.clone(), bottom.clone()));
                    par_buckets
                        .setdefault(
                            (cut.name.clone(), low, bottom.clone(), r_low, r_high),
                            Vec::new,
                        )
                        .push(GVia {
                            name: v.name.clone(),
                            standing: st.clone(),
                            orbit: None,
                        });
                }
            }
        }
        for &n in &live {
            let o = locals[n].orbit;
            for (v_name, st, v_bot, v_top) in &locals[n].priv_vias {
                let mut bottom = v_bot.clone();
                for idx in tech.stack(v_bot, v_top)? {
                    let cut = &cuts_spec[idx];
                    let low = std::mem::replace(&mut bottom, cut.above.clone());
                    let r_low = uf_find(&mut parent, (st.clone(), low.clone()));
                    let r_high = uf_find(&mut parent, (st.clone(), bottom.clone()));
                    par_buckets
                        .setdefault(
                            (cut.name.clone(), low, bottom.clone(), r_low, r_high),
                            Vec::new,
                        )
                        .push(GVia {
                            name: v_name.clone(),
                            standing: st.clone(),
                            orbit: Some(o),
                        });
                }
            }
        }
        for ((cut, low, high, r_low, r_high), vias) in par_buckets.iter() {
            if vias.len() < 2
                || !vias
                    .iter()
                    .any(|v| active_choice_cuts.contains(&(v.name.clone(), cut.clone())))
            {
                continue;
            }
            let mut both_in_one: HashSet<usize> = HashSet::new();
            for &n in &live {
                if let Some(ls) = alt_layers.get(&n)
                    && ls.contains(low.as_str())
                    && ls.contains(high.as_str())
                {
                    both_in_one.insert(locals[n].orbit);
                }
            }
            let mut node_ids: HashMap<String, usize> = HashMap::new();
            let mut intern = |s: &str| -> usize {
                if let Some(&id) = node_ids.get(s) {
                    return id;
                }
                let next = node_ids.len();
                node_ids.insert(s.to_string(), next);
                next
            };
            for v in vias {
                intern(v.standing.as_str());
            }
            let mut base_low: BTreeSet<(usize, usize)> = BTreeSet::new();
            let mut base_high: BTreeSet<(usize, usize)> = BTreeSet::new();
            let mut orb_both_low: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
            let mut orb_both_high: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
            let mut orb_single: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
            for (is_high, layer, root) in [(false, low, r_low), (true, high, r_high)] {
                let Some(edges_l) = layer_edges.get(layer.as_str()) else {
                    continue;
                };
                for (a, b, o) in edges_l {
                    if uf_find(&mut parent, (a.clone(), layer.clone())) != *root {
                        continue;
                    }
                    let u = intern(a.as_str());
                    let w = intern(b.as_str());
                    if u == w {
                        continue;
                    }
                    let (lo, hi) = if u < w { (u, w) } else { (w, u) };
                    match o {
                        None => {
                            if is_high {
                                base_high.insert((lo, hi));
                            } else {
                                base_low.insert((lo, hi));
                            }
                        }
                        Some(orb) if both_in_one.contains(orb) => {
                            if is_high {
                                orb_both_high.insert((*orb, lo, hi));
                            } else {
                                orb_both_low.insert((*orb, lo, hi));
                            }
                        }
                        Some(orb) => {
                            orb_single.insert((*orb, lo, hi));
                        }
                    }
                }
            }
            let n_verts = node_ids.len();
            let mut comb_edges: Vec<(usize, usize, Option<usize>)> = Vec::new();
            for (u, w) in base_low.into_iter().chain(base_high) {
                comb_edges.push((u, w, None));
            }
            for (orb, u, w) in orb_both_low
                .into_iter()
                .chain(orb_both_high)
                .chain(orb_single)
            {
                comb_edges.push((u, w, Some(orb)));
            }
            let mut adj_c: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n_verts];
            for (eid, &(u, w, _)) in comb_edges.iter().enumerate() {
                adj_c[u].push((w, eid));
                adj_c[w].push((u, eid));
            }
            // Iterative Tarjan bridge-finding on the multigraph `G_comb`.
            let mut disc: Vec<usize> = vec![usize::MAX; n_verts];
            let mut low_v: Vec<usize> = vec![0; n_verts];
            let mut is_bridge: Vec<bool> = vec![false; comb_edges.len()];
            let mut timer = 0usize;
            for start in 0..n_verts {
                if disc[start] != usize::MAX {
                    continue;
                }
                disc[start] = timer;
                low_v[start] = timer;
                timer += 1;
                // (vertex, parent_edge_id, next_adj_index)
                let mut stack: Vec<(usize, usize, usize)> = vec![(start, usize::MAX, 0)];
                while let Some((u, peid, idx)) = stack.last_mut() {
                    let u = *u;
                    let peid = *peid;
                    if *idx < adj_c[u].len() {
                        let (w, eid) = adj_c[u][*idx];
                        *idx += 1;
                        if eid == peid {
                            continue;
                        }
                        if disc[w] == usize::MAX {
                            disc[w] = timer;
                            low_v[w] = timer;
                            timer += 1;
                            stack.push((w, eid, 0));
                        } else {
                            low_v[u] = low_v[u].min(disc[w]);
                        }
                    } else {
                        stack.pop();
                        if let Some(&(p, _, _)) = stack.last() {
                            low_v[p] = low_v[p].min(low_v[u]);
                            if low_v[u] > disc[p] {
                                is_bridge[peid] = true;
                            }
                        }
                    }
                }
            }
            let mut comp_of: Vec<usize> = vec![usize::MAX; n_verts];
            let mut num_comps = 0usize;
            for start in 0..n_verts {
                if comp_of[start] != usize::MAX {
                    continue;
                }
                let cid = num_comps;
                num_comps += 1;
                comp_of[start] = cid;
                let mut q = vec![start];
                while let Some(u) = q.pop() {
                    for &(w, eid) in &adj_c[u] {
                        if !is_bridge[eid] && comp_of[w] == usize::MAX {
                            comp_of[w] = cid;
                            q.push(w);
                        }
                    }
                }
            }
            let mut vias_by_comp: Vec<Vec<&GVia>> = vec![Vec::new(); num_comps];
            for v in vias {
                let cid = comp_of[node_ids[v.standing.as_str()]];
                vias_by_comp[cid].push(v);
            }
            let mut orbits_by_comp: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); num_comps];
            for (eid, &(u, w, orb)) in comb_edges.iter().enumerate() {
                if !is_bridge[eid]
                    && let Some(o) = orb
                    && comp_of[u] == comp_of[w]
                {
                    orbits_by_comp[comp_of[u]].insert(o);
                }
            }
            for cid in 0..num_comps {
                let cv = &vias_by_comp[cid];
                if cv.len() < 2
                    || !cv
                        .iter()
                        .any(|v| active_choice_cuts.contains(&(v.name.clone(), cut.clone())))
                {
                    continue;
                }
                let mut orbits = std::mem::take(&mut orbits_by_comp[cid]);
                for v in cv {
                    if let Some(o) = v.orbit {
                        orbits.insert(o);
                    }
                }
                if orbits.len() >= 2 {
                    let mut attached_base = false;
                    for v in cv {
                        if let Some(&bc_name) =
                            base_choice_by_cut.get(&(v.name.clone(), cut.clone()))
                        {
                            by_base_choice
                                .setdefault(bc_name, BTreeSet::new)
                                .extend(orbits.iter().copied());
                            attached_base = true;
                        }
                    }
                    if !attached_base {
                        rule_a_sets.push(orbits);
                    }
                }
            }
        }
        // Rule B: multi-orbit direct contact on a base choice whose via's net
        // has a `width` statement (can jointly form or un-form a natural array).
        if !given.request.graph.widths.is_empty() {
            let width_nets: HashSet<&str> = given
                .request
                .graph
                .widths
                .iter()
                .flat_map(|w| w.nets.iter().map(String::as_str))
                .collect();
            for bc in given.every {
                let mut orbits = BTreeSet::new();
                for (v, _) in &bc.members {
                    if !read
                        .nets
                        .get(v.as_str())
                        .is_some_and(|net| width_nets.contains(net.as_str()))
                    {
                        continue;
                    }
                    let st = standing_base(v);
                    if let Some(os) = standing_touching_orbits.get(st.as_str()) {
                        orbits.extend(os.iter().copied());
                    }
                }
                if orbits.len() >= 2 {
                    by_base_choice
                        .setdefault(bc.name.as_str(), BTreeSet::new)
                        .extend(orbits);
                }
            }
        }
        // Rule C: two or more orbits each drop cuts on the same base choice.
        for bc in given.every {
            let mut orbits = BTreeSet::new();
            for &n in &live {
                if bc
                    .members
                    .iter()
                    .any(|(v, _)| locals[n].dropped_base_cuts.contains_key(v.as_str()))
                {
                    orbits.insert(locals[n].orbit);
                }
            }
            if orbits.len() >= 2 {
                by_base_choice
                    .setdefault(bc.name.as_str(), BTreeSet::new)
                    .extend(orbits);
            }
        }
        // Rule D: two or more orbits directly touch a base via named in
        // `two_cuts` (can jointly couple or alter its cuts).
        let two_cut_vias: HashSet<String> = statements::stated_two_cut_vias(&given.request.stated)
            .into_iter()
            .map(|(v, _)| v)
            .collect();
        if !two_cut_vias.is_empty() {
            for bc in given.every {
                if !bc.members.iter().any(|(v, _)| two_cut_vias.contains(v)) {
                    continue;
                }
                let mut orbits = BTreeSet::new();
                for (v, _) in &bc.members {
                    let st = standing_base(v);
                    if let Some(os) = standing_touching_orbits.get(st.as_str()) {
                        orbits.extend(os.iter().copied());
                    }
                }
                if orbits.len() >= 2 {
                    by_base_choice
                        .setdefault(bc.name.as_str(), BTreeSet::new)
                        .extend(orbits);
                }
            }
        }
        // Deduplicate and drop strict subsets so each interacting orbit set
        // (each parallel-via cycle or per-choice shared-via set) is evaluated
        // independently without transitively blowing up chains across distinct
        // vias.
        let mut maximal_sets: Vec<BTreeSet<usize>> = Vec::new();
        for set in rule_a_sets
            .into_iter()
            .chain(by_base_choice.iter().map(|(_, s)| s.clone()))
        {
            if set.len() < 2 || maximal_sets.iter().any(|other| set.is_subset(other)) {
                continue;
            }
            maximal_sets.retain(|other| !other.is_subset(&set));
            maximal_sets.push(set);
        }
        let mut priv_keep_guards: Ordered<String, Vec<String>> = Ordered::new();
        for comp in maximal_sets {
            let comp_orbits: Vec<usize> = comp.into_iter().collect();
            let orbit_live_alts: Vec<Vec<usize>> = comp_orbits
                .iter()
                .map(|&o| {
                    live.iter()
                        .copied()
                        .filter(|&n| locals[n].orbit == o)
                        .collect()
                })
                .collect();
            let state_count: usize = orbit_live_alts
                .iter()
                .try_fold(1usize, |acc, v| acc.checked_mul(v.len()))
                .unwrap_or(usize::MAX);
            if state_count > 256 {
                return Err(Error::Layout(format!(
                    "too many co-active site combinations ({state_count}) sharing cut-choice nets"
                )));
            }
            let mut combos: Vec<Vec<usize>> = vec![Vec::new()];
            for alts in &orbit_live_alts {
                let mut next = Vec::with_capacity(combos.len() * alts.len());
                for prev in &combos {
                    for &n in alts {
                        let mut c = prev.clone();
                        c.push(n);
                        next.push(c);
                    }
                }
                combos = next;
            }
            struct ComboOk {
                combo: Vec<usize>,
                dropped_base_choices: BTreeSet<String>,
                dropped_priv_choices: BTreeSet<String>,
            }
            let mut refused: Vec<(Vec<usize>, String)> = Vec::new();
            let mut ok: Vec<ComboOk> = Vec::new();
            for combo in combos {
                match combo_targets_check(given, &locals, &combo)? {
                    ComboTargets::Refused(why) => refused.push((combo, why)),
                    ComboTargets::Ok {
                        dropped_base_choices,
                        dropped_base_cuts,
                        dropped_priv_choices,
                        dropped_priv_cuts,
                    } => {
                        let mut all_choices = dropped_base_choices.clone();
                        all_choices.extend(dropped_priv_choices.iter().cloned());
                        if !all_choices.is_empty() {
                            joint_dropped_choices.push((combo.clone(), all_choices));
                        }
                        let mut all_cuts = dropped_base_cuts;
                        for (v, cuts) in dropped_priv_cuts.iter() {
                            all_cuts
                                .setdefault(v.clone(), BTreeSet::new)
                                .extend(cuts.iter().cloned());
                        }
                        if !all_cuts.is_empty() {
                            joint_dropped_cuts.push((combo.clone(), all_cuts));
                        }
                        ok.push(ComboOk {
                            combo,
                            dropped_base_choices,
                            dropped_priv_choices,
                        });
                    }
                }
            }
            if ok.is_empty() {
                let site_names: Vec<String> = comp_orbits
                    .iter()
                    .map(|&o| {
                        given.sites.graph.sites[given.sites.orbits[o].sites[0]]
                            .name
                            .clone()
                    })
                    .collect();
                let why: Vec<String> = refused
                    .iter()
                    .map(|(combo, reason)| {
                        let names: Vec<&str> = combo
                            .iter()
                            .map(|&n| locals[n].choice[0].1.as_str())
                            .collect();
                        format!("{}: {reason}", names.join("+"))
                    })
                    .collect();
                return Err(Error::Layout(format!(
                    "sites {}: none of their combinations can be drawn: {}",
                    site_names.join(", "),
                    why.join("; ")
                )));
            }
            for (combo, why) in &refused {
                let names: Vec<String> = combo
                    .iter()
                    .map(|&n| locals[n].choice[0].0.clone())
                    .collect();
                let terms: Vec<(String, i128)> = combo
                    .iter()
                    .map(|&n| (locals[n].guard.clone(), -1))
                    .collect();
                let cnt = i128::try_from(combo.len()).expect("a count");
                found.constraints.add_row(row(
                    terms,
                    1 - cnt,
                    None,
                    &format!("co-active site alternatives refused: {why}"),
                    &names,
                    "",
                    "",
                )?);
            }
            for bc in given.every {
                let has_drop = ok.iter().any(|c| c.dropped_base_choices.contains(&bc.name));
                if !has_drop {
                    continue;
                }
                let keeping: Vec<&ComboOk> = ok
                    .iter()
                    .filter(|c| !c.dropped_base_choices.contains(&bc.name))
                    .collect();
                if keeping.is_empty() {
                    always_dropped_choices.insert(bc.name.clone());
                    continue;
                }
                let state_names: Vec<String> = bc.members.iter().map(|(v, _)| v.clone()).collect();
                let mut keep_lits = Vec::with_capacity(keeping.len());
                for c in keeping {
                    let lits: Vec<String> =
                        c.combo.iter().map(|&n| locals[n].guard.clone()).collect();
                    keep_lits.push(guards.and_lits(
                        &mut found.constraints,
                        &mut ordering.boths,
                        &lits,
                        "base choice multi-orbit keeping state",
                        &state_names,
                    )?);
                }
                let g_comp_keep = guards.or_disjoint(
                    &mut found.constraints,
                    &keep_lits,
                    "base choice multi-orbit active indicator",
                    &state_names,
                )?;
                combo_base_keep_guards
                    .setdefault(bc.name.clone(), Vec::new)
                    .push(g_comp_keep);
            }
            for alts in &orbit_live_alts {
                for &n in alts {
                    for pc in &locals[n].choices {
                        let with_n: Vec<&ComboOk> =
                            ok.iter().filter(|c| c.combo.contains(&n)).collect();
                        let dropping: Vec<&ComboOk> = with_n
                            .iter()
                            .copied()
                            .filter(|c| c.dropped_priv_choices.contains(&pc.name))
                            .collect();
                        if dropping.is_empty() {
                            continue;
                        }
                        let keeping: Vec<&ComboOk> = with_n
                            .iter()
                            .copied()
                            .filter(|c| !c.dropped_priv_choices.contains(&pc.name))
                            .collect();
                        if keeping.is_empty() {
                            always_dropped_priv_choices.insert(pc.name.clone());
                            continue;
                        }
                        let state_names: Vec<String> =
                            pc.members.iter().map(|(v, _)| v.clone()).collect();
                        let mut keep_lits = Vec::with_capacity(keeping.len());
                        for c in keeping {
                            let lits: Vec<String> =
                                c.combo.iter().map(|&m| locals[m].guard.clone()).collect();
                            keep_lits.push(guards.and_lits(
                                &mut found.constraints,
                                &mut ordering.boths,
                                &lits,
                                "private choice multi-orbit keeping state",
                                &state_names,
                            )?);
                        }
                        let g_priv_keep = guards.or_disjoint(
                            &mut found.constraints,
                            &keep_lits,
                            "private choice multi-orbit active indicator",
                            &state_names,
                        )?;
                        priv_keep_guards
                            .setdefault(pc.name.clone(), Vec::new)
                            .push(g_priv_keep);
                        let mut drop_lits = Vec::with_capacity(dropping.len());
                        for c in dropping {
                            let lits: Vec<String> =
                                c.combo.iter().map(|&m| locals[m].guard.clone()).collect();
                            drop_lits.push(guards.and_lits(
                                &mut found.constraints,
                                &mut ordering.boths,
                                &lits,
                                "private choice multi-orbit dropping state",
                                &state_names,
                            )?);
                        }
                        let dst = priv_drop_combo_lits.setdefault(pc.name.clone(), Vec::new);
                        for lit in drop_lits {
                            if !dst.contains(&lit) {
                                dst.push(lit);
                            }
                        }
                    }
                }
            }
        }
        for (pc_name, factors) in priv_keep_guards.iter() {
            if always_dropped_priv_choices.contains(pc_name) {
                continue;
            }
            let g_keep = guards.and_lits(
                &mut found.constraints,
                &mut ordering.boths,
                factors,
                "private choice active-state",
                std::slice::from_ref(pc_name),
            )?;
            priv_keep_guard.insert(pc_name.clone(), g_keep);
        }
    }
    // Reconcile base choices whose cuts are completely dropped by one or more
    // live site alternatives (e.g., an alternative supplies a stated-width
    // segment that turns a base via into a natural multi-cut array, or adds a
    // parallel via). A base choice dropped by every live alternative of some
    // orbit (or by every valid multi-orbit combination) is deactivated
    // unconditionally (`always_dropped_choices`); one dropped by only some
    // states is guarded by the boolean indicator that a keeping state is chosen
    // (`base_keep_guard`).
    for bc in given.every {
        if always_dropped_choices.contains(&bc.name) {
            continue;
        }
        let drop_alts: BTreeSet<usize> = live
            .iter()
            .copied()
            .filter(|&n| locals[n].dropped_base_choices.contains(&bc.name))
            .collect();
        let mut keep_factors: Vec<String> = Vec::new();
        let mut impossible = false;
        if !drop_alts.is_empty() {
            let drop_orbits: Vec<usize> = drop_alts
                .iter()
                .map(|&n| locals[n].orbit)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for &o in &drop_orbits {
                let keepers: Vec<usize> = live
                    .iter()
                    .copied()
                    .filter(|&m| locals[m].orbit == o && !drop_alts.contains(&m))
                    .collect();
                if keepers.is_empty() {
                    impossible = true;
                    break;
                }
                keep_factors.push(guards.or_alts(
                    &mut found.constraints,
                    &locals,
                    &keepers,
                    "base choice active-orbit indicator",
                )?);
            }
        }
        if impossible {
            always_dropped_choices.insert(bc.name.clone());
            continue;
        }
        if let Some(comp_guards) = combo_base_keep_guards.get(bc.name.as_str()) {
            keep_factors.extend(comp_guards.iter().cloned());
        }
        if keep_factors.is_empty() {
            continue;
        }
        let state_names: Vec<String> = bc.members.iter().map(|(v, _)| v.clone()).collect();
        let g_keep = guards.and_lits(
            &mut found.constraints,
            &mut ordering.boths,
            &keep_factors,
            "base choice active-state",
            &state_names,
        )?;
        base_keep_guard.insert(bc.name.clone(), g_keep);
    }
    let mut combo_cache: HashMap<Vec<usize>, Option<Combination>> = HashMap::new();
    // Each state of several orbits' alternatives taken together whose model
    // was built, by its literal, and the orbits' alternatives.
    let mut combined: Ordered<String, Vec<usize>> = Ordered::new();
    // Track `(via, layer)` pairs whose pad footprint is replaced by a fixed
    // (non-`$pad.*`, non-`$room.*`) footprint in a live alternative, such as a
    // natural multi-cut array. In states where such an alternative is active,
    // orphaned base `$pad.*`/`$room.*` edge variables collapse to offset 0 so
    // `D_uncond`'s old pin-window constraints never over-constrain the array.
    let mut repl_alts: HashMap<(String, String), BTreeSet<usize>> = HashMap::new();
    for &n in &live {
        let l = &locals[n];
        for f in &l.footprints {
            if l.changed_base_vias.contains(&f.owner)
                && !f.x0.variable.starts_with("$pad.")
                && !f.x0.variable.starts_with("$room.")
                && !f.y0.variable.starts_with("$pad.")
                && !f.y0.variable.starts_with("$room.")
            {
                repl_alts
                    .entry((f.owner.clone(), f.layer.clone()))
                    .or_default()
                    .insert(n);
            }
        }
    }
    // Reconcile surviving base choices whose cuts are partially dropped by one
    // or more live alternatives (or multi-orbit combinations), e.g., when a
    // site turns `via3` into a natural array while `via4` stays selectable.
    // Replacing or guarding `found.option_rows.by` and `.dropped` removes
    // stale pin-window exclusions and bounds from the dropped cut layer while
    // keeping multi-orbit pad overrides consistent.
    let mut partial_guarded_barred: Vec<(String, Pick, String)> = Vec::new();
    let mut reconciled_partial_choices: BTreeSet<String> = BTreeSet::new();
    let mut partial_modified_evs: BTreeSet<String> = BTreeSet::new();
    let mut partial_dropped_evs: Vec<(String, Wide)> = Vec::new();
    let mut always_narrowed_choices: Ordered<String, BTreeSet<(String, String)>> = Ordered::new();
    for bc in given.every {
        if always_dropped_choices.contains(&bc.name) {
            continue;
        }
        let partial_alts: BTreeSet<usize> = live
            .iter()
            .copied()
            .filter(|&n| locals[n].partial_base_option_rows.contains_key(&bc.name))
            .collect();
        let mut joint_partial_orbits: BTreeSet<usize> = BTreeSet::new();
        for (combo, cuts_map) in &joint_dropped_cuts {
            let fully_dropped = joint_dropped_choices
                .iter()
                .any(|(c, names)| c == combo && names.contains(&bc.name));
            if !fully_dropped
                && bc.members.iter().any(|(v, cs)| {
                    cuts_map.get(v.as_str()).is_some_and(|lost| {
                        cs.intersection(lost).any(|cut| {
                            !combo.iter().any(|&n| {
                                locals[n]
                                    .dropped_base_cuts
                                    .get(v.as_str())
                                    .is_some_and(|s| s.contains(cut))
                            })
                        })
                    })
                })
            {
                for &n in combo {
                    joint_partial_orbits.insert(locals[n].orbit);
                }
            }
        }
        if partial_alts.is_empty() && joint_partial_orbits.is_empty() {
            continue;
        }
        reconciled_partial_choices.insert(bc.name.clone());
        let mut extra_touching: BTreeSet<usize> = BTreeSet::new();
        let mut extra_joint_by_alt: HashMap<usize, Vec<Vec<Wide>>> = HashMap::new();
        let mut extra_barred_by_alt: HashMap<usize, Ordered<usize, String>> = HashMap::new();
        for &n in &live {
            if partial_alts.contains(&n) {
                continue;
            }
            for (_, pick, diffs) in &locals[n].guarded_joint {
                if let [(bn, k)] = pick.as_slice()
                    && bn == &bc.name
                {
                    extra_touching.insert(n);
                    let slots = extra_joint_by_alt
                        .entry(n)
                        .or_insert_with(|| vec![Vec::new(); bc.options.len()]);
                    if let Some(slot) = slots.get_mut(*k) {
                        slot.extend(diffs.iter().cloned());
                    }
                }
            }
            for (_, pick, why) in &locals[n].guarded_barred {
                if let [(bn, k)] = pick.as_slice()
                    && bn == &bc.name
                {
                    extra_touching.insert(n);
                    extra_barred_by_alt
                        .entry(n)
                        .or_default()
                        .insert(*k, why.clone());
                }
            }
        }
        guarded_joint
            .retain(|(_, pick, _)| !matches!(pick.as_slice(), [(bn, _)] if bn == &bc.name));
        let mut touching: BTreeSet<usize> = partial_alts.union(&extra_touching).copied().collect();
        for &o in &joint_partial_orbits {
            for &n in &live {
                if locals[n].orbit == o {
                    touching.insert(n);
                }
            }
        }
        let all_orbits: Vec<usize> = touching
            .iter()
            .map(|&n| locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let orig_by = found
            .option_rows
            .by
            .get(bc.name.as_str())
            .cloned()
            .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
        let orig_dropped = found
            .option_rows
            .dropped
            .get(bc.name.as_str())
            .cloned()
            .unwrap_or_default();
        let mut all_ev_vls: BTreeSet<(String, String)> = BTreeSet::new();
        for slot in &orig_by {
            for d in slot {
                if let Some(ev) = edge_var_of(d) {
                    if uncond.variables.contains(ev) {
                        partial_modified_evs.insert(ev.to_string());
                    }
                    if let Some(vl) = via_layer_of(ev) {
                        all_ev_vls.insert(vl);
                    }
                }
            }
        }
        for &n in &partial_alts {
            if let Some(opts) = locals[n].partial_base_option_rows.get(bc.name.as_str()) {
                for slot in opts {
                    for d in slot {
                        if let Some(ev) = edge_var_of(d) {
                            if uncond.variables.contains(ev) {
                                partial_modified_evs.insert(ev.to_string());
                            }
                            if let Some(vl) = via_layer_of(ev) {
                                all_ev_vls.insert(vl);
                            }
                        }
                    }
                }
            }
        }
        for slots in extra_joint_by_alt.values() {
            for slot in slots {
                for d in slot {
                    if let Some(ev) = edge_var_of(d) {
                        if uncond.variables.contains(ev) {
                            partial_modified_evs.insert(ev.to_string());
                        }
                        if let Some(vl) = via_layer_of(ev) {
                            all_ev_vls.insert(vl);
                        }
                    }
                }
            }
        }
        for vl in all_ev_vls {
            let entry = overridden_vias.setdefault(vl, BTreeSet::new);
            entry.extend(touching.iter().copied());
        }
        // Any cut dropped by every live alternative of some orbit is always
        // dropped from `bc`'s choice definition.
        for &o in &all_orbits {
            let live_o: Vec<usize> = live
                .iter()
                .copied()
                .filter(|&m| locals[m].orbit == o)
                .collect();
            if live_o.is_empty() {
                continue;
            }
            for (v, cuts) in &bc.members {
                for cut in cuts {
                    if live_o.iter().all(|&m| {
                        locals[m]
                            .dropped_base_cuts
                            .get(v.as_str())
                            .is_some_and(|lost| lost.contains(cut))
                    }) {
                        always_narrowed_choices
                            .setdefault(bc.name.clone(), BTreeSet::new)
                            .insert((v.clone(), cut.clone()));
                    }
                }
            }
        }
        let single_live_orbit_alt = if all_orbits.len() == 1 {
            let o = all_orbits[0];
            let live_o: Vec<usize> = live
                .iter()
                .copied()
                .filter(|&m| locals[m].orbit == o)
                .collect();
            if live_o.len() == 1 && partial_alts.contains(&live_o[0]) {
                Some(live_o[0])
            } else {
                None
            }
        } else {
            None
        };
        if let Some(n) = single_live_orbit_alt {
            let new_by = locals[n]
                .partial_base_option_rows
                .get(bc.name.as_str())
                .cloned()
                .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
            let mut new_evs: BTreeSet<String> = BTreeSet::new();
            for slot in &new_by {
                for d in slot {
                    if let Some(ev) = edge_var_of(d) {
                        new_evs.insert(ev.to_string());
                    }
                }
            }
            found.option_rows.by.insert(bc.name.clone(), new_by);
            if let Some(dropped) = locals[n].partial_base_option_dropped.get(bc.name.as_str())
                && !dropped.is_empty()
            {
                found
                    .option_rows
                    .dropped
                    .insert(bc.name.clone(), dropped.clone());
            } else {
                found
                    .option_rows
                    .dropped
                    .insert(bc.name.clone(), Ordered::new());
            }
            if let Some(one_diffs) = base_one_edge_diffs.get(bc.name.as_str()) {
                for d in one_diffs {
                    if let Some(ev) = edge_var_of(d)
                        && !new_evs.contains(ev)
                    {
                        partial_dropped_evs.push((bc.name.clone(), d.clone()));
                    }
                }
            }
            continue;
        }
        // Conditional or multi-orbit partial drop: move `found.option_rows`
        // for `bc` into state-guarded `guarded_joint` and
        // `partial_guarded_barred` across all touching orbits' states.
        found
            .option_rows
            .by
            .insert(bc.name.clone(), vec![Vec::new(); bc.options.len()]);
        found
            .option_rows
            .dropped
            .insert(bc.name.clone(), Ordered::new());
        let mut emit_state_opts =
            |g: &str,
             by_slots: &[Vec<Wide>],
             dropped_map: Option<&Ordered<usize, String>>,
             fill_missing_alts: Option<&[usize]>| {
                for (k, slot) in by_slots.iter().enumerate() {
                    let mut diffs = slot.clone();
                    if let Some(active) = fill_missing_alts
                        && let Some(one_diffs) = base_one_edge_diffs.get(bc.name.as_str())
                    {
                        let present: HashSet<&str> = slot.iter().filter_map(edge_var_of).collect();
                        for d in one_diffs {
                            if let Some(ev) = edge_var_of(d)
                                && !present.contains(ev)
                                && uncond.variables.contains(ev)
                            {
                                let replaced = via_layer_of(ev).is_some_and(|vl| {
                                    repl_alts
                                        .get(&vl)
                                        .is_some_and(|rs| active.iter().any(|a| rs.contains(a)))
                                });
                                let mut filled = d.clone();
                                if replaced {
                                    filled.distance = 0;
                                }
                                diffs.push(filled);
                            }
                        }
                    }
                    if !diffs.is_empty() {
                        guarded_joint.push((g.to_string(), vec![(bc.name.clone(), k)], diffs));
                    }
                }
                if let Some(dm) = dropped_map {
                    for (&k, why) in dm.iter() {
                        partial_guarded_barred.push((
                            g.to_string(),
                            vec![(bc.name.clone(), k)],
                            why.clone(),
                        ));
                    }
                }
            };
        let mut orbit_opts: Vec<Vec<(Option<usize>, String)>> =
            Vec::with_capacity(all_orbits.len());
        for &o in &all_orbits {
            let mut opts_o: Vec<(Option<usize>, String)> = Vec::new();
            let untouched: Vec<usize> = live
                .iter()
                .copied()
                .filter(|&m| locals[m].orbit == o && !touching.contains(&m))
                .collect();
            if !untouched.is_empty() {
                let u = guards.or_alts(
                    &mut found.constraints,
                    &locals,
                    &untouched,
                    "base choice partial-drop untouched-orbit indicator",
                )?;
                opts_o.push((None, u));
            }
            for &n in &touching {
                if locals[n].orbit == o {
                    opts_o.push((Some(n), locals[n].guard.clone()));
                }
            }
            orbit_opts.push(opts_o);
        }
        let state_count: usize = orbit_opts
            .iter()
            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
            .unwrap_or(usize::MAX);
        if state_count > 256 {
            return Err(Error::Layout(format!(
                "{}: too many orbits ({}) modifying partially dropped cuts",
                bc.name,
                all_orbits.len()
            )));
        }
        let mut states: Vec<Vec<(Option<usize>, String)>> = vec![Vec::new()];
        for opts_o in &orbit_opts {
            let mut next = Vec::with_capacity(states.len() * opts_o.len());
            for prev in &states {
                for opt in opts_o {
                    let mut s = prev.clone();
                    s.push(opt.clone());
                    next.push(s);
                }
            }
            states = next;
        }
        for state in states {
            let lits: Vec<String> = state.iter().map(|(_, lit)| lit.clone()).collect();
            let active_touching: Vec<usize> = state.iter().filter_map(|(on, _)| *on).collect();
            let state_names: Vec<String> = active_touching
                .iter()
                .map(|&n| locals[n].choice[0].0.clone())
                .collect();
            let b_state = guards.and_lits(
                &mut found.constraints,
                &mut ordering.boths,
                &lits,
                "base choice partial-drop state",
                &state_names,
            )?;
            match active_touching.as_slice() {
                [] => {
                    emit_state_opts(&b_state, &orig_by, Some(&orig_dropped), None);
                }
                [n] => {
                    if partial_alts.contains(n) {
                        let new_by = locals[*n]
                            .partial_base_option_rows
                            .get(bc.name.as_str())
                            .cloned()
                            .unwrap_or_else(|| vec![Vec::new(); bc.options.len()]);
                        let new_dropped =
                            locals[*n].partial_base_option_dropped.get(bc.name.as_str());
                        emit_state_opts(
                            &b_state,
                            &new_by,
                            new_dropped,
                            Some(active_touching.as_slice()),
                        );
                    } else {
                        let mut merged_by = orig_by.clone();
                        if let Some(extra_slots) = extra_joint_by_alt.get(n) {
                            for (k, extra_diffs) in extra_slots.iter().enumerate() {
                                if extra_diffs.is_empty() {
                                    continue;
                                }
                                let ov_evs: HashSet<&str> =
                                    extra_diffs.iter().filter_map(edge_var_of).collect();
                                if let Some(slot) = merged_by.get_mut(k) {
                                    slot.retain(|d| {
                                        edge_var_of(d).is_none_or(|ev| !ov_evs.contains(ev))
                                    });
                                    slot.extend(extra_diffs.iter().cloned());
                                }
                            }
                        }
                        let mut merged_dropped = orig_dropped.clone();
                        if let Some(extra_bar) = extra_barred_by_alt.get(n) {
                            for (&k, why) in extra_bar.iter() {
                                merged_dropped.insert(k, why.clone());
                            }
                        }
                        emit_state_opts(&b_state, &merged_by, Some(&merged_dropped), None);
                    }
                }
                _ => {
                    if !combo_cache.contains_key(&active_touching) {
                        let built = combo_base_option_rows(
                            given,
                            &locals,
                            &active_touching,
                            solver.clone(),
                        )?;
                        combo_cache.insert(active_touching.clone(), built);
                    }
                    match combo_cache.get(&active_touching).expect("cached combo") {
                        None => {
                            found.constraints.add_row(row(
                                vec![(b_state, 1)],
                                0,
                                Some(0),
                                &format!(
                                    "{}: co-active site overrides on partially dropped cuts conflict",
                                    bc.name
                                ),
                                &state_names,
                                "",
                                "",
                            )?);
                        }
                        Some(Combination {
                            option_rows: combo_opts,
                            ..
                        }) => {
                            combined.insert(b_state.clone(), active_touching.clone());
                            if let Some(combo_by) = combo_opts.by.get(bc.name.as_str()) {
                                let combo_dropped = combo_opts.dropped.get(bc.name.as_str());
                                emit_state_opts(
                                    &b_state,
                                    combo_by,
                                    combo_dropped,
                                    Some(active_touching.as_slice()),
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    let mut overridden_dropped_one: BTreeSet<(String, String)> = BTreeSet::new();
    for ((base_name, k, ev), edge_touching) in overridden.iter() {
        if reconciled_partial_choices.contains(base_name) {
            continue;
        }
        if always_dropped_choices.contains(base_name) {
            if base_one_index.get(base_name.as_str()) != Some(k) {
                continue;
            }
            overridden_dropped_one.insert((base_name.clone(), ev.clone()));
        }
        let touching = via_layer_of(ev)
            .and_then(|vl| overridden_vias.get(&vl))
            .unwrap_or(edge_touching);
        let Some(opts) = found.option_rows.by.get_mut(base_name.as_str()) else {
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
        let orbits: Vec<usize> = touching
            .iter()
            .map(|&n| locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if orbits.len() == 1 {
            let o = orbits[0];
            for &m in &live {
                if locals[m].orbit == o && !edge_touching.contains(&m) {
                    guarded_joint.push((
                        locals[m].guard.clone(),
                        vec![(base_name.clone(), *k)],
                        moved.clone(),
                    ));
                }
            }
            continue;
        }
        let mut single_ev: HashMap<usize, Vec<Wide>> = HashMap::new();
        for (g, pick, diffs) in &mut guarded_joint {
            if let [(bn, pk)] = pick.as_slice()
                && bn == base_name
                && pk == k
                && let Some(&n) = guard_to_local.get(g.as_str())
                && touching.contains(&n)
            {
                let mut pulled: Vec<Wide> = Vec::new();
                let mut rest: Vec<Wide> = Vec::with_capacity(diffs.len());
                for d in diffs.drain(..) {
                    if edge_var_of(&d) == Some(ev.as_str()) {
                        pulled.push(d);
                    } else {
                        rest.push(d);
                    }
                }
                *diffs = rest;
                if !pulled.is_empty() {
                    single_ev.entry(n).or_default().extend(pulled);
                }
            }
        }
        guarded_joint.retain(|(_, _, diffs)| !diffs.is_empty());
        let mut orbit_opts: Vec<Vec<(Option<usize>, String)>> = Vec::with_capacity(orbits.len());
        for &o in &orbits {
            let mut opts_o: Vec<(Option<usize>, String)> = Vec::new();
            let untouched: Vec<usize> = live
                .iter()
                .copied()
                .filter(|&m| locals[m].orbit == o && !touching.contains(&m))
                .collect();
            if !untouched.is_empty() {
                let u = guards.or_alts(
                    &mut found.constraints,
                    &locals,
                    &untouched,
                    "base via override untouched-orbit indicator",
                )?;
                opts_o.push((None, u));
            }
            for &n in touching {
                if locals[n].orbit == o {
                    opts_o.push((Some(n), locals[n].guard.clone()));
                }
            }
            orbit_opts.push(opts_o);
        }
        let state_count: usize = orbit_opts
            .iter()
            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
            .unwrap_or(usize::MAX);
        if state_count > 256 {
            return Err(Error::Layout(format!(
                "{base_name}: too many orbits ({}) overriding {ev}",
                orbits.len()
            )));
        }
        let mut states: Vec<Vec<(Option<usize>, String)>> = vec![Vec::new()];
        for opts_o in &orbit_opts {
            let mut next = Vec::with_capacity(states.len() * opts_o.len());
            for prev in &states {
                for opt in opts_o {
                    let mut s = prev.clone();
                    s.push(opt.clone());
                    next.push(s);
                }
            }
            states = next;
        }
        for state in states {
            let lits: Vec<String> = state.iter().map(|(_, lit)| lit.clone()).collect();
            let active_touching: Vec<usize> = state.iter().filter_map(|(on, _)| *on).collect();
            let state_names: Vec<String> = active_touching
                .iter()
                .map(|&n| locals[n].choice[0].0.clone())
                .collect();
            let b_state = guards.and_lits(
                &mut found.constraints,
                &mut ordering.boths,
                &lits,
                "base via override state",
                &state_names,
            )?;
            match active_touching.as_slice() {
                [] => {
                    guarded_joint.push((b_state, vec![(base_name.clone(), *k)], moved.clone()));
                }
                [n] => {
                    let diffs = single_ev.get(n).unwrap_or(&moved);
                    guarded_joint.push((b_state, vec![(base_name.clone(), *k)], diffs.clone()));
                }
                _ => {
                    if !combo_cache.contains_key(&active_touching) {
                        let built = combo_base_option_rows(
                            given,
                            &locals,
                            &active_touching,
                            solver.clone(),
                        )?;
                        combo_cache.insert(active_touching.clone(), built);
                    }
                    match combo_cache.get(&active_touching).expect("cached combo") {
                        None => {
                            found.constraints.add_row(row(
                                vec![(b_state, 1)],
                                0,
                                Some(0),
                                &format!("{base_name}: co-active site overrides on {ev} conflict"),
                                &state_names,
                                "",
                                "",
                            )?);
                        }
                        Some(Combination {
                            option_rows: combo_opts,
                            ..
                        }) => {
                            combined.insert(b_state.clone(), active_touching.clone());
                            if let Some(combo_slot) = combo_opts
                                .by
                                .get(base_name.as_str())
                                .and_then(|o| o.get(*k))
                            {
                                let combo_diffs: Vec<Wide> = combo_slot
                                    .iter()
                                    .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                                    .cloned()
                                    .collect();
                                if !combo_diffs.is_empty() {
                                    guarded_joint.push((
                                        b_state,
                                        vec![(base_name.clone(), *k)],
                                        combo_diffs,
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if !overridden.is_empty() || !partial_modified_evs.is_empty() {
        let mut overridden_evs: BTreeSet<String> = overridden
            .iter()
            .map(|((_, _, ev), _)| ev.clone())
            .collect();
        overridden_evs.extend(partial_modified_evs.iter().cloned());
        let drop_stale = |a: &str, b: &str, reason: &str| {
            reason.ends_with(" by its cuts")
                && (overridden_evs.contains(a) || overridden_evs.contains(b))
        };
        found.constraints.relax_edges(drop_stale)?;
        frozen.relax_edges(drop_stale)?;
        for ev in &overridden_evs {
            // Never emit unconditional `edge_bounds` for alternative-only
            // `$room.*`/`$pad.*` variables absent from `D_uncond`: private
            // variables are pinned to 0 when their alternative is inactive, so
            // unconditional bounds would force the alternative active.
            if !uncond.variables.contains(ev.as_str()) {
                continue;
            }
            let mut states_ev: Vec<Vec<Wide>> = Vec::new();
            for (_, opts) in found.option_rows.by.iter() {
                for slot in opts {
                    let here: Vec<Wide> = slot
                        .iter()
                        .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                        .cloned()
                        .collect();
                    if !here.is_empty() {
                        states_ev.push(here);
                    }
                }
            }
            for (_, _, diffs) in &guarded_joint {
                let here: Vec<Wide> = diffs
                    .iter()
                    .filter(|d| edge_var_of(d) == Some(ev.as_str()))
                    .cloned()
                    .collect();
                if !here.is_empty() {
                    states_ev.push(here);
                }
            }
            for d in via_rows::edge_bounds(&states_ev) {
                found
                    .constraints
                    .add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
                frozen.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
            }
        }
    }
    // Pin `$pad.*`/`$room.*` edge variables of dropped base choices (and
    // unconditionally dropped layers of partially dropped choices) to
    // `Way::One`: unconditionally when dropped by every surviving alternative
    // (before `keep_off_guarded` and `orders_opened`, skipping edge variables
    // whose `Way::One` diffs are overridden by a site alternative), or guarded
    // by `!g_keep` when dropped by only some alternatives. When every live
    // alternative of some orbit replaces a dropped via's `(via, layer)` pad
    // with a fixed natural-array footprint (whose side enclosure can be
    // narrower than a single-cut `Way::One` pad), relax `D_uncond`'s stale
    // `" by its cuts"` bounds and collapse that stale edge var to offset 0 so
    // `D_uncond`'s old pin-window constraints never over-constrain the array.
    let mut always_replaced_pad_layers: BTreeSet<(String, String)> = BTreeSet::new();
    if !always_dropped_choices.is_empty() || !partial_dropped_evs.is_empty() {
        for (vl, alts) in &repl_alts {
            let orbits: BTreeSet<usize> = alts.iter().map(|&n| locals[n].orbit).collect();
            if orbits.iter().any(|&o| {
                live.iter()
                    .filter(|&&m| locals[m].orbit == o)
                    .all(|m| alts.contains(m))
            }) {
                always_replaced_pad_layers.insert(vl.clone());
            }
        }
    }
    let mut collapsed_evs: BTreeSet<String> = BTreeSet::new();
    for bc_name in &always_dropped_choices {
        if let Some(diffs) = base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                if let Some(ev) = edge_var_of(d)
                    && !overridden_dropped_one.contains(&(bc_name.clone(), ev.to_string()))
                    && via_layer_of(ev).is_some_and(|vl| always_replaced_pad_layers.contains(&vl))
                {
                    collapsed_evs.insert(ev.to_string());
                }
            }
        }
    }
    for (_, d) in &partial_dropped_evs {
        if let Some(ev) = edge_var_of(d)
            && via_layer_of(ev).is_some_and(|vl| always_replaced_pad_layers.contains(&vl))
        {
            collapsed_evs.insert(ev.to_string());
        }
    }
    if !collapsed_evs.is_empty() {
        let drop_stale = |a: &str, b: &str, reason: &str| {
            reason.ends_with(" by its cuts")
                && (collapsed_evs.contains(a) || collapsed_evs.contains(b))
        };
        found.constraints.relax_edges(drop_stale)?;
        frozen.relax_edges(drop_stale)?;
    }
    for bc_name in &always_dropped_choices {
        if let Some(diffs) = base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                if edge_var_of(d).is_some_and(|ev| {
                    overridden_dropped_one.contains(&(bc_name.clone(), ev.to_string()))
                }) {
                    continue;
                }
                let dist = if edge_var_of(d).is_some_and(|ev| collapsed_evs.contains(ev)) {
                    0
                } else {
                    d.distance
                };
                found
                    .constraints
                    .add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
                frozen.add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
            }
        }
    }
    for (_, d) in &partial_dropped_evs {
        let dist = if edge_var_of(d).is_some_and(|ev| collapsed_evs.contains(ev)) {
            0
        } else {
            d.distance
        };
        found
            .constraints
            .add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
        frozen.add(&d.before, &d.after, dist, &d.reason, &d.names, "")?;
    }
    // Anchor alternative-only variables shared by two or more live alternatives
    // (excluded from `privates`, such as a base via's `$room.<via>.<layer>.*`
    // created by two sites on the same layer) to 0 whenever none of those
    // alternatives are drawn, so CP-SAT never reports them `Unanchored`.
    let mut shared_var_alts: Ordered<String, BTreeSet<usize>> = Ordered::new();
    for &n in &live {
        for v in locals[n].variables.difference(&uncond.variables) {
            if v != "$zero"
                && !metric::binary(v)
                && !found.constraints.pinned.contains_key(v.as_str())
            {
                shared_var_alts
                    .setdefault(v.clone(), BTreeSet::new)
                    .insert(n);
            }
        }
    }
    for (v, alts) in shared_var_alts.iter() {
        if alts.len() < 2 {
            continue;
        }
        let orbits: Vec<usize> = alts
            .iter()
            .map(|&n| locals[n].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut off_lits: Vec<String> = Vec::with_capacity(orbits.len());
        let mut always_active = false;
        for &o in &orbits {
            let off: Vec<usize> = live
                .iter()
                .copied()
                .filter(|&m| locals[m].orbit == o && !alts.contains(&m))
                .collect();
            if off.is_empty() {
                always_active = true;
                break;
            }
            off_lits.push(guards.or_alts(
                &mut found.constraints,
                &locals,
                &off,
                "shared alternative variable off-orbit indicator",
            )?);
        }
        if always_active {
            continue;
        }
        let site_names: Vec<String> = orbits
            .iter()
            .map(|&o| {
                given.sites.graph.sites[given.sites.orbits[o].sites[0]]
                    .name
                    .clone()
            })
            .collect();
        let g_none = guards.and_lits(
            &mut found.constraints,
            &mut ordering.boths,
            &off_lits,
            "shared alternative variable inactive",
            &site_names,
        )?;
        found.constraints.add_row(
            row(
                vec![(v.clone(), 1)],
                0,
                Some(0),
                &format!("{v} at 0 where none of its alternatives are drawn"),
                &site_names,
                "",
                "",
            )?
            .with_enforcement(g_none, false),
        );
    }
    for (bc_name, g_keep) in base_keep_guard.iter() {
        if let Some(diffs) = base_one_edge_diffs.get(bc_name.as_str()) {
            for d in diffs {
                add_guarded_wide_row(&mut found.constraints, g_keep, true, d)?;
            }
        }
    }
    let mut priv_one_index: HashMap<String, usize> = HashMap::new();
    for &n in &live {
        let l = &locals[n];
        for c in &l.choices {
            let expanded = c.every_way();
            let Some(k_one) = expanded
                .options
                .iter()
                .position(|o| results::way(o) == results::Way::One)
            else {
                continue;
            };
            priv_one_index.insert(c.name.clone(), k_one);
            let Some(slot) = l
                .option_rows
                .by
                .get(c.name.as_str())
                .and_then(|opts| opts.get(k_one))
            else {
                continue;
            };
            let one_diffs: Vec<&Wide> = slot.iter().filter(|d| edge_var_of(d).is_some()).collect();
            if always_dropped_priv_choices.contains(&c.name) {
                for d in &one_diffs {
                    add_guarded_wide_row(&mut found.constraints, &l.guard, false, d)?;
                }
            } else if let Some(drop_lits) = priv_drop_combo_lits.get(c.name.as_str()) {
                for drop_lit in drop_lits {
                    for d in &one_diffs {
                        add_guarded_wide_row(&mut found.constraints, drop_lit, false, d)?;
                    }
                }
            }
        }
    }
    // Aggregate base object pairs joined on a conductor layer by live site
    // alternatives into `always_joined` (every live alternative of some orbit
    // joins the pair on that layer) and `cond_joined` (only some alternatives
    // join it, carrying the exact boolean indicator `g_disjoint` that no
    // joining alternative is chosen).
    let mut always_joined: Ordered<Pair, BTreeSet<String>> = Ordered::new();
    let mut cond_joined: Ordered<(Pair, String), CondJoin> = Ordered::new();
    {
        let mut joined_alts: Ordered<(Pair, String), BTreeSet<usize>> = Ordered::new();
        for &n in &live {
            for (p, layers) in locals[n].base_joined_layers.iter() {
                for layer in layers {
                    joined_alts
                        .setdefault((p.clone(), layer.clone()), BTreeSet::new)
                        .insert(n);
                }
            }
        }
        for ((p, layer), join_alts) in joined_alts.iter() {
            let join_orbits: Vec<usize> = join_alts
                .iter()
                .map(|&n| locals[n].orbit)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut orbit_not_joined: Ordered<usize, String> = Ordered::new();
            let mut is_always = false;
            for &o in &join_orbits {
                let non_joiners: Vec<usize> = live
                    .iter()
                    .copied()
                    .filter(|&m| locals[m].orbit == o && !join_alts.contains(&m))
                    .collect();
                if non_joiners.is_empty() {
                    is_always = true;
                    break;
                }
                let lit = guards.or_alts(
                    &mut found.constraints,
                    &locals,
                    &non_joiners,
                    "base pair disjoint-orbit indicator",
                )?;
                orbit_not_joined.insert(o, lit);
            }
            if is_always {
                always_joined
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
            } else {
                let lits: Vec<String> = orbit_not_joined.iter().map(|(_, l)| l.clone()).collect();
                let first_alt = *join_alts.iter().next().expect("a joining alternative");
                let site = locals[first_alt].choice[0].0.clone();
                let g_disjoint = guards.and_lits(
                    &mut found.constraints,
                    &mut ordering.boths,
                    &lits,
                    "base pair site-disjoint state",
                    std::slice::from_ref(&site),
                )?;
                cond_joined.insert(
                    (p.clone(), layer.clone()),
                    CondJoin {
                        join_alts: join_alts.clone(),
                        orbit_not_joined,
                        g_disjoint,
                        site,
                    },
                );
            }
        }
    }
    // Every authored `width` statement unused by `D_uncond` must be consumed
    // by at least one selected site alternative so `draw_pass`'s complete-graph
    // `widths::sized` check never refuses a Decide winner.
    let base_widths = widths::used_names(&read.graph, &read.nets, tech);
    for w in &given.request.graph.widths {
        if base_widths.contains(&w.name) {
            continue;
        }
        let consumers: Vec<(String, i128)> = live
            .iter()
            .filter(|&&n| locals[n].widths_used.contains(&w.name))
            .map(|&n| (locals[n].guard.clone(), 1))
            .collect();
        if consumers.is_empty() {
            return Err(Error::Layout(widths::unused_message(w, tech)));
        }
        let site_names: Vec<String> = live
            .iter()
            .filter(|&&n| locals[n].widths_used.contains(&w.name))
            .map(|&n| locals[n].choice[0].0.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        found.constraints.add_row(row(
            consumers,
            1,
            None,
            &format!(
                "width {}: at least one site alternative carries a sized segment",
                w.name
            ),
            &site_names,
            "",
            "",
        )?);
    }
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
    let crossed = kept.kept.crossed.clone();
    let mut stated_orders: Vec<SpatialOrder> = Vec::new();
    // Every Constraint failure after discovery carries the crossings and
    // forced orders so `draw`'s room lookup (`draw/lowering.rs::room`) runs
    // `site_room_of` for site-bearing graphs too, matching `assembly::lower`.
    let attempt = (|| -> Result<Made<S>, Error> {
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
        // A room's build holds the rows' span its own way (`least_gaps`).
        let in_solve = if room {
            row_places::InSolve {
                spans: Vec::new(),
                between: Vec::new(),
                ties: Vec::new(),
                own: Vec::new(),
            }
        } else {
            row_places::rows_in_solve(&mut found.constraints, placed, &held_rows.row_names)?
        };
        let discovery = Discovery {
            kept: kept.kept.clone(),
            big,
            in_solve,
        };
        // Inject synthetic conductor join tokens for base pairs joined by live
        // site alternatives so `D_uncond`'s `orders_opened` and `near_pairs`
        // never emit unconditional separation on metal layers that a site
        // alternative joins as one conductor.
        let mut joined_all = read.joined.clone();
        let mut joined_always = read.joined.clone();
        let mut always_join_idx = 0usize;
        for (p, layers) in always_joined.iter() {
            for layer in layers {
                joined_all
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
                joined_always
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
                let tok = format!("$site_joined.always.{always_join_idx}");
                always_join_idx += 1;
                for f in &mut found.footprints {
                    if f.layer == *layer && (f.owner == p.0 || f.owner == p.1) {
                        f.joins.insert(tok.clone());
                    }
                }
                for owner in [&p.0, &p.1] {
                    if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                        for r in rooms {
                            if r.layer == *layer {
                                r.joins.insert(tok.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut cond_fp_tokens: Vec<(usize, String)> = Vec::new();
        let mut cond_room_tokens: Vec<(String, usize, String)> = Vec::new();
        for (cond_join_idx, ((p, layer), _)) in cond_joined.iter().enumerate() {
            joined_all
                .setdefault(p.clone(), BTreeSet::new)
                .insert(layer.clone());
            let tok = format!("$site_joined.cond.{cond_join_idx}");
            for (idx, f) in found.footprints.iter_mut().enumerate() {
                if f.layer == *layer
                    && (f.owner == p.0 || f.owner == p.1)
                    && f.joins.insert(tok.clone())
                {
                    cond_fp_tokens.push((idx, tok.clone()));
                }
            }
            for owner in [&p.0, &p.1] {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    for (r_idx, r) in rooms.iter_mut().enumerate() {
                        if r.layer == *layer && r.joins.insert(tok.clone()) {
                            cond_room_tokens.push((owner.clone(), r_idx, tok.clone()));
                        }
                    }
                }
            }
        }
        // The graph's arrays and open orders, as the decide pass states them.
        let how = How {
            choices: given.every,
            free_gaps: true,
            alike: given.alike,
            completing: true,
            joined: Some(&joined_all),
            ..How::default()
        };
        // Snapshot `found.constraints`'s unconditional difference graph right
        // before `orders_opened` so `cross_clusters` sees the exact same
        // base-only separation predicate as `array_rule::selected` (including
        // unconditional `keep_off_guarded` and `rows_in_solve` differences, and
        // before `opened_orders` states new orders).
        let mut uncond_clusters = found.constraints.copy_of_differences();
        let orders = crate::orders_opened(read, &held_rows, &mut found, &discovery, &how)?;
        stated_orders = orders.opened.stated.clone();
        // For pairs joined by ONLY SOME alternatives (`cond_joined`), discover
        // their disjoint-state separation orders once on `D_uncond` without
        // the conditional join tokens so `offered_held` can guard them by
        // `g_disjoint`.
        let mut cond_probe =
            (!cond_joined.is_empty()).then(|| uncond_clusters.copy_of_differences());
        let cond_offered: Vec<Offered> = if !cond_joined.is_empty() {
            for (idx, tok) in &cond_fp_tokens {
                found.footprints[*idx].joins.remove(tok);
            }
            for (owner, r_idx, tok) in &cond_room_tokens {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    rooms[*r_idx].joins.remove(tok);
                }
            }
            let cond_items: BTreeSet<String> = cond_joined
                .iter()
                .flat_map(|((p, _), _)| [p.0.clone(), p.1.clone()])
                .collect();
            let pinned = found.constraints.pinned.clone();
            let moving = |owner: &str, shape: &Shape| {
                placing::moving(
                    &pinned,
                    owner,
                    shape,
                    &held_rows.shape_rows,
                    &held_rows.shape_tops,
                    &held_rows.rows_at,
                    &held_rows.shape_frames,
                )
            };
            let rooms = found.pad_sets.rooms();
            let opening = Opening {
                request: read.request,
                graph: &read.graph,
                tech,
                footprints: &found.footprints,
                base_shapes: &read.base_shapes,
                joints: &found.joints,
                objects: &read.objects,
                places: &read.places,
                moving: &moving,
                kind_pads: &found.pad_sets.kind_pads,
                rooms: &rooms,
                room_ways: &found.pad_sets.room_ways,
                spaced: &read.spaced,
                clustered: &orders.clustered,
                terminals: &read.terminals,
                continued: &read.continued,
                order_spaces: &found.order_spaces,
                runs: &read.runs,
                big,
                dry: false,
                joined: &joined_always,
                object_joints: &found.object_joints,
                explain: None,
            };
            let found_cond = offered_pairs(
                cond_probe.as_mut().expect("cond_probe"),
                &opening,
                &|name| cond_items.contains(name),
            )?;
            for (idx, tok) in &cond_fp_tokens {
                found.footprints[*idx].joins.insert(tok.clone());
            }
            for (owner, r_idx, tok) in &cond_room_tokens {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    rooms[*r_idx].joins.insert(tok.clone());
                }
            }
            found_cond
        } else {
            Vec::new()
        };
        // The layout's orders of base items, which no alternative's model states,
        // held where an alternative, or several orbits' together, is taken, as
        // its shapes stand them: each in the form in which the draw pass holds
        // it (`base_orders_held`).
        for &n in &live {
            base_orders_held(
                &mut found.constraints,
                &mut frozen,
                &uncond,
                &orders.opened.held,
                &locals[n].guard,
                &private[n],
                &locals[n].base_orders,
            )?;
        }
        for (state, touching) in combined.iter() {
            let Some(Some(combination)) = combo_cache.get(touching) else {
                continue;
            };
            base_orders_held(
                &mut found.constraints,
                &mut frozen,
                &uncond,
                &orders.opened.held,
                state,
                &BTreeSet::new(),
                &combination.base_orders,
            )?;
        }
        // Pairs already ordered unconditionally by base `orders_opened`, skipped in
        // `offered_held` when a site alternative's `changed_base_vias` also
        // inspected them locally.
        let canonical_pair = |o: &SpatialOrder| {
            let mut items = o.items.clone();
            items.sort();
            let mut layers = o.layers.clone();
            layers.sort();
            (items, layers)
        };
        let mut base_ordered_pairs: HashSet<(Vec<String>, Vec<String>)> = HashSet::new();
        for o in &orders.opened.stated {
            base_ordered_pairs.insert(canonical_pair(o));
        }
        for opts in &orders.opened.choices {
            if let Some((_, o)) = opts.first() {
                base_ordered_pairs.insert(canonical_pair(o));
            }
        }
        // Detect cross-orbit collinear straight runs (e.g. orbit 0's `v0->v1`
        // m4 segment continuing into orbit 1's `v1->v2` m4 segment) so a local
        // model's `offered` or `near` never forces a private segment apart
        // from a base via that another orbit merges into the same straight run.
        let mut orbit_live_count: HashMap<usize, usize> = HashMap::new();
        for &n in &live {
            *orbit_live_count.entry(locals[n].orbit).or_insert(0) += 1;
        }
        let mut always_site_segs: Vec<(usize, &graph_rust_proto::ledare::routing::Segment)> =
            Vec::new();
        let mut always_site_alias = read.alias.clone();
        for &n in &live {
            if orbit_live_count[&locals[n].orbit] == 1 {
                for s in &locals[n].own_segments {
                    always_site_segs.push((locals[n].orbit, s));
                }
                for (k, v) in locals[n].own_alias.iter() {
                    always_site_alias.insert(k.clone(), v.clone());
                }
            }
        }
        let mut priv_always_joined: HashMap<usize, BTreeSet<(Pair, String)>> = HashMap::new();
        let mut priv_cond_joined: HashMap<(usize, Pair, String), Vec<String>> = HashMap::new();
        {
            let run_pairs = |runs: &[Vec<graph_rust_proto::ledare::routing::Segment>]| {
                let mut out: BTreeSet<(Pair, String)> = BTreeSet::new();
                for run in runs {
                    if run.len() < 2 {
                        continue;
                    }
                    let layer = &run[0].layer;
                    let mut members: BTreeSet<&str> = BTreeSet::new();
                    for s in run {
                        members.insert(s.name.as_str());
                        members.insert(s.start.as_str());
                        members.insert(s.end.as_str());
                    }
                    let list: Vec<&str> = members.into_iter().collect();
                    for (i, &a) in list.iter().enumerate() {
                        for &b in &list[i + 1..] {
                            out.insert((graph_rows::pair(a, b), layer.clone()));
                        }
                    }
                }
                out
            };
            for &n in &live {
                let l = &locals[n];
                if l.own_segments.is_empty() {
                    continue;
                }
                let mut seg_layers: HashSet<&str> =
                    l.own_segments.iter().map(|s| s.layer.as_str()).collect();
                let mut base_plus_always: Vec<_> = read
                    .graph
                    .segments
                    .iter()
                    .filter(|s| seg_layers.contains(s.layer.as_str()))
                    .cloned()
                    .collect();
                for &(o, s) in &always_site_segs {
                    if o != l.orbit && seg_layers.contains(s.layer.as_str()) {
                        base_plus_always.push(s.clone());
                    }
                }
                base_plus_always.extend(l.own_segments.iter().cloned());
                let mut alias_n = always_site_alias.clone();
                for (k, v) in l.own_alias.iter() {
                    alias_n.insert(k.clone(), v.clone());
                }
                let always_pairs = graph_rows::straight_runs(&base_plus_always, &alias_n)
                    .map(|runs| run_pairs(&runs))
                    .unwrap_or_default();
                if !always_pairs.is_empty() {
                    priv_always_joined.insert(n, always_pairs.clone());
                }
                // Check multi-alternative other orbits whose live alternatives
                // can extend one of `l`'s segments into a longer straight run.
                let mut cond_alts: Ordered<(Pair, String), BTreeSet<usize>> = Ordered::new();
                for &m in &live {
                    if locals[m].orbit == l.orbit
                        || orbit_live_count[&locals[m].orbit] <= 1
                        || locals[m].own_segments.is_empty()
                    {
                        continue;
                    }
                    if !locals[m]
                        .own_segments
                        .iter()
                        .any(|s| seg_layers.contains(s.layer.as_str()))
                    {
                        continue;
                    }
                    let mut segs_nm = base_plus_always.clone();
                    for s in &locals[m].own_segments {
                        if seg_layers.contains(s.layer.as_str()) {
                            segs_nm.push(s.clone());
                        }
                    }
                    let mut alias_nm = alias_n.clone();
                    for (k, v) in locals[m].own_alias.iter() {
                        alias_nm.insert(k.clone(), v.clone());
                    }
                    if let Ok(runs) = graph_rows::straight_runs(&segs_nm, &alias_nm) {
                        for key in run_pairs(&runs) {
                            if !always_pairs.contains(&key) {
                                cond_alts.setdefault(key, BTreeSet::new).insert(m);
                            }
                        }
                    }
                }
                let _ = &mut seg_layers;
                for ((p, layer), join_alts) in cond_alts.iter() {
                    let join_orbits: Vec<usize> = join_alts
                        .iter()
                        .map(|&m| locals[m].orbit)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let mut not_joined_lits = Vec::new();
                    let mut is_always = false;
                    for &o in &join_orbits {
                        let non_joiners: Vec<usize> = live
                            .iter()
                            .copied()
                            .filter(|&m| locals[m].orbit == o && !join_alts.contains(&m))
                            .collect();
                        if non_joiners.is_empty() {
                            is_always = true;
                            break;
                        }
                        not_joined_lits.push(guards.or_alts(
                            &mut found.constraints,
                            &locals,
                            &non_joiners,
                            "merged-run disjoint-orbit indicator",
                        )?);
                    }
                    if is_always {
                        priv_always_joined
                            .entry(n)
                            .or_default()
                            .insert((p.clone(), layer.clone()));
                    } else {
                        priv_cond_joined.insert((n, p.clone(), layer.clone()), not_joined_lits);
                    }
                }
            }
        }
        // Each alternative's orders, where it is taken, cross-orbit array clusters,
        // and two orbits' shapes and authored relations.
        let cross_cl = {
            {
                let mut inactive = Inactive {
                    uncond: &mut frozen,
                    known: &uncond.variables,
                    cache: HashMap::new(),
                };
                if let Some(probe_cond) = cond_probe.as_mut() {
                    let empty_priv = BTreeSet::new();
                    for rels in cond_offered {
                        let Some((first_o, _)) = rels.first() else {
                            continue;
                        };
                        let [a, b] = first_o.items.as_slice() else {
                            continue;
                        };
                        if first_o.layers.is_empty() {
                            continue;
                        }
                        let p = graph_rows::pair(a, b);
                        let cond_ms: Vec<String> = first_o
                            .layers
                            .iter()
                            .filter(|m| cond_joined.contains_key(&(p.clone(), (*m).clone())))
                            .cloned()
                            .collect();
                        if cond_ms.is_empty() {
                            continue;
                        }
                        if cond_ms.len() == 1 {
                            let cj = cond_joined
                                .get(&(p, cond_ms[0].clone()))
                                .expect("cond_joined");
                            offered_held(
                                &mut found.constraints,
                                probe_cond,
                                &mut inactive,
                                &cj.g_disjoint,
                                &cj.site,
                                &empty_priv,
                                &[rels],
                                &mut ordering,
                            )?;
                        } else {
                            let non_cond: Vec<String> = first_o
                                .layers
                                .iter()
                                .filter(|m| !cond_ms.contains(m))
                                .cloned()
                                .collect();
                            let mut all_g: Vec<String> = Vec::with_capacity(cond_ms.len());
                            let mut first_site = String::new();
                            for m in &cond_ms {
                                let cj = cond_joined
                                    .get(&(p.clone(), m.clone()))
                                    .expect("cond_joined");
                                if first_site.is_empty() {
                                    first_site = cj.site.clone();
                                }
                                all_g.push(cj.g_disjoint.clone());
                                let mut layers_m = non_cond.clone();
                                layers_m.push(m.clone());
                                let rels_m =
                                    rebuild_offered_layers(&found.order_spaces, &rels, &layers_m)?;
                                offered_held(
                                    &mut found.constraints,
                                    probe_cond,
                                    &mut inactive,
                                    &cj.g_disjoint,
                                    &cj.site,
                                    &empty_priv,
                                    &[rels_m],
                                    &mut ordering,
                                )?;
                            }
                            let g_all = guards.and_lits(
                                &mut found.constraints,
                                &mut ordering.boths,
                                &all_g,
                                "base pair all-disjoint order",
                                std::slice::from_ref(&first_site),
                            )?;
                            offered_held(
                                &mut found.constraints,
                                probe_cond,
                                &mut inactive,
                                &g_all,
                                &first_site,
                                &empty_priv,
                                &[rels],
                                &mut ordering,
                            )?;
                        }
                    }
                }
                let sync_base_order = |constraints: &mut Constraints<S>,
                                       ordering: &mut Ordering,
                                       l: &Local<S>,
                                       pair: &(Vec<String>, Vec<String>),
                                       rels: &Offered|
                 -> Result<(), Error> {
                    for base_o in orders
                        .opened
                        .stated
                        .iter()
                        .filter(|o| canonical_pair(o) == *pair)
                    {
                        if let Some((_, edges)) = rels
                            .iter()
                            .find(|(ro, _)| open_orders::same_side(ro, base_o))
                        {
                            for d in edges {
                                add_guarded_wide_row(constraints, &l.guard, false, d)?;
                            }
                        } else {
                            constraints.add_row(row(
                                vec![(l.guard.clone(), 1)],
                                0,
                                Some(0),
                                &format!(
                                    "site {}'s alternative {} conflicts with forced base order on {}",
                                    l.choice[0].0,
                                    l.choice[0].1,
                                    base_o.items.join(" and ")
                                ),
                                &[l.choice[0].0.clone()],
                                "",
                                "",
                            )?);
                        }
                    }
                    for opts in &orders.opened.choices {
                        if opts.first().is_none_or(|(_, o)| canonical_pair(o) != *pair) {
                            continue;
                        }
                        for (b_dir, base_o) in opts {
                            if let Some((_, edges)) = rels
                                .iter()
                                .find(|(ro, _)| open_orders::same_side(ro, base_o))
                            {
                                let lit = both(
                                    constraints,
                                    &mut ordering.boths,
                                    &l.guard,
                                    b_dir,
                                    &[l.choice[0].0.clone()],
                                )?;
                                for d in edges {
                                    add_guarded_wide_row(constraints, &lit, false, d)?;
                                }
                            } else {
                                constraints.add_row(row(
                                    vec![(l.guard.clone(), -1), (b_dir.clone(), -1)],
                                    -1,
                                    None,
                                    &format!(
                                        "site {}'s alternative {} cannot take base order on {}",
                                        l.choice[0].0,
                                        l.choice[0].1,
                                        base_o.items.join(" and ")
                                    ),
                                    &[l.choice[0].0.clone()],
                                    "",
                                    "",
                                )?);
                            }
                        }
                    }
                    Ok(())
                };
                for &n in &live {
                    let l = &locals[n];
                    let mut filtered = Vec::new();
                    let mut cond_extra: Vec<(String, Offered)> = Vec::new();
                    for raw_rels in &l.offered {
                        let Some((raw_first, _)) = raw_rels.first() else {
                            filtered.push(raw_rels.clone());
                            continue;
                        };
                        let mut rels_owned: Option<Offered> = None;
                        let mut local_widened: Ordered<String, String> = Ordered::new();
                        let rebuild_for_l = |items: &[String],
                                             src: &Offered,
                                             layers: &[String],
                                             widened_buf: &mut Ordered<String, String>|
                         -> Result<Offered, Error> {
                            let mut extents: Ordered<String, Vec<Footprint>> = Ordered::new();
                            let mut own: Ordered<String, Vec<Footprint>> = Ordered::new();
                            let mut rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
                            *widened_buf = Ordered::new();
                            for item in items {
                                if let Some(fs) = l
                                    .changed_order_extents
                                    .get(item.as_str())
                                    .or_else(|| l.slot_extents.get(item.as_str()))
                                    .or_else(|| found.order_spaces.extents.get(item.as_str()))
                                {
                                    extents.insert(item.clone(), fs.clone());
                                } else {
                                    let fs: Vec<Footprint> = l
                                        .order_shapes
                                        .iter()
                                        .filter(|(f, is_room)| {
                                            !*is_room && f.object() == item.as_str()
                                        })
                                        .map(|(f, _)| f.clone())
                                        .collect();
                                    extents.insert(item.clone(), fs);
                                }
                                if let Some(fs) = l
                                    .changed_order_own
                                    .get(item.as_str())
                                    .or_else(|| l.slot_own.get(item.as_str()))
                                    .or_else(|| found.order_spaces.own.get(item.as_str()))
                                {
                                    own.insert(item.clone(), fs.clone());
                                }
                                if let Some(fs) = l
                                    .changed_order_rooms
                                    .get(item.as_str())
                                    .or_else(|| l.slot_rooms.get(item.as_str()))
                                    .or_else(|| found.order_spaces.rooms.get(item.as_str()))
                                {
                                    rooms.insert(item.clone(), fs.clone());
                                } else {
                                    let rs: Vec<Footprint> = l
                                        .order_shapes
                                        .iter()
                                        .filter(|(f, is_room)| {
                                            *is_room && f.object() == item.as_str()
                                        })
                                        .map(|(f, _)| f.clone())
                                        .collect();
                                    if !rs.is_empty() {
                                        rooms.insert(item.clone(), rs);
                                    }
                                }
                                if let Some(w) = l
                                    .changed_order_widened
                                    .get(item.as_str())
                                    .or_else(|| l.slot_widened.get(item.as_str()))
                                    .or_else(|| found.order_spaces.widened_by.get(item.as_str()))
                                {
                                    widened_buf.insert(item.clone(), w.clone());
                                }
                            }
                            let spaces = graph_rows::OrderSpaces {
                                tech,
                                extents,
                                own,
                                rooms,
                                widened_by: widened_buf,
                                objects: &read.objects,
                                default_space: l
                                    .default_space
                                    .unwrap_or(found.order_spaces.default_space),
                                spaced: &read.spaced,
                                clustered: l.clusters.clone(),
                                gaps: RefCell::new(HashMap::new()),
                                wide: RefCell::new(HashMap::new()),
                                widths: l
                                    .widths
                                    .clone()
                                    .unwrap_or_else(|| found.order_spaces.widths.clone()),
                            };
                            rebuild_offered_layers(&spaces, src, layers)
                        };
                        if let [a, b] = raw_first.items.as_slice()
                            && !raw_first.layers.is_empty()
                        {
                            let p = graph_rows::pair(a, b);
                            let is_pair_base = !l.private.contains(a) && !l.private.contains(b);
                            let priv_always = priv_always_joined.get(&n);
                            let layer_always_joined = |m: &str| -> bool {
                                (is_pair_base
                                    && always_joined.get(&p).is_some_and(|ls| ls.contains(m)))
                                    || priv_always
                                        .is_some_and(|s| s.contains(&(p.clone(), m.to_string())))
                            };
                            if raw_first.layers.iter().any(|m| layer_always_joined(m)) {
                                let kept_ls: Vec<String> = raw_first
                                    .layers
                                    .iter()
                                    .filter(|m| !layer_always_joined(m))
                                    .cloned()
                                    .collect();
                                if kept_ls.is_empty() {
                                    continue;
                                }
                                rels_owned = Some(rebuild_for_l(
                                    &raw_first.items,
                                    raw_rels,
                                    &kept_ls,
                                    &mut local_widened,
                                )?);
                            }
                            let cur = rels_owned.as_ref().unwrap_or(raw_rels);
                            let cur_first = &cur[0].0;
                            let cond_ms: Vec<String> = cur_first
                                .layers
                                .iter()
                                .filter(|m| {
                                    (is_pair_base
                                        && cond_joined
                                            .get(&(p.clone(), (*m).clone()))
                                            .is_some_and(|cj| !cj.join_alts.contains(&n)))
                                        || priv_cond_joined.contains_key(&(
                                            n,
                                            p.clone(),
                                            (*m).clone(),
                                        ))
                                })
                                .cloned()
                                .collect();
                            if !cond_ms.is_empty() {
                                let non_cond: Vec<String> = cur_first
                                    .layers
                                    .iter()
                                    .filter(|m| !cond_ms.contains(m))
                                    .cloned()
                                    .collect();
                                if is_pair_base
                                    && !non_cond.is_empty()
                                    && cur_first
                                        .items
                                        .iter()
                                        .any(|item| l.changed_base_vias.contains(item))
                                {
                                    let rels_base = rebuild_for_l(
                                        &cur_first.items,
                                        cur,
                                        &non_cond,
                                        &mut local_widened,
                                    )?;
                                    let base_pair = canonical_pair(&rels_base[0].0);
                                    if base_ordered_pairs.contains(&base_pair) {
                                        sync_base_order(
                                            &mut found.constraints,
                                            &mut ordering,
                                            l,
                                            &base_pair,
                                            &rels_base,
                                        )?;
                                    }
                                }
                                let mut g_lits = vec![l.guard.clone()];
                                for m in &cond_ms {
                                    if is_pair_base
                                        && let Some(cj) = cond_joined.get(&(p.clone(), m.clone()))
                                        && !cj.join_alts.contains(&n)
                                    {
                                        for (&o, lit) in cj.orbit_not_joined.iter() {
                                            if o != l.orbit {
                                                g_lits.push(lit.clone());
                                            }
                                        }
                                    }
                                    if let Some(extra) =
                                        priv_cond_joined.get(&(n, p.clone(), m.clone()))
                                    {
                                        g_lits.extend(extra.iter().cloned());
                                    }
                                }
                                let g_full = guards.and_lits(
                                    &mut found.constraints,
                                    &mut ordering.boths,
                                    &g_lits,
                                    "local order site-disjoint state",
                                    std::slice::from_ref(&l.choice[0].0),
                                )?;
                                cond_extra.push((g_full, cur.clone()));
                                continue;
                            }
                        }
                        let rels = rels_owned.as_ref().unwrap_or(raw_rels);
                        let first_o = &rels[0].0;
                        let pair = canonical_pair(first_o);
                        if !base_ordered_pairs.contains(&pair) {
                            filtered.push(rels.clone());
                            continue;
                        }
                        // When `l` widened a base via that `D_uncond`'s
                        // `orders_opened` already ordered against another base
                        // shape, enforce `l`'s widened clearance differences
                        // whenever both `l` and that base order are taken.
                        if !first_o
                            .items
                            .iter()
                            .any(|item| l.changed_base_vias.contains(item))
                        {
                            continue;
                        }
                        sync_base_order(&mut found.constraints, &mut ordering, l, &pair, rels)?;
                    }
                    offered_held(
                        &mut found.constraints,
                        &mut probes[probe_of[&n]],
                        &mut inactive,
                        &l.guard,
                        &l.choice[0].0,
                        &private[n],
                        &filtered,
                        &mut ordering,
                    )?;
                    for (g_full, rels) in cond_extra {
                        offered_held(
                            &mut found.constraints,
                            &mut probes[probe_of[&n]],
                            &mut inactive,
                            &g_full,
                            &l.choice[0].0,
                            &private[n],
                            &[rels],
                            &mut ordering,
                        )?;
                    }
                }
            }
            let holders = Holders::of(&read.objects, &read.places);
            let base_before_cuts: Vec<(Footprint, Shape)> = read
                .base_shapes
                .iter()
                .filter(|s| read.tech.is_cut(&s.layer))
                .map(|s| (found.moving(&held_rows, holders.holder(s), s), s.clone()))
                .collect();
            let mut all_choices_for_clusters: Vec<CutChoice> = given
                .every
                .iter()
                .filter(|c| !always_dropped_choices.contains(&c.name))
                .cloned()
                .collect();
            for &n in &live {
                all_choices_for_clusters.extend(
                    locals[n]
                        .choices
                        .iter()
                        .filter(|c| !always_dropped_priv_choices.contains(&c.name))
                        .map(CutChoice::every_way),
                );
            }
            let cross_cl = cross_clusters(
                tech,
                &mut found.constraints,
                &mut uncond_clusters,
                &held_rows.rows_at,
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
            let mut live_order_boxes: Vec<Vec<Boxed>> = Vec::with_capacity(live.len());
            for (x, &n) in live.iter().enumerate() {
                live_boxes.push(precompute_boxes(&mut probes[probe_of[&n]], &owned[x].1)?);
                live_order_boxes.push(precompute_boxes(
                    &mut probes[probe_of[&n]],
                    &locals[n].order_shapes,
                )?);
            }
            for (x, &n) in live.iter().enumerate() {
                for (y, &m) in live.iter().enumerate().skip(x + 1) {
                    if locals[n].orbit == locals[m].orbit {
                        continue;
                    }
                    let has_pair_joins = !always_joined.is_empty()
                        || !locals[n].base_joined_layers.is_empty()
                        || !locals[m].base_joined_layers.is_empty()
                        || (!locals[n].own_segments.is_empty()
                            && !locals[m].own_segments.is_empty());
                    if has_pair_joins {
                        let mut owned_n = owned[x].1.clone();
                        let mut owned_m = owned[y].1.clone();
                        let mut order_n = locals[n].order_shapes.clone();
                        let mut order_m = locals[m].order_shapes.clone();
                        let mut tok_idx = 0usize;
                        for map in [
                            &always_joined,
                            &locals[n].base_joined_layers,
                            &locals[m].base_joined_layers,
                        ] {
                            for (p, layers) in map.iter() {
                                for layer in layers {
                                    let tok = format!("$cross_joined.{tok_idx}");
                                    tok_idx += 1;
                                    for list in
                                        [&mut owned_n, &mut owned_m, &mut order_n, &mut order_m]
                                    {
                                        for (f, _) in list.iter_mut() {
                                            if f.layer == *layer
                                                && (f.owner == p.0 || f.owner == p.1)
                                            {
                                                f.joins.insert(tok.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if !locals[n].own_segments.is_empty() && !locals[m].own_segments.is_empty()
                        {
                            let mut seg_layers: HashSet<&str> = HashSet::new();
                            for s in locals[n]
                                .own_segments
                                .iter()
                                .chain(locals[m].own_segments.iter())
                            {
                                seg_layers.insert(s.layer.as_str());
                            }
                            let mut pair_segs: Vec<_> = read
                                .graph
                                .segments
                                .iter()
                                .filter(|s| seg_layers.contains(s.layer.as_str()))
                                .cloned()
                                .collect();
                            for &(o, s) in &always_site_segs {
                                if o != locals[n].orbit
                                    && o != locals[m].orbit
                                    && seg_layers.contains(s.layer.as_str())
                                {
                                    pair_segs.push(s.clone());
                                }
                            }
                            pair_segs.extend(locals[n].own_segments.iter().cloned());
                            pair_segs.extend(locals[m].own_segments.iter().cloned());
                            let mut pair_alias = always_site_alias.clone();
                            for (k, v) in
                                locals[n].own_alias.iter().chain(locals[m].own_alias.iter())
                            {
                                pair_alias.insert(k.clone(), v.clone());
                            }
                            if let Ok(merged_runs) =
                                graph_rows::straight_runs(&pair_segs, &pair_alias)
                            {
                                for run in merged_runs {
                                    if run.len() < 2 {
                                        continue;
                                    }
                                    let layer = &run[0].layer;
                                    let mut members: HashSet<&str> = HashSet::new();
                                    for s in &run {
                                        members.insert(s.name.as_str());
                                        members.insert(s.start.as_str());
                                        members.insert(s.end.as_str());
                                    }
                                    let tok = format!("$cross_run.{tok_idx}");
                                    tok_idx += 1;
                                    for list in
                                        [&mut owned_n, &mut owned_m, &mut order_n, &mut order_m]
                                    {
                                        for (f, _) in list.iter_mut() {
                                            if f.layer == *layer
                                                && members.contains(f.owner.as_str())
                                            {
                                                f.joins.insert(tok.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        let first = Side {
                            guard: &locals[n].guard,
                            site: &locals[n].choice[0].0,
                            shapes: owned_n.iter().map(|(f, r)| (f, *r)).collect(),
                            boxes: &live_boxes[x],
                            order_shapes: order_n.iter().map(|(f, r)| (f, *r)).collect(),
                            order_boxes: &live_order_boxes[x],
                            run_ends: &locals[n].run_ends,
                            clusters: &locals[n].clusters,
                            widths: locals[n].widths.as_ref().expect("live widths"),
                        };
                        let second = Side {
                            guard: &locals[m].guard,
                            site: &locals[m].choice[0].0,
                            shapes: owned_m.iter().map(|(f, r)| (f, *r)).collect(),
                            boxes: &live_boxes[y],
                            order_shapes: order_m.iter().map(|(f, r)| (f, *r)).collect(),
                            order_boxes: &live_order_boxes[y],
                            run_ends: &locals[m].run_ends,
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
                        continue;
                    }
                    let shapes_n: Vec<(&Footprint, bool)> =
                        owned[x].1.iter().map(|(f, r)| (f, *r)).collect();
                    let shapes_m: Vec<(&Footprint, bool)> =
                        owned[y].1.iter().map(|(f, r)| (f, *r)).collect();
                    let order_shapes_n: Vec<(&Footprint, bool)> = locals[n]
                        .order_shapes
                        .iter()
                        .map(|(f, r)| (f, *r))
                        .collect();
                    let order_shapes_m: Vec<(&Footprint, bool)> = locals[m]
                        .order_shapes
                        .iter()
                        .map(|(f, r)| (f, *r))
                        .collect();
                    let first = Side {
                        guard: &locals[n].guard,
                        site: &locals[n].choice[0].0,
                        shapes: shapes_n,
                        boxes: &live_boxes[x],
                        order_shapes: order_shapes_n,
                        order_boxes: &live_order_boxes[x],
                        run_ends: &locals[n].run_ends,
                        clusters: &locals[n].clusters,
                        widths: locals[n].widths.as_ref().expect("live widths"),
                    };
                    let second = Side {
                        guard: &locals[m].guard,
                        site: &locals[m].choice[0].0,
                        shapes: shapes_m,
                        boxes: &live_boxes[y],
                        order_shapes: order_shapes_m,
                        order_boxes: &live_order_boxes[y],
                        run_ends: &locals[m].run_ends,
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
                solver.clone(),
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
        // A room's build states no row-gap pins or floors of the statements',
        // which its solve holds as the plain room's does (`least_gaps::least_room`),
        // but keeps the frames' stated least gaps, the rules between frames side by
        // side, and the rows' latch-up steps (`row_places::room_rules`).
        if room {
            row_places::room_rules(&mut found.constraints, tech, placed, big)?;
        } else {
            row_places::later(
                &mut found.constraints,
                tech,
                placed,
                &held_rows.row_names,
                big,
                false,
            )?;
        }
        let (_, read_bounds) = crate::bounds_by_option(&mut found)?;
        if crate::stating_sides(read) {
            let held = crate::held_sides(read, &mut found, &base, &orders.clustered, &[])?;
            for pair in &mut near {
                let (place, _) = crate::side_key(read, &found, &base, pair)?;
                pair.stated = held.contains(&crate::key_of(pair, place));
            }
        }
        let mut base_via_choice: HashMap<&str, &str> = HashMap::new();
        for bc in given.every {
            for (v, _) in &bc.members {
                base_via_choice.insert(v.as_str(), bc.name.as_str());
            }
        }
        near.retain(|pair| {
            base_via_choice
                .get(pair.via.as_str())
                .is_none_or(|c| !always_dropped_choices.contains(*c))
        });
        let mut near_guards: Vec<Option<String>> = near
            .iter()
            .map(|pair| {
                base_via_choice
                    .get(pair.via.as_str())
                    .and_then(|c| base_keep_guard.get(*c).cloned())
            })
            .collect();
        if !cond_joined.is_empty() && !given.every.is_empty() {
            for (idx, tok) in &cond_fp_tokens {
                found.footprints[*idx].joins.remove(tok);
            }
            for (owner, r_idx, tok) in &cond_room_tokens {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    rooms[*r_idx].joins.remove(tok);
                }
            }
            let found_cond_near =
                crate::near_pairs(read, &mut found, &base, given.every, &orders.clustered)?;
            let spaces = sides::Spaces {
                tech,
                spaced: &read.spaced,
                clustered: &orders.clustered,
                widths: &found.order_spaces.widths,
            };
            let mut cond_near = sides::without_dominated(
                found_cond_near,
                &found.footprints,
                &orders.opened.choice_bounds,
                &found.constraints.pinned,
                &spaces,
                &found.pad_sets.kind_pads,
            )?;
            if crate::stating_sides(read) {
                let held = crate::held_sides(read, &mut found, &base, &orders.clustered, &[])?;
                for pair in &mut cond_near {
                    let (place, _) = crate::side_key(read, &found, &base, pair)?;
                    pair.stated = held.contains(&crate::key_of(pair, place));
                }
            }
            for (idx, tok) in &cond_fp_tokens {
                found.footprints[*idx].joins.insert(tok.clone());
            }
            for (owner, r_idx, tok) in &cond_room_tokens {
                if let Some(rooms) = found.pad_sets.end_rooms.get_mut(owner.as_str()) {
                    rooms[*r_idx].joins.insert(tok.clone());
                }
            }
            for pair in cond_near {
                if base_via_choice
                    .get(pair.via.as_str())
                    .is_some_and(|c| always_dropped_choices.contains(*c))
                {
                    continue;
                }
                let Some(other) = pair.other.as_ref() else {
                    continue;
                };
                let key = (
                    graph_rows::pair(&pair.via, other.object()),
                    pair.layer.clone(),
                );
                let Some(cj) = cond_joined.get(&key) else {
                    continue;
                };
                let mut g = cj.g_disjoint.clone();
                if let Some(g_keep) = base_via_choice
                    .get(pair.via.as_str())
                    .and_then(|c| base_keep_guard.get(*c))
                {
                    g = both(
                        &mut found.constraints,
                        &mut ordering.boths,
                        &g,
                        g_keep,
                        std::slice::from_ref(&cj.site),
                    )?;
                }
                near.push(pair);
                near_guards.push(Some(g));
            }
        }
        let base_near = near.len();
        let mut choices: Vec<CutChoice> = given
            .every
            .iter()
            .filter(|c| !always_dropped_choices.contains(&c.name))
            .map(|c| {
                let Some(lost) = always_narrowed_choices.get(c.name.as_str()) else {
                    return c.clone();
                };
                let members: Vec<(String, BTreeSet<String>)> = c
                    .members
                    .iter()
                    .filter_map(|(v, cs)| {
                        let kept: BTreeSet<String> = cs
                            .iter()
                            .filter(|cut| !lost.contains(&(v.clone(), (*cut).clone())))
                            .cloned()
                            .collect();
                        (!kept.is_empty()).then(|| (v.clone(), kept))
                    })
                    .collect();
                if members.is_empty() {
                    return c.clone();
                }
                let cuts: BTreeSet<String> = members
                    .iter()
                    .flat_map(|(_, cs)| cs.iter().cloned())
                    .collect();
                let options: Vec<Vec<(String, results::Way)>> = c
                    .options
                    .iter()
                    .map(|opt| {
                        let w = results::way(opt);
                        cuts.iter().map(|cut| (cut.clone(), w)).collect()
                    })
                    .collect();
                CutChoice {
                    members,
                    options,
                    ..c.clone()
                }
            })
            .collect();
        let mut guard_of: Ordered<String, String> = Ordered::new();
        for (bc_name, g_keep) in base_keep_guard.iter() {
            guard_of.insert(bc_name.clone(), g_keep.clone());
        }
        let mut option_rows: OptionRows = found.option_rows.clone();
        option_rows.joint.retain(|(pick, _)| {
            !pick
                .iter()
                .any(|(name, _)| always_dropped_choices.contains(name))
        });
        option_rows.barred.retain(|(pick, _)| {
            !pick
                .iter()
                .any(|(name, _)| always_dropped_choices.contains(name))
        });
        // Enforce any `Way::One` overrides on always-dropped base choices
        // directly under their site guard before removing those choices from
        // `guarded_joint`.
        for (g, pick, diffs) in &guarded_joint {
            if let [(bc_name, k)] = pick.as_slice()
                && always_dropped_choices.contains(bc_name)
                && base_one_index.get(bc_name.as_str()) == Some(k)
            {
                for d in diffs {
                    add_guarded_wide_row(&mut found.constraints, g, false, d)?;
                }
            }
        }
        guarded_joint.retain(|(_, pick, _)| {
            !pick
                .iter()
                .any(|(name, _)| always_dropped_choices.contains(name))
        });
        let mut guarded_barred: Vec<(String, Pick, String)> = partial_guarded_barred
            .into_iter()
            .filter(|(_, pick, _)| {
                !pick
                    .iter()
                    .any(|(name, _)| always_dropped_choices.contains(name))
            })
            .collect();
        let mut coupled: Vec<CoupledGroup> = Vec::new();
        let mut single_all: BTreeSet<String> = single_vias(&given.base.stated)
            .into_iter()
            .map(|(v, _)| v)
            .collect();
        let mut edges = found.pad_sets.edge_vars.clone();
        let mut ordered = read.graph.clone();
        let mut local_near_indices: HashMap<(usize, usize), usize> = HashMap::new();
        for &n in &live {
            let l = &locals[n];
            let mut priv_via_choice: HashMap<&str, &str> = HashMap::new();
            for c in &l.choices {
                for (v, _) in &c.members {
                    priv_via_choice.insert(v.as_str(), c.name.as_str());
                }
                if always_dropped_priv_choices.contains(&c.name) {
                    continue;
                }
                let g_c = priv_keep_guard
                    .get(c.name.as_str())
                    .cloned()
                    .unwrap_or_else(|| l.guard.clone());
                guard_of.insert(c.name.clone(), g_c);
                choices.push(c.every_way());
            }
            for cg in &l.coupled {
                if cg
                    .priv_choice
                    .as_ref()
                    .is_some_and(|p| always_dropped_priv_choices.contains(p))
                {
                    continue;
                }
                if !cg
                    .base_choices
                    .iter()
                    .any(|b| always_dropped_choices.contains(b))
                {
                    coupled.push(cg.clone());
                } else {
                    let kept_bases: Vec<String> = cg
                        .base_choices
                        .iter()
                        .filter(|b| !always_dropped_choices.contains(*b))
                        .cloned()
                        .collect();
                    if !kept_bases.is_empty() {
                        let dropped_vias: BTreeSet<&str> = given
                            .every
                            .iter()
                            .filter(|bc| always_dropped_choices.contains(&bc.name))
                            .flat_map(|bc| bc.members.iter().map(|(v, _)| v.as_str()))
                            .collect();
                        let members: Vec<(String, BTreeSet<String>)> = cg
                            .combined
                            .members
                            .iter()
                            .filter(|(v, _)| !dropped_vias.contains(v.as_str()))
                            .cloned()
                            .collect();
                        if !members.is_empty() {
                            let mut combined = cg.combined.clone();
                            combined.members = members;
                            coupled.push(CoupledGroup {
                                base_choices: kept_bases,
                                combined,
                                ..cg.clone()
                            });
                        }
                    }
                }
            }
            single_all.extend(l.stated.iter().cloned());
            for (name, options) in l.option_rows.by.iter() {
                if !always_dropped_priv_choices.contains(name) {
                    option_rows.by.insert(name.clone(), options.clone());
                }
            }
            for (name, dropped) in l.option_rows.dropped.iter() {
                if !always_dropped_priv_choices.contains(name) {
                    option_rows.dropped.insert(name.clone(), dropped.clone());
                }
            }
            option_rows.joint.extend(
                l.option_rows
                    .joint
                    .iter()
                    .filter(|(pick, _)| {
                        !pick
                            .iter()
                            .any(|(name, _)| always_dropped_priv_choices.contains(name))
                    })
                    .cloned(),
            );
            option_rows.barred.extend(
                l.option_rows
                    .barred
                    .iter()
                    .filter(|(pick, _)| {
                        !pick
                            .iter()
                            .any(|(name, _)| always_dropped_priv_choices.contains(name))
                    })
                    .cloned(),
            );
            guarded_barred.extend(
                l.guarded_barred
                    .iter()
                    .filter(|(_, pick, _)| {
                        !pick.iter().any(|(name, _)| {
                            always_dropped_choices.contains(name)
                                || always_dropped_priv_choices.contains(name)
                        }) && !matches!(
                            pick.as_slice(),
                            [(name, _)] if reconciled_partial_choices.contains(name)
                        )
                    })
                    .cloned(),
            );
            for (via, vars) in l.edge_vars.iter() {
                edges.insert(via.clone(), vars.clone());
            }
            for (j, local_near) in l.near.iter().enumerate() {
                let base_choice = base_via_choice.get(local_near.pair.via.as_str()).copied();
                if base_choice.is_some_and(|c| always_dropped_choices.contains(c)) {
                    continue;
                }
                let priv_choice = priv_via_choice.get(local_near.pair.via.as_str()).copied();
                if priv_choice.is_some_and(|c| always_dropped_priv_choices.contains(c)) {
                    continue;
                }
                let mut g_lits = vec![l.guard.clone()];
                if let Some(g_keep) = base_choice.and_then(|c| base_keep_guard.get(c)) {
                    g_lits.push(g_keep.clone());
                }
                if let Some(g_keep) = priv_choice.and_then(|c| priv_keep_guard.get(c)) {
                    g_lits.push(g_keep.clone());
                }
                if let Some(other) = local_near.pair.other.as_ref() {
                    let p = graph_rows::pair(&local_near.pair.via, other.object());
                    if always_joined
                        .get(&p)
                        .is_some_and(|ls| ls.contains(&local_near.pair.layer))
                        || priv_always_joined.get(&n).is_some_and(|s| {
                            s.contains(&(p.clone(), local_near.pair.layer.clone()))
                        })
                    {
                        continue;
                    }
                    if let Some(cj) = cond_joined.get(&(p.clone(), local_near.pair.layer.clone()))
                        && !cj.join_alts.contains(&n)
                    {
                        for (&o, lit) in cj.orbit_not_joined.iter() {
                            if o != l.orbit {
                                g_lits.push(lit.clone());
                            }
                        }
                    }
                    if let Some(extra) =
                        priv_cond_joined.get(&(n, p, local_near.pair.layer.clone()))
                    {
                        g_lits.extend(extra.iter().cloned());
                    }
                }
                let g_near = guards.and_lits(
                    &mut found.constraints,
                    &mut ordering.boths,
                    &g_lits,
                    "local near pair guard",
                    std::slice::from_ref(&l.choice[0].0),
                )?;
                local_near_indices.insert((n, j), near.len());
                near.push(local_near.pair.clone());
                near_guards.push(Some(g_near));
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
        let mut orbit_live: HashMap<usize, usize> = HashMap::new();
        for &n in &live {
            *orbit_live.entry(locals[n].orbit).or_insert(0) += 1;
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
                orbit_live: Some(&orbit_live),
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
        if room {
            // Every site's choice and every admitted way of every via's cuts
            // open, as `choose_cuts_guarded` leaves them.
            return Ok(Made::Built(Box::new(found.constraints)));
        }
        let solved = match solve(
            &mut found.constraints,
            &choices,
            &decision,
            &discovery,
            &orders,
            &held_rows,
            &kept.kept.crossed,
        ) {
            Ok(solved) => solved,
            Err(error) => {
                let tried: Vec<Tried<'_>> = locals
                    .iter()
                    .map(|l| Tried {
                        orbit: l.orbit,
                        alternative: &l.choice[0].1,
                        excluded: l.dead.as_ref().map(|d| d.why.as_str()),
                    })
                    .collect();
                return Err(diagnosed(
                    error,
                    &found.constraints,
                    given.sites,
                    &tried,
                    &solver,
                )?);
            }
        };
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
        // set of active choice names (surviving base + taken alternatives) for
        // filtering `decided.chosen`.
        let mut active_dropped_choices: BTreeSet<String> = always_dropped_choices.clone();
        active_dropped_choices.extend(always_dropped_priv_choices.iter().cloned());
        let mut active_dropped_targets: Ordered<String, BTreeSet<String>> = Ordered::new();
        for &n in &active {
            let l = &locals[n];
            active_dropped_choices.extend(l.dropped_base_choices.iter().cloned());
            for (v, cuts) in l.dropped_base_cuts.iter() {
                active_dropped_targets
                    .setdefault(v.clone(), BTreeSet::new)
                    .extend(cuts.iter().cloned());
            }
        }
        for (combo, dropped) in &joint_dropped_choices {
            if combo.iter().all(|n| active_set.contains(n)) {
                active_dropped_choices.extend(dropped.iter().cloned());
            }
        }
        for (combo, cuts) in &joint_dropped_cuts {
            if combo.iter().all(|n| active_set.contains(n)) {
                for (v, cs) in cuts.iter() {
                    active_dropped_targets
                        .setdefault(v.clone(), BTreeSet::new)
                        .extend(cs.iter().cloned());
                }
            }
        }
        let active_dropped_choice_vias: BTreeSet<String> = given
            .every
            .iter()
            .filter(|bc| active_dropped_choices.contains(&bc.name))
            .flat_map(|bc| bc.members.iter().map(|(v, _)| v.clone()))
            .collect();
        let active_cut_dropped_vias: BTreeSet<String> = active
            .iter()
            .flat_map(|&n| locals[n].dropped_base_cuts.iter().map(|(v, _)| v.clone()))
            .collect();
        let mut kept_choices: Vec<CutChoice> = Vec::new();
        let mut active_coupled: Vec<CoupledGroup> = Vec::new();
        let mut targets = Ordered::new();
        let mut stated = BTreeSet::new();
        let mut names: HashSet<String> = given
            .every
            .iter()
            .filter(|c| !active_dropped_choices.contains(&c.name))
            .map(|c| c.name.clone())
            .collect();
        for &n in &active {
            let l = &locals[n];
            for c in &l.choices {
                if !active_dropped_choices.contains(&c.name) {
                    kept_choices.push(c.clone());
                    names.insert(c.name.clone());
                }
            }
            for cg in &l.coupled {
                if cg
                    .priv_choice
                    .as_ref()
                    .is_some_and(|p| active_dropped_choices.contains(p))
                {
                    continue;
                }
                if !cg
                    .base_choices
                    .iter()
                    .any(|b| active_dropped_choices.contains(b))
                {
                    active_coupled.push(cg.clone());
                } else {
                    let kept_bases: Vec<String> = cg
                        .base_choices
                        .iter()
                        .filter(|b| !active_dropped_choices.contains(*b))
                        .cloned()
                        .collect();
                    if !kept_bases.is_empty() {
                        let members: Vec<(String, BTreeSet<String>)> = cg
                            .combined
                            .members
                            .iter()
                            .filter(|(v, _)| !active_dropped_choice_vias.contains(v))
                            .cloned()
                            .collect();
                        if !members.is_empty() {
                            let mut combined = cg.combined.clone();
                            combined.members = members;
                            active_coupled.push(CoupledGroup {
                                base_choices: kept_bases,
                                combined,
                                ..cg.clone()
                            });
                        }
                    }
                }
            }
            for (v, cuts) in l.targets.iter() {
                let kept_cuts: BTreeSet<String> = match active_dropped_targets.get(v.as_str()) {
                    Some(lost) => cuts.difference(lost).cloned().collect(),
                    None => cuts.clone(),
                };
                if !kept_cuts.is_empty() {
                    targets.insert(v.clone(), kept_cuts);
                }
            }
            stated.extend(l.stated.iter().cloned());
        }
        let mut chosen_for_pads = decided.chosen.clone();
        for c_name in &active_dropped_choices {
            if !chosen_for_pads.contains_key(c_name.as_str())
                && let Some(&k_one) = base_one_index
                    .get(c_name.as_str())
                    .or_else(|| priv_one_index.get(c_name.as_str()))
            {
                chosen_for_pads.insert(c_name.clone(), k_one);
            }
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
        let mut bounds = crate::decided_bounds(&read_bounds, &chosen_for_pads, &found.pad_sets);
        if !active_cut_dropped_vias.is_empty() {
            bounds
                .rooms
                .retain(|(via, _)| !active_cut_dropped_vias.contains(via));
        }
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
                let own =
                    crate::decided_bounds(&crate::ReadBounds::default(), &chosen_for_pads, pads);
                for (via, shape) in own.rooms {
                    if l.private.contains(&via)
                        || (active_cut_dropped_vias.contains(&via)
                            && l.dropped_base_cuts.contains_key(via.as_str())
                            && !bounds
                                .rooms
                                .iter()
                                .any(|(v, s)| v == &via && s.layer == shape.layer))
                    {
                        bounds.rooms.push((via, shape));
                    }
                }
            }
        }
        for ((via, layer), touching) in overridden_vias.iter() {
            let hit: Vec<usize> = touching
                .iter()
                .copied()
                .filter(|n| active_set.contains(n))
                .collect();
            let src_pads = match hit.as_slice() {
                [] => continue,
                [n] => locals[*n].pads.as_ref(),
                _ => combo_cache
                    .get(&hit)
                    .and_then(|o| o.as_ref().map(|c| &c.pads)),
            };
            let Some(pads) = src_pads else {
                continue;
            };
            let own = crate::decided_bounds(&crate::ReadBounds::default(), &chosen_for_pads, pads);
            if let Some((_, shape)) = own
                .rooms
                .into_iter()
                .find(|(v, s)| v == via && &s.layer == layer)
            {
                if let Some((_, existing)) = bounds
                    .rooms
                    .iter_mut()
                    .find(|(v, s)| v == via && &s.layer == layer)
                {
                    *existing = shape;
                } else {
                    bounds.rooms.push((via.clone(), shape));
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
            .filter(|(i, _)| {
                *i < base_near && near_guards[*i].as_deref().is_none_or(|g| set(&point, g))
            })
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
                let Some(&i) = local_near_indices.get(&(n, j)) else {
                    continue;
                };
                if !near_guards[i].as_deref().is_none_or(|g| set(&point, g)) {
                    continue;
                }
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
        // The orders: the graph's taken, and the alternatives' taken, dropping
        // any narrower-layer order strictly subsumed by a wider-layer order on
        // the same direction and items (e.g. a base `["via3", "m3"]` order
        // subsumed by a site-disjoint `["via3", "m3", "m4"]` order).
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
        let orders_snapshot = orders_taken.clone();
        orders_taken.retain(|a| {
            a.layers.is_empty()
                || !orders_snapshot.iter().any(|b| {
                    b.direction == a.direction
                        && b.items == a.items
                        && b.layers.len() > a.layers.len()
                        && a.layers.iter().all(|l| b.layers.contains(l))
                })
        });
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
        Ok(Made::Projected(Box::new(Projected {
            site_choices,
            decided: Box::new(decided),
            choices: kept_choices,
            coupled: active_coupled,
            dropped_choices: active_dropped_choices,
            dropped_targets: active_dropped_targets,
            targets,
            stated,
        })))
    })();
    match attempt {
        Ok(made) => Ok(made),
        Err(Error::Constraint {
            error,
            orders,
            unheld,
            ..
        }) => Err(Error::Constraint {
            error,
            orders: if orders.is_empty() {
                stated_orders
            } else {
                orders
            },
            crossings: Some(crossed),
            unheld,
        }),
        Err(error) => Err(error),
    }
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
    if coupled.is_empty() {
        return;
    }
    let mut via_order_owned: HashMap<String, usize> = HashMap::new();
    for c in choices.iter() {
        for (v, _) in &c.members {
            let next = via_order_owned.len();
            via_order_owned.entry(v.clone()).or_insert(next);
        }
    }
    let via_order: HashMap<&str, usize> = via_order_owned
        .iter()
        .map(|(k, &v)| (k.as_str(), v))
        .collect();
    let mut seen = vec![false; coupled.len()];
    for start in 0..coupled.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut indices = Vec::new();
        while let Some(u) = stack.pop() {
            indices.push(u);
            for v in 0..coupled.len() {
                if seen[v] {
                    continue;
                }
                if coupled[u]
                    .base_choices
                    .iter()
                    .any(|b| coupled[v].base_choices.contains(b))
                {
                    seen[v] = true;
                    stack.push(v);
                }
            }
        }
        indices.sort_unstable();
        let component: Vec<&CoupledGroup> = indices.iter().map(|&i| &coupled[i]).collect();
        let merged = merge_coupled_component(&component, &via_order);
        let target_vias: BTreeSet<&str> = merged.members.iter().map(|(v, _)| v.as_str()).collect();
        let mut target_names: BTreeSet<&str> = BTreeSet::new();
        for cg in &component {
            target_names.extend(cg.base_choices.iter().map(String::as_str));
            if let Some(p) = &cg.priv_choice {
                target_names.insert(p.as_str());
            }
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

/// Rewrite segment names in `decided.sides` and `decided.crossings` to their
/// canonical straight-run head segment in the complete materialized graph
/// (`canonicalize_merged_runs`). Two collinear segments from distinct sites
/// can be separate runs during single-orbit assembly and merge into one
/// straight run once materialized together.
pub fn canonicalize_merged_runs(
    plain: &Request,
    plain_graph: &Graph,
    tech: &Tech,
    decided: &mut Decided,
) {
    let Ok(plain_read) = reading::read(
        plain,
        plain_graph,
        &plain.pins,
        plain.objects.as_ref(),
        tech,
    ) else {
        return;
    };
    let mut run_head: HashMap<&str, &str> = HashMap::new();
    for run in &plain_read.runs {
        if let Some(first) = run.first() {
            for seg in run {
                run_head.insert(seg.name.as_str(), first.name.as_str());
            }
        }
    }
    let mut dedup_sides: Vec<SideDecided> = Vec::with_capacity(decided.sides.len());
    for mut s in std::mem::take(&mut decided.sides) {
        if let Some(&head) = run_head.get(s.side.other.as_str()) {
            s.side.other = head.to_string();
        }
        if !dedup_sides.iter().any(|e| {
            e.side.via == s.side.via
                && e.side.layer == s.side.layer
                && e.side.other == s.side.other
                && e.side.shape == s.side.shape
                && e.side.relation == s.side.relation
        }) {
            dedup_sides.push(s);
        }
    }
    decided.sides = dedup_sides;
    decided.crossings = std::mem::take(&mut decided.crossings)
        .into_iter()
        .map(|mut c| {
            if let Some(&head) = run_head.get(c.owner.as_str()) {
                c.owner = head.to_string();
            }
            c
        })
        .collect();
}

/// Assemble the combined partial graph of a co-active multi-orbit override set
/// (`combo_base_option_rows`) to obtain exact base-via `$room.*`/`$pad.*`
/// option rows and pad rooms when 2+ orbits simultaneously modify the same
/// base via, and the layout's orders of base items as its shapes stand them
/// (`site_locals::base_orders`). Returns `Ok(None)` if the combination is
/// structurally or geometrically incompatible, while propagating fatal
/// errors (`WorkLimit`, `OutOfBudget`, `Fault`, `Rules`).
fn combo_base_option_rows<S: Solver + Clone>(
    given: &Given<'_>,
    locals: &[Local<S>],
    active_touching: &[usize],
    solver: S,
) -> Result<Option<Combination>, Error> {
    let sites = given.sites;
    let choice: Vec<(String, String)> = active_touching
        .iter()
        .flat_map(|&n| locals[n].choice.iter().cloned())
        .collect();
    let release = crate::release_context(given.tech, given.pins);
    let (mut graph, stated) =
        match sites::materialized(sites, &given.request.stated, &choice, false, Some(&release)) {
            Ok(found) => found,
            Err(_) => return Ok(None),
        };
    if !graph.sites.is_empty() {
        let pending: HashSet<&str> = graph
            .sites
            .iter()
            .flat_map(|s| s.images.iter().map(|i| i.correspondence.as_str()))
            .chain(
                sites
                    .graph
                    .correspondences
                    .iter()
                    .filter(|c| {
                        c.pairs.iter().any(|p| {
                            sites.slot_site(&p.first).is_some()
                                || sites.slot_site(&p.second).is_some()
                        })
                    })
                    .map(|c| c.name.as_str()),
            )
            .collect();
        graph
            .correspondences
            .retain(|c| !c.pairs.is_empty() || !pending.contains(c.name.as_str()));
    }
    // As `site_locals::local`'s model: only the stated orders that name one
    // of the combination's own items, and those of base items kept apart.
    let private = crate::site_locals::private_items(sites, &choice);
    let objects = given.base.objects.clone().unwrap_or_default();
    let (local_stated, of_base) = base_stated(stated, &private, &graph, &objects);
    let request = Request {
        graph,
        stated: local_stated,
        ..given.base.clone()
    };
    let (graph, _) = open_orders::stated_orders(&request, &request.graph, &objects);
    let non_fatal = |e: Error| -> Result<Option<Combination>, Error> {
        match e {
            Error::Layout(_)
            | Error::Geometry(_)
            | Error::Cell(_)
            | Error::Constraint {
                error: metric::Error::Constraint { .. },
                ..
            }
            | Error::Metric(metric::Error::Constraint { .. } | metric::Error::Refused(_)) => {
                Ok(None)
            }
            other => Err(other),
        }
    };
    let mut read = match reading::read(&request, &graph, given.pins, given.objects, given.tech) {
        Ok(r) => r,
        Err(e) => return non_fatal(Error::from(e)),
    };
    let mut held_rows =
        match reading::rows_held(&request, &read.graph, given.pins, &read.objects, true) {
            Ok(h) => h,
            Err(e) => return non_fatal(Error::from(e)),
        };
    crate::site_locals::room_freed(&mut held_rows, given.room);
    let every = match narrowed_base_choices(given, &request, &read.graph, &read) {
        Ok(every) => every,
        Err(e) => return non_fatal(e),
    };
    let asm = match assembled(
        &mut read, &held_rows, given.pins, &every, None, false, false, true, None, solver,
    ) {
        Ok(a) => a,
        Err(e) => return non_fatal(Error::from(e)),
    };
    let held = match base_orders(&asm.constraints, &asm.order_spaces, &of_base) {
        Ok(found) => found,
        Err(e) => return non_fatal(e),
    };
    Ok(Some(Combination {
        option_rows: asm.option_rows,
        pads: asm.pad_sets,
        base_orders: held,
    }))
}

/// The model of several orbits' alternatives taken together
/// (`combo_base_option_rows`): its option rows, its pads, and the layout's
/// orders of base items as its shapes stand them.
struct Combination {
    option_rows: OptionRows,
    pads: Pads,
    base_orders: Vec<BaseOrder>,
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
