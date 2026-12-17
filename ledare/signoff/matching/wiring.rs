// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's same wiring (matching_wiring.py's module says what
//! the rule holds and why), as its Python measured it
//! (proposals/done/layout_in_rust.md, step 16g): a member's wiring to each net
//! that the group's members share, the resistance from its terminal there
//! to the net's node through the electromigration check's network of the
//! net (em_network), its poly meshed at the sign-off file's typical poly
//! per square, each unit's terminal joined over a region that it alone
//! enters (`joined`) or at the contacts nearest where it enters one that
//! several enter (`shares`), and the members compared unit for unit
//! (`per_unit`). The flat cell crosses once, as network.py's `crossed`
//! reads it, with where each device's terminals enter its nets
//! (inlets.py's `Inlets`), and each net's network is built when the rule
//! first asks for it (`Wiring::network`).
//!
//! The solve is sign-off's sparse crate's (solve.rs's `factor`), where the
//! Python factored with SciPy's `splu`, and a unit's nodes are joined by
//! the dense solve of their potentials' block (`joined_conductance`),
//! where the Python inverted it with NumPy's `inv`: the resistances within
//! the tolerance that the MR states (Decided 8), as a factorization's
//! rounding moves them, every verdict and word the same.

use std::collections::{BTreeSet, HashMap, HashSet};

use em_network::measuring::{Refused, conductances};
use em_network::{Cell, MESH_ASPECT, MESH_SIZE, Network, Rules, solve};
use geometry::Rect;
use tech::{Resistances, Tech};

use crate::python_numbers::{in_words, three_digits};

/// Of the largest member's wiring on a net (matching_wiring.py's module
/// says why): 10 %.
pub const WIRING: f64 = 0.10;

/// How much nearer, in nm, one terminal's entry must be to a contact than
/// another's for the contact to be its alone (`shares`): less is a tie, as
/// on a strip of diffusion between two fingers, whose contacts are both
/// fingers'.
pub const TIE_NM: f64 = 1.0;

/// A set of a network's nodes, as the Python's frozenset of them.
pub type Nodes = BTreeSet<usize>;

/// Where a device's terminal lets its current into a region of the cell
/// (inlets.py's `Inlets.inlets` and `entries`): the device, by its flat
/// name, the terminal, the region's key, where it enters, and whether the
/// terminal is its device's body (`Facts.body`), which carries no current
/// between the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Inlet {
    pub device: String,
    pub terminal: String,
    pub region: i64,
    pub entry: Rect,
    pub body: bool,
}

/// Why the rule stopped, as the Python raised it: what the network's build
/// or its conductances refused (`Refused`); a block of a unit's potentials
/// that won't invert, NumPy's LinAlgError; or a net that the cell draws no
/// network of, the KeyError of its name.
#[derive(Debug)]
pub enum Failure {
    Refused(Refused),
    Singular,
    NoNetwork(String),
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        Failure::Refused(refused)
    }
}

impl From<solve::Error> for Failure {
    fn from(error: solve::Error) -> Self {
        Failure::Refused(Refused::Solve(error))
    }
}

/// Maximum number of nets whose sparse factorization stays resident in
/// [`Wiring`] at once.
const MAX_CACHED_FACTORS: usize = 4;

/// Maximum combined unknown-row count kept resident across multiple cached
/// net factorizations; a single net larger than this still caches itself for
/// repeated groups on that net while evicting every other net's factor first.
const MAX_CACHED_FACTOR_NODES: usize = 250_000;

/// Soft memory budget for dense `m × m` unit potential blocks held
/// simultaneously during a solve pass in `solve_units` (16 MiB). Any single
/// unique unit whose own block exceeds this runs in its own batch of one.
const BLOCK_BUDGET_BYTES: usize = 16 * 1024 * 1024;

/// Cache key for a net's factored conductance matrix: the grounded node set
/// and any additional collapsed regions beyond the net's active dead-end
/// single-entry regions.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FactorKey {
    grounded: Nodes,
    extra_whole: Vec<i64>,
}

/// One cached sparse factorization of a net's grounded conductance matrix.
struct CachedFactor {
    key: FactorKey,
    rep: Vec<usize>,
    node: Nodes,
    row: HashMap<usize, usize>,
    factored: solve::Factored,
}

/// A cell's nets as the same wiring reads them (matching_wiring.py's
/// `Wiring`): the flat cell, poly meshed, with where each device's current
/// enters its poly; the PDK's rules and its technology; poly's typical
/// resistance per square; where each device's terminals enter the cell's
/// regions; the regions of resistors' heads that their classes' models
/// hold (`Inlets.held`); and each net's network, built when first asked
/// for.
pub struct Wiring {
    cell: Cell,
    rules: Rules,
    tech: Tech,
    poly: f64,
    inlets: Vec<Inlet>,
    held: HashSet<i64>,
    networks: HashMap<String, Network>,
    dead_end_regions: HashMap<String, HashSet<i64>>,
    /// Bounded LRU cache of sparse factorizations across nets (least-recently-
    /// used at index 0, most-recently-used at the back).
    factor_cache: Vec<(String, CachedFactor)>,
    max_factor_nodes: usize,
    #[cfg(test)]
    factor_count: usize,
    #[cfg(test)]
    peak_cached_factors: usize,
    #[cfg(test)]
    peak_cached_factor_nodes: usize,
    #[cfg(test)]
    mesh_size: em_network::MeshSize,
    #[cfg(test)]
    anchor: Option<em_network::RootAnchorOverride>,
}

