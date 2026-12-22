// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fingers that a cell's channels are, as fingers.py gives them
//! (proposals/done/lowering_in_rust.md, "Helpers outside the package"): each
//! channel's device, which way its gate runs and which side its source is
//! on, or what is wrong with it, by one rule ([`CellLookup::recognise`]).
//!
//! In a cell that records any finger that its rows drew, each with its
//! device (cell.proto's `Geometry.fingers`; decisions/layout_library.md, "A
//! cell records each finger that its rows draw, ..."), a channel's device is
//! its entry's, which it takes once, and is held to the drawing: the net of
//! the poly over the channel, the nets of the diffusion beside it, its width
//! and length, the implant and the markers of a MOSFET class over it
//! ([`Classes`]). An entry of no name is a dummy's, one of the cell's
//! dummies of all of those. A cell that records none, drawn before the
//! record or built by hand, is read by its nets, and by the implant over the
//! channel where two polarities are on them, and refuses parallel devices
//! of one polarity (decisions/signoff.md, "A cell's transistor fingers are
//! recognised from its shapes.").
//!
//! [`recognised`] finds every finger of a finished cell and of the cells
//! placed in it so, and [`placed_channels`] those of one placed cell, for the
//! rows' record of its matched gates (rows/matched.rs). The drawing's own
//! readers of its channels, before it is finished ([`channels`]), take the
//! devices of the record that its rows gave, as they gave them, which
//! `recognised` holds to the finished cell: a statement of the same metal
//! (the crate `statements`' `gates`), the latch-up marks and the dummy
//! switches among them. The intervening rows' `channels`, another function,
//! is none of these.
//!
//! Each gives its answers in a stated order: a channel's devices by name,
//! its nets sorted, and the channels from the bottom left.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{Mosfet, Polarity};
use geometry::{Rect, Within, within};
use pdk_rust_proto::ledare::{LayoutRules, MosClassLayout};
use rect_index::{Query, RectIndex};
use spacing::Shape;
use unit_record::Record;

/// Which way a gate runs across its channel: along y, with its source and
/// drain left and right, or along x, with them below and above
/// (`Direction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    X,
    Y,
}

/// A side of a channel (`Side`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Bottom,
    Top,
}

impl Side {
    /// How errors name the side (`_NAMES`).
    fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
            Side::Bottom => "lower side",
            Side::Top => "upper side",
        }
    }
}

/// The sides of a channel that its source and drain are on, by its gate's
/// direction: the first is where `Finger.sa` is measured to (`_ENDS`).
fn ends(direction: Direction) -> (Side, Side) {
    match direction {
        Direction::Y => (Side::Left, Side::Right),
        Direction::X => (Side::Bottom, Side::Top),
    }
}

/// The implants of a cell, as every descriptor names them: an NMOS's
/// diffusion is under the n implant, a PMOS's under the p implant.
const IMPLANTS: [(&str, Polarity); 2] = [("nplus", Polarity::NMOS), ("pplus", Polarity::PMOS)];

/// Whether `layer` is an implant's, of those that tell a polarity.
fn is_implant(layer: &str) -> bool {
    IMPLANTS.iter().any(|(implant, _)| layer == *implant)
}

/// A PDK's MOSFET classes as a recorded channel's is read, by the markers
/// over it (pdk.proto's `LayoutRules.mos_classes`), as the finished cell's
/// markers are checked (finish/mos_markers.rs).
#[derive(Clone, Debug)]
pub struct Classes<'p> {
    markers: Vec<&'p str>,
    classes: &'p [MosClassLayout],
}

impl<'p> Classes<'p> {
    /// The classes of `rules`, a PDK's.
    pub fn of(rules: &'p LayoutRules) -> Classes<'p> {
        Classes {
            markers: rules.mos_markers.iter().map(|m| m.layer.as_str()).collect(),
            classes: &rules.mos_classes,
        }
    }

    /// Whether `layer` is a marker's, whose shapes tell a class.
    pub fn marks(&self, layer: &str) -> bool {
        self.markers.contains(&layer)
    }

    /// The markers over the channels of `class`; None of a class that the
    /// rows don't draw.
    fn markers_of(&self, class: &str) -> Option<&'p [String]> {
        (self.classes.iter())
            .find(|c| c.device_class == class)
            .map(|c| c.markers.as_slice())
    }
}

/// A finger, the one kind of unit of a cell's record of its fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Finger;

impl unit_record::Kind for Finger {
    const ALL: &'static [Finger] = &[Finger];

    fn unit(self) -> &'static str {
        "finger"
    }
}

