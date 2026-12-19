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

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rows::OrderBound;
use metric::Solver;
use placing::{Expr, Footprint, PieceWidths, Wide};
use results::{Clusters, ClustersIndex, Way};
use shapes::Shape;
use spacings::Asked;
use statements::Relation;
use tech::{Tech, WideStubs};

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
fn nearest_cached<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
    cache: &mut Option<Option<i128>>,
) -> Result<Option<i128>, Error> {
    let (a, b, _) = constraints.unpinned_refs(&high.variable, &low.variable, 0);
    let pinned = |v: &str| i128::from(constraints.pinned.get(v).copied().unwrap_or(0));
    let shift = pinned(&low.variable) - pinned(&high.variable);
    if a == b {
        return Ok(Some(low.offset - high.offset + shift));
    }
    let dist = match *cache {
        Some(cached) => cached,
        None => {
            let found = constraints.distance(a, b)?;
            *cache = Some(found);
            found
        }
    };
    let Some(least) = dist else {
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
/// pads that a rail holds, and those that wires continuing rails cover,
/// with each wire's half width.
pub type Holding = (proofs::HeldRails, proofs::CoveredRails);

/// What rails hold each via pad on a layer, keyed by via name.
type HeldMap = proofs::HeldRails;

/// A pad of a via whose cuts the solve chooses, as `near_sides` reads it:
/// the ways of its cuts that make it larger than its one cut, each with its
/// pad about the via's point and what the proof takes the rails to hold where
/// that way is taken; the pad at its largest; and the layers that the rules
/// keep a space from it on.
struct Pad<'a> {
    big: Footprint,
    layers: Vec<String>,
    ways: Vec<(Way, Footprint, Cow<'a, HeldMap>)>,
    same_held: bool,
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

/// Lazy per-layer cache for `spacing::layer_space` and `tech.is_conductor`
/// inside [`near_sides`].
struct LayerCache<'a> {
    tech: &'a Tech,
    ids: HashMap<String, usize>,
    names: Vec<String>,
    conductor: Vec<bool>,
    spaces: HashMap<(usize, usize), i64>,
}

impl<'a> LayerCache<'a> {
    fn new(tech: &'a Tech) -> Self {
        LayerCache {
            tech,
            ids: HashMap::new(),
            names: Vec::new(),
            conductor: Vec::new(),
            spaces: HashMap::new(),
        }
    }

    fn id(&mut self, layer: &str) -> usize {
        if let Some(&id) = self.ids.get(layer) {
            return id;
        }
        let id = self.names.len();
        self.names.push(layer.to_string());
        self.conductor.push(self.tech.is_conductor(layer));
        self.ids.insert(layer.to_string(), id);
        id
    }

    #[inline]
    fn is_conductor(&self, id: usize) -> bool {
        self.conductor[id]
    }

    #[inline]
    fn layer_space(&mut self, a: usize, b: usize) -> Result<i64, tech::Error> {
        let key = if a <= b { (a, b) } else { (b, a) };
        if let Some(&space) = self.spaces.get(&key) {
            return Ok(space);
        }
        let space = spacing::layer_space(self.tech, &self.names[a], &self.names[b])?;
        self.spaces.insert(key, space);
        Ok(space)
    }
}

/// Evaluates `tech.wide_space(&f.layer, widths.width(f))` once into `cell`
/// when the width fits in 64 bits; falls back to `placing::wide_space_of` with
/// the pair's message on overflow.
#[inline]
fn wide_space_cached(
    cell: &OnceCell<Option<i64>>,
    tech: &Tech,
    widths: &PieceWidths,
    f: &Footprint,
    what: impl FnOnce() -> String,
) -> Result<i64, Error> {
    if let Some(cached) = cell.get() {
        return match *cached {
            Some(space) => Ok(space),
            None => Ok(placing::wide_space_of(
                tech,
                &f.layer,
                widths.width(f),
                what,
            )?),
        };
    }
    let width = widths.width(f);
    let Ok(taken) = i64::try_from(width) else {
        let _ = cell.set(None);
        return Ok(placing::wide_space_of(tech, &f.layer, width, what)?);
    };
    let space = tech.wide_space(&f.layer, taken)?;
    let _ = cell.set(Some(space));
    Ok(space)
}

/// `p`, a pad of a via whose cuts the solve chooses, as `near_sides` reads
/// it; None where no way makes it larger than its one cut.
#[allow(clippy::too_many_arguments)]
fn pad_ways<'a>(
    p: &Footprint,
    p_layer_id: usize,
    ways: &Ordered<String, Ordered<Way, Vec<Shape>>>,
    largest: &Footprint,
    by_layer: &Ordered<String, Vec<Of>>,
    by_layer_ids: &[usize],
    layer_cache: &mut LayerCache<'_>,
    holding: &Holding,
    all_held: &'a HeldMap,
) -> Result<Option<Pad<'a>>, Error> {
    let of = ways.get(p.owner.as_str()).expect("a choice's via's ways");
    let one = bounding_on(of.get(&Way::One).expect("a via's one cut"), &p.layer);
    let mut larger: Vec<(Way, Rect)> = Vec::new();
    for (way, pads) in of.iter() {
        if *way == Way::One {
            continue;
        }
        let found = bounding_on(pads, &p.layer);
        if found != one {
            larger.push((*way, found));
        }
    }
    if larger.is_empty() {
        return Ok(None);
    }
    let mut layers = vec![p.layer.clone()];
    for ((layer, _), &other_id) in by_layer.iter().zip(by_layer_ids) {
        if other_id != p_layer_id && layer_cache.layer_space(p_layer_id, other_id)? != 0 {
            layers.push(layer.clone());
        }
    }
    let (held, covered) = holding;
    let own_covered: Vec<&(String, String, i64)> = covered
        .get(p.owner.as_str())
        .into_iter()
        .flatten()
        .filter(|(_, layer, _)| *layer == p.layer)
        .collect();
    // Each larger way's pad, about the via's point, and what the proof
    // takes the rails to hold as it stands: a pad that a wire continuing a
    // rail covers is the rail's metal while it stays within the wire.
    let mut way_entries = Vec::with_capacity(larger.len());
    let mut same_held = true;
    for (way, b) in larger {
        let pad_fp = placing::at(
            &p.owner,
            &p.owner,
            &Shape::new(&p.layer, b, &p.net),
            p.joins.clone(),
        );
        let reach = [
            -i128::from(b.x0),
            i128::from(b.x1),
            -i128::from(b.y0),
            i128::from(b.y1),
        ]
        .into_iter()
        .max()
        .expect("four sides");
        let exceeds_own = own_covered
            .iter()
            .any(|(_, _, half)| reach > i128::from(*half));
        let found = if exceeds_own {
            same_held = false;
            let mut custom = held.clone();
            for (v, entries) in covered.iter() {
                for (source, layer, half) in entries {
                    if *v == p.owner && *layer == p.layer && reach > i128::from(*half) {
                        continue;
                    }
                    let entry = (source.clone(), layer.clone());
                    let list = custom.setdefault(v.clone(), Vec::new);
                    if !list.contains(&entry) {
                        list.push(entry);
                    }
                }
            }
            Cow::Owned(custom)
        } else {
            Cow::Borrowed(all_held)
        };
        way_entries.push((way, pad_fp, found));
    }
    Ok(Some(Pad {
        big: largest.clone(),
        layers,
        ways: way_entries,
        same_held,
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
    pub continued: &'a proofs::ContinuedRuns,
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
    let mut layer_cache = LayerCache::new(given.tech);
    let routed_layer_ids: Vec<usize> = footprints
        .iter()
        .enumerate()
        .map(|(i, f)| {
            by_layer
                .setdefault(f.layer.clone(), Vec::new)
                .push(Of::Routed(i));
            layer_cache.id(&f.layer)
        })
        .collect();
    let base_layer_ids: Vec<usize> = base
        .iter()
        .enumerate()
        .map(|(j, (f, _))| {
            by_layer
                .setdefault(f.layer.clone(), Vec::new)
                .push(Of::Base(j));
            layer_cache.id(&f.layer)
        })
        .collect();
    let by_layer_ids: Vec<usize> = by_layer
        .iter()
        .map(|(layer, _)| layer_cache.id(layer))
        .collect();
    let wide_routed: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); footprints.len()];
    let wide_base: Vec<OnceCell<Option<i64>>> = vec![OnceCell::new(); base.len()];
    let clustered_idx = given.clustered.index();
    let mut all_held = given.holding.0.clone();
    for (v, entries) in given.holding.1.iter() {
        let list = all_held.setdefault(v.clone(), Vec::new);
        for (source, layer, _) in entries {
            let entry = (source.clone(), layer.clone());
            if !list.contains(&entry) {
                list.push(entry);
            }
        }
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
        let Some(pad) = pad_ways(
            p,
            routed_layer_ids[i],
            given.ways,
            big,
            &by_layer,
            &by_layer_ids,
            &mut layer_cache,
            given.holding,
            &all_held,
        )?
        else {
            continue;
        };
        for layer in &pad.layers {
            for &q in by_layer.get(layer.as_str()).into_iter().flatten() {
                let (other, drawn, q_layer_id, q_wide) = match q {
                    Of::Routed(k) => (
                        largest[k].as_ref(),
                        None,
                        routed_layer_ids[k],
                        &wide_routed[k],
                    ),
                    Of::Base(j) => (None, Some(&base[j].1), base_layer_ids[j], &wide_base[j]),
                };
                if let Some(near) = near_pair(
                    constraints,
                    p,
                    footprint(q),
                    routed_layer_ids[i],
                    q_layer_id,
                    &wide_routed[i],
                    q_wide,
                    other,
                    drawn,
                    &pad,
                    given,
                    &mut layer_cache,
                    &clustered_idx,
                )? && let Some(near) = opened(constraints, near)?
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
#[allow(clippy::too_many_arguments)]
fn near_pair<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    p: &Footprint,
    q: &Footprint,
    p_layer_id: usize,
    q_layer_id: usize,
    p_wide: &OnceCell<Option<i64>>,
    q_wide: &OnceCell<Option<i64>>,
    largest: Option<&Footprint>,
    drawn: Option<&Shape>,
    pad: &Pad<'_>,
    given: &Near<'_>,
    layer_cache: &mut LayerCache<'_>,
    clustered_idx: &ClustersIndex<'_>,
) -> Result<Option<NearPair>, Error> {
    let tech = given.tech;
    let mut apart_idx: [usize; 3] = [0; 3];
    let mut apart_len = 0_usize;
    // A shape drawn before the routing of another net is kept from every
    // way; one of the pad's net, as a routed shape, from the ways that the
    // proof doesn't take as one conductor with it.
    if drawn.is_none() || q.net == p.net {
        if p.owner == q.object() {
            return Ok(None);
        }
        if pad.same_held {
            let (_, w_pad, w_held) = &pad.ways[0];
            if proofs::one_conductor(
                w_pad,
                q,
                given.continued,
                given.sources,
                w_held.as_ref(),
                given.pieces,
                given.rail_sides,
            ) {
                return Ok(None);
            }
            for idx in 0..pad.ways.len() {
                apart_idx[apart_len] = idx;
                apart_len += 1;
            }
        } else {
            for (idx, (_, w_pad, w_held)) in pad.ways.iter().enumerate() {
                if !proofs::one_conductor(
                    w_pad,
                    q,
                    given.continued,
                    given.sources,
                    w_held.as_ref(),
                    given.pieces,
                    given.rail_sides,
                ) {
                    apart_idx[apart_len] = idx;
                    apart_len += 1;
                }
            }
            if apart_len == 0 {
                return Ok(None);
            }
        }
    } else {
        for idx in 0..pad.ways.len() {
            apart_idx[apart_len] = idx;
            apart_len += 1;
        }
    }
    let mut base_gap = layer_cache.layer_space(p_layer_id, q_layer_id)?;
    if p_layer_id == q_layer_id && layer_cache.is_conductor(p_layer_id) {
        let what = || {
            format!(
                "{}'s pads near {} ({}, {})",
                p.owner, q.owner, q.layer, q.net
            )
        };
        base_gap = base_gap
            .max(wide_space_cached(q_wide, tech, given.widths, q, what)?)
            .max(wide_space_cached(p_wide, tech, given.widths, p, what)?);
    }
    let spaced_dist = spacings::least_distance(given.spaced, p, q);
    if spaced_dist > base_gap {
        base_gap = spaced_dist;
    }
    let own = Some((p.owner.as_str(), p.layer.as_str()));
    let gap = i128::from(base_gap).max(if drawn.is_some() {
        clustered_idx.before_gap(p, q, own)
    } else {
        clustered_idx.gap(p, q, own)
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
    // solve places them, by its own pad. All way pads of one via share the
    // same coordinate variables, so cache the four variable-pair distances
    // across ways.
    let other = largest.unwrap_or(q);
    let mut close = BTreeSet::new();
    let mut dist_cache: [Option<Option<i128>>; 4] = [None; 4];
    for &idx in &apart_idx[..apart_len] {
        let (way, w, _) = &pad.ways[idx];
        let near = under(
            nearest_cached(constraints, &w.x0, &other.x1, &mut dist_cache[0])?,
            gap,
        ) && under(
            nearest_cached(constraints, &other.x0, &w.x1, &mut dist_cache[1])?,
            gap,
        ) && under(
            nearest_cached(constraints, &w.y0, &other.y1, &mut dist_cache[2])?,
            gap,
        ) && under(
            nearest_cached(constraints, &other.y0, &w.y1, &mut dist_cache[3])?,
            gap,
        );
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
        let (a, b, units) = constraints.unpinned_refs(&d.before, &d.after, d.distance);
        if a == b {
            if units > 0 {
                continue; // the differences rule this side out
            }
            return Ok(None);
        }
        let back = constraints.distance(b, a)?;
        if back.is_some_and(|back| back + units * grid > 0) {
            continue; // the differences rule this side out
        }
        let least = constraints.distance(a, b)?;
        if least.is_some_and(|low| units - floor_div_wide(low, grid) <= 0) {
            // It stands on this side wherever the differences let it.
            return Ok(None);
        }
        open.push(Open {
            side: j,
            before: a.to_string(),
            after: b.to_string(),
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
        let what = || {
            format!(
                "{}'s pads near {} ({}, {})",
                p.owner, q.owner, q.layer, q.net
            )
        };
        // `q` at its width, its piece's where its layer reads pieces, and
        // the pad at its piece's there, as a stub of a wide plate keeps the
        // plate's space; a pad's own width, its one cut's, is narrow.
        gap = gap
            .max(placing::wide_space_of(
                tech,
                &q.layer,
                widths.width(q),
                what,
            )?)
            .max(placing::wide_space_of(
                tech,
                &p.layer,
                widths.width(p),
                what,
            )?);
    }
    let spaced_dist = spacings::least_distance(spaced, p, q);
    if spaced_dist > gap {
        gap = spaced_dist;
    }
    let array = if drawn {
        if clustered.before.is_empty() {
            0
        } else {
            let own = BTreeSet::from([(p.owner.clone(), p.layer.clone())]);
            clustered.before_gap(p, q, &own)
        }
    } else if clustered.pairs.is_empty() {
        0
    } else {
        let own = BTreeSet::from([(p.owner.clone(), p.layer.clone())]);
        clustered.gap(p, q, &own)
    };
    Ok(i128::from(gap).max(array))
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

/// Footprint edges as a compact fixed array `[x0, y0, x1, y1]`.
fn edges_of(f: &Footprint) -> [Expr; 4] {
    [f.x0.clone(), f.y0.clone(), f.x1.clone(), f.y1.clone()]
}

/// One side of an [`OrderBound`] (`first` or `second`), viewed by reference.
struct BoundEnd<'a> {
    owner: &'a str,
    layer: &'a str,
    net: &'a str,
    edges: &'a [Expr; 4],
    faces: bool,
}

/// Drop each [`NearPair`] from `near` whose separation is algebraically
/// dominated by every option of some open-order choice in `choice_bounds`
/// (`without_dominated`).
///
/// Soundness in both the decide pass and the draw pass requires that for a
/// non-empty choice `choice_bounds[c]`, every option `k` emits a non-room
/// [`OrderBound`] matching one of `pair`'s open sides `s` on the same axis,
/// direction, and unpinned variables, with exact `i128` nm distance `>=` the
/// decide-pass side distance and Draw-stable clearance (`base_offset_ord +
/// base_kept`) covering both the non-wide side spacing and any draw-pass
/// wide-metal clearance that the rebuilt order is not guaranteed to enforce
/// (accounting for shrinking one-axis-fixed `static_width`, zero `own_space`
/// overrides, and any offset between the ordered box and the actual shape `q`),
/// and with matching choice-pad provenance so grid rounding in
/// `choice_footprints` cannot weaken the order relative to `near_sides` in the
/// draw pass. Because `choice_bounds` is captured from the discovery problem
/// before `held_open` bars stated options, pinning a matching `order` statement
/// never changes which pairs are dropped.
pub fn without_dominated(
    near: Vec<NearPair>,
    footprints: &[Footprint],
    choice_bounds: &[Vec<Vec<OrderBound>>],
    pinned: &BTreeMap<String, i64>,
    spaces: &Spaces<'_>,
    ways: &Ordered<String, Ordered<Way, Vec<Shape>>>,
) -> Result<Vec<NearPair>, Error> {
    if near.is_empty() || choice_bounds.is_empty() {
        return Ok(near);
    }
    let tech = spaces.tech;
    let clustered_idx = spaces.clustered.index();

    // Index each choice via's unique footprint on a layer, and collect all
    // choice-pad boxes so non-choice `q` never matches a choice pad whose
    // Decide-pass edges are rounded out to the grid.
    type ChoicePadEntry<'a> = Option<(&'a Footprint, [Expr; 4])>;
    let mut choice_pad: HashMap<(&str, &str), ChoicePadEntry<'_>> = HashMap::new();
    let mut choice_boxes: HashSet<(&str, &str, [Expr; 4])> = HashSet::new();
    for f in footprints {
        if ways.get(f.owner.as_str()).is_none() {
            continue;
        }
        let edges = edges_of(f);
        choice_boxes.insert((f.layer.as_str(), f.net.as_str(), edges.clone()));
        choice_pad
            .entry((f.owner.as_str(), f.layer.as_str()))
            .and_modify(|slot| *slot = None)
            .or_insert(Some((f, edges)));
    }

    // A choice can only dominate a NearPair for pad box `K` if EVERY option
    // of the choice contains at least one bound mentioning `K`.
    type BoxKey<'a> = (&'a str, &'a str, &'a [Expr; 4]);
    let mut by_pad: HashMap<BoxKey<'_>, Vec<usize>> = HashMap::new();
    for (c_idx, options) in choice_bounds.iter().enumerate() {
        let Some((first_opt, rest)) = options.split_first() else {
            continue;
        };
        let mut common: HashSet<BoxKey<'_>> = HashSet::new();
        for b in first_opt {
            if !b.first_layer.is_empty() {
                common.insert((b.first_layer.as_str(), b.first_net.as_str(), &b.first_edges));
            }
            if !b.second_layer.is_empty() {
                common.insert((
                    b.second_layer.as_str(),
                    b.second_net.as_str(),
                    &b.second_edges,
                ));
            }
        }
        for opt in rest {
            if common.is_empty() {
                break;
            }
            let mut present: HashSet<BoxKey<'_>> = HashSet::new();
            for b in opt {
                if !b.first_layer.is_empty() {
                    present.insert((b.first_layer.as_str(), b.first_net.as_str(), &b.first_edges));
                }
                if !b.second_layer.is_empty() {
                    present.insert((
                        b.second_layer.as_str(),
                        b.second_net.as_str(),
                        &b.second_edges,
                    ));
                }
            }
            common.retain(|k| present.contains(k));
        }
        for key in common {
            by_pad.entry(key).or_default().push(c_idx);
        }
    }

    if by_pad.is_empty() {
        return Ok(near);
    }

    fn unpin_exact<'a>(
        pinned: &BTreeMap<String, i64>,
        before: &'a str,
        after: &'a str,
        distance: i128,
    ) -> (&'a str, &'a str, i128) {
        let (ua, pa) = match pinned.get(before) {
            Some(&at) => ("$zero", i128::from(at)),
            None => (before, 0),
        };
        let (ub, pb) = match pinned.get(after) {
            Some(&at) => ("$zero", i128::from(at)),
            None => (after, 0),
        };
        (ua, ub, distance + pa - pb)
    }

    // Lazily cached upper bounds on Draw-pass wide_space for choice pads on a
    // conductor layer, used only when `!faces` (e.g. against a layerless
    // object) or on a `WideStubs::Whole` layer where a choice via's pad could
    // widen a connected metal piece in the draw pass.
    let mut layer_whole: HashMap<String, bool> = HashMap::new();
    let mut layer_max_choice_wide: HashMap<String, i128> = HashMap::new();
    let mut via_max_wide: HashMap<(String, String), i128> = HashMap::new();

    let mut is_whole = |layer: &str| -> Result<bool, Error> {
        if let Some(&v) = layer_whole.get(layer) {
            return Ok(v);
        }
        let v = tech.wide_stubs(layer)? == WideStubs::Whole;
        layer_whole.insert(layer.to_string(), v);
        Ok(v)
    };

    let mut max_via_wide = |via: &str, layer: &str| -> Result<i128, Error> {
        let key = (via.to_string(), layer.to_string());
        if let Some(&v) = via_max_wide.get(&key) {
            return Ok(v);
        }
        let mut best = 0_i128;
        if let Some(of) = ways.get(via) {
            for (_, shapes) in of.iter() {
                if let Some(b) =
                    Rect::bounding(shapes.iter().filter(|s| s.layer == layer).map(|s| s.rect))
                {
                    let w = i128::from(placing::wide_space_of(
                        tech,
                        layer,
                        placing::narrowest(&b),
                        || format!("{via}'s pad on {layer}"),
                    )?);
                    best = best.max(w);
                }
            }
        }
        via_max_wide.insert(key, best);
        Ok(best)
    };

    let mut max_layer_wide = |layer: &str| -> Result<i128, Error> {
        if let Some(&v) = layer_max_choice_wide.get(layer) {
            return Ok(v);
        }
        let mut best = 0_i128;
        for (via, of) in ways.iter() {
            for (_, shapes) in of.iter() {
                if let Some(b) =
                    Rect::bounding(shapes.iter().filter(|s| s.layer == layer).map(|s| s.rect))
                {
                    let w = i128::from(placing::wide_space_of(
                        tech,
                        layer,
                        placing::narrowest(&b),
                        || format!("{via}'s pad on {layer}"),
                    )?);
                    best = best.max(w);
                }
            }
        }
        layer_max_choice_wide.insert(layer.to_string(), best);
        Ok(best)
    };

    let mut kept = Vec::with_capacity(near.len());
    for pair in near {
        let Some(Some((p_fp, p_edges))) = choice_pad.get(&(pair.via.as_str(), pair.layer.as_str()))
        else {
            kept.push(pair);
            continue;
        };
        let Some(candidates) = by_pad.get(&(p_fp.layer.as_str(), p_fp.net.as_str(), p_edges))
        else {
            kept.push(pair);
            continue;
        };
        let q = pair
            .other
            .as_ref()
            .expect("the shape that a near pair's pad comes near");
        let q_edges = edges_of(q);
        let q_is_choice = pair.base.is_none() && ways.get(q.owner.as_str()).is_some();

        let mut open_mask = [false; 4];
        for o in &pair.open {
            if o.side < 4 {
                open_mask[o.side] = true;
            }
        }
        if !open_mask.iter().any(|&v| v) {
            kept.push(pair);
            continue;
        }
        let pair_sides: [(&str, &str, i128); 4] = [
            unpin_exact(
                pinned,
                &pair.sides[0].before,
                &pair.sides[0].after,
                pair.sides[0].distance,
            ),
            unpin_exact(
                pinned,
                &pair.sides[1].before,
                &pair.sides[1].after,
                pair.sides[1].distance,
            ),
            unpin_exact(
                pinned,
                &pair.sides[2].before,
                &pair.sides[2].after,
                pair.sides[2].distance,
            ),
            unpin_exact(
                pinned,
                &pair.sides[3].before,
                &pair.sides[3].after,
                pair.sides[3].distance,
            ),
        ];

        let pair_base_offsets: [i128; 4] = [
            unpin_exact(
                pinned,
                &p_fp.x1.variable,
                &q.x0.variable,
                p_fp.x1.offset - q.x0.offset,
            )
            .2,
            unpin_exact(
                pinned,
                &q.x1.variable,
                &p_fp.x0.variable,
                q.x1.offset - p_fp.x0.offset,
            )
            .2,
            unpin_exact(
                pinned,
                &p_fp.y1.variable,
                &q.y0.variable,
                p_fp.y1.offset - q.y0.offset,
            )
            .2,
            unpin_exact(
                pinned,
                &q.y1.variable,
                &p_fp.y0.variable,
                q.y1.offset - p_fp.y0.offset,
            )
            .2,
        ];

        let non_wide_side = {
            let mut g = spacing::layer_space(tech, &p_fp.layer, &q.layer)?;
            let spaced_dist = spacings::least_distance(spaces.spaced, p_fp, q);
            if spaced_dist > g {
                g = spaced_dist;
            }
            let own = Some((p_fp.owner.as_str(), p_fp.layer.as_str()));
            let array = if pair.base.is_some() {
                clustered_idx.before_gap(p_fp, q, own)
            } else {
                clustered_idx.gap(p_fp, q, own)
            };
            i128::from(g).max(array)
        };

        let same_conductor = p_fp.layer == q.layer && tech.is_conductor(&p_fp.layer);
        let (p_wide_decide, q_wide_decide, whole_stubs) = if same_conductor {
            let what = || {
                format!(
                    "{}'s pads near {} ({}, {})",
                    p_fp.owner, q.owner, q.layer, q.net
                )
            };
            let pw = i128::from(placing::wide_space_of(
                tech,
                &p_fp.layer,
                spaces.widths.width(p_fp),
                what,
            )?);
            let qw = i128::from(placing::wide_space_of(
                tech,
                &q.layer,
                spaces.widths.width(q),
                what,
            )?);
            (pw, qw, is_whole(&p_fp.layer)?)
        } else {
            (0, 0, false)
        };

        let mut dominated = false;
        for &c_idx in candidates {
            let options = &choice_bounds[c_idx];
            if options.is_empty() {
                continue;
            }
            let mut all_options_cover = true;
            for opt_bounds in options {
                let mut opt_covers = false;
                'bounds: for b in opt_bounds {
                    let (ua_ord, ub_ord, dist_ord) =
                        unpin_exact(pinned, &b.before, &b.after, b.distance);
                    let first = BoundEnd {
                        owner: &b.first_owner,
                        layer: &b.first_layer,
                        net: &b.first_net,
                        edges: &b.first_edges,
                        faces: b.first_faces,
                    };
                    let second = BoundEnd {
                        owner: &b.second_owner,
                        layer: &b.second_layer,
                        net: &b.second_net,
                        edges: &b.second_edges,
                        faces: b.second_faces,
                    };
                    let sides_to_check: [usize; 2] = if b.across { [0, 1] } else { [2, 3] };
                    for s in sides_to_check {
                        if !open_mask[s] {
                            continue;
                        }
                        if ua_ord != pair_sides[s].0 || ub_ord != pair_sides[s].1 {
                            continue;
                        }
                        let (p_ord, q_ord) = if s == 0 || s == 2 {
                            (&first, &second)
                        } else {
                            (&second, &first)
                        };
                        if p_ord.layer != p_fp.layer
                            || p_ord.net != p_fp.net
                            || p_ord.edges != p_edges
                        {
                            continue;
                        }
                        if q_is_choice {
                            if q_ord.layer != q.layer
                                || q_ord.net != q.net
                                || q_ord.edges != &q_edges
                            {
                                continue;
                            }
                        } else if !q_ord.layer.is_empty()
                            && choice_boxes.contains(&(q_ord.layer, q_ord.net, q_ord.edges.clone()))
                        {
                            continue;
                        }
                        // Decide-pass dominance requires the exact emitted
                        // bound distance to cover the decide-pass side.
                        if dist_ord < pair_sides[s].2 {
                            continue;
                        }
                        // In the draw pass, `wide_space` in `order_differences`
                        // can shrink if a choice pad has one fixed wide span
                        // and one variable narrow span in Decide, so only
                        // `b.base_kept` (the non-`wide_space` floor) is
                        // unconditionally Draw-stable. The rebuilt order
                        // additionally guarantees `>= wide_space_draw` for an
                        // end only when no zero `own_space` override discards
                        // `wide_space`, that end faces the other on the same
                        // layer/owner (and exact edges off `Whole` layers), and
                        // `q` does not protrude past the ordered box
                        // (`base_offset_ord >= base_offset_side`).
                        let base_offset_ord = dist_ord - b.kept;
                        let stable_ord = base_offset_ord + b.base_kept;
                        let base_offset_side = pair_base_offsets[s];
                        let mut stable_needed = base_offset_side + non_wide_side;
                        if same_conductor {
                            let p_faces_guaranteed = !b.zero_override
                                && p_ord.faces
                                && p_ord.owner == p_fp.owner
                                && p_ord.layer == p_fp.layer
                                && base_offset_ord >= base_offset_side;
                            if !p_faces_guaranteed {
                                let bound = if whole_stubs {
                                    max_layer_wide(&p_fp.layer)?.max(p_wide_decide)
                                } else {
                                    max_via_wide(&pair.via, &p_fp.layer)?
                                };
                                stable_needed = stable_needed.max(base_offset_side + bound);
                            }
                            let q_faces_guaranteed = !b.zero_override
                                && q_ord.faces
                                && q_ord.owner == q.owner
                                && q_ord.layer == q.layer
                                && (whole_stubs || q_ord.edges == &q_edges)
                                && base_offset_ord >= base_offset_side;
                            if !q_faces_guaranteed {
                                let bound = if q_is_choice {
                                    if whole_stubs {
                                        max_layer_wide(&q.layer)?.max(q_wide_decide)
                                    } else {
                                        max_via_wide(&q.owner, &q.layer)?
                                    }
                                } else if pair.base.is_none() && whole_stubs {
                                    max_layer_wide(&p_fp.layer)?.max(q_wide_decide)
                                } else {
                                    q_wide_decide
                                };
                                stable_needed = stable_needed.max(base_offset_side + bound);
                            }
                        }
                        if stable_ord >= stable_needed {
                            opt_covers = true;
                            break 'bounds;
                        }
                    }
                }
                if !opt_covers {
                    all_options_cover = false;
                    break;
                }
            }
            if all_options_cover {
                dominated = true;
                break;
            }
        }
        if !dominated {
            kept.push(pair);
        }
    }
    Ok(kept)
}

#[cfg(test)]
#[path = "sides_tests.rs"]
mod tests;
