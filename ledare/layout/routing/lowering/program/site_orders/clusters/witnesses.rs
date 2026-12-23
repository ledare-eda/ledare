// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which pairs of a layer's vias the arrays' rule holds apart, and under
//! which alternatives of the sites (`witnesses`): an array and what stands
//! within its reach (`arrays_paired`), and the blocks that make an array
//! together, by themselves (`Blocks`), over a via of one cut between them or
//! with such vias near them, in each state of the orbits that draw them
//! (`Component`, `Cluster`), as `array_rule::arrays_near` reads them where
//! every via is drawn.

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use metric::Solver;
use results::Clusters;

use super::vias::{ClusterVia, Near, via_compatible};
use super::{ArrayLayer, Probes, Setting, pair_held};
use crate::Error;
use crate::site_decide::cartesian_product;

/// The most states of the orbits that draw one component of blocks.
const MAX_STATES: usize = 512;

/// The most picks of vias that a state leaves open, at most one of each orbit,
/// that may complete a cluster (`Component::completed`); past it none is read.
const MAX_PICKS: usize = 64;

/// The alternatives, by their places among the locals, that a pair of vias
/// needs taken to stand in one array.
pub(super) type Witness = BTreeSet<usize>;

/// What holds a pair of vias apart.
#[derive(Default)]
pub(super) struct Witnessed {
    /// True when an unconditional cluster involving at least one
    /// `always_site` via triggers the pair (not already held by `D_uncond`).
    pub(super) always: bool,
    /// The minimal sets of alternatives that trigger it, none where `always`.
    pub(super) sets: Vec<Witness>,
}

/// The pairs of a layer's `vias` that the rule holds apart, by their places,
/// the lower first, in the order in which they are first found.
pub(super) struct Witnesses<'a> {
    layer: &'a str,
    vias: &'a [ClusterVia],
    base_clusters: &'a Clusters,
    pub(super) pairs: Ordered<(usize, usize), Witnessed>,
}

impl Witnesses<'_> {
    /// The pair of `a` and `b` held apart where the alternatives of `w` are
    /// taken, by a cluster that an `always_site` via is in where
    /// `uses_always_site`. Two entries of one via and two groups drawn before
    /// the routing are no pair.
    fn record(&mut self, a: usize, b: usize, w: &Witness, uses_always_site: bool) {
        let key = if a < b { (a, b) } else { (b, a) };
        let (va, vb) = (&self.vias[key.0], &self.vias[key.1]);
        if va.name == vb.name || (va.is_before() && vb.is_before()) {
            return;
        }
        let found = self.pairs.setdefault(key, Witnessed::default);
        if found.always {
            return;
        }
        if w.is_empty() {
            if uses_always_site {
                found.always = true;
                found.sets.clear();
                return;
            }
            // An empty witness whose pair is NOT in `D_uncond`'s
            // `base_clusters` (and involves no `always_site` via) is
            // unenforced in base lowering; never record it, lest
            // `∅ ⊆ W` subsume real non-empty bridge witnesses before
            // projection discards empty witnesses.
            if !pair_held(self.base_clusters, self.layer, va, vb) {
                return;
            }
        }
        if found.sets.iter().any(|existing| existing.is_subset(w)) {
            return;
        }
        found.sets.retain(|existing| !w.is_subset(existing));
        found.sets.push(w.clone());
    }
}

/// The pairs of `vias`, those of `layer`, that the arrays' rule holds apart
/// where some alternatives are taken.
pub(super) fn witnesses<'a, S: Solver + Clone>(
    setting: &'a Setting<'_, S>,
    layer: &'a ArrayLayer<'_>,
    vias: &'a [ClusterVia],
    probes: &mut Probes<'_, S>,
) -> Result<Witnesses<'a>, Error> {
    let mut near = Near {
        setting,
        vias,
        probes,
    };
    let mut found = Witnesses {
        layer: layer.name,
        vias,
        base_clusters: setting.among.base_clusters,
        pairs: Ordered::new(),
    };
    arrays_paired(layer, &mut near, &mut found)?;
    let blocks = Blocks::of(layer, &mut near)?;
    for members in blocks.components() {
        let component = Component::of(layer, &blocks, vias, members);
        for state in component.states(setting)? {
            component.in_state(&Drawn::of(vias, &state), &mut found);
        }
    }
    Ok(found)
}

