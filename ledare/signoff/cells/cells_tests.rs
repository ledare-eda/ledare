//! The taps' checks read of cells made up for them, on gf180mcuD's rules:
//! a transistor's fingers, tap distance, tap contacts and butted taps read
//! of its library; fingers that aren't the circuit's; and, given as data,
//! what the checks' Python tests give as made-up fingers (tap_checks_test.py,
//! tap_distance_test.py's tie), which the modules' Python path held alone
//! until the Rust path read them.

use buffa::MessageField;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Rect as RectMessage, Shape as ShapeMessage, cell,
};
use circuit_rust_proto::ledare::{Device, Module, Netlist};
use signoff_rust_proto::ledare::{
    TapContactArea, butted_taps as butted_answer, tap_contacts as contacts_answer,
};

use super::*;

/// gf180mcuD's descriptor, as the build compiled it.
fn gf180() -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, r: Rect, net: &str) -> ShapeMessage {
    ShapeMessage {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An NMOS finger of gate g between its source s and drain d, along y, in
/// the top's own drawing, and a substrate tap with its contact.
fn transistor() -> Vec<ShapeMessage> {
    vec![
        shape("diff", rect(0, 0, 500, 1000), "s"),
        shape("diff", rect(500, 0, 700, 1000), ""),
        shape("diff", rect(700, 0, 1200, 1000), "d"),
        shape("poly", rect(500, -300, 700, 1300), "g"),
        shape("nplus", rect(-100, -100, 1300, 1100), ""),
        shape("tap", rect(0, 3000, 500, 3500), "s"),
        shape("pplus", rect(-100, 2900, 600, 3600), ""),
        shape("contact", rect(150, 3150, 370, 3370), "s"),
    ]
}

fn mosfet(name: &str, class: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "s".to_string(),
            device_class: class.to_string(),
            finger_width_nm: 1000,
            length_nm: 200,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn package(modules: Vec<(&str, Vec<Device>)>) -> Package {
    Package {
        top: "top".to_string(),
        modules: modules
            .into_iter()
            .map(|(name, devices)| Module {
                name: name.to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices,
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn cells(shapes: Vec<ShapeMessage>, circuit: Package) -> Cells {
    let library = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Cells::read(
        library.encode_to_vec(),
        circuit.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read")
}

fn contacts_hazard(fraction: f64) -> TapContacts {
    TapContacts {
        answer: Some(contacts_answer::Answer::Limits(Box::new(TapContactArea {
            at_least_fraction: fraction,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A transistor's finger read of its library, and each of the taps'
/// checks of it: its tap distance by the descriptor's answer, its region's
/// contacts against its channel, and the butted taps, which hold the
/// device at its row's ends.
#[test]
fn a_transistor_s_taps_are_read_of_its_library() {
    let read = cells(
        transistor(),
        package(vec![("top", vec![mosfet("M1", "core")])]),
    );
    let found = read.fingers().expect("the fingers are the circuit's");
    // Each finger's diffusion by its place among the cell's every shape.
    assert_eq!(
        (found[0].source_diffusion, found[0].drain_diffusion),
        (0, 2)
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].device.as_str(), found[0].channel),
        ("M1", rect(500, 0, 700, 1000))
    );
    assert_eq!(found[0].diffusion, rect(0, 0, 1200, 1000));
    let distance = read.tap_distance().unwrap();
    assert_eq!(distance.len(), 1);
    assert_eq!(distance[0].item, "M1");
    let contacts = read
        .tap_contacts(&contacts_hazard(0.03), true, &signoff_items::Ascii)
        .unwrap();
    assert_eq!(contacts.len(), 1);
    let butted = ButtedTaps {
        answer: Some(butted_answer::Answer::Limits(Default::default())),
        ..Default::default()
    };
    assert!(read.butted_taps(&butted).is_ok());
    assert_eq!(read.butted_held(), Ok(1));
}

/// A cell whose module the circuit doesn't have: its fingers aren't the
/// circuit's, in fingers.py's FingerError's words, and each check that reads
/// them refuses so, after its answer.
#[test]
fn fingers_that_aren_t_the_circuit_s_are_refused() {
    let read = cells(transistor(), package(vec![]));
    let Err(Failure::Fingers(error)) = read.fingers() else {
        panic!("the fingers aren't the circuit's");
    };
    assert_eq!(
        error.to_string(),
        "top: its fingers aren't the schematic's MOSFETs':\n  top: the circuit has no module top"
    );
    assert_eq!(read.butted_held(), Err(Failure::Fingers(error.clone())));
    assert_eq!(
        read.tap_contacts(&contacts_hazard(0.03), false, &signoff_items::Ascii),
        Err(Failure::Fingers(error))
    );
    assert_eq!(
        read.tap_contacts(&TapContacts::default(), false, &signoff_items::Ascii),
        Ok(vec![])
    );
}

/// A shape moved past 64 bits is refused where the taps are drawn, when the
/// cells are read.
#[test]
fn a_shape_past_64_bits_is_refused_where_the_taps_are_drawn() {
    let far = CellMessage {
        name: "far".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("diff", rect(1 << 62, 0, (1 << 62) + 1, 1), "")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![cell_rust_proto::ledare::Placement {
                name: "X0".to_string(),
                cell: "far".to_string(),
                x: 1 << 62,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![top, far],
        ..Default::default()
    };
    let read = Cells::read(
        library.encode_to_vec(),
        package(vec![]).encode_to_vec(),
        &gf180().encode_to_vec(),
    );
    assert_eq!(read.err(), Some(Failure::Overflow));
}

fn finger(device: &str) -> tap_distance::Finger {
    tap_distance::Finger {
        path: String::new(),
        device: device.to_string(),
        diffusion: rect(0, 0, 1000, 1000),
    }
}

/// A run of a core and a thick-oxide device whose rules tie, given as data
/// with a measure that ties them (tap_distance_test.py's `TieTest`): the
/// core's holds it, the first by name, whose words name its space to an
/// n-well.
#[test]
fn classes_that_tie_take_the_first_by_name() {
    let fingers = [finger("MA"), finger("MB")];
    let read = package(vec![(
        "top",
        vec![mosfet("MA", "core"), mosfet("MB", "thick_oxide")],
    )]);
    let top = [tap_distance::Cell {
        name: "top".to_string(),
        dummies: vec![],
        instances: vec![],
    }];
    let measure = |_: &Rect, class: &str| {
        Ok(tap_distance::Measured {
            distance: 5000.0,
            x: 0.0,
            y: 0.0,
            limit: 15000,
            well_space: (class == "core").then_some(500.0),
            within: (class == "core").then_some(50000),
        })
    };
    let found = tap_distance_of(&fingers, &top, &read, measure, "", false).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].context, taps::describe_space(500.0, 50000));
    assert_eq!(found[0].well_space_um, Some(0.5));
}

/// A cell placed within itself (tap_checks_test.py), given as data: refused
/// as the Python's RecursionError, before any run is measured, as the
/// Python read the classes before the drawing.
#[test]
fn a_cell_placed_within_itself_is_refused_before_any_run_is_measured() {
    let cells = [
        tap_distance::Cell {
            name: "top".to_string(),
            dummies: vec![],
            instances: vec![("X1".to_string(), 1)],
        },
        tap_distance::Cell {
            name: "child".to_string(),
            dummies: vec![],
            instances: vec![("X2".to_string(), 0)],
        },
    ];
    let read = package(vec![("top", vec![mosfet("M1", "core")])]);
    let mut measured = 0;
    let found = tap_distance_of(
        &[finger("M1")],
        &cells,
        &read,
        |_, _| {
            measured += 1;
            Err(TapError::Tech(tech::Error::NoGrid))
        },
        "",
        false,
    );
    assert_eq!(found, Err(Failure::Cycle));
    assert_eq!(measured, 0);
}

/// The most digits that Python's `int` reads by default.
struct PythonLimit;

impl Digits for PythonLimit {
    fn decimal(&self, _: char) -> Option<u8> {
        None
    }

    fn digit(&self, _: char) -> bool {
        false
    }

    fn max_digits(&self) -> usize {
        4300
    }
}

/// A device's name whose digits are past Python's limit (tap_checks_test.py),
/// given as data: the part that Python's `int` refuses, whose ValueError the
/// binding raises in Python's words.
#[test]
fn a_name_past_python_s_digits_is_refused() {
    let digits = "1".repeat(4301);
    let fingers = [tap_contacts::Finger {
        path: String::new(),
        device: format!("M{digits}"),
        channel: rect(0, 0, 1000, 1000),
        region: Some(0),
    }];
    let found = tap_contacts_of(&fingers, &[], &contacts_hazard(0.03), false, &PythonLimit);
    assert_eq!(found, Err(Failure::NotAnInt(NotAnInt(digits))));
}

fn library_of(shapes: Vec<ShapeMessage>) -> Vec<u8> {
    Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

/// A circuit whose bytes don't encode back to themselves, as an unknown
/// field's varint of two bytes for one that protobuf keeps: refused where
/// fingers.py first read it, when the fingers are first asked for, in its
/// words, not when the cells are read; and a shape past 64 bits refused
/// first, where the taps are drawn, whatever the circuit holds.
#[test]
fn the_circuit_is_read_where_fingers_py_read_it() {
    let mut circuit = package(vec![("top", vec![mosfet("M1", "core")])]).encode_to_vec();
    circuit.extend([0xa0, 0x06, 0x81, 0x00]);
    let read = Cells::read(library_of(transistor()), circuit, &gf180().encode_to_vec())
        .expect("the cells read");
    let refused = Failure::Unread(
        "package's bytes don't decode and encode back to themselves, as protobuf's serializer writes them".to_string(),
    );
    assert_eq!(read.fingers().err(), Some(refused.clone()));
    assert_eq!(read.butted_held(), Err(refused));
    let far = Library {
        top: "top".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![cell_rust_proto::ledare::Placement {
                        name: "X0".to_string(),
                        cell: "far".to_string(),
                        x: 1 << 62,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "far".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape("diff", rect(1 << 62, 0, (1 << 62) + 1, 1), "")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    // The circuit's field of number 1 in the wrong wire type.
    let wrong = vec![0x08, 0x01];
    assert_eq!(
        Cells::read(far.encode_to_vec(), wrong, &gf180().encode_to_vec()).err(),
        Some(Failure::Overflow)
    );
}

/// A transistor among a thousand shapes on layers that the recognition
/// doesn't read: only its own five shapes are kept for it, and none once it
/// has read them, where every shape's flat record was kept as long as the
/// cells.
#[test]
fn the_recognition_keeps_its_own_shapes_until_it_reads_them() {
    let mut shapes = transistor();
    for i in 0..1000 {
        shapes.push(shape("m1", rect(i * 1000, 5000, i * 1000 + 500, 5500), "w"));
    }
    let read = Cells::read(
        library_of(shapes),
        package(vec![("top", vec![mosfet("M1", "core")])]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    // Its diffusion, channel, poly and implant, and the tap's implant.
    assert_eq!(read.kept(), 6);
    assert_eq!(read.fingers().map(<[Found]>::len), Ok(1));
    assert_eq!(read.kept(), 0);
    assert_eq!(read.butted_held(), Ok(1));
}
