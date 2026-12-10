// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An orbit's alternative's own model (`Local`;
//! proposals/lowering_construction_choices.md, §2, "Sound pre-solve pruning
//! and exact CP-SAT enforcement"): the graph that the alternative's choice
//! makes of the graph without sites (`sites::materialized`), read and
//! assembled once by the passes that assemble any graph (`reading`,
//! `graph_footprints::assembled`), so that its rows are the rows that
//! drawing it states; its arrays' selection (`array_rule::selected`), its
//! accesses' bounds (`bounds_by_option`), the pairs of its shapes that the
//! completion would order (`open_orders::offered_pairs`) and its pads'
//! sides (`near_pairs`), each proved by its own differences, which are the
//! graph's without sites (`D_uncond`) and the alternative's, frozen once
//! built. What it adds to `D_uncond` is its own (`Extracted`): each row that
//! names one of its private variables, and each of the others that
//! `D_uncond`'s differences don't prove or its rows don't hold as they stand
//! (no row is matched by its words or by a pattern of its variables); its
//! wire length's and extent's terms beyond `D_uncond`'s; its own shapes,
//! those of the graph's that it changes among them; its vias' choices of
//! their cuts, their option rows and pads. An alternative that the
//! statements leave no choice, whose graph the passes refuse or whose
//! differences can't hold is ruled out, with why.

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, Edge};
use exact::Ordered;
use graph_footprints::{Pads, assembled};
use graph_order::Holders;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node};
use metric::{Row, Solver};
use open_orders::{Offered, Opening, offered_pairs};
use placing::{Expr, Footprint, PieceWidths};
use reading::Read;
use request::Request;
use results::{Clusters, CutChoice, LandingBound};
use shapes::Shape;
use sides::NearPair;
use sites::Sites;
use statements::{single_nets, single_vias};
use tech::Tech;
use via_rows::{OptionRows, Pick};

use crate::{Error, ReadBounds, SideKey};

/// What every orbit's alternative is assembled against (`Given`): the
/// request as given, its sites as checked, the request of the graph without
/// sites (`base`) with its graph's stated orders (`graph`), the pins and the
/// objects, the base's choices of its vias' cuts every way (`every`) and
/// their targets, the gaps held equal and the rules.
pub struct Given<'a> {
    pub request: &'a Request,
    pub sites: &'a Sites<'a>,
    pub base: &'a Request,
    pub graph: &'a Graph,
    pub pins: &'a Ordered<String, Shape>,
    pub objects: Option<&'a Ordered<String, lowered_rows::Object>>,
    pub every: &'a [CutChoice],
    pub targets: &'a Ordered<String, BTreeSet<String>>,
    pub alike: &'a [Vec<usize>],
    pub tech: &'a Tech,
}

/// A near pair of an alternative's own (`NearLocal`), whose pad or shape is
/// its: the pair as the alternative's model found it, and its side's key
/// with the pads and shapes by which the solve's point says which side it
/// took (`side_key`, `sides::key_relation`).
pub(crate) struct NearLocal {
    pub pair: NearPair,
    pub key: SideKey,
    pub pads: Vec<Footprint>,
    pub shapes: Vec<(Footprint, bool)>,
}

/// Why an orbit's alternative is ruled out before the joint solve (`Dead`):
/// either structurally (excluded by statements or a malformed/unbuildable
/// alternative) or geometrically (its local differences contradicted the
/// current placement, tagged so Step 2b-2 can trigger open-site `room_of`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeadKind {
    Structural,
    Geometry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dead {
    pub kind: DeadKind,
    pub why: String,
}

