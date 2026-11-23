//! Unit tests for geometry fixtures in `.bench` files: parsing, canonical
//! printing, mutual exclusion with legacy ASCII `drawing`, checker
//! connectivity, `fixture_scene`, `fixture_places`, `shift_bench`,
//! `convert_bench`, and `strip_fixture_geometry`.

use buffa::EnumValue;
use circuit_rust_proto::ledare::{Module, Package, Port, module, port};

use crate::{
    Axis, File, Schema, check_bench, convert_bench, fixture_places, fixture_scene, format,
    print_bench, read_bench, resolve_geometry_fixture, shift_bench, strip_fixture_geometry,
};

const GEOM_BENCH: &str = r#"buffer = fixture(
    ground = "vss",
    elements = {
        "DUT": dut(at = (16, 10)),
        "VDD": vsource(condition().vdd, at = (6, 4)),
        "VIN": vsource(condition().vdd / 2, ac = q("1 V"), at = (6, 14)),
        "CL": capacitor(r().load, at = (28, 14)),
    },
    wires = [
        wire("inp", ["VIN.p", "DUT.inp"]),
        wire("out", ["DUT.out", "CL.a"]),
    ],
    labels = [
        label("out", at = (28, 10), side = "right"),
        label("vdd", at = "VDD.p"),
        label("vdd", at = "DUT.vdd"),
        label("vss", at = "VDD.n"),
        label("vss", at = "VIN.n"),
        label("vss", at = "DUT.vss"),
        label("vss", at = "CL.b"),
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
    assert!(bench.fixtures[0].drawing.is_unset());
    assert_eq!(print_bench(&bench), GEOM_BENCH);
    assert_eq!(format(GEOM_BENCH, File::Bench), Ok(GEOM_BENCH.to_string()));

    // Untidy keyword ordering, flip, turn, point label with side, and docs all
    // normalize canonically.
    let untidy = r#"f = fixture(
    labels = [label("out", at = (28, 10), side = "right", doc = "Output node."), label("vss", at = "VDD.n")],
    wires = [wire("out", ["DUT.out", (28, 10), "CL.a"], doc = "Output wire.")],
    elements = {
        "DUT": dut(turn = 180, flip = True, at = (16, 10), doc = "Device."),
        "VDD": vsource(q("1 V"), at = (0, 0), ac = q("1 V")),
        "CL": capacitor(q("1 pF"), turn = 90, at = (28, 14)),
    },
    ground = "vss",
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
    ground = "vss",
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
fn mutual_exclusion_and_invalid_geometry_syntax_are_refused() {
    // Mixing drawing and wires / labels / element at / flip = False / turn = 0.
    let mixed_wires = r#"f = fixture(
    drawing = r"""
  [vss]
""",
    ground = "vss",
    elements = {"DUT": dut()},
    wires = [wire("a", ["DUT.a", "DUT.b"])],
)
bench(measurements = {})
"#;
    let errs = render_errors(mixed_wires, read_bench(mixed_wires).unwrap_err());
    assert!(
        errs.iter()
            .any(|e| e.contains("both drawing = ... and wires")),
        "{errs:?}"
    );

    for mixed_elem in [
        r#"dut(at = (4, 4))"#,
        r#"dut(flip = False)"#,
        r#"dut(turn = 0)"#,
    ] {
        let mixed = format!(
            "f = fixture(\n    drawing = r\"\"\"\n  [vss]\n\"\"\",\n    ground = \"vss\",\n    elements = {{\"DUT\": {mixed_elem}}},\n)\nbench(measurements = {{}})\n"
        );
        let errs = render_errors(&mixed, read_bench(&mixed).unwrap_err());
        assert!(
            errs.iter().any(|e| e.contains("sets at/flip/turn")),
            "expected placement refusal for `{mixed_elem}`, got {errs:?}"
        );
    }

    // Omitting both drawing and geometry.
    let empty = r#"f = fixture(ground = "vss", elements = {})
bench(measurements = {})
"#;
    let errs = render_errors(empty, read_bench(empty).unwrap_err());
    assert!(
        errs.iter()
            .any(|e| e.contains("needs drawing = ... or geometry")),
        "{errs:?}"
    );

    // Missing `at` on one element in geometry fixture.
    let missing_at = r#"f = fixture(
    ground = "vss",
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
            "f = fixture(ground = \"vss\", elements = {{\"X\": {bad}}})\nbench(measurements = {{}})\n"
        );
        let errs = render_errors(&src, read_bench(&src).unwrap_err());
        assert!(
            errs.iter().any(|e| e.contains(needle)),
            "expected {needle:?} for `{bad}`, got {errs:?}"
        );
    }

    // Refused port(...) wire step, `when` on wire/label, invalid side.
    for (bad_extra, needle) in [
        (
            r#"wires = [wire("a", [port("a"), "DUT.a"])],"#,
            "has no ports",
        ),
        (
            r#"wires = [wire("a", ["DUT.a", x(4)], when = x)],"#,
            "takes no when",
        ),
        (
            r#"labels = [label("a", at = "DUT.a", when = x)],"#,
            "takes no when",
        ),
        (
            r#"labels = [label("a", at = (4, 4), side = "up")],"#,
            "\"top\", \"bottom\", \"left\" or \"right\"",
        ),
    ] {
        let src = format!(
            "f = fixture(ground = \"vss\", elements = {{\"DUT\": dut(at = (10, 10))}}, {bad_extra})\nbench(measurements = {{}})\n"
        );
        let errs = render_errors(&src, read_bench(&src).unwrap_err());
        assert!(
            errs.iter().any(|e| e.contains(needle)),
            "expected {needle:?} for `{bad_extra}`, got {errs:?}"
        );
    }
}

