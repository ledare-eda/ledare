// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The one definition of a statistic's arithmetic: which step each operator
//! takes, and what each step gives of a statistic's kind, unit and
//! difference, or refuses, before any figure is computed. The core's
//! figures are estimates_tests.rs's, and the checker's and the run's
//! agreement the runner's arithmetic_tests.rs.

use super::*;

fn typed(operand: Operand, unit: &str, difference: bool) -> Typed {
    Typed {
        operand,
        unit: unit.to_string(),
        difference,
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
    assert_eq!(
        of_samples("sigma", "degC"),
        Ok(typed(Operand::Spread, "K", true))
    );
    assert_eq!(
        of_samples("mean", "degC"),
        Ok(typed(Operand::Estimate, "degC", false))
    );
    assert_eq!(
        of_samples(crate::GEOMETRIC_SIGMA, "V"),
        Ok(typed(Operand::GeometricSpread, "1", false))
    );
    assert_eq!(
        of_samples(crate::GEOMETRIC_SIGMA, "dBm"),
        Ok(typed(Operand::GeometricSpread, "dB", false))
    );
    assert_eq!(
        of_samples(crate::GEOMETRIC_MEAN, "dBm"),
        Ok(typed(Operand::GeometricMean, "dBm", false))
    );
    // Their normative unit, of linear samples; their own of levels.
    assert_eq!(samples_unit("mV"), Ok("V".to_string()));
    assert_eq!(samples_unit("V/V"), Ok("1".to_string()));
    assert_eq!(samples_unit("dBm"), Ok("dBm".to_string()));
    assert!(matches!(samples_unit("g^34"), Err(Undefined::Quantity(_))));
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