/// The channels among a drawing's own `shapes` that are each a finger of a
/// device, with the device of each, from the bottom left (by y0, then x0,
/// then the device): before the cell is finished, as a routing statement
/// over matched devices' gates reads them. The devices are those of
/// `record`, the fingers that the rows drew, each its channel and its
/// device; a dummy's, which it gives no name, is left out, and so is a
/// channel that it lacks. Shapes of no record are read by their nets, each
/// channel's device one of `mosfets`, a module's, by name; one of no device,
/// or of several, is left out, which [`recognised`] names.
pub fn channels(
    shapes: &[Shape<'_>],
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, Rect)> {
    channels_at(shapes, record, mosfets)
        .into_iter()
        .map(|(device, at)| (device, shapes[at].rect))
        .collect()
}

/// [`channels`], each channel by its index among `shapes`, so that a
/// caller gives back its own rectangle of each, as the Python's did: two
/// equal channels are two of its rectangles, in their order.
pub fn channels_at(
    shapes: &[Shape<'_>],
    record: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, usize)> {
    let mut found = if record.is_empty() {
        let none = HashSet::new();
        found_at(
            shapes,
            mosfets.iter().map(|(n, m)| (n.as_str(), m)),
            &none,
            None,
        )
    } else {
        let devices: HashMap<Rect, &str> = record.iter().map(|(at, d)| (*at, d.as_str())).collect();
        (shapes.iter().enumerate())
            .filter(|(_, s)| is_channel(s.layer, s.net))
            .filter_map(|(at, s)| {
                let device = *devices.get(&s.rect)?;
                (!device.is_empty()).then(|| (device.to_owned(), at))
            })
            .collect()
    };
    // Python's sort is stable, as Rust's: equal keys keep the shapes' order.
    found.sort_by(|a, b| {
        let (r, s) = (&shapes[a.1].rect, &shapes[b.1].rect);
        (r.y0, r.x0, &a.0).cmp(&(s.y0, s.x0, &b.0))
    });
    found
}

/// The channels among a placed cell's own `shapes` that are each a finger
/// of one of `mosfets`, its module's, or of `dummies`, those that it
/// reports, each by its name, a dummy in place of a MOSFET of its name: with
/// the device of each and its index among `shapes`, in their order, as
/// [`recognised`] recognises them by `record`, the fingers that the cell
/// records, and `classes`. Those that it refuses are left out.
pub fn placed_channels(
    shapes: &[Shape<'_>],
    mosfets: &[(String, Mosfet)],
    dummies: &[(String, Mosfet)],
    record: &[(Rect, String)],
    classes: &Classes<'_>,
) -> Vec<(String, usize)> {
    fn named(devices: &[(String, Mosfet)]) -> impl Iterator<Item = (&str, &Mosfet)> {
        devices.iter().map(|(n, m)| (n.as_str(), m))
    }
    let dummy_names: HashSet<&str> = dummies.iter().map(|(n, _)| n.as_str()).collect();
    found_at(
        shapes,
        dict_of(named(mosfets).chain(named(dummies))),
        &dummy_names,
        Recorded::of(record, mosfets.iter().map(|(n, _)| n.as_str()), classes)
            .map(|(recorded, _)| recorded),
    )
}

/// The channels among `shapes` that [`CellLookup::recognise`] recognises,
/// with the device of each, by their indices, in their order.
fn found_at<'m>(
    shapes: &[Shape<'_>],
    mosfets: impl IntoIterator<Item = (&'m str, &'m Mosfet)>,
    dummies: &HashSet<&'m str>,
    recorded: Option<Recorded<'_>>,
) -> Vec<(String, usize)> {
    let channels: Vec<usize> = (shapes.iter().enumerate())
        .filter(|(_, s)| is_channel(s.layer, s.net))
        .map(|(at, _)| at)
        .collect();
    if channels.is_empty() {
        return Vec::new();
    }
    let on = |layer: &str| -> Vec<Shape<'_>> {
        (shapes.iter())
            .filter(|s| s.layer == layer && !s.net.is_empty())
            .copied()
            .collect()
    };
    let (polys, regions) = (on("poly"), on("diff"));
    let over: Vec<Shape<'_>> = (shapes.iter())
        .filter(|s| is_over(s.layer, recorded.as_ref().map(|r| r.classes)))
        .copied()
        .collect();
    let mut lookup = CellLookup::new(
        &polys,
        &regions,
        &over,
        mosfets,
        dummies,
        recorded,
        channels.len(),
    );
    (channels.into_iter())
        .filter_map(|at| {
            let (device, ..) = lookup.recognise(&shapes[at].rect).ok()?;
            Some((device.to_owned(), at))
        })
        .collect()
}

/// Whether a shape on `layer`, of `net`, is a channel: diffusion of no net.
fn is_channel(layer: &str, net: &str) -> bool {
    layer == "diff" && net.is_empty()
}

/// Whether `layer` tells what a channel under it is: an implant's, or,
/// where given `classes`, a marker of theirs.
fn is_over(layer: &str, classes: Option<&Classes<'_>>) -> bool {
    is_implant(layer) || classes.is_some_and(|c| c.marks(layer))
}

/// Whether diffusion region `r` touches `channel` on `side`: reaches its
/// edge there from outside, along a stretch of it.
fn is_beside(channel: &Rect, side: Side, r: &Rect) -> bool {
    let c = channel;
    let (along, touches) = match side {
        Side::Left | Side::Right => (
            // Compared, not subtracted, as Python's ints: exact
            // at either end of 64 bits.
            r.y1.min(c.y1) > r.y0.max(c.y0),
            if side == Side::Left {
                r.x0 < c.x0 && c.x0 <= r.x1
            } else {
                r.x0 <= c.x1 && c.x1 < r.x1
            },
        ),
        Side::Bottom | Side::Top => (
            r.x1.min(c.x1) > r.x0.max(c.x0),
            if side == Side::Bottom {
                r.y0 < c.y0 && c.y0 <= r.y1
            } else {
                r.y0 <= c.y1 && c.y1 < r.y1
            },
        ),
    };
    along && touches
}

/// How far from a channel the n-wells' edges are given (`Finger.wells`):
/// as far as the matching checks look for the well-proximity effect
/// (`WELL_REACH_NM`).
pub const WELL_REACH_NM: i64 = 20000;

/// A shape of a cell or of a cell placed in it, as `Cell.flat` gives it:
/// the path of instances that places it, its layer, rectangle and net
/// where it is in the cell, and its scope, the drawing of the cell's that
/// drew it (`Shape.scope`).
#[derive(Clone, Copy, Debug)]
pub struct Flat<'a> {
    pub path: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
    pub scope: &'a str,
}

/// A cell placed, as `Cell.walk` gives it: its path, its name, which names
/// its module, whether it is drawn elsewhere (external GDS), the dummies
/// that it reports, by name, in its order, and the fingers that it records
/// drawing (cell.proto's `Geometry.fingers`), each its channel where it is
/// in the top cell and its device, "" of a dummy's.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub external: bool,
    pub dummies: Vec<(String, Mosfet)>,
    pub fingers: Vec<(Rect, &'a str)>,
}

/// A straight piece of the n-wells' outline, from (x0, y0) to (x1, y1):
/// along x (y0 == y1) or along y (x0 == x1), in nm (`Edge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl Edge {
    /// The square of the edge's distance to `rect`, in nm², where it is
    /// within `WELL_REACH_NM` of it, else None: `Edge.distance` squared,
    /// which orders and bounds the edges as Python's `math.hypot` of the
    /// same ints did, exactly, as no two squares of ints this near give one
    /// float's distance.
    fn near(&self, rect: &Rect) -> Option<i128> {
        let dx = i128::from(self.x0) - i128::from(rect.x1);
        let dx = dx.max(i128::from(rect.x0) - i128::from(self.x1)).max(0);
        let dy = i128::from(self.y0) - i128::from(rect.y1);
        let dy = dy.max(i128::from(rect.y0) - i128::from(self.y1)).max(0);
        let reach = i128::from(WELL_REACH_NM);
        if dx > reach || dy > reach {
            return None;
        }
        let squared = dx * dx + dy * dy;
        (squared <= reach * reach).then_some(squared)
    }
}

/// The n-wells as the recognition reads them for each channel: their union,
/// its connected parts, numbered by their first rectangle, and its outline.
/// Every finger's `well`, `region` and `wells` come from here, and so may
/// a reader's that recognised its fingers in fewer n-wells than the cell's.
pub struct Wells {
    outline: Vec<Edge>,
    region: geometry::Region,
}

impl Wells {
    /// The n-wells of `rects`, in the order that `Cell.flat` gives them,
    /// which numbers the connected parts.
    pub fn new(rects: Vec<Rect>) -> Wells {
        Wells {
            outline: edges(&rects),
            region: geometry::Region::new(rects),
        }
    }

    /// How `rect` lies against the n-wells, and the connected part that
    /// holds it where it lies in one (`Region::lying`).
    pub fn lying(&self, rect: &Rect) -> (Within, Option<usize>) {
        self.region.lying(rect)
    }

    /// The pieces of the outline within `WELL_REACH_NM` of `channel`,
    /// nearest first, of equal distance by their ends.
    pub fn near(&self, channel: &Rect) -> Vec<Edge> {
        let mut nearby: Vec<(i128, Edge)> = (self.outline.iter())
            .filter_map(|e| e.near(channel).map(|d| (d, *e)))
            .collect();
        nearby.sort();
        nearby.into_iter().map(|(_, e)| e).collect()
    }
}

/// A finger of a MOSFET, where it is in the cell (`Finger`): see fingers.py
/// for each field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub module: String,
    pub device: String,
    pub channel: Rect,
    pub direction: Direction,
    pub source: Option<Side>,
    pub diffusion: Rect,
    pub source_diffusion: usize,
    pub drain_diffusion: usize,
    pub well: Within,
    pub region: Option<usize>,
    pub wells: Vec<Edge>,
    pub dummy: bool,
}

/// A flat shape as the recognition reads it.
fn view<'a>(s: &Flat<'a>) -> Shape<'a> {
    Shape {
        layer: s.layer,
        rect: s.rect,
        net: s.net,
    }
}

