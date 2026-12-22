// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `draw_finishing`, `draw_lowering::state_of`, `rows_placing`,
//! `stated_parameters`, and `statements` across:
//!
//! - G13 finish outcomes, end-pad direction and rail/notch-fill behaviour,
//!   available-width recording, order-invariant outcomes and golden drawings,
//!   row least-space recording, relaxation scope and mirror-image opt-outs,
//!   contact-on-m1 exclusion, and gate keep-off / waiver / `same_metal`
//!   interactions (`ShapesTest`);
//! - `alike` pre-row refusal and finished `gaps_alike` width recording
//!   (`AlikeTest`);
//! - `single_cuts` pre-row and post-row placement (including re-measuring
//!   latch-up reaches and stepped limits via `taps::Distances::well_space`),
//!   refusal after other drawing, refusal atomicity for whole-net and `at`-via
//!   statements, and parameter-driven `SingleCuts` extraction and drawing
//!   (`SingleCutsTest`);
//! - `no_matched_enclosures` invalid-statement refusals and whole-group /
//!   all-matched acceptance (`NoMatchedEnclosuresTest`);
//! - native-row dummy verification surviving geometry edits (`NativeRowsTest`).
//!
//! Moved from `ledare/layout/layout_test.py` (`docs/proposals/done/layout_in_rust.md`
//! step 17).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage};
use cell_rust_proto::ledare::{
    AllowUnrelatedConductors, EndPadOutcome, EndPadStatus, G13Line, G13Outcome, GapAlike,
    GapsAlike, Geometry, Library, Pin, RelaxationStatement, Shape, cell,
    shape::Source as ShapeSource,
};
use child_cells::Children;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, MirrorParasitics, MirroredPair, Module, Mosfet, Netlist, Package,
    Polarity, Port, SymmetryPair, device, intent, match_group, module, port,
};
use devices::primitives::{Around, Stack as ViaStack, row_regions, via as primitive_via};
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Said;
use draw_rows::{Drawing, Object};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use golden_rust_proto::ledare::Drawing as GoldenDrawing;
use graph_rust_proto::ledare::routing::Graph;
use parameters_rust_proto::ledare::{NoMatchedEnclosures, SingleCuts};
use pdk_rust_proto::ledare::{
    MatchedCuts, Pdk, TapDistances, TapRule, TapStep, Unchecked, matched_cuts, tap_distance,
};
use placed_rust_proto::ledare::rows::{Apart, Reach, StepReach, Stepped};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Names, Placed, Taps, Transistors, Value,
    declared_row, value,
};
use statements::{Relaxed, Stated};
use statements_rust_proto::ledare::{
    Alike, AlikeGap, SameMetal, Statement, Statements, same_metal, statement,
};
use tech::Tech;
use units_rust_proto::ledare::{Length, length};

const SINGLE_CUTS_WHY: &str = "the supply's landing and the output's access on the PMOS \
    stand too near for the lowering to prove two cuts' pads \
    apart on both: with vdd's one cut, y's vias hold two";

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

fn pdk_of(env_var: &str) -> Pdk {
    Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK descriptor")
}

fn tech_of(env_var: &str) -> Tech {
    Tech::new(pdk_of(env_var)).expect("PDK tech")
}

fn clone_tech(tech: &Tech) -> Tech {
    Tech::new(tech.pdk().clone()).expect("clone PDK tech")
}

fn inverter_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("INVERTER_GRAPH")).expect("decode inverter graph")
}

fn layout_test_pool() -> Arc<DescriptorPool> {
    Arc::new(
        DescriptorPool::decode(&runfile_bytes("LAYOUT_TEST_DESCRIPTORS"))
            .expect("decode layout_test_descriptors"),
    )
}

fn empty_parameters() -> DynamicMessage {
    DynamicMessage::new_by_name(layout_test_pool(), "ledare.NoParameters")
        .expect("ledare.NoParameters")
}

fn proto_field(number: u32, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for mut value in [u64::from((number << 3) | 2), bytes.len() as u64] {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend_from_slice(bytes);
    out
}

fn layout_test_params(name: &str, fields: &[(u32, Vec<u8>)]) -> DynamicMessage {
    let mut msg =
        DynamicMessage::new_by_name(layout_test_pool(), &format!("ledare.layout_test.{name}"))
            .unwrap_or_else(|| panic!("DynamicMessage {name} not in descriptor pool"));
    let bytes: Vec<u8> = fields
        .iter()
        .flat_map(|(num, payload)| proto_field(*num, payload))
        .collect();
    msg.merge(&bytes).expect("merge parameters");
    msg
}

fn str_value(text: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(text.into())),
        ..Default::default()
    })
}

fn int_value(n: i64) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Int(n)),
        ..Default::default()
    })
}

