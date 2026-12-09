// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's order, the key that breaks the objective's ties
//! (decisions/routing.md, "The lowering's objective is
//! lexicographic: ..."), and the native object that holds a shape drawn
//! before the routing (`Places`, `places` and `Holders`). A key compares by
//! its kind first, then by its fields in turn (`Key`, `ShapeKey`), and a
//! rectangle in its frame is exact in i128, as a frame's place may take its
//! edges past 64 bits.

use std::cell::OnceCell;
use std::collections::HashMap;

use circuit_rust_proto::ledare::module;
use exact::Ordered;
use geometry::{Intervals, Rect};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Graph;
use lowered_rows::{Object, Role, Rows};
use placing::Footprint;
use request::Request;
use shapes::Shape;
use tech::Tech;

/// A rectangle's edges, x0, y0, x1 and y1, less its frame's place.
pub type Edges = (i128, i128, i128, i128);

/// A native object's place: its row's among the layout's rows from the top
/// (theirs all where no row holds it), its role's, its rectangle in its
/// row's frame and its net's among the schematic's nets.
pub type NativeKey = (usize, usize, Edges, usize);

/// An object's key (`Places::of`): a graph object's, by its place in the
/// graph's lists; a native object's; or, after both, the name of what
/// neither holds.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Graph(usize),
    Native(NativeKey),
    Other(String),
}

/// A shape's key (`Places::shape`): a routing shape's, its owner's key and
/// its layer's place; one drawn before the routing after every routing
/// shape, by its holder's key, its layer's place, its rectangle in its
/// holder's frame and its net's place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShapeKey {
    Routing(Key, usize),
    Base(Key, usize, Edges, usize),
}

/// The graph's order on the IR's places and roles, never a name's spelling
/// (`Places`): a graph object by its place in the graph's lists, its nodes
/// and then its segments; a native object after every graph object, by its
/// row's place among the layout's rows from the top, its role (the row's
/// bound, its rail, a box of one net's metal, a contact's support), its
/// rectangle in its row's frame and its net's place in the schematic's
/// nets; one that no row holds after the rows', by its role, its rectangle
/// in the layout's frame and its net's place; a layer by the PDK's order,
/// bottom up; and where each native object's row's frame stands, x and y,
/// in the layout's (`frames`).
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub graph: HashMap<String, usize>,
    pub native: HashMap<String, NativeKey>,
    pub layers: HashMap<String, usize>,
    pub nets: HashMap<String, usize>,
    pub frames: HashMap<String, (i64, i64)>,
}

impl Places {
    /// An object's key (`of`).
    pub fn of(&self, name: &str) -> Key {
        if let Some(&place) = self.graph.get(name) {
            return Key::Graph(place);
        }
        if let Some(&key) = self.native.get(name) {
            return Key::Native(key);
        }
        Key::Other(name.to_string())
    }

    /// A layer's place, one that the PDK's cuts name none of after every
    /// one's (`layer`).
    pub fn layer(&self, layer: &str) -> usize {
        self.layers.get(layer).copied().unwrap_or(self.layers.len())
    }

    /// A net's place, a shape of no net after every net's (`net`).
    pub fn net(&self, net: &str) -> usize {
        self.nets.get(net).copied().unwrap_or(self.nets.len())
    }

    /// A shape's key (`shape`): a routing shape's, its owner and its layer,
    /// a node's pads by layer from the bottom up, a segment's wire after
    /// every node's; one drawn before the routing (`base`) after every
    /// routing shape, by its holder, its layer, its rectangle in its
    /// holder's frame and its net's place.
    pub fn shape(&self, f: &Footprint, base: Option<&Shape>) -> ShapeKey {
        let Some(base) = base else {
            return ShapeKey::Routing(self.of(f.object()), self.layer(&f.layer));
        };
        let (dx, dy) = self.frames.get(&f.owner).copied().unwrap_or((0, 0));
        ShapeKey::Base(
            self.of(&f.owner),
            self.layer(&base.layer),
            in_frame(&base.rect, dx, dy),
            self.net(&base.net),
        )
    }
}

/// `r`'s edges less a frame's place, exactly.
fn in_frame(r: &Rect, dx: i64, dy: i64) -> Edges {
    let (dx, dy) = (i128::from(dx), i128::from(dy));
    (
        i128::from(r.x0) - dx,
        i128::from(r.y0) - dy,
        i128::from(r.x1) - dx,
        i128::from(r.y1) - dy,
    )
}