/// An orbit's alternative's own model (`Local`): its orbit by place, the
/// binary that draws it (its first site's), the choice of each of its sites,
/// and why it is ruled out, if it is; its private items' names and nodes;
/// its frozen differences (`probe`), which every proof of its own reads;
/// what it adds to `D_uncond`, once extracted; its own shapes and rooms; its
/// vias' choices, their targets and statements of one cut, their option rows
/// and pads' edges; its pads as assembled, for the bounds that the decision
/// carries; its accesses' bounds as read; its arrays' selection; the pairs
/// that its completion orders; its near pairs; and its pieces' widths, by
/// which a side is read.
pub(crate) struct Local<S: Solver + Clone> {
    pub orbit: usize,
    pub guard: String,
    pub choice: Vec<(String, String)>,
    pub dead: Option<Dead>,
    pub private: BTreeSet<String>,
    pub own_nodes: Ordered<String, Node>,
    pub probe: Option<Constraints<S>>,
    pub variables: BTreeSet<String>,
    pub edges: Vec<Edge>,
    pub sums: Vec<Row>,
    pub objective: Ordered<String, i64>,
    pub extent: Ordered<String, i64>,
    pub cell_box: Ordered<String, i64>,
    pub ties: Vec<String>,
    pub footprints: Vec<Footprint>,
    pub rooms: Vec<Footprint>,
    pub choices: Vec<CutChoice>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
    pub option_rows: OptionRows,
    pub edge_vars: Ordered<String, Vec<String>>,
    pub pads: Option<Pads>,
    pub read_bounds: Option<ReadBounds>,
    pub clusters: Clusters,
    pub offered: Vec<Offered>,
    pub near: Vec<NearLocal>,
    pub widths: Option<PieceWidths>,
}

impl<S: Solver + Clone> Local<S> {
    /// An alternative ruled out before its model is built, `dead`.
    fn ruled_out(orbit: usize, guard: String, choice: Vec<(String, String)>, dead: Dead) -> Self {
        Local {
            orbit,
            guard,
            choice,
            dead: Some(dead),
            private: BTreeSet::new(),
            own_nodes: Ordered::new(),
            probe: None,
            variables: BTreeSet::new(),
            edges: Vec::new(),
            sums: Vec::new(),
            objective: Ordered::new(),
            extent: Ordered::new(),
            cell_box: Ordered::new(),
            ties: Vec::new(),
            footprints: Vec::new(),
            rooms: Vec::new(),
            choices: Vec::new(),
            targets: Ordered::new(),
            stated: BTreeSet::new(),
            option_rows: OptionRows::default(),
            edge_vars: Ordered::new(),
            pads: None,
            read_bounds: None,
            clusters: Clusters::default(),
            offered: Vec::new(),
            near: Vec::new(),
            widths: None,
        }
    }
}

/// The names of the items of `choice`'s alternatives (`private_items`):
/// their nodes, segments, accesses and copper groups.
fn private_items(sites: &Sites<'_>, choice: &[(String, String)]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (site, alternative) in choice {
        let s = &sites.graph.sites[sites.place(site).expect("a checked site")];
        let a = s
            .alternatives
            .iter()
            .find(|a| &a.name == alternative)
            .expect("a checked alternative");
        found.extend(a.nodes.iter().map(|n| sites::node_name(n).to_string()));
        found.extend(a.segments.iter().map(|s| s.name.clone()));
        found.extend(a.accesses.iter().map(|x| x.name.clone()));
        found.extend(a.copper_groups.iter().map(|g| g.name.clone()));
    }
    found
}

/// The cut layers of `via`'s stack.
fn cuts_of(tech: &Tech, bottom: &str, top: &str) -> Result<BTreeSet<String>, Error> {
    Ok(tech
        .stack(bottom, top)?
        .into_iter()
        .map(|i| tech.pdk().layout.cuts[i].name.clone())
        .collect())
}

/// The choices of the cuts of `read`'s private vias, `private`, and which
/// of them a statement keeps at one cut (`private_choices`): each private
/// via of a cut that no net of the statements keeps single whole, a target
/// offered every way of its cuts, its group and its group without
/// statements as `passes::choices_of` gives a via's, or, where a statement
/// keeps it at one cut, a choice of one cut; every such via counted by the
/// objective where its alternative is drawn, as a via of the graph's that
/// the single-cut pass offers is.
#[allow(clippy::type_complexity)]
fn private_choices(
    given: &Given<'_>,
    request: &Request,
    graph: &Graph,
    read: &Read<'_>,
    private: &BTreeSet<String>,
) -> Result<
    (
        Vec<CutChoice>,
        Ordered<String, BTreeSet<String>>,
        BTreeSet<String>,
    ),
    String,
