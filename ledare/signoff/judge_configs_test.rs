// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every PDK's DRC tool's judge configuration held to the decks that the DRC
//! package runs on it (third_party/drc/<pdk>/decks.txtpb), as
//! `pdk_catalogues_test` held the catalogue's deck answers until step 2's
//! 2.18 of proposals/done/pdk_packages.md:
//!
//! - each hazard that it answers by a deck, by a deck that the package runs,
//!   with the rules that report the hazard, none of a deck of the hazard
//!   alone (`WHOLE`), and of no deck whose rules have no names to answer by
//!   (`UNNAMED`);
//! - no rule of a deck claimed by two hazards;
//! - its hazards equal to the DRC-tool entries in each PDK's `PdkList`
//!   other than `drc`, as the DRC test lists a hazard's rules under its key
//!   (decisions/signoff.md).
//!
//! BUILD.bazel names each PDK (`PDKS`) and gives each one's files by their
//! paths in the runfiles, `<PDK>_JUDGE`, `<PDK>_LIST`, and `<PDK>_DECKS`,
//! the PDK's name in capitals.

use std::collections::HashSet;

use buffa::Message;
use decks_rust_proto::drc::Decks;
use judge_config_rust_proto::ledare::DrcJudgeConfig;
use list_rust_proto::ledare::{CheckToolShape, PdkList, check_entry::Kind as CheckKind};
use signoff_configs::{UNNAMED, WHOLE, deck_kind, decked};

/// The value of the environment's `variable`, which BUILD.bazel's `env`
/// gives.
fn given(variable: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is BUILD.bazel's to give"))
}

/// The bytes of the build's file whose path in the runfiles `variable`
/// gives, of `pdk`.
fn bytes_of(pdk: &str, variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = given(&format!("{}_{variable}", pdk.to_uppercase()));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(&file).unwrap_or_else(|e| panic!("{path} can't be read: {e}"))
}

/// Every PDK, by its name.
fn pdks() -> Vec<String> {
    given("PDKS").split(' ').map(str::to_string).collect()
}

/// What `judge`, of a PDK whose DRC package runs `decks`, leaves
/// unanswered, a line per hazard.
fn unanswered(decks: &Decks, judge: &DrcJudgeConfig) -> Vec<String> {
    let mut found = Vec::new();
    let runs: HashSet<&str> = decks.decks.iter().map(|deck| deck.id.as_str()).collect();
    let answered = decked(judge);
    for (at, (name, answer)) in answered.iter().enumerate() {
        let id = answer.id.as_str();
        let kind = deck_kind(id);
        if kind.is_none() || !runs.contains(id) {
            found.push(format!("{name}: a deck that the package doesn't run"));
        }
        if kind.is_some_and(|k| WHOLE.contains(&k)) {
            if !answer.rules.is_empty() {
                found.push(format!("{name}: rules of a deck that checks it alone"));
            }
        } else if kind.is_some_and(|k| UNNAMED.contains(&k)) {
            found.push(format!(
                "{name}: a deck whose rules have no names to answer by"
            ));
        } else if answer.rules.is_empty() {
            found.push(format!("{name}: a deck without the rules that report it"));
        }
        for (other, earlier) in &answered[..at] {
            if earlier.id != id {
                continue;
            }
            let mut shared: Vec<&str> = if kind.is_some_and(|k| WHOLE.contains(&k)) {
                vec!["every rule"]
            } else {
                answer
                    .rules
                    .iter()
                    .map(String::as_str)
                    .filter(|rule| earlier.rules.iter().any(|r| r == rule))
                    .collect()
            };
            shared.sort_unstable();
            shared.dedup();
            if !shared.is_empty() {
                found.push(format!(
                    "{name}: claims {} of its deck, as {other} does",
                    shared.join(", ")
                ));
            }
        }
    }
    found
}

/// `pdk`'s judge configuration and the decks that its DRC package runs.
fn files(pdk: &str) -> (Decks, DrcJudgeConfig) {
    let decks = Decks::decode_from_slice(&bytes_of(pdk, "DECKS"))
        .unwrap_or_else(|e| panic!("{pdk}'s decks don't decode: {e}"));
    assert_eq!(decks.pdk, pdk);
    let judge = DrcJudgeConfig::decode_from_slice(&bytes_of(pdk, "JUDGE"))
        .unwrap_or_else(|e| panic!("{pdk}'s judge configuration doesn't decode: {e}"));
    (decks, judge)
}

#[test]
fn every_deck_answer_is_one_that_the_package_runs() {
    for pdk in pdks() {
        let (decks, judge) = files(&pdk);
        assert_eq!(unanswered(&decks, &judge), Vec::<String>::new(), "{pdk}");
    }
}

#[test]
fn what_is_unanswered_is_named() {
    let (decks, mut judge) = files("gf180mcuD");
    let first = judge.hazards[0].clone();
    let mut other = first.clone();
    other.key = "other".to_string();
    judge.hazards.push(other);
    assert_eq!(
        unanswered(&decks, &judge),
        vec![format!(
            "other: claims {} of its deck, as {} does",
            {
                let mut rules: Vec<&str> = first
                    .deck
                    .as_option()
                    .expect("a deck")
                    .rules
                    .iter()
                    .map(String::as_str)
                    .collect();
                rules.sort_unstable();
                rules.dedup();
                rules.join(", ")
            },
            first.key
        )]
    );
    let mut bare = files("gf180mcuD").1;
    bare.hazards[0].deck.get_or_insert_default().rules.clear();
    assert_eq!(
        unanswered(&decks, &bare),
        vec![format!(
            "{}: a deck without the rules that report it",
            bare.hazards[0].key
        )]
    );
}

#[test]
fn the_deck_keys_are_the_hazards_that_decks_answer() {
    for pdk in pdks() {
        let (_, judge) = files(&pdk);
        let list = PdkList::decode_from_slice(&bytes_of(&pdk, "LIST"))
            .unwrap_or_else(|e| panic!("{pdk}'s list doesn't decode: {e}"));
        let mut keys: Vec<&str> = list
            .checks
            .iter()
            .filter(|entry| {
                entry.key != "drc"
                    && matches!(
                        &entry.kind,
                        Some(CheckKind::Tool(tool))
                            if tool.shape.as_known() == Some(CheckToolShape::CHECK_TOOL_SHAPE_DRC)
                    )
            })
            .map(|entry| entry.key.as_str())
            .collect();
        keys.sort_unstable();
        let mut found: Vec<&str> = decked(&judge).into_iter().map(|(name, _)| name).collect();
        found.sort_unstable();
        assert_eq!(
            found, keys,
            "the hazards that {pdk}'s DRC judge configuration answers by a deck must match \
             the DRC-tool entries of {pdk}'s PdkList other than `drc`"
        );
    }
}
