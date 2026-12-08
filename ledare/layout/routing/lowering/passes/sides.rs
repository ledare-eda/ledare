// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pads' sides, an open choice of the solve's: the pads that a way of
//! their via's cuts brings near another shape (`near_sides`, `NearPair`),
//! found in the decide pass's discovery problem with the sides of the
//! shape that each may stand on there (`opened`, `Open`), which the choices
//! of the vias' cuts state as rows of the solve (via_rows' `choose_cuts`),
//! so that the solve keeps each option's pads apart as it keeps any pad
//! (decisions/routing.md, "The lowering makes room for a second cut at
//! every via that would make a ..."), and whose ties the decide pass breaks
//! after the gaps'; the side that the pads of a key stand on at the solve's
//! point, which the decision carries and a drawing reports where the solve
//! chose it (`key_relation`); and the differences that a statement of a
//! side, or a side that the decision carries, holds in place of the choice
//! (`stated`), by the space that the choice keeps (`gap`). The width of a
//! shape that the rules take for its wide metal's space is refused past the
//! 64 bits in which they take it, before they take it, a restriction of the
//! input (decisions/routing.md, "The lowering's requests and its results
//! ... are messages ...").

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use metric::Solver;
use placing::{Expr, Footprint, PieceWidths, Wide};
use results::{Clusters, Way};
use shapes::Shape;
use spacings::Asked;
use statements::Relation;
use tech::Tech;

/// A pad of `via`'s that some of the ways of its cuts make larger than its
/// one cut's, near a shape of another net's, or of its own that the proof
/// doesn't take as one conductor with it, which no relation proves it apart
/// from (`NearPair`): `ways`, those that bring it within the space of the
/// shape wherever the differences let the two stand; `sides`, the four
/// sides of the shape that it may stand on, as differences; why; the pad's
/// layer, the shape that it comes near, and the shape drawn before the
/// routing that that stands for, where it does, by which the choice of its
/// side is keyed; the sides that the differences where it was found leave
/// it (`open`, `opened`), each a binary of the solve's; and whether a
/// statement of a side holds its key (`stated`), which leaves the solve
/// none of its sides to choose.
#[derive(Clone, Debug, PartialEq)]
pub struct NearPair {
    pub via: String,
    pub ways: BTreeSet<Way>,
    pub sides: Vec<Wide>,
    pub why: String,
    pub layer: String,
    pub other: Option<Footprint>,
    pub base: Option<Shape>,
    pub open: Vec<Open>,
    pub stated: bool,
}

/// A side of the shape that a near pair's pad may stand on, as the
/// differences where the pair was found leave it (`Open`, `opened`): its
/// place among the four (`NearPair::sides`, in `RELATIONS`' order); its
/// difference's variables and its distance in grid steps as the edges
/// state them (`Constraints::unpinned`); and the least that the differences
/// let its `after` stand above its `before` there, in nm, None where
/// nothing bounds it, from which its row's relaxation is read
/// (via_rows' `near_stated`), so that no later bound of the solve's, as a
/// statement's, changes which sides a pad may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    pub side: usize,
    pub before: String,
    pub after: String,
    pub units: i128,
    pub least: Option<i128>,
}

/// Why the pads' sides can't be found: a width past the 64 bits in which
/// the rules take one, the lowering's refusal in its words (a
/// `LayoutError`); the metric's failure, where a proof's bound couldn't be
/// solved for; or the rules' error.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Metric(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        Error::Metric(error)
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<placing::Wider> for Error {
    fn from(error: placing::Wider) -> Error {
        match error {
            placing::Wider::Layout(text) => Error::Layout(text),
            placing::Wider::Rules(error) => Error::Rules(error),
        }
    }
}

/// The least that `low` can stand above `high` by the differences: how far
/// apart they are at the nearest, None where nothing bounds it, which is
/// under every gap (`under`).
fn nearest<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
) -> Result<Option<i128>, Error> {
    let (a, b, _) = constraints.unpinned(&high.variable, &low.variable, 0);
    let pinned = |v: &str| i128::from(constraints.pinned.get(v).copied().unwrap_or(0));
    let shift = pinned(&low.variable) - pinned(&high.variable);
    if a == b {
        return Ok(Some(low.offset - high.offset + shift));
    }
    let Some(least) = constraints.distance(&a, &b)? else {
        return Ok(None);
    };
    Ok(Some(least + shift + low.offset - high.offset))
}

