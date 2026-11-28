//! The requests of plate_reach_test.py, which lowered a layout of no rows
//! (plate_reach_case.py's `build`): two units of one MIM capacitor, each
//! bottom plate left downwards on its own metal and the two joined on the
//! metal above, from the plate itself or from the foot of a leg of the
//! plate's metal drawn before the routing, by a stub as wide as a via's pad
//! down to a via up, the vias joined by a track; each unit and its leg an
//! object that keeps other metal of the bottom plate's layer the
//! capacitor's space, where the case holds them.
//!
//! The units are the cell of a block of their own, X, which the case's
//! layout places, each the device library's drawing of a unit
//! (`passives::capacitor_unit`, the production drawing), written into that
//! cell where the case puts them, and the request holds the cell's shapes
//! flattened after the legs, which the case writes into its own; the
//! blocks are built as `Netlist.build` builds them (`Netlist::build`,
//! `place_instance`), their names hashed alike. Each request is built of
//! those inputs as the drawing builds one of a layout of no rows
//! (`no_rows::request_on`).

use std::collections::BTreeMap;

use buffa::MessageField;
use cell_rust_proto::ledare::{Shape, shape::Source};
use circuit_rust_proto::ledare::{Package, port};
use devices::passives;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use procedural_finish::netlist::{Connected, Netlist};
use statements_rust_proto::ledare::Statement;
use tech::Tech;

use crate::no_rows::{declared, request_on, top};
use crate::request_testing::{descriptor, pin, rect, request_pin, segment, via};
use crate::{first, result_of};

/// The id of plate_reach_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.plate_reach_test.PlateReachTest.",
            $name
        )
    };
}

pub const ON_GF180: &str = id!("test_a_via_on_a_gf180mcuD_plate_is_refused");
pub const WORDED: &str = id!("test_the_plates_lack_is_worded");
pub const WITHIN: &str = id!("test_a_leg_that_ends_within_the_reach_is_refused");
pub const STEERED: &str = id!("test_a_leg_to_the_reach_is_steered_clear");
pub const ROOMS: &str = id!("test_the_end_pads_rooms_are_steered_clear_too");
pub const LONG: &str = id!("test_a_long_leg_is_accepted");
pub const ON_SKY130: &str = id!("test_a_via_on_a_sky130A_plate_keeps_the_top_plates_space");
pub const OUT_OF_REACH: &str = id!("test_routed_metal_stands_out_of_the_reach");

/// The units' capacitors' sides, the least that each PDK's rules allow
/// with room (gf180mcuD's MIMTM.8a asks 5 um).
fn side(pdk: &str) -> i64 {
    match pdk {
        "gf180mcuD" => 5000,
        "sky130A" => 3000,
        _ => panic!("a PDK of the case's: {pdk}"),
    }
}

/// How far apart the units stand beyond their plates.
const APART: i64 = 20000;

/// A case's request and what the lowering gave of it, with the rules'
/// figures that the tests read: the bottom plate's layer, the cut up from
/// it, the stubs' and legs' width, the units' bottom plates and top plates,
/// left to right, the legs that the case drew in its own cell, none where it
/// draws none, and the PDK's rules.
pub struct Case {
    pub request: lowering::Request,
    pub result: lowering::Result,
    pub bottom: String,
    pub cut: String,
    pub wire: i64,
    pub plates: Vec<Rect>,
    pub tops: Vec<Rect>,
    pub legs: Vec<Rect>,
    pub tech: Tech,
}

/// The case as it stands before its lowering (plate_reach_case.py's
/// `build` up to `apply_lowering`), for a drawing to place too
/// (draw/lowering_cases/plate_reach_check.rs): its blocks and rules; the
/// units' cell, each unit's drawing where the case puts it, its shapes and
/// each terminal's pin, in their order; each unit's bottom plate and the
/// terminal over its top plate, and the legs, left to right; the request's
/// pins and objects, and the graph.
pub struct Laid {
    pub child: Package,
    pub block: Package,
    pub tech: Tech,
    pub units: Vec<devices::Shape>,
    pub unit_pins: Vec<devices::Shape>,
    pub plates: Vec<devices::Shape>,
    pub terminals: Vec<devices::Shape>,
    pub legs: Vec<Rect>,
    pub bottom: String,
    pub cut: String,
    pub wire: i64,
    pub tops: Vec<Rect>,
    pub pins: Vec<placed::Pin>,
    pub objects: Vec<placed::Object>,
    pub graph: graph::Graph,
}

