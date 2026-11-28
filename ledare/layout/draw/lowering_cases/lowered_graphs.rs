//! The requests of lowered_graphs_test.py: graphs lowered on
//! segment_cases.py's specimens (rows_cases' `segment_cases`), an author's
//! graphs kept in textproto (routing/testdata/*.txtpb, encoded by their
//! `<name>_graph_binpb` targets, which the variables `GRAPH_<NAME>` name)
//! and the specimens' own programs with spacings: orders on some layers,
//! exports, a reflection's free centre, the cell's edges, and the
//! spacings kept, checked and refused; and a spacing's check by `finish` on
//! a layout of no rows (`_rowless`). Each request is the drawing's own of
//! the specimen's snapshot (`Prepared::request`), or, on the layout of no
//! rows, the cases of no rows' builder (`no_rows::request_on`); a room's
//! request is the drawing's of the failure that asks it (`room_request`).
//! A crate of its own beside rows_cases, whose helpers it uses: a test's
//! library, which no action's program links.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape, shape::Source};
use circuit_rust_proto::ledare::{Package, Port, port};
use declarations_rust_proto::ledare::procedural::DeclaredPort;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::no_rows::{request_on, top};
use lowering_cases::request_testing::{pin, segment, via};
use lowering_cases::{first, result_of, testdata};
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use procedural_finish::netlist::Netlist;
use rows_cases::segment_cases::{
    Kind, Prepared, column_pitch, prepare, prepare_stated, program, three_vias,
};
use rows_cases::{Placed, bare, room_request};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;
use tech::Tech;

/// The processes, in the Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

const TEST: &str = "ledare.layout.routing.lowered_graphs_test.";

/// `a` over `b` taken up to a whole number, as Python's `-(-a // b)`.
fn ceil(a: i64, b: i64) -> i64 {
    -(-a).div_euclid(b)
}

pub fn rect(at: Rect) -> RectMessage {
    RectMessage {
        x0: at.x0,
        y0: at.y0,
        x1: at.x1,
        y1: at.y1,
        ..Default::default()
    }
}

pub fn rect_of(at: &RectMessage) -> Rect {
    Rect::new(at.x0, at.y0, at.x1, at.y1)
}

/// The graph of routing/testdata/<name>.txtpb, as its target encoded it
/// (`_graph`).
pub fn graph(name: &str) -> graph::Graph {
    let bytes = testdata(&format!("GRAPH_{}", name.to_uppercase()));
    graph::Graph::decode_from_slice(&bytes).expect("the graph decodes")
}

pub fn tech(pdk: &str) -> Tech {
    Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the rules")
}

/// The spacing `apart` of the nets `a` from the nets `b`, `times` their
/// layers' least spacing (`Spacing("apart", a, b, times)`).
pub fn apart(a: &[&str], b: &[&str], times: i64) -> graph::Spacing {
    graph::Spacing {
        name: "apart".into(),
        a: a.iter().map(|&n| n.into()).collect(),
        b: b.iter().map(|&n| n.into()).collect(),
        times,
        ..Default::default()
    }
}

/// `graph` with `spacings` in place of its own (`replace(graph, spacings=...)`).
pub fn spaced(mut graph: graph::Graph, spacings: Vec<graph::Spacing>) -> graph::Graph {
    graph.spacings = spacings;
    graph
}

/// A pair of a correspondence's.
pub fn pair(first: &str, second: &str) -> graph::Pair {
    graph::Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    }
}

/// The correspondence `name` of `pairs` about `about`, by `transform`.
pub fn correspondence(
    name: &str,
    pairs: &[(&str, &str)],
    about: (&str, &str),
    transform: graph::correspondence::Transform,
) -> graph::Correspondence {
    graph::Correspondence {
        name: name.into(),
        pairs: pairs.iter().map(|&(a, b)| pair(a, b)).collect(),
        about: MessageField::some(pair(about.0, about.1)),
        transform: transform.into(),
        ..Default::default()
    }
}

/// The first request of `graph` on the specimen `case`, of its pins and
/// objects.
pub fn request(case: &Prepared, graph: &graph::Graph) -> lowering::Request {
    case.request(graph, None, &[])
}

/// The specimen's pin `name`'s shape.
pub fn pin_shape(case: &Prepared, name: &str) -> Shape {
    case.pins
        .iter()
        .find(|p| p.name == name)
        .and_then(|p| p.shape.as_option().cloned())
        .unwrap_or_else(|| panic!("the pin {name}"))
}

/// `case` with `name`'s pin given `shape` in its place, or after the rest
/// where it had none, as the Python's dict of them was given a key.
pub fn with_pin(case: &mut Prepared, name: &str, shape: Shape) {
    let given = placed::Pin {
        name: name.into(),
        shape: MessageField::some(shape),
        ..Default::default()
    };
    match case.pins.iter_mut().find(|p| p.name == name) {
        Some(pin) => *pin = given,
        None => case.pins.push(given),
    }
}

