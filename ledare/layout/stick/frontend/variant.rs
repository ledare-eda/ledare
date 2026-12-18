// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `Variant`: a stick diagram in one variant that passes every check,
//! which the lowering reads (proposals/done/stick.md, "The functions";
//! proposals/done/stick_blocks.md, "Scope").
//!
//! It holds the entries that exist in the variant and nothing else. Each
//! thing that exists has an [`Id`], its index in [`Variant::things`], and
//! every reference is to the one definition that exists. Each formula is its
//! value, and a keyword that is `None` or left out is its default. A thing
//! keeps its label and its place in the text, from which the lowering names
//! what it draws and reports at the diagram's places.

use std::fmt;

use formulas::EdgePin;

use crate::document::Span;
pub use crate::document::{PartEnd, PinEntry, PinFilter, PinFilterKind};

/// A thing of a variant: its index in [`Variant::things`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u32);

impl Id {
    /// Its index in [`Variant::things`].
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A stick diagram in a variant that passes every check.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    /// Every thing that exists, by its [`Id`]: rows, passive rows, rails,
    /// tracks, columns, wires, vias and frames.
    pub things: Vec<Thing>,
    /// The frames, left to right.
    pub frames: Vec<Id>,
    /// `align`: the edge at which the frames' rows stand level, if any.
    pub align: Option<Edge>,
    /// The straps that join things of two frames.
    pub straps: Vec<Strap>,
    /// Every statement but the symmetry statements and the `require`s, which
    /// hold.
    pub statements: Vec<Statement>,
    /// The points that no symmetry statement gives an image, though one
    /// compares them, and the free ends that the statements pair but none
    /// places, in the order of the text (stick_format.md, "The symmetry statements and
    /// their listed points").
    pub unpaired: Vec<Unpaired>,
    /// The pairs that the written order binds, which the lowering keeps
    /// (stick_format.md, "What the order binds"), as `resolve` judges them,
    /// frame by frame in the order of `columns` and of `rows`: the checks
    /// of `left_of` and `above` read the same rule, and the expansion
    /// states each as the graph's orders.
    pub bound: Vec<Bound>,
    /// Of the block's own layout, each subcell of the diagram's call tree in
    /// the variant, those that the block's layout calls and those that they
    /// call, at every level, resolved in its own scope, in the order of the
    /// text; a subcell's layout has none of its own here. A subcell whose
    /// call a `when` drops isn't drawn there, nor are those that it calls,
    /// and they aren't here.
    pub subcells: Vec<Subcell>,
    /// Of a subcell's layout, its part, which the centroid guard holds its
    /// share of each matched group to; None of the block's own layout.
    pub part: Option<crate::parts::Part>,
    /// The parts of the subcells that its rows of cells call, the level
    /// below its own, sorted by name, whose subtrees the centroid guard
    /// counts in those rows: of the whole file, those of its call tree; of
    /// a derived source, those that its scope gives.
    pub callees: Vec<crate::parts::Part>,
}

/// A subcell of the diagram in the variant: its layout resolved in its own
/// scope, its labels and formulas its own, and checked against the block's
/// circuit, with its part's ports as the ports, its level, and its part, a
/// cut of the block's circuit (stick_format.md, "Subcells").
#[derive(Clone, Debug, PartialEq)]
pub struct Subcell {
    /// Its name, its `def`'s.
    pub name: String,
    /// Its layout, of its own things.
    pub variant: Variant,
    /// Its level: 1 where the block's own layout calls it, k + 1 where a
    /// subcell of level k does.
    pub level: usize,
    /// Its part.
    pub part: crate::parts::Part,
}

impl Variant {
    /// The part of the subcell `name` that a row of cells of this layout
    /// calls: among its `callees`, or, of the whole file's block, its
    /// `subcells`.
    pub fn callee(&self, name: &str) -> Option<&crate::parts::Part> {
        (self.callees.iter())
            .chain(self.subcells.iter().map(|s| &s.part))
            .find(|p| p.name == name)
    }

    /// The nets of the pins that this layout makes, each once, sorted: those
    /// that a wire, a column, a rail or a strap pins, and the ports that a
    /// `pass_through` passes, its rows' cells' pins; a subcell's exports,
    /// which the row of cells that calls it takes as its contacts.
    pub fn exports(&self) -> Vec<String> {
        let mut nets: Vec<String> = self
            .things
            .iter()
            .filter_map(|thing| match &thing.def {
                Def::Wire(Wire {
                    net, pin: Some(_), ..
                })
                | Def::Rail(Rail {
                    net, pin: Some(_), ..
                })
                | Def::Column(Column {
                    net, pin: Some(_), ..
                }) => Some(net.clone()),
                _ => None,
            })
            .collect();
        for statement in &self.statements {
            if let StatementKind::PassThrough { ports, .. } = &statement.kind {
                nets.extend(ports.iter().cloned());
            }
        }
        // A strap that is a pin, of the layout's or of a frame's.
        let frames = self.things.iter().filter_map(|thing| match &thing.def {
            Def::Frame(frame) => Some(&frame.straps),
            _ => None,
        });
        for straps in std::iter::once(&self.straps).chain(frames) {
            nets.extend(
                straps
                    .iter()
                    .filter(|s| s.pin.is_some())
                    .map(|s| s.net.clone()),
            );
        }
        nets.sort();
        nets.dedup();
        nets
    }

