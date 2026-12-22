// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of segments_test.py's requests, each drawing
//! applied as `apply_lowering` applied it: those of pins alone, no rows
//! (lowering_cases' `segments`), applied to a layout of no rows of the
//! bend's block, their shapes drawn before the routing first; and those on
//! segment_cases.py's specimens (rows_cases' `segments`), applied to the
//! specimen. Refusals, Unproven and conflicts in their whole words, a
//! conflict's with its room, as the Python said them.

use std::collections::BTreeMap;

use buffa::Message;
use geometry::Rect;
use lowering_cases::segments::{
    DIRECTIONS, KINDS as NATIVE_KINDS, PDKS, automatic, connected, interior, joined, just_past,
    merge_gaps, native_area, straps, tech, too_short,
};
use lowering_cases::{Given, drawn, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::segment_cases::{Kind as Specimen, build, ended};
use rows_cases::segments::{
    KINDS, along, bend_conflict, cross_net, each_way, landings, layer_change, mirrored, obstacle,
    on_a_layer_of_none, on_layers, reaching, reordered, reversed, splits, via_area,
};
use rows_cases::{Placed, bare, owned, points, rect_of, room_request};

use super::refusal;

/// `request`, one of the lowering's cases of no rows on the bend's block on
/// `pdk`, lowered and its drawing applied to a layout of no rows of that
/// block, its shapes drawn before the routing first: the layout and the
/// result.
fn applied(pdk: &str, request: lowering::Request) -> (Placed, lowering::Result) {
    let mut placed = bare(lowering_cases::no_rows::segment_block(pdk, "bend"), pdk);
    placed.draw_all(&request);
    let result = result_of(&first(request));
    placed.apply(&result);
    (placed, result)
}

/// `request`, one of the lowering's cases of no rows on the bend's block on
/// `pdk`, lowered, and its failure handed to the drawing's application on
/// a layout of no rows of that block, its shapes drawn before the routing
/// first, which refuses it and leaves the cell as it was, as
/// `apply_lowering` raised and left the layout (`Placed::apply_refused`):
/// the result.
fn refused_on(pdk: &str, request: lowering::Request) -> lowering::Result {
    let mut placed = bare(lowering_cases::no_rows::segment_block(pdk, "bend"), pdk);
    placed.draw_all(&request);
    let result = result_of(&first(request));
    placed.apply_refused(&result);
    result
}

/// `request` lowered on its specimen and applied to it.
fn applied_to(placed: &mut Placed, request: lowering::Request) -> lowering::Result {
    let result = result_of(&first(request));
    placed.apply(&result);
    result
}

/// The words of the failure that `result` gave, as the Python's error said
/// them (failure_words' `text`), of the kind `kind` of the lowering's
/// failure message.
fn failed(result: &lowering::Result, kind: &str) -> String {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let found = match &failure.failure {
        Some(lowering::__buffa::oneof::failure::Failure::Unproven(_)) => "unproven",
        Some(lowering::__buffa::oneof::failure::Failure::Conflict(_)) => "conflict",
        other => panic!("a failure of a kind: {other:?}"),
    };
    assert_eq!(found, kind);
    failure_words::text(&lowering_cases::failure(result))
}

/// The words of `request`'s conflict with the room that it needs, as the
/// Python's ConstraintError said them (lowered.py's `_failed`): the
/// conflict's, then the room's, which the room's request that the drawing
/// asks found (`room_request`).
fn conflict_with_room(request: lowering::Request) -> String {
    let result = result_of(&first(request.clone()));
    let conflict = failed(&result, "conflict");
    let room = result_of(&room_request(&request, &result));
    format!(
        "{conflict}\n{}",
        failure_words::room_describe(&lowering_cases::room(&room), None)
    )
}

/// The shapes that `drawn` drew, each with its owner, on `layer`.
fn on(drawn: &lowering::Drawn, layer: &str) -> Vec<(String, Rect)> {
    drawn
        .shapes
        .iter()
        .filter_map(|o| o.shape.as_option().map(|s| (o.owner.clone(), s)))
        .filter(|(_, s)| s.layer == layer)
        .map(|(owner, s)| (owner, rect_of(s)))
        .collect()
}

/// The shapes that `drawn` drew on `layer` by owner, the last of each, as a
/// dict of them keeps it.
fn by_owner(drawn: &lowering::Drawn, layer: &str) -> BTreeMap<String, Rect> {
    on(drawn, layer).into_iter().collect()
}

/// The one shape that `drawn` drew of `owner` on `layer`.
fn only(drawn: &lowering::Drawn, owner: &str, layer: &str) -> Rect {
    let found: Vec<Rect> = on(drawn, layer)
        .into_iter()
        .filter(|(o, _)| o == owner)
        .map(|(_, r)| r)
        .collect();
    let [one] = found[..] else {
        panic!("one shape of {owner} on {layer}: {found:?}");
    };
    one
}

/// The shapes that `drawn` drew, as a multiset (`Counter`): their messages,
/// in order.
fn multiset(drawn: &lowering::Drawn) -> Vec<Vec<u8>> {
    let mut found: Vec<Vec<u8>> = drawn
        .shapes
        .iter()
        .filter_map(|o| o.shape.as_option().map(Message::encode_to_vec))
        .collect();
    found.sort();
    found
}

/// The cell's pins of `placed`, as a multiset: their messages, in order.
fn pins_multiset(placed: &Placed) -> Vec<Vec<u8>> {
    let mut found: Vec<Vec<u8>> = placed
        .drawing
        .cell
        .pins
        .iter()
        .map(Message::encode_to_vec)
        .collect();
    found.sort();
    found
}

fn union(rects: &[Rect]) -> i128 {
    geometry::union_area(rects).expect("an area within 128 bits")
}

fn covered(rect: &Rect, by: &[Rect]) -> bool {
    geometry::covered(rect, by.iter().map(|r| Ok::<_, ()>(*r))).expect("read")
}

/// The gap between pads `a` and `b`, `b` after `a` along x (`horizontal`)
/// or y, within their common extent across it (the test's `_facing`).
fn facing(a: &Rect, b: &Rect, horizontal: bool) -> Rect {
    if horizontal {
        Rect::new(a.x1, a.y0.max(b.y0), b.x0, a.y1.min(b.y1))
    } else {
        Rect::new(a.x0.max(b.x0), a.y1, a.x1.min(b.x1), b.y0)
    }
}

/// A stretch along an axis, from and to, and the spans across it that a
/// union covers there.
type Section = (i64, i64, Vec<(i64, i64)>);

/// Cross sections of `rects` along x (`horizontal`) or y from `start` to
/// `stop`: each stretch between their edges, and the spans across that their
/// union covers there (the test's `_sections`).
fn sections(rects: &[Rect], horizontal: bool, start: i64, stop: i64) -> Vec<Section> {
    let mut edges: Vec<i64> = vec![start, stop];
    for r in rects {
        if horizontal {
            edges.extend([r.x0, r.x1]);
        } else {
            edges.extend([r.y0, r.y1]);
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let inside: Vec<i64> = edges
        .into_iter()
        .filter(|e| start <= *e && *e <= stop)
        .collect();
    inside
        .windows(2)
        .map(|w| {
            let (low, high) = (w[0], w[1]);
            let mut spans: Vec<(i64, i64)> = rects
                .iter()
                .filter(|r| {
                    let (a, b) = if horizontal {
                        (r.x0, r.x1)
                    } else {
                        (r.y0, r.y1)
                    };
                    a <= low && high <= b
                })
                .map(|r| {
                    if horizontal {
                        (r.y0, r.y1)
                    } else {
                        (r.x0, r.x1)
                    }
                })
                .collect();
            spans.sort_unstable();
            let mut merged: Vec<(i64, i64)> = Vec::new();
            for (lo, hi) in spans {
                match merged.last_mut() {
                    Some(last) if lo <= last.1 => last.1 = last.1.max(hi),
                    _ => merged.push((lo, hi)),
                }
            }
            (low, high, merged)
        })
        .collect()
}

/// The words of an escape's native area that no metal at the pin
/// qualifies, of a pin of no same-net metal rectangle that meets minimum
/// area.
const NATIVE: &str =
    "a: native area needs a containing same-net metal rectangle meeting minimum area";

/// A native area that the pin's metal must qualify: none, another net's,
/// another layer's, or metal as small as the pin, refused; another net's
/// metal at the other pin, unproven; large metal of the net's own, the
/// escape shorter than the layer's minimum area alone, the drawing applied
/// (segments_test.py).
#[test]
fn native_area_requires_existing_qualified_metal() {
    for pdk in PDKS {
        let tech = tech(pdk);
        for kind in NATIVE_KINDS {
            let request = native_area(pdk, kind);
            match kind {
                "valid" => {
                    let (_, result) = applied(pdk, request);
                    let wire = only(drawn(&result), "short_escape", "m2");
                    assert!(wire.area() < tech.area("m2").expect("m2's area"), "{pdk}");
                }
                "blocked" => {
                    let result = refused_on(pdk, request);
                    let words = failed(&result, "unproven");
                    let expected = if pdk == "sky130A" {
                        "short_escape (m2, link) and existing geometry (m2, b0) lack a proven \
                        separation; add a spatial order between the relevant segments, junctions \
                        or placed objects, or change the explicit path. No detour was chosen."
                    } else {
                        "short_escape (m2, link) and existing geometry (m2, b0) lack a proven \
                        separation of 0.31 um, by Ledare's relaxed space, which \
                        allow_min_space(...) would let stand at the least; add a spatial order \
                        between the relevant segments, junctions or placed objects, or change \
                        the explicit path. No detour was chosen."
                    };
                    assert_eq!(words, expected, "{pdk}");
                }
                _ => assert_eq!(
                    refused(&refused_on(pdk, request)),
                    (Kind::REQUEST, NATIVE.to_string()),
                    "{pdk} {kind}"
                ),
            }
        }
    }
}

/// An automatic native area: with qualified metal at the pin the escape
/// is credited it, shorter than the layer's minimum area alone; with the
/// pin's own metal alone, it falls back to an access sized for the area.
#[test]
fn automatic_native_area_credit_falls_back_to_sized_access() {
    for pdk in PDKS {
        let area = tech(pdk).area("m2").expect("m2's area");
        for qualified in [false, true] {
            let (_, result) = applied(pdk, automatic(pdk, qualified));
            let wire = only(drawn(&result), "escape", "m2");
            if qualified {
                assert!(wire.area() < area, "{pdk}");
            } else {
                assert!(wire.area() >= area, "{pdk}");
            }
        }
    }
}

/// Within the spacing, the pads' gap is filled where the wire, less tall
/// than they are, leaves it open, and not where the wire covers it
/// (decisions/routing.md, "The lowering fills the gap between two shapes of
/// one net ..."); either way the metal closes it.
#[test]
fn connected_via_pads_close_only_subspacing_run_notches() {
    for pdk in PDKS {
        for direction in DIRECTIONS {
            let right = direction == graph_rust_proto::ledare::routing::segment::Direction::RIGHT;
            for close in [true, false] {
                let case = connected(pdk, direction, close);
                let (_, result) = applied(pdk, case.request);
                let m2 = on(drawn(&result), "m2");
                let fills: Vec<Rect> = m2
                    .iter()
                    .filter(|(o, _)| o.starts_with("$pad_join:"))
                    .map(|(_, r)| *r)
                    .collect();
                let (a, b) = (
                    only(drawn(&result), "va", "m2"),
                    only(drawn(&result), "vb", "m2"),
                );
                let wire = only(drawn(&result), "bridge", "m2");
                let strip = facing(&a, &b, right);
                assert_eq!(
                    fills.len(),
                    usize::from(close && !covered(&strip, &[wire])),
                    "{pdk} {close}"
                );
                if close {
                    let mut by = vec![wire];
                    by.extend(fills.iter().copied());
                    assert!(covered(&strip, &by), "{pdk}");
                }
                if let Some(fill) = fills.first() {
                    let expected = if right {
                        (case.gap, case.upper.height())
                    } else {
                        (case.upper.width(), case.gap)
                    };
                    assert_eq!((fill.width(), fill.height()), expected, "{pdk}");
                }
            }
        }
    }
}

/// An m2 run from a via at an m1 pin to a via up to m3, which nothing but
/// the run holds: the vias' pads are one conductor with the wire, so the
/// run is as short as the three together meet m2's minimum area, nearer
/// than a wire of that area alone, and the pads overlap.
#[test]
fn a_runs_minimum_area_counts_the_pads_at_its_ends() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let (grid, wide) = (tech.grid(), tech.width("m2").expect("m2's width"));
        let area = i128::from(tech.area("m2").expect("m2's area"));
        for direction in DIRECTIONS {
            let right = direction == graph_rust_proto::ledare::routing::segment::Direction::RIGHT;
            let (_, result) = applied(pdk, joined(pdk, direction, None, true));
            let at = points(drawn(&result));
            let axis = |p: (i64, i64)| if right { p.0 } else { p.1 };
            let length = axis(at["vb"]) - axis(at["va"]);
            let alone = -(-tech.area("m2").expect("m2's area")).div_euclid(wide) - wide;
            assert!(length < alone, "{pdk}");
            let m2 = by_owner(drawn(&result), "m2");
            let owners: Vec<&str> = m2.keys().map(String::as_str).collect();
            assert_eq!(owners, ["link", "va", "vb"], "{pdk}");
            assert!(m2["va"].overlaps(&m2["vb"]), "{pdk}");
            let all: Vec<Rect> = m2.values().copied().collect();
            assert!(union(&all) >= area, "{pdk}");
            if length > grid {
                let (dx, dy) = if right { (-grid, 0) } else { (0, -grid) };
                let wire = m2["link"];
                let nearer = [
                    m2["va"],
                    m2["vb"].moved(dx, dy),
                    Rect::new(wire.x0, wire.y0, wire.x1 + dx, wire.y1 + dy),
                ];
                assert!(union(&nearer) < area, "{pdk}");
            } else {
                assert!(
                    i128::from(m2["va"].area().max(m2["vb"].area())) >= area,
                    "{pdk}"
                );
            }
        }
    }
}

/// The run's vias held so that their m2 pads overlap, touch, nearly touch
/// or stand a spacing apart: within the spacing, the lowering fills the
/// gap across the smaller pad where the wire leaves it open, so that the
/// metal is one conductor at least that wide all along.
#[test]
fn vias_that_a_run_joins_merge_without_a_notch_or_a_neck() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let space = tech.space("m2", None).expect("m2's space");
        let area = i128::from(tech.area("m2").expect("m2's area"));
        for direction in DIRECTIONS {
            let horizontal =
                direction == graph_rust_proto::ledare::routing::segment::Direction::RIGHT;
            for gap in merge_gaps(pdk) {
                let (_, result) = applied(pdk, joined(pdk, direction, Some(gap), false));
                let m2 = on(drawn(&result), "m2");
                let pads = by_owner(drawn(&result), "m2");
                let (a, b) = (pads["va"], pads["vb"]);
                assert_eq!(if horizontal { b.x0 - a.x1 } else { b.y0 - a.y1 }, gap);
                let fills = m2
                    .iter()
                    .filter(|(o, _)| o.starts_with("$pad_join:"))
                    .count();
                let wire = only(drawn(&result), "link", "m2");
                let open = 0 < gap && gap < space && !covered(&facing(&a, &b, horizontal), &[wire]);
                assert_eq!(fills, usize::from(open), "{pdk} {gap}");
                let rects: Vec<Rect> = m2.iter().map(|(_, r)| *r).collect();
                assert!(union(&rects) >= area);
                let across = if horizontal {
                    a.height().min(b.height())
                } else {
                    a.width().min(b.width())
                };
                let least = if gap < space {
                    across
                } else {
                    tech.width("m2").expect("m2's width")
                };
                let (start, stop) = if horizontal {
                    (a.x0, b.x1)
                } else {
                    (a.y0, b.y1)
                };
                for (low, high, spans) in sections(&rects, horizontal, start, stop) {
                    let [(lo, hi)] = spans[..] else {
                        panic!("one span at {low}..{high}: {spans:?}");
                    };
                    assert!(hi - lo >= least, "{low}..{high}");
                }
            }
        }
    }
}

