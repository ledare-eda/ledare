// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A checked expression evaluated over a plot's rows: a look's column
//! (proposals/done/looks.md, step 13; "Columns"), the evaluator's second walk of
//! a checked tree beside `evaluate`, of the same checked tree, so that a
//! column's units are a formula's.
//!
//! - **Its names are rows or values**: a plot's vector or a column before
//!   it, a value at each row, real or complex, as `Given::Rows`; or a value
//!   that every row reads alike, a formula's or a word's, as `Given::Value`.
//!   The names' units and whether each is complex are the scope's
//!   (`Units`, of the same map), which the tree was checked against.
//! - **Row *i* of a node reads row *i* of its operands and nothing else**:
//!   no word reads along the axis.
//! - **A complex value**, an AC plot's vectors', is two parts at each row:
//!   `+`, `-`, `*` and `/` of complex values are complex arithmetic, a
//!   quotient by Smith's method, as numpy's is, and a whole power repeated
//!   multiplication; `abs`, `phase`, `real` and `imag` give a real value of
//!   it, by the evaluator's one dispatch of each function (`dispatch`).
//! - **A row out of an operation's domain is what IEEE arithmetic gives
//!   it**, as numpy gives it: a quotient by 0 is infinite or NaN, a
//!   logarithm of 0 is -inf and of a negative value NaN, and a level of a
//!   negative ratio NaN. A transient's first row often holds a node at 0 V,
//!   so that a refusal would refuse `v(net("out")) / v(net("inp"))` of every transient
//!   that starts from rest. An evaluation fails only where its scope lacks a
//!   name, gives one of another length than the plot's or that is complex
//!   where it was checked real, or gives a value that doesn't convert to the
//!   unit that it was checked in.

use std::collections::BTreeMap;
use std::fmt;

use super::{Arguments, Binary, Checked, Error, Exponent, Function, Step, Units, Value};
use super::{dispatch, raise, scales};
use crate::conversion;
use crate::unit::Conversion;

/// A column's rows: each row's value, or of a complex column each row's
/// real and imaginary parts.
#[derive(Clone, Debug, PartialEq)]
pub enum Series {
    Real(Vec<f64>),
    Complex { real: Vec<f64>, imaginary: Vec<f64> },
}

impl Series {
    /// Its rows' count.
    pub fn len(&self) -> usize {
        match self {
            Series::Real(values) => values.len(),
            Series::Complex { real, .. } => real.len(),
        }
    }

    /// Whether it has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether its values are complex.
    pub fn is_complex(&self) -> bool {
        matches!(self, Series::Complex { .. })
    }

    /// Its real parts and its imaginary parts, a real series' of no
    /// imaginary part, as an AC plot's table writes a real column.
    pub fn parts(self) -> (Vec<f64>, Vec<f64>) {
        match self {
            Series::Real(values) => {
                let zeros = vec![0.0; values.len()];
                (values, zeros)
            }
            Series::Complex { real, imaginary } => (real, imaginary),
        }
    }
}

/// What a name gives a column: one value, which every row reads alike, or
/// its rows, each in `unit`.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Value(Value),
    Rows { series: Series, unit: String },
}

impl Given {
    /// Its unit.
    pub fn unit(&self) -> &str {
        match self {
            Given::Value(value) => &value.unit,
            Given::Rows { unit, .. } => unit,
        }
    }

    /// Whether its values are complex.
    pub fn complex(&self) -> bool {
        matches!(
            self,
            Given::Rows {
                series: Series::Complex { .. },
                ..
            }
        )
    }
}

/// The names that a column reads, by their paths' parts: what checks it,
/// each name's unit and whether it is complex, and what evaluates it.
pub type Names = BTreeMap<Vec<String>, Given>;

impl Units for Names {
    fn unit(&self, name: &[String]) -> Option<String> {
        self.get(name).map(|given| given.unit().to_string())
    }

