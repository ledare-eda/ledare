// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of reading, printing, evaluating and resolving, on
//! stick_test.proto's parameters, of what `resolve` judges of the symmetry
//! statements, and of the facts of the matched groups. Each rule of
//! reading's diagnostic is fixtures_test's, in fixtures_golden.commented.txt. The
//! schema and the diagnostics are the crate `formulas`' and its tests'.

use formulas::print::quote;

use super::*;

/// The tests' block's module, "blk", of `nets`, which a diagram's nets are
/// among.
fn schematic(nets: &[&str]) -> circuit_rust_proto::ledare::Module {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    Module {
        name: "blk".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    let pdks = [Pdk::new("sky130A"), Pdk::new("gf180mcuD")];
    Schema::new(&pool, "ledare.stick_test.StickTestParameters", &pdks).unwrap()
}

/// A file of `formulas` and a layout of one frame whose statements are
/// `statements`.
fn file(formulas: &str, statements: &str) -> String {
    let blank = if formulas.is_empty() { "" } else { "\n" };
    format!(
        "{formulas}{blank}layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\"),
                right_end(top),
            ],
            rows = [
                top := rail(\"vss\", vss),
            ],
        ),
    ],
    statements = [
{statements}    ],
)
"
    )
}

fn messages(text: &str) -> Vec<String> {
    match read(text, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// The Debug text of `document` without its text ranges.
fn without_ranges(document: &Document) -> String {
    let text = format!("{document:?}");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '@' && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn formulas_type() {
    let typed = [
        "x = p().count + 1 > 0\n",
        "x = p().unit.fingers * p().unit.multiplier % 2 == 1\n",
        "x = p().crossing == \"four_tracks\"\n",
        "x = {\"four_tracks\": 1, \"three_levels\": 2}[p().crossing] > 0\n",
        "x = pdk() == \"sky130A\" or p().doubled\n",
        "x = not p().doubled and -p().gap < 0\n",
        "x = p().label == \"a\"\n",
        "x = p().width == None\n",
    ];
    for formulas in typed {
        let text = file(formulas, "        require(x, why = \"w\"),\n");
        assert_eq!(messages(&text), Vec::<String>::new(), "{formulas}");
    }
}

#[test]
fn a_test_of_none_narrows() {
    let narrowed = [
        "p().width == None or p().width > 0",
        "p().width != None and p().width > 0",
        "not (p().width == None) and p().width > 0",
        "p().width > 0 if p().width != None else True",
        "True if p().width == None else p().width > 0",
    ];
    for test in narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text), Vec::<String>::new(), "{test}");
    }
    let not_narrowed = [
        "p().width == None and p().width > 0",
        "p().width > 0 or p().width == None",
        "p().width != None or p().width > 0",
    ];
    for test in not_narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text).len(), 1, "{test}");
    }
}

#[test]
fn print_reads_back_to_the_same_document() {
    let text = file(
        "a = p().count\nb = (a + 1) * 2 - -a\n",
        "        require(b > 0 and (a == 1 or not p().doubled), why = \"w\"),\n",
    );
    let schema = schema();
    let document = read(&text, &schema).unwrap();
    let printed = print(&document);
    assert_eq!(printed, text);
    assert_eq!(
        without_ranges(&read(&printed, &schema).unwrap()),
        without_ranges(&document)
    );
}

