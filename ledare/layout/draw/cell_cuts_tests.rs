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
        interface: None,
        has_single_cuts,
    }
}

fn loaded_block(name: &str, cells: Vec<Cell>) -> LoadedCell<'static> {
    let tree = tree_of(cells);
    let has_single_cuts = tree_has_single_cuts(&tree);
    LoadedCell {
        held: HeldTree::Owned(tree),
        block_module: Some(name.into()),
        interface: None,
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
        pin_key: None,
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
        pin_key: None,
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
    assert!(msg.contains("`single_cuts([net(\"g1\")])`"), "got: {msg}");
    assert!(
        msg.contains("has no statement of single cuts"),
        "got: {msg}"
    );
    // Stick-specific copy-pasteable advice: sole net advises deleting the whole
    // statement (never leaving `single_cuts([])`).
    assert!(
        msg.contains("add `single_cuts([net(\"g2\")])` to `half_b`"),
        "got: {msg}"
    );
    assert!(
        msg.contains("delete `single_cuts([net(\"g1\")])` from `half_a`"),
        "got: {msg}"
    );

    // Multi-net Stick statement advises removing only "g1", keeping sibling nets.
    let mut geo_a_multi = simple_net_geo("g1", false);
    geo_a_multi
        .single_cuts
        .push(single_cuts(&["g1", "bias"], &[]));
    let Failure::Refused(msg_multi) =
        run_pair_check(geo_a_multi, geo_b.clone(), "g1", "g2", "mirror_y", false)
            .expect_err("multi-net whole mismatch must be refused")
    else {
        panic!("expected Failure::Refused");
    };
    assert!(
        msg_multi.contains(
            "remove `net(\"g1\")` from `single_cuts([net(\"g1\"), net(\"bias\")])` in `half_a`"
        ),
        "got: {msg_multi}"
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
    // Procedural-specific advice includes required `why` and deletes sole-net
    // statement rather than leaving empty `nets`.
    assert!(
        msg.contains(
            "add \"g2\" to the parameters' `single_cuts { nets: [...], why: \"...\" }` (without \
             `at`)"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains("delete the parameters' `single_cuts` statement for \"g1\""),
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
        msg.contains("remove `cuts = \"one\"` from the join `v_left` in `half_a`"),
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

    // Different cut layer (`via1` instead of `mcon`) is refused.
    let mut geo_b_layer = geo_b;
    geo_b_layer
        .shapes
        .push(shape("via1", "g2", (300, 15, 450, 165), ""));
    geo_b_layer
        .shapes
        .push(shape("m2", "g2", (0, 0, 1000, 200), ""));
    geo_b_layer
        .single_cuts
        .push(single_cuts(&["g2"], &["v_m2"]));
    geo_b_layer
        .named_cuts
        .push(named_cut("v_m2", false, "via1", "g2", (300, 15, 450, 165)));
    let Failure::Refused(msg) = run_pair_check(geo_a, geo_b_layer, "g1", "g2", "mirror_y", false)
        .expect_err("cut-layer mismatch must be refused")
    else {
        panic!("expected Failure::Refused");
    };
    assert!(
        msg.contains("`v_left` (mcon)") && msg.contains("`v_m2` (via1)"),
        "expected both layers in cut-layer mismatch refusal, got: {msg}"
    );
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
             at: [\"half_b/<via>\"], why: \"...\" }` (on mcon)"
        ),
        "got: {msg}"
    );
    // Removal advice names the full `at` entry and warns to delete the whole
    // statement if it was its last `at` entry (since empty `at` states the net
    // whole), without risking dropping unrelated `at` entries in split statements.
    assert!(
        msg.contains(
            "remove \"half_a/v1\" from the parameters' `single_cuts` `at` (or delete that \
             statement if \"half_a/v1\" is its last `at` entry, since an empty `at` states \"g1\" \
             whole)"
        ),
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
        msg.contains("remove `head_cuts = \"one\"` from the `gate` join `m.g1.gate.0` in `half_a`"),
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
             at: [\"half_b/<head>\"], why: \"...\" }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains(
            "remove \"half_a/m.g1.gate.0\" from the parameters' `single_cuts` `at` (or delete \
             that statement if \"half_a/m.g1.gate.0\" is its last `at` entry, since an empty `at` \
             states \"g1\" whole)"
        ),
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
    assert!(msg.contains("`single_cuts([net(\"g1\")])`"), "got: {msg}");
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
        msg.contains("`single_cuts { nets: [\"g1\", \"g2\"], why: \"...\" }` (without `at`)"),
        "got: {msg}"
    );
    assert!(
        msg.contains("`single_cuts { nets: [...], at: [...], why: \"...\" }`"),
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
    // Extra unstated single cut on `via1` (solver outcome, no `single_cuts` entry).
    geo_a
        .shapes
        .push(shape("via1", "g1", (300, 15, 450, 165), ""));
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

    // Two pins of one subcell on ONE connected component pass, even when that
    // component has stated single cuts.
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
    // single-cut via `v1`, pin 1 does not -> MUST BE REFUSED, and the header
    // and body must distinguish the two pins by their contact names (with
    // ordinals `.0` and `.1`, Finding 5).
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
    let Failure::Refused(msg) = check_loaded(
        "top",
        "",
        &pairings_shared,
        &cells_split,
        &pins_shared,
        &tech,
        &package,
        &top,
    )
    .expect_err("disconnected components with unequal cuts must be refused") else {
        panic!("expected Failure::Refused");
    };
    assert!(
        msg.contains("`r.one.g.0` (`r`'s pin of \"g\" in subcell `one`)")
            && msg.contains("`r.one.g.1` (`r`'s pin of \"g\" in subcell `one`)")
            && msg.contains("  - `r.one.g.0` (in `one`, \"g\")")
            && msg.contains("  - `r.one.g.1` (in `one`, \"g\")"),
        "expected distinct contact names with ordinals in header and body, got: {msg}"
    );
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
            interface: None,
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
    // Quotes `leaf_a`'s own `at: ["v_leaf"]` (NOT `"X_leaf/v_leaf"`), and
    // gives safe removal advice warning about deleting if it is the last `at`.
    assert!(
        msg.contains(
            "from block `leaf_a`'s parameters' `single_cuts { nets: [\"p\"], at: [\"v_leaf\"] }`"
        ),
        "got: {msg}"
    );
    assert!(
        msg.contains(
            "remove \"v_leaf\" from block `leaf_a`'s parameters' `single_cuts` `at` (or delete \
             that statement if \"v_leaf\" is its last `at` entry, since an empty `at` states \
             \"p\" whole)"
        ),
        "got: {msg}"
    );
}

#[test]
fn tied_child_ports_preserve_individual_whole_and_named_choices() {
    // Regression for Finding 1: a wrapper ties two ports `p` and `q` of one
    // child block to a single parent net via wrapper metal. Whole-net coverage
    // and named-choice suppression must be keyed by `(scope_path, local_net)`,
    // NOT by `scope_path` alone.
    let tech = sky130_tech();
    let make_child = |sc: Vec<SingleCuts>, nc: Vec<NamedCut>| Geometry {
        procedural: false,
        pins: vec![
            proto_pin("m1", "p", (0, 0, 200, 200), ""),
            proto_pin("m1", "q", (1000, 0, 1200, 200), ""),
        ],
        shapes: vec![
            // Port `p` shapes + mcon cut (x = 0..400)
            shape("m1", "p", (0, 0, 400, 200), ""),
            shape("mcon", "p", (100, 15, 270, 185), ""),
            shape("li", "p", (0, 0, 400, 200), ""),
            // Port `q` shapes + mcon cut (x = 1000..1400, disconnected inside child)
            shape("m1", "q", (1000, 0, 1400, 200), ""),
            shape("mcon", "q", (1100, 15, 1270, 185), ""),
            shape("li", "q", (1000, 0, 1400, 200), ""),
        ],
        single_cuts: sc,
        named_cuts: nc,
        ..Default::default()
    };
    let make_wrapper =
        |wrap_name: &str, child_inst: &str, child_blk: &str, net: &str, child_geo: Geometry| {
            // Wrapper m1 bridges port `p` (x=0..400) and port `q` (x=1000..1400)
            // into ONE electrical component on `net`.
            let wrap_geo = Geometry {
                procedural: false,
                pins: vec![proto_pin("m1", net, (0, 0, 200, 200), "")],
                shapes: vec![shape("m1", net, (0, 0, 1400, 200), "")],
                placements: vec![ProtoPlacement {
                    name: child_inst.into(),
                    cell: child_blk.into(),
                    x: 0,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                }],
                ..Default::default()
            };
            loaded_block(
                wrap_name,
                vec![cell_of(wrap_name, wrap_geo), cell_of(child_blk, child_geo)],
            )
        };
    let make_wrap_mod = |wrap_name: &str, child_inst: &str, child_blk: &str, net: &str| Module {
        name: wrap_name.into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: child_inst.into(),
                module: child_blk.into(),
                connections: vec![
                    Connection {
                        port: "p".into(),
                        net: net.into(),
                        ..Default::default()
                    },
                    Connection {
                        port: "q".into(),
                        net: net.into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };

    let run = |child_a: Geometry, child_b: Geometry| -> Result<(), Failure> {
        let mut cells = BTreeMap::new();
        cells.insert(
            CellKey::Block("wrap_a".into()),
            make_wrapper("wrap_a", "X_c", "child_a", "g1", child_a),
        );
        cells.insert(
            CellKey::Block("wrap_b".into()),
            make_wrapper("wrap_b", "X_c", "child_b", "g2", child_b),
        );
        let mut pins = BTreeMap::new();
        pins.insert(
            "left.wa.g1".into(),
            block_pin("left", "wa", "wrap_a", "g1", "g1", 0),
        );
        pins.insert(
            "right.wb.g2".into(),
            block_pin("right", "wb", "wrap_b", "g2", "g2", 0),
        );
        let top = Module {
            name: "top".into(),
            ..Default::default()
        };
        let package = Package {
            top: "top".into(),
            modules: vec![
                top.clone(),
                make_wrap_mod("wrap_a", "X_c", "child_a", "g1"),
                make_wrap_mod("wrap_b", "X_c", "child_b", "g2"),
                Module {
                    name: "child_a".into(),
                    ..Default::default()
                },
                Module {
                    name: "child_b".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let pairings = pairing("mirror_y", &[("left.wa.g1", "right.wb.g2")]);
        check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
    };

    // 1a. `p` whole alone vs `p` AND `q` both whole -> MUST BE REFUSED.
    let p_only = make_child(vec![single_cuts(&["p"], &[])], vec![]);
    let p_and_q = make_child(vec![single_cuts(&["p", "q"], &[])], vec![]);
    let err = run(p_only.clone(), p_and_q)
        .expect_err("whole-net on tied port `p` alone must not equal whole-net on `p` and `q`");
    assert!(matches!(err, Failure::Refused(_)), "got: {err:?}");

    // 1b. `p` whole + named via on `q` vs `p` whole alone -> `q`'s named via
    //     must NOT be suppressed by `p`'s whole-net coverage!
    let p_whole_q_via = make_child(
        vec![single_cuts(&["p"], &[]), single_cuts(&["q"], &["vq"])],
        vec![named_cut("vq", false, "mcon", "q", (1100, 15, 1270, 185))],
    );
    let err = run(p_whole_q_via.clone(), p_only)
        .expect_err("named via on tied port `q` must not be suppressed by `p`'s whole-net");
    assert!(matches!(err, Failure::Refused(_)), "got: {err:?}");

    // 1c. Matching `p` whole + named via on `q` on both sides -> passes.
    run(p_whole_q_via.clone(), p_whole_q_via)
        .expect("matching tied-port whole and named choices must pass");
}

#[test]
fn partial_whole_net_equal_scope_counts_different_layers_is_refused() {
    // Regression for Finding 2: two mirrored wrappers each reach two nested
    // drawings—`sub_c` (with a `contact` cut) and `sub_v` (with a `via1` cut)—
    // in one electrical component. Left states whole-net only in `sub_c`;
    // right states whole-net only in `sub_v`. Equal scope counts (1 of 2),
    // different covered layers (`contact` vs `via1`) -> MUST BE REFUSED.
    let make_two_nested = |net: &str, cover_c: bool, cover_v: bool| Geometry {
        procedural: true,
        pins: vec![proto_pin("m1", net, (0, 0, 200, 200), "")],
        shapes: vec![
            // Wrapper m1 bridges `sub_c` and `sub_v` into one component.
            shape("m1", net, (0, 0, 2000, 200), ""),
            // `sub_c` (shifted x=+0): m1 -> mcon -> li -> contact -> poly
            shape("li", net, (0, 0, 600, 200), "sub_c"),
            shape("mcon", net, (100, 15, 270, 185), ""),
            shape("contact", net, (400, 15, 570, 185), "sub_c"),
            shape("poly", net, (350, 0, 650, 200), "sub_c"),
            // `sub_v` (shifted x=+1000): m1 -> via1 -> m2
            shape("via1", net, (1100, 15, 1250, 165), "sub_v"),
            shape("m2", net, (1000, 0, 1500, 200), "sub_v"),
        ],
        subcells: vec![
            SubcellScope {
                path: "sub_c".into(),
                x: 0,
                y: 0,
                rotation: 0,
                mirror: false,
                r#box: proto_rect(0, 0, 700, 200),
                single_cuts: if cover_c {
                    vec![single_cuts(&[net], &[])]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            SubcellScope {
                path: "sub_v".into(),
                x: 1000,
                y: 0,
                rotation: 0,
                mirror: false,
                r#box: proto_rect(0, 0, 500, 200),
                single_cuts: if cover_v {
                    vec![single_cuts(&[net], &[])]
                } else {
                    vec![]
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let left = make_two_nested("g1", true, false);
    let right_diff = make_two_nested("g2", false, true);
    let Failure::Refused(msg) = run_pair_check(left.clone(), right_diff, "g1", "g2", "gates", true)
        .expect_err("partial whole-net covering contact vs via1 must be refused")
    else {
        panic!("expected Refused");
    };
    assert!(
        msg.contains("in `half_a/sub_c`, on contact") && msg.contains("in `half_b/sub_v`, on via1"),
        "expected covered layers in partial refusal message, got: {msg}"
    );

    // Matching partial coverage (`sub_c` on both sides) passes.
    let right_same = make_two_nested("g2", true, false);
    run_pair_check(left.clone(), right_same.clone(), "g1", "g2", "gates", true)
        .expect("matching partial coverage over the same cut layer must pass");

    // Regression: an extra cut-free nested drawing (`pass_metal`) that draws
    // only metal on the component and carries a whole-net `single_cuts` must
    // NOT add an empty layer set to `covered_layers` or break equal partial
    // coverage.
    let mut left_with_cut_free = left;
    left_with_cut_free
        .shapes
        .push(shape("m1", "g1", (1500, 0, 2200, 200), "pass_metal"));
    left_with_cut_free.subcells.push(SubcellScope {
        path: "pass_metal".into(),
        x: 1500,
        y: 0,
        rotation: 0,
        mirror: false,
        r#box: proto_rect(0, 0, 700, 200),
        single_cuts: vec![single_cuts(&["g1"], &[])],
        ..Default::default()
    });
    run_pair_check(left_with_cut_free, right_same, "g1", "g2", "gates", true)
        .expect("cut-free nested drawing carrying whole-net must not break equal partial coverage");

    // Regression (Finding 3): neither side covers any cut-bearing scope—two
    // paired stick wrappers share an unstated `mcon` via, and left alone passes
    // through a metal-only nested drawing carrying `single_cuts([net("g1")])`. That
    // cut-free nested drawing must NOT make left `Partial` against right `None`.
    let mut stick_left_cut_free = simple_net_geo("g1", false);
    stick_left_cut_free
        .shapes
        .push(shape("m1", "g1", (800, 0, 1400, 200), "pass_metal"));
    stick_left_cut_free.subcells.push(SubcellScope {
        path: "pass_metal".into(),
        x: 800,
        y: 0,
        rotation: 0,
        mirror: false,
        r#box: proto_rect(0, 0, 600, 200),
        single_cuts: vec![single_cuts(&["g1"], &[])],
        ..Default::default()
    });
    let stick_right_plain = simple_net_geo("g2", false);
    run_pair_check(
        stick_left_cut_free,
        stick_right_plain,
        "g1",
        "g2",
        "mirror_y",
        false,
    )
    .expect(
        "cut-free nested drawing carrying whole-net when neither side covers a cut-bearing scope \
         must pass",
    );
}

#[test]
fn named_cut_advice_uses_multiset_difference_not_first_item() {
    // Regression for Finding 4: left states both `mcon` (`v_shared`) and `via1`
    // (`v_extra`), while right states `mcon` (`v_right`). The multiset
    // difference cancels `mcon`, so the advice must name ONLY `v_extra` for
    // removal and `via1` as the lacking layer—never `v_shared` or `mcon`.
    let make_side = |net: &str, with_via1: bool, with_via2: bool, v_mcon: &str, v_hi: &str| {
        let mut g = simple_net_geo(net, true);
        let mut at = vec![v_mcon];
        g.named_cuts
            .push(named_cut(v_mcon, false, "mcon", net, (100, 15, 270, 185)));
        if with_via1 {
            g.shapes.push(shape("via1", net, (300, 15, 450, 165), ""));
            g.shapes.push(shape("m2", net, (0, 0, 1000, 200), ""));
            g.named_cuts
                .push(named_cut(v_hi, false, "via1", net, (300, 15, 450, 165)));
            at.push(v_hi);
        }
        if with_via2 {
            g.shapes.push(shape("m2", net, (0, 0, 1000, 200), ""));
            g.shapes.push(shape("via1", net, (300, 15, 450, 165), ""));
            g.shapes.push(shape("via2", net, (500, 15, 700, 185), ""));
            g.shapes.push(shape("m3", net, (0, 0, 1000, 200), ""));
            g.named_cuts
                .push(named_cut(v_hi, false, "via2", net, (500, 15, 700, 185)));
            at.push(v_hi);
        }
        g.single_cuts.push(single_cuts(&[net], &at));
        g
    };

    // One-sided excess: left has `mcon` + `via1`, right has `mcon`.
    let left = make_side("g1", true, false, "a_shared", "z_extra");
    let right = make_side("g2", false, false, "b_shared", "");
    let Failure::Refused(msg) = run_pair_check(left.clone(), right, "g1", "g2", "gates", true)
        .expect_err("mcon+via1 vs mcon must be refused")
    else {
        panic!("expected Refused");
    };
    let advice = msg.lines().last().unwrap_or("");
    assert!(
        advice.contains("(on via1)") && advice.contains("\"half_a/z_extra\""),
        "expected excess `z_extra` and lacking layer `via1` in advice, got: {advice}"
    );
    assert!(
        !advice.contains("a_shared") && !advice.contains("mcon"),
        "shared `a_shared` / `mcon` must NOT appear in advice, got: {advice}"
    );

    // Two-sided excess: left has `mcon` + `via1`, right has `mcon` + `via2`.
    let right_via2 = make_side("g2", false, true, "b_shared", "z_right");
    let Failure::Refused(msg2) = run_pair_check(left, right_via2, "g1", "g2", "gates", true)
        .expect_err("mcon+via1 vs mcon+via2 must be refused")
    else {
        panic!("expected Refused");
    };
    let advice2 = msg2.lines().last().unwrap_or("");
    assert!(
        advice2.contains("(on via1)")
            && advice2.contains("(on via2)")
            && advice2.contains("\"half_a/z_extra\"")
            && advice2.contains("\"half_b/z_right\""),
        "expected both sides' excess items and lacking layers in advice, got: {advice2}"
    );
    assert!(
        !advice2.contains("a_shared") && !advice2.contains("b_shared") && !advice2.contains("mcon"),
        "shared `mcon` items must NOT appear in advice, got: {advice2}"
    );
}

#[test]
fn nested_subcell_depth_two_quotes_full_path_from_parameters_root() {
    // Regression for Finding 3: when checking a subcell nested at depth 2
    // (`part_prefix = "outer/mid"`), procedural `at` quotes and advice must
    // carry the full path from the parameters' root (`outer/mid/half_a/...`
    // and `outer/mid/half_b/<head>`), even across a flattened nested subcell.
    let tech = sky130_tech();
    let geo_a = Geometry {
        procedural: true,
        pins: vec![proto_pin("m1", "g1", (0, 0, 200, 200), "")],
        shapes: vec![
            shape("m1", "g1", (0, 0, 1000, 200), ""),
            shape("mcon", "g1", (100, 15, 270, 185), ""),
            shape("li", "g1", (0, 0, 1000, 200), ""),
            shape("contact", "g1", (600, 15, 770, 185), "inner"),
            shape("poly", "g1", (550, 0, 820, 200), "inner"),
        ],
        subcells: vec![SubcellScope {
            path: "inner".into(),
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
            r#box: proto_rect(0, 0, 1000, 200),
            single_cuts: vec![single_cuts(&["g1"], &["m.g1.gate.0"])],
            named_cuts: vec![named_cut(
                "m.g1.gate.0",
                true,
                "contact",
                "g1",
                (600, 15, 770, 185),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let geo_b = simple_net_geo("g2", true);
    let mut cells = BTreeMap::new();
    cells.insert(
        CellKey::Subcell("half_a".into()),
        loaded_subcell("half_a", geo_a),
    );
    cells.insert(
        CellKey::Subcell("half_b".into()),
        loaded_subcell("half_b", geo_b),
    );
    let mut pins = BTreeMap::new();
    pins.insert(
        "left.half_a.g1".into(),
        subcell_pin("left", "half_a", "g1", 0),
    );
    pins.insert(
        "right.half_b.g2".into(),
        subcell_pin("right", "half_b", "g2", 0),
    );
    let pairings = pairing("gates", &[("left.half_a.g1", "right.half_b.g2")]);
    let top = Module {
        name: "top".into(),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![top.clone()],
        ..Default::default()
    };
    let Failure::Refused(msg) = check_loaded(
        "top",
        "outer/mid",
        &pairings,
        &cells,
        &pins,
        &tech,
        &package,
        &top,
    )
    .expect_err("depth-2 nested head mismatch must be refused") else {
        panic!("expected Refused");
    };
    assert!(
        msg.contains("at: [\"outer/mid/half_a/inner/m.g1.gate.0\"]"),
        "expected full depth-2+ path in quote, got: {msg}"
    );
    assert!(
        msg.contains("at: [\"outer/mid/half_b/<head>\"], why: \"...\""),
        "expected full depth-2 path in add advice, got: {msg}"
    );
    assert!(
        msg.contains(
            "remove \"outer/mid/half_a/inner/m.g1.gate.0\" from the parameters' `single_cuts` \
             `at` (or delete that statement if \"outer/mid/half_a/inner/m.g1.gate.0\" is its \
             last `at` entry, since an empty `at` states \"g1\" whole)"
        ),
        "expected full depth-2+ path in removal advice, got: {msg}"
    );
}

#[test]
fn sized_cuts_excluded_from_coverage_while_preserving_connectivity() {
    // Regression: two subcells expose mirrored `vss` pins and both state
    // `single_cuts([net("vss")])` in their own drawings; one also ties a nested
    // substrate tap whose contact stack is fixed by geometry (`sized_cuts`).
    // Sized cuts must stay in connectivity, be excluded from coverage
    // classification, and leave a sized-only scope counting as cut-free.
    let make_side = |with_top_statement: bool, with_tap: bool, tap_extra_cut: bool| {
        let mut shapes = vec![
            shape("m1", "vss", (0, 0, 1400, 200), ""),
            shape("mcon", "vss", (100, 15, 270, 185), ""),
            shape("li", "vss", (0, 0, 1400, 200), ""),
        ];
        let mut subcells = Vec::new();
        if with_tap {
            // Nested flattened tap at x=+1000: `li -> sized contact -> poly`.
            // Local cut rect `(100, 15, 270, 185)` sits at `(1100, 15, 1270, 185)`
            // in the flattened outer geometry.
            shapes.push(shape("li", "vss", (1000, 0, 1400, 200), "tap"));
            shapes.push(shape("contact", "vss", (1100, 15, 1270, 185), "tap"));
            shapes.push(shape("poly", "vss", (1000, 0, 1800, 200), "tap"));
            if tap_extra_cut {
                // Reachable ONLY through the sized `contact` (poly -> contact -> li -> mcon -> m1),
                // proving sized cuts remain in the connectivity graph even though
                // they are excluded from coverage classification.
                shapes.push(shape("contact", "vss", (1500, 15, 1670, 185), "tap"));
                shapes.push(shape("li", "vss", (1450, 0, 1750, 200), "tap"));
            }
            subcells.push(SubcellScope {
                path: "tap".into(),
                x: 1000,
                y: 0,
                rotation: 0,
                mirror: false,
                r#box: proto_rect(0, 0, 800, 200),
                sized_cuts: vec![SizedCut {
                    device: "ground".into(),
                    terminal: "tap".into(),
                    cut: MessageField::some(shape("contact", "vss", (100, 15, 270, 185), "")),
                    ..Default::default()
                }],
                ..Default::default()
            });
        }
        Geometry {
            procedural: false,
            pins: vec![proto_pin("m1", "vss", (0, 0, 200, 200), "")],
            shapes,
            single_cuts: if with_top_statement {
                vec![single_cuts(&["vss"], &[])]
            } else {
                vec![]
            },
            subcells,
            ..Default::default()
        }
    };

    // 1. Exact probe (flattened `SubcellScope.sized_cuts`): both sides state
    // `single_cuts([net("vss")])`, left also ties a nested tap whose only cut is
    // geometry-forced -> both classify as `All` and pass.
    let left_stated_tap = make_side(true, true, false);
    let right_stated_plain = make_side(true, false, false);
    run_pair_check(
        left_stated_tap,
        right_stated_plain.clone(),
        "vss",
        "vss",
        "mirror_x",
        true,
    )
    .expect("nested tap with only sized cuts must not downgrade All to Partial");

    // 2. Exact probe via a nested placed child block (`Geometry.sized_cuts`,
    // with port `"sub"` tied to outer `"vss"`): must also classify as `All`
    // and pass.
    let tech = sky130_tech();
    let tap_block_geo = Geometry {
        procedural: false,
        pins: vec![proto_pin("li", "sub", (0, 0, 200, 200), "")],
        shapes: vec![
            shape("li", "sub", (0, 0, 400, 200), ""),
            shape("contact", "sub", (100, 15, 270, 185), ""),
            shape("poly", "sub", (0, 0, 400, 200), ""),
        ],
        sized_cuts: vec![SizedCut {
            device: "ground".into(),
            terminal: "tap".into(),
            cut: MessageField::some(shape("contact", "sub", (100, 15, 270, 185), "")),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut outer_a_block_tap = make_side(true, false, false);
    outer_a_block_tap.placements.push(ProtoPlacement {
        name: "X_tap".into(),
        cell: "tap_blk".into(),
        x: 1000,
        y: 0,
        rotation: 0,
        mirror: false,
        ..Default::default()
    });
    let tree_a = tree_of(vec![
        cell_of("half_a", outer_a_block_tap),
        cell_of("tap_blk", tap_block_geo),
    ]);
    let has_a = tree_has_single_cuts(&tree_a);
    let mut cells = BTreeMap::new();
    cells.insert(
        CellKey::Subcell("half_a".into()),
        LoadedCell {
            held: HeldTree::Owned(tree_a),
            block_module: None,
            interface: None,
            has_single_cuts: has_a,
        },
    );
    cells.insert(
        CellKey::Subcell("half_b".into()),
        loaded_subcell("half_b", right_stated_plain.clone()),
    );
    let mut pins = BTreeMap::new();
    pins.insert(
        "left.half_a.vss".into(),
        subcell_pin("left", "half_a", "vss", 0),
    );
    pins.insert(
        "right.half_b.vss".into(),
        subcell_pin("right", "half_b", "vss", 0),
    );
    let top = Module {
        name: "top".into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X_tap".into(),
                module: "tap_blk".into(),
                connections: vec![Connection {
                    port: "sub".into(),
                    net: "vss".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let tap_mod = Module {
        name: "tap_blk".into(),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![top.clone(), tap_mod],
        ..Default::default()
    };
    let pairings = pairing("mirror_x", &[("left.half_a.vss", "right.half_b.vss")]);
    check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
        .expect("nested child-block tap with only Geometry.sized_cuts must pass");

    // 3. Variant where the side with the tap does NOT state `single_cuts([net("vss")])`
    // while the other side DOES: left is `None` (its top drawing has no
    // statement) and right is `All` (its top drawing explicitly states
    // `single_cuts([net("vss")])`), so this MUST still be refused—both when the tap
    // has only sized cuts and when it has an extra unstated cut.
    for extra in [false, true] {
        let err = run_pair_check(
            make_side(false, true, extra),
            right_stated_plain.clone(),
            "vss",
            "vss",
            "mirror_x",
            true,
        )
        .expect_err("unstated side with a tap vs stated partner must be refused");
        let Failure::Refused(msg) = err else {
            panic!("expected Failure::Refused, got {err:?}");
        };
        assert!(msg.contains("`single_cuts([net(\"vss\")])`"), "got: {msg}");
        assert!(
            msg.contains("has no statement of single cuts"),
            "got: {msg}"
        );
    }

    // 4. Both sides state `single_cuts([net("vss")])` in their own drawings, AND
    // left's tap has an extra unstated non-sized `contact` reachable ONLY
    // through the sized `contact`: because sized cuts stay in connectivity,
    // that unstated cut is reached and makes left `Partial` vs right `All` ->
    // MUST be refused.
    let left_stated_tap_extra = make_side(true, true, true);
    let Failure::Refused(msg) = run_pair_check(
        left_stated_tap_extra,
        right_stated_plain,
        "vss",
        "vss",
        "mirror_x",
        true,
    )
    .expect_err("unstated non-sized cut reached through a sized cut must be refused") else {
        panic!("expected Refused");
    };
    assert!(
        msg.contains("on mcon"),
        "expected covered layer in Partial vs All refusal, got: {msg}"
    );

    // 5. Neither top drawing states `single_cuts([net("vss")])`, and left's nested
    // tap scope (whose only cut on the component is in `sized_cuts`) carries
    // `single_cuts([net("vss")])` while right has no tap and no statement: because a
    // sized-only nested scope counts as cut-free for classification (like a
    // metal-only nested scope), both classify as `None` and it is correct that
    // it passes.
    let mut left_tap_only_stated = make_side(false, true, false);
    left_tap_only_stated.subcells[0]
        .single_cuts
        .push(single_cuts(&["vss"], &[]));
    let right_unstated_plain = make_side(false, false, false);
    run_pair_check(
        left_tap_only_stated,
        right_unstated_plain,
        "vss",
        "vss",
        "mirror_x",
        true,
    )
    .expect("sized-only nested scope carrying whole-net counts as cut-free and must pass");
}

#[test]
fn checked_named_pins_are_compared_by_pin_key_for_single_cuts() {
    use physical_interface_rust_proto::ledare::{
        CanonicalRegion, InterfacePin, InterfacePort, PhysicalInterface, RegionSlab, YInterval,
    };

    let tech = sky130_tech();
    // Build two checked child blocks whose `vss` port exposes two named pins:
    // `"left"` (x = 0..400) and `"right"` (x = 1000..1400). `blk_a` states
    // `single_cuts([net("vss")])`, while `blk_b` does not.
    let make_checked_geo = |stated: bool| {
        let mut geo = Geometry {
            pins: vec![
                proto_pin("m1", "vss", (0, 0, 400, 400), ""),
                proto_pin("m1", "vss", (1000, 0, 1400, 400), ""),
            ],
            shapes: vec![
                shape("m1", "vss", (0, 0, 400, 400), ""),
                shape("mcon", "vss", (100, 100, 270, 270), ""),
                shape("li1", "vss", (0, 0, 400, 400), ""),
                shape("m1", "vss", (1000, 0, 1400, 400), ""),
                shape("mcon", "vss", (1100, 100, 1270, 270), ""),
                shape("li1", "vss", (1000, 0, 1400, 400), ""),
            ],
            ..Default::default()
        };
        if stated {
            geo.single_cuts.push(single_cuts(&["vss"], &[]));
        }
        geo
    };
    let make_pin = |key: &str, x0: i64, x1: i64| InterfacePin {
        key: key.into(),
        layer: "m1".into(),
        region: MessageField::some(CanonicalRegion {
            slabs: vec![RegionSlab {
                x0,
                x1,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 400,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let iface = PhysicalInterface {
        ports: vec![InterfacePort {
            name: "vss".into(),
            pins: vec![make_pin("left", 0, 400), make_pin("right", 1000, 1400)],
            ..Default::default()
        }],
        ..Default::default()
    };

    let tree_a = tree_of(vec![cell_of("blk_a", make_checked_geo(true))]);
    let tree_b = tree_of(vec![cell_of("blk_b", make_checked_geo(false))]);
    let mut cells = BTreeMap::new();
    cells.insert(
        CellKey::Child(0),
        loaded_cell_with_interface(HeldTree::Owned(tree_a), Some("blk_a".into()), Some(&iface)),
    );
    cells.insert(
        CellKey::Child(1),
        loaded_cell_with_interface(HeldTree::Owned(tree_b), Some("blk_b".into()), Some(&iface)),
    );
    let mut pins = BTreeMap::new();
    pins.insert(
        "r_top.XL.vss.left".into(),
        PlacedPin {
            row: "r_top".into(),
            instance: "XL".into(),
            cell: CellKey::Child(0),
            is_subcell: false,
            port: "vss".into(),
            outer_net: "vss".into(),
            pin_index: 0,
            pin_key: Some("left".into()),
        },
    );
    pins.insert(
        "r_bot.XR.vss.left".into(),
        PlacedPin {
            row: "r_bot".into(),
            instance: "XR".into(),
            cell: CellKey::Child(1),
            is_subcell: false,
            port: "vss".into(),
            outer_net: "vss".into(),
            pin_index: 0,
            pin_key: Some("left".into()),
        },
    );
    let top = Module {
        name: "top".into(),
        ..Default::default()
    };
    let package = Package {
        top: "top".into(),
        modules: vec![
            top.clone(),
            Module {
                name: "blk_a".into(),
                ..Default::default()
            },
            Module {
                name: "blk_b".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let pairings = pairing("mirror_y", &[("r_top.XL.vss.left", "r_bot.XR.vss.left")]);
    let Failure::Refused(msg) =
        check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
            .expect_err("unequal single_cuts across named checked pins must be refused")
    else {
        panic!("expected Failure::Refused");
    };
    assert!(msg.contains("r_top.XL.vss.left"), "got: {msg}");
    assert!(msg.contains("r_bot.XR.vss.left"), "got: {msg}");
    assert!(msg.contains("single_cuts"), "got: {msg}");

    // Matching single_cuts on both checked named pins passes.
    let tree_b_stated = tree_of(vec![cell_of("blk_b", make_checked_geo(true))]);
    cells.insert(
        CellKey::Child(1),
        loaded_cell_with_interface(
            HeldTree::Owned(tree_b_stated),
            Some("blk_b".into()),
            Some(&iface),
        ),
    );
    check_loaded("top", "", &pairings, &cells, &pins, &tech, &package, &top)
        .expect("matching single_cuts across named checked pins must pass");
}