    fn complex(&self, name: &[String]) -> bool {
        self.get(name).is_some_and(Given::complex)
    }
}

/// `checked`'s rows, `rows` of them, of `names`, the scope that it was
/// checked against: each row's value in its checked unit, complex where the
/// tree is; an error where the scope lacks a name, or gives one of another
/// length, complex where it was checked real or the other way, or that
/// doesn't convert to the unit that the name was checked in.
pub fn evaluate_rows<L: Clone + fmt::Display>(
    checked: &Checked<L>,
    names: &Names,
    rows: usize,
) -> Result<Series, Error<L>> {
    walk(checked, names, rows)
}

fn walk<L: Clone + fmt::Display>(
    node: &Checked<L>,
    names: &Names,
    rows: usize,
) -> Result<Series, Error<L>> {
    let fail = |message: String| Error {
        at: node.at.clone(),
        message,
    };
    let operand = |child: &Checked<L>, convert: Conversion| -> Result<Series, Error<L>> {
        converted(walk(child, names, rows)?, convert).map_err(|message| Error {
            at: child.at.clone(),
            message,
        })
    };
    let series = match &node.step {
        Step::Constant(value) => Series::Real(vec![*value; rows]),
        Step::Name(path) => named(node, path, names, rows).map_err(fail)?,
        Step::Negate(child) => each(walk(child, names, rows)?, |x| -x),
        Step::Convert {
            operand: child,
            convert,
        } => operand(child, *convert)?,
        Step::Binary {
            op,
            logarithmic,
            left,
            right,
            convert,
        } => binary(
            *op,
            *logarithmic,
            operand(left, convert[0])?,
            operand(right, convert[1])?,
        ),
        // A value in dB to a power, its dB times the exponent, as the
        // scalar walk raises one.
        Step::Power {
            base,
            convert,
            exponent,
            logarithmic: true,
        } => {
            let Series::Real(b) = operand(base, *convert)? else {
                return Err(fail("a value in dB is real".to_string()));
            };
            match exponent {
                Exponent::Constant(e) => {
                    let e = e.to_f64();
                    Series::Real(b.into_iter().map(|b| b * e).collect())
                }
                Exponent::Evaluated(exponent, convert) => {
                    let Series::Real(e) = operand(exponent, *convert)? else {
                        return Err(fail("an exponent is real".to_string()));
                    };
                    Series::Real(b.into_iter().zip(e).map(|(b, e)| b * e).collect())
                }
            }
        }
        Step::Power {
            base,
            convert,
            exponent,
            logarithmic: false,
        } => {
            let base = operand(base, *convert)?;
            match exponent {
                Exponent::Constant(e) => match base {
                    Series::Real(values) => {
                        Series::Real(values.into_iter().map(|x| raise(x, *e)).collect())
                    }
                    Series::Complex { real, imaginary } => {
                        // The checker gives a complex value a whole power
                        // alone.
                        let n = e.num();
                        let mut powered = (Vec::with_capacity(rows), Vec::with_capacity(rows));
                        for (re, im) in real.into_iter().zip(imaginary) {
                            let (re, im) = whole_power((re, im), n);
                            powered.0.push(re);
                            powered.1.push(im);
                        }
                        Series::Complex {
                            real: powered.0,
                            imaginary: powered.1,
                        }
                    }
                },
                Exponent::Evaluated(exponent, convert) => {
                    let Series::Real(e) = operand(exponent, *convert)? else {
                        return Err(fail("an exponent is real".to_string()));
                    };
                    let Series::Real(b) = base else {
                        return Err(fail("a number's power of a complex base".to_string()));
                    };
                    Series::Real(b.into_iter().zip(e).map(|(b, e)| b.powf(e)).collect())
                }
            }
        }
        Step::Call {
            function: Function::ToDecibels(_) | Function::FromDecibels(_),
            args,
        } => {
            let (arg, convert) = &args[0];
            let Series::Real(values) = walk(arg, names, rows)? else {
                return Err(fail("a level is of a real value".to_string()));
            };
            Series::Real(
                values
                    .into_iter()
                    .map(|x| convert.apply(x).unwrap_or(f64::NAN))
                    .collect(),
            )
        }
        Step::Call { function, args } => {
            let mut series = Vec::with_capacity(args.len());
            for (arg, convert) in args {
                series.push(operand(arg, *convert)?);
            }
            Series::Real(call(*function, &series, rows))
        }
    };
    if series.is_complex() != node.complex {
        return Err(fail(format!(
            "the rows are {}, where the expression was checked {}",
            if series.is_complex() {
                "complex"
            } else {
                "real"
            },
            if node.complex { "complex" } else { "real" }
        )));
    }
    Ok(series)
}

