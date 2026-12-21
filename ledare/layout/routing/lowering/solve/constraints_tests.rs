// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Relations: pinned variables, freed rows, reflections, sums, tied paths,
//! least values, choices and transient rows. Conflict tests derive their
//! exact sums and give integral witnesses after removing each needed row.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use metric::Native;

use super::*;

fn s(name: &str) -> String {
    name.to_string()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn terms(terms: &[(&str, i64)]) -> Vec<(String, i64)> {
    terms.iter().map(|&(n, k)| (n.to_string(), k)).collect()
}

fn constraints(grid: i64, pinned: &[(&str, i64)]) -> Constraints<Native> {
    Constraints::new(grid, pinned, Native)
}

fn add(c: &mut Constraints<impl Solver + Clone>, a: &str, b: &str, distance: i64, reason: &str) {
    c.add(a, b, distance.into(), reason, &[], "")
        .expect("a difference of 64 bits");
}

/// Values as the Constraints give them, exact.
fn wide(terms: &[(&str, i64)]) -> Vec<(String, i128)> {
    terms
        .iter()
        .map(|&(n, k)| (n.to_string(), i128::from(k)))
        .collect()
}

/// What `least` found of `names`, each in turn, or its failure.
fn named(
    found: Result<Vec<(String, i128)>, Error>,
    names: &[&str],
) -> Result<Vec<(String, i128)>, Error> {
    let found = found?;
    Ok(names
        .iter()
        .map(|n| {
            let (name, value) = found
                .iter()
                .find(|(m, _)| m == n)
                .unwrap_or_else(|| panic!("no value of {n}"));
            (name.clone(), *value)
        })
        .collect())
}

/// A point in each of two rows' windows, an order between them across the
/// channel, and a reflection of two points about the upper row.
fn stated(c: &mut Constraints<Native>) {
    add(c, "$row.lower", "p", 100, "p within its window");
    add(c, "p", "$row.lower", -300, "p within its window");
    add(c, "$row.upper", "q", 0, "q within its window");
    add(c, "q", "$row.upper", -200, "q within its window");
    add(c, "p", "q", 1000, "q above p");
    c.reflected(
        "r",
        "s",
        400,
        "r and s about the upper row",
        &[],
        &names(&["$row.upper"]),
        "",
    )
    .expect("stated");
}

fn conflict_of<T: std::fmt::Debug>(found: Result<T, Error>) -> Conflict {
    match found {
        Err(Error::Constraint {
            conflict: Some(conflict),
            ..
        }) => *conflict,
        other => panic!("not a conflict: {other:?}"),
    }
}

fn reasons(conflict: &Conflict) -> Vec<&str> {
    conflict.rows.iter().map(|r| r.reason.as_str()).collect()
}

fn ones(n: usize) -> Option<Vec<BigInt>> {
    Some(vec![BigInt::from(1); n])
}

/// Check the claimed sum independently: every coefficient cancels, a
/// negative multiplier uses an upper bound, and the excess is positive.
fn assert_sum(conflict: &Conflict, factors: &[i64], excess: i64) {
    assert_eq!(
        conflict.factors,
        Some(factors.iter().copied().map(BigInt::from).collect())
    );
    assert_eq!(conflict.rows.len(), factors.len());
    let mut coefficients = BTreeMap::<&str, i128>::new();
    let mut bound = 0_i128;
    for (row, &factor) in conflict.rows.iter().zip(factors) {
        assert_ne!(factor, 0, "every row participates");
        for (name, coefficient) in &row.terms {
            *coefficients.entry(name).or_default() += i128::from(factor) * i128::from(*coefficient);
        }
        let used = if factor > 0 {
            row.lower
        } else {
            row.upper.expect("only a bounded row can be subtracted")
        };
        bound += i128::from(factor) * i128::from(used);
    }
    assert!(coefficients.values().all(|&value| value == 0));
    assert_eq!(bound, i128::from(excess));
    assert!(excess > 0);
    assert_eq!(conflict.excess(), BigInt::from(excess));
}

/// Each point, in grid units, violates just the named row. Together with
/// a contradiction proof this establishes irreducibility without a solve.
fn assert_removal(conflict: &Conflict, omitted: &str, point: &[(&str, i64)]) {
    let point: BTreeMap<&str, i64> = point.iter().copied().collect();
    assert!(conflict.rows.iter().any(|row| row.reason == omitted));
    for row in &conflict.rows {
        let value: i128 = row
            .terms
            .iter()
            .map(|(name, k)| i128::from(point[name.as_str()]) * i128::from(*k))
            .sum();
        let holds = value >= i128::from(row.lower)
            && row.upper.is_none_or(|upper| value <= i128::from(upper));
        assert_eq!(holds, row.reason != omitted, "without {omitted}: {row:?}");
    }
}

#[test]
fn pinned_variables_are_solved_as_the_origin() {
    let mut pinned = constraints(5, &[("$row.lower", 0), ("$row.upper", 1500)]);
    stated(&mut pinned);
    let mut plain = constraints(5, &[]);
    add(&mut plain, "$zero", "p", 100, "p within its window");
    add(&mut plain, "p", "$zero", -300, "p within its window");
    add(&mut plain, "$zero", "q", 1500, "q within its window");
    add(&mut plain, "q", "$zero", -1700, "q within its window");
    add(&mut plain, "p", "q", 1000, "q above p");
    plain
        .reflected("r", "s", 1900, "r and s about the upper row", &[], &[], "")
        .expect("stated");
    assert_eq!(pinned.edges, plain.edges);
    assert_eq!(pinned.sums(), plain.sums());
    assert_eq!(pinned.variables, plain.variables);
    let (a, b) = (
        pinned.from_variable("$zero").expect("paths"),
        plain.from_variable("$zero").expect("paths"),
    );
    assert!(a.iter().eq(b.iter()));
}

#[test]
fn freed_rows_move_as_little_as_their_relations_let_them() {
    // p >= 100, q >= p+1000 and q <= upper+200 imply upper >= 900.
    // At the placed upper=500 these inequalities contradict each other.
    let mut c = constraints(5, &[("$row.lower", 0), ("$row.upper", 500)]);
    stated(&mut c);
    assert!(matches!(
        c.check_differences(),
        Err(Error::Constraint { .. })
    ));
    let mut freed = c.freed(&names(&["$row.upper"]), None).expect("freed");
    add(
        &mut freed,
        "$row.lower",
        "$row.upper",
        500,
        "as far apart as placed",
    );
    assert_eq!(
        named(
            freed.least(&terms(&[("$row.upper", 1)]), &[], &[]),
            &["$row.upper"]
        ),
        Ok(wide(&[("$row.upper", 900)]))
    );
    // An attaining point: p=100, q=1100 lies in both windows at upper=900.
    // The replayed reflection is r+s=400+upper=1300: (600,700) meets
    // it, but neither 2r=1200 nor 2s=1400 does. Unequal endpoints detect
    // replaying either endpoint twice; the neighbour (600,705) detects
    // losing the reflection while leaving the windows unchanged.
    for s in [700, 705] {
        let mut witness = c.freed(&names(&["$row.upper"]), None).expect("freed");
        for (name, value) in [
            ("$row.upper", 900),
            ("p", 100),
            ("q", 1100),
            ("r", 600),
            ("s", s),
        ] {
            add(&mut witness, "$zero", name, value, "witness lower");
            add(&mut witness, name, "$zero", -value, "witness upper");
        }
        if s == 700 {
            assert!(witness.solve().is_ok());
        } else {
            // 600+705 != 400+900: losing the replayed reflection would
            // wrongly accept this point, though its windows still hold.
            assert!(matches!(witness.solve(), Err(Error::Constraint { .. })));
        }
    }
}

#[test]
fn a_point_that_is_its_own_image_stands_on_the_centre() {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", 0, "a above the origin");
    c.reflected("a", "a", 300, "a about the centre", &[], &[], "")
        .expect("stated");
    assert_eq!(c.sums()[0].terms, terms(&[("a", 2)]));
    let solved = c.solve().expect("solved");
    assert!(solved.contains(&(s("a"), 150)));
    let refused = constraints(5, &[]).reflected("a", "a", 305, "a about the centre", &[], &[], "");
    assert_eq!(
        refused,
        Err(Error::held(Held::OwnImage, "a about the centre"))
    );
    assert_eq!(
        refused.expect_err("refused").message().expect("a message"),
        "a about the centre: a point that is its own image stands on the centre, which is \
         half a grid step off the grid"
    );
}

#[test]
fn a_relations_source_is_its_rows_and_its_conflicts() {
    let mut c = constraints(5, &[("$row.upper", 0)]);
    c.reflected("r", "s", 400, "r, s", &[], &names(&["$row.upper"]), "pair")
        .expect("stated");
    c.reflected_about("a", "b", "m", "a, b about m", &[], "free");
    c.at_least_apart("g", "a", "r", "a reaches r", &[], "reach");
    c.equal("p", "q", "p, q alike", &[], "alike")
        .expect("an equality of 64 bits");
    add(&mut c, "$zero", "p", 0, "p above the origin");
    let freed = c.freed(&names(&["$row.upper"]), None).expect("freed");
    for given in [&c, &freed] {
        let sources: Vec<&str> = given.sums().iter().map(|r| r.source.as_str()).collect();
        assert_eq!(sources, ["pair", "free", "reach", "reach"]);
        let edges: BTreeMap<(&str, &str), &str> = given
            .edges
            .iter()
            .map(|e| ((e.before.as_str(), e.after.as_str()), e.source.as_str()))
            .collect();
        assert_eq!(
            edges,
            BTreeMap::from([
                (("p", "q"), "alike"),
                (("q", "p"), "alike"),
                (("$zero", "p"), "")
            ])
        );
        let metric = given.metric_of();
        let rows: BTreeMap<&str, &str> = metric
            .rows
            .iter()
            .map(|r| (r.reason.as_str(), r.source.as_str()))
            .collect();
        assert_eq!(
            rows,
            BTreeMap::from([
                ("r, s", "pair"),
                ("a, b about m", "free"),
                ("a reaches r", "reach"),
                ("p, q alike", "alike"),
                ("p above the origin", ""),
                ("coordinate origin", ""),
            ])
        );
    }
    add(&mut c, "p", "q", 100, "q past p");
    let conflict = conflict_of(c.check_differences());
    let rows: BTreeMap<&str, &str> = conflict
        .rows
        .iter()
        .map(|r| (r.reason.as_str(), r.source.as_str()))
        .collect();
    assert_eq!(
        rows,
        BTreeMap::from([("p, q alike", "alike"), ("q past p", "")])
    );
}

#[test]
fn two_gaps_held_equal_are_a_sum_of_four_offsets() {
    // With each row 100 nm tall, a-b-100 = c-d-100 expands to
    // a-b-c+d=0. Since d=0, this is a=b+c; c>=500 and b>=c+200
    // force b>=700, then a>=1200. (a,b,c,d)=(1200,700,500,0)
    // attains these bounds and leaves equal 400 nm outer gaps.
    let mut c = constraints(5, &[("$row.d", 0)]);
    add(
        &mut c,
        "$row.d",
        "$row.c",
        500,
        "c and d at least 400 nm apart",
    );
    add(
        &mut c,
        "$row.c",
        "$row.b",
        200,
        "b and c at least 100 nm apart",
    );
    add(
        &mut c,
        "$row.b",
        "$row.a",
        200,
        "a and b at least 100 nm apart",
    );
    let four = terms(&[("$row.a", 1), ("$row.b", -1), ("$row.c", -1), ("$row.d", 1)]);
    c.summed(&four, 0, "the gap a to b as wide as c to d", &[])
        .expect("stated");
    assert_eq!(
        c.sums()[0].terms,
        terms(&[("$row.a", 1), ("$row.b", -1), ("$row.c", -1)])
    );
    assert_eq!(
        named(
            c.least(&terms(&[("$row.a", 1)]), &[], &names(&["$row.b", "$row.c"])),
            &["$row.b", "$row.c", "$row.a"]
        ),
        Ok(wide(&[("$row.b", 700), ("$row.c", 500), ("$row.a", 1200)]))
    );
    let refused = c.summed(&terms(&[("$row.a", 1)]), 3, "a off the grid", &[]);
    // A sum of coordinates on the 5 nm grid cannot equal 3 nm.
    assert_eq!(
        refused.expect_err("refused").message().expect("a message"),
        "a off the grid: the relation is off the grid"
    );
}

#[test]
fn a_sum_is_replayed_freed_and_conflicts_where_pinned_it_fails() {
    let mut c = constraints(
        5,
        &[
            ("$row.a", 900),
            ("$row.b", 500),
            ("$row.c", 400),
            ("$row.d", 0),
        ],
    );
    let four = terms(&[("$row.a", 1), ("$row.b", -1), ("$row.c", -1), ("$row.d", 1)]);
    c.summed(&four, 0, "the gap a to b as wide as c to d", &[])
        .expect("stated");
    assert!(c.sums().is_empty());
    let freed = c
        .freed(&names(&["$row.a", "$row.b", "$row.c"]), None)
        .expect("freed");
    assert_eq!(
        freed.sums()[0].terms,
        terms(&[("$row.a", 1), ("$row.b", -1), ("$row.c", -1)])
    );
    // An unsatisfied sum whose terms are all temporarily pinned does not abort
    // assembly: it records the unsatisfied constant row so pinned solves yield
    // a certified conflict while `freed` can still replay the relation.
    c.summed(&four, 100, "the gap c to d as wide as a to b", &[])
        .expect("recorded for check/solve");
    assert_eq!(c.sums().len(), 1);
    assert!(c.sums()[0].terms.is_empty());
    let Error::Constraint {
        conflict: Some(conflict),
        ..
    } = c.solve().expect_err("pinned solve conflicts")
    else {
        panic!("expected certified conflict");
    };
    assert_eq!(conflict.rows.len(), 1);
    assert_eq!(conflict.rows[0].reason, "the gap c to d as wide as a to b");
    // Releasing the movable rows replays the unsatisfied sum cleanly.
    let mut unpinned = c
        .freed(&names(&["$row.a", "$row.b", "$row.c"]), None)
        .expect("freed replays sum");
    add(&mut unpinned, "$row.d", "$row.c", 400, "c above d");
    add(&mut unpinned, "$row.c", "$row.b", 100, "b above c");
    add(&mut unpinned, "$row.b", "$row.a", 400, "a above b");
    // Drop the conflicting 0-total sum from a fresh instance to verify the
    // 100-total sum solves to a - b - c + d == 100 when freed.
    let mut only_shifted = constraints(
        5,
        &[
            ("$row.a", 900),
            ("$row.b", 500),
            ("$row.c", 400),
            ("$row.d", 0),
        ],
    );
    only_shifted
        .summed(&four, 100, "a - b - c + d == 100", &[])
        .expect("recorded");
    let mut freed_shifted = only_shifted
        .freed(&names(&["$row.a", "$row.b", "$row.c"]), None)
        .expect("freed");
    add(&mut freed_shifted, "$row.d", "$row.c", 400, "c above d");
    add(&mut freed_shifted, "$row.c", "$row.b", 100, "b above c");
    add(&mut freed_shifted, "$row.b", "$row.a", 400, "a above b");
    let solved = named(
        freed_shifted.least(&terms(&[("$row.a", 1)]), &[], &names(&["$row.b", "$row.c"])),
        &["$row.b", "$row.c", "$row.a"],
    )
    .expect("feasible once freed");
    assert_eq!(
        solved,
        wide(&[("$row.b", 500), ("$row.c", 400), ("$row.a", 1000)])
    );
}

#[test]
fn a_pinned_upper_row_in_a_sum_and_a_reflection_replay_when_freed() {
    // Mix of a temporarily pinned upper row and a free wire in one sum, plus
    // a reflection whose operands are both pinned.
    let mut c = constraints(5, &[("$row.upper", 700), ("$row.lower", 0)]);
    add(&mut c, "$zero", "w.y", 0, "w above 0");
    add(&mut c, "w.y", "$zero", -600, "w at most 600");
    // w.y + $row.upper == 1500: with $row.upper pinned at 700, w.y == 800
    // conflicts with w.y <= 600; freeing $row.upper allows $row.upper = 900.
    c.summed(
        &terms(&[("w.y", 1), ("$row.upper", 1)]),
        1500,
        "wire and upper row midpoint",
        &[],
    )
    .expect("stated");
    assert!(c.solve().is_err(), "pinned upper row conflicts");
    let mut freed = c.freed(&names(&["$row.upper"]), None).expect("freed");
    add(&mut freed, "$row.lower", "$row.upper", 700, "minimum gap");
    let point = named(
        freed.least(&terms(&[("$row.upper", 1)]), &[], &names(&["w.y"])),
        &["w.y", "$row.upper"],
    )
    .expect("feasible once freed");
    assert_eq!(point, wide(&[("w.y", 600), ("$row.upper", 900)]));

    // `reflected` substitutes pinned variables on `a` and `b` too.
    let mut r = constraints(5, &[("$row.a", 300), ("$row.b", 500)]);
    r.reflected("$row.a", "$row.b", 1000, "a + b == 1000", &[], &[], "")
        .expect("recorded");
    let Error::Constraint {
        conflict: Some(conflict),
        ..
    } = r.solve().expect_err("pinned reflection conflicts")
    else {
        panic!("expected certified conflict");
    };
    assert_eq!(conflict.rows.len(), 1);
    assert_eq!(conflict.rows[0].reason, "a + b == 1000");
    let mut r_freed = r.freed(&names(&["$row.b"]), None).expect("freed");
    let solved = named(
        r_freed.least(&terms(&[("$row.b", 1)]), &[], &[]),
        &["$row.b"],
    )
    .expect("feasible once freed");
    assert_eq!(solved, wide(&[("$row.b", 700)]));
}

#[test]
fn distances_by_tied_classes_are_the_longest_paths() {
    let mut c = constraints(1, &[]);
    add(&mut c, "b", "a", 3, "a = b + 3");
    add(&mut c, "a", "b", -3, "a = b + 3");
    add(&mut c, "a", "c", 2, "c after a");
    add(&mut c, "c", "$zero", -10, "c before 10");
    add(&mut c, "c", "$row.top", 1, "the row after c");
    let all = ["$zero", "$row.top", "a", "b", "c"];
    for (grown, expected) in [(false, (5, -5)), (true, (7, -3))] {
        if grown {
            add(&mut c, "a", "c", 4, "c further after a");
        }
        assert_eq!(
            (c.distance("b", "c"), c.distance("b", "$zero")),
            (Ok(Some(expected.0)), Ok(Some(expected.1)))
        );
        for before in all {
            for after in all {
                let paths = c.from_variable(before).expect("paths");
                assert_eq!(
                    c.distance(before, after).expect("a distance"),
                    paths.get(&s(after)).copied(),
                    "{before} to {after}"
                );
            }
        }
    }
}

#[test]
fn distances_asked_as_differences_are_added_are_those_of_all_of_them() {
    // Differences added one at a time, each distance asked in between, as
    // the completion asks them and states its orders: one that closes no
    // cycle grows the paths kept, one that ties two variables or closes a
    // cycle finds them again; every distance, and the cycle's conflict, is
    // what differences given all at once give.
    let steps: [(&str, &str, i64); 9] = [
        ("$zero", "a", 0),
        ("a", "b", 3),
        ("b", "c", 2),
        ("c", "$row.top", 1),
        ("$zero", "d", 4),
        ("d", "c", 1),
        ("c", "b", -2),
        ("a", "c", 6),
        ("c", "a", -5),
    ];
    let all = ["$zero", "$row.top", "a", "b", "c", "d"];
    let mut c = constraints(1, &[]);
    for (k, &(a, b, d)) in steps.iter().enumerate() {
        add(&mut c, a, b, d, "a step");
        let mut fresh = constraints(1, &[]);
        for &(a, b, d) in &steps[..=k] {
            add(&mut fresh, a, b, d, "a step");
        }
        for before in all {
            for after in all {
                assert_eq!(
                    c.distance(before, after),
                    fresh.distance(before, after),
                    "step {k}: {before} to {after}"
                );
            }
        }
    }
    // c - a >= 6 and a - c >= -5 add up to more than nothing.
    assert!(c.distance("a", "b").is_err());
}

#[test]
fn a_cycle_closed_through_a_pinned_variable_is_found_as_given_all_at_once() {
    // p pinned at 10: a after p, b 5 after a, b at most 10 before p, a
    // cycle through the origin of -5, which strengthening a after p by 10
    // closes at 5, with no edge back from a to the origin to tell it: the
    // path back finds it, and the conflict is the one of the differences
    // given all at once.
    let steps: [(&str, &str, i64); 4] =
        [("p", "a", -10), ("a", "b", 5), ("b", "p", 0), ("p", "a", 0)];
    // Asked, between steps, the path back itself, kept, or only a
    // variable's distance to itself, which keeps none, so that the path
    // back is searched once.
    for warm in [true, false] {
        let mut c = constraints(1, &[("p", 10)]);
        for (k, &(a, b, d)) in steps.iter().enumerate() {
            add(&mut c, a, b, d, &format!("step {k}"));
            if k < 3 {
                if warm {
                    assert!(c.distance("a", "b").is_ok());
                    assert!(c.distance("a", "$zero").is_ok());
                } else {
                    assert_eq!(c.distance("b", "b"), Ok(Some(0)));
                }
            }
        }
        let mut fresh = constraints(1, &[("p", 10)]);
        for (k, &(a, b, d)) in steps.iter().enumerate() {
            add(&mut fresh, a, b, d, &format!("step {k}"));
        }
        let found = c.distance("a", "b");
        assert!(found.is_err(), "{warm}: {found:?}");
        assert_eq!(found, fresh.distance("a", "b"), "{warm}");
    }
}

/// A seeded generator of numbers, xorshift64.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// One of `count`, from 0.
    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

#[test]
fn random_differences_asked_between_additions_are_those_given_at_once() {
    // Seeded systems of the origin, a row's offset, two pinned variables
    // and six others, on a grid of 1 or 2: differences added one at a
    // time, some an exact reverse of one added before, which ties two
    // variables, some closing a cycle that adds up to more than nothing,
    // with distances asked between them; each distance asked, or the
    // conflict, is what the differences given all at once give. Distances
    // mostly below nothing keep most systems free of a cycle for a good many
    // steps. An exact reverse that `still_checked` grew rather than finding
    // the classes again would give the same distances, over a cycle of
    // nothing between two classes: the classes' merging is
    // `Tied::new`'s, which no distance shows, and this asks only distances.
    let names = [
        "$zero", "$row.top", "p", "q", "v0", "v1", "v2", "v3", "v4", "v5",
    ];
    let pinned = [("p", 3), ("q", -2)];
    for case in 0..400_u64 {
        let mut numbers = Seeded(case * 2_654_435_761 + 11);
        let grid = 1 + (case % 2) as i64;
        let mut c = constraints(grid, &pinned);
        let mut steps: Vec<(&str, &str, i64)> = Vec::new();
        for k in 0..25 {
            let step = if !steps.is_empty() && numbers.below(6) == 0 {
                let (a, b, d) = steps[numbers.below(steps.len())];
                (b, a, -d)
            } else {
                let a = names[numbers.below(names.len())];
                let b = names[numbers.below(names.len())];
                (a, b, numbers.below(9) as i64 - 7)
            };
            steps.push(step);
            add(&mut c, step.0, step.1, step.2, &format!("step {k}"));
            let mut fresh = constraints(grid, &pinned);
            for (j, &(a, b, d)) in steps.iter().enumerate() {
                add(&mut fresh, a, b, d, &format!("step {j}"));
            }
            for _ in 0..3 {
                let before = names[numbers.below(names.len())];
                let after = names[numbers.below(names.len())];
                assert_eq!(
                    c.distance(before, after),
                    fresh.distance(before, after),
                    "case {case}, step {k}: {before} to {after}"
                );
            }
        }
    }
}

#[test]
fn least_with_a_reflection_takes_its_objective_then_each_tie_in_turn() {
    // least takes its objective first, c, then each tie in turn, a, then b.
    // a+b=2c with b>=a>=100 gives c>=100; at c=100 both endpoints
    // must be 100. This feasible point settles the remaining priorities.
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "a", 100, "a");
    add(&mut c, "$zero", "b", 100, "b");
    add(&mut c, "a", "b", 0, "b right of a");
    c.reflected_about("a", "b", "c", "a and b about c", &[], "");
    let abc = |c: &mut Constraints<Native>| {
        named(
            c.least(&terms(&[("c", 1)]), &[], &names(&["a", "b"])),
            &["a", "b", "c"],
        )
    };
    assert_eq!(abc(&mut c), Ok(wide(&[("a", 100), ("b", 100), ("c", 100)])));
    // To distinguish the priorities, also require a+c=400 and b>=a+40.
    // Then c=400-a and b=800-3a, so b>=a+40 gives a<=190.
    // Centre first minimizes c at a=190: (a,b,c)=(190,230,210).
    // With a first instead, its lower bound wins: (a,b,c)=(100,500,300).
    c.summed(&terms(&[("a", 1), ("c", 1)]), 400, "fixed sum", &[])
        .expect("stated");
    add(&mut c, "a", "b", 40, "b farther right of a");
    assert_eq!(abc(&mut c), Ok(wide(&[("a", 190), ("b", 230), ("c", 210)])));
    assert_eq!(
        named(
            c.least(&terms(&[("a", 1)]), &[], &names(&["b", "c"])),
            &["b", "c", "a"]
        ),
        Ok(wide(&[("b", 500), ("c", 300), ("a", 100)]))
    );
}

