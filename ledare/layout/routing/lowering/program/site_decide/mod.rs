// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The decide pass of a graph of sites, in one solve
//! (proposals/done/lowering_construction_choices.md, §2; decisions/routing.md,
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

mod bound_lines;
mod choices;
mod combinations;
mod guards;
mod joins;
mod locals;
mod orders;
mod project;
mod reconcile;
mod whole;

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use exact::Ordered;
use graph_footprints::{Assembled, assembled, natural_single_cuts};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, SpatialOrder};
use metric::Solver;
use reading::{Read, RowsHeld};
use request::Request;
use sites::Sites;
use statements::single_vias;
use tech::Tech;

use crate::site_diagnosis::{Tried, diagnosed};
pub use crate::site_locals::Given;
use crate::site_locals::{Local, Uncond, local};
use crate::site_orders::Ordering;
use crate::{Discovery, Error, How};

pub use bound_lines::is_pending_site_correspondence;
pub use choices::merge_coupled_choices;
pub(crate) use guards::cartesian_product;
pub use joins::canonicalize_merged_runs;
pub use project::Projected;

/// Read-only inputs shared across all post-local phases of `site_decide`.
struct Context<'a, S: Solver + Clone> {
    given: &'a Given<'a>,
    read: &'a Read<'a>,
    held_rows: &'a RowsHeld<'a>,
    placed: Option<&'a lowered_rows::Rows>,
    uncond: &'a Uncond,
    locals: &'a [Local<S>],
    live: &'a [usize],
    private: &'a [BTreeSet<String>],
    shared_centres: &'a HashSet<String>,
    solver: S,
}

