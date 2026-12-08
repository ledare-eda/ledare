// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Unit tests for `cell_cuts.rs`: cross-subcell / cross-block stated single-cut
// comparison across whole-net statements, named routing vias, named gate heads,
// nested `SubcellScope`s, nested child blocks, unstated-cut exclusion, fast
// paths, and layout-specific author syntax in diagnostics.

use super::*;
use buffa::{Inline, MessageField};
use cell_rust_proto::ledare::{
    Cell, Library, Pin as ProtoPin, Placement as ProtoPlacement, Rect as ProtoRect,
    Shape as ProtoShape, SizedCut, SubcellScope, cell,
};
use circuit_rust_proto::ledare::{Connection, Netlist};
use expansion_rust_proto::ledare::stick::CellPinPairs;
use graph_rust_proto::ledare::routing::Pair;

fn sky130_tech() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let pdk_path = runfiles
        .rlocation(std::env::var("SKY130A").expect("SKY130A"))
        .expect("sky130A descriptor");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(
        &std::fs::read(pdk_path).expect("pdk bytes"),
    )
    .expect("pdk decode");
    Tech::new(pdk).expect("sky130A tech")
}

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> MessageField<ProtoRect, Inline<ProtoRect>> {
    MessageField::some(ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

fn cell_of(name: &str, geometry: Geometry) -> Cell {
    Cell {
        name: name.into(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

fn shape(layer: &str, net: &str, rect: (i64, i64, i64, i64), scope: &str) -> ProtoShape {
    ProtoShape {
        layer: layer.into(),
        rect: proto_rect(rect.0, rect.1, rect.2, rect.3),
        net: net.into(),
        scope: scope.into(),
        ..Default::default()
    }
}

fn proto_pin(layer: &str, net: &str, rect: (i64, i64, i64, i64), scope: &str) -> ProtoPin {
    ProtoPin {
        layer: layer.into(),
        rect: proto_rect(rect.0, rect.1, rect.2, rect.3),
        net: net.into(),
        scope: scope.into(),
        ..Default::default()
    }
}

fn named_cut(
    via: &str,
    head: bool,
    layer: &str,
    net: &str,
    rect: (i64, i64, i64, i64),
) -> NamedCut {
    NamedCut {
        via: via.into(),
        head,
        cut: MessageField::some(shape(layer, net, rect, "")),
        ..Default::default()
    }
}

fn single_cuts(nets: &[&str], at: &[&str]) -> SingleCuts {
    SingleCuts {
        nets: nets.iter().map(|s| (*s).to_string()).collect(),
        at: at.iter().map(|s| (*s).to_string()).collect(),
        why: Some("test reason".into()),
        ..Default::default()
    }
}

fn tree_of(cells: Vec<Cell>) -> Tree {
    let top = cells.first().map(|c| c.name.clone()).unwrap_or_default();
    let lib = Library {
        top,
        cells,
        ..Default::default()
    };
    Tree::read(lib.encode_to_vec()).expect("valid cell tree")
}

fn loaded_subcell(name: &str, geometry: Geometry) -> LoadedCell<'static> {
    let tree = tree_of(vec![cell_of(name, geometry)]);
    let has_single_cuts = tree_has_single_cuts(&tree);
    LoadedCell {
        held: HeldTree::Owned(tree),
        block_module: None,
        has_single_cuts,
    }
}

fn loaded_block(name: &str, cells: Vec<Cell>) -> LoadedCell<'static> {
    let tree = tree_of(cells);
    let has_single_cuts = tree_has_single_cuts(&tree);
    LoadedCell {
        held: HeldTree::Owned(tree),
        block_module: Some(name.into()),
        has_single_cuts,
    }
}

fn subcell_pin(row: &str, instance: &str, port: &str, pin_index: usize) -> PlacedPin {
    PlacedPin {
        row: row.into(),
        instance: instance.into(),
        cell: CellKey::Subcell(instance.into()),
        is_subcell: true,
        port: port.into(),
        outer_net: port.into(),
        pin_index,
    }
}

fn block_pin(
    row: &str,
    instance: &str,
    block_name: &str,
    port: &str,
    outer_net: &str,
    pin_index: usize,
) -> PlacedPin {
    PlacedPin {
        row: row.into(),
        instance: instance.into(),
        cell: CellKey::Block(block_name.into()),
        is_subcell: false,
        port: port.into(),
        outer_net: outer_net.into(),
        pin_index,
    }
}

fn pairing(name: &str, pairs: &[(&str, &str)]) -> Vec<CellPinPairs> {
    vec![CellPinPairs {
        name: name.into(),
        pins: pairs
            .iter()
            .map(|(a, b)| Pair {
                first: (*a).into(),
                second: (*b).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }]
}

/// A simple cell geometry with an `m1` conductor, a `poly` conductor, an `li`
/// conductor, a `mcon` via cut, and a `contact` gate head cut on `net`.
fn simple_net_geo(net: &str, procedural: bool) -> Geometry {
    Geometry {
        procedural,
        pins: vec![proto_pin("m1", net, (0, 0, 200, 200), "")],
        shapes: vec![
            shape("m1", net, (0, 0, 1000, 200), ""),
            shape("mcon", net, (100, 15, 270, 185), ""),
            shape("li", net, (0, 0, 1000, 200), ""),
            shape("contact", net, (600, 15, 770, 185), ""),
            shape("poly", net, (500, 0, 900, 200), ""),
        ],
        ..Default::default()
    }
}

fn run_pair_check(
    geo_a: Geometry,
    geo_b: Geometry,
    net_a: &str,
    net_b: &str,
    pairing_name: &str,
    is_subcell: bool,
) -> Result<(), Failure> {
    let tech = sky130_tech();
    let mut cells = BTreeMap::new();
    let mut pins = BTreeMap::new();
    let top = Module {
        name: "top".into(),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![top.clone()],
        ..Default::default()
    };
    if is_subcell {
        cells.insert(
            CellKey::Subcell("half_a".into()),
            loaded_subcell("half_a", geo_a),
        );
        cells.insert(
            CellKey::Subcell("half_b".into()),
            loaded_subcell("half_b", geo_b),
        );
        pins.insert(
            format!("left.half_a.{net_a}"),
            subcell_pin("left", "half_a", net_a, 0),
        );
        pins.insert(
            format!("right.half_b.{net_b}"),
            subcell_pin("right", "half_b", net_b, 0),
        );
    } else {
        cells.insert(
            CellKey::Block("blk_a".into()),
            loaded_block("blk_a", vec![cell_of("blk_a", geo_a)]),
        );
        cells.insert(
            CellKey::Block("blk_b".into()),
            loaded_block("blk_b", vec![cell_of("blk_b", geo_b)]),
        );
        pins.insert(
            format!("left.half_a.{net_a}"),
            block_pin("left", "half_a", "blk_a", net_a, net_a, 0),
        );
        pins.insert(
            format!("right.half_b.{net_b}"),
            block_pin("right", "half_b", "blk_b", net_b, net_b, 0),
        );
    }
    let pairings = pairing(
        pairing_name,
        &[(
            &format!("left.half_a.{net_a}"),
            &format!("right.half_b.{net_b}"),
        )],
    );
    check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
}

#[test]
fn stick_whole_net_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", false);
    geo_a.single_cuts.push(single_cuts(&["g1"], &[]));
    let geo_b = simple_net_geo("g2", false);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "mirror_y", false)
        .expect_err("whole-net mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(msg.contains("top: `mirror_y` pairs"), "got: {msg}");
    assert!(msg.contains("`single_cuts([\"g1\"])`"), "got: {msg}");
    assert!(
        msg.contains("has no statement of single cuts"),
        "got: {msg}"
    );
    // Stick-specific copy-pasteable advice:
    assert!(
        msg.contains("add `single_cuts([\"g2\"])` to `half_b`"),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove `single_cuts([\"g1\"])` from `half_a`"),
        "got: {msg}"
    );

    // Matching whole-net on both sides passes.
    let mut geo_b_alike = geo_b;
    geo_b_alike.single_cuts.push(single_cuts(&["g2"], &[]));
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "mirror_y", false)
        .expect("matching stick whole-net statements must pass");
}

#[test]
fn procedural_whole_net_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", true);
    geo_a.single_cuts.push(single_cuts(&["g1"], &[]));
    let geo_b = simple_net_geo("g2", true);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "gates", true)
        .expect_err("procedural whole-net mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(msg.contains("top: `gates` pairs"), "got: {msg}");
    assert!(
        msg.contains("the parameters' `single_cuts { nets: [\"g1\"] }`"),
        "got: {msg}"
    );
    // Procedural-specific advice:
    assert!(
        msg.contains("add \"g2\" to the parameters' `single_cuts { nets: [...] }` (without `at`)"),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove \"g1\" from the parameters' `single_cuts { nets: [...] }`"),
        "got: {msg}"
    );

    let mut geo_b_alike = geo_b;
    geo_b_alike.single_cuts.push(single_cuts(&["g2"], &[]));
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "gates", true)
        .expect("matching procedural whole-net statements must pass");
}

