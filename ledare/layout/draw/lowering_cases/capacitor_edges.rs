// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests and the layouts of capacitor_edges_test.py: routes keep
//! edges on the descriptor's layers out from under MIM plates. `finish`'s
//! and the lowering's checks are held on a capacitor placed as a row of its
//! own, its declaration given as data (`place`, as the test's `_placed`
//! placed it with `Layout.place_declarations`), each case's shapes at
//! offsets from the placed top plate's lower left corner, and each plate
//! checked whatever the turn that the row gives it.

use std::collections::BTreeMap;

use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use circuit_rust_proto::ledare::Package;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::first;
use lowering_cases::request_testing::{pin, segment};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use procedural_finish::netlist::{Connected, Netlist};

use crate::declared::{capacitors, declarations, inout};
use crate::{Placed, place};

/// The id of capacitor_edges_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.capacitor_edges_test.CapacitorEdgesTest.",
            $name
        )
    };
}

pub const CROSSING: &str = id!("test_lowering_accepts_disjoint_and_refuses_inside_and_crossing");
pub const ABUTTING: &str = id!("test_an_order_can_abut_a_projected_bound_without_a_margin");
pub const ENCLOSING: &str = id!("test_lowering_proves_enclosure_of_the_whole_plate");

/// A rectangle's message.
pub fn message(r: Rect) -> RectMessage {
    RectMessage {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// A message's rectangle.
pub fn geometric(r: &RectMessage) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// The block (`_block`): a 10 um MIM capacitor C from top to bottom,
/// `multiplier` of it, and a resistor R from wire to bottom, which no case
/// draws; built as `capacitor_edges` with the ports top, bottom and wire.
pub fn block(pdk: &str, multiplier: i32) -> Package {
    let classes = pdk_classes::Pdk::new(lowering_cases::request_testing::descriptor(pdk))
        .expect("the PDK's classes");
    let nets = |pins: &[(&str, &str)]| -> BTreeMap<String, Connected> {
        pins.iter()
            .map(|&(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
            .collect()
    };
    let mut netlist = Netlist::default();
    let capacitor = classes
        .capacitor_class("mim")
        .and_then(|class| class.capacitor(10000, 10000, multiplier))
        .expect("a MIM capacitor");
    netlist
        .place_device("C", capacitor, &nets(&[("a", "top"), ("b", "bottom")]))
        .expect("the capacitor placed");
    let resistor = classes
        .resistor_class("poly_high")
        .and_then(|class| class.resistor(1000, None, 1))
        .expect("a poly_high resistor");
    netlist
        .place_device(
            "R",
            resistor,
            &nets(&[("a", "wire"), ("b", "bottom"), ("body", "bottom")]),
        )
        .expect("the resistor placed");
    netlist
        .build(
            "capacitor_edges",
            &[inout("top"), inout("bottom"), inout("wire")],
        )
        .expect("the block built")
}

/// The capacitor, `multiplier` of it, placed as a row of its own, its
/// bottom plate reaching past its top plates on the right, turned
/// `turned`, its terminals pinned; and its first top plate's lower left
/// corner, from which each case's shapes stand (`_placed`).
pub fn placed(pdk: &str, multiplier: i32, turned: i64) -> (Placed, i64, i64) {
    let turns = if turned == 0 {
        vec![]
    } else {
        vec![("C", turned)]
    };
    let row = capacitors("cap", &["C"], "right", &turns);
    let mut placed = place(block(pdk, multiplier), pdk, declarations(vec![row], &[]));
    let rows = placed.request(&graph::Graph::default(), &[], &[]);
    for pin in rows.pins.iter().filter(|p| p.name.starts_with("cap.C.")) {
        let shape = pin.shape.as_option().expect("the pin's shape");
        let at = shape.rect.clone().into_option().expect("its rect");
        placed.cell_pin(&shape.net, &shape.layer, at);
    }
    let layer = plate_layer(&placed);
    let plate = drawn_shapes(&placed)
        .into_iter()
        .find(|s| s.layer == layer)
        .expect("a top plate");
    let at = geometric(plate.rect.as_option().expect("its rect"));
    (placed, at.x0, at.y0)
}

/// The top plates' layer of the PDK's capacitors.
pub fn plate_layer(placed: &Placed) -> String {
    placed.inputs.tech.pdk().layout.capacitors[0].plate.clone()
}

/// The shapes drawn so far, the cell's own and its rows' (`_drawn_shapes`).
pub fn drawn_shapes(placed: &Placed) -> Vec<Shape> {
    placed.drawing.cell.shapes.clone()
}

/// The pins a and b of `net` on m1, each `size` square, centred at `xs`
/// from the plate's corner at `y` (the test's pins).
pub fn pin_shapes(
    corner: (i64, i64),
    xs: (i64, i64),
    y: i64,
    size: i64,
    net: &str,
) -> Vec<(&'static str, Shape)> {
    [("a", xs.0), ("b", xs.1)]
        .into_iter()
        .map(|(name, x)| {
            let at = Rect::centered(corner.0 + x, corner.1 + y, size, size).expect("a pin");
            let shape = Shape {
                layer: "m1".into(),
                net: net.into(),
                rect: buffa::MessageField::some(message(at)),
                ..Default::default()
            };
            (name, shape)
        })
        .collect()
}

/// The pins as `pin_shapes` gives them, each drawn into the cell as the
/// block's own, as the test drew them (`layout.cell.add`).
pub fn pins_at(
    placed: &mut Placed,
    corner: (i64, i64),
    xs: (i64, i64),
    y: i64,
    size: i64,
    net: &str,
) -> Vec<(&'static str, Shape)> {
    let pins = pin_shapes(corner, xs, y, size, net);
    for (_, shape) in &pins {
        let at = shape.rect.clone().into_option().expect("the pin's rect");
        placed.draw(&shape.layer, &shape.net, at);
    }
    pins
}

/// The graph of testdata/<name>.txtpb (`_graph`): an m1 segment from a to
/// b, right; across the plate, ordered below its bound on m1
/// (`plate_abutting`), or 12 um wide (`plate_enclosing`).
pub fn graph_of(name: &str) -> graph::Graph {
    let width = if name == "plate_enclosing" { 12000 } else { 0 };
    let orders = if name == "plate_abutting" {
        vec![graph::SpatialOrder {
            direction: Order::BOTTOM_TO_TOP.into(),
            items: vec!["across".into(), "plate".into()],
            name: "below".into(),
            layers: vec!["m1".into()],
            ..Default::default()
        }]
    } else {
        Vec::new()
    };
    graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            pin("b", "b", NativeArea::OFF),
        ],
        segments: vec![segment(
            "across",
            "m1",
            "a",
            "b",
            Direction::RIGHT,
            width,
            false,
        )],
        orders,
        ..Default::default()
    }
}

/// The pins as a request's own, as lowered.py's `request_of` wrote those
/// that a test gave it.
pub fn given(pins: Vec<(&'static str, Shape)>) -> Vec<placed::Pin> {
    pins.into_iter()
        .map(|(name, shape)| placed::Pin {
            name: name.into(),
            shape: buffa::MessageField::some(shape),
            ..Default::default()
        })
        .collect()
}

/// The crossing test's nets and heights, in its order, and the pins' xs at
/// each height.
pub fn crossings() -> Vec<(&'static str, i64, (i64, i64))> {
    let mut all = Vec::new();
    for net in ["wire", "top", "bottom"] {
        for y in [-1000, -70, 5000, 0] {
            let xs = if y == 5000 {
                (2000, 8000)
            } else {
                (-3000, 14000)
            };
            all.push((net, y, xs));
        }
    }
    all
}

/// A crossing case: the layout, its pins drawn, and its request.
pub fn crossing(net: &str, y: i64, xs: (i64, i64)) -> (Placed, lowering::Request) {
    let (mut placed, x0, y0) = placed("sky130A", 1, 0);
    let pins = pins_at(&mut placed, (x0, y0), xs, y, 140, net);
    let request = placed.request_of(&graph_of("plate_across"), given(pins), None, &[]);
    (placed, request)
}

/// The abutting case: pins of wire 70 nm below the plate's corner, beyond
/// it either side, the route ordered below the plate's bound on m1, the
/// plate an object of m1 of no space of its own.
pub fn abutting() -> (Placed, lowering::Request) {
    let (mut placed, x0, y0) = placed("sky130A", 1, 0);
    let pins = pins_at(&mut placed, (x0, y0), (-3000, 14000), -70, 140, "wire");
    let plate = Rect::new(x0, y0, x0 + 10000, y0 + 10000);
    let object = placed::Object {
        name: "plate".into(),
        rect: buffa::MessageField::some(message(plate)),
        layers: vec!["m1".into()],
        spaces: vec![placed::Space {
            layer: "m1".into(),
            nm: 0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let request = placed.request_of(
        &graph_of("plate_abutting"),
        given(pins),
        Some(vec![object]),
        &[],
    );
    (placed, request)
}

/// The enclosing case: an m1 cover of wire over the whole plate and more,
/// and pins of wire 12 um square at the plate's middle height, at its left
/// and right edges, routed 12 um wide.
pub fn enclosing() -> (Placed, lowering::Request) {
    let (mut placed, x0, y0) = placed("sky130A", 1, 0);
    let cover = Rect::new(x0 - 10000, y0 - 5000, x0 + 20000, y0 + 15000);
    placed.draw("m1", "wire", message(cover));
    let pins = pin_shapes((x0, y0), (0, 10000), 5000, 12000, "wire");
    let request = placed.request_of(&graph_of("plate_enclosing"), given(pins), None, &[]);
    (placed, request)
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            CROSSING,
            crossings()
                .into_iter()
                .map(|(net, y, xs)| first(crossing(net, y, xs).1))
                .collect(),
        ),
        (ABUTTING, vec![first(abutting().1)]),
        (ENCLOSING, vec![first(enclosing().1)]),
    ]
}
