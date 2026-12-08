// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! native_access_test.py's `NativeAccessTest` built in Rust
//! (native_access_cases): each case run through the lowering's program, as
//! lowered.py's `result_of` ran it, and held to what its Python test held
//! of what the lowering drew (`apply_lowering`'s `DrawnGraph`, the
//! lowering's own drawing): its shapes by their owners, its points and its
//! access bounds; and each refusal by its kind, whole. What the Python
//! measured of the layout that it applied a drawing to, and the words of
//! each proof's lack, are the drawing's cases' (draw/lowering_cases'
//! native_access_applied_test), as no part of the routing may depend on
//! the drawing.

use std::collections::{BTreeMap, BTreeSet};

use failures::{Failure, Lacking};
use geometry::Rect;
use lowering_cases::{drawn, failure, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use native_access_cases::{
    BAR, NET, betweens, collectors, joins, m5_independent, narrow_notches, notches,
    rail_order_m5_m3_independent,
};

/// The rectangle of a shape of the lowering's.
fn rect_of(shape: &cell_rust_proto::ledare::Shape) -> Rect {
    let r = shape.rect.as_option().expect("a rect");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// `nm` in um, as the lowering's words write a length: its least digits,
/// no trailing zero.
fn um(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let whole = format!("{sign}{}.{:03}", nm.abs() / 1000, nm.abs() % 1000);
    whole
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// What the lowering drew of `request`.
fn lowered(request: &lowering::Request) -> lowering::Drawn {
    drawn(&result_of(&first(request.clone()))).clone()
}

/// The shapes whose owners `owned` takes, their rectangles in order.
fn owned_by(drawing: &lowering::Drawn, owned: impl Fn(&str) -> bool) -> Vec<Rect> {
    drawing
        .shapes
        .iter()
        .filter(|s| owned(&s.owner))
        .map(|s| rect_of(s.shape.as_option().expect("a shape")))
        .collect()
}

/// A shape as a Python `Shape`'s equality and hash take it: its layer, its
/// net, its rectangle and whether it is a relaxed strip, not what drew it
/// nor its scope.
type Equal = (String, String, Rect, bool);

fn equal(shape: &cell_rust_proto::ledare::Shape) -> Equal {
    (
        shape.layer.clone(),
        shape.net.clone(),
        rect_of(shape),
        shape.relaxed_strip,
    )
}

/// Each drawn shape, its owner left out, counted: what the Python's
/// `Counter(s for _, s in drawn.shapes)` compared.
fn counted(drawing: &lowering::Drawn) -> BTreeMap<Equal, usize> {
    let mut found = BTreeMap::new();
    for owned in &drawing.shapes {
        *found
            .entry(equal(owned.shape.as_option().expect("a shape")))
            .or_insert(0) += 1;
    }
    found
}

/// Each point's height by its name, the last of a name, as the Python's
/// dict of them kept it.
fn heights(drawing: &lowering::Drawn) -> BTreeMap<String, i64> {
    drawing
        .points
        .iter()
        .map(|p| (p.name.clone(), p.y))
        .collect()
}

#[test]
fn a_join_closes_only_a_gap_under_the_space() {
    for join in joins() {
        let at = (join.pdk, join.side, join.gap);
        let drawing = lowered(&join.request);
        let patches = owned_by(&drawing, |owner| owner == "$native_join:access");
        let expected = usize::from(0 < join.gap && join.gap < join.space);
        assert_eq!(patches.len(), expected, "{at:?}");
        if let Some(patch) = patches.first() {
            assert_eq!(patch.height(), join.gap, "{at:?}");
            assert_eq!(patch.width(), join.pad.width(), "{at:?}");
            assert!(patch.touches(&BAR), "{at:?}");
            assert!(patch.touches(&join.pad), "{at:?}");
        }
    }
}

#[test]
fn a_notch_closes_a_landings_gap_to_other_metal_of_its_net() {
    for notch in notches() {
        let at = (notch.pdk, notch.side, notch.gap, notch.strap);
        let result = result_of(&first(notch.request.clone()));
        if notch.strap.x0 != -1000 {
            // The strap overlaps the pad across the lane by a grid step
            // under m1's least width: no fill is drawn, and the proof lacks
            // the gap that the strap leaves beside the landing's pad and its
            // escape, one conductor with it.
            let Failure::Unproven(unproven) = failure(&result) else {
                panic!("{at:?}: an Unproven: {result:?}");
            };
            let lacks: BTreeSet<(String, String)> = unproven
                .lacks
                .iter()
                .map(|lack| (lack.first.clone(), lack.second.clone()))
                .collect();
            assert_eq!(
                lacks,
                BTreeSet::from([
                    ("escape".to_string(), "existing geometry".to_string()),
                    ("landing".to_string(), "existing geometry".to_string()),
                ]),
                "{at:?}"
            );
            // What the Python's words held of the first pair: one conductor
            // on m1 whose gap the proof lacks under m1's space, no fill
            // closing it, as their common extent across it is under m1's
            // least width.
            let Lacking::Unfilled(unfilled) = &unproven.lacking else {
                panic!("{at:?}: a gap unfilled: {unproven:?}");
            };
            assert_eq!(
                (
                    unfilled.first.as_str(),
                    unfilled.first_net.as_str(),
                    unfilled.second.as_str(),
                    unfilled.second_net.as_str(),
                    unfilled.layer.as_str(),
                    unfilled.space,
                    unfilled.fill,
                    unfilled.least,
                ),
                (
                    "escape",
                    NET,
                    "existing geometry",
                    NET,
                    "m1",
                    notch.space,
                    false,
                    notch.width
                ),
                "{at:?}"
            );
            assert!(unfilled.gap < notch.space, "{at:?}: {unfilled:?}");
            assert!(
                unfilled.across.is_some_and(|across| across < notch.width),
                "{at:?}: {unfilled:?}"
            );
            continue;
        }
        let drawing = drawn(&result);
        let fills = owned_by(drawing, |owner| owner.starts_with("$native_notch:access"));
        let expected = usize::from(0 < notch.gap && notch.gap < notch.space);
        assert_eq!(fills.len(), expected, "{at:?}");
        if let Some(fill) = fills.first() {
            assert_eq!(fill.height(), notch.gap, "{at:?}");
            assert_eq!(fill.width(), notch.pad.width(), "{at:?}");
            assert!(fill.touches(&notch.strap), "{at:?}");
            assert!(fill.touches(&notch.pad), "{at:?}");
        }
    }
}

#[test]
fn a_narrow_notch_beside_a_landing_is_lacked() {
    for notch in narrow_notches() {
        let result = result_of(&first(notch.request.clone()));
        if notch.across < notch.width {
            let Failure::Unproven(unproven) = failure(&result) else {
                panic!("an Unproven: {result:?}");
            };
            let Lacking::Unfilled(unfilled) = &unproven.lacking else {
                panic!("a gap unfilled: {unproven:?}");
            };
            assert_eq!(
                (
                    unfilled.first.as_str(),
                    unfilled.first_net.as_str(),
                    unfilled.second.as_str(),
                    unfilled.second_net.as_str(),
                    unfilled.layer.as_str(),
                    unfilled.gap,
                    unfilled.across,
                    unfilled.least,
                ),
                (
                    "landing",
                    NET,
                    "existing geometry",
                    NET,
                    "m1",
                    225,
                    Some(225),
                    230
                ),
            );
            continue;
        }
        let fills = owned_by(drawn(&result), |owner| owner.starts_with("$native_fill:"));
        assert_eq!(
            fills,
            vec![Rect::new(
                notch.pad.x1,
                notch.pad.y0,
                notch.strap.x0,
                notch.pad.y0 + notch.across
            )]
        );
    }
}

#[test]
fn a_collectors_bounds_are_its_explicit_orders_and_follow_the_floor() {
    for case in collectors() {
        let pdk = case.pdk;
        let actual = lowered(&case.actual);
        assert!(!actual.access_bounds.is_empty(), "{pdk}");
        // Each bound's obstacle the floor, as a Python `Shape` equals it.
        for bound in &actual.access_bounds {
            let obstacle = bound.obstacle.as_option().expect("an obstacle");
            assert_eq!(
                equal(obstacle),
                ("m1".to_string(), "b0".to_string(), case.floors[0], false),
                "{pdk}"
            );
        }
        // The same drawing with the floor below each via by an order and
        // its accesses dropped, and with the layout's shapes and the
        // accesses in reverse.
        assert_eq!(counted(&lowered(&case.explicit)), counted(&actual), "{pdk}");
        assert_eq!(counted(&lowered(&case.reversed)), counted(&actual), "{pdk}");
        // The floor 500 nm lower takes the spine, collector.via1, lower.
        let spine = |drawing: &lowering::Drawn| heights(drawing)["collector.via1"];
        assert!(spine(&lowered(&case.lowered)) < spine(&actual), "{pdk}");
        // A window straddling another net's metal near the pins doesn't
        // choose above or below it.
        let (kind, words) = refused(&result_of(&first(case.blocked.clone())));
        let o = case.obstacle;
        assert_eq!(
            (kind, words),
            (
                lowering::refused::Kind::GEOMETRY,
                format!(
                    "collector.access0: native m1 (b0) ({}, {})-({}, {}) um obstructs the \
                     selected access lane alongside its window; select another native window",
                    um(o.x0),
                    um(o.y0),
                    um(o.x1),
                    um(o.y1)
                )
            ),
            "{pdk}"
        );
        // The layer edit: a and b collected on a track named bus on m2 or
        // m3, its first wire bus.bus0.
        for (layer, request) in &case.edits {
            let drawing = lowered(request);
            assert!(
                drawing.shapes.iter().any(|s| s.owner == "bus.bus0"
                    && s.shape.as_option().expect("a shape").layer == *layer),
                "{pdk}, {layer}"
            );
        }
    }
}

#[test]
fn a_collector_between_two_rows_takes_each_contact_from_its_side() {
    for case in betweens() {
        let pdk = case.pdk;
        let drawing = lowered(&case.request);
        let at = heights(&drawing);
        let (low, high) = (at["track.via0"], at["track.via1"]);
        assert_eq!(low, high, "{pdk}");
        assert!(low > case.under_b.y1, "{pdk}");
        assert!(low < case.over_a.y0, "{pdk}");
        let bounds: BTreeSet<(String, i32)> = drawing
            .access_bounds
            .iter()
            .map(|b| (b.access.clone(), b.side.to_i32()))
            .collect();
        assert_eq!(
            bounds,
            BTreeSet::from([
                (
                    "track.access0".to_string(),
                    graph_rust_proto::ledare::routing::access_bound::Side::BELOW as i32
                ),
                (
                    "track.access1".to_string(),
                    graph_rust_proto::ledare::routing::access_bound::Side::ABOVE as i32
                ),
            ]),
            "{pdk}"
        );
        // Each escape reaches from its contact to the track, the last of
        // its name, as the Python's dict kept it.
        let escapes: BTreeMap<String, Rect> = drawing
            .shapes
            .iter()
            .filter(|s| s.owner.starts_with("track.escape"))
            .map(|s| {
                (
                    s.owner.clone(),
                    rect_of(s.shape.as_option().expect("a shape")),
                )
            })
            .collect();
        let (up, down) = (escapes["track.escape0"], escapes["track.escape1"]);
        assert!(up.y0 <= case.a.y1 && up.y1 >= low, "{pdk}");
        assert!(down.y0 <= low && down.y1 >= case.b.y0, "{pdk}");
    }
}

#[test]
fn an_m1_lanes_bound_is_unaffected_by_an_m5_segment_elsewhere() {
    for case in m5_independent() {
        let pdk = case.pdk;
        let without = lowered(&case.without_m5);
        let with = lowered(&case.with_m5);
        assert!(
            with.shapes.iter().any(|s| s.owner == "m5_run"
                && s.shape.as_option().expect("a shape").layer == "m5"),
            "{pdk}: m5 segment must be drawn"
        );
        assert!(!without.access_bounds.is_empty(), "{pdk}");
        assert_eq!(with.access_bounds, without.access_bounds, "{pdk}");
        let (h_without, h_with) = (heights(&without), heights(&with));
        assert_eq!(
            h_with["collector.via0"], h_without["collector.via0"],
            "{pdk}"
        );
        assert_eq!(
            h_with["collector.via1"], h_without["collector.via1"],
            "{pdk}"
        );
    }
}

#[test]
fn an_m1_order_against_a_tap_rail_is_unaffected_by_m5_and_m3_elsewhere() {
    for case in rail_order_m5_m3_independent() {
        let pdk = case.pdk;
        let without = lowered(&case.without_upper);
        let with = lowered(&case.with_m3_and_m5);
        for (owner, layer) in [("m3_run", "m3"), ("m5_run", "m5")] {
            assert!(
                with.shapes
                    .iter()
                    .any(|s| s.owner == owner
                        && s.shape.as_option().expect("a shape").layer == layer),
                "{pdk}: {owner} on {layer} must be drawn"
            );
        }
        let v_m1_y0 = |drawing: &lowering::Drawn| {
            drawing
                .shapes
                .iter()
                .filter(|s| s.owner == "v")
                .filter_map(|s| s.shape.as_option())
                .filter(|s| s.layer == "m1")
                .map(|s| rect_of(s).y0)
                .min()
                .expect("v's m1 pad")
        };
        assert_eq!(
            v_m1_y0(&without) - case.rail_y1,
            case.m1_drawn_space,
            "{pdk}: baseline gap to tap rail must be m1 drawn space"
        );
        assert_eq!(
            v_m1_y0(&with) - case.rail_y1,
            case.m1_drawn_space,
            "{pdk}: gap with m3 and m5 elsewhere must stay m1 drawn space"
        );
        assert_eq!(heights(&with)["v"], heights(&without)["v"], "{pdk}");
    }
}
