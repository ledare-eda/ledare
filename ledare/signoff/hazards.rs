// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The hazards of a PDK's catalogue (`Signoff` in ledare/pdk/signoff.proto),
//! found from the catalogue's descriptor, not by a list of names, so that a
//! hazard added to the catalogue reaches every reader at once, as hazards.py
//! found them by Python's reflection (proposals/done/layout_in_rust.md, step 14a),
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
    let pool = pool();
    hazards_of(&pool, catalogue(&pool))
});

/// The descriptors compiled in.
fn pool() -> DescriptorPool {
    DescriptorPool::decode_with_options(DESCRIPTORS, &build_decode::options())
        .expect("signoff.proto's descriptors decode")
}

fn catalogue(pool: &DescriptorPool) -> &MessageDescriptor {
    pool.message_by_name("ledare.Signoff")
        .expect("signoff.proto's descriptors hold ledare.Signoff")
}

/// What `answered` reads of each hazard: its name, its field's number, its
/// `answer`'s members by their fields' numbers, and the number of the
/// field of `unchecked`'s reason.
struct Read {
    name: String,
    number: u32,
    members: Vec<(u32, String)>,
    reason: Option<u32>,
}

static READ: LazyLock<Vec<Read>> = LazyLock::new(|| {
    let pool = pool();
    let catalogue = catalogue(&pool);
    catalogue
        .fields()
        .iter()
        .filter_map(|field| {
            let message = message_of(&pool, field.kind())?;
            let answer = message.oneofs().iter().position(|o| o.name() == "answer")?;
            let members: Vec<(u32, String)> = message
                .fields()
                .iter()
                .filter(|f| f.oneof_index().map(usize::from) == Some(answer))
                .map(|f| (f.number(), f.name().to_owned()))
                .collect();
            let reason = message
                .fields()
                .iter()
                .find(|f| f.name() == "unchecked")
                .and_then(|f| message_of(&pool, f.kind()))
                .and_then(|unchecked| unchecked.fields().iter().find(|f| f.name() == "reason"))
                .map(|f| f.number());
            Some(Read {
                name: field.name().to_owned(),
                number: field.number(),
                members,
                reason,
            })
        })
        .collect()
});

/// The catalogue's fields' names, in its order, by which its hazards are
/// sorted (program.rs's `record_estimated`, as main.py's sorted them by
/// `fields_by_name[...].index`).
static FIELDS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let pool = pool();
    catalogue(&pool)
        .fields()
        .iter()
        .map(|f| f.name().to_owned())
        .collect()
});

/// The place of the catalogue's field `name` among its fields, as Python's
/// descriptor's `index` gives it; None of a name that it hasn't.
pub fn field_index(name: &str) -> Option<usize> {
    FIELDS.iter().position(|field| field == name)
}

/// A message's fields as their bytes give them, each its number, its wire
/// type and its payload (a varint's or a fixed width's bytes, or a
/// length's), groups skipped whole; None where the bytes aren't read whole.
fn fields_of(bytes: &[u8]) -> Option<Vec<(u32, u64, &[u8])>> {
    fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let mut value = 0u64;
        for count in 0..10 {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7f) << (7 * count);
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    let mut found = Vec::new();
    let mut at = 0;
    let mut open: Vec<u64> = Vec::new();
    while at < bytes.len() {
        let tag = varint(bytes, &mut at)?;
        let (number, wire) = (tag >> 3, tag & 7);
        let start = at;
        let (from, end) = match wire {
            0 => {
                varint(bytes, &mut at)?;
                (start, at)
            }
            1 => (start, at.checked_add(8)?),
            2 => {
                let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
                (at, at.checked_add(length)?)
            }
            3 => {
                open.push(number);
                (at, at)
            }
            4 => {
                (open.pop() == Some(number)).then_some(())?;
                (at, at)
            }
            5 => (start, at.checked_add(4)?),
            _ => return None,
        };
        if end > bytes.len() {
            return None;
        }
        if open.is_empty() && wire != 3 && wire != 4 {
            found.push((u32::try_from(number).ok()?, wire, &bytes[from..end]));
        }
        at = end;
    }
    open.is_empty().then_some(found)
}

/// What the unchecked report reads of each hazard of `catalogue`, a
/// `Signoff`'s bytes as protobuf's serializer wrote them, in the
/// catalogue's order, as report.py's `answered` read them until step 15j.
///
/// The bytes must be a `Signoff` that a caller decoded and encoded again,
/// as the program does (`Filled::read`): this reads them as their fields
/// stand and validates none of what protobuf's decoder refuses, a field of
/// number 0 or past protobuf's limit, a known field of another wire type,
/// an answer's message malformed, or a varint whose tenth byte holds bits
/// past 64, each of which the decoder refuses first
/// (`the_decoder_refuses_what_answered_does_not_validate`). Of them: the member of its `answer`
/// that it sets, the last that its fields set, none where it sets none or
/// leaves the hazard out, and that member's reason where it is `unchecked`,
/// as protobuf merges a message's fields. None where the bytes aren't read
/// whole.
pub fn answered(catalogue: &[u8]) -> Option<Vec<Answer>> {
    let fields = fields_of(catalogue)?;
    READ.iter()
        .map(|read| {
            let mut member: Option<&str> = None;
            let mut reason = String::new();
            for (_, _, hazard) in fields
                .iter()
                .filter(|(number, wire, _)| *number == read.number && *wire == 2)
            {
                for (number, wire, payload) in fields_of(hazard)? {
                    let Some((_, name)) = read.members.iter().find(|(n, _)| *n == number) else {
                        continue;
                    };
                    if wire != 2 {
                        continue;
                    }
                    if member != Some(name.as_str()) {
                        reason.clear();
                    }
                    member = Some(name);
                    if name == "unchecked" {
                        for (field, kind, text) in fields_of(payload)? {
                            if Some(field) == read.reason && kind == 2 {
                                reason = String::from_utf8(text.to_vec()).ok()?;
                            }
                        }
                    }
                }
            }
            Some(Answer {
                hazard: read.name.clone(),
                member: member.map(str::to_owned),
                reason,
            })
        })
        .collect()
}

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
