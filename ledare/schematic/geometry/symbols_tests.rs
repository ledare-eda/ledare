// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use buffa::Message;
use symbol_rust_proto::ledare::schematic::{self as proto, shape};

use crate::coords::{Direction, GridBox, GridPoint};
use crate::input::{DeviceKind, PortDirection, PortRole};
use crate::outline::{OutlineKind, OutlineSpec, PortSpec, build_outline, default_box};
use crate::symbols::{
    SymbolPinSpec, device_symbol, drawn, flag_symbol, implicit_bulk_symbol,
    implicit_bulk_symbol_id, nmos_implicit_bulk_symbol, nmos_symbol, npn_symbol,
    pmos_implicit_bulk_symbol, pmos_symbol, pnp_symbol, resistor_implicit_body_symbol,
    resistor_symbol, switch_symbol, validate_symbol, vccs_symbol, vcvs_symbol,
};

#[test]
fn builtin_device_and_flag_symbols_are_valid_and_roundtrip_proto() {
    let devices = [
        (
            DeviceKind::Nmos,
            GridBox::new(-2, -2, 1, 2),
            &["d", "g", "s", "b"][..],
        ),
        (
            DeviceKind::Pmos,
            GridBox::new(-2, -2, 1, 2),
            &["s", "g", "d", "b"][..],
        ),
        (
            DeviceKind::Npn,
            GridBox::new(-2, -2, 1, 2),
            &["c", "b", "e"][..],
        ),
        (
            DeviceKind::Pnp,
            GridBox::new(-2, -2, 1, 2),
            &["e", "b", "c"][..],
        ),
        (
            DeviceKind::Resistor,
            GridBox::new(-1, -2, 1, 2),
            &["a", "b", "body"][..],
        ),
        (
            DeviceKind::Capacitor,
            GridBox::new(-1, -2, 1, 2),
            &["a", "b"][..],
        ),
        (
            DeviceKind::Diode,
            GridBox::new(-1, -2, 1, 2),
            &["a", "c"][..],
        ),
        (
            DeviceKind::Vsource,
            GridBox::new(-1, -2, 1, 2),
            &["p", "n"][..],
        ),
        (
            DeviceKind::Isource,
            GridBox::new(-1, -2, 1, 2),
            &["p", "n"][..],
        ),
        (
            DeviceKind::Inductor,
            GridBox::new(-1, -2, 1, 2),
            &["a", "b"][..],
        ),
        (
            DeviceKind::IdealResistor,
            GridBox::new(-1, -2, 1, 2),
            &["a", "b"][..],
        ),
        (
            DeviceKind::Switch,
            GridBox::new(-2, -2, 1, 2),
            &["a", "b", "cp", "cn"][..],
        ),
        (
            DeviceKind::Vcvs,
            GridBox::new(-2, -2, 1, 2),
            &["p", "n", "cp", "cn"][..],
        ),
        (
            DeviceKind::Vccs,
            GridBox::new(-2, -2, 1, 2),
            &["p", "n", "cp", "cn"][..],
        ),
    ];

    for (kind, expected_box, expected_pins) in devices {
        let sym = device_symbol(kind);
        validate_symbol(&sym, Some(expected_pins)).expect("built-in device symbol valid");
        assert_eq!(
            GridBox::from_proto(sym.r#box.as_option().unwrap()),
            expected_box
        );
        assert_eq!(
            GridBox::from_proto(sym.text_room.as_option().unwrap()),
            GridBox::new(1, -2, 5, 2)
        );
        assert!(!sym.shapes.is_empty());

        let bytes = sym.encode_to_vec();
        let decoded = proto::Symbol::decode_from_slice(&bytes).expect("symbol decodes");
        assert_eq!(decoded, sym);
    }

    // Spot-check exact pin places of nmos, pmos, resistor.
    let nmos = nmos_symbol();
    assert_eq!(
        GridPoint::from_proto(nmos.pins[0].at.as_option().unwrap()),
        GridPoint::new(0, -2)
    );
    assert_eq!(
        GridPoint::from_proto(nmos.pins[1].at.as_option().unwrap()),
        GridPoint::new(-2, 0)
    );
    assert_eq!(
        GridPoint::from_proto(nmos.pins[2].at.as_option().unwrap()),
        GridPoint::new(0, 2)
    );
    assert_eq!(
        GridPoint::from_proto(nmos.pins[3].at.as_option().unwrap()),
        GridPoint::new(1, 0)
    );
    let pmos = pmos_symbol();
    assert_eq!(pmos.pins[0].name, "s");
    assert_eq!(
        GridPoint::from_proto(pmos.pins[0].at.as_option().unwrap()),
        GridPoint::new(0, -2)
    );
    let res = resistor_symbol();
    assert_eq!(res.pins[2].name, "body");
    assert_eq!(
        GridPoint::from_proto(res.pins[2].at.as_option().unwrap()),
        GridPoint::new(1, 0)
    );

    for dir in [
        PortDirection::Input,
        PortDirection::Output,
        PortDirection::Inout,
    ] {
        let flag = flag_symbol(dir);
        validate_symbol(&flag, Some(&["p"])).expect("flag symbol valid");
        assert_eq!(
            GridBox::from_proto(flag.r#box.as_option().unwrap()),
            GridBox::new(0, -1, 2, 1)
        );
        assert_eq!(
            Direction::from_proto(flag.pins[0].direction.as_known().unwrap()),
            Some(Direction::Left)
        );
    }
}

#[test]
fn outline_triangle_matches_proposal_ota_example() {
    let ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("out", PortDirection::Output, PortRole::Signal),
        PortSpec::new("ibias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let spec = OutlineSpec {
        kind: OutlineKind::Triangle,
        left: vec![Some("inp".into()), Some("inn".into())],
        right: vec![Some("out".into())],
        top: vec![Some("vdd".into())],
        bottom: vec![Some("ibias".into()), Some("vss".into())],
        size: None,
        names: BTreeMap::from([
            ("inp".into(), "+".into()),
            ("inn".into(), "-".into()),
            ("out".into(), String::new()),
        ]),
        label: None,
        art: None,
    };

    let sym = build_outline(&spec, &ports).expect("OTA triangle outline is valid");
    assert_eq!(
        GridBox::from_proto(sym.r#box.as_option().unwrap()),
        GridBox::new(-3, -3, 3, 3)
    );
    assert_eq!(
        GridBox::from_proto(sym.text_room.as_option().unwrap()),
        GridBox::new(-3, -5, 3, -3)
    );

    let pin_map: BTreeMap<&str, &proto::SymbolPin> =
        sym.pins.iter().map(|p| (p.name.as_str(), p)).collect();
    assert_eq!(
        GridPoint::from_proto(pin_map["inp"].at.as_option().unwrap()),
        GridPoint::new(-3, -1)
    );
    assert_eq!(pin_map["inp"].label, "+");
    assert!(pin_map["inp"].has_label);
    assert_eq!(
        GridPoint::from_proto(pin_map["inn"].at.as_option().unwrap()),
        GridPoint::new(-3, 1)
    );
    assert_eq!(pin_map["inn"].label, "-");
    assert_eq!(
        GridPoint::from_proto(pin_map["out"].at.as_option().unwrap()),
        GridPoint::new(3, 0)
    );
    assert!(!pin_map["out"].has_label);
    assert_eq!(pin_map["out"].label, "");
    assert_eq!(
        GridPoint::from_proto(pin_map["vdd"].at.as_option().unwrap()),
        GridPoint::new(0, -3)
    );
    assert_eq!(
        GridPoint::from_proto(pin_map["ibias"].at.as_option().unwrap()),
        GridPoint::new(-1, 3)
    );
    assert_eq!(
        GridPoint::from_proto(pin_map["vss"].at.as_option().unwrap()),
        GridPoint::new(1, 3)
    );

    // 1 triangle polygon + 6 stubs (one per pin).
    assert_eq!(sym.shapes.len(), 7);
    assert!(matches!(sym.shapes[0].kind, Some(shape::Kind::Polygon(_))));
}

#[test]
fn outline_box_with_none_slot_custom_size_and_art_overlay() {
    let ports = vec![
        PortSpec::new("a", PortDirection::Input, PortRole::Signal),
        PortSpec::new("b", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
    ];
    let spec = OutlineSpec {
        kind: OutlineKind::Box,
        left: vec![Some("a".into()), None, Some("b".into())],
        right: vec![Some("y".into())],
        top: vec![],
        bottom: vec![],
        size: Some((8, 10)),
        names: BTreeMap::new(),
        label: None,
        art: Some(r#"<circle cx="0" cy="0" r="0.5" class="mark"/><text x="0" y="0" text-anchor="middle">BUF</text>"#.into()),
    };
    let sym = build_outline(&spec, &ports).expect("box outline valid");
    assert_eq!(
        GridBox::from_proto(sym.r#box.as_option().unwrap()),
        GridBox::new(-4, -5, 4, 5)
    );
    // Left has 3 slots -> offsets -2, 0 (None), +2.
    assert_eq!(
        GridPoint::from_proto(sym.pins[0].at.as_option().unwrap()),
        GridPoint::new(-4, -2)
    );
    assert_eq!(
        GridPoint::from_proto(sym.pins[1].at.as_option().unwrap()),
        GridPoint::new(-4, 2)
    );
    assert_eq!(sym.shapes.len(), 2); // rect + overlay circle
    assert_eq!(sym.texts.len(), 1);
    assert_eq!(sym.texts[0].text, "BUF");
}

#[test]
fn outline_trapezoid_and_default_box() {
    let ports = vec![
        PortSpec::new("d0", PortDirection::Input, PortRole::Signal),
        PortSpec::new("d1", PortDirection::Input, PortRole::Signal),
        PortSpec::new("clk", PortDirection::Input, PortRole::Clock),
        PortSpec::new("ibias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
        PortSpec::new("io", PortDirection::Inout, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];

    let def = default_box(&ports).expect("default box valid");
    // Left gets d0, d1, clk, ibias (4 -> h = 10); right gets y, io; top gets vdd; bottom gets vss (w = 4).
    assert_eq!(
        GridBox::from_proto(def.r#box.as_option().unwrap()),
        GridBox::new(-2, -5, 2, 5)
    );
    let def_pins: BTreeMap<&str, (GridPoint, Direction)> = def
        .pins
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                (
                    GridPoint::from_proto(p.at.as_option().unwrap()),
                    Direction::from_proto(p.direction.as_known().unwrap()).unwrap(),
                ),
            )
        })
        .collect();
    assert_eq!(def_pins["d0"].1, Direction::Left);
    assert_eq!(def_pins["clk"].1, Direction::Left);
    assert_eq!(def_pins["ibias"].1, Direction::Left);
    assert_eq!(def_pins["y"].1, Direction::Right);
    assert_eq!(def_pins["io"].1, Direction::Right);
    assert_eq!(def_pins["vdd"].1, Direction::Up);
    assert_eq!(def_pins["vss"].1, Direction::Down);

    // Trapezoid with 2 left, 1 right, 1 top, 1 bottom.
    let mux_ports = vec![
        PortSpec::new("d0", PortDirection::Input, PortRole::Signal),
        PortSpec::new("d1", PortDirection::Input, PortRole::Signal),
        PortSpec::new("sel", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
    ];
    let trap = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Trapezoid,
            left: vec![Some("d0".into()), Some("d1".into())],
            right: vec![Some("y".into())],
            top: vec![],
            bottom: vec![Some("sel".into())],
            size: None,
            names: BTreeMap::new(),
            label: None,
            art: None,
        },
        &mux_ports,
    )
    .expect("trapezoid valid");
    assert_eq!(
        GridBox::from_proto(trap.r#box.as_option().unwrap()),
        GridBox::new(-2, -3, 2, 3)
    );
    // 1 trapezoid polygon + 4 stubs
    assert_eq!(trap.shapes.len(), 5);
}

#[test]
fn refuses_every_symbol_violation() {
    let ports = vec![
        PortSpec::new("a", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
    ];

    // 1. Missing port (drawn & outline)
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new("a", GridPoint::new(-2, 0), "left")],
        "",
        Some(&["a", "y"]),
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("missing port `y`")));

    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into())],
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("missing port `y`")));

    // 2. Duplicate port (drawn & outline)
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-2, -1), "left"),
            SymbolPinSpec::new("a", GridPoint::new(-2, 1), "left"),
            SymbolPinSpec::new("y", GridPoint::new(2, 0), "right"),
        ],
        "",
        Some(&["a", "y"]),
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("more than once")));

    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into()), Some("a".into())],
            right: vec![Some("y".into())],
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("more than once")));

    // 3. Unknown port in pins and in outline `names`
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(2, 0), "right"),
            SymbolPinSpec::new("z", GridPoint::new(0, -2), "up"),
        ],
        "",
        Some(&["a", "y"]),
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("not a port")));

    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            names: BTreeMap::from([("ghost".into(), "G".into())]),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("`ghost`")));

    // 4. Pin outside box
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left")],
        "",
        None,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.message.contains("outside the symbol box"))
    );

    // 5. Duplicate pin coordinates
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-2, 0), "left"),
            SymbolPinSpec::new("b", GridPoint::new(-2, 0), "left"),
        ],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("both at (-2, 0)")));

    // 6. Pin standing in another pin's outward ray to box edge
    let err = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("inner", GridPoint::new(0, 0), "up"),
            SymbolPinSpec::new("blocker", GridPoint::new(0, -2), "up"),
        ],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("way out of the box")));

    // Also interior pin blocked by another interior pin along ray
    let err = drawn(
        GridPoint::new(-3, -3),
        GridPoint::new(3, 3),
        &[
            SymbolPinSpec::new("inner", GridPoint::new(0, 1), "up"),
            SymbolPinSpec::new("mid", GridPoint::new(0, -1), "left"),
        ],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("way out of the box")));

    // 7. Pin on box edge not pointing out of box
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new("a", GridPoint::new(-2, 0), "up")],
        "",
        None,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.message.contains("does not point out of the box"))
    );

    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new("a", GridPoint::new(-2, 0), "right")],
        "",
        None,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.message.contains("does not point out of the box"))
    );

    // 8. Invalid pin direction
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new("a", GridPoint::new(-2, 0), "northeast")],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("invalid direction")));

    // 9. Drawn box not min < max, and leaving origin outside
    let err = drawn(GridPoint::new(2, -2), GridPoint::new(-2, 2), &[], "", None).unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.message.contains("strictly above and to the left"))
    );

    let err = drawn(GridPoint::new(1, 1), GridPoint::new(4, 4), &[], "", None).unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("origin (0, 0)")));

    // 10. Outline size odd or too small
    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            size: Some((5, 4)),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("even")));

    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into()), Some("y".into())],
            size: Some((4, 4)), // needs height 6
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|e| e.message.contains("smaller than the minimum"))
    );

    // 11. Artwork outside subset (drawn & outline)
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[],
        r#"<rect x="-1" y="-1" width="2" height="2" fill="red"/>"#,
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("`fill`")));

    let err = build_outline(
        &OutlineSpec {
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            art: Some(r#"<script/>"#.into()),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("<script>")));

    // 12. Invalid pin identifier (`bad.name`)
    let err = drawn(
        GridPoint::new(-2, -2),
        GridPoint::new(2, 2),
        &[SymbolPinSpec::new(
            "bad.name",
            GridPoint::new(-2, 0),
            "left",
        )],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("bad.name")));

    // 13. Box min_y = i32::MIN overflow in `drawn` text_room placement
    let err = drawn(
        GridPoint::new(-2, i32::MIN),
        GridPoint::new(2, 2),
        &[],
        "",
        None,
    )
    .unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("overflow")));
}

