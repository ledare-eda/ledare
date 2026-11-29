// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering draws a graph the same whatever its objects are called
//! (renaming_cases): each of segment_cases' specimens' programs, and
//! three_vias' mirrored pads with their vias stated at one cut, lowered on
//! rows placed afresh, with its names and with their order reversed
//! (`reversing`), each applied by the drawing's own `applied`, draw the
//! same cell and the same points, renamed, and find the same vias of the
//! statements, renamed; and `reversing` and `renamed_statements` rename
//! what routing/renaming.py's did (renaming_test.py's `ReversingTest` and
//! `StatementsTest`); and every request of the drawing's cases of rows,
//! its every name and net renamed, lowers the same.
//!
//! What these don't hold: the solve's tie order. Its tie list sorted by
//! name, so that a renaming would reorder it, changes none of these cases'
//! results, of every first request of the cases of rows nor of the
//! specimens'. framework_tests' StrongARM relabeling test
//! (strongarm_stick_test.py's `StrongArmNamesTest`) catches that: it draws
//! the StrongARM with its diagram's labels reversed through the drawing
//! program and compares the finished cells' fingerprints.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{Message, MessageField};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as Node;
use lowering_cases::drawn;
use lowering_cases::request_testing::{pin, rect, segment, via};
use placed_rust_proto::ledare::rows as placed;
use renaming_cases::{
    Lowered, Names, Summary, lowered_both, lowered_renamed, named_back, node_name,
    renamed_statements, reversing, summary, vias_found,
};
use rows_cases::points;
use rows_cases::segment_cases::{Kind, prepare, prepare_stated, program, three_vias};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn fingerprint(lowered: &Lowered) -> String {
    cell_library::fingerprint(&lowered.cell.encode_to_vec(), &[]).expect("a fingerprint")
}

/// What the renamed lowering gave, its names by those that it renamed, is
/// what the first gave, as the raw result holds it: its points, its shapes
/// with whether each is a relaxed strip, its rooms and the vias and cuts
/// that it found and kept (`summary`), which the cell's fingerprint misses
/// in part, as applying a drawing drops a strip's mark and keeps the rooms
/// outside the cell.
fn same_result(named: &Lowered, renamed: &Lowered, new: &BTreeMap<String, String>) {
    let names = Names {
        graph: new.clone(),
        nets: BTreeMap::new(),
    };
    assert_eq!(
        summary(&renamed.result, |s| named_back(s, &names)),
        summary(&named.result, |s| s.to_string())
    );
}

/// Each node's point that `renamed` drew is the one that `named` drew of
/// the node that it renames, and it drew no other.
fn same_points(named: &Lowered, renamed: &Lowered, new: &BTreeMap<String, String>) {
    let before = points(drawn(&named.result));
    let after = points(drawn(&renamed.result));
    let renamed_before: BTreeMap<String, (i64, i64)> = before
        .into_iter()
        .map(|(name, at)| (new.get(&name).cloned().unwrap_or(name), at))
        .collect();
    assert_eq!(after, renamed_before);
}

/// Every specimen's program, lowered with its names and with their order
/// reversed on rows placed afresh, draws the same cell and the same points,
/// renamed, on both PDKs.
#[test]
fn every_specimen_draws_the_same_whatever_its_objects_are_called() {
    for pdk in PDKS {
        for kind in [Kind::Bend, Kind::Transition, Kind::Branch, Kind::Dogleg] {
            let (named, renamed, new) =
                lowered_both(|| prepare(pdk, kind), &program(kind), &[], true);
            assert_eq!(
                fingerprint(&renamed),
                fingerprint(&named),
                "{pdk}, {kind:?}"
            );
            same_points(&named, &renamed, &new);
            same_result(&named, &renamed, &new);
        }
    }
}

