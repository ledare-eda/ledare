// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic clearance between independently placed shape sets: the
//! logic of spacing.py, which calls it through ledare.layout._core
//! (proposals/done/rows_in_rust.md, step 6), on the rules of the crate `tech`
//! that its `Tech` holds.
//!
//! A shape and an obstacle are Python's values, `Shape` and `Obstacle`
//! of spacing.py; here they borrow their layers and nets, and an obstacle
//! names the shape that it was made of by its index, so that spacing.py
//! returns that shape. Lengths are whole nm, and a sum that could pass 64
//! bits is computed in 128, as Python's integers would hold it.

use geometry::{Intervals, Rect};
use std::collections::{BTreeMap, HashSet};
use tech::{Error, LeastRows, Tech, WideStubs};

/// A rectangle on a layer, part of `net` (Python's `Shape`, of which the
/// spacing reads these).
///
/// Mirrored: `ledare.layout.cell.Shape`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape<'a> {
    pub layer: &'a str,
    pub rect: Rect,
    pub net: &'a str,
}

/// A shape, and the space other shapes on its layer must keep from it.
/// Shapes of its net may join it instead, if it `joins` them. A projected
/// top plate (`plate`) allows only disjoint or enclosing shapes. Its
/// Python went in deletion F while the Rust kept it, so `clears` is the
/// Rust's alone (mirrored_test.py's `RUST_ONLY`).
///
/// Mirrored: `ledare.layout.spacing.Obstacle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Obstacle<'a> {
    /// The index of the shape that it was made of, among those given.
    pub of: usize,
    /// Its layer: the shape's, or for a top plate's projection the
    /// no-straddle layer that it is projected onto.
    pub layer: &'a str,
    pub rect: Rect,
    pub space: i64,
    pub joins: bool,
    /// A top plate's projection, not a conductor: no edge of the other
    /// shape may lie under it, whatever the net. Coincident edges are fine.
    pub plate: bool,
}

impl Obstacle<'_> {
    /// Whether `rect` respects this keep-out, at least `space` from it. A
    /// projection needs no gap. A copy of the old spacing.py's `Obstacle.clears`,
    /// which mirrored_test.py holds to it.
    pub fn clears(&self, rect: &Rect, space: i64) -> bool {
        if self.plate {
            return !rect.overlaps(&self.rect) || rect.contains(&self.rect);
        }
        let least = u128::from(space.max(self.space).unsigned_abs());
        // Past 2^128 the square is past every length's square.
        rect.squared_distance(&self.rect)
            .is_none_or(|squared| squared >= least * least)
    }
}

/// The least space between shapes on layers `a` and `b` of different
/// cells; 0 if the rules give none. An error where `a` is `b` and the
/// descriptor has no such layer.
pub fn layer_space(tech: &Tech, a: &str, b: &str) -> Result<i64, Error> {
    if a == b {
        return Ok(if tech.is_cut(a) {
            tech.cut(a)?.space_nm
        } else {
            tech.layer(a)?.min_space_nm
        });
    }
    let found = [tech.rule_space(a, b), tech.rule_space(b, a)];
    Ok(found.into_iter().flatten().fold(0, i64::max))
}

/// The least space between a shape on `a` and one on `b`, as the decks
/// read the two by their GDS layers: [`layer_space`], and a MIM
/// capacitor's space between its top plate and a cut on its plate cut's
/// GDS layer ([`plate_cut_space`]), which no rule between the two by name
/// gives. What the lowering's proof holds between a routed shape and a
/// shape drawn before the routing, and its order completion between their
/// objects; an order and a row keep `layer_space`, a capacitor's bound its
/// space of its own, and a seam its table's.
pub fn shapes_space(tech: &Tech, a: &str, b: &str) -> Result<i64, Error> {
    Ok(layer_space(tech, a, b)?.max(plate_cut_space(tech, a, b)))
}

/// Whether `a` and `b` are one layer to the decks: one name, or two of the
/// descriptor's layers on one GDS layer, as gf180mcuD's via4 and a top
/// plate's cut, `capm_via`; never two names where the descriptor gives
/// either no GDS layer.
pub fn one_gds(tech: &Tech, a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let gds = |name: &str| {
        tech.pdk()
            .layout
            .layers
            .iter()
            .find(|l| l.name == name)
            .and_then(|l| l.gds.as_option())
            .map(|g| (g.layer, g.datatype))
    };
    gds(a).is_some() && gds(a) == gds(b)
}

/// The space that a MIM capacitor's rules ask between a shape on `a` and
/// one on `b`, either way round, as the decks read layers, by their GDS
/// layers ([`one_gds`]): the capacitor's contact space
/// (`CapacitorLayout.contact_space_nm`) between its top plate and a cut on
/// its plate cut's GDS layer, which the decks can't tell from the plate's
/// own cuts, as gf180mcuD's MIMTM.5 holds a Via4 on the bottom plate's
/// Metal4 0.4 um from FuseTop; 0 where no capacitor asks any. The one rule
/// that a seam between cells (`rows::seams::space`) and the lowering's
/// proof, through [`shapes_space`], read.
pub fn plate_cut_space(tech: &Tech, a: &str, b: &str) -> i64 {
    let mut best = 0;
    for c in &tech.pdk().layout.capacitors {
        let (plate, cut) = (c.plate.as_str(), c.plate_cut.as_str());
        let pair = |x: &str, y: &str| one_gds(tech, x, plate) && one_gds(tech, y, cut);
        if pair(a, b) || pair(b, a) {
            best = best.max(c.contact_space_nm);
        }
    }
    best
}

