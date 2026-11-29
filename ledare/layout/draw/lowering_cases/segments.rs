// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of segments_test.py's cases on segment_cases.py's
//! specimens: the specimens' graphs split, reversed and reordered, which
//! draw the same; a native pin's mirror axes and a completed obstacle
//! order; reaching junctions, bends, layer changes and nets refused; an
//! obstacle that needs a side; objects on layers; and vias landed on pins
//! that hold their pads or not. Its cases of pins alone, no rows, are the
//! lowering's cases' (routing/lowering/cases/segments.rs).

use cell_rust_proto::ledare::Rect as RectMessage;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::request_testing::{junction, segment, via};
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts};

use crate::segment_cases::{Kind, Prepared, left_to_right, prepare, prepare_stated, program};

/// The id of segments_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.segments_test.SegmentsTest.",
            $name
        )
    };
}

/// The PDKs that these cases run on, in their order.
pub const PDKS: [&str; 2] = ["sky130A", "gf180mcuD"];

/// The specimens' kinds, in the tests' order.
pub const KINDS: [Kind; 4] = [Kind::Bend, Kind::Transition, Kind::Branch, Kind::Dogleg];

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| requests.into_iter().map(first).collect();
    let each =
        |f: &dyn Fn(&str, Kind) -> Vec<lowering::Request>| -> Vec<lowering::LoweringRequest> {
            PDKS.iter()
                .flat_map(|&pdk| KINDS.iter().flat_map(move |&kind| f(pdk, kind)))
                .map(first)
                .collect()
        };
    vec![
        (
            id!("test_split_each_segment_keeps_bends_branches_and_vias"),
            each(&|pdk, kind| {
                let mut requests = vec![built_request(pdk, kind)];
                requests.extend(splits(pdk, kind).into_iter().map(|(_, _, request)| request));
                requests
            }),
        ),
        (
            id!("test_reversing_endpoint_spelling_preserves_physical_geometry"),
            each(&|pdk, kind| vec![built_request(pdk, kind), reversed(pdk, kind).1]),
        ),
        (
            id!("test_native_pin_mirror_axes_and_a_completed_obstacle_order"),
            firsts(
                mirrored()
                    .into_iter()
                    .map(|(_, _, request)| request)
                    .collect(),
            ),
        ),
        (
            id!("test_a_reaching_junction_ends_one_segment_that_a_counterpart_holds"),
            firsts(reaching().to_vec()),
        ),
        (
            id!("test_reordering_declarations_does_not_change_geometry"),
            firsts(vec![
                built_request("gf180mcuD", Kind::Dogleg),
                reordered().1,
            ]),
        ),
        (
            id!("test_bend_direction_conflict_names_segment_and_pins"),
            with_rooms(vec![bend_conflict()]),
        ),
        (
            id!("test_layer_change_requires_explicit_via"),
            firsts(vec![layer_change()]),
        ),
        (
            id!("test_cross_net_branch_is_rejected"),
            firsts(vec![cross_net()]),
        ),
        (
            id!("test_obstacle_needs_a_selected_side"),
            firsts(obstacle().1.to_vec()),
        ),
        (
            id!("test_an_object_on_layers_keeps_their_spacing_and_a_grid"),
            firsts({
                let mut requests: Vec<lowering::Request> = on_layers()
                    .into_iter()
                    .map(|(_, _, request)| request)
                    .collect();
                requests.push(on_a_layer_of_none());
                requests
            }),
        ),
        (
            id!("test_direct_via_landing_must_fit_native_terminal"),
            with_rooms(landings().into_iter().map(|(_, request)| request).collect()),
        ),
        (
            id!("test_a_via_pad_lies_along_a_pin_that_holds_it_only_so"),
            firsts(along().into_iter().map(|(_, _, request)| request).collect()),
        ),
        (
            id!("test_each_way_of_a_vias_cuts_fits_its_pin_alone"),
            firsts(vec![each_way().2]),
        ),
        (
            id!("test_via_area_is_shared_only_on_incident_segment_layers"),
            firsts(vec![via_area().1]),
        ),
    ]
}

/// Each of `requests` and, after it, the room of the conflict that it
/// fails with, as the drawing asks it and lowered.py's `_failed` asked it
/// (`room_request`).
fn with_rooms(requests: Vec<lowering::Request>) -> Vec<lowering::LoweringRequest> {
    requests
        .into_iter()
        .flat_map(|request| {
            let result = result_of(&first(request.clone()));
            [
                first(request.clone()),
                crate::room_request(&request, &result),
            ]
        })
        .collect()
}

