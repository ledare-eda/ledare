// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks' words, each what fill_exclusion.py gave on the same
//! inputs before its port (on gf180mcuD's layers, ndmy and pmndmy, ndmy's
//! space 20 um, and sky130A's, which has no ndmy); fill_exclusion_test.py
//! tests the checks through `Layout.finish` on drawn cells.

use super::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn t(x: i64, y: i64, rotation: i32, mirror: bool) -> Transform {
    Transform {
        x,
        y,
        rotation,
        mirror,
    }
}

#[test]
fn a_plate_or_an_area_uncovered_and_a_marker_beyond_them_are_found() {
    let shapes = [
        ("capm", r(0, 0, 10000, 10000)),
        ("m4", r(-1000, -1000, 11000, 11000)),
        ("ndmy", r(-1000, -1000, 11000, 6000)),
        ("ndmy", r(20000, 0, 25000, 5000)),
        ("ndmy", r(30000, 0, 40000, 10000)),
        ("pmndmy", r(30000, 0, 35000, 10000)),
        ("pmndmy", r(50000, 0, 51000, 1000)),
    ];
    let areas = [Area {
        statement: r#"exclude_fill("C1", "C2", why='matched array')"#,
        rect: r(30000, 0, 40000, 10000),
    }];
    let plates = [r(-1000, -1000, 11000, 11000)];
    let expected = [
        r#"ndmy doesn't cover the bottom plate at (-1, -1)-(11, 11) um"#,
        r#"ndmy at (20, 0)-(25, 5) um reaches beyond MIM capacitors' bottom plates and the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        r#"pmndmy doesn't cover exclude_fill("C1", "C2", why='matched array')'s area, (30, 0)-(40, 10) um"#,
        r#"pmndmy at (50, 0)-(51, 1) um reaches beyond the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
    ];
    assert_eq!(
        unexcluded(&shapes, "ndmy", &["pmndmy"], &plates, &areas),
        expected
    );
}

#[test]
fn a_pdk_without_the_plates_layer_checks_each_stated_layer() {
    let shapes = [
        ("waffle_drop_m1", r(0, 0, 5000, 5000)),
        ("waffle_drop_m2", r(0, 0, 2000, 5000)),
        ("waffle_drop_m2", r(2000, 0, 5000, 5000)),
        ("waffle_drop_m3", r(0, 0, 5000, 6000)),
    ];
    let areas = [Area {
        statement: r#"exclude_fill("R1", why="it's matched")"#,
        rect: r(0, 0, 5000, 5000),
    }];
    let layers = [
        "waffle_drop_diff",
        "waffle_drop_poly",
        "waffle_drop_m1",
        "waffle_drop_m2",
        "waffle_drop_m3",
        "waffle_drop_m4",
        "waffle_drop_m5",
    ];
    let expected = [
        r#"waffle_drop_diff doesn't cover exclude_fill("R1", why="it's matched")'s area, (0, 0)-(5, 5) um"#,
        r#"waffle_drop_poly doesn't cover exclude_fill("R1", why="it's matched")'s area, (0, 0)-(5, 5) um"#,
        r#"waffle_drop_m3 at (0, 0)-(5, 6) um reaches beyond the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        r#"waffle_drop_m4 doesn't cover exclude_fill("R1", why="it's matched")'s area, (0, 0)-(5, 5) um"#,
        r#"waffle_drop_m5 doesn't cover exclude_fill("R1", why="it's matched")'s area, (0, 0)-(5, 5) um"#,
    ];
    assert_eq!(unexcluded(&shapes, "", &layers, &[], &areas), expected);
}

/// C2's bottom plate in `mirrored_capacitors`' cells, upright 30 um right of
/// C1, and its NDMY.
const C2_PLATE: Rect = Rect {
    x0: 29400,
    y0: -600,
    x1: 37060,
    y1: 6600,
};

/// The cells of fill_exclusion_test.py's mirrored capacitors on gf180mcuD,
/// as `Layout`'s own `capacitor`, since deleted, drew them: C1, a MIM
/// capacitor 6 um square, at the origin, mirrored about x, which no row
/// states, and turned by each quarter, and C2 upright; at each turn, C1's
/// bottom plate, as `bottom_plates` found it then, the NDMY that it drew over the
/// plate, the same rectangle, and where a drawing that mirrored the plate
/// but not its NDMY would have drawn that, the regression that the Python
/// test's mirrored case guarded: (rotation, plate, NDMY unmirrored). Each
/// cell's only shapes on the layers that `unexcluded` reads are the two
/// capacitors' NDMY; it states no area.
fn mirrored_capacitors() -> [(i32, Rect, Rect); 4] {
    [
        (0, r(-600, -6600, 7060, 600), r(-600, -600, 7060, 6600)),
        (90, r(-600, -600, 6600, 7060), r(-6600, -600, 600, 7060)),
        (180, r(-7060, -600, 600, 6600), r(-7060, -6600, 600, 600)),
        (270, r(-6600, -7060, 600, 600), r(-600, -7060, 6600, 600)),
    ]
}

#[test]
fn a_mirrored_capacitors_plate_under_its_own_ndmy_is_covered_at_each_turn() {
    for (rotation, plate, _) in mirrored_capacitors() {
        let shapes = [("ndmy", plate), ("ndmy", C2_PLATE)];
        assert_eq!(
            unexcluded(&shapes, "ndmy", &["pmndmy"], &[plate, C2_PLATE], &[]),
            Vec::<String>::new(),
            "turned {rotation}"
        );
    }
}

