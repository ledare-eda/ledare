// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of subcells: their own names, formulas and switches, the call tree
//! and its depth, the nets that cross a subcell's cut, its axis, and its
//! derived source.

use crate::tests::fixtures::{file, messages, pair_facts, resolved_with, schema, unset};
use crate::*;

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
                    vss := column(net(\"vss\")),
                    right_end(top),
                ],
                rows = [
                    top := rail(net(\"vss\"), vss),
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
                vss := column(net(\"vss\")),
                right_end(s, top),
            ],
            rows = [
                s := cell(stage()),
                top := rail(net(\"vss\"), vss),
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
                        below = [t := track(w_tail := wire(net(\"tail\"), contacts(wide_row), to = \"left\"))],
                        sd = \"up\",
                        when = wide,
                    ),
                    low := rail(net(\"vss\")),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"tail\"), w_tail, when = wide),
                expose(net(\"vss\"), low),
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
                s := cell(stage()),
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
            "                    r1 := cell({callee}()),\n                    r2 := cell({callee}()),\n"
        ),
        None => {
            "                    r1 := rail(net(\"vss\")),\n                    r2 := rail(net(\"vss\")),\n"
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
                c := cell(s0()),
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
                    vss := column(net(\"vss\")),
                    right_end(top),
                ],
                rows = [
                    top := rail(net(\"vss\"), vss, when = on),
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
                s := cell(stage()),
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
                    low{k} := rail(net(\"vss\")),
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
                        below = [t := track(w_tail := wire(net(\"tail\"), contacts(row_m), to = \"left\"))],
                        sd = \"up\",
                    ),
                    low := rail(net(\"vss\")),
                ],
            ),
{others}        ],
        interface = interface(
            exports = [
                expose(net(\"tail\"), w_tail),
                expose(net(\"vss\"), low),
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
                s := cell(half()),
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
            "                            u := track(w_outp := wire(net(\"outp\"), contacts(row_m), to = \"right\")),\n"
        } else {
            ""
        };
        let outp_port = if outp_pin {
            "                expose(net(\"outp\"), w_outp),\n"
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
                            t := track(w_tail := wire(net(\"tail\"), contacts(row_m), to = \"left\")),
{outp_track}                        ],
                        sd = \"up\",
                    ),
                    low := rail(net(\"vss\")),
                    own := rail(net(\"outn\")),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"tail\"), w_tail),
{outp_port}                expose(net(\"vss\"), low),
                expose(net(\"outn\"), own),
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
                s := cell(half()),
                other := row(\"M1\", sd = \"up\"),
{rows}            ],
        ),
    ],
)
",
            rows = if block_taps.is_empty() {
                String::new()
            } else {
                "                taps := rail(net(\"outp\")),\n".to_string()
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
        refused
            .iter()
            .any(|m| m
                .contains("net \"outp\" in `interface` does not cross this private subcell's cut")),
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
                "                        below = [t := track(w_tail := wire(net(\"tail\"), contacts(row_m), \
                 to = \"left\"))],\n",
                "",
            )
            .replace("                expose(net(\"tail\"), w_tail),\n", "");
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
                    low{k} := rail(net(\"vss\")),
                ],
            ),
"
            )
        })
        .collect();
    let (half_wire_label, half_tail) = if half_tail_port {
        (
            "w_tail := ",
            "                expose(net(\"tail\"), w_tail),\n",
        )
    } else {
        ("", "")
    };
    let whole_interface = if whole_ports.is_empty() {
        String::new()
    } else {
        format!(
            "\n        interface = interface(\n            exports = [\n{whole_ports}            ],\n        ),"
        )
    };
    format!(
        "def whole():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(halves),
                    tail_col := column(net(\"tail\")),
                    right_end(halves),
                ],
                rows = [
                    halves := cell(half()),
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
                        below = [t := track({half_wire_label}wire(net(\"tail\"), contacts(row_m), to = \"left\"))],
                        sd = \"up\",
                    ),
                    low := rail(net(\"vss\")),
                ],
            ),
        ],
        interface = interface(
            exports = [
{half_tail}                expose(net(\"vss\"), low),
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
                wholes := cell(whole()),
            ],
        ),
    ],
)
"
    )
}

/// `whole`'s track that joins `half`'s tail to its column of tail.
const WHOLE_TAIL: &str =
    "                    t := track(wire(net(\"tail\"), among(contacts(halves), tail_col))),\n";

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
        &format!("{WHOLE_TAIL}                    low := rail(net(\"vss\")),\n"),
        "                expose(net(\"vss\"), low),\n",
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
    let low = "                    low := rail(net(\"vss\")),\n";
    let low_port = "                expose(net(\"vss\"), low),\n";
    // `whole` draws metal of tail, its column from edge to edge, its pin
    // as nothing else joins it, which `half` doesn't pin: refused in
    // `half`, naming the metal of `whole`'s that crosses its cut.
    let unpinned = resolved_with(
        &nested(
            false,
            low,
            &format!("{low_port}                expose(net(\"tail\"), tail_col),\n"),
            1,
            "",
        )
        .replace("left_end(halves)", "left_end(halves, low)")
        .replace("right_end(halves)", "right_end(halves, low)")
        .replace(
            "column(net(\"tail\"))",
            "column(net(\"tail\"), to = [\"top\", \"bottom\"])",
        ),
        &facts,
    )
    .unwrap_err();
    assert!(
        unpinned.iter().any(|m| m.contains(
            "crossing net \"tail\" of this private subcell has no active `expose(...)` or \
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
            .replace(
                "                    tail_col := column(net(\"tail\")),\n",
                "",
            ),
        &facts,
    )
    .unwrap_err();
    assert!(
        lone.iter()
            .any(|m| m
                .contains("net \"tail\" in `interface` does not cross this private subcell's cut")),
        "{lone:?}"
    );
    // `whole` pins tail, which nothing outside it joins: refused in
    // `whole`, a level up.
    let pinned = resolved_with(
        &nested(
            true,
            &format!("{WHOLE_TAIL}{low}"),
            &format!(
                "{low_port}                expose(net(\"tail\"), edge_part(tail_col, \"top\")),\n"
            ),
            1,
            "",
        )
        .replace("left_end(halves)", "left_end(halves, low)")
        .replace("right_end(halves)", "right_end(halves, low)")
        .replace(
            "column(net(\"tail\"))",
            "column(net(\"tail\"), to = \"top\")",
        ),
        &facts,
    )
    .unwrap_err();
    assert!(
        pinned
            .iter()
            .any(|m| m
                .contains("net \"tail\" in `interface` does not cross this private subcell's cut")),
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
        "                expose(net(\"vss\"), low1),\n",
        2,
        "\n        statements = [\n            allow_unrelated_conductors([part(\"M1\"), part(\"M2\")], why = \"a group of half's\"),\n        ],",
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
        "                expose(net(\"vss\"), contact_set(halves, net(\"vss\"))),\n",
        1,
        "",
    )
    .replace("cell(half())", "cell(half(), turned = 90)");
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
        "                expose(net(\"vss\"), contact_set(halves, net(\"vss\"))),\n",
        1,
        "",
    )
    .replace("cell(whole())", "cell(whole(), turned = 270)");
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
        &format!("{WHOLE_TAIL}                    low := rail(net(\"vss\")),\n"),
        "                expose(net(\"vss\"), low),\n",
        1,
        "",
    )
    .replace("left_end(halves)", "left_end(halves, low)")
    .replace("right_end(halves)", "right_end(halves, low)")
    .replace("cell(half())", "cell(half(), mirrored = True)");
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
    // `cell(half(), when = half)`, names its formula: the whole file's
    // reader refuses it at the call, and so does the derived source's, which
    // prints the formula at its top, so that the two never disagree.
    let text = nested(true, WHOLE_TAIL, "", 1, "")
        .replace(
            "def whole():\n    return layout(",
            "def whole():\n    half = p().count > 0\n\n    return layout(",
        )
        .replace("cell(half())", "cell(half(), when = half)");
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
    assert!(text.contains("half := cell(half())"), "{text}");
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
                    r := cell({callee}(){turned}),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"vss\"), contact_set(r, net(\"vss\"))),
            ],
        ),
    )


"
        )
    };
    let text = placer("amp", "stage", ", turned = 90")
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
                    low := rail(net(\"vss\")),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"vss\"), low),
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
                amps := cell(amp()),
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
    let upright = resolved_with(&text.replace(", turned = 90", ""), &facts).unwrap();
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
                    low := rail(net(\"vss\")),
                ],
            ),
        ],
        statements = [
            require(d > 0, why = \"d is positive\"),
        ],
        interface = interface(
            exports = [
                expose(net(\"vss\"), low),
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
                s := cell(half()),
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
    assert!(block.contains("s := cell(half()),"), "{block}");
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