> {
    let tech = given.tech;
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let single = single_nets(&request.stated);
    let stated_at: BTreeSet<String> = single_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut targets: Ordered<String, BTreeSet<String>> = Ordered::new();
    let mut stated: BTreeSet<String> = BTreeSet::new();
    for n in &graph.nodes {
        let Some(Kind::Via(v)) = &n.kind else {
            continue;
        };
        if !private.contains(&v.name) {
            continue;
        }
        let cuts = cuts_of(tech, &v.bottom, &v.top).map_err(|e| format!("{e:?}"))?;
        if cuts.is_empty()
            || read
                .nets
                .get(v.name.as_str())
                .is_some_and(|n| single.contains(n))
        {
            continue;
        }
        if stated_at.contains(&v.name) {
            stated.insert(v.name.clone());
        } else {
            targets.insert(v.name.clone(), cuts);
        }
    }
    // The base's targets too, which a statement of two cuts may name.
    let mut every = given.targets.clone();
    for (v, cuts) in targets.iter() {
        every.insert(v.clone(), cuts.clone());
    }
    let mut all: Vec<String> = every.iter().map(|(v, _)| v.clone()).collect();
    all.extend(stated.iter().cloned());
    let free = via_choices::coupled_groups(graph, &nodes, &via_choices::mirror_groups(graph, &all));
    let kept: Vec<String> = every.iter().map(|(v, _)| v.clone()).collect();
    let groups =
        via_choices::coupled_groups(graph, &nodes, &via_choices::mirror_groups(graph, &kept));
    let mut choices: Vec<CutChoice> =
        via_choices::cut_choices(request, graph, &nodes, &every, &groups, given.pins, tech)
            .map_err(|e| match e {
                via_choices::Error::Layout(text) => text,
                via_choices::Error::Rules(e) => format!("{e:?}"),
            })?
            .into_iter()
            .filter(|c| c.members.iter().any(|(v, _)| private.contains(v)))
            .collect();
    for v in &stated {
        let node = nodes.get(v.as_str()).expect("a private via");
        let Some(Kind::Via(via)) = &node.kind else {
            continue;
        };
        let cuts = cuts_of(tech, &via.bottom, &via.top).map_err(|e| format!("{e:?}"))?;
        let mut one = via_choices::one_cut(v, &cuts);
        one.axis = via_choices::free_axis(graph, &nodes, &free, v);
        choices.push(one);
    }
    for c in &mut choices {
        if let Some(group) = free.get(c.members[0].0.as_str()) {
            c.free = group.clone();
        }
    }
    Ok((choices, targets, stated))
}

/// A footprint's identity across two models of the graph (`shape_key`):
/// its owner, layer, net and edges, but not what it joins, which an
/// alternative may add to.
fn shape_key(f: &Footprint) -> (String, String, String, [Expr; 4]) {
    (
        f.owner.clone(),
        f.layer.clone(),
        f.net.clone(),
        [f.x0.clone(), f.y0.clone(), f.x1.clone(), f.y1.clone()],
    )
}

/// A canonical key for a linear sum row (`RowKey`): sorted terms, bounds,
/// and optional enforcement literal.
pub type RowKey = (Vec<(String, i64)>, i64, Option<i64>, Option<(String, bool)>);

/// What `D_uncond`, the model of the graph without sites, holds of its own
/// (`Uncond`), by which an alternative's model is told apart from it: its
/// variables, its differences by their two variables, its rows as they
/// stand, its wire length's and extent's terms, its ties and its shapes.
pub struct Uncond {
    pub variables: BTreeSet<String>,
    pub edges: HashMap<(String, String), i64>,
    pub sums: HashSet<RowKey>,
    pub objective: Ordered<String, i64>,
    pub extent: Ordered<String, i64>,
    pub ties: HashSet<String>,
    pub shapes: HashSet<(String, String, String, [Expr; 4])>,
}

/// A row as it stands, for telling an alternative's from `D_uncond`'s:
/// its terms sorted, its bounds and its literal.
pub fn row_key(r: &Row) -> RowKey {
    let mut terms = r.terms.clone();
    terms.sort();
    (terms, r.lower, r.upper, r.enforcement.clone())
}

