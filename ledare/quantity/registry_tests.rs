// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// registry.txtpb's message, for a test to change.
fn message() -> proto::Registry {
    proto::Registry::decode_from_slice(BYTES).expect("registry.binpb decodes")
}

fn refused(message: &proto::Registry) -> String {
    match Registry::new(message) {
        Ok(_) => panic!("the registry is read"),
        Err(reason) => reason,
    }
}

fn unit(symbol: &str, prefixes: bool, kind: ProtoKind) -> proto::Unit {
    proto::Unit {
        symbol: symbol.to_string(),
        prefixes,
        kind: Some(kind),
        ..Default::default()
    }
}

fn scale(factor: f64, of: &str) -> ProtoKind {
    ProtoKind::Scale(Box::new(proto::Definition {
        factor,
        of: of.to_string(),
        ..Default::default()
    }))
}

fn normative(factor: f64, of: &str) -> ProtoKind {
    ProtoKind::Normative(Box::new(proto::Definition {
        factor,
        of: of.to_string(),
        ..Default::default()
    }))
}

#[test]
fn the_compiled_registry_is_read() {
    let registry = registry();
    let units: Vec<&str> = registry
        .dimensions
        .iter()
        .map(|d| d.unit.as_str())
        .collect();
    assert_eq!(units, ["m", "g", "s", "A", "degC", "rad", "LSB"]);
    assert_eq!(registry.ratio_level, "dB");
    assert_eq!(registry.dimensions[4].difference.as_deref(), Some("K"));
    assert_eq!(registry.dimensions[1].degree, Rational::ONE);
    assert_eq!(registry.dimensions[3].degree, Rational::HALF);
}

#[test]
fn its_factors_are_what_its_comments_say() {
    let deg = match registry().meaning("deg") {
        Meaning::Scale(linear) => linear.factor,
        _ => panic!("deg is a scale"),
    };
    assert_eq!(deg, Factor::of(std::f64::consts::PI / 180.0));
    let reference = |symbol: &str| match registry().meaning(symbol) {
        Meaning::Level(Some(linear)) => linear.factor,
        _ => panic!("{symbol} is a level against a reference"),
    };
    assert_eq!(
        reference("dBu").over(reference("dBV")),
        Some(Factor::of(0.6f64.sqrt()))
    );
}

#[test]
fn refuses_a_symbol_declared_twice() {
    let mut registry = message();
    registry.units.push(unit("V", true, scale(1.0, "W/A")));
    assert_eq!(refused(&registry), "symbol \"V\" is declared twice");
}

#[test]
fn refuses_a_symbol_that_a_prefix_and_another_symbol_spell() {
    let mut registry = message();
    registry.units.push(unit("mm", false, scale(0.001, "m")));
    assert_eq!(
        refused(&registry),
        "symbol \"mm\" is also \"m\" before \"m\""
    );
    // Pa would be peta before a symbol a.
    let mut registry = message();
    registry.units.push(unit("a", true, scale(1.0, "s")));
    registry.units.push(unit("Pa", false, scale(1.0, "s")));
    assert!(refused(&registry).contains("symbol \"Pa\" is also \"P\" before \"a\""));
}

#[test]
fn refuses_two_prefixes_and_symbols_that_spell_one_text() {
    // wom: w before om, and wo before m.
    let mut registry = message();
    for (symbol, exponent) in [("w", 1), ("wo", 2)] {
        registry.prefixes.push(proto::Prefix {
            symbol: symbol.to_string(),
            exponent,
            ..Default::default()
        });
    }
    registry.units.push(unit("om", true, scale(1.0, "m")));
    assert_eq!(
        refused(&registry),
        "\"wom\" is both \"w\" before \"om\" and \"wo\" before \"m\""
    );
}

#[test]
fn refuses_a_symbol_that_the_grammar_doesnt_read_whole() {
    let mut registry = message();
    registry.units.push(unit("m2", false, scale(1.0, "m^2")));
    assert!(refused(&registry).contains("a symbol is ASCII letters, or %"));
    let mut registry = message();
    registry.units.push(unit("any", false, scale(1.0, "1")));
    assert!(refused(&registry).contains("the dimension option's word"));
    // Nor one that a prefix spells: atto before ny.
    let mut registry = message();
    registry.units.push(unit("ny", true, scale(1.0, "s")));
    assert_eq!(
        refused(&registry),
        "\"a\" before \"ny\" spells the dimension option's word"
    );
}

