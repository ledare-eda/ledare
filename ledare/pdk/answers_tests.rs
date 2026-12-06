// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `answers_tool` (`answers.rs`), covering the cases from
//! `answers_test.py`:
//! - each PDK's built layout pools' answers and sign-off tool's configuration
//!   against the crate's own fills;
//! - `sky130A`'s sign-off tool configuration fills in their order and words;
//! - a block's decline and override of a column that the pool's planning reads;
//! - an empty `--taken-estimates` file writing the PDK's own pool answers'
//!   exact bytes;
//! - the CLI and filler refusals (mixing `--signoff-tool` with `--planned` or
//!   `--taken-estimates`, an `EstimatePart` with a signoff-only hazard field,
//!   a config holding `fills` of its own, overwriting PDK figures, duplicate
//!   fills, drawn hazards, and hazards absent from `SignoffToolConfig`).

use super::*;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use buffa::EnumValue;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use estimate_part_rust_proto::ledare::{Basis, Firmness, MismatchEstimate};
use estimated_figure_rust_proto::ledare::EstimatedFigure;
use exceptions_rust_proto::ledare::{TakenEstimate, TakenEstimates};
use pdk_rust_proto::ledare::Unchecked;
use signoff_rust_proto::ledare::contact_coverage::Answer as ContactCoverageAnswer;
use signoff_rust_proto::ledare::tap_contacts::Answer as TapContactsAnswer;
use signoff_rust_proto::ledare::{
    ConductorSquares, RedundantCutRules, RedundantCuts, WellBias, WellBiasRules,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn tempdir(label: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = base.join(format!("answers_test_{label}_{n}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn rlocated(env_var: &str) -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let key = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    rf.rlocation(&key)
        .unwrap_or_else(|| panic!("{key} (from {env_var}) is not in runfiles"))
}

fn rlocated_list(env_var: &str) -> Vec<PathBuf> {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let value = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    value
        .split_whitespace()
        .map(|key| {
            rf.rlocation(key)
                .unwrap_or_else(|| panic!("{key} (from {env_var}) is not in runfiles"))
        })
        .collect()
}

fn decode<M: Message + Default>(path: &Path) -> M {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    build_decode::decode(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn run_args(args: &[String]) -> Result<(), String> {
    let os_args: Vec<OsString> = args.iter().map(OsString::from).collect();
    run(&os_args)
}

#[test]
fn the_pools_answers_are_the_fill_of_their_planning() {
    for (prefix, planned_var) in [
        ("GF180MCUD", "GF180MCUD_PLANNED"),
        ("SKY130A", "SKY130A_PLANNED"),
    ] {
        let descriptor: Pdk = decode(&rlocated(&format!("{prefix}_DESCRIPTOR")));
        let planned =
            planned_estimates::parts(&descriptor.name, &rlocated_list(planned_var)).unwrap();
        let expected = planned_estimates::take_descriptor(
            &descriptor,
            &planned,
            &[],
            &BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap();
        let built_bytes = std::fs::read(rlocated(&format!("{prefix}_POOL_ANSWERS"))).unwrap();
        assert_eq!(
            built_bytes,
            expected.encode_to_vec(),
            "{prefix} pool answers"
        );
    }
}

#[test]
fn the_sign_off_tools_configuration_is_its_own_filled() {
    for (prefix, est_var) in [
        ("GF180MCUD", "GF180MCUD_SIGNOFF_ESTIMATES"),
        ("SKY130A", "SKY130A_SIGNOFF_ESTIMATES"),
    ] {
        let descriptor: Pdk = decode(&rlocated(&format!("{prefix}_DESCRIPTOR")));
        let own: SignoffToolConfig = decode(&rlocated(&format!("{prefix}_SIGNOFF_TOOL_OWN")));
        let estimated: Vec<PdkEstimate> = rlocated_list(est_var)
            .iter()
            .map(|p| parse_pdk_estimate(&descriptor.name, p).unwrap())
            .collect();
        let expected = fill_signoff_tool(&own, &estimated).unwrap();
        let built_bytes =
            std::fs::read(rlocated(&format!("{prefix}_SIGNOFF_TOOL_CONFIG"))).unwrap();
        assert_eq!(
            built_bytes,
            expected.encode_to_vec(),
            "{prefix} signoff tool config"
        );
    }
}

#[test]
fn the_fills_keep_their_order_and_words() {
    let found: SignoffToolConfig = decode(&rlocated("SKY130A_SIGNOFF_TOOL_CONFIG"));
    let names: Vec<&str> = found.fills.iter().map(|f| f.estimate.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "estimated_mos_capacitor_area",
            "estimated_speed_critical_fanout",
            "estimated_tap_contacts",
            "estimated_well_bias",
        ]
    );
    for fill in &found.fills {
        assert_eq!(fill.held, 0);
        assert!(!fill.firmness.is_empty());
        assert!(!fill.estimated.is_empty());
        assert!(!fill.basis.is_empty());
    }
}

#[test]
fn a_block_that_takes_the_planned_column() {
    let descriptor_path = rlocated("SKY130A_DESCRIPTOR");
    let planned_paths = rlocated_list("SKY130A_PLANNED");
    assert_eq!(planned_paths.len(), 1);
    let part_path = &planned_paths[0];
    let column = "estimated_electromigration_at_125c";

    // Decline case.
    let dir = tempdir("declined");
    let given = dir.join("planned_estimates.binpb");
    let out = dir.join("answers.binpb");
    let taken = TakenEstimates {
        declined: vec![column.to_string()],
        ..Default::default()
    };
    std::fs::write(&given, taken.encode_to_vec()).unwrap();
    run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--planned={}", part_path.display()),
        format!("--taken-estimates={}", given.display()),
        format!("--out={}", out.display()),
    ])
    .unwrap();
    let got: DescriptorAnswers = decode(&out);
    assert!(got.fills.is_empty());
    assert_eq!(got.planned.len(), 1);
    assert_eq!(got.planned[0].estimate, column);
    assert!(got.planned[0].declined);
    assert!(!got.planned[0].derating.is_set());
    assert_eq!(
        got.planned[0]
            .uncovered
            .iter()
            .map(|q| q.value)
            .collect::<Vec<_>>(),
        vec![Some(125.0)]
    );

    // Override case: 0.25 derates the 125 C column, while Ledare's 0.374 stays recorded.
    let dir = tempdir("override");
    let given = dir.join("planned_estimates.binpb");
    let out = dir.join("answers.binpb");
    let taken = TakenEstimates {
        overridden: vec![TakenEstimate {
            estimate: column.to_string(),
            value: 0.25,
            ..Default::default()
        }],
        ..Default::default()
    };
    std::fs::write(&given, taken.encode_to_vec()).unwrap();
    run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--planned={}", part_path.display()),
        format!("--taken-estimates={}", given.display()),
        format!("--out={}", out.display()),
    ])
    .unwrap();
    let got: DescriptorAnswers = decode(&out);
    assert_eq!(got.fills.len(), 1);
    assert_eq!(got.planned.len(), 1);
    assert_eq!(got.planned[0].estimate, column);
    assert!(!got.planned[0].declined);
    assert_eq!(
        got.planned[0].derating.as_option().and_then(|q| q.value),
        Some(0.374)
    );
    assert!(got.planned[0].uncovered.is_empty());
}

#[test]
fn a_block_that_takes_none_has_the_pdks_bytes() {
    let descriptor_path = rlocated("SKY130A_DESCRIPTOR");
    let planned_paths = rlocated_list("SKY130A_PLANNED");
    assert_eq!(planned_paths.len(), 1);
    let part_path = &planned_paths[0];

    let dir = tempdir("empty_taken");
    let given = dir.join("planned_estimates.binpb");
    let out = dir.join("answers.binpb");
    std::fs::write(&given, b"").unwrap();
    run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--planned={}", part_path.display()),
        format!("--taken-estimates={}", given.display()),
        format!("--out={}", out.display()),
    ])
    .unwrap();
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(rlocated("SKY130A_POOL_ANSWERS")).unwrap()
    );
}

