// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of supply_wires_test.py's requests (rows_cases'
//! `supply_wires`): a wire that continues the rail to the edge, as tall as
//! the rail, and only one marked to; a wire as wide as its terminal that
//! meets nothing unmarked; a rail continued along it alone; a wire under
//! its layer's least width refused; a run's export, its whole run; a tie
//! between an escape and the edge, which takes the smaller cell; and a run
//! or a column that ends at a port alone, which its shortening places,
//! beside the same run or column taken on to the cell's edge, which changes
//! nothing but its pin's own metal.

use std::collections::BTreeSet;

use geometry::Rect;
use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::supply_wires::{
    INA_GATE, PDKS, RAIL, abutting_up, across, continued, exported_run, narrow, placed, ported,
    rail_widths, strapped_request, tie, up,
};
use rows_cases::{Placed, last, layerless, owned, points, rect_of};

use super::{refusal, unproven};

/// What the proof lacks of the strapped rail unmarked, `narrow`, four grid
/// steps narrower than the rail, as the Python's Unproven said it.
const UNMARKED_NARROW: &str = "rail (m1, vss) and strap (m1, vss) lack a proven separation, as shapes of one net that the \
    routing doesn't join on m1; no order can keep them apart: every relation contradicts the \
    differences:\n  strap below rail on m1: these 4 can't all hold, as they add up to 0 >= 1.325 \
    um:\n    order completed: strap below rail: strap below rail on m1: end.y >= source.y + \
    0.525 um\n    end: native m1 pin window upper y: end.y <= 0.19 um\n    pair above ground as \
    far as the rules ask: $row.pair >= 2.75 um\n    source: native m1 pin window lower y: \
    source.y >= $row.pair - 1.76 um\n  rail below strap on m1: these 3 can't all hold, as they \
    add up to 0 >= 0.44 um:\n    order completed: rail below strap: rail below strap on m1: \
    tap.y >= end.y + 0.525 um\n    tap: native m1 pin window upper y: tap.y <= 0.255 \
    um\n    end: native m1 pin window lower y: end.y >= 0.17 um\n  rail left of strap on m1: \
    these 3 can't all hold, as they add up to 0 >= 0.525 um:\n    order completed: rail left of \
    strap: rail left of strap on m1: source.x >= end.x + 0.525 um\n    source: native m1 pin \
    window upper x: source.x <= -3.04 um\n    end: native m1 pin window lower x: end.x >= -3.04 \
    um\n  strap left of rail on m1: these 4 can't all hold, as they add up to 0 >= 0.755 \
    um:\n    order completed: strap left of rail: strap left of rail on m1: edge.x >= source.x + \
    0.525 um\n    edge within the cell's left edge: $left >= edge.x - 0.18 um\n    shapes drawn \
    before within the cell's left edge: $left <= -3.45 um\n    source: native m1 pin window \
    lower x: source.x >= -3.04 um\nChange what these rows state, or the explicit path. No detour \
    was chosen.";

/// The same, the rail as tall as the rail.
const UNMARKED_TALL: &str = "rail (m1, vss) and strap (m1, vss) lack a proven separation, as shapes of one net that the \
    routing doesn't join on m1; no order can keep them apart: every relation contradicts the \
    differences:\n  strap below rail on m1: these 4 can't all hold, as they add up to 0 >= 1.345 \
    um:\n    order completed: strap below rail: strap below rail on m1: end.y >= source.y + \
    0.535 um\n    end: native m1 pin window upper y: end.y <= 0.18 um\n    pair above ground as \
    far as the rules ask: $row.pair >= 2.75 um\n    source: native m1 pin window lower y: \
    source.y >= $row.pair - 1.76 um\n  rail below strap on m1: these 3 can't all hold, as they \
    add up to 0 >= 0.46 um:\n    order completed: rail below strap: rail below strap on m1: \
    tap.y >= end.y + 0.535 um\n    tap: native m1 pin window upper y: tap.y <= 0.255 \
    um\n    end: native m1 pin window lower y: end.y >= 0.18 um\n  rail left of strap on m1: \
    these 3 can't all hold, as they add up to 0 >= 0.545 um:\n    order completed: rail left of \
    strap: rail left of strap on m1: source.x >= end.x + 0.535 um\n    source: native m1 pin \
    window upper x: source.x <= -3.04 um\n    end: native m1 pin window lower x: end.x >= -3.03 \
    um\n  strap left of rail on m1: these 4 can't all hold, as they add up to 0 >= 0.755 \
    um:\n    order completed: strap left of rail: strap left of rail on m1: edge.x >= source.x + \
    0.535 um\n    edge within the cell's left edge: $left >= edge.x - 0.19 um\n    shapes drawn \
    before within the cell's left edge: $left <= -3.45 um\n    source: native m1 pin window \
    lower x: source.x >= -3.04 um\nChange what these rows state, or the explicit path. No detour \
    was chosen.";

