//! The lowering's differences, `after - before >= distance` between
//! variables, as the Constraints compute with them: the longest paths along
//! them (`longest`), the paths between the classes of variables that
//! equalities tie (`Tied`), and Bellman-Ford's check that no cycle of them
//! adds up to more than nothing, which stops once its passes repeat
//! (`positive_cycle` and `period`; decisions/authored_routing.md, "An
//! infeasible lowering reports a conflict: ...").
//!
//! `longest` visits outgoing edges in their adjacency's first-encounter
//! order (`exact::Ordered`), and `Tied` builds its classes and adjacency in
//! input-edge order. The cycle check instead receives variables indexed in
//! sorted-name order by `Constraints::check_differences`. The indices only
//! identify variables: its passes relax edges in input order, which sets
//! the predecessors and so the cycle that a conflict names. No traversal
//! depends on a hash's iteration order (decisions.md, "Results are
//! reproducible, ...").
//!
//! Each edge's distance is of 64 bits, as the Constraints hold it, and what
//! the paths and passes add up of them is of 128 bits, which holds a sum
//! of fewer than 2^64 of them exactly, as many as no lowering has; the
//! crate's overflow checks make anything past that panic rather than wrap.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::Hash;

use exact::{Ordered, floor_div_wide};

/// Edges by the variable that each leads from, to the variable that it
/// leads to and its distance, or the length of the paths that it stands
/// for, exact.
pub type Adjacency<K> = Ordered<K, Ordered<K, i128>>;

/// The longest paths from `start` along `edges`, which have no cycle that
/// adds up to more than nothing, by the variable that each reaches, in the
/// order in which a path first reached it: each edge relaxed from a queue
/// of the variables whose paths grew.
pub fn longest<K: Clone + Eq + Hash>(start: &K, edges: &Adjacency<K>) -> Ordered<K, i128> {
    let mut found = Ordered::new();
    found.insert(start.clone(), 0);
    let mut queue = VecDeque::from([start.clone()]);
    let mut queued = HashSet::from([start.clone()]);
    while let Some(before) = queue.pop_front() {
        queued.remove(&before);
        let base = *found.get(&before).expect("a queued variable has a path");
        let Some(out) = edges.get(&before) else {
            continue;
        };
        for (after, distance) in out.iter() {
            let length = base + distance;
            if found.get(after).is_none_or(|&known| known < length) {
                found.insert(after.clone(), length);
                if queued.insert(after.clone()) {
                    queue.push_back(after.clone());
                }
            }
        }
    }
    found
}

/// The longest paths between the classes of variables that equalities tie,
/// two differences `b - a >= d` and `a - b >= -d`: each class a variable of
/// it, its root, and each variable its offset from its root, so that a path
/// between two variables is the path between their roots, less the first's
/// offset and plus the second's. For differences without a positive cycle.
#[derive(Clone, Debug)]
pub struct Tied<K> {
    parent: HashMap<K, K>,
    // By how much a variable is above its parent.
    above: HashMap<K, i128>,
    at: HashMap<K, (K, i128)>,
    out: Adjacency<K>,
    into: Adjacency<K>,
    from: HashMap<K, Ordered<K, i128>>,
    to: HashMap<K, Ordered<K, i128>>,
}

impl<K: Clone + Eq + Hash + Ord> Tied<K> {
    /// The classes of `edges`, each `(before, after, distance)`, in their
    /// order; of two edges between the same variables the same way, the
    /// later's distance counts.
    pub fn new(edges: &[(K, K, i64)]) -> Self {
        let mut distances: Ordered<(K, K), i64> = Ordered::new();
        for (a, b, d) in edges {
            distances.insert((a.clone(), b.clone()), *d);
        }
        let mut tied = Tied {
            parent: HashMap::new(),
            above: HashMap::new(),
            at: HashMap::new(),
            out: Ordered::new(),
            into: Ordered::new(),
            from: HashMap::new(),
            to: HashMap::new(),
        };
        for ((a, b), &d) in distances.iter() {
            if a < b
                && distances
                    .get(&(b.clone(), a.clone()))
                    .map(|&e| i128::from(e))
                    == Some(-i128::from(d))
            {
                // b = a + d: the root of b's class is above a's by as much
                // as ties them.
                let (p, x) = tied.root(a);
                let (q, y) = tied.root(b);
                if p != q {
                    tied.parent.insert(q.clone(), p);
                    tied.above.insert(q, x + i128::from(d) - y);
                }
            }
        }
        for ((a, b), _) in distances.iter() {
            for n in [a, b] {
                let found = tied.root(n);
                tied.at.insert(n.clone(), found);
            }
        }
        for ((a, b), &d) in distances.iter() {
            let (p, x) = tied.at[a].clone();
            let (q, y) = tied.at[b].clone();
            if p == q {
                continue;
            }
            // b >= a + d, as q + y >= p + x + d.
            let length = x + i128::from(d) - y;
            let out = tied.out.setdefault(p.clone(), Ordered::new);
            if out.get(&q).is_none_or(|&known| known < length) {
                out.insert(q.clone(), length);
                tied.into.setdefault(q, Ordered::new).insert(p, length);
            }
        }
        tied
    }

