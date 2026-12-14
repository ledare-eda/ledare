// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The figures of a wire's or a cut's current over an activity's period
//! (figures.py's `over_periods`), and what a net carries over a period
//! (`period_carried`), as the Python found them (proposals/done/layout_in_rust.md,
//! step 16g): its time average's size; its average over the direction with
//! the higher peak; its larger direction's average; and its RMS, each exact
//! for a current linear between the transient's times. Its products and
//! sums are its own, in their own order, as the Python's BLAS's were in
//! its: a figure is within Decided 8's tolerance of the Python's
//! (decisions/signoff.md, "The tolerance that a port starts from").
//! Which way a current peaks higher is exact arithmetic's answer, as the
//! Python's was, whatever the products round to (`higher`): a correctly
//! rounded exact sum where the products' rounding leaves it open, and an
//! exact one, in integers, where the roundings tie.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use num_bigint::BigInt;

use crate::worst::{self, Matrix};

/// How many rows' currents `integrated` finds together, each region's
/// currents read once for them all.
const LANES: usize = 4;

/// Sentinel in `row_map` inside [`PreparedResponse::new`] for a row whose
/// finite coefficients are all `0.0`.
const ZERO_ROW: u32 = u32::MAX;

/// How many times' currents [`tile_packed_of`] accumulates together for each
/// lane (128 bytes = one Apple Silicon cache line / four AVX2 YMM registers).
const PACKED_WIDTH: usize = 16;

/// How many figures of a current each row has (figures.py's `FIGURES`).
pub const FIGURES: usize = 4;

/// Relative peak-separation margin for [`over_periods_checked`]: rows whose
/// positive and negative peaks are closer than this fraction of peak magnitude
/// fall back to the ungrouped solve when directional averages differ.
const GROUPED_PEAK_REL_MARGIN: f64 = 1e-5;
/// Scale-based peak-separation margin multiplied by `(row_scale * largest).max(part_l1)`
/// to catch cancellation rows whose peak is much smaller than individual terms.
const GROUPED_PEAK_SCALE_MARGIN: f64 = 1e-10;
/// Relative directional-average difference below which `up` and `down` are
/// treated as symmetric (when `GROUPED_SCALE_LIMIT_RATIO` also holds).
const GROUPED_DIRECTION_DIFF_REL: f64 = 1e-14;
/// Maximum ratio of `max(up, down)` to `bi_limit` treated as a dead stub
/// (when `GROUPED_SCALE_LIMIT_RATIO` also holds).
const GROUPED_DEAD_STUB_REL: f64 = 1e-12;
/// Maximum ratio of `GROUPED_PEAK_SCALE_MARGIN * scale` to `bi_limit` allowed
/// before disabling the dead-stub and symmetric-direction shortcuts so large
/// cancellation cannot mask a limit crossing.
const GROUPED_SCALE_LIMIT_RATIO: f64 = 1e-3;

/// Conservative safety margin for upper-bound row pruning (`100 × TIES`,
/// `100_000 × ROUNDING`): a row is pruned only when every applicable figure's
/// upper bound stays strictly below `(1 - PRUNE_MARGIN)` of the current layer
/// worst, store max value, and limit `1.0`.
const PRUNE_MARGIN: f64 = 1e-4;
/// Conservative scale margin added to grouped upper bounds and subtracted from
/// grouped lower bounds (`100 × GROUPED_PEAK_SCALE_MARGIN`) so solver/readout
/// rounding across grouped regions can never cause a false prune.
const GROUPED_PRUNE_SCALE_MARGIN: f64 = 1e-8;
/// Multiplicative floating-point slack applied to analytical figure upper
/// bounds to absorb integration and summation rounding.
const PRUNE_UB_REL_MARGIN: f64 = 1e-9;
/// Conservative divisor applied when turning an evaluated row's key into a
/// lower bound on `store.key` (absorbs `worst::record`'s `1 + ROUNDING` slack).
const PRUNE_LB_ROUNDING_SLACK: f64 = 1e-7;
/// Pre-filter factor against `worst::NOISE`: layers whose current winner value
/// is at or below `PRUNE_NOISE_FACTOR * NOISE * store_max_val` are not pruned.
const PRUNE_NOISE_FACTOR: f64 = 10.0;
/// Conservative scale margin added to single-node exit superposition upper
/// bounds and subtracted from superposition lower bounds (`100 ×
/// GROUPED_PEAK_SCALE_MARGIN`).
pub(crate) const SUPER_PRUNE_SCALE_MARGIN: f64 = 1e-8;
/// Direct-solve fallback band around limit `1.0` for superposed exits so
/// solver rounding cannot flip an over-limit verdict.
const SUPER_LIMIT_MARGIN: f64 = 1e-5;
/// Direct-solve fallback threshold on surviving superposed rows when
/// `GROUPED_PEAK_SCALE_MARGIN * super_scale > SUPER_CANCEL_REL * max_fig`
/// (catastrophic cancellation losing >4 digits on a winning/reported row).
const SUPER_CANCEL_REL: f64 = 1e-6;
/// Noise-cluster relative tolerance (`0.01 × ROUNDING`) bounding solver-noise
/// `u` windows used to prune dominated exit clusters conservatively.
const SUPER_CLUSTER_REL: f64 = 1e-11;

/// Per-row parameters for certifying grouped bidirectional peak direction in
/// [`over_periods_checked`].
#[derive(Clone, Copy, Debug)]
pub struct PeakCert {
    /// Conservative upper bound on the row's `L1` response across original
    /// regions (`unit * here_count`).
    pub row_scale: f64,
    /// Bidirectional limit of this row (`> 0.0` when finite).
    pub bi_limit: f64,
}

/// Twice a dot product's relative error bound per term, the unit roundoff
/// (figures.py's `_ROUNDING`).
const ROUNDING: f64 = 2.0 * f64::EPSILON;

/// The bounds within which a product's rounding error is a double, of the
/// products and of the factors (figures.py's `_LEAST` and `_MOST`).
const LEAST: f64 = 9.332636185032189e-290; // 2^-960
const MOST: f64 = 3.3479101466775464e299; // 2^995

/// An activity's period: what enters each region, a row each, at each of
/// `times`, between which a current is linear.
#[derive(Clone, Copy, Debug)]
pub struct Period<'a> {
    pub w: Matrix<'a>,
    pub times: &'a [f64],
}

/// What `over_periods` did, for its tests: how many distinct periods it
/// integrated; how many samples within their rounding of nought it summed
/// exactly; and how many rows' peaks it compared from a correctly rounded
/// exact sum, and how many in integers.
#[derive(Debug, Default, PartialEq)]
pub struct Seen {
    pub periods: usize,
    pub accurate: usize,
    pub rounded: usize,
    pub exact: usize,
}

/// The least subnormal, 2^-1074: the most that a product of two doubles
/// loses where it underflows, beyond a relative bound.
const TINY: f64 = 5e-324;

