//! The cells drawn elsewhere, `external_gds`, each with the cells that it
//! places, as gds.py wrote them through gdstk 0.9.62, which read each GDS
//! at 1 µm and wrote it at 1 nm: what they hold as gdstk held it, not its
//! bytes (decisions/layout_library.md, "Cells drawn elsewhere are read and
//! written on gds/, ..."). Each GDS is read by the crate `gds`, whose
//! refusals are its own.
//!
//! As gdstk held a structure:
//! - a coordinate, a width and an extension in the file's database units,
//!   `raw * (metres / 1e-6)` µm, written at 1 nm, `* (1e-6 / 1e-9)`,
//!   rounded half away from zero: at 1 nm, exactly the raw unit;
//! - a polygon its points but a last that repeats its first, written
//!   closed; a box a polygon on its box type; a node nothing;
//! - a path's type 0, 1 or 2 as it is and any other 4, its width, 0 where
//!   the file has none, and its extensions where its type is 4, 0 where the
//!   file has none; its points but each a step shorter than a database unit
//!   from the last kept, compared in gdstk's micrometres, which its writer
//!   dropped;
//! - a label's anchor but not its font, and neither its path type nor its
//!   width;
//! - a transform's reflection but not its absolute bits, its
//!   magnification, and its angle turned into radians and back, `angle *
//!   (π / 180) * (180 / π)`, which may move its last bit;
//! - an array as one where its vectors lie along the placed cell's axes,
//!   as gdstk judged them, each normalized and its dot with an axis within
//!   1e-12 of ±1, a vector of no length along both, its points rounded
//!   each, and otherwise each of its placements a reference of its own, its
//!   position rounded;
//! - an element's properties, of an attribute given twice its last value
//!   in the place of its first, in the reverse of the file's order;
//! - no ELFLAGS, PLEX nor STRCLASS, and the structure dated as Ledare's.
//!
//! Where gdstk misread the format, the format is followed: a path without
//! WIDTH is of width 0, where gdstk gave it the width of the path that it
//! read before it, as an absolute width; and an array's column end and row
//! end are where the file puts them, where gdstk, unturned and unreflected,
//! took a column end of y 0 and a row end of x 0 as lying along the axes
//! whatever the origin, its vectors `((x2 - x)/columns, 0)` and `(0, (y3 -
//! y)/rows)` where the format's are `((x2 - x)/columns, -y/columns)` and
//! `(-x/rows, (y3 - y)/rows)`. Where two of a file's cells collide with
//! others, the first met is named, walking the cell's references depth
//! first in the file's order, where gdstk's order was its hash map's.
//!
//! Where gdstk kept what no file should hold, they are refused: a
//! reference to a cell that the file lacks (gdstk wrote it, dangling),
//! a cell that places itself (gdstk crashed), a coordinate past 32 bits
//! (gdstk wrote its low 32), an array of no column or row (gdstk divided
//! by it), a database unit that isn't a length, a polygon of fewer than 3
//! vertices (gdstk dropped it), a path's width of -2^31, whose magnitude
//! 32 bits don't hold (gdstk negated it), and a polygon of more vertices
//! than the file's polygons have, `most`, which gdstk cut into pieces. And
//! the placements that arrays are written as, where they are, may take at
//! most `EXPANDED` bytes of the file (gdstk wrote them all).
//!
//! `references`' choice of an AREF or each placement an SREF, by whether
//! the array's vectors lie along the placed cell's axes (`normalized`,
//! `along`, `ALONG`), is derived from gdstk 0.9.62's src/reference.cpp
//! (`Reference::to_gds`), Copyright 2020 Lucas Heitzmann Gabrielli; under
//! the Boost Software License 1.0, as third_party/licenses/README.md says.

use super::{DATES, PRECISION, Refusal, UNIT};
use cell_rust_proto::ledare::{ExternalGds, Library, cell};
use gds::{
    Array, Boundary, Element, ElementKind, Path, Point, Real, Reference, Structure, Text,
    Transform, Units,
};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

