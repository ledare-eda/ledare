// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's rules of a group of transistors, by its fingers,
//! and of a group of resistors or capacitors, by their strips and plates
//! (passives.rs), which matching_measures.py's and matching_passives.py's
//! `measure` call through the extension `ledare.signoff.matching._matching`,
//! as their Python measured them: each rule's value, limit,
//! verdict and detail, and the quantities that its verdict depends on, as
//! the Python computed and wrote them, its ints exact and its floats to
//! the bit (python_numbers.rs). A cell crosses as plain data (`Measured`),
//! which matching_measures.py reads of it and hands across once; the same
//! wiring, which reads the cell's nets, is measured apart (wiring.rs),
//! through matching_wiring.py, which the result marks in its place
//! (`Outcome::Wiring`). Where the Python raised, the measure
//! stops at that rule with the error that it raised (`Raised`), so that
//! the caller raises it where the Python did, after the same wiring of a
//! rule before it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use circuit_rust_proto::ledare::match_group::Geometry;
use geometry::{Rect, Within};
use num_bigint::{BigInt, BigUint};
use num_traits::{Signed, ToPrimitive, Zero};
use signoff_items::{NamePart, natural};
use static_bvh::{LazyRectBvh, StaticBvh};

mod passives;

pub use passives::inapplicable_rules;
pub mod python_numbers;
pub mod wiring;

use python_numbers::{
    Num, big_float, builtin_sum, in_words, max_float, min_float, python_max, python_min, square,
    three_digits, um,
};

// The tolerances, from proposals/done/matching.md's measurements: each between
// what the arrangements that do what its rule is for measure and what those
// that don't measure.
/// Members whose nearest fingers are this far apart are joined: a default
/// that catches members drawn apart by mistake, not derived from a gradient.
pub const DISTANCE_NM: i64 = 20_000;
/// Interdigitated (ABAB), the centroids are at most about a third of the
/// extent apart; side by side, half of it or more.
pub const INTERDIGITATION: f64 = 0.4;
/// Two steps of both PDKs' 5 nm grid: the rows draw common centroids
/// exactly.
pub const CENTROID_NM: i64 = 10;
/// Of the group's mean squared distance from its centroid: a one-row ABBA's
/// members are 160 % apart, ABBA BAAB's and a quad's 0 %.
pub const DISPERSION: f64 = 0.05;
/// The arrays measured have rows at most 4.03 um apart and fingers at most
/// 1.18 um; a quad with another row between its halves, 9.07 um.
pub const GAP_NM: i64 = 5_000;
/// Of the members' mean: a ratioed mirror's 68 % moved its ratio by -5.8 %
/// in SKY130's models, 18 % by -0.65 %.
pub const DIFFUSION_LENGTHS: f64 = 0.02;
/// One edge 10 um away, plus 2 % of the largest sum.
pub const WELL_EDGES: f64 = 0.01;
pub const WELL_EDGES_OF_LARGEST: f64 = 0.02;
/// Of the gate area.
pub const METAL: f64 = 0.01;
/// Of where the members' contacts stand in their sources and drains, nm:
/// two steps of both PDKs' 5 nm grid, as the common centroid's, as the rows
/// draw every member's contacts alike. A contact at the corner of a region
/// at GF180MCU's MP.9 least width, 0.44 um, stands 40 nm from a centred
/// one's place, and on sky130A's least diffusion, 0.42 um, about 85 nm.
pub const CONTACTS_NM: i64 = 10;
/// fingers.py's `WELL_REACH_NM`: the n-wells' edges within it of a channel
/// are its `Finger.wells`.
pub const WELL_REACH_NM: i64 = 20_000;

/// The layers that are metal over a gate (matching_measures.py's `METALS`).
pub const METALS: [&str; 7] = ["li", "m1", "m2", "m3", "m4", "m5", "capm"];
/// The conductors below the metals (`UNDER_METALS`).
pub const UNDER_METALS: [&str; 3] = ["diff", "tap", "poly"];
/// A MIM capacitor's top plate (`MIM`).
pub const MIM: &str = "capm";

/// The rule of the geometric property `property`: its word in the crate
/// `match_properties`, by which the report and a target's exceptions file
/// name it.
const fn rule_name(property: Geometry) -> &'static str {
    match_properties::geometry(property).word
}

/// Each rule's name, its property's in the crate `match_properties`.
pub const UNIT_DEVICES: &str = rule_name(Geometry::UNIT_DEVICES);
pub const GATE_DIRECTION: &str = rule_name(Geometry::GATE_DIRECTION);
pub const DISTANCE: &str = rule_name(Geometry::PROXIMITY);
pub const SAME_WELL: &str = rule_name(Geometry::SAME_WELL);
pub const SAME_CONTACTS: &str = rule_name(Geometry::SAME_CONTACT_POSITIONS);
pub const CURRENT_DIRECTION: &str = rule_name(Geometry::CURRENT_DIRECTION);
pub const INTERDIGITATION_RULE: &str = rule_name(Geometry::INTERDIGITATION);
pub const DUMMIES: &str = rule_name(Geometry::END_DUMMIES);
pub const SAME_DIFFUSION_LENGTHS: &str = rule_name(Geometry::EQUAL_DIFFUSION_LENGTHS);
pub const SAME_METAL: &str = rule_name(Geometry::EQUAL_METAL_COVERAGE);
pub const NO_MIM: &str = rule_name(Geometry::NO_MIM_ABOVE);
pub const NON_MINIMUM: &str = rule_name(Geometry::NON_MINIMUM_SIZE);
pub const COMMON_CENTROID: &str = rule_name(Geometry::COMMON_CENTROID);
pub const DISPERSION_RULE: &str = rule_name(Geometry::EQUAL_SECOND_MOMENTS);
pub const COMPACTNESS: &str = rule_name(Geometry::COMPACT_PLACEMENT);
pub const SAME_WELL_EDGES: &str = rule_name(Geometry::EQUAL_WELL_EDGES);
pub const NO_UNRELATED: &str = rule_name(Geometry::NO_UNRELATED_CONDUCTORS);
/// The same wiring's rule, measured apart (wiring.rs).
pub const SAME_WIRING: &str = rule_name(Geometry::EQUAL_WIRING);

/// The way a gate runs, fingers.py's `Direction`: "x" or "y".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
        }
    }
}

/// A side of a channel, fingers.py's `Side`, or of a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

/// A straight piece of the n-wells' outline (fingers.py's `Edge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

/// A MOSFET's finger, as fingers.py's `Finger` has it, of the fields that
/// the rules read, with whether its device is a dummy, the schematic's or
/// one that the cell reports, as matching_measures.py's `Measured` reads
/// them.
#[derive(Clone, Debug, PartialEq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub channel: Rect,
    pub direction: Axis,
    pub source: Option<Side>,
    pub diffusion: Rect,
    pub well: Within,
    /// The connected n-well that holds the channel, which fingers.rs gives
    /// every channel in one; None where it lies in none.
    pub region: Option<i64>,
    pub wells: Vec<Edge>,
    pub dummy: bool,
}

impl Finger {
    /// The device with its path, `Finger.name`: "M1", "X1/M1".
    pub fn name(&self) -> String {
        if self.path.is_empty() {
            self.device.clone()
        } else {
            format!("{}/{}", self.path, self.device)
        }
    }

    /// The gate's length, the channel's extent across the gate.
    pub fn length(&self) -> i128 {
        let (width, height) = self.channel.spans();
        if self.direction == Axis::Y {
            width
        } else {
            height
        }
    }

    /// The finger's width, the channel's extent along the gate.
    pub fn width(&self) -> i128 {
        let (width, height) = self.channel.spans();
        if self.direction == Axis::Y {
            height
        } else {
            width
        }
    }

    /// The diffusion's length from the gate to the run's end on its left
    /// (below, for a gate along x).
    pub fn sa(&self) -> i128 {
        let (c, d) = (&self.channel, &self.diffusion);
        if self.direction == Axis::Y {
            i128::from(c.x0) - i128::from(d.x0)
        } else {
            i128::from(c.y0) - i128::from(d.y0)
        }
    }

    /// ... and on its right (above).
    pub fn sb(&self) -> i128 {
        let (c, d) = (&self.channel, &self.diffusion);
        if self.direction == Axis::Y {
            i128::from(d.x1) - i128::from(c.x1)
        } else {
            i128::from(d.y1) - i128::from(c.y1)
        }
    }
}

/// A passive's kind, passive_units.py's `Kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Resistor,
    Capacitor,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Resistor => "resistor",
            Kind::Capacitor => "capacitor",
        }
    }

    fn words(self) -> &'static Words {
        match self {
            Kind::Resistor => &STRIPS,
            Kind::Capacitor => &PLATES,
        }
    }
}

/// The kind of a group's members: transistors, measured by their fingers,
/// or resistors or capacitors, by their units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Devices {
    Mosfets,
    Passives(Kind),
}

/// How a rule's detail names a group's units, their area and what runs one
/// way in each: a finger's gate, a strip's current, as the Python's rules
/// named them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    pub unit: &'static str,
    pub over: &'static str,
    pub area: &'static str,
    pub runs: &'static str,
    pub runs_plural: &'static str,
}

pub const FINGERS: Words = Words {
    unit: "finger",
    over: "the gates",
    area: "gate area",
    runs: "gate",
    runs_plural: "gates",
};

pub const STRIPS: Words = Words {
    unit: "strip",
    over: "the strips",
    area: "area",
    runs: "strip's current",
    runs_plural: "currents",
};

pub const PLATES: Words = Words {
    unit: "plate",
    over: "the plates",
    area: "area",
    runs: "plate",
    runs_plural: "plates",
};

impl Devices {
    fn words(self) -> &'static Words {
        match self {
            Devices::Mosfets => &FINGERS,
            Devices::Passives(kind) => kind.words(),
        }
    }
}

/// A resistor's strip or a capacitor's top plate, passive_units.py's
/// `Unit`, of the fields that the rules read: its strip's direction,
/// terminal a's side and each head's cuts; how it lies against the n-wells
/// and in which; the layers that lie over a top plate, None over a strip,
/// which every one lies over; and whether its two ends are one net.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub path: String,
    pub device: String,
    pub kind: Kind,
    pub body: Rect,
    pub direction: Option<Axis>,
    pub a_side: Option<Side>,
    pub contacts: Vec<i64>,
    pub well: Within,
    pub region: Option<i64>,
    pub over: Option<Vec<String>>,
    pub dummy: bool,
}

impl Unit {
    pub fn name(&self) -> String {
        if self.path.is_empty() {
            self.device.clone()
        } else {
            format!("{}/{}", self.path, self.device)
        }
    }

    /// A strip's length, along its current; a plate's extent along y.
    pub fn length(&self) -> i128 {
        let (width, height) = self.body.spans();
        if self.direction == Some(Axis::X) {
            width
        } else {
            height
        }
    }

    /// A strip's width, across its current; a plate's extent along x.
    pub fn width(&self) -> i128 {
        let (width, height) = self.body.spans();
        if self.direction == Some(Axis::X) {
            height
        } else {
            width
        }
    }
}

/// A conductor's rectangle with its net as the cell names it, "" for none,
/// and the drawing that it is of (`Shape.scope`, matching_measures.py's
/// `drawing`), each by its index in the cell's names (`Measured.names`),
/// which a cell's many shapes share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    pub net: u32,
    pub scope: u32,
}

/// How the rules find a cell's shapes, fingers and units near a rectangle:
/// by a tree of each list's boxes once its queries pay for it, or by
/// scanning the list. Each finds the same, in the list's order, so that the
/// rules measure the same to the bit either way; `Linear` and `Indexed` are
/// for holding the two alike, and for timing them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scan {
    /// A list's tree once its queries pay for it (`LazyRectBvh`), a scan of
    /// the list before.
    #[default]
    Amortized,
    /// A scan of the whole list at every query, as the rules read the cell
    /// before they had trees.
    Linear,
    /// A tree of every list, however short, from its first query.
    Indexed,
}

