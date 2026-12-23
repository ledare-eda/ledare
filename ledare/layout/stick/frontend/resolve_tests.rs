// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what a row of cells' statements, `nets = schematic()` and the
//! joins that take their route's net resolve to.

use crate::tests::fixtures::{
    cells_resolved, id, inverter_facts, resolve_text, schema, simple_facts,
};
use crate::*;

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
                comparator := cell(
                    part(\"XC\"),
                    above = [
                        t_vdd := track(
                            w_vdd := wire(
                                net(\"vdd\"),
                                contacts(comparator),
                                layer = \"m1\",
                                to = [\"left\", \"right\"],
                            ),
                        ),
                    ],
                ),
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
            ],
            symmetry = [
                mirror_x(nets = schematic()),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\"))),
        exclude_fill(arrays, why = \"the arrays keep the fill out\"),
    ],
    interface = interface(
        exports = [
            expose(port(\"vdd\"), w_vdd),
            forward(port(\"XC.clk\")),
            forward(port(\"XC.outn\")),
            forward(port(\"XC.outp\")),
            forward(port(\"XC.vss\")),
        ],
    ),
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (id(&variant, "comparator"), id(&variant, "arrays"));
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
        "meet(contact_set(comparator, net(\"topp\")), contact_set(left(arrays), net(\"topp\")))"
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
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
                comparator := cell(part(\"XC\")),
            ],
        ),
    ],
    statements = [
        line_up(contact_set(comparator, net(\"vss\")), contact_set(left(arrays), net(\"vss\"))),
        line_up(contact_set(comparator, net(\"vss\")), contact_set(right(arrays), net(\"vss\"))),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let (comparator, arrays) = (id(&variant, "comparator"), id(&variant, "arrays"));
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
        "line_up(contact_set(comparator, net(\"vss\")), contact_set(left(arrays), net(\"vss\")))"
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
                left_row := cell(part(\"XP\")),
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
                right_row := cell(part(\"XN\")),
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

/// Each `contacts` and `gate` join of the variant's wires, rails and straps:
/// its text, its net and its `cuts`.
fn joined<'a>(
    text: &'a str,
    variant: &'a Variant,
) -> Vec<(&'a str, &'a str, Option<variant::Cuts>)> {
    let said = |range: Span| &text[range.start as usize..range.end as usize];
    let mut found: Vec<(Span, &str, Option<variant::Cuts>)> = Vec::new();
    let contacts = |c: &'a variant::Contacts| (c.range, c.net.as_str(), c.cuts);
    let gate = |g: &'a variant::Gate| (g.range, g.net.as_str(), g.cuts);
    for (id, thing) in (0..).zip(&variant.things) {
        match &thing.def {
            variant::Def::Wire(wire) => {
                for join in wire.joins.iter().flat_map(variant::Item::joins) {
                    match join {
                        variant::Join::Contacts(c) => found.push(contacts(c)),
                        variant::Join::Gate(g) => found.push(gate(g)),
                        variant::Join::Via(_) | variant::Join::End(..) => {}
                    }
                }
            }
            variant::Def::Rail(rail) => {
                for join in &rail.joins {
                    match join {
                        variant::RailJoin::Contacts(c) => found.push(contacts(c)),
                        variant::RailJoin::Gate(g) => found.push(gate(g)),
                        variant::RailJoin::Via(_) => {}
                    }
                }
            }
            variant::Def::Strap(_) => {
                for join in variant
                    .strap_of(variant::Id(id))
                    .joins
                    .iter()
                    .flat_map(variant::Item::joins)
                {
                    match join {
                        variant::StrapJoin::Contacts(c) => found.push(contacts(c)),
                        variant::StrapJoin::Gate(g) => found.push(gate(g)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    found.sort_by_key(|(range, ..)| range.start);
    found
        .into_iter()
        .map(|(range, net, cuts)| (said(range), net, cuts))
        .collect()
}

#[test]
fn a_join_takes_the_net_of_the_route_that_it_is_written_in() {
    let mut facts = simple_facts(
        &["a", "y", "vdd", "vss"],
        &[
            (
                "X1",
                &[("a", "a"), ("y", "mid"), ("vdd", "vdd"), ("vss", "vss")],
            ),
            (
                "X2",
                &[("a", "mid"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")],
            ),
            ("X3", &[("a", "a"), ("vdd", "vdd")]),
        ],
    );
    facts.devices.extend(inverter_facts().devices);
    let diagram = |one: &str, vdd: &str, vss: &str| {
        format!(
            r#"one = {one}

layout(
    interface = interface(
        exports = [expose(port("a"), a_c), expose(port("vdd"), vdd_c), expose(port("vss"), vss_c), expose(port("y"), y_c)],
    ),
    frames = [
        frame(
            columns = [
                left_end(vdd_r, stages, mn, vss_r),
                right_end(vdd_r, stages, mn, vss_r),
                vdd_c := column(net("vdd"), to = "top"),
                vss_c := column(net("vss"), to = "bottom"),
                a_c := column(net("a"), to = "top"),
                y_c := column(net("y"), to = ["top", "bottom"]),
            ],
            rows = [
                vdd_r := rail(net("vdd")),
                stages := cells(
                    "X1 X2",
                    above = [t_vdd := track(wire(net("vdd"), {vdd}, vdd_c, layer = "m4"))],
                    below = [t_vss := track(wire(net("vss"), {vss}, vss_c, layer = "m4"))],
                    when = one,
                ),
                stages := cell(
                    part("X3"),
                    above = [t_x3 := track(wire(net("vdd"), {vdd}, vdd_c, layer = "m4"))],
                    when = not one,
                ),
                t_a := track(wire(net("a"), contacts(stages), gate(mn), a_c, layer = "m4")),
                mn := row("MN", sd = "down"),
                vss_r := rail(net("vss"), contacts(mn), vss_c),
            ],
        ),
    ],
)
"#
        )
    };
    let resolved = |text: &str| -> Vec<(String, String, Option<variant::Cuts>)> {
        let variant = resolve_text(text, &facts).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        joined(text, &variant)
            .into_iter()
            .map(|(said, net, cuts)| (said.to_string(), net.to_string(), cuts))
            .collect()
    };
    let own = |said: &str, net: &str, cuts| (said.to_string(), net.to_string(), cuts);
    let whole = "contacts(stages)";
    let single = "contacts(stages, cuts = \"one\")";
    let rest = [
        own(whole, "a", None),
        own("gate(mn)", "a", None),
        own("contacts(mn)", "vss", None),
    ];

    // The buffer's supplies: exchanging the two joins moves the cuts to the
    // other supply, and nothing else.
    let mut written = vec![
        own(single, "vdd", Some(variant::Cuts::One)),
        own(whole, "vss", None),
    ];
    written.extend(rest.clone());
    assert_eq!(resolved(&diagram("True", single, whole)), written);
    let mut exchanged = vec![
        own(whole, "vdd", None),
        own(single, "vss", Some(variant::Cuts::One)),
    ];
    exchanged.extend(rest.clone());
    assert_eq!(resolved(&diagram("True", whole, single)), exchanged);

    // A pin of the one supply doesn't follow its join to the other.
    let pinned = "contacts(stages, only = [port(\"X1.vdd\")], cuts = \"one\")";
    resolve_text(&diagram("True", pinned, whole), &facts).expect("X1's vdd pin is on vdd");
    let errs = resolve_text(&diagram("True", whole, pinned), &facts)
        .expect_err("X1's vdd pin is not on vss")
        .join("\n");
    assert!(errs.contains("X1.vdd") && errs.contains("vss"), "{errs}");

    // Where a `when` stands another row under the label, the join takes that
    // row's pins of the route's net.
    let mut other = vec![own(single, "vdd", Some(variant::Cuts::One))];
    other.extend(rest.clone());
    assert_eq!(resolved(&diagram("not True", single, whole)), other);

    // A join copied to a row that has nothing on the route's net is refused
    // there.
    let errs = resolve_text(&diagram("True", whole, "gate(mn)"), &facts)
        .expect_err("MN's gate is not on vss")
        .join("\n");
    assert!(errs.contains("`mn` has no gate strap of \"vss\""), "{errs}");
}

#[test]
fn between_joins_selects_the_runs_joins_by_row_and_takes_no_choices() {
    let facts = inverter_facts();
    let diagram = |access: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("a"), {access}),
            expose(port("vdd"), vdd_c),
            expose(port("vss"), vss_c),
            expose(port("y"), y_c),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_c := column(net("a"), to = "top"),
                left_end(vdd_r, mp, mn, vss_r),
                y_c := column(net("y"), to = ["top", "bottom"]),
                right_end(vdd_r, mp, mn, vss_r),
                vdd_c := column(net("vdd"), to = ["top", "bottom"]),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                vdd_r := rail(net("vdd"), contacts(mp), vdd_c),
                mp := row("MP", below = [t_yp := track(wire(net("y"), among(contacts(mp), y_c)))], sd = "up"),
                t_a := track(w_a := wire(net("a"), gate(mp), gate(mn), a_c)),
                mn := row("MN", below = [t_yn := track(wire(net("y"), among(contacts(mn), y_c)))], sd = "down"),
                vss_r := rail(net("vss"), contacts(mn), vss_c),
            ],
        ),
    ],
)
"#
        )
    };
    let text = diagram("between_joins(w_a, a_c, gate(mn))");
    let document = read(&text, &schema()).expect("a gate selected by its row reads");
    assert!(
        print(&document).contains("between_joins(w_a, a_c, gate(mn))"),
        "{}",
        print(&document)
    );
    let variant = resolve_text(&text, &facts).unwrap_or_else(|e| panic!("{e:?}"));
    let interface = variant.interface.as_ref().expect("interface");
    let access = format!("{:?}", interface.ports[0]);
    assert!(
        access.contains("Gate {") && access.contains("net: \"a\""),
        "{access}"
    );

    // The port's name doesn't bind the selection: the run's net does, and it
    // is the port's or refused.
    let wrong = text.replace(
        "expose(port(\"a\"), between_joins",
        "expose(port(\"y\"), between_joins",
    );
    let wrong = wrong.replace("expose(port(\"y\"), y_c)", "expose(port(\"a\"), a_c)");
    let errs = resolve_text(&wrong, &facts)
        .expect_err("w_a is not on y")
        .join("\n");
    assert!(
        errs.contains("`w_a` carries net \"a\", not port \"y\""),
        "{errs}"
    );

    for (selection, said) in [
        ("gate(mn, cuts = \"one\")", "cuts"),
        ("gate(mn, head_cuts = \"one\")", "head_cuts"),
        ("contacts(mn, continues = True)", "continues"),
        ("contacts(mn, cuts = \"one\")", "cuts"),
    ] {
        let errs: Vec<String> = read(
            &diagram(&format!("between_joins(w_a, a_c, {selection})")),
            &schema(),
        )
        .expect_err(selection)
        .into_iter()
        .map(|d| d.message)
        .collect();
        assert!(errs.join("\n").contains(said), "{selection}: {errs:?}");
    }
    for selection in ["gate(mn, \"a\")", "g := gate(mn)"] {
        read(
            &diagram(&format!("between_joins(w_a, a_c, {selection})")),
            &schema(),
        )
        .expect_err(selection);
    }
}