/// Enumerate the integral square directly, without reading production
/// rows, evaluating their coefficients, or calling a solver for the oracle.
fn small_pairs(radius: i64, holds: impl Fn(i64, i64) -> bool) -> Vec<(i64, i64)> {
    let mut points = Vec::new();
    for a in -radius..=radius {
        for b in -radius..=radius {
            if holds(a, b) {
                points.push((a, b));
            }
        }
    }
    points
}

fn small_domain(grid: i64, radius: i64) -> Constraints<Native> {
    let mut c = constraints(grid, &[]);
    for name in ["a", "b"] {
        add(&mut c, "$zero", name, -radius * grid, "lower");
        add(&mut c, name, "$zero", -radius * grid, "upper");
    }
    c
}

fn coordinate(point: &[(String, i128)], name: &str) -> i128 {
    point
        .iter()
        .find(|(n, _)| n == name)
        .expect("a coordinate")
        .1
}

/// Proof queries range over the whole feasible set, rather than the
/// optimum alone. Opposite queries exercise both signs of the gap.
fn assert_pair_bounds(c: &mut Constraints<Native>, points: &[(i64, i64)], grid: i64) {
    let forward = points.iter().map(|&(a, b)| b - a).min().unwrap();
    let reverse = points.iter().map(|&(a, b)| a - b).min().unwrap();
    assert_eq!(c.bound("a", "b"), Ok(Some(i128::from(forward * grid))));
    assert_eq!(c.bound("b", "a"), Ok(Some(i128::from(reverse * grid))));
}

#[test]
fn bounded_difference_systems_match_their_enumerated_feasible_sets() {
    for ab in -2..=2 {
        for ba in -2..=2 {
            let points = small_pairs(2, |a, b| b >= a + ab && a >= b + ba);
            let mut c = small_domain(1, 2);
            add(&mut c, "a", "b", ab, "a before b");
            add(&mut c, "b", "a", ba, "b before a");
            if points.is_empty() {
                // ab+ba>0 would require 0>=ab+ba. Enumeration also
                // accounts for the explicit finite windows.
                assert!(
                    matches!(c.solve(), Err(Error::Constraint { .. })),
                    "{ab},{ba}"
                );
                continue;
            }
            let point = c.solve().expect("enumerated feasible system");
            let a = coordinate(&point, "a");
            let b = coordinate(&point, "b");
            assert!(points.iter().any(|&(x, y)| (a, b) == (x.into(), y.into())));
            // Difference constraints have simultaneous componentwise
            // minima: they are closed under pointwise minimum.
            assert_eq!(a, i128::from(points.iter().map(|p| p.0).min().unwrap()));
            assert_eq!(b, i128::from(points.iter().map(|p| p.1).min().unwrap()));
            assert_pair_bounds(&mut c, &points, 1);
            // This path proof is an independent API from metric queries.
            let paths = c.from_variable("a").expect("difference paths");
            assert_eq!(
                paths.get("b"),
                Some(&i128::from(
                    points.iter().map(|&(a, b)| b - a).min().unwrap()
                ))
            );
        }
    }
}

#[test]
fn reflected_optima_and_clearances_match_integer_enumeration_on_both_grids() {
    for grid in [1, 5] {
        for total in -2..=2 {
            for gap in 0..=2 {
                let points = small_pairs(2, |a, b| a + b == total && b >= a + gap);
                let mut c = small_domain(grid, 2);
                add(&mut c, "a", "b", gap * grid, "ordered endpoints");
                c.reflected(
                    "a",
                    "b",
                    i128::from(total * grid),
                    "counterparts",
                    &[],
                    &[],
                    "",
                )
                .expect("integral reflection");
                // Minimize the gap first, then graph-order a,b. For
                // example total=0,gap=0 selects (0,0), whereas a first
                // alone would select (-2,2). Enumeration states this
                // objective without consulting the lowering's evaluator.
                c.objective.insert(s("a"), -1);
                c.objective.insert(s("b"), 1);
                c.ties = names(&["a", "b"]);
                let &(a, b) = points.iter().min_by_key(|&&(a, b)| (b - a, a, b)).unwrap();
                let point = c.solve().expect("enumerated reflected system");
                assert_eq!(
                    (coordinate(&point, "a"), coordinate(&point, "b")),
                    (i128::from(a * grid), i128::from(b * grid)),
                    "grid={grid}, total={total}, gap={gap}"
                );
                assert_pair_bounds(&mut c, &points, grid);
            }
        }
    }
}

#[test]
fn a_reflected_pair_has_a_legal_point_without_a_guaranteed_side() {
    let points = small_pairs(2, |a, b| a + b == 0);
    let mut c = small_domain(5, 2);
    c.reflected("a", "b", 0, "counterparts", &[], &[], "")
        .unwrap();
    let point = c.solve().expect("legal reflected pair");
    // a's graph tie selects -2*5 and reflection gives b=2*5. But
    // both (-2,2) and (2,-2) are feasible, so neither side is an order:
    // min(b-a)=min(a-b)=-4 grid steps, or -20 nm.
    assert_eq!(
        (coordinate(&point, "a"), coordinate(&point, "b")),
        (-10, 10)
    );
    assert_pair_bounds(&mut c, &points, 5);
    assert_eq!(c.bound("a", "b"), Ok(Some(-20)));
    assert_eq!(c.bound("b", "a"), Ok(Some(-20)));
    // Two ordinary grid coordinates sum to a multiple of 5, never 3.
    assert_eq!(
        constraints(5, &[]).reflected("a", "b", 3, "off grid", &[], &[], ""),
        Err(Error::held(Held::ReflectionGrid, "off grid"))
    );
}

#[test]
fn two_reflections_share_the_centre_that_the_first_pair_determines() {
    let mut c = constraints(5, &[]);
    for (name, value) in [("a", 0), ("b", 50), ("p", 10)] {
        add(&mut c, "$zero", name, value, "fixed lower");
        add(&mut c, name, "$zero", -value, "fixed upper");
    }
    c.reflected_about("a", "b", "m", "first pair", &[], "");
    c.reflected_about("p", "q", "m", "second pair", &[], "");
    let point = c.solve().expect("shared free centre");
    // a+b=2m gives 0+50=2m, so m=25; p+q=2m gives q=50-10=40.
    // Every value is a multiple of 5, hence this is an integral witness.
    // The adjacent odd-grid contradiction is covered by
    // a_contradiction_only_on_the_grid, including its rational witness.
    assert_eq!((coordinate(&point, "m"), coordinate(&point, "q")), (25, 40));
}

#[test]
fn a_reflected_absolute_gap_rounds_an_odd_lower_bound_up_to_even() {
    let points = small_pairs(3, |a, b| a + b == 0 && b >= a + 3);
    for grid in [1, 5] {
        let mut c = small_domain(grid, 3);
        add(&mut c, "a", "b", 3 * grid, "order");
        c.reflected("a", "b", 0, "mirror", &[], &[], "").unwrap();
        c.at_least_apart("gap", "a", "b", "reach", &[], "");
        c.objective.insert(s("gap"), 1);
        c.ties = names(&["a", "b"]);
        // b=-a makes b-a=-2a even in grid units. The least even
        // integer >=3 is 4, attained by (-2,2). In [-3,3], -2a>=3
        // leaves a=-3 or -2, so the only other pair is (-3,3), gap 6.
        // Minimizing a before the gap, or ignoring the gap objective,
        // would choose (-3,3). Gap first must instead select (-2,2).
        assert_eq!(points, [(-3, 3), (-2, 2)]);
        let point = c.solve().expect("even gap");
        assert_eq!(
            (coordinate(&point, "a"), coordinate(&point, "b")),
            (i128::from(-2 * grid), i128::from(2 * grid))
        );
        assert_eq!(
            coordinate(&point, "b") - coordinate(&point, "a"),
            i128::from(4 * grid)
        );
        assert_eq!(coordinate(&point, "gap"), i128::from(4 * grid));
        assert_pair_bounds(&mut c, &points, grid);
    }
}

#[test]
fn a_signed_grid_solution_does_not_anchor_a_new_one_sided_coordinate() {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", -13, "low");
    add(&mut c, "a", "$zero", -7, "high");
    // -13<=a<=7: the least multiple of 5 is -10.
    assert_eq!(
        c.solve().expect("signed window"),
        wide(&[("$zero", 0), ("a", -10)])
    );
    add(&mut c, "free", "a", 0, "one-sided bound");
    // free<=a is only an upper bound. The previous point supplies no
    // lower anchor for the new coordinate; inspect this second result.
    assert_eq!(c.solve(), Err(Error::Unanchored(names(&["free"]))));
}

#[test]
fn an_objectives_zero_cost_coordinate_still_gets_its_graph_tie() {
    for bounded in [true, false] {
        let mut c = constraints(1, &[]);
        for name in ["v1", "v2", "v7"] {
            add(&mut c, "$zero", name, 0, "after origin");
        }
        if bounded {
            add(&mut c, "v7", "v0", 4, "v0 after v7");
        }
        for (a, b, gap) in [
            ("v6", "v5", 3),
            ("v6", "v3", -2),
            ("v7", "v4", 1),
            ("v4", "v7", -1),
            ("v1", "v6", 5),
            ("v0", "$zero", -50),
        ] {
            add(&mut c, a, b, gap, "wire relation");
        }
        c.reflected("v2", "v2", 0, "on axis", &[], &[], "").unwrap();
        for (name, cost) in [
            ("v0", 0),
            ("v1", 1),
            ("v2", 0),
            ("v3", 1),
            ("v4", 1),
            ("v5", 1),
            ("v6", 0),
            ("v7", -1),
        ] {
            c.objective.insert(s(name), cost);
        }
        c.ties = names(&["v5", "v1", "v3", "v7", "v6", "v2", "v0", "v4"]);
        // v4=v7+1 cancels v7's objective cost; v2=0. The remaining
        // objective v1+v3+v5+1 >= v1+2v6+2 >= 3v1+12 is minimized
        // at v1=0,v6=5,v3=3,v5=8. The ties then set v7=0,v4=1.
        // v0 contributes no wire cost: its own tie must select 4 from
        // [v7+4,50], or report a missing lower anchor without that row.
        if bounded {
            let point = c.solve().expect("zero-cost coordinate bounded");
            for (name, value) in [
                ("v0", 4),
                ("v1", 0),
                ("v2", 0),
                ("v3", 3),
                ("v4", 1),
                ("v5", 8),
                ("v6", 5),
                ("v7", 0),
            ] {
                assert_eq!(coordinate(&point, name), value);
            }
        } else {
            assert_eq!(c.solve(), Err(Error::Unanchored(names(&["v0"]))));
        }
    }
}

/// A solver that no call may reach: a solve of differences alone is
/// exact without one.
#[derive(Clone)]
struct NoSolver;

impl Solver for NoSolver {
    fn minimize(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _objective: &cpsat::Objective<'_>,
        _hint: &[i64],
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        panic!("a solve of differences alone calls no solver")
    }

    fn solve(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _levels: &cpsat::Levels<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        panic!("a solve of differences alone calls no solver")
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        panic!("a solve of differences alone calls no solver")
    }
}