/// A cell as the rules see it, matching_measures.py's `Measured`: its
/// fingers, its passives' units, its metal and the conductors under it by
/// layer, each layer in the order of its first shape, and its sources' and
/// drains' diffusion and the contacts on it. The rules find what lies near
/// a rectangle of each list by a tree of its boxes, built at the query that
/// pays for it (`Scan`).
#[derive(Clone, Debug, Default)]
pub struct Measured {
    pub fingers: Vec<Finger>,
    pub units: Vec<Unit>,
    pub metal: Vec<(String, Vec<Shape>)>,
    pub under: Vec<(String, Vec<Shape>)>,
    pub diffusion: Vec<(Rect, u32)>,
    pub contacts: Vec<Rect>,
    /// The nets and drawings that the shapes name, by their indices.
    pub names: Vec<String>,
    /// Each device's fingers' indices, by its path and its name.
    by_device: HashMap<String, HashMap<String, Vec<usize>>>,
    /// Each name's index in `names`.
    ids: HashMap<String, u32>,
    /// Each device's units' indices, by its path and its name.
    units_of: HashMap<String, HashMap<String, Vec<usize>>>,
    /// Connected same-net diffusion component index per `diffusion` entry.
    diffusion_component: Vec<usize>,
    /// Indices into `diffusion` belonging to each connected same-net component.
    diffusion_members: Vec<Vec<usize>>,
    /// The units' indices of each kind, a resistor's and a capacitor's
    /// (`kind_at`), in their order.
    of_kind: [Vec<usize>; 2],
    scan: Scan,
    /// The trees of each layer's shapes of `metal`, and of `under`; of the
    /// diffusion and the contacts; of the fingers' channels; and of each
    /// kind's units' bodies.
    metal_trees: Vec<LazyRectBvh>,
    under_trees: Vec<LazyRectBvh>,
    diffusion_tree: LazyRectBvh,
    contacts_tree: LazyRectBvh,
    channels_tree: LazyRectBvh,
    bodies_trees: [LazyRectBvh; 2],
}

/// The index of a passive's kind among `Measured`'s lists by kind.
fn kind_at(kind: Kind) -> usize {
    match kind {
        Kind::Resistor => 0,
        Kind::Capacitor => 1,
    }
}

/// `r` with its edges in order, x0 <= x1 and y0 <= y1: the box that a tree
/// holds of a rectangle. A cell's rectangles are in order already
/// (`Rect::checked`); the box of one that isn't covers both of its edges
/// on each axis, which every test of the rules on it reads.
fn ordered(r: &Rect) -> Rect {
    Rect {
        x0: r.x0.min(r.x1),
        y0: r.y0.min(r.y1),
        x1: r.x0.max(r.x1),
        y1: r.y0.max(r.y1),
    }
}

/// Whether the boxes `a` and `b`, each in order, meet: share area, a
/// stretch of edge or a corner. Two rectangles that overlap, or that abut
/// along an edge (`on_side`), have boxes that meet.
fn meet(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1
}

/// A layer's conductors, of `Measured.metal` or of `Measured.under`, with
/// the tree of their boxes.
#[derive(Clone, Copy)]
struct Layer<'a> {
    name: &'a str,
    shapes: &'a [Shape],
    tree: &'a LazyRectBvh,
}

/// The indices of `items` by their path and their device.
fn by_path<T>(
    items: &[T],
    key: impl Fn(&T) -> (&str, &str),
) -> HashMap<String, HashMap<String, Vec<usize>>> {
    let mut found: HashMap<String, HashMap<String, Vec<usize>>> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        let (path, device) = key(item);
        found
            .entry(path.to_string())
            .or_default()
            .entry(device.to_string())
            .or_default()
            .push(i);
    }
    found
}

fn of_path<'m>(
    map: &'m HashMap<String, HashMap<String, Vec<usize>>>,
    path: &str,
    device: &str,
) -> &'m [usize] {
    map.get(path)
        .and_then(|devices| devices.get(device))
        .map_or(&[], Vec::as_slice)
}

/// Group non-empty-net diffusion rectangles by net ID and connected component
/// (`geometry::regions`: touching or overlapping), returning each rectangle's
/// component index and each component's rectangle indices.
fn diffusion_components(
    diffusion: &[(Rect, u32)],
    names: &[String],
) -> (Vec<usize>, Vec<Vec<usize>>) {
    let mut by_net: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, &(_, net)) in diffusion.iter().enumerate() {
        if names.get(net as usize).map(String::as_str) != Some("") {
            by_net.entry(net).or_default().push(i);
        }
    }
    let mut component = vec![usize::MAX; diffusion.len()];
    let mut members: Vec<Vec<usize>> = Vec::new();
    for indices in by_net.into_values() {
        let rects: Vec<Rect> = indices.iter().map(|&i| diffusion[i].0).collect();
        for group in geometry::regions(&rects) {
            let comp = members.len();
            let mut comp_indices: Vec<usize> = group.into_iter().map(|k| indices[k]).collect();
            comp_indices.sort_unstable();
            for &i in &comp_indices {
                component[i] = comp;
            }
            members.push(comp_indices);
        }
    }
    (component, members)
}

impl Measured {
    pub fn new(
        fingers: Vec<Finger>,
        units: Vec<Unit>,
        metal: Vec<(String, Vec<Shape>)>,
        under: Vec<(String, Vec<Shape>)>,
        diffusion: Vec<(Rect, u32)>,
        contacts: Vec<Rect>,
        names: Vec<String>,
    ) -> Measured {
        let by_device = by_path(&fingers, |f| (&f.path, &f.device));
        let units_of = by_path(&units, |u| (&u.path, &u.device));
        let (diffusion_component, diffusion_members) = diffusion_components(&diffusion, &names);
        let mut of_kind: [Vec<usize>; 2] = Default::default();
        for (i, u) in units.iter().enumerate() {
            of_kind[kind_at(u.kind)].push(i);
        }
        Measured {
            metal_trees: metal.iter().map(|_| LazyRectBvh::default()).collect(),
            under_trees: under.iter().map(|_| LazyRectBvh::default()).collect(),
            fingers,
            units,
            metal,
            under,
            diffusion,
            contacts,
            ids: (names.iter().enumerate())
                .map(|(i, name)| (name.clone(), i as u32))
                .collect(),
            names,
            by_device,
            units_of,
            diffusion_component,
            diffusion_members,
            of_kind,
            scan: Scan::default(),
            diffusion_tree: LazyRectBvh::default(),
            contacts_tree: LazyRectBvh::default(),
            channels_tree: LazyRectBvh::default(),
            bodies_trees: Default::default(),
        }
    }

    /// The cell, its rules finding what lies near a rectangle by `scan`.
    pub fn with_scan(mut self, scan: Scan) -> Measured {
        self.scan = scan;
        self
    }

    /// The tree of `len` rectangles that `items` lists, each by its box
    /// (`ordered`), where this query reads one (`Scan`): None where it
    /// scans them.
    fn tree<'t>(
        &self,
        lazy: &'t LazyRectBvh,
        len: usize,
        items: impl FnOnce() -> Vec<(Rect, usize)>,
    ) -> Option<&'t StaticBvh<Rect, usize>> {
        match self.scan {
            Scan::Linear => None,
            Scan::Indexed => Some(lazy.get_or_build(items)),
            Scan::Amortized => lazy.amortized(len, items),
        }
    }

    /// The indices of a list's `len` rectangles, `rect_of` each, that may
    /// meet `q`, in the list's order, each once: those whose boxes meet its
    /// (`meet`), by the list's tree, or every one where the query scans the
    /// list. The caller tests each for what it asks of it, every relation
    /// of which holds only of rectangles whose boxes meet `q`'s.
    fn near(
        &self,
        lazy: &LazyRectBvh,
        len: usize,
        rect_of: impl Fn(usize) -> Rect,
        q: &Rect,
    ) -> Vec<usize> {
        let items = || (0..len).map(|i| (ordered(&rect_of(i)), i)).collect();
        let Some(tree) = self.tree(lazy, len, items) else {
            return (0..len).collect();
        };
        let q = ordered(q);
        let mut found = Vec::new();
        let mut unlimited = usize::MAX;
        tree.collect_dfs_budgeted(|b| meet(b, &q), &mut found, &mut unlimited);
        found.sort_unstable();
        found
    }

    /// The metal's layers, in their order, each with its tree.
    fn metal_layers(&self) -> Layers<'_> {
        (self.metal.iter().zip(&self.metal_trees))
            .map(|((name, shapes), tree)| Layer { name, shapes, tree })
            .collect()
    }

    /// The conductors under the metal by layer, in their order, each with
    /// its tree.
    fn under_layers(&self) -> Layers<'_> {
        (self.under.iter().zip(&self.under_trees))
            .map(|((name, shapes), tree)| Layer { name, shapes, tree })
            .collect()
    }

    /// The shapes of `layer` that overlap `r`, in their order.
    fn overlapping<'a>(&self, layer: &Layer<'a>, r: &Rect) -> Vec<&'a Shape> {
        let shapes = layer.shapes;
        (self
            .near(layer.tree, shapes.len(), |i| shapes[i].rect, r)
            .into_iter())
        .map(|i| &shapes[i])
        .filter(|s| s.rect.overlaps(r))
        .collect()
    }

    /// The indices of the diffusion that may meet `q`, in their order.
    fn diffusion_near(&self, q: &Rect) -> Vec<usize> {
        let diffusion = &self.diffusion;
        self.near(&self.diffusion_tree, diffusion.len(), |i| diffusion[i].0, q)
    }

    /// The contacts that overlap any of the diffusion `runs`, in their
    /// order, each once, however many runs it overlaps.
    fn contacts_on(&self, runs: &[usize]) -> Vec<&Rect> {
        let contacts = &self.contacts;
        let mut found: Vec<usize> = Vec::new();
        for &i in runs {
            let run = &self.diffusion[i].0;
            found.extend(
                (self
                    .near(&self.contacts_tree, contacts.len(), |c| contacts[c], run)
                    .into_iter())
                .filter(|&c| contacts[c].overlaps(run)),
            );
        }
        found.sort_unstable();
        found.dedup();
        found.into_iter().map(|c| &contacts[c]).collect()
    }

    /// The indices of the fingers whose channels overlap `area`, in their
    /// order.
    fn channels_overlapping(&self, area: &Rect) -> Vec<usize> {
        let fingers = &self.fingers;
        (self.near(
            &self.channels_tree,
            fingers.len(),
            |i| fingers[i].channel,
            area,
        ))
        .into_iter()
        .filter(|&i| fingers[i].channel.overlaps(area))
        .collect()
    }

    /// The units of `kind`'s indices, in their order, and the tree of their
    /// bodies' boxes where this query reads one.
    fn units_of_kind(&self, kind: Kind) -> (&[usize], Option<&StaticBvh<Rect, usize>>) {
        let same = &self.of_kind[kind_at(kind)];
        let items = || {
            (same.iter())
                .map(|&i| (ordered(&self.units[i].body), i))
                .collect()
        };
        let tree = self.tree(&self.bodies_trees[kind_at(kind)], same.len(), items);
        (same, tree)
    }

    fn connected_diffusion(&self, seed: &[usize]) -> Vec<usize> {
        let mut seen_comp: HashSet<usize> = HashSet::new();
        let mut out: Vec<usize> = Vec::new();
        for &i in seed {
            let comp = self.diffusion_component[i];
            if comp == usize::MAX {
                out.push(i);
            } else if seen_comp.insert(comp) {
                out.extend_from_slice(&self.diffusion_members[comp]);
            }
        }
        out
    }

    fn name(&self, id: u32) -> &str {
        &self.names[id as usize]
    }
}

