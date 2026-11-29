// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The page's data: what the script draws, decided here, from a GDS file's
//! values alone (docs/proposals/done/layout_in_rust.md, "The GDS view").
//!
//! The data holds the file's hierarchy, each structure once with the
//! placements of the structures that it references, through which the
//! script draws (Decided 14), so that a filled block, which places its fill's
//! cells many times, stays near its GDS's size. Geometry is in the layout's
//! database units and each layer's properties are values, never pixels or a
//! look worked into them ("The look is a style, apart from the data"). What
//! the script would otherwise decide is decided here: each structure's
//! bounds and the layers in it or below, which the script culls by; each
//! placement's matrix, exact for quarter turns; a path's outline, or for a
//! path of absolute width its spine, which the script outlines at the
//! magnification that it is drawn at; a label's anchor; a layer's colours.
//!
//! A structure's bounds are those of its convex hull, which takes its
//! children's hulls through their placements, so that a box turned through
//! many levels grows no larger than what it holds (and the view's fit
//! with it).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use gds::{ElementKind, Library};

use crate::lyp::{Colour, Entry, LayerProperties, Stipple};

/// Why a file has no view: a reference to a structure that it hasn't, or a
/// structure that places itself, which the hierarchy can't be drawn through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// A rectangle's or a structure's extent: its least and its greatest x and
/// y, in database units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Bounds {
    fn point(x: f64, y: f64) -> Self {
        Self {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        }
    }

    fn add(&mut self, x: f64, y: f64) {
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }

    fn union(bounds: &mut Option<Self>, other: Self) {
        match bounds {
            Some(bounds) => {
                bounds.add(other.x0, other.y0);
                bounds.add(other.x1, other.y1);
            }
            None => *bounds = Some(other),
        }
    }
}

/// A layer and datatype that the file draws on, with its properties: its
/// name, its colours, `#rrggbb`, and whether it shows at first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// The first layer and datatype that it draws.
    pub layer: i32,
    pub datatype: i32,
    /// The layers that it draws, each its index in [`Data::sources`]: one,
    /// or those that a `.lyp` entry's wildcard or range selects.
    pub sources: Vec<usize>,
    /// The layer and datatype that its `.lyp` entry names alone, which the
    /// PDK's own overrides ([`show`]) apply to; none for a layer that no
    /// `.lyp` lists.
    pub listed: Option<(i32, i32)>,
    pub name: String,
    pub fill: String,
    pub frame: String,
    pub visible: bool,
    pub stipple: Fill,
    /// The frame's width in pixels, 0 for none.
    pub width: u32,
    /// The frame's line style, its pixels along the line, `*` drawn and `.`
    /// left; empty for a solid line.
    pub dash: String,
    /// Whether its fill and frame combine with what is under them, each
    /// channel's bits ORed, as KLayout draws a transparent layer
    /// (`#8040c0` over `#c08040` drew `#c0c0c0` in its `LayoutView`).
    pub transparent: bool,
    /// Whether each rectangle is crossed corner to corner.
    pub xfill: bool,
    /// How many pixels down its stipple is offset, its `.lyp` entry's place
    /// in KLayout's list, as KLayout offsets it ([`crate::lyp::Entry`]);
    /// 0 for a layer that no `.lyp` lists.
    pub offset: u32,
    /// The index of the group that holds it in [`Data::groups`], where one
    /// does.
    pub group: Option<usize>,
}

/// How a layer's shapes are filled: in a translucent colour, as a layer
/// that no `.lyp` lists is, by a stipple of [`Data::stipples`], or not at
/// all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Translucent,
    Stipple(usize),
    Hollow,
}

/// What one structure draws on one layer, in its own coordinates.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shapes {
    /// The layer's index in [`Data::sources`].
    pub layer: usize,
    /// Rectangles, each its least and its greatest x and y, by their least
    /// y, then x, which the JSON writes each from the one before.
    pub rectangles: Vec<[i32; 4]>,
    /// Other polygons, each its points without the closing one; a path's
    /// outline among them, which may fall between database units.
    pub polygons: Vec<Vec<(f64, f64)>>,
    /// Paths of an absolute width, which no placement's magnification
    /// scales.
    pub absolute: Vec<AbsolutePath>,
}