/// A native object's role's place in its key: a row's bound first, then its
/// rail, its boxes of one net's metal and its contacts' supports, and an
/// object that no row holds last.
fn role_place(role: Option<Role>) -> usize {
    match role {
        Some(Role::Bound) => 0,
        Some(Role::Rail) => 1,
        Some(Role::Metal) => 2,
        Some(Role::Support) => 3,
        None => 4,
    }
}

/// A graph's node's name, "" where its kind is unset, which the decoding
/// refuses.
fn node_name(kind: &Option<Kind>) -> &str {
    match kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => "",
    }
}

/// The graph's order for `graph` lowered on `request`'s rows (`places`). Of
/// names that a list repeats, the last's place is the name's; of a layer
/// that the cuts name twice, the first's.
pub fn places(request: &Request, graph: &Graph, tech: &Tech) -> Places {
    let mut places = Places::default();
    for (i, n) in graph.nodes.iter().enumerate() {
        places.graph.insert(node_name(&n.kind).to_string(), i);
    }
    for (i, s) in graph.segments.iter().enumerate() {
        places.graph.insert(s.name.clone(), graph.nodes.len() + i);
    }
    // The module's netlist's, none where its body is no netlist.
    if let Some(module::Body::Netlist(netlist)) = &request.circuit.module.body {
        for (i, n) in netlist.nets.iter().enumerate() {
            places.nets.insert(n.clone(), i);
        }
    }
    for cut in &tech.pdk().layout.cuts {
        for layer in cut.below.iter().chain([&cut.name, &cut.above]) {
            let next = places.layers.len();
            places.layers.entry(layer.clone()).or_insert(next);
        }
    }
    let Some(placed) = &request.placed.native_rows else {
        return places;
    };
    places.frames = frames_of(placed);
    let mut rows = HashMap::new();
    for (k, r) in placed.rows.iter().enumerate() {
        rows.insert(r.name.as_str(), k);
    }
    for (name, o) in placed.objects.iter() {
        let (dx, dy) = places.frames[name];
        let key = (
            rows.get(o.row.as_str())
                .copied()
                .unwrap_or(placed.rows.len()),
            role_place(o.role),
            in_frame(&o.rect, dx, dy),
            places.net(&o.net),
        );
        places.native.insert(name.clone(), key);
    }
    places
}

/// Where the frame of each of `placed`'s objects stands, x and y, in the
/// layout's: its row's frame's left edge and the row's offset as placed, or
/// the layout's origin where no row holds it.
fn frames_of(placed: &Rows) -> HashMap<String, (i64, i64)> {
    let mut frames = HashMap::new();
    for f in &placed.frames {
        frames.insert(f.name.as_str(), f.envelope.x0);
    }
    let mut rows = HashMap::new();
    for r in &placed.rows {
        let x = frames.get(r.frame.as_str()).copied().unwrap_or(0);
        rows.insert(r.name.as_str(), (x, r.offset));
    }
    placed
        .objects
        .iter()
        .map(|(n, o)| {
            let at = rows.get(o.row.as_str()).copied().unwrap_or((0, 0));
            (n.clone(), at)
        })
        .collect()
}

/// The holder of a shape drawn before the routing that no placed object
/// holds (`UNHELD`), which no order can name.
pub const UNHELD: &str = "existing geometry";

/// The native object that holds each shape drawn before the routing, of one
/// set of objects (`Holders::holder`): of the objects that stand for the
/// shape's layer and whose rectangles contain the shape's, the smallest by
/// area, the first by the native objects' key among those as small, then by
/// name; `UNHELD` where none does. An object stands for the layers it lists,
/// or for every layer where it lists none, unless it stands for no layer
/// (`no_layers`, as a row of cells' bound of no layer would), which holds no
/// shape. An object of other layers holds none of the shape's either: an
/// order that named as the shape's holder an object that faces nothing on
/// the shape's layer would keep nothing from the shape, though a row's bound
/// comes first among objects of one rectangle and a cell's m2 object can lie
/// on its m3 plate. An area is exact for every rectangle of 64-bit edges,
/// the product of two spans below 2^64 in u128, which holds it, so that two
/// areas compare exactly.
///
/// The objects are kept by the layer that each stands for, those of every
/// layer apart, each set with its rectangles' ends across x
/// ([`Intervals`]), which give a shape its candidates: the objects of its
/// layer that reach across its own ends, and perhaps others, which may be
/// all of them. Each candidate is then held to the shape's rectangle
/// exactly. A layout that places blocks has an object for each of their
/// shapes on the routing's metals, and a shape drawn before the routing
/// for each of their shapes, few of whose objects reach across it. The
/// objects are kept so when the first shape asks, so that a reader with no
/// shape to ask of reads none.
pub struct Holders<'a> {
    objects: &'a Ordered<String, Object>,
    places: &'a Places,
    kept: OnceCell<Kept<'a>>,
}

