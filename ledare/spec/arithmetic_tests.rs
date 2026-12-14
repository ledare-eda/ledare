// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The one definition of a statistic's arithmetic: which step each operator
//! takes, and what each step gives of a statistic's kind, unit, difference
//! and place on its samples' axis, or refuses, before any figure is
//! computed. The core's figures are estimates_tests.rs's, the checker's and
//! the run's agreement the runner's arithmetic_tests.rs, and the view's the
//! verification view's statistics_tests.rs.

use super::*;

/// A statistic of `operand`'s kind, standing on its samples' axis as one
/// of samples does (`of_samples`): a mean at its point, a spread a
/// distance and a geometric sigma a factor; of a level, its unit's ratio.
fn typed(operand: Operand, unit: &str, difference: bool) -> Typed {
    let axis = match operand {
        Operand::Estimate | Operand::GeometricMean => Axis::Point,
        Operand::Spread => Axis::Distance,
        Operand::GeometricSpread => Axis::Factor,
        Operand::Number | Operand::Quantity => Axis::Off,
    };
    Typed {
        operand,
        unit: unit.to_string(),
        difference,
        axis,
        ratio: quantity::evaluator::level_decibels(unit).map_or(Ratio::Unsaid, Ratio::Of),
    }
}

fn gives(found: Result<Gives, Undefined>) -> (Operand, String, bool, Option<String>) {
    let found = found.expect("it gives a statistic");
    (
        found.typed.operand,
        found.typed.unit,
        found.typed.difference,
        found.reads,
    )
}

fn refused(found: Result<Gives, Undefined>) -> Undefined {
    found.expect_err("refused")
}

#[test]
fn an_operator_takes_a_step_by_its_operands_kinds() {
    use Operand::{Estimate, GeometricSpread, Number, Quantity, Spread};
    assert_eq!(binary(Binary::Multiply, Number, Spread), Ok(Step::Scale));
    assert_eq!(
        binary(Binary::Multiply, Spread, Quantity),
        Ok(Step::Multiply)
    );
    assert_eq!(
        binary(Binary::Divide, Estimate, Number),
        Ok(Step::Reciprocal)
    );
    assert_eq!(binary(Binary::Divide, Estimate, Quantity), Ok(Step::Divide));
    assert_eq!(binary(Binary::Add, Number, Estimate), Ok(Step::PlusNumber));
    assert_eq!(binary(Binary::Add, Quantity, Estimate), Ok(Step::Plus));
    assert_eq!(
        binary(Binary::Subtract, Estimate, Number),
        Ok(Step::MinusNumber)
    );
    assert_eq!(
        binary(Binary::Subtract, Estimate, Quantity),
        Ok(Step::Minus)
    );
    assert_eq!(
        binary(Binary::Power, GeometricSpread, Number),
        Ok(Step::Raise)
    );
    // Nothing is taken from a statistic, divided by one or raised, and two
    // don't combine.
    for (op, left, right) in [
        (Binary::Subtract, Quantity, Estimate),
        (Binary::Divide, Number, Spread),
        (Binary::Power, Spread, Number),
        (Binary::Multiply, Spread, Estimate),
    ] {
        assert_eq!(
            binary(op, left, right),
            Err(NOTHING_ELSE.to_string()),
            "{op:?}"
        );
    }
    assert_eq!(unary(Unary::Minus), Ok(Step::Negate));
    assert_eq!(unary(Unary::Plus), Err(NOTHING_ELSE.to_string()));
    assert_eq!(call("abs", &[Spread]), Ok(Step::Absolute));
    assert_eq!(
        call("max", &[Spread, Quantity]),
        Err(NOTHING_ELSE.to_string())
    );
    assert!(
        call("sqrt", &[GeometricSpread])
            .unwrap_err()
            .starts_with("a geometric sigma is no function's argument")
    );
}

