//! Next 39 lowering, order, symmetry, image-gap and statement tests ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (MR E3;
//! `proposals/layout_in_rust.md`, step 17).
//!
//! The 36 cases whose requests come exclusively from production
//! `draw_lowering::lowered` are listed in `cases()`, as E3's parity gate held them;
//! the 1 direct `NeededRoom` query case (`image_gaps` room comparison) is
//! returned separately by `direct_room_cases()`; and the 2 pure `stick_expand`
//! cases (`half_turn_swapped_refused` and `centroids_*`) run in
//! `expansion_e3_test` and send no lowering requests.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::MessageField;
use draw_lowering::RoomRecord;
use draw_state::Edge;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{correspondence, node};
use lowering_cases::{Given, Kind, result_of};
use lowering_rust_proto::ledare::lowering;
use statements::{
    Axis, Cleared, CutChoices, Mode, Relaxed, Shielded, SingleCuts, Spaced, Stated, TwoCuts,
    Widened,
};
use tech::LeastRows;

use crate::{LoweredFixture, PDKS, PlacedFixture, fixture_path, gaps_of};

const PREFIX: &str = "ledare.layout.stick.expansion.lowered_test.LoweredTest.";

type CaseEntry = (&'static str, fn(&mut Vec<lowering::LoweringRequest>));

/// All 36 E3 cases whose requests are captured from production
/// `draw_lowering::lowered`, in Python definition order.
const PARITY_CASES: &[CaseEntry] = &[
    (
        "test_tracks_lower_in_their_order_against_the_straps_on_the_rails",
        run_tracks_lower_in_their_order_against_the_straps_on_the_rails,
    ),
    (
        "test_a_track_lowers_below_a_strap_on_a_row_of_resistors_body",
        run_a_track_lowers_below_a_strap_on_a_row_of_resistors_body,
    ),
    (
        "test_a_left_of_lowers_against_the_order_of_columns",
        run_a_left_of_lowers_against_the_order_of_columns,
    ),
    (
        "test_an_above_lowers_against_the_order_of_rows",
        run_an_above_lowers_against_the_order_of_rows,
    ),
    (
        "test_columns_whose_heights_another_frame_splits_lower_in_their_order",
        run_columns_whose_heights_another_frame_splits_lower_in_their_order,
    ),
    (
        "test_a_left_of_on_a_layer_of_a_wires_interior_join_lowers",
        run_a_left_of_on_a_layer_of_a_wires_interior_join_lowers,
    ),
    (
        "test_a_left_of_that_the_text_binds_too_keeps_its_pads",
        run_a_left_of_that_the_text_binds_too_keeps_its_pads,
    ),
    (
        "test_a_trunk_and_its_landing_lower_in_the_order_of_their_run",
        run_a_trunk_and_its_landing_lower_in_the_order_of_their_run,
    ),
    (
        "test_a_trunk_and_its_landing_lower_through_a_stop_between",
        run_a_trunk_and_its_landing_lower_through_a_stop_between,
    ),
    (
        "test_two_landings_in_one_wires_brackets_lower_in_their_order",
        run_two_landings_in_one_wires_brackets_lower_in_their_order,
    ),
    (
        "test_a_mirror_x_lowers_its_pairs_about_the_rows_axis",
        run_a_mirror_x_lowers_its_pairs_about_the_rows_axis,
    ),
    (
        "test_a_mirror_y_lowers_with_its_gaps_held_equal",
        run_a_mirror_y_lowers_with_its_gaps_held_equal,
    ),
    (
        "test_a_half_turn_lowers_about_the_rows_middle",
        run_a_half_turn_lowers_about_the_rows_middle,
    ),
    (
        "test_a_written_about_binds_and_lowers",
        run_a_written_about_binds_and_lowers,
    ),
    (
        "test_a_straps_vias_on_terminals_lower_paired",
        run_a_straps_vias_on_terminals_lower_paired,
    ),
    (
        "test_pinned_images_that_place_alike_lower_held_equal",
        run_pinned_images_that_place_alike_lower_held_equal,
    ),
    (
        "test_free_ends_lower_held_by_their_correspondence",
        run_free_ends_lower_held_by_their_correspondence,
    ),
    (
        "test_a_column_that_is_its_own_image_lowers_on_the_axis",
        run_a_column_that_is_its_own_image_lowers_on_the_axis,
    ),
    (
        "test_free_ends_reach_towards_their_images",
        run_free_ends_reach_towards_their_images,
    ),
    (
        "test_each_frames_statement_lowers_about_its_own_frames_axis",
        run_each_frames_statement_lowers_about_its_own_frames_axis,
    ),
    (
        "test_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says",
        run_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says,
    ),
    (
        "test_a_frames_mirror_y_holds_its_own_rows_gaps_alone",
        run_a_frames_mirror_y_holds_its_own_rows_gaps_alone,
    ),
    (
        "test_derived_image_gaps_lower_held_equal_and_are_recorded",
        run_derived_image_gaps_lower_held_equal_and_are_recorded,
    ),
    (
        "test_a_free_image_gap_stands_as_wide_as_its_pinned_one",
        run_a_free_image_gap_stands_as_wide_as_its_pinned_one,
    ),
    (
        "test_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused",
        run_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused,
    ),
    (
        "test_free_image_gaps_placed_apart_stand_as_wide_as_the_widest",
        run_free_image_gaps_placed_apart_stand_as_wide_as_the_widest,
    ),
    (
        "test_the_joins_cuts_lower_at_their_vias",
        run_the_joins_cuts_lower_at_their_vias,
    ),
    (
        "test_a_columns_cuts_on_a_rail_lower_with_a_width",
        run_a_columns_cuts_on_a_rail_lower_with_a_width,
    ),
    (
        "test_a_straps_cuts_at_its_landing_on_a_rail_lower_there",
        run_a_straps_cuts_at_its_landing_on_a_rail_lower_there,
    ),
    (
        "test_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names",
        run_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names,
    ),
    (
        "test_a_spacing_and_a_width_lower_as_the_graph_holds_them",
        run_a_spacing_and_a_width_lower_as_the_graph_holds_them,
    ),
    (
        "test_rows_kept_clear_and_a_shielded_column_are_stated",
        run_rows_kept_clear_and_a_shielded_column_are_stated,
    ),
    (
        "test_what_the_rows_draw_by_is_stated_before_they_are_placed",
        run_what_the_rows_draw_by_is_stated_before_they_are_placed,
    ),
    (
        "test_the_abutting_edges_are_stated",
        run_the_abutting_edges_are_stated,
    ),
    (
        "test_a_contacts_cuts_name_the_via_that_a_column_rises_from",
        run_a_contacts_cuts_name_the_via_that_a_column_rises_from,
    ),
    (
        "test_a_parts_cuts_lower_at_its_contacts_alone",
        run_a_parts_cuts_lower_at_its_contacts_alone,
    ),
];

/// The 1 E3 case that sends direct `NeededRoom` queries built via `snapshot_of`
/// and `request::first` (matching Python's `lowered.needed_room`), counted and
/// reported separately from drawer-captured requests.
const DIRECT_ROOM_CASES: &[CaseEntry] = &[(
    "test_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides",
    run_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides,
)];

fn collect_cases(entries: &[CaseEntry]) -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    entries
        .iter()
        .map(|&(name, run)| {
            let mut reqs = Vec::new();
            run(&mut reqs);
            let id: &'static str = Box::leak(format!("{PREFIX}{name}").into_boxed_str());
            (id, reqs)
        })
        .collect()
}