    /// The thing `id`.
    pub fn thing(&self, id: Id) -> &Thing {
        &self.things[id.index()]
    }

    /// What a diagnostic or a report calls the thing `id`: its label, or its
    /// word where it has none.
    pub fn name(&self, id: Id) -> String {
        let thing = self.thing(id);
        match &thing.label {
            Some(label) => format!("`{label}`"),
            None => format!("a {}", thing.def.word()),
        }
    }

    /// The frame `id`.
    pub fn frame(&self, id: Id) -> &Frame {
        match &self.thing(id).def {
            Def::Frame(frame) => frame,
            other => panic!("{id:?} is a {}, not a frame", other.word()),
        }
    }

    /// The column `id`.
    pub fn column(&self, id: Id) -> &Column {
        match &self.thing(id).def {
            Def::Column(column) => column,
            other => panic!("{id:?} is a {}, not a column", other.word()),
        }
    }

    /// The via `id`.
    pub fn via(&self, id: Id) -> &Via {
        match &self.thing(id).def {
            Def::Via(via) => via,
            other => panic!("{id:?} is a {}, not a via", other.word()),
        }
    }

    /// The wire `id`.
    pub fn wire(&self, id: Id) -> &Wire {
        match &self.thing(id).def {
            Def::Wire(wire) => wire,
            other => panic!("{id:?} is a {}, not a wire", other.word()),
        }
    }

    /// The track `id`.
    pub fn track(&self, id: Id) -> &Track {
        match &self.thing(id).def {
            Def::Track(track) => track,
            other => panic!("{id:?} is a {}, not a track", other.word()),
        }
    }

    /// The rail `id`.
    pub fn rail(&self, id: Id) -> &Rail {
        match &self.thing(id).def {
            Def::Rail(rail) => rail,
            other => panic!("{id:?} is a {}, not a rail", other.word()),
        }
    }
}

/// A thing that exists in the variant.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Its label, if the text writes one.
    pub label: Option<String>,
    /// Its definition, label included.
    pub range: Span,
    /// The frame that it stands in, by its index in [`Variant::frames`]: a
    /// frame's own index for a frame, and for a wire or a via, its track's
    /// or its rail's, or that of the frame whose straps hold it; `None` for
    /// a via of a strap of the layout's, which joins two frames.
    pub frame: Option<usize>,
    /// What it is.
    pub def: Def,
}

/// What a thing is.
#[derive(Clone, Debug, PartialEq)]
pub enum Def {
    /// `frame(...)`.
    Frame(Frame),
    /// `row(...)`.
    Row(Row),
    /// `resistors(...)`.
    Resistors(Resistors),
    /// `capacitors(...)`.
    Capacitors(Capacitors),
    /// `capacitor_units(...)`.
    CapacitorUnits(CapacitorUnits),
    /// `diodes(...)`.
    Diodes(Diodes),
    /// `cells(...)`.
    Cells(Cells),
    /// `rail(...)`, a resistors' or a diodes' body too.
    Rail(Rail),
    /// `track(...)`.
    Track(Track),
    /// `column(...)`.
    Column(Column),
    /// `wire(...)`.
    Wire(Wire),
    /// A join with a column: `via(column, ...)`, or the column's bare name.
    Via(Via),
}

impl Def {
    /// The word that defines it.
    pub fn word(&self) -> &'static str {
        match self {
            Def::Frame(_) => "frame",
            Def::Row(_) => "row",
            Def::Resistors(_) => "resistors",
            Def::Capacitors(_) => "capacitors",
            Def::CapacitorUnits(_) => "capacitor_units",
            Def::Diodes(_) => "diodes",
            Def::Cells(_) => "cells",
            Def::Rail(_) => "rail",
            Def::Track(_) => "track",
            Def::Column(_) => "column",
            Def::Wire(_) => "wire",
            Def::Via(_) => "via",
        }
    }
}

/// A frame: rows and columns that stand together.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The columns and the bands' ends, left to right.
    pub columns: Vec<ColumnsEntry>,
    /// The rows, passive rows, rows of cells, rails and tracks, top to
    /// bottom: a row's own tracks, and a row of cells', are in its `above`
    /// and `below`, and a resistors' or a diodes' body in it.
    pub rows: Vec<Id>,
    /// The straps whose joins are all of this frame.
    pub straps: Vec<Strap>,
    /// Its symmetry statements.
    pub symmetry: Vec<Symmetry>,
}

/// An entry of a frame's `columns`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnsEntry {
    /// A column.
    Column(Id),
    /// `left_end(...)`: the left ends of these bands, which exist.
    LeftEnd(Vec<Id>),
    /// `right_end(...)`: the right ends of these bands, which exist.
    RightEnd(Vec<Id>),
}

/// A row's, a passive row's or a row of cells' pattern, in `place_rows`'s
/// syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// The pattern as written, which the rows' placement reads.
    pub text: String,
    /// The devices left of its `|`, or all of them where it has none, left
    /// to right, without the marks.
    pub left: Vec<String>,
    /// The devices right of its `|`, if it has one.
    pub right: Option<Vec<String>>,
}

