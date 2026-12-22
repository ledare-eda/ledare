// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which shapes of frames of native rows side by side face each other, and
//! the space that placement keeps between them across ([`facing`]):
//! what the rows' placement reads to
//! place a frame beside the frames before it, and the routing lowering to
//! hold the frames apart in its solve (decisions/routing.md,
//! "Frames side by side are placed in the one solve, ..."). It reads of
//! each frame's rows only what [`Frame`] holds. A frame's rows of cells'
//! cells' shapes keep from the other frame's what cells side by side and a
//! row of cells stacked with other rows keep in the rows' placement, by the
//! rules that it shares with it (`cell_rules`).

use std::collections::{BTreeMap, BTreeSet};

use geometry::Rect;
use spacing::{Obstacle, Shape, layer_space, obstacles_of};
use tech::{LeastRows, Tech};

use crate::cell_rules;
use crate::{Edge, Edges};

/// The implants that no rule spaces but that mustn't overlap: frames side
/// by side keep them apart, as one frame's rows meet them halfway. Placed
/// from envelope to envelope, which leave the rows' implants out, two
/// frames' implants of two kinds could overlap where nothing else keeps
/// them apart (on gf180mcuD an NMOS row's n+ reaches 0.23 um past its
/// diffusion, a p-tap's p+ 0.16 um past its tap, which keep 0.28 um; on
/// sky130A 0.125 and 0.125 um against 0.27, none). It is defensive: in the
/// frames tried, frame_cases' and an NMOS row facing another frame's
/// p-tap, an implant of the same kind, or a well, faces within its rule's
/// reach wherever one of the other kind does, and keeps them further apart
/// (on gf180mcuD two NMOS rows' n+, 0.4 um apart, keep their diffusion
/// 0.86 um apart), so that none of their placements is set by it.
const IMPLANTS: [&str; 2] = ["nplus", "pplus"];

/// A row as [`facing`] reads it: its name, by which the shapes that it owns
/// name it, how far up it was moved from its own coordinates, its envelope,
/// a passive row's drawing's clearance, 0 for other rows, and whether it is
/// a row of cells, whose shapes are its cells' and whose envelope is their
/// boxes' box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub name: &'a str,
    pub offset: i64,
    pub envelope: Rect,
    pub clearance: i64,
    pub cells: bool,
}

/// A frame's rows as placed, as [`facing`] reads them: the rows, every
/// shape that they draw, a row of cells' cells' every one at every depth
/// among them, and of each shape the row that owns it, by name, or its
/// edges where no row owns it (an implant's, a well's or a guard ring's
/// tap's), as a mapping keyed by the shape gives them; and of each fill
/// marker of a cell of an `exclude_fill` group, within its cell's stated
/// areas, its stated areas among them (`instances::fill_tags`), and of each
/// box that the group's statement draws over the areas within the frame,
/// its group, None of every other shape, and none at all where `groups` is
/// shorter.
#[derive(Clone, Debug)]
pub struct Frame<'a> {
    pub rows: Vec<Row<'a>>,
    pub shapes: Vec<Shape<'a>>,
    pub owners: Vec<Option<&'a str>>,
    pub edges: Vec<Option<Edges>>,
    pub groups: Vec<Option<usize>>,
    /// The frame's stored MOSFET device class, if any (`None` or `Some("")`
    /// resolves to base rules, which are also the marker-free class's rules).
    pub device_class: Option<&'a str>,
    /// Of a frame whose rows stand under two sets of MOSFET markers or more,
    /// what gives each shape its views (proposals/done/mosfet_classes.md, "Step 6
    /// design"); None of any other frame, whose shapes read its class's.
    pub mixed: Option<MixedViews<'a>>,
}

/// What gives a mixed frame's shapes their views ([`Frame::mixed`]): each
/// row's markers, by its name (placed.proto's `Row.markers`); and of each
/// shape that no row owns and whose figures a marker may change, the rows
/// whose views it is read by (`Rows.viewed`), None of every other shape.
#[derive(Clone, Debug, Default)]
pub struct MixedViews<'a> {
    pub rows: Vec<(&'a str, Vec<&'a str>)>,
    pub viewed: Vec<Option<Vec<&'a str>>>,
}