#[test]
fn a_mirrored_capacitors_ndmy_left_unmirrored_is_found_at_each_turn() {
    // The old Python's words on each cell as `Layout.finish` read it, its
    // capacitor's NDMY drawn without the mirror that turned its plates.
    let expected = [
        [
            r#"ndmy doesn't cover the bottom plate at (-0.6, -6.6)-(7.06, 0.6) um"#,
            r#"ndmy at (-0.6, -0.6)-(7.06, 6.6) um reaches beyond MIM capacitors' bottom plates and the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        ],
        [
            r#"ndmy doesn't cover the bottom plate at (-0.6, -0.6)-(6.6, 7.06) um"#,
            r#"ndmy at (-6.6, -0.6)-(0.6, 7.06) um reaches beyond MIM capacitors' bottom plates and the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        ],
        [
            r#"ndmy doesn't cover the bottom plate at (-7.06, -0.6)-(0.6, 6.6) um"#,
            r#"ndmy at (-7.06, -6.6)-(0.6, 0.6) um reaches beyond MIM capacitors' bottom plates and the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        ],
        [
            r#"ndmy doesn't cover the bottom plate at (-6.6, -7.06)-(0.6, 0.6) um"#,
            r#"ndmy at (-0.6, -7.06)-(6.6, 0.6) um reaches beyond MIM capacitors' bottom plates and the areas that the block states, the only places where the fill is kept out (state an area with Layout.exclude_fill)"#,
        ],
    ];
    for ((rotation, plate, unmirrored), words) in mirrored_capacitors().into_iter().zip(expected) {
        let shapes = [("ndmy", unmirrored), ("ndmy", C2_PLATE)];
        assert_eq!(
            unexcluded(&shapes, "ndmy", &["pmndmy"], &[plate, C2_PLATE], &[]),
            words,
            "turned {rotation}"
        );
    }
}

/// A block of `over_reserved`'s cases: the block, its box, its transform,
/// its cell's shapes and its pins.
type Placing = (
    Block<'static>,
    Rect,
    Transform,
    Vec<(&'static str, Rect)>,
    Vec<(&'static str, Rect)>,
);

/// The cell of `over_reserved`'s cases: XA, its fill on m1 and m3, with
/// shapes and a pin of its own; XB, open on every layer, over XA's corner;
/// XC, narrower than twice the ring; XD, turned 90 and mirrored.
fn reserving_cell() -> (Vec<Shape<'static>>, Vec<Placing>) {
    let shape = |layer: &'static str, rect: Rect| Shape { layer, rect };
    let shapes = vec![
        shape("m1", r(40000, 11000, 44000, 15000)),
        shape("m1", r(39000, 11000, 44000, 15000)),
        shape("m1", r(31000, 1500, 33000, 2500)),
        shape("m1", r(46500, 17500, 47500, 18500)),
        shape("m2", r(35000, 10000, 36000, 11000)),
        shape("m3", r(35000, 10000, 36000, 11000)),
        shape("m1", r(60500, 500, 61000, 1000)),
        shape("m1", r(83000, 3000, 85000, 7000)),
        shape("m1", r(83000, 3000, 85000, 8000)),
    ];
    let block = |name: &'static str, cell: &'static str| Block { name, cell };
    let placed = vec![
        (
            block("XA", "a"),
            r(30000, 1000, 50000, 21000),
            t(30000, 1000, 0, false),
            vec![
                ("m4", r(0, 0, 20000, 20000)),
                ("m1", r(0, 0, 6000, 6000)),
                ("m1", r(10000, 10000, 14000, 14000)),
            ],
            vec![("m1", r(46000, 17000, 48000, 19000))],
        ),
        (
            block("XB", "b"),
            r(45000, 15000, 51000, 21000),
            t(45000, 15000, 0, false),
            vec![("m3", r(0, 0, 6000, 6000))],
            vec![],
        ),
        (
            block("XC", "c"),
            r(60000, 0, 63000, 3000),
            t(60000, 0, 0, false),
            vec![("m1", r(0, 0, 3000, 3000))],
            vec![],
        ),
        (
            block("XD", "d"),
            r(80000, 0, 90000, 10000),
            t(80000, 0, 90, true),
            vec![
                ("m4", r(0, 0, 10000, 10000)),
                ("m1", r(3000, 3000, 7000, 5000)),
            ],
            vec![],
        ),
    ];
    (shapes, placed)
}

/// The mechanism alone, of a PDK whose blocks route on no metal: no layer
/// is crossed (`over_reserved`'s `crossed`), so a shape on m1 over a block's
/// fill is found as one on diffusion is where blocks route on m1 to m5
/// (`a_parents_metal_crosses_a_blocks_fill_on_the_metals_alone`).
#[test]
fn a_shape_over_a_blocks_own_fill_and_two_blocks_that_overlap_are_found() {
    let (shapes, placed) = reserving_cell();
    let reserving: Vec<Reserving<'_>> = placed
        .iter()
        .map(|(block, bbox, transform, flat, pins)| Reserving {
            block: *block,
            bbox: *bbox,
            transform: *transform,
            shapes: flat,
            pins,
        })
        .collect();
    let edges = [("m1", 2000), ("m2", 2000), ("m3", 2000)];
    let expected = [
        r#"m1 at (39, 11)-(44, 15) um is over XA (a), whose own fill is on m1, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those"#,
        r#"m2 at (35, 10)-(36, 11) um is over XA (a), whose own fill is on m2, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those"#,
        r#"m3 at (35, 10)-(36, 11) um is over XA (a), whose own fill is on m3, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those"#,
        r#"m1 at (46.5, 17.5)-(47.5, 18.5) um is over XB (b), whose own fill is on m1, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those"#,
        r#"m1 at (83, 3)-(85, 8) um is over XD (d), whose own fill is on m1, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those"#,
        r#"XA (a) and XB (b) overlap, each with its own fill"#,
    ];
    assert_eq!(
        over_reserved(&shapes, &reserving, &edges, &[]),
        Ok(expected.map(String::from).to_vec())
    );
}

/// One block X1 whose box is `bbox`, its own cell's shape filling it, and
/// the cell's m1 `over` it; `over_reserved`'s answer with a ring of `ring`
/// on m1.
fn reserved_over_one(bbox: Rect, over: Rect, ring: i64) -> Result<Vec<String>, Overflow> {
    let shapes = [Shape {
        layer: "m1",
        rect: over,
    }];
    let flat = [("m4", r(0, 0, bbox.x1 - bbox.x0, bbox.y1 - bbox.y0))];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "small",
        },
        bbox,
        transform: t(bbox.x0, bbox.y0, 0, false),
        shapes: &flat,
        pins: &[],
    }];
    over_reserved(&shapes, &placed, &[("m1", ring)], &[])
}

#[test]
fn a_box_past_64_bits_wide_is_narrower_than_twice_its_ring_by_its_height() {
    // As Python's ints took its width, 2^64 - 1 nm, its height 1 nm the
    // less, which twice the ring, 2 nm, isn't under.
    let wide = Rect {
        x0: i64::MIN,
        y0: 0,
        x1: i64::MAX,
        y1: 1,
    };
    let shapes = [Shape {
        layer: "m1",
        rect: r(0, 0, 10, 1),
    }];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "wide",
        },
        bbox: wide,
        transform: t(0, 0, 0, false),
        shapes: &[("m1", wide)],
        pins: &[],
    }];
    assert_eq!(
        over_reserved(&shapes, &placed, &[("m1", 1)], &[]),
        Ok(Vec::new())
    );
}

#[test]
fn a_negative_ring_grows_the_box_until_python_refused_it() {
    // Python's `Rect.grown(-ring)` refused a ring whose negation is past an
    // int of 64 bits, and a box that it grew past them.
    let edge = r(i64::MAX - 10, 0, i64::MAX, 10);
    let over = r(i64::MAX - 8, 2, i64::MAX - 2, 8);
    assert_eq!(reserved_over_one(edge, over, -5), Err(Overflow::Grown));
    assert_eq!(
        reserved_over_one(edge, over, i64::MIN),
        Err(Overflow::Negated)
    );
    // Within them, grown, the box holds the cell's m1 over its own fill.
    let inside = r(1000, 0, 1010, 10);
    assert_eq!(
        reserved_over_one(inside, r(1002, 2, 1008, 8), -5),
        Ok(vec![
            "m1 at (1.002, 0.002)-(1.008, 0.008) um is over X1 (small), whose own fill is on m1, which gives way to a parent's metal only on the metals that blocks route on: route over a block on those".to_string()
        ])
    );
}

