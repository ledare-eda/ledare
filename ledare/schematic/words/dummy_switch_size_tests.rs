// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn size(width_nm: i64, fingers: i64) -> MosfetSize {
    MosfetSize {
        width_nm,
        length_nm: 280,
        fingers,
        multiplier: 1,
    }
}

fn ratio(numerator: i64, denominator: i64) -> Ratio {
    Ratio::new(numerator, denominator).expect("a ratio")
}

fn sized(switch: MosfetSize, ratio: Ratio) -> MosfetSize {
    dummy_switch_size(switch, ratio).expect("a size")
}

fn refused(switch: MosfetSize, ratio: Ratio) -> String {
    dummy_switch_size(switch, ratio)
        .expect_err("refused")
        .to_string()
}

#[test]
fn fewer_fingers_of_the_switchs_width_where_they_divide() {
    // M11 of the double tail on gf180mcuD, 8 um in four fingers, half as
    // wide; on sky130A, 28 um in eight fingers, three eighths as wide.
    assert_eq!(sized(size(8000, 4), ratio(1, 2)), size(4000, 2));
    assert_eq!(sized(size(28000, 8), ratio(3, 8)), size(10500, 3));
    // Twice as wide: twice the fingers; and other ratios, wider and not.
    assert_eq!(sized(size(700, 1), ratio(2, 1)), size(1400, 2));
    assert_eq!(sized(size(3000, 3), ratio(2, 3)), size(2000, 2));
    assert_eq!(sized(size(8000, 4), ratio(5, 4)), size(10000, 5));
    assert_eq!(sized(size(999, 3), ratio(7, 1)), size(6993, 21));
    // As wide: the switch's size.
    assert_eq!(sized(size(2000, 2), ratio(1, 1)), size(2000, 2));
    // A width past 32 bits, which a circuit holds.
    assert_eq!(
        sized(size(5_000_000_000, 4), ratio(1, 2)),
        size(2_500_000_000, 2)
    );
    assert_eq!(
        sized(size(5_000_000_000, 8), ratio(7, 1)),
        size(35_000_000_000, 56)
    );
    // The multiplier and the length are the switch's.
    let switch = MosfetSize {
        multiplier: 3,
        length_nm: 500,
        ..size(2000, 2)
    };
    assert_eq!(
        sized(switch, ratio(1, 2)),
        MosfetSize {
            width_nm: 1000,
            fingers: 1,
            ..switch
        }
    );
}

#[test]
fn narrower_fingers_where_they_dont() {
    assert_eq!(sized(size(1000, 1), ratio(1, 2)), size(500, 1));
    assert_eq!(sized(size(3000, 3), ratio(1, 2)), size(1500, 3));
    assert_eq!(sized(size(2000, 2), ratio(5, 4)), size(2500, 2));
    assert_eq!(sized(size(1000, 1), ratio(1, 1000)), size(1, 1));
    // A written ratio is reduced, its sign on its numerator.
    assert_eq!(sized(size(3000, 3), ratio(-2, -4)), size(1500, 3));
    assert_eq!(sized(size(8000, 4), ratio(2, 4)), size(4000, 2));
    // A switch whose fingers are no whole number of nm wide, which the
    // ratio makes whole: 1000 nm in three fingers, three eighths as wide,
    // is three fingers of 125 nm.
    assert_eq!(sized(size(1000, 3), ratio(3, 8)), size(375, 3));
    assert_eq!(sized(size(2000, 3), ratio(3, 8)), size(750, 3));
    assert_eq!(sized(size(8000, 3), ratio(3, 8)), size(3000, 3));
    // The multiplier and the length are the switch's here too.
    let switch = MosfetSize {
        multiplier: 3,
        length_nm: 500,
        ..size(1000, 3)
    };
    assert_eq!(
        sized(switch, ratio(3, 8)),
        MosfetSize {
            width_nm: 375,
            fingers: 3,
            ..switch
        }
    );
}

