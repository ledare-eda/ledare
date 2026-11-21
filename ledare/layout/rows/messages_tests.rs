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
        flipped: Value::Str("R1".into()),
        flipped_names: Vec::new(),
        turned: Vec::new(),
        source: Some("layout.py:7".into()),
    }));
    let (kind, words) = refused(&inverter(rows, Vec::new()));
    assert_eq!(kind, Kind::ROWS);
    // After the row's source, as a row of transistors' refusal.
    assert!(
        words.starts_with("layout.py:7: resistors('R1', name='loads', flipped='R1'): "),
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
            "    resistors('R1 R2', name='loads'),  # rows[2]",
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
        // Its cells' shapes on m3 are metal objects of their layer.
        let rows = placed.rows.as_option().expect("rows");
        let metal = rows
            .objects
            .iter()
            .find(|o| o.name == "metal.stages.X1.1")
            .expect("X1's y column");
        assert_eq!(
            (metal.layers.as_slice(), metal.net.as_str()),
            (&["m3".to_string()][..], "mid")
        );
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
                "dac.stk:9: meet(contact_set(above, \"mid\"), contact_set(stages, \"mid\")): \
                 'above' is no row of cells of the frame: a meet joins cells' pins"
            )
        );
    }
}

#[test]
fn a_bound_of_no_layer_says_so_in_its_message() {
    // unit's cells leave every layer open: the row's bound stands for none,
    // its layers empty and `no_layers` set; every other object's unset.
    let pdk = crate::fixtures::descriptor("sky130A");
    let tech = Tech::new(pdk.clone()).expect("the rules");
    let mut unit = crate::fixtures::unit("sky130A");
    let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) = unit.cells[0].body.as_mut()
    else {
        panic!("unit's geometry");
    };
    geometry.open_layers[0].layers = tech.conducting().map(str::to_string).collect();
    let modules = crate::fixtures::cell_modules();
    let row = Native::Instances(Instances {
        left: vec!["X1".into()],
        right: None,
        name: Value::from("stages"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: None,
    });
    let request = message::PlaceRequest {
        rules: MessageField::some(pdk),
        declarations: MessageField::some(message::Declarations {
            frames: vec![message::DeclaredFrame {
                rows: vec![row_message(&row)],
                ..Default::default()
            }],
            ..Default::default()
        }),
        circuit: MessageField::some(modules["top"].clone()),
        cells: vec![unit],
        modules: modules.into_values().filter(|m| m.name != "top").collect(),
        ..Default::default()
    };
    let Some(message::place_result::Result::Placed(placed)) = place(&request).result else {
        panic!("the row of cells is placed");
    };
    let rows = placed.rows.as_option().expect("rows");
    for o in &rows.objects {
        assert_eq!(o.no_layers, o.name == "row.stages", "{}", o.name);
        if o.no_layers {
            assert!(o.layers.is_empty() && o.spaces.is_empty());
            assert_eq!(o.role, EnumValue::from(view::object::Role::BOUND));
        }
    }
}
