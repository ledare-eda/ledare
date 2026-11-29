// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! capacitor_edges_test.py's tests (capacitor_edges.rs): routes keep edges
//! on the descriptor's layers out from under MIM plates, as `finish`
//! (draw_finishing's `checked`) and the lowering hold them, each plate
//! checked whatever the turn that the row gives it. The plates' problems are
//! the layout's own check of them (spacing's `plate_problems`), which
//! `finish` and the lowering's proof read.

use std::collections::BTreeMap;

use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Placement, Shape, cell};
use geometry::Rect;
use lowering_cases::{first, result_of};
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::capacitor_edges::{
    abutting, crossing, crossings, drawn_shapes, enclosing, geometric, message, placed, plate_layer,
};
use rows_cases::declared::{capacitors, declarations, inout};
use rows_cases::{Placed, place};

/// The problems of `shapes`' edges under the MIM top plates that they
/// hold, as the layout's own check finds them (spacing's
/// `plate_problems`).
fn problems(placed: &Placed, shapes: &[Shape]) -> Vec<String> {
    let seen: Vec<spacing::Shape<'_>> = shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: geometric(s.rect.as_option().expect("a shape's rect")),
            net: &s.net,
        })
        .collect();
    spacing::plate_problems(&placed.inputs.tech, &seen)
}

/// A shape of `net` on `layer` at `at`.
fn shape(layer: &str, at: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: buffa::MessageField::some(message(at)),
        ..Default::default()
    }
}

/// The top plate of sky130A's capacitor of one, unturned, in um as the
/// words write it.
const PLATE: &str = "(-5, 0)-(5, 10)";

/// The problem of a shape of `net` on `layer` at `at` with an edge under
/// the top plate at `plate`, each in um as the words write them: the
/// Python's sentence whole, read at the base.
fn under_plate(layer: &str, at: &str, net: &str, plate: &str) -> String {
    format!(
        "{layer} {at} um ({net}) has an edge under a MIM top plate at {plate} um; keep it \
         outside, or enclosing the whole plate"
    )
}

/// The words of finish's refusal of sky130A's capacitor of one, whose
/// resistor and wire's pin no case draws, `problem` the last of its
/// problems: the Python's whole, read at the base.
fn refused_with(problem: &str) -> String {
    format!(
        "capacitor_edges_d490709870c8:\n  port wire has no pin\n  R has 1 devices in the \
         schematic but 0 in the layout\n  {problem}\n\nRows:\nNative rows (top to bottom):\n\
         capacitors('C', name='cap', contacts='right'): active y = -0.14 to 10.14 um\n\
         minimum gaps (nm): ()"
    )
}

#[test]
fn finish_catches_explicit_crossings_on_every_listed_layer() {
    for layer in ["nwell", "diff", "tap", "poly", "li", "m1", "m2"] {
        for (at, written) in [
            (Rect::new(-1000, 4000, 11000, 5000), "(-6, 4)-(6, 5)"),
            (Rect::new(4000, 4000, 5000, 5000), "(-1, 4)-(0, 5)"),
        ] {
            let (mut placed, x, y) = placed("sky130A", 1, 0);
            placed.draw(layer, "top", message(at.moved(x, y)));
            let words = placed
                .finish()
                .expect_err("finish refuses the edge under the plate");
            assert_eq!(
                words,
                refused_with(&under_plate(layer, written, "top", PLATE)),
                "{layer} {at:?}"
            );
        }
    }
}

#[test]
fn outside_abutting_and_enclosing_are_allowed_but_inside_is_not() {
    let (placed, x, y) = placed("sky130A", 1, 0);
    let plate = drawn_shapes(&placed)
        .into_iter()
        .find(|s| s.layer == "capm")
        .map(|s| geometric(s.rect.as_option().expect("its rect")))
        .expect("the top plate");
    let tech = &placed.inputs.tech;
    let space = tech.space("m1", None).expect("m1's space");
    let inside = shape("m1", Rect::new(0, 1000, 1000, 2000).moved(x, y), "top");
    let outside = Rect::new(-1000, 1000, 0, 2000).moved(x, y);
    let near = shape("m1", outside.moved(-tech.grid(), 0), "top");
    let enclosing = shape("m1", plate.grown(space, space).expect("grown"), "top");
    let equal = shape("m1", plate, "top");
    let top = shape("capm", plate, "top");
    let shapes = [
        top.clone(),
        shape("m1", outside, "top"),
        near,
        enclosing,
        equal,
    ];
    assert_eq!(problems(&placed, &shapes), Vec::<String>::new());
    assert_eq!(
        problems(&placed, &[top, inside]),
        vec![under_plate("m1", "(-5, 1)-(-4, 2)", "top", PLATE)]
    );
}