#[test]
fn each_fill_reads_its_own_estimates_alone() {
    let descriptor_path = rlocated("SKY130A_DESCRIPTOR");
    let config_path = rlocated("SKY130A_SIGNOFF_TOOL_OWN");
    let dir = tempdir("mixed_flags");
    let err = run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--signoff-tool={}", config_path.display()),
        format!("--taken-estimates={}", dir.join("taken.binpb").display()),
        format!("--out={}", dir.join("answers.binpb").display()),
    ])
    .unwrap_err();
    assert!(err.contains("the pools' answers'"), "{err}");

    let planned_paths = rlocated_list("SKY130A_PLANNED");
    let err = run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--signoff-tool={}", config_path.display()),
        format!("--planned={}", planned_paths[0].display()),
        format!("--out={}", dir.join("answers.binpb").display()),
    ])
    .unwrap_err();
    assert!(err.contains("the pools' answers'"), "{err}");
}

#[test]
fn an_estimate_part_with_a_hazards_field_is_refused() {
    let descriptor_path = rlocated("SKY130A_DESCRIPTOR");
    let well_bias_path = rlocated("SKY130A_WELL_BIAS_READ");
    let dir = tempdir("wrong_part");
    let err = run_args(&[
        format!("--descriptor={}", descriptor_path.display()),
        format!("--planned={}", well_bias_path.display()),
        format!("--out={}", dir.join("answers.binpb").display()),
    ])
    .unwrap_err();
    assert!(
        err.contains(
            "sky130A's estimate estimated_well_bias has fields that a EstimatePart doesn't carry"
        ),
        "{err}"
    );
}

