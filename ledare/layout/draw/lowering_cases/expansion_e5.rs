//! Final 12 tests ported from `ledare/layout/stick/expansion/lowered_test.py`
//! (9 remaining `LoweredTest` tests + 3 `SubcellReservedTest` tests; MR E5,
//! `proposals/layout_in_rust.md`, step 17).
//!
//! All 12 cases send their lowering requests exclusively through production
//! `draw_lowering::lowered` and are listed in `cases()`, as E5's parity gate
//! held them.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing as graph;
use lowering_rust_proto::ledare::lowering;

use crate::{LoweredFixture, PDKS, PlacedFixture, SubcellSpec, testdata_path, unlocated_words};

const LOWERED_PREFIX: &str = "ledare.layout.stick.expansion.lowered_test.LoweredTest.";
const SUBCELL_PREFIX: &str = "ledare.layout.stick.expansion.lowered_test.SubcellReservedTest.";

type CaseEntry = (
    &'static str,
    &'static str,
    fn(&mut Vec<lowering::LoweringRequest>),
);

/// All 12 E5 lowering cases whose requests are captured from production
/// `draw_lowering::lowered`, in Python definition order.
const PARITY_CASES: &[CaseEntry] = &[
    (
        LOWERED_PREFIX,
        "test_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal",
        run_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal,
    ),
    (
        LOWERED_PREFIX,
        "test_a_straps_pin_between_landings_is_its_runs_own_piece",
        run_a_straps_pin_between_landings_is_its_runs_own_piece,
    ),
    (
        LOWERED_PREFIX,
        "test_a_pin_on_pieces_that_continue_a_rail_is_each_piece",
        run_a_pin_on_pieces_that_continue_a_rail_is_each_piece,
    ),
    (
        LOWERED_PREFIX,
        "test_a_wires_pin_between_landings_is_its_runs_own_piece",
        run_a_wires_pin_between_landings_is_its_runs_own_piece,
    ),
    (
        LOWERED_PREFIX,
        "test_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad",
        run_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad,
    ),
    (
        LOWERED_PREFIX,
        "test_a_rows_end_under_when_places_a_column_by_the_variant",
        run_a_rows_end_under_when_places_a_column_by_the_variant,
    ),
    (
        LOWERED_PREFIX,
        "test_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires",
        run_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires,
    ),
    (
        LOWERED_PREFIX,
        "test_a_straps_width_sizes_its_pieces_one_above_the_other",
        run_a_straps_width_sizes_its_pieces_one_above_the_other,
    ),
    (
        LOWERED_PREFIX,
        "test_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused",
        run_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused,
    ),
    (
        SUBCELL_PREFIX,
        "test_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block",
        run_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block,
    ),
    (
        SUBCELL_PREFIX,
        "test_a_column_across_a_subcells_empty_interior_lowers",
        run_a_column_across_a_subcells_empty_interior_lowers,
    ),
    (
        SUBCELL_PREFIX,
        "test_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers",
        run_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers,
    ),
];

/// All 12 E5 drawer-captured lowering cases by full Python test ID.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    PARITY_CASES
        .iter()
        .map(|&(prefix, name, run)| {
            let mut reqs = Vec::new();
            run(&mut reqs);
            let id: &'static str = Box::leak(format!("{prefix}{name}").into_boxed_str());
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

fn translate(x: i64, y: i64) -> Transform {
    Transform {
        x,
        y,
        rotation: 0,
        mirror: false,
    }
}

fn column_x(points: &HashMap<&str, (i64, i64)>, col: &str) -> i64 {
    let prefix = format!("{col}@");
    let xs: BTreeSet<i64> = points
        .iter()
        .filter_map(|(n, &(x, _))| n.starts_with(&prefix).then_some(x))
        .collect();
    assert_eq!(
        xs.len(),
        1,
        "expected a single x for points starting with {prefix:?}, got {xs:?}"
    );
    *xs.first().expect("non-empty xs")
}

fn drawn_pins_for<'a>(f: &'a LoweredFixture, net: &str) -> Vec<(&'a str, Rect)> {
    f.drawn
        .pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| {
            let s = p.shape.as_option().expect("pin shape");
            (s.layer.as_str(), cell_tree::rect(s.rect.as_option()))
        })
        .collect()
}