/// Of each net, pins below the plate, past its bottom edge by less than a
/// pin, over its middle and at its bottom edge: the first two lowered and
/// their drawing holding no edge under the plate, the others refused as
/// unproven for the plate, in the Python's words whole, read at the base,
/// the cell as it was.
#[test]
fn lowering_accepts_disjoint_and_refuses_inside_and_crossing() {
    for (net, y, xs) in crossings() {
        let (mut placed, request) = crossing(net, y, xs);
        let result = result_of(&first(request));
        if y >= 0 {
            use lowering_rust_proto::ledare::lowering::__buffa::oneof::{failure, result};
            let Some(result::Result::Failure(refused)) = &result.result else {
                panic!("{net} {y}: a failure: {result:?}");
            };
            assert!(
                matches!(refused.failure, Some(failure::Failure::Unproven(_))),
                "{net} {y}: an unproven separation: {refused:?}"
            );
            assert_eq!(
                failure_words::text(&lowering_cases::failure(&result)),
                format!(
                    "across (m1, {net}) and existing geometry (m1, top) lack a proven \
                     separation from a MIM top plate (or proven enclosure of the whole \
                     plate); add a spatial order between the relevant segments, junctions \
                     or placed objects, or change the explicit path. No detour was chosen."
                ),
                "{net} {y}"
            );
            placed.apply_refused(&result);
        } else {
            placed.apply(&result);
            let drawn = drawn_shapes(&placed);
            assert_eq!(problems(&placed, &drawn), Vec::<String>::new(), "{net} {y}");
        }
    }
}

/// Ordered below the plate's bound on m1, which an object holds of no
/// space of its own: drawn, its drawing holding no edge under the plate.
#[test]
fn an_order_can_abut_a_projected_bound_without_a_margin() {
    let (mut placed, request) = abutting();
    placed.apply(&result_of(&first(request)));
    let drawn = drawn_shapes(&placed);
    assert_eq!(problems(&placed, &drawn), Vec::<String>::new());
}

/// 12 um wide, its m1 enclosing the whole plate: drawn, holding no edge
/// under it.
#[test]
fn lowering_proves_enclosure_of_the_whole_plate() {
    let (mut placed, request) = enclosing();
    placed.apply(&result_of(&first(request)));
    let drawn = drawn_shapes(&placed);
    assert_eq!(problems(&placed, &drawn), Vec::<String>::new());
}