/// The structures of `library`'s cells drawn elsewhere, each with the cells
/// that it places, in the order to write them: those cells sorted by name,
/// as gds.py took them, each before the cells that it places, first met
/// first. Refused as gds.py refused them, in its words and its order: a
/// cell's GDS named otherwise than the cell, its file without the cell, a
/// cell that it places named like another of the library's or of another
/// file's; and as gdstk didn't (the module's documentation).
pub(super) fn structures<E>(library: &Library, most: usize) -> Result<Vec<Structure>, Refusal<E>> {
    let names: HashSet<&str> = library.cells.iter().map(|c| c.name.as_str()).collect();
    let mut drawn: Vec<(&str, &ExternalGds)> = library
        .cells
        .iter()
        .filter_map(|c| match &c.body {
            Some(cell::Body::ExternalGds(external)) => Some((c.name.as_str(), &**external)),
            _ => None,
        })
        .collect();
    drawn.sort_by(|a, b| a.0.cmp(b.0));
    let mut made: HashSet<String> = HashSet::new();
    let mut structures = Vec::new();
    let mut budget = EXPANDED;
    for (name, external) in drawn {
        if external.cell != name {
            return Err(Refusal::Value(format!(
                "external cell {} must be named {name}",
                external.cell
            )));
        }
        let file = gds::read(&external.gds)
            .map_err(|error| Refusal::Value(format!("the GDS of external cell {name}: {error}")))?;
        let factor = micrometres(&file.units, name)?;
        // A name is its last structure's, as gdstk's names were.
        let by_name: HashMap<&str, usize> = file
            .structures
            .iter()
            .enumerate()
            .map(|(at, structure)| (structure.name.as_str(), at))
            .collect();
        let Some(&root) = by_name.get(name) else {
            return Err(Refusal::Value(format!(
                "the GDS of external cell {name} has no cell {name}"
            )));
        };
        let placed = closure(&file.structures, &by_name, root, name)?;
        // In the closure's order: the first collision met depth first.
        for &at in &placed {
            let dependency = file.structures[at].name.as_str();
            // A subcell named like one of Ledare's cells would be written
            // in its place.
            if made.contains(dependency) || (dependency != name && names.contains(dependency)) {
                return Err(Refusal::Value(format!("two cells are named {dependency}")));
            }
            made.insert(dependency.to_owned());
        }
        for at in placed {
            let structure = &file.structures[at];
            let whose = if structure.name == name {
                format!("external cell {name}")
            } else {
                format!("external cell {name}'s cell {}", structure.name)
            };
            let scale = Scale {
                factor,
                whose: &whose,
            };
            structures.push(Structure {
                name: structure.name.clone(),
                dates: DATES,
                class: None,
                elements: elements(&structure.elements, &scale, most, &mut budget)?,
            });
        }
    }
    Ok(structures)
}

/// The micrometres of a database unit of `units`, gdstk's factor; refused
/// where the unit isn't a length.
fn micrometres<E>(units: &Units, name: &str) -> Result<f64, Refusal<E>> {
    let metres = units.metres_per_database_unit.to_f64();
    if metres > 0.0 && metres.is_finite() {
        Ok(metres / UNIT)
    } else {
        Err(Refusal::Value(format!(
            "the GDS of external cell {name}: its database unit, {metres} m, isn't a length"
        )))
    }
}

