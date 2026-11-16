//! The differences' algorithms as constraints.py's give them: the longest
//! paths, the tied classes' paths held to the longest paths along the edges
//! themselves, and cycle conflicts held to full Bellman-Ford passes.
//! Formula-built families protect acceleration and retry bounds without
//! recording a pass schedule.

use super::*;

fn adjacency(edges: &[(&'static str, &'static str, i64)]) -> Adjacency<&'static str> {
    let mut out: Adjacency<&'static str> = Ordered::new();
    for &(a, b, d) in edges {
        out.setdefault(a, Ordered::new).insert(b, i128::from(d));
    }
    out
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

/// Read the conflict from the last changed variable, walking past any
/// tail into its cycle. Edge indices identify the input inequalities.
fn cycle_edges(found: Option<Cycle>, edges: &[(usize, usize, i64)]) -> Vec<usize> {
    let (parents, mut at) = found.expect("a positive cycle");
    for _ in &parents {
        at = edges[parents[at].expect("a predecessor")].0;
    }
    let start = at;
    let mut cycle = Vec::new();
    loop {
        let edge = parents[at].expect("a cycle edge");
        cycle.push(edge);
        at = edges[edge].0;
        if at == start {
            break;
        }
        assert!(cycle.len() <= parents.len());
    }
    cycle.sort_unstable();
    cycle
}

fn assert_winning_cycle(
    variables: usize,
    edges: &[(usize, usize, i64)],
    expected: &[usize],
) -> Run {
    let (found, run) = checked(variables, edges, 0);
    assert_eq!(cycle_edges(found, edges), expected);
    // The reference does every pass; compare the conflict it would emit,
    // without fixing intermediate predecessors or an acceleration schedule.
    assert_eq!(
        cycle_edges(every_pass(variables, edges, 0), edges),
        expected
    );
    run
}

#[test]
fn a_chain_fed_by_a_cycle_stops_before_running_every_pass() {
    // A two-edge cycle gains 2 per pass. Its growth crosses this reverse
    // listed 20-hop tail one hop per pass; after that the passes repeat.
    let mut edges = vec![(1, 2, 1), (2, 1, 1)];
    for i in (2..22).rev() {
        edges.push((i, i + 1, 0));
    }
    let variables = 301;
    let run = assert_winning_cycle(variables, &edges, &[0, 1]);
    assert!(run.passes < variables, "repeated passes must accelerate");
}

#[test]
fn a_faster_cycle_wins_after_its_margin_overtakes_the_lead() {
    // At zero-based pass p, s = p+1, f = 2(p+1). The shared x
    // follows s+50 until 2(p+1) > p+51, or p >= 50. Returning
    // sooner would emit the slow self-cycle instead of the fast one.
    let edges = [(1, 1, 1), (2, 2, 2), (1, 3, 50), (2, 3, 0)];
    let variables = 4 + 200;
    let run = assert_winning_cycle(variables, &edges, &[1]);
    assert!(run.passes > 50);
    assert!(run.passes < variables);
}

#[test]
fn a_period_and_its_multiples_are_not_retried_before_overtaking() {
    let edges = [(1, 1, 1), (2, 2, 2), (1, 3, 50), (2, 3, 0)];
    let run = assert_winning_cycle(204, &edges, &[1]);
    // The growing margin 2(p+1)-(p+51) changes sign at p=50.
    // Before then the same failed period (including any multiple) may
    // schedule a retry only once. Count retries, not their exact log.
    let premature = run.waited.iter().filter(|&&(p, _, _)| p < 50).count();
    assert!(premature <= 1, "redundant period checks: {premature}");
}

#[test]
fn overtaking_on_the_last_pass_changes_the_emitted_conflict() {
    // f's edge is first: at pass p, f=11(p+1), s=10(p+1).
    // s+44 wins while 44 > p+1, but ties on p=43, the last
    // of 44 passes. A tie doesn't relax: f's predecessor survives.
    let edges = [(1, 1, 10), (2, 2, 11), (2, 3, 0), (1, 3, 44)];
    assert_winning_cycle(4 + 40, &edges, &[1]);
}

#[test]
fn two_margin_transitions_preserve_the_fast_conflict_without_redundant_retries() {
    // Before f relaxes again, the previous x is 10p+20. Its margin
    // is 11(p+1)-(10p+20)=p-9, first positive at p=10.
    // Then s's margin is 10(p+1)+20-11(p+1)=19-p,
    // first nonpositive at p=19. The final conflict is f's cycle.
    let edges = [(1, 1, 10), (2, 2, 11), (2, 3, 0), (1, 3, 20)];
    let variables = 44;
    let run = assert_winning_cycle(variables, &edges, &[1]);
    assert!(run.passes > 19 && run.passes < variables);
    // Each interval has a fixed sign pattern and affine margins. Once
    // rejected there, period 1 and its multiples need no further trial
    // until that interval's analytically derived transition.
    for (start, end) in [(0, 10), (10, 19)] {
        let retries = run
            .waited
            .iter()
            .filter(|&&(p, _, _)| start <= p && p < end)
            .count();
        assert!(
            retries <= 1,
            "redundant retries in {start}..{end}: {retries}"
        );
    }
}

#[test]
fn a_period_six_ring_accelerates_and_reports_the_faster_cycle() {
    // Reverse edge order advances around a seven-node ring in six
    // passes: only the wrap and its successor can relax in one pass.
    // c3 at the end of pass p is floor((p+4)/6). The shared x
    // follows c3+60 until p+1 > floor((p+4)/6)+60, first at p=72.
    let mut edges: Vec<_> = (0..7)
        .rev()
        .map(|i| (3 + i, 3 + (i + 1) % 7, i64::from(i == 0)))
        .collect();
    edges.extend([(1, 1, 1), (6, 2, 60), (1, 2, 0)]);
    let variables = 10 + 400;
    let run = assert_winning_cycle(variables, &edges, &[7]);
    assert!(run.passes > 72, "the fast cycle must first overtake");
    assert!(
        run.passes < variables / 4,
        "the period-six family must accelerate"
    );
}

#[test]
fn a_system_that_holds_has_no_cycle() {
    let edges = [(0, 1, 5), (1, 2, -3), (2, 0, -2)];
    assert_eq!(positive_cycle(3, &edges, 0), None);
}