/// The blocks: the units' block, C of `pdk`'s MIM class, `side` square,
/// two of it, from top to bottom; and the case's, X of the units' block
/// (plate_reach_units and plate_reach, as `Netlist.build` names them).
pub fn blocks(pdk: &str) -> (Package, Package) {
    let classes = pdk_classes::Pdk::new(descriptor(pdk)).expect("the PDK's classes");
    let mim = classes.capacitor_class("mim").expect("its MIM class");
    let kind = mim
        .capacitor(side(pdk), side(pdk), 2)
        .expect("a MIM capacitor");
    let ports = [
        declared("top", port::Role::SIGNAL),
        declared("bottom", port::Role::SIGNAL),
    ];
    let nets: BTreeMap<String, Connected> = [("a", "top"), ("b", "bottom")]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect();
    let mut units = Netlist::default();
    units
        .place_device("C", kind, &nets)
        .expect("the capacitor placed");
    let child = units
        .build("plate_reach_units", &ports)
        .expect("the units' block built");
    let mut netlist = Netlist::default();
    let pins: BTreeMap<String, Connected> = ["top", "bottom"]
        .into_iter()
        .map(|net| (net.to_string(), Connected::Net(net.to_string())))
        .collect();
    netlist
        .place_instance("X", &child, &pins)
        .expect("the units placed");
    let block = netlist
        .build("plate_reach", &ports)
        .expect("the case's block built");
    (child, block)
}

/// The units' capacitor C, as the rows read it of the units' block
/// (rows' `capacitors_of`, the production reading of a module's PDK
/// capacitors).
fn capacitor(child: &Package) -> passives::Capacitor {
    let module = child
        .modules
        .iter()
        .find(|m| m.name == child.top)
        .expect("the units' module");
    rows::messages::capacitors_of(module)
        .remove("C")
        .expect("the units' capacitor C")
}

/// A shape of the request's, `layer`'s `at` of `net`, of `source`.
fn shape(layer: &str, at: Rect, net: &str, source: Option<Source>) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(rect(at.x0, at.y0, at.x1, at.y1)),
        source: source.map_or_else(Default::default, Into::into),
        ..Default::default()
    }
}

/// b0 and b1, each down on `bottom` by a stub `wire` wide to a via up to
/// `above`, the two vias joined there by a track (the case's `_graph`).
fn graph_of(bottom: &str, above: &str, wire: i64) -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("b0", "b0", NativeArea::OFF),
            pin("b1", "b1", NativeArea::OFF),
            via("v0", bottom, above, None, None),
            via("v1", bottom, above, None, None),
        ],
        segments: vec![
            segment("stub0", bottom, "b0", "v0", Direction::DOWN, wire, false),
            segment("stub1", bottom, "b1", "v1", Direction::DOWN, wire, false),
            segment("track", above, "v0", "v1", Direction::RIGHT, 0, false),
        ],
        ..Default::default()
    }
}

/// The case on `pdk`, lowered (plate_reach_case.py's `build`): with no leg
/// where `leg` is 0, the plate itself each stub's pin, else a leg `leg` nm
/// long below the plate's middle, as wide as the stub, its foot, its last
/// stub's width, the pin. Where `held`, each unit and its leg an object
/// that keeps other metal of the bottom plate's layer the capacitor's
/// space, ending a stub's width past the leg's foot, as the tests hold it.
pub fn build(pdk: &str, leg: i64, held: bool) -> Case {
    let laid = laid(pdk, leg, held, false);
    let request = request(pdk, &laid, held, Vec::new());
    let result = result_of(&first(request.clone()));
    Case {
        request,
        result,
        bottom: laid.bottom,
        cut: laid.cut,
        wire: laid.wire,
        plates: laid.plates.iter().map(|p| p.rect).collect(),
        tops: laid.tops,
        legs: laid.legs,
        tech: laid.tech,
    }
}

/// The first request of the case `laid` on `pdk`, its objects where
/// `held`, `stated` stated of its layout, as the drawing builds one of a
/// layout of no rows (`no_rows::request_on`): the legs, which the case
/// writes into its own cell, before the units' cell's shapes, which the
/// cell places, flattened.
pub fn request(pdk: &str, laid: &Laid, held: bool, stated: Vec<Statement>) -> lowering::Request {
    let mut shapes: Vec<Shape> = laid
        .legs
        .iter()
        .zip(&laid.plates)
        .map(|(l, p)| shape(&laid.bottom, *l, &p.net, Some(Source::BLOCK)))
        .collect();
    shapes.extend(
        laid.units
            .iter()
            .map(|s| shape(&s.layer, s.rect, &s.net, None)),
    );
    request_on(
        pdk,
        top(laid.block.clone()),
        stated,
        shapes,
        laid.graph.clone(),
        laid.pins.clone(),
        held.then(|| laid.objects.clone()),
    )
}