/// The structures that `root` places, itself first, then each that a
/// structure met places, in its elements' order, first met first, each
/// once: an index of `structures` each. Refused where one places a name
/// that the file hasn't, or where one places itself, at any depth. A stack
/// of its own, not a call for each level.
fn closure<E>(
    structures: &[Structure],
    by_name: &HashMap<&str, usize>,
    root: usize,
    name: &str,
) -> Result<Vec<usize>, Refusal<E>> {
    let mut order = vec![root];
    // Each structure met, and whether it is still being walked.
    let mut open: HashMap<usize, bool> = HashMap::from([(root, true)]);
    let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
    while let Some((at, next)) = stack.last_mut() {
        let Some(element) = structures[*at].elements.get(*next) else {
            open.insert(*at, false);
            stack.pop();
            continue;
        };
        *next += 1;
        let ElementKind::Reference(reference) = &element.kind else {
            continue;
        };
        let Some(&placed) = by_name.get(reference.structure.as_str()) else {
            return Err(Refusal::Value(format!(
                "external cell {name} refers to a missing cell"
            )));
        };
        match open.get(&placed) {
            Some(true) => {
                return Err(Refusal::Value(format!(
                    "the GDS of external cell {name} has a cell that places itself: {}",
                    structures[placed].name
                )));
            }
            Some(false) => {}
            None => {
                open.insert(placed, true);
                order.push(placed);
                stack.push((placed, 0));
            }
        }
    }
    Ok(order)
}

/// The file's units scaled to 1 nm, as gdstk scaled them, refused past 32
/// bits in words that name the structure, `whose`.
struct Scale<'a> {
    factor: f64,
    whose: &'a str,
}

impl Scale<'_> {
    /// `raw` database units in nm: gdstk's micrometres of them written at
    /// 1 nm, rounded half away from zero as C's `llround` rounds; refused
    /// where that is past 32 bits, in words of `what`.
    fn length<E>(&self, raw: f64, what: impl FnOnce() -> String) -> Result<i32, Refusal<E>> {
        self.nm(raw * self.factor, what)
    }

    /// `um` micrometres in nm, as gdstk wrote them.
    fn nm<E>(&self, um: f64, what: impl FnOnce() -> String) -> Result<i32, Refusal<E>> {
        let nm = (um * (UNIT / PRECISION)).round();
        // In range, `as` is exact; NaN is in no range.
        if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&nm) {
            Ok(nm as i32)
        } else {
            Err(Refusal::Overflow(format!(
                "{}: {} at {nm} nm, past the 32 bits that a GDS coordinate holds",
                self.whose,
                what()
            )))
        }
    }

    fn point<E>(&self, point: Point, what: &impl Fn() -> String) -> Result<Point, Refusal<E>> {
        Ok(Point {
            x: self.length(f64::from(point.x), what)?,
            y: self.length(f64::from(point.y), what)?,
        })
    }

    fn points<E>(
        &self,
        points: &[Point],
        what: impl Fn() -> String,
    ) -> Result<Vec<Point>, Refusal<E>> {
        points
            .iter()
            .map(|&point| self.point(point, &what))
            .collect()
    }
}

/// A layer and a datatype, as a refusal names them.
fn on(layer: u16, datatype: u16) -> String {
    format!("GDS layer {layer}/{datatype}")
}

