// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A layout's GDS flattened into its top cell for Magic, as extraction.py's
//! `_flat` wrote it with gdstk 0.9.62, the same bytes (`flat`).
//!
//! The copy holds the top cell's polygons and those of the cells that it
//! places, at any depth, where they land, and the top cell's pins or, for
//! the extraction that names the nets, the labels of every net. Its order
//! is gdstk's: the top cell's own polygons, then of each placement in the
//! order in which `Cell::flatten` took them out (its first, then from its
//! last back, as `remove_unordered` left them), each polygon of the placed
//! cell, flat, at each place of its array (`Repetition::get_offsets`, its
//! columns' then its rows'), a placed cell's own polygons before those of
//! its placements in their order. Then its labels: the top cell's pins, or
//! its labels and then those inside its blocks (`inside`).
//!
//! Of the PDK's fill (`FillLayers`), each square that the extraction reads
//! as a conductor goes on that conductor's drawing layer, a net of its own
//! that joins nothing, and the marks, which are no conductors, are left out
//! (proposals/done/block_fill.md). Before it goes there, where the fill
//! layers say so (`FillLayers::apart`), a square that touches or overlaps a
//! drawn shape of that conductor is refused (`touching`), as on the drawing
//! layer the two would be one conductor that no check could tell apart: a
//! block's own fill keeps from its own shapes, and a parent's fill action
//! takes the squares near its shapes out of its blocks' fill
//! (decisions/signoff.md, "A block's fill is extracted as floating
//! metal, ..."). In the extraction that names the nets,
//! the labels of the nets inside the blocks are named with the path of
//! their instances (`inside`), and the shapes of the blocks' pins are left
//! out (`pin_shapes`), so that the labels by which the parent names its
//! blocks' nets make no pins of the flat cell. Given the schematic
//! (`Circuit`), it also names a net of a cell's module that the cell has no
//! label of, as a block's pin that a script leaves open with `no_connect()`
//! is on, at each pin of the cell's blocks that is on it: a net label of its
//! flat name at the pin's label, on its metal's drawing layer
//! (decisions/signoff.md, "A parent's net that the parent's cell doesn't
//! label is named at its blocks' pins on it").
//!
//! Its points are gdstk's floating point, by gdstk's operations in their
//! order, so that its bytes are gdstk's by construction, whatever the
//! hierarchy's depth and its translations: each read as the database unit
//! times its integer, placed at each level, the innermost first, as
//! `Polygon::transform` placed it, at the placement's origin plus the
//! place of its array, each place as `Repetition::get_offsets` made it
//! (`Lattice`); a label as `Label::transform` placed it; and each written
//! as `lround` of it times gdstk's scaling. So each polygon is placed once
//! at each level of its way down, as gdstk placed it, whose roundings are
//! the answer; a placement of a cell under which no polygon stands is
//! passed by, its array's places never made.
//!
//! What the flattening doesn't read as gdstk did it refuses, each in its
//! own words, none of which a layout that Ledare draws and fills reaches: a
//! GDS of another unit than 1 nm in µm, two cells of one name, a path, a
//! placement of a cell that the GDS hasn't, or arrayed by no column or row,
//! a cell under the top that places itself, a transform's absolute
//! magnification or angle, which gdstk didn't read, a magnification or an
//! angle that isn't a normalized real, a property's value padded with more
//! than one NUL, which gdstk kept and the crate `gds` doesn't, a label's
//! magnification or angle, composed, past what a GDS real holds, which
//! gdstk wrapped into another (`gdstk_held::real_of`), a polygon
//! that gdstk would cut, of more than 199 vertices, and a point past 32
//! bits. A cell outside the top's tree, which neither reads, may place
//! itself. A walk of its own, not a call for each level: where `_flat`'s
//! `_labels_inside` recursed past Python's limit, of some 1,000 named
//! levels, the walk writes the copy.

use std::collections::{HashMap, HashSet};
use std::fmt;

use circuit_rust_proto::ledare::{Instance, Module, Package, module::Body};
use gds::{Boundary, Element, ElementKind, Library, Point, Property, Real, Structure, Text, Units};
use gdstk_held::{
    DATES, held_properties, magnification, property, radians, real, real_of, written_transform,
};
use pdk_rust_proto::ledare::Pdk;

/// A GDS layer and datatype.
pub type Layer = (u16, u16);

/// The property of a label that marks it as naming a net, not a pin, and
/// its value (names.py's `NET_LABEL_PROPERTY` and `NET_LABEL`).
pub const NET_LABEL_PROPERTY: i16 = 1;
pub const NET_LABEL: &str = "net";

/// The property of a reference that names its instance (names.py's
/// `INSTANCE_NAME_PROPERTY`).
pub const INSTANCE_NAME_PROPERTY: i16 = 61;

/// The most vertices that gdstk writes of a polygon as one, its
/// `max_points`, past which it cuts it.
const MOST: usize = 199;

/// GDS's record types that the flattening reads raw: PROPVALUE, and
/// ENDLIB, where the records end.
const PROPVALUE: u8 = 0x2C;
const ENDLIB: u8 = 0x04;

/// Why a GDS wasn't flattened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// What `_flat` raised eda.ToolError of, in its words.
    Tool(String),
    /// What Python raised of the PDK's descriptor.
    Raised(eda::Raised),
    /// What the flattening doesn't read as gdstk did, in its own words.
    Refused(String),
    /// A fill square that touches a drawn shape of the conductor that the
    /// extraction reads it as (`touching`), in its own words.
    Touching(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Tool(words) => write!(f, "ToolError: {words}"),
            Failure::Raised(raised) => write!(f, "{raised}"),
            Failure::Refused(words) | Failure::Touching(words) => f.write_str(words),
        }
    }
}

fn refused(words: impl Into<String>) -> Failure {
    Failure::Refused(words.into())
}

/// Of the PDK's fill (`Verification.fill`): each fill layer that the
/// extraction reads as a conductor, with that conductor's drawing layer;
/// and the marks, which it leaves out (extraction.py's `_fill_layers`);
/// whether a square that touches a drawn shape of its conductor is refused
/// (`touching`), and each conductor's name by its drawing layer, which the
/// refusal names it by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FillLayers {
    pub conductors: HashMap<Layer, Layer>,
    pub marks: HashSet<Layer>,
    /// Whether `touching` runs. `fill_layers` sets it, and the extraction's
    /// flattenings read the PDK's fill through it alone, so it is on
    /// wherever a layout is extracted; it is off only for Python's recorded
    /// parity cases of `_flat`, which flattened without the check
    /// (python_cases_tests.rs), and in tests of the flattening that give no
    /// PDK's fill.
    pub apart: bool,
    pub names: HashMap<Layer, String>,
}