/// The case on `pdk` as `build` lays it, before its lowering, each object
/// ending at its leg's foot where `tight`, as a capacitor row's bound does,
/// else a stub's width past it (the case's `tight`).
pub fn laid(pdk: &str, leg: i64, held: bool, tight: bool) -> Laid {
    let (child, block) = blocks(pdk);
    let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
    let drawing = passives::capacitor_unit(&tech, "C", &capacitor(&child)).expect("a unit");
    let bbox = Rect::bounding(drawing.shapes.iter().map(|s| s.rect)).expect("the unit's box");
    let terminal = |name: &str| {
        drawing
            .terminals
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("the unit's terminal {name}"))
            .shape
            .clone()
    };
    let first_b = terminal("b");
    let bottom = first_b.layer.clone();
    let above = terminal("a").layer;
    let rules = tech
        .pdk()
        .layout
        .capacitors
        .iter()
        .find(|c| c.bottom == bottom)
        .expect("the bottom plate's capacitor rules")
        .clone();
    // Each unit where a capacitor unit's placement put it: its box's left
    // `k` plates' widths and `APART` each to the right, its bottom at 0.
    let mut units: Vec<devices::Shape> = Vec::new();
    let mut unit_pins: Vec<devices::Shape> = Vec::new();
    let mut plates: Vec<devices::Shape> = Vec::new();
    let mut terminals: Vec<devices::Shape> = Vec::new();
    for k in 0..2 {
        let (dx, dy) = (k * (first_b.rect.width() + APART) - bbox.x0, -bbox.y0);
        let drawn: Vec<devices::Shape> = drawing
            .shapes
            .iter()
            .map(|s| devices::Shape::new(&s.layer, s.rect.moved(dx, dy), &s.net))
            .collect();
        for t in &drawing.terminals {
            let moved = t.shape.rect.moved(dx, dy);
            // A pin stands on its net's metal: the unit's drawing covers
            // its terminal.
            assert!(
                drawn.iter().any(|s| s.layer == t.shape.layer
                    && s.net == t.shape.net
                    && s.rect.contains(&moved)),
                "unit {k}'s drawing leaves its terminal {} uncovered",
                t.name
            );
            let at = devices::Shape::new(&t.shape.layer, moved, &t.shape.net);
            unit_pins.push(at.clone());
            if t.name == "b" {
                plates.push(devices::Shape::new(&bottom, moved, &t.shape.net));
            } else {
                terminals.push(at);
            }
        }
        units.extend(drawn);
    }
    let cut = tech.cut_between(&bottom, &above).expect("the cut up");
    let cut = tech.pdk().layout.cuts[cut].clone();
    let wire = (cut.size_nm
        + 2 * tech
            .enclosure(&bottom, &cut.name)
            .expect("its enclosure")
            .sides)
        .max(tech.width(&bottom).expect("its width"));
    let mut pins = Vec::new();
    let mut objects = Vec::new();
    let mut legs = Vec::new();
    for (k, plate) in plates.iter().enumerate() {
        let b = plate.rect;
        let mut at = b;
        if leg != 0 {
            let x0 = tech.snap_down(b.cx()).expect("the plate's middle") - wire / 2;
            legs.push(Rect::new(x0, b.y0 - leg, x0 + wire, b.y0));
            at = Rect::new(x0, b.y0 - leg, x0 + wire, b.y0 - leg + wire);
        }
        pins.push(request_pin(
            &format!("b{k}"),
            shape(&bottom, at, &plate.net, None),
        ));
        if held {
            let past = if tight { 0 } else { wire };
            objects.push(placed::Object {
                name: format!("unit{k}"),
                rect: MessageField::some(rect(b.x0, b.y0 - leg - past, b.x1, b.y1)),
                spaces: vec![placed::Space {
                    layer: bottom.clone(),
                    nm: rules.space_nm,
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
    }
    // A unit's top plate, which its bottom plate encloses by the rules'.
    let enclosure = tech
        .enclosure(&bottom, &rules.plate)
        .expect("the plate's enclosure")
        .sides;
    let tops = plates
        .iter()
        .map(|p| p.rect.grown(-enclosure, -enclosure).expect("a top plate"))
        .collect();
    let graph = graph_of(&bottom, &above, wire);
    Laid {
        child,
        block,
        tech,
        units,
        unit_pins,
        plates,
        terminals,
        legs,
        bottom,
        cut: cut.name,
        wire,
        tops,
        pins,
        objects,
        graph,
    }
}

/// A case that a test lowers: its PDK, its leg's length and whether its
/// units are held (`build`'s arguments).
pub type Lowering = (&'static str, i64, bool);

/// The cases that each test lowers, by its Python test's id, in their
/// order.
pub fn runs() -> Vec<(&'static str, Vec<Lowering>)> {
    vec![
        (ON_GF180, vec![("gf180mcuD", 0, false)]),
        (WORDED, vec![("gf180mcuD", 1500, false)]),
        (WITHIN, vec![("gf180mcuD", 440, true)]),
        (STEERED, vec![("gf180mcuD", 460, true)]),
        (ROOMS, vec![("gf180mcuD", 460, true)]),
        (LONG, vec![("gf180mcuD", 3000, false)]),
        (ON_SKY130, vec![("sky130A", 0, true), ("sky130A", 0, false)]),
        (
            OUT_OF_REACH,
            vec![("gf180mcuD", 3000, false), ("sky130A", 3000, false)],
        ),
    ]
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    runs()
        .into_iter()
        .map(|(id, runs)| {
            (
                id,
                runs.into_iter()
                    .map(|(pdk, leg, held)| first(build(pdk, leg, held).request))
                    .collect(),
            )
        })
        .collect()
}
