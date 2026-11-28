//! Tests of `finish_placed --records`: the row records (`guard_rings`,
//! `tap_rows`, `transistor_rows`) match `draw`'s own `finish` on a routed
//! diagram, populate both rings and width-derived `contact_rows` on a
//! nested-ring rows-only gf180mcuD diagram, return empty records on a rowless
//! cell without `--declarations`, and refuse rows without `--declarations`.

use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use cell_rust_proto::ledare::{Geometry, Library, Pin, Rect, Shape, cell, shape};
use circuit_rust_proto::ledare::{
    Device, Module, Mosfet, Netlist, Package, Polarity, Port, device, module, port,
};
use draw_placed_rust_proto::ledare::draw::Placed;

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

#[test]
fn records_match_draws_finished_cell() {
    let dir = temp_dir("routed_records");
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
    let draw_cells = dir.join("draw.cells.binpb");
    let records_path = dir.join("records.binpb");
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
            format!("--gds={}", dir.join("draw.gds").display()),
            format!("--cells={}", draw_cells.display()),
            format!("--drawing={}", dir.join("draw.drawing.binpb").display()),
            format!(
                "--drawn-circuit={}",
                dir.join("draw.drawn_circuit.binpb").display()
            ),
            format!("--circuit={}", dir.join("draw.circuit.binpb").display()),
        ];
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
    run_ok(
        &runfile("FINISH_PLACED"),
        &[
            format!("--placed={}", lowered.display()),
            format!("--declarations={}", declarations.display()),
            format!("--circuit-in={}", circuit.display()),
            format!("--pdk-descriptor={}", pdk.display()),
            format!("--records={}", records_path.display()),
        ],
        "finish_placed --records",
    );

    let library = Library::decode_from_slice(&std::fs::read(&draw_cells).expect("read cells"))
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
    let dir = temp_dir("rowless_records");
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
    let records_path = dir.join("records.binpb");
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write placed");
    std::fs::write(&circuit_path, package.encode_to_vec()).expect("write circuit");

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
