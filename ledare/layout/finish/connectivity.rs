// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Checks that a layout's shapes connect as their nets say, of
//! connectivity.py, which calls them through ledare.layout._core for
//! `Layout.finish` (proposals/done/layout_in_rust.md, step 3).
//!
//! Every shape on a conductor belongs to a net. Shapes on one layer that
//! touch are connected, and a cut (contact or via) connects the conductors
//! it overlaps. `check` finds shorts (connected shapes of different nets)
//! and opens (a net in pieces), with the nets' names and where they are,
//! before DRC and LVS run. It knows nothing of devices: on diffusion, a
//! shape without a net is a transistor's channel, and connects nothing.
//! Taps tie the n-well they are in, or the substrate, to their net, so each
//! n-well and the substrate must have taps of one net; `well_nets` gives
//! each n-well the net of its taps, which `Layout.finish` puts on it.
//! `floating` finds the floating conductors of a cell: the pieces of a net
//! that reach no device's terminal and no pin of the cell, which connect
//! nothing (decisions/signoff.md, "No conductor floats").
//! `notch_sites` finds where one net's metal leaves a notch or a gap
//! narrower than its layer's space, which DRC's space rule finds whatever
//! the nets, and where it meets itself corner to corner under its width or
//! space; `narrow` and `unspaced` find what `finish` doesn't read, of shapes
//! that a drawer made: metal narrower than its layer's least width, and
//! metal nearer another net's than the layout draws two nets' metal apart.
//!
//! The words are connectivity.py's, a rectangle as Python's `str` of a
//! `Rect` writes it. A short names the first pair of its nets' shapes that
//! `check` joins: each conductor, in the shapes' order, with the later
//! conductors of its layer that touch it, and then each cut, in the shapes'
//! order, with the conductors that it overlaps on the layers that it joins,
//! in the rules' order of those layers; on each layer, the candidates near a
//! shape in the shapes' order, ascending, where the Python's index gave them
//! in a set's (its `near`, which states no order), so that the port changes
//! which pair a short can name.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use cut_connections::Index;
use geometry::{Rect, regions};
use spacing::Shape;
use tech::Tech;

/// Layers whose shapes without a net are transistor channels.
const CHANNEL_LAYERS: [&str; 1] = ["diff"];

/// Ledare's n-well, the same on every PDK, which the n-taps in it tie to
/// their net (`well_nets`).
pub const NWELL: &str = "nwell";

/// The layer of the taps that tie a well or the substrate to their net.
const TAP: &str = "tap";

/// The layers that say which well or substrate a tap ties: the n-well, and
/// the implants of n-taps and p-taps.
const WELL_LAYERS: [&str; 3] = [NWELL, "nplus", "pplus"];

/// A short, an open, a stray shape, a floating piece of a net, a notch, a
/// narrow shape or two nets' shapes too near, described for a person: its
/// kind, "short", "open", "shape", "floating", "notch", "narrow" or
/// "unspaced", and its words; and of an open, the net in pieces, exactly as
/// its shapes name it, "" of every other kind, which a drawing's `finish`
/// reads where it adds to an open's words (draw's finishing_checks.rs), so
/// that it never reads a net back out of the words.
///
/// Mirrored: `ledare.layout.connectivity.Problem`, of its kind and its
/// words, which are what Python reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: &'static str,
    pub message: String,
    pub net: String,
}

fn problem(kind: &'static str, message: String) -> Problem {
    Problem {
        kind,
        message,
        net: String::new(),
    }
}

/// A shape where a problem names it: its layer and rectangle.
fn place(shape: &Shape) -> String {
    format!("{} {}", shape.layer, shape.rect)
}

/// A pin of a cell placed in the cell that `floating` checks, where it is
/// there: instance `instance`'s ("X1", or "X1/X2" a level down) of its port
/// `port`, its net named as the checked cell names it, on its layer;
/// `elsewhere` if the placed cell was drawn elsewhere, which stands for
/// what that cell holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacedPin<'a> {
    pub instance: &'a str,
    pub port: &'a str,
    pub pin: Shape<'a>,
    pub elsewhere: bool,
}

