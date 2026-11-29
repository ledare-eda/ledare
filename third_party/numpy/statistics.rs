// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: Copyright (c) 2005-2023, NumPy Developers

//! Derived from NumPy 1.26.4's numpy/core/src/umath/loops_utils.h.src
//! (`pairwise_sum` of doubles), Copyright (c) 2005-2023, NumPy Developers.
//! This Rust port takes a contiguous slice and leaves out strides and
//! unrolling. See third_party/licenses/README.md.

const BLOCK: usize = 128;

/// numpy's pairwise sum of `values` (its `pairwise_sum` of doubles): fewer
/// than eight in order; up to `BLOCK` in eight accumulators, each of every
/// eighth value, added as a tree, then the rest in order; more split in two
/// at half, rounded down to a multiple of eight, each summed so.
pub fn pairwise(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 8 {
        return values.iter().fold(-0.0, |total, value| total + value);
    }
    if n <= BLOCK {
        let mut r = [0.0; 8];
        r.copy_from_slice(&values[..8]);
        let whole = n - n % 8;
        for eight in values[8..whole].chunks_exact(8) {
            for (accumulator, value) in r.iter_mut().zip(eight) {
                *accumulator += value;
            }
        }
        let tree = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        return values[whole..]
            .iter()
            .fold(tree, |total, value| total + value);
    }
    let half = n / 2;
    let half = half - half % 8;
    pairwise(&values[..half]) + pairwise(&values[half..])
}