/// Rule 1: `array` vs any compatible routed via within the reach.
/// Triggers iff both endpoints are active.
fn arrays_paired<S: Solver + Clone>(
    layer: &ArrayLayer<'_>,
    near: &mut Near<'_, '_, S>,
    found: &mut Witnesses<'_>,
) -> Result<(), Error> {
    let vias = near.vias;
    for (i, array) in vias.iter().enumerate() {
        if !array.is_array {
            continue;
        }
        for (j, other) in vias.iter().enumerate() {
            if i == j || (array.is_before() && other.is_before()) {
                continue;
            }
            let uses_always = array.always_site() || other.always_site();
            if array.owner_alt.is_none()
                && other.owner_alt.is_none()
                && !uses_always
                && !pair_held(found.base_clusters, found.layer, array, other)
            {
                continue;
            }
            if near.within(i, j, layer.past)? {
                let w: Witness = array.owner_alt.into_iter().chain(other.owner_alt).collect();
                found.record(i, j, &w, uses_always);
            }
        }
    }
    Ok(())
}

/// Rule 2's graph of the layer's blocks (`array_rule::is_block`), which make
/// arrays with each other within the reach. A block is a place in `vias`
/// here, and a non-block, a via or group of one cut, a place among the
/// layer's vias.
struct Blocks {
    /// Each block's place among the layer's vias.
    vias: Vec<usize>,
    /// The blocks within the reach of each.
    adj: Vec<Vec<usize>>,
    /// The non-blocks within the reach of each.
    nb_adj: Vec<Vec<usize>>,
    /// Of each block, the blocks that a non-block within the reach of both
    /// may bridge it to, each with that non-block.
    bridge_adj: Vec<Vec<(usize, usize)>>,
}

impl Blocks {
    fn of<S: Solver + Clone>(
        layer: &ArrayLayer<'_>,
        near: &mut Near<'_, '_, S>,
    ) -> Result<Blocks, Error> {
        let (vias, non_blocks): (Vec<usize>, Vec<usize>) =
            (0..near.vias.len()).partition(|&i| near.vias[i].is_block);
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); vias.len()];
        for (bi, &vi) in vias.iter().enumerate() {
            for (bj, &vj) in vias.iter().enumerate().skip(bi + 1) {
                if near.within(vi, vj, layer.past)? {
                    adj[bi].push(bj);
                    adj[bj].push(bi);
                }
            }
        }
        let mut nb_adj: Vec<Vec<usize>> = vec![Vec::new(); vias.len()];
        for (bi, &vi) in vias.iter().enumerate() {
            for &u in &non_blocks {
                if near.within(vi, u, layer.past)? {
                    nb_adj[bi].push(u);
                }
            }
        }
        let mut blocks = Blocks {
            bridge_adj: vec![Vec::new(); vias.len()],
            vias,
            adj,
            nb_adj,
        };
        for u in non_blocks {
            blocks.bridge(u, layer, near)?;
        }
        Ok(blocks)
    }

    /// The pairs of blocks that the non-block `u` may bridge.
    fn bridge<S: Solver + Clone>(
        &mut self,
        u: usize,
        layer: &ArrayLayer<'_>,
        near: &mut Near<'_, '_, S>,
    ) -> Result<(), Error> {
        let hits: Vec<usize> = (0..self.vias.len())
            .filter(|&bi| self.nb_adj[bi].contains(&u))
            .collect();
        let vias = near.vias;
        let ub = &vias[u].grown_bbox;
        let u_span = (ub.x1.offset - ub.x0.offset).max(ub.y1.offset - ub.y0.offset);
        let bridge_space = layer.reach + u_span + layer.past;
        for (hi, &bi) in hits.iter().enumerate() {
            let vi = self.vias[bi];
            for &bj in &hits[hi + 1..] {
                let vj = self.vias[bj];
                if vias[vi].name != vias[vj].name && near.within(vi, vj, bridge_space)? {
                    self.bridge_adj[bi].push((bj, u));
                    self.bridge_adj[bj].push((bi, u));
                }
            }
        }
        Ok(())
    }

    /// The blocks that stand together over `adj` and `bridge_adj` where every
    /// alternative is taken at once.
    fn components(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.vias.len()];
        let mut components: Vec<Vec<usize>> = Vec::new();
        for start in 0..self.vias.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut members = Vec::new();
            while let Some(u) = stack.pop() {
                members.push(u);
                let bridged = self.bridge_adj[u].iter().map(|(w, _)| w);
                for &w in self.adj[u].iter().chain(bridged) {
                    if !seen[w] {
                        seen[w] = true;
                        stack.push(w);
                    }
                }
            }
            components.push(members);
        }
        components
    }
}