/// Every E3 drawer-captured lowering case's full Python test ID and recorded
/// `LoweringRequest`s.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    collect_cases(PARITY_CASES)
}

/// E3 direct `NeededRoom` query case(s), counted and reported separately from
/// `cases()`.
pub fn direct_room_cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    collect_cases(DIRECT_ROOM_CASES)
}

fn ok_lower(
    fixture: &str,
    pdk: &str,
    mirrored: bool,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, mirrored, recorded).unwrap_or_else(|err| {
        panic!(
            "{fixture} ({pdk}) unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    })
}

fn alike_gaps(stmts: &[Stated]) -> Vec<Vec<(String, String)>> {
    stmts
        .iter()
        .filter_map(|s| match s {
            Stated::Alike(a) => Some(a.gaps.clone()),
            _ => None,
        })
        .collect()
}

fn cut_shapes(drawn: &lowering::Drawn, via: &str) -> Vec<Rect> {
    const METALS: [&str; 3] = ["m1", "m2", "m3"];
    drawn
        .shapes
        .iter()
        .filter_map(|owned| {
            let s = owned.shape.as_option()?;
            (owned.owner == via && !METALS.contains(&s.layer.as_str()))
                .then(|| cell_tree::rect(s.rect.as_option()))
        })
        .collect()
}

pub fn run_tracks_lower_in_their_order_against_the_straps_on_the_rails(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_straps", pdk, false, recorded);
        let stated: BTreeMap<&str, Vec<&str>> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.name.contains("strap."))
            .map(|o| {
                (
                    o.label.as_str(),
                    o.items.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        let expected: BTreeMap<&str, Vec<&str>> = BTreeMap::from([
            (
                "above(top, t_out)",
                vec![
                    "strap.vdd.top-vdd_col/top-vdd_col",
                    "t_out.outn/load.outn.sd.1-out_col",
                ],
            ),
            (
                "above(t_tail, ground)",
                vec![
                    "t_tail.tail/tail.tail.sd.1-tail_col",
                    "strap.vss.ground-vss_col/ground-vss_col",
                ],
            ),
        ]);
        assert_eq!(stated, expected, "{pdk}");
        let at = f.points();
        assert!(at["vdd_col@strap.vdd.top-vdd_col"].1 > at["out_col@t_out"].1);
        assert!(at["tail_col@t_tail"].1 > at["vss_col@strap.vss.ground-vss_col"].1);
    }
}

pub fn run_a_track_lowers_below_a_strap_on_a_row_of_resistors_body(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_strap_body", pdk, false, recorded);
        let stated: BTreeMap<&str, Vec<&str>> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.name.contains("strap."))
            .map(|o| {
                (
                    o.label.as_str(),
                    o.items.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            stated,
            BTreeMap::from([(
                "above(body, t)",
                vec!["strap.vss.body-vss/body-vss", "t.outn/a-b"],
            )]),
            "{pdk}"
        );
        let m2: Vec<_> = f
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == "m2")
            .collect();
        let strap = m2
            .iter()
            .filter(|s| s.net == "vss")
            .map(|s| cell_tree::rect(s.rect.as_option()).y0)
            .min()
            .expect("vss m2 strap");
        let track = m2
            .iter()
            .filter(|s| s.net == "outn")
            .map(|s| cell_tree::rect(s.rect.as_option()).y1)
            .max()
            .expect("outn m2 track");
        assert!(strap > track, "{pdk}: strap {strap} <= track {track}");
    }
}

pub fn run_a_left_of_lowers_against_the_order_of_columns(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("left_of", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("left_of(tail_land, outn_col)"));
        let at = f.points();
        assert!(at["tail_land"].0 < at["outn_col@t_out"].0);
    }
}

pub fn run_an_above_lowers_against_the_order_of_rows(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("above", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        assert!(labels.contains("above(t_p, t_n)"));
        let at = f.points();
        assert!(at["p1@t_p"].1 > at["n1@t_n"].1);
    }
}

pub fn run_columns_whose_heights_another_frame_splits_lower_in_their_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_frames", pdk, false, recorded);
        let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        for want in ["left_of(a, b)", "left_of(a, c)", "left_of(b, c)"] {
            assert!(labels.contains(want), "{pdk}: missing {want}");
        }
        let at = f.points();
        assert!(at["a@t_low"].0 < at["b_ground"].0);
        assert!(at["b_ground"].0 < at["c@t_out"].0);
    }
}