#[test]
fn areas_join_in_clusters_under_the_space_however_they_are_ordered() {
    let areas = [
        r(0, 0, 10000, 10000),
        r(25000, 0, 30000, 10000),
        r(100000, 0, 110000, 10000),
        r(44000, 0, 50000, 10000),
        r(100000, 25000, 110000, 30000),
        r(200000, 200000, 201000, 201000),
    ];
    assert_eq!(
        bridges(&areas, 20000).unwrap(),
        [r(0, 0, 50000, 10000), r(100000, 0, 110000, 30000),]
    );
    let reversed: Vec<Rect> = areas.iter().rev().copied().collect();
    assert_eq!(
        bridges(&reversed, 20000).unwrap(),
        [r(100000, 0, 110000, 30000), r(0, 0, 50000, 10000),]
    );
}

#[test]
fn a_space_past_the_exact_bound_is_refused() {
    // Gaps of 67,117,698 and 11,586 nm at a space of 67,117,699 nm, past
    // 2^26 nm: the square is the space's less 1, so they'd join exactly,
    // where glibc's pow rounded their distance to the space and kept them
    // apart (commit 6873e8e68). And two 1 nm squares 5.96e18 nm apart, under
    // a space that glibc's pow and Apple's measured them on either side of
    // (the Apple-silicon Mac's run, 2026-11-27). Both are refused, as is
    // any space of 2^26 nm or more where two areas are compared, in words.
    let words = |space: i64| {
        format!(
            "the fill exclusion's space, {space} nm, is 2^26 nm or more, where a distance \
             compared with it exactly isn't proven the same as glibc's pow measured it, \
             which the fill exclusions drawn hold"
        )
    };
    let a = r(0, 0, 1, 1);
    let b = r(67_117_699, 11_587, 67_117_700, 11_588);
    assert_eq!(bridges(&[a, b], 67_117_699), Err(words(67_117_699)));
    assert_eq!(bridges(&[a, b], EXACT_SPACE), Err(words(EXACT_SPACE)));
    let far = r(
        1_320_541_755_834_754_972,
        -1_315_585_107_882_404_651,
        1_320_541_755_834_754_973,
        -1_315_585_107_882_404_650,
    );
    let space = 5_959_383_180_212_856_832;
    assert_eq!(bridges(&[a, far], space), Err(words(space)));
    // One area, or none, compares nothing, at any space.
    assert_eq!(bridges(&[a], i64::MAX), Ok(vec![]));
    assert_eq!(bridges(&[], i64::MAX), Ok(vec![]));
}

#[test]
fn under_the_bound_areas_join_as_glibcs_pow_joined_them() {
    // At the last space under 2^26 nm, a gap of the space less 1 nm joins
    // and one of the space doesn't, as x86 Linux's Python's `**` measured
    // them (the crate's MR held 3,000,000 cases about the bound so).
    let space = EXACT_SPACE - 1;
    let a = r(0, 0, 1, 1);
    let joining = r(space, 0, space + 1, 1);
    let apart = r(space + 1, 0, space + 2, 1);
    assert_eq!(
        bridges(&[a, joining], space),
        Ok(vec![r(0, 0, space + 1, 1)])
    );
    assert_eq!(bridges(&[a, apart], space), Ok(vec![]));
}

#[test]
fn areas_join_where_their_distance_is_under_the_space_exactly() {
    // 3-4-5 apart, corner to corner: at a space of 5 they don't join, at 6
    // they do; a space of 0 or less joins nothing, touching areas
    // included; and gaps near 2^64 nm, whose squares' sum is past 128
    // bits, join under no space that is compared.
    let a = r(0, 0, 1, 1);
    let b = r(4, 5, 5, 6);
    assert_eq!(bridges(&[a, b], 5), Ok(vec![]));
    assert_eq!(bridges(&[a, b], 6), Ok(vec![r(0, 0, 5, 6)]));
    let touching = r(1, 0, 2, 1);
    assert_eq!(bridges(&[a, touching], 0), Ok(vec![]));
    assert_eq!(bridges(&[a, touching], -1), Ok(vec![]));
    assert_eq!(bridges(&[a, touching], 1), Ok(vec![r(0, 0, 2, 1)]));
    let far = r(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1);
    let near = r(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX);
    assert_eq!(bridges(&[far, near], EXACT_SPACE - 1), Ok(vec![]));
}

#[test]
fn markers_nearer_than_the_space_are_found_once_each_a_box_named_first() {
    let flat = |path: &'static str, layer: &'static str, rect: Rect| Flat { path, layer, rect };
    let shapes = [
        flat("", "ndmy", r(0, 0, 10000, 10000)),
        flat("X1", "ndmy", r(25000, 0, 30000, 10000)),
        flat("X2", "ndmy", r(45000, 15000, 50000, 20000)),
        flat("", "ndmy", r(0, 30000, 3000, 31000)),
        flat("", "ndmy", r(0, 32000, 3000, 33000)),
        flat("", "ndmy", r(1000, 31000, 2000, 32000)),
        flat("", "m1", r(0, 0, 1, 1)),
        flat("X3", "ndmy", r(-50000, 0, -40000, 3000)),
        flat("X3", "ndmy", r(-50000, 7000, -40000, 10000)),
        flat("X3", "ndmy", r(-50000, 0, -49000, 10000)),
        flat("", "ndmy", r(0, 30000, 3000, 31000)),
        flat("X4", "ndmy", r(0, 0, 10000, 10000)),
        flat("X5", "ndmy", r(15000, -8000, 18000, -5000)),
        flat("X6", "ndmy", r(60000, 0, 61000, 1000)),
        flat("X6", "ndmy", r(60000, 0, 61000, 1000)),
        flat("X7", "ndmy", r(63000, 0, 64000, 1000)),
    ];
    let areas = [Area {
        statement: r#"exclude_fill("X1", "X2", why='merged')"#,
        rect: r(0, 0, 10000, 10000),
    }];
    let expected = [
        r#"the ndmy that exclude_fill("X1", "X2", why='merged') draws over its members' areas, at (0, 0)-(10, 10) um and ndmy at (25, 0)-(30, 10) um of X1 face each other 15 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (25, 0)-(30, 10) um of X1 and ndmy at (0, 0)-(10, 10) um of X4 face each other 15 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (0, 30)-(3, 31) um of the cell's own and ndmy at (0, 32)-(3, 33) um of the cell's own face each other 1 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (0, 32)-(3, 33) um of the cell's own and ndmy at (0, 30)-(3, 31) um of the cell's own face each other 1 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (-50, 0)-(-40, 3) um of X3 and ndmy at (-50, 7)-(-40, 10) um of X3 face each other 4 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (60, 0)-(61, 1) um of X6 and ndmy at (63, 0)-(64, 1) um of X7 face each other 2 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"the ndmy that exclude_fill("X1", "X2", why='merged') draws over its members' areas, at (0, 0)-(10, 10) um and ndmy at (15, -8)-(18, -5) um of X5 meet corner to corner 7.071 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (15, -8)-(18, -5) um of X5 and ndmy at (25, 0)-(30, 10) um of X1 meet corner to corner 8.602 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (25, 0)-(30, 10) um of X1 and ndmy at (45, 15)-(50, 20) um of X2 meet corner to corner 15.811 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (45, 15)-(50, 20) um of X2 and ndmy at (60, 0)-(61, 1) um of X6 meet corner to corner 17.205 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
        r#"ndmy at (45, 15)-(50, 20) um of X2 and ndmy at (63, 0)-(64, 1) um of X7 meet corner to corner 19.105 um apart, under ndmy's space, 20 um, which fill exclusions keep wherever they don't merge, a notch within one too"#,
    ];
    assert_eq!(crowded(&shapes, &areas, "ndmy", 20000, 20000), expected);
    assert!(crowded(&shapes, &areas, "", 20000, 20000).is_empty());
    assert!(crowded(&shapes, &areas, "ndmy", 0, 0).is_empty());
}

