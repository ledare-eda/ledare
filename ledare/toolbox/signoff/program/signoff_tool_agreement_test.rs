// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's sign-off tool's configuration to the PDK's other files
//! (proposals/done/pdk_packages.md, "Step 2's toolbox split", 2.17 and 2.18):
//!
//! - the PDK's own file (`<pdk>_signoff_tool.txtpb`) answers each of the
//!   fourteen hazards, the descriptor's tap distance and matched cuts as the
//!   descriptor does, which drawing reads ("What stays in the descriptor"),
//!   and the contact coverage with the descriptor's widest source or drain
//!   without a contact, which the rows read, where the PDK publishes one,
//!   and with none where it doesn't, an estimate filling it after
//!   (proposals/done/uncontacted_stacks.md, "How it is drawn"), and holds no
//!   fills, which only the fill writes;
//! - its matched cuts' guidelines are those of the DRC tool's judge
//!   configuration, which the DRC test judges beside the guideline deck;
//! - the hazards that every report begins with as unchecked (`unchecked`),
//!   of its own file and as the list wires it filled, are, in the list's
//!   order, the entries that the PDK's list leaves unimplemented, with their
//!   reasons, and those that its tools answer unchecked whole before an
//!   estimate of another tool's fills them: of the fourteen, as the sign-off
//!   tool's configuration filled answers them, and of a pool check's, as its
//!   tool's own answer does;
//! - the program's hazards (`HAZARDS`), by which it records the estimates,
//!   are the configuration's, in its order.

use buffa::Message;
use list_rust_proto::ledare::PdkList;
use list_rust_proto::ledare::check_entry::Kind as CheckKind;
use pdk_rust_proto::ledare::Pdk;
use signoff_rust_proto::ledare as hazards;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

fn rlocated(rf: &runfiles::Runfiles, env_var: &str) -> std::path::PathBuf {
    let key = std::env::var(env_var).unwrap_or_else(|e| panic!("{env_var} not set: {e}"));
    rf.rlocation(&key)
        .unwrap_or_else(|| panic!("{key} (from {env_var}) is not in runfiles"))
}

fn read<M: Message + Default>(rf: &runfiles::Runfiles, env_var: &str) -> M {
    let path = rlocated(rf, env_var);
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("{env_var}: {}: {e}", path.display()));
    buffa::DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(&bytes)
        .unwrap_or_else(|e| panic!("{env_var}: {}: {e:?}", path.display()))
}

/// The file that `env_var` names, read, None where the environment names
/// none, of a tool that the PDK doesn't declare.
fn optional<M: Message + Default>(rf: &runfiles::Runfiles, env_var: &str) -> Option<M> {
    std::env::var_os(env_var).map(|_| read(rf, env_var))
}

fn guidelines(guidelines: &[hazards::MatchedCutGuideline]) -> Vec<Vec<u8>> {
    guidelines.iter().map(Message::encode_to_vec).collect()
}

/// The reason of a hazard's answer that is unchecked whole, of `$answer`, a
/// field of the hazard's message `$module`.
macro_rules! unchecked {
    ($answer:expr, $module:ident) => {
        match &$answer.answer {
            Some(hazards::$module::Answer::Unchecked(found)) => Some(found.reason.clone()),
            _ => None,
        }
    };
}

/// The reason of the sign-off tool's answer of `key`, of `config`, where it
/// answers it unchecked whole.
fn tool_unchecked(config: &SignoffToolConfig, key: &str) -> Option<String> {
    match key {
        "well_bias" => unchecked!(config.well_bias, well_bias),
        "tap_contacts" => unchecked!(config.tap_contacts, tap_contacts),
        "contact_coverage" => unchecked!(config.contact_coverage, contact_coverage),
        "redundant_cuts" => unchecked!(config.redundant_cuts, redundant_cuts),
        "device_sizes" => unchecked!(config.device_sizes, device_sizes),
        "mos_capacitor_area" => unchecked!(config.mos_capacitor_area, mos_capacitor_area),
        "speed_critical_fanout" => unchecked!(config.speed_critical_fanout, speed_critical_fanout),
        "butted_taps" => unchecked!(config.butted_taps, butted_taps),
        "guard_rings" => unchecked!(config.guard_rings, guard_rings),
        "routing_over_resistors" => {
            unchecked!(config.routing_over_resistors, routing_over_resistors)
        }
        "u_shaped_diffusion" => unchecked!(config.u_shaped_diffusion, u_shaped_diffusion),
        "source_tap_distance" => unchecked!(config.source_tap_distance, source_tap_distance),
        _ => None,
    }
}

