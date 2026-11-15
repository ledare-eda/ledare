//! One lowering, the one solve's assembly, in Rust
//! (proposals/lowering_in_rust.md, steps 7 and 8): of assembly.py's
//! `lower`, as far as the port goes. It reads its graph (the crate
//! `reading`), states the graph's relations (`graph_footprints`), writes
//! the pass's `assembled` event, and then states what the discovery finds
//! (`discovery`): the rows' relations in the discovery problem, the
//! keep-off where nothing asks for it, and the rows' span in the solve;
//! the orders that the graph leaves open (`orders_opened`), whose
//! `discovered` event it writes; and the one solve of a pass with no
//! choices of cuts (`solved`): what joins the solve after the discovery,
//! the accesses' bounds, the solve under the objective (`decide`) and the
//! coordinates settled. A pass that builds only (`build_only`) gives its
//! constraints (`Built`). What it stops short of, the decide pass's
//! selection and decision, the keep-off that something asks for, and the
//! realization, comes with step 7's later parts and step 8
//! (`Error::NotYet`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::Ordered;
use graph_footprints::{Assembled, assembled};
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use keep_off::{KeptOff, classifying, kept_off};
use lowered_rows::Object;
use metric::Solver;
use open_orders::{Opened, Opening, opened_orders, state_held};
use placing::Wide;
use reading::{Read, RowsHeld};
use request::Request;
use results::{AccessBound, Clusters, Crossing, CutChoice, Found};
use row_places::InSolve;
use shapes::Shape;
use tech::Tech;
use trace_rust_proto::ledare::routing as trace;
use via_rows::{choose_cuts, site_picks};

/// Why a lowering gave nothing (assembly.py's raises): a refusal of the
/// request (a LayoutError) in its words; geometry left undetermined (an
/// UnspecifiedGeometry); a ConstraintError, with what the room's request
/// reads of it, the orders that it stated of those that a picture leaves
/// open and the shapes that its discovery found to cross a matched band,
/// None where it failed before it made its constraints; any other failure
/// of the metric's (an Unanchored, a BoxDependent, a work limit, the budget
/// run out or a fault); the rules'; or what the port doesn't lower yet.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "an error, which a lowering makes once, as it ends"
)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Constraint {
        error: metric::Error,
        orders: Vec<SpatialOrder>,
        crossings: Option<BTreeSet<Crossing>>,
    },
    Metric(metric::Error),
    Rules(tech::Error),
    NotYet,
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
                    error, crossings, ..
                } => Error::Constraint {
                    error,
                    orders,
                    crossings,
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
            via_rows::Error::Constraint(error) => Error::from(error),
            via_rows::Error::Rules(error) => Error::Rules(error),
        }
    }
}

/// How a lowering lowers (`lower`'s keywords): with `build_only`, it gives
/// its constraints once it has made them (`Built`); with `dry`, every gap
/// between the rows is free, the pass that decides nothing, as the
/// single-cut pass is; the clusters that the arrays' rule holds
/// (`clustered`), else the decide pass's selection; the crossings that a
/// failed lowering found (`crossings`); the vias whose cuts the solve
/// chooses (`choices`); with `free_gaps`, the gaps between the native rows
/// that the layout lets widen are variables of the solve; the sets of gaps
/// held equal (`alike`); where `completing`, it completes the orders that
/// the graph leaves open; the orders that the room's single-cut pass holds
/// as the draw pass would (`holding`); and whether it is the draw pass
/// (`drawing`).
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
}

/// Each order that the layout states, with the order by which a pass's
/// solve holds it, None where it leaves the pair open (`Opened.held`).
pub type Held = Vec<(SpatialOrder, Option<SpatialOrder>)>;

/// What a lowering that builds only made (`Built`): its constraints and
/// the count of what they were given, the shapes that its discovery found
/// to cross a matched band, and, where it built on through its completion,
/// the orders by which its solve holds those that the layout states
/// (`Opened.held`), else none.
pub struct Built<S: Solver + Clone> {
    pub constraints: Constraints<S>,
    pub added: usize,
    pub crossed: BTreeSet<Crossing>,
    pub held: Held,
}

/// What a lowering states after the graph's relations and before its
/// solve (`_Discovery`): the keep-off's gates, the conflict that rules it
/// out, if any, and the crossings (`kept_off`); more than any distance of
/// the solve (`big`); and the rows' terms in the solve (`rows_in_solve`).
struct Discovery {
    kept: KeptOff,
    big: i128,
    in_solve: InSolve,
}

