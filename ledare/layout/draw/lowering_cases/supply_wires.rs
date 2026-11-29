// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of supply_wires_test.py: supplies' and edges' wires as the
//! lowering takes them from a graph written by hand, on a pair's row above
//! its tap, placed from declarations; and the pictures' edges' runs and
//! columns, each to the cell's edge or to a port alone (`ports`).

use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::first;
use lowering_cases::request_testing::{boundary, junction, pin, segment, via};
use lowering_rust_proto::ledare::lowering;

use crate::declared::{
    Nmos, block, declarations, ground, input, output, symmetric, taps, transistors,
};
use crate::{Placed, layerless, place};

/// The id of supply_wires_test.py's test `$name` of `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.supply_wires_test.",
            $class,
            ".",
            $name
        )
    };
}

/// The PDKs that a case runs on, in their order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The tap row's rail, as the rows name its pin.
pub const RAIL: &str = "ground.rail";

/// The pair's row and the rail, as the rows name their objects.
pub const PAIR: &str = "row.pair";
pub const RAIL_OBJECT: &str = "native.ground.rail";

/// ina's gate, the rows' first pin (`next(iter(native.pins))`).
pub const INA_GATE: &str = "pair.ina.gate.0";

/// The pair's first source on vss (`pair.sources("vss", kind="sd")[0]`).
pub const FIRST_SOURCE: &str = "pair.vss.sd.4";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| requests.into_iter().map(first).collect();
    let gf180 = || placed("gf180mcuD");
    vec![
        (
            id!(
                "SupplyWiresTest",
                "test_a_wire_that_continues_the_rail_to_the_edge"
            ),
            firsts(
                PDKS.iter()
                    .map(|pdk| layerless(placed(pdk).request(&continued(), &[], &[])))
                    .collect(),
            ),
        ),
        (
            id!(
                "SupplyWiresTest",
                "test_only_a_wire_marked_to_continue_the_rail_continues_it"
            ),
            firsts(
                marked_widths(&gf180())
                    .into_iter()
                    .map(|(width, continues)| strapped_request(&gf180(), width, continues))
                    .collect(),
            ),
        ),
        (
            id!(
                "SupplyWiresTest",
                "test_a_wire_as_wide_as_its_terminal_meets_nothing_unmarked"
            ),
            firsts(
                [gf180().pin(INA_GATE).x1 - gf180().pin(INA_GATE).x0, 0]
                    .into_iter()
                    .map(|width| abutting_up(width).1)
                    .collect(),
            ),
        ),
        (
            id!("SupplyWiresTest", "test_only_a_rail_along_it_is_continued"),
            firsts(vec![
                layerless(gf180().request(&up(&gf180(), 0, true), &[], &[])),
                layerless(gf180().request(&across(), &[], &[])),
            ]),
        ),
        (
            id!(
                "SupplyWiresTest",
                "test_a_wire_narrower_than_its_layer_allows_is_refused"
            ),
            firsts(vec![layerless(placed("sky130A").request(
                &narrow(),
                &[],
                &[],
            ))]),
        ),
        (
            id!("SupplyWiresTest", "test_a_runs_export_is_its_whole_run"),
            firsts(vec![layerless(gf180().request(&exported_run(), &[], &[]))]),
        ),
        (
            id!(
                "SupplyWiresTest",
                "test_a_tie_between_an_escape_and_the_edge_takes_the_smaller_cell"
            ),
            firsts(
                PDKS.iter()
                    .map(|pdk| layerless(placed(pdk).request(&tie(), &[], &[])))
                    .collect(),
            ),
        ),
        (
            id!(
                "PortsTest",
                "test_a_run_that_ends_at_a_port_alone_is_placed_by_its_shortening"
            ),
            firsts(vec![
                ported_request("sky130A", false, false),
                ported_request("gf180mcuD", false, false),
            ]),
        ),
        (
            id!(
                "PortsTest",
                "test_a_column_that_ends_at_a_port_alone_is_placed_by_its_shortening"
            ),
            firsts(
                PDKS.iter()
                    .map(|pdk| ported_request(pdk, false, true))
                    .collect(),
            ),
        ),
        (
            id!("PortsTest", "test_a_pin_changes_nothing_but_its_own_metal"),
            firsts(
                PDKS.iter()
                    .flat_map(|pdk| {
                        [false, true].into_iter().flat_map(move |columns| {
                            [true, false]
                                .into_iter()
                                .map(move |reach| ported_request(pdk, reach, columns))
                        })
                    })
                    .collect(),
            ),
        ),
    ]
}

