// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of mirrored.rs: the regions of rectangles, their parts, growing
// and shrinking them, the rings, the rectangles of a rectilinear polygon,
// and the refusal of one that isn't; the images of a polygon's key; and of a
// layout of several frames, a strip's parts, their regions, its images about
// its own lines, its runs' frames, its refusals and its hidden rings.
// fill_generators_test.rs and fill_pattern_test.rs hold the mirrored fill
// on the PDKs' own generators.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// The area that `region` covers.
fn area(region: &Region) -> i64 {
    region
        .rects
        .iter()
        .map(|r| (r.x1 - r.x0) * (r.y1 - r.y0))
        .sum()
}

/// Whether `region` covers the point (x, y), its lower-left corner rule.
fn covers(region: &Region, x: i64, y: i64) -> bool {
    region
        .rects
        .iter()
        .any(|r| r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1)
}

#[test]
fn a_region_is_its_rectangles_union_as_disjoint_rectangles() {
    let region = Region::of(vec![rect(0, 0, 10, 10), rect(5, 5, 15, 15)]);
    assert_eq!(area(&region), 100 + 100 - 25);
    for (i, a) in region.rects.iter().enumerate() {
        for b in &region.rects[i + 1..] {
            assert!(
                a.x1 <= b.x0 || b.x1 <= a.x0 || a.y1 <= b.y0 || b.y1 <= a.y0,
                "{a:?} {b:?}"
            );
        }
    }
    let less = region.minus(&Region::of(vec![rect(0, 0, 15, 5)]));
    assert_eq!(area(&less), 175 - 50);
    assert!(!covers(&less, 1, 1) && covers(&less, 1, 6));
}

#[test]
fn a_region_grows_and_shrinks_with_square_corners() {
    let square = Region::of(vec![rect(0, 0, 10, 10)]);
    assert_eq!(square.grown(2).unwrap().rects, [rect(-2, -2, 12, 12)]);
    assert_eq!(square.shrunk(2).unwrap().rects, [rect(2, 2, 8, 8)]);
    // An L: its inner corner stays square as it grows, and its arms
    // shrink each to what stands 2 inside it.
    let ell = Region::of(vec![rect(0, 0, 20, 10), rect(0, 10, 10, 20)]);
    let grown = ell.grown(2).unwrap();
    assert_eq!(area(&grown), 24 * 14 + 14 * 10);
    assert!(covers(&grown, 11, 11) && !covers(&grown, 12, 12));
    let shrunk = ell.shrunk(2).unwrap();
    assert_eq!(area(&shrunk), 16 * 6 + 6 * 10);
    assert!(!covers(&shrunk, 9, 9) && covers(&shrunk, 7, 9));
    // Shrunk past its width: nothing.
    assert!(square.shrunk(5).unwrap().rects.is_empty());
}

#[test]
fn a_ring_stands_outside_and_inside_the_boundary() {
    let square = Region::of(vec![rect(0, 0, 10, 10)]);
    let boundary = FillBoundary {
        outside_nm: 3,
        inside_nm: 2,
        ..Default::default()
    };
    let found = ring(&square, &boundary).unwrap();
    assert_eq!(area(&found), 16 * 16 - 6 * 6);
    assert!(covers(&found, -3, -3) && covers(&found, 1, 1) && !covers(&found, 5, 5));
}

#[test]
fn a_regions_parts_join_along_an_edge_not_at_a_corner() {
    let region = Region::of(vec![
        rect(0, 0, 10, 10),
        rect(10, 0, 20, 5),
        rect(20, 5, 30, 15),
        rect(100, 0, 110, 10),
    ]);
    let mut parts: Vec<i64> = region.parts().iter().map(area).collect();
    parts.sort_unstable();
    assert_eq!(parts, [100, 100, 150]);
    assert_eq!(region.top_right(), (110, 15));
}

#[test]
fn a_rectilinear_polygon_is_its_rectangles() {
    let ell: &[(i64, i64)] = &[(0, 0), (20, 0), (20, 10), (10, 10), (10, 20), (0, 20)];
    let found = Region::of(rectangles_of(&[ell], "c", (21, 0)).unwrap());
    assert_eq!(area(&found), 300);
    assert!(covers(&found, 15, 5) && !covers(&found, 15, 15));
    let slanted: &[(i64, i64)] = &[(0, 0), (10, 0), (0, 10)];
    assert_eq!(
        rectangles_of(&[slanted], "c", (21, 0)),
        Err(FillError(
            "c's mirrored fill: a shape on 21/0, a boundary that a fill rule measures, isn't \
             rectilinear, which the fill doesn't read: [(0, 0), (10, 0), (0, 10)]"
                .to_string()
        ))
    );
}

#[test]
fn a_key_is_mirrored_across_the_axis_and_the_middle_row() {
    let key: Key = (34, 4, vec![(10, 0), (20, 0), (20, 5), (10, 5)]);
    assert_eq!(
        image(&key, 100, true, false),
        (34, 4, vec![(-20, 0), (-10, 0), (-10, 5), (-20, 5)])
    );
    assert_eq!(
        image(&key, 100, false, true),
        (34, 4, vec![(10, 95), (20, 95), (20, 100), (10, 100)])
    );
    assert_eq!(
        rect(10, 0, 20, 5).flipped(100, true, true),
        rect(-20, 95, -10, 100)
    );
    assert_eq!(
        gap(&FillLayer {
            space_nm: 5,
            ..Default::default()
        }),
        Ok(3)
    );
}

/// The region that `a` covers and `b` doesn't, as the covering before the
/// sweep made it, each cell of the grid tested against every rectangle: the
/// reference that the sweep is held to.
fn reference(a: &[Rect], b: &[Rect]) -> Vec<Rect> {
    let mut xs: Vec<i64> = a.iter().chain(b).flat_map(|r| [r.x0, r.x1]).collect();
    let mut ys: Vec<i64> = a.iter().chain(b).flat_map(|r| [r.y0, r.y1]).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    let covers = |set: &[Rect], x: i64, y: i64| {
        set.iter()
            .any(|r| r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1)
    };
    let mut rects = Vec::new();
    for row in ys.windows(2) {
        let mut start: Option<i64> = None;
        for (k, column) in xs.windows(2).enumerate() {
            let inside = covers(a, column[0], row[0]) && !covers(b, column[0], row[0]);
            match (inside, start) {
                (true, None) => start = Some(column[0]),
                (false, Some(x0)) => {
                    rects.push(rect(x0, row[0], column[0], row[1]));
                    start = None;
                }
                _ => {}
            }
            if k == xs.len() - 2
                && let Some(x0) = start
            {
                rects.push(rect(x0, row[0], column[1], row[1]));
            }
        }
    }
    rects
}

