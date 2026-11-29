//! Next 35 cells, `most_gap` and `unordered` tests ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (MR E4;
//! `proposals/layout_in_rust.md`, step 17).
//!
//! All 34 lowering cases whose requests come exclusively from production
//! `draw_lowering::lowered` are listed in `cases()`, as E4's parity gate held them;
//! the 1 pure expand-step stdout test (`cells_layers` unimaged pins via
//! production `stick_steps`) runs in `expansion_e4_test` and sends no lowering
//! requests.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;

use buffa::MessageField;
use geometry::Rect;
use graph_rust_proto::ledare::routing::{node, segment};
use lowering_rust_proto::ledare::lowering;

use crate::{
    EXPANSION_PDKS, LoweredFixture, PDKS, PlacedFixture, fixture_path, runfile, unlocated_words,
};

const PREFIX: &str = "ledare.layout.stick.expansion.lowered_test.LoweredTest.";

type CaseEntry = (&'static str, fn(&mut Vec<lowering::LoweringRequest>));

/// All 34 E4 lowering cases whose requests are captured from production
/// `draw_lowering::lowered`, in Python definition order.
const PARITY_CASES: &[CaseEntry] = &[
    (
        "test_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued",
        run_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued,
    ),
    (
        "test_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone",
        run_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone,
    ),
    (
        "test_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin",
        run_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin,
    ),
    (
        "test_a_column_unordered_against_its_pins_row_lowers_on_the_pin",
        run_a_column_unordered_against_its_pins_row_lowers_on_the_pin,
    ),
    (
        "test_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places",
        run_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places,
    ),
    (
        "test_a_most_gap_draws_two_columns_nearer",
        run_a_most_gap_draws_two_columns_nearer,
    ),
    (
        "test_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal",
        run_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal,
    ),
    (
        "test_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point",
        run_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point,
    ),
    (
        "test_two_columns_on_one_pin_take_no_order",
        run_two_columns_on_one_pin_take_no_order,
    ),
    (
        "test_a_via_on_one_pin_and_a_pin_alone_take_an_order",
        run_a_via_on_one_pin_and_a_pin_alone_take_an_order,
    ),
    (
        "test_a_straps_stops_take_no_order_of_their_own",
        run_a_straps_stops_take_no_order_of_their_own,
    ),
    (
        "test_two_columns_on_two_pins_alone_take_the_cells_order",
        run_two_columns_on_two_pins_alone_take_the_cells_order,
    ),
    (
        "test_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal",
        run_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal,
    ),
    (
        "test_a_most_gap_moves_a_pins_point_along_its_terminal",
        run_a_most_gap_moves_a_pins_point_along_its_terminal,
    ),
    (
        "test_a_most_gap_that_cant_hold_is_the_solves_conflict_naming_it",
        run_a_most_gap_that_cant_hold_is_the_solves_conflict_naming_it,
    ),
    (
        "test_one_most_gap_holds_its_columns_images_too",
        run_one_most_gap_holds_its_columns_images_too,
    ),
    (
        "test_a_most_gap_that_the_layout_meets_draws_the_same_cell",
        run_a_most_gap_that_the_layout_meets_draws_the_same_cell,
    ),
    (
        "test_two_columns_on_one_cells_pin_lower_within_it",
        run_two_columns_on_one_cells_pin_lower_within_it,
    ),
    (
        "test_two_columns_on_a_short_cells_pin_lower_as_one_conductor",
        run_two_columns_on_a_short_cells_pin_lower_as_one_conductor,
    ),
    (
        "test_columns_on_mirrored_cells_pins_lower_at_mirror_places",
        run_columns_on_mirrored_cells_pins_lower_at_mirror_places,
    ),
    (
        "test_a_column_wider_than_the_pin_that_it_stands_on_is_refused",
        run_a_column_wider_than_the_pin_that_it_stands_on_is_refused,
    ),
    (
        "test_a_rails_continuation_stops_at_a_terminal_on_its_metal",
        run_a_rails_continuation_stops_at_a_terminal_on_its_metal,
    ),
    (
        "test_a_column_continues_a_cells_upright_rail_at_its_width",
        run_a_column_continues_a_cells_upright_rail_at_its_width,
    ),
    (
        "test_a_piece_between_two_upright_rails_continues_the_lower_one",
        run_a_piece_between_two_upright_rails_continues_the_lower_one,
    ),
    (
        "test_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses",
        run_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses,
    ),
    (
        "test_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it",
        run_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it,
    ),
    (
        "test_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them",
        run_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them,
    ),
    (
        "test_a_column_unordered_against_rows_of_cells_lowers_over_them",
        run_a_column_unordered_against_rows_of_cells_lowers_over_them,
    ),
    (
        "test_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_stands_beside",
        run_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_stands_beside,
    ),
    (
        "test_a_column_that_over_fixes_across_a_cells_reserved_metal_is_refused",
        run_a_column_that_over_fixes_across_a_cells_reserved_metal_is_refused,
    ),
    (
        "test_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row",
        run_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row,
    ),
    (
        "test_rails_continued_across_the_seam_between_two_cells_lower_on_sky130A",
        run_rails_continued_across_the_seam_between_two_cells_lower_on_sky130a,
    ),
    (
        "test_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end",
        run_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end,
    ),
    (
        "test_a_track_over_metal_that_a_child_fills_is_kept_off_it",
        run_a_track_over_metal_that_a_child_fills_is_kept_off_it,
    ),
];

/// All 34 E4 drawer-captured lowering cases by full Python test ID.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    PARITY_CASES
        .iter()
        .map(|&(name, run)| {
            let mut reqs = Vec::new();
            run(&mut reqs);
            let id: &'static str = Box::leak(format!("{PREFIX}{name}").into_boxed_str());
            (id, reqs)
        })
        .collect()
}

fn ok_lower(
    fixture: &str,
    pdk: &str,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, false, recorded).unwrap_or_else(|err| {
        panic!(
            "{fixture} ({pdk}) unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    })
}

fn pin_source_of<'a>(
    graph: &'a graph_rust_proto::ledare::routing::Graph,
    segment_name: &str,
) -> &'a str {
    let segs: Vec<_> = graph
        .segments
        .iter()
        .filter(|s| s.name == segment_name)
        .collect();
    let [seg] = segs.as_slice() else {
        panic!("expected one segment {segment_name}, got {}", segs.len());
    };
    let pins: Vec<_> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Pin(p)) if p.name == seg.start => Some(p.source.as_str()),
            _ => None,
        })
        .collect();
    let [source] = pins.as_slice() else {
        panic!(
            "expected one Pin node for start {} of {segment_name}, got {pins:?}",
            seg.start
        );
    };
    source
}

fn direction_name(dir: Option<segment::Direction>) -> &'static str {
    match dir {
        Some(segment::Direction::RIGHT) => "right",
        Some(segment::Direction::LEFT) => "left",
        Some(segment::Direction::UP) => "up",
        Some(segment::Direction::DOWN) => "down",
        _ => "unspecified",
    }
}