/// Whether `found`, a distance or None where nothing bounds it, is under
/// `gap`: one that nothing bounds is under every gap.
fn under(found: Option<i128>, gap: i128) -> bool {
    found.is_none_or(|d| d < gap)
}

/// What the proof takes the rails to hold (`proofs::holding`): the vias'
/// pads that a rail holds, and those that a wire continuing a rail covers,
/// with the wire's half width.
pub type Holding = (
    Ordered<String, (String, String)>,
    Ordered<String, (String, String, i64)>,
);

/// A pad of a via whose cuts the solve chooses, as `near_sides` reads it:
/// the ways of its cuts that make it larger than its one cut, each with its
/// box about the via's point; the pad at its largest; the layers that the
/// rules keep a space from it on; each way's pad about the via's point; and
/// what the proof takes the rails to hold where that way is taken.
struct Pad {
    larger: Ordered<Way, Rect>,
    big: Footprint,
    layers: Vec<String>,
    way_pads: Ordered<Way, Footprint>,
    way_held: Ordered<Way, Ordered<String, (String, String)>>,
}

/// The rectangle that bounds `shapes`' on `layer`; every way of a via's
/// cuts has pads on each of its footprints' layers.
fn bounding_on(shapes: &[Shape], layer: &str) -> Rect {
    Rect::bounding(shapes.iter().filter(|s| s.layer == layer).map(|s| s.rect))
        .expect("a way's pad on the footprint's layer")
}

/// A footprint of the routing's or one drawn before it, by its place among
/// them, so that two equal footprints stay two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Routed(usize),
    Base(usize),
}

/// `p`, a pad of a via whose cuts the solve chooses, as `near_sides` reads
/// it; None where no way makes it larger than its one cut.
fn pad_ways(
    tech: &Tech,
    p: &Footprint,
    ways: &Ordered<String, Ordered<Way, Vec<Shape>>>,
    largest: &Footprint,
    by_layer: &Ordered<String, Vec<Of>>,
    holding: &Holding,
) -> Result<Option<Pad>, Error> {
    let of = ways.get(p.owner.as_str()).expect("a choice's via's ways");
    let one = bounding_on(of.get(&Way::One).expect("a via's one cut"), &p.layer);
    let mut larger: Ordered<Way, Rect> = Ordered::new();
    for (way, pads) in of.iter() {
        if *way == Way::One {
            continue;
        }
        let found = bounding_on(pads, &p.layer);
        if found != one {
            larger.insert(*way, found);
        }
    }
    if larger.is_empty() {
        return Ok(None);
    }
    let mut layers = vec![p.layer.clone()];
    for (layer, _) in by_layer.iter() {
        if *layer != p.layer && spacing::layer_space(tech, &p.layer, layer)? != 0 {
            layers.push(layer.clone());
        }
    }
    let (held, covered) = holding;
    // Each larger way's pad, about the via's point, and what the proof
    // takes the rails to hold as it stands: a pad that a wire continuing a
    // rail covers is the rail's metal while it stays within the wire.
    let mut way_pads = Ordered::new();
    let mut way_held = Ordered::new();
    for (way, b) in larger.iter() {
        way_pads.insert(
            *way,
            placing::at(
                &p.owner,
                &p.owner,
                &Shape::new(&p.layer, *b, &p.net),
                p.joins.clone(),
            ),
        );
        let mut found = held.clone();
        for (v, (source, layer, half)) in covered.iter() {
            let reach = [
                -i128::from(b.x0),
                i128::from(b.x1),
                -i128::from(b.y0),
                i128::from(b.y1),
            ]
            .into_iter()
            .max()
            .expect("four sides");
            if *v != p.owner || reach <= i128::from(*half) || *layer != p.layer {
                found.insert(v.clone(), (source.clone(), layer.clone()));
            }
        }
        way_held.insert(*way, found);
    }
    Ok(Some(Pad {
        larger,
        big: largest.clone(),
        layers,
        way_pads,
        way_held,
    }))
}

