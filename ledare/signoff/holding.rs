//! How a check holds a simulated value to a figure, within the tolerance of
//! the analysis that gave it (`tolerance`), and what it finds (`held`), as
//! holding.py held it (proposals/layout_in_rust.md, step 14a): the rule of
//! every check that reads the electromigration check's pool and holds a
//! value to a figure, and of the tests' verdicts that hold a value within
//! its tolerance. A crate of its own, which depends on `signoff_numpy`'s
//! arithmetic alone, with a binding of its own, `ledare.signoff._holding`,
//! which the pool's checks' programs and their judges load, so that a judge
//! loads no measuring code
//! (Decided 15; decisions/verification.md, "No action's program contains a
//! test's judging code").
//!
//! The rule is written over a `Quantity`, a value at a time or at each, so
//! that the checks' measuring holds a numpy array at every time of a period
//! by the same rule as a single value: the binding's quantity is a Python
//! object, whose arithmetic is Python's own, operation by operation, in
//! holding.py's order, so that every result is of the type and has the bits
//! that holding.py gave; `f64` is a single value's.

use std::convert::Infallible;

/// What the rule asks of a quantity: its arithmetic, with Python's
/// operators' names, and the truth of a comparison.
pub trait Quantity: Sized {
    /// What a comparison gives: a bool of a single value, as Python's of a
    /// numpy array, an array of them.
    type Truth;
    type Error;

    /// `value` as a quantity of this one's kind, a float.
    fn float(&self, value: f64) -> Result<Self, Self::Error>;
    /// `n` as a quantity of this one's kind, an int.
    fn int(&self, n: usize) -> Result<Self, Self::Error>;
    /// `abs(self)`.
    fn magnitude(&self) -> Result<Self, Self::Error>;
    /// `self + other`.
    fn plus(&self, other: &Self) -> Result<Self, Self::Error>;
    /// `self * other`.
    fn times(&self, other: &Self) -> Result<Self, Self::Error>;
    /// `self / other`.
    fn divided_by(&self, other: &Self) -> Result<Self, Self::Error>;
    /// `self > other`.
    fn exceeds(&self, other: &Self) -> Result<Self::Truth, Self::Error>;
    /// Whether `truth` holds, as Python's `if` takes it.
    fn holds(truth: &Self::Truth) -> Result<bool, Self::Error>;
}

/// How far beyond its figure a quantity of `values` may be and still meet
/// it, at a time or at each: each value's tolerance in the analysis that
/// gave it, which converges a value to its `reltol` of itself and the
/// unit's absolute tolerance, `absolute`, added, `reltol * total +
/// len(values) * absolute`, where `total` is 0.0 plus each value's
/// magnitude in turn. `absolute` is asked for after the values' magnitudes
/// and their product with `reltol`, as holding.py read its unit's.
pub fn tolerance<Q: Quantity>(
    reltol: &Q,
    values: &[Q],
    absolute: impl FnOnce() -> Result<Q, Q::Error>,
) -> Result<Q, Q::Error> {
    let mut total = reltol.float(0.0)?;
    for value in values {
        total = total.plus(&value.magnitude()?)?;
    }
    let relative = reltol.times(&total)?;
    let count = reltol.int(values.len())?;
    let absolute = count.times(&absolute()?)?;
    relative.plus(&absolute)
}

/// A value held to a figure: its limit, their ratio, and whether the value
/// is over the limit beyond its tolerance.
#[derive(Clone, Debug, PartialEq)]
pub struct Held<Q: Quantity> {
    pub limit: Q,
    pub ratio: Q,
    pub over: Q::Truth,
}

/// `value` held to `limit`: over it where `beyond`, the most that the value
/// is beyond its tolerance (`tolerance`) at any time, is beyond the limit,
/// and their ratio. A limit of 0 (sky130A's 5 V devices' forward bias) gives
/// a value over it an infinite ratio, which no entry's `at_most` accepts.
pub fn held<Q: Quantity>(value: &Q, limit: Q, beyond: &Q) -> Result<Held<Q>, Q::Error> {
    let over = beyond.exceeds(&limit)?;
    let ratio = if Q::holds(&limit.exceeds(&limit.int(0)?)?)? {
        value.divided_by(&limit)?
    } else {
        let ratio = if Q::holds(&over)? { f64::INFINITY } else { 0.0 };
        limit.float(ratio)?
    };
    Ok(Held { limit, ratio, over })
}

impl Quantity for f64 {
    type Truth = bool;
    type Error = Infallible;

    fn float(&self, value: f64) -> Result<f64, Infallible> {
        Ok(value)
    }

    fn int(&self, n: usize) -> Result<f64, Infallible> {
        // Python's int times a float converts the int to the nearest
        // double, exact below 2**53.
        Ok(n as f64)
    }

    fn magnitude(&self) -> Result<f64, Infallible> {
        Ok(self.abs())
    }

    // Python's float arithmetic, as x86 gives it, its NaN among them, on
    // every CPU: a ratio of two values that overflowed to infinities, as
    // the voltage check's of readings of 1e308 V against a limit of 1e308
    // kV (!1405's review), is x86's NaN.
    fn plus(&self, other: &f64) -> Result<f64, Infallible> {
        Ok(signoff_numpy::add(*self, *other))
    }

    fn times(&self, other: &f64) -> Result<f64, Infallible> {
        Ok(signoff_numpy::multiply(*self, *other))
    }

    fn divided_by(&self, other: &f64) -> Result<f64, Infallible> {
        Ok(signoff_numpy::divide(*self, *other))
    }

    fn exceeds(&self, other: &f64) -> Result<bool, Infallible> {
        Ok(self > other)
    }

    fn holds(truth: &bool) -> Result<bool, Infallible> {
        Ok(*truth)
    }
}

#[cfg(test)]
#[path = "holding_tests.rs"]
mod tests;
