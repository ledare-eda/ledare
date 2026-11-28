//! The requests of the Python's tests that drew a layout of no rows, its
//! shapes drawn before the routing by hand, and lowered a graph on it
//! (`apply_lowering`): a via beside an array of cuts drawn before
//! (arrays_before_test.py); a fill beside a piece of the net's own metal
//! (own_net_test.py); a piece of another net's that no object holds
//! (completion_test.py's `UnheldTest`); and pins alone on segment_cases.py's
//! bend's block, its vias stated at one cut or two (site_bounds_test.py's
//! `SolvedBoundsTest` and `ManyMembersTest`). Each request is lowered.py's `request_of` of the
//! layout's snapshot: its circuit as `Netlist.build` names and orders it
//! (the schematic scripts' host's `Netlist`, of the PDK's classes), its
//! statements, every shape drawn so far and their extent, the graph, and
//! the pins and objects that the test gave, the lowering free to widen and
//! its completion the IR's rule.

use std::collections::BTreeMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect, RelaxationStatement, Shape, shape::Source};
use circuit_rust_proto::ledare::{Module, Package, Port, port};
use declarations_rust_proto::ledare::procedural::DeclaredPort;
use graph_rust_proto::ledare::routing as graph;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use procedural_finish::netlist::{Connected, Netlist};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts};
use tech::{LeastRows, Tech};

use crate::first;
use crate::request_testing::{descriptor, junction, object, pin, rect, request_pin, segment, via};

const ARRAYS_BEFORE: &str = "ledare.layout.routing.lowering.arrays_before_test.LoweringTest.\
                             test_a_via_ordered_beside_an_array_drawn_before_keeps_its_space";
const OWN_NET: &str = "ledare.layout.routing.lowering.own_net_test.ProofTest.\
                       test_a_fill_beside_the_piece_carries_its_joints_no_further";
const UNHELD: &str = "ledare.layout.routing.lowering.completion_test.UnheldTest.\
                      test_no_order_keeps_apart_a_shape_that_no_object_holds";
const JUNCTION_EDGE: &str = "ledare.layout.routing.lowering.site_bounds_test.SolvedBoundsTest.\
                             test_the_junctions_pads_set_the_edge";
const LEAST_AREA: &str = "ledare.layout.routing.lowering.site_bounds_test.SolvedBoundsTest.\
                          test_minimum_area_sets_the_run_between_two_choices";
const MANY_MEMBERS: &str = "ledare.layout.routing.lowering.site_bounds_test.ManyMembersTest.\
                            test_a_whole_group_stated_at_one_cut_grows_the_model_in_proportion";

/// Each case here by its Python test's id, with its requests in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (ARRAYS_BEFORE, vec![first(arrays_before().request)]),
        (OWN_NET, vec![first(own_net().request)]),
        (UNHELD, vec![first(unheld().request)]),
        (
            JUNCTION_EDGE,
            junction_edges()
                .into_iter()
                .map(|(r, _)| first(r))
                .collect(),
        ),
        (LEAST_AREA, vec![first(least_area())]),
        (
            MANY_MEMBERS,
            COLLECTORS
                .into_iter()
                .map(|n| first(collected(n).request))
                .collect(),
        ),
    ]
}

/// The net that both cases draw.
pub const NET: &str = "n";