/// A frame's views and each of its shapes' views, by their indices among
/// them (proposals/done/mosfet_classes.md, "Step 6 design"). A frame of one
/// class reads its class's view for every shape. A mixed frame's views are
/// the base view first and then each set of markers' over its rows; a
/// shape on diffusion, taps or poly that a row owns reads the view under
/// that row's markers, a shape that `viewed` gives rows reads each of
/// theirs, and every other shape, an implant, a cut, a metal, a band, the
/// base view, as no marker may change its figures.
pub fn frame_views(
    tech: &Tech,
    frame: &Frame<'_>,
) -> Result<(Vec<Tech>, Vec<Vec<usize>>), tech::Error> {
    let Some(mixed) = frame.mixed.as_ref() else {
        let view = frame_view(tech, frame.device_class)?;
        return Ok((vec![view], vec![vec![0]; frame.shapes.len()]));
    };
    let mut sets: Vec<Vec<String>> = vec![Vec::new()];
    let mut views = vec![tech.base()];
    let mut view_of = |markers: &[&str]| -> Result<usize, tech::Error> {
        let mut set: Vec<String> = markers.iter().map(|m| (*m).to_string()).collect();
        set.sort_unstable();
        set.dedup();
        if let Some(at) = sets.iter().position(|s| *s == set) {
            return Ok(at);
        }
        views.push(tech.under(set.iter().map(String::as_str))?);
        sets.push(set);
        Ok(sets.len() - 1)
    };
    let markers_of = |row: &str| -> &[&str] {
        mixed
            .rows
            .iter()
            .rev()
            .find(|(name, _)| *name == row)
            .map_or(&[], |(_, m)| m.as_slice())
    };
    let mut found = Vec::with_capacity(frame.shapes.len());
    for (i, s) in frame.shapes.iter().enumerate() {
        let mut held: Vec<usize> = Vec::new();
        if let Some(Some(rows)) = mixed.viewed.get(i) {
            for row in rows {
                let at = view_of(markers_of(row))?;
                if !held.contains(&at) {
                    held.push(at);
                }
            }
        } else if let Some(owner) = frame.owners[i]
            && matches!(s.layer, "diff" | "tap" | "poly")
        {
            held.push(view_of(markers_of(owner))?);
        }
        if held.is_empty() {
            held.push(0);
        }
        found.push(held);
    }
    Ok((views, found))
}

/// The layout rules view for a frame with stored `device_class`:
/// `tech.of_class(cls)` when a non-empty class is given, else `tech` itself.
pub fn frame_view(tech: &Tech, device_class: Option<&str>) -> Result<Tech, tech::Error> {
    match device_class {
        Some(cls) if !cls.is_empty() => tech.of_class(cls),
        _ => Ok(tech.clone()),
    }
}

/// The single shared spacing lookup between a shape on `a` of one frame
/// (`left_view`) and a shape on `b` of another (`right_view`), on base `tech`:
///
/// - between a MOSFET marker and any other layer (or another marker),
///   `tech.marker_space`;
/// - between two non-marker layers, the larger of the two views' `layer_space`.
///
/// Called by `facing`, `clearance`, `checked_apart`, lowering's `frames_apart`,
/// and lowering's `within_reach`.
pub fn frame_layer_space(
    tech: &Tech,
    left_view: &Tech,
    right_view: &Tech,
    a: &str,
    b: &str,
) -> Result<i64, tech::Error> {
    frame_layer_space_by(tech, &[left_view], &[right_view], a, b)
}

/// [`frame_layer_space`] of a shape read by the views `left` and one read
/// by the views `right`: between two non-marker layers the largest of
/// `layer_space` under each of them, every figure read under each distinct
/// view, never the view under the union of their markers, which a marker's
/// figure below the base can leave short (proposals/done/mosfet_classes.md,
/// "Step 6 design").
pub fn frame_layer_space_by(
    tech: &Tech,
    left: &[&Tech],
    right: &[&Tech],
    a: &str,
    b: &str,
) -> Result<i64, tech::Error> {
    if tech.is_mos_marker(a) {
        return tech.marker_space(a, b);
    }
    if tech.is_mos_marker(b) {
        return tech.marker_space(b, a);
    }
    let mut found = 0;
    for view in left.iter().chain(right) {
        found = found.max(layer_space(view, a, b)?);
    }
    Ok(found)
}

/// Two shapes of frames side by side that placement keeps apart: `left`,
/// of an earlier frame, and `right`, of a later one, as they stand, each
/// between its edges; the `space` that they keep; each one's bottom and
/// top as the frames' rows move apart; for a MIM capacitor's top plate's
/// projection against metal of its layer, which of the two the projection
/// is (`plate`: "", "left" or "right"); and whether they keep apart across
/// alone, whatever their heights (`across`), as a band of an `exclude_fill`
/// group's areas in two rows or more keeps another frame's fill exclusion
/// ([`facing_bands`]), which the Python copy doesn't hold.
///
/// Mirrored: `ledare.layout.rows.facing.Facing`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facing {
    pub left: Rect,
    pub right: Rect,
    pub space: i64,
    pub left_edges: Edges,
    pub right_edges: Edges,
    pub plate: &'static str,
    pub across: bool,
}

impl Facing {
    /// How far right of the left shape the right one's frame stands it
    /// where they keep apart across: `Facing.need`.
    /// Its sum in 128 bits, as Python's ints hold it, which panics where
    /// the answer passes 64.
    pub fn need(&self) -> i64 {
        let need = i128::from(self.left.x1) + i128::from(self.space) - i128::from(self.right.x0);
        i64::try_from(need).expect("a need within 64 bits")
    }

    /// Whether the two face each other across y where they stand, nearer
    /// than their space: `Facing.faces`, its sums in 128 bits.
    pub fn faces(&self) -> bool {
        let (a, b, space) = (&self.left, &self.right, i128::from(self.space));
        i128::from(b.y0) < i128::from(a.y1) + space && i128::from(a.y0) < i128::from(b.y1) + space
    }
}

