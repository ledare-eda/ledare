// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A layout's cells as a GDS file, from the cells' `Library` message
//! (cell.proto), as ledare/layout/gds.py wrote them through gdstk, the same
//! records in the same order, each number as gdstk made it, but the unions
//! of relaxed strips, whose polygons are the crate `outlines`', which
//! cover what gdstk's covered, in a form of their own. It reads of each
//! cell its name, its shapes (layer, net, rectangle and whether a relaxed
//! strip), its placements and its pins, whether it is a subcell's, and of
//! the PDK each layer's GDS layers ([`Rules`]).
//!
//! The cells drawn elsewhere (`external_gds`) are read from their GDS by
//! the crate `gds` and written as gdstk held them, with the cells that
//! they place, what they hold as gdstk's but not its bytes (the module
//! `externals`).
//!
//! The file, as gdstk wrote it:
//! - the library's header: GDS version 600, written at
//!   ledare/layout/gds.py's fixed time, 2000-01-01, named "library", in
//!   units of 1 nm, as 0.001 µm and 1e-9 m;
//! - the cells drawn elsewhere, with the cells that they place, first, as
//!   the module `externals` gives them;
//! - then each of Ledare's cells after the cells that it places, from the
//!   top, depth first, in the order placed, each once;
//! - in a cell, its polygons, then its labels, then its references, each
//!   in the order made: each shape a rectangle, from its lower left corner
//!   counterclockwise, closed, but that the shapes of a net on a layer
//!   that has a relaxed strip are their union, where the first of them
//!   stood, a polygon of each region that they cover (`outlines::union`),
//!   one of more than the caller's most points cut into pieces
//!   (`outlines::fractured`), as gdstk cut one of more than 199;
//!   each pin its rectangle on the layer's pin layer and its
//!   net's label at its centre, rounded down, on its label layer; each
//!   other net on metal a label at the centre, snapped down to the grid,
//!   of its lowest-left shape on its lowest metal, and each other net
//!   without metal but on diffusion one at a grid point strictly inside
//!   the first of its diffusion's shapes, lowest-left first, shrunk to the
//!   grid, and off the cell's poly (`on_diffusion`), each on its shape's
//!   drawing layer, with GDS property 1, "net", sorted by net, and a net
//!   on neither, as one of poly or a well alone, none; each placement a
//!   reference with property 61, its instance's name.
//!
//! A coordinate is gdstk's of the micrometres that the Python gave it, a
//! length in nm divided by 1000 as Python's `/` divides it, times 1000 as
//! gdstk scales it, rounded half away from zero and held in 32 bits as C
//! converts it; an angle is the radians that the Python gave gdstk turned
//! back into degrees, as gdstk turned them.

use cell_rust_proto::ledare::{Cell, Library, Rect, cell};
use gds::{
    Boundary, Element, ElementKind, Point, Property, Real, Reference, Structure, Text, Transform,
    Units,
};
use python_format::true_divide;
use std::collections::{HashMap, HashSet};

#[path = "cell_gds_externals.rs"]
mod externals;

/// gdstk's user unit, 1 µm, and its database unit, 1 nm, in metres, as
/// ledare/layout/gds.py's `UNIT` and `PRECISION`.
const UNIT: f64 = 1e-6;
const PRECISION: f64 = 1e-9;

/// ledare/layout/gds.py's `TIMESTAMP`, 2000-01-01, as GDS dates: the
/// years since 1900, the month, the day, the hour, the minute and the
/// second, of the modification and of the access.
const DATES: [i16; 12] = [100, 1, 1, 0, 0, 0, 100, 1, 1, 0, 0, 0];

/// The GDS property of a net's label, and its value, and the property of a
/// reference that holds its instance's name, ledare/layout/names.py's
/// `NET_LABEL_PROPERTY`, `NET_LABEL` and `INSTANCE_NAME_PROPERTY`.
const NET_LABEL_PROPERTY: i16 = 1;
const NET_LABEL: &str = "net";
const INSTANCE_NAME_PROPERTY: i16 = 61;

/// A label's anchor at its centre, gdstk's "o": PRESENTATION 5.
const CENTRED: u16 = 5;

/// A layer's GDS layers, each its layer and datatype: the drawing's, which
/// is (0, 0) where the PDK gives none, as a message's unset field reads,
/// and the pins' and the labels', where the PDK gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub drawing: (u16, u16),
    pub pin: Option<(u16, u16)>,
    pub label: Option<(u16, u16)>,
}

