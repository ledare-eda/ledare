// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What is one conductor through a joint, a rail, a pad that a rail holds or
//! a piece of metal drawn before the routing.

use failures::Lacking;

use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::graph::segment::Direction::{DOWN, RIGHT};
use crate::testing::request_testing::{
    first, junction, pin, rail_rows, rect, request, segment, via,
};
use crate::testing::{
    Physical, fixed_box, metal, named_lack, names, optional_lack, request_testing,
};

use super::*;

#[test]
fn a_rail_holds_a_vias_pad_only_on_the_rails_layer() {
    let mut m = first("gf180mcuD");
    rail_rows(&mut m, -200, 200);
    let req = request(&m);
    let mut scene = Physical::new("gf180mcuD");
    scene.graph.nodes = vec![
        pin("r", "tap.rail", NativeArea::OFF),
        via("v", "m1", "m2", Some("r"), None),
    ];
    scene.terminals.insert(
        "r".into(),
        Shape::new("m1", Rect::new(-1000, -200, 1000, 200), "n"),
    );
    scene.sources.insert("r".into(), "tap.rail".into());
    for layer in ["m1", "m2"] {
        let footprints = [
            fixed_box("v", layer, "n", (0, 0, 400, 400), &["v"]),
            fixed_box("wire", layer, "n", (0, 0, 400, 400), &["r"]),
        ];
        scene.held = held(
            &req,
            &scene.graph,
            &scene.terminals,
            &scene.sources,
            &footprints,
            &Ordered::new(),
        );
        // The m1 pad is held by the rail, as is wire through r. The m2
        // rectangles overlap too, but the rail supplies no join on m2.
        assert_eq!(
            names(&scene.proof(&footprints, &[])),
            optional_lack(layer != "m1", named_lack("v", "m2", "wire"))
        );
    }
    // A held m1 pad cannot authorize a join to another shape's m2 pad.
    // These layers do not physically face, so a separation lack alone
    // cannot distinguish this negative identity control.
    let a = metal("v", (0, 0, 400, 400), &["v"]);
    let b = fixed_box("wire", "m2", "n", (0, 0, 400, 400), &["r"]);
    assert!(!one_conductor(
        &a,
        &b,
        &scene.continued_runs(),
        &scene.sources,
        &scene.held,
        &scene.pieces(),
        &scene.rail_sides,
    ));
}

#[test]
fn two_shapes_that_each_meet_a_pin_of_one_piece_are_one_conductor() {
    // A cell's terminal on m3, two pins of it, as two columns that stand
    // on one cell's pin each meet their own: two m3 shapes of its net that
    // meet them are one conductor, the terminal's metal joining them; not
    // one of another net, nor one on m4, nor two that meet pins of two
    // terminals apart, but of two that metal drawn before the routing joins
    // into one piece (`pin_pieces`), as an object is of its piece's pins.
    use request_testing::{request_pin, shape};
    let mut m = first("sky130A");
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    let terminal = |name: &str, x0: i64| placed_rust_proto::ledare::rows::Contact {
        name: name.into(),
        shape: buffa::MessageField::some(shape("m3", "n", rect(x0, 0, x0 + 400, 700))),
        region: buffa::MessageField::some(rect(x0, 0, x0 + 400, 700)),
        kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::TERMINAL),
        ..Default::default()
    };
    *rows = placed_rust_proto::ledare::rows::Rows {
        rows: vec![placed_rust_proto::ledare::rows::Row {
            name: "cells".into(),
            envelope: buffa::MessageField::some(rect(0, 0, 2400, 700)),
            contacts: vec![terminal("cells.X.l", 0), terminal("cells.X.r", 2000)],
            ..Default::default()
        }],
        ..Default::default()
    };
    m.pins.push(request_pin(
        "cells.X.l",
        shape("m3", "n", rect(0, 0, 400, 700)),
    ));
    m.pins.push(request_pin(
        "cells.X.r",
        shape("m3", "n", rect(2000, 0, 2400, 700)),
    ));
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    for (name, source, x0) in [
        ("up", "cells.X.l", 0),
        ("down", "cells.X.l", 0),
        ("far", "cells.X.r", 2000),
    ] {
        scene.graph.nodes.push(pin(name, source, NativeArea::OFF));
        scene.terminals.insert(
            name.into(),
            Shape::new("m3", Rect::new(x0, 0, x0 + 400, 700), "n"),
        );
        scene.sources.insert(name.into(), source.into());
    }
    let above = fixed_box("above", "m3", "n", (50, 500, 350, 900), &["up"]);
    let below = fixed_box("below", "m3", "n", (50, -200, 350, 200), &["down"]);
    let other = fixed_box("other", "m3", "p", (50, -200, 350, 200), &["down"]);
    let higher = fixed_box("higher", "m4", "n", (50, -200, 350, 200), &["down"]);
    let beyond = fixed_box("beyond", "m3", "n", (2050, -200, 2350, 200), &["far"]);
    scene.held = held(
        &req,
        &scene.graph,
        &scene.terminals,
        &scene.sources,
        &[],
        &Ordered::new(),
    );
    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    assert!(one(&above, &below));
    assert!(!one(&above, &other));
    assert!(!one(&above, &higher));
    assert!(!one(&above, &beyond));
    // A bar of n on m3 drawn before the routing from one terminal's metal
    // to the other's: one piece, so one conductor.
    scene
        .base
        .push(Shape::new("m3", Rect::new(400, 300, 2000, 600), "n"));
    let pieces = scene.pieces();
    assert!(one_conductor(
        &above,
        &beyond,
        &continued_runs,
        &scene.sources,
        &scene.held,
        &pieces,
        &scene.rail_sides,
    ));
}

