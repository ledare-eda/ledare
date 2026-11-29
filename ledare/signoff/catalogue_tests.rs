// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The catalogue's judging held to catalogue.py's words, which the parity
//! probe held to base's; catalogue_test.py held the binding to them until
//! 16i-15i deleted both.

use buffa::Message;
use decks_rust_proto::drc::Deck;
use pdk_rust_proto::ledare::{TapDistance, TapDistances, TapRule, Unchecked, tap_distance};
use signoff_rust_proto::ledare::{Hazard, Signoff, hazard};

use super::*;

fn deck(kind: i32, rules: &[&str]) -> DeckRules {
    DeckRules {
        deck: kind.into(),
        rules: rules.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    }
}

fn by_deck(kind: i32, rules: &[&str]) -> Hazard {
    Hazard {
        answer: Some(hazard::Answer::Deck(Box::new(deck(kind, rules)))),
        ..Default::default()
    }
}

fn unchecked(reason: &str) -> Hazard {
    Hazard {
        answer: Some(hazard::Answer::Unchecked(Box::new(Unchecked {
            reason: reason.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A catalogue read as the binding reads it, from its bytes.
fn read_back(answers: &Signoff) -> DynamicMessage {
    read(&answers.encode_to_vec()).expect("a catalogue decodes")
}

fn config(ids: &[&str]) -> Decks {
    Decks {
        decks: ids
            .iter()
            .map(|id| Deck {
                id: id.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn the_hazards_are_the_catalogue_s_fields_with_an_answer() {
    let answers = read_back(&Signoff::default());
    let names: Vec<&str> = hazards(&answers).iter().map(|(name, _)| *name).collect();
    assert_eq!(names[..2], ["antenna", "tap_distance"]);
    assert!(!names.contains(&"matching"), "{names:?}");
    assert!(hazards(&answers).iter().all(|(_, answer)| answer.is_none()));
}

#[test]
fn decked_in_the_catalogue_s_order() {
    let answers = read_back(&Signoff {
        antenna: Some(by_deck(MAGIC_ANTENNA, &[])).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Deck(Box::new(deck(
                KLAYOUT_DRC,
                &["TAP.1"],
            )))),
            ..Default::default()
        })
        .into(),
        // Answered otherwise: as unchecked, and by figures.
        well_bias: Some(signoff_rust_proto::ledare::WellBias {
            answer: Some(signoff_rust_proto::ledare::well_bias::Answer::Unchecked(
                Box::new(Unchecked {
                    reason: "why".into(),
                    ..Default::default()
                }),
            )),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    });
    let found: Vec<(&str, i32, Vec<String>)> = decked(&answers)
        .into_iter()
        .map(|(name, d)| (name, d.deck.to_i32(), d.rules))
        .collect();
    assert_eq!(
        found,
        [
            ("antenna", MAGIC_ANTENNA, vec![]),
            ("tap_distance", KLAYOUT_DRC, vec!["TAP.1".to_string()]),
        ]
    );
}

#[test]
fn an_answer_claims_its_rules_of_its_deck() {
    let answer = deck(KLAYOUT_DRC, &["M1.1", "é"]);
    assert!(claims(&answer, KLAYOUT_DRC, "M1.1"));
    assert!(claims(&answer, KLAYOUT_DRC, "é"));
    assert!(!claims(&answer, KLAYOUT_DRC, "M1.2"));
    assert!(!claims(&answer, MAGIC_DRC, "M1.1"));
    // An answer of several rules claims each of them, and no other.
    let several = deck(KLAYOUT_DRC, &["A.1", "A.2", "A.3"]);
    for rule in ["A.1", "A.2", "A.3"] {
        assert!(claims(&several, KLAYOUT_DRC, rule));
    }
    assert!(!claims(&several, KLAYOUT_DRC, "A.4"));
    // Magic's answer claims none of KLayout's rules of its names.
    let magic = deck(MAGIC_DRC, &["A.1"]);
    assert!(claims(&magic, MAGIC_DRC, "A.1"));
    assert!(!claims(&magic, KLAYOUT_DRC, "A.1"));
    // A deck of the hazard alone claims every rule of its own kind.
    let whole = deck(MAGIC_ANTENNA, &[]);
    assert!(claims(&whole, MAGIC_ANTENNA, "anything"));
    assert!(!claims(&whole, KLAYOUT_DRC, "anything"));
}

#[test]
fn what_is_unanswered_is_named() {
    let answers = read_back(&Signoff {
        antenna: Some(by_deck(MAGIC_ANTENNA, &["x"])).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Limits(Box::default())),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    });
    let found = unanswered(&config(&["klayout_drc"]), &answers).unwrap();
    assert_eq!(
        found[..4],
        [
            "antenna: a deck that the package doesn't run",
            "antenna: rules of a deck that checks it alone",
            "tap_distance: empty figures",
            "tap_distance: figures without their source",
        ]
    );
    assert!(
        found[4..].iter().all(|line| line.ends_with(": unanswered")),
        "{found:?}"
    );
}

#[test]
fn each_answer_s_shortcomings() {
    let rules = TapDistances {
        rules: vec![TapRule::default()],
        ..Default::default()
    };
    let answers = read_back(&Signoff {
        antenna: Some(unchecked("")).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Limits(Box::new(rules))),
            source: "the manual".into(),
            ..Default::default()
        })
        .into(),
        well_bias: Some(Default::default()).into(),
        ..Default::default()
    });
    let found = unanswered(&config(&[]), &answers).unwrap();
    assert_eq!(
        found[..2],
        [
            "antenna: unchecked without a reason",
            "well_bias: an empty answer"
        ]
    );
}

#[test]
fn decks_that_claim_one_rule() {
    let answers = read_back(&Signoff {
        antenna: Some(by_deck(KLAYOUT_DRC, &["B", "A", "C"])).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Deck(Box::new(deck(
                KLAYOUT_DRC,
                &["C", "A"],
            )))),
            ..Default::default()
        })
        .into(),
        well_bias: Some(signoff_rust_proto::ledare::WellBias::default()).into(),
        ..Default::default()
    });
    let found = unanswered(&config(&["klayout_drc"]), &answers).unwrap();
    assert_eq!(
        found[0],
        "tap_distance: claims A, C of its deck, as antenna does"
    );
    // Of the decks of a hazard alone, every rule; and of another kind of
    // deck, none.
    let whole = read_back(&Signoff {
        antenna: Some(by_deck(MAGIC_ANTENNA, &[])).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Deck(Box::new(deck(
                MAGIC_ANTENNA,
                &[],
            )))),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    });
    assert_eq!(
        unanswered(&config(&["magic_antenna"]), &whole).unwrap()[0],
        "tap_distance: claims every rule of its deck, as antenna does"
    );
    let apart = read_back(&Signoff {
        antenna: Some(by_deck(MAGIC_DRC, &["A"])).into(),
        tap_distance: Some(TapDistance {
            answer: Some(tap_distance::Answer::Deck(Box::new(deck(
                KLAYOUT_DRC,
                &["A"],
            )))),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    });
    assert_eq!(
        unanswered(&config(&["magic_drc", "klayout_drc"]), &apart).unwrap()[0],
        "antenna: a deck whose rules have no names to answer by"
    );
}

#[test]
fn an_answer_s_last_member_and_a_deck_of_no_rules() {
    // Two members on the wire: the last is the answer, as protobuf merges
    // a oneof.
    let mut bytes = Signoff {
        antenna: Some(unchecked("why")).into(),
        ..Default::default()
    }
    .encode_to_vec();
    bytes.extend(
        Signoff {
            antenna: Some(by_deck(KLAYOUT_DRC, &[])).into(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let answers = read(&bytes).unwrap();
    assert_eq!(decked(&answers).len(), 1);
    assert_eq!(
        unanswered(&config(&["klayout_drc"]), &answers).unwrap()[0],
        "antenna: a deck without the rules that report it"
    );
    // A deck's kind that the package names no ID of.
    let unknown = read_back(&Signoff {
        antenna: Some(by_deck(7, &["A"])).into(),
        ..Default::default()
    });
    assert_eq!(
        unanswered(&config(&["klayout_drc"]), &unknown).unwrap()[0],
        "antenna: a deck that the package doesn't run"
    );
}

/// The shape that the judging reads the hazards by, so that a change of
/// the schema fails here rather than changing an answer: each hazard's
/// message has one oneof, its `answer`, and `Unchecked`'s only field is its
/// `reason`.
#[test]
fn the_hazards_shape() {
    let (pool, index) = &*POOL;
    for field in pool.message(*index).fields() {
        let Some(message) = message_of(field.kind()).map(|m| pool.message(m)) else {
            continue;
        };
        if message.oneofs().iter().any(|o| o.name() == "answer") {
            let oneofs: Vec<&str> = message.oneofs().iter().map(|o| o.name()).collect();
            assert_eq!(oneofs, ["answer"], "{}", field.name());
        }
    }
    let unchecked = pool.message(pool.message_index("ledare.Unchecked").expect("Unchecked"));
    let fields: Vec<&str> = unchecked.fields().iter().map(|f| f.name()).collect();
    assert_eq!(fields, ["reason"]);
}

/// A member of an answer that holds a scalar, which no hazard has, is
/// refused as the Python raised of it, `ListFields` of a float.
#[test]
fn a_scalar_member_is_refused() {
    let (pool, _) = &*POOL;
    let sizes = pool
        .message_index("ledare.MatchedSizes")
        .expect("MatchedSizes");
    let member = pool
        .message(sizes)
        .fields()
        .iter()
        .find(|f| f.name() == "least_multiple")
        .expect("least_multiple");
    let message = DynamicMessage::decode(Arc::clone(pool), sizes, &[9, 0, 0, 0, 0, 0, 0, 0, 64])
        .expect("MatchedSizes decodes");
    assert_eq!(
        figures_of(&message, member),
        Err("'float' object has no attribute 'ListFields'".to_string())
    );
}

/// The decks' kinds are pdk.proto's `DeckRules.Deck`, every one of them, so
/// that a kind added to the enum fails here until the catalogue knows it;
/// and of them, the decks of a hazard alone (`WHOLE`) and those without
/// named rules (`UNNAMED`) (catalogue_test.py held the Python's copy to the
/// enum until 16i-15i deleted the binding).
#[test]
fn the_decks_are_pdk_proto_s() {
    use buffa::Enumeration;
    use pdk_rust_proto::ledare::deck_rules::Deck as Kind;
    let kinds: Vec<(i32, &str)> = Kind::values()
        .iter()
        .map(|kind| (kind.to_i32(), kind.proto_name()))
        .collect();
    assert_eq!(
        kinds,
        [
            (0, "DECK_UNSPECIFIED"),
            (MAGIC_DRC, "MAGIC_DRC"),
            (KLAYOUT_DRC, "KLAYOUT_DRC"),
            (MAGIC_ANTENNA, "MAGIC_ANTENNA"),
            (OWN, "OWN"),
        ]
    );
    assert_eq!(
        DECKS,
        [
            (MAGIC_DRC, "magic_drc"),
            (KLAYOUT_DRC, "klayout_drc"),
            (MAGIC_ANTENNA, "magic_antenna"),
            (OWN, "own"),
        ]
    );
    assert_eq!(WHOLE, [MAGIC_ANTENNA]);
    assert_eq!(UNNAMED, [MAGIC_DRC]);
}

/// The hazards as the catalogue's descriptors name them, read from their
/// file set's own messages, not the pool that the crate reflects by: each
/// field of `ledare.Signoff`, in its order, whose message has a oneof
/// `answer`, as Python's protobuf reflected them for catalogue_test.py.
fn hazards_by_the_descriptors() -> Vec<String> {
    use buffa_descriptor::generated::descriptor::{DescriptorProto, FileDescriptorSet};
    fn named<'a>(
        prefix: &str,
        message: &'a DescriptorProto,
        out: &mut Vec<(String, &'a DescriptorProto)>,
    ) {
        let name = format!("{prefix}.{}", message.name.as_deref().unwrap_or(""));
        for nested in &message.nested_type {
            named(&name, nested, out);
        }
        out.push((name, message));
    }
    let set = FileDescriptorSet::decode_from_slice(DESCRIPTORS).expect("the descriptors decode");
    let mut messages = Vec::new();
    for file in &set.file {
        let package = format!(".{}", file.package.as_deref().unwrap_or(""));
        for message in &file.message_type {
            named(&package, message, &mut messages);
        }
    }
    let find = |name: &str| messages.iter().find(|(n, _)| n == name).map(|(_, m)| *m);
    let signoff = find(".ledare.Signoff").expect("the descriptors hold ledare.Signoff");
    signoff
        .field
        .iter()
        .filter(|field| {
            field.type_name.as_deref().and_then(find).is_some_and(|m| {
                m.oneof_decl
                    .iter()
                    .any(|o| o.name.as_deref() == Some("answer"))
            })
        })
        .map(|field| field.name.clone().unwrap_or_default())
        .collect()
}

/// Every hazard of the catalogue, in its order, unanswered by an empty
/// catalogue on no decks, whole, as the descriptors name them
/// (catalogue_test.py held the Python's to Python's reflection until
/// 16i-15i deleted the binding).
#[test]
fn every_hazard_unanswered_in_the_descriptors_order() {
    let named = hazards_by_the_descriptors();
    assert!(named.len() > 2, "{named:?}");
    let expected: Vec<String> = named
        .iter()
        .map(|name| format!("{name}: unanswered"))
        .collect();
    assert_eq!(
        unanswered(&Decks::default(), &read_back(&Signoff::default())).unwrap(),
        expected
    );
}
