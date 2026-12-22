// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Final 12 tests ported from `ledare/layout/stick/expansion/lowered_test.py`
//! (9 remaining `LoweredTest` tests + 3 `SubcellReservedTest` tests; MR E5,
//! `proposals/done/layout_in_rust.md`, step 17). The three of subcells
//! assert, since proposals/done/fill_under_parents.md's step 2, that a column
//! across a subcell's blocks lowers over them.
//!
//! All 12 cases send their lowering requests exclusively through production
//! `draw_lowering::lowered`, which E5's parity gate held at its merge.

use std::collections::{BTreeSet, HashMap};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as RectMessage, Shape};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing as graph;

use crate::{
    LoweredFixture, PDKS, PlacedFixture, SubcellSpec, cells_block, child_libraries, fixture_path,
    testdata_path,
};

fn ok_lower(fixture: &str, pdk: &str) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, false).unwrap_or_else(|err| {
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

pub fn run_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal() {
    for pdk in PDKS {
        let f = ok_lower("strap_pins", pdk);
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

pub fn run_a_straps_pin_between_landings_is_its_runs_own_piece() {
    let piece = "strap.mid.chain-b/chain.R1.b-chain.R2.a";
    for pdk in PDKS {
        let f = ok_lower("strap_span_joined", pdk);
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

pub fn run_a_pin_on_pieces_that_continue_a_rail_is_each_piece() {
    for pdk in PDKS {
        let f = ok_lower("cells_rail_pin_columns", pdk);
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

pub fn run_a_wires_pin_between_landings_is_its_runs_own_piece() {
    let piece = "w_mid/chain.R1.b-chain.R2.a";
    for pdk in PDKS {
        let f = ok_lower("wire_pin_landed", pdk);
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

pub fn run_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad() {
    // gf180mcuD's MIM bottom terminal holds a via's pad from the metal above,
    // and is the pin; it draws no routed shape.
    let f = LoweredFixture::lower_allowing_empty("strap_pin_mim", "gf180mcuD", false)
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
        "strap_pin_mim.stk:16:17: the strap strap.vss.cc takes one terminal alone as its pin, \
         and `cc`'s terminals of \"vss\" are 330 by 5130 nm of m4, which holds no pad of a via \
         from the metal above, 1180 by 1180 nm: make the pin a piece of its own, a strap on a \
         layer above it to a column, or a pin column (in fixture on sky130A)\n\
         \x20               s_vss := strap(\"vss\", contacts(cc, \"vss\")),\n\
         \x20               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\n"
    );
}

pub fn run_a_rows_end_under_when_places_a_column_by_the_variant() {
    for pdk in PDKS {
        let f = ok_lower("ends_when", pdk);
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

pub fn run_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires() {
    for pdk in PDKS {
        let f = ok_lower("strap_width", pdk);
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

pub fn run_a_straps_width_sizes_its_pieces_one_above_the_other() {
    for pdk in PDKS {
        let f = ok_lower("strap_width_rows", pdk);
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

pub fn run_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused() {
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
        "lone_terminal.stk:14:44: the wire of \"mid\" on `t_mid` takes one of `chain`'s \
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
    let Err(failed) = LoweredFixture::lower_expanded(placed, "lone_terminal.stk", expanded, false)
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

/// A column across a block that a subcell places, which once was refused
/// as it stood over the block's fill on m3 (`lowered_test.py`'s
/// `SubcellReservedTest`), lowers over it: a parent routes over a block on
/// `m1` to `m5`, where its fill gives way (proposals/done/fill_under_parents.md,
/// step 2), and `finish` takes it.
pub fn run_a_column_across_a_block_that_a_subcell_places_lowers_over_the_block() {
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
        \x20       interface = interface(\n\
        \x20           ports = [\n\
        \x20               port(\"bias\", contact_set(r, \"bias\")),\n\
        \x20           ],\n\
        \x20       ),\n\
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
        for (name, label, case_text, depth, want_mirror, want_rotation) in &cases {
            let tag = format!("subcell_reserved_{pdk}_{label}");
            let spec = SubcellSpec {
                tag: &tag,
                text: case_text,
                pdk_name: pdk,
                only: &["XK", "X5"],
                cells: &[(name, &[("X5", translate(0, 0))])],
                depth: *depth,
                shapes: &[],
            };
            let mut f = LoweredFixture::lower_subcell(&spec).unwrap_or_else(|err| {
                panic!(
                    "subcell_reserved ({pdk}, {label}) unexpectedly refused:\n{}",
                    err.refusal.failure.said()
                )
            });
            let placements: Vec<_> = f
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
            // The row's bound stands for no metal of the routing, and gives
            // the subcell's cell's box.
            let bound = f.objects()["row.wide"];
            assert!(
                !bound
                    .layers
                    .iter()
                    .any(|l| ["m1", "m2", "m3", "m4", "m5"].contains(&l.as_str())),
                "pdk={pdk} case={label}: {:?}",
                bound.layers
            );
            let [cell] = bound.cells.as_slice() else {
                panic!("pdk={pdk} case={label}: {:?}", bound.cells);
            };
            assert_eq!(cell.instance, *name, "pdk={pdk} case={label}");
            let cell_box = cell_tree::rect(cell.rect.as_option());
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
                run.iter().any(|r| cell_box.x0 < r.x1
                    && r.x0 < cell_box.x1
                    && cell_box.y0 < r.y1
                    && r.y0 < cell_box.y1),
                "pdk={pdk} case={label}: run={run:?} cell={cell_box:?}"
            );
            assert_eq!(
                f.over_reserved(),
                Vec::<String>::new(),
                "pdk={pdk} case={label}"
            );
        }
    }
}

pub fn run_a_column_across_a_subcells_empty_interior_lowers() {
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
            shapes: std::slice::from_ref(&stub),
        };
        let mut f = LoweredFixture::lower_subcell(&spec).unwrap_or_else(|err| {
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
        assert_eq!(cell_bound.instance, "held", "mirrored={mirrored}");
        let held_box = cell_tree::rect(cell_bound.rect.as_option());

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
        let cell_box = requested.rect(&Rect::new(60_000, 0, 90_000, 30_000));
        assert_eq!(
            (cell_box.x0, cell_box.x1),
            want_x,
            "mirrored={mirrored}: cell_box={cell_box:?}"
        );
        let held = requested.rect(&Rect::new(0, 0, 90_000, 30_000));
        assert_eq!(held_box, held, "mirrored={mirrored}");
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
        assert_eq!(
            f.over_reserved(),
            Vec::<String>::new(),
            "mirrored={mirrored}"
        );
    }
}

pub fn run_a_column_over_a_block_of_a_subcell_lowers() {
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
        shapes: &[],
    };
    let mut f = LoweredFixture::lower_subcell(&spec).unwrap_or_else(|err| {
        panic!(
            "subcell_mixed unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    });
    // The row's bound stands for no metal of the routing and gives the
    // subcell's cell's box.
    let row_mixed = f.objects()["row.mixed"];
    assert!(
        !row_mixed
            .layers
            .iter()
            .any(|l| ["m1", "m2", "m3", "m4", "m5"].contains(&l.as_str())),
        "{:?}",
        row_mixed.layers
    );
    let [cell] = row_mixed.cells.as_slice() else {
        panic!("{:?}", row_mixed.cells);
    };
    assert_eq!(cell.instance, "held");
    let held = cell_tree::rect(cell.rect.as_option());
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
    assert!(
        run.iter()
            .any(|r| held.x0 < r.x1 && r.x0 < held.x1 && r.y0 < held.y1),
        "run={run:?} held={held:?}"
    );
    assert_eq!(f.over_reserved(), Vec::<String>::new());
}

/// A column declared in frame 1 whose landings are all in frames 0 and 2
/// (`drop`), and a single-`to` column whose only landing is in frame 0
/// (`pin_m4`), lower and draw in their `columns` order strictly left of
/// frame 1's neighbour column (`nbr`) and row (`pair`) without any manual
/// `left_of` statement (`docs/proposals/done/frame_fill.md`, step 13).
pub fn run_a_foreign_only_drop_column_draws_in_columns_order() {
    for pdk in PDKS {
        let f = ok_lower("foreign_column_drop", pdk);
        let m3_box = |prefix: &str| -> Rect {
            let rects: Vec<Rect> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|o| {
                    let s = o.shape.as_option()?;
                    (o.owner.starts_with(prefix) && s.layer == "m3")
                        .then(|| cell_tree::rect(s.rect.as_option()))
                })
                .collect();
            Rect::bounding(rects).unwrap_or_else(|| panic!("{pdk}: no m3 shapes for {prefix}"))
        };
        let m4_box = |prefix: &str| -> Rect {
            let rects: Vec<Rect> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|o| {
                    let s = o.shape.as_option()?;
                    (o.owner.starts_with(prefix) && s.layer == "m4")
                        .then(|| cell_tree::rect(s.rect.as_option()))
                })
                .collect();
            Rect::bounding(rects).unwrap_or_else(|| panic!("{pdk}: no m4 shapes for {prefix}"))
        };
        let drop_m3 = m3_box("drop/");
        let nbr_m3 = m3_box("nbr@");
        let pin_m4 = m4_box("pin_m4/");
        let pair_bound = cell_tree::rect(f.objects()["row.pair"].rect.as_option());
        assert!(
            drop_m3.x1 < nbr_m3.x0,
            "{pdk}: drop {drop_m3:?} must stand left of nbr {nbr_m3:?}"
        );
        assert!(
            drop_m3.x1 < pair_bound.x0,
            "{pdk}: drop {drop_m3:?} must stand left of pair {pair_bound:?}"
        );
        assert!(
            pin_m4.x1 < pair_bound.x0,
            "{pdk}: pin_m4 {pin_m4:?} must stand left of pair {pair_bound:?}"
        );
    }
}

/// Two m3 columns (`up` and `down`) leaving one wide cell pin in opposite
/// directions take no bound `left_of(up, down)` order (`runs_meet_joined`), so
/// an explicit reversed chain `down < middle < up` passes front-end check,
/// expands without a false cycle, and draws in `down < middle < up` x-order on
/// both PDKs.
pub fn run_two_columns_on_shared_wide_pin_draw_reversed_explicit_chain() {
    for pdk in PDKS {
        let desc = rows_cases::descriptor(pdk);
        let (package, modules) = cells_block(desc.clone(), Some(&["XK"]));
        let kids: Vec<(String, Vec<u8>)> = child_libraries(&modules, pdk)
            .into_iter()
            .map(|(label, bytes)| {
                let mut lib = Library::decode_from_slice(&bytes).expect("decode child library");
                for cell in &mut lib.cells {
                    if let Some(cell_rust_proto::ledare::cell::Body::Geometry(geom)) =
                        &mut cell.body
                    {
                        for shape in &mut geom.shapes {
                            if shape.layer == "m3"
                                && shape.net == "p"
                                && let Some(r) = shape.rect.as_option_mut()
                            {
                                r.x1 = 2200;
                            }
                        }
                        for pin in &mut geom.pins {
                            if pin.layer == "m3"
                                && pin.net == "p"
                                && let Some(r) = pin.rect.as_option_mut()
                            {
                                r.x1 = 2200;
                            }
                        }
                    }
                }
                (label, lib.encode_to_vec())
            })
            .collect();
        let placed = PlacedFixture::place_with(
            "cells_order_pin_shared_chain",
            pdk,
            &desc,
            &package,
            kids,
            fixture_path("cells_order_pin_shared_chain"),
        );
        let expanded = placed.expand();
        let f = LoweredFixture::lower_expanded(
            placed,
            "cells_order_pin_shared_chain.stk",
            expanded,
            true,
        )
        .unwrap_or_else(|err| {
            panic!(
                "cells_order_pin_shared_chain ({pdk}) unexpectedly refused:\n{}",
                err.refusal.failure.said()
            )
        });
        assert!(
            !f.graph
                .orders
                .iter()
                .any(|o| o.label == "left_of(up, down)"),
            "{pdk}: shared cell pin must not emit left_of(up, down)"
        );
        let m3_box = |prefix: &str| -> Rect {
            let rects: Vec<Rect> = f
                .drawn
                .shapes
                .iter()
                .filter_map(|o| {
                    let s = o.shape.as_option()?;
                    (o.owner.starts_with(prefix) && s.layer == "m3")
                        .then(|| cell_tree::rect(s.rect.as_option()))
                })
                .collect();
            Rect::bounding(rects).unwrap_or_else(|| panic!("{pdk}: no m3 shapes for {prefix}"))
        };
        let down_m3 = m3_box("down/");
        let high_m3 = m3_box("high.bias/");
        let up_m3 = m3_box("up/");
        assert!(
            down_m3.x1 < high_m3.x1,
            "{pdk}: down {down_m3:?} must stand left of middle at high wire end {high_m3:?}"
        );
        assert!(
            high_m3.x1 < up_m3.x0,
            "{pdk}: middle at high wire end {high_m3:?} must stand left of up {up_m3:?}"
        );
    }
}