#[cfg(test)]
thread_local! {
    /// The probes that `first_time` made on this thread, which the tests
    /// count to hold the deduplication to one probe of a set per key.
    static PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether `key` is new to `seen`, which then holds it: one probe of a set,
/// as the Python's dicts' `setdefault` was, where a scan of the keys so far
/// made a net's pieces quadratic (commit a4f1eeaed). Every deduplication of
/// `check`'s goes through it, which the tests count.
fn first_time<K: Hash + Eq>(seen: &mut HashSet<K>, key: K) -> bool {
    #[cfg(test)]
    PROBES.with(|probes| probes.set(probes.get() + 1));
    seen.insert(key)
}

/// Disjoint sets of the integers from 0, each represented by its least
/// member, whatever the order of the unions (the old indexing.py's `Sets`).
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(count: usize) -> Sets {
        Sets {
            parent: (0..count).collect(),
        }
    }

    fn find(&mut self, i: usize) -> usize {
        let mut root = i;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        let mut at = i;
        while self.parent[at] != root {
            let next = self.parent[at];
            self.parent[at] = root;
            at = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// Each layer's shapes of `shapes`, by an index of the caller's, to find
/// those near a place in their order (the old indexing.py's `Index`, by layer).
struct Layers<'a> {
    by_layer: HashMap<&'a str, (Vec<usize>, Index)>,
}

impl<'a> Layers<'a> {
    fn new(shapes: &[Shape<'a>]) -> Layers<'a> {
        let mut grouped: HashMap<&'a str, (Vec<usize>, Vec<Rect>)> = HashMap::new();
        for (i, shape) in shapes.iter().enumerate() {
            let (indices, rects) = grouped.entry(shape.layer).or_default();
            indices.push(i);
            rects.push(shape.rect);
        }
        Layers {
            by_layer: grouped
                .into_iter()
                .map(|(layer, (indices, rects))| (layer, (indices, Index::new(&rects))))
                .collect(),
        }
    }

    /// The shapes of `layer` that share a square of the grid with `rect`,
    /// by the caller's index, ascending.
    fn near(&self, layer: &str, rect: &Rect) -> Vec<usize> {
        match self.by_layer.get(layer) {
            Some((indices, index)) => index.near(rect).into_iter().map(|k| indices[k]).collect(),
            None => Vec::new(),
        }
    }
}

/// Connects touching conductors on each layer (in ascending index order) and
/// each cut with every conductor it overlaps on the layers that `tech.connects`
/// says the cut joins, invoking `on_join(i, j)` before each union and
/// `on_cut(cut, joined_layers)` after each cut. Conductors are indexed
/// `0..conductors.len()` and cuts `conductors.len()..`.
fn connect_shapes<'a>(
    conductors: &[Shape<'a>],
    cuts: &[Shape<'a>],
    tech: &Tech,
    mut on_join: impl FnMut(usize, usize),
    mut on_cut: impl FnMut(&Shape<'a>, BTreeSet<&str>),
) -> Result<(Sets, Layers<'a>), tech::Error> {
    let mut sets = Sets::new(conductors.len() + cuts.len());
    let layers = Layers::new(conductors);
    for (i, shape) in conductors.iter().enumerate() {
        for j in layers.near(shape.layer, &shape.rect) {
            if j > i && shape.rect.touches(&conductors[j].rect) {
                on_join(i, j);
                sets.union(i, j);
            }
        }
    }
    for (k, cut) in cuts.iter().enumerate() {
        let i = conductors.len() + k;
        let mut joined: BTreeSet<&str> = BTreeSet::new();
        for layer in tech.connects(cut.layer)? {
            for j in layers.near(layer, &cut.rect) {
                if cut.rect.overlaps(&conductors[j].rect) {
                    on_join(i, j);
                    sets.union(i, j);
                    joined.insert(layer);
                }
            }
        }
        on_cut(cut, joined);
    }
    Ok((sets, layers))
}

/// Electrical components of a set of conductors and cuts, built with the same
/// per-layer spatial index and touching/overlapping rules as [`check`].
///
/// Conductors are indexed `0..conductors.len()` and cuts `conductors.len()..`.
pub struct Components<'a> {
    roots: Vec<usize>,
    conductors: Vec<Shape<'a>>,
    layers: Layers<'a>,
}

impl Components<'_> {
    /// Component root (least member index) of conductor or cut `index`.
    pub fn root(&self, index: usize) -> usize {
        self.roots[index]
    }

    /// Component roots of every conductor on `layer` whose rectangle overlaps
    /// `rect`.
    pub fn roots_overlapping(&self, layer: &str, rect: &Rect) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        for j in self.layers.near(layer, rect) {
            if rect.overlaps(&self.conductors[j].rect) {
                found.insert(self.roots[j]);
            }
        }
        found
    }
}

/// Computes the electrical components of `conductors` and `cuts` under `tech`.
pub fn components<'a>(
    conductors: &[Shape<'a>],
    cuts: &[Shape<'a>],
    tech: &Tech,
) -> Result<Components<'a>, tech::Error> {
    let (mut sets, layers) = connect_shapes(conductors, cuts, tech, |_, _| {}, |_, _| {})?;
    let roots = (0..conductors.len() + cuts.len())
        .map(|i| sets.find(i))
        .collect();
    Ok(Components {
        roots,
        conductors: conductors.to_vec(),
        layers,
    })
}

/// The shorts, opens and unconnected cuts among `shapes`. A net in pieces
/// is no open where each piece overlaps a pin of the net among `exports`
/// on a shape of its own net and layer: a subcell's own drawing's pins,
/// which its placer joins, whose own connectivity is strict. A short names
/// the first pair of its nets' shapes joined: the conductors first, then
/// the cuts, each layer's candidates ascending (the crate's doc). An error
/// of the rules' where a cut's layer connects nothing that they name.
pub fn check(
    shapes: &[Shape],
    tech: &Tech,
    exports: &[Shape],
) -> Result<Vec<Problem>, tech::Error> {
    let mut conductors: Vec<Shape> = Vec::new();
    let mut cuts: Vec<Shape> = Vec::new();
    let mut problems = Vec::new();
    let mut wells: HashMap<&str, Vec<Rect>> = HashMap::new();
    for shape in shapes {
        if WELL_LAYERS.contains(&shape.layer) {
            wells.entry(shape.layer).or_default().push(shape.rect);
        }
        let cut = tech.is_cut(shape.layer);
        if !cut && !tech.is_conductor(shape.layer) {
            continue;
        }
        if shape.net.is_empty() {
            if !CHANNEL_LAYERS.contains(&shape.layer) {
                problems.push(problem("shape", format!("{} has no net", place(shape))));
            }
            continue;
        }
        if cut {
            cuts.push(*shape);
        } else {
            conductors.push(*shape);
        }
    }
    let everything: Vec<Shape> = conductors.iter().chain(&cuts).copied().collect();
    // The first pair of touching shapes of different nets, for each pair
    // of nets: where a short is.
    let mut contacts: HashMap<(&str, &str), (Shape, Shape)> = HashMap::new();
    let (mut sets, _) = connect_shapes(
        &conductors,
        &cuts,
        tech,
        |i, j| {
            let (a, b) = (everything[i], everything[j]);
            if a.net != b.net {
                let pair = if a.net < b.net {
                    (a.net, b.net)
                } else {
                    (b.net, a.net)
                };
                contacts.entry(pair).or_insert((a, b));
            }
        },
        |cut, joined| {
            if joined.len() < 2 {
                let joins = if joined.is_empty() {
                    "nothing".to_owned()
                } else {
                    joined.into_iter().collect::<Vec<_>>().join(", ")
                };
                problems.push(problem(
                    "shape",
                    format!(
                        "{} ({}) joins {joins}, not two conductors",
                        place(cut),
                        cut.net
                    ),
                ));
            }
        },
    )?;
    // Nets by component and components by net, each in the order of its
    // first shape; and the components that reach an export of their net.
    // A net's pieces in the order of their first shapes, each once, by its
    // net and root, as the Python's dict of each net's roots kept them.
    let mut roots: Vec<usize> = Vec::new();
    let mut nets_of: HashMap<usize, BTreeSet<&str>> = HashMap::new();
    let mut pieces: BTreeMap<&str, Vec<(usize, Shape)>> = BTreeMap::new();
    let mut pieced: HashSet<(&str, usize)> = HashSet::new();
    let mut exported: HashSet<usize> = HashSet::new();
    for (i, shape) in everything.iter().enumerate() {
        let root = sets.find(i);
        nets_of
            .entry(root)
            .or_insert_with(|| {
                roots.push(root);
                BTreeSet::new()
            })
            .insert(shape.net);
        if first_time(&mut pieced, (shape.net, root)) {
            pieces.entry(shape.net).or_default().push((root, *shape));
        }
        if exports.iter().any(|pin| {
            pin.net == shape.net && pin.layer == shape.layer && pin.rect.overlaps(&shape.rect)
        }) {
            exported.insert(root);
        }
    }
    let mut reported: HashSet<(&str, &str)> = HashSet::new();
    for root in &roots {
        let nets = &nets_of[root];
        if nets.len() < 2 {
            continue;
        }
        let ordered: Vec<&str> = nets.iter().copied().collect();
        let pairs = || {
            ordered
                .iter()
                .enumerate()
                .flat_map(|(k, &a)| ordered[k + 1..].iter().map(move |&b| (a, b)))
        };
        for (a, b) in pairs() {
            if let Some((x, y)) = contacts.get(&(a, b))
                && reported.insert((a, b))
            {
                problems.push(problem(
                    "short",
                    format!(
                        "{a} and {b} are shorted: {} ({}) touches {} ({})",
                        place(x),
                        x.net,
                        place(y),
                        y.net
                    ),
                ));
            }
        }
        if !pairs().any(|pair| reported.contains(&pair)) {
            problems.push(problem(
                "short",
                format!("{} are shorted together", ordered.join(", ")),
            ));
        }
    }
    for (net, parts) in &pieces {
        if parts.len() > 1 && !parts.iter().all(|(root, _)| exported.contains(root)) {
            let examples = parts
                .iter()
                .take(4)
                .map(|(_, shape)| place(shape))
                .collect::<Vec<_>>()
                .join("; ");
            problems.push(Problem {
                kind: "open",
                message: format!(
                    "{net} is in {} unconnected pieces, e.g. at {examples}",
                    parts.len()
                ),
                net: net.to_string(),
            });
        }
    }
    problems.extend(ties(&conductors, &wells));
    Ok(problems)
}

/// What ties each n-well and the substrate to a net: an n-tap ties the
/// n-well it is in to its net, and a p-tap outside n-wells the substrate
/// (Ledare draws no isolated p-wells). Of `taps`, those of the tap layer;
/// `wells` are the shapes of `WELL_LAYERS`, by layer. Gives the n-wells,
/// the region of touching n-wells that each is in, by the region's first
/// n-well, and the first tap of each net in each region, by the region's
/// first n-well, None for the substrate, regions in that order.
#[allow(clippy::type_complexity)]
fn tied<'a>(
    taps: &[Shape<'a>],
    wells: &HashMap<&str, Vec<Rect>>,
) -> (
    Vec<Rect>,
    Vec<usize>,
    BTreeMap<Option<usize>, Vec<(&'a str, Shape<'a>)>>,
) {
    let nwells: Vec<Rect> = wells.get(NWELL).cloned().unwrap_or_default();
    let mut region = vec![0; nwells.len()];
    for group in regions(&nwells) {
        for &i in &group {
            region[i] = group[0];
        }
    }
    let mut found: BTreeMap<Option<usize>, Vec<(&str, Shape)>> = BTreeMap::new();
    // Each region's nets, each once, keyed, as the Python's dict kept them.
    let mut tying: HashSet<(Option<usize>, &str)> = HashSet::new();
    for tap in taps.iter().filter(|tap| tap.layer == TAP) {
        let inside = nwells.iter().position(|well| well.overlaps(&tap.rect));
        let implant = if inside.is_some() { "nplus" } else { "pplus" };
        let implanted = wells
            .get(implant)
            .is_some_and(|rects| rects.iter().any(|r| r.overlaps(&tap.rect)));
        if implanted {
            let well = inside.map(|i| region[i]);
            if first_time(&mut tying, (well, tap.net)) {
                found.entry(well).or_default().push((tap.net, *tap));
            }
        }
    }
    (nwells, region, found)
}

/// Shorts through n-wells and the substrate: taps of two nets in one of
/// them short the nets (`tied`), the substrate's first.
fn ties(conductors: &[Shape], wells: &HashMap<&str, Vec<Rect>>) -> Vec<Problem> {
    let (nwells, _, taps) = tied(conductors, wells);
    let mut problems = Vec::new();
    for (well, first) in &taps {
        if first.len() < 2 {
            continue;
        }
        let mut nets: Vec<(&str, Shape)> = first.clone();
        nets.sort_by(|a, b| a.0.cmp(b.0));
        let names: Vec<&str> = nets.iter().map(|(net, _)| *net).collect();
        let place_of = match well {
            None => "the substrate".to_owned(),
            Some(i) => format!("the n-well at {}", nwells[*i]),
        };
        let examples = nets
            .iter()
            .take(4)
            .map(|(net, shape)| format!("{} ({net})", place(shape)))
            .collect::<Vec<_>>()
            .join("; ");
        let (last, others) = names.split_last().expect("two nets at least");
        problems.push(problem(
            "short",
            format!(
                "{} and {last} are shorted through {place_of}, which taps tie to each: {examples}",
                others.join(", ")
            ),
        ));
    }
    problems
}

/// The net of each n-well of `shapes` that one net's taps tie, by the
/// index of its shape among `shapes`, in their order: that of the n-taps
/// in its region, the n-wells that touch it in turn, as `check` ties them
/// (`tied`). None where no tap ties it, or where taps of two nets do,
/// which `check` finds a short.
pub fn well_nets<'a>(shapes: &[Shape<'a>]) -> Vec<(usize, &'a str)> {
    let mut wells: HashMap<&str, Vec<Rect>> = HashMap::new();
    let mut nwell_shapes = Vec::new();
    let mut taps = Vec::new();
    for (i, shape) in shapes.iter().enumerate() {
        if WELL_LAYERS.contains(&shape.layer) {
            wells.entry(shape.layer).or_default().push(shape.rect);
            if shape.layer == NWELL {
                nwell_shapes.push(i);
            }
        } else if shape.layer == TAP && !shape.net.is_empty() {
            taps.push(*shape);
        }
    }
    let (_, region, tied) = tied(&taps, &wells);
    nwell_shapes
        .iter()
        .enumerate()
        .filter_map(|(k, &shape)| match tied.get(&Some(region[k])) {
            Some(nets) if nets.len() == 1 => Some((shape, nets[0].0)),
            _ => None,
        })
        .collect()
}

/// Classification of a netted conductor shape that acts as a device terminal.
///
/// This classification mirrors the device-terminal portion of [`floating`] and
/// intentionally excludes pin-overlap fallback so drawing provenance and
/// connectivity checks agree on device terminals without misclassifying
/// pin-covered routing metal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceTerminalKind {
    Diff,
    Tap,
    Gate,
    ResistorHead,
    CapacitorTopPlate,
    CapacitorBottomPlate,
}

