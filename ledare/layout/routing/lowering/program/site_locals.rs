// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An orbit's alternative's own model (`Local`;
//! proposals/done/lowering_construction_choices.md, §2, "Sound pre-solve pruning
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
use graph_footprints::{Pads, assembled, natural_single_cuts};
use graph_order::Holders;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Segment, SpatialOrder};
use metric::{Row, Solver};
use open_orders::{Offered, Opening, offered_pairs};
use placing::{Expr, Footprint, PieceWidths, Wide};
use reading::{Read, RowsHeld};
use request::Request;
use results::{Clusters, CutChoice, LandingBound, way};
use shapes::Shape;
use sides::NearPair;
use sites::Sites;
use statements::single_vias;
use tech::Tech;
use via_rows::{CoupledGroup, OptionRows, Pick};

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
    /// Where a room's build asks for it (`Room`), the rows' and frames'
    /// offsets that the room's solve frees beyond those that the decide
    /// pass frees (`least_gaps::room_free`); None of the decide pass.
    pub room: Option<&'a [String]>,
}

/// `held`, with every variable of `free` that it holds pinned freed too
/// (`room_freed`): a room's build frees the offsets that its solve frees
/// before it assembles anything (`Given.room`), so that every row of
/// `D_uncond`'s and of each alternative's, and each derived exclusion, is
/// stated with them free, as no row of the solve's own can be freed after
/// it is made (`Constraints::freed` replays only what it was given).
pub(crate) fn room_freed(held: &mut RowsHeld<'_>, free: Option<&[String]>) {
    for v in free.into_iter().flatten() {
        if held.rows_at.get(v.as_str()).is_some() && !held.free_rows.contains(v) {
            held.free_rows.push(v.clone());
        }
    }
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

/// An order that the layout states between two items of the graph without
/// sites (`BaseOrder`), which an alternative's model leaves out (`local`),
/// with the differences by which the draw pass holds it of the
/// alternative's shapes: of the items' own shapes (`own`), where the
/// completion holds the statement by a relation of the same pair, side and
/// layers, which the draw pass then draws in its place, and else whole
/// (`whole`), as the draw pass holds a statement on its own
/// (`open_orders::held_orders`).
#[derive(Clone, Debug)]
pub(crate) struct BaseOrder {
    pub order: SpatialOrder,
    pub whole: Vec<Edge>,
    pub own: Vec<Edge>,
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
/// that its completion orders; its near pairs; its pieces' widths, by
/// which a side is read; and the layout's orders of base items as its
/// shapes stand (`base_orders`).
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
    pub order_shapes: Vec<(Footprint, bool)>,
    pub run_ends: Ordered<String, (String, bool)>,
    pub choices: Vec<CutChoice>,
    pub coupled: Vec<CoupledGroup>,
    pub dropped_base_choices: BTreeSet<String>,
    pub dropped_base_cuts: Ordered<String, BTreeSet<String>>,
    pub partial_base_option_rows: Ordered<String, Vec<Vec<Wide>>>,
    pub partial_base_option_dropped: Ordered<String, Ordered<usize, String>>,
    pub changed_base_vias: BTreeSet<String>,
    pub changed_base_cuts: Ordered<String, Vec<Footprint>>,
    pub priv_edges: Vec<(String, String, String)>,
    pub priv_vias: Vec<(String, String, String, String)>,
    pub own_segments: Vec<Segment>,
    pub own_alias: Ordered<String, String>,
    pub base_joined_layers: Ordered<graph_rows::Pair, BTreeSet<String>>,
    pub changed_order_extents: Ordered<String, Vec<Footprint>>,
    pub changed_order_own: Ordered<String, Vec<Footprint>>,
    pub changed_order_rooms: Ordered<String, Vec<Footprint>>,
    pub changed_order_widened: Ordered<String, String>,
    pub targets: Ordered<String, BTreeSet<String>>,
    pub stated: BTreeSet<String>,
    pub option_rows: OptionRows,
    pub guarded_joint: Vec<(String, Pick, Vec<Wide>)>,
    pub guarded_barred: Vec<(String, Pick, String)>,
    pub edge_vars: Ordered<String, Vec<String>>,
    pub pads: Option<Pads>,
    pub read_bounds: Option<ReadBounds>,
    pub clusters: Clusters,
    pub offered: Vec<Offered>,
    pub near: Vec<NearLocal>,
    pub widths: Option<PieceWidths>,
    pub slot_extents: Ordered<String, Vec<Footprint>>,
    pub slot_own: Ordered<String, Vec<Footprint>>,
    pub slot_rooms: Ordered<String, Vec<Footprint>>,
    pub slot_widened: Ordered<String, String>,
    pub default_space: Option<i64>,
    pub widths_used: BTreeSet<String>,
    pub base_orders: Vec<BaseOrder>,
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
            order_shapes: Vec::new(),
            run_ends: Ordered::new(),
            choices: Vec::new(),
            coupled: Vec::new(),
            dropped_base_choices: BTreeSet::new(),
            dropped_base_cuts: Ordered::new(),
            partial_base_option_rows: Ordered::new(),
            partial_base_option_dropped: Ordered::new(),
            changed_base_vias: BTreeSet::new(),
            changed_base_cuts: Ordered::new(),
            priv_edges: Vec::new(),
            priv_vias: Vec::new(),
            own_segments: Vec::new(),
            own_alias: Ordered::new(),
            base_joined_layers: Ordered::new(),
            changed_order_extents: Ordered::new(),
            changed_order_own: Ordered::new(),
            changed_order_rooms: Ordered::new(),
            changed_order_widened: Ordered::new(),
            targets: Ordered::new(),
            stated: BTreeSet::new(),
            option_rows: OptionRows::default(),
            guarded_joint: Vec::new(),
            guarded_barred: Vec::new(),
            edge_vars: Ordered::new(),
            pads: None,
            read_bounds: None,
            clusters: Clusters::default(),
            offered: Vec::new(),
            near: Vec::new(),
            widths: None,
            slot_extents: Ordered::new(),
            slot_own: Ordered::new(),
            slot_rooms: Ordered::new(),
            slot_widened: Ordered::new(),
            default_space: None,
            widths_used: BTreeSet::new(),
            base_orders: Vec::new(),
        }
    }
}

