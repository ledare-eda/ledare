// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row's variables read as points and as the cell's edges; and what a
//! conflict's text reads of it, a choice's binary's option, its excess and
//! the rows that it shows: each held to values recorded from metric.py,
//! which reads them on the caller's side, so that a change that moves one
//! reads a conflict otherwise than its text does; and the first binary
//! that its text reads without its option's number, by metric.py's rule.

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
        parts: Vec::new(),
        sites: None,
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

#[test]
fn a_conflict_whose_text_cant_be_written_says_why() {
    // As metric.py's `Conflict.unwritable` answers: the excess that its
    // factors add up to, in nm, at the least past a float's range in um and
    // a nm short of it; a factor of 10^4300, more than 4300 digits, and one
    // short of it; the excess first, as the text's head says it before its
    // rows; and none where the text says neither, without factors, stopped,
    // choosing or off the grid.
    let past = past_float();
    let conflict = |factors: Vec<BigInt>, lowers: &[i64]| Conflict {
        rows: lowers
            .iter()
            .map(|&lower| Row::new(&[("a", 1)], lower, None, "r"))
            .collect(),
        grid: 1,
        factors: Some(factors),
        of: 2,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    let excess = "a conflict's factors add up to an excess past a float's range in um, in \
                  which its text says it";
    assert_eq!(
        conflict(vec![past.clone()], &[1]).unwritable().as_deref(),
        Some(excess)
    );
    assert_eq!(
        conflict(vec![-past.clone()], &[1]).unwritable().as_deref(),
        None,
        "a negative factor takes the row's upper bound, none, so 0"
    );
    assert_eq!(conflict(vec![&past - 1], &[1]).unwritable(), None);
    let digits = BigInt::from(10).pow(4300);
    assert_eq!(
        conflict(vec![BigInt::from(1), digits.clone()], &[1, 0])
            .unwritable()
            .as_deref(),
        Some("a conflict's factor 1: more than the 4300 digits that a factor may have")
    );
    assert_eq!(
        conflict(vec![BigInt::from(1), -digits.clone()], &[1, 0])
            .unwritable()
            .as_deref(),
        Some("a conflict's factor 1: more than the 4300 digits that a factor may have")
    );
    assert_eq!(
        conflict(vec![BigInt::from(1), &digits - 1], &[1, 0]).unwritable(),
        None
    );
    assert_eq!(
        conflict(vec![digits.clone()], &[1]).unwritable().as_deref(),
        Some(excess)
    );
    let mut said_nothing = conflict(vec![digits.clone()], &[1]);
    said_nothing.stopped = "stopped".into();
    assert_eq!(said_nothing.unwritable(), None);
    for (off_grid, chooses) in [(true, false), (false, true)] {
        let mut neither = conflict(vec![digits.clone()], &[1]);
        (neither.off_grid, neither.chooses) = (off_grid, chooses);
        assert_eq!(neither.unwritable(), None);
    }
    let mut unfactored = conflict(vec![digits], &[1]);
    unfactored.factors = None;
    assert_eq!(unfactored.unwritable(), None);
}

#[test]
fn a_choices_binary_that_the_text_reads_without_its_number_is_found() {
    // The text reads, of a row of a choice's binaries alone, its first and
    // its last, and of a row of an option, its one binary (metric.py's
    // `_relation`); a row of two binaries among other terms is said whole,
    // and reads no option. So, of rows in that order, the unnumbered
    // binary found is the sum's last term, (1, 2), not its middle one,
    // which the text doesn't read, nor the first row's, among others; and
    // of an option's row, its one binary, (0, 1). A text cut short where
    // the narrowing stopped shows 30 rows (`SHOWN`), and reads none past.
    let conflict = |rows: Vec<Row>, stopped: &str| Conflict {
        rows,
        grid: 5,
        factors: None,
        of: 1,
        stopped: stopped.into(),
        off_grid: false,
        chooses: true,
        parts: Vec::new(),
        sites: None,
    };
    let unread = Row::new(
        &[("p.x", 1), ("$choice.v.x", 1), ("$choice.v.y", 1)],
        1,
        None,
        "r",
    );
    let sum = Row::new(
        &[("$choice.v.0", 1), ("$choice.v.x", 1), ("$choice.v.z", 1)],
        1,
        None,
        "one of v",
    );
    assert_eq!(
        conflict(vec![unread.clone(), sum.clone()], "").unnumbered(),
        Some((1, 2))
    );
    let option = Row::new(
        &[("p.x", 1), ("$choice.w.x", -5), ("q.x", -1)],
        0,
        None,
        "w",
    );
    assert_eq!(conflict(vec![option, sum], "").unnumbered(), Some((0, 1)));
    let numbered = Row::new(
        &[("$choice.v.0", 1), ("$choice.v.1", 1)],
        1,
        None,
        "one of v",
    );
    assert_eq!(
        conflict(vec![numbered.clone(), unread], "").unnumbered(),
        None
    );
    let mut rows = vec![numbered; SHOWN];
    rows.push(Row::new(&[("$choice.v.x", 1)], 1, None, "past"));
    assert_eq!(conflict(rows.clone(), "the budget").unnumbered(), None);
    assert_eq!(conflict(rows, "").unnumbered(), Some((SHOWN, 0)));
}

#[test]
fn a_rows_literal_enforces_it_at_its_binarys_value() {
    // Without a literal a row is enforced wherever its variables stand; with
    // one, where its binary is 1, or 0 where negated.
    let plain = Row::new(&[("x", 1)], 1, None, "x past 1");
    assert_eq!(plain.enforcement, None);
    assert!(plain.is_enforced(|_| unreachable!("no literal's variable")));
    let row = plain.clone().with_enforcement("$site.s.a", false);
    assert_eq!(row.enforcement, Some(("$site.s.a".to_string(), false)));
    assert!(row.is_enforced(|v| i128::from(v == "$site.s.a")));
    assert!(!row.is_enforced(|_| 0));
    let negated = plain.with_enforcement(format!("{SITE}s.a"), true);
    assert!(negated.is_enforced(|_| 0));
    assert!(!negated.is_enforced(|_| 1));
}

#[test]
fn a_row_is_of_the_parts_that_list_its_literals_binary() {
    // A site's part lists its binary: a row of p.x that the binary
    // enforces is of it and of p's; without the literal, of p's alone.
    let parts = Parts {
        levels: vec![vec![
            Part {
                name: "site s".into(),
                members: vec!["$site.s.a".into()],
            },
            Part {
                name: "p".into(),
                members: vec!["p".into()],
            },
        ]],
    };
    let members = parts.members();
    let row = Row::new(&[("p.x", 1)], 0, None, "p past 0");
    assert_eq!(members[0].of_row(&row), [1]);
    assert_eq!(
        members[0].of_row(&row.with_enforcement("$site.s.a", false)),
        [0, 1]
    );
}

#[test]
fn a_sites_binary_is_its_sites_point_and_an_alternatives_conflict_is_read_as_its_own() {
    // A site's binary is of the parts that list the site; the sites' own
    // binaries and other variables of the lowering's own are none's.
    assert_eq!(point_of("$site.s.0"), ("s", ""));
    assert_eq!(point_of("$site.top.left.11"), ("top.left", ""));
    assert_eq!(point_of("$site.$both.0"), ("$site.$both.0", ""));
    assert_eq!(point_of("$site.s.x"), ("$site.s.x", ""));
    let parts = Parts {
        levels: vec![vec![
            Part {
                name: "frame".into(),
                members: vec!["s".into()],
            },
            Part {
                name: "other".into(),
                members: vec!["t".into()],
            },
        ]],
    };
    let members = parts.members();
    let enforced = Row::new(&[("a.x", 1)], 0, None, "r").with_enforcement("$site.s.1", false);
    assert_eq!(members[0].of_row(&enforced), [0]);
    // An alternative's conflict that its text can't write is the whole's.
    let past = past_float();
    let unwritable = Conflict {
        rows: vec![Row::new(&[("a", 1)], 1, None, "r")],
        grid: 1,
        factors: Some(vec![past]),
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    let fine = Conflict {
        factors: None,
        ..unwritable.clone()
    };
    assert!(unwritable.unwritable().is_some());
    assert!(fine.unwritable().is_none());
    let whole = Conflict {
        sites: Some(Box::new(SiteConflict {
            site: "s".into(),
            sites: vec!["s".into()],
            alternatives: vec![AlternativeConflict {
                alternative: "a".into(),
                excluded: String::new(),
                conflict: Some(unwritable.clone()),
            }],
        })),
        ..fine
    };
    assert_eq!(whole.unwritable(), unwritable.unwritable());
    assert_eq!(whole.branches().map(|(a, _)| a).collect::<Vec<_>>(), ["a"]);
}