/// A wire from p to q, at least a grid step long, its length q - p the
/// objective, p's point within `p` and q's within `q`, each `(low, high)`
/// in nm from `from`.
fn windowed<S: Solver + Clone>(c: &mut Constraints<S>, from: &str, p: (i64, i64), q: (i64, i64)) {
    for (name, (low, high)) in [("p", p), ("q", q)] {
        add(c, from, name, low, "within its window");
        add(c, name, from, -high, "within its window");
    }
    add(c, "p", "q", c.grid, "the wire's positive length");
    c.objective.insert(s("q"), 1);
    c.objective.insert(s("p"), -1);
}

/// The point at `names`.
fn at(point: &[(String, i128)], names: &[&str]) -> Vec<i128> {
    names.iter().map(|n| coordinate(point, n)).collect()
}

#[test]
fn a_wire_of_differences_alone_is_as_short_as_its_windows_let_it() {
    // On a grid of 5, p within -1270 and -730 nm, q within 730 and 1270:
    // the wire's length, q - p, is least, 1460, at p = -730 and q = 730,
    // each at its window's inner edge; the least point of the
    // differences, where no objective counts, is p = -1270 and q = 730,
    // 2000 long, as passes_tests' program_wiring wire was drawn. No solver
    // is called.
    let mut c = Constraints::new(5, &[], NoSolver);
    windowed(&mut c, "$zero", (-1270, -730), (730, 1270));
    let point = c.solve().expect("a point");
    assert_eq!(at(&point, &["p", "q"]), [-730, 730]);
    assert!(c.metric.is_none());
    c.objective = Ordered::new();
    let point = c.solve().expect("a point");
    assert_eq!(at(&point, &["p", "q"]), [-1270, 730]);
}

#[test]
fn a_pinned_row_holds_the_windows_that_it_carries_where_it_stands() {
    // p's window rides on a row pinned at 1000, from -270 to 270 past it;
    // q's is 2000 to 2500: the wire is least at p = 1270, its window's
    // right edge at the row's place, and q = 2000. A solve that read the
    // row at 0 would put p at 270, and one without the objective at 730.
    let mut c = Constraints::new(5, &[("$row.r", 1000)], NoSolver);
    add(&mut c, "$row.r", "p", -270, "p's window");
    add(&mut c, "p", "$row.r", -270, "p's window");
    add(&mut c, "$zero", "q", 2000, "q's window");
    add(&mut c, "q", "$zero", -2500, "q's window");
    add(&mut c, "p", "q", 5, "the wire's positive length");
    c.objective.insert(s("q"), 1);
    c.objective.insert(s("p"), -1);
    let point = c.solve().expect("a point");
    assert_eq!(at(&point, &["p", "q"]), [1270, 2000]);
}

/// p within -50 and 0 nm, q within -25 and 50, a wire from p to q, and
/// r at least 10 past q, at most 100, its ties `ties`.
fn wired<S: Solver + Clone>(c: &mut Constraints<S>, ties: &[&str]) {
    windowed(c, "$zero", (-50, 0), (-25, 50));
    add(c, "q", "r", 10, "r past q");
    add(c, "r", "$zero", -100, "r up to 100");
    c.ties = names(ties);
}

#[test]
fn of_several_optima_the_solve_takes_the_least_as_the_metrics_ties_do() {
    // On a grid of 5 (`wired`): the wire is least, 5 long, wherever q = p
    // + 5 with p from -30 to 0. Of those, the least, each variable as low
    // as it can be, is p = -30, q = -25 and r = -15: what the metric's
    // ties give in either order, the inert w = 0 making the solve the
    // metric's. The differences' least point is p = -50 and q = -25, 25
    // long; an optimum other than the least, as p = 0, q = 5 and r = 15,
    // keeps the wire as short.
    for ties in [["p", "q", "r"], ["r", "q", "p"]] {
        let mut exact = Constraints::new(5, &[], NoSolver);
        wired(&mut exact, &ties);
        let point = exact.solve().expect("a point");
        assert_eq!(at(&point, &["p", "q", "r"]), [-30, -25, -15], "{ties:?}");
        let mut metric = constraints(5, &[]);
        wired(&mut metric, &ties);
        metric
            .summed(&terms(&[("w", 1)]), 0, "w at the origin", &[])
            .expect("stated");
        let solved = metric.solve().expect("a point");
        assert_eq!(at(&solved, &["p", "q", "r"]), [-30, -25, -15], "{ties:?}");
    }
}

#[test]
fn a_coordinate_that_only_the_objective_anchors_stands_at_its_least() {
    // a = 0 and f at most 10 below it, a wire from f to a: no path of
    // differences leads to f from the origin, but the objective, a - f,
    // raises f to -10, where the wire is least, as a column left of a row
    // stands against its order (decisions/routing.md, "The lowering's
    // objective is lexicographic: ..."); the metric's solve, with a sum,
    // stands it there too. Anchored at -50 at least, f stands at -10 as
    // well. g, at most a too but of no wire, is free at the least, so
    // Unanchored, f with it no longer.
    for anchored in [false, true] {
        let mut c = Constraints::new(5, &[], NoSolver);
        add(&mut c, "$zero", "a", 0, "a at the origin");
        add(&mut c, "a", "$zero", 0, "a at the origin");
        add(&mut c, "f", "a", 10, "the wire's positive length");
        c.objective.insert(s("a"), 1);
        c.objective.insert(s("f"), -1);
        if anchored {
            add(&mut c, "$zero", "f", -50, "f's window");
        }
        let point = c.solve().expect("a point");
        assert_eq!(at(&point, &["a", "f"]), [0, -10], "{anchored}");
        if !anchored {
            let mut metric = constraints(5, &[]);
            add(&mut metric, "$zero", "a", 0, "a at the origin");
            add(&mut metric, "a", "$zero", 0, "a at the origin");
            add(&mut metric, "f", "a", 10, "the wire's positive length");
            metric.objective.insert(s("a"), 1);
            metric.objective.insert(s("f"), -1);
            metric
                .summed(&terms(&[("a", 1)]), 0, "a at the origin", &[])
                .expect("stated");
            let solved = metric.solve().expect("a point");
            assert_eq!(at(&solved, &["a", "f"]), [0, -10]);
            add(&mut c, "g", "a", 0, "g at most a");
            assert_eq!(c.solve(), Err(Error::Unanchored(names(&["g"]))));
        }
    }
}

/// q from 0 to 50 and p at most q - 5, a wire from p to q, tied in the
/// order of `ties`.
fn interval<S: Solver + Clone>(c: &mut Constraints<S>, ties: &[&str]) {
    add(c, "$zero", "q", 0, "q at least 0");
    add(c, "q", "$zero", -50, "q at most 50");
    add(c, "p", "q", 5, "the wire's positive length");
    c.objective.insert(s("q"), 1);
    c.objective.insert(s("p"), -1);
    c.ties = names(ties);
}

#[test]
fn where_every_coordinate_ties_both_solves_take_the_least_of_the_optima() {
    // On a grid of 5 (`interval`), q from 0 to 50 and p at most q - 5, a
    // wire from p to q: no difference leads to p from the origin, and the
    // wire is least, 5 long, wherever p = q - 5, from (-5, 0) to (45, 50).
    // Where every coordinate ties, each as low as it can be in turn, in
    // either order, both solves take the least of those, (-5, 0): the
    // differences' exact solve, and the metric's, the inert w = 0 making
    // the solve its. A decide pass, whose ties are first its choices',
    // orders' and rows', may keep another of them (decisions/routing.md,
    // "The lowering's objective is lexicographic: ...").
    for ties in [["p", "q"], ["q", "p"]] {
        let mut exact = Constraints::new(5, &[], NoSolver);
        interval(&mut exact, &ties);
        let point = exact.solve().expect("a point");
        assert_eq!(at(&point, &["p", "q"]), [-5, 0], "{ties:?}");
        let mut metric = constraints(5, &[]);
        interval(&mut metric, &ties);
        metric
            .summed(&terms(&[("w", 1)]), 0, "w at the origin", &[])
            .expect("stated");
        let solved = metric.solve().expect("a point");
        assert_eq!(at(&solved, &["p", "q"]), [-5, 0], "{ties:?}");
    }
}

/// p within 2^40 and 2^40 + 100 nm, q within 2^41 and 2^41 + 100, a wire
/// from p to q, m at least 2^62 past q and n at least 2^62 past m.
fn far<S: Solver + Clone>(c: &mut Constraints<S>) {
    let (p, q, big) = (1_i64 << 40, 1_i64 << 41, 1_i64 << 62);
    windowed(c, "$zero", (p, p + 100), (q, q + 100));
    add(c, "q", "m", big, "m past q");
    add(c, "m", "n", big, "n past m");
}

#[test]
fn a_solve_of_differences_alone_is_exact_past_the_box_and_64_bits() {
    // On a grid of 1 (`far`), past half the metric's box of 2^31 grid
    // steps: the wire is least at p = 2^40 + 100 and q = 2^41, m and n at
    // their least, n past 64 bits. The metric's solve of the same system,
    // the inert w = 0 making it so, has no point within its box.
    let mut exact = Constraints::new(1, &[], NoSolver);
    far(&mut exact);
    let point = exact.solve().expect("a point");
    let (p, q, big) = (1_i128 << 40, 1_i128 << 41, 1_i128 << 62);
    assert_eq!(
        at(&point, &["p", "q", "m", "n"]),
        [p + 100, q, q + big, q + 2 * big]
    );
    let mut metric = constraints(1, &[]);
    far(&mut metric);
    metric
        .summed(&terms(&[("w", 1)]), 0, "w at the origin", &[])
        .expect("stated");
    let conflict = conflict_of(metric.solve());
    assert!(reasons(&conflict).contains(&metric::BOX_REASON));
}

#[test]
fn an_objective_without_a_least_is_a_fault_of_the_lowering() {
    // a at least 0 and nothing above it, its cost -1, a wire's near end
    // without the wire: no least, a moving up without bound.
    let mut c = Constraints::new(5, &[], NoSolver);
    add(&mut c, "$zero", "a", 0, "a past the origin");
    c.objective.insert(s("a"), -1);
    let found = c.solve();
    assert_eq!(
        found.expect_err("no least").message().expect("a message"),
        "the objective has no least over the differences: ['a'] move without bound, each \
         step lowering it, where each wire's own difference bounds its length: a fault of \
         the lowering"
    );
    assert!(matches!(c.solve(), Err(Error::Fault(_))));
}

#[test]
fn the_solve_of_differences_alone_is_the_least_of_every_optimum_enumerated() {
    // Systems of a, b and c, each within 4 grid steps of the origin on a
    // grid of 5, with differences between them of -22 to 13 nm, rounded up
    // to the grid as the solve holds them, and costs of -3 to 3: every
    // point of the grid within those windows, enumerated; the least of
    // the costs among those that hold the differences, and of those at
    // it, the least of each variable. The solve gives that point, and the
    // metric's solve too, the inert w = 0 making it so.
    let grid = 5;
    let names = ["a", "b", "c"];
    let (mut held, mut several) = (0, 0);
    for case in 0..500_u64 {
        let mut numbers = case
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut next = |n: u64| {
            numbers ^= numbers << 13;
            numbers ^= numbers >> 7;
            numbers ^= numbers << 17;
            numbers % n
        };
        let mut edges: Vec<(usize, usize, i64)> = Vec::new();
        for _ in 0..2 + next(4) {
            let (before, after) = (next(3) as usize, next(3) as usize);
            edges.push((before, after, next(36) as i64 - 22));
        }
        let costs: Vec<i64> = (0..3).map(|_| next(7) as i64 - 3).collect();
        let mut exact = Constraints::new(grid, &[], NoSolver);
        enumerated(&mut exact, &names, &edges, &costs);
        let mut metric = constraints(grid, &[]);
        enumerated(&mut metric, &names, &edges, &costs);
        // The grid's points, by steps from -4 to 4.
        let mut at_least: Option<(i64, Vec<[i64; 3]>)> = None;
        for k in 0..729 {
            let point = [k % 9, k / 9 % 9, k / 81].map(|s| (s - 4) * grid);
            if !edges.iter().all(|&(b, a, d)| point[a] - point[b] >= d) {
                continue;
            }
            let cost: i64 = (0..3).map(|v| costs[v] * point[v]).sum();
            match &mut at_least {
                Some((least, points)) if cost == *least => points.push(point),
                Some((least, _)) if cost > *least => {}
                _ => at_least = Some((cost, vec![point])),
            }
        }
        let Some((_, points)) = at_least else {
            assert!(matches!(exact.solve(), Err(Error::Constraint { .. })));
            continue;
        };
        held += 1;
        several += usize::from(points.len() > 1);
        let least: Vec<i128> = (0..3)
            .map(|v| i128::from(points.iter().map(|p| p[v]).min().expect("a point")))
            .collect();
        let point = exact.solve().expect("a point");
        assert_eq!(at(&point, &names), least, "case {case}");
        metric
            .summed(&terms(&[("w", 1)]), 0, "w at the origin", &[])
            .expect("stated");
        let solved = metric.solve().expect("a point");
        assert_eq!(at(&solved, &names), least, "case {case}");
    }
    assert!(held > 230 && several > 80, "{held} {several}");
}

/// `names`, each within 4 grid steps of the origin, `edges` between
/// them, each `(before, after, distance)` by their places, and `costs`,
/// each name's; its ties the names reversed.
fn enumerated<S: Solver + Clone>(
    c: &mut Constraints<S>,
    names: &[&str],
    edges: &[(usize, usize, i64)],
    costs: &[i64],
) {
    for name in names {
        add(c, "$zero", name, -4 * c.grid, "its window");
        add(c, name, "$zero", -4 * c.grid, "its window");
    }
    for &(before, after, distance) in edges {
        add(c, names[before], names[after], distance, "a difference");
    }
    for (name, &cost) in names.iter().zip(costs) {
        c.objective.insert(s(name), cost);
    }
    c.ties = names.iter().rev().map(|n| s(n)).collect();
}

#[derive(Clone)]
struct InfeasibleQuery;

impl Solver for InfeasibleQuery {
    fn minimize(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _objective: &cpsat::Objective<'_>,
        _hint: &[i64],
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        Ok(cpsat::Solution {
            outcome: cpsat::Outcome::Infeasible,
            objective: 0,
            point: Vec::new(),
            work: 0.0,
            conflicts: 0,
        })
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget, limits)
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        panic!("a solver fault must not be narrowed into a geometry conflict")
    }
}

#[test]
fn an_infeasible_clearance_query_after_a_feasible_solve_is_a_solver_fault() {
    let mut c = Constraints::new(1, &[], InfeasibleQuery);
    add(&mut c, "$zero", "a", 0, "a at least zero");
    add(&mut c, "a", "b", 1, "b after a");
    c.reflected("a", "b", 4, "about two", &[], &[], "").unwrap();
    // a>=0,b>=a+1,a+b=4 leave exactly (0,4),(1,3). Graph-order a
    // selects (0,4), an explicit feasible witness before the bad query.
    let point = c.solve().expect("successful native solve");
    assert_eq!((coordinate(&point, "a"), coordinate(&point, "b")), (0, 4));
    // The injected minimum lies about this feasible set. The result must
    // name the clearance query, and must not become a geometry conflict.
    assert_eq!(
        c.bound("a", "b"),
        Err(Error::Fault(
            "the metric solver called the clearance query b - a infeasible, though the chosen \
         coordinates meet every row: a fault of the solver, not contradictory geometry"
                .into()
        ))
    );
}

/// a within 0 and 400 nm on a grid of 5, b held 100 past a, and c a's
/// mirror image about 500: c - a = 1000 - 2a, c - b = 900 - 2a and a - c
/// = 2a - 1000, which no path of differences bounds from below.
fn mirrored() -> Constraints<Native> {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", 0, "a from 0");
    add(&mut c, "a", "$zero", -400, "a up to 400");
    add(&mut c, "a", "b", 100, "b 100 past a");
    add(&mut c, "b", "a", -100, "b 100 past a");
    c.reflected("a", "c", 1000, "c a's mirror image", &[], &[], "")
        .expect("on the grid");
    c
}

/// The solves of the last solve's metric.
fn solves(c: &Constraints<Native>) -> i64 {
    c.metric.as_ref().expect("a metric").solves
}

#[test]
fn a_point_that_a_minimum_stood_at_refutes_a_proof_without_a_solve() {
    let mut c = mirrored();
    c.solve().expect("a point");
    let first = solves(&c);
    // c - a = 1000 - 2a is least, 200, at a = 400 alone: the point P =
    // (a, b, c) = (400, 500, 600). No point stood before it: a solve.
    assert_eq!(c.proves("a", "c", 200), Ok(true));
    assert_eq!(solves(&c), first + 1);
    // P's c - a is 200, not less than 200: it refutes nothing (a check by
    // `<=` would), and the least, cached, proves it again.
    assert_eq!(c.proves("a", "c", 200), Ok(true));
    // a - c is -200 at P, which refutes nothing at -500, but its least is
    // -1000, at a = 0 alone, Q = (0, 100, 1000): neither P nor a path of
    // differences proves it, and the metric's least refutes it, a solve.
    assert_eq!(c.proves("c", "a", -500), Ok(false));
    assert_eq!(solves(&c), first + 2);
    // c - b = 900 - 2a is 100 at P and 900 at Q: P refutes 150 without a
    // solve, where Q alone, or the greater of the two, wouldn't.
    assert_eq!(c.proves("b", "c", 150), Ok(false));
    assert_eq!(solves(&c), first + 2);
    // Neither P nor Q is below 50: 100 and 900 nm. A check that read P in
    // grid steps, 20, or b - c, its sign turned, -100, would refute it. So
    // a solve, whose least, 100, proves it.
    assert_eq!(c.proves("b", "c", 50), Ok(true));
    assert_eq!(solves(&c), first + 3);
}