pub fn run_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("strap_pins", pdk, recorded);
        let mut non_vdd: Vec<(&str, &str)> = f
            .graph
            .exports
            .iter()
            .filter(|e| e.net != "vdd")
            .map(|e| (e.net.as_str(), e.segment.as_str()))
            .collect();
        non_vdd.sort_unstable();
        assert_eq!(
            non_vdd,
            vec![
                ("mid", "chain.R1.b"),
                ("outn", "strap.outn.load-load.gate/load.outn.sd.1"),
                (
                    "outn",
                    "strap.outn.load-load.gate/load.outn.sd.1-load.outn.gate.0",
                ),
                ("outp", "strap.outp.load-pair/pair.outp.sd.3-load.outp.sd.2"),
                ("vss", "strap.vss.ground-vss_b/vss_a-vss_b"),
            ],
            "pdk={pdk}"
        );
        // A strap beside a rail, `pin = True`, is a pin of its whole straight
        // run, as a wire's is.
        let vdd: Vec<(&str, bool)> = f
            .graph
            .exports
            .iter()
            .filter(|e| e.net == "vdd")
            .map(|e| (e.segment.as_str(), e.run))
            .collect();
        assert_eq!(
            vdd,
            vec![("strap.vdd.top-vdd_a/top-vdd_a", true)],
            "pdk={pdk}"
        );

        // The lone terminal's pin is its own metal, with no segment: the
        // terminal as the rows placed it.
        let terminal = f.row_pins()["chain.R1.b"];
        assert_eq!(
            drawn_pins_for(&f, "mid"),
            vec![(
                terminal.layer.as_str(),
                cell_tree::rect(terminal.rect.as_option()),
            )],
            "pdk={pdk}"
        );
        let pin_nets: BTreeSet<&str> = f.drawn.pins.iter().map(|p| p.net.as_str()).collect();
        assert_eq!(
            pin_nets,
            BTreeSet::from(["mid", "outn", "outp", "vdd", "vss"]),
            "pdk={pdk}"
        );
    }
}

pub fn run_a_straps_pin_between_landings_is_its_runs_own_piece(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let piece = "strap.mid.chain-b/chain.R1.b-chain.R2.a";
    for pdk in PDKS {
        let f = ok_lower("strap_span_joined", pdk, recorded);
        let exports: Vec<(&str, &str)> = f
            .graph
            .exports
            .iter()
            .map(|e| (e.net.as_str(), e.segment.as_str()))
            .collect();
        assert_eq!(exports, vec![("mid", piece)], "pdk={pdk}");
        let mid_pins = drawn_pins_for(&f, "mid");
        let [(pin_layer, pin_rect)] = mid_pins.as_slice() else {
            panic!("pdk={pdk}: expected 1 mid pin, got {mid_pins:?}");
        };
        let drawn: Vec<(&str, Rect)> = f
            .drawn
            .shapes
            .iter()
            .filter(|o| o.owner == piece)
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                (s.layer.as_str(), cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert_eq!(drawn, vec![(*pin_layer, *pin_rect)], "pdk={pdk}");
        assert_eq!(*pin_layer, "m2", "pdk={pdk}");
        let points = f.points();
        let a = column_x(&points, "a");
        let b = column_x(&points, "b");
        assert!(a < b, "pdk={pdk}: a={a} b={b}");
        assert!(pin_rect.x0 <= a, "pdk={pdk}: {pin_rect:?} a={a}");
        assert!(pin_rect.x1 >= b, "pdk={pdk}: {pin_rect:?} b={b}");
    }
}

pub fn run_a_pin_on_pieces_that_continue_a_rail_is_each_piece(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("cells_rail_pin_columns", pdk, recorded);
        let exports: Vec<(&str, &[String])> = f
            .graph
            .exports
            .iter()
            .map(|e| (e.segment.as_str(), e.parts.as_slice()))
            .collect();
        assert_eq!(exports.len(), 2, "pdk={pdk}: {exports:?}");
        assert!(
            exports.iter().all(|(_, parts)| parts.is_empty()),
            "pdk={pdk}: {exports:?}"
        );
        let continuing: BTreeSet<&str> = f
            .graph
            .segments
            .iter()
            .filter(|s| s.continues)
            .map(|s| s.name.as_str())
            .collect();
        assert!(
            exports
                .iter()
                .all(|(segment, _)| continuing.contains(segment)),
            "pdk={pdk}: {exports:?} vs continuing {continuing:?}"
        );
        let pins = drawn_pins_for(&f, "vss");
        assert_eq!(pins.len(), 2, "pdk={pdk}: {pins:?}");
    }
}

