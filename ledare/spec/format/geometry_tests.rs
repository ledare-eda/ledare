// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for geometry fixtures in `.bench` files: parsing, canonical
//! printing, refusal of legacy ASCII `drawing`, checker connectivity,
//! `fixture_scene`, `fixture_places`, `shift_bench`, and
//! `strip_fixture_geometry`.

use buffa::EnumValue;
use circuit_rust_proto::ledare::{Module, Package, Port, module, port};

use crate::{
    Axis, File, Schema, check_bench, fixture_places, fixture_scene, format, print_bench,
    read_bench, resolve_geometry_fixture, shift_bench, strip_fixture_geometry,
};

const GEOM_BENCH: &str = r#"buffer = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),
        "CL": capacitor(r().load, at = (28, 14)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("CL.a")]),
    ],
    labels = [
        label(net("out"), at = (28, 10), side = "right"),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("CL.b")),
    ],
)

bench(
    measurements = {},
)
"#;

fn buffer_package() -> Package {
    let mk_port = |name: &str, dir: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    };
    Package {
        top: "buffer_a1b2c3d4e5f6".to_string(),
        modules: vec![Module {
            name: "buffer_a1b2c3d4e5f6".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                mk_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                mk_port("out", port::Direction::OUTPUT, port::Role::SIGNAL),
                mk_port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                mk_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn render_errors(text: &str, errors: Vec<crate::Diagnostic>) -> Vec<String> {
    errors
        .into_iter()
        .map(|d| d.render("bench", text))
        .collect()
}

#[test]
fn geometry_fixture_reads_prints_canonically_and_round_trips() {
    let bench = read_bench(GEOM_BENCH).expect("geometry bench reads");
    assert_eq!(bench.fixtures.len(), 1);
    assert_eq!(print_bench(&bench), GEOM_BENCH);
    assert_eq!(format(GEOM_BENCH, File::Bench), Ok(GEOM_BENCH.to_string()));

    // Untidy keyword ordering, flip, turn, point label with side, and docs all
    // normalize canonically.
    let untidy = r#"f = fixture(
    labels = [label(net("out"), at = (28, 10), side = "right", doc = "Output node."), label(net("vss"), at = term("VDD.n"))],
    wires = [wire(net("out"), [port("DUT.out"), (28, 10), term("CL.a")], doc = "Output wire.")],
    elements = {
        "DUT": dut(turn = 180, flip = True, at = (16, 10), doc = "Device."),
        "VDD": vsource(q("1 V"), at = (0, 0), ac = q("1 V")),
        "CL": capacitor(q("1 pF"), turn = 90, at = (28, 14)),
    },
    ground = net("vss"),
    parameters = [level := parameter("V")],
)
bench(measurements = {})
"#;
    let formatted = format(untidy, File::Bench).expect("untidy geometry bench formats");
    assert_eq!(format(&formatted, File::Bench), Ok(formatted.clone()));
    assert!(
        formatted
            .contains("\"DUT\": dut(at = (16, 10), flip = True, turn = 180, doc = \"Device.\"),")
    );
    assert!(formatted.contains("\"VDD\": vsource(q(\"1 V\"), ac = q(\"1 V\"), at = (0, 0)),"));
    assert!(formatted.contains("\"CL\": capacitor(q(\"1 pF\"), at = (28, 14), turn = 90),"));
    // Fixture keyword order: parameters, ground, elements, wires, labels.
    let p_pos = formatted.find("parameters =").unwrap();
    let g_pos = formatted.find("ground =").unwrap();
    let e_pos = formatted.find("elements =").unwrap();
    let w_pos = formatted.find("wires =").unwrap();
    let l_pos = formatted.find("labels =").unwrap();
    assert!(p_pos < g_pos && g_pos < e_pos && e_pos < w_pos && w_pos < l_pos);
    // Explicit placement defaults (`flip = False`, `turn = 0`) are accepted on
    // geometry elements and omitted by canonical formatting.
    let explicit_defaults = r#"f = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 10), flip = False, turn = 0),
    },
)
bench(measurements = {})
"#;
    let formatted_defaults =
        format(explicit_defaults, File::Bench).expect("explicit defaults format");
    assert!(
        formatted_defaults.contains("\"DUT\": dut(at = (16, 10)),"),
        "{formatted_defaults}"
    );
    assert!(
        !formatted_defaults.contains("flip ="),
        "{formatted_defaults}"
    );
    assert!(
        !formatted_defaults.contains("turn ="),
        "{formatted_defaults}"
    );
}