pub fn run_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_lowered", "gf180mcuD", recorded);
    let mut instances: Vec<&str> = f
        .drawing
        .cell
        .placements
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    instances.sort_unstable();
    assert_eq!(instances, vec!["X1", "X2"]);
    let bound = cell_tree::rect(f.objects()["row.stages"].rect.as_option());
    for net in ["vss", "vdd"] {
        let wire = format!("t_{net}.{net}");
        let first = f.pin_rect(&format!("stages.X1.{net}"));
        let second = f.pin_rect(&format!("stages.X2.{net}"));
        let across = first.y1 - first.y0;
        let left = f.shape_box(&format!("{wire}/stages.X1.{net}.left_end-left"), "m1");
        assert_eq!(
            (left.y0, left.y1, left.x1),
            (first.y0, first.y1, first.x0 + across),
            "{net} left continuation"
        );
        assert!(left.x0 <= bound.x0, "{net} left {left} vs bound {bound}");
        let between = f.shape_box(
            &format!("{wire}/stages.X1.{net}.right_end-stages.X2.{net}.left_end"),
            "m1",
        );
        assert_eq!(
            (between.y0, between.y1, between.x0),
            (first.y0, first.y1, first.x1 - across),
            "{net} between continuation"
        );
        assert!(
            between.x1 > second.x0,
            "{net} between {between} vs second {second}"
        );
        let right = f.shape_box(&format!("{wire}/stages.X2.{net}.right_end-right"), "m1");
        assert_eq!(
            (right.y0, right.y1, right.x0),
            (second.y0, second.y1, second.x1 - across),
            "{net} right continuation"
        );
        assert!(right.x1 >= bound.x1, "{net} right {right} vs bound {bound}");
    }
    let mut counts = Vec::new();
    for pin in ["stages.X1.y.0", "stages.X1.y.1", "stages.X2.a"] {
        let owner = format!("t_mid.mid/{pin}.via");
        let cuts: Vec<Rect> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner == owner && s.layer == "via3").then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert!(!cuts.is_empty(), "{pin}: no via3 cuts");
        let r = f.pin_rect(pin);
        for cut in &cuts {
            assert!(
                r.x0 <= cut.x0 && cut.x1 <= r.x1 && r.y0 <= cut.y0 && cut.y1 <= r.y1,
                "{pin}'s cut {cut} within {r}"
            );
        }
        counts.push(cuts.len());
    }
    assert!(counts.contains(&2), "expected 2-cut via in {counts:?}");
    assert!(
        f.graph.segments.iter().any(|s| s.continues),
        "expected continuing segments"
    );
}

pub fn run_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_layers", "gf180mcuD", recorded);
    let [held] = f.graph.correspondences.as_slice() else {
        panic!(
            "expected 1 correspondence, got {:?}",
            f.graph.correspondences
        );
    };
    let about = held.about.as_option().expect("correspondence about");
    assert_eq!(
        BTreeSet::from([about.first.as_str(), about.second.as_str()]),
        BTreeSet::from(["lone.X7.l", "lone.X7.r"])
    );
    let paired: BTreeSet<&str> = held
        .pairs
        .iter()
        .flat_map(|p| [p.first.as_str(), p.second.as_str()])
        .collect();
    assert!(
        !paired
            .iter()
            .any(|n| n.starts_with("strap.inp") || n.starts_with("strap.inn")),
        "inp/inn straps must not be paired: {paired:?}"
    );
    assert!(paired.contains("strap.outp.co-lone/lone.X7.l.via"));
    let l = f.pin_rect("lone.X7.l");
    let r = f.pin_rect("lone.X7.r");
    let at = f.points();
    let ci = at["ci@strap.inp.ci-lone"];
    let cq = at["cq@strap.inn.lone-cq"];
    assert_eq!(ci.0 + cq.0, l.x0 + r.x1);
    assert_eq!(ci.1, cq.1);
}

pub fn run_the_expand_step_prints_the_cells_pins_that_have_no_image() {
    let placed = PlacedFixture::place("cells_layers", "gf180mcuD", false);
    let work = &placed.work.0;
    let expanded_out = work.join("step_expanded.binpb");
    let text_out = work.join("step_expanded.txt");
    let argv: Vec<OsString> = vec![
        "expand".into(),
        "--block=//fixture".into(),
        "--variant=fixture".into(),
        "--pdk=gf180mcuD".into(),
        format!(
            "--descriptors={}",
            runfile("EXPANSION_DESCRIPTORS").display()
        )
        .into(),
        format!("--pdks={EXPANSION_PDKS}").into(),
        format!(
            "--parameters-text={}",
            work.join("parameters.txtpb").display()
        )
        .into(),
        format!("--parameters={}", work.join("parameters.binpb").display()).into(),
        format!("--circuit-in={}", work.join("circuit.binpb").display()).into(),
        format!("--pdk-descriptor={}", work.join("pdk.binpb").display()).into(),
        format!("--diagram={}", placed.diagram_path.display()).into(),
        format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()).into(),
        format!("--images={}", work.join("images.binpb").display()).into(),
        format!("--stick-expand={}", runfile("STICK_EXPAND").display()).into(),
        format!("--rows={}", placed.rows_path.display()).into(),
        format!("--output={}", expanded_out.display()).into(),
        format!("--text={}", text_out.display()).into(),
    ];
    let mut out = Vec::new();
    let mut err = Vec::new();
    let status = stick_steps::run(&argv, &mut out, &mut err);
    let stdout = String::from_utf8(out).expect("utf8 stdout");
    let stderr = String::from_utf8(err).expect("utf8 stderr");
    assert_eq!(status, 0, "stick_steps expand failed:\n{stdout}\n{stderr}");
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
    assert!(expanded_out.exists(), "expanded.binpb not written");

    let text = std::fs::read_to_string(fixture_path("cells_layers")).expect("cells_layers.stk");
    let lines: Vec<usize> = text
        .lines()
        .enumerate()
        .filter_map(|(i, line)| line.contains("mirror_x(").then_some(i + 1))
        .collect();
    let [line] = lines.as_slice() else {
        panic!("expected one mirror_x( line in cells_layers.stk, got {lines:?}");
    };
    let want_stdout = format!(
        "\
The cells' pins that no symmetry statement gives an image:
cells_layers.stk:19:30: X7's pin q, of \"inn\", in `lone` has no image under the symmetry statement at line {line} that compares it, as the rows place it (in fixture on gf180mcuD)
                strap(\"inn\", contacts(lone, \"inn\"), cq, layer = \"m4\"),
                             ^^^^^^^^^^^^^^^^^^^^^
cells_layers.stk:16:34: X7's pin p, of \"inp\", in `lone` has no image under the symmetry statement at line {line} that compares it, as the rows place it (in fixture on gf180mcuD)
                strap(\"inp\", ci, contacts(lone, \"inp\"), layer = \"m4\"),
                                 ^^^^^^^^^^^^^^^^^^^^^
"
    );
    assert_eq!(stdout, want_stdout);
    assert!(!stdout.contains("pin l,"), "{stdout}");
}

pub fn run_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_flush", "sky130A", recorded);
    assert!(
        !f.graph
            .orders
            .iter()
            .any(|o| o.items.iter().any(|i| i == "row.strips")),
        "unexpected row.strips order: {:?}",
        f.graph.orders
    );
    let pin = f.pin_rect("strips.XV.s");
    let r = f.shape_box("up/strips-top", "m3");
    assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({r}, {pin})");
    assert!(r.y0 < pin.y1, "({r}, {pin})");
    let fill_layers: Vec<&str> = f
        .inputs
        .tech
        .pdk()
        .verification
        .as_option()
        .and_then(|v| v.fill.as_option())
        .map(|fill| fill.layers.iter().map(|l| l.layer.as_str()).collect())
        .unwrap_or_default();
    assert!(fill_layers.contains(&"m3"), "fill layers: {fill_layers:?}");
    assert_eq!(f.over_reserved(), Vec::<String>::new());

    // The same column beside the pin, over XV's inside.
    let beside = Rect::new(pin.x1, r.y0, pin.x1 + r.x1 - r.x0, r.y1);
    f.drawing.cell.shapes.push(cell_rust_proto::ledare::Shape {
        layer: "m3".into(),
        net: "vss".into(),
        rect: MessageField::some(cell_rust_proto::ledare::Rect {
            x0: beside.x0,
            y0: beside.y0,
            x1: beside.x1,
            y1: beside.y1,
            ..Default::default()
        }),
        ..Default::default()
    });
    let problems = f.over_reserved();
    let [refused] = problems.as_slice() else {
        panic!("expected 1 over_reserved problem, got {problems:?}");
    };
    assert_eq!(
        refused,
        "m3 at (0.2, 0)-(0.5, 2.4) um is over XV (strip_5e64a141ef2b), whose own fill is on m3: \
         route over a block on a layer that it leaves open (Layout.leave_open)"
    );
}

