// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hazards of a PDK's catalogue (`Signoff` in ledare/pdk/signoff.proto)
//! judged, as catalogue.py judged them (proposals/done/layout_in_rust.md, step
//! 16i): the hazards that the catalogue answers by a deck (`decked`), the
//! rules that an answer claims (`claims`), and what a catalogue leaves
//! unanswered (`unanswered`), which signoff/pdk_catalogues_test.rs holds
//! every PDK to. A judge's crate
//! (decisions/signoff.md, "No action's program contains a test's
//! judging code"), which the answers program links; its binding went with
//! catalogue.py, which gave it (16i-15i).
//!
//! The hazards are found by reflection on the catalogue's descriptor, as
//! the crate `signoff_hazards` finds them, not by a list of names, so that
//! a hazard added to the catalogue reaches the judging at once: a hazard is
//! a field of `Signoff` whose message has an `answer`. The crate compiles
//! in the same descriptors (BUILD.bazel's `signoff_descriptors`), and reads
//! a catalogue's bytes as a `DynamicMessage` of them, by protobuf's own
//! rules of presence and of a oneof's last member, as Python's message read
//! them.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value};
use buffa_descriptor::{
    DescriptorPool, FieldDescriptor, FieldKind, MessageIndex, ScalarType, SingularKind,
};
use decks_rust_proto::drc::Decks;
use pdk_rust_proto::ledare::DeckRules;

#[cfg(test)]
#[path = "catalogue_tests.rs"]
mod tests;

static DESCRIPTORS: &[u8] = include_bytes!(env!("SIGNOFF_DESCRIPTORS"));

/// The descriptors compiled in, and the catalogue's message among them.
static POOL: LazyLock<(Arc<DescriptorPool>, MessageIndex)> = LazyLock::new(|| {
    let pool = DescriptorPool::decode_with_options(DESCRIPTORS, &build_decode::options())
        .expect("signoff.proto's descriptors decode");
    let catalogue = pool
        .message_index("ledare.Signoff")
        .expect("signoff.proto's descriptors hold ledare.Signoff");
    (Arc::new(pool), catalogue)
});

/// `DeckRules.Deck`'s values (pdk.proto).
pub const MAGIC_DRC: i32 = 1;
pub const KLAYOUT_DRC: i32 = 2;
pub const MAGIC_ANTENNA: i32 = 3;
pub const OWN: i32 = 4;

/// The package's deck IDs that a hazard's answer may name, by the deck.
pub const DECKS: [(i32, &str); 4] = [
    (MAGIC_DRC, "magic_drc"),
    (KLAYOUT_DRC, "klayout_drc"),
    (MAGIC_ANTENNA, "magic_antenna"),
    (OWN, "own"),
];

/// The decks of one hazard, every violation of which is the hazard's, so
/// that an answer names none of their rules: Magic's antenna check, which
/// describes its rules by plane, without names.
pub const WHOLE: [i32; 1] = [MAGIC_ANTENNA];

/// The decks whose rules have no names in their reports (`DrcRule.name`),
/// only descriptions, so that no answer can name the rules that report its
/// hazard, nor a test check them: Magic's DRC, until its rules carry names.
pub const UNNAMED: [i32; 1] = [MAGIC_DRC];

/// A catalogue's bytes read by its descriptor; None where they don't
/// decode.
pub fn read(catalogue: &[u8]) -> Option<DynamicMessage> {
    let (pool, index) = &*POOL;
    DynamicMessage::decode_with_options(
        Arc::clone(pool),
        *index,
        catalogue,
        &build_decode::options(),
    )
    .ok()
}

/// The message that a single field of messages holds, as Python's
/// `message_type` gives it of one that isn't repeated.
fn message_of(kind: FieldKind) -> Option<MessageIndex> {
    match kind {
        FieldKind::Singular(SingularKind::Message(index)) => Some(index),
        _ => None,
    }
}

