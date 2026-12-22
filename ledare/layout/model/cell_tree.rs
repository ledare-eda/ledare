// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cells' message read as a tree of cells in Rust, with no Python
//! (proposals/done/layout_in_rust.md, step 2, "children's cells"): a library
//! (cell.proto's `Library`, which a layout's action writes) made into its top
//! cell and the cells that it places, each once, as cell.py's `from_library`
//! made them, with `walk` and `flat` as `Cell.walk` and `Cell.flat` give them,
//! each cell's place in the top (`placed`), a placed block's nets named as
//! cell.py's `Nets` names them (`Nets`) and as the flat netlist names them
//! (`flat_name`), a cell drawn elsewhere (`external`) and a record's
//! rectangle (`rect`). What reads a drawn cell without drawing, sign-off's
//! checks and the drawing program's children, reads it so (decisions/
//! layout_library.md, the step-2 entry).
//!
//! The message is read by buffa's generated types (`cell_rust_proto`), as
//! Ledare's Rust reads protobuf, records and all, each record typed. The
//! library's own reader (`cell_library::read_library`), which reads the
//! drawing alone and leaves the records to cell.py, is the extension's, for
//! `from_library`; a test holds the two to the same cells, names and
//! placements of every cells file that it reads.
//!
//! A cell is made, and refused, as `from_library` made it, in its order: its
//! pins' rectangles read, then its shapes'; then each cell that it places made
//! before it is placed, an instance's name and its turn checked as
//! `Cell.place` and `Transform` checked them; then its records, checked as
//! `Cell._read_records` read them.

use buffa::DefaultInstance;
use cell_flat::{InstanceRead, Placed, Reader, Stepped, Stop, Walk};
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, GuardRing, Library, NamedCut, Shape, cell,
};
use circuit_rust_proto::ledare::{device, port};
use geometry::{Empty, Rect, Transform, Unturned};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::rc::Rc;

#[cfg(test)]
#[path = "cell_tree_tests.rs"]
mod tests;

#[path = "cell_tree_nets.rs"]
mod nets;
pub use nets::{At, Nets};

/// Why a library isn't made into a tree, each as the Python's
/// `Library.FromString` and `from_library` refused it: its type's name
/// (`kind`) and its words (`Display`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The bytes aren't a `Library` that this reads (see `Tree::read`).
    Decode,
    /// A cell that the library places or names as its top isn't in it.
    NoCell(String),
    /// A pin's, a shape's or a record's rectangle is empty.
    Empty(Rect),
    /// A cell places two instances of one name.
    Twice { cell: String, name: String },
    /// A placement's or a subcell's turn is none of the four.
    Unturned(i64),
    /// Cells that place each other.
    Cycle,
    /// A cell's dummy that isn't a MOSFET (`Cell.dummy`).
    NotMosfet { dummy: String, cell: String },
    /// A cell records that it abuts at an edge of none of the four sides.
    NoEdge { cell: String, edge: i32 },
}

impl Refusal {
    /// The name of the Python error that `Library.FromString` or
    /// `from_library` raised.
    pub fn kind(&self) -> &'static str {
        match self {
            Refusal::Decode => "DecodeError",
            Refusal::NoCell(_)
            | Refusal::Twice { .. }
            | Refusal::NotMosfet { .. }
            | Refusal::NoEdge { .. } => "CellError",
            Refusal::Empty(_) | Refusal::Unturned(_) => "ValueError",
            Refusal::Cycle => "RecursionError",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Decode => write!(f, "Error parsing message with type 'ledare.Library'"),
            Refusal::NoCell(name) => write!(f, "the library has no cell {name}"),
            Refusal::Empty(rect) => write!(f, "{}", Empty(*rect)),
            Refusal::Twice { cell, name } => write!(f, "{cell} already has an instance {name}"),
            Refusal::Unturned(rotation) => write!(f, "{}", Unturned(*rotation)),
            Refusal::Cycle => write!(f, "maximum recursion depth exceeded"),
            Refusal::NotMosfet { dummy, cell } => {
                write!(f, "dummy {dummy} of {cell} is not a MOSFET")
            }
            Refusal::NoEdge { cell, edge } => {
                write!(f, "{cell} records that it abuts at no edge ({edge})")
            }
        }
    }
}

impl std::error::Error for Refusal {}

/// A shape placed past the 64 bits that a `Rect` holds at some level, as
/// the Python's `Cell.flat` refused it there (OverflowError).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;