#[test]
fn a_width_of_none_or_less_is_the_pdks_to_refuse() {
    // The word holds no width: the PDK's class refuses the size it gives.
    assert_eq!(sized(size(0, 2), ratio(1, 2)), size(0, 1));
    assert_eq!(sized(size(0, 1), ratio(1, 2)), size(0, 1));
    assert_eq!(sized(size(-1000, 2), ratio(1, 2)), size(-500, 1));
    assert_eq!(sized(size(-1000, 1), ratio(1, 2)), size(-500, 1));
}

#[test]
fn a_read_ratio_answers_as_the_written_one() {
    for (numerator, denominator) in [(1, 2), (3, 8), (2, 4), (0, 1), (-1, 2)] {
        let read = Ratio::read(numerator, denominator).expect("a ratio");
        for switch in [
            size(8000, 4),
            size(1000, 1),
            size(1001, 1),
            size(1000, 3),
            size(1000, 0),
        ] {
            assert_eq!(
                dummy_switch_size(switch, read),
                dummy_switch_size(switch, ratio(numerator, denominator)),
                "{numerator}/{denominator} of {switch:?}"
            );
        }
    }
}

#[test]
fn refuses_with_its_words() {
    assert_eq!(
        refused(size(1000, 1), ratio(0, 3)),
        "a dummy switch's ratio is positive, not 0"
    );
    assert_eq!(
        refused(size(1000, 1), ratio(0, -5)),
        "a dummy switch's ratio is positive, not 0"
    );
    assert_eq!(
        refused(size(1000, 1), ratio(2, -4)),
        "a dummy switch's ratio is positive, not -1/2"
    );
    for (numerator, denominator) in [(-1, 2), (1, -2)] {
        assert_eq!(
            refused(size(1000, 1), ratio(numerator, denominator)),
            "a dummy switch's ratio is positive, not -1/2"
        );
    }
    assert_eq!(
        refused(size(1000, 1), ratio(3, -4)),
        "a dummy switch's ratio is positive, not -3/4"
    );
    assert_eq!(
        refused(size(1000, 0), ratio(1, 2)),
        "the switch's fingers are positive, not 0"
    );
    assert_eq!(
        refused(size(1000, -2), ratio(1, 2)),
        "the switch's fingers are positive, not -2"
    );
    // The ratio is refused before the fingers.
    assert_eq!(
        refused(size(0, 0), ratio(0, 1)),
        "a dummy switch's ratio is positive, not 0"
    );
    assert_eq!(
        refused(size(1, 2), ratio(1, 2)),
        "a dummy switch 1/2 as wide as 2 fingers 1 nm wide in all would have fingers \
         0.5 nm wide, no whole number of nanometres"
    );
    assert_eq!(
        refused(size(1000, 1), ratio(2, 3)),
        "a dummy switch 2/3 as wide as 1 fingers 1000 nm wide in all would have fingers \
         666.667 nm wide, no whole number of nanometres"
    );
    assert_eq!(
        refused(size(1000, 3), ratio(1, 1)),
        "a dummy switch 1 as wide as 3 fingers 1000 nm wide in all would have fingers \
         333.333 nm wide, no whole number of nanometres"
    );
    assert_eq!(
        refused(size(999, 1), ratio(1, 1000)),
        "a dummy switch 1/1000 as wide as 1 fingers 999 nm wide in all would have fingers \
         0.999 nm wide, no whole number of nanometres"
    );
    assert_eq!(
        refused(size(1001, 1), ratio(1, 2)),
        "a dummy switch 1/2 as wide as 1 fingers 1001 nm wide in all would have fingers \
         500.5 nm wide, no whole number of nanometres"
    );
    assert_eq!(
        refused(size(1000, 3), ratio(1, 3)),
        "a dummy switch 1/3 as wide as 3 fingers 1000 nm wide in all would have fingers \
         333.333 nm wide, no whole number of nanometres"
    );
    // Fingers of no whole width that the ratio leaves so.
    assert_eq!(
        refused(size(700, 3), ratio(3, 8)),
        "a dummy switch 3/8 as wide as 3 fingers 700 nm wide in all would have fingers \
         87.5 nm wide, no whole number of nanometres"
    );
}

