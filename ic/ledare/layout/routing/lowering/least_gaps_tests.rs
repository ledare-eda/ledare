//! The gaps that the statements hold equal as least_gaps.py's
//! `stated_alike` gives them, each answer the Python's from a scratch run
//! on the hand-written rows in one frame, three of them: two gaps held
//! equal, two statements of them in either order, and a gap upside down
//! and one of rows that aren't adjacent, refused; and none without native
//! rows. A room's gap past the 64 bits in which its message holds it,
//! refused on both sides of the boundary; the rooms themselves are the
//! passes' tests'.

#[path = "request_testing.rs"]
mod request_testing;

use placed_rust_proto::ledare::rows as placed;
use request_testing::{first, one_frame, rect, request};
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};

use super::*;

fn alike(gaps: &[(&str, &str)], why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::Alike(Box::new(Alike {
            gaps: gaps
                .iter()
                .map(|(upper, lower)| AlikeGap {
                    upper: upper.to_string(),
                    lower: lower.to_string(),
                    ..Default::default()
                })
                .collect(),
            why: why.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn alike_text(found: Result<Vec<Vec<usize>>, String>) -> String {
    match found {
        Ok(found) => found
            .iter()
            .map(|gaps| {
                gaps.iter()
                    .map(|k| k.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
            .join("; "),
        Err(refused) => format!("refused: {refused}"),
    }
}

#[test]
fn the_gaps_held_equal_are_by_their_places_among_the_rows_gaps() {
    let mut rows = one_frame();
    rows.rows.push(placed::Row {
        name: "lower".into(),
        offset: -3000,
        envelope: buffa::MessageField::some(rect(-500, -3000, 500, -2100)),
        ..Default::default()
    });
    rows.least.push(0);
    rows.stated.push(placed::Gap {
        gap: Some(placed::__buffa::oneof::gap::Gap::Nm(0)),
        ..Default::default()
    });
    let cases: [&[Statement]; 4] = [
        &[alike(&[("upper", "cc"), ("cc", "lower")], "images")],
        &[
            alike(&[("cc", "lower"), ("upper", "cc")], "reversed"),
            alike(&[("upper", "cc"), ("cc", "lower")], "again"),
        ],
        &[alike(&[("upper", "cc"), ("cc", "upper")], "upside down")],
        &[alike(
            &[("upper", "cc"), ("upper", "lower")],
            "not adjacent",
        )],
    ];
    for (stated, expected) in cases.iter().zip(EXPECTED_ALIKE) {
        let mut m = first("sky130A");
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = rows.clone();
        m.stated.extend(stated.iter().cloned());
        let req = request(&m);
        assert_eq!(
            alike_text(stated_alike(req.placed.native_rows.as_ref(), &req.stated)),
            expected
        );
    }
    let req = request(&first("sky130A"));
    assert_eq!(stated_alike(None, &req.stated), Ok(Vec::new()));
}

// The Python's answers.
const EXPECTED_ALIKE: [&str; 4] = [
    "0,1",
    "1,0; 0,1",
    "refused: alike(('upper', 'cc'), ('cc', 'upper'), why='upside down'): cc and upper aren't two adjacent rows of one frame, the first above the second",
    "refused: alike(('upper', 'cc'), ('upper', 'lower'), why='not adjacent'): upper and lower aren't two adjacent rows of one frame, the first above the second",
];

#[test]
fn a_rooms_gap_past_64_bits_is_refused() {
    assert_eq!(
        gap_held("upper to lower", i128::from(i64::MAX)),
        Ok(i64::MAX)
    );
    assert_eq!(
        gap_held("upper to lower", i128::from(i64::MIN)),
        Ok(i64::MIN)
    );
    for value in [i128::from(i64::MAX) + 1, i128::from(i64::MIN) - 1] {
        assert_eq!(
            gap_held("upper to lower", value),
            Err(Failed::Layout(format!(
                "the gap upper to lower: {value} nm, past the 64 bits in which its message \
                 holds it"
            )))
        );
    }
}