impl fmt::Display for Overflow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a coordinate past the 64 bits that a Rect or a Transform holds"
        )
    }
}

impl std::error::Error for Overflow {}

/// An instance of a made cell: its name, the place of the made cell that it
/// places, and its transform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub name: String,
    pub cell: usize,
    pub transform: Transform,
}

/// A cell made of its message: the message's place among the library's
/// cells, its shapes' rectangles, in its message's order, and its instances,
/// in their order.
#[derive(Clone, Debug)]
pub struct Made {
    pub message: usize,
    pub rects: Vec<Rect>,
    pub instances: Vec<Instance>,
}

/// A library made into its top cell and the cells that it places, each
/// once, as `from_library` made them: the library, and the cells made, the
/// top first, at 0, then each in the order that the making began it.
pub struct Tree {
    library: Library,
    made: Vec<Made>,
    /// The bytes that the library was read of, and where each of its cells'
    /// messages stands in them, in the library's order.
    bytes: Vec<u8>,
    messages: Vec<std::ops::Range<usize>>,
}

/// A name, as the making looks one up by its hash; a test counts the
/// comparisons that find one equal to another.
#[derive(Clone, Copy, Hash)]
struct Name<'a>(&'a str);

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The frames that the shapes' paths have read on this thread.
    static FRAMES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl PartialEq for Name<'_> {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(test)]
        COMPARED.with(|compared| compared.set(compared.get() + 1));
        self.0 == other.0
    }
}

impl Eq for Name<'_> {}

/// A cell that the making has begun: its place among the cells made, its
/// name, its geometry (None for a cell drawn elsewhere or of no body), how
/// many of its placements it has placed, and the names placed.
struct Begun<'l> {
    at: usize,
    name: &'l str,
    geometry: Option<&'l Geometry>,
    next: usize,
    named: HashSet<Name<'l>>,
}

impl Tree {
    /// The tree of `library`, the bytes of a `Library`, as `from_library`
    /// made it of the message that `Library.FromString` parsed of them.
    ///
    /// The bytes are read as protobuf reads them, to the depth that it reads
    /// (`build_decode::DEPTH`, which the comparison test holds to the same outcome
    /// as `Library.FromString` at every depth around it), with no bound of buffa's own on their unknown fields or
    /// their elements, which protobuf hasn't, but in three things that no
    /// writer of protobuf writes (decisions/layout_library.md, the step-2
    /// entry). buffa refuses two that protobuf reads: a field of a number
    /// that the schema knows, in another wire type, which protobuf keeps as
    /// unknown, and a varint of ten bytes whose last holds bits past 64,
    /// which protobuf drops. And it reads one that protobuf refuses: a tag
    /// of six to ten bytes whose value holds 32 bits, which it reads as the
    /// tag in its fewest bytes, where protobuf refuses a tag past five.
    ///
    /// The tree keeps `bytes` themselves, not a copy (`bytes`).
    pub fn read(bytes: Vec<u8>) -> Result<Tree, Refusal> {
        let library = Tree::decoded(&bytes)?;
        Tree::of(library, bytes)
    }

    /// The `Library` of `bytes`, as `read` decodes it.
    pub fn decoded(bytes: &[u8]) -> Result<Library, Refusal> {
        build_decode::decode(bytes).map_err(|_| Refusal::Decode)
    }

    /// The tree of `library`, which `decoded` decoded of `bytes`, as `read`
    /// makes it, keeping `bytes`.
    pub fn of(library: Library, bytes: Vec<u8>) -> Result<Tree, Refusal> {
        // Each cell's message where it stands, as buffa read it: one of
        // field 1 each, in their order.
        let messages = cells_read(&bytes).ok_or(Refusal::Decode)?;
        if messages.len() != library.cells.len() {
            return Err(Refusal::Decode);
        }
        let made = Tree::made(&library)?;
        Ok(Tree {
            library,
            made,
            bytes,
            messages,
        })
    }

    /// The message of the cell made at `at`, as the library held its bytes,
    /// unknown fields and all: what a program that places the cell writes
    /// back as it read it, and fingerprints, never decoded and written
    /// again (decisions/layout_library.md, the step-2 entry).
    pub fn bytes(&self, at: usize) -> &[u8] {
        &self.bytes[self.messages[self.made[at].message].clone()]
    }

