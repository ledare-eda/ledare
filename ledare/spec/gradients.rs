//! Gradient sensitivities (decisions/specs.md, "Gradients"): a measurement's
//! parts odd in a linear gradient across the block, of threshold and of
//! current factor, for each polarity's fingers along x and along y, from its
//! values at the sixteen signed cases that `gradients(...)` measures, in
//! gradient_cases.bzl's order (`CASES`), each per unit of the gradient, in the
//! unit of the values' differences over the gradient's (`sensitivity`); and a
//! sensitivity's worsts over the direction (`Sensitivity`), the length of
//! each polarity's (x, y) as CPython's `math.hypot` computes it (`hypot`), and
//! their sum. As spec.py computed them, to the bit: IEEE's operations in its
//! order, and for the length CPython's own algorithm, not libm's `hypot`,
//! whose last bit differs. The runner reduces a spec's `gradients(...)`
//! population with them (ledare/spec/runner, evaluation.rs) and plans its
//! cases in their order, at the gradients' sizes here, which spec.py reads
//! too (`THRESHOLD_GRADIENT`, `CURRENT_FACTOR_GRADIENT`) for the tests that
//! divide by them.

use crate::estimates::Refusal;

/// The threshold gradient at which `gradients(...)` measures, in V/m: 10 uV/um
/// (10 mV/mm). Small enough that what it changes is linear in it (a common
/// centroid's third order along a 170 um row shows at 100 uV/um), and large
/// enough that ngspice's convergence doesn't show (see
/// docs/proposals/done/gradient.md).
pub const THRESHOLD_GRADIENT: f64 = 10.0;

/// The gradient of current factor at which `gradients(...)` measures, as a
/// fraction per metre: 1 %/mm, as small and as large for the same reasons.
pub const CURRENT_FACTOR_GRADIENT: f64 = 10.0;

/// A current factor's gradient of 1 %/mm, as a fraction per metre: the unit
/// of a sensitivity to the current factor.
pub const PERCENT_PER_MM: f64 = 10.0;

/// The unit of the gradients of threshold that a sensitivity is per.
pub const THRESHOLD_UNIT: &str = "V/m";

/// The unit of the gradients of current factor that a sensitivity is per.
pub const CURRENT_FACTOR_UNIT: &str = "%/mm";

/// A case of `gradients(...)`: the parameter, the polarity and the axis of a
/// gradient, and its sign, as gradient_cases.bzl names them.
pub type Case = (&'static str, &'static str, &'static str, f64);

/// The cases, in gradient_cases.bzl's order, in which the runner plans a
/// population and a measurement's values reach `sensitivity`: the .bzl
/// writes them for the crate (BUILD.bazel's `_gradient_cases_table`), which
/// both read, so that planning and reduction share one order
/// (decisions/netlists_and_simulation.md, "Gradient case order is shared by
/// planning and reduction").
pub const CASES: &[Case] = &include!(env!("GRADIENT_CASES"));

/// How many cases there are, and values of a measurement that `sensitivity`
/// takes.
pub const COUNT: usize = CASES.len();

/// What a gradient changes: a finger's threshold voltage, or its current
/// factor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parameter {
    Threshold,
    CurrentFactor,
}

impl Parameter {
    /// Its name in a case, as gradient_cases.bzl writes it.
    pub fn name(self) -> &'static str {
        match self {
            Parameter::Threshold => "threshold",
            Parameter::CurrentFactor => "current_factor",
        }
    }

    /// The unit of its gradients, which a sensitivity to it is per.
    pub fn unit(self) -> &'static str {
        match self {
            Parameter::Threshold => THRESHOLD_UNIT,
            Parameter::CurrentFactor => CURRENT_FACTOR_UNIT,
        }
    }

    /// The size of the gradient at which `gradients(...)` measures, in its unit
    /// (`unit`): 10 V/m of threshold, and of current factor 1 %/mm, its
    /// fraction per metre over `PERCENT_PER_MM`.
    fn size(self) -> f64 {
        match self {
            Parameter::Threshold => THRESHOLD_GRADIENT,
            Parameter::CurrentFactor => CURRENT_FACTOR_GRADIENT / PERCENT_PER_MM,
        }
    }
}