/// The request of the specimen's own `program` on it, as `build` lowers it.
pub fn built_request(pdk: &str, kind: Kind) -> lowering::Request {
    prepare(pdk, kind).request(&program(kind), None, &[])
}

/// The specimen's `program` with `original`, one of its segments, split at
/// a junction of its own, "<name>.split", its rest "<name>.rest" after the
/// graph's other segments.
pub fn split(graph: &graph::Graph, original: &graph::Segment) -> graph::Graph {
    let joint = format!("{}.split", original.name);
    let mut split = graph.clone();
    split.nodes.push(junction(&joint, &original.layer, false));
    split.segments.retain(|s| s.name != original.name);
    split.segments.push(graph::Segment {
        end: joint.clone(),
        ..original.clone()
    });
    split.segments.push(graph::Segment {
        name: format!("{}.rest", original.name),
        start: joint,
        ..original.clone()
    });
    split
}

/// Each of the specimen's segments, split, with a specimen of its own and
/// the request of the graph so split on it, in the graph's order.
pub fn splits(pdk: &str, kind: Kind) -> Vec<(graph::Segment, Prepared, lowering::Request)> {
    let graph = program(kind);
    graph
        .segments
        .iter()
        .map(|original| {
            let case = prepare(pdk, kind);
            let request = case.request(&split(&graph, original), None, &[]);
            (original.clone(), case, request)
        })
        .collect()
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::UP => Direction::DOWN,
        Direction::DOWN => Direction::UP,
        Direction::LEFT => Direction::RIGHT,
        _ => Direction::LEFT,
    }
}

/// The specimen's `program` with each segment's ends spelled the other way
/// and its direction reversed, and its request on a specimen of its own.
pub fn reversed(pdk: &str, kind: Kind) -> (Prepared, lowering::Request) {
    let mut graph = program(kind);
    for s in &mut graph.segments {
        std::mem::swap(&mut s.start, &mut s.end);
        let direction = s.direction.as_known().expect("a direction");
        s.direction = opposite(direction).into();
    }
    let case = prepare(pdk, kind);
    let request = case.request(&graph, None, &[]);
    (case, request)
}

/// A correspondence of pin a with itself about itself (`native_centre`).
fn centred(transform: graph::correspondence::Transform) -> graph::Correspondence {
    let pair = || graph::Pair {
        first: "a".into(),
        second: "a".into(),
        ..Default::default()
    };
    graph::Correspondence {
        name: "native_centre".into(),
        pairs: vec![pair()],
        about: buffa::MessageField::some(pair()),
        transform: transform.into(),
        ..Default::default()
    }
}

/// The dogleg on gf180mcuD with a's correspondence with itself, mirrored
/// across x and across y; then, the last's graph without its orders: each
/// specimen, its transform (none of the last) and its request.
pub fn mirrored() -> Vec<(
    Prepared,
    Option<graph::correspondence::Transform>,
    lowering::Request,
)> {
    use graph::correspondence::Transform;
    let mut found = Vec::new();
    let mut graph = program(Kind::Dogleg);
    for transform in [Transform::MIRROR_X, Transform::MIRROR_Y] {
        graph = program(Kind::Dogleg);
        graph.correspondences = vec![centred(transform)];
        let case = prepare("gf180mcuD", Kind::Dogleg);
        let request = case.request(&graph, None, &[]);
        found.push((case, Some(transform), request));
    }
    graph.orders.clear();
    let case = prepare("gf180mcuD", Kind::Dogleg);
    let request = case.request(&graph, None, &[]);
    found.push((case, None, request));
    found
}

/// The bend with its junction reaching, which ends one segment; and with a
/// stub from it to a reaching end of its own, which no correspondence
/// pairs.
pub fn reaching() -> [lowering::Request; 2] {
    let graph = program(Kind::Bend);
    let joint = "link.after_rise";
    let mut reaching = graph.clone();
    for node in &mut reaching.nodes {
        if let Some(graph::__buffa::oneof::node::Kind::Junction(j)) = &mut node.kind
            && j.name == joint
        {
            j.reaching = true;
        }
    }
    let first_segment = graph
        .segments
        .iter()
        .find(|s| s.start == joint || s.end == joint)
        .expect("a segment at the joint");
    let mut loose = graph.clone();
    loose.nodes.push(junction("link.end", "m1", true));
    loose.segments.push(segment(
        "stub",
        "m1",
        joint,
        "link.end",
        first_segment.direction.as_known().expect("a direction"),
        0,
        false,
    ));
    let case = prepare("gf180mcuD", Kind::Bend);
    [
        case.request(&reaching, None, &[]),
        case.request(&loose, None, &[]),
    ]
}