#[test]
fn legacy_drawing_and_invalid_geometry_syntax_are_refused() {
    // Legacy `drawing = ...` on a geometry fixture is refused as an unknown keyword of `fixture`.
    let legacy_drawing = GEOM_BENCH.replacen(
        "    ground = net(\"vss\"),\n",
        "    drawing = \"\",\n    ground = net(\"vss\"),\n",
        1,
    );
    let errs = render_errors(&legacy_drawing, read_bench(&legacy_drawing).unwrap_err());
    assert!(
        errs.iter()
            .any(|e| e.contains("fixture has no keyword drawing")
                && e.contains("parameters, ground, elements, wires and labels")),
        "{errs:?}"
    );

    // Empty fixture (no elements).
    let empty = r#"f = fixture(ground = net("vss"), elements = {})
bench(measurements = {})
"#;
    let errs = render_errors(empty, read_bench(empty).unwrap_err());
    assert!(
        errs.iter()
            .any(|e| e.contains("needs elements with at = (x, y)")),
        "{errs:?}"
    );

    // Missing `at` on one element in geometry fixture.
    let missing_at = r#"f = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (10, 10)),
        "VDD": vsource(q("1 V")),
    },
)
bench(measurements = {})
"#;
    let errs = render_errors(missing_at, read_bench(missing_at).unwrap_err());
    assert!(
        errs.iter().any(|e| e.contains("VDD needs at = (x, y)")),
        "{errs:?}"
    );

    // Refused list coordinates, invalid flip/turn, negative coords, placement on inner dut().
    for (bad, needle) in [
        (r#"dut(at = [4, 4])"#, "not a list"),
        (r#"dut(at = (4, 4), flip = 1)"#, "flip is True or False"),
        (
            r#"dut(at = (4, 4), turn = 45)"#,
            "turn is 0, 90, 180 or 270",
        ),
        (r#"dut(at = (-1, 4))"#, "must be non-negative"),
        (
            r#"driver(dut(at = (4, 4)), at = (10, 10))"#,
            "dut has no keyword at",
        ),
    ] {
        let src = format!(
            "f = fixture(ground = net(\"vss\"), elements = {{\"X\": {bad}}})\nbench(measurements = {{}})\n"
        );
        let errs = render_errors(&src, read_bench(&src).unwrap_err());
        assert!(
            errs.iter().any(|e| e.contains(needle)),
            "expected {needle:?} for `{bad}`, got {errs:?}"
        );
    }

    // Refused: a port of no part, as a fixture has none of its own, `when` on wire/label, invalid side.
    for (bad_extra, needle) in [
        (
            r#"wires = [wire(net("a"), [port("a"), port("DUT.a")])],"#,
            "`port(\"a\")` is a port of the block",
        ),
        (
            r#"wires = [wire(net("a"), [pin("DUT.a"), x(4)])],"#,
            "a pin is none: a device has terminals and a block has ports, so write `term(\"DUT.a\")` or `port(\"DUT.a\")`",
        ),
        (
            r#"wires = [wire(net("a"), [port("DUT.a"), x(4)], when = x)],"#,
            "takes no when",
        ),
        (
            r#"labels = [label(net("a"), at = port("DUT.a"), when = x)],"#,
            "takes no when",
        ),
        (
            r#"labels = [label(net("a"), at = (4, 4), side = "up")],"#,
            "\"top\", \"bottom\", \"left\" or \"right\"",
        ),
    ] {
        let src = format!(
            "f = fixture(ground = net(\"vss\"), elements = {{\"DUT\": dut(at = (10, 10))}}, {bad_extra})\nbench(measurements = {{}})\n"
        );
        let errs = render_errors(&src, read_bench(&src).unwrap_err());
        assert!(
            errs.iter().any(|e| e.contains(needle)),
            "expected {needle:?} for `{bad_extra}`, got {errs:?}"
        );
    }
}

fn connection_net<'a>(
    connection_nets: &'a [(String, Vec<(String, String)>)],
    part: &str,
    connection: &str,
) -> Option<&'a str> {
    connection_nets
        .iter()
        .find(|(p, _)| p == part)
        .and_then(|(_, connections)| connections.iter().find(|(k, _)| k == connection))
        .map(|(_, net)| net.as_str())
}

