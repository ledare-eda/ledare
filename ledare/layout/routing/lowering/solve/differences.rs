// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's differences, `after - before >= distance` between
//! variables, as the Constraints compute with them: the longest paths along
//! them (`longest`), the paths between the classes of variables that
//! equalities tie (`Tied`), kept as the completion adds differences that
//! tie no two classes, the paths kept as differences are added, which the
//! keep-off's propagation and `Tied` ask round after round (`Growing`), the
//! edges that every least of a linear objective over them holds tight, by
//! the least-cost flow of its dual (`optimum`), with the least point that
//! holds them (`least_holding`), and Bellman-Ford's check that no cycle of
//! them adds up to more than nothing, which stops once its passes repeat
//! (`positive_cycle` and `period`; decisions/routing.md, "An
//! infeasible lowering reports a conflict: ...").
//!
//! `longest` visits outgoing edges in their adjacency's first-encounter
//! order (`exact::Ordered`), and `Tied` builds its classes in input-edge
//! order; `Growing`, which holds `Tied`'s paths between its classes, gives
//! lengths alone, which no order of relaxing the edges changes. `optimum`
//! takes the variables and the edges by index, in their order, and its
//! search breaks a tie of distance by the lower index; the points at the
//! least, which its caller reads, are the same whichever optimal flow it
//! finds. The cycle check instead receives variables indexed in sorted-name
//! order by `Constraints::check_differences`. The indices only identify variables:
//! its passes relax edges in input order, which sets the predecessors and
//! so the cycle that a conflict names. No traversal depends on a hash's
//! iteration order (decisions.md, "Results are reproducible, ...").
//!
//! Each edge's distance is of 64 bits, as the Constraints hold it, and what
//! the paths and passes add up of them is of 128 bits, which holds a sum
//! of fewer than 2^64 of them exactly, as many as no lowering has, as are
//! the flow's excesses, a cost's sum, and its point, which the search's
//! distances lower; the crate's overflow checks make anything past that
//! panic rather than wrap.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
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
/// The paths between the classes are kept as differences are added that
/// make no new tie (`grow`), as `Growing` keeps them, so that a caller that
/// adds a difference at a time, as the completion states its orders, finds
/// them again only where one does: an edge back by as much as one held,
/// completing a pair of edges by exactly as much both ways, which
/// `Constraints::add` tells, whether or not the two are of one class
/// already. Between two buildings of its classes, the searches of the path back
/// across each edge added that no path kept gives (`distance_once`), the
/// paths kept grown by each, and each path kept looked at for it (`grow`),
/// take `KEPT_PER_CLASS` relaxations for each class, and `KEPT_LEAST`
/// more, in all: past that, it says so, and its caller finds the classes
/// again where next asked, as it did after every edge added, so that it
/// never does much more between two of them than finding them again does.
/// And where the paths kept hold more entries than as many, any edge
/// added, within a class too, drops them, found again as asked, rather
/// than growing them all; between edges added, as the sides' queries after
/// the solve ask them, every path asked is kept.
#[derive(Clone, Debug)]
pub struct Tied<K> {
    parent: HashMap<K, K>,
    // By how much a variable is above its parent.
    above: HashMap<K, i128>,
    at: HashMap<K, (K, i128)>,
    // The differences between the classes, by their roots.
    classes: Growing<K>,
    // The relaxations left to `distance_once` and `grow`.
    work: usize,
}

