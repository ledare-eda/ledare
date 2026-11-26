//! The element cards of an extracted netlist as the symmetry check's
//! readings record them (symmetry_readings.proto's `Netlist`), read as
//! external_spice.py's `Card` reads them: its kind, its nodes and its value;
//! and a value's number as external_spice.py's `number` reads it.

use signoff_items::Digits;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{Card as Message, Netlist, item};

use crate::Raised;

/// external_spice.py's `SpiceError`.
const SPICE_ERROR: &str = "ledare.circuit.external_spice.SpiceError";

/// The most digits of a number (external_spice.py's `_DIGITS`).
const DIGITS: usize = 21;

/// An element card of the readings' netlist.
#[derive(Clone, Copy, Debug)]
pub struct Card<'a> {
    message: &'a Message,
}

/// The element cards of `netlist`, in its body's order, as `Spice.cards`
/// gives them: an item of no card a comment.
pub fn cards(netlist: &Netlist) -> Vec<Card<'_>> {
    netlist
        .body
        .iter()
        .filter_map(|item| match &item.item {
            Some(item::Item::Card(message)) => Some(Card { message }),
            _ => None,
        })
        .collect()
}

impl<'a> Card<'a> {
    /// Its words, as read.
    pub fn words(&self) -> &'a [String] {
        &self.message.words
    }

    /// Its name, its first word: an IndexError where it has none.
    pub fn name(&self) -> Result<&'a str, Raised> {
        self.words()
            .first()
            .map(String::as_str)
            .ok_or_else(|| Raised::new("IndexError", "tuple index out of range"))
    }

    /// Its kind, its name's first character: R, C, X or D.
    pub fn kind(&self) -> Result<char, Raised> {
        self.name()?
            .chars()
            .next()
            .ok_or_else(|| Raised::new("IndexError", "string index out of range"))
    }

    /// Its words before its parameters: its name, its nodes, and its value,
    /// its cell or its model.
    pub fn positional(&self) -> Vec<&'a str> {
        self.words()
            .iter()
            .map(String::as_str)
            .filter(|word| !word.contains('='))
            .collect()
    }

    /// Its nodes, its positional words but the first and the last, as
    /// Python's `[1:-1]` slices them.
    pub fn nodes(&self) -> Vec<&'a str> {
        let positional = self.positional();
        if positional.len() < 2 {
            return Vec::new();
        }
        positional[1..positional.len() - 1].to_vec()
    }

    /// An R or a C card's value, an X card's cell or a D card's model: its
    /// last positional word.
    pub fn value(&self) -> Result<&'a str, Raised> {
        self.positional()
            .last()
            .copied()
            .ok_or_else(|| Raised::new("IndexError", "tuple index out of range"))
    }
}

/// `chars` of one or more decimal digits, Unicode's as Python's `\d`
/// reads them, from `at`: where they end.
fn digits(chars: &[char], at: usize) -> usize {
    let mut end = at;
    while end < chars.len() && signoff_items::Unicode.decimal(chars[end]).is_some() {
        end += 1;
    }
    end
}

/// `value`, a number of the grammar, as Ledare reads it, in units of
/// 10^`power`: its digits and its exponent as Python reads them, times the
/// power of ten that its suffix leaves (external_spice.py's `number`).
pub fn number(value: &str, power: i32) -> Result<f64, Raised> {
    let refused = || {
        Raised::new(
            SPICE_ERROR,
            format!("{} isn't a number", python_format::repr(value)),
        )
    };
    // `(\d+)(?:\.(\d+))?(?:e[+-]\d\d?)?(f|p|u)?`, the whole of it.
    let chars: Vec<char> = value.chars().collect();
    let whole = digits(&chars, 0);
    if whole == 0 {
        return Err(refused());
    }
    let mut at = whole;
    let mut fraction = 0;
    if chars.get(at) == Some(&'.') {
        let end = digits(&chars, at + 1);
        if end > at + 1 {
            fraction = end - at - 1;
            at = end;
        }
    }
    if chars.get(at) == Some(&'e') && matches!(chars.get(at + 1), Some('+' | '-')) {
        let end = digits(&chars, at + 2);
        // One or two digits, the exponent's.
        if end > at + 2 {
            at = (at + 2) + (end - at - 2).min(2);
        }
    }
    let suffix = match chars.get(at) {
        Some(c @ ('f' | 'p' | 'u')) => {
            at += 1;
            Some(*c)
        }
        _ => None,
    };
    if at != chars.len() || whole + fraction > DIGITS {
        return Err(refused());
    }
    let scale = match suffix {
        None => 0,
        Some('u') => -6,
        Some('p') => -12,
        _ => -15,
    };
    // The mantissa, its digits as ASCII, as Python's `float` reads any
    // decimal digit.
    let mantissa: String = chars[..chars.len() - usize::from(suffix.is_some())]
        .iter()
        .map(|&c| match signoff_items::Unicode.decimal(c) {
            Some(digit) => char::from(b'0' + digit),
            None => c,
        })
        .collect();
    let mantissa: f64 = mantissa.parse().map_err(|_| refused())?;
    // The exponent in 64 bits, as Python's integers hold any power.
    let factor: f64 = format!("1e{}", i64::from(scale) - i64::from(power))
        .parse()
        .map_err(|_| refused())?;
    Ok(mantissa * factor)
}