pub fn run_a_wires_pin_between_landings_is_its_runs_own_piece(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let piece = "t.mid/chain.R1.b-chain.R2.a";
    for pdk in PDKS {
        let f = ok_lower("wire_pin_landed", pdk, recorded);
        let exports: Vec<(&str, &str)> = f
            .graph
            .exports
            .iter()
            .map(|e| (e.net.as_str(), e.segment.as_str()))
            .collect();
        assert_eq!(exports, vec![("mid", piece)], "pdk={pdk}");
        let mid_pins = drawn_pins_for(&f, "mid");
        let [(pin_layer, pin_rect)] = mid_pins.as_slice() else {
            panic!("pdk={pdk}: expected 1 mid pin, got {mid_pins:?}");
        };
        let drawn: Vec<(&str, Rect)> = f
            .drawn
            .shapes
            .iter()
            .filter(|o| o.owner == piece)
            .map(|o| {
                let s = o.shape.as_option().expect("shape");
                (s.layer.as_str(), cell_tree::rect(s.rect.as_option()))
            })
            .collect();
        assert_eq!(drawn, vec![(*pin_layer, *pin_rect)], "pdk={pdk}");
        let points = f.points();
        let a = column_x(&points, "a");
        let b = column_x(&points, "b");
        assert!(a < b, "pdk={pdk}: a={a} b={b}");
        assert!(pin_rect.x0 <= a, "pdk={pdk}: {pin_rect:?} a={a}");
        assert!(pin_rect.x1 >= b, "pdk={pdk}: {pin_rect:?} b={b}");
    }
}

pub fn run_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    // gf180mcuD's MIM bottom terminal holds a via's pad from the metal above,
    // and is the pin; it draws no routed shape.
    let f = LoweredFixture::lower_allowing_empty("strap_pin_mim", "gf180mcuD", false, recorded)
        .unwrap_or_else(|err| {
            panic!(
                "strap_pin_mim (gf180mcuD) unexpectedly refused:\n{}",
                err.refusal.failure.said()
            )
        });
    let exports: Vec<(&str, &str)> = f
        .graph
        .exports
        .iter()
        .map(|e| (e.net.as_str(), e.segment.as_str()))
        .collect();
    assert_eq!(exports, vec![("vss", "cc.C1.b")]);
    assert!(
        f.drawn.shapes.is_empty(),
        "expected no routed shapes, got {:?}",
        f.drawn.shapes
    );
    let terminal = f.row_pins()["cc.C1.b"];
    let drawn_pins: Vec<(&str, &str, Rect)> = f
        .drawn
        .pins
        .iter()
        .map(|p| {
            let s = p.shape.as_option().expect("pin shape");
            (
                p.net.as_str(),
                s.layer.as_str(),
                cell_tree::rect(s.rect.as_option()),
            )
        })
        .collect();
    assert_eq!(
        drawn_pins,
        vec![(
            "vss",
            terminal.layer.as_str(),
            cell_tree::rect(terminal.rect.as_option()),
        )]
    );

    // sky130A's MIM bottom terminal is a 330 nm strip of m4 where a via4's pad
    // is 1180 nm, holds none, and `stick_expand` refuses the strap.
    let placed = PlacedFixture::place("strap_pin_mim", "sky130A", false);
    let ran = placed.expand_raw();
    assert_eq!(
        ran.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stderr), "");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "strap_pin_mim.stk:12:17: the strap strap.vss.cc takes one terminal alone as its pin, \
         and `cc`'s terminals of \"vss\" are 330 by 5130 nm of m4, which holds no pad of a via \
         from the metal above, 1180 by 1180 nm: make the pin a piece of its own, a strap on a \
         layer above it to a column, or a pin column (in fixture on sky130A)\n\
         \x20               strap(\"vss\", contacts(cc, \"vss\"), pin = True),\n\
         \x20               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    );
}

