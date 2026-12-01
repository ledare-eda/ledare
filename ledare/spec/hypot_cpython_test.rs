// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The expectation core's `hypot` and a sensitivity's worsts, held to
//! CPython 3.12's `math.hypot` to the bit on the random vectors of
//! //ledare:testdata/hypot_cpython.commented.txt, which ledare/testdata/hypot_cpython.py
//! wrote once with the repository's interpreter, so that the test needs no
//! Python.

use expectations::gradients::{Sensitivity, hypot};

/// Each vector of the file and CPython's length of it.
fn cases() -> Vec<(Vec<f64>, f64)> {
    include_str!("../testdata/hypot_cpython.commented.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let (coordinates, length) = line.split_once('=').expect("a line's '='");
            let value = |bits: &str| {
                f64::from_bits(u64::from_str_radix(bits, 16).expect("hexadecimal bits"))
            };
            (
                coordinates.split_whitespace().map(value).collect(),
                value(length.trim()),
            )
        })
        .collect()
}

#[test]
fn hypot_is_cpythons_to_the_bit() {
    let cases = cases();
    assert!(cases.len() >= 600, "{} vectors", cases.len());
    for (coordinates, length) in &cases {
        assert_eq!(
            hypot(coordinates).to_bits(),
            length.to_bits(),
            "{coordinates:?}"
        );
    }
}

#[test]
fn the_worsts_are_cpythons_lengths_and_their_sum() {
    let pairs: Vec<_> = cases()
        .into_iter()
        .filter(|(coordinates, _)| coordinates.len() == 2)
        .collect();
    assert!(pairs.len() >= 400, "{} pairs", pairs.len());
    for window in pairs.windows(2) {
        let [(nmos, nmos_length), (pmos, pmos_length)] = window else {
            unreachable!()
        };
        let sensitivity = Sensitivity {
            nmos_x: nmos[0],
            nmos_y: nmos[1],
            pmos_x: pmos[0],
            pmos_y: pmos[1],
        };
        assert_eq!(
            sensitivity.nmos().to_bits(),
            nmos_length.to_bits(),
            "{nmos:?}"
        );
        assert_eq!(
            sensitivity.pmos().to_bits(),
            pmos_length.to_bits(),
            "{pmos:?}"
        );
        assert_eq!(
            sensitivity.worst().to_bits(),
            (nmos_length + pmos_length).to_bits(),
            "{nmos:?} {pmos:?}"
        );
    }
}
