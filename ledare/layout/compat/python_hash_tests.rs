//! Python's own hashes, as CPython 3.10 and 3.12 give them on a 64-bit
//! platform; geometry_test.py and cell_test.py hold the value types' hashes
//! to `hash` of their fields' tuples on many more. And the order in which
//! a set iterates, as the hermetic interpreter's sets did; rows'
//! placement_extension_test holds it to them on many more.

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

/// `set_order` of ints, each by its hash.
fn ints(values: &[i64]) -> Vec<i64> {
    set_order(values.iter().map(|&v| (int(v), v)))
}

#[test]
fn a_set_iterates_as_the_interpreters_did() {
    // The interpreter's set of 0, 2 and 8, added in that order, as an index
    // of connectivity.py's gave its candidates: 8 probes past 0's slot to
    // the next, before 2's (!1180's review).
    assert_eq!(ints(&[0, 2, 8]), [0, 8, 2]);
    // One added twice is held once, at its first place.
    assert_eq!(ints(&[3, 1, 3]), [1, 3]);
    // Each as the hermetic interpreter's set of them, added in order,
    // iterated: probes past a table's end, -1's hash, hashes about the
    // prime, and tables grown.
    for (given, expected) in [
        (vec![5, 13, 21], vec![13, 21, 5]),
        (vec![3, 3, -1, -2], vec![3, -1, -2]),
        (
            (1..=40).rev().step_by(3).collect(),
            vec![1, 34, 4, 37, 7, 40, 10, 13, 16, 19, 22, 25, 28, 31],
        ),
        (
            vec![(1 << 61) - 1, 1 << 61, -(1 << 61), 0, 7, 1 << 62],
            vec![(1 << 61) - 1, 1 << 61, 0, 1 << 62, 7, -(1 << 61)],
        ),
        (
            (0..30).map(|k| 8 * k).collect(),
            vec![
                0, 128, 8, 136, 16, 144, 24, 152, 32, 160, 40, 168, 48, 176, 56, 184, 64, 192, 72,
                200, 80, 208, 88, 216, 96, 224, 104, 232, 112, 120,
            ],
        ),
    ] {
        assert_eq!(ints(&given), expected, "{given:?}");
    }
}