/// The relaxations, and the entries of `Tied`'s kept paths, for each of its
/// classes, and how many more: its work between two buildings of its
/// classes, and the entries past which an edge added drops its paths.
const KEPT_PER_CLASS: usize = 64;
const KEPT_LEAST: usize = 1 << 16;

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
            classes: Growing::new(std::iter::empty()),
            work: 0,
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
        let mut between = Vec::new();
        for ((a, b), &d) in distances.iter() {
            let (p, x) = tied.at[a].clone();
            let (q, y) = tied.at[b].clone();
            if p != q {
                // b >= a + d, as q + y >= p + x + d.
                between.push((p, q, x + i128::from(d) - y));
            }
        }
        let mut unbounded = usize::MAX;
        tied.classes.grow_wide(between, &mut unbounded);
        tied.work = tied.bound();
        tied
    }

    /// The relaxations, and the entries kept, that its classes allow
    /// (`bound`).
    fn bound(&self) -> usize {
        KEPT_PER_CLASS * self.classes.len() + KEPT_LEAST
    }

    /// `b >= a + distance` added (`grow`), which ties no two classes and
    /// closes no cycle that adds up to more than nothing, as its caller
    /// checks: the edge between their classes, which grows each path kept
    /// through it; nothing where the two are of one class, which ties them
    /// so that it holds already. False where growing them takes more
    /// relaxations than its work has left: its paths are then of no use, and
    /// its caller finds the classes again.
    pub fn grow(&mut self, a: &K, b: &K, distance: i64) -> bool {
        let (p, x) = self.at.get(a).cloned().unwrap_or((a.clone(), 0));
        let (q, y) = self.at.get(b).cloned().unwrap_or((b.clone(), 0));
        // Before anything else, so that edges added within a class, which
        // grow no path, drop as many paths asked between them as any edge
        // does.
        if self.classes.kept() > self.bound() {
            self.classes.forget();
        }
        if p == q {
            return true;
        }
        self.classes
            .grow_wide([(p, q, x + i128::from(distance) - y)], &mut self.work)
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
        if p == q {
            return Some(y - x);
        }
        self.classes
            .distance(&p, &q, anchor)
            .map(|found| found - x + y)
    }

    /// `distance`, by a path kept where one gives it, and else by a path
    /// found and not kept (`distance_once`): a caller that asks once, as
    /// `Constraints::add` asks the path back across each edge, keeps no
    /// path that it won't ask again. None where the search takes more
    /// relaxations than its work has left, which its caller takes as not
    /// knowing, and finds the classes again.
    pub fn distance_once(&mut self, before: &K, after: &K, anchor: bool) -> Option<Option<i128>> {
        let (p, x) = self.at.get(before).cloned().unwrap_or((before.clone(), 0));
        let (q, y) = self.at.get(after).cloned().unwrap_or((after.clone(), 0));
        if p == q {
            return Some(Some(y - x));
        }
        self.classes
            .distance_once(&p, &q, anchor, &mut self.work)
            .map(|found| found.map(|found| found - x + y))
    }
}

/// The longest paths along differences that are only added to, from each
/// variable and into each anchor that a caller asks about, kept as edges
/// are added or their distances grow (`Growing`), rather than found again
/// once they have: the propagation of the keep-off's choices asks the same
/// paths in each of its rounds, and a round only adds the differences of
/// the options that it took (keep_off.rs, `Rounds`). Adding to the
/// differences can only lengthen a path or reach a variable that none
/// reached, so each path kept is grown from the edges that changed, as
/// `longest` relaxes them, to the same lengths that `longest` finds on all
/// of the edges. For differences without a cycle that adds up to more than
/// nothing, which the caller checks before it adds them. It finds the paths
/// from each variable itself, not from the class that equalities tie it to
/// as `Tied` does, as two classes may become one as the differences grow.
///
/// It indexes the variables in the order in which it first meets them, and
/// keeps each path by those indices. What a length is doesn't depend on the
/// order in which the edges are relaxed, so no result depends on a hash's
/// order.
#[derive(Clone, Debug)]
pub struct Growing<K> {
    index: HashMap<K, usize>,
    // Each variable's edges, out of it and into it, each the other
    // variable's index and the distance.
    out: Vec<Vec<(usize, i128)>>,
    into: Vec<Vec<(usize, i128)>>,
    // Where each edge, by its two variables' indices, stands in its two
    // variables' lists.
    places: HashMap<(usize, usize), (usize, usize)>,
    // The longest paths from each variable asked about, by the variable
    // that each reaches; and into each anchor, by the variable that each
    // leaves.
    from: Kept,
    to: Kept,
    // What a search keeps of each variable as it goes, by its index
    // (`reached`), left empty between searches.
    scratch: Scratch,
}

/// The paths that `Growing` keeps, each by the index of the variable that
/// it leads from or into (`Kept`): found by that index, without hashing or
/// searching a tree, and grown in the order kept, with the entries that
/// they hold counted as they change.
#[derive(Clone, Debug, Default)]
struct Kept {
    // Each variable's path, by its index, where one is kept.
    paths: Vec<Option<HashMap<usize, i128>>>,
    // The variables whose paths are kept, in the order kept.
    kept: Vec<usize>,
    // How many entries they hold.
    entries: usize,
}

impl Kept {
    /// The path kept of the variable `at`, if any.
    fn get(&self, at: usize) -> Option<&HashMap<usize, i128>> {
        self.paths.get(at)?.as_ref()
    }

    /// `paths` kept as the variable `at`'s, which has none.
    fn keep(&mut self, at: usize, paths: HashMap<usize, i128>) {
        if self.paths.len() <= at {
            self.paths.resize(at + 1, None);
        }
        self.entries += paths.len();
        self.kept.push(at);
        self.paths[at] = Some(paths);
    }