#[test]
fn stick_named_via_mismatch_layer_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", false);
    geo_a.single_cuts.push(single_cuts(&["g1"], &["v_left"]));
    geo_a.named_cuts.push(named_cut(
        "v_left",
        false,
        "mcon",
        "g1",
        (100, 15, 270, 185),
    ));
    let geo_b = simple_net_geo("g2", false);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "mirror_y", false)
        .expect_err("stick via mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(
        msg.contains("1 single-cut via: `v_left` (mcon), from a join's `cuts = \"one\"`"),
        "got: {msg}"
    );
    assert!(
        msg.contains("write `cuts = \"one\"` on the matching join of \"g2\" in `half_b` (on mcon)"),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove `cuts = \"one\"` from the join in `half_a`"),
        "got: {msg}"
    );

    // Same via cut layer (different via name) passes.
    let mut geo_b_alike = geo_b.clone();
    geo_b_alike
        .single_cuts
        .push(single_cuts(&["g2"], &["v_right"]));
    geo_b_alike.named_cuts.push(named_cut(
        "v_right",
        false,
        "mcon",
        "g2",
        (100, 15, 270, 185),
    ));
    run_pair_check(geo_a.clone(), geo_b_alike, "g1", "g2", "mirror_y", false)
        .expect("matching stick named vias must pass");

    // Different cut layer (`via` instead of `mcon`) is refused.
    let mut geo_b_layer = geo_b;
    geo_b_layer
        .shapes
        .push(shape("via", "g2", (300, 15, 450, 165), ""));
    geo_b_layer
        .shapes
        .push(shape("m2", "g2", (0, 0, 1000, 200), ""));
    geo_b_layer
        .single_cuts
        .push(single_cuts(&["g2"], &["v_m2"]));
    geo_b_layer
        .named_cuts
        .push(named_cut("v_m2", false, "via", "g2", (300, 15, 450, 165)));
    let err = run_pair_check(geo_a, geo_b_layer, "g1", "g2", "mirror_y", false)
        .expect_err("cut-layer mismatch must be refused");
    assert!(matches!(err, Failure::Refused(_)));
}

