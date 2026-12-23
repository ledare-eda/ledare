// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a strap that lands on a rail's end beyond which the rail's
//! metal 1 is taken on to columns that the strap doesn't list, which the
//! expansion makes a site of the construction catalogue's
//! `rail_end_strap_join` (stick/expansion/rail_end.rs;
//! proposals/done/lowering_construction_choices.md, step 5, family 4), each
//! diagram placed on real rows, expanded, lowered through production
//! `draw_lowering`, finished and checked by the repository's DRC on both
//! PDKs: `fd_ota`'s left-to-right draft, three frames whose rails two
//! straps on m2 join end to end, the middle one's taken on beyond each end
//! to columns on m2, which the front end refused and which draws now on
//! the straps; two frames whose rails a strap on m3 joins, the right one's
//! taken on to a column on m2 below it, 10 µm apart and as near as the
//! frames stand; the same with the left one's taken on too, to a column
//! beyond its right end, the strap on m2 and on m3, one site of the span;
//! and Sol's review of #301, a rail taken on to a column on m2 under a
//! strap on m3 from another column, free and within 700 nm of it.

use std::ffi::OsStr;

use expansion_cases::reaching;
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use expansion_rust_proto::ledare::stick::Expanded;
use lowering_rust_proto::ledare::lowering::Choices;

/// A device of a block: its name, its gate's net and its length in nm.
type Device = (&'static str, &'static str, i64);

/// The construction sites of a graph, each its name and its alternatives'
/// names.
type Sites = Vec<(String, Vec<String>)>;

/// The alternative that a lowering chose of each site, by the site's name.
type Chosen = Vec<(String, String)>;

/// The devices of the diagrams' rows, each its own gate's net.
const DEVICES: [Device; 4] = [
    ("M0", "a", 500),
    ("M1", "b", 500),
    ("M2", "b", 500),
    ("M3", "c", 500),
];

/// `text` placed on `pdk` of [`DEVICES`].
fn place(tag: &str, pdk: &str, text: &str) -> PlacedFixture {
    let block = reaching::block(pdk, &DEVICES, &[], &[]);
    reaching::placed(tag, pdk, text, &block)
}

/// The construction sites of `expanded`'s graph, each its name and its
/// alternatives' names.
fn sites(expanded: &Expanded) -> Sites {
    expanded
        .graph
        .as_option()
        .map(|g| {
            g.sites
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        s.alternatives.iter().map(|a| a.name.clone()).collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `placed` expanded, lowered and finished, or a panic with what refused it,
/// tagged by `label`: the sites, the alternative that the lowering chose of
/// each, by the site's name, and the drawing.
fn drawn(label: &str, placed: PlacedFixture) -> (Sites, Chosen, LoweredFixture) {
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    let found = sites(&expanded);
    let mut lowered = reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
    let chosen = lowered
        .drawing
        .choices
        .last()
        .map(|bytes| {
            let choices = <Choices as buffa::Message>::decode_from_slice(bytes)
                .expect("the lowering's choices");
            choices
                .sites
                .iter()
                .map(|s| (s.site.clone(), s.alternative.clone()))
                .collect()
        })
        .unwrap_or_default();
    finished(label, &mut lowered);
    (found, chosen, lowered)
}

/// `lowered` finished as the drawing step finishes it, which finds no open
/// or short.
fn finished(label: &str, lowered: &mut LoweredFixture) {
    let name = format!(
        "{}.stk",
        label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
    );
    let said = draw_lowering::Said {
        block: "fixture",
        name: &name,
        path: OsStr::new(&name),
        script: false,
    };
    draw_lowering::applied::said(
        &mut lowered.drawing,
        &lowered.inputs,
        &lowered.expanded,
        &said,
    )
    .unwrap_or_else(|r| panic!("{label}: said: {}", r.failure.said()));
    let (checked, failure) = draw_finishing::checked(&mut lowered.drawing, &mut lowered.inputs);
    if let Some(failure) = failure {
        panic!("{label}: finish failed: {}", failure.said());
    }
    if let Some(refusal) = &checked.refusal {
        let words = refusal.to_lowercase();
        assert!(
            !words.contains("short") && !words.contains("open"),
            "{label}: finish found the routing's nets apart or joined: {refusal}"
        );
    }
}

/// The mandatory DRC violations of the cell that `lowered` drew, as the
/// repository's decks find them.
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

/// `text` drawn on `pdk`, its cell clean by DRC: its sites and choices.
fn clean(label: &str, pdk: &str, text: &str) -> (Sites, Chosen) {
    let tag = label.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let (found, chosen, lowered) = drawn(label, place(&tag, pdk, text));
    eprintln!("{label}: sites {found:?}, chosen {chosen:?}");
    assert_eq!(violations(&lowered, &tag), 0, "{label}: DRC");
    (found, chosen)
}

/// `fd_ota`'s left-to-right draft (frontend/check_fixtures/strap_end_run_on.stk):
/// three frames' rails joined end to end by two straps on m2, the middle
/// one's taken on beyond its left end to `u` and `v` and beyond its right
/// end to `w`, each a column on `layer`, which neither strap lists.
fn three_frames(layer: &str) -> String {
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(n1, g1),
                right_end(n1, g1),
            ],
            rows = [
                n1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(n1)),
            ],
        ),
        frame(
            columns = [
                u := column(net("vss"), layer = "{layer}", to = "top"),
                v := column(net("vss"), layer = "{layer}", to = "top"),
                left_end(n2, g2),
                right_end(n2, g2),
                w := column(net("vss"), layer = "{layer}", to = "top"),
            ],
            rows = [
                n2 := row("M1 M2", sd = "down"),
                g2 := rail(net("vss"), contacts(n2), u, v, w),
            ],
        ),
        frame(
            columns = [
                left_end(n3, g3),
                right_end(n3, g3),
            ],
            rows = [
                n3 := row("M3", sd = "down"),
                g3 := rail(net("vss"), contacts(n3)),
            ],
        ),
    ],
    straps = [
        strap(net("vss"), g1, g2, layer = "m2"),
        strap(net("vss"), g2, g3, layer = "m2"),
    ],
)
"#
    )
}

