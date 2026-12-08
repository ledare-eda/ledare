// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A mirrored block's fill: where the PDK asks for it (`Fill.mirrored`), a
//! block whose schematic declares mirror images gets fill mirrored across its
//! axis, x = 0: the fill of the side left of the axis, mirrored left to right
//! over the symmetric band `[-half, +half]` that its drawn box spans on both
//! sides of x = 0 (`half = min(-x0, x1)`), and the generator's own beyond the
//! band; one that also asks for fill mirrored across its drawn box's middle
//! row (`Plan::across_middle`, from `Cell.top_to_bottom`) gets fill mirrored
//! across both x = 0 and `y = (y0 + y1) / 2` inside `[-half, +half]` (so
//! invariant there under `mirror_x`, `mirror_y`, and a half turn about
//! `(0, (y0 + y1) / 2)`), and across `y = (y0 + y1) / 2` alone beyond the band
//! (not across x = 0 or by a half turn). That suits a drawing that is its own
//! image top to bottom or by a half turn — nothing checks the drawing against
//! the flag. The generator fills that part with the images of the rest standing
//! beside it, so that its squares, mirrored, keep its spaces from what stands
//! there (so the flag can drop squares where the drawing isn't its own image,
//! but can never put fill on metal), and the images never hide a boundary that
//! a rule measures from either side: where an image's union with the shapes, or
//! with another image, takes such a boundary inside it, around which the
//! generator keeps nothing, the fill blocks the part of that boundary's ring
//! that it misses (decisions/layout_library.md, "A block carries its own fill,
//! ...").
//!
//! A layout of several frames lists its strips instead (`Plan::strips`, from
//! `Cell.strips`), one for each frame across the box's full height: each strip
//! is mirrored about its own frame's axes where it has them, inside the bands
//! that it spans about them, and the generator's own fill stands where no
//! strip mirrors (`strips_filled`). There the images are chosen by exact
//! tests of the integers, as no Python fill chose them, and every square
//! keeps inside its strip, half the generator's space from a seam.
//!
//! The rings are regions of rectangles, as the generator reads only their
//! region: a boundary's shapes grown by its outside space less them shrunk by
//! its inside one, each with square corners, as a mitred offset of a
//! rectilinear region gives it, each region kept as the rows of a sweep
//! (`Region::covering`). A shape of a boundary that isn't rectilinear is
//! refused, as no block draws one. So is a boundary's shape, in a group of
//! their parts joined at their edges or corners that reaches across the axis or
//! the middle row, that isn't a rectangle reaching past it, right of the axis
//! or above the row (`unsure`): the Python fill that this replaced mirrored
//! each polygon of gdstk's union of the shapes by its box, gdstk may cut a
//! group into polygons otherwise than at its parts, which the fill doesn't
//! read, and only so does a polygon of a group across the axis or the row keep
//! to one side of it. And a boundary's measures that take a ring past 64 bits
//! are refused.
//!
//! What is mirrored is chosen by the Python fill's tests, in its floating
//! point: a box's largest x past 0, and its largest y times 2000 past twice the
//! middle row's height (`right_of_axis`, `above_row`), each of the floats that
//! gdstk gave it, of a shape as gdstk flattened it (`imaged`) and of a part as
//! a polygon of gdstk's union (`INVSCALING`). They differ from exact tests only
//! where a box ends on the axis or the row, where a float a few units of the
//! last place off decides. There gdstk's builds differ too, its arm64 wheel
//! fusing what its Linux wheel computes apart, and a shape whose images they
//! would choose otherwise is refused. A part's float is a product alone, the
//! same on every build.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use gds::{ElementKind, Library, Reference};
use pdk_rust_proto::ledare::{Fill, FillBoundary, FillLayer};

use crate::region_rects::{parts, union};
use crate::{
    BoxNm, FillError, Key, Placed, Polygon, Run, RunError, Strip, canonical, corners, failed,
    gds_layer, gdstk_real, holds_a_path, open_points, placements,
};

#[cfg(test)]
#[path = "mirrored_tests.rs"]
mod tests;

/// How far a mirrored fill's squares keep from the axis and the middle row
/// on `layer`: half the generator's space between squares, rounded up;
/// refused of a space whose negation 64 bits don't hold.
fn gap(layer: &FillLayer) -> Result<i64, FillError> {
    let negated = layer.space_nm.checked_neg().ok_or_else(|| {
        failed(format!(
            "the fill layer {}'s space of {} nm is past 64 bits",
            layer.layer, layer.space_nm
        ))
    })?;
    Ok(-negated.div_euclid(2))
}

/// `points` mirrored across x = 0 (`x`) and across the row at half
/// `middle` nm (`y`).
fn flipped(points: &[(i64, i64)], middle: i64, x: bool, y: bool) -> Vec<(i64, i64)> {
    (points.iter())
        .map(|&(px, py)| (if x { -px } else { px }, if y { middle - py } else { py }))
        .collect()
}

/// `key`'s polygon mirrored so, its key.
fn image(key: &Key, middle: i64, x: bool, y: bool) -> Key {
    let (layer, datatype, points) = key;
    (*layer, *datatype, canonical(&flipped(points, middle, x, y)))
}

/// What a coordinate of a polygon of gdstk's union is, in µm, a unit of
/// Clipper's integers that it is: gdstk's boolean scales by 1 / precision,
/// its default precision 0.001, and back by 1 / that
/// (clipper_tools.cpp's `path_to_polygon`).
const INVSCALING: f64 = 1.0 / (1.0 / 0.001);

/// The Python fill's test that a polygon reaches right of the axis, its box's
/// largest x in µm, `x1`, against 0.
fn right_of_axis(x1: f64) -> bool {
    x1 > 0.0
}

/// The Python fill's test that a polygon reaches above the middle row, at half
/// `middle` nm: its box's largest y in µm, `y1`, times 2000, in floating point,
/// against `middle`, which Python compares exactly. A top on the row, `y1` a
/// float near it, may so be above it or not.
fn above_row(y1: f64, middle: i64) -> bool {
    y1 * 2000.0 > middle as f64
}

/// A build of gdstk 0.9.62 whose floating point the Python fill's tests of a
/// shape's box read: the x86-64 Linux wheel's, which computes each sum and
/// product of a placement apart, as the program does; or the arm64 macOS
/// wheel's, which fuses a product into a sum where its machine code does
/// (`Moved`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Build {
    Apart,
    Fused,
}

/// Where an array's placement puts its origin past the first's, as gdstk
/// reads the array's ends and offsets it (library.cpp's `read_gds`,
/// repetition.cpp's `get_offsets`): its column `i` and row `j`, its
/// columns and rows, its ends, in database units, and `factor` µm a unit.
#[derive(Debug, Clone, Copy)]
struct Step {
    i: f64,
    j: f64,
    columns: f64,
    rows: f64,
    ends: [(f64, f64); 2],
    rectangular: bool,
}

impl Step {
    /// The offset in `build`'s floating point from the first placement's
    /// origin, `origin`. A pitch is the factor times an end, less the
    /// origin, over the count, the arm64 wheel's fused (an `fmadd` of the
    /// origin negated); a rectangular array's offset is a product, a
    /// regular one's a sum of two, the arm64 wheel's second fused.
    fn offset(self, build: Build, factor: f64, origin: (f64, f64)) -> (f64, f64) {
        let pitch = |end: f64, at: f64, count: f64| match build {
            Build::Apart => (factor * end - at) / count,
            Build::Fused => factor.mul_add(end, -at) / count,
        };
        let [(cx, cy), (rx, ry)] = self.ends;
        let v1 = (
            pitch(cx, origin.0, self.columns),
            pitch(cy, origin.1, self.columns),
        );
        let v2 = (
            pitch(rx, origin.0, self.rows),
            pitch(ry, origin.1, self.rows),
        );
        if self.rectangular {
            return (self.i * v1.0, self.j * v2.1);
        }
        match build {
            Build::Apart => (self.i * v1.0 + self.j * v2.0, self.i * v1.1 + self.j * v2.1),
            Build::Fused => (
                self.j.mul_add(v2.0, self.i * v1.0),
                self.j.mul_add(v2.1, self.i * v1.1),
            ),
        }
    }
}

/// A placement as gdstk's flattening applies it, in floating point
/// (polygon.cpp's `Polygon::transform`): a point magnified, reflected,
/// turned by the cosine and the sine of its angle in radians, and moved to
/// its origin, an array's offset by its step; each build's origin.
#[derive(Debug, Clone, Copy)]
struct Moved {
    magnification: f64,
    reflected: bool,
    rotation: f64,
    origins: [(f64, f64); 2],
}

impl Moved {
    /// The point `(x, y)` moved in `build`'s floating point, the angle's
    /// cosine and sine `(cos, sin)`. The Linux wheel computes each product
    /// and sum apart, left to right; the arm64 wheel fuses the turn's second
    /// product into its first, then adds the origin (`fmadd` in its
    /// `Polygon::transform`), the y it reflects negated in the product.
    fn apply(self, (x, y): (f64, f64), build: Build, (cos, sin): (f64, f64)) -> (f64, f64) {
        let (qx, qy) = (x * self.magnification, y * self.magnification);
        let (ox, oy) = self.origins[build as usize];
        match (build, self.reflected) {
            (Build::Apart, reflected) => {
                let qy = if reflected { -qy } else { qy };
                (qx * cos - qy * sin + ox, qx * sin + qy * cos + oy)
            }
            (Build::Fused, false) => (
                ox + qx.mul_add(cos, -(qy * sin)),
                oy + qx.mul_add(sin, qy * cos),
            ),
            (Build::Fused, true) => (
                ox + qx.mul_add(cos, qy * sin),
                oy + qx.mul_add(sin, -(qy * cos)),
            ),
        }
    }

    /// The cosine and the sine of the angle that the Linux wheel takes, of
    /// glibc, which the program's are.
    fn turn(&self) -> (f64, f64) {
        (self.rotation.cos(), self.rotation.sin())
    }

    /// Every float that `build` may make of a point among `(x, y)`, its
    /// operations as `apply`'s, its angle's cosine and sine any within an
    /// ulp of glibc's, and exactly 1 and 0 of an unturned placement, which
    /// every libm gives. A turn's cosine or sine is used once in each
    /// coordinate, and a coordinate once in each product, so each span is
    /// exactly the floats that the build makes, but where a point's two
    /// coordinates, or two placements' angles, would choose alike.
    fn spans(self, (x, y): (Span, Span), build: Build) -> (Span, Span) {
        let near = |value: f64| Span {
            lo: value.next_down(),
            hi: value.next_up(),
        };
        let (cos, sin) = if self.rotation == 0.0 {
            (Span::of(1.0), Span::of(0.0))
        } else {
            let (cos, sin) = self.turn();
            (near(cos), near(sin))
        };
        let magnification = Span::of(self.magnification);
        let (qx, qy) = (x.times(magnification), y.times(magnification));
        let (ox, oy) = self.origins[build as usize];
        let (ox, oy) = (Span::of(ox), Span::of(oy));
        match (build, self.reflected) {
            (Build::Apart, reflected) => {
                let qy = if reflected { qy.negated() } else { qy };
                (
                    qx.times(cos).plus(qy.times(sin).negated()).plus(ox),
                    qx.times(sin).plus(qy.times(cos)).plus(oy),
                )
            }
            (Build::Fused, false) => (
                ox.plus(Span::fused(qx, cos, qy.times(sin).negated())),
                oy.plus(Span::fused(qx, sin, qy.times(cos))),
            ),
            (Build::Fused, true) => (
                ox.plus(Span::fused(qx, cos, qy.times(sin))),
                oy.plus(Span::fused(qx, sin, qy.times(cos).negated())),
            ),
        }
    }
}

