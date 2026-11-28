//! The requests of plate_reach_check_test.py's tests on each PDK, and the
//! layouts that DRC checks of them: plate_reach_case.py's two units of one
//! MIM capacitor, each bottom plate left downwards on its own metal and the
//! two joined on the metal above, laid and requested as the lowering's
//! cases lay and request them (lowering_cases' `plate_reach::laid` and
//! `request`, as a layout of no rows builds its request), and applied to a
//! layout of no rows of the drawing's (rows_cases' `bare`), as the Python's
//! `Layout` placed none. The case's statements are stated by the drawing's
//! own `state` (`state`), given rows of none for the stating alone; the
//! units' cell is given the drawing as the drawing is given a child's
//! (`child_cells::Child::new`) and placed in the cell as
//! `layout.cell.place` placed it; the legs are drawn into the cell as the
//! block's own; and what the lowering drew is applied by the drawing's own
//! application. The cell as the lowering left it is written
//! as a GDS by the layout's own writer, with the cell that it places, as
//! gds.py's `write` wrote it, and the finished cell's GDS is the one that
//! the drawing writes; each is checked by the DRC package's program
//! (drc_cases' `violations`). A crate of its own beside rows_cases, whose
//! helpers it uses: a test's library, which no action's program links.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin, Placement, Rect as RectMessage, Shape, cell,
};
use draw_finishing::Checked;
use draw_rows::Object;
use draw_state::Native;
use geometry::Rect;
use lowering_cases::plate_reach::{self, Laid, laid};
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use rows_cases::{Placed, bare};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts};

/// The processes, in the Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The Python's tests: the accepted landings' DRC, and the one PDK's whose
/// capacitor states a reach, its two cuts across below a leg.
pub const ACCEPTED: &str = "test_the_accepted_landings_pass_drc";
pub const TWO_CUTS: &str = "test_two_cuts_across_below_a_leg_finish_clean";

/// The id of the Python's test `name` on `pdk`, as the recorder named it.
pub fn id(pdk: &str, name: &str) -> String {
    format!(
        "ledare.layout.routing.lowering.plate_reach_check_test.{pdk}.PlateReachCheckTest.{name}"
    )
}

/// Each PDK's accepted cases, each its leg's length and whether its units
/// are held (the test's `CASES`).
pub fn accepted(pdk: &str) -> &'static [(i64, bool)] {
    match pdk {
        "gf180mcuD" => &[(460, true), (3000, false)],
        "sky130A" => &[(0, true)],
        _ => panic!("a PDK of the test's: {pdk}"),
    }
}

/// A case's layout as the lowering left it, with what it was laid of, the
/// first request and what the lowering gave of it.
pub struct Case {
    pub placed: Placed,
    pub laid: Laid,
    pub request: lowering::Request,
    pub result: lowering::Result,
}

/// A rectangle as cell.proto holds it.
fn message(at: Rect) -> RectMessage {
    RectMessage {
        x0: at.x0,
        y0: at.y0,
        x1: at.x1,
        y1: at.y1,
        ..Default::default()
    }
}

