// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

//! Python's own hashes, as CPython 3.10 and 3.12 give them on a 64-bit
//! platform; geometry_test.py and cell_test.py hold the value types' hashes
//! to `hash` of their fields' tuples on many more.

use super::*;

#[test]
fn an_ints_hash_is_its_value_modulo_the_prime_with_its_sign() {
    for (value, expected) in [
        (0, 0),
        (1, 1),
        (-1, -2),
        (-2, -2),
        (123_456_789_012, 123_456_789_012),
        (-987_654_321_098, -987_654_321_098),
        (i64::MAX, 3),
        (i64::MIN, -4),
        ((1 << 61) - 1, 0),
        (1 << 61, 1),
        (-(1 << 61) + 1, 0),
        // -(2^61 mod the prime) is -1, which CPython makes -2.
        (-(1 << 61), -2),
    ] {
        assert_eq!(int(value), expected, "{value}");
    }
    assert_eq!((bool(false), bool(true)), (0, 1));
}

#[test]
fn a_tuples_hash_combines_its_items_hashes_and_its_length() {
    let hashed = |items: &[i64]| tuple(&items.iter().map(|&v| int(v)).collect::<Vec<_>>());
    for (items, expected) in [
        (&[][..], 5_740_354_900_026_072_187),
        (&[0, 0, 1, 1], 8_733_206_854_025_664_795),
        (&[-1], 8_078_679_518_589_016_365),
        (&[i64::MAX], -5_029_647_727_744_300_836),
        (&[i64::MIN], -7_584_273_899_265_469_182),
        (&[i64::MIN, i64::MAX, 5, -1], -7_610_260_823_153_049_808),
        (
            &[(1 << 61) - 1, 1 << 61, -(1 << 61) + 1],
            7_619_408_953_831_620_358,
        ),
        (
            &[-2, 123_456_789_012, -987_654_321_098, 7],
            -865_605_120_405_196_458,
        ),
    ] {
        assert_eq!(hashed(items), expected, "{items:?}");
    }
    assert_eq!(
        tuple(&[bool(true), bool(false)]),
        -5_164_621_852_614_943_976
    );
    assert_eq!(
        tuple(&[int(0), int(0), int(0), bool(false)]),
        -3_226_225_171_056_353_554
    );
}
