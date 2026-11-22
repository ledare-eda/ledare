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
use std::collections::BTreeMap;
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
/// it, as the decks open the merged layer (sky130A's own.drc:36 to 44,
/// sized in by 1.5 um less a grid unit and out again, so that metal
/// exactly 3.000 um wide is wide; gf180mcuD's sections/metal.drc:3, its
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
/// shapes, by their indices; a shape of it that its wide region is of; the
/// stretches of its merged metal's edges that the decks hold to the wide
/// metal's space, its wide region's own left out, which the wide region's
/// own rules space; and within a halo, the PDK's halo (`pdk_halo`), inside
/// which sky130A's deck measures no other metal's edges.
struct Read {
    members: Vec<usize>,
    wide: usize,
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
/// m4.5a, drc/sky130A/sections/huge_metal.drc), its merged metal's edges,
/// but the wide region's, within the space of the wide region, as the deck
/// clips the attached features' edges, not a shape's rectangle; held whole
/// (gf180mcuD's MT.2b, drc/gf180mcuD/sections/metal.drc), every such edge.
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
            let mut pdk_halo = Vec::new();
            if reading == WideStubs::Halo {
                held = held
                    .iter()
                    .flat_map(|e| clipped(e, &grown(&region)))
                    .collect();
                // The deck measures the held edges from other metal's edges
                // outside the PDK's own halo, its strict opening's, by 1.5
                // um on sky130A, which metal exactly 3.000 um wide doesn't
                // survive (huge_metal.drc:16 to 20).
                pdk_halo = grown(&opened(&rects, least / 2));
            }
            found.push((
                Read {
                    members,
                    wide,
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
/// m1.3a, m2.3a, m3.3c and m4.5a, drc/sky130A/sections/huge_metal.drc; or
/// whole, as gf180mcuD's MT.2b, drc/gf180mcuD/sections/metal.drc): a piece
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
    let mut found: BTreeMap<(usize, usize), WideStub> = BTreeMap::new();
    for (read, space, reading) in wide_reading(tech, shapes)? {
        let least_squared = u128::from(space.unsigned_abs()).pow(2);
        let layer = shapes[read.wide].layer;
        for (j, other) in shapes.iter().enumerate() {
            if other.layer != layer || read.members.contains(&j) {
                continue;
            }
            // The other metal as the deck measures it: within a halo, its
            // edges outside the PDK's halo, which the wide region's own rule
            // spaces; else its rectangle.
            let theirs: Vec<Rect> = if reading == WideStubs::Halo {
                edges_of(&other.rect)
                    .iter()
                    .flat_map(|e| outside(e, &read.pdk_halo))
                    .map(|e| e.rect())
                    .collect()
            } else {
                vec![other.rect]
            };
            for edge in &read.held {
                let Some(squared) = theirs
                    .iter()
                    .filter_map(|t| edge.rect().squared_distance(t))
                    .min()
                else {
                    continue;
                };
                if squared == 0 || squared >= least_squared {
                    continue;
                }
                // The piece's shape whose rectangle the edge lies along.
                let along = edge.rect();
                let Some(&stub) = read
                    .members
                    .iter()
                    .filter(|&&i| shapes[i].rect.squared_distance(&along) == Some(0))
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