#[test]
fn a_statistic_of_samples_is_of_their_unit_or_of_their_differences() {
    let of = |name: &str, unit: &str| {
        of_samples(name, unit, Ratio::Unsaid).map(|gives| (gives.typed, gives.unit_of))
    };
    assert_eq!(
        of("sigma", "degC"),
        Ok((typed(Operand::Spread, "K", true), UnitOf::Own))
    );
    assert_eq!(
        of("mean", "degC"),
        Ok((typed(Operand::Estimate, "degC", false), UnitOf::Own))
    );
    assert_eq!(
        of(crate::GEOMETRIC_SIGMA, "V"),
        Ok((typed(Operand::GeometricSpread, "1", false), UnitOf::Fixed))
    );
    // A factor of levels in dBm is in dB, of their ratio, a power's.
    assert_eq!(
        of(crate::GEOMETRIC_SIGMA, "dBm"),
        Ok((
            Typed {
                ratio: Ratio::Of(quantity::evaluator::Decibels::Power),
                ..typed(Operand::GeometricSpread, "dB", false)
            },
            UnitOf::Fixed
        ))
    );
    assert_eq!(
        of(crate::GEOMETRIC_MEAN, "dBm"),
        Ok((typed(Operand::GeometricMean, "dBm", false), UnitOf::Own))
    );
    // Their normative unit, of linear samples, whatever their order, which
    // their dimension fixes; their first's own of levels and of values in
    // dB, which says what they are.
    let samples = |units: &[&str]| {
        samples_unit("mean", units).map(|samples| (samples.unit, samples.mode, samples.unit_of))
    };
    for units in [["mV", "V"], ["V", "mV"]] {
        assert_eq!(
            samples(&units),
            Ok(("V".to_string(), Mode::Linear, UnitOf::Fixed))
        );
    }
    assert_eq!(
        samples(&["V/V"]),
        Ok(("1".to_string(), Mode::Linear, UnitOf::Fixed))
    );
    assert_eq!(
        samples(&["dBm", "dBW"]),
        Ok(("dBm".to_string(), Mode::Level, UnitOf::Own))
    );
    assert_eq!(
        samples(&["dB"]),
        Ok(("dB".to_string(), Mode::Decibels, UnitOf::Own))
    );
    assert_eq!(
        samples(&[]),
        Ok((String::new(), Mode::Linear, UnitOf::Fixed))
    );
    // Refused in one wording, of each unit once.
    let disagree = samples_unit("mean", &["V", "mA", "V"]).unwrap_err();
    assert_eq!(
        disagree,
        Unitless::Disagree {
            statistic: "mean".to_string(),
            units: vec!["V".to_string(), "mA".to_string()],
            normative: vec!["V".to_string(), "A".to_string()],
        }
    );
    assert_eq!(
        disagree.to_string(),
        "mean: samples in V, mA disagree on their normative unit, V or A"
    );
    assert_eq!(
        samples_unit("sigma", &["g^34"]).unwrap_err().to_string(),
        "sigma: samples in g^34 establish no normative unit: its normative spelling exceeds the \
         unit grammar's bounds"
    );
    assert_eq!(
        Undefined::from(samples_unit("sigma", &["g^34", "g^34"]).unwrap_err()),
        Undefined::Quantity(
            "sigma: samples in g^34 establish no normative unit: its normative spelling exceeds \
             the unit grammar's bounds"
                .to_string()
        )
    );
}

/// A spread stays one as it scales, multiplies, divides, converts and takes
/// its absolute value, and a shift makes it no spread; a difference stays
/// one through every step but an absolute temperature's shift.
#[test]
fn a_step_keeps_or_clears_a_spread_and_a_difference() {
    let spread = typed(Operand::Spread, "V", true);
    for (step, with) in [
        (Step::Scale, With::Number),
        (Step::Reciprocal, With::Number),
        (Step::Absolute, With::Nothing),
        (Step::Convert, With::Unit("mV")),
        (Step::Multiply, With::Quantity("V/V")),
        (Step::Divide, With::Quantity("ohm")),
    ] {
        let (operand, _, difference, _) = gives(self::step(step, &spread, with));
        assert_eq!((operand, difference), (Operand::Spread, true), "{step:?}");
    }
    assert_eq!(
        gives(step(Step::Minus, &spread, With::Quantity("mV"))),
        (
            Operand::Estimate,
            "V".to_string(),
            true,
            Some("V".to_string())
        )
    );
    let ratio = typed(Operand::Spread, "1", true);
    assert_eq!(
        gives(step(Step::PlusNumber, &ratio, With::Number)),
        (
            Operand::Estimate,
            "1".to_string(),
            true,
            Some("1".to_string())
        )
    );
    // A temperature less a temperature is a difference, in K; plus a
    // difference it is a temperature still.
    let warm = typed(Operand::Estimate, "degC", false);
    assert_eq!(
        gives(step(Step::Minus, &warm, With::Quantity("degC"))),
        (
            Operand::Estimate,
            "K".to_string(),
            true,
            Some("degC".to_string())
        )
    );
    assert_eq!(
        gives(step(Step::Plus, &warm, With::Quantity("mK"))),
        (
            Operand::Estimate,
            "degC".to_string(),
            false,
            Some("K".to_string())
        )
    );
}

