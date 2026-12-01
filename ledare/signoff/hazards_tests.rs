// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The catalogue's hazards, from its descriptor, and the hazards that a
//! catalogue's answers leave unchecked. hazards_test.py holds the hazards
//! to Python's reflection, as hazards.py found them.

use super::*;

#[test]
fn hazards_are_the_fields_with_an_answer_in_the_catalogues_order() {
    let names: Vec<&str> = hazards().collect();
    assert_eq!(names[..3], ["antenna", "tap_distance", "well_bias"]);
    for left_out in ["left_out", "matching", "package_guidelines"] {
        assert!(!names.contains(&left_out), "{left_out} is no hazard");
    }
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "each hazard once");
}

/// No repeated field or map of the catalogue holds a message with an
/// `answer`, which hazards.py would have taken for a hazard and raised on,
/// and `message_of` leaves out.
#[test]
fn every_hazard_is_a_single_message() {
    let pool = DescriptorPool::decode(DESCRIPTORS).unwrap();
    for field in pool.message_by_name("ledare.Signoff").unwrap().fields() {
        let element = match field.kind() {
            FieldKind::List(SingularKind::Message(index)) => index,
            FieldKind::Map {
                value: SingularKind::Message(index),
                ..
            } => index,
            _ => continue,
        };
        let message = pool.message(element);
        assert!(
            message
                .oneofs()
                .iter()
                .all(|oneof| oneof.name() != "answer"),
            "{} is repeated",
            field.name()
        );
    }
}

fn answer(hazard: &str, member: Option<&str>, reason: &str) -> Answer {
    Answer {
        hazard: hazard.to_owned(),
        member: member.map(str::to_owned),
        reason: reason.to_owned(),
    }
}

#[test]
fn the_unchecked_hazards_with_their_reasons_in_their_order() {
    let answers = [
        answer("antenna", Some("deck"), ""),
        answer("voltages", Some("unchecked"), "not built"),
        answer("stress_migration", None, ""),
        answer("aging", Some("unchecked"), "toy publishes nothing"),
        answer("self_heating", Some("unchecked"), ""),
    ];
    assert_eq!(
        unchecked(&answers).collect::<Vec<_>>(),
        [
            ("voltages", "not built"),
            ("aging", "toy publishes nothing"),
            ("self_heating", ""),
        ]
    );
    assert_eq!(unchecked(&[]).count(), 0);
}

/// A length-delimited field's bytes: its tag, its length and `payload`.
fn field(number: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for mut value in [u64::from(number) << 3 | 2, payload.len() as u64] {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend_from_slice(payload);
    out
}

/// A catalogue whose bytes set the guard rings' answer twice, as protobuf
/// merges a message that its bytes give twice: the last member set, and of
/// two unchecked answers the last's reason; an unknown group among its
/// fields read past; a hazard set with no answer, or left out, none; bytes
/// not read whole, none read. Each field's place in the catalogue as
/// Python's descriptor's `index` gives it.
#[test]
fn a_hazard_s_answer_is_the_last_member_its_bytes_set() {
    let read = READ.iter().find(|r| r.name == "guard_rings").unwrap();
    let member = |name: &str| read.members.iter().find(|(_, n)| n == name).unwrap().0;
    let unchecked = |reason: &str| {
        let reason = field(read.reason.unwrap(), reason.as_bytes());
        field(read.number, &field(member("unchecked"), &reason))
    };
    let limits = field(read.number, &field(member("limits"), &[]));
    let of = |bytes: Vec<u8>| -> (Option<String>, String) {
        let answer = answered(&bytes)
            .unwrap()
            .into_iter()
            .find(|a| a.hazard == "guard_rings")
            .unwrap();
        (answer.member, answer.reason)
    };
    let group = [0xa3, 0x06, 0x08, 0x01, 0xa4, 0x06];
    assert_eq!(
        of([unchecked("a"), limits].concat()),
        (Some("limits".to_string()), String::new())
    );
    assert_eq!(
        of([unchecked("a"), group.to_vec(), unchecked("b")].concat()),
        (Some("unchecked".to_string()), "b".to_string())
    );
    assert_eq!(of(field(read.number, &[])), (None, String::new()));
    assert_eq!(of(Vec::new()), (None, String::new()));
    assert_eq!(answered(&group[..2]), None);
    assert_eq!(answered(&Vec::new()).unwrap().len(), hazards().count());
    assert_eq!(field_index("antenna"), Some(0));
    assert_eq!(field_index("tap_distance"), Some(1));
    assert_eq!(field_index("no such field"), None);
}

/// Every hazard's answer in the catalogue's order, the hazards' own; and a
/// field's place by its declaration, not its tag, of two whose tags run
/// out of that order (commit 2ff38a464).
#[test]
fn the_answers_and_the_places_are_in_the_catalogue_s_order() {
    let answers: Vec<String> = answered(&[])
        .unwrap()
        .into_iter()
        .map(|a| a.hazard)
        .collect();
    let names: Vec<&str> = hazards().collect();
    assert_eq!(answers, names);
    // preferred_resistor_currents = 18 is declared sixth, high_voltage_wells
    // = 6 ninth.
    assert_eq!(field_index("preferred_resistor_currents"), Some(5));
    assert_eq!(field_index("high_voltage_wells"), Some(8));
}

/// What `answered` reads as its fields stand and doesn't validate, each
/// refused by protobuf's decoder, which its callers decode the catalogue
/// with first: a field of number 0, a tag past protobuf's limit, a known
/// field of another wire type, an answer's message malformed, and a varint
/// whose tenth byte holds bits past 64.
#[test]
fn the_decoder_refuses_what_answered_does_not_validate() {
    use buffa::Message;
    use signoff_rust_proto::ledare::Signoff;
    let read = READ.iter().find(|r| r.name == "guard_rings").unwrap();
    let limits = read.members.iter().find(|(_, n)| n == "limits").unwrap().0;
    let tag = |number: u64, wire: u64| -> Vec<u8> {
        let mut out = Vec::new();
        let mut value = number << 3 | wire;
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
        out
    };
    let number = u64::from(read.number);
    let malformed: Vec<(&str, Vec<u8>)> = vec![
        ("field 0", [tag(0, 2), vec![0]].concat()),
        ("a tag past the limit", [tag(1 << 29, 2), vec![0]].concat()),
        (
            "a known field of another wire type",
            [tag(number, 0), vec![1]].concat(),
        ),
        (
            "an answer malformed",
            field(read.number, &field(limits, &[0x08, 0xff])),
        ),
        (
            "a varint past 64 bits",
            field(
                read.number,
                &[tag(4, 0), vec![0xff; 9], vec![0x02]].concat(),
            ),
        ),
    ];
    for (what, bytes) in malformed {
        assert!(Signoff::decode_from_slice(&bytes).is_err(), "{what}");
    }
}