pub fn run_a_left_of_on_a_layer_of_a_wires_interior_join_lowers(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("left_of_layers", pdk, false, recorded);
        let stated: Vec<&str> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label.starts_with("left_of(w, d"))
            .map(|o| o.items[0].as_str())
            .collect();
        assert_eq!(stated, vec!["hi@t_out"], "{pdk}");
        let at = f.points();
        assert!(at["hi@t_out"].0 < at["d@t_tail"].0);
    }
}

pub fn run_a_left_of_that_the_text_binds_too_keeps_its_pads(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("left_of_bound", pdk, false, recorded);
        let pair = ["outn_col/t_out-top", "outp_col/t_out-top"];
        let matched: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.items.iter().map(String::as_str).eq(pair))
            .collect();
        assert_eq!(matched.len(), 1, "{pdk}: {matched:?}");
        assert_eq!(
            (matched[0].label.as_str(), matched[0].own),
            ("left_of(outn_col, outp_col, layers = [\"m3\"])", false),
            "{pdk}"
        );
        let at = f.points();
        assert!(at["outn_col@t_out"].0 < at["outp_col@t_out"].0);
    }
}

pub fn run_a_trunk_and_its_landing_lower_in_the_order_of_their_run(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_trunk", pdk, false, recorded);
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_of(trunk, land)")
        );
        let at = f.points();
        assert!(at["trunk@t_mid"].0 < at["land@t_mid"].0);
    }
}

pub fn run_a_trunk_and_its_landing_lower_through_a_stop_between(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_through", pdk, false, recorded);
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_of(trunk, land)")
        );
        let at = f.points();
        assert!(at["trunk@t_mid"].0 < at["land@t_mid"].0);
    }
}

pub fn run_two_landings_in_one_wires_brackets_lower_in_their_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("order_landings", pdk, false, recorded);
        assert!(
            f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_of(trunk, land)")
        );
        let at = f.points();
        assert!(at["trunk@t_pair"].0 < at["land@t_pair"].0);
    }
}

pub fn run_a_mirror_x_lowers_its_pairs_about_the_rows_axis(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("mirror_x", pdk, true, recorded);
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        assert_eq!(
            mirror.transform.as_known(),
            Some(correspondence::Transform::MIRROR_X)
        );
        let middle = "t_tail.tail/pair.tail.sd.5.via";
        assert!(
            mirror
                .pairs
                .iter()
                .any(|p| p.first == middle && p.second == middle),
            "{pdk}: ({middle}, {middle}) not in {:?}",
            mirror.pairs
        );
    }
}

pub fn run_a_mirror_y_lowers_with_its_gaps_held_equal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("mirror_y", pdk, false, recorded);
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        assert_eq!(
            mirror.transform.as_known(),
            Some(correspondence::Transform::MIRROR_Y)
        );
        assert_eq!(
            alike_gaps(&f.statements()),
            vec![vec![
                ("top".into(), "upper".into()),
                ("lower".into(), "bottom".into()),
            ]],
            "{pdk}"
        );
    }
}

pub fn run_a_half_turn_lowers_about_the_rows_middle(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("half_turn", pdk, true, recorded);
        assert_eq!(f.graph.correspondences.len(), 1);
        assert_eq!(
            f.graph.correspondences[0].transform.as_known(),
            Some(correspondence::Transform::HALF_TURN)
        );
    }
}

pub fn run_a_written_about_binds_and_lowers(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("half_turns", pdk, true, recorded);
        let abouts: Vec<(&str, &str)> = f
            .graph
            .correspondences
            .iter()
            .map(|c| {
                let about = c.about.as_option().expect("about set");
                (about.first.as_str(), about.second.as_str())
            })
            .collect();
        assert_eq!(
            abouts,
            vec![
                ("upper.outn.sd.2", "lower.outn.sd.2"),
                ("upper.outp.sd.3", "lower.outp.sd.3"),
            ],
            "{pdk}"
        );
    }
}

pub fn run_a_straps_vias_on_terminals_lower_paired(recorded: &mut Vec<lowering::LoweringRequest>) {
    let f = ok_lower("passive_mirror", "gf180mcuD", false, recorded);
    assert_eq!(f.graph.correspondences.len(), 1);
    let mirror = &f.graph.correspondences[0];
    assert!(mirror.pairs.iter().any(|p| {
        p.first == "strap.mid.upper-mid_col/upper.R1.b.via"
            && p.second == "strap.mid.lower-mid_col/lower.R2.a.via"
    }));
}

pub fn run_pinned_images_that_place_alike_lower_held_equal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("pinned_images", "gf180mcuD", false, recorded);
    assert_eq!(f.graph.correspondences.len(), 1);
    assert_eq!(
        alike_gaps(&f.statements()),
        vec![vec![
            ("top".into(), "upper".into()),
            ("lower".into(), "bottom".into()),
        ]]
    );
}

pub fn run_free_ends_lower_held_by_their_correspondence(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("ends", pdk, true, recorded);
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        assert!(
            mirror
                .pairs
                .iter()
                .any(|p| p.first == "t_in.inp.right" && p.second == "t_in.inn.left")
        );
    }
}

