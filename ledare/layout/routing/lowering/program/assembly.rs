// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! One lowering, the one solve's assembly (decisions/routing.md,
//! "The lowering decides every open choice inside one solve, ..."). It
//! reads its graph (the crate `reading`), states the graph's relations
//! (`graph_footprints`), writes the pass's `assembled` event, and then
//! states what the discovery finds (`discovery`): the rows' relations in
//! the discovery problem, the keep-off of matched groups' gates (the crate
//! `keep_off`), and the rows' span in the solve; the orders that the graph
//! leaves open (`orders_opened`), whose `discovered` event it writes; the
//! one solve of a pass with no choices of cuts (`solved`): what joins the
//! solve after the discovery, the accesses' bounds, the solve under the
//! objective (`decide`), whose ties a decide pass's are every coordinate's
//! too, in the draw pass the decide pass's point checked against every row
//! in its place (`Constraints::check`), and the coordinates settled; and
//! the realization
//! from the solved geometry (`realized`): what the single-cut pass moves
//! with the rows and the fills (the crate `realization`), which give what a
//! pass that draws nothing would draw (`FirstPass`), with no proof; and
//! else the proof (`proofs::lacks`), the cuts (the crate `cuts`), the
//! drawing's check of its arrays and what it draws
//! (`realization::drawn_graph`), whose `drawn` event it writes. A pass that
//! builds only (`build_only`) gives its constraints (`Built`), with what
//! the accesses' bounds read, which the room makes again. A work limit or
//! the budget that its solve or its proof meets names what the pass left
//! open (`open_choices`, `Error::Limited`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use geometry::Rect;
use graph_rows::OwnedLanes;

use constraints::{Choice, Chooses, Constraints};
use exact::{Ordered, floor_div_wide};
use failures::{ItemKind, OpenChoices, OpenPair, order_kinds};
use graph_footprints::{Assembled, assembled};
use graph_order::{Holders, Key, Places, UNHELD};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Segment, SpatialOrder};
use keep_off::{Before, KeptOff, Moves, classifying, kept_off};
use lowered_rows::{Object, Role, Rows};
use metric::Solver;
use open_orders::{Opened, Opening, opened_orders, state_held};
use placing::{Coordinates, Footprint, Wide};
use reading::{Read, RowsHeld};
use request::Request;
use results::{
    AccessBound, Clusters, Crossing, CutChoice, DecidedBounds, DecidedLevels, Drawn, FirstPass,
    Found, LandingBound, Objective, RuledOut, RuledOutPair, SideDecided, SideTaken, ruled_pair,
    way,
};
use row_places::InSolve;
use shapes::Shape;
use sides::NearPair;
use statements::{Shielded, Sided, Stated};
use tech::Tech;
use trace_rust_proto::ledare::routing as trace;
use via_rows::{GuardedPinChoice, Pick, choose_cuts, site_picks};
use work::Pass;

