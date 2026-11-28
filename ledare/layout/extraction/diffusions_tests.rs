//! The regions as gdstk's booleans give their polygons, and the diffusions'
//! figures as extraction.py's `_diffusions` gives them.

use std::collections::HashMap;

use crate::diffusions::{Failure, Shapes, diffusions, shapes};
use crate::regions::{Box4, Region, rectangles};

#[test]
fn a_rectilinear_polygon_is_its_rectangles() {
    // An L, anticlockwise, and the same clockwise.
    let l = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 3), (0, 3)];
    assert_eq!(
        rectangles(&l).expect("rectilinear"),
        [(0, 0, 4, 1), (0, 1, 1, 3)]
    );
    let mut reversed = l;
    reversed.reverse();
    assert_eq!(rectangles(&reversed).expect("rectilinear").len(), 2);
    assert!(rectangles(&[(0, 0), (2, 1), (0, 2)]).is_err());
}

#[test]
fn pieces_that_share_an_edge_are_one_and_a_corner_two() {
    let joined = Region::of_rects(&[(0, 0, 2, 2), (2, 0, 4, 1), (0, 2, 1, 3)]);
    let pieces = joined.components();
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].bounding_box(), (0, 0, 4, 3));
    assert_eq!(pieces[0].area(), 4 + 2 + 1);
    let cornered = Region::of_rects(&[(0, 0, 1, 1), (1, 1, 2, 2)]);
    assert_eq!(cornered.components().len(), 2);
}

#[test]
fn a_boolean_is_its_slabs() {
    let diffusion = Region::of_rects(&[(0, 0, 10, 4)]);
    let poly = Region::of_rects(&[(3, -1, 5, 5), (7, -1, 8, 5)]);
    let channels = diffusion.intersection(&poly).components();
    assert_eq!(
        channels
            .iter()
            .map(|c| c.bounding_box())
            .collect::<Vec<_>>(),
        [(3, 0, 5, 4), (7, 0, 8, 4)]
    );
    let regions = diffusion.difference(&poly).components();
    assert_eq!(
        regions.iter().map(|c| c.bounding_box()).collect::<Vec<_>>(),
        [(0, 0, 3, 4), (5, 0, 7, 4), (8, 0, 10, 4)]
    );
    assert_eq!(diffusion.union(&poly).components().len(), 1);
    assert_eq!(diffusion.clipped((2, 1, 4, 9)), [(2, 1, 4, 4)]);
    // A ring is one piece, its hole in it.
    let ring = Region::of_rects(&[(0, 0, 3, 3)]).difference(&Region::of_rects(&[(1, 1, 2, 2)]));
    let pieces = ring.components();
    assert_eq!((pieces.len(), pieces[0].area()), (1, 8));
    assert!(!pieces[0].contains((1.5, 1.5)));
    assert!(pieces[0].contains((0.5, 1.5)));
}

/// Whether the one piece of `rects` has a hole.
fn holed(rects: &[Box4]) -> bool {
    let pieces = Region::of_rects(rects).components();
    assert_eq!(pieces.len(), 1);
    pieces[0].has_hole()
}

#[test]
fn a_hole_is_area_apart_from_that_around_even_at_a_corner() {
    assert!(!holed(&[(0, 0, 3, 3)]));
    // A ring, and a C, whose gap opens on the area around.
    assert!(holed(&[
        (0, 0, 30, 10),
        (0, 10, 10, 30),
        (0, 30, 30, 40),
        (20, 10, 30, 30)
    ]));
    assert!(!holed(&[(0, 0, 40, 10), (0, 10, 10, 30), (0, 30, 40, 40)]));
    // A ring that closes at a corner alone: gdstk gives it as a polygon
    // that touches itself, but Clipper may give the hole as one.
    assert!(holed(&[
        (0, 0, 30, 10),
        (0, 10, 10, 30),
        (10, 30, 40, 40),
        (30, 0, 40, 30)
    ]));
}