    /// The cells of `library` that its top places, each made once, in the
    /// order that `from_library` began them, by a walk of a stack of its
    /// own: each cell begun (its pins' and shapes' rectangles read), then
    /// each cell that it places made before it is placed, in its
    /// placements' order, then its records checked; a cell met again on the
    /// walk's own path, cells that place each other, the Python's
    /// RecursionError.
    fn made(library: &Library) -> Result<Vec<Made>, Refusal> {
        let mut messages: HashMap<Name<'_>, usize> = HashMap::new();
        for (at, message) in library.cells.iter().enumerate() {
            // The last of a name, as the extension's map kept it.
            messages.insert(Name(&message.name), at);
        }
        let mut made: Vec<Made> = Vec::new();
        let mut done: HashMap<Name<'_>, usize> = HashMap::new();
        let mut active: HashSet<Name<'_>> = HashSet::new();
        let top = library.top.as_str();
        let mut stack = vec![Tree::begin(library, &messages, &mut made, top)?];
        active.insert(Name(top));
        while let Some(frame) = stack.last_mut() {
            let placement = frame
                .geometry
                .and_then(|geometry| geometry.placements.get(frame.next));
            let Some(placement) = placement else {
                let Some(frame) = stack.pop() else { break };
                if let Some(geometry) = frame.geometry {
                    records(frame.name, geometry)?;
                }
                active.remove(&Name(frame.name));
                done.insert(Name(frame.name), frame.at);
                continue;
            };
            let child = placement.cell.as_str();
            let Some(&placed) = done.get(&Name(child)) else {
                if !active.insert(Name(child)) {
                    return Err(Refusal::Cycle);
                }
                let begun = Tree::begin(library, &messages, &mut made, child)?;
                stack.push(begun);
                continue;
            };
            // `Cell.place`, then `Transform`, as `from_library` placed it.
            if !frame.named.insert(Name(&placement.name)) {
                return Err(Refusal::Twice {
                    cell: frame.name.to_string(),
                    name: placement.name.clone(),
                });
            }
            let transform = Transform::checked(
                placement.x,
                placement.y,
                i64::from(placement.rotation),
                placement.mirror,
            )
            .map_err(|Unturned(rotation)| Refusal::Unturned(rotation))?;
            made[frame.at].instances.push(Instance {
                name: placement.name.clone(),
                cell: placed,
                transform,
            });
            frame.next += 1;
        }
        Ok(made)
    }

