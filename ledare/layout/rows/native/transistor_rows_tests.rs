// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An untaken net's metal held to the whole row, and the fingers too narrow
//! for their contacts, all reported together.

use super::*;
use crate::checking::Devices;
use crate::declarations::{CellRow, Taps};
use crate::instances::Children;
use crate::native::fixtures::tech;
use crate::native::{Frame, FrameProblems, Native, place, place_frames};
use crate::text::Value;
use crate::uncontacted;

/// The assembled row's check of its untaken nets' metal: a pad of 0.43 by
/// 0.34 um of x that holds gf180mcuD's least area, alone, passes; another
/// net's metal across the axis 0.2 um from it, under m1's least space, or
/// 0.245 um, past the least but under the 0.255 um at which the rows draw
/// two nets' metal, is refused, in a diagram's words or a script's; its own
/// net's metal 0.2 um from it, under the space, is refused, and touching it
/// passes; and a pad under the least area is refused as its region's want
/// of room.
#[test]
fn an_untaken_nets_metal_is_held_to_the_whole_rows_space_and_area() {
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let pad = |net: &str, x0: i64| Shape::new("m1", Rect::new(x0, 760, x0 + 430, 1100), net);
    let row =
        |shapes: Vec<Shape>| crate::fixtures::row("nmos", Rect::new(-500, 750, 2000, 1110), shapes);
    let nets = vec!["x".to_string()];
    let room = |shapes: Vec<Shape>, script: bool| {
        untaken_room(&gf, least, &row(shapes), &nets, "nmos", script).unwrap()
    };
    assert_eq!(room(vec![pad("x", -215)], false), None);
    assert_eq!(
        room(vec![pad("x", -215), pad("y", 415)], false).expect("refused"),
        "its contact on x, which no wire, rail or strap takes, has m1 that stands 0.2 um \
         from y's, under the space at which the rows draw it, 0.255 um, where its pad grew \
         to m1's least area: give it room, with wider fingers or apart from that metal, or \
         take it by a wire of its own, `track(wire(net(\"x\"), contacts(nmos)))`"
    );
    let drawn = room(vec![pad("x", -215), pad("y", 460)], false).expect("refused");
    assert!(drawn.contains("stands 0.245 um from y's"), "{drawn}");
    assert_eq!(room(vec![pad("x", -215), pad("y", 470)], false), None);
    let scripted = room(vec![pad("x", -215), pad("y", 415)], true).expect("refused");
    assert!(
        scripted.ends_with(
            "or take it by routing of its own, a segment or an access from \
             `contacts(nmos, \"x\")`"
        ),
        "{scripted}"
    );
    let own = room(vec![pad("x", -215), pad("x", 415)], false).expect("refused");
    assert!(
        own.contains("stands 0.2 um from more of x's, under m1's space, 0.23 um"),
        "{own}"
    );
    assert_eq!(room(vec![pad("x", -215), pad("x", 215)], false), None);
    let small = room(
        vec![Shape::new("m1", Rect::new(-130, 760, 130, 1100), "x")],
        false,
    )
    .expect("refused");
    assert!(small.contains("has m1 of 0.0884 um^2 over it"), "{small}");
}