    /// How many paths it keeps (`len`).
    fn len(&self) -> usize {
        self.kept.len()
    }

    /// Each path kept grown by the edges `changed` along `edges`, in the
    /// order kept, as `lengthen` grows it, in at most `work` relaxations
    /// in all; false where they take more.
    fn lengthen(
        &mut self,
        changed: &[(usize, usize, i128)],
        edges: &[Vec<(usize, i128)>],
        work: &mut usize,
    ) -> bool {
        let Kept {
            paths,
            kept,
            entries,
        } = self;
        for &at in kept.iter() {
            let path = paths[at].as_mut().expect("a path kept");
            let before = path.len();
            let held = lengthen(path, changed.iter().copied(), edges, work);
            *entries += path.len() - before;
            if !held {
                return false;
            }
        }
        true
    }

    /// Every path dropped (`clear`).
    fn clear(&mut self) {
        for at in self.kept.drain(..) {
            self.paths[at] = None;
        }
        self.entries = 0;
    }
}

/// What `reached` keeps of each variable, by its index, as it searches:
/// its path's length so far and whether it waits to be relaxed. Kept
/// between searches, each of which empties what it filled, so that a
/// search sets only the variables that it reaches.
#[derive(Clone, Debug, Default)]
struct Scratch {
    lengths: Vec<Option<i128>>,
    queued: Vec<bool>,
}

impl<K: Clone + Eq + Hash> Growing<K> {
    /// The differences `edges`, each `(before, after, distance)`, as
    /// `grow` adds them.
    pub fn new<'e>(edges: impl IntoIterator<Item = (&'e K, &'e K, i64)>) -> Self
    where
        K: 'e,
    {
        let mut growing = Growing {
            index: HashMap::new(),
            out: Vec::new(),
            into: Vec::new(),
            places: HashMap::new(),
            from: Kept::default(),
            to: Kept::default(),
            scratch: Scratch::default(),
        };
        growing.grow(edges);
        growing
    }

    /// Adds `edges`, each `(before, after, distance)`: an edge between two
    /// variables that it holds already counts only where its distance is
    /// larger, as the differences only grow. Each path kept grows by the
    /// edges that changed, relaxed from the variables whose paths they
    /// lengthen. The edges held and these have no cycle that adds up to
    /// more than nothing: the caller checks that first.
    pub fn grow<'e>(&mut self, edges: impl IntoIterator<Item = (&'e K, &'e K, i64)>)
    where
        K: 'e,
    {
        let mut unbounded = usize::MAX;
        self.grow_wide(
            edges
                .into_iter()
                .map(|(b, a, d)| (b.clone(), a.clone(), i128::from(d))),
            &mut unbounded,
        );
    }

    /// `grow`, of edges whose distances, as the paths between `Tied`'s
    /// classes add them up, may pass 64 bits; the paths kept grown by at
    /// most `work` relaxations in all, each edge out of a variable whose
    /// path grew, and each changed edge looked for in each path kept, past
    /// which every path kept is dropped instead (`forget`), the edges held
    /// all the same, and false.
    fn grow_wide(
        &mut self,
        edges: impl IntoIterator<Item = (K, K, i128)>,
        work: &mut usize,
    ) -> bool {
        let mut grown: Vec<(usize, usize, i128)> = Vec::new();
        for (before, after, distance) in edges {
            let (b, a) = (self.at(&before), self.at(&after));
            match self.places.get(&(b, a)) {
                Some(&(o, _)) if self.out[b][o].1 >= distance => continue,
                Some(&(o, i)) => {
                    self.out[b][o].1 = distance;
                    self.into[a][i].1 = distance;
                }
                None => {
                    self.places
                        .insert((b, a), (self.out[b].len(), self.into[a].len()));
                    self.out[b].push((a, distance));
                    self.into[a].push((b, distance));
                }
            }
            grown.push((b, a, distance));
        }
        // An edge that changes none, no longer than one held between its
        // variables, grows no path and looks at none.
        if grown.is_empty() {
            return true;
        }
        // Every edge is in place before any path grows, so that a path
        // grown through one changed edge goes on through the others. Each
        // path kept is visited, and each changed edge looked for in it,
        // each as much work as a relaxation, even where it grows none: at
        // least one for each path visited, which only the return above
        // for no edge changed spares.
        let probes = (self.from.len() + self.to.len()).saturating_mul(grown.len().max(1));
        let held = match work.checked_sub(probes) {
            None => false,
            Some(left) => {
                *work = left;
                let back: Vec<_> = grown.iter().map(|&(b, a, d)| (a, b, d)).collect();
                self.from.lengthen(&grown, &self.out, work)
                    && self.to.lengthen(&back, &self.into, work)
            }
        };
        if !held {
            self.forget();
        }
        held
    }

