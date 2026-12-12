// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use gds::{
    Array, Boundary, Element, ElementKind, Library, Point, Property, Real, Reference, Structure,
    Text, Transform, Units,
};
/// The real of `value`, which the fixtures' values all encode.
pub(crate) fn real_of(value: f64) -> Real {
    gdstk_held::real_of(value).expect("a GDS real")
}

use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Package, module::Body};

use crate::flat::{Circuit, Failure, FillLayers, PlacedPin, flat, placed_pins};

fn element(kind: ElementKind, properties: Vec<Property>) -> Element {
    Element {
        kind,
        flags: None,
        plex: None,
        properties,
    }
}

pub(crate) fn square(layer: u16, x: i32, y: i32, side: i32) -> Element {
    let points = [
        (x, y),
        (x + side, y),
        (x + side, y + side),
        (x, y + side),
        (x, y),
    ];
    element(
        ElementKind::Boundary(Boundary {
            layer,
            datatype: 0,
            points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
        }),
        Vec::new(),
    )
}

fn label(layer: u16, string: &str, x: i32, y: i32, net: bool) -> Element {
    let properties = if net {
        vec![Property {
            attribute: 1,
            value: "net".to_string(),
        }]
    } else {
        Vec::new()
    };
    element(
        ElementKind::Text(Text {
            layer,
            text_type: 0,
            presentation: None,
            path_type: None,
            width: None,
            transform: None,
            position: Point { x, y },
            string: string.to_string(),
        }),
        properties,
    )
}

fn turned(degrees: f64, reflected: bool) -> Option<Transform> {
    Some(Transform {
        flags: if reflected { Transform::REFLECTED } else { 0 },
        magnification: None,
        angle: (degrees != 0.0).then(|| real_of(degrees)),
    })
}

fn placed(cell: &str, x: i32, y: i32, transform: Option<Transform>, name: Option<&str>) -> Element {
    let properties = name.map_or_else(Vec::new, |name| {
        vec![Property {
            attribute: 61,
            value: name.to_string(),
        }]
    });
    element(
        ElementKind::Reference(Reference {
            structure: cell.to_string(),
            transform,
            origin: Point { x, y },
            array: None,
        }),
        properties,
    )
}

fn arrayed(cell: &str, columns: i16, rows: i16, pitch: (i32, i32)) -> Element {
    element(
        ElementKind::Reference(Reference {
            structure: cell.to_string(),
            transform: None,
            origin: Point { x: 0, y: 0 },
            array: Some(Array {
                columns,
                rows,
                columns_end: Point {
                    x: i32::from(columns) * pitch.0,
                    y: 0,
                },
                rows_end: Point {
                    x: 0,
                    y: i32::from(rows) * pitch.1,
                },
            }),
        }),
        Vec::new(),
    )
}

pub(crate) fn library(cells: Vec<(&str, Vec<Element>)>) -> Library {
    Library {
        version: 600,
        dates: gdstk_held::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: Units {
            user_units_per_database_unit: real_of(1e-3),
            metres_per_database_unit: real_of(1e-9),
        },
        structures: (cells.into_iter())
            .map(|(name, elements)| Structure {
                name: name.to_string(),
                dates: gdstk_held::DATES,
                class: None,
                elements,
            })
            .collect(),
    }
}

fn flattened(library: &Library, nets: bool, pins: &[(u16, u16)], fill: &FillLayers) -> Library {
    let pins: HashSet<(u16, u16)> = pins.iter().copied().collect();
    let bytes = library.write().expect("a GDS's bytes");
    flat(&bytes, "cells.gds", nets, &pins, fill, None).expect("a flat copy")
}

/// Each polygon of the flat cell: its layer and its first point.
fn polygons(flat: &Library) -> Vec<(u16, (i32, i32))> {
    (flat.structures[0].elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Boundary(b) => Some((b.layer, (b.points[0].x, b.points[0].y))),
            _ => None,
        })
        .collect()
}