/// A pair, M1 | M2, its sources and bulks on vss, stated symmetric, above
/// a tap of vss, 2 um apart, on `pdk`.
pub fn placed(pdk: &str) -> Placed {
    let device = |name, drain, gate| Nmos {
        name,
        width_nm: 4000,
        length_nm: 1000,
        fingers: 2,
        pins: [drain, gate, "vss", "vss"],
    };
    let package = block(
        "supplies",
        pdk,
        &[device("M1", "outa", "ina"), device("M2", "outb", "inb")],
        &[symmetric("M1", "M2")],
        &[
            input("ina"),
            input("inb"),
            output("outa"),
            output("outb"),
            ground("vss"),
        ],
    );
    place(
        package,
        pdk,
        declarations(
            vec![
                transistors("pair", &["M1"], Some(&["M2"]), "down"),
                taps("ground", "vss"),
            ],
            &[2000],
        ),
    )
}

/// The rail taken on from its end to the left edge as tall as it, and
/// exported.
pub fn continued() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("end", RAIL, NativeArea::OFF),
            boundary("edge", "m1", Side::LEFT),
        ],
        segments: vec![segment(
            "rail",
            "m1",
            "end",
            "edge",
            Direction::LEFT,
            0,
            true,
        )],
        exports: vec![export("vss", "rail", false)],
        ..Default::default()
    }
}

fn export(net: &str, segment: &str, run: bool) -> graph::Export {
    graph::Export {
        net: net.into(),
        segment: segment.into(),
        run,
        ..Default::default()
    }
}

/// The rail taken on to the left edge, of `width` (0 for its layer's
/// least), marked to continue the rail where `continues`, beside the
/// pair's first source strapped down to the rail.
pub fn strapped(width: i64, continues: bool) -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("end", RAIL, NativeArea::OFF),
            boundary("edge", "m1", Side::LEFT),
            pin("source", FIRST_SOURCE, NativeArea::OFF),
            pin("tap", RAIL, NativeArea::OFF),
        ],
        segments: vec![
            segment(
                "rail",
                "m1",
                "end",
                "edge",
                Direction::LEFT,
                width,
                continues,
            ),
            segment("strap", "m1", "source", "tap", Direction::DOWN, 0, false),
        ],
        ..Default::default()
    }
}

/// `strapped`'s request on `placed`, its objects layerless.
pub fn strapped_request(placed: &Placed, width: i64, continues: bool) -> lowering::Request {
    layerless(placed.request(&strapped(width, continues), &[], &[]))
}

/// The rail's height on `placed`, and a width four grid steps narrower
/// than it, `narrow`, no narrower than m1 allows.
pub fn rail_widths(placed: &Placed) -> (i64, i64) {
    let rail = placed.pin(RAIL);
    let half = (rail.y1 - rail.y0).div_euclid(2);
    let narrow = 2 * half - 4 * placed.inputs.tech.grid();
    (2 * half, narrow)
}

/// The widths and marks of the strapped rail's requests, in the test's
/// order: unmarked, `narrow` and as tall as the rail; marked, of its
/// layer's least; marked, `narrow`.
pub fn marked_widths(placed: &Placed) -> [(i64, bool); 4] {
    let (tall, narrow) = rail_widths(placed);
    [(narrow, false), (tall, false), (0, true), (narrow, true)]
}