/// The floats from `lo` to `hi` that some build may make of a number; one
/// where they are equal. Each operation gives the least and the most that
/// it rounds to over its operands' spans, which, as rounding to nearest
/// never puts a larger number below a smaller one, are its least and most
/// exact results' roundings: of a product or a fused product and sum, at
/// its operands' ends.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Span {
    lo: f64,
    hi: f64,
}

impl Span {
    fn of(value: f64) -> Span {
        Span {
            lo: value,
            hi: value,
        }
    }

    fn plus(self, other: Span) -> Span {
        Span {
            lo: self.lo + other.lo,
            hi: self.hi + other.hi,
        }
    }

    fn negated(self) -> Span {
        Span {
            lo: -self.hi,
            hi: -self.lo,
        }
    }

    fn times(self, other: Span) -> Span {
        let ends = [
            self.lo * other.lo,
            self.lo * other.hi,
            self.hi * other.lo,
            self.hi * other.hi,
        ];
        Span {
            lo: ends.iter().copied().fold(f64::INFINITY, f64::min),
            hi: ends.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }

    /// `a` times `b` plus `c`, rounded once, as an `fmadd` gives it.
    fn fused(a: Span, b: Span, c: Span) -> Span {
        let ends = |sum: f64| {
            [
                a.lo.mul_add(b.lo, sum),
                a.lo.mul_add(b.hi, sum),
                a.hi.mul_add(b.lo, sum),
                a.hi.mul_add(b.hi, sum),
            ]
        };
        Span {
            lo: ends(c.lo).into_iter().fold(f64::INFINITY, f64::min),
            hi: ends(c.hi).into_iter().fold(f64::NEG_INFINITY, f64::max),
        }
    }

    fn max(self, other: Span) -> Span {
        Span {
            lo: self.lo.max(other.lo),
            hi: self.hi.max(other.hi),
        }
    }
}

/// The placements of `reference` as gdstk reads and flattens them, of `factor`
/// µm a database unit, in the order of `placements`, each column of each row:
/// its angle in radians, `M_PI / 180` times its degrees, and an array's offsets
/// from its pitches. A multiple of 90 degrees, as `Turn` holds every angle,
/// reads back the same in the GDS that fill.rs normalised, so the angle is the
/// one that the Python fill flattened by.
fn moved(reference: &Reference, factor: f64) -> Vec<Moved> {
    let transform = reference.transform.as_ref();
    let magnification = transform
        .and_then(|t| t.magnification)
        .map_or(1.0, gdstk_real);
    let rotation = transform.and_then(|t| t.angle).map_or(0.0, |angle| {
        std::f64::consts::PI / 180.0 * gdstk_real(angle)
    });
    let reflected = transform.is_some_and(gds::Transform::reflected);
    let origin = (
        factor * f64::from(reference.origin.x),
        factor * f64::from(reference.origin.y),
    );
    let at = |step: Option<Step>| {
        let origins = [Build::Apart, Build::Fused].map(|build| {
            let (dx, dy) = step.map_or((0.0, 0.0), |s| s.offset(build, factor, origin));
            (origin.0 + dx, origin.1 + dy)
        });
        Moved {
            magnification,
            reflected,
            rotation,
            origins,
        }
    };
    let Some(array) = reference.array else {
        return vec![at(None)];
    };
    let end = |point: gds::Point| (f64::from(point.x), f64::from(point.y));
    // gdstk's rectangular repetition, of an unturned array whose ends lie
    // on its axes as the file's integers state them; its regular one else.
    let rectangular =
        rotation == 0.0 && !reflected && array.columns_end.y == 0 && array.rows_end.x == 0;
    let mut found = Vec::new();
    for r in 0..array.rows.max(0) {
        for c in 0..array.columns.max(0) {
            found.push(at(Some(Step {
                i: f64::from(c),
                j: f64::from(r),
                columns: f64::from(array.columns),
                rows: f64::from(array.rows),
                ends: [end(array.columns_end), end(array.rows_end)],
                rectangular,
            })));
        }
    }
    found
}

/// A polygon under a structure, where it lands, as `flat` gives it, with
/// its own points, in its structure's database units, and the placements
/// that land it, the outermost first.
struct Flat {
    shape: Polygon,
    points: Vec<(i64, i64)>,
    chain: Vec<Moved>,
}

impl Flat {
    /// The largest x and y in µm that gdstk's flattening in `build` gives
    /// the polygon's points (`Cell.flatten`, then `Polygon.bounding_box`),
    /// of `factor` µm a database unit, the cosine and the sine of each
    /// placement's angle `turn` gives: each point the factor times its
    /// integers, then moved by each placement, the innermost first.
    fn top(&self, factor: f64, build: Build, turn: &dyn Fn(&Moved) -> (f64, f64)) -> (f64, f64) {
        (self.points.iter())
            .map(|&(x, y)| {
                let start = (factor * x as f64, factor * y as f64);
                (self.chain.iter().rev()).fold(start, |p, m| m.apply(p, build, turn(m)))
            })
            .fold(
                (f64::NEG_INFINITY, f64::NEG_INFINITY),
                |(mx, my), (x, y)| (mx.max(x), my.max(y)),
            )
    }

    /// Every float that `build` may make of the polygon's largest x and y,
    /// each placement's cosine and sine any within an ulp of glibc's
    /// (`Moved::spans`): the same work as `top`'s, a few products more at
    /// each placement, however deep.
    fn spans(&self, factor: f64, build: Build) -> (Span, Span) {
        let none = Span::of(f64::NEG_INFINITY);
        (self.points.iter())
            .map(|&(x, y)| {
                let start = (Span::of(factor * x as f64), Span::of(factor * y as f64));
                (self.chain.iter().rev()).fold(start, |p, m| m.spans(p, build))
            })
            .fold((none, none), |(mx, my), (x, y)| (mx.max(x), my.max(y)))
    }
}

/// Every polygon under the structure `name`, where it lands, as `flat`
/// gives them, with what gdstk's flattening read of it (`Flat`). Refused
/// past 128 placements deep, and of an array's placement more than 2^31
/// units from its first, where the argument of `imaged` no longer bounds
/// the builds' floats.
fn flat_shapes(library: &Library, name: &str, factor: f64) -> Result<Vec<Flat>, FillError> {
    let indices = library.indices();
    let Some(&root) = indices.get(name) else {
        return Err(failed(format!("the GDS has no cell {name}")));
    };
    let mut found = Vec::new();
    let mut stack: Vec<(usize, Vec<(Placed, Moved)>)> = vec![(root, Vec::new())];
    while let Some((at, chain)) = stack.pop() {
        let structure = &library.structures[at];
        // A way down longer than the structures are many passes one twice.
        if chain.len() > library.structures.len() {
            return Err(failed(format!(
                "{name} has a cell that places itself: {}",
                structure.name
            )));
        }
        if chain.len() > 128 {
            return Err(failed(format!(
                "{name} places {} more than 128 deep, past which the fill doesn't bound the \
                 floating point of gdstk's builds",
                structure.name
            )));
        }
        for element in &structure.elements {
            let (layer, datatype, points) = match &element.kind {
                ElementKind::Boundary(b) => (b.layer, b.datatype, &b.points),
                ElementKind::Box(b) => (b.layer, b.box_type, &b.points),
                ElementKind::Path(_) => return Err(holds_a_path(&structure.name)),
                ElementKind::Reference(reference) => {
                    // Its transform read first, whatever it places, and an
                    // array's offsets bounded at its corners, which bound
                    // each of every placement's, before its placements are
                    // made.
                    let first = (i64::from(reference.origin.x), i64::from(reference.origin.y));
                    let far = |(_, (x, y)): &Placed| {
                        (x - first.0).abs() > 1 << 31 || (y - first.1).abs() > 1 << 31
                    };
                    if corners(reference, &structure.name)?.iter().any(far) {
                        return Err(failed(format!(
                            "{} places an array of {} whose placements stand more than 2^31 \
                             units from its first, past which the fill doesn't bound the \
                             floating point of gdstk's builds",
                            structure.name, reference.structure
                        )));
                    }
                    let Some(&child) = indices.get(reference.structure.as_str()) else {
                        continue;
                    };
                    let placed = placements(reference, &structure.name)?;
                    for both in placed.into_iter().zip(moved(reference, factor)) {
                        let mut deeper = chain.clone();
                        deeper.push(both);
                        stack.push((child, deeper));
                    }
                    continue;
                }
                _ => continue,
            };
            let points = open_points(points);
            let landed = (points.iter())
                .map(|&point| {
                    chain.iter().rev().fold(point, |p, ((turn, (dx, dy)), _)| {
                        let (x, y) = turn.apply(p);
                        (x + dx, y + dy)
                    })
                })
                .collect();
            found.push(Flat {
                shape: (layer, datatype, landed),
                points,
                chain: chain.iter().map(|(_, m)| *m).collect(),
            });
        }
    }
    Ok(found)
}

/// Where the Python fill imaged `flat`, a shape of a mirrored block, across the
/// axis and, where `across_middle`, across the row at half `middle` nm: whether
/// its box reached right of the axis and above the row, in the floats that the
/// Linux wheel's flattening gave it (`right_of_axis`, `above_row`); or which
/// line a build's floating point decides otherwise.
///
/// Why only a box that ends exactly on the line is in doubt. Every float
/// that a build computes of a point is its exact µm off by its roundings
/// alone, each at most an ulp of the largest number in its sums: a point's
/// own integers, within 2^31 nm, and through at most 128 placements
/// (`flat_shapes`), each placement's origin, within 2^31 nm, and its offset
/// in an array, within 2^31 nm too, as `flat_shapes` refuses the rest; so
/// under 2^39 nm, whose ulp is 2^-13 nm. Each placement takes at most 16
/// roundings of a coordinate, a sine's and a cosine's ulp among them, which
/// no later step magnifies (a turn's factors are at most 1, a magnification
/// is 1, an offset a pitch times less than its count). That is under 16 *
/// 128 * 2^-13 nm, a quarter of a nm, less than half a nm, which a box's
/// integer end that isn't on the line, or isn't on the middle row of an odd
/// `middle`, stands off it at least. So there every build decides as the
/// exact integers do.
///
/// Where the box ends exactly on the line, each build's floating point
/// decides, and they differ: the arm64 wheel fuses a pitch, a regular
/// array's offset and each turn (`Step`, `Moved`), and it takes the sine
/// and the cosine of Apple's libm, whose own values its source doesn't
/// state, where glibc's of 0, 90, 180 and 270 degrees are the nearest
/// floats; so a top 13 nm up, on the middle row of a 26 nm `middle`, may
/// be 25.99999999999625 / 2000 on one and 26.000000000003354 / 2000 on the
/// other. There the decision stands only where every float that either
/// build may make of the box's end (`Flat::spans`), with each turn's cosine
/// and sine any within an ulp of glibc's, gives the same; the tests rise
/// with their float, so the span's ends decide for it. The spans take a
/// point's coordinates and two placements' angles as choosing apart, which
/// can only add floats that no build makes, and so refuse more than is
/// needed, never less. Of `Err`, the line, "the axis" or "the middle row".
fn imaged(
    flat: &Flat,
    factor: f64,
    middle: i64,
    across_middle: bool,
) -> Result<(bool, bool), &'static str> {
    let linux = flat.top(factor, Build::Apart, &Moved::turn);
    let found = (
        right_of_axis(linux.0),
        across_middle && above_row(linux.1, middle),
    );
    let (x1, y1) = top_right(&flat.shape.2);
    let on_axis = x1 == 0;
    let on_row = across_middle && y1.checked_mul(2) == Some(middle);
    if !on_axis && !on_row {
        return Ok(found);
    }
    for build in [Build::Apart, Build::Fused] {
        let (x, y) = flat.spans(factor, build);
        if on_axis && (right_of_axis(x.lo) != found.0 || right_of_axis(x.hi) != found.0) {
            return Err("the axis");
        }
        let above = |y: f64| above_row(y, middle);
        if on_row && (above(y.lo) != found.1 || above(y.hi) != found.1) {
            return Err("the middle row");
        }
    }
    Ok(found)
}