impl Wiring {
    pub fn new(
        cell: Cell,
        rules: Rules,
        tech: Tech,
        poly: f64,
        inlets: Vec<Inlet>,
        held: HashSet<i64>,
    ) -> Wiring {
        Wiring {
            cell,
            rules,
            tech,
            poly,
            inlets,
            held,
            networks: HashMap::new(),
            dead_end_regions: HashMap::new(),
            factor_cache: Vec::new(),
            max_factor_nodes: MAX_CACHED_FACTOR_NODES,
            #[cfg(test)]
            factor_count: 0,
            #[cfg(test)]
            peak_cached_factors: 0,
            #[cfg(test)]
            peak_cached_factor_nodes: 0,
            #[cfg(test)]
            mesh_size: MESH_SIZE,
            #[cfg(test)]
            anchor: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_mesh_size(&mut self, size: em_network::MeshSize) {
        self.mesh_size = size;
        self.networks.clear();
        self.dead_end_regions.clear();
        self.factor_cache.clear();
    }

    #[cfg(test)]
    pub(crate) fn set_anchor(&mut self, anchor: Option<em_network::RootAnchorOverride>) {
        self.anchor = anchor;
        self.networks.clear();
        self.dead_end_regions.clear();
        self.factor_cache.clear();
    }

    #[cfg(test)]
    pub(crate) fn factor_count(&self) -> usize {
        self.factor_count
    }

    #[cfg(test)]
    pub(crate) fn set_max_factor_nodes(&mut self, max_nodes: usize) {
        self.max_factor_nodes = max_nodes;
    }

    #[cfg(test)]
    pub(crate) fn cached_factor_nets(&self) -> Vec<&str> {
        self.factor_cache
            .iter()
            .map(|(net, _)| net.as_str())
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn peak_cached_factors(&self) -> (usize, usize) {
        (self.peak_cached_factors, self.peak_cached_factor_nodes)
    }

    #[cfg(test)]
    pub(crate) fn insert_network(&mut self, network: Network) {
        self.dead_end_regions.remove(&network.net);
        self.factor_cache.retain(|(name, _)| name != &network.net);
        self.networks.insert(network.net.clone(), network);
    }

    /// `net`'s resistor network, as the cell names it, built the first time
    /// it is asked for, as network.py's `networks` built it of that net
    /// alone (without electromigration cross-sections, which wiring never
    /// reads).
    pub fn network(&mut self, net: &str) -> Result<&Network, Failure> {
        if !self.networks.contains_key(net) {
            let wanted = HashSet::from([net.to_string()]);
            #[cfg(test)]
            let found = em_network::networks_without_sections_with_anchor(
                &self.cell,
                &self.rules,
                self.mesh_size,
                MESH_ASPECT,
                Some(&wanted),
                self.anchor,
            )
            .map_err(Refused::Raised)?;
            #[cfg(not(test))]
            let found = em_network::networks_without_sections(
                &self.cell,
                &self.rules,
                MESH_SIZE,
                MESH_ASPECT,
                Some(&wanted),
            )
            .map_err(Refused::Raised)?;
            let network = (found.into_iter())
                .find(|network| network.net == net)
                .ok_or_else(|| Failure::NoNetwork(net.to_string()))?;
            self.networks.insert(net.to_string(), network);
        }
        Ok(&self.networks[net])
    }

    /// Computes each of `raw_units`' resistance to `raw_node` on `net`,
    /// collapsing dead-end single-entry regions disjoint from `raw_node`
    /// alongside `whole_regions` and reusing a bounded cross-net LRU cache of
    /// sparse factorizations when `(net, raw_node, extra_whole)` matches.
    fn resistances_for_net(
        &mut self,
        net: &str,
        raw_node: &Nodes,
        raw_units: &[Nodes],
        whole_regions: &[i64],
    ) -> Result<Vec<f64>, Failure> {
        let mut g_all_opt: Option<Vec<f64>> = None;
        if !self.dead_end_regions.contains_key(net) {
            let network = &self.networks[net];
            let g_all = conductances(network, &self.tech, Resistances::Typical, Some(self.poly))?;
            validate_edge_nodes(network, g_all.len())?;
            let dead_end = find_dead_end_regions(network, &g_all, &self.inlets);
            self.dead_end_regions.insert(net.to_string(), dead_end);
            g_all_opt = Some(g_all);
        }

        let network = &self.networks[net];
        let region_contacts: HashMap<i64, &Vec<(i64, em_network::Amount)>> = (network.contacts)
            .iter()
            .map(|(region, contacts)| (*region, contacts))
            .collect();
        let dead_end_regions = &self.dead_end_regions[net];
        let is_active_dead_end = |region: i64| -> bool {
            dead_end_regions.contains(&region)
                && region_contacts.get(&region).is_some_and(|contacts| {
                    !contacts
                        .iter()
                        .any(|&(k, _)| raw_node.contains(&(k as usize)))
                })
        };
        let merges_nodes = |region: i64| -> bool {
            region_contacts.get(&region).is_some_and(|contacts| {
                contacts
                    .first()
                    .is_some_and(|&(first, _)| contacts.iter().any(|&(k, _)| k != first))
            })
        };
        let mut extra_whole: Vec<i64> = whole_regions
            .iter()
            .copied()
            .filter(|&region| !is_active_dead_end(region) && merges_nodes(region))
            .collect();
        extra_whole.sort_unstable();
        extra_whole.dedup();
        let key = FactorKey {
            grounded: raw_node.clone(),
            extra_whole,
        };

        if let Some(pos) = self.factor_cache.iter().position(|(name, _)| name == net) {
            if self.factor_cache[pos].1.key == key {
                // Promote hit to MRU before solving.
                let entry = self.factor_cache.remove(pos);
                self.factor_cache.push(entry);
                let cached = &self.factor_cache.last().expect("just pushed").1;
                return solve_from_prepared(
                    &cached.factored,
                    &cached.rep,
                    &cached.node,
                    &cached.row,
                    raw_units,
                );
            }
            // Key changed on this net: release the stale factor before
            // preparing and building its replacement.
            self.factor_cache.remove(pos);
        }

        let g_all = match g_all_opt {
            Some(g_all) => g_all,
            None => conductances(network, &self.tech, Resistances::Typical, Some(self.poly))?,
        };
        let rep = joined_regions(
            network.nodes,
            &region_contacts,
            dead_end_regions,
            raw_node,
            &key.extra_whole,
        );
        let prepared = match prepare_system(network, &g_all, &rep, raw_node, raw_units)? {
            Prepared::Done(found) => return Ok(found),
            Prepared::Solve(prepared) => prepared,
        };
        // Evict LRU factors from other nets BEFORE calling `solve::factor` so
        // peak memory stays bounded across nets and stale/distant factors are
        // never co-resident with a new large factorization.
        let new_nodes = prepared.row.len();
        let mut cached_nodes: usize = self
            .factor_cache
            .iter()
            .map(|(_, entry)| entry.factored.n())
            .sum();
        while !self.factor_cache.is_empty()
            && (self.factor_cache.len() >= MAX_CACHED_FACTORS
                || cached_nodes.saturating_add(new_nodes) > self.max_factor_nodes)
        {
            let (_, evicted) = self.factor_cache.remove(0);
            cached_nodes = cached_nodes.saturating_sub(evicted.factored.n());
        }
        #[cfg(test)]
        {
            self.factor_count += 1;
            // Record pre-factor peak including the incoming factorization's size.
            let after_count = self.factor_cache.len() + 1;
            let after_nodes = cached_nodes.saturating_add(new_nodes);
            self.peak_cached_factors = self.peak_cached_factors.max(after_count);
            self.peak_cached_factor_nodes = self.peak_cached_factor_nodes.max(after_nodes);
        }
        let Some(factored) = solve::factor(
            network.nodes,
            &prepared.a64,
            &prepared.b64,
            &prepared.piece_nodes,
            &prepared.grounded,
            &prepared.g,
        )?
        else {
            return Ok(prepared.found);
        };
        let mut found = prepared.found;
        solve_units(
            &factored,
            &prepared.row,
            &prepared.node,
            &prepared.units,
            &mut found,
        )?;
        self.factor_cache.push((
            net.to_string(),
            CachedFactor {
                key,
                rep,
                node: prepared.node,
                row: prepared.row,
                factored,
            },
        ));
        Ok(found)
    }
}

/// A terminal that enters a region, by whose it is, with where it enters.
type Entry<'a> = (Whose<'a>, Rect);

/// Whose a terminal that enters a region is: a member's unit's, by its
/// member; another's, of the node on a net without a pin; or another's
/// that is not, a device's inside the placed cell whose port the net is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Whose<'a> {
    Member(&'a str),
    Other,
    Inside,
}

/// Where a group's cell is placed in the measured cell, below its top
/// (decisions/signoff.md, "A matched group from moderate up asks for the
/// same wiring, ..."): `prefix`, the flat names of the devices inside it
/// begin with (`cell_tree::flat_name(path, "")`, "XX1.XX3."), and `ports`,
/// its module's ports. On such a port's net without a pin, the node is the
/// terminals outside the cell, where the parent joins the port.
pub struct Placed<'a> {
    pub prefix: &'a str,
    pub ports: &'a [String],
}

/// A member's terminals, each with the net that it is on, as the module
/// names them, in their order.
pub type Terminals = Vec<(String, String)>;

fn terminal<'a>(of: &'a Terminals, name: &str) -> Option<&'a str> {
    of.iter()
        .find(|(t, _)| t == name)
        .map(|(_, net)| net.as_str())
}