pub fn run_a_column_that_is_its_own_image_lowers_on_the_axis(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("own_image_set", pdk, true, recorded);
        assert_eq!(f.graph.correspondences.len(), 1);
        let mirror = &f.graph.correspondences[0];
        let points = f.points();
        for own in ["tail_col@t_tail", "t_tail.tail/pair.tail.sd.5.via"] {
            assert!(
                mirror
                    .pairs
                    .iter()
                    .any(|p| p.first == own && p.second == own),
                "{pdk}: ({own}, {own}) not in {:?}",
                mirror.pairs
            );
            assert_eq!(points[own].0, 0, "{pdk}: {own}");
        }
        assert_eq!(points["tail_col.bottom"].0, 0, "{pdk}");
    }
}

pub fn run_a_statement_that_placement_pairs_nothing_is_refused() {
    for pdk in PDKS {
        let placed = PlacedFixture::place("half_turn_swapped_refused", pdk, true);
        let ran = placed.expand_raw();
        let stdout = String::from_utf8_lossy(&ran.stdout);
        let stderr = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(
            ran.status.code(),
            Some(1),
            "{pdk}: expected exit 1:\n{stdout}\n{stderr}"
        );
        assert!(
            stdout.contains(
                "half_turn_swapped_refused.stk:28:17: this half_turn pairs no node \
                 as the rows are placed"
            ),
            "{pdk}: unexpected stdout:\n{stdout}"
        );
        assert!(
            stdout.contains("where no contact of \"outp\" stands"),
            "{pdk}: missing outp message in stdout:\n{stdout}"
        );
    }
}