/// The largest x and y of `points`.
fn top_right(points: &[(i64, i64)]) -> (i64, i64) {
    (points.iter()).fold((i64::MIN, i64::MIN), |(mx, my), &(x, y)| {
        (mx.max(x), my.max(y))
    })
}

/// The metal that a placer draws over a mirrored block, `over`, where its
/// fill gives way to it (pruned.rs), given as the block's own shapes are,
/// beside the part that the generator fills, as it isn't the cell's: of each
/// metal's union, each part, what its rectangles join into along their edges
/// (`region_rects::parts`), imaged as a whole by each of `flips`, `flip`
/// giving the image of a rectangle, where its box reaches right of the axis
/// (`right` of its largest x) for a flip left to right and above the row
/// (`above` of its largest y) for a flip top to bottom, so that how the union
/// is cut into rectangles changes nothing; the union and its images given to
/// the generator as their union's rectangles (`region_rects::union`), apart
/// from the images of the block's own shapes, so that they never widen the
/// frame that the block's own run fills (`Run::generated`).
fn view_of(
    over: &[Polygon],
    flips: &[(bool, bool)],
    right: &dyn Fn(i64) -> bool,
    above: &dyn Fn(i64) -> bool,
    flip: &dyn Fn(Rect, bool, bool) -> Rect,
) -> Vec<Polygon> {
    let mut by_layer: BTreeMap<(u16, u16), Vec<Rect>> = BTreeMap::new();
    for (layer, datatype, points) in over {
        (by_layer.entry((*layer, *datatype)).or_default()).push(Rect::around(points));
    }
    let mut view: Vec<Polygon> = Vec::new();
    for ((layer, datatype), rects) in by_layer {
        let region = union(&rects);
        let mut all = region.clone();
        for part in parts(&region) {
            let (px1, py1) =
                (part.iter()).fold((i64::MIN, i64::MIN), |(x, y), r| (x.max(r.x1), y.max(r.y1)));
            let (past_axis, past_row) = (right(px1), above(py1));
            for &(x, y) in flips {
                if (x && !past_axis) || (y && !past_row) {
                    continue;
                }
                all.extend(part.iter().map(|r| flip(*r, x, y)));
            }
        }
        view.extend((union(&all).into_iter()).map(|r| (layer, datatype, r.points())));
    }
    view
}

/// The fill of a mirrored block's cell (`Run::filled` of a mirrored plan):
/// strip by strip where the plan has strips (`strips_filled`), else about
/// x = 0 and, where the plan says, the drawn box's middle row.
pub(crate) fn filled(
    run: &Run<'_>,
    library: &Library,
    workdir: &Path,
) -> Result<BTreeSet<Key>, RunError> {
    if !run.plan.strips.is_empty() {
        return strips_filled(run, library, workdir);
    }
    let (x0, y0, x1, y1) = run.box_nm;
    let plan = run.plan;
    let half = (-x0).min(x1);
    // Twice the middle row's height.
    let middle = y0 + y1;
    // The Python fill read the drawn GDS at 1 µm: of a unit in metres, over
    // 1e-6.
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    let flats = flat_shapes(library, run.cell, factor)?;
    let shapes: Vec<Polygon> = flats.iter().map(|flat| flat.shape.clone()).collect();
    let mut images: Vec<Polygon> = Vec::new();
    for flat in &flats {
        let (layer, datatype, points) = &flat.shape;
        let (right, above) = imaged(flat, factor, middle, plan.across_middle).map_err(|line| {
            RunError::Refused(failed(format!(
                "{}'s mirrored fill: a shape on {layer}/{datatype} ends on {line}, where whether \
                 the Python fill imaged it rests on floating point that gdstk's builds \
                 compute otherwise, which the fill doesn't choose between: {points:?}",
                run.cell
            )))
        })?;
        if right {
            images.push((*layer, *datatype, flipped(points, middle, true, false)));
        }
        if above {
            images.push((*layer, *datatype, flipped(points, middle, false, true)));
        }
        if right && above {
            images.push((*layer, *datatype, flipped(points, middle, true, true)));
        }
    }
    let hidden = hidden_rings_checked(
        run.spec,
        run.cell,
        &shapes,
        &images,
        middle,
        plan.across_middle,
    )?;
    images.extend(hidden);
    // The metal that a placer draws over the block, where its fill gives way
    // to it (pruned.rs), given as the block's own shapes are, beside the part
    // that the generator fills, as it isn't the cell's (`view_of`), imaged
    // where its parts reach right of the axis, and above the middle row where
    // the block mirrors across it, by the tests that image the block's own
    // shapes and a boundary's parts (`right_of_axis`, `above_row`).
    let view = view_of(
        run.over,
        &[(true, false), (false, true), (true, true)],
        &|px1: i64| right_of_axis(INVSCALING * px1 as f64),
        &|py1: i64| plan.across_middle && above_row(INVSCALING * py1 as f64, middle),
        &|r: Rect, x: bool, y: bool| r.flipped(middle, x, y),
    );
    let rows: &[bool] = if plan.across_middle {
        &[false, true]
    } else {
        &[false]
    };
    // Each fill layer's box, less its edge (`Run::within`), up to the middle
    // row where the plan mirrors across it.
    let top = |f: &FillLayer| -> Result<i64, FillError> {
        if plan.across_middle {
            Ok(middle.div_euclid(2) - gap(f)?)
        } else {
            Ok(run.within(f, (x0, y0, x1, y1))?.3)
        }
    };
    let left = |f: &FillLayer| -> Result<BoxNm, FillError> {
        let (a, b, _, _) = run.within(f, (x0.max(-half), y0, x1, y1))?;
        Ok((a, b, -gap(f)?, top(f)?))
    };
    let lower = |f: &FillLayer| -> Result<BoxNm, FillError> {
        let (a, b, c, _) = run.within(f, (x0, y0, x1, y1))?;
        Ok((a, b, c, top(f)?))
    };
    let mut band: BTreeSet<Key> = BTreeSet::new();
    if half > 0 {
        let part = run.generated(library, &workdir.join("band"), &left, &images, &view, None)?;
        for key in &part {
            for x in [false, true] {
                for &y in rows {
                    band.insert(image(key, middle, x, y));
                }
            }
        }
    }
    if -x0 == x1 {
        return Ok(band);
    }
    // Beyond the band, the generator's own, around the band's squares, below
    // the middle row and mirrored across it where the plan says.
    let mut extra: Vec<Polygon> = band.iter().cloned().collect();
    extra.extend(images);
    let exclude: Option<BoxNm> = (half > 0).then_some((-half, y0, half, y1));
    let beyond = run.generated(
        library,
        &workdir.join("beyond"),
        &lower,
        &extra,
        &view,
        exclude,
    )?;
    let mut found = band;
    for key in &beyond {
        for &y in rows {
            found.insert(image(key, middle, false, y));
        }
    }
    Ok(found)
}

/// A strip's lines, each twice its coordinate, so that a line halfway between
/// two grid points is exact: left to right about x = `x` / 2, top to bottom
/// about y = `y` / 2; a line that the strip isn't mirrored about is 0 and
/// never read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Twice {
    x: i64,
    y: i64,
}

impl Twice {
    /// `point` flipped left to right where `x`, and top to bottom where `y`.
    fn point(self, (px, py): (i64, i64), x: bool, y: bool) -> (i64, i64) {
        (
            if x { self.x - px } else { px },
            if y { self.y - py } else { py },
        )
    }

    /// `points` flipped so.
    fn points(self, points: &[(i64, i64)], x: bool, y: bool) -> Vec<(i64, i64)> {
        points.iter().map(|&p| self.point(p, x, y)).collect()
    }

    /// `r` flipped so.
    fn rect(self, r: Rect, x: bool, y: bool) -> Rect {
        let (ax, ay) = self.point((r.x0, r.y0), x, y);
        let (bx, by) = self.point((r.x1, r.y1), x, y);
        Rect {
            x0: ax.min(bx),
            y0: ay.min(by),
            x1: ax.max(bx),
            y1: ay.max(by),
        }
    }

    /// `key`'s polygon flipped so, its key.
    fn key(self, (layer, datatype, points): &Key, x: bool, y: bool) -> Key {
        (*layer, *datatype, canonical(&self.points(points, x, y)))
    }

    /// Whether a polygon whose largest x and y are `top` is imaged by the flip
    /// so, exactly: its largest x past the axis where the flip is left to
    /// right, and its largest y past the row where it is top to bottom.
    fn past(self, (x1, y1): (i64, i64), x: bool, y: bool) -> bool {
        (!x || 2 * x1 > self.x) && (!y || 2 * y1 > self.y)
    }
}

