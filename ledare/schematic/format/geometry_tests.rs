// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for geometry `.schi` reading, formatting, symbols, `declare`,
//! `declare_with_scene`, `shift`, and `places`
//! (proposals/done/schematic_geometry.md, Steps 3 & 6).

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
        left = [port("a")],
        right = [port("y")],
        top = [port("vdd")],
        bottom = [port("vss")],
        size = (6, 6),
        label = "INV",
    ),
    parts = {
        "MP": pmos("core", w = 2000, l = 500, at = (10, 6)),
        "MN": nmos("core", w = 1000, l = 500, at = (10, 14)),
    },
    wires = [
        wire(net("a"), [port("a"), x(6), term("MP.g")]),
        wire(net("a"), [(6, 10), term("MN.g")]),
        wire(net("y"), [term("MP.d"), term("MN.d")]),
        wire(net("y"), [(10, 10), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = term("MP.s")),
        label(net("vdd"), at = term("MP.b")),
        label(net("vss"), at = term("MN.s")),
        label(net("vss"), at = term("MN.b")),
    ],
    doc = "A CMOS inverter in geometry form.",
)
"#;

#[test]
fn geometry_roundtrip_and_canonical_formatting() {
    let schema = test_schema();
    let doc = read(GEOMETRY_INV, &schema).expect("geometry inverter reads cleanly");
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
        label(net("a"), at = term("MP.g"), side = None),
        label(net("y"), at = term("MP.d"), side = "right"),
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
        inp("a", at = term("R1.a")),
        out("y", at = term("R1.b")),
        ground("vss"),
    ],
    symbol = drawn(
        box = ((-2, -2), (2, 2)),
        pins = {
            port("a"): symbol_pin((-2, 0), "left"),
            port("y"): symbol_pin((2, 0), "right"),
            port("vss"): symbol_pin((0, 2), "down"),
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
        label(net("vss"), at = term("R1.body")),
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
fn refuses_legacy_drawing_and_sheet() {
    let schema = test_schema();
    assert!(read(GEOMETRY_INV, &schema).is_ok());

    let with_drawing =
        GEOMETRY_INV.replacen("    parts = {\n", "    drawing = \"\",\n    parts = {\n", 1);
    let errs = read(&with_drawing, &schema).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`schematic` takes no `drawing`")),
        "expected unknown keyword `drawing`, got {errs:?}"
    );

    let with_sheet = GEOMETRY_INV.replacen(
        "    parts = {\n",
        "    parts = {\n        \"EXTRA\": sheet(\"\"),\n",
        1,
    );
    let errs = read(&with_sheet, &schema).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("unknown word `sheet`")),
        "expected unknown word `sheet`, got {errs:?}"
    );
}

#[test]
fn refuses_side_on_supply_and_ground_labels() {
    let schema = test_schema();
    let text = r#"schematic(
    ports = [
        inp("a", at = term("R1.a")),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label(net("vdd"), at = term("R1.b"), side = "right"),
        label(net("vss"), at = term("R1.body"), side = "left"),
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
        inp("a", at = term("R1.a")),
        out("y", at = term("R1.b")),
        ground("vss"),
    ],
    symbol = box(
        left = [port("a")],
        right = [port("y")],
        size = (5, 4),
    ),
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label(net("vss"), at = term("R1.body")),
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
        inp("a", at = term("R1.a")),
        out("y", at = term("R1.b")),
        ground("vss"),
    ],
    symbol = drawn(
        box = ((-2, -2), (2, 2)),
        pins = {
            port("a"): symbol_pin((-2, 0), "left"),
            port("y"): symbol_pin((2, 0), "right"),
            port("vss"): symbol_pin((0, 2), "down"),
        },
        art = r"""
            <script>alert(1)</script>
        """,
    ),
    parts = {
        "R1": resistor("poly_high", l = 5000, at = (10, 8)),
    },
    labels = [
        label(net("vss"), at = term("R1.body")),
    ],
)
"#;
    let errs = read(bad_art, &schema).unwrap_err();
    assert!(!errs.is_empty(), "disallowed SVG element must be refused");
}