/// Of `stated`, the orders that name no item of `private`, a choice's own
/// (`base_stated`), each with the place that it takes among the orders of
/// `graph` once they are stated after them (`open_orders::stated_orders`,
/// which states those of two items of `graph` or of `objects`), by which
/// its rows are labelled as the draw pass labels them; and the rest of
/// `stated`, which the choice's model states.
pub(crate) fn base_stated(
    stated: Vec<statements::Stated>,
    private: &BTreeSet<String>,
    graph: &Graph,
    objects: &Ordered<String, lowered_rows::Object>,
) -> (Vec<statements::Stated>, Vec<(usize, statements::Ordered)>) {
    let mut names: HashSet<&str> = graph.nodes.iter().map(proofs::name).collect();
    names.extend(graph.segments.iter().map(|s| s.name.as_str()));
    names.extend(objects.iter().map(|(n, _)| n.as_str()));
    let mut place = graph.orders.len();
    let mut kept = Vec::new();
    let mut base = Vec::new();
    for s in stated {
        match s {
            statements::Stated::Ordered(o)
                if names.contains(o.first.as_str()) && names.contains(o.second.as_str()) =>
            {
                if private.contains(&o.first) || private.contains(&o.second) {
                    kept.push(statements::Stated::Ordered(o));
                } else {
                    base.push((place, o));
                }
                place += 1;
            }
            statements::Stated::Ordered(o)
                if !private.contains(&o.first) && !private.contains(&o.second) => {}
            other => kept.push(other),
        }
    }
    (kept, base)
}

/// The layout's orders of base items, `stated` (`base_stated`), as
/// `spaces`, a choice's model's, stands their items' shapes
/// (`base_orders`): each held whole and of its items' own shapes, each
/// difference as `Constraints::add` takes it, its pinned ends folded into
/// its distance and that rounded up to the grid. An order of an item
/// that the model has no shape of is left out, as the graph without sites
/// refuses it.
pub(crate) fn base_orders<S: Solver + Clone>(
    constraints: &Constraints<S>,
    spaces: &graph_rows::OrderSpaces<'_>,
    stated: &[(usize, statements::Ordered)],
) -> Result<Vec<BaseOrder>, Error> {
    let grid = i128::from(constraints.grid);
    let edges = |order: &SpatialOrder, label: &str| -> Result<Vec<Edge>, Error> {
        let mut found = Vec::new();
        for d in graph_rows::order_differences(spaces, order, label)? {
            let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
            if a == b && units <= 0 {
                continue;
            }
            let distance = i64::try_from(units * grid)
                .map_err(|_| Error::Layout(format!("{}: a distance past 64 bits", d.reason)))?;
            found.push(Edge {
                before: a,
                after: b,
                distance,
                reason: d.reason,
                names: d.names,
                source: String::new(),
            });
        }
        Ok(found)
    };
    let mut found = Vec::new();
    for (place, o) in stated {
        let order = open_orders::spatial(o);
        if order
            .items
            .iter()
            .any(|i| spaces.extents.get(i.as_str()).is_none_or(Vec::is_empty))
        {
            continue;
        }
        let label = format!("orders[{place}]");
        let whole = edges(&order, &label)?;
        let own = edges(
            &SpatialOrder {
                own: true,
                ..order.clone()
            },
            &label,
        )?;
        found.push(BaseOrder { order, whole, own });
    }
    Ok(found)
}