impl DeviceTerminalKind {
    /// Short stable label describing this terminal kind.
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceTerminalKind::Diff => "diff",
            DeviceTerminalKind::Tap => "tap",
            DeviceTerminalKind::Gate => "gate",
            DeviceTerminalKind::ResistorHead => "resistor_head",
            DeviceTerminalKind::CapacitorTopPlate => "capacitor_top_plate",
            DeviceTerminalKind::CapacitorBottomPlate => "capacitor_bottom_plate",
        }
    }
}

/// Spatial matcher recognizing netted conductor shapes that act as device
/// terminals: diffusion (`diff`), taps (`tap`), poly gates overlapping a
/// netless channel (`CHANNEL_LAYERS`), resistor heads touching resistor
/// bodies, and capacitor top/bottom plates overlapping their counterpart
/// plates.
///
/// Strictly excludes pin-overlap fallback: a routing conductor overlapped by
/// a pin is not a device terminal.
pub struct DeviceTerminalMatcher {
    heads: HashSet<String>,
    bodies: Vec<String>,
    under: HashMap<String, Vec<String>>,
    over: HashMap<String, Vec<String>>,
    mark_rects: Vec<Rect>,
    marked: HashMap<String, (Vec<usize>, Index)>,
}

impl DeviceTerminalMatcher {
    /// Indexes the terminal marker shapes from `shapes` using the device layer
    /// rules in `tech`: netless transistor channels, resistor bodies, and
    /// netted capacitor top/bottom plate conductors.
    pub fn new(shapes: &[Shape<'_>], tech: &Tech) -> Self {
        let layout = &tech.pdk().layout;
        let heads: HashSet<String> = layout.resistors.iter().map(|r| r.head.clone()).collect();
        let bodies: Vec<String> = layout
            .resistors
            .iter()
            .map(|r| r.body.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut under: HashMap<String, Vec<String>> = HashMap::new();
        let mut over: HashMap<String, Vec<String>> = HashMap::new();
        for c in &layout.capacitors {
            let bottoms = under.entry(c.plate.clone()).or_default();
            if !bottoms.contains(&c.bottom) {
                bottoms.push(c.bottom.clone());
            }
            let plates = over.entry(c.bottom.clone()).or_default();
            if !plates.contains(&c.plate) {
                plates.push(c.plate.clone());
            }
        }
        let mut mark_rects: Vec<Rect> = Vec::new();
        let mut grouped: HashMap<String, Vec<(usize, Rect)>> = HashMap::new();
        let mut push_mark = |layer: &str, rect: Rect| {
            let idx = mark_rects.len();
            mark_rects.push(rect);
            grouped
                .entry(layer.to_string())
                .or_default()
                .push((idx, rect));
        };
        for shape in shapes {
            let channel = CHANNEL_LAYERS.contains(&shape.layer) && shape.net.is_empty();
            if bodies.iter().any(|b| b == shape.layer) || channel {
                push_mark(shape.layer, shape.rect);
            }
            if shape.net.is_empty() {
                continue;
            }
            if !tech.is_cut(shape.layer)
                && tech.is_conductor(shape.layer)
                && (under.contains_key(shape.layer) || over.contains_key(shape.layer))
            {
                push_mark(shape.layer, shape.rect);
            }
        }
        let marked: HashMap<String, (Vec<usize>, Index)> = grouped
            .into_iter()
            .map(|(layer, items)| {
                let (indices, rects): (Vec<usize>, Vec<Rect>) = items.into_iter().unzip();
                (layer, (indices, Index::new(&rects)))
            })
            .collect();
        DeviceTerminalMatcher {
            heads,
            bodies,
            under,
            over,
            mark_rects,
            marked,
        }
    }

    fn near_any(&self, layers: &[&str], rect: &Rect, hit: fn(&Rect, &Rect) -> bool) -> bool {
        layers.iter().any(|layer| {
            self.marked.get(*layer).is_some_and(|(indices, index)| {
                index
                    .near(rect)
                    .into_iter()
                    .any(|i| hit(rect, &self.mark_rects[indices[i]]))
            })
        })
    }

    fn near_any_owned(
        &self,
        layers: &[String],
        rect: &Rect,
        hit: fn(&Rect, &Rect) -> bool,
    ) -> bool {
        layers.iter().any(|layer| {
            self.marked
                .get(layer.as_str())
                .is_some_and(|(indices, index)| {
                    index
                        .near(rect)
                        .into_iter()
                        .any(|i| hit(rect, &self.mark_rects[indices[i]]))
                })
        })
    }

    /// Classifies a netted conductor shape `(layer, rect)` as a device
    /// terminal, returning `None` for non-terminal shapes (including routing
    /// metal overlapped by a pin).
    pub fn terminal_kind(&self, layer: &str, rect: &Rect) -> Option<DeviceTerminalKind> {
        let overlaps = |a: &Rect, b: &Rect| a.overlaps(b);
        let touches = |a: &Rect, b: &Rect| a.touches(b);
        if layer == "diff" {
            return Some(DeviceTerminalKind::Diff);
        }
        if layer == "tap" {
            return Some(DeviceTerminalKind::Tap);
        }
        if layer == "poly" && self.near_any(&CHANNEL_LAYERS, rect, overlaps) {
            return Some(DeviceTerminalKind::Gate);
        }
        if self.heads.contains(layer) && self.near_any_owned(&self.bodies, rect, touches) {
            return Some(DeviceTerminalKind::ResistorHead);
        }
        if let Some(bottoms) = self.under.get(layer)
            && self.near_any_owned(bottoms, rect, overlaps)
        {
            return Some(DeviceTerminalKind::CapacitorTopPlate);
        }
        if let Some(plates) = self.over.get(layer)
            && self.near_any_owned(plates, rect, overlaps)
        {
            return Some(DeviceTerminalKind::CapacitorBottomPlate);
        }
        None
    }

    /// Returns whether a netted conductor shape `(layer, rect)` is a device
    /// terminal (strictly excluding pin-overlap fallback).
    pub fn is_device_terminal(&self, layer: &str, rect: &Rect) -> bool {
        self.terminal_kind(layer, rect).is_some()
    }
}

/// The floating conductors among `shapes`, those of a cell whose pins are
/// `pins`: each piece of a net's shapes, as `check` joins them but within
/// the net, that reaches no device's terminal and no pin. A terminal is a
/// gate (poly over a channel), a source or drain (diffusion with a net), a
/// tap, a resistor's head (its layer touching the resistor's body) or a
/// capacitor's plate (its top plate over metal of its bottom plate's
/// layer, or that metal under it); a pin reaches the shapes of its net on
/// its layer that it overlaps. Of the pins of the cells placed in it,
/// `placed`, those of cells drawn elsewhere end a piece, as they stand for
/// what those cells hold; the others don't, but a problem names those that
/// a floating piece holds. The problems by their words; an error of the
/// rules' where a cut's layer connects nothing that they name.
pub fn floating(
    shapes: &[Shape],
    tech: &Tech,
    pins: &[Shape],
    placed: &[PlacedPin],
) -> Result<Vec<Problem>, tech::Error> {
    let matcher = DeviceTerminalMatcher::new(shapes, tech);
    let mut conductors: Vec<Shape> = Vec::new();
    let mut cuts: Vec<Shape> = Vec::new();
    for shape in shapes {
        if shape.net.is_empty() {
            continue;
        }
        if tech.is_cut(shape.layer) {
            cuts.push(*shape);
        } else if tech.is_conductor(shape.layer) {
            conductors.push(*shape);
        }
    }
    let mut pinned: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    for pin in pins {
        pinned
            .entry((pin.net, pin.layer))
            .or_default()
            .push(pin.rect);
    }
    let mut named: HashMap<(&str, &str), Vec<&PlacedPin>> = HashMap::new();
    for placed_pin in placed {
        let pin = &placed_pin.pin;
        if placed_pin.elsewhere {
            pinned
                .entry((pin.net, pin.layer))
                .or_default()
                .push(pin.rect);
        } else {
            named
                .entry((pin.net, pin.layer))
                .or_default()
                .push(placed_pin);
        }
    }
    let pinned_overlap = |shape: &Shape| -> bool {
        pinned
            .get(&(shape.net, shape.layer))
            .is_some_and(|rects| rects.iter().any(|p| shape.rect.overlaps(p)))
    };
    let terminal = |shape: &Shape| -> bool {
        matcher.is_device_terminal(shape.layer, &shape.rect) || pinned_overlap(shape)
    };
    let everything: Vec<Shape> = conductors.iter().chain(&cuts).copied().collect();
    let mut sets = Sets::new(everything.len());
    let layers = Layers::new(&conductors);
    for (i, shape) in conductors.iter().enumerate() {
        for j in layers.near(shape.layer, &shape.rect) {
            let other = &conductors[j];
            if j > i && other.net == shape.net && shape.rect.touches(&other.rect) {
                sets.union(i, j);
            }
        }
    }
    for (k, cut) in cuts.iter().enumerate() {
        for layer in tech.connects(cut.layer)? {
            for j in layers.near(layer, &cut.rect) {
                let other = &conductors[j];
                if other.net == cut.net && cut.rect.overlaps(&other.rect) {
                    sets.union(conductors.len() + k, j);
                }
            }
        }
    }
    let mut roots: Vec<usize> = Vec::new();
    let mut pieces: HashMap<usize, Vec<Shape>> = HashMap::new();
    let mut reached: HashSet<usize> = HashSet::new();
    for (i, shape) in everything.iter().enumerate() {
        let root = sets.find(i);
        pieces
            .entry(root)
            .or_insert_with(|| {
                roots.push(root);
                Vec::new()
            })
            .push(*shape);
        if i < conductors.len() && terminal(shape) {
            reached.insert(root);
        }
    }
    let mut problems = Vec::new();
    for root in &roots {
        if reached.contains(root) {
            continue;
        }
        let piece = &pieces[root];
        let first = &piece[0];
        let net = first.net;
        let place_of = if piece.len() == 1 {
            format!("{} reaches", place(first))
        } else {
            let on: BTreeSet<&str> = piece.iter().map(|s| s.layer).collect();
            let on: Vec<&str> = on.into_iter().collect();
            let (last, others) = on.split_last().expect("a piece has shapes");
            let layers = if others.is_empty() {
                (*last).to_owned()
            } else {
                format!("{} and {last}", others.join(", "))
            };
            let bounds = Rect::bounding(piece.iter().map(|s| s.rect)).expect("a piece has shapes");
            format!(
                "{} shapes on {layers} within {bounds}, e.g. {}, reach",
                piece.len(),
                place(first)
            )
        };
        let children: BTreeSet<(&str, &str)> = piece
            .iter()
            .flat_map(|s| {
                named
                    .get(&(s.net, s.layer))
                    .into_iter()
                    .flatten()
                    .filter(|p| s.rect.overlaps(&p.pin.rect))
                    .map(|p| (p.instance, p.port))
            })
            .collect();
        let held: String = children
            .iter()
            .map(|(instance, port)| {
                format!(
                    "; it holds {instance}'s pin of {port}, which reaches nothing in \
                     {instance} and so ends no piece here: connect {net} to a terminal, or \
                     delete the pin"
                )
            })
            .collect();
        problems.push(problem(
            "floating",
            format!(
                "a piece of net {net} floats: {place_of} no gate, diffusion, tap, resistor \
                 head, capacitor plate or pin{held}"
            ),
        ));
    }
    problems.sort_by(|a, b| a.message.cmp(&b.message));
    Ok(problems)
}

/// A question of the caller's about a layer and a net: whether `among`
/// holds them (`notch_sites`), its error `E`.
pub type Among<'q, E> = &'q mut dyn FnMut(&str, &str) -> Result<bool, E>;

/// A question of the caller's about two nets on a layer: whether they may
/// stand at the least space there (`unspaced`), its error `E`.
pub type Least<'q, E> = &'q mut dyn FnMut(&str, &str, &str) -> Result<bool, E>;

/// Why a facing-gap check stopped, as connectivity.py raised it.
#[derive(Debug)]
pub enum Refusal<E> {
    /// An error of the rules', the `Tech`'s.
    Rules(tech::Error),
    /// A shape's rectangle grown by its layer's space past 64 bits, as
    /// Python's `Rect.grown` refused it.
    Grown,
    /// A shape's rectangle grown empty, as Python's `Rect.grown` refused
    /// it.
    Emptied(geometry::Empty),
    /// An edge past 64 bits of a rectangle that the check makes, the
    /// edge's value, as Python's `Rect` refused it.
    Edge(i128),
    /// KLayout's refusal, a TypeError's words, of a rectangle's side or a
    /// distance where the corners are read (`cornered`): KLayout read them
    /// before the crate `cornered` did.
    KLayout(String),
    /// The error of a question of the caller's (`among`, `least`).
    Asked(E),
}

impl<E> From<tech::Error> for Refusal<E> {
    fn from(error: tech::Error) -> Refusal<E> {
        Refusal::Rules(error)
    }
}

/// `nm` in um, as Python's `/ 1000` and `:g` write it.
fn um(nm: i128) -> String {
    python_format::format_g(python_format::true_divide_wide(nm, 1000))
}

/// A point in um, as connectivity.py's `_um` writes it.
fn um_point(point: (i64, i64)) -> String {
    format!("{}, {}", um(point.0.into()), um(point.1.into()))
}

/// A notch, a gap or a corner meeting that `notch_sites` finds: the
/// problem, its layer and net, and where it is, the two shapes that face
/// each other across a gap, by their indices in the shapes given, or the
/// two corners at which the net's merged metal meets itself, the same
/// point where it touches itself at a corner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotchSite<'a> {
    pub problem: Problem,
    pub layer: &'a str,
    pub net: &'a str,
    pub shapes: Option<(usize, usize)>,
    pub points: Option<((i64, i64), (i64, i64))>,
}

/// Whether `rects`, which `index` holds by their places, cover `region`
/// (the old connectivity.py's `_drawn`).
fn drawn(rects: &[Rect], index: &Index, region: &Rect) -> bool {
    let near = index.near(region);
    let found: Result<bool, std::convert::Infallible> = geometry::covered(
        region,
        near.into_iter()
            .map(|k| rects[k])
            .filter(|r| r.overlaps(region))
            .map(Ok),
    );
    found.unwrap_or_else(|never| match never {})
}

/// What KLayout refused of the corners' arguments, where the Python's
/// `cornered` gave them to it, in its words and order: each rectangle's
/// sides, as `Box(left, bottom, right, top)` takes them in 32 bits, then
/// the width and then the space, as `width_check` and `space_check` take
/// them, unsigned, in 32 bits, an int modulo 2^64 (core_extension.rs's
/// `cornered`, of any Python value).
fn klayout_refusal(rects: &[Rect], width: i64, space: i64) -> Option<String> {
    for r in rects {
        for (number, (name, side)) in [
            ("left", r.x0),
            ("bottom", r.y0),
            ("right", r.x1),
            ("top", r.y1),
        ]
        .into_iter()
        .enumerate()
        {
            if i32::try_from(side).is_err() {
                let (bound, limit) = if side < 0 {
                    ("min", i32::MIN)
                } else {
                    ("max", i32::MAX)
                };
                return Some(format!(
                    "Value out of range: {side}, {bound} value is {limit} for argument #{} \
                     ('{name}') in Box.__init__",
                    number + 1
                ));
            }
        }
    }
    for (value, check) in [(width, "width_check"), (space, "space_check")] {
        // An int modulo 2^64, as C reads it.
        let read = value as u64;
        if read > u64::from(u32::MAX) {
            return Some(format!(
                "Value out of range: {read}, max value is {} for argument #1 ('d') in \
                 Region.{check}",
                u32::MAX
            ));
        }
    }
    None
}

/// The notches and gaps that one net's metal leaves narrower than its
/// layer's space, on the conductors that cuts join above diffusion and
/// poly (`Tech::conductors`), in their order: two shapes of one net there
/// that face each other along x or along y across a gap under the space,
/// within a common extent across it that what is drawn on the layer
/// doesn't all cover, by the first's order and then the second's; and,
/// after each layer's gaps, by net in their order, where one net's merged
/// metal meets itself corner to corner nearer than the space outside it
/// or the least width inside it (`cornered`). Of the nets that `among`
/// keeps, where given, each asked by its layer and net as each of its
/// shapes is met (the old connectivity.py's `notch_sites`).
pub fn notch_sites<'a, E>(
    shapes: &[Shape<'a>],
    tech: &Tech,
    mut among: Option<Among<'_, E>>,
) -> Result<Vec<NotchSite<'a>>, Refusal<E>> {
    let conductors = tech.conductors();
    let mut by_layer: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, shape) in shapes.iter().enumerate() {
        if conductors.contains(&shape.layer) {
            by_layer.entry(shape.layer).or_default().push(k);
        }
    }
    let mut sites = Vec::new();
    for layer in &conductors {
        let rule = tech.layer(layer)?;
        let space = rule.min_space_nm;
        let Some(on) = by_layer.get(layer) else {
            continue;
        };
        if space == 0 {
            continue;
        }
        let rects: Vec<Rect> = on.iter().map(|&k| shapes[k].rect).collect();
        let index = Index::new(&rects);
        let width = rule.min_width_nm;
        let mut nets: BTreeMap<&'a str, Vec<Rect>> = BTreeMap::new();
        for (i, &k) in on.iter().enumerate() {
            let a = &shapes[k];
            if a.net.is_empty() {
                continue;
            }
            if let Some(asked) = among.as_mut()
                && !asked(layer, a.net).map_err(Refusal::Asked)?
            {
                continue;
            }
            nets.entry(a.net).or_default().push(a.rect);
            let grown = match a.rect.checked_grown(space, space) {
                None => return Err(Refusal::Grown),
                Some(Err(empty)) => return Err(Refusal::Emptied(empty)),
                Some(Ok(grown)) => grown,
            };
            for j in index.near(&grown) {
                let b = &shapes[on[j]];
                if j <= i || b.net != a.net {
                    continue;
                }
                let Some(found) = a.rect.facing_gap(&b.rect, space) else {
                    continue;
                };
                if drawn(&rects, &index, &found.strip) {
                    continue;
                }
                sites.push(NotchSite {
                    problem: problem(
                        "notch",
                        format!(
                            "{} leaves a gap narrower than {layer}'s space, {} um: {} and {} face \
                             each other {} um apart, and the metal between them, {}, isn't all \
                             drawn, which DRC finds as a notch or a space",
                            a.net,
                            um(space.into()),
                            place(a),
                            place(b),
                            um(found.gap.into()),
                            found.strip
                        ),
                    ),
                    layer: a.layer,
                    net: a.net,
                    shapes: Some((k, on[j])),
                    points: None,
                });
            }
        }
        let layer = shapes[on[0]].layer;
        for (&net, rects) in &nets {
            if let Some(words) = klayout_refusal(rects, width, space) {
                return Err(Refusal::KLayout(words));
            }
            for meeting in cornered::cornered(rects, width, space) {
                let (rule, least, kind) = match meeting.kind {
                    cornered::Kind::Width => ("least width", width, "width"),
                    cornered::Kind::Space => ("space", space, "space"),
                };
                sites.push(NotchSite {
                    problem: problem(
                        "notch",
                        format!(
                            "{net}'s {layer} meets itself corner to corner {} um apart, under \
                             {layer}'s {rule}, {} um, at ({}) and ({}) um, which DRC finds as a \
                             {kind}",
                            python_format::format_fixed(meeting.distance / 1000.0, 3),
                            um(least.into()),
                            um_point(meeting.first),
                            um_point(meeting.second)
                        ),
                    ),
                    layer,
                    net,
                    shapes: None,
                    points: Some((meeting.first, meeting.second)),
                });
            }
        }
    }
    Ok(sites)
}

