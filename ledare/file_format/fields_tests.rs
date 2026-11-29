// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `fields` on file_format_test.proto's messages: each kind of field,
//! the defaults as written, and the fields that are required by their own
//! features, by their file's or their messages', and by proto2's label.

use buffa_descriptor::generated::descriptor::feature_set::FieldPresence;
use buffa_descriptor::generated::descriptor::{FeatureSet, FileDescriptorSet};
use buffa_descriptor::{ScalarType, SingularKind};

use super::*;

fn pool() -> DescriptorPool {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FILE_FORMAT_TEST_DESCRIPTORS").expect("FILE_FORMAT_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap()
}

/// Each field of `full_name` of `pool`: its name, number, whether it is
/// required and its default.
fn summary(pool: &DescriptorPool, full_name: &str) -> Vec<(String, u32, bool, Option<String>)> {
    fields(pool, full_name)
        .expect("the message")
        .into_iter()
        .map(|field| (field.name, field.number, field.required, field.default))
        .collect()
}

fn row(
    name: &str,
    number: u32,
    required: bool,
    default: Option<&str>,
) -> (String, u32, bool, Option<String>) {
    (
        name.to_string(),
        number,
        required,
        default.map(str::to_string),
    )
}

/// The full name of the message that a field of `kind` holds.
fn message_of(pool: &DescriptorPool, kind: FieldKind) -> String {
    match kind {
        FieldKind::Singular(SingularKind::Message(index))
        | FieldKind::List(SingularKind::Message(index)) => {
            pool.message(index).full_name().to_string()
        }
        other => panic!("{other:?} holds no message"),
    }
}

#[test]
fn fields_are_listed_as_declared() {
    let pool = pool();
    assert_eq!(
        summary(&pool, "ledare.file_format_test.Fields"),
        [
            row("count", 2, false, Some("2")),
            row("doubled", 1, false, Some("true")),
            row("label", 3, false, Some("a b")),
            row("crossing", 4, false, Some("FOUR_TRACKS")),
            row("plain", 5, false, None),
            row("width", 6, false, None),
            row("gap", 7, true, None),
            row("fingers", 8, true, None),
            row("counts", 9, false, None),
            row("named", 10, false, None),
            row("inner", 11, false, None),
        ]
    );
}

#[test]
fn kinds_are_buffas() {
    let pool = pool();
    let fields = fields(&pool, "ledare.file_format_test.Fields").unwrap();
    let kind = |name: &str| fields.iter().find(|f| f.name == name).unwrap().kind;
    assert_eq!(
        kind("count"),
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Int32))
    );
    assert_eq!(
        kind("doubled"),
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Bool))
    );
    assert_eq!(
        kind("fingers"),
        FieldKind::Singular(SingularKind::Scalar(ScalarType::Uint32))
    );
    assert_eq!(
        kind("counts"),
        FieldKind::List(SingularKind::Scalar(ScalarType::Int32))
    );
    let FieldKind::Singular(SingularKind::Enum(crossing)) = kind("crossing") else {
        panic!("`crossing` is an enum");
    };
    assert_eq!(
        pool.enumeration(crossing).full_name(),
        "ledare.file_format_test.Fields.Crossing"
    );
    assert_eq!(message_of(&pool, kind("gap")), "ledare.Length");
    assert_eq!(
        message_of(&pool, kind("inner")),
        "ledare.file_format_test.Fields.Inner"
    );
    assert!(matches!(kind("named"), FieldKind::Map { .. }));
}

#[test]
fn a_nested_messages_fields_are_found_in_its_parents() {
    let pool = pool();
    assert_eq!(
        summary(&pool, "ledare.file_format_test.Fields.Inner"),
        [
            row("pitch", 1, true, None),
            row("ratio", 2, false, Some("1.5"))
        ]
    );
    assert_eq!(
        summary(&pool, "Unpackaged.Nested"),
        [row("count", 1, true, None)]
    );
}

#[test]
fn proto2s_required_label_is_required() {
    let pool = pool();
    assert_eq!(
        summary(&pool, "ledare.file_format_test.proto2.Legacy"),
        [
            row("count", 1, true, Some("5")),
            row("label", 2, false, Some("x")),
            row("next", 3, false, None),
        ]
    );
}

/// Sets the field presence of `features` to `presence`.
fn presence(features: &mut FeatureSet, presence: FieldPresence) {
    features.field_presence = Some(presence);
}

#[test]
fn presence_is_inherited_from_the_nearest_message_or_the_file() {
    let pool = pool();
    let mut file = pool
        .file_containing_symbol("ledare.file_format_test.Inherited")
        .unwrap()
        .clone();
    // The file makes every field required, but a field's own features
    // and the nearest message's.
    presence(
        file.options
            .get_or_insert_default()
            .features
            .get_or_insert_default(),
        FieldPresence::LEGACY_REQUIRED,
    );
    let inherited = file
        .message_type
        .iter_mut()
        .find(|m| m.name.as_deref() == Some("Inherited"))
        .unwrap();
    presence(
        inherited.field[1]
            .options
            .get_or_insert_default()
            .features
            .get_or_insert_default(),
        FieldPresence::EXPLICIT,
    );
    let nested = &mut inherited.nested_type[0];
    presence(
        nested
            .options
            .get_or_insert_default()
            .features
            .get_or_insert_default(),
        FieldPresence::EXPLICIT,
    );
    presence(
        nested.field[1]
            .options
            .get_or_insert_default()
            .features
            .get_or_insert_default(),
        FieldPresence::LEGACY_REQUIRED,
    );
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![file],
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        summary(&pool, "ledare.file_format_test.Inherited"),
        [
            row("from_file", 1, true, None),
            row("own", 2, false, None),
            row("nested", 3, true, None),
        ]
    );
    assert_eq!(
        summary(&pool, "ledare.file_format_test.Inherited.Nested"),
        [
            row("from_message", 1, false, None),
            row("own", 2, true, None)
        ]
    );
}

#[test]
fn a_message_that_the_pool_lacks_has_no_fields() {
    let pool = pool();
    assert_eq!(fields(&pool, "ledare.file_format_test.Missing"), None);
    assert_eq!(fields(&pool, "Fields"), None);
}