/// A path of an absolute width, a negative WIDTH in the file: its spine,
/// the offset of its outline from each point for a half width of 1, its
/// half width and how far it goes past its first and its last point (short
/// of it where negative), in the top's database units. The script outlines
/// it at the magnification that it is drawn at, as the offsets scaled by the
/// half width.
#[derive(Debug, Clone, PartialEq)]
pub struct AbsolutePath {
    pub half: f64,
    pub begin: f64,
    pub end: f64,
    pub points: Vec<(f64, f64)>,
    pub offsets: Vec<(f64, f64)>,
}

/// An array's grid: its columns and rows, and the step, a vector, from one
/// column to the next and from one row to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lattice {
    pub columns: u32,
    pub rows: u32,
    pub column_step: (f64, f64),
    pub row_step: (f64, f64),
}

/// A placement of a structure: its index in [`Data::structures`], the
/// matrix `[a, b, c, d, e, f]` that takes its coordinates to its parent's,
/// `(a x + c y + e, b x + d y + f)`, and, for an array, the grid of further
/// placements, each the first moved by whole steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub structure: usize,
    pub matrix: [f64; 6],
    pub lattice: Option<Lattice>,
}

/// Where a label's anchor stands on its string, each of 0, 1 and 2: from
/// the left, the centre and the right; from the top, the middle and the
/// bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub layer: usize,
    pub position: (i32, i32),
    pub text: String,
    pub horizontal: u8,
    pub vertical: u8,
}

/// A structure: its name, its bounds, those of its convex hull, the hull,
/// how far its paths of absolute width reach past them, the layers that it
/// or a structure that it places draws on, ascending, whether it or one
/// that it places has a label, its shapes by layer, its placements and its
/// labels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Structure {
    pub name: String,
    pub bounds: Option<Bounds>,
    pub hull: Vec<(f64, f64)>,
    /// In the top's database units, which no magnification scales.
    pub margin: f64,
    pub layers: Vec<usize>,
    pub labelled: bool,
    pub shapes: Vec<Shapes>,
    pub references: Vec<Placement>,
    pub labels: Vec<Label>,
}

/// The page's data: the size of a database unit in µm, the extent of what
/// the view shows, the file's layers in the order that they are drawn, with
/// the stipples and groups that they name, its structures in the file's order and the indices of those that nothing
/// places, which the view shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Data {
    pub unit: f64,
    pub extent: Option<Bounds>,
    /// The layers and datatypes that the file draws on, in their numbers'
    /// order, which the shapes and the labels name by their index.
    pub sources: Vec<(i32, i32)>,
    /// What the view draws and lists, in the order that it draws them.
    pub layers: Vec<Layer>,
    /// The stipples that the layers fill by, each once.
    pub stipples: Vec<Stipple>,
    /// The names of the `.lyp`'s groups that hold layers.
    pub groups: Vec<String>,
    pub structures: Vec<Structure>,
    pub tops: Vec<usize>,
}

// What the page reads of gds's values, each in one place, so that a change
// of their types changes these alone.

fn layer_of(kind: &ElementKind) -> Option<(i32, i32)> {
    match kind {
        // A node marks an electrical point and draws nothing.
        ElementKind::Node(_) | ElementKind::Reference(_) => None,
        _ => kind
            .layer()
            .map(|(layer, datatype)| (i32::from(layer), i32::from(datatype))),
    }
}

/// The size of a database unit in µm, to 15 significant digits, so that a
/// nanometre is 0.001 and not the product's last bit off it.
fn micrometres_per_unit(library: &Library) -> f64 {
    let unit = library.units.metres_per_database_unit.to_f64() * 1e6;
    if !unit.is_finite() || unit <= 0.0 {
        return unit;
    }
    #[allow(clippy::cast_possible_truncation)]
    let digits = 15 - unit.log10().ceil() as i32;
    let scale = 10f64.powi(digits);
    (unit * scale).round() / scale
}

