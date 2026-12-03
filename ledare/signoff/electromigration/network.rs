// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A net's resistor network, built from a flat cell's shapes and pins, as
//! network.py's `networks` built it (proposals/done/layout_in_rust.md, step 16g):
//! each piece of its metal on each layer meshed on its own edges and its
//! cuts' (`mesh/`), each face between two cells an edge; each cut, or
//! compact array of cuts, a resistor; the nodes where currents enter, the
//! contacts on diffusion, taps and poly by their region and the cells of a
//! capacitor's plates; the cross-sections; and the points where the current
//! leaves at each pin. The cell crosses as plain data (`Cell`), which
//! network.py reads of a flat cell, and the PDK's rules that the network
//! reads (`Rules`); what the Python raised, the build raises as it did
//! (`Raised`), at the same point. A piece of it, with an exit at 0 V, is
//! factored by sign-off's sparse crate (solve.rs).

use std::collections::{BTreeMap, HashMap, HashSet};

use geometry::Rect;

pub(crate) mod diagonal_groups;
pub mod entering;
pub(crate) mod exact;
pub mod figures;
pub mod measuring;
pub mod mesh;
pub mod solve;
pub mod worst;

pub use mesh::{
    Axis, LayerSections, MOST_CELLS, MOST_DIAGONAL_FACES, MOST_DIAGONAL_STEPS, MOST_DIAGONALS,
    Mesh, Span, meshed,
};
use mesh::{DiagonalBudget, LazyRectTree, RawMesh};

/// The bounds of a mesh's cells (mesh.py's `MESH_SIZE`, `MESH_ASPECT`).
pub const MESH_SIZE: f64 = 1.0;
pub const MESH_ASPECT: f64 = 3.0;

/// A cut layer's rule as the network reads it: the layers below it and
/// above it, and the spaces between its cuts, alone and in an array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CutRule {
    pub below: Vec<String>,
    pub above: String,
    pub space_nm: i64,
    pub array_space_nm: i64,
}

/// The PDK's rules that the network reads: the wire layers that it meshes,
/// bottom up, poly among them where poly is meshed; the conductors on which
/// a contact is a node of its own (the crate `tech`'s `NODE_LAYERS`); each cut
/// layer's rule; and each layer's least width, 0 for none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub wires: Vec<String>,
    pub node_layers: Vec<String>,
    pub cuts: HashMap<String, CutRule>,
    pub min_width_nm: HashMap<String, i64>,
}

/// A layer's or a net's name, shared by every shape and pin that names it,
/// so that a cell of many shapes holds each name once.
pub type Name = std::sync::Arc<str>;

/// A shape of the flat cell: its layer, rectangle and net, "" for none.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub layer: Name,
    pub rect: Rect,
    pub net: Name,
}

/// A pin of the cell: its net, layer and rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub net: Name,
    pub layer: Name,
    pub rect: Rect,
}

/// Where a capacitor's current enters one of its plates, or a device's its
/// poly (shapes.py's `Face`): its region's key, the plate's shape by its
/// index, its layer, and where the current enters.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub key: i64,
    pub plate: usize,
    pub layer: Name,
    pub rect: Rect,
}

/// The flat cell as the network reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub shapes: Vec<Shape>,
    pub pins: Vec<Pin>,
    pub faces: Vec<Face>,
}

/// An amount of a node's share of what enters a region: a contact's cuts,
/// an int, or a plate's area under a cell, an int or a float as the
/// Python's was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    Int(i128),
    Float(f64),
}

impl Amount {
    fn float(self) -> f64 {
        match self {
            Amount::Int(n) => n as f64,
            Amount::Float(f) => f,
        }
    }

    fn minus(self, other: Amount) -> Amount {
        match (self, other) {
            (Amount::Int(a), Amount::Int(b)) => Amount::Int(a - b),
            _ => Amount::Float(self.float() - other.float()),
        }
    }

    fn times(self, other: Amount) -> Amount {
        match (self, other) {
            (Amount::Int(a), Amount::Int(b)) => Amount::Int(a * b),
            _ => Amount::Float(self.float() * other.float()),
        }
    }
}

/// A cut or compact array of cuts: its layer, the conductor below it and,
/// on diffusion or a tap, its implant, where its middle is, and its cuts'
/// shapes, by their indices, of which the caller reads which placed cell
/// draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub layer: String,
    pub below: String,
    pub implant: String,
    pub x_nm: f64,
    pub y_nm: f64,
    pub shapes: Vec<usize>,
}

/// A cross-section of a layer's metal: along a grid line or diagonally
/// between two opposing concave corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub layer: String,
    pub span: Span,
}

impl Section {
    /// The length of the cross-section in nm.
    pub fn length(&self) -> f64 {
        self.span.length()
    }

    /// The midpoint of the cross-section in nm.
    pub fn middle(&self) -> (f64, f64) {
        self.span.middle()
    }
}

/// Where current leaves a net: the nodes held at 0 V, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub nodes: Vec<i64>,
    pub name: String,
}

/// Length-weighted linear-interpolated potential averages on the fixed low and
/// high exterior boundaries of a diagonal cross-section's overlap box, for
/// mesh-refinement-invariant voltage drop measurement across diagonal poly runs.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionEnds {
    pub section: usize,
    pub low: Vec<(i64, f64)>,
    pub high: Vec<(i64, f64)>,
}

/// A net's resistor network, as network.py's `Network` holds it: its edges
/// from `a` to `b`, the cuts first; each face's layer and geometry; the
/// cross-sections and the signed faces of each (`rows`, `columns`, `signs`);
/// optional physical boundary averages for diagonal cross-sections
/// (`section_ends`); the wire layers' shapes, by their indices; each pin's
/// exits; and the contacts of each region, in the order first found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub net: String,
    pub nodes: usize,
    pub a: Vec<i64>,
    pub b: Vec<i64>,
    pub cuts: Vec<Cut>,
    pub layers: Vec<String>,
    pub face_layer: Vec<i64>,
    pub face_factor: Vec<f64>,
    pub sections: Vec<Section>,
    pub rows: Vec<i64>,
    pub columns: Vec<i64>,
    pub signs: Vec<i8>,
    pub section_ends: Vec<SectionEnds>,
    pub shapes: Vec<(String, Vec<usize>)>,
    pub pins: Vec<[Exit; 3]>,
    pub contacts: Vec<(i64, Vec<(i64, Amount)>)>,
}