/// Each label of the flat cell: its string, where it stands, and its
/// transform.
fn labels(flat: &Library) -> Vec<(String, (i32, i32), Option<Transform>)> {
    (flat.structures[0].elements.iter())
        .filter_map(|e| match &e.kind {
            ElementKind::Text(t) => {
                Some((t.string.clone(), (t.position.x, t.position.y), t.transform))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn placements_are_taken_as_gdstk_flattened_them() {
    // The top's own first, then its first placement, then from its last
    // back; a placed cell's own before what it places.
    let cells = library(vec![
        (
            "top",
            vec![
                placed("a", 0, 0, None, None),
                placed("b", 0, 0, None, None),
                square(9, 0, 0, 1),
                placed("c", 0, 0, None, None),
            ],
        ),
        ("a", vec![square(1, 0, 0, 1), placed("d", 0, 0, None, None)]),
        ("b", vec![square(2, 0, 0, 1)]),
        ("c", vec![square(3, 0, 0, 1)]),
        ("d", vec![square(4, 0, 0, 1)]),
    ]);
    let found = polygons(&flattened(&cells, false, &[], &FillLayers::default()));
    let layers: Vec<u16> = found.iter().map(|p| p.0).collect();
    assert_eq!(layers, [9, 1, 4, 3, 2]);
}

#[test]
fn an_arrays_places_are_each_polygons_columns_first() {
    let cells = library(vec![
        ("top", vec![arrayed("unit", 2, 2, (10, 20))]),
        ("unit", vec![square(1, 0, 0, 1), square(2, 0, 0, 1)]),
    ]);
    let found = polygons(&flattened(&cells, false, &[], &FillLayers::default()));
    assert_eq!(
        found,
        [
            (1, (0, 0)),
            (1, (0, 20)),
            (1, (10, 0)),
            (1, (10, 20)),
            (2, (0, 0)),
            (2, (0, 20)),
            (2, (10, 0)),
            (2, (10, 20)),
        ]
    );
}

#[test]
fn turns_and_reflections_place_whole_units() {
    let cells = library(vec![
        (
            "top",
            vec![placed("unit", 100, 0, turned(90.0, true), None)],
        ),
        ("unit", vec![square(1, 3, 5, 2)]),
    ]);
    let flat = flattened(&cells, false, &[], &FillLayers::default());
    let ElementKind::Boundary(b) = &flat.structures[0].elements[0].kind else {
        panic!("a polygon");
    };
    // (3, 5) reflected to (3, -5), turned to (5, 3), moved to (105, 3).
    assert_eq!(b.points[0], Point { x: 105, y: 3 });
    assert_eq!(b.points.first(), b.points.last());
}

#[test]
fn the_nets_labels_are_named_inside_their_blocks() {
    let cells = library(vec![
        (
            "top",
            vec![
                label(5, "out", 0, 0, false),
                label(5, "mid", 1, 1, true),
                placed("block", 1000, 0, turned(90.0, false), Some("1")),
                placed("block", 0, 0, None, None),
            ],
        ),
        (
            "block",
            vec![
                // A pin, its shape on the pin layer, and a net inside.
                square(6, -5, -5, 10),
                label(6, "a", 0, 0, false),
                label(5, "inner", 10, 0, true),
                label(5, "a", 20, 0, true),
                placed("leaf", 0, 0, None, Some("2")),
            ],
        ),
        ("leaf", vec![label(5, "deep", 0, 30, true)]),
    ]);
    let without = flattened(&cells, false, &[(6, 0)], &FillLayers::default());
    assert_eq!(labels(&without), [("out".to_string(), (0, 0), None)]);
    // Both placements' pin shapes are there without the nets.
    assert_eq!(polygons(&without).len(), 2);
    let with = flattened(&cells, true, &[(6, 0)], &FillLayers::default());
    let quarter = gdstk_held::written_transform(false, 1.0, PI / 180.0 * 90.0).unwrap();
    assert_eq!(
        labels(&with),
        [
            ("out".to_string(), (0, 0), None),
            ("mid".to_string(), (1, 1), None),
            // Turned a quarter about (1000, 0); the pin's name left out.
            ("X1.inner".to_string(), (1000, 10), quarter),
            ("X1.X2.deep".to_string(), (970, 0), quarter),
        ]
    );
    assert!(polygons(&with).is_empty());
}

/// An instance of the schematic: its name, its module, and its ports' nets.
type Placed<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)]);

/// A label of the flat cell: its string, where it stands, and its layer
/// and text type.
type Labelled = (String, (i32, i32), (u16, u16));

/// A module of the schematic, its instances each of a module, with their
/// ports' nets.
fn module(name: &str, instances: &[Placed<'_>]) -> Module {
    Module {
        name: name.to_string(),
        body: Some(Body::Netlist(Box::new(Netlist {
            instances: (instances.iter())
                .map(|&(name, of, connections)| Instance {
                    name: name.to_string(),
                    module: of.to_string(),
                    connections: (connections.iter())
                        .map(|&(port, net)| Connection {
                            port: port.to_string(),
                            net: net.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Each label of the flat cell that names a net, not a pin.
fn net_labels(flat: &Library) -> Vec<Labelled> {
    (flat.structures[0].elements.iter())
        .filter(|e| (e.properties.iter()).any(|p| p.attribute == 1 && p.value == "net"))
        .filter_map(|e| match &e.kind {
            ElementKind::Text(t) => Some((
                t.string.clone(),
                (t.position.x, t.position.y),
                (t.layer, t.text_type),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn a_net_that_a_cell_doesnt_label_is_named_at_its_blocks_pins() {
    // A block's pins a, b and c on its pin layer 6, the leaf's q and r.
    let cells = library(vec![
        (
            "top",
            vec![
                label(6, "in", 0, 0, false),
                label(5, "mid", 1, 1, true),
                placed("block", 1000, 0, None, Some("XA")),
                placed("block", 5000, 0, turned(90.0, false), Some("XB")),
                // Not of the schematic: its pins get no labels.
                placed("leaf", 9000, 0, None, Some("XZ")),
            ],
        ),
        (
            "block",
            vec![
                label(6, "a", 0, 0, false),
                label(6, "b", 0, 100, false),
                label(6, "c", 0, 200, false),
                label(5, "inner", 10, 0, true),
                placed("leaf", 0, 300, None, Some("XL")),
            ],
        ),
        (
            "leaf",
            vec![label(6, "q", 0, 0, false), label(6, "r", 0, 50, false)],
        ),
    ]);
    // XA's c and XB's b are left open, as `no_connect()` leaves them, and
    // the leaf's r inside the block; the leaf's q is on the block's port
    // b, which the block's pin names.
    let package = Package {
        top: "top".to_string(),
        modules: vec![
            module(
                "top",
                &[
                    ("XA", "block", &[("a", "in"), ("b", "mid"), ("c", "XA.c")]),
                    ("XB", "block", &[("a", "in"), ("b", "XB.b"), ("c", "mid")]),
                ],
            ),
            module("block", &[("XL", "leaf", &[("q", "b"), ("r", "XL.r")])]),
            module("leaf", &[]),
        ],
        ..Default::default()
    };
    let circuit = Circuit {
        package: &package,
        drawing: HashMap::from([((6, 0), (7, 3))]),
    };
    let bytes = cells.write().expect("a GDS's bytes");
    let pins = HashSet::from([(6, 0)]);
    let fill = FillLayers::default();
    let named = flat(&bytes, "cells.gds", true, &pins, &fill, Some(&circuit)).expect("a flat copy");
    assert_eq!(
        net_labels(&named),
        [
            ("mid".to_string(), (1, 1), (5, 0)),
            ("XXA.inner".to_string(), (1010, 0), (5, 0)),
            ("XA.c".to_string(), (1000, 200), (7, 3)),
            ("XXA.XL.r".to_string(), (1000, 350), (7, 3)),
            // Turned a quarter about (5000, 0).
            ("XXB.inner".to_string(), (5000, 10), (5, 0)),
            ("XB.b".to_string(), (4900, 0), (7, 3)),
            ("XXB.XL.r".to_string(), (4650, 0), (7, 3)),
        ]
    );
    // Without the schematic, as before.
    let unnamed = flat(&bytes, "cells.gds", true, &pins, &fill, None).expect("a flat copy");
    assert_eq!(
        net_labels(&unnamed),
        [
            ("mid".to_string(), (1, 1), (5, 0)),
            ("XXA.inner".to_string(), (1010, 0), (5, 0)),
            ("XXB.inner".to_string(), (5000, 10), (5, 0)),
        ]
    );
    // A pin's label on a layer that names no drawing layer gets none.
    let undrawn = Circuit {
        package: &package,
        drawing: HashMap::new(),
    };
    let found = flat(&bytes, "cells.gds", true, &pins, &fill, Some(&undrawn)).expect("a flat copy");
    assert_eq!(net_labels(&found), net_labels(&unnamed));
}

#[test]
fn a_labels_angle_composes_in_radians() {
    let mut turned_label = label(5, "n", 0, 0, true);
    if let ElementKind::Text(text) = &mut turned_label.kind {
        text.transform = turned(270.0, false);
    }
    let cells = library(vec![
        (
            "top",
            vec![placed("block", 0, 0, turned(180.0, true), Some("1"))],
        ),
        ("block", vec![turned_label]),
    ]);
    let found = labels(&flattened(&cells, true, &[], &FillLayers::default()));
    let rotation = -(PI / 180.0 * 270.0) + PI / 180.0 * 180.0;
    assert_eq!(
        found[0].2,
        gdstk_held::written_transform(true, 1.0, rotation).unwrap()
    );
}

#[test]
fn the_fill_is_moved_or_left_out() {
    let cells = library(vec![(
        "top",
        vec![square(1, 0, 0, 1), square(2, 0, 0, 1), square(3, 0, 0, 1)],
    )]);
    let fill = FillLayers {
        conductors: HashMap::from([((2, 0), (7, 4))]),
        marks: HashSet::from([(3, 0)]),
        ..Default::default()
    };
    let flat = flattened(&cells, false, &[], &fill);
    let found: Vec<(u16, u16)> = (flat.structures[0].elements.iter())
        .filter_map(|e| e.kind.layer())
        .collect();
    assert_eq!(found, [(1, 0), (7, 4)]);
}

fn failure(library: &Library) -> Failure {
    let bytes = library.write().expect("a GDS's bytes");
    flat(
        &bytes,
        "cells.gds",
        false,
        &HashSet::new(),
        &FillLayers::default(),
        None,
    )
    .expect_err("a failure")
}

#[test]
fn what_gdstk_read_otherwise_is_refused() {
    let two = library(vec![("a", vec![]), ("b", vec![])]);
    assert_eq!(
        failure(&two),
        Failure::Tool("cells.gds must have one top cell, not 2".to_string())
    );
    let looped = library(vec![
        ("top", vec![placed("a", 0, 0, None, None)]),
        ("a", vec![placed("a", 0, 0, None, None)]),
    ]);
    assert!(matches!(failure(&looped), Failure::Refused(w) if w.contains("places itself: a")));
    // A cycle outside the top's tree, which neither gdstk nor the walk reads.
    let apart = library(vec![
        ("top", vec![square(1, 0, 0, 1)]),
        ("a", vec![placed("b", 0, 0, None, None)]),
        ("b", vec![placed("a", 0, 0, None, None)]),
    ]);
    assert_eq!(
        polygons(&flattened(&apart, false, &[], &FillLayers::default())).len(),
        1
    );
    let absolute = library(vec![
        (
            "top",
            vec![placed(
                "a",
                0,
                0,
                Some(Transform {
                    flags: Transform::ABSOLUTE_ANGLE,
                    magnification: None,
                    angle: Some(real_of(90.0)),
                }),
                None,
            )],
        ),
        ("a", vec![]),
    ]);
    assert_eq!(
        failure(&absolute),
        Failure::Refused(
            "top's placement of a has an absolute magnification or angle, which gdstk didn't read"
                .to_string()
        )
    );
    let mut tiny = label(5, "n", 0, 0, false);
    if let ElementKind::Text(text) = &mut tiny.kind {
        text.transform = Some(Transform {
            flags: 0,
            magnification: Some(Real::from_bytes([0, 0, 0, 0, 0, 0, 0, 1])),
            angle: None,
        });
    }
    assert!(matches!(
        failure(&library(vec![("top", vec![tiny])])),
        Failure::Refused(w) if w.starts_with("top's label n has a MAG of the bytes") && w.ends_with("which isn't a normalized real")
    ));
    let missing = library(vec![("top", vec![placed("none", 0, 0, None, None)])]);
    assert!(matches!(failure(&missing), Failure::Refused(w) if w.contains("that the GDS hasn't")));
    let many: Vec<(i32, i32)> = (0..200).map(|k| (k, k * k)).collect();
    let big = library(vec![(
        "top",
        vec![element(
            ElementKind::Boundary(Boundary {
                layer: 1,
                datatype: 0,
                points: many.iter().map(|&(x, y)| Point { x, y }).collect(),
            }),
            Vec::new(),
        )],
    )]);
    assert!(matches!(failure(&big), Failure::Refused(w) if w.contains("200 vertices")));
}

#[test]
fn a_deep_hierarchy_is_walked_by_a_stack() {
    // Each cell places the next, named, one unit on: no level is a call of
    // its own.
    let depth = 2000;
    let name = |k: usize| format!("c{k}");
    let names: Vec<String> = (0..=depth).map(name).collect();
    let cells = library(
        (0..=depth)
            .map(|k| {
                let mut elements = vec![square(1, 0, 0, 1), label(5, "n", 0, 0, true)];
                if k < depth {
                    elements.push(placed(&names[k + 1], 1, 0, None, Some("1")));
                }
                (names[k].as_str(), elements)
            })
            .collect(),
    );
    let flat = flattened(&cells, true, &[], &FillLayers::default());
    let found = polygons(&flat);
    assert_eq!(found.len(), depth + 1);
    assert_eq!(found[depth], (1, (2000, 0)));
    let found = labels(&flat);
    assert_eq!(found.len(), depth + 1);
    let (text, at, _) = &found[depth];
    assert_eq!((text.len(), *at), (3 * depth + 1, (2000, 0)));
}

#[test]
fn a_property_padded_with_two_nuls_is_refused() {
    let mut named = placed("a", 0, 0, None, Some("ABCD"));
    named.properties[0].attribute = 7;
    let cells = library(vec![("top", vec![named]), ("a", vec![])]);
    let mut bytes = cells.write().expect("a GDS's bytes");
    // The value's last two bytes NULs: "AB" padded with two.
    let at = (bytes.windows(4))
        .position(|w| w == b"ABCD")
        .expect("the value");
    bytes[at + 2..at + 4].copy_from_slice(&[0, 0]);
    let found = flat(
        &bytes,
        "cells.gds",
        false,
        &HashSet::new(),
        &FillLayers::default(),
        None,
    );
    assert!(
        matches!(found, Err(Failure::Refused(w)) if w.contains("padded with more than one NUL"))
    );
}

/// The bytes that the tests' program has allocated and not freed, and the
/// most since `peak_of` last started counting.
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The system's allocator, counting.
struct Counting;

// SAFETY: every call is the system allocator's, as given; the counts are
// only read.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        // SAFETY: the caller's layout, passed on.
        let found = unsafe { std::alloc::System.alloc(layout) };
        if !found.is_null() {
            let now = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        found
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the caller's pointer and layout, passed on.
        unsafe { std::alloc::System.dealloc(at, layout) };
        LIVE.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most bytes that `f` held at once beyond what was held before it.
/// The tests run on one thread, so only `f` allocates meanwhile.
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let found = f();
    (found, PEAK.load(Relaxed) - before)
}

#[test]
fn an_arrays_places_are_made_as_they_are_placed() {
    // 2,000 by 2,000 of an empty cell, as commit f4e047a61 drew it, beside a
    // polygon: its 4,000,000 places, 64 MB as a list, never held.
    let cells = library(vec![
        (
            "top",
            vec![
                arrayed("empty", 2000, 2000, (1, 1)),
                placed("leaf", 0, 0, None, None),
            ],
        ),
        ("empty", vec![]),
        ("leaf", vec![square(1, 0, 0, 1)]),
    ]);
    let (flat, held) = peak_of(|| flattened(&cells, false, &[], &FillLayers::default()));
    assert_eq!(polygons(&flat).len(), 1);
    assert!(held < 1 << 20, "{held} bytes held");
}

#[test]
fn a_tree_of_nothing_is_passed_by() {
    // Under a cell of a polygon, 40 levels, each placing the next twice:
    // 2^40 ways down to a cell of nothing, none of which the walk takes.
    let names: Vec<String> = (0..=40).map(|k| format!("c{k}")).collect();
    let cells = library(
        (0..=40)
            .map(|k| {
                let elements = if k < 40 {
                    let next = &names[k + 1];
                    vec![
                        placed(next, 0, 0, None, None),
                        placed(next, 1, 0, None, None),
                    ]
                } else {
                    Vec::new()
                };
                (names[k].as_str(), elements)
            })
            .chain([
                ("top", vec![placed("mid", 0, 0, None, None)]),
                (
                    "mid",
                    vec![square(1, 0, 0, 1), placed("c0", 0, 0, None, None)],
                ),
            ])
            .collect(),
    );
    assert_eq!(
        polygons(&flattened(&cells, false, &[], &FillLayers::default())).len(),
        1
    );
}

#[test]
fn a_labels_magnification_past_a_reals_range_is_refused() {
    // Two named placements, each magnified by 1e-60, of a net's label:
    // 1e-120, below what a GDS real holds (commit f4e047a61).
    let small = || {
        Some(Transform {
            flags: 0,
            magnification: Some(real_of(1e-60)),
            angle: None,
        })
    };
    let cells = library(vec![
        ("top", vec![placed("mid", 0, 0, small(), Some("1"))]),
        ("mid", vec![placed("leaf", 0, 0, small(), Some("2"))]),
        ("leaf", vec![label(5, "n", 0, 0, true)]),
    ]);
    let bytes = cells.write().expect("a GDS's bytes");
    let found = flat(
        &bytes,
        "cells.gds",
        true,
        &HashSet::new(),
        &FillLayers::default(),
        None,
    );
    assert!(
        matches!(&found, Err(Failure::Refused(w)) if w.starts_with("the flat layout's label X1.X2.n has a MAG of 1e-120")),
        "{found:?}"
    );
    // Without the nets' labels, no label is placed, and nothing refused.
    assert!(
        flat(
            &bytes,
            "cells.gds",
            false,
            &HashSet::new(),
            &FillLayers::default(),
            None,
        )
        .is_ok()
    );
}

/// The fill of the touching tests: squares on 2/0, which the extraction
/// reads as the conductor m1, drawn on 7/0, refused where `apart`.
fn apart(apart: bool) -> FillLayers {
    FillLayers {
        conductors: HashMap::from([((2, 0), (7, 0))]),
        names: HashMap::from([((7, 0), "m1".to_string())]),
        apart,
        ..Default::default()
    }
}

/// A block placed at (1000, 0) whose fill square, 10 nm a side, stands at
/// its origin, and the top's `drawn`, flattened with `fill`.
fn beside(drawn: Vec<Element>, fill: &FillLayers) -> Result<Library, Failure> {
    let mut top = drawn;
    top.push(placed("b", 1000, 0, None, Some("B")));
    let cells = library(vec![("top", top), ("b", vec![square(2, 0, 0, 10)])]);
    let bytes = cells.write().expect("a GDS's bytes");
    flat(&bytes, "cells.gds", false, &HashSet::new(), fill, None)
}

#[test]
fn a_square_that_touches_its_conductor_is_refused() {
    // Along an edge, overlapping, at a corner, or holding the square: one
    // conductor with it, refused.
    for drawn in [
        square(7, 1010, 0, 10),
        square(7, 1005, 5, 10),
        square(7, 1010, 10, 5),
        square(7, 900, -100, 300),
    ] {
        let refused = beside(vec![drawn.clone()], &apart(true)).expect_err("refused");
        assert!(matches!(&refused, Failure::Touching(_)), "{refused:?}");
    }
    assert_eq!(
        beside(vec![square(7, 1010, 0, 10)], &apart(true)).expect_err("refused"),
        Failure::Touching(
            "cells.gds: a square of the fill on 2/0, from (1000, 0) to (1010, 10), touches a \
             drawn shape of m1, which the extraction reads the square as, from (1010, 0) to \
             (1020, 10): the two would be one conductor; a block's fill keeps off its own \
             shapes, and a parent's fill action takes the squares near the parent's shapes out \
             of its blocks' fill (ledare/layout/fill)"
                .to_string()
        )
    );
    // A nm apart, or of another conductor: kept, moved onto m1.
    for drawn in [square(7, 1011, 0, 10), square(8, 1005, 5, 10)] {
        let flat = beside(vec![drawn], &apart(true)).expect("a flat copy");
        assert!(polygons(&flat).contains(&(7, (1000, 0))));
    }
    // An L whose notch holds the square, touching nowhere: kept.
    let ell = element(
        ElementKind::Boundary(Boundary {
            layer: 7,
            datatype: 0,
            points: [
                (990, -10),
                (1100, -10),
                (1100, -5),
                (995, -5),
                (995, 30),
                (990, 30),
            ]
            .iter()
            .chain(&[(990, -10)])
            .map(|&(x, y)| Point { x, y })
            .collect(),
        }),
        Vec::new(),
    );
    beside(vec![ell], &apart(true)).expect("a flat copy");
    // Not refused where the fill layers don't ask it, as Python's `_flat`
    // didn't.
    beside(vec![square(7, 1005, 5, 10)], &apart(false)).expect("a flat copy");
}

/// A cell whose pins `a`, of two shapes, and `b` are squares on layer 69
/// holding their labels, beside a square that holds a net's label and one
/// that holds none, which are no pins.
fn pinned() -> Vec<Element> {
    vec![
        square(69, 0, 0, 100),
        label(69, "a", 50, 50, false),
        square(69, 200, 0, 100),
        label(69, "a", 250, 50, false),
        square(69, 400, 0, 50),
        label(69, "b", 420, 20, false),
        square(69, 600, 0, 100),
        label(69, "n", 650, 50, true),
        square(69, 800, 0, 100),
    ]
}

fn pin_layers() -> HashSet<(u16, u16)> {
    HashSet::from([(69, 0)])
}

fn placed_of(cells: Vec<(&str, Vec<Element>)>) -> Result<Vec<PlacedPin>, Failure> {
    let bytes = library(cells).write().expect("a GDS");
    placed_pins(&bytes, "pinned.gds", &pin_layers())
}

/// A placed pin's shape: its path, its pin, its index and its box.
type Shape<'a> = (String, &'a str, u32, (i64, i64, i64, i64));

#[test]
fn a_placed_block_s_pins_stand_where_its_placement_puts_them_mirrored_and_nested_too() {
    let found = placed_of(vec![
        (
            "top",
            vec![
                placed("child", 1000, 0, None, Some("X1")),
                placed("child", 0, 5000, turned(0.0, true), Some("X2")),
                placed("middle", 0, 9000, turned(90.0, false), Some("X4")),
                placed("child", 0, 20000, None, None),
            ],
        ),
        ("middle", vec![placed("child", 0, 0, None, Some("X3"))]),
        ("child", pinned()),
    ])
    .expect("the pins");
    let shapes: Vec<Shape<'_>> = (found.iter())
        .map(|p| (p.path.join("/"), p.pin.as_str(), p.shape, p.rect))
        .collect();
    assert_eq!(
        shapes,
        vec![
            ("X1".to_string(), "a", 0, (1000, 0, 1100, 100)),
            ("X1".to_string(), "a", 1, (1200, 0, 1300, 100)),
            ("X1".to_string(), "b", 0, (1400, 0, 1450, 50)),
            // Reflected across x before it is moved: y runs down.
            ("X2".to_string(), "a", 0, (0, 4900, 100, 5000)),
            ("X2".to_string(), "a", 1, (200, 4900, 300, 5000)),
            ("X2".to_string(), "b", 0, (400, 4950, 450, 5000)),
            // Turned a quarter with the block that places it: x is -y.
            ("X4/X3".to_string(), "a", 0, (-100, 9000, 0, 9100)),
            ("X4/X3".to_string(), "a", 1, (-100, 9200, 0, 9300)),
            ("X4/X3".to_string(), "b", 0, (-50, 9400, 0, 9450)),
        ]
    );
    assert!(found.iter().all(|p| p.layer == (69, 0)));
}

#[test]
fn a_named_array_of_a_block_and_a_shape_of_two_pins_are_refused() {
    let mut arrayed_named = arrayed("child", 2, 1, (2000, 0));
    arrayed_named.properties = vec![Property {
        attribute: 61,
        value: "XA".to_string(),
    }];
    let refused = placed_of(vec![("top", vec![arrayed_named]), ("child", pinned())]);
    assert!(
        matches!(&refused, Err(Failure::Refused(words)) if words.contains("as an array of 2 named XA")),
        "{refused:?}"
    );
    let mut two = pinned();
    two.push(label(69, "c", 60, 60, false));
    let refused = placed_of(vec![
        ("top", vec![placed("child", 0, 0, None, Some("X1"))]),
        ("child", two),
    ]);
    assert!(
        matches!(&refused, Err(Failure::Refused(words)) if words.contains("holds the labels of two pins")),
        "{refused:?}"
    );
}
