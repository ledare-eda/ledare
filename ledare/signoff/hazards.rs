//! The hazards of a PDK's catalogue (`Signoff` in ledare/pdk/signoff.proto),
//! found from the catalogue's descriptor, not by a list of names, so that a
//! hazard added to the catalogue reaches every reader at once, as hazards.py
//! found them by Python's reflection (proposals/layout_in_rust.md, step 14a),
//! and those that the PDK answers as unchecked. A crate of its own, with a
//! binding of its own, `ledare.signoff._hazards`, so that the sign-off
//! report's crate (`signoff_report`), which an action's program links, and
//! the catalogue's judging (catalogue.py), which no action's program may
//! contain, read the hazards one way, and neither loads the other's code
//! (Decided 15). It compiles in the descriptors of signoff.proto and of
//! every file that it imports (BUILD.bazel's `signoff_descriptors`), which
//! hold no comments, so that only an edit of the catalogue's messages
//! reruns what links it.
//!
//! A catalogue's answers reach it as what the unchecked report reads of
//! each hazard (`Answer`), which hazards.py reads as the Python did, not
//! as the catalogue's bytes, whose other fields, as many guideline entries
//! as a PDK lists, no reader of them here reads.

use std::sync::LazyLock;

use buffa_descriptor::{DescriptorPool, FieldKind, MessageDescriptor, SingularKind};

static DESCRIPTORS: &[u8] = include_bytes!(env!("SIGNOFF_DESCRIPTORS"));

/// The catalogue's hazards, by their fields' names, in its order.
static HAZARDS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let pool = DescriptorPool::decode(DESCRIPTORS).expect("signoff.proto's descriptors decode");
    let catalogue = pool
        .message_by_name("ledare.Signoff")
        .expect("signoff.proto's descriptors hold ledare.Signoff");
    hazards_of(&pool, catalogue)
});

/// The message of a field of a single message, as Python's `message_type`
/// gives it of one that isn't repeated: a repeated field or a map is no
/// hazard (`every_hazard_is_a_single_message` holds that the catalogue has
/// none whose message has an `answer`, which hazards.py would have raised
/// on).
fn message_of(pool: &DescriptorPool, kind: FieldKind) -> Option<&MessageDescriptor> {
    match kind {
        FieldKind::Singular(SingularKind::Message(index)) => Some(pool.message(index)),
        _ => None,
    }
}

fn hazards_of(pool: &DescriptorPool, catalogue: &MessageDescriptor) -> Vec<String> {
    catalogue
        .fields()
        .iter()
        .filter(|field| {
            message_of(pool, field.kind())
                .is_some_and(|message| message.oneofs().iter().any(|o| o.name() == "answer"))
        })
        .map(|field| field.name().to_owned())
        .collect()
}

/// Each hazard of the catalogue, by its field's name, in the catalogue's
/// order. A hazard is a field whose message has an `answer`, so that
/// `left_out`, what the checks leave out, `matching`, the matching test's
/// figures, and `package_guidelines`, the package's guideline IDs that
/// Ledare's checks judge, which are none, aren't.
pub fn hazards() -> impl Iterator<Item = &'static str> {
    HAZARDS.iter().map(String::as_str)
}

/// What the unchecked report reads of a hazard's answer in a catalogue: the
/// hazard, the member of its `answer` that the catalogue sets, none where it
/// sets none or leaves the hazard out, and that member's reason where it is
/// `unchecked`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub hazard: String,
    pub member: Option<String>,
    pub reason: String,
}

/// Each hazard of `answers`, in their order, the catalogue's, that is
/// answered as unchecked, with its reason.
pub fn unchecked(answers: &[Answer]) -> impl Iterator<Item = (&str, &str)> {
    answers
        .iter()
        .filter(|answer| answer.member.as_deref() == Some("unchecked"))
        .map(|answer| (answer.hazard.as_str(), answer.reason.as_str()))
}

#[cfg(test)]
#[path = "hazards_tests.rs"]
mod tests;
