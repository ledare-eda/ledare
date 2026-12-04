// SPDX-License-Identifier: BSD-3-Clause
// SPDX-FileCopyrightText: Copyright (c) 2005-2023, NumPy Developers

//! NumPy's operations on float64 arrays, as the checks that read the
//! electromigration check's pool computed with them, to the bit: the
//! voltage check's and the diode bias's measuring (voltages.py,
//! diode_bias.py) as they move to Rust (proposals/done/layout_in_rust.md, step
//! 16d), so that each report keeps its bytes. Each is NumPy 1.26.4's, the
//! version that requirements_lock.txt pins, on x86-64 with AVX-512, where
//! its SIMD kernels are chosen at run time, held to its bytes by a test
//! here of waveforms built to tell the orders apart (numpy_tests.rs) and by
//! one in Python against NumPy itself (signoff/numpy_test.py):
//!
//! - `sum`, `np.sum` of a contiguous array: 0.0 plus each of the array's
//!   blocks of `BUFFER` elements, the ufunc's buffer, from its first,
//!   added by NumPy's pairwise summation (`pairwise`), and not left to
//!   right; of two NaNs that an add meets, the one that NumPy's compiled
//!   add keeps (`joins`);
//! - `maximum`, `np.maximum` of two values: the first where it is NaN,
//!   else the larger, the second where they are equal, as AVX's `max`
//!   gives a zero of either sign;
//! - `max`, `np.max` of a contiguous array, the reduction of its AVX-512
//!   kernel (`max_block`), whose order gives the sign of a zero and the
//!   bits of a NaN;
//! - `argmax`, `np.argmax`: the first of the largest, or the first NaN;
//! - `add`, `subtract`, `multiply` and `divide`, NumPy's of two elements:
//!   IEEE's, and of NaNs x86's (`x86`).
//!
//! The crate gives AVX-512's bits on every CPU. NumPy's max on another,
//! AVX2's four lanes, differs only in a zero's sign and a NaN's bits, and
//! its sum of two NaNs only in which it keeps where it dispatches no AVX2,
//! so that a check's report no longer depends on the CPU that built it;
//! its argmax and element-wise maximum are the same on each. Of an invalid
//! operation, `inf - inf`, `0 * inf` or `0 / 0`, x86 gives a NaN of the
//! sign bit set and arm64 one of it clear, and of two NaN operands, a
//! signaling one among them, each keeps another, so the crate's arithmetic
//! gives x86's NaN on each (`x86`), its sum's too.
//!
//! Every other operation that the checks take of NumPy, an element's
//! magnitude or negation, is one IEEE operation of each element, the same
//! as Rust's on every CPU, as it makes no NaN.
//!
//! Derived from NumPy 1.26.4's numpy/core/src/umath/loops_utils.h.src
//! (`pairwise_sum`) and loops_minmax.dispatch.c.src (the AVX-512 max
//! reduction), Copyright (c) 2005-2023, NumPy Developers; under NumPy's
//! BSD-3-Clause licence, as third_party/licenses/README.md says.

/// The elements of a ufunc's buffer, `np.getbufsize()`'s default, by which
/// NumPy reduces an array in blocks.
pub const BUFFER: usize = 8192;

/// The lanes of an AVX-512 vector of doubles.
const LANES: usize = 8;

/// The NaN that AVX-512's horizontal reduction gives where a lane is NaN,
/// whatever the lane's NaN.
const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;

/// The NaN that x86's SSE and AVX arithmetic gives of an invalid operation
/// of two operands that aren't NaN, `inf - inf`, `0 * inf` or `0 / 0`: its
/// sign bit set, where arm64's is clear.
pub const X86_INVALID: u64 = 0xfff8_0000_0000_0000;

/// A NaN's quiet bit, which x86 and arm64 set of a signaling NaN that an
/// operation returns, its payload kept.
const QUIET: u64 = 0x0008_0000_0000_0000;

/// `found`, an IEEE operation's result of `a` and `b`, its NaN as x86's SSE
/// gives it (Intel's manual, volume 1, table 4-7): the first operand where
/// it is a NaN, else the second where it is, either quieted, its payload
/// kept; else x86's NaN where the operation was invalid. arm64 keeps a
/// signaling NaN before a quiet one, and gives its invalid NaN another
/// sign.
fn x86(found: f64, a: f64, b: f64) -> f64 {
    if a.is_nan() {
        f64::from_bits(a.to_bits() | QUIET)
    } else if b.is_nan() {
        f64::from_bits(b.to_bits() | QUIET)
    } else if found.is_nan() {
        f64::from_bits(X86_INVALID)
    } else {
        found
    }
}