/// The units' cell, X's, as the case wrote it: each unit's shapes and its
/// terminals' pins, in their order, of no source of their own.
fn units(laid: &Laid, pdk: &str) -> Library {
    let top = laid.child.top.clone();
    Library {
        top: top.clone(),
        pdk: pdk.into(),
        cells: vec![Cell {
            name: top,
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: laid
                    .units
                    .iter()
                    .map(|s| Shape {
                        layer: s.layer.clone(),
                        net: s.net.clone(),
                        rect: MessageField::some(message(s.rect)),
                        ..Default::default()
                    })
                    .collect(),
                pins: laid
                    .unit_pins
                    .iter()
                    .map(|s| Pin {
                        net: s.net.clone(),
                        layer: s.layer.clone(),
                        rect: MessageField::some(message(s.rect)),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The case on `pdk`, lowered and applied (plate_reach_case.py's `build`):
/// with no leg where `leg` is 0, else a leg `leg` nm long below each
/// plate's middle; where `held`, each unit and its leg an object that keeps
/// other metal of the bottom plate's layer the capacitor's space, ending at
/// the leg's foot where `tight`, else a stub's width past it; `stated`
/// stated of the layout first, as `Layout.state` stated it before the
/// units were placed. A lowering that draws nothing fails the test.
pub fn build(pdk: &str, leg: i64, held: bool, stated: Vec<Statement>, tight: bool) -> Case {
    let laid = laid(pdk, leg, held, tight);
    let request = plate_reach::request(pdk, &laid, held, stated.clone());
    let mut placed = bare(laid.block.clone(), pdk);
    state(&mut placed, stated);
    let library = units(&laid, pdk);
    let bytes = library.encode_to_vec();
    placed.inputs.children = child_cells::Children::new(vec![child_cells::Child::new(
        library,
        bytes,
        laid.child.top.clone().into_bytes(),
    )]);
    placed.drawing.cell.placements.push(Placement {
        name: "X".into(),
        cell: laid.child.top.clone(),
        ..Default::default()
    });
    for (leg, plate) in laid.legs.iter().zip(&laid.plates) {
        placed.draw(&laid.bottom, &plate.net, message(*leg));
    }
    let result = result_of(&first(request.clone()));
    placed.apply(&result);
    Case {
        placed,
        laid,
        request,
        result,
    }
}

/// `call` stated on `placed`, a layout of no rows, as `Layout.state` stated
/// them: by the drawing's own `state` (rows_cases' `single_cut_vias::state`,
/// draw_lowering's `state_of`), which reads the rows. A layout of no rows has
/// none, so it is given rows placed of nothing for the stating alone, and
/// none again after it, as finish_placed.rs gives them a rowless cell's
/// `said`, so that the application and finish take the cell as rowless.
/// What `state` recorded is held to what was stated, as the request states
/// it of its own; finish reads it, as two cuts that name no via of the
/// routing are its problem.
fn state(placed: &mut Placed, call: Vec<Statement>) {
    assert!(placed.drawing.rows.native.is_none(), "a layout of no rows");
    let asked: Vec<statements::Stated> = call
        .iter()
        .map(|m| statements::from_message(m).expect("a statement of the test's"))
        .collect();
    placed.drawing.rows.native = Some(Native {
        rows: Object::Message,
        placed: None,
    });
    rows_cases::single_cut_vias::state(placed, call);
    placed.drawing.rows.native = None;
    let recorded: Vec<&statements::Stated> = placed
        .drawing
        .statements
        .records()
        .iter()
        .filter_map(|r| match &r.object {
            Object::Stated(s) => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(
        recorded,
        asked.iter().collect::<Vec<_>>(),
        "the drawing records what it stated"
    );
}

/// The cell as the lowering left it and the units' cell that it places,
/// as gds.py's `write` wrote the case's cell: of the block's top's name.
pub fn library(case: &Case, pdk: &str) -> Library {
    let mut library = units(&case.laid, pdk);
    let top = case.placed.inputs.package.top.clone();
    library.cells.insert(
        0,
        draw_finishing::cell_message(&top, &case.placed.drawing.cell),
    );
    library.top = top;
    library
}

/// The case finished, as `Layout.finish` finished it: the drawing's own
/// (draw_finishing's `checked`), what it found and wrote; a step that
/// fails or a refusal fails the test.
pub fn finished(case: &mut Case) -> Checked {
    let (checked, failure) =
        draw_finishing::checked(&mut case.placed.drawing, &mut case.placed.inputs);
    if let Some(failure) = failure {
        panic!("a step of finish failed: {}", failure.said());
    }
    if let Some(words) = &checked.refusal {
        panic!("the layout finished: {words}");
    }
    checked
}

/// The GDS that the drawing wrote of the cell that it finished.
pub fn gds(checked: &Checked) -> &[u8] {
    let written = checked.written.as_ref().expect("what finish wrote");
    assert!(
        written.failure.is_none(),
        "the files written: {:?}",
        written.failure
    );
    written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--gds")
        .map(|(_, bytes)| bytes.as_slice())
        .expect("the GDS")
}

/// The case of the two cuts across below a leg on gf180mcuD (the test's
/// `test_two_cuts_across_below_a_leg_finish_clean`): its 0.46 um leg, held
/// by an object that ends at its foot, each via two cuts along x; the
/// cell's ports each pinned on metal of the cell's own, top's on the strap
/// that joins the units' terminals over their top plates, bottom's on the
/// first unit's leg.
pub fn two_cuts_across() -> Case {
    let mut case = build(
        "gf180mcuD",
        460,
        true,
        vec![two_cuts_along_x(&["v0", "v1"])],
        true,
    );
    let mut tops = case.laid.terminals.clone();
    tops.sort_by_key(|s| s.rect.x0);
    let (left, right) = (&tops[0], &tops[tops.len() - 1]);
    let width = case.laid.tech.width(&left.layer).expect("its width");
    let cy = left.rect.cy();
    let strap = message(Rect::new(left.rect.x0, cy, right.rect.x1, cy + width));
    let (layer, net) = (left.layer.clone(), left.net.clone());
    case.placed.draw(&layer, &net, strap.clone());
    case.placed.cell_pin(&net, &layer, strap);
    let (bottom, foot) = (case.laid.bottom.clone(), message(case.laid.legs[0]));
    case.placed.cell_pin("bottom", &bottom, foot);
    case
}

/// The statement that `at`'s cuts stand two along x, as
/// `two_cuts(at, along="x")` states it.
fn two_cuts_along_x(at: &[&str]) -> Statement {
    Statement {
        kind: Some(Kind::TwoCuts(Box::new(TwoCuts {
            at: at.iter().map(|&via| via.into()).collect(),
            along: two_cuts::Axis::X.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Each case here by its Python test's id on each PDK, with its requests,
/// in their order.
pub fn cases() -> Vec<(String, Vec<lowering::LoweringRequest>)> {
    let mut all = Vec::new();
    for pdk in PDKS {
        let requests = accepted(pdk)
            .iter()
            .map(|&(leg, held)| first(build(pdk, leg, held, Vec::new(), false).request))
            .collect();
        all.push((id(pdk, ACCEPTED), requests));
        if pdk == "gf180mcuD" {
            all.push((id(pdk, TWO_CUTS), vec![first(two_cuts_across().request)]));
        }
    }
    all
}