    /// The cell named `name` begun, as `from_library` began it: its
    /// message, the last of its name, else the Python's CellError; its
    /// pins' rectangles, then its shapes', each refused where it is empty.
    fn begin<'l>(
        library: &'l Library,
        messages: &HashMap<Name<'l>, usize>,
        made: &mut Vec<Made>,
        name: &'l str,
    ) -> Result<Begun<'l>, Refusal> {
        let Some(&message) = messages.get(&Name(name)) else {
            return Err(Refusal::NoCell(name.to_string()));
        };
        let cell = &library.cells[message];
        let (geometry, pins) = match &cell.body {
            Some(cell::Body::ExternalGds(external)) => (None, external.pins.as_slice()),
            Some(cell::Body::Geometry(geometry)) => (Some(&**geometry), geometry.pins.as_slice()),
            None => (None, &[][..]),
        };
        for pin in pins {
            rect_of(pin.rect.as_option())?;
        }
        let mut rects = Vec::new();
        if let Some(geometry) = geometry {
            rects.reserve(geometry.shapes.len());
            for shape in &geometry.shapes {
                rects.push(rect_of(shape.rect.as_option())?);
            }
        }
        made.push(Made {
            message,
            rects,
            instances: Vec::new(),
        });
        Ok(Begun {
            at: made.len() - 1,
            name,
            geometry,
            next: 0,
            named: HashSet::new(),
        })
    }

    /// The library that the tree was read of.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// The cells made, the top first.
    pub fn cells(&self) -> &[Made] {
        &self.made
    }

    /// The message of the cell made at `at`.
    pub fn message(&self, at: usize) -> &CellMessage {
        &self.library.cells[self.made[at].message]
    }

    /// The name of the cell made at `at`.
    pub fn name(&self, at: usize) -> &str {
        &self.message(at).name
    }

    /// The geometry of the cell made at `at`, its drawing and its records;
    /// an empty one for a cell drawn elsewhere or of no body.
    pub fn geometry(&self, at: usize) -> &Geometry {
        match &self.message(at).body {
            Some(cell::Body::Geometry(geometry)) => geometry,
            _ => Geometry::default_instance(),
        }
    }

    /// Of the cell made at `at`, where it was drawn elsewhere, its GDS and
    /// the cell in it, as `Cell.external` holds them; None for a cell
    /// drawn here.
    pub fn external(&self, at: usize) -> Option<(&[u8], &str)> {
        match &self.message(at).body {
            Some(cell::Body::ExternalGds(external)) => {
                Some((external.gds.as_slice(), external.cell.as_str()))
            }
            _ => None,
        }
    }

    /// The cell made at `at`, the top's 0, and the cells placed in it, at
    /// every level, each with its path, as `Cell.walk` of that cell gives
    /// them: depth first, in the order they were placed, its own path
    /// `path`.
    pub fn walk(&self, at: usize, path: &str) -> Cells<'_> {
        Cells {
            tree: self,
            walk: Walk::new(at, Rc::from(path), at),
        }
    }

    /// The cell made at `at` and the cells placed in it, at every level, as
    /// `walk` gives them, each with where it stands in that cell: its
    /// instances' transforms composed from its own up, each followed by the
    /// one that placed it (`Transform.then`), the cell's own the identity,
    /// as a caller of `Cell.walk` composed them (passive_units.py's
    /// `_placements`); None where a composition's offset, its own or one
    /// above it, passes 64 bits, as `then` refused it, and the walk goes on
    /// past it.
    ///
    /// Each cell walked is given with its own transform, two of one path
    /// among them, where `_placements` keeps them in a dict by their paths,
    /// whose last of a path stands for both: a caller that looks a path up
    /// keeps the last, as `Nets` names a path by the last visited. Each
    /// path is made whole, as `walk`'s are, so that a chain of named
    /// instances makes paths whose lengths add up as the square of its
    /// depth, as the Python's did.
    pub fn standing(&self, at: usize, path: &str) -> Standing<'_> {
        Standing {
            tree: self,
            walk: Walk::new(at, (Rc::from(path), Some(IDENTITY)), at),
        }
    }

    /// The cells of `standing`, each where it stands, up to the first whose
    /// composition passes 64 bits: the overflow there, after which there
    /// are no more, as `then` refused it.
    pub fn placed(&self, at: usize, path: &str) -> Placements<'_> {
        Placements {
            standing: Some(self.standing(at, path)),
        }
    }

    /// Every shape in the cell made at `at` and the cells below it, where it
    /// is in that cell, with the path of instances that it is in, as
    /// `Cell.flat` of that cell gives them: its own shapes as they are, each
    /// other placed once, by its instances' transforms composed, and
    /// refused where the Python's move of it, level by level, passed 64
    /// bits, after which there are no more.
    pub fn flat(&self, at: usize) -> Shapes<'_> {
        Shapes {
            tree: self,
            walk: Walk::new(at, None, at),
            held: None,
        }
    }
}

/// Where each of a library's cells' messages stands in its bytes, field 1
/// of each, in their order, as buffa read them: a field's tag a varint of
/// up to ten bytes whose value holds 32 bits, and every other field skipped
/// by its wire type, a group to its end on a stack of its own, however
/// deep; None where the bytes aren't so, which buffa wouldn't have read.
fn cells_read(bytes: &[u8]) -> Option<Vec<std::ops::Range<usize>>> {
    fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let mut value = 0u64;
        for count in 0..10 {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7f) << (7 * count);
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    fn tag(bytes: &[u8], at: &mut usize) -> Option<(u64, u64)> {
        let tag = varint(bytes, at)?;
        if tag > u64::from(u32::MAX) || tag >> 3 == 0 {
            return None;
        }
        Some((tag >> 3, tag & 7))
    }
    fn skip(bytes: &[u8], at: &mut usize, wire: u64) -> Option<()> {
        match wire {
            0 => {
                varint(bytes, at)?;
            }
            1 => *at = at.checked_add(8).filter(|&end| end <= bytes.len())?,
            2 => {
                let length = usize::try_from(varint(bytes, at)?).ok()?;
                *at = at.checked_add(length).filter(|&end| end <= bytes.len())?;
            }
            5 => *at = at.checked_add(4).filter(|&end| end <= bytes.len())?,
            _ => return None,
        }
        Some(())
    }
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let (number, wire) = tag(bytes, &mut at)?;
        if number == 1 && wire == 2 {
            let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
            let end = at.checked_add(length).filter(|&end| end <= bytes.len())?;
            found.push(at..end);
            at = end;
        } else if wire == 3 {
            // A group, of groups to any depth, to the end of its own number.
            let mut open = vec![number];
            while let Some(&inner) = open.last() {
                let (number, wire) = tag(bytes, &mut at)?;
                match wire {
                    3 => open.push(number),
                    4 if number == inner => {
                        open.pop();
                    }
                    4 => return None,
                    _ => skip(bytes, &mut at, wire)?,
                }
            }
        } else {
            skip(bytes, &mut at, wire)?;
        }
    }
    Some(found)
}

