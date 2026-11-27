//! fill_exclusion.py's checks' words, each the old Python's on the same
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
/// bottom plate, as `bottom_plates` found it, the NDMY that it drew over the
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
    let shape = |layer: &'static str, rect: Rect, relaxed_strip: bool| Shape {
        layer,
        rect,
        relaxed_strip,
    };
    let shapes = vec![
        shape("m1", r(40000, 11000, 44000, 15000), false),
        shape("m1", r(39000, 11000, 44000, 15000), false),
        shape("m1", r(31000, 1500, 33000, 2500), false),
        shape("m1", r(46500, 17500, 47500, 18500), false),
        shape("m2", r(35000, 10000, 36000, 11000), false),
        shape("m3", r(35000, 10000, 36000, 11000), false),
        shape("m1", r(38000, 10000, 38100, 10100), true),
        shape("m1", r(60500, 500, 61000, 1000), false),
        shape("m1", r(83000, 3000, 85000, 7000), false),
        shape("m1", r(83000, 3000, 85000, 8000), false),
    ];
    let block = |name: &'static str, cell: &'static str, opened: &'static [&'static str]| Block {
        name,
        cell,
        opened,
    };
    let placed = vec![
        (
            block("XA", "a", &["m2"]),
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
            block("XB", "b", &["m1", "m2", "m3"]),
            r(45000, 15000, 51000, 21000),
            t(45000, 15000, 0, false),
            vec![("m3", r(0, 0, 6000, 6000))],
            vec![],
        ),
        (
            block("XC", "c", &[]),
            r(60000, 0, 63000, 3000),
            t(60000, 0, 0, false),
            vec![("m1", r(0, 0, 3000, 3000))],
            vec![],
        ),
        (
            block("XD", "d", &[]),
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
        r#"m1 at (39, 11)-(44, 15) um is over XA (a), whose own fill is on m1: route over a block on a layer that it leaves open (Layout.leave_open)"#,
        r#"m3 at (35, 10)-(36, 11) um is over XA (a), whose own fill is on m3: route over a block on a layer that it leaves open (Layout.leave_open)"#,
        r#"m1 at (83, 3)-(85, 8) um is over XD (d), whose own fill is on m1: route over a block on a layer that it leaves open (Layout.leave_open)"#,
        r#"XA (a) and XB (b) overlap, each with its own fill"#,
    ];
    assert_eq!(
        over_reserved(&shapes, &reserving, &edges),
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
        relaxed_strip: false,
    }];
    let flat = [("m4", r(0, 0, bbox.x1 - bbox.x0, bbox.y1 - bbox.y0))];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "small",
            opened: &[],
        },
        bbox,
        transform: t(bbox.x0, bbox.y0, 0, false),
        shapes: &flat,
        pins: &[],
    }];
    over_reserved(&shapes, &placed, &[("m1", ring)])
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
        relaxed_strip: false,
    }];
    let placed = [Reserving {
        block: Block {
            name: "X1",
            cell: "wide",
            opened: &[],
        },
        bbox: wide,
        transform: t(0, 0, 0, false),
        shapes: &[("m1", wide)],
        pins: &[],
    }];
    assert_eq!(
        over_reserved(&shapes, &placed, &[("m1", 1)]),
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
            "m1 at (1.002, 0.002)-(1.008, 0.008) um is over X1 (small), whose own fill is on m1: route over a block on a layer that it leaves open (Layout.leave_open)".to_string()
        ])
    );
}

#[test]
fn each_layer_left_open_over_a_block_that_fills_it_is_found_by_its_name() {
    let (_, placed) = reserving_cell();
    let blocks: Vec<Block<'_>> = placed.iter().map(|(block, ..)| *block).collect();
    let expected = [
        r#"it leaves m3 open, but XA (a) has its own fill on m3, which what places this cell could route over: leave it open in XA too (Layout.leave_open), or not here"#,
        r#"it leaves m3 open, but XC (c) has its own fill on m3, which what places this cell could route over: leave it open in XC too (Layout.leave_open), or not here"#,
        r#"it leaves m3 open, but XD (d) has its own fill on m3, which what places this cell could route over: leave it open in XD too (Layout.leave_open), or not here"#,
        r#"it leaves m4 open, but XA (a) has its own fill on m4, which what places this cell could route over: leave it open in XA too (Layout.leave_open), or not here"#,
        r#"it leaves m4 open, but XB (b) has its own fill on m4, which what places this cell could route over: leave it open in XB too (Layout.leave_open), or not here"#,
        r#"it leaves m4 open, but XC (c) has its own fill on m4, which what places this cell could route over: leave it open in XC too (Layout.leave_open), or not here"#,
        r#"it leaves m4 open, but XD (d) has its own fill on m4, which what places this cell could route over: leave it open in XD too (Layout.leave_open), or not here"#,
    ];
    assert_eq!(
        open_over_blocks(&["m4", "m3", "m4"], &blocks, &["m1", "m2", "m3", "m4"]),
        expected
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
    // apart (!1405's review). And two 1 nm squares 5.96e18 nm apart, under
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
            statement: r#"exclude_fill("X2", why='open')"#,
            rect: r(40000, 0, 45000, 5000),
        },
    ];
    let stated = [r(6000, 7000, 16000, 17000)];
    let placed = [
        Reaching {
            block: Block {
                name: "X1",
                cell: "inner",
                opened: &["m2"],
            },
            bbox: r(1000, 2000, 21000, 22000),
            stated: &stated,
        },
        Reaching {
            block: Block {
                name: "X2",
                cell: "open",
                opened: &["m1", "m2"],
            },
            bbox: r(40000, 0, 49000, 9000),
            stated: &[],
        },
    ];
    let expected = [
        r#"exclude_fill("X1", "R1", why='wide')'s area, (2, 7)-(16, 17) um, reaches into X1 (inner) where its own fill may stand: beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, between them and its edge"#,
        r#"exclude_fill("X1", "R2", why='deep')'s area, (-5, 7)-(16, 17) um, reaches into X1 (inner) where its own fill may stand: beyond the areas that it states and the strips, no wider than its fill's ring, 4 um, between them and its edge"#,
    ];
    assert_eq!(
        reaching_fill(&areas, &placed, &[("m1", 4000), ("m2", 6000)]),
        expected
    );
}