#[test]
fn geometry_fixture_builds_scene_places_and_shifts() {
    let bench = read_bench(GEOM_BENCH).expect("reads");
    let pkg = buffer_package();
    let resolved = fixture_scene(&bench.fixtures[0], "test.bench", &pkg, None)
        .expect("scene resolves cleanly");
    assert_eq!(resolved.scene.module, "buffer");
    assert_eq!(resolved.scene.parts.len(), 4);
    assert_eq!(resolved.scene.wires.len(), 2);
    assert_eq!(resolved.scene.labels.len(), 7);
    assert_eq!(
        connection_net(&resolved.pin_nets, "DUT", "inp"),
        Some("inp")
    );
    assert_eq!(connection_net(&resolved.pin_nets, "CL", "a"), Some("out"));

    let report = fixture_places(&bench.fixtures[0], &pkg, None).expect("places");
    assert!(report.contains("fixture buffer (ground vss)"), "{report}");
    assert!(report.contains("DUT (instance buffer)"), "{report}");
    assert!(report.contains("wire inp:"), "{report}");
    assert!(report.contains("wire out:"), "{report}");

    // Shift x >= 16 by +4: DUT moves from (16, 10) to (20, 10), CL from (28, 14)
    // to (32, 14), label point (28, 10) to (32, 10), while VDD/VIN at x = 6 stay put.
    let shifted = shift_bench(GEOM_BENCH, Some("buffer"), Axis::X, 16, 4).expect("shifts");
    assert!(shifted.contains("\"DUT\": dut(at = (20, 10))"), "{shifted}");
    assert!(
        shifted.contains("\"CL\": capacitor(r().load, at = (32, 14))"),
        "{shifted}"
    );
    assert!(shifted.contains("at = (32, 10)"), "{shifted}");
    assert!(
        shifted.contains("\"VDD\": vsource(condition().vdd, at = (6, 4))"),
        "{shifted}"
    );
    let shifted_bench = read_bench(&shifted).expect("shifted reads");
    fixture_scene(&shifted_bench.fixtures[0], "test.bench", &pkg, None)
        .expect("shifted scene still resolves cleanly");
}

#[test]
fn strip_fixture_geometry_is_invariant_to_layout_edits() {
    let mut a = read_bench(GEOM_BENCH).expect("reads");
    let moved = GEOM_BENCH
        .replace("(16, 10)", "(24, 20)")
        .replace("at = (6, 4)", "at = (4, 8), flip = True, turn = 180")
        .replace("y(10)", "y(18)");
    let mut b = read_bench(&moved).expect("moved reads");
    strip_fixture_geometry(&mut a.fixtures[0]).expect("strip a");
    strip_fixture_geometry(&mut b.fixtures[0]).expect("strip b");
    assert_eq!(print_bench(&a), print_bench(&b));
}