pub(crate) fn declared(name: &str, role: port::Role) -> DeclaredPort {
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

/// The first request of `graph` on a layout of the block `module` on
/// gf180mcuD, its statements `stated` and its shapes `shapes`, at `pins`
/// and, where given, `objects` (`request_on`).
fn request_of(
    module: Module,
    stated: Vec<Statement>,
    shapes: Vec<Shape>,
    graph: graph::Graph,
    pins: Vec<placed::Pin>,
    objects: Option<Vec<placed::Object>>,
) -> lowering::Request {
    request_on("gf180mcuD", module, stated, shapes, graph, pins, objects)
}

/// The first request of `graph` on a layout of no rows of the block
/// `module` on `pdk`, its statements `stated` and its shapes `shapes`, at
/// `pins` and, where given, `objects` (lowered.py's `request_of` writes
/// none where a test gives none, and an empty message of an empty dict),
/// as lowered.py's `request_of` built it of the snapshot of the layouts
/// here: their extent their shapes', none where nothing is drawn. Of a
/// layout that states no edge, pin or abutment, and lets the lowering
/// widen, as each case here and native_access_cases' does; the parity
/// gates hold what it builds to the Python's requests.
pub fn request_on(
    pdk: &str,
    module: Module,
    stated: Vec<Statement>,
    shapes: Vec<Shape>,
    graph: graph::Graph,
    pins: Vec<placed::Pin>,
    objects: Option<Vec<placed::Object>>,
) -> lowering::Request {
    let extent = (!shapes.is_empty()).then(|| extent(&shapes));
    lowering::Request {
        rules: MessageField::some(descriptor(pdk)),
        circuit: MessageField::some(lowering::Circuit {
            name: module.name.clone(),
            module: MessageField::some(module),
            ..Default::default()
        }),
        stated,
        placed: MessageField::some(lowering::Placed {
            shapes,
            extent: extent.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        }),
        graph: MessageField::some(graph),
        pins,
        objects: objects.map_or_else(MessageField::none, |objects| {
            MessageField::some(lowering::Objects {
                objects,
                ..Default::default()
            })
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
            Some(vec![arr]),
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
            Some(vec![object("floor", floor)]),
        ),
        gap,
        space,
        width,
    }
}

/// The block of segment_cases.py's specimen of `kind` on `pdk`, as its
/// `prepare` builds it: poly_high resistors 6 um long, R0, R1 and, in the
/// branch, R2, each from link to its b<i>, its body on vss; the ports link
/// and each b<i> signals and vss ground; as `Netlist.build` gives it.
pub fn segment_block(pdk: &str, kind: &str) -> Package {
    let classes = pdk_classes::Pdk::new(descriptor(pdk)).expect("the PDK's classes");
    let count = if kind == "branch" { 3 } else { 2 };
    let mut netlist = Netlist::default();
    for i in 0..count {
        let resistor = classes
            .resistor_class("poly_high")
            .and_then(|class| class.resistor(6000, None, 1))
            .expect("a poly_high resistor");
        let pins: BTreeMap<String, Connected> = [
            ("a", "link".to_string()),
            ("b", format!("b{i}")),
            ("body", "vss".to_string()),
        ]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net)))
        .collect();
        netlist
            .place_device(&format!("R{i}"), resistor, &pins)
            .expect("the resistor placed");
    }
    let mut ports = vec![
        declared("link", port::Role::SIGNAL),
        declared("vss", port::Role::GROUND),
    ];
    ports.extend((0..count).map(|i| declared(&format!("b{i}"), port::Role::SIGNAL)));
    netlist
        .build(&format!("segment_{kind}"), &ports)
        .expect("the block built")
}

/// The top module of `package`.
pub fn top(package: Package) -> Module {
    package
        .modules
        .into_iter()
        .find(|module| module.name == package.top)
        .expect("its top module")
}

/// A pin's shape of link on m1 at `at`, drawn before the routing as the
/// block's own; and the pin `name` of it.
fn link_pin(name: &str, at: Rect) -> (Shape, placed::Pin) {
    let drawn = Shape {
        layer: "m1".into(),
        net: "link".into(),
        rect: MessageField::some(at.clone()),
        source: Source::BLOCK.into(),
        ..Default::default()
    };
    let pin = request_pin(name, crate::request_testing::shape("m1", "link", at));
    (drawn, pin)
}

/// link stated at one cut at `at`, the test's subject (`single_cuts`),
/// its vias in their order, as the statement sorts them.
fn single_cuts(at: &[&str]) -> Statement {
    let mut at: Vec<String> = at.iter().map(|&a| a.into()).collect();
    at.sort();
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["link".into()],
                why: Some("the test's subject".into()),
                at,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// completion_test.py's `UnheldTest` case without rows and what its test
/// reads: the request, and m1's drawn space, which the lacking pair's gap
/// is.
pub struct Unheld {
    pub request: lowering::Request,
    pub drawn_space: i64,
}

/// w rising on m1 from pin a to pin c, n's, a grid step under m1's space
/// beside a piece of m's m1 drawn before the routing, which no object
/// holds, the objects given empty.
pub fn unheld() -> Unheld {
    let tech = tech();
    let width = tech.width("m1").expect("m1's width");
    let near = width + tech.space("m1", None).expect("m1's space") - tech.grid();
    let piece = Shape {
        layer: "m1".into(),
        net: "m".into(),
        rect: MessageField::some(rect(near, 0, near + 1000, 3000)),
        source: Source::BLOCK.into(),
        ..Default::default()
    };
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", graph::pin::NativeArea::OFF),
            pin("c", "c", graph::pin::NativeArea::OFF),
        ],
        segments: vec![segment(
            "w",
            "m1",
            "a",
            "c",
            graph::segment::Direction::UP,
            0,
            false,
        )],
        ..Default::default()
    };
    let pins = vec![
        request_pin("a", pin_shape("m1", rect(0, 0, width, width))),
        request_pin("c", pin_shape("m1", rect(0, 3000 - width, width, 3000))),
    ];
    Unheld {
        request: request_of(
            resistor_block("unheld"),
            Vec::new(),
            vec![piece],
            graph,
            pins,
            Some(Vec::new()),
        ),
        drawn_space: tech
            .drawn_space("m1", None, LeastRows::default())
            .expect("m1's drawn space"),
    }
}

