// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Python's true division of ints, held to Python's own quotients (each
//! as `float.hex` writes it), past 2**53 among them, where rounding twice
//! would differ.

use super::*;

#[test]
fn a_quotient_rounded_once_as_python_rounds_it() {
    // (n, n / 1000 in Python, as its bits)
    let cases: &[(i128, u64)] = &[
        (0, 0x0000000000000000),
        (1, 0x3f50624dd2f1a9fc),
        (-1, 0xbf50624dd2f1a9fc),
        (999, 0x3feff7ced916872b),
        (1000, 0x3ff0000000000000),
        (1001, 0x3ff004189374bc6a),
        (9007199254740991, 0x42a0624dd2f1a9fb),
        (9007199254740992, 0x42a0624dd2f1a9fc),
        (9007199254740993, 0x42a0624dd2f1a9fc),
        (9007199254740995, 0x42a0624dd2f1a9fd),
        (1152921504606846977, 0x4310624dd2f1a9fc),
        (-1152921504606846977, 0xc310624dd2f1a9fc),
        (9223372036854775807, 0x4340624dd2f1a9fc),
        (-9223372036854775808, 0xc340624dd2f1a9fc),
        (19807040619342712359383728129, 0x4530624dd2d0e560),
        (-19807040619342712361531211776, 0xc530624dd2d0e560),
        (12345678901234567891, 0x4345ee2a2eb5a5c4),
        (9903520314283043298704622068, 0x4520624dd2f1a9fc),
        (85070591730234615865843651857942065209, 0x4730624dd2f1a9fc),
        // 2**53 + 1.001: just past the tie of 2**53 and the next double,
        // which only the remainder's sticky bit tells from the tie itself.
        (9007199254740993001, 0x4340000000000001),
    ];
    for &(n, bits) in cases {
        assert_eq!(true_division(n, 1000).to_bits(), bits, "{n} / 1000");
    }
    // Rounding twice differs here: Python's, not the double of the double.
    let n: i128 = (1 << 53) + 3;
    assert_ne!(true_division(n, 1000), n as f64 / 1000.0);
}

#[test]
fn a_quotient_of_any_divisor_as_python_rounds_it() {
    // (n, d, n / d in Python, as its bits): divisors past 2**53, negative
    // ones, and a zero's sign of a negative divisor.
    let cases: &[(i128, i128, u64)] = &[
        (1152921504606846976001, 280, 0x43cc924924924925),
        (
            42535295865117307932921825928971026431,
            -9223372036854775807,
            0xc3d0000000000000,
        ),
        (1, 9223372036854775807, 0x3c00000000000000),
        (-7, 3, 0xc002aaaaaaaaaaab),
        (9007199254740993, 9007199254740995, 0x3feffffffffffffe),
        (0, -5, 0x8000000000000000),
        (
            10000000000000000000000000000000000000,
            999999999999,
            0x45208b2a2c2814c1,
        ),
    ];
    for &(n, d, bits) in cases {
        assert_eq!(true_division_by(n, d).to_bits(), bits, "{n} / {d}");
    }
}