/// What is drawn in one state of the orbits: the alternatives that it takes,
/// and the vias that they draw, in place of the base's of those names.
struct Drawn<'a> {
    alternatives: BTreeSet<usize>,
    overridden: HashSet<&'a str>,
}

impl<'a> Drawn<'a> {
    fn of(vias: &'a [ClusterVia], state: &[Option<usize>]) -> Drawn<'a> {
        let alternatives: BTreeSet<usize> = state.iter().flatten().copied().collect();
        let overridden = vias
            .iter()
            .filter(|v| v.owner_alt.is_some_and(|a| alternatives.contains(&a)))
            .map(|v| v.name.as_str())
            .collect();
        Drawn {
            alternatives,
            overridden,
        }
    }

    fn has(&self, via: &ClusterVia) -> bool {
        match via.owner_alt {
            Some(a) => self.alternatives.contains(&a),
            None => via.is_before() || !self.overridden.contains(via.name.as_str()),
        }
    }
}

/// The most cuts that a non-block adds to an array: its own of a group drawn
/// before the routing, and of a via the two that its choice may take.
fn nb_cap(via: &ClusterVia) -> i128 {
    if via.is_before() { via.cut_count } else { 2 }
}

/// `via`'s entry in `cuts`, the cuts by via name, `count` or more.
/// Deduplicated by name so a base via changed by two co-active orbits
/// (present in both orbits' `changed_base_cuts`) is never counted twice.
fn counted<'a>(cuts: &mut HashMap<&'a str, i128>, via: &'a ClusterVia, count: i128) {
    let entry = cuts.entry(via.name.as_str()).or_insert(0);
    *entry = (*entry).max(count);
}

/// One component of the `blocks` (`Blocks::components`), of `members`.
struct Component<'a> {
    layer: &'a ArrayLayer<'a>,
    blocks: &'a Blocks,
    vias: &'a [ClusterVia],
    members: Vec<usize>,
    /// The alternatives that draw one of its blocks or bridges, by orbit.
    by_orbit: Ordered<usize, BTreeSet<usize>>,
}

/// The blocks and the bridges of a component that stand together in one
/// state, and their cuts by via name.
struct Cluster<'a> {
    blocks: Vec<usize>,
    bridges: BTreeSet<usize>,
    /// Each bridge with each block that it bridges, as `(block's via, bridge)`.
    bridge_edges: BTreeSet<(usize, usize)>,
    block_cuts: HashMap<&'a str, i128>,
    bridge_caps: HashMap<&'a str, i128>,
}

/// The vias near a cluster that may complete it, each with the cluster's
/// blocks near it, by their places among the layer's vias.
type Neighbours = Ordered<usize, Vec<usize>>;

