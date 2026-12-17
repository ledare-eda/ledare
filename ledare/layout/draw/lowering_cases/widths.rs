// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of widths_test.py: a graph's widths (graph.py's `Width`)
//! as the lowering takes them from a graph written by hand, on a switch's
//! rows placed from declarations, each a via from a pad of out's m1 above
//! the rows up to a run to the cell's edge.

use cell_rust_proto::ledare::Shape;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::request_testing::{boundary, pin, rect, segment, via};
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, Widened};

use crate::declared::{
    Nmos, block, core_min_length, declarations, ground, inout, taps, transistors,
};
use crate::{Placed, place};

/// The id of widths_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.widths_test.WidthsTest.",
            $name
        )
    };
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| requests.into_iter().map(first).collect();
    vec![
        (
            id!("test_a_layer_that_no_width_sizes_is_refused"),
            firsts(no_width_sizes().into_iter().map(|(_, r)| r).collect()),
        ),
        (
            id!("test_a_width_stated_otherwise_to_the_layout"),
            firsts(vec![stated_otherwise()]),
        ),
        (
            id!("test_a_width_under_a_layers_least"),
            firsts(vec![under_least()]),
        ),
        (
            id!("test_an_odd_number_of_grid_steps"),
            firsts(vec![odd_steps()]),
        ),
        (
            id!("test_a_segment_of_another_width"),
            firsts(vec![other_width()]),
        ),
        (
            id!("test_a_net_sized_twice_or_unknown"),
            firsts(vec![sized_twice(), unknown_net()]),
        ),
        (
            id!("test_a_via_at_a_terminal_has_no_widths_array_there"),
            firsts(vec![sized().1]),
        ),
        (
            id!("test_two_lowerings_of_a_net_share_its_width"),
            firsts(two_lowerings_requests()),
        ),
    ]
}

/// An NMOS switch of two fingers, M0, from out to vss, gated by g, above a
/// tap of vss, 1 um apart, on gf180mcuD.
pub fn switch() -> Placed {
    let package = block(
        "switch",
        "gf180mcuD",
        &[Nmos {
            name: "M0",
            width_nm: 4000,
            length_nm: core_min_length("gf180mcuD"),
            fingers: 2,
            pins: ["out", "g", "vss", "vss"],
        }],
        &[],
        &[inout("out"), inout("g"), ground("vss")],
    );
    place(
        package,
        "gf180mcuD",
        declarations(
            vec![
                transistors("switch", &["M0"], None, "down"),
                taps("vss", "vss"),
            ],
            &[1000],
        ),
    )
}

/// A pad of out's m1 above the rows, the `k`-th from the left, drawn
/// before the routing as the block's own, as a contact's metal that isn't
/// the routing's; and its pin's shape.
pub fn pad(placed: &mut Placed, k: i64) -> Shape {
    let rows = placed.rows_box();
    placed.draw(
        "m1",
        "out",
        rect(
            -1500 + 6000 * k,
            rows.y1 + 2000,
            1500 + 6000 * k,
            rows.y1 + 5000,
        ),
    )
}

/// A width of the graph's (graph.py's `Width`).
pub fn width(name: &str, nets: &[&str], nm: i64, layers: &[&str]) -> graph::Width {
    graph::Width {
        name: name.into(),
        nets: nets.iter().map(|&n| n.into()).collect(),
        nm,
        layers: layers.iter().map(|&l| l.into()).collect(),
        ..Default::default()
    }
}

/// A via from the `k`-th pad up to `layer` and a wire on it, going
/// `direction`, to the cell's `side` edge, with `widths`.
pub fn run(
    k: i64,
    layer: &str,
    side: Side,
    direction: Direction,
    widths: Vec<graph::Width>,
) -> graph::Graph {
    let (c, v, edge) = (format!("c{k}"), format!("v{k}"), format!("edge{k}"));
    graph::Graph {
        nodes: vec![
            pin(&c, &format!("pad{k}"), graph::pin::NativeArea::OFF),
            via(&v, "m1", layer, Some(&c), None),
            boundary(&edge, layer, side),
        ],
        segments: vec![segment(
            &format!("run{k}"),
            layer,
            &v,
            &edge,
            direction,
            0,
            false,
        )],
        widths,
        ..Default::default()
    }
}

/// The first pad's run up to m3 at the top edge, with `widths`.
fn up(widths: Vec<graph::Width>) -> graph::Graph {
    run(0, "m3", Side::TOP, Direction::UP, widths)
}

