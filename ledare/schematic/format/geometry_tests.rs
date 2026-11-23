//! Unit tests for geometry `.schi` reading, formatting, symbols, `declare`,
//! `declare_with_scene`, `shift`, `places`, and `convert`
//! (proposals/schematic_geometry.md, Step 3).

use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::{Module, Package, Port as CircuitPort, port};

use super::*;

const PARAMETERS: &str = "ledare.schematic_format_test.FormatTestParameters";

fn test_pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let rloc = std::env::var("FORMAT_TEST_DESCRIPTORS").expect("FORMAT_TEST_DESCRIPTORS env");
    let path = runfiles
        .rlocation(rloc)
        .expect("format_test_descriptors rlocation");
    let bytes = std::fs::read(&path).expect("read format_test_descriptors");
    Arc::new(DescriptorPool::decode(&bytes).expect("decode descriptors"))
}

fn test_schema() -> Schema {
    Schema::new(test_pool(), PARAMETERS).expect("FormatTestParameters schema")
}

fn empty_parameters() -> DynamicMessage {
    DynamicMessage::new_by_name(test_pool(), PARAMETERS).expect("FormatTestParameters message")
}

fn make_port(name: &str, dir: port::Direction, role: port::Role) -> CircuitPort {
    CircuitPort {
        name: name.to_string(),
        direction: dir.into(),
        role: role.into(),
        ..Default::default()
    }
}

fn leg_package() -> Package {
    Package {
        top: "leg".to_string(),
        modules: vec![Module {
            name: "leg".to_string(),
            ports: vec![
                make_port("inp", port::Direction::INPUT, port::Role::SIGNAL),
                make_port("out", port::Direction::OUTPUT, port::Role::SIGNAL),
                make_port("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                make_port("vss", port::Direction::INOUT, port::Role::GROUND),
            ],
            ..Default::default()
        }],
        ..Default::default()
    }
}

const GEOMETRY_INV: &str = r#"schematic(
    ports = [
        inp("a", at = (4, 10)),
        out("y", at = (18, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    symbol = triangle(
        left = ["a"],
        right = ["y"],
        top = ["vdd"],
        bottom = ["vss"],
        size = (6, 6),
        label = "INV",
    ),
    parts = {
        "MP": pmos("core", w = 2000, l = 500, at = (10, 6)),
        "MN": nmos("core", w = 1000, l = 500, at = (10, 14)),
    },
    wires = [
        wire("a", [port("a"), x(6), "MP.g"]),
        wire("a", [(6, 10), "MN.g"]),
        wire("y", ["MP.d", "MN.d"]),
        wire("y", [(10, 10), port("y")]),
    ],
    labels = [
        label("vdd", at = "MP.s"),
        label("vdd", at = "MP.b"),
        label("vss", at = "MN.s"),
        label("vss", at = "MN.b"),
    ],
    doc = "A CMOS inverter in geometry form.",
)
"#;

const ASCII_INV: &str = r#"schematic(
    ports = [
        inp("a"),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing = r"""
               [vdd]
                 |
                 s
           *---gMPb---[vdd]
           |     d
    [a]----*     *----[y]
           |     d
           *---gMNb---[vss]
                 s
                 |
               [vss]
""",
    parts = {
        "MP": pmos("core", w = 2000, l = 500),
        "MN": nmos("core", w = 1000, l = 500),
    },
    doc = "A CMOS inverter in ASCII form.",
)
"#;

#[test]
fn geometry_roundtrip_and_canonical_formatting() {
    let schema = test_schema();
    let doc = read(GEOMETRY_INV, &schema).expect("geometry inverter reads cleanly");
    assert!(doc.schematic.is_geometry());
    assert_eq!(print(&doc), GEOMETRY_INV);
    assert_eq!(format(GEOMETRY_INV).unwrap(), GEOMETRY_INV);

    // Default flip = False, turn = 0, side = None, empty wires/labels are omitted.
    let verbose = r#"schematic(
    ports = [
        inp("a", at = (4, 10)),
        out("y", at = (18, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "MP": pmos("core", w = 2000, l = 500, at = (10, 6), flip = False, turn = 0),
        "MN": nmos("core", w = 1000, l = 500, at = (10, 14), flip = True, turn = 90),
    },
    wires = [],
    labels = [
        label("a", at = "MP.g", side = None),
        label("y", at = "MP.d", side = "right"),
    ],
)
"#;
    let formatted = format(verbose).expect("verbose geometry formats");
    assert!(!formatted.contains("flip = False"));
    assert!(!formatted.contains("turn = 0"));
    assert!(!formatted.contains("side = None"));
    assert!(!formatted.contains("wires ="));
    assert!(formatted.contains("flip = True"));
    assert!(formatted.contains("turn = 90"));
    assert!(formatted.contains("side = \"right\""));
    assert_eq!(format(&formatted).unwrap(), formatted);
}

#[test]
fn drawn_symbol_with_multiline_art_roundtrips_and_validates() {
    let schema = test_schema();
    let text = r#"schematic(
    ports = [
        inp("a", at = "R1.a"),
        out("y", at = "R1.b"),
        ground("vss"),
    ],
    symbol = drawn(
        box = ((-2, -2), (2, 2)),
        pins = {
            "a": pin((-2, 0), "left"),
            "y": pin((2, 0), "right"),
            "vss": pin((0, 2), "down"),
        },
        art = r"""
            <rect x="-2" y="-2" width="4" height="4" class="outline"/>
            <line x1="-1" y1="0" x2="1" y2="0" class="thin"/>
        """,
    ),
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label("vss", at = "R1.body"),
    ],
)
"#;
    let doc = read(text, &schema).expect("drawn symbol reads cleanly");
    let formatted = format(text).expect("drawn symbol formats");
    assert_eq!(format(&formatted).unwrap(), formatted);
    assert_eq!(read(&formatted, &schema).unwrap().erased(), doc.erased());
    let sym = symbol_of(text, &schema).expect("symbol_of succeeds");
    assert_eq!(sym.pins.len(), 3);
}

#[test]
fn refuses_mixing_drawing_and_geometry() {
    let schema = test_schema();
    let mixed = r#"schematic(
    ports = [
        inp("a", at = (2, 2)),
        out("y"),
        ground("vss"),
    ],
    drawing = r"""
[a]---aR1b---[y]
      body
       |
     [vss]
""",
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (8, 8), flip = True, turn = 90),
    },
    wires = [
        wire("a", [(2, 2), "R1.a"]),
    ],
    labels = [
        label("vss", at = "R1.body"),
    ],
)
"#;
    let errs = read(mixed, &schema).unwrap_err();
    let joined: Vec<&str> = errs.iter().map(|d| d.message.as_str()).collect();
    assert!(
        joined
            .iter()
            .any(|m| m.contains("port takes `at` in geometry form only")),
        "expected port `at` mixed-form refusal, got {joined:?}"
    );
    assert!(
        joined
            .iter()
            .any(|m| m.contains("part takes `at` in geometry form only")),
        "expected part `at` mixed-form refusal, got {joined:?}"
    );
    assert!(
        joined
            .iter()
            .any(|m| m.contains("part takes `flip` in geometry form only")),
        "expected part `flip` mixed-form refusal, got {joined:?}"
    );
    assert!(
        joined
            .iter()
            .any(|m| m.contains("part takes `turn` in geometry form only")),
        "expected part `turn` mixed-form refusal, got {joined:?}"
    );
    assert!(
        joined
            .iter()
            .filter(|m| m.contains("either `drawing` or geometry"))
            .count()
            == 2,
        "expected both `wires` and `labels` mixed-form refusals, got {joined:?}"
    );
}

