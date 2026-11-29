// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Full end-to-end circuit resolution tests: Inverter, 5-transistor OTA, and
//! Buffer placing Inverter's `drawn` symbol (plain, flipped, and turned 90°).

use std::collections::BTreeMap;

use buffa::Message;
use scene_rust_proto::ledare::schematic::{LabelKind, PortDirection as ProtoPortDir, Scene};
use symbol_rust_proto::ledare::schematic::Direction as ProtoDir;

use crate::coords::{GridBox, GridPoint};
use crate::input::{
    DeviceKind, LabelAt, LabelInput, PairInput, PairKind, PartInput, PartKind, PinRef, PortAt,
    PortDirection, PortInput, PortRole, SceneInput, SourceSpan, Track, WireInput, WireStep,
};
use crate::scene::resolve;
use crate::symbols::{SymbolPinSpec, drawn};

fn dev(name: &str, kind: DeviceKind, at: (i32, i32), flip: bool, size: &str) -> PartInput {
    PartInput {
        name: name.to_string(),
        kind: PartKind::Device(kind),
        symbol_id: None,
        symbol: None,
        expected_ports: None,
        at: GridPoint::new(at.0, at.1),
        flip,
        turn: 0,
        device_class: "core".to_string(),
        size_text: size.to_string(),
        size_formula: String::new(),
        child_module: String::new(),
        doc: String::new(),
        source: Some(SourceSpan::new(10, 1, 10, 40)),
    }
}

fn pin(p: &str, pin: &str) -> WireStep {
    WireStep::Pin(PinRef::new(p, pin))
}

fn pin_label(net: &str, p: &str, pin: &str) -> LabelInput {
    LabelInput {
        net: net.to_string(),
        at: LabelAt::Pin(PinRef::new(p, pin)),
        side: None,
        source: None,
    }
}