/// An m1 wire leaves a rail's pin and lifts to m2 past the rail's end, as
/// far past it as an order against a wall puts the via: within the
/// spacing, the pad and the rail leave a slot above the wire, which the
/// lowering fills; beyond it, nothing.
#[test]
fn a_pad_just_past_its_native_metal_closes_only_a_subspacing_notch() {
    for pdk in PDKS {
        for close in [true, false] {
            let case = just_past(pdk, close);
            let (_, result) = applied(pdk, case.request);
            let pad = only(drawn(&result), "v", "m1");
            assert_eq!(pad.x0 - case.rail.x1, case.gap);
            let fills: Vec<(String, String, Rect)> = drawn(&result)
                .shapes
                .iter()
                .filter(|o| o.owner.starts_with("$native_end:"))
                .filter_map(|o| o.shape.as_option())
                .map(|s| (s.layer.clone(), s.net.clone(), rect_of(s)))
                .collect();
            assert_eq!(fills.len(), usize::from(close), "{pdk}");
            if let Some(fill) = fills.first() {
                let rail = case.rail;
                assert_eq!(
                    *fill,
                    (
                        "m1".to_string(),
                        "link".to_string(),
                        Rect::new(rail.x1, rail.y0.max(pad.y0), pad.x0, rail.y1.min(pad.y1))
                    )
                );
            }
        }
    }
}