/// The nets that every member is on, with the terminals that the rule
/// compares there (matching_wiring.py's `shared`), from each member's
/// terminals' nets (`members`, in their order): a net that is every
/// member's gate, by their gates; and a net that one of every member's
/// other terminals is on, a source or a drain, a or b, by those (the first
/// member's, in its order); in the order of their names. None where there
/// is no member, whose first the Python indexed.
pub fn shared(members: &[(String, Terminals)]) -> Option<Vec<(String, Vec<String>)>> {
    let (_, first) = members.first()?;
    let mut found: Vec<(String, Vec<String>)> = Vec::new();
    let gates: HashSet<Option<&str>> = members.iter().map(|(_, m)| terminal(m, "g")).collect();
    if gates.len() == 1
        && let Some(Some(gate)) = gates.into_iter().next()
    {
        found.push((gate.to_string(), vec!["g".to_string()]));
    }
    let ends: Vec<&str> = (first.iter())
        .map(|(t, _)| t.as_str())
        .filter(|&t| t != "g")
        .collect();
    let nets: BTreeSet<&str> = ends.iter().filter_map(|&t| terminal(first, t)).collect();
    for net in nets {
        let every =
            (members.iter()).all(|(_, m)| ends.iter().any(|&t| terminal(m, t) == Some(net)));
        if !found.iter().any(|(n, _)| n == net) && every {
            found.push((
                net.to_string(),
                ends.iter().map(|t| t.to_string()).collect(),
            ));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Some(found)
}

/// Each of a network's `nodes` to the node that stands for it where the
/// contacts of each of `regions` are joined (matching_wiring.py's
/// `_joined`): a region that one unit's terminal alone enters, which the
/// network keeps apart, as it lets a region's current in by its contacts,
/// is one node here, as the unit's terminal is the whole region. The same
/// union, by path halving, as the Python's, so that each node stands for
/// the same.
pub fn joined(nodes: usize, regions: &[Nodes]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..nodes).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for region in regions {
        let mut each = region.iter();
        let Some(&first) = each.next() else { continue };
        for &k in each {
            let root = find(&mut parent, k);
            parent[root] = find(&mut parent, first);
        }
    }
    (0..nodes).map(|k| find(&mut parent, k)).collect()
}

/// The pieces of a network of `nodes` nodes joined by the edges from `a`
/// to `b`: each node's piece, by a representative node of it.
fn pieces(nodes: usize, a: &[usize], b: &[usize]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..nodes).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for (&x, &y) in a.iter().zip(b) {
        let (rx, ry) = (find(&mut parent, x), find(&mut parent, y));
        if rx != ry {
            parent[rx] = ry;
        }
    }
    (0..nodes).map(|k| find(&mut parent, k)).collect()
}

/// The conductance to the node of a unit whose nodes are joined: the sum
/// of the entries of the inverse of their potentials' block, `block`, its
/// `m` rows held row after row, as the Python summed NumPy's `inv` of it,
/// here the sum of the solution of the block for a current of 1 A into
/// each node, the same sum, by Gaussian elimination with partial pivoting,
/// as LAPACK's LU pivots. Refuses a block whose LU meets a pivot of exactly
/// zero, as NumPy's LinAlgError.
pub fn joined_conductance(mut block: Vec<f64>, m: usize) -> Result<f64, Failure> {
    let mut x = Vec::new();
    x.try_reserve_exact(m)
        .map_err(|_| solve::Error::OutOfMemory)?;
    x.resize(m, 1.0);
    for column in 0..m {
        let mut pivot = column;
        for row in column + 1..m {
            if block[row * m + column].abs() > block[pivot * m + column].abs() {
                pivot = row;
            }
        }
        if block[pivot * m + column] == 0.0 {
            return Err(Failure::Singular);
        }
        if pivot != column {
            for k in 0..m {
                block.swap(column * m + k, pivot * m + k);
            }
            x.swap(column, pivot);
        }
        let diagonal = block[column * m + column];
        for row in column + 1..m {
            let factor = block[row * m + column] / diagonal;
            if factor != 0.0 {
                for k in column..m {
                    block[row * m + k] -= factor * block[column * m + k];
                }
                x[row] -= factor * x[column];
            }
        }
    }
    for column in (0..m).rev() {
        let mut value = x[column];
        for k in column + 1..m {
            value -= block[column * m + k] * x[k];
        }
        x[column] = value / block[column * m + column];
    }
    Ok(x.iter().sum())
}

fn validate_edge_nodes(network: &Network, g_len: usize) -> Result<(), Failure> {
    let n = network.nodes;
    let check = |k: i64| -> Result<(), Failure> {
        usize::try_from(k)
            .ok()
            .filter(|&u| u < n)
            .map(|_| ())
            .ok_or_else(|| solve::Error::Shape(format!("node {k} of {n}")).into())
    };
    for (&from, &to) in network.a.iter().zip(&network.b).take(g_len) {
        check(from)?;
        check(to)?;
    }
    Ok(())
}

/// Maximum allowed scale ratio (`max_net_diag / min_net_pos_g` across the net
/// and `|S| * max_{u ∈ S} abs_diag[u] / min_conductance` per region `S`) for
/// collapsing a dead-end single-entry region `S`. With IEEE-754 unit roundoff
/// `u = 2^-53 ≈ 1.11e-16`, keeping both ratios at or below `1e7` bounds the
/// floating-point perturbation from eliminating `S` to `O(1e-9)` relative to
/// the net's smallest positive conductance and the region's boundary (well
/// inside `NOISE = 1e-7`), retaining the uncontracted system whenever an
/// extreme conductance ratio anywhere in the net could shift a finite answer
/// or mask a failure.
const MAX_DEAD_END_CONDITION: f64 = 1e7;

