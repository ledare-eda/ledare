// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The room that G13's finishing adds metal in (the old relaxed_rules.py's `Room`):
//! what stops an addition beside a line or a cut (`blocker`), with its
//! words, the shapes near it by a grid of squares (`Near`), how far one can
//! stop it (`reach`), the space that the layout draws two nets apart at
//! (`drawn_space`), and a MIM capacitor's bottom plate as its decks grow it,
//! which every addition of its layer keeps its space from (`near_plate`,
//! `plate_breaks`), which the drawing program's G13 passes read; the old
//! relaxed_rules.py called these through ledare.layout._core while its
//! passes were Python (proposals/done/layout_in_rust.md, step 4; decisions/layout_library.md, "A
//! finished cell draws G13's wider metal lines ...").
//!
//! Each answer is the old relaxed_rules.py's on the same data, its words and its
//! order: of several stops, the first by net, then layer, then the check
//! that it fails, as Python's `min` of those tuples gives it. Lengths are
//! Python's ints where they pass 64 bits: squares and spans are exact, and
//! a rectangle or an argument past 64 bits is the error that Python's
//! `Rect` or the rules raised there (`Failure`).

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use geometry::{Empty, Intervals, Rect, Side};
use statements::Relaxation;
use tech::{Error, LeastRows, Tech};

/// Why G13 adds no metal within a MIM capacitor's space of the
/// capacitor's bottom plate as its decks grow it (`near_plate`).
pub const PLATE_SPACE: &str = "the MIM plate's space";

/// Why G13 adds no metal that stands, or grows a wide piece's stub, within
/// a layer's wide-metal space (`near_wide_stub`, `wide_stub_breaks`).
pub const WIDE_STUB_SPACE: &str = "the wide metal's space";

/// The side of a grid square that `Near` files shapes by.
const BIN: i64 = 2000;

/// What explains a finding of Ledare's post-draw relaxation check (widths,
/// cut enclosures, gate end caps, or metal spaces).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Explained {
    /// The block's relaxation statement for this kind, with its reason.
    Stated(String),
    /// The finishing pass's recorded outcome for this shape, with its reason.
    Outcome(String),
    /// Nothing, which sign-off fails unless the block declines it.
    Unexplained,
}

/// An answer that Python's would have raised instead.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// A rule's error, as tech.py raised it.
    Tech(Error),
    /// A rectangle that Python's `Rect` refused as empty.
    Empty(Empty),
    /// A rectangle grown past 64 bits, which Python's `Rect.grown`
    /// refused.
    Past64Bits,
    /// A rectangle made with an edge past 64 bits, the first in Python's
    /// order of `Rect`'s arguments, which its `Rect` refused, naming it.
    Edge(i128),
    /// An int past 64 bits given to a rule that takes 64 bits, which the
    /// extension refused as it converted it.
    TooLarge,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure::Tech(error)
    }
}

impl From<Empty> for Failure {
    fn from(empty: Empty) -> Failure {
        Failure::Empty(empty)
    }
}

/// A shape that the room reads: its layer, rectangle and net.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metal<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
}

/// A shape that the room keeps: its layer, rectangle and net, and whether
/// it is a relaxed strip, which Python's `Shape` compares by too.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Kept {
    pub layer: String,
    pub rect: Rect,
    pub net: String,
    pub relaxed_strip: bool,
}

impl Kept {
    pub fn metal(&self) -> Metal<'_> {
        Metal {
            layer: &self.layer,
            rect: self.rect,
            net: &self.net,
        }
    }
}

/// A gate that G13's added metal keeps off, but for the metal of `nets`
/// (the old relaxed_rules.py's `KeepOff`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepOff {
    pub rect: Rect,
    pub nets: Vec<String>,
}

/// A MIM capacitor's bottom plate as its decks grow it (the crate
/// `spacing`'s `DeckPlate`): its layer, the capacitor's space, and its parts, each a
/// rectangle of the plate's metal within a reach, with that reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plate {
    pub layer: String,
    pub space: i64,
    pub parts: Vec<(Rect, Rect)>,
}

impl Plate {
    /// Its reaches, each once, in the order of its parts, as Python's
    /// `dict.fromkeys` gives them.
    fn reaches(&self) -> Vec<Rect> {
        let mut found: Vec<Rect> = Vec::new();
        for (_, reach) in &self.parts {
            if !found.contains(reach) {
                found.push(*reach);
            }
        }
        found
    }
}

#[cfg(test)]
thread_local! {
    /// The reaches that the plates' index gave `near_plate`, those of them
    /// that it read whole, and the shapes drawn near the plates that the
    /// metal's index gave it, on this thread, which the tests count to hold
    /// a reading to the plates and the metal about its additions.
    pub(crate) static REACHES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static REACHES_GROWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static METAL_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Shapes popped by `zones_reached_by` and `member_xs` callbacks visited
    /// by `is_zone_member` on this thread, which tests count to guard against
    /// repeated disconnected traversals and distant pair scans.
    pub(crate) static WIDE_REACH_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static WIDE_MEMBER_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a reading of `counter` (`REACHES_READ`, `REACHES_GROWN`,
/// `METAL_READ`).
#[cfg(test)]
fn count(counter: &'static std::thread::LocalKey<std::cell::Cell<usize>>) {
    counter.with(|read| read.set(read.get() + 1));
}

/// A reach of a plate, as `near_plate` reads it: the plate's parts within
/// it, the capacitor's space, the reach grown by the space, or why that
/// fails, and the bounds of the reach and its parts, which hold every
/// region of the plate there (`grow`).
#[derive(Clone, Debug)]
struct Reach {
    reach: Rect,
    parts: Vec<Rect>,
    space: i64,
    window: Result<Rect, Failure>,
    hull: Rect,
}

impl Reach {
    /// Whether any of `rects` can stand in a pair that breaks the plate's
    /// space within the reach (`plate_pairs`): one nearer than the space to
    /// the bounds of the reach and its parts. Every region of the plate
    /// there, a part or a piece of metal within the reach, lies within
    /// those bounds, so it stands from an addition at least as far as they
    /// do along each axis. An addition that overlaps the reach, and so may
    /// grow the plate, stands at no distance from them, nearer than any
    /// space but 0, of which no pair is nearer. So where none is nearer, no
    /// addition overlaps the reach, no region owes one, and a pair owes only
    /// its piece's own addition, which stands too far from every region: no
    /// pair breaks the space, as the whole reading finds.
    fn reached_by(&self, rects: &[Rect]) -> bool {
        rects.iter().any(|r| {
            let (dx, dy) = offsets(r, &self.hull);
            nearer(dx, dy, self.space.into())
        })
    }
}

/// The reaches of a layer's plates, in the order of the plates and of each
/// one's reaches, with their bounds across x (`geometry::Intervals`), and
/// the first whose window fails, with why.
struct LayerReaches {
    reaches: Vec<Reach>,
    xs: Intervals,
    /// The largest of their spaces, as a distance.
    most: i128,
    failure: Option<(usize, Failure)>,
}

/// The MIM capacitors' bottom plates as their decks grow them
/// (`Room::deck_plates`), in the order given, which reads as a slice of
/// them, kept with each layer's reaches (`LayerReaches`) when a reading
/// first asks, so that a reading of additions of a layer reads the reaches
/// near them alone, and a room that no reading asks of keeps nothing.
pub struct DeckPlates {
    plates: Vec<Plate>,
    layers: OnceCell<BTreeMap<String, LayerReaches>>,
}

impl DeckPlates {
    /// Each layer's reaches, kept when first asked for.
    fn layers(&self) -> &BTreeMap<String, LayerReaches> {
        self.layers.get_or_init(|| {
            let mut by_layer: BTreeMap<String, Vec<Reach>> = BTreeMap::new();
            for plate in &self.plates {
                // Its reaches, each once, in the order of its parts, as
                // `Plate::reaches` gives them, each with its parts in their
                // order.
                let mut at: HashMap<Rect, usize> = HashMap::new();
                let mut reaches: Vec<(Rect, Vec<Rect>)> = Vec::new();
                for (part, reach) in &plate.parts {
                    match at.get(reach) {
                        Some(&k) => reaches[k].1.push(*part),
                        None => {
                            at.insert(*reach, reaches.len());
                            reaches.push((*reach, vec![*part]));
                        }
                    }
                }
                if !by_layer.contains_key(&plate.layer) {
                    by_layer.insert(plate.layer.clone(), Vec::new());
                }
                let held = by_layer.get_mut(&plate.layer).expect("the layer's reaches");
                for (reach, parts) in reaches {
                    let hull = parts.iter().fold(reach, |h, p| {
                        Rect::new(
                            h.x0.min(p.x0),
                            h.y0.min(p.y0),
                            h.x1.max(p.x1),
                            h.y1.max(p.y1),
                        )
                    });
                    held.push(Reach {
                        reach,
                        parts,
                        space: plate.space,
                        window: grown(&reach, plate.space),
                        hull,
                    });
                }
            }
            by_layer
                .into_iter()
                .map(|(layer, reaches)| {
                    let xs = Intervals::of(reaches.iter().map(|r| (r.hull.x0, r.hull.x1)));
                    let failure = (reaches.iter().enumerate())
                        .find_map(|(k, r)| r.window.clone().err().map(|failure| (k, failure)));
                    let most = (reaches.iter())
                        .map(|r| i128::from(r.space.unsigned_abs()))
                        .max()
                        .unwrap_or(0);
                    let held = LayerReaches {
                        reaches,
                        xs,
                        most,
                        failure,
                    };
                    (layer, held)
                })
                .collect()
        })
    }
}

impl From<Vec<Plate>> for DeckPlates {
    fn from(plates: Vec<Plate>) -> DeckPlates {
        DeckPlates {
            plates,
            layers: OnceCell::new(),
        }
    }
}

impl Default for DeckPlates {
    fn default() -> DeckPlates {
        DeckPlates::from(Vec::new())
    }
}

impl Clone for DeckPlates {
    fn clone(&self) -> DeckPlates {
        DeckPlates::from(self.plates.clone())
    }
}

impl std::fmt::Debug for DeckPlates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.plates.fmt(f)
    }
}

impl std::ops::Deref for DeckPlates {
    type Target = [Plate];

    fn deref(&self) -> &[Plate] {
        &self.plates
    }
}

/// A layer's shapes of the metal drawn near the plates, their rectangles in
/// their order, with their ends across x (`geometry::Intervals`).
struct LayerMetal {
    rects: Vec<Rect>,
    xs: Intervals,
}

/// The metal drawn on and near the MIM capacitors' bottom plates
/// (`Room::plate_metal`), in the order given, which reads as a slice of
/// it, kept by layer (`LayerMetal`) when a reading first asks, so that a
/// reach reads only the shapes of its layer that reach into its window,
/// and a room that no reading asks of keeps nothing.
pub struct PlateMetal {
    shapes: Vec<Kept>,
    layers: OnceCell<BTreeMap<String, LayerMetal>>,
}

impl PlateMetal {
    /// Each layer's shapes, kept when first asked for.
    fn layers(&self) -> &BTreeMap<String, LayerMetal> {
        self.layers.get_or_init(|| {
            let mut by_layer: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
            for shape in &self.shapes {
                match by_layer.get_mut(&shape.layer) {
                    Some(rects) => rects.push(shape.rect),
                    None => {
                        by_layer.insert(shape.layer.clone(), vec![shape.rect]);
                    }
                }
            }
            by_layer
                .into_iter()
                .map(|(layer, rects)| {
                    let xs = Intervals::of(rects.iter().map(|r| (r.x0, r.x1)));
                    (layer, LayerMetal { rects, xs })
                })
                .collect()
        })
    }

    /// Whether any shape is of `layer`.
    fn has(&self, layer: &str) -> bool {
        self.layers().contains_key(layer)
    }

    /// The rectangles of the shapes of `layer` that overlap `window`, in
    /// their order.
    fn overlapping(&self, layer: &str, window: &Rect) -> Vec<Rect> {
        let Some(metal) = self.layers().get(layer) else {
            return Vec::new();
        };
        let mut found: Vec<usize> = Vec::new();
        metal.xs.within(window.x0.into(), window.x1.into(), |k| {
            #[cfg(test)]
            count(&METAL_READ);
            if metal.rects[k].overlaps(window) {
                found.push(k);
            }
        });
        found.sort_unstable();
        found.into_iter().map(|k| metal.rects[k]).collect()
    }
}

impl From<Vec<Kept>> for PlateMetal {
    fn from(shapes: Vec<Kept>) -> PlateMetal {
        PlateMetal {
            shapes,
            layers: OnceCell::new(),
        }
    }
}