fn rect_msg(
    r: Rect,
) -> MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>> {
    MessageField::some(cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

fn rect_of(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.expect("rect set");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn shape_msg(layer: &str, rect: Rect, net: &str, source: ShapeSource) -> Shape {
    Shape {
        layer: layer.into(),
        rect: rect_msg(rect),
        net: net.into(),
        source: EnumValue::from(source),
        ..Default::default()
    }
}

fn pin_msg(net: &str, layer: &str, rect: Rect) -> Pin {
    Pin {
        net: net.into(),
        layer: layer.into(),
        rect: rect_msg(rect),
        ..Default::default()
    }
}

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn no_connect_port(name: &str) -> Port {
    port_msg(name, port::Direction::INOUT, port::Role::SIGNAL)
}

fn add_block(drawing: &mut Drawing, layer: &str, rect: Rect, net: &str) {
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::BLOCK));
}

fn add_generated(drawing: &mut Drawing, layer: &str, rect: Rect, net: &str) {
    drawing
        .cell
        .shapes
        .push(shape_msg(layer, rect, net, ShapeSource::GENERATED));
}

fn add_pin(drawing: &mut Drawing, net: &str, layer: &str, rect: Rect) {
    drawing.cell.pins.push(pin_msg(net, layer, rect));
}

fn add_generated_via(
    drawing: &mut Drawing,
    tech: &Tech,
    net: &str,
    at: (i64, i64),
    layers: (&str, &str),
    landed: &[&str],
    cuts: i64,
) {
    let regions =
        row_regions(tech, layers.0, layers.1, cuts, "x", &Around::default()).expect("row_regions");
    let stack = ViaStack {
        landed: landed.iter().map(|s| (*s).to_string()).collect(),
        regions,
        ..Default::default()
    };
    let shapes =
        primitive_via(tech, layers.0, layers.1, at.0, at.1, net, &stack).expect("primitive via");
    for s in shapes {
        add_generated(drawing, &s.layer, s.rect, &s.net);
    }
}

fn relaxation_stmt(kind: Relaxed, nets: &[&str], layers: &[&str], why: &str) -> Statement {
    let msg = Box::new(RelaxationStatement {
        nets: nets.iter().map(|s| (*s).to_string()).collect(),
        layers: layers.iter().map(|s| (*s).to_string()).collect(),
        why: why.into(),
        ..Default::default()
    });
    let oneof = match kind {
        Relaxed::NoWidening => statement::Kind::NoWidening(msg),
        Relaxed::NoEndPads => statement::Kind::NoEndPads(msg),
        Relaxed::NoNotchFill => statement::Kind::NoNotchFill(msg),
        Relaxed::LeastEndCaps => statement::Kind::LeastEndCaps(msg),
        Relaxed::LeastEnclosures => statement::Kind::LeastEnclosures(msg),
        Relaxed::AllowMinSpace => statement::Kind::AllowMinSpace(msg),
    };
    Statement {
        kind: Some(oneof),
        ..Default::default()
    }
}

fn single_cuts_stmt(nets: &[&str], at: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
            nets: nets.iter().map(|s| (*s).to_string()).collect(),
            at: at.iter().map(|s| (*s).to_string()).collect(),
            why: Some(why.into()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn no_matched_enclosures_stmt(devices: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::NoMatchedEnclosures(Box::new(
            NoMatchedEnclosures {
                devices: devices.iter().map(|s| (*s).to_string()).collect(),
                why: Some(why.into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn alike_stmt(gaps: &[(&str, &str)], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::Alike(Box::new(Alike {
            gaps: gaps
                .iter()
                .map(|(u, l)| AlikeGap {
                    upper: (*u).into(),
                    lower: (*l).into(),
                    ..Default::default()
                })
                .collect(),
            why: why.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn allow_unrelated_stmt(members: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: members.iter().map(|s| (*s).to_string()).collect(),
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn same_metal_none_stmt(members: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::SameMetal(Box::new(SameMetal {
            members: members.iter().map(|s| (*s).to_string()).collect(),
            coverage: EnumValue::from(same_metal::Coverage::NONE),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn bare_module(name: &str, ports: &[&str]) -> Module {
    let mut nets: Vec<String> = ports.iter().map(|s| (*s).to_string()).collect();
    nets.sort();
    nets.dedup();
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: ports.iter().map(|p| no_connect_port(p)).collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn core_mosfets(tech: &Tech) -> (String, String, String, i64) {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let pmos = core.pmos.as_option().expect("core pmos");
    let nmos = core.nmos.as_option().expect("core nmos");
    let min_l = pmos.min_length_nm.max(nmos.min_length_nm);
    (
        core.name.clone(),
        pmos.cell.clone(),
        nmos.cell.clone(),
        min_l,
    )
}

fn mosfet_device(
    name: &str,
    nets: [&str; 4],
    cell: &str,
    class_name: &str,
    polarity: Polarity,
    dims: (i64, i64, i32),
) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: nets[0].into(),
            g: nets[1].into(),
            s: nets[2].into(),
            b: nets[3].into(),
            cell: cell.into(),
            device_class: class_name.into(),
            polarity: EnumValue::from(polarity),
            finger_width_nm: dims.0,
            length_nm: dims.1,
            fingers: dims.2,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn inverter_module(tech: &Tech, name: &str, w_um: i64) -> Module {
    let (class_name, pmos_cell, nmos_cell, min_l) = core_mosfets(tech);
    let w_nm = w_um * 1_000;
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("a", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
            port_msg("vdd", port::Direction::INOUT, port::Role::SUPPLY),
            port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["a".into(), "vdd".into(), "vss".into(), "y".into()],
            devices: vec![
                mosfet_device(
                    "MP",
                    ["y", "a", "vdd", "vdd"],
                    &pmos_cell,
                    &class_name,
                    Polarity::PMOS,
                    (2 * w_nm, min_l, 1),
                ),
                mosfet_device(
                    "MN",
                    ["y", "a", "vss", "vss"],
                    &nmos_cell,
                    &class_name,
                    Polarity::NMOS,
                    (w_nm, min_l, 1),
                ),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn inverter_declarations() -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vdd".into(),
                        net: "vdd".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pmos".into(),
                        left: vec!["MP".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "nmos".into(),
                        left: vec!["MN".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

const MINIMAL_GEOM: [match_group::Geometry; 5] = [
    match_group::Geometry::UNIT_DEVICES,
    match_group::Geometry::GATE_DIRECTION,
    match_group::Geometry::PROXIMITY,
    match_group::Geometry::SAME_WELL,
    match_group::Geometry::SAME_CONTACT_POSITIONS,
];

const MODERATE_GEOM: [match_group::Geometry; 13] = [
    match_group::Geometry::UNIT_DEVICES,
    match_group::Geometry::GATE_DIRECTION,
    match_group::Geometry::PROXIMITY,
    match_group::Geometry::SAME_WELL,
    match_group::Geometry::SAME_CONTACT_POSITIONS,
    match_group::Geometry::CURRENT_DIRECTION,
    match_group::Geometry::INTERDIGITATION,
    match_group::Geometry::END_DUMMIES,
    match_group::Geometry::EQUAL_DIFFUSION_LENGTHS,
    match_group::Geometry::EQUAL_METAL_COVERAGE,
    match_group::Geometry::NO_MIM_ABOVE,
    match_group::Geometry::NON_MINIMUM_SIZE,
    match_group::Geometry::EQUAL_WIRING,
];

const PRECISE_GEOM: [match_group::Geometry; 18] = [
    match_group::Geometry::UNIT_DEVICES,
    match_group::Geometry::GATE_DIRECTION,
    match_group::Geometry::PROXIMITY,
    match_group::Geometry::SAME_WELL,
    match_group::Geometry::SAME_CONTACT_POSITIONS,
    match_group::Geometry::CURRENT_DIRECTION,
    match_group::Geometry::INTERDIGITATION,
    match_group::Geometry::END_DUMMIES,
    match_group::Geometry::EQUAL_DIFFUSION_LENGTHS,
    match_group::Geometry::EQUAL_METAL_COVERAGE,
    match_group::Geometry::NO_MIM_ABOVE,
    match_group::Geometry::NON_MINIMUM_SIZE,
    match_group::Geometry::EQUAL_WIRING,
    match_group::Geometry::COMMON_CENTROID,
    match_group::Geometry::EQUAL_SECOND_MOMENTS,
    match_group::Geometry::COMPACT_PLACEMENT,
    match_group::Geometry::EQUAL_WELL_EDGES,
    match_group::Geometry::NO_UNRELATED_CONDUCTORS,
];

fn match_intent(
    members: &[&str],
    geometry: &[match_group::Geometry],
    electrical: &[match_group::Electrical],
) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|s| (*s).to_string()).collect(),
            geometry: geometry.iter().copied().map(EnumValue::from).collect(),
            electrical: electrical.iter().copied().map(EnumValue::from).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn parasitic_symmetry_intent() -> Intent {
    Intent {
        kind: Some(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
            capacitance: true,
            resistance: true,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

struct DifferentialSpec {
    load: bool,
    pairs: bool,
    mirrored: bool,
    grouped: bool,
}

fn differential_module(tech: &Tech, spec: DifferentialSpec) -> Module {
    let (class_name, _, nmos_cell, min_l) = core_mosfets(tech);
    let mut devices = vec![
        mosfet_device(
            "M0",
            ["t", "bias", "vss", "vss"],
            &nmos_cell,
            &class_name,
            Polarity::NMOS,
            (1_000, min_l, 2),
        ),
        mosfet_device(
            "M1",
            ["x", "inp", "t", "vss"],
            &nmos_cell,
            &class_name,
            Polarity::NMOS,
            (1_000, min_l, 2),
        ),
        mosfet_device(
            "M2",
            ["y", "inn", "t", "vss"],
            &nmos_cell,
            &class_name,
            Polarity::NMOS,
            (1_000, min_l, 2),
        ),
    ];
    if spec.load {
        devices.push(mosfet_device(
            "M3",
            ["x", "x", "vss", "vss"],
            &nmos_cell,
            &class_name,
            Polarity::NMOS,
            (1_000, min_l, 2),
        ));
        devices.push(mosfet_device(
            "M4",
            ["y", "x", "vss", "vss"],
            &nmos_cell,
            &class_name,
            Polarity::NMOS,
            (1_000, min_l, 2),
        ));
    }
    let mut intents = Vec::new();
    if spec.pairs {
        intents.push(Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        intents.push(parasitic_symmetry_intent());
    }
    if spec.mirrored {
        intents.push(Intent {
            kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
                a: "M1".into(),
                b: "M2".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        intents.push(parasitic_symmetry_intent());
        intents.push(Intent {
            kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
                a: "M3".into(),
                b: "M4".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        intents.push(parasitic_symmetry_intent());
    }
    if spec.grouped {
        intents.push(match_intent(
            &["M1", "M2"],
            &PRECISE_GEOM,
            &[
                match_group::Electrical::WIRING_DROP_MATCH,
                match_group::Electrical::EQUAL_COUPLING_PER_UNIT,
            ],
        ));
        intents.push(match_intent(
            &["M3", "M4"],
            &MODERATE_GEOM,
            &[match_group::Electrical::WIRING_DROP_MATCH],
        ));
    }
    let mut ports = vec![
        port_msg("inp", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("inn", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("bias", port::Direction::INPUT, port::Role::SIGNAL),
        port_msg("y", port::Direction::OUTPUT, port::Role::SIGNAL),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    if !spec.load {
        ports.push(port_msg("x", port::Direction::OUTPUT, port::Role::SIGNAL));
    }
    Module {
        name: "differential".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "bias".into(),
                "inn".into(),
                "inp".into(),
                "t".into(),
                "vss".into(),
                "x".into(),
                "y".into(),
            ],
            devices,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mirrored_row(name: &str, left: &str, right: &str, sd: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Transistors(Box::new(Transistors {
            name: name.into(),
            left: vec![left.into()],
            right: MessageField::some(Names {
                names: vec![right.into()],
                ..Default::default()
            }),
            sd: str_value(sd),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn differential_rows(with_load: bool) -> Declarations {
    let mut rows = Vec::new();
    if with_load {
        rows.push(mirrored_row("row0", "M3", "M4", "up"));
    }
    rows.push(mirrored_row("row1", "M1", "M2", "up"));
    rows.push(mirrored_row("row2", "M0", "M0", "up"));
    rows.push(DeclaredRow {
        row: Some(declared_row::Row::Taps(Box::new(Taps {
            name: "vss".into(),
            net: "vss".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    Declarations {
        frames: vec![DeclaredFrame {
            rows,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn matched_pair_module(tech: &Tech, matched: bool) -> Module {
    let (class_name, _, nmos_cell, min_l) = core_mosfets(tech);
    let devices = (1..=3)
        .map(|k| {
            let name = format!("M{k}");
            let d = format!("d{k}");
            let g = format!("g{k}");
            mosfet_device(
                &name,
                [&d, &g, "b", "b"],
                &nmos_cell,
                &class_name,
                Polarity::NMOS,
                (1_000, 2 * min_l, 1),
            )
        })
        .collect();
    let mut intents = Vec::new();
    if matched {
        intents.push(match_intent(&["M1", "M2"], &MINIMAL_GEOM, &[]));
    }
    let mut ports = Vec::new();
    for k in 1..=3 {
        ports.push(port_msg(
            &format!("g{k}"),
            port::Direction::INPUT,
            port::Role::SIGNAL,
        ));
    }
    for k in 1..=3 {
        ports.push(port_msg(
            &format!("d{k}"),
            port::Direction::OUTPUT,
            port::Role::SIGNAL,
        ));
    }
    Module {
        name: if matched { "pair" } else { "unmatched" }.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "b".into(),
                "d1".into(),
                "d2".into(),
                "d3".into(),
                "g1".into(),
                "g2".into(),
                "g3".into(),
            ],
            devices,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn nfet_module(tech: &Tech) -> Module {
    let (class_name, _, nmos_cell, min_l) = core_mosfets(tech);
    Module {
        name: "nfet".into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("d", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("g", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("s", port::Direction::INOUT, port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "s".into()],
            devices: vec![mosfet_device(
                "M1",
                ["d", "g", "s", "s"],
                &nmos_cell,
                &class_name,
                Polarity::NMOS,
                (1_000, min_l, 1),
            )],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn rowless_declarations() -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame::default()],
        ..Default::default()
    }
}

fn inputs_for(
    tech: Tech,
    module: Module,
    declarations: Declarations,
    statements: Vec<Statement>,
    parameters: DynamicMessage,
    form: rows_placing::Form,
) -> Inputs {
    let top = module.name.clone();
    let source = match form {
        rows_placing::Form::Diagram => Source::Diagram(PathBuf::from("test.stk")),
        rows_placing::Form::Script => Source::Script(PathBuf::from("test.stk.star")),
    };
    Inputs {
        source,
        part: None,
        message: parameters.message_descriptor().full_name().to_string(),
        parameters,
        tech,
        package: Package {
            top,
            modules: vec![module],
            ..Default::default()
        },
        children: Children::new([]),
        bindings: None,
        subcells: Vec::new(),
        declarations,
        statements: Statements {
            statements,
            ..Default::default()
        },
    }
}

/// Y offset keeping synthetic `"p"` probe shapes well clear of the placed 1-FET
/// + tap row (`y = 0..2500` nm) in statement-bearing G13 tests.
const PROBE_Y: i64 = 12_000;

fn nfet_with_probe_module(tech: &Tech, name: &str) -> Module {
    let (class_name, _, nmos_cell, min_l) = core_mosfets(tech);
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_msg("d", port::Direction::INOUT, port::Role::SIGNAL),
            port_msg("g", port::Direction::INPUT, port::Role::SIGNAL),
            port_msg("s", port::Direction::INOUT, port::Role::GROUND),
            no_connect_port("p"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".into(), "g".into(), "p".into(), "s".into()],
            devices: vec![mosfet_device(
                "M1",
                ["d", "g", "s", "s"],
                &nmos_cell,
                &class_name,
                Polarity::NMOS,
                (1_000, min_l, 1),
            )],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn nfet_probe_declarations() -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "device".into(),
                        left: vec!["M1".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "ground".into(),
                        net: "s".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Places a real 1-FET + tap row through production `rows_placing` and
/// `draw_rows::placed`, wires `s` between the tap and `M1`'s source on `m1`
/// clear of `g` and `d`, and pins `d`, `g`, `s` so `finish_cell` succeeds while
/// leaving the `"p"` probe region at `y >= PROBE_Y - 2500` completely isolated.
fn place_nfet_probe_row(
    tech: &Tech,
    name: &str,
    statements: Vec<Statement>,
    tag: &str,
) -> (Drawing, Inputs) {
    let module = nfet_with_probe_module(tech, name);
    let mut inputs = inputs_for(
        clone_tech(tech),
        module,
        nfet_probe_declarations(),
        statements,
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, tag);
    let m1_rects = |drawing: &Drawing, net: &str| -> Vec<Rect> {
        let mut rects: Vec<Rect> = drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == "m1" && s.net == net)
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        rects.sort_by_key(|r| (r.y0, r.x0));
        rects
    };
    let s_rects = m1_rects(&drawing, "s");
    assert_eq!(s_rects.len(), 2, "{tag}: expected tap + source m1 on s");
    let tap_m1 = s_rects[0];
    let src_m1 = s_rects[1];
    let g_m1 = m1_rects(&drawing, "g")[0];
    let d_m1 = m1_rects(&drawing, "d")[0];
    if src_m1.x0 < d_m1.x0 {
        let rail_x = src_m1.x0.min(tap_m1.x0).min(g_m1.x0) - 600;
        add_block(
            &mut drawing,
            "m1",
            Rect::new(rail_x, tap_m1.y0, tap_m1.x1, tap_m1.y1),
            "s",
        );
        add_block(
            &mut drawing,
            "m1",
            Rect::new(rail_x, tap_m1.y0, rail_x + 360, src_m1.y1),
            "s",
        );
        add_block(
            &mut drawing,
            "m1",
            Rect::new(rail_x, src_m1.y0, src_m1.x1, src_m1.y1),
            "s",
        );
    } else {
        let rail_x = src_m1.x1.max(tap_m1.x1).max(g_m1.x1) + 600;
        add_block(
            &mut drawing,
            "m1",
            Rect::new(tap_m1.x0, tap_m1.y0, rail_x + 360, tap_m1.y1),
            "s",
        );
        add_block(
            &mut drawing,
            "m1",
            Rect::new(rail_x, tap_m1.y0, rail_x + 360, src_m1.y1),
            "s",
        );
        add_block(
            &mut drawing,
            "m1",
            Rect::new(src_m1.x0, src_m1.y0, rail_x + 360, src_m1.y1),
            "s",
        );
    }
    add_pin(&mut drawing, "d", "m1", d_m1);
    add_pin(&mut drawing, "g", "m1", g_m1);
    add_pin(&mut drawing, "s", "m1", tap_m1);
    (drawing, inputs)
}

fn script_unplaced(block: &str, words: &str) -> rows_placing::Failed {
    rows_placing::Failed::Unplaced(rows_placing::Unplaced {
        form: rows_placing::Form::Script,
        block: block.into(),
        subcell: None,
        words: words.into(),
    })
}

fn read_statements_on_rowless(
    inputs: &Inputs,
    block: &str,
) -> Result<Vec<Stated>, rows_placing::Failed> {
    let form = match inputs.source {
        Source::Diagram(_) => rows_placing::Form::Diagram,
        Source::Script(_) => rows_placing::Form::Script,
    };
    rows_placing::read(&rows_placing::Inputs {
        block,
        parameters: &inputs.parameters,
        package: &inputs.package,
        tech: &inputs.tech,
        declarations: &inputs.declarations,
        statements: &inputs.statements,
        part: None,
        form,
    })
    .map(|r| r.stated)
}

fn place_through_draw_rows(inputs: &mut Inputs, tag: &str) -> Drawing {
    let form = match inputs.source {
        Source::Diagram(_) => rows_placing::Form::Diagram,
        Source::Script(_) => rows_placing::Form::Script,
    };
    let placed_rows = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form,
        },
        rows_placing::Carried::default(),
    )
    .unwrap_or_else(|e| panic!("{tag}: rows_placing failed: {e:?}"));
    let rows_msg = placed_rows.placed.rows.as_option().expect("placed rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_layout_rules_{}_{}.binpb",
        std::process::id(),
        tag
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let drawing = draw_rows::placed(tag, rows_file.as_os_str(), inputs)
        .unwrap_or_else(|e| panic!("{tag}: draw_rows::placed failed: {e:?}"));
    let _ = std::fs::remove_file(&rows_file);
    drawing
}

fn state_on_placed(
    drawing: &mut Drawing,
    inputs: &Inputs,
    stmts: Vec<Statement>,
) -> Result<(), (&'static str, String)> {
    let expanded = Expanded {
        statements: stmts,
        ..Default::default()
    };
    draw_lowering::state_of(drawing, inputs, &expanded).map_err(|r| {
        assert!(
            r.lowering.is_none(),
            "expected non-lowering refusal, got {:?}",
            r.lowering
        );
        match r.failure {
            Failure::Refused(words) => (r.class, words),
            other => panic!("expected Failure::Refused, got {other:?}"),
        }
    })
}

fn drawing_stated(drawing: &Drawing) -> Vec<Stated> {
    drawing
        .statements
        .records()
        .iter()
        .filter_map(|r| match &r.object {
            Object::Stated(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

struct Finished {
    lib: Library,
    drawing_bytes: Vec<u8>,
}

fn finish_cell(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> Finished {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: unexpected refusal: {:?}",
        checked.refusal
    );
    assert!(checked.refusal.is_none());
    let written = checked.written.expect("written files");
    assert!(
        written.failure.is_none(),
        "{tag}: written failure: {:?}",
        written.failure
    );
    let cells_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, b)| b.clone())
        .expect("--cells output");
    let drawing_bytes = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--drawing")
        .map(|(_, b)| b.clone())
        .expect("--drawing output");
    let lib = Library::decode_from_slice(&cells_bytes).expect("decode finished Library");
    Finished { lib, drawing_bytes }
}

fn top_geometry(lib: &Library) -> &Geometry {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell in Library");
    match &top.body {
        Some(cell::Body::Geometry(g)) => g,
        other => panic!("expected Geometry body, got {other:?}"),
    }
}

fn route_inverter(
    drawing: &mut Drawing,
    inputs: &Inputs,
    extra_statements: Vec<Statement>,
    tag: &str,
) {
    let expanded = Expanded {
        graph: MessageField::some(inverter_graph()),
        statements: extra_statements,
        ..Default::default()
    };
    let said = Said {
        block: tag,
        name: "inverter_rows.stk",
        path: OsStr::new("inverter_rows.stk"),
        script: false,
    };
    let lowered = draw_lowering::lowered(drawing, inputs, &expanded, &said, &[])
        .unwrap_or_else(|r| panic!("{tag}: lowering failed: {:?}", r.failure));
    draw_lowering::applied::applied(
        drawing,
        inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|r| panic!("{tag}: apply failed: {:?}", r.failure));
    draw_lowering::applied::said(drawing, inputs, &expanded, &said)
        .unwrap_or_else(|r| panic!("{tag}: said failed: {:?}", r.failure));
}

fn head_cuts(drawing: &Drawing, tech: &Tech) -> Vec<(String, Rect)> {
    let layers: BTreeSet<&str> = tech
        .stack("poly", "m1")
        .expect("poly..m1 stack")
        .into_iter()
        .map(|idx| tech.pdk().layout.cuts[idx].name.as_str())
        .collect();
    let mut found: Vec<(String, Rect)> = drawing
        .cell
        .shapes
        .iter()
        .filter(|s| layers.contains(s.layer.as_str()) && s.net == "a")
        .map(|s| (s.layer.clone(), rect_of(s.rect.as_option())))
        .collect();
    found.sort();
    found
}

fn adjacent_gaps(placed: &Placed) -> Vec<i64> {
    let rows = &placed.rows.as_option().expect("placed rows").rows;
    (1..rows.len())
        .filter(|&i| rows[i - 1].frame == rows[i].frame)
        .map(|i| {
            rect_of(rows[i - 1].envelope.as_option()).y0 - rect_of(rows[i].envelope.as_option()).y1
        })
        .collect()
}

fn row_envelope(placed: &Placed, name: &str) -> Rect {
    let rows = &placed.rows.as_option().expect("placed rows").rows;
    let row = rows
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("missing row {name}"));
    rect_of(row.envelope.as_option())
}

fn unheld_pdk(base: &Pdk) -> Pdk {
    let mut pdk = base.clone();
    let signoff = pdk.signoff.get_or_insert_default();
    signoff.matched_cuts = MessageField::some(MatchedCuts {
        answer: Some(matched_cuts::Answer::Unchecked(Box::new(Unchecked {
            reason: "drawn as any other's".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    pdk
}

// ============================================================================
// 1. G13 finish outcomes, relaxation scope, and least-space records (ShapesTest)
// ============================================================================

#[test]
fn g13_scope_accepts_poly_pads_but_metal_widths_only() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let package = Package {
        top: module.name.clone(),
        modules: vec![module.clone()],
        ..Default::default()
    };
    let bare_layout = statements::Layout {
        package: &package,
        module: &module,
        tech: &tech,
        frozen: false,
        rows: None,
        bare: true,
        lowerings: 0,
        cut: false,
    };

    #[derive(Debug, PartialEq, Eq)]
    enum ScopeRefusal {
        Message(String),
        Stated(String),
    }

    let state_one = |before: &[Stated], stmt: Statement| -> Result<Vec<Stated>, ScopeRefusal> {
        let parsed = statements::from_message(&stmt).map_err(ScopeRefusal::Message)?;
        match statements::stating(&bare_layout, before.to_vec(), vec![parsed]) {
            Ok(Ok(now)) => Ok(now),
            Ok(Err(words)) => Err(ScopeRefusal::Stated(words)),
            Err(raised) => panic!("unexpected raised: {raised:?}"),
        }
    };

    let mut acc = Vec::new();
    let mut accepted_msgs = Vec::new();

    // no_end_pads accepts poly.
    let s1 = relaxation_stmt(Relaxed::NoEndPads, &[], &["poly"], "measured gate load");
    acc = state_one(&acc, s1.clone()).expect("no_end_pads on poly");
    accepted_msgs.push(s1);

    // no_widening refuses poly, a net that the schematic hasn't, and blank
    // why.
    assert_eq!(
        state_one(
            &acc,
            relaxation_stmt(Relaxed::NoWidening, &[], &["poly"], "measured gate load"),
        ),
        Err(ScopeRefusal::Stated(
            "inverter_1um: no_widening(layers=\"poly\", why='measured gate load'): \
             unknown layers poly"
                .into()
        ))
    );
    assert_eq!(
        state_one(
            &acc,
            relaxation_stmt(Relaxed::NoWidening, &["absent"], &[], "measured load"),
        ),
        Err(ScopeRefusal::Stated(
            "inverter_1um: no_widening(nets=\"absent\", why='measured load'): inverter_1um has \
             no net 'absent'"
                .into()
        ))
    );
    assert_eq!(
        state_one(&acc, relaxation_stmt(Relaxed::NoEndPads, &["a"], &[], "")),
        Err(ScopeRefusal::Message(
            "no_end_pads(nets=\"a\", why=''): say why the block keeps this minimum rule".into()
        ))
    );

    // no_notch_fill accepts poly, refuses blank why.
    let s2 = relaxation_stmt(Relaxed::NoNotchFill, &["a"], &["poly"], "measured load");
    acc = state_one(&acc, s2.clone()).expect("no_notch_fill on poly");
    accepted_msgs.push(s2);
    assert_eq!(
        state_one(&acc, relaxation_stmt(Relaxed::NoNotchFill, &["y"], &[], "")),
        Err(ScopeRefusal::Message(
            "no_notch_fill(nets=\"y\", why=''): say why the block keeps this minimum rule".into()
        ))
    );

    // least_end_caps accepts valid why, refuses blank why.
    let s3 = relaxation_stmt(Relaxed::LeastEndCaps, &["a"], &[], "measured gate load");
    acc = state_one(&acc, s3.clone()).expect("least_end_caps");
    accepted_msgs.push(s3);
    assert_eq!(
        state_one(
            &acc,
            relaxation_stmt(Relaxed::LeastEndCaps, &["y"], &[], "")
        ),
        Err(ScopeRefusal::Message(
            "least_end_caps(nets=\"y\", why=''): say why the block keeps this minimum rule".into()
        ))
    );

    // least_enclosures accepts m1, refuses poly.
    let s4 = relaxation_stmt(Relaxed::LeastEnclosures, &["y"], &["m1"], "measured load");
    acc = state_one(&acc, s4.clone()).expect("least_enclosures on m1");
    accepted_msgs.push(s4);
    assert_eq!(
        state_one(
            &acc,
            relaxation_stmt(Relaxed::LeastEnclosures, &[], &["poly"], "measured load"),
        ),
        Err(ScopeRefusal::Stated(
            "inverter_1um: least_enclosures(layers=\"poly\", why='measured load'): \
             unknown layers poly"
                .into()
        ))
    );

    // allow_min_space accepts net+m1, refuses net+diff, accepts block-wide diff.
    let s5 = relaxation_stmt(Relaxed::AllowMinSpace, &["y"], &["m1"], "pinned pins");
    acc = state_one(&acc, s5.clone()).expect("allow_min_space on m1");
    accepted_msgs.push(s5);
    assert_eq!(
        state_one(
            &acc,
            relaxation_stmt(Relaxed::AllowMinSpace, &["y"], &["diff"], "pinned rows"),
        ),
        Err(ScopeRefusal::Stated(
            "inverter_1um: allow_min_space(nets=\"y\", layers=\"diff\", why='pinned rows'): \
             the rows' poly and diffusion figures are the block's, of no net, and of no metal"
                .into()
        ))
    );
    let s6 = relaxation_stmt(Relaxed::AllowMinSpace, &[], &["diff"], "pinned rows");
    acc = state_one(&acc, s6.clone()).expect("allow_min_space on diff");
    accepted_msgs.push(s6);

    // Verify through rows_placing::read + rows_inputs::least_rows that diff is recorded as least_rows.
    let inputs = inputs_for(
        clone_tech(&tech),
        module.clone(),
        rowless_declarations(),
        accepted_msgs,
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let read_stated = read_statements_on_rowless(&inputs, "g13_scope").expect("rows_placing::read");
    assert_eq!(read_stated, acc);
    assert_eq!(
        rows_inputs::least_rows(&read_stated),
        BTreeSet::from(["diff".to_string()])
    );

    // Once anything is drawn (bare == false), allow_min_space on poly/diff is refused.
    let drawn_layout = statements::Layout {
        bare: false,
        ..bare_layout
    };
    let poly_stmt = statements::from_message(&relaxation_stmt(
        Relaxed::AllowMinSpace,
        &[],
        &["poly"],
        "pinned rows",
    ))
    .expect("parse poly allow_min_space");
    assert_eq!(
        statements::stating(&drawn_layout, acc, vec![poly_stmt]).expect("stating"),
        Err(
            "inverter_1um: allow_min_space(layers=\"poly\", why='pinned rows'): \
             state the rows' least figures before anything is drawn, as the rows draw by them"
                .into()
        )
    );

    // Also refused through draw_lowering::state_of after rows are placed.
    let mut placed_inputs = inputs_for(
        tech,
        module,
        inverter_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut placed_inputs, "g13_scope_late");
    let err = state_on_placed(
        &mut drawing,
        &placed_inputs,
        vec![relaxation_stmt(
            Relaxed::AllowMinSpace,
            &[],
            &["poly"],
            "pinned rows",
        )],
    )
    .expect_err("late allow_min_space on poly refused");
    assert_eq!(
        err,
        (
            "",
            "inverter_1um: allow_min_space(layers=\"poly\", why='pinned rows'): \
             state the rows' least figures before anything is drawn, as the rows draw by them"
                .into()
        )
    );
}

#[test]
fn g13_records_the_direction_of_each_of_two_ends() {
    let tech = tech_of("GF180MCUD");
    let module = bare_module("two_ends", &["p", "q"]);
    let mut inputs = inputs_for(
        tech,
        module,
        rowless_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    // Finish-only rowless drawing: states no pre-row statements and exercises
    // pure metal/via G13 end-pad direction outcomes without transistor-row noise.
    let mut drawing = Drawing::default();
    add_block(
        &mut drawing,
        "res_mk",
        Rect::new(-3000, -3000, 3000, 3000),
        "",
    );
    add_block(&mut drawing, "m1", Rect::new(-2000, -140, 140, 140), "p");
    add_block(&mut drawing, "m1", Rect::new(-140, -2000, 140, 140), "p");
    add_pin(&mut drawing, "p", "m1", Rect::new(-2000, -140, -1500, 140));
    add_generated(&mut drawing, "via1", Rect::new(-130, -130, 130, 130), "p");
    add_block(&mut drawing, "m2", Rect::new(-140, -140, 140, 2000), "p");
    add_block(&mut drawing, "m1", Rect::new(260, -2000, 540, 2000), "q");
    add_block(&mut drawing, "m1", Rect::new(-2000, 260, 540, 540), "q");
    add_pin(&mut drawing, "q", "m1", Rect::new(260, -2000, 540, -1500));

    let finished = finish_cell(&mut drawing, &mut inputs, "two_ends");
    let geom = top_geometry(&finished.lib);
    let cuts: Vec<&Shape> = geom.shapes.iter().filter(|s| s.layer == "via1").collect();
    assert_eq!(cuts.len(), 1);
    let cut_rect = rect_of(cuts[0].rect.as_option());
    assert_eq!(cut_rect, Rect::new(-130, -130, 130, 130));

    let ends: Vec<&EndPadOutcome> = geom
        .end_pad_outcomes
        .iter()
        .filter(|o| {
            let c = o.cut.as_option().expect("cut");
            c.layer == "via1" && c.net == "p" && rect_of(c.rect.as_option()) == cut_rect
        })
        .collect();
    assert_eq!(ends.len(), geom.end_pad_outcomes.len());

    let mut m1_ends: Vec<(String, Option<EndPadStatus>, String)> = ends
        .iter()
        .filter(|o| o.metal == "m1")
        .map(|o| (o.along.clone(), o.status.as_known(), o.why.clone()))
        .collect();
    m1_ends.sort_by(|a, b| (&a.0, &a.2).cmp(&(&b.0, &b.2)));
    assert_eq!(
        m1_ends,
        vec![
            (
                "x".into(),
                Some(EndPadStatus::END_PAD_BLOCKED),
                "metal or cut spacing, or abutment".into()
            ),
            (
                "y".into(),
                Some(EndPadStatus::END_PAD_BLOCKED),
                "metal or cut spacing, or abutment".into()
            ),
        ]
    );

    let m2_ends: Vec<(String, Option<EndPadStatus>)> = ends
        .iter()
        .filter(|o| o.metal == "m2")
        .map(|o| (o.along.clone(), o.status.as_known()))
        .collect();
    assert_eq!(
        m2_ends,
        vec![("".into(), Some(EndPadStatus::END_PAD_DRAWN))]
    );
}

#[test]
fn g13_direct_via_end_pad_uses_existing_rail() {
    let tech = tech_of("GF180MCUD");
    for (width, opted, pad_expected) in
        [(500, false, true), (500, true, false), (600, false, false)]
    {
        let stmts = if opted {
            vec![relaxation_stmt(
                Relaxed::NoEndPads,
                &["p"],
                &["m1"],
                "measured load",
            )]
        } else {
            Vec::new()
        };
        let tag = format!("cut_rail_{width}_{opted}");
        let (mut drawing, mut inputs) = place_nfet_probe_row(&tech, "cut_rail", stmts, &tag);
        // Marker giving the isolated probe region headroom inside the cell box
        // so the end-pad is not blocked by the cell boundary.
        add_block(
            &mut drawing,
            "res_mk",
            Rect::new(-2000, PROBE_Y - 2000, 2000, PROBE_Y + 2000),
            "",
        );
        let rail = Rect::new(-1500, PROBE_Y - width / 2, 1500, PROBE_Y + width / 2);
        add_block(&mut drawing, "m1", rail, "p");
        add_pin(
            &mut drawing,
            "p",
            "m1",
            Rect::new(-1500, PROBE_Y - width / 2, -1000, PROBE_Y + width / 2),
        );
        add_generated_via(
            &mut drawing,
            &tech,
            "p",
            (1200, PROBE_Y),
            ("m1", "m2"),
            &[],
            2,
        );

        let finished = finish_cell(&mut drawing, &mut inputs, &tag);
        let geom = top_geometry(&finished.lib);
        let via1_count = geom
            .shapes
            .iter()
            .filter(|s| s.layer == "via1" && s.net == "p")
            .count();
        assert_eq!(via1_count, 2, "{tag}: expected 2 via1 cuts");

        let m1_outcomes: Vec<(Option<EndPadStatus>, &str)> = geom
            .end_pad_outcomes
            .iter()
            .filter(|o| o.metal == "m1" && o.cut.as_option().is_some_and(|c| c.net == "p"))
            .map(|o| (o.status.as_known(), o.why.as_str()))
            .collect();
        match (width, opted) {
            (500, false) => {
                assert_eq!(
                    m1_outcomes,
                    vec![(Some(EndPadStatus::END_PAD_DRAWN), "")],
                    "{tag}"
                );
            }
            (500, true) => {
                assert_eq!(
                    m1_outcomes,
                    vec![(
                        Some(EndPadStatus::END_PAD_STATED_NO_END_PADS),
                        "measured load"
                    )],
                    "{tag}"
                );
            }
            (600, false) => {
                assert_eq!(
                    m1_outcomes,
                    Vec::<(Option<EndPadStatus>, &str)>::new(),
                    "{tag}"
                );
            }
            _ => unreachable!(),
        }
        assert_eq!(
            m1_outcomes
                .iter()
                .any(|(status, _)| *status == Some(EndPadStatus::END_PAD_DRAWN)),
            pad_expected,
            "{tag}"
        );
    }
}

#[test]
fn g13_fills_the_notch_between_two_pads_unless_declined() {
    let tech = tech_of("GF180MCUD");
    for declined in [false, true] {
        let stmts = if declined {
            vec![relaxation_stmt(
                Relaxed::NoNotchFill,
                &["p"],
                &["m1"],
                "measured load",
            )]
        } else {
            Vec::new()
        };
        let tag = format!("notched_pads_{declined}");
        let (mut drawing, mut inputs) = place_nfet_probe_row(&tech, "notched_pads", stmts, &tag);
        for x in [-290, 290] {
            add_block(
                &mut drawing,
                "m1",
                Rect::new(x - 140, PROBE_Y - 2000, x + 140, PROBE_Y + 190),
                "p",
            );
            add_generated_via(
                &mut drawing,
                &tech,
                "p",
                (x, PROBE_Y),
                ("m1", "m2"),
                &["m1", "m2"],
                1,
            );
        }
        add_block(
            &mut drawing,
            "m1",
            Rect::new(-430, PROBE_Y - 2000, 430, PROBE_Y - 1700),
            "p",
        );
        add_block(
            &mut drawing,
            "m2",
            Rect::new(-2000, PROBE_Y - 140, 2000, PROBE_Y + 140),
            "p",
        );
        add_pin(
            &mut drawing,
            "p",
            "m2",
            Rect::new(-2000, PROBE_Y - 140, -1500, PROBE_Y + 140),
        );

        let finished = finish_cell(&mut drawing, &mut inputs, &tag);
        let geom = top_geometry(&finished.lib);
        let m1: Vec<&EndPadOutcome> = geom
            .end_pad_outcomes
            .iter()
            .filter(|o| o.metal == "m1" && o.cut.as_option().is_some_and(|c| c.net == "p"))
            .collect();
        assert_eq!(m1.len(), 2, "{tag}");
        assert_eq!(
            m1.iter().map(|o| o.status.as_known()).collect::<Vec<_>>(),
            if declined {
                vec![
                    Some(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL),
                    Some(EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL),
                ]
            } else {
                vec![
                    Some(EndPadStatus::END_PAD_DRAWN),
                    Some(EndPadStatus::END_PAD_DRAWN),
                ]
            },
            "{tag}"
        );
        let fills: Vec<Rect> = geom
            .shapes
            .iter()
            .filter(|s| {
                s.layer == "m1" && s.net == "p" && s.relaxed_strip && {
                    let r = rect_of(s.rect.as_option());
                    r.x0 < 0 && 0 < r.x1
                }
            })
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        if declined {
            assert_eq!(fills, Vec::<Rect>::new(), "{tag}");
            assert_eq!(
                m1.iter().map(|o| o.why.as_str()).collect::<Vec<_>>(),
                vec!["measured load", "measured load"],
                "{tag}"
            );
        } else {
            assert_eq!(fills.len(), 1, "{tag}");
            assert_eq!(
                m1.iter().map(|o| o.why.as_str()).collect::<Vec<_>>(),
                vec!["", ""],
                "{tag}"
            );
        }
    }
}

/// The probe row's gate of g, its free end's cap kept at the least by a
/// `least_end_caps` statement of g, is a finding of G13's check of the
/// finished cell, of the kind "end_cap", which the drawing program writes
/// (draw/finishing_relaxed/findings.rs), as the crate's finding carries no
/// kind: The old relaxed_rules_test.py's
/// `EndCapTest.test_a_decline_and_the_check_of_the_finished_cell` held it
/// (commit 4083ff6ed). Unstated, the cap is lengthened, one more relaxed
/// strip of poly, and nothing is found.
#[test]
fn g13_finish_records_an_end_cap_kept_at_the_least_as_an_end_cap() {
    let tech = tech_of("GF180MCUD");
    let mut strips = Vec::new();
    for stated in [false, true] {
        let stmts = if stated {
            vec![relaxation_stmt(
                Relaxed::LeastEndCaps,
                &["g"],
                &[],
                "measured gate load",
            )]
        } else {
            Vec::new()
        };
        let tag = format!("end_cap_kind_{stated}");
        let (mut drawing, mut inputs) = place_nfet_probe_row(&tech, "end_cap_kind", stmts, &tag);
        // The probe's port p, pinned on its line, as the row's module has it.
        let line = Rect::new(-140, PROBE_Y - 2000, 140, PROBE_Y + 2000);
        add_block(&mut drawing, "m3", line, "p");
        let pin = Rect::new(-140, PROBE_Y - 2000, 140, PROBE_Y - 1500);
        add_pin(&mut drawing, "p", "m3", pin);
        let finished = finish_cell(&mut drawing, &mut inputs, &tag);
        let geom = top_geometry(&finished.lib);
        let lines: Vec<_> = geom
            .g13_lines
            .iter()
            .map(|l| {
                let s = l.line.as_option().expect("a line");
                (
                    l.kind.as_known(),
                    s.layer.as_str(),
                    s.net.as_str(),
                    l.explanation.as_known(),
                    l.why.as_str(),
                    l.target_width_nm,
                    l.drawn_width_nm,
                )
            })
            .collect();
        let poly_strips = geom
            .shapes
            .iter()
            .filter(|s| s.relaxed_strip && s.layer == "poly")
            .count();
        if stated {
            assert_eq!(
                lines,
                [(
                    Some(cell_rust_proto::ledare::RelaxedKind::RELAXED_END_CAP),
                    "poly",
                    "g",
                    Some(cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_STATED),
                    "measured gate load",
                    245,
                    220
                )],
                "{tag}"
            );
        } else {
            assert_eq!(lines, [], "{tag}");
        }
        strips.push(poly_strips);
    }
    assert_eq!(strips[1] + 1, strips[0], "{strips:?}");
}

#[test]
fn g13_finish_records_only_stated_available_width() {
    let tech = tech_of("GF180MCUD");
    for opted in [false, true] {
        let stmts = if opted {
            vec![relaxation_stmt(
                Relaxed::NoWidening,
                &["p"],
                &["m3"],
                "measured pin load",
            )]
        } else {
            Vec::new()
        };
        let tag = format!("width_rail_{opted}");
        let (mut drawing, mut inputs) = place_nfet_probe_row(&tech, "width_rail", stmts, &tag);
        let line = Rect::new(-140, PROBE_Y - 2000, 140, PROBE_Y + 2000);
        add_block(&mut drawing, "m3", line, "p");
        add_pin(
            &mut drawing,
            "p",
            "m3",
            Rect::new(-140, PROBE_Y - 2000, 140, PROBE_Y - 1500),
        );

        let finished = finish_cell(&mut drawing, &mut inputs, &tag);
        let geom = top_geometry(&finished.lib);
        let relaxed_m3: Vec<Rect> = geom
            .shapes
            .iter()
            .filter(|s| s.relaxed_strip && s.layer == "m3")
            .map(|s| rect_of(s.rect.as_option()))
            .collect();
        if opted {
            assert_eq!(relaxed_m3, Vec::<Rect>::new(), "{tag}");
            assert_eq!(
                geom.g13_lines,
                vec![G13Line {
                    line: MessageField::some(Shape {
                        layer: "m3".into(),
                        net: "p".into(),
                        rect: rect_msg(line),
                        ..Default::default()
                    }),
                    target_width_nm: 310,
                    drawn_width_nm: 280,
                    explanation:
                        cell_rust_proto::ledare::RelaxedExplanation::RELAXED_EXPLANATION_STATED
                            .into(),
                    why: "measured pin load".into(),
                    kind: cell_rust_proto::ledare::RelaxedKind::RELAXED_WIDTH.into(),
                    ..Default::default()
                }],
                "{tag}"
            );
        } else {
            assert_eq!(geom.g13_lines, Vec::<G13Line>::new(), "{tag}");
            assert!(
                !relaxed_m3.is_empty(),
                "{tag}: expected relaxed m3 strip when not opted out"
            );
        }
    }
}

#[test]
fn g13_records_the_same_whatever_the_order_of_drawing() {
    let tech = tech_of("GF180MCUD");
    const ORDERS: [[&str; 3]; 6] = [
        ["a", "b", "c"],
        ["a", "c", "b"],
        ["b", "a", "c"],
        ["b", "c", "a"],
        ["c", "a", "b"],
        ["c", "b", "a"],
    ];

    struct Case<'a> {
        name: &'a str,
        metal: [(&'a str, Rect); 3],
        pins: [(&'a str, Rect); 3],
        reason: &'a str,
    }

    let cases = [
        Case {
            name: "neighbours",
            metal: [
                ("a", Rect::new(-140, -2000, 140, 2000)),
                ("b", Rect::new(-850, -2000, -450, 2000)),
                ("c", Rect::new(450, -2000, 850, 2000)),
            ],
            pins: [
                ("a", Rect::new(-140, 1500, 140, 2000)),
                ("b", Rect::new(-850, 1500, -450, 2000)),
                ("c", Rect::new(450, 1500, 850, 2000)),
            ],
            reason: "no room: b's m3",
        },
        Case {
            name: "pins",
            metal: [
                ("a", Rect::new(-140, -2000, 140, 2000)),
                ("b", Rect::new(-560, 0, -150, 2000)),
                ("c", Rect::new(150, 0, 560, 2000)),
            ],
            pins: [
                ("a", Rect::new(-140, -2000, 140, -1500)),
                ("b", Rect::new(-160, 0, -150, 2000)),
                ("c", Rect::new(150, 0, 160, 2000)),
            ],
            reason: "no room: b's pin",
        },
    ];

    for case in &cases {
        let metal_map: BTreeMap<&str, Rect> = case.metal.into_iter().collect();
        let pin_map: BTreeMap<&str, Rect> = case.pins.into_iter().collect();
        let mut first_drawing: Option<Vec<u8>> = None;

        for order in ORDERS {
            let module = bare_module("drawing_order", &["a", "b", "c"]);
            let mut inputs = inputs_for(
                clone_tech(&tech),
                module,
                rowless_declarations(),
                Vec::new(),
                empty_parameters(),
                rows_placing::Form::Script,
            );
            let tag = format!("{}_{}{}{}", case.name, order[0], order[1], order[2]);
            // Finish-only rowless drawing: states no pre-row statements and checks
            // pure metal/pin G13 outcome and canonical golden Drawing byte
            // invariance across all 6 drawing orders.
            let mut drawing = Drawing::default();
            add_block(
                &mut drawing,
                "res_mk",
                Rect::new(-3000, -3000, 3000, 3000),
                "",
            );
            for net in order {
                add_block(&mut drawing, "m3", metal_map[net], net);
            }
            for net in order.into_iter().rev() {
                add_pin(&mut drawing, net, "m3", pin_map[net]);
            }

            let finished = finish_cell(&mut drawing, &mut inputs, &tag);
            let geom = top_geometry(&finished.lib);
            assert_eq!(
                geom.g13_outcomes,
                vec![G13Outcome {
                    line: MessageField::some(Shape {
                        layer: "m3".into(),
                        net: "a".into(),
                        rect: rect_msg(Rect::new(-140, -2000, 140, 2000)),
                        ..Default::default()
                    }),
                    reason: case.reason.into(),
                    ..Default::default()
                }],
                "{tag}"
            );
            // Verify golden Drawing bytes (--drawing) decode cleanly and match
            // byte-for-byte across all 6 permutations.
            let decoded =
                GoldenDrawing::decode_from_slice(&finished.drawing_bytes).expect("decode Drawing");
            assert_eq!(decoded.cells.len(), 1, "{tag}");
            match &first_drawing {
                None => first_drawing = Some(finished.drawing_bytes),
                Some(expected) => {
                    assert_eq!(
                        &finished.drawing_bytes, expected,
                        "{tag}: canonical golden Drawing bytes differed across drawing orders"
                    );
                }
            }
        }
    }
}

#[test]
fn the_rows_allow_min_space_are_recorded_in_the_cell() {
    let tech = tech_of("GF180MCUD");
    let stmts = vec![
        relaxation_stmt(Relaxed::AllowMinSpace, &[], &["diff"], "pinned columns"),
        relaxation_stmt(Relaxed::AllowMinSpace, &["p"], &["m3"], "pinned pins"),
    ];
    let (mut drawing, mut inputs) =
        place_nfet_probe_row(&tech, "pinned_rows", stmts, "pinned_rows");
    add_block(
        &mut drawing,
        "m3",
        Rect::new(-200, PROBE_Y - 2000, 200, PROBE_Y + 2000),
        "p",
    );
    add_pin(
        &mut drawing,
        "p",
        "m3",
        Rect::new(-200, PROBE_Y - 2000, 200, PROBE_Y - 1500),
    );

    let finished = finish_cell(&mut drawing, &mut inputs, "pinned_rows");
    let geom = top_geometry(&finished.lib);
    assert_eq!(
        geom.least_rows,
        vec![RelaxationStatement {
            nets: Vec::new(),
            layers: vec!["diff".into()],
            why: "pinned columns".into(),
            at: Vec::new(),
            ..Default::default()
        }]
    );
}

#[test]
fn g13_statements_of_one_kind_cover_each_line_once() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let mut inputs = inputs_for(
        tech,
        module,
        inverter_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "g13_cover_once");

    let initial = vec![Stated::Relaxation(statements::Relaxation {
        kind: Relaxed::NoWidening,
        nets: vec!["a".into()],
        layers: vec!["m3".into()],
        why: "measured load".into(),
        at: Vec::new(),
    })];
    state_on_placed(
        &mut drawing,
        &inputs,
        vec![relaxation_stmt(
            Relaxed::NoWidening,
            &["a"],
            &["m3"],
            "measured load",
        )],
    )
    .expect("first no_widening");
    assert_eq!(drawing_stated(&drawing), initial);

    assert_eq!(
        state_on_placed(
            &mut drawing,
            &inputs,
            vec![relaxation_stmt(
                Relaxed::NoWidening,
                &[],
                &["m3"],
                "measured wiring",
            )],
        ),
        Err((
            "",
            "inverter_1um: no_widening(layers=\"m3\", why='measured wiring'): \
             no_widening(nets=\"a\", layers=\"m3\", why='measured load') covers a's lines on m3 \
             too"
            .into()
        ))
    );
    assert_eq!(drawing_stated(&drawing), initial);

    assert_eq!(
        state_on_placed(
            &mut drawing,
            &inputs,
            vec![relaxation_stmt(
                Relaxed::NoWidening,
                &["a", "y"],
                &[],
                "measured wiring",
            )],
        ),
        Err((
            "",
            "inverter_1um: no_widening(nets=(\"a\", \"y\"), why='measured wiring'): \
             no_widening(nets=\"a\", layers=\"m3\", why='measured load') covers a's lines on m3 \
             too"
            .into()
        ))
    );
    assert_eq!(drawing_stated(&drawing), initial);

    // Disjoint layer, disjoint net, and different relaxation kind all succeed.
    state_on_placed(
        &mut drawing,
        &inputs,
        vec![
            relaxation_stmt(Relaxed::NoWidening, &["a"], &["m2"], "measured wiring"),
            relaxation_stmt(Relaxed::NoWidening, &["y"], &["m3"], "measured wiring"),
            relaxation_stmt(Relaxed::NoEndPads, &["a"], &["m3"], "measured load"),
        ],
    )
    .expect("disjoint relaxations");
    let after_disjoint = vec![
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::NoWidening,
            nets: vec!["a".into()],
            layers: vec!["m3".into()],
            why: "measured load".into(),
            at: Vec::new(),
        }),
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::NoWidening,
            nets: vec!["a".into()],
            layers: vec!["m2".into()],
            why: "measured wiring".into(),
            at: Vec::new(),
        }),
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::NoWidening,
            nets: vec!["y".into()],
            layers: vec!["m3".into()],
            why: "measured wiring".into(),
            at: Vec::new(),
        }),
        Stated::Relaxation(statements::Relaxation {
            kind: Relaxed::NoEndPads,
            nets: vec!["a".into()],
            layers: vec!["m3".into()],
            why: "measured load".into(),
            at: Vec::new(),
        }),
    ];
    assert_eq!(drawing_stated(&drawing), after_disjoint);

    assert_eq!(
        state_on_placed(
            &mut drawing,
            &inputs,
            vec![relaxation_stmt(
                Relaxed::NoEndPads,
                &[],
                &[],
                "measured wiring",
            )],
        ),
        Err((
            "",
            "inverter_1um: no_end_pads(why='measured wiring'): \
             no_end_pads(nets=\"a\", layers=\"m3\", why='measured load') covers a's lines on m3 \
             too"
            .into()
        ))
    );
    assert_eq!(drawing_stated(&drawing), after_disjoint);
}

#[test]
fn g13_opt_out_of_a_paired_net_covers_its_mirror_image() {
    let tech = tech_of("GF180MCUD");
    let module = differential_module(
        &tech,
        DifferentialSpec {
            load: false,
            pairs: true,
            mirrored: false,
            grouped: false,
        },
    );
    let mut inputs = inputs_for(
        tech,
        module,
        differential_rows(false),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "g13_paired_opt_out");

    assert_eq!(
        state_on_placed(
            &mut drawing,
            &inputs,
            vec![relaxation_stmt(
                Relaxed::NoWidening,
                &["inp"],
                &["m3"],
                "measured load",
            )],
        ),
        Err((
            "",
            "differential: no_widening(nets=\"inp\", layers=\"m3\", why='measured load'): \
             inp's mirror image inn needs the same opt-out on the same layers"
                .into()
        ))
    );
    assert_eq!(drawing_stated(&drawing), Vec::<Stated>::new());

    assert_eq!(
        state_on_placed(
            &mut drawing,
            &inputs,
            vec![relaxation_stmt(
                Relaxed::NoEndPads,
                &["inn"],
                &[],
                "measured load",
            )],
        ),
        Err((
            "",
            "differential: no_end_pads(nets=\"inn\", why='measured load'): \
             inn's mirror image inp needs the same opt-out on the same layers"
                .into()
        ))
    );
    assert_eq!(drawing_stated(&drawing), Vec::<Stated>::new());

    state_on_placed(
        &mut drawing,
        &inputs,
        vec![relaxation_stmt(
            Relaxed::NoWidening,
            &["inn", "inp"],
            &["m3"],
            "measured load",
        )],
    )
    .expect("both mirror images in one no_widening");
    state_on_placed(
        &mut drawing,
        &inputs,
        vec![
            relaxation_stmt(Relaxed::NoEndPads, &["inp"], &[], "measured load"),
            relaxation_stmt(Relaxed::NoEndPads, &["inn"], &[], "measured load"),
        ],
    )
    .expect("mirror images paired in one call");
    assert_eq!(
        drawing_stated(&drawing),
        vec![
            Stated::Relaxation(statements::Relaxation {
                kind: Relaxed::NoWidening,
                nets: vec!["inn".into(), "inp".into()],
                layers: vec!["m3".into()],
                why: "measured load".into(),
                at: Vec::new(),
            }),
            Stated::Relaxation(statements::Relaxation {
                kind: Relaxed::NoEndPads,
                nets: vec!["inp".into()],
                layers: Vec::new(),
                why: "measured load".into(),
                at: Vec::new(),
            }),
            Stated::Relaxation(statements::Relaxation {
                kind: Relaxed::NoEndPads,
                nets: vec!["inn".into()],
                layers: Vec::new(),
                why: "measured load".into(),
                at: Vec::new(),
            }),
        ]
    );
}

#[test]
fn g13_pads_no_contact_on_m1_and_judges_each_cut_once() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let mut inputs = inputs_for(
        tech,
        module,
        inverter_declarations(),
        vec![single_cuts_stmt(&["vdd"], &[], SINGLE_CUTS_WHY)],
        empty_parameters(),
        rows_placing::Form::Diagram,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "g13_contact_once");
    route_inverter(&mut drawing, &inputs, Vec::new(), "g13_contact_once");
    let finished = finish_cell(&mut drawing, &mut inputs, "g13_contact_once");
    let geom = top_geometry(&finished.lib);

    assert!(
        !geom.end_pad_outcomes.is_empty(),
        "expected end_pad_outcomes on gf180mcuD inverter"
    );
    assert!(
        geom.end_pad_outcomes.iter().any(|o| o
            .cut
            .as_option()
            .is_some_and(|c| c.layer == "contact")
            && o.metal == "poly"),
        "expected at least one contact-on-poly end_pad_outcome"
    );
    let contact_off_poly: Vec<&EndPadOutcome> = geom
        .end_pad_outcomes
        .iter()
        .filter(|o| o.cut.as_option().is_some_and(|c| c.layer == "contact") && o.metal != "poly")
        .collect();
    assert_eq!(
        contact_off_poly,
        Vec::<&EndPadOutcome>::new(),
        "contact must not be end-padded on any metal other than poly"
    );

    let judged: Vec<(String, Rect, String, String)> = geom
        .end_pad_outcomes
        .iter()
        .map(|o| {
            let cut = o.cut.as_option().expect("cut");
            (
                cut.layer.clone(),
                rect_of(cut.rect.as_option()),
                cut.net.clone(),
                o.metal.clone(),
            )
        })
        .collect();
    let unique: BTreeSet<_> = judged.iter().cloned().collect();
    assert_eq!(
        judged.len(),
        unique.len(),
        "every (cut, metal) must be judged at most once"
    );
}

#[test]
fn g13_keeps_other_nets_off_gates_that_ask_for_no_unrelated_metal() {
    let tech = tech_of("GF180MCUD");
    let grouped_module = differential_module(
        &tech,
        DifferentialSpec {
            load: true,
            pairs: false,
            mirrored: true,
            grouped: true,
        },
    );
    let mut grouped_inputs = inputs_for(
        clone_tech(&tech),
        grouped_module,
        differential_rows(true),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut grouped_drawing = place_through_draw_rows(&mut grouped_inputs, "g13_kept_grouped");
    let kept = draw_finishing::kept_off_gates(&mut grouped_drawing, &mut grouped_inputs)
        .expect("kept_off_gates on grouped");

    assert_eq!(kept.len(), 4);
    let mut net_sets: Vec<Vec<String>> = kept.iter().map(|k| k.nets.clone()).collect();
    net_sets.sort();
    assert_eq!(
        net_sets,
        vec![
            vec!["inn", "t", "vss", "y"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
            vec!["inn", "t", "vss", "y"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
            vec!["inp", "t", "vss", "x"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
            vec!["inp", "t", "vss", "x"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
        ]
    );

    let plain_module = differential_module(
        &tech,
        DifferentialSpec {
            load: true,
            pairs: false,
            mirrored: true,
            grouped: false,
        },
    );
    let mut plain_inputs = inputs_for(
        tech,
        plain_module,
        differential_rows(true),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut plain_drawing = place_through_draw_rows(&mut plain_inputs, "g13_kept_plain");
    let plain_kept = draw_finishing::kept_off_gates(&mut plain_drawing, &mut plain_inputs)
        .expect("kept_off_gates on plain");
    assert_eq!(plain_kept, Vec::new());
}

#[test]
fn g13_keeps_nothing_off_a_group_that_the_layout_waives_but_same_metal() {
    let tech = tech_of("GF180MCUD");
    let module = differential_module(
        &tech,
        DifferentialSpec {
            load: true,
            pairs: false,
            mirrored: true,
            grouped: true,
        },
    );

    let kept_with = |stmts: Vec<Statement>, tag: &str| -> Vec<(Rect, BTreeSet<String>)> {
        let mut inputs = inputs_for(
            clone_tech(&tech),
            module.clone(),
            differential_rows(true),
            Vec::new(),
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let mut drawing = place_through_draw_rows(&mut inputs, tag);
        if !stmts.is_empty() {
            state_on_placed(&mut drawing, &inputs, stmts)
                .unwrap_or_else(|e| panic!("{tag}: state failed: {e:?}"));
        }
        let mut found: Vec<(Rect, BTreeSet<String>)> =
            draw_finishing::kept_off_gates(&mut drawing, &mut inputs)
                .unwrap_or_else(|e| panic!("{tag}: kept_off_gates failed: {e:?}"))
                .into_iter()
                .map(|k| (k.rect, k.nets.into_iter().collect()))
                .collect();
        found.sort_by(|a, b| (a.0.x0, a.0.y0, &a.1).cmp(&(b.0.x0, b.0.y0, &b.1)));
        found
    };

    let waiver = allow_unrelated_stmt(&["M1", "M2"], "the tail's strap");
    let same = same_metal_none_stmt(&["M1", "M2"]);

    let held = kept_with(Vec::new(), "g13_waive_held");
    assert_eq!(held.len(), 4);
    assert_eq!(
        kept_with(vec![waiver.clone()], "g13_waive_only"),
        Vec::new()
    );

    let empty_every: Vec<(Rect, BTreeSet<String>)> = held
        .iter()
        .map(|(rect, _)| (*rect, BTreeSet::new()))
        .collect();
    assert_eq!(
        kept_with(vec![waiver, same.clone()], "g13_waive_and_same"),
        empty_every
    );

    let mut both = held;
    both.extend(empty_every);
    both.sort_by(|a, b| (a.0.x0, a.0.y0, &a.1).cmp(&(b.0.x0, b.0.y0, &b.1)));
    assert_eq!(kept_with(vec![same], "g13_same_only"), both);
}

// ============================================================================
// 2. Equal-gap records (AlikeTest)
// ============================================================================

#[test]
fn alike_is_refused_before_rows() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let inputs = inputs_for(
        tech,
        module,
        rowless_declarations(),
        vec![alike_stmt(
            &[("vdd", "pmos"), ("nmos", "vss")],
            "the test's subject",
        )],
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let err = read_statements_on_rowless(&inputs, "alike_before_rows")
        .expect_err("alike before rows must be refused");
    assert_eq!(
        err,
        script_unplaced(
            "alike_before_rows",
            "inverter_1um: state techniques after place_rows",
        )
    );
}

#[test]
fn alike_finish_records_the_gaps_as_drawn() {
    let tech = tech_of("GF180MCUD");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let mut inputs = inputs_for(
        tech,
        module,
        inverter_declarations(),
        vec![single_cuts_stmt(&["vdd"], &[], SINGLE_CUTS_WHY)],
        empty_parameters(),
        rows_placing::Form::Diagram,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "alike_records");
    route_inverter(
        &mut drawing,
        &inputs,
        vec![alike_stmt(
            &[("vdd", "pmos"), ("nmos", "vss")],
            "the test's subject",
        )],
        "alike_records",
    );
    let finished = finish_cell(&mut drawing, &mut inputs, "alike_records");
    let geom = top_geometry(&finished.lib);
    let placed = draw_lowering::placed_of(&drawing).expect("final placed rows");
    let w_top = row_envelope(&placed, "vdd").y0 - row_envelope(&placed, "pmos").y1;
    let w_bot = row_envelope(&placed, "nmos").y0 - row_envelope(&placed, "vss").y1;
    assert_eq!((w_top, w_bot), (160, 160));
    assert_eq!(
        geom.gaps_alike,
        vec![GapsAlike {
            gaps: vec![
                GapAlike {
                    upper: "vdd".into(),
                    lower: "pmos".into(),
                    width: 160,
                    ..Default::default()
                },
                GapAlike {
                    upper: "nmos".into(),
                    lower: "vss".into(),
                    width: 160,
                    ..Default::default()
                },
            ],
            why: "the test's subject".into(),
            ..Default::default()
        }]
    );
}

// ============================================================================
// 3. Single-cuts statements (SingleCutsTest)
// ============================================================================

#[test]
fn single_cuts_heads_on_a_stated_net_hold_one_cut() {
    let tech = tech_of("SKY130A");
    let module = inverter_module(&tech, "inverter_1um", 1);

    let run = |when: &str| -> (Vec<(String, Rect)>, Vec<i64>) {
        let initial = if when == "before" {
            vec![single_cuts_stmt(&["a"], &[], "the test's subject")]
        } else {
            Vec::new()
        };
        let mut inputs = inputs_for(
            clone_tech(&tech),
            module.clone(),
            inverter_declarations(),
            initial,
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let mut drawing = place_through_draw_rows(&mut inputs, &format!("single_heads_{when}"));
        if when == "after" {
            state_on_placed(
                &mut drawing,
                &inputs,
                vec![single_cuts_stmt(&["a"], &[], "the test's subject")],
            )
            .expect("state single_cuts after rows");
        }
        let placed = draw_lowering::placed_of(&drawing).expect("placed rows");
        (head_cuts(&drawing, &tech), adjacent_gaps(&placed))
    };

    let (unstated_heads, unstated_gaps) = run("unstated");
    let (before_heads, _before_gaps) = run("before");
    let (after_heads, after_gaps) = run("after");

    assert_eq!(after_heads, before_heads);
    assert_eq!((before_heads.len(), unstated_heads.len()), (4, 8));
    // Placed again at the gaps at which they stood.
    assert_eq!(after_gaps, unstated_gaps);
}

#[test]
fn single_cuts_heads_drawn_again_measure_the_rows_again() {
    let base_pdk = pdk_of("SKY130A");
    let base_tech = Tech::new(base_pdk.clone()).expect("sky130A tech");

    let well_space = |tech: &Tech, stated: bool, tag: &str| -> f64 {
        let module = inverter_module(tech, "inverter_1um", 1);
        let stmts = if stated {
            vec![single_cuts_stmt(&["a"], &[], "the test's subject")]
        } else {
            Vec::new()
        };
        let mut inputs = inputs_for(
            clone_tech(tech),
            module,
            inverter_declarations(),
            stmts,
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let drawing = place_through_draw_rows(&mut inputs, tag);
        let placed = draw_lowering::placed_of(&drawing).expect("placed");
        let rows = placed.rows.as_option().expect("rows");
        let nmos_idx = rows
            .rows
            .iter()
            .position(|r| r.name == "nmos")
            .expect("nmos row");
        let nmos_active = rect_of(placed.placed_rows[nmos_idx].active.as_option());
        let tap_shapes: Vec<(taps::Layer, Rect)> = rows
            .shapes
            .iter()
            .filter_map(|s| {
                taps::Layer::of(&s.layer).map(|layer| (layer, rect_of(s.rect.as_option())))
            })
            .collect();
        let read = taps::read(&tap_shapes);
        let tap_drawing = taps::Drawing {
            wells: read.wells.into_iter().map(|i| tap_shapes[i].1).collect(),
            contacts: read.contacts.into_iter().map(|i| tap_shapes[i].1).collect(),
            ncomp: read.ncomp.into_iter().map(|i| tap_shapes[i].1).collect(),
        };
        taps::Distances::new(tap_drawing)
            .well_space(&nmos_active, 50_000)
            .expect("well_space")
    };

    let two = well_space(&base_tech, false, "remeasure_two");
    let one = well_space(&base_tech, true, "remeasure_one");
    assert_eq!((two, one), (1780.0, 1100.0));

    // Step sky130A's latch-up distance from 6 um to 9 um at the literal
    // midpoint (1440 nm) between the measured 1100 nm (one cut) and 1780 nm
    // (two cuts) n-diffusion-to-n-well spaces.
    const MIDPOINT_NM: i64 = 1_440;
    let mut varied_pdk = base_pdk;
    let signoff = varied_pdk.signoff.get_or_insert_default();
    let mut td = signoff
        .tap_distance
        .as_option()
        .cloned()
        .unwrap_or_default();
    td.answer = Some(tap_distance::Answer::Limits(Box::new(TapDistances {
        rules: vec![TapRule {
            device_class: "core".into(),
            well_space_within_nm: 50_000,
            steps: vec![
                TapStep {
                    well_space_nm: 0,
                    distance_nm: 6_000,
                    ..Default::default()
                },
                TapStep {
                    well_space_nm: MIDPOINT_NM,
                    distance_nm: 9_000,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    })));
    signoff.tap_distance = MessageField::some(td);
    let varied_tech = Tech::new(varied_pdk).expect("varied sky130A tech");
    let module = inverter_module(&varied_tech, "inverter_1um", 1);

    let mut fresh_inputs = inputs_for(
        clone_tech(&varied_tech),
        module.clone(),
        inverter_declarations(),
        vec![single_cuts_stmt(&["a"], &[], "the test's subject")],
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let fresh = place_through_draw_rows(&mut fresh_inputs, "remeasure_fresh");
    let expected = draw_lowering::placed_of(&fresh).expect("fresh placed");
    let expected_rows = expected.rows.as_option().expect("expected rows");

    let expected_stepped = vec![
        Stepped {
            row: "nmos".into(),
            steps: vec![
                StepReach {
                    limit: 6_000,
                    reach: MessageField::some(Reach {
                        lower: "vss".into(),
                        upper: "nmos".into(),
                        most: 6_139,
                        reason: "row nmos within sky130A's latch-up distance, 6 um, of tap row \
                                 vss: vss and nmos at most 4.699 um further apart than at their \
                                 least"
                            .into(),
                        ..Default::default()
                    }),
                    apart: Vec::new(),
                    ..Default::default()
                },
                StepReach {
                    limit: 9_000,
                    reach: MessageField::some(Reach {
                        lower: "vss".into(),
                        upper: "nmos".into(),
                        most: 9_139,
                        reason: "row nmos within sky130A's latch-up distance, 9 um, of tap row \
                                 vss: vss and nmos at most 7.699 um further apart than at their \
                                 least"
                            .into(),
                        ..Default::default()
                    }),
                    apart: vec![Apart {
                        lower: "nmos".into(),
                        upper: "pmos".into(),
                        least: 1_620,
                        reason: "row nmos at 1.44 um of n-diffusion from an n-well: nmos's and \
                                 the well"
                            .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        Stepped {
            row: "pmos".into(),
            steps: vec![
                StepReach {
                    limit: 6_000,
                    reach: MessageField::some(Reach {
                        lower: "pmos".into(),
                        upper: "vdd".into(),
                        most: 5_980,
                        reason: "row pmos within sky130A's latch-up distance, 6 um, of tap row \
                                 vdd: pmos and vdd at most 3.71 um further apart than at their \
                                 least"
                            .into(),
                        ..Default::default()
                    }),
                    apart: Vec::new(),
                    ..Default::default()
                },
                StepReach {
                    limit: 9_000,
                    reach: MessageField::some(Reach {
                        lower: "pmos".into(),
                        upper: "vdd".into(),
                        most: 8_980,
                        reason: "row pmos within sky130A's latch-up distance, 9 um, of tap row \
                                 vdd: pmos and vdd at most 6.71 um further apart than at their \
                                 least"
                            .into(),
                        ..Default::default()
                    }),
                    apart: vec![Apart {
                        lower: "nmos".into(),
                        upper: "pmos".into(),
                        least: 1_620,
                        reason: "row pmos at 1.44 um of n-diffusion from an n-well: nmos's and \
                                 the well"
                            .into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ];
    let expected_reaches = vec![
        Reach {
            lower: "vss".into(),
            upper: "nmos".into(),
            most: 9_139,
            reason: "row nmos within its latch-up distance at every step of it: vss and nmos at \
                     most 7.699 um further apart than at their least"
                .into(),
            ..Default::default()
        },
        Reach {
            lower: "pmos".into(),
            upper: "vdd".into(),
            most: 8_980,
            reason: "row pmos within its latch-up distance at every step of it: pmos and vdd at \
                     most 6.71 um further apart than at their least"
                .into(),
            ..Default::default()
        },
    ];
    assert_eq!(expected_rows.stepped, expected_stepped);
    assert_eq!(expected_rows.reaches, expected_reaches);

    let mut late_inputs = inputs_for(
        varied_tech,
        module,
        inverter_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut late = place_through_draw_rows(&mut late_inputs, "remeasure_late");
    let before = draw_lowering::placed_of(&late).expect("before placed");
    let before_rows = before.rows.as_option().expect("before rows");
    // At 1780 nm (>= 1440 nm), two-cut heads already start at the 9 um step so
    // no row has stepped reaches yet.
    assert_eq!(before_rows.stepped, Vec::<Stepped>::new());

    state_on_placed(
        &mut late,
        &late_inputs,
        vec![single_cuts_stmt(&["a"], &[], "the test's subject")],
    )
    .expect("state single_cuts after rows");
    let again = draw_lowering::placed_of(&late).expect("again placed");
    let again_rows = again.rows.as_option().expect("again rows");
    assert_eq!(again_rows.reaches, expected_reaches);
    assert_eq!(again_rows.stepped, expected_stepped);
}

#[test]
fn single_cuts_stated_after_other_drawing_is_refused() {
    let tech = tech_of("SKY130A");
    let module = inverter_module(&tech, "inverter_1um", 1);
    let mut inputs = inputs_for(
        clone_tech(&tech),
        module,
        inverter_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "single_after_via");
    add_generated_via(&mut drawing, &tech, "a", (0, 0), ("m1", "m2"), &[], 1);
    let shapes_before = drawing.cell.shapes.clone();

    let expected = (
        "",
        "inverter_1um: state single_cuts before drawing anything but the rows, whose heads it \
         draws again"
            .into(),
    );

    let err = state_on_placed(
        &mut drawing,
        &inputs,
        vec![single_cuts_stmt(&["a"], &[], "the test's subject")],
    )
    .expect_err("single_cuts after other drawing must be refused");
    assert_eq!(err, expected);
    assert_eq!(drawing_stated(&drawing), Vec::<Stated>::new());
    assert_eq!(drawing.cell.shapes, shapes_before);

    // Multi-statement call: an earlier valid statement in the same call is also
    // rolled back when `replaced` refuses `single_cuts`.
    let err = state_on_placed(
        &mut drawing,
        &inputs,
        vec![
            relaxation_stmt(Relaxed::NoWidening, &["a"], &["m3"], "measured load"),
            single_cuts_stmt(&["a"], &[], "the test's subject"),
        ],
    )
    .expect_err("batch with late single_cuts must be refused");
    assert_eq!(err, expected);
    assert_eq!(drawing_stated(&drawing), Vec::<Stated>::new());
    assert_eq!(drawing.cell.shapes, shapes_before);
}

#[test]
fn single_cuts_refused_statements_state_none() {
    let tech = tech_of("SKY130A");
    let module = differential_module(
        &tech,
        DifferentialSpec {
            load: false,
            pairs: true,
            mirrored: false,
            grouped: false,
        },
    );
    let mut inputs = inputs_for(
        tech,
        module,
        differential_rows(false),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "single_refused_none");

    let bias_stmt = single_cuts_stmt(&["bias"], &[], "the test's subject");
    state_on_placed(&mut drawing, &inputs, vec![bias_stmt]).expect("initial single_cuts");
    let initial = vec![Stated::SingleCuts(statements::SingleCuts {
        nets: vec!["bias".into()],
        why: "the test's subject".into(),
        at: Vec::new(),
    })];
    assert_eq!(drawing_stated(&drawing), initial);

    let bad_cases = [
        (
            single_cuts_stmt(&["nosuch"], &[], "w"),
            "differential: single_cuts(\"nosuch\", why='w'): differential has no net 'nosuch'",
        ),
        (
            single_cuts_stmt(&["bias", "t"], &[], "w"),
            "differential: single_cuts((\"bias\", \"t\"), why='w'): bias already keep single \
             cuts, by single_cuts(\"bias\", why='the test\\'s subject')",
        ),
        (
            single_cuts_stmt(&["x"], &[], "w"),
            "differential: single_cuts(\"x\", why='w'): x's image under the schematic's symmetry, \
             y, keeps two cuts: state it too, as mirror images take their cuts alike",
        ),
    ];
    for (bad, expected) in bad_cases {
        let err = state_on_placed(
            &mut drawing,
            &inputs,
            vec![single_cuts_stmt(&["vss"], &[], "w"), bad],
        )
        .expect_err("bad single_cuts must be refused");
        assert_eq!(err, ("", expected.into()));
        assert_eq!(drawing_stated(&drawing), initial);
    }

    // Malformed single_cuts statements (empty nets / blank why) are also refused
    // as ValueError from `statements::from_message` without modifying statements.
    for (bad, expected) in [
        (
            single_cuts_stmt(&[], &[], "w"),
            "single_cuts((), why='w'): name a net, or nets, that keep single cuts",
        ),
        (
            single_cuts_stmt(&["t"], &[], " "),
            "single_cuts(\"t\", why=' '): say why the nets keep single cuts (why=...), which the \
             sign-off table names",
        ),
    ] {
        let err = state_on_placed(&mut drawing, &inputs, vec![bad])
            .expect_err("malformed single_cuts must be refused");
        assert_eq!(err, ("ValueError", expected.into()));
        assert_eq!(drawing_stated(&drawing), initial);
    }

    // A net and its mirror image together hold.
    state_on_placed(
        &mut drawing,
        &inputs,
        vec![single_cuts_stmt(&["x", "y"], &[], "the test's subject")],
    )
    .expect("mirror pair single_cuts");
    assert_eq!(
        drawing_stated(&drawing),
        vec![
            Stated::SingleCuts(statements::SingleCuts {
                nets: vec!["bias".into()],
                why: "the test's subject".into(),
                at: Vec::new(),
            }),
            Stated::SingleCuts(statements::SingleCuts {
                nets: vec!["x".into(), "y".into()],
                why: "the test's subject".into(),
                at: Vec::new(),
            }),
        ]
    );
}

#[test]
fn single_cuts_at_vias_refused_statements_state_none() {
    let tech = tech_of("SKY130A");
    let module = differential_module(
        &tech,
        DifferentialSpec {
            load: false,
            pairs: true,
            mirrored: false,
            grouped: false,
        },
    );
    let mut inputs = inputs_for(
        tech,
        module,
        differential_rows(false),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut drawing = place_through_draw_rows(&mut inputs, "single_at_refused_none");

    state_on_placed(
        &mut drawing,
        &inputs,
        vec![single_cuts_stmt(&["bias"], &["v1"], "the test's subject")],
    )
    .expect("initial single_cuts at v1");
    let initial = vec![Stated::SingleCuts(statements::SingleCuts {
        nets: vec!["bias".into()],
        why: "the test's subject".into(),
        at: vec!["v1".into()],
    })];
    assert_eq!(drawing_stated(&drawing), initial);

    for (bad, expected) in [
        (
            single_cuts_stmt(&["bias"], &[], "w"),
            "differential: single_cuts(\"bias\", why='w'): bias would keep single cuts at every \
             connection, by single_cuts(\"bias\", why='w'), and at the vias that \
             single_cuts(\"bias\", at=\"v1\", why='the test\\'s subject') names: state a net \
             whole or by its vias, not both",
        ),
        (
            single_cuts_stmt(&["bias", "t"], &["v0", "v1"], "w"),
            "differential: single_cuts((\"bias\", \"t\"), at=(\"v0\", \"v1\"), why='w'): \
             single_cuts(\"bias\", at=\"v1\", why='the test\\'s subject') names v1 too",
        ),
    ] {
        let err = state_on_placed(
            &mut drawing,
            &inputs,
            vec![single_cuts_stmt(&["vss"], &[], "w"), bad],
        )
        .expect_err("conflicting single_cuts at via must be refused");
        assert_eq!(err, ("", expected.into()));
        assert_eq!(drawing_stated(&drawing), initial);
    }

    for (bad, expected) in [
        (
            single_cuts_stmt(&["t"], &["v", "v"], "w"),
            "single_cuts(\"t\", at=(\"v\", \"v\"), why='w'): names v twice",
        ),
        (
            single_cuts_stmt(&["t"], &["v", " "], "w"),
            "single_cuts(\"t\", at=(\"v\", \" \"), why='w'): name each via that keeps one cut \
             (at=...) by its routing object's name",
        ),
    ] {
        let err = state_on_placed(&mut drawing, &inputs, vec![bad])
            .expect_err("malformed at-vias must be refused");
        assert_eq!(err, ("ValueError", expected.into()));
        assert_eq!(drawing_stated(&drawing), initial);
    }

    state_on_placed(
        &mut drawing,
        &inputs,
        vec![
            single_cuts_stmt(&["bias"], &["v2"], "another reason"),
            single_cuts_stmt(&["x"], &["vx"], "w"),
        ],
    )
    .expect("valid at-via statements");
    let after_valid = vec![
        Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["bias".into()],
            why: "the test's subject".into(),
            at: vec!["v1".into()],
        }),
        Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["bias".into()],
            why: "another reason".into(),
            at: vec!["v2".into()],
        }),
        Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["x".into()],
            why: "w".into(),
            at: vec!["vx".into()],
        }),
    ];
    assert_eq!(drawing_stated(&drawing), after_valid);

    // A net stated whole whose mirror image is stated by its vias is refused.
    let err = state_on_placed(
        &mut drawing,
        &inputs,
        vec![single_cuts_stmt(&["y"], &[], "w")],
    )
    .expect_err("whole net whose image is stated by vias must be refused");
    assert_eq!(
        err,
        (
            "",
            "differential: single_cuts(\"y\", why='w'): y's image under the schematic's symmetry, \
             x, is stated by its vias: state both whole or both by their vias, as mirror images \
             take their cuts alike"
                .into()
        )
    );
    assert_eq!(drawing_stated(&drawing), after_valid);
}

#[test]
fn single_cuts_from_parameters_draws_fewer_cuts_and_records_in_cell() {
    let tech = tech_of("SKY130A");
    let w_1um = Length {
        value: Some(length::Value::Nm(1_000)),
        ..Default::default()
    }
    .encode_to_vec();
    let sc_a = SingleCuts {
        nets: vec!["a".into()],
        why: Some("the test's subject".into()),
        ..Default::default()
    }
    .encode_to_vec();
    let params = layout_test_params("Stated", &[(1, w_1um), (2, sc_a)]);

    let extracted =
        stated_parameters::parameters_single_cuts(&params).expect("extract parameters single_cuts");
    assert_eq!(
        extracted,
        vec![Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["a".into()],
            why: "the test's subject".into(),
            at: Vec::new(),
        })]
    );

    // `at` vias sorted; empty and NoParameters give empty; TwiceStated refused.
    let sc_at = SingleCuts {
        nets: vec!["a".into()],
        why: Some("w".into()),
        at: vec!["v2".into(), "v1".into()],
        ..Default::default()
    }
    .encode_to_vec();
    let params_at = layout_test_params("Stated", &[(2, sc_at)]);
    assert_eq!(
        stated_parameters::parameters_single_cuts(&params_at).expect("extract at"),
        vec![Stated::SingleCuts(statements::SingleCuts {
            nets: vec!["a".into()],
            why: "w".into(),
            at: vec!["v1".into(), "v2".into()],
        })]
    );
    assert_eq!(
        stated_parameters::parameters_single_cuts(&layout_test_params("Stated", &[]))
            .expect("empty Stated"),
        Vec::new()
    );
    assert_eq!(
        stated_parameters::parameters_single_cuts(&empty_parameters()).expect("NoParameters"),
        Vec::new()
    );
    assert_eq!(
        stated_parameters::parameters_single_cuts(&layout_test_params("TwiceStated", &[])),
        Err(
            "the parameters have 2 fields of single cuts (first, second): a block states them in \
             one top-level repeated ledare.SingleCuts field"
                .into()
        )
    );

    // Procedural-layout flow: state the extracted SingleCuts before placing
    // rows, route, and finish; verify fewer head cuts and cell.single_cuts.
    let module = inverter_module(&tech, "stated_inverter", 1);
    let stated_msgs: Vec<Statement> = extracted.iter().map(statements::to_message).collect();
    let mut drawn_inputs = inputs_for(
        clone_tech(&tech),
        module.clone(),
        inverter_declarations(),
        stated_msgs,
        params,
        rows_placing::Form::Script,
    );
    let mut drawn = place_through_draw_rows(&mut drawn_inputs, "params_single_drawn");
    route_inverter(&mut drawn, &drawn_inputs, Vec::new(), "params_single_drawn");
    let finished = finish_cell(&mut drawn, &mut drawn_inputs, "params_single_drawn");
    let geom = top_geometry(&finished.lib);
    assert_eq!(
        geom.single_cuts,
        vec![SingleCuts {
            nets: vec!["a".into()],
            why: Some("the test's subject".into()),
            at: Vec::new(),
            ..Default::default()
        }]
    );

    let mut unstated_inputs = inputs_for(
        clone_tech(&tech),
        inverter_module(&tech, "inverter_1um", 1),
        inverter_declarations(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut unstated = place_through_draw_rows(&mut unstated_inputs, "params_single_unstated");
    route_inverter(
        &mut unstated,
        &unstated_inputs,
        Vec::new(),
        "params_single_unstated",
    );
    let drawn_heads = head_cuts(&drawn, &tech);
    let unstated_heads = head_cuts(&unstated, &tech);
    assert!(!drawn_heads.is_empty());
    assert!(drawn_heads.len() < unstated_heads.len());

    // Parameter extraction for NoMatchedEnclosures (Declined / TwiceDeclined /
    // NoParameters): sorted devices, empty when absent, two-field refusal.
    let nme_pair = NoMatchedEnclosures {
        devices: vec!["M2".into(), "M1".into()],
        why: Some("the test's subject".into()),
        ..Default::default()
    }
    .encode_to_vec();
    let nme_all = NoMatchedEnclosures {
        devices: Vec::new(),
        why: Some("every matched device".into()),
        ..Default::default()
    }
    .encode_to_vec();
    let declined_params = layout_test_params("Declined", &[(1, nme_pair), (1, nme_all)]);
    assert_eq!(
        stated_parameters::parameters_no_matched_enclosures(&declined_params)
            .expect("extract Declined"),
        vec![
            Stated::NoMatchedEnclosures(statements::NoMatchedEnclosures {
                devices: vec!["M1".into(), "M2".into()],
                why: "the test's subject".into(),
            }),
            Stated::NoMatchedEnclosures(statements::NoMatchedEnclosures {
                devices: Vec::new(),
                why: "every matched device".into(),
            }),
        ]
    );
    assert_eq!(
        stated_parameters::parameters_no_matched_enclosures(&layout_test_params("Declined", &[]))
            .expect("empty Declined"),
        Vec::new()
    );
    assert_eq!(
        stated_parameters::parameters_no_matched_enclosures(&empty_parameters())
            .expect("NoParameters"),
        Vec::new()
    );
    assert_eq!(
        stated_parameters::parameters_no_matched_enclosures(&layout_test_params(
            "TwiceDeclined",
            &[],
        )),
        Err(
            "the parameters have 2 fields of matched devices' least enclosures (first, second): \
             a block states them in one top-level repeated ledare.NoMatchedEnclosures field"
                .into()
        )
    );
}

// ============================================================================
// 4. No-matched-enclosures statements (NoMatchedEnclosuresTest)
// ============================================================================

#[test]
fn no_matched_enclosures_refuses_invalid_statements() {
    let sky = pdk_of("SKY130A");
    let tech = Tech::new(sky.clone()).expect("sky130A tech");
    let pair = matched_pair_module(&tech, true);

    // Partial matched group and unmatched device are refused before rows.
    for (devices, expected) in [
        (
            vec!["M1"],
            "pair: no_matched_enclosures(\"M1\", why='a test\\'s'): names M1 of the matched group \
             M1+M2 but not M2, whose cuts are drawn alike: name the group whole",
        ),
        (
            vec!["M3"],
            "pair: no_matched_enclosures(\"M3\", why='a test\\'s'): M3 is no matched transistor \
             or resistor of pair",
        ),
    ] {
        let inputs = inputs_for(
            clone_tech(&tech),
            pair.clone(),
            rowless_declarations(),
            vec![no_matched_enclosures_stmt(&devices, "a test's")],
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let err = read_statements_on_rowless(&inputs, "nme_bad")
            .expect_err("invalid no_matched_enclosures must be refused");
        assert_eq!(err, script_unplaced("nme_bad", expected));
    }

    // Stated after rows are placed -> refused ("before anything is drawn").
    let pair_rows = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "row0".into(),
                        left: vec!["M1".into(), "M2".into(), "M3".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "b".into(),
                        net: "b".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut late_inputs = inputs_for(
        clone_tech(&tech),
        pair.clone(),
        pair_rows,
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let mut late = place_through_draw_rows(&mut late_inputs, "nme_late");
    let err = state_on_placed(
        &mut late,
        &late_inputs,
        vec![no_matched_enclosures_stmt(&[], "a test's")],
    )
    .expect_err("late no_matched_enclosures must be refused");
    assert_eq!(
        err,
        (
            "",
            "pair: no_matched_enclosures(why='a test\\'s'): state the matched devices' least \
             enclosures before anything is drawn, as the rows and the resistors draw by them"
                .into()
        )
    );

    // PDK holding no matched-cuts figure -> refused ("nothing to decline").
    let unheld_tech = Tech::new(unheld_pdk(&sky)).expect("unheld sky130A tech");
    let unheld_inputs = inputs_for(
        clone_tech(&unheld_tech),
        matched_pair_module(&unheld_tech, true),
        rowless_declarations(),
        vec![no_matched_enclosures_stmt(&[], "a test's")],
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let err = read_statements_on_rowless(&unheld_inputs, "nme_unheld")
        .expect_err("unheld PDK must refuse no_matched_enclosures");
    assert_eq!(
        err,
        script_unplaced(
            "nme_unheld",
            "pair: no_matched_enclosures(why='a test\\'s'): sky130A holds no figure for a matched \
             device's cuts, so there is nothing to decline",
        )
    );

    // Block with no matched transistor or resistor -> refused.
    let unmatched_inputs = inputs_for(
        clone_tech(&tech),
        matched_pair_module(&tech, false),
        rowless_declarations(),
        vec![no_matched_enclosures_stmt(&[], "a test's")],
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let err = read_statements_on_rowless(&unmatched_inputs, "nme_unmatched")
        .expect_err("unmatched block must refuse no_matched_enclosures");
    assert_eq!(
        err,
        script_unplaced(
            "nme_unmatched",
            "unmatched: no_matched_enclosures(why='a test\\'s'): unmatched has no matched \
             transistor or resistor, so there is nothing to decline",
        )
    );

    // Blank reason is refused as written.
    let blank_inputs = inputs_for(
        tech,
        pair,
        rowless_declarations(),
        vec![no_matched_enclosures_stmt(&["M1"], " ")],
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let err = read_statements_on_rowless(&blank_inputs, "nme_blank")
        .expect_err("blank why must be refused");
    assert_eq!(
        err,
        script_unplaced(
            "nme_blank",
            "no_matched_enclosures(\"M1\", why=' '): say why the devices keep their cuts' least \
             enclosures (why=...), which the sign-off table names",
        )
    );
}

#[test]
fn no_matched_enclosures_whole_groups_hold() {
    let tech = tech_of("SKY130A");
    let pair = matched_pair_module(&tech, true);
    let pair_rows = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "row0".into(),
                        left: vec!["M1".into(), "M2".into(), "M3".into()],
                        sd: str_value("down"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "b".into(),
                        net: "b".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Baseline without statement: both M1 and M2 are enclosed as matched.
    assert_eq!(
        rows_inputs::matched(&pair, &[]),
        BTreeSet::from(["M1".to_string(), "M2".to_string()])
    );
    let mut baseline_inputs = inputs_for(
        clone_tech(&tech),
        pair.clone(),
        pair_rows.clone(),
        Vec::new(),
        empty_parameters(),
        rows_placing::Form::Script,
    );
    let baseline_drawing = place_through_draw_rows(&mut baseline_inputs, "nme_baseline");

    for devices in [vec!["M1", "M2"], Vec::new()] {
        let mut inputs = inputs_for(
            clone_tech(&tech),
            pair.clone(),
            pair_rows.clone(),
            vec![no_matched_enclosures_stmt(&devices, "a test's")],
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let tag = format!("nme_whole_{}", devices.len());
        let drawing = place_through_draw_rows(&mut inputs, &tag);
        let expected_devices: Vec<String> = devices.iter().map(|s| (*s).to_string()).collect();
        let expected_stated = vec![Stated::NoMatchedEnclosures(
            statements::NoMatchedEnclosures {
                devices: expected_devices,
                why: "a test's".into(),
            },
        )];
        assert_eq!(drawing_stated(&drawing), expected_stated, "{tag}");
        assert_eq!(
            rows_inputs::matched(&pair, &expected_stated),
            BTreeSet::new(),
            "{tag}: matched cuts must be cleared when declined"
        );
        assert_ne!(
            drawing.cell.shapes, baseline_drawing.cell.shapes,
            "{tag}: declining matched enclosures must change the drawn cut enclosures"
        );
    }
}

// ============================================================================
// 5. Native-row dummy checks after geometry edits (NativeRowsTest)
// ============================================================================

#[test]
fn native_dummy_check_survives_authored_routing() {
    let tech = tech_of("GF180MCUD");
    let module = nfet_module(&tech);
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "device".into(),
                        left: vec!["M1".into()],
                        sd: str_value("up"),
                        dummies: int_value(1),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "ground".into(),
                        net: "s".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let build_pinned = |tag: &str| -> (Drawing, Inputs) {
        let mut inputs = inputs_for(
            clone_tech(&tech),
            module.clone(),
            declarations.clone(),
            Vec::new(),
            empty_parameters(),
            rows_placing::Form::Script,
        );
        let mut drawing = place_through_draw_rows(&mut inputs, tag);
        for net in ["d", "g", "s"] {
            let rect = drawing
                .cell
                .shapes
                .iter()
                .find(|s| s.layer == "m1" && s.net == net)
                .map(|s| rect_of(s.rect.as_option()))
                .unwrap_or_else(|| panic!("m1 shape for {net}"));
            add_pin(&mut drawing, net, "m1", rect);
        }
        (drawing, inputs)
    };

    // Positive control: on the unmodified row, the dummy check passes (zero
    // dummy problems); finish stops only at connectivity because `s` is not
    // wired between the tap, source, and dummy gates.
    let (mut ok_drawing, mut ok_inputs) = build_pinned("nfet_dummy_ok");
    let (ok_checked, ok_failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(ok_failure.is_none(), "unexpected failure: {ok_failure:?}");
    assert_eq!(ok_checked.terminal, "refuse");
    assert_eq!(
        ok_checked
            .steps
            .iter()
            .find(|(step, _)| *step == "rows_techniques")
            .map(|(_, problems)| problems.as_slice()),
        Some(&[][..]),
        "unmodified row must pass the dummy check cleanly"
    );
    assert_eq!(
        ok_checked.refusal.as_deref(),
        Some(
            "nfet:\n  s is in 3 unconnected pieces, e.g. at tap (-1.38, 0)-(1.38, 0.36) um; \
             m1 (-1.33, 1.595)-(-1.07, 2.405) um; poly (0.66, 1.03)-(0.94, 2.72) um\n\n\
             Rows:\nNative rows (top to bottom):\n\
             row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): active y = 1.5 to 2.5 um; \
             furthest point (-1.38, 2.5) um, tap distance 2.217 um, limit 20 um, held by tap row \
             ground\n\
             tap(\"s\", name=\"ground\"): active y = 0 to 0.36 um\n\
             gaps (nm): (190,), stated as (auto)"
        )
    );

    // Removing the leftmost channel diffusion breaks the promised end dummy and
    // finish refuses it from the drawn shapes (before connectivity runs).
    let (mut bad_drawing, mut bad_inputs) = build_pinned("nfet_dummy_broken");
    let mut channels: Vec<(i64, usize)> = bad_drawing
        .cell
        .shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        .map(|(idx, s)| (rect_of(s.rect.as_option()).x0, idx))
        .collect();
    channels.sort_by_key(|(x0, _)| *x0);
    assert_eq!(channels.len(), 3, "expected 1 active + 2 dummy channels");
    bad_drawing.cell.shapes.remove(channels[0].1);

    let (bad_checked, bad_failure) = draw_finishing::checked(&mut bad_drawing, &mut bad_inputs);
    assert!(bad_failure.is_none(), "unexpected failure: {bad_failure:?}");
    assert_eq!(bad_checked.terminal, "refuse");
    let dummy_problems = bad_checked
        .steps
        .iter()
        .find(|(step, _)| *step == "rows_techniques")
        .map(|(_, problems)| problems.clone())
        .expect("rows_techniques step ran");
    assert_eq!(
        dummy_problems,
        vec![
            "rows[0], row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): at its left end, the \
             finger at x = -0.14 um has its gate on g, not the bulk, s",
            "rows[0], row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): its band has 0 fingers \
             within its dummies, where its devices' places have 1, so the diffusion between them \
             can't be checked against its marks",
        ]
    );
    assert!(
        !bad_checked
            .steps
            .iter()
            .any(|(step, _)| *step == "connectivity"),
        "connectivity must not run after rows_techniques failed"
    );
    assert_eq!(
        bad_checked.refusal.as_deref(),
        Some(
            "nfet:\n  rows[0], row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): at its left \
             end, the finger at x = -0.14 um has its gate on g, not the bulk, s\n  \
             rows[0], row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): its band has 0 fingers \
             within its dummies, where its devices' places have 1, so the diffusion between them \
             can't be checked against its marks\n\n\
             Rows:\nNative rows (top to bottom):\n\
             row(\"M1\", sd=\"up\", dummies=1, name=\"device\"): active y = 1.5 to 2.5 um; \
             furthest point (-1.38, 2.5) um, tap distance 2.217 um, limit 20 um, held by tap row \
             ground\n\
             tap(\"s\", name=\"ground\"): active y = 0 to 0.36 um\n\
             gaps (nm): (190,), stated as (auto)"
        )
    );
}
