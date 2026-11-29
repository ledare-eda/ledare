// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! segment_cases.py's specimens built in Rust: native resistor terminals,
//! the resistors rows of the rows' own placement, their declarations given
//! as data. R0 in a frame of its own, R1 in a frame to its right and, in
//! the branch, R2 in one to its left, each raised by a row of vss's taps
//! below it, so that each stands one gap beside R0 and one gap above it.
//! Each row's tap, R1's and R2's raising rows' among them, is joined by a
//! via and a wire on m2 to a column of vss on m3 left of them all; and the
//! graphs that join the resistors' a terminals (`program`).

use std::collections::BTreeSet;

use cell_rust_proto::ledare::Rect as RectMessage;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::request_testing::{junction, pin, request_pin, segment, via};
use placed_rust_proto::ledare::rows as placed;
use placement_rust_proto::ledare::rows::Declarations;
use tech::{LeastRows, Tech};

use crate::declared::{frame, frames, resistors, taps};
use crate::{Placed, place};

/// What a specimen is: a bend, a transition to m3 and back, a branch to a
/// third resistor, or a dogleg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bend,
    Transition,
    Branch,
    Dogleg,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Bend => "bend",
            Kind::Transition => "transition",
            Kind::Branch => "branch",
            Kind::Dogleg => "dogleg",
        }
    }

    fn count(self) -> usize {
        if self == Kind::Branch { 3 } else { 2 }
    }
}