#[test]
fn a_rail_continuation_holds_its_end_pad_through_the_half_width_boundary() {
    let mut m = first("sky130A");
    rail_rows(&mut m, -170, 170);
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    scene.pin("r", Rect::new(-1000, -170, 1000, 170), "n");
    scene.graph.nodes.extend([
        via("end", "m1", "m2", None, None),
        via("direct", "m1", "m2", Some("r"), None),
    ]);
    scene
        .graph
        .segments
        .push(segment("c", "m1", "r", "end", RIGHT, 340, true));
    scene.sources.insert("r".into(), "tap.rail".into());
    scene.continued.insert("c".into(), vec!["tap.rail".into()]);
    // A 340 nm continuation covers a centered end pad through half=170,
    // including equality. A larger pad adds metal beyond the rail; a via
    // directly on the rail pin is held independently of the continuation.
    for half in [100, 170, 200] {
        for (owner, layer, is_held) in [
            ("end", "m1", half <= 340 / 2),
            ("direct", "m1", true),
            ("end", "m2", false),
        ] {
            let pad = fixed_box(owner, layer, "n", (-half, -half, half, half), &[]);
            let wire = fixed_box("wire", layer, "n", (-half, -half, half, half), &["r"]);
            scene.held = held(
                &req,
                &scene.graph,
                &scene.terminals,
                &scene.sources,
                &[pad.clone(), wire.clone()],
                &scene.continued,
            );
            for pair in [[pad.clone(), wire.clone()], [wire, pad]] {
                assert_eq!(
                    names(&scene.proof(&pair, &[])),
                    optional_lack(!is_held, named_lack(&pair[0].owner, layer, &pair[1].owner)),
                    "{owner} {layer}, half={half}"
                );
            }
        }
    }
}

#[test]
fn conductor_identity_needs_an_owner_joint_or_the_matching_continuation_source() {
    let mut scene = Physical::new("gf180mcuD");
    scene.sources.insert("r".into(), "rail".into());
    scene.sources.insert("p".into(), "other".into());
    scene.continued.insert("c".into(), vec!["rail".into()]);
    for (a, b, joined) in [
        (
            metal("same", (0, 0, 400, 400), &[]),
            metal("same", (0, 0, 400, 400), &[]),
            true,
        ),
        (
            metal("a", (0, 0, 400, 400), &["j"]),
            metal("b", (0, 0, 400, 400), &["j"]),
            true,
        ),
        (
            metal("c", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["r"]),
            true,
        ),
        (
            metal("c", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["p"]),
            false,
        ),
        (
            metal("e", (0, 0, 400, 400), &[]),
            metal("wire", (0, 0, 400, 400), &["r"]),
            false,
        ),
        (
            metal("a", (0, 0, 400, 400), &[]),
            metal("b", (0, 0, 400, 400), &[]),
            false,
        ),
        // One owner also joins its shapes across facing layers, even
        // with distinct net labels; contact/tap has a real spacing rule.
        (
            fixed_box("same", "contact", "a", (0, 0, 400, 400), &[]),
            fixed_box("same", "tap", "b", (0, 0, 400, 400), &[]),
            true,
        ),
    ] {
        for pair in [[a.clone(), b.clone()], [b, a]] {
            let found = scene.proof(&pair, &[]);
            // Coincident rectangles have no gap to fill, and cannot be
            // separated. Only an explicit conductor identity permits them.
            assert_eq!(
                names(&found),
                optional_lack(!joined, named_lack(&pair[0].owner, "m1", &pair[1].owner))
            );
            if !joined {
                assert!(matches!(&found[0].1, Lacking::Unseparated(u) if u.one_net));
            }
        }
    }
    let space = scene.tech.space("m2", None).unwrap();
    for gap in [space - scene.tech.grid(), space] {
        let a = fixed_box("a", "m2", "a", (0, 0, 400, 400), &[]);
        let b = fixed_box("b", "m2", "b", (400 + gap, 0, 800 + gap, 400), &[]);
        let found = scene.proof(&[a, b], &[]);
        assert_eq!(
            names(&found),
            optional_lack(gap < space, named_lack("a", "m2", "b"))
        );
        if gap < space {
            assert!(matches!(&found[0].1, Lacking::Unseparated(u) if !u.one_net));
        }
    }
}