fn magnification(transform: Option<&gds::Transform>) -> f64 {
    transform
        .and_then(|t| t.magnification)
        .map_or(1.0, gds::Real::to_f64)
}

fn angle(transform: Option<&gds::Transform>) -> f64 {
    transform
        .and_then(|t| t.angle)
        .map_or(0.0, gds::Real::to_f64)
}

fn reflected(transform: Option<&gds::Transform>) -> bool {
    transform.is_some_and(gds::Transform::reflected)
}

/// The page's data of `library`, its layers as `properties` show them where
/// they are given.
///
/// # Errors
///
/// Where a reference names a structure that the file hasn't, or a
/// structure places itself, directly or through others; or where a layer's
/// entry in `properties` names a pattern that they haven't.
pub fn data(library: &Library, properties: Option<&LayerProperties>) -> Result<Data, Error> {
    let indices = library.indices();
    let mut keys = BTreeSet::new();
    for structure in &library.structures {
        for element in &structure.elements {
            if let Some(key) = layer_of(&element.kind) {
                keys.insert(key);
            }
        }
    }
    let sources: Vec<(i32, i32)> = keys.iter().copied().collect();
    let Look {
        layers,
        stipples,
        groups,
    } = look(&sources, properties)?;
    let indices_of_sources: HashMap<(i32, i32), usize> = sources
        .iter()
        .enumerate()
        .map(|(index, &key)| (key, index))
        .collect();
    let layer_index = |key: (i32, i32)| indices_of_sources[&key];

    let mut structures = Vec::with_capacity(library.structures.len());
    for structure in &library.structures {
        let mut shapes: BTreeMap<usize, Shapes> = BTreeMap::new();
        let mut references = Vec::new();
        let mut labels = Vec::new();
        for element in &structure.elements {
            match &element.kind {
                ElementKind::Boundary(gds::Boundary { points, .. })
                | ElementKind::Box(gds::BoxElement { points, .. }) => {
                    let Some(key) = layer_of(&element.kind) else {
                        continue;
                    };
                    let layer = shapes_on(&mut shapes, layer_index(key));
                    match rectangle(points) {
                        Some(rectangle) => layer.rectangles.push(rectangle),
                        None => layer.polygons.push(polygon(points)),
                    }
                }
                ElementKind::Path(path) => {
                    let Some(key) = layer_of(&element.kind) else {
                        continue;
                    };
                    if path.width.unwrap_or(0) < 0 {
                        if let Some(path) = absolute(path) {
                            shapes_on(&mut shapes, layer_index(key)).absolute.push(path);
                        }
                    } else if let Some(outline) = outline(path) {
                        shapes_on(&mut shapes, layer_index(key))
                            .polygons
                            .push(outline);
                    }
                }
                ElementKind::Text(text) => {
                    let Some(key) = layer_of(&element.kind) else {
                        continue;
                    };
                    labels.push(Label {
                        layer: layer_index(key),
                        position: (text.position.x, text.position.y),
                        text: text.string.clone(),
                        horizontal: match text.horizontal() {
                            gds::Horizontal::Left => 0,
                            gds::Horizontal::Centre => 1,
                            gds::Horizontal::Right => 2,
                        },
                        vertical: match text.vertical() {
                            gds::Vertical::Top => 0,
                            gds::Vertical::Middle => 1,
                            gds::Vertical::Bottom => 2,
                        },
                    });
                }
                ElementKind::Reference(reference) => {
                    let Some(&index) = indices.get(reference.structure.as_str()) else {
                        return Err(Error {
                            message: format!(
                                "structure {} places {}, which the file hasn't",
                                structure.name, reference.structure
                            ),
                        });
                    };
                    references.push(placement(index, reference));
                }
                ElementKind::Node(_) => {}
            }
        }
        let mut shapes: Vec<Shapes> = shapes.into_values().collect();
        for layer in &mut shapes {
            layer
                .rectangles
                .sort_unstable_by_key(|&[x0, y0, x1, y1]| (y0, x0, y1, x1));
        }
        structures.push(Structure {
            name: structure.name.clone(),
            bounds: None,
            hull: Vec::new(),
            margin: 0.0,
            layers: Vec::new(),
            labelled: false,
            shapes,
            references,
            labels,
        });
    }

    complete(&mut structures)?;

    let tops: Vec<usize> = library
        .tops()
        .into_iter()
        .filter_map(|top| indices.get(top.name.as_str()).copied())
        .collect();
    let mut extent: Option<Bounds> = None;
    for &top in &tops {
        let top = &structures[top];
        if let Some(bounds) = top.bounds {
            let margin = top.margin;
            Bounds::union(
                &mut extent,
                Bounds {
                    x0: bounds.x0 - margin,
                    y0: bounds.y0 - margin,
                    x1: bounds.x1 + margin,
                    y1: bounds.y1 + margin,
                },
            );
        }
    }
    Ok(Data {
        unit: micrometres_per_unit(library),
        extent,
        sources,
        layers,
        stipples,
        groups,
        structures,
        tops,
    })
}