/// A wire from ina's gate to the top edge on the gate's layer, of `width`,
/// marked to continue the gate where `continues`.
pub fn up(placed: &Placed, width: i64, continues: bool) -> graph::Graph {
    let layer = placed.pin_shape(INA_GATE).layer;
    graph::Graph {
        nodes: vec![
            pin("gate", INA_GATE, NativeArea::OFF),
            boundary("top", &layer, Side::TOP),
        ],
        segments: vec![segment(
            "up",
            &layer,
            "gate",
            "top",
            Direction::UP,
            width,
            continues,
        )],
        ..Default::default()
    }
}

/// The pair's rows on gf180mcuD, the cell stated to abut its neighbours
/// at its top edge, and the request of `up`'s wire of `width` on them.
pub fn abutting_up(width: i64) -> (Placed, lowering::Request) {
    let mut placed = placed("gf180mcuD");
    placed.abut(draw_state::Edge::Top);
    let request = layerless(placed.request(&up(&placed, width, false), &[], &[]));
    (placed, request)
}

/// The rail taken on down to the bottom edge, across it, marked to
/// continue it.
pub fn across() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("end", RAIL, NativeArea::OFF),
            boundary("bottom", "m1", Side::BOTTOM),
        ],
        segments: vec![segment(
            "down",
            "m1",
            "end",
            "bottom",
            Direction::DOWN,
            0,
            true,
        )],
        ..Default::default()
    }
}

/// A wire 0.1 um wide on m1 from ina's gate to a junction.
pub fn narrow() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("a", INA_GATE, NativeArea::OFF),
            junction("b", "m1", false),
        ],
        segments: vec![segment("w", "m1", "a", "b", Direction::RIGHT, 100, false)],
        ..Default::default()
    }
}

/// A via at the rail up to m3, whose runs go on to the top and bottom
/// edges, the upper's whole run exported.
pub fn exported_run() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("tap", RAIL, NativeArea::OFF),
            via("landing", "m1", "m3", Some("tap"), None),
            boundary("top", "m3", Side::TOP),
            boundary("bottom", "m3", Side::BOTTOM),
        ],
        segments: vec![
            segment("upper", "m3", "landing", "top", Direction::UP, 0, false),
            segment(
                "lower",
                "m3",
                "landing",
                "bottom",
                Direction::DOWN,
                0,
                false,
            ),
        ],
        exports: vec![export("vss", "upper", true)],
        ..Default::default()
    }
}

/// vss rising from the rail, its native area required, to a via below the
/// pair's row, whose m3 runs down past the rail to the bottom edge,
/// exported.
pub fn tie() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("tap", RAIL, NativeArea::REQUIRED),
            via("via", "m1", "m3", None, None),
            boundary("down", "m3", Side::BOTTOM),
        ],
        segments: vec![
            segment("escape", "m1", "tap", "via", Direction::UP, 0, false),
            segment("pin", "m3", "via", "down", Direction::DOWN, 0, false),
        ],
        orders: vec![order(Order::BOTTOM_TO_TOP, &["via", PAIR], "under", &[])],
        exports: vec![export("vss", "pin", false)],
        ..Default::default()
    }
}

fn order(direction: Order, items: &[&str], name: &str, layers: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        name: name.into(),
        layers: layers.iter().map(|&l| l.into()).collect(),
        ..Default::default()
    }
}

/// The pin of `net` on the pair's row, as the rows name it
/// (`pair.sources(net, kind=...)`): a gate's of an input, a drain's of an
/// output.
fn source(net: &str) -> &'static str {
    match net {
        "ina" => "pair.ina.gate.0",
        "inb" => "pair.inb.gate.1",
        "outa" => "pair.outa.sd.2",
        "outb" => "pair.outb.sd.3",
        _ => panic!("no pin of {net}"),
    }
}