#[test]
fn refuses_side_on_supply_and_ground_labels() {
    let schema = test_schema();
    let text = r#"schematic(
    ports = [
        inp("a", at = "R1.a"),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label("vdd", at = "R1.b", side = "right"),
        label("vss", at = "R1.body", side = "left"),
    ],
)
"#;
    let errs = read(text, &schema).unwrap_err();
    assert_eq!(errs.len(), 2, "got: {errs:?}");
    assert!(errs[0].message.contains("supply net `vdd` takes no `side`"));
    assert!(errs[1].message.contains("ground net `vss` takes no `side`"));
}

#[test]
fn validates_symbol_eagerly_during_read() {
    let schema = test_schema();
    // Missing port + non-even size.
    let bad_outline = r#"schematic(
    ports = [
        inp("a", at = "R1.a"),
        out("y", at = "R1.b"),
        ground("vss"),
    ],
    symbol = box(
        left = ["a"],
        right = ["y"],
        size = (5, 4),
    ),
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label("vss", at = "R1.body"),
    ],
)
"#;
    let errs = read(bad_outline, &schema).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("missing port `vss`")),
        "got {errs:?}"
    );
    assert!(
        errs.iter().any(|d| d.message.contains("even both ways")),
        "got {errs:?}"
    );

    // Disallowed SVG element in `drawn`.
    let bad_art = r#"schematic(
    ports = [
        inp("a", at = "R1.a"),
        out("y", at = "R1.b"),
        ground("vss"),
    ],
    symbol = drawn(
        box = ((-2, -2), (2, 2)),
        pins = {
            "a": pin((-2, 0), "left"),
            "y": pin((2, 0), "right"),
            "vss": pin((0, 2), "down"),
        },
        art = r"""
            <script>alert(1)</script>
        """,
    ),
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label("vss", at = "R1.body"),
    ],
)
"#;
    let errs = read(bad_art, &schema).unwrap_err();
    assert!(!errs.is_empty(), "disallowed SVG element must be refused");
}