#[test]
fn resolves_proposal_inverter_with_zero_errors_and_zero_notes() {
    let input = SceneInput {
        module: "inverter".into(),
        source_path: "blocks/inverter/inverter.schi".into(),
        doc: "A CMOS inverter.".into(),
        ports: vec![
            PortInput {
                name: "a".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(4, 10))),
                no_connect: false,
                source: Some(SourceSpan::new(3, 9, 3, 42)),
            },
            PortInput {
                name: "y".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(18, 10))),
                no_connect: false,
                source: Some(SourceSpan::new(4, 9, 4, 43)),
            },
            PortInput {
                name: "vdd".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![
            dev("MP", DeviceKind::Pmos, (12, 6), false, "2u/0.18u"),
            dev("MN", DeviceKind::Nmos, (12, 14), false, "1u/0.18u"),
        ],
        wires: vec![
            WireInput {
                net: "a".into(),
                steps: vec![pin("MP", "g"), WireStep::Track(Track::X(8)), pin("MN", "g")],
                source: None,
            },
            WireInput {
                net: "a".into(),
                steps: vec![WireStep::Port("a".into()), WireStep::Track(Track::X(8))],
                source: None,
            },
            WireInput {
                net: "y".into(),
                steps: vec![pin("MP", "d"), pin("MN", "d")],
                source: None,
            },
            WireInput {
                net: "y".into(),
                steps: vec![WireStep::Port("y".into()), WireStep::Track(Track::X(12))],
                source: None,
            },
        ],
        labels: vec![
            pin_label("vdd", "MP", "s"),
            pin_label("vdd", "MP", "b"),
            pin_label("vss", "MN", "s"),
            pin_label("vss", "MN", "b"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };

    let resolved = resolve(&input).expect("inverter resolves cleanly");
    assert!(
        resolved.scene.notes.is_empty(),
        "expected 0 style notes on inverter, got: {:?}",
        resolved.scene.notes
    );

    // Connectivity matches blocks/inverter/inverter.schi.
    assert_eq!(
        resolved.pin_nets,
        vec![
            (
                "MP".to_string(),
                vec![
                    ("s".into(), "vdd".into()),
                    ("g".into(), "a".into()),
                    ("d".into(), "y".into()),
                    ("b".into(), "vdd".into()),
                ]
            ),
            (
                "MN".to_string(),
                vec![
                    ("d".into(), "y".into()),
                    ("g".into(), "a".into()),
                    ("s".into(), "vss".into()),
                    ("b".into(), "vss".into()),
                ]
            ),
        ]
    );

    // Symbols stored once, sorted by id (implicit-bulk 3t symbols used for
    // default-rail PMOS/NMOS bulks).
    let sym_ids: Vec<&str> = resolved
        .scene
        .symbols
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(
        sym_ids,
        vec![
            "device:nmos_3t",
            "device:pmos_3t",
            "flag:input",
            "flag:output"
        ]
    );
    // `b` pins remain on ScenePart with exact nets for tooltips/hit targets.
    assert_eq!(resolved.scene.parts[0].pins[3].name, "b");
    assert_eq!(resolved.scene.parts[0].pins[3].net, "vdd");
    assert_eq!(resolved.scene.parts[1].pins[3].name, "b");
    assert_eq!(resolved.scene.parts[1].pins[3].net, "vss");
    assert_eq!(resolved.scene.legend, vec!["Bulk: PMOS = vdd, NMOS = vss"]);

    // Junctions: a at (8, 10) degree 3, y at (12, 10) degree 3.
    assert_eq!(resolved.scene.junctions.len(), 2);
    assert_eq!(resolved.scene.junctions[0].net, "a");
    assert_eq!(
        GridPoint::from_proto(resolved.scene.junctions[0].at.as_option().unwrap()),
        GridPoint::new(8, 10)
    );
    assert_eq!(resolved.scene.junctions[0].degree, 3);
    assert_eq!(resolved.scene.junctions[1].net, "y");
    assert_eq!(
        GridPoint::from_proto(resolved.scene.junctions[1].at.as_option().unwrap()),
        GridPoint::new(12, 10)
    );
    assert_eq!(resolved.scene.junctions[1].degree, 3);

    // Flags: `a` faces Left, `y` faces Right.
    assert_eq!(resolved.scene.flags.len(), 2);
    assert_eq!(resolved.scene.flags[0].port, "a");
    assert_eq!(
        resolved.scene.flags[0].facing.as_known(),
        Some(ProtoDir::LEFT)
    );
    assert_eq!(
        resolved.scene.flags[0].direction.as_known(),
        Some(ProtoPortDir::INPUT)
    );
    assert_eq!(resolved.scene.flags[1].port, "y");
    assert_eq!(
        resolved.scene.flags[1].facing.as_known(),
        Some(ProtoDir::RIGHT)
    );
    assert_eq!(
        resolved.scene.flags[1].direction.as_known(),
        Some(ProtoPortDir::OUTPUT)
    );

    // Default-rail bulk labels are suppressed into the scene legend; only the
    // upright source supply/ground labels remain on the canvas.
    assert_eq!(resolved.scene.labels.len(), 2);
    assert!(!resolved.scene.labels[0].elbow);
    assert_eq!(
        resolved.scene.labels[0].kind.as_known(),
        Some(LabelKind::SUPPLY)
    );
    assert!(!resolved.scene.labels[1].elbow);
    assert_eq!(
        resolved.scene.labels[1].kind.as_known(),
        Some(LabelKind::GROUND)
    );

    // Deterministic protobuf encoding round-trip.
    let bytes1 = resolved.scene.encode_to_vec();
    let bytes2 = resolve(&input).unwrap().scene.encode_to_vec();
    assert_eq!(bytes1, bytes2);
    let decoded = Scene::decode_from_slice(&bytes1).expect("scene decodes");
    assert_eq!(decoded, resolved.scene);
}

#[test]
fn resolves_five_transistor_ota_with_zero_errors_and_zero_notes() {
    // 6 MOSFETs:
    // - M3/M4: PMOS current-mirror load (mirrored pair around axis x = 22), M3 diode-connected
    // - M1/M2: NMOS differential input pair (mirrored pair around axis x = 22)
    // - M5: NMOS tail current source at x = 22
    // - M6: NMOS diode-connected bias mirror at x = 10, mirrored into M5
    let input = SceneInput {
        module: "ota".into(),
        source_path: "blocks/ota/ota.schi".into(),
        doc: "A five-transistor OTA.".into(),
        ports: vec![
            PortInput {
                name: "inp".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(8, 20))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "inn".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(36, 20))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "out".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(36, 15))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "ibias".into(),
                direction: PortDirection::Input,
                role: PortRole::Bias,
                at: Some(PortAt::Point(GridPoint::new(4, 24))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vdd".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![
            // Input pair around axis x = 22 (14 + 30 = 44 -> axis 22):
            // M1 box (12..15, 18..22), text (15..19, 18..22); g=(12,20) L, d=(14,18) U, s=(14,22) D
            dev("M1", DeviceKind::Nmos, (14, 20), false, "4u/0.5u"),
            // M2 box (29..32, 18..22), text (25..29, 18..22); g=(32,20) R, d=(30,18) U, s=(30,22) D
            dev("M2", DeviceKind::Nmos, (30, 20), true, "4u/0.5u"),
            // Current-mirror load around SAME axis x = 22 (14 + 30 = 44):
            // M3 flipped: box (13..16, 8..12), text (9..13, 8..12); g=(16,10) R, s=(14,8) U, d=(14,12) D
            dev("M3", DeviceKind::Pmos, (14, 10), true, "2u/0.5u"),
            // M4 plain: box (28..31, 8..12), text (31..35, 8..12); g=(28,10) L, s=(30,8) U, d=(30,12) D
            dev("M4", DeviceKind::Pmos, (30, 10), false, "2u/0.5u"),
            // Tail M5: box (20..23, 26..30), text (23..27, 26..30); g=(20,28) L, d=(22,26) U, s=(22,30) D
            dev("M5", DeviceKind::Nmos, (22, 28), false, "4u/1u x2"),
            // Bias diode M6 flipped: box (9..12, 26..30), text (5..9, 26..30); g=(12,28) R, d=(10,26) U, s=(10,30) D
            dev("M6", DeviceKind::Nmos, (10, 28), true, "4u/1u"),
        ],
        wires: vec![
            // Inputs: straight flag to gate
            WireInput {
                net: "inp".into(),
                steps: vec![WireStep::Port("inp".into()), pin("M1", "g")],
                source: None,
            },
            WireInput {
                net: "inn".into(),
                steps: vec![WireStep::Port("inn".into()), pin("M2", "g")],
                source: None,
            },
            // Load mirror net `x`: M3.g (16,10) R to M4.g (28,10) L (straight!)
            WireInput {
                net: "x".into(),
                steps: vec![pin("M3", "g"), pin("M4", "g")],
                source: None,
            },
            // M3.d (14,12) D to M1.d (14,18) U (straight!)
            WireInput {
                net: "x".into(),
                steps: vec![pin("M3", "d"), pin("M1", "d")],
                source: None,
            },
            // Diode tap on `x`: from (14, 15) right to x(18) up to y(10) (joins M3.g..M4.g)
            WireInput {
                net: "x".into(),
                steps: vec![
                    WireStep::Point(GridPoint::new(14, 15)),
                    WireStep::Track(Track::X(18)),
                    WireStep::Track(Track::Y(10)),
                ],
                source: None,
            },
            // Output net `out`: M4.d (30,12) D to M2.d (30,18) U, and branch to flag `out` at (36,15)
            WireInput {
                net: "out".into(),
                steps: vec![pin("M4", "d"), pin("M2", "d")],
                source: None,
            },
            WireInput {
                net: "out".into(),
                steps: vec![WireStep::Port("out".into()), WireStep::Track(Track::X(30))],
                source: None,
            },
            // Tail net `tail`: M1.s (14,22) D to M2.s (30,22) D via y(24), and M5.d (22,26) U up to y(24)
            WireInput {
                net: "tail".into(),
                steps: vec![
                    pin("M1", "s"),
                    WireStep::Track(Track::Y(24)),
                    pin("M2", "s"),
                ],
                source: None,
            },
            WireInput {
                net: "tail".into(),
                steps: vec![pin("M5", "d"), WireStep::Track(Track::Y(24))],
                source: None,
            },
            // Bias net `ibias`: M6.g (12,28) R to M5.g (20,28) L (straight!)
            WireInput {
                net: "ibias".into(),
                steps: vec![pin("M6", "g"), pin("M5", "g")],
                source: None,
            },
            // M6 diode connection around M6: M6.d (10,26) U -> y(24) -> x(14) -> y(28)
            // Wait: y(24) is used by `tail` from x=14..30! Stop at x(13) or route ibias at y(24) from x=4..10..13!
            // Keep `ibias` clean: flag at (4, 24) -> (10, 24) -> M6.d (10, 26), and (10, 24) -> (13, 24) -> (13, 28)??
            // Wait: M1.s is at (14, 22), so `tail` runs along y(24) for x = 14..30; x = 13 is 1 step clear of x = 14!
            // Even cleaner: flag `ibias` at (4, 24) directly to M6.d (10, 26) via 1 bend at (10, 24),
            // and branch from (10, 24) -> x(13) -> y(28) onto M6.g..M5.g!
            // Wait: check if `(10, 24) -> (13, 24)` is clear of `tail` at `(14, 24)` -> YES! Gap = 1!
            // And check if `(10, 24)` is clear of M6 box `(9..12, 26..30)` -> y=24 vs min_y=26, gap = 2!
            // And check if `x=13` is clear of M6 box `max_x=12` -> gap = 1!
            WireInput {
                net: "ibias".into(),
                steps: vec![WireStep::Port("ibias".into()), pin("M6", "d")],
                source: None,
            },
            WireInput {
                net: "ibias".into(),
                steps: vec![
                    WireStep::Point(GridPoint::new(10, 24)),
                    WireStep::Track(Track::X(13)),
                    WireStep::Track(Track::Y(28)),
                ],
                source: None,
            },
        ],
        labels: vec![
            pin_label("vdd", "M3", "s"),
            pin_label("vdd", "M3", "b"),
            pin_label("vdd", "M4", "s"),
            pin_label("vdd", "M4", "b"),
            pin_label("vss", "M1", "b"),
            pin_label("vss", "M2", "b"),
            pin_label("vss", "M5", "s"),
            pin_label("vss", "M5", "b"),
            pin_label("vss", "M6", "s"),
            pin_label("vss", "M6", "b"),
        ],
        pairs: vec![
            PairInput {
                a: "M1".into(),
                b: "M2".into(),
                kind: PairKind::Mirrored,
                source: None,
            },
            PairInput {
                a: "M3".into(),
                b: "M4".into(),
                kind: PairKind::Mirrored,
                source: None,
            },
        ],
        check_nets_rule: true,
        ..Default::default()
    };

    let resolved = resolve(&input).expect("OTA resolves cleanly");
    assert!(
        resolved.scene.notes.is_empty(),
        "expected 0 style notes on OTA, got: {:?}",
        resolved.scene.notes
    );

    // Verify exact netlist connectivity matches blocks/ota/ota.schi!
    let by_part: BTreeMap<&str, BTreeMap<&str, &str>> = resolved
        .pin_nets
        .iter()
        .map(|(part, pins)| {
            (
                part.as_str(),
                pins.iter().map(|(p, n)| (p.as_str(), n.as_str())).collect(),
            )
        })
        .collect();
    assert_eq!(by_part["M1"]["g"], "inp");
    assert_eq!(by_part["M1"]["d"], "x");
    assert_eq!(by_part["M1"]["s"], "tail");
    assert_eq!(by_part["M1"]["b"], "vss");
    assert_eq!(by_part["M2"]["g"], "inn");
    assert_eq!(by_part["M2"]["d"], "out");
    assert_eq!(by_part["M2"]["s"], "tail");
    assert_eq!(by_part["M2"]["b"], "vss");
    assert_eq!(by_part["M3"]["g"], "x");
    assert_eq!(by_part["M3"]["d"], "x");
    assert_eq!(by_part["M3"]["s"], "vdd");
    assert_eq!(by_part["M3"]["b"], "vdd");
    assert_eq!(by_part["M4"]["g"], "x");
    assert_eq!(by_part["M4"]["d"], "out");
    assert_eq!(by_part["M4"]["s"], "vdd");
    assert_eq!(by_part["M4"]["b"], "vdd");
    assert_eq!(by_part["M5"]["g"], "ibias");
    assert_eq!(by_part["M5"]["d"], "tail");
    assert_eq!(by_part["M5"]["s"], "vss");
    assert_eq!(by_part["M5"]["b"], "vss");
    assert_eq!(by_part["M6"]["g"], "ibias");
    assert_eq!(by_part["M6"]["d"], "ibias");
    assert_eq!(by_part["M6"]["s"], "vss");
    assert_eq!(by_part["M6"]["b"], "vss");
}