#[test]
fn an_area_reaching_past_a_blocks_strips_into_its_fill_is_found() {
    let areas = [
        Area {
            statement: r#"exclude_fill("X1", why='sensitive')"#,
            rect: r(6000, 7000, 16000, 17000),
        },
        Area {
            statement: r#"exclude_fill("X1", "R1", why='wide')"#,
            rect: r(2000, 7000, 16000, 17000),
        },
        Area {
            statement: r#"exclude_fill("X1", "R2", why='deep')"#,
            rect: r(-5000, 7000, 16000, 17000),
        },
        Area {
            statement: r#"exclude_fill("X2", why='whole')"#,
            rect: r(40000, 0, 45000, 5000),
        },
    ];
    let stated = [r(6000, 7000, 16000, 17000)];
    let placed = [
        Reaching {
            block: Block {
                name: "X1",
                cell: "inner",
            },
            bbox: r(1000, 2000, 21000, 22000),
            stated: &stated,
        },
        Reaching {
            block: Block {
                name: "X2",
                cell: "plain",
            },
            bbox: r(40000, 0, 49000, 9000),
            stated: &[],
        },
    ];
    let expected = [
        r#"exclude_fill("X1", "R1", why='wide')'s area, (2, 7)-(16, 17) um, reaches into X1 (inner) where its own fill may stand: beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, between them and its edge"#,
        r#"exclude_fill("X1", "R2", why='deep')'s area, (-5, 7)-(16, 17) um, reaches into X1 (inner) where its own fill may stand: beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, between them and its edge"#,
        r#"exclude_fill("X2", why='whole')'s area, (40, 0)-(45, 5) um, reaches into X2 (plain) where its own fill may stand: beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, between them and its edge"#,
    ];
    assert_eq!(
        reaching_fill(&areas, &placed, &[("m1", 4000), ("m2", 6000)]),
        expected
    );
}

// fill_exclusion_test.py's cases of the checks alone, ported with their
// figures: gf180mcuD's rings of its fill, the diffusion's 4 um, the poly's
// 29.7 um and the metals' 6 um, and NDMY's space, 20 um.

/// The rings of gf180mcuD's fill, by layer.
const RINGS: [(&str, i64); 7] = [
    ("diff", 4000),
    ("poly", 29700),
    ("m1", 6000),
    ("m2", 6000),
    ("m3", 6000),
    ("m4", 6000),
    ("m5", 6000),
];

const WHY: &str = r#"exclude_fill("C1", why='its parasitics would change')"#;

#[test]
fn a_notch_within_one_piece_under_the_space_is_found_and_at_it_isnt() {
    // The deck fixture's U (third_party/drc/gf180mcuD/deck_fixtures.py, "notch"): three
    // rectangles merged into one, its mouth 19.995 um, under DE.4's 20, which
    // the deck refuses; at 20 um, none.
    let um = 1000;
    for (mouth, refused) in [(19_995, true), (20_000, false)] {
        let u = [
            r(0, 0, 2 * um + mouth, um),
            r(0, um, um, 5 * um),
            r(um + mouth, um, 2 * um + mouth, 5 * um),
        ];
        let shapes: Vec<Flat<'_>> = u
            .iter()
            .map(|&rect| Flat {
                path: "X1",
                layer: "ndmy",
                rect,
            })
            .collect();
        let found = crowded(&shapes, &[], "ndmy", 20_000, 20_000);
        if refused {
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].contains("face each other 19.995 um apart"),
                "{found:?}"
            );
        } else {
            assert_eq!(found, Vec::<String>::new());
        }
    }
}

#[test]
fn a_lone_area_near_a_clusters_box_joins_it() {
    // Two areas 5 um apart, their box from 0 to 15 um, and a third 19 um
    // above the box but 20.6 um from each area, corner to corner: near the
    // box, it joins, and one box spans the three.
    let um = 1000;
    let areas = [
        r(0, 0, 5 * um, 5 * um),
        r(10 * um, 0, 15 * um, 5 * um),
        r(5 * um + 500, 24 * um, 9 * um + 500, 28 * um),
    ];
    assert_eq!(
        bridges(&areas, 20 * um),
        Ok(vec![r(0, 0, 15 * um, 28 * um)])
    );
}

#[test]
fn an_area_that_both_layers_cover_whole_or_in_pieces_is_covered() {
    // A capacitor's bottom plate and a stated area over it: uncovered, each
    // layer's problem; covered by each layer, none, and so by pieces that
    // together cover it.
    let top = ("capm", r(0, 0, 6000, 6000));
    let bottom = ("m4", r(-600, -600, 6600, 6600));
    let area = r(-1000, -1000, 7000, 7000);
    let areas = [Area {
        statement: WHY,
        rect: area,
    }];
    let plates = [bottom.1];
    let found = unexcluded(&[top, bottom], "ndmy", &["pmndmy"], &plates, &areas);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found.iter().all(|p| p.contains("doesn't cover")),
        "{found:?}"
    );
    let covering = [top, bottom, ("ndmy", area), ("pmndmy", area)];
    assert_eq!(
        unexcluded(&covering, "ndmy", &["pmndmy"], &plates, &areas),
        Vec::<String>::new()
    );
    let halves = [
        top,
        bottom,
        ("ndmy", r(-1000, -1000, 3000, 7000)),
        ("ndmy", r(3000, -1000, 7000, 7000)),
        ("pmndmy", area),
    ];
    assert_eq!(
        unexcluded(&halves, "ndmy", &["pmndmy"], &plates, &areas),
        Vec::<String>::new()
    );
}