/// Shared mutable model state threaded across phases of `site_decide`.
struct State<'a, 'r, S: Solver + Clone> {
    found: Assembled<'a, 'r, S>,
    frozen: Constraints<S>,
    guards: guards::GuardCache,
    ordering: Ordering,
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

/// The decide pass of a graph of sites (`decided`; module docs).
pub fn decided<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Projected, Error> {
    match made(given, solver)? {
        Made::Projected(projected) => Ok(*projected),
        Made::Built(_) => unreachable!("a decide pass that isn't a room's build solves"),
    }
}

/// A room's build of a graph of sites: its constraints, and each orbit's
/// alternatives as they were built, by which a conflict of the room's solve
/// is explained (`site_diagnosis::explained`).
pub struct Built<S: Solver + Clone> {
    pub constraints: Constraints<S>,
    pub tried: Vec<Tried>,
}

/// The constraints of a room of a graph of sites (`built`;
/// decisions/routing.md, "A room of a graph of sites keeps its sites and
/// their cuts open, ...").
pub fn built<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Built<S>, Error> {
    match made(given, solver)? {
        Made::Built(built) => Ok(*built),
        Made::Projected(_) => unreachable!("a room's build solves nothing"),
    }
}

enum Made<S: Solver + Clone> {
    Projected(Box<Projected>),
    Built(Box<Built<S>>),
}

/// Each orbit's alternatives as `locals` built them, in their order.
fn tried<S: Solver + Clone>(locals: &[Local<S>]) -> Vec<Tried> {
    locals
        .iter()
        .map(|l| Tried {
            orbit: l.orbit,
            alternative: l.choice[0].1.clone(),
            excluded: l.dead.as_ref().map(|d| d.why.clone()),
        })
        .collect()
}

fn build_locals<S: Solver + Clone>(
    given: &Given<'_>,
    uncond: &Uncond,
    solver: &S,
) -> Result<Vec<Local<S>>, Error> {
    let mut locals: Vec<Local<S>> = Vec::new();
    for (o, orbit) in given.sites.orbits.iter().enumerate() {
        for k in 0..orbit.alternatives.len() {
            locals.push(local(given, uncond, o, k, solver.clone())?);
        }
    }
    locals::check_structural_orbit_refusals(given, &locals)?;
    Ok(locals)
}

/// `decided`, or with `Given.room`, `built`.
fn made<S: Solver + Clone>(given: &Given<'_>, solver: S) -> Result<Made<S>, Error> {
    let tech = given.tech;
    let room = given.room.is_some();

    // 1. Assemble D_uncond (the graph without sites) and each orbit's local model.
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
    let mut frozen = found.constraints.copy_of_differences();
    let mut locals = build_locals(given, &uncond, &solver)?;

    // 2. Install site binaries, per-alternative local rows, and extract probes.
    let deferred =
        bound_lines::collect_deferred_bound_lines(given.request, &given.base.graph, given.sites);
    let shared_centres = bound_lines::shared_centre_vars(&deferred, given.sites);
    let private = guards::privates(&uncond, &locals, &shared_centres);
    let reach = locals::compute_reach(given, read, placed, found.constraints.grid);
    locals::apply_site_binaries_and_locals(
        given,
        &mut found.constraints,
        &mut frozen,
        &uncond,
        &mut locals,
        &private,
        reach,
    )?;
    let live: Vec<usize> = (0..locals.len())
        .filter(|&n| locals[n].dead.is_none())
        .collect();
    let (probes, probe_of, owned) = locals::extract_probes(&mut locals, &live);

    let ctx = Context {
        given,
        read,
        held_rows: &held_rows,
        placed,
        uncond: &uncond,
        locals: &locals,
        live: &live,
        private: &private,
        shared_centres: &shared_centres,
        solver: solver.clone(),
    };
    let mut state = State {
        found,
        frozen,
        guards: guards::GuardCache::default(),
        ordering: Ordering::default(),
    };

    // 3. Reconcile multi-orbit cut combinations, base edge overrides, shared
    //    alternative-only variables, conductor joins, and width usage before
    //    keep-off and open-order discovery.
    let combos = combinations::check_multi_orbit_combinations(&ctx, &mut state)?;
    let mut reconciled = reconcile::reconcile_base_choices_and_edges(&ctx, &mut state, &combos)?;
    guards::anchor_shared_alt_vars(&ctx, &mut state)?;
    let joins = joins::collect_site_joins(&ctx, &mut state)?;
    reconcile::check_unused_widths(&ctx, &mut state.found.constraints)?;

    // 4. Guarded keep-off across base and all live alternatives.
    let mut keep_off = locals::apply_keep_off(&ctx, &mut state.found, probes, probe_of, owned)?;
    let crossed = keep_off.kept.kept.crossed.clone();
    let mut stated_orders: Vec<SpatialOrder> = Vec::new();

    // 5. Discover base/conditional/cross-orbit orders, assemble cut choices,
    //    solve (or return room constraints), and project the winner.
    let attempt = (|| -> Result<Made<S>, Error> {
        if let Some(conflict) = &keep_off.kept.kept.ruled_out {
            return Err(match metric::Error::of(conflict.clone()) {
                error @ metric::Error::Constraint { .. } => Error::Constraint {
                    error,
                    orders: Vec::new(),
                    crossings: None,
                    unheld: keep_off.kept.kept.unheld.clone(),
                },
                error => Error::from(error),
            });
        }
        let big = crate::solve_big(
            read,
            &given.request.placed.bound_lines,
            placed,
            given.sites.graph.correspondences.len(),
        );
        let in_solve = if room {
            row_places::InSolve {
                spans: Vec::new(),
                between: Vec::new(),
                ties: Vec::new(),
                own: Vec::new(),
            }
        } else {
            row_places::rows_in_solve(&mut state.found.constraints, placed, &held_rows.row_names)?
        };
        let discovery = Discovery {
            kept: keep_off.kept.kept.clone(),
            big,
            in_solve,
        };
        let tokens = joins::CondJoinTokens::inject(read, &mut state.found, &joins);
        let changed_vias: BTreeSet<String> = live
            .iter()
            .flat_map(|&n| locals[n].changed_base_vias.iter().cloned())
            .collect();
        let how = How {
            choices: given.every,
            free_gaps: true,
            alike: given.alike,
            completing: true,
            joined: Some(&tokens.joined_all),
            keep_open: (!changed_vias.is_empty()).then_some(&changed_vias),
            ..How::default()
        };
        let mut uncond_clusters = state.found.constraints.copy_of_differences();
        let orders = crate::orders_opened(read, &held_rows, &mut state.found, &discovery, &how)?;
        stated_orders = orders.opened.stated.clone();
        let mut cond_probe =
            (!joins.cond_joined.is_empty()).then(|| uncond_clusters.copy_of_differences());
        let cond_offered = orders::discover_cond_offered(
            &ctx,
            &mut state.found,
            &orders,
            &joins,
            &tokens,
            &mut cond_probe,
            big,
        )?;
        let cross_runs = joins::detect_cross_orbit_runs(&ctx, &mut state)?;
        let cross_cl = orders::apply_orders_and_cross_separations(
            &ctx,
            &mut state,
            &mut uncond_clusters,
            &mut cond_probe,
            &orders,
            cond_offered,
            &combos,
            &reconciled,
            &mut keep_off,
            &joins,
            &cross_runs,
        )?;
        let deferred_centres = bound_lines::emit_deferred_bound_lines(
            &mut state.found.constraints,
            &deferred,
            given.sites,
            read,
            &held_rows,
            &locals,
            &live,
            &mut state.ordering,
            tech.grid(),
        )?;
        let assembled_choices = choices::assemble_cut_choices(
            &ctx,
            &mut state,
            &orders,
            &combos,
            &mut reconciled,
            &keep_off,
            &joins,
            &tokens,
            &cross_runs,
            big,
            room,
        )?;
        if room {
            return Ok(Made::Built(Box::new(Built {
                constraints: state.found.constraints,
                tried: tried(&locals),
            })));
        }
        let (decided, point) = match project::solve(
            &mut state.found.constraints,
            &assembled_choices.choices,
            &assembled_choices.decision,
            &discovery,
            &orders,
            &held_rows,
            &keep_off.kept.kept.crossed,
        ) {
            Ok(solved) => solved,
            Err(error) => {
                return Err(diagnosed(
                    error,
                    &state.found.constraints,
                    given.sites,
                    &tried(&locals),
                    &solver,
                )?);
            }
        };
        let projected = project::project_solution(
            &ctx,
            &state,
            &orders,
            &combos,
            &reconciled,
            &keep_off,
            &cross_cl,
            &assembled_choices,
            &deferred_centres,
            decided,
            point,
        )?;
        Ok(Made::Projected(Box::new(projected)))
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

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