/// What the file needs of the PDK's layout rules, the caller's `Tech`, its
/// refusals the caller's `Error`.
pub trait Rules {
    type Error;

    /// The PDK's name, as a refusal names it.
    fn name(&self) -> &str;

    /// Layer `name`'s GDS layers; the caller's refusal of a layer that the
    /// PDK doesn't have.
    fn layer(&self, name: &str) -> Result<Layer, Self::Error>;

    /// Where `name` is among the PDK's metals, from the lowest; none for a
    /// layer that isn't one.
    fn metal(&self, name: &str) -> Option<usize>;

    /// `value` rounded down to the PDK's grid.
    fn snap_down(&self, value: i64) -> Result<i64, Self::Error>;
}

/// The most vertices that a polygon of a layout's GDS is written with,
/// gdstk's limit: the classic format's 200 points, its first repeated. A
/// union of more is cut into pieces of at most as many, and a cell drawn
/// elsewhere with a polygon of more refused, as gds.py's `FRACTURED` asks;
/// ledare.layout._core's `gds_file` and the drawing program write with it.
pub const FRACTURED: usize = 199;

/// A PDK's layout rules as the file asks them, their refusals the rules'
/// own: the drawing program's, and ledare.layout._core's `gds_file`'s,
/// which raises them as the Python's `Tech` raised them.
impl Rules for tech::Tech {
    type Error = tech::Error;

    fn name(&self) -> &str {
        tech::Tech::name(self)
    }

    fn layer(&self, name: &str) -> Result<Layer, tech::Error> {
        let layer = tech::Tech::layer(self, name)?;
        // gdstk's 16 bits of the descriptor's int.
        let pair = |gds: &pdk_rust_proto::ledare::GdsLayer| (gds.layer as u16, gds.datatype as u16);
        Ok(Layer {
            drawing: layer.gds.as_option().map_or((0, 0), pair),
            pin: layer.pin.as_option().map(pair),
            label: layer.label.as_option().map(pair),
        })
    }

    fn metal(&self, name: &str) -> Option<usize> {
        self.pdk()
            .layout
            .metals
            .iter()
            .position(|metal| metal == name)
    }

    fn snap_down(&self, value: i64) -> Result<i64, tech::Error> {
        tech::Tech::snap_down(self, value)
    }
}

/// Why the cells have no file: the caller's error, of its rules; or a
/// refusal in ledare/layout/gds.py's words, which it raised a ValueError
/// of, or of cells or bytes that it was never given, which its own code
/// makes none of, or of a cell drawn elsewhere that gdstk wrote though no
/// file should hold it (the module `externals`).
#[derive(Debug)]
pub enum Refusal<E> {
    Raised(E),
    Value(String),
    /// A coordinate past the 32 bits that a GDS coordinate holds, in nm,
    /// in words that name the cell, what stands there and the coordinate:
    /// gdstk wrote its low 32 bits, elsewhere (decisions/layout_library.md,
    /// "GDS files are written in 1 nm units, ...").
    Overflow(String),
}

/// The cells' `Library` of `library`, its bytes, as the crate `cell_tree`
/// reads one: to protobuf's depth (`build_decode::DEPTH`), with no bound of buffa's own
/// on unknown fields or on the elements that it makes, which protobuf
/// hasn't, so that a library of any size that a layout writes is read,
/// where buffa's defaults refuse one of more than 32 MiB of elements, some
/// 200,000 shapes, or of more than 1,000,000 unknown fields.
///
/// # Errors
///
/// buffa's, of bytes that aren't a `Library` that it reads.
pub fn read(library: &[u8]) -> Result<Library, buffa::DecodeError> {
    build_decode::decode(library)
}