fn pin_net<'a>(
    pin_nets: &'a [(String, Vec<(String, String)>)],
    part: &str,
    pin: &str,
) -> Option<&'a str> {
    pin_nets
        .iter()
        .find(|(p, _)| p == part)
        .and_then(|(_, pins)| pins.iter().find(|(k, _)| k == pin))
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
    assert_eq!(pin_net(&resolved.pin_nets, "DUT", "inp"), Some("inp"));
    assert_eq!(pin_net(&resolved.pin_nets, "CL", "a"), Some("out"));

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
fn convert_bench_converts_ascii_fixture_to_equivalent_geometry() {
    let ascii = r#"buffer = fixture(
    parameters = [common_mode := parameter("V")],
    drawing = r"""
   [vdd]    [inp]    [out]
     |        |        |
     p        p        a
    VDD      VIN       CL
     n        n        b
     |        |        |
   [vss]    [vss]    [vss]

      DUT([inp] [out] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(q("1.8 V")),
        "VIN": vsource(common_mode, ac = q("1 V")),
        "CL": capacitor(q("1 pF")),
    },
)

bench(
    measurements = {},
)
"#;
    let pkg = buffer_package();
    let converted = convert_bench(ascii, None, Some(&pkg), None).expect("converts with package");
    assert!(
        converted.contains("parameters = [common_mode := parameter(\"V\")],"),
        "{converted}"
    );
    let bench = read_bench(&converted).expect("converted reads");
    assert!(bench.fixtures[0].drawing.is_unset());
    let resolved =
        fixture_scene(&bench.fixtures[0], "converted.bench", &pkg, None).expect("scene resolves");
    assert_eq!(pin_net(&resolved.pin_nets, "DUT", "inp"), Some("inp"));
    assert_eq!(pin_net(&resolved.pin_nets, "DUT", "out"), Some("out"));
    assert_eq!(pin_net(&resolved.pin_nets, "DUT", "vdd"), Some("vdd"));
    assert_eq!(pin_net(&resolved.pin_nets, "DUT", "vss"), Some("vss"));

    // Also works without --circuit or --ports by inferring DUT pins from the
    // ASCII pin list.
    let inferred = convert_bench(ascii, None, None, None).expect("converts without package");
    let bench_inferred = read_bench(&inferred).expect("inferred reads");
    fixture_scene(&bench_inferred.fixtures[0], "inferred.bench", &pkg, None)
        .expect("inferred scene resolves");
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
        "label(\"vss\", at = \"CL.b\"),",
        "label(\"vss\", at = \"CL.b\", side = \"right\"),",
    );
    let bench = read_bench(&bad_side).expect("reads");
    let errs = render_errors(&bad_side, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("takes no `side`")),
        "{errs:?}"
    );

    // Pinless floating wire is refused by check_bench, resolve_geometry_fixture,
    // strip_fixture_geometry, and fixture_scene.
    let pinless_wire = GEOM_BENCH.replace(
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),",
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),\n        wire(\"spare\", [(0, 22), (4, 22)]),",
    );
    let mut bench = read_bench(&pinless_wire).expect("reads");
    let errs = render_errors(&pinless_wire, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("on no element pin")),
        "{errs:?}"
    );
    let errs = render_errors(
        &pinless_wire,
        resolve_geometry_fixture(&bench.fixtures[0], &ports, true).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("on no element pin")),
        "{errs:?}"
    );
    let errs = render_errors(
        &pinless_wire,
        strip_fixture_geometry(&mut bench.fixtures[0]).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("on no element pin")),
        "{errs:?}"
    );

    // Closed loop of pinless wires (no loose ends) is also refused by fixture_scene.
    let pinless_loop = GEOM_BENCH.replace(
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),",
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),\n        wire(\"spare\", [(0, 24), (2, 24)]),\n        wire(\"spare\", [(2, 24), (2, 26)]),\n        wire(\"spare\", [(2, 26), (0, 26)]),\n        wire(\"spare\", [(0, 26), (0, 24)]),",
    );
    let bench = read_bench(&pinless_loop).expect("reads");
    let pkg = buffer_package();
    let errs = render_errors(
        &pinless_loop,
        fixture_scene(&bench.fixtures[0], "loop.bench", &pkg, None).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("on no element pin")),
        "{errs:?}"
    );

    // Wire-only `"gnd"` (no pins attached) cannot bypass the reserved SPICE ground check.
    let wire_only_gnd = GEOM_BENCH.replace(
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),",
        "wire(\"out\", [\"DUT.out\", \"CL.a\"]),\n        wire(\"gnd\", [(0, 22), (4, 22)]),",
    );
    let bench = read_bench(&wire_only_gnd).expect("reads");
    let errs = render_errors(&wire_only_gnd, check_bench(&bench, &schema));
    assert!(
        errs.iter().any(|e| e.contains("on no element pin")),
        "{errs:?}"
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("which SPICE reads as ground")),
        "{errs:?}"
    );

    // Case-only net collision (`vdd` vs `VDD`) is refused at the conflicting label/wire.
    let case_clash = GEOM_BENCH.replace(
        "label(\"vdd\", at = \"DUT.vdd\"),",
        "label(\"VDD\", at = \"DUT.vdd\"),",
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
fn convert_bench_handles_zero_ground_and_refuses_orphan_nets_and_unconnected_pins() {
    let pkg = buffer_package();

    // 1. Standalone `[spare]` net connected to zero pins is refused rather than dropped.
    let with_spare = r#"buffer = fixture(
    drawing = r"""
   [vdd]    [inp]    [out]   [spare]
     |        |        |
     p        p        a
    VDD      VIN       CL
     n        n        b
     |        |        |
   [vss]    [vss]    [vss]

      DUT([inp] [out] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(q("1.8 V")),
        "VIN": vsource(q("0.9 V")),
        "CL": capacitor(q("1 pF")),
    },
)