/// The objects as the holders keep them ([`Holders`]).
struct Kept<'a> {
    /// The objects that stand for a layer, in their order.
    objects: Vec<(&'a String, &'a Object)>,
    /// Those that stand for every layer, listing none.
    every: Standing,
    /// Those that list each layer.
    by_layer: HashMap<&'a str, Standing>,
}

/// Objects that stand for one layer, or for every layer ([`Kept`]): each
/// by its place among the kept objects, and their rectangles' ends across
/// x, by their place here.
struct Standing {
    at: Vec<usize>,
    across: Intervals,
}

impl Standing {
    fn of(objects: &[(&String, &Object)], at: Vec<usize>) -> Standing {
        let across = Intervals::of(at.iter().map(|&k| {
            let rect = &objects[k].1.rect;
            (rect.x0, rect.x1)
        }));
        Standing { at, across }
    }
}

impl<'a> Kept<'a> {
    fn of(objects: &'a Ordered<String, Object>) -> Kept<'a> {
        let objects: Vec<(&String, &Object)> =
            objects.iter().filter(|(_, o)| !o.no_layers).collect();
        let mut every = Vec::new();
        let mut listed: HashMap<&str, Vec<usize>> = HashMap::new();
        for (k, (_, o)) in objects.iter().enumerate() {
            if o.layers.is_empty() {
                every.push(k);
            }
            for layer in &o.layers {
                listed.entry(layer.as_str()).or_default().push(k);
            }
        }
        Kept {
            every: Standing::of(&objects, every),
            by_layer: listed
                .into_iter()
                .map(|(layer, at)| (layer, Standing::of(&objects, at)))
                .collect(),
            objects,
        }
    }
}

impl<'a> Holders<'a> {
    /// The holders among `objects`, each keyed by `places` (`of`).
    pub fn of(objects: &'a Ordered<String, Object>, places: &'a Places) -> Holders<'a> {
        Holders {
            objects,
            places,
            kept: OnceCell::new(),
        }
    }

    /// The object that holds `shape`, by name, or `UNHELD` (`holder`).
    pub fn holder(&self, shape: &Shape) -> &'a str {
        let kept = self.kept.get_or_init(|| Kept::of(self.objects));
        let rect = &shape.rect;
        // An object whose rectangle contains the shape's starts no later
        // than the shape's ends across and ends no sooner: it reaches into
        // the span a nm past them, whichever way the shape's ends run.
        let lo = i128::from(rect.x0.min(rect.x1)) - 1;
        let hi = i128::from(rect.x0.max(rect.x1)) + 1;
        let mut best: Option<(u128, Key, &'a String)> = None;
        let standing = [Some(&kept.every), kept.by_layer.get(shape.layer.as_str())];
        for standing in standing.into_iter().flatten() {
            standing.across.within(lo, hi, |k| {
                #[cfg(test)]
                tests::READ.with(|read| read.set(read.get() + 1));
                let (name, o) = kept.objects[standing.at[k]];
                let b = &o.rect;
                if !(b.x0 <= rect.x0 && b.y0 <= rect.y0 && b.x1 >= rect.x1 && b.y1 >= rect.y1) {
                    return;
                }
                let span =
                    |low: i64, high: i64| (i128::from(high) - i128::from(low)).unsigned_abs();
                let area = span(b.x0, b.x1) * span(b.y0, b.y1);
                // A larger one than the best so far is never the least,
                // whatever its key.
                if best.as_ref().is_some_and(|(least, _, _)| area > *least) {
                    return;
                }
                let found = (area, self.places.of(name), name);
                if best.as_ref().is_none_or(|least| found < *least) {
                    best = Some(found);
                }
            });
        }
        best.map_or(UNHELD, |(_, _, name)| name.as_str())
    }
}

#[cfg(test)]
#[path = "graph_order_tests.rs"]
mod tests;
