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
use std::collections::hash_map::RandomState;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasher, Hash};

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

/// Result of a budgeted single-target longest-path query
/// ([`Tied::distance_once`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistanceOnce {
    /// A path from `before` to `after` exists with this longest length.
    Found(i128),
    /// Proven unreachable within the work budget: no path leads from `before`
    /// to `after`.
    Unreachable,
    /// The search exhausted the remaining work budget before completing.
    BudgetExhausted,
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
/// A variable's location in [`Tied`]: either directly in a core equality class
/// held in `classes`, or in a degree-1 leaf class attached to a single core
/// class (promoted into `classes` on demand if `grow` connects it elsewhere).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeRef {
    Core(usize),
    Leaf(usize),
}

/// State of a two-sided bounded degree-1 leaf class factored out of
/// [`Tied::classes`] (e.g. a `$pad.*` or `$room.*` coordinate bounded on both
/// sides against a single core via coordinate).
#[derive(Clone, Copy, Debug)]
enum LeafState {
    Attached {
        parent: usize,
        from_parent: i128,
        to_parent: i128,
    },
    Promoted(usize),
}

#[derive(Clone, Debug)]
pub struct Tied<K> {
    // Each variable's class reference (core or factored degree-1 leaf) and its
    // offset from the class root.
    at: HashMap<K, (NodeRef, i128)>,
    // Factored two-sided degree-1 leaf classes.
    leaves: Vec<LeafState>,
    // The differences between the core classes, indexed directly by class id.
    classes: IndexedGrowing,
    // The relaxations left to `distance_once` and `grow` (including potential
    // repair).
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
        let mut var_ids: HashMap<&K, usize> = HashMap::new();
        let mut var_keys: Vec<&K> = Vec::new();
        let mut edge_slot: HashMap<(usize, usize), usize> = HashMap::new();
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
        let mut edge_slot: HashMap<(usize, usize), usize> = HashMap::with_capacity(edges.len());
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
        edge_slot: &HashMap<(usize, usize), usize>,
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
        }
        // Deduplicate inter-class edges (keeping the tightest weight per
        // directed pair) so degree-1 leaf classes attached to a single core
        // class (e.g. `$pad.*` / `$room.*` bounds on a via coordinate) can be
        // factored out of `IndexedGrowing`. Since no positive cycle exists, a
        // longest path between distinct non-leaf classes never detours through
        // a degree-1 leaf, and queries from/to any leaf collapse onto its
        // parent's cached paths.
        let mut inter_slot: HashMap<(usize, usize), usize> = HashMap::new();
        let mut inter_edges: Vec<(usize, usize, i128)> = Vec::new();
        for &(u, v, d) in unique {
            let (p, x) = var_class[u];
            let (q, y) = var_class[v];
            if p == q {
                continue;
            }
            let w = x + i128::from(d) - y;
            match inter_slot.get(&(p, q)) {
                Some(&slot) => {
                    if w > inter_edges[slot].2 {
                        inter_edges[slot].2 = w;
                    }
                }
                None => {
                    inter_slot.insert((p, q), inter_edges.len());
                    inter_edges.push((p, q, w));
                }
            }
        }
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Neighbor {
            None,
            One(usize),
            Many,
        }
        let mut nbr = vec![Neighbor::None; num_classes];
        let mut has_in = vec![false; num_classes];
        let mut has_out = vec![false; num_classes];
        let mut add_nbr = |a: usize, b: usize| {
            nbr[a] = match nbr[a] {
                Neighbor::None => Neighbor::One(b),
                Neighbor::One(prev) if prev == b => Neighbor::One(b),
                _ => Neighbor::Many,
            };
        };
        for &(p, q, _) in &inter_edges {
            add_nbr(p, q);
            add_nbr(q, p);
            has_out[p] = true;
            has_in[q] = true;
        }
        // Factor only two-sided bounded degree-1 leaves attached to a
        // degree->=2 core class (such as `$pad.*` / `$room.*` intervals around
        // a via coordinate). Both `parent -> leaf` and `leaf -> parent` exist,
        // and `parent` is always a core class (`Neighbor::Many`).
        let mut class_ref: Vec<NodeRef> = vec![NodeRef::Core(0); num_classes];
        let mut core_pots: Vec<i128> = Vec::new();
        let mut num_core = 0_usize;
        let mut leaf_parent_raw: Vec<usize> = Vec::new();
        for c in 0..num_classes {
            if let Neighbor::One(p) = nbr[c]
                && has_in[c]
                && has_out[c]
                && nbr[p] == Neighbor::Many
            {
                let lid = leaf_parent_raw.len();
                leaf_parent_raw.push(p);
                class_ref[c] = NodeRef::Leaf(lid);
            } else {
                let cid = num_core;
                num_core += 1;
                class_ref[c] = NodeRef::Core(cid);
                if potentials.is_some() {
                    core_pots.push(class_pots[c]);
                }
            }
        }
        let mut leaves: Vec<LeafState> = leaf_parent_raw
            .iter()
            .map(|&p| {
                let NodeRef::Core(parent) = class_ref[p] else {
                    unreachable!("a factored leaf's parent must be a core class");
                };
                LeafState::Attached {
                    parent,
                    from_parent: i128::MIN,
                    to_parent: i128::MIN,
                }
            })
            .collect();
        let mut at: HashMap<K, (NodeRef, i128)> = HashMap::with_capacity(n);
        for i in 0..n {
            if !seen[i] {
                continue;
            }
            let (class_id, offset) = var_class[i];
            at.insert(names[i].clone(), (class_ref[class_id], offset));
        }
        let mut classes = match potentials {
            Some(_) => IndexedGrowing::with_nodes_and_potentials(core_pots),
            None => IndexedGrowing::with_nodes(num_core),
        };
        for &(p, q, w) in &inter_edges {
            match (class_ref[p], class_ref[q]) {
                (NodeRef::Core(cp), NodeRef::Core(cq)) => {
                    classes.insert_initial_edge(cp, cq, w);
                }
                (NodeRef::Core(cp), NodeRef::Leaf(lq)) => {
                    let LeafState::Attached {
                        parent,
                        from_parent,
                        ..
                    } = &mut leaves[lq]
                    else {
                        unreachable!();
                    };
                    debug_assert_eq!(*parent, cp);
                    *from_parent = (*from_parent).max(w);
                }
                (NodeRef::Leaf(lp), NodeRef::Core(cq)) => {
                    let LeafState::Attached {
                        parent, to_parent, ..
                    } = &mut leaves[lp]
                    else {
                        unreachable!();
                    };
                    debug_assert_eq!(*parent, cq);
                    *to_parent = (*to_parent).max(w);
                }
                (NodeRef::Leaf(_), NodeRef::Leaf(_)) => {
                    unreachable!("two adjacent classes cannot both be factored leaves");
                }
            }
        }
        let mut tied = Tied {
            at,
            leaves,
            classes,
            work: 0,
        };
        tied.work = tied.bound();
        tied
    }

    /// The relaxations, and the entries kept, that its classes allow
    /// (`bound`). Note: `classes.len()` includes isolated equality classes
    /// (classes with no inter-class edges), which adds `KEPT_PER_CLASS` to
    /// this soft budget per isolated class.
    fn bound(&self) -> usize {
        KEPT_PER_CLASS * self.classes.len() + KEPT_LEAST
    }

    /// Promotes a factored degree-1 leaf class into `self.classes`, returning
    /// its core class id and whether inserting its attachment edges stayed
    /// within `self.work`.
    fn promote_leaf(&mut self, leaf_id: usize) -> (usize, bool) {
        match self.leaves[leaf_id] {
            LeafState::Promoted(core) => (core, true),
            LeafState::Attached {
                parent,
                from_parent,
                to_parent,
            } => {
                let core = self.classes.add_node();
                self.leaves[leaf_id] = LeafState::Promoted(core);
                let ok_from = self
                    .classes
                    .grow_wide([(parent, core, from_parent)], &mut self.work);
                let ok_to = self
                    .classes
                    .grow_wide([(core, parent, to_parent)], &mut self.work);
                (core, ok_from && ok_to)
            }
        }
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
        let (ra, x) = match self.at.get(a) {
            Some(&found) => found,
            None => {
                let id = self.classes.add_node();
                self.at.insert(a.to_owned(), (NodeRef::Core(id), 0));
                (NodeRef::Core(id), 0)
            }
        };
        let (rb, y) = match self.at.get(b) {
            Some(&found) => found,
            None => {
                let id = self.classes.add_node();
                self.at.insert(b.to_owned(), (NodeRef::Core(id), 0));
                (NodeRef::Core(id), 0)
            }
        };
        // Before anything else, so that edges added within a class, which
        // grow no path, drop as many paths asked between them as any edge
        // does.
        if self.classes.kept() > self.bound() {
            self.classes.forget();
        }
        if ra == rb {
            return true;
        }
        let w = x + i128::from(distance) - y;
        match (ra, rb) {
            (NodeRef::Core(p), NodeRef::Leaf(lb)) => {
                if let LeafState::Attached {
                    parent,
                    from_parent,
                    to_parent,
                } = &mut self.leaves[lb]
                    && *parent == p
                {
                    if w > *from_parent {
                        assert!(
                            w + *to_parent <= 0,
                            "no cycle of differences that adds up to more than nothing, as checked"
                        );
                        *from_parent = w;
                    }
                    return true;
                }
            }
            (NodeRef::Leaf(la), NodeRef::Core(q)) => {
                if let LeafState::Attached {
                    parent,
                    from_parent,
                    to_parent,
                } = &mut self.leaves[la]
                    && *parent == q
                {
                    if w > *to_parent {
                        assert!(
                            *from_parent + w <= 0,
                            "no cycle of differences that adds up to more than nothing, as checked"
                        );
                        *to_parent = w;
                    }
                    return true;
                }
            }
            _ => {}
        }
        let (p, ok_a) = match ra {
            NodeRef::Core(c) => (c, true),
            NodeRef::Leaf(l) => self.promote_leaf(l),
        };
        let (q, ok_b) = match rb {
            NodeRef::Core(c) => (c, true),
            NodeRef::Leaf(l) => self.promote_leaf(l),
        };
        if !ok_a || !ok_b {
            return false;
        }
        if p == q {
            return true;
        }
        self.classes.grow_wide([(p, q, w)], &mut self.work)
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
        let &(ra, x) = self.at.get(before)?;
        let &(rb, y) = self.at.get(after)?;
        if ra == rb {
            return Some(y - x);
        }
        let (p, out_shift) = match ra {
            NodeRef::Core(c) => (c, -x),
            NodeRef::Leaf(l) => match self.leaves[l] {
                LeafState::Promoted(c) => (c, -x),
                LeafState::Attached {
                    parent, to_parent, ..
                } => (parent, to_parent - x),
            },
        };
        let (q, in_shift) = match rb {
            NodeRef::Core(c) => (c, y),
            NodeRef::Leaf(l) => match self.leaves[l] {
                LeafState::Promoted(c) => (c, y),
                LeafState::Attached {
                    parent,
                    from_parent,
                    ..
                } => (parent, from_parent + y),
            },
        };
        if p == q {
            return Some(out_shift + in_shift);
        }
        self.classes
            .distance(p, q, anchor)
            .map(|found| found + out_shift + in_shift)
    }

    /// `distance`, by a path kept where one gives it, and else by a path
    /// found and not kept (`distance_once`): a caller that asks once, as
    /// `Constraints::add` asks the path back across each edge, keeps no
    /// path that it won't ask again. Returns [`DistanceOnce::BudgetExhausted`]
    /// where the search takes more relaxations than its work has left, which
    /// its caller takes as not knowing and finds the classes again.
    pub fn distance_once<Q>(&mut self, before: &Q, after: &Q, anchor: bool) -> DistanceOnce
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        if before == after {
            return DistanceOnce::Found(0);
        }
        let (Some(&(ra, x)), Some(&(rb, y))) = (self.at.get(before), self.at.get(after)) else {
            return DistanceOnce::Unreachable;
        };
        if ra == rb {
            return DistanceOnce::Found(y - x);
        }
        let (p, out_shift) = match ra {
            NodeRef::Core(c) => (c, -x),
            NodeRef::Leaf(l) => match self.leaves[l] {
                LeafState::Promoted(c) => (c, -x),
                LeafState::Attached {
                    parent, to_parent, ..
                } => (parent, to_parent - x),
            },
        };
        let (q, in_shift) = match rb {
            NodeRef::Core(c) => (c, y),
            NodeRef::Leaf(l) => match self.leaves[l] {
                LeafState::Promoted(c) => (c, y),
                LeafState::Attached {
                    parent,
                    from_parent,
                    ..
                } => (parent, from_parent + y),
            },
        };
        if p == q {
            return DistanceOnce::Found(out_shift + in_shift);
        }
        match self.classes.distance_once(p, q, anchor, &mut self.work) {
            DistanceOnce::Found(found) => DistanceOnce::Found(found + out_shift + in_shift),
            other => other,
        }
    }
}