/// The GDS file of `library`'s cells, as ledare/layout/gds.py wrote it.
/// The cells drawn elsewhere, with the cells that they place, are read
/// after the library's subcells are refused and before any of Ledare's
/// cells is. A union of more than `most` vertices is cut into pieces of at
/// most `most` (`outlines::fractured`), as a GDS of the classic format
/// holds, and a cell drawn elsewhere with a polygon of more is refused;
/// `most` 0 for none cut nor refused.
///
/// # Errors
///
/// As ledare/layout/gds.py raised them, in its order: a subcell's cell,
/// which no GDS holds; a cell drawn elsewhere, as the module `externals`
/// refuses it; a layer that the PDK doesn't have, a pin on a layer without
/// pin layers, in the order that its `make` read the cells, depth first
/// from the top; a net without metal none of whose diffusion's rectangles
/// has a place for its label (`on_diffusion`), Ledare's own.
/// And of what its callers never give: a placement of a cell that the
/// library doesn't hold, or of a turn that isn't a quarter's, a cell of no
/// body.
pub fn write<R: Rules>(
    library: &Library,
    rules: &R,
    most: usize,
) -> Result<Vec<u8>, Refusal<R::Error>> {
    let cells: HashMap<&str, &Cell> = library.cells.iter().map(|c| (c.name.as_str(), c)).collect();
    // A subcell's cell is a cut of its placer's block, which its placer
    // flattens; no GDS holds it, alone or placed (stick_format.md,
    // "Subcells").
    let mut subcells: Vec<&str> = library
        .cells
        .iter()
        .filter(|c| matches!(&c.body, Some(cell::Body::Geometry(g)) if g.subcell))
        .map(|c| c.name.as_str())
        .collect();
    if !subcells.is_empty() {
        subcells.sort_unstable();
        return Err(Refusal::Value(format!(
            "{}: the subcell's cell {}, a cut of its block, which no GDS holds: its placer \
             flattens it",
            library.top,
            subcells.join(", ")
        )));
    }
    // The cells drawn elsewhere first, before Ledare's.
    let mut structures: Vec<Structure> = externals::structures(library, most)?;
    let mut writer = Writer {
        cells: &cells,
        rules,
        made: HashSet::new(),
        groups: Vec::new(),
        structures: Vec::new(),
    };
    writer.make(&library.top)?;
    let Writer {
        groups,
        structures: made,
        ..
    } = writer;
    for cell in made {
        let mut elements = Vec::with_capacity(cell.elements.len());
        for out in cell.elements {
            match out {
                Out::Element(element) => elements.push(element),
                Out::Union(index) => {
                    let (layer, datatype) = groups[index].layer;
                    for outline in outlines::fractured(&groups[index].rects, most) {
                        let first = outline[0];
                        // Each coordinate a corner's of the union's
                        // rectangles, each checked with its shape.
                        let held = |nm: i64| coordinate(nm).expect("a shape's coordinate, checked");
                        let points = outline
                            .into_iter()
                            .chain([first])
                            .map(|(x, y)| Point {
                                x: held(x),
                                y: held(y),
                            })
                            .collect();
                        elements.push(element(ElementKind::Boundary(Boundary {
                            layer,
                            datatype,
                            points,
                        })));
                    }
                }
            }
        }
        structures.push(Structure {
            name: cell.name,
            dates: DATES,
            class: None,
            elements,
        });
    }
    let file = gds::Library {
        version: 600,
        dates: DATES,
        name: "library".to_owned(),
        options: Vec::new(),
        units: units(),
        structures,
    };
    file.write()
        .map_err(|error| Refusal::Value(error.to_string()))
}

/// The library's units, as gdstk writes them: the database unit in user
/// units, then in metres.
fn units() -> Units {
    let real = |value: f64| Real::from_f64(value).expect("a GDS real holds a unit");
    Units {
        user_units_per_database_unit: real(PRECISION / UNIT),
        metres_per_database_unit: real(PRECISION),
    }
}

