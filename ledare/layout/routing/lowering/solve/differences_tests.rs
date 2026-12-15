// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The differences' algorithms: the longest paths, the tied classes' paths
//! held to the longest paths along the edges themselves, and cycle
//! conflicts held to full Bellman-Ford passes. Formula-built families
//! protect acceleration and retry bounds without recording a pass schedule.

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

/// Whether `name` is one that `Constraints::distance` measures into, the
/// origin or a row's offset.
fn anchor(name: &str) -> bool {
    name == "$zero" || name.starts_with("$row.")
}

#[test]
fn distances_by_tied_classes_are_the_longest_paths() {
    // a = b + 3 ties a and b in one class, c >= a + 2, c <= 10 leads to the
    // origin and a row's offset is after c: each distance, through the
    // classes, or into the origin and the row from all of them, is the
    // longest path from its variable, and again once an order grows.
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

#[test]
fn tied_paths_match_named_paths_across_feasible_systems() {
    // Potentials witness feasibility, including zero cycles and ties. A
    // random edge only weakens their difference. Repeated pairs check the
    // last edge's distance; disconnected and absent names check None and 0.
    for case in 0..250 {
        let mut numbers = Numbers(case * 2_654_435_761 + 1);
        let count = 2 + (numbers.next() % 30) as usize;
        let names: Vec<_> = (0..=count).map(|i| format!("v{i}")).collect();
        let potentials: Vec<_> = (0..count)
            .map(|_| (numbers.next() % 2_000_001) as i64 - 1_000_000)
            .collect();
        let mut edges = Vec::new();
        for i in (0..count - 1).step_by(3) {
            let distance = potentials[i + 1] - potentials[i];
            edges.push((names[i].clone(), names[i + 1].clone(), distance));
            edges.push((names[i + 1].clone(), names[i].clone(), -distance));
        }
        for _ in 0..3 * count {
            let before = (numbers.next() % count as u64) as usize;
            let after = (numbers.next() % count as u64) as usize;
            let distance = potentials[after] - potentials[before] - (numbers.next() % 8) as i64;
            edges.push((names[before].clone(), names[after].clone(), distance));
        }
        let mut out: Adjacency<String> = Ordered::new();
        for (before, after, distance) in &edges {
            out.setdefault(before.clone(), Ordered::new)
                .insert(after.clone(), i128::from(*distance));
        }
        let mut tied = Tied::new(&edges);
        for before in &names {
            let paths = longest(before, &out);
            for after in &names {
                for anchor in [false, true] {
                    assert_eq!(
                        tied.distance(before, after, anchor),
                        paths.get(after).copied(),
                        "case {case}, {before} -> {after}, anchor {anchor}"
                    );
                }
            }
        }
    }
}

#[test]
fn grown_tied_paths_match_paths_found_again() {
    // The random feasible systems' edges added one at a time to classes
    // tied of the first few, each asked between additions so that its
    // kept paths grow: each edge that ties no classes grows them, an edge
    // back by as much as one already held finds them again, as
    // `Constraints::add` does, and every distance is the longest path of
    // the edges so far, the larger of two between the same variables.
    for case in 0..100 {
        let mut numbers = Numbers(case * 2_654_435_761 + 7);
        let count = 2 + (numbers.next() % 20) as usize;
        let names: Vec<_> = (0..count).map(|i| format!("v{i}")).collect();
        let potentials: Vec<_> = (0..count)
            .map(|_| (numbers.next() % 2_001) as i64 - 1_000)
            .collect();
        let mut edges = Vec::new();
        for i in (0..count - 1).step_by(3) {
            let distance = potentials[i + 1] - potentials[i];
            edges.push((i, i + 1, distance));
            edges.push((i + 1, i, -distance));
        }
        for _ in 0..3 * count {
            let before = (numbers.next() % count as u64) as usize;
            let after = (numbers.next() % count as u64) as usize;
            let distance = potentials[after] - potentials[before] - (numbers.next() % 3) as i64;
            edges.push((before, after, distance));
        }
        let first = edges.len().min(4);
        let mut held: Ordered<(String, String), i64> = Ordered::new();
        let hold = |held: &mut Ordered<(String, String), i64>, (a, b, d): (usize, usize, i64)| {
            let key = (names[a].clone(), names[b].clone());
            if held.get(&key).is_none_or(|&known| known < d) {
                held.insert(key, d);
            }
        };
        let as_edges = |held: &Ordered<(String, String), i64>| -> Vec<(String, String, i64)> {
            held.iter()
                .map(|((a, b), &d)| (a.clone(), b.clone(), d))
                .collect()
        };
        for &edge in &edges[..first] {
            hold(&mut held, edge);
        }
        let mut tied = Tied::new(&as_edges(&held));
        let mut rebuilt = 0;
        for &(a, b, d) in &edges[first..] {
            let back = held.get(&(names[b].clone(), names[a].clone())).copied();
            let ties = a == b || back.is_some_and(|back| back + d >= 0);
            hold(&mut held, (a, b, d));
            if ties || !tied.grow(&names[a], &names[b], d) {
                tied = Tied::new(&as_edges(&held));
                rebuilt += 1;
            }
            let mut out: Adjacency<String> = Ordered::new();
            for ((x, y), &e) in held.iter() {
                out.setdefault(x.clone(), Ordered::new)
                    .insert(y.clone(), i128::from(e));
            }
            for before in &names {
                let paths = longest(before, &out);
                for after in &names {
                    for anchor in [false, true] {
                        assert_eq!(
                            tied.distance(before, after, anchor),
                            paths.get(after).copied(),
                            "case {case}, {before} -> {after}, anchor {anchor}"
                        );
                    }
                }
            }
        }
        assert!(rebuilt < edges.len() - first, "case {case} grew some");
    }
}

/// `tied` with the edge from `a` to `b` of `distance` added to `edges`, as
/// `Constraints::add` keeps it: grown where the path back, asked once,
/// closes no cycle and its work holds out, else found again of the edges;
/// and whether it was found again.
fn added(
    tied: &mut Tied<String>,
    edges: &mut Vec<(String, String, i64)>,
    (a, b): (&str, &str),
    distance: i64,
) -> bool {
    edges.push((a.to_string(), b.to_string(), distance));
    let (a, b) = (a.to_string(), b.to_string());
    let grown = match tied.distance_once(&b, &a, anchor(&a)) {
        DistanceOnce::Found(back) => {
            assert!(back + i128::from(distance) <= 0);
            tied.grow(&a, &b, distance)
        }
        DistanceOnce::Unreachable => tied.grow(&a, &b, distance),
        DistanceOnce::BudgetExhausted => false,
    };
    if !grown {
        *tied = Tied::new(edges);
    }
    !grown
}

#[test]
fn tied_paths_kept_stay_bounded_as_a_chain_grows() {
    // A chain of 1200 edges of -1 into an anchor, each strengthened to 0
    // from the left: the path back across each, asked once, keeps
    // nothing, and the anchor's path, asked after each, alone is kept;
    // the searches back, each down the rest of the chain, run out of the
    // work that the classes allow every so often, and the classes are
    // found again, a few times in all. Then each variable asked from and
    // an edge out of it added: the paths kept, each grown by every edge
    // added, are dropped past the classes' bound.
    let count = 1200;
    let names: Vec<String> = (0..=count).map(|i| format!("v{i}")).collect();
    let anchor = &names[count];
    let mut edges: Vec<(String, String, i64)> = (0..count)
        .map(|i| (names[i].clone(), names[i + 1].clone(), -1))
        .collect();
    let mut tied = Tied::new(&edges);
    assert_eq!(
        tied.distance(&names[0], anchor, true),
        Some(-(count as i128))
    );
    let mut rebuilt = 0;
    for i in 0..count {
        if added(&mut tied, &mut edges, (&names[i], &names[i + 1]), 0) {
            rebuilt += 1;
        }
        let left = (count - i - 1) as i128;
        assert_eq!(tied.distance(&names[0], anchor, true), Some(-left));
        assert!(tied.classes.kept() <= count + 1, "{}", tied.classes.kept());
    }
    assert!(
        0 < rebuilt && rebuilt < count / 10,
        "found again {rebuilt} times"
    );
    let mut dropped = 0;
    for (i, before) in names.iter().enumerate() {
        assert_eq!(tied.distance(before, anchor, false), Some(0), "v{i}");
        let kept = tied.classes.kept();
        let again = added(&mut tied, &mut edges, (before, &format!("w{i}")), 1);
        let bound = KEPT_PER_CLASS * tied.classes.len() + KEPT_LEAST;
        if again || tied.classes.kept() < kept {
            dropped += 1;
        }
        assert!(kept <= bound + 2 * (count + 1), "{kept} past {bound}");
    }
    assert!(dropped > 0, "the bound dropped the paths kept");
}

#[test]
fn an_edge_that_would_grow_the_paths_kept_past_the_bound_drops_them() {
    // 2200 variables, each before a hub, asked from, and into the hub
    // from all of them, so that paths both ways are kept, and a chain of
    // 2200 more: an edge from the hub into the chain would grow each path
    // from a variable by the whole chain, past the classes' work, so it
    // says so and drops every path kept, and the distances stay the
    // longest.
    let count = 2200;
    let sources: Vec<String> = (0..count).map(|i| format!("s{i}")).collect();
    let chain: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
    let hub = "hub".to_string();
    let mut edges: Vec<(String, String, i64)> = sources
        .iter()
        .map(|s| (s.clone(), hub.clone(), 1))
        .collect();
    edges.extend((0..count - 1).map(|i| (chain[i].clone(), chain[i + 1].clone(), 1)));
    let mut tied = Tied::new(&edges);
    for source in &sources {
        assert_eq!(tied.distance(source, &hub, false), Some(1));
    }
    assert_eq!(tied.distance(&sources[0], &hub, true), Some(1));
    assert_eq!(tied.classes.kept(), 3 * count + 1);
    assert!(!tied.grow(&hub, &chain[0], 1), "past the classes' work");
    assert_eq!(tied.classes.kept(), 0);
    let last = &chain[count - 1];
    assert_eq!(
        tied.distance(&sources[0], last, false),
        Some(count as i128 + 1)
    );
    assert_eq!(
        tied.distance(&sources[count - 1], last, true),
        Some(count as i128 + 1)
    );
}

#[test]
fn edges_into_sinks_added_to_many_paths_kept_take_the_work_of_looking_at_each() {
    // 2000 edges apart, each from a variable asked from, so that 2000
    // paths are kept, each strengthened in turn: each lengthens one path
    // to a variable that nothing leads on from, so that it relaxes
    // nothing further, but each path kept is looked at for each, which
    // runs out of the classes' work, and the classes are found again
    // rather than looked through 2000 times over.
    let count = 2000;
    let names = |i: usize| (format!("a{i}"), format!("b{i}"));
    let mut edges: Vec<(String, String, i64)> = (0..count)
        .map(|i| {
            let (a, b) = names(i);
            (a, b, 1)
        })
        .collect();
    let mut tied = Tied::new(&edges);
    for i in 0..count {
        let (a, b) = names(i);
        assert_eq!(tied.distance(&a, &b, false), Some(1));
    }
    assert_eq!(tied.classes.from.len(), count);
    let mut rebuilt = 0;
    for i in 0..count {
        let (a, b) = names(i);
        if added(&mut tied, &mut edges, (&a, &b), 2) {
            rebuilt += 1;
        }
    }
    assert!(rebuilt > 0, "the paths kept, looked at, took the work");
    for i in 0..count {
        let (a, b) = names(i);
        assert_eq!(tied.distance(&a, &b, false), Some(2));
    }
}

#[test]
fn an_edge_no_longer_than_one_held_between_its_classes_looks_at_no_path() {
    // a and a2 tied, a 5 before b and a2 1 before it, so that between
    // their classes b is 5 after; 2000 paths kept, each into b from a
    // variable before a. a2 to b strengthened to 2, 3 and 4 is no longer
    // than the 5 held between the classes: it changes no edge between
    // them, grows no path, looks at none, and takes none of the work.
    let count = 2000;
    let mut edges: Vec<(String, String, i64)> = vec![
        ("a".into(), "a2".into(), 0),
        ("a2".into(), "a".into(), 0),
        ("a".into(), "b".into(), 5),
        ("a2".into(), "b".into(), 1),
    ];
    let sources: Vec<String> = (0..count).map(|i| format!("s{i}")).collect();
    edges.extend(sources.iter().map(|s| (s.clone(), "a".to_string(), 1)));
    let mut tied = Tied::new(&edges);
    let b = "b".to_string();
    for source in &sources {
        assert_eq!(tied.distance(source, &b, false), Some(6));
    }
    let work = tied.work;
    for distance in [2, 3, 4] {
        assert!(tied.grow(&"a2".to_string(), &b, distance));
    }
    assert_eq!(tied.work, work);
    assert_eq!(tied.classes.from.len(), count);
    assert_eq!(tied.distance(&sources[0], &b, false), Some(6));
}

#[test]
fn edges_added_within_a_class_drop_the_paths_kept_past_the_bound_too() {
    // 2048 variables tied to a hub and a chain of 2048 more into a sink:
    // edges added between the tied variables, within their class, grow no
    // path, and each is followed by a path asked from the next variable of
    // the chain, kept, each a suffix of it; the edges within the class
    // drop the paths kept past the bound as any edge does, so they don't
    // keep every suffix.
    let count = 2048;
    let tied_names: Vec<String> = (0..count).map(|i| format!("t{i}")).collect();
    let chain: Vec<String> = (0..count).map(|i| format!("c{i}")).collect();
    let hub = "hub".to_string();
    let mut edges: Vec<(String, String, i64)> = Vec::new();
    for t in &tied_names {
        edges.push((hub.clone(), t.clone(), 0));
        edges.push((t.clone(), hub.clone(), 0));
    }
    edges.extend((0..count - 1).map(|i| (chain[i].clone(), chain[i + 1].clone(), 1)));
    let sink = &chain[count - 1];
    let mut tied = Tied::new(&edges);
    let bound = KEPT_PER_CLASS * tied.classes.len() + KEPT_LEAST;
    for i in 0..count - 1 {
        added(
            &mut tied,
            &mut edges,
            (&tied_names[i], &tied_names[i + 1]),
            0,
        );
        let left = (count - 1 - i) as i128;
        assert_eq!(tied.distance(&chain[i], sink, false), Some(left));
        assert!(
            tied.classes.kept() <= bound + count,
            "{} past {bound}",
            tied.classes.kept()
        );
    }
}

#[test]
#[should_panic(expected = "no cycle of differences that adds up to more than nothing")]
fn the_least_of_tight_edges_that_dont_hold_together_panics_rather_than_running_on() {
    // b 1 after the origin, c 1 after it and b 1 after c: the first edge
    // held tight, its reverse closes a cycle of 1 through the origin,
    // which the search stops at Bellman-Ford's bound.
    least_holding(3, &[(0, 1, 1), (0, 2, 1), (2, 1, 1)], &[0], 0);
}

#[test]
fn a_search_back_that_would_take_more_than_the_classes_allow_gives_up() {
    // s before each of 4000 variables, v4000 first, by 2i before vi, and
    // a chain of them by -1: a search from s relaxes the chain again from
    // each, quadratically, so the path back from s to a variable apart
    // from them, asked once, runs out of the classes' work, says so, and
    // leaves the search's scratch empty for the next.
    let count = 4000;
    let names: Vec<String> = (1..=count).map(|i| format!("v{i}")).collect();
    let mut edges: Vec<(String, String, i64)> = (1..=count)
        .rev()
        .map(|i| ("s".to_string(), names[i - 1].clone(), -2 * i as i64))
        .collect();
    edges.extend((0..count - 1).map(|i| (names[i].clone(), names[i + 1].clone(), -1)));
    edges.push(("a".to_string(), "b".to_string(), 1));
    let mut tied = Tied::new(&edges);
    let (s, a) = ("s".to_string(), "a".to_string());
    assert_eq!(
        tied.distance_once(&s, &a, false),
        DistanceOnce::BudgetExhausted
    );
    assert_eq!(tied.classes.kept(), 0);
    let last = &names[count - 1];
    assert_eq!(tied.distance(&s, last, false), Some(-(count as i128) - 1));
    assert_eq!(tied.distance(&a, &"b".to_string(), false), Some(1));
}

#[test]
fn a_search_with_negative_chains_does_not_go_quadratic() {
    // The 4000-node negative chain that triggers quadratic relaxations in
    // plain SPFA completes in linear O(E) work for cold `Growing::distance`
    // (via Phase 1 -> Phase 2 local potentials + Dijkstra) and for warm
    // `Tied::from_indexed` single-target queries (at most E edges).
    let count = 4000;
    let names: Vec<String> = (1..=count).map(|i| format!("v{i}")).collect();
    let mut edges: Vec<(String, String, i64)> = (1..=count)
        .rev()
        .map(|i| ("s".to_string(), names[i - 1].clone(), -2 * i as i64))
        .collect();
    edges.extend((0..count - 1).map(|i| (names[i].clone(), names[i + 1].clone(), -1)));
    edges.push(("a".to_string(), "b".to_string(), 1));
    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(
        growing.distance("s", names[count - 1].as_str(), false),
        Some(-(count as i128) - 1)
    );
    assert!(
        growing.inner.edge_visits <= 6 * edges.len(),
        "cold Growing visited {} > 6 * {} edges",
        growing.inner.edge_visits,
        edges.len()
    );

    // With precomputed potentials (as `Constraints::distance` builds `Tied`),
    // a single `distance_once` scans at most E edges.
    let mut all_names: Vec<String> = vec!["s".into(), "a".into(), "b".into()];
    all_names.extend(names.iter().cloned());
    let name_refs: Vec<&String> = all_names.iter().collect();
    let idx: HashMap<&str, usize> = all_names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let indexed: Vec<(usize, usize, i64)> = edges
        .iter()
        .map(|(u, v, d)| (idx[u.as_str()], idx[v.as_str()], *d))
        .collect();
    let potentials = check_or_potentials(all_names.len(), &indexed, 0).expect("feasible");
    let mut warm = Tied::from_indexed(&name_refs, &indexed, &potentials);
    let before_warm = warm.work;
    assert_eq!(
        warm.distance_once("s", "a", false),
        DistanceOnce::Unreachable
    );
    let warm_spent = before_warm - warm.work;
    assert!(
        warm_spent <= edges.len(),
        "warm spent {warm_spent} > {} edges",
        edges.len()
    );
}

#[test]
fn tied_class_paths_keep_sums_wider_than_an_edge() {
    let edges = [
        ("a", "b", i64::MAX),
        ("b", "a", -i64::MAX),
        ("b", "c", i64::MAX),
        ("c", "d", i64::MIN),
    ];
    let out = adjacency(&edges);
    let mut tied = Tied::new(&edges);
    assert_eq!(
        tied.distance(&"a", &"c", false),
        Some(2 * i128::from(i64::MAX))
    );
    for before in ["a", "b", "c", "d", "absent"] {
        let paths = longest(&before, &out);
        for after in ["a", "b", "c", "d", "absent"] {
            for anchor in [false, true] {
                assert_eq!(
                    tied.distance(&before, &after, anchor),
                    paths.get(&after).copied(),
                    "{before} -> {after}, anchor {anchor}"
                );
            }
        }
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

/// The longest path between each two of `variables` along `edges`, each
/// `(before, after, distance)`, the larger of two between the same
/// variables the same way, by Floyd and Warshall's closure, which shares
/// nothing with `longest` or `Growing`; None where the edges have a cycle
/// that adds up to more than nothing.
fn closure(variables: usize, edges: &[(usize, usize, i64)]) -> Option<Vec<Vec<Option<i128>>>> {
    let mut found = vec![vec![None; variables]; variables];
    for (i, row) in found.iter_mut().enumerate() {
        row[i] = Some(0);
    }
    for &(before, after, distance) in edges {
        let known = &mut found[before][after];
        *known = (*known).max(Some(i128::from(distance)));
    }
    for k in 0..variables {
        for i in 0..variables {
            for j in 0..variables {
                if let (Some(a), Some(b)) = (found[i][k], found[k][j]) {
                    found[i][j] = found[i][j].max(Some(a + b));
                }
            }
        }
    }
    (0..variables)
        .all(|i| found[i][i] == Some(0))
        .then_some(found)
}

/// Edges between the variables of `system(case)`'s, each by its name.
fn named(edges: &[(usize, usize, i64)]) -> Vec<(String, String, i64)> {
    edges
        .iter()
        .map(|&(b, a, d)| (format!("v{b}"), format!("v{a}"), d))
        .collect()
}

fn as_given(edges: &[(String, String, i64)]) -> impl Iterator<Item = (&String, &String, i64)> {
    edges.iter().map(|(b, a, d)| (b, a, *d))
}

#[test]
fn grown_paths_are_the_longest_paths_of_every_edge_added() {
    // Each case's system, without the edges whose cycle adds up to more
    // than nothing, is given in three parts, each asked about, both ways,
    // between every two variables before the next is added, so that each
    // answer after the first part is a path kept and grown. Each part
    // holds new edges and edges that it lengthens, some of them chained,
    // and each answer must be the closure's of every edge given so far.
    let (mut asked, mut grew, mut lengthened) = (0, 0, 0);
    for case in 0..400 {
        let (variables, mut edges) = system(case);
        let variables = variables.min(9);
        edges.retain(|&(b, a, _)| b < variables && a < variables);
        let mut numbers = Numbers(case + 7);
        // Lengthen some edges given before, in a later part.
        let mut longer = Vec::new();
        for &(b, a, d) in &edges {
            if numbers.next().is_multiple_of(3) {
                longer.push((b, a, d + 1 + (numbers.next() % 4) as i64));
            }
        }
        edges.extend(longer);
        let third = edges.len().div_ceil(3);
        let mut given: Vec<(usize, usize, i64)> = Vec::new();
        let mut growing: Growing<String> = Growing::new(as_given(&[]));
        let mut before: Option<Vec<Vec<Option<i128>>>> = None;
        for part in edges.chunks(third) {
            let longer = part
                .iter()
                .filter(|&&(b, a, d)| given.iter().any(|&(c, e, f)| (c, e) == (b, a) && f < d))
                .count();
            given.extend(part);
            let Some(expected) = closure(variables, &given) else {
                break;
            };
            growing.grow(as_given(&named(part)));
            lengthened += longer;
            for i in 0..variables {
                for j in 0..variables {
                    let (b, a) = (format!("v{i}"), format!("v{j}"));
                    for anchor in [false, true] {
                        let found = growing.distance(&b, &a, anchor);
                        assert_eq!(found, expected[i][j], "case {case}, {i} to {j}, {anchor}");
                        asked += 1;
                    }
                    grew += usize::from(before.as_ref().is_some_and(|b| b[i][j] != expected[i][j]));
                }
            }
            before = Some(expected);
        }
    }
    // The parts lengthen paths kept from before, and edges given before.
    assert!(
        asked > 100_000 && grew > 5_000 && lengthened > 800,
        "{asked} {grew} {lengthened}"
    );
}

#[test]
fn a_path_kept_grows_on_from_an_edge_added_and_one_lengthened_never_a_shorter() {
    let edges = [("a", "b", 2), ("b", "c", 3)];
    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    // a to c along both: 2 + 3; into c from a, the same.
    assert_eq!(growing.distance(&"a", &"c", false), Some(5));
    assert_eq!(growing.distance(&"a", &"c", true), Some(5));
    assert_eq!(growing.distance(&"d", &"c", true), None);
    // a to d, then d to b, given after it: a reaches d, then b by 4 + 1,
    // longer than its 2, and so c by 5 + 3, which no edge added reaches
    // directly; into c, d is 1 + 3 from c, and a 4 + 4.
    let added = [("d", "b", 1), ("a", "d", 4)];
    growing.grow(added.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance(&"a", &"c", false), Some(8));
    assert_eq!(growing.distance(&"a", &"c", true), Some(8));
    assert_eq!(growing.distance(&"d", &"c", true), Some(4));
    // b to c lengthened from 3 to 10: 5 + 10 from a, 1 + 10 from d.
    let lengthened = [("b", "c", 10)];
    growing.grow(lengthened.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance(&"a", &"c", false), Some(15));
    assert_eq!(growing.distance(&"a", &"c", true), Some(15));
    assert_eq!(growing.distance(&"d", &"c", true), Some(11));
    // e to f by 2, then again by 1, shorter than held, which changes
    // nothing: asked only after, from e and into f, which no path kept
    // before, e to f is 2, its only path, not 1.
    let held = [("e", "f", 2)];
    growing.grow(held.iter().map(|(b, a, d)| (b, a, *d)));
    let shorter = [("e", "f", 1)];
    growing.grow(shorter.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance(&"e", &"f", false), Some(2));
    assert_eq!(growing.distance(&"e", &"f", true), Some(2));
    // A variable of no edge reaches itself alone.
    assert_eq!(growing.distance(&"g", &"g", false), Some(0));
    assert_eq!(growing.distance(&"g", &"a", false), None);
}

/// The point that holds `edges`, each `(before, after, distance)`, with
/// the edges `tight` held both ways, the origin `zero` at 0, each variable
/// as low as it can be: the longest paths from the origin by Floyd and
/// Warshall's closure, which shares nothing with `optimum`; None where it
/// doesn't reach a variable.
fn closure_least(
    variables: usize,
    edges: &[(usize, usize, i64)],
    tight: &[usize],
    zero: usize,
) -> Vec<Option<i128>> {
    let mut held = edges.to_vec();
    held.extend(tight.iter().map(|&k| (edges[k].1, edges[k].0, -edges[k].2)));
    let closure = closure(variables, &held).expect("the tight edges hold");
    closure[zero].clone()
}

/// That `least_holding` gives `expected`, the point that holds `edges` with
/// `tight` held both ways, as the closure does too (`closure_least`).
fn assert_least(
    variables: usize,
    edges: &[(usize, usize, i64)],
    tight: &[usize],
    expected: &[Option<i128>],
) {
    assert_eq!(least_holding(variables, edges, tight, 0), expected);
    assert_eq!(closure_least(variables, edges, tight, 0), expected);
}

#[test]
fn a_wire_between_two_windows_is_as_short_as_their_inner_edges_let_it() {
    // The origin 0, p in [-10, -4], q in [4, 10] and q >= p + 1, a wire
    // from p to q whose length, q - p, the objective is. Its least, 8, is
    // at p = -4 and q = 4 alone, each at its window's inner edge, which
    // the edges p <= -4 (1) and q >= 4 (2) hold tight; the dual's flow, a
    // unit out of p into q, takes the cheaper of its two paths, p to the
    // origin to q, of 4 + 4, not the wire's own edge (4) of 1. The least
    // point of the edges, where the objective counts for nothing, is p =
    // -10 and q = 4, 14 long; a flow along each wire's own edge would
    // hold q = p + 1, which no point in the windows holds.
    let edges = [(0, 1, -10), (1, 0, 4), (0, 2, 4), (2, 0, -10), (1, 2, 1)];
    let costs = [(2, 1), (1, -1)];
    assert_eq!(optimum(3, &edges, 0, &costs), Optimum::Tight(vec![1, 2]));
    assert_least(3, &edges, &[1, 2], &[Some(0), Some(-4), Some(4)]);
}

#[test]
fn of_several_optima_the_least_holds_each_variable_as_low_as_it_can_be() {
    // p in [-10, 0], q in [-5, 10] and q >= p + 1: the wire's least
    // length is 1, at q = p + 1 for each p from -6 to 0, so the wire's own
    // edge (4) is the one that the flow carries, of 1 where the way by the
    // origin, p <= 0 then q >= -5, is of 0 - 5. Held tight, its least
    // point is q = -5, p = -6: where q's window lets p be the least, not
    // the edges' least point, p = -10 and q = -5, 5 long, nor any other
    // optimum, such as p = 0 and q = 1, at which each step would stop
    // that keeps every edge that the flow carries tight but doesn't lower
    // the point.
    let edges = [(0, 1, -10), (1, 0, 0), (0, 2, -5), (2, 0, -10), (1, 2, 1)];
    let costs = [(1, -1), (2, 1)];
    assert_eq!(optimum(3, &edges, 0, &costs), Optimum::Tight(vec![4]));
    assert_least(3, &edges, &[4], &[Some(0), Some(-6), Some(-5)]);
}

#[test]
fn the_costs_of_one_variable_add_up_and_the_origins_count_for_nothing() {
    // a in [0, 10]: costs of a +1, -3 and +1 add up to -1, which raises
    // a to 10, held by a <= 10 (1); a wrong solve that kept the last cost
    // alone, +1, or the first, would hold a >= 0 (0). A cost of the
    // origin, fixed at 0, changes nothing, of either sign.
    let edges = [(0, 1, 0), (1, 0, -10)];
    for origin in [-5, 0, 5] {
        let costs = [(1, 1), (0, origin), (1, -3), (1, 1)];
        assert_eq!(optimum(2, &edges, 0, &costs), Optimum::Tight(vec![1]));
    }
}

#[test]
fn a_variable_that_the_objective_holds_up_is_reached_by_the_tight_edges() {
    // f has no lower bound, b none either, and a = 0: f <= a - 2, b <= a,
    // neither reached from the origin, which the flow takes as any other
    // (its caller refuses such a variable before it asks). The objective a
    // - f, a wire from f to a, raises f to -2, tight against a (2), so
    // that the least point reaches f there; b, which the objective doesn't
    // name, is reached by nothing.
    let edges = [(0, 1, 0), (1, 0, 0), (2, 1, 2), (3, 1, 0)];
    let costs = [(1, 1), (2, -1)];
    assert_eq!(optimum(4, &edges, 0, &costs), Optimum::Tight(vec![2]));
    assert_least(4, &edges, &[2], &[Some(0), Some(0), Some(-2), None]);
}

#[test]
fn an_objective_without_a_least_names_the_variables_that_lower_it() {
    // a >= 0 and nothing above it, its cost -1: a moving up lowers the
    // objective without bound, a alone, not the origin nor b, which no
    // cost names, below b's own window.
    let up = [(0, 1, 0), (0, 2, 3), (2, 0, -5)];
    assert_eq!(optimum(3, &up, 0, &[(1, -1)]), Optimum::Unbounded(vec![1]));
    // b <= 5, c <= b and nothing below either, c's cost 1, b's 0: c moving
    // down lowers it, alone, as b may stay; d, of no edge, and the
    // origin, which the search reaches, aren't among those that move.
    let down = [(1, 0, -5), (2, 1, 0)];
    assert_eq!(
        optimum(4, &down, 0, &[(2, 1), (1, 0)]),
        Optimum::Unbounded(vec![2])
    );
    // A cost on a variable of no edge, of either sign, moves it alone, up
    // where the search reaches it from it, down where it reaches the
    // origin and not it.
    for cost in [-2, 2] {
        assert_eq!(
            optimum(4, &up, 0, &[(3, cost)]),
            Optimum::Unbounded(vec![3])
        );
    }
}

#[test]
fn distances_past_64_bits_are_added_exactly() {
    // p in [2^62, 2^62 + 6], m >= p + 2^62, q >= m + 2^62 - 1, and a wire
    // from p to w, w = 2^62 + 100, whose length w - p is the objective:
    // p rises to 2^62 + 6, held by p <= 2^62 + 6 (1) and w >= 2^62 + 100
    // (4), the cheaper way of a unit from p to w, of -94, than the wire's
    // edge (6), of -1; m and q follow at their least, 2^63 + 6 and 3 *
    // 2^62 + 5, past 64 bits, where the edges' least point has p at 2^62.
    let big = 1_i64 << 62;
    let edges = [
        (0, 1, big),
        (1, 0, -(big + 6)),
        (1, 3, big),
        (3, 2, big - 1),
        (0, 4, big + 100),
        (4, 0, -(big + 100)),
        (1, 4, 1),
    ];
    let costs = [(4, 1), (1, -1)];
    assert_eq!(optimum(5, &edges, 0, &costs), Optimum::Tight(vec![1, 4]));
    let big = i128::from(big);
    assert_least(
        5,
        &edges,
        &[1, 4],
        &[
            Some(0),
            Some(big + 6),
            Some(3 * big + 5),
            Some(2 * big + 6),
            Some(big + 100),
        ],
    );
}

/// `wires` wires, each from p, held at 0, or within -10 and -4 where
/// `windowed`, to q within 4 and 10, one at least: the origin 0, each wire's
/// p at 1 + 2 i and q at 2 + 2 i, and the costs of their lengths, q - p.
fn wires(count: usize, windowed: bool) -> Costed {
    let (low, high) = if windowed { (-10, -4) } else { (0, 0) };
    let mut edges = Vec::new();
    let mut costs = Vec::new();
    for i in 0..count {
        let (p, q) = (1 + 2 * i, 2 + 2 * i);
        edges.extend([
            (0, p, low),
            (p, 0, -high),
            (0, q, 4),
            (q, 0, -10),
            (p, q, 1),
        ]);
        costs.extend([(q, 1), (p, -1)]);
    }
    (1 + 2 * count, edges, costs)
}

#[test]
fn wires_from_terminals_to_windows_take_one_phase_however_many_they_are() {
    // At the first point, the longest paths from every variable at 0, each
    // p stands at 0, the origin at 0 where p is held there, else at 4,
    // where p's window puts it past p, and each q at 4 past the origin, so
    // that the edges from each p to the origin and from the origin to each
    // q have no slack: the first search finds every q at
    // distance 0, and one blocking flow sends every wire's unit, from its
    // p by the origin to a q, all of them on paths of two edges. So one
    // phase, whatever the count, where a unit a search took one search a
    // wire, 256 for 256. Each q at the least is 4, held by the origin's
    // edge to it, and each p at its window's top, 0 or -4.
    for windowed in [false, true] {
        for count in [1, 16, 256] {
            let (variables, edges, costs) = wires(count, windowed);
            let (found, phases) = solved(variables, &edges, 0, &costs);
            assert_eq!(phases, 1, "{count} {windowed}");
            let Optimum::Tight(tight) = found else {
                panic!("a least");
            };
            let p = if windowed { -4 } else { 0 };
            let mut expected = vec![Some(0)];
            for _ in 0..count {
                expected.extend([Some(p), Some(4)]);
            }
            assert_eq!(least_holding(variables, &edges, &tight, 0), expected);
        }
    }
}

/// A system with an objective: how many variables, the edges, each
/// `(before, after, distance)`, and the costs, each `(variable, cost)`.
type Costed = (usize, Vec<(usize, usize, i64)>, Vec<(usize, i64)>);

/// System `case` of the random ones with an objective: 2 to 5 variables
/// beside the origin, 0, each within [-3, 3] of it, and as many edges
/// again to four times as many, each between two of them by a distance
/// from -3 to 2, and a cost of each from -6 to 6, so that some systems
/// hold and some don't, the least is at one point or several, and a step
/// of the flow may send less than its source has, as an edge that it
/// takes backward carries less.
fn costed(case: u64) -> Costed {
    let mut numbers = Numbers(case * 7_919 + 3);
    let variables = 3 + (numbers.next() % 4) as usize;
    let mut edges = Vec::new();
    for v in 1..variables {
        edges.push((0, v, -3));
        edges.push((v, 0, -3));
    }
    let count = variables + (numbers.next() % (3 * variables as u64)) as usize;
    for _ in 0..count {
        let before = (numbers.next() % variables as u64) as usize;
        let after = (numbers.next() % variables as u64) as usize;
        edges.push((before, after, (numbers.next() % 6) as i64 - 3));
    }
    let costs = (0..variables)
        .map(|v| (v, (numbers.next() % 13) as i64 - 6))
        .collect();
    (variables, edges, costs)
}

/// Every point of `variables` from -3 to 3, the origin at 0, that holds
/// `edges`.
fn feasible(variables: usize, edges: &[(usize, usize, i64)]) -> Vec<Vec<i64>> {
    let mut points = Vec::new();
    let mut point = vec![-3_i64; variables];
    point[0] = 0;
    loop {
        if edges.iter().all(|&(b, a, d)| point[a] - point[b] >= d) {
            points.push(point.clone());
        }
        let mut v = 1;
        while v < variables && point[v] == 3 {
            point[v] = -3;
            v += 1;
        }
        if v == variables {
            return points;
        }
        point[v] += 1;
    }
}

#[test]
fn the_tight_edges_hold_the_points_at_the_least_that_every_point_enumerates() {
    // Each system's points, each variable in [-3, 3] as its edges to the
    // origin hold it, enumerated: the least of the costs among them, and
    // the points at it. Every point at it holds each tight edge tight, and
    // the points that hold them tight are those at it; their least is a
    // point at the least, each variable as low as it can be, which
    // minimizing each in turn, in the order of the variables or reversed,
    // reaches too.
    let (mut held, mut several) = (0, 0);
    for case in 0..4_000 {
        let (variables, edges, costs) = costed(case);
        if positive_cycle(variables, &edges, 0).is_some() {
            continue;
        }
        held += 1;
        let points = feasible(variables, &edges);
        let cost = |p: &[i64]| -> i64 {
            costs
                .iter()
                .filter(|&&(v, _)| v != 0)
                .map(|&(v, k)| k * p[v])
                .sum()
        };
        let least = points.iter().map(|p| cost(p)).min().expect("a point");
        let at: Vec<&Vec<i64>> = points.iter().filter(|p| cost(p) == least).collect();
        several += usize::from(at.len() > 1);
        let Optimum::Tight(tight) = optimum(variables, &edges, 0, &costs) else {
            panic!("case {case}: a least, as the box bounds every variable");
        };
        let holds = |p: &[i64]| {
            tight
                .iter()
                .all(|&k| p[edges[k].1] - p[edges[k].0] == edges[k].2)
        };
        for p in &points {
            assert_eq!(holds(p), cost(p) == least, "case {case}: {p:?}");
        }
        let lowest: Vec<Option<i128>> = (0..variables)
            .map(|v| at.iter().map(|p| i128::from(p[v])).min())
            .collect();
        assert_eq!(
            closure_least(variables, &edges, &tight, 0),
            lowest,
            "case {case}"
        );
        assert_eq!(
            least_holding(variables, &edges, &tight, 0),
            lowest,
            "case {case}"
        );
        for order in [
            (1..variables).collect::<Vec<_>>(),
            (1..variables).rev().collect(),
        ] {
            let mut left = at.clone();
            for v in order {
                let low = left.iter().map(|p| p[v]).min().expect("a point");
                left.retain(|p| p[v] == low);
            }
            let first: Vec<Option<i128>> = left[0].iter().map(|&x| Some(i128::from(x))).collect();
            assert_eq!(first, lowest, "case {case}");
        }
    }
    // Systems that hold, many of them with several points at the least.
    assert!(held > 850 && several > 150, "{held} {several}");
}

#[test]
fn potential_repair_charges_incremental_work_budget() {
    // `$zero -> v0` feeding a 4,000-edge zero-weight chain plus a disconnected
    // warmed component `a -> b`: when built with precomputed witness potentials
    // (as `Constraints::distance` builds `Tied`), strengthening `$zero -> v0`
    // triggers potential repair along the chain, which must charge against
    // `Tied`'s incremental work budget rather than scanning 4,000 edges per
    // grow indefinitely.
    let chain_len = 4_000;
    let mut names: Vec<String> = Vec::with_capacity(chain_len + 4);
    names.push("$zero".into());
    for i in 0..=chain_len {
        names.push(format!("v{i}"));
    }
    names.push("a".into());
    names.push("b".into());
    let name_refs: Vec<&String> = names.iter().collect();
    let mut indexed: Vec<(usize, usize, i64)> = Vec::with_capacity(chain_len + 2);
    indexed.push((0, 1, 1));
    for i in 0..chain_len {
        indexed.push((1 + i, 2 + i, 0));
    }
    let a_idx = chain_len + 2;
    let b_idx = chain_len + 3;
    indexed.push((a_idx, b_idx, 1));
    let potentials = check_or_potentials(names.len(), &indexed, 0).expect("feasible");
    let mut tied = Tied::from_indexed(&name_refs, &indexed, &potentials);
    assert_eq!(tied.distance("a", "b", false), Some(1));
    assert!(tied.classes.pot_valid.iter().all(|&v| v));

    let mut exhausted_at = None;
    for step in 2..=chain_len as i64 + 1 {
        if !tied.grow("$zero", "v0", step) {
            exhausted_at = Some(step);
            break;
        }
    }
    let step = exhausted_at.expect("potential repair must exhaust incremental budget");
    assert!(
        step < 200,
        "expected budget exhaustion well before 4,000 strengthens, got step {step}"
    );
    assert!(tied.classes.pot_valid.iter().all(|&v| !v));
    assert_eq!(tied.classes.kept(), 0);
    // Retained edges still produce exact distances via direction-limited cold
    // search after potentials are invalidated.
    let tail = format!("v{chain_len}");
    assert_eq!(
        tied.distance("$zero", tail.as_str(), false),
        Some(i128::from(step))
    );
    assert_eq!(tied.distance("a", "b", false), Some(1));

    // Conversely, when constructed cold without witness potentials and only
    // `a -> b` is queried, the disconnected chain stays uninitialized so
    // strengthening `$zero -> v0` inspects zero edges.
    let edges: Vec<(String, String, i64)> = indexed
        .iter()
        .map(|&(u, v, d)| (names[u].clone(), names[v].clone(), d))
        .collect();
    let mut cold = Tied::new(&edges);
    assert_eq!(cold.distance("a", "b", false), Some(1));
    let visits_before = cold.classes.edge_visits;
    for step in 2..=200 {
        assert!(cold.grow("$zero", "v0", step));
    }
    assert_eq!(cold.classes.edge_visits, visits_before);
    assert_eq!(cold.distance("$zero", tail.as_str(), false), Some(200));
}

#[test]
fn path_map_promotes_narrow_to_wide_on_wide_values_and_growth() {
    // Start with both edges at 2^62 - 1 so `a -> c = 2^63 - 2 <= i64::MAX`
    // fits in `PathMap::Narrow` for both forward and reverse caches. Then
    // strengthen `a -> b` to 2^62 + 1 so `a -> c = 2^63 > i64::MAX`, promoting
    // both warmed `Narrow` maps to `Wide` inside `lengthen_dijkstra`.
    let half_below = (1_i64 << 62) - 1;
    let half_above = (1_i64 << 62) + 1;
    let initial: Vec<(String, String, i64)> = vec![
        ("a".into(), "b".into(), half_below),
        ("b".into(), "c".into(), half_below),
        ("d".into(), "e".into(), i64::MIN),
    ];
    let mut tied = Tied::new(&initial);
    let initial_ac = 2 * i128::from(half_below);
    assert_eq!(tied.distance("a", "c", false), Some(initial_ac));
    assert_eq!(tied.distance("a", "c", true), Some(initial_ac));
    let NodeRef::Core(a_id) = tied.at["a"].0 else {
        panic!("expected `a` to be a core class");
    };
    let NodeRef::Core(c_id) = tied.at["c"].0 else {
        panic!("expected `c` to be a core class");
    };
    assert!(matches!(
        tied.classes.from.get(a_id),
        Some(PathMap::Narrow { .. })
    ));
    assert!(matches!(
        tied.classes.to.get(c_id),
        Some(PathMap::Narrow { .. })
    ));

    // Strengthen a -> b so a -> c becomes 2^63 (> i64::MAX).
    assert!(tied.grow("a", "b", half_above));
    assert!(matches!(
        tied.classes.from.get(a_id),
        Some(PathMap::Wide { .. })
    ));
    assert!(matches!(
        tied.classes.to.get(c_id),
        Some(PathMap::Wide { .. })
    ));
    let wide_ac = i128::from(half_above) + i128::from(half_below);
    assert_eq!(wide_ac, 1_i128 << 63);
    assert_eq!(tied.distance("a", "c", false), Some(wide_ac));
    assert_eq!(tied.distance("a", "c", true), Some(wide_ac));

    // Also exercise negative overflow past i64::MIN in fresh `from_dijkstra`.
    assert!(tied.grow("e", "f", i64::MIN));
    let two_min = 2 * i128::from(i64::MIN);
    assert_eq!(tied.distance("d", "f", false), Some(two_min));
    assert_eq!(tied.distance("d", "f", true), Some(two_min));
    let NodeRef::Core(d_id) = tied.at["d"].0 else {
        panic!("expected `d` to be a core class");
    };
    let NodeRef::Core(f_id) = tied.at["f"].0 else {
        panic!("expected `f` to be a core class");
    };
    assert!(matches!(
        tied.classes.from.get(d_id),
        Some(PathMap::Wide { .. })
    ));
    assert!(matches!(
        tied.classes.to.get(f_id),
        Some(PathMap::Wide { .. })
    ));
}

#[test]
fn tied_from_indexed_and_incremental_grow_match_longest() {
    let names_static = ["a", "b", "c", "d", "e", "f"];
    let names_owned: Vec<String> = names_static.into_iter().map(String::from).collect();
    let names: Vec<&String> = names_owned.iter().collect();
    // Tie a == b (+5), connect b -> c (10), c -> d (-3), d -> e (4), e -> c (-1)
    // (a zero-weight 3-cycle c -> d -> e -> c: -3 + 4 - 1 = 0).
    let indexed_edges = [
        (0, 1, 5_i64),
        (1, 0, -5),
        (1, 2, 10),
        (2, 3, -3),
        (3, 4, 4),
        (4, 2, -1),
        (0, 5, 2),
    ];
    let potentials = check_or_potentials(names.len(), &indexed_edges, 0).expect("feasible");
    let mut tied = Tied::from_indexed(&names, &indexed_edges, &potentials);
    let mut all: Vec<(&'static str, &'static str, i64)> = indexed_edges
        .iter()
        .map(|&(u, v, d)| (names_static[u], names_static[v], d))
        .collect();
    // Warm caches, then incrementally add edges that update potentials and grow
    // both `from` and `to` paths, plus a brand-new variable "g".
    assert_eq!(tied.distance("a", "e", false), Some(16));
    assert_eq!(tied.distance("a", "e", true), Some(16));
    for (u, v, d) in [("f", "c", 20_i64), ("e", "g", 7), ("a", "g", 1)] {
        assert!(tied.grow(u, v, d));
        all.push((u, v, d));
    }
    let out = adjacency(&all);
    let vars = ["a", "b", "c", "d", "e", "f", "g", "absent"];
    for before in vars {
        let paths = longest(&before, &out);
        for after in vars {
            for anchor in [false, true] {
                assert_eq!(
                    tied.distance(before, after, anchor),
                    paths.get(&after).copied(),
                    "{before} -> {after}, anchor {anchor}"
                );
            }
        }
    }
}

/// Independent textbook Bellman-Ford reference with no period shortcut.
fn bellman_ford_reference(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
) -> Option<Cycle> {
    let mut values = vec![0_i128; variables];
    let mut parents = vec![None; variables];
    let mut last = zero;
    for _ in 0..variables {
        let mut changed = false;
        for (k, &(before, after, distance)) in edges.iter().enumerate() {
            let margin = values[before] + i128::from(distance) - values[after];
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

/// Independent eager-margins reference matching the pre-replay period check.
fn checked_eager_reference(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
) -> (Option<Cycle>, Run) {
    let mut run = Run::default();
    let passes = variables;
    let mut values = vec![0_i128; passes];
    let mut parents = vec![None; passes];
    let mut last = zero;
    let mut history: Vec<(Vec<i128>, Vec<usize>, Vec<i128>)> = Vec::new();
    let mut settled: Option<usize> = None;
    let mut waiting: Ordered<usize, i128> = Ordered::new();
    for p in 0..passes {
        run.passes += 1;
        let start = values.clone();
        let mut relaxed = Vec::new();
        let mut margins = Vec::with_capacity(edges.len());
        for (k, &(before, after, distance)) in edges.iter().enumerate() {
            let margin = values[before] + i128::from(distance) - values[after];
            margins.push(margin);
            if margin > 0 {
                values[after] += margin;
                parents[after] = Some(k);
                last = after;
                relaxed.push(k);
            }
        }
        if relaxed.is_empty() {
            return (None, run);
        }
        if settled == Some(p) {
            break;
        }
        history.push((start, relaxed, margins));
        if history.len() > 3 * PERIOD {
            history.drain(..history.len() - 3 * PERIOD);
        }
        if settled.is_none() {
            let mut found = 0;
            for period in 1..=PERIOD {
                if history.len() < 3 * period {
                    break;
                }
                if waiting
                    .iter()
                    .any(|(&k, &until)| period % k == 0 && (p as i128) < until)
                {
                    continue;
                }
                let h = &history[history.len() - 3 * period..];
                if (0..period).any(|i| h[i].1 != h[i + period].1 || h[i].1 != h[i + 2 * period].1) {
                    continue;
                }
                if (0..period).any(|i| {
                    h[i].0
                        .iter()
                        .zip(&h[i + period].0)
                        .zip(&h[i + 2 * period].0)
                        .any(|((a, b), c)| c - b != b - a)
                }) {
                    continue;
                }
                let mut changes = false;
                let mut first = passes as i128;
                for i in 0..period {
                    let q = p + 1 + i - period;
                    let left = ((passes - 1 - q) / period) as i128;
                    let (now, then) = (&h[i + 2 * period].2, &h[i + period].2);
                    for (&m, &n) in now.iter().zip(then) {
                        if (m > 0) != (m + left * (m - n) > 0) {
                            changes = true;
                            let grows = m - n;
                            let after = if m > 0 {
                                -floor_div_wide(m, grows)
                            } else {
                                floor_div_wide(-m, grows) + 1
                            };
                            first = first.min(q as i128 + after * period as i128);
                        }
                    }
                }
                if !changes {
                    found = period;
                    break;
                }
                waiting.insert(period, first);
                run.waited.push((p, period, first));
            }
            if found > 0 {
                let stop = p + (passes - 1 - p) % found;
                settled = Some(stop);
                if stop == p {
                    break;
                }
            }
        }
    }
    (Some((parents, last)), run)
}

#[test]
fn check_or_potentials_matches_bellman_ford_and_eager_margin_history_rotation() {
    let (mut ok_count, mut err_count) = (0, 0);
    for case in 0..300 {
        let (variables, edges) = system(case);
        let bf = bellman_ford_reference(variables, &edges, 0);
        let (eager, eager_run) = checked_eager_reference(variables, &edges, 0);
        let (got, got_run) = checked_potentials(variables, &edges, 0);
        assert_eq!(got_run, eager_run, "case {case} run mismatch");
        match (bf, eager, got) {
            (Some(bf_cycle), Some(eager_cycle), Err(got_cycle)) => {
                err_count += 1;
                assert_eq!(got_cycle, bf_cycle, "case {case} vs bellman-ford");
                assert_eq!(got_cycle, eager_cycle, "case {case} vs eager");
            }
            (None, None, Ok(pot)) => {
                ok_count += 1;
                assert_eq!(pot.len(), variables, "case {case}");
                for &(u, v, d) in &edges {
                    assert!(
                        pot[v] - pot[u] >= i128::from(d),
                        "case {case}: edge ({u}->{v}, {d}) violated by pot"
                    );
                }
            }
            (bf, eager, got) => {
                panic!("case {case}: mismatch bf={bf:?}, eager={eager:?}, got={got:?}")
            }
        }
    }
    assert!(ok_count > 50 && err_count > 50, "{ok_count} {err_count}");

    // Fixture whose transient chain keeps relaxed edges changing past the
    // 96-entry (`3 * PERIOD`) history buffer so the VecDeque rotates and reuses
    // popped buffers before period 1 matches, waits on a delayed cross-edge,
    // and then settles early.
    let variables = 260;
    let mut edges: Vec<(usize, usize, i64)> = vec![(0, 1, 1), (1, 0, 1)];
    for i in (2..106).rev() {
        edges.push((i, i + 1, 1));
    }
    edges.push((0, 107, -260));
    let bf = bellman_ford_reference(variables, &edges, 0);
    let (eager, eager_run) = checked_eager_reference(variables, &edges, 0);
    let (got, got_run) = checked_potentials(variables, &edges, 0);
    assert!(
        got_run.passes > 3 * PERIOD,
        "expected history rotation past {}, got {} passes",
        3 * PERIOD,
        got_run.passes
    );
    assert!(
        !got_run.waited.is_empty(),
        "expected a waiting period after history rotation"
    );
    assert!(
        got_run.passes < variables,
        "expected early period stop before {variables}, got {}",
        got_run.passes
    );
    assert_eq!(got_run, eager_run);
    let got_cycle = got.expect_err("positive 2-cycle must fail");
    assert_eq!(Some(got_cycle.clone()), bf);
    assert_eq!(Some(got_cycle), eager);
}

#[test]
fn cold_growing_query_is_component_local_and_linear_on_reverse_chain() {
    // 4,096-vertex reverse-indexed chain (`v_i -> v_{i-1}` of weight 1) with
    // zero-weight leaf edges (`v_i -> leaf_i`) plus a disconnected 1-edge
    // query `q0 -> q1`. Plain global SPFA visits 16,777,217 edges on the first
    // query; component-local Tarjan SCC + topological relaxation touches only
    // `q0 -> q1` for the disconnected query and is O(E) even on the chain.
    let n = 4_096;
    let mut edges: Vec<(String, String, i64)> = Vec::with_capacity(2 * n);
    for i in 0..n {
        edges.push((format!("v{i}"), format!("leaf{i}"), 0));
    }
    for i in 1..n {
        edges.push((format!("v{i}"), format!("v{}", i - 1), 1));
    }
    edges.push(("q0".into(), "q1".into(), 7));

    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.inner.edge_visits, 0);

    // Querying the disconnected 1-edge component must NOT touch the chain.
    assert_eq!(growing.distance("q0", "q1", false), Some(7));
    assert!(
        growing.inner.edge_visits <= 16,
        "disconnected 1-edge query visited {} edges",
        growing.inner.edge_visits
    );
    assert!(!growing.inner.pot_valid[growing.index["v0"]]);

    // Querying the reverse-indexed 4,096-vertex chain itself stays strictly
    // linear O(E) (Tarjan SCC + topological relaxation), not quadratic.
    let visits_before_chain = growing.inner.edge_visits;
    let start = format!("v{}", n - 1);
    assert_eq!(
        growing.distance(start.as_str(), "v0", false),
        Some((n - 1) as i128)
    );
    let chain_visits = growing.inner.edge_visits - visits_before_chain;
    assert!(
        chain_visits <= 6 * edges.len(),
        "reverse chain query visited {chain_visits} > 6 * {} edges",
        edges.len()
    );
    assert_eq!(
        growing.distance(start.as_str(), "leaf0", false),
        Some((n - 1) as i128)
    );
}

#[test]
fn warm_growing_batch_tail_first_chain_is_linear_and_bounded() {
    let chain_len = 4_000;
    let tail_first: Vec<(String, String, i64)> = (0..chain_len)
        .rev()
        .map(|i| (format!("c{i}"), format!("c{}", i + 1), 1))
        .collect();

    // Case 1: disconnected brand-new tail-first chain added to a warmed
    // `Growing` does zero potential or path-lengthening work.
    let init = [("a".to_string(), "b".to_string(), 5_i64)];
    let mut growing = Growing::new(init.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance("a", "b", false), Some(5));
    let before = growing.inner.edge_visits;
    growing.grow(tail_first.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(
        growing.inner.edge_visits, before,
        "new disconnected chain should do zero repair work"
    );
    assert_eq!(growing.distance("a", "b", false), Some(5));
    let tail = format!("c{chain_len}");
    assert_eq!(
        growing.distance("c0", tail.as_str(), false),
        Some(chain_len as i128)
    );

    // Case 2: disconnected pre-validated nodes (as from `from_indexed` witness
    // potentials) receiving a 4,000-edge tail-first positive chain in one batch
    // while `a -> b` is cached must stay linear (not O(chain_len^2) = 8M).
    let mut names: Vec<String> = vec!["a".into(), "b".into()];
    for i in 0..=chain_len {
        names.push(format!("c{i}"));
    }
    let name_refs: Vec<&String> = names.iter().collect();
    let mut seed_edges: Vec<(usize, usize, i64)> = vec![(0, 1, 5)];
    for i in 0..chain_len {
        // Give c0..c4000 initial zero-weight edges so all nodes are present
        // and pre-validated with pot == 0 before the tail-first batch arrives.
        seed_edges.push((2 + i, 3 + i, 0));
    }
    let mut pots = vec![0_i128; names.len()];
    pots[1] = 5;
    let mut prevalid = Growing::from_indexed(&name_refs, &seed_edges, &pots);
    assert_eq!(prevalid.distance("a", "b", false), Some(5));
    prevalid.inner.edge_visits = 0;
    prevalid.grow(tail_first.iter().map(|(b, a, d)| (b, a, *d)));
    assert!(
        prevalid.inner.edge_visits < 20_000,
        "uncached pre-validated tail-first batch visited {} edges",
        prevalid.inner.edge_visits
    );
    // `a -> b` cache stays valid; `c0 -> c4000` computes exact length on query.
    assert!(prevalid.inner.from.get(prevalid.index["a"]).is_some());
    assert_eq!(prevalid.distance("a", "b", false), Some(5));
    assert_eq!(
        prevalid.distance("c0", tail.as_str(), false),
        Some(chain_len as i128)
    );

    // Case 3: cached component receiving a 4,000-edge tail-first positive
    // chain in one batch repairs the component once in linear time.
    let mut connected = Growing::from_indexed(&name_refs, &seed_edges, &pots);
    assert_eq!(connected.distance("c0", tail.as_str(), false), Some(0));
    connected.inner.edge_visits = 0;
    connected.grow(tail_first.iter().map(|(b, a, d)| (b, a, *d)));
    assert!(
        connected.inner.edge_visits < 40_000,
        "cached tail-first batch visited {} edges",
        connected.inner.edge_visits
    );
    assert_eq!(
        connected.distance("c0", tail.as_str(), false),
        Some(chain_len as i128)
    );

    // Case 4: repeated single-edge strengthens on `Growing` are bounded by
    // `Growing`'s incremental work budget (not `usize::MAX`).
    let mut repeated_names: Vec<String> = vec!["$zero".into()];
    for i in 0..=chain_len {
        repeated_names.push(format!("v{i}"));
    }
    let repeated_refs: Vec<&String> = repeated_names.iter().collect();
    let mut repeated_edges: Vec<(usize, usize, i64)> = Vec::with_capacity(chain_len + 1);
    repeated_edges.push((0, 1, 1));
    for i in 0..chain_len {
        repeated_edges.push((1 + i, 2 + i, 0));
    }
    let repeated_pots = check_or_potentials(repeated_names.len(), &repeated_edges, 0).unwrap();
    let mut bounded = Growing::from_indexed(&repeated_refs, &repeated_edges, &repeated_pots);
    let v_tail = format!("v{chain_len}");
    assert_eq!(bounded.distance("$zero", v_tail.as_str(), false), Some(1));
    bounded.inner.edge_visits = 0;
    let z = "$zero".to_string();
    let v0 = "v0".to_string();
    for step in 2..=chain_len as i64 + 1 {
        bounded.grow([(&z, &v0, step)]);
    }
    assert!(
        bounded.inner.edge_visits < 500_000,
        "repeated single-edge strengthens visited {} edges (expected bounded)",
        bounded.inner.edge_visits
    );
    assert_eq!(
        bounded.distance("$zero", v_tail.as_str(), false),
        Some(chain_len as i128 + 1)
    );
}

#[test]
fn path_map_randomized_hash_avoids_deterministic_probe_clusters() {
    // Collect 512 keys in `0..525_312` that all mapped to home slot 0 at
    // capacity 1,024 under the old fixed multiplier `0x9E37_79B9_7F4A_7C15`
    // (which caused >= 512 * 513 / 2 = 131,328 probes).
    let cap = 1_024_usize;
    let shift = 64 - cap.trailing_zeros();
    let colliding: Vec<usize> = (0..525_312_usize)
        .filter(|&k| ((k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) == 0)
        .take(512)
        .collect();
    assert_eq!(colliding.len(), 512);

    let mut map = PathMap::new_narrow(cap, PathHash::random());
    for (i, &k) in colliding.iter().enumerate() {
        map.insert(k, i as i128 * 3 - 7);
    }
    assert_eq!(map.len(), 512);
    for (i, &k) in colliding.iter().enumerate() {
        assert_eq!(map.get(k), Some(i as i128 * 3 - 7));
    }
    let probes = map.total_probe_count();
    assert!(
        probes < 20_000,
        "randomized PathMap probe count {probes} suggests deterministic clustering"
    );
}

#[test]
fn cyclic_batch_growth_and_followup_query_stay_linear_and_keep_witness() {
    // 4,096-vertex strongly connected cyclic chain: forward edges `v_i ->
    // v_{i+1}` of weight `-2`, backward edges `v_{i+1} -> v_i` initially `0`
    // and strengthened to `1` in one batch, plus a negative back edge
    // `v4095 -> v0` of weight `-8192`.
    let n = 4_096_usize;
    let names: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
    let name_refs: Vec<&String> = names.iter().collect();
    let mut initial_edges: Vec<(usize, usize, i64)> = Vec::with_capacity(2 * n);
    for i in 0..n - 1 {
        initial_edges.push((i, i + 1, -2));
        initial_edges.push((i + 1, i, 0));
    }
    initial_edges.push((n - 1, 0, -8_192));
    let init_pots = check_or_potentials(n, &initial_edges, 0).expect("initial feasible");

    let strengthen_batch: Vec<(String, String, i64)> = (0..n - 1)
        .rev()
        .map(|i| (names[i + 1].clone(), names[i].clone(), 1))
        .collect();
    let last = names[n - 1].as_str();

    // Part A: standalone `Growing::grow` without a caller-supplied witness
    // repairs the single 4,096-vertex SCC in linear time (via non-negative
    // subgraph topological sweep), keeps `from[v0]` cached, and answers the
    // follow-up query with zero edge visits.
    let mut standalone = Growing::from_indexed(&name_refs, &initial_edges, &init_pots);
    assert_eq!(
        standalone.distance("v0", last, false),
        Some(-2 * (n as i128 - 1))
    );
    standalone.inner.edge_visits = 0;
    standalone.grow(strengthen_batch.iter().map(|(b, a, d)| (b, a, *d)));
    let grow_visits = standalone.inner.edge_visits;
    assert!(
        grow_visits < 100_000,
        "cyclic batch growth visited {grow_visits} edges"
    );
    assert!(
        standalone.inner.from.get(standalone.index["v0"]).is_some(),
        "batch growth must keep cached path when repair stays within budget"
    );
    assert_eq!(
        standalone.distance("v0", last, false),
        Some(-2 * (n as i128 - 1))
    );
    assert_eq!(
        standalone.inner.edge_visits, grow_visits,
        "follow-up query should hit retained cache with zero edge visits"
    );
    assert_eq!(standalone.distance(last, "v0", false), Some(n as i128 - 1));

    // Part B: `Growing::grow_indexed` reusing the fresh feasibility witness
    // (as `keep_off::Rounds::grow` does) validates retained + pending edges in
    // one linear scan while performing zero relaxation scans during growth and
    // zero edge visits on the cached follow-up query.
    let mut updated_edges: Vec<(usize, usize, i64)> = Vec::with_capacity(2 * n);
    for i in (0..n - 1).rev() {
        updated_edges.push((i + 1, i, 1));
    }
    for i in 0..n - 1 {
        updated_edges.push((i, i + 1, -2));
    }
    updated_edges.push((n - 1, 0, -8_192));
    let updated_pots = check_or_potentials(n, &updated_edges, 0).expect("updated feasible");
    let mut witnessed = Growing::from_indexed(&name_refs, &initial_edges, &init_pots);
    assert_eq!(
        witnessed.distance("v0", last, false),
        Some(-2 * (n as i128 - 1))
    );
    witnessed.inner.edge_visits = 0;
    witnessed.inner.witness_checks = 0;
    witnessed.grow_indexed(&name_refs, &updated_edges, &updated_pots);
    assert_eq!(
        witnessed.inner.witness_checks,
        initial_edges.len() + (n - 1),
        "witness validation should scan retained + pending edges linearly"
    );
    assert_eq!(
        witnessed.inner.edge_visits, 0,
        "witnessed batch growth should run zero relaxation scans when cached paths do not lengthen"
    );
    assert_eq!(
        witnessed.distance("v0", last, false),
        Some(-2 * (n as i128 - 1))
    );
    assert_eq!(
        witnessed.inner.edge_visits, 0,
        "follow-up query should hit cached path with zero edge visits"
    );
    assert_eq!(witnessed.distance(last, "v0", false), Some(n as i128 - 1));

    // Part C: negative-edge chain fed by positive edges inside a single SCC
    // settles in O(E log V) via descending-potential relaxation rather than O(V^2).
    let m = 1_024_usize;
    let mut neg_scc: Vec<(String, String, i64)> = Vec::with_capacity(2 * m + 1);
    for i in (0..m).rev() {
        neg_scc.push(("s".into(), format!("n{i}"), 10_000 - 2 * i as i64));
    }
    for i in 0..m - 1 {
        neg_scc.push((format!("n{i}"), format!("n{}", i + 1), -1));
    }
    neg_scc.push((format!("n{}", m - 1), "s".into(), -20_000));
    let mut neg_growing = Growing::new(neg_scc.iter().map(|(b, a, d)| (b, a, *d)));
    let n_last = format!("n{}", m - 1);
    assert_eq!(
        neg_growing.distance("s", n_last.as_str(), false),
        Some(10_000 - (m as i128 - 1))
    );
    assert!(
        neg_growing.inner.edge_visits < 40_000,
        "negative-chain SCC visited {} edges",
        neg_growing.inner.edge_visits
    );
}

#[test]
fn mixed_sign_diamond_scc_converges_without_false_cycle_panic() {
    // Feasible 39-vertex, 51-edge SCC built from 12 successive mixed-sign
    // diamonds (classic Dijkstra/priority-queue exponential re-opening
    // counterexample): descending-potential heap exceeds O(k) pops and must
    // fall back to FIFO SPFA rather than panicking as a positive cycle.
    let diamonds = 12_usize;
    let mut edges: Vec<(String, String, i64)> = Vec::new();
    edges.push(("seed".into(), "d0".into(), 1_000_000));
    for i in 0..diamonds {
        let u = format!("d{i}");
        let mid = format!("m{i}");
        let next = format!("d{}", i + 1);
        let shift = 1_i64 << (diamonds - 1 - i);
        // Upper branch: direct edge of weight `shift` (positive).
        // Lower branch: `u -> mid` of weight `-1`, then `mid -> next` of weight
        // `2 * shift + 1`, so lower path beats upper path by `shift` after `u`
        // settles, re-opening `next` exponentially in a naive priority queue.
        edges.push((u.clone(), next.clone(), shift));
        edges.push((u.clone(), mid.clone(), -1));
        edges.push((mid, next, 2 * shift + 1));
    }
    let sink = format!("d{diamonds}");
    // Close the whole diamond chain into one feasible SCC.
    edges.push((sink.clone(), "seed".into(), -2_000_000));

    let mut out: Adjacency<String> = Ordered::new();
    for (u, v, d) in &edges {
        out.setdefault(u.clone(), Ordered::new)
            .insert(v.clone(), i128::from(*d));
    }
    let seed = "seed".to_string();
    let expected = longest(&seed, &out);
    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(
        growing.distance("seed", sink.as_str(), false),
        expected.get(&sink).copied()
    );
    assert!(
        growing.inner.scc_heap_fallbacks > 0,
        "diamond fixture should exercise the SCC heap -> FIFO SPFA fallback"
    );
    assert_eq!(
        growing.distance("seed", sink.as_str(), true),
        expected.get(&sink).copied()
    );
    // Verify every vertex in the SCC matches exact `longest`.
    for i in 0..=diamonds {
        let v = format!("d{i}");
        assert_eq!(
            growing.distance("seed", v.as_str(), false),
            expected.get(&v).copied(),
            "mismatch at {v}"
        );
    }
}

#[test]
#[should_panic(expected = "no cycle of differences that adds up to more than nothing")]
fn mixed_sign_positive_cycle_in_scc_still_panics_after_fallback() {
    // Mixed-sign positive cycle (`a -> b (+5)`, `b -> c (-2)`, `c -> a (-2)`,
    // net +1) has no positive cycle in the non-negative subgraph alone, so the
    // FIFO SPFA fallback must still detect and panic on the real positive cycle.
    let edges = [
        ("a".to_string(), "b".to_string(), 5_i64),
        ("b".to_string(), "c".to_string(), -2),
        ("c".to_string(), "a".to_string(), -2),
    ];
    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    let _ = growing.distance("a", "c", false);
}

#[test]
fn grow_indexed_falls_back_when_witness_violates_retained_edge() {
    // Retained edge `x -> b (+10)`, while the new system only checks
    // `a -> b (+5)` and `a -> x (-1)` whose witness is `a = 0, b = 5, x = 0`.
    // Installing that witness blindly would violate `x -> b (+10)` and report
    // `a -> b == 5` instead of `9`; `grow_indexed` must validate retained edges
    // and fall back cleanly.
    let initial = [("x".to_string(), "b".to_string(), 10_i64)];
    let mut growing = Growing::new(initial.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance("x", "b", false), Some(10));

    let names = ["a".to_string(), "b".to_string(), "x".to_string()];
    let name_refs: Vec<&String> = names.iter().collect();
    let new_edges = [(0, 1, 5_i64), (0, 2, -1)];
    let witness = check_or_potentials(names.len(), &new_edges, 0).expect("new edges feasible");
    assert_eq!(witness, vec![0, 5, 0]);

    growing.grow_indexed(&name_refs, &new_edges, &witness);
    assert_eq!(growing.distance("a", "b", false), Some(9));
    assert_eq!(growing.distance("a", "b", true), Some(9));
    assert_eq!(growing.distance("x", "b", false), Some(10));
}

#[test]
fn cold_queries_ignore_large_upstream_graph_in_same_weak_component() {
    // Dense 512-vertex zero-weight DAG (~130k edges) feeding into `a`, with
    // `a -> b (+7)` as the only edge reachable forward from `a`. Cold queries
    // (`Tied::distance_once` and `Growing::distance`) must only traverse edges
    // reachable in the query direction, never walking the upstream DAG.
    let n = 512_usize;
    let nodes: Vec<String> = (0..n).map(|i| format!("u{i}")).collect();
    let mut edges: Vec<(String, String, i64)> = Vec::with_capacity(n * (n - 1) / 2 + n + 1);
    for i in 0..n {
        for j in (i + 1)..n {
            edges.push((nodes[i].clone(), nodes[j].clone(), 0));
        }
        edges.push((nodes[i].clone(), "a".into(), 0));
    }
    edges.push(("a".into(), "b".into(), 7));

    // Cold budgeted `Tied::distance_once` must succeed within O(1) visits
    // rather than exhausting its work budget on the ~131k upstream edges.
    let mut tied = Tied::new(&edges);
    let before_work = tied.work;
    assert_eq!(tied.distance_once("a", "b", false), DistanceOnce::Found(7));
    assert!(
        tied.classes.edge_visits <= 8,
        "forward cold distance_once visited {} upstream edges",
        tied.classes.edge_visits
    );
    assert!(
        before_work - tied.work <= 8,
        "forward cold distance_once spent {} work",
        before_work - tied.work
    );

    // Cold `Growing::distance` must also stay strictly forward-reachable and
    // still update its cached path accurately when later edges grow it.
    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance("a", "b", false), Some(7));
    assert!(
        growing.inner.edge_visits <= 8,
        "forward cold Growing::distance visited {} upstream edges",
        growing.inner.edge_visits
    );
    let b = "b".to_string();
    let c = "c".to_string();
    growing.grow([(&b, &c, 3_i64)]);
    assert_eq!(growing.distance("a", "c", false), Some(10));

    // Symmetric check for reverse (anchor) queries: a dense downstream DAG
    // leaving `b` must not be traversed by `distance(a, b, true)`.
    let mut rev_edges: Vec<(String, String, i64)> = Vec::with_capacity(n * (n - 1) / 2 + n + 1);
    rev_edges.push(("a".into(), "b".into(), 7));
    for i in 0..n {
        rev_edges.push(("b".into(), nodes[i].clone(), 0));
        for j in (i + 1)..n {
            rev_edges.push((nodes[i].clone(), nodes[j].clone(), 0));
        }
    }
    let mut rev_tied = Tied::new(&rev_edges);
    assert_eq!(
        rev_tied.distance_once("a", "b", true),
        DistanceOnce::Found(7)
    );
    assert!(
        rev_tied.classes.edge_visits <= 8,
        "reverse cold distance_once visited {} downstream edges",
        rev_tied.classes.edge_visits
    );
    let mut rev_growing = Growing::new(rev_edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(rev_growing.distance("a", "b", true), Some(7));
    assert!(
        rev_growing.inner.edge_visits <= 8,
        "reverse cold Growing::distance visited {} downstream edges",
        rev_growing.inner.edge_visits
    );
}

#[test]
fn cold_distance_once_completes_dense_zero_dag_within_default_budget() {
    // 300-vertex complete zero-weight DAG (44,850 edges; default Tied budget is
    // 64 * 300 + 65,536 = 84,736). Phase 1 direction-limited FIFO SPFA settles
    // it in a single 44,850-edge pass (matching the merge base) instead of
    // paying BFS + Tarjan + Dijkstra upfront.
    let n = 300_usize;
    let nodes: Vec<String> = (0..n).map(|i| format!("v{i}")).collect();
    let expected_edges = n * (n - 1) / 2;
    let mut edges: Vec<(String, String, i64)> = Vec::with_capacity(expected_edges);
    for i in 0..n {
        for j in (i + 1)..n {
            edges.push((nodes[i].clone(), nodes[j].clone(), 0));
        }
    }
    let last = nodes[n - 1].as_str();

    let mut tied = Tied::new(&edges);
    let before_work = tied.work;
    assert_eq!(
        tied.distance_once("v0", last, false),
        DistanceOnce::Found(0)
    );
    assert_eq!(tied.classes.edge_visits, expected_edges);
    assert_eq!(before_work - tied.work, expected_edges);

    let mut rev_tied = Tied::new(&edges);
    let rev_before = rev_tied.work;
    assert_eq!(
        rev_tied.distance_once("v0", last, true),
        DistanceOnce::Found(0)
    );
    assert_eq!(rev_tied.classes.edge_visits, expected_edges);
    assert_eq!(rev_before - rev_tied.work, expected_edges);

    let mut growing = Growing::new(edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(growing.distance("v0", last, false), Some(0));
    assert_eq!(growing.inner.edge_visits, expected_edges);

    // 404-vertex graph (44,956 edges; default budget 91,392): source feeds a
    // 100-leaf hub and a 2-node chain that improves the hub twice and leads to
    // the 300-vertex complete zero-weight DAG. Budgeted cold `distance_once`
    // must preserve FIFO progress in both forward and reverse directions and
    // complete in 45,156 visits (matching the merge base).
    let hub_leaves = 100_usize;
    let mut mixed_edges: Vec<(String, String, i64)> =
        Vec::with_capacity(expected_edges + hub_leaves + 6);
    mixed_edges.push(("src".into(), "hub".into(), 0));
    mixed_edges.push(("src".into(), "c0".into(), 0));
    for i in 0..hub_leaves {
        mixed_edges.push(("hub".into(), format!("hl{i}"), 0));
    }
    mixed_edges.push(("c0".into(), "hub".into(), 1));
    mixed_edges.push(("c0".into(), "c1".into(), 0));
    mixed_edges.push(("c1".into(), "hub".into(), 2));
    mixed_edges.push(("c1".into(), "v0".into(), 0));
    mixed_edges.extend(edges.iter().cloned());
    assert_eq!(mixed_edges.len(), expected_edges + hub_leaves + 6);

    let expected_mixed_visits = mixed_edges.len() + 2 * hub_leaves;
    let mut mixed_tied = Tied::new(&mixed_edges);
    let mixed_before = mixed_tied.work;
    assert_eq!(
        mixed_tied.distance_once("src", last, false),
        DistanceOnce::Found(0)
    );
    assert_eq!(mixed_tied.classes.edge_visits, expected_mixed_visits);
    assert_eq!(mixed_before - mixed_tied.work, expected_mixed_visits);

    let rev_mixed_edges: Vec<(String, String, i64)> = mixed_edges
        .iter()
        .map(|(u, v, w)| (v.clone(), u.clone(), *w))
        .collect();
    let mut rev_mixed_tied = Tied::new(&rev_mixed_edges);
    let rev_mixed_before = rev_mixed_tied.work;
    assert_eq!(
        rev_mixed_tied.distance_once(last, "src", true),
        DistanceOnce::Found(0)
    );
    assert_eq!(rev_mixed_tied.classes.edge_visits, expected_mixed_visits);
    assert_eq!(
        rev_mixed_before - rev_mixed_tied.work,
        expected_mixed_visits
    );

    // High-degree hub repeatedly reopened by a feeder chain: Phase 1 of
    // unbudgeted `Growing::distance` must bail out once reopen edge visits
    // reach `first_edges.max(64)` so the hub's outgoing leaves are not scanned
    // once per chain step.
    let leaves = 1_000_usize;
    let chain = 200_usize;
    let mut hub_edges: Vec<(String, String, i64)> = Vec::with_capacity(leaves + 2 * chain + 2);
    hub_edges.push(("start".into(), "hub".into(), 0));
    for i in 0..leaves {
        hub_edges.push(("hub".into(), format!("leaf{i}"), 0));
    }
    hub_edges.push(("start".into(), "c0".into(), 0));
    for i in 0..chain {
        hub_edges.push((format!("c{i}"), "hub".into(), (i + 1) as i64));
        if i + 1 < chain {
            hub_edges.push((format!("c{i}"), format!("c{}", i + 1), 0));
        }
    }
    let mut hub_growing = Growing::new(hub_edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(
        hub_growing.distance("start", "leaf0", false),
        Some(chain as i128)
    );
    assert!(
        hub_growing.inner.edge_visits < 20_000,
        "high-degree hub query visited {} edges (expected linear bailout)",
        hub_growing.inner.edge_visits
    );
}

#[test]
fn unvalidated_kept_tracks_cache_state_in_constant_time() {
    let assert_unvalidated_exact = |g: &Growing<String>| {
        let actual = g
            .inner
            .from
            .kept
            .iter()
            .chain(&g.inner.to.kept)
            .filter(|&&at| !g.inner.pot_valid[at])
            .count();
        assert_eq!(g.inner.unvalidated_kept, actual);
    };

    // Part A: 2,048 validated cached starts + 2,048 disconnected unvalidated
    // single-edge additions perform zero scans and keep `unvalidated_kept == 0`.
    let k = 2_048_usize;
    let mut names: Vec<String> = Vec::with_capacity(2 * k);
    let mut init_edges: Vec<(usize, usize, i64)> = Vec::with_capacity(k);
    for i in 0..k {
        names.push(format!("s{i}"));
        names.push(format!("t{i}"));
        init_edges.push((2 * i, 2 * i + 1, 1));
    }
    let name_refs: Vec<&String> = names.iter().collect();
    let pots = check_or_potentials(names.len(), &init_edges, 0).expect("feasible");
    let mut g = Growing::from_indexed(&name_refs, &init_edges, &pots);
    for i in 0..k {
        assert_eq!(
            g.distance(names[2 * i].as_str(), names[2 * i + 1].as_str(), false),
            Some(1)
        );
    }
    assert_eq!(g.inner.unvalidated_kept, 0);
    g.inner.edge_visits = 0;
    let work_before = g.work;
    for i in 0..k {
        let u = format!("u{i}");
        let v = format!("v{i}");
        g.grow([(&u, &v, 1_i64)]);
    }
    assert_eq!(g.inner.unvalidated_kept, 0);
    assert_eq!(g.inner.edge_visits, 0);
    assert_eq!(g.work, work_before);
    assert_unvalidated_exact(&g);

    // Part B: Verify counter across cold `from` + `to` caching on the same
    // node, component repair (`repair_dirty_components`), `grow_indexed`, and
    // `forget`.
    let cold_edges = [
        ("x".to_string(), "a".to_string(), 2_i64),
        ("a".to_string(), "b".to_string(), 3_i64),
    ];
    let mut cold = Growing::new(cold_edges.iter().map(|(b, a, d)| (b, a, *d)));
    assert_eq!(cold.inner.unvalidated_kept, 0);
    assert_eq!(cold.distance("a", "b", false), Some(3));
    assert_eq!(cold.inner.unvalidated_kept, 1);
    assert_unvalidated_exact(&cold);
    // Caching the same node `a` in `to` as well increments to 2.
    assert_eq!(cold.distance("x", "a", true), Some(2));
    assert_eq!(cold.inner.unvalidated_kept, 2);
    assert_unvalidated_exact(&cold);

    // Introduce a pre-validated component via `grow_indexed` and verify
    // `unvalidated_kept` resets to 0.
    let all_names = [
        "x".to_string(),
        "a".to_string(),
        "b".to_string(),
        "y".to_string(),
    ];
    let all_refs: Vec<&String> = all_names.iter().collect();
    let witness_edges = [(0, 1, 2_i64), (1, 2, 3), (2, 3, 4)];
    let witness = check_or_potentials(all_names.len(), &witness_edges, 0).expect("feasible");
    cold.grow_indexed(&all_refs, &witness_edges, &witness);
    assert_eq!(cold.inner.unvalidated_kept, 0);
    assert_unvalidated_exact(&cold);

    // Add a disconnected unvalidated component, cache both `from` and `to` on
    // `p`, then bridge it into validated node `y` so `repair_dirty_components`
    // validates the merged component and decrements `unvalidated_kept` by 2.
    let p_in = "p_in".to_string();
    let p = "p".to_string();
    let p_out = "p_out".to_string();
    cold.grow([(&p_in, &p, 1_i64), (&p, &p_out, 1_i64)]);
    assert_eq!(cold.distance("p", "p_out", false), Some(1));
    assert_eq!(cold.distance("p_in", "p", true), Some(1));
    assert_eq!(cold.inner.unvalidated_kept, 2);
    assert_unvalidated_exact(&cold);

    let y = "y".to_string();
    cold.grow([(&y, &p_in, 5_i64)]);
    assert_eq!(cold.inner.unvalidated_kept, 0);
    assert_unvalidated_exact(&cold);
    assert_eq!(cold.distance("x", "p_out", false), Some(16));

    // Verify `forget` clears `unvalidated_kept`.
    let q = "q".to_string();
    let r = "r".to_string();
    cold.grow([(&q, &r, 1_i64)]);
    assert_eq!(cold.distance("q", "r", false), Some(1));
    assert_eq!(cold.inner.unvalidated_kept, 1);
    cold.inner.forget();
    assert_eq!(cold.inner.unvalidated_kept, 0);
    assert_unvalidated_exact(&cold);
}

#[test]
fn component_potentials_charges_cross_scc_inter_edges() {
    // 2-node zero-weight SCC (`0 <-> 1`) feeding 10 outgoing cross-SCC `inter`
    // edges (`0 -> 2..12` of weight +1). Every edge pass, including the final
    // `inter` relaxation loop, must charge both `work` and `edge_visits`.
    let sinks = 10_usize;
    let total = 2 + sinks;
    let comp: Vec<usize> = (0..total).collect();
    let local_id: Vec<usize> = (0..total).collect();
    let mut out: Vec<Vec<(usize, i128)>> = vec![Vec::new(); total];
    out[0].push((1, 0));
    out[1].push((0, 0));
    for i in 0..sinks {
        out[0].push((2 + i, 1));
    }

    // Exact visits: Tarjan (12) + SCC partition (12) + nonneg Tarjan (2) +
    // nonneg sweep (2) + neg scan (0) + inter relaxation (10) = 38.
    let mut unbudgeted_visits = 0_usize;
    let mut fallbacks = 0_usize;
    let pots = component_potentials(
        &comp,
        &local_id,
        &out,
        None,
        &mut unbudgeted_visits,
        &mut fallbacks,
    )
    .expect("unbudgeted component_potentials");
    assert_eq!(unbudgeted_visits, 38);
    assert_eq!(fallbacks, 0);
    for (u, edges) in out.iter().enumerate() {
        for &(v, w) in edges {
            assert!(pots[v] - pots[u] >= w);
        }
    }

    // One unit short of the 38 total visits must exhaust on the last `inter`
    // edge and return `None`.
    let mut tight = 37_usize;
    let mut tight_visits = 0_usize;
    assert!(
        component_potentials(
            &comp,
            &local_id,
            &out,
            Some(&mut tight),
            &mut tight_visits,
            &mut fallbacks,
        )
        .is_none()
    );
    assert_eq!(tight, 0);

    // Exact budget of 38 succeeds with 0 work left.
    let mut exact = 38_usize;
    let mut exact_visits = 0_usize;
    let exact_pots = component_potentials(
        &comp,
        &local_id,
        &out,
        Some(&mut exact),
        &mut exact_visits,
        &mut fallbacks,
    )
    .expect("exact budget should cover all inter edges");
    assert_eq!(exact, 0);
    assert_eq!(exact_visits, 38);
    assert_eq!(exact_pots, pots);
}

#[test]
fn cold_queries_against_isolated_equality_class_return_unreachable_immediately() {
    // 4,000-node negative chain plus an isolated equality class `a <-> b`
    // (`a -> b (+1)` and `b -> a (-1)` tied into one class with zero
    // inter-class edges). Cold queries targeting the isolated class must
    // return unreachable immediately with 0 edge visits and 0 work spent in
    // both search directions (matching the merge base, which omits isolated
    // classes from the inter-class search graph).
    let count = 4_000_usize;
    let names: Vec<String> = (1..=count).map(|i| format!("v{i}")).collect();
    let mut edges: Vec<(String, String, i64)> = (1..=count)
        .rev()
        .map(|i| ("s".to_string(), names[i - 1].clone(), -2 * i as i64))
        .collect();
    edges.extend((0..count - 1).map(|i| (names[i].clone(), names[i + 1].clone(), -1)));
    edges.push(("a".into(), "b".into(), 1));
    edges.push(("b".into(), "a".into(), -1));

    // Forward direction: `s` has 4,000 outgoing edges; target `a` is an
    // isolated equality class.
    let mut tied = Tied::new(&edges);
    let before_work = tied.work;
    assert_eq!(
        tied.distance_once("s", "a", false),
        DistanceOnce::Unreachable
    );
    assert_eq!(tied.classes.edge_visits, 0);
    assert_eq!(tied.work, before_work);
    assert_eq!(tied.distance("s", "a", false), None);
    assert_eq!(tied.classes.edge_visits, 0);
    assert_eq!(tied.classes.kept(), 0);
    // Intra-class offset is still preserved.
    assert_eq!(tied.distance_once("a", "b", false), DistanceOnce::Found(1));
    assert_eq!(tied.distance_once("b", "a", false), DistanceOnce::Found(-1));

    // Reverse (anchor) direction: flip the chain so `s` has 4,000 incoming
    // edges and query `distance_once("a", "s", true)` (starting at `s` along
    // `into` toward isolated target `a`).
    let rev_edges: Vec<(String, String, i64)> = edges
        .iter()
        .map(|(u, v, w)| (v.clone(), u.clone(), *w))
        .collect();
    let mut rev_tied = Tied::new(&rev_edges);
    let rev_before = rev_tied.work;
    assert_eq!(
        rev_tied.distance_once("a", "s", true),
        DistanceOnce::Unreachable
    );
    assert_eq!(rev_tied.classes.edge_visits, 0);
    assert_eq!(rev_tied.work, rev_before);
    assert_eq!(rev_tied.distance("a", "s", true), None);
    assert_eq!(rev_tied.classes.edge_visits, 0);
    assert_eq!(rev_tied.classes.kept(), 0);
    assert_eq!(
        rev_tied.distance_once("a", "b", true),
        DistanceOnce::Found(-1)
    );
    assert_eq!(
        rev_tied.distance_once("b", "a", true),
        DistanceOnce::Found(1)
    );
}

#[test]
fn distance_once_from_dead_end_sink_returns_unreachable_immediately() {
    // 500-node dense zero-weight DAG (124,750 edges, above the default 97,536
    // budget) plus a dead-end `sink` attached by one incoming edge `d0 -> sink`.
    // Querying a path from `sink` to `d499` in anchor mode (`anchor = true`)
    // must short-circuit immediately on `out[sink].is_empty()` in both cold
    // and pre-validated `Tied` without scanning backward into the DAG.
    let n = 500_usize;
    let mut names: Vec<String> = (0..n).map(|i| format!("d{i}")).collect();
    names.push("sink".into());
    let last = names[n - 1].as_str();
    let mut edges: Vec<(String, String, i64)> = Vec::with_capacity(n * (n - 1) / 2 + 1);
    let mut indexed: Vec<(usize, usize, i64)> = Vec::with_capacity(n * (n - 1) / 2 + 1);
    for i in 0..n {
        for j in (i + 1)..n {
            edges.push((names[i].clone(), names[j].clone(), 0));
            indexed.push((i, j, 0));
        }
    }
    edges.push(("d0".into(), "sink".into(), 0));
    indexed.push((0, n, 0));

    let mut cold = Tied::new(&edges);
    let cold_work = cold.work;
    assert_eq!(cold.distance("sink", last, false), None);
    assert_eq!(
        cold.distance_once("sink", last, true),
        DistanceOnce::Unreachable
    );
    assert_eq!(cold.classes.edge_visits, 0);
    assert_eq!(cold.work, cold_work);

    let name_refs: Vec<&String> = names.iter().collect();
    let pots = check_or_potentials(names.len(), &indexed, 0).expect("feasible");
    let mut warm = Tied::from_indexed(&name_refs, &indexed, &pots);
    let warm_work = warm.work;
    assert_eq!(
        warm.distance_once("sink", last, true),
        DistanceOnce::Unreachable
    );
    assert_eq!(warm.classes.edge_visits, 0);
    assert_eq!(warm.work, warm_work);
}

#[test]
fn tied_factors_degree_one_leaves_and_promotes_on_cross_edge_grow() {
    // Core chain `c0 -> c1 -> c2`, plus `$pad`-like two-sided degree-1 leaves:
    // - `p0_lo` and `p0_hi` two-way bounded around `c0` (with `p0_eq` tied by
    //   equality to `p0_lo`, giving non-zero offset within a leaf class);
    // - `p1_in` one-way incoming (`c1 -> p1_in`) and `p1_out` one-way outgoing
    //   (`p1_out -> c1`) stay core classes (not two-sided);
    // - `p2_zero` with a zero-sum inter-class cycle (`c2 == c2_alias`,
    //   `c2 -> p2_zero` +4, `p2_zero -> c2_alias` -4) so union-find keeps it in
    //   a separate class from `c2` while leaf factoring still strips it;
    // - a 2-class component `pair_a <-> pair_b` (+7, -10) stays core because
    //   neither endpoint has degree >= 2.
    let mut held: Vec<(String, String, i64)> = vec![
        ("c0".into(), "c1".into(), 10),
        ("c1".into(), "c2".into(), 20),
        ("c2".into(), "c2_alias".into(), 0),
        ("c2_alias".into(), "c2".into(), 0),
        ("c0".into(), "p0_lo".into(), -5),
        ("p0_lo".into(), "c0".into(), 2),
        ("p0_lo".into(), "p0_eq".into(), 3),
        ("p0_eq".into(), "p0_lo".into(), -3),
        ("c0".into(), "p0_hi".into(), 6),
        ("p0_hi".into(), "c0".into(), -9),
        ("c1".into(), "p1_in".into(), 4),
        ("p1_out".into(), "c1".into(), 5),
        ("c2".into(), "p2_zero".into(), 4),
        ("p2_zero".into(), "c2_alias".into(), -4),
        ("c2".into(), "c2_tail".into(), 1),
        ("pair_a".into(), "pair_b".into(), 7),
        ("pair_b".into(), "pair_a".into(), -10),
    ];
    let vars = [
        "c0", "c1", "c2", "c2_alias", "c2_tail", "p0_lo", "p0_eq", "p0_hi", "p1_in", "p1_out",
        "p2_zero", "pair_a", "pair_b",
    ];
    let check_all = |tied: &mut Tied<String>, edges: &[(String, String, i64)]| {
        let mut adj: Adjacency<String> = Ordered::new();
        for (a, b, d) in edges {
            let entry = adj.setdefault(a.clone(), Ordered::new);
            let next = i128::from(*d);
            if entry.get(b).is_none_or(|&old| next > old) {
                entry.insert(b.clone(), next);
            }
        }
        for &u in &vars {
            let exact = longest(&u.to_string(), &adj);
            for &v in &vars {
                let want = exact.get(v).copied();
                assert_eq!(tied.distance(u, v, false), want, "dist({u} -> {v}, false)");
                assert_eq!(tied.distance(u, v, true), want, "dist({u} -> {v}, true)");
                let want_once = match want {
                    Some(d) => DistanceOnce::Found(d),
                    None => DistanceOnce::Unreachable,
                };
                assert_eq!(
                    tied.distance_once(u, v, false),
                    want_once,
                    "once({u} -> {v}, false)"
                );
                assert_eq!(
                    tied.distance_once(u, v, true),
                    want_once,
                    "once({u} -> {v}, true)"
                );
            }
        }
    };

    // Test both cold (`Tied::new`) and warm (`Tied::from_indexed` with witness potentials).
    let names_owned: Vec<String> = vars.iter().map(|s| (*s).to_string()).collect();
    let name_refs: Vec<&String> = names_owned.iter().collect();
    let idx = |s: &str| vars.iter().position(|&v| v == s).unwrap();
    let indexed: Vec<(usize, usize, i64)> =
        held.iter().map(|(a, b, d)| (idx(a), idx(b), *d)).collect();
    let pots = check_or_potentials(vars.len(), &indexed, 0).expect("feasible");
    for mut tied in [
        Tied::new(&held),
        Tied::from_indexed(&name_refs, &indexed, &pots),
    ] {
        // Two-sided `$pad`-like leaves attached to degree->=2 parents are factored
        // out; one-sided leaves and 2-class components stay in `classes`.
        assert!(matches!(tied.at["p0_lo"].0, NodeRef::Leaf(_)));
        assert!(matches!(tied.at["p0_eq"].0, NodeRef::Leaf(_)));
        assert!(matches!(tied.at["p0_hi"].0, NodeRef::Leaf(_)));
        assert!(matches!(tied.at["p2_zero"].0, NodeRef::Leaf(_)));
        assert!(matches!(tied.at["p1_in"].0, NodeRef::Core(_)));
        assert!(matches!(tied.at["p1_out"].0, NodeRef::Core(_)));
        assert!(matches!(tied.at["pair_a"].0, NodeRef::Core(_)));
        assert!(matches!(tied.at["pair_b"].0, NodeRef::Core(_)));
        let attached = |t: &Tied<String>| {
            t.leaves
                .iter()
                .filter(|l| matches!(l, LeafState::Attached { .. }))
                .count()
        };
        assert_eq!(attached(&tied), 3);

        let mut cur = held.clone();
        check_all(&mut tied, &cur);

        // Tighten a leaf <-> parent edge in place without promoting.
        assert!(tied.grow("c0", "p0_lo", -4));
        cur.push(("c0".into(), "p0_lo".into(), -4));
        assert_eq!(attached(&tied), 3);
        check_all(&mut tied, &cur);

        // Tighten via non-zero-offset member `p0_eq` (`p0_eq == p0_lo + 3`).
        assert!(tied.grow("p0_eq", "c0", 0)); // implies p0_lo -> c0 >= 3
        cur.push(("p0_eq".into(), "c0".into(), 0));
        assert_eq!(attached(&tied), 3);
        check_all(&mut tied, &cur);

        // Cross-edge from leaf `p0_hi` to leaf `p2_zero` promotes both leaves
        // while `from`/`to` caches are already warm.
        assert!(tied.grow("p0_hi", "p2_zero", 50));
        cur.push(("p0_hi".into(), "p2_zero".into(), 50));
        assert_eq!(attached(&tied), 1);
        check_all(&mut tied, &cur);

        // Cross-edge from remaining leaf `p0_eq` into another component promotes it
        // and merges the two components cleanly.
        assert!(tied.grow("p0_eq", "pair_b", 12));
        cur.push(("p0_eq".into(), "pair_b".into(), 12));
        assert_eq!(attached(&tied), 0);
        check_all(&mut tied, &cur);
    }
    held.clear();
}