#[test]
fn declare_geometry_matches_ascii_including_pmos_pin_order() {
    let children = BTreeMap::new();
    let geom_inputs = Inputs::new(
        "blocks/inv/inv.schi",
        GEOMETRY_INV.to_string(),
        empty_parameters(),
        &children,
    )
    .expect("geom inputs");
    let ascii_inputs = Inputs::new(
        "blocks/inv/inv.schi",
        ASCII_INV.to_string(),
        empty_parameters(),
        &children,
    )
    .expect("ascii inputs");

    let geom_decl = declare(&geom_inputs).expect("declare geometry");
    let ascii_decl = declare(&ascii_inputs).expect("declare ascii");

    assert_eq!(geom_decl.ports.len(), ascii_decl.ports.len());
    assert_eq!(geom_decl.parts.len(), ascii_decl.parts.len());
    for (gp, ap) in geom_decl.parts.iter().zip(&ascii_decl.parts) {
        assert_eq!(gp.name, ap.name);
        // Strip places to compare electrical declarations byte-for-byte.
        let mut g = gp.clone();
        let mut a = ap.clone();
        g.place = Default::default();
        a.place = Default::default();
        assert_eq!(
            g, a,
            "part {} declarations must match ASCII exactly",
            gp.name
        );
    }

    // declare_with_scene produces populated Scene + Symbol for geometry,
    // and empty Scene + default Symbol for ASCII.
    let geom_scene = declare_with_scene(&geom_inputs).expect("declare_with_scene geometry");
    assert_eq!(geom_scene.scene.parts.len(), 2);
    assert_eq!(geom_scene.scene.wires.len(), 4);
    assert_eq!(geom_scene.scene.flags.len(), 2);
    // Default-rail bulk labels on MP/MN are folded into 3t symbols + legend.
    assert_eq!(geom_scene.scene.labels.len(), 2);
    assert_eq!(
        geom_scene.scene.legend,
        vec!["Bulk: PMOS = vdd, NMOS = vss", "W/L in µm",]
    );
    assert_eq!(geom_scene.symbol.pins.len(), 4);

    let ascii_scene = declare_with_scene(&ascii_inputs).expect("declare_with_scene ascii");
    assert!(ascii_scene.scene.parts.is_empty());
    assert_eq!(ascii_scene.symbol.pins.len(), 4);
}

#[test]
fn when_on_wires_and_labels_switches_cleanly() {
    let text = r#"add_cap = p().doubled

schematic(
    ports = [
        inp("a", at = (4, 2)),
        out("y", at = (18, 10)),
        ground("vss"),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 6)),
        "C1": capacitor("mim", w = 2000, l = 2000, at = (14, 14), when = add_cap),
    },
    wires = [
        wire("a", [port("a"), "R1.a"]),
        wire("y", ["R1.b", y(10), port("y")]),
        wire("y", ["C1.a", y(10)], when = add_cap),
    ],
    labels = [
        label("vss", at = "R1.body"),
        label("vss", at = "C1.b", when = add_cap),
    ],
)
"#;
    let children = BTreeMap::new();
    // Variant with doubled = false: C1, its wire, and its label are excluded,
    // and R1's default-ground `body = vss` label is implicit (`device:resistor_2t`).
    let p_off = empty_parameters();
    let in_off = Inputs::new("blocks/rc/rc.schi", text.to_string(), p_off, &children).unwrap();
    let decl_off = declare_with_scene(&in_off).expect("off variant declares");
    assert_eq!(decl_off.declarations.parts.len(), 1);
    assert_eq!(decl_off.scene.wires.len(), 2);
    assert_eq!(decl_off.scene.labels.len(), 0);
    assert_eq!(decl_off.scene.parts[0].symbol_id, "device:resistor_2t");
    assert_eq!(decl_off.scene.legend, vec!["Body: R = vss"]);

    // Variant with doubled = true (field 9, wire type 0 -> tag 0x48, value 1):
    // C1, its wire, and its label (`C1.b = vss`) are included, while R1's
    // default-ground `body` remains implicit.
    let mut p_on = empty_parameters();
    p_on.merge(&[9 << 3, 1]).expect("set doubled = true");
    let in_on = Inputs::new("blocks/rc/rc.schi", text.to_string(), p_on, &children).unwrap();
    let decl_on = declare_with_scene(&in_on).expect("on variant declares");
    assert_eq!(decl_on.declarations.parts.len(), 2);
    assert_eq!(decl_on.scene.wires.len(), 3);
    assert_eq!(decl_on.scene.labels.len(), 1);
}

