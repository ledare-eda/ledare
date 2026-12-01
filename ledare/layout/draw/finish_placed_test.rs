// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `finish_placed`:
//! - `--records` mode: writes the same `guard_rings`, `tap_rows` and
//!   `transistor_rows` as `draw`'s own `finish`, populates nested rings and
//!   width-derived `contact_rows` on gf180mcuD, returns empty records on a
//!   rowless cell without `--declarations`, and refuses rows without
//!   `--declarations`.
//! - `--connectivity` mode: accepts a connected cell without writing any
//!   outputs, refuses an open net in `connectivity`'s words naming the net and
//!   its piece count, and refuses mixing `--connectivity` with `--records` or
//!   finishing output flags.
//! - Finishing mode: matches `draw`'s five output files byte for byte, rejects
//!   a broken shape with its connectivity/pin-coverage diagnostic, expands
//!   `open_layers` via `draw_lowering::applied::open_layers`, finishes a
//!   rowless cell without `--declarations`, refuses mixing `--records` with
//!   finishing flags, and refuses a flag passed where a value is expected.

use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, OpenLayers, Pin, Placement, Rect, Shape, cell, shape,
};
use circuit_rust_proto::ledare::{
    Device, Module, Mosfet, Netlist, Package, Polarity, Port, device, module, port,
};
use draw_placed_rust_proto::ledare::draw::{FillExclusion, Placed};

const ROUTED_DIAGRAM: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(ground, m1),
                d_col := column("d", to = "top", pin = "top"),
                g_col := column("g", to = "bottom", pin = "bottom"),
                right_end(ground, m1),
                s_col := column("s", to = ["top", "bottom"], pin = True),
            ],
            rows = [
                ground := rail("s", contacts(m1, "s"), s_col),
                t_d := track(wire("d", contacts(m1, "d"), d_col)),
                m1 := row("M1", sd = "up"),
                t_g := track(wire("g", gate(m1, "g"), g_col)),
            ],
        ),
    ],
    statements = [
        single_cuts(["d", "s"]),
    ],
)
"#;

const NESTED_RING_DIAGRAM: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_top, inner_top, nmos, inner_bottom, outer_bottom),
                right_end(outer_top, inner_top, nmos, inner_bottom, outer_bottom),
            ],
            rows = [
                outer_top := rail("vdd"),
                inner_top := rail("vss"),
                nmos := row("M1", sd = "down"),
                inner_bottom := rail("vss", ring = inner_top),
                outer_bottom := rail("vdd", ring = outer_top),
            ],
        ),
    ],
)
"#;

fn runfile(var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("test runfiles");
    let rel = std::env::var(var).unwrap_or_else(|_| panic!("missing env {var}"));
    rf.rlocation(&rel)
        .unwrap_or_else(|| panic!("{rel} not found in runfiles"))
}