/// NumPy's `maximum` and `minimum`: NaN where either is.
fn maximum(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

fn minimum(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// The weight of each of `times` in the integral, by the trapezoid rule,
/// of a function linear between them (figures.py's `_trapezoid`): each
/// half of the step after it, then half of the step before it.
pub fn trapezoid(times: &[f64]) -> Vec<f64> {
    let mut weights = vec![0.0; times.len()];
    let steps: Vec<f64> = times.windows(2).map(|t| t[1] - t[0]).collect();
    for (i, step) in steps.iter().enumerate() {
        weights[i] += step / 2.0;
    }
    for (i, step) in steps.iter().enumerate() {
        weights[i + 1] += step / 2.0;
    }
    weights
}

/// What a net carries over an activity's period, of what enters its
/// regions at each of `times` (`w`, a row each): its average over the
/// period of the larger of what enters and what leaves, and its most.
pub fn period_carried(times: &[f64], w: Matrix<'_>) -> (f64, f64) {
    let regions = w.rows;
    if regions == 0 {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for k in 0..regions {
                let v = w.values[k * w.columns + t];
                entering += if v > 0.0 { v } else { 0.0 };
                leaving += if v < 0.0 { v } else { 0.0 };
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// What a net carries over an activity's period, of what enters each group of
/// identically-fed regions at each of `times` (`w`, one row per group) weighted
/// by each group's region multiplicity (`multiplicities`).
///
/// Every region in a group carries the exact same signed current at every
/// sample, so weighting `v` by its multiplicity preserves every original
/// region's contribution into `entering` (`v > 0.0`) or `leaving` (`v < 0.0`)
/// without cancelling opposing regions.
pub fn period_carried_weighted(
    times: &[f64],
    w: Matrix<'_>,
    multiplicities: &[usize],
) -> (f64, f64) {
    assert_eq!(
        w.rows,
        multiplicities.len(),
        "multiplicities length must match waveform rows"
    );
    if w.rows == 0 || multiplicities.iter().all(|&m| m == 0) {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for (k, &mult) in multiplicities.iter().enumerate() {
                if mult == 0 {
                    continue;
                }
                let v = w.values[k * w.columns + t];
                if v > 0.0 {
                    entering += (mult as f64) * v;
                } else if v < 0.0 {
                    leaving += (mult as f64) * v;
                }
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// Exact-order equivalent of [`period_carried`] over a compact grouped waveform
/// matrix (`w`, one row per group), iterating `group_of_index` in the original
/// region order so floating-point summation order matches `period_carried`
/// bit-for-bit without materializing repeated rows.
pub fn period_carried_indexed(
    times: &[f64],
    w: Matrix<'_>,
    group_of_index: &[usize],
) -> (f64, f64) {
    if group_of_index.is_empty() {
        return (0.0, 0.0);
    }
    let each: Vec<f64> = (0..w.columns)
        .map(|t| {
            let (mut entering, mut leaving) = (0.0, 0.0);
            for &g in group_of_index {
                let v = w.values[g * w.columns + t];
                entering += if v > 0.0 { v } else { 0.0 };
                leaving += if v < 0.0 { v } else { 0.0 };
            }
            maximum(entering, -leaving)
        })
        .collect();
    let weights = trapezoid(times);
    let total: f64 = each.iter().zip(&weights).map(|(e, w)| e * w).sum();
    let most = each.iter().copied().fold(f64::NEG_INFINITY, maximum);
    (total / (times[times.len() - 1] - times[0]), most)
}

/// Shared lower-bound state for provably bit-exact upper-bound row pruning
/// across all tiles, periods, resistance corners, exits, and components of one
/// net's measurement.
pub(crate) struct PruneBounds {
    /// Strict lower bound on each layer's current maximum `store.key` (`0.0`
    /// before any positive figure; `NaN` disables pruning for that layer).
    pub layer_best_key: Vec<f64>,
    /// Value corresponding to `layer_best_key` for noise-layer pre-filtering.
    pub layer_best_val: Vec<f64>,
    /// Smallest global row index in each layer proven to have `store.key >= 0.0`
    /// (`usize::MAX` if none yet); rows before this index are never pruned when
    /// their upper bound can be positive, preserving exact `by_layer` ordering.
    pub layer_earliest_active: Vec<usize>,
    /// Whether any row of a layer was skipped by pruning.
    pub layer_pruned: Vec<bool>,
    /// Strict lower bound on each global row's own `store.key` (`0.0` before
    /// any positive figure; `NaN` disables over-limit pruning for that row) so
    /// already over-limit rows prune strictly dominated periods/exits below
    /// their own proven key instead of retaining every period above `1.0`.
    pub row_best_key: Vec<f64>,
    /// Strict lower bound on `max_r names.rows[r].largest` for sections (`[0]`)
    /// and cuts (`[1]`); `NaN` disables pruning for that store.
    pub store_max_val: [f64; 2],
}

impl PruneBounds {
    #[cfg(test)]
    pub(crate) fn new(num_layers: usize) -> Self {
        Self::with_rows(num_layers, 0)
    }

    pub(crate) fn with_rows(num_layers: usize, total_rows: usize) -> Self {
        Self {
            layer_best_key: vec![0.0; num_layers],
            layer_best_val: vec![0.0; num_layers],
            layer_earliest_active: vec![usize::MAX; num_layers],
            layer_pruned: vec![false; num_layers],
            row_best_key: vec![0.0; total_rows],
            store_max_val: [0.0; 2],
        }
    }

    /// Updates lower bounds from one evaluated row whose exact (or grouped
    /// raw) figures are `figs` and whose provable ungrouped lower-bound figures
    /// are `lb_figs`.
    pub(crate) fn update_row(
        &mut self,
        global_r: usize,
        lid: usize,
        kind: usize,
        figs: [f64; FIGURES],
        lb_figs: [f64; FIGURES],
        lims: &[f64],
    ) {
        for f in 0..FIGURES {
            let lim = lims[f];
            if lim.is_nan() || lim < 0.0 {
                continue;
            }
            if !figs[f].is_finite() || !lim.is_finite() {
                self.layer_best_key[lid] = f64::NAN;
                self.store_max_val[kind] = f64::NAN;
                if let Some(rk) = self.row_best_key.get_mut(global_r) {
                    *rk = f64::NAN;
                }
                return;
            }
            let v = lb_figs[f];
            if v.is_finite() && self.store_max_val[kind].is_finite() && v > self.store_max_val[kind]
            {
                self.store_max_val[kind] = v;
            }
        }
        let mut best_k = 0.0f64;
        let mut any_pos = false;
        let mut ks = [0.0f64; FIGURES];
        let mut applicable = [false; FIGURES];
        for f in 0..FIGURES {
            let lim = lims[f];
            if !lim.is_finite() || lim < 0.0 {
                continue;
            }
            let v = lb_figs[f];
            if v > 0.0 {
                any_pos = true;
                let k = if lim > 0.0 { v / lim } else { v };
                if !k.is_finite() {
                    self.layer_best_key[lid] = f64::NAN;
                    if let Some(rk) = self.row_best_key.get_mut(global_r) {
                        *rk = f64::NAN;
                    }
                    return;
                }
                ks[f] = k;
                applicable[f] = true;
                if k > best_k {
                    best_k = k;
                }
            }
        }
        if !any_pos {
            return;
        }
        self.layer_earliest_active[lid] = self.layer_earliest_active[lid].min(global_r);
        if best_k <= 0.0 || !self.layer_best_key[lid].is_finite() {
            return;
        }
        let mut min_best_v = f64::INFINITY;
        for f in 0..FIGURES {
            if applicable[f] && ks[f] >= best_k * (1.0 - 1e-6) {
                min_best_v = min_best_v.min(lb_figs[f]);
            }
        }
        let safe_k = best_k / (1.0 + PRUNE_LB_ROUNDING_SLACK);
        if let Some(rk) = self.row_best_key.get_mut(global_r)
            && rk.is_finite()
            && safe_k > *rk
        {
            *rk = safe_k;
        }
        if safe_k > self.layer_best_key[lid] {
            self.layer_best_key[lid] = safe_k;
            self.layer_best_val[lid] = min_best_v;
        } else if safe_k >= self.layer_best_key[lid] * (1.0 - 1e-6) {
            self.layer_best_val[lid] = self.layer_best_val[lid].min(min_best_v);
        }
    }

    /// Updates lower bounds from a row already stored in `worst.section` or
    /// `worst.cut` (e.g. after DC states or ungrouped fallback).
    pub(crate) fn update_from_kept(
        &mut self,
        global_r: usize,
        lid: usize,
        kind: usize,
        key: f64,
        value: f64,
        largest: f64,
    ) {
        if !largest.is_finite() {
            self.store_max_val[kind] = f64::NAN;
        } else if self.store_max_val[kind].is_finite() && largest > self.store_max_val[kind] {
            self.store_max_val[kind] = largest;
        }
        if key.is_nan() || key == f64::INFINITY {
            self.layer_best_key[lid] = f64::NAN;
            if let Some(rk) = self.row_best_key.get_mut(global_r) {
                *rk = f64::NAN;
            }
            return;
        }
        if key < 0.0 {
            return;
        }
        self.layer_earliest_active[lid] = self.layer_earliest_active[lid].min(global_r);
        if !value.is_finite() {
            self.layer_best_key[lid] = f64::NAN;
            if let Some(rk) = self.row_best_key.get_mut(global_r) {
                *rk = f64::NAN;
            }
            return;
        }
        if key > 0.0
            && let Some(rk) = self.row_best_key.get_mut(global_r)
            && rk.is_finite()
            && key > *rk
        {
            *rk = key;
        }
        if !self.layer_best_key[lid].is_finite() || key <= 0.0 {
            return;
        }
        if key > self.layer_best_key[lid] {
            self.layer_best_key[lid] = key;
            self.layer_best_val[lid] = value.abs();
        } else if key >= self.layer_best_key[lid] * (1.0 - 1e-6) {
            self.layer_best_val[lid] = self.layer_best_val[lid].min(value.abs());
        }
    }
}

/// Per-tile metadata supplied to [`PreparedResponse::over_period_pruned`].
pub(crate) struct PruneTileSpec<'a> {
    /// Global row index (`0..n_sec + n_cut`) of local row `0` in this tile.
    pub global_row_start: usize,
    /// Number of section rows at the start of this tile (`0..n_sec_in_tile` are
    /// sections, `n_sec_in_tile..tile_rows` are cuts).
    pub n_sec_in_tile: usize,
    /// Dense layer ID (`0..num_layers`) for each local row in this tile.
    pub row_layer: &'a [u32],
    /// Flat per-row limits (`tile_rows * FIGURES`).
    pub row_limits: &'a [f64],
    /// Present iff region grouping is active: conservative `L1` scale
    /// (`unit * here_count`) for each local row in this tile.
    pub row_scales: Option<&'a [f64]>,
}

/// Result of [`PreparedResponse::over_period_pruned`] for one period.
#[derive(Clone, Debug)]
pub(crate) enum PrunedPeriod {
    /// Period or response was non-finite / ill-formed; dense fallback evaluated
    /// every row (`tile_rows * FIGURES`).
    Dense(Vec<f64>),
    /// Well-formed period; parallel arrays (`36` bytes/row, no struct padding)
    /// holding only the `(local_row, figures)` pairs that survived upper-bound
    /// pruning.
    Sparse {
        rows: Vec<u32>,
        values: Vec<[f64; FIGURES]>,
    },
}

/// Target byte cap (~1 MiB) for a single chunk of packed 4-lane tiles in
/// [`PreparedResponse::eval_unique_subset`], keeping `PackedTiles` `O(1)` in
/// memory regardless of response dimensions.
const PACKED_TILE_CHUNK_BYTES: usize = 1024 * 1024;

/// 4-lane sparsity-packed tiles for a subset (or all) of a
/// [`PreparedResponse`]'s unique non-zero rows.
struct PackedTiles {
    order: Vec<u32>,
    tile_ranges: Vec<usize>,
    tile_regions: Vec<u32>,
    tile_coeffs: Vec<[f64; LANES]>,
}

/// Per-period precomputed time weights and per-region statistics.
struct PeriodPrep {
    times: usize,
    weights: Vec<f64>,
    steps: Vec<f64>,
    thirds: Vec<f64>,
    largest: f64,
    largest_of: Vec<f64>,
    finite: Vec<bool>,
    well_formed: bool,
}

impl PeriodPrep {
    fn of(period: &Period<'_>, regions: usize, response_all_finite: bool) -> Self {
        let times = period.times.len();
        let duration = period.times[times - 1] - period.times[0];
        let steps: Vec<f64> = (period.times.windows(2))
            .map(|t| (t[1] - t[0]) / duration)
            .collect();
        let mut weights = vec![0.0; times];
        for (i, step) in steps.iter().enumerate() {
            weights[i] += step / 2.0;
        }
        for (i, step) in steps.iter().enumerate() {
            weights[i + 1] += step / 2.0;
        }
        let thirds: Vec<f64> = steps.iter().map(|step| step / 3.0).collect();
        let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];
        let largest = period.w.values.iter().map(|v| v.abs()).fold(
            if period.w.values.is_empty() {
                0.0
            } else {
                f64::NEG_INFINITY
            },
            maximum,
        );
        let largest_of: Vec<f64> = (0..regions)
            .map(|region| w_row(region).iter().map(|v| v.abs()).fold(0.0, maximum))
            .collect();
        let finite: Vec<bool> = (0..regions)
            .map(|region| w_row(region).iter().all(|v| v.is_finite()))
            .collect();
        let all_w_finite = finite.iter().all(|&f| f);
        let well_formed = response_all_finite
            && all_w_finite
            && duration.is_finite()
            && duration > 0.0
            && steps.iter().all(|s| s.is_finite() && *s >= 0.0);
        Self {
            times,
            weights,
            steps,
            thirds,
            largest,
            largest_of,
            finite,
            well_formed,
        }
    }
}

/// One surviving `(row, period, exit, figs)` evaluation produced by
/// [`PreparedResponse::eval_superposed_period`] for chronological replay into
/// `Worst`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SuperRecord {
    pub row: u32,
    pub period: u32,
    pub exit: u16,
    pub figs: [f64; FIGURES],
}

/// Inputs to [`PreparedResponse::eval_superposed_period`] for one response tile
/// across a contiguous run of single-node exits.
pub(crate) struct SuperPeriodSpec<'a> {
    pub prune: &'a PruneTileSpec<'a>,
    pub col_total_shares: &'a [f64],
    pub col_share_l1: &'a [f64],
    pub col_group_sizes: &'a [usize],
    pub u_table: &'a [f64],
    pub num_targets: usize,
    pub u_bounds: &'a [(f64, f64)],
    pub exit_target: &'a [Option<usize>],
    pub row_units: &'a [f64],
    pub row_pot_factor: &'a [f64],
    pub bi_limits: &'a [f64],
    pub grouped: bool,
}

/// Outcome of [`PreparedResponse::eval_superposed_period`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SuperPeriodStatus {
    Ok,
    FallbackAll,
    BudgetExceeded,
}

/// Bounded-memory sink populated by
/// [`PreparedResponse::eval_superposed_period`].
pub(crate) struct SuperPeriodSink<'a> {
    pub period: u32,
    pub records: &'a mut Vec<SuperRecord>,
    pub max_records: usize,
    pub uncertain_exits: &'a mut [Vec<u32>],
    pub pending_uncertain_rows: &'a mut HashSet<u32>,
    pub uncertain_count: usize,
    pub max_uncertain: usize,
}

#[derive(Clone, Copy)]
struct BaseRowUb {
    signed_mean: f64,
    ub_up: f64,
    ub_down: f64,
    ub_rms: f64,
    part_l1: f64,
    terms: f64,
    any_active: bool,
}

/// Checks whether row `row_idx` is strictly dominated in value and key by the
/// current `bounds` (every soundness check of [`row_can_prune_with_margin`]
/// EXCEPT `global_r >= layer_earliest_active[lid]`). A row satisfying this
/// predicate can never win its layer, exceed limit `1.0`, or raise
/// `store_max_val`.
fn row_dominated_value_and_key(
    row_idx: usize,
    ub: [f64; FIGURES],
    g_err: f64,
    spec: &PruneTileSpec<'_>,
    bounds: &PruneBounds,
) -> bool {
    if !g_err.is_finite() {
        return false;
    }
    let lid = spec.row_layer[row_idx] as usize;
    let kind = usize::from(row_idx >= spec.n_sec_in_tile);
    let global_r = spec.global_row_start + row_idx;
    let m_val = bounds.store_max_val[kind];
    let l_key = bounds.layer_best_key[lid];
    let l_val = bounds.layer_best_val[lid];
    if !m_val.is_finite()
        || m_val <= 0.0
        || !l_key.is_finite()
        || l_key <= 0.0
        || l_val <= PRUNE_NOISE_FACTOR * worst::NOISE * m_val
    {
        return false;
    }
    let keep_ratio = 1.0 - PRUNE_MARGIN;
    let row_floor = bounds.row_best_key.get(global_r).copied().unwrap_or(0.0);
    if !row_floor.is_finite() {
        return false;
    }
    let over_thresh = keep_ratio * row_floor.max(1.0);
    let m_thresh = keep_ratio * m_val;
    let l_thresh = keep_ratio * l_key;
    let lims = &spec.row_limits[row_idx * FIGURES..(row_idx + 1) * FIGURES];
    for f in 0..FIGURES {
        let lim = lims[f];
        if lim.is_nan() || lim < 0.0 {
            continue;
        }
        if !lim.is_finite() {
            return false;
        }
        let ub_v = ub[f] + g_err;
        if !ub_v.is_finite() || ub_v >= m_thresh {
            return false;
        }
        let ub_k = if lim > 0.0 { ub_v / lim } else { ub_v };
        if !ub_k.is_finite() || (lim > 0.0 && ub_k >= over_thresh) || ub_k >= l_thresh {
            return false;
        }
    }
    true
}

fn row_can_prune_with_margin(
    row_idx: usize,
    ub: [f64; FIGURES],
    g_err: f64,
    inactive: bool,
    spec: &PruneTileSpec<'_>,
    bounds: &PruneBounds,
) -> bool {
    if !g_err.is_finite() {
        return false;
    }
    if inactive && g_err == 0.0 {
        return true;
    }
    let lid = spec.row_layer[row_idx] as usize;
    let global_r = spec.global_row_start + row_idx;
    if global_r < bounds.layer_earliest_active[lid] {
        return false;
    }
    row_dominated_value_and_key(row_idx, ub, g_err, spec, bounds)
}

#[allow(clippy::too_many_arguments)]
fn is_superposed_uncertain(
    figs: [f64; FIGURES],
    s: Sums,
    peak_scale: f64,
    cancel_scale: f64,
    pot_err: f64,
    noise_floor: f64,
    dominated: bool,
    lims: &[f64],
    bi_limit: f64,
    grouped: bool,
    check_super: bool,
) -> bool {
    if !figs.iter().all(|v| v.is_finite())
        || !s.top.is_finite()
        || !s.bottom.is_finite()
        || !s.up.is_finite()
        || !s.down.is_finite()
        || !peak_scale.is_finite()
        || !cancel_scale.is_finite()
        || !pot_err.is_finite()
    {
        return true;
    }
    if !check_super && !grouped {
        return false;
    }
    let eff_peak_scale = if check_super {
        peak_scale + pot_err / GROUPED_PEAK_SCALE_MARGIN
    } else {
        peak_scale
    };
    if !eff_peak_scale.is_finite() {
        return true;
    }
    if bi_limit.is_finite()
        && bi_limit > 0.0
        && is_grouped_peak_uncertain(
            s.top,
            s.bottom,
            s.up,
            s.down,
            PeakCert {
                row_scale: 0.0,
                bi_limit,
            },
            eff_peak_scale,
            1.0,
        )
    {
        return true;
    }
    if !check_super {
        return false;
    }
    let mut max_fig = 0.0f64;
    let mut min_pos_lim = f64::INFINITY;
    for f in 0..FIGURES {
        let lim = lims[f];
        if lim.is_nan() || lim < 0.0 {
            continue;
        }
        if !lim.is_finite() {
            return true;
        }
        let v = figs[f];
        if v > max_fig {
            max_fig = v;
        }
        if lim > 0.0 {
            min_pos_lim = min_pos_lim.min(lim);
            let key = v / lim;
            let err_k =
                SUPER_LIMIT_MARGIN.max((SUPER_PRUNE_SCALE_MARGIN * cancel_scale + pot_err) / lim);
            if !key.is_finite() || !err_k.is_finite() || (key - 1.0).abs() <= err_k {
                return true;
            }
        }
    }
    // Check base+shift cancellation unconditionally; apply potential-subtraction
    // relative cancellation only on rows that are neither strictly dominated in
    // key/value nor deep inside the net's `NOISE` floor (limit crossings and
    // peak ties are already checked above unconditionally).
    let base_cancel_err = GROUPED_PEAK_SCALE_MARGIN * cancel_scale;
    let below_noise =
        noise_floor.is_finite() && noise_floor > 0.0 && max_fig + pot_err < 0.1 * noise_floor;
    let eff_pot_err = if dominated || below_noise {
        0.0
    } else {
        pot_err
    };
    let cancel_err = base_cancel_err + eff_pot_err;
    if !cancel_err.is_finite() {
        return true;
    }
    if max_fig > 0.0 {
        cancel_err > SUPER_CANCEL_REL * max_fig
    } else if min_pos_lim.is_finite() {
        cancel_err > SUPER_CANCEL_REL * min_pos_lim
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
fn tighten_super_bounds(
    r: usize,
    figs: [f64; FIGURES],
    s: Sums,
    super_scale: f64,
    pot_err: f64,
    uncertain: bool,
    exact_zero: bool,
    spec: &PruneTileSpec<'_>,
    bounds: &mut PruneBounds,
) {
    let lb_figs = if exact_zero {
        figs
    } else {
        let g_err = SUPER_PRUNE_SCALE_MARGIN * super_scale + pot_err;
        if !g_err.is_finite() {
            [0.0; FIGURES]
        } else {
            let bi_lb = if uncertain {
                s.up.min(s.down) - g_err
            } else {
                figs[1] - g_err
            };
            [
                (figs[0] - g_err).max(0.0),
                bi_lb.max(0.0),
                (figs[2] - g_err).max(0.0),
                (figs[3] - g_err).max(0.0),
            ]
        }
    };
    let lid = spec.row_layer[r] as usize;
    let kind = usize::from(r >= spec.n_sec_in_tile);
    bounds.update_row(
        spec.global_row_start + r,
        lid,
        kind,
        figs,
        lb_figs,
        &spec.row_limits[r * FIGURES..(r + 1) * FIGURES],
    );
}

/// Per-record key/value metrics matching `worst::record_row` and
/// `Names::add_row`.
#[derive(Clone, Copy)]
struct RecordMetrics {
    non_finite: bool,
    has_finite_applicable: bool,
    rec_max_key: f64,
    chosen_key: f64,
    rec_max_val: f64,
}

fn record_metrics(figs: [f64; FIGURES], lims: &[f64]) -> RecordMetrics {
    let mut non_finite = !figs.iter().all(|v| v.is_finite());
    let mut current = [f64::NEG_INFINITY; FIGURES];
    let mut has_finite_applicable = false;
    let mut rec_max_key = f64::NEG_INFINITY;
    let mut rec_max_val = 0.0f64;
    for f in 0..FIGURES {
        let lim = lims[f];
        if lim.is_nan() || lim < 0.0 {
            continue;
        }
        if !lim.is_finite() {
            non_finite = true;
            continue;
        }
        let v = figs[f];
        let k = if lim > 0.0 { v / lim } else { v };
        current[f] = k;
        if k.is_finite() {
            has_finite_applicable = true;
            if k < 0.0 {
                non_finite = true;
            }
            if k > rec_max_key {
                rec_max_key = k;
            }
            let va = v.abs();
            if va > rec_max_val {
                rec_max_val = va;
            }
        } else {
            non_finite = true;
        }
    }
    let chosen_key = if non_finite || !has_finite_applicable {
        f64::NEG_INFINITY
    } else {
        let grown = 1.0 + worst::ROUNDING;
        let most = rec_max_key;
        let col = (0..FIGURES)
            .find(|&c| current[c] * grown >= most)
            .unwrap_or(0);
        if figs[col] > 0.0 && current[col].is_finite() && current[col] > 0.0 {
            current[col]
        } else {
            f64::NEG_INFINITY
        }
    };
    RecordMetrics {
        non_finite,
        has_finite_applicable,
        rec_max_key,
        chosen_key,
        rec_max_val,
    }
}

#[cfg(test)]
thread_local! {
    /// Peak allocated scratch bytes observed in the most recent
    /// `compact_super_records` call (for budget regression tests).
    static LAST_COMPACT_SCRATCH_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn last_compact_scratch_bytes() -> usize {
    LAST_COMPACT_SCRATCH_BYTES.with(std::cell::Cell::get)
}

/// Compacts buffered `SuperRecord`s in place without changing any final
/// `Worst` / `Names` outcome:
///
/// 1. Sorts records into replay order `(row, exit, period)`. Any row present in
///    `pending_uncertain_rows` (rows with deferred uncertified periods not yet
///    replayed into `records`) is preserved verbatim without dropping records so
///    deferred refinements can never bridge a gap opened during compaction;
/// 2. Drops records on complete rows now strictly dominated by the monotonically
///    tightened global `bounds` (`row_can_prune_with_margin`), while keeping any
///    prunable record bridged within `2 * ROUNDING` of a surviving record on the
///    same row plus each surviving row's first finite and largest-value record;
/// 3. Within each surviving contiguous `(row, exit)` group, drops obsolete
///    quieter periods ONLY strictly below a clean `> 2 * ROUNDING` key gap
///    beneath the `1e-5` (`10 × TIES`) `Names::band` floor, while always
///    retaining the first finite record (`Names::first`), the `max_val` record
///    (`Names::largest`), and any non-finite record. Because every dropped
///    record lies strictly below a `> 2 * ROUNDING` gap beneath the high set,
///    sequential `Worst::record_row` `ROUNDING` staircases are preserved
///    bit-for-bit across any initial state and any number of compactions.
pub(crate) fn compact_super_records(
    records: &mut Vec<SuperRecord>,
    spec: &PruneTileSpec<'_>,
    bounds: &mut PruneBounds,
    pending_uncertain_rows: Option<&HashSet<u32>>,
) {
    if records.is_empty() {
        return;
    }
    records.sort_unstable_by_key(|rec| (rec.row, rec.exit, rec.period));
    let mut write = 0usize;
    let mut metrics_buf: Vec<RecordMetrics> = Vec::new();
    let mut keep_a: Vec<bool> = Vec::new();
    let mut keep_b: Vec<bool> = Vec::new();
    let mut order_buf: Vec<(f64, usize)> = Vec::new();
    let mut survivors: Vec<usize> = Vec::new();
    let gap_factor = 1.0 + 2.0 * worst::ROUNDING;

    let mut r0 = 0usize;
    while r0 < records.len() {
        let row_id = records[r0].row;
        let mut r1 = r0 + 1;
        while r1 < records.len() && records[r1].row == row_id {
            r1 += 1;
        }
        if pending_uncertain_rows.is_some_and(|pending| pending.contains(&row_id)) {
            for idx in r0..r1 {
                records[write] = records[idx];
                write += 1;
            }
            r0 = r1;
            continue;
        }
        let r = row_id as usize;
        let lid = spec.row_layer[r] as usize;
        let lims = &spec.row_limits[r * FIGURES..(r + 1) * FIGURES];
        let row_len = r1 - r0;

        metrics_buf.clear();
        keep_a.clear();
        if metrics_buf.capacity() < row_len {
            metrics_buf.reserve_exact(row_len);
        }
        if keep_a.capacity() < row_len {
            keep_a.reserve_exact(row_len);
        }

        let mut any_kept_a = false;
        let mut any_prunable_a = false;
        let mut min_kept_chosen = f64::INFINITY;
        let mut row_first_finite: Option<usize> = None;
        let mut row_max_val = -1.0f64;
        let mut row_max_val_idx: Option<usize> = None;

        for local in 0..row_len {
            let rec = records[r0 + local];
            let m = record_metrics(rec.figs, lims);
            if row_first_finite.is_none() && m.has_finite_applicable {
                row_first_finite = Some(local);
            }
            if m.has_finite_applicable && m.rec_max_val > row_max_val {
                row_max_val = m.rec_max_val;
                row_max_val_idx = Some(local);
            }
            let prunable =
                !m.non_finite && row_can_prune_with_margin(r, rec.figs, 0.0, false, spec, bounds);
            if prunable {
                any_prunable_a = true;
                keep_a.push(false);
            } else {
                any_kept_a = true;
                keep_a.push(true);
                if m.chosen_key.is_finite() && m.chosen_key > 0.0 && m.chosen_key < min_kept_chosen
                {
                    min_kept_chosen = m.chosen_key;
                }
            }
            metrics_buf.push(m);
        }

        if !any_kept_a {
            bounds.layer_pruned[lid] = true;
            r0 = r1;
            continue;
        }

        if any_prunable_a {
            if !min_kept_chosen.is_finite() {
                keep_a.fill(true);
            } else {
                order_buf.clear();
                if order_buf.capacity() < row_len {
                    order_buf.reserve_exact(row_len);
                }
                for (local, m) in metrics_buf.iter().enumerate() {
                    if !keep_a[local] && m.chosen_key.is_finite() && m.chosen_key > 0.0 {
                        order_buf.push((m.chosen_key, local));
                    }
                }
                order_buf.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
                for &(k, local) in &order_buf {
                    if k * gap_factor >= min_kept_chosen {
                        keep_a[local] = true;
                        min_kept_chosen = min_kept_chosen.min(k);
                    } else {
                        break;
                    }
                }
            }
            if let Some(first_i) = row_first_finite {
                keep_a[first_i] = true;
            }
            if let Some(max_i) = row_max_val_idx {
                keep_a[max_i] = true;
            }
            if keep_a.iter().any(|&k| !k) {
                bounds.layer_pruned[lid] = true;
            }
        }

        let mut local = 0usize;
        while local < row_len {
            let exit_id = records[r0 + local].exit;
            survivors.clear();
            let mut exit_end = local;
            while exit_end < row_len && records[r0 + exit_end].exit == exit_id {
                exit_end += 1;
            }
            let exit_len = exit_end - local;
            if survivors.capacity() < exit_len {
                survivors.reserve_exact(exit_len);
            }
            for (idx, &kept) in keep_a.iter().enumerate().take(exit_end).skip(local) {
                if kept {
                    survivors.push(idx);
                }
            }
            local = exit_end;
            if survivors.is_empty() {
                continue;
            }
            if survivors.len() == 1 {
                records[write] = records[r0 + survivors[0]];
                write += 1;
                continue;
            }
            let mut max_key = f64::NEG_INFINITY;
            let mut max_val = -1.0f64;
            let mut max_val_pos: Option<usize> = None;
            let mut first_finite_pos: Option<usize> = None;
            for (pos, &s_idx) in survivors.iter().enumerate() {
                let m = metrics_buf[s_idx];
                if first_finite_pos.is_none() && m.has_finite_applicable {
                    first_finite_pos = Some(pos);
                }
                if m.has_finite_applicable && m.rec_max_val > max_val {
                    max_val = m.rec_max_val;
                    max_val_pos = Some(pos);
                }
                if m.rec_max_key.is_finite() && m.rec_max_key > max_key {
                    max_key = m.rec_max_key;
                }
            }
            if !max_key.is_finite() || max_key <= 0.0 {
                for &s_idx in &survivors {
                    records[write] = records[r0 + s_idx];
                    write += 1;
                }
                continue;
            }
            let band_floor = max_key * (1.0 - 1e-5);
            keep_b.clear();
            if keep_b.capacity() < survivors.len() {
                keep_b.reserve_exact(survivors.len());
            }
            keep_b.resize(survivors.len(), false);
            let mut min_high_chosen = f64::INFINITY;
            for (pos, &s_idx) in survivors.iter().enumerate() {
                let m = metrics_buf[s_idx];
                if m.non_finite || (m.rec_max_key.is_finite() && m.rec_max_key >= band_floor) {
                    keep_b[pos] = true;
                    if !m.non_finite && m.chosen_key.is_finite() && m.chosen_key > 0.0 {
                        min_high_chosen = min_high_chosen.min(m.chosen_key);
                    }
                }
            }
            if !min_high_chosen.is_finite() {
                for &s_idx in &survivors {
                    records[write] = records[r0 + s_idx];
                    write += 1;
                }
                continue;
            }
            order_buf.clear();
            if order_buf.capacity() < survivors.len() {
                order_buf.reserve_exact(survivors.len());
            }
            for (pos, &s_idx) in survivors.iter().enumerate() {
                if !keep_b[pos] {
                    let m = metrics_buf[s_idx];
                    if m.chosen_key.is_finite() && m.chosen_key > 0.0 {
                        order_buf.push((m.chosen_key, pos));
                    }
                }
            }
            order_buf.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            for &(k, pos) in &order_buf {
                if k * gap_factor >= min_high_chosen {
                    keep_b[pos] = true;
                    min_high_chosen = min_high_chosen.min(k);
                } else {
                    break;
                }
            }
            if let Some(p) = first_finite_pos {
                keep_b[p] = true;
            }
            if let Some(p) = max_val_pos {
                keep_b[p] = true;
            }
            for (pos, &s_idx) in survivors.iter().enumerate() {
                if keep_b[pos] {
                    records[write] = records[r0 + s_idx];
                    write += 1;
                }
            }
        }
        r0 = r1;
    }
    #[cfg(test)]
    {
        let scratch_bytes = metrics_buf
            .capacity()
            .saturating_mul(std::mem::size_of::<RecordMetrics>())
            .saturating_add(
                keep_a
                    .capacity()
                    .saturating_mul(std::mem::size_of::<bool>()),
            )
            .saturating_add(
                keep_b
                    .capacity()
                    .saturating_mul(std::mem::size_of::<bool>()),
            )
            .saturating_add(
                order_buf
                    .capacity()
                    .saturating_mul(std::mem::size_of::<(f64, usize)>()),
            )
            .saturating_add(
                survivors
                    .capacity()
                    .saturating_mul(std::mem::size_of::<usize>()),
            );
        LAST_COMPACT_SCRATCH_BYTES.with(|b| b.set(scratch_bytes));
    }
    records.truncate(write);
}

#[inline]
fn push_super_record(
    sink: &mut SuperPeriodSink<'_>,
    spec: &PruneTileSpec<'_>,
    bounds: &mut PruneBounds,
    r: usize,
    exit: u16,
    figs: [f64; FIGURES],
) -> SuperPeriodStatus {
    if sink.records.len() >= sink.max_records {
        compact_super_records(
            sink.records,
            spec,
            bounds,
            Some(sink.pending_uncertain_rows),
        );
        // Require at least 25% headroom after compaction to avoid O(N^2)
        // repeated compaction thrashing on genuinely dense all-tied inputs.
        if sink.records.len() >= (sink.max_records * 3) / 4 {
            return SuperPeriodStatus::BudgetExceeded;
        }
    }
    sink.records.push(SuperRecord {
        row: r as u32,
        period: sink.period,
        exit,
        figs,
    });
    SuperPeriodStatus::Ok
}

#[inline]
fn push_super_uncertain(sink: &mut SuperPeriodSink<'_>, exit: u16, r: usize) -> SuperPeriodStatus {
    if sink.uncertain_count >= sink.max_uncertain {
        return SuperPeriodStatus::BudgetExceeded;
    }
    sink.uncertain_exits[exit as usize].push(r as u32);
    sink.pending_uncertain_rows.insert(r as u32);
    sink.uncertain_count += 1;
    SuperPeriodStatus::Ok
}

#[allow(clippy::too_many_arguments)]
fn eval_superposed_row(
    r: usize,
    base_wave: &[f64],
    part_l1_0: f64,
    exact_base: Option<(Sums, bool)>,
    w_tot: &[f64],
    w_tot_largest: f64,
    tot_scale: f64,
    period_group_l1: f64,
    period_feed_l1: f64,
    prep: &PeriodPrep,
    eps_scale: f64,
    spec: &SuperPeriodSpec<'_>,
    bounds: &mut PruneBounds,
    sink: &mut SuperPeriodSink<'_>,
    shifted: &mut [f64],
    exit_us: &mut Vec<(f64, u16)>,
) -> SuperPeriodStatus {
    let num_exits = spec.exit_target.len();
    let grouped_base_scale = if spec.grouped {
        (spec.row_units[r] * period_group_l1).max(part_l1_0)
    } else {
        part_l1_0
    };
    let pot_err_r = spec.row_pot_factor[r] * period_feed_l1;
    let lims = &spec.prune.row_limits[r * FIGURES..(r + 1) * FIGURES];
    let bi_limit = spec.bi_limits[r];
    let lid = spec.prune.row_layer[r] as usize;
    let kind = usize::from(r >= spec.prune.n_sec_in_tile);
    let ub_rel = 1.0 + PRUNE_UB_REL_MARGIN;

    let u_at = |e: usize| -> f64 {
        match spec.exit_target[e] {
            None => 0.0,
            Some(d) => {
                let u = spec.u_table[r * spec.num_targets + d];
                if u == 0.0 { 0.0 } else { u }
            }
        }
    };
    let peak_scale_at = |u: f64| -> f64 { grouped_base_scale + u.abs() * tot_scale };
    let cancel_scale_at = |u: f64| -> f64 { part_l1_0 + u.abs() * tot_scale };

    let eval_u = |u: f64, shifted: &mut [f64]| -> ([f64; FIGURES], Sums) {
        if u == 0.0 {
            if let Some((s, higher)) = exact_base {
                let figs = [
                    s.mean.abs(),
                    if higher { s.up } else { s.down },
                    maximum(s.up, s.down),
                    s.rms,
                ];
                return (figs, s);
            }
            let z = Sums {
                mean: 0.0,
                up: 0.0,
                down: 0.0,
                rms: 0.0,
                top: 0.0,
                bottom: 0.0,
            };
            return ([0.0; FIGURES], z);
        }
        for ((dst, &b), &wt) in shifted.iter_mut().zip(base_wave).zip(w_tot) {
            *dst = b + u * wt;
        }
        let s = sums(shifted, &prep.weights, &prep.steps, &prep.thirds);
        let higher = s.top >= -s.bottom;
        let figs = [
            s.mean.abs(),
            if higher { s.up } else { s.down },
            maximum(s.up, s.down),
            s.rms,
        ];
        (figs, s)
    };

    // Emit or flag one exact bit-identical `u` group of exits (`group` holds
    // `(u, exit)` sorted by `exit` ascending, all with the same `u`).
    let emit_exact_group = |group: &[(f64, u16)],
                            figs: [f64; FIGURES],
                            s: Sums,
                            peak_scale: f64,
                            cancel_scale: f64,
                            bounds: &mut PruneBounds,
                            sink: &mut SuperPeriodSink<'_>|
     -> SuperPeriodStatus {
        let any_super = group
            .iter()
            .any(|&(_, e)| spec.exit_target[e as usize].is_some());
        let g_err = if any_super {
            SUPER_PRUNE_SCALE_MARGIN * peak_scale + pot_err_r
        } else if spec.grouped {
            SUPER_PRUNE_SCALE_MARGIN * peak_scale
        } else {
            0.0
        };
        let noise_floor = worst::NOISE * bounds.store_max_val[kind];
        let uni_figs = [figs[0], figs[2], figs[2], figs[3]];
        let dominated = row_dominated_value_and_key(r, uni_figs, g_err, spec.prune, bounds);
        let unc_zero = is_superposed_uncertain(
            figs,
            s,
            peak_scale,
            cancel_scale,
            0.0,
            noise_floor,
            dominated,
            lims,
            bi_limit,
            spec.grouped,
            false,
        );
        let unc_super = if any_super {
            is_superposed_uncertain(
                figs,
                s,
                peak_scale,
                cancel_scale,
                pot_err_r,
                noise_floor,
                dominated,
                lims,
                bi_limit,
                spec.grouped,
                true,
            )
        } else {
            unc_zero
        };
        let any_unc = unc_zero || unc_super;
        // Before peak direction is certified, bound `bi` by `uni` (`figs[2]`)
        // so a near-tied peak whose opposite direction exceeds a limit cannot
        // be pruned away before direct refinement.
        let prune_figs = if any_unc { uni_figs } else { figs };
        let inactive = !any_unc && figs == [0.0; FIGURES];
        if row_can_prune_with_margin(r, prune_figs, g_err, inactive, spec.prune, bounds) {
            bounds.layer_pruned[lid] = true;
            return SuperPeriodStatus::Ok;
        }
        let mut emitted_certified = false;
        for &(_, e) in group {
            let is_super = spec.exit_target[e as usize].is_some();
            let unc = if is_super { unc_super } else { unc_zero };
            if unc {
                let st = push_super_uncertain(sink, e, r);
                if st != SuperPeriodStatus::Ok {
                    return st;
                }
            } else if !emitted_certified {
                // Within an exact bit-identical `u` group, any later certified
                // exit produces bit-identical figures and is a no-op in `Worst`.
                let st = push_super_record(sink, spec.prune, bounds, r, e, figs);
                if st != SuperPeriodStatus::Ok {
                    return st;
                }
                emitted_certified = true;
            }
        }
        SuperPeriodStatus::Ok
    };

    let (raw_u_lo, raw_u_hi) = spec.u_bounds[r];
    let u_lo = if raw_u_lo == 0.0 { 0.0 } else { raw_u_lo };
    let u_hi = if raw_u_hi == 0.0 { 0.0 } else { raw_u_hi };
    if u_lo == u_hi {
        // Every exit has `u == 0.0` (since exit 0 always has `u = 0.0`).
        let (figs, s) = eval_u(0.0, shifted);
        let unc0 = is_superposed_uncertain(
            figs,
            s,
            grouped_base_scale,
            part_l1_0,
            0.0,
            worst::NOISE * bounds.store_max_val[kind],
            false,
            lims,
            bi_limit,
            spec.grouped,
            false,
        );
        tighten_super_bounds(
            r,
            figs,
            s,
            grouped_base_scale,
            0.0,
            unc0,
            !spec.grouped,
            spec.prune,
            bounds,
        );
        exit_us.clear();
        for e in 0..num_exits {
            exit_us.push((0.0, e as u16));
        }
        return emit_exact_group(
            exit_us,
            figs,
            s,
            peak_scale_at(0.0),
            cancel_scale_at(0.0),
            bounds,
            sink,
        );
    }

    // Evaluate the two extreme exits `u_lo` and `u_hi` ONCE and check the exact
    // convexity upper bound across ALL interior exits `u in [u_lo, u_hi]`.
    let (figs_lo, s_lo) = eval_u(u_lo, shifted);
    let pscale_lo = peak_scale_at(u_lo);
    let cscale_lo = cancel_scale_at(u_lo);
    let pot_lo = if u_lo != 0.0 { pot_err_r } else { 0.0 };
    let unc_lo = is_superposed_uncertain(
        figs_lo,
        s_lo,
        pscale_lo,
        cscale_lo,
        pot_lo,
        worst::NOISE * bounds.store_max_val[kind],
        false,
        lims,
        bi_limit,
        spec.grouped,
        u_lo != 0.0,
    );
    tighten_super_bounds(
        r,
        figs_lo,
        s_lo,
        pscale_lo,
        pot_lo,
        unc_lo,
        !spec.grouped && u_lo == 0.0,
        spec.prune,
        bounds,
    );

    let (figs_hi, s_hi) = eval_u(u_hi, shifted);
    let pscale_hi = peak_scale_at(u_hi);
    let cscale_hi = cancel_scale_at(u_hi);
    let pot_hi = if u_hi != 0.0 { pot_err_r } else { 0.0 };
    let unc_hi = is_superposed_uncertain(
        figs_hi,
        s_hi,
        pscale_hi,
        cscale_hi,
        pot_hi,
        worst::NOISE * bounds.store_max_val[kind],
        false,
        lims,
        bi_limit,
        spec.grouped,
        u_hi != 0.0,
    );
    tighten_super_bounds(
        r,
        figs_hi,
        s_hi,
        pscale_hi,
        pot_hi,
        unc_hi,
        !spec.grouped && u_hi == 0.0,
        spec.prune,
        bounds,
    );

    let peak_scale_ub = grouped_base_scale + (-u_lo).max(u_hi) * tot_scale;
    let conv_uni = figs_lo[2].max(figs_hi[2]);
    let conv_abs = eps_scale * peak_scale_ub + SUPER_PRUNE_SCALE_MARGIN * peak_scale_ub + pot_err_r;
    let conv_ub = [
        (figs_lo[0].max(figs_hi[0]) + conv_abs) * ub_rel,
        (conv_uni + conv_abs) * ub_rel,
        (conv_uni + conv_abs) * ub_rel,
        (figs_lo[3].max(figs_hi[3]) + conv_abs) * ub_rel,
    ];
    if row_can_prune_with_margin(r, conv_ub, 0.0, false, spec.prune, bounds) {
        bounds.layer_pruned[lid] = true;
        return SuperPeriodStatus::Ok;
    }

    // Row survives Level-2 convexity pruning: sort exits by `(u, e)` and walk
    // exact / solver-noise clusters.
    exit_us.clear();
    for e in 0..num_exits {
        exit_us.push((u_at(e), e as u16));
    }
    exit_us.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let lookup_or_eval = |u: f64, shifted: &mut [f64]| -> ([f64; FIGURES], Sums) {
        if u.to_bits() == u_lo.to_bits() {
            (figs_lo, s_lo)
        } else if u.to_bits() == u_hi.to_bits() {
            (figs_hi, s_hi)
        } else {
            eval_u(u, shifted)
        }
    };

    let mut c0 = 0usize;
    while c0 < exit_us.len() {
        let u_start = exit_us[c0].0;
        let band_limit = SUPER_CLUSTER_REL * cancel_scale_at(u_start).max(1e-30);
        let mut c1 = c0 + 1;
        while c1 < exit_us.len() && (exit_us[c1].0 - u_start) * w_tot_largest <= band_limit {
            c1 += 1;
        }
        let cluster = &exit_us[c0..c1];
        let u_span = cluster[cluster.len() - 1].0 - u_start;
        if u_span == 0.0 {
            let (figs, s) = lookup_or_eval(u_start, shifted);
            let psc = peak_scale_at(u_start);
            let csc = cancel_scale_at(u_start);
            let pot_u = if u_start != 0.0 { pot_err_r } else { 0.0 };
            let unc = is_superposed_uncertain(
                figs,
                s,
                psc,
                csc,
                pot_u,
                worst::NOISE * bounds.store_max_val[kind],
                false,
                lims,
                bi_limit,
                spec.grouped,
                u_start != 0.0,
            );
            tighten_super_bounds(
                r,
                figs,
                s,
                psc,
                pot_u,
                unc,
                !spec.grouped && u_start == 0.0,
                spec.prune,
                bounds,
            );
            let st = emit_exact_group(cluster, figs, s, psc, csc, bounds, sink);
            if st != SuperPeriodStatus::Ok {
                return st;
            }
            c0 = c1;
            continue;
        }

        // Tiny solver-noise cluster (`u_span > 0.0`): test conservative
        // cluster-wide pruning only; if the cluster survives, evaluate each
        // exact bit-identical `u` sub-group below so `Names` tie-breaking
        // against prior history never drops a distinct higher exit.
        let &(u_first, _) = cluster
            .iter()
            .min_by_key(|&&(_, e)| e)
            .expect("non-empty cluster");
        let (figs, s) = lookup_or_eval(u_first, shifted);
        let cluster_err = u_span * tot_scale;
        let cluster_pscale = peak_scale_at(u_first) + cluster_err;
        let cluster_cscale = cancel_scale_at(u_first) + cluster_err;
        let unc_cluster = is_superposed_uncertain(
            figs,
            s,
            cluster_pscale,
            cluster_cscale,
            pot_err_r,
            worst::NOISE * bounds.store_max_val[kind],
            false,
            lims,
            bi_limit,
            spec.grouped,
            true,
        );
        tighten_super_bounds(
            r,
            figs,
            s,
            cluster_pscale,
            pot_err_r,
            unc_cluster,
            false,
            spec.prune,
            bounds,
        );
        // Cluster-wide conservative upper bound (using `uni + cluster_err` for
        // `bi` so even a peak flip inside the band stays bounded).
        let cluster_ub = [
            figs[0] + cluster_err,
            figs[2] + cluster_err,
            figs[2] + cluster_err,
            figs[3] + cluster_err,
        ];
        if row_can_prune_with_margin(
            r,
            cluster_ub,
            SUPER_PRUNE_SCALE_MARGIN * cluster_pscale + pot_err_r,
            false,
            spec.prune,
            bounds,
        ) {
            bounds.layer_pruned[lid] = true;
            c0 = c1;
            continue;
        }

        // Surviving cluster: evaluate exact bit-identical `u` sub-groups.
        let mut g0 = c0;
        while g0 < c1 {
            let u_val = exit_us[g0].0;
            let mut g1 = g0 + 1;
            while g1 < c1 && exit_us[g1].0.to_bits() == u_val.to_bits() {
                g1 += 1;
            }
            let (g_figs, g_s) = lookup_or_eval(u_val, shifted);
            let psc = peak_scale_at(u_val);
            let csc = cancel_scale_at(u_val);
            let pot_u = if u_val != 0.0 { pot_err_r } else { 0.0 };
            let unc = is_superposed_uncertain(
                g_figs,
                g_s,
                psc,
                csc,
                pot_u,
                worst::NOISE * bounds.store_max_val[kind],
                false,
                lims,
                bi_limit,
                spec.grouped,
                u_val != 0.0,
            );
            tighten_super_bounds(
                r,
                g_figs,
                g_s,
                psc,
                pot_u,
                unc,
                !spec.grouped && u_val == 0.0,
                spec.prune,
                bounds,
            );
            let st = emit_exact_group(&exit_us[g0..g1], g_figs, g_s, psc, csc, bounds, sink);
            if st != SuperPeriodStatus::Ok {
                return st;
            }
            g0 = g1;
        }
        c0 = c1;
    }
    SuperPeriodStatus::Ok
}

/// Precomputed exact-row deduplication and compact CSR sparse storage for a
/// response matrix (`rows × regions`), built once per response tile and reused
/// across every period evaluated against it.
///
/// When every coefficient in `response` is finite and a period's waveforms and
/// timestamps are finite and well-formed, integrating only the unique non-zero
/// rows (grouped by sparsity support and skipping period-inactive regions) and
/// scattering back to all matching rows is bit-for-bit identical to dense
/// per-row integration, including exact [`Seen`] counts and per-row
/// [`PeakCert`] certification. Non-finite responses or periods fall back to
/// dense evaluation.
pub struct PreparedResponse<'a> {
    response: Matrix<'a>,
    all_finite: bool,
    zero_rows: Vec<u32>,
    unique_rows: Vec<u32>,
    unique_counts: Vec<u32>,
    unique_terms: Vec<u32>,
    unique_abs_sum: Vec<f64>,
    group_offsets: Vec<usize>,
    group_rows: Vec<u32>,
    sparse_offsets: Vec<usize>,
    sparse_regions: Vec<u32>,
    sparse_coeffs: Vec<f64>,
}

impl<'a> PreparedResponse<'a> {
    /// Builds a reusable sparse/deduplicated representation of `response`.
    pub fn new(response: Matrix<'a>) -> Self {
        let (rows, regions) = (response.rows, response.columns);
        if rows >= u32::MAX as usize || regions >= u32::MAX as usize {
            return Self {
                response,
                all_finite: false,
                zero_rows: Vec::new(),
                unique_rows: Vec::new(),
                unique_counts: Vec::new(),
                unique_terms: Vec::new(),
                unique_abs_sum: Vec::new(),
                group_offsets: vec![0],
                group_rows: Vec::new(),
                sparse_offsets: vec![0],
                sparse_regions: Vec::new(),
                sparse_coeffs: Vec::new(),
            };
        }
        if rows == 0 || regions == 0 {
            return Self {
                response,
                all_finite: true,
                zero_rows: (0..rows as u32).collect(),
                unique_rows: Vec::new(),
                unique_counts: Vec::new(),
                unique_terms: Vec::new(),
                unique_abs_sum: Vec::new(),
                group_offsets: vec![0],
                group_rows: Vec::new(),
                sparse_offsets: vec![0],
                sparse_regions: Vec::new(),
                sparse_coeffs: Vec::new(),
            };
        }

        let mut total_nnz = 0usize;
        for &c in response.values {
            if !c.is_finite() {
                return Self {
                    response,
                    all_finite: false,
                    zero_rows: Vec::new(),
                    unique_rows: Vec::new(),
                    unique_counts: Vec::new(),
                    unique_terms: Vec::new(),
                    unique_abs_sum: Vec::new(),
                    group_offsets: vec![0],
                    group_rows: Vec::new(),
                    sparse_offsets: vec![0],
                    sparse_regions: Vec::new(),
                    sparse_coeffs: Vec::new(),
                };
            }
            if c != 0.0 {
                total_nnz += 1;
            }
        }

        let mut row_map = vec![ZERO_ROW; rows];
        let mut zero_rows = Vec::new();
        let mut unique_rows: Vec<u32> = Vec::new();
        let mut unique_counts: Vec<u32> = Vec::new();
        let mut unique_terms: Vec<u32> = Vec::new();
        let mut unique_abs_sum: Vec<f64> = Vec::new();

        // Pre-reserve exact `total_nnz` (`unique_nnz <= total_nnz <= rows * regions`)
        // so CSR buffers never double past `12 * regions` bytes/row at peak.
        let mut sparse_offsets: Vec<usize> = vec![0];
        let mut sparse_regions: Vec<u32> = Vec::with_capacity(total_nnz);
        let mut sparse_coeffs: Vec<f64> = Vec::with_capacity(total_nnz);
        let mut by_hash: HashMap<u64, usize> = HashMap::new();
        let mut next_in_bucket: Vec<usize> = Vec::new();
        let mut row_key: Vec<(u32, u64)> = Vec::new();

        for (r, row_map_slot) in row_map.iter_mut().enumerate() {
            let row = &response.values[r * regions..(r + 1) * regions];
            row_key.clear();
            let mut abs_sum = 0.0f64;
            for (col, &c) in row.iter().enumerate() {
                if c != 0.0 {
                    row_key.push((col as u32, c.to_bits()));
                    abs_sum += c.abs();
                }
            }
            if row_key.is_empty() {
                *row_map_slot = ZERO_ROW;
                zero_rows.push(r as u32);
                continue;
            }
            let mut hasher = DefaultHasher::new();
            row_key.hash(&mut hasher);
            let h = hasher.finish();
            let mut matched = None;
            if let Some(&head) = by_hash.get(&h) {
                let mut cur = head;
                while cur != usize::MAX {
                    let s0 = sparse_offsets[cur];
                    let s1 = sparse_offsets[cur + 1];
                    if s1 - s0 == row_key.len()
                        && sparse_regions[s0..s1]
                            .iter()
                            .zip(&sparse_coeffs[s0..s1])
                            .zip(&row_key)
                            .all(|((&reg, &val), &(kreg, kbits))| {
                                reg == kreg && val.to_bits() == kbits
                            })
                    {
                        matched = Some(cur);
                        break;
                    }
                    cur = next_in_bucket[cur];
                }
            }
            if let Some(u) = matched {
                *row_map_slot = u as u32;
                unique_counts[u] += 1;
            } else {
                let u = unique_rows.len();
                unique_rows.push(r as u32);
                unique_counts.push(1);
                unique_terms.push(row_key.len() as u32);
                unique_abs_sum.push(abs_sum);
                for &(col, bits) in &row_key {
                    sparse_regions.push(col);
                    sparse_coeffs.push(f64::from_bits(bits));
                }
                sparse_offsets.push(sparse_regions.len());
                let prev = by_hash.insert(h, u).unwrap_or(usize::MAX);
                next_in_bucket.push(prev);
                *row_map_slot = u as u32;
            }
        }

        let unique_len = unique_rows.len();
        // Release deduplication scratch tables before allocating CSR group
        // scatter buffers so the two never coexist at peak memory.
        drop(by_hash);
        drop(next_in_bucket);
        drop(row_key);

        // CSR mapping from each unique row `u` to all original row indices `r`.
        let mut group_offsets = Vec::with_capacity(unique_len + 1);
        let mut total_nonzero_rows = 0usize;
        group_offsets.push(0);
        for &count in &unique_counts {
            total_nonzero_rows += count as usize;
            group_offsets.push(total_nonzero_rows);
        }
        let mut group_rows = vec![0u32; total_nonzero_rows];
        let mut cursor = group_offsets[..unique_len].to_vec();
        for (r, &u) in row_map.iter().enumerate() {
            if u != ZERO_ROW {
                let slot = &mut cursor[u as usize];
                group_rows[*slot] = r as u32;
                *slot += 1;
            }
        }
        drop(cursor);
        drop(row_map);

        sparse_regions.shrink_to_fit();
        sparse_coeffs.shrink_to_fit();

        Self {
            response,
            all_finite: true,
            zero_rows,
            unique_rows,
            unique_counts,
            unique_terms,
            unique_abs_sum,
            group_offsets,
            group_rows,
            sparse_offsets,
            sparse_regions,
            sparse_coeffs,
        }
    }

    /// Conservative worst-case per-row memory overhead (bytes) of building and
    /// querying a [`PreparedResponse`] over a dense unique `rows × regions`
    /// tile: exact-reserved CSR `sparse_regions` + `sparse_coeffs`
    /// (`12 * regions`), plus per-row metadata, `over_period_pruned` scratch,
    /// and single-period sparse output growth slack (`192` bytes/row).
    pub(crate) fn extra_bytes_per_row(regions_count: usize) -> usize {
        regions_count
            .saturating_mul(std::mem::size_of::<u32>() + std::mem::size_of::<f64>())
            .saturating_add(192)
    }

    /// Allocated heap capacity in bytes held by this [`PreparedResponse`]
    /// (for budget regression tests).
    #[cfg(test)]
    pub(crate) fn allocated_bytes(&self) -> usize {
        self.zero_rows.capacity() * std::mem::size_of::<u32>()
            + self.unique_rows.capacity() * std::mem::size_of::<u32>()
            + self.unique_counts.capacity() * std::mem::size_of::<u32>()
            + self.unique_terms.capacity() * std::mem::size_of::<u32>()
            + self.unique_abs_sum.capacity() * std::mem::size_of::<f64>()
            + self.group_offsets.capacity() * std::mem::size_of::<usize>()
            + self.group_rows.capacity() * std::mem::size_of::<u32>()
            + self.sparse_offsets.capacity() * std::mem::size_of::<usize>()
            + self.sparse_regions.capacity() * std::mem::size_of::<u32>()
            + self.sparse_coeffs.capacity() * std::mem::size_of::<f64>()
    }

    /// Number of unique non-zero rows after exact deduplication (for tests).
    #[cfg(test)]
    pub(crate) fn unique_nonzero_rows(&self) -> usize {
        self.unique_rows.len()
    }

    /// Evaluates `selected` unique row IDs on a well-formed `period` in
    /// bounded-memory chunks of 4-lane sparsity-sorted tiles (each chunk
    /// capped to ~1 MiB regardless of `rows` or `regions`).
    #[allow(clippy::too_many_arguments)]
    fn eval_unique_subset(
        &self,
        selected: &[u32],
        period: &Period<'_>,
        prep: &PeriodPrep,
        currents: &mut [Vec<f64>],
        active: &mut Vec<(usize, [f64; LANES])>,
        seen: &mut Seen,
        mut on_unique: impl FnMut(usize, [f64; FIGURES], f64, f64, f64, f64, f64),
    ) {
        if selected.is_empty() {
            return;
        }
        let per_row = self
            .response
            .columns
            .max(1)
            .saturating_mul(std::mem::size_of::<u32>() + std::mem::size_of::<f64>());
        let chunk_rows = (PACKED_TILE_CHUNK_BYTES / per_row)
            .clamp(LANES, 1024)
            .div_ceil(LANES)
            .saturating_mul(LANES);
        for chunk in selected.chunks(chunk_rows) {
            let tiles = self.pack_tiles(chunk);
            self.eval_packed_tiles(&tiles, period, prep, currents, active, seen, &mut on_unique);
        }
    }

    /// Sorts `selected` unique row IDs by sparsity signature and K-way merges
    /// each `LANES`-wide tile into contiguous `(tile_regions, tile_coeffs)`.
    fn pack_tiles(&self, selected: &[u32]) -> PackedTiles {
        let len = selected.len();
        if len == 0 {
            return PackedTiles {
                order: Vec::new(),
                tile_ranges: vec![0],
                tile_regions: Vec::new(),
                tile_coeffs: Vec::new(),
            };
        }
        let mut order = selected.to_vec();
        if len > LANES {
            order.sort_unstable_by_key(|&u| {
                let s0 = self.sparse_offsets[u as usize];
                let s1 = self.sparse_offsets[u as usize + 1];
                let nnz = s1 - s0;
                let first = self.sparse_regions[s0];
                let last = self.sparse_regions[s1 - 1];
                let second = if nnz > 1 {
                    self.sparse_regions[s0 + 1]
                } else {
                    first
                };
                (nnz, first, last, second, u)
            });
        }
        let tile_count = len.div_ceil(LANES);
        let mut tile_ranges = Vec::with_capacity(tile_count + 1);
        let mut tile_regions = Vec::new();
        let mut tile_coeffs = Vec::new();
        tile_ranges.push(0);
        for first in (0..len).step_by(LANES) {
            let lanes = LANES.min(len - first);
            let mut pos = [0usize; LANES];
            let mut end = [0usize; LANES];
            for lane in 0..lanes {
                let u = order[first + lane] as usize;
                pos[lane] = self.sparse_offsets[u];
                end[lane] = self.sparse_offsets[u + 1];
            }
            loop {
                let mut min_region = u32::MAX;
                for lane in 0..lanes {
                    if pos[lane] < end[lane] {
                        min_region = min_region.min(self.sparse_regions[pos[lane]]);
                    }
                }
                if min_region == u32::MAX {
                    break;
                }
                let mut coeffs = [0.0f64; LANES];
                for lane in 0..lanes {
                    if pos[lane] < end[lane] && self.sparse_regions[pos[lane]] == min_region {
                        coeffs[lane] = self.sparse_coeffs[pos[lane]];
                        pos[lane] += 1;
                    }
                }
                tile_regions.push(min_region);
                tile_coeffs.push(coeffs);
            }
            tile_ranges.push(tile_regions.len());
        }
        PackedTiles {
            order,
            tile_ranges,
            tile_regions,
            tile_coeffs,
        }
    }

    /// Evaluates every unique row in `tiles` on a well-formed `period`,
    /// invoking `on_unique(u, row_figs, top, bottom, up, down, part_l1)` for
    /// each unique row.
    #[allow(clippy::too_many_arguments)]
    fn eval_packed_tiles(
        &self,
        tiles: &PackedTiles,
        period: &Period<'_>,
        prep: &PeriodPrep,
        currents: &mut [Vec<f64>],
        active: &mut Vec<(usize, [f64; LANES])>,
        seen: &mut Seen,
        mut on_unique: impl FnMut(usize, [f64; FIGURES], f64, f64, f64, f64, f64),
    ) {
        let regions = self.response.columns;
        let times = prep.times;
        let row_of = |r: usize| &self.response.values[r * regions..(r + 1) * regions];
        let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];
        let len = tiles.order.len();
        for (tile_idx, first) in (0..len).step_by(LANES).enumerate() {
            let lanes = LANES.min(len - first);
            let t0 = tiles.tile_ranges[tile_idx];
            let t1 = tiles.tile_ranges[tile_idx + 1];
            active.clear();
            for pos in t0..t1 {
                let region = tiles.tile_regions[pos] as usize;
                if prep.largest_of[region] != 0.0 {
                    active.push((region, tiles.tile_coeffs[pos]));
                }
            }
            if active.is_empty() {
                for lane in 0..lanes {
                    let u = tiles.order[first + lane] as usize;
                    on_unique(u, [0.0; FIGURES], 0.0, 0.0, 0.0, 0.0, 0.0);
                }
                continue;
            }
            tile_packed(currents, lanes, active, period.w.values, times);
            for (lane, current) in currents.iter_mut().take(lanes).enumerate() {
                let u = tiles.order[first + lane] as usize;
                let part = row_of(self.unique_rows[u] as usize);
                let terms = self.unique_terms[u] as usize;
                let abs_sum = self.unique_abs_sum[u];
                let mult = self.unique_counts[u] as usize;
                let part_l1: f64 = active
                    .iter()
                    .map(|&(region, c)| {
                        let coeff = c[lane];
                        if coeff != 0.0 {
                            coeff.abs() * prep.largest_of[region]
                        } else {
                            0.0
                        }
                    })
                    .sum();
                let mut local_seen = Seen::default();
                let summed = accurate_with_l1(
                    part,
                    regions,
                    terms,
                    part_l1,
                    &w_row,
                    current,
                    &mut local_seen,
                );
                let Sums {
                    mean,
                    up,
                    down,
                    rms,
                    top,
                    bottom,
                } = sums(current, &prep.weights, &prep.steps, &prep.thirds);
                let higher = if summed {
                    rounded_higher(part, &w_row, current, &mut local_seen)
                } else {
                    higher_with_terms(
                        part,
                        regions,
                        terms,
                        abs_sum,
                        &w_row,
                        current,
                        (top, bottom),
                        prep.largest,
                        &mut local_seen,
                    )
                };
                seen.accurate += local_seen.accurate * mult;
                seen.rounded += local_seen.rounded * mult;
                seen.exact += local_seen.exact * mult;
                let row_figs = [
                    mean.abs(),
                    if higher { up } else { down },
                    maximum(up, down),
                    rms,
                ];
                on_unique(u, row_figs, top, bottom, up, down, part_l1);
            }
        }
    }

    /// Integrates one period using provably bit-exact upper-bound row pruning
    /// against `bounds`, seeding each layer's top upper-bound candidate first
    /// and evaluating only rows that can affect the layer worst, noise floor,
    /// layer ordering, or over-limit set.
    pub(crate) fn over_period_pruned(
        &self,
        period: Period<'_>,
        spec: &PruneTileSpec<'_>,
        bounds: &mut PruneBounds,
        mut certify: Option<(&[Option<PeakCert>], &mut [bool])>,
    ) -> PrunedPeriod {
        let (rows, regions) = (self.response.rows, self.response.columns);
        if rows == 0 {
            return PrunedPeriod::Sparse {
                rows: Vec::new(),
                values: Vec::new(),
            };
        }
        let prep = PeriodPrep::of(&period, regions, self.all_finite);
        if !prep.well_formed {
            let mut seen = Seen::default();
            let figures = integrated_dense_period(
                self.response,
                &period,
                &prep.weights,
                &prep.steps,
                &prep.thirds,
                prep.largest,
                &prep.largest_of,
                &prep.finite,
                &mut seen,
                certify.as_mut().map(|(c, u)| (*c, &mut **u)),
            );
            // When region grouping is active, never tighten lower bounds from
            // an ill-formed period's raw grouped figures (a finite nonmonotonic
            // period could produce an uncertified grouped peak higher than the
            // ungrouped result); still pass `figs` so non-finite results poison
            // pruning cleanly.
            let grouped = spec.row_scales.is_some();
            for r in 0..rows {
                let lid = spec.row_layer[r] as usize;
                let kind = usize::from(r >= spec.n_sec_in_tile);
                let off = r * FIGURES;
                let figs: [f64; FIGURES] = figures[off..off + FIGURES]
                    .try_into()
                    .expect("FIGURES slice");
                let lb_figs = if grouped { [0.0; FIGURES] } else { figs };
                bounds.update_row(
                    spec.global_row_start + r,
                    lid,
                    kind,
                    figs,
                    lb_figs,
                    &spec.row_limits[off..off + FIGURES],
                );
            }
            return PrunedPeriod::Dense(figures);
        }

        let unique_len = self.unique_rows.len();
        if unique_len == 0 {
            for &r in &self.zero_rows {
                let row_idx = r as usize;
                let lid = spec.row_layer[row_idx] as usize;
                bounds.layer_pruned[lid] = true;
                if let Some((peak_certs, uncertain)) = certify.as_mut()
                    && let Some(cert) = peak_certs[row_idx]
                    && is_grouped_peak_uncertain(0.0, 0.0, 0.0, 0.0, cert, 0.0, prep.largest)
                {
                    uncertain[row_idx] = true;
                }
            }
            return PrunedPeriod::Sparse {
                rows: Vec::new(),
                values: Vec::new(),
            };
        }

        // Compute per-region `Sums` ONCE for all active regions in this period.
        let times = prep.times;
        let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];
        let mut reg_sums: Vec<Option<Sums>> = vec![None; regions];
        for (region, slot) in reg_sums.iter_mut().enumerate() {
            if prep.largest_of[region] != 0.0 {
                *slot = Some(sums(
                    w_row(region),
                    &prep.weights,
                    &prep.steps,
                    &prep.thirds,
                ));
            }
        }

        // Pass A: compute conservative per-unique-row upper bounds in O(nnz)
        // and select up to one seed candidate per layer + per store so tight
        // lower bounds exist even on period 0 or a louder period.
        let eps_scale = ((regions + times + 16) as f64 * (16.0 * f64::EPSILON)).max(1e-11);
        let ub_rel = 1.0 + PRUNE_UB_REL_MARGIN;
        let mut u_ubs: Vec<([f64; FIGURES], f64, bool)> = Vec::with_capacity(unique_len);
        let num_layers = bounds.layer_best_key.len();
        let mut seed_layer_u = vec![u32::MAX; num_layers];
        let mut seed_layer_key: Vec<f64> = bounds.layer_best_key.clone();
        let mut seed_val_u = [u32::MAX; 2];
        let mut seed_val = bounds.store_max_val;

        for u in 0..unique_len {
            let s0 = self.sparse_offsets[u];
            let s1 = self.sparse_offsets[u + 1];
            let terms = self.unique_terms[u] as f64;
            let mut signed_mean = 0.0f64;
            let mut ub_up = 0.0f64;
            let mut ub_down = 0.0f64;
            let mut ub_rms = 0.0f64;
            let mut part_l1 = 0.0f64;
            let mut any_active = false;
            for pos in s0..s1 {
                let reg = self.sparse_regions[pos] as usize;
                let Some(rs) = reg_sums[reg] else {
                    continue;
                };
                any_active = true;
                let c = self.sparse_coeffs[pos];
                let ca = c.abs();
                signed_mean += c * rs.mean;
                if c > 0.0 {
                    ub_up += c * rs.up;
                    ub_down += c * rs.down;
                } else {
                    ub_up += ca * rs.down;
                    ub_down += ca * rs.up;
                }
                ub_rms += ca * rs.rms;
                part_l1 += ca * prep.largest_of[reg];
            }
            if !any_active {
                u_ubs.push(([0.0; FIGURES], 0.0, true));
                continue;
            }
            let abs_err = eps_scale * part_l1 + terms * 1e-300;
            let ub_uni = (ub_up.max(ub_down) + abs_err) * ub_rel;
            let ub = [
                (signed_mean.abs() + abs_err) * ub_rel,
                ub_uni,
                ub_uni,
                (ub_rms + abs_err) * ub_rel,
            ];
            u_ubs.push((ub, part_l1, false));

            if !ub.iter().all(|v| v.is_finite()) {
                continue;
            }
            let g0 = self.group_offsets[u];
            let g1 = self.group_offsets[u + 1];
            for &r in &self.group_rows[g0..g1] {
                let row_idx = r as usize;
                let lid = spec.row_layer[row_idx] as usize;
                let kind = usize::from(row_idx >= spec.n_sec_in_tile);
                let lims = &spec.row_limits[row_idx * FIGURES..(row_idx + 1) * FIGURES];
                let mut row_max_k = 0.0f64;
                let mut row_max_v = 0.0f64;
                for f in 0..FIGURES {
                    let lim = lims[f];
                    if !lim.is_finite() || lim < 0.0 {
                        continue;
                    }
                    let v = ub[f];
                    if v > row_max_v {
                        row_max_v = v;
                    }
                    let k = if lim > 0.0 { v / lim } else { v };
                    if k.is_finite() && k > row_max_k {
                        row_max_k = k;
                    }
                }
                if seed_layer_key[lid].is_finite() && row_max_k > seed_layer_key[lid] {
                    seed_layer_key[lid] = row_max_k;
                    seed_layer_u[lid] = u as u32;
                }
                if seed_val[kind].is_finite() && row_max_v > seed_val[kind] {
                    seed_val[kind] = row_max_v;
                    seed_val_u[kind] = u as u32;
                }
            }
        }

        let mut evaluated_u = vec![false; unique_len];
        let mut seed_list: Vec<u32> = Vec::new();
        for &u in seed_layer_u.iter().chain(&seed_val_u) {
            if u != u32::MAX && !evaluated_u[u as usize] {
                evaluated_u[u as usize] = true;
                seed_list.push(u);
            }
        }

        let mut out_row_ids: Vec<u32> = Vec::new();
        let mut out_values: Vec<[f64; FIGURES]> = Vec::new();
        let mut currents = vec![vec![0.0; times]; LANES];
        let mut active: Vec<(usize, [f64; LANES])> = Vec::new();
        let mut seen = Seen::default();

        // Helper closure to record evaluated unique row results, run grouped
        // peak certification, and tighten `bounds` using provable lower bounds.
        let record_unique = |u: usize,
                             row_figs: [f64; FIGURES],
                             top: f64,
                             bottom: f64,
                             up: f64,
                             down: f64,
                             part_l1: f64,
                             bounds: &mut PruneBounds,
                             certify: &mut Option<(&[Option<PeakCert>], &mut [bool])>,
                             out_row_ids: &mut Vec<u32>,
                             out_values: &mut Vec<[f64; FIGURES]>| {
            let g0 = self.group_offsets[u];
            let g1 = self.group_offsets[u + 1];
            for &r in &self.group_rows[g0..g1] {
                let row_idx = r as usize;
                let mut row_uncertain = false;
                if let Some((peak_certs, uncertain)) = certify.as_mut()
                    && let Some(cert) = peak_certs[row_idx]
                    && is_grouped_peak_uncertain(top, bottom, up, down, cert, part_l1, prep.largest)
                {
                    uncertain[row_idx] = true;
                    row_uncertain = true;
                }
                let lb_figs = if let Some(scales) = spec.row_scales {
                    let g_err =
                        GROUPED_PRUNE_SCALE_MARGIN * (scales[row_idx] * prep.largest).max(part_l1);
                    if !g_err.is_finite() {
                        [0.0; FIGURES]
                    } else {
                        let bi_lb = if row_uncertain {
                            up.min(down) - g_err
                        } else {
                            row_figs[1] - g_err
                        };
                        [
                            (row_figs[0] - g_err).max(0.0),
                            bi_lb.max(0.0),
                            (row_figs[2] - g_err).max(0.0),
                            (row_figs[3] - g_err).max(0.0),
                        ]
                    }
                } else {
                    row_figs
                };
                let lid = spec.row_layer[row_idx] as usize;
                let kind = usize::from(row_idx >= spec.n_sec_in_tile);
                bounds.update_row(
                    spec.global_row_start + row_idx,
                    lid,
                    kind,
                    row_figs,
                    lb_figs,
                    &spec.row_limits[row_idx * FIGURES..(row_idx + 1) * FIGURES],
                );
                out_row_ids.push(r);
                out_values.push(row_figs);
            }
        };

        // Evaluate seeds first to tighten `bounds` before filtering.
        if !seed_list.is_empty() {
            self.eval_unique_subset(
                &seed_list,
                &period,
                &prep,
                &mut currents,
                &mut active,
                &mut seen,
                |u, row_figs, top, bottom, up, down, part_l1| {
                    record_unique(
                        u,
                        row_figs,
                        top,
                        bottom,
                        up,
                        down,
                        part_l1,
                        bounds,
                        &mut certify,
                        &mut out_row_ids,
                        &mut out_values,
                    );
                },
            );
        }

        // Pass B: prune every remaining unique row (and zero rows) whose member
        // rows all strictly satisfy every soundness guard.
        let keep_ratio = 1.0 - PRUNE_MARGIN;
        let row_can_prune = |row_idx: usize,
                             ub: [f64; FIGURES],
                             part_l1: f64,
                             inactive: bool,
                             bounds: &PruneBounds|
         -> bool {
            let lims = &spec.row_limits[row_idx * FIGURES..(row_idx + 1) * FIGURES];
            let g_err = match spec.row_scales {
                Some(scales) => {
                    GROUPED_PRUNE_SCALE_MARGIN * (scales[row_idx] * prep.largest).max(part_l1)
                }
                None => 0.0,
            };
            if !g_err.is_finite() {
                return false;
            }
            if inactive && g_err == 0.0 {
                // Exact `[0.0; FIGURES]` row: can never raise `key`,
                // `store_max_val`, or `layer_earliest_active`.
                return true;
            }
            let lid = spec.row_layer[row_idx] as usize;
            let kind = usize::from(row_idx >= spec.n_sec_in_tile);
            let global_r = spec.global_row_start + row_idx;
            if global_r < bounds.layer_earliest_active[lid] {
                return false;
            }
            let m_val = bounds.store_max_val[kind];
            let l_key = bounds.layer_best_key[lid];
            let l_val = bounds.layer_best_val[lid];
            if !m_val.is_finite()
                || m_val <= 0.0
                || !l_key.is_finite()
                || l_key <= 0.0
                || l_val <= PRUNE_NOISE_FACTOR * worst::NOISE * m_val
            {
                return false;
            }
            let row_floor = bounds.row_best_key.get(global_r).copied().unwrap_or(0.0);
            if !row_floor.is_finite() {
                return false;
            }
            let over_thresh = keep_ratio * row_floor.max(1.0);
            let m_thresh = keep_ratio * m_val;
            let l_thresh = keep_ratio * l_key;
            for f in 0..FIGURES {
                let lim = lims[f];
                if lim.is_nan() || lim < 0.0 {
                    continue;
                }
                if !lim.is_finite() {
                    return false;
                }
                let ub_v = ub[f] + g_err;
                if !ub_v.is_finite() || ub_v >= m_thresh {
                    return false;
                }
                let ub_k = if lim > 0.0 { ub_v / lim } else { ub_v };
                if !ub_k.is_finite() || (lim > 0.0 && ub_k >= over_thresh) || ub_k >= l_thresh {
                    return false;
                }
            }
            true
        };

        for &r in &self.zero_rows {
            let row_idx = r as usize;
            if row_can_prune(row_idx, [0.0; FIGURES], 0.0, true, bounds) {
                bounds.layer_pruned[spec.row_layer[row_idx] as usize] = true;
            } else {
                if let Some((peak_certs, uncertain)) = certify.as_mut()
                    && let Some(cert) = peak_certs[row_idx]
                    && is_grouped_peak_uncertain(0.0, 0.0, 0.0, 0.0, cert, 0.0, prep.largest)
                {
                    uncertain[row_idx] = true;
                }
                out_row_ids.push(r);
                out_values.push([0.0; FIGURES]);
            }
        }

        let mut surviving: Vec<u32> = Vec::new();
        for (u, &(ub, part_l1, inactive)) in u_ubs.iter().enumerate() {
            if evaluated_u[u] {
                continue;
            }
            let g0 = self.group_offsets[u];
            let g1 = self.group_offsets[u + 1];
            let can_prune = self.group_rows[g0..g1]
                .iter()
                .all(|&r| row_can_prune(r as usize, ub, part_l1, inactive, bounds));
            if can_prune {
                for &r in &self.group_rows[g0..g1] {
                    bounds.layer_pruned[spec.row_layer[r as usize] as usize] = true;
                }
            } else if inactive {
                for &r in &self.group_rows[g0..g1] {
                    let row_idx = r as usize;
                    if let Some((peak_certs, uncertain)) = certify.as_mut()
                        && let Some(cert) = peak_certs[row_idx]
                        && is_grouped_peak_uncertain(0.0, 0.0, 0.0, 0.0, cert, 0.0, prep.largest)
                    {
                        uncertain[row_idx] = true;
                    }
                    out_row_ids.push(r);
                    out_values.push([0.0; FIGURES]);
                }
            } else {
                surviving.push(u as u32);
            }
        }

        if !surviving.is_empty() {
            self.eval_unique_subset(
                &surviving,
                &period,
                &prep,
                &mut currents,
                &mut active,
                &mut seen,
                |u, row_figs, top, bottom, up, down, part_l1| {
                    record_unique(
                        u,
                        row_figs,
                        top,
                        bottom,
                        up,
                        down,
                        part_l1,
                        bounds,
                        &mut certify,
                        &mut out_row_ids,
                        &mut out_values,
                    );
                },
            );
        }

        out_row_ids.shrink_to_fit();
        out_values.shrink_to_fit();
        PrunedPeriod::Sparse {
            rows: out_row_ids,
            values: out_values,
        }
    }

    /// Evaluates one switching period across a contiguous run of `E`
    /// single-node exits via linear superposition `I^(e)_r(t) = I^(0)_r(t) +
    /// u^(e)_r * w_tot(t)`, applying:
    ///
    /// 1. Level-1 `O(nnz)` base bounds (once across all `E` exits) combined in
    ///    `O(1)` per row with `[u_min[r], u_max[r]] * sums(w_tot)` and per-layer
    ///    seeding;
    /// 2. Level-2 single integration of `I^(0)_r(t)` per surviving unique row
    ///    followed by convexity pruning over `[u_min, u_max]` across all
    ///    interior exits; and
    /// 3. Distinct/noise-clustered `u` evaluation on remaining winners with
    ///    peak-direction, limit-boundary, and cancellation certification
    ///    (marking uncertified `(exit, row)` pairs for direct `Solved::of`
    ///    fallback).
    ///
    /// Enforces hard caps on emitted records and uncertified entries so peak
    /// memory never exceeds the caller's budget.
    pub(crate) fn eval_superposed_period(
        &self,
        period: Period<'_>,
        spec: &SuperPeriodSpec<'_>,
        bounds: &mut PruneBounds,
        sink: &mut SuperPeriodSink<'_>,
    ) -> SuperPeriodStatus {
        let (rows, regions) = (self.response.rows, self.response.columns);
        let num_exits = spec.exit_target.len();
        if rows == 0 || num_exits == 0 {
            return SuperPeriodStatus::Ok;
        }
        let prep = PeriodPrep::of(&period, regions, self.all_finite);
        if !self.all_finite || !prep.well_formed {
            return SuperPeriodStatus::FallbackAll;
        }
        let times = prep.times;
        let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];

        // Quiet period: every waveform is identically zero on every exit.
        if prep.largest == 0.0 {
            for r in 0..rows {
                bounds.layer_pruned[spec.prune.row_layer[r] as usize] = true;
            }
            return SuperPeriodStatus::Ok;
        }

        // Form total component current waveform `w_tot(t) = sum_c S_c * w_c(t)`
        // and its `Sums` ONCE across all `E` exits.
        let mut w_tot = vec![0.0f64; times];
        let mut tot_part_l1 = 0.0f64;
        for c in 0..regions {
            let s = spec.col_total_shares[c];
            if s == 0.0 || prep.largest_of[c] == 0.0 {
                continue;
            }
            tot_part_l1 += s.abs() * prep.largest_of[c];
            let w_c = w_row(c);
            for (dst, &val) in w_tot.iter_mut().zip(w_c) {
                *dst += s * val;
            }
        }
        let mut w_tot_largest = 0.0f64;
        for &v in &w_tot {
            if !v.is_finite() {
                return SuperPeriodStatus::FallbackAll;
            }
            w_tot_largest = w_tot_largest.max(v.abs());
        }
        if !tot_part_l1.is_finite() || !w_tot_largest.is_finite() {
            return SuperPeriodStatus::FallbackAll;
        }
        let tot_sums = if w_tot_largest > 0.0 {
            let s = sums(&w_tot, &prep.weights, &prep.steps, &prep.thirds);
            if !s.mean.is_finite()
                || !s.up.is_finite()
                || !s.down.is_finite()
                || !s.rms.is_finite()
                || !s.top.is_finite()
                || !s.bottom.is_finite()
            {
                return SuperPeriodStatus::FallbackAll;
            }
            s
        } else {
            Sums {
                mean: 0.0,
                up: 0.0,
                down: 0.0,
                rms: 0.0,
                top: 0.0,
                bottom: 0.0,
            }
        };
        let tot_scale = tot_part_l1.max(w_tot_largest);
        let period_group_l1: f64 = (0..regions)
            .map(|c| (spec.col_group_sizes[c] as f64) * prep.largest_of[c])
            .sum();
        let period_feed_l1: f64 = (0..regions)
            .map(|c| spec.col_share_l1[c] * prep.largest_of[c])
            .sum();
        if !period_group_l1.is_finite() || !period_feed_l1.is_finite() {
            return SuperPeriodStatus::FallbackAll;
        }

        // Compute per-region `Sums` ONCE for all active regions in this period.
        let mut reg_sums: Vec<Option<Sums>> = vec![None; regions];
        for (region, slot) in reg_sums.iter_mut().enumerate() {
            if prep.largest_of[region] != 0.0 {
                *slot = Some(sums(
                    w_row(region),
                    &prep.weights,
                    &prep.steps,
                    &prep.thirds,
                ));
            }
        }

        // Pass A1: compute base exit-0 upper bounds ONCE per unique row in O(nnz).
        let unique_len = self.unique_rows.len();
        let mut base_ubs: Vec<BaseRowUb> = Vec::with_capacity(unique_len);
        for u in 0..unique_len {
            let s0 = self.sparse_offsets[u];
            let s1 = self.sparse_offsets[u + 1];
            let mut signed_mean = 0.0f64;
            let mut ub_up = 0.0f64;
            let mut ub_down = 0.0f64;
            let mut ub_rms = 0.0f64;
            let mut part_l1 = 0.0f64;
            let mut any_active = false;
            for pos in s0..s1 {
                let reg = self.sparse_regions[pos] as usize;
                let Some(rs) = reg_sums[reg] else {
                    continue;
                };
                any_active = true;
                let c = self.sparse_coeffs[pos];
                let ca = c.abs();
                signed_mean += c * rs.mean;
                if c > 0.0 {
                    ub_up += c * rs.up;
                    ub_down += c * rs.down;
                } else {
                    ub_up += ca * rs.down;
                    ub_down += ca * rs.up;
                }
                ub_rms += ca * rs.rms;
                part_l1 += ca * prep.largest_of[reg];
            }
            base_ubs.push(BaseRowUb {
                signed_mean,
                ub_up,
                ub_down,
                ub_rms,
                part_l1,
                terms: self.unique_terms[u] as f64,
                any_active,
            });
        }

        // Pass A2: combine each row's base UB with `[u_lo, u_hi] * tot_sums`
        // in O(1) and select up to one seed row per layer + per store kind.
        let eps_scale = ((regions + times + 16) as f64 * (16.0 * f64::EPSILON)).max(1e-11);
        let ub_rel = 1.0 + PRUNE_UB_REL_MARGIN;
        let num_layers = bounds.layer_best_key.len();
        let mut row_ub = vec![[0.0f64; FIGURES]; rows];
        let mut row_scale_ub = vec![0.0f64; rows];
        let mut row_inactive = vec![true; rows];
        let mut row_unique = vec![u32::MAX; rows];
        let mut seed_layer_row = vec![u32::MAX; num_layers];
        let mut seed_layer_key: Vec<f64> = bounds.layer_best_key.clone();
        let mut seed_val_row = [u32::MAX; 2];
        let mut seed_val = bounds.store_max_val;

        let mut compute_row_env = |r: usize, base: BaseRowUb, unique_id: u32| {
            row_unique[r] = unique_id;
            let (u_lo, u_hi) = spec.u_bounds[r];
            let u_abs_max = (-u_lo).max(u_hi);
            let tot_active = w_tot_largest > 0.0 && u_abs_max > 0.0;
            let active = base.any_active || tot_active;
            row_inactive[r] = !active;
            let base_scale = if spec.grouped {
                (spec.row_units[r] * period_group_l1).max(base.part_l1)
            } else {
                base.part_l1
            };
            let pot_err_r = spec.row_pot_factor[r] * period_feed_l1;
            let super_scale_ub = base_scale + u_abs_max * tot_scale;
            row_scale_ub[r] = SUPER_PRUNE_SCALE_MARGIN * super_scale_ub + pot_err_r;
            if !active {
                row_ub[r] = [0.0; FIGURES];
                return;
            }
            let mean_max = (base.signed_mean + u_lo * tot_sums.mean)
                .abs()
                .max((base.signed_mean + u_hi * tot_sums.mean).abs());
            let ub_up = base.ub_up + (u_hi * tot_sums.up).max((-u_lo) * tot_sums.down);
            let ub_down = base.ub_down + (u_hi * tot_sums.down).max((-u_lo) * tot_sums.up);
            let ub_uni = ub_up.max(ub_down);
            let total_l1 = base.part_l1 + u_abs_max * tot_part_l1;
            let abs_err = eps_scale * total_l1
                + (base.terms + 1.0) * 1e-300
                + SUPER_PRUNE_SCALE_MARGIN * super_scale_ub
                + pot_err_r;
            let ub = [
                (mean_max + abs_err) * ub_rel,
                (ub_uni + abs_err) * ub_rel,
                (ub_uni + abs_err) * ub_rel,
                (base.ub_rms + u_abs_max * tot_sums.rms + abs_err) * ub_rel,
            ];
            row_ub[r] = ub;
            if !ub.iter().all(|v| v.is_finite()) {
                return;
            }
            let lid = spec.prune.row_layer[r] as usize;
            let kind = usize::from(r >= spec.prune.n_sec_in_tile);
            let lims = &spec.prune.row_limits[r * FIGURES..(r + 1) * FIGURES];
            let mut rmax_k = 0.0f64;
            let mut rmax_v = 0.0f64;
            for f in 0..FIGURES {
                let lim = lims[f];
                if !lim.is_finite() || lim < 0.0 {
                    continue;
                }
                let v = ub[f];
                if v > rmax_v {
                    rmax_v = v;
                }
                let k = if lim > 0.0 { v / lim } else { v };
                if k.is_finite() && k > rmax_k {
                    rmax_k = k;
                }
            }
            if seed_layer_key[lid].is_finite() && rmax_k > seed_layer_key[lid] {
                seed_layer_key[lid] = rmax_k;
                seed_layer_row[lid] = r as u32;
            }
            if seed_val[kind].is_finite() && rmax_v > seed_val[kind] {
                seed_val[kind] = rmax_v;
                seed_val_row[kind] = r as u32;
            }
        };

        let zero_base = BaseRowUb {
            signed_mean: 0.0,
            ub_up: 0.0,
            ub_down: 0.0,
            ub_rms: 0.0,
            part_l1: 0.0,
            terms: 0.0,
            any_active: false,
        };
        for &r in &self.zero_rows {
            compute_row_env(r as usize, zero_base, u32::MAX);
        }
        for (u, &base) in base_ubs.iter().enumerate() {
            let g0 = self.group_offsets[u];
            let g1 = self.group_offsets[u + 1];
            for &r in &self.group_rows[g0..g1] {
                compute_row_env(r as usize, base, u as u32);
            }
        }

        let mut evaluated_row = vec![false; rows];
        let mut seed_rows: Vec<usize> = Vec::new();
        for &r in seed_layer_row.iter().chain(&seed_val_row) {
            if r != u32::MAX && !evaluated_row[r as usize] {
                evaluated_row[r as usize] = true;
                seed_rows.push(r as usize);
            }
        }

        let mut currents = vec![vec![0.0f64; times]; LANES];
        let mut active: Vec<(usize, [f64; LANES])> = Vec::new();
        let mut shifted = vec![0.0f64; times];
        let mut exit_us: Vec<(f64, u16)> = Vec::with_capacity(num_exits);
        let zero_wave = vec![0.0f64; times];

        let mut eval_row_batch = |target_rows: &[usize],
                                  bounds: &mut PruneBounds,
                                  sink: &mut SuperPeriodSink<'_>|
         -> SuperPeriodStatus {
            if target_rows.is_empty() {
                return SuperPeriodStatus::Ok;
            }
            // Split target rows into zero-base rows and nonzero-base rows
            // grouped by unique_id so each unique row's `I^(0)` is computed ONCE.
            let mut zero_targets: Vec<usize> = Vec::new();
            let mut unique_pairs: Vec<(u32, usize)> = Vec::new();
            for &r in target_rows {
                let u = row_unique[r];
                if u == u32::MAX {
                    zero_targets.push(r);
                } else {
                    unique_pairs.push((u, r));
                }
            }
            for r in zero_targets {
                let status = eval_superposed_row(
                    r,
                    &zero_wave,
                    0.0,
                    None,
                    &w_tot,
                    w_tot_largest,
                    tot_scale,
                    period_group_l1,
                    period_feed_l1,
                    &prep,
                    eps_scale,
                    spec,
                    bounds,
                    sink,
                    &mut shifted,
                    &mut exit_us,
                );
                if status != SuperPeriodStatus::Ok {
                    return status;
                }
            }
            if unique_pairs.is_empty() {
                return SuperPeriodStatus::Ok;
            }
            unique_pairs.sort_unstable();
            let mut unique_ids: Vec<u32> = Vec::new();
            let mut pair_ranges: Vec<(usize, usize)> = Vec::new();
            let mut idx = 0usize;
            while idx < unique_pairs.len() {
                let u = unique_pairs[idx].0;
                let start = idx;
                while idx < unique_pairs.len() && unique_pairs[idx].0 == u {
                    idx += 1;
                }
                unique_ids.push(u);
                pair_ranges.push((start, idx));
            }
            // Map unique_id -> index in `pair_ranges` via binary search on sorted `unique_ids`.
            let row_of = |r: usize| &self.response.values[r * regions..(r + 1) * regions];
            let per_row = regions
                .saturating_mul(std::mem::size_of::<[f64; LANES]>() + std::mem::size_of::<u32>())
                .max(1);
            let chunk_rows = (PACKED_TILE_CHUNK_BYTES / per_row)
                .clamp(LANES, 1024)
                .div_ceil(LANES)
                .saturating_mul(LANES);
            for chunk in unique_ids.chunks(chunk_rows) {
                let tiles = self.pack_tiles(chunk);
                let len = tiles.order.len();
                for (tile_idx, first) in (0..len).step_by(LANES).enumerate() {
                    let lanes = LANES.min(len - first);
                    let t0 = tiles.tile_ranges[tile_idx];
                    let t1 = tiles.tile_ranges[tile_idx + 1];
                    active.clear();
                    for pos in t0..t1 {
                        let region = tiles.tile_regions[pos] as usize;
                        if prep.largest_of[region] != 0.0 {
                            active.push((region, tiles.tile_coeffs[pos]));
                        }
                    }
                    if active.is_empty() {
                        for lane in 0..lanes {
                            let u = tiles.order[first + lane];
                            let pos_u = unique_ids.binary_search(&u).expect("unique id present");
                            let (p0, p1) = pair_ranges[pos_u];
                            for &(_, r) in &unique_pairs[p0..p1] {
                                let status = eval_superposed_row(
                                    r,
                                    &zero_wave,
                                    0.0,
                                    None,
                                    &w_tot,
                                    w_tot_largest,
                                    tot_scale,
                                    period_group_l1,
                                    period_feed_l1,
                                    &prep,
                                    eps_scale,
                                    spec,
                                    bounds,
                                    sink,
                                    &mut shifted,
                                    &mut exit_us,
                                );
                                if status != SuperPeriodStatus::Ok {
                                    return status;
                                }
                            }
                        }
                        continue;
                    }
                    tile_packed(&mut currents, lanes, &active, period.w.values, times);
                    for (lane, current) in currents.iter_mut().take(lanes).enumerate() {
                        let u = tiles.order[first + lane];
                        let u_idx = u as usize;
                        let part = row_of(self.unique_rows[u_idx] as usize);
                        let terms = self.unique_terms[u_idx] as usize;
                        let abs_sum = self.unique_abs_sum[u_idx];
                        let part_l1: f64 = active
                            .iter()
                            .map(|&(region, c)| {
                                let coeff = c[lane];
                                if coeff != 0.0 {
                                    coeff.abs() * prep.largest_of[region]
                                } else {
                                    0.0
                                }
                            })
                            .sum();
                        let mut local_seen = Seen::default();
                        let summed = accurate_with_l1(
                            part,
                            regions,
                            terms,
                            part_l1,
                            &w_row,
                            current,
                            &mut local_seen,
                        );
                        // Precompute exact exit-0 figures once for this unique
                        // base waveform so `u == 0.0` (exit 0 or identical node)
                        // matches `over_period_pruned` bit-for-bit when ungrouped.
                        let base_sums = sums(current, &prep.weights, &prep.steps, &prep.thirds);
                        let exact_base = if !spec.grouped {
                            let higher = if summed {
                                rounded_higher(part, &w_row, current, &mut local_seen)
                            } else {
                                higher_with_terms(
                                    part,
                                    regions,
                                    terms,
                                    abs_sum,
                                    &w_row,
                                    current,
                                    (base_sums.top, base_sums.bottom),
                                    prep.largest,
                                    &mut local_seen,
                                )
                            };
                            Some((base_sums, higher))
                        } else {
                            Some((base_sums, base_sums.top >= -base_sums.bottom))
                        };
                        let pos_u = unique_ids.binary_search(&u).expect("unique id present");
                        let (p0, p1) = pair_ranges[pos_u];
                        for &(_, r) in &unique_pairs[p0..p1] {
                            let status = eval_superposed_row(
                                r,
                                current,
                                part_l1,
                                exact_base,
                                &w_tot,
                                w_tot_largest,
                                tot_scale,
                                period_group_l1,
                                period_feed_l1,
                                &prep,
                                eps_scale,
                                spec,
                                bounds,
                                sink,
                                &mut shifted,
                                &mut exit_us,
                            );
                            if status != SuperPeriodStatus::Ok {
                                return status;
                            }
                        }
                    }
                }
            }
            SuperPeriodStatus::Ok
        };

        // Evaluate seed rows first to tighten `bounds` before Level-1 filtering.
        let seed_status = eval_row_batch(&seed_rows, bounds, sink);
        if seed_status != SuperPeriodStatus::Ok {
            return seed_status;
        }

        // Pass B: Level-1 pruning across all `E` exits simultaneously.
        let mut surviving_rows: Vec<usize> = Vec::new();
        for r in 0..rows {
            if evaluated_row[r] {
                continue;
            }
            let inactive_safe = row_inactive[r] && {
                let g_err = row_scale_ub[r];
                if g_err == 0.0 {
                    true
                } else {
                    let kind = usize::from(r >= spec.prune.n_sec_in_tile);
                    let m_val = bounds.store_max_val[kind];
                    let below_noise =
                        m_val.is_finite() && m_val > 0.0 && g_err < 0.1 * worst::NOISE * m_val;
                    let lims = &spec.prune.row_limits[r * FIGURES..(r + 1) * FIGURES];
                    let safe_lims = lims.iter().all(|&lim| {
                        lim.is_nan()
                            || lim < 0.0
                            || (lim.is_finite() && (lim == 0.0 || g_err < SUPER_CANCEL_REL * lim))
                    });
                    g_err.is_finite() && below_noise && safe_lims
                }
            };
            if inactive_safe
                || row_can_prune_with_margin(
                    r,
                    row_ub[r],
                    row_scale_ub[r],
                    row_inactive[r],
                    spec.prune,
                    bounds,
                )
            {
                bounds.layer_pruned[spec.prune.row_layer[r] as usize] = true;
            } else {
                surviving_rows.push(r);
            }
        }

        eval_row_batch(&surviving_rows, bounds, sink)
    }

    /// Integrates one period using this prepared response.
    pub fn over_period(&self, period: Period<'_>) -> Vec<f64> {
        self.over_periods_core(&[period], &mut Seen::default(), None)
            .pop()
            .unwrap_or_default()
    }

    /// Integrates one period with grouped peak-direction certification.
    pub fn over_period_checked(
        &self,
        period: Period<'_>,
        peak_certs: &[Option<PeakCert>],
        uncertain: &mut [bool],
    ) -> Vec<f64> {
        assert_eq!(peak_certs.len(), self.response.rows);
        assert_eq!(uncertain.len(), self.response.rows);
        self.over_periods_core(
            &[period],
            &mut Seen::default(),
            Some((peak_certs, uncertain)),
        )
        .pop()
        .unwrap_or_default()
    }

    /// Integrates `periods` (deduplicating bit-identical periods) using this
    /// prepared response.
    pub fn over_periods(&self, periods: &[Period<'_>]) -> Vec<Vec<f64>> {
        self.over_periods_core(periods, &mut Seen::default(), None)
    }

    /// Integrates `periods` with grouped peak-direction certification.
    pub fn over_periods_checked(
        &self,
        periods: &[Period<'_>],
        peak_certs: &[Option<PeakCert>],
        uncertain: &mut [bool],
    ) -> Vec<Vec<f64>> {
        assert_eq!(peak_certs.len(), self.response.rows);
        assert_eq!(uncertain.len(), self.response.rows);
        self.over_periods_core(periods, &mut Seen::default(), Some((peak_certs, uncertain)))
    }

    fn over_periods_core(
        &self,
        periods: &[Period<'_>],
        seen: &mut Seen,
        certify: Option<(&[Option<PeakCert>], &mut [bool])>,
    ) -> Vec<Vec<f64>> {
        if periods.is_empty() {
            return Vec::new();
        }
        if self.response.rows == 0 {
            return periods.iter().map(|_| Vec::new()).collect();
        }
        if periods.len() == 1 {
            return self.integrated(periods, seen, certify);
        }
        let mut first: HashMap<(usize, Vec<u64>, Vec<u64>), usize> = HashMap::new();
        let mut distinct: Vec<Period<'_>> = Vec::new();
        let mut inverse = Vec::with_capacity(periods.len());
        for period in periods {
            let key = (
                period.w.columns,
                period.w.values.iter().map(|v| v.to_bits()).collect(),
                period.times.iter().map(|v| v.to_bits()).collect(),
            );
            let at = *first.entry(key).or_insert_with(|| {
                distinct.push(*period);
                distinct.len() - 1
            });
            inverse.push(at);
        }
        let found = self.integrated(&distinct, seen, certify);
        inverse.into_iter().map(|k| found[k].clone()).collect()
    }

    fn integrated(
        &self,
        periods: &[Period<'_>],
        seen: &mut Seen,
        mut certify: Option<(&[Option<PeakCert>], &mut [bool])>,
    ) -> Vec<Vec<f64>> {
        let (rows, regions) = (self.response.rows, self.response.columns);
        let mut found = Vec::with_capacity(periods.len());
        let mut active: Vec<(usize, [f64; LANES])> = Vec::new();
        let unique_len = self.unique_rows.len();
        let all_unique: Vec<u32> = (0..unique_len as u32).collect();
        for period in periods {
            seen.periods += 1;
            let prep = PeriodPrep::of(period, regions, self.all_finite);
            if !prep.well_formed {
                let figures = integrated_dense_period(
                    self.response,
                    period,
                    &prep.weights,
                    &prep.steps,
                    &prep.thirds,
                    prep.largest,
                    &prep.largest_of,
                    &prep.finite,
                    seen,
                    certify.as_mut().map(|(c, u)| (*c, &mut **u)),
                );
                found.push(figures);
                continue;
            }

            let mut figures = vec![0.0f64; rows * FIGURES];
            // Zero rows already hold [0.0; 4]; still certify any with PeakCert.
            if let Some((peak_certs, uncertain)) = certify.as_mut() {
                for &r in &self.zero_rows {
                    let row_idx = r as usize;
                    if let Some(cert) = peak_certs[row_idx]
                        && is_grouped_peak_uncertain(0.0, 0.0, 0.0, 0.0, cert, 0.0, prep.largest)
                    {
                        uncertain[row_idx] = true;
                    }
                }
            }

            if unique_len > 0 {
                let mut currents = vec![vec![0.0; prep.times]; LANES];
                self.eval_unique_subset(
                    &all_unique,
                    period,
                    &prep,
                    &mut currents,
                    &mut active,
                    seen,
                    |u, row_figs, top, bottom, up, down, part_l1| {
                        let g0 = self.group_offsets[u];
                        let g1 = self.group_offsets[u + 1];
                        for &r in &self.group_rows[g0..g1] {
                            let row_idx = r as usize;
                            let off = row_idx * FIGURES;
                            figures[off..off + FIGURES].copy_from_slice(&row_figs);
                            if let Some((peak_certs, uncertain)) = certify.as_mut()
                                && let Some(cert) = peak_certs[row_idx]
                                && is_grouped_peak_uncertain(
                                    top,
                                    bottom,
                                    up,
                                    down,
                                    cert,
                                    part_l1,
                                    prep.largest,
                                )
                            {
                                uncertain[row_idx] = true;
                            }
                        }
                    },
                );
            }
            found.push(figures);
        }
        found
    }
}

/// `over_periods`, its tests' record of what it did apart (`Seen`).
pub fn over_periods(response: Matrix<'_>, periods: &[Period<'_>]) -> Vec<Vec<f64>> {
    over_periods_seen(response, periods, &mut Seen::default())
}

/// As [`over_periods`], also certifying grouped peak direction for each row
/// whose `peak_certs[row]` is `Some(cert)` and setting `uncertain[row]` to
/// `true` whenever any period has non-finite peaks, extreme cancellation
/// relative to `cert.bi_limit`, or distinct directional averages whose positive
/// and negative peaks are not separated beyond solver/readout rounding.
pub fn over_periods_checked(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    peak_certs: &[Option<PeakCert>],
    uncertain: &mut [bool],
) -> Vec<Vec<f64>> {
    assert_eq!(peak_certs.len(), response.rows);
    assert_eq!(uncertain.len(), response.rows);
    PreparedResponse::new(response).over_periods_core(
        periods,
        &mut Seen::default(),
        Some((peak_certs, uncertain)),
    )
}

/// The `FIGURES` of the current through each cross-section or cut,
/// `response` a row each of its current in its unit for an
/// ampere into each region, a column each, over each of `periods`, a row each of four in
/// each period's array, in the given order (figures.py's `over_periods`).
/// Exactly equal periods are integrated once. Each row's current is
/// sampled at each time and integrated step by step, a sample within its
/// rounding of nought summed exactly first, so that a row whose regions'
/// currents cancel carries nothing.
pub fn over_periods_seen(
    response: Matrix<'_>,
    periods: &[Period<'_>],
    seen: &mut Seen,
) -> Vec<Vec<f64>> {
    PreparedResponse::new(response).over_periods_core(periods, seen, None)
}

fn is_grouped_peak_uncertain(
    top: f64,
    bottom: f64,
    up: f64,
    down: f64,
    cert: PeakCert,
    part_l1: f64,
    largest: f64,
) -> bool {
    if !top.is_finite()
        || !bottom.is_finite()
        || !up.is_finite()
        || !down.is_finite()
        || !cert.row_scale.is_finite()
        || !part_l1.is_finite()
        || !largest.is_finite()
    {
        return true;
    }
    let scale = (cert.row_scale * largest).max(part_l1);
    if !scale.is_finite() {
        return true;
    }
    let peak = maximum(top, -bottom);
    let margin = GROUPED_PEAK_REL_MARGIN * peak + GROUPED_PEAK_SCALE_MARGIN * scale;
    if !margin.is_finite() {
        return true;
    }
    // Only allow symmetric-direction or dead-stub shortcuts when the scale
    // rounding margin itself is tiny compared to the row's bidirectional limit;
    // large-scale cancellation must not mask an `up` vs `down` limit crossing.
    let scale_small_vs_limit = cert.bi_limit.is_finite()
        && cert.bi_limit > 0.0
        && GROUPED_PEAK_SCALE_MARGIN * scale <= GROUPED_SCALE_LIMIT_RATIO * cert.bi_limit;
    if scale_small_vs_limit {
        let dir_max = maximum(up, down);
        if dir_max <= GROUPED_DEAD_STUB_REL * cert.bi_limit
            || (up - down).abs() <= GROUPED_DIRECTION_DIFF_REL * dir_max
        {
            return false;
        }
    }
    (top + bottom).abs() <= margin
}

/// Dense fallback for one period when `response` or `period` contains
/// non-finite values or a degenerate time range (`0.0 * inf = NaN`, etc.).
#[allow(clippy::too_many_arguments)]
fn integrated_dense_period(
    response: Matrix<'_>,
    period: &Period<'_>,
    weights: &[f64],
    steps: &[f64],
    thirds: &[f64],
    largest: f64,
    largest_of: &[f64],
    finite: &[bool],
    seen: &mut Seen,
    mut certify: Option<(&[Option<PeakCert>], &mut [bool])>,
) -> Vec<f64> {
    let (rows, regions) = (response.rows, response.columns);
    let times = period.times.len();
    let row_of = |r: usize| &response.values[r * regions..(r + 1) * regions];
    let w_row = |region: usize| &period.w.values[region * times..(region + 1) * times];
    let mut figures = Vec::with_capacity(rows * FIGURES);
    let mut currents = vec![vec![0.0; times]; LANES];
    for first in (0..rows).step_by(LANES) {
        let lanes = LANES.min(rows - first);
        let coefficients: Vec<[f64; LANES]> = (0..regions)
            .map(|region| {
                let mut lane_of = [0.0; LANES];
                for (lane, c) in lane_of.iter_mut().enumerate().take(lanes) {
                    *c = row_of(first + lane)[region];
                }
                lane_of
            })
            .collect();
        let adding: Vec<usize> = (0..regions)
            .filter(|&region| !finite[region] || coefficients[region].iter().any(|&c| c != 0.0))
            .collect();
        tile(
            &mut currents,
            lanes,
            &adding,
            &coefficients,
            period.w.values,
            times,
        );
        for (lane, current) in currents.iter_mut().take(lanes).enumerate() {
            let part = row_of(first + lane);
            let summed = accurate(part, &w_row, current, largest_of, seen);
            let Sums {
                mean,
                up,
                down,
                rms,
                top,
                bottom,
            } = sums(current, weights, steps, thirds);
            let higher = if summed {
                rounded_higher(part, &w_row, current, seen)
            } else {
                higher(part, &w_row, current, (top, bottom), largest, seen)
            };
            if let Some((peak_certs, uncertain)) = certify.as_mut()
                && let Some(cert) = peak_certs[first + lane]
            {
                let part_l1: f64 = part.iter().zip(largest_of).map(|(c, w)| c.abs() * w).sum();
                if is_grouped_peak_uncertain(top, bottom, up, down, cert, part_l1, largest) {
                    uncertain[first + lane] = true;
                }
            }
            figures.extend([
                mean.abs(),
                if higher { up } else { down },
                maximum(up, down),
                rms,
            ]);
        }
    }
    figures
}

/// A dot product's error bound at each time of the terms of `part`'s
/// coefficients and each region's currents (`w_row`), of `times` times:
/// `rounding` times their sizes' sum, and the least subnormal for each term
/// that isn't nought, which a product loses where it underflows; nought
/// only where every term is, whose sum is exact. Each region's currents
/// read in turn.
fn bounds<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    times: usize,
    rounding: f64,
) -> Vec<f64> {
    let mut sizes = vec![0.0; times];
    let mut terms = vec![0u32; times];
    for (region, &c) in part.iter().enumerate() {
        if c == 0.0 {
            continue;
        }
        for ((size, count), &v) in sizes.iter_mut().zip(terms.iter_mut()).zip(w_row(region)) {
            if v != 0.0 {
                *size += c.abs() * v.abs();
                *count += 1;
            }
        }
    }
    (sizes.into_iter().zip(terms))
        .map(|(size, count)| {
            if count == 0 {
                0.0
            } else {
                rounding * size + f64::from(count) * TINY
            }
        })
        .collect()
}

/// A row's sampled currents, where every one is within its rounding of
/// nought (`largest`, each region's largest current's size, bounding its
/// terms), each summed exactly and rounded once: so that a row whose
/// regions' currents cancel is nought where exact arithmetic says so, and
/// its figures nought, and another row's are as computed. Whether it
/// summed them.
fn accurate<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &mut [f64],
    largest: &[f64],
    seen: &mut Seen,
) -> bool {
    let terms = part.iter().filter(|&&c| c != 0.0).count();
    let part_l1: f64 = part.iter().zip(largest).map(|(c, w)| c.abs() * w).sum();
    accurate_with_l1(part, part.len(), terms, part_l1, w_row, current, seen)
}

fn accurate_with_l1<'a>(
    part: &[f64],
    regions: usize,
    terms: usize,
    part_l1: f64,
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &mut [f64],
    seen: &mut Seen,
) -> bool {
    let rounding = ROUNDING * (regions + 1) as f64;
    let loose = rounding * part_l1 + terms as f64 * TINY;
    // A sample past the bound, or not a number, leaves the row as computed.
    if !loose.is_finite() || current.iter().any(|c| c.is_nan() || c.abs() > loose) {
        return false;
    }
    let error = bounds(part, w_row, current.len(), rounding);
    let mut addends = Vec::new();
    for (t, sample) in current.iter_mut().enumerate() {
        if error[t] == 0.0 {
            continue;
        }
        *sample = match rounded_at(part, w_row, t, &mut addends) {
            Some(found) => found,
            None => exactly_rounded(part, w_row, t),
        };
        seen.accurate += 1;
    }
    true
}

/// Whether a row's current, each of its samples its exact value rounded
/// once (`accurate`), peaks at least as high one way as the other: as its
/// roundings compare, but where the most and the least round alike and
/// aren't nought, in integers (`exactly_higher`'s end).
fn rounded_higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    seen: &mut Seen,
) -> bool {
    let top = current.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bottom = current.iter().copied().fold(f64::INFINITY, f64::min);
    if top != -bottom || top == 0.0 {
        return top >= -bottom;
    }
    seen.exact += 1;
    let error = vec![1.0; current.len()];
    let tied_most: Vec<usize> = (0..current.len()).filter(|&t| current[t] == top).collect();
    let tied_least: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] == bottom)
        .collect();
    exact(part, w_row, current, &error, &tied_most, true)
        >= -exact(part, w_row, current, &error, &tied_least, false)
}