/// The pictures' edges_test's SIDES or, with `columns`, BOTH, as their
/// pictures expand: with `columns`, the inputs rise from their gates' vias
/// on m3 and the outputs fall from their drains' vias on m3, past the
/// ground's rail; else the inputs leave their gates' vias on m2, ina to
/// the left and inb to the right. Each run ends at the cell's edge where
/// `reach`, and else at a free end, its port, and is exported.
pub fn ports(reach: bool, columns: bool) -> graph::Graph {
    let layer = if columns { "m3" } else { "m2" };
    let mut graph = graph::Graph::default();
    let mut runs: Vec<(&str, Vec<String>)> = Vec::new();
    let nets: &[&str] = if columns {
        &["ina", "inb", "outa", "outb"]
    } else {
        &["ina", "inb"]
    };
    for &net in nets {
        let gate = net.starts_with("in");
        let source = source(net);
        let access = format!("pair.{net}.access");
        let via_name = format!("{access}.via");
        let side = if gate { Direction::UP } else { Direction::DOWN };
        graph.nodes.push(pin(source, source, NativeArea::OFF));
        graph.nodes.push(via(&via_name, "m1", layer, None, None));
        graph.segments.push(segment(
            &format!("{access}.escape"),
            "m1",
            source,
            &via_name,
            side,
            0,
            false,
        ));
        graph.accesses.push(graph::NativeAccess {
            name: access.clone(),
            pin: source.into(),
            landing: via_name.clone(),
            side: if gate {
                graph::native_access::Side::UP
            } else {
                graph::native_access::Side::DOWN
            }
            .into(),
            ..Default::default()
        });
        if gate {
            graph
                .orders
                .push(order(Order::BOTTOM_TO_TOP, &[PAIR, &via_name], "", &[]));
        } else {
            graph.orders.push(order(
                Order::BOTTOM_TO_TOP,
                &[RAIL_OBJECT, &via_name],
                "",
                &[],
            ));
            graph
                .orders
                .push(order(Order::BOTTOM_TO_TOP, &[&via_name, PAIR], "", &[]));
        }
        let edge = match (columns, gate, net) {
            (true, true, _) => Side::TOP,
            (true, false, _) => Side::BOTTOM,
            (false, _, "ina") => Side::LEFT,
            (false, _, _) => Side::RIGHT,
        };
        let end = format!("end.{net}");
        graph.nodes.push(if reach {
            boundary(&end, layer, edge)
        } else {
            junction(&end, layer, false)
        });
        let run = format!("run.{net}");
        graph.segments.push(match edge {
            Side::TOP => segment(&run, layer, &via_name, &end, Direction::UP, 0, false),
            Side::BOTTOM => segment(&run, layer, &end, &via_name, Direction::UP, 0, false),
            Side::LEFT => segment(&run, layer, &end, &via_name, Direction::RIGHT, 0, false),
            _ => segment(&run, layer, &via_name, &end, Direction::RIGHT, 0, false),
        });
        if !columns {
            graph
                .orders
                .push(order(Order::BOTTOM_TO_TOP, &[PAIR, &run], "", &[]));
        }
        graph.exports.push(export(net, &run, false));
        let kind = if gate { "in" } else { "out" };
        match runs.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, of)) => of.push(run),
            None => runs.push((kind, vec![run])),
        }
    }
    if columns {
        // Each a run left of the other's, and of its via.
        for (kind, of) in &runs {
            let (a, b) = (&of[0], &of[1]);
            graph
                .orders
                .push(order(Order::LEFT_TO_RIGHT, &[a, b], "", &[layer]));
            graph.orders.push(order(
                Order::LEFT_TO_RIGHT,
                &[a, &format!("pair.{kind}b.access.via")],
                "",
                &[layer],
            ));
        }
    }
    graph
}

/// `ports`' graph's request on the pair's rows on `pdk`, of the rows'
/// objects as they are.
pub fn ported(pdk: &str, reach: bool, columns: bool) -> (Placed, lowering::Request) {
    let placed = placed(pdk);
    let request = placed.request(&ports(reach, columns), &[], &[]);
    (placed, request)
}

fn ported_request(pdk: &str, reach: bool, columns: bool) -> lowering::Request {
    ported(pdk, reach, columns).1
}
