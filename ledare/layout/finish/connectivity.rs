//! Checks that a layout's shapes connect as their nets say, of
//! connectivity.py, which calls them through ledare.layout._core for
//! `Layout.finish` (proposals/layout_in_rust.md, step 3).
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
//! nothing (decisions/verification.md, "No conductor floats").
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

/// A short, an open, a stray shape or a floating piece of a net, described
/// for a person: its kind, "short", "open", "shape" or "floating", and its
/// words.
///
/// Mirrored: `ledare.layout.connectivity.Problem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: &'static str,
    pub message: String,
}

fn problem(kind: &'static str, message: String) -> Problem {
    Problem { kind, message }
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
///
/// Mirrored: `ledare.layout.connectivity.PlacedPin`.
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
/// made a net's pieces quadratic (!1180's review). Every deduplication of
/// `check`'s goes through it, which the tests count.
fn first_time<K: Hash + Eq>(seen: &mut HashSet<K>, key: K) -> bool {
    #[cfg(test)]
    PROBES.with(|probes| probes.set(probes.get() + 1));
    seen.insert(key)
}

/// Disjoint sets of the integers from 0, each represented by its least
/// member, whatever the order of the unions (indexing.py's `Sets`).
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
/// those near a place in their order (indexing.py's `Index`, by layer).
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
    let mut sets = Sets::new(everything.len());
    let layers = Layers::new(&conductors);
    // The first pair of touching shapes of different nets, for each pair
    // of nets: where a short is.
    let mut contacts: HashMap<(&str, &str), (Shape, Shape)> = HashMap::new();
    let mut join = |sets: &mut Sets, i: usize, j: usize| {
        let (a, b) = (everything[i], everything[j]);
        if a.net != b.net {
            let pair = if a.net < b.net {
                (a.net, b.net)
            } else {
                (b.net, a.net)
            };
            contacts.entry(pair).or_insert((a, b));
        }
        sets.union(i, j);
    };
    for (i, shape) in conductors.iter().enumerate() {
        for j in layers.near(shape.layer, &shape.rect) {
            if j > i && shape.rect.touches(&conductors[j].rect) {
                join(&mut sets, i, j);
            }
        }
    }
    for (k, cut) in cuts.iter().enumerate() {
        let i = conductors.len() + k;
        let mut joined: BTreeSet<&str> = BTreeSet::new();
        for layer in tech.connects(cut.layer)? {
            for j in layers.near(layer, &cut.rect) {
                if cut.rect.overlaps(&conductors[j].rect) {
                    join(&mut sets, i, j);
                    joined.insert(layer);
                }
            }
        }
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
    }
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
            problems.push(problem(
                "open",
                format!(
                    "{net} is in {} unconnected pieces, e.g. at {examples}",
                    parts.len()
                ),
            ));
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
    let layout = &tech.pdk().layout;
    let heads: HashSet<&str> = layout.resistors.iter().map(|r| r.head.as_str()).collect();
    let bodies: Vec<&str> = layout
        .resistors
        .iter()
        .map(|r| r.body.as_str())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    // Each capacitor's top plate's layer, and its bottom plate's: a top
    // plate is one over metal of the bottom plate's layer, and that metal
    // under it is the bottom plate.
    let mut under: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut over: HashMap<&str, Vec<&str>> = HashMap::new();
    for c in &layout.capacitors {
        let bottoms = under.entry(c.plate.as_str()).or_default();
        if !bottoms.contains(&c.bottom.as_str()) {
            bottoms.push(c.bottom.as_str());
        }
        let plates = over.entry(c.bottom.as_str()).or_default();
        if !plates.contains(&c.plate.as_str()) {
            plates.push(c.plate.as_str());
        }
    }
    let mut conductors: Vec<Shape> = Vec::new();
    let mut cuts: Vec<Shape> = Vec::new();
    // What makes a terminal of a conductor that touches or overlaps it,
    // with nets or without: channels, resistors' bodies, and the plates of
    // capacitors, top and bottom.
    let mut marks: Vec<Shape> = Vec::new();
    for shape in shapes {
        let channel = CHANNEL_LAYERS.contains(&shape.layer) && shape.net.is_empty();
        if bodies.contains(&shape.layer) || channel {
            marks.push(*shape);
        }
        if shape.net.is_empty() {
            continue;
        }
        if tech.is_cut(shape.layer) {
            cuts.push(*shape);
        } else if tech.is_conductor(shape.layer) {
            conductors.push(*shape);
            if under.contains_key(shape.layer) || over.contains_key(shape.layer) {
                marks.push(*shape);
            }
        }
    }
    let marked = Layers::new(&marks);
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
    // Whether a mark on one of `layers` meets `rect` as `hit` says.
    let near = |layers: &[&str], rect: &Rect, hit: fn(&Rect, &Rect) -> bool| {
        layers.iter().any(|layer| {
            marked
                .near(layer, rect)
                .into_iter()
                .any(|k| hit(rect, &marks[k].rect))
        })
    };
    let overlaps = |a: &Rect, b: &Rect| a.overlaps(b);
    let touches = |a: &Rect, b: &Rect| a.touches(b);
    let terminal = |shape: &Shape| -> bool {
        let (layer, rect) = (shape.layer, &shape.rect);
        if layer == "diff" || layer == "tap" {
            return true;
        }
        if layer == "poly" && near(&CHANNEL_LAYERS, rect, overlaps) {
            return true;
        }
        if heads.contains(layer) && near(&bodies, rect, touches) {
            return true;
        }
        if let Some(bottoms) = under.get(layer)
            && near(bottoms, rect, overlaps)
        {
            return true;
        }
        if let Some(plates) = over.get(layer)
            && near(plates, rect, overlaps)
        {
            return true;
        }
        pinned
            .get(&(shape.net, layer))
            .is_some_and(|rects| rects.iter().any(|p| rect.overlaps(p)))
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

#[cfg(test)]
#[path = "connectivity_tests.rs"]
mod tests;
