// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! lowered_graphs_test.py built in Rust (lowered_graphs_cases): each
//! request run through the lowering's program, as lowered.py's `result_of`
//! ran it, what it drew applied to its layout by the drawing's own
//! `applied` (rows_cases' `Placed::apply`), as `apply_lowering` applied it,
//! and, where the Python finished the cell, finished by the drawing's own
//! (`Placed::finished`, `Placed::finish`); held to what the Python held of
//! the drawing, the layout and the cell, each refusal by its kind and whole
//! words, the cell as it was, each failure in its words as the drawing
//! says them (failure_words).

use std::collections::BTreeMap;

use buffa::Message;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use lowered_graphs_cases::{
    PDKS, add, apart, completion, counterparts, cuts_order, graph, mirrored_pads, on_layers,
    pin_shape, rect_of, refused_spacings, request, rowless, spaced, spacing_request, tech,
    to_the_edges,
};
use lowering_cases::{Given, drawn, failure, first, malformed, refused, result_of, room};
use lowering_rust_proto::ledare::lowering;
use rows_cases::segment_cases::{Kind, build, prepare, program};
use rows_cases::{Placed, points, room_request};

/// `request` lowered and what it drew applied to `placed`
/// (`apply_lowering`): what the lowering gave.
fn lowered(placed: &mut Placed, request: &lowering::Request) -> lowering::Result {
    let result = result_of(&first(request.clone()));
    placed.apply(&result);
    result
}

/// `request` lowered and refused, handed to the drawing's own
/// application, which leaves `placed` as it was: the refusal's kind and
/// words.
fn refusal(placed: &mut Placed, request: &lowering::Request) -> (lowering::refused::Kind, String) {
    let result = result_of(&first(request.clone()));
    placed.apply_refused(&result);
    refused(&result)
}

/// `request` lowered and failed, handed to the drawing's own application,
/// which leaves `placed` as it was: a proof's lack (the Python's
/// `Unproven`), another failure failing the test, and its words as the
/// drawing says them (failure_words' `text`).
fn unproven(placed: &mut Placed, request: &lowering::Request) -> String {
    let result = result_of(&first(request.clone()));
    placed.apply_refused(&result);
    let Some(Given::Failure(given)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    assert!(
        matches!(
            given.failure,
            Some(lowering::__buffa::oneof::failure::Failure::Unproven(_))
        ),
        "an Unproven: {given:?}"
    );
    failure_words::text(&failure(&result))
}

/// The fingerprint of a cell that places none (cell.py's `fingerprint`).
fn fingerprint(cell: &cell_rust_proto::ledare::Cell) -> String {
    cell_library::fingerprint(&cell.encode_to_vec(), &[]).expect("a fingerprint")
}

fn shape_rect(shape: &cell_rust_proto::ledare::Shape) -> Rect {
    rect_of(shape.rect.as_option().expect("a rect"))
}

/// The rectangles of the cell's pins on m3 (`_m3_pins`).
fn m3_pins(placed: &Placed) -> Vec<Rect> {
    placed
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.layer == "m3")
        .map(|p| rect_of(p.rect.as_option().expect("a rect")))
        .collect()
}

/// The one m3 pin that the lowering added, of `after`, each of `before`
/// kept among them and no other added (`_one_added`).
fn one_added(before: &[Rect], after: &[Rect]) -> Rect {
    let mut count: BTreeMap<Rect, i64> = BTreeMap::new();
    for r in after {
        *count.entry(*r).or_insert(0) += 1;
    }
    for r in before {
        *count.entry(*r).or_insert(0) -= 1;
    }
    assert!(count.values().all(|&n| n >= 0), "a pin dropped: {count:?}");
    let added: Vec<Rect> = count
        .into_iter()
        .flat_map(|(r, n)| std::iter::repeat_n(r, usize::try_from(n).expect("a count")))
        .collect();
    let [one] = added[..] else {
        panic!("one pin added: {added:?}");
    };
    one
}

/// An author's dogleg, lowered on the specimen and the cell finished, is
/// the cell that the specimen's own build draws, on both PDKs.
#[test]
fn an_authors_dogleg_draws_the_explicit_graphs_cell_on_both_pdks() {
    for pdk in PDKS {
        let mut case = prepare(pdk, Kind::Dogleg);
        let request = request(&case, &graph("dogleg"));
        lowered(&mut case.placed, &request);
        assert_eq!(
            fingerprint(&case.placed.finished()),
            fingerprint(&build(pdk, Kind::Dogleg).cell),
            "{pdk}"
        );
    }
}