impl Pattern {
    /// Its devices, left to right.
    pub fn devices(&self) -> impl Iterator<Item = &String> {
        self.left.iter().chain(self.right.iter().flatten())
    }

    /// The devices of a half, or of the whole row.
    pub fn half(&self, half: Option<Half>) -> Vec<&String> {
        match (half, &self.right) {
            (None, _) => self.devices().collect(),
            (Some(Half::Left), _) => self.left.iter().collect(),
            (Some(Half::Right), Some(right)) => right.iter().collect(),
            (Some(Half::Right), None) => Vec::new(),
        }
    }
}

/// `row(...)`: a row of transistors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Its pattern.
    pub pattern: Pattern,
    /// The tracks that may lie over it, above its middle, top to bottom.
    pub above: Vec<Id>,
    /// The tracks that may lie over it, below its middle, top to bottom.
    pub below: Vec<Id>,
    /// Which side its sources and drains are contacted from.
    pub sd: Side,
    /// The dummy fingers at each outer end.
    pub dummies: i64,
    /// Whether its end sources butt the taps beside them.
    pub butted: bool,
}

/// `resistors(...)`: a row of resistors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resistors {
    /// Its pattern.
    pub pattern: Pattern,
    /// The rail of its own tap, above or below it as `tap` says.
    pub body: Id,
    /// Which side of the resistors their own tap stands on.
    pub tap: Side,
    /// The units that it turns, each in the order written: a half turn,
    /// 180, stands a unit upside down, and a quarter turn, 90 or 270, lays
    /// it across.
    pub turned: Turned,
}

/// What a row turns: each unit or instance that it names, in the order
/// written, each once, and its counterclockwise turn in degrees, 90, 180 or
/// 270. A list's names turn 180.
pub type Turned = Vec<(String, i64)>;

/// `capacitors(...)`: a row of one capacitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capacitors {
    /// Its pattern.
    pub pattern: Pattern,
    /// The side of its top plates on which its bottom plate's cuts stand,
    /// `Edge::Left` or `Edge::Right`, as drawn before it is turned.
    pub contacts: Edge,
    /// Its capacitor's turn, once at most, 90, 180 or 270, the side of its
    /// cuts turning with it.
    pub turned: Turned,
}

/// `capacitor_units(...)`: a row of capacitor units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorUnits {
    /// Its pattern: its places, a capacitor's name or `-` at each, left to
    /// right, `|` the axis.
    pub pattern: Pattern,
    /// The side that its units' legs leave from, towards the channel where
    /// its feet's track stands.
    pub legs: Side,
    /// Its capacitors' turns, each once, 90, 180 or 270: every unit of one
    /// turned so about its own centre, its leg on the row's `legs` side.
    pub turned: Turned,
    /// Each net of its pads, the units' terminals a over their top plates,
    /// each once, sorted.
    pub pads: Vec<String>,
    /// Each net of its feet, the ends of the units' legs, their terminals
    /// b, each once, sorted.
    pub feet: Vec<String>,
}

impl CapacitorUnits {
    /// Whether its terminals of `net` are its units' feet.
    pub fn feet_of(&self, net: &str) -> bool {
        self.feet.iter().any(|n| n == net)
    }
}

/// `diodes(...)`: a row of one diode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diodes {
    /// Its pattern.
    pub pattern: Pattern,
    /// The rail of its own tap, below it: its body, the diode's terminal
    /// in the substrate or the well.
    pub body: Id,
}

/// `cells(...)`: a row of cells, the schematic's instances, each placed as
/// the cell that its block's own target drew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    /// Its pattern: its instances, left to right, `|` the axis; empty where
    /// it places a subcell.
    pub pattern: Pattern,
    /// The subcell that it places alone, by name, if it places one.
    pub subcell: Option<String>,
    /// Of a subcell's row, the nets of the pins that its subcell makes, each
    /// once, sorted: its contacts, as an instance's pins on its connections'
    /// nets are a row of instances' (stick_format.md, "Subcells").
    pub exports: Vec<String>,
    /// The tracks that may lie over it, above its middle, top to bottom.
    pub above: Vec<Id>,
    /// The tracks that may lie over it, below its middle, top to bottom.
    pub below: Vec<Id>,
    /// The instances that it mirrors left to right, before they are
    /// turned, in the order written, each once, or its subcell.
    pub mirrored: Vec<String>,
    /// The instances that it turns, each by 90, 180 or 270, or its subcell.
    pub turned: Turned,
}

/// `rail(...)`: a row of taps and its metal 1 rail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rail {
    /// Its net.
    pub net: String,
    /// Its joins: `contacts` first, then columns in the order of `columns`.
    pub joins: Vec<RailJoin>,
    /// The tap's rows of contacts.
    pub contact_rows: i64,
    /// The rail's width in nm; the PDK's where `None`.
    pub width: Option<i64>,
    /// The top rail of the ring that it is the bottom of.
    pub ring: Option<Id>,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// A rail's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RailJoin {
    /// A column that lands on it: a [`Via`].
    Via(Id),
    /// Contacts of the row above or below, strapped on metal 1 to it.
    Contacts(Contacts),
    /// Gate straps of the row above or below, strapped on metal 1 to it.
    Gate(Gate),
}