/// The indices among the flat shapes of a cell's own, the cell at `path`,
/// by the index of the paths that `recognised` makes in one pass: every
/// cell's shapes are found through here, which the tests count, so that a
/// scan of every shape for each cell, quadratic in the placements (commit 620bcf63f's
/// review), shows there.
fn own_of<'b>(by_path: &'b std::collections::HashMap<&str, Vec<usize>>, path: &str) -> &'b [usize] {
    let own = by_path.get(path).map_or(&[][..], Vec::as_slice);
    #[cfg(test)]
    tests::VISITED.with(|visited| visited.set(visited.get() + own.len()));
    own
}

/// `pairs` as Python's dict of them holds them: each name at its first's
/// place, with its last's value.
fn dict_of<'a, T>(pairs: impl IntoIterator<Item = (&'a str, T)>) -> Vec<(&'a str, T)> {
    let mut found: Vec<(&'a str, T)> = Vec::new();
    let mut at: HashMap<&'a str, usize> = HashMap::new();
    for (name, value) in pairs {
        match at.get(name) {
            Some(&index) => found[index].1 = value,
            None => {
                at.insert(name, found.len());
                found.push((name, value));
            }
        }
    }
    found
}

/// `index`'s candidates of `query` (`RectIndex::candidates`), its visits
/// counted in a test.
fn candidates(
    index: &RectIndex,
    kind: Query,
    rect_at: impl Fn(usize) -> Rect,
    query: &Rect,
    out: &mut Vec<usize>,
) {
    #[cfg_attr(not(test), allow(unused_variables))]
    let visits = index.candidates(kind, rect_at, query, out);
    #[cfg(test)]
    tests::INDEX_VISITS.with(|v| v.set(v.get() + visits));
}

/// Unordered pair of source and drain nets, canonically ordered so that
/// `canonical_ends(a, b) == canonical_ends(s, d)` iff `{a, b} == {s, d}`.
fn canonical_ends<'a>(a: &'a str, b: &'a str) -> (&'a str, &'a str) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A cell's candidate MOSFETs (and dummies), sorted by name once and
/// indexed by `(gate, min(s, d), max(s, d))`.
struct MosfetIndex<'a> {
    sorted: Vec<(&'a str, &'a Mosfet)>,
    by_nets: HashMap<(&'a str, &'a str, &'a str), Vec<usize>>,
    first_by_name: HashMap<&'a str, usize>,
}

impl<'a> MosfetIndex<'a> {
    fn build(mosfets: impl IntoIterator<Item = (&'a str, &'a Mosfet)>) -> MosfetIndex<'a> {
        let mut sorted: Vec<(&'a str, &'a Mosfet)> = mosfets.into_iter().collect();
        sorted.sort_by(|x, y| x.0.cmp(y.0));
        let mut by_nets: HashMap<(&'a str, &'a str, &'a str), Vec<usize>> =
            HashMap::with_capacity(sorted.len());
        let mut first_by_name: HashMap<&'a str, usize> = HashMap::with_capacity(sorted.len());
        for (idx, &(name, m)) in sorted.iter().enumerate() {
            first_by_name.entry(name).or_insert(idx);
            let (lo, hi) = canonical_ends(&m.s, &m.d);
            by_nets.entry((&m.g, lo, hi)).or_default().push(idx);
        }
        MosfetIndex {
            sorted,
            by_nets,
            first_by_name,
        }
    }

    fn candidates<'b>(&'b self, gate: &'b str, a: &'b str, b: &'b str) -> &'b [usize] {
        let (lo, hi) = canonical_ends(a, b);
        self.by_nets
            .get(&(gate, lo, hi))
            .map_or(&[][..], Vec::as_slice)
    }

    fn name(&self, idx: usize) -> &'a str {
        self.sorted[idx].0
    }

    fn mosfet(&self, name: &str) -> &'a Mosfet {
        self.named(name).1
    }

    /// The MOSFET of `name`, one that it has, with its name.
    fn named(&self, name: &str) -> (&'a str, &'a Mosfet) {
        self.sorted[self.first_by_name[name]]
    }
}

/// Spatial index over a cell's implants, and over its markers where it
/// records its fingers, built lazily only when a cell has a record to hold
/// or candidates of two polarities to tell apart.
struct OverIndex<'s> {
    shapes: &'s [Shape<'s>],
    index: RectIndex,
}

impl<'s> OverIndex<'s> {
    fn build(shapes: &'s [Shape<'s>], queries: usize) -> OverIndex<'s> {
        OverIndex {
            shapes,
            index: RectIndex::build(shapes.iter().map(|s| s.rect), queries),
        }
    }

    /// The layers that lie over any of `channel`, each with whether the union
    /// of its shapes covers the channel whole.
    fn over(&self, channel: &Rect, buf: &mut Vec<usize>) -> Vec<(&'s str, bool)> {
        candidates(
            &self.index,
            Query::Overlap,
            |i| self.shapes[i].rect,
            channel,
            buf,
        );
        let mut found: Vec<(&'s str, bool)> = Vec::new();
        for &i in buf.iter() {
            let layer = self.shapes[i].layer;
            if found.iter().any(|(known, _)| *known == layer) {
                continue;
            }
            let on = || {
                buf.iter()
                    .map(|&i| &self.shapes[i])
                    .filter(|s| s.layer == layer)
            };
            // One shape over the whole channel, as a row draws its implant
            // and its markers, or their union.
            let lies = if on().any(|s| s.rect.contains(channel)) {
                Within::In
            } else {
                within(channel, &on().map(|s| s.rect).collect::<Vec<_>>())
            };
            if lies != Within::Out {
                found.push((layer, lies == Within::In));
            }
        }
        found
    }
}

/// The polarity of the finger of a channel that `over` lies over
/// ([`OverIndex::over`]), by its implant: an NMOS's where the union of the n
/// implant's shapes covers it whole and no p implant overlaps it, a PMOS's
/// the other way about; None otherwise, under neither, under a part of one
/// alone (a sliver, a tap's implant reaching over its edge) or under both.
/// The implant, not the n-well: the drawing that draws a channel draws its
/// implant, named alike in both PDKs, and says each polarity where it is
/// drawn, while a parent may draw a PMOS's n-well, and a channel out of every
/// n-well drawn yet is no NMOS for it.
fn polarity(over: &[(&str, bool)]) -> Option<Polarity> {
    let mut implants = over.iter().filter(|(layer, _)| is_implant(layer));
    match (implants.next(), implants.next()) {
        (Some((layer, true)), None) => {
            (IMPLANTS.iter().find(|(implant, _)| implant == layer)).map(|&(_, p)| p)
        }
        _ => None,
    }
}

/// A cell's record of its fingers as its channels are joined to it, and the
/// classes that they are held to.
struct Recorded<'r> {
    record: Record<'r, Finger>,
    classes: &'r Classes<'r>,
}

impl<'r> Recorded<'r> {
    /// The record `fingers` of a cell whose module's MOSFETs are named
    /// `mosfets`, and what is wrong with it, in words to follow the cell's
    /// place (`Record::of`); None of a cell that records none, which is read
    /// by its nets.
    fn of<'n, D: AsRef<str>>(
        fingers: &'r [(Rect, D)],
        mosfets: impl IntoIterator<Item = &'n str>,
        classes: &'r Classes<'r>,
    ) -> Option<(Recorded<'r>, Vec<String>)> {
        if fingers.is_empty() {
            return None;
        }
        // Every name of the record is no MOSFET of the module but these, and
        // but a dummy's, which is none.
        let mut kinds: HashMap<&str, Option<Finger>> = HashMap::new();
        for named in fingers.chunk_by(|(_, a), (_, b)| a.as_ref() == b.as_ref()) {
            kinds.insert(named[0].1.as_ref(), None);
        }
        for name in mosfets.into_iter().chain([""]) {
            if let Some(kind) = kinds.get_mut(name) {
                *kind = Some(Finger);
            }
        }
        let (record, problems) = Record::of(fingers, &kinds, "MOSFET of its module");
        Some((Recorded { record, classes }, problems))
    }
}