#[test]
fn checker_validates_geometry_connectivity_and_spice_ground() {
    let descriptors = {
        let runfiles = runfiles::Runfiles::create().expect("runfiles");
        let path = std::env::var("FORMAT_TEST_DESCRIPTORS").expect("descriptors");
        let file = runfiles.rlocation(&path).expect("rlocation");
        buffa::Message::decode_from_slice(&std::fs::read(file).expect("read")).expect("decode")
    };
    let ports: Vec<String> = ["inp", "out", "vdd", "vss"].map(String::from).to_vec();
    let schema = Schema::new(
        descriptors,
        "ledare.format_test.TestParameters",
        "ledare.format_test.TestRequirements",
        "ledare.Condition",
        vec![],
        &ports,
    )
    .expect("schema");

    // Valid geometry fixture passes check_bench.
    let bench = read_bench(GEOM_BENCH).expect("reads");
    assert_eq!(check_bench(&bench, &schema), Vec::new());

    // The block under test has ports, and a device has terminals.
    for (old, new, why) in [
        (
            "port(\"DUT.inp\")",
            "term(\"DUT.inp\")",
            "`term(\"DUT.inp\")`: DUT is a block, whose connections are ports: write \
             `port(\"DUT.inp\")`",
        ),
        (
            "term(\"CL.a\")",
            "port(\"CL.a\")",
            "`port(\"CL.a\")`: CL is a device, whose connections are terminals: write \
             `term(\"CL.a\")`",
        ),
    ] {
        let text = GEOM_BENCH.replacen(old, new, 1);
        assert_ne!(text, GEOM_BENCH, "{old}");
        let bench = read_bench(&text).expect("reads");
        let errs = render_errors(&text, check_bench(&bench, &schema));
        assert!(errs.iter().any(|e| e.contains(why)), "{errs:?}");
    }

    // SPICE reserved ground net `"gnd"` refused when fixture ground is `"vss"`.
    let gnd_clash = GEOM_BENCH.replace("\"out\"", "\"gnd\"");
    let bench = read_bench(&gnd_clash).expect("reads");
    let errs = render_errors(&gnd_clash, check_bench(&bench, &schema));
    assert!(
        errs.iter()
            .any(|e| e.contains("which SPICE reads as ground")),
        "{errs:?}"
    );

    // `side` on a ground label is refused by checker.
    let bad_side = GEOM_BENCH.replace(
        "label(net(\"vss\"), at = term(\"CL.b\")),",
        "label(net(\"vss\"), at = term(\"CL.b\"), side = \"right\"),",
    );
    let bench = read_bench(&bad_side).expect("reads");
    let errs = render_errors(&bad_side, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("takes no `side`")),
        "{errs:?}"
    );

    // Floating wire is refused by check_bench, resolve_geometry_fixture,
    // strip_fixture_geometry, and fixture_scene.
    let floating_wire = GEOM_BENCH.replace(
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),",
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),\n        wire(net(\"spare\"), [(0, 22), (4, 22)]),",
    );
    let mut bench = read_bench(&floating_wire).expect("reads");
    let errs = render_errors(&floating_wire, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("joining no element")),
        "{errs:?}"
    );
    let errs = render_errors(
        &floating_wire,
        resolve_geometry_fixture(&bench.fixtures[0], &ports, &|_| None, true).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("joining no element")),
        "{errs:?}"
    );
    let errs = render_errors(
        &floating_wire,
        strip_fixture_geometry(&mut bench.fixtures[0]).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("joining no element")),
        "{errs:?}"
    );

    // Closed loop of floating wires (no loose ends) is also refused by fixture_scene.
    let floating_loop = GEOM_BENCH.replace(
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),",
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),\n        wire(net(\"spare\"), [(0, 24), (2, 24)]),\n        wire(net(\"spare\"), [(2, 24), (2, 26)]),\n        wire(net(\"spare\"), [(2, 26), (0, 26)]),\n        wire(net(\"spare\"), [(0, 26), (0, 24)]),",
    );
    let bench = read_bench(&floating_loop).expect("reads");
    let pkg = buffer_package();
    let errs = render_errors(
        &floating_loop,
        fixture_scene(&bench.fixtures[0], "loop.bench", &pkg, None).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("joining no element")),
        "{errs:?}"
    );

    // Wire-only `"gnd"` (no connections attached) cannot bypass the reserved SPICE ground check.
    let wire_only_gnd = GEOM_BENCH.replace(
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),",
        "wire(net(\"out\"), [port(\"DUT.out\"), term(\"CL.a\")]),\n        wire(net(\"gnd\"), [(0, 22), (4, 22)]),",
    );
    let bench = read_bench(&wire_only_gnd).expect("reads");
    let errs = render_errors(&wire_only_gnd, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("joining no element")),
        "{errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("which SPICE reads as ground")),
        "{errs:?}"
    );

    // Case-only net collision (`vdd` vs `VDD`) is refused at the conflicting label/wire.
    let case_clash = GEOM_BENCH.replace(
        "label(net(\"vdd\"), at = port(\"DUT.vdd\")),",
        "label(net(\"VDD\"), at = port(\"DUT.vdd\")),",
    );
    let mut bench = read_bench(&case_clash).expect("reads");
    let errs = render_errors(&case_clash, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("differ only in case")),
        "{errs:?}"
    );
    let errs = render_errors(
        &case_clash,
        fixture_scene(&bench.fixtures[0], "clash.bench", &pkg, None).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("differ only in case")),
        "{errs:?}"
    );
    let errs = render_errors(
        &case_clash,
        strip_fixture_geometry(&mut bench.fixtures[0]).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("differ only in case")),
        "{errs:?}"
    );
}