    /// The longest path from `before` to `after`, as `Tied::distance`
    /// gives it: by the paths from `before`, or, where `after` is an
    /// anchor, by the paths into `after` from all of them at once, which
    /// it keeps from then on. None where none reaches it.
    pub fn distance(&mut self, before: &K, after: &K, anchor: bool) -> Option<i128> {
        let (Some(&b), Some(&a)) = (self.index.get(before), self.index.get(after)) else {
            // A variable of no edge reaches itself alone.
            return (before == after).then_some(0);
        };
        let (kept, start, end, edges) = if anchor {
            (&mut self.to, a, b, &self.into)
        } else {
            (&mut self.from, b, a, &self.out)
        };
        if kept.get(start).is_none() {
            let found = reached(start, edges, &mut self.scratch, None);
            kept.keep(start, found.expect("a search without a bound"));
        }
        kept.get(start).and_then(|paths| paths.get(&end).copied())
    }

    /// `distance`, by a path kept from `before` or into `after`, either,
    /// and else by one found as `distance` finds it, in at most `work`
    /// relaxations, and not kept; None where it takes more.
    fn distance_once(
        &mut self,
        before: &K,
        after: &K,
        anchor: bool,
        work: &mut usize,
    ) -> Option<Option<i128>> {
        let (Some(&b), Some(&a)) = (self.index.get(before), self.index.get(after)) else {
            return Some((before == after).then_some(0));
        };
        if let Some(paths) = self.from.get(b) {
            return Some(paths.get(&a).copied());
        }
        if let Some(paths) = self.to.get(a) {
            return Some(paths.get(&b).copied());
        }
        let scratch = &mut self.scratch;
        let found = if anchor {
            reached(a, &self.into, scratch, Some(work))?
                .get(&b)
                .copied()
        } else {
            reached(b, &self.out, scratch, Some(work))?.get(&a).copied()
        };
        Some(found)
    }

    /// How many entries the paths kept hold (`kept`).
    fn kept(&self) -> usize {
        self.from.entries + self.to.entries
    }

    /// How many variables it indexes (`len`).
    fn len(&self) -> usize {
        self.index.len()
    }

    /// Every path kept dropped (`forget`), each found again as asked.
    fn forget(&mut self) {
        self.from.clear();
        self.to.clear();
    }

    /// `name`'s index, a new one, without edges, where it has none.
    fn at(&mut self, name: &K) -> usize {
        if let Some(&i) = self.index.get(name) {
            return i;
        }
        let i = self.out.len();
        self.index.insert(name.clone(), i);
        self.out.push(Vec::new());
        self.into.push(Vec::new());
        i
    }
}

/// The longest paths from the variable `start` along `edges`, each
/// variable's edges by its index, by the index of the variable that each
/// reaches: relaxed as `relax` relaxes them, by each variable's index in
/// `scratch` rather than by hashing it, and kept of the variables reached
/// alone, so that a path of one component doesn't keep the rest. It sets
/// only the variables that it reaches in `scratch`, and empties them
/// again, so that, once `scratch` is as long as the variables, which the
/// first search makes it, a search of a small component costs no more than
/// it. Each edge relaxed takes one of `work`, where given; None, `scratch`
/// emptied all the same, where none is left. Without `work`, a cycle that
/// adds up to more than nothing panics once the queue passes Bellman-Ford's
/// bound, as `relax` does, rather than relaxing it without end.
fn reached(
    start: usize,
    edges: &[Vec<(usize, i128)>],
    scratch: &mut Scratch,
    mut work: Option<&mut usize>,
) -> Option<HashMap<usize, i128>> {
    if scratch.lengths.len() < edges.len() {
        scratch.lengths.resize(edges.len(), None);
        scratch.queued.resize(edges.len(), false);
    }
    let Scratch { lengths, queued } = scratch;
    lengths[start] = Some(0);
    let mut reached = vec![start];
    let mut queue = VecDeque::from([start]);
    queued[start] = true;
    let mut left = edges
        .len()
        .saturating_mul(edges.len())
        .saturating_add(edges.len());
    while let Some(before) = queue.pop_front() {
        if work.is_none() {
            left = left
                .checked_sub(1)
                .expect("no cycle of differences that adds up to more than nothing, as checked");
        }
        queued[before] = false;
        let base = lengths[before].expect("a queued variable has a path");
        for &(after, distance) in &edges[before] {
            if let Some(work) = work.as_deref_mut() {
                let Some(left) = work.checked_sub(1) else {
                    for at in reached {
                        lengths[at] = None;
                    }
                    for at in queue {
                        queued[at] = false;
                    }
                    return None;
                };
                *work = left;
            }
            let length = base + distance;
            if lengths[after].is_none_or(|known| known < length) {
                if lengths[after].is_none() {
                    reached.push(after);
                }
                lengths[after] = Some(length);
                if !queued[after] {
                    queued[after] = true;
                    queue.push_back(after);
                }
            }
        }
    }
    Some(
        reached
            .into_iter()
            .map(|at| {
                let length = lengths[at].take().expect("a reached variable has a path");
                (at, length)
            })
            .collect(),
    )
}