bench(measurements = {})
"#;
    let errs = render_errors(
        with_spare,
        convert_bench(with_spare, None, Some(&pkg), None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("standalone labeled net") && e.contains("spare")),
        "{errs:?}"
    );

    // 2. Legacy `ground = "0"` normalizes to `"gnd"` on fixture ground and
    //    converted pin labels ONLY — ordinary measurement string arguments
    //    such as `flavour = "0"` are preserved verbatim.
    let zero_ground = r#"buffer = fixture(
    drawing = r"""
   [vdd]    [inp]    [out]
     |        |        |
     p        p        a
    VDD      VIN       CL
     n        n        b
     |        |        |
    [0]      [0]      [0]

      DUT([inp] [out] [vdd] vss)
                             |
                            [0]
""",
    ground = "0",
    elements = {
        "DUT": dut(),
        "VDD": vsource(q("1.8 V")),
        "VIN": vsource(q("0.9 V")),
        "CL": capacitor(q("1 pF")),
    },
)

bench(
    measurements = {
        "op": operating_point(buffer, voltages = ["out"], currents = ["VDD"], flavour = "0"),
    },
)
"#;
    let converted =
        convert_bench(zero_ground, None, Some(&pkg), None).expect("converts ground = 0");
    assert!(converted.contains("ground = \"gnd\""), "{converted}");
    assert!(!converted.contains("label(\"0\","), "{converted}");
    assert!(converted.contains("flavour = \"0\""), "{converted}");
    let parsed = read_bench(&converted).expect("converted reads");
    fixture_scene(&parsed.fixtures[0], "zero.bench", &pkg, None).expect("scene resolves");

    // Verify replacement naming fallback (`"gnd"` -> `"vss"` -> `"gnd_0"`).
    let used_both: std::collections::BTreeSet<String> =
        ["gnd".to_string(), "vss".to_string()].into_iter().collect();
    assert_eq!(
        crate::geometry::pick_ground_replacement(&used_both),
        "gnd_0"
    );
    let used_gnd: std::collections::BTreeSet<String> = ["gnd".to_string()].into_iter().collect();
    assert_eq!(crate::geometry::pick_ground_replacement(&used_gnd), "vss");

    // 3. Undeclared element drawn in ASCII (`[spare]--aZZb--[out]` without `ZZ`
    //    in `elements`) is refused rather than silently dropped.
    let undeclared_elem = r#"buffer = fixture(
    drawing = r"""
   [vdd]    [inp]    [out]
     |        |        |
     p        p        a
    VDD      VIN       CL
     n        n        b
     |        |        |
   [vss]    [vss]    [vss]

   [spare]--aZZb--[out]

      DUT([inp] [out] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(q("1.8 V")),
        "VIN": vsource(q("0.9 V")),
        "CL": capacitor(q("1 pF")),
    },
)

bench(measurements = {})
"#;
    let errs = render_errors(
        undeclared_elem,
        convert_bench(undeclared_elem, None, Some(&pkg), None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("`ZZ`") && e.contains("not declared in `elements`")),
        "{errs:?}"
    );

    // 4. Empty/invalid `Package` explicitly passed to `convert_bench` is refused
    //    rather than silently falling back to ASCII pin inference.
    let errs = render_errors(
        zero_ground,
        convert_bench(zero_ground, None, Some(&Package::default()), None).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| e.contains("empty `top` module")),
        "{errs:?}"
    );
    let missing_top_pkg = Package {
        top: "nonexistent".to_string(),
        modules: vec![],
        ..Default::default()
    };
    let errs = render_errors(
        zero_ground,
        convert_bench(zero_ground, None, Some(&missing_top_pkg), None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("no top module `nonexistent`")),
        "{errs:?}"
    );

    // 3. Unconnected DUT pin (omitted from ASCII pin list) is refused when
    //    `--circuit` / `--ports` is supplied; dangling unlabelled pin is refused too.
    let missing_dut_pin = r#"buffer = fixture(
    drawing = r"""
   [vdd]    [inp]
     |        |
     p        p
    VDD      VIN
     n        n
     |        |
   [vss]    [vss]

      DUT([inp] [vdd] [vss])
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
        "VDD": vsource(q("1.8 V")),
        "VIN": vsource(q("0.9 V")),
    },
)