/// A specimen as `prepare` gives it: the layout, its pins, the resistors'
/// a terminals by "R<i>.a", its objects, each resistor's row's envelope by
/// "R<i>", and vss's column.
pub struct Prepared {
    pub placed: Placed,
    pub pins: Vec<placed::Pin>,
    pub objects: Vec<placed::Object>,
    pub column: RectMessage,
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

/// `value` up to an even number of the grid's steps.
fn even(value: i64, grid: i64) -> i64 {
    -(-value).div_euclid(2 * grid) * 2 * grid
}

/// The least width of `layer`, or of the pads of vias to it along a
/// column, if wider, taken up to an even number of grid steps
/// (layout.py's `_column_width`).
fn column_width(tech: &Tech, layer: &str) -> i64 {
    let mut wide = tech.width(layer).expect("the layer's width");
    for cut in &tech.pdk().layout.cuts {
        if cut.above == layer || cut.below.iter().any(|b| b == layer) {
            let pad =
                devices::primitives::via_pad(tech, layer, &cut.name, false).expect("the via's pad");
            wide = wide.max(pad.width());
        }
    }
    even(wide, tech.grid())
}

/// The least distance between the centres of columns on `layer` of the
/// default width (`Layout.column_pitch`).
pub fn column_pitch(tech: &Tech, layer: &str) -> i64 {
    let space = tech
        .drawn_space(layer, None, LeastRows::default())
        .expect("the layer's drawn space");
    even(column_width(tech, layer) + space, tech.grid())
}

/// The resistors' rows: R0's in a frame "r0", R1's in a frame "r1" to its
/// right and, where there are three, R2's in a frame "r2" to its left, each
/// of those two above a row of vss's taps ("r1_lift", "r2_lift"), `lift`
/// nm below it; the frames `gap` nm apart, the rails of R0's row and of the
/// raising rows level (segment_cases.py's `_declared`).
fn declared(count: usize, gap: i64, lift: i64) -> Declarations {
    let raised = |row: &str, device: &str| {
        frame(
            row,
            vec![
                resistors(row, &[device]),
                taps(&format!("{row}_lift"), "vss"),
            ],
            &[lift],
        )
    };
    let mut framed = vec![frame("r0", vec![resistors("r0", &["R0"])], &[])];
    framed.push(raised("r1", "R1"));
    if count == 3 {
        framed.insert(0, raised("r2", "R2"));
    }
    let level: &[&str] = if count == 2 {
        &["r0", "r1_lift"]
    } else {
        &["r2_lift", "r0", "r1_lift"]
    };
    let gaps = vec![gap; framed.len() - 1];
    frames(framed, &gaps, level)
}

/// A rectangle's middle, as Python's `Rect.cx` and `Rect.cy` give it.
fn middle(a: i64, b: i64) -> i64 {
    (a + b).div_euclid(2)
}

/// vss's `landing` on m2 joined to its column at `x` on m3, as
/// `Layout.route` drew it, written into the cell as its routing's: a wire on
/// m2 from the landing's centre straight across to x, of m2's least width
/// taken up to an even number of grid steps, and a via of one cut up to m3
/// there, unless one stands there already: `landed` holds the heights at
/// which this column's vias stand (segment_cases.py's `route`).
pub fn route(placed: &mut Placed, landing: &devices::Shape, x: i64, landed: &mut BTreeSet<i64>) {
    let tech = &placed.inputs.tech;
    let grid = tech.grid();
    let at = landing.rect;
    let y = tech.snap_down(middle(at.y0, at.y1)).expect("on the grid");
    let start = tech.snap_down(middle(at.x0, at.x1)).expect("on the grid");
    let mut drawn = Vec::new();
    if !(at.x0 <= x && x <= at.x1) {
        let half = -(-tech.width("m2").expect("m2's width")).div_euclid(2 * grid) * grid;
        drawn.push((
            "m2".to_string(),
            rect(start.min(x) - half, y - half, start.max(x) + half, y + half),
        ));
    }
    let new = landed.insert(y);
    if new {
        let stack = devices::primitives::Stack::default();
        for shape in devices::primitives::via(tech, "m2", "m3", x, y, "vss", &stack)
            .expect("the via up to the column")
        {
            let r = shape.rect;
            drawn.push((shape.layer, rect(r.x0, r.y0, r.x1, r.y1)));
        }
    }
    for (layer, at) in drawn {
        placed.generate(&layer, "vss", at);
    }
}

/// A column of `net` on m3 centred on `x` over the height of what the cell
/// holds so far, and the pin of `net` on it, as `Layout.column` drew one:
/// as wide as the layer's least width, or the pads of vias to it if they
/// are wider, taken up to an even number of grid steps; its rectangle
/// (segment_cases.py's `column`).
pub fn column(placed: &mut Placed, net: &str, x: i64) -> RectMessage {
    let tech = &placed.inputs.tech;
    let wide = column_width(tech, "m3");
    let cell = placed.bbox();
    let at = rect(
        x - wide.div_euclid(2),
        cell.y0,
        x - wide.div_euclid(2) + wide,
        cell.y1,
    );
    placed.generate("m3", net, at.clone());
    placed.cell_pin(net, "m3", at.clone());
    at
}

/// The specimen of `kind` on `pdk`, as segment_cases.py's `prepare` draws
/// it, of no statements: each raised resistor's box a gap above R0's, as
/// R1's a gap right of R0's, by a first placement that measures how far
/// R1's bottom stands from R0's top plus the gap, which the raising row's
/// gap then takes; the b terminals pinned; each row's tap landed on m2 and
/// routed to vss's column; and the column.
pub fn prepare(pdk: &str, kind: Kind) -> Prepared {
    prepare_stated(pdk, kind, Vec::new())
}

/// The specimen as `prepare` draws it, its layout stated `statements`
/// before its rows are placed, as statements of the rows' heads, such as
/// `single_cuts`, are stated before anything but the rows is drawn; the
/// first placement, which measures the gap, of none.
pub fn prepare_stated(
    pdk: &str,
    kind: Kind,
    statements: Vec<statements_rust_proto::ledare::Statement>,
) -> Prepared {
    let count = kind.count();
    let package = lowering_cases::no_rows::segment_block(pdk, kind.name());
    let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the rules");
    let gap = 4 * column_pitch(&tech, "m3");
    let trial = place(package.clone(), pdk, declared(count, gap, gap));
    let envelope = |placed: &Placed, row: &str| -> RectMessage {
        placed
            .row(row)
            .envelope
            .into_option()
            .unwrap_or_else(|| panic!("{row}'s envelope"))
    };
    let (r0, r1) = (envelope(&trial, "r0"), envelope(&trial, "r1"));
    let mut placed = crate::place_stated(
        package,
        pdk,
        declared(count, gap, gap + r0.y1 + gap - r1.y0),
        statements_rust_proto::ledare::Statements {
            statements,
            ..Default::default()
        },
    );
    let names: Vec<String> = (0..count).map(|i| format!("R{i}")).collect();
    let row_of = |name: &str| format!("r{}", &name[1..]);
    let ground_x = names
        .iter()
        .map(|name| envelope(&placed, &row_of(name)).x0)
        .min()
        .expect("a resistor")
        - gap;
    for name in &names {
        let b = placed.pin_shape(&format!("{}.{name}.b", row_of(name)));
        let at = b.rect.clone().into_option().expect("b's rect");
        placed.cell_pin(&b.net, &b.layer, at);
    }
    let mut landed = BTreeSet::new();
    for row in placed.rows_placed() {
        let Some(rail) = row.rail.as_option() else {
            continue;
        };
        let tap = rail.shape.as_option().expect("the rail's shape").clone();
        let at = tap.rect.as_option().expect("the rail's rect");
        let stack = devices::primitives::Stack {
            landed: vec![tap.layer.clone()],
            ..Default::default()
        };
        let pads = devices::primitives::via(
            &placed.inputs.tech,
            &tap.layer,
            "m2",
            middle(at.x0, at.x1),
            middle(at.y0, at.y1),
            "vss",
            &stack,
        )
        .expect("the tap's via");
        for shape in &pads {
            let r = shape.rect;
            placed.draw(&shape.layer, &shape.net, rect(r.x0, r.y0, r.x1, r.y1));
        }
        let landing = pads.iter().find(|s| s.layer == "m2").expect("an m2 pad");
        route(&mut placed, landing, ground_x, &mut landed);
    }
    let column = column(&mut placed, "vss", ground_x);
    let pins = names
        .iter()
        .map(|name| placed::Pin {
            name: format!("{name}.a"),
            shape: buffa::MessageField::some(
                placed.pin_shape(&format!("{}.{name}.a", row_of(name))),
            ),
            ..Default::default()
        })
        .collect();
    let objects = names
        .iter()
        .map(|name| placed::Object {
            name: name.clone(),
            rect: buffa::MessageField::some(envelope(&placed, &row_of(name))),
            ..Default::default()
        })
        .collect();
    Prepared {
        placed,
        pins,
        objects,
        column,
    }
}

/// An order of `items` from left to right (as orders.py's `left_to_right` was).
pub fn left_to_right(items: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: Order::LEFT_TO_RIGHT.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        ..Default::default()
    }
}

