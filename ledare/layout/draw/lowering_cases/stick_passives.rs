//! The lowering requests of `ledare/layout/stick/cases/passives_test.py`'s
//! `CapacitorsTest` lowering cases: a capacitor row's own space on its bottom
//! plate's layer, widening a gap below the plate, a via down from terminal b
//! refused on the plate, and an object's own space refused off its metals or
//! negative.

use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::first;
use lowering_cases::request_testing::{pin, segment, via};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows::Space;

use crate::stick_schematics::capacitors_over;
use crate::{StickPrepared, spaceless};

macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.stick.cases.passives_test.CapacitorsTest.",
            $name
        )
    };
}

pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Each case here by its Python test's id, with its requests, in their order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut widen_requests = Vec::new();
    let _ = plate_widens_gap(&mut widen_requests);
    vec![
        (
            id!("test_without_its_space_the_proof_refuses_unrelated_metal"),
            PDKS.iter()
                .map(|pdk| first(without_space_request(pdk)))
                .collect(),
        ),
        (id!("test_the_plate_s_space_widens_a_gap"), widen_requests),
        (
            id!("test_a_via_down_from_terminal_b_is_refused_on_the_plate"),
            vec![first(via_down_from_b_request())],
        ),
        (
            id!("test_an_objects_own_space_is_on_a_metal_that_it_stands_for"),
            invalid_own_space_requests()
                .into_iter()
                .map(|(_, req)| first(req))
                .collect(),
        ),
    ]
}

fn order(direction: Order, items: &[&str], name: &str) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        name: name.into(),
        ..Default::default()
    }
}

/// `capacitors/over` on `pdk` with every object's own spaces dropped.
pub fn without_space_request(pdk: &str) -> lowering::Request {
    let prep = StickPrepared::prepare(&capacitors_over(), pdk, None);
    spaceless(prep.first_request(None))
}

/// On `sky130A`, CC.a's m4 run turning down at a via between the rows and an
/// m3 column to RZ.b: widens the gap between `cc` and `rz`, returning the
/// prepared layout (with the drawing applied), the initial placed rows, and
/// the moved rows.
pub fn plate_widens_gap(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (
    StickPrepared,
    placement_rust_proto::ledare::rows::Placed,
    placement_rust_proto::ledare::rows::Placed,
) {
    let mut prep = StickPrepared::prepare(&capacitors_over(), "sky130A", None);
    let before = prep.rows();
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "cc.CC.a", NativeArea::OFF),
            via("turn", "m3", "m4", None, None),
            pin("b", "rz.RZ.b", NativeArea::OFF),
            via("lower", "m1", "m3", Some("b"), None),
        ],
        segments: vec![
            segment("down4", "m4", "a", "turn", Direction::DOWN, 0, false),
            segment("down3", "m3", "turn", "lower", Direction::DOWN, 0, false),
        ],
        orders: vec![
            order(Order::TOP_TO_BOTTOM, &["row.cc", "turn"], "below_cc"),
            order(Order::TOP_TO_BOTTOM, &["turn", "row.rz"], "above_rz"),
        ],
        ..Default::default()
    };
    let req = prep.first_request(Some(&graph));
    let (result, moved) = prep.lower_recorded(req, recorded);
    let after = moved.clone().expect("the gap widened");
    let choices = lowering_cases::choices(&result);
    draw_lowering::applied::applied(
        &mut prep.placed.drawing,
        &prep.placed.inputs,
        &buffa::Message::encode_to_vec(&result),
        moved,
        &choices,
    )
    .unwrap_or_else(|r| panic!("the drawing applied: {}", r.failure.said()));
    (prep, before, after)
}

/// On `sky130A`, a via down from CC.b on the capacitor's bottom plate.
pub fn via_down_from_b_request() -> lowering::Request {
    let prep = StickPrepared::prepare(&capacitors_over(), "sky130A", None);
    let graph = graph::Graph {
        nodes: vec![
            pin("b", "cc.CC.b", NativeArea::OFF),
            via("down", "m3", "m4", Some("b"), None),
        ],
        ..Default::default()
    };
    prep.first_request(Some(&graph))
}

/// On `sky130A`, `capacitors/over` with `row.cc`'s own space set to invalid
/// `(layer, nm)` pairs.
pub fn invalid_own_space_requests() -> Vec<((&'static str, i64), lowering::Request)> {
    let prep = StickPrepared::prepare(&capacitors_over(), "sky130A", None);
    let base = spaceless(prep.first_request(None));
    [("m5", 1200), ("capm", 1200), ("m3", -1)]
        .into_iter()
        .map(|(layer, nm)| {
            let mut req = base.clone();
            if let Some(objects) = req.objects.as_option_mut()
                && let Some(cc) = objects.objects.iter_mut().find(|o| o.name == "row.cc")
            {
                cc.spaces = vec![Space {
                    layer: layer.into(),
                    nm,
                    ..Default::default()
                }];
            }
            ((layer, nm), req)
        })
        .collect()
}