/// The clusters whose gaps the arrays' rule holds, the orders that a
/// picture leaves open as the solve takes them, with the ties of their
/// choices, and what the discovery found of both (`_Orders`).
struct Orders {
    #[allow(dead_code)]
    clustered: Clusters,
    opened: Opened,
    ties: Vec<String>,
    found: Found,
}

/// The rows as the solve holds them, of `held_rows`: the rows whose offsets
/// it decides, none where it decides none (`placed if free_rows else
/// None`).
fn placed_in_solve<'a>(held_rows: &RowsHeld<'a>) -> Option<&'a lowered_rows::Rows> {
    if held_rows.free_rows.is_empty() {
        None
    } else {
        held_rows.placed
    }
}

/// What the discovery gives (`_discovery`): where the lowering builds
/// only, the crossings that it found, with which it gives its constraints
/// (`Built`); else what the solve takes.
enum Discovered {
    Built(BTreeSet<Crossing>),
    Found(Box<Discovery>),
}

/// What a lowering states after the graph's relations (`_discovery`): the
/// rows' gaps in the discovery problem (`row_places::discovered`), the
/// keep-off (`kept_off`, its empty path; `Error::NotYet` where something
/// asks for it), and, but where it builds only, the rows' span in the
/// solve; with `build_only`, `holding` stated, and the lowering builds.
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
    let _crossings = classifying(
        &read.graph,
        crossings,
        &held_rows.row_names,
        &held_rows.free_rows,
    );
    let kept = kept_off(read.request, &read.graph).ok_or(Error::NotYet)?;
    if build_only {
        // The orders that the layout states, which the room's single-cut
        // pass held out of its discovery for its completion, which this
        // build doesn't reach, each as the draw pass holds it after the
        // completion (`held_as_drawn`).
        state_held(holding, &mut assembled.constraints, &assembled.order_spaces)?;
        return Ok(Discovered::Built(kept.crossed));
    }
    // The rows' span, the least after the fewest single cuts, then each row
    // from the bottom up (`rows_in_solve`), after the relations that the
    // room reads (`Built`).
    let mut shapes: Vec<Shape> = read.base_shapes.clone();
    shapes.extend(read.terminals.iter().map(|(_, s)| s.clone()));
    let big = placing::big(&shapes);
    let in_solve =
        row_places::rows_in_solve(&mut assembled.constraints, placed, &held_rows.row_names)?;
    Ok(Discovered::Found(Box::new(Discovery {
        kept,
        big,
        in_solve,
    })))
}

/// The clusters that the arrays' rule holds, `clustered`, else the decide
/// pass's selection, but in the single-cut pass (`dry`), whose selection
/// isn't ported yet (`Error::NotYet`); and the orders that the graph
/// leaves open, where the pass is `completing` (`_orders_opened`).
fn orders_opened<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    discovery: &Discovery,
    how: &How<'_>,
) -> Result<Orders, Error> {
    if how.clustered.is_none() && !how.dry {
        // The decide pass's selection (`selected`): step 7's third part.
        return Err(Error::NotYet);
    }
    let mut found = Found::default();
    let clustered = assembled.order_spaces.clustered.clone();
    // The orders that the graph leaves open, by the IR's rule, stated or
    // chosen in the solve with the cuts and the gaps, stated before the
    // accesses' bounds, whose proofs read them; the pass that decides
    // nothing states those that it needn't choose.
    let mut opened = Opened::default();
    let mut ties = Vec::new();
    if how.completing {
        let pinned = &assembled.constraints.pinned.clone();
        let moving = |owner: &str, shape: &Shape| {
            placing::moving(
                pinned,
                owner,
                shape,
                &held_rows.shape_rows,
                &held_rows.rows_at,
                &held_rows.shape_frames,
            )
        };
        let given = Opening {
            request: read.request,
            graph: &read.graph,
            tech: read.tech,
            footprints: &assembled.footprints,
            base_shapes: &read.base_shapes,
            joints: &assembled.joints,
            objects: &read.objects,
            places: &read.places,
            moving: &moving,
            kind_pads: &assembled.pad_sets.kind_pads,
            spaced: &read.spaced,
            clustered: &clustered,
            terminals: &read.terminals,
            continued: &read.continued,
            order_spaces: &assembled.order_spaces,
            runs: &read.runs,
            big: discovery.big,
            dry: how.dry,
            joined: &read.joined,
        };
        let (taken, order_ties, candidates) = opened_orders(&mut assembled.constraints, &given)?;
        opened = taken;
        ties = order_ties;
        found.candidates = Some(candidates);
    }
    Ok(Orders {
        clustered,
        opened,
        ties,
        found,
    })
}