/// A capacitor's top plate as a keep-out on each no-straddle layer. These
/// are constraints, never shapes to draw or connect.
pub fn plate_obstacles<'a>(tech: &'a Tech, shapes: &[Shape<'a>]) -> Vec<Obstacle<'a>> {
    let capacitors = &tech.pdk().layout.capacitors;
    if capacitors.iter().all(|c| c.no_straddle.is_empty()) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for rules in capacitors {
        for (of, shape) in shapes.iter().enumerate() {
            if shape.layer != rules.plate {
                continue;
            }
            for layer in &rules.no_straddle {
                found.push(Obstacle {
                    of,
                    layer,
                    rect: shape.rect,
                    space: 0,
                    joins: false,
                    plate: true,
                });
            }
        }
    }
    found
}

/// Shapes whose edges lie under a top plate, including its own nets.
pub fn plate_problems(tech: &Tech, shapes: &[Shape<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    for obstacle in plate_obstacles(tech, shapes) {
        for shape in shapes {
            if shape.layer == obstacle.layer && !obstacle.clears(&shape.rect, 0) {
                problems.push(format!(
                    "{} {} ({}) has an edge under a MIM top plate at {}; \
                     keep it outside, or enclosing the whole plate",
                    shape.layer, shape.rect, shape.net, obstacle.rect,
                ));
            }
        }
    }
    problems
}

/// Bottom plates' spacing to unrelated metal on their layer: each such
/// shape's index and space, in the order in which the capacitors' rules
/// first find it.
pub fn capacitor_spaces(tech: &Tech, shapes: &[Shape<'_>]) -> Vec<(usize, i64)> {
    let mut spaces: Vec<Option<i64>> = vec![None; shapes.len()];
    let mut order = Vec::new();
    for rules in &tech.pdk().layout.capacitors {
        let plates: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == rules.plate)
            .map(|s| s.rect)
            .collect();
        if plates.is_empty() {
            continue;
        }
        for (i, shape) in shapes.iter().enumerate() {
            if shape.layer == rules.bottom && plates.iter().any(|p| shape.rect.overlaps(p)) {
                let space = spaces[i].unwrap_or_else(|| {
                    order.push(i);
                    0
                });
                spaces[i] = Some(space.max(rules.space_nm));
            }
        }
    }
    order
        .into_iter()
        .map(|i| (i, spaces[i].expect("a found shape has a space")))
        .collect()
}

/// A MIM capacitor's bottom plate as its decks grow it from the drawn one
/// (`CapacitorLayout.plate_reach_nm`, decisions/pdks_and_tools.md, "A MIM
/// capacitor whose decks read its bottom plate grown ..."): one piece of
/// metal of the capacitor's bottom layer that overlaps a top plate, its
/// shapes that touch, transitively, whatever their nets, as the decks merge
/// them, within each top plate that it overlaps grown by the reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeckPlate<'a> {
    /// The bottom plate's layer.
    pub layer: &'a str,
    /// The capacitor's space, which every other shape of `layer` keeps
    /// from `parts`, whatever its net.
    pub space: i64,
    /// How far the decks' plate reaches from a top plate.
    pub reach: i64,
    /// Each top plate that the piece overlaps, grown by the reach.
    pub reaches: Vec<Rect>,
    /// The piece within `reaches`: each of its shapes' index among those
    /// given, with the part of it within one reach and that reach, once for
    /// each reach that it overlaps.
    pub parts: Vec<(usize, Rect, Rect)>,
    /// The piece's shapes, by their indices among those given.
    pub piece: Vec<usize>,
}

/// The bottom plates of `shapes` as the decks grow them ([`DeckPlate`]),
/// of each capacitor whose descriptor gives a reach, in the order of each
/// piece's first shape; none on a PDK whose capacitors give none.
pub fn deck_plates<'a>(tech: &'a Tech, shapes: &[Shape<'a>]) -> Vec<DeckPlate<'a>> {
    let mut found = Vec::new();
    for rules in &tech.pdk().layout.capacitors {
        if rules.plate_reach_nm <= 0 {
            continue;
        }
        let tops: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == rules.plate)
            .map(|s| s.rect)
            .collect();
        if tops.is_empty() {
            continue;
        }
        let bottoms: Vec<usize> = (0..shapes.len())
            .filter(|&i| shapes[i].layer == rules.bottom)
            .collect();
        let rects: Vec<Rect> = bottoms.iter().map(|&i| shapes[i].rect).collect();
        for group in geometry::regions(&rects) {
            let piece: Vec<usize> = group.iter().map(|&k| bottoms[k]).collect();
            let reaches: Vec<Rect> = tops
                .iter()
                .filter(|t| piece.iter().any(|&i| shapes[i].rect.overlaps(t)))
                .filter_map(|t| t.grown(rules.plate_reach_nm, rules.plate_reach_nm).ok())
                .collect();
            if reaches.is_empty() {
                continue;
            }
            let mut parts = Vec::new();
            for &i in &piece {
                for reach in &reaches {
                    let r = &shapes[i].rect;
                    if r.overlaps(reach) {
                        parts.push((
                            i,
                            Rect::new(
                                r.x0.max(reach.x0),
                                r.y0.max(reach.y0),
                                r.x1.min(reach.x1),
                                r.y1.min(reach.y1),
                            ),
                            *reach,
                        ));
                    }
                }
            }
            found.push(DeckPlate {
                layer: &rules.bottom,
                space: rules.space_nm,
                reach: rules.plate_reach_nm,
                reaches,
                parts,
                piece,
            });
        }
    }
    found
}

/// Whether `shape`, a rectangle of a deck plate's layer joined to it,
/// continues `part`, a part of the plate ([`DeckPlate::parts`]), out of
/// the plate's reach, `reach`, as a leg's metal runs on past where the
/// decks' plate ends: `part` reaches a side of `reach`, and `shape` lies
/// within `part`'s extent along that side, from no further in than `part`
/// outwards, so that within the reach it is of `part`'s metal. Its edges
/// then meet the plate's only across that side, which the decks' space
/// doesn't measure: a run as wide as a gf180mcuD leg from the leg's foot,
/// with its pad 1.2 um past where the leg leaves the decks' plate, passes
/// MIMTM.1, and one from a leg that ends within the reach fails it, as
/// `part` then reaches no side of the reach.
pub fn continues(shape: &Rect, part: &Rect, reach: &Rect) -> bool {
    let across_x = shape.x0 >= part.x0 && shape.x1 <= part.x1;
    let across_y = shape.y0 >= part.y0 && shape.y1 <= part.y1;
    (part.y0 == reach.y0 && across_x && shape.y1 <= part.y1)
        || (part.y1 == reach.y1 && across_x && shape.y0 >= part.y0)
        || (part.x0 == reach.x0 && across_y && shape.x1 <= part.x1)
        || (part.x1 == reach.x1 && across_y && shape.x0 >= part.x0)
}

/// `shapes`, with the space other shapes on their layers keep from them,
/// of whatever net, where the layout places shapes: the layer's drawn
/// space (`Tech::drawn_space`, the PDK's least or Ledare's relaxed figure
/// beyond it, at the rows' figures that `least` keeps at the least); more
/// from wide metal, on PDKs with a rule for it; and the capacitor rules'
/// from a MIM capacitor's bottom plate (a shape on its metal under a top
/// plate), which its own net may join. Also its top plates' projections
/// onto the no-straddle layers (`plate_obstacles`), with no margin, which
/// allow enclosing shapes.
pub fn obstacles_of<'a>(
    tech: &'a Tech,
    shapes: &[Shape<'a>],
    least: LeastRows,
) -> Result<Vec<Obstacle<'a>>, Error> {
    let mut bottom = vec![0; shapes.len()];
    for (i, space) in capacitor_spaces(tech, shapes) {
        bottom[i] = space;
    }
    let mut obstacles = Vec::with_capacity(shapes.len());
    for (of, shape) in shapes.iter().enumerate() {
        let layer = shape.layer;
        let mut space = layer_space(tech, layer, layer)?;
        if tech.is_metal(layer) {
            space = tech.drawn_space(layer, None, least)?;
        }
        if !tech.is_cut(layer) {
            // One past 64 bits is past every wide metal's width, as the
            // most of 64 is.
            let side = |found: Option<i64>| found.unwrap_or(i64::MAX);
            let narrow = side(shape.rect.checked_width()).min(side(shape.rect.checked_height()));
            space = space.max(tech.wide_space(layer, narrow)?);
        }
        obstacles.push(Obstacle {
            of,
            layer,
            rect: shape.rect,
            space: space.max(bottom[of]),
            joins: true,
            plate: false,
        });
    }
    obstacles.extend(plate_obstacles(tech, shapes));
    Ok(obstacles)
}

