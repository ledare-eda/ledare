//! The gaps that the statements hold equal as least_gaps.py's
//! `stated_alike` gives them, each answer the Python's from a scratch run
//! on the hand-written rows in one frame, three of them: two gaps held
//! equal, two statements of them in either order, and a gap upside down
//! and one of rows that aren't adjacent, refused; and none without native
//! rows. A room's gap past the 64 bits in which its message holds it,
//! refused on both sides of the boundary; the rooms themselves are the
//! passes' tests'. And a conflict whose text can't be written, which the
//! room's search meets on a chain of relations that can't hold, of rows
//! stacked and of frames side by side: raised, which ends the lowering, as
//! room_of_test.py's `UnwritableTest` holds the Python's.

#[path = "request_testing.rs"]
mod request_testing;

use exact::Ordered;
use metric::Native;
use num_bigint::BigInt;
use placed_rust_proto::ledare::rows as placed;
use request_testing::{descriptor, first, frames_request, frames_rows, one_frame, rect, request};
use spacings::Asked;
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};
use tech::Tech;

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

// A chain of relations that can't hold, each of them needed
// (room_of_test.py's): v0 at least 1 nm; each next v at least K / (K + 1)
// of the one before, (K + 1) v[i + 1] = K v[i] + s[i] with s[i] at least
// 0; and v35 at most 0. The sum that cancels every variable takes v0's row
// K^35 times, link i's K^(34 - i) (K + 1)^i, s[i]'s as link i's and v35's
// (K + 1)^35: it says 0 >= K^35 nm, as v0's row alone is bound by more
// than 0. That excess, 10^315 nm, is past `past_float`, so its text can't
// be written.
const K: i64 = 1_000_000_000;
const LINKS: usize = 35;
const UNWRITABLE: &str = "a conflict's factors add up to an excess past a float's range in um, \
                          in which its text says it";

/// `b >= a + distance` of the chain's, which holds 64 bits.
fn difference(constraints: &mut Constraints<Native>, a: &str, b: &str, distance: i128, why: &str) {
    constraints
        .add(a, b, distance, why, &[], "")
        .expect("a difference of 64 bits");
}

/// The chain on a grid of 1 nm, with `pinned` where they stand.
fn chained(pinned: &[(&str, i64)]) -> Constraints<Native> {
    let mut constraints = Constraints::new(1, pinned, Native);
    difference(&mut constraints, "$zero", "v0", 1, "v0 at least 1 nm");
    for i in 0..LINKS {
        let s = format!("s{i}");
        difference(&mut constraints, "$zero", &s, 0, &format!("{s} at least 0"));
        constraints
            .summed(
                &[
                    (format!("v{}", i + 1), K + 1),
                    (format!("v{i}"), -K),
                    (s, -1),
                ],
                0,
                &format!("link {i}"),
                &[],
            )
            .expect("a row of 64 bits");
    }
    let last = format!("v{LINKS}");
    difference(
        &mut constraints,
        &last,
        "$zero",
        0,
        &format!("{last} at most 0"),
    );
    constraints
}

/// The room's search (`lowest_room`) of the chain on `placed`, its rows and
/// frames pinned where they stand, as a lowering's constraints pin them,
/// with no accesses' bounds.
fn searched(placed: &Rows) -> Result<Option<Room>, Failed> {
    let mut pinned: Vec<(String, i64)> = placed
        .rows
        .iter()
        .map(|r| (format!("$row.{}", r.name), r.offset))
        .collect();
    pinned.extend(
        placed
            .frames
            .iter()
            .map(|f| (format!("$frame.{}", f.name), f.offset)),
    );
    let pinned: Vec<(&str, i64)> = pinned.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let constraints = chained(&pinned);
    let tech = Tech::new(descriptor("sky130A")).expect("the rules");
    let graph = request_testing::graph::Graph::default();
    let (nodes, shape_rows, shape_frames, rows_at) = (
        Ordered::new(),
        Ordered::new(),
        Ordered::new(),
        Ordered::new(),
    );
    let spaced = Asked::default();
    let made = Made {
        constraints: &constraints,
        given: constraints.added().len(),
        lanes: Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: Ordered::new(),
            access_choice: Ordered::new(),
            placed_shapes: &[],
            placed_terminals: Ordered::new(),
            drawn_by_layer: Ordered::new(),
            default_space: 0,
            spaced: &spaced,
            shape_rows: &shape_rows,
            shape_frames: &shape_frames,
            rows_at: &rows_at,
        },
    };
    lowest_room(&made, placed, false, &[])
}

#[test]
fn the_chains_conflict_cant_be_written() {
    let mut constraints = chained(&[]);
    constraints.check_differences().expect("no cycle");
    let conflict = constraints.metric_of().conflict().expect("a conflict");
    assert_eq!(conflict.rows.len(), 2 * LINKS + 2);
    let excess = BigInt::from(K).pow(u32::try_from(LINKS).expect("a few links"));
    assert_eq!(conflict.excess(), excess);
    assert!(excess >= conflicts::past_float());
    assert_eq!(conflict.unwritable().as_deref(), Some(UNWRITABLE));
    assert_eq!(Error::of(conflict), Error::Unwritable(UNWRITABLE.into()));
}

#[test]
fn the_rooms_search_ends_at_a_conflict_whose_text_cant_be_written() {
    // Of rows stacked and of frames side by side, the search's solve meets
    // it, which the search doesn't go on from (`unsolved`), where a refusal
    // of the solve's gives no room: raised, as a work limit is.
    let mut stacked = first("sky130A");
    *stacked
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = one_frame();
    for m in [stacked, frames_request(frames_rows())] {
        let req = request(&m);
        let placed = req.placed.native_rows.as_ref().expect("native rows");
        assert_eq!(
            searched(placed),
            Err(Failed::Metric(Error::Unwritable(UNWRITABLE.into()))),
            "{} frames",
            placed.frames.len()
        );
    }
    // Where the accesses' bounds meet it, raised too.
    assert_eq!(
        unbounded(
            graph_rows::Error::Constraint(Error::Unwritable(UNWRITABLE.into())),
            false
        ),
        Err(Failed::Metric(Error::Unwritable(UNWRITABLE.into())))
    );
}