/// A rectangle of the message's, as `Rect.of` made it: one of no area is
/// the Python's ValueError; an unset one, all zeros, too.
fn rect_of(rect: Option<&cell_rust_proto::ledare::Rect>) -> Result<Rect, Refusal> {
    let (x0, y0, x1, y1) = rect.map_or((0, 0, 0, 0), |r| (r.x0, r.y0, r.x1, r.y1));
    Rect::checked(x0, y0, x1, y1).map_err(|Empty(rect)| Refusal::Empty(rect))
}

/// The rectangle of a record's shape, unset or of an unset rectangle all
/// zeros, as `Rect.of(f.line.rect)` read it.
fn shape_rect(shape: Option<&Shape>) -> Result<Rect, Refusal> {
    rect_of(shape.and_then(|shape| shape.rect.as_option()))
}

/// A guard ring's sides, in the order that `_ring_record` read them.
fn ring(ring: &GuardRing) -> Result<(), Refusal> {
    for side in [&ring.top, &ring.bottom, &ring.left, &ring.right] {
        rect_of(side.as_option())?;
    }
    Ok(())
}

/// A named cut's rectangle, as `_named_record` and `_read_records` read it.
fn named(named: &NamedCut) -> Result<Rect, Refusal> {
    shape_rect(named.cut.as_option())
}