/// A member of a group: its device's name, the nets of its terminals as
/// the cell names them, and its device class, with a transistor's
/// polarity, which the non-minimum size reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub name: String,
    pub own: HashSet<String>,
    pub class: String,
    pub polarity: i64,
}

/// What the non-minimum size holds a group's units to, matching_measures.py's
/// `Sizes`: the multiple; each transistor class's and polarity's least
/// width and length; and each resistor or capacitor class's, by its kind.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sizes {
    pub multiple: f64,
    pub least: HashMap<(String, i64), (i64, i64)>,
    pub passive: HashMap<(Kind, String), (i64, i64)>,
}

/// A rule's result, `MatchingRule`'s fields that matching_measures.py's
/// `make_rule` set, and its crossings, each a drawing and its percentage.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub rule: &'static str,
    pub value: f64,
    pub limit: f64,
    pub unit: &'static str,
    pub passed: bool,
    pub detail: String,
    pub crossings: Vec<(String, f64)>,
    /// Why the rule doesn't apply to the group's kind, "" where it does
    /// (`MatchingRule.inapplicable`).
    pub inapplicable: &'static str,
}

/// A quantity that a rule's verdict depends on, an int where the Python's
/// was one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Float(f64),
    Int(i64),
}

pub type Parts = Vec<(String, Part)>;

/// A rule of a group, measured, with its own quantities where it has some;
/// or the same wiring, measured apart (wiring.rs).
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Measured(Rule, Option<Parts>),
    Wiring,
}

/// The error that the Python raised, by its class and its words.
#[derive(Clone, Debug, PartialEq)]
pub enum Raised {
    Value(&'static str),
    ZeroDivision(&'static str),
    Overflow(&'static str),
    Index(&'static str),
    /// A KeyError of a rule that no rule is.
    Rule(String),
    /// A KeyError of a transistor class and polarity that the sizes lack.
    Sizes(String, i64),
    /// A KeyError of a resistor's or capacitor's kind and class that the
    /// sizes lack.
    PassiveSizes(&'static str, String),
    /// An AssertionError: the non-minimum size of a group without fingers.
    Assertion,
}

const EMPTY_MAX: Raised = Raised::Value("max() iterable argument is empty");
const EMPTY_MIN: Raised = Raised::Value("min() iterable argument is empty");
const NO_RECTANGLES: Raised = Raised::Value("no rectangles to bound");
const INT_DIVISION: Raised = Raised::ZeroDivision("division by zero");
const FLOAT_DIVISION: Raised = Raised::ZeroDivision("float division by zero");

/// The rules measured, in the order asked, up to the one that raised,
/// where one did, with its error: `before` where it was raised before any
/// rule, as the metal over the array, which the same metal and the no MIM
/// above read, is found first.
#[derive(Clone, Debug, PartialEq)]
pub struct Measures {
    pub outcomes: Vec<Outcome>,
    pub failed: Option<Failure>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub before: bool,
    pub error: Raised,
}

/// A dict's keys in the order first inserted, as Python's keeps them,
/// each found by a hash.
#[derive(Clone, Debug)]
struct Ordered<K, V> {
    keys: Vec<K>,
    values: Vec<V>,
    at: HashMap<K, usize>,
}

impl<K: Clone + Eq + Hash, V> Ordered<K, V> {
    fn new() -> Self {
        Ordered {
            keys: Vec::new(),
            values: Vec::new(),
            at: HashMap::new(),
        }
    }

    fn entry(&mut self, key: K, default: impl FnOnce() -> V) -> &mut V {
        let i = match self.at.get(&key) {
            Some(&i) => i,
            None => {
                self.at.insert(key.clone(), self.keys.len());
                self.keys.push(key);
                self.values.push(default());
                self.values.len() - 1
            }
        };
        &mut self.values[i]
    }

    fn insert(&mut self, key: K, value: V) {
        match self.at.get(&key) {
            Some(&i) => self.values[i] = value,
            None => {
                self.at.insert(key.clone(), self.keys.len());
                self.keys.push(key);
                self.values.push(value);
            }
        }
    }

    fn get(&self, key: &K) -> Option<&V> {
        self.at.get(key).map(|&i| &self.values[i])
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.keys.iter().zip(&self.values)
    }

    fn values(&self) -> impl Iterator<Item = &V> {
        self.values.iter()
    }
}

/// A member as the rules read it: a
/// transistor's fingers or a passive's units, their indices among the
/// cell's, their channels or bodies and their area.
struct Held<'a> {
    name: &'a str,
    own: &'a HashSet<String>,
    class: &'a str,
    polarity: i64,
    indices: &'a [usize],
    fingers: Vec<&'a Finger>,
    unit_indices: &'a [usize],
    units: Vec<&'a Unit>,
    rects: Vec<Rect>,
    area: BigUint,
}

impl<'a> Held<'a> {
    fn new(measured: &'a Measured, path: &str, member: &'a Member, devices: Devices) -> Held<'a> {
        let (indices, unit_indices) = match devices {
            Devices::Mosfets => (of_path(&measured.by_device, path, &member.name), &[][..]),
            Devices::Passives(_) => (&[][..], of_path(&measured.units_of, path, &member.name)),
        };
        let fingers: Vec<&Finger> = indices.iter().map(|&i| &measured.fingers[i]).collect();
        let units: Vec<&Unit> = unit_indices.iter().map(|&i| &measured.units[i]).collect();
        let rects: Vec<Rect> = (fingers.iter().map(|f| f.channel))
            .chain(units.iter().map(|u| u.body))
            .collect();
        let area = area(&rects);
        Held {
            name: &member.name,
            own: &member.own,
            class: &member.class,
            polarity: member.polarity,
            indices,
            fingers,
            unit_indices,
            units,
            rects,
            area,
        }
    }

    /// The way each of its units runs: a finger's gate, a strip's current,
    /// none of a plate.
    fn directions(&self) -> Vec<Option<Axis>> {
        (self.fingers.iter().map(|f| Some(f.direction)))
            .chain(self.units.iter().map(|u| u.direction))
            .collect()
    }

    /// How each of its units lies against the n-wells.
    fn lying(&self) -> Vec<Lying> {
        (self.fingers.iter().map(|f| lying(f.well, f.region)))
            .chain(self.units.iter().map(|u| lying(u.well, u.region)))
            .collect()
    }

    /// Whether a conductor on `layer` lies above its units (`_above`):
    /// every one but diffusion and taps above a channel or a strip, and
    /// those above a top plate above a plate.
    fn above(&self, layer: &str) -> bool {
        match self.units.iter().find_map(|u| u.over.as_ref()) {
            Some(over) => over.iter().any(|l| l == layer),
            None => layer != "diff" && layer != "tap",
        }
    }
}

/// The sum of `rects`' areas, Python's exact int.
fn area<'r>(rects: impl IntoIterator<Item = &'r Rect>) -> BigUint {
    rects
        .into_iter()
        .map(|r| BigUint::from(r.wide_area()))
        .sum()
}

/// A rectangle's centre, as the Python's rules computed it: each sum of two
/// edges halved as Python divides an int, which is the sum's nearest float
/// halved.
fn centre(r: &Rect) -> (f64, f64) {
    (
        (i128::from(r.x0) + i128::from(r.x1)) as f64 / 2.0,
        (i128::from(r.y0) + i128::from(r.y1)) as f64 / 2.0,
    )
}

/// The centroid of `rects`, whose areas add up to `total`, weighted by
/// their areas (`centroid`): None of none raised as Python's 0 / 0.
fn centroid(rects: &[Rect], total: &BigUint) -> Result<(f64, f64), Raised> {
    let weighted =
        |at: fn(&Rect) -> f64| builtin_sum(rects.iter().map(|r| at(r) * r.wide_area() as f64));
    let (Some(x), Some(y)) = (weighted(|r| centre(r).0), weighted(|r| centre(r).1)) else {
        return Err(INT_DIVISION);
    };
    let total = big_float(total);
    Ok((x / total, y / total))
}

/// `Rect.distance`: of a square within 128 bits the crate's, else the
/// square as Python's int, its nearest float's root.
fn distance(a: &Rect, b: &Rect) -> f64 {
    a.distance(b).unwrap_or_else(|| {
        let (dx, dy) = a.gaps(b);
        let (dx, dy) = (BigUint::from(dx), BigUint::from(dy));
        big_float(&(&dx * &dx + &dy * &dy)).sqrt()
    })
}

fn bounding<'r>(rects: impl IntoIterator<Item = &'r Rect>) -> Result<Rect, Raised> {
    Rect::bounding(rects.into_iter().copied()).ok_or(NO_RECTANGLES)
}

fn rule(
    name: &'static str,
    value: f64,
    limit: f64,
    unit: &'static str,
    passed: bool,
    detail: String,
) -> Rule {
    Rule {
        rule: name,
        value,
        limit,
        unit,
        passed,
        detail,
        crossings: Vec::new(),
        inapplicable: "",
    }
}

/// `of_units`: counts of members' units, (count, member, units) each,
/// the units named `noun`.
fn of_units(counts: &[(usize, &str, usize)], noun: &str) -> String {
    let mut parts: Vec<String> = counts
        .iter()
        .map(|(n, name, total)| format!("{n} of {name}'s {total}"))
        .collect();
    if let (Some(first), Some(&(_, _, total))) = (parts.first_mut(), counts.first()) {
        first.push_str(&if total == 1 {
            format!(" {noun}")
        } else {
            format!(" {noun}s")
        });
    }
    in_words(&parts)
}

fn thousandth(n: i128) -> f64 {
    python_format::true_divide_wide(n, 1000)
}

fn unit_devices(members: &[Held]) -> Result<Rule, Raised> {
    let mut sizes: Ordered<(i128, i128), Ordered<&str, usize>> = Ordered::new();
    for m in members {
        for f in &m.fingers {
            *sizes
                .entry((f.width(), f.length()), Ordered::new)
                .entry(m.name, || 0) += 1;
        }
    }
    let size = |key: &(i128, i128)| {
        format!(
            "{} x {} um",
            three_digits(thousandth(key.0)),
            three_digits(thousandth(key.1))
        )
    };
    if sizes.len() == 1 {
        let detail = format!("every finger {}", size(&sizes.keys[0]));
        return Ok(rule(UNIT_DEVICES, 0.0, 0.0, "um", true, detail));
    }
    let keys = &sizes.keys;
    let value = keys
        .iter()
        .enumerate()
        .flat_map(|(i, a)| {
            keys[i + 1..]
                .iter()
                .map(move |b| (a.0 - b.0).abs().max((a.1 - b.1).abs()))
        })
        .max()
        .ok_or(EMPTY_MAX)?;
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| keys[b].cmp(&keys[a]));
    let described: Vec<String> = order
        .iter()
        .map(|&i| {
            let counts: Vec<String> = sizes.values[i]
                .iter()
                .map(|(name, n)| format!("{n} of {name}"))
                .collect();
            format!("{} ({})", size(&keys[i]), in_words(&counts))
        })
        .collect();
    let detail = format!(
        "fingers of {} sizes, W x L: {}",
        sizes.len(),
        described.join("; ")
    );
    Ok(rule(
        UNIT_DEVICES,
        thousandth(value),
        0.0,
        "um",
        false,
        detail,
    ))
}

/// A way a unit runs as a detail names it, "" for a plate's, which runs
/// none, in their order as strs.
fn way(direction: Option<Axis>) -> &'static str {
    direction.map_or("", Axis::name)
}