/// What `near_sides` reads beyond the footprints: the rules, the ways of
/// each choice's via's cuts (`ways`), the spacings that the statements
/// ask, the arrays' rule, the wires that continue a rail and the graph's
/// pins' sources, which the proof reads (`one_conductor`), and what the
/// proof takes the rails to hold (`holding`).
pub struct Near<'a> {
    pub tech: &'a Tech,
    pub ways: &'a Ordered<String, Ordered<Way, Vec<Shape>>>,
    pub spaced: &'a Asked,
    pub clustered: &'a Clusters,
    pub continued: &'a Ordered<String, String>,
    pub sources: &'a Ordered<String, String>,
    pub holding: &'a Holding,
    pub pieces: &'a Ordered<String, usize>,
    pub rail_sides: &'a proofs::RailSides,
    /// The width at which a pad's side reads each routed shape for its wide
    /// metal's space (`placing::PieceWidths`).
    pub widths: &'a PieceWidths,
}

/// The pads of the vias whose cuts the solve chooses, each with the ways of
/// its cuts that make it larger than its one cut's, and the shapes that
/// they come near (`near_sides`): of every footprint and every shape drawn
/// before the routing (`base`, moving with its row, each with its joints),
/// those of another net, or of the via's own that the proof doesn't take
/// as one conductor with it, on a layer that the rules keep a space from
/// the pad's, which no relation proves apart from the pad at its largest,
/// and which the pad would come within the space of where the differences
/// let them stand, each at its largest. Each way that makes the pad larger
/// and that the proof doesn't take as one conductor with the shape takes a
/// side of it, of those that the differences leave it (`opened`); a pair
/// with a side that they hold wherever the two stand is none.
pub fn near_sides<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    base: &[(Footprint, Shape)],
    given: &Near<'_>,
) -> Result<Vec<NearPair>, Error> {
    let mut by_layer: Ordered<String, Vec<Of>> = Ordered::new();
    for (i, f) in footprints.iter().enumerate() {
        by_layer
            .setdefault(f.layer.clone(), Vec::new)
            .push(Of::Routed(i));
    }
    for (j, (f, _)) in base.iter().enumerate() {
        by_layer
            .setdefault(f.layer.clone(), Vec::new)
            .push(Of::Base(j));
    }
    // Each choice pad's largest, about its point, for its shape near
    // another's.
    let mut largest: Vec<Option<Footprint>> = vec![None; footprints.len()];
    for (i, f) in footprints.iter().enumerate() {
        if let Some(of) = given.ways.get(f.owner.as_str()) {
            let every: Vec<Shape> = of.iter().flat_map(|(_, s)| s.iter().cloned()).collect();
            let b = bounding_on(&every, &f.layer);
            largest[i] = Some(placing::at(
                &f.owner,
                &f.owner,
                &Shape::new(&f.layer, b, &f.net),
                f.joins.clone(),
            ));
        }
    }
    let footprint = |of: Of| match of {
        Of::Routed(i) => &footprints[i],
        Of::Base(j) => &base[j].0,
    };
    let mut found = Vec::new();
    for (i, p) in footprints.iter().enumerate() {
        if given.ways.get(p.owner.as_str()).is_none() {
            continue;
        }
        let big = largest[i].as_ref().expect("a choice pad's largest");
        let Some(pad) = pad_ways(given.tech, p, given.ways, big, &by_layer, given.holding)? else {
            continue;
        };
        for layer in &pad.layers {
            for &q in by_layer.get(layer.as_str()).into_iter().flatten() {
                let other = match q {
                    Of::Routed(k) => largest[k].as_ref(),
                    Of::Base(_) => None,
                };
                let drawn = match q {
                    Of::Base(j) => Some(&base[j].1),
                    Of::Routed(_) => None,
                };
                if let Some(near) =
                    near_pair(constraints, p, footprint(q), other, drawn, &pad, given)?
                    && let Some(near) = opened(constraints, near)?
                {
                    found.push(near);
                }
            }
        }
    }
    Ok(found)
}

