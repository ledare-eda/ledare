// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's failures as values: what a request's result holds where
//! the lowering failed (lowering.proto's `Failure`), each failure by its
//! fields, from which the caller's side raises it again of its class
//! (decisions/routing.md, "A lowering's failure holds as records
//! what its passes composed as words, ..."): a ConstraintError
//! (`ConstraintFailure`), the metric's Unanchored and BoxDependent, an
//! Unproven with what it lacks (`Lacking`, `Lack`) and the pair ruled out
//! that its first lack's objects are (`results::RuledOut`), a work limit or
//! the budget run out, with its pass, what met which limit and what the
//! calls spent (the crate `work`'s `Pass` and `Limited`), and what the pass
//! left open where its solve or its proof met it (`OpenChoices`), and the
//! failures that stay text, refused or invalid, by their class. The
//! caller's side renders the text of a failure from its fields (failures.py,
//! and metric.py's `describe` of a conflict and of a room), and the
//! lowering writes none of it; the crate `messages` decodes a failure from
//! its message and writes it (`encoding`).

use std::collections::{BTreeMap, BTreeSet};

use conflicts::{Conflict, Held};
use graph_rust_proto::ledare::routing::SpatialOrder;
use results::{Crossing, RuledOut};
use work::{Limited, Pass};

/// What a conflict leads with (failures.py's `Lead`): the default, or
/// whatever the gaps between the rows, or between the rows and the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    Conflict,
    Rows,
    Frames,
}

impl Lead {
    /// Its word, as failures.py's `Lead` spells it.
    pub fn name(self) -> &'static str {
        match self {
            Lead::Conflict => "conflict",
            Lead::Rows => "rows",
            Lead::Frames => "frames",
        }
    }
}

/// A ConstraintError as the lowering raises it, its plain values
/// (metric.py's `ConstraintError`): its kind, where it holds no conflict,
/// and its conflict, where it does; the constraint's reason; its lead; its
/// notes; the orders that it stated of those that a picture leaves open;
/// and the shapes that its discovery found to cross a matched band, None
/// where it failed before it made its constraints.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstraintFailure {
    pub held: Option<Held>,
    pub conflict: Option<Conflict>,
    pub reason: String,
    pub lead: Lead,
    pub notes: Vec<String>,
    pub orders: Vec<SpatialOrder>,
    pub crossings: Option<BTreeSet<Crossing>>,
}

/// What a corner's check measures (`Corner.kind`): a width or a space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerKind {
    Width,
    Space,
}

/// Two shapes whose corners stand nearer than the rules allow, diagonally
/// (failures.py's `Corner`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corner {
    pub first: String,
    pub second: String,
    pub layer: String,
    pub net: String,
    pub distance: i64,
    pub kind: CornerKind,
    pub figure: i64,
}

/// A gap between two shapes that the proof needs filled or spaced
/// (failures.py's `Unfilled`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfilled {
    pub first: String,
    pub first_net: String,
    pub second: String,
    pub second_net: String,
    pub layer: String,
    pub gap: i64,
    pub space: i64,
    pub fill: bool,
    pub across: Option<i64>,
    pub least: i64,
}

/// What keeps two shapes apart that the proof lacks (`Unseparated.by`):
/// nothing, a capacitor's top or bottom plate, a spacing, an array, or a
/// row of cells' reserved metal, which keeps the routing off its cells on
/// the layers that its bound stands for, but on its pins
/// (`proofs::reserved`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    None,
    TopPlate,
    BottomPlate,
    Spacing,
    Array,
    Reserved,
}

/// Two shapes that the separation proof doesn't hold apart
/// (failures.py's `Unseparated`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unseparated {
    pub first: String,
    pub first_layer: String,
    pub first_net: String,
    pub second: String,
    pub second_layer: String,
    pub second_net: String,
    pub by: By,
    pub gap: i64,
    pub statement: String,
    pub one_net: bool,
    /// Of `By::Reserved`, the instance of the row of cells whose cell the
    /// first stands over, "" of every other.
    pub cell: String,
}

/// What a proof lacks of the first pair of shapes (failures.py's
/// `Lacking`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lacking {
    Corner(Corner),
    Unfilled(Unfilled),
    Unseparated(Unseparated),
}

/// Two shapes that the separation proof lacks apart (results.py's `Lack`),
/// and whether their objects are a pair whose every relation the
/// differences ruled out before the solve (`ruled_out`), which no
/// completed order can keep apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lack {
    pub first: String,
    pub first_layer: String,
    pub second: String,
    pub second_layer: String,
    pub first_fill: String,
    pub second_fill: String,
    pub ruled_out: bool,
}

/// Every separation that one lowering's proof lacks (results.py's
/// `Unproven`): what it lacks of the first pair, every lack in the graph's
/// order, how many more pairs lack one, and where the first pair's objects
/// are a pair whose every relation the differences ruled out, that pair
/// with the rows that rule out each relation, which failures.py says in
/// place of the advice to add an order.
#[derive(Clone, Debug, PartialEq)]
pub struct Unproven {
    pub lacking: Lacking,
    pub lacks: Vec<Lack>,
    pub others: i64,
    pub ruled_out: Option<RuledOut>,
}

/// The class of a refusal that stays text (`Refused.kind`): a LayoutError
/// of the request, an UnspecifiedGeometry, or the lowering's own Fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedKind {
    Request,
    Geometry,
    Fault,
}

/// The class of another error of the request's values (`Invalid.kind`): a
/// CellError or a TechError.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidKind {
    CellError,
    TechError,
}

