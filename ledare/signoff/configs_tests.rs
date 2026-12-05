// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::{EnumValue, MessageField};
use judge_config_rust_proto::ledare::{DeckHazard, DrcJudgeConfig};
use pdk_rust_proto::ledare::deck_rules::Deck;
use pdk_rust_proto::ledare::{DeckRules, Unchecked};
use signoff_rust_proto::ledare::{WellBias, well_bias};
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

use super::*;

fn antenna(deck: Deck, rules: &[&str]) -> DeckHazard {
    DeckHazard {
        key: "antenna".to_string(),
        deck: MessageField::some(DeckRules {
            deck: EnumValue::from(deck),
            rules: rules.iter().map(|rule| (*rule).to_string()).collect(),
            ..Default::default()
        }),
        source: "Table Ig".to_string(),
        ..Default::default()
    }
}

#[test]
fn a_judge_configuration_answers_its_hazards_by_their_decks() {
    let judge = DrcJudgeConfig {
        hazards: vec![antenna(Deck::KLAYOUT_DRC, &["ANT.1", "ANT.8"])],
        ..Default::default()
    };
    let found = decked(&judge);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "antenna");
    assert!(claims(&found[0].1, KLAYOUT_DRC, "ANT.8"));
    assert!(!claims(&found[0].1, KLAYOUT_DRC, "M1.1"));
    assert!(!claims(&found[0].1, OWN, "ANT.8"));
    assert_eq!(deck_source(&judge, "antenna"), Some(("Table Ig", false)));
    assert_eq!(deck_source(&judge, "drc"), None);
    let whole = antenna(Deck::MAGIC_ANTENNA, &[]);
    let deck = whole.deck.as_option().expect("a deck");
    assert!(claims(deck, MAGIC_ANTENNA, "any rule of the plane"));
}

#[test]
fn the_sign_off_tools_hazards_are_in_its_order_with_their_answers() {
    let config = SignoffToolConfig {
        well_bias: MessageField::some(WellBias {
            answer: Some(well_bias::Answer::Unchecked(Box::new(Unchecked {
                reason: "unpublished".to_string(),
                ..Default::default()
            }))),
            source: "LU.9".to_string(),
            guideline: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let found = signoff_hazards(&config);
    assert_eq!(found[0].0, "tap_distance");
    assert_eq!(found[13].0, "source_tap_distance");
    assert_eq!(found[0].1, None);
    assert_eq!(
        signoff_answer(&config, "well_bias"),
        Some(Answered {
            answered: true,
            source: "LU.9",
            guideline: true,
        })
    );
    assert_eq!(signoff_answer(&config, "aging"), None);
}
