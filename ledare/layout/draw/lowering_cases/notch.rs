//! The requests of notch_test.py and notch_check_test.py (notch_case.py's
//! specimen), and the specimen finished that the check test checked: the
//! notches
//! that one net's pads leave nearer than their layer's space. Two m3 rails
//! either side of an axis, the layer's space apart, each land on one m2 run
//! by a via2 of two cuts one above the other, over the two cuts of a via1
//! at an m1 pin on the axis between them. The via2s' m2 pads, wider than
//! their m3 pads, stand nearer each other than m2's space where the PDK's
//! enclosures make them so (gf180mcuD, 0.18 um, not sky130A), and the m2
//! between them is less tall than they are, so that m2 leaves a notch above
//! it and one below, which the lowering fills and `finish` finds where
//! nothing fills them. The resistor is a row of the rows' own placement,
//! its declaration given as data (`place`), and what the specimen draws
//! stands about its head, as notch_case.py's `build` drew it: the tap's
//! stack to vss's column (segment_cases' `route`, `column`, `ended`), b's
//! pin, the m1 strap and window up from the head, and the rails.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use devices::primitives::{self, Stack};
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_cases::request_testing::{pin, segment, via};
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use procedural_finish::netlist::{Connected, Netlist};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts};

use crate::declared::{declarations, ground, inout, resistors};
use crate::segment_cases::{column, column_pitch, ended, route};
use crate::single_cut_vias::state;
use crate::{Placed, place};

/// The net of the pads, the rails and the pin on the axis.
pub const NET: &str = "n";

/// The id of notch_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.notch_test.NotchTest.",
            $name
        )
    };
}

pub const FILLED: &str = id!("test_the_fill_closes_the_notches_beside_the_run_between");
pub const UNFILLED: &str = id!("test_finish_names_the_notches_that_nothing_fills");

/// The PDKs that the fill's test runs on, in its order, and that
/// notch_check_test.py's recorder recorded its test on, in step 17.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The id of notch_check_test.py's test on `pdk`, as its recorder named it.
pub fn check_id(pdk: &str) -> String {
    format!(
        "ledare.layout.routing.lowering.notch_check_test.{pdk}.NotchCheckTest.\
         test_the_filled_notches_pass_drc_and_lvs"
    )
}

/// The specimen's layout, lowered but not applied: what it drew is the
/// test's to apply as given or without its fills; its request, the
/// program's result of it, vss's column, the rails, left and right, and
/// the m1 window on the axis that the via1 stands in.
pub struct Case {
    pub placed: Placed,
    pub request: lowering::Request,
    pub result: lowering::Result,
    pub column: RectMessage,
    pub rails: [Rect; 2],
    pub window: Rect,
}

fn message(r: Rect) -> RectMessage {
    RectMessage {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn geometric(r: &RectMessage) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

/// The pad on `layer` of a via of two cuts side by side along `along` from
/// `bottom` to `top` about the origin, as the lowering draws one (the
/// case's `pad`).
pub fn pad(placed: &Placed, bottom: &str, top: &str, along: &str, layer: &str) -> Rect {
    let tech = &placed.inputs.tech;
    let regions = primitives::row_regions(tech, bottom, top, 2, along, &Default::default())
        .expect("two cuts' regions");
    let stack = Stack {
        landed: vec![bottom.to_string(), top.to_string()],
        regions,
        ..Default::default()
    };
    primitives::via(tech, bottom, top, 0, 0, NET, &stack)
        .expect("the via")
        .into_iter()
        .find(|s| s.layer == layer)
        .expect("its pad")
        .rect
}

/// The via1 at the pin on the axis, the via2s at the rails, and the m2 run
/// from the left via2 through the via1 to the right one (the case's
/// `graph`).
pub fn routing() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("axis", "axis", NativeArea::OFF),
            pin("west", "west", NativeArea::OFF),
            pin("east", "east", NativeArea::OFF),
            via("lift", "m1", "m2", Some("axis"), None),
            via("left", "m2", "m3", Some("west"), None),
            via("right", "m2", "m3", Some("east"), None),
        ],
        segments: vec![
            segment("run.west", "m2", "left", "lift", Direction::RIGHT, 0, false),
            segment(
                "run.east",
                "m2",
                "lift",
                "right",
                Direction::RIGHT,
                0,
                false,
            ),
        ],
        ..Default::default()
    }
}

