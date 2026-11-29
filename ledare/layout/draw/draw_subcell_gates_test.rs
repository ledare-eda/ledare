// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `finish`'s check of the same metal over a matched group's gates
//! (`same_metal`), G13's keep-off and waiver rules, lowering steering, and
//! split-group partial statements where a block's subcells draw the group
//! (moved from `ledare/layout/subcell_gates_test.py`,
//! `docs/proposals/done/layout_in_rust.md` step 17).

use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{
    AllowUnrelatedConductors, Geometry, Library, OpenLayers, Placement, Shape, cell,
    shape::Source as ShapeSource,
};
use cell_tree::Tree;
use child_cells::{Child, Children};
use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package, Polarity,
    Port, device, intent, match_group, module, port,
};
use draw_finishing::Placed;
use draw_inputs::{Failure, Inputs, Source};
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::{Expanded, PassedPin};
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing::{
    Graph, Node, Pin as GraphPin, SameMetal as GraphSameMetal, Segment, Via, node, pin,
    same_metal as graph_same_metal_proto, segment,
};
use part_rust_proto::ledare::stick::Part;
use pdk_rust_proto::ledare::{Pdk, matched_cuts};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, StatedGap, Subcell, Taps, Transistors,
    Value, declared_row, stated_gap, value,
};
use statements_rust_proto::ledare::{SameMetal, Statement, Statements, same_metal, statement};
use tech::Tech;
use techniques::matched_gates::{Stated as GateStated, drawn_gates};
use techniques::stated_metal::Metal;

const PORTS: &[&str] = &["a", "b", "vss", "x"];
const TAP_PINS: &[&str] = &["vss.rail.0", "vss.rail.1", "vss.rail.2", "vss.rail.pin"];

#[derive(Clone, Copy)]
enum MatchKind {
    Moderate,
    Precise,
}

fn runfile_bytes(env_var: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} rlocation path"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).unwrap_or_else(|e| panic!("read {env_var}: {e}"))
}

/// `matched_pair_case.drawn_cuts_pdk`: on sky130A tap distance 15 um and
/// matched cuts unchecked so 1 um gates stay clear of li; gf180mcuD as loaded.
fn drawn_cuts_tech(env_var: &str) -> Tech {
    let mut pdk = Pdk::decode_from_slice(&runfile_bytes(env_var)).expect("decode PDK");
    if pdk.name == "sky130A"
        && let Some(signoff) = pdk.signoff.as_option_mut()
    {
        if let Some(tap_distance) = signoff.tap_distance.as_option_mut()
            && let Some(pdk_rust_proto::ledare::tap_distance::Answer::Limits(limits)) =
                &mut tap_distance.answer
        {
            for rule in &mut limits.rules {
                for step in &mut rule.steps {
                    step.distance_nm = 15_000;
                }
            }
        }
        if let Some(mc) = signoff.matched_cuts.as_option_mut() {
            mc.answer = Some(matched_cuts::Answer::Unchecked(Box::new(
                pdk_rust_proto::ledare::Unchecked {
                    reason: "drawn as any other's".into(),
                    ..Default::default()
                },
            )));
        }
    }
    Tech::new(pdk).expect("PDK tech")
}

fn matched_free_graph() -> Graph {
    Graph::decode_from_slice(&runfile_bytes("MATCHED_FREE")).expect("decode matched_free graph")
}