/// What finish refuses of the wire up from ina's gate where the cell abuts
/// its neighbours at its top edge, of the gate's width or its layer's
/// least, as the Python's `Layout.finish` said it.
const FINISHED: &str = "supplies_7726644a2f25:\n  port ina, inb, outa, outb, vss has no pin\n  m1 (-1.635, \
    4.75)-(-1.405, 5.38) um, ina is 0 um from the cell's top edge, where the cell abuts its \
    neighbours (Layout.abut): it keeps 0.13 um, half its layer's spacing or what it needs beyond \
    the half that a neighbour's shape keeps, unless the routing ends it at that edge as a pin or \
    a rail, or it is the pin of a port that the schematic joins there\n\nRows:\nNative rows (top \
    to bottom):\nrow(\"M1 | M2\", sd=\"down\", name=\"pair\"): active y = 2.59 to 4.59 um; \
    furthest point (-3.22, 4.59) um, tap distance 4.310 um, limit 20 um, held by tap row \
    ground\ntap(\"vss\", name=\"ground\"): active y = 0 to 0.36 um\nminimum gaps (nm): (2000,)";

/// A shape as the comparison of two cells reads it: its layer, its
/// rectangle's edges and its net.
type Drawn = (String, (i64, i64, i64, i64), String);

/// The cell's one pin of `net`.
fn one_pin(placed: &Placed, net: &str) -> Rect {
    let pins = placed.pins_of(net);
    assert_eq!(pins.len(), 1, "one pin of {net}: {pins:?}");
    pins[0]
}

/// `request`'s result on `placed`, applied to it.
fn applied(placed: &mut Placed, request: lowering::Request) -> lowering::Result {
    let result = result_of(&first(request));
    placed.apply(&result);
    result
}

/// From the rail's end, at its height, as tall as it: no coordinate but
/// the rail's.
#[test]
fn a_wire_that_continues_the_rail_to_the_edge() {
    for pdk in PDKS {
        let mut placed = placed(pdk);
        let rail = placed.pin(RAIL);
        let request = layerless(placed.request(&continued(), &[], &[]));
        let result = applied(&mut placed, request);
        let half = (rail.y1 - rail.y0).div_euclid(2);
        assert_eq!(
            points(drawn(&result))["end"],
            (rail.x0 + half, rail.y0 + half),
            "{pdk}"
        );
        let pin = one_pin(&placed, "vss");
        assert_eq!((pin.y0, pin.y1), (rail.y0, rail.y1), "{pdk}");
        assert_eq!(pin.x0, placed.bbox().x0, "{pdk}");
    }
}

/// Marked to continue the rail, the wire is as wide as it, and what touches
/// the rail joins it through the rail's metal. Unmarked, whatever its
/// width, the proof lacks the separation between it and the strap; and a
/// width other than the rail's can't continue it.
#[test]
fn only_a_wire_marked_to_continue_the_rail_continues_it() {
    let gf180 = placed("gf180mcuD");
    let rail = gf180.pin(RAIL);
    let (tall, narrow) = rail_widths(&gf180);
    assert!(narrow >= gf180.inputs.tech.width("m1").expect("m1's width"));
    let unmarked: Vec<String> = [narrow, tall]
        .into_iter()
        .map(|width| unproven(strapped_request(&placed("gf180mcuD"), width, false)))
        .collect();
    assert_eq!(
        unmarked,
        vec![UNMARKED_NARROW.to_string(), UNMARKED_TALL.to_string()]
    );
    let mut marked = placed("gf180mcuD");
    let request = strapped_request(&marked, 0, true);
    let result = applied(&mut marked, request);
    assert_eq!(
        rect_of(last(drawn(&result), "rail")).height(),
        rail.y1 - rail.y0
    );
    assert_eq!(
        refusal(strapped_request(&placed("gf180mcuD"), narrow, true)),
        (
            Kind::REQUEST,
            "rail: continues ground.rail, which is 0.38 um across it, but is 0.36 um wide"
                .to_string()
        )
    );
}

