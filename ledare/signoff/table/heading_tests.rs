// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn line(rating: Rating, resting: &str) -> Line {
    Line {
        check: "DRC".into(),
        rating: rating.into(),
        resting: resting.into(),
        ..Line::default()
    }
}

fn of(pdk: &str, lines: &[Line], part: &str) -> String {
    heading(pdk, part, &summary(lines).0)
}

/// table_test.py's "a heading counts each rating": the block's ratings, in
/// the user's order, then, after a semicolon, what Ledare can't check yet,
/// each only where a line is of it, and no count of what isn't listed;
/// estimate counts stay inside OK, Not OK and Not followed.
#[test]
fn a_heading_counts_each_rating() {
    use Rating::{NOT_FOLLOWED, NOT_OK, OK, UNCHECKED, UNSUPPORTED};
    let cases: &[(&[Rating], &str)] = &[
        (
            &[OK, OK, UNCHECKED, NOT_OK, UNSUPPORTED, UNSUPPORTED],
            "2 OK, 1 Unchecked, 1 Not OK; 2 Unsupported",
        ),
        (
            &[OK, OK, UNCHECKED, NOT_FOLLOWED, UNSUPPORTED],
            "2 OK, 1 Unchecked, 1 Not followed; 1 Unsupported",
        ),
        // A count of 0 isn't listed.
        (&[OK, NOT_OK, UNSUPPORTED], "1 OK, 1 Not OK; 1 Unsupported"),
        (&[UNCHECKED, UNSUPPORTED], "1 Unchecked; 1 Unsupported"),
        // None Unsupported: no semicolon.
        (&[NOT_OK, OK], "1 OK, 1 Not OK"),
        (&[NOT_FOLLOWED, OK, NOT_FOLLOWED], "1 OK, 2 Not followed"),
        (&[UNCHECKED, UNCHECKED], "2 Unchecked"),
        // What the table doesn't list, and ungraded Note observations, aren't counted.
        (&[OK, crate::words::UNLISTED, Rating::NOTE], "1 OK"),
    ];
    for (ratings, text) in cases {
        let lines: Vec<Line> = ratings.iter().map(|&r| line(r, "")).collect();
        assert_eq!(of("gf180mcuD", &lines, ""), format!("## gf180mcuD: {text}"));
    }
    let lines = [
        line(OK, ""),
        line(NOT_FOLLOWED, "against the PDK package's rough estimate"),
        line(
            NOT_FOLLOWED,
            "non-minimum size against the PDK package's rough estimate",
        ),
        line(NOT_FOLLOWED, ""),
    ];
    assert_eq!(
        of("sky130A", &lines, "guidelines"),
        "## sky130A guidelines: 1 OK, 3 Not followed (2 against the PDK package's estimates)"
    );
}

#[test]
fn a_heading_counts_transients_against_the_block_s_own_figure() {
    use Rating::{NOT_OK, OK, UNCHECKED};
    let lines = [
        line(
            OK,
            "V_GB against the PDK package's rough estimate; transients against the block's own figure",
        ),
        line(OK, "transients against the block's own figure"),
        line(NOT_OK, "against the PDK package's estimate"),
        line(UNCHECKED, "against the PDK package's estimate"),
    ];
    let (words, counts) = summary(&lines);
    assert_eq!(
        words,
        "2 OK (1 against the PDK package's estimate, 2 with transients against the block's own \
         figure), 1 Unchecked, 1 Not OK (1 against the PDK package's estimate)"
    );
    assert_eq!(counts.len(), 3);
    assert_eq!(counts[0].rating, OK);
    assert_eq!(counts[0].lines, 2);
    assert_eq!(counts[0].against_estimates, 1);
    assert_eq!(counts[0].own_transients, 2);
    // Counted, though the words of Unchecked don't say so.
    assert_eq!(counts[1].against_estimates, 1);
    assert_eq!(heading("sky130A", "rules", ""), "## sky130A rules");
}

#[test]
fn what_a_line_s_rating_rests_on_is_marked() {
    let mut own = line(
        Rating::OK,
        "against the block's own figure, in place of the PDK package's estimate",
    );
    marked(&mut own);
    assert!(!own.against_estimate && !own.own_transients && own.rests_on_figure);
    let mut transients = line(Rating::OK, "transients against the block's own figure");
    marked(&mut transients);
    // Its words hold "against the block's own figure" too, as table.py's
    // `_rests` reads them.
    assert!(
        !transients.against_estimate && transients.own_transients && transients.rests_on_figure
    );
    let mut rough = line(Rating::OK, "against the PDK package's rough estimate");
    marked(&mut rough);
    assert!(rough.against_estimate && rough.rests_on_figure);
}
