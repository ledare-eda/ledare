// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rule's second pass (reach.rs;
//! proposals/done/shared_via_any_offset.md, step 5 and the follow-up): two
//! rows' gate straps, or contacts, past what two vias need and under the
//! hand-off, the escapes' metal's space more, which two vias can stand on,
//! joined on one via, on the small diagrams of reach_tests.rs, on
//! gf180mcuD, whose hand-off under a wire on m2 is 750 nm with neither join
//! marked, 840 nm with one and 960 nm with both: the grid points on each
//! side of it; the two passes; the run's stops, held across as with a via
//! each; the stops alone choosing the join that keeps the via, whatever
//! marks, `cuts` or statements name; a pair of a wire or a column that
//! exports a pin, and of a wire of the two joins alone, taken as any other;
//! and a pair that another net's escape crosses, which keeps a via each,
//! beside what the expansion makes past the hand-off. The lowering cases
//! draw them on real rows (draw/lowering_cases' reaching_margin_tests.rs).

use expansion_rust_proto::ledare::stick::Expanded;
use placed_rust_proto::ledare::rows::Rows;
use statements_rust_proto::ledare::statement;

use super::super::tests::{closed, expanded_on_edited_rows};
use super::{
    COLUMN, LOWER, LOWER_D, TAIL_COLUMN, UPPER, UPPER_D, assert_reaches, copies, drains, graph,
    landings, layout, moved, tail_track, track, turns,
};

/// `rows` with each of the contacts that `at` names moved ([`moved`]), and
/// those that `marked` names drawn as a matched device's metal.
fn moved_marked(rows: &mut Rows, at: &[(&str, i64)], marked: &[&str]) {
    moved(rows, at);
    for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
        if marked.contains(&c.name.as_str()) {
            c.matched = true;
        }
    }
}

/// `text` expanded with the contacts that `at` names moved and those that
/// `marked` names marked ([`moved_marked`]).
fn expanded_marked(
    text: &str,
    at: &[(&str, i64)],
    marked: &[&str],
) -> Result<Expanded, Vec<String>> {
    expanded_on_edited_rows(text, |rows| moved_marked(rows, at, marked))
        .map(|(expanded, _)| expanded)
}

/// That `expanded` takes a via each for `upper` and `lower` on the wire
/// `wire`, as today: no turn, each its own via, and the pair recorded
/// (`Expanded.apart`) where `recorded`.
fn assert_a_via_each(expanded: &Expanded, wire: &str, upper: &str, lower: &str, recorded: bool) {
    closed(expanded);
    assert!(
        turns(graph(expanded)).is_empty(),
        "{:?}",
        turns(graph(expanded))
    );
    let accessed: Vec<(String, String)> = landings(graph(expanded))
        .into_iter()
        .filter(|(pin, _)| pin == upper || pin == lower)
        .collect();
    let mut own = vec![
        (lower.to_string(), format!("{wire}/{lower}.via")),
        (upper.to_string(), format!("{wire}/{upper}.via")),
    ];
    own.sort();
    assert_eq!(accessed, own);
    assert_eq!(
        expanded.apart.len(),
        usize::from(recorded),
        "{:?}",
        expanded.apart
    );
}

/// The latch's wire of "bias", the column before both straps.
const LATCH: &str = "wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"))";

#[test]
fn pairs_reach_under_the_hand_off_and_take_a_via_each_from_it_on() {
    // The upper strap at 0 and the lower one `apart` right of it on the
    // latch's wire: the lower one, the wire's last stop, reaches the upper
    // one's via. Under what two vias need the first pass takes the pair, from
    // it to the last grid point under the hand-off the second, and from the
    // hand-off on they take a via each, recorded, as today: neither marked,
    // the reaching strap alone, and both.
    let text = layout(COLUMN, &track(LATCH));
    for (marked, figure, hand_off) in [
        (&[][..], 520, 750),
        (&[LOWER][..], 610, 840),
        (&[UPPER, LOWER][..], 730, 960),
    ] {
        let at = |apart: i64| expanded_marked(&text, &[(UPPER, 0), (LOWER, apart)], marked);
        for apart in [figure - 5, figure, hand_off - 5] {
            let found = at(apart).unwrap_or_else(|e| panic!("{marked:?} {apart}: {e:?}"));
            assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
        }
        for apart in [hand_off, hand_off + 5] {
            let found = at(apart).unwrap_or_else(|e| panic!("{marked:?} {apart}: {e:?}"));
            assert_a_via_each(&found, "t_bias.bias", UPPER, LOWER, true);
        }
    }
}