impl Network {
    /// The sign (+1 or -1) of the `k`th entry in `(rows, columns)`, defaulting
    /// to +1 where `signs` is left empty in hand-built test networks.
    pub fn sign(&self, k: usize) -> i8 {
        self.signs.get(k).copied().unwrap_or(1)
    }
}

/// What the Python raised, with its words: network.py's
/// `ElectromigrationError`, an `AssertionError`, or what Python's own
/// arithmetic and indexing raised where coordinates past 2^53 nm round
/// a mesh's lines together: an `OverflowError`, a `ValueError`, an
/// `IndexError` or a `ZeroDivisionError`. A `MemoryError` is the crate's
/// own: a count past its bounds, where the Python would have counted on
/// until memory ran out, refused before anything is allocated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raised {
    Electromigration(String),
    Assertion(String),
    Overflow(String),
    Value(String),
    Index(String),
    ZeroDivision(String),
    Memory(String),
    /// A KeyError of an int key, as a Python dict's lookup raised it.
    Key(i64),
}

/// The words of the OverflowError that the Python's `Rect` raised for an
/// edge past 64 bits (ledare/layout/core_extension.rs).
const PAST_64_BITS: &str = "a coordinate past the 64 bits that a Rect or a Transform holds";

/// The size of the squares that the index sorts shapes into, in nm
/// (the old indexing.py's `_BUCKET`).
const BUCKET: i64 = 2000;

/// The most entries of an `Index`, a rectangle's in each square that it
/// overlaps: some 40 times a large block's.
const MOST_ENTRIES: usize = 1 << 24;

/// the old indexing.py's `Index`: indices by the squares of a grid that their
/// rectangles overlap.
#[derive(Default)]
pub(crate) struct Index {
    buckets: HashMap<(i64, i64), Vec<usize>>,
    entries: usize,
}

/// The squares that `rect` overlaps, columns then rows.
fn squares(rect: &Rect) -> ((i64, i64), (i64, i64)) {
    (
        (rect.x0.div_euclid(BUCKET), rect.x1.div_euclid(BUCKET)),
        (rect.y0.div_euclid(BUCKET), rect.y1.div_euclid(BUCKET)),
    )
}

/// How many squares `rect` overlaps.
fn count(rect: &Rect) -> i128 {
    let ((x0, x1), (y0, y1)) = squares(rect);
    (i128::from(x1) - i128::from(x0) + 1) * (i128::from(y1) - i128::from(y0) + 1)
}

impl Index {
    /// Adds `index` to each square that `rect` overlaps. Raises a
    /// MemoryError where that would make more than `MOST_ENTRIES` entries,
    /// before it adds any, where the old indexing.py would have added them until
    /// memory ran out.
    pub(crate) fn add(&mut self, index: usize, rect: &Rect) -> Result<(), Raised> {
        if count(rect) > (MOST_ENTRIES - self.entries) as i128 {
            return Err(Raised::Memory(format!(
                "a rectangle {rect} over more squares of the index than its {MOST_ENTRIES} entries"
            )));
        }
        let ((x0, x1), (y0, y1)) = squares(rect);
        for i in x0..=x1 {
            for j in y0..=y1 {
                self.buckets.entry((i, j)).or_default().push(index);
                self.entries += 1;
            }
        }
        Ok(())
    }