pub fn run_a_rows_end_under_when_places_a_column_by_the_variant(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("ends_when", pdk, recorded);
        let points = f.points();
        let a = column_x(&points, "a");
        let d = column_x(&points, "d");
        let rows = f.rows.rows.as_option().expect("placed rows");
        let pairs: Vec<_> = rows.rows.iter().filter(|r| r.name == "pair").collect();
        let [pair] = pairs.as_slice() else {
            panic!("pdk={pdk}: expected 1 pair row, got {}", pairs.len());
        };
        let env = cell_tree::rect(pair.envelope.as_option());
        let orders: BTreeSet<&str> = f.graph.orders.iter().map(|o| o.label.as_str()).collect();
        if pdk == "gf180mcuD" {
            assert!(env.x0 <= a && a <= env.x1, "pdk={pdk}: a={a} env={env:?}");
            assert!(env.x0 <= d && d <= env.x1, "pdk={pdk}: d={d} env={env:?}");
            assert!(!orders.contains("left_of(pair, d)"), "pdk={pdk}");
        } else {
            assert!(a < env.x0, "pdk={pdk}: a={a} env={env:?}");
            assert!(d > env.x1, "pdk={pdk}: d={d} env={env:?}");
            assert!(orders.contains("left_of(pair, d)"), "pdk={pdk}");
        }
    }
}

pub fn run_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("strap_width", pdk, recorded);
        let widths: HashMap<&str, i64> = f
            .graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s.width))
            .collect();
        let strap: Vec<&str> = widths
            .keys()
            .copied()
            .filter(|n| n.starts_with("strap.vss."))
            .collect();
        assert!(!strap.is_empty(), "pdk={pdk}: {widths:?}");
        let strap_widths: BTreeSet<i64> = strap.iter().map(|n| widths[n]).collect();
        assert_eq!(strap_widths, BTreeSet::from([1000]), "pdk={pdk}");
        assert_eq!(widths["t.vss/va-vb"], 0, "pdk={pdk}");

        let across = |pieces: &[&str]| -> BTreeSet<i64> {
            let found: BTreeSet<i64> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|o| {
                    let s = o.shape.as_option()?;
                    if pieces.contains(&o.owner.as_str()) && s.layer == "m2" {
                        let r = cell_tree::rect(s.rect.as_option());
                        Some((r.x1 - r.x0).min(r.y1 - r.y0))
                    } else {
                        None
                    }
                })
                .collect();
            assert!(!found.is_empty(), "pdk={pdk}: pieces={pieces:?}");
            found
        };

        let least = f.inputs.tech.width("m2").expect("m2 width");
        assert_eq!(across(&strap), BTreeSet::from([1000]), "pdk={pdk}");
        assert_eq!(
            across(&["t.vss/va-vb"]),
            BTreeSet::from([least]),
            "pdk={pdk}"
        );
    }
}