pub fn run_a_column_unordered_against_its_pins_row_lowers_on_the_pin(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_flush_unordered", "sky130A", recorded);
    assert!(
        !f.graph
            .orders
            .iter()
            .any(|o| o.items.iter().any(|i| i == "row.strips")),
        "unexpected row.strips order: {:?}",
        f.graph.orders
    );
    assert!(f.graph.withins.is_empty(), "{:?}", f.graph.withins);
    let pin = f.pin_rect("strips.XV.s");
    let r = f.shape_box("up/strips-top", "m3");
    assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({r}, {pin})");
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_half_turn_unordered", "gf180mcuD", recorded);
    let withins: Vec<(&str, &str)> = f
        .graph
        .withins
        .iter()
        .map(|w| (w.item.split('/').next().unwrap(), w.object.as_str()))
        .collect();
    assert_eq!(withins, vec![("b", "row.upper"), ("a", "row.lower")]);
    for o in &f.graph.orders {
        assert!(
            !(o.items.iter().any(|i| i == "row.upper")
                && o.items.iter().any(|i| i.starts_with("a/"))),
            "unexpected order of a against row.upper: {o:?}"
        );
        assert!(
            !(o.items.iter().any(|i| i == "row.lower")
                && o.items.iter().any(|i| i.starts_with("b/"))),
            "unexpected order of b against row.lower: {o:?}"
        );
    }
    let xs = f.pin_rect("upper.XV.h");
    let xu = f.pin_rect("lower.XW.h");
    let at = f.points();
    let a = at["a@t_up"];
    let b = at["b@t_low"];
    assert_eq!(a.0 + b.0, (xs.x0 + xs.x1 + xu.x0 + xu.x1).div_euclid(2));
    assert_eq!(a.1 + b.1, (xs.y0 + xs.y1 + xu.y0 + xu.y1).div_euclid(2));
    assert!(xs.x0 <= a.0 && a.0 <= xs.x1 && xu.x0 <= b.0 && b.0 <= xu.x1);
}

pub fn run_a_most_gap_draws_two_columns_nearer(recorded: &mut Vec<lowering::LoweringRequest>) {
    for (pdk, out_most, in_most) in [("gf180mcuD", 900_i64, 900_i64), ("sky130A", 700, 700)] {
        let free_f = ok_lower("most_gap_free", pdk, recorded);
        let free = free_f.points();
        let tight_f = ok_lower("most_gap_tight", pdk, recorded);
        let tight = tight_f.points();
        let names: BTreeSet<&str> = tight_f
            .graph
            .distances
            .iter()
            .map(|d| {
                d.label
                    .split('(')
                    .nth(1)
                    .expect("distance label (")
                    .split(',')
                    .next()
                    .expect("distance label first")
            })
            .collect();
        assert_eq!(names, BTreeSet::from(["outp_step", "inp_step"]), "{pdk}");
        for (a, b, most) in [
            ("outp_step.top", "outn_step.top", out_most),
            ("inp_step.bottom", "inn_step.bottom", in_most),
        ] {
            assert!((free[a].0 - free[b].0).abs() > most, "{pdk} free {a}/{b}");
            assert!(
                (tight[a].0 - tight[b].0).abs() <= most,
                "{pdk} tight {a}/{b}"
            );
        }
    }
}

pub fn run_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_order_pin", pdk, recorded);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_of(b_left, up)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_of(b_left, up), got {matching:?}");
        };
        let [_, second] = order.items.as_slice() else {
            panic!("{pdk}: expected 2 order items, got {:?}", order.items);
        };
        assert_eq!(second, "native.strips.X1.a", "{pdk}");
        let pin = f.pin_rect("strips.X1.a");
        let r = f.shape_box("b_left/strips-top", "m3");
        assert!(r.x1 < pin.x0, "{pdk}: {r} vs {pin}");
    }
}

pub fn run_a_most_gap_holds_a_column_on_a_pin_alone_by_the_pins_point(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let expected_refusals = [
        (
            "gf180mcuD",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.09 um:
  up@strap.bias.b_left-up: native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.86 um
  most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_of(b_left, up): b_left/strips-top left of native.strips.X1.a on m3: b_left@strap.bias.b_left-up.x <= -1.45 um",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.09 um:
  up@strap.bias.b_left-up (cells_most_gap_pin_tight.stk:19:40): native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.86 um
  most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top (cells_most_gap_pin_tight.stk:10:17) at most 500 nm left of up@strap.bias.b_left-up (cells_most_gap_pin_tight.stk:19:40), by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_of(b_left, up): b_left/strips-top (cells_most_gap_pin_tight.stk:10:17) left of native.strips.X1.a (cells_most_gap_pin_tight.stk:16:17) on m3: b_left@strap.bias.b_left-up.x <= -1.45 um
Where the diagram writes them:
cells_most_gap_pin_tight.stk:19:40: up@strap.bias.b_left-up: the pin of `up` on one of `strips`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(\"bias\", b_left, [contacts(strips, \"bias\"), up], layer = \"m3\"),
                                       ^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:10:17: b_left/strips-top: a piece of `b_left`
                b_left := column(\"bias\", to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:24:9: most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): the bound of `up` and `b_left` at most 500 nm apart, as the statement writes it
        most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:16:17: native.strips.X1.a: the support of one of `strips`'s pins of \"bias\", as the rows place it
                strips := cells(\"X1\"),
                ^^^^^^^^^^^^^^^^^^^^^",
        ),
        (
            "sky130A",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.1 um:
  up@strap.bias.b_left-up: native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.85 um
  most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_of(b_left, up): b_left/strips-top left of native.strips.X1.a on m3: b_left@strap.bias.b_left-up.x <= -1.45 um",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.1 um:
  up@strap.bias.b_left-up (cells_most_gap_pin_tight.stk:19:40): native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.85 um
  most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top (cells_most_gap_pin_tight.stk:10:17) at most 500 nm left of up@strap.bias.b_left-up (cells_most_gap_pin_tight.stk:19:40), by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_of(b_left, up): b_left/strips-top (cells_most_gap_pin_tight.stk:10:17) left of native.strips.X1.a (cells_most_gap_pin_tight.stk:16:17) on m3: b_left@strap.bias.b_left-up.x <= -1.45 um
Where the diagram writes them:
cells_most_gap_pin_tight.stk:19:40: up@strap.bias.b_left-up: the pin of `up` on one of `strips`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(\"bias\", b_left, [contacts(strips, \"bias\"), up], layer = \"m3\"),
                                       ^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:10:17: b_left/strips-top: a piece of `b_left`
                b_left := column(\"bias\", to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:24:9: most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): the bound of `up` and `b_left` at most 500 nm apart, as the statement writes it
        most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_most_gap_pin_tight.stk:16:17: native.strips.X1.a: the support of one of `strips`'s pins of \"bias\", as the rows place it
                strips := cells(\"X1\"),
                ^^^^^^^^^^^^^^^^^^^^^",
        ),
    ];
    for (pdk, want_unlocated, want_located) in expected_refusals {
        let free_f = ok_lower("cells_order_pin", pdk, recorded);
        let free: BTreeMap<&str, (i64, i64)> = free_f.points().into_iter().collect();
        let mut free_shapes: Vec<(&str, &str, Rect)> = free_f
            .drawn
            .shapes
            .iter()
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                (
                    o.owner.as_str(),
                    s.layer.as_str(),
                    cell_tree::rect(s.rect.as_option()),
                )
            })
            .collect();
        free_shapes.sort();

        let held_f = ok_lower("cells_most_gap_pin", pdk, recorded);
        let [distance] = held_f.graph.distances.as_slice() else {
            panic!(
                "{pdk}: expected 1 distance, got {:?}",
                held_f.graph.distances
            );
        };
        assert_eq!(distance.first, "up@strap.bias.b_left-up", "{pdk}");
        let held: BTreeMap<&str, (i64, i64)> = held_f.points().into_iter().collect();
        assert_eq!(held, free, "{pdk}");
        let mut held_shapes: Vec<(&str, &str, Rect)> = held_f
            .drawn
            .shapes
            .iter()
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                (
                    o.owner.as_str(),
                    s.layer.as_str(),
                    cell_tree::rect(s.rect.as_option()),
                )
            })
            .collect();
        held_shapes.sort();
        assert_eq!(held_shapes, free_shapes, "{pdk}");
        let up = held["up@strap.bias.b_left-up"];
        let left = held["b_left.top"];
        assert!((up.0 - left.0).abs() <= 600, "{pdk}: {up:?} vs {left:?}");

        let err = LoweredFixture::lower("cells_most_gap_pin_tight", pdk, false, recorded)
            .err()
            .unwrap_or_else(|| panic!("cells_most_gap_pin_tight ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!("{pdk}: expected Refused, got {:?}", err.refusal.failure);
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .expect("structured lowering failure");
        let Some(lowering::failure::Failure::Conflict(cf)) = &failure.failure else {
            panic!("{pdk}: expected Conflict, got {failure:?}");
        };
        let conflict = cf.conflict.as_option().expect("conflict payload");
        let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
        assert_eq!(
            reasons,
            vec![
                "up@strap.bias.b_left-up: native m3 pin window lower x",
                "most_gap(up, b_left, 500, why = \"a column on a cell's pin alone\"): \
                 b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points",
                "left_of(b_left, up): b_left/strips-top left of native.strips.X1.a on m3",
            ],
            "{pdk}"
        );
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, want_located, "{pdk}");
    }
}

pub fn run_two_columns_on_one_pin_take_no_order(recorded: &mut Vec<lowering::LoweringRequest>) {
    for fixture in ["cells_order_pin_shared", "cells_order_pin_shared_reversed"] {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, recorded);
            let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
            assert!(!labels.contains("left_of(up, down)"), "{fixture} ({pdk})");
            assert!(!labels.contains("left_of(down, up)"), "{fixture} ({pdk})");
            assert!(
                labels.contains("left_of(b_left, up)") && labels.contains("left_of(b_left, down)"),
                "{fixture} ({pdk}): {labels:?}"
            );
        }
    }
}

pub fn run_a_via_on_one_pin_and_a_pin_alone_take_an_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_twin_mixed", pdk, recorded);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_of(col_p, col_q)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_of(col_p, col_q), got {matching:?}");
        };
        let [first, second] = order.items.as_slice() else {
            panic!("{pdk}: expected 2 order items, got {:?}", order.items);
        };
        assert_eq!(second, "native.strips.X7.q", "{pdk}");
        assert_eq!(order.layers, vec!["m3"], "{pdk}");
        let vias: Vec<_> = f
            .graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(v)) if v.name == *first => Some(v),
                _ => None,
            })
            .collect();
        let [via] = vias.as_slice() else {
            panic!("{pdk}: expected 1 Via {first}, got {vias:?}");
        };
        assert_eq!(
            (via.bottom.as_str(), via.top.as_str(), via.at.as_deref()),
            ("m2", "m3", Some("strips.X7.p")),
            "{pdk}"
        );
    }
}