/// An order on m1 alone separates what the full order does, the dogleg's
/// spine being m1 and its obstacles of no layer; on a layer that the spine
/// doesn't have, it is refused.
#[test]
fn an_order_may_separate_only_some_layers() {
    let pdk = "gf180mcuD";
    let on_m1 = graph("dogleg_on_m1");
    assert_eq!(on_m1.orders[0].layers, vec!["m1".to_string()]);
    let mut case = prepare(pdk, Kind::Dogleg);
    let request_m1 = request(&case, &on_m1);
    lowered(&mut case.placed, &request_m1);
    assert_eq!(
        fingerprint(&case.placed.finished()),
        fingerprint(&build(pdk, Kind::Dogleg).cell)
    );
    let mut case = prepare(pdk, Kind::Dogleg);
    let request_m3 = request(&case, &on_layers(on_m1, &["m3"]));
    assert_eq!(
        refusal(&mut case.placed, &request_m3),
        (
            lowering::refused::Kind::REQUEST,
            "order channel: link.spine has no shape on m3".to_string()
        )
    );
}

/// Two landings on one resistor head, its m1 grown into a pad, share their
/// m1 and m2 pads, and an order on via1 keeps their cuts a space apart.
#[test]
fn an_order_on_cuts_separates_the_cuts() {
    assert_eq!(
        graph("cuts_order").orders[0].layers,
        vec!["via1".to_string()]
    );
    let (mut case, request) = cuts_order();
    let result = lowered(&mut case.placed, &request);
    let cuts = |name: &str| {
        Rect::bounding(drawn(&result).shapes.iter().filter_map(|o| {
            let s = o.shape.as_option().expect("a shape");
            (o.owner == name && s.layer == "via1").then(|| shape_rect(s))
        }))
        .expect("a cut")
    };
    let space = tech("gf180mcuD").cut("via1").expect("via1").space_nm;
    assert!(cuts("right").x0 - cuts("left").x1 >= space);
}

/// The transition's lifts on m3 keep 2 and 6 times m3's least spacing from
/// vss's column, which the order against R0 proves; 40 times, the proof
/// lacks, as the column is no object's, which no order can keep the lifts
/// from.
#[test]
fn the_lowering_keeps_a_spacing_or_says_what_it_lacks() {
    let mut found: Vec<(&str, String)> = Vec::new();
    for pdk in PDKS {
        for times in [2, 6] {
            let mut case = prepare(pdk, Kind::Transition);
            let graph = spaced(
                program(Kind::Transition),
                vec![apart(&["link"], &["vss"], times)],
            );
            let request = request(&case, &graph);
            drawn(&lowered(&mut case.placed, &request));
        }
        let mut case = prepare(pdk, Kind::Transition);
        let graph = spaced(
            program(Kind::Transition),
            vec![apart(&["link"], &["vss"], 40)],
        );
        let request = request(&case, &graph);
        found.push((pdk, unproven(&mut case.placed, &request)));
    }
    let words = |separation: &str, more: usize| {
        format!(
            "link.rise (m3, link) and existing geometry (m3, vss) lack a proven separation of \
             {separation} um, by spacing apart; add a spatial order between the relevant \
             segments, junctions or placed objects, or change the explicit path. No detour was \
             chosen. ({more} more pairs lack one too)"
        )
    };
    assert_eq!(
        found,
        vec![
            ("gf180mcuD", words("11.2", 23)),
            ("sky130A", words("12", 12))
        ]
    );
}

/// The lowering keeps a spacing for finish, which checks it on the drawn
/// cell of a layout without native rows: vss's m3 drawn a space from link's
/// lift after the lowering is refused in the check's words.
#[test]
fn finish_checks_a_lowered_spacing_without_native_rows() {
    let mut case = rowless(vec![apart(&["link"], &["vss"], 2)]);
    let result = lowered(&mut case.placed, &case.request);
    let lift = drawn(&result)
        .shapes
        .iter()
        .find_map(|o| {
            let s = o.shape.as_option().expect("a shape");
            (o.owner == "a_lift" && s.layer == "m3").then(|| shape_rect(s))
        })
        .expect("a_lift's m3");
    let space = tech("gf180mcuD").space("m3", None).expect("m3's space");
    let near = Rect::new(lift.x1 + space, lift.y0, lift.x1 + 2 * space, lift.y1);
    add(&mut case.placed, "m3", "vss", near);
    let block = &case.package.top;
    assert_eq!(
        case.placed.finish(),
        Err(format!(
            "{block}:\n  port vss has no pin\n  spacing(\"link\", \"vss\", times=2): link's m3 at \
             (2.555, 7.81)-(2.835, 8.71) um and vss's at (3.115, 7.81)-(3.395, 8.71) um are 0.28 \
             um apart, less than 0.56 um, 2 times m3's least spacing (1 more pair on m3)"
        ))
    );
}