#[test]
fn the_stops_alone_choose_the_join_that_keeps_the_via_in_the_margin() {
    // The upper strap alone a matched device's metal: the lower one, the
    // wire's last stop, reaches the upper one's via in both passes, as the
    // stops say, and the kept via takes the matched enclosure where either
    // join is marked (the lowering's). From the hand-off, a via each. The
    // lower one alone marked: the same.
    let text = layout(COLUMN, &track(LATCH));
    for marked in [UPPER, LOWER] {
        let at = |apart: i64| {
            expanded_marked(&text, &[(UPPER, 0), (LOWER, apart)], &[marked])
                .unwrap_or_else(|e| panic!("{marked} {apart}: {e:?}"))
        };
        for apart in [605, 610, 835] {
            assert_reaches(&at(apart), "t_bias.bias", UPPER, LOWER, true, false);
        }
        assert_a_via_each(&at(840), "t_bias.bias", UPPER, LOWER, true);
    }
    // The upper one's mark and the lower one's `cuts`, which asked for both
    // joins before: the stops choose, and the kept via takes the `cuts`.
    let text = layout(
        COLUMN,
        &track("wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\", cuts = \"two_y\"))"),
    );
    let found = expanded_marked(&text, &[(UPPER, 0), (LOWER, 700)], &[UPPER]).unwrap();
    assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
    assert_eq!(
        two_cut_vias(&found),
        [vec!["t_bias.bias/upper.bias.gate.0.via".to_string()]]
    );
}

#[test]
fn contacts_reach_under_the_hand_off_by_each_marking() {
    // Two rows' drains, which no intent excepts, by each marking of their
    // metal, which these rows don't set and the test does: as gate straps.
    let text = drains(TAIL_COLUMN, &tail_track(super::DRAINS));
    for (marked, hand_off) in [
        (&[][..], 750),
        (&[LOWER_D][..], 840),
        (&[UPPER_D, LOWER_D][..], 960),
    ] {
        let at = |apart: i64| expanded_marked(&text, &[(UPPER_D, 0), (LOWER_D, apart)], marked);
        let found = at(hand_off - 5).unwrap();
        assert_reaches(&found, "t_tail.tail", UPPER_D, LOWER_D, true, false);
        let found = at(hand_off).unwrap();
        assert_a_via_each(&found, "t_tail.tail", UPPER_D, LOWER_D, true);
    }
    // The upper drain alone marked: the lower one, the wire's last stop,
    // reaches its via, a matched device's, under the hand-off.
    let at =
        |apart: i64| expanded_marked(&text, &[(UPPER_D, 0), (LOWER_D, apart)], &[UPPER_D]).unwrap();
    assert_reaches(&at(835), "t_tail.tail", UPPER_D, LOWER_D, true, false);
    assert_a_via_each(&at(840), "t_tail.tail", UPPER_D, LOWER_D, true);
}

#[test]
fn the_second_pass_keeps_the_first_passs_reach_beside_a_farther_join_in_the_margin() {
    // Two straps of the row above, the lower strap 300 nm from the nearer,
    // under what two vias need, and 600 nm from the farther, under the
    // hand-off. The first pass takes the nearer pair, which keeps the upper
    // strap's via, neither the wire's end; the second finds no candidate of
    // the farther, whose via is its own, and nothing records it. One pass
    // with the hand-off would give the lower strap two candidates and keep
    // both pairs on today's rule, a refusal.
    let text = layout(COLUMN, &track(LATCH));
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, 1000), ("upper", 1, 1900), ("lower", 0, 1300)],
        );
    })
    .unwrap();
    assert_reaches(
        &found,
        "t_bias.bias",
        "upper.bias.gate.0",
        "lower.bias.gate.0",
        true,
        false,
    );
    assert_eq!(
        landings(graph(&found)),
        [
            (
                "upper.bias.gate.0".into(),
                "t_bias.bias/upper.bias.gate.0.via".into()
            ),
            (
                "upper.bias.gate.1".into(),
                "t_bias.bias/upper.bias.gate.1.via".into()
            ),
        ]
    );
    // Both upper straps in the margin, 600 and 700 nm from the lower one:
    // the second pass gives it two candidates, and each pair keeps a via
    // each, recorded, as today.
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        copies(
            rows,
            &[("upper", 0, 700), ("upper", 1, 2000), ("lower", 0, 1300)],
        );
    })
    .unwrap();
    closed(&found);
    assert!(turns(graph(&found)).is_empty());
    assert_eq!(landings(graph(&found)).len(), 3);
    assert_eq!(found.apart.len(), 2, "{:?}", found.apart);
}