#[test]
fn one_conductor_zero_alloc_paths_cover_joins_continued_held_and_pieces() {
    let mut continued: ContinuedRuns = Ordered::new();
    continued.insert("cont_wire".to_string(), vec!["rail_src".to_string()]);
    let mut sources = Ordered::new();
    sources.insert("pin_rail".to_string(), "rail_src".to_string());
    sources.insert("pin_other".to_string(), "other_src".to_string());
    sources.insert("p1".to_string(), "cell.p1".to_string());
    sources.insert("p2".to_string(), "cell.p2".to_string());
    sources.insert("p3".to_string(), "cell.p3".to_string());
    let mut held: HeldRails = Ordered::new();
    held.insert(
        "held_via".to_string(),
        vec![("rail_src".to_string(), "m1".to_string())],
    );
    held.insert(
        "p1".to_string(),
        vec![("cell.p1".to_string(), "m2".to_string())],
    );
    held.insert(
        "p2".to_string(),
        vec![("cell.p2".to_string(), "m2".to_string())],
    );
    held.insert(
        "p3".to_string(),
        vec![("cell.p3".to_string(), "m2".to_string())],
    );
    let mut pieces: Ordered<String, usize> = Ordered::new();
    pieces.insert("p1".to_string(), 0);
    pieces.insert("p2".to_string(), 0);
    pieces.insert("p3".to_string(), 1);
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    // Shared join with asymmetric join-set sizes.
    let small_j = fixed_box("a", "m1", "n", (0, 0, 100, 100), &["j2"]);
    let big_j = fixed_box("b", "m1", "n", (0, 0, 100, 100), &["j0", "j1", "j2", "j3"]);
    assert!(check(&small_j, &big_j));
    assert!(check(&big_j, &small_j));
    // Continued wire joined to rail pin in both directions, rejected for wrong source.
    let cont = fixed_box("cont_wire", "m1", "n", (0, 0, 100, 100), &[]);
    let on_rail = fixed_box("seg", "m1", "n", (0, 0, 100, 100), &["pin_rail"]);
    let off_rail = fixed_box("seg", "m1", "n", (0, 0, 100, 100), &["pin_other"]);
    assert!(check(&cont, &on_rail));
    assert!(check(&on_rail, &cont));
    assert!(!check(&cont, &off_rail));
    // Held via matches on m1, not on m2.
    let hv_m1 = fixed_box("held_via", "m1", "n", (0, 0, 100, 100), &[]);
    let hv_m2 = fixed_box("held_via", "m2", "n", (0, 0, 100, 100), &[]);
    let on_rail_m2 = fixed_box("seg", "m2", "n", (0, 0, 100, 100), &["pin_rail"]);
    assert!(check(&hv_m1, &on_rail));
    assert!(check(&on_rail, &hv_m1));
    assert!(!check(&hv_m2, &on_rail_m2));
    // Piece connectivity on m2 (same piece joins, different piece or layer does not).
    let p1 = fixed_box("u", "m2", "n", (0, 0, 100, 100), &["p1"]);
    let p2 = fixed_box("v", "m2", "n", (500, 0, 600, 100), &["p2"]);
    let p3 = fixed_box("w", "m2", "n", (900, 0, 1000, 100), &["p3"]);
    let p1_m3 = fixed_box("u", "m3", "n", (0, 0, 100, 100), &["p1"]);
    let p2_m3 = fixed_box("v", "m3", "n", (500, 0, 600, 100), &["p2"]);
    assert!(check(&p1, &p2));
    assert!(check(&p2, &p1));
    assert!(!check(&p1, &p3));
    assert!(!check(&p1_m3, &p2_m3));
    // Different nets never join distinct owners.
    let net_a = fixed_box("u", "m2", "n1", (0, 0, 100, 100), &["p1"]);
    let net_b = fixed_box("v", "m2", "n2", (500, 0, 600, 100), &["p2"]);
    assert!(!check(&net_a, &net_b));
}

