// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The current in each wire and cut of a cell, at each of its block's
//! states and over each of its activities' periods (measure.py's
//! `measure_entering`), found by the crate (proposals/done/layout_in_rust.md,
//! step 16g): what enters each net's regions split over its network, at
//! every set of resistances and every exit, the worst kept wire by wire and
//! figure by figure (worst.rs), the figures over a period (figures.rs); and
//! what the network can't carry as drawn, current into metal that no pin
//! leads out of, or into diffusion that no contact joins to metal. Each
//! net's network stays the crate's.
//!
//! Its arithmetic is the Python's, in its order, where NumPy's and SciPy's
//! are known: a sum is NumPy's (`signoff_numpy::sum`), a cross-section's
//! current SciPy's product of its sparse matrices, in their order
//! (`Readout`), and the potentials the solve's own (solve.rs), as solving.py
//! called it. What enters each node, a matrix product that NumPy left to
//! BLAS, is summed in the regions' order (`product`), as BLAS's order, of
//! the kernel that it picks for the processor, can't be matched: exact
//! where one region feeds a node, as on every block, and within an ulp of
//! BLAS's where several do, as overlapping capacitor plates may, within
//! Decided 8's tolerance of the Python's (decisions/signoff.md, "The
//! tolerance that a port starts from"). On the blocks every figure,
//! finding and name is the same.
//!
//! The parts that the poly checks' measuring shares, a crate of its own
//! (poly.rs), are public: where the currents enter, a net's pieces and
//! their exits, a piece solved, what is kept of its rows, their units, its
//! wires and its conductances.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use cell_rust_proto::ledare::Rect as ProtoRect;
use electromigration_report_rust_proto::ledare::{
    CrossSectionSpan, LayerCurrent, NetCurrent, WireCurrent,
};
use geometry::{Rect, Transform};
use placement_transform_rust_proto::ledare::PlacementTransform;
use signoff_numpy::{sum, sum_sparse};
use tech::{Resistances, Reversing, Tech};

#[cfg(test)]
use crate::Index;
pub use crate::diagonal_groups::MOST_GROUPING_STEPS;
use crate::diagonal_groups::{DiagSeg, group_diagonals};
use crate::exact::next_up_pos;
#[cfg(test)]
use crate::figures::last_compact_scratch_bytes;
use crate::figures::{
    FIGURES, PeakCert, Period, PreparedResponse, PruneBounds, PruneTileSpec, PrunedPeriod,
    SUPER_PRUNE_SCALE_MARGIN, SuperPeriodSink, SuperPeriodSpec, SuperPeriodStatus, SuperRecord,
    compact_super_records, period_carried, period_carried_indexed, period_carried_weighted,
};
use crate::mesh::{Axis, Span, StaticBvh, world_rect_sym_key};
use crate::solve::{self, Factored};
use crate::worst::{self, Kept, Matrix, Named, Names, RowKept};
use crate::{
    Amount, Cell, Exit, LayerSections, MeshSize, Network, NetworkBudgets, Raised, Rules, Section,
    Sets, each_network_with_budgets,
};

/// A current smaller than this, in amperes, 1 pA, is none (entering.py's
/// `FLOOR`).
pub const FLOOR: f64 = 1e-12;

/// How far the currents into a part of a net's metal that has no pin, or
/// into diffusion that no contact joins to metal, may be from adding up to
/// nothing, as a fraction of their sizes: a numerical check that the
/// simulated currents balance, within the simulator's tolerance on
/// Kirchhoff's current law, so that none is left where nothing carries it
/// out; not a design limit (decisions/signoff.md, "Each net's current
/// is split over a mesh of its drawn metal ...").
pub const KCL_TOLERANCE: f64 = 1e-3;

/// The names of the figures of a wire's current (figures.py's `FIGURES`).
const FIGURE_NAMES: [&str; FIGURES] = ["average", "bidirectional", "each direction", "rms"];

/// The sets of resistances, in the order the check takes them, and their
/// names (tech.py's `RESISTANCES`).
pub const RESISTANCES: [(Resistances, &str); 3] = [
    (Resistances::Typical, "typical"),
    (Resistances::High, "high"),
    (Resistances::Low, "low"),
];

/// Soft per-solve-pass buffer cap covering both the chunk RHS slice and faer's
/// solve workspace (64 MiB).
pub(crate) const SOLVE_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Soft per-tile buffer cap covering both the switching `response` matrix and
/// `figures_over`'s per-tile four-figure output arrays (256 MiB).
pub(crate) const RESPONSE_BUDGET_BYTES: usize = 256 * 1024 * 1024;

/// Maximum operation budget for axis-aligned over-limit wire grouping on a
/// single layer before refusing cleanly.
pub const MOST_WIRE_GROUP_OPS: usize = 1 << 26;

/// Number of derived regions read per streaming chunk in `no_pin`.
const NO_PIN_CHUNK: usize = 16;

/// Optional column-chunking and response row-tiling overrides for tests
/// (`None` uses production memory budgets).
#[derive(Clone, Copy, Debug, Default)]
pub struct SolveOptions {
    pub solve_chunk: Option<usize>,
    pub response_tile: Option<usize>,
}

/// Regions guaranteed to carry identical entering currents, gross magnitudes,
/// and left-out currents across every state (both [`State::Held`] and
/// [`State::Derived`]).
///
/// Maps each grouped region ID to a canonical group identifier; only groups
/// containing at least two regions are stored. Unmapped regions stay ungrouped.
/// Callers must only group regions whose waveforms are identical by
/// construction (as `check.rs::region_groups_of` derives from identical ordered
/// `(device, terminal, part, parts)` inlet signatures). [`State::Derived`]
/// readers only receive collapsed representative region slices when they opt in
/// via [`Derive::representative_reads_preserve_errors`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionGroups {
    group_of: HashMap<i64, usize>,
}

impl RegionGroups {
    /// Builds a [`RegionGroups`] from an explicit sequence of region groups,
    /// discarding empty and singleton groups and ignoring any region already
    /// assigned to an earlier group.
    pub fn from_groups<I, G>(groups: I) -> Self
    where
        I: IntoIterator<Item = G>,
        G: IntoIterator<Item = i64>,
    {
        let mut group_of = HashMap::new();
        let mut next_id = 0usize;
        for group in groups {
            let mut seen = HashSet::new();
            let mut members = Vec::new();
            for region in group {
                if !group_of.contains_key(&region) && seen.insert(region) {
                    members.push(region);
                }
            }
            if members.len() >= 2 {
                let id = next_id;
                next_id += 1;
                for region in members {
                    group_of.insert(region, id);
                }
            }
        }
        Self { group_of }
    }

    /// Returns `true` when no regions are grouped.
    pub fn is_empty(&self) -> bool {
        self.group_of.is_empty()
    }

    /// Returns the group identifier for `region`, or `None` if ungrouped.
    pub fn group_of(&self, region: i64) -> Option<usize> {
        self.group_of.get(&region).copied()
    }
}

/// What enters a cell's regions at a DC state or over an activity's period
/// (entering.py's `Entering`), at a condition: by region, in the order
/// first entered, each region's current one value at a DC state, or one
/// at each of `times`; the sizes of the currents that make it up, by
/// region; and what the floor left out of it, by region.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entering {
    pub state: String,
    pub condition: String,
    pub times: Option<Vec<f64>>,
    pub amperes: Vec<(i64, Vec<f64>)>,
    pub gross: HashMap<i64, Vec<f64>>,
    pub left_out: HashMap<i64, Vec<f64>>,
}

impl Entering {
    /// at.py's `At.describe`.
    pub fn describe(&self) -> String {
        if self.condition.is_empty() {
            self.state.clone()
        } else {
            format!("{} at {}", self.state, self.condition)
        }
    }
}

/// What enters a cell's regions over an activity's period that the
/// measuring derives where it needs it, rather than holds, as of a period
/// that names its plot's rows (the readings' `Stored`): its state and
/// condition; its times, held where they are asked for; the regions that its
/// currents enter, in the order first entered; and, of any of the regions,
/// what enters each, the sizes of what makes it up and what the floor left
/// out of it, a row each at each of its times, none of a region that has
/// none, as `Entering` holds them; and a key, which two periods share where
/// they are one, as the logical entries of a pool's group share their stored
/// entry's, whose figures the measuring integrates once.
pub trait Derive {
    fn state(&self) -> &str;
    fn condition(&self) -> &str;
    fn points(&self) -> usize;
    fn times(&self) -> Result<Vec<f64>, Raised>;
    fn entered(&self) -> &[i64];
    fn regions(&self, regions: &[i64]) -> Result<Derived, Raised>;
    fn key(&self) -> usize;

    /// Whether reading a single representative region from each group in
    /// [`RegionGroups`] preserves batch validation and error precedence for
    /// every member of that group.
    ///
    /// Defaults to `false`, so custom [`Derive`] implementations receive full
    /// uncollapsed region slices unless they explicitly opt in (as
    /// `check.rs::StoredEntering` does after scanning and validating all
    /// terminals against the immutable plot).
    fn representative_reads_preserve_errors(&self) -> bool {
        false
    }

    /// Returns `(times, flat_amperes)` for `regions` in a single flat
    /// `regions.len() * points` buffer while preserving `wave()`'s exact
    /// 4-step error precedence (`regions()` -> `times()` -> `amperes` -> `gross`),
    /// optional-row zero filling, and length-1 broadcast semantics.
    fn amperes_flat(&self, regions: &[i64]) -> Result<(Vec<f64>, Vec<f64>), Raised> {
        let rows = self.regions(regions)?;
        let width = self.points();
        let times = self.times()?;
        let flat = by_region_flat(regions, width, |k, _| rows.amperes[k].as_deref())?;
        validate_by_region(regions, width, |k, _| rows.gross[k].as_deref())?;
        Ok((times, flat))
    }
}

/// What a period that the measuring derives gives of each of the regions
/// asked for, in their order, as `Entering` holds them: what enters it,
/// the sizes of what makes it up and what the floor left out of it, a row
/// each at each of its times, none of a region that has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Derived {
    pub amperes: Vec<Option<Vec<f64>>>,
    pub gross: Vec<Option<Vec<f64>>>,
    pub left_out: Vec<Option<Vec<f64>>>,
}

/// A DC state or an activity's period at a condition, as the measuring
/// reads it: what enters each region held (`Entering`), or, of a period
/// that it derives where it needs it, derived then and dropped after
/// (`Derive`), so that it holds no period's currents beyond one.
#[derive(Clone, Copy)]
pub enum State<'a> {
    Held(&'a Entering),
    Derived(&'a dyn Derive),
}

impl State<'_> {
    /// Whether it is a DC state, of no times.
    pub fn is_dc(&self) -> bool {
        match self {
            State::Held(at) => at.times.is_none(),
            State::Derived(_) => false,
        }
    }

    /// Its state's name.
    pub fn state(&self) -> &str {
        match self {
            State::Held(at) => &at.state,
            State::Derived(at) => at.state(),
        }
    }

    /// Its condition, for people.
    pub fn condition(&self) -> &str {
        match self {
            State::Held(at) => &at.condition,
            State::Derived(at) => at.condition(),
        }
    }

    /// at.py's `At.describe`.
    pub fn describe(&self) -> String {
        if self.condition().is_empty() {
            self.state().to_string()
        } else {
            format!("{} at {}", self.state(), self.condition())
        }
    }

    /// The sizes of what makes up what enters `region` of a state held.
    fn gross(&self, region: i64) -> Option<&[f64]> {
        match self {
            State::Held(at) => at.gross.get(&region).map(Vec::as_slice),
            State::Derived(_) => None,
        }
    }

    /// What the floor left out of `region` of a state held.
    fn left_out(&self, region: i64) -> Option<&[f64]> {
        match self {
            State::Held(at) => at.left_out.get(&region).map(Vec::as_slice),
            State::Derived(_) => None,
        }
    }

    /// The key of a period that it derives, which two periods share where
    /// they are one; none of one held.
    fn key(&self) -> Option<usize> {
        match self {
            State::Held(_) => None,
            State::Derived(at) => Some(at.key()),
        }
    }
}

/// A DC state's value of `values`, a region's: its one value, 0 where it
/// has none (measure.py's `rested`'s `float(amperes.get(region, 0.0))`).
pub fn rested(values: Option<&[f64]>) -> f64 {
    values.and_then(|v| v.first().copied()).unwrap_or(0.0)
}

/// What `measure_entering` refused: what the Python raised itself; the
/// rules' error, the Python's `TechError`; or the solve's.
#[derive(Debug)]
pub enum Refused {
    Raised(Raised),
    Tech(tech::Error),
    Solve(solve::Error),
}

impl From<Raised> for Refused {
    fn from(raised: Raised) -> Self {
        Refused::Raised(raised)
    }
}

impl From<tech::Error> for Refused {
    fn from(error: tech::Error) -> Self {
        Refused::Tech(error)
    }
}

impl From<solve::Error> for Refused {
    fn from(error: solve::Error) -> Self {
        Refused::Solve(error)
    }
}

/// Python's `max(a, b)`: `a` unless `b` is larger, so that a NaN first
/// stays.
fn python_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Python's `max` of `values`, `default` where there are none.
fn python_max_of(values: impl IntoIterator<Item = f64>, default: f64) -> f64 {
    let mut values = values.into_iter();
    let Some(first) = values.next() else {
        return default;
    };
    values.fold(first, python_max)
}

/// Python's `.4g` of `value`.
fn general(value: f64) -> String {
    python_format::format_general(value, 4)
}

/// The length that NumPy's `broadcast_arrays` broadcasts vectors of
/// `lengths` to: a vector of one value to any other's, none at all where
/// one has none; its ValueError, in its words, of two others that differ.
fn broadcast(lengths: &[usize]) -> Result<usize, Raised> {
    let mut found: Option<(usize, usize)> = None;
    for (i, &n) in lengths.iter().enumerate() {
        if n == 1 {
            continue;
        }
        match found {
            None => found = Some((i, n)),
            Some((_, size)) if size == n => {}
            Some((j, size)) => {
                return Err(Raised::Value(format!(
                    "shape mismatch: objects cannot be broadcast to a single shape.  Mismatch \
                     is between arg {j} with shape ({size},) and arg {i} with shape ({n},)."
                )));
            }
        }
    }
    Ok(found.map_or(1, |(_, n)| n))
}

/// measure.py's `unbalanced`: `left`, what should add up to nothing, where
/// it doesn't, at its worst time; None where it does. Each of `left`,
/// `scale` and `left_out` is one value or one at each time, broadcast as
/// NumPy broadcasts them (`broadcast`), its ValueError of others.
pub fn unbalanced(left: &[f64], scale: &[f64], left_out: &[f64]) -> Result<Option<f64>, Raised> {
    let n = broadcast(&[left.len(), scale.len(), left_out.len()])?;
    let at = |v: &[f64], i: usize| if v.len() == 1 { v[0] } else { v[i] };
    // NumPy's argmax of each time's size where it is over, else -1: the
    // first of the largest, none of which is NaN, as a size over is a
    // number.
    let mut found: Option<(f64, usize)> = None;
    for i in 0..n {
        let l = at(left, i);
        let excess = l.abs() - (1.0 + KCL_TOLERANCE) * at(left_out, i);
        if excess >= FLOOR && excess > KCL_TOLERANCE * at(scale, i) {
            let size = l.abs();
            if found.is_none_or(|(most, _)| size > most) {
                found = Some((size, i));
            }
        }
    }
    Ok(found.map(|(_, i)| at(left, i)))
}

/// Where the currents into a net's regions enter its network (solving.py's
/// `Feeds`): the nodes that any region's contacts or plates are on,
/// ascending; the regions, ascending; and each node's / region's sparse shares
/// of an ampere into each region.
pub struct Feeds {
    pub nodes: Vec<i64>,
    pub regions: Vec<i64>,
    /// For each feed node `n`, sorted `(region_idx, share)` pairs for every
    /// region that touched `n` in `network.contacts`.
    pub node_shares: Vec<Vec<(usize, f64)>>,
    /// For each region `k`, sorted `(node_idx, share)` pairs matching
    /// `node_shares` (enabling `O(nnz)` component-region reductions).
    pub region_shares: Vec<Vec<(usize, f64)>>,
}

impl Feeds {
    pub fn of(network: &Network) -> Feeds {
        let mut regions: Vec<i64> = network.contacts.iter().map(|(r, _)| *r).collect();
        regions.sort_unstable();
        let mut nodes: Vec<i64> = (network.contacts.iter())
            .flat_map(|(_, found)| found.iter().map(|(n, _)| *n))
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let row: HashMap<i64, usize> = nodes.iter().enumerate().map(|(k, n)| (*n, k)).collect();
        let contacts: HashMap<i64, &Vec<(i64, Amount)>> =
            network.contacts.iter().map(|(r, f)| (*r, f)).collect();
        let mut node_shares: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nodes.len()];
        let mut region_shares: Vec<Vec<(usize, f64)>> = Vec::with_capacity(regions.len());
        for (column, region) in regions.iter().enumerate() {
            let found = contacts[region];
            // The Python's `sum`, from the int 0: an int while every share
            // is, else a float.
            let total = (found.iter()).fold(Amount::Int(0), |sum, (_, c)| match (sum, *c) {
                (Amount::Int(a), Amount::Int(b)) => Amount::Int(a + b),
                (a, b) => Amount::Float(as_float(a) + as_float(b)),
            });
            // Accumulate repeated `(node, region)` contacts in exact `found`
            // order starting from `+0.0`, retaining every entry touched by
            // `network.contacts` (even if its share is `0.0` or non-finite).
            let mut per_node: HashMap<usize, f64> = HashMap::new();
            for (node, c) in found {
                let share = match (*c, total) {
                    (Amount::Int(a), Amount::Int(b)) => python_format::true_divide_wide(a, b),
                    (a, b) => as_float(a) / as_float(b),
                };
                *per_node.entry(row[node]).or_insert(0.0) += share;
            }
            let mut col_entries: Vec<(usize, f64)> = per_node.into_iter().collect();
            col_entries.sort_unstable_by_key(|&(n, _)| n);
            for &(n, share) in &col_entries {
                node_shares[n].push((column, share));
            }
            region_shares.push(col_entries);
        }
        Feeds {
            nodes,
            regions,
            node_shares,
            region_shares,
        }
    }

    /// Builds a sparse [`Feeds`] from a dense `nodes.len() × regions.len()`
    /// shares matrix, omitting only `+0.0` entries (`to_bits() == 0`).
    pub fn from_dense(nodes: Vec<i64>, regions: Vec<i64>, shares: Vec<Vec<f64>>) -> Feeds {
        let mut node_shares = vec![Vec::new(); nodes.len()];
        let mut region_shares = vec![Vec::new(); regions.len()];
        for (n, row) in shares.iter().enumerate() {
            for (k, &share) in row.iter().enumerate() {
                if share.to_bits() != 0 {
                    node_shares[n].push((k, share));
                    region_shares[k].push((n, share));
                }
            }
        }
        Feeds {
            nodes,
            regions,
            node_shares,
            region_shares,
        }
    }
}

/// Evaluates the dense-equivalent dot product of a sparse sorted
/// `(region_idx, share)` row against `values` (`0..values.len()`), applying
/// `0.0 * values[k]` at omitted indices so non-finite values propagate `NaN`
/// identically to the dense fold without allocating.
pub fn dot_row_dense(row: &[(usize, f64)], values: &[f64]) -> f64 {
    let mut p = 0;
    let mut s = 0.0;
    for (k, &b) in values.iter().enumerate() {
        let a = if p < row.len() && row[p].0 == k {
            let val = row[p].1;
            p += 1;
            val
        } else {
            0.0
        };
        s += a * b;
    }
    s
}

/// An amount as Python's float.
fn as_float(amount: Amount) -> f64 {
    match amount {
        // Rust's cast rounds to the nearest, ties to even, as Python's.
        Amount::Int(n) => n as f64,
        Amount::Float(f) => f,
    }
}

/// figures.py's `figure_limits`: the limits of each figure of a wire or
/// cut on `layer`, on `below` for a contact, at a junction of
/// `temperature_c`, in mA per um or per cut: NaN for one that doesn't
/// apply, 0 for a layer that no source limits.
fn figure_limits(
    tech: &Tech,
    temperature_c: f64,
    layer: &str,
    below: &str,
) -> Result<[f64; FIGURES], tech::Error> {
    if tech.unlimited().iter().any(|l| l == layer) {
        return Ok([0.0, f64::NAN, 0.0, f64::NAN]);
    }
    let below = if tech.is_cut(layer) { below } else { "" };
    let steady = tech.current_limit(layer, temperature_c, below)?;
    let reversing = if tech.gives(layer, temperature_c, Reversing::Bidirectional, below)? {
        tech.reversing_limit(layer, temperature_c, Reversing::Bidirectional, below)?
    } else {
        f64::NAN
    };
    let rms = if tech.gives(layer, temperature_c, Reversing::Rms, below)? {
        tech.reversing_limit(layer, temperature_c, Reversing::Rms, below)?
    } else {
        f64::NAN
    };
    let each = if reversing.is_nan() { steady } else { f64::NAN };
    Ok([steady, reversing, each, rms])
}

/// solving.py's `components`: each piece of the network, its nodes
/// ascending, the pieces in the order of their least nodes.
pub fn components(network: &Network) -> Vec<Vec<usize>> {
    let mut sets = Sets::default();
    for _ in 0..network.nodes {
        sets.add();
    }
    for (&a, &b) in network.a.iter().zip(&network.b) {
        sets.union(a as usize, b as usize);
    }
    let mut order: Vec<usize> = Vec::new();
    let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
    for node in 0..network.nodes {
        let root = sets.find(node);
        (found.entry(root))
            .or_insert_with(|| {
                order.push(root);
                Vec::new()
            })
            .push(node);
    }
    (order.into_iter())
        .map(|r| found.remove(&r).unwrap_or_default())
        .collect()
}

/// solving.py's `exits`: where the current leaves the piece whose nodes
/// `member` marks: every pin on it joined at its middle, where there is
/// more than one, then each pin on it alone, at its middle and at either
/// end.
pub fn exits(network: &Network, member: &[bool]) -> Result<Vec<Exit>, Raised> {
    let on = |node: i64| member[node as usize];
    let pins: Vec<&[Exit; 3]> = network.pins.iter().filter(|p| on(p[0].nodes[0])).collect();
    let mut found = Vec::new();
    if pins.len() > 1 {
        let mut middles: Vec<i64> = pins.iter().map(|p| p[0].nodes[0]).collect();
        middles.sort_unstable();
        middles.dedup();
        found.push(Exit {
            nodes: middles,
            name: "every pin joined, at its middle".to_string(),
        });
    }
    for pin in pins {
        for exit in pin {
            if !on(exit.nodes[0]) {
                return Err(Raised::Electromigration(format!(
                    "{}: its {} isn't on the piece of its metal that the pin's middle is on",
                    network.net, exit.name
                )));
            }
            found.push(exit.clone());
        }
    }
    Ok(found)
}

/// Minimum per-layer shape count before `Drawn` can justify building a
/// `StaticBvh` for `crossed`/`holder`.
const DRAWN_BVH_MIN_SHAPES: usize = 32;

/// Minimum `crossed`/`holder` query count for a layer of `shapes` rectangles
/// before building an `O(n log n)` `StaticBvh` (with `O(n)` storage) beats
/// linear scans, or `None` when `shapes < DRAWN_BVH_MIN_SHAPES`.
fn min_queries_for_bvh(shapes: usize) -> Option<usize> {
    if shapes < DRAWN_BVH_MIN_SHAPES {
        return None;
    }
    let log2_ceil = (usize::BITS - shapes.saturating_sub(1).leading_zeros()) as usize;
    Some((log2_ceil * 4).max(20))
}

/// A net's shapes as the report names them: each layer's rectangles, and
/// which instance one level down holds each (`Flat.held`); and which holds
/// each of the cell's shapes, `none` for any it doesn't say.
struct DrawnLayer {
    rects: Vec<Rect>,
    ks: Vec<usize>,
    queries: AtomicUsize,
    bvh: OnceLock<StaticBvh<Rect, usize>>,
}

impl DrawnLayer {
    fn ensure_bvh(&self) -> &StaticBvh<Rect, usize> {
        self.bvh.get_or_init(|| {
            StaticBvh::build_i128(
                self.rects
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(i, r)| (r, i))
                    .collect(),
                |slice| {
                    let mut bbox = slice[0].0;
                    for &(r, _) in &slice[1..] {
                        bbox = bbox.union(&r);
                    }
                    bbox
                },
                |it| world_rect_sym_key(&it.0),
                |it| it.1,
            )
        })
    }

    fn bvh_if_amortized(&self) -> Option<&StaticBvh<Rect, usize>> {
        if let Some(tree) = self.bvh.get() {
            return Some(tree);
        }
        let threshold = min_queries_for_bvh(self.rects.len())?;
        let seen = self.queries.fetch_add(1, Ordering::Relaxed) + 1;
        if seen < threshold {
            return None;
        }
        Some(self.ensure_bvh())
    }
}

pub struct Drawn<'a> {
    shapes: HashMap<String, DrawnLayer>,
    cell_shapes: &'a [crate::Shape],
    owners: &'a [Holder],
    transforms: Option<&'a HashMap<String, Transform>>,
    none: Holder,
}

/// The instance one level down that holds a shape, and its net as that
/// instance's cell names it: "" and "" for the cell's own.
pub type Holder = (String, String);

impl<'a> Drawn<'a> {
    /// `network`'s shapes, of `cell`'s, each with its index among them, by
    /// which `owners` says what holds it, each the cell's own where it says
    /// nothing.
    pub fn of(network: &Network, cell: &'a Cell, owners: &'a [Holder]) -> Drawn<'a> {
        Self::of_with_transforms(network, cell, owners, None)
    }

    /// As [`Drawn::of`], carrying level-1 instance transforms so holder-owned
    /// rectangles can be converted into the direct instance's own top-cell
    /// frame via `Transform::checked_inverse`.
    pub fn with_transforms(
        network: &Network,
        cell: &'a Cell,
        owners: &'a [Holder],
        transforms: &'a HashMap<String, Transform>,
    ) -> Drawn<'a> {
        Self::of_with_transforms(network, cell, owners, Some(transforms))
    }

    fn of_with_transforms(
        network: &Network,
        cell: &'a Cell,
        owners: &'a [Holder],
        transforms: Option<&'a HashMap<String, Transform>>,
    ) -> Drawn<'a> {
        Drawn {
            shapes: (network.shapes.iter())
                .map(|(layer, ks)| {
                    let rects = ks.iter().map(|&k| cell.shapes[k].rect).collect();
                    (
                        layer.clone(),
                        DrawnLayer {
                            rects,
                            ks: ks.clone(),
                            queries: AtomicUsize::new(0),
                            bvh: OnceLock::new(),
                        },
                    )
                })
                .collect(),
            cell_shapes: &cell.shapes,
            owners,
            transforms,
            none: Default::default(),
        }
    }

    /// What holds the cell's shape `k`.
    fn owner(&self, k: usize) -> &Holder {
        self.owners.get(k).unwrap_or(&self.none)
    }

    /// The cell's shape `k`'s rectangle in the top cell's frame.
    pub fn shape_rect(&self, k: usize) -> Rect {
        self.cell_shapes[k].rect
    }

    /// Converts top-frame `rects` into `instance`'s own top-cell frame via
    /// `Transform::checked_inverse()` when `instance` is non-empty, canonically
    /// sorted by `(x0, y0, x1, y1)` and deduplicated, returning both the local
    /// rectangles and `instance`'s forward [`PlacementTransform`] (unset when
    /// `instance` is empty). When `self.transforms` is `Some` and `instance`
    /// has no transform entry or `checked_inverse()` / `checked_rect()` fails,
    /// clears `instance` and `instance_net` (reverting to parent ownership) and
    /// returns the top-frame rectangles with `None` transform. When
    /// `self.transforms` is `None`, returns empty for child-held items rather
    /// than emitting top-frame rectangles under a child holder.
    pub fn resolve_rects(
        &self,
        rects: &[Rect],
        instance: &mut String,
        instance_net: &mut String,
    ) -> (Vec<ProtoRect>, Option<PlacementTransform>) {
        if instance.is_empty() {
            return (canonical_proto_rects(rects), None);
        }
        let Some(transforms) = self.transforms else {
            return (Vec::new(), None);
        };
        let transformed: Option<(Vec<Rect>, PlacementTransform)> =
            transforms.get(instance.as_str()).and_then(|t| {
                let inv = t.checked_inverse()?;
                let local = rects
                    .iter()
                    .map(|r| inv.checked_rect(r))
                    .collect::<Option<Vec<Rect>>>()?;
                Some((local, proto_transform(t)))
            });
        match transformed {
            Some((local, pt)) => (canonical_proto_rects(&local), Some(pt)),
            None => {
                instance.clear();
                instance_net.clear();
                (canonical_proto_rects(rects), None)
            }
        }
    }

    /// Like [`Drawn::resolve_rects`], transforming both `rects` and a wire
    /// cross-section's `span` (preserving exact rational `exact_at` when
    /// present) into `instance`'s top-cell frame together and returning
    /// `instance`'s forward [`PlacementTransform`] when `instance` is non-empty.
    /// If `self.transforms` is `Some` and `instance` has no entry or any
    /// inverse transform or exact coordinate conversion overflows/fails, clears
    /// `instance` and `instance_net` and returns both atoms in the top-cell
    /// frame with `None` transform.
    pub(crate) fn resolve_section_atoms(
        &self,
        rects: &[Rect],
        span: Span,
        exact_at: Option<crate::mesh::ExactWorldCoord>,
        instance: &mut String,
        instance_net: &mut String,
    ) -> (
        Vec<ProtoRect>,
        Option<CrossSectionSpan>,
        Option<PlacementTransform>,
    ) {
        if instance.is_empty() {
            return (
                canonical_proto_rects(rects),
                Some(span_proto_exact(span, exact_at)),
                None,
            );
        }
        let Some(transforms) = self.transforms else {
            return (Vec::new(), None, None);
        };
        let transformed: Option<(Vec<Rect>, CrossSectionSpan, PlacementTransform)> =
            transforms.get(instance.as_str()).and_then(|t| {
                let inv = t.checked_inverse()?;
                let local_rects: Vec<Rect> = rects
                    .iter()
                    .map(|r| inv.checked_rect(r))
                    .collect::<Option<_>>()?;
                let local_span = transform_span_exact(span, exact_at, &inv)?;
                Some((local_rects, local_span, proto_transform(t)))
            });
        match transformed {
            Some((local_rects, local_span, pt)) => (
                canonical_proto_rects(&local_rects),
                Some(local_span),
                Some(pt),
            ),
            None => {
                instance.clear();
                instance_net.clear();
                (
                    canonical_proto_rects(rects),
                    Some(span_proto_exact(span, exact_at)),
                    None,
                )
            }
        }
    }

    /// The net's drawn shapes on `layer`.
    pub fn rects(&self, layer: &str) -> &[Rect] {
        self.shapes.get(layer).map_or(&[], |l| l.rects.as_slice())
    }

    /// Advises `Drawn` of how many `crossed`/`holder` queries are about to run
    /// on `layer`, building the layer's `StaticBvh` upfront when
    /// `planned_queries` amortizes the `O(n log n)` build and `O(n)` storage
    /// for that layer's shape count.
    pub fn prepare_layer(&self, layer: &str, planned_queries: usize) {
        let Some(drawn_layer) = self.shapes.get(layer) else {
            return;
        };
        if min_queries_for_bvh(drawn_layer.rects.len())
            .is_some_and(|threshold| planned_queries >= threshold)
        {
            drawn_layer.ensure_bvh();
        }
    }

    #[cfg(test)]
    pub(crate) fn has_bvh(&self, layer: &str) -> bool {
        self.shapes
            .get(layer)
            .is_some_and(|l| l.bvh.get().is_some())
    }

    /// network.py's `crossed`: the drawn shapes that `section` crosses, in the
    /// layer's original shape order.
    pub fn crossed(&self, section: &Section) -> Vec<Rect> {
        let Some(layer) = self.shapes.get(&section.layer) else {
            return Vec::new();
        };
        if layer.rects.is_empty() {
            return Vec::new();
        }
        let Some(bvh) = layer.bvh_if_amortized() else {
            return layer
                .rects
                .iter()
                .copied()
                .filter(|r| crosses(section, r))
                .collect();
        };
        let mut indices = Vec::new();
        let mut unlimited = usize::MAX;
        let _ =
            bvh.collect_dfs_budgeted(|bbox| crosses(section, bbox), &mut indices, &mut unlimited);
        indices.sort_unstable();
        indices.into_iter().map(|i| layer.rects[i]).collect()
    }

    /// network.py's `holder`: the instance that holds every shape that
    /// `section` crosses, "" and "" where they are of more than one.
    pub fn holder(&self, section: &Section) -> (String, String) {
        let Some(layer) = self.shapes.get(&section.layer) else {
            return Default::default();
        };
        if layer.rects.is_empty() {
            return Default::default();
        }
        let mut found: Option<&Holder> = None;
        if let Some(bvh) = layer.bvh_if_amortized() {
            let mut no_charge = |_: usize| -> Result<(), ()> { Ok(()) };
            let res = bvh.for_each_leaf_dfs_with_charge(
                |bbox| crosses(section, bbox),
                &mut no_charge,
                |_, items, _| {
                    for &i in items {
                        let owner = self.owner(layer.ks[i]);
                        match found {
                            None => found = Some(owner),
                            Some(first) if first == owner => {}
                            Some(_) => return Err(()),
                        }
                    }
                    Ok(())
                },
            );
            return match (res, found) {
                (Ok(()), Some(owner)) => owner.clone(),
                _ => Default::default(),
            };
        }
        for (r, &k) in layer.rects.iter().zip(&layer.ks) {
            if crosses(section, r) {
                let owner = self.owner(k);
                match found {
                    None => found = Some(owner),
                    Some(first) if first == owner => {}
                    Some(_) => return Default::default(),
                }
            }
        }
        found.cloned().unwrap_or_default()
    }
}

/// The one of `found`, "" and "" where there are more or none (network.py's
/// `_holder`).
fn only(found: HashSet<&(String, String)>) -> (String, String) {
    if found.len() == 1 {
        found.into_iter().next().cloned().unwrap_or_default()
    } else {
        Default::default()
    }
}

/// network.py's `Section.crosses`: whether the span runs over `rect` for a
/// stretch.
fn crosses(section: &Section, rect: &Rect) -> bool {
    match section.span {
        Span::Axis {
            axis: Axis::X,
            at,
            low,
            high,
        } => {
            let at_c = LongCoord::from_section(section, at);
            LongCoord::from_i64(rect.x0) <= at_c
                && at_c <= LongCoord::from_i64(rect.x1)
                && rect.y0 < high
                && low < rect.y1
        }
        Span::Axis {
            axis: Axis::Y,
            at,
            low,
            high,
        } => {
            let at_c = LongCoord::from_section(section, at);
            LongCoord::from_i64(rect.y0) <= at_c
                && at_c <= LongCoord::from_i64(rect.y1)
                && rect.x0 < high
                && low < rect.x1
        }
        Span::Diagonal {
            x0: ax,
            y0: ay,
            x1: bx,
            y1: by,
        } => {
            let (rx0, ry0, rx1, ry1) = (rect.x0, rect.y0, rect.x1, rect.y1);
            let dx = u128::from(bx.abs_diff(ax));
            if by > ay {
                let dy = u128::from(by.abs_diff(ay));
                rx0 < bx
                    && ax < rx1
                    && ry0 < by
                    && ay < ry1
                    && (rx0 <= ax
                        || u128::from(rx0.abs_diff(ax)) * dy < u128::from(ry1.abs_diff(ay)) * dx)
                    && (ry0 <= ay
                        || u128::from(ry0.abs_diff(ay)) * dx < u128::from(rx1.abs_diff(ax)) * dy)
            } else {
                let dy = u128::from(ay.abs_diff(by));
                rx0 < bx
                    && ax < rx1
                    && by < ry1
                    && ry0 < ay
                    && (rx0 <= ax
                        || u128::from(rx0.abs_diff(ax)) * dy < u128::from(ay.abs_diff(ry0)) * dx)
                    && (ay <= ry1
                        || u128::from(ay.abs_diff(ry1)) * dx < u128::from(rx1.abs_diff(ax)) * dy)
            }
        }
    }
}

/// What is kept of one kind of a net's rows, its cross-sections or its
/// cuts (worst.py's `Worst`'s): the most of its limit that each row
/// carried, its value, its limit and which of `Worst.by` put it there, and
/// what may name it.
pub struct Store {
    pub key: Vec<f64>,
    pub value: Vec<f64>,
    pub limit: Vec<f64>,
    pub by: Vec<i64>,
    pub names: Names,
}

impl Store {
    /// What is kept of `rows` rows, none kept yet.
    pub fn of(rows: usize) -> Result<Store, Raised> {
        let names = Names::new(rows)?;
        Ok(Store {
            key: vec![-1.0; rows],
            value: vec![0.0; rows],
            limit: vec![0.0; rows],
            by: vec![0; rows],
            names,
        })
    }