/// Why [`facing`] has no answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A rule's.
    Tech(tech::Error),
    /// A shape that no row owns and that has no edges: its frame's index
    /// among those given, the right frame's that of the left ones' count,
    /// and its index among the frame's shapes. facing.py's
    /// `AssertionError`.
    Unowned { frame: usize, shape: usize },
    /// A shape owned by a row that isn't among its frame's rows: Python's
    /// `StopIteration`, of `next`.
    NoRow(String),
    /// A shape that its edges make empty where the rows stand, as Python's
    /// `Rect` refuses it.
    Empty(geometry::Empty),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Self {
        Error::Tech(error)
    }
}

/// Every two shapes, one of a frame of `left` and one of `right`, which
/// stands right of them, that placement keeps apart, whose need across
/// ([`Facing::need`]) exceeds `nearer`, in facing.py's order: by the
/// rules' space between their layers, implants and wells among them, and a
/// MIM capacitor's top plate's projection kept from metal of its layer; by
/// a passive row's drawing's clearance, which a capacitor's holds on its
/// bottom plate's layer alone ([`held_layer`]); and by n+ and p+ implants
/// not overlapping. Only shapes within reach of each other across are
/// paired. Where a row of cells' cell's shape is one of the two, they keep
/// too what cells side by side and a row of cells stacked with other rows
/// keep (`cell_rules`): the seam's table between their layers, the layers
/// present those that the two shapes' rows draw, a row of cells' its cells'
/// (as the stacking reads a row of cells and a row, and cells side by side
/// the cells before a cell and the cell), a MIM capacitor's bottom plate's
/// space by its piece, and two cuts of a layer whose PDK holds its arrays
/// further apart the arrays' reach, as across a gap that a lowering may
/// widen. A box that an `exclude_fill` group's statement draws over its
/// cells' areas within one row is a shape of the frame (`Frame::shapes`,
/// owned by its row), which keeps the fill exclusion's space as its shapes
/// do; a group's areas in two rows of a frame or more keep the other frame's
/// fill exclusions its space across, whatever their heights
/// ([`facing_bands`]). A statement's members stand in one frame, which the
/// rows' placement holds (native/frames.rs, `frames_placed`). And a row of
/// transistors' or taps' implant and well stay out of a row of cells' box,
/// which no rule spaces ([`facing_boxes`]).
pub fn facing(
    tech: &Tech,
    least: LeastRows,
    left: &[Frame<'_>],
    right: &Frame<'_>,
    nearer: i64,
) -> Result<Vec<Facing>, Error> {
    let mut found = Vec::new();
    let (right_views, right_of) = frame_views(tech, right)?;
    let right_sides = sides(tech, &right_views, &right_of, least, right, left.len())?;
    for (k, frame) in left.iter().enumerate() {
        let (left_views, left_of) = frame_views(tech, frame)?;
        let left_sides = sides(tech, &left_views, &left_of, least, frame, k)?;
        // The layers that either frame draws, which bound those that any
        // two of their rows draw: the seam's table reads no more of them to
        // find how far a shape reaches.
        let every: BTreeSet<&str> = (frame.shapes.iter())
            .chain(&right.shapes)
            .map(|s| s.layer)
            .collect();
        let seams = Seams {
            tech,
            least,
            every: &every,
            left: &left_sides.units,
            right: &right_sides.units,
        };
        facing_sides(
            tech,
            &left_views,
            &right_views,
            &seams,
            &left_sides,
            &right_sides,
            nearer,
            &mut found,
        )?;
        facing_passives(tech, frame, k, right, left.len(), nearer, &mut found)?;
        facing_boxes(frame, k, right, left.len(), nearer, &mut found)?;
        facing_bands(tech, frame, k, right, left.len(), nearer, &mut found)?;
    }
    Ok(found)
}

/// How far the frame `right` must move right to keep the rules from the
/// frames `left` of it (native.py's `_clearance`): shapes nearer each other
/// across y than their space keep it across x; a MIM capacitor's top
/// plate's projection is kept from metal of its layer that overlaps it,
/// but where the metal encloses it whole; a pair kept apart across alone
/// ([`Facing::across`]) keeps it whatever their heights.
pub fn clearance(
    tech: &Tech,
    least: LeastRows,
    left: &[Frame<'_>],
    right: &Frame<'_>,
) -> Result<i64, Error> {
    let mut need = 0;
    for f in facing(tech, least, left, right, 0)? {
        if !f.plate.is_empty() {
            let (plate, metal) = if f.plate == "left" {
                (f.left, f.right)
            } else {
                (f.right, f.left)
            };
            if !plate.overlaps(&metal) || metal.contains(&plate) {
                continue;
            }
        } else if !f.across && !f.faces() {
            continue;
        }
        need = need.max(f.need());
    }
    Ok(need)
}

/// A shape as [`facing`] reads it: its obstacle, or for an implant its
/// layer, with its edges and its rectangle between them where the rows
/// stand; whether a row of cells' cell draws it, with its space as a MIM
/// capacitor's bottom plate's piece (`cell_rules::bottom_plates`); and its
/// unit, the row that owns it, or of a shape that no row owns, the frame's
/// shapes that no row owns, by its index among its side's `units`.
struct Item<'a> {
    obstacle: Obstacle<'a>,
    edges: Edges,
    rect: Rect,
    cell: bool,
    plate: i64,
    unit: usize,
    views: Vec<usize>,
}

/// A frame's shapes as [`facing`] reads them: each obstacle, and each of
/// its implants, with its edges and its rectangle between them; and the
/// layers that each unit of its shapes draws ([`Item`]'s `unit`).
struct Side<'a> {
    obstacles: Vec<Item<'a>>,
    implants: Vec<Item<'a>>,
    units: Vec<BTreeSet<&'a str>>,
}

