// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Samples in one unit, numpy's order of summation, and the statistics with
//! their bounds, in spec.py's words. statistics_scipy_test holds `sigma` and
//! `mean` to numpy's and scipy's on random samples of every number that a
//! spec or a test takes.

use super::*;

/// 2^53, above which a double's spacing is 2, so that adding 1 to it rounds
/// back to it (a tie, to the even), and the order of a sum shows.
const BIG: f64 = 9_007_199_254_740_992.0;

fn quantity(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn volts(values: &[f64]) -> Vec<Quantity> {
    values.iter().map(|value| quantity(*value, "V")).collect()
}

fn refused<T: std::fmt::Debug>(result: Result<T, Refusal>) -> Refusal {
    match result {
        Ok(found) => panic!("refused, not {found:?}"),
        Err(refusal) => refusal,
    }
}

#[test]
fn pythons_sum_compensates_each_addition_after_the_first() {
    // Python 3.12's sum([2^53, 1, 1]) is 2^53 + 2, where adding in order
    // gives 2^53, each 1 rounding back to it; and sum([1e16, 1, -1e16]) 1.
    assert_eq!(builtin_sum(&[BIG, 1.0, 1.0]), BIG + 2.0);
    assert_eq!(builtin_sum(&[1e16, 1.0, -1e16]), 1.0);
    assert_eq!(builtin_sum(&[0.1; 10]), 1.0);
    // The first is added to the start, the int 0, uncompensated: -0.0 is 0.
    assert!(builtin_sum(&[-0.0]).is_sign_positive());
    assert_eq!(builtin_sum(&[f64::INFINITY, 1.0]), f64::INFINITY);
    assert_eq!(builtin_sum(&[]), 0.0);
}

#[test]
fn fewer_than_eight_are_added_in_order_from_zero() {
    assert_eq!(sum(&[BIG, 1.0, 1.0]), BIG);
    // From 0, numpy's identity, so that -0 alone sums to 0.
    assert_eq!(sum(&[-0.0, -0.0]).to_bits(), 0.0f64.to_bits());
    assert_eq!(sum(&[]).to_bits(), 0.0f64.to_bits());
}

#[test]
fn a_block_is_added_in_eight_accumulators() {
    // The first accumulator holds BIG and loses its ones; the other seven
    // keep theirs, which their tree adds to it.
    let mut values = vec![1.0; 16];
    values[0] = BIG;
    assert_eq!(sum(&values), BIG + 14.0);
    // The rest after the last eight in order, after the tree: 2^53 + 15 is
    // a tie, to the even.
    values.push(1.0);
    assert_eq!(sum(&values), BIG + 16.0);
}

#[test]
fn more_than_a_block_are_halved_at_a_multiple_of_eight() {
    // 136 values split at 64: the first accumulator of the first 64 loses
    // its seven ones, and the other 128 ones are kept.
    let mut values = vec![1.0; 136];
    values[0] = BIG;
    assert_eq!(sum(&values), BIG + 128.0);
}

#[test]
fn each_buffer_is_summed_apart() {
    // One sum of 8193 would add the last two ones together; numpy adds the
    // last alone, after the first buffer, which lost the other.
    let mut values = vec![0.0; 8193];
    values[0] = BIG;
    values[8191] = 1.0;
    values[8192] = 1.0;
    assert_eq!(sum(&values), BIG);
    assert_eq!(pairwise(&values), BIG + 2.0);
}

#[test]
fn a_deviation_has_n_minus_one_degrees() {
    // A mean of 2.5, squared deviations summing to 5.
    assert_eq!(deviation(&[1.0, 2.0, 3.0, 4.0]), (5.0f64 / 3.0).sqrt());
}

#[test]
fn the_normative_unit_is_the_one_that_units_with_one_establish() {
    for units in [["mV", "V"], ["V", "mV"]] {
        assert_eq!(normative(&units, "mean"), Ok("V".to_string()));
    }
    assert_eq!(normative(&["mV", "V", ""], "sigma"), Ok("V".to_string()));
    assert_eq!(
        normative(&["V", "mA", "V"], "mean"),
        Err(Refusal::Quantity(
            "mean: samples in V, mA disagree on their normative unit, V or A".to_string()
        ))
    );
}

#[test]
fn samples_are_numbers_in_one_unit() {
    let mixed = [quantity(1.0, "mV"), quantity(2.0, "V")];
    let (values, unit) = samples(&mixed, "sigma").unwrap();
    assert_eq!(unit, "V");
    assert_eq!(
        values,
        vec![quantity::convert(1.0, "mV", "V").unwrap(), 2.0]
    );
}

/// `mean` and `sigma` are the arithmetic mean and the standard deviation,
/// which samples in dB and levels, which compose by ratio, take none of;
/// and a sensitivity of either, or a statistic of a compound unit with a
/// logarithmic part, is refused too (decisions/specs.md, "A statistic is of
/// quantities, ..."), each saying what to write.
#[test]
fn samples_in_db_or_of_levels_are_refused() {
    let gains = [quantity(40.0, "dB"), quantity(41.0, "dB")];
    let powers = [quantity(-10.0, "dBm"), quantity(-11.0, "dBm")];
    let mean_of_gains = refused(mean(&gains));
    assert!(
        matches!(&mean_of_gains, Refusal::Value(why) if why.starts_with(
            "mean(...) is the arithmetic mean, and samples in dB are ratios written as their \
             logarithms, which compose by ratio: geometric_mean(x)"
        ) && why.contains("mean(amplitude_ratio(x)) or mean(power_ratio(x))")),
        "{mean_of_gains:?}"
    );
    let sigma_of_gains = refused(sigma(&gains));
    assert!(
        sigma_of_gains.to_string().contains("geometric_sigma(x)")
            && sigma_of_gains
                .to_string()
                .contains("sigma(amplitude_ratio(x))"),
        "{sigma_of_gains}"
    );
    let mean_of_powers = refused(mean(&powers)).to_string();
    assert!(
        mean_of_powers.contains("samples in dBm are levels")
            && mean_of_powers.contains("mean(to(x, \"W\")) is the mean of their values in W")
            && mean_of_powers.contains("geometric_mean(x)"),
        "{mean_of_powers}"
    );
    let sigma_of_powers = refused(sigma(&powers)).to_string();
    assert!(
        sigma_of_powers.contains("sigma(to(x, \"W\"))"),
        "{sigma_of_powers}"
    );
    // One sample in dB among linear ones is refused alike, as no unit
    // establishes another's kind.
    let mixed = [quantity(100.0, "V/V"), quantity(40.0, "dB")];
    assert!(matches!(refused(mean(&mixed)), Refusal::Value(_)));
    for name in ["threshold_sensitivity", "current_factor_sensitivity"] {
        let why = refused(samples(&gains, name)).to_string();
        assert!(
            why.contains("would be in a compound unit with a logarithmic part")
                && why.contains(&format!("{name}(amplitude_ratio(x))")),
            "{why}"
        );
        let why = refused(samples(&powers, name)).to_string();
        assert!(why.contains(&format!("{name}(to(x, \"W\"))")), "{why}");
    }
    for unit in ["dB/K", "dBm/Hz", "dB/Hz"] {
        let drifts = [quantity(1.0, unit), quantity(2.0, unit)];
        let why = refused(sigma(&drifts)).to_string();
        assert!(
            why.contains(
                "a compound unit with a logarithmic part, as no statistic or \
                 sensitivity does"
            ),
            "{why}"
        );
    }
}

#[test]
fn a_sample_that_isnt_whole_or_doesnt_convert_is_refused() {
    let unvalued = Quantity {
        unit: Some("V".to_string()),
        ..Default::default()
    };
    assert_eq!(
        refused(samples(&[quantity(1.0, "V"), unvalued], "sigma")),
        Refusal::Quantity("a quantity without its value".to_string())
    );
}

#[test]
fn a_statistic_needs_two_samples_as_numpy_shapes_them() {
    assert_eq!(
        refused(samples(&[], "sigma")),
        Refusal::Value("a statistic of samples needs at least two values, got (0,)".into())
    );
    assert_eq!(
        refused(sigma(&volts(&[1.0]))),
        Refusal::Value("a statistic of samples needs at least two values, got (1,)".into())
    );
}

#[test]
fn sigma_is_bounded_by_the_chi_square_distribution() {
    let numbers: Vec<f64> = [-1.0, -1.0, 0.0, 1.0, 1.0]
        .iter()
        .map(|x| 0.1 + x)
        .collect();
    let found = sigma(&volts(&numbers)).unwrap().0;
    let s = deviation(&numbers);
    let four = quantiles::of(4).unwrap();
    assert_eq!(found.estimate, s);
    assert_eq!(found.lower, s * (4.0 / four.chi_square_high).sqrt());
    assert_eq!(found.upper, s * (4.0 / four.chi_square_low).sqrt());
    assert_eq!((found.samples, found.confidence), (5, CONFIDENCE));
    assert!(found.spread && found.difference && !found.negated);
    assert_eq!(found.unit, "V");
    // A spread of temperatures is in K.
    let warm = [quantity(25.0, "degC"), quantity(26.0, "degC")];
    assert_eq!(sigma(&warm).unwrap().0.unit, "K");
}

#[test]
fn mean_is_bounded_by_students_t() {
    let numbers = [1.0, 2.0, 3.0, 4.0];
    let found = mean(&volts(&numbers)).unwrap().0;
    let half = quantiles::of(3).unwrap().student_t * deviation(&numbers) / 2.0;
    assert_eq!(found.estimate, 2.5);
    assert_eq!((found.lower, found.upper), (2.5 - half, 2.5 + half));
    assert!(!found.spread && !found.difference);
    assert_eq!((found.unit.as_str(), found.samples), ("V", 4));
}

#[test]
fn a_statistic_of_more_samples_than_the_table_bounds_is_refused() {
    let most = volts(&vec![1.0; MOST_SAMPLES]);
    assert_eq!(sigma(&most).unwrap().0.samples, 10_000);
    let more = volts(&vec![1.0; MOST_SAMPLES + 1]);
    assert_eq!(
        refused(mean(&more)),
        Refusal::Value(
            "mean: a statistic of 10001 samples, where the expectation core holds the quantiles \
             that bound one of at most 10000 (ledare/spec/quantiles.rs)"
                .to_string()
        )
    );
}
