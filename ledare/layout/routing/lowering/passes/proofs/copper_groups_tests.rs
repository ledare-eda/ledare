// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The copper groups that the graph's checks take and refuse.

use crate::testing::request_testing::first;
use crate::testing::{checked_text, graph, request_testing};

/// A copper group of graph.proto's.
fn copper(
    name: &str,
    net: &str,
    layer: &str,
    members: &[&str],
) -> request_testing::graph::CopperGroup {
    request_testing::graph::CopperGroup {
        name: name.into(),
        net: net.into(),
        layer: layer.into(),
        members: members.iter().map(|m| m.to_string()).collect(),
        ..Default::default()
    }
}

/// A cover owned by `owner`, each edge a member's and its side.
fn cover(
    owner: &str,
    edges: [(&str, request_testing::graph::cover_edge::Side); 4],
) -> request_testing::graph::CoverRect {
    let edge = |(member, side): (&str, request_testing::graph::cover_edge::Side)| {
        buffa::MessageField::some(request_testing::graph::CoverEdge {
            member: member.into(),
            side: side.into(),
            ..Default::default()
        })
    };
    request_testing::graph::CoverRect {
        owner: owner.into(),
        left: edge(edges[0]),
        bottom: edge(edges[1]),
        right: edge(edges[2]),
        top: edge(edges[3]),
        ..Default::default()
    }
}

#[test]
fn a_copper_group_is_refused_where_it_does_not_hold_together_as_stated() {
    use request_testing::graph::CopperGroup;
    use request_testing::graph::cover_edge::Side::{BOTTOM, LEFT, RIGHT as R, TOP};
    let checked = |groups: Vec<CopperGroup>| {
        let mut m = first("sky130A");
        graph(&mut m).copper_groups = groups;
        checked_text(&m)
    };
    let fine = cover("v", [("w", LEFT), ("v", BOTTOM), ("u", R), ("w", TOP)]);
    // The wire w on m2 and the vias at its ends, with a cover between
    // them, and a waived run: held as stated, nothing else read of it.
    let held = CopperGroup {
        covers: vec![fine.clone()],
        area_waived: vec!["w".into()],
        ..copper("g", "x", "m2", &["w", "v", "u"])
    };
    let base = checked(vec![]);
    assert_eq!(checked(vec![held.clone()]), base);
    let cases: Vec<(Vec<CopperGroup>, &str)> = vec![
        (
            vec![copper("", "x", "m2", &["w"])],
            "refused: copper group '': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![copper("$g", "x", "m2", &["w"])],
            "refused: copper group '$g': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![
                copper("g", "x", "m2", &["w"]),
                copper("g", "x", "m1", &["v"]),
            ],
            "refused: copper group 'g': copper groups need unique, nonempty names without a $ prefix",
        ),
        (
            vec![copper("g", "x", "poly", &["w"])],
            "refused: copper group g: its layer, 'poly', is no metal",
        ),
        (
            vec![copper("g", "", "m2", &["w"])],
            "refused: copper group g: names no net",
        ),
        (
            vec![copper("g", "x", "m2", &[])],
            "refused: copper group g: has no members",
        ),
        (
            vec![copper("g", "x", "m2", &["w", "w"])],
            "refused: copper group g: names w among its members twice",
        ),
        (
            vec![copper("g", "x", "m2", &["nope"])],
            "refused: copper group g: its member 'nope' is no segment or via of the graph",
        ),
        (
            vec![copper("g", "x", "m2", &["pa"])],
            "refused: copper group g: its member pa is a pin, where a member is a segment or a via",
        ),
        (
            vec![copper("g", "x", "m1", &["w"])],
            "refused: copper group g: its member w is a segment of m2, not of m1",
        ),
        (
            vec![copper("g", "x", "m3", &["v"])],
            "refused: copper group g: its member v is a via that doesn't reach m3",
        ),
        (
            vec![CopperGroup {
                area_waived: vec!["v".into()],
                ..copper("g", "x", "m2", &["w", "v"])
            }],
            "refused: copper group g: waives the area of 'v', which is none of its member segments",
        ),
        (
            vec![CopperGroup {
                area_waived: vec!["w".into(), "w".into()],
                ..copper("g", "x", "m2", &["w", "v"])
            }],
            "refused: copper group g: waives the area of w twice",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover("nope", fine_edges())],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 is owned by 'nope', which is no node of the graph",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover("pa", fine_edges())],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 is owned by pa, which doesn't reach m2",
        ),
        (
            vec![CopperGroup {
                covers: vec![request_testing::graph::CoverRect {
                    top: buffa::MessageField::none(),
                    ..fine.clone()
                }],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0 has no top edge",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover(
                    "v",
                    [("w", LEFT), ("pa", BOTTOM), ("u", R), ("w", TOP)],
                )],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0's bottom edge is of 'pa', which is none of its members",
        ),
        (
            vec![CopperGroup {
                covers: vec![cover(
                    "v",
                    [("w", TOP), ("v", BOTTOM), ("u", R), ("w", TOP)],
                )],
                ..copper("g", "x", "m2", &["w", "v", "u"])
            }],
            "refused: copper group g: its cover 0's left edge takes w's edge across the other axis, where a left or right edge takes a left or right one and a bottom or top edge a bottom or top one",
        ),
        // Of another net than its members', checked once the nets are.
        (
            vec![copper("g", "vss", "m2", &["w"])],
            "refused: copper group g: w is on x, not on the group's net, vss",
        ),
    ];
    for (groups, refused) in cases {
        assert_eq!(checked(groups), refused);
    }
}

fn fine_edges() -> [(&'static str, request_testing::graph::cover_edge::Side); 4] {
    use request_testing::graph::cover_edge::Side::{BOTTOM, LEFT, RIGHT as R, TOP};
    [("w", LEFT), ("v", BOTTOM), ("u", R), ("w", TOP)]
}