/// Half of `twice`, in nm, in words: a whole number, or one and a half.
fn halved(twice: i64) -> String {
    if twice % 2 == 0 {
        (twice / 2).to_string()
    } else {
        format!(
            "{}{}.5",
            if twice < 0 { "-" } else { "" },
            (twice / 2).abs()
        )
    }
}

/// How a part of a strip is mirrored: both ways, left to right alone, or top
/// to bottom alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Both,
    LeftRight,
    TopBottom,
}

impl Way {
    /// The flips that the part takes besides itself, each one left to right
    /// and one top to bottom.
    fn flips(self) -> &'static [(bool, bool)] {
        match self {
            Way::Both => &[(true, false), (false, true), (true, true)],
            Way::LeftRight => &[(true, false)],
            Way::TopBottom => &[(false, true)],
        }
    }

    /// Whether it is mirrored left to right.
    fn across(self) -> bool {
        self != Way::TopBottom
    }

    /// Whether it is mirrored top to bottom.
    fn up(self) -> bool {
        self != Way::LeftRight
    }

    /// The name of its run's working directory, after its strip's.
    fn name(self) -> &'static str {
        match self {
            Way::Both => "both",
            Way::LeftRight => "left_right",
            Way::TopBottom => "top_bottom",
        }
    }
}

/// A strip as the fill fills it, in its cell's drawn box `box_nm`: its band
/// left to right, `[axis - h, axis + h]`, `h` the nearer of its edges, where it
/// is mirrored so (`across`); its band top to bottom, the part of the box's
/// height that the box spans above and below the axis height, where it is
/// mirrored so (`up`), each band's ends whole nm, as a strip's axis height
/// is half a whole number; and its lines (`twice`).
struct Banded<'s> {
    strip: &'s Strip,
    box_nm: BoxNm,
    across: Option<(i64, i64)>,
    up: Option<(i64, i64)>,
    twice: Twice,
}