/// The reason of a pool check's tool's own answer of `key` on the PDK whose
/// variables begin with `prefix`, where it answers it unchecked whole.
fn pool_unchecked(rf: &runfiles::Runfiles, prefix: &str, key: &str) -> Option<String> {
    match key {
        "hot_carriers" => {
            let config: hot_carriers_config_rust_proto::ledare::HotCarriersConfig =
                optional(rf, &format!("{prefix}_HOT_CARRIERS"))?;
            unchecked!(config.own, hot_carriers)
        }
        "poly_currents" | "narrow_poly" => {
            let config: poly_currents_config_rust_proto::ledare::PolyCurrentsConfig =
                optional(rf, &format!("{prefix}_{}", key.to_uppercase()))?;
            unchecked!(config.own, poly_currents)
        }
        _ => None,
    }
}

#[test]
fn each_pdk_s_sign_off_tool_agrees_with_its_other_files() {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let pdks = std::env::var("PDKS").expect("PDKS env var");
    let names: Vec<&str> = pdks.split(',').filter(|s| !s.is_empty()).collect();
    assert!(!names.is_empty(), "expected at least one PDK");
    for pdk in names {
        let prefix = pdk.to_uppercase();
        let descriptor: Pdk = read(&rf, &format!("{prefix}_DESCRIPTOR"));
        let own: SignoffToolConfig = read(&rf, &format!("{prefix}_OWN"));
        let config: SignoffToolConfig = read(&rf, &format!("{prefix}_CONFIG"));
        let judge: judge_config_rust_proto::ledare::DrcJudgeConfig =
            read(&rf, &format!("{prefix}_JUDGE"));
        let list: PdkList = read(&rf, &format!("{prefix}_LIST"));

        // The PDK's own file: every hazard answered, the descriptor's two as
        // the descriptor answers them.
        for (hazard, answered) in signoff_configs::signoff_hazards(&own) {
            assert!(
                answered.is_some_and(|a| a.answered),
                "{pdk}: {pdk}_signoff_tool.txtpb leaves {hazard} unanswered"
            );
        }
        let held = descriptor
            .signoff
            .as_option()
            .expect("the descriptor's figures");
        assert_eq!(
            own.tap_distance.as_option().map(Message::encode_to_vec),
            held.tap_distance.as_option().map(Message::encode_to_vec),
            "{pdk}: {pdk}_signoff_tool.txtpb's tap_distance differs from the descriptor's"
        );
        assert_eq!(
            own.matched_cuts.as_option().map(Message::encode_to_vec),
            held.matched_cuts.as_option().map(Message::encode_to_vec),
            "{pdk}: {pdk}_signoff_tool.txtpb's matched_cuts differ from the descriptor's"
        );
        // The widest source or drain without a contact that the PDK
        // publishes: the descriptor's, which the rows read, and the one
        // that the PDK's own file answers the contact coverage with, 0
        // where either gives none; the estimate that fills the
        // configuration where the PDK publishes none isn't held.
        let published = descriptor
            .source_drain
            .as_option()
            .map_or(0, |s| s.widest_uncontacted_nm);
        let answered = match &own.contact_coverage.answer {
            Some(hazards::contact_coverage::Answer::Limits(limits)) => {
                limits.diffusion_without_contact_nm
            }
            _ => 0,
        };
        assert_eq!(
            published, answered,
            "{pdk}: the descriptor's widest source or drain without a contact \
             (source_drain.widest_uncontacted_nm) differs from {pdk}_signoff_tool.txtpb's \
             contact_coverage (diffusion_without_contact_nm)"
        );
        assert!(
            own.fills.is_empty(),
            "{pdk}: {pdk}_signoff_tool.txtpb holds fills, which only the fill writes"
        );
        assert!(
            !config.fills.is_empty(),
            "{pdk}: no estimate filled the sign-off tool"
        );

        // The package's matched-cut guidelines, the judge's.
        assert_eq!(
            guidelines(&own.matched_cut_guidelines),
            guidelines(
                judge
                    .package_guidelines
                    .as_option()
                    .map_or(&[][..], |p| p.matched_cuts.as_slice())
            ),
            "{pdk}: {pdk}_signoff_tool.txtpb's matched_cut_guidelines differ from the DRC \
             judge configuration's package_guidelines.matched_cuts"
        );

        // What every report begins with as unchecked: in the list's order,
        // each entry that nothing checks, and each that its tool answers
        // unchecked whole before another tool's estimate fills it.
        let expected: Vec<(String, String)> = list
            .checks
            .iter()
            .filter_map(|entry| {
                let reason = match &entry.kind {
                    Some(CheckKind::Unimplemented(found)) => Some(found.reason.clone()),
                    Some(CheckKind::Tool(_)) => tool_unchecked(&config, &entry.key)
                        .or_else(|| pool_unchecked(&rf, &prefix, &entry.key)),
                    _ => None,
                };
                reason.map(|reason| (entry.key.clone(), reason))
            })
            .collect();
        let unchecked = |config: &SignoffToolConfig| -> Vec<(String, String)> {
            config
                .unchecked
                .iter()
                .map(|u| (u.hazard.clone(), u.reason.clone()))
                .collect()
        };
        assert_eq!(
            unchecked(&config),
            expected,
            "{pdk}: the sign-off tool's unchecked hazards differ from the list's"
        );
        assert_eq!(
            unchecked(&own),
            expected,
            "{pdk}: {pdk}_signoff_tool.txtpb's unchecked"
        );
    }
}

