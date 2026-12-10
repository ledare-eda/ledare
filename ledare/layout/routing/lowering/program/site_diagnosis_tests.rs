// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Resolving an alternative's binaries in a site's rows (`resolved`), and
//! the orbits that a conflict implicates (`implicated`).

use super::*;

fn row(terms: &[(&str, i64)], lower: i64, upper: Option<i64>, reason: &str) -> Row {
    Row::new(terms, lower, upper, reason)
}

fn values(set: &[(&str, i64)]) -> HashMap<String, i64> {
    set.iter().map(|&(n, v)| (n.to_string(), v)).collect()
}

#[test]
fn resolving_drops_rows_whose_literal_is_false_and_holds_those_whose_literal_is_true() {
    let taken = values(&[("$site.s.0", 1), ("$site.s.1", 0)]);
    let rows = vec![
        row(&[("a.x", 1)], 5, None, "of the taken alternative")
            .with_enforcement("$site.s.0", false),
        row(&[("a.x", 1)], 9, None, "of the other alternative")
            .with_enforcement("$site.s.1", false),
        row(&[("b.x", 1)], 0, Some(0), "b at 0 where s.1 isn't drawn")
            .with_enforcement("$site.s.1", true),
        row(&[("c.x", 1)], 0, None, "of no site"),
    ];
    let Resolved::Rows(branch) = resolved(&rows, &taken, 5, rows.len()) else {
        panic!("no row of no terms is contradicted");
    };
    let reasons: Vec<&str> = branch.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "of the taken alternative",
            "b at 0 where s.1 isn't drawn",
            "of no site"
        ]
    );
    assert!(branch.rows.iter().all(|r| r.enforcement.is_none()));
    assert!(branch.changed(&branch.rows[0]));
    assert!(branch.changed(&branch.rows[1]));
    assert!(!branch.changed(&branch.rows[2]));
}

#[test]
fn resolving_takes_binaries_into_the_bounds_and_drops_rows_that_hold_of_no_terms() {
    let taken = values(&[("$site.s.0", 1), ("$site.s.1", 0)]);
    let rows = vec![
        // One of the site's alternatives: 1 == 1 holds, of no terms.
        row(
            &[("$site.s.0", 1), ("$site.s.1", 1)],
            1,
            Some(1),
            "one of s's",
        ),
        // x - 400 g >= 0, g = 1: x >= 400.
        row(&[("x", 1), ("$site.s.0", -400)], 0, None, "x when drawn"),
    ];
    let Resolved::Rows(branch) = resolved(&rows, &taken, 5, rows.len()) else {
        panic!("every row of no terms holds");
    };
    assert_eq!(branch.rows.len(), 1);
    assert_eq!(branch.rows[0].terms, [("x".to_string(), 1)]);
    assert_eq!((branch.rows[0].lower, branch.rows[0].upper), (400, None));
}

#[test]
fn a_row_that_the_binaries_contradict_outright_is_the_alternatives_conflict() {
    // The alternative ruled out by its geometry, taken: 1 == 0 can't hold,
    // which no narrowing is asked of.
    let taken = values(&[("$site.s.0", 1), ("$site.s.1", 0)]);
    let dead = Row {
        source: conflicts::SITE_GEOMETRY.into(),
        ..row(
            &[("$site.s.0", 1)],
            0,
            Some(0),
            "site s's alternative a: why",
        )
    };
    let rows = vec![row(&[("y", 1)], 0, None, "first"), dead.clone()];
    let Resolved::Contradicted(conflict) = resolved(&rows, &taken, 5, 7) else {
        panic!("a contradiction");
    };
    assert_eq!(conflict.rows, [dead]);
    assert_eq!(conflict.of, 7);
    assert!(conflict.chooses);
    assert_eq!(conflict.factors, None);
}

#[test]
fn a_row_of_no_terms_left_under_a_literal_of_another_site_stays_for_the_solver() {
    let taken = values(&[("$site.s.0", 1)]);
    let rows =
        vec![row(&[("$site.s.0", 1)], 0, Some(0), "both").with_enforcement("$site.t.1", false)];
    let Resolved::Rows(branch) = resolved(&rows, &taken, 5, 1) else {
        panic!("held only where t's binary is 1");
    };
    assert_eq!(branch.rows.len(), 1);
    assert!(branch.rows[0].terms.is_empty());
    assert_eq!(
        branch.rows[0].enforcement,
        Some(("$site.t.1".to_string(), false))
    );
}

#[test]
fn a_sites_binaries_are_its_point_and_its_own_binaries_none() {
    assert_eq!(site_of("$site.s.0"), Some("s"));
    assert_eq!(site_of("$site.a.b.12"), Some("a.b"));
    assert_eq!(site_of("$site.$both.3"), None);
    assert_eq!(site_of("$site.s.x"), None);
    assert_eq!(site_of("$site..0"), None);
    assert_eq!(site_of("$row.s.0"), None);
    assert_eq!(conflicts::point_of("$site.s.0"), ("s", ""));
    let own: HashSet<&str> = HashSet::from(["s"]);
    assert!(names_own(
        &row(&[("x", 1)], 0, None, "r").with_enforcement("$site.s.1", true),
        &own
    ));
    assert!(names_own(
        &Row {
            names: vec!["s".into()],
            ..row(&[("x", 1)], 0, None, "r")
        },
        &own
    ));
    assert!(!names_own(&row(&[("$site.t.0", 1)], 0, None, "r"), &own));
}

#[test]
fn a_slice_keeps_a_row_only_where_the_narrowing_kept_every_part_of_it() {
    // Part a kept and b dropped: a row of a alone and a row of no part
    // stay; a row of a and b goes, as the native narrowing drops a row with
    // any of its parts; a row of the diagnosed site stays whatever its parts.
    let parts = conflicts::Parts {
        levels: vec![vec![
            conflicts::Part {
                name: "a".into(),
                members: vec!["ia".into()],
            },
            conflicts::Part {
                name: "b".into(),
                members: vec!["ib".into(), "s".into()],
            },
        ]],
    };
    let named = |reason: &str, names: &[&str]| Row {
        names: names.iter().map(|n| n.to_string()).collect(),
        ..row(&[("x", 1)], 0, None, reason)
    };
    let rows = vec![
        named("of a", &["ia"]),
        named("of a and b", &["ia", "ib"]),
        named("of b", &["ib"]),
        named("of none", &[]),
        row(&[("$site.s.0", 1)], 0, None, "of the site"),
    ];
    let conflict = Conflict {
        rows: Vec::new(),
        grid: 5,
        factors: None,
        of: 5,
        stopped: String::new(),
        off_grid: false,
        chooses: true,
        parts: vec![conflicts::KeptParts {
            kept: vec!["a".into()],
            needed: true,
        }],
        sites: None,
    };
    let mut untraced = traces::Untraced;
    let solver = traces::Recorder::limited(metric::Native, metric::Limits::DEFAULT, &mut untraced)
        .parted(&parts);
    let own: HashSet<&str> = HashSet::from(["s"]);
    let kept: Vec<String> = slice(&rows, &conflict, &own, &solver)
        .into_iter()
        .map(|r| r.reason)
        .collect();
    assert_eq!(kept, ["of a", "of none", "of the site"]);
    // Where the narrowing narrowed by no part, every row.
    let unparted = Conflict {
        parts: Vec::new(),
        ..conflict
    };
    assert_eq!(slice(&rows, &unparted, &own, &solver).len(), rows.len());
}