/// Regions in `network.contacts` whose nodes can be collapsed unconditionally
/// whenever none of their nodes is grounded:
/// - every non-self-loop edge in the network has strictly positive finite
///   conductance, every node's incident conductance sum is finite, and the
///   whole-network ratio `max_u abs_diag[u] / min_net_pos_g` stays within
///   [`MAX_DEAD_END_CONDITION`] (so contraction never touches a malformed or
///   globally ill-conditioned net);
/// - at least two distinct nodes in `0..network.nodes`;
/// - disjoint from every other region in `network.contacts`;
/// - entered by at most one inlet in `inlets`;
/// - all edges between the region `S` and `V \ S` attach to a single
///   boundary vertex `v ∈ S`;
/// - `|S| * max_{u ∈ S} abs_diag[u]` stays within [`MAX_DEAD_END_CONDITION`]
///   times the boundary conductance, the smallest edge incident to `S`, and
///   the smallest positive finite edge conductance in the network;
/// - every vertex of `S` belongs to one connected component under internal
///   edges.
fn find_dead_end_regions(network: &Network, g_all: &[f64], inlets: &[Inlet]) -> HashSet<i64> {
    let n = network.nodes;
    if n == 0 || network.contacts.is_empty() {
        return HashSet::new();
    }
    let mut inlet_count: HashMap<i64, usize> = HashMap::new();
    for inlet in inlets {
        *inlet_count.entry(inlet.region).or_default() += 1;
    }
    let mut by_key: HashMap<i64, &Vec<(i64, em_network::Amount)>> = HashMap::new();
    for (region, contacts) in &network.contacts {
        by_key.insert(*region, contacts);
    }
    let mut sorted_keys: Vec<i64> = by_key.keys().copied().collect();
    sorted_keys.sort_unstable();
    let mut regions: Vec<(i64, Vec<usize>)> = Vec::with_capacity(sorted_keys.len());
    // `owner[u]`: -1 = none, >= 0 = unique region index, -2 = shared by 2+ regions.
    let mut owner: Vec<i32> = vec![-1; n];
    let mut eligible: Vec<bool> = Vec::with_capacity(sorted_keys.len());
    for key in sorted_keys {
        let contacts = by_key[&key];
        let idx = regions.len();
        let mut nodes: Vec<usize> = Vec::with_capacity(contacts.len());
        let mut ok = inlet_count.get(&key).copied().unwrap_or(0) <= 1;
        for &(k, _) in contacts {
            if let Some(u) = usize::try_from(k).ok().filter(|&u| u < n) {
                nodes.push(u);
            } else {
                ok = false;
            }
        }
        nodes.sort_unstable();
        nodes.dedup();
        if nodes.len() < 2 {
            ok = false;
        }
        let idx_i32 = i32::try_from(idx).unwrap_or(-2);
        if idx_i32 < 0 {
            ok = false;
        }
        for &u in &nodes {
            if owner[u] == -1 {
                owner[u] = idx_i32;
            } else {
                owner[u] = -2;
            }
        }
        regions.push((key, nodes));
        eligible.push(ok);
    }
    for (idx, (_, nodes)) in regions.iter().enumerate() {
        if eligible[idx] && nodes.iter().any(|&u| owner[u] != idx as i32) {
            eligible[idx] = false;
        }
    }
    let mut abs_diag: Vec<f64> = vec![0.0; n];
    let mut boundary: Vec<Option<usize>> = vec![None; regions.len()];
    let mut boundary_g: Vec<f64> = vec![0.0; regions.len()];
    let mut min_edge: Vec<f64> = vec![f64::INFINITY; regions.len()];
    let mut min_net_pos_g = f64::INFINITY;
    let mut has_bad_edge = false;
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    for ((&from, &to), &g) in network.a.iter().zip(&network.b).zip(g_all) {
        let (Ok(x), Ok(y)) = (usize::try_from(from), usize::try_from(to)) else {
            continue;
        };
        if x >= n || y >= n || x == y {
            continue;
        }
        if !g.is_finite() || g <= 0.0 {
            has_bad_edge = true;
            continue;
        }
        min_net_pos_g = min_net_pos_g.min(g);
        abs_diag[x] += g;
        abs_diag[y] += g;
        let (ox, oy) = (owner[x], owner[y]);
        if ox >= 0 && ox == oy {
            let idx = ox as usize;
            if eligible[idx] {
                min_edge[idx] = min_edge[idx].min(g);
                let (rx, ry) = (find(&mut parent, x), find(&mut parent, y));
                if rx != ry {
                    parent[rx] = ry;
                }
            }
        } else {
            if ox >= 0 {
                let idx = ox as usize;
                if eligible[idx] {
                    match boundary[idx] {
                        None => boundary[idx] = Some(x),
                        Some(v) if v != x => eligible[idx] = false,
                        _ => {}
                    }
                    boundary_g[idx] += g;
                    min_edge[idx] = min_edge[idx].min(g);
                }
            }
            if oy >= 0 {
                let idx = oy as usize;
                if eligible[idx] {
                    match boundary[idx] {
                        None => boundary[idx] = Some(y),
                        Some(v) if v != y => eligible[idx] = false,
                        _ => {}
                    }
                    boundary_g[idx] += g;
                    min_edge[idx] = min_edge[idx].min(g);
                }
            }
        }
    }
    if has_bad_edge || !min_net_pos_g.is_finite() || min_net_pos_g <= 0.0 {
        return HashSet::new();
    }
    let max_net_diag = abs_diag.iter().copied().fold(0.0f64, f64::max);
    if !max_net_diag.is_finite() || max_net_diag > MAX_DEAD_END_CONDITION * min_net_pos_g {
        return HashSet::new();
    }
    let mut dead_end = HashSet::new();
    for (idx, (key, nodes)) in regions.iter().enumerate() {
        if !eligible[idx] || boundary[idx].is_none() {
            continue;
        }
        let max_diag = nodes.iter().fold(0.0f64, |m, &u| m.max(abs_diag[u]));
        let scale = (nodes.len() as f64) * max_diag;
        let b_g = boundary_g[idx];
        let min_g = min_edge[idx];
        if !scale.is_finite()
            || !b_g.is_finite()
            || b_g <= 0.0
            || !min_g.is_finite()
            || min_g <= 0.0
            || scale > MAX_DEAD_END_CONDITION * b_g
            || scale > MAX_DEAD_END_CONDITION * min_g
            || scale > MAX_DEAD_END_CONDITION * min_net_pos_g
        {
            continue;
        }
        let root = find(&mut parent, nodes[0]);
        if nodes[1..].iter().all(|&u| find(&mut parent, u) == root) {
            dead_end.insert(*key);
        }
    }
    dead_end
}

fn joined_regions(
    nodes: usize,
    region_contacts: &HashMap<i64, &Vec<(i64, em_network::Amount)>>,
    dead_end_regions: &HashSet<i64>,
    raw_node: &Nodes,
    extra_whole: &[i64],
) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..nodes).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    let mut collapse = |contacts: &[(i64, em_network::Amount)]| {
        let Some(first) = contacts.iter().map(|&(k, _)| k as usize).min() else {
            return;
        };
        for &(k, _) in contacts {
            let root = find(&mut parent, k as usize);
            parent[root] = find(&mut parent, first);
        }
    };
    let mut dead_end_sorted: Vec<i64> = dead_end_regions.iter().copied().collect();
    dead_end_sorted.sort_unstable();
    for region in dead_end_sorted {
        if let Some(contacts) = region_contacts.get(&region)
            && !contacts
                .iter()
                .any(|&(k, _)| raw_node.contains(&(k as usize)))
        {
            collapse(contacts);
        }
    }
    for &region in extra_whole {
        if let Some(contacts) = region_contacts.get(&region) {
            collapse(contacts);
        }
    }
    (0..nodes).map(|k| find(&mut parent, k)).collect()
}

struct PreparedSystem {
    a64: Vec<i64>,
    b64: Vec<i64>,
    g: Vec<f64>,
    piece_nodes: Vec<usize>,
    grounded: Vec<usize>,
    node: Nodes,
    units: Vec<Nodes>,
    row: HashMap<usize, usize>,
    found: Vec<f64>,
}

enum Prepared {
    Done(Vec<f64>),
    Solve(Box<PreparedSystem>),
}

