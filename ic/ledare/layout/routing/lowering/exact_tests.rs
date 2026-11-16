//! Division and remainder that round down, and the greatest common
//! divisor, at every sign and at the ends of 64 bits, each as Python's
//! `//`, `%` and `math.gcd` give it; the true division past 64 bits; and
//! the ordered map's order.

use super::*;

const MIN: i64 = i64::MIN;
const MAX: i64 = i64::MAX;

#[test]
fn division_floors_and_remainders_have_the_divisors_sign() {
    // q=floor(a/b), r=a-b*q; a nonzero r has b's sign and |r|<|b|.
    for (a, b, quotient, remainder) in [
        (5, 2, 2, 1),
        (-5, 2, -3, 1),
        (5, -2, -3, -1),
        (-5, -2, 2, -1),
        (4, -2, -2, 0),
        (0, -3, 0, 0),
        (-1, 5, -1, 4),
        (1, -5, -1, -4),
        (MIN, 1, MIN, 0),
        (MIN, 2, -4_611_686_018_427_387_904, 0),
        (MIN, 3, -3_074_457_345_618_258_603, 1),
        (MAX, -1, -MAX, 0),
        (MAX, -2, -4_611_686_018_427_387_904, -1),
        (MAX, 3, 3_074_457_345_618_258_602, 1),
        (MIN + 1, -1, MAX, 0),
    ] {
        assert_eq!(floor_div(a, b), quotient, "{a} // {b}");
        assert_eq!(floor_mod(a, b), remainder, "{a} % {b}");
    }
    // `i64::MIN % -1` is 0, though its quotient, 2^63, 64 bits can't hold.
    assert_eq!(floor_mod(MIN, -1), 0);
}

#[test]
fn the_quotient_and_remainder_make_up_the_dividend() {
    // a == b * (a // b) + a % b, the remainder of b's sign and smaller
    // than it, at every sign of either.
    for a in -12..=12 {
        for b in (-5..=5).filter(|&b| b != 0) {
            let (q, r) = (floor_div(a, b), floor_mod(a, b));
            assert_eq!(b * q + r, a, "{a}, {b}");
            assert!(r == 0 || (r < 0) == (b < 0), "{a} % {b} = {r}");
            assert!(r.abs() < b.abs(), "{a} % {b} = {r}");
        }
    }
}

#[test]
#[should_panic]
fn a_quotient_past_64_bits_panics() {
    floor_div(MIN, -1);
}

#[test]
#[should_panic]
fn a_division_by_nothing_panics() {
    floor_mod(1, 0);
}

#[test]
fn greatest_common_divisors_are_nonnegative_at_all_signs() {
    // The nonnegative greatest divisor common to both magnitudes:
    // signs do not matter, gcd(a,0)=|a|, consecutive integers are coprime,
    // and the factors of 2^63 shared with 6 or 2^62 are 2 or 2^62.
    for (a, b, divisor) in [
        (12, 18, 6),
        (-12, 18, 6),
        (12, -18, 6),
        (0, 5, 5),
        (-5, 0, 5),
        (0, 0, 0),
        (MIN, 6, 2),
        (MAX, MIN, 1),
        (MIN, MIN / 2, 4_611_686_018_427_387_904),
    ] {
        assert_eq!(gcd(a, b), divisor, "gcd({a}, {b})");
    }
}

#[test]
#[should_panic(expected = "a divisor of 63 bits")]
fn a_divisor_past_63_bits_panics() {
    // The greatest common divisor of -2^63 and 0 is 2^63.
    gcd(MIN, 0);
}

#[test]
fn an_ordered_map_keeps_the_first_insertions_place() {
    let mut map = Ordered::new();
    assert!(map.is_empty());
    map.insert("b", 1);
    map.insert("a", 2);
    map.insert("b", 3);
    *map.setdefault("c", || 4) += 1;
    *map.setdefault("a", || 0) += 10;
    let entries: Vec<_> = map.iter().map(|(&k, &v)| (k, v)).collect();
    assert_eq!(entries, [("b", 3), ("a", 12), ("c", 5)]);
    assert_eq!(
        (map.len(), map.get(&"a"), map.get(&"d")),
        (3, Some(&12), None)
    );
}

#[test]
fn wide_floor_division_and_remainder_agree_with_narrow_values() {
    // Rounded down at each sign, as Python's `//` and `%` round, past 64
    // bits too, and the same as the narrow ones where both are within 64.
    let big = 1i128 << 100;
    for (a, b, quotient, remainder) in [
        (7, 2, 3, 1),
        (-7, 2, -4, 1),
        (7, -2, -4, -1),
        (-7, -2, 3, -1),
        (big + 1, 2, big / 2, 1),
        (-big - 1, 2, -big / 2 - 1, 1),
    ] {
        assert_eq!(floor_div_wide(a, b), quotient, "{a} // {b}");
        assert_eq!(floor_mod_wide(a, b), remainder, "{a} % {b}");
    }
    // i64::MIN // -1 is 2^63, which only the wide one holds.
    assert_eq!(floor_div_wide(i64::MIN.into(), -1), 1i128 << 63);
    for a in [-9i64, -1, 0, 5, i64::MIN, i64::MAX] {
        for b in [-4i64, 3, 7] {
            assert_eq!(
                floor_div_wide(a.into(), b.into()),
                i128::from(floor_div(a, b))
            );
            assert_eq!(
                floor_mod_wide(a.into(), b.into()),
                i128::from(floor_mod(a, b))
            );
        }
    }
}

