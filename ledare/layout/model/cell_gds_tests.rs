// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The file's records and numbers as gdstk wrote them: the units' reals,
//! the coordinates of Python's micrometres scaled, rounded and held in 32
//! bits, a cell's elements in gdstk's order, the cells after those that
//! they place, the unions where their first shapes stood, and the
//! refusals in gds.py's order. ledare/layout/gds_test.py holds whole files
//! to the bytes that gdstk writes.

use super::*;
use cell_rust_proto::ledare::{Geometry, Pin, Placement, Shape};

struct Pdk;

/// SKY130's GDS layers of a few layers, and an unknown layer refused in
/// the caller's words.
impl Rules for Pdk {
    type Error = String;

    fn name(&self) -> &str {
        "sky130A"
    }

    fn layer(&self, name: &str) -> Result<Layer, String> {
        let layer = |drawing, pin, label| Layer {
            drawing,
            pin,
            label,
        };
        match name {
            "m1" => Ok(layer((68, 20), Some((68, 16)), Some((68, 5)))),
            "m2" => Ok(layer((69, 20), Some((69, 16)), Some((69, 5)))),
            "poly" => Ok(layer((66, 20), None, None)),
            "nwell" => Ok(layer((64, 20), None, None)),
            "diff" => Ok(layer((65, 20), None, None)),
            other => Err(format!("sky130A has no layer {other:?}")),
        }
    }

    fn metal(&self, name: &str) -> Option<usize> {
        ["m1", "m2"].iter().position(|m| *m == name)
    }