/// A structure's elements as gdstk held them (the module's documentation),
/// the placements that its arrays are written as taken from `budget`.
fn elements<E>(
    elements: &[Element],
    scale: &Scale<'_>,
    most: usize,
    budget: &mut u64,
) -> Result<Vec<Element>, Refusal<E>> {
    let mut out = Vec::with_capacity(elements.len());
    for element in elements {
        let properties = held_properties(&element.properties);
        let held = |kind| Element {
            kind,
            flags: None,
            plex: None,
            properties: properties.clone(),
        };
        match &element.kind {
            ElementKind::Node(_) => {}
            ElementKind::Boundary(boundary) => out.push(held(polygon(
                boundary.layer,
                boundary.datatype,
                &boundary.points,
                scale,
                most,
            )?)),
            ElementKind::Box(boxed) => out.push(held(polygon(
                boxed.layer,
                boxed.box_type,
                &boxed.points,
                scale,
                most,
            )?)),
            ElementKind::Path(path) => {
                let what = |of: &str| {
                    let layer = on(path.layer, path.datatype);
                    let of = of.to_owned();
                    move || format!("{of} of a path on {layer}")
                };
                if path.width == Some(i32::MIN) {
                    return Err(Refusal::Value(format!(
                        "{}: a path on {} of width -2147483648, whose magnitude no width of \
                         32 bits holds",
                        scale.whose,
                        on(path.layer, path.datatype)
                    )));
                }
                // gdstk read 0, 1 and 2 as theirs, and any other as 4's ends.
                let path_type = match path.path_type.unwrap_or(0) {
                    kept @ (0..=2) => kept,
                    _ => 4,
                };
                let extension = |raw: Option<i32>| {
                    (path_type == 4)
                        .then(|| scale.length(f64::from(raw.unwrap_or(0)), what("an extension")))
                        .transpose()
                };
                out.push(held(ElementKind::Path(Path {
                    layer: path.layer,
                    datatype: path.datatype,
                    path_type: Some(path_type),
                    width: Some(
                        scale.length(f64::from(path.width.unwrap_or(0)), what("the width"))?,
                    ),
                    begin_extension: extension(path.begin_extension)?,
                    end_extension: extension(path.end_extension)?,
                    points: spine(&path.points, scale, what("a point"))?,
                })));
            }
            ElementKind::Text(text) => {
                let what = || format!("a label on {}", on(text.layer, text.text_type));
                out.push(held(ElementKind::Text(Text {
                    layer: text.layer,
                    text_type: text.text_type,
                    // Its anchor's bits, not its font's.
                    presentation: Some(text.presentation.unwrap_or(0) & 0x000F),
                    path_type: None,
                    width: None,
                    transform: text.transform.as_ref().map(held_transform),
                    position: scale.point(text.position, &what)?,
                    string: text.string.clone(),
                })));
            }
            ElementKind::Reference(reference) => {
                references(reference, scale, &properties, budget, &mut out)?;
            }
        }
    }
    Ok(out)
}

/// A path's points as gdstk wrote them: in its micrometres, each that
/// stands a step from the last kept shorter than its tolerance, a database
/// unit, dropped, the step's square and the tolerance's compared, then
/// scaled to 1 nm.
fn spine<E>(
    points: &[Point],
    scale: &Scale<'_>,
    what: impl Fn() -> String,
) -> Result<Vec<Point>, Refusal<E>> {
    let tolerance = scale.factor;
    let mut kept: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    for point in points {
        let at = (
            f64::from(point.x) * scale.factor,
            f64::from(point.y) * scale.factor,
        );
        if let Some(last) = kept.last() {
            let (dx, dy) = (at.0 - last.0, at.1 - last.1);
            if dx * dx + dy * dy < tolerance * tolerance {
                continue;
            }
        }
        kept.push(at);
    }
    kept.into_iter()
        .map(|(x, y)| {
            Ok(Point {
                x: scale.nm(x, &what)?,
                y: scale.nm(y, &what)?,
            })
        })
        .collect()
}

/// An element's properties as gdstk held them: of an attribute given more
/// than once, its last value in the place of its first; in the reverse of
/// that order.
fn held_properties(properties: &[gds::Property]) -> Vec<gds::Property> {
    let mut held: Vec<gds::Property> = Vec::with_capacity(properties.len());
    let mut at: HashMap<i16, usize> = HashMap::new();
    for property in properties {
        match at.get(&property.attribute) {
            Some(&known) => held[known].value.clone_from(&property.value),
            None => {
                at.insert(property.attribute, held.len());
                held.push(property.clone());
            }
        }
    }
    held.reverse();
    held
}