    /// Mutable slices of every kept row, for [`worst::BatchRecorder::finish`].
    pub fn kept(&mut self) -> Kept<'_> {
        Kept {
            key: &mut self.key,
            value: &mut self.value,
            limit: &mut self.limit,
            by: &mut self.by,
        }
    }

    /// worst.py's `record` of this kind: `value`, a row each and a column
    /// for each of `Worst.by` from `first` on, against `limits`.
    pub fn record(
        &mut self,
        value: Matrix<'_>,
        limits: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        self.record_range(0, value, limits, first)
    }

    /// Records a contiguous row sub-range `row_start..row_start + value.rows`
    /// into this store and its [`Names`].
    pub fn record_range(
        &mut self,
        row_start: usize,
        value: Matrix<'_>,
        limits: Matrix<'_>,
        first: i64,
    ) -> Result<(), Raised> {
        if value.rows == 0 {
            return Ok(());
        }
        let row_end = row_start.checked_add(value.rows).ok_or_else(|| {
            Raised::Index(format!(
                "index {row_start} is out of bounds for axis 0 with size {}",
                self.key.len()
            ))
        })?;
        if row_end > self.key.len() {
            return Err(Raised::Index(format!(
                "index {} is out of bounds for axis 0 with size {}",
                row_start.max(self.key.len()),
                self.key.len()
            )));
        }
        let kept = Kept {
            key: &mut self.key[row_start..row_end],
            value: &mut self.value[row_start..row_end],
            limit: &mut self.limit[row_start..row_end],
            by: &mut self.by[row_start..row_end],
        };
        worst::record_range(kept, &mut self.names, row_start, value, limits, first)
    }

    /// Zero-allocation single-row equivalent of [`Store::record_range`] for a
    /// `FIGURES`-wide row.
    pub(crate) fn record_row(
        &mut self,
        row: usize,
        values: &[f64; FIGURES],
        limits: &[f64; FIGURES],
        first: i64,
    ) -> Result<(), Raised> {
        if row >= self.key.len() {
            return Err(Raised::Index(format!(
                "index {row} is out of bounds for axis 0 with size {}",
                self.key.len()
            )));
        }
        worst::record_row(
            RowKept {
                key: &mut self.key[row],
                value: &mut self.value[row],
                limit: &mut self.limit[row],
                by: &mut self.by[row],
            },
            &mut self.names,
            row,
            values,
            limits,
            first,
        )
    }

    /// Single-row variable-width equivalent of [`Store::record_range`] against
    /// a scalar limit (used by DC single-node exit superposition).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_row_uniform_limit(
        &mut self,
        row: usize,
        values: &[f64],
        limit: f64,
        first: i64,
        current_buf: &mut Vec<f64>,
        limit_buf: &mut Vec<f64>,
    ) -> Result<(), Raised> {
        if row >= self.key.len() {
            return Err(Raised::Index(format!(
                "index {row} is out of bounds for axis 0 with size {}",
                self.key.len()
            )));
        }
        worst::record_row_uniform_limit(
            RowKept {
                key: &mut self.key[row],
                value: &mut self.value[row],
                limit: &mut self.limit[row],
                by: &mut self.by[row],
            },
            &mut self.names,
            row,
            values,
            limit,
            first,
            current_buf,
            limit_buf,
        )
    }
}

/// What is kept of a net (worst.py's `Worst`): its cross-sections' and its
/// cuts', and which state or activity at a condition, set of resistances,
/// exit and figure each of their `by` is: the state's index, the set's
/// name, the exit's name and the figure's index.
struct Worst {
    section: Store,
    cut: Store,
    by: Vec<(usize, &'static str, String, usize)>,
}

/// The rules that a net's measuring reads, and the figures' limits that it
/// has read, by layer and, for a contact, what it is on.
struct Reading<'a> {
    tech: &'a Tech,
    temperature_c: f64,
    limits: HashMap<(String, String), [f64; FIGURES]>,
}

impl Reading<'_> {
    /// measure.py's `limit`: `layer`'s limits, on `below` for a cut, read
    /// once.
    fn limit(&mut self, layer: &str, below: &str) -> Result<[f64; FIGURES], tech::Error> {
        let below = if self.tech.is_cut(layer) { below } else { "" };
        let key = (layer.to_string(), below.to_string());
        if let Some(found) = self.limits.get(&key) {
            return Ok(*found);
        }
        let found = figure_limits(self.tech, self.temperature_c, layer, below)?;
        self.limits.insert(key, found);
        Ok(found)
    }
}

/// The cell's measuring: each net that carries current, 1 pA or more, its
/// `amperes` and its layers' worst wires and cuts and those over their
/// limits, in the PDK's order of layers (`NetCurrent`); and the problems,
/// in the Python's words and order (measure.py's `measure_entering`).
/// `held` says which instance one level down holds each of the cell's
/// shapes, none if empty.
#[allow(clippy::too_many_arguments)]
pub fn measure_entering(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[Entering],
    size: MeshSize,
    aspect: f64,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    let states: Vec<State<'_>> = states.iter().map(State::Held).collect();
    measure_states(
        cell,
        held,
        rules,
        tech,
        temperature_c,
        &states,
        size,
        aspect,
    )
}

/// `measure_entering` of `states`, each held or derived where the measuring
/// needs it (`State`): the same measuring, in the same order, of the same
/// currents, so that each net's figures, its kept rows and its problems are
/// those of the states held whole.
#[allow(clippy::too_many_arguments)]
pub fn measure_states(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_groups(
        cell,
        held,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        None,
    )
}

/// As [`measure_states`], using `groups` to collapse switching regions whose
/// waveforms are identical by construction into one combined right-hand side
/// basis column per group and reading only one representative region per group.
#[allow(clippy::too_many_arguments)]
pub fn measure_states_with_groups(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
    groups: Option<&RegionGroups>,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_transforms_and_groups(
        cell,
        held,
        None,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        groups,
    )
}

/// As [`measure_states_with_groups`], also passing level-1 instance transforms
/// so `WireCurrent.local_shapes` is recorded in each direct holder's own
/// top-cell frame.
#[allow(clippy::too_many_arguments)]
pub fn measure_states_with_transforms_and_groups(
    cell: &Cell,
    held: &[(String, String)],
    transforms: Option<&HashMap<String, Transform>>,
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
    groups: Option<&RegionGroups>,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_options_and_groups(
        cell,
        held,
        transforms,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        NetworkBudgets::streaming(),
        SolveOptions::default(),
        groups,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_states_with_budgets(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
    budgets: NetworkBudgets,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_options_and_groups(
        cell,
        held,
        None,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        budgets,
        SolveOptions::default(),
        None,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_states_with_options(
    cell: &Cell,
    held: &[(String, String)],
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
    budgets: NetworkBudgets,
    options: SolveOptions,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    measure_states_with_options_and_groups(
        cell,
        held,
        None,
        rules,
        tech,
        temperature_c,
        states,
        size,
        aspect,
        budgets,
        options,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn measure_states_with_options_and_groups(
    cell: &Cell,
    held: &[(String, String)],
    transforms: Option<&HashMap<String, Transform>>,
    rules: &Rules,
    tech: &Tech,
    temperature_c: f64,
    states: &[State<'_>],
    size: MeshSize,
    aspect: f64,
    budgets: NetworkBudgets,
    options: SolveOptions,
    groups: Option<&RegionGroups>,
) -> Result<(Vec<NetCurrent>, Vec<String>), Refused> {
    let has_switching = states.iter().any(|at| !at.is_dc());
    let mut layer_sections: HashMap<String, LayerSections> = HashMap::new();
    if has_switching {
        for layer in &rules.wires {
            let factor = match figure_limits(tech, temperature_c, layer, "") {
                Ok([_, reversing, _, _]) if reversing.is_nan() => 1.0,
                Ok([steady, reversing, _, _])
                    if reversing.is_finite()
                        && reversing > 0.0
                        && steady.is_finite()
                        && steady > 0.0 =>
                {
                    next_up_pos(1.0 + next_up_pos(steady / reversing))
                }
                _ => f64::INFINITY,
            };
            layer_sections.insert(layer.clone(), LayerSections::CurrentDensity(factor));
        }
    }
    let mut reading = Reading {
        tech,
        temperature_c,
        limits: HashMap::new(),
    };
    // Each layer's place, wires then cuts, a name given twice at its last,
    // as the Python's dict kept it.
    let mut order: HashMap<String, usize> = HashMap::new();
    let cuts = tech.pdk().layout.cuts.iter().map(|c| c.name.as_str());
    for (i, layer) in tech.wires().into_iter().chain(cuts).enumerate() {
        order.insert(layer.to_string(), i);
    }
    let dc: Vec<usize> = (0..states.len()).filter(|&i| states[i].is_dc()).collect();
    let switching: Vec<usize> = (0..states.len()).filter(|&i| !states[i].is_dc()).collect();
    let amperes = (states.iter())
        .map(|at| match at {
            State::Held(at) => at.amperes.iter().map(|(r, v)| (*r, v.as_slice())).collect(),
            State::Derived(_) => HashMap::new(),
        })
        .collect();
    let ats = Ats {
        states,
        amperes,
        dc: &dc,
        switching: &switching,
    };
    let mut contacted: HashSet<i64> = HashSet::new();
    let mut nets = Vec::new();
    let mut net_problems = Vec::new();
    each_network_with_budgets(
        cell,
        rules,
        size,
        aspect,
        None,
        LayerSections::CurrentDensity(1.0),
        has_switching.then_some(&layer_sections),
        budgets,
        |network| -> Result<(), Refused> {
            // Each of the network's shapes' holders, as network.py's
            // `_network_of` looked them up of `held`, its cuts' first: an
            // IndexError of a shape past its end.
            let ks = (network.cuts.iter().flat_map(|c| c.shapes.iter()))
                .chain(network.shapes.iter().flat_map(|(_, ks)| ks.iter()));
            if !held.is_empty() && ks.copied().any(|k| k >= held.len()) {
                return Err(Refused::Raised(Raised::Index(
                    "list index out of range".to_string(),
                )));
            }
            contacted.extend(network.contacts.iter().map(|&(r, _)| r));
            let Some((amperes, worst)) = measure_net(
                &network,
                &mut reading,
                &ats,
                &mut net_problems,
                options,
                groups,
            )?
            else {
                return Ok(());
            };
            let drawn = Drawn::of_with_transforms(&network, cell, held, transforms);
            let mut layers = layers(&network, &worst, &drawn, states)?;
            layers.sort_by_key(|l| order.get(&l.layer).copied().unwrap_or(order.len()));
            nets.push(NetCurrent {
                net: network.net,
                amperes,
                layers,
                ..Default::default()
            });
            Ok(())
        },
    )
    .map_err(|stopped| match stopped {
        crate::Stopped::Raised(raised) => Refused::Raised(raised),
        crate::Stopped::Sink(refused) => refused,
    })?;
    let mut problems = Vec::new();
    for at in states {
        problems.extend(contactless(cell, *at, &contacted)?);
    }
    problems.extend(net_problems);
    Ok((nets, problems))
}

/// The states and activities at their conditions, what enters each region
/// at each of those held, by region, and which are DC states and which
/// activities, each by its index, in their order.
struct Ats<'a> {
    states: &'a [State<'a>],
    amperes: Vec<HashMap<i64, &'a [f64]>>,
    dc: &'a [usize],
    switching: &'a [usize],
}

/// measure.py's `_contactless`: what enters diffusion, a tap or poly that
/// no contact joins to metal, at `at`, and doesn't add up to nothing; of a
/// period derived, of the regions that no contact joins derived alone.
fn contactless(
    cell: &Cell,
    at: State<'_>,
    contacted: &HashSet<i64>,
) -> Result<Vec<String>, Raised> {
    let mut problems = Vec::new();
    let mut each = |region: i64, amperes: &[f64], gross: Option<&[f64]>, out: Option<&[f64]>| {
        let gross = gross.ok_or(Raised::Key(region))?;
        let out = out.unwrap_or(&[0.0][..]);
        if let Some(left) = unbalanced(amperes, gross, out)? {
            let shape = usize::try_from(region)
                .ok()
                .and_then(|r| cell.shapes.get(r))
                .ok_or_else(|| Raised::Index("list index out of range".to_string()))?;
            problems.push(format!(
                "{}: {} uA enters {}'s {} at {}, which no contact joins to metal",
                at.describe(),
                general(left * 1e6),
                shape.net,
                shape.layer,
                shape.rect
            ));
        }
        Ok::<(), Raised>(())
    };
    match at {
        State::Held(held) => {
            for (region, amperes) in &held.amperes {
                if contacted.contains(region) {
                    continue;
                }
                each(
                    *region,
                    amperes,
                    held.gross.get(region).map(Vec::as_slice),
                    held.left_out.get(region).map(Vec::as_slice),
                )?;
            }
        }
        State::Derived(derived) => {
            let regions: Vec<i64> = (derived.entered().iter().copied())
                .filter(|region| !contacted.contains(region))
                .collect();
            if regions.is_empty() {
                return Ok(problems);
            }
            let rows = derived.regions(&regions)?;
            for (k, &region) in regions.iter().enumerate() {
                each(
                    region,
                    rows.amperes[k].as_deref().unwrap_or(&[]),
                    rows.gross[k].as_deref(),
                    rows.left_out[k].as_deref(),
                )?;
            }
        }
    }
    Ok(problems)
}

/// What enters each node of `feeds` at each DC state of `dc`, a row each,
/// of each region's `value` (`feeds.shares @ rested(...)`): summed in the
/// regions' order, where NumPy's product was BLAS's, of a kernel that BLAS
/// picks for the processor; the same where one region feeds the node. Falls
/// back to the exact dense fold (`0.0 * non_finite -> NaN`) whenever any
/// region value for that state or any stored share for that node is non-finite.
pub fn product(feeds: &Feeds, dc: &[usize], value: impl Fn(usize, i64) -> f64) -> Vec<Vec<f64>> {
    let rested: Vec<Vec<f64>> = (dc.iter())
        .map(|&i| feeds.regions.iter().map(|&r| value(i, r)).collect())
        .collect();
    let state_finite: Vec<bool> = rested
        .iter()
        .map(|values| values.iter().all(|v| v.is_finite()))
        .collect();
    (feeds.node_shares.iter())
        .map(|row| {
            let row_finite = row.iter().all(|&(_, a)| a.is_finite());
            (rested.iter().zip(&state_finite))
                .map(|(values, &sf)| {
                    if row_finite && sf {
                        row.iter().fold(0.0, |s, &(k, a)| s + a * values[k])
                    } else {
                        dot_row_dense(row, values)
                    }
                })
                .collect()
        })
        .collect()
}

/// An activity's period as a net's measuring keeps it, its wave read again
/// where it is needed: its index among the states, its number of times,
/// what it carries, its average and its most at any time, or what computing
/// that refused, and which of the net's regions its currents enter.
struct Switching {
    i: usize,
    points: usize,
    carried: Result<(f64, f64), Raised>,
    switched: Vec<bool>,
}

/// An activity's times and flat `regions.len() * width` entering currents
/// without materializing `gross` or `left_out`, preserving `wave()`'s exact
/// optional-row zero filling, length-1 broadcast, `gross` length validation,
/// and error precedence.
fn wave_currents_only<'s>(
    ats: &Ats<'s>,
    i: usize,
    regions: &[i64],
) -> Result<(std::borrow::Cow<'s, [f64]>, Vec<f64>), Raised> {
    match ats.states[i] {
        State::Held(at) => {
            let times = at.times.as_deref().unwrap_or(&[]);
            let width = times.len();
            let amperes_of = |r: i64| ats.amperes[i].get(&r).copied();
            let flat = by_region_flat(regions, width, |_, r| amperes_of(r))?;
            validate_by_region(regions, width, |_, r| at.gross.get(&r).map(Vec::as_slice))?;
            Ok((std::borrow::Cow::Borrowed(times), flat))
        }
        State::Derived(at) => {
            let (times, flat) = at.amperes_flat(regions)?;
            Ok((std::borrow::Cow::Owned(times), flat))
        }
    }
}

/// Materializes each of `regions` into one flat `regions.len() * times` buffer
/// using NumPy's `broadcast_to` rules (`None` -> zeros, `len == times` -> copy,
/// `len == 1` -> broadcast, else `Raised::Value`).
pub fn by_region_flat<'a>(
    regions: &[i64],
    times: usize,
    value: impl Fn(usize, i64) -> Option<&'a [f64]>,
) -> Result<Vec<f64>, Raised> {
    let total = regions
        .len()
        .checked_mul(times)
        .ok_or_else(|| Raised::Memory("flat waveform buffer size overflow".to_string()))?;
    let mut out = Vec::new();
    out.try_reserve_exact(total).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {} bytes for waveform buffer ({} x {times})",
            total.saturating_mul(std::mem::size_of::<f64>()),
            regions.len()
        ))
    })?;
    for (k, &r) in regions.iter().enumerate() {
        match value(k, r) {
            None => out.resize(out.len() + times, 0.0),
            Some(v) if v.len() == times => out.extend_from_slice(v),
            Some(v) if v.len() == 1 => out.resize(out.len() + times, v[0]),
            Some(v) => {
                return Err(Raised::Value(format!(
                    "operands could not be broadcast together with remapped shapes \
                     [original->remapped]: ({},)  and requested shape ({times},)",
                    v.len()
                )));
            }
        }
    }
    Ok(out)
}

/// Validates each of `regions` against [`by_region_flat`]'s exact broadcast
/// length predicate without allocating (`None`, `len == times`, or `len == 1`).
pub fn validate_by_region<'a>(
    regions: &[i64],
    times: usize,
    value: impl Fn(usize, i64) -> Option<&'a [f64]>,
) -> Result<(), Raised> {
    for (k, &r) in regions.iter().enumerate() {
        if let Some(v) = value(k, r)
            && v.len() != times
            && v.len() != 1
        {
            return Err(Raised::Value(format!(
                "operands could not be broadcast together with remapped shapes \
                 [original->remapped]: ({},)  and requested shape ({times},)",
                v.len()
            )));
        }
    }
    Ok(())
}

/// The temperature of the column of `tech`'s electromigration limits that
/// holds at a junction of `temperature_c`, in °C (tech.py's
/// `limit_column`'s), of the rules that the measuring holds: the rules'
/// error where none does.
pub fn limits_c(tech: &Tech, temperature_c: f64) -> Result<f64, Refused> {
    use pdk_rust_proto::ledare::electromigration::Answer;
    let column = tech.limit_column(temperature_c)?;
    let temperature = match &tech.pdk().signoff.electromigration.answer {
        Some(Answer::Limits(limits)) => (limits.columns.get(column))
            .and_then(|c| c.temperature.as_option())
            .cloned()
            .unwrap_or_default(),
        _ => Default::default(),
    };
    // `Tech` read every column's temperature in °C as it was made.
    quantity::value_in(&temperature, "degC").map_err(|e| Raised::Value(e.to_string()).into())
}

/// Flat equivalent of `carried_over`: `period_carried` on a flat
/// `regions × width` matrix, refusing empty `times` or `width != times.len()`.
fn carried_over_flat(
    times: &[f64],
    regions: usize,
    width: usize,
    values: &[f64],
) -> Result<(f64, f64), Raised> {
    if regions == 0 {
        return Ok((0.0, 0.0));
    }
    if times.is_empty() || width != times.len() {
        return Err(Raised::Value(format!(
            "currents of {width} times at {} times",
            times.len()
        )));
    }
    Ok(period_carried(times, matrix(values, regions, times.len())))
}

/// Weighted equivalent of [`carried_over_flat`] for grouped representative
/// waveforms (`multiplicities.len() × width`).
fn carried_over_flat_weighted(
    times: &[f64],
    multiplicities: &[usize],
    width: usize,
    values: &[f64],
) -> Result<(f64, f64), Raised> {
    if multiplicities.is_empty() {
        return Ok((0.0, 0.0));
    }
    if times.is_empty() || width != times.len() {
        return Err(Raised::Value(format!(
            "currents of {width} times at {} times",
            times.len()
        )));
    }
    Ok(period_carried_weighted(
        times,
        matrix(values, multiplicities.len(), times.len()),
        multiplicities,
    ))
}

/// Exact-order equivalent of [`carried_over_flat`] over a compact grouped
/// waveform matrix (`reps × width`), summing `group_of_index` in original
/// region order near `FLOOR` so rounding cannot flip the 1 pA net cutoff.
fn carried_over_flat_indexed(
    times: &[f64],
    reps: usize,
    group_of_index: &[usize],
    width: usize,
    values: &[f64],
) -> Result<(f64, f64), Raised> {
    if group_of_index.is_empty() {
        return Ok((0.0, 0.0));
    }
    if times.is_empty() || width != times.len() {
        return Err(Raised::Value(format!(
            "currents of {width} times at {} times",
            times.len()
        )));
    }
    Ok(period_carried_indexed(
        times,
        matrix(values, reps, times.len()),
        group_of_index,
    ))
}

/// figures.py's `period_carried` of `w`, a row of each region's currents
/// at each of `times`, as its wrapper refused what the crate doesn't take.
#[cfg(test)]
fn carried_over(times: &[f64], w: &[Vec<f64>]) -> Result<(f64, f64), Raised> {
    if w.is_empty() {
        return Ok((0.0, 0.0));
    }
    if times.is_empty() || w.iter().any(|row| row.len() != times.len()) {
        return Err(Raised::Value(format!(
            "currents of {} times at {} times",
            w[0].len(),
            times.len()
        )));
    }
    let values: Vec<f64> = w.iter().flatten().copied().collect();
    carried_over_flat(times, w.len(), w[0].len(), &values)
}

/// A matrix of `rows` of `columns`, of `values`, row after row.
pub fn matrix(values: &[f64], rows: usize, columns: usize) -> Matrix<'_> {
    Matrix {
        values,
        rows,
        columns,
    }
}

/// What turns the currents through a net's cross-sections and cuts into
/// what they are held to their limits by (measure.py's `Units`): mA per um
/// of a cross-section's length, and mA per cut.
pub struct Units {
    pub per_section: Vec<f64>,
    pub per_cut: Vec<f64>,
}

impl Units {
    pub fn of(network: &Network) -> Units {
        Units {
            per_section: (network.sections.iter())
                .map(|s| 1e6 / s.length())
                .collect(),
            per_cut: (network.cuts.iter())
                .map(|c| 1e3 / (c.shapes.len() as f64).max(1.0))
                .collect(),
        }
    }

    /// `currents`, a row each, each in its row's unit of `per`, `then`
    /// applied, row after row.
    pub fn scaled(
        &self,
        currents: &[Vec<f64>],
        per: &[f64],
        then: impl Fn(f64) -> f64,
    ) -> Vec<f64> {
        (currents.iter().zip(per))
            .flat_map(|(row, unit)| row.iter().map(move |v| v * unit))
            .map(then)
            .collect()
    }
}

/// Bytes per concatenated `sections ++ cuts` row across the larger of the
/// integration peak (`response` + `found` + `by_key`: `regions + 2 * FIGURES * n_act`)
/// and the recording peak (`response` + `found` + `record_range`'s `current` and
/// `limit`: `regions + (n_act + 2) * FIGURES`).
pub(crate) fn response_bytes_per_row(regions_count: usize, n_act: usize) -> usize {
    let figure_copies = n_act.saturating_mul(2).max(n_act.saturating_add(2));
    let figures_doubles = FIGURES.saturating_mul(figure_copies);
    regions_count
        .saturating_add(figures_doubles)
        .saturating_mul(std::mem::size_of::<f64>())
        .max(1)
}

/// Concatenated `sections ++ cuts` tile height aligned to `figures.rs`'s
/// `LANES = 4` SIMD lane grouping (floor 4, capped to `total_rows`).
#[cfg(test)]
pub(crate) fn response_tile_rows(
    total_rows: usize,
    regions_count: usize,
    n_act: usize,
    max_tile: Option<usize>,
) -> usize {
    response_tile_rows_with_budget(
        total_rows,
        regions_count,
        n_act,
        0,
        RESPONSE_BUDGET_BYTES,
        max_tile,
    )
}

/// Additional per-row live memory overhead for one switching response tile
/// beyond `response_bytes_per_row`: `PreparedResponse`'s CSR + scratch tables,
/// worst-case straddling tile limits, and (when region grouping is active)
/// `PeakCert`, per-period uncertainty flags, and grouped row scales.
pub(crate) fn switching_tile_extra_bytes(regions_count: usize, grouped: bool) -> usize {
    let base = PreparedResponse::extra_bytes_per_row(regions_count)
        .saturating_add(FIGURES * std::mem::size_of::<f64>());
    if grouped {
        base.saturating_add(
            std::mem::size_of::<Option<PeakCert>>()
                + 2 * std::mem::size_of::<bool>()
                + std::mem::size_of::<usize>()
                + std::mem::size_of::<f64>(),
        )
    } else {
        base
    }
}

/// As [`response_tile_rows`], accepting additional per-row metadata bytes and
/// an explicit remaining byte budget (used for grouped peak certification
/// metadata and fallback recomputation while `found` stays live).
pub(crate) fn response_tile_rows_with_budget(
    total_rows: usize,
    regions_count: usize,
    n_act: usize,
    extra_bytes_per_row: usize,
    budget_bytes: usize,
    max_tile: Option<usize>,
) -> usize {
    if total_rows == 0 {
        return 0;
    }
    if let Some(cap) = max_tile {
        return ((cap / 4) * 4).max(4).min(total_rows);
    }
    let bytes_per_row = response_bytes_per_row(regions_count, n_act)
        .saturating_add(extra_bytes_per_row)
        .max(1);
    let budget_rows = budget_bytes / bytes_per_row;
    if total_rows <= budget_rows {
        total_rows
    } else {
        ((budget_rows / 4) * 4).max(4).min(total_rows)
    }
}

/// Partition of a net's regions into canonical representative regions when
/// [`RegionGroups`] collapses at least two regions on that net.
struct WaveGrouping {
    reps: Vec<i64>,
    multiplicities: Vec<usize>,
    group_of_index: Vec<usize>,
}

fn wave_grouping(regions: &[i64], groups: Option<&RegionGroups>) -> Option<WaveGrouping> {
    let groups = groups.filter(|g| !g.is_empty())?;
    let mut reps = Vec::new();
    let mut multiplicities = Vec::new();
    let mut group_of_index = Vec::with_capacity(regions.len());
    let mut by_group_id: HashMap<usize, usize> = HashMap::new();
    let mut merged = false;
    for &r in regions {
        if let Some(gid) = groups.group_of(r) {
            if let Some(&g) = by_group_id.get(&gid) {
                multiplicities[g] += 1;
                group_of_index.push(g);
                merged = true;
            } else {
                let g = reps.len();
                by_group_id.insert(gid, g);
                reps.push(r);
                multiplicities.push(1);
                group_of_index.push(g);
            }
        } else {
            let g = reps.len();
            reps.push(r);
            multiplicities.push(1);
            group_of_index.push(g);
        }
    }
    merged.then_some(WaveGrouping {
        reps,
        multiplicities,
        group_of_index,
    })
}

/// Reads each switching activity's flat current wave and records its carried
/// bounds and per-region nonzero activity mask before dropping the waveform.
///
/// When `groups` collapses at least two regions of `regions` and the state
/// allows representative-only reads (`State::Held`, after validating all
/// original regions, or `State::Derived` with
/// [`Derive::representative_reads_preserve_errors`]), only one representative
/// region per group is read and weighted by its multiplicity in
/// [`period_carried_weighted`], falling back to exact-order
/// [`period_carried_indexed`] whenever `most` lies near [`FLOOR`].
fn collect_switching_waves(
    ats: &Ats<'_>,
    regions: &[i64],
    groups: Option<&RegionGroups>,
) -> Result<Vec<Switching>, Refused> {
    let grouping = wave_grouping(regions, groups);
    let mut waves: Vec<Switching> = Vec::with_capacity(ats.switching.len());
    for &i in ats.switching {
        let allow_rep = match ats.states[i] {
            State::Held(_) => true,
            State::Derived(at) => at.representative_reads_preserve_errors(),
        };
        if allow_rep && let Some(ref grouping) = grouping {
            if let State::Held(at) = ats.states[i] {
                let width = at.times.as_deref().unwrap_or(&[]).len();
                validate_by_region(regions, width, |_, r| ats.amperes[i].get(&r).copied())?;
                validate_by_region(regions, width, |_, r| at.gross.get(&r).map(Vec::as_slice))?;
            }
            let (times, flat) = wave_currents_only(ats, i, &grouping.reps)?;
            let points = times.len();
            let reps = grouping.reps.len();
            let width = flat.len().checked_div(reps).unwrap_or(0);
            let mut carried =
                carried_over_flat_weighted(&times, &grouping.multiplicities, width, &flat);
            if let Ok((_, most)) = carried
                && (!most.is_finite() || (0.5 * FLOOR..=2.0 * FLOOR).contains(&most))
            {
                carried =
                    carried_over_flat_indexed(&times, reps, &grouping.group_of_index, width, &flat);
            }
            let rep_switched: Vec<bool> = (0..reps)
                .map(|g| flat[g * width..(g + 1) * width].iter().any(|&v| v != 0.0))
                .collect();
            let switched = grouping
                .group_of_index
                .iter()
                .map(|&g| rep_switched[g])
                .collect();
            waves.push(Switching {
                i,
                points,
                carried,
                switched,
            });
            continue;
        }
        let (times, flat) = wave_currents_only(ats, i, regions)?;
        let points = times.len();
        let width = flat.len().checked_div(regions.len()).unwrap_or(0);
        let carried = carried_over_flat(&times, regions.len(), width, &flat);
        let switched = (0..regions.len())
            .map(|k| flat[k * width..(k + 1) * width].iter().any(|&v| v != 0.0))
            .collect();
        waves.push(Switching {
            i,
            points,
            carried,
            switched,
        });
    }
    Ok(waves)
}

/// What the net carries: the larger of what its regions let in and what they
/// draw, at a DC state, and that averaged over an activity's period, with its
/// most at any time.
fn net_carried_bounds(
    into: &[Vec<f64>],
    dc_count: usize,
    waves: &[Switching],
) -> Result<(f64, f64), Raised> {
    let mut carried: Vec<(f64, f64)> = (0..dc_count)
        .map(|j| {
            let column: Vec<f64> = into.iter().map(|row| row[j]).collect();
            let positive: Vec<f64> = column.iter().copied().filter(|&v| v > 0.0).collect();
            let negative: Vec<f64> = column.iter().filter(|&&v| v < 0.0).map(|v| -v).collect();
            let steady = python_max(sum(&positive), sum(&negative));
            (steady, steady)
        })
        .collect();
    for found in waves {
        carried.push(found.carried.clone()?);
    }
    let amperes = python_max_of(carried.iter().map(|c| c.0), 0.0);
    let most = python_max_of(carried.iter().map(|c| c.1), 0.0);
    Ok((amperes, most))
}

struct ComponentFeeds<'a> {
    member: Vec<bool>,
    ons: Vec<usize>,
    dc_here: Vec<usize>,
    here: Vec<usize>,
    share: HashMap<usize, f64>,
    active: Vec<&'a Switching>,
}

fn component_feeds<'a>(
    network: &Network,
    component: &[usize],
    feeds: &Feeds,
    into: &[Vec<f64>],
    dc_count: usize,
    waves: &'a [Switching],
    on_entries: &mut Vec<(usize, f64)>,
) -> ComponentFeeds<'a> {
    let mut member = vec![false; network.nodes];
    for &n in component {
        member[n] = true;
    }
    let mut on_pos = vec![usize::MAX; feeds.nodes.len()];
    let mut ons = Vec::new();
    for (n, &node) in feeds.nodes.iter().enumerate() {
        if member[node as usize] {
            on_pos[n] = ons.len();
            ons.push(n);
        }
    }
    let dc_here: Vec<usize> = (0..dc_count)
        .filter(|&j| ons.iter().any(|&n| into[n][j] != 0.0))
        .collect();
    let mut here: Vec<usize> = Vec::new();
    let mut share: HashMap<usize, f64> = HashMap::new();
    for k in 0..feeds.regions.len() {
        on_entries.clear();
        let mut nonzero = false;
        for &(n, s) in &feeds.region_shares[k] {
            let pos = on_pos[n];
            if pos != usize::MAX {
                if s != 0.0 {
                    nonzero = true;
                }
                on_entries.push((pos, s));
            }
        }
        if nonzero {
            here.push(k);
            share.insert(k, sum_sparse(ons.len(), on_entries));
        }
    }
    let active: Vec<&Switching> = (waves.iter())
        .filter(|found| here.iter().any(|&k| found.switched[k]))
        .collect();
    ComponentFeeds {
        member,
        ons,
        dc_here,
        here,
        share,
        active,
    }
}

fn resolve_component_exits(
    network: &Network,
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    ats: &Ats<'_>,
    into: &[Vec<f64>],
    sizes: &[Vec<f64>],
    problems: &mut Vec<String>,
) -> Result<Vec<Exit>, Raised> {
    let leaving = exits(network, &comp.member)?;
    if !leaving.is_empty() {
        return Ok(leaving);
    }
    let piece = Piece {
        feeds,
        ons: &comp.ons,
        here: &comp.here,
        share: &comp.share,
    };
    let at_states = DcState {
        into,
        sizes,
        dc_here: &comp.dc_here,
    };
    problems.extend(no_pin(network, &piece, ats, &at_states, &comp.active)?);
    let mut is_switched = vec![false; feeds.regions.len()];
    for &k in &comp.here {
        if comp.active.iter().any(|found| found.switched[k]) {
            is_switched[k] = true;
        }
    }
    let first = comp.ons.iter().copied().find(|&n| {
        comp.dc_here.iter().any(|&j| into[n][j] != 0.0)
            || feeds.node_shares[n]
                .iter()
                .any(|&(k, s)| is_switched[k] && s != 0.0)
    });
    let Some(first) = first else {
        let words = "index 0 is out of bounds for axis 0 with size 0";
        return Err(Raised::Index(words.to_string()));
    };
    Ok(vec![Exit {
        nodes: vec![feeds.nodes[first]],
        name: "no pin, so what enters it leaves through its other terminals".to_string(),
    }])
}

struct ExitRun<'a> {
    network: &'a Network,
    feeds: &'a Feeds,
    comp: &'a ComponentFeeds<'a>,
    net: &'a Net,
    named: &'static str,
    exit_name: &'a str,
    options: SolveOptions,
}

fn measure_exit_dc(
    run: &ExitRun<'_>,
    solved: &Solved,
    dc: &[usize],
    into: &[Vec<f64>],
    worst: &mut Worst,
) -> Result<(), Refused> {
    let dedup = solved.deduplicate_selected_columns(
        &run.feeds.nodes,
        &run.comp.ons,
        run.comp.dc_here.len(),
        |n, c| into[n][run.comp.dc_here[c]],
    );
    if dedup.kept.is_empty() {
        return Ok(());
    }
    let first = worst.by.len() as i64;
    let n_sec = run.network.sections.len();
    let n_cut = run.network.cuts.len();
    let mut sec_rec =
        worst::BatchRecorder::new(n_sec, matrix(&run.net.dc_section_limits, n_sec, 1), first)?;
    let mut cut_rec =
        worst::BatchRecorder::new(n_cut, matrix(&run.net.dc_cut_limits, n_cut, 1), first)?;
    let mut readout_buf = Vec::new();
    let max_rows = n_sec.max(n_cut);
    // Per-column live buffers: reused `readout_buf` (`max_rows`),
    // `BatchRecorder`'s `current` and `limit` (`2 * max_rows`),
    // plus `Names::add_rows`'s `sizes` scratch (`1` double/col).
    let dc_overhead = if max_rows > 0 {
        max_rows
            .saturating_mul(3)
            .saturating_add(1)
            .saturating_mul(std::mem::size_of::<f64>())
    } else {
        0
    };
    solved.solve_chunks_columns(
        &dedup,
        |n, c| into[n][run.comp.dc_here[c]],
        dc_overhead,
        run.options.solve_chunk,
        |k_range, pot_chunk| -> Result<(), Refused> {
            let count = k_range.len();
            let buf_len = max_rows
                .checked_mul(count)
                .ok_or_else(|| Raised::Memory("DC readout size overflow".to_string()))?;
            readout_buf.clear();
            if readout_buf.capacity() < buf_len {
                readout_buf.try_reserve_exact(buf_len).map_err(|_| {
                    Raised::Memory(format!(
                        "Unable to allocate DC readout buffer ({max_rows} x {count})"
                    ))
                })?;
            }
            for s in 0..n_sec {
                let unit = run.net.units.per_section[s];
                for local in 0..count {
                    readout_buf.push((solved.read_section(pot_chunk, s, local) * unit).abs());
                }
            }
            sec_rec.push(&mut worst.section.names, matrix(&readout_buf, n_sec, count))?;
            readout_buf.clear();
            for c in 0..n_cut {
                let unit = run.net.units.per_cut[c];
                for local in 0..count {
                    readout_buf.push((solved.read_cut(pot_chunk, c, local) * unit).abs());
                }
            }
            cut_rec.push(&mut worst.cut.names, matrix(&readout_buf, n_cut, count))?;
            Ok(())
        },
    )?;
    worst.by.extend(dedup.kept.iter().map(|&k| {
        (
            dc[run.comp.dc_here[k]],
            run.named,
            run.exit_name.to_string(),
            0,
        )
    }));
    sec_rec.finish(worst.section.kept())?;
    cut_rec.finish(worst.cut.kept())?;
    Ok(())
}

fn record_tile_figures(
    found: Vec<Vec<f64>>,
    r0: usize,
    r1: usize,
    n_sec: usize,
    first_by: i64,
    net: &Net,
    worst: &mut Worst,
) -> Result<(), Raised> {
    let sec_r0 = r0.min(n_sec);
    let sec_r1 = r1.min(n_sec);
    let sec_rows = sec_r1 - sec_r0;
    let cut_r0 = r0.saturating_sub(n_sec);
    let cut_r1 = r1.saturating_sub(n_sec);
    let cut_rows = cut_r1 - cut_r0;
    for (p, figures) in found.into_iter().enumerate() {
        let period_first = first_by + (p * FIGURES) as i64;
        let (sec_figs, cut_figs) = figures.split_at(sec_rows * FIGURES);
        if sec_rows > 0 {
            worst.section.record_range(
                sec_r0,
                matrix(sec_figs, sec_rows, FIGURES),
                matrix(
                    &net.section_limits[sec_r0 * FIGURES..sec_r1 * FIGURES],
                    sec_rows,
                    FIGURES,
                ),
                period_first,
            )?;
        }
        if cut_rows > 0 {
            worst.cut.record_range(
                cut_r0,
                matrix(cut_figs, cut_rows, FIGURES),
                matrix(
                    &net.cut_limits[cut_r0 * FIGURES..cut_r1 * FIGURES],
                    cut_rows,
                    FIGURES,
                ),
                period_first,
            )?;
        }
    }
    Ok(())
}

