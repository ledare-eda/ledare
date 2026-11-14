//! A row's variables read as points and as the cell's edges, each as
//! metric.py reads them, from a scratch run of it when the crate `metric`
//! held them.

use super::*;

#[test]
fn a_variable_is_a_points_coordinate_or_none() {
    let points: Vec<_> = [
        "v.y",
        "end.C27.load+2.x",
        "$centre.pair.x",
        "$row.x",
        "$row.upper",
        "y",
    ]
    .iter()
    .map(|n| point_of(n))
    .collect();
    assert_eq!(
        points,
        [
            ("v", "y"),
            ("end.C27.load+2", "x"),
            ("$centre.pair", "x"),
            ("$row.x", ""),
            ("$row.upper", ""),
            ("y", ""),
        ]
    );
}

#[test]
fn a_row_gives_each_terms_axis_and_edge() {
    let row = Row::new(
        &[
            ("p.y", 1),
            ("$row.x", 1),
            ("$top", -1),
            ("$centre.c.x", 1),
            ("$choice.z.1", 5),
            ("$left", 1),
            ("$zero", 1),
        ],
        0,
        None,
        "a row of every kind of term",
    );
    assert_eq!(row.axes(), ["y", "", "", "x", "", "", ""]);
    assert_eq!(row.edges(), ["", "", "top", "", "", "left", ""]);
}
