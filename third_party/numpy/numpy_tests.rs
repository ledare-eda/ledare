// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! NumPy's orders held to its bits: waveforms built by formulas that
//! numpy_bits.py builds alike in Python, and the bits that NumPy 1.26.4
//! gave of each on x86-64 with AVX-512, at lengths about each of the orders'
//! bounds (8 and 128 of the pairwise sum, 8 and 64 of the maximum's
//! kernel, `BUFFER` of both), where a sum left to right, or one that isn't
//! taken in the buffer's blocks, or a maximum taken in turn, gives other
//! bits; so that a test fails where the order is another.

use super::*;

const SCALE: [f64; 7] = [1.0, 10.0, 100.0, 1000.0, 1e4, 1e5, 1e6];

/// 1, then tiny values that 1 absorbs where they're added to it one by one.
fn tiny_after_one(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            if i == 0 {
                1.0
            } else {
                1e-16 * (1 + i % 3) as f64
            }
        })
        .collect()
}

/// Values of either sign, of magnitudes across six decades.
fn alternating(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            sign / (i + 1) as f64 * SCALE[i % 7]
        })
        .collect()
}

/// Zeros of either sign among negative values, whose maximum is a zero
/// whose sign the reduction's order gives.
fn zeros(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            if i % 4 == 1 {
                0.0
            } else if i % 4 == 3 || i % 7 == 0 {
                -0.0
            } else {
                -(1.0 + i as f64)
            }
        })
        .collect()
}

/// `zeros`, each zero's sign the other.
fn zeros_shifted(n: usize) -> Vec<f64> {
    zeros(n)
        .into_iter()
        .map(|v| if v == 0.0 { -v } else { v })
        .collect()
}

fn formula(name: &str) -> fn(usize) -> Vec<f64> {
    match name {
        "tiny_after_one" => tiny_after_one,
        "alternating" => alternating,
        "zeros" => zeros,
        "zeros_shifted" => zeros_shifted,
        _ => unreachable!("{name}"),
    }
}

/// Of each waveform, NumPy's sum's bits, and whether a sum left to right
/// gives others, and whether a pairwise sum of the whole array does.
const SUMS: &[(&str, usize, u64, bool, bool)] = &[
    ("tiny_after_one", 1, 0x3ff0000000000000, false, false),
    ("tiny_after_one", 7, 0x3ff0000000000004, false, false),
    ("tiny_after_one", 8, 0x3ff0000000000007, true, false),
    ("tiny_after_one", 9, 0x3ff0000000000008, true, false),
    ("tiny_after_one", 128, 0x3ff000000000006f, true, false),
    ("tiny_after_one", 129, 0x3ff0000000000072, true, false),
    ("tiny_after_one", 130, 0x3ff0000000000072, true, false),
    ("tiny_after_one", 257, 0x3ff00000000000e3, true, false),
    ("tiny_after_one", 8192, 0x3ff0000000001cce, true, false),
    ("tiny_after_one", 8193, 0x3ff0000000001ccf, true, true),
    ("tiny_after_one", 20000, 0x3ff000000000465a, true, true),
    ("alternating", 1, 0x3ff0000000000000, false, false),
    ("alternating", 7, 0x40ff3e1cf3cf3cf3, false, false),
    ("alternating", 8, 0x40ff3e1af3cf3cf3, false, false),
    ("alternating", 9, 0x40ff3e2cbaebaeba, false, false),
    ("alternating", 128, 0x40f4bc57e591f782, true, false),
    ("alternating", 129, 0x40f4bc644cc3944c, true, false),
    ("alternating", 130, 0x40f4bbe939125938, true, false),
    ("alternating", 257, 0x40f52a7d32ffcd66, false, false),
    ("alternating", 8192, 0x40f593f0fde49bd5, true, false),
    ("alternating", 8193, 0x40f593f12fe30be1, true, false),
    ("alternating", 20000, 0x40f598d435a02630, true, false),
];

