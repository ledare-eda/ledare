// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of `parity::compare_bytes`, `parity::first_difference`, and
//! wire-byte difference reporting.

use std::collections::BTreeMap;

use buffa::{Message as _, MessageField};
use dut_rust_proto::ledare::dut::{BlockCase, BlockUnderTest, Coupling};
use quantity_rust_proto::ledare::Quantity;

use crate::{POOL, compare_bytes, first_difference};

fn dynamic(msg: &BlockUnderTest) -> buffa_descriptor::DynamicMessage {
    let index = POOL
        .message_index("ledare.dut.BlockUnderTest")
        .expect("ledare.dut.BlockUnderTest");
    buffa_descriptor::DynamicMessage::decode_with_options(
        std::sync::Arc::clone(&POOL),
        index,
        &msg.encode_to_vec(),
        &build_decode::options(),
    )
    .expect("decode BlockUnderTest")
}

#[test]
fn equal_messages_match() {
    let a = BlockUnderTest {
        parameters: vec![1, 2],
        ..Default::default()
    };
    let b = BlockUnderTest {
        parameters: vec![1, 2],
        ..Default::default()
    };
    assert_eq!(
        first_difference(&POOL, &dynamic(&a), &dynamic(&b), ""),
        None
    );
    assert_eq!(
        compare_bytes("//pkg:pool", &a.encode_to_vec(), &b.encode_to_vec()),
        Ok(())
    );
}

#[test]
fn reports_scalar_and_presence_path() {
    let a = BlockUnderTest {
        parameters: vec![1],
        ..Default::default()
    };
    let b = BlockUnderTest {
        parameters: vec![2],
        ..Default::default()
    };
    let diff = first_difference(&POOL, &dynamic(&a), &dynamic(&b), "").expect("diff");
    assert!(diff.contains("parameters:"), "{diff}");

    let c = BlockUnderTest {
        area: MessageField::some(Quantity {
            value: Some(1.0),
            unit: Some("m^2".to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let d = BlockUnderTest::default();
    let diff2 = first_difference(&POOL, &dynamic(&c), &dynamic(&d), "").expect("diff");
    assert!(diff2.contains("area (presence):"), "{diff2}");
}

#[test]
fn distinguishes_negative_zero_float_bits() {
    let a = BlockUnderTest {
        area: MessageField::some(Quantity {
            value: Some(0.0),
            unit: Some("m^2".to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let b = BlockUnderTest {
        area: MessageField::some(Quantity {
            value: Some(-0.0),
            unit: Some("m^2".to_owned()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let diff = first_difference(&POOL, &dynamic(&a), &dynamic(&b), "").expect("diff");
    assert!(diff.contains("area.value:"), "{diff}");
    assert!(diff.contains("bits="), "{diff}");
}

#[test]
fn reports_nested_map_key_and_value_path() {
    let mut agg_a = BTreeMap::new();
    agg_a.insert(
        "clk".to_owned(),
        Quantity {
            value: Some(1e-15),
            unit: Some("F".to_owned()),
            ..Default::default()
        },
    );
    let mut coupling_a = BTreeMap::new();
    coupling_a.insert(
        "out".to_owned(),
        Coupling {
            aggressors: agg_a,
            ..Default::default()
        },
    );
    let a = BlockUnderTest {
        coupling: coupling_a,
        ..Default::default()
    };

    let mut agg_b = BTreeMap::new();
    agg_b.insert(
        "clk".to_owned(),
        Quantity {
            value: Some(2e-15),
            unit: Some("F".to_owned()),
            ..Default::default()
        },
    );
    let mut coupling_b = BTreeMap::new();
    coupling_b.insert(
        "out".to_owned(),
        Coupling {
            aggressors: agg_b,
            ..Default::default()
        },
    );
    let b = BlockUnderTest {
        coupling: coupling_b,
        ..Default::default()
    };

    let diff = first_difference(&POOL, &dynamic(&a), &dynamic(&b), "").expect("diff");
    assert!(
        diff.contains("coupling[\"out\"].aggressors[\"clk\"].value:"),
        "{diff}"
    );

    // Differing map keys report `(keys)`.
    let c = BlockUnderTest::default();
    let diff_keys = first_difference(&POOL, &dynamic(&a), &dynamic(&c), "").expect("diff");
    assert!(diff_keys.contains("coupling (keys):"), "{diff_keys}");
}

#[test]
fn reports_repeated_length_and_element_path() {
    let a = BlockUnderTest {
        cases: vec![BlockCase {
            name: "Determinism".to_owned(),
            test: "determinism".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let b = BlockUnderTest {
        cases: vec![BlockCase {
            name: "Places".to_owned(),
            test: "places".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let diff = first_difference(&POOL, &dynamic(&a), &dynamic(&b), "").expect("diff");
    assert!(diff.contains("cases[0].name:"), "{diff}");

    let c = BlockUnderTest::default();
    let diff_len = first_difference(&POOL, &dynamic(&a), &dynamic(&c), "").expect("diff");
    assert!(diff_len.contains("cases (len):"), "{diff_len}");
}

#[test]
fn reports_wire_byte_diff_when_decoded_messages_match() {
    // Field 3 (parameters) then field 4 (requirements) vs field 4 then field 3:
    // both decode identically, but wire bytes differ at offset 0.
    let a = BlockUnderTest {
        parameters: vec![1],
        ..Default::default()
    };
    let b = BlockUnderTest {
        requirements: vec![2],
        ..Default::default()
    };
    let mut ab = a.encode_to_vec();
    ab.extend_from_slice(&b.encode_to_vec());
    let mut ba = b.encode_to_vec();
    ba.extend_from_slice(&a.encode_to_vec());
    let err = compare_bytes("//pkg:pool", &ab, &ba).expect_err("wire bytes differ");
    assert!(
        err.contains("//pkg:pool: BlockUnderTest mismatch:"),
        "{err}"
    );
    assert!(
        err.contains("decoded messages match, but wire bytes differ at offset 0"),
        "{err}"
    );
}

#[test]
fn reports_the_window_of_a_late_change_in_a_long_bytes_field() {
    let mut bytes = vec![0u8; 100];
    let a = BlockUnderTest {
        parameters: bytes.clone(),
        ..Default::default()
    };
    bytes[90] = 7;
    let b = BlockUnderTest {
        parameters: bytes,
        ..Default::default()
    };
    let diff = first_difference(&POOL, &dynamic(&a), &dynamic(&b), "").expect("a difference");
    assert!(diff.starts_with("parameters: "), "{diff}");
    assert!(diff.contains("at offset 90"), "{diff}");
    assert!(diff.contains("07"), "{diff}");
}

#[test]
fn a_message_that_does_not_decode_is_not_said_to_match() {
    let a = BlockUnderTest {
        parameters: vec![1],
        ..Default::default()
    };
    let malformed = [0xff_u8, 0xff, 0xff];
    let report = compare_bytes("//pkg:pool", &a.encode_to_vec(), &malformed)
        .expect_err("different bytes fail");
    assert!(report.contains("failed to decode rust bytes"), "{report}");
    assert!(!report.contains("decoded messages match"), "{report}");
    assert!(report.contains("bytes differ at offset 0"), "{report}");
}