pub fn run_free_ends_reach_towards_their_images(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("ends", pdk, true, recorded);
        let points = f.points();
        let shapes: HashMap<&str, Rect> = f
            .drawn
            .shapes
            .iter()
            .map(|owned| {
                let s = owned.shape.as_option().expect("shape");
                (owned.owner.as_str(), cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        let left = shapes["t_in.inp/inp_col-right"];
        let right = shapes["t_in.inn/left-inn_col"];
        let gap = right.x0 - left.x1;
        let drawn_space = f
            .inputs
            .tech
            .drawn_space("m2", None, LeastRows::default())
            .expect("m2 drawn_space");
        let grid = f.inputs.tech.grid();
        assert!(gap >= drawn_space, "{pdk}: {gap} < {drawn_space}");
        assert!(
            gap < drawn_space + 2 * grid,
            "{pdk}: {gap} >= {}",
            drawn_space + 2 * grid
        );
        assert_eq!(
            left.x0 + right.x1,
            points["t_gates.inp/pair.inp.gate.1.via"].0
                + points["t_gates.inn/pair.inn.gate.0.via"].0,
            "{pdk}"
        );
    }
}

pub fn run_each_frames_statement_lowers_about_its_own_frames_axis(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("frames_mirrored", pdk, true, recorded);
        let points = f.points();
        let axes: HashMap<&str, i64> = f
            .rows
            .rows
            .as_option()
            .expect("placed rows")
            .frames
            .iter()
            .map(|frame| (frame.name.as_str(), frame.offset))
            .collect();
        assert!(axes["loads"] > axes["pair"], "{pdk}: {axes:?}");
        let row_prefixes: HashMap<&str, &[&str]> = HashMap::from([
            ("pair", &["pair.", "t_gates.", "inp_col", "inn_col"][..]),
            ("loads", &["loads.", "t_out.", "outp_col", "outn_col"][..]),
        ]);
        assert_eq!(f.graph.correspondences.len(), 2, "{pdk}");
        for (correspondence, frame) in f.graph.correspondences.iter().zip(["pair", "loads"]) {
            let about = correspondence.about.as_option().expect("about");
            let prefix = format!("{frame}.");
            assert!(
                about.first.starts_with(&prefix) && about.second.starts_with(&prefix),
                "{pdk} {frame}: about = {about:?}"
            );
            let allowed = row_prefixes[frame];
            for pair in &correspondence.pairs {
                assert!(
                    allowed.iter().any(|p| pair.first.starts_with(p)),
                    "{pdk} {frame}: {}",
                    pair.first
                );
                assert!(
                    allowed.iter().any(|p| pair.second.starts_with(p)),
                    "{pdk} {frame}: {}",
                    pair.second
                );
                let (xa, ya) = points[pair.first.as_str()];
                let (xb, yb) = points[pair.second.as_str()];
                assert_eq!(
                    (xa + xb, ya),
                    (2 * axes[frame], yb),
                    "{pdk} {frame}: ({}, {})",
                    pair.first,
                    pair.second
                );
            }
        }
    }
}

pub fn run_a_frames_and_a_free_centres_variables_are_placed_as_the_index_says(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("frames_mirrored", "gf180mcuD", true, recorded);
    let frame = &f.expanded.frames[1];
    assert_eq!((frame.label.as_str(), frame.name.as_str()), ("", "loads"));
    let correspondence = &f.graph.correspondences[1].name;
    let path = fixture_path("frames_mirrored");
    let text = std::fs::read_to_string(&path).expect("read fixture");
    let first_frame = text.find("        frame(").expect("first frame(");
    let second = text[first_frame + 1..]
        .find("        frame(")
        .expect("second frame(")
        + first_frame
        + 1
        + 8;
    let at_line = text[..second].bytes().filter(|&b| b == b'\n').count() + 1;
    let at = format!("frames_mirrored.stk:{at_line}:9");
    let loads_row = text.find("loads := row(").expect("loads := row(");
    let statement = text[loads_row..].find("mirror_x").expect("mirror_x") + loads_row;
    let centre_line = text[..statement].bytes().filter(|&b| b == b'\n').count() + 1;
    let centre = format!("frames_mirrored.stk:{centre_line}:17");

    let outcome = lowering::Result {
        result: Some(lowering::result::Result::Failure(Box::new(
            lowering::Failure {
                failure: Some(lowering::failure::Failure::BoxDependent(Box::new(
                    lowering::Names {
                        names: vec!["$frame.loads".into(), format!("$centre.{correspondence}.x")],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ))),
        limits: MessageField::some(lowering::Limits {
            work: 10.0,
            conflicts: 100_000,
            budget: 110.0,
            workers: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let said_info = draw_lowering::Said {
        block: "fixture",
        name: "frames_mirrored.stk",
        path: path.as_os_str(),
        script: false,
    };
    let refusal = draw_lowering::failed_of(
        &lowering::Request::default(),
        &outcome,
        None,
        &f.expanded,
        &said_info,
        &[],
    )
    .unwrap_or_else(|r| panic!("failed_of failed: {}", r.failure.said()));
    let draw_inputs::Failure::Refused(said) = refusal.failure else {
        panic!("expected Failure::Refused, got {:?}", refusal.failure);
    };
    assert!(said.contains(&format!("$frame.loads ({at})")), "{said}");
    assert!(
        said.contains(&format!("$centre.{correspondence}.x ({centre})")),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "{at}: $frame.loads: the offset of the frame named by its top labelled \
             band's label, `loads`, as the rows place it\n"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "{centre}: $centre.{correspondence}: the free centre of the \
             correspondence of a mirror_x of a frame\n"
        )),
        "{said}"
    );
}

pub fn run_a_frames_mirror_y_holds_its_own_rows_gaps_alone(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("frames_mirror_y", pdk, false, recorded);
        assert_eq!(
            alike_gaps(&f.statements()),
            vec![vec![
                ("top".into(), "upper".into()),
                ("lower".into(), "bottom".into()),
            ]],
            "{pdk}"
        );
    }
}

pub fn run_the_room_holds_image_gaps_equal_where_alone_it_is_one_sides(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let mut placed = PlacedFixture::place("image_gaps", pdk, false);
        let expanded = placed.expand();
        let graph = expanded.graph.as_option().cloned().unwrap_or_default();
        let given = draw_lowering::placed_of(&placed.drawing).expect("placed_of");

        let mut least_for = |held: bool| -> Vec<i64> {
            if held {
                draw_lowering::state_of(&mut placed.drawing, &placed.inputs, &expanded)
                    .unwrap_or_else(|r| panic!("{pdk}: state_of failed: {}", r.failure.said()));
            }
            let current = draw_lowering::placed_of(&placed.drawing).expect("placed_of");
            let snapshot =
                draw_lowering::snapshot_of(&placed.drawing, &placed.inputs, &current, &given)
                    .unwrap_or_else(|f| panic!("{pdk}: snapshot_of failed: {}", f.said()));
            let req = draw_lowering::request::first(&snapshot, &graph);
            let msg = lowering::LoweringRequest {
                request: Some(Kind::NeededRoom(Box::new(req))),
                ..Default::default()
            };
            recorded.push(msg.clone());
            let res = result_of(&msg);
            let Some(Given::Room(room)) = res.result else {
                panic!("{pdk} (held={held}): expected Room, got {:?}", res.result);
            };
            room.gaps
                .as_option()
                .expect("room.gaps set")
                .gaps
                .iter()
                .map(|g| g.least)
                .collect()
        };

        let unheld = least_for(false);
        let held = least_for(true);
        assert!(unheld[0] > unheld[3], "{pdk}: unheld = {unheld:?}");
        assert_eq!(held[0], held[3], "{pdk}: held = {held:?}");
        assert_eq!(held[1], held[2], "{pdk}: held = {held:?}");

        // Also lower through production `draw_lowering::lowered` (without
        // adding to the direct `NeededRoom` parity list) and verify the drawn
        // layout's independently measured row gaps match the held room.
        let drawn = ok_lower("image_gaps", pdk, false, &mut Vec::new());
        let drawn_gaps = gaps_of(&drawn.rows);
        assert_eq!(drawn_gaps.len(), held.len(), "{pdk}");
        assert_eq!(
            drawn_gaps[0], drawn_gaps[3],
            "{pdk}: drawn = {drawn_gaps:?}"
        );
        assert_eq!(
            drawn_gaps[1], drawn_gaps[2],
            "{pdk}: drawn = {drawn_gaps:?}"
        );
        for (drawn_g, held_g) in drawn_gaps.iter().zip(&held) {
            assert!(
                drawn_g >= held_g,
                "{pdk}: drawn = {drawn_gaps:?} narrower than held = {held:?}"
            );
        }
    }
}

pub fn run_derived_image_gaps_lower_held_equal_and_are_recorded(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let first = PlacedFixture::place("image_gaps", pdk, false);
        let first_gaps = gaps_of(&first.rows);
        let mut f = ok_lower("image_gaps", pdk, false, recorded);
        let mut alike = alike_gaps(&f.statements());
        alike.sort();
        assert_eq!(
            alike,
            vec![
                vec![("a".into(), "b".into()), ("c".into(), "d".into())],
                vec![("b".into(), "ground".into()), ("ground".into(), "c".into())],
            ],
            "{pdk}"
        );
        let gaps = f.gaps();
        let reversed: Vec<i64> = gaps.iter().copied().rev().collect();
        assert_eq!(gaps, reversed, "{pdk}");
        assert!(gaps[0] > first_gaps[0], "{pdk}: {gaps:?} vs {first_gaps:?}");
        assert_eq!(f.centroids_half_nm().len(), 1, "{pdk}");

        draw_finishing::gaps_alike_record(&mut f.drawing, &f.inputs)
            .unwrap_or_else(|e| panic!("{pdk}: gaps_alike_record failed: {}", e.said()));
        let mut recorded_gaps: Vec<Vec<(String, String, i64)>> = f
            .drawing
            .cell
            .gaps_alike
            .iter()
            .map(|s| {
                s.gaps
                    .iter()
                    .map(|g| (g.upper.clone(), g.lower.clone(), g.width))
                    .collect()
            })
            .collect();
        recorded_gaps.sort();
        assert_eq!(
            recorded_gaps,
            vec![
                vec![
                    ("a".to_string(), "b".to_string(), gaps[0]),
                    ("c".to_string(), "d".to_string(), gaps[3]),
                ],
                vec![
                    ("b".to_string(), "ground".to_string(), gaps[1]),
                    ("ground".to_string(), "c".to_string(), gaps[2]),
                ],
            ],
            "{pdk}"
        );
    }
}

pub fn run_a_free_image_gap_stands_as_wide_as_its_pinned_one(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for (pdk, pinned) in [("gf180mcuD", 1600), ("sky130A", 1000)] {
        let f = ok_lower("image_gaps_pinned", pdk, false, recorded);
        let gaps = f.gaps();
        assert_eq!((gaps[0], gaps[3]), (pinned, pinned), "{pdk}");
        assert_eq!(f.centroids_half_nm().len(), 1, "{pdk}");
    }
}

pub fn run_a_free_image_gap_that_needs_more_than_its_pinned_one_is_refused(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let err = LoweredFixture::lower("image_gaps_pinned_short", pdk, false, recorded)
            .err()
            .unwrap_or_else(|| panic!("image_gaps_pinned_short ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!(
                "{pdk}: expected Failure::Refused, got {:?}",
                err.refusal.failure
            );
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering failure"));
        let Some(lowering::failure::Failure::Conflict(conflict)) = &failure.failure else {
            panic!("{pdk}: expected Conflict, got {failure:?}");
        };
        assert!(
            conflict.conflict.as_option().is_some(),
            "{pdk}: expected a concrete conflict, got {conflict:?}"
        );
        let Some(RoomRecord::Found(room)) = &lowering_refusal.room else {
            panic!(
                "{pdk}: expected RoomRecord::Found, got {:?}",
                lowering_refusal.room
            );
        };
        let row_gaps = &room.gaps.as_option().expect("room.gaps set").gaps;
        let cd = row_gaps
            .iter()
            .find(|g| g.upper == "c" && g.lower == "d")
            .expect("c to d gap in room");
        let ab = row_gaps
            .iter()
            .find(|g| g.upper == "a" && g.lower == "b")
            .expect("a to b gap in room");
        assert_eq!(cd.placed, 600, "{pdk}: {cd:?}");
        assert!(!cd.free, "{pdk}: {cd:?}");
        assert!(cd.least > 600, "{pdk}: {cd:?}");
        assert_eq!(ab.least, cd.least, "{pdk}: ab={ab:?}, cd={cd:?}");

        let pos = words
            .find("the gap a to b as wide as c to d, its image")
            .unwrap_or_else(|| panic!("{pdk}: missing image-gap reason in:\n{words}"));
        let tail = &words[pos..];
        let expected_pin = format!(
            "image_gaps_pinned_short.stk:26:9: exact_gap(c, d, 600): {} nm at the least (placed 600)",
            cd.least
        );
        assert!(
            tail.contains(&expected_pin),
            "{pdk}: missing `{expected_pin}` after image-gap reason in:\n{words}"
        );
        let expected_wide = format!(
            "The lowering widens the others itself, at the least: a to b {} nm",
            ab.least
        );
        assert!(
            tail.contains(&expected_wide),
            "{pdk}: missing `{expected_wide}` in:\n{words}"
        );
    }
}

pub fn run_free_image_gaps_placed_apart_stand_as_wide_as_the_widest(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("image_gaps_apart", pdk, false, recorded);
        let gaps = f.gaps();
        assert_eq!((gaps[0], gaps[3]), (2500, 2500), "{pdk}");
        assert_eq!(f.centroids_half_nm().len(), 1, "{pdk}");
    }
}

pub fn run_the_centroids_refusals_pair_points_of_their_rows() {
    for fixture in ["centroids_off_middle", "centroids_unlike"] {
        for pdk in PDKS {
            let mut placed = PlacedFixture::place(fixture, pdk, false);
            let expanded = placed.expand();
            let diagram_name = format!("{fixture}.stk");
            let said = draw_lowering::Said {
                block: "fixture",
                name: &diagram_name,
                path: placed.diagram_path.as_os_str(),
                script: false,
            };
            // Validate through production `draw_lowering::prepared_of` (which runs
            // `messages::graph_messages::check_graph`, requiring `about` and all
            // graph invariants matching Python's `graph_of_message`).
            let prepared =
                draw_lowering::prepared_of(&mut placed.drawing, &placed.inputs, &expanded, &said)
                    .unwrap_or_else(|r| {
                        panic!(
                            "{fixture} ({pdk}): prepared_of failed: {}",
                            r.failure.said()
                        )
                    });
            assert_eq!(prepared.graph.correspondences.len(), 1, "{fixture} ({pdk})");
            let mirror = &prepared.graph.correspondences[0];
            assert!(
                mirror.about.as_option().is_some(),
                "{fixture} ({pdk}): missing about on correspondence"
            );
            assert_eq!(
                mirror.transform.as_known(),
                Some(correspondence::Transform::MIRROR_Y),
                "{fixture} ({pdk})"
            );
            assert!(
                mirror.pairs.iter().any(|p| p.first != p.second),
                "{fixture} ({pdk}): no distinct pairs in {:?}",
                mirror.pairs
            );
        }
    }
}

pub fn run_the_joins_cuts_lower_at_their_vias(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("cuts", pdk, false, recorded);
        let vias: BTreeSet<&str> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) => Some(v.name.as_str()),
                _ => None,
            })
            .collect();
        let stmts = f.statements();
        let twos: Vec<&TwoCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::TwoCuts(t) => Some(t),
                _ => None,
            })
            .collect();
        let ones: Vec<&SingleCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::SingleCuts(sc) => Some(sc),
                _ => None,
            })
            .collect();
        assert_eq!(twos.len(), 1, "{pdk}: {twos:?}");
        assert_eq!(ones.len(), 1, "{pdk}: {ones:?}");
        let two = twos[0];
        let one = ones[0];
        assert_eq!(two.along, Axis::X, "{pdk}");
        assert_eq!(one.nets, vec!["tail"], "{pdk}");
        for v in two.at.iter().chain(&one.at) {
            assert!(vias.contains(v.as_str()), "{pdk}: {v} not in {vias:?}");
        }
        assert_eq!(f.drawing_single_cuts(), vec![one.clone()], "{pdk}");
    }
}