/// Of each waveform, NumPy's maximum's bits and its argmax.
const MAXIMA: &[(&str, usize, u64, usize)] = &[
    ("zeros", 1, 0x8000000000000000, 0),
    ("zeros", 7, 0x0000000000000000, 0),
    ("zeros", 8, 0x8000000000000000, 0),
    ("zeros", 9, 0x8000000000000000, 0),
    ("zeros", 128, 0x8000000000000000, 0),
    ("zeros", 129, 0x8000000000000000, 0),
    ("zeros", 130, 0x0000000000000000, 0),
    ("zeros", 257, 0x8000000000000000, 0),
    ("zeros", 8192, 0x8000000000000000, 0),
    ("zeros", 8193, 0x8000000000000000, 0),
    ("zeros", 20000, 0x0000000000000000, 0),
    ("zeros", 16, 0x8000000000000000, 0),
    ("zeros", 17, 0x8000000000000000, 0),
    ("zeros", 63, 0x0000000000000000, 0),
    ("zeros", 64, 0x8000000000000000, 0),
    ("zeros", 65, 0x8000000000000000, 0),
    ("zeros", 72, 0x8000000000000000, 0),
    ("zeros", 73, 0x8000000000000000, 0),
    ("zeros_shifted", 1, 0x0000000000000000, 0),
    ("zeros_shifted", 7, 0x8000000000000000, 0),
    ("zeros_shifted", 8, 0x0000000000000000, 0),
    ("zeros_shifted", 9, 0x0000000000000000, 0),
    ("zeros_shifted", 128, 0x0000000000000000, 0),
    ("zeros_shifted", 129, 0x0000000000000000, 0),
    ("zeros_shifted", 130, 0x8000000000000000, 0),
    ("zeros_shifted", 257, 0x0000000000000000, 0),
    ("zeros_shifted", 8192, 0x0000000000000000, 0),
    ("zeros_shifted", 8193, 0x0000000000000000, 0),
    ("zeros_shifted", 20000, 0x8000000000000000, 0),
    ("zeros_shifted", 16, 0x0000000000000000, 0),
    ("zeros_shifted", 17, 0x0000000000000000, 0),
    ("zeros_shifted", 63, 0x8000000000000000, 0),
    ("zeros_shifted", 64, 0x0000000000000000, 0),
    ("zeros_shifted", 65, 0x0000000000000000, 0),
    ("zeros_shifted", 72, 0x0000000000000000, 0),
    ("zeros_shifted", 73, 0x0000000000000000, 0),
];

fn in_turn(values: &[f64]) -> f64 {
    let mut total = 0.0;
    for value in values {
        total += value;
    }
    total
}

#[test]
fn sums_as_numpy_sums() {
    for &(name, n, bits, naive, unchunked) in SUMS {
        let values = formula(name)(n);
        assert_eq!(sum(&values).to_bits(), bits, "{name} of {n}");
        assert_eq!(in_turn(&values).to_bits() != bits, naive, "{name} of {n}");
        assert_eq!(
            (0.0 + pairwise(&values, 0, Call::Top)).to_bits() != bits,
            unchunked,
            "{name} of {n}"
        );
    }
    // The orders' bounds tell the sums apart: one left to right, and one
    // that isn't taken in the buffer's blocks.
    assert!(SUMS.iter().any(|case| case.3));
    assert!(SUMS.iter().any(|case| case.4));
    // An empty array's is 0.0, as is a sum of -0.0s: NumPy's starts at it.
    assert_eq!(sum(&[]).to_bits(), 0.0f64.to_bits());
    assert_eq!(sum(&[-0.0, -0.0]).to_bits(), 0.0f64.to_bits());
}

/// The maximum taken in turn, the later of two equal values kept.
fn max_in_turn(values: &[f64]) -> f64 {
    let mut found = values[0];
    for &value in &values[1..] {
        found = maximum(found, value);
    }
    found
}