/// The place in `CASES` of the case of `parameter`'s gradient of `polarity`'s
/// fingers along `axis` at `sign`, which gradient_cases.bzl writes once each
/// (a test holds it).
fn place(parameter: Parameter, polarity: &str, axis: &str, sign: f64) -> usize {
    CASES
        .iter()
        .position(|&(p, o, a, s)| p == parameter.name() && o == polarity && a == axis && s == sign)
        .expect("gradient_cases.bzl writes every case")
}

/// The part of a measurement whose values at the cases are `numbers` that is
/// odd in the gradient of `parameter` of `polarity`'s fingers along `axis`,
/// per unit of the gradient (`Parameter::unit`): the difference of its values
/// at the gradient's two signs over twice its size, which leaves out a shift
/// that every case has and the parts even in the gradient.
fn odd(numbers: &[f64; COUNT], parameter: Parameter, polarity: &str, axis: &str) -> f64 {
    let rise = numbers[place(parameter, polarity, axis, 1.0)];
    let fall = numbers[place(parameter, polarity, axis, -1.0)];
    (rise - fall) / (2.0 * parameter.size())
}

/// How much a measurement changes per unit of a linear gradient of one
/// parameter, for each polarity's fingers along x and along y, with the other
/// polarity's as they are, its figures in one unit (spec.py's `Sensitivity`
/// held them as quantities). It is linear in the direction: along a unit
/// vector (ux, uy) it is x ux + y uy, so the worst direction gives the length
/// of (x, y).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sensitivity {
    pub nmos_x: f64,
    pub nmos_y: f64,
    pub pmos_x: f64,
    pub pmos_y: f64,
}

impl Sensitivity {
    /// The NMOS fingers' worst, over the direction.
    pub fn nmos(&self) -> f64 {
        hypot(&[self.nmos_x, self.nmos_y])
    }

    /// The PMOS fingers' worst, over the direction.
    pub fn pmos(&self) -> f64 {
        hypot(&[self.pmos_x, self.pmos_y])
    }

    /// The most that a gradient of each polarity, each of size one in a
    /// direction of its own, changes the measurement by: the sum of the two
    /// polarities' worsts. The polarities' dopings, wells and responses to
    /// stress differ, so their gradients needn't be alike, and one gradient
    /// for both would let their parts cancel by the sign convention's
    /// accident.
    pub fn worst(&self) -> f64 {
        self.nmos() + self.pmos()
    }
}

/// A sensitivity to one parameter's gradients, and the unit of its figures:
/// the unit of the measurement's differences over the gradient's.
#[derive(Clone, PartialEq, Debug)]
pub struct Per {
    pub unit: String,
    pub sensitivity: Sensitivity,
}

/// A measurement's change per unit of a linear gradient across the block: of
/// threshold, per V/m (a measurement in volts gives a length, 1e-6 m being
/// 1 uV of it per mV/mm), and of current factor, per %/mm.
#[derive(Clone, PartialEq, Debug)]
pub struct GradientSensitivity {
    pub threshold: Per,
    pub current_factor: Per,
}

/// The sensitivities of a measurement whose values at the cases, in `CASES`'
/// order, are `numbers`, in their one unit, `stated` (`statistics::samples`):
/// each figure a part odd in a gradient (`odd`), in the unit of the values'
/// differences (`difference_unit`) over the gradient's (`Parameter::unit`),
/// combined as expressions (`quotient`): a gain's in V/V is per
/// (V/V)/(%/mm), and its level's, in dB, per dB/(%/mm). Refused, as a
/// QuantityError, of a unit that the registry doesn't read, or where a
/// quotient is no unit, the threshold's first.
pub fn sensitivity(numbers: &[f64; COUNT], stated: &str) -> Result<GradientSensitivity, Refusal> {
    let per = |parameter: Parameter| -> Result<Per, Refusal> {
        let unit = quantity::quotient(&quantity::difference_unit(stated)?, parameter.unit())?;
        let sensitivity = Sensitivity {
            nmos_x: odd(numbers, parameter, "nmos", "x"),
            nmos_y: odd(numbers, parameter, "nmos", "y"),
            pmos_x: odd(numbers, parameter, "pmos", "x"),
            pmos_y: odd(numbers, parameter, "pmos", "y"),
        };
        Ok(Per { unit, sensitivity })
    };
    Ok(GradientSensitivity {
        threshold: per(Parameter::Threshold)?,
        current_factor: per(Parameter::CurrentFactor)?,
    })
}