/// Another strap lands on the rail at a pin of its own: the pad, taller
/// than the wire, puts the fill nearer than a space below the strap. Both
/// touch the rail, so the fill joins the pins that the rail holds, and
/// isn't checked against the strap.
#[test]
fn the_fill_joins_the_straps_on_its_native_metal() {
    for pdk in PDKS {
        let case = straps(pdk);
        let (_, result) = applied(pdk, case.request);
        let shapes = by_owner(drawn(&result), "m1");
        let fills: Vec<&Rect> = shapes
            .iter()
            .filter(|(o, _)| o.starts_with("$native_end:"))
            .map(|(_, r)| r)
            .collect();
        let [fill] = fills[..] else {
            panic!("one fill: {fills:?}");
        };
        let strap = shapes["strap"];
        assert_eq!(strap.y0, case.top, "{pdk}");
        assert!(fill.x0 - strap.x1 < case.space, "{pdk}");
        assert!(strap.y0 - fill.y1 < case.space, "{pdk}");
    }
}

/// Two m2 segments through a junction between pins two grid steps apart:
/// the run's minimum area refuses them, a conflict of no room, as the
/// layout has no native rows.
#[test]
fn run_area_still_rejects_a_too_short_split_wire() {
    let found: Vec<String> = PDKS
        .iter()
        .map(|pdk| failed(&refused_on(pdk, too_short(pdk)), "conflict"))
        .collect();
    assert_eq!(
        found,
        [
            "contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= \
            0.335 um:\n  a: native m2 pin window lower x: a.x >= 0 um\n  run of one, two: \
            minimum area: b.x >= a.x + 0.345 um\n  b: native m2 pin window upper x: b.x <= 0.01 \
            um"
            .to_string(),
            "contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= \
            0.23 um:\n  a: native m2 pin window lower x: a.x >= 0 um\n  run of one, two: minimum \
            area: b.x >= a.x + 0.24 um\n  b: native m2 pin window upper x: b.x <= 0.01 um"
                .to_string(),
        ]
    );
}