/// Grows `paths`, the longest paths from one variable along `edges`, by
/// the edges `changed`, each `(before, after, distance)`, which are in
/// `edges` already, added or with their distances grown: each that
/// lengthens the path to its `after`, or reaches it first, from a path to
/// its `before`, and then on from there; false, the paths part grown,
/// where that takes more relaxations than `work` has left.
fn lengthen(
    paths: &mut HashMap<usize, i128>,
    changed: impl Iterator<Item = (usize, usize, i128)>,
    edges: &[Vec<(usize, i128)>],
    work: &mut usize,
) -> bool {
    let mut queue = VecDeque::new();
    let mut queued = HashSet::new();
    for (before, after, distance) in changed {
        let Some(&base) = paths.get(&before) else {
            continue;
        };
        let length = base + distance;
        if paths.get(&after).is_none_or(|&known| known < length) {
            paths.insert(after, length);
            if queued.insert(after) {
                queue.push_back(after);
            }
        }
    }
    relax(paths, queue, edges, work)
}

/// Relaxes the edges out of each variable in `queue`, whose paths grew, as
/// `longest` does, until no edge lengthens a path. Without a cycle that
/// adds up to more than nothing, the queue goes through each variable at
/// most once in each of at most as many passes as there are variables
/// (Bellman-Ford's bound), so that one past that many is such a cycle,
/// which its caller checked that the edges don't have. Each edge relaxed
/// takes one of `work`; false, the paths part relaxed, where none is left.
fn relax(
    paths: &mut HashMap<usize, i128>,
    mut queue: VecDeque<usize>,
    edges: &[Vec<(usize, i128)>],
    work: &mut usize,
) -> bool {
    let mut queued: HashSet<usize> = queue.iter().copied().collect();
    let mut left = edges
        .len()
        .saturating_mul(edges.len())
        .saturating_add(edges.len());
    while let Some(before) = queue.pop_front() {
        left = left
            .checked_sub(1)
            .expect("no cycle of differences that adds up to more than nothing, as checked");
        queued.remove(&before);
        let base = *paths.get(&before).expect("a queued variable has a path");
        for &(after, distance) in &edges[before] {
            let Some(left) = work.checked_sub(1) else {
                return false;
            };
            *work = left;
            let length = base + distance;
            if paths.get(&after).is_none_or(|&known| known < length) {
                paths.insert(after, length);
                if queued.insert(after) {
                    queue.push_back(after);
                }
            }
        }
    }
    true
}

/// What a linear objective's least over differences is (`optimum`): the
/// edges that every point at it holds tight, or no least.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Optimum {
    /// The edges, by index, ascending, that a least-cost flow of the dual
    /// carries: every point at the least that meets the edges holds each of
    /// them tight, and every point that meets the edges and holds these
    /// tight is at the least.
    Tight(Vec<usize>),
    /// No least: the variables, by index, ascending, that move together
    /// without bound, the origin fixed, each step lowering the objective.
    Unbounded(Vec<usize>),
}