/// A shape of `net`'s `layer` at `at`, of no source, as a test gives a pin
/// (`Shape(layer, rect, net)`).
pub fn shape(layer: &str, net: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(rect(at)),
        ..Default::default()
    }
}

/// The bend with R0's head of m1 grown by 1 um each way, drawn, and its pin
/// in place of the head's (test_an_order_on_cuts_separates_the_cuts).
pub fn cuts_order() -> (Prepared, lowering::Request) {
    let mut case = prepare("gf180mcuD", Kind::Bend);
    let head = pin_shape(&case, "R0.a");
    let grown = rect_of(head.rect.as_option().expect("a rect"))
        .grown(1000, 1000)
        .expect("grown");
    let pad = case.placed.draw("m1", &head.net, rect(grown));
    with_pin(&mut case, "R0.a", pad);
    let request = request(&case, &graph("cuts_order"));
    (case, request)
}

/// segment_cases.py's `three_vias`, mirrored, of which the test reads only
/// the specimen (rows_cases' `segment_cases::three_vias`): the bend with
/// two square pads of m1 on link either side of x = 0, among its pins as p
/// and q.
pub fn mirrored_pads() -> Prepared {
    three_vias("gf180mcuD", true).0
}

/// A port of the block of no devices, inout, that nothing connects
/// (`inout(name, no_connect=True)`).
fn unconnected(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SIGNAL.into(),
            ..Default::default()
        }),
        no_connect: true,
        ..Default::default()
    }
}

/// The layout of no rows of `_rowless`, its pins and objects, and its
/// request of the transition's graph with `spacings`.
pub struct Rowless {
    pub placed: Placed,
    pub package: Package,
    pub request: lowering::Request,
}

/// On gf180mcuD, link's two heads, m1 drawn where the transition had R0's
/// and R1's a, those resistors' boxes as objects, and vss's m3 column from
/// the specimen's bottom to its top, where the specimen's stood, four of
/// m3's column pitches left of R0, on a layout of a block of no devices and
/// no rows (`_rowless`); the transition's graph with `spacings` lowered on
/// it.
pub fn rowless(spacings: Vec<graph::Spacing>) -> Rowless {
    let pdk = "gf180mcuD";
    let package = Netlist::default()
        .build("rowless", &[unconnected("link"), unconnected("vss")])
        .expect("the block built");
    let mut placed = bare(package.clone(), pdk);
    let pins = [
        ("R0.a", Rect::new(655, 8145, 1465, 8375)),
        ("R1.a", Rect::new(5135, 19345, 5945, 19575)),
    ];
    let given: Vec<placed::Pin> = pins
        .iter()
        .map(|&(name, at)| placed::Pin {
            name: name.into(),
            shape: MessageField::some(shape("m1", "link", at)),
            ..Default::default()
        })
        .collect();
    for &(_, at) in &pins {
        placed.draw("m1", "link", rect(at));
    }
    // Four of m3's column pitches left of R0 (`-4 * layout.column_pitch`).
    let tech = &placed.inputs.tech;
    let x = -4 * column_pitch(tech, "m3");
    let half = ceil(tech.width("m3").expect("m3's width"), 2 * tech.grid()) * tech.grid();
    placed.draw("m3", "vss", rect(Rect::new(x - half, 0, x + half, 20040)));
    let objects = [
        ("R0", Rect::new(0, 0, 2120, 8840)),
        ("R1", Rect::new(4480, 11200, 6600, 20040)),
    ]
    .map(|(name, at)| placed::Object {
        name: name.into(),
        rect: MessageField::some(rect(at)),
        ..Default::default()
    });
    let request = request_on(
        pdk,
        top(package.clone()),
        Vec::new(),
        placed.drawing.cell.shapes.clone(),
        spaced(program(Kind::Transition), spacings),
        given,
        Some(objects.to_vec()),
    );
    Rowless {
        placed,
        package,
        request,
    }
}

/// A shape drawn into `placed`'s cell of no source (`layout.cell.add(layer,
/// rect, net)`).
pub fn add(placed: &mut Placed, layer: &str, net: &str, at: Rect) {
    placed.drawing.cell.shapes.push(Shape {
        source: Source::UNKNOWN.into(),
        ..shape(layer, net, at)
    });
}

/// The transition's program with a second net, b0, lifted to m3 from R0's
/// other terminal (test_the_completion_keeps_routed_nets_apart_that_no_order_relates).
pub fn with_b0() -> graph::Graph {
    let mut graph = program(Kind::Transition);
    graph
        .nodes
        .push(pin("c", "R0.b", graph::pin::NativeArea::OFF));
    graph.nodes.push(via("c_lift", "m1", "m3", None, None));
    graph.segments.push(segment(
        "native_c",
        "m1",
        "c",
        "c_lift",
        graph::segment::Direction::RIGHT,
        0,
        false,
    ));
    graph
}

