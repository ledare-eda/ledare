//! The lowering's failures as values: what a request's result holds where
//! the lowering failed (lowering.proto's `Failure`), each failure by its
//! fields, from which the caller's side raises it again of its class
//! (decisions/authored_routing.md, "A lowering's failure holds as records
//! what its passes composed as words, ..."): a ConstraintError
//! (`ConstraintFailure`), the metric's Unanchored and BoxDependent, an
//! Unproven with what it lacks (`Lacking`, `Lack`) and the pair ruled out
//! that its first lack's objects are (`results::RuledOut`), a work limit or
//! the budget run out, with its pass, what met which limit and what the
//! calls spent (the crate `work`'s `Pass` and `Limited`), and the failures
//! that stay text, refused or invalid, by their class. The caller's side
//! renders the text of a failure from its fields (failures.py, and
//! metric.py's `describe` of a conflict and of a room), and the lowering
//! writes none of it; the crate `messages` decodes a failure from its
//! message and writes it (`encoding`).

use std::collections::BTreeSet;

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
/// nothing, a capacitor's top or bottom plate, a spacing, an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    None,
    TopPlate,
    BottomPlate,
    Spacing,
    Array,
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

/// How a request of the lowering failed (lowering.proto's `Failure`).
/// Unanchored's names are sorted, as metric.py's `Unanchored` sorts them.
/// A work limit (metric.py's `WorkLimit`, its `OutOfBudget` where the
/// limit that it met is the budget) holds the pass whose metric met it,
/// and what met which limit, with what the metric's calls spent.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Constraint(ConstraintFailure),
    Unanchored(Vec<String>),
    BoxDependent(Vec<String>),
    Unproven(Unproven),
    WorkLimit { pass: Pass, limited: Limited },
    Refused { kind: RefusedKind, text: String },
    Invalid { kind: InvalidKind, text: String },
}