fn gate_direction(members: &[Held], words: &Words) -> Result<Rule, Raised> {
    let mut counts: Ordered<Option<Axis>, Ordered<&str, usize>> = Ordered::new();
    for m in members {
        for direction in m.directions() {
            *counts.entry(direction, Ordered::new).entry(m.name, || 0) += 1;
        }
    }
    if counts.len() == 1 {
        let detail = format!("every {} along {}", words.runs, way(counts.keys[0]));
        return Ok(rule(GATE_DIRECTION, 0.0, 0.0, "", true, detail));
    }
    let fewer = counts
        .values()
        .map(|c| c.values().sum::<usize>())
        .min()
        .ok_or(EMPTY_MIN)?;
    let mut order: Vec<usize> = (0..counts.len()).collect();
    order.sort_by(|&a, &b| counts.keys[b].cmp(&counts.keys[a]));
    let described: Vec<String> = order
        .iter()
        .map(|&i| {
            let named: Vec<String> = counts.values[i]
                .iter()
                .map(|(name, n)| format!("{n} of {name}"))
                .collect();
            format!("along {}: {}", way(counts.keys[i]), in_words(&named))
        })
        .collect();
    let detail = format!("{} {}", words.runs_plural, described.join("; "));
    Ok(rule(GATE_DIRECTION, fewer as f64, 0.0, "", false, detail))
}

/// Where a unit lies against the n-wells, `(Finger.well, Finger.region)`
/// or a strip's or a plate's.
type Lying = (u8, Option<i64>);

const IN: u8 = 0;
const OUT: u8 = 1;
const ACROSS: u8 = 2;

fn lying(well: Within, region: Option<i64>) -> Lying {
    let within = match well {
        Within::In => IN,
        Within::Out => OUT,
        Within::Across => ACROSS,
    };
    (within, region)
}

fn same_well(members: &[Held], words: &Words) -> Rule {
    let mut counts: Ordered<Lying, Ordered<&str, usize>> = Ordered::new();
    for m in members {
        for where_ in m.lying() {
            *counts.entry(where_, Ordered::new).entry(m.name, || 0) += 1;
        }
    }
    let size = |key: &Lying| counts.get(key).map_or(0, |c| c.values().sum::<usize>());
    let counted = |key: &Lying| {
        let named: Vec<String> = counts
            .get(key)
            .into_iter()
            .flat_map(Ordered::iter)
            .map(|(name, n)| format!("{n} of {name}"))
            .collect();
        in_words(&named)
    };
    if counts.len() == 1 && counts.get(&(ACROSS, None)).is_none() {
        let held = if counts.keys[0].0 == IN {
            "in one n-well"
        } else {
            "in no n-well"
        };
        return rule(
            SAME_WELL,
            0.0,
            0.0,
            "",
            true,
            format!("every {} {held}", words.unit),
        );
    }
    let total: usize = counts.keys.iter().map(size).sum();
    let most = counts
        .keys
        .iter()
        .filter(|key| key.0 != ACROSS)
        .map(size)
        .max()
        .unwrap_or(0);
    // By size, then by region: fingers.rs gives every channel in a well
    // its region, which the Python compared.
    let mut held: Vec<&Lying> = counts.keys.iter().filter(|key| key.0 == IN).collect();
    held.sort_by(|a, b| size(b).cmp(&size(a)).then(a.1.cmp(&b.1)));
    let mut described = Vec::new();
    if held.len() == 1 {
        described.push(format!("in an n-well: {}", counted(held[0])));
    } else if !held.is_empty() {
        let parts: Vec<String> = held
            .iter()
            .enumerate()
            .map(|(k, key)| {
                let which = if k == 0 { "one" } else { "another" };
                format!("{} in {which} ({})", size(key), counted(key))
            })
            .collect();
        described.push(format!("in {} n-wells: {}", held.len(), parts.join(", ")));
    }
    for (key, label) in [
        ((OUT, None), "in no n-well"),
        ((ACROSS, None), "across an n-well's edge"),
    ] {
        if counts.get(&key).is_some() {
            described.push(format!("{label}: {}", counted(&key)));
        }
    }
    let detail = format!("{}s {}", words.unit, described.join("; "));
    rule(SAME_WELL, (total - most) as f64, 0.0, "", false, detail)
}

/// A side of a channel by the terminal that its diffusion is, in the
/// order of its name: a drain, a source, or either where they are one net.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Role {
    Drain,
    Source,
    Either,
}

impl Role {
    fn plural(self) -> &'static str {
        match self {
            Role::Drain => "drains",
            Role::Source => "sources",
            Role::Either => "sources or drains",
        }
    }
}

/// How a detail names each quantity of `contact_places`, in its order:
/// the number of contacts, then their places.
const CONTACT_WORDS: [&str; 5] = [
    "number of contacts",
    "offset of the contacts from the middle of the gate's width",
    "widest stretch along the gate without a contact",
    "distance from the gate to the nearest contact",
    "distance from the gate to the farthest contact",
];

/// `_on_side`: whether `r` touches `channel` on its first side, left of a
/// gate along y or below one along x, or on its other.
fn on_side(channel: &Rect, r: &Rect, direction: Axis, first: bool) -> bool {
    if direction == Axis::Y {
        if !(r.y0 < channel.y1 && channel.y0 < r.y1) {
            return false;
        }
        return if first {
            r.x1 == channel.x0
        } else {
            r.x0 == channel.x1
        };
    }
    if !(r.x0 < channel.x1 && channel.x0 < r.x1) {
        return false;
    }
    if first {
        r.y1 == channel.y0
    } else {
        r.y0 == channel.y1
    }
}

/// `contact_places`: where the contacts stand in `f`'s source and drain,
/// each side of its channel that diffusion with a net touches, by its role:
/// their number, offset, widest stretch without one, and the nearest's and
/// the farthest's distance from the gate (`CONTACT_WORDS`).
fn contact_places(f: &Finger, measured: &Measured) -> Vec<(Role, [Num; 5])> {
    let along_y = f.direction == Axis::Y;
    let ch = &f.channel;
    let (low, high) = if along_y {
        (i128::from(ch.y0), i128::from(ch.y1))
    } else {
        (i128::from(ch.x0), i128::from(ch.x1))
    };
    let mut places = Vec::new();
    let near = measured.diffusion_near(ch);
    for first in [true, false] {
        let adjacent: Vec<usize> = (near.iter().copied())
            .filter(|&i| on_side(ch, &measured.diffusion[i].0, f.direction, first))
            .collect();
        if adjacent.is_empty() {
            continue;
        }
        let side = match (along_y, first) {
            (true, true) => Side::Left,
            (true, false) => Side::Right,
            (false, true) => Side::Bottom,
            (false, false) => Side::Top,
        };
        let role = match f.source {
            None => Role::Either,
            Some(source) if source == side => Role::Source,
            Some(_) => Role::Drain,
        };
        let mut on: Vec<&Rect> = measured.contacts_on(&adjacent);
        // Only when channel-adjacent diffusion overlaps zero contacts, expand
        // to connected same-net diffusion components (e.g., narrow side of a
        // Case A step whose cut lies on `wide`).
        if on.is_empty() {
            on = measured.contacts_on(&measured.connected_diffusion(&adjacent));
        }
        if on.is_empty() {
            let far = (adjacent.iter())
                .map(|&i| {
                    let r = &measured.diffusion[i].0;
                    if along_y { r.spans().0 } else { r.spans().1 }
                })
                .max()
                .unwrap_or(0);
            places.push((
                role,
                [
                    Num::Int(0),
                    Num::Int(0),
                    Num::Int(high - low),
                    Num::Int(far),
                    Num::Int(far),
                ],
            ));
            continue;
        }
        let mut spans: Vec<(i128, i128)> = (on.iter())
            .map(|c| {
                if along_y {
                    (i128::from(c.y0), i128::from(c.y1))
                } else {
                    (i128::from(c.x0), i128::from(c.x1))
                }
            })
            .collect();
        spans.sort_unstable();
        let top = spans.iter().map(|s| s.1).max().unwrap_or(0);
        // Twice the contacts' middle, apart from twice the gate's, taken
        // exactly before it becomes a float, so that the offset is the same
        // wherever the finger is moved and however it is turned; the same
        // to the bit as the floats' difference within 2^51 nm.
        let apart = (spans[0].0 + top) - (low + high);
        let (mut widest, mut reached) = (0, low);
        for &(a, b) in &spans {
            widest = widest.max(a.min(high) - reached);
            reached = reached.max(b.min(high));
        }
        widest = widest.max(high - reached);
        let gaps: Vec<i128> = (on.iter())
            .map(|c| match (along_y, first) {
                (true, true) => i128::from(ch.x0) - i128::from(c.x1),
                (true, false) => i128::from(c.x0) - i128::from(ch.x1),
                (false, true) => i128::from(ch.y0) - i128::from(c.y1),
                (false, false) => i128::from(c.y0) - i128::from(ch.y1),
            })
            .collect();
        let offset = apart.unsigned_abs() as f64 / 2.0;
        places.push((
            role,
            [
                Num::Int(on.len() as i128),
                Num::Float(offset),
                Num::Int(widest),
                Num::Int(*gaps.iter().min().unwrap_or(&0)),
                Num::Int(*gaps.iter().max().unwrap_or(&0)),
            ],
        ));
    }
    places
}

/// `_distributions_apart`: the largest difference between the members'
/// quantile functions of `values`, each a member's values sorted, compared
/// on every interval between the breakpoints of any of them, with each
/// member's value where it is largest. A breakpoint is a fraction i/n,
/// reduced, as Python's `Fraction` holds it.
fn distributions_apart<'a>(values: &[(&'a str, Vec<Num>)]) -> (Num, Vec<(&'a str, Num)>) {
    let by = |a: &Num, b: &Num| a.compare(*b).unwrap_or(std::cmp::Ordering::Equal);
    let ordered: Vec<(&str, Vec<Num>)> = (values.iter())
        .map(|(name, v)| {
            let mut v = v.clone();
            v.sort_by(by);
            (*name, v)
        })
        .collect();
    let mut points: Vec<(u128, u128)> = Vec::new();
    for (_, v) in &ordered {
        let n = v.len() as u128;
        for i in 1..=n {
            let g = gcd(i, n);
            points.push((i / g, n / g));
        }
    }
    points.sort_by(|a, b| (a.0 * b.1).cmp(&(b.0 * a.1)));
    points.dedup();
    let mut worst = Num::Float(-1.0);
    let mut at: Vec<(&str, Num)> = Vec::new();
    let mut lower = (0u128, 1u128);
    for point in points {
        // middle * n = (lower + point) / 2 * n, its ceiling the index + 1.
        let top = lower.0 * point.1 + point.0 * lower.1;
        let bottom = 2 * lower.1 * point.1;
        let here: Vec<(&str, Num)> = (ordered.iter())
            .map(|(name, v)| {
                let at = (top * v.len() as u128).div_ceil(bottom) as usize;
                (*name, v[at - 1])
            })
            .collect();
        let most = python_max(here.iter().map(|h| h.1)).unwrap_or(Num::Int(0));
        let least = python_min(here.iter().map(|h| h.1)).unwrap_or(Num::Int(0));
        let apart = most.minus(least);
        if apart.gt(worst) {
            worst = apart;
            at = here;
        }
        lower = point;
    }
    (worst, at)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// The difference that a detail of the same contact positions names: the
/// quantity's sides and words, the member whose value is largest and the
/// one whose value is least, the first in the natural order of those
/// alike, each value as `show` writes it.
/// How far apart the members' contacts stand in a quantity: the largest
/// difference, the sides' and the quantity's words, and each member's value
/// where it is largest (`distributions_apart`).
type Found<'a> = (Num, &'static str, &'static str, Vec<(&'a str, Num)>);

/// Each member's places of a role's sides, by its name.
type Sides<'a> = Ordered<&'a str, Vec<[Num; 5]>>;