fn prepare_system(
    network: &Network,
    g_all: &[f64],
    rep: &[usize],
    raw_node: &Nodes,
    raw_units: &[Nodes],
) -> Result<Prepared, Failure> {
    let n = network.nodes;
    let at = |k: i64| -> Result<usize, Failure> {
        usize::try_from(k)
            .ok()
            .filter(|&k| k < n)
            .map(|k| rep[k])
            .ok_or_else(|| solve::Error::Shape(format!("node {k} of {n}")).into())
    };
    let (mut a, mut b, mut g) = (Vec::new(), Vec::new(), Vec::new());
    for ((&from, &to), &conductance) in network.a.iter().zip(&network.b).zip(g_all) {
        let (x, y) = (at(from)?, at(to)?);
        if x != y {
            a.push(x);
            b.push(y);
            g.push(conductance);
        }
    }
    let node: Nodes = raw_node.iter().map(|&k| rep[k]).collect();
    let units: Vec<Nodes> = (raw_units.iter())
        .map(|unit| unit.iter().map(|&k| rep[k]).collect())
        .collect();
    let piece = pieces(n, &a, &b);
    let reached: HashSet<usize> = node.iter().map(|&k| piece[k]).collect();
    let reps: BTreeSet<usize> = rep.iter().copied().collect();
    let kept: Vec<usize> = (reps.into_iter())
        .filter(|k| !node.contains(k) && reached.contains(&piece[*k]))
        .collect();
    let row: HashMap<usize, usize> = kept.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let touches = |unit: &Nodes| unit.iter().any(|k| node.contains(k));
    let has_terminal = units
        .iter()
        .filter(|unit| !touches(unit))
        .flat_map(|unit| unit.iter())
        .any(|k| row.contains_key(k));
    let found: Vec<f64> = (units.iter())
        .map(|unit| if touches(unit) { 0.0 } else { f64::INFINITY })
        .collect();
    if !has_terminal {
        return Ok(Prepared::Done(found));
    }
    // The node held at 0 V, and the pieces of the net that reach it.
    let piece_nodes: Vec<usize> = kept.iter().chain(&node).copied().collect();
    let grounded: Vec<usize> = node.iter().copied().collect();
    let a64: Vec<i64> = a.iter().map(|&k| k as i64).collect();
    let b64: Vec<i64> = b.iter().map(|&k| k as i64).collect();
    Ok(Prepared::Solve(Box::new(PreparedSystem {
        a64,
        b64,
        g,
        piece_nodes,
        grounded,
        node,
        units,
        row,
        found,
    })))
}

struct UniqueUnit<'u> {
    unit: &'u Nodes,
    unit_indices: Vec<usize>,
    entries: usize,
    bytes: usize,
}

struct ActiveUnit {
    rows: Vec<usize>,
    block: Vec<f64>,
}

/// Solves one right-hand side column at a time for each unique terminal node,
/// deduplicating identical unit contact sets, bounding simultaneous dense
/// `m × m` unit blocks to [`BLOCK_BUDGET_BYTES`] (with fallible allocations),
/// and joining each unit's nodes via [`joined_conductance`].
fn solve_units(
    factored: &solve::Factored,
    row: &HashMap<usize, usize>,
    node: &Nodes,
    units: &[Nodes],
    found: &mut [f64],
) -> Result<(), Failure> {
    solve_units_with_budget(factored, row, node, units, found, BLOCK_BUDGET_BYTES).map(|_| ())
}

#[cfg_attr(not(test), allow(dead_code))]
struct SolveUnitsStats {
    unique_units: usize,
    batches: usize,
    peak_block_bytes: usize,
}

