// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Direct parity tests holding `dut_records` (Rust) to Python's
//! `extracted.py`, `block.py`, `dut.py`, `stress.py`, `mismatch_estimates.py`,
//! and `stress_estimates.py`, word for word, float bit for float bit, and
//! deterministic protobuf byte for byte.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;

use buffa::{Message, MessageField};
use dut_records::block::{
    chosen_mismatches, estimated_squares, layout_size, mismatch_choices, ohms, record_resting,
    record_stressed, stress_coefficients, stress_fingers, taken_mismatches, with_stress,
};
use dut_records::coupling::{coupling, coupling_field_bytes, wiring_coupling};
use dut_records::extracted::{self, EstimatedSquares, Extracted, OwnFill, of_extraction};
use dut_rust_proto::ledare::dut::BlockUnderTest;
use records_fixtures_rust_proto::ledare::dut::fixtures::{
    CouplingSuite, EstimatesSuite, ExtractedSuite, LayoutSizeSuite, RestingSuite, extracted_case,
};
use spec_report_rust_proto::ledare::SpecReport;

fn fixture_bytes(name: &str) -> Vec<u8> {
    let paths = std::env::var("RECORDS_FIXTURES").expect("RECORDS_FIXTURES env var");
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    for rlocation in paths.split_whitespace() {
        if rlocation.ends_with(&format!("/{name}")) || rlocation == name {
            let path: PathBuf = runfiles::rlocation!(runfiles, rlocation).expect("resolve runfile");
            return std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        }
    }
    panic!("fixture {name} not found in {paths}");
}

#[test]
fn extracted_matches_python_word_for_word_and_byte_for_byte() {
    let suite: ExtractedSuite =
        build_decode::decode(&fixture_bytes("extracted.binpb")).expect("decode ExtractedSuite");
    assert!(!suite.cases.is_empty());
    for case in &suite.cases {
        let schematic = case.schematic.as_option().expect("schematic");
        let extraction = case.extraction.as_option().expect("extraction");
        let lvs = case.lvs.as_option().expect("lvs");
        let result = of_extraction(schematic, extraction, lvs);
        match case.outcome.as_ref().expect("outcome") {
            extracted_case::Outcome::Ok(expected) => {
                let made = result.unwrap_or_else(|e| panic!("{}: unexpected error {e}", case.name));
                assert_eq!(
                    made.package.encode_to_vec(),
                    expected.package_bytes,
                    "{}: package bytes",
                    case.name
                );
                let expected_points: BTreeMap<String, (i64, i64)> = expected
                    .points
                    .iter()
                    .map(|(k, v)| (k.clone(), (v.x_nm, v.y_nm)))
                    .collect();
                assert_eq!(made.points, expected_points, "{}: points", case.name);
                let expected_sizes: BTreeMap<String, (i64, i64)> = expected
                    .sizes
                    .iter()
                    .map(|(k, v)| (k.clone(), (v.width_nm, v.length_nm)))
                    .collect();
                assert_eq!(made.sizes, expected_sizes, "{}: sizes", case.name);
                if expected.has_estimated_squares {
                    let got = made
                        .estimated_squares
                        .unwrap_or_else(|| panic!("{}: expected estimated_squares", case.name));
                    assert_eq!(got.estimated, expected.estimated_count, "{}", case.name);
                    assert_eq!(got.total, expected.estimated_total, "{}", case.name);
                    assert_eq!(
                        got.ohms.to_bits(),
                        expected.estimated_ohms.to_bits(),
                        "{}: estimated_squares ohms bits",
                        case.name
                    );
                } else {
                    assert_eq!(made.estimated_squares, None, "{}", case.name);
                }
                assert_eq!(
                    made.own_fill,
                    OwnFill {
                        squares: expected.own_fill_squares,
                        stated: expected.own_fill_stated,
                    },
                    "{}: own_fill",
                    case.name
                );
            }
            extracted_case::Outcome::Error(expected) => {
                let err = result.unwrap_err();
                assert_eq!(
                    err.to_string(),
                    expected.message,
                    "{}: error words",
                    case.name
                );
                match expected.kind.as_str() {
                    "UnverifiedError" => {
                        assert!(
                            matches!(err, extracted::Error::Unverified { .. }),
                            "{}: expected Unverified, got {err:?}",
                            case.name
                        );
                        assert_eq!(
                            err.not_simulated_message(&case.block_label, &case.pdk_name),
                            Some(expected.not_simulated.clone()),
                            "{}: not_simulated message",
                            case.name
                        );
                    }
                    "ExtractedError" => {
                        assert!(
                            matches!(err, extracted::Error::Extracted(_)),
                            "{}: expected Extracted, got {err:?}",
                            case.name
                        );
                        assert_eq!(
                            err.not_simulated_message(&case.block_label, &case.pdk_name),
                            None,
                            "{}",
                            case.name
                        );
                    }
                    "ValueError" => {
                        assert!(
                            matches!(err, extracted::Error::Cards(_)),
                            "{}: expected Cards, got {err:?}",
                            case.name
                        );
                    }
                    other => panic!("{}: unexpected Python error kind {other}", case.name),
                }
            }
        }
    }
}