#[test]
fn a_pdk_without_the_layers_holds_nothing() {
    let areas = [Area {
        statement: WHY,
        rect: r(0, 0, 50, 50),
    }];
    assert_eq!(
        unexcluded(&[("m1", r(0, 0, 100, 100))], "", &[], &[], &areas),
        Vec::<String>::new()
    );
}

#[test]
fn a_merged_areas_strip_is_held_to_the_least_ring() {
    // A parent's area that merges another's area, 1 um left of X1's box,
    // with X1's own, 20 um wide and 3 um tall, `depth` inside its left
    // edge: 3 um deep, within the least ring, 4 um, of the diffusion's fill;
    // 16 um deep, though only 3 um tall, where the block's fill may stand.
    let found = |depth: i64| {
        let stated = [r(10_000 + depth, 8000, 30_000 + depth, 11_000)];
        let placed = [Reaching {
            block: Block {
                name: "X1",
                cell: "stated",
            },
            bbox: r(10_000, 0, 50_000, 20_000),
            stated: &stated,
        }];
        let areas = [Area {
            statement: r#"exclude_fill("X0", "X1", why='its parasitics would change')"#,
            rect: r(9000, 8000, 30_000 + depth, 11_000),
        }];
        reaching_fill(&areas, &placed, &RINGS)
    };
    assert_eq!(found(3000), Vec::<String>::new());
    let deep = found(16_000);
    assert_eq!(deep.len(), 1, "{deep:?}");
    assert!(
        deep[0].contains("reaches into X1 (stated) where its own fill"),
        "{deep:?}"
    );
}

/// `over_reserved` of one block X1, `child` of fill_exclusion_test.py, 30
/// um square of m3 with an m1 pin at its left edge, placed at (10, 0) um,
/// and the parent's `shape` over it, no layer crossed.
fn over_child(shape: (&'static str, Rect)) -> Vec<String> {
    over_child_crossing(shape, &[])
}

/// [`over_child`], the parent's metal crossing the block's fill on
/// `crossed`.
fn over_child_crossing(shape: (&'static str, Rect), crossed: &[&str]) -> Vec<String> {
    let flat = [
        ("m3", r(0, 0, 30_000, 30_000)),
        ("m1", r(0, 14_000, 3000, 16_000)),
    ];
    let pins = [("m1", r(10_000, 14_000, 13_000, 16_000))];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "child",
        },
        bbox: r(10_000, 0, 40_000, 30_000),
        transform: t(10_000, 0, 0, false),
        shapes: &flat,
        pins: &pins,
    }];
    let shapes = [Shape {
        layer: shape.0,
        rect: shape.1,
    }];
    over_reserved(&shapes, &placed, &RINGS, crossed).expect("no overflow")
}

/// The metals that blocks route on, `m1` to `m5`, which a parent crosses a
/// block's fill on (proposals/done/fill_under_parents.md, step 2).
const METALS: [&str; 5] = ["m1", "m2", "m3", "m4", "m5"];

#[test]
fn a_parents_metal_crosses_a_blocks_fill_on_the_metals_alone() {
    // m2 over X1's fill beyond the ring, where the block's fill gives way:
    // taken; diffusion there, whose fill the extraction leaves out and no
    // parent routes on: found, as before. (Poly's ring, 29.7 um, leaves the
    // 30 um block no poly fill.)
    let m2 = ("m2", r(15_000, 10_000, 35_000, 11_000));
    assert_eq!(over_child_crossing(m2, &METALS), Vec::<String>::new());
    assert_eq!(
        over_child_crossing(("poly", m2.1), &METALS),
        Vec::<String>::new()
    );
    let found = over_child_crossing(("diff", m2.1), &METALS);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "diff at (15, 10)-(35, 11) um is over X1 (child), whose own fill is on diff, which \
             gives way to a parent's metal only on the metals that blocks route on"
        ),
        "{found:?}"
    );
}

#[test]
fn a_parents_metal_crosses_a_blocks_mim_capacitors_bottom_plate_metal_too() {
    // X1, 30 um square, draws a MIM capacitor, its top plate on capm over
    // its bottom plate on m3, 8 um square, and its pin of the plate on m3.
    // m3 is crossed, as m1 to m5 are: a parent's m3 beside the plate within
    // X1, beyond the ring, is taken, as a join of bottom plates past a PDK's
    // cap is the `shared_plates` check's, which measures the merged plates.
    let flat = [
        ("capm", r(8_000, 8_000, 14_000, 14_000)),
        ("m3", r(7_000, 7_000, 15_000, 15_000)),
    ];
    let pins = [("m3", r(17_000, 7_000, 19_000, 9_000))];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "cap",
        },
        bbox: r(10_000, 0, 40_000, 30_000),
        transform: t(10_000, 0, 0, false),
        shapes: &flat,
        pins: &pins,
    }];
    let shapes = [Shape {
        layer: "m3",
        rect: r(27_000, 18_000, 33_000, 20_000),
    }];
    assert_eq!(
        over_reserved(&shapes, &placed, &RINGS, &METALS),
        Ok(Vec::new())
    );
}

#[test]
fn two_blocks_that_overlap_are_found_though_a_parent_crosses_their_fill() {
    let flat = [("m3", r(0, 0, 30_000, 30_000))];
    let block = |name| Block {
        name,
        cell: "child",
    };
    let placed = [
        Reserving {
            block: block("X1"),
            bbox: r(0, 0, 30_000, 30_000),
            transform: t(0, 0, 0, false),
            shapes: &flat,
            pins: &[],
        },
        Reserving {
            block: block("X2"),
            bbox: r(20_000, 0, 50_000, 30_000),
            transform: t(20_000, 0, 0, false),
            shapes: &flat,
            pins: &[],
        },
    ];
    assert_eq!(
        over_reserved(&[], &placed, &RINGS, &METALS),
        Ok(vec![
            "X1 (child) and X2 (child) overlap, each with its own fill".to_string()
        ])
    );
}

