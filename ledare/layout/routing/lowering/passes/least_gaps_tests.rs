// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The gaps that the statements hold equal as `stated_alike` gives them,
//! each answer recorded, on the hand-written rows in one frame, three of
//! them: two gaps held equal, two statements of them in either order, and
//! a gap upside down and one of rows that aren't adjacent, refused; and
//! none without native rows. A room's gap past the 64 bits in which its
//! message holds it, refused on both sides of the boundary; the rooms
//! themselves are the passes' tests'. And the search's refusals, each of
//! rows stacked and of frames side by side, which end it, in their words,
//! where it went on to no room (decisions/routing.md, "A room's
//! search and its builds go on only past a conflict of the constraints,
//! ..."): a conflict whose text can't be written, which its solve meets on
//! a chain of relations that can't hold (what the caller's side said of it
//! went with room_of_test.py's `UnwritableTest`); a difference that
//! freeing the rows takes past 64 bits; and an access's bound that can't be
//! made; each beside a conflict that the same step goes on past, as
//! before.

#[path = "../testing/request_testing.rs"]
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
    // With no native rows there are no gaps between rows for a statement to
    // hold equal: an alike that the rows above refuse, upside down, holds
    // none and is refused by none, as the room isn't the rows'.
    let mut m = first("sky130A");
    m.placed.get_or_insert_default().native_rows = buffa::MessageField::none();
    m.stated.extend(cases[2].iter().cloned());
    let req = request(&m);
    assert!(req.placed.native_rows.is_none());
    assert!(req.stated.iter().any(|s| matches!(s, Stated::Alike(_))));
    assert_eq!(
        stated_alike(req.placed.native_rows.as_ref(), &req.stated),
        Ok(Vec::new())
    );
}

// The recorded answers: each set's gaps by their places in
// `Rows.adjacent`, or the refusal's words.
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

// A chain of relations that can't hold, each of them needed: v0 at least
// 1 nm; each next v at least K / (K + 1) of the one before,
// (K + 1) v[i + 1] = K v[i] + s[i] with s[i] at least 0; and v35 at most
// 0. The sum that cancels every variable takes v0's row K^35 times, link
// i's K^(34 - i) (K + 1)^i, s[i]'s as link i's and v35's (K + 1)^35: it
// says 0 >= K^35 nm, as v0's row alone is bound by more than 0. That
// excess, 10^315 nm, is past `past_float`, so its text can't be written.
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
    let (nodes, shape_rows, shape_tops, shape_frames, pin_frames, rows_at) = (
        Ordered::new(),
        Ordered::new(),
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
            checked_pins: Ordered::new(),
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: Ordered::new(),
            spaced: &spaced,
            shape_rows: &shape_rows,
            shape_tops: &shape_tops,
            shape_frames: &shape_frames,
            pin_frames: &pin_frames,
            pin_rows: &pin_frames,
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
    assert_eq!(Error::of(conflict), Error::Refused(UNWRITABLE.into()));
}

#[test]
fn the_rooms_search_ends_at_a_conflict_whose_text_cant_be_written() {
    // Of rows stacked and of frames side by side, the search's solve meets
    // it, a refusal of the request, which the search doesn't go on past
    // (`unsolved`): raised, in its words, as a work limit is. The search's
    // solve that meets a conflict that can be written gives the room of
    // none with it (`rooms::no_gap_can_fix_three_inconsistent_relations`).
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
            Err(Failed::Metric(Error::Refused(UNWRITABLE.into()))),
            "{} frames",
            placed.frames.len()
        );
    }
    // Where the accesses' bounds meet it, raised too.
    assert_eq!(
        unbounded(
            graph_rows::Error::Constraint(Error::Refused(UNWRITABLE.into())),
            false
        ),
        Err(Failed::Metric(Error::Refused(UNWRITABLE.into())))
    );
}