/// `p`'s pad near `q`, `q`'s largest `largest` where it is a choice pad,
/// `drawn` the shape drawn before the routing that `q` stands for, where it
/// does: with the ways that bring it within the rules' space of `q`
/// wherever the differences let the two stand and the sides of `q` that it
/// may stand on; None where the proof takes them as one conductor, the
/// rules keep no space between them, a relation proves them apart, or no
/// way brings the pad near. `q`'s width for its wide metal's space is
/// refused past the 64 bits in which the rules take it.
fn near_pair<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    p: &Footprint,
    q: &Footprint,
    largest: Option<&Footprint>,
    drawn: Option<&Shape>,
    pad: &Pad,
    given: &Near<'_>,
) -> Result<Option<NearPair>, Error> {
    let tech = given.tech;
    let mut apart: BTreeSet<Way> = pad.larger.iter().map(|(w, _)| *w).collect();
    // A shape drawn before the routing of another net is kept from every
    // way; one of the pad's net, as a routed shape, from the ways that the
    // proof doesn't take as one conductor with it.
    if drawn.is_none() || q.net == p.net {
        apart = pad
            .larger
            .iter()
            .map(|(w, _)| *w)
            .filter(|w| {
                !proofs::one_conductor(
                    pad.way_pads.get(w).expect("a way's pad"),
                    q,
                    given.continued,
                    given.sources,
                    pad.way_held.get(w).expect("a way's rails"),
                    given.pieces,
                    given.rail_sides,
                )
            })
            .collect();
        if apart.is_empty() {
            return Ok(None);
        }
    }
    let gap = gap(
        tech,
        given.spaced,
        given.clustered,
        given.widths,
        p,
        q,
        drawn.is_some(),
    )?;
    if gap == 0 {
        return Ok(None);
    }
    let big = &pad.big;
    for (upper, lower) in [
        (&q.x0, &big.x1),
        (&big.x0, &q.x1),
        (&q.y0, &big.y1),
        (&big.y0, &q.y1),
    ] {
        if proofs::proven(constraints, upper, lower, gap, false)? {
            return Ok(None);
        }
    }
    // Near wherever the differences let the two stand, the other at its
    // largest: each of the pad's ways that may come near it wherever the
    // solve places them, by its own pad.
    let other = largest.unwrap_or(q);
    let mut close = BTreeSet::new();
    for way in &apart {
        let w = pad.way_pads.get(way).expect("a way's pad");
        let mut near = true;
        for (pad_low, pad_high, other_low, other_high) in [
            (&w.x0, &w.x1, &other.x0, &other.x1),
            (&w.y0, &w.y1, &other.y0, &other.y1),
        ] {
            // Near only where it comes within the gap on both axes, both
            // ways: the first distance that doesn't settles it.
            if !under(nearest(constraints, pad_low, other_high)?, gap)
                || !under(nearest(constraints, other_low, pad_high)?, gap)
            {
                near = false;
                break;
            }
        }
        if near {
            close.insert(*way);
        }
    }
    if close.is_empty() {
        return Ok(None);
    }
    let why = format!(
        "{}: its pads two cuts apart from {} ({}, {}) on one side",
        p.owner, q.owner, q.layer, q.net
    );
    let sides = sides_of(p, q, gap, &why);
    Ok(Some(NearPair {
        via: p.owner.clone(),
        ways: close,
        sides,
        why,
        layer: p.layer.clone(),
        other: Some(q.clone()),
        base: drawn.cloned(),
        open: Vec::new(),
        stated: false,
    }))
}