/// The rows of the name `path`, of `node`, as `names` gives it, in the
/// node's unit: a value at every row, or its rows, converted where they are
/// of another unit; or why it gives none.
fn named<L>(
    node: &Checked<L>,
    path: &[String],
    names: &Names,
    rows: usize,
) -> Result<Series, String> {
    let dotted = path.join(".");
    let given = names
        .get(path)
        .ok_or_else(|| format!("no value is named {dotted} here"))?;
    let convert = if given.unit() == node.unit {
        Conversion::Identity
    } else {
        conversion(given.unit(), &node.unit).map_err(|error| {
            format!(
                "{dotted} is in {}, which doesn't convert to {}, its unit as checked: {error}",
                given.unit(),
                node.unit
            )
        })?
    };
    if given.complex() != node.complex {
        return Err(format!(
            "{dotted} is {}, where it was checked {}",
            if given.complex() { "complex" } else { "real" },
            if node.complex { "complex" } else { "real" }
        ));
    }
    match given {
        Given::Value(value) => {
            let converted = convert.apply(value.value).ok_or_else(|| {
                format!(
                    "{dotted} is {} {}, which has no level in {}, its unit as checked: a level \
                     is of a magnitude",
                    value.value, value.unit, node.unit
                )
            })?;
            Ok(Series::Real(vec![converted; rows]))
        }
        Given::Rows { series, .. } => {
            if series.len() != rows {
                return Err(format!(
                    "{dotted} has {} rows, and the plot {rows}",
                    series.len()
                ));
            }
            converted(series.clone(), convert)
        }
    }
}

/// `series` converted by `convert`, row by row: a complex series' two parts
/// by a scale alone, as the checker holds; a row that has no level, a
/// negative ratio's, NaN.
fn converted(series: Series, convert: Conversion) -> Result<Series, String> {
    if convert == Conversion::Identity {
        return Ok(series);
    }
    let apply = |x: f64| convert.apply(x).unwrap_or(f64::NAN);
    match series {
        Series::Real(values) => Ok(Series::Real(values.into_iter().map(apply).collect())),
        Series::Complex { real, imaginary } => {
            if !scales(convert) {
                return Err(super::COMPLEX_SCALES.to_string());
            }
            Ok(Series::Complex {
                real: real.into_iter().map(apply).collect(),
                imaginary: imaginary.into_iter().map(apply).collect(),
            })
        }
    }
}

/// `series` with `f` of each value, of each part of a complex series.
fn each(series: Series, f: impl Fn(f64) -> f64) -> Series {
    match series {
        Series::Real(values) => Series::Real(values.into_iter().map(f).collect()),
        Series::Complex { real, imaginary } => Series::Complex {
            real: real.into_iter().map(&f).collect(),
            imaginary: imaginary.into_iter().map(&f).collect(),
        },
    }
}