/// The names of the items of `choice`'s alternatives (`private_items`):
/// their nodes, segments, accesses and copper groups.
pub(crate) fn private_items(sites: &Sites<'_>, choice: &[(String, String)]) -> BTreeSet<String> {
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

/// Result of [`private_choices`]: pure-private cut choices, conditional
/// couplings onto unconditional base choices, base choices and cuts that this
/// alternative turns into natural multi-cut arrays or parallel-via connections,
/// private target vias, and explicitly stated single-cut private vias.
struct PrivateChoices {
    choices: Vec<CutChoice>,
    coupled: Vec<CoupledGroup>,
    dropped_base_choices: BTreeSet<String>,
    dropped_base_cuts: Ordered<String, BTreeSet<String>>,
    targets: Ordered<String, BTreeSet<String>>,
    stated: BTreeSet<String>,
}

/// The choices of the cuts of `read`'s private vias, `private`, and which
/// of them a statement keeps at one cut (`private_choices`): each private
/// via of a cut that no net of the statements keeps single whole, a target
/// offered every way of its cuts, its group and its group without
/// statements as `passes::choices_of` gives a via's, or, where a statement
/// keeps it at one cut, a choice of one cut; mixed base/private groups are
/// split into a pure-private choice plus a [`CoupledGroup`] so unconditional
/// base choices are never overwritten or made conditional. Preserves typed
/// `Error::Rules` so tech-rule failures propagate as fatal errors.
fn private_choices(
    given: &Given<'_>,
    request: &Request,
    graph: &Graph,
    read: &Read<'_>,
    private: &BTreeSet<String>,
    orbit: usize,
    guard: &str,
) -> Result<PrivateChoices, Error> {
    let tech = given.tech;
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let stated_at: BTreeSet<String> = single_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut natural_single: HashMap<String, BTreeSet<String>> = HashMap::new();
    for n in &graph.nodes {
        let Some(Kind::Via(v)) = &n.kind else {
            continue;
        };
        let cuts = natural_single_cuts(read, given.pins, v)?;
        if !cuts.is_empty() {
            natural_single.insert(v.name.clone(), cuts);
        }
    }
    let raw_targets = via_choices::targets_from(
        tech,
        graph,
        &nodes,
        given.pins,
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
    let mut stated_cuts: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (v, cuts) in raw_targets.iter() {
        if !private.contains(v) {
            continue;
        }
        if stated_at.contains(v) {
            stated.insert(v.clone());
            stated_cuts.insert(v.clone(), cuts.clone());
        } else {
            targets.insert(v.clone(), cuts.clone());
        }
    }
    // Base targets that remain single-cut connections in this alternative
    // (dropping any base cut that this alternative turns into a natural array
    // or parallel via so `two_cuts` validation and cut choices match the
    // materialized graph), plus private targets.
    let mut dropped_base_cuts: Ordered<String, BTreeSet<String>> = Ordered::new();
    for bc in given.every {
        for (v, base_cuts) in &bc.members {
            let raw_cuts = raw_targets.get(v.as_str());
            let mut lost = BTreeSet::new();
            for cut in base_cuts {
                if !raw_cuts.is_some_and(|s| s.contains(cut)) {
                    lost.insert(cut.clone());
                }
            }
            if !lost.is_empty() {
                dropped_base_cuts
                    .setdefault(v.clone(), BTreeSet::new)
                    .extend(lost);
            }
        }
    }
    let mut dropped_base_choices: BTreeSet<String> = BTreeSet::new();
    for bc in given.every {
        let all_dropped = !bc.members.is_empty()
            && bc.members.iter().all(|(v, cuts)| {
                dropped_base_cuts
                    .get(v.as_str())
                    .is_some_and(|lost| cuts.is_subset(lost))
            });
        if all_dropped {
            dropped_base_choices.insert(bc.name.clone());
        }
    }
    let mut every: Ordered<String, BTreeSet<String>> = Ordered::new();
    for (v, base_cuts) in given.targets.iter() {
        let kept_cuts: BTreeSet<String> = match dropped_base_cuts.get(v.as_str()) {
            Some(lost) => base_cuts.difference(lost).cloned().collect(),
            None => base_cuts.clone(),
        };
        if !kept_cuts.is_empty() {
            every.insert(v.clone(), kept_cuts);
        }
    }
    for (v, cuts) in targets.iter() {
        every.insert(v.clone(), cuts.clone());
    }
    let mut all: Vec<String> = every.iter().map(|(v, _)| v.clone()).collect();
    all.extend(stated.iter().cloned());
    let free = via_choices::coupled_groups(graph, &nodes, &via_choices::mirror_groups(graph, &all));
    let kept: Vec<String> = every.iter().map(|(v, _)| v.clone()).collect();
    let groups =
        via_choices::coupled_groups(graph, &nodes, &via_choices::mirror_groups(graph, &kept));
    let raw: Vec<CutChoice> =
        via_choices::choices_of_cuts(request, graph, &nodes, &every, &groups, given.pins, tech)
            .map_err(|e| match e {
                via_choices::Error::Layout(text) => Error::Layout(text),
                via_choices::Error::Rules(e) => Error::Rules(e),
            })?;
    let mut base_by_via: HashMap<&str, &CutChoice> = HashMap::new();
    for bc in given.every {
        for (v, _) in &bc.members {
            base_by_via.insert(v.as_str(), bc);
        }
    }
    let mut choices: Vec<CutChoice> = Vec::new();
    let mut coupled: Vec<CoupledGroup> = Vec::new();
    for mut c in raw {
        if let Some(group) = free.get(c.members[0].0.as_str()) {
            c.free = group.clone();
        }
        let mut base_members: Vec<(String, BTreeSet<String>)> = Vec::new();
        let mut priv_members: Vec<(String, BTreeSet<String>)> = Vec::new();
        for (v, cuts) in &c.members {
            if private.contains(v) {
                priv_members.push((v.clone(), cuts.clone()));
            } else {
                base_members.push((v.clone(), cuts.clone()));
            }
        }
        if base_members.is_empty() {
            choices.push(c);
            continue;
        }
        let mut base_choices: Vec<String> = Vec::new();
        for (v, _) in &base_members {
            if let Some(bc) = base_by_via.get(v.as_str())
                && !base_choices.contains(&bc.name)
            {
                base_choices.push(bc.name.clone());
            }
        }
        if !priv_members.is_empty() {
            let priv_cuts: BTreeSet<String> = priv_members
                .iter()
                .flat_map(|(_, cuts)| cuts.iter().cloned())
                .collect();
            let priv_options: Vec<Vec<(String, results::Way)>> = c
                .options
                .iter()
                .map(|opt| {
                    let w = way(opt);
                    priv_cuts.iter().map(|cut| (cut.clone(), w)).collect()
                })
                .collect();
            let priv_name = priv_members[0].0.clone();
            choices.push(CutChoice {
                name: priv_name.clone(),
                members: priv_members,
                options: priv_options,
                axis: c.axis.clone(),
                line: c.line.clone(),
                left_out: BTreeSet::new(),
                free: c.free.clone(),
            });
            if !base_choices.is_empty() {
                coupled.push(CoupledGroup {
                    orbit,
                    guard: guard.to_string(),
                    priv_choice: Some(priv_name),
                    base_choices,
                    combined: c,
                });
            }
        } else if base_choices.len() >= 2 {
            coupled.push(CoupledGroup {
                orbit,
                guard: guard.to_string(),
                priv_choice: None,
                base_choices,
                combined: c,
            });
        } else if let [base_name] = base_choices.as_slice()
            && let Some(bc) = given.every.iter().find(|x| &x.name == base_name)
        {
            let base_ways: BTreeSet<results::Way> = bc
                .options
                .iter()
                .map(|o| way(o))
                .filter(|w| !bc.left_out.contains(w))
                .collect();
            let new_ways: BTreeSet<results::Way> = c.options.iter().map(|o| way(o)).collect();
            if c.axis != bc.axis
                || c.line != bc.line
                || new_ways != base_ways
                || c.members != bc.members
            {
                coupled.push(CoupledGroup {
                    orbit,
                    guard: guard.to_string(),
                    priv_choice: None,
                    base_choices,
                    combined: c,
                });
            }
        }
    }
    for v in &stated {
        let Some(cuts) = stated_cuts.get(v.as_str()) else {
            continue;
        };
        let mut one = via_choices::one_cut(v, cuts);
        one.axis = via_choices::free_axis(graph, &nodes, &free, v);
        if let Some(group) = free.get(v.as_str()) {
            one.free = group.clone();
        }
        choices.push(one);
    }
    Ok(PrivateChoices {
        choices,
        coupled,
        dropped_base_choices,
        dropped_base_cuts,
        targets,
        stated,
    })
}

/// A footprint's identity across two models of the graph (`shape_key`):
/// its owner, layer, net and edges, but not what it joins, which an
/// alternative may add to.
pub(crate) fn shape_key(f: &Footprint) -> (String, String, String, [Expr; 4]) {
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

/// A canonical key for an option-row difference (`DiffKey`): endpoints and
/// distance in nm.
pub type DiffKey = (String, String, i128);

fn diff_key(d: &Wide) -> DiffKey {
    (d.before.clone(), d.after.clone(), d.distance)
}

/// What `D_uncond`, the model of the graph without sites, holds of its own
/// (`Uncond`), by which an alternative's model is told apart from it: its
/// variables, its differences by their two variables, its rows as they
/// stand, its wire length's and extent's terms, its ties, its shapes, and
/// its base `OptionRows`.
#[cfg_attr(test, derive(Default))]
pub struct Uncond {
    pub variables: BTreeSet<String>,
    pub edges: HashMap<(String, String), i64>,
    pub sums: HashSet<RowKey>,
    pub objective: Ordered<String, i64>,
    pub extent: Ordered<String, i64>,
    pub ties: HashSet<String>,
    pub shapes: HashSet<(String, String, String, [Expr; 4])>,
    pub option_by: HashMap<(String, usize), HashSet<DiffKey>>,
    pub option_dropped: HashSet<(String, usize)>,
    pub option_joint: HashMap<Pick, HashSet<DiffKey>>,
    pub option_barred: HashSet<Pick>,
    pub base_join_owners: HashMap<(String, String), BTreeSet<String>>,
    pub base_owner_joins: HashMap<(String, String), BTreeSet<String>>,
    pub base_joined: Ordered<graph_rows::Pair, BTreeSet<String>>,
}

/// A row as it stands, for telling an alternative's from `D_uncond`'s:
/// its terms sorted, its bounds and its literal.
pub fn row_key(r: &Row) -> RowKey {
    let mut terms = r.terms.clone();
    terms.sort();
    (terms, r.lower, r.upper, r.enforcement.clone())
}

impl Uncond {
    /// What `constraints`, `D_uncond`, its shapes (`footprints`, `rooms`),
    /// and its base `option_rows` hold.
    pub fn of<S: Solver + Clone>(
        constraints: &Constraints<S>,
        footprints: &[Footprint],
        rooms: &[Footprint],
        option_rows: &OptionRows,
        joined: &Ordered<graph_rows::Pair, BTreeSet<String>>,
        tech: &Tech,
    ) -> Uncond {
        let mut option_by: HashMap<(String, usize), HashSet<DiffKey>> = HashMap::new();
        for (name, options) in option_rows.by.iter() {
            for (k, diffs) in options.iter().enumerate() {
                option_by.insert((name.clone(), k), diffs.iter().map(diff_key).collect());
            }
        }
        let mut option_dropped: HashSet<(String, usize)> = HashSet::new();
        for (name, dropped) in option_rows.dropped.iter() {
            for (k, _) in dropped.iter() {
                option_dropped.insert((name.clone(), *k));
            }
        }
        let mut option_joint: HashMap<Pick, HashSet<DiffKey>> = HashMap::new();
        for (pick, diffs) in &option_rows.joint {
            option_joint
                .entry(pick.clone())
                .or_default()
                .extend(diffs.iter().map(diff_key));
        }
        let option_barred: HashSet<Pick> = option_rows
            .barred
            .iter()
            .map(|(pick, _)| pick.clone())
            .collect();
        let mut base_join_owners: HashMap<(String, String), BTreeSet<String>> = HashMap::new();
        let mut base_owner_joins: HashMap<(String, String), BTreeSet<String>> = HashMap::new();
        for f in footprints {
            if !tech.is_conductor(&f.layer) {
                continue;
            }
            for j in &f.joins {
                base_join_owners
                    .entry((f.layer.clone(), j.clone()))
                    .or_default()
                    .insert(f.owner.clone());
                base_owner_joins
                    .entry((f.layer.clone(), f.owner.clone()))
                    .or_default()
                    .insert(j.clone());
            }
        }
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
            option_by,
            option_dropped,
            option_joint,
            option_barred,
            base_join_owners,
            base_owner_joins,
            base_joined: joined.clone(),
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
    let release = crate::release_context(given.tech, given.pins);
    if let Some(why) = sites.orbit_excluded(orbit, k, &given.request.stated, Some(&release)) {
        return Ok(structural(why));
    }
    let (mut graph, stated) =
        match sites::materialized(sites, &given.request.stated, &choice, false, Some(&release)) {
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
    let private = private_items(sites, &choice);
    // The model states only the orders that name one of the alternative's
    // own items. One of two base items the draw pass holds as the decision
    // has it (`open_orders::held_orders`), and stated here as well it would
    // prove pairs of the alternative's own apart that the draw pass doesn't,
    // so that discovery offered no order for them (`offered_pairs`,
    // `near_pairs`). Its differences as the alternative's shapes stand are
    // kept apart (`base_orders`), for the decide pass to hold where it takes
    // the alternative.
    let objects = given.base.objects.clone().unwrap_or_default();
    let (local_stated, of_base) = base_stated(stated, &private, &graph, &objects);
    let request = Request {
        graph,
        stated: local_stated,
        ..given.base.clone()
    };
    let (graph, _) = open_orders::stated_orders(&request, &request.graph, &objects);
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
    // Its own accesses, whose landings join only their pins' native metal
    // and metal of no other pin (`proofs::native_joints`).
    read.site_accesses = read
        .graph
        .accesses
        .iter()
        .filter(|a| private.contains(&a.name))
        .map(|a| a.name.clone())
        .collect();
    let widths_used = widths::used_names(&read.graph, &read.nets, given.tech);
    let mut standing_of: HashMap<&str, &str> = HashMap::new();
    for n in &read.graph.nodes {
        let name = proofs::name(n);
        let at = match &n.kind {
            Some(Kind::Via(v)) => match &v.at {
                Some(at) if !at.is_empty() => at.as_str(),
                _ => name,
            },
            _ => name,
        };
        standing_of.insert(name, at);
    }
    let standing =
        |name: &str| -> String { standing_of.get(name).copied().unwrap_or(name).to_string() };
    let mut priv_edges: Vec<(String, String, String)> = Vec::new();
    let mut priv_vias: Vec<(String, String, String, String)> = Vec::new();
    let mut own_segments: Vec<Segment> = Vec::new();
    let mut own_alias: Ordered<String, String> = Ordered::new();
    for (k, v) in read.alias.iter() {
        if private.contains(k) {
            own_alias.insert(k.clone(), v.clone());
        }
    }
    for n in &read.graph.nodes {
        if let Some(Kind::Via(v)) = &n.kind
            && private.contains(&v.name)
        {
            let st = standing(&v.name);
            priv_vias.push((v.name.clone(), st.clone(), v.bottom.clone(), v.top.clone()));
            if let Some(on) = v.on.as_option()
                && let Some(layer) = read
                    .tracks
                    .get(v.name.as_str())
                    .and_then(|t| {
                        t.run
                            .as_ref()
                            .and_then(|r| r.first())
                            .map(|s| s.layer.as_str())
                    })
                    .or((!on.layer.is_empty()).then_some(on.layer.as_str()))
            {
                priv_edges.push((layer.to_string(), st, standing(&on.first)));
            }
        }
    }
    for s in &read.graph.segments {
        if private.contains(&s.name) {
            priv_edges.push((s.layer.clone(), standing(&s.start), standing(&s.end)));
            own_segments.push(s.clone());
        }
    }
    for g in &read.graph.copper_groups {
        if private.contains(&g.name) {
            let mut points =
                g.members.iter().map(
                    |m| match read.graph.segments.iter().find(|s| s.name == *m) {
                        Some(s) => standing(&s.start),
                        None => standing(m),
                    },
                );
            if let Some(first) = points.next() {
                for p in points {
                    priv_edges.push((g.layer.clone(), first.clone(), p));
                }
            }
        }
    }
    for a in &read.graph.accesses {
        if private.contains(&a.name)
            && let Some(n) = read
                .graph
                .nodes
                .iter()
                .find(|n| proofs::name(n) == a.pin.as_str())
            && let Some(Kind::Pin(pin)) = &n.kind
            && let Some(window) = given.pins.get(pin.source.as_str())
        {
            priv_edges.push((window.layer.clone(), standing(&a.pin), standing(&a.landing)));
        }
    }
    let PrivateChoices {
        choices,
        coupled,
        dropped_base_choices,
        dropped_base_cuts,
        targets,
        stated,
    } = match private_choices(given, &request, &graph, &read, &private, orbit, &guard) {
        Ok(found) => found,
        Err(e) => return classify(e),
    };
    let mut every: Vec<CutChoice> = Vec::with_capacity(given.every.len() + choices.len());
    for bc in given.every {
        if dropped_base_choices.contains(&bc.name) {
            continue;
        }
        let has_drop = bc
            .members
            .iter()
            .any(|(v, _)| dropped_base_cuts.contains_key(v.as_str()));
        if !has_drop {
            every.push(bc.clone());
            continue;
        }
        let members: Vec<(String, BTreeSet<String>)> = bc
            .members
            .iter()
            .filter_map(|(v, cuts)| {
                let kept: BTreeSet<String> = match dropped_base_cuts.get(v.as_str()) {
                    Some(lost) => cuts.difference(lost).cloned().collect(),
                    None => cuts.clone(),
                };
                (!kept.is_empty()).then(|| (v.clone(), kept))
            })
            .collect();
        if members.is_empty() {
            continue;
        }
        let cuts: BTreeSet<String> = members
            .iter()
            .flat_map(|(_, cs)| cs.iter().cloned())
            .collect();
        let options: Vec<Vec<(String, results::Way)>> = bc
            .options
            .iter()
            .map(|opt| {
                let w = way(opt);
                cuts.iter().map(|cut| (cut.clone(), w)).collect()
            })
            .collect();
        every.push(CutChoice {
            members,
            options,
            ..bc.clone()
        });
    }
    every.extend(choices.iter().map(CutChoice::every_way));
    let mut held_rows =
        match reading::rows_held(&request, &read.graph, given.pins, &read.objects, true) {
            Ok(held) => held,
            Err(e) => return classify(Error::from(e)),
        };
    room_freed(&mut held_rows, given.room);
    // Pass `completing = false` so `Stated::Ordered` touching this orbit is
    // stated directly into `asm.constraints` (using `graph_rows::graph_orders`)
    // rather than deferred to completion and suppressed by `offered_pairs`.
    let mut asm = match assembled(
        &mut read, &held_rows, given.pins, &every, None, false, false, true, None, solver,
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
    let read_bounds = match crate::bounds_by_option(&mut asm, placing::big(&read.base_shapes)) {
        Ok((_, read_bounds)) => read_bounds,
        Err(e) => return classify(e),
    };
    if let Err(e) = asm.constraints.check_differences() {
        return classify(Error::from(e));
    }
    // The pairs of its own shapes (and any base via whose footprints, rooms, or
    // `$room.*`/`$pad.*` bindings changed relative to `D_uncond`) that the
    // completion orders, among themselves and with the graph's, proved by its
    // own differences.
    let base_vias: HashSet<&str> = read
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(v)) if !private.contains(&v.name) => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    let mut changed_base_vias: BTreeSet<String> = BTreeSet::new();
    for f in &asm.footprints {
        if base_vias.contains(f.owner.as_str()) && !uncond.shapes.contains(&shape_key(f)) {
            changed_base_vias.insert(f.owner.clone());
        }
    }
    for f in asm.pad_sets.rooms() {
        if !private.contains(&f.owner) && !uncond.shapes.contains(&shape_key(&f)) {
            changed_base_vias.insert(f.owner);
        }
    }
    for (name, options) in asm.option_rows.by.iter() {
        if choices.iter().any(|c| &c.name == name) {
            continue;
        }
        for (k, diffs) in options.iter().enumerate() {
            let base_set = uncond.option_by.get(&(name.clone(), k));
            for d in diffs {
                if base_set.is_some_and(|s| s.contains(&diff_key(d))) {
                    continue;
                }
                for end in [&d.before, &d.after] {
                    if let Some(rest) = end
                        .strip_prefix("$room.")
                        .or_else(|| end.strip_prefix("$pad."))
                        && let Some(via) = rest.rsplitn(3, '.').nth(2)
                        && !private.contains(via)
                    {
                        changed_base_vias.insert(via.to_string());
                    }
                }
            }
        }
    }
    let mut changed_base_cuts: Ordered<String, Vec<Footprint>> = Ordered::new();
    for f in &asm.footprints {
        if changed_base_vias.contains(&f.owner) && array_rule::arrayed(read.tech, &f.layer) {
            changed_base_cuts
                .setdefault(f.owner.clone(), Vec::new)
                .push(f.clone());
        }
    }
    // Base pairs newly joined on a conductor layer by this alternative (via
    // `read.joined` or shared conductor footprint joins not present in
    // `D_uncond`), so `site_decide` never retains a stale base metal
    // separation order between base items joined by a site alternative.
    let mut base_joined_layers: Ordered<graph_rows::Pair, BTreeSet<String>> = Ordered::new();
    for (p, layers) in read.joined.iter() {
        if private.contains(&p.0) || private.contains(&p.1) {
            continue;
        }
        let base_ls = uncond.base_joined.get(p);
        for layer in layers {
            if !base_ls.is_some_and(|s| s.contains(layer)) {
                base_joined_layers
                    .setdefault(p.clone(), BTreeSet::new)
                    .insert(layer.clone());
            }
        }
    }
    let mut local_join_owners: HashMap<(&str, &str), BTreeSet<&str>> = HashMap::new();
    for f in &asm.footprints {
        if private.contains(&f.owner) || !read.tech.is_conductor(&f.layer) {
            continue;
        }
        for j in &f.joins {
            local_join_owners
                .entry((f.layer.as_str(), j.as_str()))
                .or_default()
                .insert(f.owner.as_str());
        }
    }
    for ((layer, j), owners) in local_join_owners {
        if owners.len() < 2 {
            continue;
        }
        let base_owners = uncond
            .base_join_owners
            .get(&(layer.to_string(), j.to_string()));
        if base_owners.is_some_and(|bo| owners.iter().all(|o| bo.contains(*o))) {
            continue;
        }
        let list: Vec<&str> = owners.into_iter().collect();
        for (idx, &a) in list.iter().enumerate() {
            for &b in &list[idx + 1..] {
                if base_owners.is_some_and(|bo| bo.contains(a) && bo.contains(b)) {
                    continue;
                }
                let already_joined = uncond
                    .base_owner_joins
                    .get(&(layer.to_string(), a.to_string()))
                    .zip(
                        uncond
                            .base_owner_joins
                            .get(&(layer.to_string(), b.to_string())),
                    )
                    .is_some_and(|(ja, jb)| !ja.is_disjoint(jb));
                if already_joined {
                    continue;
                }
                let p = graph_rows::pair(a, b);
                if uncond
                    .base_joined
                    .get(&p)
                    .is_some_and(|s| s.contains(layer))
                {
                    continue;
                }
                base_joined_layers
                    .setdefault(p, BTreeSet::new)
                    .insert(layer.to_string());
            }
        }
    }
    let mut changed_order_extents: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut changed_order_own: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut changed_order_rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut changed_order_widened: Ordered<String, String> = Ordered::new();
    for v in &changed_base_vias {
        if let Some(fs) = asm.order_spaces.extents.get(v.as_str()) {
            changed_order_extents.insert(v.clone(), fs.clone());
        }
        if let Some(fs) = asm.order_spaces.own.get(v.as_str()) {
            changed_order_own.insert(v.clone(), fs.clone());
        }
        if let Some(fs) = asm.order_spaces.rooms.get(v.as_str()) {
            changed_order_rooms.insert(v.clone(), fs.clone());
        }
        if let Some(w) = asm.order_spaces.widened_by.get(v.as_str()) {
            changed_order_widened.insert(v.clone(), w.clone());
        }
    }
    let owned = |name: &str| private.contains(name);
    let owned_open = |name: &str| private.contains(name) || changed_base_vias.contains(name);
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
        let rooms = asm.pad_sets.rooms();
        let big = crate::solve_big(
            read,
            &given.request.placed.bound_lines,
            read.request.placed.native_rows.as_ref(),
            sites.graph.correspondences.len(),
        );
        let opening = Opening {
            request: read.request,
            graph: &read.graph,
            tech: read.tech,
            footprints: &asm.footprints,
            base_shapes: &read.base_shapes,
            joints: &asm.joints,
            own_joints: &asm.own_joints,
            objects: &read.objects,
            places: &read.places,
            moving: &moving,
            kind_pads: &asm.pad_sets.kind_pads,
            rooms: &rooms,
            room_ways: &asm.pad_sets.room_ways,
            spaced: &read.spaced,
            clustered: &clustered,
            terminals: &read.terminals,
            checked_pins: Some(&read.checked_pins),
            continued: &read.continued,
            order_spaces: &asm.order_spaces,
            runs: &read.runs,
            big,
            dry: false,
            joined: &read.joined,
            object_joints: &asm.object_joints,
            explain: None,
            keep_open: None,
        };
        match offered_pairs(&mut asm.constraints, &opening, &owned_open) {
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
    let held_of_base = match base_orders(&asm.constraints, &asm.order_spaces, &of_base) {
        Ok(found) => found,
        Err(e) => return classify(e),
    };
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
    // Its choices' option rows, the joint picks that one of them takes, and
    // any local additions/exclusions keyed solely by base cut choices (diffed
    // by content against `D_uncond` so e.g. a private run ending at a base via
    // keeps its per-option minimum-area row guarded by both `guard` and the
    // base option binary).
    let names: BTreeSet<&str> = choices.iter().map(|c| c.name.as_str()).collect();
    let partial_base_choices: BTreeSet<&str> = given
        .every
        .iter()
        .filter(|bc| {
            !dropped_base_choices.contains(&bc.name)
                && bc
                    .members
                    .iter()
                    .any(|(v, _)| dropped_base_cuts.contains_key(v.as_str()))
        })
        .map(|bc| bc.name.as_str())
        .collect();
    let mut partial_base_option_rows: Ordered<String, Vec<Vec<Wide>>> = Ordered::new();
    let mut partial_base_option_dropped: Ordered<String, Ordered<usize, String>> = Ordered::new();
    let mut option_rows = OptionRows::default();
    let mut guarded_joint: Vec<(String, Pick, Vec<Wide>)> = Vec::new();
    let mut guarded_barred: Vec<(String, Pick, String)> = Vec::new();
    let is_local_diff = |d: &Wide, base_set: Option<&HashSet<DiffKey>>| -> bool {
        !base_set.is_some_and(|s| s.contains(&diff_key(d)))
    };
    for (name, options) in asm.option_rows.by.iter() {
        if names.contains(name.as_str()) {
            option_rows.by.insert(name.clone(), options.clone());
        } else if partial_base_choices.contains(name.as_str()) {
            partial_base_option_rows.insert(name.clone(), options.clone());
        } else {
            for (k, diffs) in options.iter().enumerate() {
                let base_set = uncond.option_by.get(&(name.clone(), k));
                let added: Vec<Wide> = diffs
                    .iter()
                    .filter(|d| is_local_diff(d, base_set))
                    .cloned()
                    .collect();
                if !added.is_empty() {
                    guarded_joint.push((guard.clone(), vec![(name.clone(), k)], added));
                }
            }
        }
    }
    for (name, dropped) in asm.option_rows.dropped.iter() {
        if names.contains(name.as_str()) {
            option_rows.dropped.insert(name.clone(), dropped.clone());
        } else if partial_base_choices.contains(name.as_str()) {
            partial_base_option_dropped.insert(name.clone(), dropped.clone());
        } else {
            for (k, why) in dropped.iter() {
                if !uncond.option_dropped.contains(&(name.clone(), *k)) {
                    guarded_barred.push((guard.clone(), vec![(name.clone(), *k)], why.clone()));
                }
            }
        }
    }
    let ours = |pick: &Pick| pick.iter().any(|(n, _)| names.contains(n.as_str()));
    for (pick, diffs) in &asm.option_rows.joint {
        if ours(pick) {
            option_rows.joint.push((pick.clone(), diffs.clone()));
        } else {
            let base_set = uncond.option_joint.get(pick);
            let added: Vec<Wide> = diffs
                .iter()
                .filter(|d| is_local_diff(d, base_set))
                .cloned()
                .collect();
            if !added.is_empty() {
                guarded_joint.push((guard.clone(), pick.clone(), added));
            }
        }
    }
    for (pick, why) in &asm.option_rows.barred {
        if ours(pick) {
            option_rows.barred.push((pick.clone(), why.clone()));
        } else if !uncond.option_barred.contains(pick) {
            guarded_barred.push((guard.clone(), pick.clone(), why.clone()));
        }
    }
    for sc in &asm.option_rows.pin_choices {
        if ours(&sc.pick) {
            option_rows.pin_choices.push(sc.clone());
        } else if sc.names.iter().any(|n| private.contains(n)) {
            let mut guarded_sc = sc.clone();
            guarded_sc.guard = Some(guard.clone());
            option_rows.pin_choices.push(guarded_sc);
        }
    }
    let mut edge_vars = Ordered::new();
    for (via, vars) in asm.pad_sets.edge_vars.iter() {
        if private.contains(via) {
            edge_vars.insert(via.clone(), vars.clone());
        }
    }
    // Bound slot nodes' extents, own footprints, rooms, and widened notes, so
    // cross-orbit authored orders can call `graph_rows::order_differences`
    // directly with drawing-identical semantics.
    let mut bound_nodes: BTreeSet<&str> = BTreeSet::new();
    for (site_name, alt_name) in &choice {
        let s = &sites.graph.sites[sites.place(site_name).expect("a checked site")];
        let alt = s
            .alternatives
            .iter()
            .find(|a| &a.name == alt_name)
            .expect("a checked alternative");
        for b in &alt.bindings {
            bound_nodes.insert(b.node.as_str());
        }
    }
    let mut slot_extents: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut slot_own: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut slot_rooms: Ordered<String, Vec<Footprint>> = Ordered::new();
    let mut slot_widened: Ordered<String, String> = Ordered::new();
    for node in bound_nodes {
        if let Some(fs) = asm.order_spaces.extents.get(node) {
            slot_extents.insert(node.to_string(), fs.clone());
        }
        if let Some(fs) = asm.order_spaces.own.get(node) {
            slot_own.insert(node.to_string(), fs.clone());
        }
        if let Some(fs) = asm.order_spaces.rooms.get(node) {
            slot_rooms.insert(node.to_string(), fs.clone());
        }
        if let Some(w) = asm.order_spaces.widened_by.get(node) {
            slot_widened.insert(node.to_string(), w.clone());
        }
    }
    let mut order_items: BTreeSet<String> = BTreeSet::new();
    for f in footprints.iter().chain(rooms.iter()) {
        order_items.insert(f.object().to_string());
    }
    // A base via at which one of its wires ends has the wire's cap among its
    // shapes in an order, though the via's own are the base's.
    for s in &own_segments {
        for end in [&s.start, &s.end] {
            if base_vias.contains(end.as_str()) {
                order_items.insert(end.clone());
            }
        }
    }
    let run_ends = crate::site_orders::run_ends_of(&read.runs, &mut order_items);
    let order_shapes = crate::site_orders::own_order_shapes(&asm.order_spaces, &order_items);
    let default_space = asm.order_spaces.default_space;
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
        order_shapes,
        run_ends,
        choices,
        coupled,
        dropped_base_choices,
        dropped_base_cuts,
        partial_base_option_rows,
        partial_base_option_dropped,
        changed_base_vias,
        changed_base_cuts,
        priv_edges,
        priv_vias,
        own_segments,
        own_alias,
        base_joined_layers,
        changed_order_extents,
        changed_order_own,
        changed_order_rooms,
        changed_order_widened,
        targets,
        stated,
        option_rows,
        guarded_joint,
        guarded_barred,
        edge_vars,
        pads: Some(asm.pad_sets),
        read_bounds: Some(read_bounds),
        clusters,
        offered,
        near,
        widths: Some(widths),
        slot_extents,
        slot_own,
        slot_rooms,
        slot_widened,
        default_space: Some(default_space),
        widths_used,
        base_orders: held_of_base,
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

/// Result of [`combo_targets_check`]: either a combination of co-active
/// alternatives from distinct orbits is structurally refused (e.g. a
/// `two_cuts` statement loses its last single-cut connection only when both
/// alternatives are present), or it succeeds with the base and private cut
/// choices/cuts that vanish under the combined graph.
pub(crate) enum ComboTargets {
    Refused(String),
    Ok {
        dropped_base_choices: BTreeSet<String>,
        dropped_base_cuts: Ordered<String, BTreeSet<String>>,
        dropped_priv_choices: BTreeSet<String>,
        dropped_priv_cuts: Ordered<String, BTreeSet<String>>,
    },
}

/// Evaluate single-cut target losses and `two_cuts` validation for a
/// combination of co-active alternatives across distinct orbits without
/// building a full solver model (`combo_targets_check`).
pub(crate) fn combo_targets_check<S: Solver + Clone>(
    given: &Given<'_>,
    locals: &[Local<S>],
    combo: &[usize],
) -> Result<ComboTargets, Error> {
    let sites = given.sites;
    let choice: Vec<(String, String)> = combo
        .iter()
        .flat_map(|&n| locals[n].choice.iter().cloned())
        .collect();
    let release = crate::release_context(given.tech, given.pins);
    let (mut graph, stated) =
        match sites::materialized(sites, &given.request.stated, &choice, false, Some(&release)) {
            Ok(found) => found,
            Err(why) => return Ok(ComboTargets::Refused(why)),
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
    let private = private_items(sites, &choice);
    let objects = given.base.objects.clone().unwrap_or_default();
    let (local_stated, _) = base_stated(stated, &private, &graph, &objects);
    let request = Request {
        graph,
        stated: local_stated,
        ..given.base.clone()
    };
    let (graph, _) = open_orders::stated_orders(&request, &request.graph, &objects);
    let read = match reading::read(&request, &graph, given.pins, given.objects, given.tech) {
        Ok(r) => r,
        Err(e) => {
            let Dead { why, .. } = dead_or_fatal(Error::from(e))?;
            return Ok(ComboTargets::Refused(why));
        }
    };
    let tech = given.tech;
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let mut natural_single: HashMap<String, BTreeSet<String>> = HashMap::new();
    for n in &graph.nodes {
        let Some(Kind::Via(v)) = &n.kind else {
            continue;
        };
        let cuts = natural_single_cuts(&read, given.pins, v)?;
        if !cuts.is_empty() {
            natural_single.insert(v.name.clone(), cuts);
        }
    }
    let raw_targets = match via_choices::targets_from(
        tech,
        &graph,
        &nodes,
        given.pins,
        &|via| read.nets.get(via).map(String::as_str),
        &|via, cut| natural_single.get(via).is_some_and(|s| s.contains(cut)),
        &request,
    ) {
        Ok(t) => t,
        Err(via_choices::Error::Layout(why)) => return Ok(ComboTargets::Refused(why)),
        Err(via_choices::Error::Rules(e)) => return Err(Error::Rules(e)),
    };
    let mut dropped_base_cuts: Ordered<String, BTreeSet<String>> = Ordered::new();
    for bc in given.every {
        for (v, base_cuts) in &bc.members {
            let raw_cuts = raw_targets.get(v.as_str());
            let mut lost = BTreeSet::new();
            for cut in base_cuts {
                if !raw_cuts.is_some_and(|s| s.contains(cut)) {
                    lost.insert(cut.clone());
                }
            }
            if !lost.is_empty() {
                dropped_base_cuts
                    .setdefault(v.clone(), BTreeSet::new)
                    .extend(lost);
            }
        }
    }
    let mut dropped_base_choices: BTreeSet<String> = BTreeSet::new();
    for bc in given.every {
        let all_dropped = !bc.members.is_empty()
            && bc.members.iter().all(|(v, cuts)| {
                dropped_base_cuts
                    .get(v.as_str())
                    .is_some_and(|lost| cuts.is_subset(lost))
            });
        if all_dropped {
            dropped_base_choices.insert(bc.name.clone());
        }
    }
    let mut dropped_priv_cuts: Ordered<String, BTreeSet<String>> = Ordered::new();
    let mut dropped_priv_choices: BTreeSet<String> = BTreeSet::new();
    for &n in combo {
        for pc in &locals[n].choices {
            let mut all_dropped = !pc.members.is_empty();
            for (v, priv_cuts) in &pc.members {
                let raw_cuts = raw_targets.get(v.as_str());
                let mut lost = BTreeSet::new();
                for cut in priv_cuts {
                    if !raw_cuts.is_some_and(|s| s.contains(cut)) {
                        lost.insert(cut.clone());
                    }
                }
                if !lost.is_empty() {
                    dropped_priv_cuts
                        .setdefault(v.clone(), BTreeSet::new)
                        .extend(lost.clone());
                }
                if !priv_cuts.is_subset(&lost) {
                    all_dropped = false;
                }
            }
            if all_dropped {
                dropped_priv_choices.insert(pc.name.clone());
            }
        }
    }
    let stated_at: BTreeSet<String> = single_vias(&request.stated)
        .into_iter()
        .map(|(v, _)| v)
        .collect();
    let mut kept: Ordered<String, BTreeSet<String>> = Ordered::new();
    for (v, cuts) in raw_targets.iter() {
        if !stated_at.contains(v) {
            kept.insert(v.clone(), cuts.clone());
        }
    }
    let kept_names: Vec<String> = kept.iter().map(|(v, _)| v.clone()).collect();
    let groups = via_choices::coupled_groups(
        &graph,
        &nodes,
        &via_choices::mirror_groups(&graph, &kept_names),
    );
    match via_choices::choices_of_cuts(&request, &graph, &nodes, &kept, &groups, given.pins, tech) {
        Ok(_) => Ok(ComboTargets::Ok {
            dropped_base_choices,
            dropped_base_cuts,
            dropped_priv_choices,
            dropped_priv_cuts,
        }),
        Err(via_choices::Error::Layout(why)) => Ok(ComboTargets::Refused(why)),
        Err(via_choices::Error::Rules(e)) => Err(Error::Rules(e)),
    }
}

/// Narrow `given.every` to the base cut choices and cuts that remain
/// single-cut connections in a combined site-materialized graph, dropping
/// cuts turned into natural multi-cut arrays or parallel vias.
pub(crate) fn narrowed_base_choices(
    given: &Given<'_>,
    request: &Request,
    graph: &Graph,
    read: &Read<'_>,
) -> Result<Vec<CutChoice>, Error> {
    let tech = given.tech;
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let mut natural_single: HashMap<String, BTreeSet<String>> = HashMap::new();
    for n in &graph.nodes {
        let Some(Kind::Via(v)) = &n.kind else {
            continue;
        };
        let cuts = natural_single_cuts(read, given.pins, v)?;
        if !cuts.is_empty() {
            natural_single.insert(v.name.clone(), cuts);
        }
    }
    let raw_targets = via_choices::targets_from(
        tech,
        graph,
        &nodes,
        given.pins,
        &|via| read.nets.get(via).map(String::as_str),
        &|via, cut| natural_single.get(via).is_some_and(|s| s.contains(cut)),
        request,
    )
    .map_err(|e| match e {
        via_choices::Error::Layout(text) => Error::Layout(text),
        via_choices::Error::Rules(e) => Error::Rules(e),
    })?;
    let mut every: Vec<CutChoice> = Vec::with_capacity(given.every.len());
    for bc in given.every {
        let members: Vec<(String, BTreeSet<String>)> = bc
            .members
            .iter()
            .filter_map(|(v, base_cuts)| {
                let raw_cuts = raw_targets.get(v.as_str())?;
                let kept: BTreeSet<String> = base_cuts
                    .iter()
                    .filter(|cut| raw_cuts.contains(*cut))
                    .cloned()
                    .collect();
                (!kept.is_empty()).then(|| (v.clone(), kept))
            })
            .collect();
        if members.is_empty() {
            continue;
        }
        let unchanged = members.len() == bc.members.len()
            && members
                .iter()
                .zip(&bc.members)
                .all(|((va, ca), (vb, cb))| va == vb && ca == cb);
        if unchanged {
            every.push(bc.clone());
            continue;
        }
        let cuts: BTreeSet<String> = members
            .iter()
            .flat_map(|(_, cs)| cs.iter().cloned())
            .collect();
        let options: Vec<Vec<(String, results::Way)>> = bc
            .options
            .iter()
            .map(|opt| {
                let w = way(opt);
                cuts.iter().map(|cut| (cut.clone(), w)).collect()
            })
            .collect();
        every.push(CutChoice {
            members,
            options,
            ..bc.clone()
        });
    }
    Ok(every)
}

/// The landings' bounds that `read`, an alternative's bounds as read, holds
/// of its own accesses (`own_landings`), fixed, by pick, and disjunctive
/// nonrectangular lane choices, which the decision carries where it takes the
/// alternative.
pub(crate) fn own_landings(read: &ReadBounds, private: &BTreeSet<String>) -> ReadBounds {
    let own = |b: &LandingBound| private.contains(&b.bound.access);
    ReadBounds {
        fixed: read.fixed.iter().filter(|b| own(b)).cloned().collect(),
        by_pick: read
            .by_pick
            .iter()
            .map(|(pick, found)| {
                (
                    pick.clone(),
                    found.iter().filter(|b| own(b)).cloned().collect(),
                )
            })
            .filter(|(_, found): &(Pick, Vec<LandingBound>)| !found.is_empty())
            .collect(),
        fixed_choices: read
            .fixed_choices
            .iter()
            .filter(|c| private.contains(&c.access))
            .cloned()
            .collect(),
        by_pick_choices: read
            .by_pick_choices
            .iter()
            .filter(|(_, c)| private.contains(&c.access))
            .cloned()
            .collect(),
    }
}