#[test]
fn a_point_of_the_metric_before_a_settle_refutes_nothing_after_it() {
    // `mirrored`, with a choice: a up to 100, or from 300. The tie takes a
    // at 0, in the first option, which settling keeps.
    let mut c = mirrored();
    c.one_of(
        "side",
        Chooses::FrameSide,
        &[
            vec![Wide::new("a", "$zero", -100, "a up to 100", &[])],
            vec![Wide::new("$zero", "a", 300, "a from 300", &[])],
        ],
        "a off the middle",
        &[],
        10_000,
        None,
    )
    .expect("a choice of 64 bits");
    c.ties = names(&["a"]);
    let point = c.solve().expect("a point");
    assert!(point.contains(&(s("a"), 0)));
    // Before the settle, a may stand at 400, by the second option, where
    // c - a is 200: the least, at that point.
    assert_eq!(c.proves("a", "c", 200), Ok(true));
    assert_eq!(c.proves("a", "c", 201), Ok(false));
    c.settle(&point).expect("settled");
    // After it, a is at most 100, so c - a at least 800. The point at 400
    // is the metric's before, whose 200 would refute 500.
    assert_eq!(c.proves("a", "c", 500), Ok(true));
    assert_eq!(c.proves("a", "c", 800), Ok(true));
    assert_eq!(c.proves("a", "c", 801), Ok(false));
}

#[test]
fn a_proof_by_the_points_or_the_metric_is_the_exact_least() {
    // Small systems, their integral points enumerated and each pair's
    // least difference taken from them, without the lowering: a, b and c
    // within [-2, 2] grid steps, a + b = total, c at least gap past a.
    // Each pair is asked about its least in rounds, from above it to below,
    // so that the points of other pairs' minima refute some before their
    // own minimum is solved. Every answer is the exact least's: proven
    // where least * grid >= need.
    let pairs = [
        ("a", "b"),
        ("b", "a"),
        ("a", "c"),
        ("c", "a"),
        ("b", "c"),
        ("c", "b"),
    ];
    let at = |point: &[i64; 3], name: &str| point[usize::from(name.as_bytes()[0] - b'a')];
    let (mut asked, mut proven, mut refuted) = (0, 0, 0);
    for grid in [1, 5] {
        for total in -2..=2 {
            for gap in -1..=2 {
                let mut points: Vec<[i64; 3]> = Vec::new();
                for a in -2..=2 {
                    for b in -2..=2 {
                        for cc in -2..=2 {
                            if a + b == total && cc >= a + gap {
                                points.push([a, b, cc]);
                            }
                        }
                    }
                }
                if points.is_empty() {
                    continue;
                }
                let mut c = constraints(grid, &[]);
                for name in ["a", "b", "c"] {
                    add(&mut c, "$zero", name, -2 * grid, "within -2 steps");
                    add(&mut c, name, "$zero", -2 * grid, "within 2 steps");
                }
                add(&mut c, "a", "c", gap * grid, "c past a");
                c.reflected("a", "b", i128::from(total * grid), "a + b", &[], &[], "")
                    .expect("on the grid");
                c.solve().expect("a point");
                let mut solved: BTreeSet<(&str, &str)> = BTreeSet::new();
                // Above the least, at it, just below it, and below it by a
                // step; on the grid of 5, a need off the grid either side.
                for (steps, off) in [(1, 0), (0, 1), (0, 0), (0, -1), (-1, 0)] {
                    if grid == 1 && off != 0 {
                        continue;
                    }
                    for &(x, y) in &pairs {
                        let least = points.iter().map(|p| at(p, y) - at(p, x)).min().unwrap();
                        let need = i128::from((least + steps) * grid + off);
                        let before = solves(&c);
                        let found = c.proves(x, y, need);
                        let expected = i128::from(least * grid) >= need;
                        assert_eq!(
                            found,
                            Ok(expected),
                            "grid {grid}, total {total}, gap {gap}: {y} - {x} >= {need}"
                        );
                        asked += 1;
                        proven += usize::from(expected);
                        if solves(&c) > before {
                            solved.insert((x, y));
                        } else if !solved.contains(&(x, y)) {
                            // No solve, and none of its own before: a point
                            // of another pair's minimum refuted it.
                            assert!(!expected);
                            refuted += 1;
                        }
                    }
                }
            }
        }
    }
    // Each of the 20 systems on each grid holds a point (a = min(0, total)
    // with b = total - a and c = 2 meets c >= a + 2 at worst); on the grid
    // of 1, 3 needs, on the grid of 5, all 5, for each of the 6 pairs.
    assert_eq!(asked, 20 * 6 * 3 + 20 * 6 * 5);
    assert!(proven > 0 && proven < asked);
    assert!(refuted > 0, "no point refuted a pair before its minimum");
}

#[test]
fn values_that_the_box_decides_are_refused() {
    let mut c = constraints(1, &[]);
    c.summed(&terms(&[("a", 1), ("t", -1)]), 50000, "a past t", &[])
        .expect("stated");
    c.summed(&terms(&[("y", 1), ("t", -75000)]), 0, "y with t", &[])
        .expect("stated");
    let found = c.least(&terms(&[("a", 1)]), &[], &[]);
    assert_eq!(found, Err(Error::BoxDependent(names(&["a"]))));
    assert_eq!(
        found.expect_err("refused").message().expect("a message"),
        "the values that the metric solve found for ['a'] hold only with other \
         coordinates beyond half its box, which nothing anchors: the box decides them"
    );
}

/// The native solver, counting its calls of `minimize`, shared by every
/// metric that a Constraints makes.
#[derive(Clone, Default)]
struct Counting(Rc<Cell<usize>>);

impl Solver for Counting {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        self.0.set(self.0.get() + 1);
        cpsat::minimize(rows, objective, hint, budget, limits)
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget, limits)
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget, limits)
    }
}

#[test]
fn values_of_differences_need_a_witness_too() {
    let half = cpsat::BOX / 2;
    let cases: [(&str, (&str, &str, i64)); 4] = [
        ("within", ("$zero", "b", half)),
        ("above", ("$zero", "b", half + 1)),
        ("below", ("$zero", "u", -half - 1)),
        ("free", ("w", "a", 0)),
    ];
    for (case, (a, b, distance)) in cases {
        let counting = Counting::default();
        let mut c = Constraints::new(1, &[], counting.clone());
        add(&mut c, "$zero", "a", 10, "a past 10");
        add(&mut c, a, b, distance, "another");
        let found = named(c.least(&terms(&[("a", 1)]), &[], &[]), &["a"]);
        if case == "above" {
            assert_eq!(found, Err(Error::BoxDependent(names(&["a"]))), "{case}");
        } else {
            assert_eq!(found, Ok(wide(&[("a", 10)])), "{case}");
        }
        assert_eq!(counting.0.get(), usize::from(case != "within"), "{case}");
    }
}

#[test]
fn least_without_a_point_narrows_to_its_conflict() {
    // a >= 100 and b >= 0 contradict a + b = 50, each of the three needed:
    // the conflict that a room of none says (`least_gaps::unsolved`).
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "a", 100, "a");
    add(&mut c, "$zero", "b", 0, "b");
    c.reflected("a", "b", 50, "a + b", &[], &[], "")
        .expect("stated");
    let conflict = conflict_of(c.least(&terms(&[("b", 1)]), &[], &names(&["a"])));
    let mut found = reasons(&conflict);
    found.sort_unstable();
    assert_eq!(found, ["a", "a + b", "b"]);
}

/// x, a column 100 nm wide, between `low` and `high` nm, which a wire's
/// length pulls to the origin, and a choice that keeps it off a gate from
/// -200 to 200 nm.
fn boxed(c: &mut Constraints<Native>, low: i64, high: i64) {
    add(c, "$zero", "x", low, "x from low");
    add(c, "x", "$zero", -high, "x up to high");
    c.at_least_apart("length", "x", "$zero", "x's wire", &[], "");
    c.objective.insert(s("length"), 1);
    c.ties = names(&["x"]);
    c.one_of(
        "gate",
        Chooses::SameMetal,
        &[
            vec![Wide::new("x", "$zero", 250, "x left of the gate", &["x"])],
            vec![Wide::new("$zero", "x", 250, "x right of the gate", &["x"])],
        ],
        "x off the gate",
        &names(&["x"]),
        10_000,
        None,
    )
    .expect("a choice of 64 bits");
}

#[test]
fn the_solve_chooses_the_option_that_its_objective_and_ties_give() {
    // The gate requires x<=-250 or x>=250. Minimize |x|, then x.
    // [-100,1000] leaves only +250; [-1000,100] leaves only -250;
    // [-1000,1000] permits both and the x tie selects -250.
    for (low, high, want) in [(-100, 1000, 250), (-1000, 100, -250), (-1000, 1000, -250)] {
        let mut c = constraints(5, &[]);
        boxed(&mut c, low, high);
        assert_eq!(c.choices.len(), 1);
        let point = c.solve().expect("solved");
        let solved = c.settle(&point).expect("settled");
        assert!(solved.contains(&(s("x"), want)), "{low} {high}");
        assert!(c.choices.is_empty());
        assert!(!solved.iter().any(|(n, _)| n.starts_with(CHOICE)));
        assert!(!c.variables.iter().any(|n| n.starts_with(CHOICE)));
        let word = if want > 0 { "right" } else { "left" };
        let edges: Vec<&str> = c.edges.iter().map(|e| e.reason.as_str()).collect();
        assert!(edges.contains(&format!("x {word} of the gate").as_str()));
    }
}

#[test]
fn options_that_the_pinned_variables_decide() {
    let mut c = constraints(5, &[("$row.pair", 1000)]);
    let none: &[String] = &[];
    c.one_of(
        "one",
        Chooses::SameMetal,
        &[
            vec![Wide::new(
                "$row.pair",
                "$zero",
                0,
                "the row below the origin",
                &[],
            )],
            vec![Wide::new("$zero", "x", 300, "x right of 300", &[])],
        ],
        "one of two",
        none,
        10_000,
        None,
    )
    .expect("a choice of 64 bits");
    assert!(c.choices.is_empty());
    let edges: Vec<&str> = c.edges.iter().map(|e| e.reason.as_str()).collect();
    assert_eq!(edges, ["x right of 300"]);
    let mut held = constraints(5, &[("$row.pair", 1000)]);
    held.one_of(
        "two",
        Chooses::SameMetal,
        &[
            vec![Wide::new(
                "$zero",
                "$row.pair",
                500,
                "the row above 500",
                &[],
            )],
            vec![Wide::new("$zero", "x", 300, "x right of 300", &[])],
        ],
        "one of two",
        none,
        10_000,
        None,
    )
    .expect("a choice of 64 bits");
    assert!(held.choices.is_empty() && held.edges.is_empty() && held.sums().is_empty());
}

#[test]
fn a_choice_that_cant_hold_says_so_whichever_option_it_takes() {
    let mut c = constraints(5, &[]);
    boxed(&mut c, -100, 100);
    let conflict = conflict_of(c.solve());
    assert!(conflict.chooses);
    let mut found = reasons(&conflict);
    found.sort();
    assert_eq!(
        found,
        [
            "x from low",
            "x left of the gate",
            "x off the gate",
            "x right of the gate",
            "x up to high",
        ]
    );
}

#[test]
fn freed_states_a_choice_whole_for_the_least_room() {
    fn stated(c: &mut Constraints<Native>, left: Option<&[usize]>) {
        add(c, "$zero", "t", 400, "t from 400");
        add(c, "t", "$zero", -1000, "t up to 1000");
        add(c, "$row.lower", "u", 50, "u above the lower row");
        add(c, "u", "$row.upper", 900, "the row 900 nm above u");
        c.one_of(
            "track",
            Chooses::SameMetal,
            &[
                vec![Wide::new("t", "$row.upper", 10, "t below the gates", &[])],
                vec![Wide::new("$row.upper", "t", 110, "t above the gates", &[])],
            ],
            "t off the gates",
            &[],
            10_000,
            left,
        )
        .expect("a choice of 64 bits");
    }
    let mut placed = constraints(5, &[("$row.lower", 0), ("$row.upper", 300)]);
    stated(&mut placed, Some(&[1]));
    assert!(placed.edges.iter().any(|e| e.reason == "t above the gates"));
    assert!(placed.choices.is_empty());
    let mut freed = placed.freed(&names(&["$row.upper"]), None).expect("freed");
    add(
        &mut freed,
        "$row.lower",
        "$row.upper",
        300,
        "as far apart as placed",
    );
    assert_eq!(freed.choices.len(), 1);
    // u>=50 and upper>=u+900 imply upper>=950. At that least room,
    // u=50,t=410 satisfies t<=upper-10, as well as the replayed bound
    // t>=300+110=410 from the placed alternative's pinned row. Keeping
    // only that alternative at the free upper would instead require
    // t>=upper+110>=1060, contradicting t<=1000.
    assert_eq!(
        named(
            freed.least(&terms(&[("$row.upper", 1)]), &[], &[]),
            &["$row.upper"]
        ),
        Ok(wide(&[("$row.upper", 950)]))
    );
    for (name, value) in [("u", 50), ("t", 410)] {
        add(&mut freed, "$zero", name, value, "attaining lower");
        add(&mut freed, name, "$zero", -value, "attaining upper");
    }
    assert_eq!(
        named(
            freed.least(&terms(&[("$row.upper", 1)]), &[], &[]),
            &["$row.upper"]
        ),
        Ok(wide(&[("$row.upper", 950)]))
    );
    let mut pruned = constraints(5, &[("$row.lower", 0)]);
    stated(&mut pruned, Some(&[1]));
    add(
        &mut pruned,
        "$row.lower",
        "$row.upper",
        300,
        "as far apart as placed",
    );
    assert!(matches!(
        pruned.least(&terms(&[("$row.upper", 1)]), &[], &[]),
        Err(Error::Constraint { .. })
    ));
}

#[test]
fn transient_rows_hold_in_the_solve_until_settled() {
    let solver = Charged::default();
    let budgets = Rc::clone(&solver.budgets);
    let mut c = Constraints::new(5, &[], solver);
    add(&mut c, "$zero", "x", -1000, "x from -1000");
    add(&mut c, "x", "$zero", -1000, "x up to 1000");
    c.at_least_apart("length", "x", "$zero", "x's wire", &[], "");
    c.objective.insert(s("length"), 1);
    c.ties = names(&["x"]);
    let side = format!("{CHOICE}side.0");
    c.transient(
        vec![
            Row::new(&[("x", 1), (&side, -400)], -300, None, "x right where side"),
            Row::new(&[("x", -1), (&side, 400)], 100, None, "x left elsewhere"),
        ],
        std::slice::from_ref(&side),
        &[],
    );
    // Transient rows are in grid steps. With side=0 they give
    // -300<=x<=-100; with side=1, 100<=x<=300. Thus in nm the
    // nearest legal values are +/-500. |x| ties, then x selects -500.
    let point = c.solve().expect("solved");
    assert!(point.contains(&(s("x"), -500)));
    let solved = c.settle(&point).expect("settled");
    assert!(solved.contains(&(s("x"), -500)));
    assert!(!solved.iter().any(|(name, _)| *name == side));
    // Settling removes the transient restrictions: x=0 is now a legal
    // half-box witness, with length=0. This is a result-level control
    // for their removal, independent of auxiliary vectors or row layout.
    // The metric that settling builds carries the solve's work, and what
    // it spent, the one solve, which a failure at a limit names.
    let carried = c.metric.as_mut().expect("a metric");
    assert_eq!(carried.work, Charged::WORK);
    let solve = metric::Spent {
        call: work::Call::Solve,
        calls: 1,
        units: Charged::WORK,
    };
    assert_eq!(carried.spent, [solve]);
    // One solve plus eleven witness queries spends 12*8.5=102 units;
    // another query crosses the carried budget of 110 (`Charged`'s) to 13*8.5=110.5.
    // Without carry, that last query would still succeed at 12*8.5.
    // The retained absolute-gap rows mean length>=|x| in grid units:
    // equality is legal at either sign, one step less is illegal.
    let witnesses = [
        (0, 0, true),
        (100, 100, true),
        (-100, 100, true),
        (100, 99, false),
        (-100, 99, false),
        (0, -1, false),
    ]
    .into_iter()
    .chain(std::iter::repeat_n((0, 0, true), 5));
    for (n, (x, length, expected)) in witnesses.enumerate() {
        assert_eq!(
            carried.anchored(&wide(&[("x", x), ("length", length)])),
            Ok(expected)
        );
        assert_eq!(carried.work, (n + 2) as f64 * Charged::WORK);
    }
    // Out of the budget, 110, the failure names the carried solve beside
    // the twelve points, the last the one that the budget stopped: a
    // metric that carried the work alone would name no solve.
    let budget = Err(Error::OutOfBudget(Box::new(metric::Limited {
        what: String::new(),
        limit: metric::Limit::Budget(110.0),
        spent: vec![
            solve,
            metric::Spent {
                call: work::Call::Anchored,
                calls: 12,
                units: 12.0 * Charged::WORK,
            },
        ],
    })));
    assert_eq!(carried.anchored(&wide(&[("x", 0)])), budget);
    assert_eq!(carried.work, 13.0 * Charged::WORK);
    assert_eq!(carried.anchored(&wide(&[("x", 0)])), budget);
    // Each actual native call must receive the remaining cumulative
    // budget, including the first query of the rebuilt metric.
    let received = budgets.borrow();
    assert_eq!(received.len(), 13);
    for (n, &budget) in received.iter().enumerate() {
        assert_eq!(budget, 110.0 - n as f64 * Charged::WORK);
    }
}

/// Keep native geometry answers but supply simple work charges, so a
/// carry regression is independent of the solver's precise search work.
#[derive(Clone, Default)]
struct Charged {
    budgets: Rc<RefCell<Vec<f64>>>,
}

impl Charged {
    const WORK: f64 = 8.5;
}

impl Solver for Charged {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        self.budgets.borrow_mut().push(budget);
        let mut result = cpsat::minimize(rows, objective, hint, budget, limits)?;
        result.work = Self::WORK;
        if budget <= Self::WORK {
            result.outcome = cpsat::Outcome::Budget;
        }
        Ok(result)
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        self.budgets.borrow_mut().push(budget);
        let mut result = cpsat::solve(rows, levels, budget, limits)?;
        result.work = Self::WORK;
        Ok(result)
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        panic!("these explicitly feasible rows need no conflict narrowing")
    }

    /// A budget of 110 units, whatever a build's, which the charges of
    /// 8.5 units a call cross at the thirteenth call.
    fn limits(&self) -> metric::Limits {
        metric::Limits {
            budget: 110.0,
            ..metric::Limits::DEFAULT
        }
    }
}