    /// The indices that share a square with `rect`, sorted: of each of its
    /// squares, or, where it overlaps more squares than the index holds,
    /// of each square held within it, the same.
    pub(crate) fn near(&self, rect: &Rect) -> Vec<usize> {
        let ((x0, x1), (y0, y1)) = squares(rect);
        let mut found: Vec<usize> = if count(rect) > self.buckets.len() as i128 {
            (self.buckets.iter())
                .filter(|((i, j), _)| (x0..=x1).contains(i) && (y0..=y1).contains(j))
                .flat_map(|(_, ks)| ks.iter().copied())
                .collect()
        } else {
            (x0..=x1)
                .flat_map(|i| (y0..=y1).map(move |j| (i, j)))
                .filter_map(|square| self.buckets.get(&square))
                .flatten()
                .copied()
                .collect()
        };
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// the old indexing.py's `Sets`: disjoint sets, each represented by its least
/// member.
#[derive(Default)]
pub(crate) struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    pub(crate) fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    pub(crate) fn find(&mut self, mut i: usize) -> usize {
        let mut root = i;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[i] != root {
            let next = self.parent[i];
            self.parent[i] = root;
            i = next;
        }
        root
    }

    pub(crate) fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// shapes.py's `regions`: each diffusion, tap and poly shape with a net, by
/// its index, to its region, the first index of the touching shapes of its
/// net, diffusion and taps together, poly apart (geometry.py's
/// `regions_by`).
pub fn regions(shapes: &[Shape]) -> HashMap<usize, usize> {
    let kind = |layer: &str| match layer {
        "diff" | "tap" => Some("active"),
        "poly" => Some("poly"),
        _ => None,
    };
    let mut keys: Vec<(&str, &str)> = Vec::new();
    let mut by: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (i, s) in shapes.iter().enumerate() {
        if let Some(kind) = kind(&s.layer)
            && !s.net.is_empty()
        {
            let key = (kind, &*s.net);
            if !by.contains_key(&key) {
                keys.push(key);
            }
            by.entry(key).or_default().push(i);
        }
    }
    let mut found = HashMap::new();
    for key in keys {
        let members = &by[&key];
        let rects: Vec<Rect> = members.iter().map(|&i| shapes[i].rect).collect();
        for group in geometry::regions(&rects) {
            for &k in &group {
                found.insert(members[k], members[group[0]]);
            }
        }
    }
    found
}

/// The Python's `f"{value:.{digits}g}"`.
fn general(value: f64, digits: usize) -> String {
    python_format::format_general(value, digits)
}

/// Why `each_network` stopped: the build raised, or the sink did.
#[derive(Debug, PartialEq)]
pub enum Stopped<E> {
    Raised(Raised),
    Sink(E),
}

impl<E> From<Raised> for Stopped<E> {
    fn from(raised: Raised) -> Self {
        Stopped::Raised(raised)
    }
}

/// Each net's network, by net, sorted, of the flat cell `cell`, its metal
/// meshed within the bounds `size` and `aspect`, its faces where a
/// capacitor's or a device's current enters; given `nets`, only theirs
/// (network.py's `networks`). Raises as the Python did.
pub fn networks(
    cell: &Cell,
    rules: &Rules,
    size: f64,
    aspect: f64,
    nets: Option<&HashSet<String>>,
) -> Result<Vec<Network>, Raised> {
    let mut found = Vec::new();
    let sink = |network| {
        found.push(network);
        Ok::<(), std::convert::Infallible>(())
    };
    each_network(cell, rules, size, aspect, nets, sink).map_err(|stopped| match stopped {
        Stopped::Raised(raised) => raised,
        Stopped::Sink(never) => match never {},
    })?;
    Ok(found)
}

/// As [`networks`], skipping electromigration cross-sections (`sections`,
/// `rows`, `columns`, `signs`, and `section_ends` are left empty) for callers
/// such as matching's `same_wiring` that only need the resistor graph,
/// contacts, and pins. All other fields are bit-for-bit identical to
/// [`networks`].
pub fn networks_without_sections(
    cell: &Cell,
    rules: &Rules,
    size: f64,
    aspect: f64,
    nets: Option<&HashSet<String>>,
) -> Result<Vec<Network>, Raised> {
    let mut found = Vec::new();
    let sink = |network| {
        found.push(network);
        Ok::<(), std::convert::Infallible>(())
    };
    each_network_with_sections(
        cell,
        rules,
        size,
        aspect,
        nets,
        LayerSections::None,
        None,
        sink,
    )
    .map_err(|stopped| match stopped {
        Stopped::Raised(raised) => raised,
        Stopped::Sink(never) => match never {},
    })?;
    Ok(found)
}

/// `networks`, each network given to `sink` as soon as it is built, so
/// that a caller that converts it needn't hold every net's at once; it
/// stops at the first that the build raises or `sink` refuses.
pub fn each_network<E>(
    cell: &Cell,
    rules: &Rules,
    size: f64,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    each_network_with_sections(
        cell,
        rules,
        size,
        aspect,
        nets,
        LayerSections::CurrentDensity(1.0),
        None,
        sink,
    )
}

/// `each_network` with per-layer cross-section policies (`default_sections`
/// overridden by `overrides` per wire layer): e.g. switching electromigration
/// inflates multi-section cutsets per wire layer, while poly checks restrict
/// cross-sections to `poly` with `LayerSections::KeepAllDiagonals` so metal
/// layers stay resistor-graph-only and `narrow_poly` retains every poly
/// diagonal boundary potential sample.
#[allow(clippy::too_many_arguments)]
pub fn each_network_with_sections<E>(
    cell: &Cell,
    rules: &Rules,
    size: f64,
    aspect: f64,
    nets: Option<&HashSet<String>>,
    default_sections: LayerSections,
    overrides: Option<&HashMap<String, LayerSections>>,
    mut sink: impl FnMut(Network) -> Result<(), E>,
) -> Result<(), Stopped<E>> {
    let region_of = regions(&cell.shapes);
    // The shapes of each net to build, by net, each net's in the cell's
    // order: one sorted index rather than a map of a list for each net, so
    // that a cell of many nets holds 8 bytes a shape.
    let shapes = &cell.shapes;
    let net_of = |k: usize| &*shapes[k].net;
    let mut by_net: Vec<usize> = (0..cell.shapes.len())
        .filter(|&k| {
            let net = &cell.shapes[k].net;
            !net.is_empty() && nets.is_none_or(|nets| nets.contains(&**net))
        })
        .collect();
    by_net.sort_by(|&a, &b| net_of(a).cmp(net_of(b)));
    let mut implants = Index::default();
    for (k, s) in cell.shapes.iter().enumerate() {
        if (&*s.layer == "nplus" || &*s.layer == "pplus") && s.net.is_empty() {
            implants.add(k, &s.rect)?;
        }
    }
    // The pins and the faces by net, each in the cell's order, as network.py
    // grouped them once: sorted alike, each net's a run.
    let mut pins: Vec<&Pin> = cell.pins.iter().collect();
    pins.sort_by_key(|pin| &*pin.net);
    let mut faces: Vec<&Face> = cell.faces.iter().collect();
    faces.sort_by_key(|face| &*cell.shapes[face.plate].net);
    let (mut pins, mut faces) = (pins.as_slice(), faces.as_slice());
    let mut cells_left = MOST_CELLS;
    let mut diagonal_budget = DiagonalBudget::default();
    for members in by_net.chunk_by(|&a, &b| net_of(a) == net_of(b)) {
        let net = net_of(members[0]);
        let ours = runs(&mut pins, net, |pin| &*pin.net);
        let faced = runs(&mut faces, net, |face| &*cell.shapes[face.plate].net);
        let builder = Builder::new(
            net,
            cell,
            members.to_vec(),
            &region_of,
            ours,
            rules,
            &implants,
            size,
            aspect,
            faced,
            default_sections,
            overrides,
            &mut cells_left,
            &mut diagonal_budget,
        )?;
        sink(builder.build(&mut diagonal_budget)?).map_err(Stopped::Sink)?;
    }
    Ok(())
}

/// The run of `sorted`, sorted by `net_of`, that is `net`'s, taken off its
/// front with those of the nets before it.
fn runs<'a, T>(sorted: &mut &[&'a T], net: &str, net_of: impl Fn(&'a T) -> &'a str) -> Vec<&'a T> {
    let start = sorted.partition_point(|item| net_of(*item) < net);
    let end = sorted.partition_point(|item| net_of(*item) <= net);
    let found = sorted[start..end].to_vec();
    *sorted = &sorted[end..];
    found
}