/// How far `right` must move right for its shapes to keep the rules' space
/// from those of `left` (on one layer, see `obstacles_of`). Shapes closer
/// together vertically than a rule's space keep it horizontally.
pub fn clearance(
    tech: &Tech,
    left: &[Shape<'_>],
    right: &[Shape<'_>],
    least: LeastRows,
) -> Result<i64, Error> {
    apart(tech, left, right, least, false, &|_, _| false, &[], &[])
}

/// [`clearance`], but no space between a shape of `left` and one of
/// `right` that `joined` takes for one, by their indices among those given,
/// as two fill markers that the layout merges over the gap between them
/// (the rows' placement's `exclude_fill` groups). `joined` gives the same
/// answer for the same two shapes whenever it is asked: which pairs it is
/// asked of, and in what order, is the search's ([`apart`]).
pub fn clearance_joined(
    tech: &Tech,
    left: &[Shape<'_>],
    right: &[Shape<'_>],
    least: LeastRows,
    joined: &dyn Fn(usize, usize) -> bool,
) -> Result<i64, Error> {
    apart(tech, left, right, least, false, joined, &[], &[])
}

/// How far `above` must move up for its shapes to keep the rules' space
/// from those of `below`, as [`clearance`] keeps them across: shapes closer
/// together across than a rule's space keep it upwards. But a shape of
/// `below` and one of `above` that `joined` takes for one conductor, by
/// their indices among those given, keep none, as two pins that join by
/// touching (the rows' placement's `meet`). Each shape keeps at least the
/// space of `floors`, by its index (`below`'s, then `above`'s; none where a
/// slice is shorter), from other shapes of its layer: a piece of a shape
/// cut up keeps the space that the whole asked, as wide metal's. `joined`
/// gives the same answer for the same two shapes whenever it is asked:
/// which pairs it is asked of, and in what order, is the search's
/// ([`apart`]).
pub fn clearance_above(
    tech: &Tech,
    below: &[Shape<'_>],
    above: &[Shape<'_>],
    least: LeastRows,
    joined: &dyn Fn(usize, usize) -> bool,
    floors: (&[i64], &[i64]),
) -> Result<i64, Error> {
    apart(tech, below, above, least, true, joined, floors.0, floors.1)
}

/// `o`, a shape's obstacle, keeping at least its floor's space of
/// `floors`, by the shape's index, where it isn't a top plate's projection.
fn floored<'a>(o: Obstacle<'a>, floors: &[i64]) -> Obstacle<'a> {
    match floors.get(o.of) {
        Some(&floor) if !o.plate => Obstacle {
            space: o.space.max(floor),
            ..o
        },
        _ => o,
    }
}

/// How far `second` must move from `first`, right or, where `up`, up, for
/// their shapes to keep the rules' space ([`clearance`],
/// [`clearance_above`]), each at least its floor's from its layer's other
/// shapes, but between those that `joined` takes for one conductor: the
/// most that any pair of their obstacles asks ([`asked`]), and no move
/// where none asks. Only an obstacle within the largest space of the other
/// side's nearest can ask for one, and of those only two within it of each
/// other across, which the search reads the candidates for ([`Intervals`],
/// which gives every such one and perhaps others, each pair then read as
/// it was); a top plate's
/// projection, which asks by where a shape lies under it, reads every near
/// shape of its layer, and each of those reads it. `joined` is a relation,
/// the same answer for the same two shapes whenever it is asked, as every
/// caller's is: it is asked of the pairs that the search reads alone, in
/// no order that the answer depends on.
#[allow(clippy::too_many_arguments)]
fn apart(
    tech: &Tech,
    first: &[Shape<'_>],
    second: &[Shape<'_>],
    least: LeastRows,
    up: bool,
    joined: &dyn Fn(usize, usize) -> bool,
    first_floors: &[i64],
    second_floors: &[i64],
) -> Result<i64, Error> {
    // A rectangle's ends along the way that `second` moves, and across it.
    let along = |r: &Rect| -> (i128, i128) {
        if up {
            (i128::from(r.y0), i128::from(r.y1))
        } else {
            (i128::from(r.x0), i128::from(r.x1))
        }
    };
    let across = |r: &Rect| -> (i128, i128) {
        if up {
            (i128::from(r.x0), i128::from(r.x1))
        } else {
            (i128::from(r.y0), i128::from(r.y1))
        }
    };
    let (left, right) = (first, second);
    // The right's obstacles by layer, the layers in the order of their
    // first obstacle, as Python's dict kept them.
    let mut by_layer: Vec<(&str, Vec<Obstacle<'_>>)> = Vec::new();
    for o in obstacles_of(tech, right, least)? {
        let o = floored(o, second_floors);
        match by_layer.iter_mut().find(|(layer, _)| *layer == o.layer) {
            Some((_, obstacles)) => obstacles.push(o),
            None => by_layer.push((o.layer, vec![o])),
        }
    }
    // The left's obstacles, each with its layer's place among the left's
    // layers, in the order of their first obstacle; and each left layer's
    // space to each of the right's, as `layer_space` gives it, found once,
    // in that order.
    let mut spaces: Vec<(&str, Vec<i64>)> = Vec::new();
    let mut lefts: Vec<(Obstacle<'_>, usize)> = Vec::new();
    for o in obstacles_of(tech, left, least)? {
        let o = floored(o, first_floors);
        let at = match spaces.iter().position(|(layer, _)| *layer == o.layer) {
            Some(at) => at,
            None => {
                let found = by_layer
                    .iter()
                    .map(|(layer, _)| layer_space(tech, o.layer, layer))
                    .collect::<Result<Vec<_>, _>>()?;
                spaces.push((o.layer, found));
                spaces.len() - 1
            }
        };
        lefts.push((o, at));
    }
    // The most that a pair may ask between them: no pair's space is more.
    let most = i128::from(
        spaces
            .iter()
            .flat_map(|(_, found)| found.iter().copied())
            .chain(lefts.iter().map(|(o, _)| o.space))
            .chain(
                by_layer
                    .iter()
                    .flat_map(|(_, os)| os.iter().map(|o| o.space)),
            )
            .max()
            .unwrap_or(0)
            .max(0),
    );
    // Where the left ends, and where the right starts, along the way: an
    // obstacle of the left that ends the most or more before the right
    // starts asks for no move, as a pair asks for at most its left's end
    // and the most less its right's start; nor one of the right that
    // starts the most or more past the left's end.
    let (Some(edge), Some(start)) = (
        lefts.iter().map(|(o, _)| along(&o.rect).1).max(),
        by_layer
            .iter()
            .flat_map(|(_, os)| os.iter().map(|o| along(&o.rect).0))
            .min(),
    ) else {
        return Ok(0);
    };
    // Each right layer's near obstacles: the conductors, searched across,
    // with the most of their spaces, and the projections.
    let near: Vec<Near<'_, '_>> = by_layer
        .iter()
        .map(|(_, obstacles)| {
            let near = |plate: bool| -> Vec<&Obstacle<'_>> {
                obstacles
                    .iter()
                    .filter(|o| o.plate == plate && along(&o.rect).0 < edge + most)
                    .collect()
            };
            let conductors = near(false);
            Near {
                index: Intervals::of(conductors.iter().map(|o| {
                    if up {
                        (o.rect.x0, o.rect.x1)
                    } else {
                        (o.rect.y0, o.rect.y1)
                    }
                })),
                space: conductors.iter().map(|o| o.space).max(),
                conductors,
                plates: near(true),
            }
        })
        .collect();
    let mut need: i128 = 0;
    for (o, at) in &lefts {
        if along(&o.rect).1 + most <= start {
            continue;
        }
        for (((layer, _), near), &between) in by_layer.iter().zip(&near).zip(&spaces[*at].1) {
            let same = *layer == o.layer;
            if between == 0 && !same {
                continue;
            }
            let mut read = |other: &Obstacle<'_>| {
                if let Some(asked) = asked(o, other, same, between, joined, &along, &across) {
                    need = need.max(asked);
                }
            };
            if o.plate {
                // A projection asks by where a shape of its layer lies
                // under it, not by a space: it reads every near one.
                if same {
                    for other in &near.conductors {
                        read(other);
                    }
                }
                continue;
            }
            // And each near projection on `o`'s layer reads `o`.
            if same {
                for other in &near.plates {
                    read(other);
                }
            }
            // The conductors within the most that a pair of `o` and one of
            // them asks, across.
            let Some(space) = near.space else {
                continue;
            };
            let reach = i128::from(if same {
                between.max(o.space).max(space)
            } else {
                between
            });
            let (a0, a1) = across(&o.rect);
            near.index
                .within(a0 - reach, a1 + reach, |k| read(near.conductors[k]));
        }
    }
    i64::try_from(need).map_err(|_| Error::Overflow)
}

/// A right layer's obstacles near the left's end ([`apart`]): its
/// conductors, with their index across the way that the right moves and
/// the most of their spaces, None where there are none; and its top
/// plates' projections.
struct Near<'o, 'a> {
    index: Intervals,
    space: Option<i64>,
    conductors: Vec<&'o Obstacle<'a>>,
    plates: Vec<&'o Obstacle<'a>>,
}

/// The move that `o`, an obstacle of the first side, and `other`, one of
/// the second's, ask of the second for ([`apart`]), None where they ask
/// for none: `same` whether their layers are one, `between` the space
/// between their layers. Two that `joined` takes for one conductor ask for
/// none. A projection and a shape of its layer that lies under it other
/// than to enclose it ask that the shape start where the projection ends,
/// or the projection where the shape ends; two projections, and a
/// projection and a shape of another layer, for none. Two conductors
/// nearer across than their space, the most of their own on one layer,
/// ask that the second start that space past the first's end.
fn asked(
    o: &Obstacle<'_>,
    other: &Obstacle<'_>,
    same: bool,
    between: i64,
    joined: &dyn Fn(usize, usize) -> bool,
    along: &dyn Fn(&Rect) -> (i128, i128),
    across: &dyn Fn(&Rect) -> (i128, i128),
) -> Option<i128> {
    if joined(o.of, other.of) {
        return None;
    }
    let a = o.rect;
    if o.plate || other.plate {
        if !same || (o.plate && other.plate) {
            return None;
        }
        let (projection, metal) = if o.plate { (o, other) } else { (other, o) };
        return (!projection.clears(&metal.rect, 0)).then(|| along(&a).1 - along(&other.rect).0);
    }
    let space = if same {
        between.max(o.space).max(other.space)
    } else {
        between
    };
    if space == 0 {
        return None;
    }
    let b = other.rect;
    let space = i128::from(space);
    let (a0, a1) = across(&a);
    let (b0, b1) = across(&b);
    (b0 < a1 + space && a0 < b1 + space).then(|| along(&a).1 + space - along(&b).0)
}

/// A shape of a piece of one net's metal that holds wide metal, whose
/// metal that the decks hold to the wide metal's space stands nearer
/// another shape of its layer than that (`wide_stubs`): the shape, a shape
/// of the piece that its wide region is of, and the other shape, by their
/// indices among the shapes given, with the square of the distance between
/// the held metal and the other, in nm², the space that they lack, and how
/// the decks hold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideStub {
    pub stub: usize,
    pub wide: usize,
    pub other: usize,
    pub squared: u128,
    pub space: i64,
    pub reading: WideStubs,
}

/// A shape's piece of wide metal (`wide_pieces`): the piece, by the index
/// of one of its shapes among those given; a shape of it that its wide
/// region is of; whether the shape is wide both ways itself; the space
/// that the decks hold wide metal to from the layer's other metal; and how
/// they hold a stub (`Tech::wide_stubs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidePiece {
    pub piece: usize,
    pub wide: usize,
    pub own: bool,
    pub space: i64,
    pub reading: WideStubs,
}

/// A stretch of a boundary, along x where `along_x`, at `at` across it,
/// from `lo` to `hi` along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    along_x: bool,
    at: i64,
    lo: i64,
    hi: i64,
}

impl Edge {
    /// The edge as a rectangle of no area, which `Rect::squared_distance`
    /// measures from.
    fn rect(&self) -> Rect {
        if self.along_x {
            Rect::new(self.lo, self.at, self.hi, self.at)
        } else {
            Rect::new(self.at, self.lo, self.at, self.hi)
        }
    }
}

/// The rectangle with its axes swapped.
fn swapped(r: &Rect) -> Rect {
    Rect::new(r.y0, r.x0, r.y1, r.x1)
}

/// `spans`, intervals, merged where they overlap or touch, in order.
fn merged(mut spans: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    spans.sort_unstable();
    let mut found: Vec<(i64, i64)> = Vec::new();
    for (lo, hi) in spans {
        match found.last_mut() {
            Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
            _ => found.push((lo, hi)),
        }
    }
    found
}

/// A band of a union along y (`bands`): its bottom and top, and the
/// union's intervals along x across it, merged, in order.
type Band = (i64, i64, Vec<(i64, i64)>);

/// The union of `rects` as bands along y: each band's bottom and top, the
/// coordinates of the rectangles' edges in turn, with the union's intervals
/// along x across it, merged, in order; a band that nothing covers holds
/// none.
fn bands(rects: &[Rect]) -> Vec<Band> {
    let mut ys: Vec<i64> = rects
        .iter()
        .filter(|r| r.x0 < r.x1 && r.y0 < r.y1)
        .flat_map(|r| [r.y0, r.y1])
        .collect();
    ys.sort_unstable();
    ys.dedup();
    ys.windows(2)
        .map(|w| {
            let spans = rects
                .iter()
                .filter(|r| r.x0 < r.x1 && r.y0 <= w[0] && w[1] <= r.y1)
                .map(|r| (r.x0, r.x1))
                .collect();
            (w[0], w[1], merged(spans))
        })
        .collect()
}

/// The union of `rects` with each of its intervals along x moved by
/// `change` at both ends, outward where positive: grown along x, or shrunk,
/// an interval that shrinks to nothing gone; as rectangles, band by band.
fn along_x(rects: &[Rect], change: i64) -> Vec<Rect> {
    let mut found = Vec::new();
    for (y0, y1, spans) in bands(rects) {
        let moved: Vec<(i64, i64)> = spans
            .into_iter()
            .map(|(lo, hi)| (lo.saturating_sub(change), hi.saturating_add(change)))
            .filter(|(lo, hi)| lo < hi)
            .collect();
        found.extend(
            merged(moved)
                .into_iter()
                .map(|(x0, x1)| Rect::new(x0, y0, x1, y1)),
        );
    }
    found
}

/// `along_x`, along y.
fn along_y(rects: &[Rect], change: i64) -> Vec<Rect> {
    let turned: Vec<Rect> = rects.iter().map(swapped).collect();
    along_x(&turned, change).iter().map(swapped).collect()
}

/// The wide region of `rects`' union, one net's merged metal on a layer:
/// the metal that a square `least` across, axis-aligned, reaches inside
/// it, as the decks open the merged layer (sky130A's own.drc:45 to 53,
/// sized in by 1.5 um less a grid unit and out again, so that metal
/// exactly 3.000 um wide is wide; gf180mcuD's sections/metal.drc:10, its
/// core, which a polygon of more than 10 um holds), shrunk by
/// `(least - 1) / 2` along x and y and grown back as much, the square's
/// opening; as rectangles. However the metal is drawn in pieces, the same.
fn opening(rects: &[Rect], least: i64) -> Vec<Rect> {
    opened(rects, (least - 1) / 2)
}

/// `rects`' union shrunk by `by` along x and y and grown back as much, the
/// opening of a square `2 * by` across that only a wider square survives.
fn opened(rects: &[Rect], by: i64) -> Vec<Rect> {
    let core = along_y(&along_x(rects, -by), -by);
    if core.is_empty() {
        return Vec::new();
    }
    along_x(&along_y(&core, by), by)
}

/// The edges of `rects`' union along x, each a stretch between two bands
/// where one of them covers it and the other doesn't.
fn edges_along_x(rects: &[Rect]) -> Vec<Edge> {
    let bands = bands(rects);
    let mut found = Vec::new();
    let none: Vec<(i64, i64)> = Vec::new();
    for k in 0..=bands.len() {
        let below = if k > 0 { &bands[k - 1].2 } else { &none };
        let above = if k < bands.len() { &bands[k].2 } else { &none };
        let at = if k < bands.len() {
            bands[k].0
        } else if let Some(last) = bands.last() {
            last.1
        } else {
            continue;
        };
        for (lo, hi) in differing(below, above) {
            found.push(Edge {
                along_x: true,
                at,
                lo,
                hi,
            });
        }
    }
    found
}

/// The edges of `rects`' union, along x and along y.
fn edges(rects: &[Rect]) -> Vec<Edge> {
    let mut found = edges_along_x(rects);
    let turned: Vec<Rect> = rects.iter().map(swapped).collect();
    found.extend(edges_along_x(&turned).into_iter().map(|e| Edge {
        along_x: false,
        ..e
    }));
    found
}

/// The stretches that one of `a` and `b`, each merged intervals in order,
/// covers and the other doesn't.
fn differing(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut found = less(a, b);
    found.extend(less(b, a));
    merged(found)
}

/// The stretches of `a` that `b` doesn't cover, each merged intervals in
/// order.
fn less(a: &[(i64, i64)], b: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut found = Vec::new();
    for &(lo, hi) in a {
        let mut from = lo;
        for &(blo, bhi) in b {
            if bhi <= from || blo >= hi {
                continue;
            }
            if blo > from {
                found.push((from, blo));
            }
            from = from.max(bhi);
        }
        if from < hi {
            found.push((from, hi));
        }
    }
    found
}

/// Of `edges`, the stretches that no edge of `of` lies along: the merged
/// metal's edges but its wide region's own.
fn edges_less(edges: &[Edge], of: &[Edge]) -> Vec<Edge> {
    let mut found = Vec::new();
    for e in edges {
        let on: Vec<(i64, i64)> = merged(
            of.iter()
                .filter(|o| o.along_x == e.along_x && o.at == e.at)
                .map(|o| (o.lo, o.hi))
                .collect(),
        );
        for (lo, hi) in less(&[(e.lo, e.hi)], &on) {
            found.push(Edge { lo, hi, ..*e });
        }
    }
    found
}

/// Of `edge`, the stretches within `rects`, each an edge.
fn clipped(edge: &Edge, rects: &[Rect]) -> Vec<Edge> {
    let mut spans = Vec::new();
    for r in rects {
        let (across, along) = if edge.along_x {
            ((r.y0, r.y1), (r.x0, r.x1))
        } else {
            ((r.x0, r.x1), (r.y0, r.y1))
        };
        if across.0 <= edge.at && edge.at <= across.1 {
            let (lo, hi) = (edge.lo.max(along.0), edge.hi.min(along.1));
            if lo < hi {
                spans.push((lo, hi));
            }
        }
    }
    merged(spans)
        .into_iter()
        .map(|(lo, hi)| Edge { lo, hi, ..*edge })
        .collect()
}

/// A piece of wide metal as the decks read it (`wide_reading`): its
/// shapes, by their indices; a shape of it that its wide region is of; its
/// wide region (`opening`); within a halo, its wide region grown by the
/// space (`halo`); the stretches of its merged metal's edges that the decks
/// hold to the wide metal's space, its wide region's own left out, which
/// the wide region's own rules space; and within a halo, the PDK's halo
/// (`pdk_halo`), inside which sky130A's deck measures no other metal's
/// edges.
struct Read {
    members: Vec<usize>,
    wide: usize,
    region: Vec<Rect>,
    halo: Vec<Rect>,
    held: Vec<Edge>,
    pdk_halo: Vec<Rect>,
}

/// The four edges of `r`.
fn edges_of(r: &Rect) -> [Edge; 4] {
    [
        Edge {
            along_x: true,
            at: r.y0,
            lo: r.x0,
            hi: r.x1,
        },
        Edge {
            along_x: true,
            at: r.y1,
            lo: r.x0,
            hi: r.x1,
        },
        Edge {
            along_x: false,
            at: r.x0,
            lo: r.y0,
            hi: r.y1,
        },
        Edge {
            along_x: false,
            at: r.x1,
            lo: r.y0,
            hi: r.y1,
        },
    ]
}

/// Of `edge`, the stretches outside `rects`, on none of their edges either,
/// each an edge.
fn outside(edge: &Edge, rects: &[Rect]) -> Vec<Edge> {
    let inside: Vec<(i64, i64)> = clipped(edge, rects).iter().map(|e| (e.lo, e.hi)).collect();
    less(&[(edge.lo, edge.hi)], &inside)
        .into_iter()
        .map(|(lo, hi)| Edge { lo, hi, ..*edge })
        .collect()
}

/// Of `shapes`, on each layer whose sign-off decks hold a stub of wide
/// metal to the wide metal's space (`Tech::wide_stubs`), each piece of wide
/// metal, with that layer's space and reading: a piece is one net's shapes
/// on the layer that touch (`Rect::touches`), as they join, and it is wide
/// metal where its merged metal has a wide region, the metal that a square
/// `wide_width_nm` across reaches inside it (`opening`), however it is
/// drawn in pieces. Held within a halo (sky130A's m1.3a, m2.3a, m3.3c and
/// m4.5a, third_party/drc/sky130A/sections/huge_metal.drc), its merged metal's edges,
/// but the wide region's, within the space of the wide region, as the deck
/// clips the attached features' edges, not a shape's rectangle; held whole
/// (gf180mcuD's MT.2b, third_party/drc/gf180mcuD/sections/metal.drc), every such edge.
fn wide_reading(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<(Read, i64, WideStubs)>, Error> {
    let mut found = Vec::new();
    let mut layers: Vec<&str> = Vec::new();
    for s in shapes {
        if !layers.contains(&s.layer) {
            layers.push(s.layer);
        }
    }
    for layer in layers {
        let reading = tech.wide_stubs(layer)?;
        if reading == WideStubs::Region {
            continue;
        }
        let rules = tech.layer(layer)?;
        let (least, space) = (rules.wide_width_nm, rules.wide_space_nm);
        let on: Vec<usize> = (0..shapes.len())
            .filter(|&i| shapes[i].layer == layer && !shapes[i].net.is_empty())
            .collect();
        let piece = same_net_pieces(shapes, &on);
        let mut by_piece: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, &i) in on.iter().enumerate() {
            by_piece.entry(on[piece[k]]).or_default().push(i);
        }
        let w = i128::from;
        for members in by_piece.into_values() {
            let rects: Vec<Rect> = members.iter().map(|&i| shapes[i].rect).collect();
            // A piece whose box spans less than a wide square holds none.
            let Some(boxed) = Rect::bounding(rects.iter().copied()) else {
                continue;
            };
            if w(boxed.x1) - w(boxed.x0) < w(least) || w(boxed.y1) - w(boxed.y0) < w(least) {
                continue;
            }
            let region = opening(&rects, least);
            let Some(&wide) = members
                .iter()
                .find(|&&i| region.iter().any(|r| shared(r, &shapes[i].rect).is_some()))
            else {
                continue;
            };
            let mut held = edges_less(&edges(&rects), &edges(&region));
            let grown = |region: &[Rect]| -> Vec<Rect> {
                region
                    .iter()
                    .filter_map(|r| r.grown(space, space).ok())
                    .collect()
            };
            let mut halo = Vec::new();
            let mut pdk_halo = Vec::new();
            if reading == WideStubs::Halo {
                halo = grown(&region);
                held = held.iter().flat_map(|e| clipped(e, &halo)).collect();
                // The deck measures the held edges from other metal's edges
                // outside the PDK's own halo, its strict opening's, by 1.5
                // um on sky130A, which metal exactly 3.000 um wide doesn't
                // survive (huge_metal.drc:23 to 27).
                pdk_halo = grown(&opened(&rects, least / 2));
            }
            found.push((
                Read {
                    members,
                    wide,
                    region,
                    halo,
                    held,
                    pdk_halo,
                },
                space,
                reading,
            ));
        }
    }
    Ok(found)
}

/// The rectangle that `a` and `b` share, of some area, None where they
/// share none.
fn shared(a: &Rect, b: &Rect) -> Option<Rect> {
    let (x0, y0, x1, y1) = (
        a.x0.max(b.x0),
        a.y0.max(b.y0),
        a.x1.min(b.x1),
        a.y1.min(b.y1),
    );
    (x0 < x1 && y0 < y1).then(|| Rect::new(x0, y0, x1, y1))
}

/// Of `shapes`, each one's piece of wide metal, None where it is of none,
/// on each layer whose sign-off decks hold a stub of wide metal to the
/// wide metal's space (`Tech::wide_stubs`: within a halo, as sky130A's
/// m1.3a, m2.3a, m3.3c and m4.5a, third_party/drc/sky130A/sections/huge_metal.drc; or
/// whole, as gf180mcuD's MT.2b, third_party/drc/gf180mcuD/sections/metal.drc): a piece
/// is one net's shapes on the layer that touch, and it is wide metal where
/// its merged metal has a wide region, as the decks open the merged layer,
/// however it is drawn in pieces (`wide_reading`). The one reading of it
/// that `finish` (`wide_stubs`) and the routing's lowering share.
pub fn wide_pieces(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<Option<WidePiece>>, Error> {
    let mut found: Vec<Option<WidePiece>> = vec![None; shapes.len()];
    for (read, space, reading) in wide_reading(tech, shapes)? {
        let least = tech.layer(shapes[read.wide].layer)?.wide_width_nm;
        for &i in &read.members {
            let r = &shapes[i].rect;
            let w = i128::from;
            found[i] = Some(WidePiece {
                piece: read.members[0],
                wide: read.wide,
                own: w(r.x1) - w(r.x0) >= w(least) && w(r.y1) - w(r.y0) >= w(least),
                space,
                reading,
            });
        }
    }
    Ok(found)
}

/// A single violating `(edge, other)` pair on a wide piece (`WidePieceReport`),
/// naming every member of the piece whose rectangle owns a violating stretch of
/// that edge (independent of member order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WideStubFinding {
    pub stubs: Vec<usize>,
    pub other: usize,
    pub squared: u128,
}

/// One wide piece and all of its wide-stub violations (`wide_piece_reports`),
/// sharing `members` and `region` once across all findings of the piece so
/// callers can attribute many violations without repeating per-piece work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WidePieceReport {
    pub wide: usize,
    pub members: Vec<usize>,
    pub region: Vec<Rect>,
    pub findings: Vec<WideStubFinding>,
}

/// The targets on `other` that a piece of wide metal's held edges are
/// measured against under `reading` and `pdk_halo`: within a halo, `other`'s
/// edges outside `pdk_halo`; else `other`'s rectangle.
fn other_targets(other: &Rect, reading: WideStubs, pdk_halo: &[Rect]) -> Vec<Rect> {
    if reading == WideStubs::Halo {
        edges_of(other)
            .iter()
            .flat_map(|e| outside(e, pdk_halo))
            .map(|e| e.rect())
            .collect()
    } else {
        vec![*other]
    }
}

/// Precomputed x-interval index of shapes on each layer, so wide-stub scans
/// inspect only shapes whose x-span stands within `space` of a piece's held
/// edges.
struct LayerShapeIndex {
    indices: Vec<usize>,
    xs: Intervals,
}

fn layer_shape_indices<'a>(shapes: &[Shape<'a>]) -> BTreeMap<&'a str, LayerShapeIndex> {
    let mut by_layer: BTreeMap<&'a str, Vec<usize>> = BTreeMap::new();
    for (i, s) in shapes.iter().enumerate() {
        by_layer.entry(s.layer).or_default().push(i);
    }
    by_layer
        .into_iter()
        .map(|(layer, indices)| {
            let xs = Intervals::of(
                indices
                    .iter()
                    .map(|&i| (shapes[i].rect.x0, shapes[i].rect.x1)),
            );
            (layer, LayerShapeIndex { indices, xs })
        })
        .collect()
}