/// The exact current at time `t`, rounded once to the nearest double: by
/// Dekker's products and `fsum` where they are exact, else in integers.
fn exactly_rounded<'a>(part: &[f64], w_row: &dyn Fn(usize) -> &'a [f64], t: usize) -> f64 {
    if let Some(found) = rounded_at(part, w_row, t, &mut Vec::new()) {
        return found;
    }
    let sum: BigInt = (part.iter().enumerate())
        .filter(|(_, c)| **c != 0.0)
        .map(|(region, &c)| product(c, w_row(region)[t]))
        .sum();
    round_scaled(&sum)
}

/// The exact sum of the products of `pairs`, each two finite doubles,
/// rounded once to the nearest double, ties to even, infinite past the
/// largest: in integers, as `exactly_rounded` sums what `fsum` can't; for
/// the poly checks' feeds (poly.rs's `exactly`).
pub fn exact_dot(pairs: &[(f64, f64)]) -> f64 {
    let sum: BigInt = (pairs.iter())
        .filter(|(a, b)| *a != 0.0 && *b != 0.0)
        .map(|&(a, b)| product(a, b))
        .sum();
    round_scaled(&sum)
}

/// `value` times 2^-SCALE, rounded once to the nearest double, ties to
/// even, infinite past the largest.
fn round_scaled(value: &BigInt) -> f64 {
    use num_bigint::Sign;
    let (sign, magnitude) = (value.sign(), value.magnitude());
    if sign == Sign::NoSign {
        return 0.0;
    }
    let bits = magnitude.bits() as i64;
    // The value's binary exponent, of its leading bit.
    let exponent = bits - 1 - SCALE;
    let negative = sign == Sign::Minus;
    if exponent >= 1024 {
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    // The bit of the result's last place: 53 bits below a normal's lead,
    // the least subnormal's below that.
    let last = (exponent - 52).max(-1074);
    let shift = (last + SCALE) as u64;
    let mut kept = magnitude >> shift;
    let lost = magnitude - (&kept << shift);
    if shift > 0 {
        let half = num_bigint::BigUint::from(1u8) << (shift - 1);
        let odd = kept.bit(0);
        if lost > half || (lost == half && odd) {
            kept += 1u8;
        }
    }
    let mantissa: u64 = kept.try_into().unwrap_or(u64::MAX);
    let found = ldexp(mantissa as f64, last);
    if negative { -found } else { found }
}

/// `x` times 2^`k`, exactly where the result is a double.
fn ldexp(x: f64, k: i64) -> f64 {
    let mut found = x;
    let mut k = k;
    while k > 0 {
        let step = k.min(1000);
        found *= 2f64.powi(step as i32);
        k -= step;
    }
    while k < 0 {
        let step = (-k).min(1000);
        found *= 2f64.powi(-step as i32);
        k += step;
    }
    found
}

/// How many times' currents `tile` holds at once for each row.
const WIDTH: usize = 8;

/// The currents of `lanes` rows at each of `times`, into `currents`: each
/// the sum, in the order of `adding`, the regions that add to any, of its
/// coefficient times the region's current, a row of `times` of `w`, each
/// product rounded and then added, so that every processor gives its bits (a fused multiply-add
/// would round once where another processor rounds twice). A tile of
/// `LANES` rows and `WIDTH` times is summed at once, each region's
/// currents read once for every row of it; compiled for AVX2 too, four
/// doubles a step, where the processor has it, the same operations.
fn tile(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the feature that `tile_avx2` is
        // compiled for, as just detected.
        unsafe { tile_avx2(currents, lanes, adding, coefficients, w, times) };
        return;
    }
    tile_of(currents, lanes, adding, coefficients, w, times);
}