/// Dense per-row layer mapping for upper-bound pruning: section layers occupy
/// `0..num_sec_layers` and cut layers occupy `num_sec_layers..num_layers`.
struct NetLayerMap {
    row_layer: Vec<u32>,
    num_layers: usize,
    sec_layer_id: HashMap<String, usize>,
    cut_layer_id: HashMap<String, usize>,
}

impl NetLayerMap {
    fn of(network: &Network) -> Self {
        let mut sec_layer_id: HashMap<String, usize> = HashMap::new();
        let mut cut_layer_id: HashMap<String, usize> = HashMap::new();
        let mut row_layer = Vec::with_capacity(network.sections.len() + network.cuts.len());
        let mut next_id = 0usize;
        for s in &network.sections {
            let id = *sec_layer_id.entry(s.layer.clone()).or_insert_with(|| {
                let id = next_id;
                next_id += 1;
                id
            });
            row_layer.push(id as u32);
        }
        for c in &network.cuts {
            let id = *cut_layer_id.entry(c.layer.clone()).or_insert_with(|| {
                let id = next_id;
                next_id += 1;
                id
            });
            row_layer.push(id as u32);
        }
        Self {
            row_layer,
            num_layers: next_id,
            sec_layer_id,
            cut_layer_id,
        }
    }
}

/// Syncs `bounds` from all rows currently recorded in `worst` (after DC states).
fn sync_bounds_from_worst(
    n_sec: usize,
    layer_map: &NetLayerMap,
    worst: &Worst,
    bounds: &mut PruneBounds,
) {
    for r in 0..n_sec {
        let lid = layer_map.row_layer[r] as usize;
        bounds.update_from_kept(
            r,
            lid,
            0,
            worst.section.key[r],
            worst.section.value[r],
            worst.section.names.largest_of(r),
        );
    }
    let n_cut = worst.cut.key.len();
    for c in 0..n_cut {
        let global_r = n_sec + c;
        let lid = layer_map.row_layer[global_r] as usize;
        bounds.update_from_kept(
            global_r,
            lid,
            1,
            worst.cut.key[c],
            worst.cut.value[c],
            worst.cut.names.largest_of(c),
        );
    }
}

/// Verifies at the end of a pruned net measurement that no pruned layer ended
/// in a noise-floor (`<= zero`) regime where omitted rows' `Names::first` could
/// affect `first_named` or `naming`. If this rare check fails, the caller
/// re-runs the net without pruning for bit-for-bit parity.
fn pruned_layers_verified(
    network: &Network,
    worst: &Worst,
    layer_map: &NetLayerMap,
    bounds: &PruneBounds,
) -> bool {
    let check_store = |store: &Store,
                       layers_iter: &mut dyn Iterator<Item = &str>,
                       layer_ids: &HashMap<String, usize>|
     -> bool {
        let zero = store.names.zero();
        if !zero.is_finite() {
            return false;
        }
        let mut seen_layers = HashSet::new();
        for (layer, ks) in by_layer(layers_iter, &store.key) {
            let lid = layer_ids[&layer];
            seen_layers.insert(lid);
            if !bounds.layer_pruned[lid] {
                continue;
            }
            let judged = first_worst(&ks, &store.key, &store.limit);
            let named = first_named(&ks, judged, &store.key, &store.value, &store.limit, zero);
            if !store.key[judged].is_finite()
                || !store.value[judged].is_finite()
                || store.value[judged].abs() <= zero
            {
                return false;
            }
            if !store.key[named].is_finite() || store.names.largest_of(named) <= zero {
                return false;
            }
            for &k in &ks {
                if store.limit[k] > 0.0 && store.key[k] > 1.0 && store.names.largest_of(k) <= zero {
                    return false;
                }
            }
        }
        for &lid in layer_ids.values() {
            if bounds.layer_pruned[lid]
                && !seen_layers.contains(&lid)
                && bounds.layer_earliest_active[lid] != usize::MAX
            {
                return false;
            }
        }
        true
    };
    let mut sec_iter = network.sections.iter().map(|s| s.layer.as_str());
    if !check_store(&worst.section, &mut sec_iter, &layer_map.sec_layer_id) {
        return false;
    }
    let mut cut_iter = network.cuts.iter().map(|c| c.layer.as_str());
    check_store(&worst.cut, &mut cut_iter, &layer_map.cut_layer_id)
}

/// Records one [`PrunedPeriod`] for tile `r0..r1` at column offset
/// `period_first`, optionally skipping rows flagged in `skip` (uncertain
/// grouped rows that will be recorded from ungrouped refinement instead).
#[allow(clippy::too_many_arguments)]
fn record_pruned_period(
    pruned: &PrunedPeriod,
    r0: usize,
    r1: usize,
    n_sec: usize,
    period_first: i64,
    net: &Net,
    worst: &mut Worst,
    skip: Option<&[bool]>,
) -> Result<(), Raised> {
    let sec_r0 = r0.min(n_sec);
    let sec_r1 = r1.min(n_sec);
    let sec_rows = sec_r1 - sec_r0;
    let cut_r0 = r0.saturating_sub(n_sec);
    let cut_r1 = r1.saturating_sub(n_sec);
    let cut_rows = cut_r1 - cut_r0;
    match pruned {
        PrunedPeriod::Dense(figures) => match skip {
            None => {
                let (sec_figs, cut_figs) = figures.split_at(sec_rows * FIGURES);
                if sec_rows > 0 {
                    worst.section.record_range(
                        sec_r0,
                        matrix(sec_figs, sec_rows, FIGURES),
                        matrix(
                            &net.section_limits[sec_r0 * FIGURES..sec_r1 * FIGURES],
                            sec_rows,
                            FIGURES,
                        ),
                        period_first,
                    )?;
                }
                if cut_rows > 0 {
                    worst.cut.record_range(
                        cut_r0,
                        matrix(cut_figs, cut_rows, FIGURES),
                        matrix(
                            &net.cut_limits[cut_r0 * FIGURES..cut_r1 * FIGURES],
                            cut_rows,
                            FIGURES,
                        ),
                        period_first,
                    )?;
                }
            }
            Some(uncertain) => {
                let tile_rows = r1 - r0;
                for (local_r, &is_uncertain) in uncertain.iter().enumerate().take(tile_rows) {
                    if is_uncertain {
                        continue;
                    }
                    let off = local_r * FIGURES;
                    let figs: &[f64; FIGURES] = figures[off..off + FIGURES]
                        .try_into()
                        .expect("FIGURES slice");
                    let global_r = r0 + local_r;
                    if global_r < n_sec {
                        let lo = global_r * FIGURES;
                        let lims: &[f64; FIGURES] = net.section_limits[lo..lo + FIGURES]
                            .try_into()
                            .expect("FIGURES slice");
                        worst
                            .section
                            .record_row(global_r, figs, lims, period_first)?;
                    } else {
                        let c = global_r - n_sec;
                        let lo = c * FIGURES;
                        let lims: &[f64; FIGURES] = net.cut_limits[lo..lo + FIGURES]
                            .try_into()
                            .expect("FIGURES slice");
                        worst.cut.record_row(c, figs, lims, period_first)?;
                    }
                }
            }
        },
        PrunedPeriod::Sparse { rows, values } => {
            for (&r, figs) in rows.iter().zip(values) {
                let local_r = r as usize;
                if skip.is_some_and(|unc| unc[local_r]) {
                    continue;
                }
                let global_r = r0 + local_r;
                if global_r < n_sec {
                    let lo = global_r * FIGURES;
                    let lims: &[f64; FIGURES] = net.section_limits[lo..lo + FIGURES]
                        .try_into()
                        .expect("FIGURES slice");
                    worst
                        .section
                        .record_row(global_r, figs, lims, period_first)?;
                } else {
                    let c = global_r - n_sec;
                    let lo = c * FIGURES;
                    let lims: &[f64; FIGURES] = net.cut_limits[lo..lo + FIGURES]
                        .try_into()
                        .expect("FIGURES slice");
                    worst.cut.record_row(c, figs, lims, period_first)?;
                }
            }
        }
    }
    Ok(())
}

/// Builds flat per-row limits (`(r1 - r0) * FIGURES`) for tile `r0..r1`,
/// borrowing directly from `section_limits` or `cut_limits` whenever the tile
/// does not straddle the section/cut boundary.
fn tile_limits<'a>(
    net: &'a Net,
    r0: usize,
    r1: usize,
    n_sec: usize,
) -> std::borrow::Cow<'a, [f64]> {
    if r1 <= n_sec {
        std::borrow::Cow::Borrowed(&net.section_limits[r0 * FIGURES..r1 * FIGURES])
    } else if r0 >= n_sec {
        let c0 = r0 - n_sec;
        let c1 = r1 - n_sec;
        std::borrow::Cow::Borrowed(&net.cut_limits[c0 * FIGURES..c1 * FIGURES])
    } else {
        let sec_slice = &net.section_limits[r0 * FIGURES..n_sec * FIGURES];
        let cut_slice = &net.cut_limits[..(r1 - n_sec) * FIGURES];
        let mut combined = Vec::with_capacity(sec_slice.len() + cut_slice.len());
        combined.extend_from_slice(sec_slice);
        combined.extend_from_slice(cut_slice);
        std::borrow::Cow::Owned(combined)
    }
}

/// Conservative grouped `L1` scale (`unit * here_count`) for each row in tile
/// `r0..r1`, used to pad upper bounds and shrink lower bounds when region
/// grouping is active.
fn tile_row_scales(run: &ExitRun<'_>, r0: usize, r1: usize, here_count: usize) -> Vec<f64> {
    let n_sec = run.network.sections.len();
    let count = here_count as f64;
    (r0..r1)
        .map(|global_row| {
            let unit = if global_row < n_sec {
                run.net.units.per_section[global_row]
            } else {
                run.net.units.per_cut[global_row - n_sec]
            };
            unit * count
        })
        .collect()
}

/// Combined sparse right-hand side columns for a switching component whose
/// identically-fed regions have been collapsed by [`RegionGroups`].
struct SwitchingBasis {
    rep_regions: Vec<i64>,
    /// Index into `comp.here` of each representative in `rep_regions`, used
    /// when a custom [`Derive`] does not opt into representative-only reads.
    rep_indices: Vec<usize>,
    /// Number of original component regions collapsed into each basis column.
    group_sizes: Vec<usize>,
    basis_shares: Vec<Vec<(usize, f64)>>,
}

fn component_share_col(feeds: &Feeds, member: &[bool], k: usize) -> Vec<(usize, f64)> {
    feeds.region_shares[k]
        .iter()
        .copied()
        .filter(|&(n, _)| member[feeds.nodes[n] as usize])
        .collect()
}

fn combine_group_shares(
    feeds: &Feeds,
    member: &[bool],
    members: &[usize],
) -> Option<Vec<(usize, f64)>> {
    let mut per_node: HashMap<usize, f64> = HashMap::new();
    for &k in members {
        for &(n, share) in &feeds.region_shares[k] {
            if !member[feeds.nodes[n] as usize] {
                continue;
            }
            if !share.is_finite() {
                return None;
            }
            let sum = per_node.entry(n).or_insert(0.0);
            *sum += share;
            if !sum.is_finite() {
                return None;
            }
        }
    }
    let mut combined: Vec<(usize, f64)> = per_node.into_iter().collect();
    combined.sort_unstable_by_key(|&(n, _)| n);
    Some(combined)
}

/// Combines sparse feed-share columns of a switching component's regions
/// (`comp.here`) that belong to the same [`RegionGroups`] group.
///
/// Returns `None` when `groups` does not collapse at least two regions on this
/// component, or when any region on this component has a non-finite share
/// (preserving exact ungrouped column indices and error precedence in
/// `Solved::validate_rhs_sparse`). Any group whose finite share sum overflows
/// stays ungrouped in its original `comp.here` order.
fn build_switching_basis(
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    groups: Option<&RegionGroups>,
) -> Option<SwitchingBasis> {
    let groups = groups.filter(|g| !g.is_empty())?;
    let mut members_by_group: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut any_multi = false;
    for &k in &comp.here {
        if feeds.region_shares[k]
            .iter()
            .any(|&(n, share)| comp.member[feeds.nodes[n] as usize] && !share.is_finite())
        {
            return None;
        }
        if let Some(gid) = groups.group_of(feeds.regions[k]) {
            let entry = members_by_group.entry(gid).or_default();
            entry.push(k);
            if entry.len() == 2 {
                any_multi = true;
            }
        }
    }
    if !any_multi {
        return None;
    }
    let mut combined_by_group: HashMap<usize, Option<Vec<(usize, f64)>>> = HashMap::new();
    for (gid, members) in &members_by_group {
        if members.len() >= 2
            && let Some(combined) = combine_group_shares(feeds, &comp.member, members)
        {
            combined_by_group.insert(*gid, Some(combined));
        }
    }
    if combined_by_group.is_empty() {
        return None;
    }
    let mut rep_regions = Vec::with_capacity(comp.here.len());
    let mut rep_indices = Vec::with_capacity(comp.here.len());
    let mut group_sizes = Vec::with_capacity(comp.here.len());
    let mut basis_shares = Vec::with_capacity(comp.here.len());
    for (idx, &k) in comp.here.iter().enumerate() {
        let region = feeds.regions[k];
        match groups
            .group_of(region)
            .and_then(|gid| combined_by_group.get_mut(&gid).map(|slot| (gid, slot)))
        {
            Some((gid, slot)) => {
                if let Some(combined) = slot.take() {
                    rep_regions.push(region);
                    rep_indices.push(idx);
                    group_sizes.push(members_by_group[&gid].len());
                    basis_shares.push(combined);
                }
            }
            None => {
                rep_regions.push(region);
                rep_indices.push(idx);
                group_sizes.push(1);
                basis_shares.push(component_share_col(feeds, &comp.member, k));
            }
        }
    }
    Some(SwitchingBasis {
        rep_regions,
        rep_indices,
        group_sizes,
        basis_shares,
    })
}

/// Per-row bidirectional peak certification parameters for tile `r0..r1`:
/// `Some(PeakCert { row_scale: unit * here_count, bi_limit })` for rows where
/// the bidirectional figure applies, and `None` otherwise.
fn tile_peak_certs(
    run: &ExitRun<'_>,
    r0: usize,
    r1: usize,
    here_count: usize,
) -> Vec<Option<PeakCert>> {
    let n_sec = run.network.sections.len();
    let count = here_count as f64;
    (r0..r1)
        .map(|global_row| {
            let (bi_limit, unit) = if global_row < n_sec {
                (
                    run.net.section_limits[global_row * FIGURES + 1],
                    run.net.units.per_section[global_row],
                )
            } else {
                let cut_idx = global_row - n_sec;
                (
                    run.net.cut_limits[cut_idx * FIGURES + 1],
                    run.net.units.per_cut[cut_idx],
                )
            };
            (!bi_limit.is_nan()).then_some(PeakCert {
                row_scale: unit * count,
                bi_limit,
            })
        })
        .collect()
}

/// Solves `dedup` and scatters unit-scaled readout values for `out_rows` output
/// rows (mapped to global section/cut indices by `global_row_at`) into
/// `tile_buf` (`out_rows × regions_count`).
#[allow(clippy::too_many_arguments)]
fn fill_response_rows<'a>(
    run: &ExitRun<'_>,
    solved: &Solved,
    dedup: &Deduplicated,
    col_entries: impl Fn(usize) -> &'a [(usize, f64)],
    out_rows: usize,
    global_row_at: impl Fn(usize) -> usize,
    regions_count: usize,
    tile_buf: &mut [f64],
) -> Result<(), Refused> {
    fill_response_rows_with_v_max(
        run,
        solved,
        dedup,
        col_entries,
        out_rows,
        global_row_at,
        regions_count,
        tile_buf,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
fn fill_response_rows_with_v_max<'a>(
    run: &ExitRun<'_>,
    solved: &Solved,
    dedup: &Deduplicated,
    col_entries: impl Fn(usize) -> &'a [(usize, f64)],
    out_rows: usize,
    global_row_at: impl Fn(usize) -> usize,
    regions_count: usize,
    tile_buf: &mut [f64],
    mut col_v_max: Option<&mut [f64]>,
) -> Result<(), Refused> {
    let n_sec = run.network.sections.len();
    let n_unk = solved.size();
    solved.solve_chunks_sparse(
        dedup,
        &run.feeds.nodes,
        col_entries,
        run.options.solve_chunk,
        |k_range, pot_chunk| -> Result<(), Refused> {
            for (local, k) in k_range.enumerate() {
                let cols = &dedup.cols_of_kept[k];
                if let Some(v_max) = col_v_max.as_deref_mut() {
                    let col_slice = &pot_chunk[local * n_unk..(local + 1) * n_unk];
                    let mut m = 0.0f64;
                    for &v in col_slice {
                        let a = v.abs();
                        if !a.is_finite() {
                            m = f64::INFINITY;
                            break;
                        }
                        if a > m {
                            m = a;
                        }
                    }
                    for &c in cols {
                        v_max[c] = m;
                    }
                }
                for out_row in 0..out_rows {
                    let global_row = global_row_at(out_row);
                    let val = if global_row < n_sec {
                        solved.read_section(pot_chunk, global_row, local)
                            * run.net.units.per_section[global_row]
                    } else {
                        let cut_idx = global_row - n_sec;
                        solved.read_cut(pot_chunk, cut_idx, local) * run.net.units.per_cut[cut_idx]
                    };
                    let row_offset = out_row * regions_count;
                    for &c in cols {
                        tile_buf[row_offset + c] = val;
                    }
                }
            }
            Ok(())
        },
    )
}

/// Recomputes switching figures using the original ungrouped regions for the
/// Recomputes switching figures using the original ungrouped regions for only
/// the `(row, period)` pairs whose grouped peak direction was uncertified
/// (`uncertain_by_period`), tiling strictly inside `fallback_budget` and
/// patching `found` in place while leaving certified periods untouched.
#[allow(clippy::too_many_arguments)]
fn refine_uncertain_rows(
    run: &ExitRun<'_>,
    solved: &Solved,
    ats: &Ats<'_>,
    r0: usize,
    uncertain_local: &[usize],
    uncertain_by_period: &[Vec<usize>],
    all_within: &[i64],
    fallback_budget: usize,
    ungrouped_dedup: &mut Option<Deduplicated>,
    found: &mut [Vec<f64>],
) -> Result<(), Refused> {
    let uncertain_periods: Vec<usize> = uncertain_by_period
        .iter()
        .enumerate()
        .filter_map(|(p, rows)| (!rows.is_empty()).then_some(p))
        .collect();
    if uncertain_periods.is_empty() || uncertain_local.is_empty() {
        return Ok(());
    }
    let sub_active: Vec<&Switching> = uncertain_periods
        .iter()
        .map(|&p| run.comp.active[p])
        .collect();
    let here_count = run.comp.here.len();
    let col_entries = |c: usize| run.feeds.region_shares[run.comp.here[c]].as_slice();
    let dedup = ungrouped_dedup.get_or_insert_with(|| {
        solved.deduplicate_sparse(&run.feeds.nodes, here_count, col_entries)
    });
    let chunk_rows = response_tile_rows_with_budget(
        uncertain_local.len(),
        here_count,
        sub_active.len(),
        PreparedResponse::extra_bytes_per_row(here_count),
        fallback_budget,
        run.options.response_tile,
    );
    let resp_elems = chunk_rows
        .checked_mul(here_count)
        .ok_or_else(|| Raised::Memory("ungrouped fallback buffer size overflow".to_string()))?;
    let mut response = Vec::new();
    response.try_reserve_exact(resp_elems).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {} bytes for ungrouped fallback ({chunk_rows} x {here_count})",
            resp_elems.saturating_mul(std::mem::size_of::<f64>())
        ))
    })?;
    response.resize(resp_elems, 0.0);
    for subset in uncertain_local.chunks(chunk_rows) {
        let sub_rows = subset.len();
        let sub_buf = &mut response[..sub_rows * here_count];
        fill_response_rows(
            run,
            solved,
            dedup,
            col_entries,
            sub_rows,
            |out_row| r0 + subset[out_row],
            here_count,
            sub_buf,
        )?;
        let exact_found = figures_over(sub_buf, &sub_active, all_within, ats, None, None)?;
        for (&p, src) in uncertain_periods.iter().zip(&exact_found) {
            let dst = &mut found[p];
            let unc_p = &uncertain_by_period[p];
            for (out_row, &row_in_tile) in subset.iter().enumerate() {
                if unc_p.binary_search(&row_in_tile).is_ok() {
                    let dst_off = row_in_tile * FIGURES;
                    let src_off = out_row * FIGURES;
                    dst[dst_off..dst_off + FIGURES]
                        .copy_from_slice(&src[src_off..src_off + FIGURES]);
                }
            }
        }
    }
    Ok(())
}

/// Collects indices where `flags[idx]` is `true` into an exact-capacity `Vec`
/// so index vectors never double past their true length under memory budgets.
fn collect_true_indices(flags: &[bool]) -> Vec<usize> {
    let count = flags.iter().filter(|&&flag| flag).count();
    let mut out = Vec::with_capacity(count);
    for (idx, &flag) in flags.iter().enumerate() {
        if flag {
            out.push(idx);
        }
    }
    out
}

/// Shared grouped period evaluation cached in `by_key` / `held_cache` and
/// retained in `buffered` until per-period ungrouped refinement finishes.
type CachedPrunedPeriod = Rc<(PrunedPeriod, Vec<usize>)>;

/// Sums exact heap capacity bytes held by distinct `Rc` targets in `buffered`
/// (plus the outer `buffered` vector header slice).
fn buffered_pruned_live_bytes(buffered: &[CachedPrunedPeriod]) -> usize {
    let mut seen_ptrs = HashSet::new();
    let mut total = buffered
        .len()
        .saturating_mul(std::mem::size_of::<CachedPrunedPeriod>());
    for entry in buffered {
        if !seen_ptrs.insert(Rc::as_ptr(entry) as usize) {
            continue;
        }
        let period_bytes = match &entry.0 {
            PrunedPeriod::Dense(v) => v.capacity().saturating_mul(std::mem::size_of::<f64>()),
            PrunedPeriod::Sparse { rows, values } => rows
                .capacity()
                .saturating_mul(std::mem::size_of::<u32>())
                .saturating_add(
                    values
                        .capacity()
                        .saturating_mul(std::mem::size_of::<[f64; FIGURES]>()),
                ),
        };
        let unc_bytes = entry
            .1
            .capacity()
            .saturating_mul(std::mem::size_of::<usize>());
        total = total.saturating_add(period_bytes).saturating_add(unc_bytes);
    }
    total
}

/// Recomputes switching figures using the original ungrouped regions for only
/// the `(row, period)` pairs whose grouped peak direction was uncertified
/// (`buffered[p].1`), then records every row in `uncertain_local` across
/// `0..active.len()` in exact chronological order reading certified periods
/// directly from `buffered` without allocating a second copy.
#[allow(clippy::too_many_arguments)]
fn refine_uncertain_rows_pruned(
    run: &ExitRun<'_>,
    solved: &Solved,
    ats: &Ats<'_>,
    r0: usize,
    tile_rows: usize,
    first_by: i64,
    uncertain_local: &[usize],
    buffered: &[CachedPrunedPeriod],
    all_within: &[i64],
    fallback_budget: usize,
    ungrouped_dedup: &mut Option<Deduplicated>,
    layer_map: &NetLayerMap,
    bounds: &mut PruneBounds,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let n_periods = run.comp.active.len();
    let mut period_to_sub = vec![usize::MAX; n_periods];
    let mut uncertain_periods = Vec::new();
    for (p, entry) in buffered.iter().enumerate() {
        if !entry.1.is_empty() {
            period_to_sub[p] = uncertain_periods.len();
            uncertain_periods.push(p);
        }
    }
    if uncertain_periods.is_empty() || uncertain_local.is_empty() {
        return Ok(());
    }
    let sub_active: Vec<&Switching> = uncertain_periods
        .iter()
        .map(|&p| run.comp.active[p])
        .collect();
    let n_sec = run.network.sections.len();
    let here_count = run.comp.here.len();
    let col_entries = |c: usize| run.feeds.region_shares[run.comp.here[c]].as_slice();
    let dedup = ungrouped_dedup.get_or_insert_with(|| {
        solved.deduplicate_sparse(&run.feeds.nodes, here_count, col_entries)
    });
    let chunk_rows = response_tile_rows_with_budget(
        uncertain_local.len(),
        here_count,
        sub_active.len(),
        PreparedResponse::extra_bytes_per_row(here_count),
        fallback_budget,
        run.options.response_tile,
    );
    let resp_elems = chunk_rows
        .checked_mul(here_count)
        .ok_or_else(|| Raised::Memory("ungrouped fallback buffer size overflow".to_string()))?;
    let mut response = Vec::new();
    response.try_reserve_exact(resp_elems).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {} bytes for ungrouped fallback ({chunk_rows} x {here_count})",
            resp_elems.saturating_mul(std::mem::size_of::<f64>())
        ))
    })?;
    response.resize(resp_elems, 0.0);
    let mut in_subset = vec![false; tile_rows];
    let record_one = |global_r: usize,
                      figs: &[f64; FIGURES],
                      period_first: i64,
                      from_exact: bool,
                      bounds: &mut PruneBounds,
                      worst: &mut Worst|
     -> Result<(), Raised> {
        let lid = layer_map.row_layer[global_r] as usize;
        if global_r < n_sec {
            let lo = global_r * FIGURES;
            let lims: &[f64; FIGURES] = run.net.section_limits[lo..lo + FIGURES]
                .try_into()
                .expect("FIGURES slice");
            worst
                .section
                .record_row(global_r, figs, lims, period_first)?;
            if from_exact {
                bounds.update_row(global_r, lid, 0, *figs, *figs, lims);
            }
        } else {
            let c = global_r - n_sec;
            let lo = c * FIGURES;
            let lims: &[f64; FIGURES] = run.net.cut_limits[lo..lo + FIGURES]
                .try_into()
                .expect("FIGURES slice");
            worst.cut.record_row(c, figs, lims, period_first)?;
            if from_exact {
                bounds.update_row(global_r, lid, 1, *figs, *figs, lims);
            }
        }
        Ok(())
    };

    for subset in uncertain_local.chunks(chunk_rows) {
        let sub_rows = subset.len();
        let sub_buf = &mut response[..sub_rows * here_count];
        fill_response_rows(
            run,
            solved,
            dedup,
            col_entries,
            sub_rows,
            |out_row| r0 + subset[out_row],
            here_count,
            sub_buf,
        )?;
        let exact_found = figures_over(sub_buf, &sub_active, all_within, ats, None, None)?;
        for &local_r in subset {
            in_subset[local_r] = true;
        }
        for (p, entry) in buffered.iter().enumerate() {
            let period_first = first_by + (p * FIGURES) as i64;
            let unc_p = &entry.1;
            let sub_p = period_to_sub[p];
            // Record exact ungrouped figures for rows in `subset` uncertified on `p`.
            if sub_p != usize::MAX {
                for (out_row, &local_r) in subset.iter().enumerate() {
                    if unc_p.binary_search(&local_r).is_ok() {
                        let src_off = out_row * FIGURES;
                        let figs: &[f64; FIGURES] = exact_found[sub_p][src_off..src_off + FIGURES]
                            .try_into()
                            .expect("FIGURES slice");
                        record_one(r0 + local_r, figs, period_first, true, bounds, worst)?;
                    }
                }
            }
            // Record certified grouped figures for rows in `subset` certified on `p`.
            match &entry.0 {
                PrunedPeriod::Dense(figures) => {
                    for &local_r in subset {
                        if unc_p.binary_search(&local_r).is_ok() {
                            continue;
                        }
                        let off = local_r * FIGURES;
                        let figs: &[f64; FIGURES] = figures[off..off + FIGURES]
                            .try_into()
                            .expect("FIGURES slice");
                        record_one(r0 + local_r, figs, period_first, false, bounds, worst)?;
                    }
                }
                PrunedPeriod::Sparse { rows, values } => {
                    for (&r, figs) in rows.iter().zip(values) {
                        let local_r = r as usize;
                        if in_subset[local_r] && unc_p.binary_search(&local_r).is_err() {
                            record_one(r0 + local_r, figs, period_first, false, bounds, worst)?;
                        }
                    }
                }
            }
        }
        for &local_r in subset {
            in_subset[local_r] = false;
        }
    }
    Ok(())
}

/// Evaluates and records one switching response tile (`r0..r1`) using provably
/// bit-exact upper-bound row pruning against `bounds`.
///
/// Repeated period keys share one `Rc` result and are evicted on their final
/// use so distinct periods are never duplicated across caches and buffers.
/// For ungrouped tiles (`!grouped`), each period's surviving rows are recorded
/// directly into `worst`. For grouped tiles (`grouped`), certification is
/// tracked per `(row, period)`; certified rows are recorded and outer buffers
/// released before ungrouped refinement runs only on uncertified `(row, period)`
/// pairs.
#[allow(clippy::too_many_arguments)]
fn eval_and_record_tile_pruned(
    run: &ExitRun<'_>,
    solved: &Solved,
    ats: &Ats<'_>,
    r0: usize,
    r1: usize,
    first_by: i64,
    within: &[i64],
    all_within: &[i64],
    full_projection: Option<(&[i64], &[usize])>,
    response: &mut Vec<f64>,
    needed: usize,
    grouped: bool,
    ungrouped_dedup: &mut Option<Deduplicated>,
    layer_map: &NetLayerMap,
    bounds: &mut PruneBounds,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let active = &run.comp.active;
    if active.iter().any(|found| found.points == 0) {
        return Err(
            Raised::Index("index -1 is out of bounds for axis 0 with size 0".to_string()).into(),
        );
    }
    let tile_rows = r1 - r0;
    let regions = within.len();
    if tile_rows == 0 {
        return Ok(());
    }
    let n_sec = run.network.sections.len();
    let sec_r0 = r0.min(n_sec);
    let sec_r1 = r1.min(n_sec);
    let n_sec_in_tile = sec_r1 - sec_r0;

    // Count remaining uses of each derived period key so single-use keys are
    // never cached and multi-use keys share one `Rc` and evict on last use.
    let mut derived_remaining: HashMap<usize, usize> = HashMap::new();
    for period in active {
        if let Some(key) = ats.states[period.i].key() {
            *derived_remaining.entry(key).or_insert(0) += 1;
        }
    }

    // Read all held waves first to preserve exact held-before-derived error
    // precedence from `figures_over`, and deduplicate identical held periods by
    // assigning a compact equivalence ID before integrating.
    type HeldWave<'a> = (std::borrow::Cow<'a, [f64]>, Vec<f64>);
    let mut held_waves: Vec<Option<HeldWave<'_>>> = (0..active.len()).map(|_| None).collect();
    let mut held_count = 0usize;
    for (p, period) in active.iter().enumerate() {
        if ats.states[period.i].key().is_none() {
            held_waves[p] = Some(wave_for_figures(ats, period.i, within, full_projection)?);
            held_count += 1;
        }
    }
    let mut held_class: Vec<usize> = vec![usize::MAX; active.len()];
    let mut held_remaining: Vec<usize> = Vec::new();
    if held_count > 1 {
        let mut by_bits: HashMap<(usize, Vec<u64>, Vec<u64>), usize> = HashMap::new();
        for (p, wave) in held_waves.iter().enumerate() {
            let Some((times, values)) = wave.as_ref() else {
                continue;
            };
            let width = values.len().checked_div(regions).unwrap_or(0);
            let hkey = (
                width,
                values.iter().map(|v| v.to_bits()).collect(),
                times.iter().map(|v| v.to_bits()).collect(),
            );
            let id = *by_bits.entry(hkey).or_insert_with(|| {
                let id = held_remaining.len();
                held_remaining.push(0);
                id
            });
            held_class[p] = id;
            held_remaining[id] += 1;
        }
    }

    let mut buffered: Vec<CachedPrunedPeriod> = if grouped {
        Vec::with_capacity(active.len())
    } else {
        Vec::new()
    };

    {
        let prepared = PreparedResponse::new(matrix(&response[..needed], tile_rows, regions));
        let row_limits = tile_limits(run.net, r0, r1, n_sec);
        let row_scales = grouped.then(|| tile_row_scales(run, r0, r1, all_within.len()));
        let spec = PruneTileSpec {
            global_row_start: r0,
            n_sec_in_tile,
            row_layer: &layer_map.row_layer[r0..r1],
            row_limits: &row_limits,
            row_scales: row_scales.as_deref(),
        };
        let peak_certs = grouped.then(|| tile_peak_certs(run, r0, r1, all_within.len()));
        let mut unc_buf = if grouped {
            vec![false; tile_rows]
        } else {
            Vec::new()
        };

        let mut by_key: HashMap<usize, CachedPrunedPeriod> = HashMap::new();
        let mut held_cache: HashMap<usize, CachedPrunedPeriod> = HashMap::new();

        let mut eval_one = |one: Period<'_>, bounds: &mut PruneBounds| -> CachedPrunedPeriod {
            if grouped {
                unc_buf.fill(false);
            }
            let res = prepared.over_period_pruned(
                one,
                &spec,
                bounds,
                peak_certs
                    .as_deref()
                    .map(|certs| (certs, unc_buf.as_mut_slice())),
            );
            let unc_rows: Vec<usize> = if grouped {
                collect_true_indices(&unc_buf)
            } else {
                Vec::new()
            };
            Rc::new((res, unc_rows))
        };

        for (p, period) in active.iter().enumerate() {
            let period_first = first_by + (p * FIGURES) as i64;
            let entry: CachedPrunedPeriod = if let Some(key) = ats.states[period.i].key() {
                let rem = derived_remaining
                    .get_mut(&key)
                    .expect("derived key counted");
                *rem -= 1;
                let keep_cached = *rem > 0;
                if let Some(cached) = if keep_cached {
                    by_key.get(&key).cloned()
                } else {
                    by_key.remove(&key)
                } {
                    cached
                } else {
                    let (times, values) = wave_for_figures(ats, period.i, within, full_projection)?;
                    let width = values.len().checked_div(regions).unwrap_or(0);
                    let one = Period {
                        w: matrix(&values, regions, width),
                        times: &times,
                    };
                    let evaluated = eval_one(one, bounds);
                    if keep_cached {
                        by_key.insert(key, Rc::clone(&evaluated));
                    }
                    evaluated
                }
            } else {
                let (times, values) = held_waves[p].as_ref().expect("held wave read");
                let width = values.len().checked_div(regions).unwrap_or(0);
                let cid = held_class[p];
                if cid != usize::MAX {
                    held_remaining[cid] -= 1;
                    let keep_cached = held_remaining[cid] > 0;
                    if let Some(cached) = if keep_cached {
                        held_cache.get(&cid).cloned()
                    } else {
                        held_cache.remove(&cid)
                    } {
                        cached
                    } else {
                        let one = Period {
                            w: matrix(values, regions, width),
                            times,
                        };
                        let evaluated = eval_one(one, bounds);
                        if keep_cached {
                            held_cache.insert(cid, Rc::clone(&evaluated));
                        }
                        evaluated
                    }
                } else {
                    let one = Period {
                        w: matrix(values, regions, width),
                        times,
                    };
                    eval_one(one, bounds)
                }
            };
            if grouped {
                buffered.push(entry);
            } else {
                record_pruned_period(&entry.0, r0, r1, n_sec, period_first, run.net, worst, None)?;
            }
        }
    }

    if grouped {
        let mut ever_uncertain = vec![false; tile_rows];
        let mut any_uncertain = false;
        for entry in &buffered {
            for &idx in &entry.1 {
                ever_uncertain[idx] = true;
                any_uncertain = true;
            }
        }
        let skip = any_uncertain.then_some(ever_uncertain.as_slice());
        for (p, entry) in buffered.iter().enumerate() {
            let period_first = first_by + (p * FIGURES) as i64;
            record_pruned_period(&entry.0, r0, r1, n_sec, period_first, run.net, worst, skip)?;
        }
        if any_uncertain {
            // Release the outer grouped response buffer before ungrouped
            // fallback (`prepared`, `by_key`, `held_cache`, and `peak_certs`
            // are already dropped) and read certified periods directly from
            // `buffered` without allocating a second copy.
            response.clear();
            response.shrink_to_fit();
            let uncertain_local = collect_true_indices(&ever_uncertain);
            drop(ever_uncertain);
            let live_bytes = buffered_pruned_live_bytes(&buffered)
                .saturating_add(
                    uncertain_local
                        .capacity()
                        .saturating_mul(std::mem::size_of::<usize>()),
                )
                .saturating_add(tile_rows.saturating_mul(std::mem::size_of::<bool>()));
            let fallback_budget = RESPONSE_BUDGET_BYTES.saturating_sub(live_bytes);
            refine_uncertain_rows_pruned(
                run,
                solved,
                ats,
                r0,
                tile_rows,
                first_by,
                &uncertain_local,
                &buffered,
                all_within,
                fallback_budget,
                ungrouped_dedup,
                layer_map,
                bounds,
                worst,
            )?;
        }
    }
    Ok(())
}