fn solve_units_with_budget(
    factored: &solve::Factored,
    row: &HashMap<usize, usize>,
    node: &Nodes,
    units: &[Nodes],
    found: &mut [f64],
    block_budget_bytes: usize,
) -> Result<SolveUnitsStats, Failure> {
    let touches = |unit: &Nodes| unit.iter().any(|k| node.contains(k));
    let mut unique_units: Vec<UniqueUnit<'_>> = Vec::new();
    let mut unique_map: HashMap<&Nodes, usize> = HashMap::new();
    // Sorted set of every reached terminal node across all non-touching units
    // (including partial units), preserving the batch solver's exact column
    // numbering, overflow diagnostic index, and sparse-before-dense error
    // precedence.
    let mut terminal_set: BTreeSet<usize> = BTreeSet::new();
    for (i, unit) in units.iter().enumerate() {
        if touches(unit) {
            continue;
        }
        for &k in unit {
            if row.contains_key(&k) {
                terminal_set.insert(k);
            }
        }
        if !unit.iter().all(|k| row.contains_key(k)) {
            continue;
        }
        if let Some(&u_idx) = unique_map.get(unit) {
            unique_units[u_idx].unit_indices.push(i);
            continue;
        }
        let m = unit.len();
        let entries = m.checked_mul(m).ok_or(solve::Error::OutOfMemory)?;
        let bytes = entries
            .checked_mul(std::mem::size_of::<f64>())
            .ok_or(solve::Error::OutOfMemory)?;
        let u_idx = unique_units.len();
        unique_map.insert(unit, u_idx);
        unique_units.push(UniqueUnit {
            unit,
            unit_indices: vec![i],
            entries,
            bytes,
        });
    }
    if unique_units.is_empty() && terminal_set.is_empty() {
        return Ok(SolveUnitsStats {
            unique_units: 0,
            batches: 0,
            peak_block_bytes: 0,
        });
    }
    let terminal: Vec<usize> = terminal_set.into_iter().collect();
    let col_index: HashMap<usize, usize> =
        terminal.iter().enumerate().map(|(j, &c)| (c, j)).collect();
    let mut batch_ranges: Vec<(usize, usize, usize)> = Vec::new();
    let mut pos = 0usize;
    while pos < unique_units.len() {
        let mut end = pos + 1;
        let mut batch_bytes = unique_units[pos].bytes;
        while end < unique_units.len()
            && let Some(next) = batch_bytes.checked_add(unique_units[end].bytes)
            && next <= block_budget_bytes
        {
            batch_bytes = next;
            end += 1;
        }
        batch_ranges.push((pos, end, batch_bytes));
        pos = end;
    }
    let rows = factored.n();
    let mut rhs = Vec::new();
    rhs.try_reserve_exact(rows)
        .map_err(|_| solve::Error::OutOfMemory)?;
    rhs.resize(rows, 0.0);
    let mut workspace = factored.workspace(1)?;

    // Fast path (<= 1 batch): solve every terminal column once in exact sorted
    // order, scattering into the single batch's blocks before any dense solve.
    if batch_ranges.len() <= 1 {
        let mut batch_active: Vec<ActiveUnit> = Vec::new();
        let mut by_col: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        let mut peak_block_bytes = 0usize;
        if let Some(&(start, end, batch_bytes)) = batch_ranges.first() {
            peak_block_bytes = batch_bytes;
            let slice = &unique_units[start..end];
            batch_active
                .try_reserve_exact(slice.len())
                .map_err(|_| solve::Error::OutOfMemory)?;
            for (local_idx, u) in slice.iter().enumerate() {
                let mut unit_rows = Vec::new();
                unit_rows
                    .try_reserve_exact(u.unit.len())
                    .map_err(|_| solve::Error::OutOfMemory)?;
                for (col_pos, &k) in u.unit.iter().enumerate() {
                    unit_rows.push(row[&k]);
                    by_col.entry(k).or_default().push((local_idx, col_pos));
                }
                let mut block = Vec::new();
                block
                    .try_reserve_exact(u.entries)
                    .map_err(|_| solve::Error::OutOfMemory)?;
                block.resize(u.entries, 0.0);
                batch_active.push(ActiveUnit {
                    rows: unit_rows,
                    block,
                });
            }
        }
        for (j, &c) in terminal.iter().enumerate() {
            rhs.fill(0.0);
            rhs[row[&c]] = 1.0;
            factored.solve_column_with(&mut rhs, j, &mut workspace)?;
            if let Some(targets) = by_col.get(&c) {
                for &(local_idx, col_pos) in targets {
                    let active = &mut batch_active[local_idx];
                    let m = active.rows.len();
                    for (row_pos, &r_row) in active.rows.iter().enumerate() {
                        active.block[row_pos * m + col_pos] = rhs[r_row];
                    }
                }
            }
        }
        drop(by_col);
        for (active, u) in batch_active.into_iter().zip(&unique_units) {
            let m = active.rows.len();
            // The unit's nodes joined: its conductance to the node is the sum
            // of the inverse of their potentials' block.
            let r = 1.0 / joined_conductance(active.block, m)?;
            for &unit_index in &u.unit_indices {
                found[unit_index] = r;
            }
        }
        return Ok(SolveUnitsStats {
            unique_units: unique_units.len(),
            batches: batch_ranges.len(),
            peak_block_bytes,
        });
    }

    // Multi-batch path: bound resident dense blocks to `block_budget_bytes`
    // while preserving exact lowest-index sparse overflow reporting and
    // deferring dense `Singular` errors until every sparse column is checked.
    let mut checked_cols = Vec::new();
    checked_cols
        .try_reserve_exact(terminal.len())
        .map_err(|_| solve::Error::OutOfMemory)?;
    checked_cols.resize(terminal.len(), false);
    let mut deferred_singular = false;
    let mut batches = 0usize;
    let mut peak_block_bytes = 0usize;
    for &(start, end, batch_bytes) in &batch_ranges {
        batches += 1;
        peak_block_bytes = peak_block_bytes.max(batch_bytes);
        let slice = &unique_units[start..end];
        let mut batch_active: Vec<ActiveUnit> = Vec::new();
        batch_active
            .try_reserve_exact(slice.len())
            .map_err(|_| solve::Error::OutOfMemory)?;
        let mut batch_cols: BTreeSet<usize> = BTreeSet::new();
        let mut by_col: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        for (local_idx, u) in slice.iter().enumerate() {
            let mut unit_rows = Vec::new();
            unit_rows
                .try_reserve_exact(u.unit.len())
                .map_err(|_| solve::Error::OutOfMemory)?;
            for (col_pos, &k) in u.unit.iter().enumerate() {
                unit_rows.push(row[&k]);
                batch_cols.insert(k);
                by_col.entry(k).or_default().push((local_idx, col_pos));
            }
            let mut block = Vec::new();
            block
                .try_reserve_exact(u.entries)
                .map_err(|_| solve::Error::OutOfMemory)?;
            block.resize(u.entries, 0.0);
            batch_active.push(ActiveUnit {
                rows: unit_rows,
                block,
            });
        }
        for &c in &batch_cols {
            let j = col_index[&c];
            rhs.fill(0.0);
            rhs[row[&c]] = 1.0;
            if let Err(err) = factored.solve_column_with(&mut rhs, j, &mut workspace) {
                // Verify all earlier unchecked columns first so the lowest
                // failing logical column index is always reported.
                for (k, &prev_c) in terminal[..j].iter().enumerate() {
                    if !checked_cols[k] {
                        rhs.fill(0.0);
                        rhs[row[&prev_c]] = 1.0;
                        factored.solve_column_with(&mut rhs, k, &mut workspace)?;
                        checked_cols[k] = true;
                    }
                }
                return Err(err.into());
            }
            checked_cols[j] = true;
            for &(local_idx, col_pos) in &by_col[&c] {
                let active = &mut batch_active[local_idx];
                let m = active.rows.len();
                for (row_pos, &r_row) in active.rows.iter().enumerate() {
                    active.block[row_pos * m + col_pos] = rhs[r_row];
                }
            }
        }
        drop(by_col);
        drop(batch_cols);
        for (active, u) in batch_active.into_iter().zip(slice) {
            let m = active.rows.len();
            // The unit's nodes joined: its conductance to the node is the sum
            // of the inverse of their potentials' block.
            match joined_conductance(active.block, m) {
                Ok(g) => {
                    let r = 1.0 / g;
                    for &unit_index in &u.unit_indices {
                        found[unit_index] = r;
                    }
                }
                Err(Failure::Singular) => {
                    // Defer dense singularity until all sparse columns have
                    // been verified for `NotFinite`.
                    deferred_singular = true;
                    break;
                }
                Err(other) => return Err(other),
            }
        }
        if deferred_singular {
            break;
        }
    }
    for (j, &c) in terminal.iter().enumerate() {
        if !checked_cols[j] {
            rhs.fill(0.0);
            rhs[row[&c]] = 1.0;
            factored.solve_column_with(&mut rhs, j, &mut workspace)?;
            checked_cols[j] = true;
        }
    }
    if deferred_singular {
        return Err(Failure::Singular);
    }
    Ok(SolveUnitsStats {
        unique_units: unique_units.len(),
        batches,
        peak_block_bytes,
    })
}

fn solve_from_prepared(
    factored: &solve::Factored,
    rep: &[usize],
    node: &Nodes,
    row: &HashMap<usize, usize>,
    raw_units: &[Nodes],
) -> Result<Vec<f64>, Failure> {
    let units: Vec<Nodes> = (raw_units.iter())
        .map(|unit| unit.iter().map(|&k| rep[k]).collect())
        .collect();
    let touches = |unit: &Nodes| unit.iter().any(|k| node.contains(k));
    let mut found: Vec<f64> = (units.iter())
        .map(|unit| if touches(unit) { 0.0 } else { f64::INFINITY })
        .collect();
    solve_units(factored, row, node, &units, &mut found)?;
    Ok(found)
}

/// Each of `units`' resistance to `node` in `network` (matching_wiring.py's
/// `_resistances`), each a set of the network's nodes, as `node` is, in
/// ohms at the typical resistances, poly's at `poly` per square, each
/// unit's nodes joined, and the contacts of each of `whole`, a region that
/// one unit's terminal alone enters (`joined`): 0 where a unit touches the
/// node, infinite where neither the metal nor its region joins them.
pub fn resistances(
    network: &Network,
    tech: &Tech,
    poly: f64,
    node: &Nodes,
    units: &[Nodes],
    whole: &[Nodes],
) -> Result<Vec<f64>, Failure> {
    let rep = joined(network.nodes, whole);
    let g_all = conductances(network, tech, Resistances::Typical, Some(poly))?;
    let prepared = match prepare_system(network, &g_all, &rep, node, units)? {
        Prepared::Done(found) => return Ok(found),
        Prepared::Solve(prepared) => prepared,
    };
    let Some(factored) = solve::factor(
        network.nodes,
        &prepared.a64,
        &prepared.b64,
        &prepared.piece_nodes,
        &prepared.grounded,
        &prepared.g,
    )?
    else {
        return Ok(prepared.found);
    };
    let mut found = prepared.found;
    solve_units(
        &factored,
        &prepared.row,
        &prepared.node,
        &prepared.units,
        &mut found,
    )?;
    Ok(found)
}

/// Where each node that a cut of `network` ends at is, in nm
/// (matching_wiring.py's `_places`): the cut's middle, as a contact's node,
/// below its cut, is its cut's alone; the first cut's of a node at two.
pub fn places(network: &Network) -> HashMap<i64, (f64, f64)> {
    let mut found = HashMap::new();
    for (k, cut) in network.cuts.iter().enumerate() {
        for node in [network.a[k], network.b[k]] {
            found.entry(node).or_insert((cut.x_nm, cut.y_nm));
        }
    }
    found
}