#[test]
fn fd_otas_draft_draws_its_columns_on_the_straps() {
    for pdk in PDKS {
        for layer in ["m2", "m3"] {
            let label = format!("{pdk} three frames, columns on {layer}");
            let (found, chosen) = clean(&label, pdk, &three_frames(layer));
            assert_eq!(found.len(), 2, "{label}: {found:?}");
            // The rail's metal under each strap would meet the strap's
            // landing on the other rail unjoined, which no order parts: the
            // columns join the straps, on m2 through their stations, on m3
            // by a via down at each.
            let on = if layer == "m2" {
                "on_strap"
            } else {
                "on_strap_from_above"
            };
            assert_eq!(chosen.len(), 2, "{label}: {chosen:?}");
            assert!(chosen.iter().all(|(_, a)| a == on), "{label}: {chosen:?}");
        }
    }
}

/// Two frames whose rails a strap on m3 joins end to end, the right one's
/// taken on beyond its left end to `v` on m2, below the strap, which it
/// doesn't list (stick/cases/landings_strap_over.stk), at least `gap` nm
/// apart where it is given.
fn strap_over(gap: Option<i64>) -> String {
    let statements = gap.map_or_else(String::new, |gap| {
        format!("    statements = [\n        least_gap(left, right, {gap}),\n    ],\n")
    });
    // A frame is labelled only where a statement names it.
    let (left, right) = if gap.is_some() {
        ("left := ", "right := ")
    } else {
        ("", "")
    };
    format!(
        r#"layout(
    frames = [
        {left}frame(
            columns = [
                left_end(upper, ground),
                right_end(upper, ground),
            ],
            rows = [
                upper := row("M0", sd = "down"),
                ground := rail(net("vss"), contacts(upper)),
            ],
        ),
        {right}frame(
            columns = [
                v := column(net("vss"), layer = "m2", to = "top"),
                left_end(lower, ground2),
                right_end(lower, ground2),
            ],
            rows = [
                lower := row("M1", sd = "down"),
                ground2 := rail(net("vss"), contacts(lower), v),
            ],
        ),
    ],
    straps = [
        strap(net("vss"), ground, ground2, layer = "m3"),
    ],
{statements})
"#
    )
}

#[test]
fn a_strap_over_a_column_below_it_draws_far_apart_and_near() {
    for pdk in PDKS {
        for gap in [Some(10_000), None] {
            let label = format!("{pdk} strap over, gap {gap:?}");
            let (found, chosen) = clean(&label, pdk, &strap_over(gap));
            assert_eq!(found.len(), 1, "{label}: {found:?}");
            assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
            // 10 um apart on gf180mcuD the lowering keeps the text's own
            // pieces, as `landings_strap_over` draws there; elsewhere it
            // takes either, by its objective, the tiers last.
            if pdk == "gf180mcuD" && gap.is_some() {
                assert_eq!(chosen[0].1, "separate_left", "{label}");
            }
        }
    }
}

