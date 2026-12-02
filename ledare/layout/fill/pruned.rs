// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A placed block's fill under the metal that its placers draw over it
//! (decisions/layout_library.md, "A placed block's fill gives way to the
//! metal that its placers draw over it, ..."), and the hierarchy of fill
//! cells that the fill writes.
//!
//! A block's fill where a parent places it is the fill that it has in its
//! placer's own layout, less the squares that the generator leaves out when
//! it sees, beside the block's cell, the shapes on the metals that blocks
//! route on (`LayoutRules.metals`) that every cell along the way down from
//! the top draws within the block's box, clipped to the box and brought into
//! its frame (`Way::over`). Where they draw none, the fill stays whole. So
//! for each level of the way, from the block's placer up to the top, the
//! fill takes the squares that are also in the generator's fill with that
//! level's shapes and those of every level below it in view: a square that
//! one level leaves out can't return at the next. Only the fill that the
//! extraction reads as a conductor is so pruned (`FillLayer.extracted_as`);
//! where the generator gives other fill on another fill layer, the dummy
//! diffusion or GF180MCU's dummy poly2, which stands on its dummy COMP, the
//! fill refuses the layout, naming the layer (`kept_whole`).
//!
//! What the fill writes: no drawn cell but the top's places a fill cell. The
//! top's fill cell holds the top's own squares and marks, and places, for
//! each placement of a block below the top at any depth, at that
//! placement's place and turn, the cell that holds the placement's fill and
//! the block's marks: `<cell>_fill` where its fill is whole, or a pruned one
//! beside it, named after the squares that it holds (`pruned_name`), which
//! every placement whose fill is the same shares. Only the fill cells that
//! some placement places are written.

use std::collections::BTreeSet;

use gds::{Element, ElementKind, Library, Point, Reference, Transform};
use pdk_rust_proto::ledare::{Fill, Pdk};
use sha2::{Digest, Sha256};

use crate::{
    BoxNm, FillError, Key, MOST, Placed, Polygon, SUFFIX, Turn, canonical, coordinate, failed,
    gds_layer, gdstk_real_of, open_points, placements,
};
use fill_removed_rust_proto::ledare::fill::{ArrayMember, PathStep};

#[cfg(test)]
#[path = "pruned_tests.rs"]
mod tests;

/// The property of a reference that names its instance (cell_gds.rs's
/// `INSTANCE_NAME_PROPERTY`).
const INSTANCE_NAME_PROPERTY: i16 = 61;

impl Turn {
    /// This turn after `inner`: the turn that takes a point as `inner` and
    /// then this take it. A reflection about the x axis before a turn by
    /// `q` quarters is that turn's reflection after a turn by `-q`.
    pub(crate) fn after(self, inner: Turn) -> Turn {
        let quarters = if self.reflected {
            (4 - inner.quarters) % 4
        } else {
            inner.quarters
        };
        Turn {
            reflected: self.reflected != inner.reflected,
            quarters: (self.quarters + quarters) % 4,
        }
    }

    /// The turn that takes back what this takes: a turn that reflects is
    /// its own inverse; one that doesn't turns the other way.
    pub(crate) fn inverse(self) -> Turn {
        Turn {
            reflected: self.reflected,
            quarters: if self.reflected {
                self.quarters
            } else {
                (4 - self.quarters) % 4
            },
        }
    }

    /// The transform of a reference that places a cell so, as Ledare's GDS
    /// writer and gdstk write one: none of a placement unturned and
    /// unreflected.
    fn transform(self) -> Option<Transform> {
        if self == Turn::NONE {
            return None;
        }
        Some(Transform {
            flags: if self.reflected {
                Transform::REFLECTED
            } else {
                0
            },
            magnification: None,
            angle: (self.quarters != 0).then(|| gdstk_real_of(f64::from(self.quarters) * 90.0)),
        })
    }
}

/// `outer` after `inner`: where a cell lands that `inner` places in a cell
/// that `outer` places.
pub(crate) fn composed(outer: Placed, inner: Placed) -> Placed {
    let (turn, (dx, dy)) = outer;
    let (x, y) = turn.apply(inner.1);
    (turn.after(inner.0), (x + dx, y + dy))
}

