//! The cells drawn elsewhere as gdstk 0.9.62 held them: the numbers below
//! are what it wrote of the same files (scratch probes, kept in the MR's
//! description), and gds_test.py holds seeded files of other units to it
//! by what they hold.

use super::*;
use cell_rust_proto::ledare::Cell;
use gds::{BoxElement, Node, Property};

/// A file of `structures` whose database unit is `metres`.
fn file(structures: Vec<Structure>, metres: f64) -> Vec<u8> {
    let real = |value: f64| Real::from_f64(value).expect("a real");
    gds::Library {
        version: 600,
        dates: [99, 1, 1, 0, 0, 0, 99, 1, 1, 0, 0, 0],
        name: "lib".to_owned(),
        options: Vec::new(),
        units: Units {
            user_units_per_database_unit: real(metres / 1e-6),
            metres_per_database_unit: real(metres),
        },
        structures,
    }
    .write()
    .expect("written")
}

fn structure(name: &str, elements: Vec<Element>) -> Structure {
    Structure {
        name: name.to_owned(),
        dates: [99, 1, 1, 0, 0, 0, 99, 1, 1, 0, 0, 0],
        class: Some(1),
        elements,
    }
}

fn element(kind: ElementKind) -> Element {
    Element {
        kind,
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn boundary(layer: u16, points: &[(i32, i32)]) -> Element {
    element(ElementKind::Boundary(Boundary {
        layer,
        datatype: 0,
        points: points.iter().map(|&(x, y)| p(x, y)).collect(),
    }))
}

fn sref(name: &str, x: i32, y: i32) -> Element {
    element(ElementKind::Reference(Reference {
        structure: name.to_owned(),
        transform: None,
        origin: p(x, y),
        array: None,
    }))
}

fn external(name: &str, gds: Vec<u8>) -> Cell {
    Cell {
        name: name.to_owned(),
        body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
            gds,
            cell: name.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn library(cells: Vec<Cell>) -> Library {
    Library {
        cells,
        top: "top".to_owned(),
        pdk: "sky130A".to_owned(),
        ..Default::default()
    }
}

fn held(cells: Vec<Cell>, most: usize) -> Result<Vec<Structure>, String> {
    structures::<()>(&library(cells), most).map_err(|refusal| match refusal {
        Refusal::Value(words) | Refusal::Overflow(words) => words,
        Refusal::Raised(()) => panic!("raised"),
    })
}

fn points(element: &Element) -> Vec<(i32, i32)> {
    match &element.kind {
        ElementKind::Boundary(b) => b.points.iter().map(|q| (q.x, q.y)).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn coordinates_are_scaled_and_rounded_as_gdstk_did() {
    let scale = |metres: f64| Scale {
        factor: metres / UNIT,
        whose: "external cell ext",
    };
    let nm = |metres: f64, raw: i32| {
        scale(metres)
            .length::<()>(f64::from(raw), String::new)
            .map_err(|_| ())
    };
    // 0.1 nm: halves rounded as gdstk's product of them rounds, 2.5 nm
    // down and 4.5 nm up.
    let tenths: Vec<i32> = [5, 15, 25, -15, 35, 45, -5]
        .iter()
        .map(|&raw| nm(1e-10, raw).expect("held"))
        .collect();
    assert_eq!(tenths, [0, 1, 2, -1, 3, 5, 0]);
    // 10 nm, exactly ten times.
    assert_eq!(nm(1e-8, 13), Ok(130));
    assert_eq!(nm(1e-8, -7), Ok(-70));
    // 1 nm, exactly the raw unit, to either end of 32 bits.
    for raw in [0, 1, -1, 123_456_789, i32::MAX, i32::MIN] {
        assert_eq!(nm(1e-9, raw), Ok(raw));
    }
    // Past 32 bits, refused in words that name the cell and the place.
    match scale(1e-8).length::<()>(f64::from(i32::MAX), || {
        "a label on GDS layer 5/2".to_owned()
    }) {
        Err(Refusal::Overflow(words)) => assert_eq!(
            words,
            "external cell ext: a label on GDS layer 5/2 at 21474836470 nm, past the 32 bits \
             that a GDS coordinate holds"
        ),
        _ => panic!("held"),
    }
}

#[test]
fn an_angle_is_turned_into_radians_and_back() {
    let degrees = |value: f64| turned(Real::from_f64(value).expect("a real")).to_f64();
    // As gdstk wrote 30: 29.999999999999996.
    assert_eq!(degrees(30.0), 29.999_999_999_999_996);
    for value in [0.0, 90.0, 180.0, 270.0, 45.0] {
        assert_eq!(degrees(value), value);
    }
}

#[test]
fn a_vector_is_along_an_axis_as_gdstk_judged_it() {
    let x = (1.0, 0.0);
    let along_x = |vector: (f64, f64)| {
        let (unit, length) = normalized(vector);
        along(unit, length, x)
    };
    // Within 1e-12 of ±1 as floats near 1 fall, which isn't the exact
    // bound: 10 nm off over 7,070,640 nm is along, over 7,070,000 isn't.
    let um = |nm: f64| nm * (1e-9 / UNIT) / 7.0;
    assert!(along_x((um(7_070_640.0), um(10.0))));
    assert!(!along_x((um(7_070_000.0), um(10.0))));
    // Either way along it, and a vector of no length along every axis.
    assert!(along_x((-30.0, 0.0)));
    assert!(along_x((0.0, 0.0)));
    assert!(!along_x((30.0, 30.0)));
    let diagonal = (0.5_f64.sqrt(), 0.5_f64.sqrt());
    let (unit, length) = normalized((30.0, 30.0));
    assert!(along(unit, length, diagonal));
}

fn aref(
    columns: i16,
    rows: i16,
    origin: (i32, i32),
    columns_end: (i32, i32),
    rows_end: (i32, i32),
    angle: Option<f64>,
) -> Element {
    element(ElementKind::Reference(Reference {
        structure: "sub".to_owned(),
        transform: angle.map(|angle| Transform {
            flags: Transform::REFLECTED,
            magnification: None,
            angle: Some(Real::from_f64(angle).expect("a real")),
        }),
        origin: p(origin.0, origin.1),
        array: Some(Array {
            columns,
            rows,
            columns_end: p(columns_end.0, columns_end.1),
            rows_end: p(rows_end.0, rows_end.1),
        }),
    }))
}

/// A reference as written: its array's counts and points, where it is
/// one, and its origin.
type Written = (Option<(i16, i16, Point, Point)>, Point);

/// The references that the external `ext`, at `metres`, is written with:
/// each its array's counts and points, or its origin alone.
fn arrays(placed: Element, metres: f64) -> Vec<Written> {
    let sub = structure("sub", vec![boundary(1, &[(0, 0), (1, 0), (1, 1)])]);
    let gds = file(vec![sub, structure("ext", vec![placed])], metres);
    let written = held(vec![external("ext", gds)], 199).expect("held");
    written[0]
        .elements
        .iter()
        .map(|element| match &element.kind {
            ElementKind::Reference(r) => (
                r.array
                    .map(|a| (a.columns, a.rows, a.columns_end, a.rows_end)),
                r.origin,
            ),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_array_along_its_axes_is_one_and_others_are_each_placement() {
    // Its vectors along the axes, though its pitch is no whole unit: one
    // array, each point rounded, at 0.1 nm.
    assert_eq!(
        arrays(aref(3, 2, (5, 15), (36, 15), (5, 56), None), 1e-10),
        [(Some((3, 2, p(4, 1), p(0, 6))), p(0, 1))]
    );
    // Turned a quarter and reflected, its vectors still along its axes.
    assert_eq!(
        arrays(aref(3, 2, (5, 15), (35, 15), (5, 55), Some(90.0)), 1e-9),
        [(Some((3, 2, p(35, 15), p(5, 55))), p(5, 15))]
    );
    // Skewed: each placement, column by column, rounded, as gdstk wrote
    // them at 1 nm and at 0.1 nm.
    let skewed = |metres| arrays(aref(3, 2, (5, 15), (27, 17), (2, 38), None), metres);
    let at = |placements: &[(i32, i32)]| -> Vec<Written> {
        placements.iter().map(|&(x, y)| (None, p(x, y))).collect()
    };
    assert_eq!(
        skewed(1e-9),
        at(&[(5, 15), (3, 26), (12, 16), (11, 27), (20, 16), (18, 28)])
    );
    assert_eq!(
        skewed(1e-10),
        at(&[(0, 1), (0, 3), (1, 2), (1, 3), (2, 2), (2, 3)])
    );
    // At gdstk's cutoff, an array, as it kept it, and past it the
    // placements.
    assert_eq!(
        arrays(aref(7, 2, (0, 0), (7_070_640, 10), (0, 100), None), 1e-9).len(),
        1
    );
    assert_eq!(
        arrays(aref(7, 2, (0, 0), (7_070_000, 10), (0, 100), None), 1e-9).len(),
        14
    );
    // Off the origin, the format's vectors, ((100 - 10)/2, (0 - 20)/2) and
    // ((0 - 10)/2, (100 - 20)/2), along no axis: the last placement at
    // (50, 50), where gdstk, taking a column end of y 0 and a row end of
    // x 0 as along the axes, put it at (55, 60).
    assert_eq!(
        arrays(aref(2, 2, (10, 20), (100, 0), (0, 100), None), 1e-9),
        at(&[(10, 20), (5, 60), (55, 10), (50, 50)])
    );
    // Along a diagonal, turned by 45°, an array.
    assert_eq!(
        arrays(aref(3, 2, (0, 0), (90, 90), (-80, 80), Some(45.0)), 1e-9)[0].0,
        Some((3, 2, p(90, 90), p(-80, 80)))
    );
}

#[test]
fn elements_are_held_as_gdstk_held_them() {
    let mut label = element(ElementKind::Text(Text {
        layer: 5,
        text_type: 2,
        presentation: Some(0x0015),
        path_type: Some(1),
        width: Some(50),
        transform: Some(Transform {
            flags: 0x8006,
            magnification: Some(Real::from_f64(2.5).expect("a real")),
            angle: Some(Real::from_f64(30.0).expect("a real")),
        }),
        position: p(11, 13),
        string: "lab".to_owned(),
    }));
    label.properties = vec![
        Property {
            attribute: 7,
            value: "first".to_owned(),
        },
        Property {
            attribute: 3,
            value: "second".to_owned(),
        },
    ];
    let mut flagged = boundary(1, &[(0, 0), (10, 0), (10, 10)]);
    flagged.flags = Some(1);
    flagged.plex = Some(7);
    let elements = vec![
        flagged,
        element(ElementKind::Box(BoxElement {
            layer: 2,
            box_type: 3,
            points: vec![p(0, 0), p(4, 0), p(4, 4), p(0, 4), p(0, 0)],
        })),
        element(ElementKind::Node(Node {
            layer: 3,
            node_type: 1,
            points: vec![p(1, 1)],
        })),
        element(ElementKind::Path(gds::Path {
            layer: 4,
            datatype: 0,
            path_type: Some(2),
            width: None,
            begin_extension: Some(5),
            end_extension: Some(7),
            points: vec![p(5, 15), p(25, 15)],
        })),
        element(ElementKind::Path(gds::Path {
            layer: 4,
            datatype: 0,
            path_type: Some(4),
            width: Some(45),
            begin_extension: None,
            end_extension: Some(-15),
            points: vec![p(5, 15), p(25, 15)],
        })),
        label,
    ];
    let gds = file(vec![structure("ext", elements)], 1e-9);
    let written = held(vec![external("ext", gds)], 199).expect("held");
    let ext = &written[0];
    assert_eq!((ext.dates, ext.class), (DATES, None));
    let kinds: Vec<&ElementKind> = ext.elements.iter().map(|e| &e.kind).collect();
    // The polygon closed, without ELFLAGS or PLEX; the box a polygon on
    // its box type; the node gone.
    assert_eq!(
        points(&ext.elements[0]),
        [(0, 0), (10, 0), (10, 10), (0, 0)]
    );
    assert_eq!((ext.elements[0].flags, ext.elements[0].plex), (None, None));
    assert!(
        matches!(kinds[1], ElementKind::Boundary(b) if (b.layer, b.datatype) == (2, 3) && b.points.len() == 5)
    );
    let path = |at: usize| match kinds[at] {
        ElementKind::Path(path) => (
            path.path_type,
            path.width,
            path.begin_extension,
            path.end_extension,
        ),
        other => panic!("{other:?}"),
    };
    // A path's type and width always, its extensions only for type 4.
    assert_eq!(path(2), (Some(2), Some(0), None, None));
    assert_eq!(path(3), (Some(4), Some(45), Some(0), Some(-15)));
    let ElementKind::Text(text) = kinds[4] else {
        panic!("{:?}", kinds[4]);
    };
    // Its anchor but not its font, no path type nor width, its reflection
    // but not its absolute bits, its angle turned.
    assert_eq!(
        (text.presentation, text.path_type, text.width),
        (Some(0x5), None, None)
    );
    let transform = text.transform.expect("a transform");
    assert_eq!(transform.flags, Transform::REFLECTED);
    assert_eq!(transform.magnification.map(Real::to_f64), Some(2.5));
    assert_eq!(
        transform.angle.map(Real::to_f64),
        Some(29.999_999_999_999_996)
    );
    // Its properties reversed.
    let attributes: Vec<i16> = ext.elements[4]
        .properties
        .iter()
        .map(|q| q.attribute)
        .collect();
    assert_eq!(attributes, [3, 7]);
    assert_eq!(kinds.len(), 5);
}

fn path_element(path_type: Option<i16>, width: Option<i32>, points: &[(i32, i32)]) -> Element {
    element(ElementKind::Path(gds::Path {
        layer: 4,
        datatype: 0,
        path_type,
        width,
        begin_extension: Some(5),
        end_extension: Some(-15),
        points: points.iter().map(|&(x, y)| p(x, y)).collect(),
    }))
}

fn held_path(element: Element, metres: f64) -> gds::Path {
    let written = held(
        vec![external(
            "ext",
            file(vec![structure("ext", vec![element])], metres),
        )],
        199,
    )
    .expect("held");
    match &written[0].elements[0].kind {
        ElementKind::Path(path) => path.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_paths_type_and_points_are_as_gdstk_wrote_them() {
    // Types 0, 1 and 2 as they are, and any other, 3 or -1, read as 4's
    // ends, with its extensions.
    for (given, written) in [(Some(3), 4), (Some(-1), 4), (Some(1), 1), (None, 0)] {
        let path = held_path(path_element(given, Some(10), &[(0, 0), (100, 0)]), 1e-9);
        let extensions = (path.begin_extension, path.end_extension);
        assert_eq!(path.path_type, Some(written), "{given:?}");
        let kept = if written == 4 {
            (Some(5), Some(-15))
        } else {
            (None, None)
        };
        assert_eq!(extensions, kept, "{given:?}");
    }
    // A step of one database unit from the last point kept is dropped, as
    // gdstk's tolerance, a unit, held it shorter in its floats; one of two
    // isn't.
    let points =
        |path: gds::Path| -> Vec<(i32, i32)> { path.points.iter().map(|q| (q.x, q.y)).collect() };
    let stepped = held_path(
        path_element(Some(0), Some(10), &[(0, 9), (0, 10), (100, 10)]),
        1e-9,
    );
    assert_eq!(points(stepped), [(0, 9), (100, 10)]);
    let wider = held_path(
        path_element(Some(0), Some(10), &[(0, 8), (0, 10), (100, 10)]),
        1e-9,
    );
    assert_eq!(points(wider), [(0, 8), (0, 10), (100, 10)]);
}

#[test]
fn a_cell_comes_with_what_it_places_and_a_name_is_its_last_structure() {
    let first_leaf = structure("leaf", vec![boundary(1, &[(0, 0), (1, 0), (1, 1)])]);
    let leaf = structure("leaf", vec![boundary(2, &[(0, 0), (2, 0), (2, 2)])]);
    let mid = structure("mid", vec![sref("leaf", 0, 0)]);
    let other = structure("other", vec![]);
    let ext = structure("ext", vec![sref("mid", 0, 0), sref("leaf", 5, 5)]);
    let gds = file(vec![first_leaf, mid, leaf, other, ext], 1e-9);
    let written = held(vec![external("ext", gds)], 199).expect("held");
    let names: Vec<&str> = written.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["ext", "mid", "leaf"]);
    assert_eq!(
        points(&written[2].elements[0]),
        [(0, 0), (2, 0), (2, 2), (0, 0)]
    );
}

#[test]
fn refusals_in_the_pythons_words_and_where_gdstk_kept_what_no_file_holds() {
    let ok = |name: &str, elements: Vec<Element>| file(vec![structure(name, elements)], 1e-9);
    let refused = |cells: Vec<Cell>, most: usize| held(cells, most).expect_err("refused");
    let mut misnamed = external("ext", ok("ext", vec![]));
    if let Some(cell::Body::ExternalGds(gds)) = &mut misnamed.body {
        gds.cell = "other".to_owned();
    }
    assert_eq!(
        refused(vec![misnamed], 199),
        "external cell other must be named ext"
    );
    assert_eq!(
        refused(vec![external("ext", ok("other", vec![]))], 199),
        "the GDS of external cell ext has no cell ext"
    );
    assert_eq!(
        refused(
            vec![external("ext", ok("ext", vec![sref("gone", 0, 0)]))],
            199
        ),
        "external cell ext refers to a missing cell"
    );
    let cycle = file(
        vec![
            structure("ext", vec![sref("sub", 0, 0)]),
            structure("sub", vec![sref("ext", 0, 0)]),
        ],
        1e-9,
    );
    assert_eq!(
        refused(vec![external("ext", cycle)], 199),
        "the GDS of external cell ext has a cell that places itself: ext"
    );
    // Two cells drawn elsewhere that place one of a name, and one that
    // places a cell named like another of the library's.
    let via = |name: &str| {
        file(
            vec![
                structure("via", vec![]),
                structure(name, vec![sref("via", 0, 0)]),
            ],
            1e-9,
        )
    };
    assert_eq!(
        refused(vec![external("b", via("b")), external("a", via("a"))], 199),
        "two cells are named via"
    );
    let drawn = Cell {
        name: "via".to_owned(),
        body: Some(cell::Body::Geometry(Box::default())),
        ..Default::default()
    };
    assert_eq!(
        refused(vec![external("a", via("a")), drawn], 199),
        "two cells are named via"
    );
    // A polygon of more vertices than the file's have, its closing point
    // aside, refused where they are cut, and written whole where not.
    let ring = |count: i32| -> Vec<(i32, i32)> { (0..count).map(|k| (k, k * k % 97)).collect() };
    let mut closed = ring(200);
    closed.push(closed[0]);
    let big = ok("ext", vec![boundary(1, &closed)]);
    assert_eq!(
        refused(vec![external("ext", big.clone())], 199),
        "external cell ext: its polygon on GDS layer 1/0 has 200 vertices, more than the 199 \
         that a polygon of the file has, and a cell drawn elsewhere's polygons aren't cut \
         into pieces"
    );
    assert_eq!(
        points(&held(vec![external("ext", big)], 0).expect("held")[0].elements[0]).len(),
        201
    );
    let mut nearly = ring(199);
    nearly.push(nearly[0]);
    assert!(
        held(
            vec![external("ext", ok("ext", vec![boundary(1, &nearly)]))],
            199
        )
        .is_ok()
    );
    // Two of the file's cells that collide with the library's: the first
    // met, walking the references depth first in the file's order.
    let drawn = |name: &str| Cell {
        name: name.to_owned(),
        body: Some(cell::Body::Geometry(Box::default())),
        ..Default::default()
    };
    let colliding = file(
        vec![
            structure("ext", vec![sref("child", 0, 0), sref("top", 0, 0)]),
            structure("top", vec![]),
            structure("child", vec![]),
        ],
        1e-9,
    );
    assert_eq!(
        refused(
            vec![external("ext", colliding), drawn("child"), drawn("top")],
            199
        ),
        "two cells are named child"
    );
    // A polygon of fewer than 3 vertices, its closing point aside.
    assert_eq!(
        refused(
            vec![external(
                "ext",
                ok("ext", vec![boundary(1, &[(0, 0), (5, 0), (0, 0)])])
            )],
            199
        ),
        "external cell ext: its polygon on GDS layer 1/0 has 2 vertices, fewer than the 3 \
         that a polygon has"
    );
    // A path's width of -2^31, whose magnitude 32 bits don't hold.
    assert_eq!(
        refused(
            vec![external(
                "ext",
                ok(
                    "ext",
                    vec![path_element(Some(0), Some(i32::MIN), &[(0, 0), (9, 0)])]
                )
            )],
            199
        ),
        "external cell ext: a path on GDS layer 4/0 of width -2147483648, whose magnitude no \
         width of 32 bits holds"
    );
    // An array whose placements would take more of the file than they
    // may.
    let wide = ok(
        "ext",
        vec![aref(
            32767,
            32767,
            (0, 0),
            (32767, 32767),
            (-32767, 32767),
            None,
        )],
    );
    let sub = file(
        vec![
            structure("sub", vec![]),
            gds::read(&wide).expect("read").structures[0].clone(),
        ],
        1e-9,
    );
    let words = refused(vec![external("ext", sub)], 199);
    assert!(
        words.starts_with(
            "external cell ext: an array of 32767 columns and 32767 rows of sub, whose vectors \
             lie along neither axis of the cell that it places, would be written as \
             1073676289 references of 30062936092 bytes, more than the 67108864 left"
        ),
        "{words}"
    );
    // An array of no column.
    let none = ok("ext", vec![aref(0, 2, (0, 0), (0, 0), (0, 40), None)]);
    let sub = file(
        vec![
            structure("sub", vec![]),
            gds::read(&none).expect("read").structures[0].clone(),
        ],
        1e-9,
    );
    assert_eq!(
        refused(vec![external("ext", sub)], 199),
        "external cell ext: an array of 0 columns and 2 rows of sub, where an array has one \
         of each at least"
    );
    // A unit that isn't a length.
    let mut nothing = ok("ext", vec![]);
    let at = nothing
        .windows(4)
        .position(|window| window == [0x00, 0x14, 0x03, 0x05])
        .expect("UNITS");
    nothing[at + 12..at + 20].fill(0);
    assert_eq!(
        refused(vec![external("ext", nothing)], 199),
        "the GDS of external cell ext: its database unit, 0 m, isn't a length"
    );
    // A NUL inside a property's value, named by its cell and its property.
    let mut valued = boundary(1, &[(0, 0), (1, 0), (1, 1)]);
    valued.properties.push(Property {
        attribute: 3,
        value: "AxB".to_owned(),
    });
    let mut nul = ok("ext", vec![valued]);
    let at = nul
        .windows(3)
        .position(|window| window == b"AxB")
        .expect("the value");
    nul[at + 1] = 0;
    let words = refused(vec![external("ext", nul)], 199);
    assert!(
        words.starts_with(
            "the GDS of external cell ext: not a GDS file: PROPVALUE of property 3 of a \
             BOUNDARY in structure `ext` has a NUL inside its text"
        ),
        "{words}"
    );
}