#[test]
fn a_wire_of_the_two_joins_alone_reaches_in_the_margin() {
    // A wire of the two joins alone, 600 nm apart: the lower strap reaches
    // the upper one's via, as both are the wire's ends, and the run, from
    // the kept via to the stop over the lower strap, ends past it at a
    // tail, plain, with its pin and with its width, nothing recorded; its
    // `pin = True` exports the whole run.
    let wire = "wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\")";
    for (options, statements) in [("", ""), (", pin = True", ""), ("", "width")] {
        let mut text = layout("", &track(&format!("{wire}{options})")));
        if statements == "width" {
            text = text.replace(
                "    ],\n)\n",
                "    ],\n    statements = [\n        width([\"bias\"], 400),\n    ],\n)\n",
            );
        }
        let found = expanded_marked(&text, &[(UPPER, 0), (LOWER, 600)], &[])
            .unwrap_or_else(|e| panic!("{options}{statements}: {e:?}"));
        assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
        let tail = format!("t_bias.bias/{LOWER}.tail");
        assert!(
            graph(&found).segments.iter().any(|s| s.end == tail),
            "{options}{statements}: the tail"
        );
        if !options.is_empty() {
            let exports: Vec<(&str, bool)> = graph(&found)
                .exports
                .iter()
                .map(|e| (e.segment.as_str(), e.run))
                .collect();
            assert_eq!(
                exports,
                [("t_bias.bias/upper.bias.gate.0-lower.bias.gate.0", true)],
                "the whole run"
            );
        }
    }
}

#[test]
fn a_pair_in_the_margin_is_taken_whatever_its_wire_or_its_columns_export() {
    // The second and third findings, as the user decided on 2026-12-07: a
    // pin at an edge, `pin = True`, `pin = [a, b]`, and a column's pin, to
    // the top or to the bottom edge, leave the pair taken by the same
    // conditions as any other. The expansion holds the run's stops across;
    // the lowering chooses the run's height, and the pins stand where it
    // puts them. Each form, either strap on the right: one turn, nothing
    // recorded, as in the band.
    let columns = format!("{COLUMN}                d := column(\"bias\", to = \"top\"),\n");
    let bottom = "                c := column(\"bias\", to = \"bottom\", pin = \"bottom\"),\n";
    let forms: [(&str, &str); 6] = [
        (
            "",
            "wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\"), to = [\"left\"], pin = \
             \"left\")",
        ),
        (
            "",
            "wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\"), to = [\"right\"], pin = \
             \"right\")",
        ),
        (
            COLUMN,
            "wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"), pin = True)",
        ),
        (
            columns.as_str(),
            "wire(\"bias\", c, gate(upper, \"bias\"), gate(lower, \"bias\"), d, pin = [c, d])",
        ),
        (COLUMN, LATCH),
        (bottom, LATCH),
    ];
    for (columns, wire) in forms {
        let text = layout(columns, &track(wire));
        for (upper, lower) in [(0, 600), (600, 0)] {
            let found = expanded_marked(&text, &[(UPPER, upper), (LOWER, lower)], &[])
                .unwrap_or_else(|e| panic!("{columns}{wire} {upper} {lower}: {e:?}"));
            closed(&found);
            assert_eq!(
                turns(graph(&found)).len(),
                1,
                "{columns}{wire} {upper} {lower}"
            );
            assert!(found.apart.is_empty(), "{:?}", found.apart);
        }
    }
}