/// The diffusions' shapes of `layers`, each a rectangle in nm.
fn drawn(layers: &[(&'static str, &[Box4])]) -> Shapes {
    (layers.iter())
        .map(|&(name, boxes)| {
            let polygons = (boxes.iter())
                .map(|&(x0, y0, x1, y1)| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
                .collect();
            (name, polygons)
        })
        .collect()
}

/// The words of the refusal of `layers`' transistor at `at`.
fn refused(layers: &[(&'static str, &[Box4])], at: (i64, i64)) -> String {
    match diffusions(&drawn(layers), &[("X0".to_string(), at.0, at.1)]) {
        Err(Failure::Raised(class, words)) if class == "refused" => words,
        other => panic!("not refused: {other:?}"),
    }
}

const GATE: &[Box4] = &[(1400, -300, 1600, 2300)];
const CUTS: &[Box4] = &[(400, 900, 620, 1120), (2300, 900, 2520, 1120)];

#[test]
fn a_transistor_whose_diffusion_has_a_hole_is_refused() {
    // The review's case: gdstk's union of these four links the hole in
    // along y = 1000, across the gate, whose channel the intersection then
    // gives as two of 1 µm; Python's nrd 1.41991 and nrs 0.72836 against
    // the slabs' 0.79687 and 0.575257.
    let diff = [
        (0, 0, 5000, 700),
        (0, 1000, 5000, 2000),
        (0, 700, 2200, 1000),
        (3200, 700, 5000, 1000),
    ];
    let words = refused(
        &[
            ("diff", &diff),
            ("poly", &[(1400, -300, 1600, 2100)]),
            ("contact", &[(500, 200, 720, 420), (3000, 200, 3220, 420)]),
        ],
        (1400, 0),
    );
    assert_eq!(
        words,
        "transistor X0 at (1400, 0): its piece of diffusion has a hole, which gdstk links into \
         its outline by a cut of no width that may split what the diffusions read"
    );
}

#[test]
fn a_hole_drawn_as_a_keyhole_is_refused_too() {
    // The same diffusion drawn as one keyhole polygon, its cut along
    // y = 1000 left of the hole: gdstk splits no channel, and Python's
    // figures would be the slabs', but where a cut lies can't be told from
    // the geometry, so it is refused all the same.
    let mut shapes = drawn(&[
        ("poly", &[(1400, -300, 1600, 2100)]),
        ("contact", &[(500, 200, 720, 420), (3000, 200, 3220, 420)]),
    ]);
    shapes.insert(
        "diff",
        vec![vec![
            (0, 0),
            (5000, 0),
            (5000, 2000),
            (0, 2000),
            (0, 1000),
            (3200, 1000),
            (3200, 700),
            (2200, 700),
            (2200, 1000),
            (0, 1000),
        ]],
    );
    assert!(matches!(
        diffusions(&shapes, &[("X0".to_string(), 1400, 0)]),
        Err(Failure::Raised(class, words))
            if class == "refused" && words.contains("its piece of diffusion has a hole")
    ));
}

#[test]
fn a_transistor_whose_active_area_has_a_hole_is_refused() {
    // Taps that butt the diffusion close a ring: the active area has a
    // hole, its diffusion none.
    let taps = [
        (700, 0, 1500, 200),
        (700, 700, 1500, 900),
        (1300, 200, 1500, 700),
    ];
    let words = refused(
        &[
            ("diff", &[(0, 0, 700, 900)]),
            ("tap", &taps),
            ("poly", &[(300, -300, 400, 1300)]),
            ("contact", &[(100, 400, 150, 450), (500, 400, 550, 450)]),
        ],
        (300, 0),
    );
    assert!(
        words.contains("its piece of active area has a hole"),
        "{words}"
    );
}

#[test]
fn a_transistor_whose_depth_reads_a_region_with_a_hole_is_refused() {
    // The diffusion runs up past the gate's width on its right, where a
    // poly island leaves its region a hole; the island is past the width,
    // so no gate bounds the right side, whose depth the figures read.
    let diff = [(0, 0, 3000, 2000), (1600, 2000, 3000, 4000)];
    let layers: [(&'static str, &[Box4]); 3] = [
        ("diff", &diff),
        ("poly", &[GATE[0], (2000, 2800, 2200, 3000)]),
        ("contact", CUTS),
    ];
    let words = refused(&layers, (1400, 0));
    assert!(
        words.contains("a region of diffusion beside it has a hole"),
        "{words}"
    );
    // With a gate past the island bounding the side instead, the depth
    // isn't read, and the figures are.
    let bounded: [(&'static str, &[Box4]); 3] = [
        ("diff", &diff),
        (
            "poly",
            &[GATE[0], (2000, 2800, 2200, 3000), (2600, -300, 2700, 2100)],
        ),
        ("contact", CUTS),
    ];
    assert!(diffusions(&drawn(&bounded), &[("X0".to_string(), 1400, 0)]).is_ok());
}

#[test]
fn a_depth_of_zero_raises_as_python_divides_by_it() {
    // The review's case: a contacted 1 nm² source, which the area's filter
    // leaves no depth of; Python raised ZeroDivisionError.
    let found = diffusions(
        &drawn(&[
            ("diff", &[(1400, 0, 4000, 2000), (1399, 0, 1400, 1)]),
            ("poly", &[(1400, -300, 1600, 2100)]),
            (
                "contact",
                &[
                    (1399, 0, 1400, 1),
                    (500, 200, 720, 420),
                    (3000, 200, 3220, 420),
                ],
            ),
        ]),
        &[("X0".to_string(), 1400, 0)],
    );
    assert_eq!(
        found,
        Err(Failure::Raised(
            "ZeroDivisionError".to_string(),
            "division by zero".to_string()
        ))
    );
}

#[test]
fn shapes_of_another_unit_than_a_nm_are_refused() {
    let layers = HashMap::from([("diff", (65, 0))]);
    let mut library = crate::flat_tests::library(vec![(
        "top",
        vec![crate::flat_tests::square(65, 0, 0, 100)],
    )]);
    let read = shapes(&library, &layers, "flat.gds").expect("of 1 nm");
    assert_eq!(read["diff"], [vec![(0, 0), (100, 0), (100, 100), (0, 100)]]);
    library.units.metres_per_database_unit = crate::flat_tests::real_of(1e-8);
    library.units.user_units_per_database_unit = crate::flat_tests::real_of(1e-2);
    assert_eq!(
        shapes(&library, &layers, "flat.gds"),
        Err(Failure::Raised(
            "refused".to_string(),
            "flat.gds is of 0.00000001 m and 0.01 user units a unit, where the extraction reads \
             a GDS of 1 nm in µm, as Ledare writes one"
                .to_string()
        ))
    );
}