#[test]
fn the_rooms_solve_answers_its_conflicts_and_ends_at_any_other_failure() {
    // What `unsolved` and `unbounded` give of each failure of the room's
    // solve and of its accesses' bounds, of rows stacked and of frames side
    // by side: a conflict, the room of none with it; what leaves the gaps
    // undetermined, the room of none that says why; native metal that
    // obstructs an access's lane, the room of none; and any other failure
    // raised, as it is (`Failed`), never no room. A row whose summed
    // coefficient is M+1 is refused, though each of its terms fits alone.
    let past = i128::from(i64::MAX) + 1;
    let error = constraints::row(
        vec![("a".into(), i128::from(i64::MAX)), ("a".into(), 1)],
        0,
        None,
        "sum",
        &[],
        "",
        "",
    )
    .expect_err("M+1 cannot be written");
    assert_eq!(
        error,
        Error::Refused(format!(
            "sum: a's coefficient {past}, past the 64 bits in which the solve holds a row"
        ))
    );
    let conflict = Conflict {
        rows: vec![metric::Row::new(&[("a", 1)], 1, None, "a at least 1")],
        grid: 5,
        factors: None,
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    let none = |framed: bool, conflict: Option<Conflict>, undetermined: Option<Undetermined>| {
        Ok(Some(Room {
            gaps: None,
            of: String::new(),
            conflict,
            frames: Vec::new(),
            framed,
            undetermined,
        }))
    };
    let faulty = "the metric solver failed: a test: a fault of the solver, not contradictory \
                  geometry";
    for framed in [false, true] {
        let answered = [
            (
                Error::of(conflict.clone()),
                none(framed, Some(conflict.clone()), None),
            ),
            (
                Error::held(metric::Held::OffGrid, "a off the grid"),
                none(framed, None, None),
            ),
            (
                Error::Unanchored(vec!["a".into()]),
                none(
                    framed,
                    None,
                    Some(Undetermined {
                        names: Some(vec!["a".into()]),
                    }),
                ),
            ),
            (
                Error::BoxDependent(vec!["a".into()]),
                none(framed, None, Some(Undetermined { names: None })),
            ),
        ];
        for (failure, room) in answered {
            assert_eq!(unsolved(failure.clone(), framed), room, "{failure:?}");
            assert_eq!(
                unbounded(graph_rows::Error::Constraint(failure.clone()), framed),
                room,
                "{failure:?}"
            );
        }
        for failure in [
            error.clone(),
            Error::Refused("a refusal of the request".into()),
            Error::Fault(faulty.into()),
            Error::WorkLimit(Box::new(metric::Limited {
                what: "the wire length".into(),
                limit: metric::Limit::Work(10.0),
                spent: Vec::new(),
            })),
            Error::OutOfBudget(Box::new(metric::Limited {
                what: String::new(),
                limit: metric::Limit::Budget(metric::BUDGET),
                spent: Vec::new(),
            })),
        ] {
            assert_eq!(
                unsolved(failure.clone(), framed),
                Err(Failed::Metric(failure.clone()))
            );
            assert_eq!(
                unbounded(graph_rows::Error::Constraint(failure.clone()), framed),
                Err(Failed::Metric(failure))
            );
        }
        assert_eq!(
            unbounded(graph_rows::Error::Geometry("a: obstructed".into()), framed),
            none(framed, None, None)
        );
        assert_eq!(
            unbounded(graph_rows::Error::Layout("a: refused".into()), framed),
            Err(Failed::Layout("a: refused".into()))
        );
        let rules = tech::Error::Rules("the rules' failure".into());
        assert_eq!(
            unbounded(graph_rows::Error::Rules(rules.clone()), framed),
            Err(Failed::Rules(rules))
        );
    }
}

// Rooms with independently derived minima, without a placed block or a
// recorded request. Envelopes and offsets are nm; constraint rows use 5 nm.
mod rooms {
    use super::*;
    use metric::{Conflict, Row};
    use placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap;

    /// Three small rows, with envelope gaps 240 and 160 nm. No tap reach
    /// limits how far these diagnostic rows may move.
    fn stack() -> Rows {
        decoded(stack_rows())
    }

    /// `stack`'s rows, as the request gives them.
    fn stack_rows() -> placed::Rows {
        let mut native = placed::Rows::default();
        for (name, offset, height) in [("upper", 700, 100), ("middle", 300, 160), ("lower", 0, 140)]
        {
            native.rows.push(placed::Row {
                name: name.into(),
                offset,
                envelope: buffa::MessageField::some(rect(0, offset, 100, offset + height)),
                ..Default::default()
            });
        }
        native.least = vec![400, 300];
        native.stated = vec![
            placed::Gap {
                gap: Some(Gap::Nm(240)),
                ..Default::default()
            },
            placed::Gap {
                gap: Some(Gap::AtLeast(160)),
                ..Default::default()
            },
        ];
        native
    }

    /// `stack`'s rows, each of frame F; and with `alone`, F standing alone,
    /// aligned at its bottom row, its envelope the rows'.
    fn of_frame(alone: bool) -> Rows {
        use placed_rust_proto::ledare::rows::__buffa::oneof::align::Align as Aligned;
        let mut native = stack_rows();
        for r in &mut native.rows {
            r.frame = "F".into();
        }
        if alone {
            let envelope = rect(0, 0, 100, 800);
            native.frames.push(placed::Frame {
                name: "F".into(),
                rows: vec!["upper".into(), "middle".into(), "lower".into()],
                envelope: buffa::MessageField::some(envelope.clone()),
                extent: buffa::MessageField::some(envelope),
                ..Default::default()
            });
            native.align = buffa::MessageField::some(placed::Align {
                align: Some(Aligned::Side(buffa::EnumValue::from(
                    placed::align::Side::BOTTOM,
                ))),
                ..Default::default()
            });
        }
        decoded(native)
    }

    fn decoded(native: placed::Rows) -> Rows {
        request(&frames_request(native))
            .placed
            .native_rows
            .expect("native rows")
    }

    /// Two frames of two rows, aligned at their tops. Metal extends 500 nm
    /// below the left bottom row and 100 nm below the right bottom row.
    fn frames() -> Rows {
        let mut native = frames_rows();
        native.shapes.clear();
        native.owners.clear();
        native.rows.clear();
        for (frame, x, bottom) in [("left", 0, -800), ("right", 1000, -400)] {
            let f = native
                .frames
                .iter_mut()
                .find(|f| f.name == frame)
                .expect("frame");
            f.rows = vec![format!("{frame}_top"), format!("{frame}_bottom")];
            f.envelope = buffa::MessageField::some(rect(x, bottom, x + 100, 50));
            f.extent = f.envelope.clone();
            f.shapes.clear();
            for (suffix, offset) in [("top", 0), ("bottom", -300)] {
                native.rows.push(placed::Row {
                    name: format!("{frame}_{suffix}"),
                    frame: frame.into(),
                    offset,
                    envelope: buffa::MessageField::some(rect(x, offset - 50, x + 100, offset + 50)),
                    ..Default::default()
                });
            }
        }
        native.least = vec![300, 300];
        native.stated = vec![
            placed::Gap {
                gap: Some(Gap::AtLeast(200)),
                ..Default::default()
            };
            2
        ];
        decoded(native)
    }

    fn constraints(native: &Rows) -> Constraints<Native> {
        let mut pins: Vec<(String, i64)> = native
            .rows
            .iter()
            .map(|r| (format!("$row.{}", r.name), r.offset))
            .collect();
        pins.extend(
            native
                .frames
                .iter()
                .map(|f| (format!("$frame.{}", f.name), f.offset)),
        );
        let pins: Vec<(&str, i64)> = pins.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        Constraints::new(5, &pins, Native)
    }

    /// No graph means no accesses to re-bound: only the visible constraints
    /// and the row/frame geometry contribute to these rooms.
    fn with_made<T>(c: &Constraints<Native>, run: impl FnOnce(&Made<'_, Native>) -> T) -> T {
        with_graph(c, &request_testing::graph::Graph::default(), run)
    }

    /// `with_made`, with the accesses of `graph` to bound again.
    fn with_graph<T>(
        c: &Constraints<Native>,
        graph: &request_testing::graph::Graph,
        run: impl FnOnce(&Made<'_, Native>) -> T,
    ) -> T {
        let tech = Tech::new(descriptor("sky130A")).expect("rules");
        let (nodes, shape_rows, shape_tops, shape_frames, pin_frames, rows_at) = (
            Ordered::new(),
            Ordered::new(),
            Ordered::new(),
            Ordered::new(),
            Ordered::new(),
            Ordered::new(),
        );
        let spaced = Asked::default();
        run(&Made {
            constraints: c,
            given: c.added().len(),
            lanes: Lanes {
                tech: &tech,
                graph,
                nodes: &nodes,
                caps: Ordered::new(),
                access_choice: Ordered::new(),
                placed_shapes: &[],
                placed_terminals: Ordered::new(),
                checked_pins: Ordered::new(),
                pin_orient_alts: Ordered::new(),
                drawn_by_layer: Ordered::new(),
                spaced: &spaced,
                shape_rows: &shape_rows,
                shape_tops: &shape_tops,
                shape_frames: &shape_frames,
                pin_frames: &pin_frames,
                pin_rows: &pin_frames,
                rows_at: &rows_at,
            },
        })
    }

    fn searched(c: &Constraints<Native>, native: &Rows, hold: bool, alike: &[Vec<usize>]) -> Room {
        with_made(c, |made| lowest_room(made, native, hold, alike))
            .expect("room search")
            .expect("a room diagnostic")
    }

    fn gaps(room: &Room) -> Vec<i64> {
        assert!(room.conflict.is_none() && room.undetermined.is_none());
        room.gaps
            .as_ref()
            .expect("recommended gaps")
            .iter()
            .map(|g| g.least)
            .collect()
    }

    fn conflict(terms: &[(&str, i64)]) -> Conflict {
        // The supplied diagnostic terms determine eligibility. Room
        // reconstruction uses its constraints, not this conflict's sum.
        Conflict {
            rows: vec![Row::new(terms, 1, None, "failed relation")],
            grid: 5,
            factors: None,
            of: 1,
            stopped: String::new(),
            off_grid: false,
            chooses: false,
            parts: Vec::new(),
            sites: None,
        }
    }

    #[test]
    fn a_room_is_offered_only_for_coordinates_or_cell_edges_that_gaps_can_move() {
        for framed in [false, true] {
            let native = if framed { frames() } else { stack() };
            let c = constraints(&native);
            for name in [
                "p.y", "$top", "$bottom", "p.x", "$left", "$right", "$row.y", "$row.x", "$frame.y",
            ] {
                let conf = conflict(&[(name, 1)]);
                // Without `bound_lines` (`allow_offsets = false`), `reported`
                // checks coordinate/edge axes alone: row/frame offsets carry no
                // axis, even if named x or y.
                let axis_eligible = matches!(name, "p.y" | "$top" | "$bottom")
                    || (framed && matches!(name, "p.x" | "$left" | "$right"));
                assert_eq!(
                    across_rows(&conf, framed),
                    axis_eligible,
                    "across_rows {name}, framed={framed}"
                );
                let found = with_made(&c, |made| reported(made, &native, &conf, &[], true))
                    .expect("diagnostic");
                assert_eq!(found.is_some(), axis_eligible, "{name}, framed={framed}");
                if let Some(room) = found {
                    assert_eq!(
                        gaps(&room),
                        if framed {
                            vec![200, 200]
                        } else {
                            vec![240, 160]
                        }
                    );
                }
                // With `bound_lines` (`allow_offsets = true`), `reported_for`
                // also offers a room when a conflict directly names `$row.*`, or
                // `$frame.*` in a framed layout.
                let with_offsets = with_made(&c, |made| {
                    reported_for(made, &native, &conf, &[], true, true)
                })
                .expect("diagnostic");
                let offset_eligible = axis_eligible
                    || name.starts_with("$row.")
                    || (framed && name.starts_with("$frame."));
                assert_eq!(
                    with_offsets.is_some(),
                    offset_eligible,
                    "allow_offsets {name}, framed={framed}"
                );
            }
        }
    }

    #[test]
    fn holding_the_pinned_gap_puts_extra_room_in_the_free_gap() {
        let native = stack();
        let mut c = constraints(&native);
        difference(
            &mut c,
            "$row.lower",
            "$row.upper",
            1700,
            "1000 more than placed",
        );
        let held = searched(&c, &native, true, &[]);
        let free = searched(&c, &native, false, &[]);
        // U>=1700, M>=300, U-M>=400. Held: U-M=400, hence
        // (U,M)=(1700,1300). Free: M is minimized after U, hence
        // (1700,300). Envelope gaps add the offset increments.
        assert_eq!(gaps(&held), [240, 1160]);
        assert!(held.widens());
        assert_eq!(gaps(&free), [1240, 160]);
        assert!(!free.widens());
        let reported_held = with_made(&c, |made| {
            reported(made, &native, &conflict(&[("p.y", 1)]), &[], true)
        })
        .expect("reported room")
        .expect("room");
        assert_eq!(reported_held, held);
        // When the failed lowering already had free gaps free (hold_pinned = false,
        // i.e. request.widen == true), reported skips holding pinned gaps and
        // frees them directly instead of widening only unrelated free gaps.
        let reported_free = with_made(&c, |made| {
            reported(made, &native, &conflict(&[("p.y", 1)]), &[], false)
        })
        .expect("reported room")
        .expect("room");
        assert_eq!(reported_free, free);
    }

    #[test]
    fn a_stacks_room_is_that_of_its_rows_as_one_frame() {
        // The rows where no frames stand are one frame, of no name, aligned
        // at its bottom row (`framing`), so their room is that of the same
        // rows as frame F alone, aligned at its bottom: the same least gaps,
        // held as in `holding_the_pinned_gap_puts_extra_room_in_the_free_gap`
        // or free, the frame's in F, the stack's of no frame whatever frame
        // its rows name, and of either no gap between frames. Only the
        // frame's room is framed.
        for hold in [false, true] {
            let rooms: Vec<Room> = [stack(), of_frame(false), of_frame(true)]
                .iter()
                .map(|native| {
                    let mut c = constraints(native);
                    difference(
                        &mut c,
                        "$row.lower",
                        "$row.upper",
                        1700,
                        "1000 more than placed",
                    );
                    searched(&c, native, hold, &[])
                })
                .collect();
            let expected = if hold { [240, 1160] } else { [1240, 160] };
            let frames: Vec<(Vec<i64>, Vec<&str>, bool, usize)> = rooms
                .iter()
                .map(|room| {
                    (
                        gaps(room),
                        room.gaps
                            .as_ref()
                            .expect("gaps")
                            .iter()
                            .map(|g| g.frame.as_str())
                            .collect(),
                        room.framed,
                        room.frames.len(),
                    )
                })
                .collect();
            assert_eq!(
                frames,
                [
                    (expected.to_vec(), vec!["", ""], false, 0),
                    (expected.to_vec(), vec!["", ""], false, 0),
                    (expected.to_vec(), vec!["F", "F"], true, 0),
                ],
                "hold={hold}"
            );
        }
    }

    #[test]
    fn a_stack_carrying_unused_frame_gaps_finds_its_room() {
        // Both decoders keep a request's frame gaps where no frames stand,
        // which nothing reads: the stack's room is what it is without them,
        // held or free, rather than a refusal of a gap of two frames that
        // aren't there.
        let mut native = stack_rows();
        native.frame_gaps = vec![placed::Gap {
            gap: Some(Gap::Nm(5)),
            ..Default::default()
        }];
        let carrying = decoded(native);
        for hold in [false, true] {
            let rooms: Vec<Vec<i64>> = [stack(), carrying.clone()]
                .iter()
                .map(|native| gaps(&searched(&constraints(native), native, hold, &[])))
                .collect();
            assert_eq!(rooms[0], rooms[1], "hold={hold}");
        }
    }

    #[test]
    fn span_is_minimized_before_the_bottom_up_row_ties() {
        let native = stack();
        let mut c = constraints(&native);
        c.reflected(
            "$row.upper",
            "$row.middle",
            3000,
            "upper plus middle",
            &[],
            &[],
            "",
        )
        .expect("sum on grid");
        let room = searched(&c, &native, false, &[]);
        // U+M=3000 and U-M>=400 imply U>=1700. Equality is
        // attained at M=1300: both move up 1000. Minimizing M first
        // would choose M=300,U=2700, an unnecessarily tall stack.
        assert_eq!(gaps(&room), [240, 1160]);
    }

    #[test]
    fn the_lowest_moved_frame_envelope_decides_the_room_span() {
        let native = frames();
        let mut c = constraints(&native);
        // Relative depth sum across the two top-aligned frames:
        // (left_top - left_bottom) + (right_top - right_bottom) == 1200.
        // At placement each span is 300 (left_top=0, left_bottom=-300;
        // right_top=0, right_bottom=-300), so downward moves l, r >= 0 sum
        // to 600. The bottom envelopes are (left_top - 800 - l) and
        // (right_top - 400 - r) with left_top == right_top, so the frame
        // span is max(800+l, 400+r) + top_above. With r = 600 - l this is
        // uniquely minimized at l = 100, r = 500, giving gaps [300, 700].
        // Ignoring span and minimizing the first frame's gap picks l=0, r=600
        // (span 1000); using row bottoms instead balances l=r=300 (span 1100).
        c.summed(
            &[
                ("$row.left_top".into(), 1),
                ("$row.left_bottom".into(), -1),
                ("$row.right_top".into(), 1),
                ("$row.right_bottom".into(), -1),
            ],
            1200,
            "600 more depth across both frames",
            &[],
        )
        .expect("sum on grid");
        let room = searched(&c, &native, false, &[]);
        assert_eq!(gaps(&room), [300, 700]);
        assert!(room.framed);
        assert_eq!(room.frames.len(), 1);
        assert_eq!((room.frames[0].placed, room.frames[0].least), (900, 900));

        // By contrast, an *absolute* sum `left_bottom + right_bottom == -1200`
        // keeps the first frame's bottom row (`left_bottom`) anchored at -300
        // (matching `row_places::frames_free` and `place_again`), forcing
        // `right_bottom == -900` and therefore gaps [200, 800].
        let mut abs = constraints(&native);
        abs.reflected(
            "$row.left_bottom",
            "$row.right_bottom",
            -1200,
            "absolute sum of bottom rows",
            &[],
            &[],
            "",
        )
        .expect("sum on grid");
        let abs_room = searched(&abs, &native, false, &[]);
        assert_eq!(gaps(&abs_room), [200, 800]);
    }

    /// What the room's search (`lowest_room`) gives of `c` on `native`, of
    /// rows stacked or of frames side by side, with `graph`'s accesses.
    fn search(
        c: &Constraints<Native>,
        native: &Rows,
        graph: &request_testing::graph::Graph,
    ) -> Result<Option<Room>, Failed> {
        with_graph(c, graph, |made| lowest_room(made, native, false, &[]))
    }

    /// The rows stacked, with a variable that the search frees,
    /// `$row.upper`, placed at 700 nm; or the frames side by side, with
    /// one, `$frame.right`, at 1000 nm.
    fn freed_one(framed: bool) -> (Rows, &'static str, i128) {
        if framed {
            (frames(), "$frame.right", 1000)
        } else {
            (stack(), "$row.upper", 700)
        }
    }

    #[test]
    fn freeing_the_rows_ends_the_search_at_a_difference_that_it_takes_past_64_bits() {
        // x at least d nm below the variable that the search frees, which
        // stands pinned at `at`: pinned, the difference holds d - at, as a
        // pinned variable is the origin at its value (`Constraints::add`);
        // freed, d. With d = 2^63 + 2, a multiple of the 5 nm grid, d - at
        // is held in 64 bits and d isn't: the relations are made pinned, and
        // freeing them (`freed`) refuses d, in its words, which the search
        // raises. A search that went on past it would give no room.
        let d = (1_i128 << 63) + 2;
        let empty = request_testing::graph::Graph::default();
        for framed in [false, true] {
            let (native, moved, at) = freed_one(framed);
            let mut c = constraints(&native);
            difference(&mut c, "x", moved, d, "x far below");
            assert!(constraints::in_64_bits(d - at) && !constraints::in_64_bits(d));
            assert_eq!(
                search(&c, &native, &empty),
                Err(Failed::Metric(Error::Refused(format!(
                    "x far below: {moved} - x >= {d} nm, past the 64 bits in which the solve \
                     holds a difference"
                )))),
                "framed={framed}"
            );
            // Beside it, freeing meets a conflict and gives no room, as
            // before: the freed variable pinned 3 nm past its place, where a
            // sum holds it alone, which holds pinned (at + 3 less its value,
            // 0, with no term left) and, freed, asks it to stand at at + 3,
            // off the 5 nm grid (`Held::OffGrid`), which no room answers.
            let off = i64::try_from(at + 3).expect("a few um");
            let mut c = Constraints::new(5, &[(moved, off)], Native);
            c.summed(&[(moved.into(), 1)], at + 3, "where it stands", &[])
                .expect("held pinned");
            let freed = c.freed(&[moved.into()], None);
            assert!(
                matches!(
                    freed,
                    Err(Error::Constraint {
                        held: Some(metric::Held::OffGrid),
                        ..
                    })
                ),
                "{freed:?}"
            );
            assert_eq!(search(&c, &native, &empty), Ok(None), "framed={framed}");
        }
    }

    #[test]
    fn the_accesses_bounds_end_the_search_at_their_refusal() {
        // An access whose pin no placed terminal holds: `access_lane`
        // refuses it, the first of its checks, which the search reaches as
        // it bounds the accesses again with the rows free, after the rows'
        // relations hold (`unbounded`): raised, in its words. A search that
        // went on past it would give no room. Without the access, the same
        // search gives the stack's least gaps, 240 and 160 nm, or the
        // frames', 200 and 200, as
        // `a_room_is_offered_only_for_coordinates_or_cell_edges_that_gaps_can_move`
        // derives them: nothing before the bounds refuses.
        let mut graph = request_testing::graph::Graph::default();
        graph.accesses.push(request_testing::graph::NativeAccess {
            name: "a".into(),
            pin: "p".into(),
            landing: "v".into(),
            side: buffa::EnumValue::from(request_testing::graph::native_access::Side::UP),
            ..Default::default()
        });
        let empty = request_testing::graph::Graph::default();
        for framed in [false, true] {
            let (native, _, _) = freed_one(framed);
            let c = constraints(&native);
            let alone = search(&c, &native, &empty)
                .expect("a room")
                .expect("a room");
            assert_eq!(gaps(&alone), if framed { [200, 200] } else { [240, 160] });
            assert_eq!(
                search(&c, &native, &graph),
                Err(Failed::Layout(
                    "a: access needs a native pin, via and vertical side".into()
                )),
                "framed={framed}"
            );
        }
    }

    #[test]
    fn no_gap_can_fix_three_inconsistent_relations() {
        let native = stack();
        let mut c = constraints(&native);
        difference(&mut c, "$zero", "a", 100, "a at least 100");
        difference(&mut c, "$zero", "b", 0, "b nonnegative");
        c.reflected("a", "b", 50, "a plus b is 50", &[], &[], "")
            .expect("reflection");
        let room = searched(&c, &native, false, &[]);
        assert!(room.gaps.is_none() && room.undetermined.is_none());
        let found = room.conflict.expect("conflict whatever the gaps");
        // a+b>=100 contradicts a+b=50. Each of the three units is
        // necessary: after removing it, respectively (a,b)=(50,0),
        // (100,-50), or (100,0) is a witness (in 5 nm grid units below).
        // The reported units must still contradict each other: a reason
        // alone would also accept a weakened bound or half the equality.
        assert_eq!(found.rows.len(), 3);
        for (reason, terms, lower, upper) in [
            ("a at least 100", vec![("a".into(), 1)], 20, None),
            ("b nonnegative", vec![("b".into(), 1)], 0, None),
            (
                "a plus b is 50",
                vec![("a".into(), 1), ("b".into(), 1)],
                10,
                Some(10),
            ),
        ] {
            let row = found.rows.iter().find(|r| r.reason == reason).unwrap();
            assert_eq!((&row.terms, row.lower, row.upper), (&terms, lower, upper));
        }
        for (removed, point) in [
            ("a at least 100", [10, 0]),
            ("b nonnegative", [20, -10]),
            ("a plus b is 50", [20, 0]),
        ] {
            for row in found.rows.iter().filter(|r| r.reason != removed) {
                let value: i64 = row
                    .terms
                    .iter()
                    .map(|(n, k)| {
                        k * match n.as_str() {
                            "a" => point[0],
                            "b" => point[1],
                            _ => panic!("unexpected term {n}"),
                        }
                    })
                    .sum();
                assert!(value >= row.lower && row.upper.is_none_or(|u| value <= u));
            }
        }
    }

    #[test]
    fn a_room_minimum_set_by_an_auxiliary_columns_box_is_not_recommended() {
        for framed in [false, true] {
            let native = if framed { frames() } else { stack() };
            let moved = if framed { "$frame.right" } else { "$row.upper" };
            for factor in [75000, 65536] {
                let mut c = constraints(&native);
                c.summed(
                    &[(moved.into(), 1), ("t".into(), -1)],
                    50000 * 5,
                    "offset less t",
                    &[],
                )
                .expect("sum");
                if factor == 75000 {
                    c.summed(
                        &[("y".into(), 1), ("t".into(), -factor)],
                        0,
                        "y scales t",
                        &[],
                    )
                    .expect("sum");
                } else {
                    // Sixteen reflections y=2^16*t exercise the same
                    // box dependence without one large coefficient.
                    for k in 0..16 {
                        let before = if k == 0 { "t".into() } else { format!("x{k}") };
                        let after = if k == 15 {
                            "y".into()
                        } else {
                            format!("x{}", k + 1)
                        };
                        c.reflected_about(
                            &after,
                            "$zero",
                            &before,
                            "twice its predecessor",
                            &[],
                            "",
                        );
                    }
                }
                // |y|<=2^31 implies t>=ceil(-2^31/factor). Minimizing
                // moved chooses that negative t. Its magnitude exceeds
                // half the box divided by factor, so no half-box witness
                // holds the minimum even though moved itself is small.
                let t = -(1_i64 << 31) / factor;
                assert!(t * factor < -(1_i64 << 30));
                assert!(50000 + t > 0);
                let room = searched(&c, &native, false, &[]);
                assert!(room.gaps.is_none() && room.conflict.is_none());
                assert_eq!(room.undetermined, Some(Undetermined { names: None }));
            }
        }
    }

    #[test]
    fn differences_need_a_half_box_witness_even_when_the_gaps_are_small() {
        let native = stack();
        for far in [None, Some(1_i64 << 30), Some((1_i64 << 30) + 1)] {
            let mut c = constraints(&native);
            difference(&mut c, "$zero", "$row.upper", 800, "100 more room");
            if let Some(units) = far {
                difference(
                    &mut c,
                    "$zero",
                    "bad.y",
                    i128::from(units) * 5,
                    "far coordinate",
                );
                difference(&mut c, "bad.y", "$top", 0, "within top");
            }
            let room = searched(&c, &native, false, &[]);
            if far.is_some_and(|units| units > (1_i64 << 30)) {
                // bad.y >= (half-box+1)*grid has no witness within
                // half-box, independent of any row offset.
                assert!(room.gaps.is_none() && room.conflict.is_none());
                assert_eq!(room.undetermined, Some(Undetermined { names: None }));
            } else {
                // U=800, M=300, L=0 meets every difference. At the
                // boundary, bad.y=$top=half-box is still a witness.
                assert_eq!(gaps(&room), [340, 160]);
            }
        }
    }

    #[test]
    fn unanchored_row_and_frame_optima_name_their_variables_without_recommending_gaps() {
        for (framed, past) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
            let units = (1_i128 << 30) + past;
            let native = if framed { frames() } else { stack() };
            let moved = if framed { "$frame.right" } else { "$row.upper" };
            let mut c = constraints(&native);
            difference(&mut c, "$zero", moved, units * 5, "at or past half the box");
            c.summed(&[("z".into(), 1)], 0, "force a metric solve", &[])
                .expect("sum");
            let room = searched(&c, &native, false, &[]);
            if !framed && past == 0 {
                // With sums present, the metric must accept the boundary
                // too: U=half-box*grid, M=300, so U-(M+160) is the gap. The
                // stack's span is its top row's offset (`framing`), at the
                // boundary too.
                let gap = i64::try_from(units * 5).unwrap() - 460;
                assert_eq!(gaps(&room), [gap, 160]);
                continue;
            }
            assert!(room.gaps.is_none() && room.conflict.is_none());
            // Frame width=right+100 nm: at the boundary only width is
            // unanchored; one step past, both width and offset are. The
            // stack's span, its ceiling, is U: one step past, both are.
            let expected = match (framed, past) {
                (true, 0) => vec!["$width".into()],
                (true, _) => vec!["$frame.right".into(), "$width".into()],
                _ => vec!["$ceiling".into(), "$row.upper".into()],
            };
            assert_eq!(
                room.undetermined,
                Some(Undetermined {
                    names: Some(expected)
                })
            );
        }
    }

    #[test]
    fn reflected_gaps_keep_the_equality_unit_in_the_pinned_conflict() {
        let mut native = stack();
        // Give the two gaps equal 240 nm baselines.
        native.rows[1].offset = 380;
        native.rows[1].envelope.y0 = 380;
        native.least = vec![320, 380];
        native.stated = vec![::placed::Gap::Pinned(240), ::placed::Gap::AtLeast(240)];
        let mut c = constraints(&native);
        difference(
            &mut c,
            "$row.lower",
            "$row.middle",
            480,
            "two tracks need 340 nm",
        );
        let room = searched(&c, &native, true, &[vec![0, 1]]);
        assert!(room.gaps.is_none() && room.undetermined.is_none());
        let found = room.conflict.expect("pinned image cannot widen");
        let reasons: BTreeSet<&str> = found.rows.iter().map(|r| r.reason.as_str()).collect();
        let equality = "the gap upper to middle as wide as middle to lower, its image under the picture's symmetry";
        // M>=480; the pinned upper gap gives U-M=320; equal envelope
        // gaps give U-2M=-60. Together the last two fix M=380.
        assert_eq!(
            reasons,
            BTreeSet::from([
                "two tracks need 340 nm",
                "upper above middle as placed (240 nm), pinned",
                equality
            ])
        );
        // An equality is one unit with both bounds. Only U-2M>=-60
        // admits U=800,M=480 with both other units, so reasons and
        // removal witnesses alone cannot establish the contradiction.
        let equalities: Vec<_> = found.rows.iter().filter(|r| r.reason == equality).collect();
        assert_eq!(equalities.len(), 1);
        assert_eq!(
            equalities[0].terms,
            vec![("$row.upper".into(), 1), ("$row.middle".into(), -2)]
        );
        assert_eq!((equalities[0].lower, equalities[0].upper), (-12, Some(-12)));
        // Remove track bound: U=700,M=380. Remove pinned upper bound:
        // U=900,M=480. Remove the whole equality: U=800,M=480.
        for (removed, u, m) in [
            ("two tracks need 340 nm", 700, 380),
            ("upper above middle as placed (240 nm), pinned", 900, 480),
            (equality, 800, 480),
        ] {
            for row in &found.rows {
                let value: i64 = row
                    .terms
                    .iter()
                    .map(|(n, k)| {
                        k * match n.as_str() {
                            "$row.upper" => u / 5,
                            "$row.middle" => m / 5,
                            _ => panic!("unexpected term {n}"),
                        }
                    })
                    .sum();
                assert_eq!(
                    value >= row.lower && row.upper.is_none_or(|v| value <= v),
                    row.reason != removed
                );
            }
        }
        // Freeing the pinned gap lets both images become 340 nm.
        assert_eq!(
            gaps(&searched(&c, &native, false, &[vec![0, 1]])),
            [340, 340]
        );
    }

    #[test]
    fn linked_frames_widen_an_intermediate_frame_gap_and_carry_its_linked_neighbour() {
        // Three frames: f0 (r0), f1 (upper1 over lower1), f2 (r2).
        // Align::Links ties f1.lower1 to f0.r0 (bottom edge) and f2.r2 to f1.upper1 (axis).
        // When a constraint pushes upper1 above lower1 by 500 nm (vs placed 300 nm),
        // the room must widen f1's gap to 500 nm without pinning upper1 against f0.
        let mut native = frames_rows();
        native.shapes.clear();
        native.owners.clear();
        native.rows.clear();
        native.frames.clear();
        let make_row = |name: &str, frame: &str, x: i64, offset: i64| placed::Row {
            name: name.into(),
            frame: frame.into(),
            offset,
            envelope: buffa::MessageField::some(rect(x, offset - 50, x + 100, offset + 50)),
            ..Default::default()
        };
        let make_frame = |name: &str, rows: Vec<&str>, x: i64, y0: i64, y1: i64| placed::Frame {
            name: name.into(),
            rows: rows.into_iter().map(String::from).collect(),
            offset: x,
            envelope: buffa::MessageField::some(rect(x, y0, x + 100, y1)),
            extent: buffa::MessageField::some(rect(x, y0, x + 100, y1)),
            ..Default::default()
        };
        native.rows.push(make_row("r0", "f0", 0, 0));
        native.rows.push(make_row("upper1", "f1", 1000, 300));
        native.rows.push(make_row("lower1", "f1", 1000, 0));
        native.rows.push(make_row("r2", "f2", 2000, 300));
        native.frames.push(make_frame("f0", vec!["r0"], 0, -50, 50));
        native
            .frames
            .push(make_frame("f1", vec!["upper1", "lower1"], 1000, -50, 350));
        native
            .frames
            .push(make_frame("f2", vec!["r2"], 2000, 250, 350));
        native.least = vec![300];
        native.stated = vec![placed::Gap {
            gap: Some(Gap::AtLeast(200)),
            ..Default::default()
        }];
        native.frame_gaps = vec![
            placed::Gap {
                gap: Some(Gap::AtLeast(0)),
                ..Default::default()
            };
            2
        ];
        native.align = buffa::MessageField::some(placed::Align {
            align: Some(placed::__buffa::oneof::align::Align::Links(Box::new(
                placed::align::Links {
                    links: vec![
                        placed::align::Link {
                            frame: 1,
                            reference: 0,
                            row: "lower1".into(),
                            ref_row: "r0".into(),
                            ..Default::default()
                        },
                        placed::align::Link {
                            frame: 2,
                            reference: 1,
                            row: "r2".into(),
                            ref_row: "upper1".into(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        let rows = decoded(native);
        let mut c = constraints(&rows);
        // Push r2 at least 500 nm above r0 (since r2 == upper1 and lower1 == r0,
        // this forces upper1 - lower1 >= 500 nm, i.e., gap >= 400 nm).
        difference(&mut c, "$row.r0", "$row.r2", 500, "r2 needs room above r0");
        let room = searched(&c, &rows, true, &[]);
        assert_eq!(gaps(&room), [400]);
    }

    #[test]
    fn aligned_middle_rail_frames_keep_first_frames_bottom_anchor_in_least_gaps() {
        // Coordinate frame consistency: frame 0 has 3 rows (`left_top`, `left_mid`, `left_bot`)
        // with a free gap below `left_mid` (anchored at `left_bot = 0`). Frame 1
        // has 2 rows (`right_mid`, `right_bot`) aligned to `left_mid` — tested
        // under both `Align::Named` and `Align::Links`.
        // Requiring an absolute y target on:
        //   (a) a track alone (`y == 500`),
        //   (b) the middle rail (`$row.left_mid == 500`),
        //   (c) the aligned frame's row (`$row.right_mid == 500`)
        // must all widen the lower gap of frame 0 from 200 nm to 400 nm (moving
        // `left_mid` and `right_mid` from 300 nm to 500 nm while keeping
        // `left_bot == 0`), matching `row_places::frames_free` and `place_again`.
        let make_rows = |use_links: bool| {
            let gap = |nm: i64| placed::Gap {
                gap: Some(Gap::AtLeast(nm)),
                ..Default::default()
            };
            let align = if use_links {
                placed::__buffa::oneof::align::Align::Links(Box::new(placed::align::Links {
                    links: vec![placed::align::Link {
                        frame: 1,
                        reference: 0,
                        row: "right_mid".into(),
                        ref_row: "left_mid".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))
            } else {
                placed::__buffa::oneof::align::Align::Rows(Box::new(placed::align::Named {
                    rows: vec!["left_mid".into(), "right_mid".into()],
                    ..Default::default()
                }))
            };
            decoded(placed::Rows {
                rows: vec![
                    placed::Row {
                        name: "left_top".into(),
                        frame: "left".into(),
                        offset: 600,
                        envelope: buffa::MessageField::some(rect(0, 600, 100, 700)),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "left_mid".into(),
                        frame: "left".into(),
                        offset: 300,
                        envelope: buffa::MessageField::some(rect(0, 300, 100, 400)),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "left_bot".into(),
                        frame: "left".into(),
                        offset: 0,
                        envelope: buffa::MessageField::some(rect(0, 0, 100, 100)),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "right_mid".into(),
                        frame: "right".into(),
                        offset: 300,
                        envelope: buffa::MessageField::some(rect(1000, 300, 1100, 400)),
                        ..Default::default()
                    },
                    placed::Row {
                        name: "right_bot".into(),
                        frame: "right".into(),
                        offset: 0,
                        envelope: buffa::MessageField::some(rect(1000, 0, 1100, 100)),
                        ..Default::default()
                    },
                ],
                frames: vec![
                    placed::Frame {
                        name: "left".into(),
                        rows: vec!["left_top".into(), "left_mid".into(), "left_bot".into()],
                        offset: 0,
                        envelope: buffa::MessageField::some(rect(0, 0, 100, 700)),
                        extent: buffa::MessageField::some(rect(0, 0, 100, 700)),
                        ..Default::default()
                    },
                    placed::Frame {
                        name: "right".into(),
                        rows: vec!["right_mid".into(), "right_bot".into()],
                        offset: 1000,
                        envelope: buffa::MessageField::some(rect(1000, 0, 1100, 400)),
                        extent: buffa::MessageField::some(rect(1000, 0, 1100, 400)),
                        ..Default::default()
                    },
                ],
                least: vec![200, 200, 200],
                stated: vec![gap(200), gap(200), gap(200)],
                frame_gaps: vec![placed::Gap {
                    gap: Some(Gap::AtLeast(900)),
                    ..Default::default()
                }],
                align: buffa::MessageField::some(placed::Align {
                    align: Some(align),
                    ..Default::default()
                }),
                ..Default::default()
            })
        };
        for use_links in [false, true] {
            let native = make_rows(use_links);
            // Case 1: absolute target on middle rail itself (`$row.left_mid == 500`).
            let mut on_rail = constraints(&native);
            difference(&mut on_rail, "$zero", "$row.left_mid", 500, "rail >= 500");
            difference(&mut on_rail, "$row.left_mid", "$zero", -500, "rail <= 500");
            assert_eq!(
                gaps(&searched(&on_rail, &native, false, &[])),
                [200, 400, 200],
                "use_links={use_links}, on_rail"
            );

            // Case 2: absolute target on aligned frame's row (`$row.right_mid == 500`).
            let mut on_aligned = constraints(&native);
            difference(
                &mut on_aligned,
                "$zero",
                "$row.right_mid",
                500,
                "right_mid >= 500",
            );
            difference(
                &mut on_aligned,
                "$row.right_mid",
                "$zero",
                -500,
                "right_mid <= 500",
            );
            assert_eq!(
                gaps(&searched(&on_aligned, &native, false, &[])),
                [200, 400, 200],
                "use_links={use_links}, on_aligned"
            );

            // Case 3: track tied to `$row.left_mid` with absolute y == 500.
            let mut on_track = constraints(&native);
            difference(&mut on_track, "$row.left_mid", "t.y", 0, "track >= rail");
            difference(&mut on_track, "t.y", "$row.left_mid", 0, "track <= rail");
            difference(&mut on_track, "$zero", "t.y", 500, "track >= 500");
            difference(&mut on_track, "t.y", "$zero", -500, "track <= 500");
            assert_eq!(
                gaps(&searched(&on_track, &native, false, &[])),
                [200, 400, 200],
                "use_links={use_links}, on_track"
            );

            // Case 4: infeasible absolute target below minimum gap (`$row.left_mid == 200`).
            // Minimum `left_mid` is `left_bot + 100 + 200 = 300`, so `200` has no room.
            let mut infeasible = constraints(&native);
            difference(
                &mut infeasible,
                "$zero",
                "$row.left_mid",
                200,
                "rail >= 200",
            );
            difference(
                &mut infeasible,
                "$row.left_mid",
                "$zero",
                -200,
                "rail <= 200",
            );
            let empty = request_testing::graph::Graph::default();
            let room = search(&infeasible, &native, &empty)
                .expect("no fault")
                .expect("infeasible room report");
            assert!(
                room.gaps.is_none(),
                "use_links={use_links}, infeasible target below floor has no gaps"
            );
            let conflict = room
                .conflict
                .as_ref()
                .expect("infeasible room carries a certified conflict");
            assert!(
                conflict
                    .rows
                    .iter()
                    .any(|r| r.reason.contains("left_mid above left_bot"))
                    && conflict.rows.iter().any(|r| r.reason == "rail <= 200"),
                "use_links={use_links}, conflict rows: {:?}",
                conflict.rows
            );
        }
    }
}

#[test]
fn a_room_of_sites_is_asked_by_rows_across_the_rows_or_by_geometry_that_ruled_one_out() {
    // A room of a graph of sites is asked where the conflict relates
    // coordinates across the rows, names a row's or a frame's offset (a
    // frame's only of frames side by side), or rules out an alternative by
    // its geometry; a statement's or the graph's ruling out asks none.
    let conflict = |rows: Vec<conflicts::Row>| Conflict {
        rows,
        grid: 5,
        factors: None,
        of: 3,
        stopped: String::new(),
        off_grid: false,
        chooses: true,
        parts: Vec::new(),
        sites: None,
    };
    let ruled = |source: &str| conflicts::Row {
        source: source.into(),
        ..conflicts::Row::new(&[("$site.s.0", 1)], 0, Some(0), "site s's alternative a")
    };
    let one_hot = conflicts::Row::new(&[("$site.s.0", 1), ("$site.s.1", 1)], 1, Some(1), "one");
    let geometric = conflict(vec![ruled(conflicts::SITE_GEOMETRY), one_hot.clone()]);
    let structural = conflict(vec![ruled(""), one_hot.clone()]);
    assert!(site_room_asked(&geometric, false));
    assert!(!across_rows(&geometric, false));
    assert!(!site_room_asked(&structural, false));
    let offsets = conflict(vec![conflicts::Row::new(
        &[("$row.upper", 1), ("$row.lower", -1)],
        0,
        Some(80),
        "upper above lower as placed, pinned",
    )]);
    assert!(site_room_asked(&offsets, false));
    let frames = conflict(vec![conflicts::Row::new(
        &[("$frame.b", 1)],
        0,
        Some(0),
        "b",
    )]);
    assert!(!site_room_asked(&frames, false));
    assert!(site_room_asked(&frames, true));
    let y = conflict(vec![conflicts::Row::new(&[("p.y", 1)], 3, None, "p")]);
    assert!(site_room_asked(&y, false));
}