#[test]
fn differential_triangle_keeps_box_footprint_and_non_crossing_stubs() {
    let ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("outp", PortDirection::Output, PortRole::Signal),
        PortSpec::new("outn", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("clk", PortDirection::Input, PortRole::Clock),
        PortSpec::new("ibias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let spec = OutlineSpec {
        kind: OutlineKind::Triangle,
        left: vec![Some("inp".into()), Some("inn".into())],
        right: vec![Some("outp".into()), Some("outn".into())],
        top: vec![Some("vdd".into()), Some("clk".into())],
        bottom: vec![Some("ibias".into()), Some("vss".into())],
        size: None,
        names: BTreeMap::new(),
        label: None,
        art: None,
    };

    let sym = build_outline(&spec, &ports).expect("differential triangle builds cleanly");
    let b = GridBox::from_proto(sym.r#box.as_option().unwrap());
    // Must preserve the exact 6x6 box and pin locations of a box or trapezoid
    // with the same side lists so switching outline kind moves no parent wire.
    assert_eq!(b, GridBox::new(-3, -3, 3, 3));
    let mut box_spec = spec.clone();
    box_spec.kind = OutlineKind::Box;
    let box_sym = build_outline(&box_spec, &ports).expect("box outline builds");
    assert_eq!(
        sym.r#box, box_sym.r#box,
        "triangle and box must share identical box"
    );
    let tri_pin_coords: Vec<(&str, GridPoint)> = sym
        .pins
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                GridPoint::from_proto(p.at.as_option().unwrap()),
            )
        })
        .collect();
    let box_pin_coords: Vec<(&str, GridPoint)> = box_sym
        .pins
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                GridPoint::from_proto(p.at.as_option().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        tri_pin_coords, box_pin_coords,
        "triangle and box must share identical pin locations"
    );

    // Extract every segment of every pin stub (both straight `Line` and bent
    // `Polyline`) and verify zero crossings or touches between distinct stubs!
    let mut stub_segments = Vec::new();
    for (idx, s) in sym.shapes.iter().enumerate() {
        if s.css_class != "pin" {
            continue;
        }
        match &s.kind {
            Some(shape::Kind::Line(line)) => {
                let p1 = line.from.as_option().unwrap();
                let p2 = line.to.as_option().unwrap();
                stub_segments.push((idx, (p1.x, p1.y), (p2.x, p2.y)));
            }
            Some(shape::Kind::Polyline(poly)) => {
                for w in poly.points.windows(2) {
                    stub_segments.push((idx, (w[0].x, w[0].y), (w[1].x, w[1].y)));
                }
            }
            _ => {}
        }
    }
    assert!(stub_segments.len() >= 10);
    for &(id_a, a1, a2) in &stub_segments {
        for &(id_b, b1, b2) in &stub_segments {
            if id_a >= id_b {
                continue;
            }
            // Orthogonal segment intersection / touch test.
            let ax0 = a1.0.min(a2.0);
            let ax1 = a1.0.max(a2.0);
            let ay0 = a1.1.min(a2.1);
            let ay1 = a1.1.max(a2.1);
            let bx0 = b1.0.min(b2.0);
            let bx1 = b1.0.max(b2.0);
            let by0 = b1.1.min(b2.1);
            let by1 = b1.1.max(b2.1);
            let touches =
                ax0 <= bx1 + 1e-9 && bx0 <= ax1 + 1e-9 && ay0 <= by1 + 1e-9 && by0 <= ay1 + 1e-9;
            assert!(
                !touches,
                "stub {id_a} ({a1:?}->{a2:?}) crosses or touches stub {id_b} ({b1:?}->{b2:?})"
            );
        }
    }

    // Also verify a 6x10 triangle with 4 right pins and 2 top + 2 bottom pins
    // that mixes straight inner right stubs (`(3,-1)->(1.2,-1)`) and bent outer
    // right stubs (`(3,-3)->(1.1,-3)->...`): box stays 6x10 and zero stubs
    // cross or touch!
    let tall_ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("o1", PortDirection::Output, PortRole::Signal),
        PortSpec::new("o2", PortDirection::Output, PortRole::Signal),
        PortSpec::new("o3", PortDirection::Output, PortRole::Signal),
        PortSpec::new("o4", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("clk", PortDirection::Input, PortRole::Clock),
        PortSpec::new("ibias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let tall_spec = OutlineSpec {
        kind: OutlineKind::Triangle,
        left: vec![Some("inp".into()), Some("inn".into())],
        right: vec![
            Some("o1".into()),
            Some("o2".into()),
            Some("o3".into()),
            Some("o4".into()),
        ],
        top: vec![Some("vdd".into()), Some("clk".into())],
        bottom: vec![Some("ibias".into()), Some("vss".into())],
        size: None,
        names: BTreeMap::new(),
        label: None,
        art: None,
    };
    let tall_sym = build_outline(&tall_spec, &tall_ports).expect("6x10 mixed-stub triangle builds");
    assert_eq!(
        GridBox::from_proto(tall_sym.r#box.as_option().unwrap()),
        GridBox::new(-3, -5, 3, 5)
    );
    let mut tall_segs = Vec::new();
    let mut has_straight_right = false;
    let mut has_bent_right = false;
    for (idx, s) in tall_sym.shapes.iter().enumerate() {
        if s.css_class != "pin" {
            continue;
        }
        match &s.kind {
            Some(shape::Kind::Line(line)) => {
                let p1 = line.from.as_option().unwrap();
                let p2 = line.to.as_option().unwrap();
                if (p1.y - p2.y).abs() < 1e-9 && p1.x.max(p2.x) > 2.5 {
                    has_straight_right = true;
                }
                tall_segs.push((idx, (p1.x, p1.y), (p2.x, p2.y)));
            }
            Some(shape::Kind::Polyline(poly)) => {
                has_bent_right = true;
                for w in poly.points.windows(2) {
                    tall_segs.push((idx, (w[0].x, w[0].y), (w[1].x, w[1].y)));
                }
            }
            _ => {}
        }
    }
    assert!(
        has_straight_right && has_bent_right,
        "6x10 triangle must mix straight inner and bent outer right stubs"
    );
    for &(id_a, a1, a2) in &tall_segs {
        for &(id_b, b1, b2) in &tall_segs {
            if id_a >= id_b {
                continue;
            }
            let touches = a1.0.min(a2.0) <= b1.0.max(b2.0) + 1e-9
                && b1.0.min(b2.0) <= a1.0.max(a2.0) + 1e-9
                && a1.1.min(a2.1) <= b1.1.max(b2.1) + 1e-9
                && b1.1.min(b2.1) <= a1.1.max(a2.1) + 1e-9;
            assert!(
                !touches,
                "tall triangle stub {id_a} ({a1:?}->{a2:?}) crosses/touches stub {id_b} ({b1:?}->{b2:?})"
            );
        }
    }
}

#[test]
fn validate_symbol_refuses_corrupt_proto_payloads() {
    use buffa::{EnumValue, MessageField};

    let valid = nmos_symbol();

    // Missing text_room
    let mut s = valid.clone();
    s.text_room = MessageField::none();
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("text_room"))
    );

    // Invalid (degenerate) text_room
    let mut s = valid.clone();
    s.text_room = MessageField::some(GridBox::new(5, 2, 1, 2).to_proto());
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("text_room"))
    );

    // Missing pin.at
    let mut s = valid.clone();
    s.pins[0].at = MessageField::none();
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("missing its `at`"))
    );

    // Invalid shape css_class
    let mut s = valid.clone();
    s.shapes[0].css_class = "neon".to_string();
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("css_class"))
    );

    // Empty path shape
    let mut s = valid.clone();
    s.shapes.push(proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Path(Box::new(proto::Path {
            segments: vec![],
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("must not be empty"))
    );

    // Empty polyline (< 2 points) & polygon (< 3 points)
    let mut s = valid.clone();
    s.shapes.push(proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Polyline(Box::new(proto::Polyline {
            points: vec![],
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(validate_symbol(&s, None).is_err());

    let mut s = valid.clone();
    s.shapes.push(proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Polygon(Box::new(proto::Polygon {
            points: vec![],
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(validate_symbol(&s, None).is_err());

    // Non-positive circle radius & non-finite rect far corner
    let mut s = valid.clone();
    s.shapes.push(proto::Shape {
        css_class: "mark".to_string(),
        kind: Some(shape::Kind::Circle(Box::new(proto::Circle {
            cx: 0.0,
            cy: 0.0,
            r: 0.0,
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(validate_symbol(&s, None).is_err());

    let mut s = valid.clone();
    s.shapes.push(proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Rect(Box::new(proto::Rect {
            x: 1e308,
            y: 0.0,
            width: 1e308,
            height: 1.0,
            ..Default::default()
        }))),
        ..Default::default()
    });
    assert!(validate_symbol(&s, None).is_err());

    // Unspecified TextAnchor on SymbolText & non-finite text coord
    let mut s = valid.clone();
    s.texts.push(proto::SymbolText {
        x: 0.0,
        y: 0.0,
        anchor: EnumValue::from(proto::TextAnchor::TEXT_ANCHOR_UNSPECIFIED),
        text: "+".to_string(),
        css_class: "label".to_string(),
        ..Default::default()
    });
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("text anchor"))
    );

    let mut s = valid;
    s.texts.push(proto::SymbolText {
        x: f64::NAN,
        y: 0.0,
        anchor: EnumValue::from(proto::TextAnchor::MIDDLE),
        text: "+".to_string(),
        css_class: "label".to_string(),
        ..Default::default()
    });
    assert!(
        validate_symbol(&s, None)
            .unwrap_err()
            .iter()
            .any(|e| e.message.contains("non-finite"))
    );
}

#[test]
fn outline_interior_label_builds_and_validates() {
    let ports = vec![
        PortSpec::new("a", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
    ];
    let box_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            label: Some("BUF".into()),
            ..Default::default()
        },
        &ports,
    )
    .expect("box with label builds");
    assert_eq!(box_sym.texts.len(), 1);
    assert_eq!(box_sym.texts[0].text, "BUF");
    assert_eq!(box_sym.texts[0].css_class, "label");
    assert_eq!(box_sym.texts[0].x, 0.0);

    let tri_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Triangle,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            size: Some((6, 6)),
            label: Some("A".into()),
            ..Default::default()
        },
        &ports,
    )
    .expect("triangle with label builds");
    assert_eq!(tri_sym.texts.len(), 1);
    assert_eq!(tri_sym.texts[0].text, "A");
    assert!((tri_sym.texts[0].x + 0.4).abs() < 1e-9);

    let blank = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            label: Some("   ".into()),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(blank.iter().any(|e| e.message.contains("label")));

    let newline = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            label: Some("A\nB".into()),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(newline.iter().any(|e| e.message.contains("control")));

    // XML 1.0 non-characters (such as U+FFFF) must be refused on outline
    // label, outline pin display names, and raw SymbolText / SymbolPin text.
    let bad_label = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            label: Some("A\u{ffff}B".into()),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(bad_label.iter().any(|e| e.message.contains("XML 1.0")));

    let bad_pin_name = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("a".into())],
            right: vec![Some("y".into())],
            names: BTreeMap::from([("a".into(), "in\u{ffff}".into())]),
            ..Default::default()
        },
        &ports,
    )
    .unwrap_err();
    assert!(bad_pin_name.iter().any(|e| e.message.contains("XML 1.0")));

    let mut bad_raw = box_sym.clone();
    bad_raw.texts[0].text = "BAD\u{ffff}".to_string();
    let err = validate_symbol(&bad_raw, None).unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("XML 1.0")));

    let mut bad_raw_pin = box_sym.clone();
    bad_raw_pin.pins[0].has_label = true;
    bad_raw_pin.pins[0].label = "P\u{fffe}".to_string();
    let err = validate_symbol(&bad_raw_pin, None).unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("XML 1.0")));

    // Hidden pin labels (`has_label = false`) are also validated so a symbol
    // accepted here can never fail SVG XML checks downstream.
    let mut bad_hidden_pin = box_sym;
    bad_hidden_pin.pins[0].has_label = false;
    bad_hidden_pin.pins[0].label = "P\u{ffff}".to_string();
    let err = validate_symbol(&bad_hidden_pin, None).unwrap_err();
    assert!(err.iter().any(|e| e.message.contains("XML 1.0")));
}

#[test]
fn mosfet_centered_arrows_and_implicit_bulk_symbols() {
    let find_fill_polygon = |sym: &proto::Symbol| -> Vec<(f64, f64)> {
        sym.shapes
            .iter()
            .find_map(|s| {
                if s.css_class != "fill" {
                    return None;
                }
                match &s.kind {
                    Some(shape::Kind::Polygon(poly)) => {
                        Some(poly.points.iter().map(|p| (p.x, p.y)).collect())
                    }
                    _ => None,
                }
            })
            .expect("MOSFET symbol must contain a filled arrow polygon")
    };

    let nmos_4t = nmos_symbol();
    let pmos_4t = pmos_symbol();
    let nmos_3t = nmos_implicit_bulk_symbol();
    let pmos_3t = pmos_implicit_bulk_symbol();

    // Option B centered bold arrows on MOSFETs (4-terminal and 3-terminal) and
    // matching 0.62 × 0.50 bold emitter arrows on BJTs.
    let expected_nmos_arrow = vec![(-0.24, 0.85), (-0.86, 0.6), (-0.86, 1.1)];
    let expected_pmos_arrow = vec![(-0.86, -0.85), (-0.24, -1.1), (-0.24, -0.6)];
    let expected_npn_arrow = vec![(-0.208, 0.887), (-0.872, 0.809), (-0.632, 0.37)];
    let expected_pnp_arrow = vec![(-0.822, -0.552), (-0.398, -1.068), (-0.158, -0.629)];
    assert_eq!(find_fill_polygon(&nmos_4t), expected_nmos_arrow);
    assert_eq!(find_fill_polygon(&nmos_3t), expected_nmos_arrow);
    assert_eq!(find_fill_polygon(&pmos_4t), expected_pmos_arrow);
    assert_eq!(find_fill_polygon(&pmos_3t), expected_pmos_arrow);
    assert_eq!(find_fill_polygon(&npn_symbol()), expected_npn_arrow);
    assert_eq!(find_fill_polygon(&pnp_symbol()), expected_pnp_arrow);

    // Verify geometric arrowhead dimensions (0.62 long × 0.50 wide), axis
    // alignment, and visual clearance from the channel/base bar (`x = -1.1`)
    // and vertical drain/source/emitter elbow (`x = 0.0`) across all transistor
    // symbols.
    let assert_arrow_metrics =
        |name: &str, pts: &[(f64, f64)], arm_a: (f64, f64), arm_b: (f64, f64)| {
            assert_eq!(pts.len(), 3, "{name} arrow must be a triangle");
            let (tip, b1, b2) = (pts[0], pts[1], pts[2]);
            let base_mid = ((b1.0 + b2.0) * 0.5, (b1.1 + b2.1) * 0.5);
            let len = (tip.0 - base_mid.0).hypot(tip.1 - base_mid.1);
            let width = (b1.0 - b2.0).hypot(b1.1 - b2.1);
            assert!(
                (len - 0.62).abs() < 0.005,
                "{name} arrow length {len:.4} must match 0.62"
            );
            assert!(
                (width - 0.50).abs() < 0.005,
                "{name} arrow width {width:.4} must match 0.50"
            );
            // Both tip and base midpoint must lie on the emitter/source arm line.
            let arm_dx = arm_b.0 - arm_a.0;
            let arm_dy = arm_b.1 - arm_a.1;
            let arm_len = arm_dx.hypot(arm_dy);
            for (label, p) in [("tip", tip), ("base_mid", base_mid)] {
                let perp_dist =
                    ((p.0 - arm_a.0) * arm_dy - (p.1 - arm_a.1) * arm_dx).abs() / arm_len;
                assert!(
                    perp_dist < 0.005,
                    "{name} {label} deviates {perp_dist:.4} from its arm line"
                );
            }
            // Keep visible breathing room from the vertical bar (`x = -1.1`) and
            // vertical lead (`x = 0.0`).
            for &(x, _) in pts {
                assert!(
                    x > -1.1 + 0.15 && x < -0.15,
                    "{name} arrow vertex x={x:.3} crowds the bar or elbow"
                );
            }
        };
    assert_arrow_metrics("nmos", &expected_nmos_arrow, (-1.1, 0.85), (0.0, 0.85));
    assert_arrow_metrics("pmos", &expected_pmos_arrow, (-1.1, -0.85), (0.0, -0.85));
    assert_arrow_metrics("npn", &expected_npn_arrow, (-1.1, 0.4), (0.0, 1.0));
    assert_arrow_metrics("pnp", &expected_pnp_arrow, (-1.1, -0.4), (0.0, -1.0));

    // Implicit-bulk/body lookup helpers apply to NMOS, PMOS, and PDK resistors.
    let res_3t = resistor_symbol();
    let res_2t = resistor_implicit_body_symbol();
    assert_eq!(
        implicit_bulk_symbol_id(DeviceKind::Nmos),
        Some("device:nmos_3t")
    );
    assert_eq!(
        implicit_bulk_symbol_id(DeviceKind::Pmos),
        Some("device:pmos_3t")
    );
    assert_eq!(
        implicit_bulk_symbol_id(DeviceKind::Resistor),
        Some("device:resistor_2t")
    );
    assert_eq!(implicit_bulk_symbol_id(DeviceKind::Capacitor), None);
    assert_eq!(
        implicit_bulk_symbol(DeviceKind::Nmos),
        Some(nmos_3t.clone())
    );
    assert_eq!(
        implicit_bulk_symbol(DeviceKind::Pmos),
        Some(pmos_3t.clone())
    );
    assert_eq!(
        implicit_bulk_symbol(DeviceKind::Resistor),
        Some(res_2t.clone())
    );
    assert_eq!(implicit_bulk_symbol(DeviceKind::Capacitor), None);

    validate_symbol(&res_2t, Some(&["a", "b", "body"])).expect("2-terminal PDK resistor valid");
    assert_eq!(
        GridBox::from_proto(res_2t.r#box.as_option().unwrap()),
        GridBox::new(-1, -2, 1, 2)
    );
    assert_eq!(
        GridBox::from_proto(res_2t.text_room.as_option().unwrap()),
        GridBox::new(1, -2, 5, 2)
    );
    assert_eq!(
        res_2t.shapes.len() + 2,
        res_3t.shapes.len(),
        "2-terminal resistor omits only the body arrow polygon and pin stub"
    );
    let body_pin = res_2t
        .pins
        .iter()
        .find(|p| p.name == "body")
        .expect("body pin preserved for connectivity and tooltips");
    assert_eq!(
        GridPoint::from_proto(body_pin.at.as_option().unwrap()),
        GridPoint::new(0, 0)
    );
    assert_eq!(
        Direction::from_proto(body_pin.direction.as_known().unwrap()),
        Some(Direction::Right)
    );

    // Compact 3-terminal boxes, text rooms, omitted bulk stroke, and retained
    // `b` pin at (0, 0) dir Right.
    for (sym_3t, sym_4t, expected_pins) in [
        (&nmos_3t, &nmos_4t, &["d", "g", "s", "b"][..]),
        (&pmos_3t, &pmos_4t, &["s", "g", "d", "b"][..]),
    ] {
        validate_symbol(sym_3t, Some(expected_pins)).expect("3-terminal MOSFET symbol valid");
        assert_eq!(
            GridBox::from_proto(sym_3t.r#box.as_option().unwrap()),
            GridBox::new(-2, -2, 0, 2)
        );
        assert_eq!(
            GridBox::from_proto(sym_3t.text_room.as_option().unwrap()),
            GridBox::new(0, -2, 3, 2)
        );
        assert_eq!(
            sym_3t.shapes.len() + 1,
            sym_4t.shapes.len(),
            "3-terminal symbol omits only the horizontal bulk pin line"
        );
        let b_pin = sym_3t
            .pins
            .iter()
            .find(|p| p.name == "b")
            .expect("b pin preserved for connectivity and tooltips");
        assert_eq!(
            GridPoint::from_proto(b_pin.at.as_option().unwrap()),
            GridPoint::new(0, 0)
        );
        assert_eq!(
            Direction::from_proto(b_pin.direction.as_known().unwrap()),
            Some(Direction::Right)
        );
        let decoded = proto::Symbol::decode_from_slice(&sym_3t.encode_to_vec())
            .expect("3t symbol round-trips proto");
        assert_eq!(decoded, *sym_3t);
    }
}

/// Each pin's name, place, direction and sign, where it has one.
fn pins_of(symbol: &proto::Symbol) -> Vec<(String, GridPoint, Direction, Option<String>)> {
    symbol
        .pins
        .iter()
        .map(|pin| {
            (
                pin.name.clone(),
                GridPoint::from_proto(pin.at.as_option().expect("its place")),
                Direction::from_proto(pin.direction.as_known().expect("its direction"))
                    .expect("a direction"),
                pin.has_label.then(|| pin.label.clone()),
            )
        })
        .collect()
}

#[test]
fn a_switch_and_the_controlled_sources_have_their_signed_control_on_the_left() {
    let signed = |name: &str, x: i32, y: i32, direction: Direction, sign: Option<&str>| {
        (
            name.to_string(),
            GridPoint::new(x, y),
            direction,
            sign.map(String::from),
        )
    };
    // The contact's ends where a resistor's are, the output's where a
    // source's are, and the control where a MOSFET's gate is, either side
    // of it.
    assert_eq!(
        pins_of(&switch_symbol()),
        [
            signed("a", 0, -2, Direction::Up, None),
            signed("b", 0, 2, Direction::Down, None),
            signed("cp", -2, -1, Direction::Left, None),
            signed("cn", -2, 1, Direction::Left, None),
        ]
    );
    for symbol in [vcvs_symbol(), vccs_symbol()] {
        assert_eq!(
            pins_of(&symbol),
            [
                signed("p", 0, -2, Direction::Up, None),
                signed("n", 0, 2, Direction::Down, None),
                signed("cp", -2, -1, Direction::Left, None),
                signed("cn", -2, 1, Direction::Left, None),
            ]
        );
    }
    // A dependent source's diamond, of a vcvs with its output's signs and
    // of a vccs with its arrow; the switch's open blade.
    let diamond = |symbol: &proto::Symbol| {
        symbol.shapes.iter().any(|shape| {
            matches!(&shape.kind, Some(shape::Kind::Polygon(polygon)) if polygon.points.len() == 4)
        })
    };
    assert!(diamond(&vcvs_symbol()) && diamond(&vccs_symbol()));
    assert!(!diamond(&switch_symbol()));
    // Its control's signs between its pins, `+` above `−`, as an
    // amplifier's inputs; a vcvs's output's inside its diamond.
    let signs = |symbol: &proto::Symbol| -> Vec<(String, f64, f64)> {
        symbol
            .texts
            .iter()
            .map(|text| (text.text.clone(), text.x, text.y))
            .collect()
    };
    let control = [
        ("+".to_string(), -1.6, -0.42),
        ("\u{2212}".to_string(), -1.6, 0.42),
    ];
    assert_eq!(
        signs(&vcvs_symbol()),
        [
            ("+".to_string(), 0.0, -0.42),
            ("\u{2212}".to_string(), 0.0, 0.42),
            control[0].clone(),
            control[1].clone(),
        ]
    );
    assert_eq!(signs(&vccs_symbol()), control);
    assert_eq!(signs(&switch_symbol()), control);
    for kind in [DeviceKind::Switch, DeviceKind::Vcvs, DeviceKind::Vccs] {
        assert_eq!(implicit_bulk_symbol(kind), None);
        assert_eq!(implicit_bulk_symbol_id(kind), None);
        assert_eq!(kind.pin_names().len(), 4);
        let names: Vec<String> = device_symbol(kind)
            .pins
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, kind.pin_names());
    }
}
