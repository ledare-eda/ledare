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

/// The figures of the transistor at `at` of `shapes`.
fn figured(shapes: &Shapes, at: (i64, i64)) -> crate::diffusions::Diffusion {
    let found = diffusions(shapes, &[("X0".to_string(), at.0, at.1)]).expect("figured");
    found[0].1
}

#[test]
fn a_hole_is_read_whole_however_its_diffusion_is_drawn() {
    // The review's case: a 5 by 2 µm diffusion with a hole right of its
    // gate, drawn as four rectangles, which gdstk's union linked into its
    // outline along y = 1000, across the gate, so that Python read its
    // channel as two of 1 µm (nrd 1.41991 and nrs 0.72836, against the
    // slabs' 0.79687 and 0.575257). The slabs read it as one polygon drawn
    // round the hole reads, the keyhole of the parity's fixtures, whose
    // figures are Python's (diffusion_parity_test).
    let poly: &[Box4] = &[(1400, -300, 1600, 2100)];
    let cuts: &[Box4] = &[(500, 200, 720, 420), (3000, 200, 3220, 420)];
    let rectangles = drawn(&[
        (
            "diff",
            &[
                (0, 0, 5000, 700),
                (0, 1000, 5000, 2000),
                (0, 700, 2200, 1000),
                (3200, 700, 5000, 1000),
            ],
        ),
        ("poly", poly),
        ("contact", cuts),
    ]);
    let mut keyhole = drawn(&[("poly", poly), ("contact", cuts)]);
    keyhole.insert(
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
    let whole = figured(&keyhole, (1400, 0));
    assert_eq!(figured(&rectangles, (1400, 0)), whole);
    assert_eq!((whole.sa_nm, whole.sb_nm), (1400, 600));
    assert!(
        (whole.nrd - 0.79687).abs() < 1e-5 && (whole.nrs - 0.575257).abs() < 1e-6,
        "{whole:?}"
    );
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