/// A channel as drawn, which the device that its cell records it of must
/// agree with: its gate's net; the nets of its ends, its first end's first;
/// its width and length; and the implants and the markers over it
/// ([`OverIndex::over`]).
struct Drawn<'s> {
    gate: &'s str,
    ends: (&'s str, &'s str),
    size: (i64, i64),
    over: Vec<(&'s str, bool)>,
}

impl Drawn<'_> {
    /// How `m`, the MOSFET that its cell records the channel of, or a dummy
    /// that it may be, differs from what is drawn, in words to follow the
    /// device's name: the first of its nets, its size, its polarity and its
    /// class; None where it is it. A size off the device's is the rows'
    /// fault, never the author's, as they draw each channel as wide as its
    /// device's finger and as long as its gate.
    fn differs(&self, m: &Mosfet, classes: &Classes<'_>) -> Option<String> {
        if m.g != self.gate
            || canonical_ends(&m.s, &m.d) != canonical_ends(self.ends.0, self.ends.1)
        {
            return Some(format!(
                "whose gate is {}, between {} and {}",
                m.g, m.s, m.d
            ));
        }
        let (width, length) = self.size;
        if (m.finger_width_nm, m.length_nm) != self.size {
            return Some(format!(
                "of {} x {} nm, where it is drawn {width} x {length} nm: a fault of Ledare's, \
                 not of the layout's author, as its rows draw each channel of its device's \
                 finger's width and length",
                m.finger_width_nm, m.length_nm
            ));
        }
        let drawn = polarity(&self.over);
        if drawn.is_none() || m.polarity.as_known() != drawn {
            let own = match m.polarity.as_known() {
                Some(Polarity::PMOS) => "a PMOS",
                _ => "an NMOS",
            };
            let over = match drawn {
                Some(Polarity::PMOS) => "a PMOS's",
                Some(_) => "an NMOS's",
                None => "neither polarity's alone",
            };
            return Some(format!("{own}, where the implant over it is {over}"));
        }
        let markers = || self.over.iter().filter(|(layer, _)| !is_implant(layer));
        let of_class = (classes.markers_of(&m.device_class)).is_some_and(|own| {
            own.len() == markers().count()
                && markers().all(|&(layer, whole)| whole && own.iter().any(|o| o == layer))
        });
        if !of_class {
            let over: Vec<String> = markers()
                .map(|&(layer, whole)| {
                    if whole {
                        layer.to_owned()
                    } else {
                        format!("a part of {layer}")
                    }
                })
                .collect();
            let over = if over.is_empty() {
                "none".to_owned()
            } else {
                over.join(" and ")
            };
            return Some(format!(
                "of class {}, where the markers over it are {over}",
                m.device_class
            ));
        }
        None
    }
}

/// The one net of `nets`, those of some shapes, at least one; or, of
/// several, their names, sorted, in words.
fn one_net<'a>(mut nets: impl Iterator<Item = &'a str> + Clone) -> Result<&'a str, String> {
    let every = nets.clone();
    let first = nets.next().expect("a net");
    if nets.all(|net| net == first) {
        return Ok(first);
    }
    let names: BTreeSet<&str> = every.collect();
    Err(names.into_iter().collect::<Vec<_>>().join(" and "))
}

/// The width and the length of the finger whose channel is `channel`, its
/// gate running `direction`.
fn size(channel: &Rect, direction: Direction) -> (i64, i64) {
    match direction {
        Direction::Y => (channel.height(), channel.width()),
        Direction::X => (channel.width(), channel.height()),
    }
}

/// Indexed per-cell state for recognising every channel of one cell in
/// `O(log n)` per channel rather than scanning the cell's polys, diffusion
/// regions, implants and MOSFETs on every finger.
struct CellLookup<'s, 'm, 'd> {
    polys: &'s [Shape<'s>],
    poly_index: RectIndex,
    regions: &'s [Shape<'s>],
    region_index: RectIndex,
    // Its implants, and its markers where it is recorded.
    over: &'s [Shape<'s>],
    over_index: Option<OverIndex<'s>>,
    mosfets: MosfetIndex<'m>,
    dummies: &'d HashSet<&'m str>,
    recorded: Option<Recorded<'d>>,
    queries: usize,
    poly_buf: Vec<usize>,
    region_buf: Vec<usize>,
    over_buf: Vec<usize>,
}