/// A capacitor, placed as a row of its own, beside a child's m1 pin that
/// abuts the top plate's left edge from its lower left corner up; the child
/// moved 5 um right, its pin under the plate: finish refuses its edge, in
/// the Python's words whole, read at the base (`_with_child`, the child's
/// cell given the layout as the drawing is given a child's, and placed in
/// the cell as `layout.cell.place` places it).
#[test]
fn finish_checks_placed_child_shapes_under_a_parent_plate() {
    let pdk = "sky130A";
    let classes = pdk_classes::Pdk::new(lowering_cases::request_testing::descriptor(pdk))
        .expect("the PDK's classes");
    let nets = |pins: &[(&str, &str)]| -> BTreeMap<String, Connected> {
        pins.iter()
            .map(|&(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
            .collect()
    };
    let mut child_nets = Netlist::default();
    let resistor = classes
        .resistor_class("poly_high")
        .and_then(|class| class.resistor(1000, None, 1))
        .expect("a poly_high resistor");
    child_nets
        .place_device(
            "R",
            resistor,
            &nets(&[("a", "wire"), ("b", "bottom"), ("body", "bottom")]),
        )
        .expect("the resistor placed");
    let child = child_nets
        .build("edge_pin", &[inout("wire"), inout("bottom")])
        .expect("the child built");
    let mut parent = Netlist::default();
    let capacitor = classes
        .capacitor_class("mim")
        .and_then(|class| class.capacitor(10000, 10000, 1))
        .expect("a MIM capacitor");
    parent
        .place_device("C", capacitor, &nets(&[("a", "top"), ("b", "bottom")]))
        .expect("the capacitor placed");
    parent
        .place_instance(
            "X",
            &child,
            &nets(&[("wire", "wire"), ("bottom", "bottom")]),
        )
        .expect("the child placed");
    let package = parent
        .build(
            "edge_parent",
            &[inout("top"), inout("bottom"), inout("wire")],
        )
        .expect("the block built");
    let row = capacitors("cap", &["C"], "right", &[]);
    let mut placed = place(package, pdk, declarations(vec![row], &[]));
    let plate = drawn_shapes(&placed)
        .into_iter()
        .find(|s| s.layer == plate_layer(&placed))
        .map(|s| geometric(s.rect.as_option().expect("its rect")))
        .expect("the top plate");
    // The child's cell: its m1 pin of wire, from its origin up.
    let pin = message(Rect::new(-140, 0, 0, 12000));
    let library = Library {
        top: child.top.clone(),
        pdk: pdk.into(),
        cells: vec![Cell {
            name: child.top.clone(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".into(),
                    net: "wire".into(),
                    rect: buffa::MessageField::some(pin.clone()),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    net: "wire".into(),
                    layer: "m1".into(),
                    rect: buffa::MessageField::some(pin),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bytes = library.encode_to_vec();
    placed.inputs.children = child_cells::Children::new(vec![child_cells::Child::new(
        library,
        bytes,
        "edge_pin".to_string(),
    )]);
    // Placed at the plate's lower left corner, and moved 5 um right.
    placed.drawing.cell.placements.push(Placement {
        name: "X".into(),
        cell: child.top.clone(),
        x: plate.x0 + 5000,
        y: plate.y0,
        ..Default::default()
    });
    let words = placed
        .finish()
        .expect_err("finish refuses the child's edge");
    assert_eq!(
        words,
        format!(
            "edge_parent_9744d679af42:\n  port top, bottom, wire has no pin\n  m4 at (-4.765, \
             0.235)-(4.765, 9.765) um is over X (edge_pin_a07d04732523), whose own fill is on \
             m4: route over a block on a layer that it leaves open (Layout.leave_open)\n  m3 \
             at (-5.14, -0.14)-(5.69, 10.14) um is over X (edge_pin_a07d04732523), whose own \
             fill is on m3: route over a block on a layer that it leaves open \
             (Layout.leave_open)\n  {}\n\nRows:\nNative rows (top to bottom):\n\
             capacitors('C', name='cap', contacts='right'): active y = -0.14 to 10.14 um\n\
             minimum gaps (nm): ()",
            under_plate("m1", "(-0.14, 0)-(0, 12)", "wire", PLATE)
        )
    );
}

/// Each top plate of a capacitor of two, its row turning it 0, 90, 180 or
/// 270, is a plate that an edge under it breaks: a wire within each, its
/// problem in the order and the words of the Python's, read at the base,
/// and none where one covers both.
#[test]
fn each_plate_of_a_turned_capacitor_is_checked() {
    // Each plate's wire and the plate, in um as the words write them.
    let left = ("(-9.42, 1)-(-1.42, 9)", "(-10.42, 0)-(-0.42, 10)");
    let right = ("(1.42, 1)-(9.42, 9)", "(0.42, 0)-(10.42, 10)");
    let low = ("(-4, 1)-(4, 9)", PLATE);
    let high = ("(-4, 11.84)-(4, 19.84)", "(-5, 10.84)-(5, 20.84)");
    for (turned, order) in [
        (0, [left, right]),
        (90, [low, high]),
        (180, [right, left]),
        (270, [high, low]),
    ] {
        let (placed, _, _) = placed("sky130A", 2, turned);
        let shapes = drawn_shapes(&placed);
        let plates: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == "capm")
            .map(|s| geometric(s.rect.as_option().expect("its rect")))
            .collect();
        assert_eq!(plates.len(), 2, "{turned}");
        let mut wired = shapes.clone();
        wired.extend(
            plates
                .iter()
                .map(|p| shape("m1", p.grown(-1000, -1000).expect("within"), "top")),
        );
        let found: Vec<String> = order
            .iter()
            .map(|(wire, plate)| under_plate("m1", wire, "top", plate))
            .collect();
        assert_eq!(problems(&placed, &wired), found, "{turned}");
        let mut covered = shapes.clone();
        covered.push(shape(
            "m1",
            Rect::bounding(plates.iter().copied()).expect("both plates"),
            "top",
        ));
        assert_eq!(
            problems(&placed, &covered),
            Vec::<String>::new(),
            "{turned}"
        );
    }
}

/// The refusal of finish on gf180mcuD, whose descriptor restricts no layer
/// under a MIM plate: of the undrawn resistor and the wire's pin alone,
/// the Python's words whole, read at the base, no word of a plate. That
/// finish leaves the plates' check undone there, a mock of `Layout`'s, stays
/// with `Layout`.
#[test]
fn finish_skips_projection_work_without_restricted_layers() {
    let (mut placed, _, _) = placed("gf180mcuD", 1, 0);
    let words = placed
        .finish()
        .expect_err("finish refuses the undrawn resistor");
    assert_eq!(
        words,
        "capacitor_edges_69c218ec536e:\n  port wire has no pin\n  R has 1 devices in the \
         schematic but 0 in the layout\n\nRows:\nNative rows (top to bottom):\n\
         capacitors('C', name='cap', contacts='right'): active y = -0.6 to 10.6 um\n\
         minimum gaps (nm): ()"
    );
    assert!(!words.contains("MIM"), "{words}");
}