/// `track(...)`: one horizontal track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Its wires, left to right.
    pub wires: Vec<Id>,
    /// The row whose `above` or `below` it is in, and which; `None` for a
    /// track in `rows`, in the channel between rows.
    pub row: Option<(Id, Side)>,
}

/// `wire(...)`: one horizontal piece on its track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    /// Its track.
    pub track: Id,
    /// Its net.
    pub net: String,
    /// Its joins, left to right.
    pub joins: Vec<Item<Join>>,
    /// Its layer.
    pub layer: String,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// One join, or joins in square brackets, which stand among each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item<J> {
    /// One join.
    One(J),
    /// `[a, b, ...]`.
    Group(Vec<J>),
}

impl<J> Item<J> {
    /// Its joins.
    pub fn joins(&self) -> &[J] {
        match self {
            Item::One(join) => std::slice::from_ref(join),
            Item::Group(joins) => joins,
        }
    }
}

/// A wire's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Join {
    /// A column of the wire's net: a [`Via`].
    Via(Id),
    /// Every contact of a net in a row, a half or a passive row.
    Contacts(Contacts),
    /// A via on each gate strap of a net in a row or a half.
    Gate(Gate),
    /// `end()`, at its place in the text.
    End(Span),
}

/// A join with a column, `via(column, ...)` or the column's bare name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Via {
    /// The column.
    pub column: Id,
    /// What lists it: a wire or a rail, or `None` for a strap.
    pub of: Option<Id>,
    /// The room for cuts: its own `cuts`, else its wire's, rail's or strap's;
    /// `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
}

/// Whose contacts or gate straps: a row, a half of one, or a passive row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Of {
    /// The row or the passive row.
    pub band: Id,
    /// The half, if a half.
    pub half: Option<Half>,
}

/// `contacts(of, net)`, optionally narrowed by `only`/`without`, or a part of
/// it, `inner(contacts(...), n)` or `outer(...)`, which only a wire takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contacts {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The room for cuts at each; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set. A part's set is a half,
    /// and the parts of one set that a wire joins cover it exactly once.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]` on a row of schematic instances or
    /// a passive row; always `None` on a rail or with `parts`.
    pub pins: Option<PinFilter>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `gate(of, net)`, or a part of it, `inner(gate(...), n)` or
/// `outer(...)`, which only a wire takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The room for cuts at each; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The cuts of each head that it lands on; `None` where the rows draw
    /// two.
    pub head_cuts: Option<HeadCuts>,
    /// The parts taken of the set, as a `contacts` join's.
    pub parts: Vec<Part>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `contact_set(of, net)`, optionally narrowed by `only`/`without`, or a part
/// of it, `inner(set, n)` or `outer(set, n)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactSet {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set. A part's set is a half.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]` on a row of schematic instances or
    /// a passive row; always `None` with `parts`.
    pub pins: Option<PinFilter>,
    /// The whole reference, its words of parts included.
    pub range: Span,
}

/// `inner(set, n)` or `outer(set, n)`: of what it is taken of, the `n`
/// contacts or gate straps nearest to the frame's axis, or farthest from
/// it, as the rows place them; all but the `|n|` at the other end where `n`
/// is negative. Never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Which end it is counted from.
    pub end: PartEnd,
    /// How many.
    pub n: i64,
    /// The call.
    pub range: Span,
}

impl Part {
    /// What it takes, in words: "the 2 nearest the frame's axis", "all but
    /// the 1 farthest from it".
    pub fn words(&self) -> String {
        let (n, end) = if self.n > 0 {
            (format!("the {}", self.n), self.end)
        } else {
            (
                format!("all but the {}", self.n.unsigned_abs()),
                self.end.other(),
            )
        };
        match end {
            PartEnd::Inner => format!("{n} nearest the frame's axis"),
            PartEnd::Outer => format!("{n} farthest from the frame's axis"),
        }
    }

    /// Of `members`, contacts in the order of their distance from the
    /// frame's axis, nearest first, those that the part takes, in the same
    /// order; `None` where they are fewer than `|n|`, or as many with `n`
    /// negative, so that the part would take none.
    pub fn take<T: Copy>(&self, members: &[T]) -> Option<Vec<T>> {
        let count = usize::try_from(self.n.unsigned_abs()).ok()?;
        let len = members.len();
        let kept = if self.n > 0 {
            (count <= len).then_some(count)?
        } else {
            (count < len).then(|| len - count)?
        };
        Some(match self.end {
            PartEnd::Inner => members[..kept].to_vec(),
            PartEnd::Outer => members[len - kept..].to_vec(),
        })
    }
}

/// `column(...)`: one vertical wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its net.
    pub net: String,
    /// The contacts whose middle it stands on.
    pub over: Option<ContactSet>,
    /// Its layer.
    pub layer: String,
    /// Its width in nm; the layer's least where `None`.
    pub width: Option<i64>,
    /// The bands of its frame, each of which exists, that `columns` orders
    /// it on neither side of, in the order written (stick_format.md, "Row
    /// ends"): [`Variant::bound`] holds no pair of the column and one of
    /// them.
    pub unordered: Vec<Id>,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// A piece that is a pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pin {
    /// `pin = True`: the whole thing.
    Whole,
    /// `pin = edge`: from the edge to the nearest thing joined to it.
    Edge(Edge),
    /// `pin = [a, b]`: between two things joined to it.
    Between(Id, Id),
}