/// The least of `costs`, each `(variable, coefficient)` by the variable's
/// index, the coefficients of one variable added up, over `edges`, each
/// `(before, after, distance)`, `after - before >= distance`, with the
/// origin `zero` at 0, a variable of no edge free (`optimum`), exact; for
/// edges without a cycle that adds up to more than nothing, which the
/// caller checks first (`positive_cycle`).
///
/// It is the least of a linear program, whose dual is a flow: a flow on
/// the edges, of no edge less than nothing, into each variable but the
/// origin as much more than out of it as its cost, the origin taking up
/// the rest, as much of `distance` as it can carry, each unit along an
/// edge. The program's matrix, of differences, is totally unimodular, so
/// that its least among the integers is its least, which duality makes
/// that flow's most; and a point that meets the edges and a flow are each
/// optimal only where every edge that the flow carries is tight at the
/// point (complementary slackness), whichever optimal flow it is. So the
/// points at the least are those that meet the edges and hold the edges
/// that one optimal flow carries tight, a system of differences again: its
/// least point, where each variable is the least that it can be at once,
/// is what minimizing each in turn in any order gives, and its longest
/// paths from the origin find it (decisions/routing.md, "The
/// lowering's objective is lexicographic: ...").
///
/// The flow is found by the primal-dual method: from none, each
/// variable's excess the flow that it still has to send, its cost negated,
/// the origin's the others' costs added up. Each edge costs its distance
/// negated, which may be less than nothing, so the method reads each edge's
/// slack at a point that meets every edge (the reduced cost of the
/// potentials that the point negated gives), never less than nothing: the
/// longest paths from every variable at 0 to begin with. Each phase
/// searches, by Dijkstra's search from the variables with excess at once
/// along the edges that can carry more, forward without bound and backward
/// as much as they carry, for the nearest variable that lacks flow, and
/// lowers the point by the search's distances, as far as that one's at
/// most, which makes every edge on its cheapest paths of no slack and
/// keeps every slack at least nothing; then it sends as much flow as the
/// edges of no slack carry, a blocking flow at a time (`Flow::block`), so
/// that the point goes on holding each edge that the flow carries tight.
/// So the phases are as many as the distinct distances that the flow's
/// paths take, not as the units that it sends: wires that each join a
/// fixed terminal to a window take one phase however many they are, where
/// sending a unit a search would take a search of the whole system a
/// wire. Each phase sends one unit at least, so that there are no
/// more phases than the excesses add up to, which a wire's length per
/// segment, of 1 at each of its ends, bounds by the segments.
/// Where flow remains to send but no variable that lacks flow can be
/// reached, the variables that can be have no edge out of them, and to
/// send more than they lack: moving them all up, or the others down where
/// they hold the origin, lowers the objective without bound.
pub fn optimum(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
    costs: &[(usize, i64)],
) -> Optimum {
    solved(variables, edges, zero, costs).0
}

/// `optimum`'s result and the number of its phases, each one search
/// (`solved`), which its tests read.
fn solved(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
    costs: &[(usize, i64)],
) -> (Optimum, usize) {
    // Each variable's cost negated, which the origin takes up: the
    // origin's own cost, as its value is fixed, cancels.
    let mut excess = vec![0_i128; variables];
    for &(v, cost) in costs {
        excess[v] -= i128::from(cost);
        excess[zero] += i128::from(cost);
    }
    let mut flow = Flow::new(variables, edges);
    let mut phases = 0;
    while excess.iter().any(|&e| e > 0) {
        phases += 1;
        let Searched { distance, nearest } = flow.search(&excess);
        let Some(lacking) = nearest else {
            // The excesses add up to nothing, so some variable lacks flow,
            // which none that has excess reaches: those reached, where the
            // origin isn't among them, move up; else those from which one
            // that lacks flow can be reached, which the origin isn't among,
            // move down.
            let moved = if distance[zero].is_none() {
                (0..variables).filter(|&v| distance[v].is_some()).collect()
            } else {
                flow.reaching(&excess)
            };
            return (Optimum::Unbounded(moved), phases);
        };
        let far = distance[lacking].expect("the nearest is reached");
        for (v, d) in distance.iter().enumerate() {
            flow.point[v] -= d.map_or(far, |d| d.min(far));
        }
        flow.block(&mut excess);
    }
    let tight = (0..edges.len()).filter(|&k| flow.carried[k] > 0).collect();
    (Optimum::Tight(tight), phases)
}

/// The least point of `edges`, each `(before, after, distance)`, with the
/// edges `tight`, by index, held tight too, each also as its reverse, the
/// origin `zero` at 0: each variable's longest path from the origin, None
/// where none reaches it (`least_holding`), exact. Of `optimum`'s tight
/// edges, the least point of those at the least; for edges that hold
/// together, which an optimum's tight edges do, else a panic once the
/// relaxation passes Bellman-Ford's bound, as `relax` says.
pub fn least_holding(
    variables: usize,
    edges: &[(usize, usize, i64)],
    tight: &[usize],
    zero: usize,
) -> Vec<Option<i128>> {
    let mut adjacency: Vec<Vec<(usize, i128)>> = vec![Vec::new(); variables];
    for &(before, after, distance) in edges {
        adjacency[before].push((after, i128::from(distance)));
    }
    for &k in tight {
        let (before, after, distance) = edges[k];
        adjacency[after].push((before, -i128::from(distance)));
    }
    let paths =
        reached(zero, &adjacency, &mut Scratch::default(), None).expect("a search without a bound");
    (0..variables).map(|v| paths.get(&v).copied()).collect()
}

