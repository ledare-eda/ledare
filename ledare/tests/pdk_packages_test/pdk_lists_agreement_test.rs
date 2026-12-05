// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Transitional agreement test (step 2.3; deleted in step 2.18 when the
//! catalogue goes) holding both real PDKs' `ledare.PdkList` files against
//! today's `CHECKS` (`ledare/listing.bzl`) and filled catalogue
//! (`<pdk>_table_answers.binpb`): every key, order, title, flag, basis,
//! item_basis, tool shape/pools, omission, unimplemented reason, spec-held
//! guideline, and pool declaration must agree.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use buffa::Message;
use catalogue::{hazards, read as read_catalogue, source_of};
use holds_rust_proto::ledare::Holds;
use list_rust_proto::ledare::{
    CheckBasis, CheckOmission, CheckToolShape, PdkList, PoolKind, SpecHeldPurpose,
    SpecHeldPurposeKind, SpecHeldPurposeSource, check_entry::Kind as CheckKind,
};
use rules_rust_proto::drc::{GuidelinePurpose, PurposeAttribution, PurposeSource};
use runfiles::{Runfiles, rlocation};
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_rust_proto::ledare::{Omission, Signoff};
use signoff_table::signoff::unchecked_reason;
use signoff_table::words::title as table_title;

/// Ledare's four invariant keys in `CHECKS`, which no PDK list may declare.
const INVARIANTS: [&str; 4] = ["drops", "matching", "postlayout", "symmetry"];

/// Checks answered by `ledare/toolbox/signoff/program`.
const SIGNOFF_CHECKS: [&str; 14] = [
    "tap_distance",
    "well_bias",
    "tap_contacts",
    "contact_coverage",
    "redundant_cuts",
    "matched_cuts",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
    "butted_taps",
    "source_tap_distance",
    "guard_rings",
    "u_shaped_diffusion",
    "routing_over_resistors",
];

/// Checks answered in circuit-only mode (`measure_circuit` + `_CIRCUIT_POOL_CHECKS`).
const CIRCUIT_MODE_CHECKS: [&str; 9] = [
    "well_bias",
    "device_sizes",
    "mos_capacitor_area",
    "speed_critical_fanout",
    "voltages",
    "resistor_currents",
    "preferred_resistor_currents",
    "hot_carriers",
    "diode_bias",
];

/// Pool checks (`_POOL_CHECKS` in `ledare.bzl`).
const POOL_CHECKS: [&str; 9] = [
    "diode_bias",
    "electromigration",
    "high_voltage_wells",
    "hot_carriers",
    "narrow_poly",
    "poly_currents",
    "preferred_resistor_currents",
    "resistor_currents",
    "voltages",
];

#[derive(Debug)]
struct CheckSpec {
    figure: bool,
    layout: bool,
    opt_out: bool,
    opt_out_follows: String,
    deck: bool,
    spec: bool,
    unfinished: bool,
}

#[derive(Debug)]
struct Metadata {
    checks: BTreeMap<String, CheckSpec>,
    planned_estimates: BTreeSet<String>,
    pdk_estimates: BTreeMap<String, Vec<String>>,
    pdk_guideline_matching_rules: BTreeMap<String, Vec<String>>,
}

fn read_runfile_bytes(env_var: &str) -> Vec<u8> {
    let rlocation_path =
        std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    let rf = Runfiles::create().expect("create runfiles");
    let path = rlocation!(rf, &rlocation_path).expect("resolve runfile path");
    fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn load_metadata() -> Metadata {
    let bytes = read_runfile_bytes("CHECKS_METADATA");
    let text = String::from_utf8(bytes).expect("checks metadata is UTF-8");
    let mut checks = BTreeMap::new();
    let mut planned_estimates = BTreeSet::new();
    let mut pdk_estimates = BTreeMap::new();
    let mut pdk_guideline_matching_rules = BTreeMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        match parts.as_slice() {
            [
                "check",
                key,
                figure,
                layout,
                opt_out,
                follows,
                deck,
                spec,
                unfinished,
            ] => {
                checks.insert(
                    (*key).to_string(),
                    CheckSpec {
                        figure: *figure == "1",
                        layout: *layout == "1",
                        opt_out: *opt_out == "1",
                        opt_out_follows: (*follows).to_string(),
                        deck: *deck == "1",
                        spec: *spec == "1",
                        unfinished: *unfinished == "1",
                    },
                );
            }
            ["planned_estimate", name] => {
                planned_estimates.insert((*name).to_string());
            }
            ["pdk_estimates", pdk, list] => {
                let items: Vec<String> = if list.is_empty() {
                    Vec::new()
                } else {
                    list.split(',').map(str::to_string).collect()
                };
                pdk_estimates.insert((*pdk).to_string(), items);
            }
            ["pdk_guideline_matching_rules", pdk, list] => {
                let items: Vec<String> = if list.is_empty() {
                    Vec::new()
                } else {
                    list.split(',').map(str::to_string).collect()
                };
                pdk_guideline_matching_rules.insert((*pdk).to_string(), items);
            }
            other => panic!("unexpected metadata line: {other:?}"),
        }
    }
    Metadata {
        checks,
        planned_estimates,
        pdk_estimates,
        pdk_guideline_matching_rules,
    }
}