/// A joint inside a run on m2, at its via up to m3: the joint and the via
/// stand at x = 2 um, the run's two segments one run, the via drawn, and
/// the run's second segment exported, not its whole run (`Export.run`
/// unset), so link's one pin is that segment's own wire, in what the
/// lowering drew and in the cell; and a foreign net's obstacle inside the
/// run, unproven, the cell as it was.
#[test]
fn interior_joint_keeps_branch_via_order_and_export() {
    for pdk in PDKS {
        let (placed, result) = applied(pdk, interior(pdk, false));
        let at = points(drawn(&result));
        // The run is drawn whole as its first segment's; the second's wire
        // reaches from the via's point to b's, as wide as the run.
        let run = only(drawn(&result), "one", "m2");
        let half = (run.y1 - run.y0) / 2;
        let wire = Rect::new(at["via"].0 - half, run.y0, at["b"].0 + half, run.y1);
        assert!(run.x0 < wire.x0 && wire.x1 == run.x1, "{pdk}: {run:?}");
        let exported: Vec<(String, String, Rect)> = drawn(&result)
            .pins
            .iter()
            .filter_map(|p| p.shape.as_option().map(|s| (p.net.clone(), s)))
            .map(|(net, s)| (net, s.layer.clone(), rect_of(s)))
            .collect();
        assert_eq!(
            exported,
            [("link".to_string(), "m2".to_string(), wire)],
            "{pdk}"
        );
        let applied: Vec<(String, Rect)> = placed
            .drawing
            .cell
            .pins
            .iter()
            .filter(|p| p.net == "link")
            .map(|p| {
                let at = p.rect.as_option().expect("the pin's rectangle");
                (p.layer.clone(), rect_of_message(at))
            })
            .collect();
        assert_eq!(applied, [("m2".to_string(), wire)], "{pdk}");
        assert_eq!(at["joint"], (2000, 0), "{pdk}");
        assert_eq!(at["via"], at["joint"], "{pdk}");
        assert!(
            drawn(&result)
                .runs
                .iter()
                .any(|r| r.name == "one" && r.segments == ["one", "two"])
        );
        assert!(drawn(&result).shapes.iter().any(|o| o.owner == "via"));
        let blocked = refused_on(pdk, interior(pdk, true));
        let expected = if pdk == "sky130A" {
            "one (m2, link) and existing geometry (m2, b0) lack a proven separation; add a \
            spatial order between the relevant segments, junctions or placed objects, or change \
            the explicit path. No detour was chosen."
        } else {
            "one (m2, link) and existing geometry (m2, b0) lack a proven separation of 0.31 um, \
            by Ledare's relaxed space, which allow_min_space(...) would let stand at the least; add \
            a spatial order between the relevant segments, junctions or placed objects, or \
            change the explicit path. No detour was chosen."
        };
        assert_eq!(failed(&blocked, "unproven"), expected, "{pdk}");
    }
}

