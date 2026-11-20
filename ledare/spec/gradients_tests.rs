//! The cases' order, the parts odd in each gradient and their units, a
//! sensitivity's worsts, and CPython's `math.hypot`, to its bits, which
//! hypot_cpython_test holds to CPython's on random vectors, written once.

use super::*;

/// The bits of CPython 3.12's `math.hypot` of each of these, as the
/// repository's interpreter computed them.
const CPYTHON: &[(&[f64], u64)] = &[
    (&[], 0x0),
    (&[-0.0], 0x0),
    (&[0.0, -0.0], 0x0),
    (&[-3.0], 0x4008_0000_0000_0000),
    (&[3.0, 4.0], 0x4014_0000_0000_0000),
    (&[0.1, 0.2, 0.3], 0x3fd7_f254_dab9_cc3a),
    // Subnormals, divided by the least normal double before they are
    // scaled, and one at 2^-1022 with one below it.
    (&[5e-324, 5e-324], 0x1),
    (&[1e-310, 2e-310], 0x2929_91fd_ae04),
    (&[2.2250738585072014e-308, 1e-310], 0x0010_000a_96ee_eaa3),
    // Large: scaled by 2^-1024, a subnormal, and back, past the largest
    // double where the length is.
    (&[1e308, 1e308], 0x7fe9_2c80_954c_51f5),
    (&[1.7e308, 1.7e308], 0x7ff0_0000_0000_0000),
    // One whose square is lost beside the other's.
    (&[1.0, 1e-300], 0x3ff0_0000_0000_0000),
    (&[1e300, 1e-300], 0x7e37_e43c_8800_759c),
    // An infinity before a NaN, and a NaN as CPython's `Py_NAN`.
    (&[f64::INFINITY, f64::NAN], 0x7ff0_0000_0000_0000),
    (&[f64::NEG_INFINITY], 0x7ff0_0000_0000_0000),
    (&[f64::NAN, 1.0], 0x7ff8_0000_0000_0000),
    (&[-f64::NAN, 1.0], 0x7ff8_0000_0000_0000),
    // Where macOS's libm's `hypot`, which Rust's `f64::hypot` calls, gives
    // the next double above or below.
    (
        &[0.5275492379532281, -0.4898619485211566],
        0x3fe7_0984_5d84_085d,
    ),
    (
        &[-0.009129825816118098, -0.10101787042252375],
        0x3fb9_f74a_5121_e5e1,
    ),
    (
        &[-0.8122808264515302, -0.9433050469559874],
        0x3ff3_eadc_798a_8ed3,
    ),
];

#[test]
fn hypot_is_cpythons() {
    for (coordinates, bits) in CPYTHON {
        assert_eq!(
            hypot(coordinates).to_bits(),
            *bits,
            "hypot of {coordinates:?}"
        );
    }
}

#[test]
fn a_power_of_two_and_an_exponent_are_cs() {
    assert_eq!(power_of_two(0), 1.0);
    assert_eq!(power_of_two(1023).to_bits(), 0x7fe0_0000_0000_0000);
    assert_eq!(power_of_two(-1022), f64::MIN_POSITIVE);
    assert_eq!(power_of_two(-1023), f64::MIN_POSITIVE / 2.0);
    assert_eq!(power_of_two(-1024), f64::MIN_POSITIVE / 4.0);
    assert_eq!(frexp_exponent(1.0), 1);
    assert_eq!(frexp_exponent(0.75), 0);
    assert_eq!(frexp_exponent(f64::MAX), 1024);
    assert_eq!(frexp_exponent(f64::MIN_POSITIVE), -1021);
    assert_eq!(frexp_exponent(f64::MIN_POSITIVE / 2.0), -1022);
    assert_eq!(frexp_exponent(f64::from_bits(1)), -1073);
    assert_eq!(frexp_exponent(f64::from_bits(3)), -1072);
}

