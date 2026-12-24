// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A run: a wire on its track, or a strap between things side by side, one
//! horizontal piece from its first join to its last through everything that
//! it lists (stick_format.md, "Wires and joins", "Straps").
//!
//! Its stops, left to right, are what it lists, as stick_format.md's "Where
//! the joins stand" places them: a column where the text writes it, and
//! between two columns the contacts, gate vias and terminals of the sets
//! written there, as the rows place them; a `free_end` and the edges of its
//! `to` at its ends. A column in an `among` with sets stands among them,
//! which no segment of the run says: it lands on the run between the
//! first and the last of their vias that stand right of every stop written
//! before the `among` and left of every one written after them (`Via.on`;
//! among.rs), as `Design.land` lands one, and where none does, the later
//! of two joins that the rows place against the text is refused.
//! A column whose `centred_on` names one of those sets, or a part of one, stands
//! on the middle contact of what it names, whose via rises to the column's
//! layer, or between its middle two, landed on between their vias, as a
//! collector's spine (`Design.collect`); between two terminals on the run's
//! own metal, which no via stands on, by a via of the run between them.
//!
//! Two rows' joins that face each other, each the other's nearest across,
//! are joined as the construction catalogue offers (opposing.rs): no stop of
//! the run, their vias land on it between its nearest stops beyond the two,
//! or a free end of it, or of a wire of the two alone, the whole connection
//! is the construction's and the run makes nothing.
//!
//! A run lands on what it takes by a via up from that thing's metal to the
//! run's layer, or on it where it is on the run's own layer, never by a via
//! down to it: the front end relies on it, as it doesn't know on which
//! layers a cell's pins stand, to read a landing on them as metal on the
//! run's layer for certain and on those below it maybe
//! (frontend/checks/index.rs, `Index::pinned`), and a landing from above
//! would leave a net's and its partner's widths on the pins' layers checked
//! by nothing.
//!
//! A cell's rail pin that lies across, on the run's own layer, which no via
//! stands on, is continued (decisions/routing.md, "A wire that continues a
//! rail continues a tap row's rail or a row of cells' rail pin, ..."), as a
//! rail's metal is taken on beyond its ends (`super::joins`): each piece of
//! the run left of it continues it from a pin at its left end, leftward,
//! and each right of it from one at its right end, rightward, so that the
//! run is as wide as the rail is across and lies on its middle line, as far
//! as the run's end, the next rail pin that it takes, a piece between two
//! rail pins continuing the left one up to a pin of the right one, or a pin
//! on its own metal that it doesn't continue, a terminal's or an upright
//! rail pin's, which the lowering would take for the rail's at the start of
//! a piece that continues one: the pieces beyond such a pin are no
//! continuation, up to the next rail pin. The run's straight runs are the
//! lowering's, found by its own rule on the pieces as it sizes them
//! (`straight`): the rail parts the run, one run each side, and so does a
//! continuation's end at a pin that it doesn't continue, where the run goes
//! on at its own width; a column landed among the sets in its `among`
//! between two nodes that two of them hold is refused, as the lowering finds
//! a landing's run by its two nodes.
//!
//! This file holds what a run is given ([`Run`]) and what it makes ([`Made`]).
//! [`Expander::run`] first settles how the run joins each contact that it takes
//! ([`Plan`]), each step by its question:
//!
//! - [`takes`]: which contacts do its joins take, and how does the text group
//!   them?
//! - [`spines`]: which columns stand over a set of them?
//! - [`facing`]: which face each other across a wire, and share one via?
//! - [`pairs`]: which of those pair in a construction?
//! - [`stacks`]: which open as stepped via stacks?
//!
//! Then it makes what the plan says:
//!
//! - [`nodes`]: what stands on the run at each contact?
//! - [`stops`]: in which order do its stops stand?
//! - [`among`]: where does a column of an `among` land?
//! - [`open`]: where may a column land whose side is open?
//! - [`ends`]: which ends and anchors stand where no join's stop does?
//! - [`pieces`]: which piece goes from each stop to the next, and which
//!   continue a rail?
//! - [`accesses`]: how do its transistors' contacts escape to it?

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Rect;
use graph_rust_proto::ledare::routing::{Segment, Width};
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Item, Of, Part as SetPart, PinFilter, Sides, StatementKind,
};