/// The accesses' bounds, stated, and of each access whose cuts the solve
/// chooses, by option, as rows of the option, an option that native metal
/// in its lane obstructs ruled out; the bounds that the drawing carries, of
/// each access's first option (`_bounds_by_option`).
fn bounds_by_option<S: Solver + Clone>(
    assembled: &mut Assembled<'_, '_, S>,
) -> Result<Vec<AccessBound>, Error> {
    let (edges, mut access_bounds) =
        graph_rows::access_bounds(&assembled.lanes, &mut assembled.constraints, None, None)?;
    for e in &edges {
        add(&mut assembled.constraints, e)?;
    }
    let access_choice = assembled.access_choice.clone();
    for (name, found) in access_choice.iter() {
        for (i, pick) in site_picks(found, name, true)?.into_iter().enumerate() {
            let pads = &assembled.pad_sets;
            let caps = |node: &str| pads.caps_of(node, &pick);
            let bounded = graph_rows::access_bounds(
                &assembled.lanes,
                &mut assembled.constraints,
                Some(&caps),
                Some(name),
            );
            let (edges_k, bounds_k) = match bounded {
                Ok(found) => found,
                // Native metal in the option's lane rules it out.
                Err(graph_rows::Error::Geometry(obstructed)) => {
                    assembled.option_rows.drop(&pick, &obstructed);
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            assembled.option_rows.of(&pick).extend(edges_k);
            if i == 0 {
                access_bounds.extend(bounds_k);
            }
        }
    }
    Ok(access_bounds)
}

/// `difference` stated (`constraints.add(*difference)`).
fn add<S: Solver + Clone>(constraints: &mut Constraints<S>, d: &Wide) -> Result<(), Error> {
    constraints.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
    Ok(())
}

/// What the one solve decided (`_Solved`): the option that it took of each
/// choice, the coordinates, and the accesses' bounds that the drawing
/// carries.
pub struct Solved {
    pub chosen: Ordered<String, usize>,
    pub coordinates: Vec<(String, i128)>,
    pub access_bounds: Vec<AccessBound>,
}

/// The option that the solve takes of each of `choices` (`_decide`): where
/// any choice, gap or order is open, or a decide pass has choices, of their
/// every way, the solve under the objective's terms in their order, which
/// in the single-cut pass (`dry`) fixes the rows where it put them, with
/// the variables of its own that place them (`own_variables`); else each
/// choice's one option. A decide pass's decision isn't ported yet
/// (`Error::NotYet`).
#[allow(clippy::too_many_arguments)]
fn decide<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    choices: &[CutChoice],
    decision: &via_rows::Decision,
    spans: &[(String, Vec<(String, i64)>)],
    opened: &Opened,
    order_ties: &[String],
    row_ties: &[String],
    free_rows: &[String],
    dry: bool,
    drawing: bool,
    own_variables: &[String],
) -> Result<Ordered<String, usize>, Error> {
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
        return Ok(chosen);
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
    levels.extend(spans.iter().cloned());
    let preference: Vec<(String, i64)> = decision
        .preference
        .iter()
        .map(|(n, k)| (n.clone(), *k))
        .collect();
    let mut ties: Vec<String> = decision.ties.clone();
    ties.extend(order_ties.iter().cloned());
    ties.extend(row_ties.iter().cloned());
    let decided: HashMap<String, i128> = constraints
        .decide(&levels, &preference, &ties)?
        .into_iter()
        .collect();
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
        // The decide pass ends here (`_decided`): step 7's third part.
        return Err(Error::NotYet);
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
    Ok(chosen)
}

/// The one solve (`_solved`): what joins it after the discovery
/// (`row_places::later`), the accesses' bounds (`bounds_by_option`), the
/// choices as rows of the solve (`choose_cuts`), and the solve under the
/// objective (`decide`), then the coordinates, settled. The pads near other
/// shapes that a pass with choices states (`_near_pairs`, `near_sides`)
/// aren't ported yet (`Error::NotYet`).
fn solved<S: Solver + Clone>(
    read: &Read<'_>,
    held_rows: &RowsHeld<'_>,
    assembled: &mut Assembled<'_, '_, S>,
    discovery: &Discovery,
    orders: &Orders,
    how: &How<'_>,
) -> Result<Solved, Error> {
    let InSolve { spans, ties, own } = &discovery.in_solve;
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
    let access_bounds = bounds_by_option(assembled)?;
    if !how.choices.is_empty() {
        // The pads that a room brings near other shapes (`_near_pairs`):
        // step 7's third part.
        return Err(Error::NotYet);
    }
    let decision = choose_cuts(
        &mut assembled.constraints,
        &read.graph,
        how.choices,
        &assembled.option_rows,
        &assembled.pad_sets.edge_vars,
        &[],
        discovery.big,
    )?;
    let chosen = decide(
        &mut assembled.constraints,
        how.choices,
        &decision,
        spans,
        &orders.opened,
        &orders.ties,
        ties,
        &held_rows.free_rows,
        how.dry,
        how.drawing,
        own,
    )?;
    let solution = assembled.constraints.solve()?;
    let coordinates = assembled.constraints.settle(&solution)?;
    Ok(Solved {
        chosen,
        coordinates,
        access_bounds,
    })
}

/// A pass as far as its solve (`_Solved`, with what it read): its
/// Constraints, settled; the orders that the graph leaves open as the solve
/// took them, with the ties of their choices; and what the solve decided.
pub struct Pass<S: Solver + Clone> {
    pub constraints: Constraints<S>,
    pub opened: Opened,
    pub order_ties: Vec<String>,
    pub solved: Solved,
}

/// What a lowering gave: its constraints, where it builds only (`Built`);
/// its solve, which the realization, not ported yet, draws from.
pub enum Lowered<S: Solver + Clone> {
    Built(Box<Built<S>>),
    Solved(Box<Pass<S>>),
}

/// One lowering of a request's (assembly.py's `lower`), of `graph` on what
/// `request` places, by the rules `tech`, the request's own, as `how` asks:
/// its reading, its assembly, whose `assembled` event goes to `events`, its
/// discovery, the orders that the graph leaves open, whose `discovered`
/// event goes to `events` too, and its one solve, its Constraints' solves
/// by `solver`. The room's single-cut pass, building only and completing
/// without `holding`, builds on through its completion, to find how it
/// holds the stated orders. A ConstraintError raised after the discovery
/// carries what the room's request reads of it: the orders that the
/// lowering stated of those that a picture leaves open, and the crossings
/// that its discovery found, or those given.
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
    // The rows as held, of the graph as read, as the Python's `rows_held`
    // reads `read.graph`.
    let held_rows = reading::rows_held(request, &read.graph, pins, &read.objects, how.free_gaps)?;
    let mut found = assembled(
        &mut read,
        &held_rows,
        pins,
        how.choices,
        how.clustered,
        how.completing,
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
            return Ok(Lowered::Built(Box::new(Built {
                constraints: found.constraints,
                added,
                crossed,
                held: Vec::new(),
            })));
        }
        Discovered::Found(discovery) => *discovery,
    };
    let crossed = discovery.kept.crossed.clone();
    let mut opened = Opened::default();
    // The one solve, as decisions/authored_routing.md's contract reads: the
    // orders that the picture leaves open, the choices as rows of the
    // solve, and the solve under the objective; a ConstraintError on the
    // way carries what the room's request reads of it.
    let mut order_ties = Vec::new();
    let attempt = (|| -> Result<Result<Solved, Held>, Error> {
        if let Some(conflict) = &discovery.kept.ruled_out {
            return Err(Error::from(metric::Error::of(conflict.clone())));
        }
        let orders = orders_opened(read, &held_rows, &mut found, &discovery, how)?;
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
        let solution = solved(read, &held_rows, &mut found, &discovery, &orders, how)?;
        order_ties = orders.ties;
        Ok(Ok(solution))
    })();
    match attempt {
        Ok(Ok(solution)) => Ok(Lowered::Solved(Box::new(Pass {
            constraints: found.constraints,
            opened,
            order_ties,
            solved: solution,
        }))),
        Ok(Err(held)) => {
            let added = found.constraints.added().len();
            Ok(Lowered::Built(Box::new(Built {
                constraints: found.constraints,
                added,
                crossed,
                held,
            })))
        }
        Err(Error::Constraint { error, orders, .. }) => Err(Error::Constraint {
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
        }),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[path = "assembly_tests.rs"]
mod tests;