/// An element without the records that gdstk writes of none of Ledare's.
fn element(kind: ElementKind) -> Element {
    Element {
        kind,
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

/// A length in nm as gdstk writes it: Python's micrometres of it, `nm /
/// 1000`, times gdstk's scale, `unit / precision`, rounded half away from
/// zero as C's `llround` rounds; none where that is past the 32 bits that
/// a GDS coordinate holds, of which gdstk wrote the low 32. The scale is
/// just short of 1000, so the product is within 64 bits for every length,
/// and Rust's `as` is `llround`'s.
fn coordinate(nm: i64) -> Option<i32> {
    let scaled = (true_divide(nm, 1000) * (UNIT / PRECISION)).round();
    i32::try_from(scaled as i64).ok()
}

/// The point (x, y) of `what`, in cell `cell`, refused where a coordinate
/// is past 32 bits; `what` is asked only then.
fn point<E>(cell: &str, what: impl Fn() -> String, x: i64, y: i64) -> Result<Point, Refusal<E>> {
    let at = |nm: i64| {
        coordinate(nm).ok_or_else(|| {
            Refusal::Overflow(format!(
                "{cell}: {} at {nm} nm, past the 32 bits that a GDS coordinate holds",
                what()
            ))
        })
    };
    Ok(Point {
        x: at(x)?,
        y: at(y)?,
    })
}

/// gdstk's rectangle from (x0, y0) to (x1, y1): its four corners from the
/// first counterclockwise, as gdstk.rectangle makes them, closed; refused
/// as `point` refuses a corner.
fn rectangle<E>(cell: &str, what: impl Fn() -> String, r: &Rect) -> Result<Vec<Point>, Refusal<E>> {
    let (low, high) = (
        point(cell, &what, r.x0, r.y0)?,
        point(cell, &what, r.x1, r.y1)?,
    );
    Ok(vec![
        low,
        Point {
            x: high.x,
            y: low.y,
        },
        high,
        Point {
            x: low.x,
            y: high.y,
        },
        low,
    ])
}

/// The centre's coordinate, rounded down, as `Rect`'s `cx` and `cy`
/// give it, exactly at either end of 64 bits.
fn middle(low: i64, high: i64) -> i64 {
    // At most 2^63 from either, so within 64 bits.
    (i128::from(low) + i128::from(high)).div_euclid(2) as i64
}

/// A union of relaxed strips: its rectangles, each its x0, y0, x1 and y1
/// in nm, in the cell's order, and the GDS layer that it is written on.
struct Union {
    rects: Vec<[i64; 4]>,
    layer: (u16, u16),
}

/// An element of a cell as written, or the place of a union, by its index.
enum Out {
    Element(Element),
    Union(usize),
}

/// A cell made, its elements in the order written.
struct Made {
    name: String,
    elements: Vec<Out>,
}

struct Writer<'a, R: Rules> {
    cells: &'a HashMap<&'a str, &'a Cell>,
    rules: &'a R,
    /// The cells met, as gds.py's `made` held them before they were made.
    made: HashSet<&'a str>,
    groups: Vec<Union>,
    structures: Vec<Made>,
}

/// A cell being made, as gds.py's `make` held it while it made the cells
/// that it places: its elements so far, and the placement that it is at,
/// whose cell is being made where `entered`.
struct Frame<'a> {
    name: &'a str,
    geometry: &'a cell_rust_proto::ledare::Geometry,
    polygons: Vec<Out>,
    labels: Vec<Element>,
    references: Vec<Element>,
    next: usize,
    entered: bool,
}

impl<'a, R: Rules> Writer<'a, R> {
    /// gds.py's `make`, of `top`: each cell after the cells that it places,
    /// once, from the top, depth first, in the order placed; a cell drawn
    /// elsewhere is the caller's. A stack of the cells being made, not a
    /// call for each, so that a hierarchy of any depth is made, which
    /// gds.py's recursion refused past Python's limit.
    fn make(&mut self, top: &str) -> Result<(), Refusal<R::Error>> {
        let mut stack: Vec<Frame<'a>> = Vec::new();
        stack.extend(self.open(top)?);
        while let Some(frame) = stack.last_mut() {
            let geometry = frame.geometry;
            let Some(placement) = geometry.placements.get(frame.next) else {
                let Frame {
                    name,
                    mut polygons,
                    labels,
                    references,
                    ..
                } = stack.pop().expect("a cell being made");
                polygons.extend(labels.into_iter().map(Out::Element));
                polygons.extend(references.into_iter().map(Out::Element));
                self.structures.push(Made {
                    name: name.to_owned(),
                    elements: polygons,
                });
                continue;
            };
            if !frame.entered {
                frame.entered = true;
                stack.extend(self.open(&placement.cell)?);
                continue;
            }
            frame.entered = false;
            frame.next += 1;
            let name = frame.name;
            if !matches!(placement.rotation, 0 | 90 | 180 | 270) {
                return Err(Refusal::Value(format!(
                    "rotation must be a multiple of 90, not {}",
                    placement.rotation
                )));
            }
            let transform = (placement.rotation != 0 || placement.mirror).then(|| Transform {
                flags: if placement.mirror {
                    Transform::REFLECTED
                } else {
                    0
                },
                magnification: None,
                angle: (placement.rotation != 0).then(|| angle(placement.rotation)),
            });
            let mut reference = element(ElementKind::Reference(Reference {
                structure: placement.cell.clone(),
                transform,
                origin: point(
                    name,
                    || format!("instance {} of {}", placement.name, placement.cell),
                    placement.x,
                    placement.y,
                )?,
                array: None,
            }));
            reference.properties.push(Property {
                attribute: INSTANCE_NAME_PROPERTY,
                value: placement.name.clone(),
            });
            frame.references.push(reference);
        }
        Ok(())
    }

