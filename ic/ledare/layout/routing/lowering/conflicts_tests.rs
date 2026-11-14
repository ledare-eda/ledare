//! A row's variables read as points and as the cell's edges, each as
//! metric.py reads them, from a scratch run of it when the crate `metric`
//! held them; and what a conflict's text reads of it, a choice's binary's
//! option, its excess and the rows that it shows, each metric.py's in a
//! scratch run.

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

#[test]
fn a_choices_binary_ends_with_its_options_digits_or_none() {
    let option = |digits: String| format!("$choice.v.{digits}");
    let names = [
        "$choice.v.0".to_string(),
        "$choice.v.007".into(),
        "$choice.v.x".into(),
        "$choice.v.".into(),
        "v".into(),
        "12".into(),
        // Digits that `int()` reads but the lowering never writes.
        "$choice.v.\u{661}".into(),
        "$choice.v.+1".into(),
        "$choice.v. 1".into(),
        "$choice.v.1_0".into(),
        // At the bounds of what `int()` reads and `str()` writes of its
        // number from 1.
        option("0".repeat(4300)),
        option("0".repeat(4301)),
        option("9".repeat(4300)),
        option(format!("0{}", "9".repeat(4299))),
        option(format!("1{}", "0".repeat(4299))),
        option("9".repeat(4299)),
    ];
    let options: Vec<Option<usize>> = names
        .iter()
        .map(|n| option_number(n).map(str::len))
        .collect();
    assert_eq!(
        options,
        [
            Some(1),
            Some(3),
            None,
            None,
            None,
            Some(2),
            None,
            None,
            None,
            None,
            Some(4300),
            None,
            None,
            Some(4300),
            Some(4300),
            Some(4299),
        ]
    );
    assert_eq!(option_number("$choice.v.007"), Some("007"));
}

#[test]
fn a_conflicts_excess_and_the_rows_that_its_text_shows() {
    let rows: Vec<Row> = [
        (1, Some(1)),
        (2, None),
        (0, Some(3)),
        (7, None),
        (7, Some(5)),
    ]
    .iter()
    .map(|&(lower, upper)| Row::new(&[("a", 1)], lower, upper, "r"))
    .collect();
    let mut conflict = Conflict {
        rows,
        grid: 5,
        factors: Some([1, 2, -3, -4, 0].map(BigInt::from).to_vec()),
        of: 9,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
    };
    // Each lower bound where its factor is positive, and each upper, or 0
    // for none, where it isn't.
    assert_eq!(conflict.excess(), BigInt::from(-4));
    assert_eq!(conflict.shown(), 5);
    conflict.factors = None;
    assert_eq!(conflict.excess(), BigInt::from(0));
    conflict.stopped = "stopped".into();
    assert_eq!(conflict.shown(), 30);
}