impl Default for PlateMetal {
    fn default() -> PlateMetal {
        PlateMetal::from(Vec::new())
    }
}

impl Clone for PlateMetal {
    fn clone(&self) -> PlateMetal {
        PlateMetal::from(self.shapes.clone())
    }
}

impl std::fmt::Debug for PlateMetal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.shapes.fmt(f)
    }
}

impl std::ops::Deref for PlateMetal {
    type Target = [Kept];

    fn deref(&self) -> &[Kept] {
        &self.shapes
    }
}

/// A layer's pre-existing wide pieces (`spacing::WideZone`) indexed across x
/// for fast per-candidate checks (`near_wide_stub`).
struct LayerWide {
    zones: Vec<spacing::WideZone>,
    nets: HashSet<String>,
    member_xs: Intervals,
    held_zones: Vec<usize>,
    held_xs: Intervals,
    most_space: i128,
}

/// The metal drawn before a G13 pass on layers whose sign-off decks hold a
/// stub of wide metal to the wide metal's space (`Room::wide_metal`), in
/// the order given, lazily indexed into `spacing::WideZone`s when
/// `near_wide_stub` first asks so a room that never checks such a layer
/// (e.g. end caps on poly) does no geometry work.
pub struct WideMetal {
    shapes: Vec<Kept>,
    layers: OnceCell<Result<BTreeMap<String, LayerWide>, Error>>,
}

impl WideMetal {
    /// Each layer's wide zones, built when first asked for.
    fn layers(&self, tech: &Tech) -> Result<&BTreeMap<String, LayerWide>, Failure> {
        let built = self.layers.get_or_init(|| {
            let viewed: Vec<spacing::Shape<'_>> = self
                .shapes
                .iter()
                .map(|s| spacing::Shape {
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                })
                .collect();
            let zones = spacing::wide_zones(tech, &viewed)?;
            let mut by_layer: BTreeMap<String, Vec<spacing::WideZone>> = BTreeMap::new();
            for zone in zones {
                by_layer
                    .entry(zone.layer().to_string())
                    .or_default()
                    .push(zone);
            }
            let map = by_layer
                .into_iter()
                .map(|(layer, zones)| {
                    let nets: HashSet<String> = zones.iter().map(|z| z.net().to_string()).collect();
                    let member_xs = Intervals::of(zones.iter().map(|z| {
                        let b = z.member_bounds();
                        (b.x0, b.x1)
                    }));
                    let mut held_zones = Vec::new();
                    let mut held_spans = Vec::new();
                    for (k, z) in zones.iter().enumerate() {
                        if let Some(hb) = z.held_bounds() {
                            held_zones.push(k);
                            held_spans.push((hb.x0, hb.x1));
                        }
                    }
                    let held_xs = Intervals::of(held_spans.into_iter());
                    let most_space = zones
                        .iter()
                        .map(|z| i128::from(z.space().unsigned_abs()))
                        .max()
                        .unwrap_or(0);
                    (
                        layer,
                        LayerWide {
                            zones,
                            nets,
                            member_xs,
                            held_zones,
                            held_xs,
                            most_space,
                        },
                    )
                })
                .collect();
            Ok(map)
        });
        built.as_ref().map_err(|e| Failure::Tech(e.clone()))
    }

    #[cfg(test)]
    pub(crate) fn indexed(&self) -> bool {
        self.layers.get().is_some()
    }
}

impl From<Vec<Kept>> for WideMetal {
    fn from(shapes: Vec<Kept>) -> WideMetal {
        WideMetal {
            shapes,
            layers: OnceCell::new(),
        }
    }
}

impl Default for WideMetal {
    fn default() -> WideMetal {
        WideMetal::from(Vec::new())
    }
}

impl Clone for WideMetal {
    fn clone(&self) -> WideMetal {
        WideMetal::from(self.shapes.clone())
    }
}

impl std::fmt::Debug for WideMetal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.shapes.fmt(f)
    }
}

impl std::ops::Deref for WideMetal {
    type Target = [Kept];

    fn deref(&self) -> &[Kept] {
        &self.shapes
    }
}

/// One eligible conductor end on an abutting side of a checked cell: either
/// an offered mating end (`reaches` / `continuable`) with its designated strip
/// and bound pre-finishing contributing shapes, or an unexported local meeting
/// wire (such as an unexported tap rail).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EligibleEnd {
    pub layer: String,
    pub net: String,
    /// Exact designated strip (or unexported meeting wire) reaching the side.
    pub strip: Rect,
    /// Pre-finishing rectangles belonging to this eligible conductor on
    /// `(layer, net)`.
    pub contributors: Vec<Rect>,
    /// Placed child or private-subcell instance names whose forwarded sites
    /// contribute to this eligible end. During finishing, pre-finishing shapes
    /// flattened from these instances that stay within `strip`'s transverse
    /// span and edge-connect to `contributors` are recovered as backing
    /// conductor rectangles without enlarging any public access site.
    pub forwarded_instances: Vec<String>,
}

/// Returns true iff `a` and `b` overlap in interior or share an edge of
/// positive length (corner-only touches return false).
pub fn rects_edge_connected(a: &Rect, b: &Rect) -> bool {
    let x_overlap = a.x0.max(b.x0) < a.x1.min(b.x1);
    let y_overlap = a.y0.max(b.y0) < a.y1.min(b.y1);
    if x_overlap && y_overlap {
        return true;
    }
    (x_overlap && (a.y1 == b.y0 || b.y1 == a.y0)) || (y_overlap && (a.x1 == b.x0 || b.x1 == a.x0))
}

impl EligibleEnd {
    /// Expands `self.contributors` with all rectangles from `candidates` that
    /// fit strictly within `self.strip`'s transverse span on `side` and are
    /// edge-connected (directly or transitively through other accepted
    /// candidates) to `self.strip` or existing in-span `self.contributors`.
    ///
    /// Shared across unexported local meeting wires (recovering the native tap
    /// rail behind continuation segments) and forwarded child/subcell sites
    /// (recovering full backing conductors behind partial exported access sites
    /// such as `edge_part(...)` without enlarging the public site geometry).
    pub fn collect_in_span_contributors(
        &mut self,
        side: Side,
        candidates: impl IntoIterator<Item = Rect>,
    ) {
        let (span_lo, span_hi) = along(&self.strip, side);
        let in_span: Vec<Rect> = candidates
            .into_iter()
            .filter(|r| {
                let (lo, hi) = along(r, side);
                span_lo <= lo && hi <= span_hi
            })
            .collect();
        if in_span.is_empty() {
            return;
        }
        if !self.contributors.contains(&self.strip) {
            self.contributors.push(self.strip);
        }
        let mut queue: VecDeque<Rect> = self
            .contributors
            .iter()
            .copied()
            .filter(|r| {
                let (lo, hi) = along(r, side);
                span_lo <= lo && hi <= span_hi
            })
            .collect();
        while let Some(cur) = queue.pop_front() {
            for &cand in &in_span {
                if !self.contributors.contains(&cand) && rects_edge_connected(&cur, &cand) {
                    self.contributors.push(cand);
                    queue.push_back(cand);
                }
            }
        }
    }
    /// Returns true if `rect` fits inside `strip`'s transverse span on `side`
    /// and is completely covered by this eligible conductor's bound
    /// pre-finishing contributors (or `strip`).
    pub fn owns(&self, rect: &Rect, side: Side) -> bool {
        let (strip_lo, strip_hi) = along(&self.strip, side);
        let (lo, hi) = along(rect, side);
        if strip_lo > lo || hi > strip_hi {
            return false;
        }
        if self.strip.contains(rect) || self.contributors.iter().any(|c| c.contains(rect)) {
            return true;
        }
        geometry::covered(
            rect,
            std::iter::once(self.strip)
                .chain(self.contributors.iter().copied())
                .map(Ok::<Rect, std::convert::Infallible>),
        )
        .unwrap_or_else(|never| match never {})
    }

    /// Returns true if `candidate` (a G13 pad, widening strip, or notch fill)
    /// attached to `origin` qualifies under this eligible end on `side`:
    /// `origin` is owned by this eligible conductor, `candidate` stays within
    /// `strip`'s transverse span, and `candidate` is edge-attached to `origin`
    /// or one of the bound contributors.
    pub fn allows_addition(&self, origin: &Rect, candidate: &Rect, side: Side) -> bool {
        if !self.owns(origin, side) {
            return false;
        }
        let (strip_lo, strip_hi) = along(&self.strip, side);
        let (cand_lo, cand_hi) = along(candidate, side);
        if strip_lo > cand_lo || cand_hi > strip_hi {
            return false;
        }
        rects_edge_connected(origin, candidate)
            || rects_edge_connected(&self.strip, candidate)
            || self
                .contributors
                .iter()
                .any(|c| rects_edge_connected(c, candidate))
    }

    /// Returns true if `candidate` stays within `strip`'s transverse span and
    /// is edge-attached to `strip` or one of its bound contributors (used when
    /// an already-tagged `relaxed_strip` shape has no separate recorded origin).
    pub fn allows_attached(&self, candidate: &Rect, side: Side) -> bool {
        let (strip_lo, strip_hi) = along(&self.strip, side);
        let (cand_lo, cand_hi) = along(candidate, side);
        if strip_lo > cand_lo || cand_hi > strip_hi {
            return false;
        }
        rects_edge_connected(&self.strip, candidate)
            || self
                .contributors
                .iter()
                .any(|c| rects_edge_connected(c, candidate))
    }
}

/// Checked abutting-edge exemption policy for an explicit `interface(...)`
/// (both checked blocks and checked private subcells).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckedAbutment {
    /// Eligible ends by abutting side: offered mating ends (`reaches` /
    /// `continuable`) and, inside finishing, unexported local meeting wires.
    pub sides: Vec<(Side, Vec<EligibleEnd>)>,
}

impl CheckedAbutment {
    /// Iterates eligible ends on `side` that reach `edge` on `(layer, net)`.
    pub fn matching<'a>(
        &'a self,
        side: Side,
        edge: i64,
        layer: &'a str,
        net: &'a str,
    ) -> impl Iterator<Item = &'a EligibleEnd> {
        self.sides
            .iter()
            .filter(move |(s, _)| *s == side)
            .flat_map(|(_, ends)| ends)
            .filter(move |e| e.strip.reach(side) == edge && e.layer == layer && e.net == net)
    }

    /// Returns true if pre-finishing shape `(layer, net, rect)` is owned by an
    /// eligible end reaching `edge` on `side`.
    pub fn allows_pre_finishing(
        &self,
        side: Side,
        edge: i64,
        layer: &str,
        net: &str,
        rect: &Rect,
    ) -> bool {
        self.matching(side, edge, layer, net)
            .any(|e| e.owns(rect, side))
    }

    /// Returns true if G13 addition `candidate` originating from `origin` on
    /// `(layer, net)` qualifies under an eligible end reaching `edge` on `side`.
    pub fn allows_addition(
        &self,
        side: Side,
        edge: i64,
        layer: &str,
        net: &str,
        origin: &Rect,
        candidate: &Rect,
    ) -> bool {
        self.matching(side, edge, layer, net)
            .any(|e| e.allows_addition(origin, candidate, side))
    }

    /// Returns true if a `relaxed_strip` shape with no recorded origin is
    /// edge-attached to and strictly inside the transverse span of an eligible
    /// end reaching `edge` on `side`.
    pub fn allows_attached(
        &self,
        side: Side,
        edge: i64,
        layer: &str,
        net: &str,
        candidate: &Rect,
    ) -> bool {
        self.matching(side, edge, layer, net)
            .any(|e| e.allows_attached(candidate, side))
    }
}

/// A placed checked child access site whose exact rectilinear region bounds
/// any finished pad or notch fill added at a cut landing on that site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedSite {
    pub layer: String,
    pub net: String,
    pub region: physical_interface::Region,
}

/// What G13's added metal keeps clear of besides the shapes near it
/// (the old relaxed_rules.py's `Room`): the cell's box, the layout's own option of
/// the rows' figures kept at the least (`least`, the rules' `least_rows` as
/// they stood when the room was made, which a later change doesn't reach),
/// its pins, the sides where it abuts its neighbours with the shapes that
/// may meet them there, the distances that spacing statements keep between
/// pairs of nets on a layer, the gates that it keeps off, the larger
/// spaces that capacitors' bottom plates keep, the `allow_min_space`
/// statements (`Relaxation`s, the crate `statements`' copy, whose `covers`
/// reads them), the MIM capacitors' bottom plates as their decks grow
/// them with the metal on and near them, and the metal drawn before the
/// pass on layers whose decks hold wide-metal stubs.
#[derive(Clone, Debug)]
pub struct Room {
    pub bbox: Rect,
    pub least: LeastRows,
    pub pins: Vec<Kept>,
    pub abutting: Vec<Side>,
    pub allowed: Vec<(Side, Vec<Kept>)>,
    pub checked_abutment: Option<CheckedAbutment>,
    pub separations: Vec<((String, String, String), i64)>,
    pub keep_off: Vec<KeepOff>,
    pub capacitor_bases: Bases,
    pub allow_min_space: Vec<Relaxation>,
    pub deck_plates: DeckPlates,
    pub plate_metal: PlateMetal,
    pub wide_metal: WideMetal,
    pub checked_sites: Vec<CheckedSite>,
}