fn single_cuts(at: &[&str]) -> Statement {
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["link".into()],
                why: Some("the test's subject".into()),
                at: at.iter().map(|&a| a.into()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// three_vias' mirrored pads, whose vias, each the other's image, a second
/// cut's pad fits neither way, stated at one cut: the two lowerings find
/// the same vias of the statement, renamed, and draw the same; with the
/// statement left as it was, the renamed lowering finds none of them, and
/// draws the same, as the vias draw the same either way, which is why
/// `fingerprints` held the vias found.
#[test]
fn the_vias_that_keep_one_cut_are_found_by_their_new_names() {
    let pdk = "gf180mcuD";
    let graph = three_vias(pdk, true).1;
    let stated = [single_cuts(&["vp", "vq"])];
    let placed = || three_vias(pdk, true).0;
    let (named, renamed, new) = lowered_both(placed, &graph, &stated, true);
    assert_eq!(fingerprint(&renamed), fingerprint(&named));
    same_points(&named, &renamed, &new);
    same_result(&named, &renamed, &new);
    assert_eq!(
        vias_found(&named),
        BTreeSet::from(["vp".to_string(), "vq".to_string()])
    );
    assert_eq!(
        vias_found(&renamed),
        BTreeSet::from([new["vp"].clone(), new["vq"].clone()])
    );
    let (named, left_as_it_was, _) = lowered_both(placed, &graph, &stated, false);
    assert_eq!(vias_found(&left_as_it_was), BTreeSet::new());
    assert_eq!(fingerprint(&left_as_it_was), fingerprint(&named));
}

/// A statement stated on the layout before its rows are placed, of the
/// transition's two lifts at one cut, is renamed with the graph too, as
/// `fingerprints` renamed the layout's whole list (`_restated`): the two
/// lowerings find the same vias of it, renamed, and draw the same.
#[test]
fn a_statement_of_the_layouts_own_is_renamed_too() {
    let pdk = "gf180mcuD";
    let stated = vec![single_cuts(&["a_lift", "b_lift"])];
    let placed = || prepare_stated(pdk, Kind::Transition, stated.clone());
    let (named, renamed, new) = lowered_both(placed, &program(Kind::Transition), &[], true);
    assert_eq!(
        vias_found(&named),
        BTreeSet::from(["a_lift".to_string(), "b_lift".to_string()])
    );
    assert_eq!(
        vias_found(&renamed),
        BTreeSet::from([new["a_lift"].clone(), new["b_lift"].clone()])
    );
    assert_eq!(fingerprint(&renamed), fingerprint(&named));
    same_result(&named, &renamed, &new);
}

/// Every name of each specimen's request renamed so that the names sort in
/// reverse, its graph's, its objects', its statements' and its nets
/// throughout, the circuit's among them, lowered, gives what the request
/// gave, its names by those that it renamed: on both PDKs, each
/// specimen's program, its spacing of link from vss among them, and
/// three_vias' mirrored pads with their vias stated at one cut.
#[test]
fn every_request_lowers_the_same_whatever_its_names_and_nets() {
    for pdk in PDKS {
        for kind in [Kind::Bend, Kind::Transition, Kind::Branch, Kind::Dogleg] {
            let case = prepare(pdk, kind);
            let mut graph = program(kind);
            if kind == Kind::Transition {
                graph.spacings = vec![graph::Spacing {
                    name: "apart".into(),
                    a: vec!["link".into()],
                    b: vec!["vss".into()],
                    times: 2,
                    ..Default::default()
                }];
            }
            let (named, renamed) = lowered_renamed(&case.request(&graph, None, &[]));
            assert_eq!(renamed, named, "{pdk}, {kind:?}");
        }
    }
    let (case, graph) = three_vias("gf180mcuD", true);
    let request = case.request(&graph, None, &[single_cuts(&["vp", "vq"])]);
    let (named, renamed) = lowered_renamed(&request);
    assert_eq!(renamed, named);
}

fn order(items: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        ..Default::default()
    }
}

/// The graph of renaming_test.py's `test_every_names_order_is_reversed`:
/// pins a and b, a via v at a, a segment s, an order of a and the object
/// row, an access k, a spacing, a statement of the same metal, two withins
/// and a distance.
fn every_kind() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("a", "A", graph::pin::NativeArea::OFF),
            pin("b", "B", graph::pin::NativeArea::OFF),
            via("v", "m1", "m2", Some("a"), None),
        ],
        segments: vec![segment(
            "s",
            "m1",
            "a",
            "b",
            graph::segment::Direction::RIGHT,
            0,
            false,
        )],
        orders: vec![order(&["a", "row"])],
        accesses: vec![graph::NativeAccess {
            name: "k".into(),
            pin: "a".into(),
            landing: "v".into(),
            side: graph::native_access::Side::UP.into(),
            envelope: vec!["v".into()],
            ..Default::default()
        }],
        spacings: vec![graph::Spacing {
            name: "apart".into(),
            a: vec!["x".into()],
            b: vec!["y".into()],
            times: 2,
            ..Default::default()
        }],
        same_metals: vec![graph::SameMetal {
            name: "off".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::NONE.into(),
            ..Default::default()
        }],
        withins: vec![
            graph::Within {
                name: "in".into(),
                item: "v".into(),
                object: "row".into(),
                end: graph::within::End::RIGHT.into(),
                layers: vec!["m1".into()],
                ..Default::default()
            },
            graph::Within {
                name: "axis".into(),
                item: "s".into(),
                object: "row".into(),
                end: graph::within::End::NEITHER.into(),
                points: true,
                ..Default::default()
            },
        ],
        distances: vec![graph::Distance {
            name: "near".into(),
            first: "v".into(),
            second: "s".into(),
            most: 340,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Every name's order reversed and every reference to it renamed with it,
/// the objects' records, the pins' sources and every other field as they
/// were.
#[test]
fn every_names_order_is_reversed() {
    let row = placed::Object {
        name: "row".into(),
        rect: MessageField::some(rect(0, 0, 1, 1)),
        layers: vec!["m1".into()],
        row: "upper".into(),
        role: placed::object::Role::BOUND.into(),
        ..Default::default()
    };
    let graph = every_kind();
    let (renamed, objects) = reversing(&graph, std::slice::from_ref(&row));
    let [object] = &objects[..] else {
        panic!("one object");
    };
    // Each object keeps its record, its layers, row and role among it.
    assert_eq!(
        *object,
        placed::Object {
            name: object.name.clone(),
            ..row.clone()
        }
    );
    let old = ["a", "b", "v", "s", "row"];
    let mut new: Vec<&str> = renamed.nodes.iter().map(node_name).collect();
    new.push(&renamed.segments[0].name);
    new.push(&object.name);
    // Every two names compare the other way round.
    for i in 0..old.len() {
        for j in i + 1..old.len() {
            assert_eq!(old[i] < old[j], new[i] > new[j], "{old:?} {new:?}");
        }
    }
    let (a, v, s) = (new[0], new[2], new[3]);
    let Some(Node::Via(renamed_via)) = &renamed.nodes[2].kind else {
        panic!("a via");
    };
    assert_eq!(renamed_via.at.as_deref(), Some(a));
    assert_eq!(
        renamed.orders[0].items,
        vec![a.to_string(), object.name.clone()]
    );
    assert_eq!(renamed.accesses[0].envelope, vec![v.to_string()]);
    // The rest of each record as it was, but for its names and its label.
    let mut expected = graph.clone();
    for (k, node) in expected.nodes.iter_mut().enumerate() {
        *node = renamed.nodes[k].clone();
    }
    expected.segments[0].name = s.into();
    expected.segments[0].start = a.into();
    expected.segments[0].end = new[1].into();
    expected.orders[0].items = renamed.orders[0].items.clone();
    let access = &mut expected.accesses[0];
    access.name = renamed.accesses[0].name.clone();
    access.pin = a.into();
    access.landing = v.into();
    access.envelope = vec![v.into()];
    expected.spacings[0].name = renamed.spacings[0].name.clone();
    expected.same_metals[0].name = renamed.same_metals[0].name.clone();
    for (k, within) in expected.withins.iter_mut().enumerate() {
        within.name = renamed.withins[k].name.clone();
        within.object = object.name.clone();
    }
    expected.withins[0].item = v.into();
    expected.withins[1].item = s.into();
    expected.distances[0].name = renamed.distances[0].name.clone();
    expected.distances[0].first = v.into();
    expected.distances[0].second = s.into();
    assert_eq!(renamed, expected);
    // Each name renamed: the spacing's, the statement of the same metal's,
    // the withins' and the distance's, none of them left as it was.
    let names = [
        &renamed.spacings[0].name,
        &renamed.same_metals[0].name,
        &renamed.withins[0].name,
        &renamed.withins[1].name,
        &renamed.distances[0].name,
        &renamed.accesses[0].name,
    ];
    for (name, old) in names
        .into_iter()
        .zip(["apart", "off", "in", "axis", "near", "k"])
    {
        assert!(name.starts_with('n') && name != old, "{name}");
    }
    // A pin keeps its native source.
    let sources: Vec<&str> = renamed
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Node::Pin(p)) => Some(p.source.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sources, vec!["A", "B"]);
}

/// Renamed, a spacing's, a width's, a within's and a distance's labels are
/// dropped, as their reasons name them by their new names.
#[test]
fn a_renamed_spacing_width_within_or_distance_loses_its_label() {
    let graph = graph::Graph {
        spacings: vec![graph::Spacing {
            name: "spacing(x)".into(),
            a: vec!["x".into()],
            b: vec!["y".into()],
            times: 2,
            label: "spacing(x)".into(),
            ..Default::default()
        }],
        widths: vec![graph::Width {
            name: "width(x)".into(),
            nets: vec!["x".into()],
            nm: 1000,
            label: "width(x)".into(),
            ..Default::default()
        }],
        withins: vec![graph::Within {
            name: "in".into(),
            item: "s".into(),
            object: "row".into(),
            label: "s in row".into(),
            ..Default::default()
        }],
        distances: vec![graph::Distance {
            name: "near".into(),
            first: "s".into(),
            second: "t".into(),
            most: 340,
            label: "most_gap(s, t, 340)".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let row = placed::Object {
        name: "row".into(),
        rect: MessageField::some(rect(0, 0, 1, 1)),
        ..Default::default()
    };
    let (renamed, _) = reversing(&graph, &[row]);
    let labels = (
        renamed.spacings[0].label.as_str(),
        renamed.widths[0].label.as_str(),
        renamed.withins[0].label.as_str(),
        renamed.distances[0].label.as_str(),
    );
    assert_eq!(labels, ("", "", "", ""));
    assert_ne!(renamed.spacings[0].name, "spacing(x)");
    assert_ne!(renamed.widths[0].name, "width(x)");
}

/// The vias of a statement of single cuts are renamed and sorted, a whole
/// net's statement and a spacing left as they were.
#[test]
fn the_vias_that_keep_one_cut_are_renamed() {
    let whole = Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["b".into()],
                why: Some("w".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let at = |vias: &[&str]| Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["a".into()],
                why: Some("w".into()),
                at: vias.iter().map(|&v| v.into()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let apart = Statement {
        kind: Some(Stated::Spaced(Box::default())),
        ..Default::default()
    };
    let names = |via: &str| {
        if via == "vq" {
            "n1".to_string()
        } else {
            via.to_string()
        }
    };
    assert_eq!(
        renamed_statements(&[whole.clone(), at(&["vp", "vq"]), apart.clone()], names),
        vec![whole, at(&["n1", "vp"]), apart]
    );
}

/// A port's edge and its pin's position, which a request names by the
/// port's net, renamed with it (`renamed_request`): supply_wires' rail
/// taken on to the left edge and exported, vss stated at the left edge and
/// its pin at the rail's middle, which draws, and off the rail's line,
/// which the rail's rows contradict; each lowers the same renamed, so that
/// the edge's constraint holds the renamed pin as it holds the named one.
#[test]
fn a_ports_edge_and_its_pins_position_are_renamed_with_its_net() {
    use circuit_rust_proto::ledare::port;
    use lowering_rust_proto::ledare::lowering;
    let placed = rows_cases::supply_wires::placed("gf180mcuD");
    let rail = placed.pin(rows_cases::supply_wires::RAIL);
    let middle = (rail.y0 + rail.y1) / 2;
    let mut endings = Vec::new();
    for at in [middle, middle + 1000] {
        let mut request = placed.request(&rows_cases::supply_wires::continued(), &[], &[]);
        request
            .circuit
            .get_or_insert_default()
            .edges
            .push(lowering::PortEdge {
                port: "vss".into(),
                edge: port::Edge::LEFT.into(),
                ..Default::default()
            });
        request
            .placed
            .get_or_insert_default()
            .pin_positions
            .push(lowering::PinPosition {
                port: "vss".into(),
                at,
                ..Default::default()
            });
        let (named, renamed) = lowered_renamed(&request);
        assert_eq!(renamed, named, "at {at}");
        endings.push(matches!(named, Summary::Drawn { .. }));
    }
    // The edge holds the pin: at the rail's middle it draws, off its line
    // nothing does.
    assert_eq!(endings, vec![true, false]);
}

/// The cases whose requests a renaming makes lower otherwise, by design,
/// each by its Python test's id and its request's place, with why, and how
/// each lowering ends, the named one's and the renamed one's, its names
/// mapped back: a failure's kind and its words as the drawing says them,
/// or `DRAWN`, a drawing. A name that the lowering keeps for its own
/// (`existing geometry`), which a case names to be refused and the renaming
/// names otherwise, so that it draws; a within's label, which its words
/// name it by and the renaming drops; a within of no name, which the
/// renaming names, so that the conflict that the name hid shows; and words
/// that list the component's names sorted, which the renaming sorts the
/// other way round.
const OTHERWISE: [(&str, &str, &str, &str); 5] = [
    (
        "completion_test.UnheldTest.test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused#0",
        "a segment named as the lowering's own name",
        "refused REQUEST: segment 'existing geometry': the name is the lowering's own, for the \
         shapes drawn before the routing that no object holds; name it otherwise",
        DRAWN,
    ),
    (
        "completion_test.UnheldTest.test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused#1",
        "an object named as the lowering's own name",
        "refused REQUEST: object 'existing geometry': the name is the lowering's own, for the \
         shapes drawn before the routing that no object holds; name it otherwise",
        DRAWN,
    ),
    (
        "within_test.WithinTest.test_a_within_of_no_items_own_shape_or_of_no_object_is_refused#0",
        "a within's label, which the renaming drops",
        "refused REQUEST: c in R0: link.after_leave is a junction, which only a within by its \
         points holds, as its shapes are those of the vias and the wires' ends that stand at it",
        "refused REQUEST: within c: link.after_leave is a junction, which only a within by its \
         points holds, as its shapes are those of the vias and the wires' ends that stand at it",
    ),
    (
        "within_test.WithinTest.test_a_within_of_no_items_own_shape_or_of_no_object_is_refused#3",
        "a within of no name, which the renaming names",
        "refused REQUEST: within '': withins need nonempty names, which their rows name as their \
         source",
        "Conflict: contradictory geometry constraints: these 3 can't all hold, as they add up to 0 \
         >= 0.485 um:\n  orders[0]: R0 left of link.spine: link.after_spine.x >= 1.43 um\n  \
         link.spine: up alignment: link.after_leave.x = link.after_spine.x\n  within : link.spine \
         within R0, at or left of its right end: link.after_leave.x <= 0.945 um",
    ),
    (
        "segments_test.SegmentsTest.test_cross_net_branch_is_rejected#0",
        "words that list the component's names sorted",
        "refused REQUEST: ['a', 'b', 'link.after_rise']: graph component needs terminals on \
         exactly one named net, or none and exports on one, got ['link', 'wrong']",
        "refused REQUEST: ['link.after_rise', 'b', 'a']: graph component needs terminals on \
         exactly one named net, or none and exports on one, got ['link', 'wrong']",
    ),
];

/// A lowering that ends in a drawing, in `OTHERWISE`.
const DRAWN: &str = "DRAWN";

/// A first request that decides, in `OTHERWISE`.
const DECIDED: &str = "DECIDED";

/// How a lowering ends, as `OTHERWISE` writes it.
fn ending(summary: &Summary) -> String {
    match summary {
        Summary::Failed { words, .. } => words.clone(),
        Summary::Drawn { .. } => DRAWN.to_string(),
        Summary::Decided { .. } => DECIDED.to_string(),
    }
}

#[test]
fn every_rows_case_lowers_the_same_whatever_its_names_and_nets() {
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request;
    let mut otherwise: Vec<(String, String, String)> = Vec::new();
    let mut count = 0;
    for (id, requests) in rows_cases::cases() {
        let id = id.trim_start_matches("ledare.layout.routing.lowering.");
        for (k, request) in requests.into_iter().enumerate() {
            let Some(Request::First(first)) = request.request else {
                continue;
            };
            let (named, renamed) = lowered_renamed(&first);
            count += 1;
            if renamed != named {
                otherwise.push((format!("{id}#{k}"), ending(&named), ending(&renamed)));
            }
        }
    }
    let expected: Vec<(String, String, String)> = OTHERWISE
        .iter()
        .map(|(at, _, named, renamed)| (at.to_string(), named.to_string(), renamed.to_string()))
        .collect();
    otherwise.sort();
    let mut sorted = expected;
    sorted.sort();
    assert_eq!(otherwise, sorted, "of {count} requests");
    assert!(count > 150, "{count} requests");
}

/// sides_test.py's requests written by hand (lowering_cases' `sides`), each
/// first request of them, its sides stated of vp and of the obstacle or of
/// the shapes that no object holds, renamed with the rest: each lowers as
/// it did, its sides held by their renamed via and item. A side left as it
/// was would name a via that the renamed graph doesn't hold, which the
/// lowering leaves to another graph's, unheld: the decide pass's point
/// moves, a pad stands elsewhere, a conflict holds no side. A decision is
/// held by its decide pass's point alone, as it writes its choices, its
/// vias and their groups in their names' order, which the renaming
/// reverses.
#[test]
fn every_sides_case_lowers_the_same_whatever_its_names_and_nets() {
    use lowering_rust_proto::ledare::lowering::__buffa::oneof::lowering_request::Request;
    let held = |summary: Summary| match summary {
        Summary::Decided { point, .. } => Summary::Decided {
            point,
            rest: String::new(),
        },
        other => other,
    };
    let mut count = 0;
    for (id, requests) in lowering_cases::sides::cases() {
        for (k, request) in requests.into_iter().enumerate() {
            let Some(Request::First(first)) = request.request else {
                continue;
            };
            let (named, renamed) = lowered_renamed(&first);
            assert_eq!(held(renamed), held(named), "{id}#{k}");
            count += 1;
        }
    }
    assert_eq!(count, 11, "the sides cases' first requests");
}