pub fn run_a_columns_cuts_on_a_rail_lower_with_a_width(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("via_cuts", pdk, false, recorded);
        let stmts = f.statements();
        let twos: Vec<&TwoCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::TwoCuts(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(twos.len(), 1, "{pdk}: {twos:?}");
        assert_eq!(twos[0].at, vec!["vss_col@ground"], "{pdk}");
        assert_eq!(twos[0].along, Axis::Y, "{pdk}");
        assert!(
            stmts.contains(&Stated::Widened(Widened {
                nets: vec!["tail".into()],
                nm: 500,
                layers: Vec::new(),
            })),
            "{pdk}: {stmts:?}"
        );
    }
}

pub fn run_a_straps_cuts_at_its_landing_on_a_rail_lower_there(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let single = "strap.vss.vss_left-ground/ground";
    let free = "strap.vss.ground-vss_right/ground";
    let two = "strap.vdd.top-vdd_right/top";
    for pdk in PDKS {
        let f = ok_lower("rail_landing_cuts", pdk, false, recorded);
        let stmts = f.statements();
        let ones: Vec<&SingleCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::SingleCuts(sc) => Some(sc),
                _ => None,
            })
            .collect();
        assert_eq!(ones.len(), 1, "{pdk}: {ones:?}");
        assert_eq!(ones[0].nets, vec!["vss"], "{pdk}");
        assert_eq!(ones[0].at, vec![single], "{pdk}");
        let twos: Vec<&TwoCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::TwoCuts(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(twos.len(), 1, "{pdk}: {twos:?}");
        assert_eq!(
            twos[0].at,
            vec![two, "vdd_right@strap.vdd.top-vdd_right"],
            "{pdk}"
        );
        assert_eq!(twos[0].along, Axis::X, "{pdk}");

        assert_eq!(cut_shapes(&f.drawn, single).len(), 1, "{pdk}");
        assert_eq!(cut_shapes(&f.drawn, free).len(), 2, "{pdk}");
        let two_cuts = cut_shapes(&f.drawn, two);
        assert_eq!(two_cuts.len(), 2, "{pdk}: {two_cuts:?}");
        assert_eq!(two_cuts[0].y0, two_cuts[1].y0, "{pdk}");
        assert_ne!(two_cuts[0].x0, two_cuts[1].x0, "{pdk}");
    }
}