/// A layer of the PDK's descriptor as a GDS holds one, none where its
/// numbers don't fit two bytes each, as no shape of a GDS is on it.
fn layer_of(gds: &pdk_rust_proto::ledare::GdsLayer) -> Option<Layer> {
    Some((
        u16::try_from(gds.layer).ok()?,
        u16::try_from(gds.datatype).ok()?,
    ))
}

/// The GDS layers of the PDK's pins (extraction.py's `_pin_layers`).
#[must_use]
pub fn pin_layers(pdk: &Pdk) -> HashSet<Layer> {
    (pdk.layout.layers.iter())
        .filter_map(|layer| layer.pin.as_option().and_then(layer_of))
        .collect()
}

/// Of each of the PDK's layers that pins can be on, its pins' label layer
/// with its drawing layer, on which a net's label names it.
#[must_use]
pub fn drawing_layers(pdk: &Pdk) -> HashMap<Layer, Layer> {
    (pdk.layout.layers.iter())
        .filter_map(|layer| {
            let label = layer.label.as_option().and_then(layer_of)?;
            Some((label, layer_of(&layer.gds)?))
        })
        .collect()
}

/// The schematic of the layout that the copy which names the nets is of,
/// and the PDK's drawing layer of each pin's label layer
/// (`drawing_layers`): of each block that a cell places, the copy names
/// the net of the cell's module that each of the block's pins is on, where
/// the cell has no label of it (`inside`).
pub struct Circuit<'a> {
    pub package: &'a Package,
    pub drawing: HashMap<Layer, Layer>,
}

/// The PDK's fill layers (`FillLayers`), as `_fill_layers` gave them, a
/// square that touches its conductor refused: a conductor that the PDK's
/// layers don't name is the KeyError of its name; a drawing layer past two
/// bytes is refused, as a GDS can't hold it.
///
/// # Errors
///
/// As said.
pub fn fill_layers(pdk: &Pdk) -> Result<FillLayers, Failure> {
    let fill = &pdk.verification.fill;
    let drawn: HashMap<&str, &pdk_rust_proto::ledare::GdsLayer> = (pdk.layout.layers.iter())
        .map(|layer| (layer.name.as_str(), &*layer.gds))
        .collect();
    let mut conductors = HashMap::new();
    let mut names = HashMap::new();
    for layer in fill.layers.iter().filter(|f| !f.extracted_as.is_empty()) {
        let Some(&to) = drawn.get(layer.extracted_as.as_str()) else {
            return Err(Failure::Raised(eda::Raised {
                class: "KeyError",
                words: ledare_literals::quoted(&layer.extracted_as),
            }));
        };
        let Some(moved) = layer_of(to) else {
            return Err(refused(format!(
                "the fill's conductor {} is drawn on GDS layer {}/{}, past the two bytes \
                 that a GDS holds",
                layer.extracted_as, to.layer, to.datatype
            )));
        };
        if let Some(from) = layer_of(&layer.gds) {
            conductors.insert(from, moved);
        }
        names.insert(moved, layer.extracted_as.clone());
    }
    let marks = (fill.marks.iter())
        .filter_map(|mark| layer_of(&mark.gds))
        .collect();
    Ok(FillLayers {
        conductors,
        marks,
        apart: true,
        names,
    })
}

/// A point in user units, as gdstk held one.
type Vec2 = (f64, f64);

/// A polygon as gdstk held it: its layer, its datatype, its vertices but a
/// last that repeats its first, and its properties.
#[derive(Debug, Clone, PartialEq)]
struct Polygon {
    layer: u16,
    datatype: u16,
    points: Vec<Vec2>,
    properties: Vec<Property>,
}

/// A label as gdstk held it: its anchor, its transform, its angle in
/// radians, where it stands, its text and its properties.
#[derive(Debug, Clone, PartialEq)]
struct Label {
    layer: u16,
    text_type: u16,
    anchor: u16,
    reflected: bool,
    magnification: f64,
    rotation: f64,
    origin: Vec2,
    text: String,
    properties: Vec<Property>,
}

impl Label {
    /// Whether the label names a pin, not a net.
    fn pin(&self) -> bool {
        property(&self.properties, NET_LABEL_PROPERTY) != Some(NET_LABEL)
    }

    /// The label as `placement` places it, at its origin alone
    /// (label.cpp's `Label::transform`).
    fn placed(mut self, placement: &Placement) -> Label {
        let r1: f64 = if placement.reflected { -1.0 } else { 1.0 };
        let (crot, srot) = (placement.rotation.cos(), placement.rotation.sin());
        let (mag, orig) = (placement.magnification, placement.origin);
        let (x, y) = self.origin;
        self.origin = (
            orig.0 + 0.0 + mag * (x * crot - r1 * y * srot),
            orig.1 + 0.0 + mag * (x * srot + r1 * y * crot),
        );
        self.rotation = r1 * self.rotation + placement.rotation;
        self.magnification *= mag;
        self.reflected ^= placement.reflected;
        self
    }
}

/// A reference's places, as gdstk read its array (library.cpp's `XY`):
/// one, of an SREF; of an AREF unturned and unreflected whose columns' end
/// has y 0 and rows' end x 0, a rectangular repetition, a column's step
/// along x and a row's along y; else a regular one, each step a vector.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lattice {
    One,
    Rectangular {
        columns: u64,
        rows: u64,
        spacing: Vec2,
    },
    Regular {
        columns: u64,
        rows: u64,
        v1: Vec2,
        v2: Vec2,
    },
}

impl Lattice {
    fn count(self) -> u64 {
        match self {
            Lattice::One => 1,
            Lattice::Rectangular { columns, rows, .. } | Lattice::Regular { columns, rows, .. } => {
                columns * rows
            }
        }
    }

    /// The `n`th place from the origin, each column's rows in turn, as
    /// repetition.cpp's `get_offsets` made it.
    fn offset(self, n: u64) -> Vec2 {
        match self {
            Lattice::One => (0.0, 0.0),
            Lattice::Rectangular { rows, spacing, .. } => {
                let (i, j) = ((n / rows) as f64, (n % rows) as f64);
                (i * spacing.0, j * spacing.1)
            }
            Lattice::Regular { rows, v1, v2, .. } => {
                let (i, j) = ((n / rows) as f64, (n % rows) as f64);
                let vi = (i * v1.0, i * v1.1);
                (vi.0 + j * v2.0, vi.1 + j * v2.1)
            }
        }
    }
}