#[test]
fn resting_stressed_and_fingers_match_python() {
    let suite: RestingSuite =
        build_decode::decode(&fixture_bytes("resting.binpb")).expect("decode RestingSuite");
    assert!(!suite.ohms_cases.is_empty());
    for case in &suite.ohms_cases {
        assert_eq!(ohms(case.value), case.words, "ohms({})", case.value);
    }
    assert!(!suite.estimated_squares_cases.is_empty());
    for case in &suite.estimated_squares_cases {
        assert_eq!(
            estimated_squares(EstimatedSquares {
                estimated: case.estimated,
                total: case.total,
                ohms: case.ohms,
            }),
            case.words
        );
    }
    assert!(!suite.fingers_cases.is_empty());
    for case in &suite.fingers_cases {
        let module = case.module.as_option().expect("module");
        let cells: HashSet<String> = case.cells.iter().cloned().collect();
        let got = stress_fingers(module, &cells);
        if case.error.is_empty() {
            assert_eq!(got.unwrap() as u64, case.count, "fingers {}", case.name);
        } else {
            assert_eq!(
                got.unwrap_err().to_string(),
                case.error,
                "fingers error {}",
                case.name
            );
        }
    }
    assert!(!suite.cases.is_empty());
    for case in &suite.cases {
        let pdk = case.pdk.as_option().expect("pdk");
        let dut = case.dut.as_option().expect("dut");
        let schematic = case
            .has_schematic
            .then(|| case.schematic.as_option().expect("schematic"));
        let declined: BTreeSet<String> = case.declined.iter().cloned().collect();
        let overrides: BTreeMap<String, f64> = case
            .overrides
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        let ext = case.has_extracted.then(|| Extracted {
            package: dut.clone(),
            points: BTreeMap::new(),
            sizes: BTreeMap::new(),
            estimated_squares: case.has_estimated_squares.then_some(EstimatedSquares {
                estimated: case.estimated_count,
                total: case.estimated_total,
                ohms: case.estimated_ohms,
            }),
            own_fill: OwnFill {
                squares: case.own_fill_squares,
                stated: case.own_fill_stated,
            },
        });

        let mut report = SpecReport {
            pdk: pdk.name.clone(),
            netlist: case.netlist,
            ..Default::default()
        };
        record_resting(
            dut,
            schematic,
            pdk,
            &mut report,
            &case.stressed,
            &declined,
            &overrides,
            ext.as_ref(),
        )
        .unwrap_or_else(|e| panic!("{}: record_resting error {e}", case.name));
        record_stressed(dut, pdk, &mut report, &case.stressed, &declined, &overrides)
            .unwrap_or_else(|e| panic!("{}: record_stressed error {e}", case.name));

        let expected_report = case.report.as_option().expect("expected report");
        assert_eq!(
            report.resting, expected_report.resting,
            "{}: resting words",
            case.name
        );
        assert_eq!(
            report.stressed, expected_report.stressed,
            "{}: stressed records",
            case.name
        );
        assert_eq!(
            report.encode_to_vec(),
            case.report_bytes,
            "{}: SpecReport bytes",
            case.name
        );

        let scale = with_stress(dut, pdk, &case.stressed, &declined, &overrides);
        if !case.with_stress_error.is_empty() {
            assert_eq!(
                scale.unwrap_err().to_string(),
                case.with_stress_error,
                "{}: with_stress error",
                case.name
            );
        } else if case.has_stress_scale {
            assert_eq!(
                scale.unwrap().expect("stress scale").to_bits(),
                case.stress_scale.to_bits(),
                "{}: with_stress bits",
                case.name
            );
        } else {
            assert_eq!(scale.unwrap(), None, "{}: no stress scale", case.name);
        }
    }
}