fn difference(found: &Found, show: impl Fn(Num) -> String) -> String {
    let (_, sides, words, at) = found;
    let keys: Vec<Vec<NamePart>> = at.iter().map(|(name, _)| natural(name)).collect();
    let first_of = |key: &dyn Fn(Num) -> Num| {
        let mut best = 0;
        for i in 1..at.len() {
            let (a, b) = (key(at[i].1), key(at[best].1));
            let less = match a.compare(b) {
                Some(std::cmp::Ordering::Equal) => keys[i] < keys[best],
                ordering => ordering == Some(std::cmp::Ordering::Less),
            };
            if less {
                best = i;
            }
        }
        best
    };
    let most = first_of(&|v: Num| v.negated());
    let least = first_of(&|v: Num| v);
    format!(
        "{sides}' {words}: {}'s {} where {}'s is {}",
        at[most].0,
        show(at[most].1),
        at[least].0,
        show(at[least].1)
    )
}

/// The same contact positions of `members` and the quantities that its
/// verdict depends on: the spread of where their contacts stand, its value,
/// and how far apart the members' numbers of contacts are, `count`, which
/// fails the rule whatever the spread, so that a parent's contact that adds
/// to it adds to the shortfall.
fn same_contact_positions(members: &[Held], measured: &Measured) -> (Rule, Parts) {
    let with_parts = |rule: Rule, count: i64| {
        let parts = vec![
            ("value".to_string(), Part::Float(rule.value)),
            ("count".to_string(), Part::Int(count)),
        ];
        (rule, parts)
    };
    let limit = CONTACTS_NM as f64 / 1000.0;
    let mut by_role: Ordered<Role, Sides> = Ordered::new();
    for m in members {
        for f in &m.fingers {
            for (role, place) in contact_places(f, measured) {
                by_role
                    .entry(role, Ordered::new)
                    .entry(m.name, Vec::new)
                    .push(place);
            }
        }
    }
    let mut compared: Vec<(Role, &Sides)> = (by_role.iter())
        .filter(|(_, sides)| sides.len() >= 2)
        .map(|(role, sides)| (*role, sides))
        .collect();
    if compared.is_empty() {
        let detail = "fewer than two members have a source or drain beside a gate";
        return with_parts(
            rule(SAME_CONTACTS, 0.0, limit, "um", true, detail.into()),
            0,
        );
    }
    compared.sort_by_key(|(role, _)| *role);
    let mut counted: Found = (Num::Float(0.0), "", "", Vec::new());
    let mut spread: Found = (Num::Float(-1.0), "", "", Vec::new());
    for (role, sides) in compared {
        for (quantity, words) in CONTACT_WORDS.iter().enumerate() {
            let values: Vec<(&str, Vec<Num>)> = (sides.iter())
                .map(|(name, places)| (*name, places.iter().map(|p| p[quantity]).collect()))
                .collect();
            let (apart, at) = distributions_apart(&values);
            let found = (apart, role.plural(), *words, at);
            if quantity == 0 {
                if apart.gt(counted.0) {
                    counted = found;
                }
            } else if apart.gt(spread.0) {
                spread = found;
            }
        }
    }
    let value = spread.0;
    let none_counted = counted.0.compare(Num::Int(0)) == Some(std::cmp::Ordering::Equal);
    let passed = none_counted && value.le(Num::Int(CONTACTS_NM.into()));
    let detail = if !none_counted {
        difference(&counted, |n| python_format::format_g(n.float()))
    } else if !passed {
        format!("{}, {} apart", difference(&spread, um), um(value))
    } else {
        format!(
            "every member's contacts stand alike in its sources and drains, within {}",
            um(value)
        )
    };
    // The counts apart, an int, or the float zero that none apart left.
    let count = match counted.0 {
        Num::Int(apart) => i64::try_from(apart).unwrap_or(i64::MAX),
        Num::Float(_) => 0,
    };
    with_parts(
        rule(
            SAME_CONTACTS,
            value.thousandth(),
            limit,
            "um",
            passed,
            detail,
        ),
        count,
    )
}

fn distance_rule(members: &[Held], words: &Words) -> Result<Rule, Raised> {
    let mut gaps: Ordered<(&str, &str), f64> = Ordered::new();
    for (i, a) in members.iter().enumerate() {
        for b in &members[i + 1..] {
            let nearest = min_float(
                (a.rects.iter()).flat_map(|ra| b.rects.iter().map(move |rb| distance(ra, rb))),
            )
            .ok_or(EMPTY_MIN)?;
            gaps.insert((a.name, b.name), nearest);
        }
    }
    let first = members
        .first()
        .ok_or(Raised::Index("list index out of range"))?;
    let mut joined: HashSet<&str> = HashSet::from([first.name]);
    let (mut link, mut linked) = (0.0, ("", ""));
    while joined.len() < members.len() {
        let mut best: Option<(f64, &str, &str)> = None;
        for ((a, b), &g) in gaps.iter() {
            if joined.contains(a) == joined.contains(b) {
                continue;
            }
            let better = best.is_none_or(|(bg, ba, bb)| {
                g < bg || (g == bg && (*a < ba || (*a == ba && *b < bb)))
            });
            if better {
                best = Some((g, *a, *b));
            }
        }
        let (gap, a, b) = best.ok_or(EMPTY_MIN)?;
        if gap >= link {
            (link, linked) = (gap, (a, b));
        }
        joined.extend([a, b]);
    }
    let detail = if members.len() == 2 {
        format!(
            "their nearest {}s {} apart",
            words.unit,
            um(Num::Float(link))
        )
    } else {
        format!(
            "linked by nearest {}s at most {} apart ({} and {})",
            words.unit,
            um(Num::Float(link)),
            linked.0,
            linked.1
        )
    };
    Ok(rule(
        DISTANCE,
        link / 1000.0,
        DISTANCE_NM as f64 / 1000.0,
        "um",
        link <= DISTANCE_NM as f64,
        detail,
    ))
}

fn current_direction(members: &[Held]) -> Rule {
    let along_x = (members.iter()).all(|m| m.fingers.iter().all(|f| f.direction == Axis::X));
    let side = if along_x { "below" } else { "on the left" };
    let mut fractions: Ordered<&str, f64> = Ordered::new();
    let mut counts: Vec<(usize, &str, usize)> = Vec::new();
    for m in members {
        let conducting: Vec<&&Finger> = m.fingers.iter().filter(|f| f.source.is_some()).collect();
        if conducting.is_empty() {
            continue;
        }
        let on_first = (conducting.iter())
            .filter(|f| matches!(f.source, Some(Side::Left | Side::Bottom)))
            .count();
        let fraction = python_format::true_divide(on_first as i64, conducting.len() as i64);
        fractions.insert(m.name, fraction);
        counts.push((on_first, m.name, conducting.len()));
    }
    let spread = match (
        max_float(fractions.values().copied()),
        min_float(fractions.values().copied()),
    ) {
        (Some(most), Some(least)) => most - least,
        _ => 0.0,
    };
    let detail = if counts.is_empty() {
        "every member's source and drain are one net".to_string()
    } else {
        format!(
            "sources {side}: {}, {} % apart",
            of_units(&counts, "finger"),
            three_digits(spread * 100.0)
        )
    };
    rule(
        CURRENT_DIRECTION,
        spread * 100.0,
        0.0,
        "%",
        spread < 1e-9,
        detail,
    )
}

/// `_apart`: the largest distance between two members' centroids along x
/// and along y.
fn apart(members: &[Held]) -> Result<(f64, f64), Raised> {
    let cs: Vec<(f64, f64)> = (members.iter())
        .map(|m| centroid(&m.rects, &m.area))
        .collect::<Result<_, _>>()?;
    let along = |at: fn(&(f64, f64)) -> f64| -> Result<f64, Raised> {
        let most = max_float(cs.iter().map(at)).ok_or(EMPTY_MAX)?;
        let least = min_float(cs.iter().map(at)).ok_or(EMPTY_MIN)?;
        Ok(most - least)
    };
    Ok((along(|c| c.0)?, along(|c| c.1)?))
}

/// Exact true division `n / d` for display formatting, falling back to
/// float division only past `signoff_exact::BITS`. Callers pass positive
/// numerator and denominator.
fn biguint_divided(n: &BigUint, d: &BigUint) -> f64 {
    debug_assert!(!n.is_zero() && !d.is_zero());
    if n.bits() <= signoff_exact::BITS && d.bits() <= signoff_exact::BITS {
        return signoff_exact::divided(n, d);
    }
    n.to_f64().unwrap_or(f64::INFINITY) / d.to_f64().unwrap_or(f64::INFINITY)
}

/// `value` to three significant digits, signed ("+6", "-18", "0").
fn signed_three_digits(value: f64) -> String {
    if value > 0.0 {
        format!("+{}", three_digits(value))
    } else if value < 0.0 {
        format!("-{}", three_digits(-value))
    } else {
        "0".to_string()
    }
}

/// Each member's signed centroid offset from the group's area-weighted
/// centroid along `axis` (0 for x, 1 for y), in words, e.g.
/// "C6 0, C7_0 -18 and C7_2 +6 um from the group's centroid"; None for
/// fewer than three members, or where every member coincides with the
/// group's centroid. Computed in exact integers so that translation
/// cancels and coinciding centroids stay 0.
fn centroid_offsets(members: &[Held], axis: usize) -> Option<String> {
    if members.len() <= 2 {
        return None;
    }
    let mut moments: Vec<BigInt> = Vec::with_capacity(members.len());
    let mut group_moment = BigInt::zero();
    let mut group_area = BigUint::zero();
    for m in members {
        let mut sum = BigInt::zero();
        for r in &m.rects {
            let twice = if axis == 0 {
                i128::from(r.x0) + i128::from(r.x1)
            } else {
                i128::from(r.y0) + i128::from(r.y1)
            };
            sum += BigInt::from(twice) * BigInt::from(r.wide_area());
        }
        group_moment += &sum;
        group_area += &m.area;
        moments.push(sum);
    }
    if group_area.is_zero() {
        return None;
    }
    let group_area_int = BigInt::from(group_area.clone());
    let mut offsets: Vec<f64> = Vec::with_capacity(members.len());
    for (m, moment) in members.iter().zip(&moments) {
        if m.area.is_zero() {
            offsets.push(0.0);
            continue;
        }
        let num = moment * &group_area_int - &group_moment * BigInt::from(m.area.clone());
        if num.is_zero() {
            offsets.push(0.0);
            continue;
        }
        let den = BigUint::from(2000u32) * &m.area * &group_area;
        let magnitude = biguint_divided(num.magnitude(), &den);
        offsets.push(if num.is_negative() {
            -magnitude
        } else {
            magnitude
        });
    }
    if offsets.iter().all(|&d| d == 0.0) {
        return None;
    }
    let named: Vec<String> = members
        .iter()
        .zip(offsets)
        .map(|(m, offset)| format!("{} {}", m.name, signed_three_digits(offset)))
        .collect();
    Some(format!("{} um from the group's centroid", in_words(&named)))
}