struct Builder<'a> {
    net: &'a str,
    shapes: &'a [Shape],
    members: Vec<usize>,
    region_of: &'a HashMap<usize, usize>,
    pins: Vec<&'a Pin>,
    rules: &'a Rules,
    implants: &'a Index,
    faces: Vec<&'a Face>,
    /// Each layer's member shapes, indexed.
    index: HashMap<&'a str, Index>,
    node_layers: Vec<&'a str>,
    /// The wire layers' member shapes, by layer in the order first found.
    rects: Vec<(&'a str, Vec<usize>)>,
    nodes: Sets,
    /// Each wire layer's meshes, with the node of each one's first cell,
    /// and the pieces by where they are.
    meshes: BTreeMap<&'a str, Vec<(RawMesh, usize)>>,
    places: HashMap<&'a str, Index>,
    cuts: Vec<Cut>,
    ends: Vec<(usize, usize)>,
    contacts: Vec<(i64, Vec<(usize, Amount)>)>,
    /// Each region's place in `contacts`.
    contact_at: HashMap<i64, usize>,
    /// Each wire layer's pin exit nodes paired with their exact doubled
    /// integer coordinates `(2 * x, 2 * y)`.
    pin_points: HashMap<String, Vec<PinPoint>>,
    /// Each wire layer's cut/via attachment nodes (on either side of a cut).
    cut_nodes: HashMap<String, Vec<usize>>,
    default_sections: LayerSections,
    section_overrides: Option<&'a HashMap<String, LayerSections>>,
}