fn unchecked_reason(reason: &str) -> Box<Unchecked> {
    Box::new(Unchecked {
        reason: reason.to_string(),
        ..Default::default()
    })
}

fn sample_well_bias_estimate(name: &str) -> PdkEstimate {
    PdkEstimate {
        name: name.to_string(),
        phrase: "well bias".to_string(),
        missing: "missing".to_string(),
        basis: EnumValue::from(Basis::OTHER_PDK_RULE),
        firmness: EnumValue::from(Firmness::ROUGH),
        source: "another PDK".to_string(),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            well_bias: MessageField::some(WellBias {
                source: "manual".to_string(),
                guideline: true,
                answer: Some(signoff_rust_proto::ledare::well_bias::Answer::Limits(
                    Box::new(WellBiasRules {
                        n_well: "LU.9".to_string(),
                        substrate: "LU.10".to_string(),
                        ..Default::default()
                    }),
                )),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn signoff_tool_refusals() {
    // Refuses a config that already has fills.
    let with_fills = SignoffToolConfig {
        fills: vec![EstimatedFigure {
            hazard: "well_bias".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = fill_signoff_tool(&with_fills, &[]).unwrap_err();
    assert!(err.contains("holds fills of its own"), "{err}");

    // Refuses overwriting a PDK's own list.
    let own = SignoffToolConfig {
        well_bias: MessageField::some(WellBias {
            answer: Some(signoff_rust_proto::ledare::well_bias::Answer::Unchecked(
                unchecked_reason("none"),
            )),
            ..Default::default()
        }),
        redundant_cuts: MessageField::some(RedundantCuts {
            source: "manual".to_string(),
            answer: Some(signoff_rust_proto::ledare::redundant_cuts::Answer::Limits(
                Box::new(RedundantCutRules {
                    cuts: vec!["mcon".to_string()],
                    ..Default::default()
                }),
            )),
            ..Default::default()
        }),
        ..Default::default()
    };
    let list_est = PdkEstimate {
        name: "estimated_cuts".to_string(),
        phrase: "cuts".to_string(),
        missing: "none".to_string(),
        basis: EnumValue::from(Basis::OTHER_PDK_RULE),
        firmness: EnumValue::from(Firmness::ROUGH),
        source: "other".to_string(),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            redundant_cuts: MessageField::some(RedundantCuts {
                answer: Some(signoff_rust_proto::ledare::redundant_cuts::Answer::Limits(
                    Box::new(RedundantCutRules {
                        cuts: vec!["via1".to_string()],
                        ..Default::default()
                    }),
                )),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&own, &[list_est]).unwrap_err();
    assert!(
        err.contains("['via1'], a list that the PDK answers"),
        "{err}"
    );

    // Refuses two estimates filling the same hazard.
    let err = fill_signoff_tool(
        &own,
        &[
            sample_well_bias_estimate("estimated_a"),
            sample_well_bias_estimate("estimated_b"),
        ],
    )
    .unwrap_err();
    assert!(err.contains("which estimated_a fills already"), "{err}");

    // Refuses drawn hazard.
    let drawn = PdkEstimate {
        name: "estimated_tap".to_string(),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            tap_distance: MessageField::some(Default::default()),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&own, &[drawn]).unwrap_err();
    assert!(err.contains("by whose figures the rows draw"), "{err}");

    // Refuses hazard absent from SignoffToolConfig.
    let absent = PdkEstimate {
        name: "estimated_voltages".to_string(),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            voltages: MessageField::some(Default::default()),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&own, &[absent]).unwrap_err();
    assert!(
        err.contains("gives voltages, which these answers lack"),
        "{err}"
    );

    // Refuses non-signoff estimate and empty signoff estimate.
    let mismatch = PdkEstimate {
        name: "estimated_mm".to_string(),
        fills: Some(Fills::Mismatch(Box::new(MismatchEstimate {
            cell: "r".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&own, &[mismatch]).unwrap_err();
    assert!(err.contains("is no estimate of a check's figures"), "{err}");

    let empty = PdkEstimate {
        name: "estimated_empty".to_string(),
        fills: Some(Fills::Signoff(Box::default())),
        ..Default::default()
    };
    let err = fill_signoff_tool(&own, &[empty]).unwrap_err();
    assert!(err.contains("fills nothing"), "{err}");
}

#[test]
fn negative_zero_double_counts_as_present_in_estimate() {
    // When the PDK already answers `limits`, an estimate giving `-0.0` (which
    // has non-zero IEEE-754 bits and is present in proto3) is refused.
    let tap_own = SignoffToolConfig {
        tap_contacts: MessageField::some(TapContacts {
            answer: Some(TapContactsAnswer::Limits(Box::new(TapContactArea {
                at_least_fraction: 0.1,
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    let tap_neg_zero_est = PdkEstimate {
        name: "estimated_tap_neg_zero".to_string(),
        phrase: "a phrase".to_string(),
        missing: "missing".to_string(),
        source: "source".to_string(),
        basis: EnumValue::from(Basis::RULE_OF_THUMB),
        firmness: EnumValue::from(Firmness::ROUGH),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            tap_contacts: MessageField::some(TapContacts {
                answer: Some(TapContactsAnswer::Limits(Box::new(TapContactArea {
                    at_least_fraction: -0.0,
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&tap_own, std::slice::from_ref(&tap_neg_zero_est)).unwrap_err();
    assert_eq!(
        err,
        "estimated_tap_neg_zero gives tap_contacts: at_least_fraction -0.0, which the PDK \
         answers: its own figure always wins"
    );

    // When the PDK answers `unchecked`, filling preserves `-0.0` bits.
    let tap_unchecked_own = SignoffToolConfig {
        tap_contacts: MessageField::some(TapContacts {
            answer: Some(TapContactsAnswer::Unchecked(Box::new(Unchecked {
                reason: "left out".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    let filled = fill_signoff_tool(&tap_unchecked_own, &[tap_neg_zero_est]).unwrap();
    let Some(TapContactsAnswer::Limits(area)) = &filled.tap_contacts.answer else {
        panic!("expected limits");
    };
    assert_eq!(area.at_least_fraction.to_bits(), (-0.0_f64).to_bits());
    assert_eq!(filled.fills.len(), 1);

    let cov_own = SignoffToolConfig {
        contact_coverage: MessageField::some(ContactCoverage {
            answer: Some(ContactCoverageAnswer::Limits(Box::new(
                ContactCoverageRules {
                    conductors: vec![ConductorSquares {
                        layer: "poly".to_string(),
                        at_most_squares: 1.0,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }),
        ..Default::default()
    };
    let cov_neg_zero_est = PdkEstimate {
        name: "estimated_cov_neg_zero".to_string(),
        phrase: "a phrase".to_string(),
        missing: "missing".to_string(),
        source: "source".to_string(),
        basis: EnumValue::from(Basis::RULE_OF_THUMB),
        firmness: EnumValue::from(Firmness::ROUGH),
        fills: Some(Fills::Signoff(Box::new(HazardAnswers {
            contact_coverage: MessageField::some(ContactCoverage {
                answer: Some(ContactCoverageAnswer::Limits(Box::new(
                    ContactCoverageRules {
                        conductors: vec![ConductorSquares {
                            layer: "poly".to_string(),
                            at_most_squares: -0.0,
                            ..Default::default()
                        }],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let err = fill_signoff_tool(&cov_own, std::slice::from_ref(&cov_neg_zero_est)).unwrap_err();
    assert_eq!(
        err,
        "estimated_cov_neg_zero gives contact_coverage: poly: at_most_squares -0.0, which the \
         PDK answers: its own figure always wins"
    );

    let cov_unchecked_own = SignoffToolConfig {
        contact_coverage: MessageField::some(ContactCoverage {
            answer: Some(ContactCoverageAnswer::Unchecked(Box::new(Unchecked {
                reason: "left out".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    let filled = fill_signoff_tool(&cov_unchecked_own, &[cov_neg_zero_est]).unwrap();
    let Some(ContactCoverageAnswer::Limits(rules)) = &filled.contact_coverage.answer else {
        panic!("expected limits");
    };
    assert_eq!(
        rules.conductors[0].at_most_squares.to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(filled.fills.len(), 1);
}

#[test]
fn refuses_unknown_fields_on_inputs_and_names_estimate_from_filename() {
    let dir = tempdir("unknown_fields");
    // Non-canonical varint for unknown field 100 (wire type 0): tag 0xa0 0x06, value 0x81 0x00.
    let unknown_field_100: &[u8] = &[0xa0, 0x06, 0x81, 0x00];

    let est_path = dir.join("my_pdk_from_filename_read.binpb");
    let mut est_bytes = PdkEstimate {
        name: "embedded_name".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    est_bytes.extend_from_slice(unknown_field_100);
    std::fs::write(&est_path, &est_bytes).unwrap();
    let err = parse_pdk_estimate("my_pdk", &est_path).unwrap_err();
    assert_eq!(
        err,
        "my_pdk's estimate from_filename has fields that a PdkEstimate doesn't carry: read it as \
         a PdkEstimate, in a program that loads the sign-off file"
    );

    let desc_path = dir.join("desc.binpb");
    let mut desc_bytes = Pdk {
        name: "my_pdk".to_string(),
        ..Default::default()
    }
    .encode_to_vec();
    desc_bytes.extend_from_slice(unknown_field_100);
    std::fs::write(&desc_path, &desc_bytes).unwrap();
    let out_path = dir.join("out.binpb");
    let err = run(&[
        OsString::from(format!("--descriptor={}", desc_path.display())),
        OsString::from(format!("--out={}", out_path.display())),
    ])
    .unwrap_err();
    assert!(err.contains("failed to decode ledare.Pdk"), "{err}");

    let clean_desc_path = dir.join("clean_desc.binpb");
    std::fs::write(
        &clean_desc_path,
        Pdk {
            name: "my_pdk".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    )
    .unwrap();
    let cfg_path = dir.join("signoff_tool.binpb");
    let mut cfg_bytes = SignoffToolConfig::default().encode_to_vec();
    cfg_bytes.extend_from_slice(unknown_field_100);
    std::fs::write(&cfg_path, &cfg_bytes).unwrap();
    let err = run(&[
        OsString::from(format!("--descriptor={}", clean_desc_path.display())),
        OsString::from(format!("--signoff-tool={}", cfg_path.display())),
        OsString::from(format!("--out={}", out_path.display())),
    ])
    .unwrap_err();
    assert!(
        err.contains("failed to decode ledare.SignoffToolConfig"),
        "{err}"
    );
}