#[test]
fn refuses_a_prefix_on_a_scale_or_a_level() {
    let mut registry = message();
    registry.units.push(unit("pct", true, scale(0.01, "1")));
    assert_eq!(refused(&registry), "unit \"pct\": a scale takes no prefix");
    let mut registry = message();
    let level = registry
        .units
        .iter_mut()
        .find(|u| u.symbol == "dBm")
        .unwrap();
    level.prefixes = true;
    assert_eq!(refused(&registry), "unit \"dBm\": a level takes no prefix");
}

#[test]
fn refuses_a_definition_of_a_symbol_defined_after_it() {
    let mut registry = message();
    let watt = registry.units.remove(0);
    registry.units.insert(2, watt);
    let reason = refused(&registry);
    assert!(reason.starts_with("unit \"J\": unit \"W*s\""), "{reason}");
}

#[test]
fn refuses_a_second_normative_unit_of_a_dimension() {
    let mut registry = message();
    let position = registry.units.iter().position(|u| u.symbol == "%").unwrap();
    registry
        .units
        .insert(position, unit("N", true, normative(1.0, "J/m")));
    registry
        .units
        .insert(position + 1, unit("Nm", true, normative(1.0, "N*m")));
    assert_eq!(
        refused(&registry),
        "unit \"Nm\": its dimension's normative unit is \"J\""
    );
}

#[test]
fn refuses_a_level_whose_reference_has_no_level() {
    let mut registry = message();
    registry.units.push(unit(
        "dBohm",
        false,
        ProtoKind::Level(Box::new(proto::Level {
            of: Some(Of::Reference("ohm".to_string())),
            ..Default::default()
        })),
    ));
    assert!(refused(&registry).contains("\"ohm\" has power degree 0"));
}

#[test]
fn refuses_a_second_level_of_a_ratio() {
    let mut registry = message();
    registry.units.push(unit(
        "dBr",
        false,
        ProtoKind::Level(Box::new(proto::Level {
            of: Some(Of::Ratio(Box::default())),
            ..Default::default()
        })),
    ));
    assert_eq!(
        refused(&registry),
        "unit \"dBr\": \"dB\" is the level of a ratio"
    );
}

#[test]
fn refuses_a_temperature_difference_of_a_unit_that_takes_prefixes() {
    let mut registry = message();
    registry.units.push(unit(
        "dif",
        false,
        ProtoKind::Temperature(Box::new(proto::Temperature {
            difference_of: "m".to_string(),
            ..Default::default()
        })),
    ));
    let reason = refused(&registry);
    assert!(
        reason.contains("an absolute temperature, takes no prefix"),
        "{reason}"
    );
}

#[test]
fn needs_hz_and_a_level_of_a_ratio() {
    let mut registry = message();
    registry.units.retain(|u| u.symbol != "dB");
    assert!(refused(&registry).starts_with("no level of a ratio"));
    let mut registry = message();
    registry.units.retain(|u| u.symbol != "Hz");
    assert!(refused(&registry).starts_with("no normative unit Hz"));
}

#[test]
fn refuses_a_composition_that_is_no_basis() {
    let mut registry = message();
    registry.composition[1] = "W".to_string();
    registry.composition[2] = "J".to_string();
    assert!(refused(&registry).contains("no basis"));
    let mut registry = message();
    registry.composition.pop();
    assert!(refused(&registry).contains("the composition has 6 units"));
    for compound in ["V/V", "W/A", "mV", "(V)"] {
        let mut registry = message();
        registry.composition[1] = compound.to_string();
        assert!(
            refused(&registry).contains("a symbol without a prefix"),
            "{compound}"
        );
    }
    let mut registry = message();
    registry.composition[0] = "dBm".to_string();
    assert!(refused(&registry).contains("no linear unit"));
}

#[test]
fn the_composition_writes_s_as_hz() {
    let registry = registry();
    let symbols: Vec<&str> = registry
        .composition
        .iter()
        .map(|c| c.symbol.as_str())
        .collect();
    assert_eq!(symbols, ["LSB", "V", "A", "s", "m", "K", "rad"]);
    let inverses: Vec<Option<&str>> = registry
        .composition
        .iter()
        .map(|c| c.inverse.as_deref())
        .collect();
    assert_eq!(inverses, [None, None, None, Some("Hz"), None, None, None]);
}
