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
        // Like units cancel.
        ("V/V", "1"),
        ("A/A", "V/V"),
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

/// No `mean`, `sigma` or sensitivity of samples in dB, of levels or of a
/// compound unit with a logarithmic part, each refusal saying what to
/// write; linear samples, and absolute temperatures, they take.
#[test]
fn a_statistic_takes_no_samples_in_db_or_of_levels() {
    for unit in ["V", "V/V", "1", "%", "degC", "A/A"] {
        for statistic in ["mean", "sigma", "threshold_sensitivity"] {
            statistic_unit(statistic, unit).unwrap_or_else(|e| panic!("{statistic} {unit}: {e}"));
        }
    }
    assert_eq!(
        refused(statistic_unit("mean", "dB")),
        "mean(...) is the arithmetic mean, and samples in dB are ratios written as their \
         logarithms, which compose by ratio: mean(amplitude_ratio(x)) or mean(power_ratio(x)) \
         is the mean of their ratios, and geometric_mean(x) the mean of their dB"
    );
    assert_eq!(
        refused(statistic_unit("sigma", "dB")),
        "sigma(...) is the standard deviation, and samples in dB are ratios written as their \
         logarithms, which compose by ratio: sigma(amplitude_ratio(x)) or \
         sigma(power_ratio(x)) is the spread of their ratios, and geometric_sigma(x) the spread \
         of their dB"
    );
    assert_eq!(
        refused(statistic_unit("mean", "dBm")),
        "mean(...) is the arithmetic mean, and samples in dBm are levels, which compose by \
         ratio: mean(to(x, \"W\")) is the mean of their values in W, and geometric_mean(x) the \
         mean of their figures in dBm"
    );
    assert_eq!(
        refused(statistic_unit("sigma", "dBV")),
        "sigma(...) is the standard deviation, and samples in dBV are levels, which compose by \
         ratio: sigma(to(x, \"V\")) is the spread of their values in V, and geometric_sigma(x) \
         the spread of their figures in dBV"
    );
    assert_eq!(
        refused(statistic_unit("threshold_sensitivity", "dB")),
        "threshold_sensitivity(...) of samples in dB would be in a compound unit with a \
         logarithmic part, which no arithmetic makes: take it of their ratios, \
         threshold_sensitivity(amplitude_ratio(x)) or threshold_sensitivity(power_ratio(x))"
    );
    assert_eq!(
        refused(statistic_unit("current_factor_sensitivity", "dBm")),
        "current_factor_sensitivity(...) of samples in dBm, levels, would be in a compound unit \
         with a logarithmic part, which no arithmetic makes: take it of their values in W, \
         current_factor_sensitivity(to(x, \"W\"))"
    );
    for unit in ["dB/K", "dBm/Hz", "dB/Hz", "dB/%"] {
        assert_eq!(
            refused(statistic_unit("sigma", unit)),
            format!(
                "sigma(...) takes no samples in {unit}, a compound unit with a logarithmic part, \
                 as no statistic or sensitivity does"
            )
        );
    }
}

/// No `sum` or `peak_to_peak` of values in dB, of levels or of a compound
/// unit with a logarithmic part, each refusal saying what composes them;
/// `greatest` and `least`, which only order, take each.
#[test]
fn a_sum_or_a_peak_to_peak_takes_no_values_in_db_or_levels() {
    for unit in ["dB", "dBm", "dB/K", "dBm/Hz", "V", "degC"] {
        for word in ["greatest", "least"] {
            reduction_unit(word, unit).unwrap();
        }
    }
    for word in ["sum", "peak_to_peak"] {
        for unit in ["V", "V/V", "1", "K"] {
            reduction_unit(word, unit).unwrap();
        }
    }
    assert_eq!(
        refused(reduction_unit("peak_to_peak", "dB")),
        "peak_to_peak(...) is the greatest less the least, and values in dB compose by ratio: \
         greatest_to_least_ratio(...) is the greatest over the least, in dB"
    );
    assert_eq!(
        refused(reduction_unit("peak_to_peak", "dBm")),
        "peak_to_peak(...) is the greatest less the least, and levels, as in dBm, compose by \
         ratio: greatest_to_least_ratio(...) is the greatest over the least, a gain in dB"
    );
    assert_eq!(
        refused(reduction_unit("sum", "dB")),
        "sum(...) adds, and values in dB compose by ratio: write their product, a * b, which \
         adds their dB"
    );
    assert_eq!(
        refused(reduction_unit("sum", "dBm")),
        "sum(...) adds, and levels, as in dBm, have no sum: their values add in W, \
         sum(to(x, \"W\"))"
    );
    assert_eq!(
        refused(reduction_unit("sum", "dB/K")),
        "sum(...) takes no values in dB/K, a compound unit with a logarithmic part, which takes \
         no arithmetic: greatest(...) and least(...), which only order, take them"
    );
}

