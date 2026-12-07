// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What Ledare's judging reads of a PDK's check runs' configurations, in
//! place of the catalogue that step 2's 2.18 removed (proposals/done/
//! pdk_packages.md, "Step 2's toolbox split", "What 2.18 gives a home
//! first"): the decks that the DRC package runs, by their kinds, and which of
//! a deck's rules report a hazard under its own key, of the DRC tool's judge
//! configuration (`ledare.DrcJudgeConfig`); and each hazard that the sign-off
//! program checks, of its tool's configuration (`ledare.SignoffToolConfig`),
//! with whether the PDK answers it and the source of its answer. A judge's
//! crate, which the sign-off test's judge, the tests' answers program and the
//! sign-off table link, and no report's program.

use judge_config_rust_proto::ledare::DrcJudgeConfig;
use pdk_rust_proto::ledare::DeckRules;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

#[cfg(test)]
#[path = "configs_tests.rs"]
mod tests;

/// `DrcDeck.Deck`'s values (`ledare/signoff/drc/drc_report.proto`).
pub const MAGIC_DRC: i32 = 1;
pub const KLAYOUT_DRC: i32 = 2;
pub const MAGIC_ANTENNA: i32 = 3;
pub const OWN: i32 = 4;

/// The package's deck IDs that a hazard's deck may be, by the deck.
pub const DECKS: [(i32, &str); 4] = [
    (MAGIC_DRC, "magic_drc"),
    (KLAYOUT_DRC, "klayout_drc"),
    (MAGIC_ANTENNA, "magic_antenna"),
    (OWN, "own"),
];

/// The `DrcDeck.Deck` value for a DRC deck ID (`DeckRules.id` / `drc.Deck.id`).
pub fn deck_kind(id: &str) -> Option<i32> {
    DECKS
        .iter()
        .find(|(_, name)| *name == id)
        .map(|(kind, _)| *kind)
}

/// The DRC deck ID (`DeckRules.id` / `drc.Deck.id`) for a `DrcDeck.Deck` value.
pub fn deck_id(kind: i32) -> Option<&'static str> {
    DECKS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, name)| *name)
}

/// The decks of one hazard, every violation of which is the hazard's, so
/// that a judge configuration names none of their rules: Magic's antenna
/// check, which describes its rules by plane, without names.
pub const WHOLE: [i32; 1] = [MAGIC_ANTENNA];

/// The decks whose rules have no names in their reports (`DrcRule.name`),
/// only descriptions, so that no judge configuration can name the rules that
/// report its hazard, nor a test check them: Magic's DRC, until its rules
/// carry names.
pub const UNNAMED: [i32; 1] = [MAGIC_DRC];

/// The hazards that the DRC tool's judge configuration answers by a deck,
/// by their keys, in its order, with the deck and its rules.
pub fn decked(judge: &DrcJudgeConfig) -> Vec<(&str, DeckRules)> {
    judge
        .hazards
        .iter()
        .map(|hazard| {
            (
                hazard.key.as_str(),
                hazard.deck.as_option().cloned().unwrap_or_default(),
            )
        })
        .collect()
}

/// The source and basis of the hazard `key` that the DRC tool's judge
/// configuration answers by a deck: its source, "" where it gives none, and
/// whether it states a guideline; None of a key that it doesn't answer.
pub fn deck_source<'a>(judge: &'a DrcJudgeConfig, key: &str) -> Option<(&'a str, bool)> {
    judge
        .hazards
        .iter()
        .find(|hazard| hazard.key == key)
        .map(|hazard| (hazard.source.as_str(), hazard.guideline))
}

/// Whether `answer` claims for its hazard the rule named `rule`
/// (`DrcRule.name`), of a deck of `kind` that ran (`DrcDeck.kind`): a rule
/// that it names of the deck that it names, or any of a deck of the hazard
/// alone (`WHOLE`).
pub fn claims(answer: &DeckRules, kind: i32, rule: &str) -> bool {
    deck_id(kind) == Some(answer.id.as_str())
        && (WHOLE.contains(&kind) || answer.rules.iter().any(|r| r == rule))
}

/// A hazard of the sign-off tool's configuration as its readers read it:
/// whether the PDK answers it, by its figures or as unchecked, the source of
/// its answer, "" where it gives none, and whether that source states a
/// guideline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered<'a> {
    pub answered: bool,
    pub source: &'a str,
    pub guideline: bool,
}

/// What the readers read of a hazard's message: whether its `answer` is
/// set, its `source` and its `guideline`.
macro_rules! answered {
    ($field:expr) => {
        $field.as_option().map(|hazard| Answered {
            answered: hazard.answer.is_some(),
            source: hazard.source.as_str(),
            guideline: hazard.guideline,
        })
    };
}

/// Each hazard that the sign-off program checks, by its key, in the sign-off
/// tool's configuration's order, which is the order of the hazards in the
/// sign-off report, with what the configuration answers of it, None where
/// it leaves it unset.
pub fn signoff_hazards(config: &SignoffToolConfig) -> [(&'static str, Option<Answered<'_>>); 14] {
    [
        ("tap_distance", answered!(config.tap_distance)),
        ("well_bias", answered!(config.well_bias)),
        ("tap_contacts", answered!(config.tap_contacts)),
        ("contact_coverage", answered!(config.contact_coverage)),
        ("redundant_cuts", answered!(config.redundant_cuts)),
        ("matched_cuts", answered!(config.matched_cuts)),
        ("device_sizes", answered!(config.device_sizes)),
        ("mos_capacitor_area", answered!(config.mos_capacitor_area)),
        (
            "speed_critical_fanout",
            answered!(config.speed_critical_fanout),
        ),
        ("butted_taps", answered!(config.butted_taps)),
        ("guard_rings", answered!(config.guard_rings)),
        (
            "routing_over_resistors",
            answered!(config.routing_over_resistors),
        ),
        ("u_shaped_diffusion", answered!(config.u_shaped_diffusion)),
        ("source_tap_distance", answered!(config.source_tap_distance)),
    ]
}

/// What the sign-off tool's configuration answers of the hazard `key`, None
/// of one that it leaves unset or that the sign-off program doesn't check.
pub fn signoff_answer<'a>(config: &'a SignoffToolConfig, key: &str) -> Option<Answered<'a>> {
    signoff_hazards(config)
        .into_iter()
        .find(|(hazard, _)| *hazard == key)
        .and_then(|(_, answered)| answered)
}