impl<'a> Component<'a> {
    fn of(
        layer: &'a ArrayLayer<'a>,
        blocks: &'a Blocks,
        vias: &'a [ClusterVia],
        members: Vec<usize>,
    ) -> Component<'a> {
        let mut by_orbit: Ordered<usize, BTreeSet<usize>> = Ordered::new();
        for &bi in &members {
            let bridges = blocks.bridge_adj[bi].iter().map(|&(_, br)| br);
            for v in std::iter::once(blocks.vias[bi]).chain(bridges) {
                if let (Some(orbit), Some(n)) = (vias[v].orbit, vias[v].owner_alt) {
                    by_orbit.setdefault(orbit, BTreeSet::new).insert(n);
                }
            }
        }
        Component {
            layer,
            blocks,
            vias,
            members,
            by_orbit,
        }
    }

    /// Every state of the orbits that draw some of it: of each, one of those
    /// alternatives, or None where another of its live ones may be taken.
    fn states<S: Solver + Clone>(
        &self,
        setting: &Setting<'_, S>,
    ) -> Result<Vec<Vec<Option<usize>>>, Error> {
        let options: Vec<Vec<Option<usize>>> = self
            .by_orbit
            .iter()
            .map(|(&orbit, alternatives)| {
                let live = setting.alternatives_of(orbit);
                let other = live.iter().any(|n| !alternatives.contains(n));
                let none = other.then_some(None);
                none.into_iter()
                    .chain(alternatives.iter().copied().map(Some))
                    .collect()
            })
            .collect();
        cartesian_product(&options, MAX_STATES).map_err(|_| {
            Error::Layout(format!(
                "{}: too many interacting site cut-array orbits ({}) in one reach group",
                self.layer.name,
                self.by_orbit.len()
            ))
        })
    }

    /// Rule 2 in the state that `drawn` draws: exact co-active connected
    /// components of `blocks` (`array_rule::is_block`), including non-block
    /// single-cut bridges between distinct direct block components and
    /// completing non-bridge neighbors (mirroring `array_rule::arrays_near`).
    /// Using the exact same active-block BFS predicate as `project`: edge
    /// `(u, v)` triggers under assignment `A` iff some recorded minimal
    /// witness `W` satisfies `W ⊆ A`.
    fn in_state(&self, drawn: &Drawn<'_>, found: &mut Witnesses<'_>) {
        let direct = self.direct(drawn);
        let mut seen: HashSet<usize> = HashSet::new();
        for &start in &self.members {
            if !drawn.has(self.block(start)) || !seen.insert(start) {
                continue;
            }
            let cluster = self.cluster(start, drawn, &direct, &mut seen);
            let cuts = cluster.cuts(&direct);
            if cuts >= self.layer.full {
                let (witness, always) = (self.witness(&cluster), self.uses_always(&cluster));
                self.record(&cluster, &witness, always, found);
            } else if cuts + 2 >= self.layer.full {
                self.completed(&cluster, cuts, drawn, found);
            }
        }
    }

    fn block(&self, block: usize) -> &'a ClusterVia {
        &self.vias[self.blocks.vias[block]]
    }

    /// The direct block components (over `adj` alone), matching `parent` in
    /// `array_rule::arrays_near`, so a non-block touching two
    /// already-adjacent blocks stays a non-bridge neighbor rather than a
    /// bridge: each drawn block's, by number.
    fn direct(&self, drawn: &Drawn<'_>) -> HashMap<usize, usize> {
        let mut direct: HashMap<usize, usize> = HashMap::new();
        let mut made = 0usize;
        for &start in &self.members {
            if !drawn.has(self.block(start)) || direct.contains_key(&start) {
                continue;
            }
            let id = made;
            made += 1;
            let mut stack = vec![start];
            direct.insert(start, id);
            while let Some(u) = stack.pop() {
                for &nb in &self.blocks.adj[u] {
                    if drawn.has(self.block(nb)) && !direct.contains_key(&nb) {
                        direct.insert(nb, id);
                        stack.push(nb);
                    }
                }
            }
        }
        direct
    }

    /// The drawn blocks that stand together with `start`: distinct direct
    /// block components (`direct`) merged across active single-non-block
    /// bridges (`bridge_adj`), each block marked `seen`.
    fn cluster(
        &self,
        start: usize,
        drawn: &Drawn<'_>,
        direct: &HashMap<usize, usize>,
        seen: &mut HashSet<usize>,
    ) -> Cluster<'a> {
        let mut cluster = Cluster {
            blocks: Vec::new(),
            bridges: BTreeSet::new(),
            bridge_edges: BTreeSet::new(),
            block_cuts: HashMap::new(),
            bridge_caps: HashMap::new(),
        };
        let mut stack = vec![start];
        while let Some(u) = stack.pop() {
            let block = self.block(u);
            cluster.blocks.push(u);
            counted(&mut cluster.block_cuts, block, block.cut_count);
            for &nb in &self.blocks.adj[u] {
                if drawn.has(self.block(nb)) && seen.insert(nb) {
                    stack.push(nb);
                }
            }
            for &(nb, br) in &self.blocks.bridge_adj[u] {
                let bridge = &self.vias[br];
                if drawn.has(self.block(nb))
                    && drawn.has(bridge)
                    && direct.get(&u) != direct.get(&nb)
                    && via_compatible(block, bridge)
                    && via_compatible(self.block(nb), bridge)
                {
                    cluster.bridges.insert(br);
                    for end in [u, nb] {
                        cluster.bridge_edges.insert((self.blocks.vias[end], br));
                    }
                    counted(&mut cluster.bridge_caps, bridge, nb_cap(bridge));
                    if seen.insert(nb) {
                        stack.push(nb);
                    }
                }
            }
        }
        cluster
    }

    /// The alternatives that draw the blocks and the bridges of `cluster`.
    fn witness(&self, cluster: &Cluster<'_>) -> Witness {
        let blocks = cluster.blocks.iter().map(|&bi| self.block(bi));
        let bridges = cluster.bridges.iter().map(|&br| &self.vias[br]);
        blocks.chain(bridges).filter_map(|v| v.owner_alt).collect()
    }

    /// Whether an `always_site` via is among `cluster`'s.
    fn uses_always(&self, cluster: &Cluster<'_>) -> bool {
        cluster
            .blocks
            .iter()
            .any(|&bi| self.block(bi).always_site())
            || cluster
                .bridges
                .iter()
                .any(|&br| self.vias[br].always_site())
    }

    /// The pairs of `cluster` within the reach of each other held apart where
    /// `witness` is taken.
    fn record(
        &self,
        cluster: &Cluster<'_>,
        witness: &Witness,
        uses_always: bool,
        found: &mut Witnesses<'_>,
    ) {
        let within: HashSet<usize> = cluster.blocks.iter().copied().collect();
        for &bi in &cluster.blocks {
            for &bj in &self.blocks.adj[bi] {
                if bi < bj && within.contains(&bj) {
                    let (vi, vj) = (self.blocks.vias[bi], self.blocks.vias[bj]);
                    found.record(vi, vj, witness, uses_always);
                }
            }
        }
        for &(vi, br) in &cluster.bridge_edges {
            found.record(vi, br, witness, uses_always);
        }
    }

    /// `record`, and the pairs of each of the vias `with` and the blocks near
    /// it (`near`).
    fn record_with(
        &self,
        cluster: &Cluster<'_>,
        (near, with): (&Neighbours, &[usize]),
        witness: &Witness,
        uses_always: bool,
        found: &mut Witnesses<'_>,
    ) {
        self.record(cluster, witness, uses_always, found);
        for &u in with {
            for &vi in near.get(&u).into_iter().flatten() {
                found.record(vi, u, witness, uses_always);
            }
        }
    }

    /// Near-completion on bridged block components (mirroring
    /// `array_rule::arrays_near`): when `cluster`, of `cuts` cuts, stands
    /// within 2 cuts of `n * n` and compatible non-bridge neighbors
    /// supply the remaining cuts, record `cluster`'s pairs and its
    /// edges to those neighbors: each that supplies them alone, then those
    /// drawn in the state together, or with others that alternatives left
    /// open draw.
    fn completed(
        &self,
        cluster: &Cluster<'_>,
        cuts: i128,
        drawn: &Drawn<'_>,
        found: &mut Witnesses<'_>,
    ) {
        let mut witness = self.witness(cluster);
        let mut uses_always = self.uses_always(cluster);
        let near = self.neighbours(cluster, drawn);
        // The neighbors that the state draws, their cuts by via name, and by
        // orbit those that only an alternative that it leaves open draws.
        let mut in_state: Vec<usize> = Vec::new();
        let mut in_state_caps: HashMap<&str, i128> = HashMap::new();
        let mut extra_by_orbit: Ordered<usize, Vec<Option<usize>>> = Ordered::new();
        for (&u, _) in near.iter() {
            let via = &self.vias[u];
            if cuts + nb_cap(via) >= self.layer.full {
                let mut witness = witness.clone();
                witness.extend(via.owner_alt);
                let uses_always = uses_always || via.always_site();
                self.record_with(cluster, (&near, &[u]), &witness, uses_always, found);
            }
            match via.orbit {
                Some(orbit) if !drawn.has(via) => {
                    let none = || vec![None];
                    extra_by_orbit.setdefault(orbit, none).push(Some(u));
                }
                _ => {
                    in_state.push(u);
                    counted(&mut in_state_caps, via, nb_cap(via));
                }
            }
        }
        // What follows counts the cuts of all of `in_state`, so it holds only
        // where the alternatives that draw them are taken too.
        witness.extend(in_state.iter().filter_map(|&u| self.vias[u].owner_alt));
        uses_always |= in_state.iter().any(|&u| self.vias[u].always_site());
        if cuts + in_state_caps.values().sum::<i128>() >= self.layer.full {
            self.record_with(cluster, (&near, &in_state), &witness, uses_always, found);
            return;
        }
        // Pick at most one extra-orbit alternative per orbit
        // when combining with `in_state` reaches `n * n`.
        let extra: Vec<Vec<Option<usize>>> =
            extra_by_orbit.iter().map(|(_, us)| us.clone()).collect();
        for pick in cartesian_product(&extra, MAX_PICKS).unwrap_or_default() {
            let chosen: Vec<usize> = pick.into_iter().flatten().collect();
            if chosen.is_empty() {
                continue;
            }
            let mut caps = in_state_caps.clone();
            let mut witness = witness.clone();
            let mut uses_always = uses_always;
            for &u in &chosen {
                let via = &self.vias[u];
                counted(&mut caps, via, nb_cap(via));
                witness.extend(via.owner_alt);
                uses_always |= via.always_site();
            }
            if cuts + caps.values().sum::<i128>() >= self.layer.full {
                let with = [&in_state[..], &chosen].concat();
                self.record_with(cluster, (&near, &with), &witness, uses_always, found);
            }
        }
    }

    /// Whether `via` is of an alternative that the state leaves open: any of an
    /// orbit that draws no block or bridge of the component; and, where the
    /// state takes none of those of an orbit that do (`states`), any other of
    /// that orbit.
    fn left_open(&self, via: &ClusterVia, drawn: &Drawn<'_>) -> bool {
        let (Some(orbit), Some(n)) = (via.orbit, via.owner_alt) else {
            return false;
        };
        self.by_orbit
            .get(&orbit)
            .is_none_or(|of| !of.contains(&n) && of.is_disjoint(&drawn.alternatives))
    }

    /// The non-blocks near `cluster` that are none of its vias, compatible
    /// with some block near them and drawn in the state, or by an alternative
    /// that it leaves open (`left_open`).
    fn neighbours(&self, cluster: &Cluster<'_>, drawn: &Drawn<'_>) -> Neighbours {
        let mut near: Neighbours = Ordered::new();
        for &bi in &cluster.blocks {
            for &u in &self.blocks.nb_adj[bi] {
                let via = &self.vias[u];
                let name = via.name.as_str();
                if cluster.bridges.contains(&u)
                    || cluster.block_cuts.contains_key(name)
                    || cluster.bridge_caps.contains_key(name)
                {
                    continue;
                }
                if (drawn.has(via) || self.left_open(via, drawn))
                    && via_compatible(self.block(bi), via)
                {
                    near.setdefault(u, Vec::new).push(self.blocks.vias[bi]);
                }
            }
        }
        near
    }
}

impl Cluster<'_> {
    /// The most cuts that it holds: its blocks', and those of as many bridges
    /// as join its direct block components (`direct`), the ones of the most
    /// cuts.
    fn cuts(&self, direct: &HashMap<usize, usize>) -> i128 {
        let joined = self
            .blocks
            .iter()
            .filter_map(|bi| direct.get(bi))
            .collect::<HashSet<_>>()
            .len();
        let mut caps: Vec<i128> = self
            .bridge_caps
            .iter()
            .filter(|(name, _)| !self.block_cuts.contains_key(*name))
            .map(|(_, &cap)| cap)
            .collect();
        caps.sort_unstable_by(|a, b| b.cmp(a));
        let bridges: i128 = caps.into_iter().take(joined - 1).sum();
        self.block_cuts.values().sum::<i128>() + bridges
    }
}