/// Per-instance randomized universal hash parameters for [`PathMap`],
/// preventing deterministic linear-probing clusters on class IDs derived from
/// variable order while keeping [`PathMap`] compact. Never affects results
/// because [`PathMap`] does not expose iteration order.
#[derive(Clone, Copy, Debug)]
struct PathHash {
    seed: u64,
    mult: u64,
}

impl Default for PathHash {
    fn default() -> Self {
        Self::random()
    }
}

impl PathHash {
    fn random() -> Self {
        let state = RandomState::new();
        let seed = state.hash_one(0_u64);
        let mult = state.hash_one(1_u64) | 1;
        PathHash { seed, mult }
    }

    #[inline]
    fn slot(self, key: usize, shift: u32) -> usize {
        let x = (key as u64).wrapping_mul(self.mult).wrapping_add(self.seed);
        let x = (x ^ (x >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        ((x ^ (x >> 27)) >> shift) as usize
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
        hash: PathHash,
    },
    Wide {
        keys: Vec<usize>,
        vals: Vec<i128>,
        len: usize,
        shift: u32,
        mask: usize,
        hash: PathHash,
    },
}

impl PathMap {
    fn cap_for(expected: usize) -> usize {
        expected
            .saturating_mul(10)
            .div_ceil(7)
            .max(4)
            .next_power_of_two()
    }

    fn new_narrow(cap: usize, hash: PathHash) -> Self {
        let cap = cap.max(4).next_power_of_two();
        PathMap::Narrow {
            keys: vec![u32::MAX; cap],
            vals: vec![0; cap],
            len: 0,
            shift: 64 - cap.trailing_zeros(),
            mask: cap - 1,
            hash,
        }
    }

    fn new_wide(cap: usize, hash: PathHash) -> Self {
        let cap = cap.max(4).next_power_of_two();
        PathMap::Wide {
            keys: vec![usize::MAX; cap],
            vals: vec![0; cap],
            len: 0,
            shift: 64 - cap.trailing_zeros(),
            mask: cap - 1,
            hash,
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
                hash,
                ..
            } => {
                if key >= u32::MAX as usize {
                    return None;
                }
                let target = key as u32;
                let mut idx = hash.slot(key, *shift);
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
                hash,
                ..
            } => {
                let mut idx = hash.slot(key, *shift);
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
        let PathMap::Narrow {
            keys, vals, hash, ..
        } = self
        else {
            return;
        };
        let mut wide = Self::new_wide(keys.len(), *hash);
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
            hash,
        } = self
        else {
            unreachable!();
        };
        let mut idx = hash.slot(key, *shift);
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
            hash,
        } = self
        else {
            unreachable!();
        };
        let mut idx = hash.slot(key as usize, *shift);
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
            PathMap::Narrow {
                keys, vals, hash, ..
            } => {
                let mut next = Self::new_narrow(keys.len() * 2, *hash);
                for (&k, &v) in keys.iter().zip(vals.iter()) {
                    if k != u32::MAX {
                        next.insert_narrow_no_grow(k, v);
                    }
                }
                *self = next;
            }
            PathMap::Wide {
                keys, vals, hash, ..
            } => {
                let mut next = Self::new_wide(keys.len() * 2, *hash);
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

    /// Builds a `PathMap` directly from the unique nodes in `reached`,
    /// computing each node's path length via `len_of`, skipping per-entry
    /// duplicate and load checks.
    fn from_reached(
        reached: &[usize],
        total_nodes: usize,
        len_of: impl Fn(usize) -> i128,
        hash: PathHash,
    ) -> Self {
        let cap = Self::cap_for(reached.len());
        let shift = 64 - cap.trailing_zeros();
        let mask = cap - 1;
        if total_nodes < u32::MAX as usize {
            let mut keys = vec![u32::MAX; cap];
            let mut vals = vec![0_i64; cap];
            let mut count = 0_usize;
            for (pos, &at) in reached.iter().enumerate() {
                let length = len_of(at);
                if let Ok(v64) = i64::try_from(length) {
                    let mut idx = hash.slot(at, shift);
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
                        hash,
                    };
                    wide.promote_to_wide();
                    wide.insert_wide_no_grow(at, length);
                    for &rest in &reached[pos + 1..] {
                        wide.insert_wide_no_grow(rest, len_of(rest));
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
                hash,
            }
        } else {
            let mut wide = Self::new_wide(cap, hash);
            for &at in reached {
                wide.insert_wide_no_grow(at, len_of(at));
            }
            wide
        }
    }

    #[cfg(test)]
    fn total_probe_count(&self) -> usize {
        match self {
            PathMap::Narrow {
                keys,
                shift,
                mask,
                hash,
                ..
            } => keys
                .iter()
                .enumerate()
                .filter(|&(_, &k)| k != u32::MAX)
                .map(|(idx, &k)| 1 + (idx.wrapping_sub(hash.slot(k as usize, *shift)) & *mask))
                .sum(),
            PathMap::Wide {
                keys,
                shift,
                mask,
                hash,
                ..
            } => keys
                .iter()
                .enumerate()
                .filter(|&(_, &k)| k != usize::MAX)
                .map(|(idx, &k)| 1 + (idx.wrapping_sub(hash.slot(k, *shift)) & *mask))
                .sum(),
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
    index: HashMap<K, usize>,
    inner: IndexedGrowing,
    work: usize,
}

/// Dense integer-indexed core of [`Growing`] and [`Tied`], maintaining
/// component-local Johnson feasible potentials `pot` (`pot[after] -
/// pot[before] >= weight` for every edge in every `pot_valid` weakly connected
/// component) so every longest-path search (`reached_dijkstra`) and kept-path
/// growth (`lengthen_dijkstra`) runs with non-negative reduced costs and
/// settles each node at most once.
#[derive(Clone, Debug, Default)]
struct IndexedGrowing {
    // Each variable's edges, out of it and into it, each the other
    // variable's index and the distance.
    out: Vec<Vec<(usize, i128)>>,
    into: Vec<Vec<(usize, i128)>>,
    // Where each edge, by its two variables' indices, stands in its two
    // variables' lists.
    places: HashMap<(usize, usize), (usize, usize)>,
    // Feasible potentials closed over weakly connected components: for every
    // edge `(b -> a, d)`, `pot_valid[b] == pot_valid[a]`, and when `true`,
    // `pot[a] - pot[b] >= d`. Cached nodes in `pot_valid` components grow via
    // `lengthen_dijkstra`; cached nodes from cold direction-limited searches
    // (`!pot_valid`) grow via bounded-work `lengthen_spfa`.
    pot: Vec<i128>,
    pot_valid: Vec<bool>,
    // Randomized hash parameters shared across `PathMap` caches in this graph.
    path_hash: PathHash,
    // The longest paths from each variable asked about, by the variable
    // that each reaches; and into each anchor, by the variable that each
    // leaves.
    from: Kept,
    to: Kept,
    // Count of cached entries across `from` and `to` whose start node currently
    // has `!pot_valid[at]`, kept in O(1) so disconnected growth never scans
    // `from.kept` or `to.kept`.
    unvalidated_kept: usize,
    // What a search keeps of each variable as it goes, by its index, left
    // empty between searches.
    scratch: Scratch,
    // Local subgraph numbering buffer, kept separate from `scratch` so cold
    // direction-limited searches can read `local_id` while mutably borrowing
    // `scratch` for Dijkstra.
    local: LocalScratch,
    #[cfg(test)]
    edge_visits: usize,
    #[cfg(test)]
    scc_heap_fallbacks: usize,
    #[cfg(test)]
    witness_checks: usize,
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
    #[allow(clippy::too_many_arguments)]
    fn lengthen(
        &mut self,
        changed: &[(usize, usize, i128)],
        edges: &[Vec<(usize, i128)>],
        pot: &[i128],
        pot_valid: &[bool],
        forward: bool,
        scratch: &mut Scratch,
        work: &mut usize,
        #[cfg(test)] edge_visits: &mut usize,
    ) -> bool {
        let Kept {
            paths,
            kept,
            entries,
        } = self;
        for &at in kept.iter() {
            let path = paths[at].as_mut().expect("a path kept");
            let before = path.len();
            let held = if pot_valid[at] {
                lengthen_dijkstra(
                    at,
                    path,
                    changed,
                    edges,
                    pot,
                    forward,
                    scratch,
                    work,
                    #[cfg(test)]
                    edge_visits,
                )
            } else {
                lengthen_spfa(
                    path,
                    changed,
                    edges,
                    work,
                    #[cfg(test)]
                    edge_visits,
                )
            };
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

/// Reusable generation-stamped scratch buffers for Dijkstra searches,
/// cold FIFO SPFA searches, and potential updates, avoiding per-search O(V)
/// array clearing.
#[derive(Clone, Debug, Default)]
struct Scratch {
    dist: Vec<i128>,
    state: Vec<u32>,
    epoch: u32,
    reached: Vec<usize>,
    zero_stack: Vec<usize>,
    queue: VecDeque<usize>,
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
        self.queue.clear();
        self.heap.clear();
        (self.epoch - 1, self.epoch)
    }

    fn begin_spfa(&mut self, n: usize) -> (u32, u32, u32) {
        if self.dist.len() < n {
            self.dist.resize(n, 0);
            self.state.resize(n, 0);
        }
        if self.epoch >= u32::MAX - 3 {
            self.state.fill(0);
            self.epoch = 0;
        }
        self.epoch += 3;
        self.reached.clear();
        self.zero_stack.clear();
        self.queue.clear();
        self.heap.clear();
        (self.epoch - 2, self.epoch - 1, self.epoch)
    }
}

/// Runs direction-limited FIFO SPFA from `start` strictly along `edges`,
/// returning `true` if it converges (with unique reached nodes in
/// `scratch.reached` and exact longest paths in `scratch.dist`) or `false`
/// once re-relaxation edge visits would exceed `first_edges.max(64)` so the
/// caller can fall back to local `component_potentials` + Dijkstra.
fn try_directed_spfa(
    start: usize,
    edges: &[Vec<(usize, i128)>],
    scratch: &mut Scratch,
    #[cfg(test)] edge_visits: &mut usize,
) -> bool {
    let (first_queued, settled, requeued) = scratch.begin_spfa(edges.len());
    let Scratch {
        dist,
        state,
        reached,
        queue,
        ..
    } = scratch;
    state[start] = first_queued;
    dist[start] = 0;
    reached.push(start);
    queue.push_back(start);
    let mut first_edges = 0_usize;
    let mut reopen_edges = 0_usize;
    while let Some(u) = queue.pop_front() {
        let is_reopen = state[u] == requeued;
        state[u] = settled;
        let base = dist[u];
        for &(v, w) in &edges[u] {
            if is_reopen {
                if reopen_edges >= first_edges.max(64) {
                    return false;
                }
                reopen_edges += 1;
            } else {
                first_edges += 1;
            }
            #[cfg(test)]
            {
                *edge_visits += 1;
            }
            let cand = base + w;
            let sv = state[v];
            if sv < first_queued {
                state[v] = first_queued;
                dist[v] = cand;
                reached.push(v);
                queue.push_back(v);
            } else if cand > dist[v] {
                dist[v] = cand;
                if sv == settled {
                    state[v] = requeued;
                    queue.push_back(v);
                }
            }
        }
    }
    true
}

/// Reusable O(|subgraph|)-cleared local node numbering for component and
/// directed-reachability traversals.
#[derive(Clone, Debug, Default)]
struct LocalScratch {
    local_id: Vec<usize>,
    comp: Vec<usize>,
}

impl LocalScratch {
    fn prepare(&mut self, n: usize) {
        if self.local_id.len() < n {
            self.local_id.resize(n, usize::MAX);
        }
        self.comp.clear();
    }

    fn clear(&mut self) {
        for &u in &self.comp {
            self.local_id[u] = usize::MAX;
        }
        self.comp.clear();
    }
}

#[inline]
fn charge_edge(work: &mut Option<&mut usize>, #[cfg(test)] edge_visits: &mut usize) -> bool {
    #[cfg(test)]
    {
        *edge_visits += 1;
    }
    if let Some(left) = work.as_mut() {
        match left.checked_sub(1) {
            Some(next) => **left = next,
            None => return false,
        }
    }
    true
}

/// Computes feasible potentials on the weakly connected component `comp`
/// (mapped into `0..comp.len()` via `local_id`) using iterative Tarjan SCC
/// decomposition followed by topological-order relaxation (single pass per
/// DAG edge, intra-SCC SPFA only inside multi-node SCCs). Returns `None` if
/// `work` runs out; panics if a positive cycle exists inside `comp`.
fn component_potentials(
    comp: &[usize],
    local_id: &[usize],
    out: &[Vec<(usize, i128)>],
    mut work: Option<&mut usize>,
    #[cfg(test)] edge_visits: &mut usize,
    #[cfg(test)] scc_heap_fallbacks: &mut usize,
) -> Option<Vec<i128>> {
    let m = comp.len();
    let mut index = vec![u32::MAX; m];
    let mut low = vec![0_u32; m];
    let mut on_stack = vec![false; m];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(m);
    let mut dfs_stack: Vec<(usize, usize)> = Vec::new();
    let mut scc_id = vec![usize::MAX; m];
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut next_idx = 0_u32;

    for start_l in 0..m {
        if index[start_l] != u32::MAX {
            continue;
        }
        index[start_l] = next_idx;
        low[start_l] = next_idx;
        next_idx += 1;
        tarjan_stack.push(start_l);
        on_stack[start_l] = true;
        dfs_stack.push((start_l, 0));

        while let Some((lu, ei)) = dfs_stack.last_mut() {
            let u = comp[*lu];
            let edges = &out[u];
            if *ei < edges.len() {
                let (v, _) = edges[*ei];
                *ei += 1;
                if !charge_edge(
                    &mut work,
                    #[cfg(test)]
                    edge_visits,
                ) {
                    return None;
                }
                let lv = local_id[v];
                debug_assert_ne!(lv, usize::MAX);
                if index[lv] == u32::MAX {
                    index[lv] = next_idx;
                    low[lv] = next_idx;
                    next_idx += 1;
                    tarjan_stack.push(lv);
                    on_stack[lv] = true;
                    dfs_stack.push((lv, 0));
                } else if on_stack[lv] {
                    low[*lu] = low[*lu].min(index[lv]);
                }
            } else {
                let lu = *lu;
                dfs_stack.pop();
                if let Some(&(parent_l, _)) = dfs_stack.last() {
                    low[parent_l] = low[parent_l].min(low[lu]);
                }
                if low[lu] == index[lu] {
                    let cid = sccs.len();
                    let mut scc = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        scc_id[w] = cid;
                        scc.push(w);
                        if w == lu {
                            break;
                        }
                    }
                    sccs.push(scc);
                }
            }
        }
    }

    let mut comp_pot = vec![0_i128; m];
    // `sccs` are produced in reverse topological order by Tarjan; traverse in
    // topological order so incoming inter-SCC bounds settle before each SCC.
    for cid in (0..sccs.len()).rev() {
        let scc = &sccs[cid];
        if scc.len() == 1 {
            let lu = scc[0];
            let u = comp[lu];
            let base = comp_pot[lu];
            for &(v, w) in &out[u] {
                if !charge_edge(
                    &mut work,
                    #[cfg(test)]
                    edge_visits,
                ) {
                    return None;
                }
                let lv = local_id[v];
                if lv == lu {
                    assert!(
                        w <= 0,
                        "no cycle of differences that adds up to more than nothing, as checked"
                    );
                    continue;
                }
                let cand = base + w;
                if comp_pot[lv] < cand {
                    comp_pot[lv] = cand;
                }
            }
        } else {
            // Reuse `index` to map local component nodes in `scc` to `0..k`.
            let k = scc.len();
            for (pos, &lu) in scc.iter().enumerate() {
                index[lu] = pos as u32;
            }
            let mut nonneg: Vec<Vec<(usize, i128)>> = vec![Vec::new(); k];
            let mut neg: Vec<Vec<(usize, i128)>> = vec![Vec::new(); k];
            let mut inter: Vec<(usize, usize, i128)> = Vec::new();
            for (pos, &lu) in scc.iter().enumerate() {
                let u = comp[lu];
                for &(v, w) in &out[u] {
                    if !charge_edge(
                        &mut work,
                        #[cfg(test)]
                        edge_visits,
                    ) {
                        return None;
                    }
                    let lv = local_id[v];
                    if scc_id[lv] == cid {
                        let target = index[lv] as usize;
                        if w >= 0 {
                            nonneg[pos].push((target, w));
                        } else {
                            neg[pos].push((target, w));
                        }
                    } else {
                        inter.push((lu, lv, w));
                    }
                }
            }
            // In any feasible graph, every strongly connected component of the
            // non-negative (`w >= 0`) subgraph has only zero-weight internal
            // edges, and strictly positive edges go strictly forward in
            // topological order. Settling `nonneg` in topological order first
            // resolves chains of non-negative edges in one linear pass.
            let mut nn_index = vec![u32::MAX; k];
            let mut nn_low = vec![0_u32; k];
            let mut nn_on_stack = vec![false; k];
            let mut nn_stack: Vec<usize> = Vec::with_capacity(k);
            let mut nn_dfs: Vec<(usize, usize)> = Vec::new();
            let mut nn_id = vec![usize::MAX; k];
            let mut nn_sccs: Vec<Vec<usize>> = Vec::new();
            let mut nn_next = 0_u32;
            for start_p in 0..k {
                if nn_index[start_p] != u32::MAX {
                    continue;
                }
                nn_index[start_p] = nn_next;
                nn_low[start_p] = nn_next;
                nn_next += 1;
                nn_stack.push(start_p);
                nn_on_stack[start_p] = true;
                nn_dfs.push((start_p, 0));
                while let Some((p, ei)) = nn_dfs.last_mut() {
                    let edges = &nonneg[*p];
                    if *ei < edges.len() {
                        let (q, _) = edges[*ei];
                        *ei += 1;
                        if !charge_edge(
                            &mut work,
                            #[cfg(test)]
                            edge_visits,
                        ) {
                            return None;
                        }
                        if nn_index[q] == u32::MAX {
                            nn_index[q] = nn_next;
                            nn_low[q] = nn_next;
                            nn_next += 1;
                            nn_stack.push(q);
                            nn_on_stack[q] = true;
                            nn_dfs.push((q, 0));
                        } else if nn_on_stack[q] {
                            nn_low[*p] = nn_low[*p].min(nn_index[q]);
                        }
                    } else {
                        let p = *p;
                        nn_dfs.pop();
                        if let Some(&(parent_p, _)) = nn_dfs.last() {
                            nn_low[parent_p] = nn_low[parent_p].min(nn_low[p]);
                        }
                        if nn_low[p] == nn_index[p] {
                            let nn_cid = nn_sccs.len();
                            let mut nn = Vec::new();
                            while let Some(w) = nn_stack.pop() {
                                nn_on_stack[w] = false;
                                nn_id[w] = nn_cid;
                                nn.push(w);
                                if w == p {
                                    break;
                                }
                            }
                            nn_sccs.push(nn);
                        }
                    }
                }
            }
            for nn_cid in (0..nn_sccs.len()).rev() {
                let nn = &nn_sccs[nn_cid];
                if nn.len() == 1 {
                    let p = nn[0];
                    let base = comp_pot[scc[p]];
                    for &(q, w) in &nonneg[p] {
                        if !charge_edge(
                            &mut work,
                            #[cfg(test)]
                            edge_visits,
                        ) {
                            return None;
                        }
                        if q == p {
                            assert!(
                                w == 0,
                                "no cycle of differences that adds up to more than nothing, as checked"
                            );
                            continue;
                        }
                        let cand = base + w;
                        if comp_pot[scc[q]] < cand {
                            comp_pot[scc[q]] = cand;
                        }
                    }
                } else {
                    let shared = nn
                        .iter()
                        .map(|&p| comp_pot[scc[p]])
                        .max()
                        .expect("non-empty SCC");
                    for &p in nn {
                        comp_pot[scc[p]] = shared;
                    }
                    for &p in nn {
                        for &(q, w) in &nonneg[p] {
                            if !charge_edge(
                                &mut work,
                                #[cfg(test)]
                                edge_visits,
                            ) {
                                return None;
                            }
                            if nn_id[q] == nn_cid {
                                assert!(
                                    w == 0,
                                    "no cycle of differences that adds up to more than nothing, as checked"
                                );
                            } else {
                                let cand = shared + w;
                                if comp_pot[scc[q]] < cand {
                                    comp_pot[scc[q]] = cand;
                                }
                            }
                        }
                    }
                }
            }
            // Check negative edges once; only if any is violated, propagate
            // improvements in descending potential order (settling negative-edge
            // chains in O(E log V) while still detecting positive cycles).
            let mut heap: BinaryHeap<(i128, usize)> = BinaryHeap::new();
            for (p, neg_edges) in neg.iter().enumerate() {
                let base = comp_pot[scc[p]];
                for &(q, w) in neg_edges {
                    if !charge_edge(
                        &mut work,
                        #[cfg(test)]
                        edge_visits,
                    ) {
                        return None;
                    }
                    let cand = base + w;
                    if comp_pot[scc[q]] < cand {
                        comp_pot[scc[q]] = cand;
                        heap.push((cand, q));
                    }
                }
            }
            if !heap.is_empty() {
                let mut heap_pops = 0_usize;
                let heap_limit = k.saturating_mul(4);
                let mut overflowed_heap = false;
                while let Some((val, p)) = heap.pop() {
                    let base = comp_pot[scc[p]];
                    if val != base {
                        continue;
                    }
                    heap_pops += 1;
                    if heap_pops > heap_limit {
                        overflowed_heap = true;
                        break;
                    }
                    for &(q, w) in nonneg[p].iter().chain(&neg[p]) {
                        if !charge_edge(
                            &mut work,
                            #[cfg(test)]
                            edge_visits,
                        ) {
                            return None;
                        }
                        let cand = base + w;
                        if comp_pot[scc[q]] < cand {
                            comp_pot[scc[q]] = cand;
                            heap.push((cand, q));
                        }
                    }
                }
                if overflowed_heap {
                    #[cfg(test)]
                    {
                        *scc_heap_fallbacks += 1;
                    }
                    // Mixed-sign diamonds can re-open vertices in a priority
                    // queue past O(k) pops on feasible graphs. Fall back to
                    // FIFO SPFA from the current potentials, which has a
                    // strict Bellman-Ford bound of at most k^2 pops on every
                    // feasible SCC and panics only on a real positive cycle.
                    let mut queue: VecDeque<usize> = (0..k).collect();
                    let mut queued = vec![true; k];
                    let mut left = k.saturating_mul(k).saturating_add(k);
                    while let Some(p) = queue.pop_front() {
                        left = left.checked_sub(1).expect(
                            "no cycle of differences that adds up to more than nothing, as checked",
                        );
                        queued[p] = false;
                        let base = comp_pot[scc[p]];
                        for &(q, w) in nonneg[p].iter().chain(&neg[p]) {
                            if !charge_edge(
                                &mut work,
                                #[cfg(test)]
                                edge_visits,
                            ) {
                                return None;
                            }
                            let cand = base + w;
                            if comp_pot[scc[q]] < cand {
                                comp_pot[scc[q]] = cand;
                                if !queued[q] {
                                    queued[q] = true;
                                    queue.push_back(q);
                                }
                            }
                        }
                    }
                }
            }
            for (lu, lv, w) in inter {
                if !charge_edge(
                    &mut work,
                    #[cfg(test)]
                    edge_visits,
                ) {
                    return None;
                }
                let cand = comp_pot[lu] + w;
                if comp_pot[lv] < cand {
                    comp_pot[lv] = cand;
                }
            }
        }
    }
    Some(comp_pot)
}

/// Cap on incremental edge visits tried before switching a multi-edge batch
/// to a single component-local linear pass.
const BATCH_INCREMENTAL_CAP: usize = 384;

impl IndexedGrowing {
    fn with_nodes(n: usize) -> Self {
        IndexedGrowing {
            out: vec![Vec::new(); n],
            into: vec![Vec::new(); n],
            places: HashMap::new(),
            pot: vec![0; n],
            pot_valid: vec![false; n],
            path_hash: PathHash::random(),
            from: Kept::default(),
            to: Kept::default(),
            unvalidated_kept: 0,
            scratch: Scratch::default(),
            local: LocalScratch::default(),
            #[cfg(test)]
            edge_visits: 0,
            #[cfg(test)]
            scc_heap_fallbacks: 0,
            #[cfg(test)]
            witness_checks: 0,
        }
    }

    fn with_nodes_and_potentials(pot: Vec<i128>) -> Self {
        let n = pot.len();
        IndexedGrowing {
            out: vec![Vec::new(); n],
            into: vec![Vec::new(); n],
            places: HashMap::new(),
            pot,
            pot_valid: vec![true; n],
            path_hash: PathHash::random(),
            from: Kept::default(),
            to: Kept::default(),
            unvalidated_kept: 0,
            scratch: Scratch::default(),
            local: LocalScratch::default(),
            #[cfg(test)]
            edge_visits: 0,
            #[cfg(test)]
            scc_heap_fallbacks: 0,
            #[cfg(test)]
            witness_checks: 0,
        }
    }

    fn add_node(&mut self) -> usize {
        let id = self.out.len();
        self.out.push(Vec::new());
        self.into.push(Vec::new());
        self.pot.push(0);
        self.pot_valid.push(false);
        id
    }

    #[inline]
    fn already_holds(&self, b: usize, a: usize, distance: i128) -> bool {
        self.places
            .get(&(b, a))
            .is_some_and(|&(o, _)| self.out[b][o].1 >= distance)
    }

    fn insert_edge_raw(&mut self, b: usize, a: usize, distance: i128) {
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
    }

    /// Inserts an initial edge `(b -> a, distance)` during construction (when
    /// no paths are kept and any precomputed `pot` already satisfies it).
    fn insert_initial_edge(&mut self, b: usize, a: usize, distance: i128) {
        debug_assert!(
            self.pot_valid[b] == self.pot_valid[a]
                && (!self.pot_valid[b] || self.pot[a] - self.pot[b] >= distance)
        );
        match self.places.get(&(b, a)) {
            Some(&(o, _)) if self.out[b][o].1 >= distance => {}
            _ => self.insert_edge_raw(b, a, distance),
        }
    }

    /// Computes longest paths from `start` strictly along `edges` (`self.out`
    /// if `forward`, `self.into` otherwise) without touching edges outside
    /// `start`'s directed reachable subgraph. Used for cold queries when
    /// `!self.pot_valid[start]`.
    fn directed_reached(&mut self, start: usize, forward: bool) -> PathMap {
        let edges = if forward { &self.out } else { &self.into };
        let n = edges.len();
        if try_directed_spfa(
            start,
            edges,
            &mut self.scratch,
            #[cfg(test)]
            &mut self.edge_visits,
        ) {
            return PathMap::from_reached(
                &self.scratch.reached,
                n,
                |at| self.scratch.dist[at],
                self.path_hash,
            );
        }
        self.local.prepare(n);
        self.local.local_id[start] = 0;
        self.local.comp.push(start);
        let mut head = 0_usize;
        while head < self.local.comp.len() {
            let u = self.local.comp[head];
            head += 1;
            for &(v, _) in &edges[u] {
                #[cfg(test)]
                {
                    self.edge_visits += 1;
                }
                if self.local.local_id[v] == usize::MAX {
                    self.local.local_id[v] = self.local.comp.len();
                    self.local.comp.push(v);
                }
            }
        }
        let local_pot = component_potentials(
            &self.local.comp,
            &self.local.local_id,
            edges,
            None,
            #[cfg(test)]
            &mut self.edge_visits,
            #[cfg(test)]
            &mut self.scc_heap_fallbacks,
        )
        .expect("unbudgeted component_potentials");
        let found = reached_dijkstra(
            start,
            edges,
            n,
            |u| local_pot[self.local.local_id[u]],
            true,
            self.path_hash,
            &mut self.scratch,
            #[cfg(test)]
            &mut self.edge_visits,
        );
        self.local.clear();
        found
    }

    /// Computes a single-target longest path from `start` to `target` strictly
    /// along `edges` (`self.out` if `forward`, `self.into` otherwise) via
    /// budgeted FIFO SPFA, charging every visited edge against `work` and
    /// never traversing edges outside `start`'s directed reachable subgraph.
    fn directed_distance_target(
        &mut self,
        start: usize,
        target: usize,
        forward: bool,
        work: &mut usize,
    ) -> DistanceOnce {
        let edges = if forward { &self.out } else { &self.into };
        let (queued_mark, settled_mark) = self.scratch.begin(edges.len());
        let Scratch {
            dist, state, queue, ..
        } = &mut self.scratch;
        state[start] = queued_mark;
        dist[start] = 0;
        queue.push_back(start);
        let mut budget = Some(work);
        while let Some(u) = queue.pop_front() {
            state[u] = settled_mark;
            let base = dist[u];
            for &(v, w) in &edges[u] {
                if !charge_edge(
                    &mut budget,
                    #[cfg(test)]
                    &mut self.edge_visits,
                ) {
                    return DistanceOnce::BudgetExhausted;
                }
                let cand = base + w;
                let sv = state[v];
                if sv < queued_mark {
                    state[v] = queued_mark;
                    dist[v] = cand;
                    queue.push_back(v);
                } else if cand > dist[v] {
                    dist[v] = cand;
                    if sv == settled_mark {
                        state[v] = queued_mark;
                        queue.push_back(v);
                    }
                }
            }
        }
        if state[target] >= queued_mark {
            DistanceOnce::Found(dist[target])
        } else {
            DistanceOnce::Unreachable
        }
    }

    /// Invalidates `pot_valid` on the weakly connected component of `root`
    /// (following edges while `pot_valid` holds), charging `work`. Used when
    /// no cached paths exist and an unqueried component merges with a valid
    /// one so the unqueried side does not need to be scanned.
    fn invalidate_valid_component(&mut self, root: usize, work: &mut usize) -> bool {
        debug_assert!(self.pot_valid[root]);
        debug_assert_eq!(self.from.len() + self.to.len(), 0);
        let n = self.out.len();
        self.local.prepare(n);
        self.local.local_id[root] = 0;
        self.local.comp.push(root);
        let mut head = 0_usize;
        let mut ok = true;
        let mut budget = Some(work);
        while head < self.local.comp.len() {
            let u = self.local.comp[head];
            head += 1;
            for &(v, _) in &self.out[u] {
                if !charge_edge(
                    &mut budget,
                    #[cfg(test)]
                    &mut self.edge_visits,
                ) {
                    ok = false;
                    break;
                }
                if self.pot_valid[v] && self.local.local_id[v] == usize::MAX {
                    self.local.local_id[v] = self.local.comp.len();
                    self.local.comp.push(v);
                }
            }
            if !ok {
                break;
            }
            for &(v, _) in &self.into[u] {
                if !charge_edge(
                    &mut budget,
                    #[cfg(test)]
                    &mut self.edge_visits,
                ) {
                    ok = false;
                    break;
                }
                if self.pot_valid[v] && self.local.local_id[v] == usize::MAX {
                    self.local.local_id[v] = self.local.comp.len();
                    self.local.comp.push(v);
                }
            }
            if !ok {
                break;
            }
        }
        if ok {
            for &u in &self.local.comp {
                self.pot_valid[u] = false;
            }
        }
        self.local.clear();
        ok
    }

    /// Re-establishes component-local potential invariants for every weakly
    /// connected component touched by `roots` after batch edge insertions:
    /// components holding no cached path simply drop `pot_valid` in one BFS,
    /// while components with cached paths rebuild potentials once in linear
    /// Tarjan SCC + topological order. Returns `false` on `work` exhaustion.
    fn repair_dirty_components(&mut self, roots: &[usize], work: &mut usize) -> bool {
        let n = self.out.len();
        let (seen_mark, _) = self.scratch.begin(n);
        for &root in roots {
            if self.scratch.state[root] == seen_mark {
                continue;
            }
            self.local.prepare(n);
            self.scratch.state[root] = seen_mark;
            self.local.local_id[root] = 0;
            self.local.comp.push(root);
            let mut has_cached = self.from.get(root).is_some() || self.to.get(root).is_some();
            let mut head = 0_usize;
            let mut ok = true;
            {
                let mut budget = Some(&mut *work);
                while head < self.local.comp.len() {
                    let u = self.local.comp[head];
                    head += 1;
                    for &(v, _) in &self.out[u] {
                        if !charge_edge(
                            &mut budget,
                            #[cfg(test)]
                            &mut self.edge_visits,
                        ) {
                            ok = false;
                            break;
                        }
                        if self.local.local_id[v] == usize::MAX {
                            self.scratch.state[v] = seen_mark;
                            self.local.local_id[v] = self.local.comp.len();
                            self.local.comp.push(v);
                            if !has_cached
                                && (self.from.get(v).is_some() || self.to.get(v).is_some())
                            {
                                has_cached = true;
                            }
                        }
                    }
                    if !ok {
                        break;
                    }
                    for &(v, _) in &self.into[u] {
                        if !charge_edge(
                            &mut budget,
                            #[cfg(test)]
                            &mut self.edge_visits,
                        ) {
                            ok = false;
                            break;
                        }
                        if self.local.local_id[v] == usize::MAX {
                            self.scratch.state[v] = seen_mark;
                            self.local.local_id[v] = self.local.comp.len();
                            self.local.comp.push(v);
                            if !has_cached
                                && (self.from.get(v).is_some() || self.to.get(v).is_some())
                            {
                                has_cached = true;
                            }
                        }
                    }
                    if !ok {
                        break;
                    }
                }
            }
            if !ok {
                self.local.clear();
                return false;
            }
            if !has_cached {
                for &u in &self.local.comp {
                    self.pot_valid[u] = false;
                }
                self.local.clear();
                continue;
            }
            let computed = component_potentials(
                &self.local.comp,
                &self.local.local_id,
                &self.out,
                Some(&mut *work),
                #[cfg(test)]
                &mut self.edge_visits,
                #[cfg(test)]
                &mut self.scc_heap_fallbacks,
            );
            match computed {
                Some(comp_pot) => {
                    for (local, &u) in self.local.comp.iter().enumerate() {
                        if !self.pot_valid[u] {
                            let cached = usize::from(self.from.get(u).is_some())
                                + usize::from(self.to.get(u).is_some());
                            self.unvalidated_kept -= cached;
                        }
                        self.pot[u] = comp_pot[local];
                        self.pot_valid[u] = true;
                    }
                    self.local.clear();
                }
                None => {
                    self.local.clear();
                    return false;
                }
            }
        }
        true
    }

    /// Updates feasible potentials `pot` before inserting or strengthening
    /// edge `(b -> a, w)` (both endpoints `pot_valid`) so `pot[a] - pot[b] >= w`
    /// and all existing edges keep non-negative reduced costs, charging each
    /// inspected edge against `work`. Returns `false` without mutating `pot`
    /// if `work` runs out; panics if `(b -> a, w)` would close a positive cycle.
    fn update_potential(&mut self, b: usize, a: usize, w: i128, work: &mut usize) -> bool {
        debug_assert!(self.pot_valid[b] && self.pot_valid[a]);
        let delta = (self.pot[b] + w) - self.pot[a];
        if delta <= 0 {
            return true;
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
                #[cfg(test)]
                {
                    self.edge_visits += 1;
                }
                let Some(left) = work.checked_sub(1) else {
                    return false;
                };
                *work = left;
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
        true
    }

    #[inline]
    fn has_unvalidated_kept(&self) -> bool {
        self.unvalidated_kept > 0
    }

    fn lengthen_valid_grown(&mut self, grown: &[(usize, usize, i128)], work: &mut usize) -> bool {
        if grown.is_empty() || self.from.len() + self.to.len() == 0 {
            return true;
        }
        // Every edge is in place before any path grows, so that a path
        // grown through one changed edge goes on through the others. Each
        // path kept is visited, and each changed edge looked for in it,
        // each as much work as a relaxation, even where it grows none: at
        // least one for each path visited, which only the return above
        // for no edge changed spares.
        let probes = (self.from.len() + self.to.len()).saturating_mul(grown.len());
        let held = match work.checked_sub(probes) {
            None => false,
            Some(left) => {
                *work = left;
                let mut ok = true;
                if self.from.len() > 0 {
                    ok = self.from.lengthen(
                        grown,
                        &self.out,
                        &self.pot,
                        &self.pot_valid,
                        true,
                        &mut self.scratch,
                        work,
                        #[cfg(test)]
                        &mut self.edge_visits,
                    );
                }
                if ok && self.to.len() > 0 {
                    let back: Vec<_> = grown.iter().map(|&(b, a, d)| (a, b, d)).collect();
                    ok = self.to.lengthen(
                        &back,
                        &self.into,
                        &self.pot,
                        &self.pot_valid,
                        false,
                        &mut self.scratch,
                        work,
                        #[cfg(test)]
                        &mut self.edge_visits,
                    );
                }
                ok
            }
        };
        if !held {
            self.forget();
        }
        held
    }

    fn grow_wide(
        &mut self,
        edges: impl IntoIterator<Item = (usize, usize, i128)>,
        work: &mut usize,
    ) -> bool {
        let mut pending: Vec<(usize, usize, i128)> = Vec::new();
        for (b, a, distance) in edges {
            if let Some(&(o, _)) = self.places.get(&(b, a))
                && self.out[b][o].1 >= distance
            {
                continue;
            }
            pending.push((b, a, distance));
        }
        // An edge that changes none, no longer than one held between its
        // variables, grows no path and looks at none.
        if pending.is_empty() {
            return true;
        }

        // Single-edge fast path (always taken by `Tied::grow`).
        if pending.len() == 1 {
            let (b, a, d) = pending[0];
            match (self.pot_valid[b], self.pot_valid[a]) {
                (false, false) => {
                    assert!(
                        b != a || d <= 0,
                        "no cycle of differences that adds up to more than nothing, as checked"
                    );
                    self.insert_edge_raw(b, a, d);
                    if self.has_unvalidated_kept() {
                        return self.lengthen_valid_grown(&[(b, a, d)], work);
                    }
                    return true;
                }
                (true, true) => {
                    if !self.update_potential(b, a, d, work) {
                        self.insert_edge_raw(b, a, d);
                        self.pot_valid.fill(false);
                        self.forget();
                        return false;
                    }
                    self.insert_edge_raw(b, a, d);
                    return self.lengthen_valid_grown(&[(b, a, d)], work);
                }
                (true, false) if self.out[a].is_empty() && self.into[a].is_empty() => {
                    debug_assert!(self.from.get(a).is_none() && self.to.get(a).is_none());
                    self.pot[a] = self.pot[b] + d;
                    self.pot_valid[a] = true;
                    self.insert_edge_raw(b, a, d);
                    return self.lengthen_valid_grown(&[(b, a, d)], work);
                }
                (false, true) if self.out[b].is_empty() && self.into[b].is_empty() => {
                    debug_assert!(self.from.get(b).is_none() && self.to.get(b).is_none());
                    self.pot[b] = self.pot[a] - d;
                    self.pot_valid[b] = true;
                    self.insert_edge_raw(b, a, d);
                    return self.lengthen_valid_grown(&[(b, a, d)], work);
                }
                (b_valid, _) => {
                    if self.from.len() + self.to.len() == 0 {
                        let valid_root = if b_valid { b } else { a };
                        if !self.invalidate_valid_component(valid_root, work) {
                            self.insert_edge_raw(b, a, d);
                            self.pot_valid.fill(false);
                            self.forget();
                            return false;
                        }
                        self.insert_edge_raw(b, a, d);
                        return true;
                    }
                    self.insert_edge_raw(b, a, d);
                    if !self.repair_dirty_components(&[b], work) {
                        self.pot_valid.fill(false);
                        self.forget();
                        return false;
                    }
                    if self.pot_valid[b] || self.has_unvalidated_kept() {
                        return self.lengthen_valid_grown(&[(b, a, d)], work);
                    }
                    return true;
                }
            }
        }

        // Multi-edge batch path: try bounded incremental updates while cheap,
        // then switch to inserting the remaining edges and repairing each
        // affected component once in linear time (invalidating uncached
        // components in one BFS).
        let mut grown: Vec<(usize, usize, i128)> = Vec::with_capacity(pending.len());
        let mut dirty_roots: Vec<usize> = Vec::new();
        let mut inc_budget = (*work).min(BATCH_INCREMENTAL_CAP);
        let inc_start = inc_budget;
        let mut batch_mode = false;

        for (b, a, d) in pending {
            if let Some(&(o, _)) = self.places.get(&(b, a))
                && self.out[b][o].1 >= d
            {
                continue;
            }
            if !batch_mode {
                match (self.pot_valid[b], self.pot_valid[a]) {
                    (false, false) => {
                        assert!(
                            b != a || d <= 0,
                            "no cycle of differences that adds up to more than nothing, as checked"
                        );
                        self.insert_edge_raw(b, a, d);
                        grown.push((b, a, d));
                        continue;
                    }
                    (true, true) => {
                        if self.update_potential(b, a, d, &mut inc_budget) {
                            self.insert_edge_raw(b, a, d);
                            grown.push((b, a, d));
                            continue;
                        }
                        batch_mode = true;
                    }
                    (true, false) if self.out[a].is_empty() && self.into[a].is_empty() => {
                        debug_assert!(self.from.get(a).is_none() && self.to.get(a).is_none());
                        self.pot[a] = self.pot[b] + d;
                        self.pot_valid[a] = true;
                        self.insert_edge_raw(b, a, d);
                        grown.push((b, a, d));
                        continue;
                    }
                    (false, true) if self.out[b].is_empty() && self.into[b].is_empty() => {
                        debug_assert!(self.from.get(b).is_none() && self.to.get(b).is_none());
                        self.pot[b] = self.pot[a] - d;
                        self.pot_valid[b] = true;
                        self.insert_edge_raw(b, a, d);
                        grown.push((b, a, d));
                        continue;
                    }
                    _ => {
                        batch_mode = true;
                    }
                }
            }
            assert!(
                b != a || d <= 0,
                "no cycle of differences that adds up to more than nothing, as checked"
            );
            self.insert_edge_raw(b, a, d);
            grown.push((b, a, d));
            if self.pot_valid[b] != self.pot_valid[a]
                || (self.pot_valid[b] && self.pot[a] - self.pot[b] < d)
            {
                dirty_roots.push(b);
            }
        }
        *work -= inc_start - inc_budget;

        if !dirty_roots.is_empty() && !self.repair_dirty_components(&dirty_roots, work) {
            self.pot_valid.fill(false);
            self.forget();
            return false;
        }
        if grown.is_empty() || self.from.len() + self.to.len() == 0 {
            return true;
        }
        if self.has_unvalidated_kept() {
            self.lengthen_valid_grown(&grown, work)
        } else {
            let valid_grown: Vec<(usize, usize, i128)> = grown
                .into_iter()
                .filter(|&(b, _, _)| self.pot_valid[b])
                .collect();
            self.lengthen_valid_grown(&valid_grown, work)
        }
    }

    fn distance(&mut self, b: usize, a: usize, anchor: bool) -> Option<i128> {
        if b == a {
            return Some(0);
        }
        let (start, end, forward) = if anchor { (a, b, false) } else { (b, a, true) };
        if let Some(paths) = if anchor {
            self.to.get(start)
        } else {
            self.from.get(start)
        } {
            return paths.get(end);
        }
        if self.out[b].is_empty() || self.into[a].is_empty() {
            return None;
        }
        let found = if self.pot_valid[start] {
            // `pot_valid` is closed over weakly connected components, so an
            // invalid endpoint cannot lie in `start`'s component.
            if !self.pot_valid[end] {
                return None;
            }
            let edges = if forward { &self.out } else { &self.into };
            reached_dijkstra(
                start,
                edges,
                edges.len(),
                |u| self.pot[u],
                forward,
                self.path_hash,
                &mut self.scratch,
                #[cfg(test)]
                &mut self.edge_visits,
            )
        } else {
            self.directed_reached(start, forward)
        };
        let result = found.get(end);
        if anchor {
            self.to.keep(start, found);
        } else {
            self.from.keep(start, found);
        }
        if !self.pot_valid[start] {
            self.unvalidated_kept += 1;
        }
        result
    }

    fn distance_once(
        &mut self,
        b: usize,
        a: usize,
        anchor: bool,
        work: &mut usize,
    ) -> DistanceOnce {
        if b == a {
            return DistanceOnce::Found(0);
        }
        if let Some(paths) = self.from.get(b) {
            return match paths.get(a) {
                Some(len) => DistanceOnce::Found(len),
                None => DistanceOnce::Unreachable,
            };
        }
        if let Some(paths) = self.to.get(a) {
            return match paths.get(b) {
                Some(len) => DistanceOnce::Found(len),
                None => DistanceOnce::Unreachable,
            };
        }
        // No path `b -> ... -> a` (`b != a`) can leave `b` if `out[b]` is
        // empty, enter `a` along an anchor search if `into[a]` is empty, or
        // reach an isolated class with no incident edges at all.
        if self.out[b].is_empty()
            || (anchor && self.into[a].is_empty())
            || (self.out[a].is_empty() && self.into[a].is_empty())
        {
            return DistanceOnce::Unreachable;
        }
        let (start, target, forward) = if anchor { (a, b, false) } else { (b, a, true) };
        if self.pot_valid[start] {
            if !self.pot_valid[target] {
                return DistanceOnce::Unreachable;
            }
            let edges = if forward { &self.out } else { &self.into };
            return reached_dijkstra_target(
                start,
                target,
                edges,
                |u| self.pot[u],
                forward,
                &mut self.scratch,
                work,
                #[cfg(test)]
                &mut self.edge_visits,
            );
        }
        self.directed_distance_target(start, target, forward, work)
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
        self.unvalidated_kept = 0;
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
            index: HashMap::new(),
            inner: IndexedGrowing::default(),
            work: KEPT_LEAST,
        };
        for (b, a, d) in edges {
            let bi = growing.at(b);
            let ai = growing.at(a);
            growing.inner.insert_initial_edge(bi, ai, i128::from(d));
        }
        growing.work = growing.bound();
        growing
    }

    /// The differences `edges`, indexed into `names`, reusing feasible
    /// `potentials` already proved by [`check_or_potentials`]. Of two edges
    /// between the same variables the same way, the larger distance counts.
    pub fn from_indexed(names: &[&K], edges: &[(usize, usize, i64)], potentials: &[i128]) -> Self {
        let n = names.len();
        let mut seen = vec![false; n];
        for &(u, v, _) in edges {
            seen[u] = true;
            seen[v] = true;
        }
        let mut remap = vec![usize::MAX; n];
        let mut index = HashMap::with_capacity(n);
        let mut dense_pots = Vec::with_capacity(n);
        for i in 0..n {
            if !seen[i] {
                continue;
            }
            let id = dense_pots.len();
            remap[i] = id;
            dense_pots.push(potentials[i]);
            index.insert(names[i].clone(), id);
        }
        let mut inner = IndexedGrowing::with_nodes_and_potentials(dense_pots);
        for &(u, v, d) in edges {
            inner.insert_initial_edge(remap[u], remap[v], i128::from(d));
        }
        let work = KEPT_PER_CLASS * inner.len() + KEPT_LEAST;
        Growing { index, inner, work }
    }

    fn bound(&self) -> usize {
        KEPT_PER_CLASS * self.inner.len() + KEPT_LEAST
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
        let mut pending: Vec<(usize, usize, i128)> = Vec::new();
        for (b, a, d) in edges {
            let bi = self.at(b);
            let ai = self.at(a);
            let wide = i128::from(d);
            if !self.inner.already_holds(bi, ai, wide) {
                pending.push((bi, ai, wide));
            }
        }
        if self.inner.kept() > self.bound() {
            self.inner.forget();
        }
        if !pending.is_empty() && !self.inner.grow_wide(pending, &mut self.work) {
            self.work = self.bound();
        }
    }

    /// Adds `edges`, indexed into `names`, reusing feasible `potentials` when
    /// `names` covers every indexed variable and `potentials` satisfies every
    /// retained edge and every edge in `edges`; falls back to incremental
    /// potential repair otherwise.
    pub fn grow_indexed(
        &mut self,
        names: &[&K],
        edges: &[(usize, usize, i64)],
        potentials: &[i128],
    ) {
        let mut id_of: Vec<Option<usize>> = names
            .iter()
            .map(|name| self.index.get(*name).copied())
            .collect();
        let mut pending: Vec<(usize, usize, i128)> = Vec::new();
        for &(u, v, d) in edges {
            let wide = i128::from(d);
            if let (Some(bi), Some(ai)) = (id_of[u], id_of[v])
                && self.inner.already_holds(bi, ai, wide)
            {
                continue;
            }
            let bi = match id_of[u] {
                Some(id) => id,
                None => {
                    let id = self.at(names[u]);
                    id_of[u] = Some(id);
                    id
                }
            };
            let ai = match id_of[v] {
                Some(id) => id,
                None => {
                    let id = self.at(names[v]);
                    id_of[v] = Some(id);
                    id
                }
            };
            pending.push((bi, ai, wide));
        }
        if self.inner.kept() > self.bound() {
            self.inner.forget();
        }
        if pending.is_empty() {
            return;
        }
        let n = self.inner.len();
        let mut witness = vec![0_i128; n];
        let mut covered = vec![false; n];
        let mut covered_count = 0_usize;
        for (i, id) in id_of.iter().copied().enumerate() {
            if let Some(id) = id
                && !covered[id]
            {
                covered[id] = true;
                witness[id] = potentials[i];
                covered_count += 1;
            }
        }
        let witness_valid = covered_count == n
            && self.inner.out.iter().enumerate().all(|(b, out)| {
                out.iter().all(|&(a, w)| {
                    #[cfg(test)]
                    {
                        self.inner.witness_checks += 1;
                    }
                    witness[a] - witness[b] >= w
                })
            })
            && pending.iter().all(|&(b, a, w)| {
                #[cfg(test)]
                {
                    self.inner.witness_checks += 1;
                }
                witness[a] - witness[b] >= w
            });
        if !witness_valid {
            if !self.inner.grow_wide(pending, &mut self.work) {
                self.work = self.bound();
            }
            return;
        }
        self.inner.pot = witness;
        self.inner.pot_valid.fill(true);
        self.inner.unvalidated_kept = 0;
        let mut grown: Vec<(usize, usize, i128)> = Vec::with_capacity(pending.len());
        for (b, a, d) in pending {
            if !self.inner.already_holds(b, a, d) {
                self.inner.insert_edge_raw(b, a, d);
                grown.push((b, a, d));
            }
        }
        if !self.inner.lengthen_valid_grown(&grown, &mut self.work) {
            self.work = self.bound();
        }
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
        if before == after {
            return Some(0);
        }
        let (Some(&b), Some(&a)) = (self.index.get(before), self.index.get(after)) else {
            return None;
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
/// `pot_of` and a 0-slack-first Dijkstra search, settling each reachable node
/// at most once.
#[allow(clippy::too_many_arguments)]
fn reached_dijkstra(
    start: usize,
    edges: &[Vec<(usize, i128)>],
    total_nodes: usize,
    pot_of: impl Fn(usize) -> i128,
    forward: bool,
    hash: PathHash,
    scratch: &mut Scratch,
    #[cfg(test)] edge_visits: &mut usize,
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
        let pu = pot_of(u);
        for &(v, w) in &edges[u] {
            #[cfg(test)]
            {
                *edge_visits += 1;
            }
            let s = state[v];
            if s == settled_mark {
                continue;
            }
            let pv = pot_of(v);
            let rc = if forward {
                (pv - pu) - w
            } else {
                (pu - pv) - w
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
    let p_start = pot_of(start);
    PathMap::from_reached(
        reached,
        total_nodes,
        |at| {
            let d = dist[at];
            let p_at = pot_of(at);
            if forward {
                (p_at - p_start) - d
            } else {
                (p_start - p_at) - d
            }
        },
        hash,
    )
}

/// Single-target longest path from `start` to `target` along `edges` using
/// Johnson feasible potentials `pot_of`, stopping as soon as `target` is
/// settled or `work` runs out.
#[allow(clippy::too_many_arguments)]
fn reached_dijkstra_target(
    start: usize,
    target: usize,
    edges: &[Vec<(usize, i128)>],
    pot_of: impl Fn(usize) -> i128,
    forward: bool,
    scratch: &mut Scratch,
    work: &mut usize,
    #[cfg(test)] edge_visits: &mut usize,
) -> DistanceOnce {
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
            let p_start = pot_of(start);
            let p_target = pot_of(target);
            let length = if forward {
                (p_target - p_start) - cur_d
            } else {
                (p_start - p_target) - cur_d
            };
            return DistanceOnce::Found(length);
        }
        let pu = pot_of(u);
        for &(v, w) in &edges[u] {
            #[cfg(test)]
            {
                *edge_visits += 1;
            }
            let Some(left) = work.checked_sub(1) else {
                return DistanceOnce::BudgetExhausted;
            };
            *work = left;
            let s = state[v];
            if s == settled_mark {
                continue;
            }
            let pv = pot_of(v);
            let rc = if forward {
                (pv - pu) - w
            } else {
                (pu - pv) - w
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
    DistanceOnce::Unreachable
}

/// Bounded-work SPFA path growth used for cached paths produced by cold
/// direction-limited searches (`!pot_valid[at]`).
fn lengthen_spfa(
    paths: &mut PathMap,
    changed: &[(usize, usize, i128)],
    edges: &[Vec<(usize, i128)>],
    work: &mut usize,
    #[cfg(test)] edge_visits: &mut usize,
) -> bool {
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut queued: HashSet<usize> = HashSet::new();
    for &(before, after, distance) in changed {
        let Some(base) = paths.get(before) else {
            continue;
        };
        let length = base + distance;
        if paths.get(after).is_none_or(|known| known < length) {
            paths.insert(after, length);
            if queued.insert(after) {
                queue.push_back(after);
            }
        }
    }
    if queue.is_empty() {
        return true;
    }
    let mut left = edges
        .len()
        .saturating_mul(edges.len())
        .saturating_add(edges.len());
    while let Some(u) = queue.pop_front() {
        left = left
            .checked_sub(1)
            .expect("no cycle of differences that adds up to more than nothing, as checked");
        queued.remove(&u);
        let base = paths.get(u).expect("a queued node has a path");
        for &(v, w) in &edges[u] {
            #[cfg(test)]
            {
                *edge_visits += 1;
            }
            let Some(next) = work.checked_sub(1) else {
                return false;
            };
            *work = next;
            let length = base + w;
            if paths.get(v).is_none_or(|known| known < length) {
                paths.insert(v, length);
                if queued.insert(v) {
                    queue.push_back(v);
                }
            }
        }
    }
    true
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
    #[cfg(test)] edge_visits: &mut usize,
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
            #[cfg(test)]
            {
                *edge_visits += 1;
            }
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