/// The offset of row `name` among `rows`, as Python's dict of the rows'
/// offsets by name gives it: the last row of that name's.
fn offset_of(rows: &[Row<'_>], name: &str) -> Option<i64> {
    rows.iter().rev().find(|r| r.name == name).map(|r| r.offset)
}

fn sides<'a>(
    tech: &'a Tech,
    views: &'a [Tech],
    shape_views: &[Vec<usize>],
    least: LeastRows,
    native: &Frame<'a>,
    index: usize,
) -> Result<Side<'a>, Error> {
    // Which shapes a row of cells' cells draw, by their owners, and the
    // bottom plates' pieces among the frame's shapes.
    let cells: BTreeSet<&str> = (native.rows.iter())
        .filter(|r| r.cells)
        .map(|r| r.name)
        .collect();
    let of_cell = |i: usize| native.owners[i].is_some_and(|o| cells.contains(o));
    let plates = if cells.is_empty() {
        vec![0; native.shapes.len()]
    } else {
        let layers: Vec<&str> = native.shapes.iter().map(|s| s.layer).collect();
        let rects: Vec<Rect> = native.shapes.iter().map(|s| s.rect).collect();
        cell_rules::bottom_plates(tech, &layers, &rects)
    };
    // Each shape's unit, by its owner, the shapes that no row owns one unit,
    // and the layers that each unit draws. A row under a frame-wide marker
    // band counts the band's marker layer among those it draws, though no
    // single row owns the band.
    let mut owners: Vec<Option<&str>> = Vec::new();
    let mut units: Vec<BTreeSet<&'a str>> = Vec::new();
    let mut unit_of = Vec::with_capacity(native.shapes.len());
    for (s, owner) in native.shapes.iter().zip(&native.owners) {
        let unit = match owners.iter().position(|o| o == owner) {
            Some(unit) => unit,
            None => {
                owners.push(*owner);
                units.push(BTreeSet::new());
                owners.len() - 1
            }
        };
        units[unit].insert(s.layer);
        unit_of.push(unit);
    }
    let band_markers: Vec<&'a str> = native
        .shapes
        .iter()
        .zip(&native.owners)
        .filter(|(s, owner)| owner.is_none() && tech.is_mos_marker(s.layer))
        .map(|(s, _)| s.layer)
        .collect();
    // A mixed frame's row counts the markers over it alone; the shapes that
    // no row owns count every marker that the frame's bands draw, as every
    // unit of a frame of one class does.
    if let Some(mixed) = &native.mixed {
        for (unit, owner) in units.iter_mut().zip(&owners) {
            match owner {
                Some(row) => unit.extend(
                    (mixed.rows.iter().rev())
                        .find(|(name, _)| name == row)
                        .map_or(&[][..], |(_, m)| m.as_slice()),
                ),
                None => unit.extend(band_markers.iter().copied()),
            }
        }
    } else if !band_markers.is_empty() {
        for unit in &mut units {
            unit.extend(band_markers.iter().copied());
        }
    }
    // Each obstacle's own space under its shape's views, the largest.
    let by_view = views
        .iter()
        .map(|view| obstacles_of(view, &native.shapes, least))
        .collect::<Result<Vec<_>, _>>()?;
    let mut obstacles = Vec::new();
    for (k, mut o) in by_view[0].iter().copied().enumerate() {
        let held = shape_views.get(o.of).cloned().unwrap_or_else(|| vec![0]);
        if by_view.len() > 1 && !o.plate {
            o.space = held
                .iter()
                .map(|&v| by_view[v][k].space)
                .max()
                .unwrap_or(o.space);
        }
        let shape = if o.plate {
            projected(tech, native, &o)
        } else {
            o.of
        };
        let (edges, rect) = read(native, index, shape)?;
        obstacles.push(Item {
            obstacle: o,
            edges,
            rect,
            cell: of_cell(o.of),
            plate: plates[o.of],
            unit: unit_of[o.of],
            views: held,
        });
    }
    let mut implants = Vec::new();
    for (i, s) in native.shapes.iter().enumerate() {
        if IMPLANTS.contains(&s.layer) {
            let (edges, rect) = read(native, index, i)?;
            implants.push(Item {
                obstacle: Obstacle {
                    of: i,
                    layer: s.layer,
                    rect: s.rect,
                    space: 0,
                    joins: false,
                    plate: false,
                },
                edges,
                rect,
                cell: of_cell(i),
                plate: 0,
                unit: unit_of[i],
                views: vec![0],
            });
        }
    }
    Ok(Side {
        obstacles,
        implants,
        units,
    })
}