/// A polygon of `points` on `layer` and `datatype`: its vertices, but a
/// last point that repeats its first, scaled, then its first again, as
/// gdstk wrote it; refused where it has fewer than 3, and where `most`
/// isn't 0 and it has more.
fn polygon<E>(
    layer: u16,
    datatype: u16,
    points: &[Point],
    scale: &Scale<'_>,
    most: usize,
) -> Result<ElementKind, Refusal<E>> {
    let closed = points.len() > 1 && points.first() == points.last();
    let vertices = &points[..points.len() - usize::from(closed)];
    if vertices.len() < 3 {
        return Err(Refusal::Value(format!(
            "{}: its polygon on {} has {} vertices, fewer than the 3 that a polygon has",
            scale.whose,
            on(layer, datatype),
            vertices.len()
        )));
    }
    if most != 0 && vertices.len() > most {
        return Err(Refusal::Value(format!(
            "{}: its polygon on {} has {} vertices, more than the {most} that a polygon of \
             the file has, and a cell drawn elsewhere's polygons aren't cut into pieces",
            scale.whose,
            on(layer, datatype),
            vertices.len()
        )));
    }
    let mut points = scale.points(vertices, || format!("a polygon on {}", on(layer, datatype)))?;
    if let Some(&first) = points.first() {
        points.push(first);
    }
    Ok(ElementKind::Boundary(Boundary {
        layer,
        datatype,
        points,
    }))
}

/// A label's or a reference's transform as gdstk held it: its reflection
/// but not its absolute bits, its magnification, and its angle turned into
/// gdstk's radians and back.
fn held_transform(transform: &Transform) -> Transform {
    Transform {
        flags: transform.flags & Transform::REFLECTED,
        magnification: transform.magnification,
        angle: transform.angle.map(turned),
    }
}

/// An angle in degrees as gdstk wrote it, `angle * (π / 180) * (180 /
/// π)`, which a real holds wherever the angle's real did; the angle as it
/// was where it isn't one.
fn turned(angle: Real) -> Real {
    Real::from_f64(angle.to_f64() * (PI / 180.0) * (180.0 / PI)).unwrap_or(angle)
}

/// How near ±1 the dot of an array's vector, normalized, and an axis must
/// be for the vector to lie along the axis, as gdstk judged it
/// (`GDSTK_REFERENCE_REPETITION_TOLERANCE`).
const ALONG: f64 = 1e-12;

/// `vector` normalized, as gdstk's `Vec2::normalize` made it, and its
/// length; a vector of no length as it is.
fn normalized(vector: (f64, f64)) -> ((f64, f64), f64) {
    let length = (vector.0 * vector.0 + vector.1 * vector.1).sqrt();
    if length > 0.0 {
        ((vector.0 / length, vector.1 / length), length)
    } else {
        (vector, length)
    }
}

/// Whether the vector of `length` whose direction is `unit` lies along the
/// axis `axis`, either way, as gdstk judged it: of no length, or its dot
/// with the axis within `ALONG` of ±1.
fn along(unit: (f64, f64), length: f64, axis: (f64, f64)) -> bool {
    length == 0.0 || ((unit.0 * axis.0 + unit.1 * axis.1).abs() - 1.0).abs() < ALONG
}

/// The bytes of the file that the placements of arrays written each as a
/// reference may take, of all of a library's cells drawn elsewhere: some 2
/// million references, where gdstk wrote any count.
const EXPANDED: u64 = 1 << 26;

/// The bytes of a string record of `text`, padded to an even length.
fn string_bytes(text: &str) -> u64 {
    let length = text.len() as u64;
    4 + length + length % 2
}

