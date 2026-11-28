//! The requests of the Python's tests that drew a layout of no rows, its
//! shapes drawn before the routing by hand, and lowered a graph on it
//! (`apply_lowering`): a via beside an array of cuts drawn before
//! (arrays_before_test.py) and a fill beside a piece of the net's own metal
//! (own_net_test.py). Each request is lowered.py's `request_of` of the
//! layout's snapshot: its circuit as `Netlist.build` names and orders it
//! (the schematic scripts' host's `Netlist`, of the PDK's classes), its
//! statements, every shape drawn so far and their extent, the graph, and
//! the pins and objects that the test gave, the lowering free to widen and
//! its completion the IR's rule.

use std::collections::BTreeMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect, RelaxationStatement, Shape, shape::Source};
use circuit_rust_proto::ledare::{Module, Port, port};
use declarations_rust_proto::ledare::procedural::DeclaredPort;
use graph_rust_proto::ledare::routing as graph;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use procedural_finish::netlist::{Connected, Netlist};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;
use tech::{LeastRows, Tech};

use crate::first;
use crate::request_testing::{descriptor, junction, object, pin, rect, request_pin, segment, via};

const ARRAYS_BEFORE: &str = "ledare.layout.routing.lowering.arrays_before_test.LoweringTest.\
                             test_a_via_ordered_beside_an_array_drawn_before_keeps_its_space";
const OWN_NET: &str = "ledare.layout.routing.lowering.own_net_test.ProofTest.\
                       test_a_fill_beside_the_piece_carries_its_joints_no_further";

/// Each case here by its Python test's id, with its requests in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (ARRAYS_BEFORE, vec![first(arrays_before().request)]),
        (OWN_NET, vec![first(own_net().request)]),
    ]
}

/// The net that both cases draw.
pub const NET: &str = "n";

fn declared(name: &str, role: port::Role) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INOUT.into(),
            role: role.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The schematic of both tests' blocks, `base`: R0, gf180mcuD's poly_high
/// resistor 6 um long, from `NET` to m, its body on vss, the ports `NET`
/// and m signals and vss ground, as `Netlist.build` gives it.
pub fn resistor_block(base: &str) -> Module {
    let pdk = pdk_classes::Pdk::new(descriptor("gf180mcuD")).expect("gf180mcuD's classes");
    let resistor = pdk
        .resistor_class("poly_high")
        .and_then(|class| class.resistor(6000, None, 1))
        .expect("a poly_high resistor");
    let pins: BTreeMap<String, Connected> = [("a", NET), ("b", "m"), ("body", "vss")]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect();
    let mut netlist = Netlist::default();
    netlist
        .place_device("R0", resistor, &pins)
        .expect("R0 placed");
    let package = netlist
        .build(
            base,
            &[
                declared(NET, port::Role::SIGNAL),
                declared("m", port::Role::SIGNAL),
                declared("vss", port::Role::GROUND),
            ],
        )
        .expect("the block built");
    package
        .modules
        .iter()
        .find(|module| module.name == package.top)
        .expect("its top module")
        .clone()
}

/// A shape of `NET` on `layer` at `at`, drawn before the routing as the
/// block's own (`cell_pb2.Shape.BLOCK`).
fn drawn(layer: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: NET.into(),
        rect: MessageField::some(at),
        source: Source::BLOCK.into(),
        ..Default::default()
    }
}

/// The pin `NET`'s shape on `layer` at `at`, as a test gives it.
fn pin_shape(layer: &str, at: Rect) -> Shape {
    crate::request_testing::shape(layer, NET, at)
}

/// The extent of `shapes`, as a snapshot gives the shapes drawn so far.
fn extent(shapes: &[Shape]) -> Rect {
    let rects = || shapes.iter().map(|s| s.rect.as_option().expect("a rect"));
    rect(
        rects().map(|r| r.x0).min().expect("a shape"),
        rects().map(|r| r.y0).min().expect("a shape"),
        rects().map(|r| r.x1).max().expect("a shape"),
        rects().map(|r| r.y1).max().expect("a shape"),
    )
}

/// The first request of `graph` on a layout of the block `module`, its
/// statements `stated` and its shapes `shapes`, at `pins` and `objects`,
/// as lowered.py's `request_of` built it of the snapshot of the layouts
/// here. Fixture-shaped, not a general `request_of`: its rules are
/// gf180mcuD's, it lets the lowering widen, it needs a shape for the
/// extent, and it always gives objects, as each case here does; the parity
/// gate holds what it builds to the Python's requests.
fn request_of(
    module: Module,
    stated: Vec<Statement>,
    shapes: Vec<Shape>,
    graph: graph::Graph,
    pins: Vec<placed::Pin>,
    objects: Vec<placed::Object>,
) -> lowering::Request {
    let extent = extent(&shapes);
    lowering::Request {
        rules: MessageField::some(descriptor("gf180mcuD")),
        circuit: MessageField::some(lowering::Circuit {
            name: module.name.clone(),
            module: MessageField::some(module),
            ..Default::default()
        }),
        stated,
        placed: MessageField::some(lowering::Placed {
            shapes,
            extent: MessageField::some(extent),
            ..Default::default()
        }),
        graph: MessageField::some(graph),
        pins,
        objects: MessageField::some(lowering::Objects {
            objects,
            ..Default::default()
        }),
        widen: true,
        completion: lowering::request::Completion::RULE.into(),
        ..Default::default()
    }
}