#[test]
fn a_shape_where_the_blocks_fill_isnt_is_taken() {
    // Over a filled layer, beyond the ring: found.
    let found = over_child(("m2", r(15_000, 10_000, 35_000, 11_000)));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .starts_with("m2 at (15, 10)-(35, 11) um is over X1 (child), whose own fill is on m2"),
        "{found:?}"
    );
    // Within its fill's ring, 6 um on the metals; over its own shapes and
    // pins; beside it; and on a layer that the PDK doesn't fill.
    for shape in [
        ("m2", r(10_000, 10_000, 15_900, 11_000)),
        ("m3", r(15_000, 10_000, 35_000, 11_000)),
        ("m1", r(10_000, 14_000, 13_000, 16_000)),
        ("m2", r(0, 10_000, 10_000, 11_000)),
        ("via1", r(15_000, 10_000, 16_000, 11_000)),
    ] {
        assert_eq!(over_child(shape), Vec::<String>::new(), "{shape:?}");
    }
}

#[test]
fn a_statement_draws_over_each_cluster_of_its_areas_and_its_box_keeps_the_space() {
    // Sol's case: three blocks' areas, each 5 um square under its own NDMY,
    // at x = 0 to 5, 10 to 15 and 75 to 80 um on one baseline, and another
    // block's NDMY in no statement, X4, 5 um above them.
    let um = 1000;
    let space = 20 * um;
    let areas = [
        r(0, 0, 5 * um, 5 * um),
        r(10 * um, 0, 15 * um, 5 * um),
        r(75 * um, 0, 80 * um, 5 * um),
    ];
    let statement = r#"exclude_fill("X1", "X2", "X3", why='its parasitics would change')"#;
    let drawn = |other: Rect, boxes: &[Rect]| -> Vec<Flat<'static>> {
        let mut found: Vec<Flat<'static>> = ["X1", "X2", "X3"]
            .iter()
            .zip(areas)
            .map(|(&path, rect)| Flat {
                path,
                layer: "ndmy",
                rect,
            })
            .collect();
        found.push(Flat {
            path: "X4",
            layer: "ndmy",
            rect: other,
        });
        found.extend(boxes.iter().map(|&rect| Flat {
            path: "",
            layer: "ndmy",
            rect,
        }));
        found
    };
    let stated = |boxes: &[Rect]| -> Vec<Area<'static>> {
        boxes.iter().map(|&rect| Area { statement, rect }).collect()
    };
    // Over the first two, 5 um apart, not the third, 60 um on.
    let bridged = bridges(&areas, space).expect("under the bound");
    assert_eq!(bridged, [r(0, 0, 15 * um, 5 * um)]);
    let far = r(40 * um, 10 * um, 45 * um, 15 * um);
    assert_eq!(
        crowded(
            &drawn(far, &bridged),
            &stated(&bridged),
            "ndmy",
            space,
            space
        ),
        Vec::<String>::new()
    );
    // One box over all three, as a statement drew it, stands 5 um under X4's
    // NDMY, which clears every block's own: the check finds it.
    let whole = [r(0, 0, 80 * um, 5 * um)];
    let found = crowded(&drawn(far, &whole), &stated(&whole), "ndmy", space, space);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(&format!(
        "the ndmy that {statement} draws over its members'"
    )));
    assert!(
        found[0].contains("ndmy at (40, 10)-(45, 15) um of X4"),
        "{found:?}"
    );
    assert!(found[0].contains("face each other 5 um apart"), "{found:?}");
    // X4 5 um right of the first two's box and 5 um above it, under the
    // space from the box: the check names the statement, each edge pair
    // under the space corner to corner, at 7.071 um the nearest.
    let near = r(20 * um, 10 * um, 25 * um, 15 * um);
    let found = crowded(
        &drawn(near, &bridged),
        &stated(&bridged),
        "ndmy",
        space,
        space,
    );
    assert!(!found.is_empty());
    for problem in &found {
        assert!(problem.contains(&format!(
            "the ndmy that {statement} draws over its members'"
        )));
        assert!(
            problem.contains("ndmy at (20, 10)-(25, 15) um of X4"),
            "{problem}"
        );
    }
    assert!(
        found[0].contains("meet corner to corner 7.071 um apart"),
        "{found:?}"
    );
    // Two clusters, the middle areas 19 um apart, under the space, which so
    // join them: one box over all four.
    let apart = [
        r(0, 0, 5 * um, 30 * um),
        r(10 * um, 0, 15 * um, 5 * um),
        r(34 * um, 0, 39 * um, 5 * um),
        r(44 * um, 0, 49 * um, 30 * um),
    ];
    assert_eq!(bridges(&apart, space), Ok(vec![r(0, 0, 49 * um, 30 * um)]));
}

#[test]
fn a_bottom_plates_own_diffusion_exclusion_needs_no_statement_and_the_other_does() {
    // fill_exclusion_test.py's case: with no statement, the bottom plate may
    // carry the diffusion fill's exclusion, NDMY, at its rectangle; PMNDMY
    // there too is refused, once.
    let top = ("capm", r(0, 0, 6000, 6000));
    let bottom = ("m4", r(-600, -600, 6600, 6600));
    let plates = [bottom.1];
    assert_eq!(
        unexcluded(
            &[top, bottom, ("ndmy", bottom.1)],
            "ndmy",
            &["pmndmy"],
            &plates,
            &[]
        ),
        Vec::<String>::new()
    );
    let found = unexcluded(
        &[top, bottom, ("ndmy", bottom.1), ("pmndmy", bottom.1)],
        "ndmy",
        &["pmndmy"],
        &plates,
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("pmndmy at (-0.6, -0.6)-(6.6, 6.6) um"),
        "{found:?}"
    );
}