/// Where each step puts a statistic's figures on its samples' axis: a
/// spread stays a distance as a number scales or divides it and as a
/// quantity of no dimension multiplies or divides it, `sigma(x) / 2` as
/// `0.5 * sigma(x)`, converted within its kind and as its absolute value;
/// a mean's absolute value stands either side of 0; a geometric sigma's
/// power is a factor; and anything else is off the axis, a mean scaled or
/// shifted, and a spread shifted or over a quantity of a dimension, or of
/// its own, a ratio.
#[test]
fn a_step_says_where_its_figures_stand_on_the_samples_axis() {
    let spread = typed(Operand::Spread, "V", true);
    let mean = typed(Operand::Estimate, "V", false);
    let gain = typed(Operand::Spread, "1", true);
    let warm = typed(Operand::Estimate, "degC", false);
    let factor = typed(Operand::GeometricSpread, "1", false);
    let axis = |step: Step, of: &Typed, with: With| {
        self::step(step, of, with)
            .unwrap_or_else(|why| panic!("{step:?} of {of:?}: {why}"))
            .typed
            .axis
    };
    for (step, of, with, expected) in [
        (Step::Scale, &spread, With::Number, Axis::Distance),
        (Step::Reciprocal, &spread, With::Number, Axis::Distance),
        (Step::Multiply, &spread, With::Quantity("1"), Axis::Distance),
        (Step::Multiply, &spread, With::Quantity("%"), Axis::Distance),
        (Step::Divide, &spread, With::Quantity("V/V"), Axis::Distance),
        (Step::Divide, &gain, With::Quantity("A/A"), Axis::Distance),
        (Step::Absolute, &spread, With::Nothing, Axis::Distance),
        (Step::Convert, &spread, With::Unit("mV"), Axis::Distance),
        (Step::Multiply, &spread, With::Quantity("A/V"), Axis::Off),
        (Step::Divide, &spread, With::Quantity("mV"), Axis::Off),
        (Step::Divide, &spread, With::Quantity("ohm"), Axis::Off),
        (Step::Minus, &spread, With::Quantity("mV"), Axis::Off),
        (Step::PlusNumber, &gain, With::Number, Axis::Off),
        (Step::Absolute, &mean, With::Nothing, Axis::Mirrored),
        (Step::Convert, &mean, With::Unit("mV"), Axis::Point),
        (Step::Scale, &mean, With::Number, Axis::Off),
        (Step::Reciprocal, &mean, With::Number, Axis::Off),
        (Step::Negate, &mean, With::Nothing, Axis::Off),
        (Step::Multiply, &mean, With::Quantity("1"), Axis::Off),
        (Step::Plus, &mean, With::Quantity("mV"), Axis::Off),
        (Step::Plus, &warm, With::Quantity("K"), Axis::Off),
        (Step::Convert, &warm, With::Unit("degC"), Axis::Point),
        (Step::Raise, &factor, With::Number, Axis::Factor),
    ] {
        assert_eq!(
            axis(step, of, with),
            expected,
            "{step:?} of {of:?} with {with:?}"
        );
    }
    // The absolute value of one that stands either side of 0 does so
    // still, and converted too.
    let mirrored = Typed {
        axis: Axis::Mirrored,
        ..mean.clone()
    };
    assert_eq!(
        axis(Step::Absolute, &mirrored, With::Nothing),
        Axis::Mirrored
    );
    assert_eq!(
        axis(Step::Convert, &mirrored, With::Unit("mV")),
        Axis::Mirrored
    );
    // What is off the axis stays off it.
    let off = Typed {
        axis: Axis::Off,
        ..spread.clone()
    };
    assert_eq!(axis(Step::Scale, &off, With::Number), Axis::Off);
    assert_eq!(axis(Step::Absolute, &off, With::Nothing), Axis::Off);
    // A statistic of samples stands as its name says.
    let of = |name: &str, unit: &str| {
        of_samples(name, unit, Ratio::Unsaid)
            .expect("a statistic")
            .typed
            .axis
    };
    assert_eq!(of("mean", "V"), Axis::Point);
    assert_eq!(of("sigma", "degC"), Axis::Distance);
    assert_eq!(of(crate::GEOMETRIC_MEAN, "dBm"), Axis::Point);
    assert_eq!(of(crate::GEOMETRIC_SIGMA, "V"), Axis::Factor);
}