fn temp_dir(tag: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("finish_placed_test_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn no_parameters_descriptors() -> Vec<u8> {
    FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("ledare/parameters.proto".to_string()),
            package: Some("ledare".to_string()),
            syntax: Some("proto3".to_string()),
            message_type: vec![DescriptorProto {
                name: Some("NoParameters".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec()
}

fn port(name: &str, direction: port::Direction, role: port::Role) -> Port {
    Port {
        name: name.to_string(),
        direction: EnumValue::from(direction),
        role: EnumValue::from(role),
        ..Default::default()
    }
}

fn sky130_transistor_package() -> Package {
    let mosfet = Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "s".to_string(),
        cell: "sky130_fd_pr__nfet_01v8".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1000,
        length_nm: 150,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    Package {
        top: "transistor".to_string(),
        modules: vec![Module {
            name: "transistor".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("d", port::Direction::OUTPUT, port::Role::SIGNAL),
                port("g", port::Direction::INPUT, port::Role::SIGNAL),
                port("s", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["d".to_string(), "g".to_string(), "s".to_string()],
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn gf180_nested_ring_package() -> Package {
    let mosfet = Mosfet {
        d: "vdd".to_string(),
        g: "g".to_string(),
        s: "vss".to_string(),
        b: "vss".to_string(),
        cell: "nfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1000,
        length_nm: 280,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    Package {
        top: "nested_rings".to_string(),
        modules: vec![Module {
            name: "nested_rings".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                port("g", port::Direction::INPUT, port::Role::SIGNAL),
                port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["g".to_string(), "vdd".to_string(), "vss".to_string()],
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn run_ok(program: &Path, args: &[String], label: &str) {
    let out = Command::new(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{label}: failed to launch {}: {e}", program.display()));
    assert!(
        out.status.success(),
        "{label} exited {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

struct PreparedSky130 {
    dir: PathBuf,
    circuit: PathBuf,
    pdk: PathBuf,
    declarations: PathBuf,
    lowered: PathBuf,
    draw_outputs: [(&'static str, PathBuf); 5],
}

fn prepare_sky130_transistor(tag: &str) -> PreparedSky130 {
    let dir = temp_dir(tag);
    let diagram = dir.join("transistor.stk");
    let descriptors = dir.join("descriptors.binpb");
    let parameters = dir.join("parameters.binpb");
    let parameters_text = dir.join("parameters.txtpb");
    let circuit = dir.join("circuit.binpb");
    let images = dir.join("images.binpb");
    let declarations = dir.join("declarations.binpb");
    let statements = dir.join("statements.binpb");
    let rows = dir.join("rows.binpb");
    let expanded = dir.join("expanded.binpb");
    let lowered = dir.join("lowered.binpb");
    let pdk = runfile("SKY130A");
    let pdk_descriptors = runfile("PDK_DESCRIPTORS");

    std::fs::write(&diagram, ROUTED_DIAGRAM).expect("write diagram");
    std::fs::write(&descriptors, no_parameters_descriptors()).expect("write descriptors");
    std::fs::write(&parameters, b"").expect("write parameters");
    std::fs::write(&parameters_text, "# proto-message: ledare.NoParameters\n")
        .expect("write parameters text");
    std::fs::write(&circuit, sky130_transistor_package().encode_to_vec()).expect("write circuit");
    std::fs::write(&images, b"").expect("write images");

    let variant = format!(
        "--variant=transistor:sky130A:{}:{}:{}:{}",
        parameters.display(),
        circuit.display(),
        images.display(),
        pdk.display(),
    );
    run_ok(
        &runfile("STICK_DECLARATIONS"),
        &[
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            "--message=ledare.NoParameters".to_string(),
            "--pdks=sky130A".to_string(),
            format!("--pdk-descriptors={}", pdk_descriptors.display()),
            variant.clone(),
            format!("--output={}", declarations.display()),
            format!("--statements={}", statements.display()),
            "--subcell-depth=1".to_string(),
        ],
        "stick_declarations",
    );
    run_ok(
        &runfile("PLACE_ROWS"),
        &[
            "--block=//ledare/layout/draw:transistor".to_string(),
            "--pdk=sky130A".to_string(),
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            format!("--parameters-text={}", parameters_text.display()),
            format!("--parameters={}", parameters.display()),
            format!("--circuit={}", circuit.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--declarations={}", declarations.display()),
            format!("--statements={}", statements.display()),
            format!("--output={}", rows.display()),
        ],
        "place_rows",
    );
    run_ok(
        &runfile("STICK_EXPAND"),
        &[
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            "--message=ledare.NoParameters".to_string(),
            "--pdks=sky130A".to_string(),
            format!("--pdk-descriptors={}", pdk_descriptors.display()),
            variant,
            format!("--rows={}", rows.display()),
            format!("--output={}", expanded.display()),
        ],
        "stick_expand",
    );

    let draw_outputs = [
        ("--gds", dir.join("draw.gds")),
        ("--cells", dir.join("draw.cells.binpb")),
        ("--drawing", dir.join("draw.drawing.binpb")),
        ("--drawn-circuit", dir.join("draw.drawn_circuit.binpb")),
        ("--circuit", dir.join("draw.circuit.binpb")),
    ];
    let common_draw = |extra: Option<String>| {
        let mut argv = vec![
            "draw".to_string(),
            "--block=//ledare/layout/draw:transistor".to_string(),
            "--variant=transistor".to_string(),
            "--pdk=sky130A".to_string(),
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            "--pdks=sky130A".to_string(),
            format!("--pdk-descriptors={}", pdk_descriptors.display()),
            format!("--parameters-text={}", parameters_text.display()),
            format!("--parameters={}", parameters.display()),
            format!("--circuit-in={}", circuit.display()),
            format!("--images={}", images.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--declarations={}", declarations.display()),
            format!("--statements={}", statements.display()),
            format!("--rows={}", rows.display()),
            format!("--expanded={}", expanded.display()),
        ];
        for (flag, path) in &draw_outputs {
            argv.push(format!("{flag}={}", path.display()));
        }
        if let Some(flag) = extra {
            argv.push(flag);
        }
        argv
    };
    run_ok(&runfile("DRAW"), &common_draw(None), "draw full");
    run_ok(
        &runfile("DRAW"),
        &common_draw(Some(format!("--lowered={}", lowered.display()))),
        "draw --lowered",
    );

    PreparedSky130 {
        dir,
        circuit,
        pdk,
        declarations,
        lowered,
        draw_outputs,
    }
}

fn rowless_wire_inputs(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let dir = temp_dir(tag);
    let pdk = runfile("SKY130A");
    let package = Package {
        top: "wire".to_string(),
        modules: vec![Module {
            name: "wire".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![port("a", port::Direction::INOUT, port::Role::SIGNAL)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let rect = Rect {
        x0: 0,
        y0: 0,
        x1: 1000,
        y1: 500,
        ..Default::default()
    };
    let placed = Placed {
        cell: MessageField::some(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(rect.clone()),
                source: EnumValue::from(shape::Source::BLOCK),
                ..Default::default()
            }],
            pins: vec![Pin {
                net: "a".to_string(),
                layer: "m1".to_string(),
                rect: MessageField::some(rect),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let placed_path = dir.join("placed.binpb");
    let circuit_path = dir.join("circuit.binpb");
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write placed");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");
    (dir, placed_path, circuit_path, pdk)
}

#[test]
fn records_match_draws_finished_cell() {
    let prep = prepare_sky130_transistor("routed_records");
    let records_path = prep.dir.join("records.binpb");
    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", prep.lowered.display()),
            format!("--declarations={}", prep.declarations.display()),
            format!("--circuit-in={}", prep.circuit.display()),
            format!("--pdk-descriptor={}", prep.pdk.display()),
            format!("--records={}", records_path.display()),
        ],
        "finish_placed --records",
    );

    let (_, draw_cells) = &prep.draw_outputs[1];
    let library = Library::decode_from_slice(&std::fs::read(draw_cells).expect("read cells"))
        .expect("decode Library");
    let finished = library
        .cells
        .iter()
        .find(|c| c.name == library.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g.as_ref()),
            _ => None,
        })
        .expect("top cell geometry");
    let records = Geometry::decode_from_slice(&std::fs::read(&records_path).expect("read records"))
        .expect("decode records Geometry");

    assert!(!finished.tap_rows.is_empty());
    assert!(!finished.transistor_rows.is_empty());
    assert_eq!(records.guard_rings, finished.guard_rings);
    assert_eq!(records.tap_rows, finished.tap_rows);
    assert_eq!(records.transistor_rows, finished.transistor_rows);
}

#[test]
fn records_populate_nested_rings_on_gf180mcud() {
    let dir = temp_dir("nested_rings");
    let diagram = dir.join("nested_rings.stk");
    let descriptors = dir.join("descriptors.binpb");
    let parameters = dir.join("parameters.binpb");
    let parameters_text = dir.join("parameters.txtpb");
    let circuit = dir.join("circuit.binpb");
    let images = dir.join("images.binpb");
    let declarations = dir.join("declarations.binpb");
    let statements = dir.join("statements.binpb");
    let rows = dir.join("rows.binpb");
    let placed = dir.join("placed.binpb");
    let records_path = dir.join("records.binpb");
    let pdk = runfile("GF180MCUD");
    let pdk_descriptors = runfile("PDK_DESCRIPTORS");

    std::fs::write(&diagram, NESTED_RING_DIAGRAM).expect("write diagram");
    std::fs::write(&descriptors, no_parameters_descriptors()).expect("write descriptors");
    std::fs::write(&parameters, b"").expect("write parameters");
    std::fs::write(&parameters_text, "# proto-message: ledare.NoParameters\n")
        .expect("write parameters text");
    std::fs::write(&circuit, gf180_nested_ring_package().encode_to_vec()).expect("write circuit");
    std::fs::write(&images, b"").expect("write images");

    let variant = format!(
        "--variant=nested_rings:gf180mcuD:{}:{}:{}:{}",
        parameters.display(),
        circuit.display(),
        images.display(),
        pdk.display(),
    );
    run_ok(
        &runfile("STICK_DECLARATIONS"),
        &[
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            "--message=ledare.NoParameters".to_string(),
            "--pdks=gf180mcuD".to_string(),
            format!("--pdk-descriptors={}", pdk_descriptors.display()),
            variant,
            format!("--output={}", declarations.display()),
            format!("--statements={}", statements.display()),
            "--subcell-depth=1".to_string(),
        ],
        "stick_declarations",
    );
    run_ok(
        &runfile("PLACE_ROWS"),
        &[
            "--block=//ledare/layout/draw:nested_rings".to_string(),
            "--pdk=gf180mcuD".to_string(),
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            format!("--parameters-text={}", parameters_text.display()),
            format!("--parameters={}", parameters.display()),
            format!("--circuit={}", circuit.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--declarations={}", declarations.display()),
            format!("--statements={}", statements.display()),
            format!("--output={}", rows.display()),
        ],
        "place_rows",
    );
    run_ok(
        &runfile("DRAW"),
        &[
            "draw".to_string(),
            "--block=//ledare/layout/draw:nested_rings".to_string(),
            "--variant=nested_rings".to_string(),
            "--pdk=gf180mcuD".to_string(),
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", descriptors.display()),
            "--pdks=gf180mcuD".to_string(),
            format!("--pdk-descriptors={}", pdk_descriptors.display()),
            format!("--parameters-text={}", parameters_text.display()),
            format!("--parameters={}", parameters.display()),
            format!("--circuit-in={}", circuit.display()),
            format!("--images={}", images.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--declarations={}", declarations.display()),
            format!("--statements={}", statements.display()),
            format!("--rows={}", rows.display()),
            format!("--expanded={}", dir.join("unused_expanded.binpb").display()),
            format!("--gds={}", dir.join("unused.gds").display()),
            format!("--cells={}", dir.join("unused_cells.binpb").display()),
            format!("--drawing={}", dir.join("unused_drawing.binpb").display()),
            format!(
                "--drawn-circuit={}",
                dir.join("unused_drawn.binpb").display()
            ),
            format!("--circuit={}", dir.join("unused_circuit.binpb").display()),
            format!("--placed={}", placed.display()),
        ],
        "draw --placed",
    );
    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", placed.display()),
            format!("--declarations={}", declarations.display()),
            format!("--circuit-in={}", circuit.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--records={}", records_path.display()),
        ],
        "finish_placed --records nested rings",
    );

    let records = Geometry::decode_from_slice(&std::fs::read(&records_path).expect("read records"))
        .expect("decode nested rings records");
    assert_eq!(records.guard_rings.len(), 2);
    let inner = records
        .guard_rings
        .iter()
        .find(|r| r.around.is_empty())
        .expect("inner ring");
    let outer = records
        .guard_rings
        .iter()
        .find(|r| !r.around.is_empty())
        .expect("outer ring");
    assert_eq!(inner.net, "vss");
    assert!(!inner.well);
    assert_eq!(inner.devices, vec!["M1"]);
    assert_eq!(outer.net, "vdd");
    assert!(outer.well);
    assert_eq!(outer.devices, vec!["M1"]);
    assert_eq!(outer.around, inner.name);
    assert_eq!(records.tap_rows.len(), 4);
    assert!(
        records
            .tap_rows
            .iter()
            .all(|t| t.contact_rows >= 1 && t.rail_height_nm > 0)
    );
    let outer_top_tap = records
        .tap_rows
        .iter()
        .find(|t| t.tap == outer.top)
        .expect("outer top tap row");
    assert!(
        outer_top_tap.contact_rows > 1,
        "expected gf180mcuD second_ring width to derive >1 contact_rows, got {}",
        outer_top_tap.contact_rows
    );
    assert_eq!(records.transistor_rows.len(), 1);
    assert_eq!(records.transistor_rows[0].groups[0].device, "M1");

    // Missing --declarations when --placed has rows is refused.
    let missing = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed.display()),
            format!("--circuit-in={}", circuit.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--records={}", dir.join("missing.binpb").display()),
        ])
        .output()
        .expect("run finish_placed without declarations");
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(
        stderr.contains("--declarations"),
        "expected --declarations error, got: {stderr}"
    );
}

#[test]
fn records_empty_on_rowless_cell_without_declarations() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("rowless_records");
    let records_path = dir.join("records.binpb");

    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--records={}", records_path.display()),
        ],
        "finish_placed --records rowless",
    );
    let records = Geometry::decode_from_slice(&std::fs::read(&records_path).expect("read records"))
        .expect("decode rowless records");
    assert!(records.guard_rings.is_empty());
    assert!(records.tap_rows.is_empty());
    assert!(records.transistor_rows.is_empty());
}

#[test]
fn finishes_placed_byte_identical_to_draw() {
    let prep = prepare_sky130_transistor("parity");
    let finished_outputs = [
        ("--gds", prep.dir.join("fin.gds")),
        ("--cells", prep.dir.join("fin.cells.binpb")),
        ("--drawing", prep.dir.join("fin.drawing.binpb")),
        ("--drawn-circuit", prep.dir.join("fin.drawn_circuit.binpb")),
        ("--circuit", prep.dir.join("fin.circuit.binpb")),
    ];
    let mut argv = vec![
        format!("--placed={}", prep.lowered.display()),
        format!("--declarations={}", prep.declarations.display()),
        format!("--circuit-in={}", prep.circuit.display()),
        format!("--pdk-descriptor={}", prep.pdk.display()),
    ];
    for (flag, path) in &finished_outputs {
        argv.push(format!("{flag}={}", path.display()));
    }
    run_ok(&runfile("FINISH_PLACED"), &argv, "finish_placed");

    for ((flag, draw_path), (_, fin_path)) in prep.draw_outputs.iter().zip(&finished_outputs) {
        let expected = std::fs::read(draw_path).expect("read draw output");
        let actual = std::fs::read(fin_path).expect("read finish_placed output");
        assert!(!expected.is_empty(), "{flag}: draw produced empty output");
        assert_eq!(
            actual, expected,
            "{flag}: finish_placed output differs from draw"
        );
    }
}

#[test]
fn refuses_broken_shape_in_placed() {
    let prep = prepare_sky130_transistor("broken");
    let bytes = std::fs::read(&prep.lowered).expect("read lowered");
    let mut placed = Placed::decode_from_slice(&bytes).expect("decode Placed");
    let cell = placed.cell.get_or_insert_default();
    let before = cell.shapes.len();
    // Drop routed metal shapes on net "d" so net "d" opens between drain and pin.
    cell.shapes
        .retain(|s| !(s.net == "d" && (s.layer == "m1" || s.layer == "m2" || s.layer == "m3")));
    assert!(
        cell.shapes.len() < before,
        "expected routed shapes on net d to remove"
    );
    let broken_path = prep.dir.join("broken.binpb");
    std::fs::write(&broken_path, placed.encode_to_vec()).expect("write broken Placed");

    let out = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", broken_path.display()),
            format!("--declarations={}", prep.declarations.display()),
            format!("--circuit-in={}", prep.circuit.display()),
            format!("--pdk-descriptor={}", prep.pdk.display()),
            format!("--cells={}", prep.dir.join("broken.cells.binpb").display()),
        ])
        .output()
        .expect("run finish_placed on broken Placed");
    assert_eq!(
        out.status.code(),
        Some(1),
        "finish_placed unexpectedly succeeded on broken net d"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.starts_with("finish_placed:"),
        "expected finishing refusal, not CLI/input error: {stderr}"
    );
    assert!(
        stderr.contains("pin d at m3") && stderr.contains("is not on a shape of its net"),
        "expected pin-coverage diagnostic for net d, got: {stderr}"
    );
}

#[test]
fn finishes_rowless_cell_without_declarations() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("rowless_finish");
    let cells_path = dir.join("cells.binpb");

    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--cells={}", cells_path.display()),
        ],
        "finish_placed rowless",
    );
    let bytes = std::fs::read(&cells_path).expect("read rowless cells");
    let library = Library::decode_from_slice(&bytes).expect("decode Library");
    assert_eq!(library.top, "wire");
    assert_eq!(library.pdk, "sky130A");
    assert_eq!(library.cells.len(), 1);
}

#[test]
fn refuses_mixing_records_and_finishing_flags() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("mixed_flags");
    let out = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--records={}", dir.join("records.binpb").display()),
            format!("--cells={}", dir.join("cells.binpb").display()),
        ])
        .output()
        .expect("run finish_placed with mixed flags");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--records"),
        "expected --records mode error, got: {stderr}"
    );
}

#[test]
fn refuses_flag_consumed_as_missing_value() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("missing_flag_value");
    let out = Command::new(runfile("FINISH_PLACED"))
        .current_dir(&dir)
        .args([
            "--placed",
            placed_path.to_str().expect("utf8 path"),
            "--circuit-in",
            circuit_path.to_str().expect("utf8 path"),
            "--pdk-descriptor",
            pdk.to_str().expect("utf8 path"),
            "--records",
            "--cells",
            dir.join("out.cells.binpb").to_str().expect("utf8 path"),
        ])
        .output()
        .expect("run finish_placed with --records --cells");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("missing value for --records"),
        "expected missing value error for --records, got: {stderr}"
    );
    assert!(
        !dir.join("--cells").exists(),
        "must not write a file named --cells"
    );
}

#[test]
fn expands_open_layers_on_rowless_cell() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("open_layers");
    let mut placed = Placed::decode_from_slice(&std::fs::read(&placed_path).expect("read placed"))
        .expect("decode Placed");
    placed
        .cell
        .get_or_insert_default()
        .open_layers
        .push(OpenLayers {
            layers: vec!["m3".to_string(), "m1".to_string()],
            why: "wires run over it".to_string(),
            ..Default::default()
        });
    let opened_path = dir.join("opened.binpb");
    std::fs::write(&opened_path, placed.encode_to_vec()).expect("write opened Placed");
    let cells_path = dir.join("cells.binpb");

    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", opened_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--cells={}", cells_path.display()),
        ],
        "finish_placed open_layers",
    );
    let library = Library::decode_from_slice(&std::fs::read(&cells_path).expect("read cells"))
        .expect("decode Library");
    let top = library
        .cells
        .iter()
        .find(|c| c.name == library.top)
        .expect("top cell");
    let geom = match &top.body {
        Some(cell::Body::Geometry(g)) => g,
        other => panic!("expected geometry, got {other:?}"),
    };
    assert_eq!(geom.open_layers.len(), 1);
    assert_eq!(
        geom.open_layers[0].layers,
        vec!["li".to_string(), "m1".to_string(), "m3".to_string()]
    );
    assert_eq!(geom.open_layers[0].why, "wires run over it");

    // Unknown layer is refused in leave_open's words.
    placed.cell.get_or_insert_default().open_layers = vec![OpenLayers {
        layers: vec!["bogus".to_string()],
        why: "invalid".to_string(),
        ..Default::default()
    }];
    let bad_path = dir.join("bad_open.binpb");
    std::fs::write(&bad_path, placed.encode_to_vec()).expect("write bad Placed");
    let bad = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", bad_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--cells={}", dir.join("bad.cells.binpb").display()),
        ])
        .output()
        .expect("run finish_placed on bogus open layer");
    assert_eq!(bad.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(
        stderr.contains("leave_open: sky130A draws no bogus"),
        "expected leave_open refusal, got: {stderr}"
    );
}

#[test]
fn finishing_validates_fill_exclusions_in_exact_words() {
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("fill_exclusions");
    let base = Placed::decode_from_slice(&std::fs::read(&placed_path).expect("read placed"))
        .expect("decode Placed");
    let cases: [(&str, Vec<FillExclusion>, &str); 4] = [
        (
            "empty",
            vec![FillExclusion {
                members: vec![],
                why: "reason".to_string(),
                ..Default::default()
            }],
            "wire: exclude_fill(, why='reason'): name the devices or blocks whose area keeps the fill out\n",
        ),
        (
            "duplicate",
            vec![FillExclusion {
                members: vec!["C1".to_string(), "C1".to_string()],
                why: "reason".to_string(),
                ..Default::default()
            }],
            "wire: exclude_fill(\"C1\", \"C1\", why='reason'): names C1 twice\n",
        ),
        (
            "blank_why",
            vec![FillExclusion {
                members: vec!["C1".to_string()],
                why: "   ".to_string(),
                ..Default::default()
            }],
            "wire: exclude_fill(\"C1\", why='   '): say why the area keeps the fill out (why=...), as fill is kept out only where it is needed\n",
        ),
        (
            "unknown",
            vec![FillExclusion {
                members: vec!["C9".to_string()],
                why: "reason".to_string(),
                ..Default::default()
            }],
            "wire: exclude_fill(\"C9\", why='reason'): C9 is not a resistor, capacitor or block of wire\n",
        ),
    ];
    for (tag, exclusions, expected) in cases {
        let mut placed = base.clone();
        placed.fill_exclusions = exclusions;
        let path = dir.join(format!("bad_{tag}.binpb"));
        std::fs::write(&path, placed.encode_to_vec()).expect("write bad Placed");
        let out = Command::new(runfile("FINISH_PLACED"))
            .args([
                format!("--placed={}", path.display()),
                format!("--circuit-in={}", circuit_path.display()),
                format!("--pdk-descriptor={}", pdk.display()),
                format!(
                    "--cells={}",
                    dir.join(format!("bad_{tag}.cells.binpb")).display()
                ),
            ])
            .output()
            .expect("run finish_placed on bad fill_exclusion");
        assert_eq!(out.status.code(), Some(1), "{tag}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), expected, "{tag}");
    }
}

#[test]
fn connectivity_accepts_connected_cell() {
    let (_dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("connectivity_ok");
    let before = std::fs::read(&placed_path).expect("read placed before");
    let out = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            "--connectivity".to_string(),
        ])
        .output()
        .expect("run finish_placed --connectivity on connected cell");
    assert!(
        out.status.success(),
        "finish_placed --connectivity failed: {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(
        out.stdout.is_empty(),
        "expected empty stdout, got: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        out.stderr.is_empty(),
        "expected empty stderr, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let after = std::fs::read(&placed_path).expect("read placed after");
    assert_eq!(after, before, "input placed file was modified");
}

#[test]
fn connectivity_walks_top_level_transparent_subcell() {
    let dir = temp_dir("connectivity_subcell");
    let pdk = runfile("SKY130A");
    // Parent module has no schematic instance named "first".
    let package = Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![port("a", port::Direction::INOUT, port::Role::SIGNAL)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sub_rect = Rect {
        x0: 0,
        y0: 0,
        x1: 1000,
        y1: 500,
        ..Default::default()
    };
    let sub_library = Library {
        top: "sub".to_string(),
        pdk: "sky130A".to_string(),
        cells: vec![Cell {
            name: "sub".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                subcell: true,
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(sub_rect.clone()),
                    source: EnumValue::from(shape::Source::BLOCK),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sub_path = dir.join("sub.cells.binpb");
    let circuit_path = dir.join("circuit.binpb");
    std::fs::write(&sub_path, sub_library.encode_to_vec()).expect("write subcell library");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");

    let parent_with_subcell_at = |x: i64| Placed {
        cell: MessageField::some(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(sub_rect.clone()),
                source: EnumValue::from(shape::Source::BLOCK),
                ..Default::default()
            }],
            pins: vec![Pin {
                net: "a".to_string(),
                layer: "m1".to_string(),
                rect: MessageField::some(sub_rect.clone()),
                ..Default::default()
            }],
            placements: vec![Placement {
                name: "first".to_string(),
                cell: "sub".to_string(),
                x,
                y: 0,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    // Touching at x = 1000: parent's and subcell's shapes on "a" form one piece.
    let joined_path = dir.join("joined.binpb");
    let joined_bytes = parent_with_subcell_at(1000).encode_to_vec();
    std::fs::write(&joined_path, &joined_bytes).expect("write joined Placed");
    let ok = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", joined_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--child-cells=sub|{}", sub_path.display()),
            "--connectivity".to_string(),
        ])
        .output()
        .expect("run finish_placed --connectivity on connected transparent subcell");
    assert!(
        ok.status.success(),
        "expected transparent subcell to connect in parent module, got {:?}\nstdout: {}\nstderr: {}",
        ok.status.code(),
        String::from_utf8_lossy(&ok.stdout),
        String::from_utf8_lossy(&ok.stderr),
    );
    assert!(ok.stdout.is_empty());
    assert!(ok.stderr.is_empty());
    assert_eq!(
        std::fs::read(&joined_path).expect("read joined after"),
        joined_bytes,
    );

    // Disjoint at x = 5000: transparent subcell's "a" piece is open from parent's.
    let open_path = dir.join("open.binpb");
    std::fs::write(&open_path, parent_with_subcell_at(5000).encode_to_vec())
        .expect("write open Placed");
    let open = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", open_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--child-cells=sub|{}", sub_path.display()),
            "--connectivity".to_string(),
        ])
        .output()
        .expect("run finish_placed --connectivity on open transparent subcell");
    assert_eq!(
        open.status.code(),
        Some(1),
        "expected open transparent subcell to be refused"
    );
    let stderr = String::from_utf8_lossy(&open.stderr);
    assert!(
        !stderr.starts_with("finish_placed:"),
        "expected connectivity refusal, not CLI/input error: {stderr}"
    );
    assert!(
        stderr.contains("a is in 2 unconnected pieces"),
        "expected open-net diagnostic for net a, got: {stderr}"
    );
}

#[test]
fn connectivity_refuses_open_net() {
    let dir = temp_dir("connectivity_open");
    let pdk = runfile("SKY130A");
    let package = Package {
        top: "pair".to_string(),
        modules: vec![Module {
            name: "pair".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![port("vss", port::Direction::INOUT, port::Role::GROUND)],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["vss".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let left = Rect {
        x0: 0,
        y0: 0,
        x1: 1000,
        y1: 500,
        ..Default::default()
    };
    let right = Rect {
        x0: 5000,
        y0: 0,
        x1: 6000,
        y1: 500,
        ..Default::default()
    };
    let placed = Placed {
        cell: MessageField::some(Geometry {
            shapes: vec![
                Shape {
                    layer: "m1".to_string(),
                    net: "vss".to_string(),
                    rect: MessageField::some(left.clone()),
                    source: EnumValue::from(shape::Source::BLOCK),
                    ..Default::default()
                },
                Shape {
                    layer: "m1".to_string(),
                    net: "vss".to_string(),
                    rect: MessageField::some(right.clone()),
                    source: EnumValue::from(shape::Source::BLOCK),
                    ..Default::default()
                },
            ],
            pins: vec![
                Pin {
                    net: "vss".to_string(),
                    layer: "m1".to_string(),
                    rect: MessageField::some(left),
                    ..Default::default()
                },
                Pin {
                    net: "vss".to_string(),
                    layer: "m1".to_string(),
                    rect: MessageField::some(right),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let placed_path = dir.join("open.binpb");
    let circuit_path = dir.join("circuit.binpb");
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write open Placed");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");

    let out = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            "--connectivity".to_string(),
        ])
        .output()
        .expect("run finish_placed --connectivity on open net");
    assert_eq!(
        out.status.code(),
        Some(1),
        "finish_placed --connectivity unexpectedly succeeded on open vss"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.starts_with("finish_placed:"),
        "expected connectivity refusal, not CLI/input error: {stderr}"
    );
    assert!(
        stderr.contains("vss is in 2 unconnected pieces"),
        "expected open-net diagnostic for vss, got: {stderr}"
    );

    // Mixing --connectivity with finishing outputs is refused with exit 2.
    let mixed = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            "--connectivity".to_string(),
            format!("--cells={}", dir.join("out.cells.binpb").display()),
        ])
        .output()
        .expect("run finish_placed with --connectivity and --cells");
    assert_eq!(mixed.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&mixed.stderr).contains("--connectivity"),
        "expected --connectivity mode error, got: {}",
        String::from_utf8_lossy(&mixed.stderr)
    );
}

#[test]
fn refuses_a_shape_grown_past_64_bits_in_the_pythons_words() {
    // connectivity_test.py's
    // ExactTypesTest.test_the_facing_gaps_take_shapes_and_refuse_as_the_python_did,
    // its refusal of a shape that its layer's space grows past 64 bits, in
    // the words that the live caller gives it (commit 5305e9dc0;
    // connectivity_tests.rs's `the_facing_gaps_refuse_as_the_python_did`
    // holds the refusal's value): the rowless wire's m1, moved onto the 5
    // nm grid to end 107 nm short of the most that 64 bits hold, which
    // sky130A's m1 space, 140 nm, grows past.
    let (dir, placed_path, circuit_path, pdk) = rowless_wire_inputs("grown");
    let mut placed = Placed::decode_from_slice(&std::fs::read(&placed_path).expect("read placed"))
        .expect("decode placed");
    let far = Rect {
        x0: 9_223_372_036_854_774_700,
        y0: 0,
        x1: 9_223_372_036_854_775_700,
        y1: 500,
        ..Default::default()
    };
    let cell = placed.cell.get_or_insert_default();
    cell.shapes[0].rect = MessageField::some(far.clone());
    cell.pins[0].rect = MessageField::some(far);
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write placed");
    let out = Command::new(runfile("FINISH_PLACED"))
        .args([
            format!("--placed={}", placed_path.display()),
            format!("--circuit-in={}", circuit_path.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--cells={}", dir.join("grown.cells.binpb").display()),
        ])
        .output()
        .expect("run finish_placed");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_ne!(out.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("a coordinate past the 64 bits that a Rect or a Transform holds"),
        "{stderr}"
    );
}