pub fn run_a_no_end_pads_releases_the_rooms_at_the_vias_that_it_names(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("no_end_pads_at", "gf180mcuD", false, recorded);
    let kept: BTreeSet<&str> = f
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v))
                if v.name.starts_with("t_out.outn/") || v.name.starts_with("t_out.outp/") =>
            {
                Some(v.name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    let stmts = f.statements();
    let no_end_pads: Vec<_> = stmts
        .iter()
        .filter_map(|s| match s {
            Stated::Relaxation(r) if r.kind == Relaxed::NoEndPads => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(no_end_pads.len(), 1, "{no_end_pads:?}");
    let statement = no_end_pads[0];
    assert_eq!(statement.nets, vec!["outn", "outp", "tail"]);
    assert_eq!(statement.layers, vec!["m2"]);
    assert_eq!(
        statement.at,
        vec![
            "outn_end",
            "outp_end",
            "t_tail.tail/pair.tail.sd.4.via",
            "t_tail.tail/pair.tail.sd.5.via",
            "t_tail.tail/pair.tail.sd.6.via",
        ]
    );
    let at_set: BTreeSet<&str> = statement.at.iter().map(String::as_str).collect();

    let rooms: BTreeSet<&str> = f
        .drawn
        .end_rooms
        .iter()
        .filter_map(|owned| {
            let s = owned.shape.as_option()?;
            (s.layer == "m2").then_some(owned.owner.as_str())
        })
        .collect();
    assert!(rooms.is_disjoint(&at_set), "rooms={rooms:?}, at={at_set:?}");
    assert!(kept.is_subset(&rooms), "kept={kept:?}, rooms={rooms:?}");
}

pub fn run_a_spacing_and_a_width_lower_as_the_graph_holds_them(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("spacing", pdk, false, recorded);
        let labels: Vec<&str> = f.graph.spacings.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["spacing([\"outn\"], [\"tail\"], times = 2)"]);
        assert!(f.statements().contains(&Stated::Spaced(Spaced {
            a: vec!["outn".into()],
            b: vec!["tail".into()],
            times: 2,
        })));

        let f = ok_lower("width", pdk, false, recorded);
        let widths: Vec<(Vec<&str>, i64, Vec<&str>)> = f
            .graph
            .widths
            .iter()
            .map(|w| {
                (
                    w.nets.iter().map(String::as_str).collect(),
                    w.nm,
                    w.layers.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(widths, vec![(vec!["tail"], 600, vec!["m2"])], "{pdk}");
    }
}

pub fn run_rows_kept_clear_and_a_shielded_column_are_stated(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("clear", pdk, false, recorded);
        assert_eq!(
            f.statements(),
            vec![Stated::Cleared(Cleared {
                rows: vec!["pair".into(), "tail".into(), "ground".into()],
            })],
            "{pdk}"
        );
        let f = ok_lower("shield", pdk, false, recorded);
        assert_eq!(
            f.statements(),
            vec![Stated::Shielded(Shielded {
                net: "tail".into(),
                by: "vss".into(),
            })],
            "{pdk}"
        );
    }
}

pub fn run_what_the_rows_draw_by_is_stated_before_they_are_placed(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("least_spaces", pdk, false, recorded);
        let drawn_by = f.drawn_by();
        let stmts = f.statements();
        assert_eq!(drawn_by.len(), 1, "{pdk}: {drawn_by:?}");
        assert_eq!(stmts.len(), 1, "{pdk}: {stmts:?}");
        let Stated::Relaxation(poly) = &drawn_by[0] else {
            panic!("{pdk}: expected Relaxation, got {:?}", drawn_by[0]);
        };
        assert_eq!(poly.kind, Relaxed::LeastSpaces, "{pdk}");
        assert!(poly.nets.is_empty(), "{pdk}");
        assert_eq!(poly.layers, vec!["poly"], "{pdk}");

        let Stated::Relaxation(metal) = &stmts[0] else {
            panic!("{pdk}: expected Relaxation, got {:?}", stmts[0]);
        };
        assert_eq!(metal.kind, Relaxed::LeastSpaces, "{pdk}");
        assert_eq!(metal.nets, vec!["tail"], "{pdk}");
        assert_eq!(metal.layers, vec!["m2"], "{pdk}");

        let f = ok_lower("single_cuts", pdk, false, recorded);
        let drawn_by = f.drawn_by();
        assert_eq!(drawn_by.len(), 1, "{pdk}: {drawn_by:?}");
        let Stated::SingleCuts(single) = &drawn_by[0] else {
            panic!("{pdk}: expected SingleCuts, got {:?}", drawn_by[0]);
        };
        assert_eq!(f.drawing_single_cuts(), vec![single.clone()], "{pdk}");
        assert_eq!(
            f.statements(),
            vec![Stated::CutChoices(CutChoices {
                mode: Mode::Heuristic,
            })],
            "{pdk}"
        );
    }
}

pub fn run_the_abutting_edges_are_stated(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("abut", pdk, false, recorded);
        assert_eq!(
            f.drawing.own.abutting,
            BTreeSet::from([Edge::Top, Edge::Bottom]),
            "{pdk}"
        );
    }
}

pub fn run_a_contacts_cuts_name_the_via_that_a_column_rises_from(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cuts_shared", pdk, false, recorded);
        let stmts = f.statements();
        let ones: Vec<&SingleCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::SingleCuts(sc) => Some(sc),
                _ => None,
            })
            .collect();
        assert_eq!(ones.len(), 1, "{pdk}: {ones:?}");
        assert_eq!(ones[0].nets, vec!["tail"], "{pdk}");
        assert_eq!(ones[0].at, vec!["c@t_tail"], "{pdk}");
        assert_eq!(f.drawing_single_cuts(), vec![ones[0].clone()], "{pdk}");
    }
}