/// Python's `max` of three floats: the first unless a later is larger.
fn python_max3(a: f64, b: f64, c: f64) -> f64 {
    let mut found = a;
    for value in [b, c] {
        if value > found {
            found = value;
        }
    }
    found
}

/// How far `place` is from `rect`, in nm: 0 inside it, measured with the
/// portable `hypot` (`//third_party/cpython:portable_hypot`).
pub fn apart((x, y): (f64, f64), rect: &Rect) -> f64 {
    portable_hypot::hypot(&[
        python_max3(rect.x0 as f64 - x, 0.0, x - rect.x1 as f64),
        python_max3(rect.y0 as f64 - y, 0.0, y - rect.y1 as f64),
    ])
}

/// NumPy's `min` of `values`: NaN where one is NaN.
fn numpy_min(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut found = f64::INFINITY;
    for value in values {
        if value.is_nan() {
            return f64::NAN;
        }
        found = found.min(value);
    }
    found
}

/// Of a region's contacts, the nodes `contacts`, which of them each of the
/// terminals that enter the region at `entries` takes for its own
/// (matching_wiring.py's `_shares`): a terminal that enters it alone,
/// every one; of several, each the contacts nearer its entry than any
/// other's (`TIE_NM`), a contact as near two being both's, or, where it has
/// none, those nearest it. Where the region is a plate or a gate's face,
/// whose nodes no cut places, every terminal takes every one.
pub fn shares(
    contacts: &[i64],
    entries: &[Rect],
    places: &HashMap<i64, (f64, f64)>,
) -> Vec<BTreeSet<i64>> {
    if entries.len() == 1 || !contacts.iter().all(|k| places.contains_key(k)) {
        return vec![contacts.iter().copied().collect(); entries.len()];
    }
    let apart: Vec<Vec<f64>> = (entries.iter())
        .map(|e| contacts.iter().map(|k| apart(places[k], e)).collect())
        .collect();
    let least: Vec<f64> = (0..contacts.len())
        .map(|k| numpy_min(apart.iter().map(|row| row[k])))
        .collect();
    (apart.iter())
        .map(|row| {
            let own: BTreeSet<i64> = (0..contacts.len())
                .filter(|&k| row[k] <= least[k] + TIE_NM)
                .map(|k| contacts[k])
                .collect();
            if !own.is_empty() {
                return own;
            }
            let nearest = numpy_min(row.iter().copied());
            (0..contacts.len())
                .filter(|&k| row[k] <= nearest + TIE_NM)
                .map(|k| contacts[k])
                .collect()
        })
        .collect()
}

/// A member's wiring per unit from its units' resistances to the node
/// (matching_wiring.py's `per_unit`): their harmonic mean, n / sum(1 / R),
/// the member's units in parallel to the node, times their number; 0 where
/// a unit is at the node.
pub fn per_unit(resistances: &[f64]) -> f64 {
    if resistances.contains(&0.0) {
        return 0.0;
    }
    resistances.len() as f64 / resistances.iter().map(|r| 1.0 / r).sum::<f64>()
}

/// The rule's verdict (matching_report.proto's `MatchingRule`, its name,
/// limit and unit the caller's): how far apart the worst net's wiring is,
/// in percent of the largest's, None where no net was compared, whether it
/// passes, and its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub value: Option<f64>,
    pub passed: bool,
    pub detail: String,
}

/// Two spreads tied, of which the first is named (decisions/signoff.md,
/// "Of tied places, the first is named, ..."): equal, or within `TIES` of
/// the larger, or both within `NOISE` of nought, as the electromigration
/// check's ties.py ties its figures; an infinite spread, of a net not
/// measured, only with another.
pub fn tied(a: f64, b: f64) -> bool {
    a == b
        || (a.is_finite()
            && b.is_finite()
            && ((a - b).abs() <= TIES * a.abs().max(b.abs())
                || (a.abs() <= NOISE && b.abs() <= NOISE)))
}

/// Spreads within this of the larger are tied (ties.py's `TIES`).
pub const TIES: f64 = 1e-6;

/// Spreads both within this of nought are tied (ties.py's `NOISE`): the
/// members alike to the solve's rounding.
pub const NOISE: f64 = 1e-7;

/// Python's `max` of `values`: the first unless a later is larger.
fn python_max(values: &[f64]) -> f64 {
    let mut found = values[0];
    for &value in &values[1..] {
        if value > found {
            found = value;
        }
    }
    found
}

/// Python's `min` of `values`: the first unless a later is smaller.
fn python_min(values: &[f64]) -> f64 {
    let mut found = values[0];
    for &value in &values[1..] {
        if value < found {
            found = value;
        }
    }
    found
}

