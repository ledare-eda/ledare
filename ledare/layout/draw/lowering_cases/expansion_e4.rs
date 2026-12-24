// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Next 35 cells, `max_centre_distance` and `unordered` tests ported from
//! `ledare/layout/stick/expansion/lowered_test.py` (MR E4;
//! `proposals/done/layout_in_rust.md`, step 17).
//!
//! All 34 lowering cases send their requests exclusively through production
//! `draw_lowering::lowered`, which E4's parity gate held at its merge; the 1
//! pure expand-step stdout test (`cells_layers` unimaged pins via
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

fn ok_lower(fixture: &str, pdk: &str) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, false).unwrap_or_else(|err| {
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

pub fn run_a_row_of_cells_lowers_with_a_track_over_it_and_its_rails_continued() {
    let f = ok_lower("cells_lowered", "gf180mcuD");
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
        let wire = format!("w_{net}");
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

pub fn run_a_mirror_x_pairs_a_lone_cells_pins_on_one_layer_alone() {
    let f = ok_lower("cells_layers", "gf180mcuD");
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
        "inp+inn straps must not be paired: {paired:?}"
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
    let complete_dir = work.join("complete");
    std::fs::create_dir_all(&complete_dir).expect("create complete diagram dir");
    let complete_diagram = complete_dir.join("cells_layers.stk");
    let base_text = std::fs::read_to_string(&placed.diagram_path).expect("cells_layers.stk");
    let extra_pins = ["bias", "mid", "tail", "vdd", "vss"]
        .into_iter()
        .map(|net| format!("c_{net} := column(net(\"{net}\"), to = [\"top\", \"bottom\"]), "))
        .collect::<String>();
    let iface = "    interface = interface(exports = [\
                 expose(port(\"inp\"), ci), expose(port(\"outp\"), co), expose(port(\"outn\"), cn), expose(port(\"inn\"), cq), \
                 expose(port(\"bias\"), c_bias), expose(port(\"mid\"), c_mid), expose(port(\"tail\"), c_tail), \
                 expose(port(\"vdd\"), c_vdd), expose(port(\"vss\"), c_vss)]),\n)";
    let complete_text = base_text
        .replacen("            ],", &format!("            {extra_pins}],"), 1)
        .replacen("\n)", &format!("\n{iface}"), 1);
    std::fs::write(&complete_diagram, &complete_text).expect("write complete cells_layers.stk");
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
        format!("--diagram={}", complete_diagram.display()).into(),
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
cells_layers.stk:22:35: X7's pin q, of \"inn\", in `lone` has no image under the symmetry statement at line {line} that compares it, as the rows place it (in fixture on gf180mcuD)
                strap(net(\"inn\"), contacts(lone), cq, layer = \"m4\"),
                                  ^^^^^^^^^^^^^^
cells_layers.stk:19:35: X7's pin p, of \"inp\", in `lone` has no image under the symmetry statement at line {line} that compares it, as the rows place it (in fixture on gf180mcuD)
                strap(net(\"inp\"), contacts(lone), ci, layer = \"m4\"),
                                  ^^^^^^^^^^^^^^
"
    );
    assert_eq!(stdout, want_stdout);
    assert!(!stdout.contains("pin l,"), "{stdout}");
}

pub fn run_a_column_on_a_cells_pin_on_its_own_metal_lowers_within_the_pin() {
    let mut f = ok_lower("cells_flush", "sky130A");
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

    // The same column beside the pin, over XV's inside: taken, as a
    // parent's metal stands over a block's fill on m1 to m5, which gives
    // way to it; of diffusion there, refused.
    let beside = Rect::new(pin.x1, r.y0, pin.x1 + r.x1 - r.x0, r.y1);
    let shape = |layer: &str| cell_rust_proto::ledare::Shape {
        layer: layer.into(),
        net: "vss".into(),
        rect: MessageField::some(cell_rust_proto::ledare::Rect {
            x0: beside.x0,
            y0: beside.y0,
            x1: beside.x1,
            y1: beside.y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    f.drawing.cell.shapes.push(shape("m3"));
    assert_eq!(f.over_reserved(), Vec::<String>::new());
    f.drawing.cell.shapes.push(shape("diff"));
    let problems = f.over_reserved();
    let [refused] = problems.as_slice() else {
        panic!("expected 1 over_reserved problem, got {problems:?}");
    };
    assert_eq!(
        refused,
        "diff at (0.2, 0)-(0.5, 2.4) um is over XV (strip_5e64a141ef2b), whose own fill is on \
         diff, which gives way to a parent's metal only on the metals that blocks route on: \
         route over a block on those"
    );
}

pub fn run_a_column_unordered_against_its_pins_row_lowers_on_the_pin() {
    let mut f = ok_lower("cells_flush_unordered", "sky130A");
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

pub fn run_columns_unordered_against_image_rows_of_cells_lower_at_mirror_places() {
    let f = ok_lower("cells_half_turn_unordered", "gf180mcuD");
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

pub fn run_a_max_centre_distance_draws_two_columns_nearer() {
    for (pdk, out_most, in_most) in [("gf180mcuD", 900_i64, 900_i64), ("sky130A", 700, 700)] {
        let free_f = ok_lower("max_centre_distance_free", pdk);
        let free = free_f.points();
        let tight_f = ok_lower("max_centre_distance_tight", pdk);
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
            assert!((free[a].0 - free[b].0).abs() > most, "{pdk} free {a}+{b}");
            assert!(
                (tight[a].0 - tight[b].0).abs() <= most,
                "{pdk} tight {a}+{b}"
            );
        }
    }
}

pub fn run_a_column_on_a_pin_alone_lowers_ordered_against_one_on_its_metal() {
    for pdk in PDKS {
        let f = ok_lower("cells_order_pin", pdk);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_to_right(b_left, up)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_to_right(b_left, up), got {matching:?}");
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

pub fn run_a_max_centre_distance_holds_a_column_on_a_pin_alone_by_the_pins_point() {
    let expected_refusals = [
        (
            "gf180mcuD",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.06 um:
  up@strap.bias.b_left-up: native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.86 um
  max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_to_right(b_left, up): b_left/strips-top left of native.strips.X1.a on m3: b_left@strap.bias.b_left-up.x <= -1.42 um",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.06 um:
  up@strap.bias.b_left-up (cells_max_centre_distance_pin_tight.stk:22:42): native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.86 um
  max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top (cells_max_centre_distance_pin_tight.stk:13:17) at most 500 nm left of up@strap.bias.b_left-up (cells_max_centre_distance_pin_tight.stk:22:42), by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_to_right(b_left, up): b_left/strips-top (cells_max_centre_distance_pin_tight.stk:13:17) left of native.strips.X1.a (cells_max_centre_distance_pin_tight.stk:19:17) on m3: b_left@strap.bias.b_left-up.x <= -1.42 um
Where the diagram writes them:
cells_max_centre_distance_pin_tight.stk:22:42: up@strap.bias.b_left-up: the pin of `up` on one of `strips`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(net(\"bias\"), among(contacts(strips), up), b_left, layer = \"m3\"),
                                         ^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:13:17: b_left/strips-top: a piece of `b_left`
                b_left := column(net(\"bias\"), to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:27:9: max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): the bound of `up` and `b_left` at most 500 nm apart, as the statement writes it
        max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:19:17: native.strips.X1.a: the support of one of `strips`'s pins of \"bias\", as the rows place it
                strips := cell(part(\"X1\")),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^",
        ),
        (
            "sky130A",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.1 um:
  up@strap.bias.b_left-up: native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.85 um
  max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_to_right(b_left, up): b_left/strips-top left of native.strips.X1.a on m3: b_left@strap.bias.b_left-up.x <= -1.45 um",
            "\
contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 0.1 um:
  up@strap.bias.b_left-up (cells_max_centre_distance_pin_tight.stk:22:42): native m3 pin window lower x: up@strap.bias.b_left-up.x >= -0.85 um
  max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): b_left/strips-top (cells_max_centre_distance_pin_tight.stk:13:17) at most 500 nm left of up@strap.bias.b_left-up (cells_max_centre_distance_pin_tight.stk:22:42), by their points: b_left@strap.bias.b_left-up.x >= up@strap.bias.b_left-up.x - 0.5 um
  left_to_right(b_left, up): b_left/strips-top (cells_max_centre_distance_pin_tight.stk:13:17) left of native.strips.X1.a (cells_max_centre_distance_pin_tight.stk:19:17) on m3: b_left@strap.bias.b_left-up.x <= -1.45 um
Where the diagram writes them:
cells_max_centre_distance_pin_tight.stk:22:42: up@strap.bias.b_left-up: the pin of `up` on one of `strips`'s pins of \"bias\", which it stands on on its own metal, m3
                strap(net(\"bias\"), among(contacts(strips), up), b_left, layer = \"m3\"),
                                         ^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:13:17: b_left/strips-top: a piece of `b_left`
                b_left := column(net(\"bias\"), to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:27:9: max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): the bound of `up` and `b_left` at most 500 nm apart, as the statement writes it
        max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
cells_max_centre_distance_pin_tight.stk:19:17: native.strips.X1.a: the support of one of `strips`'s pins of \"bias\", as the rows place it
                strips := cell(part(\"X1\")),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^",
        ),
    ];
    for (pdk, want_unlocated, want_located) in expected_refusals {
        let free_f = ok_lower("cells_order_pin", pdk);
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

        let held_f = ok_lower("cells_max_centre_distance_pin", pdk);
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

        let err = LoweredFixture::lower("cells_max_centre_distance_pin_tight", pdk, false)
            .err()
            .unwrap_or_else(|| {
                panic!("cells_max_centre_distance_pin_tight ({pdk}) must be refused")
            });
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
                "max_centre_distance(up, b_left, 500, why = \"a column on a cell's pin alone\"): \
                 b_left/strips-top at most 500 nm left of up@strap.bias.b_left-up, by their points",
                "left_to_right(b_left, up): b_left/strips-top left of native.strips.X1.a on m3",
            ],
            "{pdk}"
        );
        assert_eq!(unlocated_words(lowering_refusal), want_unlocated, "{pdk}");
        assert_eq!(words, want_located, "{pdk}");
    }
}

pub fn run_two_columns_on_one_pin_take_no_order() {
    for fixture in ["cells_order_pin_shared", "cells_order_pin_shared_reversed"] {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk);
            let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
            assert!(
                !labels.contains("left_to_right(up, down)"),
                "{fixture} ({pdk})"
            );
            assert!(
                !labels.contains("left_to_right(down, up)"),
                "{fixture} ({pdk})"
            );
            assert!(
                labels.contains("left_to_right(b_left, up)")
                    && labels.contains("left_to_right(b_left, down)"),
                "{fixture} ({pdk}): {labels:?}"
            );
        }
    }
}

pub fn run_a_via_on_one_pin_and_a_pin_alone_take_an_order() {
    for pdk in PDKS {
        let f = ok_lower("cells_twin_mixed", pdk);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_to_right(col_p, col_q)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_to_right(col_p, col_q), got {matching:?}");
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

pub fn run_a_straps_stops_take_no_order_of_their_own() {
    for pdk in PDKS {
        let f = ok_lower("cells_order_pin_via", pdk);
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_to_right(b_left, up)"),
            "{pdk}: {:?}",
            f.graph.orders
        );
    }
}

pub fn run_two_columns_on_two_pins_alone_take_the_cells_order() {
    for fixture in ["cells_twin_columns", "cells_twin_columns_turned"] {
        for pdk in PDKS {
            let f = ok_lower(fixture, pdk);
            let labels: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
            assert!(
                !labels.contains("left_to_right(col_l, col_r)"),
                "{fixture} ({pdk})"
            );
        }
    }
}

pub fn run_a_column_on_a_pin_alone_holds_a_run_clear_of_its_whole_terminal() {
    for pdk in PDKS {
        let f = ok_lower("cells_pin_terminal", pdk);
        let matching: Vec<_> = f
            .graph
            .orders
            .iter()
            .filter(|o| o.label == "left_to_right(up, in_col)")
            .collect();
        let [order] = matching.as_slice() else {
            panic!("{pdk}: expected 1 left_to_right(up, in_col), got {matching:?}");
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

pub fn run_a_max_centre_distance_moves_a_pins_point_along_its_terminal() {
    for pdk in PDKS {
        let free_f = ok_lower("cells_pin_wide", pdk);
        let free = free_f.points();
        let held_f = ok_lower("cells_pin_wide_gap", pdk);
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

pub fn run_a_max_centre_distance_that_cant_hold_is_the_solves_conflict_naming_it() {
    let err = LoweredFixture::lower("max_centre_distance_conflict", "sky130A", false)
        .err()
        .expect("max_centre_distance_conflict (sky130A) must be refused");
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
            "left_to_right(outp_step, outn_step): outp_step@t_out left of outn_step@t_out on m3",
            "max_centre_distance(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): \
             outp_step/t_out-top at most 340 nm left of outn_step/t_out-top, by their points",
        ]
    );
    let want_unlocated = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.29 um:
  left_to_right(outp_step, outn_step): outp_step@t_out left of outn_step@t_out on m3: outn_step@t_out.x >= outp_step@t_out.x + 0.63 um
  max_centre_distance(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): outp_step/t_out-top at most 340 nm left of outn_step/t_out-top, by their points: outp_step@t_out.x >= outn_step@t_out.x - 0.34 um";
    let want_located = "\
contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.29 um:
  left_to_right(outp_step, outn_step): outp_step@t_out (max_centre_distance_conflict.stk:22:64) left of outn_step@t_out (max_centre_distance_conflict.stk:23:48) on m3: outn_step@t_out.x >= outp_step@t_out.x + 0.63 um
  max_centre_distance(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): outp_step/t_out-top (max_centre_distance_conflict.stk:14:17) at most 340 nm left of outn_step/t_out-top (max_centre_distance_conflict.stk:15:17), by their points: outp_step@t_out.x >= outn_step@t_out.x - 0.34 um
Where the diagram writes them:
max_centre_distance_conflict.stk:22:64: outp_step@t_out: the via where `outp_step` joins the wire of \"outp\" on `t_out`
                    wire(net(\"outp\"), in_order(contacts(wide), outp_step), layer = \"m3\"),
                                                               ^^^^^^^^^
max_centre_distance_conflict.stk:23:48: outn_step@t_out: the via where `outn_step` joins the wire of \"outn\" on `t_out`
                    wire(net(\"outn\"), in_order(outn_step, contacts(wide)), layer = \"m3\"),
                                               ^^^^^^^^^
max_centre_distance_conflict.stk:14:17: outp_step/t_out-top: a piece of `outp_step`
                outp_step := column(net(\"outp\"), layer = \"m2\", min_width = out_width, to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
max_centre_distance_conflict.stk:15:17: outn_step/t_out-top: a piece of `outn_step`
                outn_step := column(net(\"outn\"), layer = \"m2\", min_width = out_width, to = \"top\"),
                ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
max_centre_distance_conflict.stk:36:9: max_centre_distance(outp_step, outn_step, out_most, why = \"the outputs' steps side by side\"): the bound of `outp_step` and `outn_step` at most 340 nm apart, as the statement writes it
        max_centre_distance(
        ^^^^^^^^^^^^^^^^^^^^";
    assert_eq!(unlocated_words(lowering_refusal), want_unlocated);
    assert_eq!(words, want_located);
}

pub fn run_one_max_centre_distance_holds_its_columns_images_too() {
    for pdk in PDKS {
        let free_f = ok_lower("max_centre_distance_mirrored_free", pdk);
        let free = free_f.points();
        let held_f = ok_lower("max_centre_distance_mirrored", pdk);
        let at = held_f.points();
        assert_eq!(held_f.graph.distances.len(), 1, "{pdk}");
        for (a, b) in [
            ("outp_step.top", "inp_step.bottom"),
            ("outn_step.top", "inn_step.bottom"),
        ] {
            assert!((free[a].0 - free[b].0).abs() > 340, "{pdk} free {a}+{b}");
            assert!((at[a].0 - at[b].0).abs() <= 340, "{pdk} held {a}+{b}");
        }
    }
}

pub fn run_a_max_centre_distance_that_the_layout_meets_draws_the_same_cell() {
    for pdk in PDKS {
        let free_f = ok_lower("max_centre_distance_free", pdk);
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

        let loose_f = ok_lower("max_centre_distance_loose", pdk);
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

pub fn run_two_columns_on_one_cells_pin_lower_within_it() {
    let mut f = ok_lower("cells_flush_both", "sky130A");
    let pin = f.pin_rect("strips.XV.s");
    for piece in ["up/strips-top", "down/bottom-strips"] {
        let r = f.shape_box(piece, "m3");
        assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({piece}, {r}, {pin})");
    }
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

pub fn run_two_columns_on_a_short_cells_pin_lower_as_one_conductor() {
    let f = ok_lower("cells_flush_both_open", "sky130A");
    let pin = f.pin_rect("lone.X7.l");
    let up = f.shape_box("up/lone-top", "m3");
    let down = f.shape_box("down/bottom-lone", "m3");
    for (piece, r) in [("up/lone-top", up), ("down/bottom-lone", down)] {
        assert!(pin.x0 <= r.x0 && r.x1 <= pin.x1, "({piece}, {r}, {pin})");
    }
    assert!(up.y0 - down.y1 < 300, "up={up}, down={down}");
}

pub fn run_columns_on_mirrored_cells_pins_lower_at_mirror_places() {
    let mut f = ok_lower("cells_flush_pair", "sky130A");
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

pub fn run_a_column_wider_than_the_pin_that_it_stands_on_is_refused() {
    let err = LoweredFixture::lower("cells_flush_wide", "sky130A", false)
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
  up@strap.vss.strips-up (cells_flush_wide.stk:21:41): native m3 pin window lower x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x >= 0.1 um
  up@strap.vss.strips-up (cells_flush_wide.stk:21:41): native m3 pin window upper x (the m3 that lands on it, 0.6 um wide, is wider than the window, 0.4 um): up@strap.vss.strips-up.x <= -0.1 um
Where the diagram writes them:
cells_flush_wide.stk:21:41: up@strap.vss.strips-up: the pin of `up` on one of `strips`'s pins of \"vss\", which it stands on on its own metal, m3
                strap(net(\"vss\"), among(contacts(strips), up), layer = \"m3\"),
                                        ^^^^^^^^^^^^^^^^";
    assert_eq!(unlocated_words(lowering_refusal), want_unlocated);
    assert_eq!(words, want_located);
}

pub fn run_a_rails_continuation_stops_at_a_terminal_on_its_metal() {
    let f = ok_lower("cells_through", "gf180mcuD");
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
            ("w_vss/stages.X1.vss.left_end-left", true),
            ("w_vss/stages.X1.vss.right_end-stages.X3.vss", true),
            ("w_vss/stages.X3.vss-right", false),
        ])
    );
    let cont = f.shape_box("w_vss/stages.X1.vss.right_end-stages.X3.vss", "m1");
    assert_eq!((cont.y0, cont.y1), (rail.y0, rail.y1));
    assert!(cont.x1 > terminal.x0);
    let plain = f.shape_box("w_vss/stages.X3.vss-right", "m1");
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
    assert!(runs.contains(&BTreeSet::from(["w_vss/stages.X3.vss-right"])));
    for run in &runs {
        assert!(
            run.iter().any(|n| exported.contains(n)),
            "{run:?} is no pin"
        );
    }
}

pub fn run_a_column_continues_a_cells_upright_rail_at_its_width() {
    for pdk in PDKS {
        let f = ok_lower("cells_upright", pdk);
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

pub fn run_a_piece_between_two_upright_rails_continues_the_lower_one() {
    for pdk in PDKS {
        let f = ok_lower("cells_upright_between", pdk);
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

pub fn run_a_continuation_of_an_upright_rail_stops_at_a_pin_that_it_crosses() {
    for pdk in PDKS {
        let f = ok_lower("cells_upright_blocked", pdk);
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

pub fn run_a_track_landed_on_its_rows_pin_by_a_via_on_its_layer_lowers_over_it() {
    let f = ok_lower("cells_over_terminal", "gf180mcuD");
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

pub fn run_columns_beyond_the_ends_of_rows_of_cells_lower_beyond_them() {
    let f = ok_lower("cells_outside_ends", "gf180mcuD");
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
                    assert!(r.x1 < bound.x0, "{column}+{row}: {r} vs {bound}");
                } else {
                    assert!(r.x0 > bound.x1, "{column}+{row}: {r} vs {bound}");
                }
            }
        }
    }
}

pub fn run_a_column_unordered_against_rows_of_cells_lowers_over_them() {
    let f = ok_lower("cells_unordered_open", "gf180mcuD");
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

/// A column unordered against a row of cells whose cell fills its layer,
/// which once stood beside the row, kept off the cell's fill: it takes no
/// order against the row's bound, which stands for no metal of the
/// routing, and keeps the spaces of the cells' own shapes on its layer,
/// objects of their own (proposals/done/fill_under_parents.md, step 2).
pub fn run_a_column_unordered_against_a_row_of_cells_that_fills_its_layer_lowers() {
    for pdk in PDKS {
        let mut f = ok_lower("cells_unordered_beside", pdk);
        assert!(
            !f.drawn.orders.iter().any(|o| {
                o.items.iter().any(|i| i == "row.wide")
                    && o.items.iter().any(|i| i.starts_with("c/"))
            }),
            "{pdk}: {:?}",
            f.drawn.orders
        );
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
        assert_eq!(f.over_reserved(), Vec::<String>::new(), "{pdk}");
    }
}

/// A column that `centred_on` fixes across a cell's interior, which once was
/// refused as it stood over the cell's fill on m3, lowers over it, and
/// `finish` takes it (proposals/done/fill_under_parents.md, step 2).
pub fn run_a_column_that_over_fixes_across_a_cells_interior_lowers_over_it() {
    for pdk in PDKS {
        let mut f = ok_lower("cells_unordered_across", pdk);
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
        assert!(
            run.iter()
                .any(|r| bound.x0 < r.x1 && r.x0 < bound.x1 && bound.y0 < r.y1 && r.y0 < bound.y1),
            "{pdk}: {run:?} vs {bound}"
        );
        assert_eq!(f.over_reserved(), Vec::<String>::new(), "{pdk}");
    }
}

pub fn run_a_column_over_a_cell_that_leaves_its_layer_open_lowers_in_a_mixed_row() {
    let mut f = ok_lower("cells_mixed_layers", "sky130A");
    let mixed = f.objects()["row.mixed"];
    // The row's bound stands for no metal of the routing, though a cell of
    // it states none of them open.
    assert!(
        !mixed.layers.iter().any(|l| l == "m3"),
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

pub fn run_rails_continued_across_the_seam_between_two_cells_lower_on_sky130a() {
    let mut f = ok_lower("cells_lowered", "sky130A");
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

pub fn run_a_column_unordered_against_a_row_lowers_on_its_gate_via_by_its_end() {
    for pdk in PDKS {
        let f = ok_lower("unordered", pdk);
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

/// A row of cells' own track over metal that its child fills, landed on
/// the child's pins, which once its order against the row's bound held off
/// the child and the lowering refused: it takes no order against its own
/// row and lowers over it, and `finish` takes it
/// (proposals/done/fill_under_parents.md, step 2, Open questions 2).
pub fn run_a_track_over_metal_that_a_child_fills_lowers_over_it() {
    let mut f = ok_lower("cells_reserved", "gf180mcuD");
    assert!(
        !f.graph.orders.iter().any(|o| {
            o.items.iter().any(|i| i == "row.wide")
                && o.items.iter().any(|i| i.starts_with("t_bias"))
        }),
        "{:?}",
        f.graph.orders
    );
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}