/// The dogleg's `program` with its nodes and segments in reverse, and its
/// request on a specimen of its own.
pub fn reordered() -> (Prepared, lowering::Request) {
    let mut graph = program(Kind::Dogleg);
    graph.nodes.reverse();
    graph.segments.reverse();
    let case = prepare("gf180mcuD", Kind::Dogleg);
    let request = case.request(&graph, None, &[]);
    (case, request)
}

/// The bend with its rise turned down, which contradicts its pins.
pub fn bend_conflict() -> lowering::Request {
    let mut graph = program(Kind::Bend);
    graph.segments[0].direction = Direction::DOWN.into();
    prepare("gf180mcuD", Kind::Bend).request(&graph, None, &[])
}

/// The bend with its rise on m3, a change of layer with no via; of the
/// specimen's pins and no objects.
pub fn layer_change() -> lowering::Request {
    let mut graph = program(Kind::Bend);
    graph.segments[0].layer = "m3".into();
    let case = prepare("gf180mcuD", Kind::Bend);
    case.placed.request_of(&graph, case.pins.clone(), None, &[])
}

/// The bend with R1's a on another net, "wrong"; of no objects.
pub fn cross_net() -> lowering::Request {
    let case = prepare("gf180mcuD", Kind::Bend);
    let mut pins = case.pins.clone();
    for pin in &mut pins {
        if pin.name == "R1.a"
            && let Some(shape) = pin.shape.as_option_mut()
        {
            shape.net = "wrong".into();
        }
    }
    case.placed
        .request_of(&program(Kind::Bend), pins, None, &[])
}

/// The dogleg without its order, an obstacle of b0's m1 drawn between R0
/// and R1 in its spine's way: the specimen, and the requests of it alone
/// and with the obstacle an object that an order keeps the spine left of.
pub fn obstacle() -> (Prepared, [lowering::Request; 2]) {
    let mut case = prepare("gf180mcuD", Kind::Dogleg);
    let pin = |name: &str| -> RectMessage {
        case.pins
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.shape.as_option())
            .and_then(|s| s.rect.as_option())
            .cloned()
            .expect("the pin")
    };
    let (a, b) = (pin("R0.a"), pin("R1.a"));
    let (r0, r1) = (case.object("R0"), case.object("R1"));
    let gap = r1.x0 - r0.x1;
    let x = r0.x1 + gap.div_euclid(2);
    let obstacle = RectMessage {
        x0: x,
        y0: a.y1 + gap.div_euclid(2),
        x1: x + gap.div_euclid(4),
        y1: b.y0 - gap.div_euclid(2),
        ..Default::default()
    };
    case.placed.draw("m1", "b0", obstacle.clone());
    let mut graph = program(Kind::Dogleg);
    graph.orders.clear();
    let alone = case.request(&graph, None, &[]);
    let mut objects = case.objects.clone();
    objects.push(placed::Object {
        name: "obstacle".into(),
        rect: buffa::MessageField::some(obstacle),
        ..Default::default()
    });
    graph.orders = vec![left_to_right(&["R0", "link.spine", "obstacle", "R1"])];
    let repaired = case.request(&graph, Some(objects), &[]);
    (case, [alone, repaired])
}

/// The transition on sky130A, each of its objects standing for every
/// layer, for m1 alone, and for diffusion alone: each specimen, the
/// objects' layers and the request.
pub fn on_layers() -> Vec<(Prepared, Vec<&'static str>, lowering::Request)> {
    [vec![], vec!["m1"], vec!["diff"]]
        .into_iter()
        .map(|on| {
            let case = prepare("sky130A", Kind::Transition);
            let objects = case
                .objects
                .iter()
                .map(|o| placed::Object {
                    layers: on.iter().map(|&l| l.into()).collect(),
                    ..o.clone()
                })
                .collect();
            let request = case.request(&program(Kind::Transition), Some(objects), &[]);
            (case, on, request)
        })
        .collect()
}

/// The transition on sky130A, R0 standing for m1 alone and an order of R0
/// and a's lift on m2, where R0 has no shape.
pub fn on_a_layer_of_none() -> lowering::Request {
    let case = prepare("sky130A", Kind::Transition);
    let mut graph = program(Kind::Transition);
    let mut ordered = left_to_right(&["R0", "a_lift"]);
    ordered.layers = vec!["m2".into()];
    graph.orders = vec![ordered];
    let objects = case
        .objects
        .iter()
        .map(|o| {
            if o.name == "R0" {
                placed::Object {
                    layers: vec!["m1".into()],
                    ..o.clone()
                }
            } else {
                o.clone()
            }
        })
        .collect();
    case.request(&graph, Some(objects), &[])
}

