// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Verifies that `ledare_pdk` compiles `checks`, `pools`, and invariant
//! omissions into valid `ledare.PdkList` `.binpb` files whose fields, order,
//! omissions, spec-held entries, and pool declarations round-trip cleanly into
//! Rust.

use std::fs;

use buffa::Message;
use holds_rust_proto::ledare::Holds;
use list_rust_proto::ledare::{
    CheckBasis, CheckToolShape, EstimateFills, PdkList, PoolKind, SpecHeldPurposeKind,
    SpecHeldPurposeSource, check_entry::Kind as CheckKind,
};
use runfiles::{Runfiles, rlocation};

fn load_list(env_var: &str) -> PdkList {
    let rlocation_path =
        std::env::var(env_var).unwrap_or_else(|e| panic!("missing {env_var}: {e}"));
    let rf = Runfiles::create().expect("create runfiles");
    let path = rlocation!(rf, &rlocation_path).expect("resolve runfile path");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    PdkList::decode_from_slice(&bytes).expect("decode PdkList")
}

#[test]
fn full_fixture_list_round_trips() {
    let list = load_list("FULL_LIST");
    assert_eq!(list.name, "gf180mcuD");
    let estimate_names: Vec<&str> = list.estimates.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        estimate_names,
        vec![
            "estimated_electromigration_at_125c",
            "estimated_hot_carriers"
        ]
    );
    assert_eq!(
        list.estimates[0].fills.as_known(),
        Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF)
    );
    assert!(list.estimates[0].plans);
    assert_eq!(list.estimates[0].unit, "times the 90 °C limits");
    assert_eq!(list.estimates[0].readers, vec!["electromigration"]);
    assert_eq!(list.estimates[0].answers, "electromigration");
    assert_eq!(
        list.estimates[1].fills.as_known(),
        Some(EstimateFills::ESTIMATE_FILLS_SIGNOFF)
    );
    assert!(!list.estimates[1].plans);
    assert_eq!(list.estimates[1].unit, "of the most V_DS");
    assert_eq!(list.estimates[1].readers, vec!["hot_carriers"]);
    assert_eq!(list.estimates[1].answers, "hot_carriers");

    // Declaration order is preserved for both checks and pools.
    let keys: Vec<&str> = list.checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "drc",
            "antenna",
            "tap_distance",
            "well_bias",
            "electromigration",
            "voltages",
            "hot_carriers",
            "aging",
            "resistor_size_for_accuracy",
        ]
    );

    // 1. DRC entry with left_out omissions and unfinished = true.
    let drc = &list.checks[0];
    assert_eq!(drc.title, "DRC");
    assert!(!drc.shortfall_uses_figure);
    assert!(drc.reads_layout);
    assert!(!drc.reads_spec);
    assert!(!drc.opt_out);
    assert_eq!(drc.opt_out_follows, "");
    assert!(drc.unfinished);
    assert!(!drc.circuit_mode);
    assert_eq!(drc.basis.as_known(), Some(CheckBasis::CHECK_BASIS_RULE));
    assert_eq!(drc.left_out.len(), 2);
    assert_eq!(drc.left_out[0].what, "Density");
    assert_eq!(drc.left_out[0].reason, "isn't checked at block level");
    assert!(!drc.left_out[0].guideline);
    assert_eq!(drc.left_out[1].what, "Soft DFM");
    assert_eq!(drc.left_out[1].reason, "is advisory only");
    assert!(drc.left_out[1].guideline);
    match drc.kind.as_ref().expect("drc kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.label,
                "//ledare/tests/pdk_packages_test:fixture_drc_tool"
            );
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
        }
        other => panic!("expected tool for drc, got {other:?}"),
    }

    // 2. Antenna shares the same DRC tool target.
    let antenna = &list.checks[1];
    assert_eq!(antenna.title, "Antenna");
    assert!(antenna.unfinished);
    match antenna.kind.as_ref().expect("antenna kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.label,
                "//ledare/tests/pdk_packages_test:fixture_drc_tool"
            );
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
            );
        }
        other => panic!("expected tool for antenna, got {other:?}"),
    }

    // 3. Signoff layout check vs circuit-mode check with per-item basis override.
    let tap = &list.checks[2];
    assert!(tap.shortfall_uses_figure);
    assert!(tap.unfinished);
    assert!(!tap.circuit_mode);

    let well_bias = &list.checks[3];
    assert!(well_bias.circuit_mode);
    assert_eq!(
        well_bias.basis.as_known(),
        Some(CheckBasis::CHECK_BASIS_GUIDELINE)
    );
    assert_eq!(
        well_bias
            .item_basis
            .get("special_rule")
            .and_then(|v| v.as_known()),
        Some(CheckBasis::CHECK_BASIS_RULE)
    );
    match well_bias.kind.as_ref().expect("well_bias kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_SIGNOFF)
            );
            assert!(tool.circuit_mode);
        }
        other => panic!("expected tool for well_bias, got {other:?}"),
    }

    // 4. Electromigration plans the electromigration pool and owns its opt_out_key.
    let em = &list.checks[4];
    assert!(em.shortfall_uses_figure);
    assert!(em.opt_out);
    assert_eq!(em.opt_out_follows, "");
    match em.kind.as_ref().expect("em kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.shape.as_known(),
                Some(CheckToolShape::CHECK_TOOL_SHAPE_POOL_CHECK)
            );
            assert_eq!(
                tool.reads_pools
                    .iter()
                    .filter_map(|p| p.as_known())
                    .collect::<Vec<_>>(),
                vec![PoolKind::POOL_KIND_ELECTROMIGRATION]
            );
            assert_eq!(
                tool.plans_pool.as_known(),
                Some(PoolKind::POOL_KIND_ELECTROMIGRATION)
            );
            assert!(!tool.circuit_mode);
        }
        other => panic!("expected tool for electromigration, got {other:?}"),
    }

    // 5. Voltages follows electromigration opt-out and supports circuit_mode.
    let voltages = &list.checks[5];
    assert!(voltages.opt_out);
    assert_eq!(voltages.opt_out_follows, "electromigration");
    assert!(voltages.circuit_mode);

    // 6. Hot carriers reads both electromigration and channel pools.
    let hc = &list.checks[6];
    match hc.kind.as_ref().expect("hot_carriers kind") {
        CheckKind::Tool(tool) => {
            assert_eq!(
                tool.reads_pools
                    .iter()
                    .filter_map(|p| p.as_known())
                    .collect::<Vec<_>>(),
                vec![
                    PoolKind::POOL_KIND_ELECTROMIGRATION,
                    PoolKind::POOL_KIND_CHANNEL,
                ]
            );
            assert_eq!(
                tool.plans_pool.as_known(),
                Some(PoolKind::POOL_KIND_UNSPECIFIED)
            );
            assert!(tool.circuit_mode);
        }
        other => panic!("expected tool for hot_carriers, got {other:?}"),
    }

    // 7. Unimplemented check with reason.
    let aging = &list.checks[7];
    assert_eq!(aging.title, "Aging");
    assert!(!aging.unfinished);
    match aging.kind.as_ref().expect("aging kind") {
        CheckKind::Unimplemented(unimpl) => {
            assert_eq!(unimpl.reason, "The foundry publishes no aging model");
        }
        other => panic!("expected unimplemented for aging, got {other:?}"),
    }

    // 8. Spec-held guideline entry, with no tool.
    let spec_held = &list.checks[8];
    assert_eq!(spec_held.title, "Resistor size for accuracy");
    assert!(!spec_held.reads_layout);
    assert!(spec_held.reads_spec);
    assert_eq!(
        spec_held.basis.as_known(),
        Some(CheckBasis::CHECK_BASIS_GUIDELINE)
    );
    match spec_held.kind.as_ref().expect("spec_held kind") {
        CheckKind::SpecHeld(held) => {
            assert_eq!(held.holds.as_known(), Some(Holds::RESISTOR_SIZE));
            assert_eq!(held.source, "Example design manual, 5.4 item 4");
            assert_eq!(held.ledger_key, "drm_05_4.rst:10:prose");
            assert_eq!(held.purposes.len(), 2);
            assert_eq!(
                held.purposes[0].purpose.as_known(),
                Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_ELECTRICAL_PERFORMANCE)
            );
            assert_eq!(
                held.purposes[0].source.as_known(),
                Some(SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_STATED)
            );
            assert_eq!(held.purposes[0].manual_words, "for accuracy");
            assert_eq!(
                held.purposes[1].purpose.as_known(),
                Some(SpecHeldPurposeKind::SPEC_HELD_PURPOSE_MANUFACTURING_YIELD)
            );
            assert_eq!(
                held.purposes[1].source.as_known(),
                Some(SpecHeldPurposeSource::SPEC_HELD_PURPOSE_SOURCE_PACKAGE_READING)
            );
            assert_eq!(
                held.purposes[1].reason,
                "Assigned from DFM guideline context"
            );
        }
        other => panic!("expected spec_held, got {other:?}"),
    }

    // Pools in declaration order.
    assert_eq!(list.pools.len(), 2);
    assert_eq!(
        list.pools[0].kind.as_known(),
        Some(PoolKind::POOL_KIND_ELECTROMIGRATION)
    );
    assert_eq!(list.pools[0].opt_out_key, "electromigration");
    assert_eq!(
        list.pools[0].estimates,
        vec!["estimated_electromigration_at_125c".to_string()]
    );
    assert_eq!(
        list.pools[1].kind.as_known(),
        Some(PoolKind::POOL_KIND_CHANNEL)
    );
    assert_eq!(list.pools[1].opt_out_key, "");
    assert_eq!(
        list.pools[1].estimates,
        vec!["estimated_electromigration_at_125c".to_string()]
    );

    // Invariant omissions (e.g. GF180MCU's MP.3-MP.12 notes on `matching`).
    assert_eq!(list.invariant_left_out.len(), 1);
    let matching = &list.invariant_left_out[0];
    assert_eq!(matching.key, "matching");
    // In natural order, as the sign-off table gives them: MP.12 after MP.6,
    // though buildifier sorts the BUILD file's dict with MP.12 first.
    assert_eq!(matching.left_out.len(), 4);
    assert_eq!(matching.left_out[0].what, "Rule note");
    assert_eq!(matching.left_out[0].reason, "is checked elsewhere");
    assert!(!matching.left_out[0].guideline);
    assert_eq!(
        matching.left_out[1].what,
        "MP.3, MP.4, MP.7, MP.8 and MP.10"
    );
    assert_eq!(
        matching.left_out[1].reason,
        "state no threshold: held to Ledare's own tolerances"
    );
    assert!(matching.left_out[1].guideline);
    assert_eq!(matching.left_out[2].what, "MP.6");
    assert_eq!(
        matching.left_out[2].reason,
        "states no threshold: held by equal wiring"
    );
    assert_eq!(matching.left_out[3].what, "MP.12");
    assert!(matching.left_out[3].guideline);
    assert!(matching.left_out[2].guideline);
}

