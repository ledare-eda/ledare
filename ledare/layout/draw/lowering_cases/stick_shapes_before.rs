//! The lowering requests of `ledare/layout/stick/cases/shapes_before_test.py`:
//! five Stick cases drawn normally, then with the shapes drawn before the
//! routing in reverse, and where any gap is free, again in reverse at the
//! derived gaps pinned.

use lowering_rust_proto::ledare::lowering;

use crate::stick_schematics::{
    CaseSpec, crossings_latch_below_resets, crossings_quad, frames_bottom, frames_top,
};
use crate::{StickPrepared, any_free, frame_gaps, reverse_shapes, row_gaps};

/// One `shapes_before_test` case: its Python test id, its spec, and its PDK.
pub struct ShapesBeforeCase {
    pub id: &'static str,
    pub spec: CaseSpec,
    pub pdk: &'static str,
}

/// The five cases of `shapes_before_test.py`, in their order.
pub fn all_cases() -> Vec<ShapesBeforeCase> {
    vec![
        ShapesBeforeCase {
            id: "ledare.layout.stick.cases.shapes_before_test.\
                 ShapesBefore_crossings_latch_below_resets_gf180mcuD.\
                 test_the_shapes_in_reverse_draw_the_same_cell",
            spec: crossings_latch_below_resets(),
            pdk: "gf180mcuD",
        },
        ShapesBeforeCase {
            id: "ledare.layout.stick.cases.shapes_before_test.\
                 ShapesBefore_crossings_latch_below_resets_sky130A.\
                 test_the_shapes_in_reverse_draw_the_same_cell",
            spec: crossings_latch_below_resets(),
            pdk: "sky130A",
        },
        ShapesBeforeCase {
            id: "ledare.layout.stick.cases.shapes_before_test.\
                 ShapesBefore_crossings_quad_sky130A.\
                 test_the_shapes_in_reverse_draw_the_same_cell",
            spec: crossings_quad(),
            pdk: "sky130A",
        },
        ShapesBeforeCase {
            id: "ledare.layout.stick.cases.shapes_before_test.\
                 ShapesBefore_frames_top_gaps_auto_gf180mcuD.\
                 test_the_shapes_in_reverse_draw_the_same_cell",
            spec: frames_top(),
            pdk: "gf180mcuD",
        },
        ShapesBeforeCase {
            id: "ledare.layout.stick.cases.shapes_before_test.\
                 ShapesBefore_frames_bottom_gaps_at_least_2500_1000_sky130A.\
                 test_the_shapes_in_reverse_draw_the_same_cell",
            spec: frames_bottom(),
            pdk: "sky130A",
        },
    ]
}

/// What running one `shapes_before_test` case yields for verification: the
/// finished `Library` bytes of the normal draw, the reversed-shapes draw,
/// and (when any gap is free) the pinned reversed-shapes draw with the
/// initial and pinned gap tuples.
pub struct ShapesBeforeRun {
    pub derived_cells: Vec<u8>,
    pub reversed_cells: Vec<u8>,
    pub pinned: Option<PinnedRun>,
}

pub struct PinnedRun {
    pub cells: Vec<u8>,
    pub first_gaps: (Vec<Vec<i64>>, Vec<i64>),
    pub pinned_gaps: (Vec<Vec<i64>>, Vec<i64>),
}

/// Runs one `shapes_before_test` case, recording every lowering request in
/// the exact order `shapes_before_test.py` made them.
pub fn run_case(
    case: &ShapesBeforeCase,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> ShapesBeforeRun {
    let mut derived = StickPrepared::prepare(&case.spec, case.pdk, None);
    let initial_rows = derived.rows();
    let first_gaps = (row_gaps(&initial_rows), frame_gaps(&initial_rows));
    let (derived_res, derived_moved) =
        derived.lower_recorded(derived.first_request(None), recorded);
    let derived_cells = derived.apply_and_finish(&derived_res, derived_moved);
    let final_rows = derived.rows();

    let mut again = StickPrepared::prepare(&case.spec, case.pdk, None);
    let reversed_req = reverse_shapes(again.first_request(None));
    let (again_res, again_moved) = again.lower_recorded(reversed_req, recorded);
    let reversed_cells = again.apply_and_finish(&again_res, again_moved);

    let pinned = if any_free(&final_rows) {
        let derived_row_gaps = row_gaps(&final_rows);
        let derived_frame_gaps = frame_gaps(&final_rows);
        let mut pinned_prep = StickPrepared::prepare_pinned(
            &case.spec,
            case.pdk,
            &derived_row_gaps,
            &derived_frame_gaps,
        );
        let pinned_initial = pinned_prep.rows();
        let pinned_gaps = (row_gaps(&pinned_initial), frame_gaps(&pinned_initial));
        let pinned_req = reverse_shapes(pinned_prep.first_request(None));
        let (pinned_res, pinned_moved) = pinned_prep.lower_recorded(pinned_req, recorded);
        let cells = pinned_prep.apply_and_finish(&pinned_res, pinned_moved);
        Some(PinnedRun {
            cells,
            first_gaps,
            pinned_gaps,
        })
    } else {
        None
    };

    ShapesBeforeRun {
        derived_cells,
        reversed_cells,
        pinned,
    }
}

/// Each case here by its Python test's id, with its requests, in their order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    all_cases()
        .iter()
        .map(|case| {
            let mut requests = Vec::new();
            let _ = run_case(case, &mut requests);
            (case.id, requests)
        })
        .collect()
}