/// A pre-existing piece of wide metal indexed for fast, PDK-agnostic queries
/// against proposed additions (`wide_zones`). All wide-metal rule semantics
/// (`Tech::wide_stubs`, halos, and `pdk_halo`) stay inside this crate.
pub struct WideZone {
    layer: String,
    net: String,
    least: i64,
    space: i64,
    reading: WideStubs,
    members: Vec<Rect>,
    member_set: HashSet<Rect>,
    member_bounds: Rect,
    member_xs: Intervals,
    halo: Vec<Rect>,
    pdk_halo: Vec<Rect>,
    held: Vec<Edge>,
    held_bounds: Option<Rect>,
    held_xs: Intervals,
}

impl WideZone {
    /// The piece's metal layer.
    pub fn layer(&self) -> &str {
        &self.layer
    }

    /// The piece's net.
    pub fn net(&self) -> &str {
        &self.net
    }

    /// The wide-metal space that this piece's held metal keeps.
    pub fn space(&self) -> i64 {
        self.space
    }

    /// The bounding box of all pre-existing shapes in this piece.
    pub fn member_bounds(&self) -> Rect {
        self.member_bounds
    }

    /// The bounding box of this piece's pre-existing held stub edges, None
    /// when the piece has no stubs outside its wide region.
    pub fn held_bounds(&self) -> Option<Rect> {
        self.held_bounds
    }

