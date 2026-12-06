// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical showcase scenes for step 2 of `docs/proposals/done/schematic_geometry.md`:
//!
//! 1. `devices_orientations`: all 14 built-in device symbols across all 8 flip × turn orientations.
//! 2. `outlines_orientations`: `box`, `triangle`, and `trapezoid` outlines across all 8 orientations.
//! 3. `example_symbols`: amplifier, clocked comparator, drawn inverter, and multiplexer symbols.
//! 4. `wires_and_annotations`: wire crossing, 3-way & 4-way junctions, labels on all 4 sides,
//!    upright & elbow supply/ground labels, interior-pin stubs, and flags in all 4 directions.
//! 5. `ota`: complete 5-transistor OTA (`blocks/ota/ota.schi`), resolved via
//!    `schematic_geometry::resolve` with 0 errors and 0 style notes.

#![deny(missing_docs)]

use std::collections::BTreeMap;

use buffa::{EnumValue, MessageField};
use scene_rust_proto::ledare::schematic::{NamedSymbol, ResolvedPin, Scene, ScenePart};
use schematic_geometry::{
    DeviceKind, Direction, GridBox, GridPoint, LabelAt, LabelInput, OutlineKind, OutlineSpec,
    PairInput, PairKind, PartInput, PartKind, PinRef, PortAt, PortDirection, PortInput, PortRole,
    PortSpec, SceneInput, SymbolPinSpec, Track, Transform, Turn, WireInput, WireStep,
    build_outline, device_symbol, device_symbol_id, drawn, resolve,
};
use symbol_rust_proto::ledare::schematic::Symbol;

/// The 8 `(flip, turn_degrees, suffix)` orientations in deterministic display
/// order.
const ORIENTATIONS: [(bool, i32, &str); 8] = [
    (false, 0, "0"),
    (true, 0, "f0"),
    (false, 90, "90"),
    (true, 90, "f90"),
    (false, 180, "180"),
    (true, 180, "f180"),
    (false, 270, "270"),
    (true, 270, "f270"),
];