/// The records of the cell named `name`, refused as `Cell._read_records`
/// refused them, in its order: a dummy that isn't a MOSFET, a turned
/// device's plate, an edge of no side, then the rectangles of the G13
/// lines, the guard rings, the tap rows, the transistor rows, the G13 and
/// end-pad outcomes, the named cuts, the sized cuts, the strips and
/// plates (`passives`) and the channels (`fingers`), then each subcell's
/// scope, its transform, its box and its records' rectangles, as
/// `_scope_record` read them. The other records read nothing that the Python refused.
fn records(name: &str, geometry: &Geometry) -> Result<(), Refusal> {
    for dummy in &geometry.dummies {
        if !matches!(dummy.kind, Some(device::Kind::Mosfet(_))) {
            return Err(Refusal::NotMosfet {
                dummy: dummy.name.clone(),
                cell: name.to_string(),
            });
        }
    }
    for turned in &geometry.turned {
        for plate in &turned.plates {
            rect_of(Some(plate))?;
        }
    }
    let sides = [
        port::Edge::TOP,
        port::Edge::BOTTOM,
        port::Edge::LEFT,
        port::Edge::RIGHT,
    ];
    for edge in &geometry.abutting {
        let edge = edge.to_i32();
        if !sides.iter().any(|side| *side as i32 == edge) {
            return Err(Refusal::NoEdge {
                cell: name.to_string(),
                edge,
            });
        }
    }
    for line in &geometry.g13_lines {
        shape_rect(line.line.as_option())?;
    }
    for held in &geometry.guard_rings {
        ring(held)?;
    }
    for row in &geometry.tap_rows {
        rect_of(row.tap.as_option())?;
    }
    for row in &geometry.transistor_rows {
        rect_of(row.active.as_option())?;
    }
    for outcome in &geometry.g13_outcomes {
        shape_rect(outcome.line.as_option())?;
    }
    for outcome in &geometry.end_pad_outcomes {
        shape_rect(outcome.cut.as_option())?;
    }
    for cut in &geometry.named_cuts {
        named(cut)?;
    }
    for cut in &geometry.sized_cuts {
        shape_rect(cut.cut.as_option())?;
    }
    for unit in &geometry.passives {
        rect_of(unit.rect.as_option())?;
    }
    for unit in &geometry.fingers {
        rect_of(unit.rect.as_option())?;
    }
    for scope in &geometry.subcells {
        Transform::checked(scope.x, scope.y, i64::from(scope.rotation), scope.mirror)
            .map_err(|Unturned(rotation)| Refusal::Unturned(rotation))?;
        rect_of(scope.r#box.as_option())?;
        for row in &scope.transistor_rows {
            rect_of(row.active.as_option())?;
        }
        for row in &scope.tap_rows {
            rect_of(row.tap.as_option())?;
        }
        for held in &scope.guard_rings {
            ring(held)?;
        }
        for cut in &scope.named_cuts {
            named(cut)?;
        }
        for cut in &scope.sized_cuts {
            shape_rect(cut.cut.as_option())?;
        }
    }
    Ok(())
}

/// A record's rectangle as geometry's `Rect`, as `Rect.of` made it: the
/// making refused every rectangle of a tree's messages that `Rect.of`
/// refused, its shapes', pins' and records', so that of a made tree's this
/// is `Rect.of`'s; an unset one is all zeros, as the message reads it.
pub fn rect(rect: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let (x0, y0, x1, y1) = rect.map_or((0, 0, 0, 0), |r| (r.x0, r.y0, r.x1, r.y1));
    Rect::new(x0, y0, x1, y1)
}

/// The name of net or device `name` of the cell placed at `path`, a path of
/// instances as `flat` names it ("X1/X3", "" for the top's own), in a flat
/// netlist: "X" and the instance's name over each instance, "XX1.XX3.m", as
/// names.py's `flat_name` names a placed block's nets.
pub fn flat_name(path: &str, name: &str) -> String {
    if path.is_empty() {
        return name.to_string();
    }
    let mut found = String::new();
    for instance in path.split('/') {
        found.push('X');
        found.push_str(instance);
        found.push('.');
    }
    found.push_str(name);
    found
}

/// The transform that leaves a point where it is, the top's place in
/// itself, as Python's `Transform()`.
const IDENTITY: Transform = Transform {
    x: 0,
    y: 0,
    rotation: 0,
    mirror: false,
};

/// What a walk of the tree's cells holds: a made cell's place, and its
/// path, as `Cell.walk` made it.
enum WalkKinds {}

impl cell_flat::Tree for WalkKinds {
    type Cell = usize;
    type Path = Rc<str>;
    type Shapes = usize;
    type Instances = usize;
}

/// What a walk of the tree's shapes holds: each frame the instance that
/// placed its cell, of the cell that placed it, None at the top.
enum ShapeKinds {}

impl cell_flat::Tree for ShapeKinds {
    type Cell = usize;
    type Path = Option<Placing>;
    type Shapes = usize;
    type Instances = usize;
}

/// The instance that placed a frame's cell, of the cell that placed it, at
/// its place among that cell's instances; how deep the frame is, 1 below
/// the top; and how deep the deepest of the frames down to it whose
/// instance's name isn't "" is, 0 for none, after which the frame's path
/// holds no name.
#[derive(Clone, Copy)]
struct Placing {
    cell: usize,
    at: usize,
    depth: usize,
    named: usize,
}

/// How a walk reads the tree: each cell's lists are its place's.
struct Reading<'t>(&'t Tree);

impl Reading<'_> {
    fn shape(&self, cell: usize, at: usize) -> Option<usize> {
        (at < self.0.made[cell].rects.len()).then_some(at)
    }

    fn instance(&self, cell: usize, at: usize) -> Option<((usize, usize), usize, Transform)> {
        let instance = self.0.made[cell].instances.get(at)?;
        Some(((cell, at), instance.cell, instance.transform))
    }
}