/// Neither exported nor marked to continue the gate: where the cell abuts
/// its neighbours there, nothing of a neighbour's meets it, and finish
/// refuses it, as it refuses the same wire of the layer's least width.
#[test]
fn a_wire_as_wide_as_its_terminal_meets_nothing_unmarked() {
    let gate = placed("gf180mcuD").pin(INA_GATE);
    let found: Vec<(i64, Result<(), String>)> = [gate.x1 - gate.x0, 0]
        .into_iter()
        .map(|width| {
            let (mut placed, request) = abutting_up(width);
            applied(&mut placed, request);
            (width, placed.finish())
        })
        .collect();
    assert_eq!(
        found,
        vec![
            (gate.x1 - gate.x0, Err(FINISHED.to_string())),
            (0, Err(FINISHED.to_string()))
        ]
    );
}

/// The same wire from the input's gate, marked to continue it: the gate is
/// no rail; and a rail is continued along it, left or right, not across
/// it.
#[test]
fn only_a_rail_along_it_is_continued() {
    let gf180 = placed("gf180mcuD");
    assert_eq!(
        [
            refusal(layerless(gf180.request(&up(&gf180, 0, true), &[], &[]))),
            refusal(layerless(gf180.request(&across(), &[], &[]))),
        ],
        [
            (
                Kind::REQUEST,
                "up: continues pair.ina.gate.0, which is no rail, a tap row's or a cell's pin \
                that spans the cell: only a rail is continued, on to the cell's edge"
                    .to_string()
            ),
            (
                Kind::REQUEST,
                "down: continues ground.rail down, across it: a rail is continued along it, left \
                or right"
                    .to_string()
            )
        ]
    );
}

#[test]
fn a_wire_narrower_than_its_layer_allows_is_refused() {
    let sky130 = placed("sky130A");
    assert_eq!(
        refusal(layerless(sky130.request(&narrow(), &[], &[]))),
        (
            Kind::REQUEST,
            "w: 0.1 um wide, under m1's least width, 0.14 um".to_string()
        )
    );
}

#[test]
fn a_runs_export_is_its_whole_run() {
    let mut placed = placed("gf180mcuD");
    let request = layerless(placed.request(&exported_run(), &[], &[]));
    let result = applied(&mut placed, request);
    let x = points(drawn(&result))["landing"].0;
    let pin = one_pin(&placed, "vss");
    let cell = placed.bbox();
    assert_eq!((pin.y0, pin.y1), (cell.y0, cell.y1));
    assert_eq!(pin.x0 + pin.x1, 2 * x);
}

/// vss rises from the ground tap's rail to a via, whose m3 runs down past
/// the rail to the bottom edge. On sky130A, while the m3's least area sets
/// the edge, raising the via lengthens its escape as much as it raises the
/// edge, so the wire length ties; the lowering takes the smaller cell, the
/// one that the rows set.
#[test]
fn a_tie_between_an_escape_and_the_edge_takes_the_smaller_cell() {
    for pdk in PDKS {
        let mut placed = placed(pdk);
        let before = placed.bbox();
        let request = layerless(placed.request(&tie(), &[], &[]));
        applied(&mut placed, request);
        let cell = placed.bbox();
        assert_eq!(cell.y0, before.y0, "{pdk}");
        assert_eq!(placed.pins_of("vss")[0].y0, cell.y0, "{pdk}");
    }
}

/// `ports`' graph lowered on the pair's rows on `pdk` and applied: the
/// layout and what it drew.
fn ported_applied(pdk: &str, reach: bool, columns: bool) -> (Placed, lowering::Result) {
    let (mut placed, request) = ported(pdk, reach, columns);
    let result = applied(&mut placed, request);
    (placed, result)
}

/// The pad on `layer` of `net`'s via.
fn pad(result: &lowering::Result, net: &str, layer: &str) -> Rect {
    let pads: Vec<Rect> = owned(drawn(result), &format!("pair.{net}.access.via"))
        .into_iter()
        .filter(|s| s.layer == layer)
        .map(rect_of)
        .collect();
    assert_eq!(pads.len(), 1, "one pad of {net} on {layer}: {pads:?}");
    pads[0]
}

