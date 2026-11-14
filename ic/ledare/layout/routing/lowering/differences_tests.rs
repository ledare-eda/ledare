//! The differences' algorithms as constraints.py's give them: the longest
//! paths, the tied classes' paths held to the longest paths along the edges
//! themselves (constraints_test.py's case), and the cycle check held to
//! Bellman-Ford's passes run to the end, which its stop at a repeating
//! period must leave as they would, on seeded random systems, and to the
//! passes and the waits of constraints.py's check, from a run of it.

use super::*;

fn adjacency(edges: &[(&'static str, &'static str, i64)]) -> Adjacency<&'static str> {
    let mut out: Adjacency<&'static str> = Ordered::new();
    for &(a, b, d) in edges {
        out.setdefault(a, Ordered::new).insert(b, d);
    }
    out
}

#[test]
fn an_ordered_map_keeps_the_first_insertions_place() {
    let mut map = Ordered::new();
    map.insert("b", 1);
    map.insert("a", 2);
    map.insert("b", 3);
    *map.setdefault("c", || 4) += 1;
    *map.setdefault("a", || 0) += 10;
    let entries: Vec<_> = map.iter().map(|(&k, &v)| (k, v)).collect();
    assert_eq!(entries, [("b", 3), ("a", 12), ("c", 5)]);
}

#[test]
fn the_longest_paths_reach_each_variable_once_by_the_longest() {
    // a -> b by 1 and by way of c by 2 + 3: b's longest is 5; d is
    // unreachable from a.
    let edges = adjacency(&[("a", "b", 1), ("a", "c", 2), ("c", "b", 3), ("d", "a", 1)]);
    let found = longest(&"a", &edges);
    let entries: Vec<_> = found.iter().map(|(&k, &v)| (k, v)).collect();
    assert_eq!(entries, [("a", 0), ("b", 5), ("c", 2)]);
    assert_eq!(longest(&"x", &edges).len(), 1);
}

/// Whether `name` is one that the Python's `distance` measures into, the
/// origin or a row's offset.
fn anchor(name: &str) -> bool {
    name == "$zero" || name.starts_with("$row.")
}

#[test]
fn distances_by_tied_classes_are_the_longest_paths() {
    // a = b + 3 ties a and b in one class, c >= a + 2, c <= 10 leads to the
    // origin and a row's offset is after c: each distance, through the
    // classes, or into the origin and the row from all of them, is the
    // longest path from its variable, and again once an order grows
    // (constraints_test.py).
    let names = ["$zero", "$row.top", "a", "b", "c"];
    for (grown, expected) in [(false, (5, -5)), (true, (7, -3))] {
        let edges = vec![
            ("b", "a", 3),
            ("a", "b", -3),
            ("a", "c", if grown { 4 } else { 2 }),
            ("c", "$zero", -10),
            ("c", "$row.top", 1),
        ];
        let mut tied = Tied::new(&edges);
        assert_eq!(
            (
                tied.distance(&"b", &"c", false),
                tied.distance(&"b", &"$zero", true)
            ),
            (Some(expected.0), Some(expected.1))
        );
        let out = adjacency(&edges);
        for before in names {
            let paths = longest(&before, &out);
            for after in names {
                assert_eq!(
                    tied.distance(&before, &after, anchor(after)),
                    paths.get(&after).copied(),
                    "{grown} {before} {after}"
                );
            }
        }
    }
}

/// A seeded generator of numbers, xorshift64.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// System `case` of the random ones: 2 to 31 variables, the first the
/// origin, and as many edges to four times as many, each between two of
/// them by a distance from -20 to 5, so that some systems hold and some
/// have cycles that add up to more than nothing, of several lengths.
fn system(case: u64) -> (usize, Vec<(usize, usize, i64)>) {
    let mut numbers = Numbers(case * 2_654_435_761 + 1);
    let variables = 2 + (numbers.next() % 30) as usize;
    let count = variables + (numbers.next() % (3 * variables as u64)) as usize;
    let edges = (0..count)
        .map(|_| {
            let before = (numbers.next() % variables as u64) as usize;
            let after = (numbers.next() % variables as u64) as usize;
            let distance = (numbers.next() % 26) as i64 - 20;
            (before, after, distance)
        })
        .collect();
    (variables, edges)
}