/// A flow on differences as `optimum` finds it: each edge's flow, and the
/// point whose slacks the search reads.
struct Flow<'e> {
    edges: &'e [(usize, usize, i64)],
    // The edges out of each variable and into it, by index.
    out: Vec<Vec<usize>>,
    into: Vec<Vec<usize>>,
    carried: Vec<i128>,
    point: Vec<i128>,
}

/// What a search found: each variable's distance from the variables with
/// excess, None where it can't be reached, and the nearest that lacks
/// flow.
struct Searched {
    distance: Vec<Option<i128>>,
    nearest: Option<usize>,
}

impl<'e> Flow<'e> {
    /// No flow on `edges`, at the longest paths from every one of the
    /// variables at 0, a point that meets every edge.
    fn new(variables: usize, edges: &'e [(usize, usize, i64)]) -> Self {
        let mut out = vec![Vec::new(); variables];
        let mut into = vec![Vec::new(); variables];
        let mut adjacency = vec![Vec::new(); variables];
        for (k, &(before, after, distance)) in edges.iter().enumerate() {
            out[before].push(k);
            into[after].push(k);
            adjacency[before].push((after, i128::from(distance)));
        }
        let mut paths: HashMap<usize, i128> = (0..variables).map(|v| (v, 0)).collect();
        let mut work = usize::MAX;
        relax(&mut paths, (0..variables).collect(), &adjacency, &mut work);
        let point = (0..variables).map(|v| paths[&v]).collect();
        Flow {
            edges,
            out,
            into,
            carried: vec![0; edges.len()],
            point,
        }
    }

    /// Edge `k`'s slack at the point, never less than nothing.
    fn slack(&self, k: usize) -> i128 {
        let (before, after, distance) = self.edges[k];
        self.point[after] - self.point[before] - i128::from(distance)
    }

    /// Dijkstra's search from every variable with `excess` at once, along
    /// each edge forward and along each that carries flow backward, by its
    /// slack, which is nothing backward: it stops at the first variable
    /// that lacks flow that it settles, by distance and then by index, the
    /// nearest.
    fn search(&self, excess: &[i128]) -> Searched {
        let variables = excess.len();
        let mut distance: Vec<Option<i128>> = vec![None; variables];
        let mut settled = vec![false; variables];
        let mut heap = BinaryHeap::new();
        for (v, &e) in excess.iter().enumerate() {
            if e > 0 {
                distance[v] = Some(0);
                heap.push(Reverse((0, v)));
            }
        }
        while let Some(Reverse((d, v))) = heap.pop() {
            if settled[v] {
                continue;
            }
            settled[v] = true;
            if excess[v] < 0 {
                return Searched {
                    distance,
                    nearest: Some(v),
                };
            }
            for (k, ahead, next) in self.arcs(v) {
                let slack = if ahead { self.slack(k) } else { -self.slack(k) };
                let reaches = d + slack;
                if !settled[next] && distance[next].is_none_or(|known| reaches < known) {
                    distance[next] = Some(reaches);
                    heap.push(Reverse((reaches, next)));
                }
            }
        }
        Searched {
            distance,
            nearest: None,
        }
    }

    /// The variables, by index, ascending, from which a variable that
    /// lacks flow by `excess` can be reached along the edges that can
    /// carry more, as `search` goes along them.
    fn reaching(&self, excess: &[i128]) -> Vec<usize> {
        let mut found: Vec<bool> = excess.iter().map(|&e| e < 0).collect();
        let mut queue: VecDeque<usize> = (0..excess.len()).filter(|&v| found[v]).collect();
        while let Some(v) = queue.pop_front() {
            // Forward along the edges into v, backward along those out of it
            // that carry flow.
            let forward = self.into[v].iter().map(|&k| self.edges[k].0);
            let backward = self.out[v]
                .iter()
                .filter(|&&k| self.carried[k] > 0)
                .map(|&k| self.edges[k].1);
            for u in forward.chain(backward) {
                if !found[u] {
                    found[u] = true;
                    queue.push_back(u);
                }
            }
        }
        (0..excess.len()).filter(|&v| found[v]).collect()
    }