fn convert_omissions(omissions: &[Omission]) -> Vec<(String, String, bool)> {
    omissions
        .iter()
        .map(|o| (o.what.clone(), o.reason.clone(), o.guideline))
        .collect()
}

fn list_omissions(omissions: &[CheckOmission]) -> Vec<(String, String, bool)> {
    omissions
        .iter()
        .map(|o| (o.what.clone(), o.reason.clone(), o.guideline))
        .collect()
}

fn map_purpose_kind(purpose: GuidelinePurpose) -> SpecHeldPurposeKind {
    match purpose {
        GuidelinePurpose::purpose_unspecified => SpecHeldPurposeKind::SPEC_HELD_PURPOSE_UNSPECIFIED,
        GuidelinePurpose::manufacturing_yield => {
            SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MANUFACTURING_YIELD
        }
        GuidelinePurpose::matching_variation => {
            SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MATCHING_VARIATION
        }
        GuidelinePurpose::electrical_performance => {
            SpecHeldPurposeKind::SPEC_HELD_PURPOSE_ELECTRICAL_PERFORMANCE
        }
        GuidelinePurpose::reliability => SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RELIABILITY,
        GuidelinePurpose::rf_noise => SpecHeldPurposeKind::SPEC_HELD_PURPOSE_RF_NOISE,
        GuidelinePurpose::other_purpose => SpecHeldPurposeKind::SPEC_HELD_PURPOSE_OTHER,
    }
}

fn map_purpose_source(source: PurposeSource) -> SpecHeldPurposeSource {
    match source {
        PurposeSource::purpose_source_unspecified => {
            SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_UNSPECIFIED
        }
        PurposeSource::stated => SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_STATED,
        PurposeSource::package_reading => {
            SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING
        }
    }
}

fn normalize_catalogue_purposes(
    purposes: &[PurposeAttribution],
) -> Vec<(SpecHeldPurposeKind, SpecHeldPurposeSource, String, String)> {
    let mut out: Vec<_> = purposes
        .iter()
        .map(|p| {
            (
                map_purpose_kind(p.purpose.as_known().expect("known GuidelinePurpose")),
                map_purpose_source(p.source.as_known().expect("known PurposeSource")),
                p.reason.clone(),
                p.manual_words.clone(),
            )
        })
        .collect();
    out.sort_by(|a, b| format!("{:?}", a.0).cmp(&format!("{:?}", b.0)));
    out
}

fn normalize_list_purposes(
    purposes: &[SpecHeldPurpose],
) -> Vec<(SpecHeldPurposeKind, SpecHeldPurposeSource, String, String)> {
    let mut out: Vec<_> = purposes
        .iter()
        .map(|p| {
            (
                p.purpose.as_known().expect("known SpecHeldPurposeKind"),
                p.source.as_known().expect("known SpecHeldPurposeSource"),
                p.reason.clone(),
                p.manual_words.clone(),
            )
        })
        .collect();
    out.sort_by(|a, b| format!("{:?}", a.0).cmp(&format!("{:?}", b.0)));
    out
}

fn spec_held_key(title: &str) -> String {
    title.to_ascii_lowercase().replace(' ', "_")
}

