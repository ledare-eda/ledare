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

use std::borrow::Borrow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hash, Hasher};

use exact::{Ordered, floor_div_wide};

/// A fast non-cryptographic hasher for internal maps whose iteration order is
/// never observed.
#[derive(Default)]
struct FastHasher(u64);

impl FastHasher {
    const MIX: u64 = 0x9E37_79B9_7F4A_7C15;

    #[inline]
    fn fold(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::MIX);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            let word = u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            self.fold(word);
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            let word = u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            self.fold(u64::from(word));
            bytes = &bytes[4..];
        }
        if bytes.len() >= 2 {
            let word = u16::from_ne_bytes([bytes[0], bytes[1]]);
            self.fold(u64::from(word));
            bytes = &bytes[2..];
        }
        if let Some(&last) = bytes.first() {
            self.fold(u64::from(last));
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.fold(u64::from(i));
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.fold(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
type PairMap<V> = FastMap<(usize, usize), V>;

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
    // Each variable's class index in `classes` and its offset from the class root.
    at: FastMap<K, (usize, i128)>,
    // The differences between the classes, indexed directly by class id.
    classes: IndexedGrowing,
    // The relaxations left to `distance_once` and `grow`.
    work: usize,
}

/// The relaxations, and the entries of `Tied`'s kept paths, for each of its
/// classes, and how many more: its work between two buildings of its
/// classes, and the entries past which an edge added drops its paths.
const KEPT_PER_CLASS: usize = 64;
const KEPT_LEAST: usize = 1 << 16;

/// Union-find path compression on integer indices, returning `(root, offset_from_root)`.
fn uf_root(parent: &mut [usize], above: &mut [i128], start: usize) -> (usize, i128) {
    let mut root = start;
    let mut total = 0_i128;
    while parent[root] != root {
        total += above[root];
        root = parent[root];
    }
    let mut cur = start;
    let mut rem = total;
    while parent[cur] != root {
        let next = parent[cur];
        let step = above[cur];
        parent[cur] = root;
        above[cur] = rem;
        rem -= step;
        cur = next;
    }
    (root, total)
}

impl<K: Clone + Eq + Hash + Ord> Tied<K> {
    /// The classes of `edges`, each `(before, after, distance)`, in their
    /// order; of two edges between the same variables the same way, the
    /// later's distance counts.
    pub fn new(edges: &[(K, K, i64)]) -> Self {
        Self::from_edge_refs(edges.iter().map(|(a, b, d)| (a, b, *d)))
    }

    /// Like [`Tied::new`], borrowing keys from an iterator so callers do not
    /// have to clone every edge's variable names into a temporary slice.
    pub fn from_edge_refs<'e>(edges: impl IntoIterator<Item = (&'e K, &'e K, i64)>) -> Self
    where
        K: 'e,
    {
        let mut var_ids: FastMap<&K, usize> = FastMap::default();
        let mut var_keys: Vec<&K> = Vec::new();
        let mut edge_slot: PairMap<usize> = PairMap::default();
        let mut unique: Vec<(usize, usize, i64)> = Vec::new();
        for (a, b, d) in edges {
            let u = *var_ids.entry(a).or_insert_with(|| {
                let id = var_keys.len();
                var_keys.push(a);
                id
            });
            let v = *var_ids.entry(b).or_insert_with(|| {
                let id = var_keys.len();
                var_keys.push(b);
                id
            });
            match edge_slot.get(&(u, v)) {
                Some(&slot) => unique[slot].2 = d,
                None => {
                    edge_slot.insert((u, v), unique.len());
                    unique.push((u, v, d));
                }
            }
        }
        Self::build_from_indexed(&var_keys, &unique, &edge_slot, None)
    }

    /// The classes of `edges`, indexed into `names`, reusing feasible
    /// `potentials` already proved by [`check_or_potentials`]. Of two edges
    /// between the same variables the same way, the later's distance counts.
    pub fn from_indexed(names: &[&K], edges: &[(usize, usize, i64)], potentials: &[i128]) -> Self {
        let mut edge_slot: PairMap<usize> = PairMap::with_capacity_and_hasher(
            edges.len(),
            BuildHasherDefault::<FastHasher>::default(),
        );
        let mut unique: Vec<(usize, usize, i64)> = Vec::with_capacity(edges.len());
        for &(u, v, d) in edges {
            match edge_slot.get(&(u, v)) {
                Some(&slot) => unique[slot].2 = d,
                None => {
                    edge_slot.insert((u, v), unique.len());
                    unique.push((u, v, d));
                }
            }
        }
        Self::build_from_indexed(names, &unique, &edge_slot, Some(potentials))
    }

    fn build_from_indexed(
        names: &[&K],
        unique: &[(usize, usize, i64)],
        edge_slot: &PairMap<usize>,
        potentials: Option<&[i128]>,
    ) -> Self {
        let n = names.len();
        let mut parent: Vec<usize> = (0..n).collect();
        let mut above: Vec<i128> = vec![0; n];
        let mut seen: Vec<bool> = vec![false; n];
        for &(u, v, d) in unique {
            seen[u] = true;
            seen[v] = true;
            if u < v
                && edge_slot
                    .get(&(v, u))
                    .is_some_and(|&rev| i128::from(unique[rev].2) == -i128::from(d))
            {
                let (p, x) = uf_root(&mut parent, &mut above, u);
                let (q, y) = uf_root(&mut parent, &mut above, v);
                if p != q {
                    parent[q] = p;
                    above[q] = x + i128::from(d) - y;
                }
            }
        }
        let mut class_of_root: Vec<Option<usize>> = vec![None; n];
        let mut var_class: Vec<(usize, i128)> = vec![(0, 0); n];
        let mut class_pots: Vec<i128> = Vec::new();
        let mut num_classes = 0_usize;
        let mut at: FastMap<K, (usize, i128)> =
            FastMap::with_capacity_and_hasher(n, BuildHasherDefault::<FastHasher>::default());
        for i in 0..n {
            if !seen[i] {
                continue;
            }
            let (r, offset) = uf_root(&mut parent, &mut above, i);
            let class_id = match class_of_root[r] {
                Some(id) => id,
                None => {
                    let id = num_classes;
                    num_classes += 1;
                    class_of_root[r] = Some(id);
                    if let Some(pots) = potentials {
                        class_pots.push(pots[r]);
                    }
                    id
                }
            };
            var_class[i] = (class_id, offset);
            at.insert(names[i].clone(), (class_id, offset));
        }
        let mut classes = match potentials {
            Some(_) => IndexedGrowing::with_nodes_and_potentials(class_pots),
            None => IndexedGrowing::with_nodes(num_classes),
        };
        for &(u, v, d) in unique {
            let (p, x) = var_class[u];
            let (q, y) = var_class[v];
            if p != q {
                classes.insert_initial_edge(p, q, x + i128::from(d) - y);
            }
        }
        let work = KEPT_PER_CLASS * classes.len() + KEPT_LEAST;
        Tied { at, classes, work }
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
    pub fn grow<Q>(&mut self, a: &Q, b: &Q, distance: i64) -> bool
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ToOwned<Owned = K> + ?Sized,
    {
        let (p, x) = match self.at.get(a) {
            Some(&found) => found,
            None => {
                let id = self.classes.add_node();
                self.at.insert(a.to_owned(), (id, 0));
                (id, 0)
            }
        };
        let (q, y) = match self.at.get(b) {
            Some(&found) => found,
            None => {
                let id = self.classes.add_node();
                self.at.insert(b.to_owned(), (id, 0));
                (id, 0)
            }
        };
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

    /// The longest path from `before` to `after`, by the paths between
    /// their classes from `before`'s; or, where `after` is an anchor (the
    /// origin or a row's offset, which `Constraints::distance` tells by
    /// their names), into `after`'s class from all of them at once. None
    /// where none reaches it.
    pub fn distance<Q>(&mut self, before: &Q, after: &Q, anchor: bool) -> Option<i128>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        if before == after {
            return Some(0);
        }
        let &(p, x) = self.at.get(before)?;
        let &(q, y) = self.at.get(after)?;
        if p == q {
            return Some(y - x);
        }
        self.classes
            .distance(p, q, anchor)
            .map(|found| found - x + y)
    }

    /// `distance`, by a path kept where one gives it, and else by a path
    /// found and not kept (`distance_once`): a caller that asks once, as
    /// `Constraints::add` asks the path back across each edge, keeps no
    /// path that it won't ask again. None where the search takes more
    /// relaxations than its work has left, which its caller takes as not
    /// knowing, and finds the classes again.
    pub fn distance_once<Q>(&mut self, before: &Q, after: &Q, anchor: bool) -> Option<Option<i128>>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        if before == after {
            return Some(Some(0));
        }
        let (Some(&(p, x)), Some(&(q, y))) = (self.at.get(before), self.at.get(after)) else {
            return Some(None);
        };
        if p == q {
            return Some(Some(y - x));
        }
        self.classes
            .distance_once(p, q, anchor, &mut self.work)
            .map(|found| found.map(|found| found - x + y))
    }
}

/// Compact open-addressed map from class index to exact longest-path length
/// (`PathMap`): stores `u32` keys and `i64` values in parallel arrays when
/// every entry fits, promoting seamlessly to `usize`/`i128` whenever any key
/// or value exceeds those bounds. Never exposes iteration order.
#[derive(Clone, Debug)]
enum PathMap {
    Narrow {
        keys: Vec<u32>,
        vals: Vec<i64>,
        len: usize,
        shift: u32,
        mask: usize,
    },
    Wide {
        keys: Vec<usize>,
        vals: Vec<i128>,
        len: usize,
        shift: u32,
        mask: usize,
    },
}

impl PathMap {
    #[inline]
    fn slot(key: usize, shift: u32) -> usize {
        ((key as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize
    }

    fn cap_for(expected: usize) -> usize {
        expected
            .saturating_mul(10)
            .div_ceil(7)
            .max(4)
            .next_power_of_two()
    }

    fn new_narrow(cap: usize) -> Self {
        let cap = cap.max(4).next_power_of_two();
        PathMap::Narrow {
            keys: vec![u32::MAX; cap],
            vals: vec![0; cap],
            len: 0,
            shift: 64 - cap.trailing_zeros(),
            mask: cap - 1,
        }
    }

    fn new_wide(cap: usize) -> Self {
        let cap = cap.max(4).next_power_of_two();
        PathMap::Wide {
            keys: vec![usize::MAX; cap],
            vals: vec![0; cap],
            len: 0,
            shift: 64 - cap.trailing_zeros(),
            mask: cap - 1,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        match self {
            PathMap::Narrow { len, .. } | PathMap::Wide { len, .. } => *len,
        }
    }

    #[inline]
    fn get(&self, key: usize) -> Option<i128> {
        match self {
            PathMap::Narrow {
                keys,
                vals,
                shift,
                mask,
                ..
            } => {
                if key >= u32::MAX as usize {
                    return None;
                }
                let target = key as u32;
                let mut idx = Self::slot(key, *shift);
                loop {
                    let k = keys[idx];
                    if k == target {
                        return Some(i128::from(vals[idx]));
                    }
                    if k == u32::MAX {
                        return None;
                    }
                    idx = (idx + 1) & *mask;
                }
            }
            PathMap::Wide {
                keys,
                vals,
                shift,
                mask,
                ..
            } => {
                let mut idx = Self::slot(key, *shift);
                loop {
                    let k = keys[idx];
                    if k == key {
                        return Some(vals[idx]);
                    }
                    if k == usize::MAX {
                        return None;
                    }
                    idx = (idx + 1) & *mask;
                }
            }
        }
    }

    fn promote_to_wide(&mut self) {
        let PathMap::Narrow { keys, vals, .. } = self else {
            return;
        };
        let mut wide = Self::new_wide(keys.len());
        for (&k, &v) in keys.iter().zip(vals.iter()) {
            if k != u32::MAX {
                wide.insert_wide_no_grow(k as usize, i128::from(v));
            }
        }
        *self = wide;
    }

    fn insert_wide_no_grow(&mut self, key: usize, val: i128) {
        let PathMap::Wide {
            keys,
            vals,
            len,
            shift,
            mask,
        } = self
        else {
            unreachable!();
        };
        let mut idx = Self::slot(key, *shift);
        loop {
            let k = keys[idx];
            if k == key {
                vals[idx] = val;
                return;
            }
            if k == usize::MAX {
                keys[idx] = key;
                vals[idx] = val;
                *len += 1;
                return;
            }
            idx = (idx + 1) & *mask;
        }
    }

    fn insert_narrow_no_grow(&mut self, key: u32, val: i64) {
        let PathMap::Narrow {
            keys,
            vals,
            len,
            shift,
            mask,
        } = self
        else {
            unreachable!();
        };
        let mut idx = Self::slot(key as usize, *shift);
        loop {
            let k = keys[idx];
            if k == key {
                vals[idx] = val;
                return;
            }
            if k == u32::MAX {
                keys[idx] = key;
                vals[idx] = val;
                *len += 1;
                return;
            }
            idx = (idx + 1) & *mask;
        }
    }

    fn grow_table(&mut self) {
        match self {
            PathMap::Narrow { keys, vals, .. } => {
                let mut next = Self::new_narrow(keys.len() * 2);
                for (&k, &v) in keys.iter().zip(vals.iter()) {
                    if k != u32::MAX {
                        next.insert_narrow_no_grow(k, v);
                    }
                }
                *self = next;
            }
            PathMap::Wide { keys, vals, .. } => {
                let mut next = Self::new_wide(keys.len() * 2);
                for (&k, &v) in keys.iter().zip(vals.iter()) {
                    if k != usize::MAX {
                        next.insert_wide_no_grow(k, v);
                    }
                }
                *self = next;
            }
        }
    }

    #[inline]
    fn insert(&mut self, key: usize, val: i128) {
        match self {
            PathMap::Narrow { keys, len, .. } => {
                let Ok(val64) = i64::try_from(val) else {
                    self.promote_to_wide();
                    self.insert(key, val);
                    return;
                };
                if key >= u32::MAX as usize {
                    self.promote_to_wide();
                    self.insert(key, val);
                    return;
                }
                if (*len + 1) * 10 > keys.len() * 7 {
                    self.grow_table();
                }
                self.insert_narrow_no_grow(key as u32, val64);
            }
            PathMap::Wide { keys, len, .. } => {
                if (*len + 1) * 10 > keys.len() * 7 {
                    self.grow_table();
                }
                self.insert_wide_no_grow(key, val);
            }
        }
    }

    /// Builds a `PathMap` directly from the unique nodes reached by
    /// [`reached_dijkstra`], skipping per-entry duplicate and load checks.
    fn from_dijkstra(
        reached: &[usize],
        dist: &[i128],
        pot: &[i128],
        p_start: i128,
        forward: bool,
    ) -> Self {
        let cap = Self::cap_for(reached.len());
        let shift = 64 - cap.trailing_zeros();
        let mask = cap - 1;
        if pot.len() < u32::MAX as usize {
            let mut keys = vec![u32::MAX; cap];
            let mut vals = vec![0_i64; cap];
            let mut count = 0_usize;
            for (pos, &at) in reached.iter().enumerate() {
                let d = dist[at];
                let length = if forward {
                    (pot[at] - p_start) - d
                } else {
                    (p_start - pot[at]) - d
                };
                if let Ok(v64) = i64::try_from(length) {
                    let mut idx = Self::slot(at, shift);
                    while keys[idx] != u32::MAX {
                        idx = (idx + 1) & mask;
                    }
                    keys[idx] = at as u32;
                    vals[idx] = v64;
                    count += 1;
                } else {
                    let mut wide = PathMap::Narrow {
                        keys,
                        vals,
                        len: count,
                        shift,
                        mask,
                    };
                    wide.promote_to_wide();
                    wide.insert_wide_no_grow(at, length);
                    for &rest in &reached[pos + 1..] {
                        let rd = dist[rest];
                        let rlen = if forward {
                            (pot[rest] - p_start) - rd
                        } else {
                            (p_start - pot[rest]) - rd
                        };
                        wide.insert_wide_no_grow(rest, rlen);
                    }
                    return wide;
                }
            }
            PathMap::Narrow {
                keys,
                vals,
                len: count,
                shift,
                mask,
            }
        } else {
            let mut wide = Self::new_wide(cap);
            for &at in reached {
                let d = dist[at];
                let length = if forward {
                    (pot[at] - p_start) - d
                } else {
                    (p_start - pot[at]) - d
                };
                wide.insert_wide_no_grow(at, length);
            }
            wide
        }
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
    index: FastMap<K, usize>,
    inner: IndexedGrowing,
}

/// Dense integer-indexed core of [`Growing`] and [`Tied`], maintaining
/// Johnson feasible potentials `pot` (`pot[after] - pot[before] >= weight`)
/// so every longest-path search (`reached_dijkstra`) and kept-path growth
/// (`lengthen_dijkstra`) runs with non-negative reduced costs and settles
/// each node at most once.
#[derive(Clone, Debug, Default)]
struct IndexedGrowing {
    // Each variable's edges, out of it and into it, each the other
    // variable's index and the distance.
    out: Vec<Vec<(usize, i128)>>,
    into: Vec<Vec<(usize, i128)>>,
    // Where each edge, by its two variables' indices, stands in its two
    // variables' lists.
    places: PairMap<(usize, usize)>,
    // Feasible potentials: when `pot_ready`, `pot[a] - pot[b] >= d` for every
    // edge `(b -> a, d)`.
    pot: Vec<i128>,
    pot_ready: bool,
    // The longest paths from each variable asked about, by the variable
    // that each reaches; and into each anchor, by the variable that each
    // leaves.
    from: Kept,
    to: Kept,
    // What a search keeps of each variable as it goes, by its index, left
    // empty between searches.
    scratch: Scratch,
}

/// The paths that `IndexedGrowing` keeps, each by the index of the variable
/// that it leads from or into (`Kept`): found by that index, without hashing
/// or searching a tree, and grown in the order kept, with the entries that
/// they hold counted as they change.
#[derive(Clone, Debug, Default)]
struct Kept {
    // Each variable's path, by its index, where one is kept.
    paths: Vec<Option<PathMap>>,
    // The variables whose paths are kept, in the order kept.
    kept: Vec<usize>,
    // How many entries they hold.
    entries: usize,
}

impl Kept {
    /// The path kept of the variable `at`, if any.
    #[inline]
    fn get(&self, at: usize) -> Option<&PathMap> {
        self.paths.get(at)?.as_ref()
    }

    /// `paths` kept as the variable `at`'s, which has none.
    fn keep(&mut self, at: usize, paths: PathMap) {
        if self.paths.len() <= at {
            self.paths.resize(at + 1, None);
        }
        self.entries += paths.len();
        self.kept.push(at);
        self.paths[at] = Some(paths);
    }

    /// How many paths it keeps (`len`).
    #[inline]
    fn len(&self) -> usize {
        self.kept.len()
    }

    /// Each path kept grown by the edges `changed` along `edges`, in the
    /// order kept, in at most `work` relaxations in all; false where they
    /// take more.
    fn lengthen(
        &mut self,
        changed: &[(usize, usize, i128)],
        edges: &[Vec<(usize, i128)>],
        pot: &[i128],
        forward: bool,
        scratch: &mut Scratch,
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
            let held = lengthen_dijkstra(at, path, changed, edges, pot, forward, scratch, work);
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

/// Reusable generation-stamped scratch buffers for Dijkstra searches and
/// potential updates, avoiding per-search array clearing.
#[derive(Clone, Debug, Default)]
struct Scratch {
    dist: Vec<i128>,
    state: Vec<u32>,
    epoch: u32,
    reached: Vec<usize>,
    zero_stack: Vec<usize>,
    heap: BinaryHeap<Reverse<(i128, usize)>>,
}

impl Scratch {
    fn begin(&mut self, n: usize) -> (u32, u32) {
        if self.dist.len() < n {
            self.dist.resize(n, 0);
            self.state.resize(n, 0);
        }
        if self.epoch >= u32::MAX - 2 {
            self.state.fill(0);
            self.epoch = 0;
        }
        self.epoch += 2;
        self.reached.clear();
        self.zero_stack.clear();
        self.heap.clear();
        (self.epoch - 1, self.epoch)
    }
}

impl IndexedGrowing {
    fn with_nodes(n: usize) -> Self {
        IndexedGrowing {
            out: vec![Vec::new(); n],
            into: vec![Vec::new(); n],
            places: PairMap::default(),
            pot: vec![0; n],
            pot_ready: false,
            from: Kept::default(),
            to: Kept::default(),
            scratch: Scratch::default(),
        }
    }

    fn with_nodes_and_potentials(pot: Vec<i128>) -> Self {
        let n = pot.len();
        IndexedGrowing {
            out: vec![Vec::new(); n],
            into: vec![Vec::new(); n],
            places: PairMap::default(),
            pot,
            pot_ready: true,
            from: Kept::default(),
            to: Kept::default(),
            scratch: Scratch::default(),
        }
    }

    fn add_node(&mut self) -> usize {
        let id = self.out.len();
        self.out.push(Vec::new());
        self.into.push(Vec::new());
        self.pot.push(0);
        id
    }

    /// Inserts an initial edge `(b -> a, distance)` during construction (when
    /// no paths are kept and any precomputed `pot` already satisfies it).
    fn insert_initial_edge(&mut self, b: usize, a: usize, distance: i128) {
        debug_assert!(!self.pot_ready || self.pot[a] - self.pot[b] >= distance);
        match self.places.get(&(b, a)) {
            Some(&(o, _)) if self.out[b][o].1 >= distance => {}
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
    }

    /// Computes feasible potentials `pot` from scratch if not yet ready.
    fn ensure_potentials(&mut self) {
        if self.pot_ready {
            return;
        }
        self.pot = feasible_potentials(&self.out);
        self.pot_ready = true;
    }

    /// Updates feasible potentials `pot` before inserting or strengthening
    /// edge `(b -> a, w)` so `pot[a] - pot[b] >= w` and all existing edges
    /// keep non-negative reduced costs. Panics if `(b -> a, w)` would close a
    /// positive cycle.
    fn update_potential(&mut self, b: usize, a: usize, w: i128) {
        let delta = (self.pot[b] + w) - self.pot[a];
        if delta <= 0 {
            return;
        }
        assert!(
            a != b,
            "no cycle of differences that adds up to more than nothing, as checked"
        );
        let (reached_mark, settled_mark) = self.scratch.begin(self.out.len());
        let Scratch {
            dist,
            state,
            reached,
            zero_stack,
            heap,
            ..
        } = &mut self.scratch;
        state[a] = reached_mark;
        dist[a] = 0;
        reached.push(a);
        zero_stack.push(a);
        let mut cur_d = 0_i128;
        loop {
            let u = if let Some(u) = zero_stack.pop() {
                u
            } else {
                match heap.pop() {
                    Some(Reverse((d, u))) => {
                        if d >= delta {
                            break;
                        }
                        if state[u] == settled_mark {
                            continue;
                        }
                        cur_d = d;
                        u
                    }
                    None => break,
                }
            };
            if state[u] == settled_mark {
                continue;
            }
            state[u] = settled_mark;
            assert!(
                u != b,
                "no cycle of differences that adds up to more than nothing, as checked"
            );
            let pu = self.pot[u];
            for &(v, ew) in &self.out[u] {
                let s = state[v];
                if s == settled_mark {
                    continue;
                }
                let rc = (self.pot[v] - pu) - ew;
                debug_assert!(rc >= 0);
                let nd = cur_d + rc;
                if nd < delta {
                    let improved = if s != reached_mark {
                        state[v] = reached_mark;
                        reached.push(v);
                        true
                    } else {
                        nd < dist[v]
                    };
                    if improved {
                        dist[v] = nd;
                        if rc == 0 {
                            zero_stack.push(v);
                        } else {
                            heap.push(Reverse((nd, v)));
                        }
                    }
                }
            }
        }
        for &x in reached.iter() {
            self.pot[x] += delta - dist[x];
        }
    }

    fn grow_wide(
        &mut self,
        edges: impl IntoIterator<Item = (usize, usize, i128)>,
        work: &mut usize,
    ) -> bool {
        let mut grown: Vec<(usize, usize, i128)> = Vec::new();
        for (b, a, distance) in edges {
            if let Some(&(o, _)) = self.places.get(&(b, a))
                && self.out[b][o].1 >= distance
            {
                continue;
            }
            if self.pot_ready {
                self.update_potential(b, a, distance);
            }
            match self.places.get(&(b, a)) {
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
                if self.from.len() + self.to.len() == 0 {
                    true
                } else {
                    debug_assert!(self.pot_ready);
                    let mut ok = true;
                    if self.from.len() > 0 {
                        ok = self.from.lengthen(
                            &grown,
                            &self.out,
                            &self.pot,
                            true,
                            &mut self.scratch,
                            work,
                        );
                    }
                    if ok && self.to.len() > 0 {
                        let back: Vec<_> = grown.iter().map(|&(b, a, d)| (a, b, d)).collect();
                        ok = self.to.lengthen(
                            &back,
                            &self.into,
                            &self.pot,
                            false,
                            &mut self.scratch,
                            work,
                        );
                    }
                    ok
                }
            }
        };
        if !held {
            self.forget();
        }
        held
    }

    fn distance(&mut self, b: usize, a: usize, anchor: bool) -> Option<i128> {
        let (start, end, forward) = if anchor { (a, b, false) } else { (b, a, true) };
        let missing = if anchor {
            self.to.get(start).is_none()
        } else {
            self.from.get(start).is_none()
        };
        if missing {
            self.ensure_potentials();
            let edges = if forward { &self.out } else { &self.into };
            let found = reached_dijkstra(start, edges, &self.pot, forward, &mut self.scratch);
            if anchor {
                self.to.keep(start, found);
            } else {
                self.from.keep(start, found);
            }
        }
        let kept = if anchor { &self.to } else { &self.from };
        kept.get(start).and_then(|paths| paths.get(end))
    }

    fn distance_once(
        &mut self,
        b: usize,
        a: usize,
        anchor: bool,
        work: &mut usize,
    ) -> Option<Option<i128>> {
        if let Some(paths) = self.from.get(b) {
            return Some(paths.get(a));
        }
        if let Some(paths) = self.to.get(a) {
            return Some(paths.get(b));
        }
        self.ensure_potentials();
        let (start, target, forward, edges) = if anchor {
            (a, b, false, &self.into)
        } else {
            (b, a, true, &self.out)
        };
        reached_dijkstra_target(
            start,
            target,
            edges,
            &self.pot,
            forward,
            &mut self.scratch,
            work,
        )
    }

    /// How many entries the paths kept hold (`kept`).
    fn kept(&self) -> usize {
        self.from.entries + self.to.entries
    }

    /// How many variables it indexes (`len`).
    fn len(&self) -> usize {
        self.out.len()
    }

    /// Every path kept dropped (`forget`), each found again as asked.
    fn forget(&mut self) {
        self.from.clear();
        self.to.clear();
    }
}

impl<K: Clone + Eq + Hash> Growing<K> {
    /// The differences `edges`, each `(before, after, distance)`, as
    /// `grow` adds them.
    pub fn new<'e>(edges: impl IntoIterator<Item = (&'e K, &'e K, i64)>) -> Self
    where
        K: 'e,
    {
        let mut growing = Growing {
            index: FastMap::default(),
            inner: IndexedGrowing::default(),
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
        let indexed: Vec<(usize, usize, i128)> = edges
            .into_iter()
            .map(|(b, a, d)| (self.at(b), self.at(a), i128::from(d)))
            .collect();
        let mut unbounded = usize::MAX;
        self.inner.grow_wide(indexed, &mut unbounded);
    }

    /// The longest path from `before` to `after`, as `Tied::distance`
    /// gives it: by the paths from `before`, or, where `after` is an
    /// anchor, by the paths into `after` from all of them at once, which
    /// it keeps from then on. None where none reaches it.
    pub fn distance<Q>(&mut self, before: &Q, after: &Q, anchor: bool) -> Option<i128>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        let (Some(&b), Some(&a)) = (self.index.get(before), self.index.get(after)) else {
            // A variable of no edge reaches itself alone.
            return (before == after).then_some(0);
        };
        self.inner.distance(b, a, anchor)
    }

    /// `name`'s index, a new one, without edges, where it has none.
    fn at(&mut self, name: &K) -> usize {
        if let Some(&i) = self.index.get(name) {
            return i;
        }
        let i = self.inner.add_node();
        self.index.insert(name.clone(), i);
        i
    }
}

/// Longest paths from `start` along `edges` using Johnson feasible potentials
/// `pot` and a 0-slack-first Dijkstra search, settling each reachable node at
/// most once.
fn reached_dijkstra(
    start: usize,
    edges: &[Vec<(usize, i128)>],
    pot: &[i128],
    forward: bool,
    scratch: &mut Scratch,
) -> PathMap {
    let (reached_mark, settled_mark) = scratch.begin(edges.len());
    let Scratch {
        dist,
        state,
        reached,
        zero_stack,
        heap,
        ..
    } = scratch;
    state[start] = reached_mark;
    dist[start] = 0;
    reached.push(start);
    zero_stack.push(start);
    let mut cur_d = 0_i128;
    loop {
        let u = if let Some(u) = zero_stack.pop() {
            u
        } else {
            match heap.pop() {
                Some(Reverse((d, u))) => {
                    if state[u] == settled_mark {
                        continue;
                    }
                    cur_d = d;
                    u
                }
                None => break,
            }
        };
        if state[u] == settled_mark {
            continue;
        }
        state[u] = settled_mark;
        let pu = pot[u];
        for &(v, w) in &edges[u] {
            let s = state[v];
            if s == settled_mark {
                continue;
            }
            let rc = if forward {
                (pot[v] - pu) - w
            } else {
                (pu - pot[v]) - w
            };
            debug_assert!(rc >= 0);
            let nd = cur_d + rc;
            let improved = if s != reached_mark {
                state[v] = reached_mark;
                reached.push(v);
                true
            } else {
                nd < dist[v]
            };
            if improved {
                dist[v] = nd;
                if rc == 0 {
                    zero_stack.push(v);
                } else {
                    heap.push(Reverse((nd, v)));
                }
            }
        }
    }
    PathMap::from_dijkstra(reached, dist, pot, pot[start], forward)
}

/// Single-target longest path from `start` to `target` along `edges` using
/// Johnson feasible potentials `pot`, stopping as soon as `target` is settled
/// or `work` runs out. Returns `None` if `work` is exhausted, else
/// `Some(longest_path)`.
fn reached_dijkstra_target(
    start: usize,
    target: usize,
    edges: &[Vec<(usize, i128)>],
    pot: &[i128],
    forward: bool,
    scratch: &mut Scratch,
    work: &mut usize,
) -> Option<Option<i128>> {
    let (reached_mark, settled_mark) = scratch.begin(edges.len());
    let Scratch {
        dist,
        state,
        zero_stack,
        heap,
        ..
    } = scratch;
    state[start] = reached_mark;
    dist[start] = 0;
    zero_stack.push(start);
    let mut cur_d = 0_i128;
    loop {
        let u = if let Some(u) = zero_stack.pop() {
            u
        } else {
            match heap.pop() {
                Some(Reverse((d, u))) => {
                    if state[u] == settled_mark {
                        continue;
                    }
                    cur_d = d;
                    u
                }
                None => break,
            }
        };
        if state[u] == settled_mark {
            continue;
        }
        state[u] = settled_mark;
        if u == target {
            let p_start = pot[start];
            let length = if forward {
                (pot[target] - p_start) - cur_d
            } else {
                (p_start - pot[target]) - cur_d
            };
            return Some(Some(length));
        }
        let pu = pot[u];
        for &(v, w) in &edges[u] {
            *work = work.checked_sub(1)?;
            let s = state[v];
            if s == settled_mark {
                continue;
            }
            let rc = if forward {
                (pot[v] - pu) - w
            } else {
                (pu - pot[v]) - w
            };
            debug_assert!(rc >= 0);
            let nd = cur_d + rc;
            let improved = if s != reached_mark {
                state[v] = reached_mark;
                true
            } else {
                nd < dist[v]
            };
            if improved {
                dist[v] = nd;
                if rc == 0 {
                    zero_stack.push(v);
                } else {
                    heap.push(Reverse((nd, v)));
                }
            }
        }
    }
    Some(None)
}

/// Grows `paths`, the longest paths from `start` along `edges`, by `changed`
/// using Johnson feasible potentials `pot`: returns immediately if no changed
/// edge lengthens `paths`, and otherwise propagates improvements in reduced-
/// cost order so each affected node is settled at most once.
#[allow(clippy::too_many_arguments)]
fn lengthen_dijkstra(
    start: usize,
    paths: &mut PathMap,
    changed: &[(usize, usize, i128)],
    edges: &[Vec<(usize, i128)>],
    pot: &[i128],
    forward: bool,
    scratch: &mut Scratch,
    work: &mut usize,
) -> bool {
    let mut any = false;
    for &(before, after, distance) in changed {
        if let Some(base) = paths.get(before) {
            let length = base + distance;
            if paths.get(after).is_none_or(|known| known < length) {
                any = true;
                break;
            }
        }
    }
    if !any {
        return true;
    }
    let (reached_mark, settled_mark) = scratch.begin(edges.len());
    let Scratch {
        dist,
        state,
        zero_stack,
        heap,
        ..
    } = scratch;
    let p_start = pot[start];
    for &(before, after, distance) in changed {
        let Some(base) = paths.get(before) else {
            continue;
        };
        let length = base + distance;
        if paths.get(after).is_none_or(|known| known < length) {
            paths.insert(after, length);
            let d = if forward {
                (pot[after] - p_start) - length
            } else {
                (p_start - pot[after]) - length
            };
            debug_assert!(d >= 0);
            let s = state[after];
            if s != reached_mark || d < dist[after] {
                state[after] = reached_mark;
                dist[after] = d;
                heap.push(Reverse((d, after)));
            }
        }
    }
    let mut cur_d = 0_i128;
    loop {
        let u = if let Some(u) = zero_stack.pop() {
            u
        } else {
            match heap.pop() {
                Some(Reverse((d, u))) => {
                    if state[u] == settled_mark {
                        continue;
                    }
                    cur_d = d;
                    u
                }
                None => break,
            }
        };
        if state[u] == settled_mark {
            continue;
        }
        state[u] = settled_mark;
        let pu = pot[u];
        let base = if forward {
            (pu - p_start) - cur_d
        } else {
            (p_start - pu) - cur_d
        };
        for &(v, w) in &edges[u] {
            let Some(left) = work.checked_sub(1) else {
                return false;
            };
            *work = left;
            let s = state[v];
            if s == settled_mark {
                continue;
            }
            let length = base + w;
            if paths.get(v).is_none_or(|known| known < length) {
                paths.insert(v, length);
                let rc = if forward {
                    (pot[v] - pu) - w
                } else {
                    (pu - pot[v]) - w
                };
                debug_assert!(rc >= 0);
                let nd = cur_d + rc;
                if s != reached_mark || nd < dist[v] {
                    state[v] = reached_mark;
                    dist[v] = nd;
                    if rc == 0 {
                        zero_stack.push(v);
                    } else {
                        heap.push(Reverse((nd, v)));
                    }
                }
            }
        }
    }
    true
}

/// Computes feasible potentials `pot` starting from all zeros (`pot[after] -
/// pot[before] >= distance` for every edge in `edges`), panicking past
/// Bellman-Ford's bound if a positive cycle exists.
fn feasible_potentials(edges: &[Vec<(usize, i128)>]) -> Vec<i128> {
    let n = edges.len();
    let mut pot = vec![0_i128; n];
    if n == 0 {
        return pot;
    }
    let mut queue: VecDeque<usize> = (0..n).collect();
    let mut queued = vec![true; n];
    let mut left = n.saturating_mul(n).saturating_add(n);
    while let Some(before) = queue.pop_front() {
        left = left
            .checked_sub(1)
            .expect("no cycle of differences that adds up to more than nothing, as checked");
        queued[before] = false;
        let base = pot[before];
        for &(after, distance) in &edges[before] {
            let length = base + distance;
            if pot[after] < length {
                pot[after] = length;
                if !queued[after] {
                    queued[after] = true;
                    queue.push_back(after);
                }
            }
        }
    }
    pot
}

/// SPFA longest paths from `start`, used by [`least_holding`] where a positive
/// cycle must panic once the queue passes Bellman-Ford's bound.
fn reached_spfa(start: usize, edges: &[Vec<(usize, i128)>]) -> Vec<Option<i128>> {
    let mut lengths: Vec<Option<i128>> = vec![None; edges.len()];
    let mut queued: Vec<bool> = vec![false; edges.len()];
    lengths[start] = Some(0);
    let mut queue = VecDeque::from([start]);
    queued[start] = true;
    let mut left = edges
        .len()
        .saturating_mul(edges.len())
        .saturating_add(edges.len());
    while let Some(before) = queue.pop_front() {
        left = left
            .checked_sub(1)
            .expect("no cycle of differences that adds up to more than nothing, as checked");
        queued[before] = false;
        let base = lengths[before].expect("a queued variable has a path");
        for &(after, distance) in &edges[before] {
            let length = base + distance;
            if lengths[after].is_none_or(|known| known < length) {
                lengths[after] = Some(length);
                if !queued[after] {
                    queued[after] = true;
                    queue.push_back(after);
                }
            }
        }
    }
    lengths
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
    reached_spfa(zero, &adjacency)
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
        let point = feasible_potentials(&adjacency);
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

/// A pass's values as it started and the edges that it relaxed.
type Pass = (Vec<i128>, Vec<usize>);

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
    checked_potentials(variables, edges, zero).0.err()
}

/// Like [`positive_cycle`], returning the feasible potentials `values` (where
/// `values[after] - values[before] >= distance` for every edge) when no
/// positive cycle exists, or the cycle when one does.
pub fn check_or_potentials(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
) -> Result<Vec<i128>, Cycle> {
    checked_potentials(variables, edges, zero).0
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
#[cfg(test)]
fn checked(variables: usize, edges: &[(usize, usize, i64)], zero: usize) -> (Option<Cycle>, Run) {
    let (res, run) = checked_potentials(variables, edges, zero);
    (res.err(), run)
}

/// [`check_or_potentials`]'s result, and what its run did.
fn checked_potentials(
    variables: usize,
    edges: &[(usize, usize, i64)],
    zero: usize,
) -> (Result<Vec<i128>, Cycle>, Run) {
    let mut run = Run::default();
    let passes = variables;
    let mut values = vec![0_i128; passes];
    let mut parents = vec![None; passes];
    let mut last = zero;
    let mut history: VecDeque<Pass> = VecDeque::with_capacity(3 * PERIOD + 1);
    let mut settled: Option<usize> = None;
    // The periods whose passes repeat but some margin of which changes its
    // sign before the last pass, each with the pass at which the first
    // does (`period`).
    let mut waiting: Ordered<usize, i128> = Ordered::new();
    for p in 0..passes {
        run.passes += 1;
        let (start, mut relaxed) = if history.len() == 3 * PERIOD {
            let (mut s, mut r) = history.pop_front().expect("full history");
            s.copy_from_slice(&values);
            r.clear();
            (s, r)
        } else {
            (values.clone(), Vec::new())
        };
        for (k, &(before, after, distance)) in edges.iter().enumerate() {
            let margin = values[before] + i128::from(distance) - values[after];
            if margin > 0 {
                values[after] += margin;
                parents[after] = Some(k);
                last = after;
                relaxed.push(k);
            }
        }
        if relaxed.is_empty() {
            return (Ok(values), run);
        }
        if settled == Some(p) {
            break;
        }
        history.push_back((start, relaxed));
        if settled.is_none() {
            let found = period(&history, edges, passes, p, &mut waiting, &mut run.waited);
            if found > 0 {
                let stop = p + (passes - 1 - p) % found;
                settled = Some(stop);
                if stop == p {
                    break;
                }
            }
        }
    }
    (Err((parents, last)), run)
}

/// Replays one Bellman-Ford pass from `start` over `edges`, returning each
/// edge's margin as seen during that pass.
fn replay_margins(start: &[i128], edges: &[(usize, usize, i64)]) -> Vec<i128> {
    let mut values = start.to_vec();
    let mut margins = Vec::with_capacity(edges.len());
    for &(before, after, distance) in edges {
        let margin = values[before] + i128::from(distance) - values[after];
        margins.push(margin);
        if margin > 0 {
            values[after] += margin;
        }
    }
    margins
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
    history: &VecDeque<Pass>,
    edges: &[(usize, usize, i64)],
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
        let base = history.len() - 3 * period;
        if (0..period).any(|i| {
            history[base + i].1 != history[base + i + period].1
                || history[base + i].1 != history[base + i + 2 * period].1
        }) {
            continue;
        }
        if (0..period).any(|i| {
            history[base + i]
                .0
                .iter()
                .zip(&history[base + i + period].0)
                .zip(&history[base + i + 2 * period].0)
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
            let now = replay_margins(&history[base + i + 2 * period].0, edges);
            let then = replay_margins(&history[base + i + period].0, edges);
            for (&m, &n) in now.iter().zip(&then) {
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