/// A value in dB and a ratio's linear value, or a bare number, which are of
/// one dimension, share no comparison: what converts them, as a spec writes
/// it, the same of every spelling of a ratio.
#[test]
fn a_value_in_db_and_a_linear_value_say_what_converts_them() {
    let both = "a value in dB and a linear value aren't compared: amplitude_db(x) or power_db(x) \
                states a ratio in dB, and amplitude_ratio(g) or power_ratio(g) a value in dB as \
                a ratio, of amplitudes or of powers";
    for value in ["V/V", "%", "1", "A/A"] {
        assert_eq!(
            decibels_apart(value, "dB").as_deref(),
            Some(both),
            "{value} dB"
        );
    }
    for bound in ["1", "V/V", "A/A", "%"] {
        assert_eq!(
            decibels_apart("dB", bound).as_deref(),
            Some(
                "a number, or any value of no dimension, is linear, which a value in dB isn't \
                 compared with: state the limit in dB, as q(\"60 dB\"), or convert a ratio, as \
                 amplitude_db(x) or power_db(x) states one in dB, of amplitudes or of powers"
            ),
            "dB {bound}"
        );
    }
    for (value, bound) in [
        ("V", "dB"),
        ("dB", "V"),
        ("W", "dBm"),
        ("dB/Hz", "(V/V)/Hz"),
    ] {
        assert_eq!(decibels_apart(value, bound), None, "{value} {bound}");
    }
}

/// A geometric statistic takes linear samples, samples in dB and levels,
/// and refuses a temperature in degC and a compound unit with a logarithmic
/// part, in words that the checker, the runner and the core share.
#[test]
fn a_geometric_statistic_takes_linear_samples_and_logarithms() {
    for statistic in [GEOMETRIC_MEAN, GEOMETRIC_SIGMA] {
        assert!(geometric(statistic));
        for unit in ["V", "V/V", "1", "%", "dB", "dBm", "dBV"] {
            assert_eq!(
                statistic_unit(statistic, unit),
                Ok(()),
                "{statistic} {unit}"
            );
        }
        for unit in ["dB/K", "dBm/Hz", "dB/Hz"] {
            let why = statistic_unit(statistic, unit).unwrap_err().to_string();
            assert!(
                why.contains("a compound unit with a logarithmic part"),
                "{why}"
            );
        }
    }
    assert_eq!(
        statistic_unit(GEOMETRIC_SIGMA, "degC")
            .unwrap_err()
            .to_string(),
        "geometric_sigma(...) takes no temperature in degC, as a ratio of temperatures in degC \
         depends on where their zero is: their spread is sigma(...), in K"
    );
    assert!(!geometric("sigma") && !geometric("mean"));
}

/// Every refusal of a geometric statistic's arithmetic ends with its list,
/// and leads with what it refused: `3 * geometric_sigma(x)` with the power
/// that three sigma is.
#[test]
fn a_geometric_refusal_names_what_it_takes() {
    assert_eq!(
        geometric_refusal(GeometricStep::Scale, true),
        format!(
            "a geometric sigma is a factor, and n sigma of it is its power by n, not its product \
             with n: {GEOMETRIC_TAKES}"
        )
    );
    assert!(GEOMETRIC_TAKES.contains("geometric_sigma(x) ** 3 for three sigma"));
    assert_eq!(
        geometric_refusal(GeometricStep::Combine, false),
        format!("two statistics don't combine: {GEOMETRIC_TAKES}")
    );
    assert_eq!(
        geometric_refusal(GeometricStep::Scale, false),
        format!("geometric_mean(...) takes no product or quotient: {GEOMETRIC_TAKES}")
    );
}

/// A statistic converts to no unit that composes by ratio, as its
/// arithmetic is linear: the checker and the core refuse `to()` into one
/// in one wording, and take any linear unit, whose dimension the units
/// hold.
#[test]
fn a_statistic_converts_to_a_linear_unit_alone() {
    for unit in ["1", "%", "V", "A", "degC", "K"] {
        assert_eq!(converted_unit(unit), Ok(()), "{unit}");
    }
    assert_eq!(
        converted_unit("dBV"),
        Err(Refused::Rule(
            "a statistic is linear, and converts to no unit that composes by ratio or takes no \
             arithmetic, as dBV: hold it in its linear unit, V, to a limit in dBV, which holds it \
             as it stands"
                .to_string()
        ))
    );
    for unit in ["dB", "dB/K", "dB/Hz"] {
        assert_eq!(
            converted_unit(unit),
            Err(Refused::Rule(format!(
                "a statistic is linear, and converts to no unit that composes by ratio or takes \
                 no arithmetic, as {unit}: convert it to a linear unit, as \"1\" or \"%\""
            ))),
            "{unit}"
        );
    }
    assert!(matches!(converted_unit("furlong"), Err(Refused::Unit(_))));
}

/// A spread's refusal names what would negate it and `abs(...)`.
#[test]
fn a_spread_is_never_negated_and_abs_says_what_to_write() {
    assert_eq!(
        never_negated("a negative quantity, -0.001 A,"),
        "a spread is never negated: a negative quantity, -0.001 A, would make it negative, which \
         passes any upper limit however large the spread is; take the size of what has a sign, \
         abs(...)"
    );
}