#[test]
fn procedural_named_via_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", true);
    geo_a.single_cuts.push(single_cuts(&["g1"], &["v1"]));
    geo_a
        .named_cuts
        .push(named_cut("v1", false, "mcon", "g1", (100, 15, 270, 185)));
    let geo_b = simple_net_geo("g2", true);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "gates", true)
        .expect_err("procedural via mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(
        msg.contains(
            "1 single-cut via: `v1` (mcon), from the parameters' `single_cuts { nets: [\"g1\"], \
             at: [\"half_a/v1\"] }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains(
            "add the matching via of \"g2\" to the parameters' `single_cuts { nets: [\"g2\"], \
             at: [\"half_b/<via>\"] }` (on mcon)"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove \"half_a/v1\" from the parameters' `single_cuts` `at`"),
        "got: {msg}"
    );

    let mut geo_b_alike = geo_b;
    geo_b_alike.single_cuts.push(single_cuts(&["g2"], &["v2"]));
    geo_b_alike
        .named_cuts
        .push(named_cut("v2", false, "mcon", "g2", (100, 15, 270, 185)));
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "gates", true)
        .expect("matching procedural named vias must pass");
}

#[test]
fn stick_named_head_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", false);
    geo_a
        .single_cuts
        .push(single_cuts(&["g1"], &["m.g1.gate.0"]));
    geo_a.named_cuts.push(named_cut(
        "m.g1.gate.0",
        true,
        "contact",
        "g1",
        (600, 15, 770, 185),
    ));
    let geo_b = simple_net_geo("g2", false);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "mirror_y", false)
        .expect_err("stick head mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(
        msg.contains(
            "1 single-cut head: `m.g1.gate.0` (contact), from a `gate` join's `head_cuts = \"one\"`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains(
            "write `head_cuts = \"one\"` on the matching `gate` join of \"g2\" in `half_b`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove `head_cuts = \"one\"` from the `gate` join in `half_a`"),
        "got: {msg}"
    );

    let mut geo_b_alike = geo_b;
    geo_b_alike
        .single_cuts
        .push(single_cuts(&["g2"], &["m.g2.gate.0"]));
    geo_b_alike.named_cuts.push(named_cut(
        "m.g2.gate.0",
        true,
        "contact",
        "g2",
        (600, 15, 770, 185),
    ));
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "mirror_y", false)
        .expect("matching stick named heads must pass");
}