impl<'s> Banded<'s> {
    fn of(strip: &'s Strip, box_nm: BoxNm) -> Banded<'s> {
        let (_, y0, _, y1) = box_nm;
        Banded {
            strip,
            box_nm,
            across: strip.axis_x.map(|axis| {
                let h = (axis - strip.x0).min(strip.x1 - axis);
                (axis - h, axis + h)
            }),
            up: (strip.twice_axis_y).map(|twice| (y0.max(twice - y1), y1.min(twice - y0))),
            twice: Twice {
                x: strip.axis_x.map_or(0, |axis| 2 * axis),
                y: strip.twice_axis_y.unwrap_or(0),
            },
        }
    }

    /// Its mirrored parts, each its way and its rectangle, in the order that
    /// the fill fills them: inside both bands, mirrored both ways; inside the
    /// band left to right beyond the band top to bottom, mirrored left to
    /// right alone; and inside the band top to bottom beyond the band left to
    /// right, mirrored top to bottom alone. Beyond both bands, and in a strip
    /// that isn't mirrored, none: the last run's (`strips_filled`). As each
    /// band reaches an edge of its strip or of the box, beyond it is one side
    /// alone, or nothing.
    fn parts(&self) -> Vec<(Way, BoxNm)> {
        let (_, by0, _, by1) = self.box_nm;
        let (sx0, sx1) = (self.strip.x0, self.strip.x1);
        let mut found = Vec::new();
        match (self.across, self.up) {
            (Some((l, r)), Some((b, t))) => {
                found.push((Way::Both, (l, b, r, t)));
                if t < by1 {
                    found.push((Way::LeftRight, (l, t, r, by1)));
                } else if by0 < b {
                    found.push((Way::LeftRight, (l, by0, r, b)));
                }
                if r < sx1 {
                    found.push((Way::TopBottom, (r, b, sx1, t)));
                } else if sx0 < l {
                    found.push((Way::TopBottom, (sx0, b, l, t)));
                }
            }
            (Some((l, r)), None) => found.push((Way::LeftRight, (l, by0, r, by1))),
            (None, Some((b, t))) => found.push((Way::TopBottom, (sx0, b, sx1, t))),
            (None, None) => {}
        }
        found
    }

    /// How far a square keeps from the strip's left edge (`left`) or its
    /// right on the fill layer `f`: the layer's edge where it is the box's
    /// (`FillLayer.edge_nm`), and half the generator's space where it is a
    /// seam with another strip (`gap`), as a square keeps from an axis.
    fn inset(&self, f: &FillLayer, left: bool) -> Result<i64, FillError> {
        let at_box = if left {
            self.strip.x0 == self.box_nm.0
        } else {
            self.strip.x1 == self.box_nm.2
        };
        if at_box { Ok(f.edge_nm) } else { gap(f) }
    }

    /// Where the generator may fill the part `part`, mirrored `way`, on the
    /// fill layer `f`: its share left of the axis, up to half the generator's
    /// space from it, where it is mirrored left to right, and below the row,
    /// as far from it, where it is mirrored top to bottom; at a band's end
    /// that stands at an edge of the strip, or whose image does, that edge's
    /// inset (`inset`), and at the box's top or bottom, or a band's end whose
    /// image is, the layer's edge, so that each image keeps it too; at an end
    /// inside the strip, where an earlier part's squares stand beside it,
    /// none. Each sum saturates, so that a layer whose figures pass the box
    /// leaves no room.
    fn region(&self, way: Way, part: BoxNm, f: &FillLayer) -> Result<BoxNm, FillError> {
        let gap = gap(f)?;
        let edge = f.edge_nm;
        let (_, by0, _, by1) = self.box_nm;
        let (sx0, sx1) = (self.strip.x0, self.strip.x1);
        let (x0, x1) = match (way.across(), self.across) {
            (true, Some((l, r))) => {
                let mut inset = 0;
                if l == sx0 {
                    inset = inset.max(self.inset(f, true)?);
                }
                if r == sx1 {
                    inset = inset.max(self.inset(f, false)?);
                }
                (
                    l.saturating_add(inset),
                    (self.twice.x / 2).saturating_sub(gap),
                )
            }
            _ => (
                if part.0 == sx0 {
                    part.0.saturating_add(self.inset(f, true)?)
                } else {
                    part.0
                },
                if part.2 == sx1 {
                    part.2.saturating_sub(self.inset(f, false)?)
                } else {
                    part.2
                },
            ),
        };
        let (y0, y1) = match (way.up(), self.up) {
            (true, Some((b, _))) => (
                b.saturating_add(edge),
                self.twice.y.div_euclid(2).saturating_sub(gap),
            ),
            _ => (
                if part.1 == by0 {
                    part.1.saturating_add(edge)
                } else {
                    part.1
                },
                if part.3 == by1 {
                    part.3.saturating_sub(edge)
                } else {
                    part.3
                },
            ),
        };
        Ok((x0, y0, x1, y1))
    }

    /// What the part `part`, mirrored `way`, fills from: its share left of
    /// the axis and below the row, where it is mirrored so.
    fn share(&self, way: Way, part: BoxNm) -> BoxNm {
        (
            part.0,
            part.1,
            if way.across() {
                self.twice.x / 2
            } else {
                part.2
            },
            if way.up() {
                (self.twice.y + 1).div_euclid(2)
            } else {
                part.3
            },
        )
    }
}

/// `box_nm` grown by `by` on every side.
fn grown(box_nm: BoxNm, by: i64) -> BoxNm {
    (box_nm.0 - by, box_nm.1 - by, box_nm.2 + by, box_nm.3 + by)
}

/// The frame of a strip's part's run: around the box and its images by the
/// part's `flips` about its lines, `MARGIN_NM` past them, as the box and its
/// images hold every shape and square that the run gives the generator and
/// their images. So it depends on the box and the strip's lines alone, and a
/// pruning run, beside fewer squares, fills the frame of the block's own run
/// (decisions/layout_library.md, "A placed block's fill gives way to the
/// metal that its placers draw over it, ...").
fn framed(box_nm: BoxNm, twice: Twice, flips: &[(bool, bool)]) -> BoxNm {
    let (x0, y0, x1, y1) = box_nm;
    let whole = Rect { x0, y0, x1, y1 };
    let hull = (flips.iter()).fold(whole, |hull, &(x, y)| {
        let r = twice.rect(whole, x, y);
        Rect {
            x0: hull.x0.min(r.x0),
            y0: hull.y0.min(r.y0),
            x1: hull.x1.max(r.x1),
            y1: hull.y1.max(r.y1),
        }
    });
    grown((hull.x0, hull.y0, hull.x1, hull.y1), crate::MARGIN_NM)
}

/// Whether `points`' box meets `reach`, edges included.
fn meets(points: &[(i64, i64)], reach: BoxNm) -> bool {
    let r = Rect::around(points);
    r.x0 <= reach.2 && reach.0 <= r.x1 && r.y0 <= reach.3 && reach.1 <= r.y1
}

/// The refusal of a shape that `unsure_about` finds across a strip's line, on
/// the boundary layer `(l, d)`: what is wrong of it, across which line, and
/// how the strip is mirrored.
fn strip_refused(
    cell: &str,
    strip: &Strip,
    (l, d): (u16, u16),
    points: &[(i64, i64)],
    doubt: Doubt,
    line: Line,
) -> FillError {
    let (why, across) = match (doubt, line) {
        (Doubt::NotRectangle, Line::Axis) => ("which isn't a rectangle", "the frame's axis"),
        (Doubt::EndsShort, Line::Axis) => ("which ends at or left of the frame's axis", "it"),
        (Doubt::NotRectangle, Line::Row) => ("which isn't a rectangle", "the frame's axis height"),
        (Doubt::EndsShort, Line::Row) => ("which ends at or below the frame's axis height", "it"),
    };
    let how = match line {
        Line::Axis => format!("left to right about x = {} nm", strip.axis_x.unwrap_or(0)),
        Line::Row => format!(
            "top to bottom about y = {} nm",
            halved(strip.twice_axis_y.unwrap_or(0))
        ),
    };
    failed(format!(
        "{cell}'s mirrored fill: a shape on {l}/{d}, a boundary that a fill rule measures, {why}, \
         joined to shapes across {across}, where the fill would image the shape apart from the \
         part of the boundary that it joins; the frame {}'s strip is mirrored {how}; draw each \
         shape there as a rectangle that reaches past the line, one across it or two that \
         overlap past it: {points:?}",
        strip.frame
    ))
}

/// Whether a rectangle of a boundary's region, `rect`, or a group's box,
/// can reach the fill of a strip's part's run within `reach`, the part's
/// share grown by `crate::MARGIN_NM`: it, or its image by one of `flips`, the
/// part's own, about the strip's lines, `twice`, meets it, edges included. A
/// group none of whose rectangles does (`unsure_about` takes a group's box
/// first, as a quick refusal of a group far from the part) can't affect a
/// square of the run: its rectangles, and the images that the run uses,
/// stand farther from the part's share than a boundary's ring grows (4 µm at
/// most) and any distance that a generator keeps (the bound that
/// `MARGIN_NM` states) together, though a distant shape's box or a grown ring
/// may still meet the run's input cutoff (`strip_part`). So whether the fill
/// can be sure of that group's boundary doesn't matter to this part. An image
/// by a flip that the part doesn't take, though it lands in the strip, is no
/// image of the part's.
fn reaches(rect: Rect, reach: BoxNm, twice: Twice, flips: &[(bool, bool)]) -> bool {
    let near = |r: Rect| r.x0 <= reach.2 && reach.0 <= r.x1 && r.y0 <= reach.3 && reach.1 <= r.y1;
    near(rect) || (flips.iter()).any(|&(x, y)| near(twice.rect(rect, x, y)))
}

/// Refused where the strips of `cell`, whose drawn box is `box_nm`, don't
/// start at the box's left edge and end at its right, where one's axis
/// height isn't inside the box's height, and, of a PDK whose manufacturing
/// grid is `grid` nm (none of 0), where an axis either way, given twice, isn't
/// a multiple of the grid: one neither on the grid nor halfway between two
/// of its points, about which each image of a square on the grid would stand
/// off it, as twice the axis, less the square's coordinate, isn't on it. An
/// axis halfway is accepted either way (15 nm on a grid of 10 nm); on a grid
/// of an odd number of nm, as both PDKs' 5 nm, a whole-nm axis left to right
/// is so on the grid alone. What of a
/// strip the box and the PDK tell, as `plans` refuses the rest (fill.rs's
/// `strips_of`); checked whether or not the cell's fill is mirrored
/// (`Run::filled`).
pub(crate) fn spanning(
    cell: &str,
    strips: &[Strip],
    box_nm: BoxNm,
    grid: i64,
) -> Result<(), FillError> {
    let (bx0, by0, bx1, by1) = box_nm;
    let (Some(first), Some(last)) = (strips.first(), strips.last()) else {
        return Ok(());
    };
    if first.x0 != bx0 || last.x1 != bx1 {
        return Err(failed(format!(
            "{cell}'s strips span from {} to {} nm, where its drawn box spans from {bx0} to \
             {bx1} nm: the first strip starts at the box's left edge and the last ends at its \
             right edge",
            first.x0, last.x1
        )));
    }
    for strip in strips {
        if let Some(twice) = strip.twice_axis_y
            && (twice <= 2 * by0 || 2 * by1 <= twice)
        {
            return Err(failed(format!(
                "{cell}'s strip of the frame {} is mirrored top to bottom about y = {} nm, which \
                 isn't inside its drawn box's height, from {by0} to {by1} nm",
                strip.frame,
                halved(twice)
            )));
        }
        if grid <= 0 {
            continue;
        }
        if let Some(axis) = strip.axis_x
            && (2 * axis) % grid != 0
        {
            return Err(failed(format!(
                "{cell}'s strip of the frame {} is mirrored left to right about x = {axis} nm, \
                 neither on the PDK's grid of {grid} nm nor halfway between two of its points \
                 (twice it, {} nm, isn't a multiple of {grid} nm), so each image of a square on \
                 the grid would stand off it",
                strip.frame,
                2 * axis
            )));
        }
        if let Some(twice) = strip.twice_axis_y
            && twice % grid != 0
        {
            return Err(failed(format!(
                "{cell}'s strip of the frame {} is mirrored top to bottom about y = {} nm, \
                 neither on the PDK's grid of {grid} nm nor halfway between two of its points \
                 (twice it, {twice} nm, isn't a multiple of {grid} nm), so each image of a square \
                 on the grid would stand off it",
                strip.frame,
                halved(twice)
            )));
        }
    }
    Ok(())
}

/// The fill of a mirrored block's cell that lists its strips, a layout of
/// several frames' (`Plan::strips`; decisions/layout_library.md, "A block
/// carries its own fill, ..."). The strips are filled left to right, and each
/// strip's mirrored parts in turn (`Banded::parts`), each as `filled` fills
/// its band, about the strip's own lines (`strip_part`): one run of the
/// generator over the part's share left of the axis and below the row
/// (`Banded::region`), with the images of the cell's shapes, every square
/// placed so far and their images beside it, then mirrored. A last run fills
/// what no strip mirrors, the mirrored parts blocked, beside every mirrored
/// square. Every square stands inside its strip, half the generator's space
/// from a seam with another strip (`gap`), as from an axis, the last run
/// blocked at least a grid step on each side of a seam; at the box's edge, its ring,
/// as a layout of one frame's. The boundaries that the images hide are found
/// from the cell's whole regions, before anything is cut to a strip, and
/// blocked per part about its strip's lines; and a boundary across a strip's
/// line that the fill can't be sure of is refused where it, or its image by a
/// part's own flips, can reach that part's fill (`strip_part`, `reaches`).
/// The images are chosen by exact tests of the integers (`Twice::past`), as
/// no Python fill chose them before. Refused where the strips don't start at
/// the box's left edge and end at its right, and where a strip's axis height
/// isn't inside the box's height or an axis, given twice, isn't a multiple of
/// the PDK's grid, neither on it nor halfway between two of its points
/// (`spanning`); the rest of what a strip may be, `plans` refuses (fill.rs's
/// `strips_of`).
fn strips_filled(
    run: &Run<'_>,
    library: &Library,
    workdir: &Path,
) -> Result<BTreeSet<Key>, RunError> {
    let (_, by0, _, by1) = run.box_nm;
    let cell = run.cell;
    let strips = &run.plan.strips;
    spanning(cell, strips, run.box_nm, run.pdk.grid_nm)?;
    // Each fill layer's figures refused before any region is made of them,
    // as the generator's own run refuses them.
    for f in &run.spec.layers {
        run.within(f, run.box_nm)?;
        gap(f)?;
    }
    let shapes = crate::flat(library, cell, None)?;
    let bandeds: Vec<Banded<'_>> = (strips.iter())
        .map(|strip| Banded::of(strip, run.box_nm))
        .collect();
    let mut placed: BTreeSet<Key> = BTreeSet::new();
    let mut mirrored: Vec<BoxNm> = Vec::new();
    for (k, banded) in bandeds.iter().enumerate() {
        for (way, part) in banded.parts() {
            mirrored.push(part);
            // A part whose region is empty on every fill layer runs no
            // generator; one narrower than a square runs it, and gets none.
            let mut room = false;
            for f in &run.spec.layers {
                let (x0, y0, x1, y1) = banded.region(way, part, f)?;
                room |= x0 < x1 && y0 < y1;
            }
            if !room {
                continue;
            }
            let at = workdir.join(format!("strip{k}_{}", way.name()));
            let squares = strip_part(run, library, &at, &shapes, &placed, banded, way, part)?;
            placed.extend(squares);
        }
    }
    // What no strip mirrors: the box less its ring, less each mirrored part
    // and half the generator's space on each side of each seam, beside every
    // mirrored square, the placers' metal in view unimaged, in the frame of
    // the box. A seam is blocked at least the PDK's grid on each side (1 nm
    // of a descriptor that states no grid): a layer that keeps no space of
    // the descriptor's, as sky130A's, whose style keeps its pass's space from
    // every block, would leave a seam no block, and Magic, which reads the
    // runner on its 5 nm grid, snaps a block narrower than a grid step away;
    // so a square stood across a seam. No square overlaps a block, and every
    // square across the seam would overlap this one.
    let seams: Vec<i64> = strips.windows(2).map(|pair| pair[0].x1).collect();
    let allowed = |f: &FillLayer| run.within(f, run.box_nm);
    let least = run.pdk.grid_nm.max(1);
    let excluded = |f: &FillLayer| -> Result<Vec<BoxNm>, FillError> {
        let gap = gap(f)?.max(least);
        let mut boxes = mirrored.clone();
        boxes.extend(
            (seams.iter()).map(|&x| (x.saturating_sub(gap), by0, x.saturating_add(gap), by1)),
        );
        Ok(boxes)
    };
    let beside: Vec<Polygon> = placed.iter().cloned().collect();
    let view = view_of(
        run.over,
        &[],
        &|_: i64| false,
        &|_: i64| false,
        &|r: Rect, _: bool, _: bool| r,
    );
    let rest = run.generated_in(
        library,
        &workdir.join("rest"),
        &allowed,
        &beside,
        &view,
        Some(grown(run.box_nm, crate::MARGIN_NM)),
        &excluded,
    )?;
    placed.extend(rest);
    Ok(placed)
}

/// The squares of `banded`'s part `part`, mirrored `way`, and their images:
/// the generator's fill of its region (`Banded::region`) with, beside it, the
/// images of the cell's `shapes` that reach past the strip's lines, the
/// boundaries' rings that they hide (`hidden_rings_across`), and the squares
/// `placed` so far with their images that do, each that meets the part's
/// share grown by `MARGIN_NM`, as what stands farther stands farther from
/// every square than any distance that a generator keeps (the bound that
/// `MARGIN_NM` states, on which the pruning runs' frames rest too); the
/// rings refused of the groups alone that reach so (`reaches`), and blocked
/// within that reach; the placers' metal in view, imaged as a layout of one
/// frame's is (`view_of`); in the frame of the box and its images
/// (`framed`).
#[allow(clippy::too_many_arguments)]
fn strip_part(
    run: &Run<'_>,
    library: &Library,
    workdir: &Path,
    shapes: &[Polygon],
    placed: &BTreeSet<Key>,
    banded: &Banded<'_>,
    way: Way,
    part: BoxNm,
) -> Result<BTreeSet<Key>, RunError> {
    let twice = banded.twice;
    let flips = way.flips();
    let reach = grown(banded.share(way, part), crate::MARGIN_NM);
    let mut images: Vec<Polygon> = Vec::new();
    for (layer, datatype, points) in shapes {
        let top = top_right(points);
        for &(x, y) in flips {
            if twice.past(top, x, y) {
                images.push((*layer, *datatype, twice.points(points, x, y)));
            }
        }
    }
    let right = |x1: i64| 2 * x1 > twice.x;
    let above = |y1: i64| 2 * y1 > twice.y;
    let flip = |r: Rect, x: bool, y: bool| twice.rect(r, x, y);
    let relevant = |rect: Rect| reaches(rect, reach, twice, flips);
    let across = Across {
        flips,
        flip: &flip,
        right: way.across().then_some(&right as &dyn Fn(i64) -> bool),
        above: way.up().then_some(&above as &dyn Fn(i64) -> bool),
        relevant: Some(&relevant),
    };
    let refused = |key: (u16, u16), points: &[(i64, i64)], doubt: Doubt, line: Line| {
        strip_refused(run.cell, banded.strip, key, points, doubt, line)
    };
    let hidden = hidden_rings_across(run.spec, run.cell, shapes, &images, &across, &refused)?;
    let mut beside: Vec<Polygon> = (images.into_iter().chain(hidden))
        .filter(|(_, _, points)| meets(points, reach))
        .collect();
    for key in placed {
        if meets(&key.2, reach) {
            beside.push(key.clone());
        }
        let top = top_right(&key.2);
        for &(x, y) in flips {
            if twice.past(top, x, y) {
                let image = twice.key(key, x, y);
                if meets(&image.2, reach) {
                    beside.push(image);
                }
            }
        }
    }
    let view = view_of(run.over, flips, &right, &above, &flip);
    let allowed = |f: &FillLayer| banded.region(way, part, f);
    let none = |_: &FillLayer| -> Result<Vec<BoxNm>, FillError> { Ok(Vec::new()) };
    let generated = run.generated_in(
        library,
        workdir,
        &allowed,
        &beside,
        &view,
        Some(framed(run.box_nm, twice, flips)),
        &none,
    )?;
    let mut found = BTreeSet::new();
    for key in &generated {
        found.insert(key.clone());
        for &(x, y) in flips {
            found.insert(twice.key(key, x, y));
        }
    }
    Ok(found)
}

/// What a mirrored fill blocks, on each fill layer's `block`, while the
/// generator fills its part with a cell's `shapes` and their `images` beside
/// it, mirrored across the axis, and where `across_middle` across the middle
/// row too, at half `middle` nm: of a boundary that a rule measures from either
/// side (`FillLayer.boundaries`), what the generator, which reads the shapes
/// and the images as one merged region and keeps only the ring of their union,
/// misses of the rings of the layer's merged region and of each of its images,
/// mirrored one way, where the union takes them inside it. The images are of
/// the merged region's parts, each as a whole, so that a seam between two
/// shapes that touch is no boundary.
fn hidden_rings_checked(
    spec: &Fill,
    cell: &str,
    shapes: &[Polygon],
    images: &[Polygon],
    middle: i64,
    across_middle: bool,
) -> Result<Vec<Polygon>, RunError> {
    let mut flips = vec![(true, false)];
    if across_middle {
        flips.extend([(false, true), (true, true)]);
    }
    // As the Python fill tested gdstk's polygon of a part.
    let right = |px1: i64| right_of_axis(INVSCALING * px1 as f64);
    let above = |py1: i64| above_row(INVSCALING * py1 as f64, middle);
    let across = Across {
        flips: &flips,
        flip: &|r: Rect, x: bool, y: bool| r.flipped(middle, x, y),
        right: Some(&right as &dyn Fn(i64) -> bool),
        above: across_middle.then_some(&above as &dyn Fn(i64) -> bool),
        relevant: None,
    };
    let refused = |(l, d): (u16, u16), points: &[(i64, i64)], doubt: Doubt, line: Line| {
        let (why, across, on_middle) = worded(doubt, line);
        let asked = if on_middle {
            "; the layout asked for its fill to be mirrored across the middle (by a \
             `mirror_y` without `within` in a one-frame stick diagram, or \
             `top_to_bottom()` in a script)"
        } else {
            ""
        };
        failed(format!(
            "{cell}'s mirrored fill: a shape on {l}/{d}, a boundary that a fill rule measures, \
             {why}, joined to shapes across {across}, which gdstk may cut into polygons otherwise \
             than at their parts, and the fill doesn't read which it mirrored{asked}; draw each \
             shape there as a rectangle that reaches past the line, one across it or two that \
             overlap past it: {points:?}"
        ))
    };
    hidden_rings_across(spec, cell, shapes, images, &across, &refused)
}

/// The lines that a part of a mirrored fill is mirrored across, as the fill
/// images a boundary's parts across them: the flips that the part takes
/// besides itself, each a flip left to right and one top to bottom; how a
/// rectangle is flipped so (`flip`); and which parts reach past each line
/// that the part is mirrored across, of a part's largest x (`right`) and of
/// its largest y (`above`), none of a line that it isn't mirrored across; and
/// of a strip's part, which groups of a boundary's whole region can reach its
/// fill, by their boxes (`relevant`), none of a layout of one frame's, all of
/// whose groups can.
struct Across<'a> {
    flips: &'a [(bool, bool)],
    flip: &'a dyn Fn(Rect, bool, bool) -> Rect,
    right: Option<&'a dyn Fn(i64) -> bool>,
    above: Option<&'a dyn Fn(i64) -> bool>,
    relevant: Option<&'a dyn Fn(Rect) -> bool>,
}