/// The rule of a group (matching_wiring.py's `same_wiring`), whose members'
/// terminals are on the nets that `members` gives, each member's by
/// terminal, as their module names them, the nets that they share
/// (`shared`) by the measured cell's names (`named`), and their devices by
/// the measured cell's flat names (`flat`, each a device's flat name and
/// its member); and how far apart the members' wiring is on each net that
/// they share, in percent, by their module's name for it. `wiring` reads
/// the cell's nets, None only where the members share none; `placed` says
/// where the group's cell is placed below the measured cell's top, None at
/// its top; `unit` names a member's units in words ("finger").
pub fn same_wiring(
    mut wiring: Option<&mut Wiring>,
    flat: &[(String, String)],
    members: &[(String, Terminals)],
    nets: &[(String, Vec<String>)],
    named: &HashMap<String, String>,
    placed: Option<&Placed<'_>>,
    unit: &str,
) -> Result<(Verdict, Vec<(String, f64)>), Failure> {
    let flat: HashMap<&str, &str> = (flat.iter())
        .map(|(device, member)| (device.as_str(), member.as_str()))
        .collect();
    let of_member: HashMap<&str, &Terminals> = (members.iter())
        .map(|(m, terminals)| (m.as_str(), terminals))
        .collect();
    // Each net's spread, of the members' wiring, with its words, in the
    // nets' order.
    let mut each_net: Vec<(f64, String)> = Vec::new();
    let mut spreads: Vec<(String, f64)> = Vec::new();
    let mut alone: Vec<String> = Vec::new();
    let mut unjoined: Vec<String> = Vec::new();
    for (local, compared) in nets {
        let net = named[local].as_str();
        let wiring = (wiring.as_deref_mut()).expect("a shared net's wiring");
        wiring.network(net)?;
        let network = &wiring.networks[net];
        let region_contacts: HashMap<i64, &Vec<(i64, em_network::Amount)>> = (network.contacts)
            .iter()
            .map(|(region, contacts)| (*region, contacts))
            .collect();
        // Where the net is a port of a cell placed below the top, the
        // flat names' prefix of the devices inside it, whose other
        // terminals are no node: the parent joins the port outside it.
        let inside = placed.filter(|p| p.ports.contains(local)).map(|p| p.prefix);
        // The terminals that enter each region of the net, each a member's
        // unit's, by its member, or another's, with where it enters, the
        // regions in the order first entered.
        let mut entering: Vec<(i64, Vec<Entry<'_>>)> = Vec::new();
        let mut entered: HashMap<i64, usize> = HashMap::new();
        for inlet in &wiring.inlets {
            if region_contacts
                .get(&inlet.region)
                .is_none_or(|c| c.is_empty())
            {
                continue;
            }
            let member = flat.get(inlet.device.as_str()).copied();
            let ours = member.filter(|m| {
                compared.contains(&inlet.terminal)
                    && (of_member.get(m))
                        .is_some_and(|t| terminal(t, &inlet.terminal) == Some(local.as_str()))
            });
            let who = match ours {
                Some(m) => Whose::Member(m),
                None if inlet.body => continue,
                None if inside.is_some_and(|p| inlet.device.starts_with(p)) => Whose::Inside,
                None => Whose::Other,
            };
            let at = *entered.entry(inlet.region).or_insert_with(|| {
                entering.push((inlet.region, Vec::new()));
                entering.len() - 1
            });
            entering[at].1.push((who, inlet.entry));
        }
        let pins: Nodes = (network.pins.iter())
            .flat_map(|exits| exits[0].nodes.iter().map(|&k| k as usize))
            .collect();
        let has_pins = !pins.is_empty();
        let mut cut_places: Option<HashMap<i64, (f64, f64)>> = None;
        let mut units: HashMap<&str, Vec<Nodes>> = HashMap::new();
        let mut others: Nodes = Nodes::new();
        let mut whole_regions: Vec<i64> = Vec::new();
        let as_nodes = |set: &BTreeSet<i64>| -> Nodes { set.iter().map(|&k| k as usize).collect() };
        for (region, found_entries) in &entering {
            let has_member = (found_entries.iter()).any(|(w, _)| matches!(w, Whose::Member(_)));
            if has_member || !has_pins {
                if found_entries.len() == 1 {
                    let share: Nodes = region_contacts[region]
                        .iter()
                        .map(|&(k, _)| k as usize)
                        .collect();
                    match found_entries[0].0 {
                        Whose::Member(m) => units.entry(m).or_default().push(share),
                        Whose::Other => others.extend(share),
                        Whose::Inside => {}
                    }
                } else {
                    let places = cut_places.get_or_insert_with(|| places(network));
                    let contacts: Vec<i64> =
                        region_contacts[region].iter().map(|(k, _)| *k).collect();
                    let rects: Vec<Rect> = found_entries.iter().map(|(_, e)| *e).collect();
                    let found_shares = shares(&contacts, &rects, places);
                    for ((member, _), share) in found_entries.iter().zip(&found_shares) {
                        match member {
                            Whose::Member(m) => units.entry(m).or_default().push(as_nodes(share)),
                            Whose::Other => others.extend(as_nodes(share)),
                            Whose::Inside => {}
                        }
                    }
                }
            }
            // A region that one unit alone enters, and a head that its
            // model holds, whoever's, is one node.
            if wiring.held.contains(region)
                || (found_entries.len() == 1 && matches!(found_entries[0].0, Whose::Member(_)))
            {
                whole_regions.push(*region);
            }
        }
        let node = if has_pins { pins } else { others };
        if node.is_empty() {
            alone.push(net.to_string());
            continue;
        }
        let place = if has_pins { "pin" } else { "other terminals" };
        let none: Vec<Nodes> = Vec::new();
        let units_of = |m: &str| units.get(m).unwrap_or(&none);
        let every: Vec<Nodes> = (members.iter())
            .flat_map(|(m, _)| units_of(m).iter().cloned())
            .collect();
        let mut resistances = wiring
            .resistances_for_net(net, &node, &every, &whole_regions)?
            .into_iter();
        let found: Vec<(&str, Vec<f64>)> = (members.iter())
            .map(|(m, _)| {
                let rs = units_of(m)
                    .iter()
                    .map(|_| resistances.next().unwrap_or(f64::NAN));
                (m.as_str(), rs.collect())
            })
            .collect();
        let joined = found
            .iter()
            .flat_map(|(_, rs)| rs)
            .filter(|r| **r < f64::INFINITY)
            .count();
        if joined == 0 {
            // No metal joins any member to the node, as in a cell not yet
            // routed: there is no wiring to weigh.
            unjoined.push(net.to_string());
            continue;
        }
        let apart: Vec<(&str, usize, usize)> = (found.iter())
            .filter(|(_, rs)| rs.contains(&f64::INFINITY))
            .map(|(m, rs)| {
                (
                    *m,
                    rs.iter().filter(|r| **r == f64::INFINITY).count(),
                    rs.len(),
                )
            })
            .collect();
        let missing: Vec<&str> = (found.iter())
            .filter(|(_, rs)| rs.is_empty())
            .map(|(m, _)| *m)
            .collect();
        if !apart.is_empty() || !missing.is_empty() {
            // Some are joined and some aren't, which the network can't
            // follow: the net isn't measured, which fails the rule.
            let mut words: Vec<String> = (apart.iter())
                .map(|(m, n, of)| format!("{n} of {m}'s {of} {unit}s"))
                .collect();
            words.extend(
                missing
                    .iter()
                    .map(|m| format!("{m}, which has no contact on it")),
            );
            let detail = format!(
                "on {net}, neither the drawn metal nor the regions join {} to its {place}, \
                 so the members' wiring there isn't measured",
                in_words(&words)
            );
            spreads.push((local.clone(), f64::INFINITY));
            each_net.push((f64::INFINITY, detail));
            continue;
        }
        let mean: Vec<(&str, f64)> = found.iter().map(|(m, rs)| (*m, per_unit(rs))).collect();
        let values: Vec<f64> = mean.iter().map(|(_, v)| *v).collect();
        let largest = python_max(&values);
        let spread = if largest > 0.0 {
            (largest - python_min(&values)) / largest
        } else {
            0.0
        };
        spreads.push((local.clone(), spread * 100.0));
        let words: Vec<String> = (mean.iter())
            .map(|(m, v)| format!("{m}'s {}", three_digits(*v)))
            .collect();
        let detail = format!(
            "each member's wiring on {net} to its {place}, its {unit}s in parallel, per {unit}: \
             {} ohms, {} % of the largest apart",
            in_words(&words),
            three_digits(spread * 100.0)
        );
        each_net.push((spread, detail));
    }
    // The judged spread, the largest, as the Python found it, from -1, so
    // that a NaN is never it; and the net that the words name, the first of
    // those tied with it, so that no solver's last bits name it
    // (decisions/signoff.md, "Of tied places, the first is named,
    // ...").
    let judged = (each_net.iter()).fold(
        -1.0,
        |most: f64, (spread, _)| {
            if *spread > most { *spread } else { most }
        },
    );
    if judged < 0.0 {
        let mut why: Vec<String> = Vec::new();
        if !alone.is_empty() {
            why.push(format!("nothing but the members on {}", in_words(&alone)));
        }
        if !unjoined.is_empty() {
            why.push(format!(
                "no wiring that joins them to {}",
                in_words(&unjoined)
            ));
        }
        let detail = if why.is_empty() {
            "no net that every member is on".to_string()
        } else {
            why.join("; ")
        };
        let verdict = Verdict {
            value: None,
            passed: true,
            detail,
        };
        return Ok((verdict, spreads));
    }
    let detail = (each_net.into_iter())
        .find(|(spread, _)| tied(*spread, judged))
        .map(|(_, detail)| detail)
        .unwrap_or_default();
    let spread = judged;
    let verdict = Verdict {
        value: Some(spread * 100.0),
        passed: spread <= WIRING + 1e-12,
        detail,
    };
    Ok((verdict, spreads))
}

#[cfg(test)]
#[path = "wiring_tests.rs"]
mod tests;