#[test]
fn procedural_named_head_mismatch_and_alike() {
    let mut geo_a = simple_net_geo("g1", true);
    geo_a
        .single_cuts
        .push(single_cuts(&["g1"], &["m.g1.gate.0"]));
    geo_a.named_cuts.push(named_cut(
        "m.g1.gate.0",
        true,
        "contact",
        "g1",
        (600, 15, 770, 185),
    ));
    let geo_b = simple_net_geo("g2", true);

    let err = run_pair_check(geo_a.clone(), geo_b.clone(), "g1", "g2", "gates", true)
        .expect_err("procedural head mismatch must be refused");
    let Failure::Refused(msg) = err else {
        panic!("expected Failure::Refused, got {err:?}");
    };
    assert!(
        msg.contains(
            "1 single-cut head: `m.g1.gate.0` (contact), from the parameters' `single_cuts { \
             nets: [\"g1\"], at: [\"half_a/m.g1.gate.0\"] }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains(
            "add the matching head of \"g2\" to the parameters' `single_cuts { nets: [\"g2\"], \
             at: [\"half_b/<head>\"] }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove \"half_a/m.g1.gate.0\" from the parameters' `single_cuts` `at`"),
        "got: {msg}"
    );

    let mut geo_b_alike = geo_b;
    geo_b_alike
        .single_cuts
        .push(single_cuts(&["g2"], &["m.g2.gate.0"]));
    geo_b_alike.named_cuts.push(named_cut(
        "m.g2.gate.0",
        true,
        "contact",
        "g2",
        (600, 15, 770, 185),
    ));
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "gates", true)
        .expect("matching procedural named heads must pass");
}

#[test]
fn mixed_whole_net_versus_named_item_is_refused_with_layout_syntax() {
    // Stick: whole-net vs named head.
    let mut stick_a = simple_net_geo("g1", false);
    stick_a.single_cuts.push(single_cuts(&["g1"], &[]));
    let mut stick_b = simple_net_geo("g2", false);
    stick_b
        .single_cuts
        .push(single_cuts(&["g2"], &["m.g2.gate.0"]));
    stick_b.named_cuts.push(named_cut(
        "m.g2.gate.0",
        true,
        "contact",
        "g2",
        (600, 15, 770, 185),
    ));
    let Failure::Refused(msg) = run_pair_check(stick_a, stick_b, "g1", "g2", "mirror_y", false)
        .expect_err("mixed whole vs head must be refused")
    else {
        panic!("expected Refused");
    };
    assert!(msg.contains("`single_cuts([\"g1\"])`"), "got: {msg}");
    assert!(
        msg.contains("state matching joins (`cuts = \"one\"` or `head_cuts = \"one\"`) on both"),
        "got: {msg}"
    );

    // Procedural: whole-net vs named via.
    let mut proc_a = simple_net_geo("g1", true);
    proc_a.single_cuts.push(single_cuts(&["g1"], &[]));
    let mut proc_b = simple_net_geo("g2", true);
    proc_b.single_cuts.push(single_cuts(&["g2"], &["v2"]));
    proc_b
        .named_cuts
        .push(named_cut("v2", false, "mcon", "g2", (100, 15, 270, 185)));
    let Failure::Refused(msg) = run_pair_check(proc_a, proc_b, "g1", "g2", "gates", true)
        .expect_err("mixed procedural whole vs via must be refused")
    else {
        panic!("expected Refused");
    };
    assert!(
        msg.contains("`single_cuts { nets: [\"g1\", \"g2\"] }` (without `at`)"),
        "got: {msg}"
    );
}