/// Switches of one finger, each its width, a ratio and the width of a
/// finger as the refusal writes it, as Python's `float` and `:g` write
/// one: correctly rounded from the exact fraction, to six significant
/// digits, at the boundaries of the rounding, and with terms past 64 bits,
/// which a float of each term would round twice.
const ROUNDINGS: [(i64, i64, i64, &str); 17] = [
    // A finger a hair under 100000.5 nm wide, whose terms pass 64 bits:
    // its float is 100000.5, which "g" writes 100000, where the terms'
    // floats divided give 100001.
    (
        999_999,
        461_171_368_857_116_863,
        4_611_686_018_427_387_921,
        "100000",
    ),
    // The sixth significant digit rounds up, to the next power of ten.
    (1_999_999, 1, 2, "1e+06"),
    // A tie of the sixth digit, exact in binary: to the even, down and up.
    (246_913, 1, 2, "123456"),
    (246_915, 1, 2, "123458"),
    // Just below and just above a power of ten, inexact in binary.
    (1_999_999, 1, 200, "10000"),
    (2_000_001, 1, 200, "10000"),
    (99_999_999, 1, 10_000, "10000"),
    // Below 1e-4 and from 1e6, in an exponent's form.
    (1, 1, 100_000, "1e-05"),
    (3, 1, 70_000, "4.28571e-05"),
    (2_000_001, 1, 2, "1e+06"),
    // Terms near and past 64 bits.
    (i64::MAX, 1, 3, "3.07446e+18"),
    (i64::MAX, 2, 3, "6.14891e+18"),
    (1_000_001, i64::MAX, i64::MAX - 1, "1e+06"),
    (
        999_999,
        4_611_686_018_427_387_903,
        4_611_686_018_427_387_904,
        "999999",
    ),
    (999_999, 1, i64::MAX, "1.0842e-13"),
    (i64::MAX, i64::MAX - 2, i64::MAX - 1, "9.22337e+18"),
    (7, 3_074_457_345_618_258_602, i64::MAX, "2.33333"),
];

#[test]
fn writes_a_fingers_width_rounded_once() {
    for (width, numerator, denominator, written) in ROUNDINGS {
        let expected = format!(
            "a dummy switch {numerator}/{denominator} as wide as 1 fingers {width} nm wide in \
             all would have fingers {written} nm wide, no whole number of nanometres"
        );
        assert_eq!(
            refused(size(width, 1), ratio(numerator, denominator)),
            expected
        );
        // Read from the parameters, as written.
        let read = Ratio::read(numerator, denominator).expect("a ratio");
        assert_eq!(refused(size(width, 1), read), expected);
    }
}

#[test]
fn refuses_what_the_declarations_cant_hold() {
    assert_eq!(
        refused(size(1 << 40, 1), ratio(1 << 32, 1)),
        "a dummy switch 4294967296 as wide as 1 fingers 1099511627776 nm wide in all would \
         have 4294967296 fingers, beyond the 32 bits that a circuit holds"
    );
    assert_eq!(
        refused(size(i64::MAX - 1, 2), ratio(2, 1)),
        "a dummy switch 2 as wide as 2 fingers 9223372036854775806 nm wide in all would be \
         4 fingers 4611686018427387903 nm wide, beyond the 64 bits that a circuit holds"
    );
}

#[test]
fn a_ratio_read_from_the_parameters_has_a_positive_denominator() {
    assert_eq!(Ratio::read(1, 2), Ok(ratio(1, 2)));
    for (numerator, denominator) in [
        (1, 0),
        (0, 0),
        (-1, -2),
        (-2, -4),
        (1, -2),
        (0, -5),
        (3, -4),
    ] {
        let refused = Ratio::read(numerator, denominator).expect_err("refused");
        assert_eq!(
            refused.to_string(),
            format!("a ratio's denominator is positive, got {numerator}/{denominator}")
        );
    }
}

#[test]
fn the_word_takes_a_size_and_a_ratio() {
    assert_eq!(SIZE_WORDS, [DUMMY_SWITCH_SIZE]);
    assert_eq!(DUMMY_SWITCH_SIZE.positional, ["size", "ratio"]);
}