use super::{Expander, Taken};
use crate::contacts::window;

#[path = "run/accesses.rs"]
mod accesses;
#[path = "run/among.rs"]
mod among;
#[path = "run/ends.rs"]
mod ends;
#[path = "run/facing.rs"]
mod facing;
#[path = "run/nodes.rs"]
mod nodes;
#[path = "run/open.rs"]
mod open;
#[path = "run/pairs.rs"]
mod pairs;
#[path = "run/pieces.rs"]
mod pieces;
#[path = "run/spines.rs"]
mod spines;
#[path = "run/stacks.rs"]
mod stacks;
#[path = "run/stops.rs"]
mod stops;
#[path = "run/takes.rs"]
mod takes;

use nodes::{ContactNode, Sharers};
pub(super) use open::{Landings, OpenEnds};
use pairs::Pairs;
use pieces::Pieces;
use spines::{Rises, Spines};
use stacks::Stack;
use takes::Takes;

/// A join of a run, as the run reads it.
pub(super) enum Part {
    /// `contacts(of)`, or `gate(of)` where `gate`, or a part of
    /// one, of a wire's, by the part's words (`parts`).
    Set {
        of: Of,
        net: String,
        gate: bool,
        parts: Vec<SetPart>,
        pins: Option<PinFilter>,
        continues: bool,
        range: Span,
    },
    /// A column: its via.
    Column(Id),
    /// `free_end(...)`, the end that it is.
    End(Half, Span),
    /// A rail, which a strap lands on, the end that it lands on
    /// (`Strap::landing_end`), `None` where it has none, and the join's
    /// place, which its `cuts` names the landing's via by.
    Rail(Id, Option<Half>, Span),
}

/// How an item of a run's joins is held ([`Item`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Held {
    /// On its own: a set, or what stands against every one.
    Alone,
    /// An `among`, whose columns stand among its sets.
    Among,
    /// A column whose side of some set is open.
    Open,
}

impl Held {
    pub fn of<J>(item: &Item<J>) -> Self {
        match item {
            Item::One(_) => Self::Alone,
            Item::Group(_) => Self::Among,
            Item::Open(_) => Self::Open,
        }
    }
}

/// A run to expand.
pub(super) struct Run {
    /// Its name, which its pieces' names start with.
    pub name: String,
    pub layer: String,
    /// Its net, which a `width` statement may size it by.
    pub net: String,
    /// A wire's track, which its transistors' contacts and gate straps
    /// escape to; `None` for a strap.
    pub track: Option<Id>,
    /// The wire, whose free ends are its points; `None` for a strap.
    pub wire: Option<Id>,
    /// The line that it stands on, where the columns that it lists join it.
    pub line: Id,
    /// Its joins as they are held, item by item, left to right.
    pub items: Vec<(Held, Vec<Part>)>,
    /// The sets that each column that isn't on its own stands right of and left
    /// of, by the column's via.
    pub sides: BTreeMap<Id, Sides>,
    pub to: Vec<Edge>,
    pub range: Span,
    /// It, in the diagram's words.
    pub words: String,
    /// A strap's own width, which each of its pieces takes as its
    /// `Segment.width`; `None` for its net's on its layer, and for a wire.
    pub width: Option<i64>,
}

