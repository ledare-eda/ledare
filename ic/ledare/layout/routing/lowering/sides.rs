//! The pads' sides, an open choice of the solve's: the pads that a way of
//! their via's cuts brings near another shape (`near_sides`, `NearPair`),
//! which the choices of the vias' cuts state as rows of the solve
//! (via_rows' `choose_cuts`), so that the solve keeps each option's pads
//! apart as it keeps any pad (decisions/authored_routing.md, "The lowering
//! makes room for a second cut at every via that would make a ..."), and
//! the side of it that each stands on in the draw pass (`side_choice`). The
//! width of a shape that the rules take for its wide metal's space is
//! refused past the 64 bits in which they take it, before they take it, a
//! restriction of the input (decisions/authored_routing.md, "The lowering's
//! requests and its results ... are messages ...").

use std::collections::BTreeSet;

use constraints::{Chooses, Constraints};
use exact::Ordered;
use geometry::Rect;
use metric::Solver;
use placing::{Expr, Footprint, Wide};
use results::{Clusters, Way};
use shapes::Shape;
use spacings::Asked;
use tech::Tech;

/// A pad of `via`'s that some of the ways of its cuts make larger than its
/// one cut's, near a shape of another net's, or of its own that the proof
/// doesn't take as one conductor with it, which no relation proves it apart
/// from (`NearPair`): `ways`, those that bring it within the space of the
/// shape where the single-cut pass placed the two; `sides`, the four sides
/// of the shape that it may stand on, as differences; why; and the pad's
/// layer, the shape that it comes near, and the shape drawn before the
/// routing that that stands for, where it does, by which the choice of its
/// side is keyed.
#[derive(Clone, Debug, PartialEq)]
pub struct NearPair {
    pub via: String,
    pub ways: BTreeSet<Way>,
    pub sides: Vec<Wide>,
    pub why: String,
    pub layer: String,
    pub other: Option<Footprint>,
    pub base: Option<Shape>,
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
/// side of it.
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
                )
            })
            .collect();
        if apart.is_empty() {
            return Ok(None);
        }
    }
    let mut gap = spacing::layer_space(tech, &p.layer, &q.layer)?;
    if p.layer == q.layer && tech.is_conductor(&p.layer) {
        let what = format!(
            "{}'s pads near {} ({}, {})",
            p.owner, q.owner, q.layer, q.net
        );
        gap = gap.max(placing::wide_space(
            tech,
            &q.layer,
            placing::static_width(q),
            &what,
        )?);
    }
    if let Some(least) = spacings::least(given.spaced, p, q)
        && least.distance > gap
    {
        gap = least.distance;
    }
    let own = BTreeSet::from([(p.owner.clone(), p.layer.clone())]);
    // In i128 from here, as an arrays' gap among them is, so that the
    // larger of the two is held exactly.
    let gap = i128::from(gap).max(if drawn.is_some() {
        given.clustered.before_gap(p, q, &own)
    } else {
        given.clustered.gap(p, q, &own)
    });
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
    let names = [p.owner.as_str(), q.owner.as_str()];
    let sides = [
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
            &why,
            &names,
        )
    })
    .collect();
    Ok(Some(NearPair {
        via: p.owner.clone(),
        ways: close,
        sides,
        why,
        layer: p.layer.clone(),
        other: Some(q.clone()),
        base: drawn.cloned(),
    }))
}

/// `pair`'s pad on one of its sides of the shape that it comes near, left,
/// right, below or above, a choice of the solve's (`side_choice`,
/// `Constraints::one_of`), each option relaxed by as little as the
/// differences allow; none where a side holds wherever the rows let it.
/// The binaries of the sides that may hold, in that order.
pub fn side_choice<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    name: &str,
    pair: &NearPair,
    big: i128,
) -> Result<Vec<String>, Error> {
    let mut needs: Vec<i128> = Vec::new();
    for side in &pair.sides {
        let (ua, ub, units) = constraints.unpinned(&side.before, &side.after, side.distance);
        let low = if ua == ub {
            None
        } else {
            constraints.distance(&ua, &ub)?
        };
        needs.push(match low {
            None => big,
            Some(low) => units * i128::from(constraints.grid) - low,
        });
    }
    let least = *needs.iter().min().expect("four sides");
    if least <= 0 {
        return Ok(Vec::new());
    }
    let most = *needs.iter().max().expect("four sides");
    let options: Vec<Vec<Wide>> = pair.sides.iter().map(|s| vec![s.clone()]).collect();
    Ok(constraints.one_of(
        name,
        Chooses::PadSide,
        &options,
        &pair.why,
        std::slice::from_ref(&pair.via),
        big.min(most),
        None,
    )?)
}

#[cfg(test)]
#[path = "sides_tests.rs"]
mod tests;
