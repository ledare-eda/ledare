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
    // As dummy_switch_test.py's: M11 of the double tail on gf180mcuD, 8 um
    // in four fingers, half as wide.
    assert_eq!(sized(size(8000, 4), ratio(1, 2)), size(4000, 2));
    assert_eq!(sized(size(28000, 8), ratio(3, 8)), size(10500, 3));
    assert_eq!(sized(size(700, 1), ratio(2, 1)), size(1400, 2));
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
    // A written ratio is reduced, its sign on its numerator.
    assert_eq!(sized(size(3000, 3), ratio(-2, -4)), size(1500, 3));
}

#[test]
fn refuses_in_the_pythons_words() {
    assert_eq!(
        refused(size(1000, 1), ratio(0, 3)),
        "a dummy switch's ratio is positive, not 0"
    );
    assert_eq!(
        refused(size(1000, 1), ratio(2, -4)),
        "a dummy switch's ratio is positive, not -1/2"
    );
    assert_eq!(
        refused(size(1000, 0), ratio(1, 2)),
        "the switch's fingers are positive, not 0"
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
    // A finger a hair under 100000.5 nm wide, whose terms pass 64 bits:
    // its float is 100000.5, as Python's, which "g" writes 100000.
    assert_eq!(
        refused(
            size(999_999, 1),
            ratio(461_171_368_857_116_863, 4_611_686_018_427_387_921)
        ),
        "a dummy switch 461171368857116863/4611686018427387921 as wide as 1 fingers 999999 nm \
         wide in all would have fingers 100000 nm wide, no whole number of nanometres"
    );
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
    for (numerator, denominator) in [(1, 0), (-1, -2)] {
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