#[test]
fn label_side_none_reads_validates_and_formats_as_omitted_default() {
    let bench_text = r#"op = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (18, 12)),
        "VDD": vsource(q("1.8 V"), at = (4, 6)),
        "VIN": vsource(q("0.9 V"), at = (4, 18)),
        "CL": capacitor(q("10 fF"), at = (32, 18)),
    },
    wires = [
        wire(net("inp"), [term("VIN.p"), port("DUT.inp")]),
        wire(net("out"), [port("DUT.out"), term("CL.a")]),
    ],
    labels = [
        label(net("out"), at = (32, 12), side = None),
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = term("VDD.n"), side = None),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("vss"), at = term("CL.b")),
    ],
)

bench(measurements = {})
"#;
    let bench = read_bench(bench_text).expect("side = None reads cleanly");
    let pkg = buffer_package();
    fixture_scene(&bench.fixtures[0], "side_none.bench", &pkg, None)
        .expect("side = None on non-ground and ground labels validates cleanly");

    let formatted = print_bench(&bench);
    assert!(
        formatted.contains("label(net(\"out\"), at = (32, 12)),"),
        "expected canonical format to omit default side = None:\n{formatted}"
    );
    assert!(
        formatted.contains("label(net(\"vss\"), at = term(\"VDD.n\")),"),
        "expected canonical format to omit ground side = None:\n{formatted}"
    );
    assert!(
        !formatted.contains("side = None"),
        "formatted output must omit default side = None:\n{formatted}"
    );
}

/// A two-input gate whose `b` is of `b_direction`, `a`, `y`, `vdd` and
/// `vss` a gate's.
fn nand_package(b_direction: port::Direction) -> Package {
    gate_package("b", b_direction, port::Role::SIGNAL)
}