/// Why a lowering gave nothing: a refusal of the request (a LayoutError) in
/// its words; geometry left undetermined (an UnspecifiedGeometry); a
/// ConstraintError, with what the room's request reads of it, the orders
/// that it stated of those that a picture leaves open and the shapes that
/// its discovery found to cross a matched band, None where it failed before
/// it made its constraints; any other failure of the metric's (an
/// Unanchored, a BoxDependent, a work limit, the budget run out or a
/// fault); a work limit or the budget run out in the pass's solve or its
/// proof, with what the pass left open (`Limited`, `open_choices`); or the
/// rules'.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "an error, which a lowering makes once, as it ends"
)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Budget(String),
    Constraint {
        error: metric::Error,
        orders: Vec<SpatialOrder>,
        crossings: Option<BTreeSet<Crossing>>,
        /// Why the failure's message can't hold its conflict, where a row's
        /// bound passes 64 bits (`keep_off::KeptOff::unheld`).
        unheld: Option<String>,
    },
    Metric(metric::Error),
    Limited {
        limited: Box<metric::Limited>,
        open: Box<OpenChoices>,
    },
    Unproven(Box<failures::Unproven>),
    /// The cell's refusal, a finished cell (a `CellError`).
    Cell(String),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error @ metric::Error::Constraint { .. } => Error::Constraint {
                error,
                orders: Vec::new(),
                crossings: None,
                unheld: None,
            },
            error => Error::Metric(error),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<reading::Error> for Error {
    fn from(error: reading::Error) -> Error {
        match error {
            reading::Error::Layout(text) => Error::Layout(text),
            // The graph's straight runs in a cycle: a ConstraintError that
            // the lowering raises before it makes its constraints.
            reading::Error::RunCycle => Error::Constraint {
                error: metric::Error::Constraint {
                    held: Some(conflicts::Held::RunCycle),
                    reason: String::new(),
                    conflict: None,
                },
                orders: Vec::new(),
                crossings: None,
                unheld: None,
            },
            reading::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<graph_footprints::Error> for Error {
    fn from(error: graph_footprints::Error) -> Error {
        match error {
            graph_footprints::Error::Layout(text) => Error::Layout(text),
            graph_footprints::Error::Geometry(text) => Error::Geometry(text),
            graph_footprints::Error::Budget(text) => Error::Budget(text),
            graph_footprints::Error::Constraint(error) => Error::from(error),
            graph_footprints::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<graph_rows::Error> for Error {
    fn from(error: graph_rows::Error) -> Error {
        match error {
            graph_rows::Error::Layout(text) => Error::Layout(text),
            graph_rows::Error::Geometry(text) => Error::Geometry(text),
            graph_rows::Error::Constraint(error) => Error::from(error),
            graph_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<row_places::Error> for Error {
    fn from(error: row_places::Error) -> Error {
        match error {
            row_places::Error::Metric(error) => Error::from(error),
            row_places::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<open_orders::Error> for Error {
    fn from(error: open_orders::Error) -> Error {
        match error {
            open_orders::Error::Layout(text) => Error::Layout(text),
            open_orders::Error::Geometry(text) => Error::Geometry(text),
            open_orders::Error::Constraint(error, orders) => match Error::from(error) {
                Error::Constraint {
                    error,
                    crossings,
                    unheld,
                    ..
                } => Error::Constraint {
                    error,
                    orders,
                    crossings,
                    unheld,
                },
                other => other,
            },
            open_orders::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<via_rows::Error> for Error {
    fn from(error: via_rows::Error) -> Error {
        match error {
            via_rows::Error::Layout(text) => Error::Layout(text),
            via_rows::Error::Geometry(text) => Error::Geometry(text),
            via_rows::Error::Budget(text) => Error::Budget(text),
            via_rows::Error::Constraint(error) => Error::from(error),
            via_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<realization::Error> for Error {
    fn from(error: realization::Error) -> Error {
        match error {
            realization::Error::Layout(text) => Error::Layout(text),
            realization::Error::Cell(text) => Error::Cell(text),
            realization::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<cuts::Error> for Error {
    fn from(error: cuts::Error) -> Error {
        match error {
            cuts::Error::Layout(text) => Error::Layout(text),
            cuts::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<array_rule::Error> for Error {
    fn from(error: array_rule::Error) -> Error {
        match error {
            array_rule::Error::Layout(text) => Error::Layout(text),
            array_rule::Error::Geometry(text) => Error::Geometry(text),
            array_rule::Error::Metric(error) => Error::from(error),
            array_rule::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<sides::Error> for Error {
    fn from(error: sides::Error) -> Error {
        match error {
            sides::Error::Layout(text) => Error::Layout(text),
            sides::Error::Metric(error) => Error::from(error),
            sides::Error::Rules(error) => Error::Rules(error),
        }
    }
}

impl From<proofs::Failed> for Error {
    fn from(error: proofs::Failed) -> Error {
        match error {
            proofs::Failed::Layout(text) => Error::Layout(text),
            proofs::Failed::Metric(error) => Error::from(error),
            proofs::Failed::Rules(error) => Error::Rules(error),
        }
    }
}

/// How a lowering lowers, the options of `lower`: with `build_only`, it
/// gives its constraints once it has made them (`Built`); with `dry`, every
/// gap between the rows is free, the pass that decides and proves nothing,
/// as the single-cut pass is; the clusters that the arrays' rule holds
/// (`clustered`), else the decide pass's selection; the crossings that a
/// failed lowering found (`crossings`); the vias whose cuts the solve
/// chooses (`choices`); with `free_gaps`, the gaps between the native rows
/// that the layout lets widen are variables of the solve; the sets of gaps
/// held equal (`alike`); where `completing`, it completes the orders that
/// the graph leaves open; the orders that the room's single-cut pass holds
/// as the draw pass would (`holding`); whether it is the draw pass
/// (`drawing`); the pairs whose every relation the decide pass's
/// differences ruled out (`ruled_out`), which the draw pass's proof reads
/// as a pass that completes reads its own; the two objects of a pair ruled
/// out whose rows a proof that lacks it asks for (`explain`), where a
/// decide pass ends at its completion with them (`Lowered::Explained`);
/// and the vias that statements of
/// single cuts name, which the objective's count of connections by one cut
/// that a drawing reports leaves out (`single_cuts`, `objective_at`), none
/// where it names none; and in the draw pass, the bounds that the decide
/// pass read before its solve, which it holds as read rather than reading
/// them again (`bounds`, `held`), the sides that the decide pass took,
/// which it holds as statements of them would (`sides`, `held_sides`), so
/// that it chooses none, and the decide pass's point, which it checks
/// against every row of its model and draws, solving nothing (`point`,
/// `Constraints::check`).
#[derive(Clone, Copy, Debug, Default)]
pub struct How<'a> {
    pub build_only: bool,
    pub dry: bool,
    pub clustered: Option<&'a Clusters>,
    pub crossings: Option<&'a BTreeSet<Crossing>>,
    pub choices: &'a [CutChoice],
    pub free_gaps: bool,
    pub alike: &'a [Vec<usize>],
    pub completing: bool,
    pub holding: Option<&'a [SpatialOrder]>,
    pub drawing: bool,
    pub ruled_out: Option<&'a [RuledOutPair]>,
    pub explain: Option<(&'a str, &'a str)>,
    pub single_cuts: Option<&'a BTreeSet<String>>,
    pub bounds: Option<&'a DecidedBounds>,
    pub sides: &'a [SideDecided],
    pub point: Option<&'a Ordered<String, i64>>,
    /// Base via/object pairs joined on metal layers by site alternatives
    /// (`site_decide`), overriding `&read.joined` during `D_uncond` discovery.
    pub joined: Option<&'a Ordered<graph_rows::Pair, BTreeSet<String>>>,
    /// Base items whose footprints are modified by live site alternatives
    /// (`site_decide`), kept as open order choices instead of collapsing into
    /// forced `D_uncond` directions.
    pub keep_open: Option<&'a BTreeSet<String>>,
}

impl How<'_> {
    /// The pass that it lowers as (`pass`), which what its discovery finds
    /// names: the single-cut pass where it is `dry`, the draw pass where it
    /// is `drawing`, else the decide pass, a room's builds among them, which
    /// build its constraints.
    pub fn pass(&self) -> Pass {
        if self.dry {
            Pass::SingleCut
        } else if self.drawing {
            Pass::Draw
        } else {
            Pass::Decide
        }
    }
}

/// Each order that the layout states, with the order by which a pass's
/// solve holds it, None where it leaves the pair open (`Opened.held`).
pub type Held = Vec<(SpatialOrder, Option<SpatialOrder>)>;

/// What a lowering that builds only made (`Built`): its constraints and the
/// count of what they were given, what its accesses' bounds read, which the
/// room reads (`made`), the shapes that its discovery found to cross a
/// matched band, and, where it built on through its completion, the orders
/// by which its solve holds those that the layout states (`Opened.held`),
/// else none.
pub struct Built<S: Solver + Clone> {
    pub constraints: Constraints<S>,
    pub added: usize,
    pub bounds: OwnedLanes,
    pub crossed: BTreeSet<Crossing>,
    pub held: Held,
}

impl<S: Solver + Clone> Built<S> {
    /// What the room reads of it (`Made`), its accesses' bounds by the
    /// rules `tech`, the lowering's own.
    pub fn made<'a>(&'a self, tech: &'a Tech) -> least_gaps::Made<'a, S> {
        least_gaps::Made {
            constraints: &self.constraints,
            given: self.added,
            lanes: self.bounds.lanes(tech),
        }
    }
}

/// What a lowering states after the graph's relations and before its solve:
/// the keep-off's gates, the conflict that rules it out, if any, and the
/// crossings (`kept_off`); more than any distance of the solve (`big`); and
/// the rows' terms in the solve (`rows_in_solve`).
struct Discovery {
    kept: KeptOff,
    big: i128,
    in_solve: InSolve,
}

/// The clusters whose gaps the arrays' rule holds, the orders that a
/// picture leaves open as the solve takes them, with the ties of their
/// choices, and what the discovery found of both; and the pair that
/// `How.explain` names, with its rows, where the completion ruled it out.
struct Orders {
    clustered: Clusters,
    opened: Opened,
    ties: Vec<String>,
    found: Found,
    explained: Option<RuledOut>,
}

/// The rows as the solve holds them, of `held_rows`: the rows whose offsets
/// it decides, none where it decides none.
fn placed_in_solve<'a>(held_rows: &RowsHeld<'a>) -> Option<&'a lowered_rows::Rows> {
    if held_rows.free_rows.is_empty() {
        None
    } else {
        held_rows.placed
    }
}

/// What the discovery gives (`discovery`): where the lowering builds only,
/// the crossings that it found, with which it gives its constraints
/// (`Built`); else what the solve takes.
enum Discovered {
    Built(BTreeSet<Crossing>),
    Found(Box<Discovery>),
}

/// What a lowering states after the graph's relations: the rows' gaps in
/// the discovery problem (`row_places::discovered`), the keep-off
/// (`kept_off`), and, but where it builds only, the rows' span in the
/// solve; with `build_only`, `holding` and the sides that the layout
/// states (`held_sides`) stated, and the lowering builds.
fn discovery<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    alike: &[Vec<usize>],
    crossings: Option<&BTreeSet<Crossing>>,
    build_only: bool,
    holding: &[SpatialOrder],
) -> Result<Discovered, Error> {
    let placed = placed_in_solve(held_rows);
    row_places::discovered(
        &mut assembled.constraints,
        placed,
        &held_rows.row_names,
        alike,
    )?;
    // The same metal over matched devices' gates: every shape kept off
    // their gates, on a side of each that the solve chooses.
    let crossings = classifying(
        &read.graph,
        crossings,
        &held_rows.row_names,
        &held_rows.free_rows,
    );
    // The rooms of the end pads count as routing metal, which the keep-off
    // keeps off the gates as a pad (decisions/routing.md, "The
    // lowering keeps the room of the end pad ...").
    let mut routing = assembled.footprints.clone();
    routing.extend(assembled.pad_sets.rooms());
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
    let kept = kept_off(
        read.request,
        &read.graph,
        &mut assembled.constraints,
        &routing,
        &before,
        crossings,
        read.tech,
    )?;
    if build_only {
        // The orders that the layout states, which the room's single-cut
        // pass held out of its discovery for its completion, which this
        // build doesn't reach, each as the draw pass holds it after the
        // completion (`held_as_drawn`); and the sides that it states, as
        // the passes that choose the rooms hold them, so that the room
        // reads them: a build draws nothing, which the choices would read.
        state_held(holding, &mut assembled.constraints, &assembled.order_spaces)?;
        if stating_sides(read) {
            let base = base_footprints(read, held_rows, assembled);
            let clustered = assembled.order_spaces.clustered.clone();
            held_sides(read, assembled, &base, &clustered, &[])?;
        }
        return Ok(Discovered::Built(kept.crossed));
    }
    // The rows' span, the least after the fewest single cuts, then each row
    // from the bottom up (`rows_in_solve`), after the relations that the
    // room reads (`Built`).
    let big = solve_big(
        read,
        &read.request.placed.bound_lines,
        placed,
        read.graph.correspondences.len(),
    );
    let in_solve =
        row_places::rows_in_solve(&mut assembled.constraints, placed, &held_rows.row_names)?;
    Ok(Discovered::Found(Box::new(Discovery {
        kept,
        big,
        in_solve,
    })))
}

/// Conservative coordinate-difference big-M in nm for `read`: preserves
/// `placing::big` verbatim when `bound_lines` is empty, and expands through
/// `request::bound_lines_big_nm` when `bound_lines` is nonempty so inactive
/// order, side, cut-option, latch-up, and frame-spacing rows never reject
/// feasible bound-line displacements.
pub(crate) fn solve_big(
    read: &Read<'_>,
    bound_lines: &[request::BoundLine],
    placed: Option<&lowered_rows::Rows>,
    correspondences: usize,
) -> i128 {
    let mut shapes: Vec<Shape> = read.base_shapes.clone();
    shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
    let base_big = placing::big(&shapes);
    if bound_lines.is_empty() {
        return base_big;
    }
    let farthest = shapes
        .iter()
        .map(|s| s.rect)
        .chain(read.objects.iter().map(|(_, o)| o.rect))
        .flat_map(|r| [r.x0, r.y0, r.x1, r.y1])
        .map(|edge| i128::from(edge).abs())
        .max()
        .unwrap_or(0);
    request::bound_lines_big_nm(
        base_big,
        farthest,
        bound_lines,
        placed,
        correspondences,
        read.tech.grid(),
    )
}

/// The clusters that the arrays' rule holds, `clustered`, else the decide
/// pass's selection (`array_rule::selected`), of the routing's vias and the
/// cuts drawn before the routing, each where it moves with its row and its
/// frame, but in the single-cut pass (`dry`), its gaps refused past 64 bits
/// where the discovery holds them (`array_rule::gaps_held`); and the orders
/// that the graph leaves open, where the pass is `completing`.
fn orders_opened<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    discovery: &Discovery,
    how: &How<'_>,
) -> Result<Orders, Error> {
    let mut found = Found::of(how.pass());
    if how.clustered.is_none() && !how.dry {
        // The cuts drawn before the routing take part, where they move with
        // their rows and frames, by the objects that hold them.
        let holders = Holders::of(&read.objects, &read.places);
        let before: Vec<(Footprint, Shape)> = read
            .base_shapes
            .iter()
            .filter(|s| read.tech.is_cut(&s.layer))
            .map(|s| {
                let owner = holders.holder(s);
                (assembled.moving(held_rows, owner, s), s.clone())
            })
            .collect();
        let selection = array_rule::selected(
            &mut assembled.constraints,
            &read.graph,
            &mut assembled.order_spaces,
            &assembled.stated_held,
            &assembled.footprints,
            how.choices,
            &before,
        )?;
        found.clusters = Some(selection);
    }
    let clustered = assembled.order_spaces.clustered.clone();
    // The orders that the graph leaves open, by the IR's rule, stated or
    // chosen in the solve with the cuts and the gaps, stated before the
    // accesses' bounds, whose proofs read them; the pass that decides
    // nothing states those that it needn't choose.
    let mut opened = Opened::default();
    let mut ties = Vec::new();
    let mut explained = None;
    if how.completing {
        let pinned = &assembled.constraints.pinned.clone();
        let moving = |owner: &str, shape: &Shape| {
            placing::moving(
                pinned,
                owner,
                shape,
                &held_rows.shape_rows,
                &held_rows.shape_tops,
                &held_rows.rows_at,
                &held_rows.shape_frames,
            )
        };
        let rooms = assembled.pad_sets.rooms();
        let given = Opening {
            request: read.request,
            graph: &read.graph,
            tech: read.tech,
            footprints: &assembled.footprints,
            base_shapes: &read.base_shapes,
            joints: &assembled.joints,
            own_joints: &assembled.own_joints,
            objects: &read.objects,
            places: &read.places,
            moving: &moving,
            kind_pads: &assembled.pad_sets.kind_pads,
            rooms: &rooms,
            room_ways: &assembled.pad_sets.room_ways,
            spaced: &read.spaced,
            clustered: &clustered,
            terminals: &read.terminals,
            checked_pins: Some(&read.checked_pins),
            continued: &read.continued,
            order_spaces: &assembled.order_spaces,
            runs: &read.runs,
            big: discovery.big,
            dry: how.dry,
            joined: how.joined.unwrap_or(&read.joined),
            object_joints: &assembled.object_joints,
            explain: how.explain,
            keep_open: how.keep_open,
        };
        let (taken, order_ties, candidates, rows) =
            opened_orders(&mut assembled.constraints, &given)?;
        opened = taken;
        ties = order_ties;
        found.candidates = Some(candidates);
        explained = rows;
    }
    if let Some(selection) = &found.clusters {
        // The selection's gaps, which the discovery holds in 64 bits, once
        // the orders that read them are stated.
        array_rule::gaps_held(selection)?;
    }
    Ok(Orders {
        clustered,
        opened,
        ties,
        found,
        explained,
    })
}

/// One option of a disjunctive nonrectangular access-lane choice as read before
/// solving: the differences that hold when this lane is selected and the
/// corresponding obstacle bounds (`LandingBound`) carried for the draw pass.
#[derive(Clone, Debug)]
pub(crate) struct ReadLaneOption {
    pub(crate) edges: Vec<Wide>,
    pub(crate) landings: Vec<LandingBound>,
}

/// Disjunctive nonrectangular access-lane choice recorded in [`ReadBounds`] so
/// `decided_bounds` and `Solved.access_bounds` emit only the chosen lane's bounds.
#[derive(Clone, Debug)]
pub(crate) struct ReadLaneChoice {
    pub(crate) access: String,
    pub(crate) options: Vec<ReadLaneOption>,
}

/// The accesses' bounds as a pass read them (`bounds_by_option`): of each
/// access whose cuts the solve doesn't choose (`fixed`, `fixed_choices`), and
/// of each whose cuts it chooses, by each combination of the options of the
/// choices at its landing (`by_pick`, `by_pick_choices`), each with the
/// variables that its obstacle moves with (`graph_rows::landing_bounds`), which
/// a decide pass's decision carries at the options that it took
/// (`decided_bounds`).
#[derive(Default)]
pub(crate) struct ReadBounds {
    pub(crate) fixed: Vec<LandingBound>,
    pub(crate) by_pick: Vec<(Pick, Vec<LandingBound>)>,
    pub(crate) fixed_choices: Vec<ReadLaneChoice>,
    pub(crate) by_pick_choices: Vec<(Pick, ReadLaneChoice)>,
}

fn read_lane_choice(
    lanes: &graph_rows::Lanes,
    choice: &graph_rows::AccessLaneChoice,
) -> ReadLaneChoice {
    ReadLaneChoice {
        access: choice.access.clone(),
        options: choice
            .options
            .iter()
            .map(|opt| ReadLaneOption {
                edges: opt.edges.clone(),
                landings: graph_rows::landing_bounds(lanes, &opt.bounds),
            })
            .collect(),
    }
}

/// Whether `d` holds at `point` under `pinned` and `grid`, matching
/// `Constraints::unpinned` and `Constraints::settle`.
fn wide_holds_at(
    d: &Wide,
    point: &HashMap<&str, i128>,
    pinned: &BTreeMap<String, i64>,
    grid: i64,
) -> bool {
    let (mut a, mut b, mut distance) = (d.before.as_str(), d.after.as_str(), d.distance);
    if let Some(&at) = pinned.get(a) {
        a = "$zero";
        distance += i128::from(at);
    }
    if let Some(&at) = pinned.get(b) {
        b = "$zero";
        distance -= i128::from(at);
    }
    let g = i128::from(grid);
    let units = -floor_div_wide(-distance, g);
    let value = |var: &str| {
        if var == "$zero" {
            Some(0_i128)
        } else {
            point.get(var).copied()
        }
    };
    match (value(a), value(b)) {
        (Some(va), Some(vb)) => vb - va >= units * g,
        _ => false,
    }
}

/// The `LandingBound`s of `choice`'s lane option that holds at `point`.
fn chosen_lane_landings(
    choice: &ReadLaneChoice,
    point: &HashMap<&str, i128>,
    pinned: &BTreeMap<String, i64>,
    grid: i64,
) -> Vec<LandingBound> {
    let selected = choice
        .options
        .iter()
        .find(|opt| {
            opt.edges
                .iter()
                .all(|d| wide_holds_at(d, point, pinned, grid))
        })
        .or_else(|| choice.options.first());
    selected.map_or_else(Vec::new, |opt| opt.landings.clone())
}

/// The accesses' bounds, stated, and of each access whose cuts the solve
/// chooses, by option, as rows of the option, an option that native metal
/// in its lane obstructs ruled out; the bounds that the drawing carries, of
/// each access's first option; and the bounds as read (`ReadBounds`).
pub(crate) fn bounds_by_option<S: Solver + Clone>(
    assembled: &mut Assembled<'_, '_, S>,
    big: i128,
) -> Result<(Vec<AccessBound>, ReadBounds), Error> {
    let fixed_found =
        graph_rows::access_lanes(&assembled.lanes, &mut assembled.constraints, None, None)?;
    for e in &fixed_found.edges {
        add(&mut assembled.constraints, e)?;
    }
    let mut access_bounds = fixed_found.bounds;
    let mut read = ReadBounds {
        fixed: graph_rows::landing_bounds(&assembled.lanes, &access_bounds),
        by_pick: Vec::new(),
        fixed_choices: Vec::new(),
        by_pick_choices: Vec::new(),
    };
    for choice in &fixed_found.choices {
        let options: Vec<Vec<Wide>> = choice.options.iter().map(|o| o.edges.clone()).collect();
        let reason = format!(
            "{}: escape lane on a maximal rectangle of its nonrectangular pin",
            choice.access
        );
        let names = vec![
            choice.access.clone(),
            choice.pin.clone(),
            choice.landing.clone(),
        ];
        let name = format!("access_lane.{}:{}", choice.access.len(), choice.access);
        assembled.constraints.one_of(
            &name,
            Chooses::PinRect,
            &options,
            &reason,
            &names,
            big.max(choice.big),
            None,
        )?;
        read.fixed_choices
            .push(read_lane_choice(&assembled.lanes, choice));
    }
    let access_choice = assembled.access_choice.clone();
    for (name, found) in access_choice.iter() {
        for (i, pick) in site_picks(found, name, true)?.into_iter().enumerate() {
            let pads = &assembled.pad_sets;
            let caps = |node: &str| pads.caps_of_for_lane(node, &pick);
            let bounded = graph_rows::access_lanes(
                &assembled.lanes,
                &mut assembled.constraints,
                Some(&caps),
                Some(name),
            );
            let found_k = match bounded {
                Ok(found) => found,
                // Native metal in the option's lane rules it out.
                Err(graph_rows::Error::Geometry(obstructed)) => {
                    assembled.option_rows.drop(&pick, &obstructed);
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            assembled.option_rows.of(&pick).extend(found_k.edges);
            read.by_pick.push((
                pick.clone(),
                graph_rows::landing_bounds(&assembled.lanes, &found_k.bounds),
            ));
            if i == 0 {
                access_bounds.extend(found_k.bounds);
            }
            let pick_key: String = pick
                .iter()
                .map(|(c, k)| format!("{}:{c}={k}", c.len()))
                .collect::<Vec<_>>()
                .join(".");
            for choice in &found_k.choices {
                assembled.option_rows.pin_choices.push(GuardedPinChoice {
                    pick: pick.clone(),
                    guard: None,
                    name: format!(
                        "access_lane.{}:{}.{pick_key}",
                        choice.access.len(),
                        choice.access
                    ),
                    options: choice.options.iter().map(|o| o.edges.clone()).collect(),
                    reason: format!(
                        "{}: escape lane on a maximal rectangle of its nonrectangular pin",
                        choice.access
                    ),
                    names: vec![
                        choice.access.clone(),
                        choice.pin.clone(),
                        choice.landing.clone(),
                    ],
                });
                read.by_pick_choices
                    .push((pick.clone(), read_lane_choice(&assembled.lanes, choice)));
            }
        }
    }
    Ok((access_bounds, read))
}

/// The draw pass's accesses' bounds: those that the decide pass read,
/// `held`, where the rows as placed stand them (`graph_rows::held_bounds`),
/// stated, each the bound that the decide pass held at the options that it
/// took, so that the draw pass reads none of its own, where its proofs,
/// with the decided orders stated, would prove more native metal clear;
/// the bounds that the drawing carries.
fn held_bounds<S: Solver + Clone>(
    assembled: &mut Assembled<'_, '_, S>,
    held: &[LandingBound],
) -> Result<Vec<AccessBound>, Error> {
    let (edges, bounds) = graph_rows::held_bounds(&assembled.lanes, held)?;
    for e in &edges {
        add(&mut assembled.constraints, e)?;
    }
    Ok(bounds)
}

/// Resolves the active `LandingBound`s from `read` at `chosen` and `point`
/// (including whichever lane option each disjunctive nonrectangular access took).
pub(crate) fn decided_landings(
    read: &ReadBounds,
    chosen: &Ordered<String, usize>,
    point: &HashMap<&str, i128>,
    pinned: &BTreeMap<String, i64>,
    grid: i64,
) -> Vec<LandingBound> {
    let mut landings = read.fixed.clone();
    for choice in &read.fixed_choices {
        landings.extend(chosen_lane_landings(choice, point, pinned, grid));
    }
    for (pick, found) in &read.by_pick {
        if pick
            .iter()
            .all(|(name, k)| chosen.get(name.as_str()) == Some(k))
        {
            landings.extend(found.iter().cloned());
        }
    }
    for (pick, choice) in &read.by_pick_choices {
        if pick
            .iter()
            .all(|(name, k)| chosen.get(name.as_str()) == Some(k))
        {
            landings.extend(chosen_lane_landings(choice, point, pinned, grid));
        }
    }
    landings
}

/// The bounds that a decide pass read before its solve, at the options
/// that it `chosen` (`decided_bounds`), which its decision carries for the
/// draw pass to hold: each access's landing's bounds as it read them
/// (`read`), of an access whose cuts the solve chooses those of the
/// combination of options that it took, and of a disjunctive nonrectangular
/// access those of the lane option that holds at `point`; and each via's rooms
/// of its end pads (`pads`), at the option that it took where the solve chooses
/// the via's cuts, in the vias' order.
pub(crate) fn decided_bounds(
    read: &ReadBounds,
    chosen: &Ordered<String, usize>,
    pads: &graph_footprints::Pads,
    point: &HashMap<&str, i128>,
    pinned: &BTreeMap<String, i64>,
    grid: i64,
) -> DecidedBounds {
    let landings = decided_landings(read, chosen, point, pinned, grid);
    let mut rooms = Vec::new();
    for (via, _) in pads.end_rooms.iter() {
        let shapes = match pads.room_options.get(via.as_str()) {
            Some(options) => {
                let choice = &pads.chosen_of.get(via.as_str()).expect("a via's choice").0;
                &options[*chosen.get(choice.name.as_str()).expect("a chosen option")]
            }
            None => pads.room_shapes.get(via.as_str()).expect("a via's rooms"),
        };
        rooms.extend(shapes.iter().map(|s| (via.clone(), s.clone())));
    }
    DecidedBounds { landings, rooms }
}

/// `difference` stated (`Constraints::add`).
fn add<S: Solver + Clone>(constraints: &mut Constraints<S>, d: &Wide) -> Result<(), Error> {
    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
    Ok(())
}

/// What the one solve decided: the option that it took of each choice, the
/// coordinates, and the accesses' bounds that the drawing carries; the
/// objective's wire length and the reach of the cell's bounded edges at its
/// point, in nm, exact, None where they pass 128 bits (`at_point`); what
/// the pass left it to choose, which a work limit that the proof meets
/// names (`open_choices`), counted before `settle` drops its choices; and
/// in the draw pass, the sides that the decide pass chose among two or
/// more of the pads that their rooms bring near other shapes, which the
/// drawing reports.
pub struct Solved {
    chosen: Ordered<String, usize>,
    coordinates: Vec<(String, i128)>,
    access_bounds: Vec<AccessBound>,
    wire_length: Option<i128>,
    bounded_edges: Option<i128>,
    cell_box: Option<(i128, i128)>,
    open: OpenChoices,
    sides: Vec<SideTaken>,
}

/// The sum of `terms` at `point`, in nm, exact; None where it passes 128
/// bits, which no message holds (`at_point`). A term's variable is the
/// solve's, which its point gives.
pub fn at_point(terms: &Ordered<String, i64>, point: &HashMap<&str, i128>) -> Option<i128> {
    terms.iter().try_fold(0i128, |sum, (name, k)| {
        let value = *point
            .get(name.as_str())
            .unwrap_or_else(|| panic!("the objective's variable {name}, which the solve gives"));
        sum.checked_add(i128::from(*k).checked_mul(value)?)
    })
}

/// The cell's box's height and width at `point`, in nm, exact
/// (`cell_box_at`): its top less its bottom and its right less its left
/// (`CELL_BOX`); None where the point gives no box.
fn cell_box_at(point: &HashMap<&str, i128>) -> Option<(i128, i128)> {
    let at = |name: &str| point.get(name).copied();
    Some((
        at("$box.top")? - at("$box.bottom")?,
        at("$box.right")? - at("$box.left")?,
    ))
}

/// `value`, the drawing's `what` in nm (`held_nm`), as the drawing's
/// message holds it, in 64 bits; refused past them, None too, a value
/// derived from the request that no message holds, as the request's failure
/// where the drawing reports it (decisions/routing.md, "The
/// lowering's requests and its results, ...").
pub fn held_nm(what: &str, value: Option<i128>) -> Result<i64, Error> {
    held_in("drawing", what, value)
}

/// `value`, `whose` `what` in nm, as `held_nm` holds a drawing's, in the
/// 64 bits of `whose` message (`held_in`).
fn held_in(whose: &str, what: &str, value: Option<i128>) -> Result<i64, Error> {
    value.and_then(|v| i64::try_from(v).ok()).ok_or_else(|| {
        Error::Layout(format!(
            "the {whose}'s {what} passes the 64 bits in which its message holds it"
        ))
    })
}

/// The decide pass's levels of the objective at its point `decided`
/// (`decided_levels`): the wire length and the reach of the cell's bounded
/// edges of `constraints`' terms, evaluated as a drawing's are
/// (`at_point`), each refused where it passes the 64 bits in which the
/// decision's message holds it (`held_in`).
fn decided_levels<S: Solver + Clone>(
    constraints: &Constraints<S>,
    decided: &HashMap<String, i128>,
) -> Result<DecidedLevels, Error> {
    let point: HashMap<&str, i128> = decided.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let held = |what: &str, terms: &Ordered<String, i64>| {
        held_in("decision", what, at_point(terms, &point))
    };
    Ok(DecidedLevels {
        wire_length: held("wire length", &constraints.objective)?,
        bounded_edges: held("reach of the cell's bounded edges", &constraints.extent)?,
    })
}

/// The objective's levels at what a pass drew (`objective_at`,
/// decisions/routing.md, "The lowering's objective is
/// lexicographic: ..."): of `how`'s choices at the options that the solve
/// `solved` chose, the connections by one cut, but at the vias that
/// statements of single cuts name, the line ends and the choices other than
/// their preferred options (`via_rows::levels_at`), by the definition that
/// the solve's terms are of; and the cell's box's height and width, the
/// wire length and the reach of the cell's bounded edges at the solve's
/// point; and the rows between each passive row's bound that the solve
/// takes of `rows`, where they stand (`row_places::between_at`), which a
/// drawing request reports of its first request's bounds instead
/// (passes.rs's `drawing`). Each refused where it passes the 64 bits in
/// which the drawing's message holds it.
fn objective_at(
    how: &How<'_>,
    solved: &Solved,
    rows: Option<&lowered_rows::Rows>,
) -> Result<Objective, Error> {
    static NONE: BTreeSet<String> = BTreeSet::new();
    let levels = via_rows::levels_at(
        how.choices,
        &solved.chosen,
        how.single_cuts.unwrap_or(&NONE),
    );
    let (height, width) = match solved.cell_box {
        Some((h, w)) => (Some(h), Some(w)),
        None => (None, None),
    };
    let side = |what: &str, value: Option<i128>| value.map(|v| held_nm(what, Some(v))).transpose();
    Ok(Objective {
        connections_by_one_cut: levels.singles,
        line_ends: levels.line_ends,
        box_height: side("box's height", height)?,
        box_width: side("box's width", width)?,
        wire_length: held_nm("wire length", solved.wire_length)?,
        bounded_edges: held_nm("reach of the cell's bounded edges", solved.bounded_edges)?,
        choices_not_preferred: levels.not_preferred,
        rows_between: rows.map_or_else(Vec::new, |r| row_places::between_at(r, r)),
    })
}

/// `error`, where it is a work limit or the budget run out, with what the
/// pass left its solve to choose (`open`), which its failure names
/// (`Error::Limited`); any other as it is.
fn limited(error: Error, open: impl FnOnce() -> OpenChoices) -> Error {
    match error {
        Error::Metric(metric::Error::WorkLimit(limited) | metric::Error::OutOfBudget(limited)) => {
            Error::Limited {
                limited,
                open: Box::new(open()),
            }
        }
        error => error,
    }
}

/// `n`, a count of what a pass holds, as a record holds it.
fn count(n: usize) -> i64 {
    i64::try_from(n).expect("a count of 64 bits")
}

/// The kind of `item`, an item of an order that the graph leaves open, as
/// the candidates name it (`ItemKind`): one of the graph's `nodes`, by its
/// kind; one of its `segments`; else the object that holds a shape drawn
/// before the routing, which no other names, by its role among `objects`,
/// an object of none where it has none.
fn item_kind(
    nodes: &Ordered<String, Node>,
    segments: &HashSet<&str>,
    objects: &Ordered<String, Object>,
    item: &str,
) -> ItemKind {
    match nodes.get(item).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(_)) => return ItemKind::Pin,
        Some(Kind::Junction(_)) => return ItemKind::Junction,
        Some(Kind::Via(_)) => return ItemKind::Via,
        Some(Kind::Boundary(_)) => return ItemKind::Boundary,
        None => {}
    }
    if segments.contains(item) {
        return ItemKind::Segment;
    }
    match objects.get(item).and_then(|o| o.role) {
        Some(Role::Bound) => ItemKind::Bound,
        Some(Role::Rail) => ItemKind::Rail,
        Some(Role::Metal) => ItemKind::Metal,
        Some(Role::Support) => ItemKind::Support,
        None => ItemKind::Object,
    }
}

/// What a pass leaves its solve to choose (`OpenChoices`), counted from
/// what it holds, by the graph's names. Of `how`'s choices of vias' cuts,
/// those of which the solve keeps more than one option
/// (`decision.options`), in their order. Of the orders that the graph leaves open,
/// the pairs whose relations the solve chooses among (`open_pairs`),
/// grouped by their items' kinds (`item_kind`, `order_kinds`). The gaps
/// between the rows and between the frames that the solve widens, where
/// the pass frees them: every one in the single-cut pass (`dry`), else
/// those that the layout states at least a value. And the choices of the
/// solve's own, `one_of`'s (`choices`) and its rows' (`row_choices`)
/// (`solve_choices`).
fn open_choices(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    how: &How<'_>,
    decision: &via_rows::Decision,
    opened: &Opened,
    choices: &[Choice],
    row_choices: &[Chooses],
) -> OpenChoices {
    let rooms: Vec<String> = how
        .choices
        .iter()
        .filter(|c| {
            decision
                .options
                .get(c.name.as_str())
                .is_some_and(|kept| kept.len() > 1)
        })
        .map(|c| c.name.clone())
        .collect();
    let segments: HashSet<&str> = read
        .graph
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let kind = |i: &str| item_kind(&read.nodes, &segments, &read.objects, i);
    let (pairs, kinds) = open_pairs(
        &opened.choices,
        &opened.held,
        &read.runs,
        &read.places,
        &kind,
    );
    let (mut row_gaps, mut frame_gaps) = (0, 0);
    if let Some(placed) = held_rows.placed
        && !held_rows.free_rows.is_empty()
    {
        let widened = |free: Vec<bool>, every: usize| {
            count(if how.dry {
                every
            } else {
                free.into_iter().filter(|f| *f).count()
            })
        };
        row_gaps = widened(placed.free(), placed.adjacent().len());
        frame_gaps = widened(placed.frames_free(), placed.frames.len().saturating_sub(1));
    }
    OpenChoices {
        rooms,
        order_kinds: order_kinds(&kinds),
        pairs,
        row_gaps,
        frame_gaps,
        ..solve_choices(&decision.sides, choices, row_choices)
    }
}

/// Of `choices`, the orders that the graph leaves open as the solve
/// chooses them (`Opened.choices`), each pair whose relations the solve
/// chooses among, but one that a stated order holds at its side, its other
/// relations barred (`held`, `Opened.held`): its two items as the
/// candidates read them, a straight run of several segments of `runs` by
/// its first, which names the run's footprint, where a relation along the
/// run names its last (`open_orders::facing_end`), the earlier in the
/// graph's order (`places`) first, and how many relations it had; and of
/// each, its items' kinds (`kind`) with its relations, which
/// `order_kinds` groups. The pairs in the graph's order of their items so
/// named, as `choices` stand in the order of their first relation's items,
/// which may name a run's last segment.
#[allow(clippy::type_complexity)]
fn open_pairs(
    choices: &[Vec<(String, SpatialOrder)>],
    held: &[(SpatialOrder, Option<SpatialOrder>)],
    runs: &[Vec<Segment>],
    places: &Places,
    kind: &dyn Fn(&str) -> ItemKind,
) -> (Vec<OpenPair>, Vec<(ItemKind, ItemKind, i64)>) {
    let mut run_of: HashMap<&str, &str> = HashMap::new();
    for run in runs.iter().filter(|r| r.len() > 1) {
        for s in run {
            run_of.insert(s.name.as_str(), run[0].name.as_str());
        }
    }
    let held: Vec<&SpatialOrder> = held.iter().filter_map(|(_, by)| by.as_ref()).collect();
    let mut found = Vec::new();
    for options in choices {
        if options.iter().any(|(_, o)| held.contains(&o)) {
            continue;
        }
        let mut items: Vec<String> = options[0]
            .1
            .items
            .iter()
            .map(|i| {
                run_of
                    .get(i.as_str())
                    .map_or_else(|| i.clone(), |f| f.to_string())
            })
            .collect();
        items.sort_by_cached_key(|i| places.of(i));
        let relations = count(options.len());
        // A candidate's relations are of its two items.
        let kinds = match &items[..] {
            [a, b] => Some((kind(a), kind(b), relations)),
            _ => None,
        };
        let key: Vec<Key> = items.iter().map(|i| places.of(i)).collect();
        found.push((key, OpenPair { items, relations }, kinds));
    }
    // Stable, so that pairs of the same items keep their order.
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let kinds = found.iter().filter_map(|(_, _, k)| *k).collect();
    (found.into_iter().map(|(_, p, _)| p).collect(), kinds)
}

/// The choices of the solve's own that `OpenChoices` counts, each by what
/// it chooses: the pads' sides, those of two sides or more that the cuts'
/// rows choose (`sides`, each pad's binaries by side, `choose_cuts`); and
/// of those that `Constraints` holds, as `one_of`'s (`choices`) or its
/// rows' own (`row_choices`), the frame clearances, the places by a
/// matched group's gates and the latch-up steps, one for each choice,
/// which several rows may share.
fn solve_choices(
    sides: &[(usize, Vec<(usize, String)>)],
    choices: &[Choice],
    row_choices: &[Chooses],
) -> OpenChoices {
    let chosen = |kind: Chooses| {
        count(
            choices
                .iter()
                .map(|c| c.chooses)
                .chain(row_choices.iter().copied())
                .filter(|c| *c == kind)
                .count(),
        )
    };
    let sides = sides.iter().filter(|(_, s)| s.len() > 1).count();
    OpenChoices {
        pad_sides: count(sides),
        frame_sides: chosen(Chooses::FrameSide),
        same_metal: chosen(Chooses::SameMetal),
        latch_up_steps: chosen(Chooses::LatchUpStep),
        pin_rects: chosen(Chooses::PinRect),
        ..OpenChoices::default()
    }
}

/// The option that the solve takes of each of `choices`: where any choice,
/// gap or order is open, or a decide pass has choices, of their every way,
/// the solve under the objective's terms in their order; in a decide pass
/// the lengths' level, the cell's box K times with the wire length, in
/// place of the rows' span (`spans`), which the single-cut pass (`dry`)
/// keeps before the wire length and which then fixes the rows where it put
/// them, with the variables of its own that place them (`own_variables`);
/// and, where a passive row's bound beyond its neighbour is given, the rows
/// between its two rows as near each other as they stand (`between`,
/// `row_places::rows_in_solve`), a level before the lengths, after the
/// rows' span in the single-cut pass;
/// else each choice's one option. A decide pass ends at its solve, which breaks the
/// coordinates' ties too, after the sides', so that its point is final,
/// with what it decided and that point (`Chosen::Decided`, `decided_pass`,
/// `decided_point`); nothing is settled before it. Refused where the rows'
/// span can't be held (`row_places::span_held`).
#[allow(clippy::too_many_arguments)]
fn decide<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    choices: &[CutChoice],
    decision: &via_rows::Decision,
    spans: &[(String, Vec<(String, i64)>)],
    between: &[(String, Vec<(String, i64)>)],
    opened: &Opened,
    order_ties: &[String],
    row_ties: &[String],
    held_rows: &RowsHeld<'_>,
    discovered: (&Clusters, &BTreeSet<Crossing>),
    dry: bool,
    drawing: bool,
    own_variables: &[String],
) -> Result<Chosen, Error> {
    // The rows' span joins the objective here alone, where a pass optimizes
    // it: a build reads its relations, as a room's completion, which
    // `lower` ends before the solve, and takes what the span can't hold.
    if let Some(placed) = placed_in_solve(held_rows) {
        row_places::span_held(placed)?;
    }
    let free_rows = &held_rows.free_rows;
    let first_option = |name: &str| -> usize {
        let (k, _) = decision
            .options
            .get(name)
            .and_then(|options| options.iter().next())
            .expect("a choice's options");
        *k
    };
    let mut chosen: Ordered<String, usize> = Ordered::new();
    for c in choices {
        chosen.insert(c.name.clone(), first_option(&c.name));
    }
    if decision.levels.is_empty()
        && spans.is_empty()
        && opened.choices.is_empty()
        && (choices.is_empty() || drawing)
    {
        return Ok(Chosen::Options(chosen));
    }
    // The open choices first, by the objective's terms in their order, each
    // choice in the graph's order, each row from the bottom up.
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
    if dry {
        // The single-cut pass keeps the rows' span, a level of its own
        // before the wire length, which places the rows whose drawing
        // gives the rooms' targets and chooses nothing that a later pass
        // reads.
        levels.extend(spans.iter().cloned());
    }
    // The rows between a passive row's bound as near each other as they
    // stand, before the lengths, whose wire would otherwise draw the
    // bound's slack between them where a column runs to a passive row:
    // the bound is the passive rows' rule, and their own gaps take what it
    // asks beyond what the rows between need. None where no such bound is
    // given, which leaves every other solve as it was.
    levels.extend(between.iter().cloned());
    if !dry && !constraints.cell_box.is_empty() && own_variables.iter().any(|v| v == "$floor") {
        // A decide pass reads the cell's box in the lengths' level in place
        // of the rows' span (`Constraints::lengths`), and the frames'
        // floor, which only the span held from below, stands at least at
        // the box's bottom, which holds it anchored.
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
    ties.extend(order_ties.iter().cloned());
    ties.extend(row_ties.iter().cloned());
    // The pads' sides after the orders' and the gaps', which leaves them
    // the points that they were broken over: each pad's in the graph's
    // order, its side the first of left, right, below and above that the
    // terms and the ties before allow, its binaries but the first, last
    // first (docs/proposals/done/lowering_objective.md, Decided, 3).
    for (_, sides) in &decision.sides {
        ties.extend(sides.iter().skip(1).rev().map(|(_, b)| b.clone()));
    }
    // A decide pass's solve breaks the coordinates' ties after them, in the
    // graph's order and then by name, as a draw pass broke them, so that its
    // point is the drawing's (docs/proposals/done/lowering_objective.md, "The
    // decide pass decides everything"); the single-cut pass's first solve
    // places the rows alone, its second the rest.
    let solved = constraints.decide(&levels, &preference, &ties, !dry)?;
    let decided: HashMap<String, i128> = solved.iter().cloned().collect();
    for c in choices {
        let options = decision.options.get(&c.name).expect("a choice's options");
        if let Some((k, _)) = options
            .iter()
            .find(|(_, (b, _))| decided.get(b).copied().unwrap_or(0) > 0)
        {
            chosen.insert(c.name.clone(), *k);
        }
    }
    if !dry {
        // The decide pass ends here: the draw pass draws its point on the
        // rows where it put them, which the lowering's caller places again
        // where it moved them, each choice as decided, the arrays' rule
        // holding its selection.
        let levels = decided_levels(constraints, &decided)?;
        let mut found = decided_pass(chosen, &decided, levels, opened, held_rows, discovered)?;
        found.point = decided_point(constraints, &solved, free_rows, own_variables);
        return Ok(Chosen::Decided(Box::new(found), decided));
    }
    // The single-cut pass solves the rest with the rows fixed where they
    // stand.
    let why = "the row as the solve placed it";
    let fixed: Vec<&String> = free_rows.iter().chain(own_variables).collect();
    let at = |name: &str| *decided.get(name).expect("a fixed variable's value");
    let mut held: Vec<Wide> = fixed
        .iter()
        .map(|name| Wide::new("$zero", name, at(name), why, &[]))
        .collect();
    held.extend(
        fixed
            .iter()
            .map(|name| Wide::new(name, "$zero", -at(name), why, &[])),
    );
    constraints.release(&[], &[], &held)?;
    Ok(Chosen::Options(chosen))
}

/// The decide pass's point as its decision carries it (`decided_point`):
/// of `solved`, its solve's point, the value of each coordinate, in nm, by
/// its variable's name, in the variables' order, but the origin's, the
/// choices' binaries and the solve's own variables, which the coordinates
/// determine (`Constraints.auxiliary`, `Constraints.slack`), and the rows'
/// and the frames' offsets that it
/// frees (`free_rows`) and the variables of the rows' span
/// (`own_variables`), which the decision's offsets and gaps give. The draw
/// pass draws it, a coordinate of its model that it lacks a fault
/// (`Constraints::check`).
fn decided_point<S: Solver + Clone>(
    constraints: &Constraints<S>,
    solved: &[(String, i128)],
    free_rows: &[String],
    own_variables: &[String],
) -> Ordered<String, i64> {
    let mut point = Ordered::new();
    for (name, value) in solved {
        let rows = free_rows.contains(name) || own_variables.contains(name);
        if name == "$zero"
            || metric::binary(name)
            || constraints.auxiliary.contains(name)
            || constraints.slack.contains(name)
            || rows
        {
            continue;
        }
        // A solve's value, which the metric's 64 bits hold.
        point.insert(
            name.clone(),
            i64::try_from(*value).expect("a solve's value"),
        );
    }
    point
}

/// What the solve chose (`decide`'s outcome): each choice's option, or, in
/// a decide pass, what it decided, which ends it, with its point, each
/// variable's value, of which the sides that it took are read
/// (`sides_decided`).
enum Chosen {
    Options(Ordered<String, usize>),
    Decided(Box<Decided>, HashMap<String, i128>),
}

/// What a decide pass decided: each choice's option; the offsets that its
/// point gives the rows and the frames whose variables are free, by the
/// row's and the frame's name; the gaps between the rows there, top to
/// bottom, and between frames side by side, left to right, or None where it
/// put every row and frame where it stands; the orders that it took of
/// those that the picture leaves open; its levels of the objective at its
/// point, the wire length and the reach of the cell's bounded edges; the
/// bounds that it read before its solve, at the options that it took,
/// which the draw pass holds (`decided_bounds`); what it found in the
/// discovery problem: the vias that the arrays' rule holds apart, its
/// selection, the shapes that cross a matched band, and what `lower` gives
/// it; the sides that its solve took, which the draw pass holds
/// (`sides_decided`); and its point, which the draw pass draws
/// (`decided_point`).
pub struct Decided {
    pub chosen: Ordered<String, usize>,
    pub row_offsets: Ordered<String, i128>,
    pub frame_offsets: Ordered<String, i128>,
    pub gaps: Option<Vec<i64>>,
    pub orders: Vec<SpatialOrder>,
    pub apart: Vec<i64>,
    pub levels: DecidedLevels,
    pub bounds: DecidedBounds,
    pub clusters: Clusters,
    pub crossings: BTreeSet<Crossing>,
    pub found: Found,
    pub sides: Vec<SideDecided>,
    pub point: Ordered<String, i64>,
}

/// What a decide pass decided: `chosen`, each choice's option; the offsets
/// that `decided`, its point, gives the rows and the frames of `held_rows`'
/// free variables, by the row's and the frame's name, in their order; the
/// gaps between the rows there, refused past the 64 bits in which the
/// decision holds them (`row_places::gaps_at`, `frame_gaps_at`); the orders
/// that it took; its `levels` of the objective at its point; and what it
/// found in the discovery problem (`discovered`).
fn decided_pass(
    chosen: Ordered<String, usize>,
    decided: &HashMap<String, i128>,
    levels: DecidedLevels,
    opened: &Opened,
    held_rows: &RowsHeld<'_>,
    discovered: (&Clusters, &BTreeSet<Crossing>),
) -> Result<Decided, Error> {
    let (mut gaps, mut apart) = (None, Vec::new());
    if let Some(placed) = held_rows.placed
        && !held_rows.free_rows.is_empty()
    {
        if placed.frames.is_empty() {
            gaps = row_places::gaps_at(placed, &held_rows.row_names, &held_rows.rows_at, decided)?;
        } else if let Some((found, between)) = row_places::frame_gaps_at(placed, decided)? {
            (gaps, apart) = (Some(found), between);
        }
    }
    // The decision names the client's rows and frames; their offsets'
    // variables are the lowering's own. `held_rows` registers each free
    // row's and frame's variable in the constraints, and a successful solve
    // gives a coordinate for each registered variable.
    let free: HashSet<&str> = held_rows.free_rows.iter().map(String::as_str).collect();
    let at = |variable: &str| -> i128 {
        *decided
            .get(variable)
            .unwrap_or_else(|| panic!("the decide pass omits row or frame variable {variable}"))
    };
    let (mut row_offsets, mut frame_offsets) = (Ordered::new(), Ordered::new());
    for r in held_rows.placed.iter().flat_map(|p| &p.rows) {
        let variable = format!("$row.{}", r.name);
        if free.contains(variable.as_str()) {
            row_offsets.insert(r.name.clone(), at(&variable));
        }
    }
    for f in held_rows.placed.iter().flat_map(|p| &p.frames) {
        let variable = format!("$frame.{}", f.name);
        if free.contains(variable.as_str()) {
            frame_offsets.insert(f.name.clone(), at(&variable));
        }
    }
    Ok(Decided {
        chosen,
        row_offsets,
        frame_offsets,
        gaps,
        orders: opened.chosen(decided),
        apart,
        levels,
        bounds: DecidedBounds::default(),
        clusters: discovered.0.clone(),
        crossings: discovered.1.clone(),
        found: Found::of(Pass::Decide),
        sides: Vec::new(),
        point: Ordered::new(),
    })
}

/// The one solve: in the decide pass, the pads that a room brings near
/// other shapes, with the sides that each may take, found in the discovery
/// problem, before any bound that a statement gives (`near_pairs`); what
/// joins it after the discovery (`row_places::later`), the accesses'
/// bounds (`bounds_by_option`), in the draw pass those that the decide
/// pass read (`held_bounds`), the sides that the layout states, and in the
/// draw pass those that the decide pass took (`held_sides`), the choices as
/// rows of the solve (`choose_cuts`), each near pair's side among them but
/// where a statement holds it, and the solve under the objective
/// (`decide`), or in the draw pass the decide pass's point, checked against
/// every row, solving nothing (`Constraints::check`), then the coordinates,
/// settled. A decide pass ends at its
/// solve, with what it decided, the bounds that it read
/// (`decided_bounds`) and the sides that it took (`sides_decided`). The
/// draw pass chooses no side: a pad that its chosen way brings near a shape
/// that no side holds it apart from is a fault, and it reports the sides
/// that the decide pass chose among two or more. A work limit or the
/// budget that `decide` or the solve meets names what the pass left it
/// (`limited`, `open_choices`), and so will the proof's, which `Solved`
/// carries for it.
fn solved<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    discovery: &Discovery,
    orders: &Orders,
    how: &How<'_>,
) -> Result<Result<Solved, Box<Decided>>, Error> {
    let InSolve {
        spans,
        between,
        ties,
        own,
    } = &discovery.in_solve;
    // The shapes drawn before the routing as the sides read them, where a
    // statement, a decided side or a choice reads them.
    let stating = !how.dry && (stating_sides(read) || !how.sides.is_empty());
    let base = if stating || !how.choices.is_empty() {
        base_footprints(read, held_rows, assembled)
    } else {
        Vec::new()
    };
    // The decide pass's pads that a room brings near other shapes, each with
    // the sides that it may take, in the discovery problem: each via's pads
    // at every room, whatever statements give it, before the bounds that
    // statements give, of gaps, of sides and, as the choices' rows, of
    // rooms, so that a statement bars a side in the solve alone and pinning
    // a choice leaves every pad the sides that it had
    // (docs/proposals/done/lowering_objective.md, "One derivation").
    let deciding = !how.dry && !how.drawing;
    let mut near = if deciding {
        let found = near_pairs(read, assembled, &base, how.choices, &orders.clustered)?;
        let spaces = sides::Spaces {
            tech: read.tech,
            spaced: &read.spaced,
            clustered: &orders.clustered,
            widths: &assembled.order_spaces.widths,
        };
        sides::without_dominated(
            found,
            &assembled.footprints,
            &orders.opened.choice_bounds,
            &assembled.constraints.pinned,
            &spaces,
            &assembled.pad_sets.kind_pads,
        )?
    } else {
        Vec::new()
    };
    // The gaps' bounds that statements give, so that a pinned gap proves
    // no pair apart that the solve takes an order for with it open.
    row_places::later(
        &mut assembled.constraints,
        read.tech,
        placed_in_solve(held_rows),
        &held_rows.row_names,
        discovery.big,
        how.dry,
    )?;
    // The draw pass holds the bounds that the decide pass read; any other
    // pass reads its own.
    let (access_bounds, read_bounds) = match how.bounds {
        Some(held) => (held_bounds(assembled, &held.landings)?, None),
        None => {
            let (bounds, read) = bounds_by_option(assembled, discovery.big)?;
            (bounds, Some(read))
        }
    };
    // The sides that the layout states, in the passes that choose the
    // vias' rooms, and in the draw pass those that the decide pass took,
    // each in place of the choice of that side.
    if stating {
        let held = held_sides(read, assembled, &base, &orders.clustered, how.sides)?;
        for pair in &mut near {
            let (place, _) = side_key(read, assembled, &base, pair)?;
            pair.stated = held.contains(&key_of(pair, place));
        }
    }
    // The draw pass's own pads near other shapes, on the rows as placed and
    // with every side held, which it chooses no side of.
    let drawn_near = if how.drawing {
        near_pairs(read, assembled, &base, how.choices, &orders.clustered)?
    } else {
        Vec::new()
    };
    let decision = choose_cuts(
        &mut assembled.constraints,
        &read.graph,
        how.choices,
        &assembled.option_rows,
        &assembled.pad_sets.edge_vars,
        &near,
        discovery.big,
    )?;
    // What the pass leaves its solve to choose, which a work limit or the
    // budget that the solve meets names, and the proof's, after `settle`
    // drops the choices.
    let open = |constraints: &Constraints<S>| {
        open_choices(
            read,
            held_rows,
            how,
            &decision,
            &orders.opened,
            &constraints.choices,
            &constraints.row_choices,
        )
    };
    let chosen = match decide(
        &mut assembled.constraints,
        how.choices,
        &decision,
        spans,
        between,
        &orders.opened,
        &orders.ties,
        ties,
        held_rows,
        (&orders.clustered, &discovery.kept.crossed),
        how.dry,
        how.drawing,
        own,
    )
    .map_err(|error| limited(error, || open(&assembled.constraints)))?
    {
        Chosen::Options(chosen) => chosen,
        Chosen::Decided(mut decided, point) => {
            let point: HashMap<&str, i128> = point.iter().map(|(n, v)| (n.as_str(), *v)).collect();
            if let Some(read) = &read_bounds {
                decided.bounds = decided_bounds(
                    read,
                    &decided.chosen,
                    &assembled.pad_sets,
                    &point,
                    &assembled.constraints.pinned,
                    assembled.constraints.grid,
                );
            }
            // The sides that the solve took, which the draw pass holds, so
            // that each is chosen once.
            decided.sides = sides_decided(
                read,
                assembled,
                &base,
                &orders.clustered,
                (&near, &decision.sides),
                &point,
            )?;
            return Ok(Err(decided));
        }
    };
    // A pad that the draw pass's chosen way brings near a shape, which no
    // side that the decision or a statement holds keeps apart from it: the
    // decide pass, whose discovery problem holds every row of the draw
    // pass's but those of placing the rows again, found no side of it.
    for pair in &drawn_near {
        // The via's last choice, where more than one names it; each near
        // pair's via is a choice's (`near_sides`).
        let c = how
            .choices
            .iter()
            .rev()
            .find(|c| c.members.iter().any(|(v, _)| *v == pair.via))
            .unwrap_or_else(|| panic!("nearby via {} has no cut choice", pair.via));
        let k = *chosen.get(c.name.as_str()).expect("a chosen option");
        if pair.ways.contains(&way(&c.options[k])) {
            return Err(Error::Metric(metric::Error::Fault(format!(
                "{}, on the rows as placed, where no side that the decision or a statement \
                 holds keeps it apart: the draw pass chooses no side, and the decide pass took \
                 none of it, a fault of the lowering's model, not of the request",
                pair.why
            ))));
        }
    }
    let open = open(&assembled.constraints);
    // The draw pass draws the decide pass's point, checked against every
    // row of its model, a row that it breaks a fault that names it: it
    // minimises nothing, breaks no tie and calls no solver
    // (`Constraints::check`). The single-cut pass solves the rest with the
    // rows fixed, by the wire length, and a decide pass where nothing is
    // open draws its own, by the lengths' level.
    let solution = if how.drawing {
        let point = how.point.expect("a draw pass's decided point");
        assembled.constraints.check(point).map_err(Error::from)?
    } else if how.dry {
        assembled
            .constraints
            .solve()
            .map_err(|error| limited(Error::from(error), || open.clone()))?
    } else {
        assembled
            .constraints
            .solve_lengths()
            .map_err(|error| limited(Error::from(error), || open.clone()))?
    };
    // The objective's levels of the coordinates, at its point, which a
    // drawing reports.
    let point: HashMap<&str, i128> = solution.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let access_bounds = match &read_bounds {
        Some(read) if !read.fixed_choices.is_empty() || !read.by_pick_choices.is_empty() => {
            decided_landings(
                read,
                &chosen,
                &point,
                &assembled.constraints.pinned,
                assembled.constraints.grid,
            )
            .into_iter()
            .map(|l| l.bound)
            .collect()
        }
        _ => access_bounds,
    };
    let wire_length = at_point(&assembled.constraints.objective, &point);
    let bounded_edges = at_point(&assembled.constraints.extent, &point);
    // The cell's box at the point, the decided point that the drawing
    // request checked, or the solve's; none where the pass has no box.
    let cell_box = if assembled.constraints.cell_box.is_empty() {
        None
    } else {
        cell_box_at(&point)
    };
    // The sides that the decide pass chose among two or more, each key
    // once, which the drawing reports.
    let sides = how
        .sides
        .iter()
        .filter(|d| d.open)
        .map(|d| d.side.clone())
        .collect();
    let coordinates = assembled.constraints.settle(&solution)?;
    Ok(Ok(Solved {
        chosen,
        coordinates,
        access_bounds,
        wire_length,
        bounded_edges,
        cell_box,
        open,
        sides,
    }))
}

/// The shapes drawn before the routing as the pads' sides read them
/// (`base_footprints`), each moving with its row and joining what stands
/// at its pins, owned by the native object that holds it, `UNHELD` where
/// none does, with the shape.
fn base_footprints<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &Assembled<'_, '_, S>,
) -> Vec<(Footprint, Shape)> {
    let holders = Holders::of(&read.objects, &read.places);
    read.base_shapes
        .iter()
        .zip(&assembled.joints)
        .map(|(s, j)| {
            let owner = holders.holder(s);
            let mut f = assembled.moving(held_rows, owner, s);
            f.joins = j.clone();
            (f, s.clone())
        })
        .collect()
}

/// The pads of the vias of `choices` that a room brings near other shapes
/// (`sides::near_sides`), of the footprints and the shapes drawn before the
/// routing (`base`), in the graph's order: by the pad's via, its layer, and
/// the shape that it comes near.
fn near_pairs<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    base: &[(Footprint, Shape)],
    choices: &[CutChoice],
    clustered: &Clusters,
) -> Result<Vec<NearPair>, Error> {
    if choices.is_empty() {
        return Ok(Vec::new());
    }
    // The graph's pins' sources, which the proof reads.
    let sources = proofs::pin_sources(&read.graph);
    let holding = proofs::holding(
        read.request,
        &read.graph,
        &read.terminals,
        &sources,
        &read.continued,
    );
    let pieces = proofs::pin_pieces_with_regions(
        &read.terminals,
        Some(&read.checked_pins),
        &read.base_shapes,
        &[],
    )
    .0;
    let rail_sides = proofs::rail_sides(
        read.request,
        &read.graph,
        &read.runs,
        &read.terminals,
        &sources,
        read.tech,
    );
    let widths = assembled.order_spaces.widths.clone();
    let given = sides::Near {
        tech: read.tech,
        ways: &assembled.pad_sets.kind_pads,
        spaced: &read.spaced,
        clustered,
        continued: &read.continued_runs,
        sources: &sources,
        holding: &holding,
        pieces: &pieces,
        rail_sides: &rail_sides,
        widths: &widths,
    };
    let mut found = sides::near_sides(
        &mut assembled.constraints,
        &assembled.footprints,
        base,
        &given,
    )?;
    // In the graph's order: by the pad's via, its layer, and the shape that
    // it comes near.
    found.sort_by_key(|pair| {
        (
            read.places.of(&pair.via),
            read.places.layer(&pair.layer),
            read.places.shape(
                pair.other.as_ref().expect("the shape near"),
                pair.base.as_ref(),
            ),
        )
    });
    Ok(found)
}

/// The pads of `via` on `layer`, of the footprints (`pads_of`): its one
/// pad there, or, where a pass holds its room at one way, the room's cuts
/// on a cut layer.
fn pads_of<'f>(footprints: &'f [Footprint], via: &str, layer: &str) -> Vec<&'f Footprint> {
    footprints
        .iter()
        .filter(|f| f.owner == via && f.layer == layer)
        .collect()
}

/// The shapes of the routed item `other`, a node's or a straight run's,
/// whose one footprint its first segment owns, of the footprints, on
/// `layer` or on one that the rules keep a space from it (`routed_shapes`).
fn routed_shapes<'f>(
    tech: &Tech,
    footprints: &'f [Footprint],
    layer: &str,
    other: &str,
) -> Result<Vec<&'f Footprint>, Error> {
    let mut found = Vec::new();
    for f in footprints.iter().filter(|f| f.object() == other) {
        if sides::spaced_from(tech, layer, &f.layer)? {
            found.push(f);
        }
    }
    Ok(found)
}

/// The shapes drawn before the routing that `other` holds, as a native
/// object or as `UNHELD`, of `base`, on `layer` or on one that the rules
/// keep a space from it, in the order by which a side names one by its
/// place (`held_shapes`): row by row, by the place of the native row that
/// draws the shape among `rows`' rows (`Rows::owners`), in the request's
/// order, frame by frame and each frame's from the top, and then those
/// that no row draws; among one row's, or among those that none draws, by
/// their rectangles' left, bottom and right edges, then their layers; and
/// shapes alike in all of those in `base`'s order, the request's. No
/// offsets of the rows and the frames change that order, in any pass or
/// request of a layout, nor where a layout states the side back with its
/// gaps pinned: a row's own shapes move as one, up with the row and across
/// with its frame, and of what the rows' placement draws again as it moves
/// the rows apart and gives a row (rows/native/tap_rows.rs's `placed_rings`), a
/// guard ring's pieces on a conductor layer are one per column for each
/// row, at the column's left and right edges and the row's bottom, whose
/// tops alone stretch, which the order leaves out, and which the placement
/// lists in the same order wherever the rows stand; a ring's contacts,
/// whose count changes, are on no layer that a via's pads keep a space
/// from, as a via's layers are metals, its pads on them and on the cuts
/// between them. A sort of all of an item's shapes by their rectangles
/// would let a row's shape pass one that no row moves, and one of the top
/// edges, a ring's stretching piece pass another of its row's.
fn held_shapes<'f>(
    tech: &Tech,
    base: &'f [(Footprint, Shape)],
    rows: Option<&Rows>,
    layer: &str,
    other: &str,
) -> Result<Vec<&'f Footprint>, Error> {
    let row_place = |s: &Shape| -> usize {
        rows.map_or(0, |rows| {
            rows.owners
                .get(s)
                .and_then(|name| rows.rows.iter().position(|r| r.name == *name))
                .unwrap_or(rows.rows.len())
        })
    };
    let mut found: Vec<(usize, usize, &(Footprint, Shape))> = Vec::new();
    for (i, b) in base
        .iter()
        .enumerate()
        .filter(|(_, (f, _))| f.owner == other)
    {
        if sides::spaced_from(tech, layer, &b.0.layer)? {
            found.push((row_place(&b.1), i, b));
        }
    }
    found.sort_by(|(k, i, (_, a)), (l, j, (_, b))| {
        (k, a.rect.x0, a.rect.y0, a.rect.x1, &a.layer, i)
            .cmp(&(l, b.rect.x0, b.rect.y0, b.rect.x1, &b.layer, j))
    });
    Ok(found.into_iter().map(|(_, _, (f, _))| f).collect())
}

/// Whether the layout states a side (`stating_sides`).
fn stating_sides(read: &Read<'_>) -> bool {
    read.request
        .stated
        .iter()
        .any(|s| matches!(s, Stated::Sided(_)))
}

/// A side's key, as a statement and a report name it: its via, its pads'
/// layer, its item and, of an object's, or `UNHELD`'s, several shapes
/// drawn before the routing there, the shape's place among them, None
/// where it holds one or the item is routed.
type SideKey = (String, String, String, Option<usize>);

/// A key's shapes, each with whether it is drawn before the routing
/// (`side_key`).
type KeyShapes<'f> = Vec<(&'f Footprint, bool)>;

/// A near pair's binaries by side, by the pair's place among the pairs
/// (`via_rows::Decision.sides`).
type PairSides = (usize, Vec<(usize, String)>);

/// The sides that the layout states of the pads of this graph's vias, and
/// in the draw pass those that the decision carries (`decided`), which
/// hold a pad apart where the decide pass took its side (`held_sides`),
/// each held in the solve in place of the choice of that side, whether the
/// via's room brings a pad near or not (`sides::stated`), by the space
/// that the choice keeps: each of the via's pads on the layer apart from
/// the item's shapes there, a routed item's each, and of an object's, or
/// `UNHELD`'s, shapes drawn before the routing (`held_shapes`) the one at
/// the statement's place among them, where it holds several, else its one;
/// with the keys that they hold (`SideKey`). A statement whose via the
/// graph doesn't hold is another lowering's, which `Layout.finish` refuses
/// where none holds it; a decided side's via the drawing request has
/// checked (`passes::sides_checked`). Refused, a LayoutError, in the
/// statements' order and then the decision's: a via that is another node
/// than a via; an item that is no node, segment or native object of the
/// routing nor `UNHELD`; a segment of a straight run of several but its
/// first, which names the run's one footprint; a place of a routed item's
/// shape; a via with no pad on the layer; an item with no shape there nor
/// on a layer that the rules keep a space from it; of several shapes, none
/// named, or a place past them; and a side of the same via, layer and
/// shape stated or decided otherwise, which the way back from a message
/// doesn't refuse.
fn held_sides<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    base: &[(Footprint, Shape)],
    clustered: &Clusters,
    decided: &[SideDecided],
) -> Result<HashSet<SideKey>, Error> {
    // Each side with why it is held: a statement's own words, or the
    // decision's.
    let mut stated: Vec<(Sided, String)> = read
        .request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Sided(side) => Some((side.clone(), side.to_string())),
            _ => None,
        })
        .collect();
    stated.extend(decided.iter().map(|d| {
        let side = Sided {
            via: d.side.via.clone(),
            other: d.side.other.clone(),
            relation: d.side.relation,
            layer: d.side.layer.clone(),
            shape: d.side.shape,
        };
        let why = format!("the decision's side, {side}");
        (side, why)
    }));
    if stated.is_empty() {
        return Ok(HashSet::new());
    }
    let nodes: HashMap<&str, &Node> = read
        .graph
        .nodes
        .iter()
        .map(|n| (proofs::name(n), n))
        .collect();
    let segments: HashSet<&str> = read
        .graph
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    // Each segment of a straight run of several but its first, with the
    // run.
    let mut later: HashMap<&str, &Vec<Segment>> = HashMap::new();
    for run in read.runs.iter().filter(|run| run.len() > 1) {
        for s in &run[1..] {
            later.insert(s.name.as_str(), run);
        }
    }
    let tech = read.tech;
    let rows = read.request.placed.native_rows.as_ref();
    let widths = assembled.order_spaces.widths.clone();
    let spaces = sides::Spaces {
        tech,
        spaced: &read.spaced,
        clustered,
        widths: &widths,
    };
    // Each side by its key, with the words of the first that held it.
    let mut seen: HashMap<SideKey, (statements::Relation, &str)> = HashMap::new();
    let mut held = Vec::new();
    for (side, why) in &stated {
        let Some(node) = nodes.get(side.via.as_str()) else {
            continue;
        };
        if !matches!(node.kind, Some(Kind::Via(_))) {
            return Err(Error::Layout(format!(
                "{why}: {} is no via of the routing",
                side.via
            )));
        }
        let other = side.other.as_str();
        let routed = nodes.contains_key(other) || segments.contains(other);
        if !routed && read.objects.get(other).is_none() && other != UNHELD {
            return Err(Error::Layout(format!(
                "{why}: {other} is no node, segment or native object of the routing"
            )));
        }
        if let Some(run) = later.get(other) {
            let names: Vec<&str> = run.iter().map(|s| s.name.as_str()).collect();
            return Err(Error::Layout(format!(
                "{why}: {other} is a segment of the straight run of {}, which its \
                 first, {}, names",
                names.join(", "),
                names[0]
            )));
        }
        if routed && side.shape.is_some() {
            return Err(Error::Layout(format!(
                "{why}: {other} is a node or a segment of the routing, whose shapes no \
                 place names; a place names one of the shapes drawn before the routing \
                 that a native object or \"{UNHELD}\" holds"
            )));
        }
        let pads = pads_of(&assembled.footprints, &side.via, &side.layer);
        if pads.is_empty() {
            return Err(Error::Layout(format!(
                "{why}: {} has no pad on {}",
                side.via, side.layer
            )));
        }
        let found = if routed {
            routed_shapes(tech, &assembled.footprints, &side.layer, other)?
        } else {
            held_shapes(tech, base, rows, &side.layer, other)?
        };
        if found.is_empty() {
            return Err(Error::Layout(format!(
                "{why}: {other} has no shape on {}, nor on a layer that the rules keep a \
                 space from it",
                side.layer
            )));
        }
        let (place, shapes) = if routed {
            (None, found)
        } else {
            let place = match side.shape {
                None if found.len() > 1 => {
                    return Err(Error::Layout(format!(
                        "{why}: {other} holds {} shapes on {}, or on a layer that the rules \
                         keep a space from it: name one by its place among them, shape=0 \
                         to {}, row by row, the layout's rows in turn and then the shapes \
                         that no row draws, each by their rectangles' left edges, then their \
                         bottom and right edges",
                        found.len(),
                        side.layer,
                        found.len() - 1
                    )));
                }
                None => 0,
                Some(k) => match usize::try_from(k).ok().filter(|k| *k < found.len()) {
                    Some(k) => k,
                    None => {
                        return Err(Error::Layout(format!(
                            "{why}: {other} holds {} shape{} on {}, or on a layer that the \
                             rules keep a space from it, at places 0 to {}",
                            found.len(),
                            if found.len() == 1 { "" } else { "s" },
                            side.layer,
                            found.len() - 1
                        )));
                    }
                },
            };
            ((found.len() > 1).then_some(place), vec![found[place]])
        };
        let key = (
            side.via.clone(),
            side.layer.clone(),
            other.to_string(),
            place,
        );
        if let Some((relation, first)) = seen.get(&key) {
            if *relation != side.relation {
                return Err(Error::Layout(format!(
                    "{why}: the side is stated already, by {first}"
                )));
            }
            continue;
        }
        seen.insert(key, (side.relation, why.as_str()));
        let shapes: Vec<(&Footprint, bool)> = shapes.into_iter().map(|f| (f, !routed)).collect();
        held.extend(sides::stated(side.relation, why, &pads, &shapes, &spaces)?);
    }
    for d in &held {
        add(&mut assembled.constraints, d)?;
    }
    Ok(seen.into_keys().collect())
}

/// The key of the side of `pair`'s pad, as a statement of the side names
/// it (`side_key`): of an object's, or `UNHELD`'s, several shapes drawn
/// before the routing on the pad's layer, the shape's place among them
/// (`held_shapes`), None where it holds one there or the item is routed;
/// with the key's shapes, the one shape drawn before the routing or a
/// routed item's each, each with whether it is drawn before the routing.
fn side_key<'f, S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &'f Assembled<'_, '_, S>,
    base: &'f [(Footprint, Shape)],
    pair: &NearPair,
) -> Result<(Option<usize>, KeyShapes<'f>), Error> {
    let tech = read.tech;
    let q = pair
        .other
        .as_ref()
        .expect("the shape that a near pair's pad comes near");
    if pair.base.is_some() {
        let rows = read.request.placed.native_rows.as_ref();
        let held = held_shapes(tech, base, rows, &pair.layer, &q.owner)?;
        let k = held
            .iter()
            .position(|f| *f == q)
            .expect("a near shape among those that its holder holds");
        Ok(((held.len() > 1).then_some(k), vec![(held[k], true)]))
    } else {
        let routed = routed_shapes(tech, &assembled.footprints, &pair.layer, q.object())?;
        Ok((None, routed.into_iter().map(|f| (f, false)).collect()))
    }
}

/// `pair`'s key (`SideKey`), the shape's `place` as `side_key` gives it.
fn key_of(pair: &NearPair, place: Option<usize>) -> SideKey {
    let other = pair
        .other
        .as_ref()
        .expect("the shape that a near pair's pad comes near");
    (
        pair.via.clone(),
        pair.layer.clone(),
        other.object().to_string(),
        place,
    )
}

/// The sides that the decide pass's solve took, at `point`, its
/// coordinates (`sides_decided`): of each of `near`'s pads whose choice of
/// its side `binaries` holds (`via_rows::Decision.sides`, each pad by its
/// place in `near`, with the binaries of the sides that the discovery
/// problem left it), where the solve took a way that brings it near, so
/// that one of them is 1, each key once, in `near`'s order, the graph's, as
/// a statement of the side names it (`side_key`), with the first side of
/// the four that every pad of the via on the layer stands on of the key's
/// shapes, the one shape drawn before the routing or a routed item's each,
/// which a statement holds apart (`sides::key_relation`): the pad's own
/// binary's side, where the via has one pad there and the key one shape, as
/// the ties take each pad's first side that the terms before allow. A via's
/// several pads on one layer, and a routed item's several shapes, are a
/// via's cuts, which stand a cut's space apart, closer than a shape and two
/// spaces, so that no shape stands between two of them and every pad of a
/// key stands on one side of every shape of it; where none would, the side
/// that the point holds of the first pair that the key holds
/// (`sides::side_at`). Each is open where the solve chose it among two
/// sides or more of any pad of its key; the draw pass holds them all, and
/// the drawing reports those that are open: one that the differences left
/// one side is no choice, which a decide pass is left again.
fn sides_decided<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &Assembled<'_, '_, S>,
    base: &[(Footprint, Shape)],
    clustered: &Clusters,
    (near, binaries): (&[NearPair], &[PairSides]),
    point: &HashMap<&str, i128>,
) -> Result<Vec<SideDecided>, Error> {
    let spaces = sides::Spaces {
        tech: read.tech,
        spaced: &read.spaced,
        clustered,
        widths: &assembled.order_spaces.widths,
    };
    let mut keys: HashMap<SideKey, usize> = HashMap::new();
    let mut found: Vec<SideDecided> = Vec::new();
    for (i, sides) in binaries {
        let taken = sides
            .iter()
            .any(|(_, b)| point.get(b.as_str()).is_some_and(|v| *v > 0));
        if !taken {
            continue;
        }
        let pair = &near[*i];
        let open = sides.len() > 1;
        let (place, shapes) = side_key(read, assembled, base, pair)?;
        let key = key_of(pair, place);
        if let Some(&k) = keys.get(&key) {
            found[k].open |= open;
            continue;
        }
        let pads = pads_of(&assembled.footprints, &pair.via, &pair.layer);
        let relation = match sides::key_relation(&pads, &shapes, point, &spaces)? {
            Some(relation) => relation,
            None => sides::side_at(pair, point).ok_or_else(|| {
                Error::Metric(metric::Error::Fault(format!(
                    "the metric solve's point stands on no side of {}, though it meets every \
                     row: a fault of the solver, not contradictory geometry",
                    pair.why
                )))
            })?,
        };
        let (via, layer, other, _) = key.clone();
        keys.insert(key, found.len());
        found.push(SideDecided {
            side: SideTaken {
                via,
                layer,
                other,
                relation,
                shape: place.map(|k| i64::try_from(k).expect("a place among a request's shapes")),
            },
            open,
        });
    }
    Ok(found)
}

/// What a lowering gave: its constraints, where it builds only (`Built`);
/// where it draws nothing (`dry`), what it would draw and what it found in
/// its discovery problem (`Dried`, `FirstPass`); in a decide pass, what it
/// decided (`Decided`); or what it drew (`Drawn`); or, where a proof asks
/// for a pair's rows (`How.explain`), that pair with them, None where the
/// completion didn't rule it out (`Explained`).
pub enum Lowered<S: Solver + Clone> {
    Built(Box<Built<S>>),
    Dried(Box<(FirstPass, Found)>),
    Decided(Box<Decided>),
    Drawn(Box<Drawn>),
    Explained(Option<RuledOut>),
}

/// What moves of a request's shapes drawn before the routing, pins and
/// objects with the rows, where the single-cut pass moves the rows and the
/// frames by `moved`, by their variables: across with its frame, up with
/// its row.
fn moves(
    moved: &HashMap<String, i128>,
    frame: Option<&String>,
    row: Option<&String>,
) -> (i128, i128) {
    let by = |variable: Option<&String>| {
        variable
            .and_then(|v| moved.get(v.as_str()))
            .copied()
            .unwrap_or(0)
    };
    (by(frame), by(row))
}

/// `rect` moved by `(dx, dy)`, refused where it passes the 64 bits in which
/// a shape holds its rectangle, `what` the shape, a pin or an object: a
/// value derived from the request that no shape holds, refused as the
/// request's failure where the single-cut pass moves it
/// (decisions/routing.md, "The lowering's requests and its
/// results, ...").
fn moved_rect(rect: &Rect, (dx, dy): (i128, i128), what: &str) -> Result<Rect, Error> {
    let [x0, y0, x1, y1] = [(rect.x0, dx), (rect.y0, dy), (rect.x1, dx), (rect.y1, dy)]
        .map(|(edge, by)| i128::from(edge) + by);
    let held = [x0, y0, x1, y1].map(|v| i64::try_from(v).ok());
    match held {
        [Some(x0), Some(y0), Some(x1), Some(y1)] => Ok(Rect::new(x0, y0, x1, y1)),
        _ => Err(Error::Layout(format!(
            "{what}: moved with its row to ({}, {})-({}, {}) um, past the 64 bits in which a \
             shape holds its rectangle",
            placing::um(x0),
            placing::um(y0),
            placing::um(x1),
            placing::um(y1)
        ))),
    }
}

/// What a pass draws on: the shapes drawn before the routing, the pins and
/// the objects, as the single-cut pass moves them with the rows.
struct Moved {
    base_shapes: Vec<Shape>,
    terminals: Ordered<String, Shape>,
    checked_pins: Ordered<String, lowered_rows::CheckedPin>,
    objects: Ordered<String, Object>,
}

/// `read`'s shapes drawn before the routing, its pins and its objects, as
/// the single-cut pass moves them with the rows: where it draws nothing
/// (`dry`) and the solve places rows, what stands on them moves with them,
/// as its relations move it, rather than the rows placed again. Each
/// refused, shapes then pins then objects, where its rectangle passes 64
/// bits.
fn moved_with_rows(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    coordinates: &Coordinates,
    dry: bool,
) -> Result<Moved, Error> {
    let mut found = Moved {
        base_shapes: read.base_shapes.clone(),
        terminals: read.terminals.clone(),
        checked_pins: read.checked_pins.clone(),
        objects: read.objects.clone(),
    };
    if !(dry && !held_rows.free_rows.is_empty()) {
        return Ok(found);
    }
    // Both maps come from `held_rows`: every free variable has its placed
    // offset and is registered for a coordinate in the successful solve.
    let moved: HashMap<String, i128> = held_rows
        .free_rows
        .iter()
        .map(|n| {
            let at = coordinates
                .get(n.as_str())
                .unwrap_or_else(|| panic!("moving row or frame {n} has no coordinate"));
            let placed = held_rows
                .rows_at
                .get(n.as_str())
                .unwrap_or_else(|| panic!("moving row or frame {n} has no placed offset"));
            (n.clone(), at - i128::from(*placed))
        })
        .collect();
    for s in &mut found.base_shapes {
        let by = moves(
            &moved,
            held_rows.shape_frames.get(s),
            held_rows.shape_rows.get(s),
        );
        let what = format!("{} ({}) {}", s.layer, s.net, s.rect);
        let mut rect = moved_rect(&s.rect, by, &what)?;
        // Its top with the row that it stands by, where another than its
        // own (`placing::moving`): a guard ring's piece reaches the next
        // row.
        if let Some(top) = held_rows.shape_tops.get(s) {
            let (_, up) = moves(&moved, None, Some(top));
            rect.y1 = moved_rect(&s.rect, (by.0, up), &what)?.y1;
        }
        s.rect = rect;
    }
    let mut terminals = Ordered::new();
    let mut checked_pins = Ordered::new();
    for (n, t) in found.terminals.iter() {
        let by = moves(
            &moved,
            held_rows.pin_frames.get(n),
            held_rows.pin_rows.get(n),
        );
        let mut t = t.clone();
        t.rect = moved_rect(&t.rect, by, &format!("pin {n}"))?;
        terminals.insert(n.clone(), t);
        if let Some(checked) = found.checked_pins.get(n) {
            let mut moved_pin = checked.clone();
            moved_pin.region = checked.region.translate(by.0, by.1).map_err(|_| {
                Error::Layout(format!(
                    "pin {n}: moved pin region with its row by ({}, {}) nm past 64 bits",
                    by.0, by.1
                ))
            })?;
            checked_pins.insert(n.clone(), moved_pin);
        }
    }
    found.terminals = terminals;
    found.checked_pins = checked_pins;
    let mut objects = Ordered::new();
    for (n, o) in found.objects.iter() {
        let by = moves(
            &moved,
            held_rows.object_frames.get(n),
            held_rows.object_rows.get(n),
        );
        let mut o = o.clone();
        o.rect = moved_rect(&o.rect, by, &format!("object {n}"))?;
        objects.insert(n.clone(), o);
    }
    found.objects = objects;
    Ok(found)
}

/// The fills appended to the footprints (`realization::filled`), and, in a
/// pass that draws, the proof (`proofs::lacks`): Unproven where it lacks a
/// separation, the first lack's in full, each lack whose objects are a pair
/// of `ruled` (the pairs whose every relation the differences ruled out)
/// marked so, and the first's pair with it where it is one. The single-cut
/// pass (`dry`) proves nothing: it draws nothing, and what it finds, the
/// vias whose connections may be by one cut, reads its rooms' cuts
/// (`FirstPass`), no verdict of a proof, as the pass that draws proves what
/// it draws (decisions/routing.md, "A clearance proof is sought
/// only where ..."). It gives what it would draw (`first_pass`).
/// What `filled_and_proven` gives: what the single-cut pass would draw
/// (`Dry`), or, of a pass that draws, what the proof took as one conductor
/// once the fills were made (`Drawn`), which the drawing's check of the
/// spaces that objects declare reads again (`declared_checked`).
enum Proven {
    Dry(FirstPass),
    Drawn(Box<realization::One>),
}

fn filled_and_proven<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    moved: &Moved,
    coordinates: &Coordinates,
    clustered: &Clusters,
    ruled: &[RuledOutPair],
    dry: bool,
) -> Result<Proven, Error> {
    let given = realization::Given {
        request: read.request,
        tech: read.tech,
        graph: &read.graph,
        nodes: &read.nodes,
        alias: &read.alias,
        terminals: &moved.terminals,
        checked_pins: &moved.checked_pins,
        caps: &assembled.pad_sets.caps,
        runs: &read.runs,
        continued: &read.continued,
        base_shapes: &moved.base_shapes,
        joints: &assembled.joints,
        coordinates,
    };
    let one = realization::filled(&given, &mut assembled.footprints)?;
    if dry {
        return first_pass(read, assembled, coordinates).map(Proven::Dry);
    }
    let at = |f: &Footprint| f.shape(coordinates);
    let is_one = |a: &Footprint, b: &Footprint| one.is_one(a, b);
    // Every separation that the proof lacks: an error, the first named in
    // full.
    let rooms = assembled.pad_sets.rooms();
    let (lacks, pairs) = proofs::lacks(
        read.tech,
        &mut assembled.constraints,
        &assembled.footprints,
        &rooms,
        &moved.base_shapes,
        &assembled.joints,
        &proofs::owned_rows(read.request, &read.base_shapes),
        &moved.objects,
        &assembled.object_joints,
        &read.places,
        &read.spaced,
        clustered,
        &at,
        &is_one,
    )?;
    if let Some((_, lacking)) = lacks.first() {
        // Each lack marked where its pair is ruled out, as the proof marks
        // it where what it lacks is a separation (`proofs::lacked`); the
        // first's pair without its rows, which the lowering's entry asks
        // the decide pass for (`How.explain`), as its completion finds them.
        return Err(Error::Unproven(Box::new(failures::Unproven {
            lacking: lacking.clone(),
            lacks: lacks
                .iter()
                .map(|(lack, _)| failures::Lack {
                    ruled_out: ruled_pair(ruled, &lack.first, &lack.second).is_some(),
                    ..lack.clone()
                })
                .collect(),
            others: i64::try_from(pairs).expect("a count of pairs") - 1,
            ruled_out: None,
        })));
    }
    Ok(Proven::Drawn(Box::new(one)))
}

/// `pair`, a pair ruled out that an Unproven carries, whose text says each
/// relation's rows: refused, a refusal of the request, where a relation's
/// conflict's text can't be written (`Conflict::unwritable`, its excess
/// past a float's range in um, and `Conflict::unnumbered`), as a
/// ConstraintError's conflict is where it is made (`metric::Error::of`), so
/// that the program writes no failure that its reader refuses. The decide
/// pass finds a pair's rows where a proof asks for them (`How.explain`),
/// each factor 1.
pub fn said(pair: RuledOut) -> Result<RuledOut, Error> {
    for ruled in &pair.relations {
        if let Some(why) = ruled.conflict.unwritable() {
            return Err(Error::Layout(why));
        }
        if let Some((i, j)) = ruled.conflict.unnumbered() {
            return Err(Error::Layout(format!(
                "a conflict's row {i}, term {j}: a choice's binary without its option's \
                 number, which its text reads"
            )));
        }
    }
    Ok(pair)
}

/// What the single-cut pass would draw (`FirstPass`): each footprint as the
/// solve placed it, refused at the first, in their order, past the 64 bits
/// in which a shape holds its rectangle (`Footprint::shape`); and each
/// node's net.
fn first_pass<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &Assembled<'_, '_, S>,
    coordinates: &Coordinates,
) -> Result<FirstPass, Error> {
    let drawn: Vec<(String, Shape)> = assembled
        .footprints
        .iter()
        .map(|f| {
            Ok((
                f.object().to_string(),
                f.shape(coordinates).map_err(Error::Layout)?,
            ))
        })
        .collect::<Result<_, Error>>()?;
    Ok(FirstPass {
        drawn,
        nets: read.nets.clone(),
    })
}

/// What a pass realized: what a dry pass would draw (`FirstPass`), or
/// what a pass drew (`Drawn`).
enum Realized {
    Dried(Box<FirstPass>),
    Drawn(Box<Drawn>),
}

/// The realization from the solved geometry: the chosen pads
/// (`chosen_pads`), what the single-cut pass moves with the rows
/// (`moved_with_rows`), the fills (`filled_and_proven`), which give what a
/// dry pass would draw, unproven; and else the proof there, a work limit or
/// the budget that it meets naming what the pass left its solve, the cuts
/// (`cuts::contact_cuts`), the drawing's check of its arrays
/// (`array_rule::check_clusters`) and what it draws
/// (`realization::drawn_graph`), whose shapes go to `events` as they are
/// drawn (`drawn`), with the sides that the pads took in the solve.
#[allow(clippy::too_many_arguments)]
fn realized<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    discovery: &Discovery,
    orders: &Orders,
    solved: &Solved,
    how: &How<'_>,
    events: &dyn Fn(trace::Event),
) -> Result<Realized, Error> {
    let coordinates: Coordinates = solved.coordinates.iter().cloned().collect();
    chosen_pads(read, assembled, how.choices, &solved.chosen, &coordinates);
    let moved = moved_with_rows(read, held_rows, &coordinates, how.dry)?;
    // The pairs ruled out: the decide pass's in the draw pass, which
    // completes none, else this pass's own.
    let own = orders
        .found
        .candidates
        .as_ref()
        .map(|c| c.ruled_out.as_slice());
    let ruled = how.ruled_out.or(own).unwrap_or(&[]);
    let one = match filled_and_proven(
        read,
        assembled,
        &moved,
        &coordinates,
        &orders.clustered,
        ruled,
        how.dry,
    )
    // The proof's work limit names what the pass left its solve.
    .map_err(|error| limited(error, || solved.open.clone()))?
    {
        Proven::Dry(first) => return Ok(Realized::Dried(Box::new(first))),
        Proven::Drawn(one) => one,
    };
    let tech = read.tech;
    // A via's first cut is as many cuts as fit within the shapes of its net
    // that it lands on, now that they are where they are drawn, and within
    // its pin where the pin's metal holds it.
    let footprints = cuts::contact_cuts(
        tech,
        &read.graph,
        &read.nets,
        &assembled.footprints,
        &moved.base_shapes,
        &coordinates,
        &assembled.around,
        Some(&read.spaced),
        &shields_of(&read.request.stated),
        &cuts::pin_landings(
            read.request,
            &read.graph,
            &moved.terminals,
            &moved.checked_pins,
        ),
    )?;
    clusters_checked(tech, &footprints, &moved.base_shapes, &coordinates)?;
    declared_checked(read, assembled, &moved, &footprints, &coordinates, &one)?;
    let constraints = &assembled.constraints;
    let end_rooms = assembled.pad_sets.rooms();
    let drawn = realization::drawn_graph(&realization::Drawing {
        request: read.request,
        tech,
        graph: &read.graph,
        nodes: &read.nodes,
        terminals: &moved.terminals,
        runs: &read.runs,
        local_segments: &assembled.local_segments,
        boundaries: &read.boundaries,
        continued: &read.continued,
        base_shapes: &moved.base_shapes,
        footprints: &footprints,
        coordinates: &coordinates,
        rows_at: &held_rows.rows_at,
        gates: &discovery.kept.gates,
        held: &discovery.kept.held,
        constraints: constraints.edges.len() + constraints.sums().len(),
        access_bounds: &solved.access_bounds,
        opened: &orders.opened.stated,
        kept: &read.kept,
        choices: how.choices,
        chosen: &solved.chosen,
        chosen_of: &assembled.pad_sets.chosen_of,
        nets: &read.nets,
        end_rooms: &end_rooms,
    })?;
    // A cut that a cell's pin refuses, on metal that the drawing joins to
    // the pin's, which the graph's joins may not show (`no_cuts_drawn`).
    proofs::no_cuts_drawn(
        read.request,
        &read.graph,
        &moved.terminals,
        &drawn.shapes,
        &moved.base_shapes,
    )
    .map_err(|error| match error {
        proofs::Error::Layout(text) => Error::Layout(text),
        proofs::Error::Rules(error) => Error::Rules(error),
    })?;
    events(traces::drawn(&drawn.shapes));
    // The sides that the pads took, which the drawing reports beside its
    // rooms.
    let mut drawn = drawn;
    drawn.choices.sides = solved.sides.clone();
    Ok(Realized::Drawn(Box::new(drawn)))
}

/// The drawing's check of the spaces that objects declare
/// (`proofs::declared`), on its final geometry: the footprints as drawn at
/// `coordinates`, the cuts that the drawing fills at a via's first cut among
/// them (`cuts::contact_cuts`), which the proof before them didn't see, two
/// shapes apart where they stand that far apart as drawn
/// (`proofs::apart_drawn`), what the proof took as one conductor (`one`),
/// with the fills; refused as the proof refuses, an Unproven naming the
/// first pair, where a cut that the drawing fills stands too near a cell's
/// shape that an object declares a space from, or on its GDS layer.
fn declared_checked<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &Assembled<'_, '_, S>,
    moved: &Moved,
    footprints: &[Footprint],
    coordinates: &Coordinates,
    one: &realization::One,
) -> Result<(), Error> {
    let base = proofs::base_footprints(
        &moved.base_shapes,
        &assembled.joints,
        &moved.objects,
        &read.places,
    );
    let at = |f: &Footprint| f.shape(coordinates);
    let is_one = |a: &Footprint, b: &Footprint| one.is_one(a, b);
    let mut apart = |_: &Footprint, _: &Footprint, gap: i64, r: &Rect, s: &Rect| {
        Ok(proofs::apart_drawn(r, s, gap))
    };
    let lacks = proofs::declared(
        read.tech,
        footprints,
        &base,
        &proofs::owned_rows(read.request, &read.base_shapes),
        &moved.objects,
        &assembled.object_joints,
        &at,
        &is_one,
        &mut apart,
    )?;
    if let Some((_, lacking)) = lacks.first() {
        return Err(Error::Unproven(Box::new(failures::Unproven {
            lacking: lacking.clone(),
            lacks: lacks.iter().map(|(lack, _)| lack.clone()).collect(),
            others: i64::try_from(lacks.len()).expect("a count of pairs") - 1,
            ruled_out: None,
        })));
    }
    Ok(())
}

/// The shields that the layout states, in their order, which the cuts keep.
fn shields_of(stated: &[Stated]) -> Vec<Shielded> {
    stated
        .iter()
        .filter_map(|s| match s {
            Stated::Shielded(shielded) => Some(shielded.clone()),
            _ => None,
        })
        .collect()
}

/// The drawing's check of its cuts as the decks would read them: the cuts
/// of `footprints`, each as drawn at `coordinates` with its owner, and the
/// cuts drawn before the routing, a fault of the lowering's where the
/// arrays' rule held no gap that they ask (`array_rule::check_clusters`).
fn clusters_checked(
    tech: &Tech,
    footprints: &[Footprint],
    base_shapes: &[Shape],
    coordinates: &Coordinates,
) -> Result<(), Error> {
    let drawn: Vec<(String, Shape)> = footprints
        .iter()
        .filter(|f| tech.is_cut(&f.layer))
        .map(|f| {
            Ok((
                f.owner.clone(),
                f.shape(coordinates).map_err(Error::Layout)?,
            ))
        })
        .collect::<Result<_, Error>>()?;
    let before: Vec<Shape> = base_shapes
        .iter()
        .filter(|s| tech.is_cut(&s.layer))
        .cloned()
        .collect();
    array_rule::check_clusters(tech, &drawn, &before)?;
    Ok(())
}

/// The footprints and the pads at each node of the vias of `choices` (and
/// any non-choice multi-orientation via on a nonrectangular pin) as `chosen`
/// and `coordinates` draw them, for the realization and the proof.
fn chosen_pads<S: Solver + Clone>(
    read: &Read<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    choices: &[CutChoice],
    chosen: &Ordered<String, usize>,
    coordinates: &Coordinates,
) {
    let grid = read.tech.grid();
    assembled.pad_sets.resolve_fixed_orientations(
        &mut assembled.footprints,
        &read.alias,
        coordinates,
        grid,
    );
    if choices.is_empty() {
        return;
    }
    assembled
        .pad_sets
        .resolve_option_orientations(chosen, coordinates, grid);
    let pads = &assembled.pad_sets;
    assembled.footprints = via_rows::chosen_footprints(
        &assembled.footprints,
        &pads.chosen_of,
        chosen,
        &pads.option_pads,
        &read.alias,
    );
    assembled.pad_sets.choose(chosen);
    assembled.pad_sets.choose_rooms(chosen);
}

/// One lowering of a request's, of `graph` on what `request` places, by the
/// rules `tech`, the request's own, as `how` asks: its reading, its
/// assembly, whose `assembled` event goes to `events`, its discovery, the
/// orders that the graph leaves open, whose `discovered` event goes to
/// `events` too, and its one solve, its Constraints' solves by `solver`.
/// The room's single-cut pass, building only and completing without
/// `holding`, builds on through its completion, to find how it holds the
/// stated orders. A ConstraintError raised after the discovery carries what
/// the room's request reads of it: the orders that the lowering stated of
/// those that a picture leaves open, and the crossings that its discovery
/// found, or those given.
#[allow(clippy::too_many_arguments)]
pub fn lower<S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    how: &How<'_>,
    tech: &Tech,
    solver: S,
    events: &dyn Fn(trace::Event),
) -> Result<Lowered<S>, Error> {
    let mut read = reading::read(request, graph, pins, objects, tech)?;
    // The rows as held, of the graph as read (`read.graph`).
    let held_rows = reading::rows_held(request, &read.graph, pins, &read.objects, how.free_gaps)?;
    let mut found = assembled(
        &mut read,
        &held_rows,
        pins,
        how.choices,
        how.clustered,
        how.completing,
        how.dry,
        // The cell's box, of the lengths' level, in every pass but the
        // single-cut pass, which doesn't read it: a decide pass's solve
        // pulls it in, and the drawing request checks the decided point's
        // box against its rows as every coordinate, so that decided is
        // drawn; a room's builds hold it unread.
        !how.dry,
        how.bounds.map(|b| b.rooms.as_slice()),
        solver,
    )?;
    events(traces::assembled(
        &found.footprints,
        &found.constraints,
        &found.pinned,
    ));
    let read = found.read;
    // The room's single-cut pass, without `holding`, builds on through its
    // completion, to find how it holds the stated orders.
    let finding = how.build_only && how.completing && how.holding.is_none();
    let discovered = discovery(
        read,
        &held_rows,
        &mut found,
        how.alike,
        how.crossings,
        how.build_only && !finding,
        how.holding.unwrap_or(&[]),
    )?;
    let discovery = match discovered {
        Discovered::Built(crossed) => {
            let added = found.constraints.added().len();
            let bounds = found.lanes.owned();
            return Ok(Lowered::Built(Box::new(Built {
                constraints: found.constraints,
                added,
                bounds,
                crossed,
                held: Vec::new(),
            })));
        }
        Discovered::Found(discovery) => *discovery,
    };
    let crossed = discovery.kept.crossed.clone();
    let mut opened = Opened::default();
    // The one solve (decisions/routing.md, "The lowering decides
    // every open choice inside one solve, ..."): the orders that the
    // picture leaves open, the choices as rows of the solve, and the solve
    // under the objective; and the realization from the solved geometry. A
    // ConstraintError on the way carries what the room's request reads of
    // it.
    let attempt = (|| -> Result<Result<Outcome, Held>, Error> {
        if let Some(conflict) = &discovery.kept.ruled_out {
            return Err(match metric::Error::of(conflict.clone()) {
                error @ metric::Error::Constraint { .. } => Error::Constraint {
                    error,
                    orders: Vec::new(),
                    crossings: None,
                    unheld: discovery.kept.unheld.clone(),
                },
                // A conflict whose text can't be written, refused.
                error => Error::from(error),
            });
        }
        let orders = orders_opened(read, &held_rows, &mut found, &discovery, how)?;
        if how.explain.is_some() {
            // The rows of the pair that a proof asks for, as the completion
            // found them, and nothing more.
            return Ok(Ok(Outcome::Explained(orders.explained)));
        }
        events(traces::discovered(
            how.choices,
            &crossed,
            &orders.found,
            &orders.opened.stated,
            &orders.opened.choices,
        ));
        opened = orders.opened.clone();
        if finding {
            // Built, with the orders by which its solve holds the stated
            // ones.
            return Ok(Err(orders.opened.held.clone()));
        }
        let solution = match solved(read, &held_rows, &mut found, &discovery, &orders, how)? {
            Ok(solution) => solution,
            Err(mut decided) => {
                // What this pass found in its discovery problem, which the
                // passes report.
                decided.found = orders.found;
                return Ok(Ok(Outcome::Decided(decided)));
            }
        };
        match realized(
            read, &held_rows, &mut found, &discovery, &orders, &solution, how, events,
        )? {
            Realized::Dried(first) => Ok(Ok(Outcome::Dried(Box::new((*first, orders.found))))),
            Realized::Drawn(drawn) => Ok(Ok(Outcome::Drawn(Box::new(Drawn {
                discovery: results::Discovery::default().then(std::slice::from_ref(&orders.found)),
                objective: objective_at(how, &solution, held_rows.placed)?,
                ..*drawn
            })))),
        }
    })();
    match attempt {
        Ok(Ok(Outcome::Dried(dried))) => Ok(Lowered::Dried(dried)),
        Ok(Ok(Outcome::Decided(decided))) => Ok(Lowered::Decided(decided)),
        Ok(Ok(Outcome::Drawn(drawn))) => Ok(Lowered::Drawn(drawn)),
        Ok(Ok(Outcome::Explained(explained))) => Ok(Lowered::Explained(explained)),
        Ok(Err(held)) => {
            let added = found.constraints.added().len();
            let bounds = found.lanes.owned();
            Ok(Lowered::Built(Box::new(Built {
                constraints: found.constraints,
                added,
                bounds,
                crossed,
                held,
            })))
        }
        Err(Error::Constraint {
            error,
            orders,
            unheld,
            ..
        }) => Err(Error::Constraint {
            error,
            orders: if orders.is_empty() {
                opened.stated
            } else {
                orders
            },
            crossings: Some(match how.crossings {
                None => crossed,
                Some(given) => given.clone(),
            }),
            unheld,
        }),
        Err(error) => Err(error),
    }
}

/// What a pass that solved gave: what a dry pass would draw, what a
/// decide pass decided, or what a pass drew.
enum Outcome {
    Dried(Box<(FirstPass, Found)>),
    Decided(Box<Decided>),
    Drawn(Box<Drawn>),
    Explained(Option<RuledOut>),
}

/// Technology stack and placed-pin net context for evaluating effective
/// `no_end_pads` releases on site alternatives (`sites::ReleaseContext`).
pub fn release_context<'a>(
    tech: &'a Tech,
    pins: &'a Ordered<String, Shape>,
) -> sites::ReleaseContext<'a> {
    let layout = &tech.pdk().layout;
    sites::ReleaseContext {
        cuts: layout
            .cuts
            .iter()
            .map(|c| (c.below.as_slice(), c.above.as_str()))
            .collect(),
        metals: &layout.metals,
        pin_nets: pins
            .iter()
            .map(|(name, shape)| (name.as_str(), shape.net.as_str()))
            .collect(),
    }
}

pub mod site_decide;
pub mod site_diagnosis;
mod site_locals;
mod site_orders;
mod site_symmetry;

#[cfg(test)]
#[path = "assembly_tests.rs"]
mod tests;