impl Uncond {
    /// What `constraints`, `D_uncond`, and its shapes, `footprints` and
    /// `rooms`, hold.
    pub fn of<S: Solver + Clone>(
        constraints: &Constraints<S>,
        footprints: &[Footprint],
        rooms: &[Footprint],
    ) -> Uncond {
        Uncond {
            variables: constraints.variables.clone(),
            edges: constraints
                .edges
                .iter()
                .map(|e| ((e.before.clone(), e.after.clone()), e.distance))
                .collect(),
            sums: constraints.sums().iter().map(row_key).collect(),
            objective: constraints.objective.clone(),
            extent: constraints.extent.clone(),
            ties: constraints.ties.iter().cloned().collect(),
            shapes: footprints.iter().chain(rooms).map(shape_key).collect(),
        }
    }
}

/// `orbit`'s alternative `k`'s model (`local`), assembled once against the
/// graph without sites, `uncond` its model; ruled out where the statements
/// leave it no choice, its graph is refused or its differences can't hold.
pub(crate) fn local<S: Solver + Clone>(
    given: &Given<'_>,
    uncond: &Uncond,
    orbit: usize,
    k: usize,
    solver: S,
) -> Result<Local<S>, Error> {
    let sites = given.sites;
    let o = &sites.orbits[orbit];
    let first = &sites.graph.sites[o.sites[0]];
    let guard = sites::binary(&first.name, o.alternatives[k][0]);
    let choice = sites.orbit_choice(orbit, k);
    let structural = |why: String| {
        Local::ruled_out(
            orbit,
            guard.clone(),
            choice.clone(),
            Dead {
                kind: DeadKind::Structural,
                why,
            },
        )
    };
    if let Some(why) = sites.orbit_excluded(orbit, k, &given.request.stated) {
        return Ok(structural(why));
    }
    let (mut graph, stated) =
        match sites::materialized(sites, &given.request.stated, &choice, false) {
            Ok(found) => found,
            Err(why) => return Ok(structural(why)),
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
    let request = Request {
        graph,
        stated,
        ..given.base.clone()
    };
    let objects = request.objects.clone().unwrap_or_default();
    let (graph, _) = open_orders::stated_orders(&request, &request.graph, &objects);
    let private = private_items(sites, &choice);
    let mut own_nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        let name = proofs::name(n);
        if private.contains(name) {
            own_nodes.insert(name.to_string(), n.clone());
        }
    }
    let classify = |error: Error| -> Result<Local<S>, Error> {
        Ok(Local::ruled_out(
            orbit,
            guard.clone(),
            choice.clone(),
            dead_or_fatal(error)?,
        ))
    };
    let mut read = match reading::read(&request, &graph, given.pins, given.objects, given.tech) {
        Ok(read) => read,
        Err(e) => return classify(Error::from(e)),
    };
    let (choices, targets, stated) = match private_choices(given, &request, &graph, &read, &private)
    {
        Ok(found) => found,
        Err(why) => return Ok(structural(why)),
    };
    let mut every: Vec<CutChoice> = given.every.to_vec();
    every.extend(choices.iter().map(CutChoice::every_way));
    let held_rows = match reading::rows_held(&request, &read.graph, given.pins, &read.objects, true)
    {
        Ok(held) => held,
        Err(e) => return classify(Error::from(e)),
    };
    let mut asm = match assembled(
        &mut read, &held_rows, given.pins, &every, None, true, false, true, None, solver,
    ) {
        Ok(asm) => asm,
        Err(e) => return classify(Error::from(e)),
    };
    let read = asm.read;
    if let Err(e) = row_places::discovered(
        &mut asm.constraints,
        crate::placed_in_solve(&held_rows),
        &held_rows.row_names,
        given.alike,
    ) {
        return classify(Error::from(e));
    }
    if let Err(e) = asm.constraints.check_differences() {
        return classify(Error::from(e));
    }
    // Its arrays' selection, of its vias and the cuts drawn before the
    // routing, as the decide pass's (`orders_opened`).
    let holders = Holders::of(&read.objects, &read.places);
    let before: Vec<(Footprint, Shape)> = read
        .base_shapes
        .iter()
        .filter(|s| read.tech.is_cut(&s.layer))
        .map(|s| (asm.moving(&held_rows, holders.holder(s), s), s.clone()))
        .collect();
    let clusters = match array_rule::selected(
        &mut asm.constraints,
        &read.graph,
        &mut asm.order_spaces,
        &asm.stated_held,
        &asm.footprints,
        &every,
        &before,
    ) {
        Ok(found) => found,
        Err(e) => return classify(Error::from(e)),
    };
    let clustered = asm.order_spaces.clustered.clone();
    // Its accesses' bounds, as the decide pass reads them.
    let read_bounds = match crate::bounds_by_option(&mut asm) {
        Ok((_, read_bounds)) => read_bounds,
        Err(e) => return classify(e),
    };
    if let Err(e) = asm.constraints.check_differences() {
        return classify(Error::from(e));
    }
    // The pairs of its own shapes that the completion orders, among
    // themselves and with the graph's, proved by its own differences.
    let owned = |name: &str| private.contains(name);
    let offered = {
        let pinned = asm.constraints.pinned.clone();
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
        let mut shapes: Vec<Shape> = read.base_shapes.clone();
        shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
        let rooms = asm.pad_sets.rooms();
        let opening = Opening {
            request: read.request,
            graph: &read.graph,
            tech: read.tech,
            footprints: &asm.footprints,
            base_shapes: &read.base_shapes,
            joints: &asm.joints,
            objects: &read.objects,
            places: &read.places,
            moving: &moving,
            kind_pads: &asm.pad_sets.kind_pads,
            rooms: &rooms,
            room_ways: &asm.pad_sets.room_ways,
            spaced: &read.spaced,
            clustered: &clustered,
            terminals: &read.terminals,
            continued: &read.continued,
            order_spaces: &asm.order_spaces,
            runs: &read.runs,
            big: placing::big(&shapes),
            dry: false,
            joined: &read.joined,
            object_joints: &asm.object_joints,
            explain: None,
        };
        match offered_pairs(&mut asm.constraints, &opening, &owned) {
            Ok(found) => found,
            Err(e) => return classify(Error::from(e)),
        }
    };
    // Its pads near other shapes, of its own vias or near its own shapes,
    // with the sides that each may take, and those that the layout states.
    let base = crate::base_footprints(read, &held_rows, &asm);
    let mut near_found = if every.is_empty() {
        Vec::new()
    } else {
        match crate::near_pairs(read, &mut asm, &base, &every, &clustered) {
            Ok(found) => found,
            Err(e) => return classify(e),
        }
    };
    if crate::stating_sides(read) {
        match crate::held_sides(read, &mut asm, &base, &clustered, &[]) {
            Ok(held) => {
                for pair in &mut near_found {
                    let (place, _) = crate::side_key(read, &asm, &base, pair)?;
                    pair.stated = held.contains(&crate::key_of(pair, place));
                }
            }
            Err(e) => return classify(e),
        }
    }
    let mut near = Vec::new();
    for pair in near_found {
        let other = pair.other.as_ref().expect("the shape near");
        if !owned(&pair.via) && !owned(other.object()) {
            continue;
        }
        let (place, shapes) = crate::side_key(read, &asm, &base, &pair)?;
        let key = crate::key_of(&pair, place);
        let pads: Vec<Footprint> = crate::pads_of(&asm.footprints, &pair.via, &pair.layer)
            .into_iter()
            .cloned()
            .collect();
        let shapes: Vec<(Footprint, bool)> =
            shapes.into_iter().map(|(f, b)| (f.clone(), b)).collect();
        near.push(NearLocal {
            pair,
            key,
            pads,
            shapes,
        });
    }
    if let Err(e) = asm.constraints.check_differences() {
        return classify(Error::from(e));
    }
    // Its own shapes and rooms: those that the graph without sites lacks.
    let footprints: Vec<Footprint> = asm
        .footprints
        .iter()
        .filter(|f| !uncond.shapes.contains(&shape_key(f)))
        .cloned()
        .collect();
    let rooms: Vec<Footprint> = asm
        .pad_sets
        .rooms()
        .into_iter()
        .filter(|f| !uncond.shapes.contains(&shape_key(f)))
        .collect();
    // Its choices' option rows, and the joint picks that one of them takes.
    let names: BTreeSet<&str> = choices.iter().map(|c| c.name.as_str()).collect();
    let mut option_rows = OptionRows::default();
    for (name, options) in asm.option_rows.by.iter() {
        if names.contains(name.as_str()) {
            option_rows.by.insert(name.clone(), options.clone());
        }
    }
    for (name, dropped) in asm.option_rows.dropped.iter() {
        if names.contains(name.as_str()) {
            option_rows.dropped.insert(name.clone(), dropped.clone());
        }
    }
    let ours = |pick: &Pick| pick.iter().any(|(n, _)| names.contains(n.as_str()));
    option_rows.joint = asm
        .option_rows
        .joint
        .iter()
        .filter(|(pick, _)| ours(pick))
        .cloned()
        .collect();
    option_rows.barred = asm
        .option_rows
        .barred
        .iter()
        .filter(|(pick, _)| ours(pick))
        .cloned()
        .collect();
    let mut edge_vars = Ordered::new();
    for (via, vars) in asm.pad_sets.edge_vars.iter() {
        if private.contains(via) {
            edge_vars.insert(via.clone(), vars.clone());
        }
    }
    let widths = asm.order_spaces.widths.clone();
    let constraints = asm.constraints;
    let ties: Vec<String> = constraints
        .ties
        .iter()
        .filter(|t| !uncond.ties.contains(*t))
        .cloned()
        .collect();
    Ok(Local {
        orbit,
        guard,
        choice,
        dead: None,
        private,
        own_nodes,
        variables: constraints.variables.clone(),
        edges: constraints.edges.clone(),
        sums: constraints.sums().to_vec(),
        objective: constraints.objective.clone(),
        extent: constraints.extent.clone(),
        cell_box: constraints.cell_box.clone(),
        ties,
        probe: Some(constraints),
        footprints,
        rooms,
        choices,
        targets,
        stated,
        option_rows,
        edge_vars,
        pads: Some(asm.pad_sets),
        read_bounds: Some(read_bounds),
        clusters,
        offered,
        near,
        widths: Some(widths),
    })
}