    /// The edges that can carry more out of `v`, forward along those out of
    /// it and backward along those into it that carry flow, each its index,
    /// whether forward and the variable that it leads to, in that order.
    fn arcs(&self, v: usize) -> impl Iterator<Item = (usize, bool, usize)> + '_ {
        let forward = self.out[v].iter().map(|&k| (k, true, self.edges[k].1));
        let backward = self.into[v]
            .iter()
            .filter(|&&k| self.carried[k] > 0)
            .map(|&k| (k, false, self.edges[k].0));
        forward.chain(backward)
    }

    /// Each variable's level, the fewest edges of no slack that can carry
    /// more by which a variable with `excess` reaches it, up to the level
    /// of the nearest that lacks flow, which it gives too; None where none
    /// that lacks flow is reached (Dinic's levels).
    fn levels(&self, excess: &[i128]) -> Option<(Vec<Option<usize>>, usize)> {
        let mut level: Vec<Option<usize>> = vec![None; excess.len()];
        let mut queue: VecDeque<usize> = VecDeque::new();
        for (v, &e) in excess.iter().enumerate() {
            if e > 0 {
                level[v] = Some(0);
                queue.push_back(v);
            }
        }
        let mut last = None;
        while let Some(v) = queue.pop_front() {
            let at = level[v].expect("a queued variable has a level");
            if last.is_some_and(|last| at >= last) {
                continue;
            }
            if excess[v] < 0 {
                last = Some(at);
                continue;
            }
            for (k, _, w) in self.arcs(v) {
                if self.slack(k) == 0 && level[w].is_none() {
                    level[w] = Some(at + 1);
                    queue.push_back(w);
                }
            }
        }
        last.map(|last| (level, last))
    }

    /// Sends as much flow as the edges of no slack carry from the variables
    /// with `excess` to those that lack flow (`block`): Dinic's blocking
    /// flows, each along the paths of the fewest such edges to the nearest
    /// level of variables that lack flow, until no such path is left. Each
    /// edge that it sends along is of no slack, so the point goes on
    /// holding every edge that carries flow tight. A path sends as much as
    /// its first variable has, as its last lacks, and as each edge on it
    /// that goes backward carries; each edge out of a variable is tried in
    /// turn, from where the last try stopped, and a variable from which no
    /// path is left is passed over, so that a round's work is its paths'
    /// lengths and its edges, not the units that it sends.
    fn block(&mut self, excess: &mut [i128]) {
        let variables = excess.len();
        while let Some((level, last)) = self.levels(excess) {
            // Each variable's edges, out of it then into it, by place, and
            // the place of the next to try.
            let arcs: Vec<Vec<(usize, bool, usize)>> =
                (0..variables).map(|v| self.arcs(v).collect()).collect();
            let mut next = vec![0_usize; variables];
            let mut dead = vec![false; variables];
            for first in 0..variables {
                while excess[first] > 0 && !dead[first] {
                    let mut path: Vec<(usize, bool)> = Vec::new();
                    let mut v = first;
                    let reached = loop {
                        let at = level[v].expect("a variable on a path has a level");
                        if at == last && excess[v] < 0 {
                            break true;
                        }
                        let mut found = None;
                        while at < last && next[v] < arcs[v].len() {
                            let (k, ahead, w) = arcs[v][next[v]];
                            let open = ahead || self.carried[k] > 0;
                            if open && self.slack(k) == 0 && !dead[w] && level[w] == Some(at + 1) {
                                found = Some((k, ahead, w));
                                break;
                            }
                            next[v] += 1;
                        }
                        if let Some((k, ahead, w)) = found {
                            path.push((k, ahead));
                            v = w;
                            continue;
                        }
                        // No path is left from v.
                        dead[v] = true;
                        match path.pop() {
                            Some((k, ahead)) => {
                                let (before, after, _) = self.edges[k];
                                v = if ahead { before } else { after };
                            }
                            None => break false,
                        }
                    };
                    if !reached {
                        break;
                    }
                    let mut amount = excess[first].min(-excess[v]);
                    for &(k, ahead) in &path {
                        if !ahead {
                            amount = amount.min(self.carried[k]);
                        }
                    }
                    for &(k, ahead) in &path {
                        self.carried[k] += if ahead { amount } else { -amount };
                    }
                    excess[first] -= amount;
                    excess[v] += amount;
                }
            }
        }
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