impl Reader<WalkKinds> for Reading<'_> {
    type Shape = usize;
    type Name = (usize, usize);
    type Error = std::convert::Infallible;

    fn key(&self, cell: &usize) -> usize {
        *cell
    }

    fn shapes(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn shape(&mut self, cell: &usize, at: usize) -> Option<usize> {
        Reading::shape(self, *cell, at)
    }

    fn instances(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn instance(
        &mut self,
        cell: &usize,
        at: usize,
    ) -> InstanceRead<(usize, usize), usize, Self::Error> {
        Ok(Reading::instance(self, *cell, at))
    }

    /// `f"{path}/{name}" if path else name`, as `Cell.walk` made it.
    fn path(&mut self, path: &Rc<str>, (cell, at): (usize, usize)) -> Result<Rc<str>, Self::Error> {
        let name = &self.0.made[cell].instances[at].name;
        Ok(if path.is_empty() {
            Rc::from(name.as_str())
        } else {
            Rc::from(format!("{path}/{name}"))
        })
    }
}

impl Reader<ShapeKinds> for Reading<'_> {
    type Shape = usize;
    type Name = (usize, usize);
    type Error = std::convert::Infallible;

    fn key(&self, cell: &usize) -> usize {
        *cell
    }

    fn shapes(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn shape(&mut self, cell: &usize, at: usize) -> Option<usize> {
        Reading::shape(self, *cell, at)
    }

    fn instances(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn instance(
        &mut self,
        cell: &usize,
        at: usize,
    ) -> InstanceRead<(usize, usize), usize, Self::Error> {
        Ok(Reading::instance(self, *cell, at))
    }

    fn path(
        &mut self,
        path: &Option<Placing>,
        (cell, at): (usize, usize),
    ) -> Result<Option<Placing>, Self::Error> {
        let (depth, named) = path.map_or((0, 0), |path| (path.depth, path.named));
        let depth = depth + 1;
        let named = if self.0.made[cell].instances[at].name.is_empty() {
            named
        } else {
            depth
        };
        Ok(Some(Placing {
            cell,
            at,
            depth,
            named,
        }))
    }
}

/// Why a walk of a tree stopped, which it never does: its reader reads
/// nothing fallible, the making refused cells that place each other, and
/// every transform that it made has a turn of the four.
fn unstopped(stop: Stop<std::convert::Infallible>) -> ! {
    match stop {
        Stop::Raised(never) => match never {},
        Stop::Cycle => unreachable!("the making refused cells that place each other"),
        Stop::Unturned(Unturned(rotation)) => {
            unreachable!("the making refused a rotation of {rotation}")
        }
    }
}

/// The cells of a tree, as `Tree::walk` gives them.
pub struct Cells<'t> {
    tree: &'t Tree,
    walk: Walk<WalkKinds>,
}

impl Iterator for Cells<'_> {
    /// A cell's path and its place among the cells made.
    type Item = (Rc<str>, usize);

    fn next(&mut self) -> Option<(Rc<str>, usize)> {
        let at = self
            .walk
            .next_cell(&mut Reading(self.tree))
            .unwrap_or_else(|stop| unstopped(stop))?;
        let frame = &self.walk.frames()[at];
        Some((frame.path.clone(), frame.cell))
    }
}

/// What a walk of the tree's cells with their placements holds: each
/// frame's path, as `walk` names it, and where its cell stands in the top,
/// None past 64 bits.
enum PlacedKinds {}

impl cell_flat::Tree for PlacedKinds {
    type Cell = usize;
    type Path = (Rc<str>, Option<Transform>);
    type Shapes = usize;
    type Instances = usize;
}

/// How a walk of the cells' placements reads the tree: as `Reading` does,
/// each placement composed with the one that placed its cell.
struct Composing<'t>(&'t Tree);

impl Reader<PlacedKinds> for Composing<'_> {
    type Shape = usize;
    type Name = (usize, usize);
    type Error = std::convert::Infallible;

    fn key(&self, cell: &usize) -> usize {
        *cell
    }

    fn shapes(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn shape(&mut self, cell: &usize, at: usize) -> Option<usize> {
        Reading(self.0).shape(*cell, at)
    }

    fn instances(&mut self, cell: &usize) -> Result<usize, Self::Error> {
        Ok(*cell)
    }

    fn instance(
        &mut self,
        cell: &usize,
        at: usize,
    ) -> InstanceRead<(usize, usize), usize, Self::Error> {
        Ok(Reading(self.0).instance(*cell, at))
    }

    /// The path as `Cell.walk` made it, and the instance's transform then
    /// the one that placed its cell, `instance.transform.then(transform)`;
    /// None where either passes 64 bits.
    fn path(
        &mut self,
        (path, outer): &(Rc<str>, Option<Transform>),
        (cell, at): (usize, usize),
    ) -> Result<(Rc<str>, Option<Transform>), Self::Error> {
        let instance = &self.0.made[cell].instances[at];
        let placed = outer.and_then(|outer| instance.transform.checked_then(&outer));
        let path = if path.is_empty() {
            Rc::from(instance.name.as_str())
        } else {
            Rc::from(format!("{path}/{}", instance.name))
        };
        Ok((path, placed))
    }
}

/// The cells of a tree with where each stands, as `Tree::standing` gives
/// them.
pub struct Standing<'t> {
    tree: &'t Tree,
    walk: Walk<PlacedKinds>,
}