/// The words of a refusal of a boundary's shape that `unsure_about` finds:
/// of the boundary's layer, the shape's points, what is wrong of it and
/// across which line.
type Refusal<'a> = dyn Fn((u16, u16), &[(i64, i64)], Doubt, Line) -> FillError + 'a;

/// What `hidden_rings_checked` blocks, of a part mirrored as `across` says,
/// the cell's `shapes` and their `images` that the generator reads: of a
/// boundary that a rule measures from either side, the rings of its merged
/// region, from the cell's whole region, and of each of its images, that the
/// rings of the region that the generator reads miss. A shape that
/// `unsure_about` finds is refused, in the words that `refused` gives of its
/// boundary's layer, its points, what is wrong of it and across which line.
fn hidden_rings_across(
    spec: &Fill,
    cell: &str,
    shapes: &[Polygon],
    images: &[Polygon],
    across: &Across<'_>,
    refused: &Refusal<'_>,
) -> Result<Vec<Polygon>, RunError> {
    let mut found = Vec::new();
    for layer in &spec.layers {
        for boundary in &layer.boundaries {
            let key = (
                gds_layer(boundary.gds.layer)?,
                gds_layer(boundary.gds.datatype)?,
            );
            let drawn: Vec<&[(i64, i64)]> = (shapes.iter())
                .filter(|(l, d, _)| (*l, *d) == key)
                .map(|(_, _, points)| points.as_slice())
                .collect();
            if drawn.is_empty() {
                continue;
            }
            let region = Region::of(rectangles_of(&drawn, cell, key)?);
            if let Some((points, doubt, line)) =
                unsure_about(&drawn, &region, across.right, across.above, across.relevant)
            {
                return Err(RunError::Refused(refused(key, points, doubt, line)));
            }
            let sized = |region: &Region| {
                ring(region, boundary).ok_or_else(|| {
                    failed(format!(
                        "{cell}'s mirrored fill: the boundary on {}/{}, measured {} nm outside \
                         and {} nm inside, takes its ring past 64 bits",
                        key.0, key.1, boundary.outside_nm, boundary.inside_nm
                    ))
                })
            };
            let mut groups: Vec<Region> = vec![region.clone()];
            for &(x, y) in across.flips {
                let mirrored: Vec<Rect> = (region.parts().iter())
                    .filter(|part| {
                        let (px1, py1) = part.top_right();
                        (!x || across.right.is_some_and(|right| right(px1)))
                            && (!y || across.above.is_some_and(|above| above(py1)))
                    })
                    .flat_map(|part| part.rects.iter().map(|r| (across.flip)(*r, x, y)))
                    .collect();
                if !mirrored.is_empty() {
                    groups.push(Region::of(mirrored));
                }
            }
            if groups.len() < 2 {
                continue;
            }
            let mut read: Vec<&[(i64, i64)]> = drawn.clone();
            read.extend(
                (images.iter())
                    .filter(|(l, d, _)| (*l, *d) == key)
                    .map(|(_, _, points)| points.as_slice()),
            );
            let read = Region::of(rectangles_of(&read, cell, key)?);
            let mut all = Vec::new();
            for group in &groups {
                all.extend(sized(group)?.rects);
            }
            let rings = Region::of(all);
            let block = (
                gds_layer(layer.block.layer)?,
                gds_layer(layer.block.datatype)?,
            );
            for r in rings.minus(&sized(&read)?).rects {
                found.push((block.0, block.1, r.points()));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
fn hidden_rings(
    spec: &Fill,
    cell: &str,
    shapes: &[Polygon],
    images: &[Polygon],
    middle: i64,
    across_middle: bool,
) -> Result<Vec<Polygon>, FillError> {
    hidden_rings_checked(spec, cell, shapes, images, middle, across_middle).map_err(|err| {
        match crate::Failure::from(err) {
            crate::Failure::Fill(fill) => fill,
            crate::Failure::Raised(raised) => failed(raised.to_string()),
        }
    })
}

/// A shape's points that `unsure` refuses, why, across what, and whether the
/// refusal is across the middle row (as opposed to the axis).
#[cfg(test)]
type Unsure<'a> = (&'a [(i64, i64)], &'static str, &'static str, bool);

/// What `unsure_about` finds of a layout of one frame, in its words
/// (`worded`): across the axis, x = 0, and, where `across_middle`, across the
/// row at half `middle` nm, by the Python fill's tests of a polygon of gdstk's
/// union (`right_of_axis` and `above_row` of its largest x and y, each
/// `INVSCALING` times an integer): a top on the row may be above it, as the
/// Python fill's floating point has it.
#[cfg(test)]
fn unsure<'a>(
    drawn: &[&'a [(i64, i64)]],
    region: &Region,
    middle: i64,
    across_middle: bool,
) -> Option<Unsure<'a>> {
    // Of a top or a rightmost edge at an integer, whether the Python fill's
    // test of a polygon of gdstk's would put it past the line.
    let right = |x: i64| right_of_axis(INVSCALING * x as f64);
    let above = |y: i64| above_row(INVSCALING * y as f64, middle);
    let (points, doubt, line) = unsure_about(
        drawn,
        region,
        Some(&right as &dyn Fn(i64) -> bool),
        across_middle.then_some(&above as &dyn Fn(i64) -> bool),
        None,
    )?;
    let (why, across, on_middle) = worded(doubt, line);
    Some((points, why, across, on_middle))
}

/// What `unsure_about` finds wrong of a shape: it isn't a rectangle, or it
/// ends at or short of the line, left of an axis or below a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doubt {
    NotRectangle,
    EndsShort,
}

/// The line across which `unsure_about` finds a shape: an axis, which the
/// fill is mirrored left to right about, or a row, which it is mirrored top
/// to bottom about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Axis,
    Row,
}

/// A shape that `unsure_about` finds, its points, what is wrong of it, and
/// across which line.
type Doubted<'a> = (&'a [(i64, i64)], Doubt, Line);

/// A layout of one frame's words of what `unsure_about` finds: why, across
/// what, and whether across the middle row.
fn worded(doubt: Doubt, line: Line) -> (&'static str, &'static str, bool) {
    match (doubt, line) {
        (Doubt::NotRectangle, Line::Axis) => ("which isn't a rectangle", "the axis", false),
        (Doubt::EndsShort, Line::Axis) => ("which ends at or left of the axis", "it", false),
        (Doubt::NotRectangle, Line::Row) => ("which isn't a rectangle", "the middle row", true),
        (Doubt::EndsShort, Line::Row) => ("which ends at or below the middle row", "it", true),
    }
}