fn assert_within(pin: &Rect, pad: &Rect) {
    assert!(
        pad.x0 <= pin.x0 && pin.x1 <= pad.x1 && pad.y0 <= pin.y0 && pin.y1 <= pad.y1,
        "{pin} within {pad}"
    );
}

/// ina's run ends at its port, which holds nothing in place, and nothing
/// that is placed stands left of it: the wire's length, which the solve
/// makes least, places it, as near its via as the wire can be, as it
/// places inb's end right of its via (decisions/routing.md, "The
/// lowering's objective is lexicographic: ..."). On sky130A each pin
/// stands on its gate's via, on the run's m2. On gf180mcuD the pin, m2's
/// least width, 280 nm, holds a via2's pad across, so the lowering holds it
/// the pad's 380 nm long, from the via outward ("A block whose pins a
/// parent lands on draws its pin columns a via's pad wide, ..."): from
/// within the via's pad to past its outer edge, as short as that allows.
#[test]
fn a_run_that_ends_at_a_port_alone_is_placed_by_its_shortening() {
    let (placed, result) = ported_applied("sky130A", false, false);
    for net in ["ina", "inb"] {
        assert_within(&one_pin(&placed, net), &pad(&result, net, "m2"));
    }
    let (placed, result) = ported_applied("gf180mcuD", false, false);
    for (net, outward) in [("ina", -1), ("inb", 1)] {
        let (rect, pad) = (one_pin(&placed, net), pad(&result, net, "m2"));
        assert_eq!((rect.width(), rect.height()), (380, 280), "{net}");
        assert!(pad.y0 <= rect.y0 && rect.y1 <= pad.y1, "{net}");
        if outward < 0 {
            assert!(
                rect.x0 < pad.x0 && pad.x0 < rect.x1 && rect.x1 <= pad.x1,
                "{net}"
            );
        } else {
            assert!(
                pad.x0 <= rect.x0 && rect.x0 < pad.x1 && pad.x1 < rect.x1,
                "{net}"
            );
        }
    }
}

/// The outputs' columns end below the ground's rail at their ports, which
/// nothing placed lies below: the wire's least length raises each to its
/// drain's via, where its pin stands, on the column's m3, and no longer
/// crosses the rail.
#[test]
fn a_column_that_ends_at_a_port_alone_is_placed_by_its_shortening() {
    for pdk in PDKS {
        let (placed, result) = ported_applied(pdk, false, true);
        for net in ["outa", "outb"] {
            assert_within(&one_pin(&placed, net), &pad(&result, net, "m3"));
        }
    }
}

/// The same runs and columns taken on to the cell's edges draw the same
/// cell: every shape but the pins' own metal where it was, each pin over
/// the one that ends at its port, and the cell as large.
#[test]
fn a_pin_changes_nothing_but_its_own_metal() {
    for pdk in PDKS {
        for columns in [false, true] {
            let (reaching, _) = ported_applied(pdk, true, columns);
            let (short, _) = ported_applied(pdk, false, columns);
            assert_eq!(reaching.bbox(), short.bbox(), "{pdk} {columns}");
            let pins: BTreeSet<(String, String)> = reaching
                .drawing
                .cell
                .pins
                .iter()
                .map(|p| (p.net.clone(), p.layer.clone()))
                .collect();
            let others = |placed: &Placed| {
                let mut found: Vec<Drawn> = placed
                    .drawing
                    .cell
                    .shapes
                    .iter()
                    .filter(|s| !pins.contains(&(s.net.clone(), s.layer.clone())))
                    .map(|s| {
                        let r = rect_of(s);
                        (s.layer.clone(), (r.x0, r.y0, r.x1, r.y1), s.net.clone())
                    })
                    .collect();
                found.sort();
                found
            };
            assert_eq!(others(&reaching), others(&short), "{pdk} {columns}");
            for pin in &reaching.drawing.cell.pins {
                let rect = rect_of_pin(pin);
                let before = one_pin(&short, &pin.net);
                assert!(
                    rect.contains(&before),
                    "{pdk} {columns}: {rect} over {before}"
                );
            }
        }
    }
}

fn rect_of_pin(pin: &cell_rust_proto::ledare::Pin) -> Rect {
    let at = pin.rect.as_option().expect("a rect");
    Rect::new(at.x0, at.y0, at.x1, at.y1)
}