#[test]
fn a_cycle_of_orders_is_reported_as_the_cycle() {
    // The cycle reads from the origin despite rotation and extra variables.
    // In grid units its four rows add to 0 >= 2 + 4 + 1 - 6 = 1.
    let cycle = [
        ("$zero", "a", 10, "a after the origin"),
        ("a", "b", 20, "b after a"),
        ("b", "c", 5, "c after b"),
        ("c", "$zero", -30, "c before 30"),
    ];
    for k in 0..cycle.len() {
        for others in 0..cycle.len() {
            let mut c = constraints(5, &[]);
            for &(a, b, d, why) in cycle[k..].iter().chain(&cycle[..k]) {
                add(&mut c, a, b, d, why);
            }
            for i in 0..others {
                add(
                    &mut c,
                    "$zero",
                    &format!("g{i}"),
                    0,
                    &format!("g{i} after the origin"),
                );
            }
            add(&mut c, "$zero", "d", 0, "d after the origin");
            add(&mut c, "d", "e", 100, "e after d");
            add(&mut c, "a", "d", -1000, "d not far before a");
            c.equal("e", "f", "e and f aligned", &[], "")
                .expect("an equality of 64 bits");
            let conflict = conflict_of(c.solve());
            assert_eq!(
                reasons(&conflict),
                [
                    "a after the origin",
                    "b after a",
                    "c after b",
                    "c before 30"
                ]
            );
            assert_eq!(conflict.rows[3].terms, terms(&[("c", -1)]));
            assert_eq!((conflict.rows[0].lower, conflict.rows[3].lower), (2, -6));
            assert_sum(&conflict, &[1, 1, 1, 1], 1);
            // Removing each edge opens the cycle. The other three steps
            // then fit at the points below (all in units of 5 nm).
            for (omitted, a, b, at_c) in [
                ("a after the origin", 1, 5, 6),
                ("b after a", 2, 5, 6),
                ("c after b", 2, 6, 6),
                ("c before 30", 2, 6, 7),
            ] {
                assert_removal(&conflict, omitted, &[("a", a), ("b", b), ("c", at_c)]);
            }
            assert_eq!(usize::try_from(conflict.of), Ok(c.edges.len()));
        }
    }
}

#[test]
fn an_alignment_in_a_cycle_shows_as_an_equality() {
    let mut c = constraints(1, &[]);
    c.add(
        "$zero",
        "pin",
        10,
        "pin window lower x",
        &names(&["pin"]),
        "",
    )
    .expect("a difference of 64 bits");
    c.equal(
        "via",
        "pin",
        "escape: up alignment",
        &names(&["escape"]),
        "",
    )
    .expect("an equality of 64 bits");
    c.add(
        "via",
        "$zero",
        -8,
        "order: escape left of row",
        &names(&["escape", "row"]),
        "",
    )
    .expect("a difference of 64 bits");
    let conflict = conflict_of(c.solve());
    let equality = conflict
        .rows
        .iter()
        .find(|r| r.reason == "escape: up alignment")
        .expect("the alignment");
    assert_eq!(equality.upper, Some(equality.lower));
    assert_eq!(equality.lower, 0);
    // pin >= 10, via - pin = 0, -via >= -8 cancel to 0 >= 2.
    assert_eq!(equality.terms, terms(&[("via", 1), ("pin", -1)]));
    assert_sum(&conflict, &[1, 1, 1], 2);
    for (omitted, pin, via) in [
        ("pin window lower x", 8, 8),
        ("escape: up alignment", 10, 8),
        ("order: escape left of row", 10, 10),
    ] {
        assert_removal(&conflict, omitted, &[("pin", pin), ("via", via)]);
    }
}

fn assert_odd_grid_conflict(conflict: &Conflict) {
    // At a = 0, b = 1, a + b = 2m requires m = 1/2. It holds
    // over rationals, but no integer m works. Each equality is a unit.
    assert_eq!(reasons(conflict), ["a at 0", "a and b about m", "b at 5"]);
    assert!(conflict.off_grid);
    assert_eq!(conflict.factors, None);
    for row in &conflict.rows {
        assert_eq!(row.upper, Some(row.lower));
        let (expected, lower) = match row.reason.as_str() {
            "a at 0" => (terms(&[("a", 1)]), 0),
            "b at 5" => (terms(&[("b", 1)]), 1),
            "a and b about m" => (terms(&[("a", 1), ("b", 1), ("m", -2)]), 0),
            other => panic!("unexpected row {other}"),
        };
        assert_eq!((&row.terms, row.lower), (&expected, lower));
    }
    // All points are integral; even m >= 1 can be kept after a removal.
    for (omitted, a, b, m) in [
        ("a at 0", 1, 1, 1),
        ("a and b about m", 0, 1, 1),
        ("b at 5", 0, 2, 1),
    ] {
        assert_removal(conflict, omitted, &[("a", a), ("b", b), ("m", m)]);
    }
}

#[test]
fn a_contradiction_only_on_the_grid() {
    let mut c = constraints(5, &[]);
    for (name, at) in [("a", 0), ("b", 5)] {
        add(&mut c, "$zero", name, at, &format!("{name} at {at}"));
        add(&mut c, name, "$zero", -at, &format!("{name} at {at}"));
    }
    c.reflected_about("a", "b", "m", "a and b about m", &names(&["a", "b"]), "");
    let conflict = conflict_of(c.solve());
    assert_odd_grid_conflict(&conflict);
}

#[test]
fn an_equality_is_kept_or_dropped_whole() {
    let mut c = constraints(5, &[]);
    for (name, at) in [("a", 0), ("b", 5)] {
        add(&mut c, "$zero", name, at, &format!("{name} at {at}"));
        add(&mut c, name, "$zero", -at, &format!("{name} at {at}"));
    }
    c.reflected_about("a", "b", "m", "a and b about m", &names(&["a", "b"]), "");
    add(&mut c, "$zero", "m", 5, "m past 5");
    let conflict = conflict_of(c.solve());
    // Half-equalities could need the extra bound. Whole equalities
    // already contradict on the grid, so m >= 1 must disappear.
    assert_odd_grid_conflict(&conflict);
}

#[test]
fn a_contradiction_through_a_correspondence() {
    let mut c = constraints(5, &[]);
    c.add("$zero", "a", 50, "a past 50", &names(&["a"]), "")
        .expect("a difference of 64 bits");
    c.add("a", "b", 50, "b past a", &names(&["b", "a"]), "")
        .expect("a difference of 64 bits");
    c.reflected(
        "a",
        "b",
        100,
        "a and b about 50",
        &names(&["a", "b"]),
        &[],
        "",
    )
    .expect("stated");
    let conflict = conflict_of(c.solve());
    assert_eq!(
        reasons(&conflict),
        ["a past 50", "b past a", "a and b about 50"]
    );
    // In nm: 2a + (b-a) - (a+b) >= 100 + 50 - 100 = 50.
    // The bounds count grid units, so the excess is 50/5 = 10.
    assert_sum(&conflict, &[2, 1, -1], 10);
    for (omitted, a, b) in [
        ("a past 50", 5, 15),
        ("b past a", 10, 10),
        ("a and b about 50", 10, 20),
    ] {
        assert_removal(&conflict, omitted, &[("a", a), ("b", b)]);
    }
}

#[test]
fn every_edge_of_a_35_row_conflict_is_needed() {
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "v0", 1, "v0 past 1");
    let mut expected = vec![s("v0 past 1")];
    for i in 0..33 {
        let reason = format!("v{} past v{i}", i + 1);
        add(&mut c, &format!("v{i}"), &format!("v{}", i + 1), 1, &reason);
        expected.push(reason);
    }
    add(&mut c, "v33", "$zero", -10, "v33 before 10");
    expected.push(s("v33 before 10"));
    let conflict = conflict_of(c.solve());
    assert_eq!(reasons(&conflict), expected);
    assert_eq!(conflict.rows.len(), 35);
    // The 34 forward edges give v33 >= 34, the closing edge v33 <= 10.
    assert_sum(&conflict, &[1; 35], 24);
    for (removed, reason) in expected.iter().enumerate() {
        let point: Vec<(String, i64)> = (0..34)
            .map(|i| {
                // Remove the closing edge: v_i = i+1 meets every step.
                // Remove step k instead: shift the suffix down by 24,
                // ending at 10; only step k fails its required rise of 1.
                let shift = if removed <= i { 24 } else { 0 };
                (format!("v{i}"), i as i64 + 1 - shift)
            })
            .collect();
        let point: Vec<(&str, i64)> = point.iter().map(|(n, at)| (n.as_str(), *at)).collect();
        assert_removal(&conflict, reason, &point);
    }
}

#[test]
fn opposite_inequalities_with_distinct_reasons_stay_one_sided_in_a_conflict() {
    for (low, high, needed) in [("a", "b", "b past a"), ("b", "a", "a past b")] {
        let mut c = constraints(1, &[]);
        add(&mut c, "$zero", low, 10, "lower window");
        add(&mut c, "a", "b", 0, "b past a");
        add(&mut c, "b", "a", 0, "a past b");
        add(&mut c, high, "$zero", -5, "upper window");
        let conflict = conflict_of(c.solve());
        // The useful direction connects >=10 to <=5. Its opposite is
        // unnecessary, and must not be claimed by printing an equality.
        assert_eq!(reasons(&conflict), ["lower window", needed, "upper window"]);
        assert!(conflict.rows.iter().all(|row| row.upper.is_none()));
        assert_eq!(conflict.rows[1].terms, terms(&[(high, 1), (low, -1)]));
        assert_sum(&conflict, &[1, 1, 1], 5);
    }
}

#[test]
fn a_metric_conflict_subtracts_an_equality_as_one_diagnostic_row() {
    let mut c = constraints(1, &[]);
    c.equal("$zero", "a", "a at the origin", &[], "")
        .expect("stated");
    add(&mut c, "$zero", "b", 0, "b past the origin");
    c.reflected("a", "b", 40, "a and b about 20", &[], &[], "")
        .expect("stated");
    add(&mut c, "b", "a", 0, "a past b");
    let conflict = conflict_of(c.solve());
    assert_eq!(
        reasons(&conflict),
        ["a at the origin", "a past b", "a and b about 20"]
    );
    assert_eq!(conflict.rows[0].terms, terms(&[("a", 1)]));
    assert_eq!(
        (conflict.rows[0].lower, conflict.rows[0].upper),
        (0, Some(0))
    );
    // -2a + (a-b) + (a+b) >= 0 + 0 + 40: the first equality
    // contributes its upper bound, yet remains one whole diagnostic row.
    assert_sum(&conflict, &[-2, 1, 1], 40);
    for (omitted, a, b) in [
        ("a at the origin", 20, 20),
        ("a past b", 0, 40),
        ("a and b about 20", 0, 0),
    ] {
        assert_removal(&conflict, omitted, &[("a", a), ("b", b)]);
    }
}

#[test]
fn a_query_after_a_disconnected_contradiction_reports_its_reasons() {
    for preliminary in 0..3 {
        let mut c = constraints(1, &[]);
        c.equal("a", "b", "shared collector track", &[], "")
            .expect("stated");
        match preliminary {
            0 => assert_eq!(c.from_variable("a").expect("paths").get("b"), Some(&0)),
            1 => assert_eq!(c.distance("a", "b"), Ok(Some(0))),
            _ => assert_eq!(c.holds("a", "b", 0), Ok(true)),
        }
        add(&mut c, "x", "y", 1, "x before y");
        add(&mut c, "y", "x", 1, "y before x");
        let conflict = conflict_of(c.from_variable("a"));
        let mut found = reasons(&conflict);
        found.sort();
        assert_eq!(found, ["x before y", "y before x"]);
        // y-x >= 1 and x-y >= 1 add to 0 >= 2, even though
        // neither x nor y is reachable from the queried a/b component.
        assert_sum(&conflict, &[1, 1], 2);
        assert_removal(&conflict, "x before y", &[("x", 1), ("y", 0)]);
        assert_removal(&conflict, "y before x", &[("x", 0), ("y", 1)]);
    }
}

#[test]
fn differences_solve_jointly_instead_of_in_insertion_order() {
    let mut c = constraints(5, &[]);
    add(&mut c, "a", "b", 20, "a before b");
    add(&mut c, "$zero", "a", 10, "anchor a");
    add(&mut c, "b", "$zero", -50, "limit b");
    // a's least value is 10, and then b's is a+20 = 30 <= 50.
    let solved: BTreeMap<_, _> = c.solve().expect("solved").into_iter().collect();
    assert_eq!(
        solved,
        BTreeMap::from([(s("$zero"), 0), (s("a"), 10), (s("b"), 30)])
    );
    add(&mut c, "b", "a", 5, "b before a");
    let conflict = conflict_of(c.solve());
    let mut found = reasons(&conflict);
    found.sort();
    assert_eq!(found, ["a before b", "b before a"]);
    // (b-a) + (a-b) >= 20+5 nm = 5 grid units.
    assert_sum(&conflict, &[1, 1], 5);
}

#[test]
fn the_first_widest_rounded_relation_supplies_the_conflict_reason() {
    let mut c = constraints(2, &[]);
    for (distance, reason) in [
        (3, "first shape"),
        (7, "wider shape"),
        (5, "narrower shape"),
        (7, "as wide, later"),
    ] {
        add(&mut c, "A", "B", distance, reason);
    }
    add(&mut c, "B", "A", -9, "other way");
    // ceil(7/2)*2 = 8; ceil(-9/2)*2 = -8. These fit exactly.
    assert_eq!(c.distance("A", "B"), Ok(Some(8)));
    assert_eq!(c.distance("B", "A"), Ok(Some(-8)));
    add(&mut c, "B", "A", -7, "tighter return");
    let conflict = conflict_of(c.solve());
    let found: BTreeMap<_, _> = conflict
        .rows
        .iter()
        .map(|row| (row.reason.as_str(), row.lower))
        .collect();
    assert_eq!(
        found,
        BTreeMap::from([("wider shape", 4), ("tighter return", -3)])
    );
    assert!(conflict.rows.iter().all(|row| row.upper.is_none()));
    // The return rounds to -6 nm, leaving 8-6 = 2 nm, one grid step.
    assert_sum(&conflict, &[1, 1], 1);
}

#[test]
fn independent_chains_allow_either_relative_geometric_order() {
    for (a, b, at_c, d) in [(10, 11, -2, -1), (-2, -1, 10, 11)] {
        let mut c = constraints(1, &[]);
        add(&mut c, "A", "B", 1, "first list");
        add(&mut c, "C", "D", 1, "second list");
        // Both chains have gap 1; either can stand entirely before the
        // other. Explicit windows make this a feasibility assertion.
        for (name, at) in [("A", a), ("B", b), ("C", at_c), ("D", d)] {
            add(&mut c, "$zero", name, at, "placed");
            add(&mut c, name, "$zero", -at, "placed");
        }
        let point: BTreeMap<_, _> = c
            .solve()
            .expect("feasible arrangement")
            .into_iter()
            .collect();
        assert_eq!(
            (point["A"], point["B"], point["C"], point["D"]),
            (a.into(), b.into(), at_c.into(), d.into())
        );
    }
}

#[test]
fn contradictory_local_lists_keep_both_names() {
    let mut c = constraints(1, &[]);
    for (before, after, list) in [
        ("A", "B", "upper"),
        ("B", "C", "upper"),
        ("C", "A", "lower"),
    ] {
        add(&mut c, before, after, 1, list);
    }
    let conflict = conflict_of(c.solve());
    // The two upper-list steps and the lower-list return add to 0 >= 3.
    let mut found = reasons(&conflict);
    found.sort();
    assert_eq!(found, ["lower", "upper", "upper"]);
    assert_sum(&conflict, &[1, 1, 1], 3);
}

/// A row's terms, bounds and reason.
type Stated = (Vec<(String, i64)>, i64, Option<i64>, String);

fn rows_of(c: &Constraints<Native>) -> Vec<Stated> {
    c.sums()
        .iter()
        .map(|r| (r.terms.clone(), r.lower, r.upper, r.reason.clone()))
        .collect()
}

#[test]
fn least_gives_each_name_once() {
    // Each variable once, asked for as often as it is: x at 0, -3 nm up to
    // the 5 nm grid.
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "x", -3, "x past -3");
    let found = c
        .least(&terms(&[("x", 1)]), &[], &names(&["x", "x"]))
        .expect("values");
    let x: Vec<i128> = found
        .iter()
        .filter(|(n, _)| n == "x")
        .map(|(_, v)| *v)
        .collect();
    assert_eq!(x, [0]);
}

#[test]
fn distances_round_up_to_the_grid_at_every_sign() {
    // Each up to the next step, from below as from above, and through a
    // pinned row's offset.
    let mut c = constraints(5, &[("$row.r", 12)]);
    for (a, b, d) in [
        ("$zero", "p", 3),
        ("$zero", "q", -3),
        ("$zero", "s", 7),
        ("$zero", "t", -7),
        ("$row.r", "u", 0),
        ("v", "$row.r", 1),
        ("v", "w", -12),
    ] {
        add(&mut c, a, b, d, &format!("{b} from {a} by {d}"));
    }
    let edges: Vec<(&str, &str, i64)> = c
        .edges
        .iter()
        .map(|e| (e.before.as_str(), e.after.as_str(), e.distance))
        .collect();
    assert_eq!(
        edges,
        [
            ("$zero", "p", 5),
            ("$zero", "q", 0),
            ("$zero", "s", 10),
            ("$zero", "t", -5),
            ("$zero", "u", 15),
            ("v", "$zero", -10),
            ("v", "w", -10),
        ]
    );
    // A choice's options and its big-M round alike.
    c.one_of(
        "k",
        Chooses::SameMetal,
        &[
            vec![Wide::new("$zero", "x", -3, "x past -3", &[])],
            vec![Wide::new("x", "$zero", 7, "x before -7", &[])],
        ],
        "x one way",
        &[],
        10_003,
        None,
    )
    .expect("a choice of 64 bits");
    assert_eq!(
        rows_of(&c),
        [
            (
                terms(&[("x", 1), ("$zero", -1), ("$choice.k.0", -2001)]),
                -2001,
                None,
                s("x past -3")
            ),
            (
                terms(&[("$zero", 1), ("x", -1), ("$choice.k.1", -2001)]),
                -1999,
                None,
                s("x before -7")
            ),
            (
                terms(&[("$choice.k.0", 1), ("$choice.k.1", 1)]),
                1,
                None,
                s("x one way")
            ),
        ]
    );
}