/// The graph of `kind` that joins R0's a to R1's a, and in the branch R2's
/// too, written by hand, as segment_cases.py's `program` writes it without
/// its sugar: a rise and an across on m1, a dogleg's leave, spine and
/// enter, which an order keeps between R0 and R1, or a transition's lifts
/// to m3 and back; the first segment exported as link.
pub fn program(kind: Kind) -> graph::Graph {
    let off = graph::pin::NativeArea::OFF;
    let mut nodes = vec![pin("a", "R0.a", off), pin("b", "R1.a", off)];
    let (start, end, layer) = if kind == Kind::Transition {
        nodes.push(via("a_lift", "m1", "m3", None, None));
        nodes.push(via("b_lift", "m1", "m3", None, None));
        ("a_lift", "b_lift", "m3")
    } else {
        ("a", "b", "m1")
    };
    let (joints, mut segments) = if kind == Kind::Dogleg {
        (
            vec![
                junction("link.after_leave", layer, false),
                junction("link.after_spine", layer, false),
            ],
            vec![
                segment(
                    "link.leave",
                    layer,
                    start,
                    "link.after_leave",
                    Direction::RIGHT,
                    0,
                    false,
                ),
                segment(
                    "link.spine",
                    layer,
                    "link.after_leave",
                    "link.after_spine",
                    Direction::UP,
                    0,
                    false,
                ),
                segment(
                    "link.enter",
                    layer,
                    "link.after_spine",
                    end,
                    Direction::RIGHT,
                    0,
                    false,
                ),
            ],
        )
    } else {
        (
            vec![junction("link.after_rise", layer, false)],
            vec![
                segment(
                    "link.rise",
                    layer,
                    start,
                    "link.after_rise",
                    Direction::UP,
                    0,
                    false,
                ),
                segment(
                    "link.across",
                    layer,
                    "link.after_rise",
                    end,
                    Direction::RIGHT,
                    0,
                    false,
                ),
            ],
        )
    };
    if kind == Kind::Branch {
        nodes.push(pin("c", "R2.a", off));
        segments.push(segment(
            "branch",
            layer,
            "link.after_rise",
            "c",
            Direction::LEFT,
            0,
            false,
        ));
    }
    let mut orders = if kind == Kind::Dogleg {
        vec![left_to_right(&["R0", "link.spine", "R1"])]
    } else {
        Vec::new()
    };
    if kind == Kind::Transition {
        segments.push(segment(
            "native_a",
            "m1",
            "a",
            "a_lift",
            Direction::RIGHT,
            0,
            false,
        ));
        segments.push(segment(
            "native_b",
            "m1",
            "b_lift",
            "b",
            Direction::RIGHT,
            0,
            false,
        ));
        orders = vec![left_to_right(&["R0", "a_lift", "b_lift", "R1"])];
    }
    nodes.extend(joints);
    let exported = segments[0].name.clone();
    graph::Graph {
        nodes,
        segments,
        orders,
        exports: vec![graph::Export {
            net: "link".into(),
            segment: exported,
            ..Default::default()
        }],
        ..Default::default()
    }
}