/// A reference as gdstk held it: the cell that it places, its reflection,
/// its magnification and its angle in radians, its origin, its array's
/// places, and its properties.
#[derive(Debug, Clone, PartialEq)]
struct Placement {
    child: usize,
    reflected: bool,
    magnification: f64,
    rotation: f64,
    origin: Vec2,
    lattice: Lattice,
    properties: Vec<Property>,
}

impl Placement {
    /// `points` as the placement places them at its `n`th place
    /// (polygon.cpp's `Polygon::transform`, at the origin plus the place).
    fn place(&self, points: &[Vec2], n: u64) -> Vec<Vec2> {
        let offset = self.lattice.offset(n);
        let orig = (self.origin.0 + offset.0, self.origin.1 + offset.1);
        let (ca, sa) = (self.rotation.cos(), self.rotation.sin());
        (points.iter())
            .map(|&(x, y)| {
                let (qx, mut qy) = (x * self.magnification, y * self.magnification);
                if self.reflected {
                    qy = -qy;
                }
                (qx * ca - qy * sa + orig.0, qx * sa + qy * ca + orig.1)
            })
            .collect()
    }
}

/// A cell as gdstk held it.
#[derive(Debug, Clone, PartialEq)]
struct Cell {
    name: String,
    polygons: Vec<Polygon>,
    labels: Vec<Label>,
    placements: Vec<Placement>,
}

/// A boundary's points without the one that closes it, as gdstk reads a
/// polygon, each the database unit `factor` times its integer.
fn open_points(points: &[gds::Point], factor: f64) -> Vec<Vec2> {
    let mut found: Vec<Vec2> = (points.iter())
        .map(|p| (factor * f64::from(p.x), factor * f64::from(p.y)))
        .collect();
    if found.len() > 1 && found.first() == found.last() {
        found.pop();
    }
    found
}

/// Whether `real` is normalized, as GDS's writers write a real: zero in
/// every bit, or its fraction's first hexadecimal digit not zero. gdstk
/// reads and writes another otherwise than the crate does.
fn normalized(real: Real) -> bool {
    let bits = u64::from_be_bytes(real.bytes());
    bits == 0 || bits & 0x00F0_0000_0000_0000 != 0
}

/// `transform`, of the element that `what` names, refused where gdstk
/// didn't read it as it read the rest: of an absolute magnification or
/// angle, which it warned of and dropped, or of a magnification or an angle
/// that isn't a normalized real.
fn read_transform(
    transform: Option<&gds::Transform>,
    what: &dyn Fn() -> String,
) -> Result<(), Failure> {
    let Some(transform) = transform else {
        return Ok(());
    };
    if transform.absolute_magnification() || transform.absolute_angle() {
        return Err(refused(format!(
            "{} has an absolute magnification or angle, which gdstk didn't read",
            what()
        )));
    }
    for (name, value) in [("MAG", transform.magnification), ("ANGLE", transform.angle)] {
        if let Some(value) = value.filter(|value| !normalized(*value)) {
            return Err(refused(format!(
                "{} has a {name} of the bytes {:02x?}, which isn't a normalized real",
                what(),
                value.bytes()
            )));
        }
    }
    Ok(())
}

/// The array of `reference`, of the structure `cell`, at its origin
/// `origin`, as gdstk read it (`Lattice`), the database unit `factor`;
/// refused of no column or row.
fn lattice(
    reference: &gds::Reference,
    origin: Vec2,
    rotation: f64,
    reflected: bool,
    factor: f64,
    cell: &str,
) -> Result<Lattice, Failure> {
    let Some(array) = reference.array else {
        return Ok(Lattice::One);
    };
    if array.columns < 1 || array.rows < 1 {
        return Err(refused(format!(
            "{cell} places an array of {} by {}, which the extraction doesn't flatten: it reads an \
             array of a column and a row at least",
            array.columns, array.rows
        )));
    }
    let (columns, rows) = (array.columns as u64, array.rows as u64);
    let (c, r) = (columns as f64, rows as f64);
    let (x2, y2) = (array.columns_end.x, array.columns_end.y);
    let (x3, y3) = (array.rows_end.x, array.rows_end.y);
    let at = |v: i32| factor * f64::from(v);
    Ok(if rotation == 0.0 && !reflected && y2 == 0 && x3 == 0 {
        Lattice::Rectangular {
            columns,
            rows,
            spacing: ((at(x2) - origin.0) / c, (at(y3) - origin.1) / r),
        }
    } else {
        Lattice::Regular {
            columns,
            rows,
            v1: ((at(x2) - origin.0) / c, (at(y2) - origin.1) / c),
            v2: ((at(x3) - origin.0) / r, (at(y3) - origin.1) / r),
        }
    })
}