thread_local! {
    /// The lookups of `Bases::get` on this thread, which tests read
    /// (`base_lookups`).
    static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The lookups of capacitors' bottom plates (`Bases::get`) made on this
/// thread so far, which tests count to hold a check to a lookup a shape,
/// however many plates the cell holds (commit 2646b2931).
pub fn base_lookups() -> usize {
    LOOKUPS.with(std::cell::Cell::get)
}

/// The spaces that capacitors' bottom plates keep, by their layer and
/// rectangle (the old relaxed_rules.py's `capacitor_bases`, a dict), indexed by
/// layer, then rectangle, so that a check finds a shape's by one lookup,
/// with no copy of its layer, however many plates the cell holds; and the
/// largest of them.
#[derive(Clone, Debug, Default)]
pub struct Bases {
    by_layer: HashMap<String, HashMap<Rect, i64>>,
    most: Option<i64>,
}

impl Bases {
    /// `bases`, of which a later key's space replaces an earlier's, as a
    /// dict's does.
    pub fn new(bases: impl IntoIterator<Item = ((String, Rect), i64)>) -> Bases {
        let mut by_layer: HashMap<String, HashMap<Rect, i64>> = HashMap::new();
        for ((layer, rect), space) in bases {
            by_layer.entry(layer).or_default().insert(rect, space);
        }
        let most = by_layer.values().flat_map(HashMap::values).copied().max();
        Bases { by_layer, most }
    }

    /// The space that the bottom plate of `layer` at `rect` keeps, None
    /// where no plate is there.
    pub fn get(&self, layer: &str, rect: &Rect) -> Option<i64> {
        LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
        self.by_layer.get(layer)?.get(rect).copied()
    }

    /// The largest space of them, None where there are none (Python's
    /// `max` of the dict's values, which its callers default).
    pub fn most(&self) -> Option<i64> {
        self.most
    }
}

impl Room {
    /// A capacitor's bottom plate's space for the shape of `layer` at
    /// `rect`, 0 where it isn't one (Python's `dict.get` with 0).
    pub fn base(&self, layer: &str, rect: &Rect) -> i64 {
        self.capacitor_bases.get(layer, rect).unwrap_or(0)
    }

    /// The distance that a spacing statement keeps between nets `a` and
    /// `b`, sorted, on `layer`, 0 where none does.
    fn separation(&self, a: &str, b: &str, layer: &str) -> i64 {
        self.separations
            .iter()
            .find(|((x, y, l), _)| x == a && y == b && l == layer)
            .map_or(0, |(_, nm)| *nm)
    }
}

/// Whether a query of `a` with no reach reads a square that `b` is filed in,
/// as `Near` files and reads them: each's squares, from those of its lower
/// edges to those of its upper ones, run forward, and they meet. An
/// inverted rectangle within one square is in that one; one inverted
/// across squares is in none. What, beside a caller's own predicate,
/// decided that an index of squares gave `b` for `a`, which a caller that
/// finds its pairs otherwise keeps (commit 6ccc798ba).
pub fn squares_meet(a: &Rect, b: &Rect) -> bool {
    let span = |low: i64, high: i64| (square(i128::from(low)), square(i128::from(high)));
    let axes = [
        (span(a.x0, a.x1), span(b.x0, b.x1)),
        (span(a.y0, a.y1), span(b.y0, b.y1)),
    ];
    axes.iter()
        .all(|&((a0, a1), (b0, b1))| a0 <= a1 && b0 <= b1 && a0 <= b1 && b0 <= a1)
}

/// Shapes by layer and by the squares of a grid that they overlap, so that
/// a query reads only the shapes near a rectangle, in the order in which
/// they were added (the old relaxed_rules.py's `_Near`).
#[derive(Clone, Debug, Default)]
pub struct Near {
    shapes: Vec<Kept>,
    layers: HashMap<String, usize>,
    bins: HashMap<(usize, i64, i64), Vec<usize>>,
    /// Each layer's squares that hold shapes, by the layer's number, by
    /// their rows and by their columns, of which a wide query reads the
    /// range that it spans instead of its own squares.
    occupied: Vec<Occupied>,
    /// The least and the most squares that a shape filed in them
    /// overlaps, along x and along y, beyond which no query need look.
    extent: Option<(i64, i64, i64, i64)>,
    /// Each layer's shapes over more than `WIDE` squares, by the layer's
    /// number, with their squares, kept apart and read by every query of
    /// the layer, so that a vast shape fills no vast grid (commit 6ccc798ba's
    /// re-check: a placed piece 40 cm square filed into 40 billion).
    wide: Vec<Vec<(usize, [i64; 4])>>,
}

/// The squares past which `Near` keeps a shape apart.
const WIDE: i128 = 1 << 16;

#[cfg(test)]
thread_local! {
    /// The squares, and the rows or columns of occupied squares, that
    /// queries looked up on this thread, which the tests count to hold a
    /// wide query to the squares that hold shapes.
    pub(crate) static VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a square's lookup (`VISITS`).
fn visit() {
    #[cfg(test)]
    VISITS.with(|visits| visits.set(visits.get() + 1));
}

/// A layer's squares that hold shapes (`Near::occupied`): the columns of
/// each row and the rows of each column that hold one.
#[derive(Clone, Debug, Default)]
struct Occupied {
    rows: BTreeMap<i64, BTreeSet<i64>>,
    columns: BTreeMap<i64, BTreeSet<i64>>,
}

/// The squares up to which a query looks each up, past which it reads the
/// occupied squares of its span by range (`Near::indices`).
const FEW: u128 = 64;

/// The square of the grid that `value` falls in, rounded down, as Python's
/// `//` rounds.
fn square(value: i128) -> i128 {
    value.div_euclid(i128::from(BIN))
}

/// The squares from `low`'s to `high`'s that some shape overlaps, of
/// those from `least` to `most`: a reach of any size reads no more of them
/// than hold shapes, where Python's loop read every square of its reach.
fn squares(low: i128, high: i128, least: i64, most: i64) -> std::ops::Range<i64> {
    let low = square(low).max(i128::from(least));
    let high = square(high).min(i128::from(most));
    if low > high {
        return 0..0;
    }
    // Both within `least` and `most`, squares of 64-bit coordinates, so
    // far within 64 bits.
    (low as i64)..(high as i64 + 1)
}

impl Near {
    pub fn new() -> Near {
        Near::default()
    }

    /// The shapes, in the order of adding.
    pub fn shapes(&self) -> &[Kept] {
        &self.shapes
    }

    pub fn add(&mut self, shape: Kept) {
        let index = self.shapes.len();
        let count = self.layers.len();
        let layer = *self.layers.entry(shape.layer.clone()).or_insert(count);
        if layer == self.occupied.len() {
            self.occupied.push(Occupied::default());
            self.wide.push(Vec::new());
        }
        let r = shape.rect;
        // A coordinate's square, by a side of 2000, is within 64 bits.
        let (x0, x1) = (
            square(i128::from(r.x0)) as i64,
            square(i128::from(r.x1)) as i64,
        );
        let (y0, y1) = (
            square(i128::from(r.y0)) as i64,
            square(i128::from(r.y1)) as i64,
        );
        let side = |low: i64, high: i64| (i128::from(high) - i128::from(low) + 1).max(0);
        if side(x0, x1).saturating_mul(side(y0, y1)) > WIDE {
            self.wide[layer].push((index, [x0, x1, y0, y1]));
            self.shapes.push(shape);
            return;
        }
        for i in x0..=x1 {
            for j in y0..=y1 {
                let bin = self.bins.entry((layer, i, j)).or_default();
                if bin.is_empty() {
                    let occupied = &mut self.occupied[layer];
                    occupied.rows.entry(j).or_default().insert(i);
                    occupied.columns.entry(i).or_default().insert(j);
                }
                bin.push(index);
            }
        }
        self.extent = Some(match self.extent {
            None => (x0, x1, y0, y1),
            Some((a, b, c, d)) => (a.min(x0), b.max(x1), c.min(y0), d.max(y1)),
        });
        self.shapes.push(shape);
    }

    /// The indices of the shapes on `layers` that may stand within `reach`
    /// of `rect`, in the order of adding: a reach of 64 bits, or of the sum
    /// of two such, as a clearance may be. A query of a few squares looks
    /// each up; a wider one reads the layer's occupied squares in its span
    /// by a range of the rows or the columns that it spans, whichever are
    /// the fewer, so that a wide reach over far-apart shapes, or over rows
    /// that hold none, looks up no empty square (commit 05a9f3efe).
    pub fn indices(&self, layers: &[&str], rect: &Rect, reach: impl Into<i128>) -> Vec<usize> {
        self.inspected(layers, rect, reach).0
    }

    /// `indices`, and how many entries of the squares the query inspected
    /// to find them, those that it read before they were sorted and each
    /// kept once: the work of a query, which a caller's tests count.
    pub fn inspected(
        &self,
        layers: &[&str],
        rect: &Rect,
        reach: impl Into<i128>,
    ) -> (Vec<usize>, usize) {
        let mut found: Vec<usize> = Vec::new();
        let reach: i128 = reach.into();
        let low = |edge: i64| i128::from(edge).saturating_sub(reach);
        let high = |edge: i64| i128::from(edge).saturating_add(reach);
        for layer in layers {
            let Some(&layer) = self.layers.get(*layer) else {
                continue;
            };
            // The wide shapes whose squares meet the query's, as the
            // squares that they would have filled would have given them;
            // none of an inverted query, which reads no square.
            let (qx0, qx1) = (square(low(rect.x0)), square(high(rect.x1)));
            let (qy0, qy1) = (square(low(rect.y0)), square(high(rect.y1)));
            let wide = if qx0 <= qx1 && qy0 <= qy1 {
                &self.wide[layer][..]
            } else {
                &[]
            };
            for &(index, [x0, x1, y0, y1]) in wide {
                visit();
                if i128::from(x0) <= qx1
                    && qx0 <= i128::from(x1)
                    && i128::from(y0) <= qy1
                    && qy0 <= i128::from(y1)
                {
                    found.push(index);
                }
            }
            let Some((least_x, most_x, least_y, most_y)) = self.extent else {
                continue;
            };
            let xs = squares(low(rect.x0), high(rect.x1), least_x, most_x);
            let ys = squares(low(rect.y0), high(rect.y1), least_y, most_y);
            let covered = (xs.end - xs.start) as u128 * (ys.end - ys.start) as u128;
            let occupied = &self.occupied[layer];
            if covered > FEW {
                let by_rows = ys.end - ys.start <= xs.end - xs.start;
                let (lines, across, along) = if by_rows {
                    (&occupied.rows, ys.clone(), xs.clone())
                } else {
                    (&occupied.columns, xs.clone(), ys.clone())
                };
                for (&line, squares) in lines.range(across) {
                    visit();
                    for &other in squares.range(along.clone()) {
                        visit();
                        let (i, j) = if by_rows {
                            (other, line)
                        } else {
                            (line, other)
                        };
                        found.extend(&self.bins[&(layer, i, j)]);
                    }
                }
                continue;
            }
            for i in xs {
                for j in ys.clone() {
                    visit();
                    if let Some(indices) = self.bins.get(&(layer, i, j)) {
                        found.extend(indices);
                    }
                }
            }
        }
        let inspected = found.len();
        found.sort_unstable();
        found.dedup();
        (found, inspected)
    }

    /// The shapes on `layers` that may stand within `reach` of `rect`.
    pub fn near(&self, layers: &[&str], rect: &Rect, reach: impl Into<i128>) -> Vec<&Kept> {
        self.indices(layers, rect, reach)
            .into_iter()
            .map(|i| &self.shapes[i])
            .collect()
    }
}

/// How far apart `a` and `b` stand along x and along y, 0 along an axis
/// where they overlap or touch (the old relaxed_rules.py's `_offsets`).
pub fn offsets(a: &Rect, b: &Rect) -> (u128, u128) {
    let gap = |low: i64, high: i64| -> u128 {
        let found = i128::from(high) - i128::from(low);
        if found > 0 { found.unsigned_abs() } else { 0 }
    };
    (
        gap(a.x1, b.x0).max(gap(b.x1, a.x0)),
        gap(a.y1, b.y0).max(gap(b.y1, a.y0)),
    )
}

/// `x` times `y`, exactly, as its high and its low 128 bits.
fn wide_product(x: u128, y: u128) -> (u128, u128) {
    const LOW: u128 = u64::MAX as u128;
    let (x1, x0) = (x >> 64, x & LOW);
    let (y1, y0) = (y >> 64, y & LOW);
    let (p00, p01, p10, p11) = (x0 * y0, x0 * y1, x1 * y0, x1 * y1);
    // Each part under 2^64, their sum under 2^66.
    let middle = (p00 >> 64) + (p01 & LOW) + (p10 & LOW);
    (
        p11 + (p01 >> 64) + (p10 >> 64) + (middle >> 64),
        (p00 & LOW) | (middle << 64),
    )
}

/// The square of the distance (`dx`, `dy`), exactly, as its high and its
/// low 128 bits.
pub fn squared(dx: u128, dy: u128) -> (u128, u128) {
    let (xh, xl) = wide_product(dx, dx);
    let (yh, yl) = wide_product(dy, dy);
    let (low, carry) = xl.overflowing_add(yl);
    (xh + yh + u128::from(carry), low)
}

/// Whether the square of the distance (`dx`, `dy`) is less than that of
/// `distance`, exactly, as Python's ints compare them, for a distance of
/// any size, as a clearance past 64 bits may be.
pub fn nearer(dx: u128, dy: u128, distance: i128) -> bool {
    let d = distance.unsigned_abs();
    squared(dx, dy) < wide_product(d, d)
}

/// Whether `a` and `b` stand nearer than `distance`, measured from edge to
/// edge and from corner to corner (Euclidean), as DRC measures a space
/// (the old relaxed_rules.py's `_closer`).
pub fn closer(a: &Rect, b: &Rect, distance: impl Into<i128>) -> bool {
    let (dx, dy) = offsets(a, b);
    nearer(dx, dy, distance.into())
}

/// How far apart `a` and `b` stand along x or along y, whichever is more,
/// as a spacing statement's check measures it (`_apart`).
pub fn apart(a: &Rect, b: &Rect) -> u128 {
    let (dx, dy) = offsets(a, b);
    dx.max(dy)
}

/// Whether `a` and `b` stand apart, neither overlapping nor touching
/// (`_apart_at_all`).
fn apart_at_all(a: &Rect, b: &Rect) -> bool {
    offsets(a, b) != (0, 0)
}

/// An added overlap whose diagonal is narrower than both metals
/// (`_narrow_corner`).
pub fn narrow_corner(a: &Rect, b: &Rect) -> bool {
    let width = i128::from(a.x1.min(b.x1)) - i128::from(a.x0.max(b.x0));
    let height = i128::from(a.y1.min(b.y1)) - i128::from(a.y0.max(b.y0));
    if width <= 0 || height <= 0 {
        return false;
    }
    let (aw, ah) = a.spans();
    let (bw, bh) = b.spans();
    if width >= aw.min(bw) || height >= ah.min(bh) {
        return false;
    }
    let least = aw.min(ah).min(bw).min(bh).unsigned_abs();
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
    // Each below the least, at most 2^64 - 1, so each square is within 128
    // bits; their sum past them is past the least's square.
    (width * width)
        .checked_add(height * height)
        .is_some_and(|sum| sum < least * least)
}

/// An int as a rectangle's edge, past 64 bits the OverflowError that
/// Python's `Rect` raised.
pub fn edge(value: i128) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| Failure::Edge(value))
}