#[test]
fn voltages_and_em_pool_without_em_check_round_trips() {
    let list = load_list("VOLTAGES_ONLY_LIST");
    assert_eq!(list.name, "gf180mcuD");
    let keys: Vec<&str> = list.checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, vec!["voltages"]);
    assert_eq!(list.checks[0].opt_out_follows, "electromigration");
    assert_eq!(list.pools.len(), 1);
    assert_eq!(
        list.pools[0].kind.as_known(),
        Some(PoolKind::POOL_KIND_ELECTROMIGRATION)
    );
    assert_eq!(list.pools[0].opt_out_key, "electromigration");
    assert!(list.invariant_left_out.is_empty());
}

#[test]
fn shared_planner_tool_across_two_checks_round_trips() {
    let list = load_list("SHARED_PLANNER_LIST");
    let keys: Vec<&str> = list.checks.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, vec!["electromigration", "em_companion"]);
    for check in &list.checks {
        match check.kind.as_ref().expect("check kind") {
            CheckKind::Tool(tool) => {
                assert_eq!(
                    tool.label,
                    "//ledare/tests/pdk_packages_test:fixture_em_tool"
                );
                assert_eq!(
                    tool.plans_pool.as_known(),
                    Some(PoolKind::POOL_KIND_ELECTROMIGRATION)
                );
            }
            other => panic!("expected tool, got {other:?}"),
        }
    }
}