impl<'s, 'm, 'd> CellLookup<'s, 'm, 'd> {
    fn new(
        polys: &'s [Shape<'s>],
        regions: &'s [Shape<'s>],
        over: &'s [Shape<'s>],
        mosfets: impl IntoIterator<Item = (&'m str, &'m Mosfet)>,
        dummies: &'d HashSet<&'m str>,
        recorded: Option<Recorded<'d>>,
        queries: usize,
    ) -> CellLookup<'s, 'm, 'd> {
        CellLookup {
            polys,
            poly_index: RectIndex::build(polys.iter().map(|s| s.rect), queries),
            regions,
            region_index: RectIndex::build(regions.iter().map(|s| s.rect), queries),
            over,
            over_index: None,
            mosfets: MosfetIndex::build(mosfets),
            dummies,
            recorded,
            queries,
            poly_buf: Vec::new(),
            region_buf: Vec::new(),
            over_buf: Vec::new(),
        }
    }

    /// Recognises `channel`: returns `(device, direction, source, source_at,
    /// drain_at)`, its device by name, which way its gate runs, the side
    /// that its source is on, None where its source and drain are one net,
    /// and the diffusion that its source's and its drain's current enter, the
    /// first in `self.regions` (in cell order) that touches it on the side of
    /// each, its first end's, left or below, the source's where they are one
    /// net; or what is wrong with it, in words to follow the channel's place.
    /// Of a cell that records its fingers, its device is its entry's
    /// ([`CellLookup::held`]), and otherwise the one on its nets
    /// ([`CellLookup::on_nets`]).
    fn recognise(
        &mut self,
        channel: &Rect,
    ) -> Result<(&'m str, Direction, Option<Side>, usize, usize), String> {
        // Its entry, taken first, so that a channel that is wrong otherwise
        // leaves no entry that nothing took.
        let entry = (self.recorded.as_mut())
            .map(|r| r.record.take(Finger, *channel))
            .transpose()?;
        candidates(
            &self.poly_index,
            Query::Overlap,
            |i| self.polys[i].rect,
            channel,
            &mut self.poly_buf,
        );
        let over = || {
            (self.poly_buf.iter())
                .map(|&i| &self.polys[i])
                .filter(|p| p.rect.overlaps(channel))
        };
        let Some(rect) = Rect::bounding(over().map(|p| p.rect)) else {
            return Err(" has no gate over it".to_string());
        };
        let gate = one_net(over().map(|p| p.net))
            .map_err(|gates| format!(" has gates of {gates} over it"))?;
        let mut crossing = Vec::new();
        if rect.y0 < channel.y0
            && rect.y1 > channel.y1
            && rect.x0 <= channel.x0
            && rect.x1 >= channel.x1
        {
            crossing.push(Direction::Y);
        }
        if rect.x0 < channel.x0
            && rect.x1 > channel.x1
            && rect.y0 <= channel.y0
            && rect.y1 >= channel.y1
        {
            crossing.push(Direction::X);
        }
        if crossing.is_empty() {
            return Err(format!(
                " ({gate}): the poly over it doesn't cross it one way"
            ));
        }
        candidates(
            &self.region_index,
            Query::Touch,
            |i| self.regions[i].rect,
            channel,
            &mut self.region_buf,
        );
        let regions = self.regions;
        let beside_on = |side: Side| {
            (self.region_buf.iter().copied())
                .filter(move |&at| is_beside(channel, side, &regions[at].rect))
        };
        if crossing.len() > 1 {
            let ended: Vec<Direction> = crossing
                .iter()
                .copied()
                .filter(|&d| {
                    let (first, second) = ends(d);
                    beside_on(first).next().is_some() && beside_on(second).next().is_some()
                })
                .collect();
            if !ended.is_empty() {
                crossing = ended;
            }
        }
        let [direction] = crossing[..] else {
            return Err(format!(
                " ({gate}): the poly over it doesn't cross it one way"
            ));
        };
        let (first, second) = ends(direction);
        let mut nets = [""; 2];
        let mut first_ats = [0usize; 2];
        for (slot, side) in [first, second].into_iter().enumerate() {
            let Some(at) = beside_on(side).next() else {
                return Err(format!(" ({gate}): no diffusion on its {}", side.name()));
            };
            nets[slot] = one_net(beside_on(side).map(|at| regions[at].net)).map_err(|found| {
                format!(" ({gate}): diffusion of {found} on its {}", side.name())
            })?;
            first_ats[slot] = at;
        }
        let (a, b) = (nets[0], nets[1]);
        let (device, m) = match entry {
            Some(entry) => self.held(channel, direction, entry, gate, (a, b))?,
            None => self.on_nets(channel, direction, gate, (a, b))?,
        };
        let source = (m.s != m.d).then_some(if a == m.s { first } else { second });
        let (source_at, drain_at) = if source == Some(second) {
            (first_ats[1], first_ats[0])
        } else {
            (first_ats[0], first_ats[1])
        };
        Ok((device, direction, source, source_at, drain_at))
    }

    /// The implants and the markers over `channel` ([`OverIndex::over`]).
    fn over(&mut self, channel: &Rect) -> Vec<(&'s str, bool)> {
        (self.over_index)
            .get_or_insert_with(|| OverIndex::build(self.over, self.queries))
            .over(channel, &mut self.over_buf)
    }

    /// The device of `channel`, whose gate runs `direction` on `gate`, its
    /// first and last ends on `ends`, of a cell that records it as `entry`'s: the MOSFET of that name, which must be it as drawn
    /// ([`Drawn::differs`]), or, of no name, the dummy of the cell that is.
    fn held(
        &mut self,
        channel: &Rect,
        direction: Direction,
        entry: &str,
        gate: &str,
        ends: (&str, &str),
    ) -> Result<(&'m str, &'m Mosfet), String> {
        let classes = self.recorded.as_ref().expect("a recorded cell").classes;
        let drawn = Drawn {
            gate,
            ends,
            size: size(channel, direction),
            over: self.over(channel),
        };
        let between = || format!(" (gate {gate}, between {} and {})", ends.0, ends.1);
        if !entry.is_empty() {
            let (device, m) = self.mosfets.named(entry);
            return match drawn.differs(m, classes) {
                None => Ok((device, m)),
                Some(differs) => Err(format!(
                    "{} is recorded as a finger of {device}, {differs}",
                    between()
                )),
            };
        }
        let mut why = Vec::new();
        for &idx in self.mosfets.candidates(gate, ends.0, ends.1) {
            let (device, m) = self.mosfets.sorted[idx];
            if self.dummies.contains(device) {
                match drawn.differs(m, classes) {
                    None => return Ok((device, m)),
                    Some(differs) => why.push(format!("{device}, {differs}")),
                }
            }
        }
        Err(if why.is_empty() {
            format!(
                "{} is recorded as a dummy's, but the cell has no dummy on its nets",
                between()
            )
        } else {
            format!(
                "{} is recorded as a dummy's, but is none of the cell's: {}",
                between(),
                why.join("; ")
            )
        })
    }

    /// The device of `channel`, whose gate runs `direction` on `gate`, its
    /// first and last ends on `a` and `b`, of a cell that records no finger:
    /// the one on those nets. The cell's dummies, which it reports
    /// apart by size where they are on the same nets, are told apart by it,
    /// and none is where none is the channel's size. Candidates that still
    /// remain, of two polarities, are told apart by the implant over the
    /// channel ([`polarity`]). Parallel devices of one polarity,
    /// dummies none of which is its size, and a channel that no implant
    /// covers alone, stay refused.
    fn on_nets(
        &mut self,
        channel: &Rect,
        direction: Direction,
        gate: &str,
        (a, b): (&str, &str),
    ) -> Result<(&'m str, &'m Mosfet), String> {
        let matched = self.mosfets.candidates(gate, a, b);
        let between = || format!(" (gate {gate}, between {a} and {b})");
        if matched.is_empty() {
            if !self.dummies.is_empty() {
                return Err(format!(
                    "{} is no MOSFET of the module or dummy of the cell",
                    between()
                ));
            }
            return Err(format!("{} is no MOSFET of the module", between()));
        }
        if let &[one] = matched {
            return Ok(self.mosfets.sorted[one]);
        }
        let mut candidates: Vec<&'m str> =
            matched.iter().map(|&idx| self.mosfets.name(idx)).collect();
        let mut of_no_size = false;
        if candidates.iter().all(|c| self.dummies.contains(c)) {
            let size = size(channel, direction);
            let sized: Vec<&'m str> = candidates
                .iter()
                .copied()
                .filter(|&name| {
                    let m = self.mosfets.mosfet(name);
                    (m.finger_width_nm, m.length_nm) == size
                })
                .collect();
            if sized.is_empty() {
                of_no_size = true;
            } else {
                candidates = sized;
            }
        }
        if candidates.len() > 1 && !of_no_size {
            let first_pol = self.mosfets.mosfet(candidates[0]).polarity.as_known();
            if candidates
                .iter()
                .any(|&c| self.mosfets.mosfet(c).polarity.as_known() != first_pol)
            {
                if let Some(own) = polarity(&self.over(channel)) {
                    let kept: Vec<&'m str> = candidates
                        .iter()
                        .copied()
                        .filter(|&c| self.mosfets.mosfet(c).polarity.as_known() == Some(own))
                        .collect();
                    if !kept.is_empty() {
                        candidates = kept;
                    }
                }
            }
        }
        if candidates.len() > 1 {
            return Err(format!(
                "{} is {}, which are on the same nets: the fingers of parallel devices \
                 can't be told apart (LVS merges those of one cell and length)",
                between(),
                candidates.join(" or ")
            ));
        }
        Ok(self.mosfets.named(candidates[0]))
    }
}