pub fn run_a_straps_stops_take_no_order_of_their_own(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_order_pin_via", pdk, recorded);
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_of(b_left, up)"),
            "{pdk}: {:?}",
            f.graph.orders
        );
    }
}

pub fn run_two_columns_on_two_pins_alone_take_the_cells_order(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for fixture in ["cells_twin_columns", "cells_twin_columns_turned"] {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk, recorded);
            let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
            assert!(
                !labels.contains("left_of(col_l, col_r)"),
                "{fixture} ({pdk})"
            );
        }
    }
}

pub fn run_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_pin_terminal", pdk, recorded);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_of(up, in_col)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_of(up, in_col), got {matching:?}");
        };
        let [first, _] = order.items.as_slice() else {
            panic!("{pdk}: expected 2 order items, got {:?}", order.items);
        };
        assert_eq!(first, "native.strips.XK.p", "{pdk}");
        let pin = f.pin_rect("strips.XK.p");
        let landing = f.points()["up@strap.bias.b_left-up"].0;
        assert!(
            landing < (pin.x0 + pin.x1).div_euclid(2),
            "{pdk}: {landing} vs {pin}"
        );
        let r = f.shape_box("in_col/bottom-t", "m3");
        assert!(r.x0 > pin.x1, "{pdk}: {r} vs {pin}");
    }
}

pub fn run_a_most_gap_moves_a_pins_point_along_its_terminal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let free_f = ok_lower("cells_pin_wide", pdk, recorded);
        let free = free_f.points();
        let held_f = ok_lower("cells_pin_wide_gap", pdk, recorded);
        let [distance] = held_f.graph.distances.as_slice() else {
            panic!(
                "{pdk}: expected 1 distance, got {:?}",
                held_f.graph.distances
            );
        };
        let up = "up@strap.bias.b_left-b_right";
        assert_eq!(distance.first, up, "{pdk}");
        let pin = held_f.pin_rect("strips.X1.a");
        let held = held_f.points();
        let right = held["b_right.top"].0;
        assert!(free["b_right.top"].0 - free[up].0 > 1300, "{pdk}");
        assert_ne!(held[up].0, free[up].0, "{pdk}");
        assert!(right - held[up].0 <= 1300, "{pdk}");
        assert!(
            pin.x0 <= held[up].0 && held[up].0 <= pin.x1,
            "{pdk}: {:?} vs {pin}",
            held[up]
        );
    }
}

pub fn run_a_most_gap_that_cant_hold_is_the_solves_conflict_naming_it(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let err = LoweredFixture::lower("most_gap_conflict", "sky130A", false, recorded)
        .err()
        .expect("most_gap_conflict (sky130A) must be refused");
    let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
        panic!("expected Refused, got {:?}", err.refusal.failure);
    };
    let lowering_refusal = err
        .refusal
        .lowering
        .as_deref()
        .expect("missing structured lowering refusal");
    let failure = lowering_refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let Some(lowering::failure::Failure::Conflict(cf)) = &failure.failure else {
        panic!("expected Conflict, got {failure:?}");
    };
    let conflict = cf.conflict.as_option().expect("conflict payload");
    let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(
        reasons,
        vec![
            "left_of(outp_step, outn_step): outp_step@t_out left of outn_step@t_out on m3",
            "most_gap(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): \
             outp_step/t_out-top at most 340 nm left of outn_step/t_out-top, by their points",
        ]
    );
    let want_unlocated = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.29 um:
  left_of(outp_step, outn_step): outp_step@t_out left of outn_step@t_out on m3: outn_step@t_out.x >= outp_step@t_out.x + 0.63 um
  most_gap(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): outp_step/t_out-top at most 340 nm left of outn_step/t_out-top, by their points: outp_step@t_out.x >= outn_step@t_out.x - 0.34 um";
    let want_located = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.29 um:
  left_of(outp_step, outn_step): outp_step@t_out (most_gap_conflict.stk:19:58) left of outn_step@t_out (most_gap_conflict.stk:20:34) on m3: outn_step@t_out.x >= outp_step@t_out.x + 0.63 um
  most_gap(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): outp_step/t_out-top (most_gap_conflict.stk:11:17) at most 340 nm left of outn_step/t_out-top (most_gap_conflict.stk:12:17), by their points: outp_step@t_out.x >= outn_step@t_out.x - 0.34 um
Where the diagram writes them:
most_gap_conflict.stk:19:58: outp_step@t_out: the via where `outp_step` joins the wire of \"outp\" on `t_out`
                    wire(\"outp\", contacts(wide, \"outp\"), outp_step, layer = \"m3\"),
                                                         ^^^^^^^^^
most_gap_conflict.stk:20:34: outn_step@t_out: the via where `outn_step` joins the wire of \"outn\" on `t_out`
                    wire(\"outn\", outn_step, contacts(wide, \"outn\"), layer = \"m3\"),
                                 ^^^^^^^^^
most_gap_conflict.stk:11:17: outp_step/t_out-top: a piece of `outp_step`
                outp_step := column(\"outp\", layer = \"m2\", width = out_width, to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
most_gap_conflict.stk:12:17: outn_step/t_out-top: a piece of `outn_step`
                outn_step := column(\"outn\", layer = \"m2\", width = out_width, to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
most_gap_conflict.stk:33:9: most_gap(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): the bound of `outp_step` and `outn_step` at most 340 nm apart, as the statement writes it
        most_gap(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^";
    assert_eq!(unlocated_words(lowering_refusal), want_unlocated);
    assert_eq!(words, want_located);
}

pub fn run_one_most_gap_holds_its_columns_images_too(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let free_f = ok_lower("most_gap_mirrored_free", pdk, recorded);
        let free = free_f.points();
        let held_f = ok_lower("most_gap_mirrored", pdk, recorded);
        let at = held_f.points();
        assert_eq!(held_f.graph.distances.len(), 1, "{pdk}");
        for (a, b) in [
            ("outp_step.top", "inp_step.bottom"),
            ("outn_step.top", "inn_step.bottom"),
        ] {
            assert!((free[a].0 - free[b].0).abs() > 340, "{pdk} free {a}/{b}");
            assert!((at[a].0 - at[b].0).abs() <= 340, "{pdk} held {a}/{b}");
        }
    }
}

pub fn run_a_most_gap_that_the_layout_meets_draws_the_same_cell(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let free_f = ok_lower("most_gap_free", pdk, recorded);
        let free: BTreeMap<&str, (i64, i64)> = free_f.points().into_iter().collect();
        let mut free_shapes: Vec<(&str, i64, i64, i64, i64, &str)> = free_f
            .drawn
            .shapes
            .iter()
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                let r = cell_tree::rect(s.rect.as_option());
                (s.layer.as_str(), r.x0, r.y0, r.x1, r.y1, s.net.as_str())
            })
            .collect();
        free_shapes.sort();

        let loose_f = ok_lower("most_gap_loose", pdk, recorded);
        let loose: BTreeMap<&str, (i64, i64)> = loose_f.points().into_iter().collect();
        let mut loose_shapes: Vec<(&str, i64, i64, i64, i64, &str)> = loose_f
            .drawn
            .shapes
            .iter()
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                let r = cell_tree::rect(s.rect.as_option());
                (s.layer.as_str(), r.x0, r.y0, r.x1, r.y1, s.net.as_str())
            })
            .collect();
        loose_shapes.sort();

        assert_eq!(free, loose, "{pdk}");
        assert_eq!(free_shapes, loose_shapes, "{pdk}");
    }
}