#[test]
fn a_pair_keeps_its_wires_stops_across() {
    // The run keeps its stops: the reaching strap's a junction on m2 in place
    // of its via, which a distance of 0 holds at its turn's place across, so
    // that the run's pieces are those that it has with a via each, between
    // the same nodes but that one, with no order of the turn's; and as the
    // reaching strap is the wire's last stop, a piece past it to a tail,
    // away from the kept via. The lowering chooses the run's height, as any
    // wire's, and the tail's length, a grid step at least.
    let text = layout(COLUMN, &track(LATCH));
    let pieces = |found: &Expanded| -> Vec<(String, String, String)> {
        graph(found)
            .segments
            .iter()
            .filter(|s| s.layer == "m2" && s.name.starts_with("t_bias.bias/"))
            .map(|s| (s.name.clone(), s.start.clone(), s.end.clone()))
            .collect()
    };
    for apart in [300, 600] {
        let found = expanded_marked(&text, &[(UPPER, 0), (LOWER, apart)], &[]).unwrap();
        assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
        let stop = format!("t_bias.bias/{LOWER}.stop");
        let turn = format!("t_bias.bias/{LOWER}.turn");
        let tail = format!("t_bias.bias/{LOWER}.tail");
        let kept = format!("t_bias.bias/{UPPER}.via");
        assert_eq!(
            pieces(&found),
            [
                (
                    format!("t_bias.bias/c-{UPPER}"),
                    "c@t_bias".to_string(),
                    kept.clone()
                ),
                (format!("t_bias.bias/{UPPER}-{LOWER}"), kept, stop.clone()),
                (
                    format!("t_bias.bias/{LOWER}-{LOWER}.tail"),
                    stop.clone(),
                    tail
                ),
            ],
            "{apart}"
        );
        let held: Vec<(&str, &str, i64)> = graph(&found)
            .distances
            .iter()
            .map(|d| (d.first.as_str(), d.second.as_str(), d.most))
            .collect();
        assert_eq!(held, [(stop.as_str(), turn.as_str(), 0)], "{apart}");
        assert!(
            graph(&found)
                .orders
                .iter()
                .all(|o| !o.items.contains(&turn)),
            "{:?}",
            graph(&found).orders
        );
        // Past the hand-off, a via each: the same pieces between the same
        // nodes but the lower strap's via in its junction's place, and no
        // tail.
        let before = expanded_marked(&text, &[(UPPER, 0), (LOWER, 2000)], &[]).unwrap();
        assert_a_via_each(&before, "t_bias.bias", UPPER, LOWER, true);
        let via = format!("t_bias.bias/{LOWER}.via");
        let renamed: Vec<(String, String, String)> = pieces(&found)
            .into_iter()
            .take(2)
            .map(|(name, start, end)| {
                let swap = |n: String| if n == stop { via.clone() } else { n };
                (name, swap(start), swap(end))
            })
            .collect();
        assert_eq!(renamed, pieces(&before), "{apart}");
    }
}

/// The vias that `expanded`'s statements of no end pads name.
fn released(expanded: &Expanded) -> Vec<Vec<String>> {
    expanded
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(statement::Kind::NoEndPads(r)) => Some(r.at.clone()),
            _ => None,
        })
        .collect()
}