#[test]
fn one_conductor_handles_large_disjoint_and_matching_join_sets() {
    let continued = Ordered::new();
    let mut sources = Ordered::new();
    let mut held = Ordered::new();
    let mut pieces: Ordered<String, usize> = Ordered::new();
    let mut joins_a: Vec<String> = Vec::new();
    let mut joins_b: Vec<String> = Vec::new();
    for i in 0..20_usize {
        let ja = format!("ja_{i}");
        let jb = format!("jb_{i}");
        sources.insert(ja.clone(), format!("src_{i}"));
        sources.insert(jb.clone(), format!("src_b_{i}"));
        held.insert(ja.clone(), vec![(format!("src_{i}"), "m2".to_string())]);
        held.insert(jb.clone(), vec![(format!("src_b_{i}"), "m2".to_string())]);
        pieces.insert(ja.clone(), i);
        pieces.insert(jb.clone(), 100 + i);
        joins_a.push(ja);
        joins_b.push(jb);
    }
    let refs_a: Vec<&str> = joins_a.iter().map(String::as_str).collect();
    let refs_b: Vec<&str> = joins_b.iter().map(String::as_str).collect();
    let fa = fixed_box("u", "m2", "n", (0, 0, 100, 100), &refs_a);
    let fb = fixed_box("v", "m2", "n", (500, 0, 600, 100), &refs_b);
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    // 20 disjoint eligible joins on both sides (> 8 threshold -> HashSet path).
    assert!(!check(&fa, &fb));
    assert!(!check(&fb, &fa));

    // Share one piece across the two large join sets.
    pieces.insert("jb_19".to_string(), 7);
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &continued, &sources, &held, &pieces, &rail_sides)
    };
    assert!(check(&fa, &fb));
    assert!(check(&fb, &fa));

    // Wrong layer does not match even with a shared piece id.
    let fa_m3 = fixed_box("u", "m3", "n", (0, 0, 100, 100), &refs_a);
    let fb_m3 = fixed_box("v", "m3", "n", (500, 0, 600, 100), &refs_b);
    assert!(!check(&fa_m3, &fb_m3));

    // Asymmetric small (<= 8) vs large (> 8) join sets.
    let small_match = fixed_box("s", "m2", "n", (0, 0, 100, 100), &["ja_0", "ja_7", "ja_1"]);
    let small_disjoint = fixed_box("s", "m2", "n", (0, 0, 100, 100), &["ja_0", "ja_1", "ja_2"]);
    assert!(check(&small_match, &fb));
    assert!(check(&fb, &small_match));
    assert!(!check(&small_disjoint, &fb));

    // Large balanced interleaved join sets (exercises `BTreeSet::intersection`
    // linear merge in `shares_join`, including different-net pairs).
    let even_joins: Vec<String> = (0..64).map(|i| format!("j_{:03}", 2 * i)).collect();
    let odd_joins: Vec<String> = (0..64).map(|i| format!("j_{:03}", 2 * i + 1)).collect();
    let even_refs: Vec<&str> = even_joins.iter().map(String::as_str).collect();
    let odd_refs: Vec<&str> = odd_joins.iter().map(String::as_str).collect();
    let f_even = fixed_box("e", "m1", "net_a", (0, 0, 100, 100), &even_refs);
    let f_odd = fixed_box("o", "m1", "net_b", (200, 0, 300, 100), &odd_refs);
    assert!(!check(&f_even, &f_odd));
    let mut odd_with_match = odd_joins.clone();
    odd_with_match.push("j_064".to_string());
    let odd_match_refs: Vec<&str> = odd_with_match.iter().map(String::as_str).collect();
    let f_odd_match = fixed_box("o", "m1", "net_b", (200, 0, 300, 100), &odd_match_refs);
    assert!(check(&f_even, &f_odd_match));
    assert!(check(&f_odd_match, &f_even));

    // Large imbalanced (9:1) join sets: both disjoint ranges and interleaved
    // disjoint sets go through `BTreeSet::intersection` (> 2 joins).
    let small_9_1: Vec<String> = (0..16).map(|i| format!("r_{:04}", i * 9)).collect();
    let large_interleaved: Vec<String> = (0..144).map(|i| format!("r_{:04}", i * 9 + 1)).collect();
    let large_disjoint_range: Vec<String> = (0..144).map(|i| format!("z_{:04}", i)).collect();
    let s_refs: Vec<&str> = small_9_1.iter().map(String::as_str).collect();
    let li_refs: Vec<&str> = large_interleaved.iter().map(String::as_str).collect();
    let ld_refs: Vec<&str> = large_disjoint_range.iter().map(String::as_str).collect();
    let fs = fixed_box("s", "m1", "net_a", (0, 0, 100, 100), &s_refs);
    let fli = fixed_box("li", "m1", "net_b", (200, 0, 300, 100), &li_refs);
    let fld = fixed_box("ld", "m1", "net_b", (200, 0, 300, 100), &ld_refs);
    assert!(!check(&fs, &fli));
    assert!(!check(&fs, &fld));
    let mut large_match = large_interleaved.clone();
    large_match.push("r_0063".to_string());
    let lm_refs: Vec<&str> = large_match.iter().map(String::as_str).collect();
    let flm = fixed_box("lm", "m1", "net_b", (200, 0, 300, 100), &lm_refs);
    assert!(check(&fs, &flm));
}