#[test]
fn rows_keep_their_terms_bounds_and_reasons_in_order() {
    // |a - b|'s two rows, a - b first; a reflection's pinned row folded
    // into its bound, its free row by how often it is named; a point its
    // own image; a sum's pinned row folded in and its terms that cancel
    // left out.
    let mut c = constraints(5, &[("$row.r", 10)]);
    c.at_least_apart("g", "a", "b", "g apart", &names(&["a"]), "s");
    c.reflected(
        "a",
        "b",
        20,
        "a and b about 10",
        &[],
        &names(&["$row.r", "$row.q", "$row.q"]),
        "",
    )
    .expect("stated");
    c.reflected_about("a", "a", "m", "a about m", &[], "");
    c.summed(
        &terms(&[("a", 2), ("b", -1), ("a", -2), ("$row.r", 3)]),
        30,
        "a sum",
        &[],
    )
    .expect("stated");
    assert_eq!(
        rows_of(&c),
        [
            (
                terms(&[("g", 1), ("a", -1), ("b", 1)]),
                0,
                None,
                s("g apart")
            ),
            (
                terms(&[("g", 1), ("a", 1), ("b", -1)]),
                0,
                None,
                s("g apart")
            ),
            (
                terms(&[("a", 1), ("b", 1), ("$row.q", -2)]),
                6,
                Some(6),
                s("a and b about 10")
            ),
            (terms(&[("a", 2), ("m", -2)]), 0, Some(0), s("a about m")),
            (terms(&[("b", -1)]), 0, Some(0), s("a sum")),
        ]
    );
    assert_eq!(c.sums()[0].source, "s");
}

#[test]
fn release_drops_its_rows_and_their_variables_and_states_what_they_held() {
    // The released rows and their binary gone, the other transient row and
    // its variable kept, the determined kept where their first part has
    // none of the gone, and the held difference stated, where it raises x's
    // lower edge in its place.
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "x", -1000, "x from -1000");
    add(&mut c, "x", "$zero", -1000, "x up to 1000");
    let side = format!("{CHOICE}side.0");
    let ids = c.transient(
        vec![
            Row::new(&[("x", 1), (&side, -400)], -300, None, "x right where side"),
            Row::new(&[("x", -1), (&side, 400)], 100, None, "x left elsewhere"),
            Row::new(&[("y", 1)], 0, None, "y past 0"),
        ],
        &[side.clone(), s("y")],
        &[
            (names(&["x"]), vec![side.clone()]),
            (names(&["y"]), names(&["y2"])),
        ],
    );
    c.release(
        &ids[..2],
        std::slice::from_ref(&side),
        &[Wide::new("$zero", "x", 50, "x past 50 as decided", &["x"])],
    )
    .expect("released");
    assert_eq!(rows_of(&c), [(terms(&[("y", 1)]), 0, None, s("y past 0"))]);
    assert_eq!(c.auxiliary, BTreeSet::from([s("y")]));
    assert_eq!(c.variables, BTreeSet::from([s("$zero"), s("x"), s("y")]));
    let edges: Vec<(&str, &str, i64, &str)> = c
        .edges
        .iter()
        .map(|e| {
            (
                e.before.as_str(),
                e.after.as_str(),
                e.distance,
                e.reason.as_str(),
            )
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("$zero", "x", 50, "x past 50 as decided"),
            ("x", "$zero", -1000, "x up to 1000")
        ]
    );
    let metric = c.metric_of();
    assert_eq!(
        metric.determined,
        [(names(&["x"]), vec![side]), (names(&["y"]), names(&["y2"]))]
    );
}

// ---------------------------------------------------------------------------
// Values past 64 bits, refused where the Constraints would hold them, each
// on both sides of its boundary, in the refusals' own words.

const MOST: i128 = i64::MAX as i128;
const LEAST: i128 = i64::MIN as i128;

fn difference_words(reason: &str, a: &str, b: &str, value: i128, unit: &str) -> Error {
    Error::Refused(format!(
        "{reason}: {b} - {a} >= {value} {unit}, past the 64 bits in which the solve holds a \
         difference"
    ))
}

fn coefficient_words(reason: &str, name: &str, value: i128) -> Error {
    Error::Refused(format!(
        "{reason}: {name}'s coefficient {value}, past the 64 bits in which the solve holds a row"
    ))
}

fn bound_words(reason: &str, value: i128) -> Error {
    Error::Refused(format!(
        "{reason}: a bound of {value} grid steps, past the 64 bits in which the solve holds a row"
    ))
}

#[test]
fn a_difference_is_held_in_64_bits_as_the_edge_keeps_it() {
    let mut c = constraints(1, &[]);
    assert_eq!(c.add("$zero", "a", MOST, "most", &[], ""), Ok(()));
    assert_eq!(c.add("a", "b", LEAST, "least", &[], ""), Ok(()));
    let kept: Vec<i64> = c.edges.iter().map(|e| e.distance).collect();
    assert_eq!(kept, [i64::MAX, i64::MIN]);
    assert_eq!(
        c.add("$zero", "a", MOST + 1, "past", &[], ""),
        Err(difference_words("past", "$zero", "a", MOST + 1, "nm"))
    );
    assert_eq!(
        c.add("a", "b", LEAST - 1, "under", &[], ""),
        Err(difference_words("under", "a", "b", LEAST - 1, "nm"))
    );
    // Rounded up to the grid first.
    let mut g = constraints(5, &[]);
    assert_eq!(
        g.add("$zero", "a", MOST - 2, "on the grid", &[], ""),
        Ok(())
    );
    assert_eq!(
        g.add("$zero", "a", MOST - 1, "rounded", &[], ""),
        Err(difference_words("rounded", "$zero", "a", MOST + 3, "nm"))
    );
    // A pinned variable's value counts, and a difference that holds
    // wherever the coordinates are is refused before it is dropped.
    let mut p = constraints(1, &[("$row.r", 1 << 62)]);
    assert_eq!(
        p.add("$row.r", "a", (1 << 62) - 1, "pinned", &[], ""),
        Ok(())
    );
    assert_eq!(
        p.add("$row.r", "a", 1 << 62, "pinned past", &[], ""),
        Err(difference_words(
            "pinned past",
            "$row.r",
            "a",
            MOST + 1,
            "nm"
        ))
    );
    assert_eq!(p.add("$zero", "$zero", LEAST, "held", &[], ""), Ok(()));
    assert_eq!(
        p.add("$zero", "$zero", LEAST - 1, "held past", &[], ""),
        Err(difference_words(
            "held past",
            "$zero",
            "$zero",
            LEAST - 1,
            "nm"
        ))
    );
    let mut rows = constraints(1, &[("$row.r", 1 << 62), ("$row.s", i64::MIN)]);
    assert_eq!(
        rows.equal("$row.r", "$row.s", "rows apart", &[], ""),
        Err(difference_words(
            "rows apart",
            "$row.r",
            "$row.s",
            (1 << 62) - LEAST,
            "nm"
        ))
    );
}

#[test]
fn a_reflection_and_a_sum_hold_their_totals_in_64_bits() {
    let mut c = constraints(1, &[]);
    assert_eq!(c.reflected("a", "b", MOST, "most", &[], &[], ""), Ok(()));
    assert_eq!(
        c.reflected("a", "b", MOST + 1, "past", &[], &[], ""),
        Err(bound_words("past", MOST + 1))
    );
    // Refused before the grid is checked, as the row holds the total.
    assert_eq!(
        constraints(5, &[]).reflected("a", "b", 5 * (MOST + 1) + 1, "off the grid", &[], &[], ""),
        Err(bound_words("off the grid", MOST + 1))
    );
    assert_eq!(
        c.summed(&terms(&[("a", 1), ("b", -1)]), LEAST, "least", &[]),
        Ok(())
    );
    assert_eq!(
        c.summed(&terms(&[("a", 1)]), LEAST - 1, "under", &[]),
        Err(bound_words("under", LEAST - 1))
    );
    assert_eq!(
        c.summed(
            &terms(&[("a", 1 << 62), ("a", (1 << 62) - 1)]),
            0,
            "coefficients",
            &[]
        ),
        Ok(())
    );
    assert_eq!(
        c.summed(&terms(&[("a", 1 << 62), ("a", 1 << 62)]), 0, "summed", &[]),
        Err(coefficient_words("summed", "a", 1 << 63))
    );
    let mut p = constraints(1, &[("$row.r", 1 << 62)]);
    assert_eq!(
        p.summed(&terms(&[("$row.r", 2), ("a", 1)]), -1, "pinned", &[]),
        Err(bound_words("pinned", LEAST - 1))
    );
}

#[test]
fn a_choice_holds_its_differences_and_its_relaxation_in_64_bits() {
    let option = |a: &str, b: &str, d: i128, why: &str| vec![Wide::new(a, b, d, why, &[])];
    let mut c = constraints(1, &[]);
    assert!(
        c.one_of(
            "most",
            Chooses::SameMetal,
            &[
                option("$zero", "x", MOST, "far"),
                option("x", "$zero", 0, "near")
            ],
            "most",
            &[],
            1 << 63,
            None,
        )
        .is_ok()
    );
    assert_eq!(
        c.one_of(
            "past",
            Chooses::SameMetal,
            &[
                option("$zero", "x", MOST + 1, "too far"),
                option("x", "$zero", 0, "n")
            ],
            "past",
            &[],
            10,
            None,
        ),
        Err(difference_words(
            "too far",
            "$zero",
            "x",
            MOST + 1,
            "grid steps"
        ))
    );
    // A difference that the pinned variables decide is refused before it
    // is dropped.
    assert_eq!(
        constraints(1, &[("$row.r", -1)]).one_of(
            "decided",
            Chooses::LatchUpStep,
            &[
                option("$row.r", "$zero", LEAST, "decided"),
                option("x", "y", 1, "n")
            ],
            "decided",
            &[],
            10,
            None,
        ),
        Err(difference_words(
            "decided",
            "$row.r",
            "$zero",
            LEAST - 1,
            "grid steps"
        ))
    );
    assert_eq!(
        constraints(1, &[]).one_of(
            "big",
            Chooses::SameMetal,
            &[
                option("$zero", "x", 1, "far"),
                option("x", "$zero", 0, "near")
            ],
            "big",
            &[],
            (1 << 63) + 1,
            None,
        ),
        Err(coefficient_words("far", "$choice.big.0", LEAST - 1))
    );
}

#[test]
fn a_rows_summed_coefficients_are_checked_after_cancellation() {
    // M+1 exceeds i64; M+1-2=M-1 does not. Keep the original terms so
    // certificates still describe the authored row. This catches checking
    // each term alone, checking intermediate sums, and summing other names.
    let m = i128::from(i64::MAX);
    let make = |terms| row(terms, 0, None, "sum", &[], "", "");
    let terms = vec![(s("a"), m), (s("b"), 3), (s("a"), 1), (s("a"), -2)];
    assert_eq!(
        make(terms.clone()).expect("M-1 fits").terms,
        terms
            .into_iter()
            .map(|(n, k)| (n, k as i64))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        make(vec![(s("a"), m), (s("b"), -2), (s("a"), 1)]),
        Err(Error::Refused(format!(
            "sum: a's coefficient {}, past the 64 bits in which the solve holds a row",
            m + 1
        )))
    );
    assert_eq!(
        make(vec![(s("a"), i128::from(i64::MIN)), (s("a"), -1)]),
        Err(Error::Refused(format!(
            "sum: a's coefficient {}, past the 64 bits in which the solve holds a row",
            i128::from(i64::MIN) - 1
        )))
    );
}

#[test]
fn a_row_holds_its_coefficients_and_bounds_in_64_bits() {
    let made = row(
        vec![(s("a"), LEAST), (s("b"), MOST)],
        LEAST,
        Some(MOST),
        "most",
        &[],
        "",
        "",
    )
    .expect("a row of 64 bits");
    assert_eq!(
        (made.terms, made.lower, made.upper),
        (
            terms(&[("a", i64::MIN), ("b", i64::MAX)]),
            i64::MIN,
            Some(i64::MAX)
        )
    );
    for (terms, lower, upper, reason, words) in [
        (
            vec![(s("a"), MOST + 1)],
            0,
            None,
            "coefficient",
            coefficient_words("coefficient", "a", MOST + 1),
        ),
        (
            vec![(s("a"), 1), (s("b"), LEAST - 1)],
            0,
            None,
            "second",
            coefficient_words("second", "b", LEAST - 1),
        ),
        (
            vec![(s("a"), 1)],
            LEAST - 1,
            None,
            "lower",
            bound_words("lower", LEAST - 1),
        ),
        (
            vec![(s("a"), 1)],
            0,
            Some(MOST + 1),
            "upper",
            bound_words("upper", MOST + 1),
        ),
    ] {
        assert_eq!(
            row(terms, lower, upper, reason, &[], "", ""),
            Err(words),
            "{reason}"
        );
    }
}

#[test]
fn what_the_constraints_give_back_is_exact_past_64_bits() {
    // Two differences of 2^62 + 2^61 each in a row: a path of 2^63 + 2^62,
    // past 64 bits, which the paths give exactly, in 128 bits.
    let mut c = constraints(1, &[]);
    let step = (1_i128 << 62) + (1 << 61);
    c.add("$zero", "a", step, "a", &[], "").expect("held");
    c.add("a", "b", step, "b", &[], "").expect("held");
    assert_eq!(c.distance("$zero", "b"), Ok(Some(2 * step)));
    assert_eq!(c.between("$zero", "b"), Ok((Some(2 * step), None)));
    let paths = c.from_variable("$zero").expect("paths");
    assert_eq!(paths.get("b").copied(), Some(2 * step));
    assert_eq!(c.holds("$zero", "b", 2 * step), Ok(true));
    assert_eq!(c.holds("$zero", "b", 2 * step + 1), Ok(false));
}

#[test]
fn the_greatest_difference_is_the_upper_bound_alone() {
    // v from 300 to 1600, p pinned at 100 and q at 40.
    let mut c = constraints(5, &[("p", 100), ("q", 40)]);
    add(&mut c, "$zero", "v", 300, "v from 300");
    add(&mut c, "v", "$zero", -1600, "v up to 1600");
    add(&mut c, "v", "w", 0, "w after v");
    // v - p from 300 - 100 to 1600 - 100: `most` is the upper bound, not
    // the lower one; p - v at most 100 - 300, the pinned value's sign
    // turned with the difference's.
    assert_eq!(c.between("p", "v"), Ok((Some(200), Some(1500))));
    assert_eq!(c.most("p", "v"), Ok(Some(1500)));
    assert_eq!(c.most("v", "p"), Ok(Some(-200)));
    // q - p is 40 - 100, two pinned values, whatever the differences.
    assert_eq!(c.most("p", "q"), Ok(Some(-60)));
    // v - w at most 0, as w is after v; nothing bounds w - v above.
    assert_eq!(c.most("w", "v"), Ok(Some(0)));
    assert_eq!(c.most("v", "w"), Ok(None));
}

#[test]
fn a_cycle_through_the_least_difference_is_found() {
    // Differences at either end of 64 bits, each held, in a positive cycle
    // a, b, c: found as the cycle, a's difference to b no equality though
    // b's back to a is 0, the negation of -2^63 taken in 128 bits, as 64
    // can't hold it.
    let mut c = constraints(1, &[]);
    c.add("a", "b", LEAST, "a to b", &[], "").expect("held");
    c.add("b", "c", MOST, "b to c", &[], "").expect("held");
    c.add("c", "a", MOST, "c to a", &[], "").expect("held");
    c.add("b", "a", 0, "b to a", &[], "").expect("held");
    let conflict = conflict_of(c.check_differences());
    type Text<'r> = (Vec<(String, i64)>, i64, Option<i64>, &'r str);
    let rows: Vec<Text> = conflict
        .rows
        .iter()
        .map(|r| (r.terms.clone(), r.lower, r.upper, r.reason.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (terms(&[("a", 1), ("c", -1)]), i64::MAX, None, "c to a"),
            (terms(&[("b", 1), ("a", -1)]), i64::MIN, None, "a to b"),
            (terms(&[("c", 1), ("b", -1)]), i64::MAX, None, "b to c"),
        ]
    );
    assert_eq!(conflict.factors, ones(3));
}

/// `values` as a decided point, each coordinate in nm by its name.
fn point(values: &[(&str, i64)]) -> Ordered<String, i64> {
    let mut found = Ordered::new();
    for &(n, v) in values {
        found.insert(n.to_string(), v);
    }
    found
}

#[test]
fn a_decided_point_that_meets_every_row_is_drawn_as_it_is() {
    // `mirrored`'s rows and a choice of a up to 100 or from 300: at a =
    // 400, b = 500 and c = 600, the second option holds, whose binary is 1,
    // the first's 0, the weakest that its rows ask; the coordinates are the
    // point's, in nm, the binaries in grid steps times the grid, as `solve`
    // gives them. No solver is called, but the metric that a proof asks is
    // built, as a solve leaves it.
    let mut c = mirrored();
    let binaries = c
        .one_of(
            "side",
            Chooses::FrameSide,
            &[
                vec![Wide::new("a", "$zero", -100, "a up to 100", &[])],
                vec![Wide::new("$zero", "a", 300, "a from 300", &[])],
            ],
            "a off the middle",
            &[],
            10_000,
            None,
        )
        .expect("a choice of 64 bits");
    assert!(c.metric.is_none());
    let found = c
        .check(&point(&[("a", 400), ("b", 500), ("c", 600)]))
        .expect("a point that holds");
    let at: HashMap<&str, i128> = found.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    assert_eq!((at["a"], at["b"], at["c"]), (400, 500, 600));
    assert_eq!((at[binaries[0].as_str()], at[binaries[1].as_str()]), (0, 5));
    assert_eq!(solves(&c), 0);
    // Settled at it, the choice stands in its second option.
    c.settle(&found).expect("settled");
    assert_eq!(c.proves("$zero", "a", 300), Ok(true));
}

