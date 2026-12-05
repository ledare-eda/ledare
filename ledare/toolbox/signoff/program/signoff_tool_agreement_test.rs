// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds each PDK's sign-off tool's configuration to the catalogue, which
//! keeps its copy until 2.18 (proposals/pdk_packages.md, "Step 2's toolbox
//! split", 2.17):
//!
//! - the PDK's own file (`<pdk>_signoff_tool.txtpb`): its fourteen hazards
//!   are its whole catalogue's, the descriptor's tap distance and matched
//!   cuts among them, and its matched cuts' guidelines the package's;
//! - the configuration that the PDK's list wires, filled from its estimates:
//!   what the program read of the catalogue filled (the `signoff` answers
//!   set) before, those hazards' answers, the hazards that it answers as
//!   unchecked in the catalogue's order, which the report begins with, the
//!   guidelines and the fills in their order, so that the program writes the
//!   same report of it;
//! - the program's hazards (`HAZARDS`), by which it records the estimates,
//!   in the catalogue's order.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use signoff_answers_rust_proto::ledare::SignoffAnswers;
use signoff_rust_proto::ledare::Signoff;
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

/// A hazard's answer's bytes, None where it is unset.
fn encoded<M: Message>(answer: Option<&M>) -> Option<Vec<u8>> {
    answer.map(Message::encode_to_vec)
}

/// Of each of the fourteen hazards, its name and its answers' bytes in `$a`
/// and in `$b`, a configuration and a catalogue, whose fields are named
/// alike.
macro_rules! fourteen {
    ($a:expr, $b:expr) => {
        fourteen!(
            $a,
            $b,
            [
                tap_distance,
                well_bias,
                tap_contacts,
                contact_coverage,
                redundant_cuts,
                matched_cuts,
                device_sizes,
                mos_capacitor_area,
                speed_critical_fanout,
                butted_taps,
                guard_rings,
                routing_over_resistors,
                u_shaped_diffusion,
                source_tap_distance
            ]
        )
    };
    ($a:expr, $b:expr, [$($field:ident),*]) => {
        vec![$((stringify!($field), encoded($a.$field.as_option()), encoded($b.$field.as_option()))),*]
    };
}

/// The PDK's whole catalogue: its descriptor's answers with its sign-off
/// file's (signoff.py's `whole`).
fn whole(descriptor: &Pdk, catalogue: &Signoff) -> Signoff {
    let mut found = catalogue.clone();
    let answers = &descriptor.signoff;
    found.tap_distance = answers.tap_distance.clone();
    found.voltages = answers.voltages.clone();
    found.electromigration = answers.electromigration.clone();
    found.matched_cuts = answers.matched_cuts.clone();
    found
}

fn guidelines(guidelines: &[signoff_rust_proto::ledare::MatchedCutGuideline]) -> Vec<Vec<u8>> {
    guidelines.iter().map(Message::encode_to_vec).collect()
}

#[test]
fn each_pdk_s_sign_off_tool_holds_what_its_catalogue_holds() {
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let pdks = std::env::var("PDKS").expect("PDKS env var");
    let names: Vec<&str> = pdks.split(',').filter(|s| !s.is_empty()).collect();
    assert!(!names.is_empty(), "expected at least one PDK");
    for pdk in names {
        let prefix = pdk.to_uppercase();
        let descriptor: Pdk = read(&rf, &format!("{prefix}_DESCRIPTOR"));
        let catalogue: Signoff = read(&rf, &format!("{prefix}_CATALOGUE"));
        let own: SignoffToolConfig = read(&rf, &format!("{prefix}_OWN"));
        let config: SignoffToolConfig = read(&rf, &format!("{prefix}_CONFIG"));
        let answers: SignoffAnswers = read(&rf, &format!("{prefix}_ANSWERS"));
        let filled = answers.answers.as_option().cloned().unwrap_or_default();
        let whole = whole(&descriptor, &catalogue);

        // The PDK's own file: the catalogue's answers, unfilled.
        for (hazard, mine, its) in fourteen!(own, whole) {
            assert!(
                mine.is_some(),
                "{pdk}: {pdk}_signoff_tool.txtpb leaves {hazard} unset"
            );
            assert_eq!(
                mine, its,
                "{pdk}: {pdk}_signoff_tool.txtpb's {hazard} differs from the catalogue's"
            );
        }
        assert_eq!(
            guidelines(&own.matched_cut_guidelines),
            guidelines(&catalogue.package_guidelines.matched_cuts),
            "{pdk}: {pdk}_signoff_tool.txtpb's matched_cut_guidelines differ from the \
             catalogue's package_guidelines.matched_cuts"
        );
        assert!(
            own.fills.is_empty(),
            "{pdk}: {pdk}_signoff_tool.txtpb holds fills, which only the fill writes"
        );

        // The configuration that the list wires: what the program read of
        // the catalogue filled.
        for (hazard, mine, its) in fourteen!(config, filled) {
            assert_eq!(
                mine, its,
                "{pdk}: the sign-off tool's {hazard}, filled, differs from the catalogue's \
                 filled (`signoff` answers set)"
            );
        }
        assert_eq!(
            guidelines(&config.matched_cut_guidelines),
            guidelines(&filled.package_guidelines.matched_cuts),
            "{pdk}: the sign-off tool's matched_cut_guidelines differ"
        );
        let answered =
            signoff_hazards::answered(&filled.encode_to_vec()).expect("the catalogue filled reads");
        let expected: Vec<(String, String)> = signoff_report::unchecked(&answered)
            .into_iter()
            .map(|u| (u.hazard, u.reason))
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
            "{pdk}: the sign-off tool's unchecked hazards differ from those that the \
             catalogue filled answers as unchecked, in its order"
        );
        assert_eq!(
            unchecked(&own),
            expected,
            "{pdk}: {pdk}_signoff_tool.txtpb's unchecked"
        );
        let fills =
            |fills: &[estimated_figure_rust_proto::ledare::EstimatedFigure]| -> Vec<Vec<u8>> {
                fills.iter().map(Message::encode_to_vec).collect()
            };
        assert_eq!(
            fills(&config.fills),
            fills(&answers.fills),
            "{pdk}: the sign-off tool's fills differ from the catalogue filled's"
        );
        assert!(
            !config.fills.is_empty(),
            "{pdk}: no estimate filled the sign-off tool"
        );
    }
}

#[test]
fn the_program_s_hazards_are_in_the_catalogue_s_order() {
    let catalogue: Vec<&str> = signoff_hazards::hazards()
        .filter(|h| signoff_program::HAZARDS.contains(h))
        .collect();
    assert_eq!(catalogue, signoff_program::HAZARDS);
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
            Some(signoff_rust_proto::ledare::guard_rings::Answer::Unchecked(
                _
            ))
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