fn interdigitation(members: &[Held]) -> Result<Rule, Raised> {
    let every: Vec<&Rect> = members.iter().flat_map(|m| &m.rects).collect();
    let xs: Vec<f64> = every.iter().map(|r| centre(r).0).collect();
    let ys: Vec<f64> = every.iter().map(|r| centre(r).1).collect();
    let extent_of = |v: &[f64]| -> Result<f64, Raised> {
        let most = max_float(v.iter().copied()).ok_or(EMPTY_MAX)?;
        let least = min_float(v.iter().copied()).ok_or(EMPTY_MIN)?;
        Ok(most - least)
    };
    let extent = [extent_of(&xs)?, extent_of(&ys)?];
    let (ax, ay) = apart(members)?;
    let apart = [ax, ay];
    let fractions: Vec<f64> = (0..2)
        .map(|k| {
            if apart[k] <= CENTROID_NM as f64 || extent[k] == 0.0 {
                0.0
            } else {
                apart[k] / extent[k]
            }
        })
        .collect();
    let k = if fractions[0] >= fractions[1] { 0 } else { 1 };
    let axis = ["x", "y"][k];
    let detail = if fractions[k] == 0.0 {
        "centroids within 10 nm of each other".to_string()
    } else {
        let mut detail = format!(
            "centroids {} apart along {axis}, {} of the group's extent there ({})",
            um(Num::Float(apart[k])),
            python_format::format_fixed(fractions[k], 2),
            um(Num::Float(extent[k]))
        );
        if let Some(offsets) = centroid_offsets(members, k) {
            detail.push_str(": ");
            detail.push_str(&offsets);
        }
        detail
    };
    let value = fractions[k];
    Ok(rule(
        INTERDIGITATION_RULE,
        value,
        INTERDIGITATION,
        "",
        value <= INTERDIGITATION,
        detail,
    ))
}

/// `_beside`: whether a gate of the fingers `near` is beside finger `at`
/// on each side, in its run of diffusion.
fn beside(at: usize, fingers: &[Finger], near: &[usize]) -> (bool, bool) {
    let f = &fingers[at];
    let (run, c) = (&f.diffusion, &f.channel);
    let (mut before, mut after) = (false, false);
    for &i in near {
        let g = &fingers[i];
        if i == at || g.direction != f.direction {
            continue;
        }
        let o = &g.channel;
        if f.direction == Axis::Y {
            if !(o.y0 < run.y1 && o.y1 > run.y0 && o.x0 >= run.x0 && o.x1 <= run.x1) {
                continue;
            }
            before = before || o.x1 <= c.x0;
            after = after || o.x0 >= c.x1;
        } else {
            if !(o.x0 < run.x1 && o.x1 > run.x0 && o.y0 >= run.y0 && o.y1 <= run.y1) {
                continue;
            }
            before = before || o.y1 <= c.y0;
            after = after || o.y0 >= c.y1;
        }
    }
    (before, after)
}

fn dummies(members: &[Held], measured: &Measured) -> Result<Rule, Raised> {
    let area = bounding(
        members
            .iter()
            .flat_map(|m| m.fingers.iter().map(|f| &f.diffusion)),
    )?;
    let near = measured.channels_overlapping(&area);
    let mut ends: Ordered<&str, usize> = Ordered::new();
    for m in members {
        let at_end = (m.indices.iter())
            .filter(|&&i| beside(i, &measured.fingers, &near) != (true, true))
            .count();
        ends.insert(m.name, at_end);
    }
    let count: usize = ends.values().sum();
    let detail = if count == 0 {
        "a gate beside every finger on both sides".to_string()
    } else {
        let counts: Vec<(usize, &str, usize)> = (members.iter())
            .map(|m| {
                (
                    ends.get(&m.name).copied().unwrap_or(0),
                    m.name,
                    m.fingers.len(),
                )
            })
            .filter(|c| c.0 != 0)
            .collect();
        format!("at a diffusion's end: {}", of_units(&counts, "finger"))
    };
    Ok(rule(DUMMIES, count as f64, 0.0, "", count == 0, detail))
}

/// `_lod`: BSIM4's 1/(SA + L/2) + 1/(SB + L/2), in 1/um.
fn lod(f: &Finger) -> Result<f64, Raised> {
    let half = f.length() as f64 / 2.0;
    let per = |s: i128| -> Result<f64, Raised> {
        let length = s as f64 + half;
        if length == 0.0 {
            return Err(FLOAT_DIVISION);
        }
        Ok(1000.0 / length)
    };
    Ok(per(f.sa())? + per(f.sb())?)
}

/// A member's mean over its fingers of `each`, as Python's `sum(...) /
/// len(...)`: 0 / 0 of none.
fn mean_over(
    fingers: &[&Finger],
    each: impl Fn(&Finger) -> Result<f64, Raised>,
) -> Result<f64, Raised> {
    let values: Vec<f64> = fingers.iter().map(|f| each(f)).collect::<Result<_, _>>()?;
    let total = builtin_sum(values.iter().copied()).ok_or(INT_DIVISION)?;
    Ok(total / fingers.len() as f64)
}

fn diffusion_lengths(members: &[Held]) -> Result<Rule, Raised> {
    let mut means: Ordered<&str, f64> = Ordered::new();
    for m in members {
        means.insert(m.name, mean_over(&m.fingers, lod)?);
    }
    let values: Vec<f64> = means.values().copied().collect();
    let most = max_float(values.iter().copied()).ok_or(EMPTY_MAX)?;
    let least = min_float(values.iter().copied()).ok_or(EMPTY_MIN)?;
    let mean = builtin_sum(values.iter().copied()).unwrap_or(0.0) / values.len() as f64;
    if mean == 0.0 {
        return Err(FLOAT_DIVISION);
    }
    let spread = (most - least) / mean;
    let named: Vec<String> = (means.iter())
        .map(|(name, v)| format!("{name} {}", three_digits(*v)))
        .collect();
    let detail = format!(
        "1/(SA + L/2) + 1/(SB + L/2): {} per um, {} % apart",
        in_words(&named),
        three_digits(spread * 100.0)
    );
    Ok(rule(
        SAME_DIFFUSION_LENGTHS,
        spread * 100.0,
        DIFFUSION_LENGTHS * 100.0,
        "%",
        spread <= DIFFUSION_LENGTHS,
        detail,
    ))
}

/// `_clip`: `rect` within `to`, None where nothing of it is.
fn clip(rect: &Rect, to: &Rect) -> Option<Rect> {
    let (x0, y0) = (rect.x0.max(to.x0), rect.y0.max(to.y0));
    let (x1, y1) = (rect.x1.min(to.x1), rect.y1.min(to.y1));
    (x0 < x1 && y0 < y1).then_some(Rect { x0, y0, x1, y1 })
}

/// The area of `r` that `shapes` cover together, each point once.
fn covered_area(r: &Rect, shapes: &[&Shape]) -> Result<BigUint, Raised> {
    let clipped: Vec<Rect> = shapes.iter().filter_map(|s| clip(&s.rect, r)).collect();
    let union = geometry::union_area(&clipped).ok_or(Raised::Overflow("an area past 128 bits"))?;
    Ok(BigUint::from(union.unsigned_abs()))
}

/// `area` as a fraction of `member`'s gate area.
fn of_gate_area(area: &BigUint, member: &Held) -> Result<f64, Raised> {
    if member.area.is_zero() {
        return Err(INT_DIVISION);
    }
    Ok(signoff_exact::divided(area, &member.area))
}

/// The shapes of `layers` that overlap `r`, each layer's in its order, the
/// layers in theirs.
fn over<'a>(measured: &Measured, layers: &[Layer<'a>], r: &Rect) -> Vec<&'a Shape> {
    (layers.iter())
        .flat_map(|layer| measured.overlapping(layer, r))
        .collect()
}

/// `_covered`: the fraction of `member`'s gate area under the shapes of
/// `layers`, each of its units' rectangles under those over it alone.
fn covered(measured: &Measured, member: &Held, layers: &[Layer]) -> Result<f64, Raised> {
    let mut area = BigUint::zero();
    for r in &member.rects {
        area += covered_area(r, &over(measured, layers, r))?;
    }
    of_gate_area(&area, member)
}

/// A cell's conductors by layer, each layer in the order of its first
/// shape.
type Layers<'a> = Vec<Layer<'a>>;

/// The first of `layers` that is `layer`, none where none is.
fn on_layer<'b, 'a>(layers: &'b Layers<'a>, layer: &str) -> &'b [Layer<'a>] {
    (layers.iter())
        .position(|l| l.name == layer)
        .map_or(&[], |k| &layers[k..=k])
}

/// `metal_over`: the metal over the members' array, by layer, each shape
/// found over a unit as the rules measure it; an error of a group without
/// units, which bounds no array.
fn metal_over<'a>(members: &[Held], measured: &'a Measured) -> Result<Layers<'a>, Raised> {
    bounding(members.iter().flat_map(|m| &m.rects))?;
    Ok(measured.metal_layers())
}

/// Each member's fraction under the shapes of `layers`, by its name, and
/// the greatest.
fn fractions_of<'a>(
    measured: &Measured,
    members: &[Held<'a>],
    layers: &[Layer],
) -> Result<(Ordered<&'a str, f64>, f64), Raised> {
    let mut over: Ordered<&str, f64> = Ordered::new();
    for m in members {
        over.insert(m.name, covered(measured, m, layers)?);
    }
    let most = max_float(over.values().copied()).ok_or(EMPTY_MAX)?;
    Ok((over, most))
}

/// `fractions`' members, the most covered first, those alike in order.
fn ranked<'a>(fractions: &Ordered<&'a str, f64>) -> Vec<(&'a str, f64)> {
    let mut ranked: Vec<(&str, f64)> = fractions.iter().map(|(n, v)| (*n, *v)).collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    ranked
}