pub fn run_two_columns_on_one_cells_pin_lower_within_it(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_flush_both", "sky130A", recorded);
    let pin = f.pin_rect("strips.XV.s");
    for piece in ["up/strips-top", "down/bottom-strips"] {
        let r = f.shape_box(piece, "m3");
        assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({piece}, {r}, {pin})");
    }
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_two_columns_on_a_short_cells_pin_lower_as_one_conductor(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_flush_both_open", "sky130A", recorded);
    let pin = f.pin_rect("lone.X7.l");
    let up = f.shape_box("up/lone-top", "m3");
    let down = f.shape_box("down/bottom-lone", "m3");
    for (piece, r) in [("up/lone-top", up), ("down/bottom-lone", down)] {
        assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({piece}, {r}, {pin})");
    }
    assert!(up.y0 - down.y1 < 300, "up={up}, down={down}");
}

pub fn run_columns_on_mirrored_cells_pins_lower_at_mirror_places(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_flush_pair", "sky130A", recorded);
    let left = "up_left@strap.vss.strips.left-up_left";
    let right = "up_right@strap.vss.strips.right-up_right";
    let [held] = f.graph.correspondences.as_slice() else {
        panic!(
            "expected 1 correspondence, got {:?}",
            f.graph.correspondences
        );
    };
    let about = held.about.as_option().expect("correspondence about");
    assert_eq!(
        BTreeSet::from([about.first.as_str(), about.second.as_str()]),
        BTreeSet::from([left, right])
    );
    let a = f.pin_rect("strips.XS.s");
    let b = f.pin_rect("strips.XU.s");
    let at = f.points();
    assert_eq!(at[left].0 + at[right].0, a.x0 + b.x1);
    assert_eq!(at[left].1, at[right].1);
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_a_column_wider_than_the_pin_that_it_stands_on_is_refused(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let err = LoweredFixture::lower("cells_flush_wide", "sky130A", false, recorded)
        .err()
        .expect("cells_flush_wide (sky130A) must be refused");
    let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
        panic!("expected Refused, got {:?}", err.refusal.failure);
    };
    let lowering_refusal = err
        .refusal
        .lowering
        .as_deref()
        .expect("missing structured lowering refusal");
    let failure = lowering_refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let Some(lowering::failure::Failure::Conflict(cf)) = &failure.failure else {
        panic!("expected Conflict, got {failure:?}");
    };
    let conflict = cf.conflict.as_option().expect("conflict payload");
    let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(
        reasons,
        vec![
            "up@strap.vss.strips-up: native m3 pin window lower x \
             (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um)",
            "up@strap.vss.strips-up: native m3 pin window upper x \
             (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um)",
        ]
    );
    let want_unlocated = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.2 um:
  up@strap.vss.strips-up: native m3 pin window lower x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x >= 0.1 um
  up@strap.vss.strips-up: native m3 pin window upper x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x <= -0.1 um";
    let want_located = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.2 um:
  up@strap.vss.strips-up (cells_flush_wide.stk:13:31): native m3 pin window lower x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x >= 0.1 um
  up@strap.vss.strips-up (cells_flush_wide.stk:13:31): native m3 pin window upper x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x <= -0.1 um
Where the diagram writes them:
cells_flush_wide.stk:13:31: up@strap.vss.strips-up: the pin of `up` on one of `strips`'s pins of \"vss\", which it stands on on its own metal, m3
                strap(\"vss\", [contacts(strips, \"vss\"), up], layer = \"m3\"),
                              ^^^^^^^^^^^^^^^^^^^^^^^";
    assert_eq!(unlocated_words(lowering_refusal), want_unlocated);
    assert_eq!(words, want_located);
}

pub fn run_a_rails_continuation_stops_at_a_terminal_on_its_metal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_through", "gf180mcuD", recorded);
    let rail = f.pin_rect("stages.X1.vss");
    let terminal = f.pin_rect("stages.X3.vss");
    let continued: BTreeMap<&str, bool> = f
        .graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s.continues))
        .collect();
    assert_eq!(
        continued,
        BTreeMap::from([
            ("t_vss.vss/stages.X1.vss.left_end-left", true),
            ("t_vss.vss/stages.X1.vss.right_end-stages.X3.vss", true),
            ("t_vss.vss/stages.X3.vss-right", false),
        ])
    );
    let cont = f.shape_box("t_vss.vss/stages.X1.vss.right_end-stages.X3.vss", "m1");
    assert_eq!((cont.y0, cont.y1), (rail.y0, rail.y1));
    assert!(cont.x1 > terminal.x0);
    let plain = f.shape_box("t_vss.vss/stages.X3.vss-right", "m1");
    assert!(plain.y1 - plain.y0 < rail.y1 - rail.y0);

    let exported: BTreeSet<&str> = f
        .graph
        .exports
        .iter()
        .filter(|e| e.run)
        .map(|e| e.segment.as_str())
        .collect();
    let runs: Vec<BTreeSet<&str>> = f
        .drawn
        .runs
        .iter()
        .filter(|r| {
            r.segments
                .iter()
                .any(|n| continued.contains_key(n.as_str()))
        })
        .map(|r| r.segments.iter().map(String::as_str).collect())
        .collect();
    assert!(runs.contains(&BTreeSet::from(["t_vss.vss/stages.X3.vss-right"])));
    for run in &runs {
        assert!(
            run.iter().any(|n| exported.contains(n)),
            "{run:?} is no pin"
        );
    }
}

pub fn run_a_column_continues_a_cells_upright_rail_at_its_width(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_upright", pdk, recorded);
        let continued: BTreeMap<&str, bool> = f
            .graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s.continues))
            .collect();
        assert_eq!(
            continued,
            BTreeMap::from([
                ("up/stages.X2.vss.top_end-top", true),
                ("up/stages.X2.vss.bottom_end-bottom", true),
            ]),
            "{pdk}"
        );
        let rail = f.pin_rect("stages.X2.vss");
        let bound = cell_tree::rect(f.objects()["row.stages"].rect.as_option());
        let across = rail.x1 - rail.x0;
        assert!(rail.y1 - rail.y0 > across, "{pdk}");
        let top = f.shape_box("up/stages.X2.vss.top_end-top", "m1");
        assert_eq!(
            (top.x0, top.x1, top.y0),
            (rail.x0, rail.x1, rail.y1 - across),
            "{pdk}"
        );
        assert!(top.y1 >= bound.y1, "{pdk}");
        let bottom = f.shape_box("up/stages.X2.vss.bottom_end-bottom", "m1");
        assert_eq!(
            (bottom.x0, bottom.x1, bottom.y1),
            (rail.x0, rail.x1, rail.y0 + across),
            "{pdk}"
        );
        assert!(bottom.y0 <= bound.y0, "{pdk}");
        let exported: BTreeSet<&str> = f
            .graph
            .exports
            .iter()
            .filter(|e| e.run)
            .map(|e| e.segment.as_str())
            .collect();
        let expected: BTreeSet<&str> = continued.keys().copied().collect();
        assert_eq!(exported, expected, "{pdk}");
    }
}

