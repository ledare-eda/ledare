// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The kinds that proposals/done/units.md's step 1 lists: scales; prefixes,
//! under an exponent and inside a compound, and the units that take none;
//! degC and K, alone and in compounds; the degrees of V, A, W, J and ohm;
//! V/V and W/W; densities and slopes; zero and negative levels; LSB, alone
//! and in compounds; and the refusals.

use super::*;

fn converts(value: f64, from: &str, to: &str) -> f64 {
    convert(value, from, to).unwrap_or_else(|e| panic!("{e}"))
}

fn refused(value: f64, from: &str, to: &str) -> String {
    match convert(value, from, to) {
        Ok(converted) => panic!("{value} {from} converts to {converted} {to}"),
        Err(e) => e.to_string(),
    }
}

#[track_caller]
fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-12 * expected.abs().max(1e-300),
        "{actual} isn't {expected}"
    );
}

fn degree(unit: &str) -> Rational {
    power_degree(unit).unwrap_or_else(|e| panic!("{e}"))
}

fn half() -> Rational {
    Rational::HALF
}

#[test]
fn scales() {
    assert_eq!(converts(50.0, "%", "1"), 0.5);
    assert_eq!(converts(0.5, "1", "%"), 50.0);
    assert_eq!(converts(3.0, "ppm", "1"), 3e-6);
    assert_eq!(converts(1.0, "%", "ppm"), 10000.0);
    close(converts(180.0, "deg", "rad"), std::f64::consts::PI);
    close(converts(std::f64::consts::PI, "rad", "deg"), 180.0);
    close(
        converts(45.0, "deg", "mrad"),
        std::f64::consts::FRAC_PI_4 * 1000.0,
    );
    assert_eq!(converts(2.0, "%/K", "ppm/K"), 20000.0);
}

/// A square, `sq`, is a number, a strip's length over its width, with no
/// prefix: a sheet resistance in ohm/sq times a count of squares, a length
/// over a length, is a resistance in ohm, as like units cancel, and a sheet
/// resistance is of a resistance's dimension (decisions/specs.md, "A square,
/// sq, is a number, ...").
#[test]
fn a_square_is_a_number() {
    for unit in ["1", "m/m", "nm/nm", "V/V"] {
        assert!(same_dimension("sq", unit).unwrap(), "{unit}");
    }
    assert_eq!(converts(3.0, "sq", "nm/nm"), 3.0);
    assert_eq!(converts(6000.0, "nm/um", "sq"), 6.0);
    assert_eq!(converts(2.0, "sq", "1"), 2.0);
    // ohm/sq times a ratio of lengths is ohm, the values multiplied and
    // nothing converted.
    let resistance = product("ohm/sq", "nm/nm").unwrap();
    assert_eq!(resistance, "(ohm/sq)*(nm/nm)");
    assert!(same_dimension(&resistance, "ohm").unwrap());
    assert_eq!(converts(2322.0, &resistance, "ohm"), 2322.0);
    assert_eq!(converts(387.0, "ohm/sq", "kohm/sq"), 0.387);
    assert_eq!(converts(387.0, "ohm/sq", "ohm"), 387.0);
    // No prefix: a square is a count.
    assert!(check_unit("ksq").is_err());
    assert!(check_unit("msq").is_err());
    assert_eq!(normative("ohm/sq").unwrap(), "ohm");
}

#[test]
fn a_power_of_ten_converts_as_the_decimal_reads() {
    assert_eq!(converts(37575.0, "nm", "um"), 37.575);
    assert_eq!(converts(5e-05, "A", "uA"), 50.0);
    assert_eq!(converts(50.0, "uA", "A"), 5e-05);
    assert_eq!(converts(1.0, "um^2", "m^2"), 1e-12);
    assert_eq!(converts(1.5, "um^2", "m^2"), 1.5e-12);
    assert_eq!(converts(3.0, "fF", "F"), 3e-15);
    assert_eq!(converts(1.5, "mV", "V"), 0.0015);
    assert_eq!(converts(1.2, "V", "mV"), 1200.0);
    assert_eq!(converts(250.0, "nm", "um"), 0.25);
    assert_eq!(converts(7.0, "pF", "fF"), 7000.0);
    assert_eq!(converts(1.0, "W", "kg*m^2/s^3"), 1.0);
    assert_eq!(converts(1.0, "mW", "g*m^2/s^3"), 1.0);
    assert_eq!(converts(2.0, "kg", "g"), 2000.0);
    // Past 10^22, in exact steps.
    assert_eq!(converts(1.0, "Qm", "qm"), 1e60);
    assert_eq!(converts(1.0, "qm", "Qm"), 1e-60);
}

#[test]
fn a_prefix_belongs_to_its_symbol_under_an_exponent() {
    assert_eq!(converts(1.0, "mm^2", "m^2"), 1e-6);
    assert_eq!(converts(1.0, "um^3", "m^3"), 1e-18);
    assert_eq!(converts(1.0, "ms^2", "s^2"), 1e-6);
    close(converts(1.0, "kHz^(1/2)", "Hz^(1/2)"), 1000f64.sqrt());
    assert_eq!(converts(1.0, "nV/Hz^(1/2)", "V/Hz^(1/2)"), 1e-9);
    assert_eq!(converts(1.0, "fF/um^2", "F/m^2"), 1e-3);
}

#[test]
fn a_prefix_inside_a_compound() {
    // 1 V per (1 % per mm) is 1 V per 10 per m, 0.1 V*m.
    assert_eq!(converts(1.0, "V/(%/mm)", "V*m"), 0.1);
    assert_eq!(converts(1.0, "V/(%/mm)", "mV*mm"), 100000.0);
    assert_eq!(converts(1.0, "uA/V", "S"), 1e-6);
    assert_eq!(converts(1.0, "%*um", "m"), 1e-8);
    assert!(same_dimension("V*A", "W").unwrap());
    assert!(same_dimension("A/V", "S").unwrap());
    assert!(same_dimension("ohm*F", "s").unwrap());
}

#[test]
fn the_units_that_take_no_prefix() {
    for unit in ["kLSB", "mdB", "kdBm", "mdegC", "mppm", "kdeg"] {
        let reason = check_unit(unit).unwrap_err().to_string();
        assert!(reason.contains("takes no prefix"), "{unit}: {reason}");
    }
    assert!(check_unit("u1").is_err());
}