/// `np.add(a, b)` of two elements, as x86 adds them (`x86`).
pub fn add(a: f64, b: f64) -> f64 {
    x86(a + b, a, b)
}

/// `np.subtract(a, b)` of two elements, as x86 subtracts them (`x86`).
pub fn subtract(a: f64, b: f64) -> f64 {
    x86(a - b, a, b)
}

/// `np.multiply(a, b)` of two elements, as x86 multiplies them (`x86`).
pub fn multiply(a: f64, b: f64) -> f64 {
    x86(a * b, a, b)
}

/// `np.divide(a, b)` of two elements, as x86 divides them (`x86`).
pub fn divide(a: f64, b: f64) -> f64 {
    x86(a / b, a, b)
}

/// `np.sum(values)` of a contiguous float64 array: 0.0, then each block of
/// `BUFFER` elements from the first, its pairwise sum added in turn, the
/// block's NaN kept where both are NaN.
pub fn sum(values: &[f64]) -> f64 {
    let mut total = 0.0;
    for block in values.chunks(BUFFER) {
        total = kept_add(total, pairwise(block, 0, Call::Top), Keep::Right);
    }
    total
}

/// Exact sparse equivalent of [`sum`] over a logical slice of length `len`
/// whose non-implicit entries are sorted `(pos, val)` pairs (`0 <= pos < len`),
/// matching [`sum`] bit-for-bit in `O(nnz * log(min(len, BUFFER)))` time and
/// `O(log(BUFFER))` stack space without allocating a dense buffer.
pub fn sum_sparse(len: usize, entries: &[(usize, f64)]) -> f64 {
    debug_assert!(entries.windows(2).all(|w| w[0].0 < w[1].0));
    debug_assert!(entries.last().is_none_or(|&(pos, _)| pos < len));
    if len == 0 || entries.is_empty() {
        return 0.0;
    }
    let mut total = 0.0;
    let mut idx = 0;
    while idx < entries.len() {
        let chunk_idx = entries[idx].0 / BUFFER;
        let start = chunk_idx * BUFFER;
        let end = len.min(start.saturating_add(BUFFER));
        let next = idx + entries[idx..].partition_point(|&(pos, _)| pos < end);
        let block = pairwise_sparse(start, end - start, &entries[idx..next], 0, Call::Top);
        total = kept_add(total, block, Keep::Right);
        idx = next;
    }
    total
}

/// Of two NaNs that an add meets, which one NumPy's compiled sum keeps,
/// quieted: x86's add keeps its first operand's, and the compiler chose
/// each add's operands' order, which a NaN's payload and sign alone show.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keep {
    Left,
    Right,
}

/// `a + b`, as one of NumPy's adds: of two NaNs, the one that `keep` names,
/// quieted, as x86's add gives it; one NaN, quieted, and every other sum,
/// IEEE's, as Rust's add gives them, with x86's NaN of `inf + -inf`
/// (`add`).
fn kept_add(a: f64, b: f64, keep: Keep) -> f64 {
    if a.is_nan() && b.is_nan() {
        let kept = if keep == Keep::Left { a } else { b };
        return f64::from_bits(kept.to_bits() | QUIET);
    }
    add(a, b)
}

/// Which call of the pairwise sum a block is: the ufunc's, of a whole
/// block of the buffer, or a split's first or second half's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Call {
    Top,
    First,
    Second,
}

/// The NaN that each of the eight running sums' joins keeps, ((0+1)+(2+3))
/// +((4+5)+(6+7)), in that order, in NumPy 1.26.4's code at `depth` of the
/// recursion and of `call`: its compiler inlined the recursion within the
/// ufunc's call and into every other depth, each copy with its own order
/// of operands, which only NaNs tell apart (numpy_tests.rs holds each).
fn joins(depth: usize, call: Call) -> [Keep; 7] {
    use Keep::{Left as L, Right as R};
    if depth == 0 {
        [L, L, L, R, L, L, L]
    } else if depth % 2 == 1 {
        [R, R, R, R, L, L, L]
    } else if call == Call::First {
        [L; 7]
    } else {
        [L, R, R, L, L, L, L]
    }
}

