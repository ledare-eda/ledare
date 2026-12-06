// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `planned_estimates`: filling a descriptor's answers
//! (`take_descriptor`) and electromigration limits (`take_electromigration`),
//! declines, overrides, empty taken-estimates files, and refusals.

use super::*;

use buffa::Message;
use pdk_rust_proto::ledare::voltage_figures::Kind;
use pdk_rust_proto::ledare::{ElectromigrationRules, MosfetVoltages, TerminalVoltages, Unchecked};

fn qty(value: f64, unit: &str) -> MessageField<Quantity, Inline<Quantity>> {
    MessageField::some(Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    })
}

fn limit(layer: &str, unidirectional: f64, unit: &str) -> CurrentLimit {
    CurrentLimit {
        layer: layer.to_string(),
        unidirectional: qty(unidirectional, unit),
        ..Default::default()
    }
}

fn column(celsius: f64, limits: Vec<CurrentLimit>) -> CurrentLimits {
    CurrentLimits {
        temperature: qty(celsius, "degC"),
        limits,
        ..Default::default()
    }
}

fn em_limits(columns: Vec<CurrentLimits>, unlimited: &[&str]) -> Electromigration {
    Electromigration {
        answer: Some(EmAnswer::Limits(Box::new(ElectromigrationRules {
            columns,
            unlimited: unlimited.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sample_descriptor() -> Pdk {
    let mut em = em_limits(
        vec![column(
            90.0,
            vec![limit("m1", 1.0, "mA/um"), limit("via", 0.2, "mA")],
        )],
        &["licon"],
    );
    em.source = "a tech LEF".to_string();
    let voltages = Voltages {
        source: "manual".to_string(),
        answer: Some(VoltagesAnswer::Limits(Box::new(VoltageFigures {
            kind: EnumValue::from(Kind::MODEL_VALIDITY),
            mosfets: vec![MosfetVoltages {
                device_class: "core".to_string(),
                nmos: MessageField::some(TerminalVoltages {
                    gate_source: MessageField::some(VoltageFigure {
                        figure: Some(VoltageFigureKind::AtMost(Box::new(Quantity {
                            value: Some(1.95),
                            unit: Some("V".to_string()),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }),
                    gate_body: MessageField::some(VoltageFigure {
                        figure: Some(VoltageFigureKind::Unchecked(Box::new(Unchecked {
                            reason: "no V_GB".to_string(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    Pdk {
        name: "sample".to_string(),
        signoff: MessageField::some(DescriptorSignoff {
            voltages: MessageField::some(voltages),
            electromigration: MessageField::some(em),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn em_estimate(name: &str, electromigration: Electromigration) -> EstimatePart {
    EstimatePart {
        name: name.to_string(),
        phrase: "a phrase".to_string(),
        missing: "what is missing".to_string(),
        basis: EnumValue::from(Basis::OTHER_PDK_FORMULA),
        firmness: EnumValue::from(Firmness::ROUGH),
        source: "a source".to_string(),
        fills: Some(Fills::Signoff(Box::new(DescriptorSignoff {
            electromigration: MessageField::some(electromigration),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn at_125c() -> EstimatePart {
    em_estimate(
        "estimated_electromigration_at_125c",
        em_limits(
            vec![column(
                125.0,
                vec![limit("m1", 0.374, "mA/um"), limit("via", 0.0748, "mA")],
            )],
            &[],
        ),
    )
}

#[test]
fn empty_taken_file_matches_no_taken_file() {
    let descriptor = sample_descriptor();
    let planned = [at_125c()];
    let (d0, o0) = taken_of(None, None).unwrap();
    let (d1, o1) = taken_of(Some(Path::new("empty.binpb")), Some(&[])).unwrap();
    assert_eq!(d0, d1);
    assert_eq!(o0, o1);
    let a = take_descriptor(&descriptor, &planned, &[], &d0, &o0).unwrap();
    let b = take_descriptor(&descriptor, &planned, &[], &d1, &o1).unwrap();
    assert_eq!(a.encode_to_vec(), b.encode_to_vec());
}

#[test]
fn descriptor_fills_voltages_and_electromigration_in_order() {
    let descriptor = sample_descriptor();
    let gate_body = EstimatePart {
        name: "estimated_gate_body".to_string(),
        phrase: "gate-to-body voltage".to_string(),
        missing: "no V_GB".to_string(),
        basis: EnumValue::from(Basis::OTHER_PDK_RULE),
        firmness: EnumValue::from(Firmness::ROUGH),
        source: "another PDK".to_string(),
        fills: Some(Fills::Signoff(Box::new(DescriptorSignoff {
            voltages: MessageField::some(Voltages {
                answer: Some(VoltagesAnswer::Limits(Box::new(VoltageFigures {
                    mosfets: vec![MosfetVoltages {
                        device_class: "core".to_string(),
                        nmos: MessageField::some(TerminalVoltages {
                            gate_body: MessageField::some(VoltageFigure {
                                figure: Some(VoltageFigureKind::AtMost(Box::new(Quantity {
                                    value: Some(1.95),
                                    unit: Some("V".to_string()),
                                    ..Default::default()
                                }))),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let found = take_descriptor(
        &descriptor,
        &[at_125c()],
        &[gate_body],
        &BTreeSet::new(),
        &BTreeMap::new(),
    )
    .unwrap();
    // Voltages fills during the estimate loop; electromigration fills after.
    assert_eq!(
        found
            .fills
            .iter()
            .map(|f| (f.hazard.as_str(), f.figure.as_str(), f.field.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("voltages", "core: nmos", "gate_body"),
            ("electromigration", "125 °C", ""),
        ]
    );
}

#[test]
fn descriptor_decline_and_override_of_planned_column() {
    let descriptor = sample_descriptor();
    let declined: BTreeSet<String> = ["estimated_electromigration_at_125c".to_string()].into();
    let without =
        take_descriptor(&descriptor, &[at_125c()], &[], &declined, &BTreeMap::new()).unwrap();
    assert!(without.fills.is_empty());
    assert_eq!(without.planned.len(), 1);
    assert!(without.planned[0].declined);
    assert_eq!(
        without.planned[0]
            .uncovered
            .iter()
            .map(|q| q.value)
            .collect::<Vec<_>>(),
        vec![Some(125.0)]
    );

    let overrides: BTreeMap<String, f64> =
        [("estimated_electromigration_at_125c".to_string(), 0.25)].into();
    let overridden =
        take_descriptor(&descriptor, &[at_125c()], &[], &BTreeSet::new(), &overrides).unwrap();
    assert_eq!(overridden.planned.len(), 1);
    assert!(!overridden.planned[0].declined);
    // Ledare's derating is kept in `planned`, even when overridden.
    assert_eq!(
        overridden.planned[0]
            .derating
            .as_option()
            .and_then(|q| q.value),
        Some(0.374)
    );
    let cols = columns_of(&overridden.answers.electromigration);
    assert_eq!(cols.len(), 2);
    assert_eq!(
        cols[1].limits[0]
            .unidirectional
            .as_option()
            .and_then(|q| q.value),
        Some(0.25)
    );
}

#[test]
fn refuses_drawn_hazards() {
    let descriptor = sample_descriptor();
    let drawn = EstimatePart {
        name: "estimated_tap".to_string(),
        fills: Some(Fills::Signoff(Box::new(DescriptorSignoff {
            tap_distance: MessageField::some(Default::default()),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = take_descriptor(
        &descriptor,
        &[],
        &[drawn],
        &BTreeSet::new(),
        &BTreeMap::new(),
    )
    .unwrap_err();
    assert!(err.contains("by whose figures the rows draw"), "{err}");
}

#[test]
fn parts_names_unknown_field_refusal_from_filename_and_strict_decoders_refuse_unknown_fields() {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("planned_estimates_unknown_fields");
    std::fs::create_dir_all(&base).unwrap();
    // Non-canonical varint for unknown field 100 (wire type 0): tag 0xa0 0x06, value 0x81 0x00.
    let unknown_field_100: &[u8] = &[0xa0, 0x06, 0x81, 0x00];

    let part_path = base.join("my_pdk_from_filename_read.binpb");
    let mut part_bytes = EstimatePart {
        name: "embedded_name".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    part_bytes.extend_from_slice(unknown_field_100);
    std::fs::write(&part_path, &part_bytes).unwrap();
    let err = parts("my_pdk", &[part_path]).unwrap_err();
    assert_eq!(
        err,
        "my_pdk's estimate from_filename has fields that a EstimatePart doesn't carry: read it as \
         a PdkEstimate, in a program that loads the sign-off file"
    );

    let mut taken_bytes = TakenEstimates::default().encode_to_vec();
    taken_bytes.extend_from_slice(unknown_field_100);
    let err = taken_of(Some(Path::new("taken.binpb")), Some(&taken_bytes)).unwrap_err();
    assert!(
        err.contains("failed to decode ledare.TakenEstimates"),
        "{err}"
    );

    let mut em_bytes = Electromigration::default().encode_to_vec();
    em_bytes.extend_from_slice(unknown_field_100);
    let err =
        decode_strict::<Electromigration>(Path::new("em.binpb"), &em_bytes, "Electromigration")
            .unwrap_err();
    assert!(
        err.contains("failed to decode ledare.Electromigration"),
        "{err}"
    );
}