/// The cells of `library` as gdstk read them, the database unit `factor`,
/// refused where it reads what the flattening doesn't (see the module's
/// documentation).
fn cells(library: &Library, factor: f64) -> Result<Vec<Cell>, Failure> {
    let indices = library.indices();
    if indices.len() != library.structures.len() {
        let mut seen = HashSet::new();
        let twice = (library.structures.iter())
            .find(|s| !seen.insert(s.name.as_str()))
            .map_or("", |s| s.name.as_str());
        return Err(refused(format!(
            "the GDS has two cells named {twice}, which the extraction doesn't flatten"
        )));
    }
    let mut found = Vec::with_capacity(library.structures.len());
    for structure in &library.structures {
        let mut cell = Cell {
            name: structure.name.clone(),
            polygons: Vec::new(),
            labels: Vec::new(),
            placements: Vec::new(),
        };
        for element in &structure.elements {
            let properties = || held_properties(&element.properties);
            match &element.kind {
                ElementKind::Boundary(b) => cell.polygons.push(Polygon {
                    layer: b.layer,
                    datatype: b.datatype,
                    points: open_points(&b.points, factor),
                    properties: properties(),
                }),
                ElementKind::Box(b) => cell.polygons.push(Polygon {
                    layer: b.layer,
                    datatype: b.box_type,
                    points: open_points(&b.points, factor),
                    properties: properties(),
                }),
                ElementKind::Path(_) => {
                    return Err(refused(format!(
                        "{} holds a path, which the extraction doesn't flatten",
                        structure.name
                    )));
                }
                ElementKind::Node(_) => {}
                ElementKind::Text(text) => {
                    read_transform(text.transform.as_ref(), &|| {
                        format!("{}'s label {}", structure.name, text.string)
                    })?;
                    cell.labels.push(Label {
                        layer: text.layer,
                        text_type: text.text_type,
                        anchor: text.presentation.unwrap_or(0) & 0x000F,
                        reflected: text.transform.is_some_and(|t| t.reflected()),
                        magnification: magnification(text.transform.as_ref()),
                        rotation: radians(text.transform.as_ref()),
                        origin: (
                            factor * f64::from(text.position.x),
                            factor * f64::from(text.position.y),
                        ),
                        text: text.string.clone(),
                        properties: properties(),
                    });
                }
                ElementKind::Reference(reference) => {
                    let Some(&child) = indices.get(reference.structure.as_str()) else {
                        return Err(refused(format!(
                            "{} places {}, a cell that the GDS hasn't",
                            structure.name, reference.structure
                        )));
                    };
                    read_transform(reference.transform.as_ref(), &|| {
                        format!("{}'s placement of {}", structure.name, reference.structure)
                    })?;
                    let transform = reference.transform.as_ref();
                    let (rotation, reflected) =
                        (radians(transform), transform.is_some_and(|t| t.reflected()));
                    let origin = (
                        factor * f64::from(reference.origin.x),
                        factor * f64::from(reference.origin.y),
                    );
                    cell.placements.push(Placement {
                        child,
                        reflected,
                        magnification: magnification(transform),
                        rotation,
                        origin,
                        lattice: lattice(
                            reference,
                            origin,
                            rotation,
                            reflected,
                            factor,
                            &structure.name,
                        )?,
                        properties: properties(),
                    });
                }
            }
        }
        found.push(cell);
    }
    Ok(found)
}

/// Refused where a PROPVALUE record of `bytes`, a GDS that the crate `gds`
/// read, ends in two NULs: gdstk kept its value's padding and wrote it
/// back, where the crate keeps its text alone and pads it to an even length.
fn padded_properties(bytes: &[u8]) -> Result<(), Failure> {
    let mut at = 0;
    while let Some(header) = bytes.get(at..at + 4) {
        let length = usize::from(u16::from_be_bytes([header[0], header[1]]));
        if length < 4 || header[2] == ENDLIB {
            break;
        }
        let payload = bytes.get(at + 4..at + length).unwrap_or_default();
        if header[2] == PROPVALUE && payload.ends_with(&[0, 0]) {
            return Err(refused(format!(
                "a property's value at byte {at} is padded with more than one NUL, which gdstk \
                 kept and the extraction doesn't"
            )));
        }
        at += length;
    }
    Ok(())
}

/// The cells under `root`, each after those that it places, each once;
/// refused where one places itself, at any depth. A stack of its own.
fn walked(cells: &[Cell], root: usize) -> Result<Vec<usize>, Failure> {
    // Each cell met: whether it is still being walked.
    let mut open: HashMap<usize, bool> = HashMap::from([(root, true)]);
    let mut order = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
    while let Some((at, next)) = stack.last_mut() {
        let Some(placement) = cells[*at].placements.get(*next) else {
            open.insert(*at, false);
            order.push(*at);
            stack.pop();
            continue;
        };
        *next += 1;
        let child = placement.child;
        match open.get(&child) {
            Some(true) => {
                return Err(refused(format!(
                    "the GDS has a cell that places itself: {}",
                    cells[child].name
                )));
            }
            Some(false) => {}
            None => {
                open.insert(child, true);
                stack.push((child, 0));
            }
        }
    }
    Ok(order)
}

/// The shapes of `cell`'s pins, by their indices: its polygons of 4
/// vertices on the pin layers (`pin_layers`) whose box holds one of its
/// pins' labels on its layer, as Ledare's GDS writer draws them
/// (extraction.py's `_pin_shapes`).
fn pin_shapes(cell: &Cell, pin_layers: &HashSet<Layer>) -> HashSet<usize> {
    let labels: Vec<(u16, Vec2)> = (cell.labels.iter())
        .filter(|label| label.pin())
        .map(|label| (label.layer, label.origin))
        .collect();
    let mut found = HashSet::new();
    for (k, polygon) in cell.polygons.iter().enumerate() {
        if polygon.points.len() != 4 || !pin_layers.contains(&(polygon.layer, polygon.datatype)) {
            continue;
        }
        let xs = polygon.points.iter().map(|p| p.0);
        let ys = polygon.points.iter().map(|p| p.1);
        let x0 = xs.clone().fold(f64::INFINITY, f64::min);
        let x1 = xs.fold(f64::NEG_INFINITY, f64::max);
        let y0 = ys.clone().fold(f64::INFINITY, f64::min);
        let y1 = ys.fold(f64::NEG_INFINITY, f64::max);
        if (labels.iter()).any(|&(layer, (x, y))| {
            layer == polygon.layer && x0 <= x && x <= x1 && y0 <= y && y <= y1
        }) {
            found.insert(k);
        }
    }
    found
}

/// The shapes of `cell`'s pins, as `pin_shapes` finds them, each by its
/// index with the name of the pin whose label it holds, in the cell's order;
/// refused where one holds the labels of two pins.
fn named_pin_shapes<'a>(
    cell: &'a Cell,
    pin_layers: &HashSet<Layer>,
) -> Result<Vec<(usize, &'a str)>, Failure> {
    let mut found = Vec::new();
    let mut shapes: Vec<usize> = pin_shapes(cell, pin_layers).into_iter().collect();
    shapes.sort_unstable();
    for k in shapes {
        let polygon = &cell.polygons[k];
        let xs = polygon.points.iter().map(|p| p.0);
        let ys = polygon.points.iter().map(|p| p.1);
        let x0 = xs.clone().fold(f64::INFINITY, f64::min);
        let x1 = xs.fold(f64::NEG_INFINITY, f64::max);
        let y0 = ys.clone().fold(f64::INFINITY, f64::min);
        let y1 = ys.fold(f64::NEG_INFINITY, f64::max);
        let names: std::collections::BTreeSet<&str> = (cell.labels.iter())
            .filter(|label| {
                let (x, y) = label.origin;
                label.pin()
                    && label.layer == polygon.layer
                    && x0 <= x
                    && x <= x1
                    && y0 <= y
                    && y <= y1
            })
            .map(|label| label.text.as_str())
            .collect();
        let mut names = names.into_iter();
        let (Some(name), None) = (names.next(), names.next()) else {
            return Err(refused(format!(
                "{} has a pin's shape on {}/{} that holds the labels of two pins, which the \
                 extraction can't tell the pin of",
                cell.name, polygon.layer, polygon.datatype
            )));
        };
        found.push((k, name));
    }
    Ok(found)
}