/// Integrates one grouped response tile with per-period peak-direction
/// certification and, if any `(row, period)` pair is uncertified, releases
/// `response` before tiling ungrouped fallback recomputation strictly inside
/// `RESPONSE_BUDGET_BYTES`.
#[allow(clippy::too_many_arguments)]
fn eval_grouped_tile(
    run: &ExitRun<'_>,
    solved: &Solved,
    ats: &Ats<'_>,
    r0: usize,
    r1: usize,
    within: &[i64],
    all_within: &[i64],
    full_projection: Option<(&[i64], &[usize])>,
    response: &mut Vec<f64>,
    needed: usize,
    ungrouped_dedup: &mut Option<Deduplicated>,
) -> Result<Vec<Vec<f64>>, Refused> {
    let tile_rows = r1 - r0;
    let (mut found, uncertain_local, uncertain_by_period) = {
        let peak_certs = tile_peak_certs(run, r0, r1, all_within.len());
        let mut uncertain_by_period: Vec<Vec<usize>> =
            (0..run.comp.active.len()).map(|_| Vec::new()).collect();
        let found = figures_over(
            &response[..needed],
            &run.comp.active,
            within,
            ats,
            full_projection,
            Some((&peak_certs, &mut uncertain_by_period)),
        )?;
        let mut ever_uncertain = vec![false; tile_rows];
        for rows in &uncertain_by_period {
            for &idx in rows {
                ever_uncertain[idx] = true;
            }
        }
        let uncertain_local = collect_true_indices(&ever_uncertain);
        (found, uncertain_local, uncertain_by_period)
    };
    if !uncertain_local.is_empty() {
        // Release the outer grouped response buffer before allocating the
        // fallback buffer so both are never live simultaneously, and deduct
        // live `found` + index bytes from the response cap.
        response.clear();
        response.shrink_to_fit();
        let live_bytes = found
            .iter()
            .map(Vec::capacity)
            .sum::<usize>()
            .saturating_mul(std::mem::size_of::<f64>())
            .saturating_add(
                uncertain_local
                    .capacity()
                    .saturating_mul(std::mem::size_of::<usize>()),
            )
            .saturating_add(
                uncertain_by_period
                    .iter()
                    .map(Vec::capacity)
                    .sum::<usize>()
                    .saturating_mul(std::mem::size_of::<usize>()),
            );
        let fallback_budget = RESPONSE_BUDGET_BYTES.saturating_sub(live_bytes);
        refine_uncertain_rows(
            run,
            solved,
            ats,
            r0,
            &uncertain_local,
            &uncertain_by_period,
            all_within,
            fallback_budget,
            ungrouped_dedup,
            &mut found,
        )?;
    }
    Ok(found)
}

fn measure_exit_switching(
    run: &ExitRun<'_>,
    solved: &Solved,
    ats: &Ats<'_>,
    basis: Option<&SwitchingBasis>,
    pruning: Option<(&NetLayerMap, &mut PruneBounds)>,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let regions_count = basis.map_or(run.comp.here.len(), |b| b.rep_regions.len());
    let col_entries = |c: usize| -> &[(usize, f64)] {
        match basis {
            Some(b) => b.basis_shares[c].as_slice(),
            None => run.feeds.region_shares[run.comp.here[c]].as_slice(),
        }
    };
    let dedup = solved.deduplicate_sparse(&run.feeds.nodes, regions_count, col_entries);
    let all_within: Vec<i64> = run
        .comp
        .here
        .iter()
        .map(|&k| run.feeds.regions[k])
        .collect();
    let within: &[i64] = basis.map_or(&all_within, |b| &b.rep_regions);
    let full_projection = basis.map(|b| (all_within.as_slice(), b.rep_indices.as_slice()));
    let n_sec = run.network.sections.len();
    let total_rows = n_sec + run.network.cuts.len();
    if total_rows == 0 {
        solved.solve_chunks_sparse(
            &dedup,
            &run.feeds.nodes,
            col_entries,
            run.options.solve_chunk,
            |_, _| Ok::<(), Refused>(()),
        )?;
        let _ = figures_over(&[], &run.comp.active, within, ats, full_projection, None)?;
        for period in &run.comp.active {
            worst
                .by
                .extend((0..FIGURES).map(|f| (period.i, run.named, run.exit_name.to_string(), f)));
        }
        return Ok(());
    }
    solved.validate_rhs_sparse(&dedup, &run.feeds.nodes, col_entries)?;
    let extra_bytes = switching_tile_extra_bytes(regions_count, basis.is_some());
    let tile_height = response_tile_rows_with_budget(
        total_rows,
        regions_count,
        run.comp.active.len(),
        extra_bytes,
        RESPONSE_BUDGET_BYTES,
        run.options.response_tile,
    );
    let resp_elems = tile_height
        .checked_mul(regions_count)
        .ok_or_else(|| Raised::Memory("response tile buffer size overflow".to_string()))?;
    let mut response = Vec::new();
    let first_by = worst.by.len() as i64;
    for period in &run.comp.active {
        worst
            .by
            .extend((0..FIGURES).map(|f| (period.i, run.named, run.exit_name.to_string(), f)));
    }
    let mut ungrouped_dedup: Option<Deduplicated> = None;
    let mut pruning = pruning;
    let mut r0 = 0usize;
    while r0 < total_rows {
        let r1 = (r0 + tile_height).min(total_rows);
        let tile_rows = r1 - r0;
        let needed = tile_rows * regions_count;
        if response.capacity() < needed {
            let reserve = resp_elems.max(needed);
            response
                .try_reserve_exact(reserve - response.len())
                .map_err(|_| {
                    Raised::Memory(format!(
                        "Unable to allocate {} bytes for response tile ({tile_height} x {regions_count})",
                        reserve.saturating_mul(std::mem::size_of::<f64>())
                    ))
                })?;
        }
        response.resize(needed, 0.0);
        fill_response_rows(
            run,
            solved,
            &dedup,
            col_entries,
            tile_rows,
            |out_row| r0 + out_row,
            regions_count,
            &mut response[..needed],
        )?;
        if let Some((layer_map, ref mut bounds)) = pruning {
            eval_and_record_tile_pruned(
                run,
                solved,
                ats,
                r0,
                r1,
                first_by,
                within,
                &all_within,
                full_projection,
                &mut response,
                needed,
                basis.is_some(),
                &mut ungrouped_dedup,
                layer_map,
                bounds,
                worst,
            )?;
        } else {
            let found = if basis.is_some() {
                eval_grouped_tile(
                    run,
                    solved,
                    ats,
                    r0,
                    r1,
                    within,
                    &all_within,
                    full_projection,
                    &mut response,
                    needed,
                    &mut ungrouped_dedup,
                )?
            } else {
                figures_over(
                    &response[..needed],
                    &run.comp.active,
                    within,
                    ats,
                    None,
                    None,
                )?
            };
            record_tile_figures(found, r0, r1, n_sec, first_by, run.net, worst)?;
        }
        r0 = r1;
    }
    Ok(())
}

/// Maximum number of single-node exits combined in one superposition sub-run
/// so the unit-shift table width (`<= MAX_SUPERPOSITION_EXITS - 1`) stays
/// bounded and never collapses response tile height on huge pin arrays.
const MAX_SUPERPOSITION_EXITS: usize = 512;

/// Memory reserved out of `RESPONSE_BUDGET_BYTES` for buffered surviving
/// superposition records and uncertified row indices (both switching and DC
/// paths reserve this headroom so `Vec` capacity doubling stays strictly within
/// budget).
const SUPER_RECORDS_BUDGET_BYTES: usize = 32 * 1024 * 1024;
/// Power-of-two record cap (`262_144 × 48 B = 12 MiB` exact max `Vec` capacity,
/// never doubling past `12 MiB`).
const SUPER_MAX_RECORDS: usize = 1 << 18;
const SUPER_MAX_UNCERTAIN: usize = (1024 * 1024) / std::mem::size_of::<(u32, u32)>();
const SUPER_MAX_DC_UNCERTAIN: usize = (1024 * 1024) / std::mem::size_of::<usize>();

/// Conductance scale, conditioning, and RHS-potential bounds for single-node
/// exit superposition so grounding ANY single node in the connected component
/// cannot round an LU Schur-complement pivot to zero or overflow/underflow
/// potentials on any exit's solve.
const SUPER_MIN_CONDUCTANCE: f64 = 1e-100;
const SUPER_MAX_CONDUCTANCE: f64 = 1e100;
const SUPER_MAX_DIAG_RATIO: f64 = 1e8;
const SUPER_MAX_PIVOT_RATIO: f64 = 1e12;
const SUPER_MAX_POTENTIAL_BOUND: f64 = 1e150;