#[test]
fn unstated_single_vias_sized_cuts_and_no_end_pads_vias_are_ignored() {
    // Decision (b): unstated solver outcomes (single-cut shapes with no
    // `single_cuts` statement) and geometry-forced cuts (`sized_cuts`) are not
    // stated choices and are never compared. A via recorded in `named_cuts`
    // only for `no_end_pads` (not in `single_cuts.at`) is also ignored.
    let mut geo_a = simple_net_geo("g1", true);
    // Extra unstated single cut on `via` (solver outcome, no `single_cuts` entry).
    geo_a
        .shapes
        .push(shape("via", "g1", (300, 15, 450, 165), ""));
    geo_a.shapes.push(shape("m2", "g1", (0, 0, 1000, 200), ""));
    // Geometry-forced `sized_cuts` entry on one side alone.
    geo_a.sized_cuts.push(SizedCut {
        device: "M1".into(),
        terminal: "drain".into(),
        cut: MessageField::some(shape("contact", "g1", (600, 15, 770, 185), "")),
        ..Default::default()
    });
    // `no_end_pads`-only via in `named_cuts` (absent from `single_cuts.at`).
    geo_a.named_cuts.push(named_cut(
        "v_nopad",
        false,
        "mcon",
        "g1",
        (100, 15, 270, 185),
    ));
    let geo_b = simple_net_geo("g2", true);

    run_pair_check(geo_a, geo_b, "g1", "g2", "gates", true)
        .expect("unstated single vias, sized_cuts, and unstated named_cuts must not fail");
}

#[test]
fn nested_subcell_scope_propagates_head_via_and_partial_whole() {
    let make_outer = |net: &str, inner_sc: Vec<SingleCuts>, inner_nc: Vec<NamedCut>| Geometry {
        procedural: true,
        pins: vec![proto_pin("m1", net, (0, 0, 200, 200), "")],
        shapes: vec![
            // Outer conductor + outer mcon cut in scope ""
            shape("m1", net, (0, 0, 1000, 200), ""),
            shape("mcon", net, (100, 15, 270, 185), ""),
            shape("li", net, (0, 0, 1000, 200), ""),
            // Inner flattened shapes in scope "inner" (shifted by x=+1000)
            shape("li", net, (900, 0, 1900, 200), "inner"),
            shape("contact", net, (1600, 15, 1770, 185), "inner"),
            shape("poly", net, (1500, 0, 1900, 200), "inner"),
        ],
        subcells: vec![SubcellScope {
            path: "inner".into(),
            x: 1000,
            y: 0,
            rotation: 0,
            mirror: false,
            r#box: proto_rect(0, 0, 900, 200),
            single_cuts: inner_sc,
            named_cuts: inner_nc,
            ..Default::default()
        }],
        ..Default::default()
    };

    // 1. Nested named head in `inner` (local coords (600,15)-(770,185), moved +1000).
    let geo_a = make_outer(
        "g1",
        vec![single_cuts(&["g1"], &["m.g1.gate.0"])],
        vec![named_cut(
            "m.g1.gate.0",
            true,
            "contact",
            "g1",
            (600, 15, 770, 185),
        )],
    );
    let geo_b_none = make_outer("g2", vec![], vec![]);
    let Failure::Refused(msg) =
        run_pair_check(geo_a.clone(), geo_b_none.clone(), "g1", "g2", "gates", true)
            .expect_err("nested head mismatch must be refused")
    else {
        panic!("expected Refused");
    };
    assert!(
        msg.contains("at: [\"half_a/inner/m.g1.gate.0\"]"),
        "nested procedural at path must include both outer and inner subcells: {msg}"
    );
    let geo_b_alike = make_outer(
        "g2",
        vec![single_cuts(&["g2"], &["m.g2.gate.0"])],
        vec![named_cut(
            "m.g2.gate.0",
            true,
            "contact",
            "g2",
            (600, 15, 770, 185),
        )],
    );
    run_pair_check(geo_a, geo_b_alike, "g1", "g2", "gates", true)
        .expect("matching nested heads must pass");

    // 2. Partial nested whole-net: `inner` states whole-net while outer has an
    // unstated mcon cut.
    let geo_a_partial = make_outer("g1", vec![single_cuts(&["g1"], &[])], vec![]);
    let mut geo_b_full = make_outer("g2", vec![], vec![]);
    geo_b_full.single_cuts.push(single_cuts(&["g2"], &[]));
    // Partial vs none -> refused.
    assert!(run_pair_check(geo_a_partial.clone(), geo_b_none, "g1", "g2", "gates", true).is_err());
    // Partial vs full (top-level whole covers `""`, while `inner` isn't whole ->
    // `geo_b_full` has top=true, nested=0 vs `geo_a_partial` top=false, nested=1) -> refused.
    assert!(run_pair_check(geo_a_partial.clone(), geo_b_full, "g1", "g2", "gates", true).is_err());
    // Partial vs matching partial -> passes.
    let geo_b_partial = make_outer("g2", vec![single_cuts(&["g2"], &[])], vec![]);
    run_pair_check(geo_a_partial, geo_b_partial, "g1", "g2", "gates", true)
        .expect("matching partial nested whole-net must pass");
}

