// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of rows of resistors and capacitors: their taps and contacts, their
//! images under a mirror, and their exclusion from the fill.

use crate::tests::fixtures::{
    capped_facts, cells_facts, id, resolved_with, schema, schematic, unset,
};
use crate::*;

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
                top := rail(net(\"vss\")),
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
                    mirrored = [part(\"XP\")],
                    above = [
                        t_top := track(wire(net(\"vss\"), contacts(left(arrays)))),
                        t_low := track(wire(net(\"vss\"), contacts(right(arrays)))),
                    ],
                ),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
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
                id(&resolved, "arrays"),
                id(&resolved, "chain"),
                id(&resolved, "cap"),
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
            "chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),",
            "r1 := resistors(\"R1\", body1 := rail(net(\"vss\")), tap = \"down\"),\n                r2 := resistors(\"R2\", body2 := rail(net(\"vss\")), tap = \"down\"),",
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\"))),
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
        "resistors(\"R1\", b1 := rail(net(\"vss\")))",
        "resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"left\")",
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
                mid := rail(net(\"vss\")),
                r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"up\", turned = [part(\"R2\")]),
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"up\"),
                mid := rail(net(\"vss\")),
                r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"down\", turned = [part(\"R2\")]),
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
                mid := rail(net(\"vss\")),
                r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"down\"),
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
            rows = [r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\")],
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
                r1 := resistors(\"R1 | R2\", b1 := rail(net(\"vss\")), tap = \"down\"),
                r2 := resistors(\"R3 R4\", b2 := rail(net(\"vss\")), tap = \"up\"),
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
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
                    r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
                    row_m := row(
                        \"M1 | M2\",
                        below = [t := track(wire(net(\"tail\"), contacts(row_m)))],
                        sd = \"up\",
                    ),
                    r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"up\", turned = [part(\"R2\")]),
                ],
                symmetry = [mirror_y(nets = schematic())],
            ),
        ],
    )


layout(
    frames = [
        frame(
            columns = [left_end(s), right_end(s)],
            rows = [s := cell(half())],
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
                xl := column(net(\"vss\"), to = \"bottom\"),
                left_end(r, b),
                right_end(r, b),
                xr := column(net(\"vss\"), to = \"bottom\"),
            ],
            rows = [
                r := resistors(\"R1 | R2\", b := rail(net(\"vss\"), via(xl, cuts = \"one\"), via(xr, cuts = \"two_x\")), tap = \"down\"),
            ],
            straps = [
                s_outn := strap(net(\"outn\"), contacts(r)),
                s_outp := strap(net(\"outp\"), contacts(r)),
                s_com := strap(net(\"com\"), contacts(r)),
            ],
            symmetry = [
                mirror_x(nets = {net(\"outn\"): net(\"outp\")}, columns = {xl: xr}, within = [r, r]),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"outn\"), s_outn),
            expose(port(\"outp\"), s_outp),
            expose(port(\"com\"), s_com),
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
        "mirror_x(nets = {net(\"outn\"): net(\"outp\")}, columns = {xl: xr}, within = [r, r]),",
        "half_turn(nets = {net(\"outn\"): net(\"outp\")}, columns = {xl: xr}, about = [contact_set(r, net(\"outn\")), contact_set(r, net(\"outp\"))], within = [r, r]),",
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
                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"up\"),
                mid := rail(net(\"vss\")),
                r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"down\"),
            ],
            symmetry = [half_turn(nets = {net(\"outn\"): net(\"outp\")}, within = [r1, r2])],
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
                xl := column(net(\"vss\"), to = \"bottom\"),
                left_end(d, b),
                right_end(d, b),
                xr := column(net(\"vss\"), to = \"bottom\"),
            ],
            rows = [
                d := diodes(\"D1\", b := rail(net(\"vss\"), via(xl, cuts = \"one\"), via(xr, cuts = \"two_x\"))),
            ],
            straps = [
                s_com := strap(net(\"com\"), contacts(d)),
            ],
            symmetry = [
                mirror_x(nets = {}, columns = {xl: xr}, within = [d, d]),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"com\"), s_com),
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