/// The least of the distances between link's m2 and b0's that `result`
/// drew, along x or y; no pair of them fails the test, as the Python's
/// `min` of none raised.
fn least_apart(result: &lowering::Result) -> i64 {
    let nets: Vec<(String, Rect)> = drawn(result)
        .shapes
        .iter()
        .filter_map(|o| o.shape.as_option())
        .filter(|s| s.layer == "m2")
        .map(|s| (s.net.clone(), shape_rect(s)))
        .collect();
    let mut least: Option<i64> = None;
    for (a, p) in &nets {
        for (b, q) in &nets {
            if a == "link" && b == "b0" {
                let d = (q.x0 - p.x1)
                    .max(p.x0 - q.x1)
                    .max(q.y0 - p.y1)
                    .max(p.y0 - q.y1);
                least = Some(least.map_or(d, |l| l.min(d)));
            }
        }
    }
    least.expect("a pair of link's m2 and b0's")
}

/// A second net, b0, lifted to m3 from R0's other terminal, which no stated
/// order relates to link's lift: the drawing keeps 40 times m2's least
/// spacing between them, and at one cut's room the order completion
/// relates the two lifts.
#[test]
fn the_completion_keeps_routed_nets_apart_that_no_order_relates() {
    let space = tech("gf180mcuD").space("m2", None).expect("m2's space");
    // Unspaced, measured as the Python measured it, of a pair at least.
    let (mut case, request) = completion(None, false);
    least_apart(&lowered(&mut case.placed, &request));
    let (mut case, request) = completion(Some(40), false);
    assert!(least_apart(&lowered(&mut case.placed, &request)) >= 40 * space);
    let (mut case, request) = completion(Some(40), true);
    let result = lowered(&mut case.placed, &request);
    assert!(least_apart(&result) >= 40 * space);
    let orders: Vec<(i32, Vec<String>, Vec<String>)> = drawn(&result)
        .orders
        .iter()
        .map(|o| (o.direction.to_i32(), o.items.clone(), o.layers.clone()))
        .collect();
    let wanted = (
        graph::spatial_order::Direction::LEFT_TO_RIGHT as i32,
        vec!["a_lift".to_string(), "c_lift".to_string()],
        vec!["m2".to_string(), "m3".to_string()],
    );
    assert!(orders.contains(&wanted), "{orders:?}");
}

/// A spacing that keeps nothing apart, a name twice, a net on both sides
/// and a misspelt net are refused, each in its words.
#[test]
fn the_lowering_refuses_a_spacing_that_keeps_nothing_apart() {
    let mut found: Vec<String> = Vec::new();
    for (k, (kind, spacings)) in refused_spacings().into_iter().enumerate() {
        let request = spacing_request(kind, spacings);
        if k == 1 {
            // A name twice, which the request's message can't carry: the
            // lowering's program refuses it as malformed, in its
            // conversion's words, writing no result.
            found.push(malformed(&first(request)));
            continue;
        }
        let mut case = prepare("gf180mcuD", kind);
        let (refused, words) = refusal(&mut case.placed, &request);
        assert_eq!(refused, lowering::refused::Kind::REQUEST, "{words}");
        found.push(words);
    }
    assert_eq!(
        found,
        vec![
            "spacing apart: link and vss have no shapes on one metal of m2, m3, m4, m5, so it \
             keeps nothing apart",
            "lower: - is malformed: request.graph: graph.spacings: the name 'apart' repeats, \
             where the lowering asks for unique names",
            "spacing apart: link is on both sides",
            "spacing apart: lnik is no net of the graph, its pins or what is drawn before it",
        ]
    );
}