/// `tile`, compiled for AVX2: the same products and sums, four at a step.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn tile_avx2(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    tile_of(currents, lanes, adding, coefficients, w, times);
}

/// Packed sparse variant of [`tile`] for [`PreparedResponse`] (finite `w` and
/// coefficients): sums `active` `(region, [c0..c3])` pairs across
/// `PACKED_WIDTH = 16` times at once, skipping zero lanes and specializing
/// single-region tiles, with identical non-FMA rounding on every processor.
fn tile_packed(
    currents: &mut [Vec<f64>],
    lanes: usize,
    active: &[(usize, [f64; LANES])],
    w: &[f64],
    times: usize,
) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2, as just detected.
        unsafe { tile_packed_avx2(currents, lanes, active, w, times) };
        return;
    }
    tile_packed_of(currents, lanes, active, w, times);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn tile_packed_avx2(
    currents: &mut [Vec<f64>],
    lanes: usize,
    active: &[(usize, [f64; LANES])],
    w: &[f64],
    times: usize,
) {
    tile_packed_of(currents, lanes, active, w, times);
}

#[inline(always)]
fn tile_packed_of(
    currents: &mut [Vec<f64>],
    lanes: usize,
    active: &[(usize, [f64; LANES])],
    w: &[f64],
    times: usize,
) {
    if let &[(region, c)] = active {
        let src = &w[region * times..(region + 1) * times];
        for (lane, current) in currents.iter_mut().enumerate().take(lanes) {
            let coeff = c[lane];
            if coeff == 0.0 {
                current[..times].fill(0.0);
            } else {
                for (dst, &v) in current[..times].iter_mut().zip(src) {
                    *dst = 0.0 + coeff * v;
                }
            }
        }
        return;
    }
    let mut start = 0;
    while start + PACKED_WIDTH <= times {
        let mut sums = [[0.0f64; PACKED_WIDTH]; LANES];
        for &(region, c) in active {
            let at = region * times + start;
            let values: &[f64; PACKED_WIDTH] = w[at..at + PACKED_WIDTH]
                .try_into()
                .expect("a packed tile's width");
            for lane in 0..LANES {
                let coeff = c[lane];
                if coeff != 0.0 {
                    for t in 0..PACKED_WIDTH {
                        sums[lane][t] += coeff * values[t];
                    }
                }
            }
        }
        for (lane, row) in sums.iter().enumerate().take(lanes) {
            currents[lane][start..start + PACKED_WIDTH].copy_from_slice(row);
        }
        start += PACKED_WIDTH;
    }
    if start < times {
        for (lane, current) in currents.iter_mut().enumerate().take(lanes) {
            for (t, slot) in current.iter_mut().enumerate().take(times).skip(start) {
                let mut sum = 0.0f64;
                for &(region, c) in active {
                    let coeff = c[lane];
                    if coeff != 0.0 {
                        sum += coeff * w[region * times + t];
                    }
                }
                *slot = sum;
            }
        }
    }
}