/// Classify a local-assembly error: structural refusals (`Layout`, `Geometry`,
/// `Cell`) and geometric contradictions (`Constraint`) rule out the
/// alternative cleanly, while solver limits, faults, and tech-rule errors
/// propagate immediately instead of being swallowed.
fn dead_or_fatal(error: Error) -> Result<Dead, Error> {
    match error {
        Error::Layout(why) | Error::Geometry(why) | Error::Cell(why) => Ok(Dead {
            kind: DeadKind::Structural,
            why,
        }),
        Error::Constraint {
            error: metric::Error::Constraint { reason, .. },
            ..
        }
        | Error::Metric(metric::Error::Constraint { reason, .. }) => Ok(Dead {
            kind: DeadKind::Geometry,
            why: if reason.is_empty() {
                "contradictory constraints".to_string()
            } else {
                reason
            },
        }),
        Error::Metric(metric::Error::Refused(why)) => Ok(Dead {
            kind: DeadKind::Structural,
            why,
        }),
        other => Err(other),
    }
}

/// The landings' bounds that `read`, an alternative's bounds as read, holds
/// of its own accesses (`own_landings`), fixed and by pick, which the
/// decision carries where it takes the alternative.
pub(crate) fn own_landings(
    read: &ReadBounds,
    private: &BTreeSet<String>,
) -> (Vec<LandingBound>, Vec<(Pick, Vec<LandingBound>)>) {
    let own = |b: &LandingBound| private.contains(&b.bound.access);
    (
        read.fixed.iter().filter(|b| own(b)).cloned().collect(),
        read.by_pick
            .iter()
            .map(|(pick, found)| {
                (
                    pick.clone(),
                    found.iter().filter(|b| own(b)).cloned().collect(),
                )
            })
            .filter(|(_, found): &(Pick, Vec<LandingBound>)| !found.is_empty())
            .collect(),
    )
}