/// The length of the vector of `coordinates`, as CPython 3.12's `math.hypot`
/// computes it (Modules/mathmodule.c, `math_hypot` and `vector_norm`), its own
/// algorithm rather than libm's `hypot`: of their magnitudes, the infinity
/// where one is infinite, else NaN where one is NaN, else 0 or the one alone;
/// else each scaled by a power of two to below 1, squared exactly
/// (`exact_product`), and summed from 1 with each sum's rounding error and
/// each square's low part kept apart (`fast_sum`), which the square root of
/// that less 1 is corrected by to the first order, and scaled back. Where
/// the greatest magnitude is below 2^-1024, so that its scale would overflow,
/// each is divided by the least normal double first, and the length
/// multiplied by it.
pub fn hypot(coordinates: &[f64]) -> f64 {
    let mut magnitudes: Vec<f64> = coordinates.iter().map(|x| x.abs()).collect();
    let mut max = 0.0;
    let mut found_nan = false;
    for &x in &magnitudes {
        found_nan |= x.is_nan();
        if x > max {
            max = x;
        }
    }
    vector_norm(&mut magnitudes, max, found_nan)
}

/// CPython's `vector_norm` of magnitudes `vec`, of which `max` is the
/// greatest that isn't NaN, and `found_nan` whether one is NaN.
fn vector_norm(vec: &mut [f64], max: f64, found_nan: bool) -> f64 {
    if max.is_infinite() {
        return max;
    }
    if found_nan {
        // CPython's Py_NAN, (double)NAN: the quiet NaN of no payload.
        return f64::NAN;
    }
    if max == 0.0 || vec.len() <= 1 {
        return max;
    }
    let max_e = frexp_exponent(max);
    if max_e < -1023 {
        // When max_e < -1023, 2^-max_e would overflow.
        for x in vec.iter_mut() {
            *x /= f64::MIN_POSITIVE;
        }
        return f64::MIN_POSITIVE * vector_norm(vec, max / f64::MIN_POSITIVE, found_nan);
    }
    let scale = power_of_two(-max_e);
    let (mut csum, mut frac1, mut frac2) = (1.0, 0.0, 0.0);
    for &x in vec.iter() {
        let x = x * scale;
        let (square, low) = exact_product(x, x);
        let (sum, error) = fast_sum(csum, square);
        csum = sum;
        frac1 += low;
        frac2 += error;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let (square, low) = exact_product(-h, h);
    let (sum, error) = fast_sum(csum, square);
    csum = sum;
    frac1 += low;
    frac2 += error;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

/// The exponent that C's `frexp` gives of `x`, a positive finite double: the
/// e of x = m 2^e with m in [0.5, 1), of a subnormal too.
fn frexp_exponent(x: f64) -> i32 {
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased != 0 {
        return biased - 1022;
    }
    // A subnormal, its significand times 2^-1074, whose highest bit set is
    // at 63 less its leading zeros.
    let significand = bits & ((1 << 52) - 1);
    (63 - significand.leading_zeros() as i32) - 1073
}

/// 2^k, exactly, as C's `ldexp(1.0, k)` gives it, for k from -1024, a
/// subnormal, to 1023.
fn power_of_two(k: i32) -> f64 {
    debug_assert!((-1024..=1023).contains(&k), "2^{k} is out of range");
    if k >= -1022 {
        f64::from_bits(((k + 1023) as u64) << 52)
    } else {
        f64::from_bits(1 << (52 + (k + 1022)))
    }
}

/// CPython's `dl_fast_sum`: `a + b` and its rounding error, of `a` at least
/// as large as `b` (Ogita, Rump and Oishi's Algorithm 1.1).
fn fast_sum(a: f64, b: f64) -> (f64, f64) {
    let x = a + b;
    (x, (a - x) + b)
}

/// CPython's `dl_mul`, as it is built by default, with C's `fma`: `x * y`
/// and its rounding error, exactly (Ogita, Rump and Oishi's Algorithm 3.5).
fn exact_product(x: f64, y: f64) -> (f64, f64) {
    let z = x * y;
    (z, x.mul_add(y, -z))
}

#[cfg(test)]
#[path = "gradients_tests.rs"]
mod tests;