/// `strap(...)`: straight wire that takes no track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strap {
    /// Its net.
    pub net: String,
    /// Its joins.
    pub joins: Vec<Item<StrapJoin>>,
    /// Its layer.
    pub layer: String,
    /// Its pieces' width in nm, as graph.proto's `Segment.width` draws
    /// them; its net's on its layer where `None`.
    pub width: Option<i64>,
    /// Whether the text writes its layer, rather than taking m1 by default:
    /// a strap that is the pin of one terminal alone stands on the
    /// terminal's own metal, and a layer written otherwise is refused.
    pub layer_written: bool,
    /// The piece of it that is a pin: [`Pin::Whole`], all of it, or
    /// [`Pin::Between`] two columns that it joins; never an edge, as a
    /// strap runs on to none.
    pub pin: Option<Pin>,
    /// The call.
    pub range: Span,
}

impl Strap {
    /// The layer that its pieces stand on: its own, but a diode's, a row's
    /// contacts joined to its gate straps beside them, whose pieces stand
    /// on m1, as the expansion draws a diode whatever the strap's layer.
    pub fn pieces_layer(&self) -> &str {
        if self.is_diode() { "m1" } else { &self.layer }
    }

    /// Whether it is a diode: one row's contacts joined to its gate straps
    /// beside them, on m1.
    pub fn is_diode(&self) -> bool {
        let joins: Vec<&StrapJoin> = self.joins.iter().flat_map(Item::joins).collect();
        let sets: Vec<(Id, bool)> = joins
            .iter()
            .filter_map(|j| match j {
                StrapJoin::Contacts(c) => Some((c.of.band, false)),
                StrapJoin::Gate(g) => Some((g.of.band, true)),
                _ => None,
            })
            .collect();
        sets.len() == joins.len()
            && sets.iter().any(|&(_, gate)| gate)
            && sets.iter().all(|&(band, _)| band == sets[0].0)
    }

    /// The end of the rail that is the strap's join `k`, its joins counted
    /// one after another, brackets aside, so that an empty bracket counts
    /// none: where the strap lands on that rail (stick_format.md,
    /// "Straps"), the end on the side where its other joins stand, its right
    /// end where they are all written after the rail, its left where they
    /// are all written before; `None` where they stand on both sides of it,
    /// or where there are none, which the format defines no end for and the
    /// front end refuses. The front end's checks and points and Stick's
    /// expansion all read a landing's end here, so that they agree.
    pub fn landing_end(&self, k: usize) -> Option<Half> {
        let count: usize = self.joins.iter().map(|item| item.joins().len()).sum();
        match (k > 0, k + 1 < count) {
            (false, true) => Some(Half::Right),
            (true, false) => Some(Half::Left),
            _ => None,
        }
    }
}

/// A strap's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StrapJoin {
    /// A rail, which the strap lands on at its end.
    Rail(Landing),
    /// A column: a [`Via`].
    Via(Id),
    /// `contacts(of, net)`.
    Contacts(Contacts),
    /// `gate(of, net)`.
    Gate(Gate),
}

/// A strap's landing on a rail, the rail's bare name or `via(rail, cuts =
/// ...)` among its joins (stick_format.md, "Straps").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    /// The rail.
    pub rail: Id,
    /// The room for cuts at the landing's via: its own `cuts`, else its
    /// strap's; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The join, as the text writes it.
    pub range: Span,
}

/// A symmetry statement of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symmetry {
    /// Which.
    pub kind: SymmetryKind,
    /// Partner nets, each pair once as written; of `nets = schematic()`,
    /// each net of the statement's frame whose image under the schematic's
    /// pairs is another net, with that image, each pair once, the lesser
    /// net first, sorted.
    pub nets: Vec<(String, String)>,
    /// Partner columns, of `mirror_x` and `half_turn`.
    pub columns: Vec<(Id, Id)>,
    /// The lines between which it speaks, if not the whole frame.
    pub within: Option<(Id, Id)>,
    /// The track that a `mirror_y`'s axis lies on.
    pub about_track: Option<Id>,
    /// The row of cells, of a `mirror_y`'s `axis`, whose subcell is its own
    /// image top to bottom, whose own axis height the statement relies on
    /// for its frame's fill (stick_format.md, "Symmetry").
    pub axis_cells: Option<Id>,
    /// The two sets of contacts midway between whose first a `half_turn`'s
    /// centre is.
    pub about: Option<(ContactSet, ContactSet)>,
    /// The call.
    pub range: Span,
    /// The call as `print` writes it on one line, without its `when`, which
    /// names its correspondence (proposals/done/stick_blocks.md, "Naming").
    pub text: String,
    /// What `resolve` judges of it, which the expansion reads.
    pub judged: Judged,
}

