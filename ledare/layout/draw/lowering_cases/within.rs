// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of within_test.py: the dogleg's spine held at a band's
//! right end, and by its points within a band narrower than its wire, as
//! its turn is on each PDK; and withins of what holds no shape of its own,
//! of no object or of no name, refused.

use cell_rust_proto::ledare::Rect as RectMessage;
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::first;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;

use crate::segment_cases::{Kind, Prepared, prepare, program};

/// The id of within_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.within_test.WithinTest.",
            $name
        )
    };
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let flush = flush_band();
    let narrow = narrow_band("gf180mcuD");
    vec![
        (
            id!("test_a_spine_held_at_a_bands_right_end_stands_flush_with_it"),
            vec![
                first(spine("gf180mcuD", &[held_flush()], Some(flush.clone()))),
                first(spine("gf180mcuD", &[], Some(flush))),
            ],
        ),
        (
            id!("test_a_spine_held_by_its_points_stands_its_wire_past_a_narrower_band"),
            vec![
                first(spine(
                    "gf180mcuD",
                    &[by_points("link.spine")],
                    Some(narrow.clone()),
                )),
                first(spine("gf180mcuD", &[], Some(narrow))),
            ],
        ),
        (
            id!("test_a_turn_held_by_its_point_stands_within_a_band_on_each_pdk"),
            ["gf180mcuD", "sky130A"]
                .into_iter()
                .flat_map(|pdk| {
                    let band = narrow_band(pdk);
                    [
                        first(spine(
                            pdk,
                            &[by_points("link.after_leave")],
                            Some(band.clone()),
                        )),
                        first(spine(pdk, &[], Some(band))),
                    ]
                })
                .collect(),
        ),
        (
            id!("test_a_within_of_no_items_own_shape_or_of_no_object_is_refused"),
            refused()
                .into_iter()
                .map(|(within, _)| first(spine("gf180mcuD", &[within], None)))
                .collect(),
        ),
    ]
}

/// A within of the graph's, of no end, layers or label unless set.
pub fn within(name: &str, item: &str, object: &str) -> graph::Within {
    graph::Within {
        name: name.into(),
        item: item.into(),
        object: object.into(),
        end: graph::within::End::NEITHER.into(),
        ..Default::default()
    }
}

/// The dogleg on `pdk`.
pub fn dogleg(pdk: &str) -> Prepared {
    prepare(pdk, Kind::Dogleg)
}

/// The request of the dogleg on `pdk`, its m1 wire up between R0 and R1,
/// which its order keeps it between, with `withins` and an object `band`
/// at `band` after the specimen's, where given (the test's `spine`).
pub fn spine(pdk: &str, withins: &[graph::Within], band: Option<RectMessage>) -> lowering::Request {
    let case = dogleg(pdk);
    let mut objects = case.objects.clone();
    if let Some(band) = band {
        objects.push(placed::Object {
            name: "band".into(),
            rect: buffa::MessageField::some(band),
            ..Default::default()
        });
    }
    let mut graph = program(Kind::Dogleg);
    graph.withins = withins.to_vec();
    case.request(&graph, Some(objects), &[])
}

/// Halfway between R0 and R1 on `pdk`, down to the grid, and the specimen.
pub fn middle(pdk: &str) -> (i64, Prepared) {
    let case = dogleg(pdk);
    let grid = case.placed.inputs.tech.grid();
    let (r0, r1) = (case.object("R0"), case.object("R1"));
    let middle = (r0.x1 + (r1.x0 - r0.x1).div_euclid(2)).div_euclid(grid) * grid;
    (middle, case)
}

/// A band from R0's right edge whose own ends 2 nm short of the grid step
/// past the middle, on gf180mcuD.
pub fn flush_band() -> RectMessage {
    let (middle, case) = middle("gf180mcuD");
    let grid = case.placed.inputs.tech.grid();
    let (r0, r1) = (case.object("R0"), case.object("R1"));
    RectMessage {
        x0: r0.x1,
        y0: r0.y0,
        x1: middle + grid - 2,
        y1: r1.y1,
        ..Default::default()
    }
}

/// The spine held at the band's right end on m1.
pub fn held_flush() -> graph::Within {
    let mut held = within("c", "link.spine", "band");
    held.end = graph::within::End::RIGHT.into();
    held.layers = vec!["m1".into()];
    held
}

/// A band 100 nm wide, from 50 nm left of the middle between R0 and R1 on
/// `pdk`.
pub fn narrow_band(pdk: &str) -> RectMessage {
    let (middle, case) = middle(pdk);
    let (r0, r1) = (case.object("R0"), case.object("R1"));
    RectMessage {
        x0: middle - 50,
        y0: r0.y0,
        x1: middle + 50,
        y1: r1.y1,
        ..Default::default()
    }
}

/// `item` held within the band by its points.
pub fn by_points(item: &str) -> graph::Within {
    let mut held = within("c", item, "band");
    held.points = true;
    held
}

/// The withins that the lowering refuses, each with the words of its
/// refusal's subject, in the test's order: a junction's within not by its
/// points; a pin's by its points; of no object; of no name.
pub fn refused() -> Vec<(graph::Within, &'static str)> {
    let mut turn = within("c", "link.after_leave", "R0");
    turn.label = "c in R0".into();
    let mut pin = within("c", "a", "R0");
    pin.points = true;
    vec![
        (turn, "a junction"),
        (pin, "a pin"),
        (within("c", "link.spine", "R9"), "no object"),
        (within("", "link.spine", "R0"), "no name"),
    ]
}

/// The withins by their points that the program refuses as the way there
/// does, at an end or on layers, each with the label it reads: written as
/// withins not by their points and set so in the message, as the test's
/// hook set them (`by_points`).
pub fn pointed_after() -> Vec<graph::Within> {
    let mut left = within("c", "link.spine", "band");
    left.end = graph::within::End::LEFT.into();
    left.label = "the spine".into();
    let mut right = within("c", "link.spine", "band");
    right.end = graph::within::End::RIGHT.into();
    let mut layers = within("c", "link.spine", "band");
    layers.layers = vec!["m1".into()];
    vec![left, right, layers]
}

/// `held`'s request on the dogleg with a band at (0, 0)-(1, 1) um, its
/// withins then set to be by their points in the message.
pub fn pointed_request(held: &graph::Within) -> lowering::Request {
    let mut request = spine(
        "gf180mcuD",
        std::slice::from_ref(held),
        Some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 1000,
            y1: 1000,
            ..Default::default()
        }),
    );
    if let Some(graph) = request.graph.as_option_mut() {
        for within in &mut graph.withins {
            within.points = true;
        }
    }
    request
}
