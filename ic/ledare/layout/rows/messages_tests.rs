//! That the declarations come back from their message as they went in, each
//! kind of row and of value, and a gap and an alignment of every kind; and
//! that a request that places nothing that it can is answered with the
//! failure's kind and words.

use super::*;
use crate::native::MEASURES;

fn value(v: Value) -> message::Value {
    value_message(&v)
}

fn declarations() -> message::Declarations {
    let rows = [
        Native::Cell(CellRow::Taps(Taps {
            name: "top".into(),
            net: "vdd".into(),
            rail_width: Value::Int(500),
            contact_rows: Value::Other {
                repr: "<Rows.TWO: 2>".into(),
                truthy: true,
                zero: false,
                one: false,
                int: Some(2),
            },
            width: Value::None,
            ring: "guard".into(),
            around: String::new(),
            source: Some("ota_layout.py:31".into()),
        })),
        Native::Cell(CellRow::Transistors(Transistors {
            name: "pair".into(),
            left: vec!["M1".into(), "M2".into()],
            right: Some(vec!["M2".into(), "M1".into()]),
            marks: vec!["~".into()],
            sd: Value::Str("down".into()),
            dummies: Value::Bool(true),
            butted: Value::Other {
                repr: "1.5".into(),
                truthy: true,
                zero: false,
                one: false,
                int: None,
            },
            source: None,
        })),
        Native::Resistors(Resistors {
            left: vec!["R1".into()],
            right: None,
            name: Value::Str("loads".into()),
            flipped: Value::Tuple(vec![Value::Str("R1".into())]),
            flipped_names: vec!["R1".into()],
        }),
        Native::Capacitors(Capacitors {
            names: vec!["CC".into()],
            name: Value::Str("cc".into()),
            contacts: Value::List(vec![Value::Int(-3), Value::None]),
        }),
        Native::Other(Value::Str("a".into())),
        Native::Other(Value::None),
    ];
    let gaps = [
        StatedGap::Nm(0),
        StatedGap::AtLeast(250),
        StatedGap::Nm(-5),
        StatedGap::Other(Value::Bool(false)),
        StatedGap::Other(Value::Str("x".into())),
    ];
    message::Declarations {
        frames: vec![
            message::DeclaredFrame {
                name: "core".into(),
                rows: rows.iter().map(row_message).collect(),
                gaps: gaps.iter().map(gap_message).collect(),
                ..Default::default()
            },
            message::DeclaredFrame {
                other: true,
                ..Default::default()
            },
        ],
        gaps: vec![gap_message(&StatedGap::AtLeast(0))],
        align: MessageField::some(value(Value::Tuple(vec![
            Value::Str("ground".into()),
            Value::Str("rz".into()),
        ]))),
        ..Default::default()
    }
}

#[test]
fn declarations_come_back_from_their_message() {
    let found = declarations();
    for frame in &found.frames {
        let rows: Vec<message::DeclaredRow> = frame
            .rows
            .iter()
            .map(|r| row_message(&native_of(r)))
            .collect();
        assert_eq!(rows, frame.rows);
        let gaps: Vec<message::StatedGap> =
            frame.gaps.iter().map(|g| gap_message(&gap_of(g))).collect();
        assert_eq!(gaps, frame.gaps);
    }
    assert_eq!(
        value_message(&value_of(found.align.as_option())),
        *found.align.as_option().expect("an alignment")
    );
    // Unset, a value is None, and a gap of no kind none of the gaps.
    assert_eq!(value_of(None), Value::None);
    assert_eq!(
        gap_of(&message::StatedGap::default()),
        StatedGap::Other(Value::None)
    );
}

#[test]
fn place_rows_s_rows_are_one_frame_of_no_name() {
    let mut found = declarations();
    assert!(rows_of(&found).is_none());
    found.frames.truncate(1);
    found.frames[0].name.clear();
    assert!(rows_of(&found).is_none(), "an alignment is place_frames'");
    found.align = MessageField::default();
    assert!(rows_of(&found).is_some());
}

#[test]
fn a_request_of_no_rules_fails_with_its_kind_and_words() {
    let request = message::PlaceRequest::default();
    let result = place(&request);
    let Some(message::place_result::Result::Problems(problems)) = result.result else {
        panic!("a request of no rules places nothing");
    };
    assert!(problems.problems.is_empty());
    assert!(problems.failure.is_set());
}