/// A statistic in dB is of its samples' ratio, which their typing says of
/// samples in dB and their unit of levels, and which a geometric sigma's
/// power keeps; one of linear samples, or in a linear unit, is of none,
/// whatever is said of the samples.
#[test]
fn a_statistic_in_db_is_of_its_samples_ratio() {
    use quantity::evaluator::Decibels::{Amplitude, Power};
    use quantity::evaluator::Ratio::{Conflict, Of, Unsaid};
    let of = |name: &str, unit: &str, said: Ratio| {
        of_samples(name, unit, said)
            .expect("a statistic")
            .typed
            .ratio
    };
    for (name, unit, said, expected) in [
        (crate::GEOMETRIC_SIGMA, "dB", Of(Amplitude), Of(Amplitude)),
        (crate::GEOMETRIC_MEAN, "dB", Of(Power), Of(Power)),
        (crate::GEOMETRIC_SIGMA, "dB", Unsaid, Unsaid),
        // Of samples whose words disagree, a conflict.
        (crate::GEOMETRIC_SIGMA, "dB", Conflict, Conflict),
        // Of levels, their unit's, whatever is said.
        (crate::GEOMETRIC_SIGMA, "dBV", Unsaid, Of(Amplitude)),
        (crate::GEOMETRIC_MEAN, "dBm", Unsaid, Of(Power)),
        (crate::GEOMETRIC_SIGMA, "dBm", Of(Amplitude), Of(Power)),
        // A factor of linear samples is in 1, of no ratio.
        (crate::GEOMETRIC_SIGMA, "V", Of(Power), Unsaid),
        ("sigma", "V", Unsaid, Unsaid),
        ("mean", "V", Of(Amplitude), Unsaid),
    ] {
        assert_eq!(of(name, unit, said), expected, "{name} of {unit}, {said:?}");
    }
    for said in [Of(Power), Conflict] {
        let spread = of_samples(crate::GEOMETRIC_SIGMA, "dB", said)
            .expect("a statistic")
            .typed;
        let raised = step(Step::Raise, &spread, With::Number).expect("a power");
        assert_eq!(raised.typed.ratio, said);
    }
}

/// A product and a quotient are in the product and the quotient of their
/// units, and over a quantity of its own dimension a statistic is their
/// ratio, in 1, its divisor read in the statistic's unit.
#[test]
fn a_product_and_a_quotient_carry_their_units() {
    let spread = typed(Operand::Spread, "V", true);
    assert_eq!(
        gives(step(Step::Multiply, &spread, With::Quantity("A"))).1,
        "V*A"
    );
    assert_eq!(
        gives(step(Step::Divide, &spread, With::Quantity("mohm"))),
        (
            Operand::Spread,
            "V/mohm".to_string(),
            true,
            Some("mohm".to_string())
        )
    );
    assert_eq!(
        gives(step(Step::Divide, &spread, With::Quantity("mV"))),
        (
            Operand::Spread,
            "1".to_string(),
            true,
            Some("V".to_string())
        )
    );
    let ratio = typed(Operand::Estimate, "1", false);
    assert_eq!(
        gives(step(Step::Multiply, &ratio, With::Quantity("A"))).1,
        "A"
    );
}

