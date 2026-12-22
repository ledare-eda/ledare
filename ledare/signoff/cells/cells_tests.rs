// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The taps' checks read of cells made up for them, on gf180mcuD's rules:
//! a transistor's fingers, tap distance, tap contacts and butted taps read
//! of its library; fingers that aren't the circuit's; and, given as data,
//! what the checks' Python tests gave as made-up fingers (tap_checks_test.py,
//! tap_distance_test.py's tie, before step 15j moved them), which the
//! modules' Python path held alone until the Rust path read them.

use buffa::MessageField;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Rect as RectMessage, RowGroup, Shape as ShapeMessage,
    SubcellScope, TransistorRow, cell,
};
use circuit_rust_proto::ledare::{Device, Module, Netlist, device, module};
use signoff_rust_proto::ledare::{
    TapContactArea, butted_taps as butted_answer, tap_contacts as contacts_answer,
};

use super::*;

#[path = "advice_validation_tests.rs"]
mod advice_validation;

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
    cells_on(shapes, circuit, &gf180())
}

/// The cells of `shapes`, whose circuit is `circuit`, on `pdk`'s rules.
fn cells_on(shapes: Vec<ShapeMessage>, circuit: Package, pdk: &Pdk) -> Cells {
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
        &pdk.encode_to_vec(),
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
    let contacts = read.tap_contacts(&contacts_hazard(0.03), true).unwrap();
    assert_eq!(contacts.len(), 1);
    // A hazard that the PDK leaves unanswered: no finding.
    assert_eq!(
        read.tap_contacts(&TapContacts::default(), false),
        Ok(Vec::new())
    );
    let butted = ButtedTaps {
        answer: Some(butted_answer::Answer::Limits(Default::default())),
        ..Default::default()
    };
    assert!(read.butted_taps(&butted).is_ok());
    assert_eq!(read.butted_held(), Ok(1));
}

/// A descriptor that answers the tap distance by figures but holds none: the
/// transistor's tap distance refused in the layout's rules' words, as the
/// layout's TechError, which the program reports so. tap_checks_test.py held
/// the binding's raise of the class that it was given, in the words of the
/// layout's own limit (`taps.limit`), until step 15j deleted the binding.
#[test]
fn a_tap_distance_of_no_figure_is_the_layouts_tech_error() {
    let mut pdk = gf180();
    let hazard = pdk
        .signoff
        .get_or_insert_default()
        .tap_distance
        .get_or_insert_default();
    hazard.answer = Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(
        Box::default(),
    ));
    let read = cells_on(
        transistor(),
        package(vec![("top", vec![mosfet("M1", "core")])]),
        &pdk,
    );
    let words = "gf180mcuD's tap distance (signoff.tap_distance) has empty figures; this \
                 reader requires figures";
    let failure = read.tap_distance().expect_err("no figure");
    assert_eq!(
        failure,
        Failure::Tech(tech::Error::Rules(words.to_string()))
    );
    assert_eq!(
        failure.python(),
        ("ledare.layout.tech.TechError", words.to_string())
    );
}

