// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's footprints and relations in one lowering's solve
//! (`assembled`): the pads at each node and of each choice (`Pads`), the
//! segments' and the straight runs' footprints and what they join, the pins'
//! windows, the anchors, the cell's edges, the extents, the withins, the
//! distances, the exported pin pieces' lengths, the orders and the
//! accesses' bounds, each in the graph's order. Its mappings keep their order
//! of insertion (`exact::Ordered`), never a hash's, as the order reaches the
//! solve's rows, its tie-breaks and the refusals (decisions.md, "Results are
//! reproducible, ..."; decisions/routing.md, "The metric solve
//! breaks its ties in the graph's order"). Each refusal is the first that it
//! meets. Its arithmetic on a request's coordinates is exact, in i128; a
//! value derived from the request that passes 64 bits where a 64-bit type
//! takes it is refused there, a restriction of the input
//! (decisions/routing.md, "The lowering's requests and its results,
//! ... are messages ..."): a difference where the Constraints hold it
//! (`Constraints::add`), and a via's regions and a rail window's middle
//! before the rules take them.
//!
//! Each piece is a file of `graph_footprints/`: a via's pads (`pad_sets`,
//! `via_pads`), what the rules can draw of them (`drawable`) and the rooms
//! of its end pads (`end_rooms`); the segments and their straight runs
//! (`wires`); what each pin holds within it (`pin_windows`), at a child's
//! checked pin that isn't a rectangle too (`region_windows`, `region_fit`), and
//! an access's landing at one (`accesses`); the cell's edges
//! (`cell_edges`); the copper groups (`copper_groups`); the withins and the
//! distances (`withins`); the exported pins' lengths (`pin_lengths`); and
//! the orders with what they keep apart (`orders`).

#[path = "graph_footprints/accesses.rs"]
mod accesses;
#[path = "graph_footprints/cell_edges.rs"]
mod cell_edges;
#[path = "graph_footprints/copper_groups.rs"]
mod copper_groups;
#[path = "graph_footprints/drawable.rs"]
mod drawable;
#[path = "graph_footprints/end_rooms.rs"]
mod end_rooms;
#[path = "graph_footprints/orders.rs"]
mod orders;
#[path = "graph_footprints/pad_sets.rs"]
mod pad_sets;
#[path = "graph_footprints/pin_lengths.rs"]
mod pin_lengths;
#[path = "graph_footprints/pin_windows.rs"]
mod pin_windows;
#[path = "graph_footprints/region_fit.rs"]
mod region_fit;
#[path = "graph_footprints/region_windows.rs"]
mod region_windows;
#[path = "graph_footprints/via_pads.rs"]
mod via_pads;
#[path = "graph_footprints/wires.rs"]
mod wires;
#[path = "graph_footprints/withins.rs"]
mod withins;

#[cfg(test)]
#[path = "../testing/request_testing.rs"]
mod request_testing;

use std::collections::BTreeSet;

use constraints::Constraints;
use devices::primitives::Around;
use exact::Ordered;
use graph_rows::{Lanes, OrderSpaces};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{SpatialOrder, Via};
use metric::Solver;
use placing::{Footprint, Wide};
use reading::{Read, RowsHeld};
use results::{AccessBound, Clusters, CutChoice};
use shapes::Shape;
use via_rows::OptionRows;

use accesses::{access_landing_pin_containment, accesses_bounded};
use cell_edges::{cell_edges, overhang_edges};
use copper_groups::copper_groups;
use end_rooms::{crossed_stacks, end_rooms};
use orders::{extents, orders, room_extents};
use pad_sets::{Padded, pads};
use pin_lengths::pin_lengths;
use pin_windows::{anchored_nodes, windows};
use via_pads::{via_pads, via_placed};
use wires::{Runs, ends_widened, joins, run_footprints, segment_footprints};
use withins::{collect_access_orient_end_withins, distances, withins};

pub use drawable::natural_single_cuts;
pub use pad_sets::Pads;
pub use region_windows::{MAX_PIN_CONTAINMENT_OPTIONS, MAX_PIN_MAXIMAL_RECTS};

/// Why the graph's relations can't be assembled: the lowering's refusal,
/// in its own words (`LayoutError`); an UnspecifiedGeometry; a containment
/// cover/choice budget exhaustion (never swallowed as geometric infeasibility);
/// the relations' own failure, a ConstraintError (a reflection off the grid);
/// or the rules' (`TechError`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Budget(String),
    Constraint(metric::Error),
    Rules(tech::Error),
}

impl From<cuts::Error> for Error {
    fn from(error: cuts::Error) -> Error {
        match error {
            cuts::Error::Layout(text) => Error::Layout(text),
            cuts::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error => Error::Constraint(error),
        }
    }
}