bench(measurements = {})
"#;
    let errs = render_errors(
        missing_dut_pin,
        convert_bench(missing_dut_pin, None, Some(&pkg), None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("pin `out` of `DUT` is on no net")),
        "{errs:?}"
    );

    let dangling_dut_pin =
        missing_dut_pin.replace("DUT([inp] [vdd] [vss])", "DUT([inp] out [vdd] [vss])");
    let errs = render_errors(
        &dangling_dut_pin,
        convert_bench(&dangling_dut_pin, None, Some(&pkg), None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("pin `out` of `DUT`") && e.contains("connected to nothing else")),
        "{errs:?}"
    );
}

#[test]
fn convert_bench_refuses_unlabeled_dut_without_ports_and_honors_explicit_order_and_labels() {
    let unlabeled_dut = r#"two_port = fixture(
    drawing = r"""
   [vss]---DUT---[out]
""",
    ground = "vss",
    elements = {
        "DUT": dut(),
    },
)

bench(measurements = {})
"#;

    // 1. Without --circuit or --ports, unlabeled DUT connections are refused so
    //    pins cannot be silently swapped relative to the block's port order.
    let errs = render_errors(
        unlabeled_dut,
        convert_bench(unlabeled_dut, None, None, None).unwrap_err(),
    );
    assert!(
        errs.iter().any(|e| {
            e.contains("unlabeled connection") && e.contains("--circuit") && e.contains("--ports")
        }),
        "{errs:?}"
    );

    // Mixed labeled + unlabeled DUT connections without --circuit/--ports are
    // also refused.
    let mixed_dut = unlabeled_dut.replace("[vss]---DUT---[out]", "[vss]--aDUT---[out]");
    let errs = render_errors(
        &mixed_dut,
        convert_bench(&mixed_dut, None, None, None).unwrap_err(),
    );
    assert!(
        errs.iter()
            .any(|e| e.contains("unlabeled connection") && e.contains("--ports")),
        "{errs:?}"
    );

    // 2. With explicit `--ports=b,a`, unlabeled DUT succeeds and assigns the
    //    first probed connection (`vss`) to `DUT.b` and second (`out`) to `DUT.a`.
    let ports_ba = vec!["b".to_string(), "a".to_string()];
    let converted_ba = convert_bench(unlabeled_dut, Some(&ports_ba), None, None)
        .expect("converts with explicit --ports=b,a");
    assert!(
        converted_ba.contains("label(\"vss\", at = \"DUT.b\"),"),
        "{converted_ba}"
    );
    assert!(
        converted_ba.contains("label(\"out\", at = \"DUT.a\"),"),
        "{converted_ba}"
    );

    // 3. With explicit pin labels (`[vss]--aDUTb--[out]`), conversion without
    //    `--circuit`/`--ports` succeeds unambiguously: `vss` -> `DUT.a`, `out` -> `DUT.b`.
    let labeled_dut = unlabeled_dut.replace("[vss]---DUT---[out]", "[vss]--aDUTb--[out]");
    let converted_labeled = convert_bench(&labeled_dut, None, None, None)
        .expect("converts explicitly labeled DUT without --ports");
    assert!(
        converted_labeled.contains("label(\"vss\", at = \"DUT.a\"),"),
        "{converted_labeled}"
    );
    assert!(
        converted_labeled.contains("label(\"out\", at = \"DUT.b\"),"),
        "{converted_labeled}"
    );
}