/// An empty top whose circuit has no module, of a tap contacts hazard that
/// the PDK leaves unanswered: nothing found, as the answer is read before
/// the circuit, which has no module of the cell.
#[test]
fn an_unanswered_tap_contacts_hazard_reads_no_circuit() {
    let read = cells(Vec::new(), package(vec![]));
    assert_eq!(
        read.tap_contacts(&TapContacts::default(), false),
        Ok(Vec::new())
    );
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
        read.tap_contacts(&contacts_hazard(0.03), false),
        Err(Failure::Fingers(error))
    );
    assert_eq!(
        read.tap_contacts(&TapContacts::default(), false),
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

/// A device's name with more than 4,300 digits orders in ASCII natural order
/// without failing.
#[test]
fn a_name_with_many_digits_succeeds() {
    let digits = "1".repeat(4301);
    let fingers = [tap_contacts::Finger {
        path: String::new(),
        device: format!("M{digits}"),
        channel: rect(0, 0, 1000, 1000),
        region: Some(0),
    }];
    let found = tap_contacts_of(&fingers, &[], &contacts_hazard(0.03), false);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, format!("n-well of M{digits}"));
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

fn single_cuts(nets: &[&str], why: &str, at: &[&str]) -> parameters_rust_proto::ledare::SingleCuts {
    parameters_rust_proto::ledare::SingleCuts {
        nets: nets.iter().map(|n| n.to_string()).collect(),
        why: Some(why.to_string()),
        at: at.iter().map(|n| n.to_string()).collect(),
        ..Default::default()
    }
}

fn redundant_hazard(cuts: &[&str]) -> RedundantCuts {
    use signoff_rust_proto::ledare::{RedundantCutRules, redundant_cuts as answer};
    RedundantCuts {
        answer: Some(answer::Answer::Limits(Box::new(RedundantCutRules {
            cuts: cuts.iter().map(|c| c.to_string()).collect(),
            ..Default::default()
        }))),
        source: "a test's".to_string(),
        ..Default::default()
    }
}

/// A via1 between m1 and m2 of net a, alone, whose cell states that a keeps
/// single cuts: the stated single cut is its answer, by item and reason; and
/// a cut layer that the rules don't have is refused in the rules' words.
#[test]
fn a_stated_single_cut_is_its_answer() {
    let shapes = vec![
        shape("m1", rect(0, 0, 1000, 1000), "a"),
        shape("via1", rect(370, 370, 630, 630), "a"),
        shape("m2", rect(0, 0, 1000, 1000), "a"),
    ];
    let library = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                single_cuts: vec![single_cuts(&["a"], "a test's reason", &[])],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = Cells::read(
        library.encode_to_vec(),
        package(vec![("top", vec![])]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read.redundant_cuts(&redundant_hazard(&["via1"])).unwrap();
    assert!(found.is_empty());
    assert_eq!(stated.len(), 1);
    assert_eq!(
        (
            stated[0].item.as_str(),
            stated[0].cuts,
            stated[0].why.as_str()
        ),
        ("a: via1", 1, "a test's reason")
    );
    assert_eq!(
        read.redundant_cuts(&redundant_hazard(&["via1", "no_such_cut"])),
        Err(Failure::Tech(tech::Error::Rules(
            "gf180mcuD has no cut layer 'no_such_cut'".to_string()
        )))
    );
    assert_eq!(
        read.redundant_cuts(&RedundantCuts::default()),
        Ok((vec![], vec![]))
    );
}

/// A leaf whose named via's cut its placement in a middle cell moves past
/// 64 bits, though the middle cell's placement in the top brings it back:
/// refused, as `Cell.flat` moves a shape a level at a time, where composing
/// the placements first would not have been.
#[test]
fn a_named_cut_moved_past_64_bits_at_a_level_is_refused() {
    let far = i64::MAX - 5;
    let leaf = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            single_cuts: vec![single_cuts(&[], "named", &["va"])],
            named_cuts: vec![cell_rust_proto::ledare::NamedCut {
                via: "va".to_string(),
                cut: MessageField::some(shape("via1", rect(10, 0, 270, 260), "a")),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let placed = |name: &str, cell: &str, x: i64| cell_rust_proto::ledare::Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        ..Default::default()
    };
    let geometry = |placements| {
        Some(cell::Body::Geometry(Box::new(Geometry {
            placements,
            ..Default::default()
        })))
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: geometry(vec![placed("X1", "mid", -far)]),
                ..Default::default()
            },
            CellMessage {
                name: "mid".to_string(),
                body: geometry(vec![placed("X2", "leaf", far)]),
                ..Default::default()
            },
            leaf,
        ],
        ..Default::default()
    };
    let read = Cells::read(
        library.encode_to_vec(),
        package(vec![]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    assert_eq!(
        read.redundant_cuts(&redundant_hazard(&["via1"])),
        Err(Failure::Overflow)
    );
}

fn coverage(limit: f64) -> Ranking<'static> {
    static HAZARD: std::sync::OnceLock<ContactCoverage> = std::sync::OnceLock::new();
    Ranking {
        limit,
        unit: "squares",
        context: String::new(),
        hazard: HAZARD.get_or_init(ContactCoverage::default),
    }
}

fn run(x: f64) -> contact_coverage::Run {
    contact_coverage::Run {
        length: 0.0,
        squares: 0.0,
        x,
        y: 0.0,
    }
}

/// The contact coverage's ranking of items' values against a figure, given
/// as data: the worst first and then by item; a figure of 0 the Python's
/// float division by zero where an item is measured, and none where none
/// is; a NaN figure, which makes every ratio NaN, keeping the items' order,
/// as Python's comparisons of NaNs, all false, keep it.
#[test]
fn the_contact_coverage_ranks_as_python_sorts() {
    let measured = || {
        vec![
            ("c: m1".to_owned(), run(1.0), 2.0),
            ("a: m1".to_owned(), run(2.0), 3.0),
            ("b: m1".to_owned(), run(3.0), 2.0),
        ]
    };
    let items = |found: Vec<SignoffFinding>| found.into_iter().map(|f| f.item).collect::<Vec<_>>();
    assert_eq!(
        items(ranked(measured(), &coverage(1.0), true).unwrap()),
        ["a: m1", "b: m1", "c: m1"]
    );
    assert_eq!(
        items(ranked(measured(), &coverage(2.5), false).unwrap()),
        ["a: m1"]
    );
    assert_eq!(
        items(ranked(measured(), &coverage(10.0), false).unwrap()),
        ["a: m1"]
    );
    assert_eq!(
        ranked(measured(), &coverage(0.0), true),
        Err(Failure::ZeroDivision)
    );
    assert_eq!(
        ranked(measured(), &coverage(-0.0), true),
        Err(Failure::ZeroDivision)
    );
    assert_eq!(ranked(vec![], &coverage(0.0), true), Ok(vec![]));
    assert_eq!(
        items(ranked(measured(), &coverage(f64::NAN), true).unwrap()),
        ["c: m1", "a: m1", "b: m1"]
    );
    assert_eq!(
        items(ranked(measured(), &coverage(f64::NAN), false).unwrap()),
        ["c: m1"]
    );
    let found = ranked(measured(), &coverage(f64::INFINITY), true).unwrap();
    assert_eq!(items(found.clone()), ["a: m1", "b: m1", "c: m1"]);
    assert!(found.iter().all(|f| f.ratio == 0.0));
    assert_eq!(found[0].x_um, Some(0.002));
}

fn geometry_cell(name: &str, geometry: Geometry) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

fn placing(name: &str, cell: &str) -> cell_rust_proto::ledare::Placement {
    cell_rust_proto::ledare::Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        ..Default::default()
    }
}

fn cells_of(cells: Vec<CellMessage>) -> Cells {
    let library = Library {
        top: cells[0].name.clone(),
        cells,
        ..Default::default()
    };
    Cells::read(
        library.encode_to_vec(),
        package(vec![("top", vec![])]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read")
}

/// A chain of 2,000 cells, each placing the next, none stating single cuts:
/// the statements' walk keeps none and makes no path's text, where holding
/// each frame's path and each visit's empty statement held paths whose
/// lengths add up as the square of the chain's depth.
#[test]
fn a_deep_chain_that_states_nothing_makes_no_path() {
    let depth = 2000;
    let mut chain = vec![geometry_cell(
        "top",
        Geometry {
            placements: vec![placing("abcdefgh", "c0")],
            ..Default::default()
        },
    )];
    for k in 0..depth {
        let placements = if k + 1 < depth {
            vec![placing("abcdefgh", &format!("c{}", k + 1))]
        } else {
            vec![]
        };
        chain.push(geometry_cell(
            &format!("c{k}"),
            Geometry {
                placements,
                ..Default::default()
            },
        ));
    }
    let read = cells_of(chain);
    PATH_BYTES.with(|made| made.set(0));
    let said = read.statements().unwrap();
    assert!(said.stated.is_empty() && said.named.is_empty());
    assert_eq!(PATH_BYTES.with(std::cell::Cell::get), 0);
}

/// A statement of a cell at the path "a/b", and a later visit of that path,
/// "a" placing "b", that states none: the later clears it, as the Python's
/// later dict replaced the earlier; in the other order the statement stands.
#[test]
fn a_later_visit_of_a_path_clears_what_it_stated() {
    let stating = geometry_cell(
        "stating",
        Geometry {
            single_cuts: vec![single_cuts(&["a"], "kept", &[])],
            ..Default::default()
        },
    );
    let quiet = geometry_cell("quiet", Geometry::default());
    let a = geometry_cell(
        "a",
        Geometry {
            placements: vec![placing("b", "quiet")],
            ..Default::default()
        },
    );
    for (order, stands) in [(["a/b", "a"], false), (["a", "a/b"], true)] {
        let placements = order
            .iter()
            .map(|name| placing(name, if *name == "a" { "a" } else { "stating" }))
            .collect();
        let top = geometry_cell(
            "top",
            Geometry {
                placements,
                ..Default::default()
            },
        );
        let read = cells_of(vec![top, a.clone(), stating.clone(), quiet.clone()]);
        let said = read.statements().unwrap();
        let key = ("a/b".to_owned(), String::new());
        assert_eq!(said.stated.contains_key(&key), stands, "{order:?}");
    }
}

/// A thousand shapes of the top's own on a layer that the contact coverage
/// doesn't read, beside an m1 line: the check keeps the line alone, and one
/// path for all of the top's own shapes, where keeping every shape flat
/// kept the thousand, each with its own empty path.
#[test]
fn a_check_of_the_conductors_keeps_its_own_layers() {
    use signoff_rust_proto::ledare::{
        ConductorSquares, ContactCoverageRules, contact_coverage as answer,
    };
    let mut shapes: Vec<ShapeMessage> = (0..1000)
        .map(|i| shape("m5", rect(i * 1000, 5000, i * 1000 + 500, 5500), "w"))
        .collect();
    shapes.push(shape("m1", rect(0, 0, 280, 3000), "n"));
    shapes.push(shape("m1", rect(1000, 0, 1280, 3000), "n"));
    let read = cells_of(vec![geometry_cell(
        "top",
        Geometry {
            shapes,
            ..Default::default()
        },
    )]);
    let hazard = ContactCoverage {
        answer: Some(answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 1000,
            conductors: vec![ConductorSquares {
                layer: "m1".to_string(),
                at_most_squares: 3.0,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    PATHS.with(|made| made.set(0));
    let found = read.contact_coverage(&hazard, true, false).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(KEPT.with(std::cell::Cell::get), 2);
    assert_eq!(PATHS.with(std::cell::Cell::get), 1);
}

/// A group of an unknown field, 100, that holds a varint of field 1, as a
/// serializer keeps one that it read: its start, its field and its end.
const GROUP: [u8; 6] = [0xa3, 0x06, 0x08, 0x01, 0xa4, 0x06];

/// A descriptor whose unknown fields hold a group, after its layout rules
/// or before them, one within another among them, reads its rules as the
/// passives' units read them of `tech.rules` (commit a0fb89d29); and a group
/// that its fields don't close, or close by another's number, which no
/// serializer writes, reads none.
#[test]
fn a_group_beside_the_layout_rules_keeps_them_read() {
    let descriptor = gf180().encode_to_vec();
    assert!(rules_read(&descriptor));
    let after = [&descriptor[..], &GROUP].concat();
    assert!(rules_read(&after));
    let nested = [0xa3, 0x06, 0xab, 0x06, 0x08, 0x01, 0xac, 0x06, 0xa4, 0x06];
    let before = [&nested[..], &descriptor].concat();
    assert!(rules_read(&before));
    assert!(!rules_read(&[&descriptor[..], &GROUP[..2]].concat()));
    assert!(!rules_read(
        &[&descriptor[..], &[0xa3, 0x06, 0xac, 0x06]].concat()
    ));
}

/// Whether layout rules that hold a group read, as buffa reads them.
const RULES_WITH_A_GROUP: bool = true;

/// A group within the layout rules, which the passives' units read as
/// `tech.rules.SerializeToString()` kept it: read as their binding read it.
#[test]
fn a_group_within_the_layout_rules_reads_as_the_binding_read_it() {
    let mut pdk = gf180();
    let layout = [&pdk.layout.encode_to_vec()[..], &GROUP].concat();
    pdk.layout = MessageField::none();
    let mut descriptor = pdk.encode_to_vec();
    descriptor.push(((LAYOUT_FIELD << 3) | 2) as u8);
    let mut length = layout.len();
    while length >= 0x80 {
        descriptor.push((length as u8) | 0x80);
        length >>= 7;
    }
    descriptor.push(length as u8);
    descriptor.extend(&layout);
    assert_eq!(rules_read(&descriptor), RULES_WITH_A_GROUP);
}

/// A matched NMOS finger along y, `name`, at `x`, its source's contacts,
/// the upper drawn first, each in m1 that reaches 10 nm past it.
fn matched_finger(name: &str, x: i64) -> Vec<ShapeMessage> {
    let net = |terminal: &str| format!("{terminal}_{name}");
    let mut drawn = vec![
        shape("diff", rect(x, 0, x + 500, 1000), &net("s")),
        shape("diff", rect(x + 500, 0, x + 700, 1000), ""),
        shape("diff", rect(x + 700, 0, x + 1200, 1000), &net("d")),
        shape("poly", rect(x + 500, -300, x + 700, 1300), &net("g")),
        shape("nplus", rect(x - 100, -100, x + 1300, 1100), ""),
    ];
    for y in [600, 100] {
        drawn.push(shape(
            "contact",
            rect(x + 140, y, x + 360, y + 220),
            &net("s"),
        ));
        drawn.push(shape(
            "m1",
            rect(x + 130, y - 10, x + 370, y + 230),
            &net("s"),
        ));
    }
    drawn
}

/// The matched cuts' ranking through `Cells` (commit a0fb89d29): M2, M10 and
/// M3, matched, each with two contacts whose m1 reaches 10 nm past them
/// against a figure of 50, M3 declined. Each item's finding is its cut from
/// the bottom left, its lower, among the equally bad, though drawn second;
/// the items are in their names' natural order, M2 before M10, as their
/// ratios are equal; and the statement's answer counts M3's two cuts.
#[test]
fn the_matched_cuts_rank_by_ratio_then_by_the_items_natural_order() {
    use circuit_rust_proto::ledare::{Intent, MatchGroup, intent};
    use parameters_rust_proto::ledare::NoMatchedEnclosures;
    use pdk_rust_proto::ledare::{
        CutEnclosure, MatchedCutRules, MatchedCuts, matched_cuts as answer,
    };
    use report_rust_proto::ledare::StatedMatchedCuts;
    let devices: Vec<Device> = ["M2", "M10", "M3"]
        .iter()
        .map(|name| Device {
            name: name.to_string(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: format!("d_{name}"),
                g: format!("g_{name}"),
                s: format!("s_{name}"),
                b: "b".to_string(),
                device_class: "core".to_string(),
                finger_width_nm: 1000,
                length_nm: 200,
                fingers: 1,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    let mut circuit = package(vec![("top", devices)]);
    if let Some(module::Body::Netlist(netlist)) = &mut circuit.modules[0].body {
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                members: vec!["M10".to_string(), "M2".to_string(), "M3".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let mut shapes = matched_finger("M2", 0);
    shapes.extend(matched_finger("M10", 3000));
    shapes.extend(matched_finger("M3", 6000));
    let library = Library {
        top: "top".to_string(),
        cells: vec![geometry_cell(
            "top",
            Geometry {
                shapes,
                no_matched_enclosures: vec![NoMatchedEnclosures {
                    devices: vec!["M3".to_string()],
                    why: Some("a test's".to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    let read = Cells::read(
        library.encode_to_vec(),
        circuit.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let hazard = MatchedCuts {
        answer: Some(answer::Answer::Limits(Box::new(MatchedCutRules {
            enclosures: vec![CutEnclosure {
                cut: "contact".to_string(),
                layer: "m1".to_string(),
                enclosure_nm: 50,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        source: "a test's".to_string(),
        ..Default::default()
    };
    let found = read.matched_findings(&hazard).unwrap();
    let ranked: Vec<(&str, Option<f64>, Option<f64>, f64)> = found
        .iter()
        .map(|f| (f.item.as_str(), f.x_um, f.y_um, f.ratio))
        .collect();
    assert_eq!(
        ranked,
        [
            ("M2: contact", Some(0.25), Some(0.21), 5.0),
            ("M10: contact", Some(3.25), Some(0.21), 5.0),
        ]
    );
    let stated = read.matched_stated(&hazard).unwrap();
    let expected = StatedMatchedCuts {
        path: String::new(),
        devices: vec!["M3".to_string()],
        cuts: 2,
        why: "a test's".to_string(),
        ..Default::default()
    };
    assert_eq!(
        stated.iter().map(|s| s.encode_to_vec()).collect::<Vec<_>>(),
        [expected.encode_to_vec()]
    );
}

/// A cell of a shape and a pin that places a child, of a shape, twice, one
/// moved and one turned: its box bounds them all where they stand, as
/// `Cell.bbox` bounds them (the guard rings' Python's frame of the cell's
/// rings).
#[test]
fn a_cell_s_box_bounds_its_shapes_pins_and_placed_cells() {
    use cell_rust_proto::ledare::Pin;
    let child = geometry_cell(
        "child",
        Geometry {
            shapes: vec![shape("m1", rect(0, 0, 100, 50), "a")],
            ..Default::default()
        },
    );
    let mut moved = placing("X1", "child");
    moved.x = 5000;
    let mut turned = placing("X2", "child");
    turned.rotation = 90;
    let top = geometry_cell(
        "top",
        Geometry {
            shapes: vec![shape("m1", rect(0, 0, 10, 10), "a")],
            pins: vec![Pin {
                net: "a".to_string(),
                layer: "m1".to_string(),
                rect: MessageField::some(RectMessage {
                    x0: -300,
                    y0: 0,
                    x1: -200,
                    y1: 20,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            placements: vec![moved, turned],
            ..Default::default()
        },
    );
    let read = cells_of(vec![top, child]);
    assert_eq!(read.bounds(0), Ok(rect(-300, 0, 5100, 100)));
}

/// A placed cell of no shape, pin or placement bounds nothing: refused by
/// its name, as `Cell.bbox` raised cell.py's CellError.
#[test]
fn a_cell_that_bounds_nothing_is_refused_by_its_name() {
    let empty = geometry_cell("empty", Geometry::default());
    let top = geometry_cell(
        "top",
        Geometry {
            shapes: vec![shape("m1", rect(0, 0, 10, 10), "a")],
            placements: vec![placing("X1", "empty")],
            ..Default::default()
        },
    );
    let read = cells_of(vec![top, empty]);
    assert_eq!(read.bounds(0), Err(Failure::CellEmpty("empty".to_string())));
}

/// Sixteen cells, each placing the one below it twice: each is bounded
/// once, where a walk of every placement would bound the bottom 2^16 times.
#[test]
fn cells_placed_twice_at_every_level_are_each_bounded_once() {
    let depth = 16;
    let mut cells = vec![geometry_cell(
        "c0",
        Geometry {
            shapes: vec![shape("m1", rect(0, 0, 1, 1), "a")],
            ..Default::default()
        },
    )];
    for level in 1..=depth {
        let below = format!("c{}", level - 1);
        let mut moved = placing("X2", &below);
        moved.x = 1;
        cells.push(geometry_cell(
            &format!("c{level}"),
            Geometry {
                placements: vec![placing("X1", &below), moved],
                ..Default::default()
            },
        ));
    }
    cells.reverse();
    let read = cells_of(cells);
    BOUNDED.with(|bounded| bounded.set(0));
    assert_eq!(read.bounds(0), Ok(rect(0, 0, i64::from(depth) + 1, 1)));
    assert_eq!(BOUNDED.with(std::cell::Cell::get), depth as usize + 1);
}

/// A failure in the class and the words that Python raised, as the
/// sign-off program reports it (python.rs), each as the build's Python 3.12
/// words it: a KeyError's of a tuple and of a `Rect`, and a `Rect`'s edge
/// past 64 bits.
#[test]
fn a_failure_is_python_s_class_and_words() {
    let words = |f: Failure| f.python();
    assert_eq!(
        words(Failure::Missing("X1".to_string(), "M1".to_string())),
        ("KeyError", "('X1', 'M1')".to_string())
    );
    assert_eq!(
        words(Failure::KeyRect(rect(1, 2, 3, 4))),
        ("KeyError", "Rect(x0=1, y0=2, x1=3, y1=4)".to_string())
    );
    assert_eq!(
        words(Failure::NoModule("M\u{b2}".to_string())),
        ("KeyError", "'M\u{b2}'".to_string())
    );
    // A growth past the C long that the binding converts it to, apart from
    // an edge grown past 64 bits.
    assert_eq!(
        words(Failure::Rings(guard_rings::Error::Grown(
            rect(0, 0, 10, 10),
            1 << 63
        ))),
        (
            "OverflowError",
            "Python int too large to convert to C long".to_string()
        )
    );
    assert_eq!(
        words(Failure::Rings(guard_rings::Error::Grown(
            rect(0, 0, i64::MAX - 5, 10),
            10
        ))),
        ("OverflowError", python::PAST_64_BITS.to_string())
    );
    assert_eq!(
        words(Failure::Rings(guard_rings::Error::Made([1 << 63, 0, 1, 1]))),
        (
            "OverflowError",
            "9223372036854775808: an edge past the 64 bits that a Rect holds".to_string()
        )
    );
    assert_eq!(
        words(Failure::Overflow),
        ("OverflowError", python::PAST_64_BITS.to_string())
    );
}

/// A leaf of two single via1s, a's, which its rows drew by MD3's source's
/// width, and b's, which a via of its routing drew and no statement names:
/// a's is accepted by its size with a reason that names what holds it, and
/// b's finding names its via; placed in a parent as X1, the device and the
/// via are named by the instance's path.
#[test]
fn a_size_s_cut_is_accepted_and_a_via_s_named() {
    let leaf = |name: &str| CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape("m1", rect(0, 0, 1000, 1000), "a"),
                shape("via1", rect(370, 370, 630, 630), "a"),
                shape("m2", rect(0, 0, 1000, 1000), "a"),
                shape("m1", rect(0, 5000, 1000, 6000), "b"),
                shape("via1", rect(370, 5370, 630, 5630), "b"),
                shape("m2", rect(0, 5000, 1000, 6000), "b"),
            ],
            sized_cuts: vec![cell_rust_proto::ledare::SizedCut {
                device: "MD3".to_string(),
                terminal: "source".to_string(),
                cut: MessageField::some(shape("via1", rect(370, 370, 630, 630), "a")),
                ..Default::default()
            }],
            named_cuts: vec![cell_rust_proto::ledare::NamedCut {
                via: "t_b.b/m2.1.via".to_string(),
                cut: MessageField::some(shape("via1", rect(370, 5370, 630, 5630), "b")),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let alone = Library {
        top: "top".to_string(),
        cells: vec![leaf("top")],
        ..Default::default()
    };
    let read = Cells::read(
        alone.encode_to_vec(),
        package(vec![("top", vec![])]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read.redundant_cuts(&redundant_hazard(&["via1"])).unwrap();
    assert_eq!(
        stated
            .iter()
            .map(|s| (s.item.as_str(), s.cuts, s.why.as_str()))
            .collect::<Vec<_>>(),
        [(
            "a: via1",
            1,
            "MD3's source holds one via1 at its width: widen it for a second"
        )]
    );
    let via = |block: &str, cell: &str| report_rust_proto::ledare::FindingVia {
        name: "t_b.b/m2.1.via".to_string(),
        block: block.to_string(),
        net: "b".to_string(),
        cell: cell.to_string(),
        ..Default::default()
    };
    assert_eq!(
        found
            .iter()
            .map(|f| (f.item.as_str(), f.vias.clone(), f.unnamed.len()))
            .collect::<Vec<_>>(),
        [("b: via1", vec![via("", "top")], 0)]
    );
    let placed = Library {
        top: "top".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![cell_rust_proto::ledare::Placement {
                        name: "X1".to_string(),
                        cell: "leaf".to_string(),
                        x: 2000,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            leaf("leaf"),
        ],
        ..Default::default()
    };
    let read = Cells::read(
        placed.encode_to_vec(),
        package(vec![]).encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read.redundant_cuts(&redundant_hazard(&["via1"])).unwrap();
    assert_eq!(stated.len(), 1);
    assert_eq!(
        stated[0].why,
        "X1/MD3's source holds one via1 at its width: widen it for a second"
    );
    assert_eq!(stated[0].singles[0].x0, 2370);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].vias, [via("X1", "leaf")]);
}

/// End to end, from the rows' drawing through the cell's records to the
/// check and the judge's words: a narrow MOSFET's row, 0.5 um wide, drawn
/// by the rows (`devices::mos::mos_row`), its source's and drain's lone
/// contacts recorded by size as the drawing step records them, with a
/// routing via of g that drew one cut alone, another single via1 of g and
/// one of d that no via of the routing drew; the cell placed twice in a
/// parent, X1 mirrored and X2 turned a quarter, its ports d and g on the
/// parent's own nets of other names. Each size's cut lands under the
/// parent's net, once a placement, where its placement puts it, named by its
/// instance; the via's finding names it by its own name, as the child's
/// choices do, with its placed block apart; and each cut that no via drew
/// asks for the statement of its own net in its own drawing: the child's d
/// and g, not the parent's names of them, g's whole in place of its via's,
/// as a via of the routing drew another, and the parent's clk for the
/// parent's own via1.
#[test]
fn a_repeated_cell_s_size_cuts_and_vias_land_under_the_parent_s_nets() {
    use report_rust_proto::ledare::{FindingNet, FindingVia};
    let pdk = gf180();
    let tech = Tech::new(pdk.clone()).expect("the rules");
    let group = devices::mos::Group {
        device: "MD3".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "s".to_string(),
        cell: "nfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: devices::mos::NMOS,
        width: 500,
        length: 280,
        fingers: 1,
        ..Default::default()
    };
    let options = devices::mos::RowOptions {
        widths: vec![500],
        ..Default::default()
    };
    let row = devices::mos::mos_row(&tech, tech::LeastRows::default(), &[group], &options)
        .expect("the row");
    let g = |r: &geometry::Rect| rect(r.x0, r.y0, r.x1, r.y1);
    let mut shapes: Vec<ShapeMessage> = row
        .shapes
        .iter()
        .map(|s| shape(&s.layer, g(&s.rect), &s.net))
        .collect();
    // g's routing via, one via1 between its pads, far from the row, and
    // a single via1 of g and one of d that no via of the routing drew.
    let via_cut = rect(5000, 5000, 5260, 5260);
    for (x, y, net) in [(5000, 5000, "g"), (5000, 8000, "g"), (8000, 5000, "d")] {
        let pad = rect(x - 100, y - 100, x + 360, y + 360);
        shapes.push(shape("m1", pad, net));
        shapes.push(shape("via1", rect(x, y, x + 260, y + 260), net));
        shapes.push(shape("m2", pad, net));
    }
    let sized: Vec<cell_rust_proto::ledare::SizedCut> = row
        .sized
        .iter()
        .map(|s| cell_rust_proto::ledare::SizedCut {
            device: s.device.clone(),
            terminal: s.terminal.clone(),
            cut: MessageField::some(shape(&s.cut.layer, g(&s.cut.rect), &s.cut.net)),
            ..Default::default()
        })
        .collect();
    let contacts: Vec<(&str, geometry::Rect)> = row
        .sized
        .iter()
        .filter(|s| s.cut.layer == "contact")
        .map(|s| (s.terminal.as_str(), s.cut.rect))
        .collect();
    assert_eq!(
        contacts.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
        ["source", "drain"],
        "{:?}",
        row.sized
    );
    let half = CellMessage {
        name: "half".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            sized_cuts: sized,
            named_cuts: vec![cell_rust_proto::ledare::NamedCut {
                via: "t_g.g/m2.1.via".to_string(),
                cut: MessageField::some(shape("via1", via_cut, "g")),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let x1 = geometry::Transform {
        x: 20_000,
        y: 0,
        rotation: 0,
        mirror: true,
    };
    let x2 = geometry::Transform {
        x: -20_000,
        y: 3000,
        rotation: 90,
        mirror: false,
    };
    let placed = |name: &str, t: &geometry::Transform| cell_rust_proto::ledare::Placement {
        name: name.to_string(),
        cell: "half".to_string(),
        x: t.x,
        y: t.y,
        rotation: t.rotation,
        mirror: t.mirror,
        ..Default::default()
    };
    // The parent's own via1 of clk, which no record names.
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape("m1", rect(0, 40_000, 460, 40_460), "clk"),
                shape("via1", rect(100, 40_100, 360, 40_360), "clk"),
                shape("m2", rect(0, 40_000, 460, 40_460), "clk"),
            ],
            placements: vec![placed("X1", &x1), placed("X2", &x2)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let connections = |d: &str| {
        [("d", d), ("g", "clk"), ("s", "vss")]
            .into_iter()
            .map(|(port, net)| circuit_rust_proto::ledare::Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    let instance = |name: &str, d: &str| circuit_rust_proto::ledare::Instance {
        name: name.to_string(),
        module: "half".to_string(),
        connections: connections(d),
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["out1", "out2", "clk", "vss"].map(String::from).to_vec(),
                    instances: vec![instance("X1", "out1"), instance("X2", "out2")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "half".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: ["d", "g", "s"].map(String::from).to_vec(),
                    devices: vec![mosfet("MD3", "core")],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![half, top],
        ..Default::default()
    };
    let read = Cells::read(
        library.encode_to_vec(),
        circuit.encode_to_vec(),
        &pdk.encode_to_vec(),
    )
    .expect("the cells read");
    let (found, stated) = read
        .redundant_cuts(&redundant_hazard(&["contact", "via1"]))
        .unwrap();
    let box_of = |r: &RectMessage| rect(r.x0, r.y0, r.x1, r.y1);
    let mut accepted: Vec<(String, i32, String, Vec<Rect>)> = stated
        .iter()
        .map(|s| {
            (
                s.item.clone(),
                s.cuts,
                s.why.clone(),
                s.singles.iter().map(box_of).collect(),
            )
        })
        .collect();
    accepted.sort();
    let at = |t: &geometry::Transform, terminal: &str| {
        let (_, cut) = contacts
            .iter()
            .find(|(c, _)| *c == terminal)
            .expect("a contact");
        let r = t.checked_rect(cut).expect("placed");
        rect(r.x0, r.y0, r.x1, r.y1)
    };
    let why = |path: &str, terminal: &str| {
        format!("{path}/MD3's {terminal} holds one contact at its width: widen it for a second")
    };
    let mut expected = vec![
        (
            "out1: contact".to_string(),
            1,
            why("X1", "drain"),
            vec![at(&x1, "drain")],
        ),
        (
            "out2: contact".to_string(),
            1,
            why("X2", "drain"),
            vec![at(&x2, "drain")],
        ),
        (
            "vss: contact".to_string(),
            1,
            why("X1", "source"),
            vec![at(&x1, "source")],
        ),
        (
            "vss: contact".to_string(),
            1,
            why("X2", "source"),
            vec![at(&x2, "source")],
        ),
    ];
    expected.sort();
    assert_eq!(accepted, expected);
    // g's single via1s, two a placement: one by the routing's via, by the
    // child's own name, one that no via drew; and the parent's own, which
    // no record names. d's, which no via drew, one a placement.
    let cell = |block: &str| if block.is_empty() { "top" } else { "half" }.to_string();
    let via = |block: &str| FindingVia {
        name: "t_g.g/m2.1.via".to_string(),
        block: block.to_string(),
        net: "g".to_string(),
        cell: cell(block),
        ..Default::default()
    };
    let unnamed = |block: &str, net: &str| FindingNet {
        net: net.to_string(),
        block: block.to_string(),
        cuts: 1,
        cell: cell(block),
        ..Default::default()
    };
    assert_eq!(
        found.iter().map(|f| f.item.as_str()).collect::<Vec<_>>(),
        ["clk: via1", "out1: via1", "out2: via1"],
        "{found:?}"
    );
    assert_eq!(found[0].vias, [via("X1"), via("X2")]);
    assert_eq!(
        found[0].unnamed,
        [unnamed("", "clk"), unnamed("X1", "g"), unnamed("X2", "g")]
    );
    let report = report_rust_proto::ledare::SignoffReport {
        pdk: "gf180mcuD".to_string(),
        findings: found.clone(),
        ..Default::default()
    };
    // X1 and X2 place one layout, `half`, whose statement of g whole
    // covers both placements' cuts and its via, said once.
    let two_cuts = "drop any `cuts = \"two_x\"` or `\"two_y\"` on those nets' joins, or on the \
                    wires, rails or straps that they inherit them from: a net stated whole leaves \
                    the lowering no cut to choose; or make room for a second cut";
    let partners = "naming too any partner that a symmetry statement of the diagram \
                    (`mirror_x`, `mirror_y` or `half_turn`) gives those nets, as Stick refuses a \
                    net of `single_cuts` whose partner under one keeps two cuts";
    assert_eq!(
        answers_reading::unstated_advice(&found[0], &report),
        format!(
            "its 2 single cuts on `g` of the layout of placed blocks X1 and X2, which no via of \
             the routing drew, where the routing's via `t_g.g/m2.1.via` drew another: state that \
             `g` keeps single cuts in that drawing, by `single_cuts([net(\"g\")])` in its stick \
             diagram, {partners}, which covers that via too, so that it takes no statement of its \
             own, as `single_cuts` refuses a net stated both whole and at its vias; {two_cuts}; \
             its 1 single cut on `clk` of the top cell's layout, which no via of the routing drew: \
             state that `clk` keeps single cuts in that drawing, by `single_cuts([net(\"clk\")])` in \
             its stick diagram, {partners}; {two_cuts}"
        )
    );
    for (f, block) in found[1..].iter().zip(["X1", "X2"]) {
        assert!(f.vias.is_empty());
        assert_eq!(f.unnamed, [unnamed(block, "d")]);
        assert_eq!(
            answers_reading::unstated_advice(f, &report),
            format!(
                "its 1 single cut on `d` of placed block {block}'s layout, which no via of the \
                 routing drew: state that `d` keeps single cuts in that drawing, by \
                 `single_cuts([net(\"d\")])` in its stick diagram, {partners}; {two_cuts}"
            )
        );
    }
}

/// A procedural layout's cell (`Geometry.procedural`), whose parameters
/// state a net whole in every drawing: a via1 of clk that no via drew in
/// its own drawing, the routing's via `tail` of clk in subcell `first`, and
/// `landing` there, which the parameters' `at` names. The finding asks for
/// clk whole in every drawing, which covers `tail`, and names `landing` to
/// drop by its `at` entry, `first/landing`. The same cell of a stick
/// diagram keeps each drawing's statements its own: `tail` takes its own
/// `cuts`, and the top's statement of clk refuses nothing of `first`'s.
#[test]
fn a_procedural_cell_s_advice_reaches_every_drawing() {
    use report_rust_proto::ledare::{FindingNet, FindingVia, SignoffReport};
    let mut shapes = Vec::new();
    let mut scoped = |x: i64, scope: &str| {
        let pad = rect(x, 0, x + 460, 460);
        for (layer, r) in [
            ("m1", pad),
            ("via1", rect(x + 100, 100, x + 360, 360)),
            ("m2", pad),
        ] {
            let mut drawn = shape(layer, r, "clk");
            drawn.scope = scope.to_string();
            shapes.push(drawn);
        }
        shape("via1", rect(x + 100, 100, x + 360, 360), "clk")
    };
    scoped(0, "");
    let tail = scoped(2000, "first");
    let landing = scoped(4000, "first");
    let named = |via: &str, cut: ShapeMessage| cell_rust_proto::ledare::NamedCut {
        via: via.to_string(),
        cut: MessageField::some(cut),
        ..Default::default()
    };
    let library = |procedural: bool| Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: shapes.clone(),
                procedural,
                subcells: vec![cell_rust_proto::ledare::SubcellScope {
                    path: "first".to_string(),
                    r#box: MessageField::some(RectMessage {
                        x0: 2000,
                        y0: 0,
                        x1: 4460,
                        y1: 460,
                        ..Default::default()
                    }),
                    single_cuts: vec![single_cuts(&["clk"], "a pin's", &["landing"])],
                    named_cuts: vec![
                        named("tail", tail.clone()),
                        named("landing", landing.clone()),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = |procedural: bool| {
        let read = Cells::read(
            library(procedural).encode_to_vec(),
            package(vec![]).encode_to_vec(),
            &gf180().encode_to_vec(),
        )
        .expect("the cells read");
        let (found, stated) = read.redundant_cuts(&redundant_hazard(&["via1"])).unwrap();
        assert_eq!(stated.len(), 1, "{stated:?}");
        assert_eq!(found.len(), 1, "{found:?}");
        SignoffReport {
            pdk: "gf180mcuD".to_string(),
            findings: found,
            ..Default::default()
        }
    };
    let two_cuts = "drop any `cuts = \"two_x\"` or `\"two_y\"` on the words of its script that \
                    make those nets' vias: a net stated whole leaves the lowering no cut to \
                    choose; or make room for a second cut";
    let stick_two_cuts = "drop any `cuts = \"two_x\"` or `\"two_y\"` on those nets' joins, or on \
                          the wires, rails or straps that they inherit them from: a net stated \
                          whole leaves the lowering no cut to choose; or make room for a second \
                          cut";
    let partners = "naming too any partner that a symmetry statement of the diagram \
                    (`mirror_x`, `mirror_y` or `half_turn`) gives those nets, as Stick refuses a \
                    net of `single_cuts` whose partner under one keeps two cuts";
    let report = found(true);
    let f = &report.findings[0];
    assert_eq!(
        f.vias,
        [FindingVia {
            name: "tail".to_string(),
            subcell: "first".to_string(),
            net: "clk".to_string(),
            cell: "top".to_string(),
            ..Default::default()
        }]
    );
    assert_eq!(
        f.unnamed,
        [FindingNet {
            net: "clk".to_string(),
            cuts: 1,
            cell: "top".to_string(),
            ..Default::default()
        }]
    );
    assert_eq!(
        answers_reading::unstated_advice(f, &report),
        format!(
            "its 1 single cut on `clk` of the top cell's layout, which no via of the routing drew, \
             where the routing's via `tail` of subcell `first` of the top cell's layout drew \
             another: state that `clk` keeps single cuts in every drawing of the top cell's \
             layout, by a `single_cuts` entry of its procedural layout's parameters (`.stk.star`) \
             whose `nets` hold `clk`, with no `at`, which covers that via too, and in each of its \
             parameters' `single_cuts` entries with `nets` `clk` and the reason \"a pin's\", whose \
             `at` its drawings give together as `first/landing`, take `clk` out of `nets` and \
             `first/landing` out of `at`, and drop each entry whose `at` is then empty, as every \
             such entry's is, as `single_cuts` refuses a net stated both whole and at its vias; \
             {two_cuts}"
        )
    );
    let report = found(false);
    let f = &report.findings[0];
    assert_eq!(
        answers_reading::unstated_advice(f, &report),
        format!(
            "the routing's via `tail` of subcell `first` of the top cell's layout drew it: state \
             it with `cuts = \"one\"` on the join that makes it in that layout's stick diagram \
             (`.stk`), whose block's `:<block>_gf180mcuD_choices` gives the join by the via's \
             name, with its place and written so, a subcell's under its def's name, the last of \
             its path, and the same on the join of each via's mirror image under the diagram's \
             symmetry statements, as Stick requires a via and its image to say the same; its 1 \
             single cut on `clk` of the top cell's layout, which no via of the routing drew: state \
             that `clk` keeps single cuts in that drawing, by `single_cuts([net(\"clk\")])` in its \
             stick diagram, {partners}; {stick_two_cuts}"
        )
    );
}

/// `own_transistor_rows` places the top cell's own recorded transistor rows
/// and each flattened subcell's rows in the top cell's frame (handling
/// translation, rotation, mirroring, keeping the last entry per subcell
/// path in first-seen order, and carrying each row's scope, direction and
/// plan), and refuses a placement whose move overflows 64 bits.
#[test]
fn own_transistor_rows_places_top_and_subcell_records() {
    let row_rect = |r: Rect, devices: &[&str], dummies: i32| TransistorRow {
        active: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        groups: devices
            .iter()
            .map(|&d| RowGroup {
                device: d.to_string(),
                fingers: 1,
                ..Default::default()
            })
            .collect(),
        dummies,
        ..Default::default()
    };
    let scope_box = || {
        MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 1000,
            y1: 1000,
            ..Default::default()
        })
    };
    let library = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                transistor_rows: vec![row_rect(rect(0, 0, 1000, 500), &["M0"], 1)],
                subcells: vec![
                    SubcellScope {
                        path: "dup".to_string(),
                        x: 100,
                        y: 200,
                        r#box: scope_box(),
                        transistor_rows: vec![row_rect(rect(0, 0, 10, 10), &["OLD"], 0)],
                        ..Default::default()
                    },
                    SubcellScope {
                        path: "turned".to_string(),
                        x: 5000,
                        y: 1000,
                        rotation: 90,
                        mirror: false,
                        r#box: scope_box(),
                        transistor_rows: vec![row_rect(rect(0, 0, 1000, 400), &["MT"], 0)],
                        ..Default::default()
                    },
                    SubcellScope {
                        path: "dup".to_string(),
                        x: 2000,
                        y: 3000,
                        mirror: true,
                        r#box: scope_box(),
                        transistor_rows: vec![row_rect(rect(0, 100, 600, 500), &["MD"], 0)],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("the tree reads");
    assert_eq!(
        own_transistor_rows(&tree),
        Ok(vec![
            butted_taps::RecordedRow {
                scope: String::new(),
                active: rect(0, 0, 1000, 500),
                direction: Some("y"),
                devices: vec!["M0".to_string()],
                has_dummies: Some(true),
            },
            // Last "dup" entry in first-seen order: mirror across x then translate (2000, 3000).
            butted_taps::RecordedRow {
                scope: "dup".to_string(),
                active: rect(2000, 2500, 2600, 2900),
                direction: Some("y"),
                devices: vec!["MD".to_string()],
                has_dummies: Some(false),
            },
            // "turned": rotate 90 CCW ((0,0)-(1000,400) -> (-400,0)-(0,1000)) + (5000, 1000).
            butted_taps::RecordedRow {
                scope: "turned".to_string(),
                active: rect(4600, 1000, 5000, 2000),
                direction: Some("x"),
                devices: vec!["MT".to_string()],
                has_dummies: Some(false),
            },
        ])
    );

    let overflow = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                subcells: vec![SubcellScope {
                    path: "far".to_string(),
                    x: i64::MAX,
                    r#box: scope_box(),
                    transistor_rows: vec![row_rect(rect(1, 0, 10, 10), &[], 0)],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let overflow_tree = Tree::read(overflow.encode_to_vec()).expect("the tree reads");
    assert_eq!(own_transistor_rows(&overflow_tree), Err(Failure::Overflow));
}

/// End-to-end check through `Cells::butted_ends` of all three review probes:
/// 1) a parent split row's bounding box enclosing a flattened subcell's row
///    in its gap stays separated by drawing scope (regardless of record order);
/// 2) two hand-drawn fingers joined by a narrower `"diff"` neck stay one row;
/// 3) a wider live finger sharing diffusion with a narrower connected outer
///    dummy follows that diffusion to the tap abutting the dummy's outer edge.
#[test]
fn butted_ends_uses_scopes_active_necks_and_connected_outer_dummies() {
    let pdk_bytes = gf180().encode_to_vec();
    let scoped_shape = |layer: &str, r: Rect, net: &str, scope: &str| ShapeMessage {
        scope: scope.to_string(),
        ..shape(layer, r, net)
    };
    let fet = |name: &str, g: &str, d: &str, s: &str, w: i64, l: i64| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            device_class: "core".to_string(),
            finger_width_nm: w,
            length_nm: l,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let row_msg = |r: Rect| TransistorRow {
        active: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    // Probe 1: parent split row (scope "") overlaps subcell row (scope "sub").
    let overlap_shapes = vec![
        // A0 in parent scope ""
        scoped_shape("diff", rect(0, 0, 500, 2_000), "vss", ""),
        scoped_shape("diff", rect(500, 0, 750, 2_000), "", ""),
        scoped_shape("diff", rect(750, 0, 1_250, 2_000), "da0", ""),
        scoped_shape("poly", rect(500, -300, 750, 2_300), "ga0", ""),
        scoped_shape("nplus", rect(-100, -100, 1_350, 2_100), "", ""),
        // A1 in parent scope ""
        scoped_shape("diff", rect(8_750, 0, 9_250, 8_000), "da1", ""),
        scoped_shape("diff", rect(9_250, 0, 9_500, 8_000), "", ""),
        scoped_shape("diff", rect(9_500, 0, 10_000, 8_000), "vss", ""),
        scoped_shape("poly", rect(9_250, -300, 9_500, 8_300), "ga1", ""),
        scoped_shape("nplus", rect(8_650, -100, 10_100, 8_100), "", ""),
        // B0 in subcell scope "sub", standing inside parent row's bounding box
        scoped_shape("diff", rect(4_000, 3_500, 4_750, 4_500), "vss", "sub"),
        scoped_shape("diff", rect(4_750, 3_500, 5_000, 4_500), "", "sub"),
        scoped_shape("diff", rect(5_000, 3_500, 6_000, 4_500), "db0", "sub"),
        scoped_shape("poly", rect(4_750, 3_200, 5_000, 4_800), "gb0", "sub"),
        scoped_shape("nplus", rect(3_900, 3_400, 6_100, 4_600), "", "sub"),
    ];
    let overlap_lib = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: overlap_shapes,
                transistor_rows: vec![row_msg(rect(0, 0, 10_000, 8_000))],
                subcells: vec![SubcellScope {
                    path: "sub".to_string(),
                    r#box: MessageField::some(RectMessage {
                        x0: 4_000,
                        y0: 3_500,
                        x1: 6_000,
                        y1: 4_500,
                        ..Default::default()
                    }),
                    transistor_rows: vec![row_msg(rect(4_000, 3_500, 6_000, 4_500))],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let overlap_pkg = package(vec![(
        "top",
        vec![
            fet("A0", "ga0", "da0", "vss", 2_000, 250),
            fet("A1", "ga1", "da1", "vss", 8_000, 250),
            fet("B0", "gb0", "db0", "vss", 1_000, 250),
        ],
    )]);
    let cells = Cells::read(
        overlap_lib.encode_to_vec(),
        overlap_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("overlap cell reads");
    let ends = cells.butted_ends().expect("overlap ends measure");
    let pairs: Vec<(&str, &str)> = ends.iter().map(|e| (e.device.as_str(), e.side)).collect();
    assert_eq!(
        pairs,
        [
            ("A0", "left"),
            ("A1", "right"),
            ("B0", "left"),
            ("B0", "right")
        ]
    );

    // Probe 2: hand-drawn continuous diffusion across a narrower 1 um neck.
    let neck_shapes = vec![
        shape("diff", rect(0, 0, 500, 2_000), "vss"),
        shape("diff", rect(500, 0, 750, 2_000), ""),
        shape("diff", rect(750, 0, 2_000, 2_000), "drain"),
        shape("diff", rect(2_000, 500, 5_000, 1_500), "drain"),
        shape("diff", rect(5_000, 0, 6_250, 2_000), "drain"),
        shape("diff", rect(6_250, 0, 6_500, 2_000), ""),
        shape("diff", rect(6_500, 0, 7_000, 2_000), "vss"),
        shape("poly", rect(500, -300, 750, 2_300), "g1"),
        shape("poly", rect(6_250, -300, 6_500, 2_300), "g2"),
        shape("nplus", rect(-100, -100, 7_100, 2_100), ""),
        shape("tap", rect(-500, 0, 0, 2_000), "vss"),
        shape("tap", rect(7_000, 0, 7_500, 2_000), "vss"),
    ];
    let neck_lib = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: neck_shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let neck_pkg = package(vec![(
        "top",
        vec![
            fet("M1", "g1", "drain", "vss", 2_000, 250),
            fet("M2", "g2", "drain", "vss", 2_000, 250),
        ],
    )]);
    let cells = Cells::read(
        neck_lib.encode_to_vec(),
        neck_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("neck cell reads");
    let ends = cells.butted_ends().expect("neck ends measure");
    assert_eq!(
        ends,
        [
            butted_taps::End {
                device: "M1".to_string(),
                net: "vss".to_string(),
                diffusion: rect(0, 0, 2_000, 2_000),
                side: "left",
                butted: true,
            },
            butted_taps::End {
                device: "M2".to_string(),
                net: "vss".to_string(),
                diffusion: rect(5_000, 0, 7_000, 2_000),
                side: "right",
                butted: true,
            },
        ]
    );

    // Probe 3: wider live finger sharing diffusion with a narrower outer dummy.
    let step_shapes = vec![
        shape("diff", rect(0, 0, 500, 2_000), "vss"),
        shape("diff", rect(500, 0, 750, 2_000), ""),
        shape("diff", rect(750, 0, 1_500, 2_000), "drain"),
        shape("diff", rect(1_500, 500, 2_250, 1_500), "drain"),
        shape("diff", rect(2_250, 500, 2_500, 1_500), ""),
        shape("diff", rect(2_500, 500, 3_500, 1_500), "vss"),
        shape("poly", rect(500, -300, 750, 2_300), "g1"),
        shape("poly", rect(2_250, 200, 2_500, 1_800), "vss"),
        shape("nplus", rect(-100, -100, 3_600, 2_100), ""),
        shape("tap", rect(-500, 0, 0, 2_000), "vss"),
        shape("tap", rect(3_500, 500, 4_000, 1_500), "vss"),
    ];
    let step_lib = Library {
        top: "top".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: step_shapes,
                dummies: vec![fet("dummy", "vss", "drain", "vss", 1_000, 250)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let step_pkg = package(vec![(
        "top",
        vec![fet("M1", "g1", "drain", "vss", 2_000, 250)],
    )]);
    let cells = Cells::read(
        step_lib.encode_to_vec(),
        step_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("step cell reads");
    let ends = cells.butted_ends().expect("step ends measure");
    assert_eq!(
        ends,
        [
            butted_taps::End {
                device: "M1".to_string(),
                net: "vss".to_string(),
                diffusion: rect(0, 0, 1_500, 2_000),
                side: "left",
                butted: true,
            },
            butted_taps::End {
                device: "M1".to_string(),
                net: "vss".to_string(),
                diffusion: rect(0, 500, 3_500, 1_500),
                side: "right",
                butted: true,
            },
        ]
    );
}

/// End-to-end check through `Cells::butted_ends` / `Cells::butted_measured`:
/// 1) branched hand-drawn diffusion components that do not form one clean row
///    — both disjoint parallel rows joined by a drain bridge (`branched_cells`)
///    and a stepped drain bridge whose channels overlap across the row while
///    the upper drain crosses over the lower gate (`stepped_branch_cells`) —
///    report `Failure::Rebuild` naming `A, B, C` when checked and skip
///    measuring when unchecked;
/// 2) an ambiguous overlapping `TransistorRow` pair produces identical sorted
///    `Failure::Rebuild` wording in either record order when checked, and skips
///    row measurement when unchecked.
#[test]
fn branched_hand_drawn_active_reports_ambiguity_and_unchecked_skips_it() {
    let pdk_bytes = gf180().encode_to_vec();
    let fet = |name: &str, gate: &str, width: i64| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "drain".to_string(),
            g: gate.to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            device_class: "core".to_string(),
            finger_width_nm: width,
            length_nm: 250,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let limits = ButtedTaps {
        answer: Some(butted_answer::Answer::Limits(Default::default())),
        ..Default::default()
    };

    // Probe 1a: parallel rows joined by a vertical drain bridge.
    let branched_shapes = vec![
        shape("diff", rect(0, 3_000, 500, 5_000), "vss"),
        shape("diff", rect(500, 3_000, 750, 5_000), ""),
        shape("diff", rect(750, 3_000, 6_500, 5_000), "drain"),
        shape("diff", rect(6_500, 3_000, 6_750, 5_000), ""),
        shape("diff", rect(6_750, 3_000, 8_000, 5_000), "vss"),
        shape("diff", rect(2_500, 0, 3_000, 2_000), "vss"),
        shape("diff", rect(3_000, 0, 3_250, 2_000), ""),
        shape("diff", rect(3_250, 0, 5_800, 2_000), "drain"),
        shape("diff", rect(5_000, 2_000, 5_800, 3_000), "drain"),
        shape("poly", rect(500, 2_700, 750, 5_300), "ga"),
        shape("poly", rect(3_000, -300, 3_250, 2_300), "gb"),
        shape("poly", rect(6_500, 2_700, 6_750, 5_300), "gc"),
        shape("nplus", rect(0, -150, 8_000, 5_150), ""),
        shape("tap", rect(-500, 3_000, 0, 5_000), "vss"),
        shape("tap", rect(8_000, 3_000, 8_500, 5_000), "vss"),
    ];
    let branched_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: branched_shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let branched_pkg = package(vec![(
        "top",
        vec![
            fet("A", "ga", 2_000),
            fet("B", "gb", 2_000),
            fet("C", "gc", 2_000),
        ],
    )]);
    let read = Cells::read(
        branched_lib.encode_to_vec(),
        branched_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("branched cell reads");
    assert_eq!(read.fingers().unwrap().len(), 3);
    assert_eq!(
        read.butted_measured(&ButtedTaps::default()),
        Ok((vec![], 0))
    );
    assert!(matches!(
        read.butted_measured(&limits),
        Err(Failure::Rebuild(msg)) if msg.contains("A, B, C")
    ));
    assert!(matches!(
        read.butted_ends(),
        Err(Failure::Rebuild(msg)) if msg.contains("A, B, C")
    ));

    // Probe 1b: stepped drain bridge where B's channel overlaps A/C's by 400 nm
    // while the upper narrow drain crosses over B's gate.
    let stepped_branch_shapes = vec![
        shape("diff", rect(0, 3_000, 500, 5_000), "vss"),
        shape("diff", rect(500, 3_000, 750, 5_000), ""),
        shape("diff", rect(750, 3_000, 2_000, 5_000), "drain"),
        shape("diff", rect(2_000, 4_500, 5_800, 5_000), "drain"),
        shape("diff", rect(5_800, 3_000, 6_500, 5_000), "drain"),
        shape("diff", rect(6_500, 3_000, 6_750, 5_000), ""),
        shape("diff", rect(6_750, 3_000, 8_000, 5_000), "vss"),
        shape("diff", rect(2_500, 0, 3_000, 3_400), "vss"),
        shape("diff", rect(3_000, 0, 3_250, 3_400), ""),
        shape("diff", rect(3_250, 0, 5_500, 3_400), "drain"),
        shape("diff", rect(5_000, 3_400, 5_500, 4_500), "drain"),
        shape("poly", rect(500, 2_700, 750, 5_300), "ga"),
        shape("poly", rect(3_000, -300, 3_250, 3_700), "gb"),
        shape("poly", rect(6_500, 2_700, 6_750, 5_300), "gc"),
        shape("nplus", rect(0, -150, 8_000, 5_150), ""),
        shape("tap", rect(-500, 3_000, 0, 5_000), "vss"),
        shape("tap", rect(8_000, 3_000, 8_500, 5_000), "vss"),
    ];
    let stepped_branch_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: stepped_branch_shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let stepped_branch_pkg = package(vec![(
        "top",
        vec![
            fet("A", "ga", 2_000),
            fet("B", "gb", 3_400),
            fet("C", "gc", 2_000),
        ],
    )]);
    let read = Cells::read(
        stepped_branch_lib.encode_to_vec(),
        stepped_branch_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("stepped branch cell reads");
    assert_eq!(read.fingers().unwrap().len(), 3);
    assert_eq!(
        read.butted_measured(&ButtedTaps::default()),
        Ok((vec![], 0))
    );
    assert!(matches!(
        read.butted_measured(&limits),
        Err(Failure::Rebuild(msg)) if msg.contains("A, B, C")
    ));

    // Ambiguous overlapping TransistorRows in scope "": unchecked skips row
    // measurement; checked returns identical sorted Failure::Rebuild wording in
    // either record order.
    let row_msg = |r: Rect| TransistorRow {
        active: MessageField::some(RectMessage {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let r_outer = row_msg(rect(0, 0, 1_200, 1_000));
    let r_inner = row_msg(rect(200, 0, 1_000, 1_000));
    let build_ambiguous = |rows: Vec<TransistorRow>| {
        let lib = Library {
            top: "top".to_string(),
            cells: vec![CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: transistor(),
                    transistor_rows: rows,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        Cells::read(
            lib.encode_to_vec(),
            package(vec![("top", vec![mosfet("M1", "core")])]).encode_to_vec(),
            &pdk_bytes,
        )
        .expect("ambiguous cell reads")
    };
    let amb_a = build_ambiguous(vec![r_outer.clone(), r_inner.clone()]);
    let amb_b = build_ambiguous(vec![r_inner, r_outer]);
    assert_eq!(
        amb_a.butted_measured(&ButtedTaps::default()),
        Ok((vec![], 0))
    );
    let err_a = amb_a.butted_measured(&limits).unwrap_err();
    let err_b = amb_b.butted_measured(&limits).unwrap_err();
    assert_eq!(err_a, err_b);
    assert!(matches!(err_a, Failure::Rebuild(msg) if msg.contains("M1")));
}

/// Documents the inherited hand-drawn end-calculation behavior on a stepped
/// narrower terminal extension (`stepped_end_cells`) and an L-shaped drain
/// elbow (`l_cells`), matching `main` (recorded as a known limitation in
/// `docs/internal/decisions/signoff.md` and
/// `docs/proposals/done/frame_fill.md`).
#[test]
fn hand_drawn_stepped_end_and_l_elbow_match_main_end_calculation() {
    let pdk_bytes = gf180().encode_to_vec();
    let fet = |name: &str, gate: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "drain".to_string(),
            g: gate.to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            device_class: "core".to_string(),
            finger_width_nm: 2_000,
            length_nm: 250,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let limits = ButtedTaps {
        answer: Some(butted_answer::Answer::Limits(Default::default())),
        ..Default::default()
    };
    let pkg = package(vec![("top", vec![fet("A", "ga"), fet("C", "gc")])]).encode_to_vec();

    // Stepped narrower terminal extension past x = 8000 nm: clipped run stops
    // at x = 8000 nm rather than reaching the tap at x = 9000 nm.
    let stepped_end_shapes = vec![
        shape("diff", rect(0, 3_000, 500, 5_000), "vss"),
        shape("diff", rect(500, 3_000, 750, 5_000), ""),
        shape("diff", rect(750, 3_000, 6_500, 5_000), "drain"),
        shape("diff", rect(6_500, 3_000, 6_750, 5_000), ""),
        shape("diff", rect(6_750, 3_000, 8_000, 5_000), "vss"),
        shape("diff", rect(8_000, 3_500, 9_000, 4_500), "vss"),
        shape("poly", rect(500, 2_700, 750, 5_300), "ga"),
        shape("poly", rect(6_500, 2_700, 6_750, 5_300), "gc"),
        shape("nplus", rect(0, 2_850, 9_000, 5_150), ""),
        shape("tap", rect(-500, 3_000, 0, 5_000), "vss"),
        shape("tap", rect(9_000, 3_500, 9_500, 4_500), "vss"),
    ];
    let stepped_end_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: stepped_end_shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = Cells::read(stepped_end_lib.encode_to_vec(), pkg.clone(), &pdk_bytes)
        .expect("stepped end cell reads");
    let (findings, held) = read.butted_measured(&limits).unwrap();
    assert_eq!(held, 2);
    let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["C"]);

    // L-shaped drain elbow joining orthogonal fingers A ("y") and C ("x"):
    // each direction stands as its own row, flagging the interior elbow edges.
    let l_shapes = vec![
        shape("diff", rect(0, 3_000, 500, 5_000), "vss"),
        shape("diff", rect(500, 3_000, 750, 5_000), ""),
        shape("diff", rect(750, 3_000, 6_500, 5_000), "drain"),
        shape("diff", rect(4_500, 5_000, 6_500, 6_500), "drain"),
        shape("diff", rect(4_500, 6_500, 6_500, 6_750), ""),
        shape("diff", rect(4_500, 6_750, 6_500, 8_000), "vss"),
        shape("poly", rect(500, 2_700, 750, 5_300), "ga"),
        shape("poly", rect(4_200, 6_500, 6_800, 6_750), "gc"),
        shape("nplus", rect(0, 2_850, 6_650, 8_000), ""),
        shape("tap", rect(-500, 3_000, 0, 5_000), "vss"),
        shape("tap", rect(4_500, 8_000, 6_500, 8_500), "vss"),
    ];
    let l_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: l_shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = Cells::read(l_lib.encode_to_vec(), pkg, &pdk_bytes).expect("l cell reads");
    let (findings, held) = read.butted_measured(&limits).unwrap();
    assert_eq!(held, 2);
    let items: Vec<&str> = findings.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["A", "C"]);
}

/// Level-1 holder resolution via `Flat.serial` distinguishes a direct instance
/// whose name contains `'/'` (`"a/b"`) from a direct instance `"a"` placing a
/// subcell `"b"` inside it — with zero string-splitting ambiguity.
#[test]
fn holders_resolves_slash_in_instance_name_without_collision() {
    use cell_rust_proto::ledare::Placement;

    let leaf_slash = CellMessage {
        name: "leaf_slash".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m1", rect(0, 0, 100, 100), "s")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_nested = CellMessage {
        name: "leaf_nested".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m2", rect(0, 0, 100, 100), "n")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid = CellMessage {
        name: "mid".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "b".to_string(),
                cell: "leaf_nested".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("m3", rect(0, 0, 100, 100), "t")],
            placements: vec![
                Placement {
                    name: "a/b".to_string(),
                    cell: "leaf_slash".to_string(),
                    ..Default::default()
                },
                Placement {
                    name: "a".to_string(),
                    cell: "mid".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top".to_string(),
        cells: vec![top, leaf_slash, mid, leaf_nested],
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).expect("tree reads");
    let holders = holders::TopInstances::of(&tree);
    let mut saw_top = false;
    let mut saw_slash = false;
    let mut saw_nested = false;
    for flat in tree.flat(0) {
        let flat = flat.expect("flat shape");
        let layer = flat.message(&tree).layer.as_str();
        match layer {
            "m3" => {
                assert_eq!(holders.holder_of(&tree, flat.serial), None);
                saw_top = true;
            }
            "m1" => {
                let idx = holders
                    .holder_of(&tree, flat.serial)
                    .expect("direct holder for a/b");
                assert_eq!(tree.cells()[0].instances[idx].name, "a/b");
                assert!(
                    holders
                        .relative_segments(&tree, idx, flat.serial)
                        .is_empty()
                );
                saw_slash = true;
            }
            "m2" => {
                let idx = holders
                    .holder_of(&tree, flat.serial)
                    .expect("direct holder for a -> b");
                assert_eq!(tree.cells()[0].instances[idx].name, "a");
                assert_eq!(holders.relative_segments(&tree, idx, flat.serial), ["b"]);
                saw_nested = true;
            }
            other => panic!("unexpected layer {other}"),
        }
    }
    assert!(saw_top && saw_slash && saw_nested);
}

/// Trailing unnamed placement segments under `X1 -> Y -> ""` normalize to
/// `["Y"]` (matching `cell_tree::Shapes::path_of`), so holder-frame device
/// names become `"Y/M1"` rather than `"Y//M1"`.
#[test]
fn holders_normalizes_trailing_empty_relative_segments() {
    use cell_rust_proto::ledare::Placement;

    let leaf = CellMessage {
        name: "leaf".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![shape("diff", rect(500, 0, 700, 1000), "")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let y_cell = CellMessage {
        name: "y_cell".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: String::new(),
                cell: "leaf".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let x1_cell = CellMessage {
        name: "x1_cell".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "Y".to_string(),
                cell: "y_cell".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "x1_cell".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![top, x1_cell, y_cell, leaf],
        ..Default::default()
    };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    };
    let read = Cells::read(
        lib.encode_to_vec(),
        pkg.encode_to_vec(),
        &gf180().encode_to_vec(),
    )
    .expect("reads");
    let flat = read
        .tree
        .flat(0)
        .map(Result::unwrap)
        .find(|f| f.message(&read.tree).layer == "diff")
        .expect("channel shape");
    assert_eq!(&*flat.path, "X1/Y");
    let idx = read
        .holders
        .holder_of(&read.tree, flat.serial)
        .expect("holder X1");
    assert_eq!(
        read.holders.relative_segments(&read.tree, idx, flat.serial),
        ["Y"]
    );
    assert_eq!(
        read.holders.relative_path(&read.tree, idx, flat.serial),
        "Y"
    );
    assert_eq!(
        read.channel_holder("X1/Y", &rect(500, 0, 700, 1000), "M1"),
        Some((idx, "Y/M1".to_string()))
    );
}

/// When a direct instance `"a/b"` and a nested placement `"a" -> "b"` collide
/// on the flattened path string `"a/b"`, legacy path-keyed `StatedSingleCuts`
/// output is preserved, while per-part statement-origin serial tracking keeps
/// `"a/b"`'s own cut attributed to `"a/b"` and clears child attribution on
/// `"a" -> "b"`'s cut accepted via `"a/b"`'s colliding statement.
#[test]
fn redundant_cuts_statement_collision_clears_borrowed_child_attribution() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = redundant_hazard(&["via1"]);

    // Nested `a -> b`: has a single via1 on `vdd` and states NOTHING (placed FIRST).
    let leaf_nested = CellMessage {
        name: "leaf_nested".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape("m1", rect(0, 0, 500, 500), "vdd"),
                shape("via1", rect(120, 120, 380, 380), "vdd"),
                shape("m2", rect(0, 0, 500, 500), "vdd"),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mid_a = CellMessage {
        name: "mid_a".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "b".to_string(),
                cell: "leaf_nested".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    // Direct instance `"a/b"` (placed SECOND, so its statement survives legacy walk):
    // has its OWN single via1 on `vdd` and states single cuts on `vdd`.
    let leaf_slash = CellMessage {
        name: "leaf_slash".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                shape("m1", rect(0, 0, 500, 500), "vdd"),
                shape("via1", rect(120, 120, 380, 380), "vdd"),
                shape("m2", rect(0, 0, 500, 500), "vdd"),
            ],
            single_cuts: vec![single_cuts(&["vdd"], "slash states vdd", &[])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top = CellMessage {
        name: "top".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![
                Placement {
                    name: "a".to_string(),
                    cell: "mid_a".to_string(),
                    x: 0,
                    y: 0,
                    ..Default::default()
                },
                Placement {
                    name: "a/b".to_string(),
                    cell: "leaf_slash".to_string(),
                    x: 5000,
                    y: 0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![top, mid_a, leaf_nested, leaf_slash],
        ..Default::default()
    };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "a".to_string(),
                            module: "mid_a".to_string(),
                            connections: vec![Connection {
                                port: "vdd".to_string(),
                                net: "vdd".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        Instance {
                            name: "a/b".to_string(),
                            module: "leaf_slash".to_string(),
                            connections: vec![Connection {
                                port: "vdd".to_string(),
                                net: "vdd".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "mid_a".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "b".to_string(),
                        module: "leaf_nested".to_string(),
                        connections: vec![Connection {
                            port: "vdd".to_string(),
                            net: "vdd".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "leaf_nested".to_string(),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            },
            Module {
                name: "leaf_slash".to_string(),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let read = Cells::read(lib.encode_to_vec(), pkg.encode_to_vec(), &pdk_bytes).expect("reads");
    let (_, stated) = read.redundant_cuts(&hazard).unwrap();
    // Legacy StatedSingleCuts still accepts both cuts under "slash states vdd".
    assert_eq!(stated.len(), 1);
    assert_eq!(stated[0].cuts, 2);
    assert_eq!(stated[0].parts.len(), 2);
    // `a -> b`'s cut borrowed `"a/b"`'s colliding statement -> holder cleared to parent (`""`)!
    let borrowed = stated[0]
        .parts
        .iter()
        .find(|p| p.instance.is_empty())
        .expect("borrowed cut cleared to parent");
    assert_eq!(borrowed.cuts, [proto_rect(&rect(120, 120, 380, 380))]);
    // `"a/b"`'s own cut matches its own statement serial -> keeps holder `"a/b"` in child frame!
    let own = stated[0]
        .parts
        .iter()
        .find(|p| p.instance == "a/b")
        .expect("own cut keeps holder a/b");
    assert_eq!(own.cuts, [proto_rect(&rect(120, 120, 380, 380))]);
}

/// Stated single cuts across all 8 placement orientations produce holder-frame
/// cut rects and local items identical to the child's standalone report; shared
/// port nets and renamed nets map accurately; a parent metal pad over a child's
/// already-complete connection preserves child ownership; an unlanded child cut
/// landed by parent metal or a parent-drawn cut belongs to the parent.
#[test]
fn redundant_cuts_provenance_orientations_ports_and_conductors() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = redundant_hazard(&["via1", "via2"]);

    // Child with stated single cuts:
    // - `vdd`: complete m1 + via1 + m2
    // - `a`: complete m2 + via2 + m3
    // - `u`: UNLANDED via2 (only m2 + via2, NO m3 inside child)
    let child_geom = Geometry {
        shapes: vec![
            shape("m1", rect(0, 0, 500, 500), "vdd"),
            shape("via1", rect(120, 120, 380, 380), "vdd"),
            shape("m2", rect(0, 0, 500, 500), "vdd"),
            shape("m2", rect(1000, 200, 1500, 700), "a"),
            shape("via2", rect(1120, 320, 1380, 580), "a"),
            shape("m3", rect(1000, 200, 1500, 700), "a"),
            shape("m2", rect(2000, 200, 2500, 700), "u"),
            shape("via2", rect(2120, 320, 2380, 580), "u"),
        ],
        single_cuts: vec![single_cuts(
            &["vdd", "a", "u"],
            "child states single cuts",
            &[],
        )],
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let (_, standalone_stated) = standalone.redundant_cuts(&hazard).unwrap();
    // Standalone sees `a: via2` and `vdd: via1` (NOT `u: via2` because `u` has no m3).
    assert_eq!(standalone_stated.len(), 2);
    let standalone_map: std::collections::BTreeMap<String, Vec<cell_rust_proto::ledare::Rect>> =
        standalone_stated
            .iter()
            .map(|s| {
                assert_eq!(s.parts.len(), 1);
                (s.parts[0].local_item.clone(), s.parts[0].cuts.clone())
            })
            .collect();

    // All 8 orientations match standalone holder-frame cut rects and local items identically.
    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let parent_lib = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![
                    CellMessage {
                        name: "top".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "X1".to_string(),
                                cell: "child".to_string(),
                                x: 4200,
                                y: -1900,
                                rotation,
                                mirror,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    CellMessage {
                        name: "child".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let parent_pkg = Package {
                top: "top".to_string(),
                modules: vec![
                    Module {
                        name: "top".to_string(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            instances: vec![Instance {
                                name: "X1".to_string(),
                                module: "child".to_string(),
                                connections: vec![
                                    Connection {
                                        port: "vdd".to_string(),
                                        net: "vdd".to_string(),
                                        ..Default::default()
                                    },
                                    Connection {
                                        port: "a".to_string(),
                                        net: "mid".to_string(),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    child_mod.clone(),
                ],
                ..Default::default()
            };
            let parent = Cells::read(
                parent_lib.encode_to_vec(),
                parent_pkg.encode_to_vec(),
                &pdk_bytes,
            )
            .expect("parent reads");
            let (_, stated) = parent.redundant_cuts(&hazard).unwrap();
            assert_eq!(stated.len(), 2, "rot={rotation} mirror={mirror}");
            for s in &stated {
                assert_eq!(s.parts.len(), 1);
                let p = &s.parts[0];
                assert_eq!(p.instance, "X1", "rot={rotation} mirror={mirror}");
                assert_eq!(
                    p.cuts, standalone_map[&p.local_item],
                    "rot={rotation} mirror={mirror} item={}",
                    p.local_item
                );
            }
        }
    }

    // Shared `vdd` across X1 & X2, renamed `mid -> X2.a`, parent m3 pad over X2.a's
    // complete via2 (keeps X2!), parent m3 landing on X2.u's unlanded via2 (clears to ""!),
    // and parent's own stated via2 on `mid` (belongs to parent ""!).
    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        // Parent m3 pad landing over X2's already-complete `a: via2` (offset +5000, 0).
                        shape("m3", rect(6050, 250, 6450, 650), "mid"),
                        // Parent m3 landing over X2's UNLANDED `u: via2` (offset +5000, 0).
                        shape("m3", rect(7000, 200, 7500, 700), "unlanded"),
                        // Parent's own stated single via2 on `mid`.
                        shape("m2", rect(0, 5000, 500, 5500), "mid"),
                        shape("via2", rect(120, 5120, 380, 5380), "mid"),
                        shape("m3", rect(0, 5000, 500, 5500), "mid"),
                    ],
                    single_cuts: vec![single_cuts(&["mid"], "parent states mid", &[])],
                    placements: vec![
                        Placement {
                            name: "X1".to_string(),
                            cell: "child".to_string(),
                            x: 0,
                            y: 0,
                            ..Default::default()
                        },
                        Placement {
                            name: "X2".to_string(),
                            cell: "child".to_string(),
                            x: 5000,
                            y: 0,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "X1".to_string(),
                            module: "child".to_string(),
                            connections: vec![
                                Connection {
                                    port: "vdd".to_string(),
                                    net: "vdd".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "a".to_string(),
                                    net: "in_a".to_string(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        },
                        Instance {
                            name: "X2".to_string(),
                            module: "child".to_string(),
                            connections: vec![
                                Connection {
                                    port: "vdd".to_string(),
                                    net: "vdd".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "a".to_string(),
                                    net: "mid".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "u".to_string(),
                                    net: "unlanded".to_string(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let (_, stated) = parent.redundant_cuts(&hazard).unwrap();

    // Shared `vdd: via1` has 2 parts: X1 and X2, both in child frame with local_item "vdd: via1".
    let vdd = stated
        .iter()
        .find(|s| s.item == "vdd: via1")
        .expect("vdd: via1");
    assert_eq!(vdd.parts.len(), 2);
    assert_eq!(
        vdd.parts
            .iter()
            .map(|p| (p.instance.as_str(), p.local_item.as_str()))
            .collect::<Vec<_>>(),
        [("X1", "vdd: via1"), ("X2", "vdd: via1")]
    );
    assert_eq!(vdd.parts[0].cuts, standalone_map["vdd: via1"]);
    assert_eq!(vdd.parts[1].cuts, standalone_map["vdd: via1"]);

    // `mid: via2` from child (X2's already-complete via2 overlapped by parent m3 pad) KEEPS X2!
    let mid_child = stated
        .iter()
        .find(|s| s.item == "mid: via2" && s.why == "child states single cuts")
        .expect("mid: via2 child");
    assert_eq!(mid_child.parts.len(), 1);
    assert_eq!(mid_child.parts[0].instance, "X2");
    assert_eq!(mid_child.parts[0].local_item, "a: via2");
    assert_eq!(mid_child.parts[0].cuts, standalone_map["a: via2"]);

    // `mid: via2` drawn by parent has `instance == ""`!
    let mid_parent = stated
        .iter()
        .find(|s| s.item == "mid: via2" && s.why == "parent states mid")
        .expect("mid: via2 parent");
    assert_eq!(mid_parent.parts.len(), 1);
    assert_eq!(mid_parent.parts[0].instance, "");
    assert_eq!(mid_parent.parts[0].local_item, "mid: via2");

    // `unlanded: via2` (X2 had no m3; parent drew m3 to land it) has `instance == ""`!
    let unlanded = stated
        .iter()
        .find(|s| s.item == "unlanded: via2")
        .expect("unlanded: via2");
    assert_eq!(unlanded.parts.len(), 1);
    assert_eq!(unlanded.parts[0].instance, "");
    assert_eq!(unlanded.parts[0].local_item, "unlanded: via2");
    assert_eq!(unlanded.parts[0].block, "X2");

    // Separate parent piece (different net) overlapping X1's `a: via2` BEFORE X1's
    // own `m3` shape: `cut_connections` selects the parent's `m3` piece, so X1 has
    // no shape in that selected piece and ownership clears to parent (`instance = ""`)!
    let separate_piece_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        // Different-net m3 in parent overlapping X1's `a: via2` at (1120, 320, 1380, 580).
                        shape("m3", rect(1000, 200, 1500, 700), "other_net"),
                    ],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        shape("m2", rect(1000, 200, 1500, 700), "a"),
                        shape("via2", rect(1120, 320, 1380, 580), "a"),
                        shape("m3", rect(1000, 200, 1500, 700), "a"),
                    ],
                    single_cuts: vec![single_cuts(&["a"], "child states a", &[])],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let separate_piece_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![Connection {
                            port: "a".to_string(),
                            net: "in_a".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "child".to_string(),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let sep = Cells::read(
        separate_piece_lib.encode_to_vec(),
        separate_piece_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("separate piece reads");
    let (_, sep_stated) = sep.redundant_cuts(&hazard).unwrap();
    assert_eq!(sep_stated.len(), 1);
    assert_eq!(sep_stated[0].parts.len(), 1);
    assert_eq!(
        sep_stated[0].parts[0].instance, "",
        "separate parent m3 piece selected by cut_connections must belong to parent"
    );
    assert_eq!(sep_stated[0].parts[0].block, "X1");
}

/// Tap contacts across all 8 placement orientations match standalone holder-frame
/// `TapContactsPart` identically; and when parent n-well merges with `X1`'s n-well
/// while `X2`'s n-well stays isolated, `X1`'s finding clears holder (`instance = ""`)
/// while `X2`'s finding keeps `instance = "X2"`.
#[test]
fn tap_contacts_provenance_orientations_and_merged_vs_isolated_nwell() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = contacts_hazard(0.5);

    // Child with a PMOS in an n-well whose single tap contact is well below 50% coverage.
    let child_geom = Geometry {
        shapes: vec![
            shape("nwell", rect(-500, -500, 1700, 4000), "vdd"),
            shape("diff", rect(0, 0, 500, 2000), "s"),
            shape("diff", rect(500, 0, 700, 2000), ""),
            shape("diff", rect(700, 0, 1200, 2000), "d"),
            shape("poly", rect(500, -300, 700, 2300), "g"),
            shape("pplus", rect(-100, -100, 1300, 2100), ""),
            shape("tap", rect(0, 3000, 500, 3500), "vdd"),
            shape("nplus", rect(-100, 2900, 600, 3600), ""),
            shape("contact", rect(140, 3140, 360, 3360), "vdd"),
        ],
        ..Default::default()
    };
    let pmos = Device {
        name: "MP".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "vdd".to_string(),
            device_class: "pfet_03v3".to_string(),
            finger_width_nm: 2000,
            length_nm: 200,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![pmos],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_findings = standalone.tap_contacts(&hazard, false).unwrap();
    assert_eq!(standalone_findings.len(), 1);
    assert_eq!(standalone_findings[0].parts.len(), 1);
    let mut standalone_part = standalone_findings[0].parts[0].clone();
    standalone_part.instance.clear();
    standalone_part.transform = MessageField::none();

    // All 8 orientations produce holder-frame `TapContactsPart` identical to standalone.
    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let parent_lib = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![
                    CellMessage {
                        name: "top".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "X1".to_string(),
                                cell: "child".to_string(),
                                x: -2400,
                                y: 6100,
                                rotation,
                                mirror,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    CellMessage {
                        name: "child".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let parent_pkg = Package {
                top: "top".to_string(),
                modules: vec![
                    Module {
                        name: "top".to_string(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            instances: vec![Instance {
                                name: "X1".to_string(),
                                module: "child".to_string(),
                                connections: vec![Connection {
                                    port: "vdd".to_string(),
                                    net: "vdd".to_string(),
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    child_mod.clone(),
                ],
                ..Default::default()
            };
            let parent = Cells::read(
                parent_lib.encode_to_vec(),
                parent_pkg.encode_to_vec(),
                &pdk_bytes,
            )
            .expect("parent reads");
            let found = parent.tap_contacts(&hazard, false).unwrap();
            assert_eq!(found.len(), 1, "rot={rotation} mirror={mirror}");
            assert_eq!(found[0].parts.len(), 1);
            assert_eq!(found[0].parts[0].instance, "X1");
            let mut normalized = found[0].parts[0].clone();
            normalized.instance.clear();
            normalized.transform = MessageField::none();
            assert_eq!(
                normalized, standalone_part,
                "rot={rotation} mirror={mirror}"
            );
        }
    }

    // Parent draws an n-well overlapping X1's n-well (merging them), while X2's n-well
    // stays isolated: X1's finding clears holder (`instance = ""`), X2 keeps `instance = "X2"`.
    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape("nwell", rect(1500, 0, 2500, 1000), "vdd")],
                    placements: vec![
                        Placement {
                            name: "X1".to_string(),
                            cell: "child".to_string(),
                            x: 0,
                            y: 0,
                            ..Default::default()
                        },
                        Placement {
                            name: "X2".to_string(),
                            cell: "child".to_string(),
                            x: 10000,
                            y: 0,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "X1".to_string(),
                            module: "child".to_string(),
                            connections: vec![Connection {
                                port: "vdd".to_string(),
                                net: "vdd".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        Instance {
                            name: "X2".to_string(),
                            module: "child".to_string(),
                            connections: vec![Connection {
                                port: "vdd".to_string(),
                                net: "vdd".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let found = parent.tap_contacts(&hazard, false).unwrap();
    assert_eq!(found.len(), 2);
    let f1 = found
        .iter()
        .find(|f| f.item == "n-well of X1/MP")
        .expect("X1 n-well");
    let f2 = found
        .iter()
        .find(|f| f.item == "n-well of X2/MP")
        .expect("X2 n-well");
    assert_eq!(f1.parts.len(), 1);
    assert_eq!(f1.parts[0].instance, "");
    assert_eq!(f1.parts[0].local_item, "n-well of X1/MP");

    assert_eq!(f2.parts.len(), 1);
    assert_eq!(f2.parts[0].instance, "X2");
    let mut normalized_f2 = f2.parts[0].clone();
    normalized_f2.instance.clear();
    normalized_f2.transform = MessageField::none();
    assert_eq!(normalized_f2, standalone_part);
}

/// When a child places two fingers of the same PMOS `MP` in two separate
/// n-wells (standalone `"n-well of MP (1 of 2)"` and `"n-well of MP (2 of 2)"`)
/// and the parent merges well #1 with a parent n-well while leaving well #2
/// untouched (even under 180° rotation + mirror), well #1 clears holder to the
/// parent (`instance = ""`) while untouched well #2 keeps `instance = "X1"` and
/// preserves its exact standalone `local_item` `"n-well of MP (2 of 2)"` and atoms.
#[test]
fn tap_contacts_preserves_standalone_region_numbering_when_sibling_well_merges() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = contacts_hazard(0.5);

    // Child with a 2-finger PMOS `MP` split across two disjoint n-wells:
    // well 1 at y = -500..4000 (standalone "(1 of 2)")
    // well 2 at y = 7500..12000 (standalone "(2 of 2)")
    let child_geom = Geometry {
        shapes: vec![
            // Well 1 (bottom)
            shape("nwell", rect(-500, -500, 1700, 4000), "vdd"),
            shape("diff", rect(0, 0, 500, 2000), "s"),
            shape("diff", rect(500, 0, 700, 2000), ""),
            shape("diff", rect(700, 0, 1200, 2000), "d"),
            shape("poly", rect(500, -300, 700, 2300), "g"),
            shape("pplus", rect(-100, -100, 1300, 2100), ""),
            shape("tap", rect(0, 3000, 500, 3500), "vdd"),
            shape("nplus", rect(-100, 2900, 600, 3600), ""),
            shape("contact", rect(140, 3140, 360, 3360), "vdd"),
            // Well 2 (top)
            shape("nwell", rect(-500, 7500, 1700, 12000), "vdd"),
            shape("diff", rect(0, 8000, 500, 10000), "s"),
            shape("diff", rect(500, 8000, 700, 10000), ""),
            shape("diff", rect(700, 8000, 1200, 10000), "d"),
            shape("poly", rect(500, 7700, 700, 10300), "g"),
            shape("pplus", rect(-100, 7900, 1300, 10100), ""),
            shape("tap", rect(0, 11000, 500, 11500), "vdd"),
            shape("nplus", rect(-100, 10900, 600, 11600), ""),
            shape("contact", rect(140, 11140, 360, 11360), "vdd"),
        ],
        ..Default::default()
    };
    let pmos = Device {
        name: "MP".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "vdd".to_string(),
            device_class: "pfet_03v3".to_string(),
            finger_width_nm: 2000,
            length_nm: 200,
            fingers: 2,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![pmos],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_findings = standalone.tap_contacts(&hazard, false).unwrap();
    assert_eq!(standalone_findings.len(), 2);
    let mut standalone_well2 = standalone_findings
        .iter()
        .find(|f| f.item == "n-well of MP (2 of 2)")
        .expect("standalone (2 of 2)")
        .parts[0]
        .clone();
    standalone_well2.instance.clear();
    standalone_well2.transform = MessageField::none();

    // Place X1 rotated 180° + mirrored at (0, 20000), and place a parent n-well
    // overlapping well 1's exact transformed rectangle while leaving well 2 untouched!
    let placement_t = geometry::Transform::checked(0, 20000, 180, true).expect("transform");
    let well1_top = placement_t
        .checked_rect(&rect(-500, -500, 1700, 4000))
        .expect("well 1 transformed");
    let parent_overlap = rect(
        well1_top.x1 - 200,
        well1_top.y0 + 500,
        well1_top.x1 + 800,
        well1_top.y0 + 1500,
    );
    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape("nwell", parent_overlap, "vdd")],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 0,
                        y: 20000,
                        rotation: 180,
                        mirror: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![Connection {
                            port: "vdd".to_string(),
                            net: "vdd".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let found = parent.tap_contacts(&hazard, false).unwrap();
    assert_eq!(found.len(), 2);
    let merged = found
        .iter()
        .find(|f| f.parts[0].instance.is_empty())
        .expect("merged well 1 attributed to parent");
    let untouched = found
        .iter()
        .find(|f| f.parts[0].instance == "X1")
        .expect("untouched well 2 stays X1");
    assert_ne!(merged.item, untouched.item);
    assert_eq!(untouched.parts[0].local_item, "n-well of MP (2 of 2)");
    let mut normalized = untouched.parts[0].clone();
    normalized.instance.clear();
    normalized.transform = MessageField::none();
    assert_eq!(normalized, standalone_well2);
}

/// Contact coverage across all 8 placement orientations matches standalone
/// holder-frame `ContactCoveragePart` identically; and when an item has BOTH a
/// worse failing run inside a child AND a failing run drawn by the parent,
/// `SignoffFinding.parts` preserves BOTH parts.
#[test]
fn contact_coverage_provenance_orientations_and_child_plus_parent_failures() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};
    use signoff_rust_proto::ledare::{
        ContactCoverage, ContactCoverageRules, contact_coverage as cc_answer,
    };

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 1000,
            ..Default::default()
        }))),
        source: "cc test".to_string(),
        guideline: true,
        ..Default::default()
    };

    // Child with a 2500 nm diffusion bar on port `y` beside a channel, only 1 contact at bottom
    // -> failing span > 1000 nm!
    let child_geom = Geometry {
        shapes: vec![
            shape("diff", rect(0, 0, 500, 2500), "y"),
            shape("diff", rect(500, 0, 700, 2500), ""),
            shape("poly", rect(500, -300, 700, 2800), "g"),
            shape("contact", rect(140, 140, 360, 360), "y"),
        ],
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_findings = standalone.contact_coverage(&hazard, false, false).unwrap();
    assert_eq!(standalone_findings.len(), 1);
    assert_eq!(standalone_findings[0].parts.len(), 1);
    let mut standalone_part = standalone_findings[0].parts[0].clone();
    standalone_part.instance.clear();
    standalone_part.transform = MessageField::none();

    // All 8 orientations match standalone holder-frame `ContactCoveragePart` identically.
    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let parent_lib = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![
                    CellMessage {
                        name: "top".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "X1".to_string(),
                                cell: "child".to_string(),
                                x: 3300,
                                y: -4400,
                                rotation,
                                mirror,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    CellMessage {
                        name: "child".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let parent_pkg = Package {
                top: "top".to_string(),
                modules: vec![
                    Module {
                        name: "top".to_string(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            instances: vec![Instance {
                                name: "X1".to_string(),
                                module: "child".to_string(),
                                connections: vec![Connection {
                                    port: "y".to_string(),
                                    net: "mid".to_string(),
                                    ..Default::default()
                                }],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    child_mod.clone(),
                ],
                ..Default::default()
            };
            let parent = Cells::read(
                parent_lib.encode_to_vec(),
                parent_pkg.encode_to_vec(),
                &pdk_bytes,
            )
            .expect("parent reads");
            let found = parent.contact_coverage(&hazard, false, false).unwrap();
            assert_eq!(found.len(), 1, "rot={rotation} mirror={mirror}");
            assert_eq!(found[0].item, "mid: diff");
            assert_eq!(found[0].parts.len(), 1);
            assert_eq!(found[0].parts[0].instance, "X1");
            let mut normalized = found[0].parts[0].clone();
            normalized.instance.clear();
            normalized.transform = MessageField::none();
            assert_eq!(
                normalized, standalone_part,
                "rot={rotation} mirror={mirror}"
            );
        }
    }

    // Parent adds its OWN failing diff bar on `mid` (1600 nm -> smaller failing span than
    // X1's 2500 nm bar): `mid: diff` keeps BOTH the worse child part AND the parent part!
    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        shape("diff", rect(10000, 0, 10500, 1600), "mid"),
                        shape("diff", rect(10500, 0, 10700, 1600), ""),
                        shape("poly", rect(10500, -300, 10700, 1900), "pg"),
                        shape("contact", rect(10140, 140, 10360, 360), "mid"),
                    ],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 0,
                        y: 0,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![Connection {
                            port: "y".to_string(),
                            net: "mid".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let found = parent.contact_coverage(&hazard, false, false).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "mid: diff");
    assert_eq!(found[0].parts.len(), 2);
    let child_part = found[0]
        .parts
        .iter()
        .find(|p| p.instance == "X1")
        .expect("child part");
    let parent_part = found[0]
        .parts
        .iter()
        .find(|p| p.instance.is_empty())
        .expect("parent part");
    let mut norm_child = child_part.clone();
    norm_child.instance.clear();
    norm_child.transform = MessageField::none();
    assert_eq!(norm_child, standalone_part);
    assert_eq!(parent_part.local_item, "mid: diff");
    let Some(report_rust_proto::ledare::finding_part::Detail::ContactCoverage(pc)) =
        &parent_part.detail
    else {
        panic!("expected ContactCoverage detail");
    };
    assert_eq!(pc.layer, "diff");
    assert_eq!(pc.shapes, [proto_rect(&rect(10000, 0, 10500, 1600))]);
    assert_eq!(pc.segments, [proto_rect(&rect(10000, 360, 10500, 1600))]);
    assert_eq!(pc.cuts, [proto_rect(&rect(10140, 140, 10360, 360))]);
    assert_eq!(pc.channels, [proto_rect(&rect(10500, 0, 10700, 1600))]);
    assert_eq!((pc.span_half_nm, pc.limit_half_nm), (2480, 2000));
}

/// An interior cut splitting a single 3,000 nm diffusion bar into two failing
/// runs (1,200 nm and 1,600 nm against a 1,000 nm limit) emits BOTH disconnected
/// runs with distinct segment atoms and exact doubled-nm spans (2,400 and 3,200);
/// moving that cut produces different segment and cut atoms.
#[test]
fn contact_coverage_interior_cut_splits_single_shape_into_distinct_parts() {
    use signoff_rust_proto::ledare::{
        ContactCoverage, ContactCoverageRules, contact_coverage as cc_answer,
    };

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 1000,
            ..Default::default()
        }))),
        source: "cc split test".to_string(),
        guideline: true,
        ..Default::default()
    };

    let measure_with_cut = |cut_y0: i64, cut_y1: i64| {
        let lib = Library {
            top: "top".to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![
                        shape("diff", rect(0, 0, 500, 3000), "a"),
                        shape("diff", rect(500, 0, 700, 3000), ""),
                        shape("poly", rect(500, -300, 700, 3300), "g"),
                        shape("contact", rect(140, cut_y0, 360, cut_y1), "a"),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let pkg = Package {
            top: "top".to_string(),
            modules: vec![Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::default())),
                ..Default::default()
            }],
            ..Default::default()
        };
        let read =
            Cells::read(lib.encode_to_vec(), pkg.encode_to_vec(), &pdk_bytes).expect("reads");
        read.contact_coverage(&hazard, false, false).unwrap()
    };

    // Cut at y = 1200..1400 splits the 3,000 nm bar into 1,200 nm and 1,600 nm failing runs.
    let found = measure_with_cut(1200, 1400);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].parts.len(), 2);
    let details: Vec<&report_rust_proto::ledare::ContactCoveragePart> = found[0]
        .parts
        .iter()
        .map(|p| match &p.detail {
            Some(report_rust_proto::ledare::finding_part::Detail::ContactCoverage(cc)) => {
                cc.as_ref()
            }
            other => panic!("expected ContactCoverage detail, got {other:?}"),
        })
        .collect();
    // Sorted by (y0, x0, y1, x1) of segments: lower 1,200 nm run first, upper 1,600 nm run second.
    assert_eq!(details[0].segments, [proto_rect(&rect(0, 0, 500, 1200))]);
    assert_eq!(details[0].cuts, [proto_rect(&rect(140, 1200, 360, 1400))]);
    assert_eq!(details[0].channels, [proto_rect(&rect(500, 0, 700, 3000))]);
    assert_eq!(
        (details[0].span_half_nm, details[0].limit_half_nm),
        (2400, 2000)
    );

    assert_eq!(details[1].segments, [proto_rect(&rect(0, 1400, 500, 3000))]);
    assert_eq!(details[1].cuts, [proto_rect(&rect(140, 1200, 360, 1400))]);
    assert_eq!(details[1].channels, [proto_rect(&rect(500, 0, 700, 3000))]);
    assert_eq!(
        (details[1].span_half_nm, details[1].limit_half_nm),
        (3200, 2000)
    );

    // Moving the cut by 10 nm produces distinct segment and cut atoms.
    let shifted = measure_with_cut(1210, 1410);
    assert_eq!(shifted[0].parts.len(), 2);
    assert_ne!(shifted[0].parts, found[0].parts);
}

/// Adding a parent contact on one side of a child interior cut fixes only the
/// lower run while leaving the untouched upper failing run attributed to the
/// child (`instance == "X1"`), matching the child's standalone part; whereas a
/// parent contact placed directly on the child's interior cut clears both
/// runs' child ownership.
#[test]
fn contact_coverage_per_run_cut_holder_keeps_untouched_sibling_run_on_child() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};
    use signoff_rust_proto::ledare::{
        ContactCoverage, ContactCoverageRules, contact_coverage as cc_answer,
    };

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 1000,
            ..Default::default()
        }))),
        source: "cc per-run holder test".to_string(),
        guideline: true,
        ..Default::default()
    };

    let child_geom = Geometry {
        shapes: vec![
            shape("diff", rect(0, 0, 500, 3000), "a"),
            shape("diff", rect(500, 0, 700, 3000), ""),
            shape("poly", rect(500, -300, 700, 3300), "g"),
            shape("contact", rect(140, 1200, 360, 1400), "a"),
        ],
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };

    // Standalone child: two failing runs (lower 1,200 nm and upper 1,600 nm).
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_found = standalone.contact_coverage(&hazard, false, false).unwrap();
    assert_eq!(standalone_found.len(), 1);
    assert_eq!(standalone_found[0].parts.len(), 2);
    let standalone_upper = standalone_found[0].parts[1].clone();

    // Parent adds a contact at y = 200..400, fixing the lower 1,200 nm run into
    // passing 200 nm and 800 nm runs while leaving the upper 1,600 nm run untouched.
    let parent_with_cut = |parent_cut_y0: i64, parent_cut_y1: i64, every: bool| {
        let lib = Library {
            top: "top".to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![
                CellMessage {
                    name: "top".to_string(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes: vec![shape(
                            "contact",
                            rect(140, parent_cut_y0, 360, parent_cut_y1),
                            "mid",
                        )],
                        placements: vec![Placement {
                            name: "X1".to_string(),
                            cell: "child".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                CellMessage {
                    name: "child".to_string(),
                    body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let pkg = Package {
            top: "top".to_string(),
            modules: vec![
                Module {
                    name: "top".to_string(),
                    body: Some(module::Body::Netlist(Box::new(Netlist {
                        instances: vec![Instance {
                            name: "X1".to_string(),
                            module: "child".to_string(),
                            connections: vec![Connection {
                                port: "a".to_string(),
                                net: "mid".to_string(),
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                child_mod.clone(),
            ],
            ..Default::default()
        };
        let parent =
            Cells::read(lib.encode_to_vec(), pkg.encode_to_vec(), &pdk_bytes).expect("reads");
        parent.contact_coverage(&hazard, every, false).unwrap()
    };

    // Failing-only view: only the upper 1,600 nm run fails, and it stays attributed to X1.
    let found = parent_with_cut(200, 400, false);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].parts.len(), 1);
    assert_eq!(found[0].parts[0].instance, "X1");
    let mut normalized = found[0].parts[0].clone();
    normalized.instance.clear();
    normalized.transform = MessageField::none();
    assert_eq!(normalized, standalone_upper);

    // Every-run view with a relaxed limit so all 3 runs are emitted: the two runs
    // touching the parent cut belong to the parent (""), while the untouched upper
    // run still belongs to X1.
    let relaxed = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 5000,
            ..Default::default()
        }))),
        source: "cc per-run relaxed".to_string(),
        guideline: true,
        ..Default::default()
    };
    let all_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape("contact", rect(140, 200, 360, 400), "mid")],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let all_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![Connection {
                            port: "a".to_string(),
                            net: "mid".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod.clone(),
        ],
        ..Default::default()
    };
    let all_parent = Cells::read(all_lib.encode_to_vec(), all_pkg.encode_to_vec(), &pdk_bytes)
        .expect("all_parent reads");
    let all_found = all_parent.contact_coverage(&relaxed, true, false).unwrap();
    assert_eq!(all_found.len(), 1);
    assert_eq!(all_found[0].parts.len(), 3);
    assert_eq!(
        all_found[0]
            .parts
            .iter()
            .map(|p| p.instance.as_str())
            .collect::<Vec<_>>(),
        ["", "", "X1"],
        "the two lower runs bounded by parent cut belong to parent; upper run keeps X1"
    );

    // A duplicate parent contact at the exact same coordinates as X1's interior cut
    // (1200..1400) clears child ownership on BOTH runs bounded by that cut.
    let dup = parent_with_cut(1200, 1400, false);
    assert_eq!(dup.len(), 1);
    assert_eq!(dup[0].parts.len(), 2);
    assert!(
        dup[0].parts.iter().all(|p| p.instance.is_empty()),
        "duplicate parent cut on top of child cut must clear child ownership on both runs"
    );
}

/// Two touching diffusion bars with an odd overlap span produce a half-nm join
/// midpoint and an odd `span_half_nm` (`% 2 == 1`) that matches identically in
/// the child's holder frame; and an overflowing `limit_nm * 2` clears child
/// attribution and leaves `span_half_nm`/`limit_half_nm` unset (`0`) rather
/// than saturating.
#[test]
fn contact_coverage_odd_half_nm_join_and_limit_overflow() {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};
    use signoff_rust_proto::ledare::{
        ContactCoverage, ContactCoverageRules, contact_coverage as cc_answer,
    };

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: 1000,
            ..Default::default()
        }))),
        source: "cc odd half-nm test".to_string(),
        guideline: true,
        ..Default::default()
    };

    // Vertical bar (y = 0..1000, along_y = true) joined to horizontal bar
    // (x = 400..1200, y = 0..301, along_y = false): midpoint y = 150.5 nm,
    // longest path = (1000 - 150.5) + (1200 - 400) = 1649.5 nm -> 3299 half-nm.
    let child_geom = Geometry {
        shapes: vec![
            shape("diff", rect(0, 0, 400, 1000), "a"),
            shape("diff", rect(-200, 0, 0, 1000), ""),
            shape("poly", rect(-200, -200, 0, 1200), "g1"),
            shape("diff", rect(400, 0, 1200, 301), "a"),
            shape("diff", rect(400, 301, 1200, 501), ""),
            shape("poly", rect(200, 301, 1400, 501), "g2"),
        ],
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };

    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_found = standalone.contact_coverage(&hazard, false, false).unwrap();
    assert_eq!(standalone_found.len(), 1);
    assert_eq!(standalone_found[0].parts.len(), 1);
    let Some(report_rust_proto::ledare::finding_part::Detail::ContactCoverage(cc)) =
        &standalone_found[0].parts[0].detail
    else {
        panic!("expected ContactCoverage detail");
    };
    assert_eq!(cc.span_half_nm, 3299);
    assert_eq!(cc.span_half_nm % 2, 1);
    assert_eq!(cc.limit_half_nm, 2000);

    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 5000,
                        y: 3000,
                        rotation: 90,
                        mirror: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![Connection {
                            port: "a".to_string(),
                            net: "mid".to_string(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let found = parent.contact_coverage(&hazard, false, false).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].parts.len(), 1);
    assert_eq!(found[0].parts[0].instance, "X1");
    let mut normalized = found[0].parts[0].clone();
    normalized.instance.clear();
    normalized.transform = MessageField::none();
    assert_eq!(normalized, standalone_found[0].parts[0]);

    // Overflowing `limit_nm * 2` (`i64::MAX`) leaves exact half-nm unset (0) and
    // conservatively clears child attribution rather than saturating to i64::MAX.
    let overflow_hazard = ContactCoverage {
        answer: Some(cc_answer::Answer::Limits(Box::new(ContactCoverageRules {
            diffusion_without_contact_nm: i64::MAX,
            ..Default::default()
        }))),
        source: "cc overflow test".to_string(),
        guideline: true,
        ..Default::default()
    };
    let overflow_found = parent
        .contact_coverage(&overflow_hazard, true, false)
        .unwrap();
    assert_eq!(overflow_found.len(), 1);
    assert_eq!(overflow_found[0].parts.len(), 1);
    assert_eq!(overflow_found[0].parts[0].instance, "");
    let Some(report_rust_proto::ledare::finding_part::Detail::ContactCoverage(occ)) =
        &overflow_found[0].parts[0].detail
    else {
        panic!("expected ContactCoverage detail");
    };
    assert_eq!((occ.span_half_nm, occ.limit_half_nm), (0, 0));
}