/// A shape of a pin of a block that a layout places, at any depth, as it
/// stands in the top cell's frame (`placed_pins`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedPin {
    /// The instances on the way down to the block, outermost first, each
    /// by the name that its placement gives (GDS property 61).
    pub path: Vec<String>,
    /// The pin's name, its label's.
    pub pin: String,
    /// Which of the pin's shapes it is, in the order of the block's cell.
    pub shape: u32,
    /// Its GDS layer and datatype.
    pub layer: Layer,
    /// Its box in the top cell's frame, in database units: its lower left
    /// and upper right corners.
    pub rect: (i64, i64, i64, i64),
}

/// The shapes of the pins of the blocks that the GDS `bytes`, `gds`,
/// places, at any depth, on `pin_layers`, as `pin_shapes` finds a cell's,
/// each where it stands in the top cell's frame as the flat copy writes a
/// polygon (`flat`): of each placement that names its instance, its cell's
/// pins' shapes in their order, then those of its own placements, a
/// placement that names none passed by with what it places, as `inside`
/// walks them. A stack of its own.
///
/// # Errors
///
/// The flattening's refusals of the GDS (`flat`); and a placement that
/// names its instance and places an array, whose places' pins one name
/// can't tell apart, or a pin's shape that holds the labels of two pins.
pub fn placed_pins(
    bytes: &[u8],
    gds: &str,
    pin_layers: &HashSet<Layer>,
) -> Result<Vec<PlacedPin>, Failure> {
    let library = gds::read(bytes).map_err(|error| refused(format!("{gds}: {error}")))?;
    nanometre_units(&library, gds).map_err(refused)?;
    let (user, metres) = (
        real(library.units.user_units_per_database_unit),
        real(library.units.metres_per_database_unit),
    );
    let (factor, unit, precision) = (user, metres / user, metres);
    let scaling = unit / precision;
    let cells = cells(&library, factor)?;
    let tops: Vec<usize> = {
        let placed: HashSet<usize> = (cells.iter())
            .flat_map(|cell| cell.placements.iter().map(|p| p.child))
            .collect();
        (0..cells.len()).filter(|k| !placed.contains(k)).collect()
    };
    let [top] = tops[..] else {
        return Err(Failure::Tool(format!(
            "{gds} must have one top cell, not {}",
            tops.len()
        )));
    };
    walked(&cells, top)?;
    let mut found = Vec::new();
    // Each cell on the way down and the next of its placements; and the
    // placements and names on the way.
    let mut way: Vec<(usize, usize)> = vec![(top, 0)];
    let mut placements: Vec<&Placement> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    while let Some((cell, next)) = way.last_mut() {
        let Some(placement) = cells[*cell].placements.get(*next) else {
            way.pop();
            placements.pop();
            names.pop();
            continue;
        };
        *next += 1;
        let Some(name) = property(&placement.properties, INSTANCE_NAME_PROPERTY) else {
            continue;
        };
        if placement.lattice.count() != 1 {
            return Err(refused(format!(
                "{} places {} as an array of {} named {name}, whose places' pins one name \
                 can't tell apart",
                cells[*cell].name,
                cells[placement.child].name,
                placement.lattice.count()
            )));
        }
        placements.push(placement);
        names.push(name.to_string());
        let child = &cells[placement.child];
        let mut shapes: HashMap<&str, u32> = HashMap::new();
        for (k, pin) in named_pin_shapes(child, pin_layers)? {
            let polygon = &child.polygons[k];
            let mut points = polygon.points.clone();
            for placement in placements.iter().rev() {
                points = placement.place(&points, 0);
            }
            let written = (points.iter())
                .map(|&p| point(p, scaling))
                .collect::<Result<Vec<Point>, Failure>>()?;
            let xs = written.iter().map(|p| i64::from(p.x));
            let ys = written.iter().map(|p| i64::from(p.y));
            let rect = (
                xs.clone().min().unwrap_or_default(),
                ys.clone().min().unwrap_or_default(),
                xs.max().unwrap_or_default(),
                ys.max().unwrap_or_default(),
            );
            let index = shapes.entry(pin).or_insert(0);
            found.push(PlacedPin {
                path: names.clone(),
                pin: pin.to_string(),
                shape: *index,
                layer: (polygon.layer, polygon.datatype),
                rect,
            });
            *index += 1;
        }
        way.push((placement.child, 0));
    }
    Ok(found)
}

/// Of each cell of `order`, children first, whether a polygon stands under
/// it, its own or a placed cell's.
fn filled(cells: &[Cell], order: &[usize]) -> Vec<bool> {
    let mut found = vec![false; cells.len()];
    for &at in order {
        found[at] = !cells[at].polygons.is_empty()
            || (cells[at].placements.iter()).any(|placement| found[placement.child]);
    }
    found
}

/// `polygon`, of the cell that the way down `way` places, its placements
/// outermost first, at each place of their arrays, the outermost's
/// changing fastest, placed at each level from the innermost out
/// (`Reference::get_polygons`), each level's points made once for the
/// places of the levels above it. A stack of its own.
fn emit(polygon: &Polygon, way: &[&Placement], into: &mut Vec<Polygon>) {
    let Some(last) = way.len().checked_sub(1) else {
        into.push(polygon.clone());
        return;
    };
    // Each level's next place and the points that it places.
    let mut stack: Vec<(usize, u64, Vec<Vec2>)> = vec![(last, 0, polygon.points.clone())];
    while let Some((level, next, points)) = stack.last_mut() {
        let placement = way[*level];
        if *next == placement.lattice.count() {
            stack.pop();
            continue;
        }
        let placed = placement.place(points, *next);
        *next += 1;
        let level = *level;
        if level == 0 {
            into.push(Polygon {
                points: placed,
                ..polygon.clone()
            });
        } else {
            stack.push((level - 1, 0, placed));
        }
    }
}