#[test]
fn a_decided_point_that_breaks_a_row_is_a_fault_that_names_it() {
    // A difference that the point breaks, its words and its values; a sum
    // that it breaks; a coordinate that it lacks; and one off the grid.
    let mut c = constraints(5, &[]);
    add(&mut c, "p", "q", 100, "q right of p");
    let broken = c.check(&point(&[("p", 0), ("q", 50)]));
    assert_eq!(
        broken,
        Err(Error::Fault(
            "q right of p: the decision's point breaks it on the rows as placed, q - p = 50 \
             nm, where it holds at least 100 nm: the decide pass's model held otherwise what \
             the drawing's holds, a fault of the lowering's model, not of the request"
                .into()
        ))
    );
    let lacked = c.check(&point(&[("p", 0)]));
    assert_eq!(
        lacked,
        Err(Error::Fault(
            "the decision gives no value of q, a variable of the drawing's model: the decide \
             pass's model has none, a fault of the lowering's model, not of the request"
                .into()
        ))
    );
    let off = c.check(&point(&[("p", 0), ("q", 102)]));
    assert!(
        matches!(&off, Err(Error::Fault(text)) if text.contains("q at 102 nm, off the 5 nm grid")),
        "{off:?}"
    );
    c.summed(
        &terms(&[("p", 1), ("q", 1)]),
        1000,
        "p and q about 500",
        &[],
    )
    .expect("a sum");
    let summed = c.check(&point(&[("p", 0), ("q", 500)]));
    assert!(
        matches!(&summed, Err(Error::Fault(text)) if text.starts_with("p and q about 500: \
             the decision's point breaks it on the rows as placed, its sum is 100 grid steps, \
             where it holds 200")),
        "{summed:?}"
    );
    assert!(c.check(&point(&[("p", 0), ("q", 1000)])).is_ok());
}

#[test]
fn a_placings_variables_are_what_the_point_makes_them() {
    // A shape at x from 0 to 300, in two places, 0 to 100 and 100 to 300
    // (5 nm grid): its variables, inside and past, and the row that holds
    // where it stands, as keep_off's `crossing_stated` writes them, and a
    // row that asks it past 150 nm in its second place. At x = 200 it
    // stands in the second, 20 steps past its start; at x = 100, the end
    // of the first and the start of the second, the first breaks that
    // row, so the check takes the second; at x = 50 neither holds it.
    let placed = || {
        let mut c = constraints(5, &[]);
        add(&mut c, "$zero", "x", 0, "x from 0");
        add(&mut c, "x", "$zero", -300, "x up to 300");
        let (inside, past) = (names(&["$in.0", "$in.1"]), names(&["$past.0", "$past.1"]));
        c.transient(
            vec![
                Row::new(
                    &[("x", 1), ("$past.0", -1), ("$past.1", -1), ("$in.1", -20)],
                    0,
                    Some(0),
                    "x where it stands",
                ),
                Row::new(&[("$in.0", 1), ("$in.1", 1)], 1, Some(1), "x in one place"),
                Row::new(&[("$past.0", 1)], 0, None, "past 0"),
                Row::new(
                    &[("$in.0", 20), ("$past.0", -1)],
                    0,
                    None,
                    "past 0, at most 20",
                ),
                Row::new(&[("$past.1", 1)], 0, None, "past 1"),
                Row::new(
                    &[("$in.1", 40), ("$past.1", -1)],
                    0,
                    None,
                    "past 1, at most 40",
                ),
                Row::new(&[("$in.1", 1)], 1, None, "x in the second place"),
            ],
            &[inside.clone(), past.clone()].concat(),
            &[(names(&["x"]), [inside.clone(), past.clone()].concat())],
        );
        c.placings.push(Placing {
            at: s("x"),
            reference: s("$zero"),
            first: 0,
            points: vec![0, 100, 300],
            inside,
            past,
        });
        c
    };
    let values = |x: i64| {
        placed().check(&point(&[("x", x)])).map(|found| {
            found
                .into_iter()
                .filter(|(n, _)| n.starts_with('$'))
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(
        values(200),
        Ok(wide(&[
            ("$in.0", 0),
            ("$in.1", 5),
            ("$past.0", 0),
            ("$past.1", 100),
            ("$zero", 0)
        ]))
    );
    assert_eq!(
        values(100),
        Ok(wide(&[
            ("$in.0", 0),
            ("$in.1", 5),
            ("$past.0", 0),
            ("$past.1", 0),
            ("$zero", 0)
        ]))
    );
    assert!(
        matches!(&values(50), Err(Error::Fault(text)) if text.starts_with("x in the second place")),
        "{:?}",
        values(50)
    );
}

#[test]
fn a_slack_variable_stands_at_the_end_of_its_range_that_its_rows_ask() {
    // A crossing's variable k, as the keep-off makes one: from the gate's
    // edge at 100 to its depth at 150, the shape's edge x short of it, and
    // a budget that holds k at most 130, a row of its sum at least a bound
    // that has it by a negative coefficient, which asks it low. The point
    // gives x alone: at x = 120, k stands at 120, the least that its
    // differences let it; at x = 140, at 140, which the budget refuses.
    let crossing = || {
        let mut c = constraints(5, &[]);
        add(&mut c, "$zero", "k", 100, "k from the edge");
        add(&mut c, "k", "$zero", -150, "k up to its depth");
        add(&mut c, "x", "k", 0, "x short of k");
        c.transient(
            vec![Row::new(&[("k", -1)], -26, None, "k at most 130")],
            &[],
            &[],
        );
        c.slack.insert(s("k"));
        c
    };
    let found = crossing().check(&point(&[("x", 120)]));
    assert_eq!(found, Ok(wide(&[("$zero", 0), ("k", 120), ("x", 120)])));
    let broken = crossing().check(&point(&[("x", 140)]));
    assert!(
        matches!(&broken, Err(Error::Fault(text)) if text.starts_with("k at most 130")),
        "{broken:?}"
    );
}

/// The point that `decide` gives `c`, every coordinate but the origin's,
/// the binaries' and the solve's own, as a decision carries it.
fn decided_point(c: &mut Constraints<Native>) -> Ordered<String, i64> {
    let solved = c.decide(&[], &[], &[], true).expect("a point");
    let mut found = Ordered::new();
    for (n, v) in solved {
        if !n.starts_with('$') {
            found.insert(n, i64::try_from(v).expect("a value of 64 bits"));
        }
    }
    found
}

/// x and m held at 1, and `count` choices, each of a crossing on either
/// side, a and b, each from 0 to 1 and the first or the second side
/// holding x short of it; the last's a under a budget that m fills, so
/// that it takes b, the others' two under one budget of 2 each
/// (commit cf0522df1's model).
fn crossings(count: usize) -> Constraints<Native> {
    let mut c = constraints(1, &[]);
    for v in ["x", "m"] {
        add(&mut c, "$zero", v, 1, "held at 1");
        add(&mut c, v, "$zero", -1, "held at 1");
    }
    for i in 0..count {
        let (a, b) = (format!("$crossing.{i}.a"), format!("$crossing.{i}.b"));
        for n in [&a, &b] {
            c.slack.insert(n.clone());
            add(&mut c, "$zero", n, 0, "the gate's edge");
            add(&mut c, n, "$zero", -1, "the deepest");
        }
        c.one_of(
            &format!("choice{i}"),
            Chooses::SameMetal,
            &[
                vec![Wide::new("x", &a, 0, "the first side", &[])],
                vec![Wide::new("x", &b, 0, "the second side", &[])],
            ],
            "off the gates",
            &[],
            100,
            None,
        )
        .expect("a choice");
        let rows = if i + 1 == count {
            vec![
                Row::new(&[(&a, -1), ("m", -1)], -1, None, "a's budget"),
                Row::new(&[(&b, -1)], -1, None, "b's budget"),
            ]
        } else {
            vec![Row::new(&[(&a, -1), (&b, -1)], -2, None, "a budget")]
        };
        c.transient(rows, &[], &[]);
    }
    c
}

#[test]
fn a_decided_point_is_drawn_however_many_choices_its_crossings_take() {
    // The point that `decide` gives `crossings` holds every row with the
    // last choice's second side, whatever comes before it: the check finds
    // it at 12 choices, at 13, past the 4,096 combinations that a bounded
    // enumeration of two options each would try first, and at 20, each
    // other choice's two sides alike in every row that they are in.
    for count in [12, 13, 20] {
        let mut c = crossings(count);
        let point = decided_point(&mut c);
        let found = c.check(&point);
        assert!(found.is_ok(), "{count} choices: {found:?}");
        let at: HashMap<String, i128> = found.expect("checked").into_iter().collect();
        let last = count - 1;
        assert_eq!(
            (
                at[&format!("$crossing.{last}.a")],
                at[&format!("$crossing.{last}.b")]
            ),
            (0, 1),
            "{count} choices"
        );
    }
}

#[test]
fn a_decided_point_is_drawn_where_its_choices_share_budgets_that_no_option_dominates() {
    // 16 choices, each of a crossing on either side, a and b, each from 0 to
    // 1, the first or the second side holding x, at 1, short of it; the a's
    // under one budget of 8 and the b's under another: no option holds a row
    // as well as the other, so the search takes the first side of the first
    // 8 and the second of the rest, the 65,281st of the 65,536 combinations
    // in the options' order, which a bounded enumeration would never reach.
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "x", 1, "x at 1");
    add(&mut c, "x", "$zero", -1, "x at 1");
    let (mut firsts, mut seconds) = (Vec::new(), Vec::new());
    for i in 0..16 {
        let (a, b) = (format!("$crossing.{i}.a"), format!("$crossing.{i}.b"));
        for n in [&a, &b] {
            c.slack.insert(n.clone());
            add(&mut c, "$zero", n, 0, "the gate's edge");
            add(&mut c, n, "$zero", -1, "the deepest");
        }
        c.one_of(
            &format!("choice{i}"),
            Chooses::SameMetal,
            &[
                vec![Wide::new("x", &a, 0, "the first side", &[])],
                vec![Wide::new("x", &b, 0, "the second side", &[])],
            ],
            "off the gates",
            &[],
            100,
            None,
        )
        .expect("a choice");
        firsts.push(a);
        seconds.push(b);
    }
    let budget = |names: &[String], why: &str| {
        let terms: Vec<(&str, i64)> = names.iter().map(|n| (n.as_str(), -1)).collect();
        Row::new(&terms, -8, None, why)
    };
    c.transient(
        vec![
            budget(&firsts, "the first sides' budget"),
            budget(&seconds, "the second sides' budget"),
        ],
        &[],
        &[],
    );
    let point = decided_point(&mut c);
    let found = c.check(&point).expect("a point that holds");
    let at: HashMap<String, i128> = found.into_iter().collect();
    let taken: Vec<(i128, i128)> = (0..16).map(|i| (at[&firsts[i]], at[&seconds[i]])).collect();
    let expected: Vec<(i128, i128)> = (0..16)
        .map(|i| if i < 8 { (1, 0) } else { (0, 1) })
        .collect();
    assert_eq!(taken, expected);
}

#[test]
fn self_distance_returns_zero_when_feasible_and_checks_positive_cycle() {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", 10, "a after origin");
    add(&mut c, "a", "b", 15, "b after a");
    assert_eq!(c.distance("a", "a"), Ok(Some(0)));
    assert_eq!(c.distance("unknown", "unknown"), Ok(Some(0)));
    // Close a positive cycle (b - a >= 15 and a - b >= -10 -> 0 >= 5).
    // Even a self-distance query must report the cycle rather than short-circuiting.
    add(&mut c, "b", "a", -10, "a near b");
    assert!(matches!(
        c.distance("a", "a"),
        Err(Error::Constraint { .. })
    ));
}

#[test]
fn redundant_edge_add_keeps_edges_and_still_detects_later_strengthening() {
    let mut c = constraints(5, &[]);
    add(&mut c, "a", "b", 20, "first");
    // Warm `tied` so `still_checked` runs on subsequent `add` calls.
    assert_eq!(c.distance("a", "b"), Ok(Some(20)));
    let before_edges = c.edges.len();
    // Adding weaker or equal edges allocates no new edge and preserves distance.
    add(&mut c, "a", "b", 10, "weaker");
    add(&mut c, "a", "b", 20, "equal");
    assert_eq!(c.edges.len(), before_edges);
    assert_eq!(c.distance("a", "b"), Ok(Some(20)));
    // Strengthening updates the distance and closing a back-edge tie or cycle
    // still takes effect cleanly.
    add(&mut c, "a", "b", 35, "stronger");
    assert_eq!(c.edges.len(), before_edges);
    assert_eq!(c.distance("a", "b"), Ok(Some(35)));
    add(&mut c, "b", "a", -35, "tied back");
    assert_eq!(c.distance("b", "a"), Ok(Some(-35)));
    add(&mut c, "b", "a", -30, "positive cycle");
    assert!(matches!(
        c.distance("a", "b"),
        Err(Error::Constraint { .. })
    ));
}

#[test]
fn borrowed_unpinned_and_apart_refs_match_owned_helpers() {
    let mut c = constraints(5, &[("p", 100), ("q", 250)]);
    add(&mut c, "$zero", "x", 50, "x >= 50");
    add(&mut c, "x", "y", 25, "y >= x + 25");
    for (a, b, d) in [
        ("p", "q", 12),
        ("p", "x", -7),
        ("x", "q", 33),
        ("x", "y", 0),
        ("y", "x", -100),
    ] {
        let owned = c.unpinned(a, b, d);
        let borrowed = c.unpinned_refs(a, b, d);
        assert_eq!(
            (borrowed.0, borrowed.1, borrowed.2),
            (owned.0.as_str(), owned.1.as_str(), owned.2),
            "unpinned ({a}, {b}, {d})"
        );
        let apart_owned = c.apart(a, b);
        let apart_borrowed = c.apart_refs(a, b);
        assert_eq!(
            (apart_borrowed.0, apart_borrowed.1, apart_borrowed.2),
            (
                apart_owned.0.as_str(),
                apart_owned.1.as_str(),
                apart_owned.2
            ),
            "apart ({a}, {b})"
        );
    }
}

#[test]
fn self_distance_initializes_tied_so_alternating_adds_stay_incremental() {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", 10, "a after origin");
    add(&mut c, "a", "b", 15, "b after a");
    assert!(c.tied.is_none());
    assert_eq!(c.distance("a", "a"), Ok(Some(0)));
    assert!(c.differences_checked);
    assert!(
        c.tied.is_some(),
        "first self-distance query must initialize Tied"
    );
    // Alternating `add` with `distance(x, x)` must keep `tied` warm and
    // `differences_checked` true rather than rechecking from scratch.
    for i in 0..10 {
        let from = format!("v{i}");
        let to = format!("v{}", i + 1);
        add(&mut c, &from, &to, 5, "chain step");
        assert!(
            c.differences_checked && c.tied.is_some(),
            "step {i} lost incremental tied state"
        );
        assert_eq!(c.distance(&to, &to), Ok(Some(0)));
        assert!(c.differences_checked && c.tied.is_some());
    }
    assert_eq!(c.distance("v0", "v10"), Ok(Some(50)));
}

#[test]
fn growing_reuses_checked_witness_and_matches_distance() {
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "a", 10, "a >= 10");
    add(&mut c, "a", "b", 20, "b >= a + 20");
    add(&mut c, "b", "c", 15, "c >= b + 15");
    assert!(c.potentials.is_none());
    c.check_differences().expect("feasible");
    assert!(
        c.potentials.is_some(),
        "check_differences should retain feasible potentials"
    );

    let mut g = c.growing().expect("growing from checked witness");
    for (u, v) in [
        ("$zero", "c"),
        ("a", "c"),
        ("c", "a"),
        ("a", "a"),
        ("unknown", "unknown"),
    ] {
        for anchor in [false, true] {
            assert_eq!(
                g.distance(u, v, anchor),
                c.distance(u, v).expect("distance"),
                "{u} -> {v} (anchor={anchor})"
            );
        }
    }

    // Adding a reflection introduces a new variable not in any difference edge;
    // potentials must invalidate cleanly so later `growing()` stays sound.
    c.reflected_about("a", "b", "mid", "sym", &[], "");
    assert!(c.potentials.is_none());
    let mut g2 = c.growing().expect("growing after reflected_about");
    assert_eq!(g2.distance("$zero", "c", false), Some(45));

    // `grow_into` passes newly checked witness potentials to an existing
    // `Growing` (as `keep_off::Rounds` does with a fresh closure), and also
    // falls back cleanly when `differences_checked` was preserved incrementally
    // without recomputing `potentials`.
    let mut closure = constraints(5, &[]);
    add(&mut closure, "$zero", "a", 10, "a >= 10");
    add(&mut closure, "a", "b", 20, "b >= a + 20");
    add(&mut closure, "b", "c", 15, "c >= b + 15");
    add(&mut closure, "c", "d", 30, "d >= c + 30");
    closure.check_differences().expect("closure feasible");
    assert!(closure.potentials.is_some());
    closure.grow_into(&mut g);
    assert_eq!(g.distance("$zero", "d", false), Some(75));
    assert_eq!(g.distance("a", "d", true), Some(65));

    add(&mut c, "c", "d", 35, "d >= c + 35");
    assert!(c.differences_checked && c.potentials.is_none());
    c.grow_into(&mut g);
    assert_eq!(g.distance("$zero", "d", false), Some(80));

    // Non-cumulative `grow_into`: when the new system's witness covers all
    // vertices of `Growing` (`a`, `b`, `x`) but violates a retained edge
    // (`x -> b >= 10`), `grow_into` must fall back instead of installing the
    // invalid witness.
    let mut base = constraints(1, &[]);
    add(&mut base, "x", "b", 10, "retained");
    let mut g_retained = base.growing().expect("base feasible");
    assert_eq!(g_retained.distance("x", "b", false), Some(10));
    let mut partial = constraints(1, &[]);
    add(&mut partial, "a", "b", 5, "direct");
    add(&mut partial, "a", "x", -1, "via x");
    partial.check_differences().expect("partial feasible");
    assert!(partial.potentials.is_some());
    partial.grow_into(&mut g_retained);
    assert_eq!(g_retained.distance("a", "b", false), Some(9));
    assert_eq!(g_retained.distance("a", "b", true), Some(9));

    // Cold `growing()` also checks for positive cycles and reports them.
    let mut bad = constraints(5, &[]);
    add(&mut bad, "x", "y", 10, "y >= x + 10");
    add(&mut bad, "y", "x", 5, "x >= y + 5");
    assert!(matches!(bad.growing(), Err(Error::Constraint { .. })));
}

#[test]
fn tied_grow_budget_exhaustion_preserves_proved_feasibility() {
    // 4,096-vertex acyclic chain `$zero -> v0 -> v1 -> ... -> v4095` plus a
    // disconnected `a -> b`: once `Tied` is built with witness potentials,
    // repeated strengthens of `$zero -> v0` prove feasibility via a zero-edge
    // reverse query (`$zero` has no incoming edges) even when `Tied::grow`
    // exhausts its potential-repair budget. Feasibility (`differences_checked`)
    // must remain true so the next self-distance rebuilds `Tied` without
    // repeating a 4,096-pass Bellman-Ford check.
    let chain_len = 4_095_usize;
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "v0", 5, "start");
    for i in 0..chain_len {
        let u = format!("v{i}");
        let v = format!("v{}", i + 1);
        add(&mut c, &u, &v, 0, "chain");
    }
    add(&mut c, "a", "b", 5, "other");
    assert_eq!(c.distance("a", "b"), Ok(Some(5)));
    assert!(c.differences_checked && c.tied.is_some());

    let mut dropped_tied = false;
    for step in 2..=200_i64 {
        add(&mut c, "$zero", "v0", 5 * step, "strengthen");
        assert!(
            c.differences_checked,
            "step {step} cleared proved feasibility on cache-budget exhaustion"
        );
        if c.tied.is_none() {
            dropped_tied = true;
        }
        assert_eq!(c.distance("a", "a"), Ok(Some(0)));
        assert!(c.differences_checked && c.tied.is_some());
    }
    assert!(
        dropped_tied,
        "expected Tied::grow potential-repair budget exhaustion to drop Tied at least once"
    );
    let tail = format!("v{chain_len}");
    assert_eq!(c.distance("$zero", &tail), Ok(Some(1_000)));
    // Closing an actual positive cycle afterwards must still clear
    // `differences_checked` and report the conflict.
    add(&mut c, &tail, "$zero", -995, "positive cycle");
    assert!(!c.differences_checked);
    assert!(matches!(
        c.distance("a", "a"),
        Err(Error::Constraint { .. })
    ));
}