/// A node on a run.
#[derive(Clone)]
struct Stop {
    /// The node.
    node: String,
    /// Its part of a piece's name.
    key: String,
    /// The middle of its contact's window, which orders the contacts
    /// between two columns; `None` for what the text places.
    x: Option<i64>,
    /// The place of what makes it.
    range: Span,
    /// Of a cell's rail pin that the run continues, its index among what
    /// the run takes: its node is a pin at its left end or its right end,
    /// as the piece beside it continues it, which the pieces make and
    /// `stop_nodes` gives in place of `node`.
    rail: Option<usize>,
    /// Of a contact on the run's own layer, its band: the run lands on the
    /// row's pin there, on the pin's own metal, by its pin or by a via at
    /// it whose bottom is the run's layer (`Via.at`), which holds the run
    /// to the pin; `None` for a stop that lands on no pin of the run's
    /// layer.
    lands: Option<Id>,
    /// Whether its node is the contact's pin itself, on the run's own
    /// metal, which no continuation passes, as the lowering takes a pin at
    /// a continued piece's start for the rail's.
    pin: bool,
    /// Of a mark where a construction's vias stand, no stop of the run's own,
    /// the construction and whether it is the mark of their left edge, which
    /// finds the run's nodes that they land between.
    mark: Option<(Construction, bool)>,
}

impl Stop {
    /// The stop at `node`, which the text places, its part of a piece's name
    /// `key`.
    fn fixed(node: String, key: String, range: Span) -> Self {
        Self {
            node,
            key,
            x: None,
            range,
            rail: None,
            lands: None,
            pin: false,
            mark: None,
        }
    }

    /// The stop at `node`, which the run has at `t`'s contact.
    fn at(node: String, t: &Taken) -> Self {
        Self {
            x: Some(middle(t)),
            ..Self::fixed(node, t.contact.name.clone(), t.range)
        }
    }

    /// The mark of the left edge of the vias of `construction`, or of the right
    /// one, which stands at `x`.
    fn mark(construction: Construction, left: bool, x: i64, range: Span) -> Self {
        Self {
            x: Some(x),
            mark: Some((construction, left)),
            ..Self::fixed(String::new(), String::new(), range)
        }
    }
}

/// A stepped via stack's via slots on a run: `low_via`, which joins
/// `bottom` to `mid`, and `high_via`, which joins `mid` to the run's metal.
#[derive(Clone)]
pub(super) struct SteppedSlots {
    pub low: String,
    pub high: String,
    pub bottom: String,
    pub mid: String,
}

/// What a run made: its stops' nodes left to right, a continued rail pin's
/// by the pin at its left end, or at its right end where it has none; its
/// pieces left to right, each with its left node and its right node,
/// whatever its direction; the nodes on its metal, its stops, its landings
/// and its continued rails' end pins; and of those, the pins of a row's
/// contacts on its own metal, each with its band, which a piece of it
/// lands on, on a pin's metal, as no via does.
#[derive(Clone)]
pub(super) struct Made {
    pub name: String,
    pub stops: Vec<String>,
    /// Text spans of every join that produced or shares each stop in `stops`.
    pub stop_ranges: Vec<Vec<Span>>,
    /// Piece-name keys of every join that produced or shares each stop in `stops`
    /// (`Contact.name` for contact and gate stops, or `<contact>.left_end`/`.right_end`
    /// for continued rails).
    pub stop_keys: Vec<Vec<String>>,
    pub pieces: Vec<(String, String, String)>,
    /// Its straight runs, left to right, each its pieces' indices, as the
    /// lowering finds them ([`straight`]).
    pub runs: Vec<Vec<usize>>,
    pub metal: BTreeSet<String>,
    /// The via slots of stepped via stacks on this run, each with the
    /// metals of its lower via, so authored horizontal or layer-specific
    /// orders include `low_via` on both its metals and unlayered `top_to_bottom`
    /// preserves track order via `high_via` without pinning `low_via`
    /// vertically against a crossing wire (`orders.rs`).
    pub stepped_vias: Vec<SteppedSlots>,
    pub pins: BTreeMap<String, Id>,
    /// The columns landed among the sets in its `among`, each with the
    /// two stops that it lands between (`Via.on`).
    pub landed: Vec<(Id, String, String)>,
}