pub fn run_a_piece_between_two_upright_rails_continues_the_lower_one(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_upright_between", pdk, recorded);
        let way: BTreeMap<&str, (&str, bool)> = f
            .graph
            .segments
            .iter()
            .map(|s| {
                (
                    s.name.as_str(),
                    (direction_name(s.direction.as_known()), s.continues),
                )
            })
            .collect();
        let between = "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end";
        assert_eq!(
            way,
            BTreeMap::from([
                ("up/upper.X1.vss.top_end-top", ("up", true)),
                (between, ("up", true)),
                ("up/lower.X2.vss.bottom_end-bottom", ("down", true)),
            ]),
            "{pdk}"
        );
        assert_eq!(pin_source_of(&f.graph, between), "lower.X2.vss", "{pdk}");
        assert_eq!(
            pin_source_of(&f.graph, "up/lower.X2.vss.bottom_end-bottom"),
            "lower.X2.vss",
            "{pdk}"
        );
        let upper = f.pin_rect("upper.X1.vss");
        let lower = f.pin_rect("lower.X2.vss");
        let across = lower.x1 - lower.x0;
        let r = f.shape_box(between, "m1");
        assert_eq!(
            (r.x0, r.x1, r.y0),
            (lower.x0, lower.x1, lower.y1 - across),
            "{pdk}"
        );
        assert!(r.y1 > upper.y0, "{pdk}");
    }
}

pub fn run_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_upright_blocked", pdk, recorded);
        let way: BTreeMap<&str, (&str, bool)> = f
            .graph
            .segments
            .iter()
            .filter(|s| s.name.starts_with("up/"))
            .map(|s| {
                (
                    s.name.as_str(),
                    (direction_name(s.direction.as_known()), s.continues),
                )
            })
            .collect();
        let down = "up/upper.X1.vss.bottom_end-t";
        assert_eq!(
            way,
            BTreeMap::from([
                ("up/upper.X1.vss.top_end-top", ("up", true)),
                (down, ("down", true)),
                ("up/bottom-t", ("up", false)),
            ]),
            "{pdk}"
        );
        assert_eq!(pin_source_of(&f.graph, down), "upper.X1.vss", "{pdk}");
        let upper = f.pin_rect("upper.X1.vss");
        let across = upper.x1 - upper.x0;
        let r = f.shape_box(down, "m1");
        assert_eq!(
            (r.x0, r.x1, r.y1),
            (upper.x0, upper.x1, upper.y0 + across),
            "{pdk}"
        );
        let plain = f.shape_box("up/bottom-t", "m1");
        assert!(plain.x1 - plain.x0 < across, "{pdk}");
    }
}

pub fn run_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_over_terminal", "gf180mcuD", recorded);
    assert!(
        !f.graph
            .orders
            .iter()
            .any(|o| o.items.iter().any(|i| i == "row.stages")),
        "{:?}",
        f.graph.orders
    );
    let r = f.pin_rect("stages.X3.vss");
    let v = f.shape_box("up@t_vss", "via1");
    assert!(r.x0 <= v.x0 && v.x1 <= r.x1 && r.y0 <= v.y0 && v.y1 <= r.y1);
}

pub fn run_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_outside_ends", "gf180mcuD", recorded);
    let objects = f.objects();
    for (column, left) in [("mid_left", true), ("mid_right", false)] {
        let prefix = format!("{column}/");
        let run: Vec<Rect> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner.starts_with(&prefix) && s.layer == "m3")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert!(!run.is_empty(), "{column} draws nothing on m3");
        for row in ["upper", "lower"] {
            let bound = cell_tree::rect(objects[format!("row.{row}").as_str()].rect.as_option());
            for r in &run {
                if left {
                    assert!(r.x1 < bound.x0, "{column}/{row}: {r} vs {bound}");
                } else {
                    assert!(r.x0 > bound.x1, "{column}/{row}: {r} vs {bound}");
                }
            }
        }
    }
}

pub fn run_a_column_unordered_against_rows_of_cells_lowers_over_them(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let f = ok_lower("cells_unordered_open", "gf180mcuD", recorded);
    for o in &f.graph.orders {
        if o.items.iter().any(|i| i.starts_with("vss_left")) {
            assert!(
                !o.items.iter().any(|i| i == "row.plugs"),
                "unexpected order against row.plugs: {o:?}"
            );
        }
    }
    assert!(f.graph.withins.is_empty(), "{:?}", f.graph.withins);
    let run: Vec<Rect> = f
        .drawn
        .shapes
        .iter()
        .filter_map(|o| {
            let s = o.shape.as_option()?;
            (o.owner.starts_with("vss_left/") && s.layer == "m3")
                .then(|| cell_tree::rect(s.rect.as_option()))
        })
        .collect();
    assert!(!run.is_empty(), "vss_left draws nothing on m3");
    let bound = cell_tree::rect(f.objects()["row.plugs"].rect.as_option());
    assert!(
        run.iter().any(|r| bound.x0 < r.x1 && r.x0 < bound.x1),
        "{run:?} vs {bound}"
    );
}

pub fn run_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_stands_beside(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let mut f = ok_lower("cells_unordered_beside", pdk, recorded);
        assert!(
            f.drawn.orders.iter().any(|o| {
                o.items.iter().any(|i| i == "row.wide")
                    && o.items.iter().any(|i| i.starts_with("c/"))
                    && o.layers == vec!["m3"]
            }),
            "{pdk}: {:?}",
            f.drawn.orders
        );
        let bound = cell_tree::rect(f.objects()["row.wide"].rect.as_option());
        let run: Vec<Rect> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner.starts_with("c/") && s.layer == "m3")
                    .then(|| cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert!(!run.is_empty(), "{pdk}: c draws nothing on m3");
        for r in &run {
            assert!(r.x1 <= bound.x0, "{pdk}: ({r}, {bound})");
        }
        assert_eq!(f.over_reserved(), Vec::<String>::new(), "{pdk}");
    }
}