#[test]
fn what_means_nothing_of_a_statistics_kind_is_refused_in_one_wording() {
    let spread = typed(Operand::Spread, "V", true);
    assert_eq!(
        refused(step(Step::Negate, &spread, With::Nothing)),
        Undefined::Value(never_negated("its negation"))
    );
    assert_eq!(
        refused(step(Step::Multiply, &spread, With::Quantity("dB"))),
        Undefined::Value(
            "an estimate in V takes no product with a value in dB: a statistic multiplies and \
             divides by a linear quantity alone, not by a value in dB, a level, a temperature in \
             degC or a compound unit with a logarithmic part"
                .to_string()
        )
    );
    // A difference plus a temperature is no difference of its unit.
    let drift = typed(Operand::Spread, "K", true);
    assert_eq!(
        refused(step(Step::Plus, &drift, With::Quantity("degC"))),
        Undefined::Value(
            "an estimate in K, a difference, shifts by a difference of its unit, in K, not by a \
             value in degC"
                .to_string()
        )
    );
    assert_eq!(
        refused(step(Step::PlusNumber, &spread, With::Number)),
        Undefined::Type(
            "an estimate in V shifts by a quantity, not by a number: a number shifts an \
             estimate of no dimension"
                .to_string()
        )
    );
    let warm = typed(Operand::Estimate, "degC", false);
    assert!(
        refused(step(Step::Scale, &warm, With::Number))
            .to_string()
            .starts_with("an estimate in degC, an absolute temperature, takes no scale")
    );
    // Converted as a quantity converts, into no level, no value in dB and no
    // unit that it doesn't convert to, nor from a temperature's spread into
    // degC.
    assert!(
        refused(step(Step::Convert, &spread, With::Unit("dBm")))
            .to_string()
            .starts_with("a statistic is linear, and converts to no unit")
    );
    assert!(matches!(
        refused(step(Step::Convert, &spread, With::Unit("A"))),
        Undefined::Quantity(words) if words.contains("they are of different dimensions")
    ));
    assert!(matches!(
        refused(step(Step::Convert, &drift, With::Unit("degC"))),
        Undefined::Quantity(words) if words.contains("\"K\" doesn't convert to \"degC\"")
    ));
    assert_eq!(
        refused(step(Step::Convert, &spread, With::Unit("furlong"))),
        Undefined::Quantity(format!(
            "to(...) states a value in a unit, and \"furlong\" is none: {}",
            quantity::check_unit("furlong").unwrap_err()
        ))
    );
}

/// A geometric statistic takes its own list: a geometric sigma's power by a
/// number, and nothing else; an arithmetic statistic no power.
#[test]
fn a_geometric_statistic_takes_its_list_alone() {
    let factor = typed(Operand::GeometricSpread, "1", false);
    assert_eq!(
        gives(step(Step::Raise, &factor, With::Number)).0,
        Operand::GeometricSpread
    );
    let scaled = refused(step(Step::Scale, &factor, With::Number)).to_string();
    assert!(
        scaled.starts_with("a geometric sigma is a factor")
            && scaled.ends_with(crate::GEOMETRIC_TAKES),
        "{scaled}"
    );
    let mean = typed(Operand::GeometricMean, "V", false);
    assert!(
        refused(step(Step::Raise, &mean, With::Number))
            .to_string()
            .starts_with("geometric_mean(...) takes no power")
    );
    let spread = typed(Operand::Spread, "V", true);
    assert_eq!(
        refused(step(Step::Raise, &spread, With::Number)),
        Undefined::Value(format!("an estimate in V takes no power: {NOTHING_ELSE}"))
    );
}

/// What only a value shows: a negative factor or divisor of a spread, and a
/// geometric sigma's power that isn't positive and finite.
#[test]
fn an_operands_sign_refuses_what_negates_a_spread() {
    assert_eq!(
        signed(Step::Scale, Operand::Spread, -2.0, None),
        Err(Undefined::Value(never_negated("a negative number, -2,")))
    );
    assert_eq!(
        signed(Step::Divide, Operand::Spread, -1.0, Some("mA")),
        Err(Undefined::Value(never_negated(
            "a negative quantity, -1 mA,"
        )))
    );
    assert_eq!(signed(Step::Scale, Operand::Spread, -0.0, None), Ok(()));
    assert_eq!(signed(Step::Scale, Operand::Estimate, -2.0, None), Ok(()));
    for power in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            signed(Step::Raise, Operand::GeometricSpread, power, None).is_err(),
            "{power}"
        );
    }
    assert_eq!(
        signed(Step::Raise, Operand::GeometricSpread, 3.0, None),
        Ok(())
    );
}

