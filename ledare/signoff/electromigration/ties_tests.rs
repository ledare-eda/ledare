// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The ties of a check's figures, which choose what its report names and in
//! what order it lists it, never a verdict: measuring.rs's `tied` and
//! `ordered`, and worst.rs's `TIES` and `NOISE`, as ties_test.py held
//! ties.py's copy of them. A test of the crate's public functions apart
//! from its library's sources, so that it reruns none of the reports that
//! link the crate.

use em_network::measuring::{ordered, tied};
use em_network::worst::{Matrix, NOISE, Names, TIES};

/// From the largest down, each next the first by position of those tied
/// with the largest left; a figure that isn't finite ties only with itself
/// (ties_test.py's `test_the_order_of_places`).
#[test]
fn places_from_the_largest_down_each_next_the_first_tied() {
    let value = [0.5, 1.0 - 5e-8, 1.0, 0.9, 0.5 + 5e-8, 0.2, f64::INFINITY];
    assert_eq!(
        ordered(&[0, 1, 2, 3, 4, 5], &value, 0.0),
        [1, 2, 3, 0, 4, 5]
    );
    assert_eq!(ordered(&[6, 2, 1], &value, 0.0), [6, 1, 2]);
    assert_eq!(ordered(&[], &value, 0.0), Vec::<usize>::new());
    assert!(tied(1e-15, 3e-15, 1e-12));
    assert!(!tied(f64::NAN, f64::NAN, 1.0));
}

/// A net's rounding is `NOISE`, 1e-7, of its largest figure's size: 2e-7 of
/// a largest of 2, nought of a largest of nought and of no rows; and two
/// figures are tied within `TIES`, 1e-6, of the larger (ties_test.py's
/// `test_the_noise_of_a_net`).
#[test]
fn the_noise_of_a_net() {
    assert_eq!((NOISE, TIES), (1e-7, 1e-6));
    let zero = |largest: f64| {
        let values = [largest];
        let matrix = || Matrix {
            values: &values,
            rows: 1,
            columns: 1,
        };
        let mut names = Names::new(1).expect("names");
        names
            .add(&[0], matrix(), matrix(), matrix(), 0)
            .expect("added");
        names.zero()
    };
    assert_eq!(zero(2.0), 2e-7);
    assert_eq!(zero(-2.0), 2e-7);
    assert_eq!(zero(0.0), 0.0);
    assert_eq!(Names::new(0).expect("names").zero(), 0.0);
}