pub fn run_a_straps_width_sizes_its_pieces_one_above_the_other(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    for pdk in PDKS {
        let f = ok_lower("strap_width_rows", pdk, recorded);
        let widths: HashMap<&str, i64> = f
            .graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s.width))
            .collect();
        let layers: HashMap<&str, &str> = f
            .graph
            .segments
            .iter()
            .map(|s| (s.name.as_str(), s.layer.as_str()))
            .collect();
        let mut vertical: Vec<&str> = widths
            .keys()
            .copied()
            .filter(|n| n.starts_with("strap.outp."))
            .collect();
        vertical.sort_unstable();
        assert!(!vertical.is_empty(), "pdk={pdk}: {widths:?}");
        let v_widths: BTreeSet<i64> = vertical.iter().map(|n| widths[n]).collect();
        assert_eq!(v_widths, BTreeSet::from([1000]), "pdk={pdk}");
        let layer = layers[vertical[0]];
        let across: BTreeSet<i64> = f
            .drawn
            .shapes
            .iter()
            .filter_map(|o| {
                let s = o.shape.as_option()?;
                if vertical.contains(&o.owner.as_str()) && s.layer == layer {
                    let r = cell_tree::rect(s.rect.as_option());
                    Some((r.x1 - r.x0).min(r.y1 - r.y0))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(across, BTreeSet::from([1000]), "pdk={pdk}");
    }
}

pub fn run_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let placed = PlacedFixture::place("lone_terminal", "gf180mcuD", false);
    let ran = placed.expand_raw();
    assert_eq!(
        ran.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&ran.stderr), "");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "lone_terminal.stk:11:44: the wire of \"mid\" on `t_mid` takes one of `chain`'s \
         terminals of \"mid\" alone, on its own metal, m1, so it draws nothing beyond the \
         terminal (in fixture on gf180mcuD)\n\
         \x20               t_mid := track(wire(\"mid\", contacts(chain, \"mid\"), layer = \"m1\")),\n\
         \x20                                          ^^^^^^^^^^^^^^^^^^^^^^\n"
    );

    // The graph that it would make, the terminal's pin alone, which the
    // lowering refuses.
    let lone = graph::Graph {
        nodes: vec![graph::Node {
            kind: Some(graph::node::Kind::Pin(Box::new(graph::Pin {
                name: "chain.R1.b".into(),
                source: "chain.R1.b".into(),
                native_area: graph::pin::NativeArea::OFF.into(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        segments: Vec::new(),
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(lone),
        ..Default::default()
    };
    let Err(failed) =
        LoweredFixture::lower_expanded(placed, "lone_terminal.stk", expanded, false, recorded)
    else {
        panic!("lone_terminal 1-node graph unexpectedly lowered");
    };
    let draw_inputs::Failure::Refused(words) = &failed.refusal.failure else {
        panic!("expected Refused, got {:?}", failed.refusal.failure);
    };
    assert_eq!(
        words,
        "chain.R1.b: terminal has no incident segment or via on its layer"
    );
}

pub fn run_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let text = std::fs::read_to_string(testdata_path("subcell_reserved"))
        .expect("read subcell_reserved.stk");
    let outer = "def wrap():\n\
        \x20   return layout(\n\
        \x20       frames = [\n\
        \x20           frame(\n\
        \x20               columns = [\n\
        \x20                   left_end(r),\n\
        \x20                   right_end(r),\n\
        \x20               ],\n\
        \x20               rows = [\n\
        \x20                   r := cells(held()),\n\
        \x20               ],\n\
        \x20           ),\n\
        \x20       ],\n\
        \x20       statements = [\n\
        \x20           pass_through(r),\n\
        \x20       ],\n\
        \x20   )\n\n\n";
    // Note: the depth-two `nested` case starts from a prebuilt `wrap` cell
    // that already places `X5`, matching `lowered_test.py::SubcellReservedTest`'s
    // own boundary; placement and finishing of `held` inside `wrap` are not
    // exercised here.
    let cases = [
        ("held", "upright", text.clone(), 1usize, false, 0i32),
        (
            "held",
            "mirrored",
            text.replace("cells(held())", r#"cells(held(), mirrored = ["held"])"#),
            1,
            true,
            180,
        ),
        (
            "held",
            "turned",
            text.replace("cells(held())", r#"cells(held(), turned = {"held": 180})"#),
            1,
            false,
            180,
        ),
        (
            "held",
            "quarter",
            text.replace("cells(held())", r#"cells(held(), turned = {"held": 90})"#),
            1,
            false,
            90,
        ),
        (
            "wrap",
            "nested",
            text.replacen("\nlayout(\n", &format!("\n{outer}layout(\n"), 1)
                .replace("wide := cells(held())", "wide := cells(wrap())"),
            2,
            false,
            0,
        ),
    ];
    for pdk in PDKS {
        let want_unlocated = if pdk == "gf180mcuD" {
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
Change what these rows state, or the explicit path. No detour was chosen."
        } else {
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
Change what these rows state, or the explicit path. No detour was chosen."
        };
        for (name, label, case_text, depth, want_mirror, want_rotation) in &cases {
            let tag = format!("subcell_reserved_{pdk}_{label}");
            let spec = SubcellSpec {
                tag: &tag,
                text: case_text,
                pdk_name: pdk,
                only: &["XK", "X5"],
                cells: &[(name, &[("X5", translate(0, 0))])],
                depth: *depth,
                opened: &[],
                shapes: &[],
            };
            let Err(failed) = LoweredFixture::lower_subcell(&spec, recorded) else {
                panic!("subcell_reserved ({pdk}, {label}) unexpectedly lowered");
            };
            let placements: Vec<_> = failed
                .rows
                .placed_rows
                .iter()
                .flat_map(|r| &r.placements)
                .filter(|p| p.name == *name)
                .collect();
            let [placement] = placements.as_slice() else {
                panic!(
                    "pdk={pdk} case={label}: expected 1 {name} placement, got {}",
                    placements.len()
                );
            };
            assert_eq!(
                (placement.mirror, placement.rotation),
                (*want_mirror, *want_rotation),
                "pdk={pdk} case={label}: unexpected subcell orientation"
            );
            let lowering_refusal = failed
                .refusal
                .lowering
                .as_deref()
                .unwrap_or_else(|| panic!("pdk={pdk} case={label}: expected lowering refusal"));
            let failure = lowering_refusal
                .failure
                .as_ref()
                .expect("structured failure");
            assert!(
                matches!(
                    failure.failure,
                    Some(lowering::failure::Failure::Unproven(_))
                ),
                "pdk={pdk} case={label}: expected Unproven, got {:?}",
                failure.failure
            );
            let unlocated = unlocated_words(lowering_refusal);
            let located = failed.refusal.failure.said();
            assert_eq!(
                unlocated, want_unlocated,
                "pdk={pdk} case={label}: unlocated mismatch"
            );
            let wide_line = match *label {
                "upright" => "                wide := cells(held()),",
                "mirrored" => r#"                wide := cells(held(), mirrored = ["held"]),"#,
                "turned" => r#"                wide := cells(held(), turned = {"held": 180}),"#,
                "quarter" => r#"                wide := cells(held(), turned = {"held": 90}),"#,
                "nested" => "                wide := cells(wrap()),",
                other => unreachable!("{other}"),
            };
            let carets = "^".repeat(wide_line.trim().trim_end_matches(',').len());
            let located_body = want_unlocated
                .replace("c/bottom-planks", "c/bottom-planks (layout:6:17)")
                .replace("row.wide", "row.wide (layout:16:17)")
                .replace("c.bottom ", "c.bottom (layout:6:17) ")
                .replace(
                    "c@strap.bias.planks-c:",
                    "c@strap.bias.planks-c (layout:19:32):",
                );
            let want_located = format!(
                "{located_body}\n\
Where the diagram writes them:\n\
layout:6:17: c/bottom-planks: a piece of `c`\n\
\x20               c := column(\n\
\x20               ^^^^^^^^^^^^\n\
layout:16:17: row.wide: the bound of `wide`, as the rows place it\n\
{wide_line}\n\
\x20               {carets}\n\
layout:6:17: c.bottom: the end of `c` at the cell's bottom edge\n\
\x20               c := column(\n\
\x20               ^^^^^^^^^^^^\n\
layout:19:32: c@strap.bias.planks-c: the pin of `c` on one of `planks`'s pins of \"bias\", which it stands on on its own metal, m3\n\
\x20               strap(\"bias\", [contacts(planks, \"bias\"), c], layer = \"m3\"),\n\
\x20                              ^^^^^^^^^^^^^^^^^^^^^^^^"
            );
            assert_eq!(
                located, want_located,
                "pdk={pdk} case={label}: located mismatch"
            );
        }
    }
}

pub fn run_a_column_across_a_subcells_empty_interior_lowers(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let text = std::fs::read_to_string(testdata_path("subcell_reserved"))
        .expect("read subcell_reserved.stk");
    let stub = Shape {
        layer: "m1".into(),
        net: "bias".into(),
        rect: MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 400,
            y1: 400,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mirrored_text = text.replace("cells(held())", r#"cells(held(), mirrored = ["held"])"#);
    for (mirrored, want_mirror, want_rotation, want_x, case_text) in [
        (false, false, 0i32, (15_000i64, 45_000i64), text.as_str()),
        (
            true,
            true,
            180i32,
            (-45_000i64, -15_000i64),
            mirrored_text.as_str(),
        ),
    ] {
        let tag = if mirrored {
            "subcell_empty_mirrored"
        } else {
            "subcell_empty_upright"
        };
        let spec = SubcellSpec {
            tag,
            text: case_text,
            pdk_name: "sky130A",
            only: &["XK", "X5"],
            cells: &[("held", &[("X5", translate(60_000, 0))])],
            depth: 1,
            opened: &[],
            shapes: std::slice::from_ref(&stub),
        };
        let mut f = LoweredFixture::lower_subcell(&spec, recorded).unwrap_or_else(|err| {
            panic!(
                "subcell empty interior (mirrored={mirrored}) unexpectedly refused:\n{}",
                err.refusal.failure.said()
            )
        });

        let [cell_bound] = f.objects()["row.wide"].cells.as_slice() else {
            panic!(
                "mirrored={mirrored}: expected 1 cell in row.wide, got {:?}",
                f.objects()["row.wide"].cells
            );
        };
        assert_eq!(cell_bound.instance, "X5", "mirrored={mirrored}");
        assert!(
            cell_bound.layers.iter().any(|l| l == "m3"),
            "mirrored={mirrored}: {:?}",
            cell_bound.layers
        );
        assert!(
            !cell_bound.layers.iter().any(|l| l == "m4"),
            "mirrored={mirrored}: {:?}",
            cell_bound.layers
        );
        let cell_box = cell_tree::rect(cell_bound.rect.as_option());

        let placements: Vec<_> = f
            .rows
            .placed_rows
            .iter()
            .flat_map(|r| &r.placements)
            .filter(|p| p.name == "held")
            .collect();
        let [placement] = placements.as_slice() else {
            panic!(
                "mirrored={mirrored}: expected 1 held placement, got {}",
                placements.len()
            );
        };
        assert_eq!(
            (placement.mirror, placement.rotation),
            (want_mirror, want_rotation),
            "mirrored={mirrored}: unexpected held orientation"
        );
        let requested = Transform {
            x: placement.x,
            y: placement.y,
            rotation: want_rotation,
            mirror: want_mirror,
        };
        assert_eq!(
            cell_box,
            requested.rect(&Rect::new(60_000, 0, 90_000, 30_000)),
            "mirrored={mirrored}"
        );
        assert_eq!(
            (cell_box.x0, cell_box.x1),
            want_x,
            "mirrored={mirrored}: cell_box={cell_box:?}"
        );
        let held = requested.rect(&Rect::new(0, 0, 90_000, 30_000));
        assert_eq!(
            (held.x0, held.x1),
            (-45_000, 45_000),
            "mirrored={mirrored}: held={held:?}"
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
        let inside: Vec<Rect> = run
            .iter()
            .copied()
            .filter(|r| held.x0 <= r.x0 && r.x1 <= held.x1 && r.y0 < held.y1 && held.y0 < r.y1)
            .collect();
        assert!(
            !inside.is_empty(),
            "mirrored={mirrored}: run={run:?} held={held:?}"
        );
        for r in &run {
            assert!(
                !(cell_box.x0 < r.x1
                    && r.x0 < cell_box.x1
                    && cell_box.y0 < r.y1
                    && r.y0 < cell_box.y1),
                "mirrored={mirrored}: r={r:?} overlaps cell_box={cell_box:?}"
            );
        }
        assert_eq!(
            f.over_reserved(),
            Vec::<String>::new(),
            "mirrored={mirrored}"
        );
    }
}

pub fn run_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers(
    recorded: &mut Vec<lowering::LoweringRequest>,
) {
    let text =
        std::fs::read_to_string(testdata_path("subcell_mixed")).expect("read subcell_mixed.stk");
    let spec = SubcellSpec {
        tag: "subcell_mixed",
        text: &text,
        pdk_name: "sky130A",
        only: &["XK", "XV"],
        cells: &[(
            "held",
            &[("XK", translate(0, 0)), ("XV", translate(3000, 0))],
        )],
        depth: 1,
        opened: &["m4"],
        shapes: &[],
    };
    let mut f = LoweredFixture::lower_subcell(&spec, recorded).unwrap_or_else(|err| {
        panic!(
            "subcell_mixed unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    });
    let row_mixed = f.objects()["row.mixed"];
    assert!(
        row_mixed.layers.iter().any(|l| l == "m3"),
        "{:?}",
        row_mixed.layers
    );
    let boxes: BTreeMap<&str, Rect> = row_mixed
        .cells
        .iter()
        .map(|c| (c.instance.as_str(), cell_tree::rect(c.rect.as_option())))
        .collect();
    assert_eq!(boxes.keys().copied().collect::<Vec<_>>(), vec!["XK", "XV"]);
    let layers: HashMap<&str, &[String]> = row_mixed
        .cells
        .iter()
        .map(|c| (c.instance.as_str(), c.layers.as_slice()))
        .collect();
    assert!(
        !layers["XK"].iter().any(|l| l == "m3"),
        "{:?}",
        layers["XK"]
    );
    assert!(layers["XV"].iter().any(|l| l == "m3"), "{:?}", layers["XV"]);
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
        "run={run:?} xk={xk:?}"
    );
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}