/// Every MOSFET finger of a finished cell and of the cells placed in it,
/// flat (`fingers.fingers`): `flat` the cell's shapes as `Cell.flat` gives
/// them, `walk` its cells as `Cell.walk` gives them, and `modules` the
/// circuit's modules, each its name and its MOSFETs, by name, in its
/// devices' order, and `classes` the PDK's MOSFET classes. The fingers by
/// path and then from the bottom left, the
/// dummies that the cells report among them; or, where any is wrong, every
/// problem, in the Python's words and order: each cell's module missing,
/// what is wrong with its record of its fingers itself, each channel that
/// isn't a finger of exactly one device or dummy, each entry of the record
/// that no channel took, and each device and dummy whose fingers there are
/// other than its fingers times its multiplier.
pub fn recognised(
    flat: &[Flat<'_>],
    walk: &[Placed<'_>],
    modules: &[(&str, Vec<(String, Mosfet)>)],
    classes: &Classes<'_>,
) -> Result<Vec<Found>, Vec<String>> {
    let mut by_name: HashMap<&str, &Vec<(String, Mosfet)>> = HashMap::new();
    for (name, mosfets) in modules {
        by_name.insert(name, mosfets);
    }
    let diffusion: Vec<&Flat<'_>> = flat.iter().filter(|s| s.layer == "diff").collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    let wells = Wells::new(
        (flat.iter())
            .filter(|s| s.layer == "nwell")
            .map(|s| s.rect)
            .collect(),
    );
    // Each cell's shapes, by their indices among `flat`, in one pass, as the
    // Python's `by_path` held them.
    let mut by_path: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, s) in flat.iter().enumerate() {
        by_path.entry(s.path).or_default().push(k);
    }
    let mut found: Vec<Found> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for placed in walk {
        if placed.external {
            continue;
        }
        let where_ = if placed.path.is_empty() {
            placed.name.to_owned()
        } else {
            format!("{} ({})", placed.path, placed.name)
        };
        let Some(module) = by_name.get(placed.name) else {
            problems.push(format!(
                "{where_}: the circuit has no module {}",
                placed.name
            ));
            continue;
        };
        let mosfets = dict_of(module.iter().map(|(n, m)| (n.as_str(), m)));
        let dummies = dict_of(placed.dummies.iter().map(|(n, m)| (n.as_str(), m)));
        let candidates = dict_of(mosfets.iter().copied().chain(dummies.iter().copied()));
        let dummy_names: HashSet<&str> = dummies.iter().map(|&(name, _)| name).collect();
        let classes_read = (!placed.fingers.is_empty()).then_some(classes);
        let mut channels: Vec<&Flat<'_>> = Vec::new();
        let mut polys: Vec<Shape<'_>> = Vec::new();
        let mut regions_at: Vec<usize> = Vec::new();
        let mut regions: Vec<Shape<'_>> = Vec::new();
        let mut over: Vec<Shape<'_>> = Vec::new();
        for &k in own_of(&by_path, placed.path) {
            let s = &flat[k];
            match s.layer {
                "diff" if s.net.is_empty() => channels.push(s),
                "diff" => {
                    regions_at.push(k);
                    regions.push(view(s));
                }
                "poly" if !s.net.is_empty() => polys.push(view(s)),
                layer if is_over(layer, classes_read) => over.push(view(s)),
                _ => {}
            }
        }
        let mut recorded = None;
        let names = mosfets.iter().map(|&(name, _)| name);
        if let Some((record, wrong)) = Recorded::of(&placed.fingers, names, classes) {
            problems.extend(wrong.into_iter().map(|said| format!("{where_}{said}")));
            recorded = Some(record);
        }
        let mut fingers: Vec<Found> = Vec::new();
        if !channels.is_empty() || recorded.is_some() {
            let mut lookup = CellLookup::new(
                &polys,
                &regions,
                &over,
                candidates.iter().copied(),
                &dummy_names,
                recorded,
                channels.len(),
            );
            for drawn in channels {
                let channel = drawn.rect;
                let (device, direction, source, source_at, drain_at) =
                    match lookup.recognise(&channel) {
                        Ok(found) => found,
                        Err(wrong) => {
                            problems.push(format!("{where_}: channel at {channel}{wrong}"));
                            continue;
                        }
                    };
                // Its run in its own cell is its own drawing's, the cell's or a
                // flattened subcell's: another drawing's diffusion that touches
                // it there is no part of its source. Another cell's joins it as
                // drawn.
                let (well, region_at) = wells.lying(&channel);
                let dummy = dummy_names.contains(device);
                fingers.push(Found {
                    path: placed.path.to_owned(),
                    module: placed.name.to_owned(),
                    device: device.to_owned(),
                    channel,
                    direction,
                    source,
                    diffusion: bands.run(
                        &mut joined,
                        &channel,
                        direction,
                        placed.path,
                        drawn.scope,
                    ),
                    source_diffusion: regions_at[source_at],
                    drain_diffusion: regions_at[drain_at],
                    well,
                    region: region_at,
                    wells: wells.near(&channel),
                    dummy,
                });
            }
            if let Some(recorded) = &lookup.recorded {
                let untaken = recorded.record.untaken(Finger).into_iter();
                problems.extend(untaken.map(|said| format!("{where_}{said}")));
            }
        }
        let mut counts: HashMap<&str, usize> = HashMap::with_capacity(fingers.len());
        for f in &fingers {
            *counts.entry(f.device.as_str()).or_insert(0) += 1;
        }
        let mut sorted = mosfets;
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for &(name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = counts.get(name).copied().unwrap_or(0);
            if i64::try_from(drawn).ok() != Some(expected) {
                let what = if expected == 1 { "finger" } else { "fingers" };
                problems.push(format!(
                    "{where_}: {name} has {expected} {what} in the schematic but {drawn} in the cell"
                ));
            }
        }
        let mut sorted = dummies;
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        for &(name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = counts.get(name).copied().unwrap_or(0);
            if i64::try_from(drawn).ok() != Some(expected) {
                let what = if expected == 1 { "finger" } else { "fingers" };
                problems.push(format!(
                    "{where_}: dummy {name} has {expected} {what} as the cell reports it but {drawn} drawn"
                ));
            }
        }
        found.extend(fingers);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    found.sort_by(|a, b| {
        (a.path.as_str(), a.channel.y0, a.channel.x0).cmp(&(
            b.path.as_str(),
            b.channel.y0,
            b.channel.x0,
        ))
    });
    Ok(found)
}

/// The side of a band of the grid by which `Bands` holds the diffusion, in
/// nm.
const BAND: i64 = 2000;

/// The most bands of each way that a shape is held in: one that spans
/// more, as a tap row or a guard ring does, is held apart, read for every
/// band, so that no shape makes more than this many entries of each way,
/// and a band's first reading reads no more than base's scan of every
/// shape.
const MOST_BANDS: i64 = 4;

/// The spans of a band of the runs of one way, by the band's ends across
/// the run (`Bands::run`): those of every shape that covers the band, each
/// with the path and scope that drew it, in order, and the spans that they
/// join where they overlap or touch (`Joined`), each with its shapes.
#[derive(Default)]
struct Band<'k> {
    spans: Vec<(i64, i64, &'k str, &'k str)>,
    joined: Vec<Joined<'k>>,
}

/// A joined span of a band: its ends; its shapes, by their places among
/// the band's spans, from `first` to before `past`; and the paths and
/// scopes that drew them, each once, in order.
struct Joined<'k> {
    start: i64,
    end: i64,
    first: usize,
    past: usize,
    drawn: Vec<(&'k str, &'k str)>,
}

impl Joined<'_> {
    /// Whether every shape of it is one that the finger at `path`, drawn
    /// in `scope`, reads: none of its own cell's of another drawing.
    fn read_whole(&self, path: &str, scope: &str) -> bool {
        let low = self.drawn.partition_point(|&(p, _)| p < path);
        let high = self.drawn.partition_point(|&(p, _)| p <= path);
        self.drawn[low..high].iter().all(|&(_, s)| s == scope)
    }
}

