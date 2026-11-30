// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Every PDK's whole catalogue held to the crate `catalogue`'s judging
//! (catalogue.rs), each PDK's descriptor's answers with its sign-off file's,
//! as the build compiles them and signoff.py's `load` merges them, against
//! the decks that the DRC package runs on it (third_party/drc/<pdk>/decks.txtpb):
//!
//! - every hazard answered (`unanswered`): by a deck that the package runs
//!   and its rules, by figures with their source, or as unchecked with a
//!   reason, so that a new PDK answers every hazard, and a new hazard fails
//!   every PDK until each answers it (decisions/pdks_and_tools.md);
//! - what is unanswered named, of copies of gf180mcuD's whole catalogue,
//!   whose decks are KLayout's, each without what an answer needs;
//! - the keys of `CHECKS` (ledare/listing.bzl) that DRC's action runs but
//!   `drc`, which BUILD.bazel passes as `DECK_KEYS`, as Starlark can't read
//!   a descriptor: the hazards that the descriptors answer by a deck
//!   (`decked`), on every PDK, as the DRC test lists a hazard's rules under
//!   its key (decisions/verification.md).
//!
//! BUILD.bazel names each PDK (`PDKS`) and gives each one's files by their
//! paths in the runfiles, `<PDK>_DESCRIPTOR`, `<PDK>_SIGNOFF` and
//! `<PDK>_DECKS`, the PDK's name in capitals.

use buffa::Message;
use catalogue::{MAGIC_ANTENNA, MAGIC_DRC, decked, hazards, read, unanswered};
use decks_rust_proto::drc::Decks;
use pdk_rust_proto::ledare::{Pdk, tap_distance};
use signoff_rust_proto::ledare::{Signoff, hazard, well_bias};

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

/// `pdk`'s whole catalogue, as signoff.py's `load` gives it: its sign-off
/// file merged onto the descriptor's answers, as the descriptor's fields of
/// `DescriptorSignoff` are `Signoff`'s of the same numbers. `pdk_files_test`
/// (and `signoff.whole`) refuse a sign-off file that answers what the
/// descriptor does.
fn whole(pdk: &str) -> Signoff {
    let descriptor = Pdk::decode_from_slice(&bytes_of(pdk, "DESCRIPTOR"))
        .unwrap_or_else(|e| panic!("{pdk}'s descriptor doesn't decode: {e}"));
    assert_eq!(descriptor.name, pdk);
    let file = bytes_of(pdk, "SIGNOFF");
    let mut merged = descriptor
        .signoff
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    merged.extend_from_slice(&file);
    Signoff::decode_from_slice(&merged)
        .unwrap_or_else(|e| panic!("{pdk}'s catalogue doesn't decode: {e}"))
}

/// The decks that the DRC package runs on `pdk`.
fn decks(pdk: &str) -> Decks {
    let config = Decks::decode_from_slice(&bytes_of(pdk, "DECKS"))
        .unwrap_or_else(|e| panic!("{pdk}'s decks don't decode: {e}"));
    assert_eq!(config.pdk, pdk);
    config
}

/// What `answers`, a catalogue of `pdk`'s, leaves unanswered.
fn unanswered_of(pdk: &str, answers: &Signoff) -> Vec<String> {
    let read = read(&answers.encode_to_vec()).expect("a catalogue decodes");
    unanswered(&decks(pdk), &read).unwrap_or_else(|words| panic!("{pdk}: {words}"))
}

#[test]
fn every_hazard_is_answered() {
    for pdk in pdks() {
        assert_eq!(
            unanswered_of(&pdk, &whole(&pdk)),
            Vec::<String>::new(),
            "{pdk}"
        );
    }
}

/// The deck that `answer` answers by, which gf180mcuD's answers name.
fn deck_of(answer: &mut Option<hazard::Answer>) -> &mut pdk_rust_proto::ledare::DeckRules {
    match answer {
        Some(hazard::Answer::Deck(deck)) => deck,
        _ => panic!("gf180mcuD answers antenna by a deck"),
    }
}

#[test]
fn what_is_unanswered_is_named() {
    type Change = fn(&mut Signoff);
    let changes: [(Change, &[&str]); 10] = [
        (|s| s.aging = Default::default(), &["aging: unanswered"]),
        (
            |s| s.stress_migration.get_or_insert_default().answer = None,
            &["stress_migration: an empty answer"],
        ),
        (
            |s| match &mut s.stress_migration.get_or_insert_default().answer {
                Some(hazard::Answer::Unchecked(unchecked)) => unchecked.reason.clear(),
                _ => panic!("gf180mcuD leaves stress migration unchecked"),
            },
            &["stress_migration: unchecked without a reason"],
        ),
        (
            |s| s.resistor_currents.get_or_insert_default().source.clear(),
            &["resistor_currents: figures without their source"],
        ),
        (
            |s| s.tap_distance.get_or_insert_default().source.clear(),
            &["tap_distance: figures without their source"],
        ),
        (
            |s| {
                deck_of(&mut s.antenna.get_or_insert_default().answer)
                    .rules
                    .clear();
            },
            &["antenna: a deck without the rules that report it"],
        ),
        (
            |s| deck_of(&mut s.antenna.get_or_insert_default().answer).deck = MAGIC_DRC.into(),
            &[
                "antenna: a deck that the package doesn't run",
                "antenna: a deck whose rules have no names to answer by",
            ],
        ),
        (
            |s| deck_of(&mut s.antenna.get_or_insert_default().answer).deck = MAGIC_ANTENNA.into(),
            &[
                "antenna: a deck that the package doesn't run",
                "antenna: rules of a deck that checks it alone",
            ],
        ),
        (
            |s| {
                s.tap_distance.get_or_insert_default().answer =
                    Some(tap_distance::Answer::Limits(Box::default()));
            },
            &["tap_distance: empty figures"],
        ),
        // A rule that two answers claim, which the DRC test couldn't list
        // under one hazard's key.
        (
            |s| {
                let mut shared = deck_of(&mut s.antenna.get_or_insert_default().answer).clone();
                shared.rules.truncate(1);
                s.well_bias.get_or_insert_default().answer =
                    Some(well_bias::Answer::Deck(Box::new(shared)));
            },
            &["well_bias: claims ANT.1 of its deck, as antenna does"],
        ),
    ];
    let gf180mcud = whole("gf180mcuD");
    for (change, problems) in changes {
        let mut answers = gf180mcud.clone();
        change(&mut answers);
        assert_eq!(unanswered_of("gf180mcuD", &answers), problems);
    }
}

#[test]
fn the_deck_keys_are_the_hazards_that_decks_answer() {
    let given = given("DECK_KEYS");
    let mut keys: Vec<&str> = given.split(' ').filter(|key| !key.is_empty()).collect();
    keys.sort_unstable();
    for pdk in pdks() {
        let answers = read(&whole(&pdk).encode_to_vec()).expect("a catalogue decodes");
        let hazards: Vec<&str> = hazards(&answers)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        for key in &keys {
            assert!(hazards.contains(key), "{pdk}: {key} is no hazard");
        }
        let mut found: Vec<&str> = decked(&answers).into_iter().map(|(name, _)| name).collect();
        found.sort_unstable();
        assert_eq!(
            found, keys,
            "the hazards that {pdk} answers by a deck, and the keys of CHECKS marked `deck` but \
             drc: a key marked so is one that every PDK answers by a deck, and a hazard that a \
             deck answers has its key"
        );
    }
}