/// The bend's pin a alone, with a via from it up from `bottom` to `top`,
/// "lift", and no segments or exports.
fn lift(bottom: &str, top: &str) -> graph::Graph {
    let mut graph = program(Kind::Bend);
    graph.nodes.truncate(1);
    graph.nodes.push(via("lift", bottom, top, Some("a"), None));
    graph.segments.clear();
    graph.exports.clear();
    graph
}

/// The bend's R0.a, its pin's middle.
fn middle_of(case: &Prepared) -> (i64, i64) {
    let r = case
        .pins
        .iter()
        .find(|p| p.name == "R0.a")
        .and_then(|p| p.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .expect("R0.a");
    ((r.x0 + r.x1).div_euclid(2), (r.y0 + r.y1).div_euclid(2))
}

/// The specimen's pins with R0.a's at `at`, on `layer` where given.
fn with_pin(case: &Prepared, at: RectMessage, layer: Option<&str>) -> Vec<placed::Pin> {
    case.pins
        .iter()
        .map(|p| {
            let mut p = p.clone();
            if p.name == "R0.a"
                && let Some(shape) = p.shape.as_option_mut()
            {
                shape.rect = buffa::MessageField::some(at.clone());
                if let Some(layer) = layer {
                    shape.layer = layer.into();
                }
            }
            p
        })
        .collect()
}

fn about(x: i64, y: i64, dx: i64, dy: i64) -> RectMessage {
    RectMessage {
        x0: x - dx,
        y0: y - dy,
        x1: x + dx,
        y1: y + dy,
        ..Default::default()
    }
}

/// A via from R0.a up to m3 on the bend, R0.a's pin a window 0.81 um wide
/// and 0.23 um tall about its own middle, then turned on its side: each
/// window and its request, of no objects.
pub fn landings() -> Vec<(RectMessage, lowering::Request)> {
    [(405, 115), (115, 1000)]
        .into_iter()
        .map(|(dx, dy)| {
            let case = prepare("gf180mcuD", Kind::Bend);
            let (x, y) = middle_of(&case);
            let window = about(x, y, dx, dy);
            let pins = with_pin(&case, window.clone(), None);
            let request = case.placed.request_of(&lift("m1", "m3"), pins, None, &[]);
            (window, request)
        })
        .collect()
}

/// A via from R0.a up to m3 on the bend, R0.a's pin lying across, 2 um
/// wide and 0.3 um tall, then 0.4 um tall: each specimen, pin and request,
/// of no objects.
pub fn along() -> Vec<(Prepared, RectMessage, lowering::Request)> {
    [150, 200]
        .into_iter()
        .map(|dy| {
            let case = prepare("gf180mcuD", Kind::Bend);
            let (x, y) = middle_of(&case);
            let at = about(x, y, 1000, dy);
            let pins = with_pin(&case, at.clone(), None);
            let request = case.placed.request_of(&lift("m1", "m3"), pins, None, &[]);
            (case, at, request)
        })
        .collect()
}

/// A via from R0.a, an m3 pin 0.38 um wide and 0.8 um tall, up to m4 on the
/// bend, stated at two cuts along y: the specimen, the pin, the request.
pub fn each_way() -> (Prepared, RectMessage, lowering::Request) {
    let case = prepare("gf180mcuD", Kind::Bend);
    let (x, y) = middle_of(&case);
    let window = about(x, y, 190, 400);
    let pins = with_pin(&case, window.clone(), Some("m3"));
    let two = Statement {
        kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
            at: vec!["lift".into()],
            along: two_cuts::Axis::Y.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let request = case
        .placed
        .request_of(&lift("m3", "m4"), pins, None, &[two]);
    (case, window, request)
}

/// The transition on gf180mcuD, link's single cuts stated before its rows
/// are placed, the test's subject the pads' area: the specimen and the
/// request of its `program`.
pub fn via_area() -> (Prepared, lowering::Request) {
    let single = Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["link".into()],
                why: Some("the test's subject is the pads' area".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let case = prepare_stated("gf180mcuD", Kind::Transition, vec![single]);
    let request = case.request(&program(Kind::Transition), None, &[]);
    (case, request)
}