/// A hazard's answer: the member of its `answer` that the catalogue sets,
/// its field, and the hazard's message.
pub struct Answer<'a> {
    pub member: Option<&'a FieldDescriptor>,
    pub hazard: &'a DynamicMessage,
}

/// Each hazard of `catalogue`, by its field's name, in the catalogue's
/// order, with its answer, or None where the catalogue leaves it unset
/// (`hazards`, hazards.py's).
pub fn hazards(catalogue: &DynamicMessage) -> Vec<(&str, Option<Answer<'_>>)> {
    let (pool, index) = &*POOL;
    pool.message(*index)
        .fields()
        .iter()
        .filter_map(|field| {
            let message = pool.message(message_of(field.kind())?);
            let answer = message.oneofs().iter().find(|o| o.name() == "answer")?;
            let found = match catalogue.field_by_number(field.number()) {
                Some(Value::Message(hazard)) => Some(Answer {
                    member: hazard.which_oneof(answer),
                    hazard,
                }),
                _ => None,
            };
            Some((field.name(), found))
        })
        .collect()
}

/// A string field of `message` by its name, "" where it is unset.
fn text_of<'a>(message: &'a DynamicMessage, name: &str) -> &'a str {
    let (pool, _) = &*POOL;
    let descriptor = pool.message(message.message_index());
    match descriptor
        .fields()
        .iter()
        .find(|f| f.name() == name)
        .and_then(|f| message.field_by_number(f.number()))
    {
        Some(Value::String(text)) => text,
        _ => "",
    }
}

/// The message of the member `member` of `hazard`, if it is one.
fn member_message<'a>(
    hazard: &'a DynamicMessage,
    member: &FieldDescriptor,
) -> Option<&'a DynamicMessage> {
    match hazard.field_by_number(member.number()) {
        Some(Value::Message(message)) => Some(message),
        _ => None,
    }
}

/// A hazard's source, "" where it is unset, and whether it is a guideline,
/// of its answer's message (`answer.source`, `answer.guideline`).
pub fn source_of<'a>(answer: &Answer<'a>) -> (&'a str, bool) {
    let (pool, _) = &*POOL;
    let descriptor = pool.message(answer.hazard.message_index());
    let guideline = descriptor
        .fields()
        .iter()
        .find(|f| f.name() == "guideline")
        .and_then(|f| answer.hazard.field_by_number(f.number()));
    (
        text_of(answer.hazard, "source"),
        matches!(guideline, Some(Value::Bool(true))),
    )
}

/// The hazards that `catalogue` answers by a deck, by their fields' names,
/// in the catalogue's order, with the deck and its rules (`decked`).
pub fn decked(catalogue: &DynamicMessage) -> Vec<(&str, DeckRules)> {
    hazards(catalogue)
        .into_iter()
        .filter_map(|(name, answer)| {
            let answer = answer?;
            let member = answer.member.filter(|m| m.name() == "deck")?;
            let deck = member_message(answer.hazard, member)?
                .to_message::<DeckRules>()
                .unwrap_or_default();
            Some((name, deck))
        })
        .collect()
}

/// Whether `answer` claims for its hazard the rule named `rule`
/// (`DrcRule.name`), of a deck of `kind` that ran (`DrcDeck.kind`):
/// a rule that it names of the deck that it names, or any of a deck of the
/// hazard alone (`WHOLE`) (`claims`).
pub fn claims(answer: &DeckRules, kind: i32, rule: &str) -> bool {
    kind == answer.deck.to_i32()
        && (WHOLE.contains(&kind) || answer.rules.iter().any(|r| r == rule))
}

/// Whether `message` sets any field, as Python's `ListFields` lists them.
fn sets_any(message: &DynamicMessage) -> bool {
    let mut any = false;
    message.for_each_set(&mut |_, _| any = true);
    any
}