/// What `resolve` judges of a symmetry statement on the text
/// (stick_format.md, "Symmetry"), which the expansion takes rather than
/// judging the text again (decisions/routing.md, "The expansion
/// takes the front end's judgements of the text from the `Variant`, ...").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// The points that are each other's images, each two once, and the
    /// points that are their own images, each paired with itself, in the
    /// order of their points. Of two sets of contacts or gate straps, the
    /// text says only that they are each other's images; which contact of
    /// one is which of the other's image is where the rows place them,
    /// which the expansion finds (stick_format.md, "Symmetry").
    pub images: Vec<(Point, Point)>,
    /// The lines between its `first` and `last` that have an image, each
    /// with its image, each two once and a line that is its own image with
    /// itself, top to bottom.
    pub lines: Vec<(Id, Id)>,
    /// Whether it turns top to bottom over lines that hold no band, as a
    /// crossing's tracks, whose centre across the lines no contacts give,
    /// so that its pairs alone place it.
    pub free: bool,
    /// The sets whose contacts may give its centre, the first that holds a
    /// contact and its image as placed giving it: of `about` on a
    /// `half_turn`, alone,
    /// as a written centre binds; else each set and its image among its
    /// points; and where only its centre
    /// across the columns is needed (`mirror_x`, or a centre free across the
    /// lines) and its points hold no set, each set of its frame's rows and
    /// its image across the columns.
    pub centres: Vec<Centre>,
}

/// Two sets of contacts or gate straps that are each other's images, whose
/// contacts give a symmetry statement's centre: of a written `about`, the
/// first of each; else a contact of `a` and its image in `b`, the contact
/// of `b` at its mirror place as the rows place them, which the expansion
/// finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Centre {
    /// The one set.
    pub a: Set,
    /// Its image.
    pub b: Set,
}

/// A point of the symmetry statements (stick_format.md, "Symmetry"): a
/// line and a place on it, where the written order puts it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// Its line.
    pub line: Line,
    /// Its place on the line.
    pub place: Place,
}

/// A line, or an edge of the cell beyond every line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Line {
    /// A band or a track.
    Line(Id),
    /// The cell's top or bottom edge.
    Edge(Edge),
}

/// A place on a line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A column.
    Column(Id),
    /// A net's contacts or gate straps in a row or a half: on the band's
    /// own line, the row's; on a track or a rail, the join that takes them.
    Set(Set),
    /// A wire's or a rail's end at an edge of the cell.
    Edge(Edge),
    /// A rail's end, where a strap lands.
    RailEnd(Id, Half),
    /// A wire's free end, at its left or right.
    End(Id, Half),
}

/// A net's contacts (`gate` false), a passive row's terminals among them,
/// or gate straps, in a row or a half.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Set {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// Whether they are gate straps.
    pub gate: bool,
}

impl Symmetry {
    /// The partner of `net`: itself where `nets` names none.
    pub fn partner<'a>(&'a self, net: &'a str) -> &'a str {
        for (a, b) in &self.nets {
            if a == net {
                return b;
            }
            if b == net {
                return a;
            }
        }
        net
    }

    /// The partner of column `id` under `columns`, if it names one.
    pub fn column(&self, id: Id) -> Option<Id> {
        self.columns.iter().find_map(|&(a, b)| {
            if a == id {
                Some(b)
            } else if b == id {
                Some(a)
            } else {
                None
            }
        })
    }
}

/// `mirror_x`, `mirror_y` or `half_turn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymmetryKind {
    /// Swaps left and right.
    MirrorX,
    /// Swaps up and down.
    MirrorY,
    /// Both.
    HalfTurn,
}

impl SymmetryKind {
    /// The word.
    pub fn word(self) -> &'static str {
        match self {
            SymmetryKind::MirrorX => "mirror_x",
            SymmetryKind::MirrorY => "mirror_y",
            SymmetryKind::HalfTurn => "half_turn",
        }
    }

    /// Whether it swaps left and right.
    pub fn swaps_x(self) -> bool {
        matches!(self, SymmetryKind::MirrorX | SymmetryKind::HalfTurn)
    }

    /// Whether it swaps up and down.
    pub fn swaps_y(self) -> bool {
        matches!(self, SymmetryKind::MirrorY | SymmetryKind::HalfTurn)
    }
}

/// A statement of the layout's, but `require`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Which, and its arguments' values.
    pub kind: StatementKind,
    /// Its `why`.
    pub why: Option<String>,
    /// The call.
    pub range: Span,
    /// Its text as `print` writes it, on one line, which names what the
    /// expansion makes of it and labels it in the lowering's reasons.
    pub text: String,
}

/// A pair that the written order binds (stick_format.md, "What the order
/// binds"): left to right, two columns whose metal overlaps in height and a
/// column against the ends of a band whose height it reaches, but one that
/// its `unordered` names ([`Column::unordered`]); top to
/// bottom, two tracks of a frame, a row's own among them, on each layer
/// where both have wires. A track against the bands is the order of the
/// frame's lines itself, which no pair here repeats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Two columns of one frame, `left` before `right` in its `columns`.
    Columns {
        /// The column written first.
        left: Id,
        /// The column written after it.
        right: Id,
        /// The layers on which their metal overlaps in height, in the
        /// order in which `left`'s metal meets them.
        layers: Vec<String>,
    },
    /// Two tracks of one frame, `upper` above `lower` in its lines.
    Tracks {
        /// The track above.
        upper: Id,
        /// The track below.
        lower: Id,
        /// Each wire of `upper` and wire of `lower` on one layer, and the
        /// layer.
        wires: Vec<(Id, Id, String)>,
    },
    /// A column and a band of its frame whose height the column reaches.
    End {
        /// The column.
        column: Id,
        /// The band.
        band: Id,
        /// Where `columns` puts the column against the band's ends.
        against: Against,
    },
}