// ---------------------------------------------------------------------------
// Rows with enforcement literals (`enforced`).

const SITE_A: &str = "$site.s.a";
const SITE_B: &str = "$site.s.b";

#[test]
fn an_enforced_row_holds_grid_steps_with_pinned_variables_at_their_values() {
    // 12 <= x + p + 2 y - 2 y <= 23 where a is 1, p pinned at 10, on a 5 nm
    // grid: y cancels, p stands at 10, and 2 <= x <= 13 holds 1 <= x <= 2 in
    // grid steps, the lower bound rounded up and the upper down. It is a row,
    // never a difference.
    let mut c = constraints(5, &[("p", 10)]);
    c.enforced(
        &terms(&[("x", 1), ("p", 1), ("y", 2), ("y", -2)]),
        12,
        Some(23),
        (SITE_A, false),
        "x within a's window",
        &names(&["w"]),
        "a",
    )
    .expect("a row of 64 bits");
    assert_eq!(
        c.sums(),
        [Row {
            terms: terms(&[("x", 1)]),
            lower: 1,
            upper: Some(2),
            reason: s("x within a's window"),
            names: names(&["w"]),
            unit: String::new(),
            source: s("a"),
            enforcement: Some((s(SITE_A), false)),
        }]
    );
    assert!(c.edges.is_empty());
    assert!(c.variables.contains("x") && c.variables.contains(SITE_A));
    assert!(!c.variables.contains("y") && !c.variables.contains("p"));
}

#[test]
fn an_enforced_row_whose_terms_cancel_is_none_or_forces_its_literal_false() {
    // x - x = 0 holds wherever a is: no row. x - x >= 5 holds nowhere: a
    // row of no terms, which holds only where a is 0. x = 3 off the 5 nm
    // grid: bounds of 1 and 0 grid steps, which no point meets, so too.
    let mut c = constraints(5, &[]);
    let lit = (SITE_A, false);
    c.enforced(
        &terms(&[("x", 1), ("x", -1)]),
        0,
        Some(0),
        lit,
        "r",
        &[],
        "",
    )
    .expect("a row");
    assert!(c.sums().is_empty());
    c.enforced(&terms(&[("x", 1), ("x", -1)]), 5, None, lit, "r", &[], "")
        .expect("a row");
    c.enforced(&terms(&[("x", 1)]), 3, Some(3), lit, "x at 3", &[], "")
        .expect("a row");
    let bounds: Vec<(i64, Option<i64>)> = c.sums().iter().map(|r| (r.lower, r.upper)).collect();
    assert_eq!(bounds, [(1, None), (1, Some(0))]);
    assert_eq!(c.sums()[0].terms, terms(&[]));
    assert_eq!(c.sums()[1].terms, terms(&[("x", 1)]));
    assert!(
        c.sums()
            .iter()
            .all(|r| r.enforcement == Some((s(SITE_A), false)))
    );
}

#[test]
fn a_row_enforced_by_a_variable_that_isnt_an_open_binary_is_a_fault() {
    for (pinned, variable) in [(&[][..], "x"), (&[(SITE_A, 1)][..], SITE_A)] {
        let mut c = constraints(5, pinned);
        let found = c.enforced(
            &terms(&[("y", 1)]),
            0,
            None,
            (variable, false),
            "r",
            &[],
            "",
        );
        assert!(
            matches!(&found, Err(Error::Fault(text)) if text.contains("isn't an open binary's")),
            "{found:?}"
        );
        assert!(c.sums().is_empty());
    }
}

#[test]
fn enforced_differences_and_equalities_are_rows_not_differences() {
    // b >= a + 12 where a is 1, on a 5 nm grid: b - a >= 3 steps; a = b
    // where a is 0: b - a = 0.
    let mut c = constraints(5, &[]);
    c.add_enforced("a", "b", 12, (SITE_A, false), "b past a", &[], "")
        .expect("a row");
    c.equal_enforced("a", "b", (SITE_A, true), "a at b", &[], "")
        .expect("a row");
    let found: Vec<_> = c
        .sums()
        .iter()
        .map(|r| (r.terms.clone(), r.lower, r.upper, r.enforcement.clone()))
        .collect();
    assert_eq!(
        found,
        [
            (
                terms(&[("b", 1), ("a", -1)]),
                3,
                None,
                Some((s(SITE_A), false))
            ),
            (
                terms(&[("b", 1), ("a", -1)]),
                0,
                Some(0),
                Some((s(SITE_A), true))
            ),
        ]
    );
    assert!(c.edges.is_empty());
    assert_eq!(c.distance("a", "b"), Ok(None));
}

#[test]
fn an_enforced_row_is_replayed_freed() {
    // Freed, p is a term of its own.
    let mut c = constraints(5, &[("p", 10)]);
    c.enforced(
        &terms(&[("x", 1), ("p", -1)]),
        0,
        None,
        (SITE_A, true),
        "x past p",
        &[],
        "",
    )
    .expect("a row");
    assert_eq!(c.sums()[0].terms, terms(&[("x", 1)]));
    let freed = c.freed(&names(&["p"]), None).expect("freed");
    assert_eq!(freed.sums()[0].terms, terms(&[("x", 1), ("p", -1)]));
    assert_eq!(freed.sums()[0].enforcement, Some((s(SITE_A), true)));
    assert_eq!(freed.added(), c.added());
}

/// A site's two alternatives on a 5 nm grid: one of a and b; x past 50 nm
/// where a is 1, past 20 where b is; and x past 0, which the wire length
/// asks the least of.
fn sited() -> Constraints<Native> {
    let mut c = constraints(5, &[]);
    c.transient(
        vec![Row::new(
            &[(SITE_A, 1), (SITE_B, 1)],
            1,
            Some(1),
            "one alternative",
        )],
        &[],
        &[],
    );
    c.add_enforced("$zero", "x", 50, (SITE_A, false), "a's x", &[], "")
        .expect("a row");
    c.add_enforced("$zero", "x", 20, (SITE_B, false), "b's x", &[], "")
        .expect("a row");
    add(&mut c, "$zero", "x", 0, "x past 0");
    c.objective.insert(s("x"), 1);
    c
}

#[test]
fn a_solve_holds_each_enforced_row_where_its_literal_does() {
    // b is chosen, x at 20 nm; each binary's value is in grid steps times
    // the grid, as the solve gives its own.
    let mut c = sited();
    let found = named(c.solve(), &[SITE_A, SITE_B, "x"]);
    assert_eq!(found, Ok(wide(&[(SITE_A, 0), (SITE_B, 5), ("x", 20)])));
}

#[test]
fn a_drawings_check_reads_a_row_only_where_its_literal_enforces_it() {
    // x at 20 nm with b chosen breaks a's row's terms, which a at 0 leaves
    // unenforced; with a chosen, the point breaks it.
    let mut c = sited();
    let held = c.check(&point(&[(SITE_A, 0), (SITE_B, 5), ("x", 20)]));
    assert!(held.is_ok(), "{held:?}");
    let broken = c.check(&point(&[(SITE_A, 5), (SITE_B, 0), ("x", 20)]));
    assert!(
        matches!(&broken, Err(Error::Fault(text)) if text.starts_with("a's x: the decision's \
             point breaks it on the rows as placed, its sum is 4 grid steps, where it holds at \
             least 10")),
        "{broken:?}"
    );
}

#[test]
fn a_drawings_check_refuses_an_out_of_domain_binary() {
    // a = 10 nm (2 steps) and b = -5 nm (-1 step) satisfy a + b = 1 while
    // neither guard equals 1; check must refuse out-of-domain binaries.
    let mut c = sited();
    let bad = c.check(&point(&[(SITE_A, 10), (SITE_B, -5), ("x", 0)]));
    assert!(
        matches!(&bad, Err(Error::Fault(text)) if text.contains("not 0 or 5 nm for a binary")),
        "{bad:?}"
    );
}

#[test]
fn a_permanent_enforced_row_cannot_keep_a_settled_choice_or_auxiliary_binary() {
    // A choice binary returned by one_of is removed by settle and must be
    // rejected as a permanent enforced row's guard.
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "x", 0, "x");
    add(&mut c, "$zero", "y", 0, "y");
    let choice_bins = c
        .one_of(
            "order",
            Chooses::SameMetal,
            &[
                vec![Wide::new("x", "y", 10, "x before y", &[])],
                vec![Wide::new("y", "x", 10, "y before x", &[])],
            ],
            "order x and y",
            &[],
            10_000,
            None,
        )
        .expect("choice");
    let rejected = c.add_enforced("$zero", "x", 20, (&choice_bins[0], false), "r", &[], "");
    assert!(
        matches!(&rejected, Err(Error::Fault(text)) if text.contains("isn't an open binary's")),
        "{rejected:?}"
    );

    // If a binary is registered as transient auxiliary after an enforced row
    // already referenced it, settle refuses cleanly rather than panicking.
    let mut c2 = constraints(5, &[]);
    add(&mut c2, "$zero", "x", 0, "x");
    c2.add_enforced("$zero", "x", 10, (SITE_A, false), "guarded x", &[], "")
        .expect("enforced");
    c2.transient(
        vec![Row::new(&[(SITE_A, 1)], 0, Some(1), "aux bound")],
        &[s(SITE_A)],
        &[],
    );
    let settled = c2.settle(&wide(&[("$zero", 0), ("x", 10), (SITE_A, 5)]));
    assert!(
        matches!(&settled, Err(Error::Fault(text)) if text.contains("settle removes")),
        "{settled:?}"
    );

    // Same late auxiliary registration dropped via release must also refuse
    // cleanly rather than leaving a dangling guard.
    let mut c3 = constraints(5, &[]);
    add(&mut c3, "$zero", "x", 0, "x");
    c3.add_enforced("$zero", "x", 10, (SITE_A, false), "guarded x", &[], "")
        .expect("enforced");
    let ids = c3.transient(
        vec![Row::new(&[(SITE_A, 1)], 0, Some(1), "aux bound")],
        &[s(SITE_A)],
        &[],
    );
    let released = c3.release(&ids, &[s(SITE_A)], &[]);
    assert!(
        matches!(&released, Err(Error::Fault(text)) if text.contains("release removes")),
        "{released:?}"
    );
}

#[test]
fn an_enforced_tautology_over_wide_pinned_terms_does_not_overflow() {
    // Four pinned variables each with value and coefficient i64::MIN sum to
    // 2^128 >= 1 on grid 1: a tautology that must drop cleanly rather than
    // overflowing i128 and disabling its guard.
    let mut c = constraints(
        1,
        &[
            ("p0", i64::MIN),
            ("p1", i64::MIN),
            ("p2", i64::MIN),
            ("p3", i64::MIN),
        ],
    );
    c.enforced(
        &[
            (s("p0"), i64::MIN),
            (s("p1"), i64::MIN),
            (s("p2"), i64::MIN),
            (s("p3"), i64::MIN),
        ],
        1,
        None,
        (SITE_A, false),
        "wide pinned tautology",
        &[],
        "",
    )
    .expect("tautology drops without overflow");
    assert!(c.sums().is_empty());
}

#[test]
fn a_drawings_check_refuses_enforced_slack_and_preserves_plain_slack_reconstruction() {
    // CP-SAT solves enforced rows on a slack variable natively, while
    // `Constraints::check` (used only in draw passes after materialization)
    // explicitly refuses to heuristically reconstruct a slack constrained by
    // an enforced row rather than returning a confusing broken-row error.
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "k", 0, "k >= 0");
    add(&mut c, "k", "$zero", -10, "k <= 10");
    c.slack.insert(s("k"));
    c.transient(
        vec![Row::new(&[(SITE_A, 1)], 1, Some(1), "b is 1")],
        &[],
        &[],
    );
    c.add_enforced("$zero", "k", 5, (SITE_A, false), "b => k >= 5", &[], "")
        .expect("enforced");
    c.objective.insert(s("k"), 1);
    let solved = c.solve().expect("solves");
    let solved_k = solved.iter().find(|(n, _)| n == "k").expect("k").1;
    assert_eq!(solved_k, 5);
    let mut decision: Ordered<String, i64> = Ordered::new();
    for (n, v) in solved {
        if n != "k" {
            decision.insert(n, i64::try_from(v).expect("i64"));
        }
    }
    let Err(Error::Fault(text)) = c.check(&decision) else {
        panic!("expected Error::Fault for enforced row on slack in check");
    };
    assert!(
        text.contains("b => k >= 5") && text.contains("slack variable"),
        "{text}"
    );

    // Plain-model slack reconstruction stays identical to base:
    // 1. A plain multi-slack row `x - y = 0` with a choice.
    let mut pair = constraints(1, &[]);
    for v in ["x", "y"] {
        add(&mut pair, "$zero", v, 0, "slack >= 0");
        add(&mut pair, v, "$zero", -1, "slack <= 1");
        pair.slack.insert(s(v));
    }
    pair.transient(
        vec![Row::new(&[("x", 1), ("y", -1)], 0, Some(0), "x - y = 0")],
        &[],
        &[],
    );
    pair.one_of(
        "pick",
        Chooses::SameMetal,
        &[
            vec![
                Wide::new("$zero", "x", 1, "x >= 1", &[]),
                Wide::new("$zero", "y", 1, "y >= 1", &[]),
            ],
            vec![
                Wide::new("x", "$zero", 0, "x <= 0", &[]),
                Wide::new("$zero", "y", 1, "y >= 1", &[]),
            ],
        ],
        "pick an option",
        &[],
        10,
        None,
    )
    .expect("choice");
    let solved = pair.solve().expect("solves");
    let mut decision: Ordered<String, i64> = Ordered::new();
    for (n, v) in solved {
        if !n.starts_with('$') && n != "x" && n != "y" {
            decision.insert(n, i64::try_from(v).expect("i64"));
        }
    }
    assert!(pair.check(&decision).is_ok());

    // 2. Plain single-slack bound `x >= 1` alongside `x - y = 0`.
    let mut linked = constraints(1, &[]);
    for v in ["x", "y"] {
        add(&mut linked, "$zero", v, 0, "slack >= 0");
        add(&mut linked, v, "$zero", -2, "slack <= 2");
        linked.slack.insert(s(v));
    }
    linked.transient(
        vec![
            Row::new(&[("x", 1)], 1, None, "x >= 1"),
            Row::new(&[("x", 1), ("y", -1)], 0, Some(0), "x - y = 0"),
        ],
        &[],
        &[],
    );
    let solved = linked.solve().expect("solves");
    let mut decision: Ordered<String, i64> = Ordered::new();
    for (n, v) in solved {
        if !n.starts_with('$') && n != "x" && n != "y" {
            decision.insert(n, i64::try_from(v).expect("i64"));
        }
    }
    assert!(linked.check(&decision).is_ok());

    // 3. Plain one-sided difference bound (`x >= 0`, `y = 0`) with `-x >= -2`
    // and `y - x = 0`.
    let mut one_sided = constraints(1, &[]);
    add(&mut one_sided, "$zero", "x", 0, "x >= 0");
    add(&mut one_sided, "$zero", "y", 0, "y >= 0");
    add(&mut one_sided, "y", "$zero", 0, "y <= 0");
    one_sided.slack.insert(s("x"));
    one_sided.slack.insert(s("y"));
    one_sided.transient(
        vec![
            Row::new(&[("x", -1)], -2, None, "-x >= -2"),
            Row::new(&[("y", 1), ("x", -1)], 0, Some(0), "y - x = 0"),
        ],
        &[],
        &[],
    );
    let solved = one_sided.solve().expect("solves");
    let mut decision: Ordered<String, i64> = Ordered::new();
    for (n, v) in solved {
        if !n.starts_with('$') && n != "x" && n != "y" {
            decision.insert(n, i64::try_from(v).expect("i64"));
        }
    }
    assert!(one_sided.check(&decision).is_ok());

    // 4. Plain row with a non-own binary term (`x + b >= 1` and `-x >= 0` with
    // `b = 1`) keeps base behavior (`x = 0`).
    let mut plain_bin = constraints(1, &[]);
    add(&mut plain_bin, "$zero", "x", 0, "x >= 0");
    add(&mut plain_bin, "x", "$zero", -10, "x <= 10");
    plain_bin.slack.insert(s("x"));
    plain_bin.transient(
        vec![
            Row::new(&[(SITE_A, 1)], 1, Some(1), "b is 1"),
            Row::new(&[("x", 1), (SITE_A, 1)], 1, None, "x + b >= 1"),
            Row::new(&[("x", -1)], 0, None, "-x >= 0"),
        ],
        &[],
        &[],
    );
    let solved = plain_bin.solve().expect("solves");
    let mut decision: Ordered<String, i64> = Ordered::new();
    for (n, v) in solved {
        if n != "x" {
            decision.insert(n, i64::try_from(v).expect("i64"));
        }
    }
    assert!(plain_bin.check(&decision).is_ok());
}