fn empty_parameters() -> DynamicMessage {
    let file = FileDescriptorProto {
        name: Some("empty.proto".into()),
        message_type: vec![DescriptorProto {
            name: Some("Empty".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    })
    .expect("descriptor pool");
    DynamicMessage::new_by_name(Arc::new(pool), "Empty").expect("Empty message")
}

fn str_value(s: &str) -> MessageField<Value, buffa::Inline<Value>> {
    MessageField::some(Value {
        value: Some(value::Value::Str(s.into())),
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

fn port_msg(name: &str, dir: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.into(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn part_msg(name: &str, devices: &[&str], subcells: &[&str], ports: &[&str]) -> Part {
    Part {
        name: name.into(),
        devices: devices.iter().map(|s| (*s).into()).collect(),
        subcells: subcells.iter().map(|s| (*s).into()).collect(),
        ports: ports.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}

fn same_metal_stmt(members: &[&str], coverage: same_metal::Coverage) -> Statement {
    Statement {
        kind: Some(statement::Kind::SameMetal(Box::new(SameMetal {
            members: members.iter().map(|s| (*s).into()).collect(),
            coverage: EnumValue::from(coverage),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn allow_unrelated_stmt(members: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: members.iter().map(|s| (*s).into()).collect(),
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn graph_same_metal(members: &[&str], coverage: same_metal::Coverage) -> GraphSameMetal {
    let parsed =
        statements::from_message(&same_metal_stmt(members, coverage)).expect("parse same_metal");
    let graph_cov = match coverage {
        same_metal::Coverage::NONE => graph_same_metal_proto::Coverage::NONE,
        same_metal::Coverage::EQUAL => graph_same_metal_proto::Coverage::EQUAL,
        _ => panic!("unexpected coverage"),
    };
    GraphSameMetal {
        name: parsed.to_string(),
        members: members.iter().map(|s| (*s).into()).collect(),
        coverage: EnumValue::from(graph_cov),
        ..Default::default()
    }
}

fn pair_module(
    tech: &Tech,
    match_kind: MatchKind,
    name: &str,
    fourth: bool,
    groups: &[&[&str]],
) -> Module {
    let core = tech
        .pdk()
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("core class");
    let nmos = core.nmos.as_option().expect("core nmos");
    let make_nmos = |dev: &str, net: &str, fingers: i32| Device {
        name: dev.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: net.into(),
            g: net.into(),
            s: "vss".into(),
            b: "vss".into(),
            cell: nmos.cell.clone(),
            device_class: core.name.clone(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 2_000 / i64::from(fingers),
            length_nm: 1_000,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut devices = vec![
        make_nmos("M1", "a", 2),
        make_nmos("M2", "b", 2),
        make_nmos("M3", "x", 1),
    ];
    let mut ports = vec![
        port_msg("a", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("b", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("x", port::Direction::INOUT, port::Role::SIGNAL),
        port_msg("vss", port::Direction::INOUT, port::Role::GROUND),
    ];
    let mut nets = vec!["a".into(), "b".into(), "vss".into(), "x".into()];
    if fourth {
        devices.push(make_nmos("M4", "c", 2));
        ports.push(port_msg("c", port::Direction::INOUT, port::Role::SIGNAL));
        nets.push("c".into());
        nets.sort();
    }
    let default_two: [&str; 2] = ["M1", "M2"];
    let default_three: [&str; 3] = ["M1", "M2", "M4"];
    let group_slices: Vec<&[&str]> = if groups.is_empty() {
        if fourth {
            vec![&default_three]
        } else {
            vec![&default_two]
        }
    } else {
        groups.to_vec()
    };
    let geometry = match match_kind {
        MatchKind::Moderate => vec![
            EnumValue::from(match_group::Geometry::COMMON_CENTROID),
            EnumValue::from(match_group::Geometry::END_DUMMIES),
            EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
            EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
        ],
        MatchKind::Precise => vec![
            EnumValue::from(match_group::Geometry::COMMON_CENTROID),
            EnumValue::from(match_group::Geometry::END_DUMMIES),
            EnumValue::from(match_group::Geometry::CURRENT_DIRECTION),
            EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE),
            EnumValue::from(match_group::Geometry::NO_UNRELATED_CONDUCTORS),
        ],
    };
    let intents = group_slices
        .into_iter()
        .map(|members| Intent {
            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                members: members.iter().map(|s| (*s).into()).collect(),
                geometry: geometry.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    Module {
        name: name.into(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets,
            devices,
            intents,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn pair_declarations() -> Declarations {
    Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into(), "M2".into()],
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
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "lower".into(),
                        left: vec!["M3".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(0)),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(1_000)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn instances_row(names: &[&str], row_name: &str) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::Instances(Box::new(Instances {
            left: names.iter().map(|s| (*s).into()).collect(),
            name: str_value(row_name),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn place_drawing(
    tech: Tech,
    package: Package,
    declarations: Declarations,
    part: Option<Part>,
    subcells: Vec<Subcell>,
    children: Vec<(Library, Vec<u8>, String)>,
    tag: &str,
) -> (Drawing, Inputs, rows_placing::Placement) {
    let carried_cells: Vec<Library> = children.iter().map(|(l, _, _)| l.clone()).collect();
    let carried_subcells = subcells.clone();
    let child_items: Vec<Child> = children
        .into_iter()
        .map(|(lib, bytes, label)| Child::new(lib, bytes, label))
        .collect();
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{tag}.stk"))),
        part,
        message: "Empty".into(),
        parameters: empty_parameters(),
        tech,
        package,
        children: Children::new(child_items),
        subcells,
        declarations,
        statements: Statements::default(),
    };
    let placement = rows_placing::placement(
        &rows_placing::Inputs {
            block: tag,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: inputs.part.as_ref(),
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: carried_cells,
            modules: true,
            subcells: carried_subcells,
        },
    )
    .expect("place rows");
    let rows_msg = placement.placed.rows.as_option().expect("rows");
    let rows_file = std::env::temp_dir().join(format!(
        "draw_subcell_gates_{}_{}.binpb",
        std::process::id(),
        tag,
    ));
    std::fs::write(&rows_file, rows_msg.encode_to_vec()).expect("write rows");
    let drawing = draw_rows::placed(tag, rows_file.as_os_str(), &mut inputs).expect("draw_rows");
    let _ = std::fs::remove_file(&rows_file);
    (drawing, inputs, placement)
}

fn lower_and_apply(
    drawing: &mut Drawing,
    inputs: &Inputs,
    expanded: &Expanded,
    tag: &str,
) -> Result<(), Failure> {
    let src_file = std::env::temp_dir().join(format!(
        "draw_subcell_gates_src_{}_{}.stk",
        std::process::id(),
        tag,
    ));
    std::fs::write(&src_file, "").expect("write dummy source");
    let said = Said {
        block: tag,
        name: "matched_pair_case.stk",
        path: src_file.as_os_str(),
        script: false,
    };
    let lowered_res = draw_lowering::lowered(drawing, inputs, expanded, &said, &[]);
    let _ = std::fs::remove_file(&src_file);
    let lowered = lowered_res.map_err(|r| r.failure)?;
    draw_lowering::applied::applied(
        drawing,
        inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .map_err(|r| r.failure)?;
    draw_lowering::applied::said(drawing, inputs, expanded, &said).map_err(|r| r.failure)?;
    Ok(())
}

fn finish_library(drawing: &mut Drawing, inputs: &mut Inputs, tag: &str) -> (Library, Vec<u8>) {
    let (checked, failure) = draw_finishing::checked(drawing, inputs);
    assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
    assert_eq!(
        checked.terminal, "freeze",
        "{tag}: finish refused: {:?}",
        checked.refusal
    );
    let written = checked.written.expect("written");
    let cells_bytes = written
        .files
        .iter()
        .find(|(k, _)| *k == "--cells")
        .expect("--cells")
        .1
        .clone();
    let lib = Library::decode_from_slice(&cells_bytes).expect("decode library");
    (lib, cells_bytes)
}

fn top_geometry(lib: &Library) -> &Geometry {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell");
    match &top.body {
        Some(cell::Body::Geometry(g)) => g,
        _ => panic!("top cell has no geometry"),
    }
}

/// The subcell `pair`: the pair's rows and `matched_free.txtpb` lowered, as its
/// own drawing.
fn draw_pair_subcell(
    pdk_env: &str,
    match_kind: MatchKind,
    stated: bool,
    waived: bool,
    tag: &str,
) -> Subcell {
    let tech = drawn_cuts_tech(pdk_env);
    let module = pair_module(&tech, match_kind, "cut", false, &[]);
    let package = Package {
        top: "cut".into(),
        modules: vec![module],
        ..Default::default()
    };
    let part = part_msg("pair", &["M1", "M2", "M3"], &[], PORTS);
    let (mut drawing, mut inputs, _) = place_drawing(
        tech,
        package,
        pair_declarations(),
        Some(part.clone()),
        Vec::new(),
        Vec::new(),
        tag,
    );
    let mut graph = matched_free_graph();
    let mut statements = Vec::new();
    if waived {
        statements.push(allow_unrelated_stmt(
            &["M1", "M2"],
            "the pair's crossings measured",
        ));
    }
    if stated {
        statements.push(same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE));
        graph
            .same_metals
            .push(graph_same_metal(&["M1", "M2"], same_metal::Coverage::NONE));
    }
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements,
        open_layers: vec![OpenLayers {
            layers: vec!["m4".into()],
            why: "the placer's metal over the pair's gates".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    lower_and_apply(&mut drawing, &inputs, &expanded, tag).expect("lower pair subcell");
    let (lib, _) = finish_library(&mut drawing, &mut inputs, tag);
    Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(lib),
        ..Default::default()
    }
}

/// Builds `PassedPin` records for `ports` whose row pins start with `prefix`.
fn passed_pins_for(
    rows: &placed_rust_proto::ledare::rows::Rows,
    prefix: &str,
    ports: &[&str],
    tag: &str,
) -> Vec<PassedPin> {
    let mut passed = Vec::new();
    for &port in ports {
        let contacts: Vec<String> = rows
            .pins
            .iter()
            .filter_map(|p| {
                let s = p.shape.as_option()?;
                (p.name.starts_with(prefix) && s.net == port).then(|| p.name.clone())
            })
            .collect();
        assert!(
            !contacts.is_empty(),
            "{tag}: missing row pins with prefix {prefix:?} for port {port}"
        );
        passed.push(PassedPin {
            port: port.into(),
            contacts,
            ..Default::default()
        });
    }
    passed
}

/// Copies `ports`' pins from `sub.{sub_name}.*` and applies `open_layers`
/// through production `draw_lowering::applied::said` (`pass_pin` and
/// `leave_open`), verifying that each passed shape and pin retains a non-empty
/// subcell scope.
fn pass_subcell_pins(
    drawing: &mut Drawing,
    inputs: &Inputs,
    rows: &placed_rust_proto::ledare::rows::Rows,
    sub_name: &str,
    ports: &[&str],
    open_layers: Vec<OpenLayers>,
    tag: &str,
) {
    let prefix = format!("sub.{sub_name}.");
    let before_shapes = drawing.cell.shapes.len();
    let before_pins = drawing.cell.pins.len();
    let expanded = Expanded {
        passed: passed_pins_for(rows, &prefix, ports, tag),
        open_layers,
        ..Default::default()
    };
    let said = Said {
        block: tag,
        name: "matched_pair_case.stk",
        path: OsStr::new("matched_pair_case.stk"),
        script: false,
    };
    if let Err(refusal) = draw_lowering::applied::said(drawing, inputs, &expanded, &said) {
        panic!("{tag}: applied::said failed: {:?}", refusal.failure);
    }
    assert!(
        drawing.cell.shapes.len() > before_shapes,
        "{tag}: applied::said must copy subcell pin shapes"
    );
    assert!(
        drawing.cell.pins.len() > before_pins,
        "{tag}: applied::said must copy subcell pins"
    );
    for shape in &drawing.cell.shapes[before_shapes..] {
        assert!(
            shape.scope == sub_name || shape.scope.starts_with(&format!("{sub_name}/")),
            "{tag}: passed pin shape for {} must keep subcell scope under {sub_name:?}, got {:?}",
            shape.net,
            shape.scope
        );
    }
    for pin in &drawing.cell.pins[before_pins..] {
        assert!(
            pin.scope == sub_name || pin.scope.starts_with(&format!("{sub_name}/")),
            "{tag}: passed pin for {} must keep subcell scope under {sub_name:?}, got {:?}",
            pin.net,
            pin.scope
        );
    }
}

/// The drawing of the block (or intermediate subcell `part`) placing `subcell`
/// alone in a row of cells, passing its pins and leaving `m4` open through
/// production `draw_lowering::applied::said`.
fn placing_subcell(
    pdk_env: &str,
    match_kind: MatchKind,
    subcell: Subcell,
    part: Option<Part>,
    tag: &str,
) -> (Drawing, Inputs) {
    let tech = drawn_cuts_tech(pdk_env);
    let module = pair_module(&tech, match_kind, "cut", false, &[]);
    let package = Package {
        top: "cut".into(),
        modules: vec![module],
        ..Default::default()
    };
    let sub_name = subcell.part.as_option().expect("subcell part").name.clone();
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![instances_row(&[&sub_name], "sub")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut drawing, inputs, placement) = place_drawing(
        tech,
        package,
        declarations,
        part,
        vec![subcell],
        Vec::new(),
        tag,
    );
    let rows = placement.placed.rows.as_option().expect("rows");
    pass_subcell_pins(
        &mut drawing,
        &inputs,
        rows,
        &sub_name,
        PORTS,
        vec![OpenLayers {
            layers: vec!["m4".into()],
            why: "the placer's metal over the pair's gates".into(),
            ..Default::default()
        }],
        tag,
    );
    (drawing, inputs)
}

/// Builds the finished subcell placed by the block at `depth` (1: `pair`,
/// 2: `outer` placing `pair`).
fn subcell_at_depth(
    pdk_env: &str,
    depth: usize,
    match_kind: MatchKind,
    stated: bool,
    waived: bool,
    tag: &str,
) -> Subcell {
    let mut subcell = draw_pair_subcell(pdk_env, match_kind, stated, waived, &format!("{tag}_p"));
    if depth == 2 {
        let outer_part = part_msg("outer", &["M1", "M2", "M3"], &["pair"], PORTS);
        let outer_tag = format!("{tag}_o");
        let (mut outer_drawing, mut outer_inputs) = placing_subcell(
            pdk_env,
            match_kind,
            subcell,
            Some(outer_part.clone()),
            &outer_tag,
        );
        // When `pair` stated `same_metal` so `x`'s column stays off M1/M2,
        // `outer` (which passes `pair`'s full `x` pin via `applied::said`) must
        // state `same_metal` too so `outer`'s own G13 does not widen `x`'s pin
        // back over M2's gate.
        if stated {
            let stmt = Expanded {
                statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
                ..Default::default()
            };
            if let Err(refusal) = draw_lowering::state_of(&mut outer_drawing, &outer_inputs, &stmt)
            {
                panic!("{outer_tag}: state_of failed: {:?}", refusal.failure);
            }
        }
        let (lib, _) = finish_library(&mut outer_drawing, &mut outer_inputs, &outer_tag);
        subcell = Subcell {
            part: MessageField::some(outer_part),
            cells: MessageField::some(lib),
            ..Default::default()
        };
    }
    subcell
}

fn block_placing(
    pdk_env: &str,
    depth: usize,
    match_kind: MatchKind,
    stated: bool,
    waived: bool,
    tag: &str,
) -> (Drawing, Inputs) {
    let subcell = subcell_at_depth(pdk_env, depth, match_kind, stated, waived, tag);
    placing_subcell(pdk_env, match_kind, subcell, None, tag)
}

/// M1's and M2's gates where the block's placed subcell stands them.
fn subcell_gates(drawing: &Drawing, inputs: &Inputs) -> BTreeMap<String, Vec<Rect>> {
    let placement = drawing
        .cell
        .placements
        .iter()
        .find(|p| {
            inputs
                .subcells
                .iter()
                .any(|s| s.part.as_option().is_some_and(|part| part.name == p.name))
        })
        .expect("subcell placement");
    let sub = inputs
        .subcells
        .iter()
        .find(|s| {
            s.part
                .as_option()
                .is_some_and(|part| part.name == placement.name)
        })
        .expect("subcell");
    let geom = top_geometry(sub.cells.as_option().expect("subcell library"));
    let t = Transform {
        x: placement.x,
        y: placement.y,
        rotation: placement.rotation,
        mirror: placement.mirror,
    };
    let moved: Vec<(String, Rect, String)> = geom
        .shapes
        .iter()
        .map(|s| {
            let r = t
                .checked_rect(&rect_of(s.rect.as_option()))
                .expect("transform");
            (s.layer.clone(), r, s.net.clone())
        })
        .collect();
    channels_of(&moved, inputs)
}

fn own_gates(drawing: &Drawing, inputs: &Inputs) -> Vec<Rect> {
    let owned: Vec<(String, Rect, String)> = drawing
        .cell
        .shapes
        .iter()
        .map(|s| (s.layer.clone(), rect_of(s.rect.as_option()), s.net.clone()))
        .collect();
    channels_of(&owned, inputs)
        .into_values()
        .flatten()
        .collect()
}

fn channels_of(shapes: &[(String, Rect, String)], inputs: &Inputs) -> BTreeMap<String, Vec<Rect>> {
    let module = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module");
    let mosfets: Vec<(String, Mosfet)> = draw_finishing::devices(module)
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect();
    let viewed: Vec<spacing::Shape<'_>> = shapes
        .iter()
        .map(|(l, r, n)| spacing::Shape {
            layer: l,
            rect: *r,
            net: n,
        })
        .collect();
    let mut found: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for (dev, rect) in fingers::channels(&viewed, &mosfets) {
        if dev == "M1" || dev == "M2" {
            found.entry(dev).or_default().push(rect);
        }
    }
    for rects in found.values_mut() {
        rects.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
    }
    found
}

fn unrelated_strips<'a>(geom: &'a Geometry, gates: &BTreeMap<String, Vec<Rect>>) -> Vec<&'a Shape> {
    geom.shapes
        .iter()
        .filter(|s| {
            s.relaxed_strip
                && s.scope.is_empty()
                && gates.iter().any(|(member, rects)| {
                    let own_nets: &[&str] = if member == "M1" {
                        &["a", "vss"]
                    } else {
                        &["b", "vss"]
                    };
                    !own_nets.contains(&s.net.as_str())
                        && rects
                            .iter()
                            .any(|g| rect_of(s.rect.as_option()).overlaps(g))
                })
        })
        .collect()
}

fn own_strips_over<'a>(geom: &'a Geometry, gate: &Rect, layer: &str, net: &str) -> Vec<&'a Shape> {
    geom.shapes
        .iter()
        .filter(|s| {
            s.relaxed_strip
                && s.scope.is_empty()
                && s.layer == layer
                && s.net == net
                && rect_of(s.rect.as_option()).overlaps(gate)
        })
        .collect()
}

/// Adds a horizontal least-width `m4` probe wire on `net` whose bottom edge
/// abuts `gate.y1` (symmetric G13 widening grows downward over `gate` unless
/// `gate` is kept off for `net`). When `partner_net` is given (for matched
/// private nets `a`/`b`, which G13 only widens with a parallel partner), also
/// adds an identical parallel partner `2 * m4_space` above `probe`, clear of
/// all gates. Each added wire exits outside the subcell's bounding box and
/// joins its port's pin cleanly on `m1`/`m3`/`m4` with no `m3` crossings.
fn add_m4_probe_above_gate(
    drawing: &mut Drawing,
    inputs: &Inputs,
    gate: Rect,
    net: &str,
    partner_net: Option<&str>,
) {
    let tech = &inputs.tech;
    let m4_w = tech.width("m4").expect("m4 width");
    let m4_s = tech.space("m4", None).expect("m4 space");
    let wide = m4_w + 600;
    let probe = Rect::new(gate.x0, gate.y1, gate.x1, gate.y1 + m4_w);
    let cell_box = Rect::bounding(
        drawing
            .cell
            .pins
            .iter()
            .map(|p| rect_of(p.rect.as_option())),
    )
    .expect("pins box");
    let left_x = tech.snap_down(cell_box.x0 - 2_500).expect("snap lx");
    let right_x = tech.snap_down(cell_box.x1 + 2_500).expect("snap rx");
    let top_y = tech.snap_down(cell_box.y1 + 3_500).expect("snap ty");

    let mut wires: Vec<(&str, Rect)> = vec![(net, probe)];
    if let Some(pnet) = partner_net {
        let py0 = probe.y1 + 3 * m4_s;
        let partner = Rect::new(gate.x0, py0, gate.x1, py0 + m4_w);
        wires.push((pnet, partner));
    }
    let stack = devices::primitives::Stack::default();
    for (k, (n, r)) in wires.into_iter().enumerate() {
        // Keep `b` in the right half-plane and `a`/`vss`/`x` in the left
        // half-plane so paired `a` and `b` routes never cross.
        let go_left = n != "b";
        let side_x = if go_left { left_x } else { right_x };
        // Least-width probe segment directly above `gate`.
        drawing.cell.shapes.push(Shape {
            layer: "m4".into(),
            net: n.into(),
            rect: rect_msg(r),
            source: ShapeSource::GENERATED.into(),
            ..Default::default()
        });
        // Tall horizontal m4 feed bar from the probe end out past the cell side,
        // flush with `r.y0` on the bottom (zero overhang into any gate) and
        // stepped up by at least `m4_w` on the top.
        let feed_y0 = r.y0;
        let feed_y1 = r.y1 + m4_w.max(300);
        let feed = if go_left {
            Rect::new(side_x - wide / 2, feed_y0, r.x0, feed_y1)
        } else {
            Rect::new(r.x1, feed_y0, side_x + wide / 2, feed_y1)
        };
        drawing.cell.shapes.push(Shape {
            layer: "m4".into(),
            net: n.into(),
            rect: rect_msg(feed),
            source: ShapeSource::BLOCK.into(),
            ..Default::default()
        });

        let pin = drawing
            .cell
            .pins
            .iter()
            .find(|p| p.net == n)
            .unwrap_or_else(|| panic!("missing pin for {n}"))
            .clone();
        let pin_r = rect_of(pin.rect.as_option());
        let bus_y = top_y + (k as i64) * (wide + m4_s + 1_200);

        // Bring the pin cleanly to a clear via point `(vx, vy)` on its own layer,
        // then drop a via to m4 and route on m4 (width `wide`) up to `bus_y` and
        // over to `side_x`.
        let (vx, vy) = match n {
            "vss" => {
                // Extend vss rail leftward outside the cell to `left_x - 1_500`.
                let vx = tech.snap_down(left_x - 1_500).expect("snap vx");
                let vy = tech.snap_down((pin_r.y0 + pin_r.y1) / 2).expect("snap vy");
                let rail_ext = Rect::new(vx - 400, pin_r.y0, pin_r.x0, pin_r.y1);
                drawing.cell.shapes.push(Shape {
                    layer: pin.layer.clone(),
                    net: n.into(),
                    rect: rect_msg(rail_ext),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
                (vx, vy)
            }
            "x" => {
                // Extend x's pin upward past cell_box.y1 to `bus_y`.
                let vx = tech.snap_down((pin_r.x0 + pin_r.x1) / 2).expect("snap vx");
                let vy = bus_y;
                let ext = Rect::new(pin_r.x0, pin_r.y1, pin_r.x1, vy + 400);
                drawing.cell.shapes.push(Shape {
                    layer: pin.layer.clone(),
                    net: n.into(),
                    rect: rect_msg(ext),
                    source: ShapeSource::BLOCK.into(),
                    ..Default::default()
                });
                (vx, vy)
            }
            "a" => {
                // Extend a's pin upward well past partner's feed, then
                // leftward to `left_x - 1_500` (disjoint from `b` on the right).
                let vy = tech.snap_down(cell_box.y1 + 2_200).expect("snap vy");
                let vx = tech.snap_down(left_x - 1_500).expect("snap vx");
                let up = Rect::new(pin_r.x0, pin_r.y1, pin_r.x1, vy + 400);
                let over = Rect::new(vx - 400, vy - 200, pin_r.x1, vy + 400);
                for seg in [up, over] {
                    drawing.cell.shapes.push(Shape {
                        layer: pin.layer.clone(),
                        net: n.into(),
                        rect: rect_msg(seg),
                        source: ShapeSource::BLOCK.into(),
                        ..Default::default()
                    });
                }
                (vx, vy)
            }
            "b" => {
                // Extend b's pin upward well past partner's feed, then rightward
                // to `right_x + 1_500` (clear of x's m3 column).
                let vy = tech.snap_down(cell_box.y1 + 2_200).expect("snap vy");
                let vx = tech.snap_down(right_x + 1_500).expect("snap vx");
                let up = Rect::new(pin_r.x0, pin_r.y1, pin_r.x1, vy + 400);
                let over = Rect::new(pin_r.x0, vy - 200, vx + 400, vy + 400);
                for seg in [up, over] {
                    drawing.cell.shapes.push(Shape {
                        layer: pin.layer.clone(),
                        net: n.into(),
                        rect: rect_msg(seg),
                        source: ShapeSource::BLOCK.into(),
                        ..Default::default()
                    });
                }
                (vx, vy)
            }
            other => panic!("unexpected probe net {other}"),
        };
        for vs in
            devices::primitives::via(tech, &pin.layer, "m4", vx, vy, n, &stack).expect("via to m4")
        {
            drawing.cell.shapes.push(Shape {
                layer: vs.layer,
                net: vs.net,
                rect: rect_msg(vs.rect),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }
        // Connect (vx, vy) up to bus_y, horizontally to side_x, and down to feed.
        let half = wide / 2;
        let stem_pin = Rect::new(
            vx - half,
            vy.min(bus_y) - half,
            vx + half,
            vy.max(bus_y) + half,
        );
        let stem_side = Rect::new(
            side_x - half,
            feed_y0.min(bus_y - half),
            side_x + half,
            feed_y1.max(bus_y + half),
        );
        let bar = Rect::new(
            vx.min(side_x) - half,
            bus_y - half,
            vx.max(side_x) + half,
            bus_y + half,
        );
        for seg in [stem_pin, stem_side, bar] {
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: n.into(),
                rect: rect_msg(seg),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
        }
    }
}

fn column_rects(drawing: &Drawing) -> Vec<Rect> {
    drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.net == "x" && s.layer == "m3")
        .map(|s| rect_of(s.rect.as_option()))
        .collect()
}

fn node_name(n: &Node) -> &str {
    match &n.kind {
        Some(node::Kind::Pin(p)) => &p.name,
        Some(node::Kind::Via(v)) => &v.name,
        Some(node::Kind::Junction(j)) => &j.name,
        Some(node::Kind::Boundary(b)) => &b.name,
        None => "",
    }
}

fn split_graphs(stated: bool) -> (Graph, Graph) {
    let free = matched_free_graph();
    let own: HashSet<String> = free
        .nodes
        .iter()
        .map(node_name)
        .filter(|name| name.starts_with("pair.") || TAP_PINS.contains(name))
        .map(str::to_string)
        .collect();
    let subcell = Graph {
        nodes: free
            .nodes
            .iter()
            .filter(|n| own.contains(node_name(n)))
            .cloned()
            .collect(),
        segments: free
            .segments
            .iter()
            .filter(|s| own.contains(&s.start) && own.contains(&s.end))
            .cloned()
            .collect(),
        exports: free
            .exports
            .iter()
            .filter(|e| e.net != "x")
            .cloned()
            .collect(),
        ..Default::default()
    };
    let mut block_nodes: Vec<Node> = free
        .nodes
        .iter()
        .filter(|n| !own.contains(node_name(n)))
        .cloned()
        .collect();
    block_nodes.extend([
        Node {
            kind: Some(node::Kind::Pin(Box::new(GraphPin {
                name: "vss.rail.join".into(),
                source: "vss.rail".into(),
                native_area: EnumValue::from(pin::NativeArea::AUTO),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: "vss.join.low".into(),
                bottom: "m1".into(),
                top: "m2".into(),
                at: Some("vss.rail.join".into()),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Node {
            kind: Some(node::Kind::Pin(Box::new(GraphPin {
                name: "sub.vss".into(),
                source: "sub.pair.vss".into(),
                native_area: EnumValue::from(pin::NativeArea::AUTO),
                ..Default::default()
            }))),
            ..Default::default()
        },
        Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: "vss.join.high".into(),
                bottom: "m1".into(),
                top: "m2".into(),
                at: Some("sub.vss".into()),
                ..Default::default()
            }))),
            ..Default::default()
        },
    ]);
    let mut block_segments: Vec<Segment> = free
        .segments
        .iter()
        .filter(|s| !(own.contains(&s.start) && own.contains(&s.end)))
        .cloned()
        .collect();
    block_segments.push(Segment {
        name: "vss.join".into(),
        layer: "m2".into(),
        start: "vss.join.low".into(),
        end: "vss.join.high".into(),
        direction: EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });
    let mut block_graph = free.clone();
    block_graph.nodes = block_nodes;
    block_graph.segments = block_segments;
    block_graph.exports = free
        .exports
        .iter()
        .filter(|e| e.net == "x")
        .cloned()
        .collect();
    block_graph.same_metals = if stated {
        vec![graph_same_metal(&["M1", "M2"], same_metal::Coverage::NONE)]
    } else {
        Vec::new()
    };
    (subcell, block_graph)
}

fn steered(pdk_env: &str, stated: bool, tag: &str) -> (Drawing, Inputs) {
    let (sub_graph, outer_graph) = split_graphs(stated);
    let tech = drawn_cuts_tech(pdk_env);
    let module = pair_module(&tech, MatchKind::Moderate, "steered", false, &[]);
    let package = Package {
        top: "steered".into(),
        modules: vec![module],
        ..Default::default()
    };
    let part = part_msg("pair", &["M1", "M2"], &[], &["a", "b", "vss"]);
    let sub_decl = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "pair".into(),
                        left: vec!["M1".into(), "M2".into()],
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
            gaps: vec![StatedGap {
                gap: Some(stated_gap::Gap::Nm(0)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut sub_drawing, mut sub_inputs, _) = place_drawing(
        drawn_cuts_tech(pdk_env),
        package.clone(),
        sub_decl,
        Some(part.clone()),
        Vec::new(),
        Vec::new(),
        &format!("{tag}_sub"),
    );
    let sub_expanded = Expanded {
        graph: MessageField::some(sub_graph),
        open_layers: vec![OpenLayers {
            layers: vec!["m2".into(), "m3".into(), "m4".into()],
            why: "the block's join of vss and column T".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    lower_and_apply(
        &mut sub_drawing,
        &sub_inputs,
        &sub_expanded,
        &format!("{tag}_sub"),
    )
    .expect("lower steered subcell");
    let (sub_lib, _) = finish_library(&mut sub_drawing, &mut sub_inputs, &format!("{tag}_sub"));
    let subcell = Subcell {
        part: MessageField::some(part),
        cells: MessageField::some(sub_lib),
        ..Default::default()
    };

    let block_decl = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![
                instances_row(&["pair"], "sub"),
                DeclaredRow {
                    row: Some(declared_row::Row::Taps(Box::new(Taps {
                        name: "vss".into(),
                        net: "vss".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Transistors(Box::new(Transistors {
                        name: "lower".into(),
                        left: vec!["M3".into()],
                        sd: str_value("up"),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            gaps: vec![
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(1_000)),
                    ..Default::default()
                },
                StatedGap {
                    gap: Some(stated_gap::Gap::Nm(1_000)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut drawing, inputs, placement) = place_drawing(
        tech,
        package,
        block_decl,
        None,
        vec![subcell],
        Vec::new(),
        tag,
    );
    let rows = placement.placed.rows.as_option().expect("rows");
    let passed = passed_pins_for(rows, "sub.pair.", &["a", "b", "vss"], tag);
    let outer_expanded = Expanded {
        graph: MessageField::some(outer_graph),
        statements: if stated {
            vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)]
        } else {
            Vec::new()
        },
        passed,
        ..Default::default()
    };
    lower_and_apply(&mut drawing, &inputs, &outer_expanded, tag).expect("lower steered block");
    for port in ["a", "b", "vss"] {
        let port_pins: Vec<_> = drawing.cell.pins.iter().filter(|p| p.net == port).collect();
        assert!(
            !port_pins.is_empty(),
            "{tag}: missing passed pin for {port}"
        );
        assert!(
            port_pins.iter().all(|p| p.scope == "pair"),
            "{tag}: passed pins for {port} must carry scope \"pair\", got {port_pins:?}"
        );
    }
    (drawing, inputs)
}

fn split_pair(
    pdk_env: &str,
    match_kind: MatchKind,
    stated: Option<(&[&str], same_metal::Coverage)>,
    groups: &[&[&str]],
    tag: &str,
) -> Result<(Drawing, Inputs), Failure> {
    let tech = drawn_cuts_tech(pdk_env);
    let module = pair_module(&tech, match_kind, "split", true, groups);
    let package = Package {
        top: "split".into(),
        modules: vec![module],
        ..Default::default()
    };
    let part = part_msg("pair", &["M1", "M2", "M3"], &[], PORTS);
    let (mut drawing, inputs, _) = place_drawing(
        tech,
        package,
        pair_declarations(),
        Some(part),
        Vec::new(),
        Vec::new(),
        tag,
    );
    let mut graph = matched_free_graph();
    let mut statements = Vec::new();
    if let Some((members, coverage)) = stated {
        statements.push(same_metal_stmt(members, coverage));
        graph.same_metals.push(graph_same_metal(members, coverage));
    }
    let expanded = Expanded {
        graph: MessageField::some(graph),
        statements,
        open_layers: vec![OpenLayers {
            layers: vec!["m4".into()],
            why: "the placer's metal over the pair's gates".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    lower_and_apply(&mut drawing, &inputs, &expanded, tag)?;
    Ok((drawing, inputs))
}

#[test]
fn a_blocks_same_metal_over_its_subcells_gates_finishes() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        for depth in [1, 2] {
            let tag = format!("finish_{pdk_env}_{depth}");
            let (mut drawing, mut inputs) =
                block_placing(pdk_env, depth, MatchKind::Moderate, true, false, &tag);
            let stmt = Expanded {
                statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
                ..Default::default()
            };
            if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &stmt) {
                panic!("{tag}: state_of failed: {:?}", refusal.failure);
            }
            let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
            assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
            assert_eq!(
                checked.terminal, "freeze",
                "{tag}: refusal: {:?}",
                checked.refusal
            );
        }
    }
}

#[test]
fn metal_that_the_block_draws_over_a_subcells_gate_is_refused() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        for depth in [1, 2] {
            let tag = format!("over_{pdk_env}_{depth}");
            let (mut drawing, mut inputs) =
                block_placing(pdk_env, depth, MatchKind::Moderate, true, false, &tag);
            let stmt = Expanded {
                statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
                ..Default::default()
            };
            if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &stmt) {
                panic!("{tag}: state_of failed: {:?}", refusal.failure);
            }
            let gate = subcell_gates(&drawing, &inputs)["M2"][0];
            drawing.cell.shapes.push(Shape {
                layer: "m4".into(),
                net: "a".into(),
                rect: rect_msg(gate),
                source: ShapeSource::BLOCK.into(),
                ..Default::default()
            });
            let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
            assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
            assert_eq!(checked.terminal, "refuse", "{tag}: expected refusal");
            let expected_problem = "same_metal(\"M1\", \"M2\", coverage=\"none\"): m4 of a over 50 % of M2's gate area";
            let all_problems: Vec<&str> = checked
                .steps
                .iter()
                .flat_map(|(_, ps)| ps.iter().map(String::as_str))
                .collect();
            assert_eq!(all_problems, vec![expected_problem], "{tag}: problems");
            let expected_refusal = format!(
                "cut:\n  {expected_problem}\n\nRows:\n{}",
                drawing.rows.descriptions.join("\n")
            );
            assert_eq!(
                checked.refusal.as_deref(),
                Some(expected_refusal.as_str()),
                "{tag}: refusal"
            );
        }
    }
}

#[test]
fn a_subcells_own_metal_over_a_gate_is_refused_by_the_blocks_none() {
    for depth in [1, 2] {
        let tag = format!("sub_metal_{depth}");
        let (mut drawing, mut inputs) =
            block_placing("GF180MCUD", depth, MatchKind::Moderate, false, false, &tag);
        let stmt = Expanded {
            statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
            ..Default::default()
        };
        if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &stmt) {
            panic!("{tag}: state_of failed: {:?}", refusal.failure);
        }
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
        assert_eq!(checked.terminal, "refuse", "{tag}: expected refusal");
        let expected_problem =
            "same_metal(\"M1\", \"M2\", coverage=\"none\"): m3 of x over 15.5 % of M2's gate area";
        let all_problems: Vec<&str> = checked
            .steps
            .iter()
            .flat_map(|(_, ps)| ps.iter().map(String::as_str))
            .collect();
        assert_eq!(all_problems, vec![expected_problem], "{tag}: problems");
        let expected_refusal = format!(
            "cut:\n  {expected_problem}\n\nRows:\n{}",
            drawing.rows.descriptions.join("\n")
        );
        assert_eq!(
            checked.refusal.as_deref(),
            Some(expected_refusal.as_str()),
            "{tag}: refusal"
        );
    }
}

fn sorted_rects(rects: impl IntoIterator<Item = Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = rects.into_iter().collect();
    out.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
    out
}

#[test]
fn g13_keeps_off_a_subcells_gates_of_a_stated_group() {
    // On both gf180mcuD and sky130A (with sky130A's real `relaxed_line_width_percent`
    // unset, no override), at depth 1 and 2, moderate_match does not ask for
    // NO_UNRELATED_CONDUCTORS:
    // - before `same_metal`, `draw_finishing::kept_off_gates` is empty;
    // - after `same_metal("M1", "M2", coverage="none")`, it holds all 4
    //   recognized gate rectangles (M1[0], M1[1], M2[0], M2[1]) with empty
    //   allowed-net sets;
    // - on gf180mcuD (where G13 is active), end-to-end `draw_finishing::checked`
    //   also widens `vss` and `x` over all 4 gates without `same_metal` and
    //   keeps both off all 4 gates with it.
    let same_metal_expanded = Expanded {
        statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
        ..Default::default()
    };
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        for depth in [1, 2] {
            let subcell = subcell_at_depth(
                pdk_env,
                depth,
                MatchKind::Moderate,
                true,
                false,
                &format!("g13_stated_{pdk_env}_{depth}"),
            );
            let tag = format!("g13_stated_list_{pdk_env}_{depth}");
            let (mut drawing, mut inputs) =
                placing_subcell(pdk_env, MatchKind::Moderate, subcell.clone(), None, &tag);
            if pdk_env == "SKY130A" {
                assert!(
                    inputs
                        .tech
                        .pdk()
                        .layout
                        .as_option()
                        .expect("layout rules")
                        .relaxed_line_width_percent
                        .is_none(),
                    "{tag}: sky130A must keep its real relaxed_line_width_percent unset"
                );
            }
            let before = draw_finishing::kept_off_gates(&mut drawing, &mut inputs)
                .expect("kept_off_gates before");
            assert_eq!(before, Vec::new(), "{tag}: unstated keep-off list");
            if let Err(refusal) =
                draw_lowering::state_of(&mut drawing, &inputs, &same_metal_expanded)
            {
                panic!("{tag}: state_of failed: {:?}", refusal.failure);
            }
            let gates = subcell_gates(&drawing, &inputs);
            assert_eq!(gates["M1"].len(), 2, "{tag}: M1 gate count");
            assert_eq!(gates["M2"].len(), 2, "{tag}: M2 gate count");
            let after = draw_finishing::kept_off_gates(&mut drawing, &mut inputs)
                .expect("kept_off_gates after");
            assert!(
                after.iter().all(|k| k.nets.is_empty()),
                "{tag}: same_metal keep-offs must allow no net: {after:?}"
            );
            assert_eq!(
                sorted_rects(after.iter().map(|k| k.rect)),
                sorted_rects(gates.values().flatten().copied()),
                "{tag}: stated keep-off list must match all 4 recognized gates"
            );

            if pdk_env != "GF180MCUD" {
                continue;
            }
            for (member, finger) in [("M1", 0), ("M1", 1), ("M2", 0), ("M2", 1)] {
                for probe_net in ["vss", "x"] {
                    let tag_plain =
                        format!("g13_stated_plain_{pdk_env}_{depth}_{member}_{finger}_{probe_net}");
                    let (mut plain, mut plain_inputs) = placing_subcell(
                        pdk_env,
                        MatchKind::Moderate,
                        subcell.clone(),
                        None,
                        &tag_plain,
                    );
                    let gates = subcell_gates(&plain, &plain_inputs);
                    let gate = gates[member][finger];
                    add_m4_probe_above_gate(&mut plain, &plain_inputs, gate, probe_net, None);
                    let (plain_lib, _) = finish_library(&mut plain, &mut plain_inputs, &tag_plain);
                    let plain_geom = top_geometry(&plain_lib);
                    assert!(
                        !own_strips_over(plain_geom, &gate, "m4", probe_net).is_empty(),
                        "{tag_plain}: without same_metal, G13 must widen {probe_net} over \
                         {member}[{finger}]"
                    );

                    let tag_kept =
                        format!("g13_stated_kept_{pdk_env}_{depth}_{member}_{finger}_{probe_net}");
                    let (mut kept, mut kept_inputs) = placing_subcell(
                        pdk_env,
                        MatchKind::Moderate,
                        subcell.clone(),
                        None,
                        &tag_kept,
                    );
                    let gates = subcell_gates(&kept, &kept_inputs);
                    let gate = gates[member][finger];
                    if let Err(refusal) =
                        draw_lowering::state_of(&mut kept, &kept_inputs, &same_metal_expanded)
                    {
                        panic!("{tag_kept}: state_of failed: {:?}", refusal.failure);
                    }
                    add_m4_probe_above_gate(&mut kept, &kept_inputs, gate, probe_net, None);
                    let (kept_lib, _) = finish_library(&mut kept, &mut kept_inputs, &tag_kept);
                    let kept_geom = top_geometry(&kept_lib);
                    assert!(
                        unrelated_strips(kept_geom, &gates).is_empty(),
                        "{tag_kept}: with same_metal, G13 must keep x off all gates"
                    );
                    assert!(
                        own_strips_over(kept_geom, &gate, "m4", probe_net).is_empty(),
                        "{tag_kept}: with same_metal, G13 must keep {probe_net} off \
                         {member}[{finger}]"
                    );
                }
            }
        }
    }
}

#[test]
fn g13_keeps_off_a_subcells_gates_of_a_group_without_unrelated_conductors() {
    // Precise group asks for NO_UNRELATED_CONDUCTORS without any statement:
    // assert the direct keep-off list (`{rect -> allowed_nets}`) and probe
    // every one of all 4 gate rectangles (M1[0], M1[1], M2[0], M2[1]) against
    // every net in {a, b, vss, x} at depth 1 and 2.
    for depth in [1, 2] {
        let subcell = subcell_at_depth(
            "GF180MCUD",
            depth,
            MatchKind::Precise,
            true,
            false,
            &format!("g13_unrel_{depth}"),
        );
        let list_tag = format!("g13_unrel_list_{depth}");
        let (mut list_drawing, mut list_inputs) = placing_subcell(
            "GF180MCUD",
            MatchKind::Precise,
            subcell.clone(),
            None,
            &list_tag,
        );
        let list_gates = subcell_gates(&list_drawing, &list_inputs);
        let found: BTreeMap<(i64, i64, i64, i64), Vec<String>> =
            draw_finishing::kept_off_gates(&mut list_drawing, &mut list_inputs)
                .expect("kept_off_gates")
                .into_iter()
                .map(|k| ((k.rect.x0, k.rect.y0, k.rect.x1, k.rect.y1), k.nets))
                .collect();
        let mut expected: BTreeMap<(i64, i64, i64, i64), Vec<String>> = BTreeMap::new();
        for g in &list_gates["M1"] {
            expected.insert((g.x0, g.y0, g.x1, g.y1), vec!["a".into(), "vss".into()]);
        }
        for g in &list_gates["M2"] {
            expected.insert((g.x0, g.y0, g.x1, g.y1), vec!["b".into(), "vss".into()]);
        }
        assert_eq!(found, expected, "{list_tag}: direct keep-off list");

        for (member, finger) in [("M1", 0), ("M1", 1), ("M2", 0), ("M2", 1)] {
            for (probe_net, partner) in [
                ("a", Some("b")),
                ("b", Some("a")),
                ("vss", None),
                ("x", None),
            ] {
                let expect_widened = (member == "M1" && matches!(probe_net, "a" | "vss"))
                    || (member == "M2" && matches!(probe_net, "b" | "vss"));
                let tag = format!("g13_unrel_{depth}_{member}_{finger}_{probe_net}");
                let (mut drawing, mut inputs) =
                    placing_subcell("GF180MCUD", MatchKind::Precise, subcell.clone(), None, &tag);
                let gates = subcell_gates(&drawing, &inputs);
                assert_eq!(gates["M1"].len(), 2);
                assert_eq!(gates["M2"].len(), 2);
                let gate = gates[member][finger];
                add_m4_probe_above_gate(&mut drawing, &inputs, gate, probe_net, partner);
                let (lib, _) = finish_library(&mut drawing, &mut inputs, &tag);
                let geom = top_geometry(&lib);
                assert!(
                    unrelated_strips(geom, &gates).is_empty(),
                    "{tag}: unrelated nets must stay off all gates"
                );
                let widened = !own_strips_over(geom, &gate, "m4", probe_net).is_empty();
                assert_eq!(
                    widened, expect_widened,
                    "{tag}: expected m4 probe on {probe_net} over {member}[{finger}] \
                     widened={expect_widened}"
                );
            }
        }
    }
}

#[test]
fn g13_adds_the_blocks_metal_over_a_group_that_the_block_waives() {
    let subcell = subcell_at_depth(
        "GF180MCUD",
        1,
        MatchKind::Precise,
        true,
        false,
        "block_waive",
    );
    let waive_expanded = Expanded {
        statements: vec![allow_unrelated_stmt(
            &["M1", "M2"],
            "the pair's crossings measured",
        )],
        ..Default::default()
    };
    for waived in [false, true] {
        let tag = format!("block_waive_{waived}");
        let (mut drawing, mut inputs) =
            placing_subcell("GF180MCUD", MatchKind::Precise, subcell.clone(), None, &tag);
        let gates = subcell_gates(&drawing, &inputs);
        if waived
            && let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &waive_expanded)
        {
            panic!("{tag}: state_of failed: {:?}", refusal.failure);
        }
        let kept_list =
            draw_finishing::kept_off_gates(&mut drawing, &mut inputs).expect("kept_off_gates");
        assert_eq!(kept_list.len(), if waived { 0 } else { 4 });
        let (lib, _) = finish_library(&mut drawing, &mut inputs, &tag);
        let geom = top_geometry(&lib);
        assert_eq!(!unrelated_strips(geom, &gates).is_empty(), waived);

        // Probe every one of the 4 gate rectangles: 4 kept off unwaived, 0 waived.
        let mut kept_off_count = 0usize;
        for (member, finger) in [("M1", 0), ("M1", 1), ("M2", 0), ("M2", 1)] {
            let ptag = format!("block_waive_{waived}_{member}_{finger}");
            let (mut probe, mut probe_inputs) = placing_subcell(
                "GF180MCUD",
                MatchKind::Precise,
                subcell.clone(),
                None,
                &ptag,
            );
            let gates = subcell_gates(&probe, &probe_inputs);
            let gate = gates[member][finger];
            if waived
                && let Err(refusal) =
                    draw_lowering::state_of(&mut probe, &probe_inputs, &waive_expanded)
            {
                panic!("{ptag}: state_of failed: {:?}", refusal.failure);
            }
            add_m4_probe_above_gate(&mut probe, &probe_inputs, gate, "x", None);
            let (plib, _) = finish_library(&mut probe, &mut probe_inputs, &ptag);
            if own_strips_over(top_geometry(&plib), &gate, "m4", "x").is_empty() {
                kept_off_count += 1;
            }
        }
        assert_eq!(
            kept_off_count,
            if waived { 0 } else { 4 },
            "waived={waived}: expected exact keep-off count over all 4 gates"
        );
    }

    // Waived AND stated same_metal: same_metal keeps EVERY net (`x` and own
    // net `vss`) off every one of all 4 gate rectangles (empty allowed-net set).
    let both_expanded = Expanded {
        statements: vec![
            allow_unrelated_stmt(&["M1", "M2"], "the pair's crossings measured"),
            same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE),
        ],
        ..Default::default()
    };
    let tag = "block_waive_and_same";
    let (mut drawing, mut inputs) =
        placing_subcell("GF180MCUD", MatchKind::Precise, subcell.clone(), None, tag);
    let gates = subcell_gates(&drawing, &inputs);
    if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &both_expanded) {
        panic!("{tag}: state_of failed: {:?}", refusal.failure);
    }
    let kept_both =
        draw_finishing::kept_off_gates(&mut drawing, &mut inputs).expect("kept_off_gates both");
    assert!(kept_both.iter().all(|k| k.nets.is_empty()));
    assert_eq!(
        sorted_rects(kept_both.iter().map(|k| k.rect)),
        sorted_rects(gates.values().flatten().copied())
    );
    let (lib, _) = finish_library(&mut drawing, &mut inputs, tag);
    assert!(unrelated_strips(top_geometry(&lib), &gates).is_empty());

    for (member, finger) in [("M1", 0), ("M1", 1), ("M2", 0), ("M2", 1)] {
        for probe_net in ["x", "vss"] {
            let ptag = format!("block_waive_and_same_{member}_{finger}_{probe_net}");
            let (mut probe, mut probe_inputs) = placing_subcell(
                "GF180MCUD",
                MatchKind::Precise,
                subcell.clone(),
                None,
                &ptag,
            );
            let gates = subcell_gates(&probe, &probe_inputs);
            let gate = gates[member][finger];
            if let Err(refusal) = draw_lowering::state_of(&mut probe, &probe_inputs, &both_expanded)
            {
                panic!("{ptag}: state_of failed: {:?}", refusal.failure);
            }
            add_m4_probe_above_gate(&mut probe, &probe_inputs, gate, probe_net, None);
            let (plib, _) = finish_library(&mut probe, &mut probe_inputs, &ptag);
            let pgeom = top_geometry(&plib);
            assert!(unrelated_strips(pgeom, &gates).is_empty());
            assert!(
                own_strips_over(pgeom, &gate, "m4", probe_net).is_empty(),
                "{ptag}: same_metal must keep {probe_net} off {member}[{finger}] even when waived"
            );
        }
    }
}

#[test]
fn a_subcells_waiver_frees_none_of_the_blocks_metal() {
    let waive_expanded = Expanded {
        statements: vec![allow_unrelated_stmt(
            &["M1", "M2"],
            "the pair's crossings measured",
        )],
        ..Default::default()
    };
    for depth in [1, 2] {
        // Probe every one of all 4 gate rectangles (M1[0], M1[1], M2[0], M2[1])
        // with unrelated net `x` at both depths:
        // - subcell waived alone: block keeps `x` off all 4 gates;
        // - positive control (block also waives): G13 widens `x` over all 4 gates.
        let subcell = subcell_at_depth(
            "GF180MCUD",
            depth,
            MatchKind::Precise,
            false,
            true,
            &format!("sub_waive_{depth}"),
        );
        let (mut list_drawing, mut list_inputs) = placing_subcell(
            "GF180MCUD",
            MatchKind::Precise,
            subcell.clone(),
            None,
            &format!("sub_waive_list_{depth}"),
        );
        let list_gates = subcell_gates(&list_drawing, &list_inputs);
        let kept_list = draw_finishing::kept_off_gates(&mut list_drawing, &mut list_inputs)
            .expect("kept_off_gates sub_waive");
        assert_eq!(
            sorted_rects(kept_list.iter().map(|k| k.rect)),
            sorted_rects(list_gates.values().flatten().copied()),
            "depth={depth}: subcell waiver must not clear block's keep-off list"
        );
        for (member, finger) in [("M1", 0), ("M1", 1), ("M2", 0), ("M2", 1)] {
            let tag = format!("sub_waive_{depth}_{member}_{finger}");
            let (mut drawing, mut inputs) =
                placing_subcell("GF180MCUD", MatchKind::Precise, subcell.clone(), None, &tag);
            let gates = subcell_gates(&drawing, &inputs);
            let gate = gates[member][finger];
            add_m4_probe_above_gate(&mut drawing, &inputs, gate, "x", None);
            let (lib, _) = finish_library(&mut drawing, &mut inputs, &tag);
            let geom = top_geometry(&lib);
            assert!(
                unrelated_strips(geom, &gates).is_empty(),
                "{tag}: subcell waiver must not free block's own G13 metal"
            );
            assert!(
                own_strips_over(geom, &gate, "m4", "x").is_empty(),
                "{tag}: subcell waiver must not free block's m4 probe on x over {member}[{finger}]"
            );

            let tag_ctrl = format!("sub_waive_ctrl_{depth}_{member}_{finger}");
            let (mut ctrl, mut ctrl_inputs) = placing_subcell(
                "GF180MCUD",
                MatchKind::Precise,
                subcell.clone(),
                None,
                &tag_ctrl,
            );
            let ctrl_gates = subcell_gates(&ctrl, &ctrl_inputs);
            let ctrl_gate = ctrl_gates[member][finger];
            if let Err(refusal) = draw_lowering::state_of(&mut ctrl, &ctrl_inputs, &waive_expanded)
            {
                panic!("{tag_ctrl}: state_of failed: {:?}", refusal.failure);
            }
            add_m4_probe_above_gate(&mut ctrl, &ctrl_inputs, ctrl_gate, "x", None);
            let (ctrl_lib, _) = finish_library(&mut ctrl, &mut ctrl_inputs, &tag_ctrl);
            let ctrl_geom = top_geometry(&ctrl_lib);
            assert!(
                !own_strips_over(ctrl_geom, &ctrl_gate, "m4", "x").is_empty(),
                "{tag_ctrl}: positive control must widen x probe over {member}[{finger}] when \
                 block itself waives"
            );
        }
    }
}

#[test]
fn a_placed_blocks_finger_is_no_gate_of_the_group_though_its_metal_counts() {
    // Draw a plain non-subcell child block `child_pair` (with `stated=false` so
    // its m3 column T crosses its gates) and place it as instance `X1` at the
    // exact same transform as subcell `pair` (`stated=true`), with ports joined
    // 1-to-1 to the parent's `a`, `b`, `x`, `vss`.
    let tech = drawn_cuts_tech("GF180MCUD");
    let child_mod = pair_module(&tech, MatchKind::Moderate, "child_pair", false, &[]);
    let child_pkg = Package {
        top: "child_pair".into(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let (mut child_drawing, mut child_inputs, _) = place_drawing(
        drawn_cuts_tech("GF180MCUD"),
        child_pkg,
        pair_declarations(),
        None,
        Vec::new(),
        Vec::new(),
        "prov_child",
    );
    let child_expanded = Expanded {
        graph: MessageField::some(matched_free_graph()),
        open_layers: vec![OpenLayers {
            layers: vec!["m4".into()],
            why: "the placer's metal".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    lower_and_apply(
        &mut child_drawing,
        &child_inputs,
        &child_expanded,
        "prov_child",
    )
    .expect("lower child_pair");
    let (child_lib, child_bytes) =
        finish_library(&mut child_drawing, &mut child_inputs, "prov_child");

    let subcell = draw_pair_subcell("GF180MCUD", MatchKind::Moderate, true, false, "prov_sub");
    let mut top_mod = pair_module(&tech, MatchKind::Moderate, "cut", false, &[]);
    if let Some(module::Body::Netlist(nl)) = &mut top_mod.body {
        nl.instances.push(Instance {
            name: "X1".into(),
            module: "child_pair".into(),
            connections: vec![
                Connection {
                    port: "a".into(),
                    net: "a".into(),
                    ..Default::default()
                },
                Connection {
                    port: "b".into(),
                    net: "b".into(),
                    ..Default::default()
                },
                Connection {
                    port: "x".into(),
                    net: "x".into(),
                    ..Default::default()
                },
                Connection {
                    port: "vss".into(),
                    net: "vss".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
    }
    let package = Package {
        top: "cut".into(),
        modules: vec![top_mod.clone(), child_mod],
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![instances_row(&["pair"], "sub")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let (mut drawing, mut inputs, placement) = place_drawing(
        tech,
        package,
        declarations,
        None,
        vec![subcell.clone()],
        vec![(child_lib.clone(), child_bytes, "//test:child_pair".into())],
        "prov_top",
    );
    let rows = placement.placed.rows.as_option().expect("rows");
    pass_subcell_pins(
        &mut drawing,
        &inputs,
        rows,
        "pair",
        PORTS,
        Vec::new(),
        "prov_top",
    );
    let expected_gates = subcell_gates(&drawing, &inputs);
    let sub_p = drawing.cell.placements[0].clone();
    drawing.cell.placements.push(Placement {
        name: "X1".into(),
        cell: "child_pair".into(),
        x: sub_p.x,
        y: sub_p.y,
        rotation: sub_p.rotation,
        mirror: sub_p.mirror,
        ..Default::default()
    });
    let t = Transform {
        x: sub_p.x,
        y: sub_p.y,
        rotation: sub_p.rotation,
        mirror: sub_p.mirror,
    };
    let sub_lib = subcell.cells.as_option().expect("sub lib");
    let sub_tree = Tree::read(sub_lib.encode_to_vec()).expect("sub tree");
    let child_tree = Tree::read(child_lib.encode_to_vec()).expect("child tree");
    let placed_list = vec![
        Placed {
            name: "pair".into(),
            transform: t,
            tree: &sub_tree,
            part: subcell.part.as_option(),
        },
        Placed {
            name: "X1".into(),
            transform: t,
            tree: &child_tree,
            part: None,
        },
    ];
    let blocks = draw_finishing::cells::blocks_of(&inputs.package);
    let by_instance =
        draw_finishing::cells::flat_by_instance(&drawing.cell, &placed_list, &top_mod, &blocks)
            .expect("flat_by_instance");
    let mut own_shapes = Vec::new();
    let mut pair_shapes = Vec::new();
    let mut x1_shapes = Vec::new();
    for (path, shape) in by_instance {
        match path.as_str() {
            "" => own_shapes.push(shape),
            "pair" => pair_shapes.push(shape),
            "X1" => x1_shapes.push(shape),
            other => panic!("unexpected provenance path {other:?}"),
        }
    }
    assert!(
        own_shapes.is_empty(),
        "passed pins must carry subcell scope \"pair\", not empty scope: {own_shapes:?}"
    );
    assert_eq!(
        pair_shapes.len(),
        drawing.cell.shapes.len() + top_geometry(sub_lib).shapes.len(),
        "subcell drawing's shapes must equal passed pins plus pair's own shapes alone, excluding X1"
    );
    assert_eq!(
        x1_shapes.len(),
        top_geometry(&child_lib).shapes.len(),
        "child block X1's shapes must stay scoped to X1"
    );
    let mosfets: Vec<(String, Mosfet)> = draw_finishing::devices(&top_mod)
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.clone(), (**m).clone())),
            _ => None,
        })
        .collect();
    let stated = GateStated {
        members: vec!["M1".into(), "M2".into()],
        coverage: "none".into(),
    };
    let mut noop = || -> Result<(), ()> { Ok(()) };
    let own_drawings = [&own_shapes, &pair_shapes];
    let own_views: Vec<Vec<Metal<'_>>> = own_drawings
        .iter()
        .map(|d| {
            d.iter()
                .map(|s| Metal {
                    layer: &s.layer,
                    rect: s.rect,
                    net: &s.net,
                    relaxed_strip: s.relaxed_strip,
                    layer_read: true,
                    net_read: true,
                })
                .collect()
        })
        .collect();
    let found_places =
        drawn_gates(&own_views, &stated, &mosfets, &mut noop).expect("drawn_gates own");
    let mut recognized: BTreeMap<String, Vec<Rect>> = BTreeMap::new();
    for (member, places) in found_places {
        let mut rects: Vec<Rect> = places
            .into_iter()
            .map(|(d, i)| own_drawings[d][i].rect)
            .collect();
        rects.sort_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
        recognized.insert(member, rects);
    }
    assert_eq!(
        recognized, expected_gates,
        "own drawings must recognise the subcell's exact 4 gate rectangles alone"
    );

    let same_metal_expanded = Expanded {
        statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
        ..Default::default()
    };
    if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &same_metal_expanded) {
        panic!("prov_top: state_of failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let covered = checked
        .steps
        .iter()
        .find(|(step, _)| *step == "covered")
        .expect("covered step");
    assert_eq!(
        covered.1,
        vec![
            "same_metal(\"M1\", \"M2\", coverage=\"none\"): m3 of x over 15.5 % of M2's gate area"
        ]
    );

    // Recognised flat, as one drawing, the child's fingers pass for M1's and M2's (4 each).
    let flat_metals: Vec<Metal<'_>> = own_shapes
        .iter()
        .chain(pair_shapes.iter())
        .chain(x1_shapes.iter())
        .map(|s| Metal {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
            relaxed_strip: s.relaxed_strip,
            layer_read: true,
            net_read: true,
        })
        .collect();
    let flat_gates =
        drawn_gates(&[flat_metals], &stated, &mosfets, &mut noop).expect("drawn_gates flat");
    let counts: Vec<usize> = flat_gates.iter().map(|(_, g)| g.len()).collect();
    assert_eq!(counts, vec![4, 4]);
}

#[test]
fn the_blocks_lowering_steers_its_column_off_a_subcells_gates() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (plain, plain_inputs) = steered(pdk_env, false, &format!("steer_plain_{pdk_env}"));
        let plain_gates: Vec<Rect> = subcell_gates(&plain, &plain_inputs)
            .into_values()
            .flatten()
            .collect();
        assert_eq!(plain_gates.len(), 4);
        assert!(
            column_rects(&plain)
                .iter()
                .any(|c| plain_gates.iter().any(|g| c.overlaps(g))),
            "{pdk_env}: unstated steering must cross the pair's gates"
        );

        let (mut kept, mut kept_inputs) = steered(pdk_env, true, &format!("steer_kept_{pdk_env}"));
        let kept_gates: Vec<Rect> = subcell_gates(&kept, &kept_inputs)
            .into_values()
            .flatten()
            .collect();
        assert_eq!(kept_gates.len(), 4);
        assert!(
            !column_rects(&kept)
                .iter()
                .any(|c| kept_gates.iter().any(|g| c.overlaps(g))),
            "{pdk_env}: stated steering must keep column T off the pair's gates"
        );
        finish_library(
            &mut kept,
            &mut kept_inputs,
            &format!("steer_kept_{pdk_env}"),
        );
    }
}

#[test]
fn a_subcell_states_its_part_of_a_split_group_and_its_lowering_holds_it() {
    for pdk_env in ["GF180MCUD", "SKY130A"] {
        let (plain, plain_inputs) = split_pair(
            pdk_env,
            MatchKind::Moderate,
            None,
            &[],
            &format!("split_plain_{pdk_env}"),
        )
        .expect("lower plain split");
        let plain_gates = own_gates(&plain, &plain_inputs);
        assert!(
            column_rects(&plain)
                .iter()
                .any(|c| plain_gates.iter().any(|g| c.overlaps(g))),
            "{pdk_env}: plain split pair must cross gates"
        );

        let (mut kept, mut kept_inputs) = split_pair(
            pdk_env,
            MatchKind::Moderate,
            Some((&["M1", "M2"], same_metal::Coverage::NONE)),
            &[],
            &format!("split_kept_{pdk_env}"),
        )
        .expect("lower kept split");
        let kept_gates = own_gates(&kept, &kept_inputs);
        assert_eq!(kept_gates.len(), 4);
        assert!(
            !column_rects(&kept)
                .iter()
                .any(|c| kept_gates.iter().any(|g| c.overlaps(g))),
            "{pdk_env}: stated split pair must keep column T off gates"
        );
        let (lib, _) = finish_library(
            &mut kept,
            &mut kept_inputs,
            &format!("split_kept_{pdk_env}"),
        );
        // Check the in-memory partial record written by `draw_finishing::checked`,
        // then confirm `--cells` round-trips it identically.
        let in_memory = &kept.cell.partial_same_metal;
        assert_eq!(in_memory.len(), 1);
        assert_eq!(in_memory[0].members, vec!["M1", "M2"]);
        assert_eq!(in_memory[0].scope, "");
        let eligible: Vec<&[String]> = in_memory[0]
            .eligible
            .iter()
            .map(|g| g.members.as_slice())
            .collect();
        assert_eq!(
            eligible,
            vec![&["M1".to_string(), "M2".to_string(), "M4".to_string()][..]]
        );
        assert_eq!(
            top_geometry(&lib).partial_same_metal,
            kept.cell.partial_same_metal,
            "{pdk_env}: --cells library must round-trip partial_same_metal from in-memory record"
        );
    }
}

#[test]
fn a_subcells_part_of_a_split_group_is_at_none_alone() {
    let err = match split_pair(
        "GF180MCUD",
        MatchKind::Moderate,
        Some((&["M1", "M2"], same_metal::Coverage::EQUAL)),
        &[],
        "split_equal_refused",
    ) {
        Ok(_) => panic!("partial same_metal at equal must be refused"),
        Err(err) => err,
    };
    match err {
        Failure::Refused(words) => assert_eq!(
            words,
            "split: same_metal(\"M1\", \"M2\", coverage=\"equal\"): names part of the matched \
             group M1/M2/M4, which a subcell states at coverage \"none\" alone: the members' \
             shares compared across separate solves can't be held by either solve, so the \
             block's own layout states the group's equal coverage whole"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }
}

#[test]
fn the_default_hold_of_a_split_group_holds_the_members_that_it_draws() {
    let (mut drawing, mut inputs) = split_pair(
        "GF180MCUD",
        MatchKind::Precise,
        None,
        &[],
        "split_default_hold",
    )
    .expect("lower precise split pair");
    let gates = own_gates(&drawing, &inputs);
    assert_eq!(gates.len(), 4);
    let mut crossed_area: i128 = 0;
    for c in column_rects(&drawing) {
        for g in &gates {
            if c.overlaps(g) {
                let x0 = c.x0.max(g.x0);
                let y0 = c.y0.max(g.y0);
                let x1 = c.x1.min(g.x1);
                let y1 = c.y1.min(g.y1);
                crossed_area += i128::from(x1 - x0) * i128::from(y1 - y0);
            }
        }
    }
    let total_gate_area: i128 = gates
        .iter()
        .map(|g| i128::from(g.x1 - g.x0) * i128::from(g.y1 - g.y0))
        .sum();
    assert!(
        crossed_area * 100 <= total_gate_area,
        "crossed {crossed_area} past 1% of {total_gate_area}"
    );
    finish_library(&mut drawing, &mut inputs, "split_default_hold");
}

#[test]
fn a_block_states_a_split_group_whole_at_none() {
    let (mut sub_drawing, mut sub_inputs) = split_pair(
        "GF180MCUD",
        MatchKind::Moderate,
        Some((&["M1", "M2"], same_metal::Coverage::NONE)),
        &[],
        "split_whole_sub",
    )
    .expect("lower split subcell");
    let (sub_lib, _) = finish_library(&mut sub_drawing, &mut sub_inputs, "split_whole_sub");
    let subcell = Subcell {
        part: MessageField::some(part_msg("pair", &["M1", "M2", "M3"], &[], PORTS)),
        cells: MessageField::some(sub_lib),
        ..Default::default()
    };
    let make_block = |tag: &str| {
        let tech = drawn_cuts_tech("GF180MCUD");
        let module = pair_module(&tech, MatchKind::Moderate, "split", true, &[]);
        let package = Package {
            top: "split".into(),
            modules: vec![module],
            ..Default::default()
        };
        let declarations = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(&["pair"], "sub")],
                ..Default::default()
            }],
            ..Default::default()
        };
        let (drawing, inputs, _) = place_drawing(
            tech,
            package,
            declarations,
            None,
            vec![subcell.clone()],
            Vec::new(),
            tag,
        );
        (drawing, inputs)
    };

    // Unstated: finish's `unstated_partials` reports the exact refusal.
    let expected_partial = "same_metal(\"M1\", \"M2\", coverage=\"none\"), of the subcell `pair`: \
        it names part of the matched group M1/M2/M4, which the block's own layout doesn't state \
        at coverage \"none\": a subcell's statement holds its own routing off the members that it \
        draws, and the block's own layout states the group whole at \"none\", which holds the \
        block's routing and checks the whole group's coverage";
    let (mut drawing, mut inputs) = make_block("split_whole_unstated");
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected failure: {failure:?}");
    let partials = &checked
        .steps
        .iter()
        .find(|(s, _)| *s == "unstated_partials")
        .expect("unstated_partials step")
        .1;
    assert_eq!(partials, &vec![expected_partial.to_string()]);

    // The block's own layout names a group whole, never part of one.
    let (mut part_drawing, part_inputs) = make_block("split_whole_part_refused");
    let expanded_part = Expanded {
        statements: vec![same_metal_stmt(&["M1", "M2"], same_metal::Coverage::NONE)],
        ..Default::default()
    };
    let refusal = match draw_lowering::state_of(&mut part_drawing, &part_inputs, &expanded_part) {
        Ok(()) => panic!("block stating part of group must be refused"),
        Err(refusal) => refusal,
    };
    match refusal.failure {
        Failure::Refused(words) => assert_eq!(
            words,
            "split: same_metal(\"M1\", \"M2\", coverage=\"none\"): names part of the matched \
             group M1/M2/M4: a block's own layout states the same metal of a group whole, and \
             only a subcell's drawing states it of part of one, the members that it draws"
        ),
        other => panic!("expected Refused, got {other:?}"),
    }

    // Whole at coverage="equal" still leaves the partial unstated.
    let (mut eq_drawing, mut eq_inputs) = make_block("split_whole_equal");
    let eq_expanded = Expanded {
        statements: vec![same_metal_stmt(
            &["M1", "M2", "M4"],
            same_metal::Coverage::EQUAL,
        )],
        ..Default::default()
    };
    if let Err(refusal) = draw_lowering::state_of(&mut eq_drawing, &eq_inputs, &eq_expanded) {
        panic!("split_whole_equal: state_of failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut eq_drawing, &mut eq_inputs);
    assert!(failure.is_none());
    let partials = &checked
        .steps
        .iter()
        .find(|(s, _)| *s == "unstated_partials")
        .expect("unstated_partials step")
        .1;
    assert_eq!(partials, &vec![expected_partial.to_string()]);

    // Whole at coverage="none" clears `unstated_partials`.
    let (mut ok_drawing, mut ok_inputs) = make_block("split_whole_none");
    let ok_expanded = Expanded {
        statements: vec![same_metal_stmt(
            &["M1", "M2", "M4"],
            same_metal::Coverage::NONE,
        )],
        ..Default::default()
    };
    if let Err(refusal) = draw_lowering::state_of(&mut ok_drawing, &ok_inputs, &ok_expanded) {
        panic!("split_whole_none: state_of failed: {:?}", refusal.failure);
    }
    let (checked, failure) = draw_finishing::checked(&mut ok_drawing, &mut ok_inputs);
    assert!(failure.is_none());
    let partials = &checked
        .steps
        .iter()
        .find(|(s, _)| *s == "unstated_partials")
        .expect("unstated_partials step")
        .1;
    assert!(
        partials.is_empty(),
        "expected no partials, got {partials:?}"
    );
}

#[test]
fn a_block_states_one_of_the_groups_that_a_part_may_mean() {
    let groups: &[&[&str]] = &[&["M1", "M4"], &["M1", "M2", "M4"]];
    let (mut sub_drawing, mut sub_inputs) = split_pair(
        "GF180MCUD",
        MatchKind::Moderate,
        Some((&["M1"], same_metal::Coverage::NONE)),
        groups,
        "eligible_sub",
    )
    .expect("lower eligible subcell");
    let (sub_lib, _) = finish_library(&mut sub_drawing, &mut sub_inputs, "eligible_sub");
    let partials = &top_geometry(&sub_lib).partial_same_metal;
    assert_eq!(partials.len(), 1);
    assert_eq!(partials[0].members, vec!["M1"]);
    assert_eq!(partials[0].scope, "");
    let eligible: Vec<&[String]> = partials[0]
        .eligible
        .iter()
        .map(|g| g.members.as_slice())
        .collect();
    assert_eq!(eligible, vec![&["M1".to_string(), "M4".to_string()][..]]);

    let subcell = Subcell {
        part: MessageField::some(part_msg("pair", &["M1", "M2", "M3"], &[], PORTS)),
        cells: MessageField::some(sub_lib),
        ..Default::default()
    };
    let expected_eligible_refusal = "same_metal(\"M1\", coverage=\"none\"), of the subcell `pair`: \
        it names part of the matched group M1/M4, which the block's own layout doesn't state at \
        coverage \"none\": a subcell's statement holds its own routing off the members that it \
        draws, and the block's own layout states the group whole at \"none\", which holds the \
        block's routing and checks the whole group's coverage";
    for (members, expect_refused, tag) in [
        (&["M1", "M2", "M4"][..], true, "eligible_wrong_group"),
        (&["M1", "M4"][..], false, "eligible_right_group"),
    ] {
        let tech = drawn_cuts_tech("GF180MCUD");
        let module = pair_module(&tech, MatchKind::Moderate, "split", true, groups);
        let package = Package {
            top: "split".into(),
            modules: vec![module],
            ..Default::default()
        };
        let declarations = Declarations {
            frames: vec![DeclaredFrame {
                rows: vec![instances_row(&["pair"], "sub")],
                ..Default::default()
            }],
            ..Default::default()
        };
        let (mut drawing, mut inputs, _) = place_drawing(
            tech,
            package,
            declarations,
            None,
            vec![subcell.clone()],
            Vec::new(),
            tag,
        );
        let stmt = Expanded {
            statements: vec![same_metal_stmt(members, same_metal::Coverage::NONE)],
            ..Default::default()
        };
        if let Err(refusal) = draw_lowering::state_of(&mut drawing, &inputs, &stmt) {
            panic!("{tag}: state_of failed: {:?}", refusal.failure);
        }
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        assert!(failure.is_none(), "{tag}: unexpected failure: {failure:?}");
        let problems = &checked
            .steps
            .iter()
            .find(|(s, _)| *s == "unstated_partials")
            .expect("unstated_partials step")
            .1;
        if expect_refused {
            assert_eq!(problems, &vec![expected_eligible_refusal.to_string()]);
        } else {
            assert!(
                problems.is_empty(),
                "{tag}: expected no problems, got {problems:?}"
            );
        }
    }
}