#[test]
fn maxima_as_numpy_reduces_them() {
    let mut told_apart = 0;
    for &(name, n, bits, at) in MAXIMA {
        let values = formula(name)(n);
        assert_eq!(max(&values).map(f64::to_bits), Some(bits), "{name} of {n}");
        assert_eq!(argmax(&values), Some(at), "{name} of {n}");
        told_apart += usize::from(max_in_turn(&values).to_bits() != bits);
    }
    // The kernel's order tells some apart from a maximum taken in turn.
    assert!(told_apart > 0);
    assert_eq!(max(&[]), None);
    assert_eq!(argmax(&[]), None);
}

/// Waveforms of 0.0 ("+"), -0.0 ("-") and -1.0 ("n"), and the bits of
/// NumPy's maximum of each: together, they tell its reduction apart from
/// each with one of its orders the other, the vectors' or the lanes'
/// operands, the tree's, or each of the lanes' joins (max_patterns.py
/// found them).
const PATTERNS: &[(&str, u64)] = &[
    ("n---n-++--n+-n+n", 0x0000000000000000),
    (
        "nnn+nn-nn+nn-nn+++-n--n-+-n-n+n+n--nn---+++n+++n+-n---n+n+--++++++-n+n--n-+nn+--+++--n-n-+--n++n++-+-++-nnn-+-n+-++-n-nn--++-+---",
        0x0000000000000000,
    ),
    ("---nn+nn+-n+n+-++", 0x8000000000000000),
    ("-n+-nn-+-", 0x0000000000000000),
    ("n+n+n-nn-", 0x8000000000000000),
];

#[test]
fn the_lanes_in_numpys_order() {
    for &(pattern, bits) in PATTERNS {
        let values: Vec<f64> = pattern
            .chars()
            .map(|c| match c {
                '+' => 0.0,
                '-' => -0.0,
                _ => -1.0,
            })
            .collect();
        assert_eq!(max(&values).map(f64::to_bits), Some(bits), "{pattern}");
    }
}