#[test]
fn opposing_perpendicular_runs_on_a_rail_are_one_conductor_and_same_side_are_not() {
    // A horizontal tap rail on m1, 360 nm tall (-180 to 180) on gf180mcuD
    // (where m1 width is 230/240 nm and space is 230 nm, so two straps
    // cannot separate in y inside the rail). Two vertical runs entering from
    // opposite sides (above vs below) stay on opposite sides outside the
    // rail, with the rail's metal joining them and covering any gap between
    // their ends within it: one_conductor is true (for aligned 0 nm,
    // partially overlapping 100 nm, and horizontally facing 300 nm offsets,
    // and for a taller rail leaving a vertical gap inside the rail). Two
    // same-side straps face each other across air outside the rail and MUST
    // stay separated (one_conductor is false). A pass-through run, a
    // parallel run, another layer, another rail of the same net, and another
    // net are also false; a run bridging two rails opposes straps on the
    // opposite side of each.
    use request_testing::graph::segment::Direction::{DOWN, LEFT, UP};
    let mut m = first("gf180mcuD");
    rail_rows(&mut m, -180, 180);
    // Add a second tap row of the same net so cross-rail and bridging runs
    // can be tested against two distinct rails.
    let rail2 = request_testing::shape("m1", "vss", rect(-1000, 2000, 1000, 2360));
    let native_rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    native_rows.rows.push(placed_rust_proto::ledare::rows::Row {
        name: "tap2".into(),
        envelope: buffa::MessageField::some(rect(-1000, 2000, 1000, 2360)),
        rail: buffa::MessageField::some(placed_rust_proto::ledare::rows::Contact {
            name: "tap2.rail".into(),
            shape: buffa::MessageField::some(rail2.clone()),
            region: buffa::MessageField::some(rect(-1000, 2000, 1000, 2360)),
            kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::RAIL),
            ..Default::default()
        }),
        ..Default::default()
    });
    native_rows.least.push(0);
    native_rows
        .stated
        .push(placed_rust_proto::ledare::rows::Gap {
            gap: Some(placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap::Nm(0)),
            ..Default::default()
        });
    let req = request(&m);
    let rail_rect = Rect::new(-1000, -180, 1000, 180);
    let rail2_rect = Rect::new(-1000, 2000, 1000, 2360);
    let mut scene = Physical::new("gf180mcuD");
    scene.base.push(Shape::new("m1", rail_rect, "vss"));
    scene.base.push(Shape::new("m1", rail2_rect, "vss"));

    let rail_pins = [
        ("r_top1", "tap.rail", rail_rect),
        ("r_top2", "tap.rail", rail_rect),
        ("r_bot1", "tap.rail", rail_rect),
        ("r_bot2", "tap.rail", rail_rect),
        ("r_via", "tap.rail", rail_rect),
        ("r_mid", "tap.rail", rail_rect),
        ("r_par", "tap.rail", rail_rect),
        ("r_in1", "tap.rail", rail_rect),
        ("r_in2", "tap.rail", rail_rect),
        ("r_br1", "tap.rail", rail_rect),
        ("r_br2", "tap2.rail", rail2_rect),
        ("r2_top", "tap2.rail", rail2_rect),
        ("r2_bot", "tap2.rail", rail2_rect),
    ];
    for (p, src, r) in rail_pins {
        scene.graph.nodes.push(pin(p, src, NativeArea::OFF));
        scene.terminals.insert(p.into(), Shape::new("m1", r, "vss"));
        scene.sources.insert(p.into(), src.into());
    }
    scene.graph.nodes.extend([
        via("v_rail", "m1", "m2", Some("r_via"), None),
        junction("j_top", "m1", false),
        junction("j_bot", "m1", false),
        junction("j_mid", "m1", false),
        junction("j_out", "m1", false),
        junction("j_m2", "m2", false),
    ]);

    // Canonicalized runs (each turned UP/RIGHT as `straight_runs::chained`
    // gives them) plus raw DOWN/LEFT single segments to exercise both paths.
    let runs: Vec<Vec<request_testing::graph::Segment>> = vec![
        // Entering tap.rail from above (DOWN authored as c -> r_top1)
        vec![segment("s_top1", "m1", "j_top", "r_top1", DOWN, 240, false)],
        // Entering tap.rail from above (UP from r_top2 -> j_top)
        vec![segment("s_top2", "m1", "r_top2", "j_top", UP, 240, false)],
        // Entering tap.rail from below (UP authored as j_bot -> r_bot1)
        vec![segment("s_bot1", "m1", "j_bot", "r_bot1", UP, 240, false)],
        // Entering tap.rail from below (DOWN from r_bot2 -> j_bot)
        vec![segment("s_bot2", "m1", "r_bot2", "j_bot", DOWN, 240, false)],
        // Entering tap.rail from above through a via at r_via (multi-segment)
        vec![
            segment("s_via", "m1", "v_rail", "j_mid", UP, 240, false),
            segment("s_via_hi", "m1", "j_mid", "j_top", UP, 240, false),
        ],
        // On m2 at v_rail (wrong layer for tap.rail)
        vec![segment("s_m2", "m2", "v_rail", "j_m2", UP, 280, false)],
        // Passing THROUGH r_mid on tap.rail (interior point only)
        vec![
            segment("s_thru", "m1", "j_bot", "r_mid", UP, 240, false),
            segment("s_thru_hi", "m1", "r_mid", "j_top", UP, 240, false),
        ],
        // Parallel (horizontal, non-continuing) run from r_par
        vec![segment("s_par", "m1", "r_par", "j_out", RIGHT, 240, false)],
        // Parallel (horizontal, non-continuing) run going LEFT from r_par
        vec![segment("s_par_l", "m1", "r_par", "j_out", LEFT, 240, false)],
        // Vertical run with BOTH ends on tap.rail
        vec![segment("s_in", "m1", "r_in1", "r_in2", UP, 240, false)],
        // Vertical run bridging tap.rail (low) -> tap2.rail (high)
        vec![segment("s_bridge", "m1", "r_br1", "r_br2", UP, 240, false)],
        // Straps on tap2.rail from above and below
        vec![segment("s2_top", "m1", "r2_top", "j_top", UP, 240, false)],
        vec![segment("s2_bot", "m1", "j_bot", "r2_bot", UP, 240, false)],
    ];
    scene.rail_sides = rail_sides(
        &req,
        &scene.graph,
        &runs,
        &scene.terminals,
        &scene.sources,
        &scene.tech,
    );
    scene.held = held(
        &req,
        &scene.graph,
        &scene.terminals,
        &scene.sources,
        &[],
        &scene.continued,
    );

    let fp = |owner: &str, layer: &str, net: &str, r: (i64, i64, i64, i64), joins: &[&str]| {
        fixed_box(owner, layer, net, r, joins)
    };
    let top1 = fp("s_top1", "m1", "vss", (0, -60, 240, 800), &["r_top1"]);
    let top2 = fp("s_top2", "m1", "vss", (100, -60, 340, 800), &["r_top2"]);
    let bot1_aligned = fp("s_bot1", "m1", "vss", (0, -800, 240, 60), &["r_bot1"]);
    let bot1_off100 = fp("s_bot1", "m1", "vss", (100, -800, 340, 60), &["r_bot1"]);
    let bot1_off300 = fp("s_bot1", "m1", "vss", (300, -800, 540, 60), &["r_bot1"]);
    let bot2 = fp("s_bot2", "m1", "vss", (100, -800, 340, 60), &["r_bot2"]);
    let via_top = fp("s_via", "m1", "vss", (0, -60, 240, 800), &["r_via"]);
    let m2_top = fp("s_m2", "m2", "vss", (0, -60, 280, 800), &["r_via"]);
    let m2_bot = fp("s_bot1", "m2", "vss", (0, -800, 280, 60), &["r_bot1"]);
    let thru = fp("s_thru", "m1", "vss", (0, -800, 240, 800), &["r_mid"]);
    let par = fp("s_par", "m1", "vss", (0, -120, 1400, 120), &["r_par"]);
    let par_l = fp("s_par_l", "m1", "vss", (-1400, -120, 0, 120), &["r_par"]);
    let inside = fp(
        "s_in",
        "m1",
        "vss",
        (0, -180, 240, 180),
        &["r_in1", "r_in2"],
    );
    let bridge = fp(
        "s_bridge",
        "m1",
        "vss",
        (0, -60, 240, 2240),
        &["r_br1", "r_br2"],
    );
    let r2_top = fp("s2_top", "m1", "vss", (0, 2120, 240, 2800), &["r2_top"]);
    let r2_bot = fp("s2_bot", "m1", "vss", (0, 1400, 240, 2240), &["r2_bot"]);
    let other_net = fp("s_bot1", "m1", "vdd", (0, -800, 240, 60), &["r_bot1"]);

    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let is_one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    // Opposite sides of tap.rail (all authoring directions, via-at-rail end).
    assert!(is_one(&top1, &bot1_aligned));
    assert!(is_one(&bot1_aligned, &top1));
    assert!(is_one(&top2, &bot2));
    assert!(is_one(&via_top, &bot1_aligned));
    // Both ends inside tap.rail: one conductor with either side.
    assert!(is_one(&inside, &top1));
    assert!(is_one(&inside, &bot1_aligned));
    // Bridging run opposes straps on the far side of each rail, not the same side.
    assert!(is_one(&bridge, &bot1_aligned));
    assert!(is_one(&bridge, &r2_top));
    assert!(!is_one(&bridge, &top1));
    assert!(!is_one(&bridge, &r2_bot));
    // Same-side straps on tap.rail MUST NOT be one_conductor!
    assert!(!is_one(&top1, &top2));
    assert!(!is_one(&bot1_aligned, &bot2));
    // Pass-through, parallel non-continuing, wrong layer, other rail, other net.
    assert!(!is_one(&thru, &top1));
    assert!(!is_one(&thru, &bot1_aligned));
    assert!(!is_one(&par, &top1));
    assert!(!is_one(&par, &bot1_aligned));
    assert!(!is_one(&par_l, &top1));
    assert!(!is_one(&m2_top, &m2_bot));
    assert!(!is_one(&top1, &r2_bot));
    assert!(!is_one(&top1, &other_net));

    // Full separation + unfilled + corners proof on the real rail geometry:
    // aligned (0 nm), partially overlapping (100 nm), and horizontally facing
    // (300 nm -> 60 nm gap covered by the rail) all pass with zero lacks.
    for bot in [&bot1_aligned, &bot1_off100, &bot1_off300] {
        assert_eq!(
            names(&scene.proof(&[top1.clone(), bot.clone()], &[])),
            vec![]
        );
    }
    // Opposing straps that leave a 20 nm vertical gap inside a 500 nm rail:
    // covered by the rail's metal, so zero lacks (no Unfilled lack).
    let mut tall = Physical::new("gf180mcuD");
    tall.base
        .push(Shape::new("m1", Rect::new(-1000, -250, 1000, 250), "vss"));
    tall.graph = scene.graph.clone();
    tall.terminals = scene.terminals.clone();
    tall.sources = scene.sources.clone();
    tall.rail_sides = scene.rail_sides.clone();
    let top_gap = fp("s_top1", "m1", "vss", (0, 10, 240, 800), &["r_top1"]);
    let bot_gap = fp("s_bot1", "m1", "vss", (0, -800, 240, -10), &["r_bot1"]);
    assert_eq!(names(&tall.proof(&[top_gap, bot_gap], &[])), vec![]);

    // Regression: two same-side straps on the rail within min_space MUST lack
    // separation in `proofs::lacks`.
    assert_eq!(
        names(&scene.proof(&[top1, top2], &[])),
        vec![named_lack("s_top1", "m1", "s_top2")]
    );
}