#[test]
fn shift_moves_only_page_coords_ge_from_and_refuses_bad_shifts() {
    let shifted = shift(GEOMETRY_INV, Axis::X, 10, 4).expect("shift x >= 10 by +4");
    // Port `a` at (4, 10) unchanged; port `y` at (18, 10) -> (22, 10);
    // MP/MN at (10, 6)/(10, 14) -> (14, 6)/(14, 14); wire x(6) unchanged;
    // symbol size (6, 6) unchanged.
    assert!(shifted.contains("inp(\"a\", at = (4, 10))"));
    assert!(shifted.contains("out(\"y\", at = (22, 10))"));
    assert!(shifted.contains("at = (14, 6)"));
    assert!(shifted.contains("at = (14, 14)"));
    assert!(shifted.contains("x(6)"));
    assert!(shifted.contains("size = (6, 6)"));
    assert!(shifted.contains("wire(\"y\", [(14, 10), port(\"y\")])"));

    // Negative result is refused.
    let neg_err = shift(GEOMETRY_INV, Axis::X, 0, -5).unwrap_err();
    assert!(neg_err.iter().any(|d| d.message.contains("negative")));

    // ASCII schematic is refused.
    let ascii_err = shift(ASCII_INV, Axis::X, 0, 2).unwrap_err();
    assert!(ascii_err[0].message.contains("ASCII `drawing`"));
}

#[test]
fn places_reports_symbol_parts_pins_and_survives_broken_wires() {
    let broken_wire = r#"schematic(
    ports = [
        inp("a", at = (4, 10)),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "X1": instance(child("leg"), at = (12, 10)),
    },
    wires = [
        wire("a", [port("a"), "X1.inp"]),
        wire("y", ["X1.out", x(16), x(18), (20, 14)]),
    ],
)
"#;
    let mut children = BTreeMap::new();
    children.insert("leg".to_string(), leg_package());
    let inputs = Inputs::new(
        "blocks/top/top.schi",
        broken_wire.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap();
    let report = places(&inputs).expect("places works even when wires fail");
    assert!(report.contains("module top"));
    assert!(report.contains("symbol: box"));
    assert!(report.contains("X1 (instance leg) at (12, 10)"));
    assert!(
        report.contains("pin inp at (10, 10) dir left net a"),
        "{report}"
    );
    assert!(report.contains("wire a: (4, 10) -> (10, 10)"), "{report}");
    assert!(report.contains("wire y: ERROR:"));
}

