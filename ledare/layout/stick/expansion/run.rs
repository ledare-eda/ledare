// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A run: a wire on its track, or a strap between things side by side, one
//! horizontal piece from its first join to its last through everything that
//! it lists (stick_format.md, "Wires and joins", "Straps").
//!
//! Its stops, left to right, are what it lists, as stick_format.md's "Where
//! the joins stand" places them: a column where the text writes it, and
//! between two columns the contacts, gate vias and terminals of the sets
//! written there, as the rows place them; an `end()` and the edges of its
//! `to` at its ends. A column in brackets with sets stands among them,
//! which no segment of the run says: it lands on the run between the
//! first and the last of their vias that stand right of every stop written
//! before the brackets and left of every one written after them (`Via.on`;
//! brackets.rs), as `Design.land` lands one, and where none does, the later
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
//! on at its own width; a column landed among the sets in its brackets
//! between two nodes that two of them hold is refused, as the lowering finds
//! a landing's run by its two nodes.
//!
//! This file holds what a run is given ([`Run`]) and what it makes ([`Made`]).
//! [`Expander::run`] first settles how the run joins each contact that it takes
//! ([`Plan`]), each step by its question:
//!
//! - [`takes`]: which contacts do its joins take, and how does the text group
//!   and bracket them?
//! - [`spines`]: which columns stand over a set of them?
//! - [`facing`]: which face each other across a wire, and share one via?
//! - [`pairs`]: which of those pair in a construction?
//! - [`stacks`]: which open as stepped via stacks?
//!
//! Then it makes what the plan says, the pieces between its stops and its
//! accesses last:
//!
//! - [`nodes`]: what stands on the run at each contact?
//! - [`stops`]: in which order do its stops stand?
//! - [`bracketed`]: where does a column in brackets with sets land?
//! - [`ends`]: which ends and anchors stand where no join's stop does?

use std::collections::{BTreeMap, BTreeSet};

use buffa::EnumValue;
use cell_rust_proto::ledare::Rect;
use graph_rust_proto::ledare::routing::{NativeAccess, Segment, Width, native_access, segment};
use stick_frontend::Span;
use stick_frontend::variant::{
    Def, Edge, Half, Id, Of, Part as SetPart, PinFilter, Side, StatementKind,
};

use super::{Expander, Taken, origin};
use crate::contacts::{layer_of, window};

#[path = "run/bracketed.rs"]
mod bracketed;
#[path = "run/ends.rs"]
mod ends;
#[path = "run/facing.rs"]
mod facing;
#[path = "run/nodes.rs"]
mod nodes;
#[path = "run/pairs.rs"]
mod pairs;
#[path = "run/spines.rs"]
mod spines;
#[path = "run/stacks.rs"]
mod stacks;
#[path = "run/stops.rs"]
mod stops;
#[path = "run/takes.rs"]
mod takes;

use nodes::{ContactNode, Sharers};
use pairs::Pairs;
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
    /// `end()`.
    End(Span),
    /// A rail, which a strap lands on, the end that it lands on
    /// (`Strap::landing_end`), `None` where it has none, and the join's
    /// place, which its `cuts` names the landing's via by.
    Rail(Id, Option<Half>, Span),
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
    /// Its joins, item by item, each with whether it is in brackets.
    pub items: Vec<(bool, Vec<Part>)>,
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
    /// as the piece beside it continues it, not its own (`node` is a
    /// placeholder until the pieces are made).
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
    /// orders include `low_via` on both its metals and unlayered `above`
    /// preserves track order via `high_via` without pinning `low_via`
    /// vertically against a crossing wire (`orders.rs`).
    pub stepped_vias: Vec<SteppedSlots>,
    pub pins: BTreeMap<String, Id>,
    /// The columns landed among the sets in its brackets, each with the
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
    /// Designated strip for a checked continuable child site, if any.
    pub checked_strip: Option<Rect>,
    /// Source span of the join for diagnostics.
    pub range: Span,
}

/// The rail pin that `stop`, a continued rail's stop, continues, in the
/// diagram's words: "one of `stages`'s pins of \"vss\"".
fn rail_words(taken: &[Taken], stop: &Stop) -> String {
    stop.rail
        .map_or_else(String::new, |k| format!("one of {}", taken[k].set))
}

