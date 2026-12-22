// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' gate straps that face each other across a track, on the
//! fixtures' MA and MB: which construction or fallback joins them, and a
//! column beside them or in brackets with them.

use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;
use placed_rust_proto::ledare::rows::Rows;

use crate::expand::fixtures::{closed, expanded_on_edited_facts, layout, window_named};

/// The diagram `text` expanded as [`expanded_on_rows`] expands it, on its
/// rows as placed and then edited by `edit`, with those rows.
pub(super) fn expanded_on_edited_rows(
    text: &str,
    edit: impl FnOnce(&mut Rows),
) -> Result<(Expanded, Rows), Vec<String>> {
    expanded_on_edited_facts(text, edit, |_| {})
}

/// Two rows' gate straps of "bias", `upper`'s over `lower`'s, on one wire
/// between them, as gates_facing.stk writes them.
const GATES_FACING: &str = "                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", gate(upper, \"bias\"), gate(lower, \"bias\"))),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
";

/// GATES_FACING's rows with a wire whose two joins state `cuts` that
/// differ, which name the joins' vias, so that the pair is joined on the
/// wire's track, by two vias.
const GATES_FACING_UNTAKEN: &str = "                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", gate(upper, \"bias\", cuts = \"two_x\"), gate(lower, \"bias\", cuts = \"two_y\"))),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
";

/// GATES_FACING expanded with `lower`'s gate strap moved across so that
/// its window's left edge stands `left` nm right of `upper`'s, both
/// windows `width` nm wide where given, with the rows that it was expanded
/// on.
fn gates_facing_at(left: i64, width: Option<i64>) -> Result<(Expanded, Rows), Vec<String>> {
    gates_facing_on(&layout("upper, lower, ground", GATES_FACING), left, width)
}

/// [`gates_facing_at`] of `text`, a layout of GATES_FACING's rows.
fn gates_facing_on(
    text: &str,
    left: i64,
    width: Option<i64>,
) -> Result<(Expanded, Rows), Vec<String>> {
    expanded_on_edited_rows(text, |rows| {
        let upper = window_named(rows, "upper.bias.gate.0");
        for c in rows.rows.iter_mut().flat_map(|r| r.contacts.iter_mut()) {
            let rect = c.shape.get_or_insert_default().rect.get_or_insert_default();
            let w = width.unwrap_or(rect.x1 - rect.x0);
            match c.name.as_str() {
                "upper.bias.gate.0" => rect.x1 = rect.x0 + w,
                "lower.bias.gate.0" => {
                    rect.x0 = upper.x0 + left;
                    rect.x1 = rect.x0 + w;
                }
                _ => {}
            }
        }
    })
}

/// The vias that the graph's accesses land on, each once.
fn landings(expanded: &Expanded) -> std::collections::BTreeSet<String> {
    expanded
        .graph
        .as_option()
        .unwrap()
        .accesses
        .iter()
        .map(|a| a.landing.clone())
        .collect()
}

/// GATES_FACING's pair's construction's name.
const GATES_SITE: &str = "t_bias.bias/upper.bias.gate.0-lower.bias.gate.0";

/// The sites of `expanded`'s graph, each its name, its family and its
/// alternatives' names.
fn sites_of(expanded: &Expanded) -> Vec<(String, String, Vec<String>)> {
    expanded
        .graph
        .as_option()
        .unwrap()
        .sites
        .iter()
        .map(|s| {
            (
                s.name.clone(),
                s.family.clone(),
                s.alternatives.iter().map(|a| a.name.clone()).collect(),
            )
        })
        .collect()
}

#[test]
fn aligned_gate_straps_share_one_via() {
    // Aligned for one via over both: they share it, the upper one's, as
    // before the catalogue, and make no construction.
    let (found, rows) = gates_facing_at(0, None).unwrap();
    closed(&found);
    let (upper, lower) = (
        window_named(&rows, "upper.bias.gate.0"),
        window_named(&rows, "lower.bias.gate.0"),
    );
    assert_eq!((upper.x0, upper.x1), (lower.x0, lower.x1));
    assert_eq!(
        landings(&found),
        ["t_bias.bias/upper.bias.gate.0.via".to_string()].into()
    );
    assert!(found.constructions.is_empty());
    // Windows 690 nm wide, overlapping by 230 nm, an escape on gf180mcuD's
    // m1: their points meet at one place, where one via stands on both. A
    // grid step less, and they don't: a construction joins them.
    let (found, _) = gates_facing_at(460, Some(690)).unwrap();
    assert_eq!(landings(&found).len(), 1);
    assert!(found.constructions.is_empty());
    let (found, _) = gates_facing_at(465, Some(690)).unwrap();
    assert_eq!(found.constructions, [GATES_SITE]);
}

#[test]
fn a_wire_of_two_facing_gate_straps_alone_is_a_direct_site() {
    // Not aligned for one via, within the family's envelope, six times m1's
    // pitch of 460 nm on gf180mcuD: one site of `opposing_joins_direct`,
    // its every alternative offered, gate straps being no excepted
    // contacts; the graph holds the straps' pins and nothing else of the
    // wire.
    for left in [170, 465, 2760] {
        let (found, _) = gates_facing_at(left, Some(230)).unwrap();
        closed(&found);
        assert_eq!(
            sites_of(&found),
            [(
                GATES_SITE.to_string(),
                "opposing_joins_direct".to_string(),
                [
                    "aligned_m1",
                    "jog_right",
                    "jog_left",
                    "bridged_right",
                    "bridged_left",
                    "bridged_straight"
                ]
                .map(String::from)
                .to_vec()
            )],
            "{left}"
        );
        let graph = found.graph.as_option().unwrap();
        assert!(graph.segments.is_empty(), "{left}: {:?}", graph.segments);
        assert!(graph.accesses.is_empty(), "{left}");
        assert_eq!(found.constructions, [GATES_SITE]);
    }
}

#[test]
fn a_pair_beyond_the_envelope_takes_its_familys_fallback() {
    // A grid step past 2760 nm: the plain bridge of two vias, its vias and
    // escapes and bridge the graph's own, named after the construction, and
    // no site. The lower strap stands right of the upper one, so the bridge
    // runs right, from the upper via to the lower one.
    let (found, _) = gates_facing_at(2765, Some(230)).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert!(graph.sites.is_empty());
    assert_eq!(found.constructions, [GATES_SITE]);
    let segments: Vec<String> = graph
        .segments
        .iter()
        .map(|s| format!("{} {} {}", s.name, s.start, s.end))
        .collect();
    assert_eq!(
        segments,
        [
            format!("{GATES_SITE}.eu upper.bias.gate.0 {GATES_SITE}.vu"),
            format!("{GATES_SITE}.el lower.bias.gate.0 {GATES_SITE}.vl"),
            format!("{GATES_SITE}.bridge {GATES_SITE}.vu {GATES_SITE}.vl"),
        ]
    );
    let bridge = graph.segments.last().unwrap();
    assert_eq!(
        bridge.direction.as_known(),
        Some(graph_rust_proto::ledare::routing::segment::Direction::RIGHT)
    );
}

#[test]
fn joins_whose_cuts_name_their_vias_join_on_a_track_by_two_vias() {
    // Their `cuts` differ, two cuts along x and along y: a statement names
    // each slot, which leaves out every alternative of one via for both,
    // and the wire keeps a run of its own between two free ends, which the
    // two vias land on.
    let text = layout("upper, lower, ground", GATES_FACING_UNTAKEN);
    let (found, _) = gates_facing_on(&text, 490, Some(230)).unwrap();
    closed(&found);
    assert_eq!(
        sites_of(&found),
        [(
            GATES_SITE.to_string(),
            "opposing_joins_on_track".to_string(),
            vec!["two_vias".to_string()]
        )]
    );
    let graph = found.graph.as_option().unwrap();
    let pieces: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        pieces,
        [(
            "t_bias.bias/left-right",
            "t_bias.bias.left",
            "t_bias.bias.right"
        )]
    );
    let said: Vec<String> = found
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert_eq!(
        said,
        [
            format!("two cuts along x at [{GATES_SITE}.upper_via]"),
            format!("two cuts along y at [{GATES_SITE}.lower_via]"),
        ]
    );
}

/// GATES_FACING's rows with a column `a` of "bias" between the rows' ends,
/// and its wire's joins `joins`.
fn gates_facing_with_a(joins: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                a := column(\"bias\"),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"MA\", sd = \"up\"),
                t_bias := track(wire(\"bias\", {joins})),
                lower := row(\"M0\", sd = \"down\"),
                ground := rail(\"vss\"),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_pair_beside_a_column_lands_on_the_track_between_the_column_and_a_free_end() {
    // The column written after both: the pair's vias land between a free
    // left end and the column's station, the run's one piece, whatever the
    // lowering chooses. No piece ends at either strap's via.
    let text = gates_facing_with_a("gate(upper, \"bias\"), gate(lower, \"bias\"), a");
    let (found, _) = gates_facing_on(&text, 465, Some(230)).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    assert_eq!(graph.sites.len(), 1);
    let site = &graph.sites[0];
    assert_eq!(site.family, "opposing_joins_on_track");
    let names: Vec<&str> = site.alternatives.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    for a in &site.alternatives {
        for n in &a.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind {
                let on = v.on.as_option().expect("a via on the track");
                assert_eq!(
                    (on.first.as_str(), on.second.as_str(), on.layer.as_str()),
                    ("t_bias.bias.left", "a@t_bias", "m2"),
                    "{}",
                    v.name
                );
            }
        }
    }
    let pieces: Vec<&str> = graph.segments.iter().map(|s| s.name.as_str()).collect();
    assert!(pieces.contains(&"t_bias.bias/left-a"), "{pieces:?}");
}

#[test]
fn a_column_in_brackets_with_one_of_two_gate_straps_that_share_a_via_is_refused() {
    // The overlap above, one via on both gate straps, kept by the upper one,
    // with `a` in brackets with the upper one's join and the lower one's
    // written after the brackets: the shared via is the lower one's stop
    // too, so `a` can't land on it and stand left of the lower one.
    let text = gates_facing_with_a("[gate(upper, \"bias\"), a], gate(lower, \"bias\")");
    let refused = gates_facing_on(&text, 460, Some(690))
        .err()
        .unwrap_or_default();
    let message = "the rows place `lower`'s gate straps of \"bias\" at or left of `upper`'s gate \
                   straps of \"bias\", which the wire of \"bias\" on `t_bias` writes before it in \
                   brackets with `a`, so the column can't stand among them and left of it: write \
                   the joins in the order that the rows place them";
    assert_eq!(refused, [message], "{refused:#?}");
    // In brackets with both, `a` lands on the via that they share.
    let text = gates_facing_with_a("[gate(upper, \"bias\"), gate(lower, \"bias\"), a]");
    let (found, _) = gates_facing_on(&text, 460, Some(690)).unwrap();
    closed(&found);
    assert_eq!(landings(&found).len(), 1);
    let via = (found.graph.as_option().unwrap().nodes.iter())
        .find_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "a@t_bias" => v.on.as_option().cloned(),
            _ => None,
        })
        .expect("the landing of `a`");
    assert_eq!(
        (via.first.as_str(), via.second.as_str()),
        (
            "t_bias.bias/upper.bias.gate.0.via",
            "t_bias.bias/upper.bias.gate.0.via"
        )
    );
}