#[test]
fn coupling_and_wiring_coupling_match_python() {
    let suite: CouplingSuite =
        build_decode::decode(&fixture_bytes("coupling.binpb")).expect("decode CouplingSuite");
    assert!(!suite.cases.is_empty());
    for case in &suite.cases {
        let dut = case.dut.as_option().expect("dut");
        let schematic = case
            .has_schematic
            .then(|| case.schematic.as_option().expect("schematic"));
        let result = coupling(dut, schematic, &case.net, case.difference);
        if case.error.is_empty() {
            let got = result.unwrap_or_else(|e| panic!("{}: unexpected error {e}", case.name));
            assert_eq!(
                got.len(),
                case.values.len(),
                "{}: aggressor count",
                case.name
            );
            for (aggr, &expected_f) in &case.values {
                let actual_f = got
                    .get(aggr)
                    .unwrap_or_else(|| panic!("{}: missing aggressor {aggr}", case.name));
                assert_eq!(
                    actual_f.to_bits(),
                    expected_f.to_bits(),
                    "{}: {aggr} bits ({actual_f} vs {expected_f})",
                    case.name
                );
            }
        } else {
            assert_eq!(
                result.unwrap_err().to_string(),
                case.error,
                "{}: error words",
                case.name
            );
        }
    }

    assert!(!suite.wiring_cases.is_empty());
    for case in &suite.wiring_cases {
        let dut = case.dut.as_option().expect("dut");
        let schematic = case
            .has_schematic
            .then(|| case.schematic.as_option().expect("schematic"));
        let result = wiring_coupling(dut, schematic);
        if case.error.is_empty() {
            let got = result.unwrap_or_else(|e| panic!("{}: unexpected error {e}", case.name));
            assert_eq!(got, case.expected, "{}: wiring_coupling map", case.name);
            let wire_bytes = coupling_field_bytes(&got);
            assert_eq!(
                wire_bytes, case.block_bytes,
                "{}: BlockUnderTest.coupling field 15 bytes (upb order)",
                case.name
            );
            let decoded: BlockUnderTest =
                build_decode::decode(&wire_bytes).expect("decode coupling field bytes");
            assert_eq!(decoded.coupling, got, "{}: decoded round-trip", case.name);
            if case.name.starts_with("wiring_prefix_keys_") {
                let buffa_bytes = BlockUnderTest {
                    coupling: got,
                    ..Default::default()
                }
                .encode_to_vec();
                assert_ne!(
                    buffa_bytes, case.block_bytes,
                    "{}: prefix keys must distinguish upb order from buffa's BTreeMap order",
                    case.name
                );
            }
        } else {
            assert_eq!(
                result.unwrap_err().to_string(),
                case.error,
                "{}: error words",
                case.name
            );
        }
    }
}