#[test]
fn declare_and_scene_preserve_canonical_pmos_terminal_order() {
    let children = BTreeMap::new();
    let geom_inputs = Inputs::new(
        "blocks/inv/inv.schi",
        GEOMETRY_INV.to_string(),
        empty_parameters(),
        &children,
    )
    .expect("geom inputs");

    let geom_decl = declare(&geom_inputs).expect("declare geometry");
    assert_eq!(geom_decl.ports.len(), 4);
    assert_eq!(geom_decl.parts.len(), 2);
    assert_eq!(geom_decl.parts[0].name, "MN");
    assert_eq!(geom_decl.parts[1].name, "MP");
    let mp_connections: Vec<(&str, &str)> = match geom_decl.parts[1].part.as_ref().unwrap() {
        declarations_rust_proto::ledare::procedural::part::Part::Device(dev) => dev
            .connections
            .iter()
            .map(|c| (c.name.as_str(), c.net.as_str()))
            .collect(),
        _ => panic!("expected device"),
    };
    assert_eq!(
        mp_connections,
        vec![("d", "y"), ("g", "a"), ("s", "vdd"), ("b", "vdd")]
    );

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
}

#[test]
fn declare_with_scene_refuses_overlapping_parts() {
    let overlapping = r#"schematic(
    ports = [
        inp("a"),
        out("y"),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "MP": pmos("core", w = 2000, l = 500, at = (10, 10)),
        "MN": nmos("core", w = 1000, l = 500, at = (10, 10)),
    },
    labels = [
        label(net("a"), at = term("MP.g")),
        label(net("a"), at = term("MN.g")),
        label(net("y"), at = term("MP.d")),
        label(net("y"), at = term("MN.d")),
        label(net("vdd"), at = term("MP.s")),
        label(net("vdd"), at = term("MP.b")),
        label(net("vss"), at = term("MN.s")),
        label(net("vss"), at = term("MN.b")),
    ],
)
"#;
    let children = BTreeMap::new();
    let inputs = Inputs::new(
        "blocks/inv/inv.schi",
        overlapping.to_string(),
        empty_parameters(),
        &children,
    )
    .unwrap();
    let errs = declare_with_scene(&inputs).unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("overlap")),
        "expected overlap refusal, got {errs:?}"
    );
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
        wire(net("a"), [port("a"), term("R1.a")]),
        wire(net("y"), [term("R1.b"), y(10), port("y")]),
        wire(net("y"), [term("C1.a"), y(10)], when = add_cap),
    ],
    labels = [
        label(net("vss"), at = term("R1.body")),
        label(net("vss"), at = term("C1.b"), when = add_cap),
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
    assert!(shifted.contains("wire(net(\"y\"), [(14, 10), port(\"y\")])"));

    // Negative result is refused.
    let neg_err = shift(GEOMETRY_INV, Axis::X, 0, -5).unwrap_err();
    assert!(neg_err.iter().any(|d| d.message.contains("negative")));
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
        wire(net("a"), [port("a"), port("X1.inp")]),
        wire(net("y"), [port("X1.out"), x(16), x(18), (20, 14)]),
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
        wire(net("a"), [port("a"), term("M1.g")]),
        wire(net("y"), [term("R1.b"), term("M1.d")]),
        wire(net("y"), [(10, 10), port("y")]),
        wire(net("y"), [term("C1.a"), y(10)]),
    ],
    labels = [
        label(net("vdd"), at = term("R1.a")),
        label(net("vss"), at = term("R1.body")),
        label(net("vss"), at = term("M1.s")),
        label(net("vss"), at = term("M1.b")),
        label(net("vss"), at = term("C1.b")),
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
        wire(net("a"), [port("a"), port("X1.inp")]),
        wire(net("mid"), [port("X1.out"), port("X2.inp")]),
        wire(net("y"), [port("X2.out"), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = port("X1.vdd")),
        label(net("vss"), at = port("X1.vss")),
        label(net("vdd"), at = port("X2.vdd")),
        label(net("vss"), at = port("X2.vss")),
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
fn geometry_port_groups_declare_shift_and_places_preserve_members() {
    let grouped = r#"schematic(
    ports = [
        port_group(
            "io",
            [
                inp("a", at = (4, 10)),
                out("y", at = (18, 10)),
            ],
        ),
        supply("vdd"),
        ground("vss"),
    ],
    symbol = triangle(
        left = [port("a")],
        right = [port("y")],
        top = [port("vdd")],
        bottom = [port("vss")],
        size = (6, 6),
        label = "INV",
    ),
    parts = {
        "MP": pmos("core", w = 2000, l = 500, at = (10, 6)),
        "MN": nmos("core", w = 1000, l = 500, at = (10, 14)),
    },
    wires = [
        wire(net("a"), [port("a"), x(6), term("MP.g")]),
        wire(net("a"), [(6, 10), term("MN.g")]),
        wire(net("y"), [term("MP.d"), term("MN.d")]),
        wire(net("y"), [(10, 10), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = term("MP.s")),
        label(net("vdd"), at = term("MP.b")),
        label(net("vss"), at = term("MN.s")),
        label(net("vss"), at = term("MN.b")),
    ],
)
"#;
    let inputs = Inputs::new(
        "blocks/inv/inv.schi",
        grouped.to_string(),
        empty_parameters(),
        &BTreeMap::new(),
    )
    .unwrap();
    let declared = declare_with_scene(&inputs).expect("grouped geometry declares");
    assert_eq!(declared.declarations.ports.len(), 4);
    assert_eq!(declared.declarations.ports[0].port.name, "a");
    assert_eq!(declared.declarations.ports[0].port.group, "io");
    assert_eq!(declared.declarations.ports[0].place.call.line, 6);
    assert_eq!(declared.declarations.ports[1].port.name, "y");
    assert_eq!(declared.declarations.ports[1].port.group, "io");
    assert_eq!(declared.declarations.ports[1].place.call.line, 7);
    assert_eq!(declared.declarations.ports[2].port.group, "");
    assert_eq!(declared.declarations.ports[3].port.group, "");
    assert_eq!(declared.declarations.port_groups.len(), 1);
    assert_eq!(declared.declarations.port_groups[0].name, "io");
    assert_eq!(declared.declarations.port_groups[0].place.call.line, 3);
    assert_eq!(declared.symbol.pins.len(), 4);

    // `shift` shifts `at = (x, y)` on ports inside a port_group too.
    let shifted = shift(grouped, Axis::X, 10, 4).expect("shift succeeds");
    assert!(shifted.contains("inp(\"a\", at = (4, 10))"), "{shifted}");
    assert!(shifted.contains("out(\"y\", at = (22, 10))"), "{shifted}");

    // `places` includes grouped ports cleanly.
    let report = places(&inputs).expect("places succeeds");
    assert!(report.contains("  inp a at (4, 10)"), "{report}");
    assert!(report.contains("  out y at (18, 10)"), "{report}");
}

#[test]
fn geometry_differential_pair_declares_without_requiring_mirrored_drawing() {
    let text = r#"schematic(
    ports = [
        inp("inp", at = (4, 10)),
        inp("inn", at = (4, 18)),
        out("outp", at = (26, 6)),
        out("outn", at = (26, 14)),
        ground("vss"),
    ],
    parts = {
        "M1": nmos("core", w = 1200, l = 500, at = (12, 10)),
        "M2": nmos("core", w = 1000, l = 500, at = (18, 18)),
    },
    wires = [
        wire(net("inp"), [port("inp"), term("M1.g")]),
        wire(net("inn"), [port("inn"), term("M2.g")]),
        wire(net("outp"), [term("M1.d"), y(6), port("outp")]),
        wire(net("outn"), [term("M2.d"), y(14), port("outn")]),
        wire(net("tail"), [term("M1.s"), y(22), term("M2.s")]),
    ],
    labels = [
        label(net("vss"), at = term("M1.b")),
        label(net("vss"), at = term("M2.b")),
    ],
    intents = [
        differential_pair(part("M1"), part("M2")),
    ],
)
"#;
    let inputs = Inputs::new(
        "blocks/pair/pair.schi",
        text.to_string(),
        empty_parameters(),
        &BTreeMap::new(),
    )
    .unwrap();
    let declared = declare_with_scene(&inputs)
        .expect("differential_pair imposes no mirror alignment on the schematic drawing");
    assert_eq!(declared.declarations.intents.len(), 1);
    let intent = declared.declarations.intents[0]
        .intent
        .as_ref()
        .expect("declared intent");
    assert!(
        matches!(
            intent,
            declarations_rust_proto::ledare::procedural::declared_intent::Intent::DifferentialPair(pair)
                if pair.a == "M1" && pair.b == "M2"
        ),
        "unexpected intent: {intent:?}"
    );
}