#[cfg(test)]
thread_local! {
    /// `(completed_tiles, fallback_tiles)` observed inside
    /// `measure_single_node_exit_run` so parity tests can verify superposition
    /// actually completed without silently falling back to direct per-exit solves.
    static SUPER_TILE_STATS: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// Pre-checked inputs enabling single-node exit superposition on a contiguous
/// run of `>= 2` single-node exits.
struct SuperEligibility {
    i_tot_dc: Vec<f64>,
    dc_l1: Vec<f64>,
    col_total_shares: Vec<f64>,
    col_share_l1: Vec<f64>,
}

/// Checks whether a contiguous run of single-node exits (`exits_slice.len() >= 2`,
/// each with `nodes.len() == 1`) is eligible for single-node superposition
/// without altering solver/RHS validation errors.
#[allow(clippy::too_many_arguments)]
fn can_superpose_exit_run(
    network: &Network,
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    conductances: &[f64],
    into: &[Vec<f64>],
    basis: Option<&SwitchingBasis>,
    enable_pruning: bool,
    component_len: usize,
    exits_slice: &[Exit],
) -> Option<SuperEligibility> {
    let total_rows = network.sections.len() + network.cuts.len();
    if !enable_pruning || exits_slice.len() < 2 || component_len < 2 || total_rows == 0 {
        return None;
    }
    if comp.active.len() > u32::MAX as usize {
        return None;
    }
    // Every edge conductance on this component must be strictly positive, well
    // scaled, and well conditioned so grounding ANY single node `g_e` in the
    // connected component cannot round a Schur-complement pivot to zero or
    // overflow/underflow in IEEE 754 `f64` (preserving exact solver error
    // equivalence with per-exit `Solved::of(g_e)`).
    let mut node_diag = Vec::new();
    if node_diag.try_reserve_exact(network.nodes).is_err() {
        return None;
    }
    node_diag.resize(network.nodes, 0.0f64);
    let mut g_min = f64::INFINITY;
    let mut has_edge = false;
    for ((&a, &b), &g) in network.a.iter().zip(&network.b).zip(conductances) {
        let Ok(a_idx) = usize::try_from(a) else {
            return None;
        };
        let Ok(b_idx) = usize::try_from(b) else {
            return None;
        };
        if a_idx >= network.nodes || b_idx >= network.nodes {
            return None;
        }
        if !comp.member[a_idx] {
            continue;
        }
        if !g.is_finite() || !(SUPER_MIN_CONDUCTANCE..=SUPER_MAX_CONDUCTANCE).contains(&g) {
            return None;
        }
        if a_idx == b_idx {
            continue;
        }
        has_edge = true;
        g_min = g_min.min(g);
        node_diag[a_idx] += g;
        node_diag[b_idx] += g;
    }
    if !has_edge {
        return None;
    }
    let max_diag = node_diag.iter().copied().fold(0.0f64, f64::max);
    drop(node_diag);
    // By Kron reduction (star-mesh elimination) on a connected positive-
    // conductance Laplacian grounded at any single node, every LU pivot is at
    // least the effective conductance to ground `>= g_min / (component_len - 1)`
    // while every subtracted diagonal starts at `<= max_diag`. Bounding both
    // `max_diag / g_min <= 1e8` and `(max_diag / g_min) * (component_len - 1)
    // <= 1e12` (more than 4,500× below `1 / f64::EPSILON`) ensures no single-
    // node grounding can suffer absorption-induced singularity.
    if !max_diag.is_finite() || max_diag > SUPER_MAX_CONDUCTANCE {
        return None;
    }
    let diag_ratio = max_diag / g_min;
    let pivot_ratio = diag_ratio * ((component_len - 1) as f64);
    if !diag_ratio.is_finite()
        || diag_ratio > SUPER_MAX_DIAG_RATIO
        || !pivot_ratio.is_finite()
        || pivot_ratio > SUPER_MAX_PIVOT_RATIO
    {
        return None;
    }
    // Upper bound on effective resistance between any two nodes in the
    // connected component: `R_eff(u, g_e) <= (component_len - 1) / g_min`, so
    // `max_u |v_u| <= max_r_eff * ||b||_1` for every single-node grounding.
    // Requiring `max_r_eff * ||b||_1 <= SUPER_MAX_POTENTIAL_BOUND` (1e150)
    // guarantees no exit's direct solve can overflow `f64::MAX` while `L_0`
    // stays finite.
    let max_r_eff = ((component_len - 1) as f64) / g_min;
    if !max_r_eff.is_finite() || max_r_eff > SUPER_MAX_POTENTIAL_BOUND {
        return None;
    }
    // Every DC entry and component sum on `comp.ons` must be finite and within
    // the potential overflow guard so a non-finite value or huge injection
    // sitting on `g_0` cannot skip a later exit's RHS/solve error.
    let mut i_tot_dc = Vec::with_capacity(comp.dc_here.len());
    let mut dc_l1 = Vec::with_capacity(comp.dc_here.len());
    for &j in &comp.dc_here {
        let mut tot = 0.0f64;
        let mut l1 = 0.0f64;
        for &n in &comp.ons {
            let v = into[n][j];
            if !v.is_finite() {
                return None;
            }
            tot += v;
            l1 += v.abs();
        }
        let dc_pot_ub = l1 * max_r_eff;
        if !tot.is_finite()
            || !l1.is_finite()
            || l1 > SUPER_MAX_CONDUCTANCE
            || !dc_pot_ub.is_finite()
            || dc_pot_ub > SUPER_MAX_POTENTIAL_BOUND
        {
            return None;
        }
        i_tot_dc.push(tot);
        dc_l1.push(l1);
    }
    // Every switching share and column total on `comp.here` / `basis` must be
    // finite and within the potential overflow guard so no exit's RHS or solve
    // error can differ from `g_0`.
    let mut ungrouped_l1 = Vec::with_capacity(comp.here.len());
    for &k in &comp.here {
        let mut col_l1 = 0.0f64;
        for &(n, s) in &feeds.region_shares[k] {
            if comp.member[feeds.nodes[n] as usize] {
                if !s.is_finite() {
                    return None;
                }
                col_l1 += s.abs();
            }
        }
        let sh = *comp.share.get(&k)?;
        let sw_pot_ub = col_l1 * max_r_eff;
        if !sh.is_finite()
            || !col_l1.is_finite()
            || col_l1 > SUPER_MAX_CONDUCTANCE
            || !sw_pot_ub.is_finite()
            || sw_pot_ub > SUPER_MAX_POTENTIAL_BOUND
        {
            return None;
        }
        ungrouped_l1.push(col_l1);
    }
    let (col_total_shares, col_share_l1) = if let Some(b) = basis {
        let mut totals = Vec::with_capacity(b.basis_shares.len());
        let mut l1s = Vec::with_capacity(b.basis_shares.len());
        for col in &b.basis_shares {
            let mut sum_s = 0.0f64;
            let mut col_l1 = 0.0f64;
            for &(_, s) in col {
                if !s.is_finite() {
                    return None;
                }
                sum_s += s;
                col_l1 += s.abs();
            }
            let sw_pot_ub = col_l1 * max_r_eff;
            if !sum_s.is_finite()
                || !col_l1.is_finite()
                || col_l1 > SUPER_MAX_CONDUCTANCE
                || !sw_pot_ub.is_finite()
                || sw_pot_ub > SUPER_MAX_POTENTIAL_BOUND
            {
                return None;
            }
            totals.push(sum_s);
            l1s.push(col_l1);
        }
        (totals, l1s)
    } else {
        (
            comp.here
                .iter()
                .map(|&k| comp.share[&k])
                .collect::<Vec<f64>>(),
            ungrouped_l1,
        )
    };
    Some(SuperEligibility {
        i_tot_dc,
        dc_l1,
        col_total_shares,
        col_share_l1,
    })
}

/// Computes the row tile height for single-node exit superposition strictly
/// inside `RESPONSE_BUDGET_BYTES`, reserving `SUPER_RECORDS_BUDGET_BYTES` for
/// buffered surviving records and uncertified row indices whenever switching or
/// DC solving is active.
pub(crate) fn super_tile_height(
    total_rows: usize,
    num_targets: usize,
    regions_count: usize,
    dc_kept: usize,
    has_switching: bool,
    max_tile: Option<usize>,
) -> usize {
    if total_rows == 0 {
        return 0;
    }
    if let Some(cap) = max_tile {
        return ((cap / 4) * 4).max(4).min(total_rows);
    }
    let u_per_row = num_targets
        .saturating_mul(std::mem::size_of::<f64>())
        .saturating_add(std::mem::size_of::<(f64, f64)>());
    let sw_per_row = if has_switching {
        regions_count
            .saturating_mul(std::mem::size_of::<f64>())
            .saturating_add(PreparedResponse::extra_bytes_per_row(regions_count))
            .saturating_add(288)
    } else {
        0
    };
    let dc_per_row = dc_kept
        .saturating_mul(std::mem::size_of::<f64>())
        .saturating_add(if dc_kept > 0 { 64 } else { 0 });
    let bytes_per_row = u_per_row.saturating_add(sw_per_row.max(dc_per_row)).max(1);
    let tile_budget = if has_switching || dc_kept > 0 {
        RESPONSE_BUDGET_BYTES.saturating_sub(SUPER_RECORDS_BUDGET_BYTES)
    } else {
        RESPONSE_BUDGET_BYTES
    };
    let budget_rows = tile_budget / bytes_per_row;
    if total_rows <= budget_rows {
        total_rows
    } else {
        ((budget_rows / 4) * 4).max(4).min(total_rows)
    }
}

/// Solves `L_0 v^(d) = e_{target_nodes[d]}` in bounded chunks and fills the
/// unit-scaled current shifts `u_table[local_r * D + d] = -unit_r * readout_r(v^(d))`
/// and per-row `[u_min, u_max]` envelope (including exit 0's `0.0`). Returns
/// `Ok(Some(r_eff_max))` where `r_eff_max = max_d |v^(d)[target_nodes[d]]|` is
/// the maximum effective resistance between `g_0` and any target exit, or
/// `Ok(None)` if any computed shift or effective resistance is non-finite.
#[allow(clippy::too_many_arguments)]
fn fill_unit_shifts(
    network: &Network,
    net: &Net,
    solved_0: &Solved,
    target_nodes: &[usize],
    r0: usize,
    r1: usize,
    solve_chunk: Option<usize>,
    u_table: &mut Vec<f64>,
    u_bounds: &mut Vec<(f64, f64)>,
) -> Result<Option<f64>, Refused> {
    let tile_rows = r1 - r0;
    let num_targets = target_nodes.len();
    let n_sec = network.sections.len();
    u_bounds.clear();
    if u_bounds.capacity() < tile_rows {
        u_bounds
            .try_reserve_exact(tile_rows)
            .map_err(|_| Raised::Memory("Unable to allocate exit shift bounds".to_string()))?;
    }
    u_bounds.resize(tile_rows, (0.0, 0.0));
    u_table.clear();
    if num_targets == 0 {
        return Ok(Some(0.0));
    }
    let total = tile_rows
        .checked_mul(num_targets)
        .ok_or_else(|| Raised::Memory("exit shift table size overflow".to_string()))?;
    if u_table.capacity() < total {
        u_table
            .try_reserve_exact(total)
            .map_err(|_| Raised::Memory("Unable to allocate exit shift table".to_string()))?;
    }
    u_table.resize(total, 0.0);
    let mut all_finite = true;
    let mut r_eff_max = 0.0f64;
    let res = solved_0.solve_unit_nodes(target_nodes, solve_chunk, |d_range, pot_chunk| {
        let count = d_range.len();
        for local_d in 0..count {
            let r_eff = solved_0
                .potential_in_chunk(pot_chunk, target_nodes[d_range.start + local_d], local_d)
                .abs();
            if !r_eff.is_finite() {
                all_finite = false;
                return Ok::<(), solve::Error>(());
            }
            r_eff_max = r_eff_max.max(r_eff);
        }
        for (local_r, u_bound) in u_bounds.iter_mut().enumerate().take(tile_rows) {
            let r = r0 + local_r;
            let row_base = local_r * num_targets;
            let (mut u_lo, mut u_hi) = *u_bound;
            if r < n_sec {
                let unit = net.units.per_section[r];
                for local_d in 0..count {
                    let raw_u = -(solved_0.read_section(pot_chunk, r, local_d) * unit);
                    if !raw_u.is_finite() {
                        all_finite = false;
                        return Ok::<(), solve::Error>(());
                    }
                    // Canonicalize `-0.0` to `+0.0` so `total_cmp` sorting
                    // never places a later zero-shift exit before exit 0.
                    let u = if raw_u == 0.0 { 0.0 } else { raw_u };
                    u_table[row_base + d_range.start + local_d] = u;
                    if u < u_lo {
                        u_lo = u;
                    }
                    if u > u_hi {
                        u_hi = u;
                    }
                }
            } else {
                let c = r - n_sec;
                let unit = net.units.per_cut[c];
                for local_d in 0..count {
                    let raw_u = -(solved_0.read_cut(pot_chunk, c, local_d) * unit);
                    if !raw_u.is_finite() {
                        all_finite = false;
                        return Ok::<(), solve::Error>(());
                    }
                    let u = if raw_u == 0.0 { 0.0 } else { raw_u };
                    u_table[row_base + d_range.start + local_d] = u;
                    if u < u_lo {
                        u_lo = u;
                    }
                    if u > u_hi {
                        u_hi = u;
                    }
                }
            }
            *u_bound = (u_lo, u_hi);
        }
        Ok(())
    });
    match res {
        Ok(()) => Ok(all_finite.then_some(r_eff_max)),
        Err(solve::Error::NotFinite(_)) => Ok(None),
        Err(other) => Err(other.into()),
    }
}

/// Computes per-row potential-subtraction rounding factors
/// `16 * f64::EPSILON * g_sum[r]` (in row current units per Volt) for tile
/// `r0..r1`, where `g_sum[r]` is the unit-scaled sum of edge conductances
/// crossing row `r` on this component. Multiplied by an upper bound on the
/// maximum absolute node potential
/// `max_{u, e} |V^{(e)}[u]| <= 2 * ||V^(0)||_inf + r_eff_max * ||b||_1`, this
/// directly bounds direct-solve `g_r * (V_a - V_b)` floating-point
/// potential-subtraction rounding across every node and exit.
fn compute_tile_row_g_eps(
    network: &Network,
    net: &Net,
    comp: &ComponentFeeds<'_>,
    conductances: &[f64],
    r0: usize,
    r1: usize,
) -> Vec<f64> {
    let tile_rows = r1 - r0;
    let n_sec = network.sections.len();
    let n_cuts = network.cuts.len();
    let mut factors = vec![0.0f64; tile_rows];
    let sec_start = r0.min(n_sec);
    let sec_end = r1.min(n_sec);
    if sec_start < sec_end {
        for (&row, &col) in network.rows.iter().zip(&network.columns) {
            let s = row as usize;
            if s >= sec_start && s < sec_end {
                let edge = n_cuts + col as usize;
                let a = network.a[edge] as usize;
                if comp.member[a] {
                    factors[s - r0] += conductances[edge];
                }
            }
        }
        for s in sec_start..sec_end {
            factors[s - r0] *= net.units.per_section[s];
        }
    }
    let cut_start = r0.saturating_sub(n_sec);
    let cut_end = r1.saturating_sub(n_sec);
    for c in cut_start..cut_end {
        let a = network.a[c] as usize;
        if comp.member[a] {
            factors[n_sec + c - r0] = conductances[c] * net.units.per_cut[c];
        }
    }
    let scale = 16.0 * f64::EPSILON;
    for slot in &mut factors {
        *slot *= scale;
    }
    factors
}

/// Computes the sub-tile row height for direct DC fallback strictly inside
/// `RESPONSE_BUDGET_BYTES`, reserving recording scratch (`row_vals`, `cur_buf`,
/// `lim_buf`, and `Names::add_row` size scratch = `4 * n_cols * 8` bytes)
/// before sizing `dc_vals`.
pub(crate) fn direct_dc_fallback_sub_height(
    tile_rows: usize,
    kept_len: usize,
    n_cols: usize,
) -> usize {
    let per_row = kept_len.saturating_mul(std::mem::size_of::<f64>()).max(1);
    let scratch_bytes = n_cols.saturating_mul(4 * std::mem::size_of::<f64>());
    let dc_budget = RESPONSE_BUDGET_BYTES.saturating_sub(scratch_bytes);
    (dc_budget / per_row).clamp(1, tile_rows)
}

/// Records DC figures for rows `r0..r1` of one exit directly from `solved_e`
/// into `worst` using pre-allocated `first_by` covering all `comp.dc_here`
/// columns.
#[allow(clippy::too_many_arguments)]
fn record_tile_dc_direct(
    run: &ExitRun<'_>,
    solved_e: &Solved,
    into: &[Vec<f64>],
    r0: usize,
    r1: usize,
    first_by: i64,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let n_cols = run.comp.dc_here.len();
    if n_cols == 0 {
        return Ok(());
    }
    let dedup =
        solved_e.deduplicate_selected_columns(&run.feeds.nodes, &run.comp.ons, n_cols, |n, c| {
            into[n][run.comp.dc_here[c]]
        });
    if dedup.kept.is_empty() {
        return Ok(());
    }
    let tile_rows = r1 - r0;
    let n_sec = run.network.sections.len();
    let kept_len = dedup.kept.len();
    let sub_height = direct_dc_fallback_sub_height(tile_rows, kept_len, n_cols);
    let mut dc_vals = Vec::new();
    let mut row_vals = Vec::new();
    row_vals
        .try_reserve_exact(n_cols)
        .map_err(|_| Raised::Memory("Unable to allocate DC row scratch".to_string()))?;
    row_vals.resize(n_cols, 0.0);
    let mut cur_buf = Vec::new();
    cur_buf
        .try_reserve_exact(n_cols)
        .map_err(|_| Raised::Memory("Unable to allocate DC current scratch".to_string()))?;
    let mut lim_buf = Vec::new();
    lim_buf
        .try_reserve_exact(n_cols)
        .map_err(|_| Raised::Memory("Unable to allocate DC limit scratch".to_string()))?;
    let mut s0 = r0;
    while s0 < r1 {
        let s1 = (s0 + sub_height).min(r1);
        let s_rows = s1 - s0;
        let needed = s_rows
            .checked_mul(kept_len)
            .ok_or_else(|| Raised::Memory("DC tile buffer size overflow".to_string()))?;
        dc_vals.clear();
        if dc_vals.capacity() < needed {
            dc_vals
                .try_reserve_exact(needed)
                .map_err(|_| Raised::Memory("Unable to allocate DC tile buffer".to_string()))?;
        }
        dc_vals.resize(needed, 0.0);
        solved_e.solve_chunks_columns(
            &dedup,
            |n, c| into[n][run.comp.dc_here[c]],
            0,
            run.options.solve_chunk,
            |k_range, pot_chunk| -> Result<(), Refused> {
                let count = k_range.len();
                for local_r in 0..s_rows {
                    let r = s0 + local_r;
                    let base = local_r * kept_len + k_range.start;
                    if r < n_sec {
                        let unit = run.net.units.per_section[r];
                        for local in 0..count {
                            dc_vals[base + local] =
                                (solved_e.read_section(pot_chunk, r, local) * unit).abs();
                        }
                    } else {
                        let c = r - n_sec;
                        let unit = run.net.units.per_cut[c];
                        for local in 0..count {
                            dc_vals[base + local] =
                                (solved_e.read_cut(pot_chunk, c, local) * unit).abs();
                        }
                    }
                }
                Ok(())
            },
        )?;
        for local_r in 0..s_rows {
            let r = s0 + local_r;
            let row_off = local_r * kept_len;
            for (c, slot) in row_vals.iter_mut().enumerate() {
                *slot = dc_vals[row_off + dedup.inverse[c]];
            }
            if r < n_sec {
                worst.section.record_row_uniform_limit(
                    r,
                    &row_vals,
                    run.net.dc_section_limits[r],
                    first_by,
                    &mut cur_buf,
                    &mut lim_buf,
                )?;
            } else {
                let c = r - n_sec;
                worst.cut.record_row_uniform_limit(
                    c,
                    &row_vals,
                    run.net.dc_cut_limits[c],
                    first_by,
                    &mut cur_buf,
                    &mut lim_buf,
                )?;
            }
        }
        s0 = s1;
    }
    Ok(())
}

/// Direct per-exit fallback for tile `r0..r1` when single-node superposition
/// hits an ill-formed/non-finite period, non-finite shift, or record budget
/// cap, reusing pre-reserved `exit_dc_first` and `exit_sw_first` indices so
/// chronological order and `Worst` state stay exact.
#[allow(clippy::too_many_arguments)]
fn measure_tile_direct_fallback(
    network: &Network,
    component: &[usize],
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    net: &Net,
    named: &'static str,
    conductances: &[f64],
    ats: &Ats<'_>,
    into: &[Vec<f64>],
    options: SolveOptions,
    basis: Option<&SwitchingBasis>,
    exits_slice: &[Exit],
    exit_target: &[Option<usize>],
    solved_0: &Solved,
    exit_dc_first: &[i64],
    exit_sw_first: &[i64],
    all_within: &[i64],
    within: &[i64],
    full_projection: Option<(&[i64], &[usize])>,
    r0: usize,
    r1: usize,
    layer_map: &NetLayerMap,
    bounds: &mut PruneBounds,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let n_sec = network.sections.len();
    let regions_count = basis.map_or(comp.here.len(), |b| b.rep_regions.len());
    let col_entries = |c: usize| -> &[(usize, f64)] {
        match basis {
            Some(b) => b.basis_shares[c].as_slice(),
            None => feeds.region_shares[comp.here[c]].as_slice(),
        }
    };
    let tile_rows = r1 - r0;
    let extra_bytes = switching_tile_extra_bytes(regions_count, basis.is_some());
    let sub_height = if comp.active.is_empty() {
        tile_rows
    } else {
        response_tile_rows_with_budget(
            tile_rows,
            regions_count,
            comp.active.len(),
            extra_bytes,
            RESPONSE_BUDGET_BYTES,
            options.response_tile,
        )
    };
    for (e, exit) in exits_slice.iter().enumerate() {
        let owned_solved = if exit_target[e].is_none() {
            None
        } else {
            let grounded = [exit.nodes[0] as usize];
            Some(Solved::of(
                network,
                component,
                &comp.member,
                &grounded,
                conductances,
            )?)
        };
        let solved_e = owned_solved.as_ref().unwrap_or(solved_0);
        let run = ExitRun {
            network,
            feeds,
            comp,
            net,
            named,
            exit_name: &exit.name,
            options,
        };
        if !comp.dc_here.is_empty() {
            record_tile_dc_direct(&run, solved_e, into, r0, r1, exit_dc_first[e], worst)?;
            sync_bounds_from_worst(n_sec, layer_map, worst, bounds);
        }
        if !comp.active.is_empty() {
            let dedup = solved_e.deduplicate_sparse(&feeds.nodes, regions_count, col_entries);
            solved_e.validate_rhs_sparse(&dedup, &feeds.nodes, col_entries)?;
            let mut ungrouped_dedup: Option<Deduplicated> = None;
            let mut response = Vec::new();
            let mut s0 = r0;
            while s0 < r1 {
                let s1 = (s0 + sub_height).min(r1);
                let s_rows = s1 - s0;
                let needed = s_rows.checked_mul(regions_count).ok_or_else(|| {
                    Raised::Memory("response tile buffer size overflow".to_string())
                })?;
                if response.capacity() < needed {
                    response
                        .try_reserve_exact(needed - response.len())
                        .map_err(|_| {
                            Raised::Memory("Unable to allocate fallback response tile".to_string())
                        })?;
                }
                response.resize(needed, 0.0);
                fill_response_rows(
                    &run,
                    solved_e,
                    &dedup,
                    col_entries,
                    s_rows,
                    |out_row| s0 + out_row,
                    regions_count,
                    &mut response[..needed],
                )?;
                eval_and_record_tile_pruned(
                    &run,
                    solved_e,
                    ats,
                    s0,
                    s1,
                    exit_sw_first[e],
                    within,
                    all_within,
                    full_projection,
                    &mut response,
                    needed,
                    basis.is_some(),
                    &mut ungrouped_dedup,
                    layer_map,
                    bounds,
                    worst,
                )?;
                s0 = s1;
            }
        }
    }
    Ok(())
}

/// Refines uncertified switching `(period, local_row)` entries for one exit `e`
/// using its direct ungrouped `Solved::of(g_e)` strictly within
/// `fallback_budget`, appending exact `SuperRecord`s to `sw_records`. Returns
/// `Ok(false)` if `sw_records` would exceed `SUPER_MAX_RECORDS`.
#[allow(clippy::too_many_arguments)]
fn refine_superposed_uncertain_exit(
    network: &Network,
    component: &[usize],
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    net: &Net,
    named: &'static str,
    conductances: &[f64],
    ats: &Ats<'_>,
    options: SolveOptions,
    exit: &Exit,
    exit_idx: u16,
    solved_0: &Solved,
    reuse_solved_0: bool,
    all_within: &[i64],
    r0: usize,
    r1: usize,
    unc_entries: &[(u32, u32)],
    fallback_budget: usize,
    layer_map: &NetLayerMap,
    bounds: &mut PruneBounds,
    sw_records: &mut Vec<SuperRecord>,
    pending_uncertain_rows: &HashSet<u32>,
) -> Result<bool, Refused> {
    if unc_entries.is_empty() {
        return Ok(true);
    }
    let n_sec = network.sections.len();
    // Deduplicate rows (`local_r`) into an exact-reserved `u32` buffer (`<= 0.5 MiB`
    // at `SUPER_MAX_UNCERTAIN`). `unc_entries` is already grouped in ascending
    // period order from Phase 1, so we walk contiguous period runs directly
    // without allocating a `BTreeMap`.
    let mut unc_rows: Vec<u32> = Vec::new();
    unc_rows.try_reserve_exact(unc_entries.len()).map_err(|_| {
        Raised::Memory("Unable to allocate superposition refinement row index".to_string())
    })?;
    unc_rows.extend(unc_entries.iter().map(|&(_, r)| r));
    unc_rows.sort_unstable();
    unc_rows.dedup();
    let owned_solved = if reuse_solved_0 {
        None
    } else {
        let grounded = [exit.nodes[0] as usize];
        Some(Solved::of(
            network,
            component,
            &comp.member,
            &grounded,
            conductances,
        )?)
    };
    let solved_e = owned_solved.as_ref().unwrap_or(solved_0);
    let run = ExitRun {
        network,
        feeds,
        comp,
        net,
        named,
        exit_name: &exit.name,
        options,
    };
    let all_regions = all_within.len();
    let ungrouped_entries = |c: usize| feeds.region_shares[comp.here[c]].as_slice();
    let ungrouped_dedup = solved_e.deduplicate_sparse(&feeds.nodes, all_regions, ungrouped_entries);
    solved_e.validate_rhs_sparse(&ungrouped_dedup, &feeds.nodes, ungrouped_entries)?;
    let extra_bytes = switching_tile_extra_bytes(all_regions, false);
    let min_sub_rows = unc_rows.len().min(4);
    let min_sub_bytes = min_sub_rows
        .saturating_mul(response_bytes_per_row(all_regions, 1).saturating_add(extra_bytes));
    if options.response_tile.is_none() && min_sub_bytes > fallback_budget {
        return Ok(false);
    }
    let sub_height = response_tile_rows_with_budget(
        unc_rows.len(),
        all_regions,
        1,
        extra_bytes,
        fallback_budget,
        options.response_tile,
    );
    let mut sub_resp = Vec::new();
    let mut p_rows: Vec<u32> = Vec::new();
    p_rows
        .try_reserve_exact(sub_height.min(unc_rows.len()))
        .map_err(|_| {
            Raised::Memory("Unable to allocate superposition refinement period buffer".to_string())
        })?;
    let mut s0 = 0usize;
    while s0 < unc_rows.len() {
        let s1 = (s0 + sub_height).min(unc_rows.len());
        let sub_slice = &unc_rows[s0..s1];
        let sub_rows = sub_slice.len();
        let needed = sub_rows
            .checked_mul(all_regions)
            .ok_or_else(|| Raised::Memory("superposition fallback buffer overflow".to_string()))?;
        sub_resp.clear();
        if sub_resp.capacity() < needed {
            sub_resp.try_reserve_exact(needed).map_err(|_| {
                Raised::Memory("Unable to allocate superposition fallback tile".to_string())
            })?;
        }
        sub_resp.resize(needed, 0.0);
        fill_response_rows(
            &run,
            solved_e,
            &ungrouped_dedup,
            ungrouped_entries,
            sub_rows,
            |out_row| r0 + sub_slice[out_row] as usize,
            all_regions,
            &mut sub_resp[..needed],
        )?;
        let prepared = PreparedResponse::new(matrix(&sub_resp[..needed], sub_rows, all_regions));
        let first_row = sub_slice[0];
        let last_row = sub_slice[sub_rows - 1];
        let mut e_pos = 0usize;
        while e_pos < unc_entries.len() {
            let p = unc_entries[e_pos].0;
            let mut e_end = e_pos + 1;
            while e_end < unc_entries.len() && unc_entries[e_end].0 == p {
                e_end += 1;
            }
            p_rows.clear();
            for &(_, local_r) in &unc_entries[e_pos..e_end] {
                if local_r >= first_row && local_r <= last_row {
                    p_rows.push(local_r);
                }
            }
            e_pos = e_end;
            if p_rows.is_empty() {
                continue;
            }
            p_rows.sort_unstable();
            p_rows.dedup();
            let (times, values) =
                wave_for_figures(ats, comp.active[p as usize].i, all_within, None)?;
            let width = values.len().checked_div(all_regions).unwrap_or(0);
            let one = Period {
                w: matrix(&values, all_regions, width),
                times: &times,
            };
            let figs_flat = prepared.over_period(one);
            for &local_r_u32 in &p_rows {
                let Ok(sub_idx) = sub_slice.binary_search(&local_r_u32) else {
                    continue;
                };
                let off = sub_idx * FIGURES;
                let figs: [f64; FIGURES] = figs_flat[off..off + FIGURES]
                    .try_into()
                    .expect("FIGURES slice");
                let global_r = r0 + local_r_u32 as usize;
                let lid = layer_map.row_layer[global_r] as usize;
                let (kind, lims) = if global_r < n_sec {
                    (
                        0usize,
                        &net.section_limits[global_r * FIGURES..(global_r + 1) * FIGURES],
                    )
                } else {
                    let c = global_r - n_sec;
                    (1usize, &net.cut_limits[c * FIGURES..(c + 1) * FIGURES])
                };
                bounds.update_row(global_r, lid, kind, figs, figs, lims);
                if sw_records.len() >= SUPER_MAX_RECORDS {
                    let row_limits = tile_limits(net, r0, r1, n_sec);
                    let n_sec_in_tile = r1.min(n_sec).saturating_sub(r0.min(n_sec));
                    let prune_spec = PruneTileSpec {
                        global_row_start: r0,
                        n_sec_in_tile,
                        row_layer: &layer_map.row_layer[r0..r1],
                        row_limits: &row_limits,
                        row_scales: None,
                    };
                    compact_super_records(
                        sw_records,
                        &prune_spec,
                        bounds,
                        Some(pending_uncertain_rows),
                    );
                    if sw_records.len() >= (SUPER_MAX_RECORDS * 3) / 4 {
                        return Ok(false);
                    }
                }
                sw_records.push(SuperRecord {
                    row: local_r_u32,
                    period: p,
                    exit: exit_idx,
                    figs,
                });
            }
        }
        s0 = s1;
    }
    Ok(true)
}

/// Evaluates a contiguous run of `>= 2` single-node exits (`exits_slice`, up to
/// `MAX_SUPERPOSITION_EXITS`) by factoring `L_0` once, solving unit shifts
/// `L_0 v^(d) = e_{g_d}` in bounded chunks, sharing a single Arrow waveform
/// pass and `O(nnz)` base bound across all exits, pruning interior exits by
/// convexity, refining any uncertified `(exit, row, period)` via direct
/// ungrouped `Solved::of(g_e)`, and replaying into `worst` in exact
/// chronological exit order.
#[allow(clippy::too_many_arguments)]
fn measure_single_node_exit_run(
    network: &Network,
    component: &[usize],
    feeds: &Feeds,
    comp: &ComponentFeeds<'_>,
    net: &Net,
    named: &'static str,
    conductances: &[f64],
    ats: &Ats<'_>,
    into: &[Vec<f64>],
    options: SolveOptions,
    basis: Option<&SwitchingBasis>,
    exits_slice: &[Exit],
    elig: &SuperEligibility,
    layer_map: &NetLayerMap,
    bounds: &mut PruneBounds,
    worst: &mut Worst,
) -> Result<(), Refused> {
    let num_exits = exits_slice.len();
    let n_sec = network.sections.len();
    let total_rows = n_sec + network.cuts.len();
    let g_0 = exits_slice[0].nodes[0] as usize;
    let solved_0 = Solved::of(network, component, &comp.member, &[g_0], conductances)?;

    // Deduplicate distinct single-node exit targets `g_e != g_0`.
    let mut target_nodes: Vec<usize> = Vec::new();
    let mut target_of_node: HashMap<usize, usize> = HashMap::new();
    let mut exit_target: Vec<Option<usize>> = Vec::with_capacity(num_exits);
    for exit in exits_slice {
        let g = exit.nodes[0] as usize;
        if g == g_0 {
            exit_target.push(None);
        } else {
            let d = *target_of_node.entry(g).or_insert_with(|| {
                let idx = target_nodes.len();
                target_nodes.push(g);
                idx
            });
            exit_target.push(Some(d));
        }
    }
    let num_targets = target_nodes.len();

    let regions_count = basis.map_or(comp.here.len(), |b| b.rep_regions.len());
    let col_entries = |c: usize| -> &[(usize, f64)] {
        match basis {
            Some(b) => b.basis_shares[c].as_slice(),
            None => feeds.region_shares[comp.here[c]].as_slice(),
        }
    };
    let all_within: Vec<i64> = comp.here.iter().map(|&k| feeds.regions[k]).collect();
    let within: &[i64] = basis.map_or(&all_within, |b| &b.rep_regions);
    let full_projection = basis.map(|b| (all_within.as_slice(), b.rep_indices.as_slice()));

    // Validate exit-0 RHS and switching period lengths before mutating `worst`.
    let dc_dedup_0 = if !comp.dc_here.is_empty() {
        let dedup = solved_0.deduplicate_selected_columns(
            &feeds.nodes,
            &comp.ons,
            comp.dc_here.len(),
            |n, c| into[n][comp.dc_here[c]],
        );
        solved_0.validate_rhs_columns(&dedup, |n, c| into[n][comp.dc_here[c]])?;
        // Pre-validate exit-0 DC linear solve before any switching waveform
        // reads so DC solver errors (e.g. non-finite overflow) precede
        // switching wave errors exactly as in per-exit execution.
        if !comp.active.is_empty() {
            solved_0.solve_chunks_columns(
                &dedup,
                |n, c| into[n][comp.dc_here[c]],
                0,
                options.solve_chunk,
                |_, _| Ok::<(), Refused>(()),
            )?;
        }
        Some(dedup)
    } else {
        None
    };
    let sw_dedup_0 = if !comp.active.is_empty() {
        let dedup = solved_0.deduplicate_sparse(&feeds.nodes, regions_count, col_entries);
        solved_0.validate_rhs_sparse(&dedup, &feeds.nodes, col_entries)?;
        if comp.active.iter().any(|found| found.points == 0) {
            return Err(Raised::Index(
                "index -1 is out of bounds for axis 0 with size 0".to_string(),
            )
            .into());
        }
        Some(dedup)
    } else {
        None
    };

    // Pre-register `worst.by` entries for all `E` exits in exact chronological
    // order (`exit 0 DC`, `exit 0 SW`, `exit 1 DC`, `exit 1 SW`, ...) so every
    // row tile replays into identical chronological `by` slots.
    let mut exit_dc_first = Vec::with_capacity(num_exits);
    let mut exit_sw_first = Vec::with_capacity(num_exits);
    for exit in exits_slice {
        exit_dc_first.push(worst.by.len() as i64);
        if !comp.dc_here.is_empty() {
            worst.by.extend(
                comp.dc_here
                    .iter()
                    .map(|&j| (ats.dc[j], named, exit.name.clone(), 0)),
            );
        }
        exit_sw_first.push(worst.by.len() as i64);
        if !comp.active.is_empty() {
            for period in &comp.active {
                worst
                    .by
                    .extend((0..FIGURES).map(|f| (period.i, named, exit.name.clone(), f)));
            }
        }
    }

    // Pre-read and deduplicate held switching waves once (exact error
    // precedence: held wave errors precede derived reads).
    type HeldWaveSlot<'s> = Option<(std::borrow::Cow<'s, [f64]>, Vec<f64>)>;
    let mut held_waves: Vec<HeldWaveSlot<'_>> = Vec::new();
    let mut held_first_period: Vec<usize> = Vec::new();
    if !comp.active.is_empty() {
        held_waves = (0..comp.active.len()).map(|_| None).collect();
        held_first_period = vec![usize::MAX; comp.active.len()];
        let mut held_by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        for (p, period) in comp.active.iter().enumerate() {
            if ats.states[period.i].key().is_none() {
                let wave = wave_for_figures(ats, period.i, within, full_projection)?;
                let mut hasher = DefaultHasher::new();
                wave.0.len().hash(&mut hasher);
                for &v in &wave.1 {
                    v.to_bits().hash(&mut hasher);
                }
                for &t in wave.0.iter() {
                    t.to_bits().hash(&mut hasher);
                }
                let bucket = held_by_hash.entry(hasher.finish()).or_default();
                let matched = bucket.iter().copied().find(|&prev_p| {
                    let (pt, pv) = held_waves[prev_p].as_ref().expect("prev held wave");
                    pt.len() == wave.0.len()
                        && pv.len() == wave.1.len()
                        && pv
                            .iter()
                            .zip(&wave.1)
                            .all(|(a, b)| a.to_bits() == b.to_bits())
                        && pt
                            .iter()
                            .zip(wave.0.iter())
                            .all(|(a, b)| a.to_bits() == b.to_bits())
                });
                if let Some(prev_p) = matched {
                    held_first_period[p] = prev_p;
                } else {
                    held_first_period[p] = p;
                    held_waves[p] = Some(wave);
                    bucket.push(p);
                }
            }
        }
    }

    let dc_kept = dc_dedup_0.as_ref().map_or(0, |d| d.kept.len());
    let tile_height = super_tile_height(
        total_rows,
        num_targets,
        regions_count,
        dc_kept,
        !comp.active.is_empty(),
        options.response_tile,
    );

    let run_0 = ExitRun {
        network,
        feeds,
        comp,
        net,
        named,
        exit_name: &exits_slice[0].name,
        options,
    };
    let mut u_table = Vec::new();
    let mut u_bounds = Vec::new();

    let mut r0 = 0usize;
    while r0 < total_rows {
        let r1 = (r0 + tile_height).min(total_rows);
        let tile_rows = r1 - r0;

        let r_eff_max = fill_unit_shifts(
            network,
            net,
            &solved_0,
            &target_nodes,
            r0,
            r1,
            options.solve_chunk,
            &mut u_table,
            &mut u_bounds,
        )?;
        let Some(r_eff_max) = r_eff_max else {
            #[cfg(test)]
            SUPER_TILE_STATS.with(|s| {
                let (ok, fb) = s.get();
                s.set((ok, fb + 1));
            });
            u_table.clear();
            u_table.shrink_to_fit();
            u_bounds.clear();
            u_bounds.shrink_to_fit();
            measure_tile_direct_fallback(
                network,
                component,
                feeds,
                comp,
                net,
                named,
                conductances,
                ats,
                into,
                options,
                basis,
                exits_slice,
                &exit_target,
                &solved_0,
                &exit_dc_first,
                &exit_sw_first,
                &all_within,
                within,
                full_projection,
                r0,
                r1,
                layer_map,
                bounds,
                worst,
            )?;
            r0 = r1;
            continue;
        };
        let row_g_eps = compute_tile_row_g_eps(network, net, comp, conductances, r0, r1);

        // Phase 1: Switching pass across all unique periods and all `E` exits.
        let mut sw_records: Vec<SuperRecord> = Vec::new();
        let mut tile_fallback = false;
        if let Some(dedup_0) = sw_dedup_0.as_ref() {
            let mut unc_by_exit: Vec<Vec<(u32, u32)>> =
                (0..num_exits).map(|_| Vec::new()).collect();
            let mut pending_uncertain_rows: HashSet<u32> = HashSet::new();
            let mut total_unc_count = 0usize;
            {
                let needed = tile_rows.checked_mul(regions_count).ok_or_else(|| {
                    Raised::Memory("response tile buffer size overflow".to_string())
                })?;
                let mut response_0 = Vec::new();
                response_0.try_reserve_exact(needed).map_err(|_| {
                    Raised::Memory("Unable to allocate superposed response tile".to_string())
                })?;
                response_0.resize(needed, 0.0);
                let mut col_v_max_0 = vec![0.0f64; regions_count];
                fill_response_rows_with_v_max(
                    &run_0,
                    &solved_0,
                    dedup_0,
                    col_entries,
                    tile_rows,
                    |out_row| r0 + out_row,
                    regions_count,
                    &mut response_0,
                    Some(&mut col_v_max_0),
                )?;
                let col_v_bound: Vec<f64> = col_v_max_0
                    .iter()
                    .zip(&elig.col_share_l1)
                    .map(|(&v0, &l1)| 2.0 * v0 + r_eff_max * l1)
                    .collect();
                drop(col_v_max_0);
                let prepared_0 =
                    PreparedResponse::new(matrix(&response_0, tile_rows, regions_count));
                let row_limits = tile_limits(net, r0, r1, n_sec);
                let row_units: Vec<f64> = (r0..r1)
                    .map(|global_row| {
                        if global_row < n_sec {
                            net.units.per_section[global_row]
                        } else {
                            net.units.per_cut[global_row - n_sec]
                        }
                    })
                    .collect();
                let col_group_sizes: std::borrow::Cow<'_, [usize]> = match basis {
                    Some(b) => std::borrow::Cow::Borrowed(&b.group_sizes),
                    None => std::borrow::Cow::Owned(vec![1usize; regions_count]),
                };
                let bi_limits: Vec<f64> = (0..tile_rows)
                    .map(|local_r| row_limits[local_r * FIGURES + 1])
                    .collect();
                let n_sec_in_tile = r1.min(n_sec).saturating_sub(r0.min(n_sec));
                let prune_spec = PruneTileSpec {
                    global_row_start: r0,
                    n_sec_in_tile,
                    row_layer: &layer_map.row_layer[r0..r1],
                    row_limits: &row_limits,
                    row_scales: None,
                };
                let super_spec = SuperPeriodSpec {
                    prune: &prune_spec,
                    col_total_shares: &elig.col_total_shares,
                    col_v_bound: &col_v_bound,
                    col_group_sizes: &col_group_sizes,
                    u_table: &u_table,
                    num_targets,
                    u_bounds: &u_bounds,
                    exit_target: &exit_target,
                    row_units: &row_units,
                    row_g_eps: &row_g_eps,
                    bi_limits: &bi_limits,
                    grouped: basis.is_some(),
                };
                let mut derived_seen: HashSet<usize> = HashSet::new();
                let mut period_unc_buf: Vec<Vec<u32>> =
                    (0..num_exits).map(|_| Vec::new()).collect();
                for (p, period) in comp.active.iter().enumerate() {
                    let status = if let Some(key) = ats.states[period.i].key() {
                        if !derived_seen.insert(key) {
                            continue;
                        }
                        let (times, values) =
                            wave_for_figures(ats, period.i, within, full_projection)?;
                        let width = values.len().checked_div(regions_count).unwrap_or(0);
                        let one = Period {
                            w: matrix(&values, regions_count, width),
                            times: &times,
                        };
                        for v in &mut period_unc_buf {
                            v.clear();
                        }
                        let mut sink = SuperPeriodSink {
                            period: p as u32,
                            records: &mut sw_records,
                            max_records: SUPER_MAX_RECORDS,
                            uncertain_exits: &mut period_unc_buf,
                            pending_uncertain_rows: &mut pending_uncertain_rows,
                            uncertain_count: total_unc_count,
                            max_uncertain: SUPER_MAX_UNCERTAIN,
                        };
                        let st =
                            prepared_0.eval_superposed_period(one, &super_spec, bounds, &mut sink);
                        total_unc_count = sink.uncertain_count;
                        st
                    } else {
                        if held_first_period[p] != p {
                            continue;
                        }
                        let (times, values) = held_waves[p].as_ref().expect("held wave");
                        let width = values.len().checked_div(regions_count).unwrap_or(0);
                        let one = Period {
                            w: matrix(values, regions_count, width),
                            times,
                        };
                        for v in &mut period_unc_buf {
                            v.clear();
                        }
                        let mut sink = SuperPeriodSink {
                            period: p as u32,
                            records: &mut sw_records,
                            max_records: SUPER_MAX_RECORDS,
                            uncertain_exits: &mut period_unc_buf,
                            pending_uncertain_rows: &mut pending_uncertain_rows,
                            uncertain_count: total_unc_count,
                            max_uncertain: SUPER_MAX_UNCERTAIN,
                        };
                        let st =
                            prepared_0.eval_superposed_period(one, &super_spec, bounds, &mut sink);
                        total_unc_count = sink.uncertain_count;
                        st
                    };
                    if status != SuperPeriodStatus::Ok {
                        tile_fallback = true;
                        break;
                    }
                    for (e, rows) in period_unc_buf.iter().enumerate() {
                        if !rows.is_empty() {
                            let dst = &mut unc_by_exit[e];
                            dst.reserve(rows.len());
                            for &local_r in rows {
                                dst.push((p as u32, local_r));
                            }
                        }
                    }
                }
            }

            // Phase 1b: Direct ungrouped refinement for any uncertified
            // `(exit, period, local_row)` pairs (`response_0` and `prepared_0`
            // are already dropped). Reserve the full `SUPER_RECORDS_BUDGET_BYTES`
            // headroom (covering record growth to `SUPER_MAX_RECORDS`,
            // `unc_by_exit`, `pending_uncertain_rows`, and compaction scratch)
            // plus `row_limits` before sizing the refinement sub-tile.
            if !tile_fallback && total_unc_count > 0 {
                let records_and_unc_reserve = SUPER_RECORDS_BUDGET_BYTES
                    .max(
                        sw_records
                            .capacity()
                            .saturating_mul(std::mem::size_of::<SuperRecord>())
                            .saturating_add(
                                unc_by_exit
                                    .capacity()
                                    .saturating_mul(std::mem::size_of::<Vec<(u32, u32)>>()),
                            )
                            .saturating_add(
                                unc_by_exit
                                    .iter()
                                    .map(Vec::capacity)
                                    .sum::<usize>()
                                    .saturating_mul(std::mem::size_of::<(u32, u32)>()),
                            )
                            .saturating_add(
                                pending_uncertain_rows
                                    .capacity()
                                    .saturating_mul(2 * (std::mem::size_of::<u32>() + 1)),
                            ),
                    )
                    .saturating_add(
                        tile_rows
                            .saturating_mul(FIGURES)
                            .saturating_mul(std::mem::size_of::<f64>()),
                    );
                for (e, unc_entries) in unc_by_exit.iter().enumerate() {
                    if unc_entries.is_empty() {
                        continue;
                    }
                    let live_bytes = u_table
                        .capacity()
                        .saturating_mul(std::mem::size_of::<f64>())
                        .saturating_add(u_bounds.capacity().saturating_mul(std::mem::size_of::<(
                            f64,
                            f64,
                        )>(
                        )))
                        .saturating_add(
                            row_g_eps
                                .capacity()
                                .saturating_mul(std::mem::size_of::<f64>()),
                        )
                        .saturating_add(records_and_unc_reserve);
                    let fallback_budget = RESPONSE_BUDGET_BYTES.saturating_sub(live_bytes);
                    let ok = refine_superposed_uncertain_exit(
                        network,
                        component,
                        feeds,
                        comp,
                        net,
                        named,
                        conductances,
                        ats,
                        options,
                        &exits_slice[e],
                        e as u16,
                        &solved_0,
                        exit_target[e].is_none(),
                        &all_within,
                        r0,
                        r1,
                        unc_entries,
                        fallback_budget,
                        layer_map,
                        bounds,
                        &mut sw_records,
                        &pending_uncertain_rows,
                    )?;
                    if !ok {
                        tile_fallback = true;
                        break;
                    }
                }
            }
        }

        // Phase 2: DC evaluation (`dc_0` allocated only after `response_0` and
        // `prepared_0` are dropped) + exact chronological replay into `worst`.
        let mut dc_0: Vec<f64> = Vec::new();
        let mut dc_surviving_rows: Vec<usize> = Vec::new();
        let mut dc_overrides: HashMap<(u16, usize), Vec<f64>> = HashMap::new();
        if !tile_fallback && let Some(dc_dedup) = dc_dedup_0.as_ref() {
            let needed = tile_rows
                .checked_mul(dc_kept)
                .ok_or_else(|| Raised::Memory("DC response buffer size overflow".to_string()))?;
            dc_0.try_reserve_exact(needed)
                .map_err(|_| Raised::Memory("Unable to allocate DC base buffer".to_string()))?;
            dc_0.resize(needed, 0.0);
            let mut dc_v_max_kept = vec![0.0f64; dc_kept];
            let n_unk = solved_0.size();
            solved_0.solve_chunks_columns(
                dc_dedup,
                |n, c| into[n][comp.dc_here[c]],
                0,
                options.solve_chunk,
                |k_range, pot_chunk| -> Result<(), Refused> {
                    let count = k_range.len();
                    for local in 0..count {
                        let col_slice = &pot_chunk[local * n_unk..(local + 1) * n_unk];
                        let mut m = 0.0f64;
                        for &v in col_slice {
                            let a = v.abs();
                            if !a.is_finite() {
                                m = f64::INFINITY;
                                break;
                            }
                            if a > m {
                                m = a;
                            }
                        }
                        dc_v_max_kept[k_range.start + local] = m;
                    }
                    for local_r in 0..tile_rows {
                        let r = r0 + local_r;
                        let base = local_r * dc_kept + k_range.start;
                        if r < n_sec {
                            let unit = net.units.per_section[r];
                            for local in 0..count {
                                dc_0[base + local] =
                                    solved_0.read_section(pot_chunk, r, local) * unit;
                            }
                        } else {
                            let c = r - n_sec;
                            let unit = net.units.per_cut[c];
                            for local in 0..count {
                                dc_0[base + local] = solved_0.read_cut(pot_chunk, c, local) * unit;
                            }
                        }
                    }
                    Ok(())
                },
            )?;
            if dc_0.iter().any(|v| !v.is_finite()) {
                tile_fallback = true;
            } else {
                let n_dc = comp.dc_here.len();
                let dc_v_bound: Vec<f64> = (0..n_dc)
                    .map(|c| 2.0 * dc_v_max_kept[dc_dedup.inverse[c]] + r_eff_max * elig.dc_l1[c])
                    .collect();
                drop(dc_v_max_kept);
                // Tighten `bounds` from extreme exits `(u_lo, u_hi)` across all
                // rows first, then prune dominated DC rows and collect any
                // uncertified superposed `(exit, local_r)` DC pairs.
                for (local_r, &(u_lo, u_hi)) in u_bounds.iter().enumerate().take(tile_rows) {
                    let r = r0 + local_r;
                    let u_abs_max = (-u_lo).max(u_hi);
                    let (unit, dc_lim, kind) = if r < n_sec {
                        (net.units.per_section[r], net.dc_section_limits[r], 0usize)
                    } else {
                        let c = r - n_sec;
                        (net.units.per_cut[c], net.dc_cut_limits[c], 1usize)
                    };
                    let row_off = local_r * dc_kept;
                    let mut max_raw = 0.0f64;
                    let mut max_lb = 0.0f64;
                    for c in 0..n_dc {
                        let b = dc_0[row_off + dc_dedup.inverse[c]];
                        let v0 = b.abs();
                        let v_lo = (b + u_lo * elig.i_tot_dc[c]).abs();
                        let v_hi = (b + u_hi * elig.i_tot_dc[c]).abs();
                        let s_ub = (unit * elig.dc_l1[c]).max(v0) + u_abs_max * elig.dc_l1[c];
                        let g_err =
                            SUPER_PRUNE_SCALE_MARGIN * s_ub + row_g_eps[local_r] * dc_v_bound[c];
                        let lb_c = v0.max((v_lo.max(v_hi) - g_err).max(0.0));
                        max_raw = max_raw.max(v0.max(v_lo.max(v_hi)));
                        max_lb = max_lb.max(lb_c);
                    }
                    let lid = layer_map.row_layer[r] as usize;
                    bounds.update_row(
                        r,
                        lid,
                        kind,
                        [max_raw, 0.0, 0.0, 0.0],
                        [max_lb, 0.0, 0.0, 0.0],
                        &[dc_lim, f64::NAN, f64::NAN, f64::NAN],
                    );
                }
                let keep_ratio = 1.0 - 1e-4;
                let mut dc_unc_by_exit: Vec<Vec<usize>> =
                    (0..num_exits).map(|_| Vec::new()).collect();
                let mut dc_unc_count = 0usize;
                'dc_rows: for (local_r, &(u_lo, u_hi)) in
                    u_bounds.iter().enumerate().take(tile_rows)
                {
                    let r = r0 + local_r;
                    let u_abs_max = (-u_lo).max(u_hi);
                    let (unit, dc_lim, kind) = if r < n_sec {
                        (net.units.per_section[r], net.dc_section_limits[r], 0usize)
                    } else {
                        let c = r - n_sec;
                        (net.units.per_cut[c], net.dc_cut_limits[c], 1usize)
                    };
                    let row_off = local_r * dc_kept;
                    let mut dc_ub = 0.0f64;
                    for c in 0..n_dc {
                        let b = dc_0[row_off + dc_dedup.inverse[c]];
                        let v_ext = (b + u_lo * elig.i_tot_dc[c])
                            .abs()
                            .max((b + u_hi * elig.i_tot_dc[c]).abs());
                        let s_ub = (unit * elig.dc_l1[c]).max(b.abs()) + u_abs_max * elig.dc_l1[c];
                        let ub_c = v_ext
                            + SUPER_PRUNE_SCALE_MARGIN * s_ub
                            + row_g_eps[local_r] * dc_v_bound[c];
                        if !ub_c.is_finite() {
                            dc_ub = f64::INFINITY;
                            break;
                        }
                        dc_ub = dc_ub.max(ub_c);
                    }
                    let lid = layer_map.row_layer[r] as usize;
                    let m_val = bounds.store_max_val[kind];
                    let l_key = bounds.layer_best_key[lid];
                    let l_val = bounds.layer_best_val[lid];
                    let row_floor = bounds.row_best_key.get(r).copied().unwrap_or(0.0);
                    let dc_dominated = dc_ub.is_finite()
                        && row_floor.is_finite()
                        && m_val.is_finite()
                        && m_val > 0.0
                        && l_key.is_finite()
                        && l_key > 0.0
                        && l_val > 10.0 * worst::NOISE * m_val
                        && (dc_lim.is_nan()
                            || dc_lim < 0.0
                            || (dc_lim.is_finite() && dc_ub < keep_ratio * m_val && {
                                let ub_k = if dc_lim > 0.0 { dc_ub / dc_lim } else { dc_ub };
                                ub_k.is_finite()
                                    && (dc_lim == 0.0 || ub_k < keep_ratio * row_floor.max(1.0))
                                    && ub_k < keep_ratio * l_key
                            }));
                    let can_prune = dc_dominated && r >= bounds.layer_earliest_active[lid];
                    if can_prune {
                        bounds.layer_pruned[lid] = true;
                        continue;
                    }
                    dc_surviving_rows.push(local_r);
                    // Certify superposed DC exits for this surviving row,
                    // capping uncertainty storage during collection so peak
                    // memory stays strictly inside `RESPONSE_BUDGET_BYTES`.
                    let dc_noise_floor = worst::NOISE * m_val;
                    for (e, target) in exit_target.iter().enumerate() {
                        let Some(d) = *target else {
                            continue;
                        };
                        let u = u_table[local_r * num_targets + d];
                        let mut unc = false;
                        for c in 0..n_dc {
                            let b = dc_0[row_off + dc_dedup.inverse[c]];
                            let val = (b + u * elig.i_tot_dc[c]).abs();
                            let dc_scale =
                                (unit * elig.dc_l1[c]).max(b.abs()) + u.abs() * elig.dc_l1[c];
                            let dc_pot_err = row_g_eps[local_r] * dc_v_bound[c];
                            if !val.is_finite() || !dc_scale.is_finite() || !dc_pot_err.is_finite()
                            {
                                unc = true;
                                break;
                            }
                            if dc_lim.is_finite() && dc_lim > 0.0 {
                                let key = val / dc_lim;
                                let err_k = 1e-5f64.max(
                                    (SUPER_PRUNE_SCALE_MARGIN * dc_scale + dc_pot_err) / dc_lim,
                                );
                                if !key.is_finite()
                                    || !err_k.is_finite()
                                    || (key - 1.0).abs() <= err_k
                                {
                                    unc = true;
                                    break;
                                }
                            }
                            let below_noise = dc_noise_floor.is_finite()
                                && dc_noise_floor > 0.0
                                && val + dc_pot_err < 0.1 * dc_noise_floor;
                            let eff_pot_err = if dc_dominated || below_noise {
                                0.0
                            } else {
                                dc_pot_err
                            };
                            let cancel_err = 1e-10 * dc_scale + eff_pot_err;
                            if !cancel_err.is_finite()
                                || (val > 0.0 && cancel_err > 1e-6 * val)
                                || (val == 0.0
                                    && dc_lim.is_finite()
                                    && dc_lim > 0.0
                                    && cancel_err > 1e-6 * dc_lim)
                            {
                                unc = true;
                                break;
                            }
                        }
                        if unc {
                            if dc_unc_count >= SUPER_MAX_DC_UNCERTAIN {
                                tile_fallback = true;
                                break 'dc_rows;
                            }
                            dc_unc_by_exit[e].push(local_r);
                            dc_unc_count += 1;
                        }
                    }
                }
                drop(dc_v_bound);
                // Directly solve any uncertified surviving DC `(exit, local_r)` pairs,
                // strictly bounded by the remaining bytes under `RESPONSE_BUDGET_BYTES`.
                if !tile_fallback {
                    let phase2_live_bytes = u_table
                        .capacity()
                        .saturating_mul(std::mem::size_of::<f64>())
                        .saturating_add(u_bounds.capacity().saturating_mul(std::mem::size_of::<(
                            f64,
                            f64,
                        )>(
                        )))
                        .saturating_add(
                            row_g_eps
                                .capacity()
                                .saturating_mul(std::mem::size_of::<f64>()),
                        )
                        .saturating_add(dc_0.capacity().saturating_mul(std::mem::size_of::<f64>()))
                        .saturating_add(
                            sw_records
                                .capacity()
                                .saturating_mul(std::mem::size_of::<SuperRecord>()),
                        )
                        .saturating_add(
                            dc_surviving_rows
                                .capacity()
                                .saturating_mul(std::mem::size_of::<usize>()),
                        )
                        .saturating_add(
                            dc_unc_by_exit
                                .capacity()
                                .saturating_mul(std::mem::size_of::<Vec<usize>>()),
                        )
                        .saturating_add(
                            dc_unc_by_exit
                                .iter()
                                .map(Vec::capacity)
                                .sum::<usize>()
                                .saturating_mul(std::mem::size_of::<usize>()),
                        );
                    let dc_override_budget =
                        RESPONSE_BUDGET_BYTES.saturating_sub(phase2_live_bytes);
                    let mut total_override_bytes = 0usize;
                    for (e, rows) in dc_unc_by_exit.iter().enumerate() {
                        if rows.is_empty() {
                            continue;
                        }
                        let added_bytes = rows.len().saturating_mul(
                            n_dc.saturating_mul(std::mem::size_of::<f64>())
                                .saturating_add(128),
                        );
                        total_override_bytes = total_override_bytes.saturating_add(added_bytes);
                        if total_override_bytes.saturating_mul(2) > dc_override_budget {
                            tile_fallback = true;
                            break;
                        }
                        let grounded = [exits_slice[e].nodes[0] as usize];
                        let solved_e =
                            Solved::of(network, component, &comp.member, &grounded, conductances)?;
                        let dedup_e = solved_e.deduplicate_selected_columns(
                            &feeds.nodes,
                            &comp.ons,
                            n_dc,
                            |n, c| into[n][comp.dc_here[c]],
                        );
                        let mut kept_vals = vec![vec![0.0f64; dedup_e.kept.len()]; rows.len()];
                        solved_e.solve_chunks_columns(
                            &dedup_e,
                            |n, c| into[n][comp.dc_here[c]],
                            0,
                            options.solve_chunk,
                            |k_range, pot_chunk| -> Result<(), Refused> {
                                let count = k_range.len();
                                for (idx, &local_r) in rows.iter().enumerate() {
                                    let r = r0 + local_r;
                                    if r < n_sec {
                                        let unit = net.units.per_section[r];
                                        for local in 0..count {
                                            kept_vals[idx][k_range.start + local] =
                                                (solved_e.read_section(pot_chunk, r, local) * unit)
                                                    .abs();
                                        }
                                    } else {
                                        let c = r - n_sec;
                                        let unit = net.units.per_cut[c];
                                        for local in 0..count {
                                            kept_vals[idx][k_range.start + local] =
                                                (solved_e.read_cut(pot_chunk, c, local) * unit)
                                                    .abs();
                                        }
                                    }
                                }
                                Ok(())
                            },
                        )?;
                        for (idx, &local_r) in rows.iter().enumerate() {
                            let expanded: Vec<f64> = (0..n_dc)
                                .map(|c| kept_vals[idx][dedup_e.inverse[c]])
                                .collect();
                            dc_overrides.insert((e as u16, local_r), expanded);
                        }
                    }
                }
            }
        }

        if tile_fallback {
            #[cfg(test)]
            SUPER_TILE_STATS.with(|s| {
                let (ok, fb) = s.get();
                s.set((ok, fb + 1));
            });
            drop(dc_overrides);
            drop(dc_surviving_rows);
            drop(dc_0);
            drop(sw_records);
            drop(row_g_eps);
            u_table.clear();
            u_table.shrink_to_fit();
            u_bounds.clear();
            u_bounds.shrink_to_fit();
            measure_tile_direct_fallback(
                network,
                component,
                feeds,
                comp,
                net,
                named,
                conductances,
                ats,
                into,
                options,
                basis,
                exits_slice,
                &exit_target,
                &solved_0,
                &exit_dc_first,
                &exit_sw_first,
                &all_within,
                within,
                full_projection,
                r0,
                r1,
                layer_map,
                bounds,
                worst,
            )?;
            r0 = r1;
            continue;
        }

        // Exact chronological replay into `worst`: exit 0 (DC then SW),
        // exit 1 (DC then SW), ..., exit E-1 (DC then SW).
        sw_records.sort_unstable_by_key(|rec| (rec.exit, rec.period, rec.row));
        let mut sw_pos = 0usize;
        let n_dc = comp.dc_here.len();
        let mut dc_vals_buf = vec![0.0f64; n_dc];
        let mut cur_buf = Vec::new();
        let mut lim_buf = Vec::new();
        for e in 0..num_exits {
            if let Some(dc_dedup) = dc_dedup_0.as_ref() {
                let first = exit_dc_first[e];
                for &local_r in &dc_surviving_rows {
                    let r = r0 + local_r;
                    let vals: &[f64] = if let Some(ov) = dc_overrides.get(&(e as u16, local_r)) {
                        ov.as_slice()
                    } else {
                        let row_off = local_r * dc_kept;
                        let u = match exit_target[e] {
                            None => 0.0,
                            Some(d) => u_table[local_r * num_targets + d],
                        };
                        for (c, slot) in dc_vals_buf.iter_mut().enumerate() {
                            let b = dc_0[row_off + dc_dedup.inverse[c]];
                            *slot = (b + u * elig.i_tot_dc[c]).abs();
                        }
                        &dc_vals_buf
                    };
                    if r < n_sec {
                        worst.section.record_row_uniform_limit(
                            r,
                            vals,
                            net.dc_section_limits[r],
                            first,
                            &mut cur_buf,
                            &mut lim_buf,
                        )?;
                    } else {
                        let c = r - n_sec;
                        worst.cut.record_row_uniform_limit(
                            c,
                            vals,
                            net.dc_cut_limits[c],
                            first,
                            &mut cur_buf,
                            &mut lim_buf,
                        )?;
                    }
                }
            }
            let sw_base = exit_sw_first[e];
            while sw_pos < sw_records.len() && sw_records[sw_pos].exit == e as u16 {
                let rec = sw_records[sw_pos];
                sw_pos += 1;
                let global_r = r0 + rec.row as usize;
                let period_first = sw_base + (rec.period as i64) * (FIGURES as i64);
                if global_r < n_sec {
                    let lims: &[f64; FIGURES] = net.section_limits
                        [global_r * FIGURES..(global_r + 1) * FIGURES]
                        .try_into()
                        .expect("section limits slice");
                    worst
                        .section
                        .record_row(global_r, &rec.figs, lims, period_first)?;
                } else {
                    let c = global_r - n_sec;
                    let lims: &[f64; FIGURES] = net.cut_limits[c * FIGURES..(c + 1) * FIGURES]
                        .try_into()
                        .expect("cut limits slice");
                    worst.cut.record_row(c, &rec.figs, lims, period_first)?;
                }
            }
        }
        #[cfg(test)]
        SUPER_TILE_STATS.with(|s| {
            let (ok, fb) = s.get();
            s.set((ok + 1, fb));
        });
        sync_bounds_from_worst(n_sec, layer_map, worst, bounds);
        r0 = r1;
    }
    Ok(())
}