#[test]
fn a_nan_as_numpy_gives_it() {
    let payload = f64::from_bits(0x7ff8_0000_0000_0123);
    // A NaN that the kernel's lanes hold is the canonical NaN; one that
    // its last values in turn meet, its own.
    for (n, at, bits) in [
        (2, 1, 0x7ff8_0000_0000_0123),
        (10, 3, CANONICAL_NAN),
        (10, 9, 0x7ff8_0000_0000_0123),
        (17, 16, CANONICAL_NAN),
        (70, 5, CANONICAL_NAN),
        (70, 69, 0x7ff8_0000_0000_0123),
    ] {
        let mut values: Vec<f64> = (0..n).map(|i| i as f64).collect();
        values[at] = payload;
        assert_eq!(max(&values).map(f64::to_bits), Some(bits), "{n} at {at}");
        assert_eq!(argmax(&values), Some(at));
    }
    let negative = f64::from_bits(0xfff8_0000_0000_0456);
    assert_eq!(
        max(&[1.0, negative, 5.0]).map(f64::to_bits),
        Some(negative.to_bits())
    );
    // np.maximum: the second of equal zeros; the first's NaN, or else the
    // second's.
    assert_eq!(maximum(0.0, -0.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(maximum(-0.0, 0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(maximum(payload, 1.0).to_bits(), payload.to_bits());
    assert_eq!(maximum(1.0, negative).to_bits(), negative.to_bits());
}

/// Of waveforms of zeros with a quiet NaN, `0x7ff8_0000_0000_0123`, at
/// the first index and a signaling one, `0xfff0_0000_0000_0456`, at the
/// second, NumPy's sum's bits: of each of its adds, the small blocks', a
/// leaf's joins and tail at each depth and of either half, each split's
/// at each depth and the buffer's blocks', which NaN it keeps (numpy.rs's
/// `joins`).
const NAN_PAIRS: &[(usize, usize, usize, u64)] = &[
    (5, 1, 3, 0x7ff8000000000123),
    (5, 3, 1, 0xfff8000000000456),
    (64, 0, 1, 0x7ff8000000000123),
    (64, 0, 2, 0x7ff8000000000123),
    (64, 0, 3, 0x7ff8000000000123),
    (64, 0, 4, 0x7ff8000000000123),
    (64, 0, 5, 0x7ff8000000000123),
    (64, 0, 6, 0x7ff8000000000123),
    (64, 0, 7, 0x7ff8000000000123),
    (64, 1, 0, 0xfff8000000000456),
    (64, 1, 2, 0x7ff8000000000123),
    (64, 1, 3, 0x7ff8000000000123),
    (64, 1, 4, 0x7ff8000000000123),
    (64, 1, 5, 0x7ff8000000000123),
    (64, 1, 6, 0x7ff8000000000123),
    (64, 1, 7, 0x7ff8000000000123),
    (64, 2, 0, 0xfff8000000000456),
    (64, 2, 1, 0xfff8000000000456),
    (64, 2, 3, 0x7ff8000000000123),
    (64, 2, 4, 0x7ff8000000000123),
    (64, 2, 5, 0x7ff8000000000123),
    (64, 2, 6, 0x7ff8000000000123),
    (64, 2, 7, 0x7ff8000000000123),
    (64, 3, 0, 0xfff8000000000456),
    (64, 3, 1, 0xfff8000000000456),
    (64, 3, 2, 0xfff8000000000456),
    (64, 3, 4, 0x7ff8000000000123),
    (64, 3, 5, 0x7ff8000000000123),
    (64, 3, 6, 0x7ff8000000000123),
    (64, 3, 7, 0x7ff8000000000123),
    (64, 4, 0, 0xfff8000000000456),
    (64, 4, 1, 0xfff8000000000456),
    (64, 4, 2, 0xfff8000000000456),
    (64, 4, 3, 0xfff8000000000456),
    (64, 4, 5, 0x7ff8000000000123),
    (64, 4, 6, 0x7ff8000000000123),
    (64, 4, 7, 0x7ff8000000000123),
    (64, 5, 0, 0xfff8000000000456),
    (64, 5, 1, 0xfff8000000000456),
    (64, 5, 2, 0xfff8000000000456),
    (64, 5, 3, 0xfff8000000000456),
    (64, 5, 4, 0xfff8000000000456),
    (64, 5, 6, 0x7ff8000000000123),
    (64, 5, 7, 0x7ff8000000000123),
    (64, 6, 0, 0xfff8000000000456),
    (64, 6, 1, 0xfff8000000000456),
    (64, 6, 2, 0xfff8000000000456),
    (64, 6, 3, 0xfff8000000000456),
    (64, 6, 4, 0xfff8000000000456),
    (64, 6, 5, 0xfff8000000000456),
    (64, 6, 7, 0xfff8000000000456),
    (64, 7, 0, 0xfff8000000000456),
    (64, 7, 1, 0xfff8000000000456),
    (64, 7, 2, 0xfff8000000000456),
    (64, 7, 3, 0xfff8000000000456),
    (64, 7, 4, 0xfff8000000000456),
    (64, 7, 5, 0xfff8000000000456),
    (64, 7, 6, 0x7ff8000000000123),
    (70, 2, 68, 0x7ff8000000000123),
    (70, 68, 2, 0xfff8000000000456),
    (200, 0, 1, 0xfff8000000000456),
    (200, 1, 0, 0x7ff8000000000123),
    (200, 2, 3, 0xfff8000000000456),
    (200, 3, 2, 0x7ff8000000000123),
    (200, 4, 5, 0xfff8000000000456),
    (200, 5, 4, 0x7ff8000000000123),
    (200, 6, 7, 0xfff8000000000456),
    (200, 7, 6, 0x7ff8000000000123),
    (200, 0, 2, 0x7ff8000000000123),
    (200, 2, 0, 0xfff8000000000456),
    (200, 4, 6, 0x7ff8000000000123),
    (200, 6, 4, 0xfff8000000000456),
    (200, 0, 4, 0x7ff8000000000123),
    (200, 4, 0, 0xfff8000000000456),
    (200, 96, 97, 0xfff8000000000456),
    (200, 97, 96, 0x7ff8000000000123),
    (200, 98, 99, 0xfff8000000000456),
    (200, 99, 98, 0x7ff8000000000123),
    (200, 100, 101, 0xfff8000000000456),
    (200, 101, 100, 0x7ff8000000000123),
    (200, 102, 103, 0xfff8000000000456),
    (200, 103, 102, 0x7ff8000000000123),
    (200, 96, 98, 0x7ff8000000000123),
    (200, 98, 96, 0xfff8000000000456),
    (200, 100, 102, 0x7ff8000000000123),
    (200, 102, 100, 0xfff8000000000456),
    (200, 96, 100, 0x7ff8000000000123),
    (200, 100, 96, 0xfff8000000000456),
    (400, 0, 1, 0x7ff8000000000123),
    (400, 1, 0, 0xfff8000000000456),
    (400, 2, 3, 0x7ff8000000000123),
    (400, 3, 2, 0xfff8000000000456),
    (400, 4, 5, 0x7ff8000000000123),
    (400, 5, 4, 0xfff8000000000456),
    (400, 6, 7, 0x7ff8000000000123),
    (400, 7, 6, 0xfff8000000000456),
    (400, 0, 2, 0x7ff8000000000123),
    (400, 2, 0, 0xfff8000000000456),
    (400, 4, 6, 0x7ff8000000000123),
    (400, 6, 4, 0xfff8000000000456),
    (400, 0, 4, 0x7ff8000000000123),
    (400, 4, 0, 0xfff8000000000456),
    (400, 100, 101, 0xfff8000000000456),
    (400, 101, 100, 0x7ff8000000000123),
    (400, 102, 103, 0x7ff8000000000123),
    (400, 103, 102, 0xfff8000000000456),
    (400, 104, 105, 0x7ff8000000000123),
    (400, 105, 104, 0xfff8000000000456),
    (400, 106, 107, 0xfff8000000000456),
    (400, 107, 106, 0x7ff8000000000123),
    (400, 100, 102, 0x7ff8000000000123),
    (400, 102, 100, 0xfff8000000000456),
    (400, 104, 106, 0x7ff8000000000123),
    (400, 106, 104, 0xfff8000000000456),
    (400, 100, 104, 0xfff8000000000456),
    (400, 104, 100, 0x7ff8000000000123),
    (400, 200, 201, 0x7ff8000000000123),
    (400, 201, 200, 0xfff8000000000456),
    (400, 202, 203, 0x7ff8000000000123),
    (400, 203, 202, 0xfff8000000000456),
    (400, 204, 205, 0x7ff8000000000123),
    (400, 205, 204, 0xfff8000000000456),
    (400, 206, 207, 0x7ff8000000000123),
    (400, 207, 206, 0xfff8000000000456),
    (400, 200, 202, 0x7ff8000000000123),
    (400, 202, 200, 0xfff8000000000456),
    (400, 204, 206, 0x7ff8000000000123),
    (400, 206, 204, 0xfff8000000000456),
    (400, 200, 204, 0x7ff8000000000123),
    (400, 204, 200, 0xfff8000000000456),
    (400, 300, 301, 0xfff8000000000456),
    (400, 301, 300, 0x7ff8000000000123),
    (400, 302, 303, 0x7ff8000000000123),
    (400, 303, 302, 0xfff8000000000456),
    (400, 304, 305, 0x7ff8000000000123),
    (400, 305, 304, 0xfff8000000000456),
    (400, 306, 307, 0xfff8000000000456),
    (400, 307, 306, 0x7ff8000000000123),
    (400, 300, 302, 0x7ff8000000000123),
    (400, 302, 300, 0xfff8000000000456),
    (400, 304, 306, 0x7ff8000000000123),
    (400, 306, 304, 0xfff8000000000456),
    (400, 300, 304, 0xfff8000000000456),
    (400, 304, 300, 0x7ff8000000000123),
    (900, 0, 1, 0xfff8000000000456),
    (900, 1, 0, 0x7ff8000000000123),
    (900, 2, 3, 0xfff8000000000456),
    (900, 3, 2, 0x7ff8000000000123),
    (900, 4, 5, 0xfff8000000000456),
    (900, 5, 4, 0x7ff8000000000123),
    (900, 6, 7, 0xfff8000000000456),
    (900, 7, 6, 0x7ff8000000000123),
    (900, 0, 2, 0x7ff8000000000123),
    (900, 2, 0, 0xfff8000000000456),
    (900, 4, 6, 0x7ff8000000000123),
    (900, 6, 4, 0xfff8000000000456),
    (900, 0, 4, 0x7ff8000000000123),
    (900, 4, 0, 0xfff8000000000456),
    (900, 112, 113, 0xfff8000000000456),
    (900, 113, 112, 0x7ff8000000000123),
    (900, 114, 115, 0xfff8000000000456),
    (900, 115, 114, 0x7ff8000000000123),
    (900, 116, 117, 0xfff8000000000456),
    (900, 117, 116, 0x7ff8000000000123),
    (900, 118, 119, 0xfff8000000000456),
    (900, 119, 118, 0x7ff8000000000123),
    (900, 112, 114, 0x7ff8000000000123),
    (900, 114, 112, 0xfff8000000000456),
    (900, 116, 118, 0x7ff8000000000123),
    (900, 118, 116, 0xfff8000000000456),
    (900, 112, 116, 0x7ff8000000000123),
    (900, 116, 112, 0xfff8000000000456),
    (900, 224, 225, 0xfff8000000000456),
    (900, 225, 224, 0x7ff8000000000123),
    (900, 226, 227, 0xfff8000000000456),
    (900, 227, 226, 0x7ff8000000000123),
    (900, 228, 229, 0xfff8000000000456),
    (900, 229, 228, 0x7ff8000000000123),
    (900, 230, 231, 0xfff8000000000456),
    (900, 231, 230, 0x7ff8000000000123),
    (900, 224, 226, 0x7ff8000000000123),
    (900, 226, 224, 0xfff8000000000456),
    (900, 228, 230, 0x7ff8000000000123),
    (900, 230, 228, 0xfff8000000000456),
    (900, 224, 228, 0x7ff8000000000123),
    (900, 228, 224, 0xfff8000000000456),
    (900, 336, 337, 0xfff8000000000456),
    (900, 337, 336, 0x7ff8000000000123),
    (900, 338, 339, 0xfff8000000000456),
    (900, 339, 338, 0x7ff8000000000123),
    (900, 340, 341, 0xfff8000000000456),
    (900, 341, 340, 0x7ff8000000000123),
    (900, 342, 343, 0xfff8000000000456),
    (900, 343, 342, 0x7ff8000000000123),
    (900, 336, 338, 0x7ff8000000000123),
    (900, 338, 336, 0xfff8000000000456),
    (900, 340, 342, 0x7ff8000000000123),
    (900, 342, 340, 0xfff8000000000456),
    (900, 336, 340, 0x7ff8000000000123),
    (900, 340, 336, 0xfff8000000000456),
    (900, 448, 449, 0xfff8000000000456),
    (900, 449, 448, 0x7ff8000000000123),
    (900, 450, 451, 0xfff8000000000456),
    (900, 451, 450, 0x7ff8000000000123),
    (900, 452, 453, 0xfff8000000000456),
    (900, 453, 452, 0x7ff8000000000123),
    (900, 454, 455, 0xfff8000000000456),
    (900, 455, 454, 0x7ff8000000000123),
    (900, 448, 450, 0x7ff8000000000123),
    (900, 450, 448, 0xfff8000000000456),
    (900, 452, 454, 0x7ff8000000000123),
    (900, 454, 452, 0xfff8000000000456),
    (900, 448, 452, 0x7ff8000000000123),
    (900, 452, 448, 0xfff8000000000456),
    (900, 560, 561, 0xfff8000000000456),
    (900, 561, 560, 0x7ff8000000000123),
    (900, 562, 563, 0xfff8000000000456),
    (900, 563, 562, 0x7ff8000000000123),
    (900, 564, 565, 0xfff8000000000456),
    (900, 565, 564, 0x7ff8000000000123),
    (900, 566, 567, 0xfff8000000000456),
    (900, 567, 566, 0x7ff8000000000123),
    (900, 560, 562, 0x7ff8000000000123),
    (900, 562, 560, 0xfff8000000000456),
    (900, 564, 566, 0x7ff8000000000123),
    (900, 566, 564, 0xfff8000000000456),
    (900, 560, 564, 0x7ff8000000000123),
    (900, 564, 560, 0xfff8000000000456),
    (900, 672, 673, 0xfff8000000000456),
    (900, 673, 672, 0x7ff8000000000123),
    (900, 674, 675, 0xfff8000000000456),
    (900, 675, 674, 0x7ff8000000000123),
    (900, 676, 677, 0xfff8000000000456),
    (900, 677, 676, 0x7ff8000000000123),
    (900, 678, 679, 0xfff8000000000456),
    (900, 679, 678, 0x7ff8000000000123),
    (900, 672, 674, 0x7ff8000000000123),
    (900, 674, 672, 0xfff8000000000456),
    (900, 676, 678, 0x7ff8000000000123),
    (900, 678, 676, 0xfff8000000000456),
    (900, 672, 676, 0x7ff8000000000123),
    (900, 676, 672, 0xfff8000000000456),
    (900, 784, 785, 0xfff8000000000456),
    (900, 785, 784, 0x7ff8000000000123),
    (900, 786, 787, 0xfff8000000000456),
    (900, 787, 786, 0x7ff8000000000123),
    (900, 788, 789, 0xfff8000000000456),
    (900, 789, 788, 0x7ff8000000000123),
    (900, 790, 791, 0xfff8000000000456),
    (900, 791, 790, 0x7ff8000000000123),
    (900, 784, 786, 0x7ff8000000000123),
    (900, 786, 784, 0xfff8000000000456),
    (900, 788, 790, 0x7ff8000000000123),
    (900, 790, 788, 0xfff8000000000456),
    (900, 784, 788, 0x7ff8000000000123),
    (900, 788, 784, 0xfff8000000000456),
    (200, 0, 199, 0x7ff8000000000123),
    (200, 199, 0, 0xfff8000000000456),
    (200, 50, 150, 0x7ff8000000000123),
    (200, 150, 50, 0xfff8000000000456),
    (400, 0, 399, 0x7ff8000000000123),
    (400, 399, 0, 0xfff8000000000456),
    (400, 100, 300, 0x7ff8000000000123),
    (400, 300, 100, 0xfff8000000000456),
    (900, 0, 899, 0x7ff8000000000123),
    (900, 899, 0, 0xfff8000000000456),
    (900, 225, 675, 0x7ff8000000000123),
    (900, 675, 225, 0xfff8000000000456),
    (1800, 0, 1799, 0x7ff8000000000123),
    (1800, 1799, 0, 0xfff8000000000456),
    (1800, 450, 1350, 0x7ff8000000000123),
    (1800, 1350, 450, 0xfff8000000000456),
    (3600, 0, 3599, 0x7ff8000000000123),
    (3600, 3599, 0, 0xfff8000000000456),
    (3600, 900, 2700, 0x7ff8000000000123),
    (3600, 2700, 900, 0xfff8000000000456),
    (8000, 0, 7999, 0x7ff8000000000123),
    (8000, 7999, 0, 0xfff8000000000456),
    (8000, 2000, 6000, 0x7ff8000000000123),
    (8000, 6000, 2000, 0xfff8000000000456),
    (16385, 100, 8300, 0xfff8000000000456),
    (16385, 8300, 100, 0x7ff8000000000123),
    (16385, 16384, 5, 0x7ff8000000000123),
    (8193, 8192, 3, 0x7ff8000000000123),
];

#[test]
fn of_two_nans_the_one_that_numpy_keeps() {
    let mut firsts = 0;
    for &(n, i, j, bits) in NAN_PAIRS {
        let mut values = vec![0.0; n];
        values[i] = f64::from_bits(0x7ff8_0000_0000_0123);
        values[j] = f64::from_bits(0xfff0_0000_0000_0456);
        assert_eq!(sum(&values).to_bits(), bits, "{n}: {i} and {j}");
        firsts += usize::from(bits == 0x7ff8_0000_0000_0123);
    }
    // Each is kept by some adds, the signaling one quieted: so that an add
    // that keeps either alone fails here.
    assert!(firsts > 0 && firsts < NAN_PAIRS.len());
    assert!(NAN_PAIRS.iter().any(|case| case.3 == 0xfff8_0000_0000_0456));
}

/// An invalid operation of two operands that aren't NaN gives x86's NaN,
/// its sign bit set, on every CPU, where arm64's has it clear; and every
/// other result is IEEE's.
#[test]
fn an_invalid_operation_gives_x86s_nan() {
    let inf = f64::INFINITY;
    let invalid = [
        add(inf, -inf),
        add(-inf, inf),
        subtract(inf, inf),
        subtract(-inf, -inf),
        multiply(0.0, inf),
        multiply(-inf, -0.0),
        divide(0.0, -0.0),
        divide(-inf, inf),
    ];
    for found in invalid {
        assert_eq!(found.to_bits(), X86_INVALID);
    }
    assert_eq!(add(inf, 1.0), inf);
    assert_eq!(subtract(1.0, inf), -inf);
    assert_eq!(multiply(-0.0, 2.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(divide(1.0, -0.0), -inf);
    assert_eq!(subtract(0.1, 0.3), 0.1 - 0.3);
}

/// x86 SSE's rule of NaN operands, written out over bits (Intel's manual,
/// volume 1, table 4-7): the first operand where it is a NaN, else the
/// second where it is, either quieted, its payload kept.
fn x86_rule(a: u64, b: u64) -> u64 {
    let nan = |bits: u64| f64::from_bits(bits).is_nan();
    if nan(a) {
        a | 0x0008_0000_0000_0000
    } else {
        b | 0x0008_0000_0000_0000
    }
}

/// Of NaN operands of every class, quiet and signaling of either sign,
/// with each other and with values, in each order, each operation gives
/// x86's NaN (`x86_rule`), where arm64 keeps a signaling NaN before a
/// quiet one: a quiet anode and a signaling cathode, 0x7ff8...123 less
/// 0xfff0...abc, is 0x7ff8...123 (commit 6873e8e68).
#[test]
fn nan_operands_give_x86s_nan() {
    let nans = [
        0x7ff8_0000_0000_0123_u64,
        0xfff8_0000_0000_0456,
        0x7ff0_0000_0000_0789,
        0xfff0_0000_0000_0abc,
    ];
    let values = [0.0, -0.0, 1.0, f64::INFINITY, f64::NEG_INFINITY, 5e-324].map(f64::to_bits);
    let ops: [fn(f64, f64) -> f64; 4] = [add, subtract, multiply, divide];
    for op in ops {
        for &a in nans.iter().chain(&values) {
            for &b in nans.iter().chain(&values) {
                if !f64::from_bits(a).is_nan() && !f64::from_bits(b).is_nan() {
                    continue;
                }
                let found = op(f64::from_bits(a), f64::from_bits(b)).to_bits();
                assert_eq!(found, x86_rule(a, b), "{a:#x} {b:#x}");
            }
        }
    }
    let (quiet, signaling) = (f64::from_bits(nans[0]), f64::from_bits(nans[3]));
    assert_eq!(subtract(quiet, signaling).to_bits(), 0x7ff8_0000_0000_0123);
    assert_eq!(subtract(signaling, quiet).to_bits(), 0xfff8_0000_0000_0abc);
}

/// A sum that meets two infinities of either sign is x86's NaN, at each
/// of the pairwise sum's adds and the blocks' (`kept_add`).
#[test]
fn a_sum_of_opposite_infinities_is_x86s_nan() {
    let inf = f64::INFINITY;
    for n in [2, 9, 130, BUFFER + 1] {
        let mut values = vec![1.0; n];
        values[0] = inf;
        values[n - 1] = -inf;
        assert_eq!(sum(&values).to_bits(), X86_INVALID, "{n}");
    }
}
