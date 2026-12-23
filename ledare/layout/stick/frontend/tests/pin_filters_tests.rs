// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `only` and `without`: how they read and print, and what they may
//! name.

use crate::tests::fixtures::{cells_facts, cells_resolved, pair_facts, resolved_with, schema};
use crate::*;

#[test]
fn pin_filters_read_sort_print_and_refuse_invalid_syntax() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                c := column(
                    net(\"mid\"),
                    centred_on = contact_set(stages, net(\"mid\"), only = [port(\"X2.a\"), port(\"X1.y\")]),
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
                                net(\"mid\"),
                                [
                                    contacts(stages, without = [port(\"X2.a\"), port(\"X1.y\")]),
                                    contacts(
                                        stages,
                                        only = [port(\"X2.a\"), port(\"X1.y\")],
                                        cuts = \"one\",
                                    ),
                                    c,
                                ],
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
                other := cell(part(\"X3\")),
            ],
        ),
    ],
    statements = [
        left_to_right(c, contact_set(stages, net(\"mid\"), without = [port(\"X2.a\"), port(\"X1.y\")])),
        line_up(
            contact_set(stages, net(\"mid\"), only = [port(\"X2.a\"), port(\"X1.y\")]),
            contact_set(other, net(\"mid\")),
        ),
    ],
)
";
    let doc = read(text, &schema()).expect("valid pin filter syntax reads");
    let printed = print(&doc);
    assert!(
        printed.contains("only = [port(\"X1.y\"), port(\"X2.a\")]"),
        "only pins must print sorted:\n{printed}"
    );
    assert!(
        printed.contains("without = [port(\"X1.y\"), port(\"X2.a\")]"),
        "without pins must print sorted:\n{printed}"
    );
    assert!(
        printed.contains("only = [port(\"X1.y\"), port(\"X2.a\")],\n")
            || printed.contains("only = [port(\"X1.y\"), port(\"X2.a\")], cuts = \"one\""),
        "only must print before cuts:\n{printed}"
    );
    // Round-trip stability: printing the re-read output gives identical text.
    let doc2 = read(&printed, &schema()).expect("printed diagram re-reads");
    assert_eq!(print(&doc2), printed);

    // Syntax refusals on `contacts` and `contact_set`.
    let wrap = |join: &str| {
        format!(
            "layout(frames = [frame(columns = [left_end(s), right_end(s)], rows = [s := cells(\"X1 | X2\"), t := track(wire(net(\"mid\"), {join}))])])"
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
            "contacts(s, only = [port(\"X1.y\")], without = [port(\"X2.a\")])"
        ))
        .iter()
        .any(|m| m.contains("takes at most one of `only`, `without` and `key`"))
    );
    // Empty list.
    assert!(
        read_err(&wrap("contacts(s, only = [])"))
            .iter()
            .any(|m| m.contains("lists nothing"))
    );
    assert!(
        read_err(&wrap("contacts(s, without = [])"))
            .iter()
            .any(|m| m.contains("lists nothing"))
    );
    // Non-list.
    assert!(
        read_err(&wrap("contacts(s, only = port(\"X1.y\"))"))
            .iter()
            .any(|m| m.contains("is a list of ports"))
    );
    // No name of an instance's port (a path, two dots), and none of a dot (a
    // part's, a group, empty), which would be the block's own port.
    for (bad, why) in [
        ("A/X1.y", "names no port of a part"),
        ("X1.y.0", "names no port of a part"),
        ("X1", "is a port of the block"),
        ("X1+X2", "is a port of the block"),
        ("", "is a port of the block"),
    ] {
        let errs = read_err(&wrap(&format!("contacts(s, only = [port(\"{bad}\")])")));
        assert!(
            errs.iter()
                .any(|m| m.contains(&format!("`port(\"{bad}\")` {why}"))),
            "{bad}: {errs:?}"
        );
    }
    // A string, and a reference of another kind.
    for (given, why) in [
        (
            "\"X1.y\"",
            "takes a port of a part or a terminal, not a string: write `port(\"X1.y\")` or \
             `term(\"X1.y\")`",
        ),
        (
            "net(\"mid\")",
            "takes a port of a part or a terminal, and `net(\"mid\")` is a net",
        ),
    ] {
        let errs = read_err(&wrap(&format!("contacts(s, only = [{given}])")));
        assert!(errs.iter().any(|m| m.contains(why)), "{given}: {errs:?}");
    }
    // Duplicate pin.
    assert!(
        read_err(&wrap(
            "contacts(s, only = [port(\"X1.y\"), port(\"X1.y\")])"
        ))
        .iter()
        .any(|m| m.contains("twice"))
    );
    // Wrapping inside `inner`/`outer` on `contacts` and `contact_set`.
    assert!(
        read_err(&wrap("inner(contacts(left(s), only = [port(\"X1.y\")]))"))
            .iter()
            .any(|m| m.contains("can't wrap `contacts` with `only`"))
    );
    let over_wrap = "layout(frames = [frame(columns = [left_end(s), c := column(net(\"mid\"), centred_on = outer(contact_set(left(s), net(\"mid\"), without = [port(\"X1.y\")]))), right_end(s)], rows = [s := cells(\"X1 | X2\")])])";
    assert!(
        read_err(over_wrap)
            .iter()
            .any(|m| m.contains("can't wrap `contact_set` with `without`"))
    );
    // On a rail's `contacts`.
    let rail_filter = "layout(frames = [frame(columns = [left_end(r, g), right_end(r, g)], rows = [r := row(\"M1\", sd = \"down\"), g := rail(net(\"vss\"), contacts(r, only = [term(\"M1.s\")]))])])";
    assert!(
        read_err(rail_filter)
            .iter()
            .any(|m| m.contains("on a rail's `contacts`"))
    );
    // On `gate(...)`.
    let gate_filter = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := row(\"M1\", sd = \"down\"), t := track(wire(net(\"g\"), gate(r, only = [term(\"M1.g\")])))])])";
    assert!(read_err(gate_filter).iter().any(|m| m.contains("`only`")));
}

#[test]
fn pin_filters_check_devices_terminals_disjointness_over_meet_and_passives() {
    // 1. Valid split joins, subset wire, `no_end_pads`, `centred_on`, disjoint meets,
    //    `line_up`, and mirrored row with filtered `cuts = "one"` (deferred to
    //    lowering).
    let valid_cells = "layout(
    frames = [
        frame(
            columns = [
                left_end(row_a, row_b),
                c_a := column(net(\"farp\"), centred_on = contact_set(row_a, net(\"farp\"), only = [port(\"XA.p\")]), layer = \"m4\"),
                right_end(row_a, row_b),
            ],
            rows = [
                row_a := cells(
                    \"XA XI\",
                    above = [
                        t_p := track(
                            wire(
                                net(\"farp\"),
                                [contacts(row_a, without = [port(\"XI.p\")]), c_a],
                                j_xi := contacts(row_a, only = [port(\"XI.p\")], cuts = \"one\"),
                                layer = \"m3\",
                            ),
                        ),
                        t_n := track(
                            wire(
                                net(\"farn\"),
                                j_xa_n := contacts(row_a, only = [port(\"XA.n\")]),
                                layer = \"m3\",
                            ),
                        ),
                    ],
                ),
                row_b := cells(
                    \"XP | XN\",
                    mirrored = [part(\"XP\")],
                    above = [
                        t_vss := track(
                            wire(
                                net(\"vss\"),
                                contacts(left(row_b), only = [port(\"XP.vss\")], cuts = \"one\"),
                                j_xn := contacts(right(row_b), only = [port(\"XN.vss\")], cuts = \"one\"),
                                layer = \"m3\",
                            ),
                        ),
                    ],
                ),
            ],
            symmetry = [
                mirror_x(nets = {net(\"topp\"): net(\"topn\")}, within = [t_vss, row_b]),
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
                top := cell(part(\"XB\")),
                mid := cells(\"XA XI\"),
                bot := cell(part(\"XD\")),
            ],
        ),
    ],
    statements = [
        exact_gap(top, mid, 0),
        exact_gap(mid, bot, 0),
        meet(contact_set(top, net(\"farp\")), contact_set(mid, net(\"farp\"), only = [port(\"XA.p\")])),
        meet(contact_set(mid, net(\"farp\"), only = [port(\"XI.p\")]), contact_set(bot, net(\"farp\"))),
    ],
)
";
    assert!(
        resolved_with(disjoint_meets, &meet_facts).is_ok(),
        "disjoint filtered meets must pass: {:?}",
        resolved_with(disjoint_meets, &meet_facts)
    );

    let overlap_meets = disjoint_meets.replace(
        "only = [port(\"XI.p\")]",
        "only = [port(\"XA.p\"), port(\"XI.p\")]",
    );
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
        meet(contact_set(top, net(\"farp\")), contact_set(left(bot), net(\"farp\"))),
        meet(contact_set(left(top), net(\"farp\")), contact_set(right(bot), net(\"farp\"))),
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
    let bad_device = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA | XI\", above = [t := track(wire(net(\"farp\"), contacts(left(r), only = [port(\"XI.p\")])))])])])";
    let errs = cells_resolved(bad_device).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("not in the left half of `r` (it stands in the other half)")),
        "expected other-half hint: {errs:?}"
    );

    let bad_port = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(net(\"farp\"), contacts(r, only = [port(\"XA.nope\")])))])])])";
    assert!(
        cells_resolved(bad_port)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("has no port \"nope\""))
    );

    // An instance has ports, and no terminals.
    let mistaken = bad_port.replace("port(\"XA.nope\")", "term(\"XA.p\")");
    let errs = cells_resolved(&mistaken).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains(
            "`term(\"XA.p\")`: XA is a block, whose connections are ports: write `port(\"XA.p\")`"
        )),
        "{errs:?}"
    );

    let wrong_net = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(net(\"farp\"), contacts(r, only = [port(\"XA.n\")])))])])])";
    assert!(
        cells_resolved(wrong_net)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("whose net is \"farn\", not \"farp\""))
    );

    let without_all = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(net(\"farp\"), contacts(r, without = [port(\"XA.p\"), port(\"XI.p\")])))])])])";
    assert!(
        cells_resolved(without_all)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("`without` leaves `r` with no pins of \"farp\""))
    );

    // Overlapping joins on one wire and on one strap.
    let wire_dup = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(net(\"farp\"), contacts(r), contacts(r, only = [port(\"XA.p\")])))])])])";
    assert!(
        cells_resolved(wire_dup)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("joins `r`'s pin \"XA.p\" of \"farp\" twice"))
    );

    let strap_dup = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA XI\")], straps = [strap(net(\"farp\"), contacts(r, only = [port(\"XA.p\"), port(\"XI.p\")]), contacts(r, only = [port(\"XI.p\")]), layer = \"m3\")])])";
    assert!(
        cells_resolved(strap_dup)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("this strap joins `r`'s pin \"XI.p\" of \"farp\" twice"))
    );

    // Mixing `inner`/`outer` with `only`/`without` on the same set.
    let mixed_parts = "layout(frames = [frame(columns = [left_end(r), right_end(r)], rows = [r := cells(\"XA | XI\", above = [t := track(wire(net(\"farp\"), inner(contacts(left(r))), contacts(left(r), only = [port(\"XA.p\")])))])])])";
    assert!(
        cells_resolved(mixed_parts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("mixes `inner`/`outer` and `only`/`without`"))
    );

    // `centred_on` naming a pin not taken by brackets.
    let over_missing = "layout(frames = [frame(columns = [left_end(r), c := column(net(\"farp\"), centred_on = contact_set(r, net(\"farp\")), layer = \"m4\"), right_end(r)], rows = [r := cells(\"XA XI\", above = [t := track(wire(net(\"farp\"), [contacts(r, only = [port(\"XA.p\")]), c], layer = \"m3\"))])])])";
    assert!(
        cells_resolved(over_missing)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("names pin \"XI.p\"") && m.contains("brackets with it don't take"))
    );

    // Refused on transistor row (`Def::Row`) and on subcell row (`cell(sub())`).
    let mos_filter = "layout(frames = [frame(columns = [left_end(pair), right_end(pair)], rows = [t := track(wire(net(\"outn\"), contacts(pair, only = [term(\"M1.d\")]))), pair := row(\"M1 | M2\", sd = \"up\")])])";
    assert!(
        resolved_with(mos_filter, &pair_facts())
            .unwrap_err()
            .iter()
            .any(|m| m.contains("not a row of transistors"))
    );

    let subcell_filter = "def sub():
    return layout(frames = [frame(columns = [left_end(pair), right_end(pair)], rows = [t := track(w := wire(net(\"outn\"), contacts(pair), to = \"left\")), pair := row(\"M1 | M2\", sd = \"up\")])], interface = interface(exports = [expose(net(\"outn\"), edge_part(w, \"left\"))]))

layout(frames = [frame(columns = [left_end(s), right_end(s)], rows = [s := cell(sub(), above = [t := track(wire(net(\"outn\"), contacts(s, only = [port(\"sub.outn\")]), layer = \"m3\"))])])])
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

    let valid_resistors = "layout(frames = [frame(columns = [left_end(rs, body), right_end(rs, body)], rows = [rs := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\")], straps = [strap(net(\"outn\"), contacts(rs, without = [term(\"R2.a\")]), contacts(rs, only = [term(\"R2.a\")], cuts = \"one\"), layer = \"m2\")])])";
    assert!(
        resolved_with(valid_resistors, &passive_facts).is_ok(),
        "valid resistor filter failed: {:?}",
        resolved_with(valid_resistors, &passive_facts)
    );

    let bad_res_body = "layout(frames = [frame(columns = [left_end(rs, body), right_end(rs, body)], rows = [rs := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\")], straps = [strap(net(\"vss\"), contacts(rs, only = [term(\"R1.body\")]), layer = \"m2\")])])";
    assert!(
        resolved_with(bad_res_body, &passive_facts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("is the resistor's body"))
    );

    let bad_diode_body = "layout(frames = [frame(columns = [left_end(ds, body), right_end(ds, body)], rows = [ds := diodes(\"D1\", body := rail(net(\"vss\")))], straps = [strap(net(\"vss\"), contacts(ds, only = [term(\"D1.a\")]), layer = \"m2\")])])";
    assert!(
        resolved_with(bad_diode_body, &passive_facts)
            .unwrap_err()
            .iter()
            .any(|m| m.contains("has no contact of \"vss\"") || m.contains("is the diode's body"))
    );

    // Opposite halves of `capacitor_units` with the same device name `C1` are disjoint!
    let valid_units_halves = "layout(frames = [frame(columns = [left_end(cu), right_end(cu)], rows = [cu := capacitor_units(\"C1 C2 | C2 C1\", legs = \"down\")], straps = [strap(net(\"outn\"), contacts(left(cu), only = [term(\"C1.a\")]), contacts(right(cu), only = [term(\"C1.a\")]), layer = \"m4\")])])";
    assert!(
        resolved_with(valid_units_halves, &passive_facts).is_ok(),
        "opposite halves with same cap unit name must be disjoint: {:?}",
        resolved_with(valid_units_halves, &passive_facts)
    );
}