type PinPoint = (usize, (i128, i128));
type PinExit = ((f64, f64), (i128, i128), &'static str);
type WeightedEnd = Vec<(i64, f64)>;

/// A pin's three exit points: `(rounded_xy, exact_doubled_xy, name)`, matching
/// `Builder::pin`'s exact order and floating-point arithmetic.
fn pin_exits(r: &Rect) -> [PinExit; 3] {
    let x2 = i128::from(r.x0) + i128::from(r.x1);
    let y2 = i128::from(r.y0) + i128::from(r.y1);
    let x = x2 as f64 / 2.0;
    let y = y2 as f64 / 2.0;
    let (w, h) = r.spans();
    let half2 = w.min(h);
    let half = half2 as f64 / 2.0;
    let ends = if w >= h {
        [
            (
                (r.x0 as f64 + half, y),
                (2 * i128::from(r.x0) + half2, y2),
                "left end",
            ),
            (
                (r.x1 as f64 - half, y),
                (2 * i128::from(r.x1) - half2, y2),
                "right end",
            ),
        ]
    } else {
        [
            (
                (x, r.y0 as f64 + half),
                (x2, 2 * i128::from(r.y0) + half2),
                "lower end",
            ),
            (
                (x, r.y1 as f64 - half),
                (x2, 2 * i128::from(r.y1) - half2),
                "upper end",
            ),
        ]
    };
    [((x, y), (x2, y2), "middle"), ends[0], ends[1]]
}

impl<'a> Builder<'a> {
    fn layer_sections(&self, layer: &str) -> LayerSections {
        self.section_overrides
            .and_then(|map| map.get(layer).copied())
            .unwrap_or(self.default_sections)
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        net: &'a str,
        cell: &'a Cell,
        members: Vec<usize>,
        region_of: &'a HashMap<usize, usize>,
        pins: Vec<&'a Pin>,
        rules: &'a Rules,
        implants: &'a Index,
        size: f64,
        aspect: f64,
        faces: Vec<&'a Face>,
        default_sections: LayerSections,
        section_overrides: Option<&'a HashMap<String, LayerSections>>,
        cells_left: &mut usize,
        diagonal_budget: &mut DiagonalBudget,
    ) -> Result<Builder<'a>, Raised> {
        let shapes = &cell.shapes;
        let mut index: HashMap<&str, Index> = HashMap::new();
        for &k in &members {
            index
                .entry(&*shapes[k].layer)
                .or_default()
                .add(k, &shapes[k].rect)?;
        }
        let wires: HashSet<&str> = rules.wires.iter().map(String::as_str).collect();
        let node_layers: Vec<&str> = (rules.node_layers.iter())
            .map(String::as_str)
            .filter(|layer| !wires.contains(layer))
            .collect();
        let mut rects: Vec<(&str, Vec<usize>)> = Vec::new();
        let mut rects_at: HashMap<&str, usize> = HashMap::new();
        for &k in &members {
            let layer = &*shapes[k].layer;
            if wires.contains(layer) {
                let at = *rects_at.entry(layer).or_insert_with(|| {
                    rects.push((layer, Vec::new()));
                    rects.len() - 1
                });
                rects[at].1.push(k);
            }
        }
        let mode_of = |layer: &str| {
            section_overrides
                .and_then(|map| map.get(layer).copied())
                .unwrap_or(default_sections)
        };
        let mut faces_by_layer: HashMap<&'a str, Vec<&'a Face>> = HashMap::new();
        let mut pins_by_layer: HashMap<&'a str, Vec<&'a Pin>> = HashMap::new();
        for &f in &faces {
            if matches!(mode_of(&f.layer), LayerSections::CurrentDensity(_)) {
                faces_by_layer.entry(&*f.layer).or_default().push(f);
            }
        }
        for &p in &pins {
            if matches!(mode_of(&p.layer), LayerSections::CurrentDensity(_)) {
                pins_by_layer.entry(&*p.layer).or_default().push(p);
            }
        }
        let mut builder = Builder {
            net,
            shapes,
            members,
            region_of,
            pins,
            rules,
            implants,
            faces,
            index,
            node_layers,
            rects: Vec::new(),
            nodes: Sets::default(),
            meshes: BTreeMap::new(),
            places: HashMap::new(),
            cuts: Vec::new(),
            ends: Vec::new(),
            contacts: Vec::new(),
            contact_at: HashMap::new(),
            pin_points: HashMap::new(),
            cut_nodes: HashMap::new(),
            default_sections,
            section_overrides,
        };
        let mut sorted = rects.clone();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        let rect_f64 = |r: &Rect| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64];
        for (layer, ks) in &sorted {
            let layer: &'a str = layer;
            let piece_rects: Vec<Rect> = ks.iter().map(|&k| shapes[k].rect).collect();
            let layer_sections = builder.layer_sections(layer);
            let groups = geometry::regions(&piece_rects);
            let least = match rules.min_width_nm.get(layer).copied().unwrap_or(0) {
                0 => {
                    let mut best: Option<i128> = None;
                    let mut local_budget = DiagonalBudget::default();
                    for group in &groups {
                        let piece_least = if group.len() >= 2
                            && size != 0.0
                            && !size.is_nan()
                            && group
                                .iter()
                                .any(|&k| exact::near_f64_limit(&piece_rects[k]))
                        {
                            let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
                            let active_budget: &mut DiagonalBudget =
                                if layer_sections.has_sections() {
                                    &mut *diagonal_budget
                                } else {
                                    &mut local_budget
                                };
                            mesh::canonical_min_feature_nm(&piece, active_budget)?
                        } else {
                            None
                        };
                        let found = piece_least.unwrap_or_else(|| {
                            group
                                .iter()
                                .map(|&k| {
                                    let (w, h) = piece_rects[k].spans();
                                    w.min(h)
                                })
                                .min()
                                .unwrap_or(0)
                        });
                        best = Some(best.map_or(found, |cur| cur.min(found)));
                    }
                    best.unwrap_or(0)
                }
                least => i128::from(least),
            };
            let joining_cuts = builder.joining(layer);
            let mut joining = Index::default();
            for (k, cut) in joining_cuts.iter().enumerate() {
                joining.add(k, cut)?;
            }
            let layer_faces = faces_by_layer.get(layer).map(Vec::as_slice).unwrap_or(&[]);
            let layer_pins = pins_by_layer.get(layer).map(Vec::as_slice).unwrap_or(&[]);
            let mut layer_obstacles = if matches!(layer_sections, LayerSections::CurrentDensity(_))
                && (!layer_faces.is_empty() || !layer_pins.is_empty())
            {
                let count = layer_faces
                    .len()
                    .saturating_add(layer_pins.len().saturating_mul(3));
                LazyRectTree::lazy(count, move || {
                    let mut extra = Vec::with_capacity(count);
                    for f in layer_faces {
                        extra.push(rect_f64(&f.rect));
                    }
                    for p in layer_pins {
                        for ((px, py), _, _) in pin_exits(&p.rect) {
                            extra.push([px, py, px, py]);
                        }
                    }
                    extra
                })
            } else {
                LazyRectTree::empty()
            };
            let mut layer_meshes = Vec::new();
            let places = builder.places.entry(layer).or_default();
            for group in groups {
                let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
                let mut under: Vec<usize> = (piece.iter())
                    .flat_map(|r| {
                        let found: Vec<usize> = (joining.near(r).into_iter())
                            .filter(|&k| joining_cuts[k].overlaps(r))
                            .collect();
                        found
                    })
                    .collect();
                under.sort_unstable();
                under.dedup();
                let cuts: Vec<Rect> = under.iter().map(|&k| joining_cuts[k]).collect();
                let bound = Rect::bounding(piece.iter().copied()).expect("a piece has shapes");
                let raw = mesh::meshed_raw(
                    &piece,
                    least as f64 * size,
                    aspect,
                    &cuts,
                    &mut layer_obstacles,
                    *cells_left,
                    layer_sections,
                    diagonal_budget,
                )?;
                *cells_left -= raw.mesh.cells.len();
                // A piece whose grid lines all round to one float has no
                // cell, where network.py took its first node's index.
                if raw.mesh.cells.is_empty() {
                    return Err(Raised::Index("list index out of range".to_string()));
                }
                let first = builder.nodes.parent.len();
                for _ in &raw.mesh.cells {
                    builder.nodes.add();
                }
                places.add(layer_meshes.len(), &bound)?;
                layer_meshes.push((raw, first));
            }
            builder.meshes.insert(layer, layer_meshes);
        }
        builder.rects = rects;
        Ok(builder)
    }

    /// `_joining`: the net's cuts that join wire layer `layer` to another.
    fn joining(&self, layer: &str) -> Vec<Rect> {
        (self.members.iter())
            .filter_map(|&k| {
                let cut = self.rules.cuts.get(&*self.shapes[k].layer)?;
                (layer == cut.above || cut.below.iter().any(|b| b == layer))
                    .then_some(self.shapes[k].rect)
            })
            .collect()
    }

    fn joined(&mut self, nodes: &[usize]) -> Option<usize> {
        let (&first, rest) = nodes.split_first()?;
        for &node in rest {
            self.nodes.union(first, node);
        }
        Some(first)
    }

    /// `_near`: the meshes of wire layer `layer`'s pieces near `rect`.
    fn near(&self, layer: &str, rect: &Rect) -> Vec<(&Mesh, usize)> {
        let Some(meshes) = self.meshes.get(layer) else {
            return Vec::new();
        };
        if meshes.is_empty() {
            return Vec::new();
        }
        let Some(places) = self.places.get(layer) else {
            return Vec::new();
        };
        (places.near(rect).into_iter())
            .map(|k| (&meshes[k].0.mesh, meshes[k].1))
            .collect()
    }

    /// `_at`: the nodes of the cells of `layer`'s meshes whose closed
    /// rectangles hold (x, y), found near the nanometre square that holds
    /// it, `Rect(x0, y0, x0 + 1, y0 + 1)`, which raised the OverflowError
    /// of its edge past 64 bits, in its words.
    fn at(&self, layer: &str, x: f64, y: f64) -> Result<Vec<usize>, Raised> {
        // A pin's middle or end, of edges of 64 bits: finite, and within
        // 2^64 of nought, so the floor is an exact i128.
        let (fx, fy) = (x.floor() as i128, y.floor() as i128);
        let edge = |nm: i128| {
            i64::try_from(nm).map_err(|_| {
                Raised::Overflow(format!("{nm}: an edge past the 64 bits that a Rect holds"))
            })
        };
        let near = Rect {
            x0: edge(fx)?,
            y0: edge(fy)?,
            x1: edge(fx + 1)?,
            y1: edge(fy + 1)?,
        };
        Ok((self.near(layer, &near).into_iter())
            .flat_map(|(mesh, first)| mesh.at(x, y).into_iter().map(move |k| first + k))
            .collect())
    }

    fn under(&self, layer: &str, rect: &Rect) -> Vec<usize> {
        (self.near(layer, rect).into_iter())
            .flat_map(|(mesh, first)| mesh.over(rect).into_iter().map(move |k| first + k))
            .collect()
    }

    fn point(&mut self, layer: &str, x: f64, y: f64) -> Result<Option<usize>, Raised> {
        let nodes = self.at(layer, x, y)?;
        Ok(self.joined(&nodes))
    }

    /// `_over`: the net's shapes on `layers` that shape `k` overlaps.
    fn over(&self, k: usize, layers: &[&str]) -> Vec<usize> {
        let rect = &self.shapes[k].rect;
        let mut found = Vec::new();
        for layer in layers {
            if let Some(index) = self.index.get(layer) {
                found.extend(
                    (index.near(rect).into_iter()).filter(|&j| self.shapes[j].rect.overlaps(rect)),
                );
            }
        }
        found
    }

    fn implant(&self, k: usize) -> Result<String, Raised> {
        let rect = &self.shapes[k].rect;
        let mut found: Vec<&str> = (self.implants.near(rect).into_iter())
            .filter(|&j| self.shapes[j].rect.overlaps(rect))
            .map(|j| &*self.shapes[j].layer)
            .collect();
        found.sort_unstable();
        found.dedup();
        if found.len() != 1 {
            let named = if found.is_empty() {
                "no implant".to_string()
            } else {
                found.join(" and ")
            };
            return Err(Raised::Electromigration(format!(
                "the contact of {} at {rect} is on diffusion with {named}, not one",
                self.net
            )));
        }
        Ok(found[0].to_string())
    }

    fn cuts(&mut self) -> Result<(), Raised> {
        let mut by_layer: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        let mut lows: HashMap<usize, usize> = HashMap::new();
        for &k in &self.members {
            let layer = &self.shapes[k].layer;
            let Some(cut) = self.rules.cuts.get(&**layer) else {
                continue;
            };
            let below_layers: Vec<&str> = cut.below.iter().map(String::as_str).collect();
            let below = self.over(k, &below_layers);
            let above = self.over(k, &[cut.above.as_str()]);
            if below.is_empty() || above.is_empty() {
                continue;
            }
            let low: Vec<usize> = (below.iter().copied())
                .filter(|&j| self.node_layers.contains(&&*self.shapes[j].layer))
                .collect();
            let key = match low.first() {
                Some(&j) => {
                    let region = self.region_of[&j];
                    lows.insert(k, region);
                    format!("region {region}")
                }
                None => self.shapes[below[0]].layer.to_string(),
            };
            by_layer
                .entry((layer.to_string(), key))
                .or_default()
                .push(k);
        }
        for ((layer, _), ks) in by_layer {
            let cut = &self.rules.cuts[&layer];
            let gap = cut.space_nm.max(cut.array_space_nm);
            let mut arrays = Sets::default();
            for _ in &ks {
                arrays.add();
            }
            let position: HashMap<usize, usize> =
                ks.iter().enumerate().map(|(i, &k)| (k, i)).collect();
            let mut index = Index::default();
            for &k in &ks {
                index.add(k, &self.shapes[k].rect)?;
            }
            for &k in &ks {
                let rect = &self.shapes[k].rect;
                // `Rect.grown`'s errors, as the Python's raised them.
                let grown = (rect.checked_grown(gap, gap))
                    .ok_or_else(|| Raised::Overflow(PAST_64_BITS.to_string()))?
                    .map_err(|empty| Raised::Value(empty.to_string()))?;
                for other in index.near(&grown) {
                    let close = rect
                        .distance(&self.shapes[other].rect)
                        .is_some_and(|d| d <= gap as f64);
                    if other > k && close {
                        arrays.union(position[&k], position[&other]);
                    }
                }
            }
            let mut clusters: Vec<Vec<usize>> = Vec::new();
            let mut cluster_of: HashMap<usize, usize> = HashMap::new();
            for &k in &ks {
                let root = arrays.find(position[&k]);
                let at = *cluster_of.entry(root).or_insert_with(|| {
                    clusters.push(Vec::new());
                    clusters.len() - 1
                });
                clusters[at].push(k);
            }
            for cluster in clusters {
                for array in self.compact(&cluster, cut) {
                    self.array(&layer, &array, &lows)?;
                }
            }
        }
        Ok(())
    }

    fn compact(&self, cluster: &[usize], cut: &CutRule) -> Vec<Vec<usize>> {
        let rects = cluster.iter().map(|&k| self.shapes[k].rect);
        let bound = Rect::bounding(rects).expect("a cluster has cuts");
        let mut layers: Vec<&str> = cut.below.iter().map(String::as_str).collect();
        layers.push(&cut.above);
        let widest = (cluster.iter())
            .flat_map(|&k| self.over(k, &layers))
            .map(|j| {
                let (w, h) = self.shapes[j].rect.spans();
                w.min(h)
            })
            .max()
            .unwrap_or(0);
        let (w, h) = bound.spans();
        if w.max(h) <= widest {
            vec![cluster.to_vec()]
        } else {
            cluster.iter().map(|&k| vec![k]).collect()
        }
    }

    fn side(&mut self, layer: &str, array: &[usize]) -> Result<usize, Raised> {
        let mut cells: Vec<usize> = (array.iter())
            .flat_map(|&k| self.under(layer, &self.shapes[k].rect))
            .collect();
        cells.sort_unstable();
        cells.dedup();
        self.joined(&cells).ok_or_else(|| {
            Raised::Assertion(format!(
                "{}'s cuts at {} are on no {layer}",
                self.net, self.shapes[array[0]].rect
            ))
        })
    }

    fn contact(&mut self, key: i64, node: usize, amount: Amount) {
        let at = match self.contact_at.get(&key) {
            Some(&at) => at,
            None => {
                self.contact_at.insert(key, self.contacts.len());
                self.contacts.push((key, Vec::new()));
                self.contacts.len() - 1
            }
        };
        self.contacts[at].1.push((node, amount));
    }

    fn array(
        &mut self,
        layer: &str,
        array: &[usize],
        lows: &HashMap<usize, usize>,
    ) -> Result<(), Raised> {
        let cut = &self.rules.cuts[layer];
        let first = array[0];
        let below_layers: Vec<&str> = cut.below.iter().map(String::as_str).collect();
        let over_first = self.over(first, &below_layers);
        let mut below_layer = self.shapes[over_first[0]].layer.clone();
        let mut implant = String::new();
        let below = match lows.get(&first) {
            Some(&region) => {
                let low: Vec<usize> = (over_first.iter().copied())
                    .filter(|&j| self.node_layers.contains(&&*self.shapes[j].layer))
                    .collect();
                below_layer = self.shapes[low[0]].layer.clone();
                let node = self.nodes.add();
                self.contact(region as i64, node, Amount::Int(array.len() as i128));
                if &*below_layer != "poly" {
                    implant = self.implant(first)?;
                }
                node
            }
            None => {
                let below_layer = below_layer.clone();
                self.side(&below_layer, array)?
            }
        };
        let above_layer = cut.above.clone();
        let above = self.side(&above_layer, array)?;
        if self.layer_sections(&below_layer).has_sections()
            && self.meshes.contains_key(&*below_layer)
        {
            self.cut_nodes
                .entry(below_layer.to_string())
                .or_default()
                .push(below);
        }
        if self.layer_sections(&above_layer).has_sections() {
            self.cut_nodes
                .entry(above_layer.clone())
                .or_default()
                .push(above);
        }
        let bound = Rect::bounding(array.iter().map(|&k| self.shapes[k].rect)).expect("cuts");
        self.ends.push((below, above));
        self.cuts.push(Cut {
            layer: layer.to_string(),
            below: below_layer.to_string(),
            implant,
            x_nm: (i128::from(bound.x0) + i128::from(bound.x1)) as f64 / 2.0,
            y_nm: (i128::from(bound.y0) + i128::from(bound.y1)) as f64 / 2.0,
            shapes: array.to_vec(),
        });
        Ok(())
    }

    /// `_faces`: the cells of each plate's mesh over where the current
    /// enters it, each a share by its area there, as the Python computed
    /// it: an int where each edge it took was the face's, else a float.
    fn faces(&mut self) {
        let faces = self.faces.clone();
        for face in faces {
            let r = face.rect;
            let mut found = Vec::new();
            for (mesh, first) in self.near(&face.layer, &r) {
                for k in mesh.over(&r) {
                    let [x0, y0, x1, y1] = mesh.cells[k];
                    let lesser = |cell: f64, edge: i64| {
                        if (edge as f64) < cell {
                            Amount::Int(edge.into())
                        } else {
                            Amount::Float(cell)
                        }
                    };
                    let greater = |cell: f64, edge: i64| {
                        if (edge as f64) > cell {
                            Amount::Int(edge.into())
                        } else {
                            Amount::Float(cell)
                        }
                    };
                    let width = lesser(x1, r.x1).minus(greater(x0, r.x0));
                    let height = lesser(y1, r.y1).minus(greater(y0, r.y0));
                    found.push((first + k, width.times(height)));
                }
            }
            for (node, area) in found {
                self.contact(face.key, node, area);
            }
        }
    }

    fn pin(&mut self, pin: &Pin) -> Result<[Exit; 3], Raised> {
        let r = &pin.rect;
        let place = format!("pin {} {r}", pin.layer);
        if self.under(&pin.layer, r).is_empty() {
            return Err(Raised::Electromigration(format!(
                "the {place} of {} has no {} of its net under it",
                self.net, pin.layer
            )));
        }
        let mut found = Vec::new();
        for ((px, py), exact, name) in pin_exits(r) {
            let Some(node) = self.point(&pin.layer, px, py)? else {
                return Err(Raised::Electromigration(format!(
                    "the {place} of {}: its {name}, at ({}, {}) um, where the check has the \
                     current leave it, is over none of its net's {}",
                    self.net,
                    general(px / 1000.0, 4),
                    general(py / 1000.0, 4),
                    pin.layer
                )));
            };
            if self.layer_sections(&pin.layer).has_sections() {
                self.pin_points
                    .entry(pin.layer.to_string())
                    .or_default()
                    .push((node, exact));
            }
            found.push(Exit {
                nodes: vec![node as i64],
                name: format!("{place} alone, at its {name}"),
            });
        }
        let [middle, low, high]: [Exit; 3] = found.try_into().expect("three exits");
        Ok([middle, low, high])
    }

    fn build(mut self, diagonal_budget: &mut DiagonalBudget) -> Result<Network, Raised> {
        self.cuts()?;
        self.faces();
        let pins = self.pins.clone();
        let mut exits = Vec::new();
        for pin in pins {
            exits.push(self.pin(pin)?);
        }
        let mut numbers: HashMap<usize, i64> = HashMap::new();
        let mut number = |nodes: &mut Sets, node: usize| -> i64 {
            let root = nodes.find(node);
            let next = numbers.len() as i64;
            *numbers.entry(root).or_insert(next)
        };
        let ends = std::mem::take(&mut self.ends);
        let mut a: Vec<i64> = ends
            .iter()
            .map(|&(below, _)| number(&mut self.nodes, below))
            .collect();
        let mut b: Vec<i64> = ends
            .iter()
            .map(|&(_, above)| number(&mut self.nodes, above))
            .collect();
        let mut layers = Vec::new();
        let mut face_layer: Vec<i64> = Vec::new();
        let mut factors: Vec<f64> = Vec::new();
        let mut sections = Vec::new();
        let mut section_ends = Vec::new();
        let (mut rows, mut columns, mut signs) = (Vec::new(), Vec::new(), Vec::new());
        let meshes = std::mem::take(&mut self.meshes);
        let pin_points = std::mem::take(&mut self.pin_points);
        let cut_nodes = std::mem::take(&mut self.cut_nodes);
        let faces_by_layer: HashMap<&'a str, Vec<Rect>> = if meshes.iter().any(|(layer, pieces)| {
            matches!(self.layer_sections(layer), LayerSections::CurrentDensity(_))
                && pieces.iter().any(|(raw, _)| !raw.diagonals.is_empty())
        }) {
            let mut by_layer: HashMap<&'a str, Vec<Rect>> = HashMap::new();
            for &f in &self.faces {
                if matches!(
                    self.layer_sections(&f.layer),
                    LayerSections::CurrentDensity(_)
                ) {
                    by_layer.entry(&*f.layer).or_default().push(f.rect);
                }
            }
            by_layer
        } else {
            HashMap::new()
        };
        struct BuiltSection {
            span: Span,
            faces: Vec<(usize, i8)>,
            ends: Option<(WeightedEnd, WeightedEnd)>,
        }
        for (layer, pieces) in &meshes {
            layers.push(layer.to_string());
            let layer_sections = self.layer_sections(layer);
            let with_layer_sections = layer_sections.has_sections();
            let any_diagonals =
                with_layer_sections && pieces.iter().any(|(raw, _)| !raw.diagonals.is_empty());
            let mut pins_by_root: HashMap<usize, Vec<(i128, i128)>> = HashMap::new();
            let mut cut_roots: HashSet<usize> = HashSet::new();
            let mut layer_face_tree = if any_diagonals {
                if let Some(layer_pins) = pin_points.get(*layer) {
                    diagonal_budget.take_steps(layer_pins.len())?;
                    for &(node, pt) in layer_pins {
                        let root = self.nodes.find(node);
                        pins_by_root.entry(root).or_default().push(pt);
                    }
                }
                if let Some(layer_cuts) = cut_nodes.get(*layer) {
                    diagonal_budget.take_steps(layer_cuts.len())?;
                    for &node in layer_cuts {
                        cut_roots.insert(self.nodes.find(node));
                    }
                }
                let layer_faces = faces_by_layer.get(*layer).map(Vec::as_slice).unwrap_or(&[]);
                if matches!(layer_sections, LayerSections::CurrentDensity(_))
                    && !layer_faces.is_empty()
                {
                    LazyRectTree::lazy(layer_faces.len(), move || {
                        layer_faces
                            .iter()
                            .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
                            .collect()
                    })
                } else {
                    LazyRectTree::empty()
                }
            } else {
                LazyRectTree::empty()
            };
            let mut found: Vec<BuiltSection> = Vec::new();
            for (raw, first) in pieces {
                let mesh = &raw.mesh;
                let offset = face_layer.len();
                face_layer.extend(std::iter::repeat_n(layers.len() as i64 - 1, mesh.a.len()));
                factors.extend(&mesh.factor);
                for &k in &mesh.a {
                    a.push(number(&mut self.nodes, first + k));
                }
                for &k in &mesh.b {
                    b.push(number(&mut self.nodes, first + k));
                }
                if !with_layer_sections {
                    continue;
                }
                found.extend(mesh.sections.iter().map(|s| {
                    BuiltSection {
                        span: s.span,
                        faces: s
                            .faces
                            .iter()
                            .map(|&(f, sign)| (offset + f, sign))
                            .collect(),
                        ends: None,
                    }
                }));
                if !raw.diagonals.is_empty() {
                    let specials = mesh::collect_specials(
                        mesh,
                        *first,
                        &mut |n| self.nodes.find(n),
                        &cut_roots,
                        &pins_by_root,
                        diagonal_budget,
                    )?;
                    let built = raw.finalize_diagonals(
                        layer,
                        self.net,
                        *first,
                        &mut |n| self.nodes.find(n),
                        &specials,
                        &mut layer_face_tree,
                        layer_sections,
                        diagonal_budget,
                    )?;
                    for item in built {
                        let mut map_end =
                            |nodes: &mut Sets,
                             end: Vec<(usize, f64)>,
                             budget: &mut DiagonalBudget|
                             -> Result<Vec<(i64, f64)>, Raised> {
                                budget.take_steps(end.len())?;
                                let mut mapped: Vec<(i64, f64)> = end
                                    .into_iter()
                                    .map(|(root, w)| (number(nodes, root), w))
                                    .collect();
                                exact::sort_budgeted_by(
                                    &mut mapped,
                                    |a, b| a.0.cmp(&b.0),
                                    || budget.take_step(),
                                )?;
                                Ok(mapped)
                            };
                        let ends = if item.low_end.is_empty() && item.high_end.is_empty() {
                            None
                        } else {
                            let low = map_end(&mut self.nodes, item.low_end, diagonal_budget)?;
                            let high = map_end(&mut self.nodes, item.high_end, diagonal_budget)?;
                            Some((low, high))
                        };
                        found.push(BuiltSection {
                            span: item.run.span,
                            faces: item
                                .run
                                .faces
                                .into_iter()
                                .map(|(f, sign)| (offset + f, sign))
                                .collect(),
                            ends,
                        });
                    }
                }
            }
            if with_layer_sections {
                // Orthogonal sections always precede diagonal sections under
                // `Span::cmp_key`; keep orthogonal sorting untouched while
                // budgeting all diagonal section ordering across pieces.
                let mut ortho = Vec::new();
                let mut diags = Vec::new();
                for item in found {
                    if matches!(item.span, Span::Diagonal { .. }) {
                        diags.push(item);
                    } else {
                        ortho.push(item);
                    }
                }
                ortho.sort_by(|x, y| x.span.cmp_key(y.span));
                let mut diag_order: Vec<usize> = (0..diags.len()).collect();
                if diag_order.len() > 1 {
                    diagonal_budget.take_steps(diag_order.len())?;
                    exact::sort_budgeted_by(
                        &mut diag_order,
                        |&a, &b| diags[a].span.cmp_key(diags[b].span),
                        || diagonal_budget.take_step(),
                    )?;
                }
                let mut diag_slots: Vec<Option<BuiltSection>> =
                    diags.into_iter().map(Some).collect();
                let ordered = ortho.into_iter().chain(
                    diag_order
                        .into_iter()
                        .map(|i| diag_slots[i].take().expect("unique diagonal index")),
                );
                for item in ordered {
                    let section = sections.len();
                    rows.extend(std::iter::repeat_n(section as i64, item.faces.len()));
                    columns.extend(item.faces.iter().map(|&(f, _)| f as i64));
                    signs.extend(item.faces.iter().map(|&(_, sign)| sign));
                    if let Some((low, high)) = item.ends {
                        section_ends.push(SectionEnds { section, low, high });
                    }
                    sections.push(Section {
                        layer: layer.to_string(),
                        span: item.span,
                    });
                }
            }
        }
        let pins: Vec<[Exit; 3]> = (exits.into_iter())
            .map(|exits| {
                exits.map(|e| Exit {
                    nodes: e
                        .nodes
                        .iter()
                        .map(|&n| number(&mut self.nodes, n as usize))
                        .collect(),
                    name: e.name,
                })
            })
            .collect();
        let contacts: Vec<(i64, Vec<(i64, Amount)>)> = (std::mem::take(&mut self.contacts)
            .into_iter())
        .map(|(region, found)| {
            let found = (found.into_iter())
                .map(|(node, amount)| (number(&mut self.nodes, node), amount))
                .collect();
            (region, found)
        })
        .collect();
        Ok(Network {
            net: self.net.to_string(),
            nodes: numbers.len(),
            a,
            b,
            cuts: self.cuts,
            layers,
            face_layer,
            face_factor: factors,
            sections,
            rows,
            columns,
            signs,
            section_ends,
            shapes: (self.rects.into_iter())
                .map(|(layer, ks)| (layer.to_string(), ks))
                .collect(),
            pins,
            contacts,
        })
    }
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