/// A joined span of a band, by which way the run goes, the band's ends
/// across it and the span's place among the band's, as the finger at a path
/// drawn in a scope reads it.
type Reading<'k> = (bool, i64, i64, usize, &'k str, &'k str);

/// The runs' bands, joined once each (`Band`), by which way the run goes
/// and the band's ends across it; and a joined span of a band that holds
/// a finger's own cell's diffusion of another drawing, joined again of the
/// shapes that the finger reads, once for its path and scope.
#[derive(Default)]
struct JoinedSpans<'k> {
    bands: std::collections::HashMap<(bool, i64, i64), Band<'k>>,
    rejoined: std::collections::HashMap<Reading<'k>, Vec<(i64, i64)>>,
    // How many spans, paths and scopes they hold, which `kept` bounds, and
    // whether a band has been too much to keep, after which no other band
    // is joined to keep.
    held: usize,
    full: bool,
}

/// The most that the joined spans hold, of the spans, paths and scopes of
/// `shapes` diffusion shapes: a band or a span joined again that would hold
/// more isn't kept, its finger's run found as `run` found it, among the
/// band's shapes, so that the bands hold about as much as the diffusion
/// however the fingers' bands nest.
fn kept(shapes: usize) -> usize {
    4 * shapes + 4096
}

/// Of joined spans `spans`, in order, the one that holds the span from
/// `low` to `high`, as `joined` finds it: the first that ends at or after
/// `high`, if it starts at or before `low`.
fn holding(spans: &[(i64, i64)], low: i64, high: i64) -> Option<(i64, i64)> {
    let at = spans.partition_point(|&(_, end)| end < high);
    spans.get(at).copied().filter(|&(start, _)| start <= low)
}

/// A cell's diffusion as the fingers' runs read it (`run`): by their places
/// among `diffusion`, the shapes in each row of the grid, which a run along
/// x reads, and in each column, which a run along y reads, each shape in
/// every band that it spans, and those that span more than `MOST_BANDS`
/// apart.
struct Bands<'a, 'b> {
    diffusion: &'b [&'b Flat<'a>],
    // Whether a shape's rectangle is inverted, as only a caller that doesn't
    // check its rectangles gives: every run is then `run`'s of every shape.
    inverted: bool,
    rows: std::collections::HashMap<i64, Vec<usize>>,
    columns: std::collections::HashMap<i64, Vec<usize>>,
    tall: Vec<usize>,
    wide: Vec<usize>,
}

impl<'a, 'b> Bands<'a, 'b> {
    fn of(diffusion: &'b [&'b Flat<'a>]) -> Bands<'a, 'b> {
        let mut bands = Bands {
            diffusion,
            inverted: (diffusion.iter()).any(|s| s.rect.x0 > s.rect.x1 || s.rect.y0 > s.rect.y1),
            rows: std::collections::HashMap::new(),
            columns: std::collections::HashMap::new(),
            tall: Vec::new(),
            wide: Vec::new(),
        };
        for (k, s) in diffusion.iter().enumerate() {
            let (y0, y1) = (s.rect.y0.div_euclid(BAND), s.rect.y1.div_euclid(BAND));
            if y1 - y0 >= MOST_BANDS {
                bands.tall.push(k);
            } else {
                for row in y0..=y1 {
                    bands.rows.entry(row).or_default().push(k);
                }
            }
            let (x0, x1) = (s.rect.x0.div_euclid(BAND), s.rect.x1.div_euclid(BAND));
            if x1 - x0 >= MOST_BANDS {
                bands.wide.push(k);
            } else {
                for column in x0..=x1 {
                    bands.columns.entry(column).or_default().push(k);
                }
            }
        }
        bands
    }

    /// `run` of `channel` among the diffusion that the finger at `path`,
    /// drawn in `scope`, reads, its own cell's of its own drawing and every
    /// other cell's, as `recognised` gave `run` every such shape. The band
    /// across the run that the channel spans is read once, whatever reads
    /// it: the spans of the shapes that cover it, joined (`Band`), among
    /// which the finger's run is found by its own span. A shape that covers
    /// the band crosses the grid's band of the band's low end, so the
    /// band's shapes are all read, as `run` read them, and only those. Where
    /// the joined span that holds the channel's holds a shape of the
    /// finger's own cell of another drawing, which the finger doesn't read,
    /// that span's shapes are joined again without those, once for the path
    /// and scope. An inverted channel, which only a caller that doesn't
    /// check its rectangles gives, is `run`'s of every shape that the
    /// finger reads.
    fn run<'k>(
        &self,
        joined: &mut JoinedSpans<'k>,
        channel: &Rect,
        direction: Direction,
        path: &'k str,
        scope: &'k str,
    ) -> Rect
    where
        'a: 'k,
    {
        if self.inverted || channel.x0 > channel.x1 || channel.y0 > channel.y1 {
            let every: Vec<Rect> = (self.diffusion.iter())
                .filter(|s| s.path != path || s.scope == scope)
                .map(|s| s.rect)
                .collect();
            return run(channel, direction, &every);
        }
        let along_y = direction == Direction::X;
        let (across, along) = if along_y {
            ((channel.x0, channel.x1), (channel.y0, channel.y1))
        } else {
            ((channel.y0, channel.y1), (channel.x0, channel.x1))
        };
        let key = (along_y, across.0, across.1);
        let most = kept(self.diffusion.len());
        let JoinedSpans {
            bands,
            rejoined,
            held,
            full,
        } = joined;
        let covers = |r: &Rect| {
            if along_y {
                r.x0 <= across.0 && r.x1 >= across.1
            } else {
                r.y0 <= across.0 && r.y1 >= across.1
            }
        };
        let span = |r: &Rect| if along_y { (r.y0, r.y1) } else { (r.x0, r.x1) };
        let vacant = match bands.entry(key) {
            std::collections::hash_map::Entry::Occupied(_) => None,
            std::collections::hash_map::Entry::Vacant(vacant) => Some(vacant),
        };
        if let Some(vacant) = vacant {
            if *full {
                // The bands are full: the finger's run as `run` found it, of
                // every shape that it reads, in one pass, as no band is kept.
                let mut reads = Vec::new();
                for s in self.diffusion {
                    if covers(&s.rect) && (s.path != path || s.scope == scope) {
                        reads.push(span(&s.rect));
                    }
                }
                let (low, high) = joined_span(reads, along.0, along.1);
                return across_run(channel, along_y, low, high);
            }
            let (index, apart) = if along_y {
                (&self.columns, &self.wide)
            } else {
                (&self.rows, &self.tall)
            };
            let near = index
                .get(&across.0.div_euclid(BAND))
                .map_or(&[][..], Vec::as_slice);
            let read = near.iter().chain(apart).map(|&k| self.diffusion[k]);
            #[cfg(test)]
            let read = read.inspect(|_| tests::READ.with(|r| r.set(r.get() + 1)));
            let covering = read.filter(|s| covers(&s.rect));
            let spans: Vec<(i64, i64, &'k str, &'k str)> = (covering)
                .map(|s| {
                    let (low, high) = span(&s.rect);
                    (low, high, s.path, s.scope)
                })
                .collect();
            if *held + 2 * spans.len() > most {
                // Too much to keep: as `run` found it, and the bands full.
                *full = true;
                let reads = (spans.iter())
                    .filter(|&&(_, _, p, s)| p != path || s == scope)
                    .map(|&(start, end, _, _)| (start, end));
                let (low, high) = joined_span(reads, along.0, along.1);
                return across_run(channel, along_y, low, high);
            }
            let band = band_of(spans);
            *held += band.spans.len() + band.joined.iter().map(|j| j.drawn.len()).sum::<usize>();
            #[cfg(test)]
            tests::HELD.with(|h| h.set(*held));
            vacant.insert(band);
        }
        let band = &bands[&key];
        let at = band.joined.partition_point(|j| j.end < along.1);
        let found = match band.joined.get(at) {
            Some(j) if j.start <= along.0 && j.read_whole(path, scope) => Some((j.start, j.end)),
            Some(j) if j.start <= along.0 => {
                let reading = (along_y, across.0, across.1, at, path, scope);
                let reads = || {
                    (band.spans[j.first..j.past].iter())
                        .filter(|&&(_, _, p, s)| p != path || s == scope)
                        .map(|&(start, end, _, _)| (start, end))
                };
                match rejoined.get(&reading) {
                    Some(spans) => holding(spans, along.0, along.1),
                    None if *held + (j.past - j.first) > most => {
                        // Too much to keep: as `run` found it, of the
                        // joined span's shapes that the finger reads.
                        Some(joined_span(reads(), along.0, along.1))
                    }
                    None => {
                        let spans = union(reads());
                        *held += spans.len();
                        #[cfg(test)]
                        tests::HELD.with(|h| h.set(*held));
                        holding(rejoined.entry(reading).or_insert(spans), along.0, along.1)
                    }
                }
            }
            _ => None,
        };
        let (low, high) = found.unwrap_or(along);
        across_run(channel, along_y, low, high)
    }
}