fn verify_pdk(pdk: &str, list_env: &str, table_answers_env: &str, meta: &Metadata) {
    let list = PdkList::decode_from_slice(&read_runfile_bytes(list_env)).expect("decode PdkList");
    let answers_msg = SignoffAnswers::decode_from_slice(&read_runfile_bytes(table_answers_env))
        .expect("decode SignoffAnswers");
    let catalogue: &Signoff = answers_msg.answers.as_option().expect("answers present");
    let catalogue_bytes = catalogue.encode_to_vec();
    let dyn_cat = read_catalogue(&catalogue_bytes).expect("decode dynamic catalogue");

    assert_eq!(list.name, pdk);
    let actual_estimates: Vec<String> = list.estimates.iter().map(|e| e.name.clone()).collect();
    assert_eq!(actual_estimates, meta.pdk_estimates[pdk]);

    // 1. Check exact entry ordering: DRC, then Signoff hazards in field order,
    // then spec-held guidelines in declaration order.
    let catalogue_hazards = hazards(&dyn_cat);
    let mut expected_keys: Vec<String> = Vec::new();
    expected_keys.push("drc".to_string());
    for (hazard, _) in &catalogue_hazards {
        expected_keys.push((*hazard).to_string());
    }
    for sh in &catalogue.spec_held_guidelines {
        expected_keys.push(spec_held_key(&sh.title));
    }
    let actual_keys: Vec<String> = list.checks.iter().map(|c| c.key.clone()).collect();
    assert_eq!(actual_keys, expected_keys, "{pdk}: entry order mismatch");

    // Every non-invariant key of CHECKS must appear in the list.
    let actual_key_set: BTreeSet<&str> = list.checks.iter().map(|c| c.key.as_str()).collect();
    for key in meta.checks.keys() {
        if INVARIANTS.contains(&key.as_str()) {
            assert!(
                !actual_key_set.contains(key.as_str()),
                "{pdk}: invariant {key} must not appear in PDK list"
            );
        } else {
            assert!(
                actual_key_set.contains(key.as_str()),
                "{pdk}: CHECKS key {key} missing from PDK list"
            );
        }
    }

    // 2. Verify DRC entry (index 0).
    let drc = &list.checks[0];
    let drc_spec = &meta.checks["drc"];
    assert_eq!(drc.key, "drc");
    assert_eq!(drc.title, table_title("drc").expect("drc title"));
    assert_eq!(drc.shortfall_uses_figure, drc_spec.figure);
    assert_eq!(drc.reads_layout, drc_spec.layout);
    assert_eq!(drc.reads_spec, drc_spec.spec);
    assert_eq!(drc.opt_out, drc_spec.opt_out);
    assert_eq!(drc.opt_out_follows, drc_spec.opt_out_follows);
    assert_eq!(drc.unfinished, drc_spec.unfinished);
    assert!(!drc.circuit_mode);
    assert_eq!(drc.basis.as_known(), Some(CheckBasis::CHECK_BASIS_RULE));
    assert!(drc.item_basis.is_empty());
    let drc_tool_label = match drc.kind.as_ref().expect("drc kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
            );
            assert!(tool.reads_pools.is_empty());
            assert_eq!(
                tool.plans_pool.as_known(),
                Some(PoolKind::POOL_KIND_UNSPECIFIED)
            );
            assert!(!tool.circuit_mode);
            tool.label.clone()
        }
        other => panic!("{pdk}: expected tool for drc, got {other:?}"),
    };
    let expected_drc_left_out = catalogue
        .left_out
        .as_option()
        .map(|l| convert_omissions(&l.drc))
        .unwrap_or_default();
    assert_eq!(
        list_omissions(&drc.left_out),
        expected_drc_left_out,
        "{pdk}: drc left_out mismatch"
    );

    // 3. Verify every hazard in catalogue order.
    let mut signoff_tool_label: Option<String> = None;
    for (idx, (hazard, answer)) in catalogue_hazards.iter().enumerate() {
        let entry = &list.checks[1 + idx];
        let answer = answer
            .as_ref()
            .unwrap_or_else(|| panic!("{pdk}: {hazard} unanswered in table answers"));
        let member = answer
            .member
            .unwrap_or_else(|| panic!("{pdk}: {hazard} empty answer in table answers"))
            .name();
        let (_, is_guideline) = source_of(answer);

        assert_eq!(entry.key, *hazard);
        assert_eq!(
            entry.title,
            table_title(hazard).expect("hazard title"),
            "{pdk}: {hazard} title mismatch"
        );
        assert!(
            entry.item_basis.is_empty(),
            "{pdk}: {hazard} unexpected item_basis"
        );
        assert!(
            entry.left_out.is_empty(),
            "{pdk}: {hazard} unexpected left_out"
        );

        if member == "unchecked" {
            let reason = unchecked_reason(answer);
            assert!(!reason.is_empty(), "{pdk}: {hazard} empty unchecked reason");
            assert!(!entry.shortfall_uses_figure);
            assert!(!entry.opt_out);
            assert_eq!(entry.opt_out_follows, "");
            assert!(!entry.unfinished);
            assert!(!entry.circuit_mode);
            assert_eq!(
                entry.basis.as_known(),
                Some(if is_guideline {
                    CheckBasis::CHECK_BASIS_GUIDELINE
                } else {
                    CheckBasis::CHECK_BASIS_RULE
                }),
                "{pdk}: {hazard} basis mismatch"
            );
            match entry.kind.as_ref().expect("entry kind") {
                CheckKind::Unimplemented(unimpl) => {
                    assert_eq!(
                        unimpl.reason, reason,
                        "{pdk}: {hazard} unimplemented_reason mismatch"
                    );
                }
                other => panic!("{pdk}: {hazard} should be unimplemented, got {other:?}"),
            }
            continue;
        }

        // Implemented check: must exist in CHECKS and agree on every flag.
        let spec = meta
            .checks
            .get(*hazard)
            .unwrap_or_else(|| panic!("{pdk}: implemented hazard {hazard} not in CHECKS"));
        assert_eq!(
            entry.shortfall_uses_figure, spec.figure,
            "{pdk}: {hazard} shortfall_uses_figure"
        );
        assert_eq!(
            entry.reads_layout, spec.layout,
            "{pdk}: {hazard} reads_layout"
        );
        assert_eq!(entry.reads_spec, spec.spec, "{pdk}: {hazard} reads_spec");
        assert_eq!(entry.opt_out, spec.opt_out, "{pdk}: {hazard} opt_out");
        assert_eq!(
            entry.opt_out_follows, spec.opt_out_follows,
            "{pdk}: {hazard} opt_out_follows"
        );
        assert_eq!(
            entry.unfinished, spec.unfinished,
            "{pdk}: {hazard} unfinished"
        );
        assert_eq!(
            entry.circuit_mode,
            CIRCUIT_MODE_CHECKS.contains(hazard),
            "{pdk}: {hazard} circuit_mode"
        );
        let expected_basis = if is_guideline {
            CheckBasis::CHECK_BASIS_GUIDELINE
        } else {
            CheckBasis::CHECK_BASIS_RULE
        };
        assert_eq!(
            entry.basis.as_known(),
            Some(expected_basis),
            "{pdk}: {hazard} basis mismatch"
        );

        let tool = match entry.kind.as_ref().expect("entry kind") {
            CheckKind::Tool(tool) => tool,
            other => panic!("{pdk}: {hazard} should have a tool, got {other:?}"),
        };

        if member == "deck" {
            assert!(
                spec.deck,
                "{pdk}: {hazard} answered by deck must have CHECKS.deck = True"
            );
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
            );
            assert_eq!(
                tool.label, drc_tool_label,
                "{pdk}: {hazard} must share the DRC tool target"
            );
            assert!(!tool.circuit_mode);
        } else if SIGNOFF_CHECKS.contains(hazard) {
            assert!(!spec.deck);
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF)
            );
            assert!(tool.circuit_mode);
            assert!(tool.reads_pools.is_empty());
            assert_eq!(
                tool.plans_pool.as_known(),
                Some(PoolKind::POOL_KIND_UNSPECIFIED)
            );
            match &signoff_tool_label {
                Some(expected) => assert_eq!(
                    &tool.label, expected,
                    "{pdk}: {hazard} must share the signoff tool target"
                ),
                None => signoff_tool_label = Some(tool.label.clone()),
            }
        } else if POOL_CHECKS.contains(hazard) {
            assert!(!spec.deck);
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK)
            );
            let reads: Vec<PoolKind> = tool
                .reads_pools
                .iter()
                .map(|p| p.as_known().expect("known PoolKind"))
                .collect();
            if *hazard == "hot_carriers" {
                assert_eq!(
                    reads,
                    vec![
                        PoolKind::POOL_KIND_ELECTROMIGRATION,
                        PoolKind::POOL_KIND_CHANNEL,
                    ],
                    "{pdk}: hot_carriers reads_pools"
                );
            } else {
                assert_eq!(
                    reads,
                    vec![PoolKind::POOL_KIND_ELECTROMIGRATION],
                    "{pdk}: {hazard} reads_pools"
                );
            }
            let expected_plans = if *hazard == "electromigration" {
                PoolKind::POOL_KIND_ELECTROMIGRATION
            } else {
                PoolKind::POOL_KIND_UNSPECIFIED
            };
            assert_eq!(
                tool.plans_pool.as_known(),
                Some(expected_plans),
                "{pdk}: {hazard} plans_pool"
            );
            assert_eq!(
                tool.circuit_mode,
                CIRCUIT_MODE_CHECKS.contains(hazard),
                "{pdk}: {hazard} tool circuit_mode"
            );
        } else {
            panic!("{pdk}: unexpected implemented hazard {hazard}");
        }
    }

    // Verify PdkList.guideline_matching_rules agrees with PdkInfo and the
    // catalogue's `matching.guideline_rules`.
    let mut expected_matching_guidelines: Vec<String> = catalogue
        .matching
        .as_option()
        .map(|m| m.guideline_rules.iter().map(|r| r.name.clone()).collect())
        .unwrap_or_default();
    expected_matching_guidelines.sort();
    assert_eq!(
        list.guideline_matching_rules, meta.pdk_guideline_matching_rules[pdk],
        "{pdk}: PdkList.guideline_matching_rules disagrees with PdkInfo.guideline_matching_rules"
    );
    assert_eq!(
        list.guideline_matching_rules, expected_matching_guidelines,
        "{pdk}: PdkList.guideline_matching_rules disagrees with Signoff.matching.guideline_rules"
    );

    // 4. Verify spec-held guideline entries.
    let sh_offset = 1 + catalogue_hazards.len();
    assert_eq!(
        list.checks.len() - sh_offset,
        catalogue.spec_held_guidelines.len(),
        "{pdk}: spec-held entry count mismatch"
    );
    for (idx, expected) in catalogue.spec_held_guidelines.iter().enumerate() {
        let entry = &list.checks[sh_offset + idx];
        assert_eq!(entry.title, expected.title);
        assert_eq!(
            entry.basis.as_known(),
            Some(CheckBasis::CHECK_BASIS_GUIDELINE)
        );
        assert!(!entry.reads_layout);
        assert!(entry.reads_spec);
        assert!(!entry.shortfall_uses_figure);
        assert!(!entry.opt_out);
        assert!(!entry.unfinished);
        assert!(!entry.circuit_mode);
        match entry.kind.as_ref().expect("spec_held kind") {
            CheckKind::SpecHeld(actual) => {
                assert_eq!(
                    actual.holds.as_known(),
                    expected.holds.as_known(),
                    "{pdk}: {} holds mismatch",
                    entry.key
                );
                assert_ne!(actual.holds.as_known(), Some(Holds::HOLDS_UNSPECIFIED));
                assert_eq!(actual.source, expected.source);
                assert_eq!(actual.ledger_key, expected.ledger_key);
                assert_eq!(
                    normalize_list_purposes(&actual.purposes),
                    normalize_catalogue_purposes(&expected.purposes),
                    "{pdk}: {} purposes mismatch",
                    entry.key
                );
            }
            other => panic!("{pdk}: {} expected spec_held, got {other:?}", entry.key),
        }
    }

    // 5. Verify invariant omissions (`matching` left_out).
    let expected_matching_left_out = catalogue
        .left_out
        .as_option()
        .map(|l| convert_omissions(&l.matching))
        .unwrap_or_default();
    if expected_matching_left_out.is_empty() {
        assert!(
            list.invariant_left_out.is_empty(),
            "{pdk}: expected no invariant_left_out"
        );
    } else {
        assert_eq!(list.invariant_left_out.len(), 1);
        assert_eq!(list.invariant_left_out[0].key, "matching");
        assert_eq!(
            list_omissions(&list.invariant_left_out[0].left_out),
            expected_matching_left_out,
            "{pdk}: matching left_out mismatch"
        );
    }

    // 6. Verify declared pools.
    let expected_planned: Vec<String> = meta.pdk_estimates[pdk]
        .iter()
        .filter(|e| meta.planned_estimates.contains(*e))
        .cloned()
        .collect();
    assert_eq!(list.pools.len(), 2, "{pdk}: expected 2 pools");
    assert_eq!(
        list.pools[0].kind.as_known(),
        Some(PoolKind::POOL_KIND_ELECTROMIGRATION)
    );
    assert_eq!(list.pools[0].opt_out_key, "electromigration");
    assert_eq!(list.pools[0].estimates, expected_planned);
    assert_eq!(
        list.pools[1].kind.as_known(),
        Some(PoolKind::POOL_KIND_CHANNEL)
    );
    assert_eq!(list.pools[1].opt_out_key, "");
    assert_eq!(list.pools[1].estimates, expected_planned);
}

#[test]
fn sky130a_list_agrees_with_checks_and_catalogue() {
    let meta = load_metadata();
    verify_pdk("sky130A", "SKY130A_LIST", "SKY130A_TABLE_ANSWERS", &meta);
}

#[test]
fn gf180mcud_list_agrees_with_checks_and_catalogue() {
    let meta = load_metadata();
    verify_pdk(
        "gf180mcuD",
        "GF180MCUD_LIST",
        "GF180MCUD_TABLE_ANSWERS",
        &meta,
    );
}