/// Where `columns` puts a column against a band's ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    /// Before the band's `left_end`: left of the band.
    Left,
    /// Between its `left_end` and its `right_end`: within its width.
    Within,
    /// After its `right_end`: right of the band.
    Right,
}

/// A join that `no_end_pads`' `at` names, whose vias it releases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Released {
    /// A join with a column, `via(column, ...)` on a wire, a rail or a
    /// strap: its via there.
    Via(Id),
    /// A join on contacts or gate straps, or a part of one, or a strap's
    /// landing on a rail, `via(rail)`, by its place in the text, which the
    /// join's `range` is (a [`Contacts`]', a [`Gate`]'s or a
    /// [`Landing`]'s): the vias that it makes.
    Join {
        /// The join's place.
        range: Span,
        /// Its net.
        net: String,
    },
}

/// The statements, by word, each argument its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementKind {
    /// `spacing(a, b, times = k)`.
    Spacing {
        /// The first nets.
        a: Vec<String>,
        /// The second nets.
        b: Vec<String>,
        /// How many least spaces apart.
        times: i64,
    },
    /// `least_spaces(nets = [...], layers = [...])`: an empty list is none
    /// written.
    LeastSpaces {
        /// The nets; every net where empty.
        nets: Vec<String>,
        /// The layers; every metal where empty.
        layers: Vec<String>,
    },
    /// `least_widths(nets = [...], layers = [...])`: an empty list is none
    /// written.
    LeastWidths {
        /// The nets; every net where empty.
        nets: Vec<String>,
        /// The metals; every metal where empty.
        layers: Vec<String>,
    },
    /// `no_end_pads(nets = [...], layers = [...], at = [...])`: an empty
    /// list is none written.
    NoEndPads {
        /// The nets; every net where empty, and `at`'s joins' where `at`
        /// names some.
        nets: Vec<String>,
        /// The layers; every metal where empty.
        layers: Vec<String>,
        /// The joins whose vias alone it releases, in the order written;
        /// every via of its nets where empty.
        at: Vec<Released>,
    },
    /// `clear(first, last)`.
    Clear {
        /// The first band.
        first: Id,
        /// The last band, the first where only one is written.
        last: Id,
    },
    /// `same_metal(devices, coverage = ...)`.
    SameMetal {
        /// The devices.
        devices: Vec<String>,
        /// The coverage.
        coverage: Coverage,
    },
    /// `min_width(nets, value, layers = [...])`.
    Width {
        /// The nets.
        nets: Vec<String>,
        /// The width in nm.
        value: i64,
        /// The metals; every metal from m2 up where `None`.
        layers: Option<Vec<String>>,
    },
    /// `shield(net, by = net)`.
    Shield {
        /// The shielded net.
        net: String,
        /// The shield's net.
        by: String,
    },
    /// `allow_unrelated_conductors(devices)`.
    AllowUnrelatedConductors {
        /// The devices.
        devices: Vec<String>,
    },
    /// `abut(edge, ...)`.
    Abut {
        /// The edges.
        edges: Vec<Edge>,
    },
    /// `pins_at(pins)`.
    PinsAt {
        /// Each pin's place.
        pins: Vec<EdgePin>,
    },
    /// `single_cuts(nets)`.
    SingleCuts {
        /// The nets.
        nets: Vec<String>,
    },
    /// `left_of(a, b, layers = [...])`.
    LeftOf {
        /// What stands left.
        a: Id,
        /// What stands right.
        b: Id,
        /// The layers; every layer that both have metal on where `None`.
        layers: Option<Vec<String>>,
    },
    /// `left_of(column, set)` or `left_of(set, column)`: a column beside
    /// each contact of a set or a part of one, against its support, on
    /// every layer.
    LeftOfContacts {
        /// The column.
        column: Id,
        /// The contacts.
        contacts: ContactSet,
        /// Whether the column stands left of them.
        column_first: bool,
    },
    /// `above(a, b, layers = [...])`.
    Above {
        /// What stands above.
        a: Id,
        /// What stands below.
        b: Id,
        /// The layers.
        layers: Option<Vec<String>>,
    },
    /// `least_gap(a, b, length)`.
    LeastGap {
        /// One neighbour.
        a: Id,
        /// The other.
        b: Id,
        /// The gap in nm.
        length: i64,
    },
    /// `exact_gap(a, b, length)`.
    ExactGap {
        /// One neighbour.
        a: Id,
        /// The other.
        b: Id,
        /// The gap in nm.
        length: i64,
    },
    /// `most_gap(a, b, length)`: two columns' centre lines at most
    /// `length` nm apart across x, or two joins', vias', points at most
    /// `length` nm apart up and down, which the expansion states as the
    /// graph's `Distance`.
    MostGap {
        /// One column, or one join.
        a: Id,
        /// The other.
        b: Id,
        /// The most, in nm.
        length: i64,
    },
    /// `meet(a, b)`: two sets of pins of one net, of neighbouring rows of
    /// cells of one frame, `a`'s row right above `b`'s, which stand at one
    /// place across and are joined by touching. The rows' placement places
    /// them (declarations.proto's `Meet`), and the drawing step checks that
    /// they touch.
    Meet {
        /// The pins of the row above, a whole set.
        a: ContactSet,
        /// The pins of the row below, a whole set.
        b: ContactSet,
    },
    /// `line_up(a, b)`: two sets of pins of one net, of rows of cells of
    /// one frame, in either order and with any rows between: the rows'
    /// placement moves `b`'s row, or `b`'s half of a mirrored row with its
    /// image, across so that the middle of `b`'s pins stands at the middle
    /// of `a`'s (declarations.proto's `LineUp`). It joins nothing, and
    /// nothing after the placement reads it.
    LineUp {
        /// The pins of the row that stands, a whole set.
        a: ContactSet,
        /// The pins of the row, or of the half, that moves, a whole set.
        b: ContactSet,
    },
    /// `pass_through(row, ...)`: each port that nothing in the diagram
    /// pins takes these rows of cells' cells' pins of its net, where they
    /// stand, as this cell's pins.
    PassThrough {
        /// The rows of cells, in the order written.
        rows: Vec<Id>,
        /// The ports that it passes, sorted: each port of the schematic
        /// that no wire, column, rail or strap of the diagram pins and that
        /// an instance of `rows` joins.
        ports: Vec<String>,
    },
    /// `exclude_fill(row, ...)`: these rows of cells' cells and passive rows'
    /// devices stated as `Layout.exclude_fill` states placed blocks and
    /// devices, kept from the fill, its `why` the statement's.
    ExcludeFill {
        /// The rows of cells, resistors or capacitors, in the order written.
        rows: Vec<Id>,
    },
    /// `align_axes(item, ...)`: align these frames' horizontal (`mirror_y`)
    /// axes and rails at one height across frames side by side.
    AlignAxes {
        /// The frames and rails, in the order written.
        items: Vec<Id>,
    },
}

