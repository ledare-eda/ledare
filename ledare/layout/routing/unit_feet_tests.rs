// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{Junction, Pin, SlotBinding};

use super::*;

const METALS: &[&str] = &["m1", "m2", "m3", "m4"];

fn metals() -> Vec<String> {
    METALS.iter().map(|m| m.to_string()).collect()
}

fn pin(name: &str, source: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: source.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via(name: &str, bottom: &str, top: &str, at: Option<&str>) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_string(),
            bottom: bottom.to_string(),
            top: top.to_string(),
            at: at.map(String::from),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn junction(name: &str) -> Node {
    Node {
        kind: Some(node::Kind::Junction(Box::new(Junction {
            name: name.to_string(),
            layer: "m3".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn segment(name: &str, start: &str, end: &str) -> Segment {
    Segment {
        name: name.to_string(),
        layer: "m3".to_string(),
        start: start.to_string(),
        end: end.to_string(),
        ..Default::default()
    }
}

fn order(name: &str, items: &[&str], layers: &[&str], own: bool) -> SpatialOrder {
    SpatialOrder {
        name: name.to_string(),
        direction: EnumValue::from(Direction::TOP_TO_BOTTOM),
        items: items.iter().map(|i| i.to_string()).collect(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        own,
        ..Default::default()
    }
}

/// Of the row `upper`, its legs down, the foot of its unit's pin `foot`,
/// on m3.
fn feet(source: &str) -> Option<Foot> {
    (source == "upper.C1.b.0").then(|| Foot {
        row: "upper".to_string(),
        down: true,
        layer: "m3".to_string(),
    })
}

/// A stub from the foot to a via onto m4, with the orders `orders`.
fn stub_graph(orders: Vec<SpatialOrder>) -> Graph {
    Graph {
        nodes: vec![
            pin("foot", "upper.C1.b.0"),
            via("landing", "m3", "m4", None),
        ],
        segments: vec![segment("stub", "foot", "landing")],
        orders,
        ..Default::default()
    }
}

#[test]
fn a_stub_whose_via_an_order_holds_below_the_bound_passes() {
    let graph = stub_graph(vec![order("held", &["row.upper", "landing"], &[], false)]);
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn an_order_on_the_plates_metal_alone_holds_it() {
    let graph = stub_graph(vec![order(
        "held",
        &["row.upper", "landing"],
        &["m3"],
        false,
    )]);
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn a_stub_with_no_order_is_refused_naming_the_order_to_state() {
    let found = check(&stub_graph(Vec::new()), &metals(), feet);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].stub, "stub");
    assert!(
        found[0]
            .message
            .contains("no order names the row's bound, `row.upper`"),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("state `top_to_bottom(bound(upper), landing)`"),
        "{}",
        found[0].message
    );
}

#[test]
fn an_own_a_reversed_and_an_other_layers_order_hold_nothing() {
    for (orders, why) in [
        (
            vec![order("o", &["row.upper", "landing"], &[], true)],
            "own = True",
        ),
        (
            vec![order("o", &["landing", "row.upper"], &[], false)],
            "puts `landing` above the bound",
        ),
        (
            vec![order("o", &["row.upper", "landing"], &["m4"], false)],
            "on m4 alone, not on m3",
        ),
        (
            vec![order("o", &["row.upper", "shield", "landing"], &[], false)],
            "puts `shield` between the bound and `landing`",
        ),
    ] {
        let found = check(&stub_graph(orders), &metals(), feet);
        assert_eq!(found.len(), 1, "{why}");
        assert!(found[0].message.contains(why), "{}", found[0].message);
    }
}

#[test]
fn a_segment_that_ends_at_the_via_holds_it_too() {
    let mut graph = stub_graph(vec![order("held", &["row.upper", "track"], &[], false)]);
    graph.nodes.push(via("drop", "m2", "m4", None));
    graph.segments.push(segment("track", "landing", "drop"));
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn a_stub_to_a_point_holds_each_via_there_whose_stack_takes_the_plates_metal() {
    let graph = Graph {
        nodes: vec![
            pin("foot", "upper.C1.b.0"),
            junction("point"),
            via("up", "m3", "m4", Some("point")),
            via("over", "m2", "m4", Some("point")),
            via("above", "m4", "m4", Some("point")),
        ],
        segments: vec![segment("stub", "foot", "point")],
        orders: vec![order("held", &["row.upper", "up"], &[], false)],
        ..Default::default()
    };
    // `up` is held; `over` stands on m3 within its stack and isn't; `above`
    // has no pad on m3.
    let found = check(&graph, &metals(), feet);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .message
            .contains("to the via `over`, at the junction `point`")
    );
}

#[test]
fn a_stub_to_a_point_where_no_via_stands_is_refused() {
    let graph = Graph {
        nodes: vec![pin("foot", "upper.C1.b.0"), junction("point")],
        segments: vec![segment("stub", "foot", "point")],
        ..Default::default()
    };
    let found = check(&graph, &metals(), feet);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.starts_with(
            "the segment `stub` leaves `foot`, the foot of a unit of `upper`, to the junction \
             `point`, where no via stands with a pad on m3"
        ),
        "{}",
        found[0].message
    );
}

#[test]
fn a_pin_that_is_no_foot_is_not_read() {
    let graph = Graph {
        nodes: vec![pin("pad", "upper.C1.a.0"), junction("point")],
        segments: vec![segment("run", "pad", "point")],
        ..Default::default()
    };
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn legs_up_hold_the_via_above_the_bound() {
    let up = |source: &str| {
        (source == "upper.C1.b.0").then(|| Foot {
            row: "upper".to_string(),
            down: false,
            layer: "m3".to_string(),
        })
    };
    let held = stub_graph(vec![order("held", &["landing", "row.upper"], &[], false)]);
    assert_eq!(check(&held, &metals(), up), Vec::new());
    let reversed = stub_graph(vec![order("o", &["row.upper", "landing"], &[], false)]);
    let found = check(&reversed, &metals(), up);
    assert_eq!(found.len(), 1);
    assert!(
        found[0]
            .message
            .contains("puts `landing` below the bound, where the row's legs leave it up"),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("state `top_to_bottom(landing, bound(upper))`")
    );
}

fn along(name: &str, start: &str, end: &str, way: Way) -> Segment {
    Segment {
        direction: EnumValue::from(way),
        ..segment(name, start, end)
    }
}

fn group(name: &str, members: &[&str]) -> CopperGroup {
    CopperGroup {
        name: name.to_string(),
        net: "vss".to_string(),
        layer: "m3".to_string(),
        members: members.iter().map(|m| m.to_string()).collect(),
        ..Default::default()
    }
}

/// Of the row `lower`, its legs up, the foot `lower.C2.b.0`; and `feet`'s.
fn both(source: &str) -> Option<Foot> {
    if source == "lower.C2.b.0" {
        return Some(Foot {
            row: "lower".to_string(),
            down: false,
            layer: "m3".to_string(),
        });
    }
    feet(source)
}

/// The upper foot's stub to a via `v`, and the lower foot's stub to a turn
/// that a piece joins to `v` going `way`, the group holding the stub, the
/// piece and the via where `grouped`; with `orders`.
fn reach_graph(way: Way, grouped: bool, orders: Vec<SpatialOrder>) -> Graph {
    let mut j = junction("turn");
    if let Some(node::Kind::Junction(junction)) = j.kind.as_mut() {
        junction.layer = "m3".to_string();
    }
    Graph {
        nodes: vec![
            pin("upper_foot", "upper.C1.b.0"),
            pin("lower_foot", "lower.C2.b.0"),
            via("v", "m3", "m4", None),
            j,
        ],
        segments: vec![
            segment("su", "upper_foot", "v"),
            segment("sl", "lower_foot", "turn"),
            along("piece", "turn", "v", way),
        ],
        copper_groups: if grouped {
            vec![group("g", &["su", "sl", "piece", "v"])]
        } else {
            Vec::new()
        },
        orders,
        ..Default::default()
    }
}

/// The orders that hold `v` beyond both rows' bounds.
fn both_held(via: &str) -> Vec<SpatialOrder> {
    vec![
        order("upper", &["row.upper", via], &[], false),
        order("lower", &[via, "row.lower"], &[], false),
    ]
}

#[test]
fn a_reach_whose_via_an_order_holds_beyond_the_reaching_rows_bound_passes() {
    let graph = reach_graph(Way::RIGHT, true, both_held("v"));
    assert_eq!(check(&graph, &metals(), both), Vec::new());
}

#[test]
fn a_reach_is_refused_where_nothing_holds_its_via_beyond_its_own_row() {
    let graph = reach_graph(
        Way::LEFT,
        true,
        vec![order("upper", &["row.upper", "v"], &[], false)],
    );
    let found = check(&graph, &metals(), both);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].stub, "sl");
    assert!(
        found[0].message.contains(
            "the stub `sl` leaves `lower_foot`, the foot of a unit of `lower`, to the via `v`, \
             which a piece reaches from its turn `turn`"
        ),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("state `top_to_bottom(v, bound(lower))`"),
        "{}",
        found[0].message
    );
}

#[test]
fn a_turn_ungrouped_or_reached_across_the_row_holds_nothing() {
    let ungrouped = check(
        &reach_graph(Way::RIGHT, false, both_held("v")),
        &metals(),
        both,
    );
    assert_eq!(ungrouped.len(), 1, "{ungrouped:?}");
    assert!(
        ungrouped[0]
            .message
            .contains("in no copper group of m3 with the stub and the via"),
        "{}",
        ungrouped[0].message
    );
    let across = check(&reach_graph(Way::UP, true, both_held("v")), &metals(), both);
    assert_eq!(across.len(), 1, "{across:?}");
    assert!(
        across[0]
            .message
            .contains("across the row, not along it, so the turn stands off the via's height"),
        "{}",
        across[0].message
    );
}

/// A site `s` whose alternatives `one`, a via `s.one.v` for both feet, and
/// `two`, a via each, bind the slots `s.u` and `s.l`.
fn site_graph(orders: Vec<SpatialOrder>) -> Graph {
    let bind = |slot: &str, node: &str| SlotBinding {
        slot: slot.to_string(),
        node: node.to_string(),
        ..Default::default()
    };
    Graph {
        nodes: vec![
            pin("upper_foot", "upper.C1.b.0"),
            pin("lower_foot", "lower.C2.b.0"),
        ],
        sites: vec![Site {
            name: "s".to_string(),
            slots: vec!["s.u".to_string(), "s.l".to_string()],
            alternatives: vec![
                Alternative {
                    name: "one".to_string(),
                    nodes: vec![via("s.one.v", "m3", "m4", None)],
                    segments: vec![
                        segment("s.one.su", "upper_foot", "s.one.v"),
                        segment("s.one.sl", "lower_foot", "s.one.v"),
                    ],
                    bindings: vec![bind("s.u", "s.one.v"), bind("s.l", "s.one.v")],
                    ..Default::default()
                },
                Alternative {
                    name: "two".to_string(),
                    nodes: vec![
                        via("s.two.vu", "m3", "m4", None),
                        via("s.two.vl", "m3", "m4", None),
                    ],
                    segments: vec![
                        segment("s.two.su", "upper_foot", "s.two.vu"),
                        segment("s.two.sl", "lower_foot", "s.two.vl"),
                    ],
                    bindings: vec![bind("s.u", "s.two.vu"), bind("s.l", "s.two.vl")],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        orders,
        ..Default::default()
    }
}

#[test]
fn each_alternatives_stubs_are_held_by_orders_of_the_slots_that_it_binds() {
    let held = site_graph(vec![
        order("upper", &["row.upper", "s.u"], &[], false),
        order("lower", &["s.l", "row.lower"], &[], false),
    ]);
    assert_eq!(check(&held, &metals(), both), Vec::new());
}

#[test]
fn an_alternative_whose_slot_no_order_holds_is_refused_naming_it() {
    // The lower slot held on the upper's side: `one` binds it to the via
    // that the upper order holds, but the lower foot's stub wants its via
    // above `lower`'s bound, which nothing says.
    let found = check(
        &site_graph(vec![order("upper", &["row.upper", "s.u"], &[], false)]),
        &metals(),
        both,
    );
    let stubs: Vec<&str> = found.iter().map(|u| u.stub.as_str()).collect();
    assert_eq!(stubs, ["s.one.sl", "s.two.sl"], "{found:?}");
    assert!(
        found[0]
            .message
            .starts_with("where site `s` takes its alternative `one`, the stub `s.one.sl`"),
        "{}",
        found[0].message
    );
    // An `own` order of the slot holds nothing in either alternative.
    let own = check(
        &site_graph(vec![
            order("upper", &["row.upper", "s.u"], &[], true),
            order("lower", &["s.l", "row.lower"], &[], false),
        ]),
        &metals(),
        both,
    );
    let stubs: Vec<&str> = own.iter().map(|u| u.stub.as_str()).collect();
    assert_eq!(stubs, ["s.one.su", "s.two.su"], "{own:?}");
    assert!(own[0].message.contains("own = True"), "{}", own[0].message);
}

#[test]
fn a_base_stub_completed_by_a_site_is_checked_in_each_alternative() {
    let bind = |slot: &str, node: &str| SlotBinding {
        slot: slot.to_string(),
        node: node.to_string(),
        ..Default::default()
    };
    let mut turn = junction("j");
    if let Some(node::Kind::Junction(j)) = turn.kind.as_mut() {
        j.layer = "m3".to_string();
    }
    let make = |second_has_via: bool| Graph {
        nodes: vec![pin("foot", "upper.C1.b.0"), turn.clone()],
        segments: vec![segment("base_stub", "foot", "j")],
        sites: vec![Site {
            name: "s".to_string(),
            slots: vec!["s.v".to_string()],
            alternatives: vec![
                Alternative {
                    name: "direct".to_string(),
                    nodes: vec![via("s.d.v", "m3", "m4", Some("j"))],
                    bindings: vec![bind("s.v", "s.d.v")],
                    ..Default::default()
                },
                if second_has_via {
                    Alternative {
                        name: "reach".to_string(),
                        nodes: vec![via("s.r.v", "m3", "m4", None)],
                        segments: vec![along("s.r.piece", "j", "s.r.v", Way::RIGHT)],
                        copper_groups: vec![group("s.r.g", &["base_stub", "s.r.piece", "s.r.v"])],
                        bindings: vec![bind("s.v", "s.r.v")],
                        ..Default::default()
                    }
                } else {
                    Alternative {
                        name: "empty".to_string(),
                        ..Default::default()
                    }
                },
            ],
            ..Default::default()
        }],
        orders: vec![order("held", &["row.upper", "s.v"], &[], false)],
        ..Default::default()
    };
    assert_eq!(check(&make(true), &metals(), feet), Vec::new());
    let bad = check(&make(false), &metals(), feet);
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(bad[0].stub, "base_stub");
    assert!(
        bad[0]
            .message
            .starts_with("where site `s` takes its alternative `empty`"),
        "{}",
        bad[0].message
    );

    // A site whose alternative completes a base reach purely by supplying the
    // copper group (with base stub, piece and via already present) is also
    // checked per alternative rather than rejected on the bare base graph.
    let grouped_by_site = Graph {
        nodes: vec![
            pin("foot", "upper.C1.b.0"),
            turn,
            via("v", "m3", "m4", None),
        ],
        segments: vec![
            segment("base_stub", "foot", "j"),
            along("base_piece", "j", "v", Way::RIGHT),
        ],
        sites: vec![Site {
            name: "s".to_string(),
            alternatives: vec![Alternative {
                name: "grouped".to_string(),
                copper_groups: vec![group("s.g", &["base_stub", "base_piece", "v"])],
                ..Default::default()
            }],
            ..Default::default()
        }],
        orders: vec![order("held", &["row.upper", "v"], &[], false)],
        ..Default::default()
    };
    assert_eq!(check(&grouped_by_site, &metals(), feet), Vec::new());
}

#[test]
fn a_reach_cover_whose_row_facing_edge_leaves_the_via_is_refused() {
    use buffa::MessageField;
    use graph_rust_proto::ledare::routing::cover_edge::Side as CoverSide;
    use graph_rust_proto::ledare::routing::{CoverEdge, CoverRect};

    let edge = |member: &str, side: CoverSide| {
        MessageField::some(CoverEdge {
            member: member.to_string(),
            side: side.into(),
            ..Default::default()
        })
    };
    // Catalogue-valid lower-foot reach cover: bottom edge comes from `v`.
    let mut good = reach_graph(Way::RIGHT, true, both_held("v"));
    good.copper_groups[0].covers.push(CoverRect {
        owner: "turn".to_string(),
        left: edge("sl", CoverSide::LEFT),
        bottom: edge("v", CoverSide::BOTTOM),
        right: edge("v", CoverSide::RIGHT),
        top: edge("sl", CoverSide::TOP),
        ..Default::default()
    });
    assert_eq!(check(&good, &metals(), both), Vec::new());

    // Unsafe lower-foot cover: bottom edge comes from `sl` (extending back
    // into the row) even though `v` is ordered above `row.lower`.
    let mut bad = reach_graph(Way::RIGHT, true, both_held("v"));
    bad.copper_groups[0].covers.push(CoverRect {
        owner: "turn".to_string(),
        left: edge("sl", CoverSide::LEFT),
        bottom: edge("sl", CoverSide::BOTTOM),
        right: edge("v", CoverSide::RIGHT),
        top: edge("sl", CoverSide::TOP),
        ..Default::default()
    });
    let found = check(&bad, &metals(), both);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].stub, "sl");
    assert!(
        found[0]
            .message
            .contains("cover whose bottom edge comes from `sl`"),
        "{}",
        found[0].message
    );

    // A second coverless group with the same members must NOT mask the unsafe
    // cover in the first group.
    bad.copper_groups
        .push(group("g_extra", &["su", "sl", "piece", "v"]));
    let still_bad = check(&bad, &metals(), both);
    assert_eq!(still_bad.len(), 1, "{still_bad:?}");
    assert!(
        still_bad[0]
            .message
            .contains("cover whose bottom edge comes from `sl`"),
        "{}",
        still_bad[0].message
    );
}