/// The placement that takes back what `placed` places.
pub(crate) fn inverted((turn, (dx, dy)): Placed) -> Placed {
    let back = turn.inverse();
    let (x, y) = back.apply((dx, dy));
    (back, (-x, -y))
}

/// A step of a way down: the placer's structure, by its index in the
/// library, how the step is named, of a placement of an array which of its
/// placements, its column and its row from 0, and where it places the next
/// cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub placer: usize,
    pub name: String,
    pub member: Option<(u32, u32)>,
    pub placed: Placed,
}

impl Step {
    /// The step as what the fill removed names it (fill_removed.proto).
    fn written(&self) -> PathStep {
        PathStep {
            name: self.name.clone(),
            member: (self.member)
                .map(|(column, row)| ArrayMember {
                    column,
                    row,
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        }
    }

    /// The step in words: its name, and of a placement of an array its
    /// column and row, `XBANK[1,0]`.
    fn words(&self) -> String {
        match self.member {
            Some((column, row)) => format!("{}[{column},{row}]", self.name),
            None => self.name.clone(),
        }
    }
}

/// A placement of a block below the top cell, at any depth: its way down
/// from the top, a step for each placement, and the block's cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Way {
    pub steps: Vec<Step>,
    pub cell: String,
}

impl Way {
    /// Where the way puts the block's frame in the top's.
    pub(crate) fn placed(&self) -> Placed {
        self.from(0)
    }

    /// Where the way puts the block's frame in that of the placer at
    /// `level`, 0 the top.
    fn from(&self, level: usize) -> Placed {
        (self.steps[level..].iter()).fold((Turn::NONE, (0, 0)), |outer, step| {
            composed(outer, step.placed)
        })
    }

    /// Its steps, outermost first, as what the fill removed names them.
    pub(crate) fn path(&self) -> Vec<PathStep> {
        self.steps.iter().map(Step::written).collect()
    }