/// Whether the figures of `hazard`'s member `member` set any field, as
/// `getattr(hazard, answer).ListFields()` lists them: an AttributeError's
/// words of a member that holds a scalar, which has no `ListFields`, as
/// Python raised them, of the scalar's type.
fn figures_of(hazard: &DynamicMessage, member: &FieldDescriptor) -> Result<bool, String> {
    let scalar = match member.kind() {
        FieldKind::Singular(SingularKind::Message(_)) => {
            return Ok(member_message(hazard, member).is_some_and(sets_any));
        }
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Double | ScalarType::Float)) => {
            "float"
        }
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Bool)) => "bool",
        FieldKind::Singular(SingularKind::Scalar(ScalarType::String)) => "str",
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Bytes)) => "bytes",
        // An int's and an enum's; a oneof's member is never repeated.
        _ => "int",
    };
    Err(format!("'{scalar}' object has no attribute 'ListFields'"))
}

/// What `catalogue`, the whole catalogue of `config`'s PDK, leaves
/// unanswered, a line per hazard (`unanswered`): rules of a deck that two
/// answers claim; a hazard unset or with an empty answer; figures that are
/// empty or without their source; a deck that the package doesn't run, or
/// without the rules that report the hazard, or with rules where the deck
/// is the hazard's alone (`WHOLE`), or whose rules have no names to answer
/// by (`UNNAMED`); an unchecked hazard without a reason.
pub fn unanswered(config: &Decks, catalogue: &DynamicMessage) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let mut answered: Vec<(&str, DeckRules)> = Vec::new();
    for (name, answer) in decked(catalogue) {
        for (other, earlier) in &answered {
            if answer.deck.to_i32() != earlier.deck.to_i32() {
                continue;
            }
            let shared: Vec<&str> = if WHOLE.contains(&answer.deck.to_i32()) {
                vec!["every rule"]
            } else {
                let earlier: HashSet<&str> = earlier.rules.iter().map(String::as_str).collect();
                let mut shared: Vec<&str> = answer
                    .rules
                    .iter()
                    .map(String::as_str)
                    .filter(|rule| earlier.contains(rule))
                    .collect();
                shared.sort_unstable();
                shared.dedup();
                shared
            };
            if !shared.is_empty() {
                found.push(format!(
                    "{name}: claims {} of its deck, as {other} does",
                    shared.join(", ")
                ));
            }
        }
        answered.push((name, answer));
    }
    let runs: HashSet<&str> = config.decks.iter().map(|deck| deck.id.as_str()).collect();
    for (name, answer) in hazards(catalogue) {
        let Some(answer) = answer else {
            found.push(format!("{name}: unanswered"));
            continue;
        };
        let Some(member) = answer.member else {
            found.push(format!("{name}: an empty answer"));
            continue;
        };
        let message = member_message(answer.hazard, member);
        match member.name() {
            "unchecked" => {
                if message.is_none_or(|m| text_of(m, "reason").is_empty()) {
                    found.push(format!("{name}: unchecked without a reason"));
                }
            }
            "deck" => {
                let deck = message
                    .and_then(|m| m.to_message::<DeckRules>().ok())
                    .unwrap_or_default();
                let kind = deck.deck.to_i32();
                let id = DECKS.iter().find(|(d, _)| *d == kind).map(|(_, id)| *id);
                if id.is_none_or(|id| !runs.contains(id)) {
                    found.push(format!("{name}: a deck that the package doesn't run"));
                }
                if WHOLE.contains(&kind) {
                    if !deck.rules.is_empty() {
                        found.push(format!("{name}: rules of a deck that checks it alone"));
                    }
                } else if UNNAMED.contains(&kind) {
                    found.push(format!(
                        "{name}: a deck whose rules have no names to answer by"
                    ));
                } else if deck.rules.is_empty() {
                    found.push(format!("{name}: a deck without the rules that report it"));
                }
            }
            _ => {
                if !figures_of(answer.hazard, member)? {
                    found.push(format!("{name}: empty figures"));
                }
                if text_of(answer.hazard, "source").is_empty() {
                    found.push(format!("{name}: figures without their source"));
                }
            }
        }
    }
    Ok(found)
}
