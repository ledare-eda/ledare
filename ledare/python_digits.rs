//! Unicode's digits as Python reads them, with no Python: its decimal
//! digits (`unicodedata.decimal`), which `int()`, `float()` and a regular
//! expression's `\d` read, and the other characters that `str.isdigit`
//! accepts, of the table that unicode_digits.py writes of Python's
//! (unicode_digits.rs), which unicode_digits_test.py holds to the
//! interpreter's. A crate at the root, below every directory, so that
//! python_float, the circuit's crates and sign-off's items read one table.

#[path = "unicode_digits.rs"]
mod table;

pub use table::UNICODE_VERSION;

/// The digit that `c` is, of Unicode's decimal digits; None for any other
/// character.
pub fn decimal(c: char) -> Option<u8> {
    let point = u32::from(c);
    let at = table::DECIMALS.partition_point(|&(_, last, _)| last < point);
    let &(first, last, value) = table::DECIMALS.get(at)?;
    (first <= point && point <= last).then(|| value + (point - first) as u8)
}

/// Whether `str.isdigit` accepts `c`: a decimal digit, or another digit of
/// the table.
pub fn digit(c: char) -> bool {
    let point = u32::from(c);
    let at = table::DIGITS.partition_point(|&(_, last)| last < point);
    decimal(c).is_some()
        || table::DIGITS
            .get(at)
            .is_some_and(|&(first, last)| first <= point && point <= last)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each run of the table read at its edges and past them: a decimal's
    /// value, counting up by one, and a digit, as Python reads them
    /// (unicode_digits_test.py holds the runs to Python's); a code point
    /// past every run, neither.
    #[test]
    fn the_unicode_digits_read_their_runs() {
        let char_of = |point: u32| char::from_u32(point).expect("a char");
        for &(first, last, value) in table::DECIMALS {
            assert_eq!(decimal(char_of(first)), Some(value));
            assert_eq!(decimal(char_of(last)), Some(value + (last - first) as u8));
            assert!(digit(char_of(last)));
            if let Some(after) = char::from_u32(last + 1) {
                let next = table::DECIMALS.iter().any(|&(f, _, _)| f == last + 1);
                assert_eq!(decimal(after).is_some(), next);
            }
        }
        for &(first, last) in table::DIGITS {
            for point in [first, last] {
                assert!(digit(char_of(point)));
                assert_eq!(decimal(char_of(point)), None);
            }
        }
        assert_eq!(decimal('\u{663}'), Some(3));
        assert!(digit('\u{b2}'));
        assert!(!digit('a'));
        assert_eq!(decimal('\u{10FFFF}'), None);
    }
}