    fn snap_down(&self, value: i64) -> Result<i64, String> {
        Ok(value.div_euclid(5) * 5)
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(layer: &str, r: Rect, net: &str, relaxed_strip: bool) -> Shape {
    Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: r.into(),
        relaxed_strip,
        ..Default::default()
    }
}

fn geometry_cell(name: &str, geometry: Geometry) -> Cell {
    Cell {
        name: name.to_owned(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

fn placement(name: &str, cell: &str, x: i64, y: i64, rotation: i32, mirror: bool) -> Placement {
    Placement {
        name: name.to_owned(),
        cell: cell.to_owned(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

fn library(top: &str, cells: Vec<Cell>) -> Library {
    Library {
        cells,
        top: top.to_owned(),
        pdk: "sky130A".to_owned(),
        ..Default::default()
    }
}

fn written(library: &Library) -> gds::Library {
    let bytes = write(library, &Pdk, 199).expect("written");
    gds::read(&bytes).expect("a GDS")
}

#[test]
fn the_units_are_gdstks() {
    let units = units();
    assert_eq!(
        units.user_units_per_database_unit.bytes(),
        [0x3e, 0x41, 0x89, 0x37, 0x4b, 0xc6, 0xa7, 0xf0]
    );
    assert_eq!(
        units.metres_per_database_unit.bytes(),
        [0x39, 0x44, 0xb8, 0x2f, 0xa0, 0x9b, 0x5a, 0x54]
    );
}

#[test]
fn coordinates_as_gdstk_scales_pythons_micrometres() {
    assert_eq!(coordinate(0), Some(0));
    assert_eq!(coordinate(-123_456_785), Some(-123_456_785));
    assert_eq!(coordinate(987_654_320), Some(987_654_320));
    // At either end of 32 bits, and past them none, where gdstk wrote the
    // low 32 bits.
    assert_eq!(coordinate(i64::from(i32::MAX)), Some(i32::MAX));
    assert_eq!(coordinate(i64::from(i32::MIN)), Some(i32::MIN));
    assert_eq!(coordinate(1 << 31), None);
    assert_eq!(coordinate(-(1 << 31) - 1), None);
    assert_eq!(coordinate(i64::MAX), None);
    assert_eq!(coordinate(i64::MIN), None);
}

#[test]
fn a_cells_polygons_labels_and_references_in_gdstks_order() {
    let child = Geometry {
        shapes: vec![shape("m1", rect(0, 0, 1000, 200), "a", false)],
        ..Default::default()
    };
    let top = Geometry {
        shapes: vec![
            shape("m2", rect(-15, 1000, 1000, 1200), "y", false),
            shape("poly", rect(0, 0, 150, 150), "", false),
            shape("m1", rect(10, 20, 30, 41), "y", false),
        ],
        pins: vec![Pin {
            net: "x".to_owned(),
            layer: "m1".to_owned(),
            rect: rect(0, 5, 145, 305).into(),
            ..Default::default()
        }],
        placements: vec![
            placement("X2", "child", -500, 300, 90, false),
            placement("X1", "child", 1000, 2000, 0, true),
            placement("X3", "child", 7, 9, 0, false),
        ],
        ..Default::default()
    };
    let file = written(&library(
        "top",
        vec![geometry_cell("child", child), geometry_cell("top", top)],
    ));
    assert_eq!(
        (file.version, file.dates, file.name.as_str()),
        (600, DATES, "library")
    );
    let names: Vec<&str> = file.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["child", "top"]);
    let top = &file.structures[1];
    let kinds: Vec<&str> = top.elements.iter().map(|e| e.kind.record_name()).collect();
    assert_eq!(
        kinds,
        [
            "BOUNDARY", "BOUNDARY", "BOUNDARY", "BOUNDARY", "TEXT", "TEXT", "SREF", "SREF", "SREF"
        ]
    );
    let ElementKind::Boundary(first) = &top.elements[0].kind else {
        panic!()
    };
    let p = |x, y| Point { x, y };
    assert_eq!(
        first.points,
        [
            p(-15, 1000),
            p(1000, 1000),
            p(1000, 1200),
            p(-15, 1200),
            p(-15, 1000)
        ]
    );
    // The pin's rectangle on its pin layer, its label at its centre,
    // rounded down, then the net's label on its lowest metal's shape,
    // snapped to the grid, marked as a net's.
    let ElementKind::Boundary(pin) = &top.elements[3].kind else {
        panic!()
    };
    assert_eq!((pin.layer, pin.datatype), (68, 16));
    let ElementKind::Text(label) = &top.elements[4].kind else {
        panic!()
    };
    assert_eq!(
        (
            label.layer,
            label.text_type,
            label.position,
            label.string.as_str()
        ),
        (68, 5, p(72, 155), "x")
    );
    assert_eq!(label.presentation, Some(5));
    assert!(top.elements[4].properties.is_empty());
    let ElementKind::Text(net) = &top.elements[5].kind else {
        panic!()
    };
    assert_eq!(
        (net.layer, net.text_type, net.position, net.string.as_str()),
        (68, 20, p(20, 30), "y")
    );
    assert_eq!(
        top.elements[5].properties,
        [Property {
            attribute: 1,
            value: "net".to_owned()
        }]
    );
    let references: Vec<_> = top.elements[6..]
        .iter()
        .map(|e| {
            let ElementKind::Reference(r) = &e.kind else {
                panic!()
            };
            (
                e.properties[0].value.as_str(),
                r.origin,
                r.transform.map(|t| (t.flags, t.angle.map(Real::to_f64))),
            )
        })
        .collect();
    assert_eq!(
        references,
        [
            ("X2", p(-500, 300), Some((0, Some(90.0)))),
            ("X1", p(1000, 2000), Some((Transform::REFLECTED, None))),
            ("X3", p(7, 9), None),
        ]
    );
}

#[test]
fn each_cell_after_those_that_it_places_once() {
    let leaf = || geometry_cell("leaf", Geometry::default());
    let middle = |name: &str| {
        geometry_cell(
            name,
            Geometry {
                placements: vec![placement("X1", "leaf", 0, 0, 0, false)],
                ..Default::default()
            },
        )
    };
    let top = geometry_cell(
        "top",
        Geometry {
            placements: vec![
                placement("X1", "b", 0, 0, 0, false),
                placement("X2", "a", 0, 0, 0, false),
                placement("X3", "b", 0, 0, 0, false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("top", vec![middle("a"), middle("b"), leaf(), top]));
    let names: Vec<&str> = file.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["leaf", "b", "a", "top"]);
}

#[test]
fn a_nets_relaxed_strips_are_one_union_where_its_first_shape_stood() {
    let cell = geometry_cell(
        "relaxed",
        Geometry {
            shapes: vec![
                shape("m2", rect(0, 0, 10, 10), "b", false),
                shape("m1", rect(0, 0, 280, 2000), "a", false),
                shape("m1", rect(280, 0, 310, 2000), "a", true),
                shape("m1", rect(2000, 0, 2280, 2000), "b", false),
                shape("m1", rect(-15, 500, 0, 1500), "a", true),
                // Not a metal's, and on a layer that has no relaxed strip.
                shape("nwell", rect(0, 0, 5, 5), "a", true),
                shape("m2", rect(0, 20, 10, 30), "a", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("relaxed", vec![cell]));
    let found: Vec<(u16, u16, Vec<Point>)> = file.structures[0]
        .elements
        .iter()
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) => Some((b.layer, b.datatype, b.points.clone())),
            _ => None,
        })
        .collect();
    let p = |x, y| Point { x, y };
    let rectangle = |x0, y0, x1, y1| vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1), p(x0, y0)];
    assert_eq!(
        found,
        [
            (69, 20, rectangle(0, 0, 10, 10)),
            // a's m1, one polygon from its lowest vertex, the leftmost of
            // those, counterclockwise, closed.
            (
                68,
                20,
                vec![
                    p(0, 0),
                    p(310, 0),
                    p(310, 2000),
                    p(0, 2000),
                    p(0, 1500),
                    p(-15, 1500),
                    p(-15, 500),
                    p(0, 500),
                    p(0, 0)
                ]
            ),
            (68, 20, rectangle(2000, 0, 2280, 2000)),
            (64, 20, rectangle(0, 0, 5, 5)),
            (69, 20, rectangle(0, 20, 10, 30)),
        ]
    );
}

/// The net labels of `file`'s structure `name`, each its text, its GDS
/// layer and datatype, its position and whether it is marked as a net's.
fn net_labels(file: &gds::Library, name: &str) -> Vec<(String, u16, u16, Point, bool)> {
    let structure = (file.structures.iter())
        .find(|s| s.name == name)
        .expect("the structure");
    (structure.elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Text(t) => Some((
                t.string.clone(),
                t.layer,
                t.text_type,
                t.position,
                e.properties
                    == [Property {
                        attribute: NET_LABEL_PROPERTY,
                        value: NET_LABEL.to_owned(),
                    }],
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_net_without_metal_is_labelled_on_its_diffusion() {
    let p = |x, y| Point { x, y };
    // x, a region drawn without a contact, in two rectangles, on
    // diffusion alone: its label on the lowest-left one, at its centre
    // snapped down to the grid, on diffusion's drawing layer, a net's. g,
    // on poly alone, and w, a well's, have none; nor has a pin's net on
    // diffusion, which its pin's label names.
    let cell = geometry_cell(
        "stack",
        Geometry {
            shapes: vec![
                shape("diff", rect(390, 0, 650, 360), "x", false),
                shape("diff", rect(280, 0, 390, 360), "x", false),
                shape("diff", rect(0, 0, 280, 360), "", false),
                shape("poly", rect(0, -500, 280, 500), "g", false),
                shape("nwell", rect(-500, -500, 1500, 1000), "w", false),
                shape("diff", rect(1000, 0, 1260, 360), "p", false),
            ],
            pins: vec![Pin {
                net: "p".to_owned(),
                layer: "m1".to_owned(),
                rect: rect(1000, 0, 1260, 360).into(),
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let file = written(&library("stack", vec![cell]));
    assert_eq!(
        net_labels(&file, "stack"),
        [
            ("p".to_owned(), 68, 5, p(1130, 180), false),
            ("x".to_owned(), 65, 20, p(335, 180), true),
        ]
    );
}

#[test]
fn a_net_with_metal_is_labelled_on_its_metal_as_before() {
    let p = |x, y| Point { x, y };
    // y on diffusion, lower and further left than its metal, and on m2
    // and m1: its label on its lowest-left m1, as a net with metal had it
    // before its diffusion was read; and the same where it has no
    // diffusion.
    let shapes = |diffusion: bool| {
        let mut found = vec![
            shape("m2", rect(0, 0, 100, 100), "y", false),
            shape("m1", rect(500, 400, 700, 600), "y", false),
            shape("m1", rect(800, 300, 1000, 500), "y", false),
        ];
        if diffusion {
            found.insert(0, shape("diff", rect(-1000, -1000, -500, -500), "y", false));
        }
        found
    };
    for diffusion in [true, false] {
        let cell = geometry_cell(
            "metal",
            Geometry {
                shapes: shapes(diffusion),
                ..Default::default()
            },
        );
        let file = written(&library("metal", vec![cell]));
        assert_eq!(
            net_labels(&file, "metal"),
            [("y".to_owned(), 68, 20, p(900, 400), true)],
            "{diffusion}"
        );
    }
    // A net whose metal is a rectangle of one grid step: its label at its
    // centre snapped down, on its corner, as before; the rule of a label
    // strictly inside is the diffusion's alone.
    let cell = geometry_cell(
        "small",
        Geometry {
            shapes: vec![shape("m1", rect(0, 0, 5, 5), "w", false)],
            ..Default::default()
        },
    );
    let file = written(&library("small", vec![cell]));
    assert_eq!(
        net_labels(&file, "small"),
        [("w".to_owned(), 68, 20, p(0, 0), true)]
    );
}

#[test]
fn a_tiled_region_is_labelled_strictly_inside_its_first_rectangle_with_room() {
    let p = |x, y| Point { x, y };
    // x, the series pair's region tiled as three rectangles of one union,
    // the lowest-left one a grid step square, whose centre snapped down
    // is the union's corner, where Magic attached no label on sky130A; and
    // z, tiled with a strip a grid step tall along its bottom, whose
    // centre snapped down is on the union's edge; and w, of three
    // rectangles each with room, written in another order than the
    // lowest first and then the leftest. Each label is at the centre of
    // the first rectangle, lowest-left first, that holds it strictly
    // inside.
    let cell = geometry_cell(
        "tiled",
        Geometry {
            shapes: vec![
                shape("diff", rect(-105, 780, -100, 785), "x", false),
                shape("diff", rect(-100, 780, 105, 1200), "x", false),
                shape("diff", rect(-105, 785, -100, 1200), "x", false),
                shape("diff", rect(1000, 780, 1210, 785), "z", false),
                shape("diff", rect(1000, 785, 1210, 1200), "z", false),
                shape("diff", rect(2500, 100, 2700, 300), "w", false),
                shape("diff", rect(2000, 300, 2200, 500), "w", false),
                shape("diff", rect(2300, 100, 2500, 300), "w", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("tiled", vec![cell]));
    assert_eq!(
        net_labels(&file, "tiled"),
        [
            ("w".to_owned(), 65, 20, p(2400, 200), true),
            ("x".to_owned(), 65, 20, p(0, 990), true),
            ("z".to_owned(), 65, 20, p(1105, 990), true),
        ]
    );
}

#[test]
fn a_region_with_no_room_for_its_label_is_refused() {
    // x's diffusion in two strips a grid step wide, each of whose centre,
    // snapped down, is on its left edge: no place strictly inside one,
    // where Magic would surely name x by its label, so no file.
    let cell = geometry_cell(
        "strips",
        Geometry {
            shapes: vec![
                shape("diff", rect(0, 0, 5, 360), "x", false),
                shape("diff", rect(5, 0, 10, 360), "x", false),
            ],
            ..Default::default()
        },
    );
    let words = refused(&library("strips", vec![cell]));
    assert!(
        words.starts_with(
            "strips: net x has no metal, so its label goes on its diffusion, but no rectangle \
             of it, shrunk to the grid, holds a grid point at its centre strictly inside it and \
             off the cell's poly"
        ),
        "{words}"
    );
}

#[test]
fn a_rectangle_whose_centre_is_under_a_gate_is_passed_over() {
    let p = |x, y| Point { x, y };
    // The sky130A series pair's region x retiled with its union of active
    // unchanged, as a review drew it: the first rectangle with room is a
    // strip that spans the left gate's channel, whose centre, (-160, 790),
    // is under the gate's poly, where Magic named nothing by the label.
    // The label goes to the next rectangle with room, off the poly.
    let cell = geometry_cell(
        "channel",
        Geometry {
            shapes: vec![
                shape("poly", rect(-255, 500, -105, 1500), "a", false),
                shape("diff", rect(-255, 780, -105, 1200), "", false),
                shape("diff", rect(-105, 780, -100, 1200), "x", false),
                shape("diff", rect(-105, 790, 105, 1200), "x", false),
                shape("diff", rect(-100, 780, 105, 785), "x", false),
                shape("diff", rect(-100, 785, 105, 790), "x", false),
                shape("diff", rect(-225, 785, -95, 795), "x", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("channel", vec![cell]));
    assert_eq!(
        net_labels(&file, "channel"),
        [("x".to_owned(), 65, 20, p(0, 995), true)]
    );
}

#[test]
fn a_rectangle_whose_centre_is_inside_or_on_poly_is_passed_over() {
    let p = |x, y| Point { x, y };
    // x's first rectangle's centre, (100, 50), on the left edge of a poly
    // rectangle, and y's, (100, 550), inside one: each label goes to the
    // next rectangle, whose centre is off the poly.
    let cell = geometry_cell(
        "covered",
        Geometry {
            shapes: vec![
                shape("diff", rect(0, 0, 200, 100), "x", false),
                shape("diff", rect(200, 0, 400, 100), "x", false),
                shape("poly", rect(100, -50, 150, 150), "", false),
                shape("diff", rect(0, 500, 200, 600), "y", false),
                shape("diff", rect(200, 500, 400, 600), "y", false),
                shape("poly", rect(50, 450, 150, 650), "", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("covered", vec![cell]));
    assert_eq!(
        net_labels(&file, "covered"),
        [
            ("x".to_owned(), 65, 20, p(300, 50), true),
            ("y".to_owned(), 65, 20, p(300, 550), true),
        ]
    );
}

#[test]
fn a_rectangle_given_corners_reversed_is_read_as_its_boundary_covers() {
    let p = |x, y| Point { x, y };
    // A poly rectangle and a diffusion rectangle given their corners high
    // first, as a review wrote them: the boundaries written cover (50, 50)
    // to (150, 150) and (0, 0) to (200, 200), so x's first rectangle's
    // centre, (100, 100), is under the poly, and the label goes to the next
    // one, as with the corners low first. y's one rectangle, its corners
    // reversed too, holds its label at its centre.
    let cell = geometry_cell(
        "reversed",
        Geometry {
            shapes: vec![
                shape("poly", rect(150, 50, 50, 150), "", false),
                shape("diff", rect(200, 200, 0, 0), "x", false),
                shape("diff", rect(250, 50, 350, 150), "x", false),
                shape("diff", rect(700, 300, 500, 100), "y", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("reversed", vec![cell]));
    assert_eq!(
        net_labels(&file, "reversed"),
        [
            ("x".to_owned(), 65, 20, p(300, 100), true),
            ("y".to_owned(), 65, 20, p(600, 200), true),
        ]
    );
}

#[test]
fn a_rectangle_off_the_grid_is_read_as_shrunk_to_it() {
    let p = |x, y| Point { x, y };
    // The corner square of the tiled region drawn a nanometre past the
    // grid at its lower left, as a review drew it: its centre snapped
    // down, (-105, 780), is strictly inside it as drawn, but on its corner
    // once Magic rounds its edges to the grid, where Magic named nothing by
    // the label. Shrunk to the grid it has no room, and the label goes to
    // the next rectangle.
    let cell = geometry_cell(
        "off_grid",
        Geometry {
            shapes: vec![
                shape("diff", rect(-106, 779, -100, 785), "x", false),
                shape("diff", rect(-100, 780, 105, 1200), "x", false),
                shape("diff", rect(-105, 785, -100, 1200), "x", false),
            ],
            ..Default::default()
        },
    );
    let file = written(&library("off_grid", vec![cell]));
    assert_eq!(
        net_labels(&file, "off_grid"),
        [("x".to_owned(), 65, 20, p(0, 990), true)]
    );
    // A strip 10 nm wide a nanometre off the grid: as drawn its centre
    // snapped down, 0, is inside it, but shrunk to the grid, from 0 to 5,
    // it has no room, so no file.
    let strip = geometry_cell(
        "strip",
        Geometry {
            shapes: vec![shape("diff", rect(-1, 0, 9, 360), "v", false)],
            ..Default::default()
        },
    );
    let words = refused(&library("strip", vec![strip]));
    assert!(
        words.starts_with("strip: net v has no metal, so its label goes on its diffusion"),
        "{words}"
    );
}

#[test]
fn the_cells_drawn_elsewhere_come_first() {
    let given = gds::Library {
        version: 600,
        dates: DATES,
        name: "library".to_owned(),
        options: Vec::new(),
        units: units(),
        structures: [("ext_sub", vec![]), ("ext", vec!["ext_sub"])]
            .map(|(name, placed)| Structure {
                name: name.to_owned(),
                dates: DATES,
                class: None,
                elements: placed
                    .into_iter()
                    .map(|placed: &str| {
                        element(ElementKind::Reference(Reference {
                            structure: placed.to_owned(),
                            transform: None,
                            origin: Point { x: 0, y: 0 },
                            array: None,
                        }))
                    })
                    .collect(),
            })
            .to_vec(),
    };
    let external = Cell {
        name: "ext".to_owned(),
        body: Some(cell::Body::ExternalGds(Box::new(
            cell_rust_proto::ledare::ExternalGds {
                gds: given.write().expect("written"),
                cell: "ext".to_owned(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let top = geometry_cell(
        "top",
        Geometry {
            placements: vec![placement("X0", "ext", 0, 0, 0, false)],
            ..Default::default()
        },
    );
    let file = written(&library("top", vec![external, top]));
    let names: Vec<&str> = file.structures.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["ext", "ext_sub", "top"]);
}

fn refused(library: &Library) -> String {
    match write(library, &Pdk, 199) {
        Err(Refusal::Raised(words) | Refusal::Value(words) | Refusal::Overflow(words)) => words,
        Ok(_) => panic!("written"),
    }
}

#[test]
fn refusals_in_gds_pys_order() {
    let with = |shapes: Vec<Shape>, pins: Vec<Pin>, placements: Vec<Placement>| Geometry {
        shapes,
        pins,
        placements,
        ..Default::default()
    };
    let unknown = shape("m9", rect(0, 0, 1, 1), "", false);
    let poly_pin = Pin {
        net: "g".to_owned(),
        layer: "poly".to_owned(),
        ..Default::default()
    };
    // A subcell's cell first, before the cells drawn elsewhere are read.
    let mut subcell = with(vec![unknown.clone()], vec![], vec![]);
    subcell.subcell = true;
    let external = Cell {
        name: "ext".to_owned(),
        body: Some(cell::Body::ExternalGds(Box::new(
            cell_rust_proto::ledare::ExternalGds {
                cell: "ext".to_owned(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    assert_eq!(
        refused(&library(
            "top",
            vec![
                external.clone(),
                geometry_cell("b", subcell.clone()),
                geometry_cell("a", subcell),
                geometry_cell("top", Geometry::default()),
            ]
        )),
        "top: the subcell's cell a, b, a cut of its block, which no GDS holds: its placer \
         flattens it"
    );
    // Then the cells drawn elsewhere, here one of no GDS.
    assert!(
        refused(&library(
            "top",
            vec![
                external,
                geometry_cell("top", with(vec![unknown.clone()], vec![], vec![]))
            ]
        ))
        .starts_with("the GDS of external cell ext: not a GDS file: ")
    );
    // Then each cell's shapes, then its pins, then the cells it places.
    let top = |shapes, pins| {
        geometry_cell(
            "top",
            with(shapes, pins, vec![placement("X1", "child", 0, 0, 0, false)]),
        )
    };
    let child = geometry_cell(
        "child",
        with(
            vec![shape("m8", rect(0, 0, 1, 1), "", false)],
            vec![],
            vec![],
        ),
    );
    assert_eq!(
        refused(&library(
            "top",
            vec![child.clone(), top(vec![unknown], vec![poly_pin.clone()])]
        )),
        "sky130A has no layer \"m9\""
    );
    assert_eq!(
        refused(&library(
            "top",
            vec![child.clone(), top(vec![], vec![poly_pin])]
        )),
        "sky130A has no pin layers for poly"
    );
    assert_eq!(
        refused(&library("top", vec![child, top(vec![], vec![])])),
        "sky130A has no layer \"m8\""
    );
    // Of what gds.py's callers never give.
    let turned = geometry_cell(
        "top",
        with(
            vec![],
            vec![],
            vec![placement("X1", "leaf", 0, 0, 45, false)],
        ),
    );
    assert_eq!(
        refused(&library(
            "top",
            vec![geometry_cell("leaf", Geometry::default()), turned]
        )),
        "rotation must be a multiple of 90, not 45"
    );
    let missing = geometry_cell(
        "top",
        with(
            vec![],
            vec![],
            vec![placement("X1", "gone", 0, 0, 0, false)],
        ),
    );
    assert_eq!(
        refused(&library("top", vec![missing])),
        "the library holds no cell gone"
    );
}

#[test]
fn a_coordinate_past_32_bits_is_refused() {
    let past = 1 << 31;
    let shaped = |shapes, pins, placements| {
        geometry_cell(
            "top",
            Geometry {
                shapes,
                pins,
                placements,
                ..Default::default()
            },
        )
    };
    let leaf = || geometry_cell("leaf", Geometry::default());
    assert_eq!(
        refused(&library(
            "top",
            vec![shaped(
                vec![shape("m1", rect(0, 0, past, 10), "a", true)],
                vec![],
                vec![]
            )]
        )),
        "top: a shape on m1 at 2147483648 nm, past the 32 bits that a GDS coordinate holds"
    );
    let pin = Pin {
        net: "p".to_owned(),
        layer: "m2".to_owned(),
        rect: rect(-past - 1, 0, 0, 10).into(),
        ..Default::default()
    };
    assert_eq!(
        refused(&library("top", vec![shaped(vec![], vec![pin], vec![])])),
        "top: pin p on m2 at -2147483649 nm, past the 32 bits that a GDS coordinate holds"
    );
    let placed = vec![placement("X1", "leaf", 0, past, 0, false)];
    assert_eq!(
        refused(&library(
            "top",
            vec![leaf(), shaped(vec![], vec![], placed)]
        )),
        "top: instance X1 of leaf at 2147483648 nm, past the 32 bits that a GDS coordinate holds"
    );
    // At the last coordinate that 32 bits hold, written.
    let edge = i64::from(i32::MAX);
    written(&library(
        "top",
        vec![shaped(
            vec![shape("m1", rect(0, 0, edge, 10), "", false)],
            vec![],
            vec![],
        )],
    ));
}

#[test]
fn a_union_of_more_than_199_vertices_is_cut() {
    // A comb of 60 teeth on a spine, of relaxed strips: 242 vertices.
    let mut shapes = vec![shape("m1", rect(0, 0, 12_000, 280), "a", false)];
    shapes.extend((0..60).map(|k| shape("m1", rect(200 * k, 280, 200 * k + 100, 1000), "a", true)));
    let comb = || {
        library(
            "comb",
            vec![geometry_cell(
                "comb",
                Geometry {
                    shapes: shapes.clone(),
                    ..Default::default()
                },
            )],
        )
    };
    let sizes = |most: usize| -> Vec<usize> {
        let bytes = write(&comb(), &Pdk, most).expect("written");
        let file = gds::read(&bytes).expect("a GDS");
        file.structures[0]
            .elements
            .iter()
            .filter_map(|e| match &e.kind {
                // Its points, the first not repeated.
                ElementKind::Boundary(b) => Some(b.points.len() - 1),
                _ => None,
            })
            .collect()
    };
    assert_eq!(sizes(0), [242]);
    let cut = sizes(199);
    assert!(cut.len() > 1 && cut.iter().all(|&n| n <= 199), "{cut:?}");
}

#[test]
fn a_hierarchy_of_any_depth_on_a_small_stack() {
    // 100,000 cells, each placing the next, written on a thread of a
    // 128 KiB stack: each after the cells that it places.
    let depth = 100_000;
    let cells: Vec<Cell> = (0..depth)
        .map(|k| {
            let placements = if k + 1 < depth {
                vec![placement("X1", &format!("c{}", k + 1), 0, 0, 0, false)]
            } else {
                Vec::new()
            };
            geometry_cell(
                &format!("c{k}"),
                Geometry {
                    placements,
                    ..Default::default()
                },
            )
        })
        .collect();
    let library = library("c0", cells);
    let names = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let file = written(&library);
            let names: Vec<String> = file.structures.iter().map(|s| s.name.clone()).collect();
            names
        })
        .expect("a thread")
        .join()
        .expect("no overflow");
    assert_eq!(names.len(), depth);
    assert_eq!(names[0], format!("c{}", depth - 1));
    assert_eq!(names[depth - 1], "c0");
}

#[test]
fn a_library_past_buffas_default_bounds_is_read_and_written() {
    // A cell of more shapes than buffa's default 32 MiB of elements holds,
    // and a library of more unknown fields than its default 1,000,000:
    // each refused by buffa's defaults, as a block a few times
    // buck_stage's size would be, and read by `read`; the cell written.
    use buffa::Message;
    let count = 32 * 1024 * 1024 / std::mem::size_of::<Shape>() + 1_000;
    let shapes = (0..count as i64)
        .map(|k| shape("m1", rect(10 * k, 0, 10 * k + 5, 5), "a", false))
        .collect();
    let big = library(
        "top",
        vec![geometry_cell(
            "top",
            Geometry {
                shapes,
                ..Default::default()
            },
        )],
    );
    let bytes = big.encode_to_vec();
    assert!(Library::decode_from_slice(&bytes).is_err());
    let found = read(&bytes).expect("read");
    assert!(found == big);
    let file = written(&found);
    // Each shape's boundary, and the net's label.
    assert_eq!(file.structures[0].elements.len(), count + 1);
    // Field 500, unknown, a varint, 1,000,001 times after the library's own.
    let mut bytes = library("top", vec![geometry_cell("top", Geometry::default())]).encode_to_vec();
    for _ in 0..1_000_001 {
        bytes.extend([0xa0, 0x1f, 0x01]);
    }
    assert!(Library::decode_from_slice(&bytes).is_err());
    assert_eq!(read(&bytes).expect("read").top, "top");
    // Bytes that aren't a library are refused still.
    assert!(read(b"\xff").is_err());
}

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

#[test]
fn a_tech_gives_its_descriptors_gds_layers_metals_and_grid() {
    // sky130A's descriptor through `tech::Tech`, as the drawing program and
    // `_core`'s `gds_file` ask it: m1's drawing, pin and label pairs, which
    // differ, so that no two are given each other's (commit ce28d38c7); a
    // layer of no pin and no label; the metals by their place, a layer that
    // isn't one none; the grid's rounding down, of 5 nm; and a layer that
    // the PDK doesn't have the rules' own error.
    let tech = tech::Tech::new(descriptor("sky130A")).expect("it has layout rules");
    assert_eq!(Rules::name(&tech), "sky130A");
    assert_eq!(
        Rules::layer(&tech, "m1").expect("a layer of sky130A's"),
        Layer {
            drawing: (68, 20),
            pin: Some((68, 16)),
            label: Some((68, 5)),
        }
    );
    assert_eq!(
        Rules::layer(&tech, "nwell").expect("a layer of sky130A's"),
        Layer {
            drawing: (64, 20),
            pin: None,
            label: None,
        }
    );
    assert_eq!(Rules::metal(&tech, "m1"), Some(0));
    assert_eq!(Rules::metal(&tech, "m3"), Some(2));
    assert_eq!(Rules::metal(&tech, "li"), None);
    assert_eq!(Rules::snap_down(&tech, 7).ok(), Some(5));
    assert_eq!(Rules::snap_down(&tech, -1).ok(), Some(-5));
    assert_eq!(
        Rules::layer(&tech, "nowhere").err().map(|e| e.to_string()),
        Some("sky130A has no layer 'nowhere'".to_string())
    );
}