    /// Whether `rect` is one of this piece's pre-existing shapes.
    pub fn has_member(&self, rect: &Rect) -> bool {
        self.member_set.contains(rect)
    }

    /// Whether `rect` touches any pre-existing shape of this piece.
    pub fn touches(&self, rect: &Rect) -> bool {
        if !self.member_bounds.touches(rect) {
            return false;
        }
        let mut hit = false;
        self.member_xs
            .within(i128::from(rect.x0) - 1, i128::from(rect.x1) + 1, |k| {
                if !hit && self.members[k].touches(rect) {
                    hit = true;
                }
            });
        hit
    }

    /// The pre-existing shapes of this piece that touch any rectangle in
    /// `rects`, in member order.
    fn touching_members(&self, rects: &[Rect]) -> Vec<Rect> {
        let mut indices: Vec<usize> = Vec::new();
        for r in rects {
            if !self.member_bounds.touches(r) {
                continue;
            }
            self.member_xs
                .within(i128::from(r.x0) - 1, i128::from(r.x1) + 1, |k| {
                    if self.members[k].touches(r) {
                        indices.push(k);
                    }
                });
        }
        indices.sort_unstable();
        indices.dedup();
        indices.into_iter().map(|k| self.members[k]).collect()
    }

    /// Whether `edge` stands nearer any target in `theirs` than `self.space`
    /// (strictly positive distance, as `wide_stubs` measures it).
    fn edge_blocks(&self, edge: &Edge, theirs: &[Rect]) -> bool {
        let least_squared = u128::from(self.space.unsigned_abs()).pow(2);
        let along = edge.rect();
        theirs
            .iter()
            .filter_map(|t| along.squared_distance(t))
            .min()
            .is_some_and(|sq| sq > 0 && sq < least_squared)
    }