/// The layers' look: the layers, in the order that they are drawn, with
/// their stipples and groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub layers: Vec<Layer>,
    pub stipples: Vec<Stipple>,
    pub groups: Vec<String>,
}

/// The look of the layers `sources`, which the file draws on, in order:
/// without `properties`, each by its number, in its numbers' order; with
/// them, an entry for each of theirs that selects one or more of them, in
/// their order, which KLayout draws in, the last on top, so that a layer
/// that two entries select draws twice, as KLayout draws it; then each layer
/// that no entry selects, by its number, after them and hidden at first, as
/// KLayout draws none of them once it has loaded a `.lyp` (the render's
/// view).
///
/// # Errors
///
/// Where a layer's entry in `properties` names a stipple or line style that
/// `properties` doesn't hold.
pub fn look(sources: &[(i32, i32)], properties: Option<&LayerProperties>) -> Result<Look, Error> {
    let mut look = Look {
        layers: Vec::with_capacity(sources.len()),
        stipples: Vec::new(),
        groups: Vec::new(),
    };
    let mut selected = vec![false; sources.len()];
    if let Some(properties) = properties {
        for entry in &properties.entries {
            let matched: Vec<usize> = sources
                .iter()
                .enumerate()
                .filter(|&(_, &key)| entry.selection.matches(key))
                .map(|(index, _)| index)
                .collect();
            let Some(&first) = matched.first() else {
                continue;
            };
            for &index in &matched {
                selected[index] = true;
            }
            let layer = listed(sources[first], matched, entry, properties, &mut look)?;
            look.layers.push(layer);
        }
    }
    for (index, &(layer, datatype)) in sources.iter().enumerate() {
        if selected[index] {
            continue;
        }
        let colour = colour(layer, datatype);
        look.layers.push(Layer {
            layer,
            datatype,
            sources: vec![index],
            listed: None,
            name: format!("{layer}/{datatype}"),
            fill: colour.clone(),
            frame: colour,
            visible: properties.is_none(),
            stipple: Fill::Translucent,
            width: 1,
            dash: String::new(),
            transparent: false,
            xfill: false,
            offset: 0,
            group: None,
        });
    }
    Ok(look)
}