#[test]
fn every_case_is_written_once_in_the_bzls_order() {
    assert_eq!(COUNT, 16);
    for parameter in [Parameter::Threshold, Parameter::CurrentFactor] {
        for polarity in ["nmos", "pmos"] {
            for axis in ["x", "y"] {
                for sign in [1.0, -1.0] {
                    let found = CASES
                        .iter()
                        .filter(|&&case| case == (parameter.name(), polarity, axis, sign))
                        .count();
                    assert_eq!(found, 1, "{parameter:?} {polarity} {axis} {sign}");
                }
            }
        }
    }
    assert_eq!(CASES[0], ("threshold", "nmos", "x", 1.0));
    assert_eq!(CASES[1], ("threshold", "nmos", "x", -1.0));
    assert_eq!(CASES[15], ("current_factor", "pmos", "y", -1.0));
}

/// A measurement's values at the cases: `shift` at every one, and `part`'s
/// figure of a case's parameter, polarity and axis times its sign.
fn measured(shift: f64, part: impl Fn(Parameter, &str, &str) -> f64) -> [f64; COUNT] {
    let mut numbers = [0.0; COUNT];
    for (number, &(parameter, polarity, axis, sign)) in numbers.iter_mut().zip(CASES) {
        let parameter = if parameter == "threshold" {
            Parameter::Threshold
        } else {
            Parameter::CurrentFactor
        };
        *number = shift + sign * part(parameter, polarity, axis);
    }
    numbers
}

#[test]
fn a_part_is_odd_in_its_gradient_per_unit_of_it() {
    // Each part's two values differ by twice it; the threshold's per 10 V/m
    // and the current factor's per 1 %/mm, so that a part of 20 gives 1 and
    // 10.
    let numbers = measured(3.0, |parameter, polarity, axis| {
        let base = if parameter == Parameter::Threshold {
            20.0
        } else {
            2.0
        };
        match (polarity, axis) {
            ("nmos", "x") => base,
            ("nmos", "y") => -base,
            ("pmos", "x") => 2.0 * base,
            _ => 0.0,
        }
    });
    let found = sensitivity(&numbers, "V").unwrap();
    let threshold = found.threshold.sensitivity;
    assert_eq!(
        (threshold.nmos_x, threshold.nmos_y, threshold.pmos_x),
        (2.0, -2.0, 4.0)
    );
    assert_eq!(threshold.pmos_y.to_bits(), 0.0f64.to_bits());
    let current_factor = found.current_factor.sensitivity;
    assert_eq!(
        (
            current_factor.nmos_x,
            current_factor.nmos_y,
            current_factor.pmos_x
        ),
        (2.0, -2.0, 4.0)
    );
}

#[test]
fn a_part_even_in_its_gradient_drops_out() {
    // A second order, the same at a case's two signs, as a term in the
    // gradient's square is, drops out with the common shift: the parts are
    // the first order's alone, to the bit, as without it. Each figure is a
    // sum of powers of two, so that no sum rounds.
    let part = |parameter: Parameter, polarity: &str, axis: &str| {
        let base = if parameter == Parameter::Threshold {
            20.0
        } else {
            2.0
        };
        match (polarity, axis) {
            ("nmos", "x") => base,
            ("nmos", "y") => -base,
            ("pmos", "x") => 2.0 * base,
            _ => 0.0,
        }
    };
    let second = |parameter: Parameter, polarity: &str, axis: &str| {
        let scale = if parameter == Parameter::Threshold {
            1.0
        } else {
            4.0
        };
        scale
            * match (polarity, axis) {
                ("nmos", "x") => 0.5,
                ("nmos", "y") => 1.25,
                ("pmos", "x") => 0.75,
                _ => 2.0,
            }
    };
    let first = measured(3.0, part);
    let mut numbers = first;
    for (number, &(parameter, polarity, axis, _)) in numbers.iter_mut().zip(CASES) {
        let parameter = if parameter == "threshold" {
            Parameter::Threshold
        } else {
            Parameter::CurrentFactor
        };
        *number += second(parameter, polarity, axis);
    }
    assert!(
        numbers
            .iter()
            .zip(first)
            .all(|(with, without)| *with != without)
    );
    assert_eq!(
        sensitivity(&numbers, "V").unwrap(),
        sensitivity(&first, "V").unwrap()
    );
}