/// A divisor of zero, a number's or a quantity's, of either sign, is
/// refused as Python's `1 / 0.0` is: a number's before anything else of the
/// statistic, as `1 / divisor` raises first, and a quantity's after its
/// kinds and its sign; each at the value.
#[test]
fn a_divisor_of_zero_is_refused_at_its_value() {
    let spread = typed(Operand::Spread, "V", true);
    for value in [0.0, -0.0] {
        assert_eq!(
            take(Step::Reciprocal, &spread, With::Number, Some(value)),
            Err(Fault::Value(Undefined::ZeroDivision))
        );
        assert_eq!(
            take(Step::Divide, &spread, With::Quantity("V"), Some(value)),
            Err(Fault::Value(Undefined::ZeroDivision))
        );
    }
    assert_eq!(
        Undefined::ZeroDivision.to_string(),
        "float division by zero"
    );
    // A number's zero before an absolute temperature's refusal of a scale;
    // a quantity's after the kinds' refusal of a quotient by one in dB.
    let warm = typed(Operand::Estimate, "degC", false);
    assert_eq!(
        take(Step::Reciprocal, &warm, With::Number, Some(0.0)),
        Err(Fault::Value(Undefined::ZeroDivision))
    );
    assert!(matches!(
        take(Step::Divide, &spread, With::Quantity("dB"), Some(0.0)),
        Err(Fault::Step(Undefined::Value(_)))
    ));
    // A factor of zero divides nothing, and a value the checker doesn't
    // know refuses nothing of it.
    assert!(take(Step::Scale, &spread, With::Number, Some(0.0)).is_ok());
    assert!(take(Step::Divide, &spread, With::Quantity("V"), None).is_ok());
    // A negative divisor of a spread at its value too.
    assert_eq!(
        take(Step::Divide, &spread, With::Quantity("mA"), Some(-1.0)),
        Err(Fault::Value(Undefined::Value(never_negated(
            "a negative quantity, -1 mA,"
        ))))
    );
}

/// A unit made of kinds and dimensions alone is the run's whatever its
/// operands' spellings; one of the statistic's or both is as theirs are.
#[test]
fn a_units_exactness_is_what_it_is_made_of() {
    let spread = typed(Operand::Spread, "V", true);
    let unit_of = |step: Step, with: With| step_unit_of(step, &spread, with);
    assert_eq!(unit_of(Step::Divide, With::Quantity("mV")), UnitOf::Fixed);
    assert_eq!(unit_of(Step::Divide, With::Quantity("ohm")), UnitOf::Both);
    assert_eq!(unit_of(Step::Multiply, With::Quantity("A")), UnitOf::Both);
    assert_eq!(unit_of(Step::Convert, With::Unit("mV")), UnitOf::Fixed);
    assert_eq!(unit_of(Step::Scale, With::Number), UnitOf::Own);
    assert_eq!(unit_of(Step::Minus, With::Quantity("V")), UnitOf::Own);
    assert!(UnitOf::Fixed.exact(false, false));
    assert!(UnitOf::Own.exact(true, false) && !UnitOf::Own.exact(false, true));
    assert!(UnitOf::Both.exact(true, true) && !UnitOf::Both.exact(true, false));
}

fn step_unit_of(step: Step, of: &Typed, with: With) -> UnitOf {
    self::step(step, of, with)
        .expect("it gives a statistic")
        .unit_of
}

/// A guideline is held by a value of its kind alone, in one wording for the
/// checker and the core.
#[test]
fn a_guideline_is_held_by_its_kind() {
    assert_eq!(holds("s", RESISTOR_SIZE, Operand::Spread, "V"), Ok(()));
    for operand in [Operand::Estimate, Operand::Quantity, Operand::Number] {
        assert_eq!(
            holds("s", RESISTOR_SIZE, operand, "V"),
            Err(
                "s holds resistors' size, which only a spread of Monte Carlo samples holds, a \
                 standard deviation's bound, sigma(...), scaled, multiplied, divided, converted \
                 or its absolute value, and not shifted"
                    .to_string()
            ),
            "{operand:?}"
        );
    }
    for guideline in [RESISTOR_SIZE, SUPPLY_WIRING] {
        assert!(
            holds("g", guideline, Operand::GeometricSpread, "1")
                .unwrap_err()
                .starts_with(&format!(
                    "g holds {guideline}, and a geometric spread, geometric_sigma(...), holds no \
                     guideline"
                ))
        );
    }
    assert_eq!(
        holds("drop", SUPPLY_WIRING, Operand::Quantity, "mV"),
        Ok(())
    );
    assert_eq!(
        holds("drop", SUPPLY_WIRING, Operand::Estimate, "dBV"),
        Ok(())
    );
    assert_eq!(
        holds("drop", SUPPLY_WIRING, Operand::Quantity, "A"),
        Err(
            "drop holds a supply's wiring, which only a drop of a supply or ground holds, in V, \
             and this is in A"
                .to_string()
        )
    );
    assert!(
        holds("drop", SUPPLY_WIRING, Operand::Quantity, "")
            .unwrap_err()
            .ends_with("this is in no unit")
    );
}