#[test]
fn degc_alone_is_an_absolute_temperature() {
    assert_eq!(converts(27.0, "degC", "degC"), 27.0);
    assert!(refused(27.0, "degC", "K").contains("degC alone is an absolute temperature"));
    assert!(refused(1.0, "K", "degC").contains("its differences are in K"));
    assert!(refused(1.0, "degC", "mK").contains("absolute temperature"));
    assert!(!same_dimension("degC", "K").unwrap());
    assert_eq!(difference_unit("degC").unwrap(), "K");
    assert_eq!(difference_unit("(degC)").unwrap(), "K");
    assert!(!has_true_zero("degC").unwrap());
    assert_eq!(normative("degC").unwrap(), "degC");
    assert_eq!(degree("degC"), Rational::ZERO);
}

#[test]
fn k_is_a_difference_and_takes_prefixes() {
    assert_eq!(converts(5.0, "mK", "K"), 0.005);
    assert_eq!(difference_unit("mK").unwrap(), "mK");
    assert!(has_true_zero("K").unwrap());
    assert_eq!(normative("mK").unwrap(), "K");
}

#[test]
fn in_a_compound_degc_reads_as_k() {
    assert_eq!(converts(3.0, "ppm/degC", "ppm/K"), 3.0);
    assert_eq!(converts(3.0, "ppm/degC", "1/K"), 3e-6);
    assert_eq!(converts(2.0, "mV/degC", "V/K"), 0.002);
    assert_eq!(converts(1.0, "degC^2", "K^2"), 1.0);
    assert_eq!(normative("ppm/degC").unwrap(), "1/K");
    assert!(has_true_zero("mV/degC").unwrap());
    assert_eq!(difference_unit("ppm/degC").unwrap(), "ppm/degC");
}

#[test]
fn the_power_degrees() {
    assert_eq!(degree("V"), half());
    assert_eq!(degree("A"), half());
    assert_eq!(degree("W"), Rational::ONE);
    assert_eq!(degree("J"), Rational::ONE);
    assert_eq!(degree("ohm"), Rational::ZERO);
    assert_eq!(degree("S"), Rational::ZERO);
    assert_eq!(degree("F"), Rational::ZERO);
    assert_eq!(degree("Hz"), Rational::ZERO);
    assert_eq!(degree("kg"), Rational::ONE);
    assert_eq!(degree("V/Hz^(1/2)"), half());
    assert_eq!(degree("V^2/Hz"), Rational::ONE);
    assert_eq!(degree("A^2"), Rational::ONE);
    // Like units cancel, and a ratio of them has no power degree: which a
    // ratio is of a conversion names (amplitude_db or power_db).
    assert_eq!(degree("V/V"), Rational::ZERO);
    assert_eq!(degree("W/W"), Rational::ZERO);
    assert_eq!(degree("V^2/V^2"), Rational::ZERO);
    assert_eq!(degree("V*(V/V)"), half());
    assert_eq!(degree("LSB"), Rational::ZERO);
    assert!(power_degree("dB").is_err());
}

#[test]
fn a_level_is_20_log10_of_degree_one_half_and_10_log10_of_degree_one() {
    assert_eq!(converts(10.0, "V", "dBV"), 20.0);
    assert_eq!(converts(10.0, "A^2*ohm", "dBW"), 10.0);
    assert_eq!(converts(100.0, "W", "dBW"), 20.0);
    assert_eq!(converts(1.0, "W", "dBm"), 30.0);
    assert_eq!(converts(1.0, "mW", "dBm"), 0.0);
    assert_eq!(converts(1.0, "J/s", "dBW"), 0.0);
    assert_eq!(converts(0.0, "dBm", "dBW"), -30.0);
    assert_eq!(converts(-30.0, "dBW", "dBm"), 0.0);
    assert_eq!(converts(20.0, "dBV", "V"), 10.0);
    assert_eq!(converts(0.0, "dBV", "mV"), 1000.0);
    close(converts(0.0, "dBu", "V"), 0.6f64.sqrt());
    close(converts(0.0, "dBu", "dBV"), 20.0 * 0.6f64.sqrt().log10());
    close(converts(1.0, "V", "dBu"), -20.0 * 0.6f64.sqrt().log10());
    assert!(refused(1.0, "ohm/ohm", "dB").contains("the level of a ratio"));
    assert!(refused(1.0, "ohm", "dB").contains("the level of a ratio"));
    assert!(refused(1.0, "ohm", "dBm").contains("another dimension"));
    assert!(refused(0.0, "dBm", "dBV").contains("levels of different dimensions"));
    assert!(refused(0.0, "dBm", "V").contains("another dimension"));
}

/// Like units cancel, as in SI: a quotient of two units of one dimension is
/// of no dimension, so that `V/V`, `A/A`, `W/W`, `F/F`, `m/m` and `1` are
/// one dimension, and a ratio of like units scales a quantity into its own
/// dimension (decisions/specs.md, "Two units are of one dimension where a
/// value converts from one to the other, ...").
#[test]
fn like_units_cancel() {
    let ratios = ["V/V", "A/A", "W/W", "F/F", "m/m", "1", "%", "ppm", "mV/V"];
    for a in ratios {
        for b in ratios {
            assert!(same_dimension(a, b).unwrap(), "{a} and {b}");
        }
    }
    // Converted by their factors alone, which a ratio's text doesn't change.
    assert_eq!(converts(1.0, "V/V", "1"), 1.0);
    assert_eq!(converts(2.0, "A/A", "V/V"), 2.0);
    assert_eq!(converts(500.0, "mV/V", "1"), 0.5);
    assert_eq!(converts(0.5, "V/V", "%"), 50.0);
    assert_eq!(converts(3.0, "(V/V)/(V/V)", "1"), 3.0);
    assert_eq!(converts(500.0, "(mV/V)/(V/V)", "1"), 0.5);
    assert_eq!(converts(4.0, "V^2/V^2", "W/W"), 4.0);
    assert_eq!(converts(1.0, "deg/deg", "1"), 1.0);
    // A ratio of like units scales a quantity into its own dimension.
    for (unit, of) in [
        ("V*(V/V)", "V"),
        ("(V/V)*V", "V"),
        ("A*(F/F)", "A"),
        ("(V/V)*(F/F)", "V/V"),
        ("V/(A/A)", "V"),
        ("(V/V)/(%/mm)", "m"),
        ("(ohm/sq)*sq", "ohm"),
    ] {
        assert!(same_dimension(unit, of).unwrap(), "{unit} and {of}");
    }
    assert_eq!(converts(2.0, "V*(V/V)", "V"), 2.0);
    assert_eq!(converts(2.0, "mV*(V/V)", "V"), 0.002);
    assert_eq!(converts(2.0, "V*(mV/V)", "mV"), 2.0);
    // A product and a quotient keep the text that they are made of.
    assert_eq!(product("V", "V/V").unwrap(), "V*(V/V)");
    assert_eq!(quotient("V", "V").unwrap(), "V/V");
    // A ratio's value in dB is a conversion's, which names what it is of.
    assert!(refused(1.0, "(V/V)/(V/V)", "dB").contains("the level of a ratio"));
}