/// A generator of rectangles, of a seed, some empty or inverted.
fn shuffled(seed: u64, count: usize, span: i64) -> Vec<Rect> {
    let mut state = seed;
    let mut next = move |limit: i64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((state >> 33) % u64::try_from(limit).unwrap()).unwrap() - limit / 4
    };
    (0..count)
        .map(|_| {
            let (x, y) = (next(span), next(span));
            rect(x, y, x + next(span / 3), y + next(span / 3))
        })
        .collect()
}

#[test]
fn the_sweep_covers_as_the_grid_did_rectangle_for_rectangle() {
    for seed in 0..300 {
        let a = shuffled(seed, 1 + (seed as usize % 12), 40);
        let b = shuffled(seed + 1000, seed as usize % 7, 40);
        assert_eq!(
            Region::covering(&a, &b).rects,
            reference(&a, &b),
            "seed {seed}"
        );
    }
}

#[test]
fn ten_thousand_rectangles_are_swept_in_their_own_time() {
    let started = std::time::Instant::now();
    for diagonal in [false, true] {
        let rects: Vec<Rect> = (0..10_000)
            .map(|i| {
                let x = 5_000 + i * 4_000;
                let y = if diagonal { x } else { 0 };
                rect(x, y, x + 3_000, y + 3_000)
            })
            .collect();
        let region = Region::of(rects);
        assert_eq!(region.rects.len(), 10_000);
        assert_eq!(region.parts().len(), 10_000);
        let boundary = FillBoundary {
            outside_nm: 400,
            inside_nm: 300,
            ..Default::default()
        };
        let found = ring(&region, &boundary).unwrap();
        assert_eq!(area(&found), 10_000 * (3_800 * 3_800 - 2_400 * 2_400));
        let shapes: Vec<Vec<(i64, i64)>> = region.rects.iter().map(|r| r.points()).collect();
        let drawn: Vec<&[(i64, i64)]> = shapes.iter().map(Vec::as_slice).collect();
        assert_eq!(unsure(&drawn, &region, 0, true), None);
    }
    // Some seconds, where the grid's took hours.
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

#[test]
fn a_region_touches_itself_at_a_corner_where_two_diagonal_cells_hold_it() {
    let touching = Region::of(vec![rect(0, 0, 10, 10), rect(10, 10, 20, 20)]);
    assert_eq!(touching.pinches().len(), 1);
    assert_eq!(touching.pinches()[0].0, (10, 10));
    let ell = Region::of(vec![rect(0, 0, 20, 10), rect(0, 10, 10, 20)]);
    assert!(ell.pinches().is_empty());
    // A ring touches nowhere at a corner; its hole's corners are its own.
    let ring_shape = Region::of(vec![
        rect(-30, -30, 30, -10),
        rect(-30, 10, 30, 30),
        rect(-30, -10, -10, 10),
        rect(10, -10, 30, 10),
    ]);
    assert!(ring_shape.pinches().is_empty());
    // Parts joined at a corner are a group, as one polygon of gdstk's may
    // hold them.
    let groups = touching.joined(true);
    assert_eq!(groups[0], groups[1]);
    assert_ne!(touching.joined(false)[0], touching.joined(false)[1]);
}

/// What `unsure` finds of `shapes`, each a rectangle or a polygon: the
/// shape's index, why and across what.
fn unsure_of(
    shapes: &[Vec<(i64, i64)>],
    middle: i64,
    across_middle: bool,
) -> Option<(usize, &'static str, &'static str)> {
    let drawn: Vec<&[(i64, i64)]> = shapes.iter().map(Vec::as_slice).collect();
    let region = Region::of(rectangles_of(&drawn, "c", (21, 0)).unwrap());
    let (points, why, across, _) = unsure(&drawn, &region, middle, across_middle)?;
    let k = drawn.iter().position(|d| std::ptr::eq(*d, points)).unwrap();
    Some((k, why, across))
}

#[test]
fn shapes_across_the_axis_are_sure_only_as_rectangles_that_reach_right_of_it() {
    let r = |x0, y0, x1, y1| rect(x0, y0, x1, y1).points();
    // Rectangles across the axis that each reach right of it: every polygon
    // of their union reaches right of it, however gdstk cuts it.
    assert_eq!(
        unsure_of(&[r(-30, 0, 30, 10), r(-10, 5, 40, 20)], 0, false),
        None
    );
    // Two squares that meet at the axis: gdstk may give the left as its own
    // polygon, which the Python fill didn't mirror.
    assert_eq!(
        unsure_of(&[r(0, 0, 10, 10), r(-10, 0, 0, 10)], 0, false),
        Some((1, "which ends at or left of the axis", "it"))
    );
    // A square joined at a corner to a rectangle across the axis.
    assert_eq!(
        unsure_of(&[r(-10, 0, 10, 10), r(-20, -10, -10, 0)], 0, false),
        Some((1, "which ends at or left of the axis", "it"))
    );
    // An L across the axis: its notch's edge may end a polygon left of it.
    let ell = vec![(-20, 0), (20, 0), (20, 10), (-10, 10), (-10, 20), (-20, 20)];
    assert_eq!(
        unsure_of(&[ell], 0, false),
        Some((0, "which isn't a rectangle", "the axis"))
    );
    // To one side, any shapes, joined at corners or not.
    let aside = [
        r(10, 0, 20, 10),
        r(20, 10, 30, 20),
        r(-20, 0, -10, 10),
        r(-10, 0, 0, 10),
    ];
    assert_eq!(unsure_of(&aside, 0, false), None);
    // Across the middle row, at y = 10: a square that ends at it.
    let rows = [r(0, 10, 10, 20), r(0, 0, 10, 10)];
    assert_eq!(
        unsure_of(&rows, 20, true),
        Some((1, "which ends at or below the middle row", "it"))
    );
    assert_eq!(unsure_of(&rows, 20, false), None);
    assert_eq!(unsure_of(&[r(0, 0, 10, 20)], 20, true), None);
}

/// A fill whose one layer's boundary is on 21/0, measured `outside_nm` and
/// `inside_nm` from either side.
fn bounded(outside_nm: i64, inside_nm: i64) -> Fill {
    Fill {
        layers: vec![FillLayer {
            layer: "diff".to_string(),
            block: pdk_rust_proto::ledare::GdsLayer {
                layer: 22,
                datatype: 24,
                ..Default::default()
            }
            .into(),
            boundaries: vec![FillBoundary {
                gds: pdk_rust_proto::ledare::GdsLayer {
                    layer: 21,
                    datatype: 0,
                    ..Default::default()
                }
                .into(),
                outside_nm,
                inside_nm,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The squares of a unit grid of `pitch` nm at `cells`, on 21/0, each a
/// polygon.
fn wells(cells: &[(i64, i64)], pitch: i64, dy: i64) -> Vec<Polygon> {
    cells
        .iter()
        .map(|&(x, y)| {
            let (x0, y0) = (x * pitch, y * pitch + dy);
            (21, 0, rect(x0, y0, x0 + pitch, y0 + pitch).points())
        })
        .collect()
}

#[test]
fn the_reviews_wells_across_the_axis_are_refused() {
    // The review's first case: 17 squares on a 4 um grid, whose union gdstk
    // cut into polygons of which one ends at the axis.
    let cells = [
        (-3, 0),
        (-3, 1),
        (-3, 2),
        (-2, 2),
        (-1, 1),
        (-1, 2),
        (0, -3),
        (0, -2),
        (0, 0),
        (0, 2),
        (1, 2),
        (2, 2),
        (3, -3),
        (3, -1),
        (3, 1),
        (3, 2),
        (3, 3),
    ];
    let refused = |points: &str| {
        Err(FillError(format!(
            "c's mirrored fill: a shape on 21/0, a boundary that a fill rule measures, which ends \
             at or left of the axis, joined to shapes across it, which gdstk may cut into \
             polygons otherwise than at their parts, and the fill doesn't read which it \
             mirrored; draw each shape there as a rectangle that reaches past the line, one \
             across it or two that overlap past it: {points}"
        )))
    };
    let shapes = wells(&cells, 4_000, 0);
    assert_eq!(
        hidden_rings(&bounded(1_300, 1_300), "c", &shapes, &[], 0, false),
        refused("[(-12000, 0), (-8000, 0), (-8000, 4000), (-12000, 4000)]")
    );
    // Across the middle row: the refusal also says that the layout asked for
    // mirrored fill across the middle and names where that is stated.
    let mid_shapes = [
        (21, 0, rect(-10_000, 10_000, 10_000, 20_000).points()),
        (21, 0, rect(-10_000, 0, 10_000, 10_000).points()),
    ];
    let mid_err = hidden_rings(&bounded(1_300, 1_300), "c", &mid_shapes, &[], 20_000, true)
        .expect_err("middle row refusal");
    assert_eq!(
        mid_err.0,
        "c's mirrored fill: a shape on 21/0, a boundary that a fill rule measures, which ends at \
         or below the middle row, joined to shapes across it, which gdstk may cut into polygons \
         otherwise than at their parts, and the fill doesn't read which it mirrored; the layout \
         asked for its fill to be mirrored across the middle (by a `mirror_y` without `within` in \
         a one-frame stick diagram, or `top_to_bottom()` in a script); draw each shape there as a \
         rectangle that reaches past the line, one across it or two that overlap past it: \
         [(-10000, 0), (10000, 0), (10000, 10000), (-10000, 10000)]"
    );
    // The review's second: 33 squares with no corner where two diagonal
    // cells hold it, whose union gdstk cut along an edge, at two squares
    // under a row; the left of them ends at the axis. Of the first squares,
    // those at x <= 0 alone, joined to no square right of it, aren't
    // refused.
    let cells = [
        (-4, 3),
        (-3, -4),
        (-3, -3),
        (-3, 3),
        (-3, 4),
        (-2, -3),
        (-2, 2),
        (-2, 3),
        (-2, 4),
        (-1, -4),
        (-1, -3),
        (-1, -2),
        (-1, -1),
        (-1, 4),
        (0, -3),
        (0, -2),
        (0, -1),
        (1, -4),
        (1, -3),
        (2, -3),
        (2, -2),
        (2, -1),
        (2, 0),
        (3, -4),
        (3, -3),
        (3, -2),
        (3, -1),
        (3, 0),
        (3, 1),
        (4, -1),
        (4, 1),
        (4, 3),
        (4, 4),
    ];
    let shapes = wells(&cells, 4_000, 0);
    assert_eq!(
        hidden_rings(&bounded(1_300, 1_300), "c", &shapes, &[], 0, false),
        refused("[(-12000, -16000), (-8000, -16000), (-8000, -12000), (-12000, -12000)]")
    );
    // Touching at corners to one side alone, as each of its parts does.
    let aside = wells(&[(1, 0), (2, 1), (3, 0)], 4_000, 0);
    assert!(hidden_rings(&bounded(1_300, 1_300), "c", &aside, &[], 0, false).is_ok());
    // Wells across the axis, each a rectangle that reaches right of it.
    let across = [
        (21, 0, rect(-8_000, 0, 8_000, 4_000).points()),
        (21, 0, rect(-4_000, 4_000, 12_000, 8_000).points()),
    ];
    assert!(hidden_rings(&bounded(1_300, 1_300), "c", &across, &[], 0, false).is_ok());
}

#[test]
fn a_ring_past_64_bits_is_refused() {
    let shapes = vec![(21, 0, rect(-4_000, 0, 4_000, 4_000).points())];
    for (outside, inside) in [(i64::MAX, 1_300), (1_300, 1 << 62), (1_300, i64::MIN)] {
        assert_eq!(
            hidden_rings(&bounded(outside, inside), "c", &shapes, &[], 0, false),
            Err(FillError(format!(
                "c's mirrored fill: the boundary on 21/0, measured {outside} nm outside and \
                 {inside} nm inside, takes its ring past 64 bits"
            )))
        );
    }
    // A negative measure grows what a positive one shrinks, as gdstk's
    // offset does.
    let square = Region::of(vec![rect(0, 0, 10, 10)]);
    assert_eq!(square.grown(-2), square.shrunk(2));
    assert_eq!(square.shrunk(-2), square.grown(2));
}

#[test]
fn a_top_on_the_middle_row_is_above_it_as_the_python_fills_floats_have_it() {
    // 13 nm, 0.013000000000000001 um, times 2000 is 26.000000000000004.
    assert!(above_row(INVSCALING * 13.0, 26));
    assert!(!above_row(INVSCALING * 14.0, 28));
    assert!(above_row(INVSCALING * 15.0, 28) && !above_row(INVSCALING * 13.0, 27));
    let r = |x0, y0, x1, y1| rect(x0, y0, x1, y1).points();
    // A square that ends on the row at 13 nm is above it, as the Python
    // fill's test of gdstk's polygon of it has it; one that ends on the row
    // at 14 nm isn't.
    assert_eq!(
        unsure_of(&[r(0, 0, 10, 13), r(0, 13, 10, 30)], 26, true),
        None
    );
    assert_eq!(
        unsure_of(&[r(0, 0, 10, 14), r(0, 14, 10, 30)], 28, true),
        Some((0, "which ends at or below the middle row", "it"))
    );
}

/// A reference to `structure` at (x, y) nm, turned by `degrees` and
/// reflected where `reflected`.
fn turned(structure: &str, x: i32, y: i32, degrees: f64, reflected: bool) -> gds::Element {
    gds::Element {
        kind: ElementKind::Reference(Reference {
            structure: structure.to_string(),
            transform: Some(gds::Transform {
                flags: if reflected {
                    gds::Transform::REFLECTED
                } else {
                    0
                },
                magnification: None,
                angle: Some(gds::Real::from_f64(degrees).unwrap()),
            }),
            origin: gds::Point { x, y },
            array: None,
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

fn boundary(x0: i32, y0: i32, x1: i32, y1: i32) -> gds::Element {
    gds::Element {
        kind: ElementKind::Boundary(gds::Boundary {
            layer: 64,
            datatype: 20,
            points: [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
                .into_iter()
                .map(|(x, y)| gds::Point { x, y })
                .collect(),
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    }
}

#[test]
fn a_turned_childs_box_is_where_gdstks_floating_point_puts_it() {
    // A child of two rectangles, one whose right edge is at its x = 0 and
    // one whose top is 26 nm up, placed turned 180 degrees, reflected and
    // turned 180, turned 90, and reflected and turned 270 at (7, 13) nm.
    let structure = |name: &str, elements| gds::Structure {
        name: name.to_string(),
        dates: crate::DATES,
        class: None,
        elements,
    };
    let library = Library {
        version: 600,
        dates: crate::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).unwrap(),
            metres_per_database_unit: gds::Real::from_f64(1e-9).unwrap(),
        },
        structures: vec![
            structure(
                "top",
                vec![
                    turned("child", 0, 0, 180.0, false),
                    turned("child", 0, 0, 180.0, true),
                    turned("child", 0, 0, 90.0, false),
                    turned("child", 7, 13, 270.0, true),
                ],
            ),
            structure(
                "child",
                vec![
                    boundary(-2_000, 1_000, 0, 3_000),
                    boundary(13, -13, 1_500, 26),
                ],
            ),
        ],
    };
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    assert_eq!(factor, 0.001);
    let mut found: Vec<(f64, f64)> = (flat_shapes(&library, "top", factor).unwrap())
        .iter()
        .map(|flat| flat.top(factor, Build::Apart, &Moved::turn))
        .collect();
    // What gdstk 0.9.62 gave of the same GDS, read at 1 um and flattened:
    // where the exact box ends at 0, at 13 nm or at 26 nm, it ends a few
    // units of the last place off.
    let mut gdstk = vec![
        (1.9999999999999998, -1.0),
        (-0.013, 0.013000000000000185),
        (2.0000000000000004, 3.0),
        (-0.012999999999999998, 0.026000000000000186),
        (-1.0, 1.8369701987210297e-16),
        (0.013000000000000093, 1.5),
        (-0.9929999999999997, 2.0130000000000003),
        (0.02, 5.204170427930421e-18),
    ];
    let key = |&(x, y): &(f64, f64)| (x.to_bits(), y.to_bits());
    found.sort_by_key(key);
    gdstk.sort_by_key(key);
    assert_eq!(found, gdstk);
    // So the Python fill imaged the child's top, exactly at y = 0, across a
    // middle row at y = 0, turned 90 degrees.
    assert!(above_row(1.8369701987210297e-16, 0));
}

/// A library at 1 nm of `top`, which places `child`, a structure each.
fn placing(top: Vec<gds::Element>, child: Vec<gds::Element>) -> Library {
    let structure = |name: &str, elements| gds::Structure {
        name: name.to_string(),
        dates: crate::DATES,
        class: None,
        elements,
    };
    Library {
        version: 600,
        dates: crate::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).unwrap(),
            metres_per_database_unit: gds::Real::from_f64(1e-9).unwrap(),
        },
        structures: vec![structure("top", top), structure("child", child)],
    }
}

/// What `imaged` gives of each shape under `top` of `library`.
fn images(library: &Library, middle: i64) -> Vec<Result<(bool, bool), &'static str>> {
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    (flat_shapes(library, "top", factor).unwrap())
        .iter()
        .map(|flat| imaged(flat, factor, middle, true))
        .collect()
}

#[test]
fn an_array_on_the_middle_row_that_the_arm64_wheel_images_otherwise_is_refused() {
    // The review's: two rows of a child 20.54 um apart from y = -43.99 um,
    // the second's top 13 nm up, on the middle row of a box from -46 to
    // 46.026 um. Its top times 2000 is 25.99999999999625 in the Linux
    // wheel's floating point, and 26.000000000003354 in the arm64 wheel's,
    // which fuses the array's pitch and offset.
    let array = gds::Element {
        kind: ElementKind::Reference(Reference {
            structure: "child".to_string(),
            transform: None,
            origin: gds::Point { x: 0, y: -43_990 },
            array: Some(gds::Array {
                columns: 1,
                rows: 2,
                columns_end: gds::Point {
                    x: 1_000,
                    y: -43_990,
                },
                rows_end: gds::Point { x: 0, y: -2_910 },
            }),
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    };
    let library = placing(vec![array], vec![boundary(-16_000, 3_450, -8_000, 23_463)]);
    let mut found = images(&library, 26);
    found.sort();
    assert_eq!(found, [Ok((false, false)), Err("the middle row")]);
}

#[test]
fn a_turn_on_the_axis_that_a_cosine_an_ulp_off_images_otherwise_is_refused() {
    // A child turned 180 degrees at 5 um, whose edge at its 5 um lands on
    // the axis: -5 + 5 is 0 in glibc's cosine of pi, -1, and 8.9e-16 in the
    // next above it.
    let library = placing(
        vec![turned("child", 5_000, 0, 180.0, false)],
        vec![boundary(5_000, 0, 10_000, 1_000)],
    );
    assert_eq!(images(&library, 2_000_000), [Err("the axis")]);
}

#[test]
fn ties_that_every_build_images_alike_stand() {
    // Ties that every build decides alike stand: a child turned 90 degrees
    // whose top lands on a row at 0, the cosine of pi / 2 positive within
    // an ulp; and a shape placed nowhere, the factor times its integers on
    // every build.
    let library = placing(
        vec![
            turned("child", -10_000, 0, 90.0, false),
            boundary(-4_000, 0, -1_000, 13),
        ],
        vec![boundary(-4_000, 1_000, 0, 3_000)],
    );
    let mut found = images(&library, 0);
    found.sort();
    assert_eq!(found, [Ok((false, true)); 2]);
    assert_eq!(images(&library, 26)[0], Ok((false, true)));
}

#[test]
fn a_child_turned_by_a_huge_multiple_of_90_degrees_is_refused() {
    // The review's: 360 * 2^52 degrees, a whole number of turns, whose
    // radians gdstk turns a child's top 2 um below its origin to 16.95 um
    // above it.
    let library = placing(
        vec![turned("child", 0, 0, 360.0 * 2f64.powi(52), false)],
        vec![boundary(-20_000, -12_000, -10_000, -2_000)],
    );
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    assert_eq!(
        flat_shapes(&library, "top", factor).err(),
        Some(FillError(format!(
            "top places a cell magnified 1 and turned {} degrees, which the fill doesn't read: it \
             reads a magnification of 1 and a turn of 0, 90, 180 or 270 degrees, as Ledare writes \
             them",
            360.0 * 2f64.powi(52)
        )))
    );
}

#[test]
fn an_array_whose_placements_stand_past_2_31_units_is_refused() {
    // The review's: three columns from x = -2^31 to 2^31 - 4 units, the last
    // 2,863,311,528 units from the first.
    let array = |columns_end: i32| gds::Element {
        kind: ElementKind::Reference(Reference {
            structure: "child".to_string(),
            transform: None,
            origin: gds::Point { x: i32::MIN, y: 0 },
            array: Some(gds::Array {
                columns: 3,
                rows: 1,
                columns_end: gds::Point {
                    x: columns_end,
                    y: 0,
                },
                rows_end: gds::Point { x: i32::MIN, y: 3 },
            }),
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    };
    let child = vec![boundary(0, 0, 1, 1)];
    let library = placing(vec![array(2_147_483_644)], child.clone());
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    assert_eq!(
        flat_shapes(&library, "top", factor).err(),
        Some(FillError(
            "top places an array of child whose placements stand more than 2^31 units from its \
             first, past which the fill doesn't bound the floating point of gdstk's builds"
                .to_string()
        ))
    );
    // Within 2^31 units: read.
    let library = placing(vec![array(i32::MIN + 3 * 1_000)], child);
    assert_eq!(flat_shapes(&library, "top", factor).unwrap().len(), 3);
}

/// A library at 1 nm whose top places `depth` structures, each the next,
/// turned 90, 180, 270 and 0 degrees in turn and every third reflected, the
/// last of them a rectangle.
fn deep(depth: usize) -> Library {
    let structure = |name: String, elements| gds::Structure {
        name,
        dates: crate::DATES,
        class: None,
        elements,
    };
    let name = |k: usize| {
        if k == 0 {
            "top".to_string()
        } else {
            format!("level{k}")
        }
    };
    let mut structures: Vec<gds::Structure> = (0..depth)
        .map(|k| {
            let degrees = [90.0, 180.0, 270.0, 0.0][k % 4];
            let mut placed = turned(&name(k + 1), 1_000, 13, degrees, k % 3 == 0);
            if let (0.0, ElementKind::Reference(r)) = (degrees, &mut placed.kind) {
                r.transform.as_mut().unwrap().angle = None;
            }
            structure(name(k), vec![placed])
        })
        .collect();
    structures.push(structure(
        name(depth),
        vec![boundary(-4_000, -3_000, 0, 5_000)],
    ));
    Library {
        version: 600,
        dates: crate::DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: gds::Units {
            user_units_per_database_unit: gds::Real::from_f64(1e-3).unwrap(),
            metres_per_database_unit: gds::Real::from_f64(1e-9).unwrap(),
        },
        structures,
    }
}

#[test]
fn the_guard_is_quick_128_placements_deep_and_refuses_one_more() {
    let library = deep(128);
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    let flats = flat_shapes(&library, "top", factor).unwrap();
    let flat = &flats[0];
    // Its box's end on the axis, or on the row: the guard's every float.
    let (x1, y1) = top_right(&flat.shape.2);
    let started = std::time::Instant::now();
    for _ in 0..100 {
        let _ = imaged(flat, factor, 2 * y1, true);
        let _ = imaged(flat, factor, 2 * (y1 + 1), true);
    }
    assert!(
        started.elapsed().as_millis() < 1_000,
        "{:?}",
        started.elapsed()
    );
    let _ = x1;
    let library = deep(129);
    assert_eq!(
        flat_shapes(&library, "top", factor).err(),
        Some(FillError(
            "top places level129 more than 128 deep, past which the fill doesn't bound the \
             floating point of gdstk's builds"
                .to_string()
        ))
    );
}

#[test]
fn a_huge_array_past_2_31_units_is_refused_before_its_placements_are_made() {
    // The review's: 1,000 columns 3,000,000 units apart by 5,000 rows, five
    // million placements, refused at its corners before any is made.
    let array = gds::Element {
        kind: ElementKind::Reference(Reference {
            structure: "child".to_string(),
            transform: None,
            origin: gds::Point { x: i32::MIN, y: 0 },
            array: Some(gds::Array {
                columns: 1_000,
                rows: 5_000,
                columns_end: gds::Point {
                    // -2^31 + 1,000 * 3,000,000.
                    x: 852_516_352,
                    y: 0,
                },
                rows_end: gds::Point {
                    x: i32::MIN,
                    y: 5_000,
                },
            }),
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    };
    let library = placing(vec![array], vec![boundary(0, 0, 1, 1)]);
    let factor = gdstk_real(library.units.metres_per_database_unit) / 1e-6;
    assert_eq!(
        flat_shapes(&library, "top", factor).err(),
        Some(FillError(
            "top places an array of child whose placements stand more than 2^31 units from its \
             first, past which the fill doesn't bound the floating point of gdstk's builds"
                .to_string()
        ))
    );
}

/// The strip of the frame `frame`, from `x0` to `x1` nm, with its lines.
fn read_strip(
    frame: &str,
    x0: i64,
    x1: i64,
    axis_x: Option<i64>,
    twice_axis_y: Option<i64>,
) -> Strip {
    Strip {
        frame: frame.to_string(),
        x0,
        x1,
        axis_x,
        twice_axis_y,
    }
}

/// The strips' tests' drawn box, 40 by 10 um.
const STRIPS_BOX: BoxNm = (-20_000, 0, 20_000, 10_000);

/// A fill layer whose ring is `edge_nm` wide and whose squares stand
/// `space_nm` apart.
fn spaced(edge_nm: i64, space_nm: i64) -> FillLayer {
    FillLayer {
        edge_nm,
        space_nm,
        ..Default::default()
    }
}

#[test]
fn a_strips_parts_are_its_bands_about_its_own_axes_and_beyond_them() {
    // Both ways, each band from the strip's left edge and the box's bottom:
    // beyond the band top to bottom, mirrored left to right alone, above; and
    // beyond the band left to right, mirrored top to bottom alone, right.
    let b = read_strip("b", 0, 12_000, Some(4_000), Some(8_000));
    let banded = Banded::of(&b, STRIPS_BOX);
    assert_eq!(
        (banded.across, banded.up),
        (Some((0, 8_000)), Some((0, 8_000)))
    );
    assert_eq!(
        banded.parts(),
        [
            (Way::Both, (0, 0, 8_000, 8_000)),
            (Way::LeftRight, (0, 8_000, 8_000, 10_000)),
            (Way::TopBottom, (8_000, 0, 12_000, 8_000)),
        ]
    );
    // Unequal bands the other way round, the axis height half a nm off the
    // grid, at 7500.5 nm: each band reaches the strip's right edge and the
    // box's top, and what lies beyond each stands left and below.
    let b = read_strip("b", 0, 12_000, Some(10_000), Some(15_001));
    let banded = Banded::of(&b, STRIPS_BOX);
    assert_eq!(
        (banded.across, banded.up),
        (Some((8_000, 12_000)), Some((5_001, 10_000)))
    );
    assert_eq!(
        banded.parts(),
        [
            (Way::Both, (8_000, 5_001, 12_000, 10_000)),
            (Way::LeftRight, (8_000, 0, 12_000, 5_001)),
            (Way::TopBottom, (0, 5_001, 8_000, 10_000)),
        ]
    );
    // A band that spans the whole strip leaves no part beyond it; one way
    // alone is one part; a strip mirrored neither way has none.
    let centred = read_strip("a", -20_000, 0, Some(-10_000), Some(10_000));
    assert_eq!(
        Banded::of(&centred, STRIPS_BOX).parts(),
        [(Way::Both, (-20_000, 0, 0, 10_000))]
    );
    let across = read_strip("a", -20_000, 0, Some(-12_000), None);
    assert_eq!(
        Banded::of(&across, STRIPS_BOX).parts(),
        [(Way::LeftRight, (-20_000, 0, -4_000, 10_000))]
    );
    let up = read_strip("c", 12_000, 20_000, None, Some(9_999));
    assert_eq!(
        Banded::of(&up, STRIPS_BOX).parts(),
        [(Way::TopBottom, (12_000, 0, 20_000, 9_999))]
    );
    let neither = read_strip("c", 12_000, 20_000, None, None);
    assert!(Banded::of(&neither, STRIPS_BOX).parts().is_empty());
}

#[test]
fn a_parts_region_keeps_the_ring_at_the_box_half_the_space_at_a_seam_and_from_its_lines() {
    // The ring 100 nm wide, the squares 50 nm apart: 25 nm from a seam and
    // from an axis.
    let f = spaced(100, 50);
    // At the box's left edge and a seam on its right, about its middle: the
    // ring's width at the left, which is more than the seam's.
    let a = read_strip("a", -20_000, 0, Some(-10_000), None);
    let banded = Banded::of(&a, STRIPS_BOX);
    let [(way, part)] = banded.parts()[..] else {
        panic!("one part");
    };
    assert_eq!(
        banded.region(way, part, &f),
        Ok((-19_900, 100, -10_025, 9_900))
    );
    // Both ways, at seams on both sides: inside both bands, 25 nm from the
    // left seam, 25 nm short of each line, the ring's width off the box's
    // bottom, whose image is the band's top; beyond the band top to bottom,
    // from the band's top, where the first part's squares stand, to the ring;
    // beyond the band left to right, from the band's end to 25 nm short of
    // the right seam.
    let b = read_strip("b", 0, 12_000, Some(4_000), Some(8_000));
    let banded = Banded::of(&b, STRIPS_BOX);
    let regions: Vec<BoxNm> = (banded.parts().into_iter())
        .map(|(way, part)| banded.region(way, part, &f).unwrap())
        .collect();
    assert_eq!(
        regions,
        [
            (25, 100, 3_975, 3_975),
            (25, 8_000, 3_975, 9_900),
            (8_000, 100, 11_975, 3_975),
        ]
    );
    // Of the band's end inside the strip whose image is the strip's right
    // seam: the seam's 25 nm, so that the image keeps it too.
    let right = read_strip("b", 0, 12_000, Some(10_000), None);
    let banded = Banded::of(&right, STRIPS_BOX);
    let [(way, part)] = banded.parts()[..] else {
        panic!("one part");
    };
    assert_eq!(banded.region(way, part, &f), Ok((8_025, 100, 9_975, 9_900)));
    // An axis height half a nm off the grid: below it by the gap from the
    // whole nm below it, its image 51 nm from the region, more than the space.
    let e = read_strip("e", 0, 12_000, None, Some(9_999));
    let banded = Banded::of(&e, STRIPS_BOX);
    let [(way, part)] = banded.parts()[..] else {
        panic!("one part");
    };
    let region = banded.region(way, part, &f).unwrap();
    assert_eq!(region, (25, 100, 11_975, 4_974));
    assert_eq!((9_999 - region.3) - region.3, 51);
    // A strip narrower than a square, 400 nm: a region 150 nm wide, which
    // isn't empty, so the generator runs there, and no square of the PDKs'
    // fits it.
    let d = read_strip("d", 12_000, 12_400, Some(12_200), None);
    let banded = Banded::of(&d, STRIPS_BOX);
    let [(way, part)] = banded.parts()[..] else {
        panic!("one part");
    };
    assert_eq!(
        banded.region(way, part, &f),
        Ok((12_025, 100, 12_175, 9_900))
    );
    // Figures that pass the box leave no room, with no overflow.
    let huge = spaced(i64::MAX / 2, 50);
    let (x0, y0, x1, y1) = Banded::of(&a, STRIPS_BOX)
        .region(Way::LeftRight, (-20_000, 0, 0, 10_000), &huge)
        .unwrap();
    assert!(x0 >= x1 && y0 >= y1);
}

#[test]
fn a_strips_images_and_frames_are_about_its_own_lines() {
    let twice = Twice {
        x: -20_000,
        y: 9_999,
    };
    assert_eq!(twice.point((-15_000, 1_000), true, false), (-5_000, 1_000));
    assert_eq!(twice.point((-15_000, 1_000), false, true), (-15_000, 8_999));
    assert_eq!(
        twice.rect(rect(-15_000, 1_000, -14_000, 2_000), true, true),
        rect(-6_000, 7_999, -5_000, 8_999)
    );
    let key: Key = (34, 4, rect(-15_000, 1_000, -14_000, 2_000).points());
    assert_eq!(
        twice.key(&key, true, false),
        (34, 4, rect(-6_000, 1_000, -5_000, 2_000).points())
    );
    // Exact tests: a box that ends on a line isn't past it.
    let lines = Twice { x: 0, y: 10_000 };
    assert!(!lines.past((0, 5_000), false, true) && lines.past((0, 5_001), false, true));
    assert!(!lines.past((0, 0), true, false) && lines.past((1, 0), true, false));
    assert!(lines.past((1, 5_001), true, true) && !lines.past((1, 5_000), true, true));
    assert_eq!(halved(9_999), "4999.5");
    assert_eq!(halved(10_000), "5000");
    assert_eq!(halved(-3), "-1.5");
    assert_eq!(halved(-1), "-0.5");
    // A run's frame: around the box and its images by the part's flips, 40
    // um past them, whatever the squares beside it.
    assert_eq!(
        framed(STRIPS_BOX, Twice { x: -20_000, y: 0 }, &[(true, false)]),
        (-80_000, -40_000, 60_000, 50_000)
    );
    assert_eq!(
        framed(STRIPS_BOX, Twice { x: 0, y: 30_000 }, &[(false, true)]),
        (-60_000, -40_000, 60_000, 70_000)
    );
    assert_eq!(
        framed(STRIPS_BOX, Twice { x: 8_000, y: 8_000 }, Way::Both.flips()),
        (-60_000, -42_000, 68_000, 50_000)
    );
}

#[test]
fn a_boundary_across_a_strips_line_is_sure_only_as_rectangles_that_reach_past_it() {
    let r = |x0, y0, x1, y1| rect(x0, y0, x1, y1).points();
    let found = |shapes: &[Vec<(i64, i64)>], twice: Twice, across: bool, up: bool| {
        let drawn: Vec<&[(i64, i64)]> = shapes.iter().map(Vec::as_slice).collect();
        let region = Region::of(rectangles_of(&drawn, "c", (21, 0)).unwrap());
        let right = |x1: i64| 2 * x1 > twice.x;
        let above = |y1: i64| 2 * y1 > twice.y;
        let (points, doubt, line) = unsure_about(
            &drawn,
            &region,
            across.then_some(&right as &dyn Fn(i64) -> bool),
            up.then_some(&above as &dyn Fn(i64) -> bool),
            None,
        )?;
        let k = drawn.iter().position(|d| std::ptr::eq(*d, points)).unwrap();
        Some((k, doubt, line))
    };
    let lines = Twice {
        x: 20_000,
        y: 10_001,
    };
    // Two squares that meet on the axis at x = 10 um, and one rectangle
    // across it.
    let meeting = [r(10_000, 0, 12_000, 2_000), r(8_000, 0, 10_000, 2_000)];
    assert_eq!(
        found(&meeting, lines, true, false),
        Some((1, Doubt::EndsShort, Line::Axis))
    );
    assert_eq!(
        found(&[r(8_000, 0, 12_000, 2_000)], lines, true, false),
        None
    );
    // Across no line that the strip is mirrored about, as across a seam:
    // sure.
    assert_eq!(found(&meeting, lines, false, false), None);
    // Two rectangles that meet at y = 5 um, under an axis height of 5000.5
    // nm: the lower ends below it.
    let rows = [r(0, 5_000, 1_000, 9_000), r(0, 1_000, 1_000, 5_000)];
    assert_eq!(
        found(&rows, lines, false, true),
        Some((1, Doubt::EndsShort, Line::Row))
    );
    // An L across the axis isn't a rectangle.
    let ell = vec![
        (8_000, 0),
        (12_000, 0),
        (12_000, 1_000),
        (9_000, 1_000),
        (9_000, 2_000),
        (8_000, 2_000),
    ];
    assert_eq!(
        found(&[ell], lines, true, true),
        Some((0, Doubt::NotRectangle, Line::Axis))
    );
    let strip = read_strip("b", 0, 30_000, Some(10_000), Some(10_001));
    assert_eq!(
        strip_refused(
            "c",
            &strip,
            (21, 0),
            &meeting[1],
            Doubt::EndsShort,
            Line::Axis
        ),
        FillError(
            "c's mirrored fill: a shape on 21/0, a boundary that a fill rule measures, which ends \
             at or left of the frame's axis, joined to shapes across it, where the fill would \
             image the shape apart from the part of the boundary that it joins; the frame b's \
             strip is mirrored left to right about x = 10000 nm; draw each shape there as a \
             rectangle that reaches past the line, one across it or two that overlap past it: \
             [(8000, 0), (10000, 0), (10000, 2000), (8000, 2000)]"
                .to_string()
        )
    );
    assert!(
        strip_refused(
            "c",
            &strip,
            (21, 0),
            &meeting[1],
            Doubt::NotRectangle,
            Line::Row
        )
        .0
        .contains(
            "which isn't a rectangle, joined to shapes across the frame's axis height, where \
             the fill would image the shape apart from the part of the boundary that it joins; \
             the frame b's strip is mirrored top to bottom about y = 5000.5 nm"
        )
    );
}

/// `polygons` moved `dx` nm along x.
fn moved_by(polygons: &[Polygon], dx: i64) -> Vec<Polygon> {
    (polygons.iter())
        .map(|(l, d, points)| (*l, *d, points.iter().map(|&(x, y)| (x + dx, y)).collect()))
        .collect()
}

/// The images about x = `twice` / 2 of the `shapes` whose boxes reach past
/// it, as the generator reads them.
fn images_past(shapes: &[Polygon], twice: i64) -> Vec<Polygon> {
    (shapes.iter())
        .filter(|(_, _, points)| 2 * top_right(points).0 > twice)
        .map(|(l, d, points)| {
            (
                *l,
                *d,
                points.iter().map(|&(x, y)| (twice - x, y)).collect(),
            )
        })
        .collect()
}

#[test]
fn a_strips_hidden_rings_are_those_about_its_own_axis_found_of_the_whole_region() {
    // A well across the axis and not its own image there: of a strip
    // mirrored left to right about x = 123 um, the rings that a layout of one
    // frame's fill blocks about x = 0, moved there.
    let spec = bounded(1_300, 1_300);
    let shapes = vec![(21, 0, rect(-10_000, 50_000, 40_000, 90_000).points())];
    let one = hidden_rings(&spec, "c", &shapes, &images_past(&shapes, 0), 0, false).unwrap();
    assert!(!one.is_empty());
    let axis = 123_000;
    let twice = Twice { x: 2 * axis, y: 0 };
    let right = |x1: i64| 2 * x1 > twice.x;
    let flip = |r: Rect, x: bool, y: bool| twice.rect(r, x, y);
    let across = Across {
        flips: Way::LeftRight.flips(),
        flip: &flip,
        right: Some(&right as &dyn Fn(i64) -> bool),
        above: None,
        relevant: None,
    };
    let refused = |_: (u16, u16), _: &[(i64, i64)], _: Doubt, _: Line| failed("refused");
    let hidden = |shapes: &[Polygon]| match hidden_rings_across(
        &spec,
        "c",
        shapes,
        &images_past(shapes, twice.x),
        &across,
        &refused,
    ) {
        Ok(found) => found,
        Err(_) => panic!("refused"),
    };
    let strips = moved_by(&shapes, axis);
    assert_eq!(hidden(&strips), moved_by(&one, axis));
    // A well that crosses the seam at x = 100 um, left of the axis, which no
    // image meets: nothing blocked, the seam no edge of it.
    let crossing = vec![(21, 0, rect(95_000, 50_000, 105_000, 90_000).points())];
    assert!(hidden(&crossing).is_empty());
}

#[test]
fn a_boundary_far_from_a_strips_fill_is_no_refusal_of_it() {
    // A strip from 0 to 20 um mirrored top to bottom about y = 5 um, its
    // reach 40 um past it: a group across the axis height's extension 80 um
    // right of it doesn't reach it, nor does its image top to bottom, in its
    // own columns; one 35 um right does. Of a strip mirrored left to right
    // about x = 4 um, off its middle, a group 50 um left of it reaches it by
    // its image alone.
    let twice = Twice {
        x: 20_000,
        y: 10_000,
    };
    let reach = grown((0, 0, 20_000, 10_000), crate::MARGIN_NM);
    let up = [(false, true)];
    assert!(!reaches(
        rect(100_000, 2_000, 110_000, 8_000),
        reach,
        twice,
        &up
    ));
    assert!(reaches(
        rect(55_000, 2_000, 60_000, 8_000),
        reach,
        twice,
        &up
    ));
    let off = Twice {
        x: 8_000,
        y: 10_000,
    };
    let across = [(true, false)];
    assert!(!reaches(
        rect(-60_000, 2_000, -50_000, 8_000),
        reach,
        off,
        &[]
    ));
    assert!(reaches(
        rect(-60_000, 2_000, -50_000, 8_000),
        reach,
        off,
        &across
    ));
    // So `unsure_about` passes over a group that it doesn't take.
    let ell: Vec<(i64, i64)> = vec![
        (100_000, 2_000),
        (110_000, 2_000),
        (110_000, 6_000),
        (105_000, 6_000),
        (105_000, 8_000),
        (100_000, 8_000),
    ];
    let drawn: Vec<&[(i64, i64)]> = vec![ell.as_slice()];
    let region = Region::of(rectangles_of(&drawn, "c", (21, 0)).unwrap());
    let above = |y1: i64| 2 * y1 > twice.y;
    let relevant = |group: Rect| reaches(group, reach, twice, &up);
    assert_eq!(
        unsure_about(
            &drawn,
            &region,
            None,
            Some(&above as &dyn Fn(i64) -> bool),
            Some(&relevant)
        ),
        None
    );
    assert_eq!(
        unsure_about(
            &drawn,
            &region,
            None,
            Some(&above as &dyn Fn(i64) -> bool),
            None
        )
        .map(|(_, doubt, line)| (doubt, line)),
        Some((Doubt::NotRectangle, Line::Row))
    );
}

#[test]
fn a_strips_axes_are_on_the_grid_and_its_axis_height_on_it_or_halfway() {
    // A grid of 5 nm: an axis height of 20002.5 nm, halfway between two of
    // its points, images a square on the grid on it; one of 20000.5 nm
    // doesn't, nor does an axis left to right off it. No grid, no check.
    let strips = |axis_x: Option<i64>, twice: Option<i64>| {
        vec![
            read_strip("a", -20_000, 0, axis_x, twice),
            read_strip("b", 0, 20_000, None, None),
        ]
    };
    let box_nm = (-20_000, 0, 20_000, 60_000);
    assert_eq!(
        spanning("c", &strips(None, Some(40_005)), box_nm, 5),
        Ok(())
    );
    assert_eq!(
        spanning("c", &strips(Some(-10_000), None), box_nm, 5),
        Ok(())
    );
    assert_eq!(
        spanning("c", &strips(None, Some(40_001)), box_nm, 5),
        Err(FillError(
            "c's strip of the frame a is mirrored top to bottom about y = 20000.5 nm, neither on \
             the PDK's grid of 5 nm nor halfway between two of its points (twice it, 40001 nm, \
             isn't a multiple of 5 nm), so each image of a square on the grid would stand off it"
                .to_string()
        ))
    );
    assert_eq!(
        spanning("c", &strips(Some(-10_001), None), box_nm, 5),
        Err(FillError(
            "c's strip of the frame a is mirrored left to right about x = -10001 nm, neither on \
             the PDK's grid of 5 nm nor halfway between two of its points (twice it, -20002 nm, \
             isn't a multiple of 5 nm), so each image of a square on the grid would stand off it"
                .to_string()
        ))
    );
    // On a grid of an even step, 10 nm, an axis either way may stand halfway
    // between two of its points, twice it a multiple of the step: about x =
    // 15 nm or y = 15 nm, each image of a square on the grid stays on it;
    // about 12 nm, it doesn't.
    let ten = |axis_x: Option<i64>, twice: Option<i64>| {
        vec![
            read_strip("a", -20_000, 0, axis_x, twice),
            read_strip("b", 0, 20_000, None, None),
        ]
    };
    let at = |x: i64| -10_000 + x;
    assert_eq!(spanning("c", &ten(Some(at(15)), None), box_nm, 10), Ok(()));
    assert_eq!(
        spanning("c", &ten(None, Some(2 * 20_000 + 30)), box_nm, 10),
        Ok(())
    );
    assert!(spanning("c", &ten(Some(at(12)), None), box_nm, 10).is_err());
    assert!(spanning("c", &ten(None, Some(2 * 20_000 + 24)), box_nm, 10).is_err());
    assert_eq!(
        spanning("c", &strips(Some(-10_001), Some(40_001)), box_nm, 0),
        Ok(())
    );
}

#[test]
fn a_group_reaches_a_part_by_one_of_its_rectangles_not_by_its_box() {
    // A part from 0 to 20 um, mirrored top to bottom about y = 20 um: a well
    // in a U upside down whose arms stand 70 um either side of it and whose
    // cap starts at 110 um, its box across the part's share, reaches it by
    // none of its rectangles, nor their images, and is no refusal of it.
    let twice = Twice { x: 0, y: 40_000 };
    let reach = grown((0, 0, 20_000, 20_000), crate::MARGIN_NM);
    let up = [(false, true)];
    let cap: Vec<(i64, i64)> = vec![
        (-75_000, 10_000),
        (-70_000, 10_000),
        (-70_000, 110_000),
        (90_000, 110_000),
        (90_000, 10_000),
        (95_000, 10_000),
        (95_000, 130_000),
        (-75_000, 130_000),
    ];
    let drawn: Vec<&[(i64, i64)]> = vec![cap.as_slice()];
    let region = Region::of(rectangles_of(&drawn, "c", (21, 0)).unwrap());
    assert!(reaches(
        rect(-75_000, 10_000, 95_000, 130_000),
        reach,
        twice,
        &up
    ));
    let above = |y1: i64| 2 * y1 > twice.y;
    let relevant = |r: Rect| reaches(r, reach, twice, &up);
    let found = |relevant: Option<&dyn Fn(Rect) -> bool>| {
        unsure_about(
            &drawn,
            &region,
            None,
            Some(&above as &dyn Fn(i64) -> bool),
            relevant,
        )
        .map(|(_, doubt, line)| (doubt, line))
    };
    assert_eq!(found(Some(&relevant)), None);
    assert_eq!(found(None), Some((Doubt::NotRectangle, Line::Row)));
    // Its arm moved within reach, 30 um right of the part: refused.
    let near: Vec<(i64, i64)> = cap
        .iter()
        .map(|&(x, y)| (if x >= 90_000 { x - 40_000 } else { x }, y))
        .collect();
    let drawn: Vec<&[(i64, i64)]> = vec![near.as_slice()];
    let region = Region::of(rectangles_of(&drawn, "c", (21, 0)).unwrap());
    assert_eq!(
        unsure_about(
            &drawn,
            &region,
            None,
            Some(&above as &dyn Fn(i64) -> bool),
            Some(&relevant)
        )
        .map(|(_, doubt, line)| (doubt, line)),
        Some((Doubt::NotRectangle, Line::Row))
    );
}
