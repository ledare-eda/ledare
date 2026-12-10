// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of a limit's bounds: which kinds convert, which bands a
//! target takes, and the units of their tolerances, accepted and refused.

use super::*;

fn refused(result: Result<(), Refused>) -> String {
    match result.unwrap_err() {
        Refused::Rule(words) => words,
        Refused::Unit(error) => panic!("a unit that doesn't read: {error}"),
    }
}

#[test]
fn units_convert_within_their_kind() {
    for (from, into) in [
        ("mV", "V"),
        ("V/V", "V/V"),
        ("dBm", "dBW"),
        ("dB/K", "dB/mK"),
        ("degC", "degC"),
        ("mK", "K"),
        ("%", "1"),
    ] {
        assert!(
            converts_within_kind(from, into).unwrap(),
            "{from} into {into}"
        );
    }
    for (from, into) in [
        ("dB", "V/V"),
        ("dBm", "mW"),
        ("dB/Hz", "dB/kHz"),
        ("degC", "K"),
        ("V", "A"),
        ("V/V", "1"),
    ] {
        assert!(
            !converts_within_kind(from, into).unwrap(),
            "{from} into {into}"
        );
    }
}

#[test]
fn a_ranges_bounds_convert_within_their_kind() {
    between_units("swing", "mV", "V").unwrap();
    between_units("level", "dBm", "dBW").unwrap();
    assert_eq!(
        refused(between_units("gain", "V/V", "dB")),
        "gain: a range's bounds are in units of one kind that convert into each other, not in V/V \
         and dB"
    );
    assert_eq!(
        refused(between_units("density", "dB/Hz", "dB/kHz")),
        "density: a range's bounds are in units of one kind that convert into each other, not in \
         dB/Hz and dB/kHz"
    );
}

#[test]
fn a_compound_logarithmic_unit_takes_no_band() {
    for unit in ["dB/Hz", "dBm/Hz", "dB/K", "dB/%", "dB/Hz^(1/2)"] {
        assert_eq!(
            refused(band_value_unit("noise", unit)),
            format!(
                "noise: a value in {unit} takes no within, as a unit with a logarithmic part over \
                 another names no tolerance: state the ends of its range, between(value, low, \
                 high)"
            )
        );
        for band in [Band::Absolute, Band::Relative, Band::Factor] {
            assert_eq!(
                refused(band_target_unit("noise", band, unit)),
                format!(
                    "noise: a target in {unit} takes no within, as a unit with a logarithmic part \
                     over another names no tolerance: state the ends of its range, \
                     between(value, low, high)"
                )
            );
        }
    }
    for unit in ["dB", "dBm", "V", "V/V", "degC"] {
        band_value_unit("x", unit).unwrap();
    }
}

#[test]
fn a_targets_kind_decides_its_bands() {
    for band in [Band::Absolute, Band::Relative, Band::Factor] {
        band_target_unit("v", band, "V").unwrap();
        band_target_unit("g", band, "V/V").unwrap();
        band_target_unit("r", band, "1").unwrap();
    }
    band_target_unit("g", Band::Factor, "dB").unwrap();
    band_target_unit("p", Band::Factor, "dBm").unwrap();
    band_target_unit("t", Band::Absolute, "degC").unwrap();
    for (unit, band) in [
        ("dB", Band::Absolute),
        ("dB", Band::Relative),
        ("dBm", Band::Absolute),
    ] {
        assert_eq!(
            refused(band_target_unit("g", band, unit)),
            format!(
                "g: a band about a target in {unit} is a factor, with a tolerance in dB, factor = \
                 q(\"0.05 dB\"), not {}",
                band.keyword()
            )
        );
    }
    for band in [Band::Relative, Band::Factor] {
        assert_eq!(
            refused(band_target_unit("t", band, "degC")),
            format!(
                "t: a band about a target in degC is absolute, with a tolerance in K, absolute = \
                 q(\"1 K\"), not {}, as a ratio of temperatures in degC depends on where their \
                 zero is",
                band.keyword()
            )
        );
    }
}

#[test]
fn an_absolute_tolerance_is_in_a_unit_of_its_targets_differences() {
    band_tolerance_unit("v", Band::Absolute, "V", "mV").unwrap();
    band_tolerance_unit("v", Band::Absolute, "mV", "V").unwrap();
    band_tolerance_unit("t", Band::Absolute, "degC", "K").unwrap();
    band_tolerance_unit("t", Band::Absolute, "degC", "mK").unwrap();
    assert_eq!(
        refused(band_tolerance_unit("t", Band::Absolute, "degC", "degC")),
        "t: an absolute tolerance about a target in degC is in a unit of its differences, as K, \
         not in degC"
    );
    assert_eq!(
        refused(band_tolerance_unit("v", Band::Absolute, "V", "A")),
        "v: an absolute tolerance about a target in V is in a unit of its differences, as V, not \
         in A"
    );
    // A tolerance in dB about a linear target is a ratio's, which a factor
    // states about a target in dB, as `factor` names the band by ratio.
    assert_eq!(
        refused(band_tolerance_unit("g", Band::Absolute, "V/V", "dB")),
        "g: a tolerance in dB bounds a ratio, a factor about a target in dB or a level, not an \
         absolute band about a target in V/V: hold the value and its target in dB, not the \
         tolerance in V/V"
    );
}

#[test]
fn a_fraction_and_a_linear_factor_are_numbers() {
    for unit in ["1", "%", "ppm"] {
        band_tolerance_unit("r", Band::Relative, "A", unit).unwrap();
        band_tolerance_unit("g", Band::Factor, "V/V", unit).unwrap();
    }
    assert_eq!(
        refused(band_tolerance_unit("r", Band::Relative, "A", "A")),
        "r: a relative tolerance is a fraction of its target's magnitude, a number, not a value in \
         A"
    );
    assert_eq!(
        refused(band_tolerance_unit("g", Band::Factor, "V/V", "dB")),
        "g: a factor about a target in V/V is a number of at least 1, factor = 1.1, not a value in \
         dB"
    );
}

#[test]
fn a_factor_about_a_target_in_db_or_a_level_is_in_db() {
    band_tolerance_unit("g", Band::Factor, "dB", "dB").unwrap();
    band_tolerance_unit("p", Band::Factor, "dBm", "dB").unwrap();
    for unit in ["1", "dBm", "dB/Hz", "V/V"] {
        assert_eq!(
            refused(band_tolerance_unit("p", Band::Factor, "dBm", unit)),
            format!(
                "p: a factor about a target in dBm is in dB, factor = q(\"0.05 dB\"), not in {unit}"
            )
        );
    }
}

#[test]
fn band_units_check_the_tolerance_where_it_is_known() {
    band_units("g", Band::Factor, "dB", None).unwrap();
    assert!(band_units("g", Band::Absolute, "dB", None).is_err());
    assert!(band_units("g", Band::Factor, "dB", Some("1")).is_err());
}

#[test]
fn a_compound_logarithmic_unit_is_a_slope_or_a_density() {
    for unit in ["dB/Hz", "dBm/Hz", "dB/Hz^(1/2)", "dB/K", "dB/%", "dB/mK"] {
        assert!(logarithmic_compound(unit).unwrap(), "{unit}");
    }
    for unit in ["dB", "dBm", "dBV", "V", "V/V", "(V/V)/Hz", "degC", "%"] {
        assert!(!logarithmic_compound(unit).unwrap(), "{unit}");
    }
}