/// The straight runs of a run's pieces, `sized`, as the lowering sizes
/// them, each its pieces' indices, left to right: by the lowering's own
/// rule (the crate `straight_runs`), each piece chained to the next on its
/// layer, of its width and its direction, at the node where one ends and
/// the other starts. So a continued rail pin parts its run, its two sides
/// continuing it from two pins, and a continuation's end parts it too,
/// where the run goes on at its own width past a pin that it doesn't
/// continue, as the lowering sizes a continuation as wide as its rail.
pub(super) fn straight(sized: &[Segment]) -> Vec<Vec<usize>> {
    let nodes: BTreeSet<String> = sized
        .iter()
        .flat_map(|s| [s.start.clone(), s.end.clone()])
        .collect();
    let mut found = straight_runs::runs(sized, |node| nodes.get(node).map(String::as_str))
        .expect("a run's pieces chain left to right, never in a cycle, between nodes of theirs");
    for run in &mut found {
        run.sort_unstable();
    }
    found.sort();
    found
}

impl Made {
    /// Whether a piece of run `run` (its pieces' indices) lands on a pin of
    /// band `band`'s contacts on the run's own metal ([`Made::pins`]); of no
    /// piece, the run of its one stop, whether that stop does, as a via at
    /// a pin that a column rises from may be a wire's only stop.
    pub fn lands_on(&self, run: &[usize], band: Id) -> bool {
        if run.is_empty() {
            return self
                .stops
                .iter()
                .any(|n| self.pins.get(n.as_str()) == Some(&band));
        }
        run.iter().any(|&k| {
            let (_, left, right) = &self.pieces[k];
            [left, right]
                .iter()
                .any(|n| self.pins.get(n.as_str()) == Some(&band))
        })
    }

    /// Whether one of its straight runs holds both `a` and `b`, nodes of its.
    fn one_run_holds(&self, a: &str, b: &str) -> bool {
        let run_of = |node: &str| {
            self.runs.iter().position(|r| {
                r.iter().any(|&k| {
                    let (_, left, right) = &self.pieces[k];
                    left == node || right == node
                })
            })
        };
        run_of(a).is_some_and(|r| run_of(b) == Some(r))
    }
}

/// A column that stands on a cell's pin on its own metal: its station, the
/// pin's contact and window as placed, and its set in the diagram's words.
/// Over a cell, the column may go on from the pin on any of `m1` to `m5`,
/// where the cells' shapes are objects of their own, as a parent routes
/// over a block there.
pub(super) struct Flush {
    pub column: Id,
    pub station: String,
    pub contact: String,
    pub window: Rect,
    pub set: String,
    /// Whether the pin is a cell's rail pin that stands upright, which the
    /// column may continue ([`Expander::continue_upright`]).
    pub upright: bool,
    /// True when the join explicitly requested `continues = True`.
    pub explicit_continues: bool,
    /// Designated strip for a checked continuable child pin, if any.
    pub checked_strip: Option<Rect>,
    /// Source span of the join for diagnostics.
    pub range: Span,
}

/// The middle across of what `taken` stands on.
fn middle(taken: &Taken) -> i64 {
    let w = super::taken_window(taken);
    (w.x0 + w.x1) / 2
}

/// Whether the `among` whose joins are `parts` holds a set, among whose
/// contacts a column in it lands.
fn holds_set(parts: &[Part]) -> bool {
    parts.iter().any(|p| matches!(p, Part::Set { .. }))
}

/// A construction that joins some of a run's joins, by its place among
/// [`Plan::pairs`] or [`Plan::stacks`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Construction {
    Pair(usize),
    Stack(usize),
}

/// How a run joins each contact that it takes, settled before it makes a
/// node of any: the contacts by their indices in `takes`.
struct Plan<'r, 'a> {
    takes: Takes<'r, 'a>,
    spines: Spines,
    rises: Rises,
    /// Of each contact that shares the via of one facing it, that one
    /// ([`facing::Facing::shared_vias`]).
    shared: BTreeMap<usize, usize>,
    pairs: Pairs,
    stacks: Vec<Stack>,
}

impl Plan<'_, '_> {
    /// The place among `stacks` of the one that opens at contact `k`.
    fn stack_of(&self, k: usize) -> Option<usize> {
        self.stacks.iter().position(|stack| stack.join == k)
    }