/// A shape of `drawn`, a boundary's whose shapes cover `region`, that may make
/// the selection of the polygons that the generator reads imaged other than
/// that of their parts, which the rings read, what is wrong of it, and across
/// which line: in a group of the parts joined at their corners that reaches
/// across a line that the fill is mirrored across, a shape that isn't a
/// rectangle or that ends at or short of the line, left of an axis or below a
/// row. The lines are those that `right` and `above` test where given, each of
/// a rightmost edge's or a top's integer, whether it stands past the line, a
/// test false up to some integer and true past it; the axis tested before the
/// row, shape by shape; of the groups, of the whole region, those alone of
/// which `relevant` takes a rectangle, where it is given, its box first. None where there is
/// none, and then each polygon is imaged where its part is. A layout of one frame's lines are its axis, x =
/// 0, and its middle row, by the Python fill's tests of a polygon of gdstk's
/// union (`hidden_rings_checked`); a strip's, its frame's axis and axis
/// height, by exact tests of the integers (`strips_filled`).
///
/// Why that holds of a strip: the fill images each shape whose own box
/// reaches past the line, and each part of the boundary's region whose box
/// does. In a group across the line whose shapes are each a rectangle that
/// reaches past it, every shape is imaged, as every part is; in a group to one
/// side of it, every shape and every part, or none. So the shapes' images make
/// the parts' images, the region whose rings the fill takes.
///
/// Why that holds of a layout of one frame. The Python fill that this
/// replaced mirrored each polygon of gdstk's union of the shapes whose box
/// reaches right of the axis, and above the middle row for the images across
/// it (`hidden_rings`). gdstk gives
/// Clipper each shape turning anticlockwise, so that a shape's winding is 1
/// inside it, and unions them by the nonzero rule. Clipper's sweep keeps an
/// edge of a shape only where the winding on the shape's side of it is 1 and on
/// the other 0, the two sides of edges that coincide counted apart, and each
/// outer contour that it returns runs along such edges with its inside on their
/// shapes' side. gdstk then links each contour's holes into it by edges through
/// its inside (clipper_tools.cpp's `link_holes`), which reach no further than
/// the contour, so a polygon's box is its outer contour's. So a polygon that
/// keeps left of the axis has a rightmost edge of its contour, its inside to
/// the left, on an edge of a shape at or left of the axis with the shape to its
/// left; and as its contour is connected, that shape is of its group. In a
/// group across the axis whose shapes are each a rectangle that reaches right
/// of it, there is no such edge, and every polygon reaches right of it, as
/// every part does. In a group to one side of it, every polygon and every part
/// keeps to that side. So in each group gdstk's polygons are mirrored all or
/// none, as its parts are, and the two mirror the same region. The middle row
/// likewise, by a polygon's topmost edge: the Python fill's test of a top, an
/// integer times `INVSCALING`, is false up to some integer and true past it, as
/// each step of it rounds a larger number to no smaller one, and that integer
/// stands for the row; a part or a polygon of a group above it, whose top is at
/// least one past the group's bottom, is above it. gdstk may cut a group so: it
/// gave two squares under a row as polygons of their own, though each shares an
/// edge with the row, where the row's squares and theirs were drawn apart.
fn unsure_about<'a>(
    drawn: &[&'a [(i64, i64)]],
    region: &Region,
    right: Option<&dyn Fn(i64) -> bool>,
    above: Option<&dyn Fn(i64) -> bool>,
    relevant: Option<&dyn Fn(Rect) -> bool>,
) -> Option<Doubted<'a>> {
    let groups = region.joined(true);
    let rows = region.rows();
    let mut boxes: std::collections::HashMap<usize, Rect> = Default::default();
    for (k, r) in region.rects.iter().enumerate() {
        let found = boxes.entry(groups[k]).or_insert(*r);
        *found = Rect {
            x0: found.x0.min(r.x0),
            y0: found.y0.min(r.y0),
            x1: found.x1.max(r.x1),
            y1: found.y1.max(r.y1),
        };
    }
    // Of `relevant`, the groups that it takes: those of which a rectangle of
    // the region passes it, the group's box first, which rejects a group far
    // from it quickly; not the box alone, which may reach where none of the
    // group's rectangles does, as a well's U around a strip's part.
    let taken: std::collections::HashSet<usize> = match relevant {
        None => std::collections::HashSet::new(),
        Some(relevant) => (region.rects.iter().enumerate())
            .filter(|&(k, r)| relevant(boxes[&groups[k]]) && relevant(*r))
            .map(|(k, _)| groups[k])
            .collect(),
    };
    for &points in drawn {
        // The cells that the shape covers: `hidden_rings` read every shape
        // as rectilinear before.
        let Ok(cells) = rectangles_of(&[points], "", (0, 0)) else {
            continue;
        };
        let Some(first) = cells.first() else {
            continue;
        };
        let held = groups[region.holding(&rows, first.x0, first.y0)];
        if relevant.is_some() && !taken.contains(&held) {
            continue;
        }
        let group = boxes[&held];
        // Its box, where it is a rectangle.
        let rectangle = Region::of(cells.clone()).rects;
        let rectangle = (rectangle.len() == 1).then(|| rectangle[0]);
        if let Some(right) = right
            && !right(group.x0.saturating_add(1))
            && right(group.x1)
        {
            match rectangle {
                None => return Some((points, Doubt::NotRectangle, Line::Axis)),
                Some(r) if !right(r.x1) => return Some((points, Doubt::EndsShort, Line::Axis)),
                Some(_) => {}
            }
        }
        if let Some(above) = above
            && !above(group.y0.saturating_add(1))
            && above(group.y1)
        {
            match rectangle {
                None => return Some((points, Doubt::NotRectangle, Line::Row)),
                Some(r) if !above(r.y1) => return Some((points, Doubt::EndsShort, Line::Row)),
                Some(_) => {}
            }
        }
    }
    None
}

/// What stands within `boundary`'s figures of the boundary of `region`: outside
/// it by `outside_nm`, inside it by `inside_nm`, with the square corners that a
/// generator's sizing gives; none where that takes a rectangle past 64 bits.
fn ring(region: &Region, boundary: &FillBoundary) -> Option<Region> {
    Some(
        region
            .grown(boundary.outside_nm)?
            .minus(&region.shrunk(boundary.inside_nm)?),
    )
}

/// A rectangle in nanometres, from (x0, y0) to (x1, y1), of some area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Rect {
    pub(crate) x0: i64,
    pub(crate) y0: i64,
    pub(crate) x1: i64,
    pub(crate) y1: i64,
}

impl Rect {
    /// The box of `points`.
    pub(crate) fn around(points: &[(i64, i64)]) -> Rect {
        let (x0, y0, x1, y1) = (points.iter()).fold(
            (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
            |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        );
        Rect { x0, y0, x1, y1 }
    }

    pub(crate) fn flipped(self, middle: i64, x: bool, y: bool) -> Rect {
        let (ax, bx) = if x {
            (-self.x1, -self.x0)
        } else {
            (self.x0, self.x1)
        };
        let (ay, by) = if y {
            (middle - self.y1, middle - self.y0)
        } else {
            (self.y0, self.y1)
        };
        Rect {
            x0: ax,
            y0: ay,
            x1: bx,
            y1: by,
        }
    }

    /// Its corners from its lower left, anticlockwise, as a key's points
    /// are (`canonical`).
    pub(crate) fn points(self) -> Vec<(i64, i64)> {
        vec![
            (self.x0, self.y0),
            (self.x1, self.y0),
            (self.x1, self.y1),
            (self.x0, self.y1),
        ]
    }
}

/// The rectangles of `polygons`, each rectilinear, which cover what it
/// covers by the even-odd rule, as a GDS polygon fills; a FillError of one
/// that isn't rectilinear, on the boundary layer `key`.
fn rectangles_of(
    polygons: &[&[(i64, i64)]],
    cell: &str,
    key: (u16, u16),
) -> Result<Vec<Rect>, FillError> {
    let mut found = Vec::new();
    for points in polygons {
        let n = points.len();
        let rectilinear = n >= 4
            && (0..n).all(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a.0 == b.0 || a.1 == b.1
            });
        if !rectilinear {
            return Err(failed(format!(
                "{cell}'s mirrored fill: a shape on {}/{}, a boundary that a fill rule measures, \
                 isn't rectilinear, which the fill doesn't read: {points:?}",
                key.0, key.1
            )));
        }
        let mut xs: Vec<i64> = points.iter().map(|p| p.0).collect();
        let mut ys: Vec<i64> = points.iter().map(|p| p.1).collect();
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        for column in xs.windows(2) {
            for row in ys.windows(2) {
                // The cell's middle, doubled, against the polygon's edges,
                // doubled: inside by the even-odd rule.
                let (cx, cy) = (column[0] + column[1], row[0] + row[1]);
                let mut inside = false;
                for i in 0..n {
                    let (a, b) = (points[i], points[(i + 1) % n]);
                    if a.0 == b.0 && 2 * a.0 > cx {
                        let (lo, hi) = (a.1.min(b.1), a.1.max(b.1));
                        if 2 * lo < cy && cy < 2 * hi {
                            inside = !inside;
                        }
                    }
                }
                if inside {
                    found.push(Rect {
                        x0: column[0],
                        y0: row[0],
                        x1: column[1],
                        y1: row[1],
                    });
                }
            }
        }
    }
    Ok(found)
}

/// A region of the plane, as disjoint rectangles: the grid cells of its
/// rectangles' coordinates that some rectangle covers, merged along each
/// row, the rows from the bottom and each row's from the left.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Region {
    rects: Vec<Rect>,
}

/// What covers the cells of one row of a grid, `[xs[j], xs[j + 1])` each,
/// as a segment tree: each node's counts of the rectangles of `a` and of
/// `b` that cover it whole, and of its subtree whether a cell that no
/// rectangle of `b` within it covers (`b_free`), whether none that one
/// does (`b_none`), and whether a cell that one of `a` within it covers and
/// none of `b` (`a_not_b`).
struct Cover {
    a: Vec<i64>,
    b: Vec<i64>,
    b_free: Vec<bool>,
    b_none: Vec<bool>,
    a_not_b: Vec<bool>,
}

impl Cover {
    fn new(cells: usize) -> Cover {
        let size = 4 * cells.max(1);
        Cover {
            a: vec![0; size],
            b: vec![0; size],
            b_free: vec![true; size],
            b_none: vec![true; size],
            a_not_b: vec![false; size],
        }
    }

    fn pull(&mut self, node: usize, leaf: bool) {
        let (l, r) = (2 * node, 2 * node + 1);
        let clear = self.b[node] == 0;
        self.b_none[node] = clear && (leaf || (self.b_none[l] && self.b_none[r]));
        self.b_free[node] = clear && (leaf || self.b_free[l] || self.b_free[r]);
        self.a_not_b[node] = clear
            && if self.a[node] > 0 {
                self.b_free[node]
            } else {
                !leaf && (self.a_not_b[l] || self.a_not_b[r])
            };
    }