/// The index of the first of `native`'s shapes that is the top plate whose
/// projection onto a no-straddle layer `plate` is: facing.py's
/// `_projected`.
fn projected(tech: &Tech, native: &Frame<'_>, plate: &Obstacle<'_>) -> usize {
    let projected = &native.shapes[plate.of];
    native
        .shapes
        .iter()
        .position(|s| {
            s.rect == projected.rect
                && s.net == projected.net
                && tech.pdk().layout.capacitors.iter().any(|rules| {
                    s.layer == rules.plate && rules.no_straddle.iter().any(|l| l == plate.layer)
                })
        })
        .unwrap_or(plate.of)
}

/// Shape `shape`'s edges, and its rectangle between them where the rows
/// stand: facing.py's `_read` and `_edges`.
fn read(native: &Frame<'_>, frame: usize, shape: usize) -> Result<(Edges, Rect), Error> {
    let r = native.shapes[shape].rect;
    let edges = match native.owners[shape] {
        Some(owner) => {
            let offset = native
                .rows
                .iter()
                .find(|row| row.name == owner)
                .map(|row| row.offset)
                .ok_or_else(|| Error::NoRow(owner.to_string()))?;
            (
                (owner.to_string(), r.y0 - offset),
                (owner.to_string(), r.y1 - offset),
            )
        }
        None => native.edges[shape]
            .clone()
            .ok_or(Error::Unowned { frame, shape })?,
    };
    let ((low, bottom), (high, top)) = &edges;
    let at = |name: &str| offset_of(&native.rows, name).unwrap_or(0);
    let rect = Rect::checked(r.x0, at(low) + bottom, r.x1, at(high) + top).map_err(Error::Empty)?;
    Ok((edges, rect))
}

/// What a row of cells' cell's shape keeps from a shape that it faces
/// beyond the rules that [`facing`] keeps between any two: the seam's table
/// between their layers, the layers present those that the two shapes'
/// units draw (`left` and `right`, by unit, [`Item`]'s `unit`), and two cuts
/// of one layer whose PDK holds its arrays further apart the arrays' reach
/// (`cell_rules`); and the most that it keeps, of the layers that either
/// frame draws, `every`, as a search's bound. Each read once.
struct Seams<'t, 'p> {
    tech: &'t Tech,
    least: LeastRows,
    every: &'p BTreeSet<&'p str>,
    left: &'p [BTreeSet<&'p str>],
    right: &'p [BTreeSet<&'p str>],
}

/// What [`Seams`] has read: of two layers, the most that they keep; and of
/// two units, by their indices, and two layers, what they keep.
#[derive(Default)]
struct Known {
    most: BTreeMap<(String, String), i64>,
    units: BTreeMap<(usize, usize, String, String), i64>,
}

impl Seams<'_, '_> {
    /// The space between a cell's shape on `a` and a shape on `b` that the
    /// rules between any two shapes needn't hold, the layers present
    /// `present`.
    fn read(&self, a: &str, b: &str, present: &BTreeSet<&str>) -> Result<i64, Error> {
        let mut found = cell_rules::space(self.tech, self.least, a, b, present)?;
        if a == b {
            found = found.max(cell_rules::array_keep_of(self.tech, a).unwrap_or(0));
        }
        Ok(found)
    }

    /// The most space between a cell's shape on `a` and a shape on `b` of
    /// any two units of the frames: what they keep with every layer that
    /// either frame draws present, as a `when` of the seam's table only adds.
    fn most(&self, known: &mut Known, a: &str, b: &str) -> Result<i64, Error> {
        let key = (a.to_string(), b.to_string());
        if let Some(&found) = known.most.get(&key) {
            return Ok(found);
        }
        let found = self.read(a, b, self.every)?;
        known.most.insert(key, found);
        Ok(found)
    }

    /// The space between a cell's shape on `a` of the left unit `u` and a
    /// shape on `b` of the right unit `v`: what they keep with the layers
    /// that the two units draw present.
    fn between(
        &self,
        known: &mut Known,
        (u, a): (usize, &str),
        (v, b): (usize, &str),
    ) -> Result<i64, Error> {
        let key = (u, v, a.to_string(), b.to_string());
        if let Some(&found) = known.units.get(&key) {
            return Ok(found);
        }
        let present: BTreeSet<&str> = self.left[u].union(&self.right[v]).copied().collect();
        let found = self.read(a, b, &present)?;
        known.units.insert(key, found);
        Ok(found)
    }
}