    /// The contacts that `construction` joins.
    fn joins_of(&self, construction: Construction) -> Vec<usize> {
        match construction {
            Construction::Pair(p) => {
                let pair = &self.pairs.all[p];
                vec![pair.lower, pair.upper]
            }
            Construction::Stack(s) => vec![self.stacks[s].join],
        }
    }

    /// Whether a construction, a pair's or a stack's, joins contact `k`.
    fn constructed(&self, k: usize) -> bool {
        self.pairs.of(k).is_some() || self.stack_of(k).is_some()
    }
}

/// The nodes on the metal of the run of `plan`, but its landings and the pins
/// at the ends of its continued rails: those of `stops`, and the via slots of
/// its constructions on it, of `nodes`, which carry metal on their via stacks
/// for authored orders (`orders.rs`) and capacitor-foot orders (`feet.rs`).
fn metal_nodes(plan: &Plan, nodes: &[ContactNode], stops: &[Stop]) -> BTreeSet<String> {
    let own = stops.iter().filter(|s| s.rail.is_none()).map(|s| &s.node);
    let slots = (nodes.iter().enumerate())
        .filter(|(k, _)| plan.constructed(*k))
        .filter_map(|(_, node)| node.via.as_ref());
    own.chain(slots).cloned().collect()
}

/// The nodes of `stops`, a continued rail's by its end pin of `pieces`, the
/// left one where it has one.
fn stop_nodes(stops: &[Stop], pieces: &Pieces) -> Vec<String> {
    let end = |i: usize, edge: Edge| pieces.ends.get(&(i, edge));
    (stops.iter().enumerate())
        .map(|(i, stop)| {
            let rail_end = end(i, Edge::Left).or_else(|| end(i, Edge::Right));
            rail_end.unwrap_or(&stop.node).clone()
        })
        .collect()
}

/// The pins on a run's own metal that its pieces land on, each with its band:
/// its `stops`' on a contact's pin, and its continued rails' end pins, of
/// `pieces`.
fn pins_landed_on(stops: &[Stop], pieces: &Pieces) -> BTreeMap<String, Id> {
    let own = stops
        .iter()
        .filter(|s| s.rail.is_none())
        .filter_map(|s| Some((s.node.clone(), s.lands?)));
    let ends =
        (pieces.ends.iter()).filter_map(|(&(at, _), pin)| Some((pin.clone(), stops[at].lands?)));
    own.chain(ends).collect()
}

impl<'a> Expander<'a> {
    /// The column, its label and its layer, of a column's via.
    fn column_of(&self, via: Id) -> (Id, String, String) {
        let column = self.variant.via(via).column;
        (
            column,
            self.label(column),
            self.variant.column(column).layer.clone(),
        )
    }