/// Narrow finger widths are checked up front across all rows of a single
/// frame and across all frames of a multi-frame layout, reporting every
/// offending device once per row as structured `Problem`s in deterministic
/// order (frame order, row order, left-to-right first-appearance order within
/// each row), with the finger width, the binding PDK minimum, and a hint to
/// widen the fingers.
#[test]
fn narrow_fingers_report_every_offending_device_across_rows_and_frames() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    let make =
        |polarity: Polarity, bulk: &str, d: &str, s: &str, width_nm: i64, fingers: i32| Mosfet {
            d: d.into(),
            g: "in".into(),
            s: s.into(),
            b: bulk.into(),
            cell: if polarity == Polarity::NMOS {
                "nfet_03v3".into()
            } else {
                "pfet_03v3".into()
            },
            device_class: "core".into(),
            polarity: polarity.into(),
            finger_width_nm: width_nm,
            length_nm: 280,
            fingers,
            multiplier: 1,
            ..Default::default()
        };
    let devices: Devices = [
        // Narrow flared widths (220..355 nm) place cleanly on gf180mcuD.
        (
            "MP_FLARE".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 300, 2),
        ),
        (
            "MN_FLARE".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 220, 2),
        ),
        // Widths below minimum diffusion width (220 nm on gf180mcuD) are
        // reported together across all rows and frames.
        (
            "MP1".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 215, 2),
        ),
        (
            "MP2".into(),
            make(Polarity::PMOS, "vdd", "out", "vdd", 360, 2),
        ),
        (
            "MN1".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 200, 2),
        ),
        (
            "MN2".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 180, 2),
        ),
        (
            "MN3".into(),
            make(Polarity::NMOS, "vss", "out", "vss", 210, 1),
        ),
        // For impossible ~ join with below-min-diff fingers: M_A has both ends
        // on a, M_B has ends on b and vss (no shared net).
        ("M_A".into(), make(Polarity::NMOS, "vss", "a", "a", 200, 1)),
        (
            "M_B".into(),
            make(Polarity::NMOS, "vss", "b", "vss", 200, 1),
        ),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };

    let tap = |name: &str, net: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ..Taps::on(net)
        }))
    };
    let mos =
        |name: &str, left: &[&str], right: Option<&[&str]>, sd: &str, source: Option<&str>| {
            Native::Cell(CellRow::Transistors(Transistors {
                name: name.into(),
                left: left.iter().map(|s| (*s).to_string()).collect(),
                right: right.map(|r| r.iter().map(|s| (*s).to_string()).collect()),
                marks: Vec::new(),
                sd: Value::from(sd),
                dummies: Value::Int(0),
                butted: Value::Bool(false),
                source: source.map(str::to_string),
            }))
        };
    let problem = |path: &str, device: &str, width: i64, least: i64| Problem {
        path: path.into(),
        wrong: format!(
            "{device} has fingers {width} nm wide, narrower than minimum diffusion width on \
             gf180mcuD (at least {least} nm)"
        ),
        valid: format!("widen its fingers to at least {least} nm"),
    };

    // Flared narrow widths (220 nm, 300 nm) place cleanly on gf180mcuD.
    let flared_rows = vec![
        tap("vdd", "vdd"),
        mos(
            "pmos",
            &["MP_FLARE", "MP2"],
            None,
            "up",
            Some("sampler.stk:8"),
        ),
        mos(
            "nmos",
            &["MN_FLARE"],
            Some(&["MN_FLARE"]),
            "down",
            Some("sampler.stk:9"),
        ),
        tap("vss", "vss"),
    ];
    place(&given, &flared_rows, &[], None, &[], &[], &[], &[])
        .expect("220 nm and 300 nm flare cleanly on gf180mcuD");

    // Single frame: two transistor rows, multiple below-min-diff widths
    // (215, 200, 180, 210 nm), one passing width (360 nm), and MN1 repeated
    // across the mirror axis (listed once for that row).
    let single_rows = vec![
        tap("vdd", "vdd"),
        mos("pmos", &["MP1", "MP2"], None, "up", Some("sampler.stk:10")),
        mos(
            "nmos",
            &["MN1", "MN2"],
            Some(&["MN2", "MN1"]),
            "down",
            Some("sampler.stk:18"),
        ),
        mos("tail", &["MN3"], None, "down", None),
        tap("vss", "vss"),
    ];
    let err = place(&given, &single_rows, &[], None, &[], &[], &[], &[]).unwrap_err();
    assert_eq!(
        err,
        Failure::Problems {
            problems: vec![
                problem("rows[1]", "MP1", 215, 220),
                problem("rows[2]", "MN1", 200, 220),
                problem("rows[2]", "MN2", 180, 220),
                problem("rows[3]", "MN3", 210, 220),
            ],
            frame: String::new(),
            index: 0,
        }
    );

    // Multi-frame: offending devices in both frames are reported together as
    // structured per-frame problems, in frame order left to right.
    let left_frame = Frame {
        name: "left".into(),
        rows: vec![
            tap("vdd_l", "vdd"),
            mos("pmos_l", &["MP1"], None, "up", Some("amp.stk:12")),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let right_frame = Frame {
        name: "right".into(),
        rows: vec![
            mos("nmos_r", &["MN2", "MN3"], None, "down", Some("amp.stk:24")),
            tap("vss_r", "vss"),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let err = place_frames(
        &given,
        &[Some(left_frame.clone()), Some(right_frame)],
        &[],
        &Value::from("top"),
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(
        err,
        Failure::FramesProblems(vec![
            FrameProblems {
                problems: vec![problem("rows[1]", "MP1", 215, 220)],
                frame: "left".into(),
                index: 0,
            },
            FrameProblems {
                problems: vec![
                    problem("rows[0]", "MN2", 180, 220),
                    problem("rows[0]", "MN3", 210, 220),
                ],
                frame: "right".into(),
                index: 1,
            },
        ])
    );

    // Multi-frame ordering: declaration problems in a later frame are
    // reported before aggregating finger-width problems from an earlier frame.
    let bad_right = Frame {
        name: "right".into(),
        rows: vec![
            mos(
                "bad_r",
                &["NO_SUCH_DEVICE"],
                None,
                "down",
                Some("amp.stk:30"),
            ),
            tap("vss_r", "vss"),
        ],
        gaps: Vec::new(),
        images: Vec::new(),
    };
    let err = place_frames(
        &given,
        &[Some(left_frame), Some(bad_right)],
        &[],
        &Value::from("top"),
        &[],
        None,
        None,
        &[],
        &[],
    )
    .unwrap_err();
    let Failure::Problems {
        problems: decl_problems,
        frame: bad_frame,
        index: bad_index,
    } = err
    else {
        panic!("expected declaration problem from frame 1, got {err:?}");
    };
    assert_eq!((bad_frame.as_str(), bad_index), ("right", 1));
    assert!(
        decl_problems
            .iter()
            .any(|p| p.wrong.contains("NO_SUCH_DEVICE")),
        "expected unknown-device problem, got {decl_problems:?}"
    );

    // Single-frame ordering: planning failures (such as an impossible `~`
    // diffusion join) are reported before finger-width refusals.
    let impossible_join = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "bad_join".into(),
            left: vec!["M_A".into(), "M_B".into()],
            right: None,
            marks: vec!["~".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("join.stk:7".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &impossible_join, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected planning refusal for impossible join, got {err:?}");
    };
    assert!(
        words.contains("M_A ~ M_B") && words.contains("share diffusion"),
        "expected impossible-join message, got {words}"
    );

    // Boundary: a device at exactly the PDK's least contact width (360 nm on
    // gf180mcuD) passes the finger-width check and places cleanly.
    let ok_rows = vec![
        tap("vdd", "vdd"),
        mos("pmos_ok", &["MP2"], None, "up", Some("ok.stk:5")),
    ];
    place(&given, &ok_rows, &[], None, &[], &[], &[], &[])
        .expect("360 nm fits contacts on gf180mcuD");
}

/// A butted row flares narrow fingers (220–415 nm on gf180mcuD) to the
/// butted contact-column height (420 nm) on butted runs while keeping
/// `/`-separated middle runs at their own ordinary threshold, refuses widths
/// below `tech.width("diff")` (220 nm) in declaration order, and still
/// refuses ineligible butted rows before finger-width advice.
#[test]
fn narrow_fingers_in_butted_rows_use_planned_runs_and_strictest_limit() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let gf = tech("gf180mcuD");
    let make = |d: &str, s: &str, width_nm: i64, fingers: i32| Mosfet {
        d: d.into(),
        g: "in".into(),
        s: s.into(),
        b: "vss".into(),
        cell: "nfet_03v3".into(),
        device_class: "core".into(),
        polarity: Polarity::NMOS.into(),
        finger_width_nm: width_nm,
        length_nm: 280,
        fingers,
        multiplier: 1,
        ..Default::default()
    };
    let devices: Devices = [
        // Two flared outer runs (400 nm and 350 nm, flaring to 420 nm) around
        // a straight 360 nm middle run separated by `/`.
        ("ML".into(), make("a", "vss", 400, 1)),
        ("MM".into(), make("b", "c", 360, 1)),
        ("MR".into(), make("d", "vss", 350, 1)),
        // Mirrored butted row: flared 400 nm outer runs, straight 360 nm inner runs.
        ("MOL".into(), make("x", "vss", 400, 1)),
        ("MIL".into(), make("y", "z", 360, 1)),
        ("MIR".into(), make("y", "z", 360, 1)),
        ("MOR".into(), make("x", "vss", 400, 1)),
        // Repeated narrow device at 220 nm flares cleanly in both middle and outer runs.
        ("MREP220".into(), make("p", "vss", 220, 2)),
        ("MOK".into(), make("r", "vss", 500, 1)),
        // Below-min-diff devices (< 220 nm on gf180mcuD) are still refused in
        // left-to-right declaration order.
        ("MBAD1".into(), make("q", "vss", 215, 2)),
        ("MBAD2".into(), make("w", "x", 180, 1)),
        // Narrow device with neither terminal on bulk, for testing an
        // ineligible butted row.
        ("MNOBULK".into(), make("u", "v", 200, 1)),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &gf,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };

    let diff_problem = |path: &str, device: &str, width: i64| Problem {
        path: path.into(),
        wrong: format!(
            "{device} has fingers {width} nm wide, narrower than minimum diffusion width on \
             gf180mcuD (at least 220 nm)"
        ),
        valid: "widen its fingers to at least 220 nm".into(),
    };

    let tap = |name: &str, net: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ..Taps::on(net)
        }))
    };

    // Two flared outer runs (ML 400 nm, MR 350 nm) and a straight 360 nm
    // middle run (MM) separated by `/` now place cleanly.
    let outer_and_middle = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nmos".into(),
            left: vec!["ML".into(), "MM".into(), "MR".into()],
            right: None,
            marks: vec!["/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:10".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &outer_and_middle, &[], None, &[], &[], &[], &[])
        .expect("400 nm and 350 nm butted outer runs flare cleanly");

    // Mirrored butted row: 400 nm outer runs flare cleanly alongside 360 nm inner runs.
    let mirrored_butted = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "mir".into(),
            left: vec!["MOL".into(), "MIL".into()],
            right: Some(vec!["MIR".into(), "MOR".into()]),
            marks: vec!["/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:20".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &mirrored_butted, &[], None, &[], &[], &[], &[])
        .expect("mirrored 400 nm butted outer runs flare cleanly");

    // Repeated narrow device at 220 nm flares cleanly in both runs.
    let rep_220 = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "rep220".into(),
            left: vec!["MOK".into(), "MREP220".into(), "MREP220".into()],
            right: None,
            marks: vec!["/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:30".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &rep_220, &[], None, &[], &[], &[], &[])
        .expect("220 nm repeated device in butted row flares cleanly");

    // 220 nm flared row with dummies=1, butted=true, and sd="down" places cleanly.
    let dummied_220 = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "dum220".into(),
            left: vec!["MREP220".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(1),
            butted: Value::Bool(true),
            source: Some("butted.stk:35".into()),
        })),
        tap("vss", "vss"),
    ];
    place(&given, &dummied_220, &[], None, &[], &[], &[], &[])
        .expect("220 nm dummied butted sd=down row flares cleanly");

    // Repeated below-min-diff device keeps declaration order (MBAD1 listed
    // once before MBAD2).
    let order_row = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "order".into(),
            left: vec!["MOK".into(), "MBAD1".into(), "MBAD2".into(), "MBAD1".into()],
            right: None,
            marks: vec!["/".into(), "/".into(), "/".into()],
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:40".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &order_row, &[], None, &[], &[], &[], &[]).unwrap_err();
    assert_eq!(
        err,
        Failure::Problems {
            problems: vec![
                diff_problem("rows[0]", "MBAD1", 215),
                diff_problem("rows[0]", "MBAD2", 180),
            ],
            frame: String::new(),
            index: 0,
        }
    );

    // Ineligible butted row: a below-min-diff (200 nm) device with neither
    // outer end on bulk must report the outer-end bulk refusal rather than
    // advising widening to 220 nm.
    let no_bulk_end = vec![
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nobulk".into(),
            left: vec!["MNOBULK".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(true),
            source: Some("butted.stk:45".into()),
        })),
        tap("vss", "vss"),
    ];
    let err = place(&given, &no_bulk_end, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected butted outer-end refusal, got {err:?}");
    };
    assert!(
        words.contains("a butted row's outer ends are")
            && words.contains("a butted tap butts a source on its body's net, vss"),
        "unexpected error: {words}"
    );
}