/// Each segment of each specimen split at a junction of its own draws the
/// same shapes as the specimen built; the junction has its point, and the
/// segment's run holds both its pieces.
#[test]
fn split_each_segment_keeps_bends_branches_and_vias() {
    for pdk in rows_cases::segments::PDKS {
        for kind in KINDS {
            let old = build(pdk, kind);
            let expected = multiset(drawn(&old.result));
            for (original, mut case, request) in splits(pdk, kind) {
                let result = applied_to(&mut case.placed, request);
                assert_eq!(
                    multiset(drawn(&result)),
                    expected,
                    "{pdk} {kind:?} {}",
                    original.name
                );
                let joint = format!("{}.split", original.name);
                assert!(points(drawn(&result)).contains_key(&joint));
                let rest = format!("{}.rest", original.name);
                let run = drawn(&result)
                    .runs
                    .iter()
                    .find(|r| r.segments.contains(&original.name))
                    .expect("a run of the segment");
                assert!(run.segments.contains(&original.name) && run.segments.contains(&rest));
            }
        }
    }
}

/// Each specimen's segments spelled the other way draw the same shapes,
/// and the finished cell the same pins, as the specimen built.
#[test]
fn reversing_endpoint_spelling_preserves_physical_geometry() {
    for pdk in rows_cases::segments::PDKS {
        for kind in KINDS {
            let original = build(pdk, kind);
            let (mut case, request) = reversed(pdk, kind);
            let result = applied_to(&mut case.placed, request);
            assert_eq!(multiset(drawn(&result)), multiset(drawn(&original.result)));
            case.placed.finished();
            assert_eq!(
                pins_multiset(&case.placed),
                pins_multiset(&original.placed),
                "{pdk} {kind:?}"
            );
        }
    }
}