impl Iterator for Standing<'_> {
    /// A cell's path, its place among the cells made and where it stands in
    /// the top, None past 64 bits.
    type Item = (Rc<str>, usize, Option<Transform>);

    fn next(&mut self) -> Option<Self::Item> {
        let at = self
            .walk
            .next_cell(&mut Composing(self.tree))
            .unwrap_or_else(|stop| unstopped(stop))?;
        let frame = &self.walk.frames()[at];
        Some((frame.path.0.clone(), frame.cell, frame.path.1))
    }
}

/// The cells of a tree with their placements, as `Tree::placed` gives
/// them: `Tree::standing`'s, let go of at the overflow.
pub struct Placements<'t> {
    standing: Option<Standing<'t>>,
}

impl Iterator for Placements<'_> {
    /// A cell's path, its place among the cells made and where it stands in
    /// the top; or the overflow of a composition, the last item.
    type Item = Result<(Rc<str>, usize, Transform), Overflow>;

    fn next(&mut self) -> Option<Self::Item> {
        let (path, cell, transform) = self.standing.as_mut()?.next()?;
        match transform {
            Some(transform) => Some(Ok((path, cell, transform))),
            None => {
                // The walk is ended: there are no more.
                self.standing = None;
                Some(Err(Overflow))
            }
        }
    }
}

/// A shape of the tree where it is in the top: its path, its place among
/// the cells made and among their shapes, its rectangle where it is, and
/// the placement that it is in by the walk's count of the cells that it
/// entered, depth first, the top 0 (`cell_flat::Entered::serial`), which
/// tells two placements apart where their paths, joined names that may hold
/// a "/" or be "", are one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flat {
    pub path: Rc<str>,
    pub cell: usize,
    pub shape: usize,
    pub rect: Rect,
    pub serial: u64,
}

impl Flat {
    /// Its shape's message, of `tree`, which gave it.
    pub fn message<'t>(&self, tree: &'t Tree) -> &'t Shape {
        &tree.geometry(self.cell).shapes[self.shape]
    }
}

/// The shapes of a tree, as `Tree::flat` gives them: the path of the frame
/// that gave the last, by the frame's serial, one held at a time.
pub struct Shapes<'t> {
    tree: &'t Tree,
    walk: Walk<ShapeKinds>,
    held: Option<(u64, Rc<str>)>,
}

impl Shapes<'_> {
    /// The path of the shapes of the last of `frames`, the frames below
    /// the top down to it: their instances' names, up to the last that
    /// isn't "", joined by "/", as the Python's join from the bottom up left
    /// out the names of "" below every other. Only the frames down to that
    /// last are read, each a name of the path or a "/" of it, so that the
    /// work is the path's length, where reading every frame read a chain's
    /// depth for each of its frames, a path of "" as long as a named one.
    fn path_of(&self, frames: &[cell_flat::Entered<ShapeKinds>]) -> Rc<str> {
        let named = frames
            .last()
            .and_then(|frame| frame.path)
            .map_or(0, |path| path.named);
        #[cfg(test)]
        FRAMES.with(|read| read.set(read.get() + named));
        let names: Vec<&str> = frames[..named]
            .iter()
            .filter_map(|frame| frame.path)
            .map(|path| self.tree.made[path.cell].instances[path.at].name.as_str())
            .collect();
        Rc::from(names.join("/"))
    }
}

impl Iterator for Shapes<'_> {
    type Item = Result<Flat, Overflow>;

    fn next(&mut self) -> Option<Result<Flat, Overflow>> {
        let stepped: Stepped<usize, std::convert::Infallible> =
            self.walk.next_shape(&mut Reading(self.tree));
        let (shape, at) = stepped.unwrap_or_else(|stop| unstopped(stop))?;
        let frame = &self.walk.frames()[at];
        let cell = frame.cell;
        let own = self.tree.made[cell].rects[shape];
        if at == 0 {
            return Some(Ok(Flat {
                path: Rc::from(""),
                cell,
                shape,
                rect: own,
                serial: 0,
            }));
        }
        let serial = frame.serial();
        let placed: Placed = frame.placed;
        let path = match &self.held {
            Some((of, path)) if *of == serial => path.clone(),
            _ => {
                let path = self.path_of(&self.walk.frames()[1..=at]);
                self.held = Some((serial, path.clone()));
                path
            }
        };
        let Some(rect) = placed.rect(&own) else {
            self.walk.end();
            self.held = None;
            return Some(Err(Overflow));
        };
        Some(Ok(Flat {
            path,
            cell,
            shape,
            rect,
            serial,
        }))
    }
}
