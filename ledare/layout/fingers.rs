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

#[cfg(test)]
#[path = "fingers_tests.rs"]
mod tests;