impl Prepared {
    /// The first request of `graph` on the specimen, of its pins and
    /// objects, or of `objects` in their place, with `more` stated after
    /// the layout's statements.
    pub fn request(
        &self,
        graph: &graph::Graph,
        objects: Option<Vec<placed::Object>>,
        more: &[statements_rust_proto::ledare::Statement],
    ) -> lowering_rust_proto::ledare::lowering::Request {
        self.placed.request_of(
            graph,
            self.pins.clone(),
            Some(objects.unwrap_or_else(|| self.objects.clone())),
            more,
        )
    }

    /// The object `name` among the specimen's, its rectangle.
    pub fn object(&self, name: &str) -> RectMessage {
        self.objects
            .iter()
            .find(|o| o.name == name)
            .and_then(|o| o.rect.as_option().cloned())
            .unwrap_or_else(|| panic!("the object {name}"))
    }
}

/// The bend's resistors, with two square pads of m1 on link drawn directly,
/// each as wide as one via1's pad either way, at the height of R1's a, far
/// to the left of both, one beyond the other, or, `mirrored`, either side
/// of x = 0 at the same distance: the specimen, with the pads among its
/// pins ("p" and "q"), and a graph that joins R0's a to R1's a on m1
/// through a via up to m2 at its corner ("vj"), which takes two cuts, and a
/// via on each pad ("vp", "vq"), which a second cut's pad fits neither
/// way, on m2 to it, the two paired as mirror images where `mirrored`
/// (segment_cases.py's `three_vias`).
pub fn three_vias(pdk: &str, mirrored: bool) -> (Prepared, graph::Graph) {
    let mut case = prepare(pdk, Kind::Bend);
    let tech = &case.placed.inputs.tech;
    let grid = tech.grid();
    let via1 = &tech.pdk().layout.cuts[tech.cut_between("m1", "m2").expect("via1")];
    let m1 = tech
        .enclosure("m1", &via1.name)
        .expect("m1's enclosure of via1");
    // A pad's enclosure of its cut, as the pin's window holds it, the PDK's
    // figure for a matched device's cuts at least.
    let matched = tech
        .matched_enclosure("m1", &via1.name)
        .and_then(|nm| tech.snap_up(nm))
        .expect("the matched enclosure");
    let across = even(via1.size_nm + 2 * m1.sides.max(m1.ends).max(matched), grid);
    let b = case
        .pins
        .iter()
        .find(|p| p.name == "R1.a")
        .and_then(|p| p.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .expect("R1.a");
    let y = middle(b.y0, b.y1);
    let far = case
        .objects
        .iter()
        .filter_map(|o| o.rect.as_option())
        .map(|r| r.x1)
        .max()
        .expect("the resistors");
    let far = even(far + 4000, grid);
    for (name, x) in [("p", -far), ("q", if mirrored { far } else { -2 * far })] {
        let r = geometry::Rect::centered(x, y, across, across).expect("a pad");
        let shape = case.placed.draw("m1", "link", rect(r.x0, r.y0, r.x1, r.y1));
        case.pins.push(request_pin(name, shape));
    }
    let wires = if mirrored {
        [("p-j", "vp", "vj"), ("j-q", "vj", "vq")]
    } else {
        [("q-p", "vq", "vp"), ("p-j", "vp", "vj")]
    };
    let off = graph::pin::NativeArea::OFF;
    let mut segments = vec![
        segment("link.rise", "m1", "a", "vj", Direction::UP, 0, false),
        segment("link.across", "m1", "vj", "b", Direction::RIGHT, 0, false),
    ];
    segments.extend(
        wires
            .iter()
            .map(|&(name, start, end)| segment(name, "m2", start, end, Direction::RIGHT, 0, false)),
    );
    let pair = |first: &str, second: &str| graph::Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    };
    let correspondences = if mirrored {
        vec![graph::Correspondence {
            name: "pads".into(),
            pairs: vec![pair("vp", "vq")],
            about: buffa::MessageField::some(pair("p", "q")),
            transform: graph::correspondence::Transform::MIRROR_X.into(),
            ..Default::default()
        }]
    } else {
        Vec::new()
    };
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "R0.a", off),
            pin("b", "R1.a", off),
            pin("p", "p", off),
            pin("q", "q", off),
            via("vj", "m1", "m2", None, None),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m1", "m2", Some("q"), None),
        ],
        segments,
        exports: vec![graph::Export {
            net: "link".into(),
            segment: "link.rise".into(),
            ..Default::default()
        }],
        correspondences,
        ..Default::default()
    };
    (case, graph)
}