/// Streams a net's connected components one at a time in exact original order
/// (`O(nodes)` peak component memory and exact component-by-component error
/// precedence), solving DC and switching states into `worst`.
#[allow(clippy::too_many_arguments)]
fn run_net_components(
    network: &Network,
    reading: &Reading<'_>,
    ats: &Ats<'_>,
    feeds: &Feeds,
    into: &[Vec<f64>],
    sizes: &[Vec<f64>],
    waves: &[Switching],
    net: &Net,
    problems: &mut Vec<String>,
    options: SolveOptions,
    groups: Option<&RegionGroups>,
    enable_pruning: bool,
    mut worst: Worst,
) -> Result<(Worst, Option<(NetLayerMap, PruneBounds)>), Refused> {
    let mut on_entries: Vec<(usize, f64)> = Vec::new();
    let mut prune_state: Option<(NetLayerMap, PruneBounds)> = None;
    let n_sec = network.sections.len();
    for component in components(network) {
        let comp = component_feeds(
            network,
            &component,
            feeds,
            into,
            ats.dc.len(),
            waves,
            &mut on_entries,
        );
        if comp.dc_here.is_empty() && comp.active.is_empty() {
            continue;
        }
        let leaving = resolve_component_exits(network, feeds, &comp, ats, into, sizes, problems)?;
        let has_single_exit_run = leaving
            .windows(2)
            .any(|pair| pair[0].nodes.len() == 1 && pair[1].nodes.len() == 1);
        if enable_pruning
            && prune_state.is_none()
            && (!comp.active.is_empty() || has_single_exit_run)
        {
            let lm = NetLayerMap::of(network);
            let mut b = PruneBounds::with_rows(lm.num_layers, n_sec + network.cuts.len());
            sync_bounds_from_worst(n_sec, &lm, &worst, &mut b);
            prune_state = Some((lm, b));
        }
        let basis = if !comp.active.is_empty() {
            build_switching_basis(feeds, &comp, groups)
        } else {
            None
        };
        for (resistances, named) in RESISTANCES {
            let conductances = conductances(network, reading.tech, resistances, None)?;
            let mut idx = 0usize;
            while idx < leaving.len() {
                if leaving[idx].nodes.len() == 1 {
                    let mut end = idx + 1;
                    while end < leaving.len()
                        && leaving[end].nodes.len() == 1
                        && end - idx < MAX_SUPERPOSITION_EXITS
                    {
                        end += 1;
                    }
                    if end - idx >= 2
                        && let Some(elig) = can_superpose_exit_run(
                            network,
                            feeds,
                            &comp,
                            &conductances,
                            into,
                            basis.as_ref(),
                            enable_pruning,
                            component.len(),
                            &leaving[idx..end],
                        )
                    {
                        let (lm, b) = prune_state
                            .as_mut()
                            .expect("prune_state initialized for superposed run");
                        measure_single_node_exit_run(
                            network,
                            &component,
                            feeds,
                            &comp,
                            net,
                            named,
                            &conductances,
                            ats,
                            into,
                            options,
                            basis.as_ref(),
                            &leaving[idx..end],
                            &elig,
                            lm,
                            b,
                            &mut worst,
                        )?;
                        idx = end;
                        continue;
                    }
                }
                let exit = &leaving[idx];
                let grounded: Vec<usize> = exit.nodes.iter().map(|&n| n as usize).collect();
                let solved =
                    Solved::of(network, &component, &comp.member, &grounded, &conductances)?;
                let run = ExitRun {
                    network,
                    feeds,
                    comp: &comp,
                    net,
                    named,
                    exit_name: &exit.name,
                    options,
                };
                if !comp.dc_here.is_empty() {
                    measure_exit_dc(&run, &solved, ats.dc, into, &mut worst)?;
                    if let Some((lm, b)) = prune_state.as_mut() {
                        sync_bounds_from_worst(n_sec, lm, &worst, b);
                    }
                }
                if !comp.active.is_empty() {
                    let pruning = prune_state.as_mut().map(|(lm, b)| (&*lm, b));
                    measure_exit_switching(
                        &run,
                        &solved,
                        ats,
                        basis.as_ref(),
                        pruning,
                        &mut worst,
                    )?;
                }
                idx += 1;
            }
        }
    }
    Ok((worst, prune_state))
}

/// One net's measuring, its worst kept: what it carries, and what is kept
/// of its rows; None where it carries less than `FLOOR` or has no edge.
/// Its problems are added to `problems`.
fn measure_net(
    network: &Network,
    reading: &mut Reading<'_>,
    ats: &Ats<'_>,
    problems: &mut Vec<String>,
    options: SolveOptions,
    groups: Option<&RegionGroups>,
) -> Result<Option<(f64, Worst)>, Refused> {
    measure_net_with_pruning(network, reading, ats, problems, options, groups, true)
        .map(|opt| opt.map(|(amp, worst, _)| (amp, worst)))
}

/// As [`measure_net`], also returning whether the end-of-net noise-floor
/// verification fell back to an unpruned re-run (for tests).
fn measure_net_with_pruning(
    network: &Network,
    reading: &mut Reading<'_>,
    ats: &Ats<'_>,
    problems: &mut Vec<String>,
    options: SolveOptions,
    groups: Option<&RegionGroups>,
    enable_pruning: bool,
) -> Result<Option<(f64, Worst, bool)>, Refused> {
    let (states, dc) = (ats.states, ats.dc);
    let feeds = Feeds::of(network);
    let regions = &feeds.regions;
    let amperes_of = |i: usize, r: i64| ats.amperes[i].get(&r).copied();
    let into = product(&feeds, dc, |i, r| rested(amperes_of(i, r)));
    let sizes = product(&feeds, dc, |i, r| rested(states[i].gross(r)));
    // Each activity's period's wave into the net's regions, in turn, read as a
    // single flat current buffer without materializing `gross` or `left_out`,
    // kept of it what it carries and which regions it enters, and dropped;
    // what reading a wave refuses stops it before what it carries is judged.
    let waves = collect_switching_waves(ats, regions, groups)?;
    let (amperes, most) = net_carried_bounds(&into, dc.len(), &waves)?;
    if network.a.is_empty() || most < FLOOR {
        return Ok(None);
    }
    let (net, worst) = prepare_net_measurement(network, reading)?;
    let problems_start = problems.len();
    let (worst, prune_state) = run_net_components(
        network,
        reading,
        ats,
        &feeds,
        &into,
        &sizes,
        &waves,
        &net,
        problems,
        options,
        groups,
        enable_pruning,
        worst,
    )?;
    if let Some((lm, b)) = prune_state.as_ref()
        && !pruned_layers_verified(network, &worst, lm, b)
    {
        problems.truncate(problems_start);
        drop(worst);
        let fresh = Worst {
            section: Store::of(network.sections.len())?,
            cut: Store::of(network.cuts.len())?,
            by: Vec::new(),
        };
        let (unpruned, _) = run_net_components(
            network, reading, ats, &feeds, &into, &sizes, &waves, &net, problems, options, groups,
            false, fresh,
        )?;
        return Ok(Some((amperes, unpruned, true)));
    }
    Ok(Some((amperes, worst, false)))
}

/// The units of a net's rows' figures and their limits, a row each of
/// `FIGURES` (plus pre-extracted DC steady limits).
struct Net {
    units: Units,
    section_limits: Vec<f64>,
    cut_limits: Vec<f64>,
    dc_section_limits: Vec<f64>,
    dc_cut_limits: Vec<f64>,
}

/// Loads per-section and per-cut limits, allocates the fallible `Worst` stores,
/// and then computes `Units::of(network)` so `Store::of`'s fallible reservation
/// reports `Raised::Memory` before `Units`'s allocations run.
fn prepare_net_measurement(
    network: &Network,
    reading: &mut Reading<'_>,
) -> Result<(Net, Worst), Refused> {
    let mut section_limits = Vec::with_capacity(network.sections.len() * FIGURES);
    for s in &network.sections {
        section_limits.extend(reading.limit(&s.layer, "")?);
    }
    let mut cut_limits = Vec::with_capacity(network.cuts.len() * FIGURES);
    for c in &network.cuts {
        cut_limits.extend(reading.limit(&c.layer, &c.below)?);
    }
    let dc_section_limits: Vec<f64> = section_limits.iter().step_by(FIGURES).copied().collect();
    let dc_cut_limits: Vec<f64> = cut_limits.iter().step_by(FIGURES).copied().collect();
    let worst = Worst {
        section: Store::of(network.sections.len())?,
        cut: Store::of(network.cuts.len())?,
        by: Vec::new(),
    };
    let net = Net {
        units: Units::of(network),
        section_limits,
        cut_limits,
        dc_section_limits,
        dc_cut_limits,
    };
    Ok((net, worst))
}

fn wave_for_figures<'s>(
    ats: &Ats<'s>,
    i: usize,
    here: &[i64],
    full_projection: Option<(&[i64], &[usize])>,
) -> Result<(std::borrow::Cow<'s, [f64]>, Vec<f64>), Raised> {
    if let State::Derived(at) = ats.states[i]
        && !at.representative_reads_preserve_errors()
        && let Some((all_regions, rep_indices)) = full_projection
    {
        let (times, full_flat) = wave_currents_only(ats, i, all_regions)?;
        let width = full_flat.len().checked_div(all_regions.len()).unwrap_or(0);
        let mut flat = Vec::with_capacity(rep_indices.len().saturating_mul(width));
        for &idx in rep_indices {
            flat.extend_from_slice(&full_flat[idx * width..(idx + 1) * width]);
        }
        return Ok((times, flat));
    }
    wave_currents_only(ats, i, here)
}

/// The figures over each of `active`'s periods of the rows of `response`,
/// a row each of a column for each of `here`, the regions that `active`'s
/// currents enter (figures.py's `over_periods`, as its wrapper refused a
/// period of no time and gave rows of none nothing): the periods held,
/// together, as `over_periods` integrates exactly equal periods once; and
/// each period derived, its currents into `here` read flat via
/// `wave_currents_only`, integrated and dropped in turn, so that no more than
/// one is held, the figures of one period integrated once for every state that
/// it is (`Derive::key`).
/// Per-period peak-direction certification arguments for [`figures_over`].
type PeriodCertify<'a> = (&'a [Option<PeakCert>], &'a mut [Vec<usize>]);

fn figures_over(
    response: &[f64],
    active: &[&Switching],
    here: &[i64],
    ats: &Ats<'_>,
    full_projection: Option<(&[i64], &[usize])>,
    mut certify: Option<PeriodCertify<'_>>,
) -> Result<Vec<Vec<f64>>, Raised> {
    let regions = here.len();
    if active.iter().any(|found| found.points == 0) {
        return Err(Raised::Index(
            "index -1 is out of bounds for axis 0 with size 0".to_string(),
        ));
    }
    let rows = response.len().checked_div(regions).unwrap_or(0);
    if rows == 0 {
        return Ok(vec![vec![]; active.len()]);
    }
    let response = matrix(response, rows, regions);
    let prepared = PreparedResponse::new(response);
    let mut found: Vec<Option<Vec<f64>>> = vec![None; active.len()];
    let mut unc_buf = if certify.is_some() {
        vec![false; rows]
    } else {
        Vec::new()
    };
    // The periods held, together, as `over_periods` integrates each exactly
    // equal period once, whose currents the check holds anyway.
    let held: Vec<usize> = (0..active.len())
        .filter(|&k| ats.states[active[k].i].key().is_none())
        .collect();
    if !held.is_empty() {
        let waves: Vec<(std::borrow::Cow<'_, [f64]>, Vec<f64>)> = (held.iter())
            .map(|&k| wave_for_figures(ats, active[k].i, here, full_projection))
            .collect::<Result<Vec<_>, Raised>>()?;
        let periods: Vec<Period<'_>> = (waves.iter())
            .map(|(times, values)| Period {
                w: matrix(
                    values,
                    regions,
                    values.len().checked_div(regions).unwrap_or(0),
                ),
                times,
            })
            .collect();
        match certify.as_mut() {
            Some((peak_scales, uncertain_by_period)) => {
                // Deduplicate identical held periods by indexing directly into
                // `found` and `uncertain_by_period` (no second copy of period
                // figures or uncertainty indices) so grouped unpruned retries
                // stay strictly within `RESPONSE_BUDGET_BYTES`.
                let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
                for (pos, (&k, &period)) in held.iter().zip(&periods).enumerate() {
                    let mut hasher = DefaultHasher::new();
                    period.w.columns.hash(&mut hasher);
                    for &v in period.w.values {
                        v.to_bits().hash(&mut hasher);
                    }
                    for &t in period.times {
                        t.to_bits().hash(&mut hasher);
                    }
                    let bucket = by_hash.entry(hasher.finish()).or_default();
                    let matched = bucket.iter().copied().find(|&prev_pos| {
                        let prev = periods[prev_pos];
                        prev.w.columns == period.w.columns
                            && prev.w.values.len() == period.w.values.len()
                            && prev.times.len() == period.times.len()
                            && prev
                                .w
                                .values
                                .iter()
                                .zip(period.w.values)
                                .all(|(a, b)| a.to_bits() == b.to_bits())
                            && prev
                                .times
                                .iter()
                                .zip(period.times)
                                .all(|(a, b)| a.to_bits() == b.to_bits())
                    });
                    if let Some(prev_pos) = matched {
                        let first_k = held[prev_pos];
                        found[k] = found[first_k].clone();
                        uncertain_by_period[k] = uncertain_by_period[first_k].clone();
                    } else {
                        unc_buf.fill(false);
                        let figs = prepared.over_period_checked(period, peak_scales, &mut unc_buf);
                        found[k] = Some(figs);
                        uncertain_by_period[k] = collect_true_indices(&unc_buf);
                        bucket.push(pos);
                    }
                }
            }
            None => {
                let results = prepared.over_periods(&periods);
                for (&k, figures) in held.iter().zip(results) {
                    found[k] = Some(figures);
                }
            }
        }
    }
    // The periods derived, one at a time, each period once of every state
    // that it is (`Derive::key`), reusing `prepared` across all periods and
    // indexing cached results directly in `found` / `uncertain_by_period`
    // without holding a second cache copy.
    let mut by_key: HashMap<usize, usize> = HashMap::new();
    for (k, period) in active.iter().enumerate() {
        let Some(key) = ats.states[period.i].key() else {
            continue;
        };
        if let Some(&first_k) = by_key.get(&key) {
            found[k] = found[first_k].clone();
            if let Some((_, uncertain_by_period)) = certify.as_mut() {
                uncertain_by_period[k] = uncertain_by_period[first_k].clone();
            }
            continue;
        }
        let (times, values) = wave_for_figures(ats, period.i, here, full_projection)?;
        let width = values.len().checked_div(regions).unwrap_or(0);
        let one = Period {
            w: matrix(&values, regions, width),
            times: &times,
        };
        match certify.as_mut() {
            Some((peak_scales, uncertain_by_period)) => {
                unc_buf.fill(false);
                let figs = prepared.over_period_checked(one, peak_scales, &mut unc_buf);
                found[k] = Some(figs);
                uncertain_by_period[k] = collect_true_indices(&unc_buf);
            }
            None => {
                found[k] = Some(prepared.over_period(one));
            }
        }
        by_key.insert(key, k);
    }
    Ok(found
        .into_iter()
        .map(|figures| figures.expect("each period's figures"))
        .collect())
}

/// A piece of a net's network, as `Feeds` reads it: the feed node indices on
/// it (`ons`), its regions (`here`, strictly ascending), and each region's
/// share of its current that enters the piece.
struct Piece<'a> {
    feeds: &'a Feeds,
    ons: &'a [usize],
    here: &'a [usize],
    share: &'a HashMap<usize, f64>,
}

/// What enters each node at each DC state, a row each, the sizes of what
/// makes it up, and the DC states that let current into a piece.
struct DcState<'a> {
    into: &'a [Vec<f64>],
    sizes: &'a [Vec<f64>],
    dc_here: &'a [usize],
}

/// Accumulates `share * v[t]` into `acc[t]` for `0..min(acc.len(), width)`,
/// handling missing (`None`, implicit `0.0`) and length-1 broadcast rows in
/// `O(1)` when `share * val == 0.0` while preserving exact `NaN` propagation
/// when `share * 0.0` is non-finite.
fn accum_weighted(acc: &mut [f64], share: f64, values: Option<&[f64]>, width: usize) {
    match values {
        None => {
            let z = share * 0.0;
            if z.to_bits() != 0 {
                for slot in acc.iter_mut().take(width) {
                    *slot += z;
                }
            }
        }
        Some(v) if v.len() == 1 => {
            let prod = share * v[0];
            if prod.to_bits() != 0 {
                for slot in acc.iter_mut().take(width) {
                    *slot += prod;
                }
            }
        }
        Some(v) => {
            for (slot, &val) in acc.iter_mut().zip(v) {
                *slot += share * val;
            }
        }
    }
}

/// Allocates a zero-initialized `f64` vector of length `len` fallibly.
fn zero_vec(len: usize, what: &str) -> Result<Vec<f64>, Raised> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len).map_err(|_| {
        Raised::Memory(format!(
            "Unable to allocate {what} buffer of {len} float64 entries"
        ))
    })?;
    buf.resize(len, 0.0);
    Ok(buf)
}

struct NoPinBalance {
    left: Vec<f64>,
    scale: Vec<f64>,
    left_out: Vec<f64>,
}

fn no_pin_broadcast_err(times: usize, len: usize) -> Raised {
    Raised::Value(format!(
        "operands could not be broadcast together with shapes ({times},) ({len},) "
    ))
}

fn no_pin_dc_problems(
    network: &Network,
    piece: &Piece<'_>,
    ats: &Ats<'_>,
    at_states: &DcState<'_>,
    problems: &mut Vec<String>,
) -> Result<(), Raised> {
    let (feeds, ons) = (piece.feeds, piece.ons);
    let (states, dc) = (ats.states, ats.dc);
    // What the floor left out of the piece at each DC state, which the
    // balance tolerates: `feeds.shares[on] @ rested(...)`, a row for each
    // node on it (with exact non-finite dense fallback).
    let rested_lo: Vec<Vec<f64>> = (at_states.dc_here.iter())
        .map(|&j| {
            let at = &states[dc[j]];
            feeds
                .regions
                .iter()
                .map(|r| rested(at.left_out(*r)))
                .collect()
        })
        .collect();
    let lo_finite: Vec<bool> = rested_lo
        .iter()
        .map(|vals| vals.iter().all(|v| v.is_finite()))
        .collect();
    let out: Vec<Vec<f64>> = (ons.iter())
        .map(|&n| {
            let row = &feeds.node_shares[n];
            let row_finite = row.iter().all(|&(_, a)| a.is_finite());
            (rested_lo.iter().zip(&lo_finite))
                .map(|(vals, &sf)| {
                    if row_finite && sf {
                        row.iter().fold(0.0, |s, &(k, a)| s + a * vals[k])
                    } else {
                        dot_row_dense(row, vals)
                    }
                })
                .collect()
        })
        .collect();
    for (column, &j) in at_states.dc_here.iter().enumerate() {
        let summed = |m: &[Vec<f64>]| sum(&ons.iter().map(|&n| m[n][j]).collect::<Vec<_>>());
        let left_out = sum(&out.iter().map(|row| row[column]).collect::<Vec<_>>());
        let left = unbalanced(
            &[summed(at_states.into)],
            &[summed(at_states.sizes)],
            &[left_out],
        )?;
        if let Some(left) = left {
            problems.push(format!(
                "{}: {} uA enters a piece of {}'s metal that no pin leads out of",
                states[dc[j]].describe(),
                general(left * 1e6),
                network.net
            ));
        }
    }
    Ok(())
}

fn accumulate_held_no_pin(
    piece: &Piece<'_>,
    ats: &Ats<'_>,
    period_i: usize,
    held: &Entering,
    times: usize,
    bal: &mut NoPinBalance,
) -> Result<(), Raised> {
    let feeds = piece.feeds;
    // Full `&feeds.regions` validation scope in O(1) extra memory.
    validate_by_region(&feeds.regions, times, |_, r| {
        ats.amperes[period_i].get(&r).copied()
    })?;
    validate_by_region(&feeds.regions, times, |_, r| {
        held.gross.get(&r).map(Vec::as_slice)
    })?;
    for &k in piece.here {
        let r = feeds.regions[k];
        let lo = held.left_out.get(&r).map(Vec::as_slice);
        if let Some(v) = lo
            && v.len() != times
            && v.len() != 1
        {
            return Err(no_pin_broadcast_err(times, v.len()));
        }
        let s = piece.share[&k];
        accum_weighted(
            &mut bal.left,
            s,
            ats.amperes[period_i].get(&r).copied(),
            times,
        );
        accum_weighted(
            &mut bal.scale,
            s,
            held.gross.get(&r).map(Vec::as_slice),
            times,
        );
        accum_weighted(&mut bal.left_out, s, lo, times);
    }
    Ok(())
}

fn accumulate_derived_no_pin(
    piece: &Piece<'_>,
    derived: &dyn Derive,
    times: usize,
    bal: &mut NoPinBalance,
) -> Result<(), Raised> {
    let feeds = piece.feeds;
    // Full `&feeds.regions` validation and exact `piece.here`
    // accumulation streamed in bounded `NO_PIN_CHUNK`-region chunks.
    let width = derived.points();
    let mut first_amp_err: Option<Raised> = None;
    let mut first_gross_err: Option<Raised> = None;
    let mut first_lo_err: Option<Raised> = None;
    let mut here_pos = 0usize;
    if feeds.regions.is_empty() {
        let _ = derived.regions(&[])?;
    } else {
        let mut chunk_start = 0usize;
        while chunk_start < feeds.regions.len() {
            let chunk_end = (chunk_start + NO_PIN_CHUNK).min(feeds.regions.len());
            let chunk_regions = &feeds.regions[chunk_start..chunk_end];
            let rows = derived.regions(chunk_regions)?;
            if first_amp_err.is_none()
                && let Err(err) =
                    validate_by_region(chunk_regions, width, |idx, _| rows.amperes[idx].as_deref())
            {
                first_amp_err = Some(err);
            }
            if first_gross_err.is_none()
                && let Err(err) =
                    validate_by_region(chunk_regions, width, |idx, _| rows.gross[idx].as_deref())
            {
                first_gross_err = Some(err);
            }
            while here_pos < piece.here.len() && piece.here[here_pos] < chunk_end {
                let k = piece.here[here_pos];
                here_pos += 1;
                let local = k - chunk_start;
                if let Some(v) = rows.left_out[local].as_deref()
                    && v.len() != times
                    && v.len() != 1
                    && first_lo_err.is_none()
                {
                    first_lo_err = Some(no_pin_broadcast_err(times, v.len()));
                }
                if first_amp_err.is_none() && first_gross_err.is_none() && first_lo_err.is_none() {
                    let s = piece.share[&k];
                    accum_weighted(&mut bal.left, s, rows.amperes[local].as_deref(), width);
                    accum_weighted(&mut bal.scale, s, rows.gross[local].as_deref(), width);
                    accum_weighted(&mut bal.left_out, s, rows.left_out[local].as_deref(), times);
                }
            }
            chunk_start = chunk_end;
        }
    }
    let _ = derived.times()?;
    if let Some(err) = first_amp_err {
        return Err(err);
    }
    if let Some(err) = first_gross_err {
        return Err(err);
    }
    if let Some(err) = first_lo_err {
        return Err(err);
    }
    Ok(())
}

/// The problems of a piece of `network`'s metal that no pin leads out of:
/// at each DC state and activity that lets current into it, what doesn't
/// add up to nothing (measure.py's no-exit balance).
fn no_pin(
    network: &Network,
    piece: &Piece<'_>,
    ats: &Ats<'_>,
    at_states: &DcState<'_>,
    active: &[&Switching],
) -> Result<Vec<String>, Raised> {
    let mut problems = Vec::new();
    no_pin_dc_problems(network, piece, ats, at_states, &mut problems)?;
    debug_assert!(piece.here.windows(2).all(|w| w[0] < w[1]));
    for period in active {
        let at = &ats.states[period.i];
        let times = period.points;
        let mut bal = NoPinBalance {
            left: zero_vec(times, "no_pin left")?,
            scale: zero_vec(times, "no_pin scale")?,
            left_out: zero_vec(times, "no_pin left_out")?,
        };
        match *at {
            State::Held(held) => {
                accumulate_held_no_pin(piece, ats, period.i, held, times, &mut bal)?;
            }
            State::Derived(derived) => {
                accumulate_derived_no_pin(piece, derived, times, &mut bal)?;
            }
        }
        if let Some(left) = unbalanced(&bal.left, &bal.scale, &bal.left_out)? {
            problems.push(format!(
                "{}: {} uA enters a piece of {}'s metal that no pin leads out of, at its worst time",
                at.describe(),
                general(left * 1e6),
                network.net
            ));
        }
    }
    Ok(problems)
}

/// network.py's `Network.conductances`: each edge's conductance at
/// `resistances`, in siemens, the cuts first; poly's faces of `poly`, its
/// resistance per square there, where the poly checks mesh it (poly.rs),
/// as the descriptor gives none.
pub fn conductances(
    network: &Network,
    tech: &Tech,
    resistances: Resistances,
    poly: Option<f64>,
) -> Result<Vec<f64>, Refused> {
    let mut found = Vec::with_capacity(network.a.len());
    for cut in &network.cuts {
        let ohms = tech.resistance(&cut.layer, resistances, &cut.below, &cut.implant)?
            / cut.shapes.len() as f64;
        // Python's float division, which refuses a divisor of 0.
        if ohms == 0.0 {
            let words = "float division by zero".to_string();
            return Err(Raised::ZeroDivision(words).into());
        }
        found.push(1.0 / ohms);
    }
    let sheets: Vec<f64> = (network.layers.iter())
        .map(|layer| match poly {
            Some(sheet) if layer == "poly" => Ok(sheet),
            _ => tech.resistance(layer, resistances, "", ""),
        })
        .collect::<Result<_, _>>()?;
    for (layer, factor) in network.face_layer.iter().zip(&network.face_factor) {
        found.push(factor / sheets[*layer as usize]);
    }
    Ok(found)
}

/// A row of a sparse matrix, as SciPy stores it: its columns' values, in
/// their stored order.
type Row = Vec<(usize, f64)>;

/// A piece of a net's network with an exit's nodes at 0 V, at a set of
/// resistances (solving.py's `Factored`): which nodes are unknown, each
/// one's row, its factored conductance matrix, and the readout of its cuts'
/// and cross-sections' currents from its unknowns' potentials, each row as
/// SciPy's sparse matrices stored it.
pub struct Solved {
    unknown: Vec<bool>,
    index: Vec<i64>,
    factored: Option<Factored>,
    cuts: Vec<Row>,
    sections: Vec<Row>,
}

/// Cuts' and cross-sections' currents (a row each, a column for each
/// distinct column), the kept columns, and each column's distinct one.
#[cfg(test)]
type Currents = (Vec<Vec<f64>>, Vec<Vec<f64>>, Vec<usize>, Vec<usize>);

/// Deduplicated right-hand side column classes for a piece's unknown nodes:
/// `kept[k]` is the first logical column of equivalence class `k`,
/// `inverse[c]` maps each original column `c` to its class `k`, and
/// `cols_of_kept[k]` lists all original columns `c` in class `k`.
///
/// Retains only column indices (`O(columns)`) plus (for dense-in-caller
/// sources) the component-local unknown `(row, feed_index)` pairs filtered
/// once (`O(unknown_feeds)`)—no copied RHS keys or column vectors.
pub struct Deduplicated {
    pub kept: Vec<usize>,
    pub inverse: Vec<usize>,
    pub cols_of_kept: Vec<Vec<usize>>,
    held: Vec<(usize, usize)>,
}

/// Iterator over a sparse column's canonical non-`+0.0` `(row, val)` pairs in
/// ascending `row` order, avoiding scratch allocations on the common sorted
/// path.
enum SparseColIter<'a> {
    Fast {
        entries: std::slice::Iter<'a, (usize, f64)>,
        nodes: &'a [i64],
        unknown: &'a [bool],
        index: &'a [i64],
    },
    Scratch(std::slice::Iter<'a, (usize, f64)>),
}

impl Iterator for SparseColIter<'_> {
    type Item = (usize, f64);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Fast {
                entries,
                nodes,
                unknown,
                index,
            } => {
                for &(n, v) in entries.by_ref() {
                    let node = nodes[n] as usize;
                    if unknown[node] && v.to_bits() != 0 {
                        return Some((index[node] as usize, v));
                    }
                }
                None
            }
            Self::Scratch(iter) => iter.next().copied(),
        }
    }
}

/// Computes the column chunk width `B` covering the RHS slice, faer's solve
/// workspace, any per-column caller readout/recorder overhead
/// (`extra_per_col_bytes`), and any fixed live scratch (`fixed_overhead_bytes`)
/// under `SOLVE_BUDGET_BYTES`, clamped to `1..=kept_len`.
pub(crate) fn solve_chunk_width(
    size: usize,
    kept_len: usize,
    extra_per_col_bytes: usize,
    fixed_overhead_bytes: usize,
    max_chunk: Option<usize>,
) -> Result<usize, solve::Error> {
    if kept_len == 0 {
        return Ok(0);
    }
    if let Some(cap) = max_chunk {
        return Ok(cap.clamp(1, kept_len));
    }
    let padded = size
        .checked_next_multiple_of(64)
        .ok_or(solve::Error::OutOfMemory)?;
    let solve_per_col = padded
        .checked_mul(2 * std::mem::size_of::<f64>())
        .ok_or(solve::Error::OutOfMemory)?;
    let per_col = solve_per_col.saturating_add(extra_per_col_bytes).max(1);
    let budget = SOLVE_BUDGET_BYTES.saturating_sub(fixed_overhead_bytes);
    Ok((budget / per_col).clamp(1, kept_len))
}

/// The potentials of a piece's unknown nodes (solving.py's
/// `Factored.potentials`), a column for each distinct column of what
/// enters it, one after another, `size` each; the index of each one's
/// first column, in their order (`kept`); and each column's distinct one
/// (`inverse`).
pub struct Potentials {
    pub right: Vec<f64>,
    pub size: usize,
    pub kept: Vec<usize>,
    pub inverse: Vec<usize>,
}

impl Solved {
    /// solving.py's `factor`: `component`, a piece of `network` whose nodes
    /// `member` marks, with `grounded` at 0 V, at `conductances`.
    pub fn of(
        network: &Network,
        component: &[usize],
        member: &[bool],
        grounded: &[usize],
        conductances: &[f64],
    ) -> Result<Solved, solve::Error> {
        let mut unknown = member.to_vec();
        for &n in grounded {
            unknown[n] = false;
        }
        let mut index = vec![-1i64; network.nodes];
        let mut size = 0;
        for (n, &u) in unknown.iter().enumerate() {
            if u {
                index[n] = size;
                size += 1;
            }
        }
        // Each edge's current, from a to b, for a volt at each unknown
        // node: a row each, of the edges that start on the piece, its
        // columns sorted and their duplicates summed, as SciPy's CSR of
        // the Python's triplets.
        let each = |e: usize| -> Row {
            let (a, b) = (network.a[e] as usize, network.b[e] as usize);
            if !member[a] {
                return Vec::new();
            }
            let g = conductances[e];
            let mut row: Row = Vec::with_capacity(2);
            if index[a] >= 0 {
                row.push((index[a] as usize, g));
            }
            if index[b] >= 0 {
                row.push((index[b] as usize, -g));
            }
            canonical(row)
        };
        let cuts: Vec<Row> = (0..network.cuts.len()).map(each).collect();
        let faces: Vec<Row> = (network.cuts.len()..network.a.len()).map(each).collect();
        let sections = crossing_product(network, &faces);
        let factored = if size == 0 {
            None
        } else {
            let a: &[i64] = &network.a;
            solve::factor(
                network.nodes,
                a,
                &network.b,
                component,
                grounded,
                conductances,
            )?
        };
        Ok(Solved {
            unknown,
            index,
            factored,
            cuts,
            sections,
        })
    }

    /// Number of unknown nodes in this piece (`0` when all nodes are grounded).
    pub fn size(&self) -> usize {
        self.factored.as_ref().map_or(0, Factored::n)
    }

    fn single_empty_dedup(columns: usize) -> Deduplicated {
        if columns == 0 {
            return Deduplicated {
                kept: Vec::new(),
                inverse: Vec::new(),
                cols_of_kept: Vec::new(),
                held: Vec::new(),
            };
        }
        Deduplicated {
            kept: vec![0],
            inverse: vec![0; columns],
            cols_of_kept: vec![(0..columns).collect()],
            held: Vec::new(),
        }
    }

    fn deduplicate_columns_iter(
        &self,
        nodes: &[i64],
        selected: impl IntoIterator<Item = usize> + Clone,
        columns: usize,
        value_at: impl Fn(usize, usize) -> f64,
    ) -> Deduplicated {
        if columns == 0 || self.size() == 0 {
            return Self::single_empty_dedup(columns);
        }
        let unknown_count = selected
            .clone()
            .into_iter()
            .filter(|&n| self.unknown[nodes[n] as usize])
            .count();
        if unknown_count == 0 {
            return Self::single_empty_dedup(columns);
        }
        let mut held: Vec<(usize, usize)> = Vec::with_capacity(unknown_count);
        let mut prev_row: Option<usize> = None;
        let mut needs_sort = false;
        for n in selected {
            let node = nodes[n] as usize;
            if self.unknown[node] {
                let row = self.index[node] as usize;
                if let Some(prev) = prev_row
                    && row <= prev
                {
                    needs_sort = true;
                }
                prev_row = Some(row);
                held.push((row, n));
            }
        }
        if needs_sort {
            held.sort_by_key(|&(row, _)| row);
            // Keep the last feed index for any duplicate unknown row.
            let mut write = 0usize;
            for read in 0..held.len() {
                let (row, n) = held[read];
                if write > 0 && held[write - 1].0 == row {
                    held[write - 1].1 = n;
                } else {
                    held[write] = (row, n);
                    write += 1;
                }
            }
            held.truncate(write);
            if held.len() < held.capacity() {
                held.shrink_to_fit();
            }
        }
        let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut kept = Vec::new();
        let mut inverse = Vec::with_capacity(columns);
        let mut cols_of_kept: Vec<Vec<usize>> = Vec::new();
        for c in 0..columns {
            let mut hasher = DefaultHasher::new();
            let mut nnz = 0usize;
            for &(row, n) in &held {
                let bits = value_at(n, c).to_bits();
                if bits != 0 {
                    row.hash(&mut hasher);
                    bits.hash(&mut hasher);
                    nnz += 1;
                }
            }
            nnz.hash(&mut hasher);
            let fp = hasher.finish();
            let bucket = by_hash.entry(fp).or_default();
            let found = bucket.iter().copied().find(|&k| {
                let rep = kept[k];
                held.iter()
                    .all(|&(_, n)| value_at(n, c).to_bits() == value_at(n, rep).to_bits())
            });
            let at = match found {
                Some(k) => k,
                None => {
                    let idx = kept.len();
                    kept.push(c);
                    cols_of_kept.push(Vec::new());
                    bucket.push(idx);
                    idx
                }
            };
            cols_of_kept[at].push(c);
            inverse.push(at);
        }
        Deduplicated {
            kept,
            inverse,
            cols_of_kept,
            held,
        }
    }

    /// Deduplicates `columns` right-hand sides sampled via `value_at(n, c)` for
    /// feed nodes `nodes`, omitting only `+0.0` (`to_bits() == 0`) so `-0.0`
    /// and distinct `NaN` payloads remain distinct. Filters unknown component
    /// feeds once and short-circuits in `O(columns)` when `size == 0` or no
    /// unknown feed exists, using 64-bit fingerprints and exact bitwise
    /// comparison against original columns so no column copies are retained.
    pub fn deduplicate_columns(
        &self,
        nodes: &[i64],
        columns: usize,
        value_at: impl Fn(usize, usize) -> f64,
    ) -> Deduplicated {
        self.deduplicate_columns_iter(nodes, 0..nodes.len(), columns, value_at)
    }

    /// As [`Solved::deduplicate_columns`], scanning only component-local feed
    /// indices `selected` into `nodes` so multi-component nets avoid net-wide
    /// scans per exit and resistance corner.
    pub fn deduplicate_selected_columns(
        &self,
        nodes: &[i64],
        selected: &[usize],
        columns: usize,
        value_at: impl Fn(usize, usize) -> f64,
    ) -> Deduplicated {
        self.deduplicate_columns_iter(nodes, selected.iter().copied(), columns, value_at)
    }