/// `tile`'s sums, each product rounded and then added.
#[inline(always)]
fn tile_of(
    currents: &mut [Vec<f64>],
    lanes: usize,
    adding: &[usize],
    coefficients: &[[f64; LANES]],
    w: &[f64],
    times: usize,
) {
    let mut start = 0;
    while start + WIDTH <= times {
        let mut sums = [[0.0f64; WIDTH]; LANES];
        for &region in adding {
            let at = region * times + start;
            let values: &[f64; WIDTH] = w[at..at + WIDTH].try_into().expect("a tile's width");
            let c = &coefficients[region];
            for lane in 0..LANES {
                for t in 0..WIDTH {
                    sums[lane][t] += c[lane] * values[t];
                }
            }
        }
        for (lane, row) in sums.iter().enumerate().take(lanes) {
            currents[lane][start..start + WIDTH].copy_from_slice(row);
        }
        start += WIDTH;
    }
    // The last times, fewer than a tile's.
    for (lane, current) in currents.iter_mut().enumerate().take(lanes) {
        for (t, slot) in current.iter_mut().enumerate().take(times).skip(start) {
            let mut sum = 0.0f64;
            for &region in adding {
                sum += coefficients[region][lane] * w[region * times + t];
            }
            *slot = sum;
        }
    }
}