impl From<proofs::Error> for Error {
    fn from(error: proofs::Error) -> Error {
        match error {
            proofs::Error::Layout(text) => Error::Layout(text),
            proofs::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<graph_rows::Error> for Error {
    fn from(error: graph_rows::Error) -> Error {
        match error {
            graph_rows::Error::Layout(text) => Error::Layout(text),
            graph_rows::Error::Geometry(text) => Error::Geometry(text),
            graph_rows::Error::Constraint(error) => Error::Constraint(error),
            graph_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<via_rows::Error> for Error {
    fn from(error: via_rows::Error) -> Error {
        match error {
            via_rows::Error::Layout(text) => Error::Layout(text),
            via_rows::Error::Geometry(text) => Error::Geometry(text),
            via_rows::Error::Budget(text) => Error::Budget(text),
            via_rows::Error::Constraint(error) => Error::Constraint(error),
            via_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        match error {
            devices::Error::Tech(error) => Error::Rules(error),
            // The devices' own errors, a bug's, which no via's pads raise on
            // the rules once `pads_drawable` has held them.
            other => panic!("{other}"),
        }
    }
}

impl From<widths::Error> for Error {
    fn from(error: widths::Error) -> Error {
        match error {
            widths::Error::Layout(text) => Error::Layout(text),
            widths::Error::Rules(error) => Error::Rules(error),
            widths::Error::Draw(error) => Error::from(error),
        }
    }
}

/// The one solve's relations that the graph states (`constraints`), before
/// the keep-off and the rows' own, with the variables that it pins, in the
/// order given (`pinned`); the footprints, a straight run's as one, and
/// each segment's own; the pads at each node and of each choice (`Pads`)
/// and the rows of each option (`OptionRows`); the first vias above a
/// matched device's metal (`matched_vias`); what the orders keep apart by
/// and the orders that the layout states of those that a picture leaves
/// open; the accesses whose cuts the solve chooses, with their choices,
/// and what their bounds read (`bounds`); and the joints of each shape
/// drawn before the routing (`proofs::native_joints`) (`Assembled`); and the
/// reading that it holds, as the assembly left it (`read`).
pub struct Assembled<'a, 'r, S: Solver + Clone> {
    pub read: &'a Read<'r>,
    pub constraints: Constraints<S>,
    pub pinned: Vec<(String, i64)>,
    pub footprints: Vec<Footprint>,
    pub local_segments: Ordered<String, Footprint>,
    pub pad_sets: Pads,
    pub option_rows: OptionRows,
    pub around: Ordered<String, Around>,
    pub order_spaces: OrderSpaces<'a>,
    pub stated_held: Vec<SpatialOrder>,
    pub access_choice: Ordered<String, Vec<CutChoice>>,
    pub lanes: Lanes<'a>,
    pub joints: Vec<BTreeSet<String>>,
    /// `joints`, with each access's landing joined to its own pin's piece and
    /// pieces of no pin alone.
    pub own_joints: Vec<BTreeSet<String>>,
    pub object_joints: Ordered<String, BTreeSet<String>>,
}

impl<S: Solver + Clone> Assembled<'_, '_, S> {
    /// The accesses' bounds by native metal in their lanes, by the proofs
    /// that the caller gives (`bounds`, `graph_rows::access_bounds`).
    pub fn bounds<T: Solver + Clone>(
        &self,
        proofs: &mut Constraints<T>,
        capsf: Option<graph_rows::Caps>,
        only: Option<&str>,
    ) -> Result<(Vec<Wide>, Vec<AccessBound>), graph_rows::Error> {
        graph_rows::access_bounds(&self.lanes, proofs, capsf, only)
    }

    /// `shape`, `owner`'s, drawn before the routing, moving with its row
    /// and its frame (`placing::moving`), where the constraints don't pin
    /// them.
    pub fn moving(&self, held: &RowsHeld, owner: &str, shape: &Shape) -> Footprint {
        placing::moving(
            &self.constraints.pinned,
            owner,
            shape,
            &held.shape_rows,
            &held.shape_tops,
            &held.rows_at,
            &held.shape_frames,
        )
    }
}

/// `difference` stated (`Constraints::add`), refused where the Constraints
/// would hold it past their 64 bits.
fn add<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    difference: &Wide,
) -> Result<(), Error> {
    constraints.add(
        &difference.before,
        &difference.after,
        difference.distance,
        &difference.reason,
        &difference.names,
        "",
    )?;
    Ok(())
}

/// The names of a relation, in their order.
fn names(of: &[&str]) -> Vec<String> {
    of.iter().map(|n| n.to_string()).collect()
}

/// `name`'s value in `map`. Panics where it has none, a bug: the reading
/// holds every node's.
fn of<'m, V>(map: &'m Ordered<String, V>, name: &str) -> &'m V {
    map.get(name)
        .unwrap_or_else(|| panic!("the checked graph has no value for {name}"))
}

/// The variables that a lowering's Constraints pin (`assembled`): each
/// row's and frame's offset that the solve doesn't decide, at its value, in
/// the rows' order, as `rows_at` keeps them.
pub fn pinned(held_rows: &RowsHeld) -> Vec<(String, i64)> {
    held_rows
        .rows_at
        .iter()
        .filter(|(k, _)| !held_rows.free_rows.contains(k))
        .map(|(k, &v)| (k.clone(), v))
        .collect()
}

/// The Constraints that `solver` solves before any relation is stated, which
/// hold `pinned`.
fn none_stated<S: Solver + Clone>(
    read: &Read,
    pinned: &[(String, i64)],
    solver: S,
) -> Constraints<S> {
    let given: Vec<(&str, i64)> = pinned.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let mut constraints = Constraints::new(read.tech.grid(), &given, solver);
    // Ties in the metric solve's objective go by the graph's order, which a
    // picture gives in reading order and authored code as it adds things:
    // the same whatever the objects are called.
    constraints.ties = read
        .graph
        .nodes
        .iter()
        .flat_map(|n| ["x", "y"].map(|axis| format!("{}.{axis}", proofs::name(n))))
        .collect();
    constraints
}

/// What the vias give the assembly (`vias_placed`): their pads at each node
/// and of each choice, what else their pads read (`Padded`), the rows of each
/// option of their cuts and their footprints.
struct Vias {
    pad_sets: Pads,
    padded: Padded,
    option_rows: OptionRows,
    footprints: Vec<Footprint>,
}

/// Each via's pads and where they stand (`via_pads`, `via_placed`), in the
/// graph's order, the rooms of their end pads, `held_rooms` in the draw pass,
/// and the crossed stacks that those hold.
fn vias_placed<S: Solver + Clone>(
    read: &mut Read,
    pins: &Ordered<String, Shape>,
    choices: &[CutChoice],
    held_rooms: Option<&[(String, Shape)]>,
    constraints: &mut Constraints<S>,
) -> Result<Vias, Error> {
    let mut footprints: Vec<Footprint> = Vec::new();
    let (mut pad_sets, padded, mut option_rows) = pads(read, pins, choices)?;
    let vias: Vec<Via> = read
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.as_ref().clone()),
            _ => None,
        })
        .collect();
    for n in &vias {
        let drawn = via_pads(read, &mut pad_sets, n, &padded)?;
        pad_sets.own.insert(n.name.clone(), drawn.pads.clone());
        via_placed(
            read,
            &mut pad_sets,
            n,
            drawn,
            constraints,
            &mut footprints,
            &mut option_rows,
        )?;
    }
    // The rooms of the end pads, once every via's pads are known, as a
    // wire's room reads the pads of the vias that it leads to.
    let held_rooms = held_rooms.map(|rooms| {
        let mut by: Ordered<String, Vec<Shape>> = Ordered::new();
        for (via, shape) in rooms {
            by.setdefault(via.clone(), Vec::new).push(shape.clone());
        }
        by
    });
    for n in &vias {
        let pads = of(&pad_sets.own, &n.name).clone();
        let chosen = pad_sets.chosen_of.get(n.name.as_str()).cloned();
        end_rooms(
            read,
            &mut pad_sets,
            n,
            &pads,
            chosen.as_ref().map(|(c, _)| c),
            held_rooms.as_ref(),
            constraints,
            &mut option_rows,
        )?;
    }
    crossed_stacks(read, &pad_sets, &vias, &mut option_rows)?;
    Ok(Vias {
        pad_sets,
        padded,
        option_rows,
        footprints,
    })
}

/// The graph's relations in the one solve, with the footprints and the
/// pads that they place (`Assembled`), in the graph's order; its stated
/// orders held as a pass that completes the graph's open orders holds them,
/// where `completing` (`held_orders`) (`assembled`). It sets in `read` why
/// a via's or a wire's end's pads are as wide as they are
/// (`widened_by`), and the landings' pads that meet their pins' native area
/// (`native_area`), before what it gives borrows `read`. In the single-cut
/// pass (`dry`), which draws every via at one cut before it knows which
/// take two, a within holds a via by its point (`withins`). In the draw
/// pass, the vias' rooms of their end pads are those that the decide pass
/// read (`held_rooms`, each via's about its point, by the via's name), not
/// read again (`end_rooms`). Where `boxed`, every pass but the single-cut
/// pass, the cell's box joins the edges (graph_rows.rs's `edges`). Its
/// Constraints solve by `solver`.
#[allow(clippy::too_many_arguments)]
pub fn assembled<'a, 'r, S: Solver + Clone>(
    read: &'a mut Read<'r>,
    held_rows: &'a RowsHeld<'_>,
    pins: &Ordered<String, Shape>,
    choices: &[CutChoice],
    clustered: Option<&Clusters>,
    completing: bool,
    dry: bool,
    boxed: bool,
    held_rooms: Option<&[(String, Shape)]>,
    solver: S,
) -> Result<Assembled<'a, 'r, S>, Error> {
    let tech = read.tech;
    let pinned = pinned(held_rows);
    let mut constraints = none_stated(read, &pinned, solver);
    let Vias {
        mut pad_sets,
        padded,
        mut option_rows,
        mut footprints,
    } = vias_placed(read, pins, choices, held_rooms, &mut constraints)?;
    ends_widened(read);
    segment_footprints(read, &mut pad_sets, &mut constraints, &mut footprints)?;
    let mut runs = run_footprints(
        read,
        &pad_sets,
        &mut constraints,
        &footprints,
        &mut option_rows,
    )?;
    joins(read, &mut runs.physical)?;
    let mut handled_withins = windows(
        read,
        held_rows,
        &pad_sets,
        &padded.within,
        &mut option_rows,
        dry,
        &mut constraints,
    )?;
    let access_end_withins = collect_access_orient_end_withins(
        read,
        held_rows,
        &pad_sets,
        dry,
        &mut handled_withins,
        &mut constraints,
    )?;
    anchored_nodes(read, held_rows, &mut constraints)?;
    cell_edges(
        read,
        held_rows,
        &pad_sets,
        boxed,
        &mut constraints,
        &mut option_rows,
    )?;
    overhang_edges(read, &runs.overhangs, &mut constraints)?;
    // Once the graph's own relations are stated, by which the groups'
    // shapes are proved one.
    copper_groups(
        read,
        &pad_sets,
        &mut constraints,
        &mut option_rows,
        &mut runs,
    )?;
    let Runs {
        physical: footprints,
        local_segments,
        overhangs,
        ..
    } = runs;
    let (extents, own) = extents(read, held_rows, &pad_sets, &footprints, &local_segments);
    let rooms = room_extents(read, &pad_sets);
    withins(
        read,
        &extents,
        &own,
        &pad_sets,
        &handled_withins,
        &mut option_rows,
        dry,
        &mut constraints,
    )?;
    distances(read, &mut constraints)?;
    pin_lengths(
        read,
        held_rows,
        &local_segments,
        &overhangs,
        &mut constraints,
    )?;
    // What follows reads `read` alone, as what it gives borrows it.
    let read: &'a Read<'r> = read;
    let (order_spaces, stated_held) = orders(
        read,
        held_rows,
        &mut constraints,
        extents,
        own,
        rooms,
        &overhangs,
        clustered,
        choices,
        completing,
    )?;
    graph_rows::bound_lines::constrain(
        &mut constraints,
        &read.request.placed.bound_lines,
        &read.graph,
        &read.nodes,
        &local_segments,
        &read.terminals,
        read.request.placed.native_rows.as_ref(),
        &held_rows.pin_rows,
        &held_rows.pin_frames,
        &held_rows.rows_at,
        tech.grid(),
    )?;
    graph_rows::bound_lines::axis_on_grid(
        &mut constraints,
        read.request.placed.grid_axis.as_ref(),
        tech.grid(),
    )?;
    access_landing_pin_containment(
        read,
        held_rows,
        &pad_sets,
        &access_end_withins,
        &mut option_rows,
        &mut constraints,
    )?;
    let (access_choice, lanes) = accesses_bounded(read, held_rows, &pad_sets);
    // Before the solve and any fill, so that what the proof takes as one
    // conductor is what the fills and the candidates do.
    // The accesses all narrowed, as a site's are, so that the completion tells
    // what a landing is joined to by its net alone.
    let every_access: BTreeSet<String> =
        read.graph.accesses.iter().map(|a| a.name.clone()).collect();
    let joints = proofs::native_joints_with_regions(
        tech,
        &read.graph,
        &read.terminals,
        &read.checked_pins,
        &footprints,
        &read.base_shapes,
        &read.site_accesses,
    )?;
    let own_joints = proofs::native_joints_with_regions(
        tech,
        &read.graph,
        &read.terminals,
        &read.checked_pins,
        &footprints,
        &read.base_shapes,
        &every_access,
    )?;
    let object_joints = proofs::object_joints_with_regions(
        &read.graph,
        &read.terminals,
        Some(&read.checked_pins),
        &read.base_shapes,
        &read.objects,
    );
    Ok(Assembled {
        read,
        constraints,
        pinned,
        footprints,
        local_segments,
        pad_sets,
        option_rows,
        around: padded.around,
        order_spaces,
        stated_held,
        access_choice,
        lanes,
        joints,
        own_joints,
        object_joints,
    })
}