#[test]
fn convert_turns_ascii_into_valid_geometry_with_identical_declarations() {
    let children = BTreeMap::new();
    let ascii_inputs = Inputs::new(
        "blocks/inv/inv.schi",
        ASCII_INV.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap();
    let converted = convert(&ascii_inputs).expect("convert ASCII inverter");
    assert!(!converted.contains("drawing ="));
    assert!(converted.contains("label("));

    let geom_inputs = Inputs::new(
        "blocks/inv/inv.schi",
        converted,
        empty_parameters(),
        &children,
    )
    .unwrap();
    let ascii_decl = declare(&ascii_inputs).unwrap();
    let geom_scene =
        declare_with_scene(&geom_inputs).expect("converted geometry passes scene checks");

    assert_eq!(geom_scene.declarations.parts.len(), ascii_decl.parts.len());
    for (gp, ap) in geom_scene.declarations.parts.iter().zip(&ascii_decl.parts) {
        let mut g = gp.clone();
        let mut a = ap.clone();
        g.place = Default::default();
        a.place = Default::default();
        assert_eq!(g, a);
    }
}

#[test]
fn format_nm_handles_i64_min_without_panicking() {
    assert_eq!(
        crate::geometry::format_nm(i64::MIN),
        "-9223372036854775.808µ"
    );
    assert_eq!(
        crate::geometry::format_nm(i64::MAX),
        "9223372036854775.807µ"
    );
    assert_eq!(crate::geometry::format_nm(-100), "-0.1µ");
    assert_eq!(crate::geometry::format_nm(-99), "-99n");
    assert_eq!(crate::geometry::format_nm(0), "0n");
    assert_eq!(crate::geometry::format_nm(180), "0.18µ");
    assert_eq!(crate::geometry::format_nm(2000), "2µ");

    assert_eq!(
        crate::geometry::format_um_bare(i64::MIN),
        "-9223372036854775.808"
    );
    assert_eq!(
        crate::geometry::format_um_bare(i64::MAX),
        "9223372036854775.807"
    );
    assert_eq!(crate::geometry::format_um_bare(-1000), "-1");
    assert_eq!(crate::geometry::format_um_bare(-50), "-0.05");
    assert_eq!(crate::geometry::format_um_bare(0), "0");
    assert_eq!(crate::geometry::format_um_bare(50), "0.05");
    assert_eq!(crate::geometry::format_um_bare(150), "0.15");
    assert_eq!(crate::geometry::format_um_bare(560), "0.56");
    assert_eq!(crate::geometry::format_um_bare(2000), "2");
    assert_eq!(crate::geometry::format_um_bare(6250), "6.25");
}

#[test]
fn mosfet_bare_um_sizing_passive_units_and_places_compact_box() {
    let text = r#"schematic(
    ports = [
        inp("a", at = (4, 14)),
        out("y", at = (20, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "M1": nmos("core", w = 8000, l = 500, fingers = 4, at = (10, 14)),
        "R1": resistor("poly_high", l = 10000, at = (10, 6)),
        "C1": capacitor("mim", w = 2000, l = 2000, at = (16, 14)),
    },
    wires = [
        wire("a", [port("a"), "M1.g"]),
        wire("y", ["R1.b", "M1.d"]),
        wire("y", [(10, 10), port("y")]),
        wire("y", ["C1.a", y(10)]),
    ],
    labels = [
        label("vdd", at = "R1.a"),
        label("vss", at = "R1.body"),
        label("vss", at = "M1.s"),
        label("vss", at = "M1.b"),
        label("vss", at = "C1.b"),
    ],
)
"#;
    let children = BTreeMap::new();
    let inputs = Inputs::new(
        "blocks/mix/mix.schi",
        text.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap();
    let res = declare_with_scene(&inputs).expect("mixed mosfet/passive scene declares");
    let by_name: BTreeMap<&str, &schematic_geometry::scene_proto::ScenePart> = res
        .scene
        .parts
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect();
    assert_eq!(by_name["M1"].size_text, "2/0.5 ×4");
    assert_eq!(by_name["M1"].symbol_id, "device:nmos_3t");
    assert_eq!(by_name["R1"].size_text, "L=10µ");
    assert_eq!(by_name["R1"].symbol_id, "device:resistor_2t");
    assert_eq!(by_name["C1"].size_text, "2µ×2µ");
    assert_eq!(
        res.scene.legend,
        vec!["Bulk: NMOS = vss, R = vss", "W/L in µm"]
    );

    let report = places(&inputs).expect("places succeeds");
    assert!(
        report.contains("M1 (nmos core 2/0.5 ×4) at (10, 14) flip=false turn=0 box (8, 12)..(10, 16) text_room (10, 12)..(13, 16)"),
        "places must report compact 3t implicit-bulk box/text_room:\n{report}"
    );
}

#[test]
fn electrically_identical_children_keep_distinct_symbols() {
    let parent = r#"schematic(
    ports = [
        inp("a", at = (2, 10)),
        out("y", at = (30, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "X1": instance(child("leg"), at = (10, 10)),
        "X2": instance(child("optional_leg"), at = (22, 10)),
    },
    wires = [
        wire("a", [port("a"), "X1.inp"]),
        wire("mid", ["X1.out", "X2.inp"]),
        wire("y", ["X2.out", port("y")]),
    ],
    labels = [
        label("vdd", at = "X1.vdd"),
        label("vss", at = "X1.vss"),
        label("vdd", at = "X2.vdd"),
        label("vss", at = "X2.vss"),
    ],
)
"#;
    let sym_ports = vec![
        schematic_geometry::PortSpec::new(
            "inp",
            schematic_geometry::PortDirection::Input,
            schematic_geometry::PortRole::Signal,
        ),
        schematic_geometry::PortSpec::new(
            "out",
            schematic_geometry::PortDirection::Output,
            schematic_geometry::PortRole::Signal,
        ),
        schematic_geometry::PortSpec::new(
            "vdd",
            schematic_geometry::PortDirection::Inout,
            schematic_geometry::PortRole::Supply,
        ),
        schematic_geometry::PortSpec::new(
            "vss",
            schematic_geometry::PortDirection::Inout,
            schematic_geometry::PortRole::Ground,
        ),
    ];
    let sym_a = schematic_geometry::build_outline(
        &schematic_geometry::OutlineSpec {
            kind: schematic_geometry::OutlineKind::Triangle,
            left: vec![Some("inp".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: Some((6, 6)),
            label: Some("CS".into()),
            ..Default::default()
        },
        &sym_ports,
    )
    .expect("sym_a");
    let sym_b = schematic_geometry::build_outline(
        &schematic_geometry::OutlineSpec {
            kind: schematic_geometry::OutlineKind::Triangle,
            left: vec![Some("inp".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: Some((6, 6)),
            label: Some("XX".into()),
            ..Default::default()
        },
        &sym_ports,
    )
    .expect("sym_b");

    // Both fields map to the exact same compiled `leg` module name.
    let mut children = BTreeMap::new();
    children.insert("leg".to_string(), leg_package());
    children.insert("optional_leg".to_string(), leg_package());
    let mut child_symbols = BTreeMap::new();
    child_symbols.insert("leg".to_string(), sym_a);
    child_symbols.insert("optional_leg".to_string(), sym_b);

    let inputs = Inputs::new(
        "blocks/top/top.schi",
        parent.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(child_symbols);
    let out = declare_with_scene(&inputs)
        .expect("electrically identical children with different symbols resolve cleanly");
    assert_eq!(out.scene.parts.len(), 2);
    assert_ne!(out.scene.parts[0].symbol_id, out.scene.parts[1].symbol_id);
    let find_sym = |id: &str| {
        out.scene
            .symbols
            .iter()
            .find(|ns| ns.id == id)
            .and_then(|ns| ns.symbol.as_option())
            .expect("symbol present in scene")
    };
    let sym0 = find_sym(&out.scene.parts[0].symbol_id);
    let sym1 = find_sym(&out.scene.parts[1].symbol_id);
    assert_eq!(sym0.texts[0].text, "CS");
    assert_eq!(sym1.texts[0].text, "XX");
}

#[test]
fn convert_preserves_complementary_sheets_when_conditions() {
    let multi_sheet = r#"is_doubled = p().doubled

schematic(
    ports = [
        inp("a"),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing = [
        sheet(
            r"""
               [vdd]
                 |
                 s
           [a]--gMPb--[vdd]
                 d
                 *---aR1b---[vss]
                 |   body
                [y]   |
                    [vss]
""",
            when = not is_doubled,
        ),
        sheet(
            r"""
               [vdd]
                 |
                 s
           [a]--gMPb--[vdd]
                 d
                 *---bR1a---[vss]
                 |   body
                [y]   |
                    [vss]
""",
            when = is_doubled,
        ),
    ],
    parts = {
        "MP": pmos("core", w = 2000, l = 500),
        "R1": resistor("poly_high", l = 5000),
    },
)
"#;
    let params_with = |doubled: bool| {
        let mut msg = empty_parameters();
        // Field 9 (`doubled`, varint bool): tag (9 << 3) | 0 = 0x48.
        msg.merge(&[0x48, u8::from(doubled)])
            .expect("merge doubled field");
        msg
    };

    let children = BTreeMap::new();
    let ascii_base = Inputs::new(
        "blocks/swap/swap.schi",
        multi_sheet.to_string(),
        params_with(false),
        &children,
    )
    .unwrap();
    let ascii_swapped = Inputs::new(
        "blocks/swap/swap.schi",
        multi_sheet.to_string(),
        params_with(true),
        &children,
    )
    .unwrap();
    let ascii_base_decl = declare(&ascii_base).expect("ASCII base valid");
    let ascii_swapped_decl = declare(&ascii_swapped).expect("ASCII swapped valid");

    // Convert using the base parameters only.
    let converted = convert(&ascii_base).expect("convert multi-sheet ASCII");

    for (doubled, expected) in [(false, ascii_base_decl), (true, ascii_swapped_decl)] {
        let geom_inputs = Inputs::new(
            "blocks/swap/swap.schi",
            converted.clone(),
            params_with(doubled),
            &children,
        )
        .unwrap();
        let geom_out =
            declare_with_scene(&geom_inputs).expect("converted variant resolves cleanly");
        assert_eq!(geom_out.declarations.parts.len(), expected.parts.len());
        for (gp, ap) in geom_out.declarations.parts.iter().zip(&expected.parts) {
            let mut g = gp.clone();
            let mut a = ap.clone();
            g.place = Default::default();
            a.place = Default::default();
            assert_eq!(g, a, "mismatch for doubled={doubled} on part {}", g.name);
        }
    }
}

#[test]
fn convert_places_large_child_symbols_without_overlap_and_refuses_overflow() {
    let chain_ascii = r#"schematic(
    ports = [
        inp("a"),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing = r"""
           [vdd]              [vdd]
             |                  |
            vdd                vdd
    [a]--inpX1out---[mid]---inpX2out--[y]
            vss                vss
             |                  |
           [vss]              [vss]
""",
    parts = {
        "X1": instance(child("leg")),
        "X2": instance(child("leg")),
    },
)
"#;
    let sym_ports = vec![
        schematic_geometry::PortSpec::new(
            "inp",
            schematic_geometry::PortDirection::Input,
            schematic_geometry::PortRole::Signal,
        ),
        schematic_geometry::PortSpec::new(
            "out",
            schematic_geometry::PortDirection::Output,
            schematic_geometry::PortRole::Signal,
        ),
        schematic_geometry::PortSpec::new(
            "vdd",
            schematic_geometry::PortDirection::Inout,
            schematic_geometry::PortRole::Supply,
        ),
        schematic_geometry::PortSpec::new(
            "vss",
            schematic_geometry::PortDirection::Inout,
            schematic_geometry::PortRole::Ground,
        ),
    ];
    let big_sym = schematic_geometry::build_outline(
        &schematic_geometry::OutlineSpec {
            kind: schematic_geometry::OutlineKind::Box,
            left: vec![Some("inp".into())],
            right: vec![Some("out".into())],
            top: vec![Some("vdd".into())],
            bottom: vec![Some("vss".into())],
            size: Some((1000, 1000)),
            ..Default::default()
        },
        &sym_ports,
    )
    .expect("1000x1000 symbol builds");

    let mut children = BTreeMap::new();
    children.insert("leg".to_string(), leg_package());
    let mut child_symbols = BTreeMap::new();
    child_symbols.insert("leg".to_string(), big_sym);

    let ascii_inputs = Inputs::new(
        "blocks/chain/chain.schi",
        chain_ascii.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(child_symbols);
    let converted = convert(&ascii_inputs).expect("1000x1000 child symbol converts cleanly");
    let geom_inputs = Inputs::new(
        "blocks/chain/chain.schi",
        converted,
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(ascii_inputs.child_symbols().clone());
    declare_with_scene(&geom_inputs).expect("converted 1000x1000 schematic passes overlap checks");

    // Huge symbol near i32::MAX cannot place two instances without overflow ->
    // convert returns an error instead of overlapping or panicking.
    let huge_sym = schematic_geometry::drawn(
        schematic_geometry::GridPoint::new(-1_000_000_000, -1_000_000_000),
        schematic_geometry::GridPoint::new(1_000_000_000, 1_000_000_000),
        &[
            schematic_geometry::SymbolPinSpec::new(
                "inp",
                schematic_geometry::GridPoint::new(-1_000_000_000, 0),
                "left",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "out",
                schematic_geometry::GridPoint::new(1_000_000_000, 0),
                "right",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "vdd",
                schematic_geometry::GridPoint::new(0, -1_000_000_000),
                "up",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "vss",
                schematic_geometry::GridPoint::new(0, 1_000_000_000),
                "down",
            ),
        ],
        "",
        Some(&["inp", "out", "vdd", "vss"]),
    )
    .expect("huge symbol builds");
    let mut overflow_symbols = BTreeMap::new();
    overflow_symbols.insert("leg".to_string(), huge_sym);
    let overflow_inputs = Inputs::new(
        "blocks/chain/chain.schi",
        chain_ascii.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(overflow_symbols);
    let errs = convert(&overflow_inputs).unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("could not place")),
        "expected placement exhaustion error, got {errs:?}"
    );

    // Wide symbols (2,000,000,000 x 1,000) overflow the right shelf, so
    // convert stacks them vertically via the below-shelf fallback and passes
    // full scene validation.
    let wide_sym = schematic_geometry::drawn(
        schematic_geometry::GridPoint::new(-1_000_000_000, -500),
        schematic_geometry::GridPoint::new(1_000_000_000, 500),
        &[
            schematic_geometry::SymbolPinSpec::new(
                "inp",
                schematic_geometry::GridPoint::new(-1_000_000_000, 0),
                "left",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "out",
                schematic_geometry::GridPoint::new(1_000_000_000, 0),
                "right",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "vdd",
                schematic_geometry::GridPoint::new(0, -500),
                "up",
            ),
            schematic_geometry::SymbolPinSpec::new(
                "vss",
                schematic_geometry::GridPoint::new(0, 500),
                "down",
            ),
        ],
        "",
        Some(&["inp", "out", "vdd", "vss"]),
    )
    .expect("wide symbol builds");
    let mut wide_symbols = BTreeMap::new();
    wide_symbols.insert("leg".to_string(), wide_sym);
    let wide_inputs = Inputs::new(
        "blocks/chain/chain.schi",
        chain_ascii.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(wide_symbols);
    let converted_wide = convert(&wide_inputs).expect("wide child symbols stack vertically");
    let geom_wide = Inputs::new(
        "blocks/chain/chain.schi",
        converted_wide,
        empty_parameters(),
        &children,
    )
    .unwrap()
    .with_child_symbols(wide_inputs.child_symbols().clone());
    declare_with_scene(&geom_wide).expect("vertically stacked wide symbols pass scene checks");
}

#[test]
fn convert_preserves_anonymous_nets_refuses_missing_absent_child_and_keeps_dead_when() {
    // 1. Anonymous net on active sheet keeps canonical `<element>.<pin>` name
    // referenced by intents such as `speed_critical("D1.c")`.
    let anon_net_schi = r#"schematic(
    ports = [
        inp("a"),
        out("y"),
        ground("vss"),
    ],
    drawing = r"""
    [a]---aD1c---aR1b---[y]
                 body
                  |
                [vss]
""",
    parts = {
        "D1": diode("ndiode", w = 1000, l = 1000),
        "R1": resistor("poly_high", l = 5000),
    },
    intents = [
        speed_critical("D1.c"),
    ],
)
"#;
    let empty_children = BTreeMap::new();
    let anon_inputs = Inputs::new(
        "blocks/anon/anon.schi",
        anon_net_schi.to_string(),
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    let converted_anon = convert(&anon_inputs).expect("convert anonymous net schematic");
    assert!(
        converted_anon.contains("label(\"D1.c\""),
        "expected canonical anonymous net `D1.c`, got:\n{converted_anon}"
    );
    let geom_anon = Inputs::new(
        "blocks/anon/anon.schi",
        converted_anon,
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    declare_with_scene(&geom_anon).expect("converted anonymous net + intent compiles cleanly");

    // 2. Absent positional child instance without its child package is refused
    // instead of guessing positional pin names `a`/`b`.
    let absent_child_schi = r#"use_leg = p().doubled

schematic(
    ports = [
        inp("a"),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing = [
        sheet(
            r"""
    [a]---aR1b---[y]
          body
           |
         [vss]
    [vdd]---aR2b---[vss]
            body
             |
           [vss]
""",
            when = not use_leg,
        ),
        sheet(
            r"""
    X1([a] [y] [vdd] [vss])
""",
            when = use_leg,
        ),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000, when = not use_leg),
        "R2": resistor("poly_high", l = 5000, when = not use_leg),
        "X1": instance(child("leg"), when = use_leg),
    },
)
"#;
    let missing_child_inputs = Inputs::new(
        "blocks/absent/absent.schi",
        absent_child_schi.to_string(),
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    let errs = convert(&missing_child_inputs).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("without child package `leg`")),
        "expected missing absent child error, got {errs:?}"
    );

    // 3. Contradictory `when = dead and not dead` on a sheet keeps the `dead`
    // formula bound so the converted file still reads and compiles cleanly.
    let dead_when_schi = r#"dead = p().doubled

schematic(
    ports = [
        inp("a"),
        out("y"),
        ground("vss"),
    ],
    drawing = [
        sheet(
            r"""
    [a]---aR1b---[y]
          body
           |
         [vss]
""",
        ),
        sheet(
            r"""
    [a]---bR1a---[y]
          body
           |
         [vss]
""",
            when = dead and not dead,
        ),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000),
    },
)
"#;
    let dead_inputs = Inputs::new(
        "blocks/dead/dead.schi",
        dead_when_schi.to_string(),
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    let converted_dead = convert(&dead_inputs).expect("convert dead-when schematic");
    let geom_dead = Inputs::new(
        "blocks/dead/dead.schi",
        converted_dead,
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    declare_with_scene(&geom_dead).expect("converted dead-when schematic compiles cleanly");

    // 4. A pinless sheet whose sole `when` references a formula (`dead_empty`)
    // prunes that now-unreferenced formula (and any helper it solely depends
    // on) so conversion succeeds and the output reads cleanly.
    let pinless_dead_schi = r#"dead_helper = p().doubled
dead_empty = dead_helper

schematic(
    ports = [
        inp("a"),
        out("y"),
        ground("vss"),
    ],
    drawing = [
        sheet(
            r"""
    [a]---aR1b---[y]
          body
           |
         [vss]
""",
        ),
        sheet(
            r"""
    [a]
""",
            when = dead_empty and not dead_empty,
        ),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000),
    },
)
"#;
    let pinless_inputs = Inputs::new(
        "blocks/pinless/pinless.schi",
        pinless_dead_schi.to_string(),
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    let converted_pinless = convert(&pinless_inputs).expect("convert pinless dead-when schematic");
    assert!(
        !converted_pinless.contains("dead_empty"),
        "expected unused formula to be pruned:\n{converted_pinless}"
    );
    assert!(
        !converted_pinless.contains("dead_helper"),
        "expected transitively unused helper to be pruned:\n{converted_pinless}"
    );
    let geom_pinless = Inputs::new(
        "blocks/pinless/pinless.schi",
        converted_pinless,
        empty_parameters(),
        &empty_children,
    )
    .unwrap();
    declare_with_scene(&geom_pinless).expect("converted pinless schematic compiles cleanly");
}
