// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's requests as values: a first request (`Request`), its
//! schematic (`Circuit`) and what is drawn before the routing (`Placed`), a
//! drawing request (`Drawing`) and a room's request (`RoomRequest`), as
//! lowering.proto's messages hold them, with the rule by which a
//! request completes the orders that the graph leaves open (`Rule`); the
//! edge of a cell that a port declares or that the cell abuts at is the
//! crate `shapes`' (`Edge`, cell.py's). The PDK's descriptor, the
//! schematic's module and the graph are their messages, which the lowering
//! reads as they are; the statements are the crate `statements`' `Stated`,
//! and the native rows and the objects `lowered_rows`' records. Its
//! mappings keep their order of insertion (`exact::Ordered`), which their
//! messages keep and by which the lowering's errors name the first stale
//! pin or bad object (decisions/routing.md, "The lowering's
//! requests and its results, ... are messages ..."). The crate `messages`
//! decodes each from its message (lowering.proto's `Request`, `Drawing` and
//! `RoomRequest`), refusing what the records can't hold or the lowering
//! would read wrongly, as messages.py did.

use std::collections::{BTreeSet, HashSet};

use circuit_rust_proto::ledare::Module;
use conflicts::{Conflict, Parts};
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use lowered_rows::{Object, Rows};
use pdk_rust_proto::ledare::Pdk;
use results::{Crossing, Decision};
pub use shapes::Edge;
use shapes::Shape;
use statements::Stated;

/// The rule by which a request completes the orders that the graph leaves
/// open (`Rule`, decisions/routing.md, "Every layout
/// completes its orders in the lowering's solve, ..."): the IR's, every
/// relation that keeps two objects apart, none preferred, by line first; or
/// the IR's with each pair's relations reversed, under which
/// framework_tests's soundness test lowers the blocks' layouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Rule,
    Reversed,
}

impl Rule {
    /// The rule as request.py's `Rule` named it: "rule" or "reversed".
    pub fn name(self) -> &'static str {
        match self {
            Rule::Rule => "rule",
            Rule::Reversed => "reversed",
        }
    }
}

/// The schematic that a request draws (`Circuit`): its name; its module,
/// whose netlist gives the nets in their order and the devices and intents
/// that the statements read, and whose ports the lowering checks its exports
/// against; the edges that its ports declare, by port; and whether it draws
/// a subcell's own drawing, a cut of the block's circuit, whose statement
/// of the same metal may name part of a matched group (`cut`).
#[derive(Clone, Debug)]
pub struct Circuit {
    pub name: String,
    pub module: Module,
    pub edges: Ordered<String, Edge>,
    pub cut: bool,
}

/// What is drawn before the routing that a request draws (`Placed`): every
/// shape drawn so far and their extent, None where nothing is; the edges at
/// which the cell abuts its neighbours; the parameters' pins' places on the
/// edges, by port; the terminals of the matched passives, each once, a
/// set; whether the cell is finished; and the native rows, None where there
/// are none.
#[derive(Clone, Debug)]
pub struct Placed {
    pub shapes: Vec<Shape>,
    pub extent: Option<Rect>,
    pub abutting: BTreeSet<Edge>,
    pub pin_positions: Ordered<String, i64>,
    pub matched_terminals: HashSet<Shape>,
    pub frozen: bool,
    pub native_rows: Option<Rows>,
}

/// What the lowering's first request reads (`Request`, `passes::first`):
/// the rules, the PDK's descriptor, from which it builds its `Tech`; the
/// circuit; the techniques stated of the layout; what is drawn before the
/// routing; the graph, with the pins that it lands on and the objects that
/// it keeps its shapes from, None where the request gives none; whether the
/// gaps that the layout pins may widen in the room of a conflict (`widen`),
/// which its caller reads; the rule by which it completes the orders
/// that the graph leaves open (`completion`); and the parts of the drawing
/// that a conflict's narrowing drops whole before rows (`parts`), none
/// where the request gives none.
#[derive(Clone, Debug)]
pub struct Request {
    pub rules: Pdk,
    pub circuit: Circuit,
    pub stated: Vec<Stated>,
    pub placed: Placed,
    pub graph: Graph,
    pub pins: Ordered<String, Shape>,
    pub objects: Option<Ordered<String, Object>>,
    pub widen: bool,
    pub completion: Rule,
    pub parts: Parts,
}

/// The lowering's drawing request (`Drawing`, `passes::drawing`): the first
/// request whole, its decision, and the native rows that the caller placed
/// at the decision's gaps, with the shapes drawn so far as the rows stand
/// there and their extent, which placing the rows again changes.
#[derive(Clone, Debug)]
pub struct Drawing {
    pub first: Request,
    pub decision: Decision,
    pub native_rows: Rows,
    pub shapes: Vec<Shape>,
    pub extent: Option<Rect>,
}

/// The room's request (`RoomRequest`, `passes::room_of`): the failed first
/// request, its conflict, the orders that it stated of those that a picture
/// leaves open, and the shapes that its discovery found to cross a matched
/// band.
#[derive(Clone, Debug)]
pub struct RoomRequest {
    pub request: Request,
    pub conflict: Conflict,
    pub orders: Vec<SpatialOrder>,
    pub crossings: BTreeSet<Crossing>,
}