/// A point that the symmetry statements that compare it give no image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unpaired {
    /// Where the text writes what makes the point: a join, an `end()`, a
    /// column's definition at its end, a row's at its contacts.
    pub range: Span,
    /// What the point is, in the diagram's names.
    pub point: String,
    /// The statements that compare it, by their places in the text; of a
    /// free end that no statement places, those that pair it, each with an
    /// end.
    pub statements: Vec<Span>,
    /// Why it is listed.
    pub kind: Listed,
    /// Optional suggestion when a `mirror_y` leaves a column point unpaired
    /// despite an unpaired column of the partner net matching at the image
    /// line.
    pub hint: Option<String>,
}

/// Why a point is listed among a variant's points that the
/// symmetry statements leave alone (stick_format.md, "The symmetry
/// statements and their listed points").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// A point that no statement that compares it gives an image.
    NoImage,
    /// A free end that the statements pair, but only with free ends, which
    /// places neither: no statement gives it a join with a column as its
    /// image, at whose mirror place it would stand (stick_format.md, "Free
    /// ends"), so its length is the lowering's: the current lowering's
    /// reaching ends draw it toward its image, out as far as the rules allow
    /// where the image lies ahead of it, back to its last join where behind.
    Unplaced,
}

/// An edge of the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Edge {
    /// `"top"`.
    Top,
    /// `"bottom"`.
    Bottom,
    /// `"left"`.
    Left,
    /// `"right"`.
    Right,
}

impl Edge {
    /// The edge named `name`.
    pub fn new(name: &str) -> Option<Edge> {
        match name {
            "top" => Some(Edge::Top),
            "bottom" => Some(Edge::Bottom),
            "left" => Some(Edge::Left),
            "right" => Some(Edge::Right),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
}

impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `"up"` or `"down"`; of a track in a row, whether it is in its `above`
/// (`Up`) or its `below` (`Down`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Up.
    Up,
    /// Down.
    Down,
}

/// `left(row)` or `right(row)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Half {
    /// Left of the `|`.
    Left,
    /// Right of it.
    Right,
}

impl Half {
    /// The other half.
    pub fn other(self) -> Half {
        match self {
            Half::Left => Half::Right,
            Half::Right => Half::Left,
        }
    }
}

/// The room for cuts in a via.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cuts {
    /// `"one"`.
    One,
    /// `"two_x"`: two, side by side left to right.
    TwoX,
    /// `"two_y"`: two, one above the other.
    TwoY,
}

impl Cuts {
    /// The value named `name`.
    pub fn new(name: &str) -> Option<Cuts> {
        match name {
            "one" => Some(Cuts::One),
            "two_x" => Some(Cuts::TwoX),
            "two_y" => Some(Cuts::TwoY),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            Cuts::One => "one",
            Cuts::TwoX => "two_x",
            Cuts::TwoY => "two_y",
        }
    }
}

/// The cuts of a gate's head that a gate join states (`head_cuts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeadCuts {
    /// `"one"`: the head holds one cut, on every cut layer of its stack.
    One,
}

impl HeadCuts {
    /// The value named `name`.
    pub fn new(name: &str) -> Option<HeadCuts> {
        match name {
            "one" => Some(HeadCuts::One),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            HeadCuts::One => "one",
        }
    }
}

/// A `same_metal`'s coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// `"none"`: no metal over the gates.
    None,
    /// `"equal"`: the same share of each one's gates under each metal.
    Equal,
}