#[test]
fn a_part_is_the_difference_over_twice_the_size_in_ieees_order() {
    // (rise - fall) / 20, as spec.py divided, which rounds otherwise than
    // (rise - fall) * 0.05.
    let mut numbers = [0.0; COUNT];
    numbers[place(Parameter::Threshold, "nmos", "x", 1.0)] = 0.3;
    numbers[place(Parameter::Threshold, "nmos", "x", -1.0)] = 0.1;
    let found = sensitivity(&numbers, "V").unwrap().threshold.sensitivity;
    assert_eq!(found.nmos_x.to_bits(), ((0.3 - 0.1) / 20.0f64).to_bits());
    assert_ne!(found.nmos_x.to_bits(), ((0.3 - 0.1) * 0.05f64).to_bits());
}

#[test]
fn a_sensitivity_is_in_its_values_differences_over_the_gradients() {
    let numbers = [0.0; COUNT];
    let units = |stated: &str| {
        let found = sensitivity(&numbers, stated).unwrap();
        (found.threshold.unit, found.current_factor.unit)
    };
    assert_eq!(units("V"), ("V/(V/m)".into(), "V/(%/mm)".into()));
    assert_eq!(units("V/V"), ("(V/V)/(V/m)".into(), "(V/V)/(%/mm)".into()));
    assert_eq!(units("dB"), ("dB/(V/m)".into(), "dB/(%/mm)".into()));
    assert_eq!(units("degC"), ("K/(V/m)".into(), "K/(%/mm)".into()));
    assert_eq!(
        units("dB/K"),
        ("dB/(K*(V/m))".into(), "dB/(K*(%/mm))".into())
    );
}

#[test]
fn a_unit_that_isnt_one_is_refused_in_the_quantity_crates_words() {
    let numbers = [0.0; COUNT];
    let expected = quantity::difference_unit("furlong").unwrap_err();
    assert_eq!(
        sensitivity(&numbers, "furlong"),
        Err(Refusal::Quantity(expected.to_string()))
    );
    // A slope over %/mm, which would read as a density, after its quotient
    // by V/m, which is a unit.
    assert!(quantity::quotient("dB/(Hz*m)", THRESHOLD_UNIT).is_ok());
    let expected = quantity::quotient("dB/(Hz*m)", CURRENT_FACTOR_UNIT).unwrap_err();
    assert_eq!(
        sensitivity(&numbers, "dB/(Hz*m)"),
        Err(Refusal::Quantity(expected.to_string()))
    );
}

#[test]
fn the_worst_adds_the_polarities_lengths() {
    let sensitivity = Sensitivity {
        nmos_x: 3.0,
        nmos_y: -4.0,
        pmos_x: -0.5275492379532281,
        pmos_y: 0.4898619485211566,
    };
    assert_eq!(sensitivity.nmos(), 5.0);
    assert_eq!(sensitivity.pmos().to_bits(), 0x3fe7_0984_5d84_085d);
    assert_eq!(
        sensitivity.worst().to_bits(),
        (5.0 + f64::from_bits(0x3fe7_0984_5d84_085d)).to_bits()
    );
    // Parts of opposite sign, which one gradient for both polarities would
    // cancel, add.
    let opposite = Sensitivity {
        nmos_x: 30e-6,
        nmos_y: 0.0,
        pmos_x: -30e-6,
        pmos_y: 0.0,
    };
    assert_eq!(opposite.worst(), 60e-6);
}