#[test]
fn fast_paths_same_cell_same_port_and_same_component_pass_while_disconnected_fails() {
    let tech = sky130_tech();
    let top = Module {
        name: "dac_comparator".into(),
        ..Default::default()
    };
    let package = Package {
        top: "dac_comparator".into(),
        modules: vec![top.clone()],
        ..Default::default()
    };

    // Fast path 1 (`XP | XN` shape): two instances of the same child block `cdac`
    // at the same port & pin index pass even when `cdac` has `single_cuts`.
    let mut cdac_geo = simple_net_geo("b2", false);
    cdac_geo.single_cuts.push(single_cuts(&["b2"], &[]));
    let mut cells = BTreeMap::new();
    cells.insert(
        CellKey::Block("cdac".into()),
        loaded_block("cdac", vec![cell_of("cdac", cdac_geo)]),
    );
    let mut pins = BTreeMap::new();
    pins.insert(
        "dacs.XP.b2".into(),
        block_pin("dacs", "XP", "cdac", "b2", "b2_p", 0),
    );
    pins.insert(
        "dacs.XN.b2".into(),
        block_pin("dacs", "XN", "cdac", "b2", "b2_n", 0),
    );
    let pairings = pairing("mirror_y", &[("dacs.XP.b2", "dacs.XN.b2")]);
    check_loaded(
        "dac_comparator",
        "",
        &pairings,
        &cells,
        &pins,
        &tech,
        &package,
        &top,
    )
    .expect("XP | XN same block same port must pass via fast path");

    // Fast path 3: two pins of one subcell on ONE connected component pass,
    // even when that component has stated single cuts.
    let mut shared_geo = simple_net_geo("g", true);
    shared_geo
        .pins
        .push(proto_pin("m1", "g", (800, 0, 1000, 200), ""));
    shared_geo.single_cuts.push(single_cuts(&["g"], &["v1"]));
    shared_geo
        .named_cuts
        .push(named_cut("v1", false, "mcon", "g", (100, 15, 270, 185)));
    let mut cells_shared = BTreeMap::new();
    cells_shared.insert(
        CellKey::Subcell("one".into()),
        loaded_subcell("one", shared_geo),
    );
    let mut pins_shared = BTreeMap::new();
    pins_shared.insert("r.one.g.0".into(), subcell_pin("r", "one", "g", 0));
    pins_shared.insert("r.one.g.1".into(), subcell_pin("r", "one", "g", 1));
    let pairings_shared = pairing("sym", &[("r.one.g.0", "r.one.g.1")]);
    check_loaded(
        "top",
        "",
        &pairings_shared,
        &cells_shared,
        &pins_shared,
        &tech,
        &package,
        &top,
    )
    .expect("two pins on one connected component must pass");

    // Disconnected components of one subcell on the same net: pin 0 reaches
    // single-cut via `v1`, pin 1 does not -> MUST BE REFUSED.
    let mut split_geo = simple_net_geo("g", true);
    split_geo
        .pins
        .push(proto_pin("m1", "g", (5000, 0, 5200, 200), ""));
    split_geo
        .shapes
        .push(shape("m1", "g", (5000, 0, 5500, 200), ""));
    split_geo.single_cuts.push(single_cuts(&["g"], &["v1"]));
    split_geo
        .named_cuts
        .push(named_cut("v1", false, "mcon", "g", (100, 15, 270, 185)));
    let mut cells_split = BTreeMap::new();
    cells_split.insert(
        CellKey::Subcell("one".into()),
        loaded_subcell("one", split_geo),
    );
    let err = check_loaded(
        "top",
        "",
        &pairings_shared,
        &cells_split,
        &pins_shared,
        &tech,
        &package,
        &top,
    )
    .expect_err("disconnected components with unequal cuts must be refused");
    assert!(matches!(err, Failure::Refused(_)));
}