/// A kind of an item that an order names, by the IR's kinds, never a
/// client's syntax (lowering.proto's `OrderKinds`, failures.py's `Kind`): a
/// node by its kind, a segment, or an object by its role of its native row,
/// one of no row an object; in that order, the graph's: its nodes', then
/// its segments', then the roles' as the rows' objects follow each other
/// (graph_order.rs's `role_place`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    Pin,
    Junction,
    Via,
    Boundary,
    Segment,
    Bound,
    Rail,
    Metal,
    Support,
    Object,
}

impl ItemKind {
    /// Every kind, in their order.
    pub const ALL: [ItemKind; 10] = [
        ItemKind::Pin,
        ItemKind::Junction,
        ItemKind::Via,
        ItemKind::Boundary,
        ItemKind::Segment,
        ItemKind::Bound,
        ItemKind::Rail,
        ItemKind::Metal,
        ItemKind::Support,
        ItemKind::Object,
    ];

    /// Its word, as lowering.proto's `OrderKinds` and failures.py's `Kind`
    /// spell it: a node's kind as graph.proto's `Node` names it, a row's
    /// object's role as placed.proto's `Object.Role` does.
    pub fn name(self) -> &'static str {
        match self {
            ItemKind::Pin => "pin",
            ItemKind::Junction => "junction",
            ItemKind::Via => "via",
            ItemKind::Boundary => "boundary",
            ItemKind::Segment => "segment",
            ItemKind::Bound => "bound",
            ItemKind::Rail => "rail",
            ItemKind::Metal => "metal",
            ItemKind::Support => "support",
            ItemKind::Object => "object",
        }
    }

    /// The kind that `word` spells (`name`), None for a word of none.
    pub fn named(word: &str) -> Option<ItemKind> {
        ItemKind::ALL.into_iter().find(|k| k.name() == word)
    }
}

/// The pairs of one kind of item and another whose order a pass left open
/// (lowering.proto's `OrderKinds`): the two kinds, in `ItemKind`'s order,
/// how many pairs, and how many relations their solve chose among in all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderKinds {
    pub first: ItemKind,
    pub second: ItemKind,
    pub pairs: i64,
    pub relations: i64,
}

/// A pair whose order a pass left open (lowering.proto's `OpenPair`): its
/// two items, by the graph's names, the earlier in the graph's order first,
/// a straight run of several segments by its first; and how many relations
/// that keep them apart its solve chose among.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenPair {
    pub items: Vec<String>,
    pub relations: i64,
}

/// What a pass left open for its solve to choose, where its solve or its
/// proof met a limit on the metric's work (lowering.proto's
/// `OpenChoices`), so that a designer knows which choices to state:
/// counted from what the pass holds, each kind as its solve holds it. The
/// choices of vias' cuts that hold more than one option, by name, in their
/// order, and how many of them the heuristic mode narrowed; the pairs whose
/// order the solve chooses, by the kinds of their two items, the most pairs
/// first, and each, in the graph's order; the gaps between rows and between
/// frames that the solve widens; and the choices that `Constraints` holds
/// (`constraints::Chooses`) or the cuts' rows do, of the pads' sides; the
/// frame clearances, the sides on which two frames' shapes stand apart and
/// a pinned gap between frames' larger of the stated gap and the rules'; the
/// places by a matched group's gates, a side of a gate kept off under the
/// same metal or the keep-off, or a place over them under equal coverage;
/// and the latch-up steps, one for each choice of a step, which several
/// rows may share.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenChoices {
    pub rooms: Vec<String>,
    pub heuristic_rooms: i64,
    pub order_kinds: Vec<OrderKinds>,
    pub pairs: Vec<OpenPair>,
    pub row_gaps: i64,
    pub frame_gaps: i64,
    pub pad_sides: i64,
    pub frame_sides: i64,
    pub same_metal: i64,
    pub latch_up_steps: i64,
}

/// The pairs of `pairs`, each the kinds of its two items with how many
/// relations it had, grouped by those kinds, either way round, each group
/// its two kinds in `ItemKind`'s order, with how many pairs and relations
/// it holds: the most pairs first, groups of as many in their kinds'
/// order (`OpenChoices.order_kinds`).
pub fn order_kinds(pairs: &[(ItemKind, ItemKind, i64)]) -> Vec<OrderKinds> {
    let mut groups: BTreeMap<(ItemKind, ItemKind), (i64, i64)> = BTreeMap::new();
    for &(a, b, relations) in pairs {
        let group = groups.entry((a.min(b), a.max(b))).or_default();
        group.0 += 1;
        group.1 += relations;
    }
    let mut found: Vec<OrderKinds> = groups
        .into_iter()
        .map(|((first, second), (pairs, relations))| OrderKinds {
            first,
            second,
            pairs,
            relations,
        })
        .collect();
    // Stable, so that groups of as many pairs keep their kinds' order.
    found.sort_by_key(|g| std::cmp::Reverse(g.pairs));
    found
}

/// How a request of the lowering failed (lowering.proto's `Failure`).
/// Unanchored's names are sorted, as metric.py's `Unanchored` sorts them.
/// A work limit (metric.py's `WorkLimit`, its `OutOfBudget` where the
/// limit that it met is the budget) holds the pass whose metric met it,
/// and what met which limit, with what the metric's calls spent; and, where
/// the pass's solve or its proof met it, what the pass left open (`open`),
/// None elsewhere, as in a room's search of its gaps.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Constraint(ConstraintFailure),
    Unanchored(Vec<String>),
    BoxDependent(Vec<String>),
    Unproven(Unproven),
    WorkLimit {
        pass: Pass,
        limited: Limited,
        open: Option<OpenChoices>,
    },
    Refused {
        kind: RefusedKind,
        text: String,
    },
    Invalid {
        kind: InvalidKind,
        text: String,
    },
}

#[cfg(test)]
#[path = "failures_tests.rs"]
mod tests;