    /// `name`'s cell begun: its shapes, pins and labels, as gds.py's `make`
    /// wrote them before the cells that it places; none for a cell met
    /// before, or drawn elsewhere.
    fn open(&mut self, name: &str) -> Result<Option<Frame<'a>>, Refusal<R::Error>> {
        let Some(&cell) = self.cells.get(name) else {
            return Err(Refusal::Value(format!("the library holds no cell {name}")));
        };
        if !self.made.insert(cell.name.as_str()) {
            return Ok(None);
        }
        let geometry = match &cell.body {
            Some(cell::Body::Geometry(geometry)) => &**geometry,
            Some(cell::Body::ExternalGds(_)) => return Ok(None),
            None => {
                return Err(Refusal::Value(format!(
                    "cell {} has neither geometry nor a GDS",
                    cell.name
                )));
            }
        };
        let rules = self.rules;
        let raised = Refusal::Raised;
        let mut polygons: Vec<Out> = Vec::new();
        let mut labels: Vec<Element> = Vec::new();
        // The nets on a layer, a metal or poly, that G13 added a relaxed
        // strip to, each written as the union of its shapes there, where
        // its first shape stood.
        let mut united: HashMap<(&str, &str), Option<usize>> = HashMap::new();
        for shape in &geometry.shapes {
            if shape.relaxed_strip && (rules.metal(&shape.layer).is_some() || shape.layer == POLY) {
                united.insert((shape.layer.as_str(), shape.net.as_str()), None);
            }
        }
        let name = cell.name.as_str();
        for shape in &geometry.shapes {
            let layer = rules.layer(&shape.layer).map_err(raised)?.drawing;
            let rect = shape.rect.as_option().cloned().unwrap_or_default();
            let what = || format!("a shape on {}", shape.layer);
            let points = rectangle(name, what, &rect)?;
            match united.get_mut(&(shape.layer.as_str(), shape.net.as_str())) {
                Some(Some(index)) => self.groups[*index].rects.push(corners(&rect)),
                Some(slot @ None) => {
                    *slot = Some(self.groups.len());
                    polygons.push(Out::Union(self.groups.len()));
                    self.groups.push(Union {
                        rects: vec![corners(&rect)],
                        layer,
                    });
                }
                None => polygons.push(Out::Element(element(ElementKind::Boundary(Boundary {
                    layer: layer.0,
                    datatype: layer.1,
                    points,
                })))),
            }
        }
        for pin in &geometry.pins {
            let layer = rules.layer(&pin.layer).map_err(raised)?;
            let (Some(pins), Some(label)) = (layer.pin, layer.label) else {
                return Err(Refusal::Value(format!(
                    "{} has no pin layers for {}",
                    rules.name(),
                    pin.layer
                )));
            };
            let rect = pin.rect.as_option().cloned().unwrap_or_default();
            let what = || format!("pin {} on {}", pin.net, pin.layer);
            polygons.push(Out::Element(element(ElementKind::Boundary(Boundary {
                layer: pins.0,
                datatype: pins.1,
                points: rectangle(name, what, &rect)?,
            }))));
            let centre = point(
                name,
                what,
                middle(rect.x0, rect.x1),
                middle(rect.y0, rect.y1),
            )?;
            labels.push(element(ElementKind::Text(text(
                label,
                centre,
                pin.net.clone(),
            ))));
        }
        // The cell's poly, which a diffusion's label keeps off, read where a
        // net without metal has one.
        let mut poly: Option<Vec<Rect>> = None;
        for (net, on) in labelled(geometry, rules) {
            let (shape, x, y) = match on {
                Labelled::Metal(shape) => {
                    let rect = shape.rect.as_option().cloned().unwrap_or_default();
                    let x = rules.snap_down(middle(rect.x0, rect.x1)).map_err(raised)?;
                    let y = rules.snap_down(middle(rect.y0, rect.y1)).map_err(raised)?;
                    (shape, x, y)
                }
                Labelled::Diffusion(shapes) => {
                    let poly = poly.get_or_insert_with(|| {
                        (geometry.shapes.iter())
                            .filter(|s| s.layer == POLY)
                            .map(|s| bounds(&s.rect.as_option().cloned().unwrap_or_default()))
                            .collect()
                    });
                    on_diffusion(&shapes, poly, rules)
                        .map_err(raised)?
                        .ok_or_else(|| {
                            Refusal::Value(format!(
                                "{name}: net {net} has no metal, so its label goes on its \
                                 diffusion, but no rectangle of it, shrunk to the grid, holds a \
                                 grid point at its centre strictly inside it and off the cell's \
                                 poly: draw the diffusion with a rectangle on the grid at least \
                                 two grid steps wide and tall, off the gates"
                            ))
                        })?
                }
            };
            let layer = rules.layer(&shape.layer).map_err(raised)?.drawing;
            let what = || format!("net {net}'s label on {}", shape.layer);
            let at = point(name, what, x, y)?;
            let mut label = element(ElementKind::Text(text(layer, at, net.to_owned())));
            label.properties.push(Property {
                attribute: NET_LABEL_PROPERTY,
                value: NET_LABEL.to_owned(),
            });
            labels.push(label);
        }
        Ok(Some(Frame {
            name,
            geometry,
            polygons,
            labels,
            references: Vec::new(),
            next: 0,
            entered: false,
        }))
    }
}