#[test]
fn nested_child_block_inside_subcell_quotes_blocks_own_parameters() {
    let tech = sky130_tech();
    // Subcell `outer_a` places child block `leaf_a` (procedural) whose port `p`
    // is wired to `g1` and has a single-cut via `v_leaf` inside `leaf_a`.
    let mut leaf_geo = simple_net_geo("p", true);
    leaf_geo.single_cuts.push(single_cuts(&["p"], &["v_leaf"]));
    leaf_geo
        .named_cuts
        .push(named_cut("v_leaf", false, "mcon", "p", (100, 15, 270, 185)));
    let outer_a_geo = Geometry {
        procedural: true,
        pins: vec![proto_pin("m1", "g1", (0, 0, 200, 200), "")],
        shapes: vec![shape("m1", "g1", (0, 0, 300, 200), "")],
        placements: vec![ProtoPlacement {
            name: "X_leaf".into(),
            cell: "leaf_a".into(),
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
            ..Default::default()
        }],
        ..Default::default()
    };
    let tree_a = tree_of(vec![
        cell_of("outer_a", outer_a_geo),
        cell_of("leaf_a", leaf_geo),
    ]);
    let has_a = tree_has_single_cuts(&tree_a);

    let outer_b_geo = simple_net_geo("g2", true);
    let mut cells = BTreeMap::new();
    cells.insert(
        CellKey::Subcell("outer_a".into()),
        LoadedCell {
            held: HeldTree::Owned(tree_a),
            block_module: None,
            has_single_cuts: has_a,
        },
    );
    cells.insert(
        CellKey::Subcell("outer_b".into()),
        loaded_subcell("outer_b", outer_b_geo),
    );
    let mut pins = BTreeMap::new();
    pins.insert("r.outer_a.g1".into(), subcell_pin("r", "outer_a", "g1", 0));
    pins.insert("r.outer_b.g2".into(), subcell_pin("r", "outer_b", "g2", 0));
    let top = Module {
        name: "top".into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X_leaf".into(),
                module: "leaf_a".into(),
                connections: vec![Connection {
                    port: "p".into(),
                    net: "g1".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let leaf_mod = Module {
        name: "leaf_a".into(),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![top.clone(), leaf_mod],
        ..Default::default()
    };
    let pairings = pairing("gates", &[("r.outer_a.g1", "r.outer_b.g2")]);
    let Failure::Refused(msg) =
        check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
            .expect_err("nested child block single-cut mismatch must be refused")
    else {
        panic!("expected Refused");
    };
    // Quotes `leaf_a`'s own `at: ["v_leaf"]` (NOT `"X_leaf/v_leaf"`):
    assert!(
        msg.contains(
            "from block `leaf_a`'s parameters' `single_cuts { nets: [\"p\"], at: [\"v_leaf\"] }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains("remove \"v_leaf\" from block `leaf_a`'s parameters' `single_cuts` `at`"),
        "got: {msg}"
    );
}