/// NumPy's pairwise summation of `values` (`DOUBLE_pairwise_sum`), at
/// `depth` of its recursion and of `call`: fewer than 8 in turn from -0.0;
/// at most 128 in eight running sums, of each eighth element, joined as
/// ((0+1)+(2+3))+((4+5)+(6+7)), then the rest in turn; more halved, the
/// first half's length a multiple of 8, and the halves' sums added, the
/// second's NaN kept at an even depth from 2. Its depth is the logarithm
/// of a block's length, at most `BUFFER`'s. Each add keeps the first NaN
/// of two but where `joins` and the halves' add say.
fn pairwise(values: &[f64], depth: usize, call: Call) -> f64 {
    let n = values.len();
    if n < 8 {
        let mut total = -0.0;
        for &value in values {
            total = kept_add(total, value, Keep::Left);
        }
        return total;
    }
    if n <= 128 {
        let mut r = [0.0; 8];
        r.copy_from_slice(&values[..8]);
        let whole = n - n % 8;
        let mut i = 8;
        while i < whole {
            for (j, sum) in r.iter_mut().enumerate() {
                *sum = kept_add(*sum, values[i + j], Keep::Left);
            }
            i += 8;
        }
        let k = joins(depth, call);
        let total = kept_add(
            kept_add(kept_add(r[0], r[1], k[0]), kept_add(r[2], r[3], k[1]), k[4]),
            kept_add(kept_add(r[4], r[5], k[2]), kept_add(r[6], r[7], k[3]), k[5]),
            k[6],
        );
        let mut total = total;
        for &value in &values[whole..] {
            total = kept_add(total, value, Keep::Left);
        }
        return total;
    }
    let mut half = n / 2;
    half -= half % 8;
    let keep = if depth >= 2 && depth.is_multiple_of(2) {
        Keep::Right
    } else {
        Keep::Left
    };
    kept_add(
        pairwise(&values[..half], depth + 1, Call::First),
        pairwise(&values[half..], depth + 1, Call::Second),
        keep,
    )
}

/// Sparse counterpart of [`pairwise`] over `[offset, offset + n)` (`n >= 1`),
/// short-circuiting empty all-`+0.0` subranges to `+0.0` while preserving every
/// lane addition, rounding, and NaN selection rule of [`pairwise`].
fn pairwise_sparse(
    offset: usize,
    n: usize,
    entries: &[(usize, f64)],
    depth: usize,
    call: Call,
) -> f64 {
    if entries.is_empty() {
        return 0.0;
    }
    if n < 8 {
        let mut total = -0.0;
        let mut p = 0;
        for i in 0..n {
            let val = if p < entries.len() && entries[p].0 == offset + i {
                let v = entries[p].1;
                p += 1;
                v
            } else {
                0.0
            };
            total = kept_add(total, val, Keep::Left);
        }
        return total;
    }
    if n <= 128 {
        let whole = n - n % 8;
        let rows = whole / 8;
        let mut r = [0.0; 8];
        let mut count = [0usize; 8];
        let mut p = 0;
        while p < entries.len() {
            let rel = entries[p].0 - offset;
            if rel >= whole {
                break;
            }
            let lane = rel % 8;
            let val = entries[p].1;
            if count[lane] == 0 {
                r[lane] = val;
            } else {
                r[lane] = kept_add(r[lane], val, Keep::Left);
            }
            count[lane] += 1;
            p += 1;
        }
        // Any lane with at least one omitted `+0.0` row turns all-`-0.0` into
        // `+0.0` and quiets any lone signaling NaN.
        for lane in 0..8 {
            if count[lane] > 0 && count[lane] < rows {
                r[lane] = kept_add(r[lane], 0.0, Keep::Left);
            }
        }
        let k = joins(depth, call);
        let mut total = kept_add(
            kept_add(kept_add(r[0], r[1], k[0]), kept_add(r[2], r[3], k[1]), k[4]),
            kept_add(kept_add(r[4], r[5], k[2]), kept_add(r[6], r[7], k[3]), k[5]),
            k[6],
        );
        for i in whole..n {
            let val = if p < entries.len() && entries[p].0 == offset + i {
                let v = entries[p].1;
                p += 1;
                v
            } else {
                0.0
            };
            total = kept_add(total, val, Keep::Left);
        }
        return total;
    }
    let mut half = n / 2;
    half -= half % 8;
    let mid = offset + half;
    let split = entries.partition_point(|&(pos, _)| pos < mid);
    let keep = if depth >= 2 && depth.is_multiple_of(2) {
        Keep::Right
    } else {
        Keep::Left
    };
    kept_add(
        pairwise_sparse(offset, half, &entries[..split], depth + 1, Call::First),
        pairwise_sparse(mid, n - half, &entries[split..], depth + 1, Call::Second),
        keep,
    )
}

