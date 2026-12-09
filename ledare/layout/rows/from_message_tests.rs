// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of rows/from_message.rs: each value that from_message.py refused,
// in its words and its order, and the declarations given back as Python's
// held them. rows/place_rows_python_test.py holds the rows step to
// `Layout.place_declarations` on the same messages.

use super::*;
use buffa::Message;
use message::declared_row::Row as R;
use message::stated_gap::Gap as G;

/// A value's message.
fn v(value: Value) -> buffa::MessageField<message::Value, buffa::Inline<message::Value>> {
    buffa::MessageField::some(value_message(&value))
}

fn s(text: &str) -> Value {
    Value::Str(text.to_string())
}

fn row(row: R) -> message::DeclaredRow {
    message::DeclaredRow {
        row: Some(row),
        ..Default::default()
    }
}

fn taps(net: &str, line: u32) -> message::DeclaredRow {
    row(R::Taps(Box::new(message::Taps {
        name: format!("line{line}"),
        net: net.to_string(),
        contact_rows: v(Value::Int(1)),
        source: Some(format!("line {line}")),
        ..Default::default()
    })))
}

fn transistors(device: &str, line: u32) -> message::DeclaredRow {
    row(R::Transistors(Box::new(message::Transistors {
        name: format!("line{line}"),
        left: vec![device.to_string()],
        sd: v(s("up")),
        dummies: v(Value::Int(0)),
        butted: v(Value::Bool(false)),
        source: Some(format!("line {line}")),
        ..Default::default()
    })))
}