    /// The root of `name`'s class and its offset from it, each variable on
    /// the way there tied to it directly.
    fn root(&mut self, name: &K) -> (K, i128) {
        let mut path = Vec::new();
        let mut name = name.clone();
        while let Some(parent) = self.parent.get(&name) {
            path.push(name.clone());
            name = parent.clone();
        }
        let mut offset = 0;
        for n in path.into_iter().rev() {
            offset += self.above[&n];
            self.parent.insert(n.clone(), name.clone());
            self.above.insert(n, offset);
        }
        (name, offset)
    }

    /// The longest path from `before` to `after`, by the paths between
    /// their classes from `before`'s; or, where `after` is an anchor (the
    /// origin or a row's offset, which `Constraints::distance` tells by
    /// their names), into `after`'s class from all of them at once. None
    /// where none reaches it.
    pub fn distance(&mut self, before: &K, after: &K, anchor: bool) -> Option<i128> {
        let (p, x) = self.at.get(before).cloned().unwrap_or((before.clone(), 0));
        let (q, y) = self.at.get(after).cloned().unwrap_or((after.clone(), 0));
        let found = if anchor {
            if !self.to.contains_key(&q) {
                let paths = longest(&q, &self.into);
                self.to.insert(q.clone(), paths);
            }
            self.to[&q].get(&p).copied()
        } else {
            if !self.from.contains_key(&p) {
                let paths = longest(&p, &self.out);
                self.from.insert(p.clone(), paths);
            }
            self.from[&p].get(&q).copied()
        };
        found.map(|found| found - x + y)
    }
}

/// What the cycle check found where the passes don't settle: each variable's
/// parent edge, None for none, and the variable that the last pass changed
/// last.
pub type Cycle = (Vec<Option<usize>>, usize);

/// The longest period of the passes that the cycle check recognises.
pub const PERIOD: usize = 32;

/// A pass's values as it started, the edges that it relaxed, and each
/// edge's margin there: by how much it raised its end, or failed to.
type Pass = (Vec<i128>, Vec<usize>, Vec<i128>);

/// Bellman-Ford's passes over `edges`, each `(before, after, distance)` by
/// the variables' indices, from every one of `variables` at 0: as many
/// passes as there are variables, but where one changes nothing, which
/// gives None; else each variable's parent edge, None for none, and the
/// variable that the last pass changed last, as the passes leave them.
/// Where the passes repeat, with a period of up to [`PERIOD`] passes, their
/// values grown by as much each period, and no margin would change its sign
/// by the last pass, the passes stop at the one of the last one's phase,
/// which leaves what the last would. `zero`, the origin's index, is the
/// variable where no pass changes one.
pub fn positive_cycle(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
) -> Option<Cycle> {
    checked(variables, edges, zero).0
}

/// What a run of the cycle check did, which its result doesn't show, for its
/// tests: how many passes it ran, and each period that it put in `waiting`,
/// as `(pass, period, the pass before which it isn't tried again)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Run {
    passes: usize,
    waited: Vec<(usize, usize, i128)>,
}

/// [`positive_cycle`]'s result, and what its run did.
fn checked(variables: usize, edges: &[(usize, usize, i64)], zero: usize) -> (Option<Cycle>, Run) {
    let mut run = Run::default();
    let passes = variables;
    let mut values = vec![0_i128; passes];
    let mut parents = vec![None; passes];
    let mut last = zero;
    let mut history: Vec<Pass> = Vec::new();
    let mut settled: Option<usize> = None;
    // The periods whose passes repeat but some margin of which changes its
    // sign before the last pass, each with the pass at which the first
    // does (`period`).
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
            let found = period(&history, passes, p, &mut waiting, &mut run.waited);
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

/// The period with which the last passes of `history` repeat, the last of
/// them pass `p` of `passes`, as [`positive_cycle`] takes it: the same
/// edges relaxed in each of three periods, the values at each pass's start
/// grown by as much in the second as in the first, and no margin of the
/// third's that would change its sign by the last pass of its phase; or 0.
/// A period whose passes repeat but some margin of which would change its
/// sign goes in `waiting`, with the pass at which the first does, before
/// which neither it nor its multiples are tried again, and in `waited`,
/// with `p`, for the tests.
fn period(
    history: &[Pass],
    passes: usize,
    p: usize,
    waiting: &mut Ordered<usize, i128>,
    waited: &mut Vec<(usize, usize, i128)>,
) -> usize {
    for period in 1..=PERIOD {
        if history.len() < 3 * period {
            return 0;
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
        // Whether a margin changes its sign by the last pass of its phase,
        // and the first pass at which one does.
        let mut changes = false;
        let mut first = passes as i128;
        for i in 0..period {
            // This pass, the last of its phase in the history, and the
            // passes left of its phase after it.
            let q = p + 1 + i - period;
            let left = ((passes - 1 - q) / period) as i128;
            let (now, then) = (&h[i + 2 * period].2, &h[i + period].2);
            for (&m, &n) in now.iter().zip(then) {
                if (m > 0) != (m + left * (m - n) > 0) {
                    changes = true;
                    // The periods after which it does: m - n is negative
                    // where m is positive, and positive where it isn't.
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
            return period;
        }
        waiting.insert(period, first);
        waited.push((p, period, first));
    }
    0
}

#[cfg(test)]
#[path = "differences_tests.rs"]
mod tests;