    /// Whether `other` (a shape not belonging to this piece) stands nearer
    /// any pre-existing held edge of this piece than its wide-metal space.
    pub fn blocks_other(&self, other: &Rect) -> bool {
        let Some(hb) = self.held_bounds else {
            return false;
        };
        let least_squared = u128::from(self.space.unsigned_abs()).pow(2);
        if hb
            .squared_distance(other)
            .is_none_or(|sq| sq >= least_squared)
        {
            return false;
        }
        let theirs = other_targets(other, self.reading, &self.pdk_halo);
        if theirs.is_empty() {
            return false;
        }
        let space = i128::from(self.space.unsigned_abs());
        let mut blocked = false;
        self.held_xs.within(
            i128::from(other.x0) - space,
            i128::from(other.x1) + space,
            |k| {
                if !blocked && self.edge_blocks(&self.held[k], &theirs) {
                    blocked = true;
                }
            },
        );
        blocked
    }

    /// Whether attaching `attached` (shapes of `self.net()` joining this
    /// piece) creates a new held edge nearer any shape in `others` than
    /// `self.space`, given `extra_same_net` (any shapes already attached to
    /// this piece beyond `self.members`, e.g., earlier-round additions).
    pub fn blocks_attached(
        &self,
        attached: &[Rect],
        extra_same_net: &[Rect],
        others: &[Rect],
    ) -> bool {
        if attached.is_empty() || others.is_empty() {
            return false;
        }
        let mut before_rects = self.touching_members(attached);
        for &r in extra_same_net {
            if attached.iter().any(|a| a.touches(&r)) && !before_rects.contains(&r) {
                before_rects.push(r);
            }
        }
        let mut after_rects = before_rects.clone();
        after_rects.extend_from_slice(attached);
        let raw_new_edges = edges_less(&edges(&after_rects), &edges(&before_rects));
        if raw_new_edges.is_empty() {
            return false;
        }
        let new_edges: Vec<Edge> = if self.reading == WideStubs::Halo {
            raw_new_edges
                .iter()
                .flat_map(|e| clipped(e, &self.halo))
                .collect()
        } else {
            raw_new_edges.clone()
        };
        if new_edges.is_empty() {
            return false;
        }
        let mut hit = false;
        for other in others {
            let theirs = other_targets(other, self.reading, &self.pdk_halo);
            if theirs.is_empty() {
                continue;
            }
            if new_edges.iter().any(|e| self.edge_blocks(e, &theirs)) {
                hit = true;
                break;
            }
        }
        if !hit || self.reading != WideStubs::Halo {
            return hit;
        }
        // On a `HALO` layer, `attached` may enlarge the piece's strict opening
        // (`pdk_halo`) or wide region (`opening`), masking out `others` edges
        // that the pre-pass `pdk_halo` did not cover (e.g. an exact
        // `wide_width_nm` plate widened past strict opening). Re-verify using
        // the candidate piece's own openings before rejecting.
        let mut candidate: Vec<Rect> = self.members.clone();
        candidate.extend_from_slice(extra_same_net);
        candidate.extend_from_slice(attached);
        let grown = |region: &[Rect]| -> Vec<Rect> {
            region
                .iter()
                .filter_map(|r| r.grown(self.space, self.space).ok())
                .collect()
        };
        let candidate_region = opening(&candidate, self.least);
        let candidate_halo = grown(&candidate_region);
        let candidate_pdk_halo = grown(&opened(&candidate, self.least / 2));
        let candidate_edges: Vec<Edge> = edges_less(&raw_new_edges, &edges(&candidate_region))
            .iter()
            .flat_map(|e| clipped(e, &candidate_halo))
            .collect();
        if candidate_edges.is_empty() {
            return false;
        }
        for other in others {
            let theirs = other_targets(other, WideStubs::Halo, &candidate_pdk_halo);
            if theirs.is_empty() {
                continue;
            }
            if candidate_edges.iter().any(|e| self.edge_blocks(e, &theirs)) {
                return true;
            }
        }
        false
    }
}