#[test]
fn wide_integer_quotients_round_once_to_nearest_even() {
    // Each `n / d` as Python divides ints, the float's bits, recorded from
    // CPython: chosen values past 2^53 and 2^64, ties to the even both ways,
    // and seeded ones of up to 67 bits by divisors of up to 64.
    for (n, d, bits) in [
        (9007199254740993, 1000, 0x42a0624dd2f1a9fc),
        (9223372036854775807, 1000, 0x4340624dd2f1a9fc),
        (18446744073709551610, 1000, 0x4350624dd2f1a9fc),
        (18446744073709551615, 1000, 0x4350624dd2f1a9fc),
        (-18446744073709551615, 1000, 0xc350624dd2f1a9fc),
        (1267650600228229401496703205383, 1000, 0x4590624dd2f1a9fc),
        (3541774862152233922617, 7, 0x443b6db6db6db6db),
        (36893488147419103233, 3, 0x43e5555555555555),
        (-73786976294838206459, 999983, 0xc2d0c70a51ddda01),
        (18446744073709553665, 1099511627777, 0x416fffffffffe001),
        (1, 3, 0x3fd5555555555555),
        (-7, 1000, 0xbf7cac083126e979),
        (
            1152921504606846976,
            -9223372036854775808,
            0xbfc0000000000000,
        ),
        (18014398509481986, 2, 0x4340000000000000),
        (18014398509481990, 2, 0x4340000000000002),
        (9007199254740993000, 1000, 0x4340000000000000),
        (9007199254740995000, -1000, 0xc340000000000002),
        (18446744073709553664, 1, 0x43f0000000000000),
        (18446744073709557760, 1, 0x43f0000000000002),
        (-73107716465549008839, 3, 0xc3f5230ed983f022),
        (
            66158960237907704372,
            9223372036854775807,
            0x401cb11ebe7d4d74,
        ),
        (
            25330337988080450241,
            9223372036854775807,
            0x4005f877031bc1e4,
        ),
        (
            60370623966998073825,
            9223372036854775807,
            0x401a2e7c55202cd5,
        ),
        (-42758598276525829888, 3, 0xc3e8b98b4644ea27),
        (13445609296425163799, -1000, 0xc347e25aeef37866),
        (52467748168272859271, 7, 0x43da013ef69c3bf1),
        (
            20164774040524824672,
            9223372036854775807,
            0x40017d7ab26fd802,
        ),
        (14845598634123339161, 999983, 0x42ab01235a23ad24),
        (-49968843553511467756, 1000, 0xc36630ccc03b0305),
        (
            -1793691577094471025,
            9223372036854775807,
            0xbfc8e478fc69537d,
        ),
        (35282641707883597387, 999983, 0x42c00b8289eb96be),
        (-56884341357201344933, -1000, 0x4369430039fc18f8),
        (24060538520684466817, 1099511627777, 0x4174de8344e6cb23),
        (4941599308436301761, -1000, 0xc3318e5bbf66d34e),
        (62346429208760925871, 3, 0x43f206901036613f),
        (
            -7427707035130862976,
            9223372036854775807,
            0xbfe9c5210c772947,
        ),
        (
            -18215740960553631600,
            9223372036854775807,
            0xbfff9969fc8f4aa0,
        ),
        (43804231664918211905, 1099511627777, 0x4182ff3f24ea5ff2),
        (-31559626917213611259, -1000, 0x435c07d40fe93d6b),
        (-64770986045201708229, 3, 0xc3f2ba0418baaad5),
        (-48002775955972922113, 999983, 0xc2c5d45a866a469b),
        (46424674825644775172, 999983, 0x42c51ca2a59952e3),
        (-37986916029572815099, 3, 0xc3e5f73173e64da6),
        (12547101107058092638, 999983, 0x42a6d2cc6fcf162c),
        (-70611773149911509822, 1000, 0xc36f5ba112f1f33b),
        (2278086484726027774, 1099511627777, 0x413f9d63968996f9),
        (-11786563281068403740, 7, 0xc3b75e0a6874f6ab),
        (26776062337270110082, 1099511627777, 0x4177397aed47f3fc),
        (55000096973025455242, 999983, 0x42c902f67cae94a6),
        (8954134197693817969, 1099511627777, 0x415f10de67270ed8),
        (67446600718159873571, 999983, 0x42ceabf3829fa43e),
        (50198661571014966461, 999983, 0x42c6d3fe20eda8ab),
        (24412241225072930405, -1000, 0xc355aeb375991049),
        (48320190449879801176, -1000, 0xc365755ea167d15f),
        (23349963038736270454, -1000, 0xc354bd2abb1c4fe4),
        (73326077394600445944, -1000, 0xc370481adcbe0c20),
        (66847015786908078508, 1000, 0x436dafa036c8c136),
        (-44829831178680213663, -1000, 0x4363e88fce57def3),
        (25288705074713859666, 999983, 0x42b70015e862b8b1),
    ] {
        assert_eq!(true_divide_wide(n, d).to_bits(), bits, "{n} / {d}");
    }
    // Within 64 bits, as python_format's `true_divide`.
    for (n, d) in [(1, 3), (-7, 1000), (MAX, 1000), (MIN, 7), (MIN, -1), (0, 5)] {
        assert_eq!(
            true_divide_wide(i128::from(n), d).to_bits(),
            python_format::true_divide(n, d).to_bits(),
            "{n} / {d}"
        );
    }
}

#[test]
fn the_ordered_map_is_looked_up_by_a_borrowed_key() {
    let mut map: Ordered<String, i64> = Ordered::new();
    map.insert("b".into(), 1);
    map.insert("a".into(), 2);
    assert_eq!(
        (map.get("a"), map.get(&"b".to_string()), map.get("c")),
        (Some(&2), Some(&1), None)
    );
    assert!(map.contains_key("b") && !map.contains_key("c"));
}