/// The pins of site_bounds_test.py's `SolvedBoundsTest`, link's m1, drawn
/// before the routing on the bend's block on gf180mcuD, and `graph` lowered
/// on them alone, with `statement` (its `drawn_alone`).
fn drawn_alone(
    pins: &[(&str, Rect)],
    graph: graph::Graph,
    statement: Statement,
) -> lowering::Request {
    let (shapes, pins): (Vec<Shape>, Vec<placed::Pin>) = pins
        .iter()
        .map(|(name, at)| link_pin(name, at.clone()))
        .unzip();
    request_of(
        top(segment_block("gf180mcuD", "bend")),
        vec![statement],
        shapes,
        graph,
        pins,
        None,
    )
}

/// An m1-m2 via and an m2-m3 via at one m2 junction j above pin a, whose
/// m3 runs back to the left edge, and pin b's m1 to the right edge below,
/// which the junction's pads reach past; each request with the reach that
/// its statement gives: both vias at two cuts along y, 250 nm; at one cut,
/// 260 nm.
pub fn junction_edges() -> Vec<(lowering::Request, i64)> {
    use graph::boundary::Side;
    use graph::segment::Direction;
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", graph::pin::NativeArea::OFF),
            pin("b", "b", graph::pin::NativeArea::OFF),
            junction("j", "m2", false),
            via("v1", "m1", "m2", Some("j"), None),
            via("v2", "m2", "m3", Some("j"), None),
            crate::request_testing::boundary("w", "m3", Side::LEFT),
            crate::request_testing::boundary("e", "m1", Side::RIGHT),
        ],
        segments: vec![
            segment("rise", "m1", "a", "v1", Direction::UP, 0, false),
            segment("back", "m3", "v2", "w", Direction::LEFT, 0, false),
            segment("out", "m1", "b", "e", Direction::RIGHT, 0, false),
        ],
        exports: vec![export("link", "rise")],
        ..Default::default()
    };
    let pins = [
        ("a", rect(-120, 0, 120, 2000)),
        ("b", rect(-4000, -3000, -3000, -2760)),
    ];
    let two = Statement {
        kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
            at: vec!["v1".into(), "v2".into()],
            along: two_cuts::Axis::Y.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    vec![
        (drawn_alone(&pins, graph.clone(), two), 250),
        (drawn_alone(&pins, graph, single_cuts(&["v1", "v2"])), 260),
    ]
}

fn export(net: &str, segment: &str) -> graph::Export {
    graph::Export {
        net: net.into(),
        segment: segment.into(),
        ..Default::default()
    }
}

/// A run on m2 from a via on pin p to a via whose x is free, both stated
/// at one cut, which minimum area sets.
pub fn least_area() -> lowering::Request {
    let graph = graph::Graph {
        nodes: vec![
            pin("p", "p", graph::pin::NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m2", "m3", None, None),
        ],
        segments: vec![segment(
            "run",
            "m2",
            "vp",
            "vq",
            graph::segment::Direction::RIGHT,
            0,
            false,
        )],
        exports: vec![export("link", "run")],
        ..Default::default()
    };
    drawn_alone(
        &[("p", rect(-400, 0, 400, 2000))],
        graph,
        single_cuts(&["vp", "vq"]),
    )
}

/// The collectors' sizes, in the test's order.
pub const COLLECTORS: [usize; 3] = [3, 6, 12];

/// site_bounds_test.py's `ManyMembersTest` case of `n` contacts and what
/// its test reads: the request, and its vias, each stated at one cut.
pub struct Collected {
    pub request: lowering::Request,
    pub vias: Vec<String>,
}

/// A collector of `n` contacts on one m2 track, each pin as wide as its
/// escape's m1, 2 um apart (testdata/collector<n>.txtpb, as the variable
/// COLLECTOR<n> names it), the whole group stated at one cut.
pub fn collected(n: usize) -> Collected {
    use buffa::Message;
    let tech = tech();
    let grid = tech.grid();
    let half = (tech.width("m1").expect("m1's width") + 2 * grid - 1).div_euclid(2 * grid) * grid;
    let graph = graph::Graph::decode_from_slice(&crate::testdata(&format!("COLLECTOR{n}")))
        .expect("the collector's graph");
    let at: Vec<(String, Rect)> = (0..n)
        .map(|i| {
            let x = 2000 * i64::try_from(i).expect("a few");
            (format!("p{i}"), rect(x - half, 0, x + half, 2000))
        })
        .collect();
    let pins: Vec<(&str, Rect)> = at
        .iter()
        .map(|(name, r)| (name.as_str(), r.clone()))
        .collect();
    let vias: Vec<String> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Some(graph::__buffa::oneof::node::Kind::Via(via)) if via.name.contains(".via") => {
                Some(via.name.clone())
            }
            _ => None,
        })
        .collect();
    let named: Vec<&str> = vias.iter().map(String::as_str).collect();
    Collected {
        request: drawn_alone(&pins, graph.clone(), single_cuts(&named)),
        vias,
    }
}