/// A row's sums over its period, of its sampled currents, each step's
/// weight its share of the period: its average; its averages in each
/// direction, `up` and `down`, of its size by the trapezoid rule less what
/// it overstates where the current changes sign within a step
/// (figures.py's `_crossings`); its RMS, as linear between times; and its
/// most and its least, NumPy's `max` and `min`, NaN where any is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sums {
    mean: f64,
    up: f64,
    down: f64,
    rms: f64,
    top: f64,
    bottom: f64,
}

/// A power of two that brings `largest`, a row's largest current's size,
/// to between 1 and 2, as near as a double's exponents allow, and its
/// inverse: the samples scaled by it square and sum without overflowing
/// or underflowing where the figures don't, exactly as unscaled where
/// neither would. 1 where `largest` is 0 or isn't finite.
fn scale(largest: f64) -> (f64, f64) {
    if largest == 0.0 || !largest.is_finite() {
        return (1.0, 1.0);
    }
    let exponent = ((largest.to_bits() >> 52) as i64 - 1023).clamp(-1022, 1022);
    let power = |e: i64| f64::from_bits(((1023 + e) as u64) << 52);
    (power(-exponent), power(exponent))
}

/// How many running sums `sums` keeps of each, every `LANES`th sample
/// each, joined as ((0 + 1) + (2 + 3)): the same order on every processor.
const RUNNING: usize = 4;