/// a's correspondence with itself mirrored across x or y holds its point
/// at its pin's middle on that axis; without the dogleg's order, the order
/// completion relates the spine and R1, which keeps the spine's m1 m1's
/// space left of R1.
#[test]
fn native_pin_mirror_axes_and_a_completed_obstacle_order() {
    use graph_rust_proto::ledare::routing::correspondence::Transform;
    use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
    for (mut case, transform, request) in mirrored() {
        let result = applied_to(&mut case.placed, request);
        let pin = case
            .pins
            .iter()
            .find(|p| p.name == "R0.a")
            .and_then(|p| p.shape.as_option())
            .map(rect_of)
            .expect("R0.a");
        match transform {
            Some(transform) => {
                let a = points(drawn(&result))["a"];
                if transform == Transform::MIRROR_X {
                    assert_eq!(a.0, (pin.x0 + pin.x1).div_euclid(2));
                } else {
                    assert_eq!(a.1, (pin.y0 + pin.y1).div_euclid(2));
                }
            }
            None => {
                assert!(drawn(&result).orders.iter().any(|o| {
                    o.direction.as_known() == Some(Order::LEFT_TO_RIGHT)
                        && o.items == ["link.spine", "R1"]
                        && o.layers == ["m1"]
                }));
                let spine = geometry::Rect::bounding(
                    on(drawn(&result), "m1")
                        .into_iter()
                        .filter(|(o, _)| o == "link.spine")
                        .map(|(_, r)| r),
                )
                .expect("the spine's m1");
                let space = case
                    .placed
                    .inputs
                    .tech
                    .space("m1", None)
                    .expect("m1's space");
                assert!(spine.x1 + space <= case.object("R1").x0);
            }
        }
    }
}

/// A reaching junction that ends one segment, and a reaching end that no
/// correspondence pairs, refused.
#[test]
fn a_reaching_junction_ends_one_segment_that_a_counterpart_holds() {
    let [ends_one, loose] = reaching();
    assert_eq!(
        [refusal(ends_one), refusal(loose)],
        [
            (
                Kind::REQUEST,
                "link.after_rise: a reaching junction ends one segment".to_string()
            ),
            (
                Kind::REQUEST,
                "link.end: a reaching junction needs a counterpart in a correspondence, which \
                holds it"
                    .to_string()
            ),
        ]
    );
}

/// The dogleg's nodes and segments in reverse draw the same cell, finished
/// with its column at the ends of its lists, as the dogleg built.
#[test]
fn reordering_declarations_does_not_change_geometry() {
    let reference = build("gf180mcuD", Specimen::Dogleg);
    let (mut case, request) = reordered();
    applied_to(&mut case.placed, request);
    ended(&mut case.placed, &case.column);
    assert_eq!(case.placed.finished(), reference.cell);
}

