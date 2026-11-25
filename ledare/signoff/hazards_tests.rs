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
