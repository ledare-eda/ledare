// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::registry::registry;

fn read(text: &str) -> Expr {
    parse(text, registry()).unwrap_or_else(|e| panic!("{e}"))
}

fn refused(text: &str) -> String {
    match parse(text, registry()) {
        Ok(expr) => panic!("{text:?} reads as {expr:?}"),
        Err(e) => e.to_string(),
    }
}

fn atom(text: &str) -> (Option<String>, String) {
    match read(text) {
        Expr::Atom(atom) => (atom.prefix.map(|p| p.symbol), atom.symbol),
        other => panic!("{text:?} reads as {other:?}"),
    }
}

#[test]
fn prints_as_written() {
    for text in [
        "V",
        "1",
        "1/K",
        "V/Hz^(1/2)",
        "V^2/Hz",
        "kg*m^2/s^3",
        "(V/V)/(%/mm)",
        "V/(%/mm)",
        "LSB*m/V",
        "(V/A)/s",
        "V/(A*s)",
        "(m^2)^3",
        "dBV/Hz^(1/2)",
        "%*um",
    ] {
        assert_eq!(read(text).to_string(), text);
    }
}

#[test]
fn a_symbol_is_read_whole_where_the_registry_has_it() {
    assert_eq!(atom("m"), (None, "m".to_string()));
    assert_eq!(atom("ppm"), (None, "ppm".to_string()));
    assert_eq!(atom("dBm"), (None, "dBm".to_string()));
    assert_eq!(atom("degC"), (None, "degC".to_string()));
    assert_eq!(atom("deg"), (None, "deg".to_string()));
    assert_eq!(atom("Hz"), (None, "Hz".to_string()));
}

#[test]
fn and_else_as_one_prefix_and_a_symbol_that_takes_it() {
    assert_eq!(atom("mm"), (Some("m".to_string()), "m".to_string()));
    assert_eq!(atom("ms"), (Some("m".to_string()), "s".to_string()));
    assert_eq!(atom("kg"), (Some("k".to_string()), "g".to_string()));
    assert_eq!(atom("uA"), (Some("u".to_string()), "A".to_string()));
    assert_eq!(atom("dam"), (Some("da".to_string()), "m".to_string()));
    assert_eq!(atom("mK"), (Some("m".to_string()), "K".to_string()));
    assert_eq!(atom("Mohm"), (Some("M".to_string()), "ohm".to_string()));
    assert_eq!(atom("qm"), (Some("q".to_string()), "m".to_string()));
    assert_eq!(atom("QHz"), (Some("Q".to_string()), "Hz".to_string()));
}

#[test]
fn refuses_a_prefix_on_a_unit_that_takes_none() {
    for (text, symbol) in [
        ("kLSB", "LSB"),
        ("mdB", "dB"),
        ("mdBm", "dBm"),
        ("mdegC", "degC"),
        ("kppm", "ppm"),
        ("mdeg", "deg"),
    ] {
        assert!(
            refused(text).contains(&format!("{symbol:?} takes no prefix")),
            "{text}: {}",
            refused(text)
        );
    }
    // Two prefixes, or a prefix alone, are no symbol.
    assert!(refused("mmm").contains("no unit"));
    assert!(refused("k").contains("no unit"));
    assert!(refused("Ohm").contains("no unit"));
}

#[test]
fn a_solidus_is_followed_by_one_factor() {
    for text in ["V/A/s", "V/A*s", "(V/A/s)"] {
        assert!(
            refused(text).contains("one factor"),
            "{text}: {}",
            refused(text)
        );
    }
}

#[test]
fn an_exponent_is_positive_and_written_once() {
    assert!(refused("s^-1").contains("write 1/s"));
    assert!(refused("Hz^(-1/2)").contains("write 1/s"));
    assert!(refused("m^1").contains("2 or more"));
    assert!(refused("m^0").contains("2 or more"));
    assert!(refused("Hz^(2/4)").contains("lowest terms"));
    assert!(refused("Hz^(4/2)").contains("lowest terms"));
    assert!(refused("Hz^(1/1)").contains("lowest terms"));
    assert!(refused("Hz^(1)").contains("a fraction"));
    assert!(refused("m^02").contains("leading zeros"));
    assert!(refused("m^100").contains("from 1 to 99"));
    assert!(refused("m^2^3").contains("one exponent"));
    assert!(refused("1^2").contains("1 takes no exponent"));
    assert!(refused("(1)^2").contains("1 takes no exponent"));
}

#[test]
fn refuses_what_is_no_unit() {
    assert!(refused("").contains("no unit"));
    assert!(refused("V A").contains("without spaces"));
    assert!(refused("µm").contains("ASCII"));
    assert!(refused("2").contains("a number is no unit"));
    assert!(refused("10").contains("a number is no unit"));
    assert!(refused("1V").contains("written with \"*\""));
    assert!(refused("%m").contains("written with \"*\""));
    assert!(refused("V(A)").contains("written with \"*\""));
    assert!(refused("(V").contains("without its \")\""));
    assert!(refused("V)").contains("without its \"(\""));
    assert!(refused("()").contains("a symbol, 1 or"));
    assert!(refused("V*").contains("the unit ends"));
    assert!(refused("volt").contains("\"volt\" is no unit"));
}

#[test]
fn errors_name_the_unit_and_the_column() {
    assert_eq!(
        refused("V/A/s"),
        "unit \"V/A/s\": at column 4, after \"/\" comes one factor, as SI writes units: put a \
         product or a quotient after it in parentheses"
    );
}

#[test]
fn a_unit_is_bounded_in_length_and_depth() {
    read("((((((((V))))))))");
    assert!(refused("(((((((((V)))))))))").contains("at most 8 groups in parentheses"));
    let deep = format!("{}V{}", "(".repeat(5000), ")".repeat(5000));
    assert!(refused(&deep).contains("at most 100 characters"));
    let long = vec!["m"; 51].join("*");
    assert!(refused(&long).contains("at most 100 characters"));
}