/// A value in dB converts to no linear unit, and none to dB, as dB doesn't
/// say whether its ratio is of amplitudes or of powers (decisions/specs.md,
/// "Arithmetic on quantities follows its operands' kinds, ..."): a
/// conversion that names which, `amplitude_db` or `power_db`, states one.
#[test]
fn v_per_v_and_w_per_w() {
    for (from, to) in [
        ("V/V", "dB"),
        ("W/W", "dB"),
        ("V^2/V^2", "dB"),
        ("A/A", "dB"),
        ("mV/V", "dB"),
        ("dB", "V/V"),
        ("dB", "W/W"),
        ("1", "dB"),
        ("%", "dB"),
        ("LSB/LSB", "dB"),
    ] {
        assert_eq!(
            refused(1.0, from, to),
            format!(
                "\"{from}\" doesn't convert to \"{to}\": dB is the level of a ratio, which \
                 doesn't say whether the ratio is of amplitudes or of powers, and converts to no \
                 linear unit"
            )
        );
        assert!(!same_dimension(from, to).unwrap(), "{from} {to}");
    }
    assert_eq!(converts(10.0, "mV/V", "V/V"), 0.01);
    assert_eq!(converts(0.0, "dB", "dB"), 0.0);
    // A ratio of like units is a number, whatever its text.
    assert_eq!(converts(2.0, "V/V", "W/W"), 2.0);
    assert_eq!(converts(2.0, "V/V", "A/A"), 2.0);
    // A field of dimension V/V takes any linear unit of no dimension, not
    // dB; one of dimension 1 alike.
    for unit in ["V/V", "mV/V", "1", "A/A", "V^2/V^2", "W/W", "%"] {
        of_dimension(unit, "V/V").unwrap_or_else(|e| panic!("{e}"));
        of_dimension(unit, "1").unwrap_or_else(|e| panic!("{e}"));
    }
    for unit in ["dB", "dBV"] {
        assert!(of_dimension(unit, "V/V").is_err(), "{unit}");
        assert!(of_dimension(unit, "1").is_err(), "{unit}");
    }
    let reason = of_dimension("dBm", "V/V").unwrap_err().to_string();
    assert!(
        reason.starts_with("\"dBm\" is no unit of dimension \"V/V\": "),
        "{reason}"
    );
}

#[test]
fn densities() {
    assert_eq!(converts(1.0, "mW/Hz", "dBm/Hz"), 0.0);
    assert_eq!(converts(1.0, "W/Hz", "dBm/Hz"), 30.0);
    assert_eq!(converts(1.0, "nV/Hz^(1/2)", "dBV/Hz^(1/2)"), -180.0);
    close(converts(-180.0, "dBV/Hz^(1/2)", "nV/Hz^(1/2)"), 1.0);
    assert_eq!(converts(0.0, "dBm/Hz", "dBm/kHz"), 30.0);
    assert_eq!(converts(0.0, "dBm/Hz", "dBW/Hz"), -30.0);
    close(converts(-174.0, "dBm/Hz", "W/Hz"), 10f64.powf(-20.4));
    assert_eq!(normative("dBm/Hz").unwrap(), "J");
    assert_eq!(normative("dBV/Hz^(1/2)").unwrap(), "V/Hz^(1/2)");
    assert_eq!(normative("dBm/kHz").unwrap(), "J");
    assert_eq!(difference_unit("dBm/Hz").unwrap(), "dB");
    assert!(!has_true_zero("dBm/Hz").unwrap());
    // A power density isn't an amplitude density, nor a level.
    assert!(refused(1.0, "V^2/Hz", "dBV/Hz^(1/2)").contains("another dimension"));
    assert!(refused(0.0, "dBm/Hz", "dBm").contains("levels of different dimensions"));
    // A density of a ratio converts to no other unit, as dB doesn't say
    // whether its ratio is of amplitudes or of powers.
    assert!(refused(100.0, "(V/V)/Hz", "dB/Hz").contains("the level of a ratio"));
    assert!(refused(0.0, "dB/Hz", "(V/V)/Hz").contains("the level of a ratio"));
    assert!(refused(0.0, "dB/Hz", "dB/kHz").contains("converts to no other unit"));
    assert_eq!(converts(-3.0, "dB/Hz", "dB/Hz"), -3.0);
}

