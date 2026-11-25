//! The fingers that a cell's channels are, as fingers.py recognises them
//! (proposals/done/lowering_in_rust.md, "Helpers outside the package"): each
//! channel's device among a module's MOSFETs, which way its gate runs and
//! which side its source is on, or what is wrong with it (`_finger`), from
//! the poly over it and the diffusion beside it (`_beside`), and the
//! diffusion that its source and drain enter (`diffusions`), telling
//! candidates of two polarities apart by the implant over the channel
//! (`polarity`); and the channels among a cell's own shapes that are each
//! a finger of one device (`channels`), which a statement of the same metal
//! reads (the crate `statements`' `gates`), and latchup.py and
//! techniques.py too. Canonical Rust, which the crate `statements` links
//! and fingers.py, latchup.py and techniques.py call through `_core`.
//! intervening_rows.py's `channels`, another function, is none of these.
//!
//! Each gives its answers in a stated order: a channel's devices by name,
//! its nets sorted, and the channels from the bottom left.

use std::collections::BTreeSet;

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
    let mut found: Vec<(String, usize)> = shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        .filter_map(|(at, s)| {
            finger(&s.rect, &polys, &regions, &implants, mosfets, &[])
                .ok()
                .map(|(device, _, _)| (device, at))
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

/// The diffusion `regions` that touch `channel` on `side`, as [`beside`]
/// finds them, by their indices among them, in their order.
fn beside_at(channel: &Rect, side: Side, regions: &[Shape<'_>]) -> Vec<usize> {
    let c = channel;
    regions
        .iter()
        .enumerate()
        .filter(|(_, shape)| {
            let r = &shape.rect;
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
        })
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
/// scan of every shape for each cell, quadratic in the placements (!1198's
/// review), shows there.
fn own_of<'b>(by_path: &'b std::collections::HashMap<&str, Vec<usize>>, path: &str) -> &'b [usize] {
    let own = by_path.get(path).map_or(&[][..], Vec::as_slice);
    #[cfg(test)]
    tests::VISITED.with(|visited| visited.set(visited.get() + own.len()));
    own
}

/// `pairs` as Python's dict of them holds them: each name at its first's
/// place, with its last's value.
fn dict_of<T: Clone>(pairs: impl IntoIterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut found: Vec<(String, T)> = Vec::new();
    for (name, value) in pairs {
        match found.iter_mut().find(|(known, _)| *known == name) {
            Some((_, held)) => *held = value,
            None => found.push((name, value)),
        }
    }
    found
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
    let mut by_name: std::collections::HashMap<&str, &Vec<(String, Mosfet)>> =
        std::collections::HashMap::new();
    for (name, mosfets) in modules {
        by_name.insert(name, mosfets);
    }
    let diffusion: Vec<&Flat<'_>> = flat.iter().filter(|s| s.layer == "diff").collect();
    let wells: Vec<Rect> = (flat.iter())
        .filter(|s| s.layer == "nwell")
        .map(|s| s.rect)
        .collect();
    let outline = edges(&wells);
    let region = geometry::Region::new(wells);
    // Each cell's shapes, by their indices among `flat`, in one pass, as the
    // Python's `by_path` held them.
    let mut by_path: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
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
        let mosfets = dict_of(module.iter().cloned());
        let dummies = dict_of(placed.dummies.iter().cloned());
        let candidates = dict_of(mosfets.iter().chain(dummies.iter()).cloned());
        let dummy_names: Vec<&str> = dummies.iter().map(|(name, _)| name.as_str()).collect();
        let own: Vec<(usize, &Flat<'_>)> = (own_of(&by_path, placed.path).iter())
            .map(|&k| (k, &flat[k]))
            .collect();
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
        let mut fingers: Vec<Found> = Vec::new();
        for (_, drawn) in own
            .iter()
            .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        {
            let channel = drawn.rect;
            let recognised = finger(
                &channel,
                &polys,
                &regions,
                &implants,
                &candidates,
                &dummy_names,
            );
            let (device, direction, source) = match recognised {
                Ok(found) => found,
                Err(wrong) => {
                    problems.push(format!("{where_}: channel at {channel}{wrong}"));
                    continue;
                }
            };
            let (source_at, drain_at) = diffusions(&channel, direction, source, &regions)
                .expect("a finger has diffusion on both its ends");
            // Its run in its own cell is its own drawing's, the cell's or a
            // flattened subcell's: another drawing's diffusion that touches
            // it there is no part of its source. Another cell's joins it as
            // drawn.
            let runs: Vec<Rect> = (diffusion.iter())
                .filter(|s| s.path != placed.path || s.scope == drawn.scope)
                .map(|s| s.rect)
                .collect();
            let (well, region_at) = region.lying(&channel);
            let mut nearby: Vec<(i128, Edge)> = (outline.iter())
                .filter_map(|e| e.near(&channel).map(|d| (d, *e)))
                .collect();
            nearby.sort();
            let dummy = dummy_names.contains(&device.as_str());
            fingers.push(Found {
                path: placed.path.to_owned(),
                module: placed.name.to_owned(),
                device,
                channel,
                direction,
                source,
                diffusion: run(&channel, direction, &runs),
                source_diffusion: regions_at[source_at],
                drain_diffusion: regions_at[drain_at],
                well,
                region: region_at,
                wells: nearby.into_iter().map(|(_, e)| e).collect(),
                dummy,
            });
        }
        let count = |name: &str| fingers.iter().filter(|f| f.device == name).count();
        let mut sorted = mosfets.clone();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = count(name);
            if i64::try_from(drawn).ok() != Some(expected) {
                let what = if expected == 1 { "finger" } else { "fingers" };
                problems.push(format!(
                    "{where_}: {name} has {expected} {what} in the schematic but {drawn} in the cell"
                ));
            }
        }
        let mut sorted = dummies.clone();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = count(name);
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