/// A row's `Sums`, of its weights and its steps each a share of the
/// period, and their thirds: a pass over its samples for its peaks, then
/// one over its samples and one over its steps scaled by `scale`, each of
/// `RUNNING` running sums; compiled for AVX2 too where the processor has it, the same operations.
fn sums(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has the feature that `sums_avx2` is
        // compiled for, as just detected.
        return unsafe { sums_avx2(current, weights, steps, thirds) };
    }
    sums_of(current, weights, steps, thirds)
}

/// `sums`, compiled for AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn sums_avx2(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    sums_of(current, weights, steps, thirds)
}

#[inline(always)]
fn sums_of(current: &[f64], weights: &[f64], steps: &[f64], thirds: &[f64]) -> Sums {
    let joined = |v: [f64; RUNNING]| (v[0] + v[1]) + (v[2] + v[3]);
    let (mut top, mut bottom) = ([f64::NEG_INFINITY; RUNNING], [f64::INFINITY; RUNNING]);
    let mut nan = [false; RUNNING];
    let (n_whole, n_rest) = (current.len() / RUNNING * RUNNING, current.len() % RUNNING);
    for chunk in current[..n_whole].chunks_exact(RUNNING) {
        for k in 0..RUNNING {
            let c = chunk[k];
            top[k] = if c > top[k] { c } else { top[k] };
            bottom[k] = if c < bottom[k] { c } else { bottom[k] };
            nan[k] |= c.is_nan();
        }
    }
    for k in 0..n_rest {
        let c = current[n_whole + k];
        top[k] = if c > top[k] { c } else { top[k] };
        bottom[k] = if c < bottom[k] { c } else { bottom[k] };
        nan[k] |= c.is_nan();
    }
    let (top, bottom) = if nan.iter().any(|&n| n) {
        (f64::NAN, f64::NAN)
    } else {
        (
            top.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            bottom.iter().copied().fold(f64::INFINITY, f64::min),
        )
    };
    let (shrink, grow) = scale(maximum(top, -bottom));
    let pairs = steps.len();
    let (p_whole, p_rest) = (pairs / RUNNING * RUNNING, pairs % RUNNING);

    // Unipolar fast path: when every sample is finite and shares a sign
    // (`bottom >= 0.0` or `top <= 0.0`), no step can cross zero (`over == 0.0`)
    // and `|a| * w` matches `±(a * w)` bit-for-bit in IEEE-754 round-to-nearest.
    if top.is_finite() && bottom.is_finite() && (bottom >= 0.0 || top <= 0.0) {
        let (mut mean, mut squares) = ([0.0; RUNNING], [0.0; RUNNING]);
        if p_whole > 0 {
            let cur_a = &current[..p_whole];
            let cur_b = &current[1..p_whole + 1];
            let w_slice = &weights[..p_whole];
            let th_slice = &thirds[..p_whole];
            for s in (0..p_whole).step_by(RUNNING) {
                for k in 0..RUNNING {
                    let a = cur_a[s + k] * shrink;
                    let b = cur_b[s + k] * shrink;
                    mean[k] += a * w_slice[s + k];
                    squares[k] += (a * a + a * b + b * b) * th_slice[s + k];
                }
            }
        }
        for k in 0..p_rest {
            let s = p_whole + k;
            let a = current[s] * shrink;
            let b = current[s + 1] * shrink;
            mean[k] += a * weights[s];
            squares[k] += (a * a + a * b + b * b) * thirds[s];
        }
        for t in pairs..current.len() {
            let k = t % RUNNING;
            mean[k] += (current[t] * shrink) * weights[t];
        }
        let scaled = joined(mean);
        // `0.0 - scaled` turns `-(+0.0)` into `+0.0`, matching
        // `joined(size) - (+0.0)` where `size` starts at `+0.0`.
        let size = if bottom >= 0.0 { scaled } else { 0.0 - scaled };
        return Sums {
            mean: scaled * grow,
            up: maximum((size + scaled) / 2.0, 0.0) * grow,
            down: maximum((size - scaled) / 2.0, 0.0) * grow,
            rms: maximum(joined(squares), 0.0).sqrt() * grow,
            top,
            bottom,
        };
    }

    // General (bipolar or non-finite) path: compute `size`, `mean`, `squares`,
    // and `across` branch-free per `RUNNING`-wide chunk so LLVM vectorizes the
    // main loop cleanly, only taking the crossing division when a chunk has at
    // least one sign change.
    let (mut size, mut mean, mut squares, mut over) = (
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
        [0.0; RUNNING],
    );
    if p_whole > 0 {
        let cur_a = &current[..p_whole];
        let cur_b = &current[1..p_whole + 1];
        let w_slice = &weights[..p_whole];
        let st_slice = &steps[..p_whole];
        let th_slice = &thirds[..p_whole];
        for s in (0..p_whole).step_by(RUNNING) {
            let mut across = [0.0; RUNNING];
            let mut abs_a = [0.0; RUNNING];
            let mut abs_b = [0.0; RUNNING];
            for k in 0..RUNNING {
                let a = cur_a[s + k] * shrink;
                let b = cur_b[s + k] * shrink;
                let w = w_slice[s + k];
                let aa = a.abs();
                abs_a[k] = aa;
                abs_b[k] = b.abs();
                size[k] += aa * w;
                mean[k] += a * w;
                squares[k] += (a * a + a * b + b * b) * th_slice[s + k];
                across[k] = -(a * b);
            }
            if (across[0] > 0.0) | (across[1] > 0.0) | (across[2] > 0.0) | (across[3] > 0.0) {
                for k in 0..RUNNING {
                    if across[k] > 0.0 {
                        over[k] += across[k] / (abs_a[k] + abs_b[k]) * st_slice[s + k];
                    }
                }
            }
        }
    }
    for k in 0..p_rest {
        let s = p_whole + k;
        let a = current[s] * shrink;
        let b = current[s + 1] * shrink;
        let w = weights[s];
        size[k] += a.abs() * w;
        mean[k] += a * w;
        squares[k] += (a * a + a * b + b * b) * thirds[s];
        let across = -(a * b);
        if across > 0.0 {
            over[k] += across / (a.abs() + b.abs()) * steps[s];
        }
    }
    // Remaining sample(s) after `pairs` (typically just the last sample).
    for t in pairs..current.len() {
        let k = t % RUNNING;
        let c = current[t] * shrink;
        let w = weights[t];
        size[k] += c.abs() * w;
        mean[k] += c * w;
    }
    // Normalize any `-0.0` in `over` to `+0.0` (matching unconditional `+ 0.0`).
    for v in &mut over {
        *v += 0.0;
    }
    let (size, scaled) = (joined(size) - joined(over), joined(mean));
    Sums {
        mean: scaled * grow,
        up: maximum((size + scaled) / 2.0, 0.0) * grow,
        down: maximum((size - scaled) / 2.0, 0.0) * grow,
        rms: maximum(joined(squares), 0.0).sqrt() * grow,
        top,
        bottom,
    }
}