/// Bellman-Ford's passes run to the end, as many as there are variables,
/// but where one changes nothing.
fn every_pass(variables: usize, edges: &[(usize, usize, i64)], zero: usize) -> Option<Cycle> {
    let mut values = vec![0_i64; variables];
    let mut parents = vec![None; variables];
    let mut last = zero;
    for _ in 0..variables {
        let mut changed = false;
        for (k, &(before, after, distance)) in edges.iter().enumerate() {
            let margin = values[before] + distance - values[after];
            if margin > 0 {
                values[after] += margin;
                parents[after] = Some(k);
                last = after;
                changed = true;
            }
        }
        if !changed {
            return None;
        }
    }
    Some((parents, last))
}

#[test]
fn the_check_leaves_what_every_pass_leaves() {
    let mut cycles = 0;
    for case in 0..2_000 {
        let (variables, edges) = system(case);
        let found = positive_cycle(variables, &edges, 0);
        assert_eq!(found, every_pass(variables, &edges, 0), "case {case}");
        cycles += usize::from(found.is_some());
    }
    // Both kinds of system are among them.
    assert!(cycles > 200 && cycles < 1_800, "{cycles}");
}

#[test]
fn a_chain_fed_by_a_cycle_stops_once_its_growth_has_spread() {
    // A cycle of two that gains 2 a pass feeds a chain of 20 variables listed
    // against its direction, among 301, whose growth spreads a hop a pass:
    // the passes repeat with a period of 1 once it has spread, and the check
    // stops at pass 23 of 301, where constraints.py's stops, with what every
    // pass leaves.
    let mut edges = vec![(1, 2, 1), (2, 1, 1)];
    for i in (2..22).rev() {
        edges.push((i, i + 1, 0));
    }
    let variables = 301;
    let (found, run) = checked(variables, &edges, 0);
    assert_eq!(found, every_pass(variables, &edges, 0));
    assert_eq!(
        run,
        Run {
            passes: 23,
            waited: vec![]
        }
    );
}

#[test]
fn a_slow_cycle_that_a_fast_one_overtakes_is_waited_for() {
    // Two cycles into one variable: a slow one ahead at first, which a fast
    // one overtakes late, so that the passes repeat before the overtaking
    // but a margin changes its sign by the last pass. The period of 1 waits
    // at pass 3 until pass 25, and the check stops at pass 29 of 41, as
    // constraints.py's does, with what every pass leaves.
    let mut edges = vec![
        (1, 2, 50),
        (2, 1, -49),
        (3, 4, 1),
        (4, 3, 2),
        (2, 5, 0),
        (4, 5, 0),
    ];
    for i in 5..40 {
        edges.push((i, i + 1, 0));
    }
    let variables = 41;
    let (found, run) = checked(variables, &edges, 0);
    assert_eq!(found, every_pass(variables, &edges, 0));
    assert_eq!(
        run,
        Run {
            passes: 29,
            waited: vec![(3, 1, 25)]
        }
    );
}

#[test]
fn the_checks_passes_and_waits_are_constraints_pys() {
    // What constraints.py's check did on the seeded systems, from a run of
    // it: the passes and the waits of the first four systems that wait, and
    // over all 2,000, those that stop before their last pass, every period
    // put in waiting, and every pass run.
    for (case, passes, waited) in [
        (5, 16, vec![(12, 1, 13)]),
        (9, 11, vec![(6, 1, 7)]),
        (18, 15, vec![(2, 1, 9)]),
        (28, 27, vec![(6, 1, 8), (14, 1, 15)]),
    ] {
        let (variables, edges) = system(case);
        assert_eq!(
            checked(variables, &edges, 0).1,
            Run { passes, waited },
            "case {case}"
        );
    }
    let (mut early, mut inserts, mut total) = (0, 0, 0);
    for case in 0..2_000 {
        let (variables, edges) = system(case);
        let (found, run) = checked(variables, &edges, 0);
        early += usize::from(found.is_some() && run.passes < variables);
        inserts += run.waited.len();
        total += run.passes;
    }
    assert_eq!((early, inserts, total), (788, 399, 15_887));
}

#[test]
fn a_system_that_holds_has_no_cycle() {
    let edges = [(0, 1, 5), (1, 2, -3), (2, 0, -2)];
    assert_eq!(positive_cycle(3, &edges, 0), None);
}

#[test]
fn floor_division_is_pythons() {
    for (a, b, expected) in [
        (5, 2, 2),
        (-5, 2, -3),
        (5, -2, -3),
        (-5, -2, 2),
        (4, -2, -2),
        (0, -3, 0),
    ] {
        assert_eq!(floor_div(a, b), expected, "{a} // {b}");
    }
}