/// The polygons under the top's placements, in the order in which
/// `Cell::flatten` took them (`order`), as gdstk flattened them: of each
/// way down, its cell's polygons in their order (`emit`), the way's cells
/// walked in their placements' order, a cell's polygons before its
/// placements'; a placement under which no polygon stands passed by
/// (`filled`). A stack of its own.
fn placed_polygons(
    cells: &[Cell],
    top: usize,
    order: &[usize],
    full: &[bool],
    into: &mut Vec<Polygon>,
) {
    for &k in order {
        let first = &cells[top].placements[k];
        if !full[first.child] {
            continue;
        }
        let mut way: Vec<&Placement> = vec![first];
        let mut next: Vec<usize> = vec![0];
        for polygon in &cells[first.child].polygons {
            emit(polygon, &way, into);
        }
        while let (Some(placement), Some(at)) = (way.last().copied(), next.last_mut()) {
            let Some(child) = cells[placement.child].placements.get(*at) else {
                way.pop();
                next.pop();
                continue;
            };
            *at += 1;
            if !full[child.child] {
                continue;
            }
            way.push(child);
            next.push(0);
            for polygon in &cells[child.child].polygons {
                emit(polygon, &way, into);
            }
        }
    }
}

/// The labels inside the blocks that `top` places, as it sees them
/// (extraction.py's `_labels_inside`): of each placement that names its
/// instance, the placed cell's labels but those of its pins' names, then
/// those inside its own blocks, a placement that names none passed by
/// with what it places; each placed by the placements on its way down, at
/// their origins alone, the innermost first, as each level placed it
/// (`Label::placed`), and named with their instances, the outermost first
/// (`names.inside`). Given the schematic (`circuit`), each cell on the way
/// is walked with its module, the top's the package's top and a block's
/// its instance's, and of each pin of a block whose net in the placing
/// cell's module the placing cell has no label of, the pin's label follows
/// its block's, as a net's label on its metal's drawing layer, named with
/// the placing cell's instances: an open port's net, `XA.outn` of a block
/// placed as XA, or a net that the blocks' pins alone join. A pin's label
/// on a layer that names no drawing layer, or of a block that the
/// schematic hasn't, gets none. A stack of its own.
fn inside(cells: &[Cell], top: usize, circuit: Option<&Circuit<'_>>) -> Vec<Label> {
    let modules: HashMap<&str, &Module> = circuit.map_or_else(HashMap::new, |c| {
        (c.package.modules.iter())
            .map(|m| (m.name.as_str(), m))
            .collect()
    });
    // Each module's instances, by its name and theirs.
    let instances: HashMap<(&str, &str), &Instance> = (modules.values())
        .filter_map(|m| match &m.body {
            Some(Body::Netlist(netlist)) => Some((m.name.as_str(), &netlist.instances)),
            _ => None,
        })
        .flat_map(|(module, list)| list.iter().map(move |i| ((module, i.name.as_str()), i)))
        .collect();
    let mut found = Vec::new();
    // Each cell on the way down, the next of its placements, and its
    // module, where the schematic has it.
    let first = circuit.and_then(|c| modules.get(c.package.top.as_str()).copied());
    let mut way: Vec<(usize, usize, Option<&Module>)> = vec![(top, 0, first)];
    let mut placements: Vec<&Placement> = Vec::new();
    let mut prefix = String::new();
    let mut prefixes: Vec<usize> = Vec::new();
    // Of each placing cell, its own labels' texts, the nets that it names.
    let mut named: HashMap<usize, HashSet<&str>> = HashMap::new();
    while let Some((cell, next, module)) = way.last_mut() {
        let (cell, module) = (*cell, *module);
        let Some(placement) = cells[cell].placements.get(*next) else {
            way.pop();
            if let Some(length) = prefixes.pop() {
                placements.pop();
                prefix.truncate(length);
            }
            continue;
        };
        *next += 1;
        let Some(name) = property(&placement.properties, INSTANCE_NAME_PROPERTY) else {
            continue;
        };
        let outer = prefix.len();
        prefixes.push(outer);
        prefix.push_str(&format!("X{name}."));
        placements.push(placement);
        let child = &cells[placement.child];
        let pins: HashSet<&str> = (child.labels.iter())
            .filter(|label| label.pin())
            .map(|label| label.text.as_str())
            .collect();
        for label in (child.labels.iter()).filter(|label| !pins.contains(label.text.as_str())) {
            let mut placed = (placements.iter().rev()).fold(label.clone(), |l, p| l.placed(p));
            placed.text = format!("{prefix}{}", label.text);
            found.push(placed);
        }
        let instance = module.and_then(|m| instances.get(&(m.name.as_str(), name)).copied());
        if let (Some(circuit), Some(instance)) = (circuit, instance) {
            let own = named.entry(cell).or_insert_with(|| {
                (cells[cell].labels.iter())
                    .map(|l| l.text.as_str())
                    .collect()
            });
            for label in child.labels.iter().filter(|label| label.pin()) {
                let Some(net) = (instance.connections.iter())
                    .find(|c| c.port == label.text)
                    .map(|c| c.net.as_str())
                else {
                    continue;
                };
                let Some(&(layer, text_type)) =
                    circuit.drawing.get(&(label.layer, label.text_type))
                else {
                    continue;
                };
                if own.contains(net) {
                    continue;
                }
                let mut placed = (placements.iter().rev()).fold(label.clone(), |l, p| l.placed(p));
                placed.text = format!("{}{net}", &prefix[..outer]);
                (placed.layer, placed.text_type) = (layer, text_type);
                placed.properties = vec![Property {
                    attribute: NET_LABEL_PROPERTY,
                    value: NET_LABEL.to_owned(),
                }];
                found.push(placed);
            }
        }
        let inner = instance.and_then(|i| modules.get(i.module.as_str()).copied());
        way.push((placement.child, 0, inner));
    }
    found
}

/// A coordinate as gdstk wrote it, `lround` of it times `scaling`, of 32
/// bits.
fn coordinate(value: f64, scaling: f64) -> Result<i32, Failure> {
    let rounded = (value * scaling).round();
    if !(rounded >= f64::from(i32::MIN) && rounded <= f64::from(i32::MAX)) {
        return Err(refused(format!(
            "a point of the flat layout at {rounded} units, past the 32 bits that GDS holds"
        )));
    }
    Ok(rounded as i32)
}

fn point((x, y): Vec2, scaling: f64) -> Result<Point, Failure> {
    Ok(Point {
        x: coordinate(x, scaling)?,
        y: coordinate(y, scaling)?,
    })
}

/// The side of the buckets in which `touching` finds the drawn shapes near
/// a square, in database units, 10 µm at 1 nm.
const BUCKET: i64 = 10_000;