/// `np.maximum(a, b)`: `a` where it is NaN, else the larger, `b` where
/// neither is larger or `b` is NaN, as AVX's `max` gives it (NumPy's
/// `npyv_maxn_f64`); so of 0.0 and -0.0 the second.
pub fn maximum(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b { a } else { b }
}

/// AVX's `max` of two values: `a` where it is larger, else `b`, NaN or not.
fn larger(a: f64, b: f64) -> f64 {
    if a > b { a } else { b }
}

/// `np.max(values)` of a contiguous float64 array, None of an empty one,
/// whose maximum NumPy refuses: from its first element, each block of the
/// rest within the array's blocks of `BUFFER` elements, [1, 8192), [8192,
/// 16384), ..., reduced from the maximum so far (`max_block`).
pub fn max(values: &[f64]) -> Option<f64> {
    let (&first, _) = values.split_first()?;
    let mut found = first;
    let mut start = 1;
    while start < values.len() {
        let end = values.len().min((start / BUFFER + 1) * BUFFER);
        found = max_block(found, &values[start..end]);
        start = end;
    }
    Some(found)
}

/// `values`' maximum and `from`'s, as NumPy 1.26.4's AVX-512 kernel
/// reduces a block (`simd_reduce_c_max_f64`): eight lanes of `from`; each
/// 64 values as eight vectors, joined as a tree, ((0,1),(2,3)),((4,5),
/// (6,7)), into the lanes; each 8 more into the lanes; the lanes joined,
/// the upper four into the lower, then the upper two, then the second into
/// the first, AVX's `max` at each, the canonical NaN where one is NaN; then
/// each value left in turn, the maximum so far kept where it is larger or
/// NaN.
fn max_block(from: f64, values: &[f64]) -> f64 {
    let lanes = |a: [f64; LANES], b: [f64; LANES]| -> [f64; LANES] {
        std::array::from_fn(|k| maximum(a[k], b[k]))
    };
    let vector = |at: usize| -> [f64; LANES] { std::array::from_fn(|k| values[at + k]) };
    let mut acc = [from; LANES];
    let mut i = 0;
    while values.len() - i >= 8 * LANES {
        let v: [[f64; LANES]; 8] = std::array::from_fn(|k| vector(i + LANES * k));
        let tree = lanes(
            lanes(lanes(v[0], v[1]), lanes(v[2], v[3])),
            lanes(lanes(v[4], v[5]), lanes(v[6], v[7])),
        );
        acc = lanes(acc, tree);
        i += 8 * LANES;
    }
    while values.len() - i >= LANES {
        acc = lanes(acc, vector(i));
        i += LANES;
    }
    let mut found = if acc.iter().any(|v| v.is_nan()) {
        f64::from_bits(CANONICAL_NAN)
    } else {
        let four: [f64; 4] = std::array::from_fn(|k| larger(acc[4 + k], acc[k]));
        let two: [f64; 2] = std::array::from_fn(|k| larger(four[2 + k], four[k]));
        larger(two[0], two[1])
    };
    for &value in &values[i..] {
        if !(found > value || found.is_nan()) {
            found = value;
        }
    }
    found
}

/// `np.argmax(values)`: the index of the first NaN, or else of the first
/// of the largest; None of an empty array, whose argmax NumPy refuses.
pub fn argmax(values: &[f64]) -> Option<usize> {
    if values.is_empty() {
        return None;
    }
    if let Some(nan) = values.iter().position(|v| v.is_nan()) {
        return Some(nan);
    }
    let mut best = 0;
    for (k, &value) in values.iter().enumerate().skip(1) {
        if value > values[best] {
            best = k;
        }
    }
    Some(best)
}

#[cfg(test)]
#[path = "numpy_tests.rs"]
mod tests;