fn corners(r: &Rect) -> [i64; 4] {
    [r.x0, r.y0, r.x1, r.y1]
}

/// A label of `string` at `position`, anchored at its centre, as gdstk's
/// `Label` writes it.
fn text(layer: (u16, u16), position: Point, string: String) -> Text {
    Text {
        layer: layer.0,
        text_type: layer.1,
        presentation: Some(CENTRED),
        path_type: None,
        width: None,
        transform: None,
        position,
        string,
    }
}

/// A quarter turn's ANGLE: the radians that gds.py gave gdstk, `rotation
/// * 3.141592653589793 / 180`, in degrees as gdstk turns them back,
/// `rotation * (180 / M_PI)`, a real exactly, as gdstk's is of 90, 180 and
/// 270.
fn angle(rotation: i32) -> Real {
    let radians = f64::from(rotation) * std::f64::consts::PI / 180.0;
    Real::from_f64(radians * (180.0 / std::f64::consts::PI)).expect("a GDS real holds an angle")
}

/// Ledare's layer of the sources' and drains' diffusion, as the rows draw
/// it, a region's net its shape's: the layer of a net's label where the
/// net has no metal, on the PDK's drawing layer of it.
const DIFFUSION: &str = "diff";

/// Ledare's layer of poly: the gates, over the channels' diffusion, which
/// carries no net; and a layer whose relaxed strips are united.
const POLY: &str = "poly";

/// The rectangle that `r`'s boundary covers, its corners in either order,
/// as `rectangle` writes it: its least x and y to its greatest.
fn bounds(r: &Rect) -> Rect {
    Rect {
        x0: r.x0.min(r.x1),
        y0: r.y0.min(r.y1),
        x1: r.x0.max(r.x1),
        y1: r.y0.max(r.y1),
        ..Rect::default()
    }
}