/// `graph` lowered on a switch's rows above its first pad, `more` stated
/// to the layout before.
fn on_a_pad(graph: &graph::Graph, more: &[Statement]) -> lowering::Request {
    let mut placed = switch();
    let pad = pad(&mut placed, 0);
    placed.request(graph, &[("pad0", &pad)], more)
}

/// For m1, the contacts' stubs and straps and the rails, for a cut and for
/// a layer that isn't one of the PDK's metals, a width of out on it alone.
pub fn no_width_sizes() -> Vec<(&'static str, lowering::Request)> {
    ["m1", "via2", "m9"]
        .into_iter()
        .map(|layer| {
            (
                layer,
                on_a_pad(&up(vec![width("w", &["out"], 2400, &[layer])]), &[]),
            )
        })
        .collect()
}

/// A width of out 2.4 um wide, where the layout states it 1 um wide
/// (`min_width("out", 1000)`).
pub fn stated_otherwise() -> lowering::Request {
    let stated = Statement {
        kind: Some(Stated::Widened(Box::new(Widened {
            nets: vec!["out".into()],
            nm: 1000,
            ..Default::default()
        }))),
        ..Default::default()
    };
    on_a_pad(&up(vec![width("w", &["out"], 2400, &[])]), &[stated])
}

/// A width under m3's least.
pub fn under_least() -> lowering::Request {
    on_a_pad(&up(vec![width("w", &["out"], 200, &[])]), &[])
}

/// A width of an odd number of the grid's steps.
pub fn odd_steps() -> lowering::Request {
    on_a_pad(&up(vec![width("w", &["out"], 2405, &[])]), &[])
}

/// A run of a width of its own, 1 um, on a net sized 2.4 um.
pub fn other_width() -> lowering::Request {
    let mut graph = up(vec![width("w", &["out"], 2400, &[])]);
    graph.segments[0].width = 1000;
    on_a_pad(&graph, &[])
}

/// out sized by two widths.
pub fn sized_twice() -> lowering::Request {
    on_a_pad(
        &up(vec![
            width("a", &["out"], 2400, &[]),
            width("b", &["out"], 1000, &[]),
        ]),
        &[],
    )
}

/// A net that the schematic lacks sized.
pub fn unknown_net() -> lowering::Request {
    on_a_pad(&up(vec![width("a", &["nothing"], 2400, &[])]), &[])
}

/// out sized 2.4 um, its run from the pad's via: the layout, which the
/// test applies the drawing to, and the request.
pub fn sized() -> (Placed, lowering::Request) {
    let mut placed = switch();
    let pad = pad(&mut placed, 0);
    let request = placed.request(
        &up(vec![width("w", &["out"], 2400, &[])]),
        &[("pad0", &pad)],
        &[],
    );
    (placed, request)
}

/// The switch with two pads, which two lowerings of out draw from, sized
/// by one width on m2 and m3.
pub struct Shared {
    pub placed: Placed,
    pub pads: Vec<Shape>,
}

/// The layer, the side and the direction of each pad's run: the first's
/// on m2 to the left edge, the second's on m3 to the top edge.
const RUNS: [(&str, Side, Direction); 2] = [
    ("m2", Side::LEFT, Direction::LEFT),
    ("m3", Side::TOP, Direction::UP),
];

pub fn shared() -> Shared {
    let mut placed = switch();
    let pads = (0..2).map(|k| pad(&mut placed, k)).collect();
    Shared { placed, pads }
}

impl Shared {
    /// The request of the `k`-th lowering, on the layout as it stands.
    pub fn request(&self, k: usize) -> lowering::Request {
        let (layer, side, direction) = RUNS[k];
        let graph = run(
            i64::try_from(k).expect("a few"),
            layer,
            side,
            direction,
            vec![width("w", &["out"], 2400, &["m2", "m3"])],
        );
        let pads = [("pad0", &self.pads[0]), ("pad1", &self.pads[1])];
        self.placed.request(&graph, &pads, &[])
    }
}

/// The two lowerings' requests, the second's of the layout that the
/// first's drawing was applied to, as the test applied it.
fn two_lowerings_requests() -> Vec<lowering::Request> {
    let mut shared = shared();
    let request = shared.request(0);
    let result = result_of(&first(request.clone()));
    shared.placed.apply(&result);
    vec![request, shared.request(1)]
}