/// The bend's rise turned down contradicts its pins: a conflict naming the
/// rise and the pins' windows, with the room that it needs.
#[test]
fn bend_direction_conflict_names_segment_and_pins() {
    assert_eq!(
        conflict_with_room(bend_conflict()),
        "contradictory geometry constraints: these 6 can't all hold, as \
                                they add up to 0 >= 1.35 um:\n  frame r1's r1_lift aligned with \
                                frame r0's r0: $row.r1_lift = -1.67 um\n  r1 above r1_lift as \
                                far as the rules ask: $row.r1 >= $row.r1_lift + 2.77 um\n  b: \
                                native m1 pin window lower y: b.y >= $row.r1 + 6.355 \
                                um\n  link.across: right alignment: link.after_rise.y = \
                                b.y\n  run of link.rise: minimum area: a.y >= link.after_rise.y \
                                + 0.4 um\n  a: native m1 pin window upper y: a.y <= 6.505 \
                                um\nMore room between the rows wouldn't let them all hold: \
                                whatever the gaps between the rows and the frames, every row's \
                                order and x within its frame kept: these 6 can't all hold, as \
                                they add up to 0 >= 11.45 um:\n  frame r1's r1_lift aligned with \
                                frame r0's r0: $row.r1_lift = -1.67 um\n  r1 above r1_lift at \
                                least as far as placed: $row.r1 >= $row.r1_lift + 12.87 um\n  b: \
                                native m1 pin window lower y: b.y >= $row.r1 + 6.355 \
                                um\n  link.across: right alignment: link.after_rise.y = \
                                b.y\n  run of link.rise: minimum area: a.y >= link.after_rise.y \
                                + 0.4 um\n  a: native m1 pin window upper y: a.y <= 6.505 um"
    );
}

#[test]
fn layer_change_requires_explicit_via() {
    assert_eq!(
        refusal(layer_change()),
        (
            Kind::REQUEST,
            "link.rise: a is not an endpoint on m3; declare a Via for a layer change".to_string()
        )
    );
}

#[test]
fn cross_net_branch_is_rejected() {
    assert_eq!(
        refusal(cross_net()),
        (
            Kind::REQUEST,
            "['a', 'b', 'link.after_rise']: graph component needs terminals on exactly one named \
        net, or none and exports on one, got ['link', 'wrong']"
                .to_string()
        )
    );
}

/// An obstacle of another net in the spine's way, unproven; the same
/// layout accepts the obstacle as an object that an order keeps the spine
/// left of.
#[test]
fn obstacle_needs_a_selected_side() {
    let (mut case, [alone, repaired]) = obstacle();
    let refused = result_of(&first(alone));
    case.placed.apply_refused(&refused);
    assert_eq!(
        failed(&refused, "unproven"),
        "link.spine (m1, link) and existing geometry (m1, b0) lack a proven separation of 0.255 \
        um, by Ledare's relaxed space, which allow_min_space(...) would let stand at the least; add \
        a spatial order between the relevant segments, junctions or placed objects, or change \
        the explicit path. No detour was chosen."
    );
    applied_to(&mut case.placed, repaired);
}

/// The lift right of R0 keeps its largest drawn space, m3's, from R0
/// standing for every layer; standing for m1, only its m1 pad keeps m1's,
/// and its other pads a grid; standing for diffusion, every pad keeps a
/// grid. An order on m2, where R0 has no shape, is refused.
#[test]
fn an_object_on_layers_keeps_their_spacing_and_a_grid() {
    let mut apart: Vec<BTreeMap<String, i64>> = Vec::new();
    let mut found_tech = None;
    for (mut case, _, request) in on_layers() {
        let result = applied_to(&mut case.placed, request);
        let r0 = case.object("R0");
        let pads: BTreeMap<String, i64> = drawn(&result)
            .shapes
            .iter()
            .filter(|o| o.owner == "a_lift")
            .filter_map(|o| o.shape.as_option())
            .map(|s| (s.layer.clone(), rect_of(s).x0 - r0.x1))
            .collect();
        apart.push(pads);
        found_tech = Some(tech("sky130A"));
    }
    let tech = found_tech.expect("the rules");
    let space = |layer: &str| tech.space(layer, None).expect("the space");
    assert!(space("m1") < space("m3"));
    let (every, m1, diff) = (&apart[0], &apart[1], &apart[2]);
    assert_eq!(*every.values().min().expect("pads"), space("m3"));
    assert_eq!(m1["m1"], space("m1"));
    assert!(*m1.values().min().expect("pads") >= tech.grid());
    assert!(m1["m1"] < every["m1"]);
    assert_eq!(*diff.values().min().expect("pads"), tech.grid());
    assert_eq!(
        refusal(on_a_layer_of_none()),
        (
            Kind::REQUEST,
            "orders[0]: R0 has no shape on m2".to_string()
        )
    );
}