pub fn run_a_column_that_over_fixes_across_a_cells_reserved_metal_is_refused(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let expected = [
        (
            "gf180mcuD",
            "\
c/bottom-planks (m3, bias) and row.wide (m3, ) lack a proven separation, as the first stands over X5, a cell of row.wide that fills m3, where the routing stands only on a pin of the row's; no order can keep them apart: every relation contradicts the differences:
  row.wide below c/bottom-planks on m3: these 3 can't all hold, as they add up to 0 >= 30.28 um:
    order completed: row.wide below c/bottom-planks: row.wide below c/bottom-planks on m3: c.bottom.y >= 30.42 um
    c.bottom within the cell's bottom edge: $bottom >= c.bottom.y - 0.14 um
    shapes drawn before within the cell's bottom edge: $bottom <= 0 um
  c/bottom-planks below row.wide on m3: these 3 can't all hold, as they add up to 0 >= 31.86 um:
    order completed: c/bottom-planks below row.wide: c/bottom-planks below row.wide on m3: c@strap.bias.planks-c.y <= -0.42 um
    planks above wide as far as the rules ask: $row.planks >= 30.3 um
    c@strap.bias.planks-c: native m3 pin window lower y: c@strap.bias.planks-c.y >= $row.planks + 1.14 um
  c/bottom-planks left of row.wide on m3: these 3 can't all hold, as they add up to 0 >= 14.56 um:
    order completed: c/bottom-planks left of row.wide: c/bottom-planks left of row.wide on m3: c.bottom.x <= -15.42 um
    c@strap.bias.planks-c: native m3 pin window lower x: c@strap.bias.planks-c.x >= -0.86 um
    c/bottom-planks: up alignment: c.bottom.x >= c@strap.bias.planks-c.x
  row.wide left of c/bottom-planks on m3: these 3 can't all hold, as they add up to 0 >= 15.36 um:
    order completed: row.wide left of c/bottom-planks: row.wide left of c/bottom-planks on m3: c.bottom.x >= 15.42 um
    c/bottom-planks: up alignment: c@strap.bias.planks-c.x >= c.bottom.x
    c@strap.bias.planks-c: native m3 pin window upper x: c@strap.bias.planks-c.x <= 0.06 um
Change what these rows state, or the explicit path. No detour was chosen.",
            "\
c/bottom-planks (cells_unordered_across.stk:13:17) (m3, bias) and row.wide (cells_unordered_across.stk:23:17) (m3, ) lack a proven separation, as the first stands over X5, a cell of row.wide (cells_unordered_across.stk:23:17) that fills m3, where the routing stands only on a pin of the row's; no order can keep them apart: every relation contradicts the differences:
  row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17) on m3: these 3 can't all hold, as they add up to 0 >= 30.28 um:
    order completed: row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17): row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17) on m3: c.bottom.y >= 30.42 um
    c.bottom (cells_unordered_across.stk:13:17) within the cell's bottom edge: $bottom >= c.bottom.y - 0.14 um
    shapes drawn before within the cell's bottom edge: $bottom <= 0 um
  c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17) on m3: these 3 can't all hold, as they add up to 0 >= 31.86 um:
    order completed: c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17): c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17) on m3: c@strap.bias.planks-c.y <= -0.42 um
    planks above wide as far as the rules ask: $row.planks >= 30.3 um
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window lower y: c@strap.bias.planks-c.y >= $row.planks + 1.14 um
  c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17) on m3: these 3 can't all hold, as they add up to 0 >= 14.56 um:
    order completed: c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17): c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17) on m3: c.bottom.x <= -15.42 um
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window lower x: c@strap.bias.planks-c.x >= -0.86 um
    c/bottom-planks (cells_unordered_across.stk:13:17): up alignment: c.bottom.x >= c@strap.bias.planks-c.x
  row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17) on m3: these 3 can't all hold, as they add up to 0 >= 15.36 um:
    order completed: row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17): row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17) on m3: c.bottom.x >= 15.42 um
    c/bottom-planks (cells_unordered_across.stk:13:17): up alignment: c@strap.bias.planks-c.x >= c.bottom.x
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window upper x: c@strap.bias.planks-c.x <= 0.06 um
Change what these rows state, or the explicit path. No detour was chosen.
Where the diagram writes them:
cells_unordered_across.stk:13:17: c/bottom-planks: a piece of `c`
                c := column(
                ^^^^^^^^^^^^
cells_unordered_across.stk:23:17: row.wide: the bound of `wide`, as the rows place it
                wide := cells(\"X5\"),
                ^^^^^^^^^^^^^^^^^^^
cells_unordered_across.stk:13:17: c.bottom: the end of `c` at the cell's bottom edge
                c := column(
                ^^^^^^^^^^^^
cells_unordered_across.stk:26:32: c@strap.bias.planks-c: the pin of `c` on one of `planks`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(\"bias\", [contacts(planks, \"bias\"), c], layer = \"m3\"),
                               ^^^^^^^^^^^^^^^^^^^^^^^^",
        ),
        (
            "sky130A",
            "\
c/bottom-planks (m3, bias) and row.wide (m3, ) lack a proven separation, as the first stands over X5, a cell of row.wide that fills m3, where the routing stands only on a pin of the row's; no order can keep them apart: every relation contradicts the differences:
  row.wide below c/bottom-planks on m3: these 3 can't all hold, as they add up to 0 >= 30.3 um:
    order completed: row.wide below c/bottom-planks: row.wide below c/bottom-planks on m3: c.bottom.y >= 30.45 um
    c.bottom within the cell's bottom edge: $bottom >= c.bottom.y - 0.15 um
    shapes drawn before within the cell's bottom edge: $bottom <= 0 um
  c/bottom-planks below row.wide on m3: these 3 can't all hold, as they add up to 0 >= 31.88 um:
    order completed: c/bottom-planks below row.wide: c/bottom-planks below row.wide on m3: c@strap.bias.planks-c.y <= -0.45 um
    planks above wide as far as the rules ask: $row.planks >= 30.28 um
    c@strap.bias.planks-c: native m3 pin window lower y: c@strap.bias.planks-c.y >= $row.planks + 1.15 um
  c/bottom-planks left of row.wide on m3: these 3 can't all hold, as they add up to 0 >= 14.6 um:
    order completed: c/bottom-planks left of row.wide: c/bottom-planks left of row.wide on m3: c.bottom.x <= -15.45 um
    c@strap.bias.planks-c: native m3 pin window lower x: c@strap.bias.planks-c.x >= -0.85 um
    c/bottom-planks: up alignment: c.bottom.x >= c@strap.bias.planks-c.x
  row.wide left of c/bottom-planks on m3: these 3 can't all hold, as they add up to 0 >= 15.4 um:
    order completed: row.wide left of c/bottom-planks: row.wide left of c/bottom-planks on m3: c.bottom.x >= 15.45 um
    c/bottom-planks: up alignment: c@strap.bias.planks-c.x >= c.bottom.x
    c@strap.bias.planks-c: native m3 pin window upper x: c@strap.bias.planks-c.x <= 0.05 um
Change what these rows state, or the explicit path. No detour was chosen.",
            "\
c/bottom-planks (cells_unordered_across.stk:13:17) (m3, bias) and row.wide (cells_unordered_across.stk:23:17) (m3, ) lack a proven separation, as the first stands over X5, a cell of row.wide (cells_unordered_across.stk:23:17) that fills m3, where the routing stands only on a pin of the row's; no order can keep them apart: every relation contradicts the differences:
  row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17) on m3: these 3 can't all hold, as they add up to 0 >= 30.3 um:
    order completed: row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17): row.wide (cells_unordered_across.stk:23:17) below c/bottom-planks (cells_unordered_across.stk:13:17) on m3: c.bottom.y >= 30.45 um
    c.bottom (cells_unordered_across.stk:13:17) within the cell's bottom edge: $bottom >= c.bottom.y - 0.15 um
    shapes drawn before within the cell's bottom edge: $bottom <= 0 um
  c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17) on m3: these 3 can't all hold, as they add up to 0 >= 31.88 um:
    order completed: c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17): c/bottom-planks (cells_unordered_across.stk:13:17) below row.wide (cells_unordered_across.stk:23:17) on m3: c@strap.bias.planks-c.y <= -0.45 um
    planks above wide as far as the rules ask: $row.planks >= 30.28 um
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window lower y: c@strap.bias.planks-c.y >= $row.planks + 1.15 um
  c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17) on m3: these 3 can't all hold, as they add up to 0 >= 14.6 um:
    order completed: c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17): c/bottom-planks (cells_unordered_across.stk:13:17) left of row.wide (cells_unordered_across.stk:23:17) on m3: c.bottom.x <= -15.45 um
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window lower x: c@strap.bias.planks-c.x >= -0.85 um
    c/bottom-planks (cells_unordered_across.stk:13:17): up alignment: c.bottom.x >= c@strap.bias.planks-c.x
  row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17) on m3: these 3 can't all hold, as they add up to 0 >= 15.4 um:
    order completed: row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17): row.wide (cells_unordered_across.stk:23:17) left of c/bottom-planks (cells_unordered_across.stk:13:17) on m3: c.bottom.x >= 15.45 um
    c/bottom-planks (cells_unordered_across.stk:13:17): up alignment: c@strap.bias.planks-c.x >= c.bottom.x
    c@strap.bias.planks-c (cells_unordered_across.stk:26:32): native m3 pin window upper x: c@strap.bias.planks-c.x <= 0.05 um