/// A reference as gdstk wrote it, each with `properties`, into `out`: an
/// SREF; an AREF whose vectors lie along the placed cell's axes, the x axis
/// turned by its angle (`along`), its points rounded each; or each of an
/// AREF's placements an SREF, column by column, its position rounded,
/// their bytes taken from `budget`. Refused where an array has no column or
/// row, and where its placements would take more than is left of `budget`.
fn references<E>(
    reference: &Reference,
    scale: &Scale<'_>,
    properties: &[gds::Property],
    budget: &mut u64,
    out: &mut Vec<Element>,
) -> Result<(), Refusal<E>> {
    let what = || format!("a reference to {}", reference.structure);
    let transform = reference.transform.as_ref().map(held_transform);
    let mut placed = |origin: Point, array: Option<Array>| {
        out.push(Element {
            kind: ElementKind::Reference(Reference {
                structure: reference.structure.clone(),
                transform,
                origin,
                array,
            }),
            flags: None,
            plex: None,
            properties: properties.to_vec(),
        });
    };
    let Some(array) = reference.array else {
        placed(scale.point(reference.origin, &what)?, None);
        return Ok(());
    };
    if array.columns < 1 || array.rows < 1 {
        return Err(Refusal::Value(format!(
            "{}: an array of {} columns and {} rows of {}, where an array has one of each at least",
            scale.whose, array.columns, array.rows, reference.structure
        )));
    }
    // gdstk's micrometres: the origin and the vectors from a column to the
    // next and from a row to the next, by the file's three points.
    let um = |raw: i32| f64::from(raw) * scale.factor;
    let (ox, oy) = (um(reference.origin.x), um(reference.origin.y));
    let (columns, rows) = (f64::from(array.columns), f64::from(array.rows));
    let v1 = (
        (um(array.columns_end.x) - ox) / columns,
        (um(array.columns_end.y) - oy) / columns,
    );
    let v2 = (
        (um(array.rows_end.x) - ox) / rows,
        (um(array.rows_end.y) - oy) / rows,
    );
    let turn = reference
        .transform
        .and_then(|transform| transform.angle)
        .map_or(0.0, |angle| (PI / 180.0) * angle.to_f64());
    let (sa, ca) = (turn.sin(), turn.cos());
    let (x, y) = ((ca, sa), (-sa, ca));
    let ((u1, length1), (u2, length2)) = (normalized(v1), normalized(v2));
    let at = |x: f64, y: f64| {
        Ok::<_, Refusal<E>>(Point {
            x: scale.nm(x, what)?,
            y: scale.nm(y, what)?,
        })
    };
    let lying = (along(u1, length1, x) && along(u2, length2, y))
        || (along(u1, length1, y) && along(u2, length2, x));
    if lying {
        let origin = at(ox, oy)?;
        let columns_end = at(ox + columns * v1.0, oy + columns * v1.1)?;
        let rows_end = at(ox + rows * v2.0, oy + rows * v2.1)?;
        placed(
            origin,
            Some(Array {
                columns: array.columns,
                rows: array.rows,
                columns_end,
                rows_end,
            }),
        );
        return Ok(());
    }
    // Each placement a reference: SREF, SNAME, the transform's records, XY,
    // the properties and ENDEL.
    let one = 4
        + string_bytes(&reference.structure)
        + transform.map_or(0, |t| {
            6 + 12 * u64::from(t.magnification.is_some()) + 12 * u64::from(t.angle.is_some())
        })
        + 12
        + properties
            .iter()
            .map(|property| 6 + string_bytes(&property.value))
            .sum::<u64>()
        + 4;
    let count = u64::from(array.columns.unsigned_abs()) * u64::from(array.rows.unsigned_abs());
    let bytes = count.saturating_mul(one);
    if bytes > *budget {
        return Err(Refusal::Value(format!(
            "{}: an array of {} columns and {} rows of {}, whose vectors lie along neither \
             axis of the cell that it places, would be written as {count} references of \
             {bytes} bytes, more than the {} left of the {EXPANDED} that the cells drawn \
             elsewhere's arrays may take so",
            scale.whose, array.columns, array.rows, reference.structure, *budget
        )));
    }
    *budget -= bytes;
    for i in 0..array.columns {
        for j in 0..array.rows {
            let (i, j) = (f64::from(i), f64::from(j));
            placed(
                at(ox + (i * v1.0 + j * v2.0), oy + (i * v1.1 + j * v2.1))?,
                None,
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "cell_gds_externals_tests.rs"]
mod tests;
