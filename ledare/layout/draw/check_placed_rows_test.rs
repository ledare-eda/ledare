// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests `check_placed_rows` on real placed gf180mcuD fixtures (a ringed
//! butted NMOS row with dummies, a pair marked `"/"` not to share diffusion,
//! and ringed NMOS/PMOS rows in side-by-side frames, all placed through
//! `stick_declarations` -> `place_rows` -> `draw --placed`): clean placements
//! report no problems, each of the seven checks (off-grid shape, missing
//! dummy, broken butted tap, broken guard ring, net short, unlanded m1 below
//! least area, broken sharing mark) reports its exact complete problem list
//! when seeded, edge-touching m1 squares join while corner-only touching stays
//! apart (`geometry::regions`), and unknown placed row or frame names are
//! refused. The butted taps' and guard rings' cases are the old
//! techniques_test.py's: a butted end unstated, left unbutted or butted on
//! another net, and, on gf180mcuD and sky130A, a PMOS ring above an NMOS
//! ring closed, opened, its metal broken or its tap of the wrong type.

use std::path::PathBuf;
use std::process::Command;

use buffa::{EnumValue, Message, MessageField};
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use cell_rust_proto::ledare::{Rect, Shape};
use circuit_rust_proto::ledare::{
    Device, Intent, MirrorParasitics, Module, Mosfet, Netlist, Package, Polarity, Port,
    SymmetryPair, device, intent, module, port,
};
use draw_placed_rust_proto::ledare::draw::Placed;
use placement_rust_proto::ledare::rows::{Declarations, Value, declared_row, value};

const RINGED_DUMMY_DIAGRAM: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top, nmos, bottom),
                right_end(top, nmos, bottom),
            ],
            rows = [
                top := rail(net("vss")),
                nmos := row("M1", sd = "up", dummies = 1, butted = True),
                bottom := rail(net("vss"), ring = top),
            ],
        ),
    ],
)
"#;

const MARKED_DIAGRAM: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top, nmos, bottom),
                right_end(top, nmos, bottom),
            ],
            rows = [
                top := rail(net("vss")),
                nmos := row("M1 / M2", sd = "up"),
                bottom := rail(net("vss")),
            ],
        ),
    ],
)
"#;

