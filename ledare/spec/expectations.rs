//! The expectation core (proposals/measurements.md, "The runner, in Rust
//! from the start", step 3; decisions/specs.md, "The expectation core is the
//! crate `expectations`, ..."): what a spec's expectations mean, on
//! measurement.proto's messages, which the spec framework in Python reaches
//! through `ledare.spec._expectations` and the runner of specs as data is to
//! use as it is, so that both runners share one implementation. It moves
//! from spec.py, reports.py and reading.py slice by slice, each keeping
//! every report's bytes: this one holds a limit made from its bounds, a
//! value's margins at it (`limits`), and the order in which a value or a
//! measurement is the one nearest failing (`order`).
//!
//! Its arithmetic is Python's, to the bit: IEEE's operations, which round
//! alike in both languages, in the order in which spec.py wrote them, and
//! Python's `min`, which keeps the first of those that tie, with its
//! comparisons of tuples, where `f64::min` and `f64::total_cmp` would order
//! signed zeros and NaN otherwise.

pub mod limits;
pub mod order;
mod python_float;

use std::fmt;

/// Why a limit can't be made, in the words that spec.py raised.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