/// The same metal, on `layers`, and how far apart the members' fractions
/// are on each.
fn same_metal(
    measured: &Measured,
    members: &[Held],
    metal: &Layers,
    words: &Words,
    layers: &[&'static str],
) -> Result<(Rule, Parts), Raised> {
    let mut worst = (-1.0, -1.0);
    let mut layer_of = "";
    let mut fractions: Ordered<&str, f64> = Ordered::new();
    let mut spreads: Parts = Vec::new();
    for &layer in layers {
        let (over, most) = fractions_of(measured, members, on_layer(metal, layer))?;
        let least = min_float(over.values().copied()).ok_or(EMPTY_MIN)?;
        let key = (most - least, most);
        spreads.push((layer.to_string(), Part::Float(key.0 * 100.0)));
        if key.0 > worst.0 || (key.0 == worst.0 && key.1 > worst.1) {
            (worst, layer_of, fractions) = (key, layer, over);
        }
    }
    let (spread, most) = worst;
    if most == 0.0 {
        let detail = format!("no metal over {}", words.over);
        let rule = rule(SAME_METAL, 0.0, METAL * 100.0, "%", true, detail);
        return Ok((rule, spreads));
    }
    let mut parts: Vec<String> = (ranked(&fractions).iter())
        .map(|(name, v)| format!("{} % of {name}'s", three_digits(v * 100.0)))
        .collect();
    // No layer measured, as a plate over which no metal lies: Python's
    // `parts[0]` of none.
    let first = parts
        .first_mut()
        .ok_or(Raised::Index("list index out of range"))?;
    first.push_str(&format!(" {}", words.area));
    let detail = format!("{layer_of} over {}", in_words(&parts));
    let passed = spread <= METAL + 1e-12;
    let rule = rule(
        SAME_METAL,
        spread * 100.0,
        METAL * 100.0,
        "%",
        passed,
        detail,
    );
    Ok((rule, spreads))
}

fn no_mim(
    measured: &Measured,
    members: &[Held],
    metal: &Layers,
    words: &Words,
) -> Result<(Rule, Parts), Raised> {
    let (under, worst) = fractions_of(measured, members, on_layer(metal, MIM))?;
    let detail = if worst == 0.0 {
        format!("no MIM over {}", words.over)
    } else {
        let mut parts: Vec<String> = (ranked(&under).iter())
            .filter(|(_, v)| *v != 0.0)
            .map(|(name, v)| format!("{} % of {name}'s", three_digits(v * 100.0)))
            .collect();
        parts[0].push_str(&format!(" {}", words.area));
        format!("a MIM's top plate ({MIM}) over {}", in_words(&parts))
    };
    let rule = rule(NO_MIM, worst * 100.0, 0.0, "%", worst == 0.0, detail);
    let parts = (under.iter())
        .map(|(name, f)| (name.to_string(), Part::Float(f * 100.0)))
        .collect();
    Ok((rule, parts))
}

/// The non-minimum size: every unit's width and length against the
/// multiple of its class's least, a transistor's by its class and polarity
/// and a passive's by its kind and class.
fn non_minimum(members: &[Held], devices: Devices, sizes: &Sizes) -> Result<Rule, Raised> {
    type Short<'s> = (f64, &'s str, i128, i64);
    let mut worst: Option<(f64, &str, &str, i128, i64)> = None;
    let mut short: Ordered<&str, Short> = Ordered::new();
    for m in members {
        let found = match devices {
            Devices::Mosfets => (sizes.least.get(&(m.class.to_string(), m.polarity)))
                .ok_or_else(|| Raised::Sizes(m.class.to_string(), m.polarity)),
            Devices::Passives(kind) => (sizes.passive.get(&(kind, m.class.to_string())))
                .ok_or_else(|| Raised::PassiveSizes(kind.name(), m.class.to_string())),
        };
        let &(least_w, least_l) = found?;
        let dimensions = (m.fingers.iter().map(|f| (f.length(), f.width())))
            .chain(m.units.iter().map(|u| (u.length(), u.width())));
        for (length, width) in dimensions {
            for (what, size, least) in [("L", length, least_l), ("W", width, least_w)] {
                if least == 0 {
                    return Err(INT_DIVISION);
                }
                let ratio = python_format::true_divide_wide(size, least.into());
                if worst.is_none_or(|w| ratio < w.0) {
                    worst = Some((ratio, m.name, what, size, least));
                }
                if ratio < sizes.multiple && short.get(&m.name).is_none_or(|s| ratio < s.0) {
                    short.insert(m.name, (ratio, what, size, least));
                }
            }
        }
    }
    let (ratio, name, what, size, least) = worst.ok_or(Raised::Assertion)?;
    let multiple = python_format::format_g(sizes.multiple);
    let detail = if short.is_empty() {
        format!(
            "every {}'s L and W at least {multiple} times its class's least: the nearest, \
             {name}'s {what} {}, {} times {}",
            devices.words().unit,
            um(Num::Int(size)),
            python_format::format_fixed(ratio, 2),
            um(Num::Int(least.into()))
        )
    } else {
        let keys: Vec<Vec<NamePart>> = short.keys.iter().map(|name| natural(name)).collect();
        let mut order: Vec<usize> = (0..short.len()).collect();
        order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
        // The ratios are of positive ints, never NaN nor -0, so that their
        // bits are equal where the floats are.
        let mut alike: Ordered<(u64, &str, i128, i64), Vec<&str>> = Ordered::new();
        for i in order {
            let (r, what, size, least) = short.values[i];
            alike
                .entry((r.to_bits(), what, size, least), Vec::new)
                .push(short.keys[i]);
        }
        let parts: Vec<String> = (alike.iter())
            .map(|((r, what, size, least), names)| {
                format!(
                    "the {what} of {}, {}, {} times the least, {}",
                    in_words(names),
                    um(Num::Int(*size)),
                    python_format::format_fixed(f64::from_bits(*r), 2),
                    um(Num::Int((*least).into()))
                )
            })
            .collect();
        format!("{}: below {multiple} times", parts.join("; "))
    };
    Ok(rule(
        NON_MINIMUM,
        ratio,
        sizes.multiple,
        "",
        short.is_empty(),
        detail,
    ))
}

fn common_centroid(members: &[Held]) -> Result<Rule, Raised> {
    let (ax, ay) = apart(members)?;
    let (k, along) = if ax >= ay { (0, ax) } else { (1, ay) };
    let passed = along <= CENTROID_NM as f64;
    let mut detail = format!(
        "centroids {} apart along {}",
        um(Num::Float(along)),
        ["x", "y"][k]
    );
    if !passed && let Some(offsets) = centroid_offsets(members, k) {
        detail.push_str(": ");
        detail.push_str(&offsets);
    }
    Ok(rule(
        COMMON_CENTROID,
        along / 1000.0,
        CENTROID_NM as f64 / 1000.0,
        "um",
        passed,
        detail,
    ))
}

fn dispersion(members: &[Held]) -> Result<Rule, Raised> {
    let every: Vec<Rect> = members
        .iter()
        .flat_map(|m| m.rects.iter().copied())
        .collect();
    let total = area(&every);
    let (gx, gy) = centroid(&every, &total)?;
    let scale = builtin_sum(every.iter().map(|r| {
        let (x, y) = centre(r);
        (square(x - gx) + square(y - gy)) * r.wide_area() as f64
    }))
    .unwrap_or(0.0)
        / big_float(&total);
    let mut moments: Ordered<&str, (f64, f64)> = Ordered::new();
    for m in members {
        let moment = |along: fn((f64, f64)) -> f64, about: f64| -> Result<f64, Raised> {
            let sum = builtin_sum(
                (m.rects.iter()).map(|r| square(along(centre(r)) - about) * r.wide_area() as f64),
            )
            .ok_or(INT_DIVISION)?;
            Ok(sum / big_float(&m.area))
        };
        moments.insert(m.name, (moment(|c| c.0, gx)?, moment(|c| c.1, gy)?));
    }
    let spread = |at: fn(&(f64, f64)) -> f64| -> Result<f64, Raised> {
        let most = max_float(moments.values().map(at)).ok_or(EMPTY_MAX)?;
        let least = min_float(moments.values().map(at)).ok_or(EMPTY_MIN)?;
        Ok(most - least)
    };
    let spreads = [spread(|v| v.0)?, spread(|v| v.1)?];
    let k = if spreads[0] >= spreads[1] { 0 } else { 1 };
    let value = if scale > 0.0 { spreads[k] / scale } else { 0.0 };
    let named: Vec<String> = (moments.iter())
        .map(|(name, v)| {
            let at = if k == 0 { v.0 } else { v.1 };
            format!("{name} {}", three_digits(at / 1e6))
        })
        .collect();
    let detail = format!(
        "second moments along {}: {} um^2, {} % of the group's mean squared distance from its \
         centroid ({} um^2)",
        ["x", "y"][k],
        in_words(&named),
        three_digits(value * 100.0),
        three_digits(scale / 1e6)
    );
    Ok(rule(
        DISPERSION_RULE,
        value * 100.0,
        DISPERSION * 100.0,
        "%",
        value <= DISPERSION,
        detail,
    ))
}

/// `gaps`: the widest gap between neighbouring units in a row, and between
/// neighbouring rows, each unit by the way it runs and where it is.
fn gaps(units: &[(Axis, Rect)]) -> (i128, i128) {
    let mut rows: Ordered<(Axis, i64, i64), Vec<(i64, i64)>> = Ordered::new();
    for (way, c) in units {
        if *way == Axis::Y {
            rows.entry((Axis::Y, c.y0, c.y1), Vec::new)
                .push((c.x0, c.x1));
        } else {
            rows.entry((Axis::X, c.x0, c.x1), Vec::new)
                .push((c.y0, c.y1));
        }
    }
    let apart = |spans: &[(i64, i64)]| {
        (spans.windows(2))
            .map(|pair| i128::from(pair[1].0) - i128::from(pair[0].1))
            .max()
    };
    let mut in_row: i128 = 0;
    for spans in &mut rows.values {
        spans.sort_unstable();
        in_row = in_row.max(apart(spans).unwrap_or(in_row));
    }
    let mut between: i128 = 0;
    for direction in [Axis::X, Axis::Y] {
        let mut keys: Vec<(i64, i64)> = (rows.keys.iter())
            .filter(|k| k.0 == direction)
            .map(|k| (k.1, k.2))
            .collect();
        keys.sort_unstable();
        between = between.max(apart(&keys).unwrap_or(between));
    }
    (in_row, between)
}

fn compactness(
    path: &str,
    members: &[Held],
    allowed: &HashSet<&str>,
    measured: &Measured,
) -> Result<(Rule, Parts), Raised> {
    let area = bounding(members.iter().flat_map(|m| &m.rects))?;
    let inside = |rect: &Rect| {
        let (x, y) = centre(rect);
        let (x, y) = (Num::Float(x), Num::Float(y));
        let edge = |e: i64| Num::Int(e.into());
        edge(area.x0).le(x) && x.le(edge(area.x1)) && edge(area.y0).le(y) && y.le(edge(area.y1))
    };
    let ours = |p: &str, device: &str| p == path && allowed.contains(device);
    let fingers: BTreeSet<String> = (measured.fingers.iter())
        .filter(|f| inside(&f.channel) && !ours(&f.path, &f.device) && !f.dummy)
        .map(Finger::name)
        .collect();
    let mut others: Ordered<&str, (Vec<String>, HashSet<String>)> = Ordered::new();
    for u in &measured.units {
        if inside(&u.body) && !ours(&u.path, &u.device) && !u.dummy {
            let (names, seen) = others.entry(u.kind.words().unit, Default::default);
            let name = u.name();
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    let arrayed: Vec<(Axis, Rect)> = (measured.fingers.iter())
        .filter(|f| ours(&f.path, &f.device) && inside(&f.channel))
        .map(|f| (f.direction, f.channel))
        .chain(
            (measured.units.iter())
                .filter(|u| ours(&u.path, &u.device) && inside(&u.body))
                .map(|u| (u.direction.unwrap_or(Axis::Y), u.body)),
        )
        .collect();
    let (in_row, between) = gaps(&arrayed);
    let gap = in_row.max(between);
    let count = fingers.len() + others.values().map(|(names, _)| names.len()).sum::<usize>();
    let passed = count == 0 && gap <= GAP_NM.into();
    let widest = format!(
        "its widest gaps {} in a row and {} between rows",
        um(Num::Int(in_row)),
        um(Num::Int(between))
    );
    let detail = if count > 0 {
        let mut what: Vec<String> = Vec::new();
        if !fingers.is_empty() {
            let named: Vec<&String> = fingers.iter().collect();
            what.push(format!("{}'s fingers", in_words(&named)));
        }
        let mut nouns: Vec<usize> = (0..others.len()).collect();
        nouns.sort_by_key(|&i| others.keys[i]);
        for i in nouns {
            let names = &others.values[i].0;
            let keys: Vec<Vec<NamePart>> = names.iter().map(|name| natural(name)).collect();
            let mut order: Vec<usize> = (0..names.len()).collect();
            order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
            let sorted: Vec<&String> = order.iter().map(|&j| &names[j]).collect();
            what.push(format!("{}'s {}s", in_words(&sorted), others.keys[i]));
        }
        format!("{} in the group's array; {widest}", in_words(&what))
    } else {
        format!("nothing else in the group's array; {widest}")
    };
    let rule = rule(
        COMPACTNESS,
        thousandth(gap),
        GAP_NM as f64 / 1000.0,
        "um",
        passed,
        detail,
    );
    let parts = vec![
        ("gap".to_string(), Part::Float(thousandth(gap))),
        ("others".to_string(), Part::Int(count as i64)),
    ];
    Ok((rule, parts))
}

/// `_well_sum`: the mean over `f`'s channel (5 x 5 points) of the sum over
/// the n-wells' edges within reach of (1 um / d)^2.
fn well_sum(f: &Finger) -> f64 {
    let c = &f.channel;
    let (width, height) = c.spans();
    // `min(max(p, low), high)`, each of Python's returning the first of
    // two alike.
    let clamp = |p: f64, low: i64, high: i64| {
        let p = Num::Float(p);
        let (low, high) = (Num::Int(low.into()), Num::Int(high.into()));
        let raised = if low.gt(p) { low } else { p };
        if high.lt(raised) { high } else { raised }.float()
    };
    let mut total = 0.0;
    for i in 0..5 {
        for j in 0..5 {
            let px = c.x0 as f64 + (f64::from(i) + 0.5) * width as f64 / 5.0;
            let py = c.y0 as f64 + (f64::from(j) + 0.5) * height as f64 / 5.0;
            for e in &f.wells {
                let d = portable_hypot::hypot(&[
                    px - clamp(px, e.x0, e.x1),
                    py - clamp(py, e.y0, e.y1),
                ]);
                if d < WELL_REACH_NM as f64 {
                    total += square(1000.0 / if 1.0 > d { 1.0 } else { d });
                }
            }
        }
    }
    total / 25.0
}

fn well_edges(members: &[Held]) -> Result<Rule, Raised> {
    let mut sums: Ordered<&str, f64> = Ordered::new();
    for m in members {
        sums.insert(m.name, mean_over(&m.fingers, |f| Ok(well_sum(f)))?);
    }
    let largest = max_float(sums.values().copied()).ok_or(EMPTY_MAX)?;
    let spread = largest - min_float(sums.values().copied()).ok_or(EMPTY_MIN)?;
    let limit = WELL_EDGES + WELL_EDGES_OF_LARGEST * largest;
    let detail = if largest == 0.0 {
        "no n-well edge within 20 um of the gates".to_string()
    } else {
        let named: Vec<String> = (sums.iter())
            .map(|(name, v)| format!("{name} {}", three_digits(*v)))
            .collect();
        format!(
            "sums over the n-wells' edges of (1 um / d)^2: {}",
            in_words(&named)
        )
    };
    Ok(rule(
        SAME_WELL_EDGES,
        spread,
        limit,
        "",
        spread <= limit,
        detail,
    ))
}

/// `conductors_at`: the conductors over and under the members' array, by
/// layer: its metal, then the diffusion, taps and poly of a net.
fn conductors_at<'a>(members: &[Held], measured: &'a Measured) -> Result<Layers<'a>, Raised> {
    let mut found = metal_over(members, measured)?;
    found.extend(measured.under_layers());
    Ok(found)
}