/// The pairs of [`facing`] that the rules between their layers keep
/// apart, and the implants': facing.py's `_facing_sides`, and where one of
/// the two is a row of cells' cell's, what `seams` adds.
#[allow(clippy::too_many_arguments)]
fn facing_sides(
    tech: &Tech,
    left_views: &[Tech],
    right_views: &[Tech],
    seams: &Seams<'_, '_>,
    left: &Side<'_>,
    right: &Side<'_>,
    nearer: i64,
    found: &mut Vec<Facing>,
) -> Result<(), Error> {
    // The right side's obstacles by layer, in the order of their layers'
    // first, each layer's by their x0, as Python's stable sort keeps them.
    let mut by_layer: Vec<(&str, Vec<&Item<'_>>)> = Vec::new();
    let mut plates: Vec<&Item<'_>> = Vec::new();
    for item in &right.obstacles {
        if item.obstacle.plate {
            plates.push(item);
            continue;
        }
        let layer = item.obstacle.layer;
        match by_layer.iter_mut().find(|(l, _)| *l == layer) {
            Some((_, items)) => items.push(item),
            None => by_layer.push((layer, vec![item])),
        }
    }
    for (_, items) in &mut by_layer {
        items.sort_by_key(|item| item.rect.x0);
    }
    let widest: Vec<i64> = by_layer
        .iter()
        .map(|(_, items)| items.iter().map(|i| i.obstacle.space).max().unwrap_or(0))
        .collect();
    // Of each right layer, every view that its shapes are read by: how far
    // a search must reach for any of them.
    let mixed = left_views.len() > 1 || right_views.len() > 1;
    let layer_views: Vec<Vec<&Tech>> = by_layer
        .iter()
        .map(|(_, items)| {
            let mut held: Vec<usize> = Vec::new();
            for &v in items.iter().flat_map(|i| &i.views) {
                if !held.contains(&v) {
                    held.push(v);
                }
            }
            held.into_iter().map(|v| &right_views[v]).collect()
        })
        .collect();
    // Of each right layer, whether a cell's shape is on it, and the widest
    // bottom plate's space among them.
    let celled: Vec<(bool, i64)> = by_layer
        .iter()
        .map(|(_, items)| {
            let cells = items.iter().filter(|i| i.cell);
            (
                items.iter().any(|i| i.cell),
                cells.map(|i| i.plate).max().unwrap_or(0),
            )
        })
        .collect();
    let mut known = Known::default();
    for item in &left.obstacles {
        let (o, a) = (&item.obstacle, item.rect);
        if o.plate {
            for other in &right.obstacles {
                let b = other.rect;
                if !other.obstacle.plate && other.obstacle.layer == o.layer && a.x1 - b.x0 > nearer
                {
                    found.push(pair(item, other, 0, "left"));
                }
            }
            continue;
        }
        let item_views: Vec<&Tech> = item.views.iter().map(|&v| &left_views[v]).collect();
        for ((((layer, items), widest), &(any_cell, cell_plate)), right_layer_views) in
            by_layer.iter().zip(&widest).zip(&celled).zip(&layer_views)
        {
            let between =
                frame_layer_space_by(tech, &item_views, right_layer_views, o.layer, layer)?;
            let same = *layer == o.layer;
            // The most that a cell's shape keeps beyond the rules, of any
            // two units, where one may stand among the two: how far the
            // search reaches.
            let seam = if item.cell || any_cell {
                seams.most(&mut known, o.layer, layer)?
            } else {
                0
            };
            if between == 0 && !same && seam == 0 {
                continue;
            }
            let mut most = if same {
                between.max(o.space).max(*widest)
            } else {
                between
            };
            if item.cell || any_cell {
                most = most.max(seam);
                if same {
                    most = most.max(item.plate).max(cell_plate);
                }
            }
            if most == 0 {
                continue;
            }
            // Only those that start left of where the largest space reaches.
            let reach = a.x1 + most - nearer;
            let end = items.partition_point(|i| i.rect.x0 < reach);
            for other in &items[..end] {
                let b = other.rect;
                // The pair's own views, in a mixed frame; the search's
                // bound reads every view that the layer's shapes take.
                let between = if mixed {
                    let other_views: Vec<&Tech> =
                        other.views.iter().map(|&v| &right_views[v]).collect();
                    frame_layer_space_by(tech, &item_views, &other_views, o.layer, layer)?
                } else {
                    between
                };
                let mut space = if same {
                    between.max(o.space).max(other.obstacle.space)
                } else {
                    between
                };
                if item.cell || other.cell {
                    let seam = seams.between(
                        &mut known,
                        (item.unit, o.layer),
                        (other.unit, other.obstacle.layer),
                    )?;
                    space = space.max(seam);
                    if same {
                        space = space.max(item.plate).max(other.plate);
                    }
                }
                if space != 0 && a.x1 + space - b.x0 > nearer {
                    found.push(pair(item, other, space, ""));
                }
            }
        }
        for other in &plates {
            if other.obstacle.layer == o.layer && a.x1 - other.rect.x0 > nearer {
                found.push(pair(item, other, 0, "right"));
            }
        }
    }
    for s in &left.implants {
        for t in &right.implants {
            if t.obstacle.layer != s.obstacle.layer && s.rect.x1 - t.rect.x0 > nearer {
                found.push(pair(s, t, 0, ""));
            }
        }
    }
    Ok(())
}

fn pair(a: &Item<'_>, b: &Item<'_>, space: i64, plate: &'static str) -> Facing {
    Facing {
        left: a.rect,
        right: b.rect,
        space,
        left_edges: a.edges.clone(),
        right_edges: b.edges.clone(),
        plate,
        across: false,
    }
}

/// A row's envelope's bottom and top, which move with it.
fn envelope_edges(row: &Row<'_>) -> Edges {
    let name = row.name.to_string();
    let low: Edge = (name.clone(), row.envelope.y0 - row.offset);
    (low, (name, row.envelope.y1 - row.offset))
}

/// The one layer whose shapes keep the clearance of a passive row's
/// drawing, of shapes on `layers`, from its box, where only one does: a
/// MIM capacitor's bottom plate's, whose space from other metal of its
/// layer the clearance is (`CapacitorLayout.space_nm`, MIMTM.1, capm.11),
/// as the lowering holds it from a capacitor row's bound
/// (`NativeRows.object_spaces`); the capacitor's top plate keeps the
/// layers that it must not straddle (stacking's `plates_clear`, and
/// between frames the plate's projection, `spacing::plate_obstacles`), and
/// its other layers keep the rules between them and the other row's or
/// frame's. None for a resistor's, whose clearance, its markers' largest
/// space, every shape of the other row or frame keeps: the descriptors
/// give no rules between the markers and other layers, which it stands
/// for. Stacking reads it as frames side by side do.
pub fn held_layer<'t, 's>(
    tech: &'t Tech,
    layers: impl IntoIterator<Item = &'s str>,
) -> Option<&'t str> {
    let layers: Vec<&str> = layers.into_iter().collect();
    tech.pdk()
        .layout
        .capacitors
        .iter()
        .find(|rules| layers.contains(&rules.plate.as_str()))
        .map(|rules| rules.bottom.as_str())
}