#[test]
fn a_problem_names_the_row_that_its_path_is() {
    assert_eq!(row_index("rows[2]"), Some(2));
    assert_eq!(row_index("rows[02]"), Some(2));
    for path in ["", "rows[+2]", "rows[2].sd", "rows[]", "frames[1]"] {
        assert_eq!(row_index(path), None, "{path}");
    }
}

use circuit_rust_proto::ledare::{Device, Mosfet, Netlist, Polarity};

/// A row of taps on `net` named `name`, every option at its default.
fn tap(net: &str, name: &str) -> Taps {
    Taps {
        name: name.into(),
        ..Taps::on(net)
    }
}

/// A row of one transistor, `device`, turned `sd`.
fn transistors(device: &str, name: &str, sd: &str) -> Transistors {
    Transistors {
        name: name.into(),
        left: vec![device.into()],
        right: None,
        marks: Vec::new(),
        sd: Value::Str(sd.into()),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("inverter_layout.py:7".into()),
    }
}

fn mosfet(polarity: Polarity, bulk: &str) -> Mosfet {
    Mosfet {
        d: "out".into(),
        g: "in".into(),
        s: bulk.into(),
        b: bulk.into(),
        cell: "cell".into(),
        device_class: "core".into(),
        polarity: polarity.into(),
        finger_width_nm: 1000,
        length_nm: 500,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

/// A request that places an inverter's rows on gf180mcuD, `rows` from the
/// top down, with `gaps` between them, as `place_rows` does.
fn inverter(rows: Vec<Native>, gaps: Vec<StatedGap>) -> message::PlaceRequest {
    let devices = [
        ("MP", mosfet(Polarity::PMOS, "vdd")),
        ("MN", mosfet(Polarity::NMOS, "vss")),
    ];
    message::PlaceRequest {
        rules: MessageField::some(crate::fixtures::descriptor("gf180mcuD")),
        declarations: MessageField::some(message::Declarations {
            frames: vec![message::DeclaredFrame {
                rows: rows.iter().map(row_message).collect(),
                gaps: gaps.iter().map(gap_message).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        circuit: MessageField::some(Module {
            name: "inverter".into(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: devices
                    .into_iter()
                    .map(|(name, m)| Device {
                        name: name.into(),
                        kind: Some(device::Kind::Mosfet(Box::new(m))),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn inverter_rows() -> Vec<Native> {
    vec![
        Native::Cell(CellRow::Taps(tap("vdd", "power"))),
        Native::Cell(CellRow::Transistors(transistors("MP", "pmos", "down"))),
        Native::Cell(CellRow::Transistors(transistors("MN", "nmos", "up"))),
        Native::Cell(CellRow::Taps(tap("vss", "ground"))),
    ]
}

/// The failure that `request` is refused with: its kind and its words.
fn refused(request: &message::PlaceRequest) -> (message::failure::Kind, String) {
    let Some(message::place_result::Result::Problems(problems)) = place(request).result else {
        panic!("the request places its rows");
    };
    let failure = problems.failure.as_option().expect("a failure");
    (
        failure.kind.as_known().expect("a kind"),
        failure.words.clone(),
    )
}

#[test]
fn an_inverter_s_rows_place() {
    let found = place(&inverter(inverter_rows(), Vec::new()));
    assert!(matches!(
        found.result,
        Some(message::place_result::Result::Placed(_))
    ));
}

#[test]
fn declarations_that_python_s_constructors_refuse_are_refused_so() {
    use message::failure::Kind;
    let at_least = |nm| {
        vec![
            StatedGap::AtLeast(0),
            StatedGap::AtLeast(nm),
            StatedGap::Nm(0),
        ]
    };
    assert_eq!(
        refused(&inverter(inverter_rows(), at_least(-1))),
        (
            Kind::ROWS,
            "at_least(-1): a gap is nonnegative integer nanometres".into()
        )
    );
    let mut rows = inverter_rows();
    rows[3] = Native::Cell(CellRow::Taps(Taps {
        contact_rows: Value::Str("two".into()),
        source: Some("inverter_layout.py:9".into()),
        ..tap("vss", "ground")
    }));
    assert_eq!(
        refused(&inverter(rows, Vec::new())),
        (
            Kind::DECLARATION,
            "inverter_layout.py:9: tap(\"vss\", name=\"ground\", contact_rows=\"two\"): \
             contact_rows is \"two\"; a tap's contact rows are a whole number from 1"
                .into()
        )
    );
    let mut rows = inverter_rows();
    rows[0] = Native::Cell(CellRow::Taps(Taps {
        rail_width: Value::Int(-5),
        width: Value::Int(2000),
        ..tap("vdd", "power")
    }));
    assert_eq!(
        refused(&inverter(rows, Vec::new())),
        (
            Kind::DECLARATION,
            "tap(\"vdd\", name=\"power\", rail_width=-5, width=2000): rail_width is -5; a \
             rail's width is a positive whole number of nanometres, or None for the PDK's least"
                .into()
        )
    );
    let mut rows = inverter_rows();
    rows.push(Native::Resistors(Resistors {
        left: vec!["R1".into()],
        right: None,
        name: Value::Str("loads".into()),
        flipped: Value::Str("R1".into()),
        flipped_names: Vec::new(),
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    assert!(
        words.starts_with("resistors('R1', name='loads', flipped='R1'): "),
        "{words}"
    );
    let mut rows = inverter_rows();
    rows.push(Native::Capacitors(Capacitors {
        names: vec!["C1".into(), "C2".into()],
        name: Value::Str("cc".into()),
        contacts: Value::Str("left".into()),
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    assert!(
        words.starts_with("capacitors('C1 C2', name='cc', contacts='left'): it names 2 capacitors"),
        "{words}"
    );
}

#[test]
fn a_frame_and_the_gaps_between_frames_are_refused_as_python_refuses_them() {
    use message::failure::Kind;
    let mut request = inverter(inverter_rows(), Vec::new());
    let declarations = request.declarations.as_option_mut().expect("declarations");
    declarations.frames[0].name = "1st".into();
    let second = declarations.frames[0].clone();
    declarations.frames.push(message::DeclaredFrame {
        name: "second".into(),
        ..second
    });
    declarations.align = MessageField::some(value(Value::Str("top".into())));
    let (kind, words) = refused(&request);
    assert_eq!(kind, Kind::ROWS);
    assert_eq!(
        words,
        "frame('1st'): a frame's name is a letter or _, then letters, digits or _"
    );
    let declarations = request.declarations.as_option_mut().expect("declarations");
    declarations.frames[0].name = "first".into();
    declarations.gaps = vec![gap_message(&StatedGap::AtLeast(-3))];
    assert_eq!(
        refused(&request),
        (
            Kind::ROWS,
            "at_least(-3): a gap is nonnegative integer nanometres".into()
        )
    );
}

#[test]
fn rows_placed_again_are_measured_at_their_least_once() {
    // The inverter's rows, placed, then again at other gaps and again
    // found: measured with every gap at its least once; with another row's
    // name, or poly kept at the PDK's least, anew. The rows' names are
    // this test's own, so that no other test measured them before.
    use std::sync::atomic::Ordering;
    let named = |suffix: &str| -> Vec<Native> {
        inverter_rows()
            .into_iter()
            .map(|row| match row {
                Native::Cell(CellRow::Taps(t)) => Native::Cell(CellRow::Taps(Taps {
                    name: format!("{}_{suffix}", t.name),
                    ..t
                })),
                Native::Cell(CellRow::Transistors(t)) => {
                    Native::Cell(CellRow::Transistors(Transistors {
                        name: format!("{}_{suffix}", t.name),
                        ..t
                    }))
                }
                row => row,
            })
            .collect()
    };
    let before = MEASURES.load(Ordering::Relaxed);
    let first = inverter(named("counted"), Vec::new());
    assert!(matches!(
        place(&first).result,
        Some(message::place_result::Result::Placed(_))
    ));
    let mut again = inverter(
        named("counted"),
        vec![
            StatedGap::AtLeast(0),
            StatedGap::Nm(500),
            StatedGap::AtLeast(0),
        ],
    );
    again.again = MessageField::some(message::Again {
        at: MessageField::some(message::At {
            frames: vec![message::Gaps {
                nm: vec![0, 900, 0],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    });
    place(&again);
    assert_eq!(MEASURES.load(Ordering::Relaxed) - before, 1);
    place(&inverter(named("renamed"), Vec::new()));
    assert_eq!(MEASURES.load(Ordering::Relaxed) - before, 2);
    let mut least = inverter(named("counted"), Vec::new());
    least.least_rows = vec!["poly".into()];
    place(&least);
    assert_eq!(MEASURES.load(Ordering::Relaxed) - before, 3);
}