/// The middle across of what `taken` stands on.
fn middle(taken: &Taken) -> i64 {
    let w = super::taken_window(taken);
    (w.x0 + w.x1) / 2
}

/// Whether the brackets whose joins are `parts` hold a set, among whose
/// contacts a column in them lands.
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
        let name = &run.name;
        let words = &run.words;
        let wire_layer = run.layer.clone();
        let plan = self.plan(run);
        let taken = &plan.takes.taken;
        let mut sharers = Sharers::default();
        let nodes = self.contact_nodes(&plan, &mut sharers)?;
        self.make_points(&plan, &nodes);
        let (mut stops, landings) = self.stops(&plan, &nodes, &mut sharers)?;
        self.edge_ends(run, &mut stops);
        let free = self.free_ends(&plan, &mut stops);
        let anchors = self.anchors(&plan, &landings, &free, &mut stops);
        stops.retain(|s| s.mark.is_none());
        if self.refuse_lone_terminal(&plan.takes, &stops) {
            return None;
        }
        let mut on_metal = metal_nodes(&plan, &nodes, &stops);
        let landed = self.land_among(&plan, &nodes, &landings, &anchors, &mut on_metal);
        // The escapes, then the run: a paired join's is its construction's.
        for (k, (t, node)) in taken.iter().zip(&nodes).enumerate() {
            let (Some(side), Some(via)) = (t.side, &node.via) else {
                continue;
            };
            if plan.constructed(k) {
                continue;
            }
            let escape = format!("{name}/{}.escape", t.contact.name);
            if !self.claim(&escape, t.range) {
                continue;
            }
            let direction = match side {
                Side::Up => segment::Direction::UP,
                Side::Down => segment::Direction::DOWN,
            };
            self.segment(
                &escape,
                layer_of(t.contact),
                &t.contact.name,
                via,
                direction,
                false,
                t.range,
                format!("the escape from one of {} to {words}", t.set),
            );
        }
        let mut pieces = Vec::new();
        // The continued rail pins among the stops, by their places, and the
        // pins at their ends, each made once.
        let rails: Vec<usize> = (0..stops.len())
            .filter(|&i| stops[i].rail.is_some())
            .collect();
        // A pin on the run's own metal that no continuation passes: a
        // terminal's, or a rail pin that the run doesn't continue, as one
        // that stands upright, which the lowering would take for the rail's
        // own at the start of a piece that continues one.
        let blocks = |j: usize| stops[j].pin && stops[j].rail.is_none();
        let mut ends: BTreeMap<(usize, Edge), String> = BTreeMap::new();
        // Each piece's segment as the lowering sizes it: a continued
        // piece as wide as its rail is across, which parts its run from
        // the run's own width (`straight`), and every piece as wide as a
        // `width` statement of its net makes it on its layer, by the
        // lowering's own rule (`straight_runs::stated_width`).
        let stated = self.stated_width(&run.net, &wire_layer);
        let mut sized: Vec<Segment> = Vec::new();
        for i in 0..stops.len().saturating_sub(1) {
            let (a, b) = (&stops[i], &stops[i + 1]);
            // The rail that the piece continues: the nearest at or left of
            // its left stop, rightward, where no pin stands between; else
            // the nearest right of it, leftward, where none stands between.
            let rightward = rails
                .iter()
                .rev()
                .copied()
                .find(|&r| r <= i)
                .filter(|&r| (r + 1..=i).all(|j| !blocks(j)));
            let leftward = rails
                .iter()
                .copied()
                .find(|&r| r > i)
                .filter(|&r| (i + 1..r).all(|j| !blocks(j)));
            let (left, right) = match (rightward, leftward) {
                (Some(_), _) => (
                    self.continued_end(run, taken, a, i, Edge::Right, &mut ends),
                    self.continued_end(run, taken, b, i + 1, Edge::Left, &mut ends),
                ),
                (None, Some(_)) => (
                    (a.node.clone(), a.key.clone()),
                    self.continued_end(run, taken, b, i + 1, Edge::Left, &mut ends),
                ),
                (None, None) => (
                    (a.node.clone(), a.key.clone()),
                    (b.node.clone(), b.key.clone()),
                ),
            };
            let (left_node, left_key) = left;
            let (right_node, right_key) = right;
            // A piece that continues a rail runs from the rail's end, or
            // from the end of the piece before it that continues it.
            let (start, end, keys, direction, continued, what) = match (rightward, leftward) {
                (Some(r), _) => (
                    &left_node,
                    &right_node,
                    (&left_key, &right_key),
                    segment::Direction::RIGHT,
                    true,
                    format!(
                        "a piece of {words}, which continues {} rightward",
                        rail_words(taken, &stops[r])
                    ),
                ),
                (None, Some(r)) => (
                    &right_node,
                    &left_node,
                    (&right_key, &left_key),
                    segment::Direction::LEFT,
                    true,
                    format!(
                        "a piece of {words}, which continues {} leftward",
                        rail_words(taken, &stops[r])
                    ),
                ),
                (None, None) => (
                    &left_node,
                    &right_node,
                    (&left_key, &right_key),
                    segment::Direction::RIGHT,
                    false,
                    format!("a piece of {words}"),
                ),
            };
            let any_explicit = rightward
                .and_then(|r| stops[r].rail)
                .is_some_and(|k| taken[k].continues)
                || leftward
                    .and_then(|r| stops[r].rail)
                    .is_some_and(|k| taken[k].continues)
                || a.rail.is_some_and(|k| taken[k].continues)
                || b.rail.is_some_and(|k| taken[k].continues);
            let seg_continues = continued && !any_explicit;
            let piece = format!("{name}/{}-{}", keys.0, keys.1);
            if !self.claim(&piece, run.range) {
                continue;
            }
            self.segment(
                &piece,
                &wire_layer,
                start,
                end,
                direction,
                seg_continues,
                run.range,
                what,
            );
            if continued {
                self.continued_segments.insert(piece.clone());
            }
            // A strap's own width sizes its piece, but one that continues
            // a cell's rail pin, which is as wide as the rail is across.
            if let Some(width) = run.width {
                if continued {
                    let message = format!(
                        "{words} is {width} nm wide by its own width, but its piece {piece} \
                         continues a cell's rail pin, which it takes on as wide as the rail is \
                         across: leave the width out, or join the rail by a column"
                    );
                    self.fail(run.range, message);
                } else {
                    self.size_last(width);
                }
            }
            let across = match rightward.or(leftward) {
                Some(r) if continued => stops[r].rail.map_or(0, |k| {
                    if let Some((strip, _)) = super::checked_continuable_strip(taken[k].contact) {
                        strip.y1 - strip.y0
                    } else {
                        let w = window(taken[k].contact);
                        w.y1 - w.y0
                    }
                }),
                _ => 0,
            };
            // The net's width overrides the rail's, as the lowering sizes
            // the segments by the width statements after the
            // continuations (`widths`), and refuses a continuation that it
            // would size otherwise than its rail; a strap's own width, with
            // which the front end holds the net's to agree, sizes the rest.
            let across = stated
                .or(run.width.filter(|_| !continued))
                .unwrap_or(across);
            sized.push(Segment {
                name: piece.clone(),
                layer: wire_layer.clone(),
                start: start.clone(),
                end: end.clone(),
                direction: EnumValue::from(direction),
                width: across,
                continues: seg_continues,
                ..Default::default()
            });
            pieces.push((piece, left_node.clone(), right_node.clone()));
        }
        for (at, stop) in stops.iter().enumerate() {
            if let Some(k) = stop.rail
                && taken[k].continues
                && !ends.contains_key(&(at, Edge::Left))
                && !ends.contains_key(&(at, Edge::Right))
            {
                self.fail(
                    taken[k].range,
                    format!(
                        "{} requests `continues = True` on {}, but {words} emits no outward \
                         segment from it: add another stop or an edge in `to`",
                        taken[k].set, taken[k].contact.name
                    ),
                );
            }
        }
        self.overhang(&free, pieces.len());
        on_metal.extend(ends.values().cloned());
        self.on_metal.push((wire_layer.clone(), on_metal.clone()));
        // The pins on its own metal that its pieces land on: its stops' on
        // a contact's pin, and its continued rails' end pins.
        let mut pins: BTreeMap<String, Id> = stops
            .iter()
            .filter(|s| s.rail.is_none())
            .filter_map(|s| Some((s.node.clone(), s.lands?)))
            .collect();
        for &(at, _) in ends.keys() {
            if let (Some(band), Some(pin)) = (stops[at].lands, ends.get(&(at, Edge::Left))) {
                pins.insert(pin.clone(), band);
            }
            if let (Some(band), Some(pin)) = (stops[at].lands, ends.get(&(at, Edge::Right))) {
                pins.insert(pin.clone(), band);
            }
        }
        let columns_landed = landed
            .iter()
            .map(|(via, a, b)| (self.variant.via(*via).column, a.clone(), b.clone()))
            .collect();
        let stepped_vias = self.stepped_slots(&plan.takes, &plan.stacks);
        let made = Made {
            name: run.name.clone(),
            stops: Vec::new(),
            stop_ranges: Vec::new(),
            stop_keys: Vec::new(),
            runs: straight(&sized),
            pieces,
            metal: on_metal,
            stepped_vias,
            pins,
            landed: columns_landed,
        };
        self.refuse_parted(run, &made, &landed);
        // Collect every stop's contributing keys and spans before continued
        // rails rewrite `stop.node` to an end pin.
        let stop_ranges = stops.iter().map(|s| sharers.ranges(s)).collect();
        let stop_keys = stops.iter().map(|s| sharers.keys(s)).collect();
        // A continued rail's stop by its end pin, the left one where it
        // has one.
        for (i, stop) in stops.iter_mut().enumerate() {
            if stop.rail.is_some()
                && let Some(end) = ends
                    .get(&(i, Edge::Left))
                    .or_else(|| ends.get(&(i, Edge::Right)))
            {
                stop.node = end.clone();
            }
        }
        // The accesses: a contact's envelope the vias of every contact
        // that the wire takes, a gate strap's none. A paired join's is its
        // construction's, its envelope the wire's other vias and its own.
        let mut envelope: Vec<String> = Vec::new();
        for (k, (t, node)) in taken.iter().zip(&nodes).enumerate() {
            if let (true, Some(via)) = (t.sd, &node.via)
                && !plan.constructed(k)
                && !envelope.contains(via)
            {
                envelope.push(via.clone());
            }
        }
        for (k, (t, node)) in taken.iter().zip(&nodes).enumerate() {
            let (Some(side), Some(via)) = (t.side, &node.via) else {
                continue;
            };
            if plan.constructed(k) {
                continue;
            }
            let access = format!("{name}/{}", t.contact.name);
            if !self.claim(&access, t.range) {
                continue;
            }
            self.graph.accesses.push(NativeAccess {
                name: access.clone(),
                pin: t.contact.name.clone(),
                landing: via.clone(),
                side: EnumValue::from(match side {
                    Side::Up => native_access::Side::UP,
                    Side::Down => native_access::Side::DOWN,
                }),
                envelope: if t.sd { envelope.clone() } else { Vec::new() },
                ..Default::default()
            });
            self.accesses.push(origin(
                &access,
                t.range,
                format!("the access from {words} to one of {}", t.set),
            ));
        }
        // Each pair, which the constructions make a site of the graph or
        // its family's fallback once every statement is written: on a
        // track, its vias land between two nodes of one straight run.
        for (p, pair) in plan.pairs.all.iter().enumerate() {
            let (lower, upper, family) = (pair.lower, pair.upper, pair.family);
            let Some(site) = pair.site.clone() else {
                continue;
            };
            let track = if family != constructions::DIRECT {
                let Some((left, right)) = free.around(Construction::Pair(p)) else {
                    continue;
                };
                if !made.one_run_holds(&left, &right) {
                    let message = format!(
                        "the vias of one of {} and one of {} land on {words} between {left} and \
                         {right}, but no straight run of it holds both, as the lowering finds \
                         them: a fault of the expansion's",
                        taken[upper].set, taken[lower].set
                    );
                    self.fail(taken[upper].range, message);
                    continue;
                }
                Some((left, right))
            } else {
                None
            };
            let end = |k: usize| super::opposing::End {
                pin: taken[k].contact.name.clone(),
                origin_pin: self.origin_pin(&taken[k]),
                joins: plan.takes.ranges_of(k),
                set: taken[k].set.clone(),
            };
            let escape = layer_of(taken[upper].contact).to_string();
            let feet = family == constructions::FEET_ON_TRACK;
            let access = |t: &Taken| {
                if t.sd && !feet {
                    constructions::Access {
                        envelope: envelope.clone(),
                        own_vias: true,
                    }
                } else {
                    constructions::Access::default()
                }
            };
            self.opposing.push(super::opposing::Opposing {
                site,
                family,
                net: run.net.clone(),
                upper: end(upper),
                lower: end(lower),
                pitch: self.pitch(&escape),
                escape,
                wire: wire_layer.clone(),
                track,
                offset: middle(&taken[upper]) - middle(&taken[lower]),
                allowed: if feet {
                    self.feet_allowed(&taken[upper], &taken[lower])
                } else {
                    self.allowed(&taken[upper], &taken[lower])
                },
                accesses: if feet {
                    BTreeMap::new()
                } else {
                    [
                        ("upper_pin".to_string(), access(&taken[upper])),
                        ("lower_pin".to_string(), access(&taken[lower])),
                    ]
                    .into()
                },
                words: words.clone(),
                promoted: pair.opened,
            });
        }
        // Each stepped via stack, which the constructions make a site of
        // the graph once every statement is written: its upper via lands
        // between two nodes of one straight run.
        for (s, stack) in plan.stacks.iter().enumerate() {
            let t = &taken[stack.join];
            let Some((left, right)) = free.around(Construction::Stack(s)) else {
                continue;
            };
            if !made.one_run_holds(&left, &right) {
                let message = format!(
                    "the stack of vias of one of {} lands on {words} between {left} and {right}, \
                     but no straight run of it holds both, as the lowering finds them: a fault \
                     of the expansion's",
                    t.set
                );
                self.fail(t.range, message);
                continue;
            }
            let layer = layer_of(t.contact).to_string();
            let Some(mid) = self.stack_mid(&layer, &wire_layer) else {
                continue;
            };
            self.stepped.push(super::stepped::Stepped {
                site: stack.site.clone(),
                net: run.net.clone(),
                pin: t.contact.name.clone(),
                origin_pin: self.origin_pin(t),
                range: t.range,
                set: t.set.clone(),
                bottom: layer,
                mid,
                top: wire_layer.clone(),
                track: (left, right),
                below: t.side == Some(Side::Up),
                access: if t.sd {
                    constructions::Access {
                        envelope: envelope.clone(),
                        own_vias: true,
                    }
                } else {
                    constructions::Access::default()
                },
                words: words.clone(),
            });
        }
        Some(Made {
            stops: stops.into_iter().map(|s| s.node).collect(),
            stop_ranges,
            stop_keys,
            ..made
        })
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

    /// The node and the key of `stop`, the run's stop at place `at`, on
    /// the side `edge` of it: where it is a cell's rail pin that the run
    /// continues, the pin at that end of the rail, its source the rail's
    /// contact, made once (`ends`), named after the run, the contact and
    /// the end, as a rail's metal taken on beyond its ends starts at a pin
    /// at that end (`super::joins`); else its own node and key.
    fn continued_end(
        &mut self,
        run: &Run,
        taken: &[Taken],
        stop: &Stop,
        at: usize,
        edge: Edge,
        ends: &mut BTreeMap<(usize, Edge), String>,
    ) -> (String, String) {
        let Some(k) = stop.rail else {
            return (stop.node.clone(), stop.key.clone());
        };
        let t = &taken[k];
        let key = format!("{}.{edge}_end", t.contact.name);
        if let Some(pin) = ends.get(&(at, edge)) {
            return (pin.clone(), key);
        }
        let pin = format!("{}/{key}", run.name);
        let what = format!(
            "the pin at the {edge} end of one of {}, a cell's rail pin, which {} continues",
            t.set, run.words
        );
        // A name that another thing has is refused at both places, and the
        // pieces from it would name no node: refused with them.
        self.rail_pin_with_continues(&pin, &t.contact.name, t.continues, t.range, what);
        ends.insert((at, edge), pin.clone());
        (pin, key)
    }

    /// The name of the station where `column` joins `line`.
    fn station_name(&mut self, column: Id, line: Id) -> Option<String> {
        self.stations.get(&(column, line)).map(|s| s.name.clone())
    }
}
