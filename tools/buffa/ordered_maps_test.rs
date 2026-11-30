// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! That ordered_user_rust_proto, user.proto's crate with `ordered_maps`,
//! holds its map as a BTreeMap and encodes its entries in their keys'
//! order, so that a message's bytes are the same in every run, and that
//! user_rust_proto, its default crate, decodes them.

use std::collections::BTreeMap;

use base_rust_proto::buffa_test::{Base, base};
use buffa::{Message, MessageField};

fn base(value: i32) -> Base {
    Base {
        nested: MessageField::some(base::Nested {
            value: Some(value),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The keys of the map entries (field 5) in `bytes`, a User, in their
/// order on the wire.
fn keys(bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = bytes;
    while let Some((&tag, after)) = rest.split_first() {
        // Every field of these messages is short: a one-byte tag and a
        // one-byte length.
        let (&length, after) = after.split_first().expect("a length");
        let (entry, after) = after.split_at(usize::from(length));
        if tag == (5 << 3) | 2 {
            // The entry's key, field 1, comes first.
            let key_length = usize::from(entry[1]);
            found.push(String::from_utf8(entry[2..2 + key_length].to_vec()).expect("a key"));
        }
        rest = after;
    }
    found
}

#[test]
fn a_map_encodes_in_its_keys_order() {
    let names = ["kilo", "alpha", "zulu", "echo", "bravo", "mike", "delta"];
    let by_name: BTreeMap<String, Base> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.to_string(), base(i32::try_from(index).expect("small"))))
        .collect();
    let user = ordered_user_rust_proto::buffa_test::User {
        by_name,
        ..Default::default()
    };
    let bytes = user.encode_to_vec();
    let mut sorted = names.map(String::from).to_vec();
    sorted.sort();
    assert_eq!(keys(&bytes), sorted);
    let decoded =
        user_rust_proto::buffa_test::User::decode_from_slice(&bytes).expect("the user decodes");
    assert_eq!(decoded.by_name.len(), names.len());
    assert_eq!(decoded.by_name["zulu"], base(2));
}