/// [`strap_over`] with its strap on `layer` and its left frame's rail taken
/// on too, beyond its right end to `u` on m2, mirroring the right one's:
/// columns beyond both ends of the strap's one span, which neither landing
/// lists.
fn both_ends(layer: &str, gap: Option<i64>) -> String {
    strap_over(gap)
        .replace(
            r#"                right_end(upper, ground),
            ],"#,
            r#"                right_end(upper, ground),
                u := column(net("vss"), layer = "m2", to = "top"),
            ],"#,
        )
        .replace(
            r#"ground := rail(net("vss"), contacts(upper)),"#,
            r#"ground := rail(net("vss"), contacts(upper), u),"#,
        )
        .replace(
            r#"strap(net("vss"), ground, ground2, layer = "m3")"#,
            &format!(r#"strap(net("vss"), ground, ground2, layer = "{layer}")"#),
        )
}

#[test]
fn columns_beyond_both_ends_of_a_strap_draw_as_one_site() {
    for pdk in PDKS {
        for layer in ["m2", "m3"] {
            for gap in [Some(10_000), None] {
                let label = format!("{pdk} both ends, strap on {layer}, gap {gap:?}");
                let text = both_ends(layer, gap);
                assert!(text.contains("u := column"), "{label}: {text}");
                let (found, chosen) = clean(&label, pdk, &text);
                // One site of the span, which each landing's would rebuild
                // with its own column alone.
                assert_eq!(found.len(), 1, "{label}: {found:?}");
                assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
                // On the strap's layer, the rails' metal taken on would meet
                // the strap unjoined at each column: both join it.
                if layer == "m2" {
                    assert_eq!(chosen[0].1, "on_strap", "{label}");
                }
            }
        }
    }
}

/// Sol's review of #301: one rail `g` taken on beyond its left end to `v`
/// on m2, and a strap on m3 from another column `u` on m2 to `g`, the two
/// columns at most `most` nm apart where it is given.
fn one_rail(most: Option<i64>) -> String {
    let statements = most.map_or_else(String::new, |most| {
        format!("    statements = [\n        max_centre_distance(u, v, {most}),\n    ],\n")
    });
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                u := column(net("vss"), layer = "m2", to = "top"),
                v := column(net("vss"), layer = "m2", to = "top"),
                left_end(n, g),
                right_end(n, g),
            ],
            rows = [
                n := row("M0", sd = "down"),
                g := rail(net("vss"), contacts(n), v),
            ],
        ),
    ],
    straps = [strap(net("vss"), u, g, layer = "m3")],
{statements})
"#
    )
}

#[test]
fn sols_rail_under_a_strap_from_another_column_draws_far_apart_and_near() {
    for pdk in PDKS {
        for most in [None, Some(700)] {
            let label = format!("{pdk} one rail, distance at most {most:?}");
            let (found, chosen) = clean(&label, pdk, &one_rail(most));
            assert_eq!(found.len(), 1, "{label}: {found:?}");
            assert_eq!(chosen.len(), 1, "{label}: {chosen:?}");
        }
    }
}

#[test]
fn column_joining_opposite_aligned_rails_lowers_and_passes_drc() {
    // Two mirrored frames aligned via `align_axes(left, right)` with a shared
    // `vss` column between them, testing both equal and unequal rail widths
    // (grid-parity-compatible) plus an opposite-side rail + m2 strap case.
    let opposite_rails = |g2_opts: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), contacts(l1), vss_c),
                l1 := row("M1", sd = "up"),
            ],
            symmetry = [s_left := mirror_y(nets = {{net("a"): net("b")}})],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("M2", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), contacts(l2), vss_c{g2_opts}),
                l2 := row("M3", sd = "up"),
            ],
            symmetry = [s_right := mirror_y(nets = {{net("b"): net("c")}})],
        ),
    ],
    statements = [
        align_lines(axis(s_left), axis(s_right)),
    ],
)
"#
        )
    };
    let rail_plus_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), contacts(l1)),
                l1 := row("M1", sd = "up"),
            ],
            symmetry = [s_left := mirror_y(nets = {net("a"): net("b")})],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("M2", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), contacts(l2), vss_c),
                l2 := row("M3", sd = "up"),
            ],
            symmetry = [s_right := mirror_y(nets = {net("b"): net("c")})],
        ),
    ],
    straps = [strap(net("vss"), g1, vss_c, layer = "m2")],
    statements = [
        align_lines(axis(s_left), axis(s_right)),
    ],
)
"#;
    for pdk in PDKS {
        clean(
            &format!("{pdk} aligned opposite rails equal width"),
            pdk,
            &opposite_rails(""),
        );
        clean(
            &format!("{pdk} aligned opposite rails unequal width"),
            pdk,
            &opposite_rails(", width = 600"),
        );
        clean(
            &format!("{pdk} aligned opposite rail and strap"),
            pdk,
            rail_plus_strap,
        );
    }
}