/// `channel`'s run from `low` to `high` along it, along y or along x.
fn across_run(channel: &Rect, along_y: bool, low: i64, high: i64) -> Rect {
    if along_y {
        Rect::new(channel.x0, low, channel.x1, high)
    } else {
        Rect::new(low, channel.y0, high, channel.y1)
    }
}

/// A band of the spans `spans` of the shapes that cover it, each with its
/// path and scope: in order, joined, each joined span with its shapes and
/// the paths and scopes that drew them.
fn band_of<'k>(mut spans: Vec<(i64, i64, &'k str, &'k str)>) -> Band<'k> {
    spans.sort_unstable();
    let mut band = Band {
        joined: Vec::new(),
        spans,
    };
    for (k, &(start, end, path, scope)) in band.spans.iter().enumerate() {
        match band.joined.last_mut() {
            Some(last) if start <= last.end => {
                last.end = last.end.max(end);
                last.past = k + 1;
                last.drawn.push((path, scope));
            }
            _ => band.joined.push(Joined {
                start,
                end,
                first: k,
                past: k + 1,
                drawn: vec![(path, scope)],
            }),
        }
    }
    for each in &mut band.joined {
        each.drawn.sort_unstable();
        each.drawn.dedup();
    }
    band
}

/// The run of diffusion that `channel` is in: the diffusion as wide as the
/// channel (across its length), joined along its length (`_run`).
pub fn run(channel: &Rect, direction: Direction, diffusion: &[Rect]) -> Rect {
    match direction {
        Direction::Y => {
            let spans = (diffusion.iter())
                .filter(|r| r.y0 <= channel.y0 && r.y1 >= channel.y1)
                .map(|r| (r.x0, r.x1));
            let (low, high) = joined(spans, channel.x0, channel.x1);
            Rect::new(low, channel.y0, high, channel.y1)
        }
        Direction::X => {
            let spans = (diffusion.iter())
                .filter(|r| r.x0 <= channel.x0 && r.x1 >= channel.x1)
                .map(|r| (r.y0, r.y1));
            let (low, high) = joined(spans, channel.y0, channel.y1);
            Rect::new(channel.x0, low, channel.x1, high)
        }
    }
}

/// `joined`, by a name that `Bands::run`'s spans don't shadow.
fn joined_span(spans: impl IntoIterator<Item = (i64, i64)>, low: i64, high: i64) -> (i64, i64) {
    joined(spans, low, high)
}

/// The union of `spans` that touch, about the span from `low` to `high`,
/// which is among them (`_joined`).
fn joined(spans: impl IntoIterator<Item = (i64, i64)>, low: i64, high: i64) -> (i64, i64) {
    (union(spans).into_iter())
        .find(|&(start, end)| start <= low && high <= end)
        .unwrap_or((low, high))
}

/// `spans` joined where they overlap or touch, in order (`_union`).
fn union(spans: impl IntoIterator<Item = (i64, i64)>) -> Vec<(i64, i64)> {
    let mut sorted: Vec<(i64, i64)> = spans.into_iter().collect();
    sorted.sort_unstable();
    let mut out: Vec<(i64, i64)> = Vec::new();
    for (start, end) in sorted {
        match out.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => out.push((start, end)),
        }
    }
    out
}

/// The parts of the joined spans `a` outside the joined spans `b`
/// (`_minus`).
fn minus(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    for &(start, end) in a {
        let mut pieces = vec![(start, end)];
        for &(cut_start, cut_end) in b {
            let mut kept = Vec::new();
            for (p_start, p_end) in pieces {
                if cut_end <= p_start || cut_start >= p_end {
                    kept.push((p_start, p_end));
                    continue;
                }
                if cut_start > p_start {
                    kept.push((p_start, cut_start));
                }
                if cut_end < p_end {
                    kept.push((cut_end, p_end));
                }
            }
            pieces = kept;
        }
        out.extend(pieces);
    }
    out
}

/// The outline of the union of `rects`, as straight pieces: where the
/// union is on one side of a line and not on the other, the vertical ones
/// first, each line's in order. Pieces along one line are joined; edges
/// inside the union are left out (`edges`).
pub fn edges(rects: &[Rect]) -> Vec<Edge> {
    let mut out = Vec::new();
    for vertical in [true, false] {
        let lines: BTreeSet<i64> = (rects.iter())
            .flat_map(|r| if vertical { [r.x0, r.x1] } else { [r.y0, r.y1] })
            .collect();
        for at in lines {
            // The union's spans along the line just before it and just
            // after it.
            let (before, after) = if vertical {
                (
                    union(
                        rects
                            .iter()
                            .filter(|r| r.x0 < at && at <= r.x1)
                            .map(|r| (r.y0, r.y1)),
                    ),
                    union(
                        rects
                            .iter()
                            .filter(|r| r.x0 <= at && at < r.x1)
                            .map(|r| (r.y0, r.y1)),
                    ),
                )
            } else {
                (
                    union(
                        rects
                            .iter()
                            .filter(|r| r.y0 < at && at <= r.y1)
                            .map(|r| (r.x0, r.x1)),
                    ),
                    union(
                        rects
                            .iter()
                            .filter(|r| r.y0 <= at && at < r.y1)
                            .map(|r| (r.x0, r.x1)),
                    ),
                )
            };
            let mut changed = minus(&before, &after);
            changed.extend(minus(&after, &before));
            for (start, end) in union(changed) {
                out.push(if vertical {
                    Edge {
                        x0: at,
                        y0: start,
                        x1: at,
                        y1: end,
                    }
                } else {
                    Edge {
                        x0: start,
                        y0: at,
                        x1: end,
                        y1: at,
                    }
                });
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "fingers_tests.rs"]
mod tests;