#[test]
fn slopes() {
    assert_eq!(converts(1.0, "dB/K", "dB/mK"), 0.001);
    assert_eq!(converts(1.0, "dB/mK", "dB/K"), 1000.0);
    assert_eq!(converts(0.5, "dB/degC", "dB/K"), 0.5);
    assert_eq!(converts(1.0, "dB/V", "dB/mV"), 0.001);
    // A difference of levels is in dB, whichever their reference.
    assert_eq!(converts(1.0, "dBm/K", "dB/K"), 1.0);
    // A slope has no linear unit.
    assert!(refused(1.0, "dB/K", "(V/V)/K").contains("a slope"));
    assert!(refused(1.0, "(V/V)/K", "dB/K").contains("a slope"));
    assert!(refused(1.0, "dB/K", "dB").contains("a slope"));
    assert!(refused(1.0, "dB/K", "dB/s").contains("a slope"));
    assert_eq!(difference_unit("dB/mK").unwrap(), "dB/mK");
    assert!(has_true_zero("dB/K").unwrap());
    assert_eq!(normative("dB/mK").unwrap(), "dB/K");
    assert_eq!(normative("dBm/V").unwrap(), "dB/V");
    of_dimension("dB/mK", "dB/K").unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn zero_and_negative_levels() {
    assert_eq!(converts(0.0, "W", "dBm"), f64::NEG_INFINITY);
    assert_eq!(converts(-0.0, "V", "dBV"), f64::NEG_INFINITY);
    assert_eq!(converts(f64::NEG_INFINITY, "dBV", "V"), 0.0);
    // -inf compares, as the worst of levels.
    assert!(converts(0.0, "mW", "dBm") < converts(1e-300, "mW", "dBm"));
    assert!(converts(f64::NAN, "mW", "dBm").is_nan());
    assert_eq!(
        refused(-100.0, "mV", "dBV"),
        "-100 mV has no level in dBV: a level is of a magnitude"
    );
    assert!(refused(-1e-3, "mW", "dBm").contains("a level is of a magnitude"));
    // A negative level is a magnitude below the reference.
    assert_eq!(converts(-20.0, "dBV", "V"), 0.1);
}

#[test]
fn lsb() {
    assert_eq!(converts(0.5, "LSB", "LSB"), 0.5);
    assert_eq!(converts(1.0, "LSB*um/V", "LSB*m/V"), 1e-6);
    assert_eq!(converts(1.0, "LSB/(%/mm)", "LSB*m"), 0.1);
    assert_eq!(degree("LSB*m/V"), -half());
    assert!(has_true_zero("LSB").unwrap());
    assert_eq!(difference_unit("LSB").unwrap(), "LSB");
    assert_eq!(normative("LSB").unwrap(), "LSB");
    assert!(refused(0.5, "LSB", "dB").contains("the level of a ratio"));
    assert!(check_unit("kLSB").is_err());
}

#[test]
fn the_refusals() {
    // A value in LSB held to a limit in amperes.
    assert_eq!(
        refused(0.5, "LSB", "A"),
        "\"LSB\" doesn't convert to \"A\": they are of different dimensions"
    );
    assert!(!same_dimension("LSB", "A").unwrap());
    assert!(!same_dimension("LSB", "1").unwrap());
    assert!(!same_dimension("V", "A").unwrap());
    assert!(!same_dimension("rad", "1").unwrap());
    assert!(!same_dimension("deg", "%").unwrap());
    assert!(refused(1.0, "F", "V").contains("different dimensions"));
    assert!(convert(1.0, "volt", "V").is_err());
    assert!(same_dimension("V", "volt").is_err());
}

#[test]
fn a_dimension_states_its_kind() {
    for dimension in [
        "any", "V/V", "dB", "dBm", "dB/K", "dBm/Hz", "dB/Hz", "degC", "1",
    ] {
        check_dimension(dimension).unwrap_or_else(|e| panic!("{dimension}: {e}"));
    }
    assert!(check_dimension("Volt").is_err());
    of_dimension("dBm", "any").unwrap();
    of_dimension("degC", "any").unwrap();
    assert!(of_dimension("volt", "any").is_err());
    of_dimension("degC", "degC").unwrap();
    assert!(of_dimension("K", "degC").is_err());
    of_dimension("mK", "K").unwrap();
    // A slope and a density are compounds with a logarithmic part; a level
    // alone, a linear unit and degC aren't.
    for unit in ["dB/K", "dB/%", "dBm/Hz", "dB/Hz", "dB/kHz"] {
        assert!(compound_logarithmic(unit).unwrap(), "{unit}");
    }
    for unit in ["dB", "dBm", "dBV", "V/V", "1", "%/K", "degC", "K"] {
        assert!(!compound_logarithmic(unit).unwrap(), "{unit}");
    }
    assert!(compound_logarithmic("volt").is_err());
}

#[test]
fn a_field_takes_units_of_its_kind_alone() {
    let takes = |dimension: &str, units: &[&str]| {
        for unit in units {
            of_dimension(unit, dimension).unwrap_or_else(|e| panic!("{unit} in {dimension}: {e}"));
        }
    };
    let refuses = |dimension: &str, units: &[&str]| {
        for unit in units {
            assert!(
                of_dimension(unit, dimension).is_err(),
                "{unit} in {dimension}"
            );
        }
    };
    // Within its kind a file chooses the unit.
    takes("V", &["V", "mV"]);
    takes("V/V", &["V/V", "mV/V"]);
    takes("dB", &["dB"]);
    takes("dBm", &["dBm", "dBW"]);
    takes("dBV", &["dBV", "dBu"]);
    takes("dB/K", &["dB/K", "dB/mK", "dB/degC", "dBm/K"]);
    takes("dBm/Hz", &["dBm/Hz", "dBW/Hz", "dBm/kHz"]);
    takes("dB/Hz", &["dB/Hz"]);
    // A unit of another kind is refused, though it converts.
    refuses("V/V", &["dB"]);
    refuses("W/W", &["dB"]);
    refuses("V", &["dBV", "dBu"]);
    refuses("W", &["dBm", "dBW"]);
    refuses("dB", &["V/V", "W/W", "1", "dBm", "dB/Hz", "dB/K"]);
    refuses("dBm", &["W", "mW", "dB", "dBV", "dBm/Hz"]);
    refuses("dB/K", &["(V/V)/K", "1/K", "dB"]);
    refuses("dBm/Hz", &["W/Hz", "dBm", "dB/Hz"]);
    refuses("dB/Hz", &["(V/V)/Hz", "dB", "dBm/Hz"]);
    assert_eq!(
        of_dimension("dB", "V/V").unwrap_err().to_string(),
        "\"dB\" is no unit of dimension \"V/V\": a field of \"V/V\" takes linear units, and \
         \"dB\" is a ratio in dB"
    );
    assert_eq!(
        of_dimension("V/V", "dB").unwrap_err().to_string(),
        "\"V/V\" is no unit of dimension \"dB\": a field of \"dB\" takes dB alone, and \"V/V\" \
         is a linear unit"
    );
    assert_eq!(
        of_dimension("mW", "dBm").unwrap_err().to_string(),
        "\"mW\" is no unit of dimension \"dBm\": a field of \"dBm\" takes levels, and \"mW\" is \
         a linear unit"
    );
    assert_eq!(
        of_dimension("1/K", "dB/K").unwrap_err().to_string(),
        "\"1/K\" is no unit of dimension \"dB/K\": a field of \"dB/K\" takes compound units with \
         a logarithmic part, and \"1/K\" is a linear unit"
    );
    // Of one kind, the conversion's own reason.
    assert!(
        of_dimension("dBV", "dBm")
            .unwrap_err()
            .to_string()
            .contains("levels of different dimensions")
    );
}

#[test]
fn the_normative_units() {
    for (unit, expected) in [
        // The unit that the registry names for the dimension.
        ("W", "W"),
        ("V*A", "W"),
        ("kg*m^2/s^3", "W"),
        ("A^2*ohm", "W"),
        ("uA", "A"),
        ("kg", "g"),
        ("mK", "K"),
        ("degC^2/degC", "K"),
        ("A/V", "S"),
        ("1/s", "Hz"),
        ("ohm*F", "s"),
        ("um^2/um", "m"),
        ("%*um", "m"),
        ("%", "1"),
        ("ppm", "1"),
        ("1", "1"),
        // A ratio of like units, of none, as they cancel.
        ("mV/V", "1"),
        ("V^2/V^2", "1"),
        ("(V/V)^2", "1"),
        ("(V/V)^(1/2)", "1"),
        ("(mV/V)^3", "1"),
        ("1/(V/V)", "1"),
        ("(V*m)/(mV*mm)", "1"),
        ("(V/V)^(1/2)*m", "m"),
        ("V*(V/V)", "V"),
        ("ohm/sq", "ohm"),
        // Else the composition, alike for every spelling of a dimension.
        ("(mV)", "V"),
        ("V/(%/mm)", "V*m"),
        ("V*m", "V*m"),
        ("(W/A)*mm", "V*m"),
        ("(V/V)/(%/mm)", "m"),
        ("LSB/(%/mm)", "LSB*m"),
        ("LSB*um/V", "LSB*m/V"),
        ("%/mm", "1/m"),
        ("ppm/degC", "1/K"),
        ("deg/s", "rad/s"),
        ("um^2", "m^2"),
        ("mV/Hz^(1/2)", "V/Hz^(1/2)"),
        ("nV^2/Hz", "V^2/Hz"),
        ("mV/us", "V/s"),
        ("fF/um^2", "A/(V*Hz*m^2)"),
        // A level's linear unit's; W/Hz is J's dimension.
        ("dBm", "W"),
        ("dBu", "V"),
        ("dBm/Hz", "J"),
        ("dBV/Hz^(1/2)", "V/Hz^(1/2)"),
    ] {
        let normal = normative(unit).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(normal, expected, "{unit}");
        assert_eq!(normative(&normal).unwrap(), normal, "{unit}");
        if parse(unit).is_ok_and(|u| matches!(u.kind, Kind::Linear(_))) {
            assert!(
                same_dimension(unit, &normal).unwrap(),
                "{unit} and {normal}"
            );
        }
    }
    assert!(
        normative("dB")
            .unwrap_err()
            .to_string()
            .contains("no normative unit")
    );
}

#[test]
fn products_and_quotients_are_expressions() {
    assert_eq!(product("V", "A").unwrap(), "V*A");
    assert_eq!(product("V/V", "m").unwrap(), "(V/V)*m");
    assert_eq!(product("A*s", "V").unwrap(), "A*s*V");
    assert_eq!(quotient("A", "V").unwrap(), "A/V");
    assert_eq!(quotient("A*s", "V").unwrap(), "A*s/V");
    assert_eq!(quotient("V", "A*s").unwrap(), "V/(A*s)");
    assert_eq!(quotient("V/A", "s").unwrap(), "(V/A)/s");
    // A gradient sensitivity's unit: its values' over the gradient's.
    assert_eq!(quotient("V", "%/mm").unwrap(), "V/(%/mm)");
    assert_eq!(quotient("V/V", "%/mm").unwrap(), "(V/V)/(%/mm)");
    assert_eq!(quotient("LSB", "%/mm").unwrap(), "LSB/(%/mm)");
    assert_eq!(quotient("dB", "%/mm").unwrap(), "dB/(%/mm)");
    assert!(same_dimension("(V/V)/(%/mm)", "(V/V)*m").unwrap());
    assert!(same_dimension("(V/V)/(%/mm)", "m").unwrap());
    assert_eq!(quotient("dB", "K").unwrap(), "dB/K");
    assert_eq!(quotient("dBm", "Hz").unwrap(), "dBm/Hz");
    assert_eq!(quotient("degC", "%/mm").unwrap(), "degC/(%/mm)");
    // A ratio as written: V over V is V/V, of 1's dimension.
    assert_eq!(quotient("V", "V").unwrap(), "V/V");
    assert!(same_dimension(&quotient("V", "V").unwrap(), "1").unwrap());
    // A level stands alone or over a unit.
    assert!(product("dB", "K").is_err());
    assert!(quotient("K", "dB").is_err());
    assert!(product("volt", "A").is_err());
}

#[test]
fn a_level_over_a_unit_stays_over_one_unit() {
    // A slope or a density over another unit is its level over the product
    // of the two denominators, as a level stands alone or over a unit: a
    // slope's gradient sensitivity.
    assert_eq!(quotient("dB/K", "s").unwrap(), "dB/(K*s)");
    assert_eq!(quotient("dB/K", "V/m").unwrap(), "dB/(K*(V/m))");
    assert_eq!(quotient("dB/K", "%/mm").unwrap(), "dB/(K*(%/mm))");
    assert_eq!(quotient("dBm/Hz", "K").unwrap(), "dBm/(Hz*K)");
    assert_eq!(quotient("dB/(K*s)", "m").unwrap(), "dB/((K*s)*m)");
    assert_eq!(quotient("dBV/Hz^(1/2)", "K").unwrap(), "dBV/(Hz^(1/2)*K)");
    // A slope times a unit is its level over its denominator over the unit.
    assert_eq!(product("dB/K", "s").unwrap(), "dB/(K/s)");
    assert_eq!(product("m", "dB/K").unwrap(), "dB/(K/m)");
    assert_eq!(product("dB/K", "V/m").unwrap(), "dB/(K/(V/m))");
    close(convert(1.0, "dB/(K*(V/m))", "dB/(K*(mV/mm))").unwrap(), 1.0);
    close(convert(1.0, "dB/(K*s)", "dB/(K*ms)").unwrap(), 1e-3);
    // Every quotient of a linear unit, a level alone or an absolute
    // temperature by a linear unit is a unit; of a slope or a density, it
    // is one that reads as what it means, or an error where none can, as
    // where the denominators cancel (a density over seconds).
    let denominators = ["s", "K", "V/m", "%/mm", "A*s", "Hz^(1/2)", "m^2", "V/V"];
    for unit in [
        "V",
        "mV",
        "V/V",
        "dB",
        "dBm",
        "degC",
        "K",
        "LSB",
        "%",
        "1",
        "V/(%/mm)",
        "(V/V)/(%/mm)",
        "A*s",
        "V^2/Hz",
    ] {
        for per in denominators {
            let built = quotient(unit, per).unwrap_or_else(|e| panic!("{unit} over {per}: {e}"));
            check_unit(&built).unwrap();
        }
    }
    for unit in ["dB/K", "dBm/Hz", "dBV/Hz^(1/2)"] {
        for per in denominators {
            match quotient(unit, per) {
                Ok(built) => assert_eq!(kind(&built).unwrap(), "slope", "{unit} over {per}"),
                Err(error) => assert!(error.to_string().contains("reads as another")),
            }
        }
    }
    assert!(quotient("dBm/Hz", "s").is_err());
    // Two levels make none.
    assert!(product("dB/K", "dB/K").is_err());
    assert!(quotient("dB/K", "dB").is_err());
}

#[test]
fn a_product_or_quotient_reads_as_what_it_means_or_is_refused() {
    // A slope times its denominator is a difference of levels, not a slope
    // over a ratio of temperatures.
    let refused = product("dB/K", "K").unwrap_err().to_string();
    assert!(refused.contains("dB/(K/K) reads as another"), "{refused}");
    // A slope over a unit that makes its denominator a frequency would read
    // as a density, an absolute level per hertz.
    let refused = quotient("dB/(Hz*m)", "%/mm").unwrap_err().to_string();
    assert!(refused.contains("reads as another"), "{refused}");
    assert_eq!(kind("dB/((Hz*m)*(%/mm))").unwrap(), "level");
    // A density over a unit is a slope of it.
    assert_eq!(kind(&quotient("dBm/Hz", "K").unwrap()).unwrap(), "slope");
    // The gradient sensitivities of linear values and of levels stay.
    assert_eq!(quotient("V", "%/mm").unwrap(), "V/(%/mm)");
    assert_eq!(quotient("dB", "%/mm").unwrap(), "dB/(%/mm)");
    assert_eq!(quotient("dB", "V/m").unwrap(), "dB/(V/m)");
    assert_eq!(quotient("dB/K", "%/mm").unwrap(), "dB/(K*(%/mm))");
}

#[test]
fn the_kinds_of_units() {
    for (unit, expected) in [
        ("dB", "level"),
        ("dBm", "level"),
        ("dBm/Hz", "level"),
        ("dB/K", "slope"),
        ("degC", "absolute"),
        ("K", "linear"),
        ("V", "linear"),
        ("V/V", "linear"),
        ("LSB", "linear"),
        ("degC/(%/mm)", "linear"),
    ] {
        assert_eq!(kind(unit).unwrap(), expected, "{unit}");
    }
}

#[test]
fn a_table_prefixes_the_leading_symbol_where_it_takes_one() {
    let shown = |value: f64, unit: &str| {
        let (value, unit) = with_prefix(value, unit);
        (format!("{value:.4}"), unit)
    };
    let pair = |value: &str, unit: &str| (value.to_string(), unit.to_string());
    assert_eq!(shown(0.5, "mV"), pair("500.0000", "uV"));
    assert_eq!(shown(0.0278, "V"), pair("27.8000", "mV"));
    assert_eq!(shown(430.2, "um^2"), pair("430.2000", "um^2"));
    assert_eq!(shown(4.302e-10, "m^2"), pair("430.2000", "um^2"));
    assert_eq!(shown(1.2345e-8, "m^2"), pair("12345.0000", "um^2"));
    assert_eq!(shown(2.76e-5, "V/(%/mm)"), pair("27.6000", "uV/(%/mm)"));
    assert_eq!(shown(8.6e6, "Hz"), pair("8.6000", "MHz"));
    // A sheet resistance is a resistance's dimension, as a square is a
    // number.
    assert_eq!(shown(1029.0, "ohm/sq"), pair("1.0290", "kohm/sq"));
    // As recorded: no prefix, an exponent that isn't whole, a level, a
    // value of no dimension, on which a prefix would read as another unit,
    // a step, a unit that the prefix would put past the registry's bounds,
    // a value that the prefixes don't reach, a subnormal one.
    for (value, unit) in [
        (0.5, "dBm"),
        (40.0, "dB"),
        (0.5, "V/V"),
        (0.5, "mV/V"),
        (2000.0, "A/A"),
        (0.3, "LSB"),
        (25.0, "degC"),
        (0.002, "m^(1/2)"),
        (1e-15, "V*qm^13"),
        (1e-310, "m^34"),
        (1e308, "km"),
        (1e-40, "V"),
        (0.0, "mV"),
        (f64::NAN, "V"),
    ] {
        let (shown, written) = with_prefix(value, unit);
        assert_eq!(written, unit, "{value} {unit}");
        assert!(
            shown == value || (shown.is_nan() && value.is_nan()),
            "{value} {unit}"
        );
    }
}

#[test]
fn a_unit_without_its_leading_prefix() {
    let unprefixed = |unit: &str| super::unprefixed(unit).unwrap();
    assert_eq!(unprefixed("mV").as_deref(), Some("V"));
    assert_eq!(unprefixed("V").as_deref(), Some("V"));
    assert_eq!(unprefixed("um^2").as_deref(), Some("m^2"));
    assert_eq!(unprefixed("m^2").as_deref(), Some("m^2"));
    assert_eq!(unprefixed("s").as_deref(), Some("s"));
    assert_eq!(unprefixed("kohm").as_deref(), Some("ohm"));
    assert_eq!(unprefixed("mK").as_deref(), Some("K"));
    // The leading symbol's alone, in a compound.
    assert_eq!(unprefixed("uV/(%/mm)").as_deref(), Some("V/(%/mm)"));
    assert_eq!(unprefixed("m/V").as_deref(), Some("m/V"));
    assert_eq!(unprefixed("mV^2/Hz").as_deref(), Some("V^2/Hz"));
    assert_eq!(unprefixed("nA*s").as_deref(), Some("A*s"));
    assert_eq!(unprefixed("kohm/sq").as_deref(), Some("ohm/sq"));
    // None where a prefix would read as another unit, or none is taken.
    for unit in [
        "dBm",
        "dB",
        "dB/K",
        "dBm/Hz",
        "V/V",
        "mV/V",
        "(V/V)/(%/mm)",
        "LSB",
        "LSB*m/V",
        "%",
        "deg",
        "1",
        "1/K",
        "degC",
        "(mV/A)^2",
        "(V*A)",
        "m^(1/2)",
    ] {
        assert_eq!(super::unprefixed(unit).unwrap(), None, "{unit}");
    }
    assert!(super::unprefixed("volt").is_err());
}

#[test]
fn value_in_reads_a_quantity() {
    let quantity = |value: Option<f64>, unit: Option<&str>| Quantity {
        value,
        unit: unit.map(str::to_string),
        ..Default::default()
    };
    assert_eq!(
        value_in(&quantity(Some(5.0), Some("uA")), "A").unwrap(),
        5e-6
    );
    assert_eq!(
        value_in(&quantity(Some(0.0), Some("V")), "mV").unwrap(),
        0.0
    );
    assert_eq!(
        value_in(&quantity(None, Some("V")), "V")
            .unwrap_err()
            .to_string(),
        "a quantity without its value"
    );
    assert_eq!(
        value_in(&quantity(Some(1.0), None), "V")
            .unwrap_err()
            .to_string(),
        "a quantity without its unit"
    );
    assert!(value_in(&quantity(Some(1.0), Some("V")), "A").is_err());
}

#[test]
fn nothing_overflows_between() {
    assert_eq!(converts(1e308, "W", "dBm"), 3110.0);
    assert_eq!(converts(3090.0, "dBm", "W"), 1e306);
    close(
        converts(2e306, "rad", "deg"),
        2e306 / std::f64::consts::PI * 180.0,
    );
    close(
        converts(5e-324, "uV", "dBV"),
        20.0 * (5e-324f64.log10() - 6.0),
    );
    // Past the doubles' range, the result is, once.
    assert_eq!(converts(f64::MAX, "W", "mW"), f64::INFINITY);
    assert_eq!(converts(1e-320, "nm", "m"), 0.0);
    assert_eq!(converts(1e300, "dBV", "V"), f64::INFINITY);
    assert_eq!(converts(-1e300, "dBV", "V"), 0.0);
    assert_eq!(converts(f64::INFINITY, "V", "dBV"), f64::INFINITY);
    // The sign is checked before anything scales.
    assert!(refused(-5e-324, "uV", "dBV").contains("a level is of a magnitude"));
}

#[test]
fn exponents_and_powers_of_ten_are_bounded() {
    check_unit("m^99").unwrap();
    check_unit("Qm^13").unwrap();
    for unit in [
        "(m^99)^2",
        "Qm^14",
        "((((Qm^99)^99)^99)^99)^99",
        "((((((((Qm^99)^99)^99)^99)^99)^99)^99)^99)^32",
        "((((((((qm^99)^99)^99)^99)^99)^99)^99)^99)^32",
        "(((((((Hz^(1/99))^(1/99))^(1/99))^(1/99))^(1/99))^(1/99))^(1/99))",
    ] {
        let reason = check_unit(unit).unwrap_err().to_string();
        assert!(reason.contains("past range"), "{unit}: {reason}");
    }
    // The largest powers of ten that units differ by convert at once.
    assert_eq!(converts(1.0, "Qm^13", "qm^13"), f64::INFINITY);
    assert_eq!(converts(1.0, "qm^13", "Qm^13"), 0.0);
}

#[test]
fn a_level_holds_its_reference_exactly() {
    for (value, unit, level) in [
        (1.0, "V", "dBV"),
        (0.6f64.sqrt(), "V", "dBu"),
        (1.0, "mW", "dBm"),
        (1e-3, "W", "dBm"),
        (1.0, "W", "dBW"),
        (1.0, "mW/Hz", "dBm/Hz"),
    ] {
        assert_eq!(converts(value, unit, level), 0.0, "{value} {unit}");
        assert_eq!(converts(0.0, level, unit), value, "0 {level}");
    }
    assert_eq!(converts(100.0, "V", "dBV"), 40.0);
    assert_eq!(converts(40.0, "dBV", "V"), 100.0);
    // A small level keeps its precision.
    assert_eq!(converts(-1e-15, "dBV", "V"), 0.9999999999999999);
    assert!(converts(1e-15, "dBV", "V") > 1.0);
}

#[test]
fn a_subnormal_value_scales_by_its_value() {
    // 4.94e-318, where the shortest decimal of 5e-324 would give 5e-318.
    let micro: f64 = 5e-324 * 1e6;
    assert!((micro - 4.940656e-318).abs() < 1e-323);
    assert_eq!(converts(5e-324, "V", "uV"), micro);
    assert_eq!(converts(micro, "uV", "V"), 5e-324);
    // The subnormal 1e-310 times 1000, rounded once, as a product by an
    // exact 1000 is.
    assert_eq!(converts(1e-310, "V", "mV"), 1e-310 * 1000.0);
    assert_eq!(converts(1e-310, "V", "uV"), 1e-310 * 1e6);
}

#[test]
fn a_factor_of_many_fractions_is_in_bounds() {
    // Its power of ten's denominator is the product of nine primes, which
    // times the bound is past what an i64 holds.
    let unit = "%^(1/97)*%^(1/89)*%^(1/83)*%^(1/79)*%^(1/73)*%^(1/71)*%^(1/67)*%^(1/61)*%^(1/59)";
    check_unit(unit).unwrap_or_else(|e| panic!("{e}"));
    let exponent: f64 = [97.0, 89.0, 83.0, 79.0, 73.0, 71.0, 67.0, 61.0, 59.0]
        .iter()
        .map(|p| 1.0 / p)
        .sum();
    close(converts(1.0, unit, "1"), 0.01f64.powf(exponent));
}

#[test]
fn a_normative_unit_past_the_grammars_bounds_is_refused() {
    check_unit("g^34").unwrap();
    let reason = normative("g^34").unwrap_err().to_string();
    assert!(
        reason.starts_with("\"g^34\" has no normative unit within the grammar's bounds: "),
        "{reason}"
    );
}

#[test]
fn a_ratio_level_alone_is_told_apart_from_normatives_other_errors() {
    // A level of a ratio that doesn't say which has no normative unit, as
    // a unit past the grammar's bounds hasn't either, which is a
    // dimension's all the same.
    assert!(unspecified_ratio_level("dB").unwrap());
    for unit in [
        "g^34", "dBm", "dBV", "dBm/Hz", "dB/K", "V/V", "W/W", "1", "degC",
    ] {
        assert!(!unspecified_ratio_level(unit).unwrap(), "{unit}");
    }
    assert!(normative("dB").is_err() && normative("g^34").is_err());
    assert!(unspecified_ratio_level("no unit").is_err());
}

#[test]
fn powers_are_expressions() {
    let r = |n, d| Rational::new(n, d).unwrap();
    assert_eq!(power("V", r(2, 1)).unwrap(), "V^2");
    assert_eq!(power("mV", r(2, 1)).unwrap(), "mV^2");
    assert_eq!(power("V", r(1, 2)).unwrap(), "V^(1/2)");
    assert_eq!(power("Hz^(1/2)", r(2, 1)).unwrap(), "Hz");
    assert_eq!(power("V^2", r(1, 2)).unwrap(), "V");
    assert_eq!(power("(V)", r(3, 1)).unwrap(), "V^3");
    assert_eq!(power("V/A", r(2, 1)).unwrap(), "(V/A)^2");
    assert_eq!(power("V/V", r(1, 2)).unwrap(), "(V/V)^(1/2)");
    assert_eq!(power("V", r(-2, 1)).unwrap(), "1/V^2");
    assert_eq!(power("V", Rational::ZERO).unwrap(), "1");
    assert_eq!(power("1", r(3, 1)).unwrap(), "1");
    assert_eq!(power("V", Rational::ONE).unwrap(), "V");
    close(convert(4.0, "mV^2", "V^2").unwrap(), 4e-6);
    assert!(power("V", r(333, 1000)).is_err());
    assert!(power("m", r(100, 1)).is_err());
    assert!(power("dBm", r(2, 1)).is_err());
    assert!(power("dB/K", r(2, 1)).is_err());
    assert!(power("degC", r(2, 1)).is_err());
    // Under an exponent degC is a difference, and stays one alone.
    assert_eq!(power("degC^2", r(1, 2)).unwrap(), "K");
    assert_eq!(power("degC^2", r(1, 4)).unwrap(), "K^(1/2)");
    assert_eq!(kind(&power("degC^2", r(1, 2)).unwrap()).unwrap(), "linear");
    assert_eq!(power("K^2", r(1, 2)).unwrap(), "K");
    assert_eq!(power("degC^2", r(-1, 2)).unwrap(), "1/K");
}

/// A figure draws a ratio's value on its type's axis in dB at the power
/// degree of what its unit is written as a ratio of, as the type's plot in
/// dB of a gain draws it, which no spec's arithmetic or comparison does
/// (`convert` refuses it): a type's figure has no other word for which a
/// gain is, where a spec's conversion names it.
#[test]
fn a_figure_draws_a_ratio_on_an_axis_in_db_at_its_written_power_degree() {
    assert_eq!(plotted(100.0, "V/V", "dB").unwrap(), 40.0);
    assert_eq!(plotted(100.0, "A/A", "dB").unwrap(), 40.0);
    assert_eq!(plotted(100.0, "W/W", "dB").unwrap(), 20.0);
    assert_eq!(plotted(100.0, "V^2/V^2", "dB").unwrap(), 20.0);
    assert_eq!(plotted(100.0, "(V/V)^2", "dB").unwrap(), 20.0);
    assert_eq!(plotted(10.0, "mV/V", "dB").unwrap(), -40.0);
    assert_eq!(plotted(40.0, "dB", "V/V").unwrap(), 100.0);
    assert_eq!(plotted(20.0, "dB", "W/W").unwrap(), 100.0);
    assert_eq!(plotted(0.0, "V/V", "dB").unwrap(), f64::NEG_INFINITY);
    // As convert converts, where it does.
    assert_eq!(plotted(1500.0, "mV", "V").unwrap(), 1.5);
    assert_eq!(plotted(1.0, "mW", "dBm").unwrap(), 0.0);
    // A number, a ratio of a unit of no power degree, nor a level of
    // another dimension, has none.
    assert!(plotted(10.0, "1", "dB").is_err());
    assert!(plotted(10.0, "%", "dB").is_err());
    assert!(plotted(10.0, "F/F", "dB").is_err());
    assert!(plotted(10.0, "(V/V)/(V/V)", "dB").is_err());
    assert!(plotted(10.0, "V", "dB").is_err());
    assert!(plotted(-1.0, "V/V", "dB").is_err());
    assert!(convert(100.0, "V/V", "dB").is_err());
    // A density of a ratio on an axis of dB over its denominator, as a
    // type's noise figure of a gain per hertz, and back, over kHz too; a
    // spec's `to()` converts none.
    assert_eq!(plotted(100.0, "(W/W)/Hz", "dB/Hz").unwrap(), 20.0);
    assert_eq!(plotted(20.0, "dB/Hz", "(W/W)/Hz").unwrap(), 100.0);
    assert_eq!(plotted(10.0, "(V/V)/Hz", "dB/Hz").unwrap(), 20.0);
    assert!((plotted(100.0, "(W/W)/Hz", "dB/kHz").unwrap() - 50.0).abs() < 1e-12);
    assert!(plotted(100.0, "(W/W)/Hz", "dB").is_err());
    assert!(plotted(100.0, "W/W", "dB/Hz").is_err());
    assert!(convert(100.0, "(W/W)/Hz", "dB/Hz").is_err());
}