/// `pair` with the sides of its shape that its pad may stand on, as the
/// differences of `constraints` leave them (`opened`, `Open`): each but
/// those that they rule out, a side whose difference can't hold wherever
/// they let the two stand, in their order; None where one of them holds
/// wherever they let the two stand, which leaves the pad no side to choose.
/// The decide pass reads them in its discovery problem, before the bounds
/// that statements give, so that a statement, of a gap, a room, an order
/// or a side, bars a side in the solve alone (decisions/routing.md, "The
/// lowering's input, the IR and the statements, ...").
pub fn opened<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    mut pair: NearPair,
) -> Result<Option<NearPair>, Error> {
    let grid = i128::from(constraints.grid);
    let mut open = Vec::new();
    for (j, d) in pair.sides.iter().enumerate() {
        let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
        if a == b {
            if units > 0 {
                continue; // the differences rule this side out
            }
            return Ok(None);
        }
        let back = constraints.distance(&b, &a)?;
        if back.is_some_and(|back| back + units * grid > 0) {
            continue; // the differences rule this side out
        }
        let least = constraints.distance(&a, &b)?;
        if least.is_some_and(|low| units - floor_div_wide(low, grid) <= 0) {
            // It stands on this side wherever the differences let it.
            return Ok(None);
        }
        open.push(Open {
            side: j,
            before: a,
            after: b,
            units,
            least,
        });
    }
    pair.open = open;
    Ok(Some(pair))
}

/// The space that `p`'s pad keeps from `q` on a side of it, which a choice
/// of that side holds and a statement of it holds alike (`gap`): the
/// rules' between their layers, on one conductor's layer at least its wide
/// metal's space by `q`'s width, refused past the 64 bits in which the
/// rules take it; at least the space that a statement of spacing asks
/// between the two (`spaced`); and at least the arrays' gap between them,
/// from a shape drawn before the routing (`drawn`) as the arrays' rule
/// holds a via from those cuts. In i128, as an arrays' gap is, so that the
/// larger of them is held exactly.
pub fn gap(
    tech: &Tech,
    spaced: &Asked,
    clustered: &Clusters,
    widths: &PieceWidths,
    p: &Footprint,
    q: &Footprint,
    drawn: bool,
) -> Result<i128, Error> {
    let mut gap = spacing::layer_space(tech, &p.layer, &q.layer)?;
    if p.layer == q.layer && tech.is_conductor(&p.layer) {
        let what = format!(
            "{}'s pads near {} ({}, {})",
            p.owner, q.owner, q.layer, q.net
        );
        // `q` at its width, its piece's where its layer reads pieces, and
        // the pad at its piece's there, as a stub of a wide plate keeps the
        // plate's space; a pad's own width, its one cut's, is narrow.
        gap = gap
            .max(placing::wide_space(tech, &q.layer, widths.width(q), &what)?)
            .max(placing::wide_space(tech, &p.layer, widths.width(p), &what)?);
    }
    if let Some(least) = spacings::least(spaced, p, q)
        && least.distance > gap
    {
        gap = least.distance;
    }
    let own = BTreeSet::from([(p.owner.clone(), p.layer.clone())]);
    Ok(i128::from(gap).max(if drawn {
        clustered.before_gap(p, q, &own)
    } else {
        clustered.gap(p, q, &own)
    }))
}

/// `p`'s pad on each side of `q`, `gap` apart, for `why` (`sides_of`): left
/// of it, right of it, below it and above it, in `RELATIONS`' order, each
/// a difference of their edges, naming the two.
fn sides_of(p: &Footprint, q: &Footprint, gap: i128, why: &str) -> Vec<Wide> {
    let names = [p.owner.as_str(), q.owner.as_str()];
    [
        (&q.x0, &p.x1),
        (&p.x0, &q.x1),
        (&q.y0, &p.y1),
        (&p.y0, &q.y1),
    ]
    .into_iter()
    .map(|(upper, lower)| {
        Wide::new(
            &lower.variable,
            &upper.variable,
            lower.offset - upper.offset + gap,
            why,
            &names,
        )
    })
    .collect()
}

/// What a statement of a side reads beyond its pads and its item's shapes
/// (`Spaces`): the rules, the spacings that the statements ask, and the
/// arrays' rule, from which each pair's space is the choice's (`gap`).
pub struct Spaces<'a> {
    pub tech: &'a Tech,
    pub spaced: &'a Asked,
    pub clustered: &'a Clusters,
    pub widths: &'a PieceWidths,
}