/// `a op b`, row by row: of real rows by IEEE arithmetic, of values in dB
/// and of levels, `logarithmic`, by ratio, a product their dB added and a
/// quotient their dB subtracted, as the scalar walk composes them; and where
/// either is complex as complex values, a real row of no imaginary part.
fn binary(op: Binary, logarithmic: bool, a: Series, b: Series) -> Series {
    match (a, b) {
        (Series::Real(a), Series::Real(b)) => Series::Real(
            a.into_iter()
                .zip(b)
                .map(|(a, b)| match (op, logarithmic) {
                    (Binary::Add, _) => a + b,
                    (Binary::Subtract, _) => a - b,
                    (Binary::Multiply, true) => a + b,
                    (Binary::Multiply, false) => a * b,
                    (Binary::Divide, true) => a - b,
                    (Binary::Divide, false) => a / b,
                    (Binary::Power, _) => unreachable!("a power is a step of its own"),
                })
                .collect(),
        ),
        (a, b) => {
            let ((ar, ai), (br, bi)) = (a.parts(), b.parts());
            let mut real = Vec::with_capacity(ar.len());
            let mut imaginary = Vec::with_capacity(ar.len());
            for row in 0..ar.len() {
                let (x, y) = ((ar[row], ai[row]), (br[row], bi[row]));
                let (re, im) = match op {
                    Binary::Add => (x.0 + y.0, x.1 + y.1),
                    Binary::Subtract => (x.0 - y.0, x.1 - y.1),
                    Binary::Multiply => product(x, y),
                    Binary::Divide => quotient(x, y),
                    Binary::Power => unreachable!("a power is a step of its own"),
                };
                real.push(re);
                imaginary.push(im);
            }
            Series::Complex { real, imaginary }
        }
    }
}

/// The product of two complex values.
fn product(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

/// The quotient of two complex values, by Smith's method (R. L. Smith,
/// "Algorithm 116: Complex division", Communications of the ACM 5(8), 1962),
/// which scales by the larger part of the divisor so that no intermediate
/// overflows where the quotient doesn't, as numpy divides; a quotient by 0
/// is infinite or NaN in each part.
fn quotient(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (re, im) = b;
    if re.abs() >= im.abs() {
        if re == 0.0 && im == 0.0 {
            return (a.0 / re.abs(), a.1 / re.abs());
        }
        let ratio = im / re;
        let scale = 1.0 / (re + im * ratio);
        ((a.0 + a.1 * ratio) * scale, (a.1 - a.0 * ratio) * scale)
    } else {
        let ratio = re / im;
        let scale = 1.0 / (im + re * ratio);
        ((a.0 * ratio + a.1) * scale, (a.1 * ratio - a.0) * scale)
    }
}

/// `z` to the whole power `n`, by repeated squaring; a negative power the
/// quotient of 1 by the positive one, and the power 0 is 1.
fn whole_power(z: (f64, f64), n: i64) -> (f64, f64) {
    let mut result = (1.0, 0.0);
    let mut base = z;
    let mut left = n.unsigned_abs();
    while left > 0 {
        if left & 1 == 1 {
            result = product(result, base);
        }
        left >>= 1;
        if left > 0 {
            base = product(base, base);
        }
    }
    if n < 0 {
        quotient((1.0, 0.0), result)
    } else {
        result
    }
}

/// `function`'s rows of `args`, each converted as its call takes it: of one
/// complex argument its magnitude, phase or part at each row, else of real
/// ones, by the evaluator's one dispatch of each function.
fn call(function: Function, args: &[Series], rows: usize) -> Vec<f64> {
    if let [Series::Complex { real, imaginary }] = args {
        return (0..rows)
            .map(|row| dispatch(function, Arguments::Complex(real[row], imaginary[row])))
            .collect();
    }
    let mut xs = vec![0.0; args.len()];
    (0..rows)
        .map(|row| {
            for (x, arg) in xs.iter_mut().zip(args) {
                *x = match arg {
                    Series::Real(values) => values[row],
                    Series::Complex { real, .. } => real[row],
                };
            }
            dispatch(function, Arguments::Real(&xs))
        })
        .collect()
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
