// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The withins and the distances that the graph's checks take and refuse.

use graph_rust_proto::ledare::routing::boundary::Side;

use crate::testing::request_testing::graph::segment::Direction::{LEFT, UP};
use crate::testing::request_testing::{boundary, first, junction, segment};
use crate::testing::{Edit, cell_continued, checked_text, graph, request_testing};

/// A within of `item` in `object`, named `c`, labelled `label`.
fn within(item: &str, object: &str, label: &str) -> request_testing::graph::Within {
    request_testing::graph::Within {
        name: "c".into(),
        item: item.into(),
        object: object.into(),
        end: request_testing::graph::within::End::NEITHER.into(),
        label: label.into(),
        ..Default::default()
    }
}

#[test]
fn a_within_holds_a_via_or_a_segment_of_the_graph_within_an_object_of_the_placement() {
    // The hand-written first request's graph: pins pa and pb, vias v and
    // u at them and the segment w between them; its objects row.upper and
    // R1.a. A within holds an item's own shapes, which a via's pads and a
    // segment's wire are, within an object, whose box the rows place.
    let with = |withins: Vec<request_testing::graph::Within>, edit: Edit| {
        let mut m = first("sky130A");
        edit(&mut m);
        graph(&mut m).withins = withins;
        checked_text(&m)
    };
    let mut second = within("w", "R1.a", "");
    second.name = "d".into();
    let taken = with(vec![within("v", "row.upper", ""), second], |_| {});
    assert_eq!(taken, checked_text(&first("sky130A")));
    // A pin's shapes are what lands on it; an object's name and one of
    // nothing name no item of the graph. A check against every name, or
    // every node's, would take one of them. Unlabelled, the refusal
    // names the within `within <name>`.
    for item in ["pa", "row.upper", "nothing"] {
        assert_eq!(
            with(vec![within(item, "row.upper", "")], |_| {}),
            format!(
                "refused: within c: {item} is no via or segment of the graph, which a within holds"
            )
        );
    }
    // A boundary has no shape of its own: one that ends a segment at the
    // cell's left edge, which the ends' check takes.
    let edge: Edit = |m| {
        let g = graph(m);
        g.nodes.push(boundary("e", "m1", Side::LEFT));
        g.segments
            .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
    };
    assert_eq!(
        with(vec![within("e", "row.upper", "")], edge),
        "refused: within c: e is no via or segment of the graph, which a within holds"
    );
    // The object is the placement's: a node's name, or none, is refused,
    // by the within's label where it has one.
    for object in ["v", "R2"] {
        assert_eq!(
            with(vec![within("v", object, "v in its band")], |_| {}),
            format!("refused: v in its band: {object} is no object of the placement")
        );
    }
    // Of a within's item and object, the item first; of two withins, the
    // first in the graph's order.
    // A within's name, which its rows name as their source, is refused
    // empty, before its item, which here is no via or segment either; a
    // `$` in it is no matter, as it is no variable of the solve's.
    let mut nameless = within("pa", "row.upper", "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless], |_| {}),
        "refused: within '': withins need nonempty names, which their rows name as their source"
    );
    let mut dollar = within("v", "row.upper", "");
    dollar.name = "$c".into();
    assert_eq!(with(vec![dollar], |_| {}), checked_text(&first("sky130A")));
    let mut second = within("pa", "R3", "");
    second.name = "d".into();
    assert_eq!(
        with(vec![within("w", "R2", ""), second], |_| {}),
        "refused: within c: R2 is no object of the placement"
    );
    assert_eq!(
        with(vec![within("pa", "R2", "")], |_| {}),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
    // After the boundaries' check, and before the nets'. A boundary that
    // its segment runs away from is refused first; pins of two nets in one
    // component after a within of a pin.
    let backwards: Edit = |m| {
        let g = graph(m);
        g.nodes.push(boundary("e", "m1", Side::RIGHT));
        g.segments
            .push(segment("b1", "m1", "pa", "e", LEFT, 0, false));
    };
    assert_eq!(
        with(vec![within("pa", "row.upper", "")], backwards),
        "refused: e: a boundary ends one segment, which runs right to it, at the cell's right edge"
    );
    let two_nets: Edit = |m| {
        m.pins[1].shape.get_or_insert_default().net = "y".into();
    };
    let nets = with(vec![], two_nets);
    assert!(
        nets.ends_with("graph component needs terminals on exactly one named net, or none and exports on one, got ['x', 'y']"),
        "{nets}"
    );
    assert_eq!(
        with(vec![within("pa", "row.upper", "")], two_nets),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
}

#[test]
fn a_within_by_its_points_is_refused_at_an_end_or_on_layers() {
    // The hand-written first request's graph, as above. A within by its
    // points of the via v or the segment w is taken, as one of their
    // shapes is: it holds their points, and the passes state them.
    let with = |w: request_testing::graph::Within| {
        let mut m = first("sky130A");
        graph(&mut m).withins = vec![w];
        checked_text(&m)
    };
    let points = |item: &str, label: &str| request_testing::graph::Within {
        points: true,
        ..within(item, "row.upper", label)
    };
    for item in ["v", "w"] {
        assert_eq!(with(points(item, "")), checked_text(&first("sky130A")));
    }
    // At an end, LEFT or RIGHT, which no client asks: a point flush with
    // the edge would put half its item past it. On layers: a point has
    // none, and the within holds no shape whose layer they would choose.
    // Each refusal names the within by its label, else by its name; a
    // check that refused one end alone, or no layers, would take one.
    for (end, side) in [
        (request_testing::graph::within::End::LEFT, "left"),
        (request_testing::graph::within::End::RIGHT, "right"),
    ] {
        let mut at_end = points("v", "v in its band");
        at_end.end = end.into();
        assert_eq!(
            with(at_end),
            format!(
                "refused: v in its band: a within by its points takes no end, {side}, as a \
                 point flush with row.upper's {side} edge would put half of v past it"
            )
        );
    }
    let mut on_layers = points("w", "");
    on_layers.layers = vec!["m1".into(), "m2".into()];
    assert_eq!(
        with(on_layers.clone()),
        "refused: within c: a within by its points names no layers, m1, m2, as it holds no \
         shape whose layer they would choose"
    );
    // After the empty name, which comes first of a within's refusals;
    // before its item's and its object's, and of both an end and layers,
    // the end. A pin, pa, is no item, and R2 no object.
    let mut nameless = on_layers.clone();
    nameless.name = String::new();
    assert_eq!(
        with(nameless),
        "refused: within '': withins need nonempty names, which their rows name as their source"
    );
    let mut of_a_pin = points("pa", "");
    of_a_pin.object = "R2".into();
    of_a_pin.layers = vec!["m1".into()];
    of_a_pin.end = request_testing::graph::within::End::RIGHT.into();
    assert_eq!(
        with(of_a_pin.clone()),
        "refused: within c: a within by its points takes no end, right, as a point flush with \
         R2's right edge would put half of pa past it"
    );
    of_a_pin.end = request_testing::graph::within::End::NEITHER.into();
    assert_eq!(
        with(of_a_pin),
        "refused: within c: a within by its points names no layers, m1, as it holds no shape \
         whose layer they would choose"
    );
    // Without `points`, an end and layers are a within of the item's
    // shapes, which the reading takes.
    let mut shapes = on_layers;
    shapes.points = false;
    shapes.end = request_testing::graph::within::End::LEFT.into();
    assert_eq!(with(shapes), checked_text(&first("sky130A")));
}

#[test]
fn a_within_holds_a_junction_by_its_point_alone() {
    // The hand-written first request's graph, its segment w split at a
    // junction j on w's layer, which the reading takes unheld. A junction
    // has a point, which a within by its points holds as a via's; its
    // shapes are those of the vias and the wires' ends that stand at it,
    // so a within of its shapes is refused. A check that took a junction
    // either way, or refused it either way, would fail one of the two.
    let split = |withins: Vec<request_testing::graph::Within>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.withins = withins;
        checked_text(&m)
    };
    let unheld = split(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    let points = |item: &str| request_testing::graph::Within {
        points: true,
        ..within(item, "row.upper", "")
    };
    assert_eq!(split(vec![points("j")]), unheld);
    assert_eq!(
        split(vec![within("j", "row.upper", "j in its band")]),
        "refused: j in its band: j is a junction, which only a within by its points holds, as \
         its shapes are those of the vias and the wires' ends that stand at it"
    );
    // By its points, a pin, pa, and a name of nothing are refused as
    // without them, in words that name the junction among what a within by
    // its points holds.
    for item in ["pa", "nothing"] {
        assert_eq!(
            split(vec![points(item)]),
            format!(
                "refused: within c: {item} is no via, junction or segment of the graph, which a \
                 within by its points holds"
            )
        );
    }
}

/// A distance of `first` and `second` at most `most` nm apart, named `d`,
/// labelled `label`.
fn distance(first: &str, second: &str, most: i64, label: &str) -> request_testing::graph::Distance {
    request_testing::graph::Distance {
        name: "d".into(),
        first: first.into(),
        second: second.into(),
        most,
        label: label.into(),
        ..Default::default()
    }
}

#[test]
fn a_distance_holds_two_vias_junctions_pins_or_vertical_segments_by_their_points() {
    // The hand-written first request's graph, its segment w, which runs
    // right, split at a junction j: pins pa and pb, vias v and u at them.
    // A distance of two vias, of a via and a junction, or of a pin and a
    // via or a junction, either way round, at 0 nm or more, is taken, and
    // checks as the graph without it does: its rows are the assembly's.
    let with = |distances: Vec<request_testing::graph::Distance>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.distances = distances;
        checked_text(&m)
    };
    let unheld = with(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    assert_eq!(with(vec![distance("v", "u", 0, "")]), unheld);
    assert_eq!(with(vec![distance("j", "v", 340, "")]), unheld);
    assert_eq!(with(vec![distance("pa", "u", 340, "")]), unheld);
    assert_eq!(with(vec![distance("j", "pb", 0, "")]), unheld);
    // A horizontal segment's two points span x, so that no one x stands
    // for it, and a name of nothing names no item, nor does an object's,
    // row.upper. Each is refused, the first item before the second, by the
    // distance's label where it has one, else by its name. A check that
    // took every segment, or every name, would take one of them.
    assert_eq!(
        with(vec![distance("v", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    for item in ["row.upper", "nothing"] {
        assert_eq!(
            with(vec![distance(
                item,
                "w",
                340,
                "max_centre_distance(a, b, 340)"
            )]),
            format!(
                "refused: max_centre_distance(a, b, 340): {item} is no via, junction, pin or vertical \
                 segment of the graph, which a distance holds by its point"
            )
        );
    }
    // A pin is taken as the first item, so that the second's refusal is
    // the one named.
    assert_eq!(
        with(vec![distance("pa", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    // Under 0 nm no two points meet it; an item at a distance from itself
    // states nothing. Each comes before the items' kinds, the distance
    // under 0 first; an empty name, its rows' source, before everything.
    assert_eq!(
        with(vec![distance("pa", "pa", -5, "")]),
        "refused: distance d: at most -5 nm apart, under 0, which no two points meet"
    );
    assert_eq!(
        with(vec![distance("pa", "pa", 0, "")]),
        "refused: distance d: holds pa at a distance from itself, which states nothing"
    );
    let mut nameless = distance("pa", "pa", -5, "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless]),
        "refused: distance '': distances need nonempty names, which their rows name as their \
         source"
    );
    // Of two distances, the first in the graph's order; after the withins.
    let mut second = distance("v", "nothing", 0, "");
    second.name = "e".into();
    assert_eq!(
        with(vec![distance("v", "w", 0, ""), second]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    let mut m = first("sky130A");
    let g = graph(&mut m);
    g.withins = vec![within("pa", "row.upper", "")];
    g.distances = vec![distance("pa", "pa", -5, "")];
    assert_eq!(
        checked_text(&m),
        "refused: within c: pa is no via or segment of the graph, which a within holds"
    );
}

/// `distance`'s, across y (`Distance.across_y`).
fn across_y(first: &str, second: &str, most: i64, label: &str) -> request_testing::graph::Distance {
    request_testing::graph::Distance {
        across_y: true,
        ..distance(first, second, most, label)
    }
}

#[test]
fn a_distance_across_y_holds_two_vias_junctions_pins_or_horizontal_segments_by_their_points() {
    // The first request's graph as above, w split at j, both of its pieces
    // running right. Across y, a distance of two vias, of a via and a
    // junction, or of a pin and a via or a junction, is taken as across x,
    // and so is a horizontal segment, whose two ends share a y, of either
    // piece, against a via or the other piece: each checks as the graph
    // without it does.
    let with = |distances: Vec<request_testing::graph::Distance>| {
        let mut m = first("sky130A");
        let g = graph(&mut m);
        let w = g
            .segments
            .iter_mut()
            .find(|s| s.name == "w")
            .expect("the segment w");
        let mut rest = w.clone();
        let layer = w.layer.clone();
        w.end = "j".into();
        rest.name = "w2".into();
        rest.start = "j".into();
        g.segments.push(rest);
        g.nodes.push(junction("j", &layer, false));
        g.distances = distances;
        checked_text(&m)
    };
    let unheld = with(vec![]);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second, most) in [
        ("v", "u", 0),
        ("j", "v", 340),
        ("pa", "u", 340),
        ("j", "pb", 0),
        ("v", "w", 340),
        ("w", "w2", 0),
        ("pa", "w2", 340),
    ] {
        assert_eq!(
            with(vec![across_y(first, second, most, "")]),
            unheld,
            "{first} and {second}"
        );
    }
    // Unset, the same distance of a horizontal segment is across x, which
    // refuses it: a message that leaves the field out reads as before.
    assert_eq!(
        with(vec![distance("v", "w", 340, "")]),
        "refused: distance d: w is a horizontal segment, whose two points span x, where a \
         distance holds a vertical one by its x"
    );
    // A name of nothing, or an object's, names no item across y either,
    // refused by the label where it has one, in the words of its axis.
    for item in ["row.upper", "nothing"] {
        assert_eq!(
            with(vec![across_y(
                item,
                "w",
                340,
                "max_centre_distance(a, b, 340)"
            )]),
            format!(
                "refused: max_centre_distance(a, b, 340): {item} is no via, junction, pin or horizontal \
                 segment of the graph, which a distance across y holds by its point"
            )
        );
    }
    // Under 0 nm, one item twice and an empty name are refused as across
    // x, before the items' kinds.
    assert_eq!(
        with(vec![across_y("pa", "pa", -5, "")]),
        "refused: distance d: at most -5 nm apart, under 0, which no two points meet"
    );
    assert_eq!(
        with(vec![across_y("w", "w", 0, "")]),
        "refused: distance d: holds w at a distance from itself, which states nothing"
    );
    let mut nameless = across_y("pa", "w", 0, "");
    nameless.name = String::new();
    assert_eq!(
        with(vec![nameless]),
        "refused: distance '': distances need nonempty names, which their rows name as their \
         source"
    );
}

#[test]
fn a_distance_across_y_refuses_a_vertical_segment_and_a_boundary() {
    // X2's upright rail continued up to the boundary e at the cell's top,
    // by the vertical segment c from the pin r. Across y, c's two points
    // span y, so that no one y stands for it: refused, either way round,
    // where the pin is taken; across x, c is taken. The boundary is refused
    // on both axes. A check that read every segment as across x would take
    // c; one that read every segment as across y would refuse it across x.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X2.vss", Side::TOP, UP);
    let unheld = checked_text(&m);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second) in [("r", "c"), ("c", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![across_y(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: c is a vertical segment, whose two points span y, where a \
             distance across y holds a horizontal one by its y",
            "{first} and {second}"
        );
        graph(&mut held).distances = vec![distance(first, second, 340, "")];
        assert_eq!(checked_text(&held), unheld, "{first} and {second}");
    }
    for (first, second) in [("r", "e"), ("e", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![across_y(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: e is no via, junction, pin or horizontal segment of the \
             graph, which a distance across y holds by its point",
            "{first} and {second}"
        );
    }
    // X1's rail continued left, by a horizontal c: taken across y.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X1.vss", Side::LEFT, LEFT);
    let unheld = checked_text(&m);
    graph(&mut m).distances = vec![across_y("r", "c", 340, "")];
    assert_eq!(checked_text(&m), unheld);
}

#[test]
fn a_distance_refuses_a_boundary_and_takes_a_pin() {
    // A cell's rail continued from its pin r to the boundary e at the
    // cell's left edge. A boundary's point stands at the cell's edge,
    // which no client holds by its point: refused, either way round, where
    // the pin beside it is taken. A check that took every node would take
    // it.
    let mut m = first("sky130A");
    cell_continued(&mut m, "cells.X1.vss", Side::LEFT, LEFT);
    let unheld = checked_text(&m);
    assert!(!unheld.starts_with("refused"), "{unheld}");
    for (first, second) in [("r", "e"), ("e", "r")] {
        let mut held = m.clone();
        graph(&mut held).distances = vec![distance(first, second, 340, "")];
        assert_eq!(
            checked_text(&held),
            "refused: distance d: e is no via, junction, pin or vertical segment of the \
             graph, which a distance holds by its point",
            "{first} and {second}"
        );
    }
}