#[test]
fn label_side_none_reads_validates_and_formats_as_omitted_default() {
    let bench_text = r#"op = fixture(
    ground = "vss",
    elements = {
        "DUT": dut(at = (18, 12)),
        "VDD": vsource(q("1.8 V"), at = (4, 6)),
        "VIN": vsource(q("0.9 V"), at = (4, 18)),
        "CL": capacitor(q("10 fF"), at = (32, 18)),
    },
    wires = [
        wire("inp", ["VIN.p", "DUT.inp"]),
        wire("out", ["DUT.out", "CL.a"]),
    ],
    labels = [
        label("out", at = (32, 12), side = None),
        label("vdd", at = "VDD.p"),
        label("vdd", at = "DUT.vdd"),
        label("vss", at = "VDD.n", side = None),
        label("vss", at = "VIN.n"),
        label("vss", at = "DUT.vss"),
        label("vss", at = "CL.b"),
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
        formatted.contains("label(\"out\", at = (32, 12)),"),
        "expected canonical format to omit default side = None:\n{formatted}"
    );
    assert!(
        formatted.contains("label(\"vss\", at = \"VDD.n\"),"),
        "expected canonical format to omit ground side = None:\n{formatted}"
    );
    assert!(
        !formatted.contains("side = None"),
        "formatted output must omit default side = None:\n{formatted}"
    );
}