#[test]
fn print_writes_the_canonical_text() {
    let text = "layout(frames=[frame(columns=[left_end(top), vss:=column('vss', \
                to=['top','bottom']), right_end(top)], rows=[top:=rail('vss', via(vss))], \
                straps=[], symmetry=[mirror_x(columns={vss: vss})])])";
    let expected = "layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\", to = [\"top\", \"bottom\"]),
                right_end(top),
            ],
            rows = [
                top := rail(\"vss\", vss),
            ],
            symmetry = [
                mirror_x(columns = {vss: vss}),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    assert_eq!(print(&document), expected);
    assert_eq!(format(text).unwrap(), expected);
}

#[test]
fn the_file_comment_precedes_the_note_and_stays_out_of_derived_sources() {
    let body = format!("\"\"\"Diagram note.\"\"\"\n\n{}", file("", ""));
    let text = format!("\n  #Reference layout \t\n\n#  Drawn by hand.\n{body}");
    let schema = schema();
    let document = read(&text, &schema).unwrap();
    assert_eq!(
        document.file_comment,
        ["Reference layout", " Drawn by hand."]
    );
    assert_eq!(document.note.as_ref().unwrap().value, "Diagram note.");
    let expected = format!(
        "# Reference layout\n#  Drawn by hand.\n\n{}",
        format(&body).unwrap(),
    );
    assert_eq!(print(&document), expected);
    assert_eq!(format(&text), Ok(expected.clone()));
    assert_eq!(format(&expected), Ok(expected));
    let without_comment = read(&body, &schema).unwrap();
    assert_eq!(
        crate::print::derived(&document, None),
        crate::print::derived(&without_comment, None)
    );
}

#[test]
fn print_breaks_what_does_not_fit() {
    let long = "x".repeat(60);
    let text = file(
        &format!(
            "{long} = p().count == 1 and p().doubled and p().gap > 2 and p().unit.fingers > 1\n"
        ),
        &format!("        require({long}, why = \"w\"),\n"),
    );
    let printed = print(&read(&text, &schema()).unwrap());
    assert!(printed.starts_with(&format!(
        "{long} = (\n    p().count == 1\n    and p().doubled\n    and p().gap > 2\n    and \
         p().unit.fingers > 1\n)\n"
    )));
}

#[test]
fn string_escapes_decode_hex_octal_and_unicode_values() {
    let text = file(
        "",
        "        require(True, why = \"\\ufffd \\u00e9 \\\\ud800\"),\n        \
         require(True, why = r\"\\ud800\"),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let why: Vec<&str> = document
        .layout
        .statements
        .iter()
        .map(|statement| statement.entry.why.as_ref().unwrap().value.as_str())
        .collect();
    assert_eq!(why, ["\u{fffd} \u{e9} \\ud800", "\\ud800"]);
}

fn pool() -> std::sync::Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    std::sync::Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

/// The parameters message with no field set.
fn unset() -> DynamicMessage {
    DynamicMessage::new_by_name(pool(), "ledare.stick_test.StickTestParameters").unwrap()
}

#[test]
fn a_variant_of_another_block_is_refused() {
    let document = read(&file("", ""), &schema()).unwrap();
    let messages = |result: Result<Values, Vec<Diagnostic>>| -> Vec<String> {
        result.unwrap_err().into_iter().map(|d| d.message).collect()
    };
    assert_eq!(
        messages(evaluate(&document, &unset(), Pdk::new("ihp-sg13g2"))),
        ["the diagram's block has no PDK \"ihp-sg13g2\": its PDKs are gf180mcuD, sky130A"]
    );
    let size = DynamicMessage::new_by_name(pool(), "ledare.MosfetSize").unwrap();
    assert_eq!(
        messages(evaluate(&document, &size, Pdk::new("sky130A"))),
        [
            "the parameters are a `ledare.MosfetSize`, where the diagram's block's are a \
             `ledare.stick_test.StickTestParameters`"
        ]
    );
}

#[test]
fn values_are_typed_by_their_positions() {
    let text = file(
        "gf180 = pdk() == \"gf180mcuD\"\n",
        "        min_width([\"vss\"], p().width, layers = [\"m2\"] if gf180 else None),\n        \
         least_gap(top, top, p().count * 10, when = gf180),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let values = evaluate(&document, &unset(), Pdk::new("sky130A")).unwrap();
    let StatementKind::Width {
        nets,
        value,
        layers,
    } = &document.layout.statements[0].kind
    else {
        panic!("a width");
    };
    assert_eq!(values.get(nets).unwrap().value, ["vss"]);
    assert_eq!(values.get(nets).unwrap().source, Source::Literal);
    let width = values.get(value).unwrap();
    assert_eq!(width.value, None);
    assert_eq!(width.source, Source::Parameter(vec!["width".to_string()]));
    let layers = values.get(layers.as_ref().unwrap()).unwrap();
    assert_eq!(layers.value, None);
    assert_eq!(layers.source, Source::Computation);
    // The gap doesn't exist on sky130A, so its length has no value; on
    // gf180mcuD it is the unset count's default, 2, times 10.
    let StatementKind::LeastGap { length, .. } = &document.layout.statements[1].kind else {
        panic!("a gap");
    };
    assert_eq!(values.get(length), None);
    let values = evaluate(&document, &unset(), Pdk::new("gf180mcuD")).unwrap();
    assert_eq!(values.get(length).unwrap().value, Some(20));
    assert_eq!(values.formula("gf180").unwrap().value, Value::Bool(true));
}

#[test]
fn when_holds_where_each_switch_does() {
    let text = file(
        "gf180 = pdk() == \"gf180mcuD\"\nbroken = p().count // 0 == 1\n",
        "        require(True, why = \"a\", when = gf180 and not broken),\n        \
         require(True, why = \"b\", when = not gf180 and broken),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let switches = switches(&document, &unset(), Pdk::new("sky130A"));
    assert_eq!(switches.get("gf180"), Some(false));
    assert_eq!(switches.get("broken"), None);
    let exists: Vec<Option<bool>> = document
        .layout
        .statements
        .iter()
        .map(|statement| switches.exists(statement.entry.when.as_ref()))
        .collect();
    // False and unknown is false; true and unknown is unknown.
    assert_eq!(exists, [Some(false), None]);
}

#[test]
fn a_test_of_an_optional_message_narrows_its_formula_and_a_when_narrows_nothing() {
    // A formula tests whether the message is set, and reads its fields on
    // the right of an `and` that tests it.
    let text = file(
        "set = p().spare != None\nmany = p().spare != None and p().spare.fingers > 1\n",
        "        require(many, why = \"a\", when = set),\n",
    );
    assert!(read(&text, &schema()).is_ok());
    // A diagram's `when` says nothing of what its entry reads.
    let text = file(
        "set = p().spare != None\n",
        "        require(p().spare.fingers > 1, why = \"a\", when = set),\n",
    );
    let messages: Vec<String> = read(&text, &schema())
        .unwrap_err()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        [
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of it \
             where a test says that it is set, as on the right of `p().spare != None and ...`"
        ]
    );
}

#[test]
fn a_row_of_a_capacitor_resolves_to_the_side_of_its_contacts() {
    let text = "side = \"left\" if pdk() == \"gf180mcuD\" else \"right\"

layout(
    frames = [
        frame(
            columns = [
                left_end(top, cap),
                right_end(top, cap),
            ],
            rows = [
                top := rail(\"vss\"),
                cap := capacitors(\"C1\", contacts = side),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let devices = [(
        "C1".to_string(),
        Device {
            kind: DeviceKind::Capacitor,
            terminals: [("a", "out"), ("b", "vss")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    )];
    let facts = Facts {
        module: schematic(&["out", "vss"]),
        devices: devices.into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    for (pdk, side) in [
        ("gf180mcuD", variant::Edge::Left),
        ("sky130A", variant::Edge::Right),
    ] {
        let pdk = Pdk::new(pdk);
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let found: Vec<variant::Edge> = variant
            .things
            .iter()
            .filter_map(|thing| match &thing.def {
                variant::Def::Capacitors(c) => Some(c.contacts),
                _ => None,
            })
            .collect();
        assert_eq!(found, [side]);
    }
}

#[test]
fn the_variant_carries_the_pairs_that_the_written_order_binds() {
    // `a` and `c` overlap in height, on m3 and at t1 on m2, and so do `b`
    // and `d` at t2; `f`, from edge to edge, overlaps each on m3. t1's,
    // t2's and t3's wires are all on m2, so each two of the tracks are
    // bound, t3's, of one column, though it passes neither. `a` reaches
    // `top` within its ends, and `f` both bands right of theirs.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                a := column(\"x\", to = \"top\"),
                b := column(\"y\"),
                c := column(\"x\"),
                d := column(\"y\"),
                right_end(top, bottom),
                e := column(\"z\"),
                f := column(\"z\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                top := rail(\"vss\"),
                t1 := track(wire(\"x\", a, c)),
                t2 := track(wire(\"y\", b, d)),
                t3 := track(wire(\"z\", e)),
                bottom := rail(\"vss\"),
            ],
        ),
    ],
    statements = [
        left_of(e, a, layers = [\"m2\"]),
    ],
    interface = interface(
        ports = [
            port(\"z\", f),
        ],
    ),
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["x", "y", "z", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    let wire = |track: &str| variant.track(id(track)).wires[0];
    let layers = |l: &[&str]| l.iter().map(|l| l.to_string()).collect::<Vec<_>>();
    use variant::{Against, Bound};
    let columns = |left: &str, right: &str, l: &[&str]| Bound::Columns {
        left: id(left),
        right: id(right),
        layers: layers(l),
    };
    let tracks = |upper: &str, lower: &str| Bound::Tracks {
        upper: id(upper),
        lower: id(lower),
        wires: vec![(wire(upper), wire(lower), "m2".to_string())],
    };
    let end = |column: &str, band: &str, against| Bound::End {
        column: id(column),
        band: id(band),
        against,
    };
    assert_eq!(
        variant.bound,
        vec![
            columns("a", "c", &["m3", "m2"]),
            columns("a", "f", &["m3"]),
            columns("b", "d", &["m3", "m2"]),
            columns("b", "f", &["m3"]),
            columns("c", "f", &["m3"]),
            columns("d", "f", &["m3"]),
            columns("e", "f", &["m3"]),
            tracks("t1", "t2"),
            tracks("t1", "t3"),
            tracks("t2", "t3"),
            end("a", "top", Against::Within),
            end("f", "top", Against::Right),
            end("f", "bottom", Against::Right),
        ]
    );
    assert_eq!(
        variant.statements[0].text,
        "left_of(e, a, layers = [\"m2\"])"
    );
}

#[test]
fn the_variant_binds_no_pair_of_a_column_and_a_band_that_it_is_unordered_against() {
    // `a` and `b` both reach `top`, `mid` and `bottom` and stand within
    // their ends; `a` is unordered against `mid`, so the variant binds `a`
    // against `top` and `bottom` alone, and `b` against all three. The two
    // columns' order against each other stays.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, mid, bottom),
                a := column(\"x\", unordered = [mid], to = [\"top\", \"bottom\"]),
                b := column(\"y\", to = [\"top\", \"bottom\"]),
                right_end(top, mid, bottom),
            ],
            rows = [
                top := rail(\"vss\"),
                mid := rail(\"vss\"),
                bottom := rail(\"vss\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"x\", a),
            port(\"y\", b),
        ],
    ),
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    use variant::{Against, Bound};
    let end = |column: &str, band: &str| Bound::End {
        column: id(column),
        band: id(band),
        against: Against::Within,
    };
    assert_eq!(variant.column(id("a")).unordered, [id("mid")]);
    assert_eq!(
        variant.bound,
        vec![
            Bound::Columns {
                left: id("a"),
                right: id("b"),
                layers: vec!["m3".to_string()],
            },
            end("a", "top"),
            end("a", "bottom"),
            end("b", "top"),
            end("b", "mid"),
            end("b", "bottom"),
        ]
    );
}

#[test]
fn a_groups_facts_say_whether_it_asks_for_its_centroids_together() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Intent, MatchGroup as Group, Module, Netlist, intent, match_group::Geometry, module,
    };
    let group = |members: [&str; 2], geometry: &[Geometry]| Intent {
        kind: Some(intent::Kind::Match(Box::new(Group {
            members: members.map(String::from).to_vec(),
            geometry: geometry.iter().map(|&g| EnumValue::from(g)).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let package = circuit_rust_proto::ledare::Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                intents: vec![
                    group(["A", "B"], &[Geometry::COMMON_CENTROID]),
                    group(["C", "D"], &[Geometry::EQUAL_SECOND_MOMENTS]),
                    group(["E", "F"], &[Geometry::PROXIMITY]),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let facts = Facts::new(&package, &Default::default(), PdkLayers::default()).unwrap();
    let asks: Vec<(bool, bool)> = facts
        .groups
        .iter()
        .map(|g| (g.common_centroid, g.equal_second_moments))
        .collect();
    assert_eq!(asks, [(true, false), (false, true), (false, false)]);
}

/// The facts of a differential pair M1 and M2, mirrored, on a tail.
fn pair_facts() -> Facts {
    let nmos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "tail"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    Facts {
        module: schematic(&["outn", "outp", "inp", "inn", "tail", "vss"]),
        devices: [
            ("M1".to_string(), nmos("outn", "inp")),
            ("M2".to_string(), nmos("outp", "inn")),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    }
}

/// The symmetry statements of `text`'s one frame, resolved on gf180mcuD,
/// and the variant.
fn symmetry_of(text: &str) -> (Variant, Vec<variant::Symmetry>) {
    let document = read(text, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &pair_facts()).unwrap();
    let statements = variant.frame(variant.frames[0]).symmetry.clone();
    (variant, statements)
}

/// A frame of the pair, its outputs taken above it and the crossing of two
/// tracks above those, with `symmetry`.
fn pair_frame(symmetry: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                outn_col := column(\"outn\", to = \"top\"),
                outp_col := column(\"outp\", to = \"top\"),
                right_end(pair, ground),
            ],
            rows = [
                t_high := track(wire(\"outn\", outn_col, end()), wire(\"outp\", end(), outp_col)),
                t_low := track(wire(\"outn\", outn_col, end()), wire(\"outp\", end(), outp_col)),
                t_out := track(
                    wire(\"outn\", [contacts(left(pair), \"outn\"), outn_col]),
                    wire(\"outp\", [contacts(right(pair), \"outp\"), outp_col]),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
            symmetry = [
{symmetry}            ],
        ),
    ],
)
"
    )
}

fn id(variant: &Variant, label: &str) -> variant::Id {
    let i = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("nothing is labelled {label}"));
    variant::Id(i as u32)
}

/// Empty brackets among a strap's joins count as none: written after a
/// strap's bracketed joins, they leave its images as they are, as they
/// stand nowhere for the bracket to leave toward.
#[test]
fn empty_brackets_after_a_straps_bracket_leave_its_images() {
    use variant::{Half, Line, Place, Point, Set};
    let frame = |extra: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                outn_col := column(\"outn\", to = \"top\"),
                outp_col := column(\"outp\", to = \"top\"),
                right_end(pair, ground),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                ground := rail(\"vss\"),
            ],
            straps = [
                strap(\"outn\", [contacts(left(pair), \"outn\"), outn_col]{extra}, layer = \"m1\"),
                strap(\"outp\", [contacts(right(pair), \"outp\"), outp_col], layer = \"m1\"),
            ],
            symmetry = [mirror_x(nets = {{\"outn\": \"outp\"}}, columns = {{outn_col: outp_col}})],
        ),
    ],
)
"
        )
    };
    let (v, plain) = symmetry_of(&frame(""));
    let (_, bracketed) = symmetry_of(&frame(", []"));
    let set = |half, net: &str| Set {
        of: variant::Of {
            band: id(&v, "pair"),
            half: Some(half),
        },
        net: net.to_string(),
        gate: false,
    };
    let on = |set: Set| Point {
        line: Line::Line(id(&v, "pair")),
        place: Place::Set(set),
    };
    let joins = (on(set(Half::Left, "outn")), on(set(Half::Right, "outp")));
    assert!(
        plain[0].judged.images.contains(&joins),
        "{:?}",
        plain[0].judged.images
    );
    assert_eq!(plain[0].judged.images, bracketed[0].judged.images);
}

#[test]
fn a_statements_images_its_lines_and_its_centre_are_judged() {
    use variant::{Half, Line, Of, Place, Point, Set};
    let (v, found) = symmetry_of(&pair_frame(
        "                mirror_x(nets = {\"outn\": \"outp\"}, columns = {outn_col: outp_col}),\n",
    ));
    let [s] = &found[..] else { panic!("{found:?}") };
    assert_eq!(
        s.text,
        "mirror_x(nets = {\"outn\": \"outp\"}, columns = {outn_col: outp_col})"
    );
    let set = |half, net: &str| Set {
        of: Of {
            band: id(&v, "pair"),
            half: Some(half),
        },
        net: net.to_string(),
        gate: false,
    };
    let on = |line: &str, set: Set| Point {
        line: Line::Line(id(&v, line)),
        place: Place::Set(set),
    };
    // A wire's join and its image, once.
    let joins = (
        on("t_out", set(Half::Left, "outn")),
        on("t_out", set(Half::Right, "outp")),
    );
    assert_eq!(
        s.judged.images.iter().filter(|&p| *p == joins).count(),
        1,
        "{:?}",
        s.judged.images
    );
    assert!(
        !s.judged
            .images
            .iter()
            .any(|(a, b)| *a == joins.1 && *b == joins.0)
    );
    // Each line is its own image under mirror_x.
    assert!(s.judged.lines.iter().all(|(a, b)| a == b));
    assert!(!s.judged.free);
    // Its centre: its first set and its image.
    let centre = &s.judged.centres[0];
    assert_eq!(
        (&centre.a, &centre.b),
        (&set(Half::Left, "outn"), &set(Half::Right, "outp"))
    );
}

#[test]
fn a_turn_over_tracks_alone_has_its_centre_free_across_them() {
    use variant::{Half, Of, Set};
    let (v, found) = symmetry_of(&pair_frame(
        "                half_turn(
                    nets = {\"outn\": \"outp\"},
                    columns = {outn_col: outp_col},
                    within = [t_high, t_low],
                ),\n",
    ));
    let [s] = &found[..] else { panic!("{found:?}") };
    assert!(s.judged.free);
    assert_eq!(s.judged.lines, [(id(&v, "t_high"), id(&v, "t_low"))]);
    // Its points hold no set, so its centre across the columns is a set of
    // a half of its frame's rows and the other half's of the partner net.
    let set = |half, net: &str| Set {
        of: Of {
            band: id(&v, "pair"),
            half: Some(half),
        },
        net: net.to_string(),
        gate: false,
    };
    assert!(
        s.judged
            .centres
            .iter()
            .any(|c| c.a == set(Half::Left, "outn") && c.b == set(Half::Right, "outp"))
    );
}

/// A diagram whose track edits rewrite references: a `mirror_y`'s `about`
/// and `within`, `above`, and columns' pins. Its symmetry isn't judged here:
/// [`apply`] reads the text alone.
const REFERENCES: &str = "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                a := column(\"vss\"),
                b := column(\"vss\"),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(\"vss\", a, b),
                t1 := track(wire(\"vss\", a), wire(\"vss\", b)),
                t2 := track(wire(\"vss\", a)),
                t3 := track(wire(\"vss\", b)),
                bottom := rail(\"vss\", a, b),
            ],
            symmetry = [
                mirror_y(about = t2),
                mirror_y(within = [t1, t2]),
            ],
        ),
    ],
    statements = [
        above(t1, t3),
    ],
    interface = interface(
        ports = [
            port(
                \"vss\",
                sites = {
                    \"a\": between_joins(a, t2, bottom),
                    \"b\": between_joins(b, t1, bottom),
                },
            ),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
";

fn edited(text: &str, edit: &str) -> Result<String, Vec<String>> {
    let document = read(text, &schema()).expect("the text reads");
    let words: Vec<&str> = edit.split_whitespace().collect();
    let edit = Edit::parse(&words).expect("the edit parses");
    match apply(&document, &edit) {
        Ok(after) => Ok(print(&after)),
        Err(diagnostics) => Err(diagnostics.into_iter().map(|d| d.message).collect()),
    }
}

#[test]
fn an_edit_prints_as_it_parses() {
    for written in [
        "move t1 --above=t2",
        "move t1 --below=t2",
        "merge t1 t2 --order=lower,upper,upper",
        "split t1 t0 --above --wires=1,3",
        "split t1 t0 --below --wires=2",
    ] {
        let words: Vec<&str> = written.split_whitespace().collect();
        assert_eq!(Edit::parse(&words).unwrap().to_string(), written);
    }
    for wrong in [
        "move t1",
        "move t1 --above=t2 --below=t3",
        "merge t1 t2",
        "merge t1 t2 --order=up",
        "split t1 t0 --wires=1",
        "split t1 t0 --above --wires=0",
        "turn t1",
        "move t1 --above=t2 --order=upper",
    ] {
        let words: Vec<&str> = wrong.split_whitespace().collect();
        assert!(Edit::parse(&words).is_err(), "{wrong}");
    }
}

#[test]
fn a_merge_renames_the_lower_track_where_its_references_keep_their_meaning() {
    let text = edited(REFERENCES, "merge t1 t2 --order=upper,upper,lower").unwrap();
    assert!(
        text.contains("\"a\": between_joins(a, t1, bottom),"),
        "{text}"
    );
    assert!(text.contains("mirror_y(about = t1),"), "{text}");
    assert!(text.contains("mirror_y(within = [t1, t1]),"), "{text}");
    assert!(
        text.contains("t1 := track(wire(\"vss\", a), wire(\"vss\", b), wire(\"vss\", a)),"),
        "{text}"
    );
    assert!(!text.contains("t2"), "{text}");
    assert!(read(&text, &schema()).is_ok());
}

#[test]
fn a_split_extends_a_within_and_an_order_and_moves_a_pin_to_the_new_track() {
    let text = edited(REFERENCES, "split t1 t0 --above --wires=2").unwrap();
    assert!(text.contains("t0 := track(wire(\"vss\", b)),"), "{text}");
    assert!(text.contains("t1 := track(wire(\"vss\", a)),"), "{text}");
    assert!(
        text.contains("\"b\": between_joins(b, t0, bottom)"),
        "{text}"
    );
    assert!(text.contains("mirror_y(within = [t0, t2]),"), "{text}");
    assert!(
        text.contains("above(t1, t3),\n        above(t0, t3),"),
        "{text}"
    );
    assert!(read(&text, &schema()).is_ok());
    // The same split, the new track below, leaves `within` as it is: its
    // first is still `t1`, which stands above both.
    let text = edited(REFERENCES, "split t1 t0 --below --wires=2").unwrap();
    assert!(text.contains("mirror_y(within = [t1, t2]),"), "{text}");
}

#[test]
fn a_split_of_a_mirror_y_axis_is_refused() {
    let messages = edited(REFERENCES, "split t3 t4 --below --wires=1").unwrap_err();
    assert_eq!(messages.len(), 1, "{messages:?}");
    let messages = edited(
        &REFERENCES.replace(
            "t2 := track(wire(\"vss\", a)),",
            "t2 := track(wire(\"vss\", a), wire(\"vss\", b)),",
        ),
        "split t2 t4 --below --wires=2",
    )
    .unwrap_err();
    assert_eq!(
        messages,
        [
            "this statement's axis lies on `t2`, which the split would make two tracks: split the \
          tracks around it instead"
        ]
    );
}

#[test]
fn a_split_undoes_a_merge_and_a_move_back_undoes_a_move() {
    // Without the pins and the axis, which a merge leaves on one track that
    // its split can't tell apart, and the order, which a split states of
    // both tracks.
    let text = REFERENCES
        .replace(
            "    interface = interface(\n        ports = [\n            port(\n                \"vss\",\n                sites = {\n                    \"a\": between_joins(a, t2, bottom),\n                    \"b\": between_joins(b, t1, bottom),\n                },\n            ),\n        ],\n        requires_from_parent = [\n            connect(\"vss\", all_sites = True),\n        ],\n    ),\n",
            "",
        )
        .replace("                mirror_y(about = t2),\n", "")
        .replace("    statements = [\n        above(t1, t3),\n    ],\n", "");
    let merged = edited(&text, "merge t1 t2 --order=upper,lower,upper").unwrap();
    assert_eq!(
        edited(&merged, "split t1 t2 --below --wires=2").unwrap(),
        text
    );
    // Without the symmetry statement too, whose lines a move would change.
    let text = text.replace(
        "            symmetry = [\n                mirror_y(within = [t1, t2]),\n            ],\n",
        "",
    );
    let moved = edited(&text, "move t2 --below=t3").unwrap();
    assert_ne!(moved, text);
    assert_eq!(edited(&moved, "move t2 --above=t3").unwrap(), text);
}

/// A strap of `joins`, each an item, a rail `Id(0)` or a column's via
/// `Id(1)`, brackets an item of several or none.
fn strap_of(joins: Vec<variant::Item<variant::StrapJoin>>) -> variant::Strap {
    variant::Strap {
        net: "vss".to_string(),
        joins,
        layer: "m2".to_string(),
        width: None,
        layer_written: true,
        range: Span::default(),
    }
}

#[test]
fn a_landing_takes_the_end_where_the_straps_other_joins_stand_brackets_aside() {
    use variant::{Half, Id, Item, Landing, StrapJoin};
    let landing = || Landing {
        rail: Id(0),
        cuts: None,
        range: Span::default(),
    };
    let rail = || Item::One(StrapJoin::Rail(landing()));
    let column = || Item::One(StrapJoin::Via(Id(1)));
    // First, with joins after it: its right end; last: its left.
    assert_eq!(
        strap_of(vec![rail(), column()]).landing_end(0),
        Some(Half::Right)
    );
    assert_eq!(
        strap_of(vec![column(), rail()]).landing_end(1),
        Some(Half::Left)
    );
    // An empty bracket counts as no join, so the rail is the first.
    let empty = strap_of(vec![Item::Group(Vec::new()), rail(), column()]);
    assert_eq!(empty.landing_end(0), Some(Half::Right));
    // A rail in brackets alone is a join as any other.
    let grouped = strap_of(vec![
        Item::Group(vec![StrapJoin::Rail(landing())]),
        column(),
    ]);
    assert_eq!(grouped.landing_end(0), Some(Half::Right));
    // Joins on both sides, or none: no end.
    assert_eq!(
        strap_of(vec![column(), rail(), column()]).landing_end(1),
        None
    );
    assert_eq!(strap_of(vec![rail()]).landing_end(0), None);
}

// ---------------------------------------------------------------------------
// A `why`'s prose (stick_format.md, "Formatting"; ledare/file_format/prose).
// ---------------------------------------------------------------------------

/// A file whose rail's `why` and statement's `why` are `why`, each written
/// as it is.
fn file_of_whys(why: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [left_end(top), vss := column(\"vss\"), right_end(top)],
            rows = [top := rail(\"vss\", vss, why = {why})],
        ),
    ],
    statements = [
        require(True, why = {why}),
    ],
)
"
    )
}

/// The `why`s of `document`'s rail and statement, which are alike.
fn whys(document: &Document) -> String {
    let rail = match &document.layout.frames[0].thing.rows[0] {
        RowsEntry::Rail(rail) => rail.thing.entry.why.as_ref().unwrap().value.clone(),
        other => panic!("{other:?}"),
    };
    let statement = document.layout.statements[0].entry.why.as_ref().unwrap();
    assert_eq!(rail, statement.value);
    rail
}

/// What a document whose `why`s are `value` prints as, held to read back as
/// itself and to print again as itself, with the schema and without.
fn printed_why(value: &str) -> String {
    let schema = schema();
    let mut document = read(&file_of_whys("\"x\""), &schema).unwrap();
    if let RowsEntry::Rail(rail) = &mut document.layout.frames[0].thing.rows[0] {
        rail.thing.entry.why.as_mut().unwrap().value = value.to_string();
    }
    document.layout.statements[0]
        .entry
        .why
        .as_mut()
        .unwrap()
        .value = value.to_string();
    let text = print(&document);
    let again = read(&text, &schema).unwrap_or_else(|d| panic!("{d:?}\n{text}"));
    assert_eq!(whys(&again), value, "{text}");
    assert_eq!(without_ranges(&again), without_ranges(&document), "{text}");
    assert_eq!(print(&again), text);
    assert_eq!(format(&text).as_deref(), Ok(text.as_str()));
    text
}

#[test]
fn a_long_why_is_a_block_at_its_keyword_s_indent() {
    let value = "the ports' straps over the cell's height stand near the axis, over the quads' and the \
                 mirror's gates, and vss's strap fits between none of their gates";
    let text = printed_why(value);
    let expected = "layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\"),
                right_end(top),
            ],
            rows = [
                top := rail(
                    \"vss\",
                    vss,
                    why = \"\"\"
                        the ports' straps over the cell's height stand near the axis, over the
                        quads' and the mirror's gates, and vss's strap fits between none of their
                        gates
                    \"\"\",
                ),
            ],
        ),
    ],
    statements = [
        require(
            True,
            why = \"\"\"
                the ports' straps over the cell's height stand near the axis, over the quads' and
                the mirror's gates, and vss's strap fits between none of their gates
            \"\"\",
        ),
    ],
)
";
    assert_eq!(text, expected);
    for line in text.lines() {
        assert!(line.chars().count() <= WIDTH, "{line:?}");
    }
}

#[test]
fn a_why_is_a_block_from_the_width_on() {
    // `            why = "...",` is 21 characters and the string's: 79 fit in
    // 100, and 80 don't.
    for (length, block) in [(79, false), (80, true)] {
        let value = format!("{} {}", "a".repeat(39), "b".repeat(length - 40));
        let text = printed_why(&value);
        assert_eq!(
            text.contains(&format!("\n            why = \"{value}\",\n")),
            !block,
            "{text}"
        );
        assert_eq!(
            text.contains("\n            why = \"\"\"\n"),
            block,
            "{text}"
        );
    }
}

#[test]
fn a_why_of_paragraphs_is_a_block_and_breaks_what_holds_it() {
    let text = printed_why("One.\n\nTwo.");
    assert!(
        text.contains(
            "        require(\n            True,\n            why = \"\"\"\n                One.\n\n                Two.\n            \"\"\",\n        ),\n"
        ),
        "{text}"
    );
    assert!(text.contains("            rows = [\n                top := rail(\n"));
}

#[test]
fn a_long_why_that_no_block_writes_exactly_stays_on_one_line() {
    let words = "word ".repeat(30);
    let words = words.trim_end();
    for value in [
        format!(" {words}"),
        format!("{words} "),
        format!("word  {words}"),
        format!("word\t{words}"),
        format!("word\n{words}"),
        format!("word\n\n\n{words}"),
        format!("word \\ {words}"),
        format!("word \"\"\" {words}"),
        format!("word\u{a0}{words}"),
        format!("word\u{1}{words}"),
    ] {
        assert!(!prose_blocks::wrap_safe(&value), "{value:?}");
        let text = printed_why(&value);
        assert!(
            text.contains(&format!("\n            why = {},\n", quote(&value))),
            "{text}"
        );
        assert!(!text.contains("\"\"\"\n"), "{text}");
    }
}

#[test]
fn a_hand_written_block_formats_as_its_canonical_text() {
    let untidy = file_of_whys(
        "'''\n\n   The text,   untidy,\twritten\r\n  over lines,\n\n\n  \t \n and in two paragraphs.   '''",
    );
    let text = format(&untidy).unwrap();
    assert!(
        text.contains(
            "        require(\n            True,\n            why = \"\"\"\n                The text, untidy, written over lines,\n\n                and in two paragraphs.\n            \"\"\",\n        ),\n"
        ),
        "{text}"
    );
    assert_eq!(format(&text).as_deref(), Ok(text.as_str()));
    let schema = schema();
    assert_eq!(
        whys(&read(&untidy, &schema).unwrap()),
        whys(&read(&text, &schema).unwrap())
    );
    // A block as the shared rule's tests write one by hand reads as its
    // value, and formats as a document of that value prints.
    let words = "word ".repeat(40);
    for value in ["One.", "One.\n\nTwo, and three.", words.trim_end()] {
        let hand = prose_blocks::untidy(value, "", "", "").join("\n");
        let document = read(&file_of_whys(&hand), &schema).unwrap();
        assert_eq!(whys(&document), value, "{hand}");
        assert_eq!(format(&file_of_whys(&hand)), Ok(printed_why(value)));
    }
}

#[test]
fn a_name_of_file_formats_is_one_that_the_reader_reads_as_itself() {
    // `file_format::is_name`, which a front end without Ruff's parser reads
    // a name by (a procedural layout's row's), holds a text a name where
    // the reader, by Ruff's parser, reads it as that very name: no other
    // text, and none that it normalizes to another.
    for text in [
        "pair",
        "_spare",
        "row2",
        "R",
        "rés",
        "Ω1",
        "über_tail",
        "match",
        "case",
        "type",
        "_",
        "",
        "2rows",
        "pair.a",
        "load-side",
        "a b",
        " pair",
        "if",
        "None",
        "True",
        "lambda",
        "await",
        "ﬁx",
        "R²",
        "Å",
        "Å",
        "x\u{300}",
        "\u{300}x",
        "ǅ",
        "ℌ",
        "℘",
        "·x",
        "x·",
    ] {
        let read = crate::read::name(text);
        assert_eq!(
            file_format::is_name(text),
            read.as_deref() == Some(text),
            "{text:?} reads as {read:?}"
        );
    }
}

/// A diagram's net layers where it lands on a row of cells' pins: the
/// route's own layer for certain, and the via stack from a pin of a
/// child's, on a layer that the front end doesn't know, maybe, down to m1,
/// as the via rises to the route; a row of transistors' contacts land from
/// m1, certain.
#[test]
fn a_landing_on_a_cells_pins_holds_only_the_routes_layer() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages, pair),
                right_end(stages, pair),
            ],
            rows = [
                stages := cells(
                    \"X1\",
                    above = [t_a := track(wire(\"a\", contacts(stages, \"a\"), layer = \"m4\"))],
                ),
                pair := row(\"M1\", sd = \"up\"),
                t_s := track(wire(\"s\", contacts(pair, \"s\"), layer = \"m3\")),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let terminals = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect()
    };
    let devices = [
        (
            "X1".to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: terminals(&[("a", "a"), ("y", "s")]),
            },
        ),
        (
            "M1".to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: terminals(&[("d", "a"), ("g", "a"), ("s", "s"), ("b", "s")]),
            },
        ),
    ];
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(&["a", "s"]),
        devices: devices.into(),
        ports: Default::default(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    // Its PDK's metals, whatever else a PDK's layers hold.
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let index = crate::checks::Index::new(&variant, &facts);
    let layers =
        |net: &str| -> Vec<&str> { index.layers[net].iter().map(String::as_str).collect() };
    assert_eq!(
        layers("a"),
        ["m4"],
        "not m1 to m4, as a pin needn't be on m1"
    );
    assert_eq!(
        layers("s"),
        ["m1", "m2", "m3"],
        "a transistor's contact is on m1"
    );
    let maybe = |net: &str| -> Vec<&str> { index.maybe[net].iter().map(String::as_str).collect() };
    assert_eq!(
        maybe("a"),
        ["m1", "m2", "m3", "m4"],
        "a pin's via rises to the route from any layer below it"
    );
    assert_eq!(maybe("s"), layers("s"), "a contact's layers are certain");
}

/// A track edit in a row of cells' own lists, `above` and `below`: a move
/// and a merge, each kept in its list, the row's `mirrored` and `turned`
/// kept, the edited text read again.
#[test]
fn a_track_edit_in_a_row_of_cells_keeps_its_list_and_the_rows_turns() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 | X2\",
                    mirrored = [\"X1\"],
                    turned = {\"X1\": 90, \"X2\": 270},
                    above = [
                        ua1 := track(wire(\"a\", contacts(stages, \"a\"))),
                        ua2 := track(wire(\"y\", contacts(stages, \"y\"))),
                    ],
                    below = [
                        ub1 := track(wire(\"vdd\", contacts(stages, \"vdd\"))),
                        ub2 := track(wire(\"vss\", contacts(stages, \"vss\"), layer = \"m3\")),
                    ],
                ),
            ],
        ),
    ],
)
";
    let moved = edit_text(
        text,
        &Edit::Move {
            track: "ua2".to_string(),
            to: Place::Above("ua1".to_string()),
        },
    )
    .unwrap();
    let merged = edit_text(
        &moved,
        &Edit::Merge {
            upper: "ub1".to_string(),
            lower: "ub2".to_string(),
            order: vec![Which::Upper, Which::Lower],
        },
    )
    .unwrap();
    let document = read(&merged, &schema()).unwrap();
    let [RowsEntry::Cells(stages)] = &document.layout.frames[0].thing.rows[..] else {
        panic!("one row of cells: {merged}");
    };
    let labels = |tracks: &[Labelled<Track>]| -> Vec<String> {
        tracks
            .iter()
            .map(|t| t.label.as_ref().unwrap().value.clone())
            .collect()
    };
    assert_eq!(labels(&stages.thing.above), ["ua2", "ua1"], "{merged}");
    assert_eq!(labels(&stages.thing.below), ["ub1"], "{merged}");
    assert_eq!(stages.thing.below[0].thing.wires.len(), 2, "{merged}");
    assert!(
        merged.contains(
            "mirrored = [\"X1\"],
                    turned = {\"X1\": 90, \"X2\": 270},"
        ),
        "{merged}"
    );
    // A move refuses to take a track out of the row's own list.
    let refused = edit_text(
        text,
        &Edit::Move {
            track: "ua1".to_string(),
            to: Place::Below("ub2".to_string()),
        },
    );
    assert!(refused.is_err(), "{refused:?}");
}

/// A `mirror_x` whose points hold no set, its columns' joins alone, takes
/// its centre across the columns from a lone cell too, a row of cells
/// without halves: each pin set of the cell and the partner net's, which
/// the expansion takes where two of their pins stand at each other's mirror
/// places (proposals/done/stick_hierarchy.md, "Symmetry over cells"), with the
/// sets that are their own images after them.
#[test]
fn a_mirror_x_takes_its_centre_from_a_lone_cells_pins_where_nothing_else_gives_it() {
    use variant::{Def, Of, Set};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(comparator),
                ca := column(\"clk\", to = \"top\"),
                cb := column(\"clk\", to = \"top\"),
                right_end(comparator),
            ],
            rows = [
                comparator := cells(\"XC\", above = [t := track(wire(\"clk\", ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {\"topp\": \"topn\"}, columns = {ca: cb})],
        ),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    let comparator = labelled_id(&variant, "comparator");
    let set = |net: &str| Set {
        of: Of {
            band: comparator,
            half: None,
        },
        net: net.to_string(),
        gate: false,
    };
    let centres = &frame.symmetry[0].judged.centres;
    // A pair either way round, as the front end lists it once.
    let at = |a: &str, b: &str| {
        centres
            .iter()
            .position(|c| (c.a == set(a) && c.b == set(b)) || (c.a == set(b) && c.b == set(a)))
    };
    let (Some(paired), Some(own)) = (at("topp", "topn"), at("clk", "clk")) else {
        panic!("the lone cell's pins of topp and topn, and clk's, give centres: {centres:?}");
    };
    assert!(paired < own, "{centres:?}");
}

/// A `mirror_x` over a row of cells' track alone, whose points hold no
/// set, takes its centre from a lone cell, a row of one instance, which the
/// rows' placement stands with its own axis on the frame's, so that two of
/// its pins may stand at mirror places; not from a row of several cells
/// without `|`, which its placement doesn't mirror about the frame's axis.
#[test]
fn a_track_alones_centre_is_a_lone_cells_not_a_row_of_several_without_halves() {
    let centres = |pattern: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(arrays),
                ca := column(\"vss\", to = \"top\"),
                cb := column(\"vss\", to = \"top\"),
                right_end(arrays),
            ],
            rows = [
                arrays := cells(\"{pattern}\", above = [t := track(wire(\"vss\", ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {{\"topp\": \"topn\"}}, columns = {{ca: cb}}, within = [t, t])],
        ),
    ],
)
"
        );
        let variant = cells_resolved(&text).unwrap();
        let variant::Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
            panic!("a frame");
        };
        frame.symmetry[0].judged.centres.clone()
    };
    let lone = centres("XP");
    assert!(!lone.is_empty(), "{lone:?}");
    let several = centres("XP XN");
    assert!(several.is_empty(), "{several:?}");
}

/// A symmetry statement's images of its points (`Judged::images`).
type Images = Vec<(variant::Point, variant::Point)>;

/// Two mirrored rows of cells, `upper` and `lower`, each a pin of p and of
/// n in each half, joined by a strap of p on `p_layer` and its image, a
/// strap of n on `n_layer` that names each row's halves in the opposite
/// order: the `mirror_x`'s images, resolved, or what refuses it.
fn strap_rows_images(p_layer: &str, n_layer: &str) -> Result<(Variant, Images), Vec<Diagnostic>> {
    let instance = || Device {
        kind: DeviceKind::Instance,
        terminals: [("a", "p"), ("b", "n")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(&["n", "p"]),
        devices: ["X1", "X2", "X3", "X4"]
            .map(|name| (name.to_string(), instance()))
            .into(),
        ports: Default::default(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: [("n", "p"), ("p", "n")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X1 | X2\"),
                lower := cells(\"X3 | X4\"),
            ],
            straps = [
                strap(
                    \"p\",
                    contacts(left(upper), \"p\"),
                    contacts(right(upper), \"p\"),
                    contacts(left(lower), \"p\"),
                    contacts(right(lower), \"p\"),
                    layer = \"{p_layer}\",
                ),
                strap(
                    \"n\",
                    contacts(right(upper), \"n\"),
                    contacts(left(upper), \"n\"),
                    contacts(right(lower), \"n\"),
                    contacts(left(lower), \"n\"),
                    layer = \"{n_layer}\",
                ),
            ],
            symmetry = [mirror_x(nets = {{\"p\": \"n\"}})],
        ),
    ],
)
"
    );
    let document = read(&text, &schema()).unwrap();
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts)?;
    let images = variant.frame(variant.frames[0]).symmetry[0]
        .judged
        .images
        .clone();
    Ok((variant, images))
}

/// A strap between rows holds its layer at every set that it lands on,
/// each row's halves named in either order: a strap of p on m3 and its
/// image, a strap of n on m4 that names the halves the other way round,
/// pair none of their sets, as their vias differ, so that the `mirror_x`,
/// which would hold nothing, is refused; on one layer, each set with its
/// image.
#[test]
fn a_strap_between_rows_holds_its_layer_at_each_set_that_it_lands_on() {
    use variant::{Half, Line, Of, Place, Point, Set};
    let pair = |v: &Variant, row: &str, half: Half| {
        let on = |half: Half, net: &str| {
            let band = labelled_id(v, row);
            Point {
                line: Line::Line(band),
                place: Place::Set(Set {
                    of: Of {
                        band,
                        half: Some(half),
                    },
                    net: net.to_string(),
                    gate: false,
                }),
            }
        };
        let (a, b) = (on(half, "p"), on(half.other(), "n"));
        if a <= b { (a, b) } else { (b, a) }
    };
    let (v, alike) = strap_rows_images("m3", "m3").unwrap();
    for row in ["upper", "lower"] {
        for half in [Half::Left, Half::Right] {
            assert!(
                alike.contains(&pair(&v, row, half)),
                "{row} {half:?}: {alike:?}"
            );
        }
    }
    let Err(refused) = strap_rows_images("m3", "m4") else {
        panic!("a mirror_x that pairs none of its points resolved");
    };
    assert!(
        refused.iter().any(|d| d
            .message
            .starts_with("this mirror_x pairs none of the 8 points")),
        "{refused:?}"
    );
}

/// The block of the row of cells' statements' tests: a comparator XC on
/// two arrays XP and XN, a symmetric pair, whose nets' images the schematic
/// gives; XA, with a port `a` and a pair `farp` and `farn` of its own; and XI,
/// which joins only nets that are no ports.
fn cells_facts() -> Facts {
    let instance = |pairs: &[(&str, &str)]| Device {
        kind: DeviceKind::Instance,
        terminals: pairs
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect(),
    };
    let devices = [
        (
            "XC",
            instance(&[
                ("clk", "clk"),
                ("inp", "topp"),
                ("inn", "topn"),
                ("outp", "outp"),
                ("outn", "outn"),
                ("vdd", "vdd"),
                ("vss", "vss"),
            ]),
        ),
        (
            "XP",
            instance(&[("top", "topp"), ("b0", "bp0"), ("vss", "vss")]),
        ),
        (
            "XN",
            instance(&[("top", "topn"), ("b0", "bn0"), ("vss", "vss")]),
        ),
        ("XA", instance(&[("a", "a"), ("p", "farp"), ("n", "farn")])),
        ("XI", instance(&[("p", "farp"), ("n", "farn")])),
    ]
    .map(|(name, device)| (name.to_string(), device));
    let port = || crate::facts::Port {
        role: crate::facts::Role::Signal,
    };
    let ports = ["a", "clk", "outn", "outp", "vdd", "vss"].map(|p| (p.to_string(), port()));
    let images = [
        ("bn0", "bp0"),
        ("bp0", "bn0"),
        ("topn", "topp"),
        ("topp", "topn"),
        ("farn", "farp"),
        ("farp", "farn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()));
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(
            &(devices.iter())
                .flat_map(|(_, d)| d.terminals.values().map(String::as_str))
                .collect::<Vec<&str>>(),
        ),
        devices: devices.into(),
        ports: ports.into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: images.into(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    facts
}

/// `text` resolved on sky130A in the block of [`cells_facts`], or the
/// messages of what reading or resolving it refuses.
fn cells_resolved(text: &str) -> Result<Variant, Vec<String>> {
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(messages)?;
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &unset(), pdk);
    resolve(&document, &switches, &values, &cells_facts()).map_err(messages)
}

/// The thing of `variant` labelled `label`.
fn labelled_id(variant: &Variant, label: &str) -> Id {
    let at = variant
        .things
        .iter()
        .position(|t| t.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("nothing is labelled {label}"));
    Id(at as u32)
}

/// `pairs` as owned strings.
fn net_pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// A row of cells' statements as `resolve` evaluates them: `meet`'s two
/// whole sets, beside the gap that pins its rows together, the rows of
/// `exclude_fill`, and `nets = schematic()`'s pairs, the schematic's images of
/// the frame's nets alone, each once, the lesser first.
#[test]
fn a_row_of_cells_statements_resolve_to_their_sets_rows_ports_and_pairs() {
    use variant::{Def, Half, Of, StatementKind};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cells(
                    \"XC\",
                    above = [
                        t_vdd := track(
                            w_vdd := wire(
                                \"vdd\",
                                contacts(comparator, \"vdd\"),
                                layer = \"m1\",
                                to = [\"left\", \"right\"],
                            ),
                        ),
                    ],
                ),
                arrays := cells(\"XP | XN\", mirrored = [\"XP\"]),
            ],
            symmetry = [
                mirror_x(nets = schematic()),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, \"topp\"), contact_set(left(arrays), \"topp\")),
        exclude_fill(arrays, why = \"the arrays keep the fill out\"),
    ],
    interface = interface(
        ports = [
            port(\"vdd\", w_vdd),
            forward(\"XC.clk\"),
            forward(\"XC.outn\"),
            forward(\"XC.outp\"),
            forward(\"XC.vss\"),
        ],
    ),
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (
        labelled_id(&variant, "comparator"),
        labelled_id(&variant, "arrays"),
    );
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    assert_eq!(
        frame.symmetry[0].nets,
        net_pairs(&[("bn0", "bp0"), ("topn", "topp")]),
        "not farn and farp, which no thing of the frame is on"
    );
    assert_eq!(frame.symmetry[0].text, "mirror_x(nets = schematic())");
    let [_, meet, excluded] = &variant.statements[..] else {
        panic!("three statements: {:?}", variant.statements);
    };
    let StatementKind::Meet { a, b } = &meet.kind else {
        panic!("a meet: {meet:?}");
    };
    assert_eq!(
        (a.of, a.net.as_str(), b.of, b.net.as_str()),
        (
            Of {
                band: comparator,
                half: None
            },
            "topp",
            Of {
                band: arrays,
                half: Some(Half::Left)
            },
            "topp"
        )
    );
    assert_eq!(
        meet.text,
        "meet(contact_set(comparator, \"topp\"), contact_set(left(arrays), \"topp\"))"
    );
    assert_eq!(
        excluded.kind,
        StatementKind::ExcludeFill { rows: vec![arrays] }
    );
    assert_eq!(
        excluded.why.as_deref(),
        Some("the arrays keep the fill out")
    );
}

/// `line_up`'s two whole sets as `resolve` evaluates them, in the order
/// written, `b`'s row above `a`'s and no gap pinned; the same set `a` of
/// two line-ups.
#[test]
fn a_line_up_resolves_to_its_two_sets() {
    use variant::{Half, Of, StatementKind};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(arrays, comparator),
                right_end(arrays, comparator),
            ],
            rows = [
                arrays := cells(\"XP | XN\", mirrored = [\"XP\"]),
                comparator := cells(\"XC\"),
            ],
        ),
    ],
    statements = [
        line_up(contact_set(comparator, \"vss\"), contact_set(left(arrays), \"vss\")),
        line_up(contact_set(comparator, \"vss\"), contact_set(right(arrays), \"vss\")),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (
        labelled_id(&variant, "comparator"),
        labelled_id(&variant, "arrays"),
    );
    let sets: Vec<(Of, &str, Of, &str)> = (variant.statements.iter())
        .map(|s| match &s.kind {
            StatementKind::LineUp { a, b } => (a.of, a.net.as_str(), b.of, b.net.as_str()),
            other => panic!("a line-up: {other:?}"),
        })
        .collect();
    let of = |band, half| Of { band, half };
    assert_eq!(
        sets,
        [
            (
                of(comparator, None),
                "vss",
                of(arrays, Some(Half::Left)),
                "vss"
            ),
            (
                of(comparator, None),
                "vss",
                of(arrays, Some(Half::Right)),
                "vss"
            ),
        ]
    );
    assert_eq!(
        variant.statements[0].text,
        "line_up(contact_set(comparator, \"vss\"), contact_set(left(arrays), \"vss\"))"
    );
}

/// `nets = schematic()` keeps a pair of which one net is the frame's and
/// its image another frame's: the frame's points of that net then have no
/// image there and are listed, where taking the net as its own partner
/// would pair each with itself.
#[test]
fn schematic_nets_keep_a_pair_whose_image_stands_in_another_frame() {
    use variant::Def;
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(left_row),
                right_end(left_row),
            ],
            rows = [
                left_row := cells(\"XP\"),
            ],
            symmetry = [
                mirror_x(nets = schematic()),
            ],
        ),
        frame(
            columns = [
                left_end(right_row),
                right_end(right_row),
            ],
            rows = [
                right_row := cells(\"XN\"),
            ],
        ),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    assert_eq!(
        frame.symmetry[0].nets,
        net_pairs(&[("bn0", "bp0"), ("topn", "topp")]),
        "bn0 and topn are the other frame's, bp0 and topp this one's"
    );
    let listed: Vec<&str> = variant.unpaired.iter().map(|u| u.point.as_str()).collect();
    for net in ["\"topp\"", "\"bp0\""] {
        assert!(
            listed.iter().any(|p| p.contains(net)),
            "{net}'s contacts, whose image is in the other frame, are listed: {listed:?}"
        );
    }
    assert!(
        !listed.iter().any(|p| p.contains("\"vss\"")),
        "vss is its own partner, its contacts their own images: {listed:?}"
    );
}

#[test]
fn a_subcell_names_its_own_formulas_first_and_reads_the_files_that_it_names() {
    let text = "\
base = p().count
wide = base > 99
level = base + 1


def stage():
    wide = True
    count = level * 2

    return layout(
        frames = [
            frame(
                columns = [
                    left_end(top),
                    vss := column(\"vss\"),
                    right_end(top),
                ],
                rows = [
                    top := rail(\"vss\", vss),
                ],
            ),
        ],
        statements = [
            require(count > 0, why = \"a\", when = wide),
        ],
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s, top),
                vss := column(\"vss\"),
                right_end(s, top),
            ],
            rows = [
                s := cells(stage()),
                top := rail(\"vss\", vss),
            ],
        ),
    ],
    statements = [
        require(True, why = \"b\", when = wide),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    assert_eq!(print(&document), text);
    let [stage] = &document.subcells[..] else {
        panic!("one subcell");
    };
    // Its own `wide` shadows the file's; `level`, which it names, names
    // `base`.
    assert_eq!(stage.globals, ["base", "level"]);
    // Each scope's `when` names its own `wide`.
    let switches = switches(&document, &unset(), Pdk::new("sky130A"));
    assert_eq!(switches.get("wide"), Some(false));
    assert_eq!(switches.subcell(0).get("wide"), Some(true));
    // The subcell's `require` exists, and reads its `count`, 3 * 2.
    let values = evaluate(&document, &unset(), Pdk::new("sky130A")).unwrap();
    let StatementKind::Require { test, .. } = &stage.layout.statements[0].kind else {
        panic!("a require");
    };
    assert_eq!(values.node(&test.node).unwrap().value, Value::Bool(true));
    assert_eq!(values.formula("wide").unwrap().value, Value::Bool(false));
    // The formatter reads its shape alone, to the same text.
    assert_eq!(format(text).unwrap(), text);
}

#[test]
fn each_scope_keeps_the_rows_that_its_own_switches_keep() {
    // The file's `wide` is false, and the subcell's own true: each scope's
    // `when` reads its own.
    let text = "\
wide = p().count > 99


def stage():
    wide = True

    return layout(
        frames = [
            frame(
                columns = [
                    left_end(narrow_row, wide_row, low),
                    right_end(narrow_row, wide_row, low),
                ],
                rows = [
                    narrow_row := row(\"M1\", sd = \"up\", when = not wide),
                    wide_row := row(
                        \"M2\",
                        below = [t := track(w_tail := wire(\"tail\", contacts(wide_row, \"tail\"), to = \"left\"))],
                        sd = \"up\",
                        when = wide,
                    ),
                    low := rail(\"vss\"),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"tail\", w_tail, when = wide),
                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s, narrow_row, wide_row),
                right_end(s, narrow_row, wide_row),
            ],
            rows = [
                s := cells(stage()),
                narrow_row := row(\"M1\", sd = \"up\", when = not wide),
                wide_row := row(\"M2\", sd = \"up\", when = wide),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &pair_facts()).unwrap();
    let rows = |v: &Variant| -> Vec<String> {
        v.frame(v.frames[0])
            .rows
            .iter()
            .filter_map(|&id| v.thing(id).label.clone())
            .collect()
    };
    assert_eq!(rows(&variant), ["s", "narrow_row"]);
    let [stage] = &variant.subcells[..] else {
        panic!("one subcell");
    };
    assert_eq!(stage.name, "stage");
    assert_eq!(rows(&stage.variant), ["wide_row", "low"]);
}

/// A subcell `name` whose one row of cells calls `callee`, or a rail where
/// it calls none.
fn subcell_calling(name: &str, callee: Option<&str>) -> String {
    let rows = match callee {
        Some(callee) => format!(
            "                    r1 := cells({callee}()),\n                    r2 := cells({callee}()),\n"
        ),
        None => {
            "                    r1 := rail(\"vss\"),\n                    r2 := rail(\"vss\"),\n"
                .to_string()
        }
    };
    format!(
        "def {name}():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(r1, r2),
                    right_end(r1, r2),
                ],
                rows = [
{rows}                ],
            ),
        ],
    )


"
    )
}

#[test]
fn a_chain_of_subcells_each_calling_the_next_twice_reads_in_time() {
    // Thirty subcells, each calling the next twice: refused at each second
    // call, as a subcell is called once, and with no cycle, found in one
    // pass, where every path through them would be 2^30.
    let depth = 30;
    let mut text = String::new();
    for k in 0..depth {
        let callee = (k + 1 < depth).then(|| format!("s{}", k + 1));
        text.push_str(&subcell_calling(&format!("s{k}"), callee.as_deref()));
    }
    text.push_str(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(c),
                right_end(c),
            ],
            rows = [
                c := cells(s0()),
            ],
        ),
    ],
)
",
    );
    let started = std::time::Instant::now();
    let found = messages(&text);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(found.iter().all(|m| !m.contains("cycle")), "{found:?}");
    let twice = found
        .iter()
        .filter(|m| m.contains("is called a second time"))
        .count();
    assert_eq!(twice, depth - 1, "{found:?}");
}

#[test]
fn a_cycle_of_subcells_is_refused_at_each_call_on_it() {
    let mut text = subcell_calling("a", Some("b"));
    text.push_str(&subcell_calling("b", Some("a")));
    text.push_str(&file("", ""));
    let cycles: Vec<String> = messages(&text)
        .into_iter()
        .filter(|m| m.contains("cycle"))
        .collect();
    assert_eq!(
        cycles,
        [
            "a cycle of calls, `a` → `b` → `a`: a subcell can't place itself",
            "a cycle of calls, `a` → `b` → `a`: a subcell can't place itself",
            "a cycle of calls, `b` → `a` → `b`: a subcell can't place itself",
            "a cycle of calls, `b` → `a` → `b`: a subcell can't place itself",
        ]
    );
}

#[test]
fn a_subcells_switch_that_fails_is_diagnosed_once() {
    let text = "\
def stage():
    on = 1 // 0 > 0

    return layout(
        frames = [
            frame(
                columns = [
                    left_end(top),
                    vss := column(\"vss\"),
                    right_end(top),
                ],
                rows = [
                    top := rail(\"vss\", vss, when = on),
                ],
            ),
        ],
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cells(stage()),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let failed = evaluate(&document, &unset(), Pdk::new("sky130A")).unwrap_err();
    let messages: Vec<&str> = failed.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages, ["`//` by zero: 1 // 0"]);
}

/// A `mirror_x` over a track alone takes its centre from a subcell's row as
/// from a lone cell's: two of the subcell's pins, of a net and its partner,
/// which the row's pattern of instances, empty, wouldn't give.
#[test]
fn a_track_alones_centre_is_a_subcells_pins_as_a_lone_cells() {
    let text = "\
def comparator():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(cmp),
                    tp := column(\"topp\", to = \"top\"),
                    tn := column(\"topn\", to = \"top\"),
                    right_end(cmp),
                ],
                rows = [
                    cmp := cells(
                        \"XC\",
                        above = [
                            t := track(
                                wire(\"topp\", contacts(cmp, \"topp\"), tp),
                                wire(\"topn\", contacts(cmp, \"topn\"), tn),
                            ),
                        ],
                    ),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"topp\", edge_part(tp, \"top\")),
                port(\"topn\", edge_part(tn, \"top\")),
                forward(\"XC.clk\"),
                forward(\"XC.outn\"),
                forward(\"XC.outp\"),
                forward(\"XC.vdd\"),
                forward(\"XC.vss\"),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(row_c),
                ca := column(\"vss\", to = \"top\"),
                cb := column(\"vss\", to = \"top\"),
                right_end(row_c),
            ],
            rows = [
                row_c := cells(comparator(), above = [t := track(wire(\"vss\", ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {\"topp\": \"topn\"}, columns = {ca: cb}, within = [t, t])],
        ),
    ],
)
";
    // A diagram with subcells draws its block whole: the comparator alone,
    // its inputs, which it pins, the block's ports.
    let mut facts = cells_facts();
    facts.devices.retain(|name, _| name == "XC");
    for port in ["topp", "topn"] {
        facts.ports.insert(
            port.to_string(),
            crate::facts::Port {
                role: crate::facts::Role::Signal,
            },
        );
    }
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).unwrap();
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts)
        .map_err(messages)
        .unwrap();
    let variant::Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    let row = labelled_id(&variant, "row_c");
    let set = |net: &str| variant::Set {
        of: variant::Of {
            band: row,
            half: None,
        },
        net: net.to_string(),
        gate: false,
    };
    let centres = &frame.symmetry[0].judged.centres;
    assert!(
        centres
            .iter()
            .any(|c| (c.a == set("topp") && c.b == set("topn"))
                || (c.a == set("topn") && c.b == set("topp"))),
        "the subcell's pins of topp and topn give a centre: {centres:?}"
    );
}

/// `text` resolved on gf180mcuD against `facts`, or its diagnostics'
/// messages.
fn resolved_with(text: &str, facts: &Facts) -> Result<Variant, Vec<String>> {
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(messages)?;
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &unset(), pdk);
    resolve(&document, &switches, &values, facts).map_err(messages)
}

/// A diagram whose subcell `half` has `rows` in `frames` frames, the
/// first's rows those, any other's a tap row of vss alone, and whose block
/// draws `outside` in a row of its own.
fn half_of(rows: &str, frames: usize, outside: &str) -> String {
    let others: String = (1..frames)
        .map(|k| {
            format!(
                "            frame(
                columns = [
                    left_end(low{k}),
                    right_end(low{k}),
                ],
                rows = [
                    low{k} := rail(\"vss\"),
                ],
            ),
"
            )
        })
        .collect();
    format!(
        "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_m, low),
                    right_end(row_m, low),
                ],
                rows = [
                    row_m := row(
                        {rows},
                        below = [t := track(w_tail := wire(\"tail\", contacts(row_m, \"tail\"), to = \"left\"))],
                        sd = \"up\",
                    ),
                    low := rail(\"vss\"),
                ],
            ),
{others}        ],
        interface = interface(
            ports = [
                port(\"tail\", w_tail),
                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s, other),
                right_end(s, other),
            ],
            rows = [
                s := cells(half()),
                other := row({outside}, sd = \"up\"),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_parts_ports_are_the_nets_that_cross_its_cut() {
    // `half` draws M2, of outp, inn, tail and vss, and a rail of outn, which
    // M2 doesn't join; the block draws M1, of outn, inp, tail and vss. tail
    // crosses the cut, as M1 joins it; vss, a port of the block; and outn,
    // which only the part's own metal carries on its side, as M1 joins it;
    // outp and inn, which M2 alone joins, and which are no ports, don't.
    // One frame, with no row whose pattern has a `|`: no axis.
    let text = |block_taps: &str, outp_pin: bool| {
        let outp_track = if outp_pin {
            "                            u := track(w_outp := wire(\"outp\", contacts(row_m, \"outp\"), to = \"right\")),\n"
        } else {
            ""
        };
        let outp_port = if outp_pin {
            "                port(\"outp\", w_outp),\n"
        } else {
            ""
        };
        format!(
            "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_m, low, own),
                    right_end(row_m, low, own),
                ],
                rows = [
                    row_m := row(
                        \"M2\",
                        below = [
                            t := track(w_tail := wire(\"tail\", contacts(row_m, \"tail\"), to = \"left\")),
{outp_track}                        ],
                        sd = \"up\",
                    ),
                    low := rail(\"vss\"),
                    own := rail(\"outn\"),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"tail\", w_tail),
{outp_port}                port(\"vss\", low),
                port(\"outn\", own),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s, other{block_taps}),
                right_end(s, other{block_taps}),
            ],
            rows = [
                s := cells(half()),
                other := row(\"M1\", sd = \"up\"),
{rows}            ],
        ),
    ],
)
",
            rows = if block_taps.is_empty() {
                String::new()
            } else {
                "                taps := rail(\"outp\"),\n".to_string()
            },
        )
    };
    let part = |text: &str| -> Part {
        let variant = resolved_with(text, &pair_facts()).unwrap();
        let [half] = &variant.subcells[..] else {
            panic!("one subcell");
        };
        half.part.clone()
    };
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let found = part(&text("", false));
    assert_eq!(
        found,
        Part {
            name: "half".into(),
            devices: strings(&["M2"]),
            instances: Vec::new(),
            subcells: Vec::new(),
            ports: strings(&["outn", "tail", "vss"]),
            axis: false,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: Vec::new(),
        }
    );
    // Its message reads back as itself.
    use buffa::Message;
    assert_eq!(
        Part::decode(&found.message().encode_to_vec()),
        Ok(found.clone())
    );
    // A tap rail of outp in the block's own layout carries outp on the other
    // side: outp crosses the cut, and `half` pins it, for the block to join.
    assert_eq!(
        part(&text(", taps", true)).ports,
        strings(&["outn", "outp", "tail", "vss"])
    );
    // Without the rail, `half`'s pin of outp is of a net that crosses no cut.
    let refused = resolved_with(&text("", true), &pair_facts()).unwrap_err();
    assert!(
        refused.iter().any(|m| m
            .contains("port \"outp\" in `interface` does not cross this private subcell's cut")),
        "{refused:?}"
    );
}

#[test]
fn a_part_has_an_axis_where_its_one_frame_has_a_row_with_a_bar() {
    // Both of the pair in the subcell's one row with a `|`: tail is its
    // own now, so only vss crosses, and its axis is real. The same row
    // beside a second frame has no one axis, and a subcell that draws a
    // pair without one is refused, as is one whose row has no `|`.
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    // The block draws nothing of its own, and the subcell pins no tail,
    // which is its own.
    let one = |rows: &str, frames: usize| {
        let text = half_of(rows, frames, "\"M1\"")
            .replace("                other := row(\"M1\", sd = \"up\"),\n", "")
            .replace("left_end(s, other)", "left_end(s)")
            .replace("right_end(s, other)", "right_end(s)")
            .replace(
                "                        below = [t := track(w_tail := wire(\"tail\", contacts(row_m, \"tail\"), \
                 to = \"left\"))],\n",
                "",
            )
            .replace("                port(\"tail\", w_tail),\n", "");
        resolved_with(&text, &facts)
    };
    let variant = one("\"M1 | M2\"", 1).unwrap();
    let part = &variant.subcells[0].part;
    assert_eq!(
        (part.ports.clone(), part.axis),
        (vec!["vss".to_string()], true)
    );
    for (rows, frames) in [("\"M1 | M2\"", 2), ("\"M1 M2\"", 1)] {
        let refused = one(rows, frames).unwrap_err();
        assert!(
            refused.iter().any(|m| m.starts_with(
                "the subcell `half` draws the pair \"M1\" and \"M2\", but has no axis"
            )),
            "{rows} in {frames} frames: {refused:?}"
        );
    }
}

/// A diagram of a subcell inside a subcell: `half`, M1 | M2 and a tap row
/// of vss, pinned, its tail's wire optionally exported by `half_tail_port`,
/// placed by `whole`, whose own `whole_rows` stand after its row of cells, in
/// `whole_frames` frames, as `half_of` writes a second, whose `whole_ports`
/// export its interface ports, and whose `whole_statements` stand last; the
/// block's own layout places `whole` alone.
fn nested(
    half_tail_port: bool,
    whole_rows: &str,
    whole_ports: &str,
    whole_frames: usize,
    whole_statements: &str,
) -> String {
    let others: String = (1..whole_frames)
        .map(|k| {
            format!(
                "            frame(
                columns = [
                    left_end(low{k}),
                    right_end(low{k}),
                ],
                rows = [
                    low{k} := rail(\"vss\"),
                ],
            ),
"
            )
        })
        .collect();
    let (half_wire_label, half_tail) = if half_tail_port {
        ("w_tail := ", "                port(\"tail\", w_tail),\n")
    } else {
        ("", "")
    };
    let whole_interface = if whole_ports.is_empty() {
        String::new()
    } else {
        format!(
            "\n        interface = interface(\n            ports = [\n{whole_ports}            ],\n        ),"
        )
    };
    format!(
        "def whole():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(halves),
                    tail_col := column(\"tail\"),
                    right_end(halves),
                ],
                rows = [
                    halves := cells(half()),
{whole_rows}                ],
            ),
{others}        ],{whole_statements}{whole_interface}
    )


def half():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_m, low),
                    right_end(row_m, low),
                ],
                rows = [
                    row_m := row(
                        \"M1 | M2\",
                        below = [t := track({half_wire_label}wire(\"tail\", contacts(row_m, \"tail\"), to = \"left\"))],
                        sd = \"up\",
                    ),
                    low := rail(\"vss\"),
                ],
            ),
        ],
        interface = interface(
            ports = [
{half_tail}                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(wholes),
                right_end(wholes),
            ],
            rows = [
                wholes := cells(whole()),
            ],
        ),
    ],
)
"
    )
}

/// `whole`'s track that joins `half`'s tail to its column of tail.
const WHOLE_TAIL: &str =
    "                    t := track(wire(\"tail\", [contacts(halves, \"tail\"), tail_col])),\n";

#[test]
fn a_subcell_inside_a_subcell_is_owned_by_its_placer_and_pinned_at_every_level() {
    // `half` at level 2 owns M1 and M2, and tail crosses its cut, as
    // `whole`'s wire draws metal of it; `whole`, at level 1, owns them
    // through `half`, and only vss, a port of the block, crosses its own, as
    // nothing outside it joins tail. Its axis is `half`'s, which it places
    // alone in its one frame.
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    let text = nested(
        true,
        &format!("{WHOLE_TAIL}                    low := rail(\"vss\"),\n"),
        "                port(\"vss\", low),\n",
        1,
        "",
    );
    let text = text
        .replace("left_end(halves)", "left_end(halves, low)")
        .replace("right_end(halves)", "right_end(halves, low)");
    let variant = resolved_with(&text, &facts).unwrap();
    let found: Vec<(&str, usize, &Part)> = variant
        .subcells
        .iter()
        .map(|s| (s.name.as_str(), s.level, &s.part))
        .collect();
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        found,
        [
            (
                "whole",
                1,
                &Part {
                    name: "whole".into(),
                    devices: strings(&["M1", "M2"]),
                    instances: Vec::new(),
                    subcells: strings(&["half"]),
                    ports: strings(&["vss"]),
                    axis: true,
                    units: Vec::new(),
                    pictured: Vec::new(),
                    top_to_bottom: false,
                    top_to_bottom_devices: Vec::new(),
                    left_to_right_devices: strings(&["M1", "M2"]),
                }
            ),
            (
                "half",
                2,
                &Part {
                    name: "half".into(),
                    devices: strings(&["M1", "M2"]),
                    instances: Vec::new(),
                    subcells: Vec::new(),
                    ports: strings(&["tail", "vss"]),
                    axis: true,
                    units: Vec::new(),
                    pictured: Vec::new(),
                    top_to_bottom: false,
                    top_to_bottom_devices: Vec::new(),
                    left_to_right_devices: strings(&["M1", "M2"]),
                }
            ),
        ]
    );
    let read = read(&text, &schema()).unwrap();
    let levels: Vec<(String, usize)> = levels(&read)
        .into_iter()
        .map(|(name, (level, _))| (name, level))
        .collect();
    assert_eq!(levels, [("half".to_string(), 2), ("whole".to_string(), 1)]);
}

#[test]
fn a_net_that_crosses_a_cut_is_pinned_at_every_level_and_no_other() {
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    let low = "                    low := rail(\"vss\"),\n";
    let low_port = "                port(\"vss\", low),\n";
    // `whole` draws metal of tail, its column from edge to edge, its pin
    // as nothing else joins it, which `half` doesn't pin: refused in
    // `half`, naming the metal of `whole`'s that crosses its cut.
    let unpinned = resolved_with(
        &nested(
            false,
            low,
            &format!("{low_port}                port(\"tail\", tail_col),\n"),
            1,
            "",
        )
        .replace("left_end(halves)", "left_end(halves, low)")
        .replace("right_end(halves)", "right_end(halves, low)")
        .replace(
            "column(\"tail\")",
            "column(\"tail\", to = [\"top\", \"bottom\"])",
        ),
        &facts,
    )
    .unwrap_err();
    assert!(
        unpinned.iter().any(|m| m.contains(
            "crossing net \"tail\" of this private subcell has no active `port(...)` or \
             `forward(...)` declaration in `interface`"
        )),
        "{unpinned:?}"
    );
    // `half` pins tail, which nothing outside it joins, `whole` drawing no
    // metal of it: refused in `half`.
    let lone = resolved_with(
        &nested(true, low, low_port, 1, "")
            .replace("left_end(halves)", "left_end(halves, low)")
            .replace("right_end(halves)", "right_end(halves, low)")
            .replace("                    tail_col := column(\"tail\"),\n", ""),
        &facts,
    )
    .unwrap_err();
    assert!(
        lone.iter().any(|m| m
            .contains("port \"tail\" in `interface` does not cross this private subcell's cut")),
        "{lone:?}"
    );
    // `whole` pins tail, which nothing outside it joins: refused in
    // `whole`, a level up.
    let pinned = resolved_with(
        &nested(
            true,
            &format!("{WHOLE_TAIL}{low}"),
            &format!("{low_port}                port(\"tail\", edge_part(tail_col, \"top\")),\n"),
            1,
            "",
        )
        .replace("left_end(halves)", "left_end(halves, low)")
        .replace("right_end(halves)", "right_end(halves, low)")
        .replace("column(\"tail\")", "column(\"tail\", to = \"top\")"),
        &facts,
    )
    .unwrap_err();
    assert!(
        pinned.iter().any(|m| m
            .contains("port \"tail\" in `interface` does not cross this private subcell's cut")),
        "{pinned:?}"
    );
}

#[test]
fn a_placer_of_a_pair_has_its_callees_axis_or_none() {
    // `whole` places `half`, which draws the pair about its axis, beside a
    // second frame: it has no one axis, and is refused, naming the subcell
    // that draws the pair; and it may not waive the pair's matched group,
    // which another diagram draws.
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    facts.groups = vec![crate::MatchGroup {
        members: vec!["M1".into(), "M2".into()],
        equal_metal_coverage: false,
        no_unrelated_conductors: true,
        common_centroid: false,
        equal_second_moments: false,
    }];
    let text = nested(
        true,
        WHOLE_TAIL,
        "                port(\"vss\", low1),\n",
        2,
        "\n        statements = [\n            allow_unrelated_conductors([\"M1\", \"M2\"], why = \"a group of half's\"),\n        ],",
    );
    let refused = resolved_with(&text, &facts).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `whole` draws the pair \"M1\" and \"M2\", which the subcell `half` \
             draws, but has no axis"
        )),
        "{refused:?}"
    );
    assert!(
        refused.iter().any(|m| m.starts_with(
            "`allow_unrelated_conductors` in the subcell `whole` waives a matched group whose \
             \"M1\" the subcell `half` draws"
        )),
        "{refused:?}"
    );
    // Turned a quarter in `whole`'s row of cells: refused there too, by
    // the pair's reason, as `half` draws the pair.
    let turned = nested(
        true,
        WHOLE_TAIL,
        "                port(\"vss\", contact_set(halves, \"vss\")),\n",
        1,
        "",
    )
    .replace("cells(half())", "cells(half(), turned = {\"half\": 90})");
    let refused = resolved_with(&turned, &facts).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `half` is turned 90, but draws a pair of the schematic's about its axis"
        )),
        "{refused:?}"
    );
    // `whole` turned a quarter by the block, its callee `half` owning the
    // pair: refused by the pair's reason, as `whole`'s part owns what
    // `half`'s owns.
    let turned = nested(
        true,
        WHOLE_TAIL,
        "                port(\"vss\", contact_set(halves, \"vss\")),\n",
        1,
        "",
    )
    .replace(
        "cells(whole())",
        "cells(whole(), turned = {\"whole\": 270})",
    );
    let refused = resolved_with(&turned, &facts).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `whole` is turned 270, but draws a pair of the schematic's about its axis"
        )),
        "{refused:?}"
    );
}

#[test]
fn a_mirrored_callee_keeps_its_axis_for_its_placer() {
    // `half` mirrored in `whole`'s row of cells: its axis, at its x = 0,
    // stays there, so `whole`'s part has it too, composed, and passes.
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    let text = nested(
        true,
        &format!("{WHOLE_TAIL}                    low := rail(\"vss\"),\n"),
        "                port(\"vss\", low),\n",
        1,
        "",
    )
    .replace("left_end(halves)", "left_end(halves, low)")
    .replace("right_end(halves)", "right_end(halves, low)")
    .replace("cells(half())", "cells(half(), mirrored = [\"half\"])");
    let variant = resolved_with(&text, &facts).unwrap();
    let axes: Vec<(&str, bool)> = variant
        .subcells
        .iter()
        .map(|s| (s.name.as_str(), s.part.axis))
        .collect();
    assert_eq!(axes, [("whole", true), ("half", true)]);
}

#[test]
fn a_call_that_a_subcells_own_name_shadows_is_refused_by_both_readers() {
    // `whole` binds a formula `half` of its own, which shadows the file's
    // subcell `half` there, as in Python's function scope, so its call,
    // `cells(half(), when = half)`, names its formula: the whole file's
    // reader refuses it at the call, and so does the derived source's, which
    // prints the formula at its top, so that the two never disagree.
    let text = nested(true, WHOLE_TAIL, "", 1, "")
        .replace(
            "def whole():\n    return layout(",
            "def whole():\n    half = p().count > 0\n\n    return layout(",
        )
        .replace("cells(half())", "cells(half(), when = half)");
    let whole = messages(&text);
    assert!(
        whole.iter().any(|m| m.starts_with(
            "`half()` calls `half`, a formula of the subcell `whole`'s, which shadows the \
             file's `half` there"
        )),
        "{whole:?}"
    );
    let derived = "half = p().count > 0\n\n\n".to_string()
        + &text[text.find("    return layout(").unwrap()..text.find("\n\n\ndef half").unwrap()]
            .replacen("    return layout(", "layout(", 1)
            .lines()
            .map(|line| line.strip_prefix("    ").unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
        + "\n";
    let refused: Vec<String> = match read_derived(&derived, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    };
    assert!(
        refused
            .iter()
            .any(|m| m.starts_with("`half()` calls a formula")),
        "{derived}\n{refused:?}"
    );
}

#[test]
fn a_call_that_a_subcells_own_label_shadows_is_refused_by_both_readers() {
    // `whole` labels its row of cells `half`, as it calls `half()` there:
    // its own label shadows the file's subcell, so the call names the
    // label's thing, which is no subcell. The whole file's reader refuses
    // it at the call, and so does the derived source's, whose layout binds
    // the label.
    let text = nested(true, WHOLE_TAIL, "", 1, "").replace("halves", "half");
    assert!(text.contains("half := cells(half())"), "{text}");
    let whole = messages(&text);
    assert!(
        whole.iter().any(|m| m.starts_with(
            "`half()` calls `half`, a label of the subcell `whole`'s, which shadows the \
             file's `half` there"
        )),
        "{whole:?}"
    );
    let derived = text
        [text.find("    return layout(").unwrap()..text.find("\n\n\ndef half").unwrap()]
        .replacen("    return layout(", "layout(", 1)
        .lines()
        .map(|line| line.strip_prefix("    ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let refused: Vec<String> = match read_derived(&derived, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    };
    assert!(
        refused
            .iter()
            .any(|m| m.starts_with("`half()` calls a label")),
        "{derived}\n{refused:?}"
    );
}

#[test]
fn a_quarter_turn_of_a_transitive_owner_of_a_pair_is_refused_in_a_subcells_row() {
    // block → amp → stage → core, `core` drawing the pair about its axis:
    // `amp`, not the block, turns `stage` a quarter, and `stage` owns the
    // pair through `core` alone, so it is refused by the pair's reason
    // in `amp`'s row.
    let mut facts = pair_facts();
    facts.pairs = vec![("M1".into(), "M2".into())];
    let placer = |name: &str, callee: &str, turned: &str| {
        format!(
            "def {name}():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(r),
                    right_end(r),
                ],
                rows = [
                    r := cells({callee}(){turned}),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", contact_set(r, \"vss\")),
            ],
        ),
    )


"
        )
    };
    let text = placer("amp", "stage", ", turned = {\"stage\": 90}")
        + &placer("stage", "core", "")
        + "def core():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(row_m, low),
                    right_end(row_m, low),
                ],
                rows = [
                    row_m := row(\"M1 | M2\", sd = \"up\"),
                    low := rail(\"vss\"),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(amps),
                right_end(amps),
            ],
            rows = [
                amps := cells(amp()),
            ],
        ),
    ],
)
";
    let refused = resolved_with(&text, &facts).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `stage` is turned 90, but draws a pair of the schematic's about its axis"
        )),
        "{refused:?}"
    );
    // Upright, the chain resolves, `stage` and `amp` owning the pair
    // through `core`, each with its axis composed.
    let upright = resolved_with(&text.replace(", turned = {\"stage\": 90}", ""), &facts).unwrap();
    let found: Vec<(&str, usize, bool, &[String])> = upright
        .subcells
        .iter()
        .map(|s| {
            (
                s.name.as_str(),
                s.level,
                s.part.axis,
                s.part.devices.as_slice(),
            )
        })
        .collect();
    let pair = ["M1".to_string(), "M2".to_string()];
    assert_eq!(
        found,
        [
            ("amp", 1, true, &pair[..]),
            ("stage", 2, true, &pair[..]),
            ("core", 3, true, &pair[..]),
        ]
    );
}

#[test]
fn a_call_beyond_the_blocks_depth_is_refused_at_it_by_name() {
    // `half` stands at level 2: refused at its call in `whole` where the
    // block's depth is 1, naming the depth that it needs; none at 2.
    let text = nested(true, WHOLE_TAIL, "", 1, "");
    let document = read(&text, &schema()).unwrap();
    let deep: Vec<String> = beyond(&document, 1)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        deep,
        [
            "`half()` is called from the subcell `whole`, at level 2 of the block's subcells, but \
          the block's `subcell_depth` is 1, the levels that its build draws: nesting 2 levels \
          deep needs `subcell_depth = 2` on the block (`ledare_block`)"
        ]
    );
    assert!(beyond(&document, 2).is_empty());
}

#[test]
fn a_derived_source_is_its_scope_printed_apart_and_reads_as_one() {
    // `half` reads `b`, which reads `a`, and its own `d`; the block's
    // layout reads `c`. Each scope's derived source holds the top-level
    // formulas that it reads, in the file's order, then its own, then its
    // layout, without the notes; the block's keeps its call, which
    // `read_derived` reads as a subcell defined apart, where `read` refuses
    // it.
    let text = "\
\"\"\"The file's note.\"\"\"

a = 2
b = a * 3
c = 5


def half():
    \"\"\"The subcell's note.\"\"\"
    d = b + 1

    return layout(
        frames = [
            frame(
                columns = [
                    left_end(low),
                    right_end(low),
                ],
                rows = [
                    low := rail(\"vss\"),
                ],
            ),
        ],
        statements = [
            require(d > 0, why = \"d is positive\"),
        ],
        interface = interface(
            ports = [
                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cells(half()),
            ],
        ),
    ],
    statements = [
        require(c > 0, why = \"c is positive\"),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let half = derived(&document, Some("half")).unwrap();
    assert!(
        half.starts_with("a = 2\nb = a * 3\nd = b + 1\n\nlayout(\n"),
        "{half}"
    );
    assert!(!half.contains("note") && !half.contains("c = 5"), "{half}");
    let block = derived(&document, None).unwrap();
    assert!(block.starts_with("c = 5\n\nlayout(\n"), "{block}");
    assert!(block.contains("s := cells(half()),"), "{block}");
    assert_eq!(derived(&document, Some("nowhere")), None);
    // Each reads as a derived source, and the block's alone as no file.
    let schema = schema();
    read_derived(&half, &schema).unwrap();
    read_derived(&block, &schema).unwrap();
    let refused: Vec<String> = read(&block, &schema)
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(
        refused
            .iter()
            .any(|m| m.starts_with("`half()` calls no subcell of the file")),
        "{refused:?}"
    );
    let refused: Vec<String> = read_derived(text, &schema)
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert!(
        refused
            .iter()
            .any(|m| m.starts_with("a `def` in a derived source")),
        "{refused:?}"
    );
}

/// `exclude_fill` takes rows of cells and passive rows (resistors and
/// capacitors) together, checks each row once across both kinds, and
/// round-trips through `read`, `print`, `format`, `check_variants` and
/// `edit_in`.
#[test]
fn exclude_fill_takes_passive_rows_and_cells_together_and_round_trips_tools() {
    use variant::StatementKind;
    let mut facts = cells_facts();
    let device = |kind: DeviceKind, terminals: &[(&str, &str)]| Device {
        kind,
        terminals: terminals
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect(),
    };
    facts.devices.insert(
        "R1".into(),
        device(
            DeviceKind::Resistor,
            &[("a", "outp"), ("b", "mid"), ("body", "vss")],
        ),
    );
    facts.devices.insert(
        "R2".into(),
        device(
            DeviceKind::Resistor,
            &[("a", "mid"), ("b", "vss"), ("body", "vss")],
        ),
    );
    facts.devices.insert(
        "C1".into(),
        device(DeviceKind::Capacitor, &[("a", "outn"), ("b", "vss")]),
    );
    let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut facts.module.body
    else {
        unreachable!("the facts' module has a netlist");
    };
    netlist.nets.push("mid".into());

    let text = "\
layout(
    frames = [
        frame(
            columns = [
                left_end(arrays, chain, body, cap),
                right_end(arrays, chain, body, cap),
            ],
            rows = [
                arrays := cells(
                    \"XP | XN\",
                    mirrored = [\"XP\"],
                    above = [
                        t_top := track(wire(\"vss\", contacts(left(arrays), \"vss\"))),
                        t_low := track(wire(\"vss\", contacts(right(arrays), \"vss\"))),
                    ],
                ),
                chain := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\"),
                cap := capacitors(\"C1\", contacts = \"left\"),
            ],
        ),
    ],
    statements = [
        exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),
    ],
)
";
    let schema = schema();
    let document = read(text, &schema).unwrap();
    assert_eq!(print(&document), text);
    assert_eq!(format(text).unwrap(), text);

    let params = unset();
    let variants = [
        VariantFacts {
            name: "gf180mcuD".into(),
            parameters: &params,
            pdk: Pdk::new("gf180mcuD"),
            facts: &facts,
        },
        VariantFacts {
            name: "sky130A".into(),
            parameters: &params,
            pdk: Pdk::new("sky130A"),
            facts: &facts,
        },
    ];
    let report = check_variants(text, &document, &variants);
    assert_eq!(report.passed, ["gf180mcuD", "sky130A"]);
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);

    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &params, pdk.clone()).unwrap();
    let switches = switches(&document, &params, pdk);
    let resolved = resolve(&document, &switches, &values, &facts).unwrap();
    let [statement] = &resolved.statements[..] else {
        panic!("one statement: {:?}", resolved.statements);
    };
    assert_eq!(
        statement.kind,
        StatementKind::ExcludeFill {
            rows: vec![
                labelled_id(&resolved, "arrays"),
                labelled_id(&resolved, "chain"),
                labelled_id(&resolved, "cap"),
            ],
        }
    );
    assert_eq!(
        statement.why.as_deref(),
        Some("cells and passives keep the fill out")
    );

    // `stick_edit` preserves the mixed `exclude_fill` across a track move.
    let (edited, _) = edit_in(
        text,
        &document,
        None,
        &[Edit::Move {
            track: "t_low".into(),
            to: Place::Above("t_top".into()),
        }],
        &variants,
    )
    .unwrap();
    assert!(
        edited.contains(
            "exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),"
        ),
        "{edited}"
    );
    assert_eq!(format(&edited).unwrap(), edited);

    // A row excluded twice across mixed statements is refused.
    let twice = text.replace(
        "exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),",
        "exclude_fill(arrays, cap, why = \"first\"),\n        exclude_fill(chain, cap, why = \"second\"),",
    );
    let doc_twice = read(&twice, &schema).unwrap();
    let report_twice = check_variants(&twice, &doc_twice, &variants);
    assert!(report_twice.passed.is_empty());
    assert_eq!(
        report_twice
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        ["`cap` is excluded from the fill twice: name each row once, in one `exclude_fill`"]
    );

    // A mixed statement (one placed-block row and one passive row) whose span
    // includes another statement's passive row is left to `finish`'s geometric
    // check, because the mixed box may clear the middle row horizontally.
    let mixed_spanned = text.replace(
        "exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),",
        "exclude_fill(arrays, cap, why = \"outer\"),\n        exclude_fill(chain, why = \"middle\"),",
    );
    let doc_mixed = read(&mixed_spanned, &schema).unwrap();
    let report_mixed = check_variants(&mixed_spanned, &doc_mixed, &variants);
    assert!(
        report_mixed.diagnostics.is_empty(),
        "{:?}",
        report_mixed.diagnostics
    );

    // Where a statement's own named passive rows span another statement's
    // passive row in one frame's stack, the front end refuses at the spanning
    // statement, naming both.
    let three_passives = text
        .replace(
            "left_end(arrays, chain, body, cap),",
            "left_end(arrays, r1, body1, r2, body2, cap),",
        )
        .replace(
            "right_end(arrays, chain, body, cap),",
            "right_end(arrays, r1, body1, r2, body2, cap),",
        )
        .replace(
            "chain := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\"),",
            "r1 := resistors(\"R1\", body1 := rail(\"vss\"), tap = \"down\"),\n                r2 := resistors(\"R2\", body2 := rail(\"vss\"), tap = \"down\"),",
        );
    let spanned = three_passives.replace(
        "exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),",
        "exclude_fill(r1, cap, why = \"outer\"),\n        exclude_fill(r2, why = \"middle\"),",
    );
    let doc_spanned = read(&spanned, &schema).unwrap();
    let report_spanned = check_variants(&spanned, &doc_spanned, &variants);
    assert!(report_spanned.passed.is_empty());
    assert_eq!(report_spanned.diagnostics.len(), 1);
    let msg = &report_spanned.diagnostics[0].message;
    assert!(
        msg.contains("exclude_fill(r1, cap, why = \"outer\")")
            && msg.contains("`r2`")
            && msg.contains("exclude_fill(r2, why = \"middle\")"),
        "{msg}"
    );
    // The diagnostic points at the spanning statement, not the middle one.
    let span = report_spanned.diagnostics[0].range;
    assert_eq!(
        &spanned[span.start as usize..span.end as usize],
        "exclude_fill(r1, cap, why = \"outer\")"
    );

    // An unnamed passive row between two passive rows of one statement is allowed.
    let unnamed_middle = three_passives.replace(
        "exclude_fill(arrays, chain, cap, why = \"cells and passives keep the fill out\"),",
        "exclude_fill(r1, cap, why = \"outer\"),",
    );
    let doc_unnamed = read(&unnamed_middle, &schema).unwrap();
    let report_unnamed = check_variants(&unnamed_middle, &doc_unnamed, &variants);
    assert!(
        report_unnamed.diagnostics.is_empty(),
        "{:?}",
        report_unnamed.diagnostics
    );
}

/// The pair's facts with a MIM capacitor on each drain to vss, C1 on outn
/// and C2 on outp, the pairs' nets each other's images.
fn capped_facts() -> Facts {
    let mut facts = pair_facts();
    let cap = |a: &str| Device {
        kind: DeviceKind::Capacitor,
        terminals: [("a", a), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("C1".to_string(), cap("outn"));
    facts.devices.insert("C2".to_string(), cap("outp"));
    facts.images = [
        ("outn", "outp"),
        ("outp", "outn"),
        ("inp", "inn"),
        ("inn", "inp"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts
}

/// A subcell, holding a row with a `|` between two rows of a capacitor,
/// under `symmetry`, which its block calls alone.
fn capped_subcell(symmetry: &str) -> String {
    format!(
        "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(c1, row_m, low, c2),
                    right_end(c1, row_m, low, c2),
                ],
                rows = [
                    c1 := capacitors(\"C1\", contacts = \"right\"),
                    row_m := row(
                        \"M1 | M2\",
                        below = [t := track(wire(\"tail\", contacts(row_m, \"tail\")))],
                        sd = \"up\",
                    ),
                    low := rail(\"vss\"),
                    c2 := capacitors(\"C2\", contacts = \"right\"),
                ],
{symmetry}            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", low),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cells(half()),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_subcell_pictures_rows_of_a_capacitor_only_under_whole_frame_mirror_y() {
    // Under a whole-frame `mirror_y`, the subcell carries `top_to_bottom = true`
    // and records its top-to-bottom paired capacitors in `top_to_bottom_devices`.
    let whole = "                symmetry = [mirror_y(nets = schematic())],\n";
    let ok = resolved_with(&capped_subcell(whole), &capped_facts()).unwrap();
    let half = ok.subcells.iter().find(|s| s.name == "half").expect("half");
    assert!(half.part.top_to_bottom);
    assert_eq!(half.part.top_to_bottom_devices, ["C1", "C2"]);

    // Scoped `mirror_y(within = ...)` and `half_turn` without a whole-frame
    // `mirror_y` are still refused in a subcell.
    for (stmt, kind) in [
        (
            "                symmetry = [mirror_y(nets = schematic(), within = [c1, c2])],\n",
            "mirror_y",
        ),
        (
            "                symmetry = [half_turn(nets = schematic())],\n",
            "half_turn",
        ),
    ] {
        let refused = resolved_with(&capped_subcell(stmt), &capped_facts()).unwrap_err();
        let expected = format!(
            "this `{kind}` makes the rows of a capacitor `c1` and `c2` each other's images in a \
             subcell without a whole-frame `mirror_y`"
        );
        assert!(
            refused.iter().any(|m| m.contains(&expected)),
            "{stmt}: {refused:?}"
        );
    }

    // A half turn about two contacts pictures no pair, nor does the
    // subcell without a statement: neither is refused so.
    for symmetry in [
        "",
        "                symmetry = [half_turn(nets = schematic(), about = [contact_set(c1, \"outn\"), contact_set(c2, \"outp\")])],\n",
    ] {
        let found = resolved_with(&capped_subcell(symmetry), &capped_facts());
        if let Err(messages) = &found {
            assert!(
                !messages
                    .iter()
                    .any(|m| m.contains("in a subcell without a whole-frame")),
                "{messages:?}"
            );
        }
    }
    let plain = resolved_with(&capped_subcell(""), &capped_facts());
    assert!(
        plain.is_ok(),
        "a subcell of the same rows and no statement resolves as before: {plain:?}"
    );
}

/// The facts of a symmetric pair of MIM capacitors, C1 and C2, of two units
/// each, their top plates on top and their bottom plates on bn and bp, as
/// paired_tiles_test's `paired` declares them: square where `square` holds,
/// 5 um by 5 um, else 5 um by 8 um.
fn tiled_facts(square: bool) -> Facts {
    let cap = |b: &str| Device {
        kind: DeviceKind::Capacitor,
        terminals: [("a", "top"), ("b", b)]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let port = |role: Role| Port { role };
    let layers = ["m1", "m2", "m3", "m4", "m5"].map(String::from);
    Facts {
        module: schematic(&["top", "bn", "bp", "vss"]),
        devices: [("C1".to_string(), cap("bn")), ("C2".to_string(), cap("bp"))].into(),
        ports: [
            ("top".to_string(), port(Role::Signal)),
            ("bn".to_string(), port(Role::Signal)),
            ("bp".to_string(), port(Role::Signal)),
            ("vss".to_string(), port(Role::Ground)),
        ]
        .into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: vec![("C1".to_string(), "C2".to_string())],
        images: [("bn", "bp"), ("bp", "bn")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into(),
        pdk: PdkLayers {
            layers: layers.clone().into(),
            metals: layers.to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: [("C1", 2), ("C2", 2)]
            .map(|(c, n)| (c.to_string(), n))
            .into(),
        unit_sizes: Default::default(),
        capacitors: ["C1", "C2"]
            .map(|c| {
                let capacitor = cuts::Capacitor {
                    multiplier: 2,
                    square,
                };
                (c.to_string(), capacitor)
            })
            .into(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    }
}

/// A tile of [`tiled_facts`]' block, the subcell `name`: a row of capacitor
/// units, `row`, of `pattern`, `keywords` after its legs, which leave down
/// into a channel whose track takes the feet of each net of `feet` to a
/// column of the net, the first's left of the row and the second's right,
/// its pads strapped to a column of top on each side, every column a pin
/// from edge to edge; and, where `frames` is 2, a second frame of a tap row
/// of vss.
fn tile(
    name: &str,
    row: &str,
    pattern: &str,
    keywords: &str,
    feet: &[&str],
    frames: usize,
) -> String {
    let column = |net: &str| format!("{net}_col := column(\"{net}\", to = [\"bottom\", \"top\"])");
    let (left, right) = match feet {
        [left] => (vec![*left], Vec::new()),
        [left, right] => (vec![*left], vec![*right]),
        _ => panic!("one or two nets of feet"),
    };
    let joins: Vec<String> = (left.iter().map(|net| {
        format!("wire(\"{net}\", {net}_col, contacts({row}, \"{net}\"), layer = \"m5\")")
    }))
    .chain(right.iter().map(|net| {
        format!("wire(\"{net}\", contacts({row}, \"{net}\"), {net}_col, layer = \"m5\")")
    }))
    .collect();
    let second = if frames == 2 {
        "            frame(
                columns = [
                    left_end(low),
                    right_end(low),
                ],
                rows = [
                    low := rail(\"vss\"),
                ],
            ),
"
    } else {
        ""
    };
    let mut ports = vec![
        "                port(\"top\", sites = {\"l\": top_left, \"r\": top_right}),\n".to_string(),
    ];
    for net in feet {
        ports.push(format!("                port(\"{net}\", {net}_col),\n"));
    }
    if frames == 2 {
        ports.push("                port(\"vss\", low),\n".to_string());
    }
    format!(
        "def {name}():
    return layout(
        frames = [
            frame(
                columns = [
                    top_left := column(\"top\", to = [\"bottom\", \"top\"]),
{left_columns}                    left_end({row}),
                    right_end({row}),
{right_columns}                    top_right := column(\"top\", to = [\"bottom\", \"top\"]),
                ],
                rows = [
                    {row} := capacitor_units(\"{pattern}\", legs = \"down\"{keywords}),
                    feet := track({wires}),
                ],
                straps = [
                    strap(\"top\", top_left, contacts({row}, \"top\"), top_right, layer = \"m5\"),
                ],
            ),
{second}        ],
        interface = interface(
            ports = [
{ports}            ],
        ),
    )


",
        left_columns = left
            .iter()
            .map(|net| format!("                    {},\n", column(net)))
            .collect::<String>(),
        right_columns = right
            .iter()
            .map(|net| format!("                    {},\n", column(net)))
            .collect::<String>(),
        wires = joins.join(", "),
        ports = ports.concat(),
    )
}

/// A block of [`tiled_facts`]' that places each of `subcells`, a subcell's
/// name and its row of cells' keywords after its call, in a row of cells of
/// its own, labelled `p0`, `p1`, ..., over `rows`, each a band's label and
/// its definition, and a tie, after the defs `defs`.
fn tiled_block(defs: &str, subcells: &[(&str, &str)], rows: &[(&str, &str)]) -> String {
    let labels: Vec<String> = (0..subcells.len()).map(|k| format!("p{k}")).collect();
    let cells: String = (subcells.iter().zip(&labels))
        .map(|((name, keywords), label)| {
            format!("                {label} := cells({name}(){keywords}),\n")
        })
        .chain((rows.iter()).map(|(label, row)| format!("                {label} := {row},\n")))
        .collect();
    let bands: Vec<&str> = (labels.iter().map(String::as_str))
        .chain(rows.iter().map(|(label, _)| *label))
        .chain(["tie"])
        .collect();
    let bands = bands.join(", ");
    format!(
        "{defs}layout(
    frames = [
        frame(
            columns = [
                left_end({bands}),
                right_end({bands}),
            ],
            rows = [
{cells}                tie := rail(\"vss\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"vss\", tie),
        ],
    ),
)
"
    )
}

#[test]
fn a_tiles_part_counts_its_units_of_a_capacitor_that_it_draws_in_part() {
    // Two tiles, each one unit of C1 and one of C2 about its axis, as
    // paired_tiles_test's `paired` draws them: each owns both, counts one
    // unit of each, pictures the pair, and has both of C1's and C2's nets
    // as ports, as the rest of each stands outside its cut.
    let defs = tile("t0", "r0", "C1 | C2", "", &["bn", "bp"], 1)
        + &tile("t1", "r1", "C1 | C2", "", &["bn", "bp"], 1);
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let variant = resolved_with(&text, &tiled_facts(true)).unwrap();
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let tile_part = |name: &str| Part {
        name: name.into(),
        devices: strings(&["C1", "C2"]),
        instances: Vec::new(),
        subcells: Vec::new(),
        ports: strings(&["bn", "bp", "top"]),
        axis: true,
        units: vec![("C1".to_string(), 1), ("C2".to_string(), 1)],
        pictured: strings(&["C1", "C2"]),
        top_to_bottom: false,
        top_to_bottom_devices: Vec::new(),
        left_to_right_devices: strings(&["C1", "C2"]),
    };
    let found: Vec<&Part> = variant.subcells.iter().map(|s| &s.part).collect();
    assert_eq!(found, [&tile_part("t0"), &tile_part("t1")]);
    // Its message reads back as itself.
    use buffa::Message;
    assert_eq!(
        Part::decode(&found[0].message().encode_to_vec()),
        Ok(found[0].clone())
    );
    // What its subtree holds of each, for the centroid guard: its count of
    // a capacitor drawn in part, every unit of one that it names whole.
    assert_eq!((found[0].holds("C1", 2), found[0].holds("C2", 2)), (1, 1));
    // Placed by `tiles`, at level 1, which draws every unit of each through
    // them, and so counts none and pictures none, but owns both, has their
    // axis, and pins C1's and C2's nets, which are ports of the block.
    let tiles = "def tiles():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(upper, lower),
                    right_end(upper, lower),
                ],
                rows = [
                    upper := cells(t0()),
                    lower := cells(t1()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"top\", sites = {\"u\": contact_set(upper, \"top\"), \"l\": contact_set(lower, \"top\")}),
                port(\"bn\", sites = {\"u\": contact_set(upper, \"bn\"), \"l\": contact_set(lower, \"bn\")}),
                port(\"bp\", sites = {\"u\": contact_set(upper, \"bp\"), \"l\": contact_set(lower, \"bp\")}),
            ],
        ),
    )


";
    let through = tiled_block(&(defs.clone() + tiles), &[("tiles", "")], &[]);
    let variant = resolved_with(&through, &tiled_facts(true)).unwrap();
    let placer = (variant.subcells.iter())
        .find(|s| s.name == "tiles")
        .expect("the placer");
    assert_eq!(
        placer.part,
        Part {
            name: "tiles".into(),
            devices: strings(&["C1", "C2"]),
            instances: Vec::new(),
            subcells: strings(&["t0", "t1"]),
            ports: strings(&["bn", "bp", "top"]),
            axis: true,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: strings(&["C1", "C2"]),
        }
    );
    assert_eq!(placer.part.holds("C1", 2), 2);
}

#[test]
fn a_capacitor_that_tiles_draw_in_part_is_held_to_its_multiplier_and_its_turns() {
    let both = |name: &str, row: &str, keywords: &str| {
        tile(name, row, "C1 | C2", keywords, &["bn", "bp"], 1)
    };
    // One tile alone draws one of each two units: refused at the block's
    // layout, naming each diagram's count.
    let alone = tiled_block(&both("t0", "r0", ""), &[("t0", "")], &[]);
    let refused = resolved_with(&alone, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m
            == "\"C1\" has 2 units in the schematic, but the diagrams that draw it in rows of \
                capacitor units draw 1 between them, 1 in the subcell `t0`: a capacitor drawn \
                in part draws as many units in all as its multiplier"),
        "{refused:?}"
    );
    // A row of its own in the block's own layout beside the tiles' units.
    let defs = both("t0", "r0", "") + &both("t1", "r1", "");
    let whole = tiled_block(
        &defs,
        &[("t0", ""), ("t1", "")],
        &[("own", "capacitors(\"C1\", contacts = \"left\")")],
    );
    let refused = resolved_with(&whole, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "\"C1\" is drawn by a row of its own in the block's own layout, and the subcell `t0` \
             draws units of it in rows of capacitor units"
        )),
        "{refused:?}"
    );
    // Units that aren't square, turned a quarter in one tile and not in the
    // other: refused at the later tile's row.
    let defs = both("t0", "r0", ", turned = {\"C1\": 90, \"C2\": 90}") + &both("t1", "r1", "");
    let turned = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&turned, &tiled_facts(false)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "\"C1\" isn't square, but its units in the subcell `t0` stand turned a quarter in \
             the block's frame and those in the subcell `t1` don't"
        )),
        "{refused:?}"
    );
    // Square, they may stand turned alike or not.
    assert!(resolved_with(&turned, &tiled_facts(true)).is_ok());
    // Not square, turned a quarter in one tile and three quarters in the
    // other: alike, as LVS compares them.
    let defs = both("t0", "r0", ", turned = {\"C1\": 90, \"C2\": 90}")
        + &both("t1", "r1", ", turned = {\"C1\": 270, \"C2\": 270}");
    let alike = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    assert!(resolved_with(&alike, &tiled_facts(false)).is_ok());
    // A tile that draws the pair, turned a quarter by its row of cells, is
    // refused for good, as the turn would lay its axis across the block's.
    let defs = both("t0", "r0", "") + &both("t1", "r1", "");
    let quarter = tiled_block(&defs, &[("t0", ""), ("t1", ", turned = {\"t1\": 90}")], &[]);
    let refused = resolved_with(&quarter, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `t1` is turned 90, but draws a pair of the schematic's about its axis"
        )),
        "{refused:?}"
    );
}

#[test]
fn a_pair_in_tiles_stands_as_many_units_of_each_member_in_each() {
    // Each tile draws both units of one member: the pair stands apart in
    // two tiles, refused at each tile's row, naming its counts.
    let defs =
        tile("t0", "r0", "C1 C1", "", &["bn"], 1) + &tile("t1", "r1", "C2 C2", "", &["bp"], 1);
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&text, &tiled_facts(true)).unwrap_err();
    for (tile, (m, n)) in [("t0", (2, 0)), ("t1", (0, 2))] {
        let words = format!(
            "the subcell `{tile}` draws {m} units of \"C1\" and {n} of \"C2\", a pair of the \
             schematic's that several diagrams draw: each diagram that draws units of a pair's \
             member draws as many of the other, its mirrored rows of units and its tiles \
             picturing the pair about its axis"
        );
        assert!(refused.contains(&words), "{tile}: {refused:?}");
    }
}

#[test]
fn a_tile_that_draws_a_pair_in_part_has_one_axis() {
    // A tile whose row of units has no `|`, or whose row with one stands
    // in one frame of two, which have no one axis: each refused, as a tile
    // that draws a pair, some units of each member, pictures it about its
    // axis.
    for (pattern, frames) in [("C1 C2", 1), ("C1 | C2", 2)] {
        let defs = tile("t0", "r0", pattern, "", &["bn", "bp"], frames)
            + &tile("t1", "r1", "C1 | C2", "", &["bn", "bp"], 1);
        let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
        let refused = resolved_with(&text, &tiled_facts(true)).unwrap_err();
        assert!(
            refused.iter().any(|m| m
                .starts_with("the subcell `t0` draws the pair \"C1\" and \"C2\", but has no axis")),
            "{pattern} in {frames} frames: {refused:?}"
        );
    }
}

#[test]
fn a_subcell_pictures_rows_of_units_only_under_whole_frame_mirror_y() {
    // Two rows of units whose legs leave opposite ways under a whole-frame
    // `mirror_y` in a subcell are accepted, carrying `top_to_bottom = true`
    // and `top_to_bottom_devices = ["C1", "C2"]` with `axis = false`.
    let text = "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    top_col := column(\"top\", to = [\"bottom\", \"top\"]),
                    left_end(upper, tie, lower),
                    right_end(upper, tie, lower),
                    bn_col := column(\"bn\", to = [\"bottom\", \"top\"]),
                    bp_col := column(\"bp\", to = [\"bottom\", \"top\"]),
                ],
                rows = [
                    upper_feet := track(wire(\"bn\", contacts(upper, \"bn\"), bn_col, layer = \"m5\")),
                    upper := capacitor_units(\"C1 C1\", legs = \"up\"),
                    tie := rail(\"vss\"),
                    lower := capacitor_units(\"C2 C2\", legs = \"down\"),
                    lower_feet := track(wire(\"bp\", contacts(lower, \"bp\"), bp_col, layer = \"m5\")),
                ],
                straps = [
                    strap(\"top\", top_col, contacts(upper, \"top\"), layer = \"m5\"),
                    strap(\"top\", top_col, contacts(lower, \"top\"), layer = \"m5\"),
                ],
                symmetry = [
                    mirror_y(nets = schematic()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"top\", top_col),
                port(\"bn\", bn_col),
                port(\"bp\", bp_col),
                port(\"vss\", tie),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cells(half()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"top\", contact_set(s, \"top\")),
            port(\"bn\", contact_set(s, \"bn\")),
            port(\"bp\", contact_set(s, \"bp\")),
            port(\"vss\", contact_set(s, \"vss\")),
        ],
    ),
)
";
    let ok = resolved_with(text, &tiled_facts(true)).unwrap();
    let half = ok.subcells.iter().find(|s| s.name == "half").expect("half");
    assert!(!half.part.axis);
    assert!(half.part.top_to_bottom);
    assert_eq!(half.part.top_to_bottom_devices, ["C1", "C2"]);

    // Without a whole-frame `mirror_y` (`within` or `half_turn` alone), the
    // subcell is still refused.
    for (sym, kind) in [
        (
            "mirror_y(nets = schematic(), within = [upper, lower]),",
            "mirror_y",
        ),
        ("half_turn(nets = schematic()),", "half_turn"),
    ] {
        let scoped = text.replace("mirror_y(nets = schematic()),", sym);
        let refused = resolved_with(&scoped, &tiled_facts(true)).unwrap_err();
        let expected = format!(
            "this `{kind}` makes the rows of capacitor units `upper` and `lower` each other's \
             images in a subcell without a whole-frame `mirror_y`"
        );
        assert!(
            refused.iter().any(|m| m.contains(&expected)),
            "{sym}: {refused:?}"
        );
    }
}

/// The facts of one MIM capacitor, CM, of two units, from top, a port, to
/// mid, a net of the block's that no port and no other device has.
fn split_facts() -> Facts {
    let mut facts = tiled_facts(true);
    facts.module = schematic(&["top", "mid", "vss"]);
    facts.devices = [(
        "CM".to_string(),
        Device {
            kind: DeviceKind::Capacitor,
            terminals: [("a", "top"), ("b", "mid")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    )]
    .into();
    facts.ports.retain(|net, _| net == "top" || net == "vss");
    facts.pairs = Vec::new();
    facts.images = Default::default();
    facts.units = [("CM".to_string(), 2)].into();
    facts.capacitors = [(
        "CM".to_string(),
        cuts::Capacitor {
            multiplier: 2,
            square: true,
        },
    )]
    .into();
    facts
}

#[test]
fn a_net_inside_a_capacitor_drawn_in_part_crosses_each_tiles_cut_and_not_its_placers() {
    // CM's units, one in each tile: mid, which CM alone joins, crosses each
    // tile's cut, as CM's other unit stands outside it, so each tile pins
    // it; and the placer, which holds both units, has no port of mid. (The
    // sibling tile draws metal on mid too, so mid would cross the cut even
    // without the partial-capacitor condition; the count's message is what
    // that condition adds.)
    let tile_of = |name: &str, row: &str| tile(name, row, "CM", "", &["mid"], 1);
    let defs = tile_of("t0", "r0") + &tile_of("t1", "r1");
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let variant = resolved_with(&text, &split_facts()).unwrap();
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    for subcell in &variant.subcells {
        assert_eq!(
            (subcell.part.ports.clone(), subcell.part.units.clone()),
            (strings(&["mid", "top"]), vec![("CM".to_string(), 1)]),
            "{}",
            subcell.name
        );
    }
    // A tile that doesn't pin it is refused, naming the capacitor's count.
    let unpinned = defs.replacen("                port(\"mid\", mid_col),\n", "", 1);
    let text = tiled_block(&unpinned, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&text, &split_facts()).unwrap_err();
    assert!(
        refused.iter().any(|m| m.contains(
            "crossing net \"mid\" of this private subcell has no active `port(...)` or \
             `forward(...)` declaration in `interface`"
        )),
        "{refused:?}"
    );
    // Placed by `tiles`, whose subtree draws both of CM's units: CM stands
    // whole in its cut, so mid crosses none of its own, and only top does;
    // each tile still pins mid, as the other's unit stands outside it.
    let tiles = "def tiles():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(upper, lower),
                    right_end(upper, lower),
                ],
                rows = [
                    upper := cells(t0()),
                    lower := cells(t1()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"top\", sites = {\"u\": contact_set(upper, \"top\"), \"l\": contact_set(lower, \"top\")}),
            ],
        ),
    )


";
    let through = tiled_block(&(defs.clone() + tiles), &[("tiles", "")], &[]);
    let variant = resolved_with(&through, &split_facts()).unwrap();
    let part = |name: &str| {
        let found = variant.subcells.iter().find(|s| s.name == name);
        found.expect("the subcell").part.clone()
    };
    assert_eq!(
        (part("tiles").ports, part("tiles").units),
        (strings(&["top"]), Vec::new())
    );
    assert_eq!(part("t0").ports, strings(&["mid", "top"]));
}

/// The pair's facts with two resistors R1 (vdd..outn) and R2 (vdd..outp) on
/// body `vss`, plus a MIM capacitor C1 on outn..vss.
fn resistor_image_facts() -> Facts {
    let mut facts = capped_facts();
    let res = |b: &str| Device {
        kind: DeviceKind::Resistor,
        terminals: [("a", "vdd"), ("b", b), ("body", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("R1".to_string(), res("outn"));
    facts.devices.insert("R2".to_string(), res("outp"));
    facts.devices.insert("R3".to_string(), res("outn"));
    facts.devices.insert("R4".to_string(), res("outp"));
    facts
}

#[test]
fn resistors_require_tap_and_order_body_by_tap_side() {
    let facts = resistor_image_facts();
    let schema = schema();

    // Missing `tap` is refused at read time with what to write.
    let missing = "layout(
    frames = [
        frame(
            columns = [
                left_end(r1, b1),
                right_end(r1, b1),
            ],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\")),
            ],
        ),
    ],
)
";
    let errs = read(missing, &schema).unwrap_err();
    assert!(
        errs.iter().any(|d| d.message
            == "`resistors` takes `tap = `, which is left out: write `tap = \"down\"` (tap below) \
                or `tap = \"up\"` (tap above)"),
        "{errs:?}"
    );

    // Invalid `tap` value is refused as a Side formula.
    let invalid = missing.replace(
        "resistors(\"R1\", b1 := rail(\"vss\"))",
        "resistors(\"R1\", b1 := rail(\"vss\"), tap = \"left\")",
    );
    let errs = resolved_with(&invalid, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`resistors`' `tap` is of type `Side`") && m.contains("\"left\"")),
        "{errs:?}"
    );

    // Valid mirror_y pair: tap="down" puts b1 below r1; tap="up" puts b2
    // above r2, so frame.rows is [r1, b1, mid, b2, r2], print/format
    // round-trip cleanly, and `within = [r1, r2]` carries outer body rails.
    let valid = "layout(
    frames = [
        frame(
            columns = [
                left_end(r1, b1, mid, b2, r2),
                right_end(r1, b1, mid, b2, r2),
            ],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\"),
                mid := rail(\"vss\"),
                r2 := resistors(\"R2\", b2 := rail(\"vss\"), tap = \"up\", turned = [\"R2\"]),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
)
";
    let doc = read(valid, &schema).unwrap();
    assert_eq!(print(&doc), valid);
    assert_eq!(format(valid).unwrap(), valid);
    let variant = resolved_with(valid, &facts).unwrap();
    let frame = variant.frame(variant.frames[0]);
    let names: Vec<Option<&str>> = frame
        .rows
        .iter()
        .map(|&id| variant.thing(id).label.as_deref())
        .collect();
    assert_eq!(
        names,
        [Some("r1"), Some("b1"), Some("mid"), Some("b2"), Some("r2")]
    );
    let [statement] = &frame.symmetry[..] else {
        panic!("one statement");
    };
    let line_pairs: Vec<(Option<&str>, Option<&str>)> = statement
        .judged
        .lines
        .iter()
        .map(|&(a, b)| {
            (
                variant.thing(a).label.as_deref(),
                variant.thing(b).label.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        line_pairs,
        [
            (Some("r1"), Some("r2")),
            (Some("b1"), Some("b2")),
            (Some("mid"), Some("mid")),
        ]
    );

    // Outward taps with `within = [r1, r2]` carry both outer body rails.
    let outward_within = "layout(
    frames = [
        frame(
            columns = [
                left_end(b1, r1, mid, r2, b2),
                right_end(b1, r1, mid, r2, b2),
            ],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"up\"),
                mid := rail(\"vss\"),
                r2 := resistors(\"R2\", b2 := rail(\"vss\"), tap = \"down\", turned = [\"R2\"]),
            ],
            symmetry = [
                mirror_y(nets = schematic(), within = [r1, r2]),
            ],
        ),
    ],
)
";
    let variant = resolved_with(outward_within, &facts).unwrap();
    let frame = variant.frame(variant.frames[0]);
    let names: Vec<Option<&str>> = frame
        .rows
        .iter()
        .map(|&id| variant.thing(id).label.as_deref())
        .collect();
    assert_eq!(
        names,
        [Some("b1"), Some("r1"), Some("mid"), Some("r2"), Some("b2")]
    );
    let line_pairs: Vec<(Option<&str>, Option<&str>)> = frame.symmetry[0]
        .judged
        .lines
        .iter()
        .map(|&(a, b)| {
            (
                variant.thing(a).label.as_deref(),
                variant.thing(b).label.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        line_pairs,
        [
            (Some("b1"), Some("b2")),
            (Some("r1"), Some("r2")),
            (Some("mid"), Some("mid")),
        ]
    );
}

#[test]
fn resistor_images_refuses_invalid_top_to_bottom_pairings() {
    let facts = resistor_image_facts();

    // 1. Two resistor rows both setting `tap = "down"` shift their `body`
    //    rails so `r1` pairs with `b2`: specific hint tells the author to
    //    write `tap = "up"` on one.
    let same_tap = "layout(
    frames = [
        frame(
            columns = [
                left_end(r1, b1, mid, r2, b2),
                right_end(r1, b1, mid, r2, b2),
            ],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\"),
                mid := rail(\"vss\"),
                r2 := resistors(\"R2\", b2 := rail(\"vss\"), tap = \"down\"),
            ],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
)
";
    let errs = resolved_with(same_tap, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("both set `tap = \"down\"`")
            && m.contains("write `tap = \"up\"` on `r2` (taps inward) or on `r1` (taps outward)")),
        "{errs:?}"
    );

    // 2. Single resistor row alone in a mirror_y frame pairs with its own body.
    let alone = "layout(
    frames = [
        frame(
            columns = [left_end(r1, b1), right_end(r1, b1)],
            rows = [r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\")],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
)
";
    let errs = resolved_with(alone, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("its own `body` rail") && m.contains("top-to-bottom image")),
        "{errs:?}"
    );

    // 3. A `|` resistor row paired top to bottom with another resistor row.
    let axed = "layout(
    frames = [
        frame(
            columns = [left_end(r1, b1, b2, r2), right_end(r1, b1, b2, r2)],
            rows = [
                r1 := resistors(\"R1 | R2\", b1 := rail(\"vss\"), tap = \"down\"),
                r2 := resistors(\"R3 R4\", b2 := rail(\"vss\"), tap = \"up\"),
            ],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
)
";
    let errs = resolved_with(axed, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("has an axis (`|`)")),
        "{errs:?}"
    );

    // 4. A resistor row paired with a capacitor row.
    let mixed = "layout(
    frames = [
        frame(
            columns = [left_end(r1, b1, c1), right_end(r1, b1, c1)],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\"),
                c1 := capacitors(\"C1\", contacts = \"left\"),
            ],
            symmetry = [mirror_y(nets = schematic())],
        ),
    ],
)
";
    let errs = resolved_with(mixed, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("a row of resistors and a row of another kind")),
        "{errs:?}"
    );

    // 5. Two resistor rows paired top to bottom inside a subcell are accepted
    //    under a whole-frame `mirror_y`, and refused under `within` or
    //    `half_turn` without a whole-frame `mirror_y`.
    let subcell = "def half():
    return layout(
        frames = [
            frame(
                columns = [left_end(r1, b1, row_m, b2, r2), right_end(r1, b1, row_m, b2, r2)],
                rows = [
                    r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"down\"),
                    row_m := row(
                        \"M1 | M2\",
                        below = [t := track(wire(\"tail\", contacts(row_m, \"tail\")))],
                        sd = \"up\",
                    ),
                    r2 := resistors(\"R2\", b2 := rail(\"vss\"), tap = \"up\", turned = [\"R2\"]),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
    )


layout(
    frames = [
        frame(
            columns = [left_end(s), right_end(s)],
            rows = [s := cells(half())],
        ),
    ],
)
";
    let mut sub_facts = facts.clone();
    sub_facts.devices.remove("R3");
    sub_facts.devices.remove("R4");
    sub_facts.devices.remove("C1");
    sub_facts.devices.remove("C2");
    let ok = resolved_with(subcell, &sub_facts);
    if let Err(errs) = &ok {
        assert!(
            !errs
                .iter()
                .any(|m| m.contains("in a subcell without a whole-frame")),
            "{errs:?}"
        );
    }
    let scoped = subcell.replace(
        "symmetry = [mirror_y(nets = schematic())],",
        "symmetry = [mirror_y(nets = schematic(), within = [r1, r2])],",
    );
    let errs = resolved_with(&scoped, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "makes the rows of resistors `r1` and `r2` each other's images in a subcell without \
             a whole-frame `mirror_y`"
        )),
        "{errs:?}"
    );
    let ht = subcell.replace(
        "symmetry = [mirror_y(nets = schematic())],",
        "symmetry = [half_turn(nets = schematic())],",
    );
    let errs = resolved_with(&ht, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "makes the rows of resistors `r1` and `r2` each other's images in a subcell without \
             a whole-frame `mirror_y`"
        )),
        "{errs:?}"
    );
}

#[test]
fn top_to_bottom_only_subcell_sets_part_fields_and_composes_across_levels() {
    // A `mirror_y`-only transistor-pair subcell (no `|`) carries `axis = false`,
    // `top_to_bottom = true`, and passes `cuts::Tree::check`, while a quarter
    // turn is still refused; and an outer subcell calling it inherits
    // `top_to_bottom = true` (and carries its devices in `top_to_bottom_devices`
    // so a vertical `M0 | M0` in `outer` doesn't conflate axes).
    let mut facts = pair_facts();
    facts.module = schematic(&["outn", "outp", "inp", "inn", "tail", "bias", "vss"]);
    for port in ["outn", "outp", "inp", "inn", "bias"] {
        facts
            .ports
            .insert(port.to_string(), Port { role: Role::Signal });
    }
    facts.pairs.push(("M1".to_string(), "M2".to_string()));
    facts.images = [
        ("inp", "inn"),
        ("inn", "inp"),
        ("outn", "outp"),
        ("outp", "outn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts.devices.insert(
        "M0".to_string(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [("d", "tail"), ("g", "bias"), ("s", "vss"), ("b", "vss")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    );
    let diagram = "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(upper, tie, lower), right_end(upper, tie, lower)],
                rows = [
                    upper := row(
                        \"M1\",
                        above = [t_outn := track(w_outn := wire(\"outn\", contacts(upper, \"outn\")))],
                        below = [t_inp := track(w_inp := wire(\"inp\", gate(upper, \"inp\")))],
                        sd = \"up\",
                    ),
                    tie := rail(\"vss\"),
                    lower := row(
                        \"M2\",
                        above = [t_inn := track(w_inn := wire(\"inn\", gate(lower, \"inn\")))],
                        below = [t_outp := track(w_outp := wire(\"outp\", contacts(lower, \"outp\")))],
                        sd = \"down\",
                    ),
                ],
                straps = [
                    s_tail := strap(\"tail\", contacts(upper, \"tail\"), contacts(lower, \"tail\")),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
        interface = interface(
            ports = [
                port(\"outn\", w_outn),
                port(\"inp\", w_inp),
                port(\"vss\", tie),
                port(\"inn\", w_inn),
                port(\"outp\", w_outp),
                port(\"tail\", s_tail),
            ],
        ),
    )


def stage():
    return layout(
        frames = [
            frame(
                columns = [left_end(s, tail_m), right_end(s, tail_m)],
                rows = [
                    s := cells(core()),
                    tail_m := row(
                        \"M0 | M0\",
                        below = [t_bias := track(w_bias := wire(\"bias\", gate(tail_m, \"bias\")))],
                        sd = \"down\",
                    ),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"bias\", w_bias),
                port(\"outn\", contact_set(s, \"outn\")),
                port(\"inp\", contact_set(s, \"inp\")),
                port(\"vss\", contact_set(s, \"vss\")),
                port(\"inn\", contact_set(s, \"inn\")),
                port(\"outp\", contact_set(s, \"outp\")),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(o), right_end(o)],
            rows = [o := cells(stage())],
        ),
    ],
    interface = interface(
        ports = [
            port(\"bias\", contact_set(o, \"bias\")),
            port(\"outn\", contact_set(o, \"outn\")),
            port(\"inp\", contact_set(o, \"inp\")),
            port(\"vss\", contact_set(o, \"vss\")),
            port(\"inn\", contact_set(o, \"inn\")),
            port(\"outp\", contact_set(o, \"outp\")),
        ],
    ),
)
";
    let variant = resolved_with(diagram, &facts).unwrap();
    let core = variant
        .subcells
        .iter()
        .find(|s| s.name == "core")
        .expect("core");
    let stage = variant
        .subcells
        .iter()
        .find(|s| s.name == "stage")
        .expect("stage");
    assert!(!core.part.axis);
    assert!(core.part.top_to_bottom);
    assert_eq!(core.part.top_to_bottom_devices, ["M1", "M2"]);
    assert!(stage.part.axis);
    assert!(!stage.part.top_to_bottom);
    assert_eq!(stage.part.top_to_bottom_devices, ["M1", "M2"]);

    // Turning the `mirror_y`-only paired subcell a quarter is still refused.
    let turned = diagram.replace(
        "s := cells(core()),",
        "s := cells(core(), turned = {\"core\": 90}),",
    );
    let errs = resolved_with(&turned, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("the subcell `core` is turned 90, but draws a pair")),
        "{errs:?}"
    );
}

#[test]
fn top_to_bottom_refuses_unmirrored_mos_borrowed_flag_and_wrapper_without_own_axis() {
    let mut facts = pair_facts();
    facts.module = schematic(&["outn", "outp", "inp", "inn", "tail", "bias", "vss"]);
    for port in ["outn", "outp", "inp", "inn", "bias"] {
        facts
            .ports
            .insert(port.to_string(), Port { role: Role::Signal });
    }
    facts.pairs.push(("M1".to_string(), "M2".to_string()));
    facts.images = [
        ("inp", "inn"),
        ("inn", "inp"),
        ("outn", "outp"),
        ("outp", "outn"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    facts.devices.insert(
        "M0".to_string(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [("d", "tail"), ("g", "bias"), ("s", "vss"), ("b", "vss")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    );

    // 1. A Stick subcell with `M1 / M2` side by side in one row under a
    //    whole-frame `mirror_y` (not pairing two distinct rows) gets no credit
    //    in `top_to_bottom_devices` and is refused.
    let side_by_side = "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(top, pair, bottom), right_end(top, pair, bottom)],
                rows = [
                    top := rail(\"vss\"),
                    pair := row(
                        \"M1 / M2\",
                        above = [t_out := track(w_outn := wire(\"outn\", contacts(pair, \"outn\")), w_outp := wire(\"outp\", contacts(pair, \"outp\")))],
                        below = [t_in := track(w_inp := wire(\"inp\", gate(pair, \"inp\")), w_inn := wire(\"inn\", gate(pair, \"inn\")))],
                        sd = \"up\",
                    ),
                    bottom := rail(\"vss\"),
                ],
                straps = [
                    s_tail := strap(\"tail\", contacts(pair, \"tail\")),
                ],
                symmetry = [mirror_y()],
            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", top),
                port(\"outn\", w_outn),
                port(\"outp\", w_outp),
                port(\"inp\", w_inp),
                port(\"inn\", w_inn),
                port(\"tail\", s_tail),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(s, tail_m), right_end(s, tail_m)],
            rows = [
                s := cells(core()),
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(\"bias\", gate(tail_m, \"bias\")))], sd = \"down\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"bias\", w_bias),
            port(\"vss\", contact_set(s, \"vss\")),
            port(\"outn\", contact_set(s, \"outn\")),
            port(\"outp\", contact_set(s, \"outp\")),
            port(\"inp\", contact_set(s, \"inp\")),
            port(\"inn\", contact_set(s, \"inn\")),
        ],
    ),
)
";
    let errs = resolved_with(side_by_side, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m
                .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis")),
        "{errs:?}"
    );

    // 2. A wrapper placing a rail-only `mirror_y` subcell alongside an
    //    unmirrored `M1 / M2` row inherits neither `top_to_bottom` nor pair
    //    credit and is refused.
    let borrowed = "def tie():
    return layout(
        frames = [
            frame(
                columns = [left_end(ground), right_end(ground)],
                rows = [ground := rail(\"vss\")],
                symmetry = [mirror_y()],
            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", ground),
            ],
        ),
    )


def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(b, pair), right_end(b, pair)],
                rows = [
                    b := cells(tie()),
                    pair := row(
                        \"M1 / M2\",
                        above = [t_out := track(w_outn := wire(\"outn\", contacts(pair, \"outn\")), w_outp := wire(\"outp\", contacts(pair, \"outp\")))],
                        below = [t_in := track(w_inp := wire(\"inp\", gate(pair, \"inp\")), w_inn := wire(\"inn\", gate(pair, \"inn\")))],
                        sd = \"up\",
                    ),
                ],
                straps = [
                    s_tail := strap(\"tail\", contacts(pair, \"tail\")),
                ],
            ),
        ],
        interface = interface(
            ports = [
                port(\"vss\", contact_set(b, \"vss\")),
                port(\"outn\", w_outn),
                port(\"outp\", w_outp),
                port(\"inp\", w_inp),
                port(\"inn\", w_inn),
                port(\"tail\", s_tail),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(s, tail_m), right_end(s, tail_m)],
            rows = [
                s := cells(core()),
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(\"bias\", gate(tail_m, \"bias\")))], sd = \"down\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"bias\", w_bias),
            port(\"vss\", contact_set(s, \"vss\")),
            port(\"outn\", contact_set(s, \"outn\")),
            port(\"outp\", contact_set(s, \"outp\")),
            port(\"inp\", contact_set(s, \"inp\")),
            port(\"inn\", contact_set(s, \"inn\")),
        ],
    ),
)
";
    let errs = resolved_with(borrowed, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m
                .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis")),
        "{errs:?}"
    );

    // 3. A wrapper around a `mirror_y` subcell without its own `mirror_y(axis = inner)`
    //    carries `top_to_bottom = false`, so a parent frame relying on
    //    `mirror_y(axis = stage)` is refused at the front end; adding
    //    `mirror_y(axis = inner)` in the wrapper passes.
    let nested_wrapper = |wrapper_sym: &str| {
        format!(
            "def core():
    return layout(
        frames = [
            frame(
                columns = [left_end(upper, tie, lower), right_end(upper, tie, lower)],
                rows = [
                    upper := row(
                        \"M1\",
                        above = [t_outn := track(w_outn := wire(\"outn\", contacts(upper, \"outn\")))],
                        below = [t_inp := track(w_inp := wire(\"inp\", gate(upper, \"inp\")))],
                        sd = \"up\",
                    ),
                    tie := rail(\"vss\"),
                    lower := row(
                        \"M2\",
                        above = [t_inn := track(w_inn := wire(\"inn\", gate(lower, \"inn\")))],
                        below = [t_outp := track(w_outp := wire(\"outp\", contacts(lower, \"outp\")))],
                        sd = \"down\",
                    ),
                ],
                straps = [
                    s_tail := strap(\"tail\", contacts(upper, \"tail\"), contacts(lower, \"tail\")),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
        interface = interface(
            ports = [
                port(\"outn\", w_outn),
                port(\"inp\", w_inp),
                port(\"vss\", tie),
                port(\"inn\", w_inn),
                port(\"outp\", w_outp),
                port(\"tail\", s_tail),
            ],
        ),
    )


def wrapper():
    return layout(
        frames = [
            frame(
                columns = [left_end(inner), right_end(inner)],
                rows = [inner := cells(core())],
{wrapper_sym}            ),
        ],
        interface = interface(
            ports = [
                port(\"outn\", contact_set(inner, \"outn\")),
                port(\"inp\", contact_set(inner, \"inp\")),
                port(\"vss\", contact_set(inner, \"vss\")),
                port(\"inn\", contact_set(inner, \"inn\")),
                port(\"outp\", contact_set(inner, \"outp\")),
                port(\"tail\", contact_set(inner, \"tail\")),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [left_end(stage), right_end(stage)],
            rows = [stage := cells(wrapper())],
            symmetry = [mirror_y(axis = stage)],
        ),
        frame(
            columns = [left_end(tail_m), right_end(tail_m)],
            rows = [
                tail_m := row(\"M0\", below = [t_bias := track(w_bias := wire(\"bias\", gate(tail_m, \"bias\")))], sd = \"down\"),
            ],
        ),
    ],
    align = \"bottom\",
    interface = interface(
        ports = [
            port(\"bias\", w_bias),
            port(\"outn\", contact_set(stage, \"outn\")),
            port(\"inp\", contact_set(stage, \"inp\")),
            port(\"vss\", contact_set(stage, \"vss\")),
            port(\"inn\", contact_set(stage, \"inn\")),
            port(\"outp\", contact_set(stage, \"outp\")),
        ],
    ),
)
"
        )
    };
    let errs = resolved_with(&nested_wrapper(""), &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "`stage` places the subcell `wrapper`, whose own layout has no whole-frame `mirror_y`"
        )),
        "{errs:?}"
    );
    let ok = resolved_with(
        &nested_wrapper("                symmetry = [mirror_y(axis = inner)],\n"),
        &facts,
    )
    .unwrap();
    let wrapper = ok
        .subcells
        .iter()
        .find(|s| s.name == "wrapper")
        .expect("wrapper");
    assert!(wrapper.part.top_to_bottom);
    assert_eq!(wrapper.part.top_to_bottom_devices, ["M1", "M2"]);
}

#[test]
fn mirror_x_scoped_to_resistors_leaves_body_joins_alone() {
    let mut facts = resistor_image_facts();
    let res = |b: &str| Device {
        kind: DeviceKind::Resistor,
        terminals: [("a", "com"), ("b", b), ("body", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut facts.module.body
    {
        netlist.nets.push("com".to_string());
    }
    facts.devices.insert("R1".to_string(), res("outn"));
    facts.devices.insert("R2".to_string(), res("outp"));
    facts.devices.insert(
        "D1".to_string(),
        Device {
            kind: DeviceKind::Diode,
            terminals: [("a", "vss"), ("c", "com")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    );
    facts.diode_bodies.insert("D1".to_string(), "a".to_string());

    let line_labels = |variant: &Variant| -> Vec<(Option<String>, Option<String>)> {
        let frame = variant.frame(variant.frames[0]);
        frame.symmetry[0]
            .judged
            .lines
            .iter()
            .map(|&(a, b)| {
                (
                    variant.thing(a).label.clone(),
                    variant.thing(b).label.clone(),
                )
            })
            .collect()
    };

    // Exact reproducer: `mirror_x` scoped with `within = [r, r]` must not pull
    // `r`'s outer `body` rail into the comparison, so asymmetric via cuts on
    // `b` stay out of scope for both `tap = "down"` and `tap = "up"`.
    let diagram = "layout(
    frames = [
        frame(
            columns = [
                xl := column(\"vss\", to = \"bottom\"),
                left_end(r, b),
                right_end(r, b),
                xr := column(\"vss\", to = \"bottom\"),
            ],
            rows = [
                r := resistors(\"R1 | R2\", b := rail(\"vss\", via(xl, cuts = \"one\"), via(xr, cuts = \"two_x\")), tap = \"down\"),
            ],
            straps = [
                s_outn := strap(\"outn\", contacts(r, \"outn\")),
                s_outp := strap(\"outp\", contacts(r, \"outp\")),
                s_com := strap(\"com\", contacts(r, \"com\")),
            ],
            symmetry = [
                mirror_x(nets = {\"outn\": \"outp\"}, columns = {xl: xr}, within = [r, r]),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"outn\", s_outn),
            port(\"outp\", s_outp),
            port(\"com\", s_com),
        ],
    ),
)
";
    let control = diagram.replace("cuts = \"two_x\"", "cuts = \"one\"");
    let control_variant = resolved_with(&control, &facts).unwrap();
    assert_eq!(
        line_labels(&control_variant),
        [(Some("r".into()), Some("r".into()))]
    );
    let down_variant = resolved_with(diagram, &facts).unwrap();
    assert_eq!(
        line_labels(&down_variant),
        [(Some("r".into()), Some("r".into()))]
    );

    let to_up = |src: &str| {
        src.replace("tap = \"down\"", "tap = \"up\"")
            .replace("left_end(r, b)", "left_end(b, r)")
            .replace("right_end(r, b)", "right_end(b, r)")
    };
    let up_variant = resolved_with(&to_up(diagram), &facts).unwrap();
    assert_eq!(
        line_labels(&up_variant),
        [(Some("r".into()), Some("r".into()))]
    );

    // A `half_turn` with `about` doesn't picture resistor rows either, so
    // `within = [r, r]` leaves the outer `body` rail out for both tap sides.
    let half_turn_about = diagram.replace(
        "mirror_x(nets = {\"outn\": \"outp\"}, columns = {xl: xr}, within = [r, r]),",
        "half_turn(nets = {\"outn\": \"outp\"}, columns = {xl: xr}, about = [contact_set(r, \"outn\"), contact_set(r, \"outp\")], within = [r, r]),",
    );
    let ht_down = resolved_with(&half_turn_about, &facts).unwrap();
    assert_eq!(
        line_labels(&ht_down),
        [(Some("r".into()), Some("r".into()))]
    );
    let ht_up = resolved_with(&to_up(&half_turn_about), &facts).unwrap();
    assert_eq!(line_labels(&ht_up), [(Some("r".into()), Some("r".into()))]);

    // A `half_turn` without `about` still carries outward resistor `body`
    // rails into `within = [r1, r2]`.
    let ht_outward = "layout(
    frames = [
        frame(
            columns = [left_end(b1, r1, mid, r2, b2), right_end(b1, r1, mid, r2, b2)],
            rows = [
                r1 := resistors(\"R1\", b1 := rail(\"vss\"), tap = \"up\"),
                mid := rail(\"vss\"),
                r2 := resistors(\"R2\", b2 := rail(\"vss\"), tap = \"down\"),
            ],
            symmetry = [half_turn(nets = {\"outn\": \"outp\"}, within = [r1, r2])],
        ),
    ],
)
";
    let ht_outward_variant = resolved_with(ht_outward, &facts).unwrap();
    assert_eq!(
        line_labels(&ht_outward_variant),
        [
            (Some("b1".into()), Some("b2".into())),
            (Some("r1".into()), Some("r2".into())),
            (Some("mid".into()), Some("mid".into())),
        ]
    );

    // `diodes(...)` keeps its existing scope: `within = [d, d]` under
    // `mirror_x` does not pull `d`'s `body` rail into the comparison.
    let diodes_diagram = "layout(
    frames = [
        frame(
            columns = [
                xl := column(\"vss\", to = \"bottom\"),
                left_end(d, b),
                right_end(d, b),
                xr := column(\"vss\", to = \"bottom\"),
            ],
            rows = [
                d := diodes(\"D1\", b := rail(\"vss\", via(xl, cuts = \"one\"), via(xr, cuts = \"two_x\"))),
            ],
            straps = [
                s_com := strap(\"com\", contacts(d, \"com\")),
            ],
            symmetry = [
                mirror_x(nets = {}, columns = {xl: xr}, within = [d, d]),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"com\", s_com),
        ],
    ),
)
";
    let diodes_variant = resolved_with(diodes_diagram, &facts).unwrap();
    assert_eq!(
        line_labels(&diodes_variant),
        [(Some("d".into()), Some("d".into()))]
    );
}

#[test]
fn print_round_trips_mirror_y_columns_and_omits_empty() {
    let with_columns = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                a := column(\"outn\", to = \"top\"),
                b := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), a)),
                upper := row(\"M1\", sd = \"up\"),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), b)),
            ],
            symmetry = [
                mirror_y(nets = {\"outn\": \"outp\"}, columns = {a: b}, within = [t_up, t_dn]),
            ],
        ),
    ],
)
";
    let schema = schema();
    let doc = read(with_columns, &schema).unwrap();
    let printed = print(&doc);
    assert_eq!(printed, with_columns);
    assert_eq!(format(with_columns).unwrap(), with_columns);
    assert_eq!(
        without_ranges(&read(&printed, &schema).unwrap()),
        without_ranges(&doc)
    );
    // An empty `columns = {}` prints without `columns`, keeping existing
    // `mirror_y` statements byte-identical.
    let empty = with_columns.replace("columns = {a: b},", "columns = {},");
    let formatted = format(&empty).unwrap();
    assert!(
        formatted.contains("mirror_y(nets = {\"outn\": \"outp\"}, within = [t_up, t_dn])"),
        "{formatted}"
    );
    assert!(!formatted.contains("columns = {"), "{formatted}");
}

#[test]
fn mirror_y_unpaired_hint_filters_invalid_candidates() {
    let mut facts = pair_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());
    facts.images = [
        ("outn", "outp"),
        ("outp", "outn"),
        ("inp", "inn"),
        ("inn", "inp"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    let check_case = |columns: &str, extra_up: &str, extra_dn: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
{columns}            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), {extra_up})),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), {extra_dn})),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
)
"
        );
        resolved_with(&text, &facts).unwrap()
    };
    // Matching unpaired columns on partner nets get the hint.
    let ok = check_case(
        "                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
",
        "on_c",
        "op_c",
    );
    let hints: Vec<&str> = ok
        .unpaired
        .iter()
        .filter_map(|u| u.hint.as_deref())
        .collect();
    assert!(
        hints.contains(&"pair `on_c` and `op_c` in `mirror_y`'s `columns = {on_c: op_c}`"),
        "{:?}",
        ok.unpaired
    );
    // Overlapping columns (forced apart) get no hint.
    let overlap = check_case(
        "                on_c := column(\"outn\", to = [\"top\", \"bottom\"]),
                op_c := column(\"outp\", to = [\"top\", \"bottom\"]),
",
        "on_c",
        "op_c",
    );
    assert!(
        overlap.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        overlap.unpaired
    );
    // Mismatched layers get no hint.
    let diff_layer = check_case(
        "                on_c := column(\"outn\", layer = \"m3\", to = \"top\"),
                op_c := column(\"outp\", layer = \"m4\", to = \"bottom\"),
",
        "on_c",
        "op_c",
    );
    assert!(
        diff_layer.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        diff_layer.unpaired
    );
    // Unmirrored directions (both `to = "top"`) get no hint.
    let same_dir = check_case(
        "                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"top\"),
",
        "on_c",
        "op_c",
    );
    assert!(
        same_dir.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        same_dir.unpaired
    );
}

#[test]
fn mirror_y_allows_two_single_station_columns_on_one_cells_row() {
    // Two single-station columns landing only on straps on one row of cells
    // may stand on pins one above the other at one x, so the bound-order
    // refusal excludes that pair (expansion/orders.rs, `columns_order`).
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"topn\", layer = \"m3\"),
                b := column(\"topp\", layer = \"m3\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"XC\"),
            ],
            straps = [
                strap(\"topn\", [contacts(stage, \"topn\"), a], layer = \"m3\"),
                strap(\"topp\", [contacts(stage, \"topp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"topn\": \"topp\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = resolved_with(text, &cells_facts());
    assert!(found.is_ok(), "{found:?}");
}

#[test]
fn mirror_y_columns_left_of_absent_layer_is_accepted_and_shared_layer_refused() {
    let mut facts = pair_facts();
    for layer in ["m4", "m5"] {
        facts.pdk.layers.insert(layer.to_string());
        facts.pdk.metals.push(layer.to_string());
    }
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let diagram = |stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {{on_c: op_c}}),
            ],
        ),
    ],
    statements = [
        {stmt},
    ],
)
"
        )
    };
    // Neither `on_c` nor `op_c` has m5 metal: `left_of(..., layers = ["m5"])`
    // emits no order and must not falsely block symmetry.
    let absent = resolved_with(&diagram("left_of(on_c, op_c, layers = [\"m5\"])"), &facts);
    assert!(absent.is_ok(), "{absent:?}");
    // Both have m3 metal: `left_of(..., layers = ["m3"])` must be refused.
    let shared =
        resolved_with(&diagram("left_of(on_c, op_c, layers = [\"m3\"])"), &facts).unwrap_err();
    assert!(
        shared
            .iter()
            .any(|d| d.contains("`left_of` statement orders `on_c` left of `op_c`")),
        "{shared:?}"
    );
}

#[test]
fn mirror_y_columns_allows_ineffective_pair_despite_bound_order() {
    // Reproduces the review probe: `within` excludes the cell edges and `t_dn`
    // reverses the horizontal join direction so `(on_c, op_c)` pairs no point,
    // while `vss_c` keeps the `mirror_y` active. The bound-order check must
    // not refuse an ineffective column pair.
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let text = "layout(
    frames = [
        frame(
            columns = [
                op_c := column(\"outp\", to = \"bottom\"),
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", op_c, contacts(lower, \"outp\"))),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(
                    nets = schematic(),
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let ok = resolved_with(text, &facts);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_refuses_transitive_and_multi_class_order_contradictions() {
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    // Transitive within one equality class: a == mid, mid == c, left_of(a, c).
    let transitive = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(\"vss\"),
                a := column(\"vss\"),
                mid := column(\"vss\"),
                c := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"vss\", vss_c, a)),
                tb := track(wire(\"vss\", vss_c, mid)),
                tc := track(wire(\"vss\", vss_c, c)),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(columns = {a: mid}, within = [ta, tb]),
                mirror_y(columns = {mid: c}, within = [tb, tc]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
    ],
)
";
    let err = resolved_with(transitive, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("`a` and `c`") && d.contains("held at one x")),
        "{err:?}"
    );
    // Multi-class cycle: a == b, c == d, left_of(a, c), left_of(d, b).
    let cycle = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(\"vss\"),
                a := column(\"vss\"),
                b := column(\"vss\"),
                c := column(\"vss\"),
                d := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"vss\", vss_c, a)),
                tb := track(wire(\"vss\", vss_c, b)),
                tc := track(wire(\"vss\", vss_c, c)),
                td := track(wire(\"vss\", vss_c, d)),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(columns = {a: b}, within = [ta, tb]),
                mirror_y(columns = {c: d}, within = [tc, td]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
        left_of(d, b),
    ],
)
";
    let err = resolved_with(cycle, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("conflict with the strict left-to-right order")),
        "{err:?}"
    );
}

#[test]
fn mirror_y_hint_skips_width_unordered_cuts_and_no_end_pads_mismatches() {
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let check_no_hint = |columns: &str, up_join: &str, dn_join: &str, extra_stmts: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
{columns}            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), {up_join})),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), {dn_join})),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    statements = [
{extra_stmts}    ],
)
"
        );
        let v = resolved_with(&text, &facts).unwrap();
        assert!(
            v.unpaired.iter().all(|u| u.hint.is_none()),
            "expected no hint, got {:?}",
            v.unpaired
        );
    };
    // Positive control: matching columns produce a hint.
    let baseline = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
                rail_l := rail(\"vss\", vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
)
";
    let base_v = resolved_with(baseline, &facts).unwrap();
    assert!(
        base_v.unpaired.iter().any(|u| {
            u.hint
                .as_deref()
                .is_some_and(|h| h.contains("columns = {on_c: op_c}"))
        }),
        "expected baseline hint, got {:?}",
        base_v.unpaired
    );
    // Unequal column widths.
    check_no_hint(
        "                on_c := column(\"outn\", min_width = 900, to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
",
        "on_c",
        "op_c",
        "",
    );
    // Unequal `unordered` on reached bands.
    check_no_hint(
        "                on_c := column(\"outn\", unordered = [rail_u], to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
",
        "on_c",
        "op_c",
        "",
    );
    // Unequal via `cuts`.
    check_no_hint(
        "                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
",
        "via(on_c, cuts = \"two_y\")",
        "op_c",
        "",
    );
    // Unequal `no_end_pads` on a self-partner net (satisfies the net-level
    // rule while failing the column-pair check).
    let no_end_pads_base = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(\"vss\"),
                a_c := column(\"vss\"),
                b_c := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_up := track(wire(\"vss\", vss_c, a_c)),
                ground := rail(\"vss\", vss_c),
                t_dn := track(wire(\"vss\", vss_c, b_c)),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(within = [t_up, t_dn]),
            ],
        ),
    ],
)
";
    let base_vss = resolved_with(no_end_pads_base, &facts).unwrap();
    assert!(
        base_vss.unpaired.iter().any(|u| {
            u.hint
                .as_deref()
                .is_some_and(|h| h.contains("columns = {a_c: b_c}"))
        }),
        "expected baseline vss hint, got {:?}",
        base_vss.unpaired
    );
    let no_end_pads_mismatch = no_end_pads_base
        .replace(
            "t_up := track(wire(\"vss\", vss_c, a_c)),",
            "t_up := track(wire(\"vss\", vss_c, a_v := via(a_c))),",
        )
        .replace(
            "    ],\n)\n",
            "    ],\n    statements = [\n        no_end_pads(layers = [\"m2\"], at = [a_v], why = \"upper only\"),\n    ],\n)\n",
        );
    let nep_v = resolved_with(&no_end_pads_mismatch, &facts).unwrap();
    assert!(
        nep_v.unpaired.iter().all(|u| u.hint.is_none()),
        "expected no hint with mismatched no_end_pads, got {:?}",
        nep_v.unpaired
    );
}

#[test]
fn mirror_y_columns_left_of_flush_cell_pins_and_split_columns_left_to_expansion() {
    let facts = cells_facts();
    // Direct `left_of` between two single-station columns bracketed on a
    // `Def::Cells` row on their own layer: expansion may make flush pin nodes
    // with no orderable metal, so the front end leaves the check to expansion.
    let direct_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"topn\", over = contact_set(strips, \"topn\")),
                b := column(\"topp\", over = contact_set(strips, \"topp\")),
                right_end(strips),
                ae := column(\"topn\", to = \"bottom\"),
                be := column(\"topp\", to = \"top\"),
            ],
            rows = [
                strips := cells(\"XC\"),
            ],
            straps = [
                strap(\"topn\", [contacts(strips, \"topn\"), a], ae, layer = \"m3\"),
                strap(\"topp\", [contacts(strips, \"topp\"), b], be, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"topn\": \"topp\"}, columns = {a: b}),
            ],
        ),
    ],
    statements = [
        left_of(a, b, layers = [\"m3\"]),
    ],
)
";
    let ok = resolved_with(direct_flush, &facts);
    assert!(ok.is_ok(), "{ok:?}");

    // Transitive `a == b == c` with `left_of(a, c, layers = ["m3"])` over flush
    // cell-pin columns is also left to expansion.
    let transitive_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"topn\", over = contact_set(strips, \"topn\")),
                b := column(\"topp\", over = contact_set(strips, \"topp\")),
                c := column(\"topn\", over = contact_set(strips, \"topn\")),
                right_end(strips),
            ],
            rows = [
                strips := cells(\"XC\"),
            ],
            straps = [
                strap(\"topn\", [contacts(strips, \"topn\"), a], layer = \"m3\"),
                strap(\"topn\", [contacts(strips, \"topn\"), c], layer = \"m3\"),
                strap(\"topp\", [contacts(strips, \"topp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"topn\": \"topp\"}, columns = {a: b}),
                mirror_y(nets = {\"topn\": \"topp\"}, columns = {b: c}),
            ],
        ),
    ],
    statements = [
        left_of(a, c, layers = [\"m3\"]),
    ],
)
";
    let ok = resolved_with(transitive_flush, &facts);
    assert!(ok.is_ok(), "{ok:?}");

    // A column bracketed on cells rows on its own layer (`m1`) with vertical
    // runs may continue upright rail pins and split into separate runs at
    // different x, so the front end does not contract `a == up == c`.
    let split_rail = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(\"vss\", layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
                a := column(\"vss\", layer = \"m3\"),
                c := column(\"vss\", layer = \"m3\"),
            ],
            rows = [
                ta := track(wire(\"vss\", a, to = \"right\")),
                t_up := track(wire(\"vss\", up, to = \"right\")),
                upper := cells(\"XP\", turned = {\"XP\": 90}),
                lower := cells(\"XN\", turned = {\"XN\": 90}),
                t_dn := track(wire(\"vss\", up, to = \"right\")),
                tc := track(wire(\"vss\", c, to = \"right\")),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
                strap(\"vss\", [contacts(lower, \"vss\"), up], layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {up: a}, within = [ta, t_up]),
                mirror_y(columns = {up: c}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
    ],
)
";
    let ok = resolved_with(split_rail, &facts);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_hint_skips_transitive_conflict_across_statements() {
    let facts = pair_facts();
    let make = |stmts: &str, left_of_stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(\"vss\"),
                a := column(\"vss\"),
                mid := column(\"vss\"),
                c := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"vss\", vss_c, a)),
                tb := track(wire(\"vss\", vss_c, mid)),
                tc := track(wire(\"vss\", vss_c, c)),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
{stmts}            ],
        ),
    ],
    statements = [
{left_of_stmt}    ],
)
"
        )
    };
    let forward = "                mirror_y(columns = {a: mid}, within = [ta, tb]),\n                mirror_y(within = [tb, tc]),\n";
    let reversed = "                mirror_y(within = [tb, tc]),\n                mirror_y(columns = {a: mid}, within = [ta, tb]),\n";
    // Positive control: without `left_of(a, c)`, `columns = {c: mid}` is hinted.
    let base = resolved_with(&make(forward, ""), &facts).unwrap();
    assert!(
        base.unpaired.iter().any(|u| {
            u.hint.as_deref().is_some_and(|h| {
                h.contains("columns = {c: mid}") || h.contains("columns = {mid: c}")
            })
        }),
        "expected baseline transitive hint, got {:?}",
        base.unpaired
    );
    // With `left_of(a, c)`, pairing `mid` with `c` would contradict `a == mid`
    // transitively, so neither statement order suggests a hint.
    for stmts in [forward, reversed] {
        let v = resolved_with(&make(stmts, "        left_of(a, c),\n"), &facts).unwrap();
        assert!(
            v.unpaired.iter().all(|u| u.hint.is_none()),
            "expected no hint when transitive order conflicts, got {:?}",
            v.unpaired
        );
    }
}

#[test]
fn mirror_y_hint_skips_pair_that_breaks_free_end_image_and_checks_multi_pair() {
    let facts = pair_facts();
    // Third-review Finding 3 (`new_hint_breaks_end.stk` and
    // `new_hint_breaks_end_paired.stk`): `t_outn`'s `end()` relies on `op_c`
    // being unlisted under `mirror_y(nets = schematic())`; suggesting
    // `columns = {op_c: on_c}` would leave that free end with no image.
    let make_end = |sym: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_col := column(\"vss\"),
                on_c := column(\"outn\", to = \"top\"),
                bridge := column(\"outp\"),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_col),
                extra_top := track(),
                t_outn := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                t_inp := track(w_inp := wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),
                ground := rail(\"vss\", vss_col),
                t_inn := track(w_inn := wire(\"inn\", gate(lower, \"inn\"), to = \"left\")),
                lower := row(\"M2\", sd = \"down\"),
                t_outp := track(wire(\"outp\", contacts(lower, \"outp\"), bridge, end())),
                extra_bottom := track(wire(\"outp\", bridge, op_c, to = \"right\")),
                rail_l := rail(\"vss\", vss_col),
            ],
            symmetry = [
                {sym},
            ],
        ),
    ],
    statements = [
        spacing([\"outn\"], [\"vss\"], times = 30),
    ],
    interface = interface(
        ports = [
            port(\"outn\", edge_part(on_c, \"top\")),
            port(\"outp\", edge_part(op_c, \"bottom\")),
            port(\"inp\", w_inp),
            port(\"inn\", w_inn),
            port(\"vss\", ground),
        ],
    ),
)
"
        )
    };
    let v = resolved_with(
        &make_end("mirror_y(nets = {\"outn\": \"outp\", \"inp\": \"inn\"})"),
        &facts,
    )
    .unwrap();
    assert!(
        v.unpaired.iter().all(|u| u.hint.is_none()),
        "expected no hint when pairing on_c+op_c breaks t_outp's end(), got {:?}",
        v.unpaired
    );
    let err = resolved_with(
        &make_end(
            "mirror_y(nets = {\"outn\": \"outp\", \"inp\": \"inn\"}, columns = {on_c: op_c})",
        ),
        &facts,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("has no image under a symmetry statement")),
        "expected free-end refusal when op_c+on_c are paired, got {err:?}"
    );

    // Multi-pair joint validation: pairing `(a, b)` alone or `(c, d)` alone is
    // legal, but pairing both together violates `left_of(a, c)` + `left_of(d, b)`.
    // Neither `pairs_none` nor unpaired hints may suggest both pairs together.
    let multi_pairs_none = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                a := column(\"outn\"),
                x_u := column(\"outn\", min_width = 900),
                c := column(\"tail\"),
                z_u := column(\"tail\", min_width = 900),
                d := column(\"vss\"),
                z_l := column(\"vss\"),
                b := column(\"outp\"),
                y_l := column(\"outp\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(\"outn\", a, x_u), wire(\"tail\", c, z_u)),
                tb := track(wire(\"vss\", d, z_l), wire(\"outp\", b, y_l)),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outn\": \"outp\", \"tail\": \"vss\"}, within = [ta, tb]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
        left_of(d, b),
    ],
)
";
    let err = resolved_with(multi_pairs_none, &facts).unwrap_err();
    let pn = err
        .iter()
        .find(|m| m.contains("pairs none"))
        .unwrap_or_else(|| panic!("expected pairs_none diagnostic, got {err:?}"));
    assert!(
        pn.contains("columns = {a: b}") && !pn.contains("c: d"),
        "expected multi-pair pairs_none hint to exclude conflicting second pair, got: {pn}"
    );

    let multi_unpaired = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                vss_c := column(\"inp\"),
                a := column(\"outn\"),
                x_u := column(\"outn\", min_width = 900),
                c := column(\"tail\"),
                z_u := column(\"tail\", min_width = 900),
                d := column(\"vss\"),
                z_l := column(\"vss\"),
                b := column(\"outp\"),
                y_l := column(\"outp\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(
                    wire(\"inp\", vss_c, to = \"left\"),
                    wire(\"outn\", a, x_u),
                    wire(\"tail\", c, z_u),
                ),
                tb := track(
                    wire(\"inp\", vss_c, to = \"left\"),
                    wire(\"vss\", d, z_l),
                    wire(\"outp\", b, y_l),
                ),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outn\": \"outp\", \"tail\": \"vss\"}, within = [ta, tb]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
        left_of(d, b),
    ],
)
";
    let v = resolved_with(multi_unpaired, &facts).unwrap();
    let hints: Vec<&str> = v
        .unpaired
        .iter()
        .filter_map(|u| u.hint.as_deref())
        .collect();
    assert!(
        hints
            .iter()
            .any(|h| h.contains("{a: b}") || h.contains("{b: a}")),
        "expected first compatible pair hinted, got {hints:?}"
    );
    assert!(
        !hints
            .iter()
            .any(|h| h.contains("{c: d}") || h.contains("{d: c}")),
        "expected jointly conflicting second pair excluded from hints, got {hints:?}"
    );
}

#[test]
fn align_lines_parses_round_trips_and_checks_structure() {
    let mut facts = capped_facts();
    let mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("M0".to_string(), mos("out0", "in0"));
    facts.devices.insert("M3".to_string(), mos("outn", "inp"));
    facts.devices.insert("M4".to_string(), mos("outp", "inn"));
    let schema = schema();

    let two_frames = |extra_layout: &str, stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1, l1), right_end(u1, g1, l1)],
            rows = [
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(\"vss\"),
                l1 := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(\"vss\"),
                l2 := row(\"M4\", sd = \"down\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
    ],
{extra_layout}    statements = [
        {stmt}
    ],
)
"
        )
    };

    // Valid full-coverage align_lines parses, checks, and round-trips through print.
    let valid = two_frames("", "align_lines(axis(s1), axis(s2)),");
    let variant = resolved_with(&valid, &facts).unwrap();
    assert!(variant.statements.iter().any(|s| matches!(
        s.kind,
        crate::variant::StatementKind::AlignLines { ref lines } if lines.len() == 2
    )));
    let parsed = read(&valid, &schema).unwrap();
    let printed = print(&parsed);
    assert!(
        printed.contains("align_lines(axis(s1), axis(s2)),"),
        "{printed}"
    );

    // Fewer than two lines refused at parse time.
    let too_few = two_frames("", "align_lines(axis(s1)),");
    assert!(read(&too_few, &schema).is_err());

    // Retired align_axes is rejected cleanly at parse time.
    let retired = two_frames("", "align_axes(left, right),");
    let errs = read(&retired, &schema).unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("align_axes")),
        "{errs:?}"
    );

    // Two lines from one frame refused.
    let same_frame = two_frames("", "align_lines(axis(s1), midline(g1), axis(s2)),");
    let errs = resolved_with(&same_frame, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("belongs to the same frame")),
        "{errs:?}"
    );

    // Full-coverage align_lines beside layout(align = "bottom") refused.
    let redundant_align = two_frames(
        "    align = \"bottom\",\n",
        "align_lines(axis(s1), axis(s2)),",
    );
    let errs = resolved_with(&redundant_align, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("already aligns every frame")),
        "{errs:?}"
    );

    // Three frames: partial align_lines + layout(align = "bottom") accepted,
    // shared-frame merge accepted, and conflicting items on shared frame refused.
    let three_frames = |extra_layout: &str, stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1, l1), right_end(u1, g1, l1)],
            rows = [
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(\"vss\"),
                l1 := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(\"vss\"),
                l2 := row(\"M4\", sd = \"down\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(b, gb), right_end(b, gb)],
            rows = [
                b := row(\"M0\", sd = \"down\"),
                gb := rail(\"vss\"),
            ],
        ),
    ],
{extra_layout}    statements = [
        {stmts}
    ],
)
"
        )
    };
    assert!(
        resolved_with(
            &three_frames(
                "    align = \"bottom\",\n",
                "align_lines(axis(s1), axis(s2)),"
            ),
            &facts
        )
        .is_ok()
    );
    assert!(
        resolved_with(
            &three_frames(
                "",
                "align_lines(axis(s1), axis(s2)), align_lines(axis(s2), midline(gb)),"
            ),
            &facts
        )
        .is_ok()
    );
    // Two statements sharing a frame (via axis alias midline(g2)) merge cleanly in frontend
    // (row-anchor agreement is verified during declarations lowering).
    assert!(
        resolved_with(
            &three_frames(
                "",
                "align_lines(axis(s1), axis(s2)), align_lines(midline(g2), midline(gb)),"
            ),
            &facts
        )
        .is_ok()
    );
}

#[test]
fn subcell_top_to_bottom_devices_defers_diffusion_to_geometry_excludes_instances_and_tracks_l2r() {
    let make_dev = |kind: DeviceKind, terminals: &[(&str, &str)]| Device {
        kind,
        terminals: terminals
            .iter()
            .map(|(t, n)| ((*t).to_string(), (*n).to_string()))
            .collect(),
    };
    let empty_metal: std::collections::BTreeMap<String, String> = Default::default();
    let add_images = |f: &mut Facts| {
        f.images = [
            ("inp", "inn"),
            ("inn", "inp"),
            ("outn", "outp"),
            ("outp", "outn"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    };

    // 1. Equivalent diffusion syntax (`L1 . M1 . R1` over `L2 M2 R2`):
    //    the front end does not reject on syntactic marks, leaving diffusion
    //    sharing equivalence to placed geometry (`rows/native.rs::check_transistor_images`).
    let mut diff_facts = pair_facts();
    add_images(&mut diff_facts);
    let nmos = |d: &str, g: &str| {
        make_dev(
            DeviceKind::Mosfet,
            &[("d", d), ("g", g), ("s", "vss"), ("b", "vss")],
        )
    };
    for (name, g) in [("L1", "inp"), ("R1", "inp"), ("L2", "inn"), ("R2", "inn")] {
        diff_facts.devices.insert(name.into(), nmos("vss", g));
    }
    diff_facts.pairs.push(("M1".into(), "M2".into()));
    diff_facts.pairs.push(("L1".into(), "L2".into()));
    diff_facts.pairs.push(("R1".into(), "R2".into()));
    let diff_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(\"vss\"),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                t_on := track(w_on := wire(\"outn\", contacts(upper, \"outn\"), to = \"left\")),
                upper := row(\"L1 . M1 . R1\", sd = \"up\"),
                t_gp := track(w_gp := wire(\"inp\", gate(upper, \"inp\"), to = \"left\")),
                tie := rail(\"vss\", vss_a),
                t_gn := track(w_gn := wire(\"inn\", gate(lower, \"inn\"), to = \"left\")),
                lower := row(\"L2 M2 R2\", sd = \"down\"),
                t_op := track(w_op := wire(\"outp\", contacts(lower, \"outp\"), to = \"left\")),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"outn\", w_on),
            port(\"inp\", w_gp),
            port(\"vss\", tie),
            port(\"inn\", w_gn),
            port(\"outp\", w_op),
        ],
    ),
)
";
    let v_diff = resolved_with(diff_text, &diff_facts).unwrap();
    let part_diff = Part::of("pair", &v_diff, &[], &diff_facts, &empty_metal);
    assert!(part_diff.top_to_bottom);
    assert_eq!(
        part_diff.top_to_bottom_devices,
        vec!["L1", "L2", "M1", "M2", "R1", "R2"],
        "equivalent diffusion syntax must pass front end to placed-geometry check"
    );

    // 2. Non-subcell instance rows (`cells("X1")` over `cells("X2")`): narrowed
    //    to keep vertical `|` rule, so `top_to_bottom_devices` stays empty.
    let mut inst_facts = pair_facts();
    add_images(&mut inst_facts);
    inst_facts.devices.insert(
        "X1".into(),
        make_dev(
            DeviceKind::Instance,
            &[("in", "inp"), ("out", "outn"), ("vss", "vss")],
        ),
    );
    inst_facts.devices.insert(
        "X2".into(),
        make_dev(
            DeviceKind::Instance,
            &[("in", "inn"), ("out", "outp"), ("vss", "vss")],
        ),
    );
    inst_facts.pairs.push(("X1".into(), "X2".into()));
    let inst_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(\"vss\"),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                t_on := track(w_on := wire(\"outn\", contacts(upper, \"outn\"), to = \"left\")),
                upper := cells(\"X1\"),
                t_gp := track(w_gp := wire(\"inp\", contacts(upper, \"inp\"), to = \"left\")),
                tie := rail(\"vss\", vss_a),
                t_gn := track(w_gn := wire(\"inn\", contacts(lower, \"inn\"), to = \"left\")),
                lower := cells(\"X2\"),
                t_op := track(w_op := wire(\"outp\", contacts(lower, \"outp\"), to = \"left\")),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"outn\", w_on),
            port(\"inp\", w_gp),
            port(\"vss\", tie),
            port(\"inn\", w_gn),
            port(\"outp\", w_op),
        ],
    ),
)
";
    let v_inst = resolved_with(inst_text, &inst_facts).unwrap();
    let part_inst = Part::of("stages", &v_inst, &[], &inst_facts, &empty_metal);
    assert!(
        part_inst.top_to_bottom_devices.is_empty(),
        "instance rows must not earn top_to_bottom_devices credit: {:?}",
        part_inst.top_to_bottom_devices
    );

    // 3. Pair mirrored BOTH ways (`C1 | C2` over `C2 | C1` under `mirror_y`)
    //    populates BOTH `left_to_right_devices` AND `top_to_bottom_devices`.
    let mut cap_facts = pair_facts();
    add_images(&mut cap_facts);
    cap_facts.devices.insert(
        "C1".into(),
        make_dev(DeviceKind::Capacitor, &[("a", "outn"), ("b", "vss")]),
    );
    cap_facts.devices.insert(
        "C2".into(),
        make_dev(DeviceKind::Capacitor, &[("a", "outp"), ("b", "vss")]),
    );
    cap_facts.pairs.push(("C1".into(), "C2".into()));
    let unit_cap = cuts::Capacitor {
        multiplier: 2,
        square: true,
    };
    cap_facts.capacitors.insert("C1".into(), unit_cap);
    cap_facts.capacitors.insert("C2".into(), unit_cap);
    let dual_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(\"vss\"),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                upper := capacitor_units(\"C1 | C2\", legs = \"up\"),
                tie := rail(\"vss\", vss_a),
                lower := capacitor_units(\"C2 | C1\", legs = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"vss\", tie),
        ],
    ),
)
";
    let v_dual = resolved_with(dual_text, &cap_facts).unwrap();
    let part_dual = Part::of("caps", &v_dual, &[], &cap_facts, &empty_metal);
    assert!(part_dual.axis);
    assert!(part_dual.top_to_bottom);
    assert_eq!(part_dual.left_to_right_devices, vec!["C1", "C2"]);
    assert_eq!(part_dual.top_to_bottom_devices, vec!["C1", "C2"]);

    // 4. Borrowed vertical axis: `M0 | M0` beside unmirrored `M1 / M2` sets
    //    `axis = true` with empty `left_to_right_devices`.
    let mut borrowed_facts = pair_facts();
    borrowed_facts.devices.insert(
        "M0".into(),
        make_dev(
            DeviceKind::Mosfet,
            &[("d", "vss"), ("g", "vss"), ("s", "vss"), ("b", "vss")],
        ),
    );
    borrowed_facts.pairs.push(("M1".into(), "M2".into()));
    let borrowed_text = "layout(
    frames = [
        frame(
            columns = [
                vss_a := column(\"vss\"),
                left_end(tie, pair_row, ground),
                right_end(tie, pair_row, ground),
            ],
            rows = [
                tie := row(\"M0 | M0\", sd = \"up\"),
                pair_row := row(\"M1 / M2\", sd = \"up\"),
                ground := rail(\"vss\", vss_a),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"vss\", ground),
        ],
    ),
)
";
    let v_borrowed = resolved_with(borrowed_text, &borrowed_facts).unwrap();
    let part_borrowed = Part::of("core", &v_borrowed, &[], &borrowed_facts, &empty_metal);
    assert!(part_borrowed.axis);
    assert!(
        part_borrowed.left_to_right_devices.is_empty(),
        "unmirrored M1 / M2 beside M0 | M0 must not earn left_to_right_devices: {:?}",
        part_borrowed.left_to_right_devices
    );
}

#[test]
fn a_column_whose_landings_are_all_in_other_frames_keeps_its_orders() {
    // A drop column in the middle frame whose landings are all in the
    // left and right frames, and a single-`to` column whose only landing is
    // in another frame, both get full-frame spans in their own frame so
    // `Bound::Columns` and `Bound::End` are emitted (and `unordered` still
    // releases named bands alone). Two foreign-only columns landing only in
    // the same single foreign frame compare by their spans in that frame:
    // disjoint heights emit no `Bound::Columns` between them, while
    // overlapping heights do.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t0 := track(wire(\"x\", drop_l := via(drop), to = \"left\")),
                r0 := rail(\"vss\", pin_m4),
            ],
        ),
        frame(
            columns = [
                pin_m4 := column(\"vss\", layer = \"m4\", to = \"bottom\"),
                drop := column(\"x\"),
                nbr := column(\"y\"),
                left_end(r1, r2),
                own_m4 := column(\"vss\", layer = \"m4\"),
                right_end(r1, r2),
                f_top := column(\"a\"),
                f_bot := column(\"b\", unordered = [r2]),
                f_span := column(\"c\"),
            ],
            rows = [
                t1 := track(wire(\"y\", nbr, to = \"right\")),
                r1 := rail(\"vss\", own_m4),
                r2 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(r3),
                right_end(r3),
            ],
            rows = [
                t_a := track(wire(\"a\", f_top, to = \"right\"), wire(\"c\", f_span, to = \"right\")),
                r3 := rail(\"vss\"),
                t_b := track(
                    wire(\"b\", f_bot, to = \"right\"),
                    wire(\"c\", f_span, to = \"right\"),
                    wire(\"x\", drop_r := via(drop), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(drop_l, drop_r),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    use variant::{Against, Bound};
    let has_cols = |l: &str, r: &str, layer: &str| {
        variant.bound.iter().any(|b| {
            matches!(
                b,
                Bound::Columns { left, right, layers }
                    if *left == id(l) && *right == id(r) && layers.iter().any(|x| x == layer)
            )
        })
    };
    let has_end = |c: &str, band: &str, want: Against| {
        variant.bound.iter().any(|b| {
            matches!(
                b,
                Bound::End { column, band: bb, against }
                    if *column == id(c) && *bb == id(band) && *against == want
            )
        })
    };
    // Foreign-only multi-frame `drop` binds against `nbr` on m3 and against
    // its frame's bands `r1`, `r2` on the left.
    assert!(has_cols("drop", "nbr", "m3"));
    assert!(has_end("drop", "r1", Against::Left));
    assert!(has_end("drop", "r2", Against::Left));
    // Single-`to` foreign-only `pin_m4` binds against `own_m4` on m4 and
    // against `r1`, `r2` on the left.
    assert!(has_cols("pin_m4", "own_m4", "m4"));
    assert!(has_end("pin_m4", "r1", Against::Left));
    assert!(has_end("pin_m4", "r2", Against::Left));
    // `f_top` and `f_bot` land only in frame 2 at disjoint heights (`t_a`
    // vs `t_b`), so no `Bound::Columns` forces them apart, while both bind
    // against `f_span` (which spans `t_a..t_b` in frame 2) and against
    // `nbr` (own-frame). `f_bot`'s `unordered = [r2]` releases `r2` alone.
    assert!(!has_cols("f_top", "f_bot", "m3"));
    assert!(has_cols("f_top", "f_span", "m3"));
    assert!(has_cols("f_bot", "f_span", "m3"));
    assert!(has_cols("nbr", "f_top", "m3"));
    assert!(has_end("f_top", "r1", Against::Right));
    assert!(has_end("f_top", "r2", Against::Right));
    assert!(has_end("f_bot", "r1", Against::Right));
    assert!(!has_end("f_bot", "r2", Against::Right));
}

#[test]
fn foreign_only_column_keeps_most_gap_and_shield_sound() {
    // A foreign-only column's synthetic full-frame span must not cause false
    // `most_gap` refusals against an own-frame column (their runs are in
    // unrelated frames and may not overlap in y) and must not falsely credit
    // a foreign-only `vss` column as shielding an own-frame signal column,
    // while two overlapping columns in one shared foreign frame still fail an
    // impossible `most_gap`.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t0 := track(wire(\"x\", drop_l := via(drop), to = \"left\")),
                r0 := rail(\"vss\", sh_l),
            ],
        ),
        frame(
            columns = [
                drop := column(\"x\"),
                sh_l := column(\"vss\"),
                sig := column(\"y\"),
                sh_r := column(\"vss\", to = [\"top\", \"bottom\"]),
                left_end(r1),
                right_end(r1),
                f_a := column(\"a\"),
                f_b := column(\"b\"),
            ],
            rows = [
                t1_top := track(wire(\"y\", sig, to = \"right\")),
                r1 := rail(\"vss\", sh_r),
                t1_bot := track(wire(\"y\", sig, to = \"right\")),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                t_a := track(
                    wire(\"a\", f_a, to = \"right\"),
                    wire(\"b\", f_b, to = \"right\"),
                ),
                r2 := rail(\"vss\"),
                t_b := track(
                    wire(\"a\", f_a, to = \"right\"),
                    wire(\"b\", f_b, to = \"right\"),
                    wire(\"x\", drop_r := via(drop), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(drop_l, drop_r),
        most_gap(drop, sig, 0),
        most_gap(f_a, f_b, 0),
        shield(\"y\", by = \"vss\"),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["a", "b", "x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            min_widths: [("m3".to_string(), 280)].into(),
            min_spaces: [("m3".to_string(), 280)].into(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let err = resolve(&document, &switches, &values, &facts).unwrap_err();
    let messages: Vec<&str> = err.iter().map(|d| d.message.as_str()).collect();
    // `most_gap(drop, sig, 0)` must NOT be falsely refused.
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("most_gap") && m.contains("`drop`") && m.contains("`sig`")),
        "unexpected false most_gap refusal for drop vs sig: {messages:?}"
    );
    // `most_gap(f_a, f_b, 0)` MUST be refused (overlapping runs in shared foreign frame 2).
    assert!(
        messages
            .iter()
            .any(|m| m.contains("`f_a`") && m.contains("`f_b`") && m.contains("most_gap")),
        "expected most_gap refusal for f_a vs f_b, got {messages:?}"
    );
    // Foreign-only `sh_l` must NOT falsely satisfy `shield("y", by = "vss")`
    // on `sig`'s left (leaving foreign-only aggressor `drop` caught on the
    // left), while own-frame `sh_r` satisfies `sig`'s right.
    assert!(
        messages.iter().any(|m| m.contains("doesn't shield `sig`")
            && m.contains("left")
            && m.contains("`drop`")),
        "expected shield refusal on sig's left catching drop past foreign-only sh_l, got {messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("doesn't shield `sig`") && m.contains("right")),
        "unexpected shield refusal on sig's right (sh_r spans frame 1): {messages:?}"
    );
}

#[test]
fn foreign_column_respects_authored_vertical_separation() {
    // Review P1 (`disjoint-probe`, `disjoint-reverse`): when authored `above`
    // statements and horizontal wire run membership prove a foreign-only
    // column vertically disjoint from an own-frame column or band, the
    // conservative full-frame fallback yields so no false `Bound::Columns`,
    // `Bound::End`, or `clear` refusal is emitted and an explicit reversed
    // `left_of` is accepted. Unresolved heights and ineffective `above`
    // layers keep the conservative fallback.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "vss"]),
        devices: [(
            "M1".to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: [("d", "x"), ("g", "c"), ("s", "vss"), ("b", "vss")]
                    .map(|(t, n)| (t.to_string(), n.to_string()))
                    .into(),
            },
        )]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |extra_stmts: &str, foreign_inside: bool, label_vias: (bool, bool, bool)| {
        let cols = if foreign_inside {
            "                left_end(band_above, band_below),\n\
             \x20               foreign_probe := column(\"b\"),\n\
             \x20               local_probe := column(\"a\"),\n\
             \x20               aux_col := column(\"a\"),\n\
             \x20               right_end(band_above, band_below),"
        } else {
            "                foreign_probe := column(\"b\"),\n\
             \x20               local_probe := column(\"a\"),\n\
             \x20               aux_col := column(\"a\"),\n\
             \x20               left_end(band_above, band_below),\n\
             \x20               right_end(band_above, band_below),"
        };
        let local_j = if label_vias.0 {
            "local_v := via(local_probe)"
        } else {
            "local_probe"
        };
        let aux_j = if label_vias.1 {
            "aux_v := via(aux_col)"
        } else {
            "aux_col"
        };
        let foreign_j = if label_vias.2 {
            "foreign_v := via(foreign_probe)"
        } else {
            "foreign_probe"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
{cols}
            ],
            rows = [
                band_above := row(\"M1\", sd = \"up\"),
                t_local := track(wire(\"a\", {local_j}, {aux_j}, to = \"right\")),
                band_below := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                r2 := rail(\"vss\"),
                t_foreign := track(wire(\"b\", {foreign_j}, to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
{extra_stmts}    ],
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };
    let check_bounds = |variant: &Variant| {
        let id = |label: &str| {
            let at = variant
                .things
                .iter()
                .position(|t| t.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label}"));
            variant::Id(at as u32)
        };
        let has_col = |l: &str, r: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    variant::Bound::Columns { left, right, .. }
                        if *left == id(l) && *right == id(r)
                )
            })
        };
        let has_end = |c: &str, band: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    variant::Bound::End { column, band: bb, .. }
                        if *column == id(c) && *bb == id(band)
                )
            })
        };
        (
            has_col("foreign_probe", "local_probe"),
            has_end("foreign_probe", "band_above"),
            has_end("foreign_probe", "band_below"),
        )
    };

    // 1. Direct `above(local_v, foreign_v, layers = ["m3"])`:
    //    - separates `foreign_probe` from `local_probe` and from `band_above`
    //      (which is strictly above `t_local` in frame 0),
    //    - leaves `band_below` unresolved (still bound),
    //    - accepts reversed `left_of(local_probe, foreign_probe, layers = ["m3"])`.
    let v = run(&build(
        "        above(local_v, foreign_v, layers = [\"m3\"]),\n\
         \x20       left_of(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (true, false, true),
    ))
    .expect("disjoint reversed left_of should pass");
    assert_eq!(check_bounds(&v), (false, false, true));

    // 2. `clear(band_above)` does NOT refuse `foreign_probe` written between
    //    its ends when `above(local_v, foreign_v, layers = ["m3"])` proves
    //    `foreign_probe` strictly below `band_above`, and DOES refuse it when
    //    the `above` is omitted.
    assert!(
        run(&build(
            "        above(local_v, foreign_v, layers = [\"m3\"]),\n\
             \x20       clear(band_above),\n",
            true,
            (true, false, true),
        ))
        .is_ok()
    );
    let errs = run(&build(
        "        clear(band_above),\n",
        true,
        (false, false, false),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`foreign_probe`") && d.message.contains("clear")),
        "{errs:?}"
    );

    // 3. Horizontal wire run membership: `above(aux_v, foreign_v, layers = ["m3"])`
    //    separates `local_probe` (on the same wire run as `aux_v`) and
    //    `band_above` from `foreign_probe`.
    let v = run(&build(
        "        above(aux_v, foreign_v, layers = [\"m3\"]),\n\
         \x20       left_of(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (false, true, true),
    ))
    .expect("wire-run propagated disjoint reversed left_of should pass");
    assert_eq!(check_bounds(&v), (false, false, true));

    // 4. Unresolved control (no `above`): falls back conservatively — emits
    //    `Bound::Columns` and both `Bound::End`s, and refuses reversed `left_of`.
    let v = run(&build("", false, (false, false, false))).unwrap();
    assert_eq!(check_bounds(&v), (true, true, true));
    let errs = run(&build(
        "        left_of(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (false, false, false),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("against the written order")),
        "{errs:?}"
    );

    // 5. Ineffective `above` on `layers = ["m5"]` (neither m2-m3 via has m5):
    //    leaves heights unresolved, so the conservative fallback holds and
    //    reversed `left_of` is still refused.
    let errs = run(&build(
        "        above(local_v, foreign_v, layers = [\"m5\"]),\n\
         \x20       left_of(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (true, false, true),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("against the written order")),
        "{errs:?}"
    );
}

#[test]
fn reversed_left_of_on_foreign_vias_is_refused() {
    // Review P2 (`reversed-foreign-vias`): `left_of` naming foreign vias
    // against `Bound::Columns` (or transitive `Bound::End` / same-column run)
    // is refused at the authored statement, while an order restricted to a
    // layer neither endpoint carries is still accepted.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |stmt: &str, label_nb_t: bool, label_far: bool| {
        let nb_t_j = if label_nb_t {
            "nb_cl_t := via(nb_cl)"
        } else {
            "nb_cl"
        };
        let far_j = if label_far {
            "far_v := via(far_m4)"
        } else {
            "far_m4"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t_top := track(
                    wire(\"a\", cm_ccr_t := via(cm_ccr), to = \"left\"),
                    wire(\"b\", {nb_t_j}, to = \"left\"),
                ),
                r0 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(\"a\"),
                nb_cl := column(\"b\"),
                left_end(r1),
                right_end(r1),
                far_m4 := column(\"c\", layer = \"m4\"),
            ],
            rows = [
                t_mid := track(wire(\"b\", nb_cl, to = \"right\")),
                r1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                r2 := rail(\"vss\"),
                t_bot := track(
                    wire(\"a\", cm_ccr_b := via(cm_ccr), to = \"right\"),
                    wire(\"c\", {far_j}, to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(cm_ccr_t, cm_ccr_b),
{stmt}    ],
)
"
        )
    };
    let run = |stmt: &str, label_nb_t: bool, label_far: bool| {
        let src = build(stmt, label_nb_t, label_far);
        let document = read(&src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // Direct foreign-via reversal on m3, mixed via-vs-column reversal, and m2
    // via-pad reversal are all refused against `Bound::Columns(cm_ccr, nb_cl)`.
    for stmt in [
        "        left_of(nb_cl_t, cm_ccr_t, layers = [\"m3\"]),\n",
        "        left_of(nb_cl_t, cm_ccr, layers = [\"m3\"]),\n",
        "        left_of(nb_cl_t, cm_ccr_t, layers = [\"m2\"]),\n",
    ] {
        let errs = run(stmt, true, false).unwrap_err();
        assert!(
            errs.iter().any(|d| d.message.contains("`nb_cl`")
                && d.message.contains("`cm_ccr`")
                && d.message.contains("against the written order")),
            "expected refusal for {stmt:?}, got {errs:?}"
        );
    }

    // Layer neither endpoint carries (`m5`) is accepted.
    assert!(
        run(
            "        left_of(nb_cl_t, cm_ccr_t, layers = [\"m5\"]),\n",
            true,
            false
        )
        .is_ok()
    );

    // Two vias of the same column contradict its vertical run.
    let errs = run(
        "        left_of(cm_ccr_t, cm_ccr_b, layers = [\"m3\"]),\n",
        false,
        false,
    )
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("same column `cm_ccr`")
                && d.message.contains("contradicts its vertical run")),
        "{errs:?}"
    );

    // Transitive `Bound::End`-forced reversal across `r1` (`cm_ccr` left of
    // `r1`, `far_m4` right of `r1`, no direct `Bound::Columns` because m3 vs m4).
    let errs = run(
        "        left_of(far_v, cm_ccr_t, layers = [\"m2\"]),\n",
        false,
        true,
    )
    .unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("`far_m4`")
            && d.message.contains("`cm_ccr`")
            && d.message.contains("bound order of `columns`")),
        "{errs:?}"
    );
}

#[test]
fn shield_evaluates_shared_foreign_frame_and_catches_in_between_metal() {
    // Review P2 (`shared-foreign-shield`): a foreign-only signal column whose
    // landings all lie in one neighbouring frame evaluates shield coverage in
    // that frame, accepting shields proven to span it there while still
    // catching any in-between aggressor whose height cannot be ruled out.
    let facts = Facts {
        module: schematic(&["a", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |sh_l_decl: &str,
                 between_col: &str,
                 extra_f1_row: &str,
                 extra_f2_row: &str,
                 extra_stmt: &str,
                 label_sig1: bool| {
        let sig1_j = if label_sig1 {
            "sig_v1 := via(sig)"
        } else {
            "sig"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                {sh_l_decl}
{between_col}                sig := column(\"y\"),
                sh_r := column(\"vss\", to = \"top\"),
            ],
            rows = [
{extra_f1_row}                r1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                t_sig1 := track(wire(\"y\", {sig1_j}, to = \"right\")),
                t_sig2 := track(wire(\"y\", sig, to = \"right\")),
                r2 := rail(\"vss\", sh_l, sh_r),
{extra_f2_row}            ],
        ),
    ],
    align = \"top\",
    statements = [
{extra_stmt}        shield(\"y\", by = \"vss\"),
    ],
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // 1. Clean shared-foreign-frame shielding passes.
    assert!(
        run(&build(
            "sh_l := column(\"vss\", to = \"top\"),",
            "",
            "",
            "",
            "",
            false,
        ))
        .is_ok()
    );

    // 2. Left shield stopping short of `t_sig1` (no `to = "top"`) fails at
    //    `t_sig1` in frame 1 (not in frame 0).
    let errs = run(&build("sh_l := column(\"vss\"),", "", "", "", "", false)).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`t_sig1`")),
        "{errs:?}"
    );

    // 3. Unresolved own-frame same-layer aggressor written between `sh_l` and
    //    `sig` is caught on the left.
    let errs = run(&build(
        "sh_l := column(\"vss\", to = \"top\"),",
        "                agg := column(\"a\"),\n",
        "                t_agg := track(wire(\"a\", agg, to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`agg`")),
        "{errs:?}"
    );

    // 4. Same own-frame aggressor ruled out by `above(agg_v, sig_v1)` passes.
    assert!(
        run(&build(
            "sh_l := column(\"vss\", to = \"top\"),",
            "                agg := column(\"a\"),\n",
            "                t_agg := track(wire(\"a\", agg_v := via(agg), to = \"right\")),\n",
            "",
            "        above(agg_v, sig_v1),\n",
            true,
        ))
        .is_ok()
    );

    // 5. Unresolved own-frame neighbouring-metal (m4) aggressor (on an m4 wire
    //    so it has no m3 via) written between `sh_l` and `sig` is caught by
    //    `between`.
    let errs = run(&build(
        "sh_l := column(\"vss\", to = \"top\"),",
        "                agg_m4 := column(\"a\", layer = \"m4\"),\n",
        "                t_agg := track(wire(\"a\", agg_m4, layer = \"m4\", to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`agg_m4`") && d.message.contains("neighbouring metal")),
        "{errs:?}"
    );

    // 6. Unresolved own-frame m5 via spanning m3 written between `sh_l` and
    //    `sig` is caught by `beside`'s via check.
    let errs = run(&build(
        "sh_l := column(\"vss\", to = \"top\"),",
        "                agg_m5 := column(\"a\", layer = \"m5\"),\n",
        "                t_agg := track(wire(\"a\", agg_m5, to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`agg_m5`")),
        "{errs:?}"
    );

    // 7. Aggressor landing only in the shared foreign frame at a track strictly
    //    below `sig`'s span does not break shielding.
    assert!(
        run(&build(
            "sh_l := column(\"vss\", to = \"top\"),",
            "                agg_low := column(\"a\"),\n",
            "",
            "                t_low := track(wire(\"a\", agg_low, to = \"right\")),\n",
            "",
            false,
        ))
        .is_ok()
    );
}

#[test]
fn clear_refuses_foreign_column_between_tracks_in_cleared_interval() {
    // Re-review P2 (`clear-crossing-forced-x`, `clear-crossing-gap`,
    // `clear-upper-only`, `clear-lower-only`): `clear` skips the horizontal
    // proof for a foreign-only column only when it is proven entirely above or
    // entirely below the whole cleared interval — never when two `above`
    // statements place it between two tracks inside the cleared region.
    let make_mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let facts = Facts {
        module: schematic(&["d1", "g1", "d2", "g2", "agg", "vss"]),
        devices: [
            ("M1".to_string(), make_mos("d1", "g1")),
            ("M2".to_string(), make_mos("d2", "g2")),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // 1. Forced inside `upper..ground_l` between `t_high` and `t_low` by two
    //    `above` statements and flanking full-height ground columns -> refused.
    let forced_x = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                left_ground := column(\"vss\", to = [\"top\", \"bottom\"]),
                aggressor := column(\"agg\"),
                right_ground := column(\"vss\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower, ground_l),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_high := track(wire(\"vss\", v_high := via(left_ground), right_ground)),
                t_low := track(wire(\"vss\", v_low := via(left_ground), right_ground)),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                ground_r := rail(\"vss\"),
                t_aggressor := track(wire(\"agg\", v_aggressor := via(aggressor), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(v_high, v_aggressor, layers = [\"m3\"]),
        above(v_aggressor, v_low, layers = [\"m3\"]),
        left_of(left_ground, aggressor, layers = [\"m3\"]),
        left_of(aggressor, right_ground, layers = [\"m3\"]),
        clear(upper, ground_l),
    ],
)
";
    let errs = run(forced_x).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`aggressor`") && d.message.contains("stands within")),
        "{errs:?}"
    );

    // 2. Unflanked `aggressor` sitting in the gap between `t_high` and `t_low`
    //    within `clear(upper, ground_l)` -> refused as unproven outside ends.
    let crossing_gap = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                aggressor := column(\"agg\"),
                right_end(upper, lower, ground_l),
                marker := column(\"vss\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_high := track(wire(\"vss\", v_high := via(marker), to = \"right\")),
                t_low := track(wire(\"vss\", v_low := via(marker), to = \"right\")),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                ground_r := rail(\"vss\"),
                t_aggressor := track(wire(\"agg\", v_aggressor := via(aggressor), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(v_high, v_aggressor, layers = [\"m3\"]),
        above(v_aggressor, v_low, layers = [\"m3\"]),
        clear(upper, ground_l),
    ],
)
";
    let errs = run(crossing_gap).unwrap_err();
    assert!(
        errs.iter().any(
            |d| d.message.contains("`aggressor`") && d.message.contains("isn't proven outside")
        ),
        "{errs:?}"
    );

    // 3. Same `aggressor` proven strictly below `upper` passes `clear(upper)`.
    let below_upper = crossing_gap.replace("clear(upper, ground_l),", "clear(upper),");
    assert!(run(&below_upper).is_ok());

    // 4. `aggressor` proven entirely above `upper` passes `clear(upper, ground_l)`.
    let above_all = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                aggressor := column(\"agg\"),
                right_end(upper, lower, ground_l),
                marker := column(\"vss\"),
            ],
            rows = [
                t_above := track(wire(\"vss\", v_above := via(marker), to = \"right\")),
                upper := row(\"M1\", sd = \"up\"),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                t_aggressor := track(wire(\"agg\", v_aggressor := via(aggressor), to = \"right\")),
                ground_r := rail(\"vss\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(v_aggressor, v_above, layers = [\"m3\"]),
        clear(upper, ground_l),
    ],
)
";
    assert!(run(above_all).is_ok());
}

#[test]
fn shared_cell_pin_reversed_explicit_chain_passes_frontend() {
    // Re-review P2 (`wide-shared-pin-cycle`): two m3 columns (`up`, `down`)
    // leaving one wide cell pin in opposite directions take no `left_of(up,
    // down)` in expansion (`runs_meet_joined`), so multi-statement `left_of`
    // cycle detection lives in expansion's exact emitted-graph check rather
    // than the front end, letting `down < middle < up` pass `resolve`.
    let facts = Facts {
        module: schematic(&["bias"]),
        devices: [(
            "XK".to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: [("p".to_string(), "bias".to_string())].into(),
            },
        )]
        .into(),
        ports: [("bias".to_string(), Port { role: Role::Signal })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let src = "layout(
    frames = [
        frame(
            columns = [
                feed := column(\"bias\", to = \"top\"),
                left_end(strips),
                up := column(\"bias\"),
                middle := column(\"bias\"),
                down := column(\"bias\", to = \"bottom\"),
                right_end(strips),
            ],
            rows = [
                high := track(wire(\"bias\", feed, middle, layer = \"m3\")),
                low := track(wire(\"bias\", feed, up, layer = \"m3\")),
                strips := cells(\"XK\"),
            ],
            straps = [
                strap(\"bias\", [contacts(strips, \"bias\"), up, down], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(down, middle),
        left_of(middle, up),
    ],
)
";
    let document = read(src, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    assert!(
        resolve(&document, &switches, &values, &facts).is_ok(),
        "valid chain down < middle < up across a shared cell pin must pass front-end check"
    );
}

#[test]
fn vertical_order_is_lazy_on_single_frame_and_linear_at_1000_tracks() {
    // Re-review P3 (`bench/tracks-1000.stk`):
    // 1. On a 1,000-track single-frame diagram, `VerticalOrder` is never built
    //    (0 edges, 0 cached anchors).
    // 2. On a 1,000-track two-frame diagram with a foreign-only column,
    //    `VerticalOrder` stays linear in graph size (`O(T)` track-layer hub
    //    edges instead of `O(T^2)`), caches reachability only for the foreign
    //    column's anchor (`<= 2` anchors instead of 1,000+), and still proves
    //    exact separation for tracks above the `above` pivot while binding
    //    unresolved tracks below it.
    let facts = Facts {
        module: schematic(&["vss", "sig"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3"].map(String::from).into(),
            metals: ["m1", "m2", "m3"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    const N: usize = 1000;

    let mut single =
        String::from("layout(\n    frames = [\n        frame(\n            columns = [\n");
    for i in 0..N {
        single.push_str(&format!("                c{i:04} := column(\"vss\"),\n"));
    }
    single.push_str("                left_end(ground),\n                right_end(ground),\n            ],\n            rows = [\n");
    for i in 0..N {
        single.push_str(&format!(
            "                t{i:04} := track(wire(\"vss\", c{i:04}, to = \"right\")),\n"
        ));
    }
    single.push_str(
        "                ground := rail(\"vss\"),\n            ],\n        ),\n    ],\n)\n",
    );

    let doc_single = read(&single, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let vals_single = evaluate(&doc_single, &unset(), pdk.clone()).unwrap();
    let sw_single = switches(&doc_single, &unset(), pdk.clone());
    let var_single = resolve(&doc_single, &sw_single, &vals_single, &facts).unwrap();
    let ix_single = crate::checks::Index::new(&var_single, &facts);
    assert!(!ix_single.vertical_built());
    assert_eq!(ix_single.vertical_edge_count(), 0);
    assert_eq!(ix_single.vertical_cached_anchors(), 0);

    // Two-frame 1,000-track diagram with one foreign-only column separated
    // below `t0500` via `above(v0500, v_f, layers = ["m3"])`.
    let mut multi = String::from(
        "layout(\n    frames = [\n        frame(\n            columns = [\n                f_col := column(\"sig\"),\n",
    );
    for i in 0..N {
        multi.push_str(&format!("                c{i:04} := column(\"vss\"),\n"));
    }
    multi.push_str("                left_end(ground),\n                right_end(ground),\n            ],\n            rows = [\n");
    for i in 0..N {
        if i == 500 {
            multi.push_str(
                "                t0500 := track(wire(\"vss\", v0500 := via(c0500), to = \"right\")),\n",
            );
        } else {
            multi.push_str(&format!(
                "                t{i:04} := track(wire(\"vss\", c{i:04}, to = \"right\")),\n"
            ));
        }
    }
    multi.push_str("                ground := rail(\"vss\"),\n            ],\n        ),\n");
    multi.push_str(
        "        frame(\n\
             columns = [left_end(r2), right_end(r2)],\n\
             rows = [\n\
                 r2 := rail(\"vss\"),\n\
                 t_f := track(wire(\"sig\", v_f := via(f_col), to = \"right\")),\n\
             ],\n\
         ),\n\
     ],\n\
     align = \"top\",\n\
     statements = [\n\
         above(v0500, v_f, layers = [\"m3\"]),\n\
     ],\n\
 )\n",
    );

    let doc_multi = read(&multi, &schema()).unwrap();
    let vals_multi = evaluate(&doc_multi, &unset(), pdk.clone()).unwrap();
    let sw_multi = switches(&doc_multi, &unset(), pdk);
    let var_multi = resolve(&doc_multi, &sw_multi, &vals_multi, &facts).unwrap();
    let ix_multi = crate::checks::Index::new(&var_multi, &facts);
    assert!(ix_multi.vertical_built());
    // Linear O(N) edges (hub chain + wire/via/band edges ~ 8*N), nowhere near
    // quadratic O(N^2) (~500,000).
    assert!(
        ix_multi.vertical_edge_count() < 15_000,
        "expected linear vertical edge count at N={N}, got {}",
        ix_multi.vertical_edge_count()
    );
    // Reachability cached only at `f_col`'s single foreign station anchor.
    assert!(
        ix_multi.vertical_cached_anchors() <= 2,
        "expected O(1) cached BFS anchors at N={N}, got {}",
        ix_multi.vertical_cached_anchors()
    );
    // Exact semantic split: `c0000..=c0500` are strictly above `v_f` (no
    // `Bound::Columns`), while `c0501..c1000` remain unresolved (bound).
    let f_id = variant::Id(
        var_multi
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("f_col"))
            .unwrap() as u32,
    );
    let bound_against_f: usize = ix_multi
        .column_pairs
        .iter()
        .filter(|(l, _, _)| *l == f_id)
        .count();
    assert_eq!(bound_against_f, N - 501);
}

#[test]
fn mirror_y_columns_and_left_of_defer_cells_pin_only_overlap_to_expansion() {
    let mut facts = cells_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());

    // 1. Two m4 columns landing by bracketed via over m3 straps on opposite
    //    sides of a `Def::Cells` row: overlap only at the `Def::Cells` row, so
    //    frontend defers height-overlap checking to expansion, while still
    //    keeping `Bound::Columns` for expansion to verify.
    let opposite_via = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\"),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"XC\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let ok = resolved_with(opposite_via, &facts).expect("opposite-side m4-over-m3 should resolve");
    assert!(
        ok.bound
            .iter()
            .any(|b| matches!(b, crate::variant::Bound::Columns { .. })),
        "Bound::Columns must remain so expansion checks placed pin y-ranges"
    );

    // 2. Reversed `left_of(b, a)` is also deferred to expansion when `a` and `b`
    //    meet only at bracketed `Def::Cells` pin landings.
    let reversed_left_of = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\"),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"XC\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_of(b, a),
    ],
)
";
    assert!(
        resolved_with(reversed_left_of, &facts).is_ok(),
        "left_of(b, a) across cells-pin-only overlap should defer to expansion"
    );

    // 3. Passing strictly through the `Def::Cells` row is still refused in frontend.
    let passing_through = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\"),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"XC\"),
                t_dn := track(wire(\"outp\", a, to = \"left\"), wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = resolved_with(passing_through, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("holds them at one x") && m.contains("overlaps in height")),
        "passing strictly through cells row must be refused in frontend, got {err:?}"
    );

    // 4. Unbracketed straps (columns beside the cell, not bracketed on pins)
    //    are still refused in frontend.
    let unbracketed = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                right_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\"),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"XC\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", contacts(stage, \"outp\"), a, layer = \"m3\"),
                strap(\"outn\", contacts(stage, \"outn\"), b, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = resolved_with(unbracketed, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("holds them at one x") && m.contains("overlaps in height")),
        "unbracketed straps on cells row must still be refused in frontend, got {err:?}"
    );
}

#[test]
fn mixed_frame_column_binds_ends_columns_clear_and_respects_vertical_separation() {
    // A mixed column declared in frame 0 (`mix_a` on m3, landing at top track
    // `t1` in frame 0 AND on `t_f` in frame 1) must NOT collapse its vertical
    // span to its own-frame landing alone:
    // 1. Without authored vertical separation, its foreign leg binds
    //    `Bound::End` against lower band `r2`, binds `Bound::Columns` against
    //    `mix_b` and `local_bot`, and is caught by `clear` over `r2`.
    // 2. Adding `above(va_f, r2)` proves every station of `mix_a` strictly
    //    above `r2` and `t2`, releasing `Bound::End(mix_a, r2)`,
    //    `Bound::Columns(mix_a, local_bot)`, and `clear` over `r2`, while
    //    keeping `Bound::End(mix_a, r1)` and `Bound::Columns(mix_a, mix_b)`.
    // 3. `shield` on a mixed signal column checks lines of its declaring frame
    //    that `reaches_line` cannot rule out.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "y", "vss"]),
        devices: [
            (
                "M1".to_string(),
                Device {
                    kind: DeviceKind::Mosfet,
                    terminals: [("d", "x"), ("g", "y"), ("s", "vss"), ("b", "vss")]
                        .map(|(t, n)| (t.to_string(), n.to_string()))
                        .into(),
                },
            ),
            (
                "M2".to_string(),
                Device {
                    kind: DeviceKind::Mosfet,
                    terminals: [("d", "x"), ("g", "y"), ("s", "vss"), ("b", "vss")]
                        .map(|(t, n)| (t.to_string(), n.to_string()))
                        .into(),
                },
            ),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            min_widths: [("m3".to_string(), 280)].into(),
            min_spaces: [("m3".to_string(), 280)].into(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |col_extra: &str, extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1, r2),
                right_end(r1, r2),
                sh_l := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                mix_a := column(\"a\", layer = \"m3\"{col_extra}),
                sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),
                mix_b := column(\"b\", layer = \"m3\"),
                local_bot := column(\"c\", layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                t1 := track(wire(\"a\", va_0 := via(mix_a), to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_sep := track(wire(\"vss\", sh_l, sh_r, to = \"left\")),
                r2 := row(\"M2\", sd = \"down\"),
                t2 := track(
                    wire(\"b\", vb_0 := via(mix_b), to = \"left\"),
                    wire(\"c\", local_bot, to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(\"vss\"),
                t_f := track(
                    wire(\"a\", va_f := via(mix_a), to = \"right\"),
                    wire(\"b\", vb_f := via(mix_b), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(va_0, va_f),
        above(vb_0, vb_f),
{extra_stmts}    ],
    interface = interface(
        ports = [
            port(\"vss\", sites = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };
    use variant::{Against, Bound};
    let check_bounds = |variant: &Variant| {
        let id = |label: &str| {
            let at = variant
                .things
                .iter()
                .position(|t| t.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label}"));
            variant::Id(at as u32)
        };
        let has_cols = |l: &str, r: &str, layer: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    Bound::Columns { left, right, layers }
                        if *left == id(l) && *right == id(r) && layers.iter().any(|x| x == layer)
                )
            })
        };
        let has_end = |c: &str, band: &str, want: Against| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    Bound::End { column, band: bb, against }
                        if *column == id(c) && *bb == id(band) && *against == want
                )
            })
        };
        (
            has_end("mix_a", "r1", Against::Right),
            has_end("mix_a", "r2", Against::Right),
            has_cols("mix_a", "mix_b", "m3"),
            has_cols("mix_a", "local_bot", "m3"),
        )
    };

    // 1. Unresolved foreign leg: `mix_a` binds against both `r1` and `r2` and
    //    against both `mix_b` and `local_bot`.
    let unresolved = run(&build("", "")).unwrap();
    assert_eq!(check_bounds(&unresolved), (true, true, true, true));

    // 2. Separating `va_f` above `t_sep` proves `va_0, va_f < t_sep < r2 <
    //    vb_0 < vb_f`, releasing `r2`, `mix_b`, and `local_bot` while keeping
    //    `r1` (since `va_0 < r1` and `va_f` is only bounded above `t_sep`).
    let separated = run(&build("", "        above(va_f, t_sep),\n")).unwrap();
    assert_eq!(check_bounds(&separated), (true, false, false, false));

    // 3. `clear(r2)` when `mix_a` sits between `left_end(r2)` and `right_end(r2)`
    //    fails while `va_f` is unresolved (because `mix_a` may reach `r2`) and
    //    passes once `va_f` is proven above `t_sep`.
    let inside_r2 = |extra: &str| {
        build("", extra)
            .replace(
                "left_end(r1, r2),\n                right_end(r1, r2),",
                "left_end(r1, r2),\n                right_end(r1),",
            )
            .replace(
                "sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),",
                "right_end(r2),\n                sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),",
            )
    };
    let clear_err = run(&inside_r2("        clear(r2),\n")).unwrap_err();
    assert!(
        clear_err
            .iter()
            .any(|d| d.message.contains("`mix_a`") && d.message.contains("`clear`")),
        "expected clear refusal on mixed column mix_a inside r2, got {clear_err:?}"
    );
    run(&inside_r2(
        "        above(va_f, t_sep),\n        clear(r2),\n",
    ))
    .expect("mixed column proven above t_sep should clear r2");

    // 4. `shield("a", by = "vss")`: `sh_r` covers only `t1..t_sep`, so `mix_a`
    //    is unshielded at `r2` when unresolved and shielded on all reachable
    //    lines once `va_f` is proven above `t_sep`.
    let shield_err = run(&build("", "        shield(\"a\", by = \"vss\"),\n")).unwrap_err();
    assert!(
        shield_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix_a`") && d.message.contains("`r2`")),
        "expected shield refusal on mix_a at lower line r2, got {shield_err:?}"
    );
    let shield_sep = run(&build(
        "",
        "        above(va_f, t_sep),\n        shield(\"a\", by = \"vss\"),\n",
    ));
    let sep_errs = shield_sep.err().unwrap_or_default();
    assert!(
        !sep_errs.iter().any(|d| d.message.contains("`mix_a`")),
        "expected mix_a to be shielded once above t_sep, got {sep_errs:?}"
    );

    // 5. `shield` must not credit shield candidates proven vertically disjoint
    //    from the signal column: mixed M3 signal `mix` extends downward from
    //    `t_mid` while grounded M3 shields `sh_l`/`sh_r` extend upward from
    //    `t_mid`. Without `above`, both shields bind horizontally and pass;
    //    with `above(sh_l, mix)` and `above(sh_r, mix)` on M3, neither is
    //    bound against `mix` and `shield` must refuse both sides. Likewise a
    //    grounded M4 column's via at `t_mid` spanning M3 must not be credited
    //    when proven disjoint from `mix` by `above`.
    let disjoint_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(\"vss\", layer = \"m3\", to = \"top\"),
                mix := column(\"a\", layer = \"m3\"),
                sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(\"vss\", sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(\"vss\", sh_l, sh_r, to = \"left\"),
                    wire(\"a\", vm_0 := via(mix), to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(\"vss\"),
                t_f := track(wire(\"a\", vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(vm_0, vm_f),
        shield(\"a\", by = \"vss\"),
{extra_stmts}    ],
    interface = interface(
        ports = [
            port(\"vss\", sites = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_shield("")).expect("bound shields at t_mid should shield mix");
    let disjoint_err = run(&disjoint_shield(
        "        above(sh_l, mix, layers = [\"m3\"]),\n        above(sh_r, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left"))
            && disjoint_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("right")),
        "shields proven vertically disjoint by `above` must not be credited, got {disjoint_err:?}"
    );
    let disjoint_via_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(\"vss\", layer = \"m4\", to = \"top\"),
                mix := column(\"a\", layer = \"m3\"),
                sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(\"vss\", sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(\"vss\", v_shl := via(sh_l), sh_r, to = \"left\"),
                    wire(\"a\", vm_0 := via(mix), to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(\"vss\"),
                t_f := track(wire(\"a\", vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(vm_0, vm_f),
        shield(\"a\", by = \"vss\"),
{extra_stmts}    ],
    interface = interface(
        ports = [
            port(\"vss\", sites = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_via_shield("").replace("v_shl := via(sh_l)", "sh_l"))
        .expect("bound shield via spanning M3 at t_mid should shield mix");
    let disjoint_via_err = run(&disjoint_via_shield(
        "        above(v_shl, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_via_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left")),
        "shield via proven vertically disjoint by `above` must not be credited, \
         got {disjoint_via_err:?}"
    );

    // 6. A shield wire on the signal's layer (`layer = "m3"`) whose endpoint
    //    column is proven vertically disjoint from `mix` must not bypass the
    //    horizontal binding check.
    let disjoint_wire_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(\"vss\", layer = \"m3\", to = \"top\"),
                mix := column(\"a\", layer = \"m3\"),
                sh_r := column(\"vss\", layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(\"vss\", sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(\"vss\", sh_l, to = \"left\", layer = \"m3\"),
                    wire(\"a\", vm_0 := via(mix), to = \"left\"),
                    wire(\"vss\", sh_r, to = \"right\", layer = \"m3\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(\"vss\"),
                t_f := track(wire(\"a\", vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        above(vm_0, vm_f),
        shield(\"a\", by = \"vss\"),
{extra_stmts}    ],
    interface = interface(
        ports = [
            port(\"vss\", sites = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_wire_shield("")).expect("bound M3 shield wires at t_mid should shield mix");
    let disjoint_wire_err = run(&disjoint_wire_shield(
        "        above(sh_l, mix, layers = [\"m3\"]),\n        above(sh_r, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_wire_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left"))
            && disjoint_wire_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("right")),
        "shield wires whose endpoint columns are proven vertically disjoint must not be credited, \
         got {disjoint_wire_err:?}"
    );

    // 7. A foreign-only M3 signal (`sig`) next to a mixed M4 ground column
    //    (`sh_l`) that lands on an own-frame M4 track and on both foreign M2
    //    signal tracks has no M3 `Bound::Columns` edge (since foreign via pads
    //    are not projected in `foreign_metal_extents`), so `shield` must not
    //    credit `sh_l`'s unbound foreign M3 vias.
    let unbound_foreign_via_shield = "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(\"vss\", layer = \"m4\"),
                sig := column(\"a\", layer = \"m3\"),
                sh_r := column(\"vss\", layer = \"m3\"),
            ],
            rows = [
                t_own := track(wire(\"vss\", sh_l, to = \"left\", layer = \"m4\")),
                r1 := row(\"M1\", sd = \"up\"),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(\"vss\"),
                t_f1 := track(
                    wire(\"vss\", sh_l, to = \"left\"),
                    wire(\"a\", sig, to = \"right\"),
                    wire(\"vss\", sh_r, to = \"right\"),
                ),
                t_f2 := track(
                    wire(\"vss\", sh_l, to = \"left\"),
                    wire(\"a\", sig, to = \"right\"),
                    wire(\"vss\", sh_r, to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        shield(\"a\", by = \"vss\"),
    ],
    interface = interface(
        ports = [
            port(\"vss\", sites = {\"l\": sh_l, \"r\": sh_r}),
        ],
        requires_from_parent = [
            connect(\"vss\", all_sites = True),
        ],
    ),
)
";
    let unbound_via_err = run(unbound_foreign_via_shield).unwrap_err();
    assert!(
        unbound_via_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("left"))
            && !unbound_via_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("right")),
        "unbound foreign M3 via of mixed M4 column must not receive shield credit while bound \
         foreign-only M3 right shield passes, got {unbound_via_err:?}"
    );
}

#[test]
fn block_ports_without_pins_are_refused_in_the_front_end() {
    use circuit_rust_proto::ledare::Port as ProtoPort;

    let mut facts = pair_facts();
    facts.check_ports_pinned = true;
    // Give the module declared ports in explicit order (including a no-device
    // port "extra" to mirror a schematic `no_connect = True` port).
    facts.module.ports = ["inp", "inn", "outn", "outp", "vss", "extra"]
        .into_iter()
        .map(|name| ProtoPort {
            name: name.to_string(),
            ..Default::default()
        })
        .collect();
    facts.ports = ["inp", "inn", "outn", "outp", "vss", "extra"]
        .into_iter()
        .map(|name| (name.to_string(), Port { role: Role::Signal }))
        .collect();
    let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut facts.module.body
    else {
        panic!("netlist");
    };
    netlist.nets.push("extra".to_string());

    // 1. Multiple missing ports are reported in schematic port order when `interface(...)` is absent.
    let missing_many = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, bottom),
                inp_col := column(\"inp\", to = \"bottom\"),
                inn_col := column(\"inn\", to = \"bottom\"),
                right_end(pair, bottom),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    wire(\"inp\", inp_col, gate(left(pair), \"inp\")),
                    wire(\"inn\", gate(right(pair), \"inn\"), inn_col),
                ),
                bottom := rail(\"vss\"),
            ],
        ),
    ],
)
";
    assert_eq!(
        resolved_with(missing_many, &facts).unwrap_err(),
        vec![
            "the ports \"inp\", \"inn\", \"outn\", \"outp\", \"vss\", \"extra\" have no pin: \
             declare each in `interface(ports = [...])`"
        ]
    );

    // 2. A single missing port (including one with no device terminal on it)
    //    is refused when `interface(...)` omits it.
    let missing_one = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, bottom),
                inp_col := column(\"inp\", to = \"bottom\"),
                outn_col := column(\"outn\", to = \"top\"),
                outp_col := column(\"outp\", to = \"top\"),
                inn_col := column(\"inn\", to = \"bottom\"),
                right_end(pair, bottom),
            ],
            rows = [
                t_out := track(
                    wire(\"outn\", [contacts(pair, \"outn\"), outn_col]),
                    wire(\"outp\", [contacts(pair, \"outp\"), outp_col]),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    wire(\"inp\", inp_col, gate(left(pair), \"inp\")),
                    wire(\"inn\", gate(right(pair), \"inn\"), inn_col),
                ),
                bottom := rail(\"vss\"),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(\"inp\", edge_part(inp_col, \"bottom\")),
            port(\"outn\", edge_part(outn_col, \"top\")),
            port(\"outp\", edge_part(outp_col, \"top\")),
            port(\"inn\", edge_part(inn_col, \"bottom\")),
            port(\"vss\", bottom),
        ],
    ),
)
";
    let err = resolved_with(missing_one, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("schematic port \"extra\" has no active")),
        "{err:?}"
    );

    // 3. Pinning the remaining port satisfies the check.
    let pinned_all = missing_one
        .replace(
            "inn_col := column(\"inn\", to = \"bottom\"),",
            "inn_col := column(\"inn\", to = \"bottom\"),\n                \
             extra_col := column(\"extra\", to = [\"top\", \"bottom\"]),",
        )
        .replace(
            "port(\"vss\", bottom),",
            "port(\"vss\", bottom),\n            port(\"extra\", extra_col),",
        );
    assert!(resolved_with(&pinned_all, &facts).is_ok());

    // 4. `resolve_derived` on `Scope::Block` enforces the same check.
    let pdk = Pdk::new("gf180mcuD");
    let params = unset();
    let doc = read_derived(missing_one, &schema()).unwrap();
    let values = evaluate(&doc, &params, pdk.clone()).unwrap();
    let sw = switches(&doc, &params, pdk);
    let derived_err = resolve_derived(&doc, &sw, &values, &facts, Scope::Block(&[]))
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(
        derived_err
            .iter()
            .any(|m| m.contains("schematic port \"extra\" has no active")),
        "{derived_err:?}"
    );
}

#[test]
fn pin_filters_read_sort_print_and_refuse_invalid_syntax() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                c := column(
                    \"mid\",
                    over = contact_set(stages, \"mid\", only = [\"X2.a\", \"X1.y\"]),
                    layer = \"m5\",
                ),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    above = [
                        t := track(
                            wire(
                                \"mid\",
                                [
                                    contacts(stages, \"mid\", without = [\"X2.a\", \"X1.y\"]),
                                    contacts(
                                        stages,
                                        \"mid\",
                                        only = [\"X2.a\", \"X1.y\"],
                                        cuts = \"one\",
                                    ),
                                    c,
                                ],
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
                other := cells(\"X3\"),
            ],
        ),
    ],
    statements = [
        left_of(c, contact_set(stages, \"mid\", without = [\"X2.a\", \"X1.y\"])),
        line_up(
            contact_set(stages, \"mid\", only = [\"X2.a\", \"X1.y\"]),
            contact_set(other, \"mid\"),
        ),
    ],
)
";
    let doc = read(text, &schema()).expect("valid pin filter syntax reads");
    let printed = print(&doc);
    assert!(
        printed.contains("only = [\"X1.y\", \"X2.a\"]"),
        "only pins must print sorted:\n{printed}"
    );
    assert!(
        printed.contains("without = [\"X1.y\", \"X2.a\"]"),
        "without pins must print sorted:\n{printed}"
    );
    assert!(
        printed.contains("only = [\"X1.y\", \"X2.a\"],\n")
            || printed.contains("only = [\"X1.y\", \"X2.a\"], cuts = \"one\""),
        "only must print before cuts:\n{printed}"
    );
    // Round-trip stability: printing the re-read output gives identical text.
    let doc2 = read(&printed, &schema()).expect("printed diagram re-reads");
    assert_eq!(print(&doc2), printed);

    // Syntax refusals on `contacts` and `contact_set`.
    let wrap = |join: &str| {
        format!(
            "layout(frames = [frame(columns = [left_end(s), right_end(s)], rows = [s := cells(\"X1 | X2\"), t := track(wire(\"mid\", {join}))])])"
        )
    };
    let read_err = |src: &str| -> Vec<String> {
        read(src, &schema())
            .unwrap_err()
            .into_iter()
            .map(|d| d.message)
            .collect()
    };

    // Both `only` and `without`.
    assert!(
        read_err(&wrap(
            "contacts(s, \"mid\", only = [\"X1.y\"], without = [\"X2.a\"])"
        ))
        .iter()
        .any(|m| m
            .contains("takes at most one of `only`, `without`, `only_sites`, or `without_sites`"))
    );
    // Empty list.
    assert!(
        read_err(&wrap("contacts(s, \"mid\", only = [])"))
            .iter()
            .any(|m| m.contains("lists no pins"))
    );
    assert!(
        read_err(&wrap("contacts(s, \"mid\", without = [])"))
            .iter()
            .any(|m| m.contains("lists no pins"))
    );
    // Non-list.
    assert!(
        read_err(&wrap("contacts(s, \"mid\", only = \"X1.y\")"))
            .iter()
            .any(|m| m.contains("is a list of pin names"))
    );
    // Non-pin strings (bare name, path, multi-dot, group, empty).
    for bad in ["\"X1\"", "\"A/X1.y\"", "\"X1.y.0\"", "\"X1+X2\"", "\"\""] {
        let errs = read_err(&wrap(&format!("contacts(s, \"mid\", only = [{bad}])")));
        assert!(
            errs.iter().any(|m| m.contains("is no pin's name")),
            "{bad}: {errs:?}"
        );
    }
    // Duplicate pin.
    assert!(
        read_err(&wrap("contacts(s, \"mid\", only = [\"X1.y\", \"X1.y\"])"))
            .iter()
            .any(|m| m.contains("twice"))
    );
    // Wrapping inside `inner`/`outer` on `contacts` and `contact_set`.
    assert!(
        read_err(&wrap(
            "inner(contacts(left(s), \"mid\", only = [\"X1.y\"]))"
        ))
        .iter()
        .any(|m| m.contains("can't wrap `contacts` with `only`"))
    );
    let over_wrap = "layout(frames = [frame(columns = [left_end(s), c := column(\"mid\", over = outer(contact_set(left(s), \"mid\", without = [\"X1.y\"]))), right_end(s)], rows = [s := cells(\"X1 | X2\")])])";
    assert!(
        read_err(over_wrap)
            .iter()
            .any(|m| m.contains("can't wrap `contact_set` with `without`"))
    );
    // On a rail's `contacts`.
    let rail_filter = "layout(frames = [frame(columns = [left_end(r, g), right_end(r, g)], rows = [r := row(\"M1\", sd = \"down\"), g := rail(\"vss\", contacts(r, \"vss\", only = [\"M1.s\"]))])])";
    assert!(
        read_err(rail_filter)
            .iter()
            .any(|m| m.contains("on a rail's `contacts`"))
    );
    // On `gate(...)`.
    let gate_filter = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := row(\"M1\", sd = \"down\"), t := track(wire(\"g\", gate(r, \"g\", only = [\"M1.g\"])))])])";
    assert!(read_err(gate_filter).iter().any(|m| m.contains("`only`")));
}

#[test]
fn pin_filters_check_devices_terminals_disjointness_over_meet_and_passives() {
    // 1. Valid split joins, subset wire, `no_end_pads`, `over`, disjoint meets,
    //    `line_up`, and mirrored row with filtered `cuts = "one"` (deferred to
    //    lowering).
    let valid_cells = "layout(
    frames = [
        frame(
            columns = [
                left_end(row_a, row_b),
                c_a := column(\"farp\", over = contact_set(row_a, \"farp\", only = [\"XA.p\"]), layer = \"m4\"),
                right_end(row_a, row_b),
            ],
            rows = [
                row_a := cells(
                    \"XA XI\",
                    above = [
                        t_p := track(
                            wire(
                                \"farp\",
                                [contacts(row_a, \"farp\", without = [\"XI.p\"]), c_a],
                                j_xi := contacts(row_a, \"farp\", only = [\"XI.p\"], cuts = \"one\"),
                                layer = \"m3\",
                            ),
                        ),
                        t_n := track(
                            wire(
                                \"farn\",
                                j_xa_n := contacts(row_a, \"farn\", only = [\"XA.n\"]),
                                layer = \"m3\",
                            ),
                        ),
                    ],
                ),
                row_b := cells(
                    \"XP | XN\",
                    mirrored = [\"XP\"],
                    above = [
                        t_vss := track(
                            wire(
                                \"vss\",
                                contacts(left(row_b), \"vss\", only = [\"XP.vss\"], cuts = \"one\"),
                                j_xn := contacts(right(row_b), \"vss\", only = [\"XN.vss\"], cuts = \"one\"),
                                layer = \"m3\",
                            ),
                        ),
                    ],
                ),
            ],
            symmetry = [
                mirror_x(nets = {\"topp\": \"topn\"}, within = [t_vss, row_b]),
            ],
        ),
    ],
    statements = [
        no_end_pads(at = [j_xn], why = \"release only XN.vss's via\"),
        no_end_pads(at = [j_xi, j_xa_n], why = \"release paired farp/farn vias\"),
    ],
)
";
    assert!(
        cells_resolved(valid_cells).is_ok(),
        "valid split + subset + over + no_end_pads failed: {:?}",
        cells_resolved(valid_cells)
    );

    // 2. Disjoint filtered `meet`s on the same row and net are accepted, while
    //    overlapping filters and whole-vs-half are refused naming the shared pin.
    let mut meet_facts = cells_facts();
    meet_facts.devices.insert(
        "XB".to_string(),
        Device {
            kind: DeviceKind::Instance,
            terminals: [("p".to_string(), "farp".to_string())].into(),
        },
    );
    meet_facts.devices.insert(
        "XD".to_string(),
        Device {
            kind: DeviceKind::Instance,
            terminals: [("p".to_string(), "farp".to_string())].into(),
        },
    );
    let disjoint_meets = "layout(
    frames = [
        frame(
            columns = [left_end(top, mid, bot), right_end(top, mid, bot)],
            rows = [
                top := cells(\"XB\"),
                mid := cells(\"XA XI\"),
                bot := cells(\"XD\"),
            ],
        ),
    ],
    statements = [
        exact_gap(top, mid, 0),
        exact_gap(mid, bot, 0),
        meet(contact_set(top, \"farp\"), contact_set(mid, \"farp\", only = [\"XA.p\"])),
        meet(contact_set(mid, \"farp\", only = [\"XI.p\"]), contact_set(bot, \"farp\")),
    ],
)
";
    assert!(
        resolved_with(disjoint_meets, &meet_facts).is_ok(),
        "disjoint filtered meets must pass: {:?}",
        resolved_with(disjoint_meets, &meet_facts)
    );

    let overlap_meets = disjoint_meets.replace("only = [\"XI.p\"]", "only = [\"XA.p\", \"XI.p\"]");
    let overlap_err = resolved_with(&overlap_meets, &meet_facts).unwrap_err();
    assert!(
        overlap_err
            .iter()
            .any(|m| m.contains("pin \"XA.p\"") && m.contains("a pin meets one other")),
        "expected shared pin refusal, got {overlap_err:?}"
    );

    let whole_vs_half_meets = "layout(
    frames = [
        frame(
            columns = [left_end(top, bot), right_end(top, bot)],
            rows = [
                top := cells(\"XA | XI\"),
                bot := cells(\"XB | XD\"),
            ],
        ),
    ],
    statements = [
        exact_gap(top, bot, 0),
        meet(contact_set(top, \"farp\"), contact_set(left(bot), \"farp\")),
        meet(contact_set(left(top), \"farp\"), contact_set(right(bot), \"farp\")),
    ],
)
";
    let wvh_err = resolved_with(whole_vs_half_meets, &meet_facts).unwrap_err();
    assert!(
        wvh_err.iter().any(|m| m.contains("pin \"XA.p\"")),
        "whole-vs-half meet must be refused naming shared pin: {wvh_err:?}"
    );

    // 3. Semantic check refusals on cells rows.
    // Unknown instance / other half hint / unknown port / wrong net / without leaves 0.
    let bad_device = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA | XI\", above = [t := track(wire(\"farp\", contacts(left(r), \"farp\", only = [\"XI.p\"])))])])])";
    let errs = cells_resolved(bad_device).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("not in the left half of `r` (it stands in the other half)")),
        "expected other-half hint: {errs:?}"
    );

    let bad_port = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(\"farp\", contacts(r, \"farp\", only = [\"XA.nope\"])))])])])";
    assert!(
        cells_resolved(bad_port)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("has no port \"nope\""))
    );

    let wrong_net = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(\"farp\", contacts(r, \"farp\", only = [\"XA.n\"])))])])])";
    assert!(
        cells_resolved(wrong_net)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("whose net is \"farn\", not \"farp\""))
    );

    let without_all = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(\"farp\", contacts(r, \"farp\", without = [\"XA.p\", \"XI.p\"])))])])])";
    assert!(
        cells_resolved(without_all)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("`without` leaves `r` with no pins of \"farp\""))
    );

    // Overlapping joins on one wire and on one strap.
    let wire_dup = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(\"farp\", contacts(r, \"farp\"), contacts(r, \"farp\", only = [\"XA.p\"])))])])])";
    assert!(
        cells_resolved(wire_dup)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("joins `r`'s pin \"XA.p\" of \"farp\" twice"))
    );

    let strap_dup = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\")], straps = [strap(\"farp\", contacts(r, \"farp\", only = [\"XA.p\", \"XI.p\"]), contacts(r, \"farp\", only = [\"XI.p\"]), layer = \"m3\")])])";
    assert!(
        cells_resolved(strap_dup)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("this strap joins `r`'s pin \"XI.p\" of \"farp\" twice"))
    );

    // Mixing `inner`/`outer` with `only`/`without` on the same set.
    let mixed_parts = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA | XI\", above = [t := track(wire(\"farp\", inner(contacts(left(r), \"farp\")), contacts(left(r), \"farp\", only = [\"XA.p\"])))])])])";
    assert!(
        cells_resolved(mixed_parts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("mixes `inner`/`outer` and `only`/`without`"))
    );

    // `over` naming a pin not taken by brackets.
    let over_missing = "layout(frames = [frame(columns = [left_end(r), c := column(\"farp\", over = contact_set(r, \"farp\"), layer = \"m4\"), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(\"farp\", [contacts(r, \"farp\", only = [\"XA.p\"]), c], layer = \"m3\"))])])])";
    assert!(
        cells_resolved(over_missing)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("names pin \"XI.p\"") && m.contains("brackets with it don't take"))
    );

    // Refused on transistor row (`Def::Row`) and on subcell row (`cells(sub())`).
    let mos_filter = "layout(frames = [frame(columns = [left_end(pair), right_end(pair)], rows = [t := track(wire(\"outn\", contacts(pair, \"outn\", only = [\"M1.d\"]))), pair := row(\"M1 | M2\", sd = \"up\")])])";
    assert!(
        resolved_with(mos_filter, &pair_facts())
            .unwrap_err()
            .iter()
            .any(|m| m.contains("not a row of transistors"))
    );

    let subcell_filter = "def sub():
    return layout(frames = [frame(columns = [left_end(pair), right_end(pair)], rows = [t := track(w := wire(\"outn\", contacts(pair, \"outn\"), to = \"left\")), pair := row(\"M1 | M2\", sd = \"up\")])], interface = interface(ports = [port(\"outn\", edge_part(w, \"left\"))]))

layout(frames = [frame(columns = [left_end(s), right_end(s)], rows = [s := cells(sub(), above = [t := track(wire(\"outn\", contacts(s, \"outn\", only = [\"sub.outn\"]), layer = \"m3\"))])])])
";
    assert!(
        resolved_with(subcell_filter, &pair_facts())
            .unwrap_err()
            .iter()
            .any(|m| m.contains("not a subcell's row"))
    );

    // 4. Passive rows: resistors (accepts `a`/`b`, refuses `body`), diodes
    //    (refuses body rail terminal), and mirrored `capacitor_units` with the
    //    same capacitor in both halves (`left` and `right` stay disjoint!).
    let mut passive_facts = pair_facts();
    passive_facts.devices.insert(
        "R1".to_string(),
        Device {
            kind: DeviceKind::Resistor,
            terminals: [
                ("a".to_string(), "outn".to_string()),
                ("b".to_string(), "vss".to_string()),
                ("body".to_string(), "vss".to_string()),
            ]
            .into(),
        },
    );
    passive_facts.devices.insert(
        "R2".to_string(),
        Device {
            kind: DeviceKind::Resistor,
            terminals: [
                ("a".to_string(), "outn".to_string()),
                ("b".to_string(), "vss".to_string()),
                ("body".to_string(), "vss".to_string()),
            ]
            .into(),
        },
    );
    passive_facts.devices.insert(
        "C1".to_string(),
        Device {
            kind: DeviceKind::Capacitor,
            terminals: [
                ("a".to_string(), "outn".to_string()),
                ("b".to_string(), "vss".to_string()),
            ]
            .into(),
        },
    );
    passive_facts.devices.insert(
        "C2".to_string(),
        Device {
            kind: DeviceKind::Capacitor,
            terminals: [
                ("a".to_string(), "outn".to_string()),
                ("b".to_string(), "vss".to_string()),
            ]
            .into(),
        },
    );
    passive_facts.devices.insert(
        "D1".to_string(),
        Device {
            kind: DeviceKind::Diode,
            terminals: [
                ("a".to_string(), "vss".to_string()),
                ("c".to_string(), "outn".to_string()),
            ]
            .into(),
        },
    );
    passive_facts
        .diode_bodies
        .insert("D1".to_string(), "a".to_string());

    let valid_resistors = "layout(frames = [frame(columns = [left_end(rs, body), right_end(rs, body)], rows = [rs := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\")], straps = [strap(\"outn\", contacts(rs, \"outn\", without = [\"R2.a\"]), contacts(rs, \"outn\", only = [\"R2.a\"], cuts = \"one\"), layer = \"m2\")])])";
    assert!(
        resolved_with(valid_resistors, &passive_facts).is_ok(),
        "valid resistor filter failed: {:?}",
        resolved_with(valid_resistors, &passive_facts)
    );

    let bad_res_body = "layout(frames = [frame(columns = [left_end(rs, body), right_end(rs, body)], rows = [rs := resistors(\"R1 R2\", body := rail(\"vss\"), tap = \"down\")], straps = [strap(\"vss\", contacts(rs, \"vss\", only = [\"R1.body\"]), layer = \"m2\")])])";
    assert!(
        resolved_with(bad_res_body, &passive_facts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("is the resistor's body"))
    );

    let bad_diode_body = "layout(frames = [frame(columns = [left_end(ds, body), right_end(ds, body)], rows = [ds := diodes(\"D1\", body := rail(\"vss\"))], straps = [strap(\"vss\", contacts(ds, \"vss\", only = [\"D1.a\"]), layer = \"m2\")])])";
    assert!(
        resolved_with(bad_diode_body, &passive_facts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("has no contact of \"vss\"") || m.contains("is the diode's body"))
    );

    // Opposite halves of `capacitor_units` with the same device name `C1` are disjoint!
    let valid_units_halves = "layout(frames = [frame(columns = [left_end(cu), right_end(cu)], rows = [cu := capacitor_units(\"C1 C2 | C2 C1\", legs = \"down\")], straps = [strap(\"outn\", contacts(left(cu), \"outn\", only = [\"C1.a\"]), contacts(right(cu), \"outn\", only = [\"C1.a\"]), layer = \"m4\")])])";
    assert!(
        resolved_with(valid_units_halves, &passive_facts).is_ok(),
        "opposite halves with same cap unit name must be disjoint: {:?}",
        resolved_with(valid_units_halves, &passive_facts)
    );
}

#[test]
fn facts_expose_module_and_instance_port_groups_and_net_problem_hints() {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{
        Connection, Instance, Module, Netlist, Package, Port, module, port,
    };
    use net_images_rust_proto::ledare::NetImages;

    let make_port = |name: &str, group: &str| Port {
        name: name.to_string(),
        direction: EnumValue::from(port::Direction::INPUT),
        role: EnumValue::from(port::Role::SIGNAL),
        group: group.to_string(),
        ..Default::default()
    };
    let child = Module {
        name: "child_arr".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            make_port("top", ""),
            make_port("b0", "bottom_plates"),
            make_port("b1", "bottom_plates"),
            make_port("bd", "bottom_plates"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["b0".into(), "b1".into(), "bd".into(), "top".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let conn = |p: &str, n: &str| Connection {
        port: p.to_string(),
        net: n.to_string(),
        ..Default::default()
    };
    let parent = Module {
        name: "parent_blk".to_string(),
        kind: EnumValue::from(module::Kind::MANUFACTURABLE),
        ports: vec![
            make_port("b0p", "positive"),
            make_port("b1p", "positive"),
            make_port("topp", "topp"),
        ],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec![
                "XN.bd".into(),
                "XP.bd".into(),
                "b0p".into(),
                "b1p".into(),
                "topp".into(),
            ],
            instances: vec![
                Instance {
                    name: "XP".into(),
                    module: "child_arr".into(),
                    connections: vec![
                        conn("top", "topp"),
                        conn("b0", "b0p"),
                        conn("b1", "b1p"),
                        conn("bd", "XP.bd"),
                    ],
                    ..Default::default()
                },
                Instance {
                    name: "XN".into(),
                    module: "child_arr".into(),
                    connections: vec![
                        conn("top", "topp"),
                        conn("b0", "b0p"),
                        conn("b1", "b1p"),
                        conn("bd", "XN.bd"),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg = Package {
        top: "parent_blk".into(),
        modules: vec![child, parent],
        ..Default::default()
    };
    let facts = Facts::new(&pkg, &NetImages::default(), PdkLayers::default()).expect("facts");

    // Own port groups derived by flat canonical indices.
    let pos = facts.port_group("positive").expect("positive group");
    assert_eq!(
        pos.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["b0p", "b1p"]
    );
    assert_eq!(
        facts.port_group("nope").unwrap_err().to_string(),
        "no port group 'nope' (available port groups: 'positive', 'topp')"
    );

    // Direct instance port groups share circuit::port_groups resolution (including open pins).
    let xp = facts
        .instance_port_group("XP", "bottom_plates")
        .expect("XP bottom_plates");
    let summary: Vec<(usize, &str, Option<&str>, &str)> = xp
        .iter()
        .map(|m| {
            (
                m.port_index,
                m.port.name.as_str(),
                m.net.as_deref(),
                m.pin.as_str(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (1, "b0", Some("b0p"), "XP.b0"),
            (2, "b1", Some("b1p"), "XP.b1"),
            (3, "bd", None, "XP.bd"),
        ]
    );

    // Missing instance lists available instances in netlist order ('XP', 'XN'), matching circuit::port_groups.
    assert_eq!(
        facts
            .instance_port_group("XZ", "bottom_plates")
            .unwrap_err()
            .to_string(),
        "parent_blk has no instance 'XZ' (available instances: 'XP', 'XN')"
    );

    // Net lookup: real net wins over same-spelled group; missing net matching a group gets hint.
    assert_eq!(facts.net_problem("topp"), None);
    assert_eq!(
        facts.net_problem("positive").as_deref(),
        Some("parent_blk has no net 'positive' ('positive' is a port group, not a net)")
    );
    assert_eq!(
        facts.net_problem("bottom_plates").as_deref(),
        Some("parent_blk has no net 'bottom_plates'")
    );
}

#[test]
fn column_on_aligned_rails_accepts_opposite_sides_and_refuses_conflicts() {
    let mut facts = capped_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());
    let mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("M0".to_string(), mos("out0", "in0"));
    facts.devices.insert("M3".to_string(), mos("outn", "inp"));
    facts.devices.insert("M4".to_string(), mos("outp", "inn"));

    // 1. Opposite-side rails held level by `align_lines` (by mirrored frames or by rails):
    //    valid without `above`.
    let opposite_axes_bare = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(\"vss\", vss_c),
                l1 := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
                l2 := row(\"M4\", sd = \"up\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
    ],
    statements = [
        align_lines(axis(s1), axis(s2)),
    ],
)
";
    assert!(
        resolved_with(opposite_axes_bare, &facts).is_ok(),
        "opposite-side aligned rails must resolve: {:?}",
        resolved_with(opposite_axes_bare, &facts)
    );

    let opposite_axes = opposite_axes_bare
        .replace(
            "g1 := rail(\"vss\", vss_c),",
            "g1 := rail(\"vss\", v1 := via(vss_c)),",
        )
        .replace(
            "g2 := rail(\"vss\", vss_c),",
            "g2 := rail(\"vss\", v2 := via(vss_c)),",
        );

    // 2. Explicit `above(v1, v2)` on aligned rails is refused directly.
    let bad_above = opposite_axes.replace(
        "align_lines(axis(s1), axis(s2)),",
        "align_lines(axis(s1), axis(s2)),\n        above(v1, v2),",
    );
    let errs = resolved_with(&bad_above, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("`align_lines`")),
        "{errs:?}"
    );

    // 3. Explicit `most_gap(v1, v2, 1000)` on aligned rails is refused as one point.
    let bad_most_gap = opposite_axes.replace(
        "align_lines(axis(s1), axis(s2)),",
        "align_lines(axis(s1), axis(s2)),\n        most_gap(v1, v2, 1000),",
    );
    let errs = resolved_with(&bad_most_gap, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("at one height, so they stand at one point")),
        "{errs:?}"
    );

    // 4. Whole-column port on a column whose only joins are aligned rails (no `to` edges)
    //    and `between_joins(vss_c, g1, g2)` between aligned rails are both refused as zero height.
    let pin_whole = opposite_axes_bare
        .replace(
            "vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),",
            "vss_c := column(\"vss\"),",
        )
        .replace(
            "    statements = [",
            "    interface = interface(ports = [port(\"vss\", vss_c)]),\n    statements = [",
        );
    let errs = resolved_with(&pin_whole, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("has no height: its joins stand at one aligned height")),
        "{errs:?}"
    );
    let pin_between = opposite_axes_bare.replace(
        "    statements = [",
        "    interface = interface(ports = [port(\"vss\", between_joins(vss_c, g1, g2))]),\n    statements = [",
    );
    let errs = resolved_with(&pin_between, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("has no piece between them")),
        "{errs:?}"
    );

    // 5. Same-side aligned rails (the `charge_pump` pattern: `vss_c < g2 < g3`) are
    //    refused directly rather than asking for an impossible `above`.
    let same_side_right = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
            ],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [
                u3 := row(\"M0\", sd = \"down\"),
                g3 := rail(\"vss\", vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2), midline(g3)),
    ],
)
";
    let errs = resolved_with(same_side_right, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("on the same side of `vss_c`")
                && m.contains("taking `g3`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );

    // 6. Same-side aligned rails on the left (`g1 < g2 < vss_c`).
    let same_side_left = "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1), right_end(u1, g1)],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(\"vss\", vss_c),
            ],
        ),
        frame(
            columns = [
                left_end(u2, g2),
                right_end(u2, g2),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2)),
    ],
)
";
    let errs = resolved_with(same_side_left, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("on the same side of `vss_c`")
                && m.contains("taking `g1`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );

    // 7. Column within one rail's ends and also joining another aligned rail is refused.
    let within_and_other = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
                right_end(u1, g1),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(\"vss\", vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
            ],
        ),
    ],
    statements = [
        align_lines(midline(g1), midline(g2)),
    ],
)
";
    let errs = resolved_with(within_and_other, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("lands within `g1`'s ends and also joins `g2`")),
        "{errs:?}"
    );

    // 8. Opposite-side aligned rails where the left rail continues past `vss_c`
    //    (via `to = "right"` or another column to the right) are refused.
    let continues_edge = opposite_axes_bare.replace(
        "g1 := rail(\"vss\", vss_c),",
        "g1 := rail(\"vss\", vss_c, to = \"right\"),",
    );
    let errs = resolved_with(&continues_edge, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`g1` continues past `vss_c` to the right")),
        "{errs:?}"
    );
    let continues_col = opposite_axes_bare
        .replace(
            "vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),",
            "vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),\n                vss_extra := column(\"vss\", to = \"top\"),",
        )
        .replace(
            "g1 := rail(\"vss\", vss_c),",
            "g1 := rail(\"vss\", vss_c, vss_extra),",
        );
    let errs = resolved_with(&continues_col, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`g1` continues past `vss_c` to the right")),
        "{errs:?}"
    );

    // 9. Direct rail join through an aligned strapped rail is refused, while nearer direct
    //    rail + farther m2 strap is accepted.
    let direct_through_strap = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(\"vss\", vss_c)],
        ),
    ],
    straps = [strap(\"vss\", vss_c, g2, layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
";
    let errs = resolved_with(direct_through_strap, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("taking `g3`'s m1 on to `vss_c` would run through `g2`")),
        "{errs:?}"
    );
    let near_direct_far_strap = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(\"vss\", vss_c)],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(\"vss\")],
        ),
    ],
    straps = [strap(\"vss\", vss_c, g3, layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
";
    assert!(
        resolved_with(near_direct_far_strap, &facts).is_ok(),
        "{:?}",
        resolved_with(near_direct_far_strap, &facts)
    );

    // 10. Two same-side straps on the same layer are refused; different layers are accepted.
    let same_side_straps = |layer2: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u3, g3), right_end(u3, g3)],
            rows = [u3 := row(\"M0\", sd = \"down\"), g3 := rail(\"vss\")],
        ),
    ],
    straps = [
        strap(\"vss\", vss_c, g2, layer = \"m2\"),
        strap(\"vss\", vss_c, g3, layer = \"{layer2}\"),
    ],
    statements = [align_lines(midline(g1), midline(g2), midline(g3))],
)
"
        )
    };
    let errs = resolved_with(&same_side_straps("m2"), &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("the strap to `g3` would run through the landing on `g2`")),
        "{errs:?}"
    );
    assert!(
        resolved_with(&same_side_straps("m4"), &facts).is_ok(),
        "{:?}",
        resolved_with(&same_side_straps("m4"), &facts)
    );

    // 11. Inter-frame rail strap (without `layout(align = ...)`) also aligns rails, so
    //     explicit `above` between them on one column is refused; with `layout(align = "top")`
    //     rails are not aligned at their middles and `above` stays accepted.
    let strap_aligned_above = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(\"vss\", v1 := via(vss_c))],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(\"vss\", v2 := via(vss_c))],
        ),
    ],
    straps = [strap(\"vss\", g1, g2, layer = \"m4\")],
    statements = [above(v1, v2)],
)
";
    let errs = resolved_with(strap_aligned_above, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("inter-frame rail straps")),
        "{errs:?}"
    );
    let align_top_above = strap_aligned_above.replace(
        "straps = [strap(\"vss\", g1, g2, layer = \"m4\")],\n",
        "align = \"top\",\n",
    );
    assert!(
        resolved_with(&align_top_above, &facts).is_ok(),
        "{:?}",
        resolved_with(&align_top_above, &facts)
    );

    // 12. Merged aligned-rail station projects its full layer span (m1..m4) onto the
    //     local landing so an adjacent m2 column spanning that height receives a
    //     `Bound::Columns` order on m2 (and `left_of(v1, side_m2, layers = ["m2"])`
    //     recognizes m2 on the merged station's via).
    let merged_m1_m4_order = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                side_m2 := column(\"outn\", layer = \"m2\", to = \"bottom\"),
            ],
            rows = [
                t_top := track(wire(\"outn\", contacts(u1, \"outn\"), side_m2)),
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
            ],
        ),
    ],
    straps = [strap(\"vss\", g1, vss_c, layer = \"m4\")],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let variant = resolved_with(merged_m1_m4_order, &facts)
        .expect("merged m1..m4 station beside m2 column resolves");
    let id_of = |label: &str| {
        variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .map(|i| variant::Id(i as u32))
            .unwrap()
    };
    let (vss_c_id, side_m2_id) = (id_of("vss_c"), id_of("side_m2"));
    assert!(
        variant.bound.iter().any(|b| matches!(
            b,
            variant::Bound::Columns { left, right, layers }
                if *left == vss_c_id && *right == side_m2_id && layers.iter().any(|l| l == "m2")
        )),
        "expected Bound::Columns on m2 between vss_c and side_m2: {:?}",
        variant.bound
    );

    // 13. A bracketed landing on an m2 strap from one aligned rail cannot merge with
    //     another join on an aligned rail (landing exclusivity holds by station height).
    let bracketed_aligned = "layout(
    frames = [
        frame(
            columns = [
                left_end(g1),
                right_end(g1),
                left_end(u1),
                vss_c := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                right_end(u1),
            ],
            rows = [
                u1 := row(\"M3\", sd = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M4\", sd = \"down\"),
                g2 := rail(\"vss\", vss_c),
            ],
        ),
    ],
    straps = [strap(\"vss\", g1, [contacts(u1, \"vss\"), vss_c], layer = \"m2\")],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let errs = resolved_with(bracketed_aligned, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "lands here on a run, in brackets with its contacts or gate straps, and is joined at \
             that height by something else too, which a landing can't be"
        )),
        "{errs:?}"
    );

    // 14. `above` on a merged aligned-rail station uses the merged station's full
    //     layer span regardless of which join's label (`local` vs `direct`) is named.
    let above_merged = |use_local: bool| {
        let (strap_join, rail_join, via_label) = if use_local {
            ("local := via(vss_c)", "vss_c", "local")
        } else {
            ("vss_c", "direct := via(vss_c)", "direct")
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                side_m2 := column(\"outn\", layer = \"m2\", to = \"top\"),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                g1 := rail(\"vss\"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                t_f := track(wire(\"outn\", side := via(side_m2), to = \"right\")),
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\", {rail_join}),
            ],
        ),
    ],
    straps = [strap(\"vss\", g1, {strap_join}, layer = \"m4\")],
    statements = [
        align_lines(midline(g1), midline(g2)),
        above(side, {via_label}, layers = [\"m2\"]),
        left_of(side_m2, vss_c, layers = [\"m2\"]),
    ],
)
"
        )
    };
    assert!(
        resolved_with(&above_merged(false), &facts).is_ok(),
        "above using direct label must allow reversed m2 left_of: {:?}",
        resolved_with(&above_merged(false), &facts)
    );
    assert!(
        resolved_with(&above_merged(true), &facts).is_ok(),
        "above using local label must match direct on the same merged m1..m4 via: {:?}",
        resolved_with(&above_merged(true), &facts)
    );

    // 15. `shield` sees the full metal span (m1..m4, including m3) of a merged
    //     aligned-rail via at its local rail, both when crediting a shield column
    //     and when catching an aggressor column.
    let shield_merged = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                sh_l := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                sig := column(\"outn\", layer = \"m3\"),
                sh_r_mid := column(\"vss\", layer = \"m2\", to = [\"top\", \"bottom\"]),
                sh_r_top := column(\"vss\", layer = \"m3\", to = \"top\"),
                sh_r_bot := column(\"vss\", layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                u1 := row(\"M1\", sd = \"down\"),
                t_top := track(
                    wire(\"outn\", contacts(u1, \"outn\"), sig),
                    wire(\"vss\", sh_l, sh_r_top, layer = \"m4\"),
                ),
                g1 := rail(\"vss\", sh_l, sh_r_mid),
                t_bot := track(
                    wire(\"outn\", sig, to = \"left\"),
                    wire(\"vss\", sh_l, sh_r_bot, layer = \"m4\"),
                ),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row(\"M2\", sd = \"down\"),
                g2 := rail(\"vss\"),
            ],
        ),
    ],
    straps = [strap(\"vss\", sh_r_mid, g2, layer = \"m4\")],
    statements = [
        align_lines(midline(g1), midline(g2)),
        shield(\"outn\", by = \"vss\"),
    ],
)
";
    assert!(
        resolved_with(shield_merged, &facts).is_ok(),
        "shield must credit merged m1..m4 ground via on m3 at g1: {:?}",
        resolved_with(shield_merged, &facts)
    );
    // Without the aligned m4 strap, `sh_r_mid` only spans m1..m2 at `g1` so
    // `shield` must still report missing m3 shield at `g1`.
    let shield_unmerged = shield_merged.replace(
        "straps = [strap(\"vss\", sh_r_mid, g2, layer = \"m4\")],\n    ",
        "",
    );
    let errs = resolved_with(&shield_unmerged, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("nothing of \"vss\" stands at its right on m3 at `g1`")),
        "{errs:?}"
    );

    // 16. Two straps on the same layer from opposite aligned rails that continue
    //     past a shared station (overlapping on one side of `c`/`d`) are refused,
    //     while meeting end-to-end at `d` (or using different layers) is accepted.
    let overlapping_past_station = "layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                c := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
                d := column(\"vss\", layer = \"m3\", to = [\"top\", \"bottom\"]),
            ],
            rows = [u1 := row(\"M1\", sd = \"down\"), g1 := rail(\"vss\")],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [u2 := row(\"M2\", sd = \"down\"), g2 := rail(\"vss\")],
        ),
    ],
    straps = [
        strap(\"vss\", g1, c, d, layer = \"m2\"),
        strap(\"vss\", c, d, g2, layer = \"m2\"),
    ],
    statements = [align_lines(midline(g1), midline(g2))],
)
";
    let errs = resolved_with(overlapping_past_station, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("both straps leave `c` to the right"))
            && errs
                .iter()
                .any(|m| m.contains("both straps leave `d` to the left")),
        "{errs:?}"
    );
    let bracketed_overlapping = overlapping_past_station
        .replace(
            "strap(\"vss\", g1, c, d, layer = \"m2\"),",
            "strap(\"vss\", g1, [c, d], layer = \"m2\"),",
        )
        .replace(
            "strap(\"vss\", c, d, g2, layer = \"m2\"),",
            "strap(\"vss\", [c, d], g2, layer = \"m2\"),",
        );
    let errs = resolved_with(&bracketed_overlapping, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("both straps leave `c` to the right"))
            && errs
                .iter()
                .any(|m| m.contains("both straps leave `d` to the left")),
        "{errs:?}"
    );
    let end_to_end = overlapping_past_station.replace(
        "strap(\"vss\", c, d, g2, layer = \"m2\"),",
        "strap(\"vss\", d, g2, layer = \"m2\"),",
    );
    assert!(
        resolved_with(&end_to_end, &facts).is_ok(),
        "end-to-end straps meeting at `d` without overlap must resolve: {:?}",
        resolved_with(&end_to_end, &facts)
    );
    let different_layers = overlapping_past_station.replace(
        "strap(\"vss\", c, d, g2, layer = \"m2\"),",
        "strap(\"vss\", c, d, g2, layer = \"m4\"),",
    );
    assert!(
        resolved_with(&different_layers, &facts).is_ok(),
        "overlapping straps on different layers must resolve: {:?}",
        resolved_with(&different_layers, &facts)
    );
}