/// The vias that `expanded`'s statements of two cuts name.
fn two_cut_vias(expanded: &Expanded) -> Vec<Vec<String>> {
    super::two_cuts(expanded)
        .into_iter()
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn a_statement_or_cuts_that_name_either_join_name_the_shared_via() {
    // A `no_end_pads` whose `at` names either join by its label, and either
    // join's `cuts`, choose nothing: the stops choose, the lower strap, the
    // wire's last stop, reaching the upper one's via, in the band and in the
    // margin, and the statement names the shared via, and the `cuts` are its
    // own, as of an aligned via.
    let labelled = |upper: &str, lower: &str, statements: &[&[&str]]| {
        let named: Vec<&str> = statements.iter().flat_map(|s| s.iter().copied()).collect();
        let label = |name: &str| {
            if named.contains(&name) {
                format!("{name} := ")
            } else {
                String::new()
            }
        };
        let mut text = layout(
            COLUMN,
            &track(&format!(
                "wire(\"bias\", c, {}gate(upper, \"bias\"{upper}), {}gate(lower, \"bias\"{lower}))",
                label("u_g"),
                label("l_g")
            )),
        );
        if !statements.is_empty() {
            let written: Vec<String> = statements
                .iter()
                .map(|at| {
                    format!(
                        "        no_end_pads(layers = [\"m1\"], at = [{}], why = \"a test\"),\n",
                        at.join(", ")
                    )
                })
                .collect();
            text = text.replace(
                "    ],\n)\n",
                &format!(
                    "    ],\n    statements = [\n{}    ],\n)\n",
                    written.concat()
                ),
            );
        }
        text
    };
    let kept = "t_bias.bias/upper.bias.gate.0.via".to_string();
    let at = |text: &str, apart: i64| {
        expanded_marked(text, &[(UPPER, 0), (LOWER, apart)], &[])
            .unwrap_or_else(|e| panic!("{apart}: {e:?}"))
    };
    for apart in [300, 600] {
        for (named, released_vias) in [
            (&[&["u_g"][..]][..], vec![vec![kept.clone()]]),
            (&[&["l_g"][..]][..], vec![vec![kept.clone()]]),
            (&[&["u_g", "l_g"][..]][..], vec![vec![kept.clone()]]),
            (
                &[&["u_g"][..], &["l_g"][..]][..],
                vec![vec![kept.clone()], vec![kept.clone()]],
            ),
        ] {
            let found = at(&labelled("", "", named), apart);
            assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
            assert_eq!(released(&found), released_vias, "{apart} {named:?}");
        }
        let two = ", cuts = \"two_y\"";
        for (upper, lower) in [(two, ""), ("", two), (two, two)] {
            let found = at(&labelled(upper, lower, &[]), apart);
            assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
            assert_eq!(two_cut_vias(&found), [vec![kept.clone()]], "{apart}");
        }
        // The upper join's `cuts` and a statement that names the lower one,
        // which asked for both joins before: one via, the stops', with both.
        let found = at(&labelled(two, "", &[&["l_g"]]), apart);
        assert_reaches(&found, "t_bias.bias", UPPER, LOWER, true, false);
        assert_eq!(two_cut_vias(&found), [vec![kept.clone()]], "{apart}");
        assert_eq!(released(&found), [vec![kept.clone()]], "{apart}");
    }
}

#[test]
fn another_nets_escape_across_a_pair_in_the_margin_leaves_it_a_via_each() {
    // MA's drain of "outp" escapes across the track of "bias" between the
    // two straps, 600 nm apart: the piece would meet it, so the pair keeps
    // a via each, as before, which the expansion makes by running again
    // without it, and refuses nothing; the lowering judges the two vias and
    // the escape between them, as before. In the band it is refused, naming
    // the piece (reach_tests.rs).
    let rows = format!(
        "{}                t_out := track(wire(\"outp\", contacts(upper, \"outp\"), to = \
         [\"right\"])),\n",
        track(LATCH)
    );
    let text = layout(COLUMN, &rows);
    let (found, _) = expanded_on_edited_rows(&text, |rows| {
        let drains = super::contacts_of(rows, "upper", "outp");
        let mut at: Vec<(&str, i64)> = vec![(UPPER, 0), (LOWER, 600)];
        at.extend(drains.iter().map(|d| (d.as_str(), 300)));
        moved(rows, &at);
    })
    .unwrap();
    assert_a_via_each(&found, "t_bias.bias", UPPER, LOWER, true);
}

#[test]
fn a_column_in_brackets_beside_a_pair_of_the_margin_is_judged_as_before() {
    // The fixtures' M3, diode-connected on "outn", and M4, whose gate is
    // "outn": a column in brackets with M3's drain, written before the two
    // rows' gate straps, 600 nm apart, in the margin. The bracket check
    // (brackets.rs) places the reaching strap at the kept via, one stop with
    // the keeping strap, where the second pass keeps its own stop, a
    // junction, at its place across. The rule takes no pair with another stop
    // between its two joins or at either's place, so no stop in the brackets
    // stands between the two places, and the check judges the column as it
    // did of the two straps' vias before the step: drawn with the drain left
    // of the pair, the pair reaching; refused with it right of the pair, in
    // the same words in the margin as past the hand-off, where the two take
    // a via each.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, rail_vdd),
                c := column(\"outn\", to = \"top\", pin = True),
                right_end(upper, lower, rail_vdd),
            ],
            rows = [
                upper := row(\"M3\", sd = \"up\"),
                t_outn := track(wire(\"outn\", [contacts(upper, \"outn\"), c], gate(upper, \"outn\"), gate(lower, \"outn\"))),
                lower := row(\"M4\", sd = \"down\"),
                rail_vdd := rail(\"vdd\"),
            ],
        ),
    ],
)
";
    let (upper, lower) = ("upper.outn.gate.0", "lower.outn.gate.0");
    let expand = |drain: i64, apart: i64| {
        expanded_on_edited_rows(text, |rows| {
            let drains = super::contacts_of(rows, "upper", "outn");
            let mut at: Vec<(&str, i64)> = vec![(upper, 0), (lower, apart)];
            at.extend(drains.iter().map(|d| (d.as_str(), drain)));
            moved(rows, &at);
        })
        .map(|(found, _)| found)
    };
    let found = expand(-2000, 600).unwrap();
    assert_reaches(&found, "t_outn.outn", upper, lower, true, false);
    let before = expand(-2000, 2600).unwrap();
    assert_a_via_each(&before, "t_outn.outn", upper, lower, true);
    let refused = expand(4000, 600).err().unwrap_or_default();
    let refused_before = expand(4000, 2600).err().unwrap_or_default();
    assert!(
        refused.iter().any(|r| r.contains("in brackets with")),
        "{refused:#?}"
    );
    assert_eq!(refused, refused_before);
}