#[test]
fn two_blocks_each_with_its_fill_that_overlap_are_found() {
    // fill_exclusion_test.py's `test_overlapping_blocks`: X1 and X2, each
    // `child`, a block 30 um square of m3 with an m1 pin at its left edge,
    // the second 29 um right of the first, so that they overlap.
    let flat = [
        ("m3", r(0, 0, 30_000, 30_000)),
        ("m1", r(0, 14_000, 3000, 16_000)),
    ];
    let child = |name: &'static str, x: i64, pins: &'static [(&'static str, Rect)]| Reserving {
        block: Block {
            name,
            cell: "child",
        },
        bbox: r(x, 0, x + 30_000, 30_000),
        transform: t(x, 0, 0, false),
        shapes: &flat,
        pins,
    };
    const PINS_1: [(&str, Rect); 1] = [(
        "m1",
        Rect {
            x0: 0,
            y0: 14_000,
            x1: 3000,
            y1: 16_000,
        },
    )];
    const PINS_2: [(&str, Rect); 1] = [(
        "m1",
        Rect {
            x0: 29_000,
            y0: 14_000,
            x1: 32_000,
            y1: 16_000,
        },
    )];
    let placed = [child("X1", 0, &PINS_1), child("X2", 29_000, &PINS_2)];
    assert_eq!(
        over_reserved(&[], &placed, &RINGS, &[]),
        Ok(vec![
            "X1 (child) and X2 (child) overlap, each with its own fill".to_owned()
        ])
    );
}

#[test]
fn oversized_passes_at_the_limit_and_refuses_one_square_nanometre_more() {
    let flat = |path: &'static str, layer: &'static str, rect: Rect| Flat { path, layer, rect };
    let limit = 100_000_000; // 100 um^2
    // Exactly 100 um^2 passes; 1 nm^2 more fails; other layers and empty layer ignored.
    let exact = [
        flat("", "ndmy", r(0, 0, 10_000, 10_000)),
        flat("", "pmndmy", r(0, 0, 50_000, 50_000)),
    ];
    assert_eq!(
        oversized(&exact, &[], "ndmy", "DE.3", limit),
        Vec::<String>::new()
    );
    assert_eq!(
        oversized(&exact, &[], "", "DE.3", limit),
        Vec::<String>::new()
    );
    let over = [
        flat("", "ndmy", r(0, 0, 10_000, 10_000)),
        flat("", "ndmy", r(10_000, 0, 10_001, 1)),
    ];
    assert_eq!(
        oversized(&over, &[], "ndmy", "DE.3", limit),
        vec![
            "ndmy at (0, 0)-(10.001, 10) um, one merged fill exclusion, is 100.000001 um^2, \
             past the 100 um^2 that DE.3 allows; holds shapes of the cell's own"
                .to_string()
        ]
    );
}

#[test]
fn oversized_merges_edge_overlap_and_corner_and_ignores_holes() {
    let flat = |path: &'static str, rect: Rect| Flat {
        path,
        layer: "ndmy",
        rect,
    };
    let limit = 100_000_000; // 100 um^2
    // Edge-sharing: two 10 x 6 um rectangles = 120 um^2 > 100 um^2.
    let edge = [
        flat("X1", r(0, 0, 10_000, 6_000)),
        flat("X2", r(0, 6_000, 10_000, 12_000)),
    ];
    assert_eq!(
        oversized(&edge, &[], "ndmy", "DE.3", limit),
        vec![
            "ndmy at (0, 0)-(10, 12) um, one merged fill exclusion, is 120 um^2, past the \
             100 um^2 that DE.3 allows; holds shapes of X1 and X2"
                .to_string()
        ]
    );
    // Overlapping: two 10 x 6 um rectangles overlapping by 2 um -> union 100 um^2 (passes).
    let overlap_ok = [
        flat("X1", r(0, 0, 10_000, 6_000)),
        flat("X2", r(0, 4_000, 10_000, 10_000)),
    ];
    assert_eq!(
        oversized(&overlap_ok, &[], "ndmy", "DE.3", limit),
        Vec::<String>::new()
    );
    // Corner-touching: two 10 x 6 um rectangles meeting at (10, 6) -> one 120 um^2 piece
    // (as GF180MCU's pinned DE.3 merges corner-touching NDMY polygons).
    let corner = [
        flat("X1", r(0, 0, 10_000, 6_000)),
        flat("X2", r(10_000, 6_000, 20_000, 12_000)),
    ];
    assert_eq!(
        oversized(&corner, &[], "ndmy", "DE.3", limit),
        vec![
            "ndmy at (0, 0)-(20, 12) um, one merged fill exclusion, is 120 um^2, past the \
             100 um^2 that DE.3 allows; holds shapes of X1 and X2"
                .to_string()
        ]
    );
    // 1 nm apart at the corner: two 60 um^2 pieces, both within limit.
    let corner_apart = [
        flat("X1", r(0, 0, 10_000, 6_000)),
        flat("X2", r(10_001, 6_000, 20_001, 12_000)),
    ];
    assert_eq!(
        oversized(&corner_apart, &[], "ndmy", "DE.3", limit),
        Vec::<String>::new()
    );
    // Piece with a hole: 11 x 11 um outer (121 um^2) minus 5 x 5 um hole (25 um^2) = 96 um^2.
    let frame = [
        flat("", r(0, 0, 11_000, 3_000)),
        flat("", r(0, 8_000, 11_000, 11_000)),
        flat("", r(0, 3_000, 3_000, 8_000)),
        flat("", r(8_000, 3_000, 11_000, 8_000)),
    ];
    assert_eq!(
        oversized(&frame, &[], "ndmy", "DE.3", limit),
        Vec::<String>::new()
    );
    // Same hole with 95 um^2 limit: refused at 96 um^2 (not 121 um^2).
    assert_eq!(
        oversized(&frame, &[], "ndmy", "DE.3", 95_000_000),
        vec![
            "ndmy at (0, 0)-(11, 11) um, one merged fill exclusion, is 96 um^2, past the \
             95 um^2 that DE.3 allows; holds shapes of the cell's own"
                .to_string()
        ]
    );
}

#[test]
fn oversized_names_statements_own_shapes_and_placed_paths() {
    let flat = |path: &'static str, rect: Rect| Flat {
        path,
        layer: "ndmy",
        rect,
    };
    let limit = 100_000_000; // 100 um^2
    // Statement box covering a capacitor's own NDMY inside it: names only the statement.
    let stmt_only_box = r(0, 0, 12_000, 10_000);
    let stmt_only = [
        flat("", r(1_000, 1_000, 5_000, 5_000)),
        flat("", stmt_only_box),
    ];
    let area = Area {
        statement: r#"exclude_fill("C1", why='matched')"#,
        rect: stmt_only_box,
    };
    assert_eq!(
        oversized(&stmt_only, &[area], "ndmy", "DE.3", limit),
        vec![
            r#"ndmy at (0, 0)-(12, 10) um, one merged fill exclusion, is 120 um^2, past the 100 um^2 that DE.3 allows; holds shapes of exclude_fill("C1", why='matched')"#
                .to_string()
        ]
    );
    // Unstated own NDMY extending beyond a statement's box: names both statement and the cell's own.
    let extended = [
        flat("", r(0, 0, 8_000, 10_000)),
        flat("", r(8_000, 0, 12_000, 10_000)),
    ];
    let small_area = Area {
        statement: r#"exclude_fill("R1", why='matched')"#,
        rect: r(0, 0, 8_000, 10_000),
    };
    assert_eq!(
        oversized(&extended, &[small_area], "ndmy", "DE.3", limit),
        vec![
            r#"ndmy at (0, 0)-(12, 10) um, one merged fill exclusion, is 120 um^2, past the 100 um^2 that DE.3 allows; holds shapes of exclude_fill("R1", why='matched') and the cell's own"#
                .to_string()
        ]
    );
    // A statement's bridge box joining two placed cells, one nested inside another,
    // plus an unrelated small statement whose box is in another piece.
    let bridge = r(0, 0, 15_000, 10_000);
    let other_box = r(50_000, 0, 55_000, 5_000);
    let bridged = [
        flat("", bridge),
        flat("", other_box),
        flat("X1", r(0, 0, 6_000, 10_000)),
        flat("X2/inner", r(9_000, 0, 15_000, 10_000)),
        flat("X2/inner", r(10_000, 2_000, 14_000, 8_000)),
    ];
    let areas = [
        Area {
            statement: r#"exclude_fill("X1", "X2", why='merged')"#,
            rect: bridge,
        },
        Area {
            statement: r#"exclude_fill("R2", why='small')"#,
            rect: other_box,
        },
    ];
    assert_eq!(
        oversized(&bridged, &areas, "ndmy", "DE.3", limit),
        vec![
            r#"ndmy at (0, 0)-(15, 10) um, one merged fill exclusion, is 150 um^2, past the 100 um^2 that DE.3 allows; holds shapes of exclude_fill("X1", "X2", why='merged'), X1 and X2/inner"#
                .to_string()
        ]
    );
    // An area past 128 bits passes any limit.
    let huge = [flat("", r(i64::MIN, i64::MIN, i64::MAX, i64::MAX))];
    assert_eq!(
        oversized(&huge, &[], "ndmy", "DE.3", i64::MAX),
        vec![format!(
            "ndmy at {}, one merged fill exclusion, is an area past 128 bits of nm^2, past \
             the {} that DE.3 allows; holds shapes of the cell's own",
            huge[0].rect,
            shared_plates::um2(Some(i128::from(i64::MAX)))
        )]
    );
}