/// The layer whose shapes of the other frame keep `row`'s clearance from
/// its envelope, of `frame`'s shapes that it owns ([`held_layer`]), or
/// None where every shape keeps it.
fn row_held_layer<'t>(tech: &'t Tech, frame: &Frame<'_>, row: &Row<'_>) -> Option<&'t str> {
    held_layer(
        tech,
        frame
            .shapes
            .iter()
            .zip(&frame.owners)
            .filter(|(_, owner)| **owner == Some(row.name))
            .map(|(s, _)| s.layer),
    )
}

/// The pairs of [`facing`] that a passive row's drawing's clearance keeps
/// apart, its envelope from those of the other frame's shapes that it
/// holds ([`held_layer`]: a MIM capacitor's those on its bottom plate's
/// layer, a resistor's every one), each where its edges put it, as the
/// rows above and below it keep it (stacking's `drawings_clear`):
/// facing.py's `_facing_passives`.
fn facing_passives(
    tech: &Tech,
    left: &Frame<'_>,
    left_index: usize,
    right: &Frame<'_>,
    right_index: usize,
    nearer: i64,
    found: &mut Vec<Facing>,
) -> Result<(), Error> {
    let holds = |layer: Option<&str>, s: &Shape<'_>| layer.is_none_or(|l| s.layer == l);
    for row in left.rows.iter().filter(|r| r.clearance != 0) {
        let held = row_held_layer(tech, left, row);
        for s in 0..right.shapes.len() {
            if !holds(held, &right.shapes[s]) {
                continue;
            }
            let (edges, b) = read(right, right_index, s)?;
            if row.envelope.x1 + row.clearance - b.x0 > nearer {
                found.push(Facing {
                    left: row.envelope,
                    right: b,
                    space: row.clearance,
                    left_edges: envelope_edges(row),
                    right_edges: edges,
                    plate: "",
                    across: false,
                });
            }
        }
    }
    for row in right.rows.iter().filter(|r| r.clearance != 0) {
        let held = row_held_layer(tech, right, row);
        for s in 0..left.shapes.len() {
            if !holds(held, &left.shapes[s]) {
                continue;
            }
            let (edges, a) = read(left, left_index, s)?;
            if a.x1 + row.clearance - row.envelope.x0 > nearer {
                found.push(Facing {
                    left: a,
                    right: row.envelope,
                    space: row.clearance,
                    left_edges: edges,
                    right_edges: envelope_edges(row),
                    plate: "",
                    across: false,
                });
            }
        }
    }
    Ok(())
}

/// The layers of a row of transistors' or taps' implant and well, which
/// stay out of a row of cells' box: no rule spaces n+ from p+, and a row of
/// cells stands outside wells (stacking's `cells_gap`).
const KEPT_OUT: [&str; 3] = ["nplus", "pplus", "nwell"];

/// The pairs of [`facing`] of a row of cells' box, its envelope, and an
/// implant or a well of the other frame that no row of cells owns, which
/// keep apart by not overlapping, each where its edges put it, as the rows
/// above and below a row of cells keep theirs out of its box (stacking's
/// `cells_gap`).
fn facing_boxes(
    left: &Frame<'_>,
    left_index: usize,
    right: &Frame<'_>,
    right_index: usize,
    nearer: i64,
    found: &mut Vec<Facing>,
) -> Result<(), Error> {
    let kept = |frame: &Frame<'_>, i: usize| -> bool {
        KEPT_OUT.contains(&frame.shapes[i].layer)
            && frame.owners[i].is_none_or(|o| !frame.rows.iter().any(|r| r.cells && r.name == o))
    };
    for row in left.rows.iter().filter(|r| r.cells) {
        for s in (0..right.shapes.len()).filter(|&s| kept(right, s)) {
            let (edges, b) = read(right, right_index, s)?;
            if row.envelope.x1 - b.x0 > nearer {
                found.push(Facing {
                    left: row.envelope,
                    right: b,
                    space: 0,
                    left_edges: envelope_edges(row),
                    right_edges: edges,
                    plate: "",
                    across: false,
                });
            }
        }
    }
    for row in right.rows.iter().filter(|r| r.cells) {
        for s in (0..left.shapes.len()).filter(|&s| kept(left, s)) {
            let (edges, a) = read(left, left_index, s)?;
            if a.x1 - row.envelope.x0 > nearer {
                found.push(Facing {
                    left: a,
                    right: row.envelope,
                    space: 0,
                    left_edges: edges,
                    right_edges: envelope_edges(row),
                    plate: "",
                    across: false,
                });
            }
        }
    }
    Ok(())
}