/// `r` mirrored about the line x = y, its x and y swapped.
fn flipped(r: &Rect) -> Rect {
    Rect::new(r.y0, r.x0, r.y1, r.x1)
}

/// An edge of a rectangle that a check makes, which must be within the 64
/// bits that a `Rect` holds, as Python's `Rect` refused it past them.
fn edge<E>(value: i128) -> Result<i64, Refusal<E>> {
    i64::try_from(value).map_err(|_| Refusal::Edge(value))
}

/// Whether the union of `metal` holds `r` within a band `least` wide
/// along x, or along y where `along_y`, on every line along it through `r`:
/// on each, the metal covers a stretch at least that long that holds `r`'s
/// (connectivity.py's `_held`).
fn held<E>(r: &Rect, metal: &[Rect], along_y: bool, least: i64) -> Result<bool, Refusal<E>> {
    let (r, metal): (Rect, Vec<Rect>) = if along_y {
        (flipped(r), metal.iter().map(flipped).collect())
    } else {
        (*r, metal.to_vec())
    };
    let reach_x0 = edge(i128::from(r.x1) - i128::from(least))?;
    let reach_x1 = edge(i128::from(r.x0) + i128::from(least))?;
    let reach = Rect::checked(reach_x0, r.y0, reach_x1, r.y1).map_err(Refusal::Emptied)?;
    let near: Vec<Rect> = metal.into_iter().filter(|m| m.overlaps(&reach)).collect();
    let mut xs: BTreeSet<i64> = near
        .iter()
        .flat_map(|m| [m.x0, m.x1])
        .filter(|&e| reach.x0 < e && e < reach.x1)
        .collect();
    xs.extend([reach.x0, reach.x1]);
    let mut ys: BTreeSet<i64> = near
        .iter()
        .flat_map(|m| [m.y0, m.y1])
        .filter(|&e| r.y0 < e && e < r.y1)
        .collect();
    ys.extend([r.y0, r.y1]);
    let (xs, ys): (Vec<i64>, Vec<i64>) = (xs.into_iter().collect(), ys.into_iter().collect());
    // Between two of `ys`, the metal is the same on every line along x, so
    // one stretch holds for all of them; and between two of `xs`, a slab is
    // covered all or not at all.
    for pair in ys.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let full = |x0: i64, x1: i64| {
            let slab = Rect::new(x0, y0, x1, y1);
            let found: Result<bool, std::convert::Infallible> = geometry::covered(
                &slab,
                near.iter().filter(|m| m.overlaps(&slab)).map(|m| Ok(*m)),
            );
            found.unwrap_or_else(|never| match never {})
        };
        let mut left = r.x0;
        for &x in xs.iter().rev().filter(|&&x| x < r.x0) {
            if !full(x, left) {
                break;
            }
            left = x;
        }
        let mut right = r.x1;
        for &x in xs.iter().filter(|&&x| x > r.x1) {
            if !full(right, x) {
                break;
            }
            right = x;
        }
        if i128::from(right) - i128::from(left) < i128::from(least) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The shapes of `shapes` on a conductor (`Tech::conductors`) that stand
/// narrower along x or along y than their layer's least width, where the
/// union of the metal of their net on their layer (`metal`) doesn't hold
/// them within a band of that width along that axis, on every line along
/// it through them (`held`): a width that DRC finds; each shape once, by
/// its first axis so (connectivity.py's `narrow`).
pub fn narrow<E>(
    shapes: &[Shape],
    metal: &[Shape],
    tech: &Tech,
) -> Result<Vec<Problem>, Refusal<E>> {
    let conductors = tech.conductors();
    let mut by: HashMap<(&str, &str), Vec<Rect>> = HashMap::new();
    for shape in metal {
        if conductors.contains(&shape.layer) {
            by.entry((shape.layer, shape.net))
                .or_default()
                .push(shape.rect);
        }
    }
    let mut problems = Vec::new();
    for shape in shapes {
        if !conductors.contains(&shape.layer) {
            continue;
        }
        let least = tech.layer(shape.layer)?.min_width_nm;
        let r = shape.rect;
        let mine = by
            .get(&(shape.layer, shape.net))
            .map_or(&[][..], Vec::as_slice);
        let extents = [
            ("x", i128::from(r.x1) - i128::from(r.x0)),
            ("y", i128::from(r.y1) - i128::from(r.y0)),
        ];
        for (axis, extent) in extents {
            if extent >= i128::from(least) || held(&r, mine, axis == "y", least)? {
                continue;
            }
            problems.push(problem(
                "narrow",
                format!(
                    "{} has {} {} um {}, under {}'s least width, {} um, and the metal of its net \
                     holds it in no band as wide along {axis}, which DRC finds",
                    shape.net,
                    place(shape),
                    um(extent),
                    if axis == "x" { "wide" } else { "tall" },
                    shape.layer,
                    um(least.into())
                ),
            ));
            break;
        }
    }
    Ok(problems)
}

/// The grid's square of `v`, as Python's `//` floors it.
fn square(v: i128) -> i128 {
    v.div_euclid(2000)
}

/// A length's width for the wide metal's rule, which reads an i64: one
/// past 64 bits as the most, wider than any rule's width.
fn wide_width(length: i128) -> i64 {
    i64::try_from(length).unwrap_or(i64::MAX)
}

/// The shapes of `shapes` on a routing conductor (`Tech::conductors`)
/// that stand nearer a shape of another net of `metal`, on their layer,
/// than the layout draws two nets' metal apart: the PDK's least space, or
/// its wide metal's, and on a metal Ledare's relaxed space, where `least`
/// doesn't let the two nets stand at the least there (by the two nets and
/// the layer), measured corner to corner. `least` is asked of each pair
/// that doesn't touch on a layer with a relaxed space, before its distance
/// is measured, in the pairs' order, as the Python asked it.
/// Shapes that touch, a short, are `check`'s. Each pair once, by its first
/// shape of `shapes`, the others near each in their rectangles' order.
/// Each shape is given with its identity, the same for the same Python
/// object, by which a pair is met once (connectivity.py's `unspaced`, its
/// `id`).
pub fn unspaced<'a, E>(
    shapes: &[(usize, Shape<'a>)],
    metal: &[(usize, Shape<'a>)],
    tech: &Tech,
    mut least: Option<Least<'_, E>>,
) -> Result<Vec<Problem>, Refusal<E>> {
    let metals = tech.conductors();
    let mut bins: HashMap<(&str, i128, i128), Vec<usize>> = HashMap::new();
    for (k, (_, shape)) in metal.iter().enumerate() {
        if metals.contains(&shape.layer) && !shape.net.is_empty() {
            let r = shape.rect;
            for i in square(r.x0.into())..=square(r.x1.into()) {
                for j in square(r.y0.into())..=square(r.y1.into()) {
                    bins.entry((shape.layer, i, j)).or_default().push(k);
                }
            }
        }
    }
    let mut problems = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for (id, shape) in shapes {
        let (id, layer, r) = (*id, shape.layer, shape.rect);
        if !metals.contains(&layer) || shape.net.is_empty() {
            continue;
        }
        let relaxed = tech
            .relaxed_space(layer, None, tech::LeastRows::default())?
            .unwrap_or(0);
        let reach = i128::from(
            tech.space(layer, None)?
                .max(tech.wide_space(layer, 1 << 40)?)
                .max(relaxed),
        );
        // The other nets' shapes near, each once, in the order first met.
        let mut near: Vec<usize> = Vec::new();
        let mut met: HashSet<usize> = HashSet::new();
        for i in square(i128::from(r.x0) - reach)..=square(i128::from(r.x1) + reach) {
            for j in square(i128::from(r.y0) - reach)..=square(i128::from(r.y1) + reach) {
                for &k in bins.get(&(layer, i, j)).into_iter().flatten() {
                    let (other_id, other) = &metal[k];
                    if other.net != shape.net && met.insert(*other_id) {
                        near.push(k);
                    }
                }
            }
        }
        near.sort_by_key(|&k| metal[k].1.rect);
        for k in near {
            let (other_id, other) = &metal[k];
            if !seen.insert((id.min(*other_id), id.max(*other_id))) {
                continue;
            }
            let o = other.rect;
            let (r0, o0) = ((r.x0, r.y0, r.x1, r.y1), (o.x0, o.y0, o.x1, o.y1));
            let apart = |a0: i64, a1: i64, b0: i64, b1: i64| {
                (i128::from(b0) - i128::from(a1))
                    .max(i128::from(a0) - i128::from(b1))
                    .max(0)
            };
            let dx = apart(r0.0, r0.2, o0.0, o0.2);
            let dy = apart(r0.1, r0.3, o0.1, o0.3);
            if dx == 0 && dy == 0 {
                continue;
            }
            let side = |q: &Rect| {
                wide_width(
                    (i128::from(q.x1) - i128::from(q.x0)).min(i128::from(q.y1) - i128::from(q.y0)),
                )
            };
            let mut need = tech
                .space(layer, None)?
                .max(tech.wide_space(layer, side(&r))?)
                .max(tech.wide_space(layer, side(&o))?);
            if relaxed != 0 {
                let kept = match least.as_mut() {
                    Some(asked) => asked(shape.net, other.net, layer).map_err(Refusal::Asked)?,
                    None => false,
                };
                if !kept {
                    need = need.max(relaxed);
                }
            }
            let squared = dx * dx + dy * dy;
            if squared < i128::from(need) * i128::from(need) {
                let apart = (squared as f64).sqrt();
                problems.push(problem(
                    "unspaced",
                    format!(
                        "{}'s {} and {}'s {} stand {} um apart, under the {} um at which the \
                         layout draws two nets' metal apart there",
                        shape.net,
                        place(shape),
                        other.net,
                        place(other),
                        python_format::format_fixed(apart / 1000.0, 3),
                        um(need.into())
                    ),
                ));
            }
        }
    }
    Ok(problems)
}

#[cfg(test)]
#[path = "connectivity_tests.rs"]
mod tests;
