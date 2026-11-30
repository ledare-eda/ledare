// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! That buffa reads sample.proto, of edition 2023, and a message of it
//! dynamically, as the Stick front end reads a block's parameters
//! (proposals/done/stick.md, "The protobuf library"), and through the code that
//! defs.bzl generates.
//!
//! Two of the answers pinned here are buffa's choices that the front end's
//! Schema works around, by reading the raw descriptor: a singular message
//! field marked `LEGACY_REQUIRED` has `Explicit` presence, and an unset scalar
//! reads zero, not its `[default = ...]`. An upgrade of buffa that changes
//! either fails here, and the Schema can then take buffa's answer.

use std::sync::Arc;

use buffa::Message;
use buffa::editions::FieldPresence;
use buffa_descriptor::generated::descriptor::FieldDescriptorProto;
use buffa_descriptor::generated::descriptor::feature_set;
use buffa_descriptor::{DescriptorPool, DynamicMessage, FieldDescriptor, ReflectMessage, ValueRef};
use sample_rust_proto::buffa_test::{Inner, Sample};

const DESCRIPTOR_SET: &[u8] = include_bytes!(env!("SAMPLE_DESCRIPTOR_SET"));

fn pool() -> Arc<DescriptorPool> {
    Arc::new(DescriptorPool::decode(DESCRIPTOR_SET).expect("the descriptor set decodes"))
}

fn field<'a>(message: &'a DynamicMessage, name: &str) -> &'a FieldDescriptor {
    message
        .message_descriptor()
        .field_by_name(name)
        .unwrap_or_else(|| panic!("Sample has no field {name}"))
}

/// The field's declaration in the raw descriptor, which the pool keeps.
fn raw_field<'a>(pool: &'a DescriptorPool, name: &str) -> &'a FieldDescriptorProto {
    let file = pool
        .file_containing_symbol("buffa_test.Sample")
        .expect("the pool has Sample's file");
    let sample = file
        .message_type
        .iter()
        .find(|message| message.name.as_deref() == Some("Sample"))
        .expect("the file declares Sample");
    sample
        .field
        .iter()
        .find(|field| field.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("Sample declares no field {name}"))
}

fn decode(bytes: &[u8]) -> DynamicMessage {
    let pool = pool();
    let index = pool
        .message_index("buffa_test.Sample")
        .expect("the pool has Sample");
    DynamicMessage::decode(pool, index, bytes).expect("the message decodes")
}

fn sample() -> Sample {
    Sample {
        required_inner: buffa::MessageField::some(Inner {
            value: Some(3),
            ..Default::default()
        }),
        name: Some("m1".to_string()),
        values: vec![4, 5],
        ..Default::default()
    }
}

#[test]
fn legacy_required_message_field_reads_explicit_presence() {
    let message = decode(&sample().encode_to_vec());
    assert_eq!(
        field(&message, "required_inner").presence(),
        FieldPresence::Explicit
    );
    // What the Schema reads instead: the feature as declared.
    let pool = pool();
    let declared = raw_field(&pool, "required_inner")
        .options
        .as_option()
        .and_then(|options| options.features.as_option())
        .and_then(|features| features.field_presence);
    assert_eq!(declared, Some(feature_set::FieldPresence::LEGACY_REQUIRED));
}

#[test]
fn unset_scalar_reads_zero_not_its_default() {
    let message = decode(&sample().encode_to_vec());
    let count = field(&message, "count");
    assert!(!message.has(count));
    assert!(matches!(message.get(count), ValueRef::I32(0)));
    // What the Schema reads instead: the default as declared.
    assert_eq!(
        raw_field(&pool(), "count").default_value.as_deref(),
        Some("7")
    );
}

#[test]
fn has_tells_set_from_unset() {
    let message = decode(&sample().encode_to_vec());
    assert!(message.has(field(&message, "required_inner")));
    assert!(!message.has(field(&message, "optional_inner")));
    assert!(message.has(field(&message, "name")));
    assert!(message.has(field(&message, "values")));

    // An explicit scalar set to zero is present.
    let zero = decode(
        &Sample {
            count: Some(0),
            ..sample()
        }
        .encode_to_vec(),
    );
    let count = field(&zero, "count");
    assert!(zero.has(count));
    assert!(matches!(zero.get(count), ValueRef::I32(0)));
}

#[test]
fn reads_nested_and_repeated_fields() {
    let message = decode(&sample().encode_to_vec());
    let ValueRef::Message(inner) = message.get(field(&message, "required_inner")) else {
        panic!("required_inner is not a message");
    };
    let value = inner
        .message_descriptor()
        .field_by_name("value")
        .expect("Inner has value");
    assert!(matches!(inner.get(value), ValueRef::I32(3)));

    let ValueRef::List(values) = message.get(field(&message, "values")) else {
        panic!("values is not a list");
    };
    assert_eq!(values.len(), 2);
    assert!(matches!(values.get(1), Some(ValueRef::I32(5))));
    assert!(matches!(
        message.get(field(&message, "name")),
        ValueRef::String("m1")
    ));
}

#[test]
fn writes_back_the_same_bytes() {
    let bytes = sample().encode_to_vec();
    assert_eq!(decode(&bytes).encode_to_vec(), bytes);
    assert_eq!(
        Sample::decode_from_slice(&bytes).expect("the generated type decodes"),
        sample()
    );
}