/// A layer as its `.lyp` entry shows it, drawing the layers `sources`, the
/// first of which is `(layer, datatype)`: the entry's name or source, its
/// colours brightened as KLayout does, or a colour by its first layer's
/// number where the entry gives none, its stipple and line style resolved.
fn listed(
    (layer, datatype): (i32, i32),
    sources: Vec<usize>,
    entry: &Entry,
    properties: &LayerProperties,
    look: &mut Look,
) -> Result<Layer, Error> {
    let lyp = |error: crate::lyp::Error| Error {
        message: format!("{} in the layer properties: {error}", entry.source),
    };
    let by_number = || {
        let colour = colour(layer, datatype);
        let [r, g, b] =
            [1, 3, 5].map(|start| u8::from_str_radix(&colour[start..start + 2], 16).unwrap_or(0));
        Colour(r, g, b)
    };
    let fill = entry
        .fill
        .unwrap_or_else(by_number)
        .brightened(entry.fill_brightness);
    let frame = entry
        .frame
        .or(entry.fill)
        .unwrap_or_else(by_number)
        .brightened(entry.frame_brightness);
    let stipple = match entry.stipple {
        None => Fill::Stipple(stipple_index(
            look,
            properties
                .stipple(crate::lyp::Reference::BuiltIn(0))
                .map_err(lyp)?,
        )),
        Some(reference) => {
            let stipple = properties.stipple(reference).map_err(lyp)?;
            if stipple.is_hollow() {
                Fill::Hollow
            } else {
                Fill::Stipple(stipple_index(look, stipple))
            }
        }
    };
    let dash = match entry.line_style {
        None => String::new(),
        Some(reference) => {
            let pattern = properties.line_style(reference).map_err(lyp)?;
            if pattern.contains('.') {
                pattern
            } else {
                String::new()
            }
        }
    };
    let group = entry.group.as_ref().map(|name| {
        look.groups
            .iter()
            .position(|group| group == name)
            .unwrap_or_else(|| {
                look.groups.push(name.clone());
                look.groups.len() - 1
            })
    });
    let name = entry.name.clone().unwrap_or_else(|| {
        entry
            .source
            .split('@')
            .next()
            .unwrap_or(&entry.source)
            .trim()
            .to_owned()
    });
    Ok(Layer {
        layer,
        datatype,
        sources,
        listed: entry.selection.exact(),
        name,
        fill: fill.hex(),
        frame: frame.hex(),
        visible: entry.visible,
        stipple,
        width: entry.width.unwrap_or(1),
        dash,
        transparent: entry.transparent,
        xfill: entry.xfill,
        offset: entry.place,
        group,
    })
}