/// An exported terminal is the pin: the lowering draws nothing, the cell's
/// one pin of link is R0's a's window, and the terminal's point stands in
/// it.
#[test]
fn exported_terminal_is_the_pin_and_needs_no_wire_of_its_own() {
    for pdk in PDKS {
        let mut case = prepare(pdk, Kind::Dogleg);
        let request = request(&case, &graph("exported_terminal"));
        let result = lowered(&mut case.placed, &request);
        assert!(drawn(&result).shapes.is_empty(), "{pdk}");
        let window = pin_shape(&case, "R0.a");
        let r = shape_rect(&window);
        let pins: Vec<(String, Rect)> = (case.placed.drawing.cell.pins.iter())
            .filter(|p| p.net == "link")
            .map(|p| {
                (
                    p.layer.clone(),
                    rect_of(p.rect.as_option().expect("a rect")),
                )
            })
            .collect();
        assert_eq!(pins, vec![(window.layer.clone(), r)], "{pdk}");
        let (x, y) = points(drawn(&result))["a"];
        assert!(
            r.x0 <= x && x <= r.x1 && r.y0 <= y && y <= r.y1,
            "{pdk}: ({x}, {y})"
        );
    }
}

#[test]
fn unexported_terminal_without_a_wire_is_rejected() {
    let mut case = prepare("gf180mcuD", Kind::Dogleg);
    let request = request(&case, &graph("unexported_terminal"));
    assert_eq!(
        refusal(&mut case.placed, &request),
        (
            lowering::refused::Kind::REQUEST,
            "a: terminal has no incident segment or via on its layer".to_string()
        )
    );
}

#[test]
fn exported_terminal_must_carry_the_port_net() {
    let mut case = prepare("gf180mcuD", Kind::Dogleg);
    let request = request(&case, &graph("wrong_port"));
    assert_eq!(
        refusal(&mut case.placed, &request),
        (
            lowering::refused::Kind::REQUEST,
            "export Export(net='vss', segment='a', run=False): a is on link".to_string()
        )
    );
}

/// Mirrored pads, q's via the image of p's under mirror_x: about R0's a and
/// R1's a, whose midpoint is off the pads', their vias can't be each
/// other's images; with x free, the lowering reflects them about a centre
/// where they stand, x = 0. About the ends alone, it fails, in its words
/// and its room's.
#[test]
fn a_reflection_may_free_an_axis_that_it_reflects() {
    for (name, free) in [
        ("mirrored_pads", vec![]),
        (
            "mirrored_pads_free_x",
            vec![graph::correspondence::Axis::X as i32],
        ),
    ] {
        let mut case = mirrored_pads();
        let graph = graph(name);
        let [relation] = &graph.correspondences[..] else {
            panic!("{name}: one correspondence");
        };
        let found: Vec<i32> = relation.free.iter().map(|a| a.to_i32()).collect();
        assert_eq!(found, free, "{name}");
        let request = request(&case, &graph);
        let result = lowered(&mut case.placed, &request);
        let x = points(drawn(&result));
        assert_eq!(x["vp"].0 + x["image.vp"].0, 0, "{name}");
        assert!(x["vp"].0 < 0, "{name}");
    }
    let mut case = mirrored_pads();
    let request = request(&case, &graph("mirrored_pads_about_ends"));
    let result = result_of(&first(request.clone()));
    case.placed.apply_refused(&result);
    let found = room(&result_of(&room_request(&request, &result)));
    let words = format!(
        "{}\n{}",
        failure_words::text(&failure(&result)),
        failure_words::room_describe(&found, None)
    );
    let held = |bound: &str, frame: &str, why: &str| {
        format!(
            "these 4 can't all hold, as they add up to 0 >= {bound} um:\n  p: native m1 pin \
             window upper x: p.x <= -9.42 um\n  image: mirror_x p, q about a, b (x): p.x + q.x - \
             $frame.r1 = 0 um\n  q: native m1 pin window upper x: q.x <= 9.66 um\n  {why}: \
             $frame.r1 >= {frame} um"
        )
    };
    assert_eq!(
        words,
        format!(
            "contradictory geometry constraints: {}\nMore room between the rows wouldn't let \
             them all hold: whatever the gaps between the rows and the frames, every row's order \
             and x within its frame kept: {}",
            held(
                "2.46",
                "2.7",
                "frames r0 and r1: their shapes apart by the rules between them"
            ),
            held(
                "4.24",
                "4.48",
                "frame r1 right of frame r0 at least as far as placed"
            )
        )
    );
}