/// The specimen above a resistor whose head the pin on the axis reaches,
/// lowered (notch_case.py's `build`, up to its applying).
pub fn lowered(pdk: &str) -> Case {
    let classes = pdk_classes::Pdk::new(lowering_cases::request_testing::descriptor(pdk))
        .expect("the PDK's classes");
    let resistor = classes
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
        .expect("the resistor placed");
    let package = netlist
        .build("facing_pads", &[inout(NET), inout("m"), ground("vss")])
        .expect("the block built");
    let mut placed = place(
        package,
        pdk,
        declarations(vec![resistors("r0", &["R0"])], &[]),
    );
    // The body, the row's tap, to a column of vss left of the resistor, and
    // m's pin.
    let tap = placed.pin_shape("r0.rail");
    let at = geometric(tap.rect.as_option().expect("the tap's rect"));
    let stack = Stack {
        landed: vec![tap.layer.clone()],
        ..Default::default()
    };
    let shapes = primitives::via(
        &placed.inputs.tech,
        &tap.layer,
        "m2",
        at.cx(),
        at.cy(),
        "vss",
        &stack,
    )
    .expect("the tap's via");
    for shape in &shapes {
        placed.draw(&shape.layer, &shape.net, message(shape.rect));
    }
    let landing = shapes.iter().find(|s| s.layer == "m2").expect("an m2 pad");
    let envelope = placed
        .row("r0")
        .envelope
        .into_option()
        .expect("r0's envelope");
    let tech = &placed.inputs.tech;
    let ground_x = tech
        .snap_down(envelope.x0 - 4 * column_pitch(tech, "m3"))
        .expect("on the grid");
    route(&mut placed, landing, ground_x, &mut BTreeSet::new());
    let b = placed.pin_shape("r0.R0.b");
    placed.cell_pin(
        &b.net,
        &b.layer,
        b.rect.clone().into_option().expect("b's rect"),
    );
    // The m1 from the resistor's head up to the window on the axis, which
    // holds the via1's m1 pad, two cuts along x, with its cuts' end
    // enclosure all round, as the lowering asks of a pin's window.
    let head = geometric(
        placed
            .pin_shape("r0.R0.a")
            .rect
            .as_option()
            .expect("a's rect"),
    );
    let tech = &placed.inputs.tech;
    let x = tech.snap_down(head.cx()).expect("on the grid");
    let y = tech.snap_down(head.y1 + 2000).expect("on the grid");
    let cut = tech.cut_between("m1", "m2").expect("via1");
    let cut = tech.pdk().layout.cuts[cut].clone();
    let ends = tech
        .enclosure("m1", &cut.name)
        .expect("via1's enclosure")
        .ends;
    let window = Rect::centered(
        x,
        y,
        2 * cut.size_nm + cut.space_nm + 2 * ends,
        cut.size_nm + 2 * ends,
    )
    .expect("the window");
    let grid = tech.grid();
    let half = -(-tech.width("m1").expect("m1's width")).div_euclid(2 * grid) * grid;
    let strap = Rect::new(x - half, head.y0, x + half, window.y0);
    let wide = pad(&placed, "m2", "m3", "y", "m3").width();
    let tech = &placed.inputs.tech;
    let space = tech.space("m3", None).expect("m3's space");
    let centre = tech
        .snap_up(-(-(wide + space)).div_euclid(2))
        .expect("on the grid");
    placed.draw("m1", NET, message(strap));
    placed.draw("m1", NET, message(window));
    // The rails, as wide as the via2s' m3 pads, two cuts along y, and the
    // space of m3 apart.
    let tall = 2000;
    let rails = [-1, 1].map(|side| {
        let x0 = x + side * centre - wide.div_euclid(2);
        Rect::new(x0, y - tall, x0 + wide, y + tall)
    });
    for rail in &rails {
        placed.draw("m3", NET, message(*rail));
    }
    placed.cell_pin(NET, "m3", message(rails[0]));
    // vss's column, over the height that the rest gives the cell.
    let column = column(&mut placed, "vss", ground_x);
    let given: Vec<(&'static str, Shape)> = vec![
        ("axis", shape("m1", window)),
        ("west", shape("m3", rails[0])),
        ("east", shape("m3", rails[1])),
    ];
    // The via2s' cuts one above the other, as the solve would otherwise
    // choose them.
    state(
        &mut placed,
        vec![Statement {
            kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
                at: vec!["left".into(), "right".into()],
                along: two_cuts::Axis::Y.into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let request = placed.request_of(&routing(), crate::capacitor_edges::given(given), None, &[]);
    let result = result_of(&first(request.clone()));
    Case {
        placed,
        request,
        result,
        column,
        rails,
        window,
    }
}

/// A shape of `NET` on `layer` at `at`, as the case's pins give it.
fn shape(layer: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: NET.into(),
        rect: buffa::MessageField::some(message(at)),
        ..Default::default()
    }
}

/// `case`'s layout with `result` applied, its column ended, finished: the
/// refusal of the checks, where they refuse it.
pub fn finished(case: &mut Case, result: &lowering::Result) -> Result<(), String> {
    case.placed.apply(result);
    ended(&mut case.placed, &case.column);
    case.placed.finish()
}

/// The specimen on `pdk` lowered, what it drew applied and the cell
/// finished, as notch_case.py's `build` finished it for notch_check_test.py:
/// the case, and what the drawing's finish found and wrote of it
/// (`Placed::checked`).
pub fn built(pdk: &str) -> (Case, draw_finishing::Checked) {
    let mut case = lowered(pdk);
    let result = case.result.clone();
    case.placed.apply(&result);
    ended(&mut case.placed, &case.column);
    let checked = case.placed.checked();
    (case, checked)
}

/// notch_check_test.py's case on each PDK by its id, with its request, as
/// its recorder recorded them.
pub fn check_cases() -> Vec<(String, Vec<lowering::LoweringRequest>)> {
    PDKS.iter()
        .map(|pdk| (check_id(pdk), vec![first(lowered(pdk).request)]))
        .collect()
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            FILLED,
            PDKS.iter().map(|pdk| first(lowered(pdk).request)).collect(),
        ),
        (UNFILLED, vec![first(lowered("gf180mcuD").request)]),
    ]
}