/// The rectangle `(x0, y0, x1, y1)`, as Python's `Rect` makes it.
pub fn rect(x0: i128, y0: i128, x1: i128, y1: i128) -> Result<Rect, Failure> {
    Ok(Rect::checked(edge(x0)?, edge(y0)?, edge(x1)?, edge(y1)?)?)
}

/// The strip `nm` wide outside `r`'s `side` (the old relaxed_rules.py's `_strip`),
/// of a width that may pass 64 bits, as an extreme grid's split may.
pub fn strip(r: &Rect, side: Side, nm: impl Into<i128>) -> Result<Rect, Failure> {
    let (x0, y0, x1, y1) = (
        i128::from(r.x0),
        i128::from(r.y0),
        i128::from(r.x1),
        i128::from(r.y1),
    );
    let nm: i128 = nm.into();
    match side {
        Side::Left => rect(x0 - nm, y0, x0, y1),
        Side::Right => rect(x1, y0, x1 + nm, y1),
        Side::Bottom => rect(x0, y0 - nm, x1, y0),
        Side::Top => rect(x0, y1, x1, y1 + nm),
    }
}

/// `rect` grown by `by` on every side, as Python's `Rect.grown` grows it.
fn grown(rect: &Rect, by: i64) -> Result<Rect, Failure> {
    Ok(rect.checked_grown(by, by).ok_or(Failure::Past64Bits)??)
}

/// An int, past 64 bits where it is, as an argument that the rules take
/// in 64 bits.
pub fn argument(value: i128) -> Result<i64, Failure> {
    i64::try_from(value).map_err(|_| Failure::TooLarge)
}

/// The MOSFET markers of `tech` whose shapes in `near` wholly cover `rect`,
/// in the rules' order; empty where the PDK declares no MOSFET markers.
pub fn markers_covering<'t>(
    tech: &'t Tech,
    rect: &Rect,
    near: &Near,
) -> Result<Vec<&'t str>, Failure> {
    if tech.mos_markers().is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for m in tech.mos_markers() {
        let covering: Vec<Rect> = near
            .near(&[m.layer.as_str()], rect, 0)
            .into_iter()
            .filter(|s| s.rect.overlaps(rect))
            .map(|s| s.rect)
            .collect();
        if !covering.is_empty()
            && geometry::covered(rect, covering.iter().map(|r| Ok::<Rect, Failure>(*r)))?
        {
            found.push(m.layer.as_str());
        }
    }
    Ok(found)
}

/// The view of `tech` under the MOSFET markers in `near` covering `rect`;
/// None where no marker covers `rect` (or the PDK declares none), in which
/// case `tech` itself holds the view.
pub fn view_under(tech: &Tech, rect: &Rect, near: &Near) -> Result<Option<Tech>, Failure> {
    let markers = markers_covering(tech, rect, near)?;
    if markers.is_empty() {
        return Ok(None);
    }
    Ok(Some(tech.under(markers)?))
}

/// Larger `space(layer, None)` across the independent covering-marker views of
/// `a` and `b` in `near`.
pub fn pair_layer_space(
    tech: &Tech,
    layer: &str,
    a: &Rect,
    b: &Rect,
    near: &Near,
) -> Result<i64, Failure> {
    if tech.mos_markers().is_empty() {
        return Ok(tech.space(layer, None)?);
    }
    let view_a = view_under(tech, a, near)?;
    let tech_a = view_a.as_ref().unwrap_or(tech);
    let view_b = view_under(tech, b, near)?;
    let tech_b = view_b.as_ref().unwrap_or(tech);
    Ok(tech_a.space(layer, None)?.max(tech_b.space(layer, None)?))
}

/// Largest `space(layer, None)` across `tech` and every single-marker view
/// declared in `tech`; equal to `tech.space(layer, None)` when the PDK
/// declares no MOSFET markers.
pub fn max_layer_space(tech: &Tech, layer: &str) -> Result<i64, Failure> {
    let mut space = tech.space(layer, None)?;
    if !tech.mos_markers().is_empty() {
        for m in tech.mos_markers() {
            let view = tech.under([m.layer.as_str()])?;
            space = space.max(view.space(layer, None)?);
        }
    }
    Ok(space)
}

/// Whether `rect` on `layer` stays wholly inside every marker in `markers`
/// in `near` with at least each marker's enclosure for `layer`.
pub fn inside_markers(
    tech: &Tech,
    markers: &[&str],
    layer: &str,
    rect: &Rect,
    near: &Near,
) -> Result<bool, Failure> {
    for &marker in markers {
        let Some(m) = tech.mos_markers().iter().find(|m| m.layer == marker) else {
            continue;
        };
        let enc = match layer {
            "poly" => m.poly_enclosure_nm,
            "diff" | "tap" => m.diffusion_enclosure_nm,
            _ => 0,
        };
        let required = if enc > 0 { grown(rect, enc)? } else { *rect };
        let covering: Vec<Rect> = near
            .near(&[marker], &required, 0)
            .into_iter()
            .filter(|s| s.rect.overlaps(&required))
            .map(|s| s.rect)
            .collect();
        if covering.is_empty()
            || !geometry::covered(&required, covering.iter().map(|r| Ok::<Rect, Failure>(*r)))?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether any MOSFET marker band in `near` blocks `enlarged` beside `line`:
/// inside a band, `enlarged` must keep the marker's enclosure for `line.layer`;
/// outside a band, `enlarged` must stay outside it and keep `marker_space`.
fn marker_blocked(
    tech: &Tech,
    line: Metal<'_>,
    enlarged: &Rect,
    near: &Near,
) -> Result<Option<String>, Failure> {
    if tech.mos_markers().is_empty() {
        return Ok(None);
    }
    for m in tech.mos_markers() {
        let enc = match line.layer {
            "poly" => m.poly_enclosure_nm,
            "diff" | "tap" => m.diffusion_enclosure_nm,
            _ => 0,
        };
        let outside_space = tech.marker_space(&m.layer, line.layer)?;
        if enc == 0 && outside_space == 0 {
            continue;
        }
        let search = enc.max(outside_space);
        let m_rects: Vec<Rect> = near
            .near(&[m.layer.as_str()], enlarged, search)
            .into_iter()
            .map(|s| s.rect)
            .collect();
        if m_rects.is_empty() {
            continue;
        }
        let mut own: Vec<Rect> = Vec::new();
        let mut disjoint: Vec<Rect> = Vec::new();
        for group in geometry::regions(&m_rects) {
            let overlaps_line = group.iter().any(|&k| m_rects[k].overlaps(&line.rect));
            let target = if overlaps_line {
                &mut own
            } else {
                &mut disjoint
            };
            target.extend(group.into_iter().map(|k| m_rects[k]));
        }
        if !own.is_empty() {
            let line_inside = geometry::covered(
                &line.rect,
                own.iter()
                    .filter(|r| r.overlaps(&line.rect))
                    .map(|r| Ok::<Rect, Failure>(*r)),
            )?;
            if !line_inside {
                return Ok(Some(format!("{}'s enclosure", m.layer)));
            }
            let required = if enc > 0 {
                grown(enlarged, enc)?
            } else {
                *enlarged
            };
            let still_inside = geometry::covered(
                &required,
                own.iter()
                    .filter(|r| r.overlaps(&required))
                    .map(|r| Ok::<Rect, Failure>(*r)),
            )?;
            if !still_inside {
                return Ok(Some(format!("{}'s enclosure", m.layer)));
            }
        }
        if !disjoint.is_empty() {
            let too_close = disjoint.iter().any(|r| {
                (outside_space > 0 && closer(enlarged, r, outside_space))
                    || (enc > 0 && enlarged.overlaps(r))
            });
            if too_close {
                return Ok(Some(format!("{}'s spacing", m.layer)));
            }
        }
    }
    Ok(None)
}

/// How far from an addition on `layer` a shape can stop it
/// (the old relaxed_rules.py's `_reach`), of a `clearance` that may pass 64 bits,
/// as a space and an addition's sum may, Python's ints holding it whole.
pub fn reach(tech: &Tech, room: &Room, layer: &str, clearance: i128) -> Result<i128, Failure> {
    let mut space = tech.space(layer, None)?;
    let mut relaxed = tech.relaxed_space(layer, None, room.least)?.unwrap_or(0);
    if !tech.mos_markers().is_empty() {
        for m in tech.mos_markers() {
            let view = tech.under([m.layer.as_str()])?;
            space = space.max(view.space(layer, None)?);
            relaxed = relaxed.max(view.relaxed_space(layer, None, room.least)?.unwrap_or(0));
        }
    }
    let wide = tech.layer(layer)?.wide_space_nm;
    let separation = room
        .separations
        .iter()
        .map(|(_, nm)| *nm)
        .max()
        .unwrap_or(0);
    let base = room.capacitor_bases.most().unwrap_or(0);
    Ok(clearance
        .max(space.into())
        .max(relaxed.into())
        .max(wide.into())
        .max(separation.into())
        .max(base.into()))
}

/// The space at which the layout draws nets `a`'s and `b`'s metal apart on
/// `layer`: the rules' relaxed space between two nets, but the least where
/// an `allow_min_space` statement covers the pair, on a PDK without the figure,
/// or for one net (the old relaxed_rules.py's `drawn_space`).
pub fn drawn_space(
    tech: &Tech,
    room: &Room,
    layer: &str,
    a: &str,
    b: &str,
) -> Result<i64, Failure> {
    let relaxed = tech.relaxed_space(layer, None, room.least)?;
    match relaxed {
        Some(relaxed)
            if a != b
                && !a.is_empty()
                && !b.is_empty()
                && !room.allow_min_space.iter().any(|s| s.covers(a, b, layer)) =>
        {
            Ok(relaxed)
        }
        _ => Ok(tech.space(layer, None)?),
    }
}

/// The cuts that land on `layer` or stand on it (the old relaxed_rules.py's
/// `_cut_layers`), in the rules' order.
fn cut_layers<'t>(tech: &'t Tech, layer: &str) -> Vec<&'t str> {
    tech.pdk()
        .layout
        .cuts
        .iter()
        .filter(|cut| cut.below.iter().any(|b| b == layer) || cut.above == layer)
        .map(|cut| cut.name.as_str())
        .collect()
}