fn order(direction: graph::spatial_order::Direction, items: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        ..Default::default()
    }
}

/// gf180mcuD's rules, as the cases read their figures.
fn tech() -> Tech {
    Tech::new(descriptor("gf180mcuD")).expect("gf180mcuD's rules")
}

/// arrays_before_test.py's case and what its test reads: the request, and
/// the m2 pad around the array, whose right edge the via's cut keeps the
/// array's space from, which is `array`.
pub struct ArraysBefore {
    pub request: lowering::Request,
    pub pad: Rect,
    pub array: i64,
}

/// A 4 x 4 array of n's via1 drawn before the routing, at the array's
/// space, 2.12 um across from the origin, its m2 pad and its cuts a placed
/// object, arr, of both layers, and v at pin a on n's m1 right of it, which
/// an order keeps right of arr, the end pads' rooms released, as the
/// test's subject is the cuts' space.
pub fn arrays_before() -> ArraysBefore {
    let tech = tech();
    let cut = tech.cut("via1").expect("via1");
    let (size, array) = (cut.size_nm, cut.array_space_nm);
    let mut shapes = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            let (x0, y0) = (i * (size + array), j * (size + array));
            shapes.push(drawn("via1", rect(x0, y0, x0 + size, y0 + size)));
        }
    }
    let edge = 4 * size + 3 * array;
    let pad = rect(-10, -60, edge + 10, edge + 60);
    shapes.push(drawn("m2", pad.clone()));
    let x = edge + 350;
    shapes.push(drawn("m1", rect(-60, -60, x + size + 460, edge + 60)));
    let pin_at = rect(x, 0, x + size + 400, size + 120);
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", graph::pin::NativeArea::OFF),
            via("v", "m1", "m2", Some("a"), None),
            junction("j", "m2", false),
        ],
        segments: vec![segment(
            "s",
            "m2",
            "v",
            "j",
            graph::segment::Direction::RIGHT,
            0,
            false,
        )],
        orders: vec![order(
            graph::spatial_order::Direction::LEFT_TO_RIGHT,
            &["arr", "v"],
        )],
        ..Default::default()
    };
    let mut arr = object("arr", pad.clone());
    arr.layers = vec!["m2".into(), "via1".into()];
    let released = Statement {
        kind: Some(Stated::NoEndPads(Box::new(RelaxationStatement {
            why: "the test's subject is the cuts' space".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    ArraysBefore {
        request: request_of(
            resistor_block("arrays_before"),
            vec![released],
            shapes,
            graph,
            vec![request_pin("a", pin_shape("m1", pin_at))],
            vec![arr],
        ),
        pad,
        array,
    }
}

/// own_net_test.py's case and what its test reads: the request, and m1's
/// gap, a grid step under its space, its least space and its least width.
pub struct OwnNet {
    pub request: lowering::Request,
    pub gap: i64,
    pub space: i64,
    pub width: i64,
}

/// Pin a on A2, n's m1, from which f rises to n and g runs left, past A2's
/// end, a grid step under m1's space above it; h falls from g's end at m
/// beside A2's end, as near, to pin c on another piece of n; g as low as
/// the floor lets it, its drawn space above.
pub fn own_net() -> OwnNet {
    let tech = tech();
    let space = tech.space("m1", None).expect("m1's space");
    let width = tech.width("m1").expect("m1's width");
    let gap = space - tech.grid();
    let drawn_space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1's drawn space");
    let piece = rect(0, 0, 4000, 400);
    let shapes = vec![
        drawn("m1", piece.clone()),
        drawn("m1", rect(-gap - width - 1000, -3000, -gap, -1500)),
    ];
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", graph::pin::NativeArea::OFF),
            pin("c", "c", graph::pin::NativeArea::OFF),
            junction("n", "m1", false),
            junction("m", "m1", false),
        ],
        segments: vec![
            segment("f", "m1", "a", "n", graph::segment::Direction::UP, 0, false),
            segment(
                "g",
                "m1",
                "n",
                "m",
                graph::segment::Direction::LEFT,
                0,
                false,
            ),
            segment(
                "h",
                "m1",
                "m",
                "c",
                graph::segment::Direction::DOWN,
                0,
                false,
            ),
        ],
        orders: vec![order(
            graph::spatial_order::Direction::BOTTOM_TO_TOP,
            &["floor", "g"],
        )],
        ..Default::default()
    };
    let pins = vec![
        request_pin("a", pin_shape("m1", rect(3600, 0, 3600 + width, 400))),
        request_pin("c", pin_shape("m1", rect(-gap - width, -2000, -gap, -1500))),
    ];
    let floor = rect(1000, -5000, 2000, piece.y1 + gap - drawn_space);
    OwnNet {
        request: request_of(
            resistor_block("own_net"),
            Vec::new(),
            shapes,
            graph,
            pins,
            vec![object("floor", floor)],
        ),
        gap,
        space,
        width,
    }
}
