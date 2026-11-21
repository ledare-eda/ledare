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

use geometry::Rect;
use tech::{Error, LeastRows, Tech};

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
/// top plate (`plate`) allows only disjoint or enclosing shapes.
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
    /// projection needs no gap. A copy of spacing.py's `Obstacle.clears`,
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
/// (the rows' placement's `exclude_fill` groups).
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
/// cut up keeps the space that the whole asked, as wide metal's.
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
/// shapes, but between those that `joined` takes for one conductor.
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
    // Each left layer's space to each of the right's, as `layer_space`
    // gives it, found once.
    let mut spaces: Vec<(&str, Vec<i64>)> = Vec::new();
    let mut need: i128 = 0;
    for o in obstacles_of(tech, left, least)? {
        let o = floored(o, first_floors);
        let a = o.rect;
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
        for ((layer, obstacles), &between) in by_layer.iter().zip(&spaces[at].1) {
            let same = *layer == o.layer;
            if between == 0 && !same {
                continue;
            }
            for other in obstacles {
                if joined(o.of, other.of) {
                    continue;
                }
                if o.plate || other.plate {
                    if !same || (o.plate && other.plate) {
                        continue;
                    }
                    let (projection, metal) = if o.plate { (&o, other) } else { (other, &o) };
                    if !projection.clears(&metal.rect, 0) {
                        need = need.max(along(&a).1 - along(&other.rect).0);
                    }
                    continue;
                }
                let space = if same {
                    between.max(o.space).max(other.space)
                } else {
                    between
                };
                if space == 0 {
                    continue;
                }
                let b = other.rect;
                let space = i128::from(space);
                let (a0, a1) = across(&a);
                let (b0, b1) = across(&b);
                if b0 < a1 + space && a0 < b1 + space {
                    need = need.max(along(&a).1 + space - along(&b).0);
                }
            }
        }
    }
    i64::try_from(need).map_err(|_| Error::Overflow)
}

#[cfg(test)]
#[path = "spacing_tests.rs"]
mod tests;