/// m3 from R0's a to the top and bottom edges, without a reflection and
/// with a half turn of the two ends about R0.a and R1.a: the cell's extent
/// as it was, one straight m3 run over its height, the pin the wire up
/// from the via; with the reflection, the via midway between the two.
#[test]
fn a_boundary_ends_its_wire_at_the_cells_edge() {
    for pdk in PDKS {
        for reflected in [false, true] {
            let at = (pdk, reflected);
            let mut case = prepare(pdk, Kind::Bend);
            // The ground column, which the specimen writes into the cell
            // before its routing is lowered, included.
            let before = case.placed.bbox();
            let pins_before = m3_pins(&case.placed);
            let request = request(&case, &to_the_edges(reflected));
            let result = lowered(&mut case.placed, &request);
            assert_eq!(case.placed.bbox(), before, "{at:?}");
            // The tallest m3 run, the first of the tallest, as Python's
            // `max` takes it.
            let column = drawn(&result)
                .shapes
                .iter()
                .filter_map(|o| o.shape.as_option())
                .filter(|s| s.layer == "m3")
                .map(shape_rect)
                .fold(None, |best: Option<Rect>, r| match best {
                    Some(b) if b.height() >= r.height() => Some(b),
                    _ => Some(r),
                })
                .expect("an m3 run");
            assert_eq!((column.y0, column.y1), (before.y0, before.y1), "{at:?}");
            let pin = one_added(&pins_before, &m3_pins(&case.placed));
            assert_eq!(pin.y1, before.y1, "{at:?}");
            assert!(pin.y0 > before.y0, "{at:?}");
            if reflected {
                let a = shape_rect(&pin_shape(&case, "R0.a"));
                let b = shape_rect(&pin_shape(&case, "R1.a"));
                let lift = points(drawn(&result))["lift"].0;
                assert_eq!(4 * lift, a.x0 + a.x1 + b.x0 + b.x1, "{at:?}");
            }
        }
    }
}

/// Without a reflection, the bends on the way down, and the via where the
/// m4 back to the left becomes the m5 out to the left edge, are held only
/// by the wires either side of them: the pin at the bottom edge, or the
/// left, which the cell's box keeps.
#[test]
fn a_wire_to_the_bottom_or_left_edge_may_bend_or_change_layer() {
    for pdk in PDKS {
        for name in ["edge_bends", "edge_via"] {
            let mut case = prepare(pdk, Kind::Bend);
            let before = case.placed.bbox();
            let request = request(&case, &graph(name));
            lowered(&mut case.placed, &request);
            let bounds = case.placed.bbox();
            let pins = case.placed.pins_of("link");
            let [pin] = pins[..] else {
                panic!("{pdk}, {name}: one pin of link: {pins:?}");
            };
            if name == "edge_bends" {
                assert_eq!((pin.y0, bounds.y0), (before.y0, before.y0), "{pdk}");
            } else {
                assert_eq!((pin.x0, bounds.x0), (before.x0, before.x0), "{pdk}");
            }
        }
    }
}

/// R1.a's m2 rises above R1, past every shape drawn before: the pin to the
/// top edge reaches past it too.
#[test]
fn a_boundary_reaches_past_the_rest_of_the_routing() {
    for pdk in PDKS {
        let mut case = prepare(pdk, Kind::Bend);
        let drawn_before = case.placed.bbox();
        let pins_before = m3_pins(&case.placed);
        let request = request(&case, &graph("edge_past_routing"));
        lowered(&mut case.placed, &request);
        let bounds = case.placed.bbox();
        assert!(bounds.y1 > drawn_before.y1, "{pdk}");
        let pin = one_added(&pins_before, &m3_pins(&case.placed));
        assert_eq!(pin.y1, bounds.y1, "{pdk}");
    }
}

#[test]
fn a_boundarys_counterpart_is_a_boundary_on_the_mirrored_side() {
    let mut case = prepare("gf180mcuD", Kind::Bend);
    for ((a, b), kind, graph) in counterparts() {
        let request = request(&case, &graph);
        assert_eq!(
            refusal(&mut case.placed, &request),
            (
                lowering::refused::Kind::REQUEST,
                format!(
                    "bad: {a} and {b}: a boundary's counterpart under {kind} is a boundary on the \
                     side it mirrors to"
                )
            ),
            "{kind}"
        );
    }
}

#[test]
fn a_boundary_ends_one_wire_that_runs_to_its_side() {
    let mut case = prepare("gf180mcuD", Kind::Bend);
    for name in ["edge_run_away", "edge_two_segments"] {
        let request = request(&case, &graph(name));
        assert_eq!(
            refusal(&mut case.placed, &request),
            (
                lowering::refused::Kind::REQUEST,
                "up: a boundary ends one segment, which runs up to it, at the cell's top edge"
                    .to_string()
            ),
            "{name}"
        );
    }
}