    /// How `run` joins what it takes.
    fn plan<'r>(&mut self, run: &'r Run) -> Plan<'r, 'a> {
        let takes = self.take_joins(run);
        let spines = self.find_spines(&takes);
        let rises = self.rises(&spines);
        let facing = self.find_facing(&takes, &rises);
        let pairs = self.pair_joins(&takes, &spines, &rises, &facing);
        let stacks = self.open_stacks(&takes, &rises, &facing, &pairs);
        let shared = facing.shared_vias(&takes, &pairs);
        Plan {
            rises: rises.on_shared_vias(&shared),
            takes,
            spines,
            shared,
            pairs,
            stacks,
        }
    }

    /// Expands `run`; `None` where it is refused.
    pub(super) fn run(&mut self, run: &Run) -> Option<Made> {
        let plan = self.plan(run);
        let mut sharers = Sharers::default();
        let nodes = self.contact_nodes(&plan, &mut sharers)?;
        self.make_points(&plan, &nodes);
        let (mut stops, landings, open) = self.stops(&plan, &nodes, &mut sharers)?;
        self.edge_ends(run, &mut stops);
        let open = self.bounded(&plan, open)?;
        let ends = self.free_ends(&plan, &mut stops, open::unheld(run, &open));
        let anchors = self.anchors(&plan, &landings, &open, &ends, &mut stops);
        stops.retain(|s| s.mark.is_none());
        if self.refuse_lone_terminal(&plan.takes, &stops) {
            return None;
        }
        let open = self.landings_beside(&plan, &nodes, open, &anchors, &mut stops);
        let mut metal = metal_nodes(&plan, &nodes, &stops);
        let mut landed = self.land_among(&plan, &nodes, &landings, &anchors, &mut metal);
        landed.extend(self.land_open(run, open, &mut metal));
        // The escapes, then the run: a paired join's is its construction's.
        self.escapes(&plan, &nodes);
        let pieces = self.pieces(&plan, &stops);
        self.overhang(&ends, pieces.pieces.len());
        metal.extend(pieces.ends.values().cloned());
        self.on_metal.push((run.layer.clone(), metal.clone()));
        let made = Made {
            name: run.name.clone(),
            stops: stop_nodes(&stops, &pieces),
            stop_ranges: stops.iter().map(|s| sharers.ranges(s)).collect(),
            stop_keys: stops.iter().map(|s| sharers.keys(s)).collect(),
            runs: straight(&pieces.sized),
            metal,
            stepped_vias: self.stepped_slots(&plan.takes, &plan.stacks),
            pins: pins_landed_on(&stops, &pieces),
            landed: landed
                .iter()
                .map(|(via, a, b)| (self.variant.via(*via).column, a.clone(), b.clone()))
                .collect(),
            pieces: pieces.pieces,
        };
        self.refuse_parted(run, &made, &landed);
        self.keep_open_ends(run, &ends, &made);
        self.keep_landings(run);
        let envelope = self.accesses(&plan, &nodes);
        self.write_pairs(&plan, &made, &ends, &envelope);
        self.write_stacks(&plan, &made, &ends, &envelope);
        Some(made)
    }

    /// The width that a `width` statement of `net` gives its segments on
    /// `layer`, by the lowering's own rule
    /// (`straight_runs::stated_width`), or `None`.
    pub(super) fn stated_width(&self, net: &str, layer: &str) -> Option<i64> {
        self.variant
            .statements
            .iter()
            .find_map(|statement| match &statement.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } if nets.iter().any(|n| n == net) => Some(Width {
                    nets: nets.clone(),
                    nm: *value,
                    layers: layers.clone().unwrap_or_default(),
                    ..Default::default()
                }),
                _ => None,
            })
            .and_then(|width| straight_runs::stated_width(&width, layer, self.metals))
    }

    /// The points of the symmetry statements that `t`'s join is at: on a
    /// wire's `track`, its set's; on a strap's line, its row's own, each
    /// half's that holds its contact where it names a whole row with halves,
    /// as the front end's points are.
    pub(super) fn points_of(&self, track: Option<Id>, t: &Taken) -> Vec<(Id, Of)> {
        if let Some(track) = track {
            return vec![(track, t.of)];
        }
        let variant = self.variant;
        let def = &variant.thing(t.of.band).def;
        let halves = match def {
            Def::Row(row) => row.pattern.right.is_some(),
            Def::Resistors(row) => row.pattern.right.is_some(),
            Def::CapacitorUnits(row) => row.pattern.right.is_some(),
            Def::Cells(row) => row.pattern.right.is_some(),
            _ => false,
        };
        if t.of.half.is_some() || !halves {
            return vec![(t.of.band, t.of)];
        }
        let name = variant.thing(t.of.band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Vec::new();
        };
        let axis = self.placed.axis(row);
        let w = window(t.contact);
        [Half::Left, Half::Right]
            .into_iter()
            .filter(|&half| match half {
                Half::Left => w.x0 <= axis,
                Half::Right => w.x1 >= axis,
            })
            .map(|half| {
                (
                    t.of.band,
                    Of {
                        band: t.of.band,
                        half: Some(half),
                    },
                )
            })
            .collect()
    }

    /// The name of the station where `column` joins `line`.
    fn station_name(&mut self, column: Id, line: Id) -> Option<String> {
        self.stations.get(&(column, line)).map(|s| s.name.clone())
    }
}