/// vss's column at `column` on m3, and its pin, moved to the ends of the
/// cell's shapes and pins, where `Layout.column` drew them as `finish`
/// began, after what the lowering drew (segment_cases.py's `ended`): each
/// the one of vss on m3 at `column`, as the Python unpacked them, another
/// count failing the test.
pub fn ended(placed: &mut Placed, column: &RectMessage) {
    let cell = &mut placed.drawing.cell;
    let at = |r: &cell_rust_proto::ledare::Rect| r == column;
    let one = |found: Vec<usize>, what: &str| -> usize {
        let [k] = found[..] else {
            panic!("one {what} of vss on m3 at {column:?}, not {}", found.len());
        };
        k
    };
    let shapes = (0..cell.shapes.len())
        .filter(|&k| {
            let s = &cell.shapes[k];
            s.layer == "m3" && s.net == "vss" && s.rect.as_option().is_some_and(at)
        })
        .collect();
    let shape = cell.shapes.remove(one(shapes, "column"));
    cell.shapes.push(shape);
    let pins = (0..cell.pins.len())
        .filter(|&k| {
            let p = &cell.pins[k];
            p.layer == "m3" && p.net == "vss" && p.rect.as_option().is_some_and(at)
        })
        .collect();
    let pin = cell.pins.remove(one(pins, "column's pin"));
    cell.pins.push(pin);
}

/// A specimen built as segment_cases.py's `build` builds it: its request,
/// what the lowering drew, applied, its column ended, the cell finished.
pub struct Built {
    pub request: lowering_rust_proto::ledare::lowering::Request,
    pub result: lowering_rust_proto::ledare::lowering::Result,
    pub graph: graph::Graph,
    pub placed: Placed,
    pub cell: cell_rust_proto::ledare::Cell,
}

/// The specimen of `kind` on `pdk` built: prepared, its `program` lowered
/// and applied, its column ended and the cell finished.
pub fn build(pdk: &str, kind: Kind) -> Built {
    let case = prepare(pdk, kind);
    let graph = program(kind);
    let request = case.request(&graph, None, &[]);
    let result = lowering_cases::result_of(&lowering_cases::first(request.clone()));
    let Prepared {
        mut placed, column, ..
    } = case;
    placed.apply(&result);
    ended(&mut placed, &column);
    let cell = placed.finished();
    Built {
        request,
        result,
        graph,
        placed,
        cell,
    }
}