/// Refused where a square of `polygons`' fill that the extraction reads as
/// a conductor (`FillLayers::conductors`) touches or overlaps a drawn shape
/// of that conductor, of the flat layout of the GDS `gds`, each point as it
/// is written, at `scaling`: the two would be one conductor on the drawing
/// layer, which nothing could tell apart. Of the first such square, its
/// layer, its box and the shape's box, in its words. The shapes are found
/// in buckets of their boxes, so the work grows with the shapes, not with
/// the area.
fn touching(
    polygons: &[Polygon],
    scaling: f64,
    fill: &FillLayers,
    gds: &str,
) -> Result<(), Failure> {
    let integer = |polygon: &Polygon| -> Result<Vec<(i64, i64)>, Failure> {
        (polygon.points.iter())
            .map(|&p| point(p, scaling).map(|p| (i64::from(p.x), i64::from(p.y))))
            .collect()
    };
    let drawn: HashSet<Layer> = fill.conductors.values().copied().collect();
    // Each drawn shape of a conductor, by its layer, and the buckets that
    // its box reaches, closed.
    let mut shapes: Vec<Shape> = Vec::new();
    let mut buckets: HashMap<(Layer, i64, i64), Vec<usize>> = HashMap::new();
    for polygon in polygons.iter().filter(|p| p.points.len() >= 3) {
        let layer = (polygon.layer, polygon.datatype);
        if !drawn.contains(&layer) {
            continue;
        }
        let points = integer(polygon)?;
        let bounds = box_of(&points);
        for (i, j) in reached(bounds) {
            buckets.entry((layer, i, j)).or_default().push(shapes.len());
        }
        shapes.push((layer, points, bounds));
    }
    for polygon in polygons.iter().filter(|p| p.points.len() >= 3) {
        let Some(&layer) = fill.conductors.get(&(polygon.layer, polygon.datatype)) else {
            continue;
        };
        let square = integer(polygon)?;
        let bounds = box_of(&square);
        let mut near: Vec<usize> = (reached(bounds).into_iter())
            .filter_map(|(i, j)| buckets.get(&(layer, i, j)))
            .flatten()
            .copied()
            .collect();
        near.sort_unstable();
        near.dedup();
        for k in near {
            let (_, shape, shape_bounds) = &shapes[k];
            if !closed_overlap(bounds, *shape_bounds) || !meets(&square, shape) {
                continue;
            }
            let name = fill
                .names
                .get(&layer)
                .map_or_else(|| format!("{}/{}", layer.0, layer.1), Clone::clone);
            return Err(Failure::Touching(format!(
                "{gds}: a square of the fill on {}/{}, from ({}, {}) to ({}, {}), touches a \
                 drawn shape of {name}, which the extraction reads the square as, from ({}, {}) \
                 to ({}, {}): the two would be one conductor; a block's fill keeps off its own \
                 shapes, and a parent's fill action takes the squares near the parent's shapes \
                 out of its blocks' fill (ledare/layout/fill)",
                polygon.layer,
                polygon.datatype,
                bounds.0,
                bounds.1,
                bounds.2,
                bounds.3,
                shape_bounds.0,
                shape_bounds.1,
                shape_bounds.2,
                shape_bounds.3
            )));
        }
    }
    Ok(())
}

/// A box in database units: x0, y0, x1, y1.
type Box4 = (i64, i64, i64, i64);

/// A drawn shape of a conductor, as `touching` finds it: its layer, its
/// points as written and its box.
type Shape = (Layer, Vec<(i64, i64)>, Box4);

/// The box of `points`.
fn box_of(points: &[(i64, i64)]) -> Box4 {
    (points.iter()).fold(
        (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
        |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
    )
}

/// The buckets that the closed box `bounds` reaches (`BUCKET`).
fn reached((x0, y0, x1, y1): Box4) -> Vec<(i64, i64)> {
    let mut found = Vec::new();
    for i in x0.div_euclid(BUCKET)..=x1.div_euclid(BUCKET) {
        for j in y0.div_euclid(BUCKET)..=y1.div_euclid(BUCKET) {
            found.push((i, j));
        }
    }
    found
}

/// Whether two closed boxes share a point.
fn closed_overlap(a: Box4, b: Box4) -> bool {
    a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
}

/// Whether two polygons, closed, share a point: an edge of one meets an
/// edge of the other, or one holds a point of the other. Exact, in
/// integers.
fn meets(a: &[(i64, i64)], b: &[(i64, i64)]) -> bool {
    let edges = |p: &[(i64, i64)]| -> Vec<((i64, i64), (i64, i64))> {
        (0..p.len()).map(|k| (p[k], p[(k + 1) % p.len()])).collect()
    };
    let (ea, eb) = (edges(a), edges(b));
    ea.iter()
        .any(|&(p, q)| eb.iter().any(|&(r, s)| segments_meet(p, q, r, s)))
        || holds(b, a[0])
        || holds(a, b[0])
}

/// The sign of the turn from `a` to `b` to `c`: positive anticlockwise.
fn turn(a: (i64, i64), b: (i64, i64), c: (i64, i64)) -> i128 {
    (i128::from(b.0) - i128::from(a.0)) * (i128::from(c.1) - i128::from(a.1))
        - (i128::from(b.1) - i128::from(a.1)) * (i128::from(c.0) - i128::from(a.0))
}

/// Whether the closed segments `p`-`q` and `r`-`s` share a point.
fn segments_meet(p: (i64, i64), q: (i64, i64), r: (i64, i64), s: (i64, i64)) -> bool {
    let on = |a: (i64, i64), b: (i64, i64), c: (i64, i64)| {
        a.0.min(b.0) <= c.0 && c.0 <= a.0.max(b.0) && a.1.min(b.1) <= c.1 && c.1 <= a.1.max(b.1)
    };
    let (d1, d2) = (turn(r, s, p), turn(r, s, q));
    let (d3, d4) = (turn(p, q, r), turn(p, q, s));
    if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) {
        return true;
    }
    (d1 == 0 && on(r, s, p))
        || (d2 == 0 && on(r, s, q))
        || (d3 == 0 && on(p, q, r))
        || (d4 == 0 && on(p, q, s))
}