/// link and b0 kept at single cuts, for one cut's room, the nets sorted
/// as `single_cuts` sorts them.
pub fn single_cuts() -> Statement {
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["b0".into(), "link".into()],
                why: Some("one cut".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// The transition prepared, single cuts stated where `single`, R0's b
/// among its pins, and the request of `with_b0` with link `times` its
/// layers' least spacing from b0 where given
/// (test_the_completion_keeps_routed_nets_apart_that_no_order_relates's
/// `lowered`).
pub fn completion(times: Option<i64>, single: bool) -> (Prepared, lowering::Request) {
    let stated = if single {
        vec![single_cuts()]
    } else {
        Vec::new()
    };
    let mut case = prepare_stated("gf180mcuD", Kind::Transition, stated);
    let b0 = case
        .placed
        .drawing
        .cell
        .pins
        .iter()
        .find(|p| p.net == "b0")
        .expect("b0's pin")
        .clone();
    let at = rect_of(b0.rect.as_option().expect("a rect"));
    with_pin(&mut case, "R0.b", shape(&b0.layer, &b0.net, at));
    let spacings = times
        .map(|t| vec![apart(&["link"], &["b0"], t)])
        .unwrap_or_default();
    let request = request(&case, &spaced(with_b0(), spacings));
    (case, request)
}

/// The spacings that test_the_lowering_refuses_a_spacing_that_keeps_nothing_apart
/// states, with the specimen of each.
pub fn refused_spacings() -> Vec<(Kind, Vec<graph::Spacing>)> {
    vec![
        (Kind::Bend, vec![apart(&["link"], &["vss"], 2)]),
        (
            Kind::Transition,
            vec![apart(&["link"], &["vss"], 2), apart(&["link"], &["vss"], 3)],
        ),
        (Kind::Transition, vec![apart(&["link"], &["link"], 2)]),
        (
            Kind::Transition,
            vec![apart(&["link", "lnik"], &["vss"], 2)],
        ),
    ]
}

/// `kind`'s program with `spacings`, on a fresh specimen on gf180mcuD.
pub fn spacing_request(kind: Kind, spacings: Vec<graph::Spacing>) -> lowering::Request {
    let case = prepare("gf180mcuD", kind);
    request(&case, &spaced(program(kind), spacings))
}

/// The bend's graph to the edges, reflected about R0's a and R1's a by a
/// half turn where `reflected`.
pub fn to_the_edges(reflected: bool) -> graph::Graph {
    let mut graph = graph("to_the_edges");
    if reflected {
        graph.correspondences = vec![correspondence(
            "ends",
            &[("up", "down")],
            ("a", "b"),
            graph::correspondence::Transform::HALF_TURN,
        )];
    }
    graph
}

/// The two wrong counterparts of test_a_boundarys_counterpart_is_a_boundary_on_the_mirrored_side,
/// each with its pair and transform's name.
pub fn counterparts() -> Vec<((&'static str, &'static str), &'static str, graph::Graph)> {
    use graph::correspondence::Transform;
    [
        (("up", "lift"), "half_turn", Transform::HALF_TURN),
        (("up", "down"), "mirror_x", Transform::MIRROR_X),
    ]
    .into_iter()
    .map(|(pair, word, transform)| {
        let mut graph = graph("to_the_edges");
        graph.correspondences = vec![correspondence("bad", &[pair], ("a", "b"), transform)];
        (pair, word, graph)
    })
    .collect()
}

/// `graph` with each order's layers `layers`.
pub fn on_layers(mut graph: graph::Graph, layers: &[&str]) -> graph::Graph {
    for order in &mut graph.orders {
        order.layers = layers.iter().map(|&l| l.into()).collect();
    }
    graph
}

/// Each case here by its Python test's id, with its requests in their
/// order. Where a test lowered a request to build the next, or a room's
/// request, it runs the lowering's program.
pub fn cases() -> Vec<(String, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| -> Vec<lowering::LoweringRequest> {
        requests.into_iter().map(first).collect()
    };
    let id = |class: &str, test: &str| format!("{TEST}{class}.{test}");
    let mut all = Vec::new();
    all.push((
        id(
            "OrdersTest",
            "test_an_authors_dogleg_draws_the_explicit_graphs_cell_on_both_pdks",
        ),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    let case = prepare(pdk, Kind::Dogleg);
                    [
                        request(&case, &graph("dogleg")),
                        request(&case, &program(Kind::Dogleg)),
                    ]
                })
                .collect(),
        ),
    ));
    let dogleg = || prepare("gf180mcuD", Kind::Dogleg);
    all.push((
        id("OrdersTest", "test_an_order_may_separate_only_some_layers"),
        firsts(vec![
            request(&dogleg(), &graph("dogleg_on_m1")),
            request(&dogleg(), &program(Kind::Dogleg)),
            request(&dogleg(), &on_layers(graph("dogleg_on_m1"), &["m3"])),
        ]),
    ));
    all.push((
        id("OrdersTest", "test_an_order_on_cuts_separates_the_cuts"),
        firsts(vec![cuts_order().1]),
    ));
    let transition = program(Kind::Transition);
    all.push((
        id(
            "SpacingsTest",
            "test_the_lowering_keeps_a_spacing_or_says_what_it_lacks",
        ),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    let transition = transition.clone();
                    [2, 6, 40].map(move |times| {
                        let case = prepare(pdk, Kind::Transition);
                        request(
                            &case,
                            &spaced(transition.clone(), vec![apart(&["link"], &["vss"], times)]),
                        )
                    })
                })
                .collect(),
        ),
    ));
    all.push((
        id(
            "SpacingsTest",
            "test_finish_checks_a_lowered_spacing_without_native_rows",
        ),
        firsts(vec![rowless(vec![apart(&["link"], &["vss"], 2)]).request]),
    ));
    all.push((
        id(
            "SpacingsTest",
            "test_the_completion_keeps_routed_nets_apart_that_no_order_relates",
        ),
        firsts(vec![
            completion(None, false).1,
            completion(Some(40), false).1,
            completion(Some(40), true).1,
        ]),
    ));
    all.push((
        id(
            "SpacingsTest",
            "test_the_lowering_refuses_a_spacing_that_keeps_nothing_apart",
        ),
        firsts(
            refused_spacings()
                .into_iter()
                .map(|(kind, spacings)| spacing_request(kind, spacings))
                .collect(),
        ),
    ));
    all.push((
        id(
            "ExportsTest",
            "test_exported_terminal_is_the_pin_and_needs_no_wire_of_its_own",
        ),
        firsts(
            PDKS.iter()
                .map(|&pdk| request(&prepare(pdk, Kind::Dogleg), &graph("exported_terminal")))
                .collect(),
        ),
    ));
    all.push((
        id(
            "ExportsTest",
            "test_exported_terminal_must_carry_the_port_net",
        ),
        firsts(vec![request(&dogleg(), &graph("wrong_port"))]),
    ));
    all.push((
        id(
            "ExportsTest",
            "test_unexported_terminal_without_a_wire_is_rejected",
        ),
        firsts(vec![request(&dogleg(), &graph("unexported_terminal"))]),
    ));
    let about_ends = request(&mirrored_pads(), &graph("mirrored_pads_about_ends"));
    let failed = result_of(&first(about_ends.clone()));
    all.push((
        id(
            "FreeCentreTest",
            "test_a_reflection_may_free_an_axis_that_it_reflects",
        ),
        vec![
            first(request(&mirrored_pads(), &graph("mirrored_pads"))),
            first(request(&mirrored_pads(), &graph("mirrored_pads_free_x"))),
            first(about_ends.clone()),
            room_request(&about_ends, &failed),
        ],
    ));
    all.push((
        id(
            "BoundaryTest",
            "test_a_boundary_ends_its_wire_at_the_cells_edge",
        ),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    [false, true].map(|reflected| {
                        request(&prepare(pdk, Kind::Bend), &to_the_edges(reflected))
                    })
                })
                .collect(),
        ),
    ));
    let bend = || prepare("gf180mcuD", Kind::Bend);
    all.push((
        id(
            "BoundaryTest",
            "test_a_boundary_ends_one_wire_that_runs_to_its_side",
        ),
        firsts(
            ["edge_run_away", "edge_two_segments"]
                .map(|name| request(&bend(), &graph(name)))
                .to_vec(),
        ),
    ));
    all.push((
        id(
            "BoundaryTest",
            "test_a_boundary_reaches_past_the_rest_of_the_routing",
        ),
        firsts(
            PDKS.iter()
                .map(|&pdk| request(&prepare(pdk, Kind::Bend), &graph("edge_past_routing")))
                .collect(),
        ),
    ));
    all.push((
        id(
            "BoundaryTest",
            "test_a_boundarys_counterpart_is_a_boundary_on_the_mirrored_side",
        ),
        firsts(
            counterparts()
                .into_iter()
                .map(|(_, _, graph)| request(&bend(), &graph))
                .collect(),
        ),
    ));
    all.push((
        id(
            "BoundaryTest",
            "test_a_wire_to_the_bottom_or_left_edge_may_bend_or_change_layer",
        ),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    ["edge_bends", "edge_via"]
                        .map(|name| request(&prepare(pdk, Kind::Bend), &graph(name)))
                })
                .collect(),
        ),
    ));
    all
}