/// The pin's window as a resistor's head drew it before its rows, 0.81 um
/// wide and 0.23 um tall: the via's m1 pad is taller than the window,
/// which says so; turned on its side, the window is too narrow instead.
/// Each with the room that it needs.
#[test]
fn direct_via_landing_must_fit_native_terminal() {
    let found: Vec<String> = landings()
        .into_iter()
        .map(|(_, request)| conflict_with_room(request))
        .collect();
    assert_eq!(
        found,
        [
            "contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= \
            0.15 um:\n  a: native m1 pin window lower y (the m1 that lands on it, 0.38 um tall, \
            is taller than the window, 0.23 um): a.y >= 6.505 um\n  a: native m1 pin window \
            upper y (the m1 that lands on it, 0.38 um tall, is taller than the window, 0.23 um): \
            a.y <= 6.355 um\nMore room between the rows wouldn't let them all hold: whatever the \
            gaps between the rows and the frames, every row's order and x within its frame kept: \
            these 2 can't all hold, as they add up to 0 >= 0.15 um:\n  a: native m1 pin window \
            lower y (the m1 that lands on it, 0.38 um tall, is taller than the window, 0.23 um): \
            a.y >= 6.505 um\n  a: native m1 pin window upper y (the m1 that lands on it, 0.38 um \
            tall, is taller than the window, 0.23 um): a.y <= 6.355 um"
                .to_string(),
            "contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= \
            0.03 um:\n  a: native m1 pin window lower x (the m1 that lands on it, 0.26 um wide, \
            is wider than the window, 0.23 um): a.x >= 0.015 um\n  a: native m1 pin window upper \
            x (the m1 that lands on it, 0.26 um wide, is wider than the window, 0.23 um): a.x <= \
            -0.015 um\nMore room between the rows wouldn't let them all hold: whatever the gaps \
            between the rows and the frames, every row's order and x within its frame kept: \
            these 2 can't all hold, as they add up to 0 >= 0.03 um:\n  a: native m1 pin window \
            lower x (the m1 that lands on it, 0.26 um wide, is wider than the window, 0.23 um): \
            a.x >= 0.015 um\n  a: native m1 pin window upper x (the m1 that lands on it, 0.26 um \
            wide, is wider than the window, 0.23 um): a.x <= -0.015 um"
                .to_string(),
        ]
    );
}

/// A pin lying across: the via's m1 pad, taller than the pin as m1 runs,
/// fits turned along it, and lands so, within the pin; a pin tall enough
/// for the pad as m1 runs keeps it so.
#[test]
fn a_via_pad_lies_along_a_pin_that_holds_it_only_so() {
    let mut cases = along();
    let (mut wide_case, wide, wide_request) = cases.pop().expect("two");
    let (mut across_case, across, across_request) = cases.pop().expect("two");
    let result = applied_to(&mut across_case.placed, across_request);
    let pad = only(drawn(&result), "lift", "m1");
    assert!(pad.width() > pad.height());
    assert!(rect_of_message(&across).contains(&pad));
    let result = applied_to(&mut wide_case.placed, wide_request);
    let pad = only(drawn(&result), "lift", "m1");
    assert_eq!(pad.height(), 380);
    assert!(rect_of_message(&wide).contains(&pad));
}

fn rect_of_message(r: &cell_rust_proto::ledare::Rect) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// A gf180mcuD m3 pin 380 nm wide and 800 nm tall holds a via3's two cuts
/// along y turned, 380 by 800: stated two along y, the via lands so,
/// within the pin.
#[test]
fn each_way_of_a_vias_cuts_fits_its_pin_alone() {
    let (mut case, window, request) = each_way();
    let result = applied_to(&mut case.placed, request);
    let cuts: Vec<Rect> = owned(drawn(&result), "lift")
        .into_iter()
        .filter(|s| s.layer == "via3")
        .map(rect_of)
        .collect();
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    assert_eq!(cuts[0].cx(), cuts[1].cx());
    let pad = only(drawn(&result), "lift", "m3");
    assert_eq!((pad.width(), pad.height()), (380, 800));
    assert!(rect_of_message(&window).contains(&pad));
}

/// The transition's lifts keep one cut: m1 joins a long native arm, its
/// pad under m1's area; m2 is only an intermediate stack pad, at least
/// m2's area; the arm at least m1's.
#[test]
fn via_area_is_shared_only_on_incident_segment_layers() {
    let (mut case, request) = via_area();
    let result = applied_to(&mut case.placed, request);
    let tech = tech("gf180mcuD");
    let area = |layer: &str| tech.area(layer).expect("the area");
    let pads: BTreeMap<String, Rect> = drawn(&result)
        .shapes
        .iter()
        .filter(|o| o.owner == "a_lift")
        .filter_map(|o| o.shape.as_option())
        .map(|s| (s.layer.clone(), rect_of(s)))
        .collect();
    assert!(pads["m1"].area() < area("m1"));
    assert!(pads["m2"].area() >= area("m2"));
    let arm = owned(drawn(&result), "native_a")[0];
    assert!(rect_of(arm).area() >= area("m1"));
}
