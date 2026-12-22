// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of rail_continues_test.py's requests (rows_cases'
//! `rail_continues`): a pad that the rail holds, which needs no space from
//! the straps to it; and a wire that continues the rail beyond its end, on
//! to a landing and from there to the cell's edge, one run as tall as the
//! rail and the port's pin, and what the lowering refuses of one, in whole
//! words.

use std::collections::BTreeSet;

use graph_rust_proto::ledare::routing::boundary::Side;
use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::rail_continues::{
    RAIL, continued, placed, placed_on_a_wide_rail, pulled_down, refused, strapped,
};
use rows_cases::{last, layerless, owned, rect_of};

use super::refusal;

/// A via at a pin of the rail and a strap from each source to another,
/// with no order between them: the pin's window holds the via's pad within
/// the rail, which joins the pad and the straps' feet.
#[test]
fn a_pad_that_the_rail_holds_needs_no_space_from_its_straps() {
    let mut placed = placed();
    let rail = rows_cases::rect_of(&placed.pin_shape(RAIL));
    let result = result_of(&first(layerless(placed.request(&strapped(), &[], &[]))));
    placed.apply(&result);
    let pads: Vec<geometry::Rect> = owned(drawn(&result), "landing")
        .into_iter()
        .filter(|s| s.layer == "m1")
        .map(rect_of)
        .collect();
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert!(rail.contains(&pads[0]), "{} within {rail}", pads[0]);
}

/// One run of the wire that continues the rail and the one that goes on
/// from it, as tall as the rail; its pin the whole run, from the rail's end
/// to the edge.
#[test]
fn a_wire_continues_the_rail_on_from_one_that_does() {
    let mut placed = placed();
    let rail = rows_cases::rect_of(&placed.pin_shape(RAIL));
    let request = layerless(placed.request(&continued(Side::LEFT), &[], &[]));
    let result = result_of(&first(request));
    let runs: Vec<_> = drawn(&result)
        .runs
        .iter()
        .filter(|r| r.segments.iter().any(|s| s == "to"))
        .collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let members: BTreeSet<&str> = runs[0].segments.iter().map(String::as_str).collect();
    assert_eq!(members, BTreeSet::from(["to", "on"]));
    let rect = rect_of(last(drawn(&result), &runs[0].name));
    assert_eq!((rect.y0, rect.y1), (rail.y0, rail.y1));
    placed.apply(&result);
    let pins = placed.pins_of("vss");
    assert_eq!(pins, vec![rect]);
    assert_eq!(pins[0].x0, placed.bbox().x0);
}

/// Its start isn't the end of a wire that continues the rail; two go on
/// from one point; on m2, where the rail joins nothing.
#[test]
fn it_goes_on_from_such_a_wire_only() {
    let found: Vec<(&str, (Kind, String))> = refused()
        .into_iter()
        .map(|(what, graph)| (what, refusal(layerless(placed().request(&graph, &[], &[])))))
        .collect();
    assert_eq!(
        found,
        vec![
            (
                "no wire's end",
                (
                    Kind::REQUEST,
                    "on: continues a rail, but its start, landing, is no terminal's pin, nor the \
                    end of a segment that continues one"
                        .to_string()
                )
            ),
            (
                "two from one point",
                (
                    Kind::REQUEST,
                    "landing: starts two segments that continue a rail; a rail is continued one \
                    way from each point"
                        .to_string()
                )
            ),
            (
                "on m2",
                (
                    Kind::REQUEST,
                    "on: continues taps.rail, a rail on m1, on m2: a rail is continued on its \
                    own layer"
                        .to_string()
                )
            ),
        ]
    );
}

#[test]
fn it_goes_on_one_way_from_a_wire_that_continues_the_rail() {
    let placed = placed();
    assert_eq!(
        refusal(layerless(placed.request(&continued(Side::RIGHT), &[], &[]))),
        (
            Kind::REQUEST,
            "on: continues taps.rail right, from the end of a segment that continues it left: a \
            rail is continued along it, one way"
                .to_string()
        )
    );
}

/// A via's pad on a rail 1 um tall, taller than the pad, that no width
/// widens stands at the rail's middle across it, though its run down to the
/// bottom edge would be shorter with the pad lower in the rail
/// (graph_footprints/pin_windows.rs's `centred`).
#[test]
fn a_pad_on_a_rail_stands_at_its_middle_across_it() {
    let mut placed = placed_on_a_wide_rail();
    let rail = rows_cases::rect_of(&placed.pin_shape(RAIL));
    let result = result_of(&first(layerless(placed.request(&pulled_down(), &[], &[]))));
    placed.apply(&result);
    let pads: Vec<geometry::Rect> = owned(drawn(&result), "landing")
        .into_iter()
        .filter(|s| s.layer == "m1")
        .map(rect_of)
        .collect();
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert!(pads[0].height() < rail.height(), "{} in {rail}", pads[0]);
    assert_eq!(
        pads[0].y0 + pads[0].y1,
        rail.y0 + rail.y1,
        "{} in {rail}",
        pads[0]
    );
}

/// Terminal-based continuation (`Pin.continues = true` with `Segment.continues = false`)
/// traces past the intermediate `landing` via onto `on`, producing the exact same full-height
/// continued run as legacy segment flags while keeping the perpendicular `m2` branch un-widened.
#[test]
fn terminal_continues_traces_past_intermediate_via_and_matches_continued_run() {
    let mut placed = placed();
    let rail = rows_cases::rect_of(&placed.pin_shape(RAIL));
    let mut g = continued(Side::LEFT);
    for node in &mut g.nodes {
        if let Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) = &mut node.kind
            && p.name == "end"
        {
            p.continues = true;
        }
    }
    for seg in &mut g.segments {
        seg.continues = false;
    }
    let request = layerless(placed.request(&g, &[], &[]));
    let result = result_of(&first(request));
    let runs: Vec<_> = drawn(&result)
        .runs
        .iter()
        .filter(|r| r.segments.iter().any(|s| s == "to"))
        .collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let members: BTreeSet<&str> = runs[0].segments.iter().map(String::as_str).collect();
    assert_eq!(members, BTreeSet::from(["to", "on"]));
    let rect = rect_of(last(drawn(&result), &runs[0].name));
    assert_eq!((rect.y0, rect.y1), (rail.y0, rail.y1));
    let up_rect = rect_of(last(drawn(&result), "up"));
    assert!(
        up_rect.width() < rail.height(),
        "perpendicular m2 branch ({}) must not inherit rail height ({})",
        up_rect.width(),
        rail.height()
    );
    placed.apply(&result);
    let pins = placed.pins_of("vss");
    assert_eq!(pins, vec![rect]);
    assert_eq!(pins[0].x0, placed.bbox().x0);
}