#[test]
fn mismatches_taken_and_stress_coefficients_match_python() {
    let suite: EstimatesSuite =
        build_decode::decode(&fixture_bytes("estimates.binpb")).expect("decode EstimatesSuite");
    assert!(!suite.mismatches.is_empty());
    for case in &suite.mismatches {
        let declined: BTreeSet<String> = case.declined.iter().cloned().collect();
        let overrides: BTreeMap<String, f64> = case
            .overrides
            .iter()
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        let (got_declined, got_overrides) =
            mismatch_choices(&case.estimated, &declined, &overrides);
        let expected_declined: BTreeSet<String> = case.expected_declined.iter().cloned().collect();
        assert_eq!(got_declined, expected_declined, "{}: declined", case.name);
        assert_eq!(
            got_overrides, case.expected_overrides,
            "{}: overrides",
            case.name
        );

        let mismatches = chosen_mismatches(&case.estimated, &declined, &overrides)
            .unwrap_or_else(|e| panic!("{}: chosen_mismatches error {e}", case.name));
        assert_eq!(mismatches, case.expected, "{}: ChosenMismatch", case.name);

        let taken = taken_mismatches(&case.estimated, &declined, &overrides);
        assert_eq!(taken, case.expected_taken, "{}: TakenEstimate", case.name);

        let holder = BlockUnderTest {
            mismatches,
            taken,
            ..Default::default()
        };
        assert_eq!(
            holder.encode_to_vec(),
            case.block_bytes,
            "{}: BlockUnderTest bytes",
            case.name
        );
    }

    assert!(!suite.stress_coefficients.is_empty());
    for case in &suite.stress_coefficients {
        let pdk = case.pdk.as_option().expect("pdk");
        let result = stress_coefficients(pdk, &case.parts);
        if case.error.is_empty() {
            let cells = result.unwrap_or_else(|e| panic!("{}: unexpected error {e}", case.name));
            assert_eq!(cells, case.expected, "{}: StressCoefficients", case.name);
            let holder = BlockUnderTest {
                cells,
                ..Default::default()
            };
            assert_eq!(
                holder.encode_to_vec(),
                case.block_bytes,
                "{}: BlockUnderTest.cells bytes",
                case.name
            );
        } else {
            assert_eq!(
                result.unwrap_err().to_string(),
                case.error,
                "{}: error words",
                case.name
            );
        }
    }
}

#[test]
fn layout_size_matches_python_bit_for_bit_and_byte_for_byte() {
    let suite: LayoutSizeSuite =
        build_decode::decode(&fixture_bytes("layout_size.binpb")).expect("decode LayoutSizeSuite");
    assert!(!suite.cases.is_empty());
    for case in &suite.cases {
        let library = case.library.as_option().expect("library");
        let result = layout_size(library);
        if case.error.is_empty() {
            let size = result.unwrap_or_else(|e| panic!("{}: unexpected error {e}", case.name));
            let expected_w = case.width.as_option().expect("width");
            let expected_h = case.height.as_option().expect("height");
            let expected_a = case.area.as_option().expect("area");
            assert_eq!(
                size.width.unit, expected_w.unit,
                "{}: width unit",
                case.name
            );
            assert_eq!(
                size.width.value.unwrap().to_bits(),
                expected_w.value.unwrap().to_bits(),
                "{}: width bits",
                case.name
            );
            assert_eq!(
                size.height.unit, expected_h.unit,
                "{}: height unit",
                case.name
            );
            assert_eq!(
                size.height.value.unwrap().to_bits(),
                expected_h.value.unwrap().to_bits(),
                "{}: height bits",
                case.name
            );
            let area = size.area();
            assert_eq!(area.unit, expected_a.unit, "{}: area unit", case.name);
            assert_eq!(
                area.value.unwrap().to_bits(),
                expected_a.value.unwrap().to_bits(),
                "{}: area bits",
                case.name
            );
            let holder = BlockUnderTest {
                area: MessageField::some(area),
                width: MessageField::some(size.width),
                ..Default::default()
            };
            assert_eq!(
                holder.encode_to_vec(),
                case.block_bytes,
                "{}: BlockUnderTest bytes",
                case.name
            );
        } else {
            assert_eq!(
                result.unwrap_err().to_string(),
                case.error,
                "{}: error words",
                case.name
            );
        }
    }
}