/// A gate of inputs `a` and `second`, of `direction` and `role`, and `y`,
/// `vdd` and `vss` a gate's.
fn gate_package(second: &str, direction: port::Direction, role: port::Role) -> Package {
    let mk_port = |name: &str, dir: port::Direction, role: port::Role| Port {
        name: name.to_string(),
        direction: EnumValue::from(dir),
        role: EnumValue::from(role),
        ..Default::default()
    };
    Package {
        top: "nand2_a1b2c3d4e5f6".to_string(),
        modules: vec![Module {
            name: "nand2_a1b2c3d4e5f6".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                mk_port("a", port::Direction::INPUT, port::Role::SIGNAL),
                mk_port(second, direction, role),
                mk_port("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                mk_port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                mk_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_drivers_mark_stands_off_the_row_of_each_inputs_name() {
    // The triangle's 4× stands on its middle row, where an odd count of
    // named inputs puts one: it steps below that name, a step from each
    // name as two inputs' names stand from it, and stays put otherwise.
    for count in 1..=5 {
        let inputs: Vec<String> = ["a", "b", "cin", "d", "en"][..count]
            .iter()
            .map(|input| (*input).to_string())
            .collect();
        let symbol = crate::driver_symbol(&inputs).expect("a symbol");
        let marks: Vec<f64> = symbol
            .texts
            .iter()
            .filter(|text| text.text == "4×")
            .map(|text| text.y)
            .collect();
        let [mark] = marks[..] else {
            panic!("one mark of {count} inputs: {marks:?}");
        };
        let expected = if count > 1 && count % 2 == 1 {
            1.0
        } else {
            0.0
        };
        assert_eq!(mark, expected, "{count} inputs");
        for pin in symbol.pins.iter().filter(|pin| pin.has_label) {
            let row = pin.label_at.as_option().expect("a named pin's place").y;
            assert!(
                (row - mark).abs() >= 1.0,
                "{count} inputs: {}'s name at {row} and the mark at {mark}",
                pin.name
            );
        }
    }
}

#[test]
fn a_picture_draws_a_driver_of_its_gates_inputs_and_refuses_what_the_checker_refuses() {
    // A NAND's driver chained through a, the copies' b held: its triangle
    // has the gate's connections. A gate whose b is an output is no gate of two
    // inputs, which the picture refuses as the checker and the runner do,
    // rather than draw b as an input.
    let text = r#"driven = fixture(
    ground = net("vss"),
    elements = {
        "VDD": vsource(q("1 V"), at = (4, 4)),
        "VIN": vsource(q("0 V"), at = (4, 14)),
        "XDRIVER": driver(dut(), input = "a", at = (16, 10)),
        "DUT": dut(at = (28, 10)),
    },
    wires = [
        wire(net("src"), [term("VIN.p"), port("XDRIVER.a")]),
        wire(net("a"), [port("XDRIVER.y"), x(22), port("DUT.a")]),
    ],
    labels = [
        label(net("vdd"), at = term("VDD.p")),
        label(net("vdd"), at = port("XDRIVER.vdd")),
        label(net("vdd"), at = port("XDRIVER.b")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vdd"), at = port("DUT.b")),
        label(net("vss"), at = term("VDD.n")),
        label(net("vss"), at = term("VIN.n")),
        label(net("vss"), at = port("XDRIVER.vss")),
        label(net("vss"), at = port("DUT.vss")),
        label(net("y"), at = port("DUT.y")),
    ],
)

bench(
    measurements = {},
)
"#;
    let bench = read_bench(text).expect("reads");
    let resolved = fixture_scene(
        &bench.fixtures[0],
        "test.bench",
        &nand_package(port::Direction::INPUT),
        None,
    )
    .expect("the scene resolves");
    assert_eq!(
        connection_net(&resolved.pin_nets, "XDRIVER", "a"),
        Some("src")
    );
    assert_eq!(
        connection_net(&resolved.pin_nets, "XDRIVER", "b"),
        Some("vdd")
    );
    assert_eq!(
        connection_net(&resolved.pin_nets, "XDRIVER", "y"),
        Some("a")
    );
    let refused = render_errors(
        text,
        fixture_scene(
            &bench.fixtures[0],
            "test.bench",
            &nand_package(port::Direction::OUTPUT),
            None,
        )
        .unwrap_err(),
    );
    assert_eq!(
        refused
            .iter()
            .map(|error| error.lines().next().unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "bench:6:9: XDRIVER chains copies of the block under test as a logic gate, a an input, b an input, y an output, vdd a supply and vss a ground, and its b is an output"
        ]
    );
    // A port that states its direction alone is held to it, as the checker
    // and the runner hold it: b an output of no role is no input.
    let refused = render_errors(
        text,
        fixture_scene(
            &bench.fixtures[0],
            "test.bench",
            &gate_package("b", port::Direction::OUTPUT, port::Role::ROLE_UNSPECIFIED),
            None,
        )
        .unwrap_err(),
    );
    assert_eq!(
        refused
            .iter()
            .map(|error| error.lines().next().unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "bench:6:9: XDRIVER chains copies of the block under test as a logic gate, a an input, b an input, y an output, vdd a supply and vss a ground, and its b is a role_unspecified output"
        ]
    );
    // A child's input whose name a symbol can't draw is the driver's
    // fault, not a panic: a block of ports a, y, vdd and vss whose child X1
    // has inputs a and b[0].
    let mut parent = gate_package("b[0]", port::Direction::INPUT, port::Role::SIGNAL);
    let child = parent.modules[0].clone();
    let mut top = child.clone();
    top.name = "and2_a1b2c3d4e5f6".to_string();
    top.ports.retain(|found| found.name != "b[0]");
    top.body = Some(module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            instances: vec![circuit_rust_proto::ledare::Instance {
                name: "X1".to_string(),
                module: child.name.clone(),
                ..Default::default()
            }],
            ..Default::default()
        },
    )));
    parent.top = top.name.clone();
    parent.modules.push(top);
    let child_text = text
        .replace(
            "driver(dut(), input",
            "driver(dut(), child = part(\"X1\"), input",
        )
        .replace(
            "        label(net(\"vdd\"), at = port(\"XDRIVER.b\")),\n",
            "",
        )
        .replace("        label(net(\"vdd\"), at = port(\"DUT.b\")),\n", "");
    let child_bench = read_bench(&child_text).expect("reads");
    let refused = render_errors(
        &child_text,
        fixture_scene(&child_bench.fixtures[0], "test.bench", &parent, None).unwrap_err(),
    );
    assert_eq!(
        refused
            .iter()
            .map(|error| error.lines().next().unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "bench:6:9: XDRIVER's triangle can't draw its gate's inputs: symbol pin has invalid name: `b[0]` is no port's name: a letter or `_`, then letters, digits and `_`"
        ]
    );
    // A child that the block doesn't place, and an empty one of a model
    // edited as a proto, which would read as the block itself, are refused
    // at the child's name, as the checker refuses them.
    let unplaced = child_text.replace("child = part(\"X1\")", "child = part(\"X9\")");
    let mut empty = child_bench.clone();
    if let Some(crate::model::element::Kind::Driver(driver)) =
        &mut empty.fixtures[0].elements[2].kind
        && let Some(named) = driver.child.as_option_mut()
    {
        named.name.clear();
    }
    for (bench, text, why) in [
        (
            read_bench(&unplaced).expect("reads"),
            &unplaced,
            "bench:6:42: XDRIVER: the block under test places no child `X9`",
        ),
        (
            empty,
            &child_text,
            "bench:6:42: XDRIVER's child, a child of the block under test, is empty: name one, as child = part(\"X1\"), or leave it out for the block itself",
        ),
    ] {
        let refused = render_errors(
            text,
            fixture_scene(&bench.fixtures[0], "test.bench", &parent, None).unwrap_err(),
        );
        assert_eq!(
            refused
                .iter()
                .map(|error| error.lines().next().unwrap_or_default())
                .collect::<Vec<_>>(),
            [why],
            "{text}"
        );
    }
}

/// A fixture of the switch and the controlled sources, each connection labelled:
/// the switch samples `in` onto `held`, the vcvs buffers `held` onto
/// `buffered`, the block under test follows it, and the vccs drives
/// `summed` from its output.
const CONTROLLED_BENCH: &str = r#"sampled = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (60, 12)),
        "SW": switch(
            on = q("1 kohm"),
            off = q("1e12 ohm"),
            threshold = condition().vdd / 2,
            width = q("0.1 V"),
            at = (10, 12),
        ),
        "EBUF": vcvs(q("1 V/V"), at = (26, 12)),
        "GSUM": vccs(q("1 mS"), at = (42, 12)),
    },
    labels = [
        label(net("in"), at = term("SW.a")),
        label(net("held"), at = term("SW.b")),
        label(net("clock"), at = term("SW.cp")),
        label(net("vss"), at = term("SW.cn")),
        label(net("buffered"), at = term("EBUF.p")),
        label(net("vss"), at = term("EBUF.n")),
        label(net("held"), at = term("EBUF.cp")),
        label(net("vss"), at = term("EBUF.cn")),
        label(net("summed"), at = term("GSUM.p")),
        label(net("vss"), at = term("GSUM.n")),
        label(net("out"), at = term("GSUM.cp")),
        label(net("vss"), at = term("GSUM.cn")),
        label(net("buffered"), at = port("DUT.inp")),
        label(net("out"), at = port("DUT.out")),
        label(net("vdd"), at = port("DUT.vdd")),
        label(net("vss"), at = port("DUT.vss")),
    ],
)