/// `rect`'s extent along an edge on `side` (as abutment.py's `_along` was).
fn along(rect: &Rect, side: Side) -> (i64, i64) {
    match side {
        Side::Top | Side::Bottom => (rect.x0, rect.x1),
        Side::Left | Side::Right => (rect.y0, rect.y1),
    }
}

/// Whether `enlarged` (originating from `origin` on `shape.layer`/`shape.net`)
/// comes closer to a side where the cell abuts its neighbours than its margin,
/// unless an eligible end on that side exempts it.
fn crowded(tech: &Tech, room: &Room, shape: Metal<'_>, origin: Rect) -> Result<bool, Failure> {
    let kept = margins::margins(
        tech,
        &[spacing::Shape {
            layer: shape.layer,
            rect: shape.rect,
            net: shape.net,
        }],
        room.least,
    )?;
    let keep = kept[0];
    for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
        if !room.abutting.contains(&side) {
            continue;
        }
        let edge = room.bbox.reach(side);
        if keep == 0 {
            continue;
        }
        let distance = (i128::from(edge) - i128::from(shape.rect.reach(side))).abs();
        if distance >= i128::from(keep) {
            continue;
        }
        let lets = if let Some(checked) = &room.checked_abutment {
            checked.allows_addition(side, edge, shape.layer, shape.net, &origin, &shape.rect)
        } else {
            let (lo, hi) = along(&shape.rect, side);
            room.allowed
                .iter()
                .filter(|(s, _)| *s == side)
                .flat_map(|(_, shapes)| shapes)
                .filter(|s| s.rect.reach(side) == edge)
                .any(|s| {
                    let (low, high) = along(&s.rect, side);
                    s.layer == shape.layer && s.net == shape.net && low <= lo && hi <= high
                })
        };
        if !lets {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What stops `strips` beside `line`, "" if nothing does (the old relaxed_rules.py's
/// `_blocker`): a gate that the metal keeps off; the room's bounds; a pin
/// of another net, the first by net; a shape near it, the first by net,
/// then layer, then the check that it fails (`stops`); else, where the
/// strips stand within a MIM capacitor's space of its bottom plate as its
/// decks grow it, that (`PLATE_SPACE`), last, so that what else stops them
/// keeps its words. A same-net shape that the addition would leave a notch
/// or a narrow corner beside stops it unless `same_net` is false. The
/// `clearance` may pass 64 bits, as a space and an addition's sum may.
pub fn blocker(
    tech: &Tech,
    room: &Room,
    line: Metal<'_>,
    strips: &[Rect],
    near: &Near,
    clearance: i128,
    same_net: bool,
) -> Result<String, Failure> {
    blocker_with_origin(
        tech, room, line.rect, line, strips, near, clearance, same_net,
    )
}

/// Like [`blocker`], carrying the originating pre-finishing conductor rectangle
/// `origin` into the checked abutting-edge margin test (used by end-pad and
/// notch-fill passes where `line` is the candidate addition itself).
#[allow(clippy::too_many_arguments)]
pub fn blocker_with_origin(
    tech: &Tech,
    room: &Room,
    origin: Rect,
    line: Metal<'_>,
    strips: &[Rect],
    near: &Near,
    clearance: i128,
    same_net: bool,
) -> Result<String, Failure> {
    let line_view = view_under(tech, &line.rect, near)?;
    let line_tech = line_view.as_ref().unwrap_or(tech);
    blocker_in(
        tech, line_tech, None, room, origin, line, strips, near, clearance, same_net, true, true,
        true,
    )
}

/// What stops simultaneous shape `a` against `b` alone, evaluating each shape
/// under its own independent covering-marker view from `near` and taking the
/// larger figure.
pub fn pair_blocker(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    b: Metal<'_>,
    near: &Near,
) -> Result<String, Failure> {
    pair_blocker_at(tech, room, a, &a.rect, b, &b.rect, near)
}

/// [`pair_blocker`] reading the covering markers for `a` at `a_site` and for
/// `b` at `b_site` (e.g., each end-cap strip's own gate).
pub fn pair_blocker_at(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    a_site: &Rect,
    b: Metal<'_>,
    b_site: &Rect,
    near: &Near,
) -> Result<String, Failure> {
    let view_a = view_under(tech, a_site, near)?;
    let tech_a = view_a.as_ref().unwrap_or(tech);
    let view_b = view_under(tech, b_site, near)?;
    let tech_b = view_b.as_ref().unwrap_or(tech);
    let clearance = tech_a
        .space(a.layer, None)?
        .max(tech_b.space(b.layer, None)?);
    let mut alone = Near::new();
    alone.add(Kept {
        layer: b.layer.to_string(),
        rect: b.rect,
        net: b.net.to_string(),
        relaxed_strip: false,
    });
    let why = blocker_in(
        tech,
        tech_a,
        Some(tech_b),
        room,
        a.rect,
        a,
        &[a.rect],
        &alone,
        clearance.into(),
        false,
        false,
        false,
        false,
    )?;
    if why.is_empty() && pair_wide_stub(tech, room, a, b, near)? {
        return Ok(WIDE_STUB_SPACE.into());
    }
    Ok(why)
}

#[allow(clippy::too_many_arguments)]
fn blocker_in(
    tech: &Tech,
    line_tech: &Tech,
    other_tech_override: Option<&Tech>,
    room: &Room,
    origin: Rect,
    line: Metal<'_>,
    strips: &[Rect],
    near: &Near,
    clearance: i128,
    same_net: bool,
    check_markers: bool,
    check_wide_stub: bool,
    check_abutting: bool,
) -> Result<String, Failure> {
    if strips.is_empty() {
        return Ok("no addition".into());
    }
    for gate in &room.keep_off {
        if !gate.nets.iter().any(|n| n == line.net) && strips.iter().any(|s| s.overlaps(&gate.rect))
        {
            return Ok("a matched gate that this metal keeps off".into());
        }
    }
    let enlarged = Rect::bounding(std::iter::once(line.rect).chain(strips.iter().copied()))
        .expect("the line and its strips");
    if !room.bbox.contains(&enlarged) {
        return Ok("the cell's box".into());
    }
    if check_abutting
        && !room.abutting.is_empty()
        && crowded(
            line_tech,
            room,
            Metal {
                layer: line.layer,
                rect: enlarged,
                net: line.net,
            },
            origin,
        )?
    {
        return Ok("the margin at an abutting edge".into());
    }
    let pin = room
        .pins
        .iter()
        .filter(|pin| {
            pin.layer == line.layer
                && pin.net != line.net
                && strips.iter().any(|s| s.overlaps(&pin.rect))
        })
        .map(|pin| pin.net.as_str())
        .min();
    if let Some(net) = pin {
        return Ok(format!("{net}'s pin"));
    }
    if !room.checked_sites.is_empty() {
        let mut inside_site = false;
        let mut kept_in_site = false;
        for site in &room.checked_sites {
            if site.region.single_rect().is_none()
                && site.layer == line.layer
                && site.net == line.net
                && site.region.contains_rect(&line.rect)
            {
                inside_site = true;
                if strips.iter().all(|s| site.region.contains_rect(s)) {
                    kept_in_site = true;
                    break;
                }
            }
        }
        if inside_site && !kept_in_site {
            return Ok("checked child access site boundary".into());
        }
    }
    let (width, height) = enlarged.spans();
    let required = clearance.max(
        line_tech
            .wide_space(line.layer, argument(width.min(height))?)?
            .into(),
    );
    let mut layers = vec![line.layer];
    layers.extend(cut_layers(tech, line.layer));
    let distance = reach(tech, room, line.layer, clearance)?;
    let mut found: Option<(String, String, u8, String)> = None;
    for other in near.near(&layers, &enlarged, distance) {
        if let Some((check, why)) = stops(
            tech,
            line_tech,
            other_tech_override,
            room,
            line,
            strips,
            &enlarged,
            required,
            other.metal(),
            same_net,
            near,
        )? {
            let candidate = (other.net.clone(), other.layer.clone(), check, why);
            if found.as_ref().is_none_or(|f| candidate < *f) {
                found = Some(candidate);
            }
        }
    }
    if let Some((_, _, _, why)) = found {
        return Ok(why);
    }
    if check_markers && let Some(why) = marker_blocked(tech, line, &enlarged, near)? {
        return Ok(why);
    }
    if near_plate(tech, room, line.layer, strips, near)? {
        return Ok(PLATE_SPACE.into());
    }
    if check_wide_stub && near_wide_stub(tech, room, line, strips, near)? {
        return Ok(WIDE_STUB_SPACE.into());
    }
    Ok(String::new())
}

/// Whether `other` stops `strips` beside `line` (`blocker`), with the
/// number of the check that it fails, of those that a shape of its net and
/// layer may fail, and its reason; None if it doesn't (the old relaxed_rules.py's
/// `_stops`).
#[allow(clippy::too_many_arguments)]
fn stops(
    tech: &Tech,
    line_tech: &Tech,
    other_tech_override: Option<&Tech>,
    room: &Room,
    line: Metal<'_>,
    strips: &[Rect],
    enlarged: &Rect,
    required: i128,
    other: Metal<'_>,
    same_net: bool,
    near: &Near,
) -> Result<Option<(u8, String)>, Failure> {
    if other.layer != line.layer {
        if other.net != line.net && strips.iter().any(|s| s.overlaps(&other.rect)) {
            return Ok(Some((0, format!("{}'s {}", other.net, other.layer))));
        }
        return Ok(None);
    }
    let other_view = if other_tech_override.is_none() {
        view_under(tech, &other.rect, near)?
    } else {
        None
    };
    let other_tech = other_tech_override.or(other_view.as_ref()).unwrap_or(tech);
    if other.net == line.net {
        if !same_net {
            return Ok(None);
        }
        if narrow_corner(enlarged, &other.rect) && !narrow_corner(&line.rect, &other.rect) {
            return Ok(Some((
                0,
                format!("a narrow corner with more of {}", line.net),
            )));
        }
        // Two pieces of one net that stand apart still keep the layer's
        // space, a notch where they join elsewhere, until the gap between
        // them is filled.
        let same_space = line_tech
            .space(line.layer, None)?
            .max(other_tech.space(other.layer, None)?)
            .max(room.base(line.layer, &line.rect))
            .max(room.base(other.layer, &other.rect));
        if apart_at_all(&line.rect, &other.rect) && closer(enlarged, &other.rect, same_space) {
            return Ok(Some((1, format!("a notch in {}", line.net))));
        }
        return Ok(None);
    }
    let drawn = drawn_space(line_tech, room, line.layer, line.net, other.net)?.max(drawn_space(
        other_tech,
        room,
        other.layer,
        line.net,
        other.net,
    )?);
    let (width, height) = other.rect.spans();
    let wide = other_tech.wide_space(other.layer, argument(width.min(height))?)?;
    let needed = required
        .max(drawn.into())
        .max(wide.into())
        .max(room.base(line.layer, &line.rect).into())
        .max(room.base(other.layer, &other.rect).into());
    if closer(enlarged, &other.rect, needed) {
        return Ok(Some((0, format!("{}'s {}", other.net, other.layer))));
    }
    let (a, b) = if line.net <= other.net {
        (line.net, other.net)
    } else {
        (other.net, line.net)
    };
    // A separation below 0, which no statement gives, no distance is under,
    // as Python compares them.
    let separation = room.separation(a, b, line.layer);
    if separation > 0 && apart(enlarged, &other.rect) < u128::from(separation.unsigned_abs()) {
        return Ok(Some((1, format!("the spacing stated between {a} and {b}"))));
    }
    Ok(None)
}

/// The part of `rect` within `reach`, which it overlaps (`_within`).
fn within(rect: &Rect, reach: &Rect) -> Rect {
    Rect::new(
        rect.x0.max(reach.x0),
        rect.y0.max(reach.y0),
        rect.x1.min(reach.x1),
        rect.y1.min(reach.y1),
    )
}

/// The parts of `rect` outside `reach`, as rectangles: `rect` itself where
/// it doesn't overlap the reach (`_outside`).
fn outside(rect: &Rect, reach: &Rect) -> Vec<Rect> {
    if !rect.overlaps(reach) {
        return vec![*rect];
    }
    let mut found = Vec::new();
    if rect.x0 < reach.x0 {
        found.push(Rect::new(rect.x0, rect.y0, reach.x0, rect.y1));
    }
    if reach.x1 < rect.x1 {
        found.push(Rect::new(reach.x1, rect.y0, rect.x1, rect.y1));
    }
    let (x0, x1) = (rect.x0.max(reach.x0), rect.x1.min(reach.x1));
    if rect.y0 < reach.y0 {
        found.push(Rect::new(x0, rect.y0, x1, reach.y0));
    }
    if reach.y1 < rect.y1 {
        found.push(Rect::new(x0, reach.y1, x1, rect.y1));
    }
    found
}

/// Whether the gap between `piece`, metal out of a bottom plate as its
/// decks grow it, and `region`, a region of the plate, which stand apart,
/// is all metal (`metal`), so that the two are of one piece of it
/// (the old relaxed_rules.py's `_gap_filled`): the gap spans the two's distance
/// along each axis where they stand apart and their common span along it
/// where they don't, a grid step either side of a line where they only
/// meet on one.
fn gap_filled(piece: &Rect, region: &Rect, metal: &[Rect], grid: i64) -> Result<bool, Failure> {
    let span = |a0: i64, a1: i64, b0: i64, b1: i64| -> (i128, i128) {
        let (low, high) = if a1 <= b0 {
            (a1, b0)
        } else if b1 <= a0 {
            (b1, a0)
        } else {
            (a0.max(b0), a1.min(b1))
        };
        let (low, high) = (i128::from(low), i128::from(high));
        if low == high {
            (low - i128::from(grid), high + i128::from(grid))
        } else {
            (low, high)
        }
    };
    let x = span(piece.x0, piece.x1, region.x0, region.x1);
    let y = span(piece.y0, piece.y1, region.y0, region.y1);
    let gap = rect(x.0, y.0, x.1, y.1)?;
    geometry::covered(&gap, metal.iter().map(|r| Ok::<Rect, Failure>(*r)))
}

/// A region of a bottom plate as its decks grow it, with the additions
/// that it owes its place in the plate to (the old relaxed_rules.py's `_Region`).
type Region = (Rect, BTreeSet<usize>);

/// The plate within `reach` as `pool` grows it from `parts`, the parts of
/// a bottom plate there (the old relaxed_rules.py's `_grow`): each item is metal of
/// the plate's layer and the addition that it is, None for metal drawn
/// before, and `place` gives an addition's layer and rectangle. Each item
/// within the reach that touches the plate, transitively, is a region of
/// it, owing the fewest additions on any path from the plate to it, the
/// item's own among them where it is one: the least fixed point, in which a
/// set shrinks while any path gives a smaller one. Two sets as small are
/// told apart by their additions' layers and rectangles, never by their
/// places in `pool`, and of two that tie the first found stays, as
/// Python's `min` keeps the first.
fn grow<'p>(
    reach: &Rect,
    parts: &[Rect],
    pool: &[(Rect, Option<usize>)],
    place: impl Fn(usize) -> (&'p str, Rect),
) -> (Vec<Region>, Vec<bool>) {
    type Rank<'p> = (usize, Vec<(&'p str, i64, i64, i64, i64)>);
    let rank = |owed: &BTreeSet<usize>| -> Rank<'p> {
        let mut places: Vec<(&str, i64, i64, i64, i64)> = owed
            .iter()
            .map(|&i| {
                let (layer, r) = place(i);
                (layer, r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        places.sort();
        (owed.len(), places)
    };
    let inside: Vec<Option<Rect>> = pool
        .iter()
        .map(|(r, _)| r.overlaps(reach).then(|| within(r, reach)))
        .collect();
    let on_plate: Vec<bool> = inside
        .iter()
        .map(|cell| {
            cell.as_ref()
                .is_some_and(|c| parts.iter().any(|part| c.touches(part)))
        })
        .collect();
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); pool.len()];
    for (i, cell) in inside.iter().enumerate() {
        let Some(cell) = cell else {
            continue;
        };
        for (j, other) in inside.iter().enumerate().skip(i + 1) {
            if other.as_ref().is_some_and(|o| cell.touches(o)) {
                beside[i].push(j);
                beside[j].push(i);
            }
        }
    }
    let mut owed: Vec<Option<BTreeSet<usize>>> = vec![None; pool.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for (i, (_, owner)) in pool.iter().enumerate() {
            if inside[i].is_none() {
                continue;
            }
            let mut paths: Vec<BTreeSet<usize>> = Vec::new();
            if on_plate[i] {
                paths.push(BTreeSet::new());
            }
            paths.extend(beside[i].iter().filter_map(|&j| owed[j].clone()));
            let mut best: Option<(Rank<'p>, BTreeSet<usize>)> = None;
            for path in paths {
                let ranked = rank(&path);
                if best.as_ref().is_none_or(|(b, _)| ranked < *b) {
                    best = Some((ranked, path));
                }
            }
            let Some((_, mut best)) = best else {
                continue;
            };
            if let Some(owner) = owner {
                best.insert(*owner);
            }
            let better = match &owed[i] {
                None => true,
                Some(known) => rank(&best) < rank(known),
            };
            if better {
                owed[i] = Some(best);
                changed = true;
            }
        }
    }
    let mut regions: Vec<Region> = parts.iter().map(|part| (*part, BTreeSet::new())).collect();
    for (cell, o) in inside.iter().zip(&owed) {
        if let (Some(cell), Some(o)) = (cell, o) {
            regions.push((*cell, o.clone()));
        }
    }
    let grows = owed.iter().map(Option::is_some).collect();
    (regions, grows)
}

/// The additions that each pair of a piece of other metal and a region of
/// the plate within `reach` (`grow`) that breaks the capacitor's `space`
/// owes itself to, given to `visit` in Python's order until it returns
/// true (the old relaxed_rules.py's `_plate_pairs`): the piece's addition, the rest
/// of an item out of the plate, the whole item where none of it is plate,
/// and what the region owes. A pair that owes nothing is the geometry's
/// before G13; a piece that touches the region, or whose gap to it is all
/// metal (`gap_filled`), breaks nothing. Whether `visit` stopped it.
fn plate_pairs(
    reach: &Rect,
    space: i64,
    grid: i64,
    pool: &[(Rect, Option<usize>)],
    regions: &[Region],
    grown: &[bool],
    mut visit: impl FnMut(BTreeSet<usize>) -> bool,
) -> Result<bool, Failure> {
    let metal: Vec<Rect> = pool.iter().map(|(r, _)| *r).collect();
    for ((r, owner), plate) in pool.iter().zip(grown) {
        let pieces = if *plate { outside(r, reach) } else { vec![*r] };
        for piece in pieces {
            for (region, owed) in regions {
                let mut involved = owed.clone();
                if let Some(owner) = owner {
                    involved.insert(*owner);
                }
                if involved.is_empty() {
                    continue;
                }
                let (dx, dy) = offsets(&piece, region);
                if (dx, dy) == (0, 0) || !nearer(dx, dy, space.into()) {
                    continue;
                }
                if !gap_filled(&piece, region, &metal, grid)? && visit(involved) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

/// Whether `rects`, metal that G13 would add on `layer`, would stand nearer
/// a MIM capacitor's bottom plate as its decks grow it than the capacitor's
/// space, or would grow the plate nearer metal already drawn (`near`),
/// whatever its net (the old relaxed_rules.py's `_near_plate`): within each reach,
/// the plate is its parts and the metal within the reach that touches
/// them, transitively, of `rects` and of `near` and of the metal drawn
/// before (`Room::plate_metal`).
///
/// It reads the reaches of the layer's plates in their order, as each
/// plate's reaches come, but only those that an addition can stand in a
/// pair in (`Reach::reached_by`), which the plates' index gives among
/// others; the rest find nothing. The reach grown by the space fails,
/// where it does, only where the layer has metal drawn near the plates, as
/// the whole reading grew it for each such shape: so the first reach of
/// the layer that fails, read or not, fails the reading where it comes.
/// The metal drawn near the plates is that of the layer that overlaps the
/// grown reach, in its order, which its index gives among others.
pub fn near_plate(
    tech: &Tech,
    room: &Room,
    layer: &str,
    rects: &[Rect],
    near: &Near,
) -> Result<bool, Failure> {
    let Some(plates) = room.deck_plates.layers().get(layer) else {
        return Ok(false);
    };
    let has_metal = room.plate_metal.has(layer);
    let failure = plates.failure.as_ref().filter(|_| has_metal);
    let mut candidates: Vec<usize> = Vec::new();
    for r in rects {
        // Every reach whose bounds stand nearer than its space along x,
        // which the largest space covers, and perhaps others.
        plates.xs.within(
            i128::from(r.x0) - plates.most,
            i128::from(r.x1) + plates.most,
            |k| candidates.push(k),
        );
    }
    candidates.sort_unstable();
    candidates.dedup();
    for k in candidates {
        if let Some((at, failure)) = failure
            && k >= *at
        {
            return Err(failure.clone());
        }
        #[cfg(test)]
        count(&REACHES_READ);
        let held = &plates.reaches[k];
        if !held.reached_by(rects) {
            continue;
        }
        #[cfg(test)]
        count(&REACHES_GROWN);
        let (reach, space) = (held.reach, held.space);
        let mut existing: Vec<Rect> = Vec::new();
        let mut seen: HashSet<Rect> = HashSet::new();
        if has_metal {
            let window = held.window.clone()?;
            for rect in room.plate_metal.overlapping(layer, &window) {
                if seen.insert(rect) {
                    existing.push(rect);
                }
            }
        }
        for s in near.near(&[layer], &reach, space) {
            if seen.insert(s.rect) {
                existing.push(s.rect);
            }
        }
        let pool: Vec<(Rect, Option<usize>)> = rects
            .iter()
            .enumerate()
            .map(|(i, r)| (*r, Some(i)))
            .chain(existing.iter().map(|r| (*r, None)))
            .collect();
        let (grown_regions, grows) = grow(&reach, &held.parts, &pool, |i| (layer, rects[i]));
        if plate_pairs(
            &reach,
            space,
            tech.grid(),
            &pool,
            &grown_regions,
            &grows,
            |_| true,
        )? {
            return Ok(true);
        }
    }
    if let Some((_, failure)) = failure {
        return Err(failure.clone());
    }
    Ok(false)
}

/// The additions, by their place in `added`, that stand in a violation of a
/// MIM capacitor's space between its bottom plate as its decks grow it and
/// the other metal of its layer, read on the geometry that G13 leaves, the
/// metal drawn before (`Room::plate_metal`) and every addition alike
/// (the old relaxed_rules.py's `_plate_breaks`), in ascending order: every addition
/// that such a pair owes itself to, the piece's and those that grew the
/// region, with every addition of the same layer and rectangle as one of
/// them, as those are one metal.
pub fn plate_breaks(tech: &Tech, room: &Room, added: &[Metal<'_>]) -> Result<Vec<usize>, Failure> {
    let mut broken: BTreeSet<usize> = BTreeSet::new();
    let grid = tech.grid();
    for plate in room.deck_plates.iter() {
        let (layer, space) = (plate.layer.as_str(), plate.space);
        for reach in plate.reaches() {
            let window = grown(&reach, space)?;
            let mut pool: Vec<(Rect, Option<usize>)> = room
                .plate_metal
                .iter()
                .filter(|s| s.layer == layer && s.rect.overlaps(&window))
                .map(|s| (s.rect, None))
                .collect();
            pool.extend(
                added
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.layer == layer && s.rect.overlaps(&window))
                    .map(|(i, s)| (s.rect, Some(i))),
            );
            if pool.iter().all(|(_, owner)| owner.is_none()) {
                continue;
            }
            let parts: Vec<Rect> = plate
                .parts
                .iter()
                .filter(|(_, r)| *r == reach)
                .map(|(part, _)| *part)
                .collect();
            let (regions, grows) = grow(&reach, &parts, &pool, |i| (added[i].layer, added[i].rect));
            plate_pairs(&reach, space, grid, &pool, &regions, &grows, |involved| {
                broken.extend(involved);
                false
            })?;
        }
    }
    let mut result: BTreeSet<usize> = BTreeSet::new();
    for &i in &broken {
        let (layer, r) = (added[i].layer, added[i].rect);
        result.extend(
            added
                .iter()
                .enumerate()
                .filter(|(_, s)| s.layer == layer && s.rect == r)
                .map(|(j, _)| j),
        );
    }
    Ok(result.into_iter().collect())
}

/// Whether `strips`, metal that G13 would add beside `line`, would stand
/// nearer a wide piece's held stub than the layer's wide-metal space, or
/// would attach to a wide piece of its net and create a held edge nearer
/// another shape in `near` (whatever its net, outside the piece) than that
/// space, or would stand nearer an earlier-round / competing addition in
/// `near` that attaches to a wide piece. All wide-metal rule semantics
/// (`Tech::wide_stubs`, halos, and `pdk_halo`) live in `spacing::WideZone`.
pub fn near_wide_stub(
    tech: &Tech,
    room: &Room,
    line: Metal<'_>,
    strips: &[Rect],
    near: &Near,
) -> Result<bool, Failure> {
    if strips.is_empty() || room.wide_metal.is_empty() {
        return Ok(false);
    }
    if tech.wide_stubs(line.layer)? == tech::WideStubs::Region {
        return Ok(false);
    }
    let Some(layer_wide) = room.wide_metal.layers(tech)?.get(line.layer) else {
        return Ok(false);
    };
    let Some(strips_bbox) = Rect::bounding(strips.iter().copied()) else {
        return Ok(false);
    };
    // Zones of `line.net` that `strips` joins (directly, or transitively
    // through touching same-net non-member shapes in `near`).
    let mut start_seeds: Vec<Rect> = strips.to_vec();
    if !line.net.is_empty()
        && layer_wide.nets.contains(line.net)
        && !start_seeds.contains(&line.rect)
        && strips.iter().any(|s| s.touches(&line.rect))
        && !is_zone_member(layer_wide, line.net, &line.rect)
    {
        start_seeds.push(line.rect);
    }
    let (attached_zones, attached_chain) =
        zones_reached_by(layer_wide, near, line.layer, line.net, &start_seeds);
    // Check A: `strips` against pre-existing held stub edges of any zone it
    // does not join (another net, or a disconnected piece of the same net).
    let mut reach_seeds: Vec<Rect> = strips.to_vec();
    if !reach_seeds.contains(&line.rect) && strips.iter().any(|s| s.touches(&line.rect)) {
        reach_seeds.push(line.rect);
    }
    let mut merged_zones: Vec<usize> = Vec::new();
    let mut held_candidates: Vec<usize> = Vec::new();
    for s in strips {
        layer_wide.held_xs.within(
            i128::from(s.x0) - layer_wide.most_space,
            i128::from(s.x1) + layer_wide.most_space,
            |idx| held_candidates.push(layer_wide.held_zones[idx]),
        );
    }
    held_candidates.sort_unstable();
    held_candidates.dedup();
    for k in held_candidates {
        if attached_zones.binary_search(&k).is_ok() {
            continue;
        }
        let zone = &layer_wide.zones[k];
        if strips.iter().any(|s| zone.blocks_other(s)) {
            if zone.net() == line.net
                && !attached_zones.is_empty()
                && same_net_reaches_zone_collect(
                    near,
                    line.layer,
                    line.net,
                    &reach_seeds,
                    zone,
                    &[],
                    &mut Vec::new(),
                )
            {
                merged_zones.push(k);
                continue;
            }
            return Ok(true);
        }
    }
    // Check B: `strips` attaching to a wide piece of `line.net`, creating a
    // new held edge nearer a shape in `near` outside that piece than the
    // wide-metal space.
    let chain_set: HashSet<Rect> = attached_chain.iter().copied().collect();
    for &k in &attached_zones {
        let zone = &layer_wide.zones[k];
        let mut attached: Vec<Rect> = strips.to_vec();
        if !zone.has_member(&line.rect)
            && !attached.contains(&line.rect)
            && strips.iter().any(|s| s.touches(&line.rect))
        {
            attached.push(line.rect);
        }
        let attached_bbox =
            Rect::bounding(attached.iter().copied()).expect("attached is non-empty");
        let mut extra_same: Vec<Rect> = attached_chain
            .iter()
            .copied()
            .filter(|r| !attached.contains(r))
            .collect();
        let mut same_net_others: Vec<Rect> = Vec::new();
        let mut others: Vec<Rect> = Vec::new();
        for s in near.near(&[line.layer], &attached_bbox, zone.space()) {
            if s.net == zone.net() {
                if zone.has_member(&s.rect)
                    || attached.contains(&s.rect)
                    || chain_set.contains(&s.rect)
                {
                    continue;
                }
                if zone.touches(&s.rect) {
                    if attached.iter().any(|a| a.touches(&s.rect)) {
                        extra_same.push(s.rect);
                    }
                    continue;
                }
                if attached.iter().any(|a| a.touches(&s.rect)) {
                    extra_same.push(s.rect);
                    continue;
                }
                same_net_others.push(s.rect);
                continue;
            }
            others.push(s.rect);
        }
        // Only when a same-net candidate falls within `zone.space()` of
        // `attached`, resolve transitive connectivity through touching same-net
        // shapes in `near` so a bridge does not reject spacing to metal it just
        // joined to `zone`.
        if !same_net_others.is_empty() {
            let mut known: HashMap<Rect, bool> = HashMap::new();
            for candidate in same_net_others {
                let connected = if let Some(&cached) = known.get(&candidate) {
                    cached
                } else {
                    let mut seen: Vec<Rect> = vec![candidate];
                    let hit = same_net_reaches_zone_collect(
                        near,
                        line.layer,
                        zone.net(),
                        &[candidate],
                        zone,
                        &attached,
                        &mut seen,
                    );
                    for r in seen {
                        known.insert(r, hit);
                    }
                    hit
                };
                if !connected {
                    others.push(candidate);
                }
            }
        }
        if zone.blocks_attached(&attached, &extra_same, &others) {
            return Ok(true);
        }
    }
    // Check C: `strips` against an earlier-round or competing addition in
    // `near` that attaches (directly or transitively) to a wide piece of its
    // net (not yet a pre-pass member of that zone).
    let mut seen_other: HashSet<(String, Rect)> = HashSet::new();
    let mut by_zone: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
    for other in near.near(&[line.layer], &strips_bbox, layer_wide.most_space) {
        if other.net.is_empty() || !layer_wide.nets.contains(&other.net) {
            continue;
        }
        if other.net == line.net && strips.iter().any(|s| s.touches(&other.rect)) {
            continue;
        }
        if !seen_other.insert((other.net.clone(), other.rect)) {
            continue;
        }
        // Pre-existing members of a wide zone were already checked by Check A.
        if is_zone_member(layer_wide, &other.net, &other.rect) {
            continue;
        }
        let (zones_of_other, mut chain) =
            zones_reached_by(layer_wide, near, line.layer, &other.net, &[other.rect]);
        for &r in &chain {
            seen_other.insert((other.net.clone(), r));
        }
        if zones_of_other.is_empty() {
            continue;
        }
        if zones_of_other
            .iter()
            .any(|k| attached_zones.binary_search(k).is_ok() || merged_zones.contains(k))
        {
            continue;
        }
        chain.push(other.rect);
        for k in zones_of_other {
            by_zone.entry(k).or_default().extend(chain.iter().copied());
        }
    }
    for (k, mut attached_other) in by_zone {
        attached_other.sort_unstable();
        attached_other.dedup();
        let zone = &layer_wide.zones[k];
        if zone.blocks_attached(&attached_other, &[], strips) {
            if zone.net() == line.net
                && !attached_zones.is_empty()
                && same_net_reaches_zone_collect(
                    near,
                    line.layer,
                    line.net,
                    &reach_seeds,
                    zone,
                    &[],
                    &mut Vec::new(),
                )
            {
                continue;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether adding simultaneous shapes `a` and `b` creates a wide-metal stub
/// spacing violation between them, resolving each shape's attachment and
/// same-net connectivity through `near` (symmetric in `a` and `b`).
pub fn pair_wide_stub(
    tech: &Tech,
    room: &Room,
    a: Metal<'_>,
    b: Metal<'_>,
    near: &Near,
) -> Result<bool, Failure> {
    pair_strips_wide_stub(tech, room, a, &[a.rect], b, &[b.rect], near)
}

/// [`pair_wide_stub`] for two simultaneous strip sets (`strips_a` beside
/// `line_a`, `strips_b` beside `line_b`), symmetric in `a` and `b`.
pub fn pair_strips_wide_stub(
    tech: &Tech,
    room: &Room,
    line_a: Metal<'_>,
    strips_a: &[Rect],
    line_b: Metal<'_>,
    strips_b: &[Rect],
    near: &Near,
) -> Result<bool, Failure> {
    if strips_a.is_empty()
        || strips_b.is_empty()
        || line_a.layer != line_b.layer
        || room.wide_metal.is_empty()
    {
        return Ok(false);
    }
    if tech.wide_stubs(line_a.layer)? == tech::WideStubs::Region {
        return Ok(false);
    }
    let Some(layer_wide) = room.wide_metal.layers(tech)?.get(line_a.layer) else {
        return Ok(false);
    };
    // Conservative O(1) bounds check before building seeds or scanning wide
    // zones: `seeds_a ⊆ {line_a.rect} ∪ strips_a`, so distant pairs never
    // touch `member_xs` or `near`.
    let most = layer_wide.most_space.unsigned_abs();
    let outer_a = Rect::bounding(std::iter::once(line_a.rect).chain(strips_a.iter().copied()))
        .expect("strips_a is non-empty");
    let outer_b = Rect::bounding(std::iter::once(line_b.rect).chain(strips_b.iter().copied()))
        .expect("strips_b is non-empty");
    let (dx, dy) = offsets(&outer_a, &outer_b);
    if dx >= most || dy >= most {
        return Ok(false);
    }
    let build_seeds = |line: Metal<'_>, strips: &[Rect]| -> Vec<Rect> {
        let mut seeds: Vec<Rect> = strips.to_vec();
        if !line.net.is_empty()
            && layer_wide.nets.contains(line.net)
            && !seeds.contains(&line.rect)
            && strips.iter().any(|s| s.touches(&line.rect))
            && !is_zone_member(layer_wide, line.net, &line.rect)
        {
            seeds.push(line.rect);
        }
        seeds
    };
    let seeds_a = build_seeds(line_a, strips_a);
    let seeds_b = build_seeds(line_b, strips_b);
    if !line_a.net.is_empty()
        && line_a.net == line_b.net
        && seeds_a
            .iter()
            .any(|ra| seeds_b.iter().any(|rb| ra.touches(rb)))
    {
        return Ok(false);
    }
    let (Some(bbox_a), Some(bbox_b)) = (
        Rect::bounding(seeds_a.iter().copied()),
        Rect::bounding(seeds_b.iter().copied()),
    ) else {
        return Ok(false);
    };
    let (dx, dy) = offsets(&bbox_a, &bbox_b);
    if dx >= most || dy >= most {
        return Ok(false);
    }
    let (zones_a, chain_a) = zones_reached_by(layer_wide, near, line_a.layer, line_a.net, &seeds_a);
    let (zones_b, chain_b) = zones_reached_by(layer_wide, near, line_b.layer, line_b.net, &seeds_b);
    if zones_a.is_empty() && zones_b.is_empty() {
        return Ok(false);
    }
    if !line_a.net.is_empty() && line_a.net == line_b.net {
        if zones_a.iter().any(|k| zones_b.binary_search(k).is_ok()) {
            return Ok(false);
        }
        if !zones_a.is_empty() && !zones_b.is_empty() {
            let mut reach_seeds: Vec<Rect> = strips_a.to_vec();
            if !reach_seeds.contains(&line_a.rect)
                && strips_a.iter().any(|s| s.touches(&line_a.rect))
            {
                reach_seeds.push(line_a.rect);
            }
            if same_net_reaches_any_zone(
                near,
                line_a.layer,
                line_a.net,
                &reach_seeds,
                layer_wide,
                &zones_b,
            ) {
                return Ok(false);
            }
        }
    }
    let check_side = |zones: &[usize],
                      chain: &[Rect],
                      line: Metal<'_>,
                      strips: &[Rect],
                      others: &[Rect]|
     -> bool {
        for &k in zones {
            let zone = &layer_wide.zones[k];
            let mut attached: Vec<Rect> = strips.to_vec();
            if !zone.has_member(&line.rect)
                && !attached.contains(&line.rect)
                && strips.iter().any(|s| s.touches(&line.rect))
            {
                attached.push(line.rect);
            }
            let extra_same: Vec<Rect> = chain
                .iter()
                .copied()
                .filter(|r| !attached.contains(r))
                .collect();
            if zone.blocks_attached(&attached, &extra_same, others) {
                return true;
            }
        }
        false
    };
    if check_side(&zones_a, &chain_a, line_a, strips_a, strips_b)
        || check_side(&zones_b, &chain_b, line_b, strips_b, strips_a)
    {
        return Ok(true);
    }
    Ok(false)
}

/// Whether any shape in `starts` reaches any zone in `targets` through touching
/// shapes of `net` on `layer` in `near` (traversing through zone members as
/// well, used only on the slow path when two distinct same-net wide zones
/// stand within `most_space`).
fn same_net_reaches_any_zone(
    near: &Near,
    layer: &str,
    net: &str,
    starts: &[Rect],
    layer_wide: &LayerWide,
    targets: &[usize],
) -> bool {
    let mut visited: HashSet<Rect> = starts.iter().copied().collect();
    let mut queue: VecDeque<Rect> = starts.iter().copied().collect();
    while let Some(cur) = queue.pop_front() {
        for n in near.near(&[layer], &cur, 0) {
            if n.net != net || !n.rect.touches(&cur) {
                continue;
            }
            if targets.iter().any(|&k| {
                let z = &layer_wide.zones[k];
                z.has_member(&n.rect) || z.touches(&n.rect)
            }) {
                return true;
            }
            if visited.insert(n.rect) {
                queue.push_back(n.rect);
            }
        }
    }
    false
}

/// Whether `rect` is already a pre-pass member of any wide zone of `net` in
/// `layer_wide`.
fn is_zone_member(layer_wide: &LayerWide, net: &str, rect: &Rect) -> bool {
    let mut member = false;
    layer_wide
        .member_xs
        .within(i128::from(rect.x0) - 1, i128::from(rect.x1) + 1, |k| {
            #[cfg(test)]
            count(&WIDE_MEMBER_CHECKS);
            if !member {
                let zone = &layer_wide.zones[k];
                if zone.net() == net && zone.has_member(rect) {
                    member = true;
                }
            }
        });
    member
}

/// Wide zones of `net` on `layer` reachable from `seeds` through zero or more
/// touching non-member shapes of `net` in `near`, together with those visited
/// non-member shapes (excluding `seeds`). Stops expanding at pre-pass zone
/// members so large pre-existing wide pieces are never walked.
fn zones_reached_by(
    layer_wide: &LayerWide,
    near: &Near,
    layer: &str,
    net: &str,
    seeds: &[Rect],
) -> (Vec<usize>, Vec<Rect>) {
    if net.is_empty() || !layer_wide.nets.contains(net) {
        return (Vec::new(), Vec::new());
    }
    let mut zones: Vec<usize> = Vec::new();
    let mut chain: Vec<Rect> = Vec::new();
    let mut visited: HashSet<Rect> = seeds.iter().copied().collect();
    let mut queue: VecDeque<Rect> = seeds.iter().copied().collect();
    while let Some(cur) = queue.pop_front() {
        #[cfg(test)]
        count(&WIDE_REACH_STEPS);
        layer_wide
            .member_xs
            .within(i128::from(cur.x0) - 1, i128::from(cur.x1) + 1, |k| {
                let zone = &layer_wide.zones[k];
                if zone.net() == net && zone.touches(&cur) {
                    zones.push(k);
                }
            });
        for n in near.near(&[layer], &cur, 0) {
            if n.net != net || !n.rect.touches(&cur) {
                continue;
            }
            let mut member = false;
            layer_wide.member_xs.within(
                i128::from(n.rect.x0) - 1,
                i128::from(n.rect.x1) + 1,
                |k| {
                    let zone = &layer_wide.zones[k];
                    if zone.net() == net && zone.has_member(&n.rect) {
                        zones.push(k);
                        member = true;
                    }
                },
            );
            if member {
                continue;
            }
            if visited.insert(n.rect) {
                chain.push(n.rect);
                queue.push_back(n.rect);
            }
        }
    }
    zones.sort_unstable();
    zones.dedup();
    (zones, chain)
}

fn same_net_reaches_zone_collect(
    near: &Near,
    layer: &str,
    net: &str,
    starts: &[Rect],
    zone: &spacing::WideZone,
    targets: &[Rect],
    seen: &mut Vec<Rect>,
) -> bool {
    let mut visited: HashSet<Rect> = starts.iter().copied().collect();
    let mut queue: VecDeque<Rect> = starts.iter().copied().collect();
    while let Some(cur) = queue.pop_front() {
        for n in near.near(&[layer], &cur, 0) {
            if n.net != net || !n.rect.touches(&cur) {
                continue;
            }
            if zone.has_member(&n.rect)
                || zone.touches(&n.rect)
                || targets.iter().any(|t| t.touches(&n.rect))
            {
                return true;
            }
            if visited.insert(n.rect) {
                seen.push(n.rect);
                queue.push_back(n.rect);
            }
        }
    }
    false
}

/// Touching adjacency list for `rects`, built by an x-sweep.
fn touching_graph(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&k| rects[k].x0);
    let mut beside: Vec<Vec<usize>> = vec![Vec::new(); rects.len()];
    for (n, &a) in order.iter().enumerate() {
        for &b in &order[n + 1..] {
            if rects[b].x0 > rects[a].x1 {
                break;
            }
            if rects[a].touches(&rects[b]) {
                beside[a].push(b);
                beside[b].push(a);
            }
        }
    }
    beside
}

/// 0-1 BFS distances (minimum number of added shapes, where `is_added[i]`
/// costs 1 and pre-existing shapes cost 0) from `seeds` across `beside`.
fn bridge_distances(beside: &[Vec<usize>], is_added: &[bool], seeds: &[bool]) -> Vec<usize> {
    let mut dist: Vec<usize> = vec![usize::MAX; beside.len()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (i, &seed) in seeds.iter().enumerate() {
        if seed {
            dist[i] = 0;
            queue.push_front(i);
        }
    }
    while let Some(u) = queue.pop_front() {
        let du = dist[u];
        for &v in &beside[u] {
            let step = usize::from(is_added[v]);
            let cand = du + step;
            if cand < dist[v] {
                dist[v] = cand;
                if step == 0 {
                    queue.push_front(v);
                } else {
                    queue.push_back(v);
                }
            }
        }
    }
    dist
}

/// The additions, by their place in `added`, that introduce a violation of
/// `spacing::wide_stubs` on the geometry that G13 leaves (`Room::wide_metal`
/// together with `added`), in ascending order, ignoring pairs that already
/// violated the rule at the same or a smaller distance before G13, attributing
/// all owners of each violating edge and the union of all minimum-addition
/// bridge paths (so withdrawal is both order-independent and mirror-invariant),
/// and expanding each blamed addition to every addition of the same layer,
/// rectangle and net (analogous to `plate_breaks`).
pub fn wide_stub_breaks(
    tech: &Tech,
    room: &Room,
    added: &[Metal<'_>],
) -> Result<Vec<usize>, Failure> {
    if added.is_empty() {
        return Ok(Vec::new());
    }
    let mut active_layers: BTreeSet<&str> = BTreeSet::new();
    for s in added {
        if tech.wide_stubs(s.layer)? != tech::WideStubs::Region {
            active_layers.insert(s.layer);
        }
    }
    if active_layers.is_empty() {
        return Ok(Vec::new());
    }
    let mut base: Vec<spacing::Shape<'_>> = Vec::new();
    for s in room.wide_metal.iter() {
        if active_layers.contains(s.layer.as_str()) {
            base.push(spacing::Shape {
                layer: &s.layer,
                rect: s.rect,
                net: &s.net,
            });
        }
    }
    let base_len = base.len();
    let mut active_added: Vec<usize> = Vec::new();
    let mut combined: Vec<spacing::Shape<'_>> = base.clone();
    for (i, s) in added.iter().enumerate() {
        if active_layers.contains(s.layer) {
            active_added.push(i);
            combined.push(spacing::Shape {
                layer: s.layer,
                rect: s.rect,
                net: s.net,
            });
        }
    }
    let after = spacing::wide_piece_reports(tech, &combined)?;
    if after.is_empty() {
        return Ok(Vec::new());
    }
    let before: HashMap<(usize, usize), u128> = if base.is_empty() {
        HashMap::new()
    } else {
        let mut map: HashMap<(usize, usize), u128> = HashMap::new();
        for piece in spacing::wide_piece_reports(tech, &base)? {
            for f in piece.findings {
                for s in f.stubs {
                    map.entry((s, f.other))
                        .and_modify(|sq| *sq = (*sq).min(f.squared))
                        .or_insert(f.squared);
                }
            }
        }
        map
    };
    let mut broken: BTreeSet<usize> = BTreeSet::new();
    for piece in &after {
        let new_findings: Vec<&spacing::WideStubFinding> = piece
            .findings
            .iter()
            .filter(|f| {
                !(f.other < base_len
                    && f.stubs.iter().any(|&s| {
                        s < base_len && before.get(&(s, f.other)).is_some_and(|&sq| sq <= f.squared)
                    }))
            })
            .collect();
        if new_findings.is_empty() {
            continue;
        }
        let layer = combined[piece.wide].layer;
        let base_rects: Vec<Rect> = piece
            .members
            .iter()
            .filter(|&&m| m < base_len)
            .map(|&m| combined[m].rect)
            .collect();
        let base_region = spacing::wide_region(tech, layer, &base_rects)?;
        let n = piece.members.len();
        let mut pos_of: HashMap<usize, usize> = HashMap::with_capacity(n);
        let mut member_rects: Vec<Rect> = Vec::with_capacity(n);
        let mut is_added: Vec<bool> = Vec::with_capacity(n);
        for (pos, &m) in piece.members.iter().enumerate() {
            pos_of.insert(m, pos);
            member_rects.push(combined[m].rect);
            is_added.push(m >= base_len);
        }
        let (beside, dist) = if !base_region.is_empty() {
            let beside = touching_graph(&member_rects);
            let seeds: Vec<bool> = piece
                .members
                .iter()
                .map(|&m| m < base_len && base_region.iter().any(|r| combined[m].rect.overlaps(r)))
                .collect();
            let dist = bridge_distances(&beside, &is_added, &seeds);
            (beside, dist)
        } else {
            (Vec::new(), Vec::new())
        };
        let mut visited: Vec<bool> = vec![false; n];
        let mut back_queue: Vec<usize> = Vec::new();
        let mut needs_region_blame = false;
        for f in new_findings {
            let mut blamed_this = false;
            if f.other >= base_len {
                broken.insert(active_added[f.other - base_len]);
                blamed_this = true;
            }
            for &s in &f.stubs {
                if s >= base_len {
                    broken.insert(active_added[s - base_len]);
                    blamed_this = true;
                }
                if !dist.is_empty()
                    && let Some(&pos) = pos_of.get(&s)
                    && dist[pos] > 0
                    && dist[pos] < usize::MAX
                {
                    if !visited[pos] {
                        visited[pos] = true;
                        back_queue.push(pos);
                    }
                    blamed_this = true;
                }
            }
            if !blamed_this {
                needs_region_blame = true;
            }
        }
        // Trace back along every minimum-addition path from all flagged stubs
        // in O(V + E) total for the piece (order-independent and mirror-invariant).
        while let Some(v) = back_queue.pop() {
            let step = usize::from(is_added[v]);
            if is_added[v] {
                broken.insert(active_added[piece.members[v] - base_len]);
            }
            if dist[v] == 0 {
                continue;
            }
            let want = dist[v] - step;
            for &u in &beside[v] {
                if dist[u] == want && !visited[u] {
                    visited[u] = true;
                    back_queue.push(u);
                }
            }
        }
        if needs_region_blame {
            let mut region_blamed = false;
            for &m in &piece.members {
                if m >= base_len && piece.region.iter().any(|r| combined[m].rect.overlaps(r)) {
                    broken.insert(active_added[m - base_len]);
                    region_blamed = true;
                }
            }
            if !region_blamed {
                for &m in &piece.members {
                    if m >= base_len {
                        broken.insert(active_added[m - base_len]);
                    }
                }
            }
        }
    }
    let blamed_keys: HashSet<(&str, Rect, &str)> = broken
        .iter()
        .map(|&i| (added[i].layer, added[i].rect, added[i].net))
        .collect();
    let result: Vec<usize> = added
        .iter()
        .enumerate()
        .filter(|(_, s)| blamed_keys.contains(&(s.layer, s.rect, s.net)))
        .map(|(j, _)| j)
        .collect();
    Ok(result)
}

#[cfg(test)]
#[path = "relaxed_room_tests.rs"]
mod tests;