#[test]
fn the_program_s_hazards_are_its_configuration_s_in_its_order() {
    let config = SignoffToolConfig::default();
    let hazards: Vec<&str> = signoff_configs::signoff_hazards(&config)
        .iter()
        .map(|(hazard, _)| *hazard)
        .collect();
    assert_eq!(hazards, signoff_program::HAZARDS);
}

/// sky130A's configuration filled from the sky130A package's estimates and
/// a test's estimate of its guard rings, which it answers as unchecked and
/// whose estimates the catalogue's `signoff` set didn't read: the PDK's own
/// configuration, the guard rings unchecked and unfilled, as the report
/// lists them unchecked, so that the move fills nothing that the set left
/// unfilled.
#[test]
fn an_estimate_of_a_hazard_that_the_set_left_unfilled_fills_nothing() {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let estimated: SignoffToolConfig = read(&rf, "SKY130A_GUARD_RINGS_ESTIMATED");
    let config: SignoffToolConfig = read(&rf, "SKY130A_CONFIG");
    assert!(
        matches!(
            estimated.guard_rings.answer,
            Some(hazards::guard_rings::Answer::Unchecked(_))
        ),
        "sky130A's guard rings, with a test's estimate of them, aren't unchecked: {:?}",
        estimated.guard_rings.answer
    );
    assert!(
        estimated.fills.iter().all(|f| f.hazard != "guard_rings"),
        "a test's estimate of sky130A's guard rings filled them: {:?}",
        estimated.fills
    );
    assert!(
        estimated
            .unchecked
            .iter()
            .any(|u| u.hazard == "guard_rings"),
        "sky130A's report no longer lists its guard rings unchecked"
    );
    assert_eq!(
        estimated.encode_to_vec(),
        config.encode_to_vec(),
        "a test's estimate of sky130A's guard rings changed its configuration"
    );
}
