//! Python's division, remainder and greatest common divisor at every
//! sign and at the ends of 64 bits, each as Python computes it, and the
//! ordered map's order.

use super::*;

const MIN: i64 = i64::MIN;
const MAX: i64 = i64::MAX;

#[test]
fn floor_division_and_remainder_are_pythons() {
    // Each `a // b` and `a % b` as Python gives them.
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
    // Python's `i64::MIN % -1`, whose quotient 64 bits can't hold.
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
fn the_greatest_common_divisor_is_pythons() {
    // Each `math.gcd(a, b)` as Python gives it, at every sign and at the
    // ends of 64 bits.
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
    // Python's `math.gcd(-2**63, 0)` is 2^63.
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
fn wide_floor_division_and_remainder_are_pythons_and_the_narrows() {
    // Python's `//` and `%` of each sign, past 64 bits too, and the same as
    // the narrow ones where both are within 64.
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