/// The wide-metal zones of `shapes` on every layer whose sign-off decks hold
/// a stub of wide metal to the wide metal's space (`Tech::wide_stubs`), for
/// fast per-candidate checks against proposed additions.
pub fn wide_zones(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<WideZone>, Error> {
    let mut zones = Vec::new();
    for (read, space, reading) in wide_reading(tech, shapes)? {
        let first = shapes[read.wide];
        let least = tech.layer(first.layer)?.wide_width_nm;
        let members: Vec<Rect> = read.members.iter().map(|&i| shapes[i].rect).collect();
        let member_bounds =
            Rect::bounding(members.iter().copied()).expect("a wide piece has members");
        let member_set: HashSet<Rect> = members.iter().copied().collect();
        let member_xs = Intervals::of(members.iter().map(|r| (r.x0, r.x1)));
        let held_bounds = Rect::bounding(read.held.iter().map(Edge::rect));
        let held_xs = Intervals::of(read.held.iter().map(|e| {
            let r = e.rect();
            (r.x0, r.x1)
        }));
        zones.push(WideZone {
            layer: first.layer.to_string(),
            net: first.net.to_string(),
            least,
            space,
            reading,
            members,
            member_set,
            member_bounds,
            member_xs,
            halo: read.halo,
            pdk_halo: read.pdk_halo,
            held: read.held,
            held_bounds,
            held_xs,
        });
    }
    Ok(zones)
}

/// The wide region (`opening`) of `rects` on `layer`, empty where `layer`
/// doesn't hold stubs of wide metal (`Tech::wide_stubs` is `Region`) or
/// `rects` holds no wide square.
pub fn wide_region(tech: &Tech, layer: &str, rects: &[Rect]) -> Result<Vec<Rect>, Error> {
    if tech.wide_stubs(layer)? == WideStubs::Region {
        return Ok(Vec::new());
    }
    let least = tech.layer(layer)?.wide_width_nm;
    let Some(boxed) = Rect::bounding(rects.iter().copied()) else {
        return Ok(Vec::new());
    };
    let w = i128::from;
    if w(boxed.x1) - w(boxed.x0) < w(least) || w(boxed.y1) - w(boxed.y0) < w(least) {
        return Ok(Vec::new());
    }
    Ok(opening(rects, least))
}

/// Of `shapes`, each piece of wide metal's held metal (`wide_reading`)
/// that stands nearer a shape of its layer that isn't of the piece than
/// the wide metal's space, by the euclidean distance of the decks'
/// separation from the metal's edges, and isn't touching it (two nets that
/// touch are a short, which `finish` names apart): the stub that a pair of
/// rectangles, each at its own width, misses, where the wide region's own
/// space is DRC's, as the deck leaves it to the wide region's own rules;
/// named by the piece's shape whose edge it is, the nearest where several
/// are. Metal within a halo nearer the wide region itself than the space,
/// which sky130A's deck leaves to the wide region's own rule, breaks that
/// rule too. In the shapes' order, the stub's, then the other's, each pair
/// once, at its least distance.
pub fn wide_stubs(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<WideStub>, Error> {
    let by_layer = layer_shape_indices(shapes);
    let mut found: BTreeMap<(usize, usize), WideStub> = BTreeMap::new();
    for (read, space, reading) in wide_reading(tech, shapes)? {
        if read.held.is_empty() {
            continue;
        }
        let least_squared = u128::from(space.unsigned_abs()).pow(2);
        let space_i128 = i128::from(space.unsigned_abs());
        let layer = shapes[read.wide].layer;
        let held_bounds = Rect::bounding(read.held.iter().map(Edge::rect))
            .expect("non-empty held edges have bounds");
        let member_xs = Intervals::of(
            read.members
                .iter()
                .map(|&i| (shapes[i].rect.x0, shapes[i].rect.x1)),
        );
        let held_xs = Intervals::of(read.held.iter().map(|e| {
            let r = e.rect();
            (r.x0, r.x1)
        }));
        let Some(layer_idx) = by_layer.get(layer) else {
            continue;
        };
        let mut other_candidates: Vec<usize> = Vec::new();
        layer_idx.xs.within(
            i128::from(held_bounds.x0) - space_i128,
            i128::from(held_bounds.x1) + space_i128,
            |k| other_candidates.push(layer_idx.indices[k]),
        );
        other_candidates.sort_unstable();
        for j in other_candidates {
            if read.members.binary_search(&j).is_ok() {
                continue;
            }
            let other = &shapes[j];
            if held_bounds
                .squared_distance(&other.rect)
                .is_none_or(|sq| sq >= least_squared)
            {
                continue;
            }
            let theirs = other_targets(&other.rect, reading, &read.pdk_halo);
            if theirs.is_empty() {
                continue;
            }
            let mut edge_candidates: Vec<usize> = Vec::new();
            held_xs.within(
                i128::from(other.rect.x0) - space_i128,
                i128::from(other.rect.x1) + space_i128,
                |k| edge_candidates.push(k),
            );
            edge_candidates.sort_unstable();
            for ek in edge_candidates {
                let edge = &read.held[ek];
                let along = edge.rect();
                let Some(squared) = theirs
                    .iter()
                    .filter_map(|t| along.squared_distance(t))
                    .min()
                else {
                    continue;
                };
                if squared == 0 || squared >= least_squared {
                    continue;
                }
                let mut owners: Vec<usize> = Vec::new();
                member_xs.within(i128::from(along.x0) - 1, i128::from(along.x1) + 1, |k| {
                    let i = read.members[k];
                    if shapes[i].rect.squared_distance(&along) == Some(0) {
                        owners.push(i);
                    }
                });
                owners.sort_unstable();
                let Some(&stub) = owners
                    .iter()
                    .min_by_key(|&&i| shapes[i].rect.squared_distance(&other.rect))
                else {
                    continue;
                };
                let kept = found.entry((stub, j)).or_insert(WideStub {
                    stub,
                    wide: read.wide,
                    other: j,
                    squared,
                    space,
                    reading,
                });
                if squared < kept.squared {
                    kept.squared = squared;
                }
            }
        }
    }
    Ok(found.into_values().collect())
}

/// [`wide_stubs`], grouped by wide piece (`WidePieceReport`) and listing
/// every member of the piece whose rectangle owns a violating stretch of each
/// violating edge (independent of member order), so callers can attribute
/// violations accurately and without duplicating per-piece geometry.
pub fn wide_piece_reports(
    tech: &Tech,
    shapes: &[Shape<'_>],
) -> Result<Vec<WidePieceReport>, Error> {
    let by_layer = layer_shape_indices(shapes);
    let mut reports = Vec::new();
    for (read, space, reading) in wide_reading(tech, shapes)? {
        if read.held.is_empty() {
            continue;
        }
        let least_squared = u128::from(space.unsigned_abs()).pow(2);
        let space_i128 = i128::from(space.unsigned_abs());
        let layer = shapes[read.wide].layer;
        let held_bounds = Rect::bounding(read.held.iter().map(Edge::rect))
            .expect("non-empty held edges have bounds");
        let member_xs = Intervals::of(
            read.members
                .iter()
                .map(|&i| (shapes[i].rect.x0, shapes[i].rect.x1)),
        );
        let held_xs = Intervals::of(read.held.iter().map(|e| {
            let r = e.rect();
            (r.x0, r.x1)
        }));
        let Some(layer_idx) = by_layer.get(layer) else {
            continue;
        };
        let mut other_candidates: Vec<usize> = Vec::new();
        layer_idx.xs.within(
            i128::from(held_bounds.x0) - space_i128,
            i128::from(held_bounds.x1) + space_i128,
            |k| other_candidates.push(layer_idx.indices[k]),
        );
        other_candidates.sort_unstable();
        let mut findings = Vec::new();
        for j in other_candidates {
            if read.members.binary_search(&j).is_ok() {
                continue;
            }
            let other = &shapes[j];
            if held_bounds
                .squared_distance(&other.rect)
                .is_none_or(|sq| sq >= least_squared)
            {
                continue;
            }
            let theirs = other_targets(&other.rect, reading, &read.pdk_halo);
            if theirs.is_empty() {
                continue;
            }
            let mut edge_candidates: Vec<usize> = Vec::new();
            held_xs.within(
                i128::from(other.rect.x0) - space_i128,
                i128::from(other.rect.x1) + space_i128,
                |k| edge_candidates.push(k),
            );
            edge_candidates.sort_unstable();
            for ek in edge_candidates {
                let edge = &read.held[ek];
                let along = edge.rect();
                let Some(squared) = theirs
                    .iter()
                    .filter_map(|t| along.squared_distance(t))
                    .min()
                else {
                    continue;
                };
                if squared == 0 || squared >= least_squared {
                    continue;
                }
                let mut stubs: Vec<usize> = Vec::new();
                member_xs.within(i128::from(along.x0) - 1, i128::from(along.x1) + 1, |k| {
                    let i = read.members[k];
                    let owned = clipped(edge, &[shapes[i].rect]);
                    if owned.iter().any(|sub| {
                        let sr = sub.rect();
                        theirs
                            .iter()
                            .filter_map(|t| sr.squared_distance(t))
                            .min()
                            .is_some_and(|sq| sq > 0 && sq < least_squared)
                    }) {
                        stubs.push(i);
                    }
                });
                if stubs.is_empty() {
                    member_xs.within(i128::from(along.x0) - 1, i128::from(along.x1) + 1, |k| {
                        let i = read.members[k];
                        if shapes[i].rect.squared_distance(&along) == Some(0) {
                            stubs.push(i);
                        }
                    });
                }
                if stubs.is_empty() {
                    continue;
                }
                stubs.sort_unstable();
                stubs.dedup();
                findings.push(WideStubFinding {
                    stubs,
                    other: j,
                    squared,
                });
            }
        }
        if !findings.is_empty() {
            reports.push(WidePieceReport {
                wide: read.wide,
                members: read.members,
                region: read.region,
                findings,
            });
        }
    }
    Ok(reports)
}

/// Of `members`, indices of `shapes` on one layer, each one's piece, by its
/// root's place among `members`: those of one net that touch join, as do
/// those that join one of a piece.
fn same_net_pieces(shapes: &[Shape<'_>], members: &[usize]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..members.len()).collect();
    let rect = |k: usize| &shapes[members[k]].rect;
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_by_key(|&k| rect(k).x0);
    for (n, &a) in order.iter().enumerate() {
        for &b in &order[n + 1..] {
            if rect(b).x0 > rect(a).x1 {
                break;
            }
            if shapes[members[a]].net == shapes[members[b]].net && rect(a).touches(rect(b)) {
                let (x, y) = (root(&mut parent, a), root(&mut parent, b));
                parent[x] = y;
            }
        }
    }
    (0..members.len()).map(|k| root(&mut parent, k)).collect()
}

/// What `wide_stubs` finds of `shapes`, each in words that name the stub,
/// the wide shape of its piece and the shape that it stands near.
pub fn wide_stub_problems(tech: &Tech, shapes: &[Shape<'_>]) -> Result<Vec<String>, Error> {
    Ok(wide_stubs(tech, shapes)?
        .into_iter()
        .map(|f| {
            let (stub, wide, other) = (&shapes[f.stub], &shapes[f.wide], &shapes[f.other]);
            let held = match f.reading {
                WideStubs::Halo => format!(
                    "whose metal within {} um of its wide region the decks hold to its space",
                    f.space as f64 / 1000.0
                ),
                _ => "which the decks hold wide whole, a short stub of it too".to_string(),
            };
            format!(
                "{} {} ({}) is of a wide piece of {}'s merged metal, with {} {} among it, \
                 {held} (`Layer.wide_stubs`), and stands {:.3} um from {} {} ({}), under the \
                 wide metal's space, {} um, which DRC finds",
                stub.layer,
                stub.rect,
                stub.net,
                stub.net,
                wide.layer,
                wide.rect,
                (f.squared as f64).sqrt() / 1000.0,
                other.layer,
                other.rect,
                other.net,
                f.space as f64 / 1000.0,
            )
        })
        .collect())
}

#[cfg(test)]
#[path = "spacing_tests.rs"]
mod tests;