/// Where the label of a net without metal goes, of its diffusion's
/// `shapes` in their order, the first that has one: a grid point strictly
/// inside the shape shrunk to the grid, its lower edges snapped up and its
/// upper edges down, at that rectangle's centre snapped down, and neither
/// inside nor on any of the cell's `poly`, each shape and each of `poly`
/// read as the rectangle its boundary covers (`bounds`), whichever order
/// its corners are given in. The rows draw such a region as one rectangle
/// on the grid between two gates, off their poly, which the first shape
/// is; the shrinking and the poly guard what the writer is given
/// otherwise: an edge off the grid, which Magic rounds to it, and
/// diffusion under a gate, a channel, which Magic doesn't read as the node.
fn on_diffusion<'g, R: Rules>(
    shapes: &[&'g cell_rust_proto::ledare::Shape],
    poly: &[Rect],
    rules: &R,
) -> Result<Option<(&'g cell_rust_proto::ledare::Shape, i64, i64)>, R::Error> {
    // Each coordinate within 32 bits, checked when its shape was written.
    let negated = |v: i64| v.checked_neg().expect("a shape's coordinate, checked");
    let up = |v: i64| Ok::<_, R::Error>(negated(rules.snap_down(negated(v))?));
    for &shape in shapes {
        let r = bounds(&shape.rect.as_option().cloned().unwrap_or_default());
        let (x0, y0) = (up(r.x0)?, up(r.y0)?);
        let (x1, y1) = (rules.snap_down(r.x1)?, rules.snap_down(r.y1)?);
        let x = rules.snap_down(middle(x0, x1))?;
        let y = rules.snap_down(middle(y0, y1))?;
        let inside = x0 < x && x < x1 && y0 < y && y < y1;
        let covered = (poly.iter()).any(|p| p.x0 <= x && x <= p.x1 && p.y0 <= y && y <= p.y1);
        if inside && !covered {
            return Ok(Some((shape, x, y)));
        }
    }
    Ok(None)
}

/// A shape's place among a net's for its label: its rectangle's y0, x0,
/// y1 and x1, the least first, after its metal's, of a metal.
type Lowest = (i64, i64, i64, i64);

/// The shapes that a net's label may go on: of a net with metal, the
/// lowest-left of its shapes on the lowest metal that it has one on, the
/// first of equals, the label at its centre snapped down to the grid; of a
/// net without metal, its diffusion's shapes, lowest-left first, equals in
/// the cell's order, the label where `on_diffusion` puts it.
enum Labelled<'g> {
    Metal(&'g cell_rust_proto::ledare::Shape),
    Diffusion(Vec<&'g cell_rust_proto::ledare::Shape>),
}

/// Where the label of each net without a pin goes, sorted by net, as
/// Python sorts strs, by code point, as UTF-8's bytes sort: a net with
/// metal on its metal; a net without metal on its diffusion, a region that
/// the rows draw without a contact between two transistors in series that
/// nothing else joins, whose label on the diffusion's drawing layer
/// Magic's extraction names the node by (decisions/signoff.md, "A net
/// without metal is labelled on its diffusion, ..."); a net on neither, as
/// one of poly or a well alone, none.
fn labelled<'g, R: Rules>(
    geometry: &'g cell_rust_proto::ledare::Geometry,
    rules: &R,
) -> Vec<(&'g str, Labelled<'g>)> {
    let pins: HashSet<&str> = geometry.pins.iter().map(|p| p.net.as_str()).collect();
    let mut metal: HashMap<&str, ((usize, Lowest), &cell_rust_proto::ledare::Shape)> =
        HashMap::new();
    let mut diffusion: HashMap<&str, Vec<(Lowest, &cell_rust_proto::ledare::Shape)>> =
        HashMap::new();
    for shape in &geometry.shapes {
        if shape.net.is_empty() || pins.contains(shape.net.as_str()) {
            continue;
        }
        let r = shape.rect.as_option().cloned().unwrap_or_default();
        let place = (r.y0, r.x0, r.y1, r.x1);
        if let Some(level) = rules.metal(&shape.layer) {
            let key = (level, place);
            match metal.get(shape.net.as_str()) {
                Some((known, _)) if *known <= key => {}
                _ => {
                    metal.insert(shape.net.as_str(), (key, shape));
                }
            }
        } else if shape.layer == DIFFUSION {
            let b = bounds(&r);
            diffusion
                .entry(shape.net.as_str())
                .or_default()
                .push(((b.y0, b.x0, b.y1, b.x1), shape));
        }
    }
    let mut found: Vec<(&str, Labelled<'g>)> = Vec::new();
    for (net, mut shapes) in diffusion {
        if metal.contains_key(net) {
            continue;
        }
        // Stable, so that equals keep the cell's order.
        shapes.sort_by_key(|(place, _)| *place);
        let shapes = shapes.into_iter().map(|(_, shape)| shape).collect();
        found.push((net, Labelled::Diffusion(shapes)));
    }
    found.extend(
        metal
            .into_iter()
            .map(|(net, (_, shape))| (net, Labelled::Metal(shape))),
    );
    found.sort_unstable_by(|a, b| a.0.cmp(b.0));
    found
}

#[cfg(test)]
#[path = "cell_gds_tests.rs"]
mod tests;
