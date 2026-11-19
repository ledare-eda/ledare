//! The size of a dummy switch from its switch's: the word
//! `dummy_switch_size`, which stands at a MOSFET's `size`, and what it
//! computes, Python's `intents.dummy_switch_size`
//! (ledare/schematic/intents.py) in Rust, which a test holds to it
//! (dummy_switch_size_parity_test.py): its results and its refusals' words.

use std::fmt;

use crate::devices::MosfetSize;
use crate::intents::Ratio;

/// A word that gives a MOSFET's size, which stands at its `size`: what it
/// takes by position, in their order. It takes no keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeWord {
    /// The word, `dummy_switch_size`.
    pub word: &'static str,
    /// What it takes by position, in their order.
    pub positional: &'static [&'static str],
}

/// The size of a dummy switch `ratio` as wide as a switch of the size
/// `size` ([`dummy_switch_size`]).
pub const DUMMY_SWITCH_SIZE: SizeWord = SizeWord {
    word: "dummy_switch_size",
    positional: &["size", "ratio"],
};

/// The words that give a MOSFET's size.
pub const SIZE_WORDS: [SizeWord; 1] = [DUMMY_SWITCH_SIZE];

/// An exact fraction, reduced, its sign on its numerator, as Python's
/// `Fraction` holds one; its terms in 128 bits, which hold a product of
/// two of 64.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fraction {
    numerator: i128,
    denominator: i128,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Fraction {
    /// `numerator / denominator` reduced; the denominator isn't 0.
    fn new(numerator: i128, denominator: i128) -> Fraction {
        // At least 1, as the denominator isn't 0, and at most 2^126.
        let mut divisor = gcd(numerator.abs(), denominator.abs());
        if denominator < 0 {
            divisor = -divisor;
        }
        Fraction {
            numerator: numerator / divisor,
            denominator: denominator / divisor,
        }
    }

    /// The ratio as given, reduced.
    fn of(ratio: Ratio) -> Fraction {
        Fraction::new(ratio.numerator().into(), ratio.denominator().into())
    }

    /// Whether it is a whole number.
    fn is_whole(self) -> bool {
        self.denominator == 1
    }

    /// Its float, as Python's `float(Fraction)` gives it: its terms
    /// divided, correctly rounded, which a division of each term's float
    /// isn't where a term passes 2^53.
    fn float(self) -> f64 {
        python_format::true_divide_wide(self.numerator, self.denominator)
    }
}

impl fmt::Display for Fraction {
    /// As `Fraction`'s `str` writes it: `n`, or `n/d`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_whole() {
            write!(f, "{}", self.numerator)
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

/// Why [`dummy_switch_size`] makes no size: in the words of Python's
/// `dummy_switch_size`, but where the declarations can't hold the size,
/// which Python's protobuf refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DummySizeRefused(String);

impl fmt::Display for DummySizeRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DummySizeRefused {}

/// The size of a dummy switch `ratio` as wide as a switch of the size
/// `switch` (`dummy_switch`), at its length and multiplier: `ratio` times
/// its fingers, as wide as the switch's, where that is a whole number, so
/// that the two share their diffusion at one width; else as many fingers
/// as the switch's, each `ratio` as wide. The PDK holds the size to its
/// grid and its least width, as any other.
///
/// Refuses, in the Python's words, a ratio that isn't positive, a switch
/// whose fingers aren't, and fingers that would be no whole number of nm
/// wide; and, as the declarations can't hold them, fingers beyond 32 bits
/// and a width beyond 64. A written ratio whose denominator is 0 is no
/// [`Ratio`] ([`Ratio::new`]), and one read from the parameters whose
/// denominator isn't positive neither ([`Ratio::read`]).
pub fn dummy_switch_size(switch: MosfetSize, ratio: Ratio) -> Result<MosfetSize, DummySizeRefused> {
    let ratio = Fraction::of(ratio);
    if ratio.numerator <= 0 {
        return Err(DummySizeRefused(format!(
            "a dummy switch's ratio is positive, not {ratio}"
        )));
    }
    if switch.fingers <= 0 {
        return Err(DummySizeRefused(format!(
            "the switch's fingers are positive, not {}",
            switch.fingers
        )));
    }
    let (width, count) = (i128::from(switch.width_nm), i128::from(switch.fingers));
    let mut finger = Fraction::new(width, count);
    let mut fingers = Fraction::new(count * ratio.numerator, ratio.denominator);
    if !fingers.is_whole() {
        fingers = Fraction::new(count, 1);
        finger = Fraction::new(
            finger.numerator * ratio.numerator,
            finger.denominator * ratio.denominator,
        );
    }
    let as_wide = || {
        format!(
            "a dummy switch {ratio} as wide as {} fingers {} nm wide in all",
            switch.fingers, switch.width_nm
        )
    };
    if !finger.is_whole() {
        return Err(DummySizeRefused(format!(
            "{} would have fingers {} nm wide, no whole number of nanometres",
            as_wide(),
            python_format::format_g(finger.float())
        )));
    }
    let Ok(count) = i32::try_from(fingers.numerator) else {
        return Err(DummySizeRefused(format!(
            "{} would have {} fingers, beyond the 32 bits that a circuit holds",
            as_wide(),
            fingers.numerator
        )));
    };
    let total = finger.numerator.checked_mul(fingers.numerator);
    let Some(width_nm) = total.and_then(|total| i64::try_from(total).ok()) else {
        return Err(DummySizeRefused(format!(
            "{} would be {} fingers {} nm wide, beyond the 64 bits that a circuit holds",
            as_wide(),
            fingers.numerator,
            finger.numerator
        )));
    };
    Ok(MosfetSize {
        width_nm,
        fingers: count.into(),
        ..switch
    })
}

#[cfg(test)]
#[path = "dummy_switch_size_tests.rs"]
mod tests;
