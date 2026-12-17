// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Round-trip and edge-case tests for `signoff_checks::symmetry_items`.

use signoff_checks::symmetry_items::{
    ParasiticError, ParasiticItem, ResistanceTerminal, SymmetryListingItem, canonical_group_name,
    canonical_symmetry_key, classify_symmetry_item, format_capacitance, format_resistance,
    format_resistance_terminal, is_group_ref, parse_parasitic, split_group_rule, without_paths,
};

#[test]
fn capacitance_format_and_parse_round_trip() {
    let one = format_capacitance(&["X1/mid"]);
    assert_eq!(one, "capacitance between X1/mid");
    assert_eq!(
        parse_parasitic(&one),
        Some(Ok(ParasiticItem::Capacitance {
            a: "X1/mid",
            b: None,
        }))
    );

    let two = format_capacitance(&["0", "outn"]);
    assert_eq!(two, "capacitance between 0 and outn");
    assert_eq!(
        parse_parasitic(&two),
        Some(Ok(ParasiticItem::Capacitance {
            a: "0",
            b: Some("outn"),
        }))
    );

    let pin_net = format_capacitance(&["M1.d", "vss"]);
    assert_eq!(pin_net, "capacitance between M1.d and vss");
    assert_eq!(
        parse_parasitic(&pin_net),
        Some(Ok(ParasiticItem::Capacitance {
            a: "M1.d",
            b: Some("vss"),
        }))
    );
}

#[test]
fn resistance_format_and_parse_round_trip() {
    let pin = format_resistance_terminal::<&str>(&[]);
    assert_eq!(pin, "the pin");
    let dev = format_resistance_terminal(&["X1/X3/M1a.d", "X1/X3/M1b.d"]);
    assert_eq!(dev, "X1/X3/M1a.d or X1/X3/M1b.d");

    let plain = format_resistance("X1/X3/n", &dev, &pin, None);
    assert_eq!(
        plain,
        "resistance on X1/X3/n between X1/X3/M1a.d or X1/X3/M1b.d and the pin"
    );
    let parsed = parse_parasitic(&plain)
        .expect("prefixed")
        .expect("valid resistance");
    assert_eq!(
        parsed,
        ParasiticItem::Resistance {
            net: "X1/X3/n",
            a: ResistanceTerminal::Devices(vec!["X1/X3/M1a.d", "X1/X3/M1b.d"]),
            b: ResistanceTerminal::Pin,
            paths: None,
        }
    );
    if let ParasiticItem::Resistance { a, b, .. } = parsed {
        assert_eq!(a.device_names(), vec!["X1/X3/M1a", "X1/X3/M1b"]);
        assert!(b.device_names().is_empty());
    }

    let with_paths = format_resistance("vss", "M1.s", &pin, Some(2));
    assert_eq!(
        with_paths,
        "resistance on vss between M1.s and the pin (2 paths)"
    );
    assert_eq!(
        without_paths(&with_paths),
        "resistance on vss between M1.s and the pin"
    );
    assert_eq!(
        parse_parasitic(&with_paths),
        Some(Ok(ParasiticItem::Resistance {
            net: "vss",
            a: ResistanceTerminal::Devices(vec!["M1.s"]),
            b: ResistanceTerminal::Pin,
            paths: Some("2"),
        }))
    );
}

#[test]
fn malformed_parasitics_produce_typed_errors() {
    assert_eq!(parse_parasitic("M1+M2"), None);
    assert_eq!(parse_parasitic("M1+M2: equal_coupling_per_unit"), None);
    assert_eq!(
        parse_parasitic("capacitance between M1+M2 and vss"),
        Some(Err(ParasiticError::NotNet("M1+M2".to_string())))
    );
    assert_eq!(
        parse_parasitic("resistance on vss"),
        Some(Err(ParasiticError::MissingNetAndTerminals))
    );
    assert_eq!(
        parse_parasitic("resistance on vss between M1.s"),
        Some(Err(ParasiticError::MissingTwoTerminals))
    );
    assert_eq!(
        parse_parasitic("resistance on vss between M1 and the pin"),
        Some(Err(ParasiticError::NotPin("M1".to_string())))
    );
    assert!(matches!(
        parse_parasitic("capacitance between XX1.XX3.mid and vss"),
        Some(Err(ParasiticError::InvalidReference(_)))
    ));
}

#[test]
fn symmetry_and_drops_classification_and_canonicalization() {
    assert_eq!(canonical_group_name("M10+M2"), "M2+M10");
    assert_eq!(canonical_group_name("/M2+M1"), "M1+M2");
    assert_eq!(canonical_group_name("X1/M2+M1"), "X1/M1+M2");
    assert!(is_group_ref("M1+M2"));
    assert!(is_group_ref("X1/M1+M2"));
    assert!(!is_group_ref("M1"));
    assert!(!is_group_ref("M1+M2: equal_coupling_per_unit"));

    assert_eq!(
        split_group_rule("M2+M1: equal_coupling_per_unit"),
        Some(("M1+M2".to_string(), "equal_coupling_per_unit"))
    );
    assert_eq!(split_group_rule("capacitance between M1.d and vss"), None);

    assert_eq!(
        classify_symmetry_item("M2+M1: equal_coupling_per_unit"),
        SymmetryListingItem::GroupRule {
            canonical_group: "M1+M2".to_string(),
            rule: "equal_coupling_per_unit",
        }
    );
    assert_eq!(
        classify_symmetry_item("M2+M1"),
        SymmetryListingItem::WholeGroup {
            canonical_group: "M1+M2".to_string(),
        }
    );
    assert_eq!(
        classify_symmetry_item("capacitance between M1.d and vss"),
        SymmetryListingItem::Parasitic("capacitance between M1.d and vss")
    );

    assert_eq!(
        canonical_symmetry_key("M2+M1: equal_coupling_per_unit", false),
        "M1+M2: equal_coupling_per_unit"
    );
    assert_eq!(canonical_symmetry_key("M2+M1", false), "M1+M2");
    assert_eq!(canonical_symmetry_key("M2+M1", true), "M1+M2");
    assert_eq!(
        canonical_symmetry_key("capacitance between M1.d and vss", false),
        "capacitance between M1.d and vss"
    );
}