    /// Cells `[from, to)` covered by one more rectangle of `b`, where
    /// `of_b`, else of `a`, or by one fewer (`delta`).
    fn add(
        &mut self,
        node: usize,
        lo: usize,
        hi: usize,
        cells: (usize, usize),
        of_b: bool,
        delta: i64,
    ) {
        let (from, to) = cells;
        if to <= lo || hi <= from {
            return;
        }
        if from <= lo && hi <= to {
            if of_b {
                self.b[node] += delta;
            } else {
                self.a[node] += delta;
            }
        } else {
            let mid = (lo + hi) / 2;
            self.add(2 * node, lo, mid, cells, of_b, delta);
            self.add(2 * node + 1, mid, hi, cells, of_b, delta);
        }
        self.pull(node, hi - lo == 1);
    }

    /// The cells under `node` that `a` covers and `b` doesn't, `a` covering
    /// them from above where `above`, as runs of cells, from the left.
    fn collect(
        &self,
        node: usize,
        lo: usize,
        hi: usize,
        above: bool,
        out: &mut Vec<(usize, usize)>,
    ) {
        if self.b[node] > 0 {
            return;
        }
        let covered = above || self.a[node] > 0;
        if covered && self.b_none[node] {
            match out.last_mut() {
                Some(run) if run.1 == lo => run.1 = hi,
                _ => out.push((lo, hi)),
            }
            return;
        }
        if hi - lo == 1 {
            return;
        }
        let mid = (lo + hi) / 2;
        for (child, from, to) in [(2 * node, lo, mid), (2 * node + 1, mid, hi)] {
            if (covered && self.b_free[child]) || (!covered && self.a_not_b[child]) {
                self.collect(child, from, to, covered, out);
            }
        }
    }
}

impl Region {
    /// The region that `rects` cover together.
    fn of(rects: Vec<Rect>) -> Region {
        Region::covering(&rects, &[])
    }

    /// What `a` covers and `b` doesn't, as disjoint rectangles: a sweep of
    /// the rows of the rectangles' coordinates, each row's cells kept in a
    /// segment tree, so that the work grows with the rectangles and the
    /// region, not with the grid.
    fn covering(a: &[Rect], b: &[Rect]) -> Region {
        let mut xs: Vec<i64> = a.iter().chain(b).flat_map(|r| [r.x0, r.x1]).collect();
        let mut ys: Vec<i64> = a.iter().chain(b).flat_map(|r| [r.y0, r.y1]).collect();
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();
        let mut rects = Vec::new();
        if xs.len() < 2 || ys.len() < 2 {
            return Region { rects };
        }
        let cells = xs.len() - 1;
        let column = |x: i64| xs.binary_search(&x).unwrap_or(0);
        // Each rectangle of some area, at its bottom and its top.
        let mut events: Vec<(i64, bool, (usize, usize), i64)> = Vec::new();
        for (set, of_b) in [(a, false), (b, true)] {
            for r in set.iter().filter(|r| r.x0 < r.x1 && r.y0 < r.y1) {
                let span = (column(r.x0), column(r.x1));
                events.push((r.y0, of_b, span, 1));
                events.push((r.y1, of_b, span, -1));
            }
        }
        events.sort_unstable_by_key(|e| e.0);
        let mut cover = Cover::new(cells);
        let mut next = 0;
        let mut runs = Vec::new();
        for row in ys.windows(2) {
            while next < events.len() && events[next].0 <= row[0] {
                let (_, of_b, span, delta) = events[next];
                cover.add(1, 0, cells, span, of_b, delta);
                next += 1;
            }
            runs.clear();
            if cover.a_not_b[1] {
                cover.collect(1, 0, cells, false, &mut runs);
            }
            rects.extend(runs.iter().map(|&(from, to)| Rect {
                x0: xs[from],
                y0: row[0],
                x1: xs[to],
                y1: row[1],
            }));
        }
        Region { rects }
    }

    /// What this covers and `other` doesn't.
    fn minus(&self, other: &Region) -> Region {
        Region::covering(&self.rects, &other.rects)
    }

    /// The region grown by `by` nm on every side, its corners square, as
    /// gdstk's mitred offset of it by `by` gives it, a negative `by`
    /// shrinking it; none where that takes a rectangle past 64 bits.
    fn grown(&self, by: i64) -> Option<Region> {
        if by < 0 {
            return self.shrunk(by.checked_neg()?);
        }
        let rects = (self.rects.iter())
            .map(|r| {
                Some(Rect {
                    x0: r.x0.checked_sub(by)?,
                    y0: r.y0.checked_sub(by)?,
                    x1: r.x1.checked_add(by)?,
                    y1: r.y1.checked_add(by)?,
                })
            })
            .collect::<Option<Vec<Rect>>>()?;
        Some(Region::of(rects))
    }

    /// The region shrunk by `by` nm from every side: what stands at least
    /// `by` inside it, its corners square, a negative `by` growing it; none
    /// where that takes a rectangle past 64 bits.
    fn shrunk(&self, by: i64) -> Option<Region> {
        if by < 0 {
            return self.grown(by.checked_neg()?);
        }
        let Some(first) = self.rects.first() else {
            return Some(self.clone());
        };
        let (mut x0, mut y0, mut x1, mut y1) = (first.x0, first.y0, first.x1, first.y1);
        for r in &self.rects {
            x0 = x0.min(r.x0);
            y0 = y0.min(r.y0);
            x1 = x1.max(r.x1);
            y1 = y1.max(r.y1);
        }
        let margin = by.checked_mul(2)?.checked_add(1)?;
        let frame = Rect {
            x0: x0.checked_sub(margin)?,
            y0: y0.checked_sub(margin)?,
            x1: x1.checked_add(margin)?,
            y1: y1.checked_add(margin)?,
        };
        let outside = Region::covering(&[frame], &self.rects);
        Some(Region::covering(&self.rects, &outside.grown(by)?.rects))
    }

    /// The region's rows, each the range of its rectangles, from the bottom.
    fn rows(&self) -> Vec<(usize, usize)> {
        let mut rows: Vec<(usize, usize)> = Vec::new();
        for (k, r) in self.rects.iter().enumerate() {
            match rows.last_mut() {
                Some(row) if self.rects[row.0].y0 == r.y0 => row.1 = k + 1,
                _ => rows.push((k, k + 1)),
            }
        }
        rows
    }

    /// The points where the region touches itself at a corner, two cells
    /// diagonal to each other in it and the other two not, each with the
    /// region's rectangles at the two cells, between each two rows that
    /// meet.
    fn pinches(&self) -> Vec<((i64, i64), usize, usize)> {
        let rows = self.rows();
        let mut found = Vec::new();
        // The rectangle of `row` over the cell left of x, or right of it.
        let at = |row: (usize, usize), x: i64, left: bool| -> Option<usize> {
            let rects = &self.rects[row.0..row.1];
            let k = rects.partition_point(|r| if left { r.x0 < x } else { r.x0 <= x });
            let k = k.checked_sub(1)?;
            let r = rects[k];
            let inside = if left { x <= r.x1 } else { x < r.x1 };
            inside.then_some(row.0 + k)
        };
        for pair in rows.windows(2) {
            let (below, above) = (pair[0], pair[1]);
            let y = self.rects[above.0].y0;
            if self.rects[below.0].y1 != y {
                continue;
            }
            let mut xs: Vec<i64> = (self.rects[below.0..below.1].iter())
                .chain(&self.rects[above.0..above.1])
                .flat_map(|r| [r.x0, r.x1])
                .collect();
            xs.sort_unstable();
            xs.dedup();
            for x in xs {
                let (sw, se) = (at(below, x, true), at(below, x, false));
                let (nw, ne) = (at(above, x, true), at(above, x, false));
                match (sw, se, nw, ne) {
                    (Some(s), None, None, Some(n)) | (None, Some(s), Some(n), None) => {
                        found.push(((x, y), s, n));
                    }
                    _ => {}
                }
            }
        }
        found
    }

    /// Each of the region's rectangles' part, by its first rectangle: what
    /// its rectangles that touch along an edge join into, as a union of
    /// polygons merges them, and where `corners` those that touch at a
    /// corner too. Of a region as `covering` makes it, whose rectangles of
    /// a row don't touch, those of two rows that meet are compared, each
    /// two once.
    fn joined(&self, corners: bool) -> Vec<usize> {
        let mut group: Vec<usize> = (0..self.rects.len()).collect();
        fn find(group: &mut [usize], k: usize) -> usize {
            let mut k = k;
            while group[k] != k {
                group[k] = group[group[k]];
                k = group[k];
            }
            k
        }
        let join = |group: &mut Vec<usize>, i: usize, j: usize| {
            let (gi, gj) = (find(group, i), find(group, j));
            if gi != gj {
                group[gi.max(gj)] = gi.min(gj);
            }
        };
        let rows = self.rows();
        for pair in rows.windows(2) {
            let (below, above) = (pair[0], pair[1]);
            if self.rects[below.0].y1 != self.rects[above.0].y0 {
                continue;
            }
            let (mut i, mut j) = (below.0, above.0);
            while i < below.1 && j < above.1 {
                let (p, q) = (self.rects[i], self.rects[j]);
                if p.x0 < q.x1 && q.x0 < p.x1 {
                    join(&mut group, i, j);
                }
                if p.x1 < q.x1 {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        if corners {
            for (_, s, n) in self.pinches() {
                join(&mut group, s, n);
            }
        }
        (0..self.rects.len()).map(|k| find(&mut group, k)).collect()
    }

    /// The region's parts, each what its rectangles that touch along an
    /// edge or overlap join into, as a union of polygons merges them.
    fn parts(&self) -> Vec<Region> {
        let banded = Region::of(self.rects.clone());
        let groups = banded.joined(false);
        let mut parts: std::collections::BTreeMap<usize, Vec<Rect>> = Default::default();
        for (k, r) in banded.rects.iter().enumerate() {
            parts.entry(groups[k]).or_default().push(*r);
        }
        parts.into_values().map(|rects| Region { rects }).collect()
    }

    /// The rectangle of the region that holds the cell at (x, y), a corner
    /// of a cell of it: the rectangle whose row holds y, and of its row,
    /// the last that starts at or left of x.
    fn holding(&self, rows: &[(usize, usize)], x: i64, y: i64) -> usize {
        let row = rows[rows
            .partition_point(|row| self.rects[row.0].y0 <= y)
            .saturating_sub(1)];
        let rects = &self.rects[row.0..row.1];
        row.0 + rects.partition_point(|r| r.x0 <= x).saturating_sub(1)
    }

    /// The largest x and y that the region reaches.
    fn top_right(&self) -> (i64, i64) {
        (self.rects.iter()).fold((i64::MIN, i64::MIN), |(mx, my), r| {
            (mx.max(r.x1), my.max(r.y1))
        })
    }
}
