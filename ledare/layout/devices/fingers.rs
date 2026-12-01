// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fingers that a cell's channels are, as fingers.py recognises them
//! (proposals/done/lowering_in_rust.md, "Helpers outside the package"): each
//! channel's device among a module's MOSFETs, which way its gate runs and
//! which side its source is on, or what is wrong with it (`_finger`), from
//! the poly over it and the diffusion beside it (`_beside`), and the
//! diffusion that its source and drain enter (`diffusions`), telling
//! candidates of two polarities apart by the implant over the channel
//! (`polarity`); and the channels among a cell's own shapes that are each
//! a finger of one device (`channels`), which a statement of the same metal
//! reads (the crate `statements`' `gates`), and the latch-up checks and
//! techniques.py too. Canonical Rust, which the crate `statements` links
//! and fingers.py and techniques.py call through `_core`. The intervening
//! rows' `channels`, another function, is none of these.
//!
//! Each gives its answers in a stated order: a channel's devices by name,
//! its nets sorted, and the channels from the bottom left.

use std::collections::{BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::{Mosfet, Polarity};
use geometry::{Rect, Within, within};
use spacing::Shape;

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

/// Whether `layer` is an implant's, of those that [`polarity`] reads.
pub fn is_implant(layer: &str) -> bool {
    IMPLANTS.iter().any(|(implant, _)| layer == *implant)
}

/// The channels among a cell's own `shapes` that are each a finger of one
/// of `mosfets`, a module's, by name, as [`finger`] recognises them with
/// the implants among `shapes`, with the device of each, from the bottom
/// left (by y0, then x0, then the device): before the cell is finished, as
/// a routing statement over matched devices' gates reads them. A channel of no device, or of
/// several, is left out, which the Python's `fingers` names.
pub fn channels(shapes: &[Shape<'_>], mosfets: &[(String, Mosfet)]) -> Vec<(String, Rect)> {
    channels_at(shapes, mosfets)
        .into_iter()
        .map(|(device, at)| (device, shapes[at].rect))
        .collect()
}

/// [`channels`], each channel by its index among `shapes`, so that a
/// caller gives back its own rectangle of each, as the Python's did: two
/// equal channels are two of its rectangles, in their order.
pub fn channels_at(shapes: &[Shape<'_>], mosfets: &[(String, Mosfet)]) -> Vec<(String, usize)> {
    let channel_indices: Vec<usize> = shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        .map(|(at, _)| at)
        .collect();
    if channel_indices.is_empty() {
        return Vec::new();
    }
    let polys: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "poly" && !s.net.is_empty())
        .copied()
        .collect();
    let regions: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();
    let implants: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| is_implant(s.layer))
        .copied()
        .collect();
    let no_dummies = HashSet::new();
    let mut lookup = CellLookup::new(
        &polys,
        &regions,
        &implants,
        mosfets.iter().map(|(n, m)| (n.as_str(), m)),
        &no_dummies,
        channel_indices.len(),
    );
    let mut found: Vec<(String, usize)> = channel_indices
        .into_iter()
        .filter_map(|at| {
            lookup
                .recognise(&shapes[at].rect)
                .ok()
                .map(|(device, _, _, _, _)| (device.to_owned(), at))
        })
        .collect();
    // Python's sort is stable, as Rust's: equal keys keep the shapes' order.
    found.sort_by(|a, b| {
        let (r, s) = (&shapes[a.1].rect, &shapes[b.1].rect);
        (r.y0, r.x0, &a.0).cmp(&(s.y0, s.x0, &b.0))
    });
    found
}

/// The device of the finger whose channel is `channel`, one of `mosfets`,
/// by name, which way its gate runs and which side its source is on, None
/// where its source and drain are one net; or what is wrong with it, to
/// follow the channel's place in an error (`_finger`). `dummies` are those
/// of `mosfets` that are dummies that the cell reports, which it reports
/// apart by size where they are on the same nets: of those, the channel is
/// the one of its width and length, and none is where none is its size.
/// Candidates that still remain, of two polarities, are told apart by
/// `implants`, the cell's shapes on the implants' layers, as [`polarity`]
/// reads the channel's: of those, the channel is one of its polarity.
/// Parallel devices of one polarity, dummies none of which is its size,
/// and a channel that no implant covers alone, stay refused.
pub fn finger(
    channel: &Rect,
    polys: &[Shape<'_>],
    regions: &[Shape<'_>],
    implants: &[Shape<'_>],
    mosfets: &[(String, Mosfet)],
    dummies: &[&str],
) -> Result<(String, Direction, Option<Side>), String> {
    let over: Vec<&Shape<'_>> = polys.iter().filter(|p| p.rect.overlaps(channel)).collect();
    if over.is_empty() {
        return Err(" has no gate over it".to_string());
    }
    let gates: BTreeSet<&str> = over.iter().map(|p| p.net).collect();
    if gates.len() > 1 {
        let gates: Vec<&str> = gates.into_iter().collect();
        return Err(format!(" has gates of {} over it", gates.join(" and ")));
    }
    let gate = *gates.first().expect("a gate");
    let rect = Rect::bounding(over.iter().map(|p| p.rect)).expect("a poly");
    let beside = |side: Side| beside(channel, side, regions);
    // A gate crosses its channel: past it on two opposite sides, and over
    // it from one of the other two to the other. Poly past all four sides
    // crosses it the way that has diffusion on the other two.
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
    if crossing.len() > 1 {
        let ended: Vec<Direction> = crossing
            .iter()
            .copied()
            .filter(|&d| {
                let (first, second) = ends(d);
                !beside(first).is_empty() && !beside(second).is_empty()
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
    let mut nets = Vec::new();
    for side in [first, second] {
        let found = beside(side);
        if found.is_empty() {
            return Err(format!(" ({gate}): no diffusion on its {}", side.name()));
        }
        if found.len() > 1 {
            let found: Vec<&str> = found.into_iter().collect();
            return Err(format!(
                " ({gate}): diffusion of {} on its {}",
                found.join(" and "),
                side.name()
            ));
        }
        nets.push(*found.first().expect("a net"));
    }
    let (a, b) = (nets[0], nets[1]);
    let ends_of = BTreeSet::from([a, b]);
    let mut sorted: Vec<&(String, Mosfet)> = mosfets.iter().collect();
    sorted.sort_by(|x, y| x.0.cmp(&y.0));
    let mut candidates: Vec<&str> = sorted
        .iter()
        .filter(|(_, m)| m.g == gate && BTreeSet::from([m.s.as_str(), m.d.as_str()]) == ends_of)
        .map(|(name, _)| name.as_str())
        .collect();
    let between = format!(" (gate {gate}, between {a} and {b})");
    if candidates.is_empty() {
        if !dummies.is_empty() {
            return Err(format!(
                "{between} is no MOSFET of the module or dummy of the cell"
            ));
        }
        return Err(format!("{between} is no MOSFET of the module"));
    }
    let mosfet = |name: &str| {
        &sorted
            .iter()
            .find(|(n, _)| n == name)
            .expect("a candidate is a MOSFET")
            .1
    };
    // Dummies of one set of nets are told apart by their size, as a cell
    // reports one a key (cell.proto, `dummies`), and an NMOS and a PMOS
    // dummy of one size by the implant over the channel, below
    // (decisions/layout_library.md, "A layout flattens each subcell ...").
    // Dummies none of which is the channel's size stay all candidates, and
    // the polarity doesn't choose among them: it would take a channel of
    // no dummy's size for one of them.
    let mut of_no_size = false;
    if candidates.len() > 1 && candidates.iter().all(|c| dummies.contains(c)) {
        let (width, length) = match direction {
            Direction::Y => (channel.height(), channel.width()),
            Direction::X => (channel.width(), channel.height()),
        };
        let sized: Vec<&str> = candidates
            .iter()
            .copied()
            .filter(|&name| {
                let m = mosfet(name);
                (m.finger_width_nm, m.length_nm) == (width, length)
            })
            .collect();
        if sized.is_empty() {
            of_no_size = true;
        } else {
            candidates = sized;
        }
    }
    // Candidates of two polarities, devices or dummies, are told apart by
    // the channel's, which only narrows those that one channel matches: an
    // NMOS and a PMOS on the same nets are two devices to LVS, as parallel
    // devices of one polarity are not.
    if candidates.len() > 1 && !of_no_size {
        let of = |name: &str| mosfet(name).polarity.as_known();
        let first = of(candidates[0]);
        if let Some(own) = polarity(channel, implants)
            && candidates.iter().any(|&c| of(c) != first)
        {
            let kept: Vec<&str> = candidates
                .iter()
                .copied()
                .filter(|&c| of(c) == Some(own))
                .collect();
            if !kept.is_empty() {
                candidates = kept;
            }
        }
    }
    if candidates.len() > 1 {
        return Err(format!(
            "{between} is {}, which are on the same nets: the fingers of parallel devices \
             can't be told apart (LVS merges those of one cell and length)",
            candidates.join(" or ")
        ));
    }
    let device = candidates[0];
    let m = mosfet(device);
    let source = (m.s != m.d).then_some(if a == m.s { first } else { second });
    Ok((device.to_string(), direction, source))
}

/// The polarity of the finger whose channel is `channel`, by the implant
/// over it among `implants`: an NMOS's where the union of the n implant's
/// shapes covers it whole and no p implant overlaps it, a PMOS's the other
/// way about; None otherwise, under neither, under a part of one alone
/// (a sliver, a tap's implant reaching over its edge) or under both, and
/// where `implants` has none.
/// The implant, not the n-well: the drawing that draws a channel draws
/// its implant, named alike in both PDKs, and says each polarity where it
/// is drawn, while a parent may draw a PMOS's n-well, and a channel out of
/// every n-well drawn yet is no NMOS for it.
pub fn polarity(channel: &Rect, implants: &[Shape<'_>]) -> Option<Polarity> {
    let lies = |layer: &str| {
        let rects: Vec<Rect> = implants
            .iter()
            .filter(|s| s.layer == layer)
            .map(|s| s.rect)
            .collect();
        within(channel, &rects)
    };
    let [(n, nmos), (p, pmos)] = IMPLANTS;
    match (lies(n), lies(p)) {
        (Within::In, Within::Out) => Some(nmos),
        (Within::Out, Within::In) => Some(pmos),
        _ => None,
    }
}

/// The nets of the diffusion `regions` that touch `channel` on `side`:
/// reach its edge there from outside, along a stretch of it (`_beside`).
pub fn beside<'a>(channel: &Rect, side: Side, regions: &[Shape<'a>]) -> BTreeSet<&'a str> {
    beside_at(channel, side, regions)
        .into_iter()
        .map(|at| regions[at].net)
        .collect()
}

/// The diffusion of `regions` that the current of the finger whose channel
/// is `channel` enters at its source, and at its drain, each by its index
/// among them: the first that touches the channel on the side of each, as
/// [`finger`] recognised it, its gate running `direction` and its source on
/// `source`; where its source and drain are one net (`source` None), the
/// source's on its first end, left or below. None where a side has none,
/// which [`finger`] refuses.
pub fn diffusions(
    channel: &Rect,
    direction: Direction,
    source: Option<Side>,
    regions: &[Shape<'_>],
) -> Option<(usize, usize)> {
    let (first, second) = ends(direction);
    let (s, d) = if source == Some(second) {
        (second, first)
    } else {
        (first, second)
    };
    let at = |side| beside_at(channel, side, regions).first().copied();
    Some((at(s)?, at(d)?))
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

/// The diffusion `regions` that touch `channel` on `side`, as [`beside`]
/// finds them, by their indices among them, in their order.
fn beside_at(channel: &Rect, side: Side, regions: &[Shape<'_>]) -> Vec<usize> {
    regions
        .iter()
        .enumerate()
        .filter(|(_, shape)| is_beside(channel, side, &shape.rect))
        .map(|(at, _)| at)
        .collect()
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
/// its module, whether it is drawn elsewhere (external GDS), and the
/// dummies that it reports, by name, in its order.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    pub path: &'a str,
    pub name: &'a str,
    pub external: bool,
    pub dummies: Vec<(String, Mosfet)>,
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

/// The most rectangles kept in one leaf of a [`RectIndex`].
const LEAF: usize = 8;

/// Below this many rectangles, or below this many queries, a [`RectIndex`]
/// scans in place without building a tree.
const SMALL_SHAPES: usize = 16;
const SMALL_QUERIES: usize = 8;

enum NodeKind {
    Leaf { start: usize, end: usize },
    Branch { left: usize, right: usize },
}

struct Node {
    bbox: Rect,
    kind: NodeKind,
}

/// Spatial predicate answered by [`RectIndex::candidates`].
///
/// - [`Query::Overlap`] matches strict area overlap (`Rect::overlaps`), used
///   for polys and implants so shapes that only touch a channel's boundary are
///   pruned at subtree bounds.
/// - [`Query::Touch`] matches area overlap or a positive-length shared edge
///   (`Rect::touches`), used for diffusion regions beside a channel so
///   corner-only touches are pruned at subtree bounds.
#[derive(Clone, Copy)]
enum Query {
    Overlap,
    Touch,
}

impl Query {
    fn matches(self, a: &Rect, b: &Rect) -> bool {
        match self {
            Query::Overlap => a.overlaps(b),
            Query::Touch => a.touches(b),
        }
    }
}

/// A static spatial index over a cell's rectangles (its polys, diffusion
/// regions or implants): answers [`Query::Overlap`] (`Rect::overlaps`) or
/// [`Query::Touch`] (`Rect::touches`) queries, returning matching indices in
/// strictly ascending order (the cell's order).
///
/// Built as an iterative, balanced centroid-bounds BVH when both the shapes
/// and the queries pass their small thresholds; otherwise scans in place
/// with no heap allocation. Leaves are stored in ascending cell order, and
/// identical stacked rectangles collapse into one leaf so degenerate copies
/// don't build empty depth or require re-sorting. Inverted rectangles
/// (`x0 > x1 || y0 > y1`), which only a caller that doesn't check its
/// rectangles gives, are kept apart and included in every query; an inverted
/// query rectangle returns every index in order.
///
/// Worst case: when `k` distinct shapes genuinely overlap or touch a query
/// (for instance `n` concentric or coincident shapes overlapping `n`
/// channels), the query visits all `k` candidates (`O(k)` when one leaf or
/// already ordered, `O(k log k)` when candidates from several leaves are
/// sorted back into cell order). Edge-only polys and implants, and
/// corner-only diffusion touches, are rejected at subtree bounds where
/// those bounds miss the query: a stack of identical ones at the root.
/// Edge-only shapes spread along both of a query's edges can leave mixed
/// leaves whose bounds overlap it, so that the query visits leaves in
/// proportion to their number while returning none.
enum RectIndex {
    Small(usize),
    Tree {
        len: usize,
        entries: Vec<(Rect, usize)>,
        nodes: Vec<Node>,
        inverted: Vec<usize>,
    },
}

impl RectIndex {
    fn build(rects: impl ExactSizeIterator<Item = Rect>, queries: usize) -> RectIndex {
        let len = rects.len();
        if len <= SMALL_SHAPES || queries < SMALL_QUERIES {
            return RectIndex::Small(len);
        }
        let mut entries: Vec<(Rect, usize)> = Vec::with_capacity(len);
        let mut inverted: Vec<usize> = Vec::new();
        for (idx, r) in rects.enumerate() {
            if r.x0 > r.x1 || r.y0 > r.y1 {
                inverted.push(idx);
            } else {
                entries.push((r, idx));
            }
        }
        if entries.is_empty() {
            return RectIndex::Tree {
                len,
                entries,
                nodes: Vec::new(),
                inverted,
            };
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(2 * (entries.len() / LEAF + 1));
        nodes.push(Node {
            bbox: Rect::new(0, 0, 0, 0),
            kind: NodeKind::Leaf { start: 0, end: 0 },
        });
        let mut work: Vec<(usize, usize, usize)> = vec![(0, 0, entries.len())];
        while let Some((node_idx, start, end)) = work.pop() {
            let mut bbox = entries[start].0;
            let mut min_cx = i128::from(bbox.x0) + i128::from(bbox.x1);
            let mut max_cx = min_cx;
            let mut min_cy = i128::from(bbox.y0) + i128::from(bbox.y1);
            let mut max_cy = min_cy;
            let mut all_same = true;
            for &(r, _) in &entries[start + 1..end] {
                if r != bbox {
                    all_same = false;
                }
                bbox = bbox.union(&r);
                let cx = i128::from(r.x0) + i128::from(r.x1);
                let cy = i128::from(r.y0) + i128::from(r.y1);
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cy = min_cy.min(cy);
                max_cy = max_cy.max(cy);
            }
            if end - start <= LEAF || all_same {
                entries[start..end].sort_unstable_by_key(|&(_, idx)| idx);
                nodes[node_idx] = Node {
                    bbox,
                    kind: NodeKind::Leaf { start, end },
                };
                continue;
            }
            let mid = start + (end - start) / 2;
            let split_x = (max_cx - min_cx) >= (max_cy - min_cy);
            entries[start..end].select_nth_unstable_by_key(mid - start, |&(r, _)| {
                if split_x {
                    i128::from(r.x0) + i128::from(r.x1)
                } else {
                    i128::from(r.y0) + i128::from(r.y1)
                }
            });
            let left = nodes.len();
            nodes.push(Node {
                bbox: Rect::new(0, 0, 0, 0),
                kind: NodeKind::Leaf { start: 0, end: 0 },
            });
            let right = nodes.len();
            nodes.push(Node {
                bbox: Rect::new(0, 0, 0, 0),
                kind: NodeKind::Leaf { start: 0, end: 0 },
            });
            nodes[node_idx] = Node {
                bbox,
                kind: NodeKind::Branch { left, right },
            };
            work.push((right, mid, end));
            work.push((left, start, mid));
        }
        RectIndex::Tree {
            len,
            entries,
            nodes,
            inverted,
        }
    }

    /// Writes into `out` every index whose rectangle satisfies `kind` against
    /// `query`, in strictly ascending order (the cell's order), clearing `out`
    /// first.
    fn candidates(
        &self,
        kind: Query,
        rect_at: impl Fn(usize) -> Rect,
        query: &Rect,
        out: &mut Vec<usize>,
    ) {
        out.clear();
        match self {
            RectIndex::Small(len) => {
                let inverted_query = query.x0 > query.x1 || query.y0 > query.y1;
                for idx in 0..*len {
                    #[cfg(test)]
                    tests::INDEX_VISITS.with(|v| v.set(v.get() + 1));
                    if inverted_query {
                        out.push(idx);
                    } else {
                        let r = rect_at(idx);
                        if r.x0 > r.x1 || r.y0 > r.y1 || kind.matches(&r, query) {
                            out.push(idx);
                        }
                    }
                }
            }
            RectIndex::Tree {
                len,
                entries,
                nodes,
                inverted,
            } => {
                if query.x0 > query.x1 || query.y0 > query.y1 {
                    out.extend(0..*len);
                    return;
                }
                if !nodes.is_empty() && kind.matches(&nodes[0].bbox, query) {
                    // Depth is at most ceil(log2(len / LEAF)) <= 55 for any
                    // addressable slice of `(Rect, usize)`, so 64 slots
                    // suffice without heap allocation.
                    let mut stack = [0usize; 64];
                    let mut top = 1usize;
                    stack[0] = 0;
                    while top > 0 {
                        top -= 1;
                        let node = &nodes[stack[top]];
                        #[cfg(test)]
                        tests::INDEX_VISITS.with(|v| v.set(v.get() + 1));
                        match node.kind {
                            NodeKind::Leaf { start, end } => {
                                for &(r, idx) in &entries[start..end] {
                                    if kind.matches(&r, query) {
                                        out.push(idx);
                                    }
                                }
                            }
                            NodeKind::Branch { left, right } => {
                                if kind.matches(&nodes[right].bbox, query) {
                                    stack[top] = right;
                                    top += 1;
                                }
                                if kind.matches(&nodes[left].bbox, query) {
                                    stack[top] = left;
                                    top += 1;
                                }
                            }
                        }
                    }
                }
                out.extend_from_slice(inverted);
                if out.windows(2).any(|w| w[0] > w[1]) {
                    out.sort_unstable();
                }
            }
        }
    }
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
        self.sorted[self.first_by_name[name]].1
    }
}

/// Spatial index over a cell's `nplus` and `pplus` implants, built lazily
/// only when a cell has candidates of two polarities to tell apart.
struct ImplantIndex {
    nplus: Vec<Rect>,
    nplus_index: RectIndex,
    pplus: Vec<Rect>,
    pplus_index: RectIndex,
}

impl ImplantIndex {
    fn build(implants: &[Shape<'_>], queries: usize) -> ImplantIndex {
        let [(n, _), (p, _)] = IMPLANTS;
        let nplus: Vec<Rect> = implants
            .iter()
            .filter(|s| s.layer == n)
            .map(|s| s.rect)
            .collect();
        let pplus: Vec<Rect> = implants
            .iter()
            .filter(|s| s.layer == p)
            .map(|s| s.rect)
            .collect();
        let nplus_index = RectIndex::build(nplus.iter().copied(), queries);
        let pplus_index = RectIndex::build(pplus.iter().copied(), queries);
        ImplantIndex {
            nplus,
            nplus_index,
            pplus,
            pplus_index,
        }
    }

    fn polarity(&self, channel: &Rect, buf: &mut Vec<usize>) -> Option<Polarity> {
        let lies = |rects: &[Rect], index: &RectIndex, buf: &mut Vec<usize>| {
            index.candidates(Query::Overlap, |i| rects[i], channel, buf);
            let near: Vec<Rect> = buf.iter().map(|&i| rects[i]).collect();
            within(channel, &near)
        };
        let [(_, nmos), (_, pmos)] = IMPLANTS;
        match (
            lies(&self.nplus, &self.nplus_index, buf),
            lies(&self.pplus, &self.pplus_index, buf),
        ) {
            (Within::In, Within::Out) => Some(nmos),
            (Within::Out, Within::In) => Some(pmos),
            _ => None,
        }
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
    implants: &'s [Shape<'s>],
    implant_index: Option<ImplantIndex>,
    mosfets: MosfetIndex<'m>,
    dummies: &'d HashSet<&'m str>,
    queries: usize,
    poly_buf: Vec<usize>,
    region_buf: Vec<usize>,
    implant_buf: Vec<usize>,
}

impl<'s, 'm, 'd> CellLookup<'s, 'm, 'd> {
    fn new(
        polys: &'s [Shape<'s>],
        regions: &'s [Shape<'s>],
        implants: &'s [Shape<'s>],
        mosfets: impl IntoIterator<Item = (&'m str, &'m Mosfet)>,
        dummies: &'d HashSet<&'m str>,
        queries: usize,
    ) -> CellLookup<'s, 'm, 'd> {
        CellLookup {
            polys,
            poly_index: RectIndex::build(polys.iter().map(|s| s.rect), queries),
            regions,
            region_index: RectIndex::build(regions.iter().map(|s| s.rect), queries),
            implants,
            implant_index: None,
            mosfets: MosfetIndex::build(mosfets),
            dummies,
            queries,
            poly_buf: Vec::new(),
            region_buf: Vec::new(),
            implant_buf: Vec::new(),
        }
    }

    /// Recognises `channel` as [`finger`] and [`diffusions`] do together:
    /// returns `(device, direction, source, source_at, drain_at)`, where
    /// `source_at` and `drain_at` are the first matching indices in
    /// `self.regions` (in cell order), or the error text [`finger`] gives.
    fn recognise(
        &mut self,
        channel: &Rect,
    ) -> Result<(&'m str, Direction, Option<Side>, usize, usize), String> {
        self.poly_index.candidates(
            Query::Overlap,
            |i| self.polys[i].rect,
            channel,
            &mut self.poly_buf,
        );
        let mut gates: BTreeSet<&str> = BTreeSet::new();
        let mut bound: Option<Rect> = None;
        for &i in &self.poly_buf {
            let p = &self.polys[i];
            if p.rect.overlaps(channel) {
                gates.insert(p.net);
                bound = Some(match bound {
                    None => p.rect,
                    Some(acc) => acc.union(&p.rect),
                });
            }
        }
        let Some(rect) = bound else {
            return Err(" has no gate over it".to_string());
        };
        if gates.len() > 1 {
            let gates: Vec<&str> = gates.into_iter().collect();
            return Err(format!(" has gates of {} over it", gates.join(" and ")));
        }
        let gate = *gates.first().expect("a gate");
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
        self.region_index.candidates(
            Query::Touch,
            |i| self.regions[i].rect,
            channel,
            &mut self.region_buf,
        );
        let beside_on = |side: Side| -> (Option<usize>, BTreeSet<&str>) {
            let mut first_at = None;
            let mut found = BTreeSet::new();
            for &at in &self.region_buf {
                if is_beside(channel, side, &self.regions[at].rect) {
                    if first_at.is_none() {
                        first_at = Some(at);
                    }
                    found.insert(self.regions[at].net);
                }
            }
            (first_at, found)
        };
        if crossing.len() > 1 {
            let ended: Vec<Direction> = crossing
                .iter()
                .copied()
                .filter(|&d| {
                    let (first, second) = ends(d);
                    beside_on(first).0.is_some() && beside_on(second).0.is_some()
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
            let (first_at, found) = beside_on(side);
            let Some(at) = first_at else {
                return Err(format!(" ({gate}): no diffusion on its {}", side.name()));
            };
            if found.len() > 1 {
                let found: Vec<&str> = found.into_iter().collect();
                return Err(format!(
                    " ({gate}): diffusion of {} on its {}",
                    found.join(" and "),
                    side.name()
                ));
            }
            nets[slot] = *found.first().expect("a net");
            first_ats[slot] = at;
        }
        let (a, b) = (nets[0], nets[1]);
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
        let device = if matched.len() == 1 {
            self.mosfets.name(matched[0])
        } else {
            let mut candidates: Vec<&'m str> =
                matched.iter().map(|&idx| self.mosfets.name(idx)).collect();
            let mut of_no_size = false;
            if candidates.iter().all(|c| self.dummies.contains(c)) {
                let (width, length) = match direction {
                    Direction::Y => (channel.height(), channel.width()),
                    Direction::X => (channel.width(), channel.height()),
                };
                let sized: Vec<&'m str> = candidates
                    .iter()
                    .copied()
                    .filter(|&name| {
                        let m = self.mosfets.mosfet(name);
                        (m.finger_width_nm, m.length_nm) == (width, length)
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
                    let implants = self
                        .implant_index
                        .get_or_insert_with(|| ImplantIndex::build(self.implants, self.queries));
                    if let Some(own) = implants.polarity(channel, &mut self.implant_buf) {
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
            candidates[0]
        };
        let m = self.mosfets.mosfet(device);
        let source = (m.s != m.d).then_some(if a == m.s { first } else { second });
        let (source_at, drain_at) = if source == Some(second) {
            (first_ats[1], first_ats[0])
        } else {
            (first_ats[0], first_ats[1])
        };
        Ok((device, direction, source, source_at, drain_at))
    }
}

/// Every MOSFET finger of a finished cell and of the cells placed in it,
/// flat (`fingers.fingers`): `flat` the cell's shapes as `Cell.flat` gives
/// them, `walk` its cells as `Cell.walk` gives them, and `modules` the
/// circuit's modules, each its name and its MOSFETs, by name, in its
/// devices' order. The fingers by path and then from the bottom left, the
/// dummies that the cells report among them; or, where any is wrong, every
/// problem, in the Python's words and order: each cell's module missing,
/// each channel that isn't a finger of exactly one device or dummy, and
/// each device and dummy whose fingers there are other than its fingers
/// times its multiplier.
pub fn recognised(
    flat: &[Flat<'_>],
    walk: &[Placed<'_>],
    modules: &[(&str, Vec<(String, Mosfet)>)],
) -> Result<Vec<Found>, Vec<String>> {
    let mut by_name: HashMap<&str, &Vec<(String, Mosfet)>> = HashMap::new();
    for (name, mosfets) in modules {
        by_name.insert(name, mosfets);
    }
    let diffusion: Vec<&Flat<'_>> = flat.iter().filter(|s| s.layer == "diff").collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    let wells: Vec<Rect> = (flat.iter())
        .filter(|s| s.layer == "nwell")
        .map(|s| s.rect)
        .collect();
    let outline = edges(&wells);
    let region = geometry::Region::new(wells);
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
        let own: Vec<(usize, &Flat<'_>)> = (own_of(&by_path, placed.path).iter())
            .map(|&k| (k, &flat[k]))
            .collect();
        let channels: Vec<&Flat<'_>> = own
            .iter()
            .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
            .map(|&(_, s)| s)
            .collect();
        let mut fingers: Vec<Found> = Vec::new();
        if !channels.is_empty() {
            let polys: Vec<Shape<'_>> = (own.iter())
                .filter(|(_, s)| s.layer == "poly" && !s.net.is_empty())
                .map(|(_, s)| view(s))
                .collect();
            let regions_at: Vec<usize> = (own.iter())
                .filter(|(_, s)| s.layer == "diff" && !s.net.is_empty())
                .map(|(k, _)| *k)
                .collect();
            let regions: Vec<Shape<'_>> = regions_at.iter().map(|&k| view(&flat[k])).collect();
            let implants: Vec<Shape<'_>> = (own.iter())
                .filter(|(_, s)| is_implant(s.layer))
                .map(|(_, s)| view(s))
                .collect();
            let mut lookup = CellLookup::new(
                &polys,
                &regions,
                &implants,
                candidates.iter().copied(),
                &dummy_names,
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
                let (well, region_at) = region.lying(&channel);
                let mut nearby: Vec<(i128, Edge)> = (outline.iter())
                    .filter_map(|e| e.near(&channel).map(|d| (d, *e)))
                    .collect();
                nearby.sort();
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
                    wells: nearby.into_iter().map(|(_, e)| e).collect(),
                    dummy,
                });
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