#[test]
fn opposing_horizontal_runs_on_an_upright_rail_are_one_conductor_and_same_side_are_not() {
    // A row of cells' upright rail pin on m3 (upright = true, 400 nm wide by
    // 2000 nm tall on sky130A, where m3 min_space is 300 nm and wide_space is
    // 400 nm, so 400 nm >= max(300, 400) while 400 < 2*300 + 300 = 900).
    // Opposing horizontal runs (from left vs from right) are one conductor
    // with zero lacks (aligned and offset in y); same-side horizontal runs
    // and vertical (parallel) runs are not.
    use request_testing::graph::segment::Direction::{DOWN, LEFT, UP};
    use request_testing::{request_pin, shape};
    let mut m = first("sky130A");
    let rail_rect = Rect::new(-200, -1000, 200, 1000);
    let rail_msg = shape("m3", "vss", rect(-200, -1000, 200, 1000));
    *m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
        rows: vec![placed_rust_proto::ledare::rows::Row {
            name: "cells".into(),
            envelope: buffa::MessageField::some(rect(-200, -1000, 200, 1000)),
            contacts: vec![placed_rust_proto::ledare::rows::Contact {
                name: "cells.X.vss".into(),
                shape: buffa::MessageField::some(rail_msg.clone()),
                region: buffa::MessageField::some(rect(-200, -1000, 200, 1000)),
                kind: buffa::EnumValue::from(placed_rust_proto::ledare::rows::contact::Kind::RAIL),
                upright: true,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    m.pins.push(request_pin("cells.X.vss", rail_msg));
    let req = request(&m);
    let mut scene = Physical::new("sky130A");
    scene.base.push(Shape::new("m3", rail_rect, "vss"));
    for p in ["p_l1", "p_l2", "p_r1", "p_r2", "p_v1", "p_v2"] {
        scene
            .graph
            .nodes
            .push(pin(p, "cells.X.vss", NativeArea::OFF));
        scene
            .terminals
            .insert(p.into(), Shape::new("m3", rail_rect, "vss"));
        scene.sources.insert(p.into(), "cells.X.vss".into());
    }
    scene.graph.nodes.extend([
        junction("j_l", "m3", false),
        junction("j_r", "m3", false),
        junction("j_u", "m3", false),
    ]);
    let runs = vec![
        vec![segment("left1", "m3", "j_l", "p_l1", RIGHT, 300, false)],
        vec![segment("left2", "m3", "p_l2", "j_l", LEFT, 300, false)],
        vec![segment("right1", "m3", "j_r", "p_r1", LEFT, 300, false)],
        vec![segment("right2", "m3", "p_r2", "j_r", RIGHT, 300, false)],
        // Vertical runs are parallel to the upright rail: must not match.
        vec![segment("vert_u", "m3", "p_v1", "j_u", UP, 300, false)],
        vec![segment("vert_d", "m3", "j_u", "p_v2", DOWN, 300, false)],
    ];
    scene.rail_sides = rail_sides(
        &req,
        &scene.graph,
        &runs,
        &scene.terminals,
        &scene.sources,
        &scene.tech,
    );
    let fp = |owner: &str, r: (i64, i64, i64, i64), p: &str| fixed_box(owner, "m3", "vss", r, &[p]);
    let left1 = fp("left1", (-900, 0, 120, 300), "p_l1");
    let left2 = fp("left2", (-900, 100, 120, 400), "p_l2");
    let right1_aligned = fp("right1", (-120, 0, 900, 300), "p_r1");
    let right1_off100 = fp("right1", (-120, 100, 900, 400), "p_r1");
    let right2 = fp("right2", (-120, 0, 900, 300), "p_r2");
    let vert_u = fp("vert_u", (-150, -150, 150, 1500), "p_v1");
    let vert_d = fp("vert_d", (-150, -150, 150, 1500), "p_v2");
    let pieces = scene.pieces();
    let continued_runs = scene.continued_runs();
    let is_one = |a: &Footprint, b: &Footprint| {
        one_conductor(
            a,
            b,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        )
    };
    assert!(is_one(&left1, &right1_aligned));
    assert!(is_one(&left2, &right2));
    assert!(!is_one(&left1, &left2));
    assert!(!is_one(&right1_aligned, &right2));
    assert!(!is_one(&vert_u, &left1));
    assert!(!is_one(&vert_u, &vert_d));
    assert_eq!(
        names(&scene.proof(&[left1.clone(), right1_aligned], &[])),
        vec![]
    );
    assert_eq!(
        names(&scene.proof(&[left1.clone(), right1_off100], &[])),
        vec![]
    );
    assert_eq!(
        names(&scene.proof(&[left1, left2], &[])),
        vec![named_lack("left1", "m3", "left2")]
    );
}

#[test]
fn thin_and_off_grid_rails_do_not_exempt_opposing_runs() {
    // A rail thinner than max(min_space_nm, wide_space_nm) (such as a 230 nm
    // sky130A m1 cell rail where m1.3a wide_space is 280 nm, or a 360 nm
    // sky130A m3 rail where m3.3c wide_space is 400 nm) can expose opposing
    // exterior corners to an attached-edge wide-metal DRC violation, and an
    // off-grid rail can snap an endcap past a rail edge. Neither qualifies
    // for `rail_sides`.
    use request_testing::graph::segment::Direction::{LEFT, UP};
    use request_testing::{request_pin, shape};

    let check_case = |layer: &str,
                      upright: bool,
                      rail_r: Rect,
                      upper_box: (i64, i64, i64, i64),
                      lower_box: (i64, i64, i64, i64),
                      expect_exempt: bool| {
        let mut m = first("sky130A");
        let rail_msg = shape(
            layer,
            "vss",
            rect(rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1),
        );
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
            rows: vec![placed_rust_proto::ledare::rows::Row {
                name: "cells".into(),
                envelope: buffa::MessageField::some(rect(
                    rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1,
                )),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "cells.X.vss".into(),
                    shape: buffa::MessageField::some(rail_msg.clone()),
                    region: buffa::MessageField::some(rect(
                        rail_r.x0, rail_r.y0, rail_r.x1, rail_r.y1,
                    )),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    upright,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        m.pins.push(request_pin("cells.X.vss", rail_msg));
        let req = request(&m);
        let mut scene = Physical::new("sky130A");
        scene.base.push(Shape::new(layer, rail_r, "vss"));
        for p in ["p_a", "p_b"] {
            scene
                .graph
                .nodes
                .push(pin(p, "cells.X.vss", NativeArea::OFF));
            scene
                .terminals
                .insert(p.into(), Shape::new(layer, rail_r, "vss"));
            scene.sources.insert(p.into(), "cells.X.vss".into());
        }
        scene
            .graph
            .nodes
            .extend([junction("j_a", layer, false), junction("j_b", layer, false)]);
        let (dir_a, dir_b) = if upright { (LEFT, RIGHT) } else { (DOWN, UP) };
        let runs = vec![
            vec![segment("s_a", layer, "j_a", "p_a", dir_a, 140, false)],
            vec![segment("s_b", layer, "j_b", "p_b", dir_b, 140, false)],
        ];
        scene.rail_sides = rail_sides(
            &req,
            &scene.graph,
            &runs,
            &scene.terminals,
            &scene.sources,
            &scene.tech,
        );
        let fa = fixed_box("s_a", layer, "vss", upper_box, &["p_a"]);
        let fb = fixed_box("s_b", layer, "vss", lower_box, &["p_b"]);
        let pieces = scene.pieces();
        let continued_runs = scene.continued_runs();
        let exempt = one_conductor(
            &fa,
            &fb,
            &continued_runs,
            &scene.sources,
            &scene.held,
            &pieces,
            &scene.rail_sides,
        );
        assert_eq!(exempt, expect_exempt, "layer={layer} rail={rail_r:?}");
        let lacks = names(&scene.proof(&[fa, fb], &[]));
        if expect_exempt {
            assert!(lacks.is_empty(), "layer={layer} rail={rail_r:?}: {lacks:?}");
        } else {
            assert_eq!(
                lacks,
                vec![named_lack("s_a", layer, "s_b")],
                "layer={layer} rail={rail_r:?}"
            );
        }
    };

    // Counterexample: 230 nm sky130A m1 cell rail (< 280 nm m1.3a wide space)
    // with upper strap (0, 10, 220, 880) and lower strap (355, -800, 495, 140):
    // must NOT be exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, 0, 1000, 230),
        (0, 10, 220, 880),
        (355, -800, 495, 140),
        false,
    );
    // Boundary: 280 nm sky130A m1 cell rail (== 280 nm wide space): exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, 0, 1000, 280),
        (0, 10, 220, 880),
        (355, -800, 495, 140),
        true,
    );
    // Thin upright sky130A m3 rail: 360 nm < 400 nm m3.3c wide space: NOT exempted.
    check_case(
        "m3",
        true,
        Rect::new(-180, -1000, 180, 1000),
        (-120, 0, 900, 300),
        (-900, 100, 120, 400),
        false,
    );
    // Off-grid 360 nm sky130A m1 rail (y0 = -178, y1 = 182 on 5 nm grid): NOT exempted.
    check_case(
        "m1",
        false,
        Rect::new(0, -178, 1000, 182),
        (0, -60, 220, 880),
        (355, -800, 495, 60),
        false,
    );
}