bench(
    measurements = {},
)
"#;

#[test]
fn a_switch_and_the_controlled_sources_draw_with_their_symbols() {
    let bench = read_bench(CONTROLLED_BENCH).expect("reads");
    assert_eq!(print_bench(&bench), CONTROLLED_BENCH);
    let pkg = buffer_package();
    let resolved = fixture_scene(&bench.fixtures[0], "test.bench", &pkg, None)
        .expect("scene resolves cleanly");
    let parts: Vec<(&str, &str, &str, &str)> = resolved
        .scene
        .parts
        .iter()
        .filter(|part| part.name != "DUT")
        .map(|part| {
            (
                part.name.as_str(),
                part.kind.as_str(),
                part.symbol_id.as_str(),
                part.size_text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        parts,
        [
            (
                "SW",
                "switch",
                "device:switch",
                "on q(\"1 kohm\"), off q(\"1e12 ohm\"), threshold condition().vdd / 2, width q(\"0.1 V\")"
            ),
            ("EBUF", "vcvs", "device:vcvs", "q(\"1 V/V\")"),
            ("GSUM", "vccs", "device:vccs", "q(\"1 mS\")"),
        ]
    );
    for (part, connection, net) in [
        ("SW", "a", "in"),
        ("SW", "b", "held"),
        ("SW", "cp", "clock"),
        ("SW", "cn", "vss"),
        ("EBUF", "p", "buffered"),
        ("EBUF", "cp", "held"),
        ("GSUM", "p", "summed"),
        ("GSUM", "cp", "out"),
    ] {
        assert_eq!(
            connection_net(&resolved.pin_nets, part, connection),
            Some(net),
            "{part}.{connection}"
        );
    }
    // Its pins where its symbol puts them: the switch's contact and a
    // source's output up and down, the control on the left.
    let pins: Vec<(String, i32, i32)> = resolved
        .scene
        .parts
        .iter()
        .find(|part| part.name == "SW")
        .expect("SW")
        .pins
        .iter()
        .map(|pin| (pin.name.clone(), pin.at.x, pin.at.y))
        .collect();
    assert_eq!(
        pins,
        [
            ("a".to_string(), 10, 10),
            ("b".to_string(), 10, 14),
            ("cp".to_string(), 8, 11),
            ("cn".to_string(), 8, 13),
        ]
    );
    let report = fixture_places(&bench.fixtures[0], &pkg, None).expect("places");
    assert!(report.contains("SW"), "{report}");
}