#[test]
fn resolves_buffer_placing_inverter_drawn_symbol_with_interior_stubs() {
    let inv_sym = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
            SymbolPinSpec::new("vdd", GridPoint::new(0, -1), "up"),
            SymbolPinSpec::new("vss", GridPoint::new(0, 1), "down"),
        ],
        r#"
            <polygon points="-2,-2 -2,2 2,0"/>
            <circle cx="2.3" cy="0" r="0.3" class="mark"/>
            <path d="M-3 0 H-2 M2.6 0 H3" class="pin"/>
        "#,
        Some(&["a", "y", "vdd", "vss"]),
    )
    .expect("inverter drawn symbol valid");

    let make_inst = |name: &str, at: (i32, i32), flip: bool, turn: i32| PartInput {
        name: name.into(),
        kind: PartKind::Instance,
        symbol_id: Some("module:inverter".into()),
        symbol: Some(inv_sym.clone()),
        expected_ports: Some(vec!["a".into(), "y".into(), "vdd".into(), "vss".into()]),
        at: GridPoint::new(at.0, at.1),
        flip,
        turn,
        device_class: String::new(),
        size_text: String::new(),
        size_formula: String::new(),
        child_module: "inverter".into(),
        doc: String::new(),
        source: None,
    };

    // 1. Plain buffer: X1 -> mid -> X2, interior vdd/vss pins get stubs to box edge!
    let buf_plain = SceneInput {
        module: "buffer".into(),
        ports: vec![
            PortInput {
                name: "a".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(3, 8))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "y".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(25, 8))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vdd".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![
            make_inst("X1", (9, 8), false, 0),
            make_inst("X2", (19, 8), false, 0),
        ],
        wires: vec![
            WireInput {
                net: "a".into(),
                steps: vec![WireStep::Port("a".into()), pin("X1", "a")],
                source: None,
            },
            WireInput {
                net: "mid".into(),
                steps: vec![pin("X1", "y"), pin("X2", "a")],
                source: None,
            },
            WireInput {
                net: "y".into(),
                steps: vec![pin("X2", "y"), WireStep::Port("y".into())],
                source: None,
            },
        ],
        labels: vec![
            pin_label("vdd", "X1", "vdd"),
            pin_label("vss", "X1", "vss"),
            pin_label("vdd", "X2", "vdd"),
            pin_label("vss", "X2", "vss"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };

    let res = resolve(&buf_plain).expect("plain buffer resolves cleanly");
    assert!(
        res.scene.notes.is_empty(),
        "expected 0 notes on buffer, got: {:?}",
        res.scene.notes
    );
    // Symbol `module:inverter` stored ONCE even though placed twice!
    assert_eq!(
        res.scene
            .symbols
            .iter()
            .filter(|s| s.id == "module:inverter")
            .count(),
        1
    );
    // Verify interior vdd/vss stubs!
    // X1 at (9,8): box (6,6)..(12,10), vdd pin at (9,7) -> stub_from=(9,7), label at=(9,6)!
    let x1_vdd = &res.scene.labels[0];
    assert!(x1_vdd.has_stub);
    assert_eq!(
        GridPoint::from_proto(x1_vdd.stub_from.as_option().unwrap()),
        GridPoint::new(9, 7)
    );
    assert_eq!(
        GridPoint::from_proto(x1_vdd.at.as_option().unwrap()),
        GridPoint::new(9, 6)
    );
    assert!(!x1_vdd.elbow);

    // 2. Turned 90° inverter with interior supply pins pointing Left/Right -> stubs AND elbows, plus wire leaving interior pin!
    let buf_rot = SceneInput {
        module: "buffer_rot".into(),
        ports: vec![
            PortInput {
                name: "a".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(10, 18))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "y".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(10, 4))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vdd".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![
            // X1 turned 90° at (10, 12): box (8, 9)..(12, 15)
            // a=(10, 15) Down, y=(10, 9) Up, vdd=(9, 12) Left (interior -> edge (8, 12)), vss=(11, 12) Right (interior -> edge (12, 12))
            make_inst("X1", (10, 12), false, 90),
        ],
        wires: vec![
            WireInput {
                net: "a".into(),
                steps: vec![WireStep::Port("a".into()), pin("X1", "a")],
                source: None,
            },
            WireInput {
                net: "y".into(),
                steps: vec![pin("X1", "y"), WireStep::Port("y".into())],
                source: None,
            },
            // Wire leaving interior pin `vdd` along its outward ray Left to (4, 12)!
            WireInput {
                net: "vdd".into(),
                steps: vec![pin("X1", "vdd"), WireStep::Point(GridPoint::new(4, 12))],
                source: None,
            },
        ],
        labels: vec![
            LabelInput {
                net: "vdd".into(),
                at: LabelAt::Point(GridPoint::new(4, 12)),
                side: None,
                source: None,
            },
            pin_label("vss", "X1", "vss"),
        ],
        check_nets_rule: true,
        ..Default::default()
    };

    let res_rot = resolve(&buf_rot)
        .expect("turned 90° inverter with wired + labelled interior pins resolves");
    assert_eq!(
        GridBox::from_proto(res_rot.scene.parts[0].r#box.as_option().unwrap()),
        GridBox::new(8, 9, 12, 15)
    );
    // Labelled interior vss at (11, 12) Right -> stub to (12, 12) with elbow = true!
    let vss_lbl = &res_rot.scene.labels[1];
    assert!(vss_lbl.has_stub);
    assert!(vss_lbl.elbow);
    assert_eq!(
        GridPoint::from_proto(vss_lbl.stub_from.as_option().unwrap()),
        GridPoint::new(11, 12)
    );
    assert_eq!(
        GridPoint::from_proto(vss_lbl.at.as_option().unwrap()),
        GridPoint::new(12, 12)
    );

    // 3. Flipped inverter with port flag attached directly to bottom interior pin (`vss`, clear of top `text_room`) -> flag gets stub to box edge!
    let buf_flip = SceneInput {
        module: "buffer_flip".into(),
        ports: vec![
            PortInput {
                name: "a".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Pin(PinRef::new("X1", "a"))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "y".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Pin(PinRef::new("X1", "y"))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vdd".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "vss".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: Some(PortAt::Pin(PinRef::new("X1", "vss"))),
                no_connect: false,
                source: None,
            },
        ],
        parts: vec![make_inst("X1", (10, 8), true, 0)],
        wires: vec![],
        labels: vec![pin_label("vdd", "X1", "vdd")],
        check_nets_rule: true,
        ..Default::default()
    };
    let res_flip = resolve(&buf_flip).expect("flipped inverter with pin-attached flags resolves");
    // `a` is flipped to (13, 8) Right -> flag extends right (13, 7)..(15, 9)
    assert_eq!(
        GridPoint::from_proto(res_flip.scene.flags[0].at.as_option().unwrap()),
        GridPoint::new(13, 8)
    );
    assert_eq!(
        res_flip.scene.flags[0].facing.as_known(),
        Some(ProtoDir::RIGHT)
    );
    // `vss` flag is at interior pin (10, 9) Down -> placed at box edge (10, 10) with stub_from = (10, 9)!
    assert!(res_flip.scene.flags[2].has_stub);
    assert_eq!(
        GridPoint::from_proto(res_flip.scene.flags[2].stub_from.as_option().unwrap()),
        GridPoint::new(10, 9)
    );
    assert_eq!(
        GridPoint::from_proto(res_flip.scene.flags[2].at.as_option().unwrap()),
        GridPoint::new(10, 10)
    );

    // 3b. Pin-attached flag colliding with its own part's `text_room` (upward `vdd` flag into X1's top text_room) MUST be refused!
    let mut bad_flag_in_text_room = buf_flip;
    bad_flag_in_text_room.ports[2].at = Some(PortAt::Pin(PinRef::new("X1", "vdd")));
    bad_flag_in_text_room.labels.clear();
    let errs = resolve(&bad_flag_in_text_room).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("port flag `vdd`") && e.message.contains("text room")),
        "expected pin-attached flag colliding with own text_room to be refused, got: {errs:?}"
    );

    // 4. Wire leaving an interior pin and bending ON the box edge must be refused!
    let mut bad_interior = buf_rot;
    bad_interior.wires[2] = WireInput {
        net: "vdd".into(),
        steps: vec![
            pin("X1", "vdd"),
            WireStep::Track(Track::X(8)), // box left edge!
            WireStep::Track(Track::Y(10)),
            WireStep::Point(GridPoint::new(4, 10)),
        ],
        source: None,
    };
    bad_interior.labels[0].at = LabelAt::Point(GridPoint::new(4, 10));
    let errs = resolve(&bad_interior).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.message.contains("touches symbol `X1`'s box"))
    );
}