Change what these rows state, or the explicit path. No detour was chosen.
Where the diagram writes them:
cells_unordered_across.stk:13:17: c/bottom-planks: a piece of `c`
                c := column(
                ^^^^^^^^^^^^
cells_unordered_across.stk:23:17: row.wide: the bound of `wide`, as the rows place it
                wide := cells(\"X5\"),
                ^^^^^^^^^^^^^^^^^^^
cells_unordered_across.stk:13:17: c.bottom: the end of `c` at the cell's bottom edge
                c := column(
                ^^^^^^^^^^^^
cells_unordered_across.stk:26:32: c@strap.bias.planks-c: the pin of `c` on one of `planks`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(\"bias\", [contacts(planks, \"bias\"), c], layer = \"m3\"),
                               ^^^^^^^^^^^^^^^^^^^^^^^^",
        ),
    ];
    for (pdk, want_unlocated, want_located) in expected {
        let err = LoweredFixture::lower("cells_unordered_across", pdk, false, recorded)
            .err()
            .unwrap_or_else(|| panic!("cells_unordered_across ({pdk}) must be refused"));
        let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
            panic!("{pdk}: expected Refused, got {:?}", err.refusal.failure);
        };
        let lowering_refusal = err
            .refusal
            .lowering
            .as_deref()
            .unwrap_or_else(|| panic!("{pdk}: missing structured lowering refusal"));
        let failure = lowering_refusal
            .failure
            .as_ref()
            .expect("structured lowering failure");
        let Some(lowering::failure::Failure::Unproven(unproven)) = &failure.failure else {
            panic!("{pdk}: expected Unproven, got {failure:?}");
        };
        let Some(lowering::unproven::Lacking::Unseparated(unsep)) = &unproven.lacking else {
            panic!("{pdk}: expected Unseparated, got {:?}", unproven.lacking);
        };
        assert_eq!(unsep.first, "c/bottom-planks", "{pdk}");
        assert_eq!(unsep.second, "row.wide", "{pdk}");
        assert_eq!(unsep.first_layer, "m3", "{pdk}");
        assert_eq!(unsep.second_layer, "m3", "{pdk}");
        assert_eq!(unsep.first_net, "bias", "{pdk}");
        assert_eq!(unsep.second_net, "", "{pdk}");
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, want_located, "{pdk}");
    }
}

pub fn run_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_mixed_layers", "sky130A", recorded);
    let mixed = f.objects()["row.mixed"];
    assert!(
        mixed.layers.iter().any(|l| l == "m3"),
        "row.mixed layers: {:?}",
        mixed.layers
    );
    let boxes: HashMap<&str, Rect> = mixed
        .cells
        .iter()
        .map(|c| (c.instance.as_str(), cell_tree::rect(c.rect.as_option())))
        .collect();
    let run: Vec<Rect> = f
        .drawn
        .shapes
        .iter()
        .filter_map(|o| {
            let s = o.shape.as_option()?;
            (o.owner.starts_with("c/") && s.layer == "m3")
                .then(|| cell_tree::rect(s.rect.as_option()))
        })
        .collect();
    assert!(!run.is_empty(), "c draws nothing on m3");
    let xk = boxes["XK"];
    assert!(
        run.iter()
            .any(|r| xk.x0 < r.x1 && r.x0 < xk.x1 && r.y0 < xk.y1),
        "({run:?}, {xk})"
    );
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_rails_continued_across_the_seam_between_two_cells_lower_on_sky130a(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let mut f = ok_lower("cells_lowered", "sky130A", recorded);
    let stages = f.objects()["row.stages"];
    let [c1, c2] = stages.cells.as_slice() else {
        panic!("expected 2 cells in row.stages, got {:?}", stages.cells);
    };
    assert_eq!((c1.instance.as_str(), c2.instance.as_str()), ("X1", "X2"));
    let b1 = cell_tree::rect(c1.rect.as_option());
    let b2 = cell_tree::rect(c2.rect.as_option());
    let seam = (b1.x1, b2.x0);
    assert!(seam.0 < seam.1, "seam {seam:?}");
    let crossing: Vec<Rect> = f
        .drawn
        .shapes
        .iter()
        .filter_map(|o| {
            let s = o.shape.as_option()?;
            if s.layer != "m1" || !o.owner.contains("X1.vss.right_end") {
                return None;
            }
            let r = cell_tree::rect(s.rect.as_option());
            (r.x0 < seam.0 && seam.1 < r.x1).then_some(r)
        })
        .collect();
    assert!(
        !crossing.is_empty(),
        "no continuation of X1's vss rail crosses the seam"
    );
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("unordered", pdk, recorded);
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.items.iter().any(|i| i.starts_with("inp_col"))),
            "{pdk}: {:?}",
            f.graph.orders
        );
        assert!(f.graph.withins.is_empty(), "{pdk}: {:?}", f.graph.withins);
        let tail = cell_tree::rect(f.objects()["row.tail"].rect.as_option());
        let at = f.points();
        let x = at["inp_col.bottom"].0;
        assert_eq!(x, at["inp_col@t_inp"].0, "{pdk}");
        assert!(x < tail.x0, "{pdk}: {x} >= {}", tail.x0);
        assert!(tail.x0 < x + 1600, "{pdk}: {} >= {}", tail.x0, x + 1600);
    }
}

pub fn run_a_track_over_metal_that_a_child_fills_is_kept_off_it(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let err = LoweredFixture::lower("cells_reserved", "gf180mcuD", false, recorded)
        .err()
        .expect("cells_reserved (gf180mcuD) must be refused");
    let draw_inputs::Failure::Refused(words) = &err.refusal.failure else {
        panic!("expected Refused, got {:?}", err.refusal.failure);
    };
    let lowering_refusal = err
        .refusal
        .lowering
        .as_deref()
        .expect("missing structured lowering refusal");
    let failure = lowering_refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let Some(lowering::failure::Failure::Conflict(cf)) = &failure.failure else {
        panic!("expected Conflict, got {failure:?}");
    };
    let conflict = cf.conflict.as_option().expect("conflict payload");
    let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(
        reasons,
        vec![
            "above(t_bias, wide): t_bias.bias/wide.X5.p.0-wide.X5.p.1 above row.wide on m3",
            "t_bias.bias/wide.X5.p.0.via at wide.X5.p.0",
            "wide.X5.p.0: native m2 pin window upper y",
        ]
    );
    let want_unlocated = "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 15.16 um:
  above(t_bias, wide): t_bias.bias/wide.X5.p.0-wide.X5.p.1 above row.wide on m3: t_bias.bias/wide.X5.p.0.via.y >= 30.42 um
  t_bias.bias/wide.X5.p.0.via at wide.X5.p.0: wide.X5.p.0.y = t_bias.bias/wide.X5.p.0.via.y
  wide.X5.p.0: native m2 pin window upper y: wide.X5.p.0.y <= 15.26 um";
    let want_located = "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 15.16 um:
  above(t_bias, wide): t_bias.bias/wide.X5.p.0-wide.X5.p.1 (cells_reserved.stk:11:46) above row.wide (cells_reserved.stk:9:17) on m3: t_bias.bias/wide.X5.p.0.via.y >= 30.42 um
  t_bias.bias/wide.X5.p.0.via (cells_reserved.stk:11:59) at wide.X5.p.0 (cells_reserved.stk:11:59): wide.X5.p.0.y = t_bias.bias/wide.X5.p.0.via.y
  wide.X5.p.0 (cells_reserved.stk:11:59): native m2 pin window upper y: wide.X5.p.0.y <= 15.26 um
Where the diagram writes them:
cells_reserved.stk:9:17: row.wide: the bound of `wide`, as the rows place it
                wide := cells(
                ^^^^^^^^^^^^^^
cells_reserved.stk:11:46: t_bias.bias/wide.X5.p.0-wide.X5.p.1: a piece of the wire of \"bias\" on `t_bias`
                    above = [t_bias := track(wire(\"bias\", contacts(wide, \"bias\"), layer = \"m3\"))],
                                             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_reserved.stk:11:59: t_bias.bias/wide.X5.p.0.via: the via of the wire of \"bias\" on `t_bias` on one of `wide`'s pins of \"bias\"
                    above = [t_bias := track(wire(\"bias\", contacts(wide, \"bias\"), layer = \"m3\"))],
                                                          ^^^^^^^^^^^^^^^^^^^^^^
cells_reserved.stk:11:59: wide.X5.p.0: one of `wide`'s pins of \"bias\"
                    above = [t_bias := track(wire(\"bias\", contacts(wide, \"bias\"), layer = \"m3\"))],
                                                          ^^^^^^^^^^^^^^^^^^^^^^";
    assert_eq!(unlocated_words(lowering_refusal), want_unlocated);
    assert_eq!(words, want_located);
}