    fn canonical_sparse_iter<'a>(
        &'a self,
        nodes: &'a [i64],
        entries: &'a [(usize, f64)],
        scratch: &'a mut Vec<(usize, f64)>,
    ) -> SparseColIter<'a> {
        let mut prev_row: Option<usize> = None;
        let mut needs_sort = false;
        for &(n, _) in entries {
            let node = nodes[n] as usize;
            if !self.unknown[node] {
                continue;
            }
            let row = self.index[node] as usize;
            if let Some(prev) = prev_row
                && row <= prev
            {
                needs_sort = true;
                break;
            }
            prev_row = Some(row);
        }
        if !needs_sort {
            return SparseColIter::Fast {
                entries: entries.iter(),
                nodes,
                unknown: &self.unknown,
                index: &self.index,
            };
        }
        scratch.clear();
        for &(n, v) in entries {
            let node = nodes[n] as usize;
            if self.unknown[node] {
                scratch.push((self.index[node] as usize, v));
            }
        }
        scratch.sort_by_key(|&(row, _)| row);
        // Keep the last entry for any duplicate row (matching `deduplicate_columns`).
        let mut write = 0usize;
        for read in 0..scratch.len() {
            let (row, v) = scratch[read];
            if write > 0 && scratch[write - 1].0 == row {
                scratch[write - 1].1 = v;
            } else {
                scratch[write] = (row, v);
                write += 1;
            }
        }
        scratch.truncate(write);
        scratch.retain(|&(_, v)| v.to_bits() != 0);
        SparseColIter::Scratch(scratch.iter())
    }

    /// Deduplicates `columns` sparse right-hand side columns given as
    /// `(node_idx, val)` slices (indexing into `nodes`), skipping only `+0.0`
    /// (`to_bits() == 0`) and preserving `size == 0` metadata without
    /// retaining column copies.
    pub fn deduplicate_sparse<'a>(
        &self,
        nodes: &[i64],
        columns: usize,
        col_entries: impl Fn(usize) -> &'a [(usize, f64)],
    ) -> Deduplicated {
        if columns == 0 || self.size() == 0 {
            return Self::single_empty_dedup(columns);
        }
        let mut by_hash: HashMap<u64, Vec<usize>> = HashMap::new();
        let mut kept = Vec::new();
        let mut inverse = Vec::with_capacity(columns);
        let mut cols_of_kept: Vec<Vec<usize>> = Vec::new();
        let mut scratch_c: Vec<(usize, f64)> = Vec::new();
        let mut scratch_rep: Vec<(usize, f64)> = Vec::new();
        for c in 0..columns {
            let entries_c = col_entries(c);
            let mut hasher = DefaultHasher::new();
            let mut nnz = 0usize;
            for (row, val) in self.canonical_sparse_iter(nodes, entries_c, &mut scratch_c) {
                row.hash(&mut hasher);
                val.to_bits().hash(&mut hasher);
                nnz += 1;
            }
            nnz.hash(&mut hasher);
            let fp = hasher.finish();
            let bucket = by_hash.entry(fp).or_default();
            let found = bucket.iter().copied().find(|&k| {
                let rep = kept[k];
                let iter_c = self
                    .canonical_sparse_iter(nodes, entries_c, &mut scratch_c)
                    .map(|(row, v)| (row, v.to_bits()));
                let iter_rep = self
                    .canonical_sparse_iter(nodes, col_entries(rep), &mut scratch_rep)
                    .map(|(row, v)| (row, v.to_bits()));
                iter_c.eq(iter_rep)
            });
            let at = match found {
                Some(k) => k,
                None => {
                    let idx = kept.len();
                    kept.push(c);
                    cols_of_kept.push(Vec::new());
                    bucket.push(idx);
                    idx
                }
            };
            cols_of_kept[at].push(c);
            inverse.push(at);
        }
        Deduplicated {
            kept,
            inverse,
            cols_of_kept,
            held: Vec::new(),
        }
    }

    /// Pre-validates every kept right-hand side column of a dense-in-caller
    /// source in exact logical order (`k = 0..kept.len()`, rows ascending
    /// within each column) before any chunk is solved so an earlier column's
    /// solution overflow cannot mask a later column's non-finite RHS.
    pub fn validate_rhs_columns(
        &self,
        dedup: &Deduplicated,
        value_at: impl Fn(usize, usize) -> f64,
    ) -> Result<(), solve::Error> {
        if dedup.held.is_empty() {
            return Ok(());
        }
        for (k, &orig_col) in dedup.kept.iter().enumerate() {
            for &(row, n) in &dedup.held {
                let val = value_at(n, orig_col);
                if !val.is_finite() {
                    return Err(solve::Error::NotFinite(format!(
                        "right-hand side {k}'s value {row} is {val}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Pre-validates every kept right-hand side column of a sparse-in-caller
    /// source in exact logical order (`k = 0..kept.len()`, rows ascending
    /// within each column) before any chunk is solved.
    pub fn validate_rhs_sparse<'a>(
        &self,
        dedup: &Deduplicated,
        nodes: &[i64],
        col_entries: impl Fn(usize) -> &'a [(usize, f64)],
    ) -> Result<(), solve::Error> {
        if self.size() == 0 {
            return Ok(());
        }
        let mut scratch = Vec::new();
        for (k, &orig_col) in dedup.kept.iter().enumerate() {
            for (row, val) in self.canonical_sparse_iter(nodes, col_entries(orig_col), &mut scratch)
            {
                if !val.is_finite() {
                    return Err(solve::Error::NotFinite(format!(
                        "right-hand side {k}'s value {row} is {val}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Solves `dedup`'s kept dense-in-caller right-hand side columns in bounded
    /// chunks via `Factored::solve_columns_with`, streaming each solved
    /// potential chunk `(k_start..k_end, pot_chunk)` to `on_chunk`.
    pub fn solve_chunks_columns<E>(
        &self,
        dedup: &Deduplicated,
        value_at: impl Fn(usize, usize) -> f64,
        extra_per_col_bytes: usize,
        max_chunk: Option<usize>,
        on_chunk: impl FnMut(std::ops::Range<usize>, &[f64]) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<solve::Error>,
    {
        if dedup.kept.is_empty() {
            return Ok(());
        }
        self.validate_rhs_columns(dedup, &value_at)?;
        let fixed_overhead = dedup
            .held
            .capacity()
            .saturating_mul(std::mem::size_of::<(usize, usize)>());
        self.solve_chunks_filled(
            dedup.kept.len(),
            extra_per_col_bytes,
            fixed_overhead,
            max_chunk,
            |k, col_slice| {
                let orig_col = dedup.kept[k];
                for &(row, n) in &dedup.held {
                    col_slice[row] = value_at(n, orig_col);
                }
            },
            on_chunk,
        )
    }

    /// Solves `dedup`'s kept sparse-in-caller right-hand side columns in
    /// bounded chunks via `Factored::solve_columns_with`, streaming each solved
    /// potential chunk `(k_start..k_end, pot_chunk)` to `on_chunk`.
    pub fn solve_chunks_sparse<'a, E>(
        &self,
        dedup: &Deduplicated,
        nodes: &[i64],
        col_entries: impl Fn(usize) -> &'a [(usize, f64)],
        max_chunk: Option<usize>,
        on_chunk: impl FnMut(std::ops::Range<usize>, &[f64]) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<solve::Error>,
    {
        if dedup.kept.is_empty() {
            return Ok(());
        }
        self.validate_rhs_sparse(dedup, nodes, &col_entries)?;
        self.solve_chunks_filled(
            dedup.kept.len(),
            0,
            0,
            max_chunk,
            |k, col_slice| {
                let orig_col = dedup.kept[k];
                for &(n, val) in col_entries(orig_col) {
                    let node = nodes[n] as usize;
                    if self.unknown[node] {
                        col_slice[self.index[node] as usize] = val;
                    }
                }
            },
            on_chunk,
        )
    }

    /// Solves `L_0 v^(d) = e_{target_nodes[d]}` in bounded chunks under
    /// `SOLVE_BUDGET_BYTES` for a slice of distinct unknown node indices,
    /// streaming `(d_range, pot_chunk)` to `on_chunk`.
    pub(crate) fn solve_unit_nodes<E>(
        &self,
        target_nodes: &[usize],
        max_chunk: Option<usize>,
        on_chunk: impl FnMut(std::ops::Range<usize>, &[f64]) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<solve::Error>,
    {
        if target_nodes.is_empty() {
            return Ok(());
        }
        self.solve_chunks_filled(
            target_nodes.len(),
            0,
            0,
            max_chunk,
            |k, col_slice| {
                let node = target_nodes[k];
                if self.unknown[node] {
                    col_slice[self.index[node] as usize] = 1.0;
                }
            },
            on_chunk,
        )
    }

    fn solve_chunks_filled<E>(
        &self,
        kept_len: usize,
        extra_per_col_bytes: usize,
        fixed_overhead_bytes: usize,
        max_chunk: Option<usize>,
        mut fill_col: impl FnMut(usize, &mut [f64]),
        mut on_chunk: impl FnMut(std::ops::Range<usize>, &[f64]) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<solve::Error>,
    {
        let Some(factored) = &self.factored else {
            // `size == 0` (all-grounded component): deliver the deduplicated
            // zero-potential chunk without allocating a solve workspace.
            return on_chunk(0..kept_len, &[]);
        };
        let size = factored.n();
        let chunk_width = solve_chunk_width(
            size,
            kept_len,
            extra_per_col_bytes,
            fixed_overhead_bytes,
            max_chunk,
        )?;
        let mut ws = factored.workspace(chunk_width)?;
        let rhs_elems = size
            .checked_mul(chunk_width)
            .ok_or(solve::Error::OutOfMemory)?;
        let mut rhs = Vec::new();
        rhs.try_reserve_exact(rhs_elems)
            .map_err(|_| solve::Error::OutOfMemory)?;
        rhs.resize(rhs_elems, 0.0);
        let mut k_start = 0;
        while k_start < kept_len {
            let k_end = (k_start + chunk_width).min(kept_len);
            let count = k_end - k_start;
            let slice = &mut rhs[..size * count];
            slice.fill(0.0);
            for local in 0..count {
                let base = local * size;
                fill_col(k_start + local, &mut slice[base..base + size]);
            }
            factored.solve_columns_with(slice, count, k_start, &mut ws)?;
            on_chunk(k_start..k_end, slice)?;
            k_start = k_end;
        }
        Ok(())
    }

    /// Reads cut `cut`'s current from solved potential chunk `chunk` at local
    /// column `local_col`.
    #[inline]
    pub fn read_cut(&self, chunk: &[f64], cut: usize, local_col: usize) -> f64 {
        let base = local_col * self.size();
        self.cuts[cut]
            .iter()
            .fold(0.0, |s, &(j, a)| s + a * chunk[base + j])
    }

    /// Reads cross-section `section`'s current from solved potential chunk
    /// `chunk` at local column `local_col`.
    #[inline]
    pub fn read_section(&self, chunk: &[f64], section: usize, local_col: usize) -> f64 {
        let base = local_col * self.size();
        self.sections[section]
            .iter()
            .fold(0.0, |s, &(j, a)| s + a * chunk[base + j])
    }

    /// The potential of `node` in solved potential chunk `chunk` at local
    /// column `local_col` (`0.0` for grounded nodes).
    #[inline]
    pub fn potential_in_chunk(&self, chunk: &[f64], node: usize, local_col: usize) -> f64 {
        if self.unknown[node] {
            chunk[local_col * self.size() + self.index[node] as usize]
        } else {
            0.0
        }
    }

    /// solving.py's `Factored.currents`: the current through each cut,
    /// from below, and each cross-section, across its line, in amperes, a
    /// row each, for each distinct column of `entering` into `nodes`, a row
    /// each: distinct by what enters the unknown nodes, by their bits; the
    /// kept columns, and each column's distinct one.
    #[cfg(test)]
    fn currents(&self, nodes: &[i64], entering: &[Vec<f64>]) -> Result<Currents, solve::Error> {
        let found = self.potentials(nodes, entering)?;
        let (cuts, sections) = self.read(&found);
        Ok((cuts, sections, found.kept, found.inverse))
    }

    /// solving.py's `Factored.potentials`: the potential of each unknown
    /// node for each distinct column of `entering` into `nodes`, a row
    /// each: distinct by what enters the unknown nodes, by their bits.
    pub fn potentials(
        &self,
        nodes: &[i64],
        entering: &[Vec<f64>],
    ) -> Result<Potentials, solve::Error> {
        self.potentials_with_chunk(nodes, entering, None)
    }

    /// As [`Solved::potentials`], allowing tests to force a chunk width `B`.
    pub(crate) fn potentials_with_chunk(
        &self,
        nodes: &[i64],
        entering: &[Vec<f64>],
        max_chunk: Option<usize>,
    ) -> Result<Potentials, solve::Error> {
        let columns = entering.first().map_or(0, Vec::len);
        let dedup = self.deduplicate_columns(nodes, columns, |n, c| entering[n][c]);
        let size = self.size();
        let total = size
            .checked_mul(dedup.kept.len())
            .ok_or(solve::Error::OutOfMemory)?;
        let mut right = Vec::new();
        right
            .try_reserve_exact(total)
            .map_err(|_| solve::Error::OutOfMemory)?;
        right.resize(total, 0.0);
        self.solve_chunks_columns(
            &dedup,
            |n, c| entering[n][c],
            0,
            max_chunk,
            |k_range, pot_chunk| -> Result<(), solve::Error> {
                let start = k_range.start * size;
                let end = k_range.end * size;
                right[start..end].copy_from_slice(pot_chunk);
                Ok(())
            },
        )?;
        Ok(Potentials {
            right,
            size,
            kept: dedup.kept,
            inverse: dedup.inverse,
        })
    }

    /// The current through each cut, from below, and each cross-section,
    /// across its line, in amperes, a row each, of `found`'s potentials, a
    /// column each, as solving.py's `readout @ found` gave them: SciPy's
    /// product of a CSR matrix and a matrix, each row from 0, each of its
    /// stored entries' products added in their order.
    pub fn read(&self, found: &Potentials) -> (Vec<Vec<f64>>, Vec<Vec<f64>>) {
        let read = |rows: &[Row]| -> Vec<Vec<f64>> {
            (rows.iter())
                .map(|row| {
                    (0..found.kept.len())
                        .map(|c| {
                            let at = |j: usize| found.right[c * found.size + j];
                            row.iter().fold(0.0, |s, &(j, a)| s + a * at(j))
                        })
                        .collect()
                })
                .collect()
        };
        (read(&self.cuts), read(&self.sections))
    }

    /// The potential of the network's `node` in `found`'s `column`: its
    /// solved one where it is unknown, else 0 V, as poly.py placed them.
    pub fn potential(&self, found: &Potentials, node: usize, column: usize) -> f64 {
        if self.unknown[node] {
            found.right[column * found.size + self.index[node] as usize]
        } else {
            0.0
        }
    }
}

/// A row of SciPy's CSR made from triplets, of each column's value
/// summed (`canonical`), for the poly checks' rows of their own (poly.rs).
pub fn csr_row(row: Vec<(usize, f64)>) -> Vec<(usize, f64)> {
    canonical(row)
}

/// A row of SciPy's CSR made from triplets: its columns sorted and the
/// values of each column summed, in their given order.
fn canonical(mut row: Row) -> Row {
    row.sort_by_key(|&(j, _)| j);
    let mut found: Row = Vec::with_capacity(row.len());
    for (j, v) in row {
        match found.last_mut() {
            Some((last, sum)) if *last == j => *sum += v,
            _ => found.push((j, v)),
        }
    }
    found
}

/// Each cross-section's row of `network.crossing @ each[cuts:]`, `faces`
/// the rows of `each`'s faces, as SciPy's `csr_matmat` gives them: each
/// face of the cross-section, by column, its count of entries summed, times
/// the face's row, summed by column in the order first met; a column whose
/// sum is nought left out, and the rest stored from the last met to the
/// first.
fn crossing_product(network: &Network, faces: &[Row]) -> Vec<Row> {
    // The crossing's rows: each cross-section's faces, sorted, each the
    // number of its entries, summed.
    let mut crossing: Vec<Row> = vec![Vec::new(); network.sections.len()];
    for (k, (&row, &column)) in network.rows.iter().zip(&network.columns).enumerate() {
        crossing[row as usize].push((column as usize, f64::from(network.sign(k))));
    }
    (crossing.into_iter())
        .map(|row| {
            let mut sums: HashMap<usize, f64> = HashMap::new();
            let mut met: Vec<usize> = Vec::new();
            for (face, count) in canonical(row) {
                for &(j, value) in &faces[face] {
                    let sum = sums.entry(j).or_insert_with(|| {
                        met.push(j);
                        0.0
                    });
                    *sum += count * value;
                }
            }
            (met.into_iter().rev())
                .filter_map(|j| {
                    let sum = sums[&j];
                    (sum != 0.0).then_some((j, sum))
                })
                .collect()
        })
        .collect()
}

/// worst.py's `layers`: each layer's worst cross-section or cut, and every
/// wire or cut over its limit, judged as `_first_worst` judges them and
/// named as `_first_named` names them, the wires listed from the worst
/// down, each next the first of those tied with the worst left.
fn layers(
    network: &Network,
    worst: &Worst,
    drawn: &Drawn<'_>,
    states: &[State<'_>],
) -> Result<Vec<LayerCurrent>, Raised> {
    let report = Report {
        network,
        worst,
        drawn,
        states,
    };
    let s = &worst.section;
    let zero = s.names.zero();
    let mut found = Vec::new();
    let sections = network.sections.iter().map(|s| s.layer.as_str());
    for (layer, ks) in by_layer(sections, &s.key) {
        let k = first_worst(&ks, &s.key, &s.limit);
        let named = first_named(&ks, k, &s.key, &s.value, &s.limit, zero);
        let mut measured = LayerCurrent {
            layer,
            ..Default::default()
        };
        let over: Vec<usize> = ks
            .iter()
            .copied()
            .filter(|&k| s.limit[k] > 0.0 && s.key[k] > 1.0)
            .collect();
        // Each wire's named place, what was judged at it, and the wire's
        // over-limit sections, in the order first named, a place named again
        // judged anew.
        let mut worsts: Vec<(usize, usize, Vec<usize>)> = Vec::new();
        let mut place: HashMap<usize, usize> = HashMap::new();
        for wire in wires(network, &over, drawn)? {
            let judged = first_worst(&wire, &s.key, &s.limit);
            let named = first_named(&wire, judged, &s.key, &s.value, &s.limit, zero);
            match place.get(&named) {
                Some(&at) => {
                    worsts[at].1 = judged;
                    worsts[at].2 = wire;
                }
                None => {
                    place.insert(named, worsts.len());
                    worsts.push((named, judged, wire));
                }
            }
        }
        let mut keyed = vec![f64::NEG_INFINITY; s.key.len()];
        for &(named, judged, _) in &worsts {
            keyed[named] = s.key[judged];
        }
        let places: Vec<usize> = worsts.iter().map(|(n, _, _)| *n).collect();
        let worst_run: &[usize] = worsts
            .iter()
            .find(|&&(n, j, _)| n == named && j == k)
            .or_else(|| worsts.iter().find(|(_, _, w)| w.contains(&k)))
            .map_or(std::slice::from_ref(&k), |(_, _, w)| w.as_slice());
        let planned_sections: usize = worst_run
            .len()
            .saturating_add(worsts.iter().map(|(_, _, w)| w.len()).sum::<usize>());
        drawn.prepare_layer(
            &measured.layer,
            planned_sections.saturating_add(2usize.saturating_mul(1 + places.len())),
        );
        measured.worst = report.section(named, k, worst_run, zero, false).into();
        for n in ordered(&places, &keyed, 0.0) {
            let (_, judged, ref wire) = worsts[place[&n]];
            measured
                .over
                .push(report.section(n, judged, wire, zero, true));
        }
        found.push(measured);
    }
    let c = &worst.cut;
    let zero = c.names.zero();
    let cuts = network.cuts.iter().map(|c| c.layer.as_str());
    for (layer, ks) in by_layer(cuts, &c.key) {
        let k = first_worst(&ks, &c.key, &c.limit);
        let named = first_named(&ks, k, &c.key, &c.value, &c.limit, zero);
        let mut measured = LayerCurrent {
            layer,
            ..Default::default()
        };
        measured.worst = report.cut(named, k, zero, false).into();
        let over: Vec<usize> = ks
            .iter()
            .copied()
            .filter(|&k| c.limit[k] > 0.0 && c.key[k] > 1.0)
            .collect();
        for k in ordered(&over, &c.key, 0.0) {
            measured.over.push(report.cut(k, k, zero, true));
        }
        found.push(measured);
    }
    // The Python's dict of layers: a cut layer named as a wire layer
    // replaces it in its place.
    let mut merged: Vec<LayerCurrent> = Vec::new();
    for layer in found {
        match merged.iter_mut().find(|l| l.layer == layer.layer) {
            Some(existing) => *existing = layer,
            None => merged.push(layer),
        }
    }
    Ok(merged)
}

/// The rows of each layer that a figure was kept of, a key of 0 or more,
/// by layer in the order first met, each layer's in their order.
fn by_layer<'a>(layers: impl Iterator<Item = &'a str>, key: &[f64]) -> Vec<(String, Vec<usize>)> {
    let mut found: Vec<(String, Vec<usize>)> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (k, layer) in layers.enumerate() {
        if key[k] >= 0.0 {
            let i = *at.entry(layer).or_insert_with(|| {
                found.push((layer.to_string(), Vec::new()));
                found.len() - 1
            });
            found[i].1.push(k);
        }
    }
    found
}

/// worst.py's `_first_worst`: the first place within rounding of the
/// largest figure, keeping an over-limit place where the largest exceeds
/// its limit. Each of `ks` has a key of 0 or more, so the largest is one of
/// those it keeps.
fn first_worst(ks: &[usize], key: &[f64], limit: &[f64]) -> usize {
    // Python's `max` by key: the first of the largest.
    let mut largest = ks[0];
    for &k in &ks[1..] {
        if key[k] > key[largest] {
            largest = k;
        }
    }
    let exceeds = limit[largest] > 0.0 && key[largest] > 1.0;
    (ks.iter().copied())
        .filter(|&k| {
            key[k] * (1.0 + worst::ROUNDING) >= key[largest]
                && (!exceeds || (limit[k] > 0.0 && key[k] > 1.0))
        })
        .min()
        .unwrap_or(largest)
}

/// ties.py's `tied`: within `TIES` of the larger, or both within `zero`
/// of nought; a figure that isn't finite ties only with itself.
pub fn tied(a: f64, b: f64, zero: f64) -> bool {
    if !(a.is_finite() && b.is_finite()) {
        return a == b;
    }
    (a - b).abs() <= worst::TIES * python_max(a.abs(), b.abs())
        || (a.abs() <= zero && b.abs() <= zero)
}

/// worst.py's `_first_named`: the first of `ks` of the judged verdict, tied
/// with it by its figure against its limit, or both within `zero` of
/// nought by their values. `judged` is one of them.
fn first_named(
    ks: &[usize],
    judged: usize,
    key: &[f64],
    value: &[f64],
    limit: &[f64],
    zero: f64,
) -> usize {
    let over = limit[judged] > 0.0 && key[judged] > 1.0;
    (ks.iter().copied())
        .filter(|&k| {
            ((limit[k] > 0.0 && key[k] > 1.0) == over)
                && (tied(key[k], key[judged], 0.0)
                    || (value[k].abs() <= zero && value[judged].abs() <= zero))
        })
        .min()
        .unwrap_or(judged)
}

/// ties.py's `ordered`: `ks` from the largest `value` down, each next the
/// first by position of those tied with the largest left. Every value
/// that it orders is no NaN, which ties.py orders as its sort did: here
/// one over a limit, more than 1, and of the poly checks a run's ratio,
/// whose caller sorts a NaN as Python sorted it.
pub fn ordered(ks: &[usize], value: &[f64], zero: f64) -> Vec<usize> {
    let mut order: Vec<usize> = ks.to_vec();
    order.sort_unstable();
    order.sort_by(|&a, &b| {
        (value[b].partial_cmp(&value[a]))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut taken = HashSet::new();
    let mut eligible = std::collections::BinaryHeap::new();
    let mut found = Vec::with_capacity(order.len());
    let (mut added, mut top) = (0, 0);
    while found.len() < order.len() {
        while taken.contains(&order[top]) {
            top += 1;
        }
        let most = value[order[top]];
        while added < order.len() && tied(value[order[added]], most, zero) {
            eligible.push(std::cmp::Reverse(order[added]));
            added += 1;
        }
        let Some(std::cmp::Reverse(k)) = eligible.pop() else {
            break;
        };
        taken.insert(k);
        found.push(k);
    }
    found
}

/// worst.py's `wires`: the cross-sections `ks` of a layer by wire, a
/// straight run of metal: the cross-sections on one axis whose spans
/// overlap with unbroken metal between them over their overlap.
pub fn wires(
    network: &Network,
    ks: &[usize],
    drawn: &Drawn<'_>,
) -> Result<Vec<Vec<usize>>, Raised> {
    wires_with_budget(network, ks, drawn, MOST_WIRE_GROUP_OPS)
}

fn wires_with_budget(
    network: &Network,
    ks: &[usize],
    drawn: &Drawn<'_>,
    op_budget: usize,
) -> Result<Vec<Vec<usize>>, Raised> {
    wires_with_budget_and_remaining(network, ks, drawn, op_budget).map(|(groups, _)| groups)
}

fn wires_with_budget_and_remaining(
    network: &Network,
    ks: &[usize],
    drawn: &Drawn<'_>,
    op_budget: usize,
) -> Result<(Vec<Vec<usize>>, usize), Raised> {
    let mut ops_left = op_budget;
    if ks.len() <= 1 {
        let groups = ks.iter().map(|&k| vec![k]).collect();
        return Ok((groups, ops_left));
    }
    let layer = &network.sections[ks[0]].layer;
    charge_wire_ops(&mut ops_left, ks.len(), &network.net, layer)?;
    let mut sets = Sets::default();
    for _ in ks {
        sets.add();
    }
    let sections: Vec<&Section> = ks.iter().map(|&k| &network.sections[k]).collect();
    let rects = drawn.rects(layer);
    let mut on_x: Vec<AxisSectionEntry> = Vec::new();
    let mut on_y: Vec<AxisSectionEntry> = Vec::new();
    for (i, sec) in sections.iter().enumerate() {
        if let Span::Axis {
            axis,
            at,
            low,
            high,
        } = sec.span
            && high > low
        {
            let entry = (i, LongCoord::from_section(sec, at), low, high);
            match axis {
                Axis::X => on_x.push(entry),
                Axis::Y => on_y.push(entry),
            }
        }
    }
    let plan_x = plan_axis_sweep(on_x, rects, Axis::X, &mut ops_left, &network.net, layer)?;
    let plan_y = plan_axis_sweep(on_y, rects, Axis::Y, &mut ops_left, &network.net, layer)?;
    if let Some(plan) = plan_x {
        group_axis_wires(plan, &mut sets);
    }
    if let Some(plan) = plan_y {
        group_axis_wires(plan, &mut sets);
    }
    // Intersecting or endpoint-sharing diagonal cross-sections cross the
    // same stepped corner neck and belong to one wire.
    let diagonals: Vec<DiagSeg> = (0..sections.len())
        .filter_map(|i| match sections[i].span {
            Span::Diagonal { x0, y0, x1, y1 } => {
                let ((x0, y0), (x1, y1)) = if (x0, y0) <= (x1, y1) {
                    ((x0, y0), (x1, y1))
                } else {
                    ((x1, y1), (x0, y0))
                };
                Some(DiagSeg {
                    idx: i,
                    x0,
                    y0,
                    x1,
                    y1,
                })
            }
            Span::Axis { .. } => None,
        })
        .collect();
    group_diagonals(diagonals, &mut sets)?;
    let mut order: Vec<usize> = Vec::new();
    let mut found: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, &k) in ks.iter().enumerate() {
        let root = sets.find(i);
        (found.entry(root))
            .or_insert_with(|| {
                order.push(root);
                Vec::new()
            })
            .push(k);
    }
    let groups = (order.into_iter())
        .map(|r| found.remove(&r).unwrap_or_default())
        .collect();
    Ok((groups, ops_left))
}

fn charge_wire_ops(
    ops_left: &mut usize,
    cost: usize,
    net: &str,
    layer: &str,
) -> Result<(), Raised> {
    if cost > *ops_left {
        return Err(Raised::Memory(format!(
            "net {net}, layer {layer}: wire grouping exceeded operation budget ({MOST_WIRE_GROUP_OPS})"
        )));
    }
    *ops_left -= cost;
    Ok(())
}

/// Segment tree over compressed transverse cells `[ts[j], ts[j + 1]]` tracking
/// for every cell the start coordinate of its current unbroken covered run (or
/// `LongCoord::MAX` while uncovered), supporting `O(log M)` worst-case range
/// cover updates (`+1`/`-1`) and `range_max` queries.
struct WireGapTree {
    min_cov: Vec<i32>,
    lazy_cov: Vec<i32>,
    min_cov_start: Vec<LongCoord>,
    max_pos_start: Vec<LongCoord>,
    lazy_min_start: Vec<Option<LongCoord>>,
}

impl WireGapTree {
    fn new(m: usize) -> Self {
        let cap = m.max(1).saturating_mul(4);
        Self {
            min_cov: vec![0; cap],
            lazy_cov: vec![0; cap],
            min_cov_start: vec![LongCoord::MAX; cap],
            max_pos_start: vec![LongCoord::MIN; cap],
            lazy_min_start: vec![None; cap],
        }
    }

    fn push(&mut self, u: usize) {
        let dc = self.lazy_cov[u];
        let ms = self.lazy_min_start[u].take();
        if dc == 0 && ms.is_none() {
            return;
        }
        self.lazy_cov[u] = 0;
        let l = u * 2;
        let r = u * 2 + 1;
        let child_mn = self.min_cov[l].min(self.min_cov[r]);
        for c in [l, r] {
            let is_min = self.min_cov[c] == child_mn;
            self.min_cov[c] += dc;
            self.lazy_cov[c] += dc;
            if is_min && let Some(val) = ms {
                self.min_cov_start[c] = val;
                self.lazy_min_start[c] = Some(val);
            }
        }
    }

    fn pull(&mut self, u: usize) {
        let l = u * 2;
        let r = u * 2 + 1;
        let min_l = self.min_cov[l];
        let min_r = self.min_cov[r];
        let mn = min_l.min(min_r);
        self.min_cov[u] = mn;
        let mut mn_start = LongCoord::MIN;
        let mut hi_start = self.max_pos_start[l].max(self.max_pos_start[r]);
        if min_l == mn {
            mn_start = mn_start.max(self.min_cov_start[l]);
        } else {
            hi_start = hi_start.max(self.min_cov_start[l]);
        }
        if min_r == mn {
            mn_start = mn_start.max(self.min_cov_start[r]);
        } else {
            hi_start = hi_start.max(self.min_cov_start[r]);
        }
        self.min_cov_start[u] = mn_start;
        self.max_pos_start[u] = hi_start;
    }

    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        u: usize,
        nl: usize,
        nr: usize,
        ql: usize,
        qr: usize,
        delta: i32,
        pos: LongCoord,
    ) {
        if ql <= nl && nr <= qr {
            let old_min = self.min_cov[u];
            let new_min = old_min + delta;
            self.min_cov[u] = new_min;
            self.lazy_cov[u] += delta;
            if delta > 0 && old_min == 0 {
                self.min_cov_start[u] = pos;
                self.lazy_min_start[u] = Some(pos);
            } else if delta < 0 && new_min == 0 {
                self.min_cov_start[u] = LongCoord::MAX;
                self.lazy_min_start[u] = Some(LongCoord::MAX);
            }
            return;
        }
        self.push(u);
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            self.update(u * 2, nl, mid, ql, qr, delta, pos);
        }
        if qr > mid {
            self.update(u * 2 + 1, mid, nr, ql, qr, delta, pos);
        }
        self.pull(u);
    }

    fn range_max(&mut self, u: usize, nl: usize, nr: usize, ql: usize, qr: usize) -> LongCoord {
        if ql <= nl && nr <= qr {
            return self.min_cov_start[u].max(self.max_pos_start[u]);
        }
        self.push(u);
        let mid = nl + (nr - nl) / 2;
        let mut out = LongCoord::MIN;
        if ql < mid {
            out = out.max(self.range_max(u * 2, nl, mid, ql, qr));
        }
        if qr > mid {
            out = out.max(self.range_max(u * 2 + 1, mid, nr, ql, qr));
        }
        out
    }
}

/// Active-run metadata stored by `WireSweepIndex`.
#[derive(Clone, Copy)]
struct SweepRun {
    section: usize,
    at: LongCoord,
    low: usize,
    high: usize,
}

/// Connected-component overhang stack storing strictly increasing
/// `(at, span_in_u)` pairs in `items`, where larger `at` and smaller
/// `span_in_u` strictly dominate for every future overhang query at node `u`.
struct ParetoStack {
    section: usize,
    items: BTreeMap<LongCoord, usize>,
}

impl ParetoStack {
    fn singleton(section: usize, at: LongCoord, span: usize) -> Self {
        let mut items = BTreeMap::new();
        items.insert(at, span);
        Self { section, items }
    }

    fn top_at(&self) -> Option<LongCoord> {
        self.items.last_key_value().map(|(&at, _)| at)
    }

    fn insert_pareto(&mut self, at: LongCoord, span: usize) {
        if let Some((_, &next_span)) = self.items.range(at..).next()
            && next_span <= span
        {
            return;
        }
        self.items.insert(at, span);
        let mut doomed = Vec::new();
        for (&prev_at, &prev_span) in self.items.range(..at).rev() {
            if prev_span < span {
                break;
            }
            doomed.push(prev_at);
        }
        for k in doomed {
            self.items.remove(&k);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn query_overhang_bucket(
    bucket: &mut BTreeSet<(LongCoord, usize)>,
    stacks: &mut [ParetoStack],
    section: usize,
    thresh: LongCoord,
    node_edge: usize,
    is_left: bool,
    m: usize,
    gap_tree: &mut WireGapTree,
    sets: &mut Sets,
) {
    let mut matched: Vec<usize> = Vec::new();
    while let Some(&(top_at, st_id)) = bucket.last() {
        if top_at < thresh {
            break;
        }
        bucket.pop_last();
        let st = &mut stacks[st_id];
        let mut hit = false;
        while let Some((&at_j, &span_j)) = st.items.last_key_value() {
            if at_j < thresh {
                bucket.insert((at_j, st_id));
                break;
            }
            let (q0, q1) = if is_left {
                (node_edge, node_edge + span_j)
            } else {
                (node_edge - span_j, node_edge)
            };
            if gap_tree.range_max(1, 0, m, q0, q1) <= at_j {
                sets.union(section, st.section);
                hit = true;
                break;
            }
            st.items.pop_last();
        }
        if hit {
            matched.push(st_id);
        }
    }
    if matched.is_empty() {
        return;
    }
    let mut best_pos = 0usize;
    for i in 1..matched.len() {
        if stacks[matched[i]].items.len() > stacks[matched[best_pos]].items.len() {
            best_pos = i;
        }
    }
    let big_id = matched.swap_remove(best_pos);
    for small_id in matched {
        let small_items = std::mem::take(&mut stacks[small_id].items);
        let big = &mut stacks[big_id];
        for (at_x, span_x) in small_items {
            big.insert_pareto(at_x, span_x);
        }
    }
    if let Some(top_at) = stacks[big_id].top_at() {
        bucket.insert((top_at, big_id));
    }
}

/// Connected-component contained-run stack storing `(high, run_id)` pairs in
/// ascending `high` order so dead runs are popped once and at most one live
/// witness is tested per connected component per query.
struct ContainedStack {
    section: usize,
    items: BTreeSet<(usize, usize)>,
}

impl ContainedStack {
    fn singleton(section: usize, high: usize, run_id: usize) -> Self {
        let mut items = BTreeSet::new();
        items.insert((high, run_id));
        Self { section, items }
    }

    fn min_high(&self) -> Option<usize> {
        self.items.first().map(|&(h, _)| h)
    }
}

#[allow(clippy::too_many_arguments)]
fn query_contained_bucket(
    bucket: &mut BTreeSet<(usize, usize)>,
    stacks: &mut [ContainedStack],
    runs: &[SweepRun],
    section: usize,
    hi: usize,
    m: usize,
    gap_tree: &mut WireGapTree,
    sets: &mut Sets,
) {
    let mut matched: Vec<usize> = Vec::new();
    while let Some(&(min_h, st_id)) = bucket.first() {
        if min_h > hi {
            break;
        }
        bucket.pop_first();
        let st = &mut stacks[st_id];
        let mut hit = false;
        while let Some(&(h_j, run_id)) = st.items.first() {
            if h_j > hi {
                bucket.insert((h_j, st_id));
                break;
            }
            let run = runs[run_id];
            if gap_tree.range_max(1, 0, m, run.low, run.high) <= run.at {
                sets.union(section, st.section);
                hit = true;
                break;
            }
            st.items.pop_first();
        }
        if hit {
            matched.push(st_id);
        }
    }
    if matched.is_empty() {
        return;
    }
    let mut best_pos = 0usize;
    for i in 1..matched.len() {
        if stacks[matched[i]].items.len() > stacks[matched[best_pos]].items.len() {
            best_pos = i;
        }
    }
    let big_id = matched.swap_remove(best_pos);
    for small_id in matched {
        let small_items = std::mem::take(&mut stacks[small_id].items);
        let big = &mut stacks[big_id];
        for entry in small_items {
            big.items.insert(entry);
        }
    }
    if let Some(min_h) = stacks[big_id].min_high() {
        bucket.insert((min_h, big_id));
    }
}

/// Canonical segment-tree index partitioning strictly earlier active runs into
/// the four interval-overlap classes (`contained`, `covering`, `overhang_left`,
/// `overhang_right`) to compute the exact symmetric connected components of the
/// unbroken-metal overlap graph without direction-dependent retirement.
struct WireSweepIndex {
    m: usize,
    runs: Vec<SweepRun>,
    contained_stacks: Vec<ContainedStack>,
    stacks: Vec<ParetoStack>,
    /// Contained-run stack buckets (`li <= l_j < h_j <= hi`) at ancestors of
    /// `l_j`, ordered by `(min_high, stack_id)`.
    contained: Vec<BTreeSet<(usize, usize)>>,
    /// Covering-run buckets (`u ⊆ [l_j, h_j)`) at canonical nodes of
    /// `[l_j, h_j)`, ordered by `(at_j, run_id)`.
    covering: Vec<BTreeSet<(LongCoord, usize)>>,
    /// Left-overhang Pareto stack buckets (`l_j < nl <= h_j - 1 < nr`) at
    /// ancestors of `h_j - 1`, ordered by `(top_at, stack_id)`.
    overhang_left: Vec<BTreeSet<(LongCoord, usize)>>,
    /// Right-overhang Pareto stack buckets (`nl <= l_j < nr < h_j`) at
    /// ancestors of `l_j`, ordered by `(top_at, stack_id)`.
    overhang_right: Vec<BTreeSet<(LongCoord, usize)>>,
}

impl WireSweepIndex {
    fn new(m: usize, capacity: usize) -> Self {
        let cap = m.max(1).saturating_mul(4);
        Self {
            m,
            runs: Vec::with_capacity(capacity),
            contained_stacks: Vec::new(),
            stacks: Vec::new(),
            contained: vec![BTreeSet::new(); cap],
            covering: vec![BTreeSet::new(); cap],
            overhang_left: vec![BTreeSet::new(); cap],
            overhang_right: vec![BTreeSet::new(); cap],
        }
    }

    fn insert_run(&mut self, section: usize, at: LongCoord, low: usize, high: usize) {
        let id = self.runs.len();
        self.runs.push(SweepRun {
            section,
            at,
            low,
            high,
        });
        let m = self.m;
        self.insert_ancestors_low(1, 0, m, section, low, high, at, id);
        self.insert_ancestors_high(1, 0, m, section, low, high, at);
        self.insert_canonical_cover(1, 0, m, low, high, at, id);
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_ancestors_low(
        &mut self,
        mut u: usize,
        mut nl: usize,
        mut nr: usize,
        section: usize,
        low: usize,
        high: usize,
        at: LongCoord,
        id: usize,
    ) {
        loop {
            let cst_id = self.contained_stacks.len();
            self.contained_stacks
                .push(ContainedStack::singleton(section, high, id));
            self.contained[u].insert((high, cst_id));
            if nr < high {
                let st_id = self.stacks.len();
                self.stacks
                    .push(ParetoStack::singleton(section, at, nr - low));
                self.overhang_right[u].insert((at, st_id));
            }
            if nl + 1 == nr {
                return;
            }
            let mid = nl + (nr - nl) / 2;
            if low < mid {
                u *= 2;
                nr = mid;
            } else {
                u = u * 2 + 1;
                nl = mid;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_ancestors_high(
        &mut self,
        mut u: usize,
        mut nl: usize,
        mut nr: usize,
        section: usize,
        low: usize,
        high: usize,
        at: LongCoord,
    ) {
        let last = high - 1;
        loop {
            if low < nl {
                let st_id = self.stacks.len();
                self.stacks
                    .push(ParetoStack::singleton(section, at, high - nl));
                self.overhang_left[u].insert((at, st_id));
            }
            if nl + 1 == nr {
                return;
            }
            let mid = nl + (nr - nl) / 2;
            if last < mid {
                u *= 2;
                nr = mid;
            } else {
                u = u * 2 + 1;
                nl = mid;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_canonical_cover(
        &mut self,
        u: usize,
        nl: usize,
        nr: usize,
        ql: usize,
        qr: usize,
        at: LongCoord,
        id: usize,
    ) {
        if ql <= nl && nr <= qr {
            self.covering[u].insert((at, id));
            return;
        }
        let mid = nl + (nr - nl) / 2;
        if ql < mid {
            self.insert_canonical_cover(u * 2, nl, mid, ql, qr, at, id);
        }
        if qr > mid {
            self.insert_canonical_cover(u * 2 + 1, mid, nr, ql, qr, at, id);
        }
    }

    fn query_and_union(
        &mut self,
        section: usize,
        li: usize,
        hi: usize,
        gap_tree: &mut WireGapTree,
        sets: &mut Sets,
        canonical: &mut Vec<(usize, usize, usize)>,
    ) {
        canonical.clear();
        collect_canonical_nodes(1, 0, self.m, li, hi, canonical);
        self.query_contained(section, hi, canonical, gap_tree, sets);
        self.query_covering(section, li, hi, gap_tree, sets);
        self.query_overhang_left(section, li, canonical, gap_tree, sets);
        self.query_overhang_right(section, hi, canonical, gap_tree, sets);
    }

    fn query_contained(
        &mut self,
        section: usize,
        hi: usize,
        canonical: &[(usize, usize, usize)],
        gap_tree: &mut WireGapTree,
        sets: &mut Sets,
    ) {
        let m = self.m;
        for &(u, _, _) in canonical {
            query_contained_bucket(
                &mut self.contained[u],
                &mut self.contained_stacks,
                &self.runs,
                section,
                hi,
                m,
                gap_tree,
                sets,
            );
        }
    }

    fn query_covering(
        &mut self,
        section: usize,
        li: usize,
        hi: usize,
        gap_tree: &mut WireGapTree,
        sets: &mut Sets,
    ) {
        let m = self.m;
        let thresh = gap_tree.range_max(1, 0, m, li, hi);
        let (mut u, mut nl, mut nr) = (1usize, 0usize, m);
        loop {
            let mut best: Option<(LongCoord, usize)> = None;
            while let Some(&(at_j, id)) = self.covering[u].last() {
                if at_j < thresh {
                    break;
                }
                self.covering[u].pop_last();
                let run = self.runs[id];
                sets.union(section, run.section);
                if best.is_none() {
                    best = Some((at_j, id));
                }
            }
            if let Some(entry) = best {
                self.covering[u].insert(entry);
            }
            if nl + 1 == nr {
                return;
            }
            let mid = nl + (nr - nl) / 2;
            if li < mid {
                u *= 2;
                nr = mid;
            } else {
                u = u * 2 + 1;
                nl = mid;
            }
        }
    }

    fn query_overhang_left(
        &mut self,
        section: usize,
        li: usize,
        canonical: &[(usize, usize, usize)],
        gap_tree: &mut WireGapTree,
        sets: &mut Sets,
    ) {
        let m = self.m;
        for &(u, nl, _) in canonical {
            let thresh = if nl == li {
                LongCoord::MIN
            } else {
                gap_tree.range_max(1, 0, m, li, nl)
            };
            query_overhang_bucket(
                &mut self.overhang_left[u],
                &mut self.stacks,
                section,
                thresh,
                nl,
                true,
                m,
                gap_tree,
                sets,
            );
        }
    }

    fn query_overhang_right(
        &mut self,
        section: usize,
        hi: usize,
        canonical: &[(usize, usize, usize)],
        gap_tree: &mut WireGapTree,
        sets: &mut Sets,
    ) {
        let m = self.m;
        for &(u, _, nr) in canonical {
            let thresh = if nr == hi {
                LongCoord::MIN
            } else {
                gap_tree.range_max(1, 0, m, nr, hi)
            };
            query_overhang_bucket(
                &mut self.overhang_right[u],
                &mut self.stacks,
                section,
                thresh,
                nr,
                false,
                m,
                gap_tree,
                sets,
            );
        }
    }
}

fn collect_canonical_nodes(
    u: usize,
    nl: usize,
    nr: usize,
    ql: usize,
    qr: usize,
    out: &mut Vec<(usize, usize, usize)>,
) {
    if ql <= nl && nr <= qr {
        out.push((u, nl, nr));
        return;
    }
    let mid = nl + (nr - nl) / 2;
    if ql < mid {
        collect_canonical_nodes(u * 2, nl, mid, ql, qr, out);
    }
    if qr > mid {
        collect_canonical_nodes(u * 2 + 1, mid, nr, ql, qr, out);
    }
}

#[inline]
fn wire_sort_cost(n: usize) -> usize {
    if n <= 1 {
        n
    } else {
        let bits = (usize::BITS - (n - 1).leading_zeros()) as usize;
        n.saturating_mul(bits.max(1))
    }
}

type AxisSectionEntry = (usize, LongCoord, i64, i64);
type AxisRectEvent = (LongCoord, i32, usize, usize);
type RelevantRect = (LongCoord, LongCoord, i64, i64);

struct AxisSweepPlan {
    on: Vec<AxisSectionEntry>,
    ts: Vec<i64>,
    relevant: Vec<RelevantRect>,
}

/// Plan one axis's longitudinal sweep, charging every scan, sort, allocation,
/// and worst-case `O((N + R) log M (log M + log N))` sweep operation from
/// strictly `D_4`-invariant counts before allocating events or segment trees.
fn plan_axis_sweep(
    mut on: Vec<AxisSectionEntry>,
    rects: &[Rect],
    axis: Axis,
    ops_left: &mut usize,
    net: &str,
    layer: &str,
) -> Result<Option<AxisSweepPlan>, Raised> {
    if on.len() <= 1 {
        return Ok(None);
    }
    charge_wire_ops(ops_left, wire_sort_cost(on.len()), net, layer)?;
    on.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    let min_at = on[0].1;
    let max_at = on[on.len() - 1].1;
    let min_low = on.iter().map(|e| e.2).min().unwrap_or(0);
    let max_high = on.iter().map(|e| e.3).max().unwrap_or(0);
    let mut relevant: Vec<RelevantRect> = Vec::new();
    if min_at < max_at {
        charge_wire_ops(ops_left, rects.len(), net, layer)?;
        for r in rects {
            let (rl0, rl1, rt0, rt1) = match axis {
                Axis::X => (
                    LongCoord::from_i64(r.x0),
                    LongCoord::from_i64(r.x1),
                    r.y0,
                    r.y1,
                ),
                Axis::Y => (
                    LongCoord::from_i64(r.y0),
                    LongCoord::from_i64(r.y1),
                    r.x0,
                    r.x1,
                ),
            };
            if rl0 < rl1
                && rt0 < rt1
                && rl0 < max_at
                && min_at < rl1
                && rt0 < max_high
                && min_low < rt1
            {
                relevant.push((rl0, rl1, rt0.max(min_low), rt1.min(max_high)));
            }
        }
    }
    let raw_ts = on
        .len()
        .saturating_mul(2)
        .saturating_add(relevant.len().saturating_mul(2));
    charge_wire_ops(ops_left, wire_sort_cost(raw_ts), net, layer)?;
    let mut ts: Vec<i64> = Vec::with_capacity(raw_ts);
    for &(_, _, low, high) in &on {
        ts.push(low);
        ts.push(high);
    }
    for &(_, _, rt0, rt1) in &relevant {
        ts.push(rt0);
        ts.push(rt1);
    }
    ts.sort_unstable();
    ts.dedup();
    let m = ts.len() - 1;
    let ev_count = relevant.len().saturating_mul(2);
    let log_ts = (usize::BITS - ts.len().max(1).leading_zeros()) as usize;
    let depth = (usize::BITS - m.max(1).leading_zeros()) as usize;
    let log_n = (usize::BITS - on.len().max(1).leading_zeros()) as usize;
    let sweep_cost = m
        .saturating_mul(128)
        .saturating_add(wire_sort_cost(ev_count))
        .saturating_add(ev_count.saturating_mul(log_ts))
        .saturating_add(ev_count.saturating_mul(depth.saturating_mul(4)))
        .saturating_add(on.len().saturating_mul(log_ts.saturating_mul(2)))
        .saturating_add(
            on.len()
                .saturating_mul(depth)
                .saturating_mul(depth.saturating_mul(2).saturating_add(log_n)),
        );
    charge_wire_ops(ops_left, sweep_cost, net, layer)?;
    Ok(Some(AxisSweepPlan { on, ts, relevant }))
}

/// Group all axis-aligned cross-sections in `plan` connected by unbroken
/// drawn metal across their transverse overlap using a longitudinal sweep.
fn group_axis_wires(plan: AxisSweepPlan, sets: &mut Sets) {
    let AxisSweepPlan { on, ts, relevant } = plan;
    let mut events: Vec<AxisRectEvent> = Vec::with_capacity(relevant.len().saturating_mul(2));
    for &(rl0, rl1, rt0, rt1) in &relevant {
        let j0 = ts.binary_search(&rt0).expect("rect low present");
        let j1 = ts.binary_search(&rt1).expect("rect high present");
        events.push((rl0, 1, j0, j1));
        events.push((rl1, -1, j0, j1));
    }
    // Process rectangle additions (+1) before removals (-1) at equal
    // coordinates so abutting rectangles leave no synthetic zero-cover gap.
    events.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
    let m = ts.len() - 1;
    let mut gap_tree = WireGapTree::new(m);
    let mut sweep = WireSweepIndex::new(m, on.len());
    let mut canonical: Vec<(usize, usize, usize)> = Vec::new();
    let mut batch_ranges: Vec<(usize, usize, usize)> = Vec::new();
    let (mut ev_idx, mut sec_idx) = (0usize, 0usize);
    while sec_idx < on.len() {
        let at_l = on[sec_idx].1;
        while ev_idx < events.len() && events[ev_idx].0 < at_l {
            let (pos, delta, j0, j1) = events[ev_idx];
            gap_tree.update(1, 0, m, j0, j1, delta, pos);
            ev_idx += 1;
        }
        let batch_start = sec_idx;
        while sec_idx < on.len() && on[sec_idx].1 == at_l {
            sec_idx += 1;
        }
        let mut cur_hi = i64::MIN;
        let mut cur_rep = 0usize;
        for &(section, _, low_i, high_i) in &on[batch_start..sec_idx] {
            if low_i < cur_hi {
                sets.union(section, cur_rep);
                if high_i > cur_hi {
                    cur_hi = high_i;
                }
            } else {
                cur_hi = high_i;
                cur_rep = section;
            }
        }
        batch_ranges.clear();
        for &(section, _, low_i, high_i) in &on[batch_start..sec_idx] {
            let li = ts.binary_search(&low_i).expect("section low present");
            let hi = ts.binary_search(&high_i).expect("section high present");
            sweep.query_and_union(section, li, hi, &mut gap_tree, sets, &mut canonical);
            batch_ranges.push((section, li, hi));
        }
        for &(section, li, hi) in &batch_ranges {
            sweep.insert_run(section, at_l, li, hi);
        }
        while ev_idx < events.len() && events[ev_idx].0 == at_l {
            let (pos, delta, j0, j1) = events[ev_idx];
            gap_tree.update(1, 0, m, j0, j1, delta, pos);
            ev_idx += 1;
        }
    }
}

/// The rectangle between two cross-sections of a run: from line `first` to
/// line `last` of `axis`, from exact integer `low` to `high` along them.
#[cfg(test)]
struct Strip {
    axis: Axis,
    first: f64,
    last: f64,
    low: i64,
    high: i64,
}

/// Fractional offset in `[0, 1)` for [`LongCoord`]: either an exact reduced
/// rational `rem / den` (`0 <= rem < den`, `1 <= den <= i128::MAX as u128`)
/// from meshed geometry, a positive IEEE-754 `f64` fraction `f ∈ (0.0, 1.0)`,
/// or an exact complement `1.0 - f ∈ (0.0, 1.0)` preserving full precision for
/// negative floats near integers (such as `-2^-54` vs `-2^-55`).
#[derive(Clone, Copy, Debug)]
enum LongFrac {
    Exact { rem: u128, den: u128 },
    FloatBits(u64),
    OneMinusFloatBits(u64),
}

fn cmp_exact_and_float_frac(rem: u128, den: u128, frac_bits: u64) -> std::cmp::Ordering {
    if frac_bits == 0 {
        return rem.cmp(&0);
    }
    if rem == 0 {
        return std::cmp::Ordering::Less;
    }
    let biased = ((frac_bits >> 52) & 0x7ff) as i32;
    // Since `rem >= 1` and `den <= i128::MAX < 2^127`, `rem / den > 2^-127`.
    if biased < 1023 - 127 {
        return std::cmp::Ordering::Greater;
    }
    let exp = biased - 1023;
    let mant = (1u64 << 52) | (frac_bits & ((1u64 << 52) - 1));
    let total_bits = (52 - exp) as u32;
    let mut r = rem;
    for bit_idx in 1..=total_bits {
        let doubled = r << 1;
        let q_bit = u64::from(doubled >= den);
        r = if q_bit != 0 { doubled - den } else { doubled };
        let shift = total_bits - bit_idx;
        let f_bit = if shift < 64 { (mant >> shift) & 1 } else { 0 };
        if q_bit != f_bit {
            return q_bit.cmp(&f_bit);
        }
    }
    if r > 0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// Exact comparison of `f(a)` against `1 - f(b)` for `f(a), f(b) ∈ (0, 1)`,
/// i.e. `f(a) + f(b) <=> 1`. When one operand lies in `(0.5, 1.0)`, `1.0 - big`
/// is exact in IEEE-754 `f64` by Sterbenz's lemma.
fn cmp_float_and_one_minus_float(a_bits: u64, b_bits: u64) -> std::cmp::Ordering {
    let half = 0.5_f64.to_bits();
    if a_bits <= half && b_bits <= half {
        if a_bits == half && b_bits == half {
            return std::cmp::Ordering::Equal;
        }
        return std::cmp::Ordering::Less;
    }
    if a_bits >= half && b_bits >= half {
        return std::cmp::Ordering::Greater;
    }
    let (small_bits, big_bits) = if a_bits < b_bits {
        (a_bits, b_bits)
    } else {
        (b_bits, a_bits)
    };
    let complement_bits = (1.0_f64 - f64::from_bits(big_bits)).to_bits();
    small_bits.cmp(&complement_bits)
}

impl PartialEq for LongFrac {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}

impl Eq for LongFrac {}

impl PartialOrd for LongFrac {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LongFrac {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (*self, *other) {
            (Self::Exact { rem: ra, den: da }, Self::Exact { rem: rb, den: db }) => {
                crate::mesh::ExactWorldCoord::cmp_frac(ra, da, rb, db)
            }
            (Self::FloatBits(a), Self::FloatBits(b)) => a.cmp(&b),
            (Self::OneMinusFloatBits(a), Self::OneMinusFloatBits(b)) => b.cmp(&a),
            (Self::Exact { rem, den }, Self::FloatBits(bits)) => {
                cmp_exact_and_float_frac(rem, den, bits)
            }
            (Self::FloatBits(bits), Self::Exact { rem, den }) => {
                cmp_exact_and_float_frac(rem, den, bits).reverse()
            }
            (Self::Exact { rem, den }, Self::OneMinusFloatBits(bits)) => {
                if rem == 0 {
                    std::cmp::Ordering::Less
                } else {
                    cmp_exact_and_float_frac(den - rem, den, bits).reverse()
                }
            }
            (Self::OneMinusFloatBits(bits), Self::Exact { rem, den }) => {
                if rem == 0 {
                    std::cmp::Ordering::Greater
                } else {
                    cmp_exact_and_float_frac(den - rem, den, bits)
                }
            }
            (Self::FloatBits(a), Self::OneMinusFloatBits(b)) => cmp_float_and_one_minus_float(a, b),
            (Self::OneMinusFloatBits(a), Self::FloatBits(b)) => {
                cmp_float_and_one_minus_float(b, a).reverse()
            }
        }
    }
}

/// Exact totally ordered longitudinal coordinate combining an exact `i128`
/// floor with a non-negative offset in `[0, 1)`, so `Rect` integer edges and
/// meshed section coordinates compare without `f64` precision collapse past
/// `2^53 nm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct LongCoord {
    floor: i128,
    frac: LongFrac,
}

impl LongCoord {
    const MIN: Self = Self {
        floor: i128::MIN,
        frac: LongFrac::Exact { rem: 0, den: 1 },
    };

    const MAX: Self = Self {
        floor: i128::MAX,
        frac: LongFrac::OneMinusFloatBits(1),
    };

    fn from_i64(v: i64) -> Self {
        Self {
            floor: i128::from(v),
            frac: LongFrac::Exact { rem: 0, den: 1 },
        }
    }

    fn from_section(section: &Section, at_f64: f64) -> Self {
        match section.exact_at {
            Some(exact) => Self {
                floor: exact.floor,
                frac: LongFrac::Exact {
                    rem: exact.rem,
                    den: exact.den,
                },
            },
            None => Self::from_f64(at_f64),
        }
    }

    #[cfg(test)]
    fn has_frac(self) -> bool {
        !matches!(self.frac, LongFrac::Exact { rem: 0, .. })
    }

    fn from_f64(v: f64) -> Self {
        if v.is_nan() {
            Self {
                floor: 0,
                frac: LongFrac::Exact { rem: 0, den: 1 },
            }
        } else if v.abs() >= (1u64 << 52) as f64 {
            let clamped = v.clamp((i128::MIN / 2) as f64, (i128::MAX / 2) as f64);
            Self {
                floor: clamped as i128,
                frac: LongFrac::Exact { rem: 0, den: 1 },
            }
        } else if v >= 0.0 {
            let fl = v.floor();
            let frac = v - fl;
            let frac = if frac <= 0.0 {
                LongFrac::Exact { rem: 0, den: 1 }
            } else {
                LongFrac::FloatBits(frac.to_bits())
            };
            Self {
                floor: fl as i128,
                frac,
            }
        } else {
            let u = -v;
            let u_fl = u.floor();
            let neg_frac = u - u_fl;
            if neg_frac <= 0.0 {
                Self {
                    floor: -(u_fl as i128),
                    frac: LongFrac::Exact { rem: 0, den: 1 },
                }
            } else {
                Self {
                    floor: -(u_fl as i128) - 1,
                    frac: LongFrac::OneMinusFloatBits(neg_frac.to_bits()),
                }
            }
        }
    }
}

/// Segment tree over elementary transverse intervals `[ts[j], ts[j + 1]]`
/// maintaining the exact union covered length in `i128` for `O(M log M)`
/// sweep-line strip coverage queries.
#[cfg(test)]
struct CoveredSegTree<'a> {
    ts: &'a [i64],
    count: Vec<i32>,
    covered_len: Vec<i128>,
}

#[cfg(test)]
impl<'a> CoveredSegTree<'a> {
    fn new(ts: &'a [i64]) -> Self {
        let k = ts.len().saturating_sub(1).max(1);
        let cap = k.saturating_mul(4);
        Self {
            ts,
            count: vec![0; cap],
            covered_len: vec![0; cap],
        }
    }

    fn update(&mut self, node: usize, nl: usize, nr: usize, ql: usize, qr: usize, delta: i32) {
        if ql <= nl && nr <= qr {
            self.count[node] += delta;
        } else {
            let mid = nl + (nr - nl) / 2;
            if ql < mid {
                self.update(node * 2, nl, mid, ql, qr, delta);
            }
            if qr > mid {
                self.update(node * 2 + 1, mid, nr, ql, qr, delta);
            }
        }
        self.covered_len[node] = if self.count[node] > 0 {
            i128::from(self.ts[nr]) - i128::from(self.ts[nl])
        } else if nl + 1 == nr {
            0
        } else {
            self.covered_len[node * 2] + self.covered_len[node * 2 + 1]
        };
    }

    fn covered(&self) -> i128 {
        self.covered_len[1]
    }
}

/// worst.py's `_covered`: whether `rects` cover `strip` via an exact
/// `O(M log M)` sweep-line and covered-length segment tree with no `f64`
/// rounding on transverse spans or rectangle edges.
#[cfg(test)]
fn covered(rects: &[Rect], index: &Index, strip: &Strip) -> bool {
    if strip.high <= strip.low {
        return false;
    }
    let l0 = LongCoord::from_f64(strip.first);
    let l1 = LongCoord::from_f64(strip.last);
    if l0 >= l1 {
        return true;
    }
    let l_lo = l0.floor.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    let l_hi = l1
        .floor
        .saturating_add(if l1.has_frac() { 2 } else { 1 })
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    let query = match strip.axis {
        Axis::X => Rect {
            x0: l_lo,
            y0: strip.low,
            x1: l_hi,
            y1: strip.high,
        },
        Axis::Y => Rect {
            x0: strip.low,
            y0: l_lo,
            x1: strip.high,
            y1: l_hi,
        },
    };
    let near = index.near(&query);
    let clipped: Vec<(LongCoord, i64, LongCoord, i64)> = (near.into_iter())
        .map(|k| rects[k])
        .filter_map(|r| {
            let (rl0, rl1, rt0, rt1) = match strip.axis {
                Axis::X => (
                    LongCoord::from_i64(r.x0),
                    LongCoord::from_i64(r.x1),
                    r.y0,
                    r.y1,
                ),
                Axis::Y => (
                    LongCoord::from_i64(r.y0),
                    LongCoord::from_i64(r.y1),
                    r.x0,
                    r.x1,
                ),
            };
            if rl0 < l1 && l0 < rl1 && rt0 < strip.high && strip.low < rt1 {
                Some((
                    rl0.max(l0),
                    rt0.max(strip.low),
                    rl1.min(l1),
                    rt1.min(strip.high),
                ))
            } else {
                None
            }
        })
        .collect();
    if clipped.is_empty() {
        return false;
    }
    if clipped
        .iter()
        .any(|c| c.0 <= l0 && l1 <= c.2 && c.1 <= strip.low && strip.high <= c.3)
    {
        return true;
    }
    let mut ts: Vec<i64> = Vec::with_capacity(clipped.len().saturating_mul(2) + 2);
    ts.push(strip.low);
    ts.push(strip.high);
    for c in &clipped {
        ts.push(c.1);
        ts.push(c.3);
    }
    ts.sort_unstable();
    ts.dedup();
    let k = ts.len() - 1;
    let target_t = i128::from(strip.high) - i128::from(strip.low);
    let mut events: Vec<(LongCoord, i32, usize, usize)> =
        Vec::with_capacity(clipped.len().saturating_mul(2));
    for &(rl0, rt0, rl1, rt1) in &clipped {
        let j0 = ts.binary_search(&rt0).expect("transverse lo present");
        let j1 = ts.binary_search(&rt1).expect("transverse hi present");
        events.push((rl0, 1, j0, j1));
        events.push((rl1, -1, j0, j1));
    }
    events.sort_unstable_by_key(|e| e.0);
    let mut tree = CoveredSegTree::new(&ts);
    let mut prev_pos = l0;
    let mut i = 0usize;
    while i < events.len() {
        let pos = events[i].0;
        if pos > prev_pos && tree.covered() < target_t {
            return false;
        }
        while i < events.len() && events[i].0 == pos {
            let (_, delta, j0, j1) = events[i];
            tree.update(1, 0, k, j0, j1, delta);
            i += 1;
        }
        prev_pos = pos;
    }
    prev_pos >= l1
}

/// A net's places, as its report names them.
struct Report<'a> {
    network: &'a Network,
    worst: &'a Worst,
    drawn: &'a Drawn<'a>,
    states: &'a [State<'a>],
}

impl Report<'_> {
    /// The state or activity, the set of resistances, the exit and the
    /// figure of `by`.
    fn named_by(&self, by: i64) -> (&State<'_>, &'static str, &str, &'static str) {
        let (at, resistances, exit, figure) = &self.worst.by[by as usize];
        (
            &self.states[*at],
            resistances,
            exit.as_str(),
            FIGURE_NAMES[*figure],
        )
    }

    /// The common direct level-1 holder across every cross-section in `run`,
    /// or `("", "")` if any section belongs to the parent or to a different
    /// instance / child net.
    fn run_holder(&self, run: &[usize]) -> (String, String) {
        let mut found: Option<(String, String)> = None;
        for &sec_idx in run {
            let h = self.drawn.holder(&self.network.sections[sec_idx]);
            if h.0.is_empty() {
                return Default::default();
            }
            match &found {
                None => found = Some(h),
                Some(first) if *first == h => {}
                Some(_) => return Default::default(),
            }
        }
        found.unwrap_or_default()
    }

    /// worst.py's `_section`: cross-section `k` named, by its own display
    /// figures, with what was judged at cross-section `judged` and provenance
    /// derived from `run` (every over-limit section of the straight run, or
    /// `[judged]` for a non-over worst). `local_shapes` and `local_span` are
    /// recorded only when `record_atoms` is true (`LayerCurrent.over`); inverse
    /// transform validation still clears `instance` and `instance_net` on both
    /// `worst` and `over` when a child transform is missing or uninvertible.
    fn section(
        &self,
        k: usize,
        judged: usize,
        run: &[usize],
        zero: f64,
        record_atoms: bool,
    ) -> WireCurrent {
        let store = &self.worst.section;
        let named_section = &self.network.sections[k];
        let judged_section = &self.network.sections[judged];
        let (value, limit, by) = naming(store, k, zero);
        let (at, resistances, exit, figure) = self.named_by(by);
        let (_, _, _, judged_figure) = self.named_by(store.by[judged]);
        let (x, y) = named_section.middle();
        let named_crossed = self.drawn.crossed(named_section);
        let judged_crossed = if judged == k {
            named_crossed.clone()
        } else {
            self.drawn.crossed(judged_section)
        };
        let (mut instance, mut instance_net) = self.run_holder(run);
        let (local_shapes, local_span, transform) = if record_atoms {
            self.drawn.resolve_section_atoms(
                &judged_crossed,
                judged_section.span(),
                judged_section.exact_at,
                &mut instance,
                &mut instance_net,
            )
        } else {
            if !instance.is_empty() {
                let _ = self.drawn.resolve_section_atoms(
                    &judged_crossed,
                    judged_section.span(),
                    judged_section.exact_at,
                    &mut instance,
                    &mut instance_net,
                );
            }
            (Vec::new(), None, None)
        };
        let mut wire = WireCurrent {
            value_ma: value,
            limit_ma: limit,
            ratio: ratio(value, limit),
            figure: figure.to_string(),
            width_um: named_section.length() / 1000.0,
            x_um: x / 1000.0,
            y_um: y / 1000.0,
            state: at.state().to_string(),
            condition: at.condition().to_string(),
            resistances: resistances.to_string(),
            exit: exit.to_string(),
            shapes: named_crossed.iter().map(|r| r.to_string()).collect(),
            local_shapes,
            local_span: local_span.into(),
            transform: transform.into(),
            instance,
            instance_net,
            judged_figure: (judged_figure != figure).then(|| judged_figure.to_string()),
            ..Default::default()
        };
        judge(&mut wire, store.value[judged], store.limit[judged]);
        wire
    }

    /// worst.py's `_cut`: cut `k` named, by its own display figures, with what
    /// was judged at cut `judged` and provenance derived from `judged`.
    /// `local_shapes` is recorded only when `record_atoms` is true
    /// (`LayerCurrent.over`).
    fn cut(&self, k: usize, judged: usize, zero: f64, record_atoms: bool) -> WireCurrent {
        let store = &self.worst.cut;
        let named_cut = &self.network.cuts[k];
        let judged_cut = &self.network.cuts[judged];
        let (value, limit, by) = naming(store, k, zero);
        let (at, resistances, exit, figure) = self.named_by(by);
        let (_, _, _, judged_figure) = self.named_by(store.by[judged]);
        let named_rects: Vec<Rect> = named_cut
            .shapes
            .iter()
            .map(|&idx| self.drawn.shape_rect(idx))
            .collect();
        let judged_rects: Vec<Rect> = if judged == k {
            named_rects.clone()
        } else {
            judged_cut
                .shapes
                .iter()
                .map(|&idx| self.drawn.shape_rect(idx))
                .collect()
        };
        let (mut instance, mut instance_net) = self.drawn.cut_holder(judged_cut.shapes.as_slice());
        let (local_shapes, transform) = if record_atoms {
            self.drawn
                .resolve_rects(&judged_rects, &mut instance, &mut instance_net)
        } else {
            if !instance.is_empty() {
                let _ = self
                    .drawn
                    .resolve_rects(&judged_rects, &mut instance, &mut instance_net);
            }
            (Vec::new(), None)
        };
        let mut wire = WireCurrent {
            value_ma: value,
            limit_ma: limit,
            ratio: ratio(value, limit),
            figure: figure.to_string(),
            cuts: named_cut.shapes.len() as i32,
            below: named_cut.below.clone(),
            x_um: named_cut.x_nm / 1000.0,
            y_um: named_cut.y_nm / 1000.0,
            state: at.state().to_string(),
            condition: at.condition().to_string(),
            resistances: resistances.to_string(),
            exit: exit.to_string(),
            shapes: named_rects.iter().map(|r| r.to_string()).collect(),
            local_shapes,
            transform: transform.into(),
            instance,
            instance_net,
            judged_figure: (judged_figure != figure).then(|| judged_figure.to_string()),
            ..Default::default()
        };
        judge(&mut wire, store.value[judged], store.limit[judged]);
        wire
    }
}

fn proto_transform(t: &Transform) -> PlacementTransform {
    PlacementTransform {
        x: t.x,
        y: t.y,
        rotation: t.rotation,
        mirror: t.mirror,
        ..Default::default()
    }
}

fn canonical_proto_rects(rects: &[Rect]) -> Vec<ProtoRect> {
    let mut local: Vec<Rect> = rects.to_vec();
    local.sort_unstable();
    local.dedup();
    local
        .into_iter()
        .map(|r| ProtoRect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
fn span_proto(span: Span) -> CrossSectionSpan {
    span_proto_exact(span, None)
}

fn exact_proto_fields(exact: crate::mesh::ExactWorldCoord) -> Option<(i64, u64, u64, f64)> {
    let c = exact.canonical()?;
    let floor = i64::try_from(c.floor).ok()?;
    let rem = u64::try_from(c.rem).ok()?;
    let den = u64::try_from(c.den).ok()?;
    let at_nm = c.to_f64();
    if !at_nm.is_finite() {
        return None;
    }
    Some((floor, rem, den, at_nm))
}

fn span_proto_exact(
    span: Span,
    exact_at: Option<crate::mesh::ExactWorldCoord>,
) -> CrossSectionSpan {
    match span {
        Span::Axis {
            axis,
            at,
            low,
            high,
        } => {
            if let Some((at_floor_nm, at_rem, at_den, at_nm)) =
                exact_at.and_then(exact_proto_fields)
            {
                CrossSectionSpan {
                    axis: axis.name().to_string(),
                    at_nm,
                    low_nm: low,
                    high_nm: high,
                    at_floor_nm,
                    at_rem,
                    at_den,
                    ..Default::default()
                }
            } else {
                CrossSectionSpan {
                    axis: axis.name().to_string(),
                    at_nm: if at == 0.0 { 0.0 } else { at },
                    low_nm: low,
                    high_nm: high,
                    ..Default::default()
                }
            }
        }
        Span::Diagonal { x0, y0, x1, y1 } => {
            let ((cx0, cy0), (cx1, cy1)) = if (x0, y0) <= (x1, y1) {
                ((x0, y0), (x1, y1))
            } else {
                ((x1, y1), (x0, y0))
            };
            CrossSectionSpan {
                axis: "diagonal".to_string(),
                x0_nm: cx0,
                y0_nm: cy0,
                x1_nm: cx1,
                y1_nm: cy1,
                ..Default::default()
            }
        }
    }
}

#[cfg(test)]
fn transform_span(span: Span, inv: &Transform) -> Option<CrossSectionSpan> {
    transform_span_exact(span, None, inv)
}

fn transform_exact_axis(
    axis: Axis,
    exact: crate::mesh::ExactWorldCoord,
    inv: &Transform,
) -> Option<(Axis, crate::mesh::ExactWorldCoord)> {
    match axis {
        Axis::X => match inv.rotation {
            0 => Some((Axis::X, exact.checked_add_i64(inv.x)?)),
            90 => Some((Axis::Y, exact.checked_add_i64(inv.y)?)),
            180 => Some((Axis::X, exact.checked_neg()?.checked_add_i64(inv.x)?)),
            270 => Some((Axis::Y, exact.checked_neg()?.checked_add_i64(inv.y)?)),
            _ => None,
        },
        Axis::Y => {
            let my = if inv.mirror {
                exact.checked_neg()?
            } else {
                exact.canonical()?
            };
            match inv.rotation {
                0 => Some((Axis::Y, my.checked_add_i64(inv.y)?)),
                90 => Some((Axis::X, my.checked_neg()?.checked_add_i64(inv.x)?)),
                180 => Some((Axis::Y, my.checked_neg()?.checked_add_i64(inv.y)?)),
                270 => Some((Axis::X, my.checked_add_i64(inv.x)?)),
                _ => None,
            }
        }
    }
}

fn transform_span_exact(
    span: Span,
    exact_at: Option<crate::mesh::ExactWorldCoord>,
    inv: &Transform,
) -> Option<CrossSectionSpan> {
    match span {
        Span::Axis {
            axis,
            at,
            low,
            high,
        } => {
            let (low_nm, high_nm) = match axis {
                Axis::X => {
                    let (ax, ay) = inv.checked_point(0, low)?;
                    let (bx, by) = inv.checked_point(0, high)?;
                    match inv.rotation {
                        0 | 180 => (ay.min(by), ay.max(by)),
                        90 | 270 => (ax.min(bx), ax.max(bx)),
                        _ => return None,
                    }
                }
                Axis::Y => {
                    let (ax, ay) = inv.checked_point(low, 0)?;
                    let (bx, by) = inv.checked_point(high, 0)?;
                    match inv.rotation {
                        0 | 180 => (ax.min(bx), ax.max(bx)),
                        90 | 270 => (ay.min(by), ay.max(by)),
                        _ => return None,
                    }
                }
            };
            if let Some(exact) = exact_at {
                let (out_axis, out_exact) = transform_exact_axis(axis, exact, inv)?;
                let (at_floor_nm, at_rem, at_den, at_nm) = exact_proto_fields(out_exact)?;
                return Some(CrossSectionSpan {
                    axis: out_axis.name().to_string(),
                    at_nm,
                    low_nm,
                    high_nm,
                    at_floor_nm,
                    at_rem,
                    at_den,
                    ..Default::default()
                });
            }
            let (out_axis, at_nm) = match axis {
                Axis::X => match inv.rotation {
                    0 => (Axis::X, at + inv.x as f64),
                    90 => (Axis::Y, at + inv.y as f64),
                    180 => (Axis::X, -at + inv.x as f64),
                    270 => (Axis::Y, -at + inv.y as f64),
                    _ => return None,
                },
                Axis::Y => {
                    let my = if inv.mirror { -at } else { at };
                    match inv.rotation {
                        0 => (Axis::Y, my + inv.y as f64),
                        90 => (Axis::X, -my + inv.x as f64),
                        180 => (Axis::Y, -my + inv.y as f64),
                        270 => (Axis::X, my + inv.x as f64),
                        _ => return None,
                    }
                }
            };
            if !at_nm.is_finite() {
                return None;
            }
            Some(CrossSectionSpan {
                axis: out_axis.name().to_string(),
                at_nm: if at_nm == 0.0 { 0.0 } else { at_nm },
                low_nm,
                high_nm,
                ..Default::default()
            })
        }
        Span::Diagonal { x0, y0, x1, y1 } => {
            let (ax, ay) = inv.checked_point(x0, y0)?;
            let (bx, by) = inv.checked_point(x1, y1)?;
            Some(span_proto_exact(
                Span::Diagonal {
                    x0: ax,
                    y0: ay,
                    x1: bx,
                    y1: by,
                },
                None,
            ))
        }
    }
}

impl Drawn<'_> {
    /// The instance that draws every one of a cut's shapes, by their
    /// indices among the cell's (network.py's `_holder`).
    fn cut_holder(&self, shapes: &[usize]) -> (String, String) {
        let found: HashSet<&(String, String)> = shapes.iter().map(|&k| self.owner(k)).collect();
        only(found)
    }
}

/// `value` against `limit`, 0 where the limit is (worst.py's `value /
/// limit if limit else 0.0`: a NaN limit is no 0).
fn ratio(value: f64, limit: f64) -> f64 {
    if limit != 0.0 { value / limit } else { 0.0 }
}

/// worst.py's `_naming`: the figures that name place `k`, its value, its
/// limit and which of `Worst.by` put it there, of its judged verdict; the
/// judged where none does, or where a figure isn't finite.
fn naming(store: &Store, k: usize, zero: f64) -> (f64, f64, i64) {
    let judged = (store.value[k], store.limit[k], store.by[k]);
    let over = worst::over(store.key[k], store.limit[k]);
    match store.names.named(k, zero, over) {
        Some(Named {
            key,
            value,
            limit,
            by,
        }) if key.is_finite() && store.key[k].is_finite() => (value, limit, by),
        _ => judged,
    }
}

/// worst.py's `_judged`: gives `wire` the judged figures, `value` against
/// `limit`, where its own aren't them, as Python's `!=` of tuples finds:
/// a NaN is never its own.
fn judge(wire: &mut WireCurrent, value: f64, limit: f64) {
    let ratio = ratio(value, limit);
    if !(wire.value_ma == value && wire.limit_ma == limit && wire.ratio == ratio) {
        wire.judged_value_ma = Some(value);
        wire.judged_limit_ma = Some(limit);
        wire.judged_ratio = Some(ratio);
    }
}

#[cfg(test)]
#[path = "measuring_tests.rs"]
mod tests;
