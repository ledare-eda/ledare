// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The compiled-in table: of the confidence that the crate bounds at, of
//! as many degrees as `MOST_SAMPLES` says, and scipy's at a few, which
//! statistics_scipy_test holds at every one.

use super::*;

#[test]
fn the_table_is_of_the_crates_confidence() {
    assert_eq!(TABLE.confidence.to_bits(), CONFIDENCE.to_bits());
}

#[test]
fn it_holds_each_number_of_degrees_up_to_the_most_samples() {
    for list in [
        &TABLE.chi_square_high,
        &TABLE.chi_square_low,
        &TABLE.student_t,
    ] {
        assert_eq!(list.len(), MOST_SAMPLES - 1);
    }
    assert!(of(MOST_SAMPLES - 1).is_some());
    assert_eq!(of(MOST_SAMPLES), None);
    assert_eq!(of(0), None);
}

/// How far a quantile of the table may stand from scipy's below, relative
/// to it. The build computes the table with the scipy of the platform that
/// builds it, and scipy's special functions differ in their last bits
/// between platforms' maths libraries: chdtri(1, 0.05) is
/// 3.8414588206941205 below, and 3.841458820694124 on Linux, 8 ulps more.
/// A wrong probability, distribution or number of degrees stands off by
/// far more.
const SCIPYS: f64 = 1e-12;

#[test]
fn its_quantiles_are_scipys() {
    // scipy 1.16.1's chdtri(d, 1 - 0.95), chdtri(d, 1 - (1 - 0.95)) and
    // stdtrit(d, 0.95), as quantiles.py gave them to spec.py, each held
    // within `SCIPYS` of it.
    for (degrees, high, low, t) in [
        (
            1,
            3.8414588206941205,
            0.003932140000019531,
            6.313751514800932,
        ),
        (4, 9.487729036781154, 0.7107230213973245, 2.131846786326649),
        (49, 66.3386488629688, 33.93030561852784, 1.6765508926168535),
        (99, 123.2252214533618, 77.0463318637603, 1.6603911559963895),
        (
            9999,
            10232.737266236883,
            9767.53676710613,
            1.6450060333112988,
        ),
    ] {
        let found = of(degrees).unwrap_or_else(|| panic!("no quantiles of {degrees} degrees"));
        for (name, found, scipys) in [
            ("chi_square_high", found.chi_square_high, high),
            ("chi_square_low", found.chi_square_low, low),
            ("student_t", found.student_t, t),
        ] {
            assert!(
                ((found - scipys) / scipys).abs() <= SCIPYS,
                "{degrees} degrees: {name} is {found}, where scipy's is {scipys}"
            );
        }
    }
}

#[test]
fn more_degrees_bound_more_tightly() {
    // Each list in order, as the distributions' quantiles are: the
    // chi-square's grow with the degrees, Student's t falls towards the
    // normal's 1.645.
    for degrees in 1..MOST_SAMPLES - 1 {
        let (fewer, more) = (of(degrees).unwrap(), of(degrees + 1).unwrap());
        assert!(fewer.chi_square_high < more.chi_square_high, "{degrees}");
        assert!(fewer.chi_square_low < more.chi_square_low, "{degrees}");
        assert!(fewer.student_t > more.student_t, "{degrees}");
        assert!(more.chi_square_low < more.chi_square_high, "{degrees}");
    }
}
