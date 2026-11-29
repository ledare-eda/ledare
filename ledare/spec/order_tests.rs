// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders of values and of measurements, as spec.py's and reports.py's
//! keys ranked them under Python's `min`.

use super::*;

fn measured(margin: f64, relative: Option<f64>, passed: bool) -> Measurement {
    Measurement {
        margin,
        relative_margin: relative.unwrap_or(0.0),
        no_relative_margin: relative.is_none(),
        passed,
        ..Default::default()
    }
}

#[test]
fn pythons_min_keeps_the_first_of_a_nan_and_of_two_zeros() {
    assert!(python_min(f64::NAN, 1.0).is_nan());
    assert_eq!(python_min(1.0, f64::NAN), 1.0);
    assert!(python_min(0.0, -0.0).is_sign_positive());
    assert!(python_min(-0.0, 0.0).is_sign_negative());
    assert_eq!(python_min(2.0, -1.0), -1.0);
}

#[test]
fn the_first_least_is_kept() {
    let less = |a: &i32, b: &i32| a < b;
    assert_eq!(first_least(&[3, 1, 2, 1], less), Some(1));
    assert_eq!(first_least(&[5], less), Some(0));
    assert_eq!(first_least::<i32>(&[], less), None);
}

#[test]
fn a_margin_that_isnt_a_number_is_nearest_failing() {
    assert!(nearer_failing(f64::NAN, f64::NEG_INFINITY));
    assert!(!nearer_failing(f64::NEG_INFINITY, f64::NAN));
    // Two that aren't numbers tie.
    assert!(!nearer_failing(f64::NAN, f64::NAN));
    assert!(nearer_failing(f64::NEG_INFINITY, -1e308));
    assert!(nearer_failing(-1.0, 0.0));
    // 0 and -0 tie.
    assert!(!nearer_failing(-0.0, 0.0));
    assert!(!nearer_failing(0.0, -0.0));
}

#[test]
fn the_worst_by_relative_margin_or_by_margin_where_any_has_none() {
    // By relative margin where each has one, though their margins rank them
    // otherwise.
    let relative = [
        measured(3.0, Some(0.1), true),
        measured(1.0, Some(0.5), true),
        measured(2.0, Some(0.2), true),
    ];
    assert!(!by_margin(&relative));
    assert_eq!(worst(&relative), Some(0));
    // By margin where any has none.
    let mixed = [measured(3.0, Some(0.1), true), measured(1.0, None, true)];
    assert!(by_margin(&mixed));
    assert_eq!(worst(&mixed), Some(1));
    assert_eq!(least(&mixed, false), Some(1));
    assert_eq!(least(&relative, true), Some(1));
    assert_eq!(worst::<Measurement>(&[]), None);
}

#[test]
fn a_figure_that_isnt_a_number_is_worst_in_either_order() {
    let nan = measured(f64::NAN, None, false);
    let infinite = measured(f64::NEG_INFINITY, None, false);
    assert_eq!(worst(&[infinite.clone(), nan.clone()]), Some(1));
    assert_eq!(worst(&[nan.clone(), infinite.clone()]), Some(0));
    // Two that aren't numbers tie: the first.
    assert_eq!(worst(&[nan.clone(), nan]), Some(0));
}

#[test]
fn a_failure_is_worse_than_a_pass_though_their_figures_tie() {
    let passing = measured(0.0, Some(0.0), true);
    let failing = measured(0.0, Some(-0.0), false);
    assert_eq!(worst(&[passing.clone(), failing.clone()]), Some(1));
    assert_eq!(worst(&[failing.clone(), passing.clone()]), Some(0));
    // Before any that passed, whatever their figures: the order reads
    // `passed`, not the figure's sign.
    let far = measured(10.0, Some(5.0), false);
    let near = measured(-1.0, Some(-1.0), true);
    assert_eq!(worst(&[near, far]), Some(1));
    // Of those that tie wholly, the first.
    assert_eq!(worst(&[passing.clone(), passing]), Some(0));
}
