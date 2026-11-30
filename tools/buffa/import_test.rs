// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! That user_rust_proto, the crate of user.proto, which imports base.proto of
//! another proto_library, holds base_rust_proto's types where user.proto
//! names base.proto's, and reads and writes a message through both crates,
//! as owned types and as views.

use base_rust_proto::buffa_test::{Base, Colour, base};
use buffa::{EnumValue, Message, MessageField, MessageView};
use user_rust_proto::buffa_test::__buffa::view::UserView;
use user_rust_proto::buffa_test::{User, user};

fn base(value: i32) -> Base {
    Base {
        nested: MessageField::some(base::Nested {
            value: Some(value),
            ..Default::default()
        }),
        kind: Some(EnumValue::from(base::Kind::KIND_ONE)),
        ..Default::default()
    }
}

fn user() -> User {
    User {
        base: MessageField::some(base(1)),
        nested: MessageField::some(base::Nested {
            value: Some(2),
            ..Default::default()
        }),
        kind: Some(EnumValue::from(base::Kind::KIND_ONE)),
        colours: vec![EnumValue::from(Colour::COLOUR_RED)],
        by_name: [("three".to_string(), base(3))].into_iter().collect(),
        choice: Some(user::Choice::One(Box::new(base(4)))),
        ..Default::default()
    }
}

#[test]
fn reads_the_imported_types_through_their_crate() {
    let bytes = user().encode_to_vec();
    let decoded = User::decode_from_slice(&bytes).expect("the user decodes");
    assert_eq!(decoded, user());
    // A field of the imported type is base_rust_proto's Base, which its own
    // crate encodes to the same bytes as a field of it.
    let inner: &Base = decoded.base.as_option().expect("the base is set");
    assert_eq!(inner.encode_to_vec(), base(1).encode_to_vec());
    assert_eq!(decoded.by_name["three"], base(3));
    let Some(user::Choice::One(one)) = &decoded.choice else {
        panic!("the choice is not one");
    };
    assert_eq!(**one, base(4));
}

#[test]
fn reads_the_imported_types_as_views() {
    let bytes = user().encode_to_vec();
    let view = UserView::decode_view(&bytes).expect("the view decodes");
    let nested = view
        .base
        .as_option()
        .and_then(|base| base.nested.as_option());
    assert_eq!(nested.and_then(|nested| nested.value), Some(1));
    assert_eq!(
        view.nested.as_option().and_then(|nested| nested.value),
        Some(2)
    );
    assert_eq!(view.to_owned_message(), Ok(user()));
}

#[test]
fn writes_back_the_same_bytes() {
    let bytes = user().encode_to_vec();
    let decoded = User::decode_from_slice(&bytes).expect("the user decodes");
    assert_eq!(decoded.encode_to_vec(), bytes);
}
