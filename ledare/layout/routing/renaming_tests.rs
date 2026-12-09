// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for the pure-proto renaming helpers in `renaming.rs`.

use std::collections::{BTreeMap, BTreeSet};

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect, RelaxationStatement};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as Node;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Ordered, Sided, Statement, TwoCuts, ordered, two_cuts};

use crate::{
    node_name, renamed_statements, reversed_names, reversed_names_avoiding, reversing,
    reversing_keeping_labels, reversing_with,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn pin_node(name: &str, source: &str) -> graph::Node {
    graph::Node {
        kind: Some(Node::Pin(Box::new(graph::Pin {
            name: name.into(),
            source: source.into(),
            native_area: graph::pin::NativeArea::OFF.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn junction_node(name: &str, layer: &str) -> graph::Node {
    graph::Node {
        kind: Some(Node::Junction(Box::new(graph::Junction {
            name: name.into(),
            layer: layer.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via_node(name: &str, at: Option<&str>, on: Option<(&str, &str)>) -> graph::Node {
    graph::Node {
        kind: Some(Node::Via(Box::new(graph::Via {
            name: name.into(),
            bottom: "m1".into(),
            top: "m2".into(),
            at: at.map(str::to_string),
            on: match on {
                Some((first, second)) => MessageField::some(graph::Landing {
                    first: first.into(),
                    second: second.into(),
                    ..Default::default()
                }),
                None => MessageField::none(),
            },
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn boundary_node(name: &str, layer: &str) -> graph::Node {
    graph::Node {
        kind: Some(Node::Boundary(Box::new(graph::Boundary {
            name: name.into(),
            layer: layer.into(),
            side: graph::boundary::Side::RIGHT.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn reversed_names_reverses_lexicographic_order_across_all_graph_and_object_names() {
    let graph = graph::Graph {
        nodes: vec![
            pin_node("a", "row.M1.g"),
            junction_node("j", "m1"),
            via_node("v", Some("a"), Some(("a", "j"))),
            boundary_node("z_edge", "m2"),
        ],
        segments: vec![graph::Segment {
            name: "s".into(),
            layer: "m1".into(),
            start: "a".into(),
            end: "j".into(),
            direction: graph::segment::Direction::RIGHT.into(),
            ..Default::default()
        }],
        orders: vec![graph::SpatialOrder {
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["a".into(), "row.top".into()],
            ..Default::default()
        }],
        exports: vec![graph::Export {
            net: "out".into(),
            segment: "s".into(),
            parts: vec!["a".into()],
            ..Default::default()
        }],
        correspondences: vec![graph::Correspondence {
            name: "mirror".into(),
            pairs: vec![graph::Pair {
                first: "a".into(),
                second: "j".into(),
                ..Default::default()
            }],
            about: MessageField::some(graph::Pair {
                first: "a".into(),
                second: "j".into(),
                ..Default::default()
            }),
            transform: graph::correspondence::Transform::MIRROR_X.into(),
            ..Default::default()
        }],
        accesses: vec![graph::NativeAccess {
            name: "acc".into(),
            pin: "a".into(),
            landing: "v".into(),
            side: graph::native_access::Side::UP.into(),
            envelope: vec!["v".into()],
            ..Default::default()
        }],
        spacings: vec![graph::Spacing {
            name: "sp".into(),
            a: vec!["x".into()],
            b: vec!["y".into()],
            times: 2,
            label: "sp label".into(),
            ..Default::default()
        }],
        widths: vec![graph::Width {
            name: "wd".into(),
            nets: vec!["x".into()],
            nm: 400,
            label: "wd label".into(),
            ..Default::default()
        }],
        same_metals: vec![graph::SameMetal {
            name: "sm".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::NONE.into(),
            ..Default::default()
        }],
        withins: vec![graph::Within {
            name: "in_box".into(),
            item: "v".into(),
            object: "row.top".into(),
            end: graph::within::End::RIGHT.into(),
            label: "v in row.top".into(),
            ..Default::default()
        }],
        distances: vec![graph::Distance {
            name: "dist".into(),
            first: "v".into(),
            second: "s".into(),
            most: 500,
            label: "dist label".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let objects = vec![placed::Object {
        name: "row.top".into(),
        rect: MessageField::some(rect(0, 0, 100, 100)),
        layers: vec!["m1".into()],
        row: "top".into(),
        role: placed::object::Role::BOUND.into(),
        ..Default::default()
    }];

    let map = reversed_names(&graph, &objects);
    let keys: Vec<&String> = map.keys().collect();
    for i in 0..keys.len() {
        for j in (i + 1)..keys.len() {
            assert!(
                keys[i] < keys[j] && map[keys[i]] > map[keys[j]],
                "{} -> {}, {} -> {}",
                keys[i],
                map[keys[i]],
                keys[j],
                map[keys[j]]
            );
        }
    }
    assert_eq!(map[keys.last().copied().unwrap()], "n000001");

    let (renamed, renamed_objects) = reversing(&graph, &objects);
    assert_eq!(renamed_objects.len(), 1);
    assert_eq!(renamed_objects[0].name, map["row.top"]);
    assert_eq!(renamed_objects[0].row, "top");
    assert_eq!(renamed_objects[0].layers, vec!["m1"]);

    // Pins keep their native source.
    let Some(Node::Pin(pin)) = &renamed.nodes[0].kind else {
        panic!("expected pin");
    };
    assert_eq!(pin.name, map["a"]);
    assert_eq!(pin.source, "row.M1.g");

    // Via references (`at` and `on`), exports, correspondences, and accesses
    // all remap consistently.
    let Some(Node::Via(via)) = &renamed.nodes[2].kind else {
        panic!("expected via");
    };
    assert_eq!(via.name, map["v"]);
    assert_eq!(via.at.as_deref(), Some(map["a"].as_str()));
    let on = via.on.as_option().expect("landing");
    assert_eq!(on.first, map["a"]);
    assert_eq!(on.second, map["j"]);

    assert_eq!(node_name(&renamed.nodes[3]), map["z_edge"]);
    assert_eq!(renamed.exports[0].net, "out");
    assert_eq!(renamed.exports[0].segment, map["s"]);
    assert_eq!(renamed.exports[0].parts, vec![map["a"].clone()]);
    assert_eq!(renamed.correspondences[0].name, map["mirror"]);
    assert_eq!(renamed.correspondences[0].pairs[0].first, map["a"]);
    assert_eq!(renamed.correspondences[0].pairs[0].second, map["j"]);
    assert_eq!(
        renamed.correspondences[0].about.as_option().unwrap().first,
        map["a"]
    );
    assert_eq!(renamed.accesses[0].name, map["acc"]);
    assert_eq!(renamed.accesses[0].pin, map["a"]);
    assert_eq!(renamed.accesses[0].landing, map["v"]);
    assert_eq!(renamed.accesses[0].envelope, vec![map["v"].clone()]);

    // Labels on spacings, widths, withins, and distances are cleared.
    assert_eq!(renamed.spacings[0].label, "");
    assert_eq!(renamed.widths[0].label, "");
    assert_eq!(renamed.withins[0].label, "");
    assert_eq!(renamed.distances[0].label, "");
    // SameMetal keeps device members untouched.
    assert_eq!(renamed.same_metals[0].members, vec!["M1", "M2"]);
}

#[test]
fn reversing_with_leaves_unknown_references_and_unset_nodes_untouched() {
    let graph = graph::Graph {
        nodes: vec![graph::Node::default(), pin_node("a", "src")],
        segments: vec![graph::Segment {
            name: "s".into(),
            layer: "m1".into(),
            start: "a".into(),
            end: "missing_node".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let map = BTreeMap::from([
        ("a".to_string(), "n000002".to_string()),
        ("s".to_string(), "n000001".to_string()),
    ]);
    let (renamed, objects) = reversing_with(&graph, &[], &map);
    assert!(objects.is_empty());
    assert!(renamed.nodes[0].kind.is_none());
    assert_eq!(node_name(&renamed.nodes[1]), "n000002");
    assert_eq!(renamed.segments[0].name, "n000001");
    assert_eq!(renamed.segments[0].start, "n000002");
    assert_eq!(renamed.segments[0].end, "missing_node");
}

#[test]
fn renamed_statements_renames_all_five_routing_statement_kinds() {
    let single_whole = Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["vdd".into()],
                why: Some("whole".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let single_at = Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["a".into()],
                why: Some("at".into()),
                at: vec!["vp".into(), "vq".into()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let two_cuts = Statement {
        kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
            at: vec!["vp".into(), "vq".into()],
            along: two_cuts::Axis::X.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let no_end_pads = Statement {
        kind: Some(Stated::NoEndPads(Box::new(RelaxationStatement {
            nets: vec!["a".into()],
            layers: vec!["m2".into()],
            why: "tight".into(),
            at: vec!["vp".into(), "vq".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let order = Statement {
        kind: Some(Stated::Ordered(Box::new(Ordered {
            first: "vp".into(),
            second: "row.top".into(),
            relation: ordered::Relation::LEFT_OF.into(),
            layers: vec!["m2".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let sided = Statement {
        kind: Some(Stated::Sided(Box::new(Sided {
            via: "vq".into(),
            other: "existing geometry".into(),
            relation: ordered::Relation::ABOVE.into(),
            layer: "m2".into(),
            shape: Some(1),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let sided_object = Statement {
        kind: Some(Stated::Sided(Box::new(Sided {
            via: "vp".into(),
            other: "row.top".into(),
            relation: ordered::Relation::RIGHT_OF.into(),
            layer: "m1".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let spaced = Statement {
        kind: Some(Stated::Spaced(Box::default())),
        ..Default::default()
    };

    let map = BTreeMap::from([("row.top", "n000003"), ("vp", "n000002"), ("vq", "n000001")]);
    let out = renamed_statements(
        &[
            single_whole.clone(),
            single_at,
            two_cuts,
            no_end_pads,
            order,
            sided,
            sided_object,
            spaced.clone(),
        ],
        |old| map.get(old).copied().unwrap_or(old).to_string(),
    );

    assert_eq!(out[0], single_whole);
    let Some(Stated::SingleCuts(sc)) = &out[1].kind else {
        panic!("SingleCuts");
    };
    assert_eq!(sc.at, vec!["n000001", "n000002"]);

    let Some(Stated::TwoCuts(tc)) = &out[2].kind else {
        panic!("TwoCuts");
    };
    assert_eq!(tc.at, vec!["n000001", "n000002"]);

    let Some(Stated::NoEndPads(nep)) = &out[3].kind else {
        panic!("NoEndPads");
    };
    assert_eq!(nep.at, vec!["n000001", "n000002"]);

    let Some(Stated::Ordered(ord)) = &out[4].kind else {
        panic!("Ordered");
    };
    assert_eq!(ord.first, "n000002");
    assert_eq!(ord.second, "n000003");
    assert_eq!(ord.layers, vec!["m2"]);

    let Some(Stated::Sided(s0)) = &out[5].kind else {
        panic!("Sided");
    };
    assert_eq!(s0.via, "n000001");
    assert_eq!(s0.other, "existing geometry");
    assert_eq!(s0.shape, Some(1));

    let Some(Stated::Sided(s1)) = &out[6].kind else {
        panic!("Sided");
    };
    assert_eq!(s1.via, "n000002");
    assert_eq!(s1.other, "n000003");

    assert_eq!(out[7], spaced);
}

#[test]
fn reversed_names_avoiding_skips_avoided_names_and_kept_text_substrings() {
    let g = graph::Graph {
        nodes: vec![
            pin_node("a", "pin_a"),
            junction_node("b", "m1"),
            via_node("c", None, None),
        ],
        ..Default::default()
    };
    // Without collisions, matches `reversed_names` exactly.
    let clean = reversed_names_avoiding(&g, &[], &BTreeSet::new(), &[]);
    assert_eq!(clean, reversed_names(&g, &[]));
    assert_eq!(clean["a"], "n000003");
    assert_eq!(clean["b"], "n000002");
    assert_eq!(clean["c"], "n000001");

    // Avoiding "n000002" (e.g. an absent statement target) and keeping text
    // mentioning "n000005" shifts the contiguous range twice: 1..=3 collides
    // with "n000002", 4..=6 collides with kept text containing "n000005", so
    // 7..=9 is chosen while reversing lexicographical order.
    let avoid = BTreeSet::from(["n000002".to_string()]);
    let kept = vec!["author label mentioning n000005 inside".to_string()];
    let shifted = reversed_names_avoiding(&g, &[], &avoid, &kept);
    assert_eq!(shifted["a"], "n000009");
    assert_eq!(shifted["b"], "n000008");
    assert_eq!(shifted["c"], "n000007");
    assert!(shifted["c"] < shifted["b"] && shifted["b"] < shifted["a"]);
}

#[test]
fn reversing_keeping_labels_preserves_diagnostic_labels() {
    let g = graph::Graph {
        nodes: vec![pin_node("a", "src_a"), via_node("b", Some("a"), None)],
        spacings: vec![graph::Spacing {
            name: "sp".into(),
            a: vec!["net_a".into()],
            b: vec!["net_b".into()],
            times: 2,
            label: "keep spacing".into(),
            ..Default::default()
        }],
        widths: vec![graph::Width {
            name: "wd".into(),
            nets: vec!["net_a".into()],
            nm: 400,
            label: "keep width".into(),
            ..Default::default()
        }],
        withins: vec![graph::Within {
            name: "wi".into(),
            item: "b".into(),
            object: "obj".into(),
            label: "keep within".into(),
            ..Default::default()
        }],
        distances: vec![graph::Distance {
            name: "di".into(),
            first: "a".into(),
            second: "b".into(),
            most: 500,
            label: "keep distance".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let objects = vec![placed::Object {
        name: "obj".into(),
        rect: MessageField::some(rect(0, 0, 100, 100)),
        ..Default::default()
    }];
    let names = reversed_names(&g, &objects);
    let (dropped, _) = reversing_with(&g, &objects, &names);
    assert_eq!(dropped.spacings[0].label, "");
    assert_eq!(dropped.widths[0].label, "");
    assert_eq!(dropped.withins[0].label, "");
    assert_eq!(dropped.distances[0].label, "");

    let (kept, renamed_objects) = reversing_keeping_labels(&g, &objects, &names);
    assert_eq!(kept.spacings[0].name, names["sp"]);
    assert_eq!(kept.spacings[0].label, "keep spacing");
    assert_eq!(kept.widths[0].name, names["wd"]);
    assert_eq!(kept.widths[0].label, "keep width");
    assert_eq!(kept.withins[0].name, names["wi"]);
    assert_eq!(kept.withins[0].label, "keep within");
    assert_eq!(kept.distances[0].name, names["di"]);
    assert_eq!(kept.distances[0].label, "keep distance");
    assert_eq!(renamed_objects[0].name, names["obj"]);
}

#[test]
fn reversing_renames_a_copper_group_and_every_member_that_it_names() {
    let edge = |member: &str, side: graph::cover_edge::Side| graph::CoverEdge {
        member: member.into(),
        side: side.into(),
        ..Default::default()
    };
    let landing = {
        let mut node = via_node("v", None, Some(("j", "k")));
        if let Some(Node::Via(v)) = &mut node.kind {
            v.on.get_or_insert_default().layer = "m2".into();
        }
        node
    };
    let graph = graph::Graph {
        nodes: vec![
            junction_node("j", "m2"),
            junction_node("k", "m2"),
            landing,
            junction_node("t", "m1"),
        ],
        segments: vec![graph::Segment {
            name: "w".into(),
            layer: "m2".into(),
            start: "j".into(),
            end: "k".into(),
            end_overhang: true,
            ..Default::default()
        }],
        copper_groups: vec![graph::CopperGroup {
            name: "g".into(),
            net: "x".into(),
            layer: "m2".into(),
            members: vec!["w".into(), "v".into()],
            covers: vec![graph::CoverRect {
                owner: "t".into(),
                left: MessageField::some(edge("w", graph::cover_edge::Side::LEFT)),
                bottom: MessageField::some(edge("v", graph::cover_edge::Side::BOTTOM)),
                right: MessageField::some(edge("v", graph::cover_edge::Side::RIGHT)),
                top: MessageField::some(edge("w", graph::cover_edge::Side::TOP)),
                ..Default::default()
            }],
            area_waived: vec!["w".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let names = reversed_names(&graph, &[]);
    // The group's name is a routing name of its own; its members are the
    // nodes' and segments'.
    assert_eq!(
        names.keys().cloned().collect::<Vec<_>>(),
        ["g", "j", "k", "t", "v", "w"]
    );
    let name = |old: &str| names[old].clone();
    let (renamed, _) = reversing(&graph, &[]);
    let group = &renamed.copper_groups[0];
    assert_eq!(group.name, name("g"));
    assert_eq!((group.net.as_str(), group.layer.as_str()), ("x", "m2"));
    assert_eq!(group.members, [name("w"), name("v")]);
    assert_eq!(group.area_waived, [name("w")]);
    let cover = &group.covers[0];
    assert_eq!(cover.owner, name("t"));
    let members: Vec<&str> = [&cover.left, &cover.bottom, &cover.right, &cover.top]
        .iter()
        .map(|e| e.as_option().expect("an edge").member.as_str())
        .collect();
    assert_eq!(members, [name("w"), name("v"), name("v"), name("w")]);
    // A landing's layer and a segment's overhang are no names: kept.
    let Some(Node::Via(v)) = &renamed.nodes[2].kind else {
        panic!("a via");
    };
    let on = v.on.as_option().expect("a landing");
    assert_eq!(
        (on.first.as_str(), on.second.as_str(), on.layer.as_str()),
        (name("j").as_str(), name("k").as_str(), "m2")
    );
    assert!(renamed.segments[0].end_overhang);
}

#[test]
fn reversing_renames_a_site_its_slots_and_its_alternatives_names_but_not_theirs() {
    let pin = |name: &str| graph::Node {
        kind: Some(Node::Pin(Box::new(graph::Pin {
            name: name.into(),
            source: format!("{name}.source"),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let segment = |name: &str, start: &str, end: &str| graph::Segment {
        name: name.into(),
        layer: "m1".into(),
        start: start.into(),
        end: end.into(),
        ..Default::default()
    };
    let pair = |first: &str, second: &str| graph::Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    };
    let alternative = |prefix: &str| graph::Alternative {
        name: "shared".into(),
        nodes: vec![via_node(&format!("{prefix}v"), None, Some(("j", "k")))],
        segments: vec![segment(&format!("{prefix}e"), "p", &format!("{prefix}v"))],
        accesses: vec![graph::NativeAccess {
            name: format!("{prefix}a"),
            pin: "p".into(),
            landing: format!("{prefix}v"),
            envelope: vec!["o".into()],
            ..Default::default()
        }],
        copper_groups: vec![graph::CopperGroup {
            name: format!("{prefix}g"),
            members: vec![format!("{prefix}e"), format!("{prefix}v")],
            area_waived: vec![format!("{prefix}e")],
            ..Default::default()
        }],
        bindings: vec![graph::SlotBinding {
            slot: format!("{prefix}slot"),
            node: format!("{prefix}v"),
            ..Default::default()
        }],
        ..Default::default()
    };
    let site = |name: &str, prefix: &str, image: &str, other: &str| graph::Site {
        name: name.into(),
        family: "family".into(),
        slots: vec![format!("{prefix}slot")],
        alternatives: vec![alternative(prefix)],
        images: vec![graph::SiteImage {
            correspondence: "c".into(),
            site: image.into(),
            alternatives: vec![graph::AlternativeImage {
                alternative: "shared".into(),
                image: "shared".into(),
                nodes: vec![pair(&format!("{prefix}v"), &format!("{other}v"))],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = graph::Graph {
        nodes: vec![pin("p"), junction_node("j", "m2"), junction_node("k", "m2")],
        segments: vec![segment("w", "j", "k")],
        correspondences: vec![graph::Correspondence {
            name: "c".into(),
            ..Default::default()
        }],
        sites: vec![site("s", "a", "t", "b"), site("t", "b", "s", "a")],
        orders: vec![graph::SpatialOrder {
            items: vec!["aslot".into(), "w".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let names = reversed_names(&graph, &[]);
    // Each site, slot and alternative's node, segment, access and group is
    // a routing name; the alternatives' own names are not.
    for kept in [
        "s", "t", "aslot", "bslot", "av", "bv", "ae", "be", "aa", "ba", "ag", "bg",
    ] {
        assert!(names.contains_key(kept), "{kept} renamed");
    }
    assert!(!names.contains_key("shared"));
    let name = |old: &str| names[old].clone();
    let (renamed, _) = reversing(&graph, &[]);
    let site = &renamed.sites[0];
    assert_eq!(site.name, name("s"));
    assert_eq!(site.family, "family");
    assert_eq!(site.slots, [name("aslot")]);
    let alternative = &site.alternatives[0];
    assert_eq!(alternative.name, "shared");
    let Some(Node::Via(v)) = &alternative.nodes[0].kind else {
        panic!("a via");
    };
    let on = v.on.as_option().expect("a landing");
    assert_eq!(
        (v.name.as_str(), on.first.as_str(), on.second.as_str()),
        (name("av").as_str(), name("j").as_str(), name("k").as_str())
    );
    let s = &alternative.segments[0];
    assert_eq!(
        (s.name.as_str(), s.start.as_str(), s.end.as_str()),
        (name("ae").as_str(), name("p").as_str(), name("av").as_str())
    );
    let a = &alternative.accesses[0];
    assert_eq!(
        (a.name.as_str(), a.pin.as_str(), a.landing.as_str()),
        (name("aa").as_str(), name("p").as_str(), name("av").as_str())
    );
    let g = &alternative.copper_groups[0];
    assert_eq!(g.name, name("ag"));
    assert_eq!(g.members, [name("ae"), name("av")]);
    assert_eq!(g.area_waived, [name("ae")]);
    let b = &alternative.bindings[0];
    assert_eq!(
        (b.slot.clone(), b.node.clone()),
        (name("aslot"), name("av"))
    );
    let image = &site.images[0];
    assert_eq!(
        (image.correspondence.as_str(), image.site.as_str()),
        (name("c").as_str(), name("t").as_str())
    );
    let mapped = &image.alternatives[0];
    assert_eq!(
        (mapped.alternative.as_str(), mapped.image.as_str()),
        ("shared", "shared")
    );
    assert_eq!(
        (
            mapped.nodes[0].first.clone(),
            mapped.nodes[0].second.clone()
        ),
        (name("av"), name("bv"))
    );
    // An order may name a slot, which is renamed as the slot is.
    assert_eq!(renamed.orders[0].items, [name("aslot"), name("w")]);
}