/// An inverter's rows, as Stick's front end writes them: a tap of vdd, MP,
/// MN and a tap of vss, in one frame of no name.
fn inverter() -> message::Declarations {
    message::Declarations {
        frames: vec![message::DeclaredFrame {
            rows: vec![
                taps("vdd", 2),
                transistors("MP", 3),
                transistors("MN", 4),
                taps("vss", 5),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The inverter's MP row, to change.
fn mp(declarations: &mut message::Declarations) -> &mut message::Transistors {
    match &mut declarations.frames[0].rows[1].row {
        Some(R::Transistors(t)) => t,
        _ => panic!("MP's row is of transistors"),
    }
}

/// The inverter's tap of vdd, to change.
fn vdd(declarations: &mut message::Declarations) -> &mut message::Taps {
    match &mut declarations.frames[0].rows[0].row {
        Some(R::Taps(t)) => t,
        _ => panic!("vdd's row is of taps"),
    }
}

/// The words that Python refused `declarations` in.
fn words(declarations: &message::Declarations) -> String {
    match declared(declarations) {
        Err(Failure::Error(Error::Rows(words)) | Failure::Declaration(words)) => words,
        found => panic!("refused, not {found:?}"),
    }
}

/// `declarations` in two frames side by side, f and g, its rows the
/// first's and a tap of vss the second's.
fn framed(mut declarations: message::Declarations) -> message::Declarations {
    declarations.frames[0].name = "f".to_string();
    declarations.frames.push(message::DeclaredFrame {
        name: "g".to_string(),
        rows: vec![taps("vss", 9)],
        ..Default::default()
    });
    declarations
}

fn gap(gap: G, source: &str) -> message::StatedGap {
    message::StatedGap {
        gap: Some(gap),
        source: source.to_string(),
        ..Default::default()
    }
}

/// A change of a message.
type Change = Box<dyn Fn(&mut message::Declarations)>;

#[test]
fn each_value_of_another_type_is_refused_in_from_messages_words() {
    let other = || Value::Other {
        repr: "X".to_string(),
        truthy: true,
        zero: false,
        one: false,
        int: None,
    };
    let cases: Vec<(&str, Change, &str)> = vec![
        (
            "an sd of none",
            Box::new(|d| mp(d).sd = buffa::MessageField::default()),
            "rows[1]'s sd is None, not 'up' or 'down'",
        ),
        (
            "an sd of another word",
            Box::new(|d| mp(d).sd = v(s("sideways"))),
            "rows[1]'s sd is 'sideways', not 'up' or 'down'",
        ),
        (
            "an sd of an int",
            Box::new(|d| mp(d).sd = v(Value::Int(3))),
            "rows[1]'s sd is 3, not 'up' or 'down'",
        ),
        (
            "an sd of no type that a row takes",
            Box::new(move |d| mp(d).sd = v(other())),
            "X: a value of no type that a row takes",
        ),
        (
            "a rail's width of a str",
            Box::new(|d| vdd(d).rail_width = v(s("x"))),
            "rows[0]'s rail_width is 'x', not an int",
        ),
        (
            "a rail's width and contact rows of strs, the width read first",
            Box::new(|d| {
                vdd(d).rail_width = v(s("x"));
                vdd(d).contact_rows = v(s("y"));
            }),
            "rows[0]'s rail_width is 'x', not an int",
        ),
        (
            "contact rows of a bool",
            Box::new(|d| vdd(d).contact_rows = v(Value::Bool(true))),
            "rows[0]'s contact_rows is True, not an int",
        ),
        (
            "dummies of a str",
            Box::new(|d| mp(d).dummies = v(s("x"))),
            "rows[1]'s dummies is 'x', not an int",
        ),
        (
            "butted of an int",
            Box::new(|d| mp(d).butted = v(Value::Int(2))),
            "rows[1]'s butted is 2, not a bool",
        ),
        (
            "a gap of no gap",
            Box::new(|d| {
                d.frames[0].gaps = vec![gap(G::Other(Box::new(value_message(&s("x")))), "")];
            }),
            "the rows' gaps: 'x' is no gap",
        ),
        (
            "a gap of nothing",
            Box::new(|d| d.frames[0].gaps = vec![message::StatedGap::default()]),
            "the rows' gaps: None is no gap",
        ),
        (
            "a gap between frames of one frame",
            Box::new(|d| d.gaps = vec![gap(G::Nm(3), "")]),
            "the rows of one frame of no name, place_rows's, have no gaps between frames and \
             no alignment",
        ),
        (
            "an alignment of one frame",
            Box::new(|d| d.align = v(s("top"))),
            "the rows of one frame of no name, place_rows's, have no gaps between frames and \
             no alignment",
        ),
        (
            "a row of no declaration",
            Box::new(|d| {
                d.frames[0]
                    .rows
                    .push(row(R::Other(Box::new(value_message(&Value::Int(1))))))
            }),
            "rows[4] is no row's declaration",
        ),
        (
            "a row of nothing",
            Box::new(|d| d.frames[0].rows.push(message::DeclaredRow::default())),
            "rows[4] is no row's declaration",
        ),
        (
            "no frames",
            Box::new(|d| d.frames.clear()),
            "the frames' align is None: 'top', 'bottom' or rows' names",
        ),
        (
            "a frame that is no frame",
            Box::new(|d| {
                d.frames[0].name = "f".to_string();
                d.frames.push(message::DeclaredFrame {
                    other: true,
                    ..Default::default()
                });
            }),
            "frames[1] is no frame",
        ),
        (
            "frames of no alignment",
            Box::new(|d| *d = framed(d.clone())),
            "the frames' align is None: 'top', 'bottom' or rows' names",
        ),
        (
            "frames of an alignment of an int",
            Box::new(|d| {
                *d = framed(d.clone());
                d.align = v(Value::Int(5));
            }),
            "the frames' align is 5: 'top', 'bottom' or rows' names",
        ),
        (
            "a frame's gap of nothing",
            Box::new(|d| {
                *d = framed(d.clone());
                d.frames[0].gaps = vec![message::StatedGap::default()];
            }),
            "frame 'f''s gaps: None is no gap",
        ),
        (
            "a frame's row of another type",
            Box::new(|d| {
                *d = framed(d.clone());
                mp(d).sd = v(Value::Bool(true));
            }),
            "frame 'f''s rows[1]'s sd is True, not 'up' or 'down'",
        ),
    ];
    for (name, change, expected) in cases {
        let mut declarations = inverter();
        change(&mut declarations);
        assert_eq!(words(&declarations), expected, "{name}");
    }
}

#[test]
fn a_gap_at_least_below_zero_is_refused_after_its_statement() {
    let below = Gap::at_least(-1).expect_err("a gap below 0 is refused");
    let mut declarations = inverter();
    declarations.frames[0].gaps = vec![gap(G::AtLeast(-1), "")];
    assert_eq!(words(&declarations), below);
    declarations.frames[0].gaps = vec![gap(G::AtLeast(-1), "b.stk:7")];
    assert_eq!(words(&declarations), format!("b.stk:7: {below}"));
}

#[test]
fn the_gaps_between_frames_are_read_first_and_each_row_before_the_next() {
    // A gap between frames of no gap, and a row of another type: the gap
    // is refused, as from_message.py reads the gaps between the frames
    // first.
    let mut declarations = framed(inverter());
    declarations.gaps = vec![message::StatedGap::default()];
    mp(&mut declarations).sd = v(Value::Int(3));
    assert_eq!(words(&declarations), "the frames' gaps: None is no gap");
    // A row read wrong after a row that its constructor refuses: the
    // constructor's refusal, as each row is made as it is read.
    let mut declarations = inverter();
    vdd(&mut declarations).contact_rows = v(Value::Int(0));
    mp(&mut declarations).sd = v(Value::Int(3));
    let refused = words(&declarations);
    assert!(refused.starts_with("line 2: tap(\"vdd\""), "{refused}");
    // Values within a tuple, the first of no type refused.
    let mut declarations = inverter();
    mp(&mut declarations).sd = v(Value::Tuple(vec![
        Value::Int(1),
        Value::List(vec![Value::Other {
            repr: "A".to_string(),
            truthy: true,
            zero: false,
            one: false,
            int: None,
        }]),
        Value::Other {
            repr: "B".to_string(),
            truthy: true,
            zero: false,
            one: false,
            int: None,
        },
    ]));
    assert_eq!(
        words(&declarations),
        "A: a value of no type that a row takes"
    );
}

#[test]
fn unset_values_are_given_their_defaults_as_python_held_them() {
    // A tap of no contact rows, which the rows' crate refuses as `None`,
    // and transistors of no dummies and no butting: Python gave them 1, 0
    // and False, and the request carried those.
    let mut declarations = inverter();
    vdd(&mut declarations).contact_rows = buffa::MessageField::default();
    mp(&mut declarations).dummies = buffa::MessageField::default();
    mp(&mut declarations).butted = buffa::MessageField::default();
    let found = declared(&declarations).expect("the defaults are given");
    assert_eq!(found, inverter());
    // A message as Python wrote it is given back as it is.
    assert_eq!(declared(&inverter()).expect("read"), inverter());
}

#[test]
fn names_and_alignments_are_given_as_python_held_them() {
    // A resistor flipped by one name, a str: a tuple of it, with its names.
    let resistors = |flipped: Value| {
        row(R::Resistors(Box::new(message::Resistors {
            left: vec!["R1".to_string(), "R2".to_string()],
            name: v(s("rz")),
            tap: v(s("down")),
            flipped: v(flipped),
            source: Some("line 1".to_string()),
            ..Default::default()
        })))
    };
    let mut declarations = inverter();
    declarations.frames[0].rows[0] = resistors(s("R1"));
    let found = declared(&declarations).expect("the row is read");
    let Some(R::Resistors(r)) = &found.frames[0].rows[0].row else {
        panic!("a row of resistors");
    };
    assert_eq!(r.flipped, v(Value::Tuple(vec![s("R1")])));
    assert_eq!(r.flipped_names, ["R1"]);
    declarations.frames[0].rows[0] = resistors(Value::Tuple(vec![s("R1"), Value::Int(3)]));
    assert_eq!(
        words(&declarations),
        "rows[0]'s flipped is ('R1', 3), not a collection of names"
    );
    declarations.frames[0].rows[0] = row(R::Resistors(Box::new(message::Resistors {
        left: vec!["R1".to_string()],
        ..Default::default()
    })));
    assert_eq!(words(&declarations), "rows[0]'s name is None, not a str");
    // Frames aligned at rows' names given as a list: a tuple of them.
    let mut declarations = framed(inverter());
    declarations.align = v(Value::List(vec![s("line2"), s("line9")]));
    let found = declared(&declarations).expect("the frames are read");
    assert_eq!(found.align, v(Value::Tuple(vec![s("line2"), s("line9")])));
}

#[test]
fn a_capacitors_contacts_and_units_legs_are_one_of_their_words() {
    let mut declarations = inverter();
    declarations.frames[0].rows[0] = row(R::Capacitors(Box::new(message::Capacitors {
        names: vec!["C1".to_string()],
        name: v(s("c")),
        contacts: v(s("up")),
        ..Default::default()
    })));
    assert_eq!(
        words(&declarations),
        "rows[0]'s contacts is 'up', not 'left' or 'right'"
    );
    declarations.frames[0].rows[0] = row(R::CapacitorUnits(Box::new(message::CapacitorUnits {
        places: vec!["C1".to_string()],
        name: v(s("u")),
        legs: v(s("left")),
        ..Default::default()
    })));
    assert_eq!(
        words(&declarations),
        "rows[0]'s legs is 'left', not 'down' or 'up'"
    );
    // A row of resistors' tap is required and must be "down" or "up".
    declarations.frames[0].rows[0] = row(R::Resistors(Box::new(message::Resistors {
        left: vec!["R1".to_string()],
        name: v(s("rz")),
        ..Default::default()
    })));
    assert_eq!(
        words(&declarations),
        "rows[0]'s tap is None, not 'down' or 'up'"
    );
    declarations.frames[0].rows[0] = row(R::Resistors(Box::new(message::Resistors {
        left: vec!["R1".to_string()],
        name: v(s("rz")),
        tap: v(s("left")),
        ..Default::default()
    })));
    assert_eq!(
        words(&declarations),
        "rows[0]'s tap is 'left', not 'down' or 'up'"
    );
    declarations.frames[0].rows[0] = row(R::Resistors(Box::new(message::Resistors {
        left: vec!["R1".to_string()],
        name: v(s("rz")),
        tap: v(s("up")),
        ..Default::default()
    })));
    let found = declared(&declarations).expect("tap='up' resistors read");
    let Some(R::Resistors(r)) = &found.frames[0].rows[0].row else {
        panic!("rows[0] is resistors");
    };
    assert_eq!(r.tap, v(s("up")));
    // Mirrored row of units round-trips with `right`, and refuses unequal halves.
    declarations.frames[0].rows[0] = row(R::CapacitorUnits(Box::new(message::CapacitorUnits {
        places: vec!["C1".to_string(), "-".to_string()],
        right: buffa::MessageField::some(message::Names {
            names: vec!["-".to_string(), "C2".to_string()],
            ..Default::default()
        }),
        name: v(s("u")),
        legs: v(s("up")),
        ..Default::default()
    })));
    let round = declared(&declarations).expect("mirrored capacitor units read");
    let Some(R::CapacitorUnits(units)) = &round.frames[0].rows[0].row else {
        panic!("rows[0] is capacitor units");
    };
    assert_eq!(units.places, vec!["C1", "-"]);
    assert_eq!(
        units.right.as_option().map(|r| r.names.as_slice()),
        Some(&["-".to_string(), "C2".to_string()][..])
    );
    declarations.frames[0].rows[0] = row(R::CapacitorUnits(Box::new(message::CapacitorUnits {
        places: vec!["C1".to_string(), "C1".to_string()],
        right: buffa::MessageField::some(message::Names {
            names: vec!["C2".to_string()],
            ..Default::default()
        }),
        name: v(s("u")),
        legs: v(s("up")),
        ..Default::default()
    })));
    assert!(
        words(&declarations).contains("it has 2 places left of the axis and 1 right of it"),
        "{}",
        words(&declarations)
    );
}

#[test]
fn a_source_given_as_empty_is_none() {
    // Placed: the declarations given back with no source, as Python's
    // request carried none.
    let mut declarations = inverter();
    mp(&mut declarations).source = Some(String::new());
    let found = declared(&declarations).expect("the rows are read");
    let Some(R::Transistors(t)) = &found.frames[0].rows[1].row else {
        panic!("MP's row is of transistors");
    };
    assert_eq!(t.source, None);
    // Refused by its constructor: at no place.
    vdd(&mut declarations).source = Some(String::new());
    vdd(&mut declarations).contact_rows = v(Value::Int(0));
    let refused = words(&declarations);
    assert!(refused.starts_with("tap(\"vdd\""), "{refused}");
}

/// `message` with a field that its schema doesn't know, number 127.
fn unknown<M: buffa::Message>(message: &M) -> M {
    let mut bytes = message.encode_to_vec();
    bytes.extend_from_slice(&[0xf8, 0x07, 0x01]);
    M::decode_from_slice(&bytes).expect("the message decodes")
}

#[test]
fn a_field_of_no_name_is_left_out_but_in_the_meets_line_ups_and_fill_groups() {
    // Two frames, aligned, a gap in each and between them, a meet, a
    // line-up and a fill group: a field that the schema doesn't know at
    // each level. The line-ups are copied whole, as the meets are, so that
    // the drawing program's reading keeps them.
    let mut clean = framed(inverter());
    clean.align = v(Value::Tuple(vec![s("line2"), s("line9")]));
    clean.frames[0].gaps = vec![gap(G::Nm(300), "b.stk:3")];
    clean.gaps = vec![gap(G::AtLeast(0), "b.stk:4")];
    clean.meets = vec![message::Meet::default()];
    clean.line_ups = vec![message::LineUp {
        source: Some("b.stk:5".to_string()),
        ..Default::default()
    }];
    clean.fill_groups = vec![message::FillGroup {
        instances: vec!["X1".to_string()],
        rows: vec!["upper".to_string()],
        ..Default::default()
    }];
    let mut marked = clean.clone();
    marked.frames[0].gaps[0] = unknown(&marked.frames[0].gaps[0]);
    marked.gaps[0] = unknown(&marked.gaps[0]);
    marked.frames[0].rows[1] = unknown(&marked.frames[0].rows[1]);
    let sd = unknown(mp(&mut marked).sd.as_option().expect("an sd"));
    mp(&mut marked).sd = buffa::MessageField::some(sd);
    *mp(&mut marked) = unknown(mp(&mut marked));
    *vdd(&mut marked) = unknown(vdd(&mut marked));
    marked.align = buffa::MessageField::some(unknown(marked.align.as_option().expect("an align")));
    marked.frames[1] = unknown(&marked.frames[1]);
    marked.meets[0] = unknown(&marked.meets[0]);
    marked.line_ups[0] = unknown(&marked.line_ups[0]);
    marked.fill_groups[0] = unknown(&marked.fill_groups[0]);
    let marked = unknown(&marked);
    assert_ne!(marked.encode_to_vec(), clean.encode_to_vec());
    let found = declared(&marked).expect("the frames are read");
    let mut expected = declared(&clean).expect("the frames are read");
    expected.meets = marked.meets.clone();
    expected.line_ups = marked.line_ups.clone();
    expected.fill_groups = marked.fill_groups.clone();
    assert_eq!(found.encode_to_vec(), expected.encode_to_vec());
    assert_ne!(found.meets, clean.meets);
    assert_ne!(found.line_ups, clean.line_ups);
    assert_eq!(found.line_ups, marked.line_ups);
}