/// Whether a row's current, `part`'s coefficients of each region's
/// currents (`w_row`), computed as `current`, peaks at least as high one
/// way as the other, as exact arithmetic decides it (figures.py's
/// `_higher`): as computed where its peaks are apart by more than their
/// rounding's bounds, a cheap bound of every term at the period's
/// `largest` entering current first; else held to its terms' own bound at
/// each time; and compared exactly only where that leaves it open.
fn higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    (top, bottom): (f64, f64),
    largest: f64,
    seen: &mut Seen,
) -> bool {
    let terms = part.iter().filter(|&&c| c != 0.0).count();
    let abs_sum = part.iter().map(|p| p.abs()).sum::<f64>();
    higher_with_terms(
        part,
        part.len(),
        terms,
        abs_sum,
        w_row,
        current,
        (top, bottom),
        largest,
        seen,
    )
}

#[allow(clippy::too_many_arguments)]
fn higher_with_terms<'a>(
    part: &[f64],
    regions: usize,
    terms: usize,
    abs_sum: f64,
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    (top, bottom): (f64, f64),
    largest: f64,
    seen: &mut Seen,
) -> bool {
    let computed = top >= -bottom;
    let rounding = ROUNDING * (regions + 1) as f64;
    let loose = rounding * abs_sum * largest + terms as f64 * TINY;
    let near = top.is_finite()
        && bottom.is_finite()
        && loose.is_finite()
        && (top + bottom).abs() <= 2.0 * loose;
    if !near {
        return computed;
    }
    // Each time's bound, nought only where every term is: a product that
    // underflows loses up to the least subnormal, beyond a relative bound.
    let error = bounds(part, w_row, current.len(), rounding);
    let least_most = (current.iter().zip(&error))
        .map(|(c, e)| c - e)
        .fold(f64::NEG_INFINITY, maximum);
    let most_least = (current.iter().zip(&error))
        .map(|(c, e)| c + e)
        .fold(f64::INFINITY, minimum);
    let lowest = least_most
        + (current.iter().zip(&error))
            .map(|(c, e)| c - e)
            .fold(f64::INFINITY, minimum);
    let highest = (current.iter().zip(&error))
        .map(|(c, e)| c + e)
        .fold(f64::NEG_INFINITY, maximum)
        + most_least;
    if lowest > 0.0 || highest < 0.0 {
        return lowest > 0.0;
    }
    if error.iter().all(|&e| e == 0.0) {
        return computed;
    }
    exactly_higher(part, w_row, current, &error, least_most, most_least, seen)
}

/// Whether the exact current peaks at least as high one way as the other,
/// from its values at the times where it can peak (figures.py's
/// `_exactly_higher`): a value of no error as it is, any other summed
/// exactly, first rounded once (`rounded`), and in integers where the
/// roundings of the most and the least tie and aren't 0 (`exact`).
fn exactly_higher<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    error: &[f64],
    least_most: f64,
    most_least: f64,
    seen: &mut Seen,
) -> bool {
    let most_times: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] + error[t] >= least_most)
        .collect();
    let least_times: Vec<usize> = (0..current.len())
        .filter(|&t| current[t] - error[t] <= most_least)
        .collect();
    let mut union: Vec<usize> = most_times.iter().chain(&least_times).copied().collect();
    union.sort_unstable();
    union.dedup();
    let exact_at =
        |times: &[usize], largest: bool| exact(part, w_row, current, error, times, largest);
    let Some(rounded) = rounded(part, w_row, &union, current.len()) else {
        seen.exact += 1;
        let (most, least) = (exact_at(&most_times, true), exact_at(&least_times, false));
        return most >= -least;
    };
    seen.rounded += 1;
    let exactly = |t: usize| {
        if error[t] == 0.0 {
            current[t]
        } else {
            rounded[t]
        }
    };
    let top = most_times
        .iter()
        .map(|&t| exactly(t))
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = least_times
        .iter()
        .map(|&t| exactly(t))
        .fold(f64::INFINITY, f64::min);
    // A rounding of an exact sum of doubles is 0 only where the sum is.
    if top != -bottom || top == 0.0 {
        return top >= -bottom;
    }
    seen.exact += 1;
    let tied_most: Vec<usize> = most_times
        .iter()
        .copied()
        .filter(|&t| exactly(t) == top)
        .collect();
    let tied_least: Vec<usize> = least_times
        .iter()
        .copied()
        .filter(|&t| exactly(t) == bottom)
        .collect();
    exact_at(&tied_most, true) >= -exact_at(&tied_least, false)
}

/// The exponent below which every double, and every product of two, is a
/// whole number of 2^-SCALE.
const SCALE: i64 = 2200;

/// `value`, a finite double, times 2^SCALE, a whole number.
fn scaled(value: f64) -> BigInt {
    let (mantissa, exponent) = parts(value);
    BigInt::from(mantissa) << ((exponent + SCALE) as usize)
}

/// A finite double's integer mantissa and exponent: `value` is mantissa
/// times 2^exponent, the exponent at least -1074.
fn parts(value: f64) -> (i64, i64) {
    let bits = value.to_bits();
    let sign = if bits >> 63 == 1 { -1 } else { 1 };
    let biased = ((bits >> 52) & 0x7ff) as i64;
    let fraction = (bits & ((1u64 << 52) - 1)) as i64;
    if biased == 0 {
        (sign * fraction, -1074)
    } else {
        (sign * (fraction | (1i64 << 52)), biased - 1075)
    }
}

/// The exact product of two finite doubles, times 2^SCALE.
fn product(a: f64, b: f64) -> BigInt {
    let ((ma, ea), (mb, eb)) = (parts(a), parts(b));
    BigInt::from(i128::from(ma) * i128::from(mb)) << ((ea + eb + SCALE) as usize)
}

/// The most, or the least, of the exact current at `times`, times 2^SCALE:
/// a value of no error as it is, any other summed exactly (figures.py's
/// `_exact`, its `Fraction`s whole numbers here).
fn exact<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    current: &[f64],
    error: &[f64],
    times: &[usize],
    largest: bool,
) -> BigInt {
    let mut values: Vec<BigInt> = (times.iter())
        .filter(|&&t| error[t] != 0.0)
        .map(|&t| {
            (part.iter().enumerate())
                .filter(|(_, c)| **c != 0.0)
                .map(|(region, &c)| product(c, w_row(region)[t]))
                .sum()
        })
        .collect();
    let known = (times.iter())
        .filter(|&&t| error[t] == 0.0)
        .map(|&t| current[t]);
    let known = if largest {
        known.fold(None, |m: Option<f64>, v| {
            Some(m.map_or(v, |m| maximum(m, v)))
        })
    } else {
        known.fold(None, |m: Option<f64>, v| {
            Some(m.map_or(v, |m| minimum(m, v)))
        })
    };
    if let Some(value) = known {
        values.push(scaled(value));
    }
    let chosen = if largest {
        values.into_iter().max()
    } else {
        values.into_iter().min()
    };
    chosen.unwrap_or_default()
}

/// The exact current at each of `times`, rounded once to the nearest
/// double, NaN at the others (figures.py's `_rounded`): each product's
/// exact value a double and its error, whose sum `fsum` rounds correctly.
/// None where a product or a factor is beyond the bounds of that
/// exactness, or isn't finite.
fn rounded<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    times: &[usize],
    count: usize,
) -> Option<Vec<f64>> {
    let mut found = vec![f64::NAN; count];
    let mut addends = Vec::new();
    for &t in times {
        found[t] = rounded_at(part, w_row, t, &mut addends)?;
    }
    Some(found)
}

/// The exact current at time `t`, rounded once (`rounded`), its terms'
/// products and errors gathered in `addends`; None where one is beyond the
/// bounds of that exactness or isn't finite, or their sum overflows.
fn rounded_at<'a>(
    part: &[f64],
    w_row: &dyn Fn(usize) -> &'a [f64],
    t: usize,
    addends: &mut Vec<f64>,
) -> Option<f64> {
    addends.clear();
    for (k, &a) in part.iter().enumerate() {
        if a == 0.0 {
            continue;
        }
        let b = w_row(k)[t];
        let p = a * b;
        if (p != 0.0 && p.abs() < LEAST)
            || a.abs() > MOST
            || b.abs() > MOST
            || (b != 0.0 && p == 0.0)
            || !p.is_finite()
        {
            return None;
        }
        addends.push(p);
        addends.push(a.mul_add(b, -p));
    }
    fsum(addends)
}

pub use cpython_math::fsum;

#[cfg(test)]
#[path = "figures_tests.rs"]
mod tests;