const FRAMED_DIAGRAM: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(left, n, lb),
                right_end(left, n, lb),
            ],
            rows = [
                left := rail(net("vss")),
                n := row("MN", sd = "up"),
                lb := rail(net("vss"), ring = left),
            ],
        ),
        frame(
            columns = [
                left_end(right, p, rb),
                right_end(right, p, rb),
            ],
            rows = [
                right := rail(net("vdd")),
                p := row("MP", sd = "up"),
                rb := rail(net("vdd"), ring = right),
            ],
        ),
    ],
    align = "bottom",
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
    let dir = base.join(format!(
        "check_placed_rows_test_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn no_parameters_descriptors() -> Vec<u8> {
    FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("empty.proto".to_string()),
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

fn nmos_package() -> Package {
    let mosfet = Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "vss".to_string(),
        b: "vss".to_string(),
        cell: "nfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1000,
        length_nm: 280,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let ports = vec![
        Port {
            name: "d".to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::SIGNAL),
            ..Default::default()
        },
        Port {
            name: "g".to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::SIGNAL),
            ..Default::default()
        },
        Port {
            name: "vss".to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(port::Role::GROUND),
            ..Default::default()
        },
    ];
    let module = Module {
        name: "ringed_dummy".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["d".to_string(), "g".to_string(), "vss".to_string()],
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "ringed_dummy".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

fn run_ok(cmd: &mut Command, step: &str) {
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to run {step}: {e}"));
    assert!(
        out.status.success(),
        "{step} exited {:?}:\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

struct PlacedFixture {
    dir: PathBuf,
    placed: Placed,
    declarations: PathBuf,
    circuit: PathBuf,
    pdk: PathBuf,
}

fn marked_package() -> Package {
    let m = |d: &str, g: &str| Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: "vss".to_string(),
        b: "vss".to_string(),
        cell: "nfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1000,
        length_nm: 280,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let port_io = |name: &str, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let module = Module {
        name: "marked_pair".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_io("d1", port::Role::SIGNAL),
            port_io("g1", port::Role::SIGNAL),
            port_io("d2", port::Role::SIGNAL),
            port_io("g2", port::Role::SIGNAL),
            port_io("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "d1".to_string(),
                "g1".to_string(),
                "d2".to_string(),
                "g2".to_string(),
                "vss".to_string(),
            ],
            devices: vec![
                Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(m("d1", "g1")))),
                    ..Default::default()
                },
                Device {
                    name: "M2".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(m("d2", "g2")))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "marked_pair".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

fn framed_package() -> Package {
    let mn = Mosfet {
        d: "y".to_string(),
        g: "a".to_string(),
        s: "vss".to_string(),
        b: "vss".to_string(),
        cell: "nfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::NMOS),
        finger_width_nm: 1000,
        length_nm: 280,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let mp = Mosfet {
        d: "y".to_string(),
        g: "a".to_string(),
        s: "vdd".to_string(),
        b: "vdd".to_string(),
        cell: "pfet_03v3".to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(Polarity::PMOS),
        finger_width_nm: 2000,
        length_nm: 280,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let port_io = |name: &str, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let module = Module {
        name: "framed_rings".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_io("a", port::Role::SIGNAL),
            port_io("y", port::Role::SIGNAL),
            port_io("vdd", port::Role::SUPPLY),
            port_io("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "a".to_string(),
                "y".to_string(),
                "vdd".to_string(),
                "vss".to_string(),
            ],
            devices: vec![
                Device {
                    name: "MN".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mn))),
                    ..Default::default()
                },
                Device {
                    name: "MP".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(mp))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "framed_rings".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

fn build_fixture(tag: &str, diagram_text: &str, package: Package) -> PlacedFixture {
    build_fixture_on(tag, diagram_text, package, "gf180mcuD")
}

/// `build_fixture` on the PDK `pdk_name`, whose descriptor the env var of
/// its name in capitals names.
fn build_fixture_on(
    tag: &str,
    diagram_text: &str,
    package: Package,
    pdk_name: &str,
) -> PlacedFixture {
    let dir = temp_dir(tag);
    let diagram = dir.join("case.stk");
    std::fs::write(&diagram, diagram_text).expect("write diagram");
    let descriptors = dir.join("descriptors.binpb");
    std::fs::write(&descriptors, no_parameters_descriptors()).expect("write descriptors");
    let params_bin = dir.join("params.binpb");
    std::fs::write(&params_bin, b"").expect("write params");
    let params_text = dir.join("params.txtpb");
    std::fs::write(&params_text, "# proto-message: ledare.NoParameters\n").expect("write text");
    let circuit = dir.join("circuit.binpb");
    let block_name = package.top.clone();
    std::fs::write(&circuit, package.encode_to_vec()).expect("write circuit");
    let images = dir.join("images.binpb");
    std::fs::write(&images, b"").expect("write images");
    let pdk = runfile(&pdk_name.to_uppercase());
    let pdk_descriptors = runfile("PDK_DESCRIPTORS");
    let declarations = dir.join("declarations.binpb");
    let statements = dir.join("statements.binpb");
    let rows = dir.join("rows.binpb");
    let placed_path = dir.join("placed.binpb");

    let variant_flag = format!(
        "--variant={block_name}:{pdk_name}:{}:{}:{}:{}",
        params_bin.display(),
        circuit.display(),
        images.display(),
        pdk.display(),
    );
    run_ok(
        Command::new(runfile("STICK_DECLARATIONS"))
            .arg(format!("--diagram={}", diagram.display()))
            .arg(format!("--descriptors={}", descriptors.display()))
            .arg("--message=ledare.NoParameters")
            .arg("--pdks=gf180mcuD,sky130A")
            .arg(format!("--pdk-descriptors={}", pdk_descriptors.display()))
            .arg(&variant_flag)
            .arg(format!("--output={}", declarations.display()))
            .arg(format!("--statements={}", statements.display()))
            .arg("--subcell-depth=1")
            .arg("--allow-unpinned-ports"),
        "stick_declarations",
    );
    run_ok(
        Command::new(runfile("PLACE_ROWS"))
            .arg("--block=//ledare/layout/draw:ringed")
            .arg(format!("--pdk={pdk_name}"))
            .arg(format!("--diagram={}", diagram.display()))
            .arg(format!("--descriptors={}", descriptors.display()))
            .arg(format!("--parameters-text={}", params_text.display()))
            .arg(format!("--parameters={}", params_bin.display()))
            .arg(format!("--circuit={}", circuit.display()))
            .arg(format!("--pdk-descriptor={}", pdk.display()))
            .arg(format!("--declarations={}", declarations.display()))
            .arg(format!("--statements={}", statements.display()))
            .arg(format!("--output={}", rows.display())),
        "place_rows",
    );
    run_ok(
        Command::new(runfile("DRAW"))
            .arg("draw")
            .arg("--block=//ledare/layout/draw:ringed")
            .arg("--variant=ringed")
            .arg(format!("--pdk={pdk_name}"))
            .arg(format!("--diagram={}", diagram.display()))
            .arg(format!("--descriptors={}", descriptors.display()))
            .arg("--pdks=gf180mcuD,sky130A")
            .arg(format!("--pdk-descriptors={}", pdk_descriptors.display()))
            .arg(format!("--parameters-text={}", params_text.display()))
            .arg(format!("--parameters={}", params_bin.display()))
            .arg(format!("--circuit-in={}", circuit.display()))
            .arg(format!("--images={}", images.display()))
            .arg(format!("--pdk-descriptor={}", pdk.display()))
            .arg(format!("--declarations={}", declarations.display()))
            .arg(format!("--statements={}", statements.display()))
            .arg(format!("--rows={}", rows.display()))
            .arg(format!(
                "--expanded={}",
                dir.join("unused_expanded.binpb").display()
            ))
            .arg(format!("--gds={}", dir.join("unused.gds").display()))
            .arg(format!(
                "--cells={}",
                dir.join("unused_cells.binpb").display()
            ))
            .arg(format!(
                "--drawing={}",
                dir.join("unused_drawing.binpb").display()
            ))
            .arg(format!(
                "--drawn-circuit={}",
                dir.join("unused_drawn.binpb").display()
            ))
            .arg(format!(
                "--circuit={}",
                dir.join("unused_circuit.binpb").display()
            ))
            .arg(format!("--placed={}", placed_path.display())),
        "draw --placed",
    );
    let placed = Placed::decode_from_slice(&std::fs::read(&placed_path).expect("read placed"))
        .expect("decode placed");
    PlacedFixture {
        dir,
        placed,
        declarations,
        circuit,
        pdk,
    }
}

fn check_problems(fixture: &PlacedFixture, placed: &Placed, name: &str) -> Vec<String> {
    check_problems_declared(fixture, placed, &fixture.declarations, name)
}

/// The check's problems of `placed` against the declarations of the file
/// `declarations`.
fn check_problems_declared(
    fixture: &PlacedFixture,
    placed: &Placed,
    declarations: &std::path::Path,
    name: &str,
) -> Vec<String> {
    let placed_path = fixture.dir.join(format!("{name}.binpb"));
    let out_path = fixture.dir.join(format!("{name}.problems"));
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write placed");
    run_ok(
        Command::new(runfile("CHECK_PLACED_ROWS"))
            .arg(format!("--placed={}", placed_path.display()))
            .arg(format!("--declarations={}", declarations.display()))
            .arg(format!("--circuit={}", fixture.circuit.display()))
            .arg(format!("--pdk-descriptor={}", fixture.pdk.display()))
            .arg(format!("--output={}", out_path.display())),
        "check_placed_rows",
    );
    let text = std::fs::read_to_string(&out_path).expect("read problems");
    text.lines().map(str::to_string).collect()
}

fn check_refused(fixture: &PlacedFixture, placed: &Placed, name: &str) -> (Option<i32>, String) {
    let placed_path = fixture.dir.join(format!("{name}.binpb"));
    let out_path = fixture.dir.join(format!("{name}.problems"));
    std::fs::write(&placed_path, placed.encode_to_vec()).expect("write placed");
    let out = Command::new(runfile("CHECK_PLACED_ROWS"))
        .arg(format!("--placed={}", placed_path.display()))
        .arg(format!("--declarations={}", fixture.declarations.display()))
        .arg(format!("--circuit={}", fixture.circuit.display()))
        .arg(format!("--pdk-descriptor={}", fixture.pdk.display()))
        .arg(format!("--output={}", out_path.display()))
        .output()
        .expect("run check_placed_rows");
    assert!(
        !out.status.success(),
        "expected check_placed_rows to refuse {name}, but it exited 0"
    );
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn add_shape(placed: &mut Placed, layer: &str, rect: (i64, i64, i64, i64), net: &str) {
    let cell = placed.cell.get_or_insert_default();
    cell.shapes.push(Shape {
        layer: layer.to_string(),
        rect: MessageField::some(Rect {
            x0: rect.0,
            y0: rect.1,
            x1: rect.2,
            y1: rect.3,
            ..Default::default()
        }),
        net: net.to_string(),
        ..Default::default()
    });
}

#[test]
fn clean_placement_has_no_problems_and_each_check_bites_when_seeded() {
    let fixture = build_fixture("checks", RINGED_DUMMY_DIAGRAM, nmos_package());
    assert_eq!(
        check_problems(&fixture, &fixture.placed, "clean"),
        Vec::<String>::new()
    );

    // 1. Off-grid shape.
    let mut off_grid = fixture.placed.clone();
    add_shape(&mut off_grid, "m2", (1, 0, 500, 500), "d");
    assert_eq!(
        check_problems(&fixture, &off_grid, "off_grid"),
        vec!["off the 5 nm grid: m2 (0.001, 0)-(0.5, 0.5) um (d)".to_string()],
    );

    // 2. Missing dummy gate: remove every poly shape overlapping the leftmost
    //    channel (the left dummy finger).
    let mut undummied = fixture.placed.clone();
    let leftmost_channel = undummied
        .cell
        .as_option()
        .unwrap()
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .filter_map(|s| s.rect.as_option())
        .min_by_key(|r| r.x0)
        .cloned()
        .expect("a channel shape");
    undummied.cell.get_or_insert_default().shapes.retain(|s| {
        if s.layer != "poly" {
            return true;
        }
        let Some(r) = s.rect.as_option() else {
            return true;
        };
        !(r.x0 < leftmost_channel.x1
            && leftmost_channel.x0 < r.x1
            && r.y0 < leftmost_channel.y1
            && leftmost_channel.y0 < r.y1)
    });
    assert_eq!(
        check_problems(&fixture, &undummied, "undummied"),
        vec![
            "rows[1], row(\"M1\", sd=\"up\", dummies=1, butted=True, name=\"nmos\"): at its left end, the finger at x = -1.34 um has its gate on nothing, not the bulk, vss"
                .to_string(),
        ],
    );

    // 3. Broken butted tap: remove the taps inside the transistor row's vertical
    //    band (leaving the guard ring's tap rails and columns intact).
    let mut unbutted = fixture.placed.clone();
    let row_active = unbutted
        .rows
        .as_option()
        .and_then(|r| r.placed_rows.get(1))
        .and_then(|r| r.active.as_option())
        .cloned()
        .expect("transistor row active box");
    let before_count = unbutted.cell.as_option().unwrap().shapes.len();
    unbutted.cell.get_or_insert_default().shapes.retain(|s| {
        if s.layer != "tap" {
            return true;
        }
        let Some(r) = s.rect.as_option() else {
            return true;
        };
        !(r.y0 >= row_active.y0 && r.y1 <= row_active.y1)
    });
    assert!(
        unbutted.cell.as_option().unwrap().shapes.len() < before_count,
        "expected to remove at least one butted tap shape"
    );
    assert_eq!(
        check_problems(&fixture, &unbutted, "unbutted"),
        vec![
            "rows[1], row(\"M1\", sd=\"up\", dummies=1, butted=True, name=\"nmos\"): at its left end, no tap butts its source on vss, its bulk, outside it, which the row states butted"
                .to_string(),
            "rows[1], row(\"M1\", sd=\"up\", dummies=1, butted=True, name=\"nmos\"): at its right end, no tap butts its source on vss, its bulk, outside it, which the row states butted"
                .to_string(),
        ],
    );

    // 4. Broken guard ring: remove a vertical ring column tap shape.
    let mut unringed = fixture.placed.clone();
    let ring_col_tap = unringed
        .rows
        .as_option()
        .and_then(|r| r.rings.first())
        .and_then(|g| g.left.as_option())
        .cloned()
        .expect("ring left column rect");
    unringed
        .cell
        .get_or_insert_default()
        .shapes
        .retain(|s| !(s.layer == "tap" && s.rect.as_option() == Some(&ring_col_tap)));
    assert_eq!(
        check_problems(&fixture, &unringed, "unringed"),
        vec![
            "guard ring 'top' on vss: its tap isn't closed around row 'nmos', whose diffusion from (-1.835, 1.5) to (1.835, 2.5) um reaches outside it"
                .to_string(),
        ],
    );

    // 5. Short between two different nets on m2.
    let mut shorted = fixture.placed.clone();
    add_shape(&mut shorted, "m2", (0, 0, 500, 500), "d");
    add_shape(&mut shorted, "m2", (200, 0, 700, 500), "g");
    assert_eq!(
        check_problems(&fixture, &shorted, "short"),
        vec![
            "d and g are shorted: m2 (0, 0)-(0.5, 0.5) um (d) touches m2 (0.2, 0)-(0.7, 0.5) um (g)"
                .to_string(),
        ],
    );

    // 6. Unlanded m1 below m1's least area (far from any contact), and
    //    edge- and corner-touching same-net m1 squares grouped by
    //    `geometry::regions`.
    let mut small_m1 = fixture.placed.clone();
    add_shape(&mut small_m1, "m1", (-10000, -10000, -9900, -9900), "d");
    assert_eq!(
        check_problems(&fixture, &small_m1, "small_m1"),
        vec![
            "m1 of d at (-10, -10)-(-9.9, -9.9) um is below m1's least area and is no contact's"
                .to_string(),
        ],
    );

    // Two 300 x 300 nm m1 squares (0.09 um^2 each < gf180mcuD's 0.1444 um^2
    // least area, 0.18 um^2 combined) touching along an edge join into one
    // piece via `geometry::regions`, while touching only at corner
    // (-9700, -9700) stays two separate small pieces (`Rect::touches` requires
    // edge contact, matching Python's old `_pieces`).
    let mut edge_touching = fixture.placed.clone();
    add_shape(
        &mut edge_touching,
        "m1",
        (-10000, -10000, -9700, -9700),
        "d",
    );
    add_shape(&mut edge_touching, "m1", (-9700, -10000, -9400, -9700), "d");
    assert_eq!(
        check_problems(&fixture, &edge_touching, "edge_touching"),
        Vec::<String>::new(),
    );

    let mut corner_touching = fixture.placed.clone();
    add_shape(
        &mut corner_touching,
        "m1",
        (-10000, -10000, -9700, -9700),
        "d",
    );
    add_shape(
        &mut corner_touching,
        "m1",
        (-9700, -9700, -9400, -9400),
        "d",
    );
    assert_eq!(
        check_problems(&fixture, &corner_touching, "corner_touching"),
        vec![
            "m1 of d at (-10, -10)-(-9.7, -9.7) um is below m1's least area and is no contact's"
                .to_string(),
            "m1 of d at (-9.7, -9.7)-(-9.4, -9.4) um is below m1's least area and is no contact's"
                .to_string(),
        ],
    );

    // 7. Broken sharing mark (`M1 / M2` joined across the break), and unknown
    //    placed row name refused before checking bands.
    let marked = build_fixture("marked", MARKED_DIAGRAM, marked_package());
    assert_eq!(
        check_problems(&marked, &marked.placed, "clean"),
        Vec::<String>::new()
    );
    let mut renamed = marked.placed.clone();
    let nmos_row = renamed
        .rows
        .get_or_insert_default()
        .rows
        .get_or_insert_default()
        .rows
        .iter_mut()
        .find(|r| r.name == "nmos")
        .expect("nmos placed row");
    nmos_row.name = "renamed_nmos".to_string();
    assert_eq!(
        check_refused(&marked, &renamed, "renamed"),
        (
            Some(1),
            "check_placed_rows: placed row 'renamed_nmos' has no declaration\n".to_string(),
        ),
    );

    let mut bridged = marked.placed.clone();
    let mut channels: Vec<Rect> = bridged
        .cell
        .as_option()
        .unwrap()
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .filter_map(|s| s.rect.as_option().cloned())
        .collect();
    channels.sort_by_key(|r| r.x0);
    assert_eq!(channels.len(), 4);
    add_shape(
        &mut bridged,
        "diff",
        (
            channels[1].x1,
            channels[1].y0,
            channels[2].x0,
            channels[1].y1,
        ),
        "vss",
    );
    assert_eq!(
        check_problems(&marked, &bridged, "bridged"),
        vec![
            "rows[1], row(\"M1 / M2\", sd=\"up\", name=\"nmos\"): between M1 and M2, marked \"/\" not to, they share their diffusion"
                .to_string(),
        ],
    );

    // 8. Multi-frame validation against declared frames: renaming a placed
    //    frame together with its rows' frame fields, naming an undeclared
    //    frame on a row, or moving a row to a different declared frame are all
    //    refused in whole words.
    let framed = build_fixture("framed", FRAMED_DIAGRAM, framed_package());
    assert_eq!(
        check_problems(&framed, &framed.placed, "clean"),
        Vec::<String>::new()
    );

    let mut renamed_frame = framed.placed.clone();
    {
        let native = renamed_frame
            .rows
            .get_or_insert_default()
            .rows
            .get_or_insert_default();
        let left_frame = native
            .frames
            .iter_mut()
            .find(|f| f.name == "left")
            .expect("left placed frame");
        left_frame.name = "bogus".to_string();
        for row in &mut native.rows {
            if row.frame == "left" {
                row.frame = "bogus".to_string();
            }
        }
    }
    assert_eq!(
        check_refused(&framed, &renamed_frame, "renamed_frame"),
        (
            Some(1),
            "check_placed_rows: placed frame 'bogus' has no declaration\n".to_string(),
        ),
    );

    let mut unknown_row_frame = framed.placed.clone();
    unknown_row_frame
        .rows
        .get_or_insert_default()
        .rows
        .get_or_insert_default()
        .rows
        .iter_mut()
        .find(|r| r.name == "n")
        .expect("n placed row")
        .frame = "bogus".to_string();
    assert_eq!(
        check_refused(&framed, &unknown_row_frame, "unknown_row_frame"),
        (
            Some(1),
            "check_placed_rows: placed row 'n' names unknown frame 'bogus'\n".to_string(),
        ),
    );

    let mut wrong_row_frame = framed.placed.clone();
    wrong_row_frame
        .rows
        .get_or_insert_default()
        .rows
        .get_or_insert_default()
        .rows
        .iter_mut()
        .find(|r| r.name == "n")
        .expect("n placed row")
        .frame = "right".to_string();
    assert_eq!(
        check_refused(&framed, &wrong_row_frame, "wrong_row_frame"),
        (
            Some(1),
            "check_placed_rows: placed row 'n' is in frame 'right', not declared frame 'left'\n"
                .to_string(),
        ),
    );
}

/// `fixture`'s declarations, edited by `edit`, written to a file of `name`'s
/// for the check to read.
fn declarations_edited(
    fixture: &PlacedFixture,
    name: &str,
    edit: impl FnOnce(&mut Declarations),
) -> PathBuf {
    let bytes = std::fs::read(&fixture.declarations).expect("read declarations");
    let mut declarations = Declarations::decode_from_slice(&bytes).expect("decode declarations");
    edit(&mut declarations);
    let path = fixture.dir.join(format!("{name}_declarations.binpb"));
    std::fs::write(&path, declarations.encode_to_vec()).expect("write declarations");
    path
}

/// The placed row `k`'s active box, of `placed`'s rows from the top down.
fn active(placed: &Placed, k: usize) -> Rect {
    placed
        .rows
        .as_option()
        .and_then(|r| r.placed_rows.get(k))
        .and_then(|r| r.active.as_option())
        .cloned()
        .expect("a placed row's active box")
}

/// The rows of techniques_test.py's `ButtedTest`: MS alone, and the
/// mirrored pair MA and MB, each butted, between taps on vss, turned up
/// (`single` "up", `pair` "down") or down.
fn butted_diagram(up: bool) -> String {
    let (single, pair) = if up { ("up", "down") } else { ("down", "up") };
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top, single, middle, pair, bottom),
                right_end(top, single, middle, pair, bottom),
            ],
            rows = [
                top := rail(net("vss")),
                single := row("MS", sd = "{single}", butted = True),
                middle := rail(net("vss")),
                pair := row("MA | MB", sd = "{pair}", butted = True),
                bottom := rail(net("vss")),
            ],
        ),
    ],
)
"#
    )
}

/// techniques_test.py's `_butted_block` on `pdk`, but for MD, which its
/// rows place nowhere: NMOS devices at the core's least length, MS of two
/// fingers 1 um wide, from y to vss, its sources on its body, and a
/// mirrored pair, MA and MB, of one finger each, their sources on vss.
fn butted_package(pdk: &str) -> Package {
    let (cell, length_nm) = match pdk {
        "gf180mcuD" => ("nfet_03v3", 280),
        _ => ("sky130_fd_pr__nfet_01v8", 150),
    };
    let device = |name: &str, d: &str, g: &str, fingers: i32| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: "vss".to_string(),
            b: "vss".to_string(),
            cell: cell.to_string(),
            device_class: "core".to_string(),
            polarity: EnumValue::from(Polarity::NMOS),
            finger_width_nm: 1000,
            length_nm,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let nets = ["y", "g", "a", "ga", "b", "gb", "vss"];
    let ports = (nets.iter())
        .map(|&name| Port {
            name: name.to_string(),
            direction: EnumValue::from(port::Direction::INOUT),
            role: EnumValue::from(if name == "vss" {
                port::Role::GROUND
            } else {
                port::Role::SIGNAL
            }),
            ..Default::default()
        })
        .collect();
    let module = Module {
        name: "butted".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports,
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.map(str::to_string).to_vec(),
            devices: vec![
                device("MS", "y", "g", 2),
                device("MA", "a", "ga", 1),
                device("MB", "b", "gb", 1),
            ],
            // `Symmetric(("MA", "MB"))` and `ParasiticSymmetry()`.
            intents: vec![
                Intent {
                    kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                        a: "MA".to_string(),
                        b: "MB".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Intent {
                    kind: Some(intent::Kind::MirrorParasitics(Box::new(MirrorParasitics {
                        capacitance: true,
                        resistance: true,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "butted".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

#[test]
fn each_outer_end_is_butted_on_the_bulk() {
    // The check that techniques_test.py's
    // `ButtedTest.test_each_outer_end_is_butted_on_the_bulk` made: on both PDKs, turned up or down, the butted rows draw no
    // problem.
    for pdk in PDKS {
        for up in [true, false] {
            let tag = format!("butted_{pdk}_{up}");
            let fixture = build_fixture_on(&tag, &butted_diagram(up), butted_package(pdk), pdk);
            let found = check_problems(&fixture, &fixture.placed, "clean");
            assert_eq!(found, Vec::<String>::new(), "{pdk} up={up}");
        }
    }
}

#[test]
fn the_butted_check_finds_a_stated_end_unbutted() {
    // The old techniques_test.py's
    // `ButtedTest.test_the_check_finds_a_stated_end_unbutted`, on gf180mcuD:
    // the butted rows' shapes without their butted taps, against their
    // declarations; the rows' declarations without `butted`, against the
    // shapes with them; a butted tap moved from outside the left end
    // region's outer edge to its inner edge, the outer one left without one;
    // and a butted tap moved to another net.
    let fixture = build_fixture("butted", &butted_diagram(true), butted_package("gf180mcuD"));
    let rails = ["top", "middle", "bottom"].map(|name| active_of(&fixture.placed, name));
    let shapes = &fixture.placed.cell.as_option().expect("the cell").shapes;
    let rect = |s: &Shape| s.rect.as_option().cloned().expect("a rectangle");
    let inside = |r: &Rect, extent: &Rect| {
        extent.x0 <= r.x0 && r.x1 <= extent.x1 && extent.y0 <= r.y0 && r.y1 <= extent.y1
    };
    let butted: Vec<usize> = (0..shapes.len())
        .filter(|&k| shapes[k].layer == "tap")
        .filter(|&k| !rails.iter().any(|a| inside(&rect(&shapes[k]), a)))
        .collect();
    let mut without = fixture.placed.clone();
    let cell = without.cell.get_or_insert_default();
    cell.shapes = (cell.shapes.iter().enumerate())
        .filter(|(k, _)| !butted.contains(k))
        .map(|(_, s)| s.clone())
        .collect();
    let found = check_problems(&fixture, &without, "without");
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found.iter().all(|f| f.contains("no tap butts its source")),
        "{found:?}"
    );

    let unstated = declarations_edited(&fixture, "unstated", |declarations| {
        for frame in &mut declarations.frames {
            for row in &mut frame.rows {
                if let Some(declared_row::Row::Transistors(t)) = &mut row.row {
                    t.butted = MessageField::some(Value {
                        value: Some(value::Value::Bool(false)),
                        ..Default::default()
                    });
                }
            }
        }
    });
    let found = check_problems_declared(&fixture, &fixture.placed, &unstated, "unstated");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().all(|f| f.contains("doesn't state butted")),
        "{found:?}"
    );

    let row = active_of(&fixture.placed, "single");
    let left = (shapes.iter())
        .filter(|s| s.layer == "diff" && !s.net.is_empty() && inside(&rect(s), &row))
        .map(rect)
        .min_by_key(|r| r.x0)
        .expect("the row's left end region");
    let tap = *(butted.iter())
        .find(|&&k| rect(&shapes[k]).x1 == left.x0 && rect(&shapes[k]).y0 == left.y0)
        .expect("the butted tap at the left end");
    let mut inward = fixture.placed.clone();
    {
        let shape = &mut inward.cell.get_or_insert_default().shapes[tap];
        let r = rect(shape);
        shape.rect = MessageField::some(Rect {
            x0: left.x1,
            x1: left.x1 + (r.x1 - r.x0),
            ..r
        });
    }
    let found = check_problems(&fixture, &inward, "inward");
    assert!(
        found
            .iter()
            .any(|f| f.contains("at its left end, no tap butts")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|f| f.contains("where the rows butt none")),
        "{found:?}"
    );
    let mut moved = fixture.placed.clone();
    moved.cell.get_or_insert_default().shapes[butted[0]].net = "s".to_string();
    let found = check_problems(&fixture, &moved, "moved");
    assert!(
        found.iter().any(|f| f.contains("a tap on s butts")),
        "{found:?}"
    );
}

/// The guard rings' check's problems among `found`.
fn rings_problems(found: Vec<String>) -> Vec<String> {
    found
        .into_iter()
        .filter(|f| f.starts_with("guard ring "))
        .collect()
}

/// The tap shape of `placed` whose rectangle is `column`, by its place.
fn column_tap(placed: &Placed, column: &Rect) -> usize {
    placed
        .cell
        .as_option()
        .expect("the cell")
        .shapes
        .iter()
        .position(|s| s.layer == "tap" && s.rect.as_option() == Some(column))
        .expect("the column's tap")
}

/// The rows of techniques_test.py's `RingsTest`: a ring of a well's taps,
/// `top`, around a PMOS row, above a ring of the substrate's, `substrate`,
/// around an NMOS row, turned up (`p` "up", `n` "down") or down.
fn rings_diagram(up: bool) -> String {
    let (p, n) = if up { ("up", "down") } else { ("down", "up") };
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top, p, well, substrate, n, bottom),
                right_end(top, p, well, substrate, n, bottom),
            ],
            rows = [
                top := rail(net("vdd")),
                p := row("MP", sd = "{p}"),
                well := rail(net("vdd"), ring = top),
                substrate := rail(net("vss")),
                n := row("MN", sd = "{n}"),
                bottom := rail(net("vss"), ring = substrate),
            ],
        ),
    ],
)
"#
    )
}

/// techniques_test.py's `_ringed_devices` on `pdk`: an NMOS, MN, from y to
/// vss, and a PMOS, MP, from y to vdd, each of two fingers 1 um wide at the
/// core's least length, gated by a.
fn ringed_package(pdk: &str) -> Package {
    let (nfet, pfet, length_nm) = match pdk {
        "gf180mcuD" => ("nfet_03v3", "pfet_03v3", 280),
        _ => ("sky130_fd_pr__nfet_01v8", "sky130_fd_pr__pfet_01v8", 150),
    };
    let mosfet = |cell: &str, polarity: Polarity, rail: &str| Mosfet {
        d: "y".to_string(),
        g: "a".to_string(),
        s: rail.to_string(),
        b: rail.to_string(),
        cell: cell.to_string(),
        device_class: "core".to_string(),
        polarity: EnumValue::from(polarity),
        finger_width_nm: 1000,
        length_nm,
        fingers: 2,
        multiplier: 1,
        ..Default::default()
    };
    let port_io = |name: &str, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INOUT),
        role: EnumValue::from(role),
        ..Default::default()
    };
    let device = |name: &str, mosfet: Mosfet| Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(mosfet))),
        ..Default::default()
    };
    let module = Module {
        name: "ringed".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            port_io("y", port::Role::SIGNAL),
            port_io("a", port::Role::SIGNAL),
            port_io("vdd", port::Role::SUPPLY),
            port_io("vss", port::Role::GROUND),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: ["y", "a", "vdd", "vss"].map(str::to_string).to_vec(),
            devices: vec![
                device("MN", mosfet(nfet, Polarity::NMOS, "vss")),
                device("MP", mosfet(pfet, Polarity::PMOS, "vdd")),
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Package {
        top: "ringed".to_string(),
        modules: vec![module],
        ..Default::default()
    }
}

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The cut layers of both PDKs' up to m2, whose cuts under a taken m1 go
/// with it (`Tech.is_cut`'s).
const CUTS: [&str; 4] = ["contact", "mcon", "via1", "via2"];

/// The placed row `name`'s active box.
fn active_of(placed: &Placed, name: &str) -> Rect {
    let rows = placed.rows.as_option().expect("the rows");
    let k = (rows.rows.as_option().expect("the native rows").rows.iter())
        .position(|r| r.name == name)
        .unwrap_or_else(|| panic!("no row {name}"));
    active(placed, k)
}

/// The left column of `placed`'s ring `name`.
fn left_column(placed: &Placed, name: &str) -> Rect {
    let rows = placed.rows.as_option().expect("the rows");
    let ring = (rows.rings.iter())
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no ring {name}"));
    ring.left.as_option().cloned().expect("its left column")
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}

/// A ring's name, net, kind, top and bottom tap rows, and its rows.
type RingRecord<'a> = (&'a str, &'a str, &'a str, &'a str, &'a str, Vec<&'a str>);

#[test]
fn each_guard_ring_is_closed_around_its_rows() {
    // The check that techniques_test.py's
    // `RingsTest.test_each_ring_is_closed_around_its_rows` made: on both
    // PDKs, turned up or down, the two rings draw no problem, each its net,
    // kind, tap rows and rows.
    for pdk in PDKS {
        for up in [true, false] {
            let tag = format!("closed_{pdk}_{up}");
            let fixture = build_fixture_on(&tag, &rings_diagram(up), ringed_package(pdk), pdk);
            let rows = fixture.placed.rows.as_option().expect("the rows");
            let rings: Vec<RingRecord> = (rows.rings.iter())
                .map(|r| {
                    let rows = r.rows.iter().map(String::as_str).collect();
                    (&*r.name, &*r.net, &*r.kind, &*r.top, &*r.bottom, rows)
                })
                .collect();
            assert_eq!(
                rings,
                [
                    ("top", "vdd", "ntap", "top", "well", vec!["p"]),
                    ("substrate", "vss", "ptap", "substrate", "bottom", vec!["n"]),
                ],
                "{pdk} up={up}"
            );
            let found = check_problems(&fixture, &fixture.placed, "clean");
            assert_eq!(found, Vec::<String>::new(), "{pdk} up={up}");
        }
    }
}

#[test]
fn a_guard_ring_opened_falls_short() {
    // The old `RingsTest.test_a_ring_opened_falls_short`: on both PDKs, the
    // substrate's ring's left column taken out, or stopped 5 nm short of
    // its top tap row, a corner's gap, opens it around its row: the ring
    // check's one problem (the rows' other checks, which leave out the
    // columns that the ring's record names, find a column drawn short in the
    // rows' bands).
    for pdk in PDKS {
        let fixture = build_fixture_on(
            &format!("opened_{pdk}"),
            &rings_diagram(true),
            ringed_package(pdk),
            pdk,
        );
        let left = left_column(&fixture.placed, "substrate");
        let k = column_tap(&fixture.placed, &left);
        let mut taken = fixture.placed.clone();
        taken.cell.get_or_insert_default().shapes.remove(k);
        let found = rings_problems(check_problems(&fixture, &taken, "taken"));
        assert_eq!(found.len(), 1, "{pdk}: {found:?}");
        assert!(
            found[0].contains("guard ring 'substrate' on vss"),
            "{pdk}: {found:?}"
        );
        assert!(
            found[0].contains("isn't closed around row 'n'"),
            "{pdk}: {found:?}"
        );
        let top = active_of(&fixture.placed, "substrate");
        let mut short = fixture.placed.clone();
        short.cell.get_or_insert_default().shapes[k].rect = MessageField::some(Rect {
            y1: top.y0 - 5,
            ..left.clone()
        });
        let found = rings_problems(check_problems(&fixture, &short, "short"));
        assert_eq!(found.len(), 1, "{pdk}: {found:?}");
        assert!(
            found[0].contains("isn't closed around row 'n'"),
            "{pdk}: {found:?}"
        );
    }
}

#[test]
fn a_guard_ring_whose_metal_is_broken_falls_short() {
    // The old `RingsTest.test_a_ring_whose_metal_is_broken_falls_short`: on both
    // PDKs, the substrate's ring's left column's m1 beside its row taken
    // out, or a gap cut in it from 0.3 to 0.1 um below the ring's top tap
    // row, with the cuts under what is taken: its tap closed and its metal
    // connected around the rest of the ring, its m1 alone falls short.
    for pdk in PDKS {
        let fixture = build_fixture_on(
            &format!("broken_{pdk}"),
            &rings_diagram(true),
            ringed_package(pdk),
            pdk,
        );
        let left = left_column(&fixture.placed, "substrate");
        let row = active_of(&fixture.placed, "n");
        let shapes = &fixture.placed.cell.as_option().expect("the cell").shapes;
        let beside: Vec<usize> = (0..shapes.len())
            .filter(|&k| shapes[k].layer == "m1")
            .filter(|&k| {
                let r = shapes[k].rect.as_option().expect("a rectangle");
                r.x0 < left.x1 && left.x0 < r.x1 && r.y0 < row.y1 && row.y0 < r.y1
            })
            .collect();
        assert_eq!(beside.len(), 1, "{pdk}: the column's m1 beside the row");
        let beside = beside[0];
        let rect = shapes[beside]
            .rect
            .as_option()
            .cloned()
            .expect("a rectangle");
        let below_top = active_of(&fixture.placed, "substrate").y0;
        let gap = Rect {
            y0: below_top - 300,
            y1: below_top - 100,
            ..rect.clone()
        };
        for gone in [rect.clone(), gap] {
            let mut broken = fixture.placed.clone();
            let cell = broken.cell.get_or_insert_default();
            let mut kept = Vec::new();
            for (k, shape) in cell.shapes.iter().enumerate() {
                let r = shape.rect.as_option().expect("a rectangle");
                if k == beside {
                    if gone != rect {
                        for (y0, y1) in [(r.y0, gone.y0), (gone.y1, r.y1)] {
                            let mut piece = shape.clone();
                            piece.rect = MessageField::some(Rect {
                                y0,
                                y1,
                                ..r.clone()
                            });
                            kept.push(piece);
                        }
                    }
                } else if !(CUTS.contains(&shape.layer.as_str()) && overlaps(r, &gone)) {
                    kept.push(shape.clone());
                }
            }
            cell.shapes = kept;
            let found = rings_problems(check_problems(&fixture, &broken, "broken"));
            assert_eq!(found.len(), 1, "{pdk} {gone:?}: {found:?}");
            assert!(
                found[0].contains("its m1 isn't closed around row 'n'"),
                "{pdk} {gone:?}: {found:?}"
            );
        }
    }
}

#[test]
fn a_guard_ring_of_the_wrong_type_falls_short() {
    // The old `RingsTest.test_a_ring_of_the_wrong_type_falls_short`: on both PDKs,
    // the other implant over a ring's left column, or an n-well over the
    // substrate's ring's, 0.1 um past it on each side and 0.2 um tall at its
    // middle, between the tap rows that it joins at its corners, makes its
    // tap of another type, which leaves the ring open of the right one. The
    // middle is on the 5 nm grid, which the check of the grid reads.
    for pdk in PDKS {
        let fixture = build_fixture_on(
            &format!("wrong_{pdk}"),
            &rings_diagram(true),
            ringed_package(pdk),
            pdk,
        );
        for (ring, layer) in [
            ("substrate", "nplus"),
            ("top", "pplus"),
            ("substrate", "nwell"),
        ] {
            let column = left_column(&fixture.placed, ring);
            let middle = (column.y0 + column.y1) / 2;
            let middle = middle - middle.rem_euclid(5);
            let mut over = fixture.placed.clone();
            add_shape(
                &mut over,
                layer,
                (column.x0 - 100, middle - 100, column.x1 + 100, middle + 100),
                "",
            );
            let found = check_problems(&fixture, &over, &format!("over_{ring}_{layer}"));
            assert_eq!(found.len(), 2, "{pdk} {layer}: {found:?}");
            assert!(found[0].contains("1 of its"), "{pdk} {layer}: {found:?}");
            assert!(
                found[1].contains("isn't closed around row"),
                "{pdk} {layer}: {found:?}"
            );
        }
    }
}