pub fn run_a_parts_cuts_lower_at_its_contacts_alone(recorded: &mut Vec<lowering::LoweringRequest>) {
    for pdk in PDKS {
        let f = ok_lower("part_cuts_lowered", pdk, true, recorded);
        let stmts = f.statements();
        let ones: Vec<&SingleCuts> = stmts
            .iter()
            .filter_map(|s| match s {
                Stated::SingleCuts(sc) => Some(sc),
                _ => None,
            })
            .collect();
        assert_eq!(ones.len(), 1, "{pdk}: {ones:?}");
        let one = ones[0];
        let vias: Vec<&str> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name.starts_with("t_tail.tail/") => {
                    Some(v.name.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(vias.len(), 2, "{pdk}: {vias:?}");
        assert_eq!(one.nets, vec!["tail"], "{pdk}");
        assert_eq!(one.at.len(), 1, "{pdk}: {:?}", one.at);
        let single = one.at[0].as_str();
        let others: Vec<&str> = vias.iter().copied().filter(|&v| v != single).collect();
        assert_eq!(others.len(), 1, "{pdk}: {others:?}");
        let other = others[0];
        assert_eq!(f.drawing_single_cuts(), vec![one.clone()], "{pdk}");

        let single_cuts = cut_shapes(&f.drawn, single);
        let other_cuts = cut_shapes(&f.drawn, other);
        assert_eq!(single_cuts.len(), 1, "{pdk}: {single_cuts:?}");
        assert_eq!(other_cuts.len(), 2, "{pdk}: {other_cuts:?}");
        assert!(
            single_cuts[0].x0 < other_cuts[0].x0,
            "{pdk}: {} >= {}",
            single_cuts[0].x0,
            other_cuts[0].x0
        );
    }
}
