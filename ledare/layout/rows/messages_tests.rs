// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That the declarations come back from their message as they went in, each
//! kind of row and of value, and a gap and an alignment of every kind; that
//! a request that places nothing that it can is answered with the
//! failure's kind and words; and the rows' problems in words.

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
            tap: Value::Str("down".into()),
            flipped: Value::Tuple(vec![Value::Str("R1".into())]),
            flipped_names: vec!["R1".into()],
            turned: Vec::new(),
            source: Some("a.py:3".into()),
        }),
        Native::Capacitors(Capacitors {
            names: vec!["CC".into()],
            name: Value::Str("cc".into()),
            contacts: Value::List(vec![Value::Int(-3), Value::None]),
            turned: Vec::new(),
            source: None,
        }),
        Native::Diodes(Diodes {
            names: vec!["D1".into()],
            name: Value::Str("guard".into()),
            source: Some("diodes.stk:4".into()),
        }),
        Native::Instances(Instances {
            left: vec!["X1".into(), "X2".into()],
            right: Some(vec!["X3".into(), "X4".into()]),
            name: Value::Int(7),
            mirrored: vec!["X2".into(), "X9".into()],
            turned: vec![("X4".into(), 270), ("X1".into(), 45)],
            source: Some("buffer.stk:5".into()),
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
/// top down, with `gaps` between them, as `place_rows` does, of a module
/// that lists its nets, as a schematic's does.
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
                nets: ["out", "in", "vdd", "vss"].map(String::from).to_vec(),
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
fn declarations_refuse_invalid_names_sizes_and_patterns() {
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
        tap: Value::Str("down".into()),
        flipped: Value::Str("R1".into()),
        flipped_names: Vec::new(),
        turned: Vec::new(),
        source: Some("layout.py:7".into()),
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    // After the row's source, as a row of transistors' refusal.
    assert!(
        words.starts_with("layout.py:7: resistors('R1', name='loads', tap='down', flipped='R1'): "),
        "{words}"
    );
    let mut rows = inverter_rows();
    rows.push(Native::Capacitors(Capacitors {
        names: vec!["C1".into(), "C2".into()],
        name: Value::Str("cc".into()),
        contacts: Value::Str("left".into()),
        turned: Vec::new(),
        source: None,
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    assert!(
        words.starts_with("capacitors('C1 C2', name='cc', contacts='left'): it names 2 capacitors"),
        "{words}"
    );
    let mut rows = inverter_rows();
    rows.push(Native::Diodes(Diodes {
        names: vec!["D1".into(), "D2".into()],
        name: Value::Str("guard".into()),
        source: Some("diodes.stk:4".into()),
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    assert!(
        words.starts_with("diodes.stk:4: diodes('D1 D2', name='guard'): it names 2 diodes"),
        "{words}"
    );
}

/// The inverter's rows with MP in a ring of vdd and a second ring of the
/// substrate's taps on `outer` around it, from the top down, MN below
/// them, over its own tap.
fn second_ring(outer: &str) -> Vec<Native> {
    let ringed = |net: &str, name: &str, ring: &str, around: &str, line: u32| {
        Native::Cell(CellRow::Taps(Taps {
            ring: ring.into(),
            around: around.into(),
            source: Some(format!("ringed_layout.py:{line}")),
            ..tap(net, name)
        }))
    };
    vec![
        ringed(outer, "otop", "otop", "rtop", 3),
        ringed("vdd", "rtop", "rtop", "", 4),
        Native::Cell(CellRow::Transistors(transistors("MP", "pmos", "down"))),
        ringed("vdd", "rbot", "rtop", "", 6),
        ringed(outer, "obot", "otop", "rtop", 7),
        Native::Cell(CellRow::Transistors(transistors("MN", "nmos", "up"))),
        ringed("vss", "ground", "", "", 9),
    ]
}

#[test]
fn a_second_rings_net_that_the_schematic_hasnt_is_refused_at_its_rows() {
    // A second ring's taps are of any net's, which the bulk checks read
    // against its inner ring's region, a shared well and the substrate,
    // but none against the schematic, so only the schematic's nets hold
    // it to a net that is: on one that it hasn't, each of its two rows is
    // refused, after its source, in the drawing's words, before anything
    // is placed; on the substrate's net, vss, it places.
    let request = inverter(second_ring("vsx"), Vec::new());
    let Some(message::place_result::Result::Problems(problems)) = place(&request).result else {
        panic!("a second ring of no net of the schematic is refused");
    };
    assert!(problems.failure.is_unset());
    assert_eq!((problems.frame.as_str(), problems.index), ("", 0));
    assert_eq!(
        problems
            .problems
            .iter()
            .map(|p| (p.path.as_str(), p.wrong.as_str(), p.source.as_deref()))
            .collect::<Vec<_>>(),
        [
            (
                "rows[0]",
                "inverter has no net 'vsx'",
                Some("ringed_layout.py:3")
            ),
            (
                "rows[4]",
                "inverter has no net 'vsx'",
                Some("ringed_layout.py:7")
            ),
        ]
    );
    let declared = request.declarations.as_option().expect("declarations");
    assert!(
        rendered(&problems, declared).starts_with(
            "ringed_layout.py:3: tap(\"vsx\", name=\"otop\", ring=\"otop\", around=\"rtop\"): \
             inverter has no net 'vsx'; a tap row is on one of the schematic's nets: name it \
             as the schematic does\n\
             ringed_layout.py:7: tap(\"vsx\", name=\"obot\", ring=\"otop\", around=\"rtop\"): \
             inverter has no net 'vsx'; "
        ),
        "{}",
        rendered(&problems, declared)
    );
    assert!(matches!(
        place(&inverter(second_ring("vss"), Vec::new())).result,
        Some(message::place_result::Result::Placed(_))
    ));
}

#[test]
fn a_frames_tap_row_on_no_net_of_the_schematic_is_refused_by_its_frame() {
    // The inverter in two frames side by side, MP over its tap and MN over
    // its own: the first frame, from the left, whose tap rows stand on a
    // net that the schematic hasn't is refused, by its name and its place
    // among the frames; on the schematic's nets, they place.
    let framed = |ground: &str| {
        let mut request = inverter(Vec::new(), Vec::new());
        let declarations = request.declarations.as_option_mut().expect("declarations");
        let rows = inverter_rows();
        let mut n = rows[2..].to_vec();
        n[1] = Native::Cell(CellRow::Taps(tap(ground, "ground")));
        declarations.frames = [("p", &rows[..2]), ("n", &n[..])]
            .map(|(name, rows)| message::DeclaredFrame {
                name: name.into(),
                rows: rows.iter().map(row_message).collect(),
                ..Default::default()
            })
            .to_vec();
        declarations.align = MessageField::some(value(Value::Str("top".into())));
        request
    };
    let Some(message::place_result::Result::Problems(problems)) = place(&framed("vsx")).result
    else {
        panic!("the second frame's tap row of no net of the schematic is refused");
    };
    assert_eq!((problems.frame.as_str(), problems.index), ("n", 1));
    assert_eq!(
        problems
            .problems
            .iter()
            .map(|p| (p.path.as_str(), p.wrong.as_str()))
            .collect::<Vec<_>>(),
        [("rows[1]", "inverter has no net 'vsx'")]
    );
    assert!(matches!(
        place(&framed("vss")).result,
        Some(message::place_result::Result::Placed(_))
    ));
}

#[test]
fn frames_refuse_invalid_names_and_negative_gaps() {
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

fn problem(path: &str, wrong: &str, valid: &str) -> message::Problem {
    message::Problem {
        path: path.into(),
        wrong: wrong.into(),
        valid: valid.into(),
        ..Default::default()
    }
}

fn row_of_pair(name: &str, source: &str) -> Native {
    Native::Cell(CellRow::Transistors(Transistors {
        name: name.into(),
        left: vec!["M1".into()],
        right: Some(vec!["M2".into()]),
        marks: Vec::new(),
        sd: Value::Str("up".into()),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some(source.into()),
    }))
}

fn declared_frame(name: &str, rows: &[Native]) -> message::DeclaredFrame {
    message::DeclaredFrame {
        name: name.into(),
        rows: rows.iter().map(row_message).collect(),
        ..Default::default()
    }
}

#[test]
fn the_rows_problems_name_their_rows() {
    // Each problem of a row after its source and its declaration, numbered
    // among the rows as place_rows takes them; a problem of them all after
    // place_rows(...); any other path as it is; then the rows.
    let top = Native::Cell(CellRow::Taps(Taps {
        name: "top".into(),
        source: Some("a.py:1".into()),
        ..Taps::on("vdd")
    }));
    let loads = Native::Resistors(Resistors {
        left: vec!["R1".into(), "R2".into()],
        right: None,
        name: Value::Str("loads".into()),
        tap: Value::Str("down".into()),
        flipped: Value::Tuple(Vec::new()),
        flipped_names: Vec::new(),
        turned: Vec::new(),
        source: Some("a.py:3".into()),
    });
    let ground = Native::Cell(CellRow::Taps(Taps {
        name: "ground".into(),
        source: Some("a.py:4".into()),
        ..Taps::on("vss")
    }));
    let declared = message::Declarations {
        frames: vec![declared_frame(
            "",
            &[top, row_of_pair("pair", "a.py:2"), loads, ground],
        )],
        ..Default::default()
    };
    let problems = message::Problems {
        problems: vec![
            problem("rows[1]", "wrong", "valid"),
            problem("", "nothing", ""),
            problem("rows[2].sd", "deep", ""),
        ],
        ..Default::default()
    };
    assert_eq!(
        rendered(&problems, &declared),
        [
            "a.py:2: row(\"M1 | M2\", sd=\"up\", name=\"pair\"): wrong; valid",
            "place_rows(...): nothing",
            "rows[3].sd: deep",
            "",
            "Rows:",
            "    tap(\"vdd\", name=\"top\"),  # rows[0]",
            "    row(\"M1 | M2\", sd=\"up\", name=\"pair\"),  # rows[1]",
            "    resistors('R1 R2', name='loads', tap='down'),  # rows[2]",
            "    tap(\"vss\", name=\"ground\"),  # rows[3]",
        ]
        .join("\n")
    );
    let paths: Vec<String> = numbered(&problems, &declared)
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert_eq!(paths, ["rows[1]", "", "rows[3].sd"]);
}

#[test]
fn a_frames_problems_are_within_it() {
    let declared = message::Declarations {
        frames: vec![
            declared_frame("left", &[row_of_pair("other", "a.py:9")]),
            declared_frame("core", &[row_of_pair("pair", "a.py:2")]),
        ],
        ..Default::default()
    };
    let problems = message::Problems {
        problems: vec![
            problem("rows[0]", "wrong", ""),
            problem("", "all", ""),
            // A row past the frame's, as it is within the frame.
            problem("rows[7]", "past", ""),
        ],
        frame: "core".into(),
        index: 1,
        ..Default::default()
    };
    assert_eq!(
        rendered(&problems, &declared),
        [
            "a.py:2: row(\"M1 | M2\", sd=\"up\", name=\"pair\"): wrong",
            "frame('core', ...): all",
            "frames[1].rows[7]: past",
            "",
            "Rows of frame('core', ...):",
            "    row(\"M1 | M2\", sd=\"up\", name=\"pair\"),  # frames[1].rows[0]",
        ]
        .join("\n")
    );
    let paths: Vec<String> = numbered(&problems, &declared)
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert_eq!(
        paths,
        ["frames[1].rows[0]", "frames[1]", "frames[1].rows[7]"]
    );
}

#[test]
fn multi_frame_problems_render_and_number_within_each_frame() {
    let loads = Native::Resistors(Resistors {
        left: vec!["R1".into()],
        right: None,
        name: Value::Str("loads".into()),
        tap: Value::Str("down".into()),
        flipped: Value::Tuple(Vec::new()),
        flipped_names: Vec::new(),
        turned: Vec::new(),
        source: Some("a.py:5".into()),
    });
    let declared = message::Declarations {
        frames: vec![
            declared_frame("left", &[loads, row_of_pair("pair_l", "a.py:9")]),
            declared_frame("right", &[row_of_pair("pair_r", "b.py:2")]),
        ],
        ..Default::default()
    };
    let problems = message::Problems {
        frames: vec![
            message::FrameProblems {
                problems: vec![problem("rows[0]", "left wrong", "left valid")],
                frame: "left".into(),
                index: 0,
                ..Default::default()
            },
            message::FrameProblems {
                problems: vec![problem("rows[0]", "right wrong", "right valid")],
                frame: "right".into(),
                index: 1,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        rendered(&problems, &declared),
        [
            "a.py:9: row(\"M1 | M2\", sd=\"up\", name=\"pair_l\"): left wrong; left valid",
            "b.py:2: row(\"M1 | M2\", sd=\"up\", name=\"pair_r\"): right wrong; right valid",
            "",
            "Rows of frame('left', ...):",
            "    resistors('R1', name='loads', tap='down'),  # frames[0].rows[0]",
            "    row(\"M1 | M2\", sd=\"up\", name=\"pair_l\"),  # frames[0].rows[1]",
            "",
            "Rows of frame('right', ...):",
            "    row(\"M1 | M2\", sd=\"up\", name=\"pair_r\"),  # frames[1].rows[0]",
        ]
        .join("\n")
    );
    let paths: Vec<String> = numbered(&problems, &declared)
        .into_iter()
        .map(|p| p.path)
        .collect();
    assert_eq!(paths, ["frames[0].rows[1]", "frames[1].rows[0]"]);
}

#[test]
fn a_row_without_a_source_is_named_by_its_declaration_alone() {
    let declared = message::Declarations {
        frames: vec![declared_frame(
            "",
            &[Native::Cell(CellRow::Taps(Taps::on("vss")))],
        )],
        ..Default::default()
    };
    let problems = message::Problems {
        problems: vec![problem("rows[0]", "w", "v")],
        ..Default::default()
    };
    assert!(
        rendered(&problems, &declared).starts_with("tap(\"vss\"): w; v\n"),
        "{}",
        rendered(&problems, &declared)
    );
}

#[test]
fn a_leading_row_is_a_number_in_brackets() {
    assert_eq!(leading_row("rows[2]"), Some((2, 7)));
    assert_eq!(leading_row("rows[02].sd"), Some((2, 8)));
    assert_eq!(leading_row("rows[]"), None);
    assert_eq!(leading_row("rows[2"), None);
    assert_eq!(leading_row("rows[x]"), None);
    assert_eq!(leading_row("frames[1].rows[2]"), None);
    assert_eq!(leading_row("rows[99999999999999999999999]"), None);
}

mod rows_of_cells {
    //! A row of cells through the placement's messages: the children's
    //! cells and modules that the request carries, the placements that the
    //! result carries, and two different cells of one name refused.

    use super::*;
    use crate::fixtures::{cell_modules, cells, unit};

    /// The request that places the row of cells `names` on gf180mcuD, of
    /// testdata/cells_circuit.txtpb's top, with `libraries`.
    fn request(names: &[&str], libraries: Vec<Library>) -> message::PlaceRequest {
        let modules = cell_modules();
        let row = Native::Instances(Instances {
            left: names.iter().map(|n| n.to_string()).collect(),
            right: None,
            name: Value::from("stages"),
            mirrored: vec!["X2".into()],
            turned: vec![("X2".into(), 90)],
            source: None,
        });
        message::PlaceRequest {
            rules: MessageField::some(crate::fixtures::descriptor("gf180mcuD")),
            declarations: MessageField::some(message::Declarations {
                frames: vec![message::DeclaredFrame {
                    rows: vec![row_message(&row)],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            circuit: MessageField::some(modules["top"].clone()),
            cells: libraries,
            modules: modules.into_values().filter(|m| m.name != "top").collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_result_carries_the_cells_placements() {
        let found = place(&request(
            &["X1", "X2"],
            vec![unit("gf180mcuD"), unit("gf180mcuD"), cells("gf180mcuD")],
        ));
        let Some(message::place_result::Result::Placed(placed)) = found.result else {
            panic!("the row of cells is placed: {found:?}");
        };
        let placements = &placed.placed_rows[0].placements;
        let found: Vec<(&str, &str, i32, bool)> = placements
            .iter()
            .map(|p| (p.name.as_str(), p.cell.as_str(), p.rotation, p.mirror))
            .collect();
        // X2 mirrored left to right and turned a quarter: a mirror about x
        // and three quarters.
        assert_eq!(found, [("X1", "unit", 0, false), ("X2", "unit", 270, true)]);
        assert!(placed.rows.as_option().expect("rows").shapes.is_empty());
        // Its cells' shapes on the routing's metals are metal objects of
        // their layer: X1's y column on m3 among them.
        let rows = placed.rows.as_option().expect("rows");
        let metal = rows
            .objects
            .iter()
            .find(|o| o.name.starts_with("metal.stages.X1.") && o.net == "mid")
            .expect("X1's y column");
        assert_eq!(metal.layers.as_slice(), &["m3".to_string()][..]);
        let rail = rows.rows[0]
            .contacts
            .iter()
            .find(|c| c.name == "stages.X2.vss")
            .expect("X2's vss rail");
        assert_eq!(
            rail.kind,
            EnumValue::from(view::contact::Kind::RAIL),
            "a rail turned a quarter is a rail still"
        );
    }

    #[test]
    fn two_different_cells_of_a_module_that_a_row_places_are_refused() {
        let mut other = unit("gf180mcuD");
        other.pdk = "sky130A".into();
        let found = place(&request(&["X1", "X2"], vec![unit("gf180mcuD"), other]));
        let Some(message::place_result::Result::Problems(problems)) = found.result else {
            panic!("two different cells of one name are refused");
        };
        let failure = problems.failure.as_option().expect("a failure");
        assert_eq!(failure.kind, EnumValue::from(message::failure::Kind::ROWS));
        assert!(
            failure
                .words
                .ends_with("two different cells are named unit"),
            "{}",
            failure.words
        );
    }

    #[test]
    fn different_cells_of_a_module_that_no_row_places_are_never_checked() {
        // double's cells twice, different, and wide's, beside the unit's
        // that X1 and X2 need: only the modules that the rows place are looked up,
        // as `Layout` looks them up, so the row is placed as with unit's
        // alone, byte for byte.
        let mut other = cells("gf180mcuD");
        other.pdk = "sky130A".into();
        let alone = place(&request(&["X1", "X2"], vec![unit("gf180mcuD")]));
        let found = place(&request(
            &["X1", "X2"],
            vec![
                cells("gf180mcuD"),
                unit("gf180mcuD"),
                other,
                crate::fixtures::alone("gf180mcuD", "wide"),
            ],
        ));
        let Some(message::place_result::Result::Placed(placed)) = &found.result else {
            panic!("the row of cells is placed: {found:?}");
        };
        let Some(message::place_result::Result::Placed(expected)) = &alone.result else {
            panic!("the row of cells is placed: {alone:?}");
        };
        assert_eq!(placed.encode_to_vec(), expected.encode_to_vec());
    }

    #[test]
    fn a_row_of_cells_that_its_constructor_refuses_is_refused_after_its_code() {
        let mut found = request(&["X1"], vec![unit("gf180mcuD")]);
        let declarations = found.declarations.as_option_mut().expect("declarations");
        let Some(message::declared_row::Row::Instances(row)) =
            declarations.frames[0].rows[0].row.as_mut()
        else {
            panic!("a row of cells");
        };
        row.turned[0].degrees = 45;
        row.turned[0].instance = "X1".into();
        row.mirrored.clear();
        let result = place(&found);
        let Some(message::place_result::Result::Problems(problems)) = result.result else {
            panic!("a turn of 45 degrees is refused");
        };
        assert_eq!(
            problems.failure.as_option().expect("a failure").words,
            "instances('X1', name='stages', turned={'X1': 45}): turns X1 45 degrees; a turn is \
             counterclockwise, 90, 180 or 270"
        );
    }

    #[test]
    fn a_meet_comes_back_from_its_message_and_reaches_the_placement() {
        let pins = |row: &str, half: Half| Pins {
            row: row.to_string(),
            half,
            net: "mid".to_string(),
            filter: None,
        };
        for (a, b, source) in [
            (Half::Whole, Half::Left, Some("dac.stk:9".to_string())),
            (Half::Right, Half::Whole, None),
        ] {
            let meet = Meet {
                a: pins("above", a),
                b: pins("below", b),
                source,
            };
            assert_eq!(meet_of(&meet_message(&meet)), meet);
        }
        // The request's meets are the placement's, which refuses one that
        // names no row of cells.
        let mut found = request(&["X1", "X2"], vec![unit("gf180mcuD"), cells("gf180mcuD")]);
        found
            .declarations
            .get_or_insert_default()
            .meets
            .push(meet_message(&Meet {
                a: pins("above", Half::Whole),
                b: pins("stages", Half::Whole),
                source: Some("dac.stk:9".to_string()),
            }));
        let Some(message::place_result::Result::Problems(problems)) = place(&found).result else {
            panic!("a meet of no row of cells is refused");
        };
        assert_eq!(
            problems.failure.as_option().map(|f| f.words.as_str()),
            Some(
                "dac.stk:9: meet(contact_set(above, net(\"mid\")), contact_set(stages, net(\"mid\"))): \
                 'above' is no row of cells of the frame: a meet joins cells' pins"
            )
        );
    }

    /// A request on sky130A of testdata/cells_circuit.txtpb's top, its
    /// `frames` aligned at their tops where there are several, and
    /// `line_ups`.
    fn lined_request(
        frames: Vec<message::DeclaredFrame>,
        line_ups: &[LineUp],
    ) -> message::PlaceRequest {
        let modules = cell_modules();
        let align = (frames.len() > 1).then(|| value_message(&Value::from("top")));
        message::PlaceRequest {
            rules: MessageField::some(crate::fixtures::descriptor("sky130A")),
            declarations: MessageField::some(message::Declarations {
                frames,
                align: align.map_or_else(MessageField::none, MessageField::some),
                line_ups: line_ups.iter().map(line_up_message).collect(),
                ..Default::default()
            }),
            circuit: MessageField::some(modules["top"].clone()),
            cells: vec![unit("sky130A"), cells("sky130A")],
            modules: modules.into_values().filter(|m| m.name != "top").collect(),
            ..Default::default()
        }
    }

    /// A frame named `name` of rows of cells, each its name and its
    /// instances.
    fn cells_frame(name: &str, rows: &[(&str, &[&str])]) -> message::DeclaredFrame {
        let row = |(row, names): &(&str, &[&str])| {
            row_message(&Native::Instances(Instances {
                left: names.iter().map(|n| n.to_string()).collect(),
                right: None,
                name: Value::from(*row),
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: None,
            }))
        };
        message::DeclaredFrame {
            name: name.to_string(),
            rows: rows.iter().map(row).collect(),
            ..Default::default()
        }
    }

    /// Twice the middle across of the contact `name` of `placed`'s rows.
    fn twice_middle(placed: &message::Placed, name: &str) -> i64 {
        let rows = placed.rows.as_option().expect("rows");
        let contact = (rows.rows.iter())
            .flat_map(|r| &r.contacts)
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no contact {name}"));
        let rect = (contact.shape.as_option())
            .and_then(|s| s.rect.as_option())
            .expect("its rect");
        rect.x0 + rect.x1
    }

    #[test]
    fn a_line_up_comes_back_from_its_message_and_reaches_one_frame_s_placement_or_frames() {
        let pins = |row: &str, half: Half| Pins {
            row: row.to_string(),
            half,
            net: "mid".to_string(),
            filter: None,
        };
        for (a, b, source) in [
            (Half::Whole, Half::Left, Some("cells.stk:9".to_string())),
            (Half::Right, Half::Whole, None),
        ] {
            let line_up = LineUp {
                a: pins("upper", a),
                b: pins("lower", b),
                source,
            };
            assert_eq!(line_up_of(&line_up_message(&line_up)), line_up);
        }
        // X1's output, mid, lines up X2's input: lined up in one frame, in
        // one frame of several, and refused across two.
        let lined = [LineUp {
            a: pins("upper", Half::Whole),
            b: pins("lower", Half::Whole),
            source: Some("cells.stk:9".to_string()),
        }];
        let stages: &[(&str, &[&str])] = &[("upper", &["X1"]), ("lower", &["X2"])];
        for frames in [
            vec![cells_frame("", stages)],
            vec![
                cells_frame("stages", stages),
                cells_frame("beside", &[("other", &["X3"])]),
            ],
        ] {
            let what = format!("{} frames", frames.len());
            let unlined = place(&lined_request(frames.clone(), &[]));
            let found = place(&lined_request(frames, &lined));
            let Some(message::place_result::Result::Placed(unlined)) = unlined.result else {
                panic!("{what}: placed: {unlined:?}");
            };
            let Some(message::place_result::Result::Placed(placed)) = found.result else {
                panic!("{what}: lined up: {found:?}");
            };
            assert_ne!(
                twice_middle(&unlined, "lower.X2.a"),
                twice_middle(&unlined, "upper.X1.y"),
                "{what}"
            );
            assert_eq!(
                twice_middle(&placed, "lower.X2.a"),
                twice_middle(&placed, "upper.X1.y"),
                "{what}"
            );
        }
        let found = place(&lined_request(
            vec![
                cells_frame("left", &[("upper", &["X1"])]),
                cells_frame("right", &[("lower", &["X2"])]),
            ],
            &lined,
        ));
        let Some(message::place_result::Result::Problems(problems)) = found.result else {
            panic!("a line-up across frames is refused: {found:?}");
        };
        let words = problems.failure.as_option().map(|f| f.words.as_str());
        assert!(
            words.is_some_and(|w| w.starts_with(
                "cells.stk:9: line_up(contact_set(upper, net(\"mid\")), contact_set(lower, net(\"mid\"))): \
                 it lines up row 'upper' of frame 'left' with row 'lower' of frame 'right'"
            )),
            "{words:?}"
        );
    }
}

mod subcells {
    //! A row of cells that places a subcell of the layout's stick diagram
    //! (stick_format.md, "Subcells"): placed, mirrored, turned half and
    //! turned a quarter, as its cell, transparent, of the layout's nets and
    //! with the blocks that it places at their own paths; on its axis where
    //! its part has one and it isn't turned a quarter; refused where it
    //! draws a pair and turns a quarter, or its names would mean two things;
    //! and placed again at a widened gap.

    use super::*;
    use crate::fixtures::{cell_modules, libraries, subcell_chain, subcell_core, tech};
    use crate::instances::{self, Drawn};
    use part_rust_proto::ledare::stick::Part;

    /// A subcell of the request: its part, named `name`, owning `devices`
    /// and `instances`, `ports` crossing its cut, with an axis where
    /// `axis`, and the cells that its drawing drew.
    fn subcell(
        name: &str,
        devices: &[&str],
        instances: &[&str],
        ports: &[&str],
        axis: bool,
        cells: Library,
    ) -> message::Subcell {
        let strings = |items: &[&str]| items.iter().map(|i| i.to_string()).collect();
        message::Subcell {
            part: MessageField::some(Part {
                name: name.to_string(),
                devices: strings(devices),
                instances: strings(instances),
                ports: strings(ports),
                axis,
                left_to_right_devices: if axis { strings(devices) } else { Vec::new() },
                ..Default::default()
            }),
            cells: MessageField::some(cells),
            ..Default::default()
        }
    }

    /// testdata/subcell_chain.txtpb's subcell of top, `chain`, which owns
    /// X1 and X2, so that mid is inside its cut, on `pdk`.
    fn chain(pdk: &str) -> message::Subcell {
        subcell(
            "chain",
            &[],
            &["X1", "X2"],
            &["in", "out", "vdd", "vss"],
            false,
            subcell_chain(pdk),
        )
    }

    /// testdata/subcell_core.txtpb's subcell of latch, `core`, which owns
    /// its pair, M1 and M2, with an axis where `axis`, on `pdk`.
    fn core(pdk: &str, axis: bool) -> message::Subcell {
        subcell(
            "core",
            &["M1", "M2"],
            &[],
            &["inn", "inp", "vss"],
            axis,
            subcell_core(pdk),
        )
    }

    /// A row of cells of `names`, mirrored and turned as given.
    fn cells_row(names: &[&str], mirrored: &[&str], turned: &[(&str, i64)]) -> Instances {
        let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        Instances {
            left: strings(names),
            right: None,
            name: Value::from("cells"),
            mirrored: strings(mirrored),
            turned: turned.iter().map(|(n, d)| (n.to_string(), *d)).collect(),
            source: Some("cut.stk:3".into()),
        }
    }

    /// `row` placed on `pdk`, of testdata/cells_circuit.txtpb's `module`,
    /// among the subcells `given`, as the request's (`subcells_of`), or the
    /// RowsError's words.
    fn among(
        pdk: &str,
        module: &str,
        given: &[message::Subcell],
        row: &Instances,
    ) -> Result<Drawn, String> {
        let mut modules = cell_modules();
        let circuit = modules[module].clone();
        let mut instances: BTreeMap<String, Instance> = match &circuit.body {
            Some(module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.clone(), i.clone()))
                .collect(),
            _ => BTreeMap::new(),
        };
        let mut cells = libraries(pdk);
        let subcells = subcells_of(given, &circuit, &mut instances, &mut cells, &mut modules)?;
        let children = Children {
            instances: &instances,
            cells: &cells,
            differing: &BTreeSet::new(),
            modules: &modules,
            subcells: &subcells,
            child_interfaces: None,
        };
        instances::drawn(&tech(pdk), LeastRows::default(), &children, row).map_err(|e| match e {
            Error::Rows(words) => words,
            other => format!("{other:?}"),
        })
    }

    #[test]
    fn a_subcell_stands_as_its_cell_on_the_layouts_own_nets() {
        // sky130A: chain alone in its row, as its cell: its m4 of mid,
        // inside its cut, on the layout's mid, not chain/mid; the blocks
        // that it places at their own paths, X1/n and X2/n, as were the
        // layout to place X1 and X2 itself; its pins on in, out, vdd and
        // vss, which cross its cut; and, of no axis, centred by its box.
        let found = among(
            "sky130A",
            "top",
            &[chain("sky130A")],
            &cells_row(&["chain"], &[], &[]),
        )
        .expect("placed");
        let [placed] = found.cells.as_slice() else {
            panic!("one cell: {:?}", found.cells.len());
        };
        assert_eq!(
            (placed.instance.as_str(), placed.cell.as_str()),
            ("chain", "top/chain")
        );
        let nets: BTreeSet<&str> = placed.shapes.iter().map(|s| s.net.as_str()).collect();
        for net in ["mid", "X1/n", "X2/n", "in", "out", "vdd", "vss"] {
            assert!(nets.contains(net), "{net}: {nets:?}");
        }
        assert!(!nets.iter().any(|n| n.starts_with("chain/")), "{nets:?}");
        let pins: BTreeSet<&str> = placed.pins.iter().map(|p| p.shape.net.as_str()).collect();
        assert_eq!(pins, BTreeSet::from(["in", "out", "vdd", "vss"]));
        assert!(!found.axis);
        assert_eq!(placed.bbox.x0, -placed.bbox.x1, "{:?}", placed.bbox);
    }

    #[test]
    fn a_subcell_that_places_a_subcell_stands_as_its_cell_whose_blocks_keep_their_paths() {
        // `outer`, a subcell that places `chain`, as its own drawing
        // flattened it (ledare/layout/subcells.py): its cell holds chain's
        // shapes and the blocks that chain places, X1 and X2, which its part
        // owns through chain. Its row places it as one cell, transparent at
        // both levels: mid, inside both cuts, on the layout's own mid, X1's
        // and X2's private nets at their own paths, as were the layout to
        // place them itself, nothing of outer's or chain's, and its pins on
        // the nets that cross its cut.
        let pdk = "sky130A";
        let mut cells = subcell_chain(pdk);
        cells.top = "top/outer".to_string();
        for cell in &mut cells.cells {
            if cell.name == "top/chain" {
                cell.name = "top/outer".to_string();
            }
        }
        let mut outer = subcell(
            "outer",
            &[],
            &["X1", "X2"],
            &["in", "out", "vdd", "vss"],
            false,
            cells,
        );
        if let Some(part) = outer.part.as_option_mut() {
            part.subcells = vec!["chain".to_string()];
        }
        let found = among(pdk, "top", &[outer], &cells_row(&["outer"], &[], &[])).expect("placed");
        let [placed] = found.cells.as_slice() else {
            panic!("one cell: {:?}", found.cells.len());
        };
        assert_eq!(
            (placed.instance.as_str(), placed.cell.as_str()),
            ("outer", "top/outer")
        );
        let nets: BTreeSet<&str> = placed.shapes.iter().map(|s| s.net.as_str()).collect();
        for net in ["mid", "X1/n", "X2/n", "in", "out", "vdd", "vss"] {
            assert!(nets.contains(net), "{net}: {nets:?}");
        }
        assert!(
            !nets
                .iter()
                .any(|n| n.starts_with("outer/") || n.starts_with("chain/")),
            "{nets:?}"
        );
        let pins: BTreeSet<&str> = placed.pins.iter().map(|p| p.shape.net.as_str()).collect();
        assert_eq!(pins, BTreeSet::from(["in", "out", "vdd", "vss"]));
    }

    #[test]
    fn a_placed_subcell_and_a_block_have_their_routing_metals_as_objects() {
        // chain, a subcell, and X4, a block's cell: each, placed, has its
        // shapes of a net on m1 to m5 and the cuts between them, as a parent
        // routes over a block on those and its fill gives way
        // (`instances::object_layers`), but not on li or mcon, each an
        // object of its own (`Placed::open`).
        let pdk = "sky130A";
        let routed = ["m1", "m2", "m3", "m4", "m5", "via1", "via2", "via3", "via4"];
        for (cells, names) in [(vec![chain(pdk)], ["chain"]), (Vec::new(), ["X4"])] {
            let found = among(pdk, "top", &cells, &cells_row(&names, &[], &[])).expect("placed");
            let placed = &found.cells[0];
            let objects: Vec<&devices::Shape> = placed.open.iter().map(|o| &o.shape).collect();
            let expected: Vec<&devices::Shape> = placed
                .shapes
                .iter()
                .filter(|s| routed.contains(&s.layer.as_str()) && !s.net.is_empty())
                .collect();
            assert!(!expected.is_empty(), "{names:?}");
            assert_eq!(objects, expected, "{names:?}");
        }
    }

    #[test]
    fn a_subcell_mirrored_or_turned_half_stands_as_its_image() {
        // chain mirrored left to right, a mirror about x and a half turn,
        // and turned 180, each its cell's image, of the same box, its in
        // pin then on its right; and turned a quarter, as a child block's
        // cell turns, its box's width its height upright, its pins turned
        // with it, and, of no axis, centred by its box.
        let pdk = "sky130A";
        let placed = |row: &Instances| among(pdk, "top", &[chain(pdk)], row);
        let upright = placed(&cells_row(&["chain"], &[], &[])).expect("placed");
        let width = |d: &Drawn| d.cells[0].bbox.x1 - d.cells[0].bbox.x0;
        let pin = |d: &Drawn, net: &str| {
            d.cells[0]
                .pins
                .iter()
                .find(|p| p.shape.net == net)
                .map(|p| p.shape.rect)
                .expect("the pin")
        };
        for (row, rotation, mirror) in [
            (cells_row(&["chain"], &["chain"], &[]), 180, true),
            (cells_row(&["chain"], &[], &[("chain", 180)]), 180, false),
        ] {
            let found = placed(&row).expect("placed");
            let t = found.cells[0].transform;
            assert_eq!((t.rotation, t.mirror), (rotation, mirror), "{row:?}");
            assert_eq!(width(&found), width(&upright));
            assert!(pin(&found, "in").x0 > pin(&found, "out").x0, "{row:?}");
        }
        assert!(pin(&upright, "in").x0 < pin(&upright, "out").x0);
        let height = |d: &Drawn| d.cells[0].bbox.y1 - d.cells[0].bbox.y0;
        for turn in [90, 270] {
            let found = placed(&cells_row(&["chain"], &[], &[("chain", turn)])).expect("placed");
            let t = found.cells[0].transform;
            assert_eq!((i64::from(t.rotation), t.mirror), (turn, false));
            assert_eq!(width(&found), height(&upright), "{turn}");
            assert_eq!(height(&found), width(&upright), "{turn}");
            assert!(!found.axis);
            let bbox = found.cells[0].bbox;
            assert!((bbox.x0 + bbox.x1).abs() <= 10, "{bbox:?}");
            for net in ["in", "out"] {
                let (a, b) = (pin(&upright, net), pin(&found, net));
                assert_eq!(
                    (b.x1 - b.x0, b.y1 - b.y0),
                    (a.y1 - a.y0, a.x1 - a.x0),
                    "{net} turned {turn}"
                );
            }
        }
    }

    #[test]
    fn a_subcell_with_an_axis_stands_on_it() {
        // core, its box from -1500 to 2000: with its part's axis, its x = 0
        // stands on the row's, which has an axis then, and so turned 180;
        // without, it is centred by its box, 250 nm left.
        let pdk = "sky130A";
        let row = cells_row(&["core"], &[], &[]);
        let paired = among(pdk, "latch", &[core(pdk, true)], &row).expect("placed");
        assert!(paired.axis);
        assert_eq!(paired.cells[0].transform.x, 0);
        let turned = among(
            pdk,
            "latch",
            &[core(pdk, true)],
            &cells_row(&["core"], &[], &[("core", 180)]),
        )
        .expect("placed");
        assert!(turned.axis);
        assert_eq!(turned.cells[0].transform.x, 0);
        let lone = among(pdk, "latch", &[core(pdk, false)], &row).expect("placed");
        assert!(!lone.axis);
        assert_eq!(lone.cells[0].transform.x, -250);
    }

    #[test]
    fn a_subcell_that_owns_a_pair_through_its_callee_stands_on_its_axis_or_is_refused() {
        // `outer`, whose cell is core's as its own drawing flattened it, its
        // box from -1500 to 2000, and whose part owns latch's pair, M1 and
        // M2, through `core`, with the axis that it composes of core's:
        // upright, mirrored or turned 180, its x = 0 stands on the row's,
        // not its box's middle, 250 nm away; turned a quarter, it is
        // refused by the pair's reason, as its part owns the pair.
        let pdk = "sky130A";
        let mut cells = subcell_core(pdk);
        let top = cells.top.clone();
        cells.top = "latch/outer".to_string();
        for cell in &mut cells.cells {
            if cell.name == top {
                cell.name = "latch/outer".to_string();
            }
        }
        let mut outer = subcell(
            "outer",
            &["M1", "M2"],
            &[],
            &["inn", "inp", "vss"],
            true,
            cells,
        );
        if let Some(part) = outer.part.as_option_mut() {
            part.subcells = vec!["core".to_string()];
        }
        let given = std::slice::from_ref(&outer);
        for (mirrored, turned, rotation, mirror) in [
            (&[][..], &[][..], 0, false),
            (&["outer"][..], &[][..], 180, true),
            (&[][..], &[("outer", 180)][..], 180, false),
        ] {
            let found = among(
                pdk,
                "latch",
                given,
                &cells_row(&["outer"], mirrored, turned),
            )
            .expect("placed");
            assert!(found.axis);
            let t = found.cells[0].transform;
            assert_eq!((t.x, t.rotation, t.mirror), (0, rotation, mirror));
        }
        // Mirrored and turned 180 at once: on its axis too, oriented as
        // core itself stands so.
        let found = among(
            pdk,
            "latch",
            given,
            &cells_row(&["outer"], &["outer"], &[("outer", 180)]),
        )
        .expect("placed");
        assert!(found.axis);
        let direct = among(
            pdk,
            "latch",
            &[core(pdk, true)],
            &cells_row(&["core"], &["core"], &[("core", 180)]),
        )
        .expect("placed");
        let (t, d) = (found.cells[0].transform, direct.cells[0].transform);
        assert_eq!((t.x, t.rotation, t.mirror), (0, d.rotation, d.mirror));
        assert_eq!(d.x, 0);
        for turn in [90, 270] {
            let words = among(
                pdk,
                "latch",
                given,
                &cells_row(&["outer"], &[], &[("outer", turn)]),
            )
            .expect_err("a quarter turn of a subcell that owns a pair is refused");
            assert!(
                words.ends_with(&format!(
                    "the subcell outer is turned {turn}, {}",
                    instances::PAIRED_TURN
                )),
                "{words}"
            );
        }
    }

    #[test]
    fn a_subcell_that_draws_a_pair_turned_a_quarter_is_refused_by_its_pair() {
        // core, which owns latch's pair, M1 and M2, with its part's axis,
        // turned 90 or 270, mirrored or not: refused for the pair that it
        // mirrors about its axis, which the turn would lay across the
        // row's (proposals/done/stick_hierarchy.md, "Symmetry across a cut").
        // chain, with an axis too but no pair of top's, isn't refused: it
        // stands turned, as a child block's cell does.
        let pdk = "sky130A";
        let unpaired = subcell(
            "chain",
            &[],
            &["X1", "X2"],
            &["in", "out", "vdd", "vss"],
            true,
            subcell_chain(pdk),
        );
        for turn in [90, 270] {
            for mirrored in [&[][..], &["core"][..]] {
                let row = cells_row(&["core"], mirrored, &[("core", turn)]);
                let words = among(pdk, "latch", &[core(pdk, true)], &row)
                    .expect_err("a quarter turn of a subcell that draws a pair is refused");
                assert!(
                    words.ends_with(&format!(
                        "the subcell core is turned {turn}, {}",
                        instances::PAIRED_TURN
                    )),
                    "{words}"
                );
            }
            // Its axis lies across, so it stands by its box's middle, and
            // its row has none.
            let row = cells_row(&["chain"], &[], &[("chain", turn)]);
            let found = among(pdk, "top", std::slice::from_ref(&unpaired), &row)
                .expect("an unpaired subcell turned a quarter is placed");
            assert!(!found.axis);
            let bbox = found.cells[0].bbox;
            assert!((bbox.x0 + bbox.x1).abs() <= 10, "{bbox:?}");
        }
    }

    #[test]
    fn a_subcell_with_an_axis_or_a_pairs_member_stands_alone_in_its_row() {
        let pdk = "sky130A";
        let beside = cells_row(&["chain", "X4"], &[], &[]);
        let halves = Instances {
            right: Some(vec!["X4".to_string()]),
            ..cells_row(&["chain"], &[], &[])
        };
        // chain, without an axis, and drawing no member of a pair, stands
        // beside X4, as a placed block does.
        let drawn = among(pdk, "top", &[chain(pdk)], &beside).expect("placed");
        let placed: Vec<&str> = drawn.cells.iter().map(|c| c.instance.as_str()).collect();
        assert_eq!(placed, ["chain", "X4"]);
        // With an axis of its own: refused before either is placed, as the
        // row's centring would move it off the row's.
        let mut axis = chain(pdk);
        axis.part.as_option_mut().expect("its part").axis = true;
        for (row, code) in [
            (&beside, "instances('chain X4', name='cells')"),
            (&halves, "instances('chain | X4', name='cells')"),
        ] {
            assert_eq!(
                among(pdk, "top", std::slice::from_ref(&axis), row).unwrap_err(),
                format!("cut.stk:3: {code}: the subcell chain {}", instances::ALONE)
            );
        }
        // Drawing XP, a member of dac's pair XP and XN, whose other member
        // another cut draws, without an axis: refused too, as its row keeps
        // its place against the block's axis.
        let member = subcell(
            "half",
            &[],
            &["XP"],
            &["topp", "vss"],
            false,
            subcell_chain(pdk),
        );
        let row = cells_row(&["half", "XC"], &[], &[]);
        assert_eq!(
            among(pdk, "dac", &[member], &row).unwrap_err(),
            format!(
                "cut.stk:3: instances('half XC', name='cells'): the subcell half {}",
                instances::ALONE
            )
        );
    }

    #[test]
    fn a_subcells_names_each_mean_one_thing() {
        let pdk = "sky130A";
        let row = cells_row(&["chain"], &[], &[]);
        let refused = |given: &[message::Subcell]| among(pdk, "top", given, &row).unwrap_err();
        let mut named = chain(pdk);
        named.part.as_option_mut().expect("its part").name = "X1".to_string();
        assert_eq!(
            refused(&[named]),
            "the subcell X1 is named as an instance of the schematic is: a row of cells names \
             each by its name, which can mean one of them alone"
        );
        assert_eq!(
            refused(&[chain(pdk), chain(pdk)]),
            "the subcell chain is named as another subcell is: a row of cells names each by \
             its name, which can mean one of them alone"
        );
        let mut celled = chain(pdk);
        celled.cells.as_option_mut().expect("its cells").top = "unit".to_string();
        assert_eq!(
            refused(&[celled]),
            "the cell of the subcell chain is named 'unit', as a module or a block's cells \
             are: a subcell's cell is named as no module is"
        );
        let mut owning = chain(pdk);
        owning
            .part
            .as_option_mut()
            .expect("its part")
            .instances
            .push("X9".to_string());
        assert_eq!(
            refused(&[owning]),
            "the subcell chain owns 'X9', which is no instance of the schematic"
        );
        // A pin of a net that doesn't cross its cut, as out would be were
        // X2 not its.
        let mut short = chain(pdk);
        short
            .part
            .as_option_mut()
            .expect("its part")
            .ports
            .retain(|p| p != "out");
        assert_eq!(
            refused(&[short]),
            "cut.stk:3: instances('chain', name='cells'): its cell has a pin of 'out', which \
             doesn't cross its cut: a subcell's pins are of the nets that cross it, its part's \
             ports"
        );
    }

    /// The request that places chain over X4 on sky130A, of top, placed
    /// again at a gap of `again` nm between them where given.
    fn request(again: Option<i64>) -> message::PlaceRequest {
        let pdk = "sky130A";
        let modules = cell_modules();
        let rows = [
            cells_row(&["chain"], &[], &[]),
            cells_row(&["X4"], &[], &[]),
        ]
        .map(|mut r| {
            r.name = Value::from(r.left[0].as_str());
            row_message(&Native::Instances(r))
        });
        message::PlaceRequest {
            rules: MessageField::some(crate::fixtures::descriptor(pdk)),
            declarations: MessageField::some(message::Declarations {
                frames: vec![message::DeclaredFrame {
                    rows: rows.to_vec(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            circuit: MessageField::some(modules["top"].clone()),
            cells: libraries(pdk).into_values().collect(),
            modules: modules.into_values().filter(|m| m.name != "top").collect(),
            subcells: vec![chain(pdk)],
            again: match again {
                Some(nm) => MessageField::some(message::Again {
                    at: MessageField::some(message::At {
                        frames: vec![message::Gaps {
                            nm: vec![nm],
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                None => MessageField::default(),
            },
            ..Default::default()
        }
    }

    /// Each placement of `request`'s rows, by name: its cell, x and y.
    fn placements(request: &message::PlaceRequest) -> BTreeMap<String, (String, i64, i64)> {
        let found = place(request);
        let Some(message::place_result::Result::Placed(placed)) = found.result else {
            panic!("the rows are placed: {found:?}");
        };
        placed
            .placed_rows
            .iter()
            .flat_map(|r| r.placements.iter())
            .map(|p| (p.name.clone(), (p.cell.clone(), p.x, p.y)))
            .collect()
    }

    #[test]
    fn a_subcell_is_placed_again_at_a_widened_gap() {
        // chain over X4 through the request, the subcell as its cell, and
        // placed again at gaps 10 and then 11 um: X4, the bottom row,
        // stands where it stood, and chain 1 um higher, its x kept.
        let first = placements(&request(None));
        assert_eq!(first["chain"].0, "top/chain");
        let near = placements(&request(Some(10_000)));
        let far = placements(&request(Some(11_000)));
        assert_eq!(far["X4"], near["X4"]);
        let (cell, x, y) = &near["chain"];
        assert_eq!(far["chain"], (cell.clone(), *x, *y + 1000));
        assert_eq!(near["chain"].1, first["chain"].1);
    }

    #[test]
    fn pin_set_filters_round_trip_and_contacts_carry_device_and_terminal() {
        let pin = |device: &str, terminal: &str| PinRef {
            device: device.to_string(),
            terminal: terminal.to_string(),
            site: None,
        };
        let meet = Meet {
            a: Pins {
                row: "upper".to_string(),
                half: Half::Whole,
                net: "vss".to_string(),
                filter: Some(PinFilter::Only(vec![pin("X1", "vss")])),
            },
            b: Pins {
                row: "lower".to_string(),
                half: Half::Left,
                net: "vss".to_string(),
                filter: Some(PinFilter::Without(vec![pin("X2", "vss"), pin("X3", "vss")])),
            },
            source: Some("cells.stk:12".to_string()),
        };
        assert_eq!(meet_of(&meet_message(&meet)), meet);
        let line_up = LineUp {
            a: meet.a.clone(),
            b: meet.b.clone(),
            source: Some("cells.stk:13".to_string()),
        };
        assert_eq!(line_up_of(&line_up_message(&line_up)), line_up);

        // Placed cell contacts carry structured `device` and `terminal` fields
        // in the placed proto, even when a port has multiple pin shapes.
        let found = place(&request(None));
        let Some(message::place_result::Result::Placed(placed)) = found.result else {
            panic!("placed: {found:?}");
        };
        let rows = placed.rows.as_option().expect("rows");
        let x4_row = rows.rows.iter().find(|r| r.name == "X4").expect("row X4");
        let fields: Vec<(&str, &str, &str)> = x4_row
            .contacts
            .iter()
            .map(|c| (c.name.as_str(), c.device.as_str(), c.terminal.as_str()))
            .collect();
        assert_eq!(
            fields,
            [
                ("X4.X4.a.0", "X4", "a"),
                ("X4.X4.a.1", "X4", "a"),
                ("X4.X4.y", "X4", "y"),
            ]
        );
    }
}