/// The index of `stipple` in the look's stipples, added where it isn't yet.
fn stipple_index(look: &mut Look, stipple: Stipple) -> usize {
    look.stipples
        .iter()
        .position(|known| *known == stipple)
        .unwrap_or_else(|| {
            look.stipples.push(stipple);
            look.stipples.len() - 1
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Open,
    Done,
}

/// Completes every structure's hull, bounds, margin and layers from its own
/// shapes and those of the structures that it places, completing those
/// first, through a stack of its own, so that no depth of the hierarchy
/// overflows the program's.
fn complete(structures: &mut [Structure]) -> Result<(), Error> {
    let mut state = vec![Visit::New; structures.len()];
    for root in 0..structures.len() {
        if state[root] == Visit::Done {
            continue;
        }
        // Each entry a structure and whether its children are complete.
        let mut stack = vec![(root, false)];
        while let Some((index, children_done)) = stack.pop() {
            if children_done {
                complete_one(structures, index);
                state[index] = Visit::Done;
                continue;
            }
            match state[index] {
                Visit::Done => continue,
                Visit::Open => {
                    return Err(Error {
                        message: format!("structure {} places itself", structures[index].name),
                    });
                }
                Visit::New => state[index] = Visit::Open,
            }
            stack.push((index, true));
            for placement in &structures[index].references {
                match state[placement.structure] {
                    Visit::Done => {}
                    Visit::Open => {
                        return Err(Error {
                            message: format!(
                                "structure {} places itself",
                                structures[placement.structure].name
                            ),
                        });
                    }
                    Visit::New => stack.push((placement.structure, false)),
                }
            }
        }
    }
    Ok(())
}

/// Completes structure `index` from its own shapes and its children's
/// hulls, margins and layers, which are complete.
fn complete_one(structures: &mut [Structure], index: usize) {
    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut margin: f64 = 0.0;
    let mut layers = BTreeSet::new();
    let structure = &structures[index];
    let mut labelled = !structure.labels.is_empty();
    for shapes in &structure.shapes {
        layers.insert(shapes.layer);
        for &[x0, y0, x1, y1] in &shapes.rectangles {
            let (x0, y0, x1, y1) = (f64::from(x0), f64::from(y0), f64::from(x1), f64::from(y1));
            points.extend([(x0, y0), (x1, y0), (x0, y1), (x1, y1)]);
        }
        for polygon in &shapes.polygons {
            points.extend(polygon.iter().copied());
        }
        for path in &shapes.absolute {
            points.extend(path.points.iter().copied());
            let reach = path
                .offsets
                .iter()
                .map(|&(x, y)| x.hypot(y))
                .fold(0.0, f64::max)
                * path.half
                + path.begin.abs().max(path.end.abs());
            margin = margin.max(reach);
        }
    }
    // A label's position too, as KLayout's bounds hold it, so that a
    // structure of labels alone isn't culled.
    for label in &structure.labels {
        let (x, y) = label.position;
        points.push((f64::from(x), f64::from(y)));
    }
    for placement in &structure.references {
        let child = &structures[placement.structure];
        layers.extend(child.layers.iter().copied());
        labelled |= child.labelled;
        margin = margin.max(child.margin);
        for matrix in corner_matrices(placement) {
            points.extend(child.hull.iter().map(|&(x, y)| apply(&matrix, x, y)));
        }
    }
    let hull = convex_hull(points);
    let mut bounds = None;
    for &(x, y) in &hull {
        Bounds::union(&mut bounds, Bounds::point(x, y));
    }
    let structure = &mut structures[index];
    structure.hull = hull;
    structure.bounds = bounds;
    structure.margin = margin;
    structure.layers = layers.into_iter().collect();
    structure.labelled = labelled;
}

/// The convex hull of `points`, counterclockwise from its least point, by
/// Andrew's monotone chain; a point or a segment where they span no area.
fn convex_hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut hull: Vec<(f64, f64)> = Vec::with_capacity(points.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &(f64, f64)>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for &point in ordered {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0
            {
                hull.pop();
            }
            hull.push(point);
        }
        // Each chain's last point is the other's first.
        hull.pop();
    }
    hull
}

/// The matrices of a placement's corners, its first placement's and, for an
/// array, those of its last column, its last row and both: as the grid is
/// convex, their bounds hold every placement's.
fn corner_matrices(placement: &Placement) -> Vec<[f64; 6]> {
    let matrix = placement.matrix;
    let Some(lattice) = placement.lattice else {
        return vec![matrix];
    };
    let columns = f64::from(lattice.columns.max(1) - 1);
    let rows = f64::from(lattice.rows.max(1) - 1);
    let moved = |i: f64, j: f64| {
        let mut moved = matrix;
        moved[4] += i * lattice.column_step.0 + j * lattice.row_step.0;
        moved[5] += i * lattice.column_step.1 + j * lattice.row_step.1;
        moved
    };
    vec![
        moved(0.0, 0.0),
        moved(columns, 0.0),
        moved(0.0, rows),
        moved(columns, rows),
    ]
}

fn apply(matrix: &[f64; 6], x: f64, y: f64) -> (f64, f64) {
    let [a, b, c, d, e, f] = *matrix;
    (a * x + c * y + e, b * x + d * y + f)
}

/// A reference's placement: its reflection about the x axis, then its
/// magnification, then its rotation, then its origin, as GDS orders them.
/// A quarter turn's cosine and sine are exact, so that a turned rectangle
/// stays a rectangle to the script. A magnification or an angle marked
/// absolute is composed as any other, as most viewers do.
fn placement(structure: usize, reference: &gds::Reference) -> Placement {
    let transform = reference.transform.as_ref();
    let magnification = magnification(transform);
    let angle = angle(transform);
    let quarters = angle / 90.0;
    let (cos, sin) = if quarters.fract() == 0.0 {
        // A whole number of quarter turns, which an f64 holds exactly.
        #[allow(clippy::cast_possible_truncation)]
        match (quarters as i64).rem_euclid(4) {
            0 => (1.0, 0.0),
            1 => (0.0, 1.0),
            2 => (-1.0, 0.0),
            _ => (0.0, -1.0),
        }
    } else {
        let radians = angle.to_radians();
        (radians.cos(), radians.sin())
    };
    let (a, b) = (cos * magnification, sin * magnification);
    let (c, d) = if reflected(transform) {
        (sin * magnification, -cos * magnification)
    } else {
        (-sin * magnification, cos * magnification)
    };
    // Adding zero turns a negative zero into zero, which the data writes
    // as 0.
    let matrix = [
        a + 0.0,
        b + 0.0,
        c + 0.0,
        d + 0.0,
        f64::from(reference.origin.x),
        f64::from(reference.origin.y),
    ];
    let lattice = reference.array.and_then(|array| {
        let (column_step, row_step) = reference.pitches()?;
        Some(Lattice {
            columns: u32::try_from(array.columns).unwrap_or(0),
            rows: u32::try_from(array.rows).unwrap_or(0),
            column_step,
            row_step,
        })
    });
    Placement {
        structure,
        matrix,
        lattice,
    }
}

/// The shapes of `layer` among `shapes`, added where it has none yet.
fn shapes_on(shapes: &mut BTreeMap<usize, Shapes>, layer: usize) -> &mut Shapes {
    shapes.entry(layer).or_insert_with(|| Shapes {
        layer,
        ..Shapes::default()
    })
}

/// A closed polygon's rectangle, where it is one: four corners, each edge
/// along an axis.
fn rectangle(points: &[gds::Point]) -> Option<[i32; 4]> {
    let corners = match points {
        [first, rest @ ..] if rest.last() == Some(first) => &points[..points.len() - 1],
        _ => points,
    };
    if corners.len() != 4 {
        return None;
    }
    for (index, point) in corners.iter().enumerate() {
        let next = corners[(index + 1) % 4];
        if (point.x == next.x) == (point.y == next.y) {
            return None;
        }
    }
    let x0 = corners.iter().map(|point| point.x).min()?;
    let x1 = corners.iter().map(|point| point.x).max()?;
    let y0 = corners.iter().map(|point| point.y).min()?;
    let y1 = corners.iter().map(|point| point.y).max()?;
    Some([x0, y0, x1, y1])
}

/// A closed polygon's points, without the closing one.
fn polygon(points: &[gds::Point]) -> Vec<(f64, f64)> {
    let open = match points {
        [first, rest @ ..] if rest.last() == Some(first) => &points[..points.len() - 1],
        _ => points,
    };
    open.iter()
        .map(|point| (f64::from(point.x), f64::from(point.y)))
        .collect()
}

/// A point, or a vector, in database units.
type Xy = (f64, f64);

/// A path's points without repeats, and the offset of its outline from
/// each for a half width of 1, its corners mitred; none for a path of one
/// point, or of none.
fn spine(path: &gds::Path) -> Option<(Vec<Xy>, Vec<Xy>)> {
    let mut points: Vec<(f64, f64)> = Vec::with_capacity(path.points.len());
    for point in &path.points {
        let point = (f64::from(point.x), f64::from(point.y));
        if points.last() != Some(&point) {
            points.push(point);
        }
    }
    if points.len() < 2 {
        return None;
    }
    let last = points.len() - 1;
    let mut offsets = Vec::with_capacity(points.len());
    for index in 0..=last {
        // The segments before and after the point; an end point's one
        // segment is both.
        let before = direction(points[index.max(1) - 1], points[index.max(1)]);
        let after = direction(points[index.min(last - 1)], points[index.min(last - 1) + 1]);
        let normal_before = (-before.1, before.0);
        let normal_after = (-after.1, after.0);
        let dot = normal_before.0 * normal_after.0 + normal_before.1 * normal_after.1;
        offsets.push(if 1.0 + dot < 1e-9 {
            normal_after
        } else {
            (
                (normal_before.0 + normal_after.0) / (1.0 + dot),
                (normal_before.1 + normal_after.1) / (1.0 + dot),
            )
        });
    }
    Some((points, offsets))
}

/// The unit vector from `from` to `to`.
fn direction(from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    (dx / length, dy / length)
}

/// How far a path goes past its first and its last point, for a half width
/// `half`, as its path type says, a negative extension short of it. A round end (path type 1) is drawn as far
/// past its end point as a half width, square.
fn extensions(path: &gds::Path, half: f64) -> (f64, f64) {
    match path.path_type.unwrap_or(0) {
        1 | 2 => (half, half),
        // Signed: a negative extension draws the end short of its point.
        4 => (
            f64::from(path.begin_extension.unwrap_or(0)),
            f64::from(path.end_extension.unwrap_or(0)),
        ),
        _ => (0.0, 0.0),
    }
}

/// A path's outline: the polygon that its width covers along its points,
/// its corners mitred and its ends past its end points as its path type
/// says. A path of one point, or of none, has no outline; one of no width
/// has an outline of no area, which the view draws as a line.
fn outline(path: &gds::Path) -> Option<Vec<(f64, f64)>> {
    let (mut points, offsets) = spine(path)?;
    let half = f64::from(path.width.unwrap_or(0)) / 2.0;
    let (begin, end) = extensions(path, half);
    let last = points.len() - 1;
    let first = direction(points[0], points[1]);
    let final_ = direction(points[last - 1], points[last]);
    points[0] = (points[0].0 - first.0 * begin, points[0].1 - first.1 * begin);
    points[last] = (
        points[last].0 + final_.0 * end,
        points[last].1 + final_.1 * end,
    );
    let mut left = Vec::with_capacity(points.len() * 2);
    let mut right = Vec::with_capacity(points.len());
    for (&(x, y), &(u, v)) in points.iter().zip(&offsets) {
        left.push((x + u * half + 0.0, y + v * half + 0.0));
        right.push((x - u * half + 0.0, y - v * half + 0.0));
    }
    right.reverse();
    left.extend(right);
    Some(left)
}

/// A path of absolute width as the script outlines it: its spine, its
/// offsets, and its half width and extensions, which no magnification
/// scales.
fn absolute(path: &gds::Path) -> Option<AbsolutePath> {
    let (points, offsets) = spine(path)?;
    let half = f64::from(path.width.unwrap_or(0)).abs() / 2.0;
    let (begin, end) = extensions(path, half);
    Some(AbsolutePath {
        half,
        begin,
        end,
        points,
        offsets,
    })
}

/// A layer's colour by its number, `#rrggbb`: hues a golden angle apart for
/// successive layers, lighter for each datatype of a layer, so that
/// neighbouring layers differ.
fn colour(layer: i32, datatype: i32) -> String {
    let hue = (f64::from(layer) * 137.508).rem_euclid(360.0);
    let lightness = 0.40 + f64::from(datatype.rem_euclid(3)) * 0.12;
    let saturation = 0.70;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue / 60.0;
    let x = chroma * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = |value: f64| ((value + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

/// Starts the entries of the `.lyp` that name a layer of `shown` alone
/// shown, and then those of `hidden` hidden, whatever their look says, as
/// the render's PDK shows its pin layers and then hides its fill's marks,
/// which win where a layer is both. A layer that no `.lyp` lists stays as it
/// is, as the render changes only the entries that the `.lyp` has.
pub fn show(data: &mut Data, shown: &BTreeSet<(i32, i32)>, hidden: &BTreeSet<(i32, i32)>) {
    show_layers(&mut data.layers, shown, hidden);
}

/// Applies the pin/fill-mark visibility overrides of [`show`] directly to a
/// slice of [`Layer`]s (such as [`Look::layers`]).
pub fn show_layers(
    layers: &mut [Layer],
    shown: &BTreeSet<(i32, i32)>,
    hidden: &BTreeSet<(i32, i32)>,
) {
    for layer in layers {
        let Some(key) = layer.listed else {
            continue;
        };
        if shown.contains(&key) {
            layer.visible = true;
        }
        // Last, as the render hides them after it shows the pins.
        if hidden.contains(&key) {
            layer.visible = false;
        }
    }
}

#[cfg(test)]
#[path = "data_tests.rs"]
mod tests;