fn unrelated_conductors<'a>(
    members: &[Held],
    conductors: &Layers,
    words: &Words,
    measured: &'a Measured,
) -> Result<(Rule, Parts), Raised> {
    let mut fractions: Ordered<&str, f64> = Ordered::new();
    let mut shares: BTreeMap<&'a str, f64> = BTreeMap::new();
    // Each member's nets by their indices, of those that a shape names.
    let owns: Vec<HashSet<u32>> = (members.iter())
        .map(|m| {
            m.own
                .iter()
                .filter_map(|net| measured.ids.get(net).copied())
                .collect()
        })
        .collect();
    // Each member's other nets over or under it, each by its layer's index
    // in `conductors` and its net.
    let mut crossed: Vec<BTreeSet<(usize, u32)>> = Vec::new();
    for (m, own) in members.iter().zip(&owns) {
        let mut area = BigUint::zero();
        let mut scoped: BTreeMap<u32, BigUint> = BTreeMap::new();
        let mut nets: BTreeSet<(usize, u32)> = BTreeSet::new();
        for r in &m.rects {
            let mut foreign: Vec<&Shape> = Vec::new();
            for (k, layer) in conductors.iter().enumerate() {
                for s in measured.overlapping(layer, r) {
                    if !own.contains(&s.net) {
                        nets.insert((k, s.net));
                        foreign.push(s);
                    }
                }
            }
            area += covered_area(r, &foreign)?;
            let mut by_scope: BTreeMap<u32, Vec<&Shape>> = BTreeMap::new();
            for s in foreign {
                by_scope.entry(s.scope).or_default().push(s);
            }
            for (scope, shapes) in by_scope {
                *scoped.entry(scope).or_default() += covered_area(r, &shapes)?;
            }
        }
        fractions.insert(m.name, of_gate_area(&area, m)?);
        for (scope, area) in scoped {
            let share = of_gate_area(&area, m)?;
            let held = shares.entry(measured.name(scope)).or_insert(0.0);
            if share > *held {
                *held = share;
            }
        }
        crossed.push(nets);
    }
    let worst = max_float(fractions.values().copied()).ok_or(EMPTY_MAX)?;
    let detail = if worst == 0.0 {
        format!("no other nets' conductors over or under {}", words.over)
    } else {
        let fraction = |m: &Held| fractions.get(&m.name).copied().unwrap_or(0.0);
        let mut order: Vec<(&Held, &BTreeSet<(usize, u32)>)> =
            members.iter().zip(&crossed).collect();
        order.sort_by(|(a, _), (b, _)| {
            (fraction(b).partial_cmp(&fraction(a))).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut parts: Vec<String> = Vec::new();
        for (m, crossing) in order {
            if fraction(m) == 0.0 {
                continue;
            }
            let mut nets: Ordered<&str, BTreeSet<&str>> = Ordered::new();
            for &layer in UNDER_METALS.iter().chain(METALS.iter()) {
                let Some(k) = conductors.iter().position(|l| l.name == layer) else {
                    continue;
                };
                for &(_, net) in crossing.range((k, 0)..=(k, u32::MAX)) {
                    let net = measured.name(net);
                    let net = if net.is_empty() { "no net" } else { net };
                    nets.entry(layer, BTreeSet::new).insert(net);
                }
            }
            let above = |layer: &str| m.above(layer);
            let sides: Vec<String> = [("under", true), ("over", false)]
                .iter()
                .filter(|(_, side)| nets.keys.iter().any(|layer| above(layer) == *side))
                .map(|(word, side)| {
                    let on: Vec<String> = (nets.iter())
                        .filter(|(layer, _)| above(layer) == *side)
                        .map(|(layer, n)| {
                            let n: Vec<&&str> = n.iter().collect();
                            format!("{layer} of {}", in_words(&n))
                        })
                        .collect();
                    format!("{word} {}", in_words(&on))
                })
                .collect();
            let area = if parts.is_empty() {
                format!(" {}", words.area)
            } else {
                String::new()
            };
            let share = three_digits(fraction(m) * 100.0);
            parts.push(format!(
                "{share} % of {}'s{area} {}",
                m.name,
                sides.join(" and ")
            ));
        }
        match parts.split_last() {
            Some((last, rest)) if !rest.is_empty() => {
                format!("{}, and {last}", rest.join(", "))
            }
            Some((last, _)) => last.clone(),
            None => String::new(),
        }
    };
    let mut rule = rule(
        NO_UNRELATED,
        worst * 100.0,
        METAL * 100.0,
        "%",
        worst <= METAL + 1e-12,
        detail,
    );
    rule.crossings = (shares.into_iter())
        .filter(|(_, share)| *share > 0.0)
        .map(|(scope, share)| (scope.to_string(), share * 100.0))
        .collect();
    let parts = (fractions.iter())
        .map(|(name, f)| (name.to_string(), Part::Float(f * 100.0)))
        .collect();
    Ok((rule, parts))
}

/// `rules` of the group `members`, of the kind `devices`, of the cell
/// placed at `path` in `measured`, in their order, as matching_measures.py's
/// and matching_passives.py's `measure` measured them; the non-minimum size
/// by `sizes`, which a group that asks for it has; `related` the members of
/// the groups that share a member with it. A group of resistors or
/// capacitors is measured by its units, the same metal and no MIM above on
/// the layers above them alone: every metal over a strip, those over its top
/// plate over a plate. A rule that guards against what the kind lacks holds
/// it, saying why. The same wiring is the Python's, marked in its place.
pub fn measure(
    measured: &Measured,
    path: &str,
    devices: Devices,
    members: &[Member],
    rules: &[String],
    related: &HashSet<String>,
    sizes: Option<&Sizes>,
) -> Measures {
    let held: Vec<Held> = (members.iter())
        .map(|m| Held::new(measured, path, m, devices))
        .collect();
    let words = devices.words();
    let mut outcomes = Vec::new();
    let failed = |before, error| Some(Failure { before, error });
    // The first unit's layers over it, as the Python read them.
    let over = (held.iter().flat_map(|m| m.units.iter()).next()).and_then(|u| u.over.as_ref());
    let layers: Vec<&'static str> = match over {
        None => METALS.to_vec(),
        Some(over) => (METALS.iter().copied())
            .filter(|metal| over.iter().any(|layer| layer == metal))
            .collect(),
    };
    let metal = if rules.iter().any(|r| r == SAME_METAL || r == NO_MIM) {
        match metal_over(&held, measured) {
            Ok(mut metal) => {
                metal.retain(|layer| layers.contains(&layer.name));
                metal
            }
            Err(error) => {
                return Measures {
                    outcomes,
                    failed: failed(true, error),
                };
            }
        }
    } else {
        Vec::new()
    };
    let allowed: HashSet<&str> = (members.iter().map(|m| m.name.as_str()))
        .chain(related.iter().map(String::as_str))
        .collect();
    let alone = |found: Result<Rule, Raised>| found.map(|r| Outcome::Measured(r, None));
    let with =
        |found: Result<(Rule, Parts), Raised>| found.map(|(r, p)| Outcome::Measured(r, Some(p)));
    for name in rules {
        let kind = match devices {
            Devices::Passives(kind) => Some(kind),
            Devices::Mosfets => None,
        };
        if let Some(found) = kind.and_then(|kind| passives::inapplicable(kind, name)) {
            outcomes.push(Outcome::Measured(found, None));
            continue;
        }
        let found = match (name.as_str(), kind) {
            (UNIT_DEVICES, None) => alone(unit_devices(&held)),
            (UNIT_DEVICES, Some(kind)) => alone(Ok(passives::unit_devices(kind, &held))),
            (GATE_DIRECTION, _) => alone(gate_direction(&held, words)),
            (DISTANCE, _) => alone(distance_rule(&held, words)),
            (SAME_WELL, _) => alone(Ok(same_well(&held, words))),
            (SAME_CONTACTS, None) => with(Ok(same_contact_positions(&held, measured))),
            (CURRENT_DIRECTION, None) => alone(Ok(current_direction(&held))),
            (CURRENT_DIRECTION, Some(_)) => alone(Ok(passives::current_direction(&held))),
            (INTERDIGITATION_RULE, _) => alone(interdigitation(&held)),
            (DUMMIES, None) => alone(dummies(&held, measured)),
            (DUMMIES, Some(kind)) => alone(Ok(passives::dummies(kind, &held, measured))),
            (SAME_DIFFUSION_LENGTHS, None) => alone(diffusion_lengths(&held)),
            (SAME_METAL, _) => with(same_metal(measured, &held, &metal, words, &layers)),
            (NO_MIM, _) => with(no_mim(measured, &held, &metal, words)),
            (NON_MINIMUM, _) => match sizes {
                Some(sizes) => alone(non_minimum(&held, devices, sizes)),
                None => Err(Raised::Assertion),
            },
            (COMMON_CENTROID, _) => alone(common_centroid(&held)),
            (DISPERSION_RULE, _) => alone(dispersion(&held)),
            (COMPACTNESS, _) => with(compactness(path, &held, &allowed, measured)),
            (SAME_WELL_EDGES, None) => alone(well_edges(&held)),
            (NO_UNRELATED, _) => conductors_at(&held, measured)
                .and_then(|at| with(unrelated_conductors(&held, &at, words, measured))),
            (SAME_WIRING, _) => Ok(Outcome::Wiring),
            // The Python's passives measured no rule of a channel, nor
            // any that isn't a rule: `out[rule]` raised.
            _ => Err(Raised::Rule(name.clone())),
        };
        match found {
            Ok(outcome) => outcomes.push(outcome),
            Err(error) => {
                return Measures {
                    outcomes,
                    failed: failed(false, error),
                };
            }
        }
    }
    Measures {
        outcomes,
        failed: None,
    }
}

#[cfg(test)]
#[path = "matching_measures_tests.rs"]
mod tests;