#[test]
fn overlapping_refuses_statements_meeting_each_other_or_an_unnamed_block() {
    let a_words = r#"exclude_fill("r0", "r2", why='outer')"#;
    let b_words = r#"exclude_fill("r1", why='inner')"#;
    let none: [String; 0] = [];
    let named_x1 = ["X1".to_string()];

    // Overlap between two statements names both.
    let found = overlapping(
        &[
            DrawnArea {
                statement: 0,
                words: a_words,
                members: &none,
                rect: r(0, 0, 10_000, 30_000),
            },
            DrawnArea {
                statement: 1,
                words: b_words,
                members: &none,
                rect: r(0, 10_000, 10_000, 20_000),
            },
        ],
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(a_words) && found[0].contains("overlaps") && found[0].contains(b_words),
        "{found:?}"
    );

    // Edge-touching and corner-touching statements are refused too.
    for second in [
        r(0, 30_000, 10_000, 40_000),
        r(10_000, 30_000, 20_000, 40_000),
    ] {
        let found = overlapping(
            &[
                DrawnArea {
                    statement: 0,
                    words: a_words,
                    members: &none,
                    rect: r(0, 0, 10_000, 30_000),
                },
                DrawnArea {
                    statement: 1,
                    words: b_words,
                    members: &none,
                    rect: second,
                },
            ],
            &[],
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains(a_words)
                && found[0].contains("touches")
                && found[0].contains(b_words),
            "{found:?}"
        );
    }

    // Disjoint statements and two bridges of the same statement pass.
    assert_eq!(
        overlapping(
            &[
                DrawnArea {
                    statement: 0,
                    words: a_words,
                    members: &none,
                    rect: r(0, 0, 10_000, 10_000),
                },
                DrawnArea {
                    statement: 0,
                    words: a_words,
                    members: &none,
                    rect: r(0, 10_000, 10_000, 20_000),
                },
                DrawnArea {
                    statement: 1,
                    words: b_words,
                    members: &none,
                    rect: r(0, 40_000, 10_000, 50_000),
                },
            ],
            &[],
        ),
        Vec::<String>::new()
    );

    // Statement overlapping or touching an unnamed placed block's stated
    // exclusion is refused naming both; naming the block allows it.
    let placed = [StatedExclusion {
        owner: "X1",
        path: "X1",
        cell: "cdac",
        rect: r(0, 12_000, 10_000, 18_000),
    }];
    let refused = overlapping(
        &[DrawnArea {
            statement: 0,
            words: a_words,
            members: &none,
            rect: r(0, 0, 10_000, 30_000),
        }],
        &placed,
    );
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains(a_words)
            && refused[0].contains("X1 (cdac)")
            && refused[0].contains("overlaps"),
        "{refused:?}"
    );
    let edge_touch = overlapping(
        &[DrawnArea {
            statement: 0,
            words: a_words,
            members: &none,
            rect: r(0, 0, 10_000, 12_000),
        }],
        &placed,
    );
    assert_eq!(edge_touch.len(), 1, "{edge_touch:?}");
    assert!(edge_touch[0].contains("touches"), "{edge_touch:?}");
    assert_eq!(
        overlapping(
            &[DrawnArea {
                statement: 0,
                words: a_words,
                members: &named_x1,
                rect: r(0, 0, 10_000, 30_000),
            }],
            &placed,
        ),
        Vec::<String>::new()
    );

    // Nested/flattened subcell inside a placed block reports its full composed
    // path while still naming the top-level instance to merge, and naming that
    // top-level instance allows it.
    let nested = [
        StatedExclusion {
            owner: "X1",
            path: "X1/held/single",
            cell: "mim",
            rect: r(0, 12_000, 10_000, 18_000),
        },
        StatedExclusion {
            owner: "X1",
            path: "X1/held/single",
            cell: "mim",
            rect: r(0, 18_000, 10_000, 22_000),
        },
    ];
    let nested_refused = overlapping(
        &[DrawnArea {
            statement: 0,
            words: a_words,
            members: &none,
            rect: r(0, 0, 10_000, 30_000),
        }],
        &nested,
    );
    assert_eq!(nested_refused.len(), 1, "{nested_refused:?}");
    assert!(
        nested_refused[0].contains("X1/held/single (mim)")
            && nested_refused[0].contains("name X1 in the statement"),
        "{nested_refused:?}"
    );
    assert_eq!(
        overlapping(
            &[DrawnArea {
                statement: 0,
                words: a_words,
                members: &named_x1,
                rect: r(0, 0, 10_000, 30_000),
            }],
            &nested,
        ),
        Vec::<String>::new()
    );

    // A subcell placed directly or already flattened into the cell's own shapes
    // has no block instance to name in `exclude_fill` and reports its full
    // composed scope path.
    let subcell = [StatedExclusion {
        owner: "",
        path: "held/single",
        cell: "",
        rect: r(0, 12_000, 10_000, 18_000),
    }];
    let subcell_refused = overlapping(
        &[DrawnArea {
            statement: 0,
            words: a_words,
            members: &none,
            rect: r(0, 0, 10_000, 30_000),
        }],
        &subcell,
    );
    assert_eq!(subcell_refused.len(), 1, "{subcell_refused:?}");
    assert!(
        subcell_refused[0].contains(a_words)
            && subcell_refused[0].contains("held/single's stated exclusion")
            && !subcell_refused[0].contains("name  in"),
        "{subcell_refused:?}"
    );
}