/// Whether the polygon `polygon` holds `point` inside it, by the even-odd
/// rule, as a GDS polygon fills; of a point on its edge either way, which
/// `meets` reads from the edges.
fn holds(polygon: &[(i64, i64)], (x, y): (i64, i64)) -> bool {
    let mut inside = false;
    for k in 0..polygon.len() {
        let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        if (a.1 > y) != (b.1 > y) {
            // Where the edge crosses the row y, left or right of x, exactly.
            let left = (i128::from(b.0) - i128::from(a.0)) * (i128::from(y) - i128::from(a.1))
                + i128::from(a.0) * (i128::from(b.1) - i128::from(a.1));
            let at = i128::from(x) * (i128::from(b.1) - i128::from(a.1));
            let crosses_right = if b.1 > a.1 { left > at } else { left < at };
            if crosses_right {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether `library`, the GDS `gds`, is of 1 nm in µm, as Ledare writes
/// one, the one unit that the extraction reads.
///
/// # Errors
///
/// The refusal's words of another unit.
pub fn nanometre_units(library: &Library, gds: &str) -> Result<(), String> {
    let (user, metres) = (
        real(library.units.user_units_per_database_unit),
        real(library.units.metres_per_database_unit),
    );
    if metres != 1e-9 || user != 1e-3 {
        return Err(format!(
            "{gds} is of {metres} m and {user} user units a unit, where the extraction reads a \
             GDS of 1 nm in µm, as Ledare writes one"
        ));
    }
    Ok(())
}

/// The flat copy of `bytes`, the GDS `gds`, as extraction.py's `_flat`
/// wrote it (see the module's documentation): with `nets`, the labels of
/// every net, the shapes of the blocks' pins on `pin_layers` left out, and,
/// given the schematic (`circuit`), a label of each net of a cell's module
/// that the cell has none of at its blocks' pins on it (`inside`); without,
/// the top cell's pins alone; the fill's layers as `fill` gives them.
///
/// # Errors
///
/// `_flat`'s ToolError where the GDS hasn't one top cell, in its words, of
/// `gds` as Python wrote its path; a file that the crate `gds` doesn't read;
/// and the refusals of the module's documentation.
pub fn flat(
    bytes: &[u8],
    gds: &str,
    nets: bool,
    pin_layers: &HashSet<Layer>,
    fill: &FillLayers,
    circuit: Option<&Circuit<'_>>,
) -> Result<Library, Failure> {
    let library = gds::read(bytes).map_err(|error| refused(format!("{gds}: {error}")))?;
    nanometre_units(&library, gds).map_err(refused)?;
    let (user, metres) = (
        real(library.units.user_units_per_database_unit),
        real(library.units.metres_per_database_unit),
    );
    padded_properties(bytes)?;
    // gdstk's units of the library that it read: the database unit in user
    // units, the factor that it read each integer by; its unit,
    // `metres / user`; and its precision, `metres`, written as
    // `precision / unit` and `precision`, a point as `lround` of it times
    // `unit / precision`.
    let (factor, unit, precision) = (user, metres / user, metres);
    let scaling = unit / precision;
    let mut cells = cells(&library, factor)?;
    let tops: Vec<usize> = {
        let placed: HashSet<usize> = (cells.iter())
            .flat_map(|cell| cell.placements.iter().map(|p| p.child))
            .collect();
        (0..cells.len()).filter(|k| !placed.contains(k)).collect()
    };
    let [top] = tops[..] else {
        return Err(Failure::Tool(format!(
            "{gds} must have one top cell, not {}",
            tops.len()
        )));
    };
    let order = walked(&cells, top)?;
    let labels: Vec<Label> = if nets {
        let mut labels = cells[top].labels.clone();
        labels.extend(inside(&cells, top, circuit));
        for (k, cell) in cells.iter_mut().enumerate() {
            if k != top {
                let shapes = pin_shapes(cell, pin_layers);
                let mut index = 0;
                cell.polygons.retain(|_| {
                    index += 1;
                    !shapes.contains(&(index - 1))
                });
            }
        }
        labels
    } else {
        (cells[top].labels.iter())
            .filter(|label| label.pin())
            .cloned()
            .collect()
    };
    // The top's own, then its placements' in the order in which
    // `Cell::flatten` took them out: its first, then from its last back.
    let full = filled(&cells, &order);
    let mut polygons = cells[top].polygons.clone();
    let count = cells[top].placements.len();
    let taken: Vec<usize> = (count > 0)
        .then_some(0)
        .into_iter()
        .chain((1..count).rev())
        .collect();
    placed_polygons(&cells, top, &taken, &full, &mut polygons);
    polygons.retain(|p| !fill.marks.contains(&(p.layer, p.datatype)));
    if fill.apart {
        touching(&polygons, scaling, fill, gds)?;
    }
    let mut elements = Vec::with_capacity(polygons.len() + labels.len());
    for mut polygon in polygons {
        if let Some(&(layer, datatype)) = fill.conductors.get(&(polygon.layer, polygon.datatype)) {
            (polygon.layer, polygon.datatype) = (layer, datatype);
        }
        if polygon.points.len() < 3 {
            continue;
        }
        if polygon.points.len() > MOST {
            return Err(refused(format!(
                "{} holds a polygon on {}/{} of {} vertices, more than the {MOST} that gdstk \
                 writes as one, which the extraction doesn't cut",
                cells[top].name,
                polygon.layer,
                polygon.datatype,
                polygon.points.len()
            )));
        }
        let mut points = (polygon.points.iter())
            .map(|&p| point(p, scaling))
            .collect::<Result<Vec<Point>, Failure>>()?;
        points.push(points[0]);
        elements.push(Element {
            kind: ElementKind::Boundary(Boundary {
                layer: polygon.layer,
                datatype: polygon.datatype,
                points,
            }),
            flags: None,
            plex: None,
            properties: polygon.properties,
        });
    }
    for label in labels {
        let transform = written_transform(label.reflected, label.magnification, label.rotation)
            .map_err(|unencodable| {
                refused(format!(
                    "the flat layout's label {} has a {} of {:e}, past what a GDS real holds, \
                     which gdstk wrapped into another",
                    label.text, unencodable.record, unencodable.value
                ))
            })?;
        elements.push(Element {
            kind: ElementKind::Text(Text {
                layer: label.layer,
                text_type: label.text_type,
                presentation: Some(label.anchor),
                path_type: None,
                width: None,
                transform,
                position: point(label.origin, scaling)?,
                string: label.text,
            }),
            flags: None,
            plex: None,
            properties: label.properties,
        });
    }
    let encoded = |value: f64| {
        real_of(value)
            .ok_or_else(|| refused(format!("a unit of {value:e}, past what a GDS real holds")))
    };
    Ok(Library {
        version: 600,
        dates: DATES,
        name: library.name.clone(),
        options: Vec::new(),
        units: Units {
            user_units_per_database_unit: encoded(precision / unit)?,
            metres_per_database_unit: encoded(precision)?,
        },
        structures: vec![Structure {
            name: cells[top].name.clone(),
            dates: DATES,
            class: None,
            elements,
        }],
    })
}
