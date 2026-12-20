// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide` top-level entry helpers (`site_nets` and
//! `fallback_targets`).

use super::*;
use crate::tests::request_testing::{pin, request, rich, segment, via};
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Alternative, Site};

#[test]
fn site_nets_collects_only_base_nets_touched_by_site_alternatives() {
    let mut m = rich("sky130A");
    let g = m.graph.get_or_insert_default();
    g.orders.clear();
    g.widths.clear();
    // Pick two pins on distinct nets from the rich sky130A fixture.
    let first_pin = m.pins[0].name.clone();
    let first_net = m.pins[0].shape.net.clone();
    let other_pin = m
        .pins
        .iter()
        .find(|p| p.shape.net != first_net)
        .expect("a second net in rich fixture")
        .name
        .clone();
    g.nodes.clear();
    g.segments.clear();
    g.nodes.push(pin("p_used", &first_pin, NativeArea::OFF));
    g.nodes
        .push(via("v_used", "m1", "m2", Some("p_used"), None));
    g.nodes.push(pin("p_unused", &other_pin, NativeArea::OFF));
    g.nodes
        .push(via("v_unused", "m1", "m2", Some("p_unused"), None));
    g.sites.push(Site {
        name: "s0".into(),
        family: "f".into(),
        alternatives: vec![Alternative {
            name: "a0".into(),
            nodes: vec![via("v_priv", "m1", "m2", None, None)],
            segments: vec![segment(
                "s0.seg",
                "m2",
                "v_used",
                "v_priv",
                Direction::RIGHT,
                0,
                false,
            )],
            ..Default::default()
        }],
        ..Default::default()
    });

    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("tech");
    let site_info = sites::checked(&req.graph).expect("sites");
    let mut base = req.graph.clone();
    base.sites.clear();
    let nets = site_nets(&req, &base, &site_info, &tech).expect("site_nets");
    assert_eq!(nets, BTreeSet::from([first_net]));
}

#[test]
fn fallback_targets_respects_only_filter_for_nets_and_known_vias() {
    let mut m = rich("sky130A");
    m.graph.get_or_insert_default().orders.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("tech");

    let (all_targets, _) = fallback_targets(&req, &req.graph, &tech, None).expect("all targets");
    assert!(
        !all_targets.is_empty(),
        "rich sky130A fixture should have at least one fallback target"
    );
    let first_via = all_targets.iter().next().unwrap().0.clone();

    // Filtering with `known` containing `first_via` excludes it.
    let read = reading::read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech).unwrap();
    let all_nets: BTreeSet<String> = read.nets.iter().map(|(_, n)| n.clone()).collect();
    let known = BTreeSet::from([first_via.clone()]);
    let (filtered, _) = fallback_targets(&req, &req.graph, &tech, Some((&all_nets, &known)))
        .expect("filtered targets");
    assert!(!filtered.contains_key(first_via.as_str()));

    // Filtering with an empty net set yields empty targets.
    let no_nets = BTreeSet::new();
    let (none, _) = fallback_targets(&req, &req.graph, &tech, Some((&no_nets, &BTreeSet::new())))
        .expect("empty net filter");
    assert!(none.is_empty());
}
