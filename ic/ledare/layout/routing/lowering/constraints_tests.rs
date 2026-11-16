//! Relations: pinned variables, freed rows, reflections, sums, tied paths,
//! lowest values, choices and transient rows. Conflict tests derive their
//! exact sums and give integral witnesses after removing each needed row.

use std::cell::Cell;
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

/// A point in each of two rows' windows, an order between them across the
/// channel, and a reflection of two points about the upper row
/// (constraints_test.py's `_stated`).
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
        freed.lowest(&names(&["$row.upper"]), false),
        Ok(wide(&[("$row.upper", 900)]))
    );
    assert_eq!(
        freed.sums()[0].terms,
        terms(&[("r", 1), ("s", 1), ("$row.upper", -1)])
    );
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
        c.lowest(&names(&["$row.b", "$row.c", "$row.a"]), false),
        Ok(wide(&[("$row.b", 700), ("$row.c", 500), ("$row.a", 1200)]))
    );
    let refused = c.summed(&terms(&[("$row.a", 1)]), 3, "a off the grid", &[]);
    assert_eq!(
        refused.expect_err("refused").message().expect("a message"),
        "a off the grid: the relation is off the grid"
    );
}

#[test]
fn a_sum_is_replayed_freed_and_refused_where_pinned_it_fails() {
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
    let refused = c.summed(&four, 100, "the gap c to d as wide as a to b", &[]);
    assert_eq!(
        refused.expect_err("refused").message().expect("a message"),
        "the gap c to d as wide as a to b: it doesn't hold where they stand"
    );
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
fn lowest_with_a_reflection_takes_the_last_lowest_first() {
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "a", 100, "a");
    add(&mut c, "$zero", "b", 100, "b");
    add(&mut c, "a", "b", 0, "b right of a");
    c.reflected_about("a", "b", "c", "a and b about c", &[], "");
    assert_eq!(
        c.lowest(&names(&["a", "b", "c"]), false),
        Ok(wide(&[("a", 100), ("b", 100), ("c", 100)]))
    );
}

#[test]
fn values_that_the_box_decides_are_refused() {
    for least in [false, true] {
        let mut c = constraints(1, &[]);
        c.summed(&terms(&[("a", 1), ("t", -1)]), 50000, "a past t", &[])
            .expect("stated");
        c.summed(&terms(&[("y", 1), ("t", -75000)]), 0, "y with t", &[])
            .expect("stated");
        let found = if least {
            c.least(&terms(&[("a", 1)]), &[], &[])
        } else {
            c.lowest(&names(&["a"]), false)
        };
        assert_eq!(found, Err(Error::BoxDependent(names(&["a"]))));
        assert_eq!(
            found.expect_err("refused").message().expect("a message"),
            "the values that the metric solve found for ['a'] hold only with other \
             coordinates beyond half its box, which nothing anchors: the box decides them"
        );
    }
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
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        self.0.set(self.0.get() + 1);
        cpsat::minimize(rows, objective, hint, budget)
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget)
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget)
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
        let found = c.lowest(&names(&["a"]), false);
        if case == "above" {
            assert_eq!(found, Err(Error::BoxDependent(names(&["a"]))), "{case}");
        } else {
            assert_eq!(found, Ok(wide(&[("a", 10)])), "{case}");
        }
        assert_eq!(counting.0.get(), usize::from(case != "within"), "{case}");
    }
}

#[test]
fn lowest_without_a_point_raises_without_narrowing() {
    let mut c = constraints(1, &[]);
    add(&mut c, "$zero", "a", 100, "a");
    add(&mut c, "$zero", "b", 0, "b");
    c.reflected("a", "b", 50, "a + b", &[], &[], "")
        .expect("stated");
    assert_eq!(
        c.lowest(&names(&["a", "b"]), false),
        Err(Error::held(Held::Unheld, ""))
    );
}

/// x, a column 100 nm wide, between `low` and `high` nm, which a wire's
/// length pulls to the origin, and a choice that keeps it off a gate from
/// -200 to 200 nm (constraints_test.py's `_boxed`).
fn boxed(c: &mut Constraints<Native>, low: i64, high: i64) {
    add(c, "$zero", "x", low, "x from low");
    add(c, "x", "$zero", -high, "x up to high");
    c.at_least_apart("length", "x", "$zero", "x's wire", &[], "");
    c.objective.insert(s("length"), 1);
    c.ties = names(&["x"]);
    c.one_of(
        "gate",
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
    assert_eq!(
        freed.lowest(&names(&["$row.upper"]), false),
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
        pruned.lowest(&names(&["$row.upper"]), false),
        Err(Error::Constraint { .. })
    ));
}

#[test]
fn transient_rows_hold_in_the_solve_until_settled() {
    let mut c = constraints(5, &[]);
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
    assert!(matches!(c.added().last(), Some(Added::AtLeastApart { .. })));
    let point = c.solve().expect("solved");
    let solved = c.settle(&point).expect("settled");
    assert!(solved.contains(&(s("x"), -500)));
    assert!(!solved.iter().any(|(n, _)| *n == side));
    assert!(c.auxiliary.is_empty());
    assert!(!c.variables.contains(&side));
    let left: Vec<&str> = c.sums().iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(left, ["x's wire", "x's wire"]);
    // The next metric carries the work of the last on.
    let carried = c.metric.as_ref().expect("a metric");
    assert_eq!(carried.work.to_bits(), 0x3f17_fbc7_e52a_ac9a);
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
fn lowest_gives_each_name_once() {
    // The Python's dict of the names: {"x": 0}.
    let mut c = constraints(5, &[]);
    add(&mut c, "$zero", "x", -3, "x past -3");
    assert_eq!(c.lowest(&names(&["x", "x"]), false), Ok(wide(&[("x", 0)])));
}

#[test]
fn distances_round_up_to_the_grid_at_every_sign() {
    // Each the Python's: up to the next step, from below as from above,
    // and through a pinned row's offset.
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
    // The Python's: |a - b|'s two rows, a - b first; a reflection's
    // pinned row folded into its bound, its free row by how often it is
    // named; a point its own image; a sum's pinned row folded in and its
    // terms that cancel left out.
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
    // The Python's: the released rows and their binary gone, the other
    // transient row and its variable kept, the determined kept where their
    // first part has none of the gone, and the held difference stated,
    // where it raises x's lower edge in its place.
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
// on both sides of its boundary, in the words of past_64_bits_test.py.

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
    // which the Python's int holds, as the Rust's longest paths do.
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
fn a_cycle_through_the_least_difference_is_found() {
    // Differences at either end of 64 bits, each held, in a positive cycle
    // a, b, c: found as the cycle, a's difference to b no equality though
    // b's back to a is 0 (the negation of -2^63 overflowed there).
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