    /// Its steps in words, outermost first, each after a slash:
    /// `XM/XBANK[1,0]`.
    pub(crate) fn words(&self) -> String {
        (self.steps.iter())
            .map(Step::words)
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Of each level of the way, from the top down to the block's placer,
    /// the polygons of `drawn`, each structure's own on the metals, that
    /// the placer at that level and every placer below it draw within the
    /// block's box, `box_nm`, in the block's frame: each clipped to the box,
    /// none of no area, sorted, each once.
    pub(crate) fn over(&self, drawn: &[Vec<Polygon>], box_nm: BoxNm) -> Vec<Vec<Key>> {
        let mut levels: Vec<Vec<Key>> = vec![Vec::new(); self.steps.len()];
        let mut below: BTreeSet<Key> = BTreeSet::new();
        for level in (0..self.steps.len()).rev() {
            let into = self.from(level);
            let back = inverted(into);
            let within = moved_box(into, box_nm);
            for (layer, datatype, points) in &drawn[self.steps[level].placer] {
                if !overlaps(extent_of(points), within) {
                    continue;
                }
                let placed: Vec<(i64, i64)> = (points.iter())
                    .map(|&point| {
                        let (x, y) = back.0.apply(point);
                        (x + back.1.0, y + back.1.1)
                    })
                    .collect();
                for points in pieces(&placed, box_nm) {
                    below.insert((*layer, *datatype, points));
                }
            }
            levels[level] = below.iter().cloned().collect();
        }
        levels
    }
}

/// The box that `box_nm` lands on where `placed` places it.
fn moved_box((turn, (dx, dy)): Placed, (x0, y0, x1, y1): BoxNm) -> BoxNm {
    let corners = [(x0, y0), (x1, y1)]
        .map(|point| turn.apply(point))
        .map(|(x, y)| (x + dx, y + dy));
    let [(ax, ay), (bx, by)] = corners;
    (ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
}

/// The box of `points`.
fn extent_of(points: &[(i64, i64)]) -> BoxNm {
    (points.iter()).fold(
        (i64::MAX, i64::MAX, i64::MIN, i64::MIN),
        |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
    )
}

/// Whether two boxes share some area.
fn overlaps(a: BoxNm, b: BoxNm) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Every placement of a block of `blocks` below the structure `top` of
/// `library`, at any depth, each placement of an array apart, in the order
/// of a walk of each structure's placements, a placement before those
/// inside it: of each step, its instance's name (`INSTANCE_NAME_PROPERTY`),
/// or where it names none the cell that it places, and of a placement of an
/// array its column and its row, in the order of `placements`, each row's
/// columns in turn. A stack of its own.
pub(crate) fn ways(
    library: &Library,
    top: &str,
    blocks: &BTreeSet<&str>,
) -> Result<Vec<Way>, FillError> {
    let indices = library.indices();
    let mut found = Vec::new();
    let Some(&root) = indices.get(top) else {
        return Ok(found);
    };
    let mut stack: Vec<(usize, Vec<Step>)> = vec![(root, Vec::new())];
    while let Some((at, steps)) = stack.pop() {
        let structure = &library.structures[at];
        // A way down longer than the structures are many passes one twice.
        if steps.len() > library.structures.len() {
            return Err(failed(format!(
                "{top} has a cell that places itself: {}",
                structure.name
            )));
        }
        if !steps.is_empty() && blocks.contains(structure.name.as_str()) {
            found.push(Way {
                steps: steps.clone(),
                cell: structure.name.clone(),
            });
        }
        let mut below: Vec<(usize, Vec<Step>)> = Vec::new();
        for element in &structure.elements {
            let ElementKind::Reference(reference) = &element.kind else {
                continue;
            };
            let placed = placements(reference, &structure.name)?;
            let Some(&child) = indices.get(reference.structure.as_str()) else {
                continue;
            };
            let name = (element.properties.iter())
                .find(|p| p.attribute == INSTANCE_NAME_PROPERTY)
                .map_or_else(|| reference.structure.clone(), |p| p.value.clone());
            let columns = (reference.array).map(|array| array.columns.max(1).unsigned_abs());
            for (k, placement) in placed.into_iter().enumerate() {
                let member = columns.map(|columns| {
                    let (k, columns) = (k as u32, u32::from(columns));
                    (k % columns, k / columns)
                });
                let mut deeper = steps.clone();
                deeper.push(Step {
                    placer: at,
                    name: name.clone(),
                    member,
                    placed: placement,
                });
                below.push((child, deeper));
            }
        }
        stack.extend(below.into_iter().rev());
    }
    Ok(found)
}

/// Each structure's own polygons on `metals`, by the structure's index.
pub(crate) fn drawn(library: &Library, metals: &BTreeSet<(u16, u16)>) -> Vec<Vec<Polygon>> {
    (library.structures.iter())
        .map(|structure| {
            (structure.elements.iter())
                .filter_map(|element| match &element.kind {
                    ElementKind::Boundary(b) if metals.contains(&(b.layer, b.datatype)) => {
                        Some((b.layer, b.datatype, open_points(&b.points)))
                    }
                    ElementKind::Box(b) if metals.contains(&(b.layer, b.box_type)) => {
                        Some((b.layer, b.box_type, open_points(&b.points)))
                    }
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// The GDS layers of the metals that blocks route on (`LayoutRules.metals`),
/// as the descriptor draws them, whose shapes a placed block's fill gives
/// way to; refused of a metal that the descriptor's layers don't name.
pub(crate) fn metals(pdk: &Pdk) -> Result<BTreeSet<(u16, u16)>, FillError> {
    let mut found = BTreeSet::new();
    for metal in &pdk.layout.metals {
        let Some(layer) = pdk.layout.layers.iter().find(|l| &l.name == metal) else {
            return Err(failed(format!(
                "{}'s descriptor routes on {metal}, a layer that it doesn't name",
                pdk.name
            )));
        };
        found.insert((gds_layer(layer.gds.layer)?, gds_layer(layer.gds.datatype)?));
    }
    Ok(found)
}

/// The fill layers that the extraction reads as conductors
/// (`FillLayer.extracted_as`), whose fill a placement prunes.
pub(crate) fn conductors(spec: &Fill) -> Result<BTreeSet<(u16, u16)>, FillError> {
    (spec.layers.iter())
        .filter(|f| !f.extracted_as.is_empty())
        .map(|f| Ok((gds_layer(f.gds.layer)?, gds_layer(f.gds.datatype)?)))
        .collect()
}

/// `points`, a polygon's, clipped to the closed box `box_nm` (`clipped`),
/// in pieces of no more vertices than a GDS boundary holds as one
/// (`MOST`): a clipped polygon of more, as a boundary of 199 vertices one of
/// which a side cuts off, is clipped again to each half of its box, halved
/// across its longer side, until each piece holds so few. The pieces cover
/// what the clipped polygon covers, those of two halves meeting along the
/// line between them.
pub(crate) fn pieces(points: &[(i64, i64)], box_nm: BoxNm) -> Vec<Vec<(i64, i64)>> {
    let Some(whole) = clipped(points, box_nm) else {
        return Vec::new();
    };
    let (x0, y0, x1, y1) = extent_of(&whole);
    if whole.len() <= MOST || (x1 - x0 <= 1 && y1 - y0 <= 1) {
        return vec![whole];
    }
    let halves = if x1 - x0 >= y1 - y0 {
        let middle = x0 + (x1 - x0) / 2;
        [(x0, y0, middle, y1), (middle, y0, x1, y1)]
    } else {
        let middle = y0 + (y1 - y0) / 2;
        [(x0, y0, x1, middle), (x0, middle, x1, y1)]
    };
    (halves.iter())
        .flat_map(|&half| pieces(&whole, half))
        .collect()
}

/// `points`, a polygon's, clipped to the closed box `box_nm`, as each side
/// of the box cuts it in turn, its points from its lowest-left, turning
/// anticlockwise (`canonical`); none where nothing of some area is left. It
/// is first turned anticlockwise, so that its inside is left of each edge
/// whichever way it was drawn; a point where an edge that runs aslant
/// crosses a side, of a fraction of a nm, is reckoned from the edge's ends
/// in their order, lowest-left first, and rounded along the side away from
/// the polygon's inside, so that it covers at least what the shape does
/// there, whichever way the shape turns.
pub(crate) fn clipped(points: &[(i64, i64)], box_nm: BoxNm) -> Option<Vec<(i64, i64)>> {
    let (x0, y0, x1, y1) = box_nm;
    let mut polygon = points.to_vec();
    if twice_area(&polygon) < 0 {
        polygon.reverse();
    }
    // Each side: whether a point keeps on its side, and where an edge
    // crosses it.
    for side in 0..4 {
        let keeps = |(x, y): (i64, i64)| match side {
            0 => x >= x0,
            1 => x <= x1,
            2 => y >= y0,
            _ => y <= y1,
        };
        let crossing = |a: (i64, i64), b: (i64, i64)| {
            let (p, q) = if a <= b { (a, b) } else { (b, a) };
            match side {
                0 | 1 => {
                    let at = if side == 0 { x0 } else { x1 };
                    // The inside, left of the edge, is above where it runs
                    // right: away from it is down.
                    (at, outward(p.1, q.1 - p.1, at - p.0, q.0 - p.0, b.0 < a.0))
                }
                _ => {
                    let at = if side == 2 { y0 } else { y1 };
                    // The inside is left where the edge runs up: away from
                    // it is right.
                    (outward(p.0, q.0 - p.0, at - p.1, q.1 - p.1, b.1 > a.1), at)
                }
            }
        };
        let mut kept = Vec::with_capacity(polygon.len() + 4);
        for k in 0..polygon.len() {
            let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
            match (keeps(a), keeps(b)) {
                (true, true) => kept.push(b),
                (true, false) => kept.push(crossing(a, b)),
                (false, true) => {
                    kept.push(crossing(a, b));
                    kept.push(b);
                }
                (false, false) => {}
            }
        }
        polygon = kept;
        if polygon.is_empty() {
            return None;
        }
    }
    let polygon = straightened(polygon);
    (polygon.len() >= 3 && twice_area(&polygon) != 0).then(|| canonical(&polygon))
}

/// Twice the area of `polygon`, positive where it turns anticlockwise.
fn twice_area(polygon: &[(i64, i64)]) -> i128 {
    (0..polygon.len())
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1)
        })
        .sum()
}

/// `from` plus `rise` times `part / run`, where an edge from a point at
/// `from` rises `rise` over `run` and crosses a side `part` along it:
/// exactly, where that is whole; else rounded up where `up`, else down.
fn outward(from: i64, rise: i64, part: i64, run: i64, up: bool) -> i64 {
    let (mut numerator, mut whole) = (i128::from(rise) * i128::from(part), i128::from(run));
    if whole < 0 {
        (numerator, whole) = (-numerator, -whole);
    }
    let down = numerator.div_euclid(whole);
    let rounded = if up && numerator.rem_euclid(whole) != 0 {
        down + 1
    } else {
        down
    };
    from + i64::try_from(rounded).expect("a point between two of 64 bits")
}

/// `points` without a point that repeats the one before it, nor one that
/// stands on the straight way from the one before it to the one after.
fn straightened(mut points: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    loop {
        let n = points.len();
        if n < 3 {
            return points;
        }
        let redundant = (0..n).find(|&k| {
            let (a, b, c) = (points[(k + n - 1) % n], points[k], points[(k + 1) % n]);
            let (ux, uy) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
            let (vx, vy) = (i128::from(c.0 - b.0), i128::from(c.1 - b.1));
            a == b || (ux * vy == uy * vx && ux * vx + uy * vy > 0)
        });
        match redundant {
            Some(k) => {
                points.remove(k);
            }
            None => return points,
        }
    }
}

/// What a fill cell of `cell` that holds a pruned fill, `kept`, is called:
/// the cell's name, `_pruned_`, the first 12 hex digits of the SHA-256 of
/// its squares' keys in their order, each its layer, its datatype, its count
/// of points and its points, as big-endian integers, and `SUFFIX`, so that
/// the extraction and the tests that tell a fill cell by `SUFFIX` still do,
/// and the name is the same wherever the same fill is.
pub(crate) fn pruned_name(cell: &str, kept: &BTreeSet<Key>) -> String {
    let mut hasher = Sha256::new();
    for (layer, datatype, points) in kept {
        hasher.update(layer.to_be_bytes());
        hasher.update(datatype.to_be_bytes());
        hasher.update((points.len() as u64).to_be_bytes());
        for (x, y) in points {
            hasher.update(x.to_be_bytes());
            hasher.update(y.to_be_bytes());
        }
    }
    let hex: String = (hasher.finalize().iter().take(6))
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{cell}_pruned_{hex}{SUFFIX}")
}

/// Refused where the generator's fill of the block `cell` with the metal
/// that its placers draw over it in view, `generated`, differs from its own,
/// `own`, on a fill layer that the extraction doesn't read as a conductor,
/// which the fill keeps whole: GF180MCU's dummy poly2 stands on its dummy
/// COMP, and the generator keeps the two from a boundary by different
/// distances, so taking them square by square could leave one without the
/// other. `way` is a placement of the block that the generator saw so.
pub(crate) fn kept_whole(
    spec: &Fill,
    cell: &str,
    own: &BTreeSet<Key>,
    generated: &BTreeSet<Key>,
    way: &Way,
) -> Result<(), FillError> {
    for layer in spec.layers.iter().filter(|f| f.extracted_as.is_empty()) {
        let on = (gds_layer(layer.gds.layer)?, gds_layer(layer.gds.datatype)?);
        let of = |squares: &BTreeSet<Key>| -> BTreeSet<Key> {
            (squares.iter())
                .filter(|(l, d, _)| (*l, *d) == on)
                .cloned()
                .collect()
        };
        let (mine, seen) = (of(own), of(generated));
        if mine != seen {
            return Err(failed(format!(
                "{cell}'s {} fill, which the extraction doesn't read as a conductor and which the \
                 fill keeps whole, is other where the metal that its placers draw over it at {} \
                 stands in view: the generator leaves out {} of its squares there and adds {}, \
                 and the fill takes no part of such fill",
                layer.layer,
                way.words(),
                mine.difference(&seen).count(),
                seen.difference(&mine).count()
            )));
        }
    }
    Ok(())
}

/// The reference that places the fill cell `name` as `placed` places a
/// block, as the top's fill cell places it.
pub(crate) fn reference(name: &str, (turn, (x, y)): Placed) -> Result<Element, FillError> {
    Ok(Element {
        kind: ElementKind::Reference(Reference {
            structure: name.to_string(),
            transform: turn.transform(),
            origin: Point {
                x: coordinate(x)?,
                y: coordinate(y)?,
            },
            array: None,
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    })
}