/// A band of a frame's ([`bands`]): the box across and up of an
/// `exclude_fill` group's stated areas in two rows of the frame or more, as
/// placed, and the edges of the lowest area's bottom and the highest's top.
struct Band {
    rect: Rect,
    edges: Edges,
}

/// Of `native`, the `index`th frame, each `exclude_fill` group whose stated
/// areas (`Frame::groups`, on the PDK's first stated fill exclusion) its
/// rows of cells' cells hold in two rows or more: the box that the group's
/// statement draws over them grows up and down as a lowering moves their
/// rows apart, and its clusters may part, so it is held as a band across,
/// the span of every area of the group in the frame, which the rows' heights
/// don't move, as a frame's rows stand at one place across. None on a PDK
/// without a fill exclusion (`cell_rules::fill_exclusion`).
fn bands(tech: &Tech, native: &Frame<'_>, index: usize) -> Result<Vec<Band>, Error> {
    let Some((_, stated, _)) = cell_rules::fill_exclusion(tech) else {
        return Ok(Vec::new());
    };
    let mut by_group: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, s) in native.shapes.iter().enumerate() {
        if let Some(g) = native.groups.get(i).copied().flatten()
            && s.layer == stated
        {
            by_group.entry(g).or_default().push(i);
        }
    }
    let mut found = Vec::new();
    for areas in by_group.into_values() {
        let rows: BTreeSet<Option<&str>> = areas.iter().map(|&i| native.owners[i]).collect();
        if rows.len() < 2 {
            continue;
        }
        let mut read_areas = Vec::with_capacity(areas.len());
        for &i in &areas {
            read_areas.push(read(native, index, i)?);
        }
        let (Some(lowest), Some(highest)) = (
            read_areas.iter().min_by_key(|(_, r)| r.y0),
            read_areas.iter().max_by_key(|(_, r)| r.y1),
        ) else {
            continue;
        };
        let rect = Rect::bounding(read_areas.iter().map(|(_, r)| *r)).expect("areas");
        found.push(Band {
            rect,
            edges: (lowest.0.0.clone(), highest.0.1.clone()),
        });
    }
    Ok(found)
}

/// The pairs of [`facing`] of a band of one frame's ([`bands`]) and each
/// shape of the other frame's on the PDK's fill exclusion, and each of its
/// bands, which keep the fill exclusion's space (GF180MCU's DE.4) across
/// alone, whatever their heights ([`Facing::across`]): the box that the
/// band's group's statement draws stands somewhere within its span across,
/// as high or low as the lowering moves its rows, so the placement, its
/// replay where the lowering put the frames, the lowering and `finish` all
/// see a box that the other frame's fill exclusions keep their space from
/// (layout_library.md, "Frames side by side keep each `exclude_fill`'s
/// members in one frame, ...").
fn facing_bands(
    tech: &Tech,
    left: &Frame<'_>,
    left_index: usize,
    right: &Frame<'_>,
    right_index: usize,
    nearer: i64,
    found: &mut Vec<Facing>,
) -> Result<(), Error> {
    let Some((exclusion, _, space)) = cell_rules::fill_exclusion(tech) else {
        return Ok(());
    };
    let (left_bands, right_bands) = (
        bands(tech, left, left_index)?,
        bands(tech, right, right_index)?,
    );
    if left_bands.is_empty() && right_bands.is_empty() {
        return Ok(());
    }
    // A frame's shapes on the fill exclusion, each with its edges and its
    // rectangle between them, and then its bands.
    let excluded =
        |frame: &Frame<'_>, index: usize, bands: Vec<Band>| -> Result<Vec<Band>, Error> {
            let mut found = Vec::new();
            for (i, s) in frame.shapes.iter().enumerate() {
                if s.layer == exclusion {
                    let (edges, rect) = read(frame, index, i)?;
                    found.push(Band { rect, edges });
                }
            }
            found.extend(bands);
            Ok(found)
        };
    let mut pair = |a: &Band, b: &Band| {
        if a.rect.x1 + space - b.rect.x0 > nearer {
            found.push(Facing {
                left: a.rect,
                right: b.rect,
                space,
                left_edges: a.edges.clone(),
                right_edges: b.edges.clone(),
                plate: "",
                across: true,
            });
        }
    };
    // The right frame's shapes on the fill exclusion, then its bands, the
    // last `banded` of them.
    let banded = right_bands.len();
    let theirs = excluded(right, right_index, right_bands)?;
    for band in &left_bands {
        for other in &theirs {
            pair(band, other);
        }
    }
    let ours = excluded(left, left_index, Vec::new())?;
    for band in &theirs[theirs.len() - banded..] {
        for other in &ours {
            pair(other, band);
        }
    }
    Ok(())
}
