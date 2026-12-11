// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use buffa::MessageField;
use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{
    Alternative, AlternativeImage, CopperGroup, Correspondence, CoverEdge, CoverRect, Distance,
    Export, Graph, HeadPairs, Junction, Landing, NativeAccess, Node, Pair, Pin, SameMetal, Segment,
    Site, SiteImage, SlotBinding, SpatialOrder, Via, Within,
};
use statements::{
    Axis, Ordered as StatedOrder, Relation, Relaxation, Relaxed, Sided, SingleCuts, Stated, TwoCuts,
};

use super::{Orbit, ReleaseContext, binary, checked, materialize, materialized, node_name};

fn pin(name: &str) -> Node {
    Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: name.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn junction(name: &str, layer: &str) -> Node {
    Node {
        kind: Some(Kind::Junction(Box::new(Junction {
            name: name.into(),
            layer: layer.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via(name: &str, on: Option<(&str, &str)>) -> Node {
    Node {
        kind: Some(Kind::Via(Box::new(Via {
            name: name.into(),
            bottom: "m1".into(),
            top: "m2".into(),
            on: match on {
                Some((first, second)) => MessageField::some(Landing {
                    first: first.into(),
                    second: second.into(),
                    layer: "m2".into(),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn segment(name: &str, start: &str, end: &str) -> Segment {
    Segment {
        name: name.into(),
        layer: "m1".into(),
        start: start.into(),
        end: end.into(),
        ..Default::default()
    }
}

fn bind(slot: &str, node: &str) -> SlotBinding {
    SlotBinding {
        slot: slot.into(),
        node: node.into(),
        ..Default::default()
    }
}

fn pair(first: &str, second: &str) -> Pair {
    Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    }
}

/// A site `s` joining pins `<s>u` and `<s>l` on the track `w`: `aligned`,
/// one via for both slots; `two_vias`, a via each; and `direct`, a segment
/// between the pins that binds no slot.
fn site(s: &str) -> Site {
    let (u, l) = (format!("{s}u"), format!("{s}l"));
    let (up, lo) = (format!("{s}.upper_via"), format!("{s}.lower_via"));
    let v = format!("{s}.v");
    let (vu, vl) = (format!("{s}.vu"), format!("{s}.vl"));
    Site {
        name: s.into(),
        family: "opposing_joins_on_track".into(),
        slots: vec![up.clone(), lo.clone()],
        alternatives: vec![
            Alternative {
                name: "aligned".into(),
                nodes: vec![via(&v, Some(("w0", "w1")))],
                segments: vec![
                    segment(&format!("{s}.a.eu"), &u, &v),
                    segment(&format!("{s}.a.el"), &l, &v),
                ],
                bindings: vec![bind(&up, &v), bind(&lo, &v)],
                ..Default::default()
            },
            Alternative {
                name: "two_vias".into(),
                preference_tier: 1,
                nodes: vec![via(&vu, Some(("w0", "w1"))), via(&vl, Some(("w0", "w1")))],
                segments: vec![
                    segment(&format!("{s}.t.eu"), &u, &vu),
                    segment(&format!("{s}.t.el"), &l, &vl),
                ],
                bindings: vec![bind(&up, &vu), bind(&lo, &vl)],
                ..Default::default()
            },
            Alternative {
                name: "direct".into(),
                preference_tier: 2,
                segments: vec![segment(&format!("{s}.d"), &u, &l)],
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// The graph of [`site`] `s` alone, on the track `w`.
fn one_site() -> Graph {
    Graph {
        nodes: vec![
            pin("su"),
            pin("sl"),
            junction("w0", "m2"),
            junction("w1", "m2"),
        ],
        segments: vec![Segment {
            layer: "m2".into(),
            ..segment("w", "w0", "w1")
        }],
        sites: vec![site("s")],
        ..Default::default()
    }
}

/// Two sites, `s` and `t`, each the other's image under `c`, each
/// alternative onto its namesake, `two_vias`' vias swapped as a mirror
/// across the track swaps them.
fn two_sites() -> Graph {
    let mut graph = one_site();
    graph.nodes.extend([pin("tu"), pin("tl")]);
    let mut t = site("t");
    let image = |from: &str, onto: &str, swapped: bool| SiteImage {
        correspondence: "c".into(),
        site: onto.into(),
        alternatives: vec![
            AlternativeImage {
                alternative: "aligned".into(),
                image: "aligned".into(),
                nodes: vec![pair(&format!("{from}.v"), &format!("{onto}.v"))],
                ..Default::default()
            },
            AlternativeImage {
                alternative: "two_vias".into(),
                image: "two_vias".into(),
                nodes: if swapped {
                    vec![
                        pair(&format!("{from}.vu"), &format!("{onto}.vl")),
                        pair(&format!("{from}.vl"), &format!("{onto}.vu")),
                    ]
                } else {
                    vec![
                        pair(&format!("{from}.vl"), &format!("{onto}.vu")),
                        pair(&format!("{from}.vu"), &format!("{onto}.vl")),
                    ]
                },
                ..Default::default()
            },
            AlternativeImage {
                alternative: "direct".into(),
                image: "direct".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    graph.sites[0].images.push(image("s", "t", true));
    t.images.push(image("t", "s", false));
    graph.sites.push(t);
    graph.correspondences.push(Correspondence {
        name: "c".into(),
        pairs: vec![pair("su", "tl"), pair("sl", "tu")],
        about: MessageField::some(pair("su", "tl")),
        ..Default::default()
    });
    graph
}

#[test]
fn a_sites_binary_names_its_alternative_by_its_place() {
    assert_eq!(binary("s", 0), "$site.s.0");
    // A site named with a dot and a place keeps its binaries apart from a
    // site whose name is a prefix.
    assert_eq!(binary("a.1", 0), "$site.a.1.0");
    assert_ne!(binary("a", 10), binary("a.1", 0));
}

#[test]
fn checked_sites_make_orbits_of_their_images() {
    let graph = one_site();
    let sites = checked(&graph).expect("checked");
    assert_eq!(
        sites.orbits,
        [Orbit {
            sites: vec![0],
            alternatives: vec![vec![0], vec![1], vec![2]],
        }]
    );
    assert_eq!(sites.slot_site("s.upper_via"), Some(0));
    assert_eq!(sites.slot_site("w"), None);
    let graph = two_sites();
    let sites = checked(&graph).expect("checked");
    assert_eq!(
        sites.orbits,
        [Orbit {
            sites: vec![0, 1],
            alternatives: vec![vec![0, 0], vec![1, 1], vec![2, 2]],
        }]
    );
    assert_eq!(
        sites.orbit_choice(0, 1),
        [
            ("s".to_string(), "two_vias".to_string()),
            ("t".to_string(), "two_vias".to_string())
        ]
    );
}

/// `graph` edited by `edit`, as `checked` refuses it.
fn refused(edit: impl FnOnce(&mut Graph)) -> String {
    let mut graph = two_sites();
    edit(&mut graph);
    checked(&graph).expect_err("a refusal")
}

#[test]
fn checked_refuses_sites_names_and_slots_that_collide() {
    assert_eq!(
        refused(|g| g.sites[0].name.clear()),
        "graph.sites[0]: a site: needs a name"
    );
    assert_eq!(
        refused(|g| g.sites[0].name = "$s".into()),
        "graph.sites[0]: a site '$s': a name that starts with $ is the lowering's own"
    );
    assert_eq!(
        refused(|g| g.sites[1].name = "w".into()),
        "graph.sites[1]: the site 'w' is named as another site, node or segment is"
    );
    assert_eq!(
        refused(|g| g.sites[1].slots[0] = "s.upper_via".into()),
        "site 't': its slot 's.upper_via' is named as another slot, site, node or segment is"
    );
    assert_eq!(
        refused(|g| g.sites[1].alternatives.clear()),
        "site 't': has no alternatives, of which the lowering chooses one"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[1].name = "aligned".into()),
        "site 's': its alternative 'aligned' comes twice"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[1].preference_tier = -1),
        "site 's''s alternative 'two_vias': a preference tier of -1, which is at least 0"
    );
    assert_eq!(
        refused(|g| g.sites[1].alternatives[0].nodes[0] = via("s.v", None)),
        "site 't''s alternative 'aligned': its node 's.v' is named as another of the graph's or \
         of an alternative's is"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].nodes.push(Node::default())),
        "site 's''s alternative 'aligned': its node 1's kind (pin, junction, via or boundary) is \
         unset"
    );
}

#[test]
fn checked_refuses_what_an_alternative_names_beyond_the_graph_and_itself() {
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].segments[0].start = "t.v".into()),
        "site 's''s alternative 'aligned': the segment 's.a.eu' names 't.v', which is neither \
         the graph's nor the alternative's own"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].segments[0].start = "t.upper_via".into()),
        "site 's''s alternative 'aligned': the segment 's.a.eu' names the slot 't.upper_via', \
         which only the graph's orders, withins, distances and correspondences and the \
         statements may name"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].accesses.push(NativeAccess {
            name: "a".into(),
            pin: "su".into(),
            landing: "w0".into(),
            ..Default::default()
        })),
        "site 's''s alternative 'aligned': the access 'a' lands on 'w0', which is no via of the \
         alternative's own: an access lands on a via"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0]
            .bindings
            .push(bind("t.upper_via", "s.v"))),
        "site 's''s alternative 'aligned': binds 't.upper_via', which is no slot of the site's"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].bindings[1].slot = "s.upper_via".into()),
        "site 's''s alternative 'aligned': binds the slot 's.upper_via' twice"
    );
    assert_eq!(
        refused(|g| g.sites[0].alternatives[0].bindings[0].node = "w0".into()),
        "site 's''s alternative 'aligned': binds the slot 's.upper_via' to 'w0', which is no \
         node of the alternative's own"
    );
    assert_eq!(
        refused(|g| g.segments[0].end = "s.upper_via".into()),
        "graph.segments[0] names the slot 's.upper_via', which only the graph's orders, withins, \
         distances and correspondences and the statements may name"
    );
}

#[test]
fn checked_refuses_images_that_arent_bijections_stated_both_ways() {
    assert_eq!(
        refused(|g| g.sites[0].images[0].correspondence = "d".into()),
        "site 's''s image under 'd': names no correspondence of the graph"
    );
    assert_eq!(
        refused(|g| g.sites[0].images[0].site = "x".into()),
        "site 's''s image under 'c': maps onto 'x', which is no site of the graph"
    );
    assert_eq!(
        refused(|g| g.sites[0].images[0].alternatives[1].image = "aligned".into()),
        "site 's''s image under 'c': maps 'two_vias' onto 'aligned', where each alternative maps \
         once onto a distinct one"
    );
    assert_eq!(
        refused(|g| drop(g.sites[0].images[0].alternatives.pop())),
        "site 's''s image under 'c': maps 2 of the site's 3 alternatives onto 2 of 't''s 3, \
         where it maps each onto one"
    );
    assert_eq!(
        refused(|g| g.sites[0].images[0].alternatives[0].nodes[0].second = "s.v".into()),
        "site 's''s image under 'c': pairs 's.v' with 's.v', where a pair is of a node of \
         'aligned' and one of 'aligned'"
    );
    assert_eq!(
        refused(|g| g.sites[1].images.clear()),
        "site 's''s image under 'c': 't' states no image back under it that maps each \
         alternative back, its nodes' pairs reversed"
    );
    // A pair that the image back doesn't reverse.
    assert_eq!(
        refused(|g| g.sites[1].images[0].alternatives[1]
            .nodes
            .pop()
            .map(drop)
            .unwrap_or(())),
        "site 's''s image under 'c': 't' states no image back under it that maps each \
         alternative back, its nodes' pairs reversed"
    );
    assert_eq!(
        refused(|g| {
            let again = g.sites[0].images[0].clone();
            g.sites[0].images.push(again);
        }),
        "site 's''s image under 'c': comes twice, where a correspondence gives one image"
    );
}

#[test]
fn checked_filters_inconsistent_orbit_alternatives_and_refuses_when_none_remain() {
    // Under a second correspondence `d` that swaps `aligned <-> two_vias` while
    // fixing `direct`, only `direct` propagates consistently across both `c`
    // and `d` (`aligned` and `two_vias` are filtered out of the orbit).
    let mut graph = two_sites();
    graph.correspondences.push(Correspondence {
        name: "d".into(),
        about: MessageField::some(pair("su", "tl")),
        ..Default::default()
    });
    let crossed = |onto: &str| SiteImage {
        correspondence: "d".into(),
        site: onto.into(),
        alternatives: vec![
            AlternativeImage {
                alternative: "aligned".into(),
                image: "two_vias".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "two_vias".into(),
                image: "aligned".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "direct".into(),
                image: "direct".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    graph.sites[0].images.push(crossed("t"));
    graph.sites[1].images.push(crossed("s"));
    let sites = checked(&graph).expect("direct remains consistent across c and d");
    assert_eq!(sites.orbits.len(), 1);
    assert_eq!(sites.orbits[0].alternatives, vec![vec![2, 2]]);

    // When a second correspondence has zero fixed points against `c` (a 3-cycle),
    // no alternative propagates consistently across the orbit and `checked` refuses.
    let mut empty = two_sites();
    empty.correspondences.push(Correspondence {
        name: "d".into(),
        about: MessageField::some(pair("su", "tl")),
        ..Default::default()
    });
    let cycle_fwd = |onto: &str| SiteImage {
        correspondence: "d".into(),
        site: onto.into(),
        alternatives: vec![
            AlternativeImage {
                alternative: "aligned".into(),
                image: "two_vias".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "two_vias".into(),
                image: "direct".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "direct".into(),
                image: "aligned".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let cycle_back = |onto: &str| SiteImage {
        correspondence: "d".into(),
        site: onto.into(),
        alternatives: vec![
            AlternativeImage {
                alternative: "two_vias".into(),
                image: "aligned".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "direct".into(),
                image: "two_vias".into(),
                ..Default::default()
            },
            AlternativeImage {
                alternative: "aligned".into(),
                image: "direct".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    empty.sites[0].images.push(cycle_fwd("t"));
    empty.sites[1].images.push(cycle_back("s"));
    assert_eq!(
        checked(&empty).expect_err("a refusal"),
        "site 's''s images leave no consistent alternative across its orbit"
    );

    // A self-mirrored site (e.g. sitting on a `mirror_y` axis) that fixes
    // `aligned` and `two_vias` while swapping `reach_upper <-> reach_lower`
    // keeps `[aligned, two_vias]` in its orbit and rejects choosing either
    // swapped alternative during materialization.
    let mut self_mirror = one_site();
    self_mirror.sites[0].alternatives = vec![
        self_mirror.sites[0].alternatives[0].clone(),
        self_mirror.sites[0].alternatives[1].clone(),
        Alternative {
            name: "reach_upper".into(),
            preference_tier: 2,
            nodes: vec![via("s.ru", Some(("w0", "w1")))],
            ..Default::default()
        },
        Alternative {
            name: "reach_lower".into(),
            preference_tier: 2,
            nodes: vec![via("s.rl", Some(("w0", "w1")))],
            ..Default::default()
        },
    ];
    self_mirror.correspondences.push(Correspondence {
        name: "my".into(),
        pairs: vec![pair("su", "sl")],
        ..Default::default()
    });
    self_mirror.sites[0].images.push(SiteImage {
        correspondence: "my".into(),
        site: "s".into(),
        alternatives: vec![
            AlternativeImage {
                alternative: "aligned".into(),
                image: "aligned".into(),
                nodes: vec![pair("s.v", "s.v")],
                ..Default::default()
            },
            AlternativeImage {
                alternative: "two_vias".into(),
                image: "two_vias".into(),
                nodes: vec![pair("s.vu", "s.vl"), pair("s.vl", "s.vu")],
                ..Default::default()
            },
            AlternativeImage {
                alternative: "reach_upper".into(),
                image: "reach_lower".into(),
                nodes: vec![pair("s.ru", "s.rl")],
                ..Default::default()
            },
            AlternativeImage {
                alternative: "reach_lower".into(),
                image: "reach_upper".into(),
                nodes: vec![pair("s.rl", "s.ru")],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let sm = checked(&self_mirror).expect("self-mirrored site keeps fixed alternatives");
    assert_eq!(sm.orbits.len(), 1);
    assert_eq!(sm.orbits[0].sites, vec![0]);
    assert_eq!(sm.orbits[0].alternatives, vec![vec![0], vec![1]]);
    assert!(materialized(&sm, &[], &[("s".into(), "aligned".into())], true, None).is_ok());
    assert!(materialized(&sm, &[], &[("s".into(), "reach_upper".into())], true, None).is_err());
}

fn single(at: &[&str]) -> Stated {
    Stated::SingleCuts(SingleCuts {
        nets: vec!["n".into()],
        why: "test".into(),
        at: at.iter().map(|s| s.to_string()).collect(),
    })
}

fn two(at: &[&str], along: Axis) -> Stated {
    Stated::TwoCuts(TwoCuts {
        at: at.iter().map(|s| s.to_string()).collect(),
        along,
    })
}

fn released(at: &[&str]) -> Stated {
    Stated::Relaxation(Relaxation {
        kind: Relaxed::NoEndPads,
        nets: Vec::new(),
        layers: Vec::new(),
        why: "test".into(),
        at: at.iter().map(|s| s.to_string()).collect(),
    })
}

fn ordered(first: &str, second: &str) -> Stated {
    Stated::Ordered(StatedOrder {
        first: first.into(),
        second: second.into(),
        relation: Relation::LeftOf,
        layers: Vec::new(),
    })
}

#[test]
fn an_alternative_is_no_choice_where_the_graph_or_a_statement_asks_what_it_cant_give() {
    let graph = one_site();
    let sites = checked(&graph).expect("checked");
    let excluded = |k: usize, stated: &[Stated]| sites.excluded(0, k, stated, None);
    // Named by nothing, every alternative is a choice.
    assert_eq!(
        (excluded(0, &[]), excluded(1, &[]), excluded(2, &[])),
        (None, None, None)
    );
    // A statement that names a slot excludes the alternative that binds
    // none, of every kind of statement.
    for (stated, slot) in [
        (single(&["s.upper_via"]), "s.upper_via"),
        (two(&["s.lower_via"], Axis::X), "s.lower_via"),
        (released(&["s.upper_via", "s.lower_via"]), "s.upper_via"),
        (ordered("s.upper_via", "w"), "s.upper_via"),
    ] {
        let stated = std::slice::from_ref(&stated);
        assert_eq!((excluded(0, stated), excluded(1, stated)), (None, None));
        assert_eq!(
            excluded(2, stated),
            Some(format!(
                "site 's''s alternative 'direct' binds no node to the slot '{slot}', which the \
                 graph or a statement names"
            ))
        );
    }
    // One-sided cuts are the shared via's: no exclusion.
    assert_eq!(excluded(0, &[two(&["s.upper_via"], Axis::X)]), None);
    // Conflicting cuts on the shared via exclude the one-via alternative
    // alone.
    for stated in [
        vec![single(&["s.upper_via"]), two(&["s.lower_via"], Axis::X)],
        vec![
            two(&["s.upper_via"], Axis::X),
            two(&["s.lower_via"], Axis::Y),
        ],
    ] {
        assert_eq!(
            excluded(0, &stated).as_deref(),
            Some(
                "site 's''s alternative 'aligned' binds 's.v' to the slots 's.upper_via', \
                 's.lower_via', of which statements ask conflicting cuts"
            )
        );
        assert_eq!(excluded(1, &stated), None);
    }
    // Matching cuts on both slots are no conflict.
    assert_eq!(
        excluded(0, &[two(&["s.upper_via", "s.lower_via"], Axis::Y)]),
        None
    );
    // Released end pads of one slot alone of a shared via.
    assert_eq!(
        excluded(0, &[released(&["s.lower_via"])]).as_deref(),
        Some(
            "site 's''s alternative 'aligned' binds 's.v' to the slots 's.upper_via', \
             's.lower_via', of which a statement releases the end pads of some alone or with \
             different net or layer scopes"
        )
    );
    assert_eq!(
        excluded(0, &[released(&["s.lower_via", "s.upper_via"])]),
        None
    );
    // An order of the two slots collapses onto the shared via.
    assert_eq!(
        excluded(0, &[ordered("s.upper_via", "s.lower_via")]).as_deref(),
        Some(
            "site 's''s alternative 'aligned' makes the stated order of 's.upper_via' and \
             's.lower_via' an order of one node"
        )
    );
    assert_eq!(excluded(1, &[ordered("s.upper_via", "s.lower_via")]), None);
    let mut graph = one_site();
    graph.orders.push(SpatialOrder {
        name: "o".into(),
        items: vec!["s.upper_via".into(), "s.lower_via".into()],
        ..Default::default()
    });
    let sites = checked(&graph).expect("checked");
    assert_eq!(
        sites.excluded(0, 0, &[], None).as_deref(),
        Some(
            "site 's''s alternative 'aligned' makes the order 'o' of 's.upper_via', 's.lower_via' \
             an order of one node"
        )
    );
    assert_eq!(sites.excluded(0, 1, &[], None), None);
    assert!(sites.excluded(0, 2, &[], None).is_some());
}

fn names(nodes: &[Node]) -> Vec<&str> {
    nodes.iter().map(node_name).collect()
}

#[test]
fn materialized_graphs_take_the_chosen_alternatives_and_resolve_the_slots() {
    let mut graph = two_sites();
    graph.orders.push(SpatialOrder {
        name: "o".into(),
        items: vec!["s.upper_via".into(), "t.lower_via".into()],
        ..Default::default()
    });
    graph.withins.push(Within {
        name: "in".into(),
        item: "s.lower_via".into(),
        object: "x".into(),
        ..Default::default()
    });
    graph.distances.push(Distance {
        name: "d".into(),
        first: "s.upper_via".into(),
        second: "t.upper_via".into(),
        most: 10,
        ..Default::default()
    });
    graph.correspondences[0]
        .pairs
        .push(pair("s.upper_via", "t.lower_via"));
    let stated = vec![
        single(&["s.upper_via", "s.lower_via"]),
        two(&["t.upper_via"], Axis::Y),
        released(&["t.lower_via", "t.upper_via"]),
        Stated::Sided(Sided {
            via: "s.lower_via".into(),
            other: "w".into(),
            relation: Relation::Below,
            layer: "m1".into(),
            shape: None,
        }),
        ordered("t.lower_via", "su"),
    ];
    let sites = checked(&graph).expect("checked");
    let choices = [
        ("s".to_string(), "aligned".to_string()),
        ("t".to_string(), "aligned".to_string()),
    ];
    let (plain, resolved) =
        materialized(&sites, &stated, &choices, true, None).expect("materialized");
    assert!(plain.sites.is_empty());
    assert_eq!(
        names(&plain.nodes),
        ["su", "sl", "w0", "w1", "tu", "tl", "s.v", "t.v"]
    );
    assert_eq!(
        plain
            .segments
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["w", "s.a.eu", "s.a.el", "t.a.eu", "t.a.el"]
    );
    assert_eq!(plain.orders[0].items, ["s.v", "t.v"]);
    assert_eq!(plain.withins[0].item, "s.v");
    assert_eq!(
        (
            plain.distances[0].first.as_str(),
            plain.distances[0].second.as_str()
        ),
        ("s.v", "t.v")
    );
    // The graph's own pairs, its slot's pair resolved, then the images'
    // pairs, each once either way.
    assert_eq!(
        plain.correspondences[0]
            .pairs
            .iter()
            .map(|p| (p.first.as_str(), p.second.as_str()))
            .collect::<Vec<_>>(),
        [("su", "tl"), ("sl", "tu"), ("s.v", "t.v")]
    );
    // Each `at` resolved, each via once; a side and an order resolved.
    let Stated::SingleCuts(c) = &resolved[0] else {
        panic!("single cuts");
    };
    assert_eq!(c.at, ["s.v"]);
    let Stated::TwoCuts(c) = &resolved[1] else {
        panic!("two cuts");
    };
    assert_eq!(
        (c.at.as_slice(), c.along),
        (["t.v".to_string()].as_slice(), Axis::Y)
    );
    let Stated::Relaxation(r) = &resolved[2] else {
        panic!("no end pads");
    };
    assert_eq!(r.at, ["t.v"]);
    let Stated::Sided(sided) = &resolved[3] else {
        panic!("a side");
    };
    assert_eq!((sided.via.as_str(), sided.other.as_str()), ("s.v", "w"));
    let Stated::Ordered(order) = &resolved[4] else {
        panic!("an order");
    };
    assert_eq!((order.first.as_str(), order.second.as_str()), ("t.v", "su"));
    // `two_vias` on both, as mirrored images, pairs their swapped vias.
    let choices = [
        ("s".to_string(), "two_vias".to_string()),
        ("t".to_string(), "two_vias".to_string()),
    ];
    let (plain, resolved) =
        materialized(&sites, &stated, &choices, true, None).expect("materialized");
    assert_eq!(plain.orders[0].items, ["s.vu", "t.vl"]);
    let pairs: Vec<(&str, &str)> = plain.correspondences[0]
        .pairs
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("su", "tl"),
            ("sl", "tu"),
            ("s.vu", "t.vl"),
            ("s.vl", "t.vu")
        ]
    );
    let Stated::SingleCuts(c) = &resolved[0] else {
        panic!("single cuts");
    };
    assert_eq!(c.at, ["s.vu", "s.vl"]);
}

#[test]
fn a_graph_of_some_sites_drops_what_names_the_others_slots() {
    let mut graph = two_sites();
    graph.orders.push(SpatialOrder {
        name: "o".into(),
        items: vec!["s.upper_via".into(), "w".into()],
        ..Default::default()
    });
    graph.correspondences[0]
        .pairs
        .push(pair("s.upper_via", "t.lower_via"));
    let stated = vec![
        single(&["s.upper_via"]),
        single(&["s.upper_via", "t.upper_via"]),
        two(&["s.lower_via"], Axis::X),
        ordered("s.lower_via", "su"),
        Stated::SingleCuts(SingleCuts {
            nets: vec!["n".into()],
            why: "every via of the net".into(),
            at: Vec::new(),
        }),
    ];
    let sites = checked(&graph).expect("checked");
    // No site chosen: the graph without sites, as the lowering's base.
    let (base, resolved) = materialized(&sites, &stated, &[], false, None).expect("the base");
    assert!(base.orders.is_empty());
    // The sites left out stay, as the lowering reads the pins that they
    // reach; their items are none of the graph's.
    assert_eq!(
        base.sites
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["s", "t"]
    );
    assert_eq!(base.correspondences[0].pairs.len(), 2);
    assert_eq!(names(&base.nodes), ["su", "sl", "w0", "w1", "tu", "tl"]);
    // A statement whose every `at` is dropped goes with them, as an empty
    // `at` names every via of its nets; one of nets alone stays.
    assert_eq!(resolved.len(), 1);
    let Stated::SingleCuts(c) = &resolved[0] else {
        panic!("single cuts");
    };
    assert!(c.at.is_empty());
    // `t` alone: what names `s`'s slots dropped, `t`'s resolved.
    let (some, resolved) = materialized(
        &sites,
        &stated,
        &[("t".to_string(), "two_vias".to_string())],
        false,
        None,
    )
    .expect("t alone");
    assert!(some.orders.is_empty());
    assert_eq!(
        some.sites
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["s"]
    );
    assert_eq!(
        names(&some.nodes),
        ["su", "sl", "w0", "w1", "tu", "tl", "t.vu", "t.vl"]
    );
    let Stated::SingleCuts(c) = &resolved[0] else {
        panic!("single cuts");
    };
    assert_eq!(c.at, ["t.vu"]);
    assert_eq!(resolved.len(), 2);
}

#[test]
fn materialized_refuses_choices_that_draw_no_graph() {
    let graph = two_sites();
    let sites = checked(&graph).expect("checked");
    let refused = |choices: &[(&str, &str)], stated: &[Stated], complete: bool| {
        let choices: Vec<(String, String)> = choices
            .iter()
            .map(|(s, a)| (s.to_string(), a.to_string()))
            .collect();
        materialized(&sites, stated, &choices, complete, None).expect_err("a refusal")
    };
    assert_eq!(
        refused(&[("x", "aligned")], &[], false),
        "the choice of 'x': names no site of the graph"
    );
    assert_eq!(
        refused(&[("s", "reach")], &[], false),
        "the choice of site 's': 'reach' is no alternative of the site's"
    );
    assert_eq!(
        refused(&[("s", "aligned"), ("s", "aligned")], &[], false),
        "the choice of site 's': comes twice"
    );
    assert_eq!(
        refused(&[("s", "direct")], &[single(&["s.upper_via"])], false),
        "the choice of site 's': site 's''s alternative 'direct' binds no node to the slot \
         's.upper_via', which the graph or a statement names"
    );
    assert_eq!(
        refused(&[("s", "aligned"), ("t", "two_vias")], &[], false),
        "the choice of site 's': 'aligned', whose image under 'c' is 't''s 'aligned', not \
         'two_vias'"
    );
    assert_eq!(
        refused(&[("s", "aligned")], &[], true),
        "the choice of site 't': missing, where a drawing chooses every site's alternative"
    );
    // `materialize`, of a decision's choices, checks the sites first.
    let mut broken = two_sites();
    broken.sites[1].alternatives.clear();
    let mut chosen = Ordered::new();
    chosen.insert("s".to_string(), "aligned".to_string());
    assert_eq!(
        materialize(&broken, &[], &chosen).expect_err("a refusal"),
        "site 't': has no alternatives, of which the lowering chooses one"
    );
    chosen.insert("t".to_string(), "aligned".to_string());
    let (plain, _) = materialize(&two_sites(), &[], &chosen).expect("materialized");
    assert_eq!(names(&plain.nodes).last(), Some(&"t.v"));
}

#[test]
fn checked_validates_envelopes_cover_edges_head_pairs_same_metals_and_unheld() {
    // An alternative's NativeAccess.envelope and CoverEdge.member must name
    // the graph's or the alternative's own items (never unknown or a slot).
    let mut bad_env = one_site();
    bad_env.sites[0].alternatives[0]
        .accesses
        .push(NativeAccess {
            name: "a_env".into(),
            pin: "su".into(),
            landing: "s.v".into(),
            envelope: vec!["missing".into()],
            ..Default::default()
        });
    assert!(
        checked(&bad_env)
            .expect_err("unknown envelope")
            .contains("envelope names 'missing'")
    );

    let mut bad_edge = one_site();
    bad_edge.sites[0].alternatives[0]
        .copper_groups
        .push(CopperGroup {
            name: "cg".into(),
            layer: "m1".into(),
            net: "n".into(),
            members: vec!["s.v".into()],
            covers: vec![CoverRect {
                owner: "s.v".into(),
                left: MessageField::some(CoverEdge {
                    member: "s.upper_via".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
    assert!(
        checked(&bad_edge)
            .expect_err("slot in cover edge")
            .contains("cover edge names the slot 's.upper_via'")
    );

    // SameMetal.members (schematic devices) and HeadPairs.heads (placed gate
    // terminals) live outside the routing namespace, so a private alternative
    // item or slot sharing a name with them does not conflict.
    let mut in_sm = one_site();
    in_sm.same_metals.push(SameMetal {
        name: "sm".into(),
        members: vec!["s.v".into(), "s.upper_via".into()],
        ..Default::default()
    });
    checked(&in_sm).expect("SameMetal members are device names");

    let mut in_hp = one_site();
    in_hp.head_pairs.push(HeadPairs {
        name: "hp".into(),
        heads: vec![pair("s.v", "s.upper_via")],
        ..Default::default()
    });
    checked(&in_hp).expect("HeadPairs heads are placed gate-terminal names");

    // "existing geometry" (`UNHELD`) is reserved across sites, slots, and
    // private alternative nodes and segments.
    let mut unheld_site = one_site();
    unheld_site.sites[0].name = "existing geometry".into();
    assert!(
        checked(&unheld_site)
            .expect_err("site named existing geometry")
            .contains("site 'existing geometry': the name is the lowering's own")
    );

    let mut unheld_slot = one_site();
    unheld_slot.sites[0].slots[0] = "existing geometry".into();
    assert!(
        checked(&unheld_slot)
            .expect_err("slot named existing geometry")
            .contains("slot 'existing geometry': the name is the lowering's own")
    );

    let mut unheld_node = one_site();
    unheld_node.sites[0].alternatives[0].nodes[0] = via("existing geometry", None);
    assert!(
        checked(&unheld_node)
            .expect_err("alt node named existing geometry")
            .contains("node 'existing geometry': the name is the lowering's own")
    );

    let mut unheld_seg = one_site();
    unheld_seg.sites[0].alternatives[0].segments[0].name = "existing geometry".into();
    assert!(
        checked(&unheld_seg)
            .expect_err("alt segment named existing geometry")
            .contains("segment 'existing geometry': the name is the lowering's own")
    );
}

#[test]
fn excluded_catches_layer_asymmetric_release_duplicate_two_cuts_and_distance_or_sided_collapse() {
    let graph = one_site();
    let sites = checked(&graph).expect("checked");

    // Two distinct TwoCuts statements with conflicting axes on the same slot
    // exclude EVERY alternative that binds that slot (both aligned and two_vias).
    let dup_axes = vec![
        two(&["s.upper_via"], Axis::X),
        two(&["s.upper_via"], Axis::Y),
    ];
    assert!(
        sites
            .excluded(0, 0, &dup_axes, None)
            .expect("aligned excluded")
            .contains("conflicting cuts")
    );
    assert!(
        sites
            .excluded(0, 1, &dup_axes, None)
            .expect("two_vias also excluded on conflicting single-slot cuts")
            .contains("conflicting cuts")
    );

    // Asymmetric no_end_pads layer or net scopes on two slots sharing one via
    // exclude aligned while keeping two_vias eligible; matching canonical
    // scopes allow aligned.
    let release_on = |slot: &str, nets: &[&str], layers: &[&str]| {
        Stated::Relaxation(Relaxation {
            kind: Relaxed::NoEndPads,
            nets: nets.iter().map(|s| (*s).to_string()).collect(),
            at: vec![slot.into()],
            layers: layers.iter().map(|s| (*s).to_string()).collect(),
            why: "test".into(),
        })
    };
    let diff_layers = vec![
        release_on("s.upper_via", &[], &["m2"]),
        release_on("s.lower_via", &[], &["m3"]),
    ];
    assert!(
        sites
            .excluded(0, 0, &diff_layers, None)
            .expect("aligned excluded on different layers")
            .contains("different net or layer scopes")
    );
    assert!(sites.excluded(0, 1, &diff_layers, None).is_none());
    let diff_nets = vec![
        release_on("s.upper_via", &["clk"], &["m2"]),
        release_on("s.lower_via", &["data"], &["m2"]),
    ];
    assert!(
        sites
            .excluded(0, 0, &diff_nets, None)
            .expect("aligned excluded on different net filters")
            .contains("different net or layer scopes")
    );
    assert!(sites.excluded(0, 1, &diff_nets, None).is_none());
    let same_layers = vec![
        release_on("s.upper_via", &["clk"], &["m2"]),
        release_on("s.lower_via", &["clk"], &["m2"]),
    ];
    assert!(sites.excluded(0, 0, &same_layers, None).is_none());

    // Stated::Sided collapsing via == other excludes aligned, keeps two_vias.
    let sided = vec![Stated::Sided(Sided {
        via: "s.upper_via".into(),
        layer: "m1".into(),
        other: "s.lower_via".into(),
        relation: Relation::LeftOf,
        shape: None,
    })];
    assert!(
        sites
            .excluded(0, 0, &sided, None)
            .expect("aligned collapses sided")
            .contains("side of one node")
    );
    assert!(sites.excluded(0, 1, &sided, None).is_none());

    // Graph.distances collapsing first == second excludes aligned, keeps two_vias.
    let mut with_dist = one_site();
    with_dist.distances.push(Distance {
        name: "d".into(),
        first: "s.upper_via".into(),
        second: "s.lower_via".into(),
        ..Default::default()
    });
    let dist_sites = checked(&with_dist).expect("checked");
    assert!(
        dist_sites
            .excluded(0, 0, &[], None)
            .expect("aligned collapses distance")
            .contains("distance of one node")
    );
    assert!(dist_sites.excluded(0, 1, &[], None).is_none());
}

#[test]
fn excluded_rejects_non_via_node_for_via_only_statement_slots() {
    // An alternative binding a Junction to a slot named by `two_cuts`,
    // `single_cuts`, `no_end_pads`, or `Sided.via` must be excluded, while an
    // order (which accepts any node kind) still allows it.
    let mut graph = one_site();
    graph.sites[0].alternatives.push(Alternative {
        name: "junction_alt".into(),
        preference_tier: 3,
        nodes: vec![junction("s.j", "m1")],
        segments: vec![segment("s.ju", "su", "s.j"), segment("s.jl", "sl", "s.j")],
        bindings: vec![bind("s.upper_via", "s.j"), bind("s.lower_via", "s.j")],
        ..Default::default()
    });
    let sites = checked(&graph).expect("checked");
    let j_alt = 3;
    for (label, stmt) in [
        ("two_cuts", two(&["s.upper_via"], Axis::X)),
        ("single_cuts", single(&["s.upper_via"])),
        ("no_end_pads", released(&["s.upper_via", "s.lower_via"])),
        (
            "sided.via",
            Stated::Sided(Sided {
                via: "s.upper_via".into(),
                layer: "m1".into(),
                other: "w0".into(),
                relation: Relation::LeftOf,
                shape: None,
            }),
        ),
    ] {
        let why = sites
            .excluded(0, j_alt, &[stmt], None)
            .unwrap_or_else(|| panic!("{label} must exclude junction_alt"));
        assert!(
            why.contains("requires to be a via"),
            "{label}: unexpected exclusion reason: {why}"
        );
    }
    // An order accepts non-via nodes, so junction_alt remains eligible.
    let order = ordered("s.upper_via", "w0");
    assert!(sites.excluded(0, j_alt, &[order], None).is_none());
}

#[test]
fn materialized_drops_site_supplied_empty_correspondences_and_keeps_base_empty_ones() {
    // A correspondence whose pairs come solely from SiteImages becomes empty
    // when both sites choose the via-free `direct` alternative (no internal
    // node pairs). Complete materialization drops that correspondence so the
    // plain graph draws cleanly, while a base-empty correspondence with no
    // site links stays empty so downstream refuses it.
    let mut graph = two_sites();
    graph.correspondences[0].pairs.clear();
    graph.correspondences.push(Correspondence {
        name: "unrelated_empty".into(),
        ..Default::default()
    });
    let sites = checked(&graph).expect("checked");
    let choices = [
        ("s".to_string(), "direct".to_string()),
        ("t".to_string(), "direct".to_string()),
    ];
    let (plain, _) = materialized(&sites, &[], &choices, true, None).expect("materialized");
    let names: Vec<&str> = plain
        .correspondences
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["unrelated_empty"]);
    assert!(plain.correspondences[0].pairs.is_empty());

    // Choosing `aligned` populates `c`'s pairs, keeping both correspondences.
    let aligned = [
        ("s".to_string(), "aligned".to_string()),
        ("t".to_string(), "aligned".to_string()),
    ];
    let (plain_aligned, _) = materialized(&sites, &[], &aligned, true, None).expect("materialized");
    assert_eq!(plain_aligned.correspondences.len(), 2);
    assert_eq!(plain_aligned.correspondences[0].name, "c");
    assert_eq!(plain_aligned.correspondences[0].pairs.len(), 1);
}

#[test]
fn checked_refuses_base_references_to_private_alternative_items_and_object_shadowing() {
    // Base segment naming a private alternative node (`s.v`) directly must be
    // rejected rather than becoming valid when that alternative is chosen.
    let mut bad_seg = one_site();
    bad_seg.segments.push(segment("sneaky", "su", "s.v"));
    assert!(
        checked(&bad_seg)
            .expect_err("base segment naming private alternative node")
            .contains("private item")
    );

    // Base order naming a private alternative node (`s.v`) directly must be
    // rejected too (must reference slots instead).
    let mut bad_order = one_site();
    bad_order.orders.push(SpatialOrder {
        name: "o".into(),
        items: vec!["s.v".into(), "w0".into()],
        ..Default::default()
    });
    assert!(
        checked(&bad_order)
            .expect_err("base order naming private alternative node")
            .contains("private item")
    );

    // Statement naming a private alternative node directly is rejected at
    // materialization.
    let ok_graph = one_site();
    let sites = checked(&ok_graph).expect("checked");
    assert!(
        materialized(
            &sites,
            &[single(&["s.v"])],
            &[("s".into(), "aligned".into())],
            true,
            None,
        )
        .expect_err("statement naming private node")
        .contains("private item")
    );

    // Placed object shadowing a slot, site, or private alternative item is rejected.
    assert!(
        sites
            .objects_checked(["s.upper_via"])
            .expect_err("slot shadowing object")
            .contains("shadows placed object")
    );
    assert!(
        sites
            .objects_checked(["s"])
            .expect_err("site shadowing object")
            .contains("collides with placed object")
    );
    assert!(
        sites
            .objects_checked(["s.v"])
            .expect_err("private item shadowing object")
            .contains("collides with placed object")
    );
    assert!(sites.objects_checked(["row.m0"]).is_ok());
}

#[test]
fn excluded_compares_effective_no_end_pads_on_via_net_and_stack() {
    let graph = one_site();
    let sites = checked(&graph).expect("checked");
    let metals: Vec<String> = ["m1", "m2", "m3"].map(String::from).to_vec();
    let cut_m1: Vec<String> = vec!["m1".into()];
    let cut_m2: Vec<String> = vec!["m2".into()];
    let ctx = ReleaseContext {
        cuts: vec![(&cut_m1, "m2"), (&cut_m2, "m3")],
        metals: &metals,
        pin_nets: HashMap::from([("su", "tail"), ("sl", "tail")]),
    };
    let release = |at: &[&str], nets: &[&str], layers: &[&str]| {
        Stated::Relaxation(Relaxation {
            kind: Relaxed::NoEndPads,
            nets: nets.iter().map(|s| (*s).to_string()).collect(),
            layers: layers.iter().map(|s| (*s).to_string()).collect(),
            at: at.iter().map(|s| (*s).to_string()).collect(),
            why: "test".into(),
        })
    };

    // Out-of-stack release (`m3` on an `m1`-`m2` via) on one slot leaves
    // effective releases equal (`{}` == `{}`), so `aligned` stays eligible.
    let out_of_stack = [release(&["s.upper_via"], &[], &["m3"])];
    assert_eq!(sites.excluded(0, 0, &out_of_stack, Some(&ctx)), None);
    // `direct` still fails because `s.upper_via` is named in `no_end_pads.at`.
    assert!(sites.excluded(0, 2, &out_of_stack, Some(&ctx)).is_some());

    // Other-net release on one slot also leaves effective releases equal.
    let other_net = [release(&["s.upper_via"], &["vdd"], &["m2"])];
    assert_eq!(sites.excluded(0, 0, &other_net, Some(&ctx)), None);

    // Explicit `["m1", "m2"]` vs empty layers (all stack metals) are equal.
    let equivalent = [
        release(&["s.upper_via"], &[], &[]),
        release(&["s.lower_via"], &["tail"], &["m1", "m2"]),
    ];
    assert_eq!(sites.excluded(0, 0, &equivalent, Some(&ctx)), None);

    // Global (`at`-empty) release on `m2` + slot release on `m2` leaves both
    // slots effectively releasing `{"m2"}`.
    let global_same = [
        release(&[], &["tail"], &["m2"]),
        release(&["s.upper_via"], &[], &["m2"]),
    ];
    assert_eq!(sites.excluded(0, 0, &global_same, Some(&ctx)), None);

    // Different effective in-stack layers still exclude `aligned` and allow
    // `two_vias`.
    for stated in [
        vec![release(&["s.upper_via"], &[], &["m2"])],
        vec![
            release(&["s.upper_via"], &[], &["m1"]),
            release(&["s.lower_via"], &[], &["m2"]),
        ],
        vec![
            release(&[], &["tail"], &["m1"]),
            release(&["s.upper_via"], &[], &["m2"]),
        ],
    ] {
        assert!(
            sites
                .excluded(0, 0, &stated, Some(&ctx))
                .expect("aligned excluded")
                .contains("different net or layer scopes")
        );
        assert_eq!(sites.excluded(0, 1, &stated, Some(&ctx)), None);
    }

    // Export-backed net inference (no placed pin nets) also resolves the net.
    let mut exported_graph = one_site();
    exported_graph.exports.push(Export {
        net: "tail".into(),
        segment: "w".into(),
        ..Default::default()
    });
    let exported_sites = checked(&exported_graph).expect("checked");
    let no_pins = ReleaseContext {
        cuts: ctx.cuts.clone(),
        metals: ctx.metals,
        pin_nets: HashMap::new(),
    };
    assert_eq!(
        exported_sites.excluded(0, 0, &other_net, Some(&no_pins)),
        None
    );
    assert!(
        exported_sites
            .excluded(
                0,
                0,
                &[release(&["s.upper_via"], &["tail"], &["m2"])],
                Some(&no_pins)
            )
            .is_some()
    );
}