/// Builds a standalone showcase [`ScenePart`] from a resolved [`Symbol`].
#[allow(clippy::too_many_arguments)]
fn standalone_part(
    name: &str,
    kind: &str,
    symbol_id: &str,
    sym: &Symbol,
    at: GridPoint,
    flip: bool,
    turn_deg: i32,
    device_class: &str,
    size_text: &str,
    child_module: &str,
    doc: &str,
) -> ScenePart {
    let tf = Transform::new(at, flip, Turn::from_degrees(turn_deg).expect("valid turn"));
    let base_box = GridBox::from_proto(sym.r#box.as_option().expect("symbol box"));
    let base_tr = GridBox::from_proto(sym.text_room.as_option().expect("symbol text_room"));
    let box_world = tf.apply_box(base_box).expect("world box");
    let tr_world = tf.apply_box(base_tr).expect("world text_room");
    let pins = sym
        .pins
        .iter()
        .map(|p| {
            let local_at = GridPoint::from_proto(p.at.as_option().expect("pin at"));
            let local_dir =
                Direction::from_proto(p.direction.as_known().expect("pin dir")).expect("known dir");
            ResolvedPin {
                name: p.name.clone(),
                at: MessageField::some(tf.apply_grid(local_at).expect("pin world").to_proto()),
                direction: EnumValue::from(tf.apply_direction(local_dir).to_proto()),
                net: String::new(),
                ..Default::default()
            }
        })
        .collect();
    ScenePart {
        name: name.to_string(),
        kind: kind.to_string(),
        symbol_id: symbol_id.to_string(),
        at: MessageField::some(at.to_proto()),
        flip,
        turn: turn_deg,
        r#box: MessageField::some(box_world.to_proto()),
        text_room: MessageField::some(tr_world.to_proto()),
        pins,
        device_class: device_class.to_string(),
        size_text: size_text.to_string(),
        size_formula: String::new(),
        child_module: child_module.to_string(),
        doc: doc.to_string(),
        ..Default::default()
    }
}

fn named_symbols(map: BTreeMap<String, Symbol>) -> Vec<NamedSymbol> {
    map.into_iter()
        .map(|(id, sym)| NamedSymbol {
            id,
            symbol: MessageField::some(sym),
            ..Default::default()
        })
        .collect()
}

/// Showcase 1: all 14 built-in device symbols (7 PDK devices + 7 ideal bench
/// elements) across all 8 flip × turn orientations.
pub fn devices_orientations_scene() -> Scene {
    let rows: [(DeviceKind, &str, &str, &str); 14] = [
        (DeviceKind::Nmos, "MN", "core", "2µ/0.5µ"),
        (DeviceKind::Pmos, "MP", "core", "4µ/0.5µ"),
        (DeviceKind::Npn, "QN", "npn", "1×"),
        (DeviceKind::Pnp, "QP", "pnp", "1×"),
        (DeviceKind::Resistor, "R", "poly_high", "10kΩ"),
        (DeviceKind::Capacitor, "C", "mim", "1.2pF"),
        (DeviceKind::Diode, "D", "ndiode", "2µ×2µ"),
        (DeviceKind::Vsource, "V", "", "1.8V"),
        (DeviceKind::Isource, "I", "", "20µA"),
        (DeviceKind::Inductor, "L", "", "10nH"),
        (DeviceKind::IdealResistor, "RL", "", "50Ω"),
        (DeviceKind::Switch, "SW", "", "1kΩ/1TΩ"),
        (DeviceKind::Vcvs, "E", "", "1V/V"),
        (DeviceKind::Vccs, "G", "", "1mS"),
    ];

    let mut symbols = BTreeMap::new();
    let mut parts = Vec::new();

    for (row_idx, (kind, prefix, dev_class, size_text)) in rows.iter().enumerate() {
        let sym_id = device_symbol_id(*kind).to_string();
        let sym = device_symbol(*kind);
        symbols.insert(sym_id.clone(), sym.clone());
        let y = 8 + (row_idx as i32) * 12;

        for (col_idx, &(flip, turn_deg, suffix)) in ORIENTATIONS.iter().enumerate() {
            let x = 8 + (col_idx as i32) * 13;
            let name = format!("{prefix}_{suffix}");
            let doc = format!(
                "{} (flip={}, turn={}°)",
                kind.as_str(),
                if flip { "true" } else { "false" },
                turn_deg
            );
            parts.push(standalone_part(
                &name,
                kind.as_str(),
                &sym_id,
                &sym,
                GridPoint::new(x, y),
                flip,
                turn_deg,
                dev_class,
                size_text,
                "",
                &doc,
            ));
        }
    }

    Scene {
        module: "devices_orientations".into(),
        doc: "Built-in device symbols across all 8 flip × turn orientations.".into(),
        symbols: named_symbols(symbols),
        parts,
        ..Default::default()
    }
}

/// Showcase 2: `box`, `triangle`, and `trapezoid` outlines across all 8
/// flip × turn orientations with upright pin labels and artwork texts.
pub fn outlines_orientations_scene() -> Scene {
    let box_ports = vec![
        PortSpec::new("in", PortDirection::Input, PortRole::Signal),
        PortSpec::new("bias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("out", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let box_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Box,
            left: vec![Some("in".into()), Some("bias".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: None,
            names: BTreeMap::new(),
            label: None,
            art: Some(r#"<text x="0" y="0" text-anchor="middle" class="label">BUF</text>"#.into()),
        },
        &box_ports,
    )
    .expect("box outline valid");

    let tri_ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("out", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let tri_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Triangle,
            left: vec![Some("inp".into()), Some("inn".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: None,
            names: BTreeMap::from([
                ("inp".into(), "+".into()),
                ("inn".into(), "\u{2212}".into()),
            ]),
            label: None,
            art: Some(r#"<text x="-0.4" y="0" text-anchor="middle" class="mark">A</text>"#.into()),
        },
        &tri_ports,
    )
    .expect("triangle outline valid");

    let trap_ports = vec![
        PortSpec::new("d0", PortDirection::Input, PortRole::Signal),
        PortSpec::new("d1", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
        PortSpec::new("sel", PortDirection::Input, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let trap_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Trapezoid,
            left: vec![Some("d0".into()), Some("d1".into())],
            right: vec![Some("y".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("sel".into()), Some("vss".into())],
            size: None,
            names: BTreeMap::new(),
            label: None,
            art: Some(r#"<text x="0" y="0" text-anchor="middle" class="label">MUX</text>"#.into()),
        },
        &trap_ports,
    )
    .expect("trapezoid outline valid");

    let rows: [(&str, &str, &str, Symbol); 3] = [
        ("module:demo_box", "XB", "box", box_sym),
        ("module:demo_triangle", "XT", "triangle", tri_sym),
        ("module:demo_trapezoid", "XM", "trapezoid", trap_sym),
    ];

    let mut symbols = BTreeMap::new();
    let mut parts = Vec::new();

    for (row_idx, (sym_id, prefix, module_name, sym)) in rows.into_iter().enumerate() {
        symbols.insert(sym_id.to_string(), sym.clone());
        let y = 8 + (row_idx as i32) * 14;
        for (col_idx, &(flip, turn_deg, suffix)) in ORIENTATIONS.iter().enumerate() {
            let x = 8 + (col_idx as i32) * 14;
            let name = format!("{prefix}_{suffix}");
            let doc = format!(
                "{module_name} outline (flip={}, turn={}°)",
                if flip { "true" } else { "false" },
                turn_deg
            );
            parts.push(standalone_part(
                &name,
                "instance",
                sym_id,
                &sym,
                GridPoint::new(x, y),
                flip,
                turn_deg,
                "",
                "",
                module_name,
                &doc,
            ));
        }
    }

    Scene {
        module: "outlines_orientations".into(),
        doc: "Box, triangle, and trapezoid outlines across all 8 orientations.".into(),
        symbols: named_symbols(symbols),
        parts,
        ..Default::default()
    }
}

/// Builds the guide's drawn inverter symbol (proposal lines 320-333).
pub fn guide_inverter_symbol() -> Symbol {
    drawn(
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
    .expect("guide inverter symbol valid")
}

/// Showcase 3: the 4 guide example block symbols (amplifier, clocked
/// comparator, drawn inverter, and multiplexer).
pub fn example_symbols_scene() -> Scene {
    // 1. Amplifier (`triangle` with `inp`/`inn` named `+`/`−`, `out`, `vdd`, `ibias`/`vss`)
    let amp_ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("out", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("ibias", PortDirection::Input, PortRole::Bias),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let amp_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Triangle,
            left: vec![Some("inp".into()), Some("inn".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("ibias".into()), Some("vss".into())],
            size: None,
            names: BTreeMap::from([
                ("inp".into(), "+".into()),
                ("inn".into(), "\u{2212}".into()),
            ]),
            label: None,
            art: None,
        },
        &amp_ports,
    )
    .expect("amplifier symbol valid");

    // 2. Clocked comparator (`triangle` with clock wedge + hysteresis mark in `art`,
    //    `inp`/`clk`/`inn`, `outp`/`outn`, `vdd`/`vss`)
    let cmp_ports = vec![
        PortSpec::new("inp", PortDirection::Input, PortRole::Signal),
        PortSpec::new("clk", PortDirection::Input, PortRole::Clock),
        PortSpec::new("inn", PortDirection::Input, PortRole::Signal),
        PortSpec::new("outp", PortDirection::Output, PortRole::Signal),
        PortSpec::new("outn", PortDirection::Output, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let cmp_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Triangle,
            left: vec![Some("inp".into()), Some("clk".into()), Some("inn".into())],
            right: vec![Some("outp".into()), Some("outn".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: Some((8, 8)),
            names: BTreeMap::from([
                ("inp".into(), "+".into()),
                ("inn".into(), "\u{2212}".into()),
                ("clk".into(), String::new()),
            ]),
            label: None,
            art: Some(
                r#"
                    <polyline points="-3,-0.45 -2.2,0 -3,0.45" class="mark"/>
                    <path d="M-1.1 0.55 H-0.2 L0.15 -0.55 H1.0 M-0.55 0.55 L-0.2 -0.55" class="thin"/>
                "#
                .into(),
            ),
        },
        &cmp_ports,
    )
    .expect("comparator symbol valid");

    // 3. Drawn inverter (triangle + inversion bubble + interior `vdd`/`vss` pins)
    let inv_sym = guide_inverter_symbol();

    // 4. Multiplexer (`trapezoid` with data inputs left, output right, select
    //    bottom, supplies top/bottom)
    let mux_ports = vec![
        PortSpec::new("d0", PortDirection::Input, PortRole::Signal),
        PortSpec::new("d1", PortDirection::Input, PortRole::Signal),
        PortSpec::new("y", PortDirection::Output, PortRole::Signal),
        PortSpec::new("sel", PortDirection::Input, PortRole::Signal),
        PortSpec::new("vdd", PortDirection::Inout, PortRole::Supply),
        PortSpec::new("vss", PortDirection::Inout, PortRole::Ground),
    ];
    let mux_sym = build_outline(
        &OutlineSpec {
            kind: OutlineKind::Trapezoid,
            left: vec![Some("d0".into()), Some("d1".into())],
            right: vec![Some("y".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("sel".into()), Some("vss".into())],
            size: None,
            names: BTreeMap::new(),
            label: None,
            art: None,
        },
        &mux_ports,
    )
    .expect("multiplexer symbol valid");

    let mut symbols = BTreeMap::new();
    symbols.insert("module:amplifier".into(), amp_sym.clone());
    symbols.insert("module:comparator".into(), cmp_sym.clone());
    symbols.insert("module:inverter".into(), inv_sym.clone());
    symbols.insert("module:mux2".into(), mux_sym.clone());

    let parts = vec![
        standalone_part(
            "X_amp",
            "instance",
            "module:amplifier",
            &amp_sym,
            GridPoint::new(8, 8),
            false,
            0,
            "",
            "",
            "amplifier",
            "Differential amplifier triangle outline",
        ),
        standalone_part(
            "X_cmp",
            "instance",
            "module:comparator",
            &cmp_sym,
            GridPoint::new(22, 8),
            false,
            0,
            "",
            "",
            "comparator",
            "Clocked comparator with clock wedge and hysteresis mark",
        ),
        standalone_part(
            "X_inv",
            "instance",
            "module:inverter",
            &inv_sym,
            GridPoint::new(8, 20),
            false,
            0,
            "",
            "",
            "inverter",
            "Drawn inverter with inversion bubble and interior supply pins",
        ),
        standalone_part(
            "X_mux",
            "instance",
            "module:mux2",
            &mux_sym,
            GridPoint::new(22, 20),
            false,
            0,
            "",
            "",
            "mux2",
            "2:1 multiplexer trapezoid outline",
        ),
    ];

    Scene {
        module: "example_symbols".into(),
        doc:
            "Guide example block symbols: amplifier, clocked comparator, inverter, and multiplexer."
                .into(),
        symbols: named_symbols(symbols),
        parts,
        ..Default::default()
    }
}

/// Showcase 4: crossings (no dot), 3-way and 4-way junctions (dots), `NET`
/// labels on all 4 sides, upright and elbow `SUPPLY`/`GROUND` labels,
/// interior-pin stubs (label & flag), and `INPUT`/`OUTPUT`/`INOUT` flags in
/// all 4 facing directions.
pub fn wires_and_annotations_scene() -> Scene {
    let inv_sym = guide_inverter_symbol();

    let port = |name: &str, dir: PortDirection, role: PortRole, at: Option<PortAt>| PortInput {
        name: name.into(),
        direction: dir,
        role,
        at,
        no_connect: false,
        source: None,
    };

    let wire = |net: &str, steps: Vec<WireStep>| WireInput {
        net: net.into(),
        steps,
        source: None,
    };

    let lbl_pt = |net: &str, x: i32, y: i32, side: Option<Direction>| LabelInput {
        net: net.into(),
        at: LabelAt::Point(GridPoint::new(x, y)),
        side,
        source: None,
    };

    let lbl_pin = |net: &str, p: &str, pin: &str, side: Option<Direction>| LabelInput {
        net: net.into(),
        at: LabelAt::Pin(PinRef::new(p, pin)),
        side,
        source: None,
    };

    let input = SceneInput {
        module: "wires_and_annotations".into(),
        doc: "Wire crossings, 3-way and 4-way junctions, labels, supplies, grounds, stubs, and port flags.".into(),
        ports: vec![
            // Supplies and ground roles (two of each so MP.b / MN.b stay
            // 4-terminal and showcase right-elbow `vdd` and left-elbow `vss`)
            port("vdd", PortDirection::Inout, PortRole::Supply, None),
            PortInput {
                name: "vdd_aux".into(),
                direction: PortDirection::Inout,
                role: PortRole::Supply,
                at: None,
                no_connect: true,
                source: None,
            },
            port("vss", PortDirection::Inout, PortRole::Ground, None),
            PortInput {
                name: "vss_aux".into(),
                direction: PortDirection::Inout,
                role: PortRole::Ground,
                at: None,
                no_connect: true,
                source: None,
            },
            // Interior-pin flag on X_inv.vss (demonstrates interior-pin stub with flag)
            port(
                "sub_gnd",
                PortDirection::Inout,
                PortRole::Signal,
                Some(PortAt::Pin(PinRef::new("X_inv", "vss"))),
            ),
            // 12 flags: INPUT, OUTPUT, INOUT × Left, Right, Up, Down
            port("in_l", PortDirection::Input, PortRole::Signal, Some(PortAt::Point(GridPoint::new(6, 20)))),
            port("in_r", PortDirection::Input, PortRole::Signal, Some(PortAt::Point(GridPoint::new(18, 20)))),
            port("in_u", PortDirection::Input, PortRole::Signal, Some(PortAt::Point(GridPoint::new(26, 20)))),
            port("in_d", PortDirection::Input, PortRole::Signal, Some(PortAt::Point(GridPoint::new(26, 28)))),
            port("out_l", PortDirection::Output, PortRole::Signal, Some(PortAt::Point(GridPoint::new(6, 25)))),
            port("out_r", PortDirection::Output, PortRole::Signal, Some(PortAt::Point(GridPoint::new(18, 25)))),
            port("out_u", PortDirection::Output, PortRole::Signal, Some(PortAt::Point(GridPoint::new(32, 20)))),
            port("out_d", PortDirection::Output, PortRole::Signal, Some(PortAt::Point(GridPoint::new(32, 28)))),
            port("io_l", PortDirection::Inout, PortRole::Signal, Some(PortAt::Point(GridPoint::new(6, 30)))),
            port("io_r", PortDirection::Inout, PortRole::Signal, Some(PortAt::Point(GridPoint::new(18, 30)))),
            port("io_u", PortDirection::Inout, PortRole::Signal, Some(PortAt::Point(GridPoint::new(38, 20)))),
            port("io_d", PortDirection::Inout, PortRole::Signal, Some(PortAt::Point(GridPoint::new(38, 28)))),
        ],
        parts: vec![
            // PMOS plain: upright `vdd` at `s`, right-elbow `vdd` at `b`
            PartInput {
                name: "MP".into(),
                kind: PartKind::Device(DeviceKind::Pmos),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at: GridPoint::new(38, 6),
                flip: false,
                turn: 0,
                device_class: "core".into(),
                size_text: "2µ/0.5µ".into(),
                size_formula: String::new(),
                child_module: String::new(),
                doc: String::new(),
                source: None,
            },
            // NMOS flipped: upright `vss` at `s`, left-elbow `vss` at `b`
            PartInput {
                name: "MN".into(),
                kind: PartKind::Device(DeviceKind::Nmos),
                symbol_id: None,
                symbol: None,
                expected_ports: None,
                at: GridPoint::new(48, 13),
                flip: true,
                turn: 0,
                device_class: "core".into(),
                size_text: "1µ/0.5µ".into(),
                size_formula: String::new(),
                child_module: String::new(),
                doc: String::new(),
                source: None,
            },
            // Drawn inverter with interior `vdd` label stub (top) and interior `sub_gnd` flag stub (bottom)
            PartInput {
                name: "X_inv".into(),
                kind: PartKind::Instance,
                symbol_id: Some("module:inverter".into()),
                symbol: Some(inv_sym),
                expected_ports: Some(vec!["a".into(), "y".into(), "vdd".into(), "vss".into()]),
                at: GridPoint::new(48, 25),
                flip: false,
                turn: 0,
                device_class: String::new(),
                size_text: String::new(),
                size_formula: String::new(),
                child_module: "inverter".into(),
                doc: String::new(),
                source: None,
            },
        ],
        wires: vec![
            // 1. Crossing of two different nets (`cross_h` and `cross_v`) — NO dot!
            wire("cross_h", vec![WireStep::Point(GridPoint::new(4, 6)), WireStep::Point(GridPoint::new(9, 6))]),
            wire("cross_v", vec![WireStep::Point(GridPoint::new(7, 3)), WireStep::Point(GridPoint::new(7, 9))]),
            // 2. 3-way T-junction (`j3`) — dot at (18, 6)!
            wire("j3", vec![WireStep::Point(GridPoint::new(15, 6)), WireStep::Point(GridPoint::new(21, 6))]),
            wire("j3", vec![WireStep::Point(GridPoint::new(18, 9)), WireStep::Track(Track::Y(6))]),
            // 3. 4-way cross junction (`j4`) — dot at (28, 6)!
            wire("j4", vec![WireStep::Point(GridPoint::new(26, 6)), WireStep::Point(GridPoint::new(30, 6))]),
            wire("j4", vec![WireStep::Point(GridPoint::new(28, 4)), WireStep::Point(GridPoint::new(28, 8))]),
            // 4. Net labels on all 4 sides on a clean bus row y=14
            wire("lbl_side", vec![WireStep::Point(GridPoint::new(6, 14)), WireStep::Point(GridPoint::new(22, 14))]),
            // 5. Connect MP.d (38, 8) down to y(10) and into MN.d (48, 11) from above
            wire("mid", vec![WireStep::Pin(PinRef::new("MP", "d")), WireStep::Track(Track::Y(10)), WireStep::Pin(PinRef::new("MN", "d"))]),
            // 6. Short stubs driving the 12 flags in all 4 facing directions
            wire("in_l", vec![WireStep::Port("in_l".into()), WireStep::Point(GridPoint::new(9, 20))]),
            wire("in_r", vec![WireStep::Point(GridPoint::new(15, 20)), WireStep::Port("in_r".into())]),
            wire("in_u", vec![WireStep::Port("in_u".into()), WireStep::Point(GridPoint::new(26, 22))]),
            wire("in_d", vec![WireStep::Point(GridPoint::new(26, 26)), WireStep::Port("in_d".into())]),
            wire("out_l", vec![WireStep::Port("out_l".into()), WireStep::Point(GridPoint::new(9, 25))]),
            wire("out_r", vec![WireStep::Point(GridPoint::new(15, 25)), WireStep::Port("out_r".into())]),
            wire("out_u", vec![WireStep::Port("out_u".into()), WireStep::Point(GridPoint::new(32, 22))]),
            wire("out_d", vec![WireStep::Point(GridPoint::new(32, 26)), WireStep::Port("out_d".into())]),
            wire("io_l", vec![WireStep::Port("io_l".into()), WireStep::Point(GridPoint::new(9, 30))]),
            wire("io_r", vec![WireStep::Point(GridPoint::new(15, 30)), WireStep::Port("io_r".into())]),
            wire("io_u", vec![WireStep::Port("io_u".into()), WireStep::Point(GridPoint::new(38, 22))]),
            wire("io_d", vec![WireStep::Point(GridPoint::new(38, 26)), WireStep::Port("io_d".into())]),
        ],
        labels: vec![
            // Labels anchoring the crossing & junctions
            lbl_pt("cross_h", 4, 6, Some(Direction::Left)),
            lbl_pt("cross_h", 9, 6, Some(Direction::Right)),
            lbl_pt("cross_v", 7, 3, Some(Direction::Up)),
            lbl_pt("cross_v", 7, 9, Some(Direction::Down)),
            lbl_pt("j3", 15, 6, Some(Direction::Left)),
            lbl_pt("j3", 21, 6, Some(Direction::Right)),
            lbl_pt("j3", 18, 9, Some(Direction::Down)),
            lbl_pt("j4", 26, 6, Some(Direction::Left)),
            lbl_pt("j4", 30, 6, Some(Direction::Right)),
            lbl_pt("j4", 28, 4, Some(Direction::Up)),
            lbl_pt("j4", 28, 8, Some(Direction::Down)),
            // NET labels on all 4 sides
            lbl_pt("lbl_side", 6, 14, Some(Direction::Left)),
            lbl_pt("lbl_side", 11, 14, Some(Direction::Up)),
            lbl_pt("lbl_side", 17, 14, Some(Direction::Down)),
            lbl_pt("lbl_side", 22, 14, Some(Direction::Right)),
            // Supply upright + right-elbow (MP.s, MP.b), Ground upright + left-elbow (MN.s, MN.b)
            lbl_pin("vdd", "MP", "s", None),
            lbl_pin("vdd", "MP", "b", None),
            lbl_pin("gp", "MP", "g", None),
            lbl_pin("vss", "MN", "s", None),
            lbl_pin("vss", "MN", "b", None),
            lbl_pin("gn", "MN", "g", None),
            // Interior-pin stub with supply label on X_inv.vdd (and signal labels on a/y)
            lbl_pin("vdd", "X_inv", "vdd", None),
            lbl_pin("inv_a", "X_inv", "a", None),
            lbl_pin("inv_y", "X_inv", "y", None),
            // Anchor the non-flag ends of the 12 flag wires
            lbl_pt("in_l", 9, 20, Some(Direction::Right)),
            lbl_pt("in_r", 15, 20, Some(Direction::Left)),
            lbl_pt("in_u", 26, 22, Some(Direction::Down)),
            lbl_pt("in_d", 26, 26, Some(Direction::Up)),
            lbl_pt("out_l", 9, 25, Some(Direction::Right)),
            lbl_pt("out_r", 15, 25, Some(Direction::Left)),
            lbl_pt("out_u", 32, 22, Some(Direction::Down)),
            lbl_pt("out_d", 32, 26, Some(Direction::Up)),
            lbl_pt("io_l", 9, 30, Some(Direction::Right)),
            lbl_pt("io_r", 15, 30, Some(Direction::Left)),
            lbl_pt("io_u", 38, 22, Some(Direction::Down)),
            lbl_pt("io_d", 38, 26, Some(Direction::Up)),
        ],
        check_nets_rule: false,
        ..Default::default()
    };

    resolve(&input)
        .expect("wires_and_annotations resolves with zero errors")
        .scene
}

/// Showcase 5: the complete 5-transistor OTA (`blocks/ota/ota.schi`), resolved
/// directly through `schematic_geometry::resolve` with 0 errors and 0 style
/// notes.
pub fn ota_scene() -> Scene {
    let dev = |name: &str,
               kind: DeviceKind,
               at: (i32, i32),
               flip: bool,
               size_text: &str,
               size_formula: &str,
               doc: &str| PartInput {
        name: name.into(),
        kind: PartKind::Device(kind),
        symbol_id: None,
        symbol: None,
        expected_ports: None,
        at: GridPoint::new(at.0, at.1),
        flip,
        turn: 0,
        device_class: "core".into(),
        size_text: size_text.into(),
        size_formula: size_formula.into(),
        child_module: String::new(),
        doc: doc.into(),
        source: None,
    };

    let pin = |p: &str, name: &str| WireStep::Pin(PinRef::new(p, name));
    let pin_lbl = |net: &str, p: &str, name: &str| LabelInput {
        net: net.into(),
        at: LabelAt::Pin(PinRef::new(p, name)),
        side: None,
        source: None,
    };

    let pt_lbl = |net: &str, x: i32, y: i32| LabelInput {
        net: net.into(),
        at: LabelAt::Point(GridPoint::new(x, y)),
        side: None,
        source: None,
    };

    // Compact symmetry axis at x = 18 (all 6 MOSFETs use implicit default-rail
    // bulks, bare-µm sizes, and shared horizontal top `vdd` / bottom `vss`
    // rails):
    // - M3 (14, 8)  flip=true  / M4 (22, 8)  flip=false (PMOS current-mirror load, Δx = 8)
    // - M1 (14, 14) flip=false / M2 (22, 14) flip=true  (NMOS differential input pair, Δx = 8, Δy = 6)
    // - M5 (18, 20) flip=false                          (NMOS tail current source, Δy = 6)
    // - M6 (10, 20) flip=true                           (NMOS bias diode mirror)
    let input = SceneInput {
        module: "ota".into(),
        source_path: "blocks/ota/ota.schi".into(),
        doc: "A five-transistor OTA.".into(),
        ports: vec![
            PortInput {
                name: "inp".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(9, 14))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "inn".into(),
                direction: PortDirection::Input,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(27, 14))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "out".into(),
                direction: PortDirection::Output,
                role: PortRole::Signal,
                at: Some(PortAt::Point(GridPoint::new(26, 11))),
                no_connect: false,
                source: None,
            },
            PortInput {
                name: "ibias".into(),
                direction: PortDirection::Input,
                role: PortRole::Bias,
                at: Some(PortAt::Point(GridPoint::new(6, 17))),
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
            dev(
                "M1",
                DeviceKind::Nmos,
                (14, 14),
                false,
                "2/0.5 ×4",
                "p().input",
                "Non-inverting input transistor",
            ),
            dev(
                "M2",
                DeviceKind::Nmos,
                (22, 14),
                true,
                "2/0.5 ×4",
                "p().input",
                "Inverting input transistor",
            ),
            dev(
                "M3",
                DeviceKind::Pmos,
                (14, 8),
                true,
                "4/0.5 ×2",
                "p().load",
                "Diode-connected mirror load",
            ),
            dev(
                "M4",
                DeviceKind::Pmos,
                (22, 8),
                false,
                "4/0.5 ×2",
                "p().load",
                "Active mirror load",
            ),
            dev(
                "M5",
                DeviceKind::Nmos,
                (18, 20),
                false,
                "2/1 ×4",
                "p().bias * p().tail_ratio",
                "Tail current source",
            ),
            dev(
                "M6",
                DeviceKind::Nmos,
                (10, 20),
                true,
                "2/1",
                "p().bias",
                "Bias mirror diode",
            ),
        ],
        wires: vec![
            // Shared top supply and bottom ground rails
            WireInput {
                net: "vdd".into(),
                steps: vec![pin("M3", "s"), WireStep::Track(Track::Y(4)), pin("M4", "s")],
                source: None,
            },
            WireInput {
                net: "vss".into(),
                steps: vec![
                    pin("M6", "s"),
                    WireStep::Track(Track::Y(24)),
                    pin("M5", "s"),
                ],
                source: None,
            },
            // Differential inputs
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
            // Load mirror net `x`
            WireInput {
                net: "x".into(),
                steps: vec![pin("M3", "g"), pin("M4", "g")],
                source: None,
            },
            WireInput {
                net: "x".into(),
                steps: vec![pin("M3", "d"), pin("M1", "d")],
                source: None,
            },
            WireInput {
                net: "x".into(),
                steps: vec![
                    WireStep::Point(GridPoint::new(14, 11)),
                    WireStep::Track(Track::X(18)),
                    WireStep::Track(Track::Y(8)),
                ],
                source: None,
            },
            // Output net `out`
            WireInput {
                net: "out".into(),
                steps: vec![pin("M4", "d"), pin("M2", "d")],
                source: None,
            },
            WireInput {
                net: "out".into(),
                steps: vec![WireStep::Port("out".into()), WireStep::Track(Track::X(22))],
                source: None,
            },
            // Tail net `tail`
            WireInput {
                net: "tail".into(),
                steps: vec![
                    pin("M1", "s"),
                    WireStep::Track(Track::Y(17)),
                    pin("M2", "s"),
                ],
                source: None,
            },
            WireInput {
                net: "tail".into(),
                steps: vec![pin("M5", "d"), WireStep::Track(Track::Y(17))],
                source: None,
            },
            // Bias net `ibias`
            WireInput {
                net: "ibias".into(),
                steps: vec![pin("M6", "g"), pin("M5", "g")],
                source: None,
            },
            WireInput {
                net: "ibias".into(),
                steps: vec![WireStep::Port("ibias".into()), pin("M6", "d")],
                source: None,
            },
            WireInput {
                net: "ibias".into(),
                steps: vec![
                    WireStep::Point(GridPoint::new(10, 17)),
                    WireStep::Track(Track::X(13)),
                    WireStep::Track(Track::Y(20)),
                ],
                source: None,
            },
        ],
        labels: vec![
            pt_lbl("vdd", 18, 4),
            pt_lbl("vss", 14, 24),
            pin_lbl("vdd", "M3", "b"),
            pin_lbl("vdd", "M4", "b"),
            pin_lbl("vss", "M1", "b"),
            pin_lbl("vss", "M2", "b"),
            pin_lbl("vss", "M5", "b"),
            pin_lbl("vss", "M6", "b"),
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
        sizes_in_um: true,
        ..Default::default()
    };

    let resolved = resolve(&input).expect("OTA resolves with zero errors");
    assert!(
        resolved.scene.notes.is_empty(),
        "OTA must have zero style notes, got: {:?}",
        resolved.scene.notes
    );
    resolved.scene
}

/// All 5 showcase `(name, scene)` pairs in deterministic order.
pub fn all_showcases() -> Vec<(&'static str, Scene)> {
    vec![
        ("devices_orientations", devices_orientations_scene()),
        ("outlines_orientations", outlines_orientations_scene()),
        ("example_symbols", example_symbols_scene()),
        ("wires_and_annotations", wires_and_annotations_scene()),
        ("ota", ota_scene()),
    ]
}
