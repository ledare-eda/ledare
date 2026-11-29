// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `length_nm`: a length in nm or in µm, and each of its failures.

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;

use super::*;

fn pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FILE_FORMAT_TEST_DESCRIPTORS").expect("FILE_FORMAT_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

/// A `ledare.Length` of the wire bytes `bytes`.
fn length(bytes: &[u8]) -> DynamicMessage {
    let mut length = DynamicMessage::new_by_name(pool(), "ledare.Length").unwrap();
    length.merge(bytes).unwrap();
    length
}

/// A `ledare.Length` of `nm`.
fn nm(nm: i64) -> DynamicMessage {
    // Field 1, a varint, of `nm`'s two's complement.
    let mut bytes = vec![0x08];
    let mut value = nm as u64;
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            bytes.push(byte);
            break;
        }
        bytes.push(byte | 0x80);
    }
    length(&bytes)
}

/// A `ledare.Length` of `um`.
fn um(um: f64) -> DynamicMessage {
    // Field 2, a 64-bit double.
    let mut bytes = vec![0x11];
    bytes.extend_from_slice(&um.to_le_bytes());
    length(&bytes)
}

#[test]
fn a_length_in_nm_is_its_nm() {
    assert_eq!(length_nm(&nm(150)), Ok(150));
    assert_eq!(length_nm(&nm(-3)), Ok(-3));
    assert_eq!(length_nm(&nm(0)), Ok(0));
    assert_eq!(length_nm(&nm(i64::MAX)), Ok(i64::MAX));
}

#[test]
fn a_length_in_um_is_a_whole_number_of_nm() {
    assert_eq!(length_nm(&um(0.15)), Ok(150));
    assert_eq!(length_nm(&um(-1.005)), Ok(-1005));
    assert_eq!(length_nm(&um(2.0)), Ok(2000));
}

#[test]
fn a_length_with_no_value_fails() {
    assert_eq!(length_nm(&length(&[])), Err(LengthError::NoValue));
}

#[test]
fn a_length_that_is_not_finite_fails() {
    assert_eq!(
        length_nm(&um(f64::INFINITY)),
        Err(LengthError::NotFinite(f64::INFINITY))
    );
    assert!(matches!(
        length_nm(&um(f64::NAN)),
        Err(LengthError::NotFinite(value)) if value.is_nan()
    ));
}

#[test]
fn a_length_of_no_whole_number_of_nm_fails() {
    assert_eq!(length_nm(&um(0.0005)), Err(LengthError::NotWhole(0.0005)));
    assert_eq!(length_nm(&um(-1.2345)), Err(LengthError::NotWhole(-1.2345)));
}

#[test]
fn a_length_beyond_64_bits_fails() {
    // 2^63 nm, the least beyond.
    let beyond = 9_223_372_036_854_775.808;
    assert_eq!(
        length_nm(&um(beyond)),
        Err(LengthError::Beyond64Bits(beyond))
    );
    assert_eq!(length_nm(&um(1e30)), Err(LengthError::Beyond64Bits(1e30)));
    // -2^63 nm, the least of 64 bits, is no failure.
    assert_eq!(length_nm(&um(-beyond)), Ok(i64::MIN));
}