/// Whether a pad on `layer` keeps a space from a shape on `other`, the
/// layers whose shapes a pad comes near (`pad_ways`): its own, and each
/// that the rules keep a space from it.
pub fn spaced_from(tech: &Tech, layer: &str, other: &str) -> Result<bool, Error> {
    Ok(layer == other || spacing::layer_space(tech, layer, other)? != 0)
}

/// The differences that a side of an item's shapes that a via's pads stand
/// on holds (`stated`), a statement's or one that the decision carries:
/// each pad of `pads` apart from each shape of `shapes`, each with whether
/// it is drawn before the routing, on the side `relation`, by the space
/// that the choice of that side keeps between them (`gap`), each naming
/// `why`, the statement or the decision's side, as its reason, so that a
/// conflict that it is among names it.
pub fn stated(
    relation: Relation,
    why: &str,
    pads: &[&Footprint],
    shapes: &[(&Footprint, bool)],
    spaces: &Spaces<'_>,
) -> Result<Vec<Wide>, Error> {
    let k = RELATIONS
        .iter()
        .position(|r| *r == relation)
        .expect("one of the four relations");
    let mut held = Vec::new();
    for p in pads {
        for &(q, drawn) in shapes {
            let gap = gap(
                spaces.tech,
                spaces.spaced,
                spaces.clustered,
                spaces.widths,
                p,
                q,
                drawn,
            )?;
            held.push(sides_of(p, q, gap, why).swap_remove(k));
        }
    }
    Ok(held)
}

/// The side of the shape that `pair`'s pad stands on at `point`, the
/// solve's coordinates (`side_at`): the first of its four sides, left of,
/// right of, below, above, whose difference holds there, as
/// `Constraints::settle` takes the first of a choice's options that the
/// point stands in, which it then holds; None where none holds. Every
/// variable of a side is the solve's, which its point gives: a footprint
/// names no pinned variable, as `placing::moving` takes a shape of a pinned
/// row from the origin.
pub fn side_at(pair: &NearPair, point: &HashMap<&str, i128>) -> Option<Relation> {
    let at = |variable: &str| -> i128 {
        *point
            .get(variable)
            .unwrap_or_else(|| panic!("a side's variable {variable}, which the solve gives"))
    };
    pair.sides
        .iter()
        .zip(RELATIONS)
        .find(|(side, _)| at(&side.after) - at(&side.before) >= side.distance)
        .map(|(_, relation)| relation)
}

/// The side that each of `pads` stands on of each of `shapes`, as a
/// statement of a side would hold it, at `point`, the solve's coordinates
/// (`key_relation`): the first of left of, right of, below and above whose
/// difference holds there for every pad and every shape, None where none
/// does, where the pads stand on different sides of the shapes.
pub fn key_relation(
    pads: &[&Footprint],
    shapes: &[(&Footprint, bool)],
    point: &HashMap<&str, i128>,
    spaces: &Spaces<'_>,
) -> Result<Option<Relation>, Error> {
    let at = |variable: &str| -> i128 {
        *point
            .get(variable)
            .unwrap_or_else(|| panic!("a side's variable {variable}, which the solve gives"))
    };
    let mut every: Vec<Vec<Wide>> = Vec::new();
    for p in pads {
        for &(q, drawn) in shapes {
            let gap = gap(
                spaces.tech,
                spaces.spaced,
                spaces.clustered,
                spaces.widths,
                p,
                q,
                drawn,
            )?;
            every.push(sides_of(p, q, gap, ""));
        }
    }
    Ok(RELATIONS.into_iter().enumerate().find_map(|(k, relation)| {
        every
            .iter()
            .all(|sides| at(&sides[k].after) - at(&sides[k].before) >= sides[k].distance)
            .then_some(relation)
    }))
}

/// The relation of a pad to the shape that it comes near on each of its
/// sides, in their order (`NearPair::sides`): the pad left of, right of,
/// below and above the shape.
const RELATIONS: [Relation; 4] = [
    Relation::LeftOf,
    Relation::RightOf,
    Relation::Below,
    Relation::Above,
];

#[cfg(test)]
#[path = "sides_tests.rs"]
mod tests;
