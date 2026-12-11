// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a unit expression means: its kind, of the three that derived units
//! have, its dimension and its factor, the conversions between units and a
//! dimension's normative unit (proposals/done/units.md, "The registry" and
//! "Levels").
//!
//! A dimension is a product of base dimensions and of ratios, each to a
//! rational power. A quotient of two units of one dimension, as `V/V` or
//! `mV/V`, is a ratio of that dimension, which doesn't cancel to `1`: `V/V`,
//! `A/A` and `1` are three dimensions, and a ratio keeps its power degree. A
//! ratio is keyed by its dimension divided by the dimension's greatest
//! common exponent, which becomes the ratio's power: `V^2/V^2` is
//! `(V/V)^2`, a dimension apart from `V/V` and from `W/W`, as no conversion
//! of the three kinds turns one into the other. The level of a ratio, `dB`,
//! converts to no linear unit, as it doesn't say whether the ratio is of
//! amplitudes or of powers: a conversion that names which,
//! `Conversion::ratio_to_level` and `level_to_ratio`, takes it to and from
//! one.
//!
//! A factor keeps its power of ten apart, exactly, and a conversion scales a
//! value by a power of ten on its shortest decimal, by adding to the
//! decimal's exponent and reading the result, which rounds once: 37575 nm is
//! 37.575 um, the double that "37.575" reads as, at any power and with no
//! overflow between. A level's logarithm is taken in parts, the mantissa's
//! and the exponent's, so that nothing between overflows either. A unit's
//! exponents and powers of ten are bounded (`MOST_EXPONENT`, `MOST_DECADE`),
//! and every step of arithmetic on them is checked, so that no unit panics
//! and none costs more to convert than another.

use std::collections::BTreeMap;

use crate::Error;
use crate::expression::{self, Expr};
use crate::rational::Rational;
use crate::registry::{Meaning, Registry};

/// The largest exponent of a dimension in a unit, `m^99`.
const MOST_EXPONENT: i64 = 99;

/// The largest power of ten of a unit's factor, beyond the doubles' range.
const MOST_DECADE: i64 = 400;

/// The largest power of ten that a level's conversion to a linear unit
/// takes before the result is 0 or infinite in any unit.
const MOST_LEVEL_DECADE: f64 = 10_000.0;

const PAST_RANGE: &str = "an exponent or a power of ten past range";

/// A positive factor: a mantissa in [1, 10) times an exact power of ten.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Factor {
    mantissa: f64,
    decade: Rational,
}

impl Factor {
    pub const ONE: Factor = Factor {
        mantissa: 1.0,
        decade: Rational::ZERO,
    };

    /// 10^`exponent`.
    pub fn decade(exponent: i32) -> Factor {
        Factor {
            mantissa: 1.0,
            decade: Rational::integer(exponent.into()),
        }
    }

    /// `value`, a positive finite factor, its power of ten apart, as its
    /// shortest decimal writes it: 1000 is 10^3, 0.01 10^-2 and π/180
    /// 1.7453292519943295 × 10^-2.
    pub fn of(value: f64) -> Factor {
        let (mantissa, exponent) = decimal(value);
        Factor {
            mantissa: mantissa.parse().expect("{:e} writes a mantissa"),
            decade: Rational::integer(exponent),
        }
    }

    /// The factor of `mantissa`, positive and finite, times 10^`decade`,
    /// its mantissa in [1, 10).
    fn normal(mantissa: f64, decade: Rational) -> Option<Factor> {
        if !(mantissa.is_finite() && mantissa > 0.0) {
            return None;
        }
        if (1.0..10.0).contains(&mantissa) {
            return Some(Factor { mantissa, decade });
        }
        let (digits, exponent) = decimal(mantissa);
        Some(Factor {
            mantissa: digits.parse().ok()?,
            decade: decade.checked_add(Rational::integer(exponent))?,
        })
    }

    pub fn times(self, other: Factor) -> Option<Factor> {
        Factor::normal(
            self.mantissa * other.mantissa,
            self.decade.checked_add(other.decade)?,
        )
    }

    pub fn over(self, other: Factor) -> Option<Factor> {
        Factor::normal(
            self.mantissa / other.mantissa,
            self.decade.checked_sub(other.decade)?,
        )
    }

    pub fn pow(self, exponent: Rational) -> Option<Factor> {
        let decade = self.decade.checked_mul(exponent)?;
        if self.mantissa == 1.0 {
            return Some(Factor {
                mantissa: 1.0,
                decade,
            });
        }
        // In logarithms, so that a large exponent doesn't overflow.
        let log = self.mantissa.log10() * exponent.to_f64();
        let whole = log.floor();
        Factor::normal(
            10f64.powf(log - whole),
            decade.checked_add(Rational::integer(whole as i64))?,
        )
    }

    fn bounded(self) -> bool {
        // In i128, as a reduced denominator of many fractions is large.
        i128::from(self.decade.num()).abs()
            <= i128::from(MOST_DECADE) * i128::from(self.decade.den())
    }
}

/// `value`, finite and not 0, as a decimal: the mantissa's digits, signed,
/// and the exponent. A normal double's is its shortest round-trip decimal,
/// 37575 as ("3.7575", 4), which reads back as the double; a subnormal's,
/// whose shortest decimal identifies it but may be a percent off its value
/// (5e-324 for 4.94e-324), its value to 40 digits more.
fn decimal(value: f64) -> (String, i64) {
    let text = if value.is_normal() {
        format!("{value:e}")
    } else {
        format!("{value:.40e}")
    };
    let (mantissa, exponent) = text.split_once('e').expect("{:e} writes an exponent");
    (
        mantissa.to_string(),
        exponent.parse().expect("{:e} writes an integer exponent"),
    )
}

/// The double that the decimal `digits` × 10^`exponent` reads as, rounded
/// once: 0 or infinite past the doubles' range.
fn read(digits: &str, exponent: i64) -> f64 {
    format!("{digits}e{exponent}")
        .parse()
        .expect("a decimal parses")
}

/// How a value in one unit scales to another: times the one's mantissa,
/// over the other's, each 1 where the units differ by a power of ten alone,
/// and by a power of ten.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Scaling {
    from: f64,
    to: f64,
    decade: Rational,
}

impl Scaling {
    /// From a unit of factor `from` to one of factor `to`.
    fn between(from: Factor, to: Factor) -> Option<Scaling> {
        let (from_mantissa, to_mantissa) = if from.mantissa == to.mantissa {
            (1.0, 1.0)
        } else {
            (from.mantissa, to.mantissa)
        };
        Some(Scaling {
            from: from_mantissa,
            to: to_mantissa,
            decade: from.decade.checked_sub(to.decade)?,
        })
    }

    fn is_identity(self) -> bool {
        self.from == 1.0 && self.to == 1.0 && self.decade.is_zero()
    }

    /// `mantissa` times the one unit's mantissa, over the other's: a value
    /// at the other's reads exactly 1.
    fn mantissas(self, mantissa: f64) -> f64 {
        let mut mantissa = mantissa;
        if self.from != 1.0 {
            mantissa *= self.from;
        }
        if self.to != 1.0 {
            mantissa /= self.to;
        }
        mantissa
    }

    /// `value` scaled, then times 10^`more`: on its shortest decimal, by
    /// adding to its exponent, so that where the mantissa is 1 and the power
    /// whole the result is the double that the shifted decimal reads as, and
    /// otherwise the mantissas multiply in [1, 1000) before the shift, so
    /// that nothing overflows between. 0, infinities and NaN stay so.
    fn apply(self, value: f64, more: i64) -> f64 {
        if value == 0.0 || !value.is_finite() {
            return value;
        }
        let whole = self.decade.floor();
        let fraction = self
            .decade
            .checked_sub(Rational::integer(whole))
            .expect("a fraction of a bounded decade")
            .to_f64();
        let (digits, exponent) = decimal(value);
        let shift = exponent.saturating_add(whole).saturating_add(more);
        if self.from == 1.0 && self.to == 1.0 && fraction == 0.0 {
            return read(&digits, shift);
        }
        let mut mantissa: f64 = digits.parse().expect("{:e} writes a mantissa");
        if fraction != 0.0 {
            mantissa *= 10f64.powf(fraction);
        }
        let (digits, exponent) = decimal(self.mantissas(mantissa));
        read(&digits, shift.saturating_add(exponent))
    }

    /// log10 of `value`, positive, scaled: of the scaled value where it is
    /// a normal double, so that a value at the reference is exactly 0, and
    /// else in parts, the mantissa's and the exponent's, so that nothing
    /// between overflows or underflows.
    fn log10(self, value: f64) -> f64 {
        if value == 0.0 {
            return f64::NEG_INFINITY;
        }
        if !value.is_finite() {
            return value;
        }
        let scaled = self.apply(value, 0);
        if scaled.is_normal() {
            return scaled.log10();
        }
        let (digits, exponent) = decimal(value);
        let mantissa: f64 = digits.parse().expect("{:e} writes a mantissa");
        self.mantissas(mantissa).log10() + (exponent as f64 + self.decade.to_f64())
    }
}

/// A dimension: base dimensions, by their indices in the registry, and
/// ratios, by their keys, each to its power.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Dimension {
    base: BTreeMap<usize, Rational>,
    ratios: BTreeMap<Vec<(usize, i64)>, Rational>,
}

fn add<K: Ord + Clone>(
    to: &mut BTreeMap<K, Rational>,
    from: &BTreeMap<K, Rational>,
    power: Rational,
) -> Option<()> {
    for (key, exponent) in from {
        let sum = to
            .get(key)
            .copied()
            .unwrap_or(Rational::ZERO)
            .checked_add(exponent.checked_mul(power)?)?;
        if sum.is_zero() {
            to.remove(key);
        } else {
            to.insert(key.clone(), sum);
        }
    }
    Some(())
}

impl Dimension {
    pub fn base(index: usize) -> Dimension {
        Dimension {
            base: BTreeMap::from([(index, Rational::ONE)]),
            ratios: BTreeMap::new(),
        }
    }

    /// Whether it is no dimension, that of `1`.
    pub fn is_none(&self) -> bool {
        self.base.is_empty() && self.ratios.is_empty()
    }

    /// Whether it has a ratio, as `V/V` and `(V/V)*m` have.
    pub fn has_ratio(&self) -> bool {
        !self.ratios.is_empty()
    }

    /// Whether it is of ratios alone, as `V/V` or `(V/V)*(A/A)`.
    fn is_ratio(&self) -> bool {
        self.base.is_empty() && !self.ratios.is_empty()
    }

    /// The exponents of the `n` base dimensions, where it has no ratio.
    pub fn base_exponents(&self, n: usize) -> Option<Vec<Rational>> {
        if !self.ratios.is_empty() {
            return None;
        }
        Some(
            (0..n)
                .map(|i| self.base.get(&i).copied().unwrap_or(Rational::ZERO))
                .collect(),
        )
    }

    /// `self` times `other` to `power`.
    pub fn times(&self, other: &Dimension, power: Rational) -> Option<Dimension> {
        let mut result = self.clone();
        add(&mut result.base, &other.base, power)?;
        add(&mut result.ratios, &other.ratios, power)?;
        Some(result)
    }

    pub fn pow(&self, exponent: Rational) -> Option<Dimension> {
        Dimension::default().times(self, exponent)
    }

    /// The ratio of `of`, a dimension of base dimensions alone, to itself.
    fn ratio(of: &Dimension) -> Option<Dimension> {
        // The exponents over their least common denominator, as integers,
        // divided by their greatest common divisor, signed as the first.
        let lcm = of.base.values().try_fold(1i128, |lcm, e| {
            let den = i128::from(e.den());
            let mut a = lcm;
            let mut b = den;
            while b != 0 {
                (a, b) = (b, a % b);
            }
            lcm.checked_mul(den / a)
        })?;
        let scaled: Vec<(usize, i128)> = of
            .base
            .iter()
            .map(|(&i, e)| {
                Some((
                    i,
                    i128::from(e.num()).checked_mul(lcm / i128::from(e.den()))?,
                ))
            })
            .collect::<Option<_>>()?;
        let mut gcd = 0i128;
        for (_, n) in &scaled {
            let (mut a, mut b) = (gcd, n.abs());
            while b != 0 {
                (a, b) = (b, a % b);
            }
            gcd = a;
        }
        let sign = if scaled.first()?.1 < 0 { -1 } else { 1 };
        let key = scaled
            .iter()
            .map(|&(i, n)| Some((i, i64::try_from(n / (gcd * sign)).ok()?)))
            .collect::<Option<_>>()?;
        let power = Rational::new(i64::try_from(gcd * sign).ok()?, i64::try_from(lcm).ok()?)?;
        Some(Dimension {
            base: BTreeMap::new(),
            ratios: BTreeMap::from([(key, power)]),
        })
    }

    /// Its power degree: the sum of its base dimensions' degrees times
    /// their exponents, a ratio's the degree of its key times its power.
    pub fn degree(&self, registry: &Registry) -> Option<Rational> {
        let mut degree = Rational::ZERO;
        for (&i, exponent) in &self.base {
            degree = degree.checked_add(registry.dimensions[i].degree.checked_mul(*exponent)?)?;
        }
        for (key, power) in &self.ratios {
            let mut of = Rational::ZERO;
            for &(i, n) in key {
                of = of.checked_add(
                    registry.dimensions[i]
                        .degree
                        .checked_mul(Rational::integer(n))?,
                )?;
            }
            degree = degree.checked_add(of.checked_mul(*power)?)?;
        }
        Some(degree)
    }

    /// Whether each exponent, and each ratio's key's and power, is at most
    /// `MOST_EXPONENT` in size.
    fn bounded(&self) -> bool {
        let small = |e: &Rational| e.num().abs() <= MOST_EXPONENT && e.den() <= MOST_EXPONENT;
        self.base.values().all(small)
            && self.ratios.iter().all(|(key, power)| {
                small(power) && key.iter().all(|(_, n)| n.abs() <= MOST_EXPONENT)
            })
    }
}

/// How many decibels a decade of a unit of `degree` is: 20 for degree 1/2,
/// 10 for degree 1, and none for any other, which has no level.
pub fn multiplier(degree: Option<Rational>) -> Option<f64> {
    match degree? {
        d if d == Rational::HALF => Some(20.0),
        d if d == Rational::ONE => Some(10.0),
        _ => None,
    }
}

/// A unit that scales its dimension's normative unit: its value is the
/// normative value over the factor.
#[derive(Clone, PartialEq, Debug)]
pub struct Linear {
    pub dimension: Dimension,
    pub factor: Factor,
}

impl Linear {
    const ONE: Linear = Linear {
        dimension: Dimension {
            base: BTreeMap::new(),
            ratios: BTreeMap::new(),
        },
        factor: Factor::ONE,
    };

    pub fn scaled(&self, factor: Factor) -> Option<Linear> {
        Linear {
            dimension: self.dimension.clone(),
            factor: self.factor.times(factor)?,
        }
        .bounded()
    }

    fn times(&self, other: &Linear, power: Rational) -> Option<Linear> {
        let factor = if power == Rational::ONE {
            self.factor.times(other.factor)?
        } else {
            self.factor.times(other.factor.pow(power)?)?
        };
        Linear {
            dimension: self.dimension.times(&other.dimension, power)?,
            factor,
        }
        .bounded()
    }

    fn pow(&self, exponent: Rational) -> Option<Linear> {
        Linear {
            dimension: self.dimension.pow(exponent)?,
            factor: self.factor.pow(exponent)?,
        }
        .bounded()
    }

    /// Itself, where its exponents and its power of ten are in bounds.
    fn bounded(self) -> Option<Linear> {
        (self.dimension.bounded() && self.factor.bounded()).then_some(self)
    }
}

/// A level: of a dimension, or of a ratio of any (`dB`), over `per`, the
/// dimension of a density's denominator (none for a level alone), against
/// a reference in the normative unit of the level's dimension.
#[derive(Clone, PartialEq, Debug)]
pub struct Level {
    of: Option<Dimension>,
    per: Dimension,
    reference: Factor,
    /// Decibels per decade, where the level states its dimension.
    multiplier: Option<f64>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// A scale of a dimension's normative unit, `degC` in a compound among
    /// them, as a difference.
    Linear(Linear),
    /// An absolute temperature, `degC` alone, of the base dimension of that
    /// index.
    Absolute(usize),
    /// A level, alone or of a density.
    Level(Level),
    /// A difference of levels per unit of the denominator, a slope.
    Slope(Linear),
}

impl Kind {
    /// The dimension of a level's denominator, of a slope or a density, or
    /// none of a level alone; None of a linear unit or an absolute
    /// temperature.
    pub fn per(&self) -> Option<&Dimension> {
        match self {
            Kind::Level(level) => Some(&level.per),
            Kind::Slope(linear) => Some(&linear.dimension),
            Kind::Linear(_) | Kind::Absolute(_) => None,
        }
    }
}

/// A unit expression, as written, read and understood.
pub struct Unit {
    pub text: String,
    pub expr: Expr,
    pub kind: Kind,
}

impl Unit {
    pub fn parse(text: &str, registry: &Registry) -> Result<Unit, Error> {
        let expr = expression::parse(text, registry)?;
        let kind = kind(&expr, registry).map_err(|reason| Error::unit(text, &reason))?;
        Ok(Unit {
            text: text.to_string(),
            expr,
            kind,
        })
    }
}

/// What `expr` is: an absolute temperature, `degC` alone; a level alone or
/// over a unit, a density over `Hz` or `Hz^(1/2)` and else a slope; or
/// linear, where no level may stand.
fn kind(expr: &Expr, registry: &Registry) -> Result<Kind, String> {
    match expr.ungrouped() {
        Expr::Atom(atom) => match registry.meaning(&atom.symbol) {
            Meaning::Base(index) if registry.dimensions[*index].difference.is_some() => {
                return Ok(Kind::Absolute(*index));
            }
            Meaning::Level(reference) => {
                let (of, reference, multiplier) = match reference {
                    None => (None, Factor::ONE, None),
                    Some(linear) => (
                        Some(linear.dimension.clone()),
                        linear.factor,
                        multiplier(linear.dimension.degree(registry)),
                    ),
                };
                return Ok(Kind::Level(Level {
                    of,
                    per: Dimension::default(),
                    reference,
                    multiplier,
                }));
            }
            _ => {}
        },
        Expr::Quotient(numerator, denominator) => {
            if let Expr::Atom(atom) = numerator.ungrouped()
                && let Meaning::Level(reference) = registry.meaning(&atom.symbol)
            {
                let per = linear(denominator, registry)?;
                let root = registry.density.pow(Rational::HALF).ok_or(PAST_RANGE)?;
                if per.dimension != registry.density && per.dimension != root {
                    return Ok(Kind::Slope(per));
                }
                return Ok(Kind::Level(match reference {
                    None => Level {
                        of: None,
                        per: per.dimension,
                        reference: Factor::ONE.over(per.factor).ok_or(PAST_RANGE)?,
                        multiplier: None,
                    },
                    Some(linear) => {
                        let of = linear
                            .dimension
                            .times(&per.dimension, -Rational::ONE)
                            .ok_or(PAST_RANGE)?;
                        let multiplier = multiplier(of.degree(registry))
                            .ok_or_else(|| format!("{expr} has a power degree of no level"))?;
                        Level {
                            of: Some(of),
                            per: per.dimension,
                            reference: linear.factor.over(per.factor).ok_or(PAST_RANGE)?,
                            multiplier: Some(multiplier),
                        }
                    }
                }));
            }
        }
        _ => {}
    }
    Ok(Kind::Linear(linear(expr, registry)?))
}

/// What a linear expression is: a symbol's prefix belongs to it, and its
/// exponent applies to both; a quotient of two units of one dimension is a
/// ratio of it; `degC` reads as a difference. Refused past the bounds of
/// exponents and powers of ten.
fn linear(expr: &Expr, registry: &Registry) -> Result<Linear, String> {
    let linear = match expr {
        Expr::One => Linear::ONE,
        Expr::Atom(atom) => {
            let unit = match registry.meaning(&atom.symbol) {
                Meaning::Base(index) | Meaning::Difference(index) => Linear {
                    dimension: Dimension::base(*index),
                    factor: Factor::ONE,
                },
                Meaning::Normative(linear) | Meaning::Scale(linear) => linear.clone(),
                Meaning::Level(_) => {
                    return Err(format!(
                        "{} stands alone or over a unit, as dBm or dBm/Hz",
                        atom.symbol
                    ));
                }
            };
            match &atom.prefix {
                None => unit,
                Some(prefix) => unit
                    .scaled(Factor::decade(prefix.exponent))
                    .ok_or(PAST_RANGE)?,
            }
        }
        Expr::Power(base, exponent) => linear(base, registry)?.pow(*exponent).ok_or(PAST_RANGE)?,
        Expr::Product(factors) => {
            let mut product = Linear::ONE;
            for factor in factors {
                product = product
                    .times(&linear(factor, registry)?, Rational::ONE)
                    .ok_or(PAST_RANGE)?;
            }
            product
        }
        Expr::Quotient(numerator, denominator) => {
            let numerator = linear(numerator, registry)?;
            let denominator = linear(denominator, registry)?;
            let ratio = numerator.dimension == denominator.dimension
                && numerator.dimension.ratios.is_empty()
                && !numerator.dimension.base.is_empty();
            if ratio {
                Linear {
                    dimension: Dimension::ratio(&numerator.dimension).ok_or(PAST_RANGE)?,
                    factor: numerator
                        .factor
                        .over(denominator.factor)
                        .ok_or(PAST_RANGE)?,
                }
                .bounded()
                .ok_or(PAST_RANGE)?
            } else {
                numerator
                    .times(&denominator, -Rational::ONE)
                    .ok_or(PAST_RANGE)?
            }
        }
        Expr::Group(inner) => linear(inner, registry)?,
    };
    Ok(linear)
}

/// A conversion from one unit to another.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conversion {
    Identity,
    Scale(Scaling),
    /// To a level: the value scaled to the level's reference, then its
    /// logarithm times the multiplier.
    ToLevel(Scaling, f64),
    /// From a level: 10 to the value over the multiplier, scaled from the
    /// level's reference.
    FromLevel(Scaling, f64),
    Shift(f64),
}

impl Conversion {
    /// From a ratio, a value of `from`, a linear unit of no dimension (`1`,
    /// `%`) or of ratios alone (`V/V`, `mV/V`, `F/F`), to its level in the
    /// level of a ratio, `dB`, at `multiplier` decibels a decade, which its
    /// caller chooses whatever the ratio's own power degree, as
    /// `amplitude_db` (20) and `power_db` (10) do: the ratio scaled to `1`,
    /// then its logarithm, as `plan` converts a linear value to a level. None
    /// of any other unit.
    pub fn ratio_to_level(from: &Unit, multiplier: f64) -> Option<Conversion> {
        let Kind::Linear(linear) = &from.kind else {
            return None;
        };
        if !(linear.dimension.is_none() || linear.dimension.is_ratio()) {
            return None;
        }
        Some(Conversion::ToLevel(
            Scaling::between(linear.factor, Factor::ONE)?,
            multiplier,
        ))
    }

    /// From a value of `from`, the level of a ratio, `dB`, to the ratio in
    /// `1`, at `multiplier` decibels a decade: what `amplitude_ratio` (20)
    /// and `power_ratio` (10) take. None of any other unit.
    pub fn level_to_ratio(from: &Unit, multiplier: f64) -> Option<Conversion> {
        match &from.kind {
            Kind::Level(level) if level.of.is_none() && level.per.is_none() => Some(
                Conversion::FromLevel(Scaling::between(level.reference, Factor::ONE)?, multiplier),
            ),
            _ => None,
        }
    }

    /// `value` converted; None for a negative value that a level would hold,
    /// as a level is of a magnitude, however small. Zero converts to a level
    /// of -inf, and NaN to NaN.
    pub fn apply(self, value: f64) -> Option<f64> {
        match self {
            Conversion::Identity => Some(value),
            Conversion::Scale(scaling) => Some(scaling.apply(value, 0)),
            Conversion::ToLevel(scaling, multiplier) => {
                if value < 0.0 {
                    return None;
                }
                Some(multiplier * scaling.log10(value))
            }
            Conversion::FromLevel(scaling, multiplier) => {
                let decades = value / multiplier;
                if decades.is_nan() {
                    return Some(decades);
                }
                if decades < -MOST_LEVEL_DECADE {
                    return Some(0.0);
                }
                if decades > MOST_LEVEL_DECADE {
                    return Some(f64::INFINITY);
                }
                // The whole decades apart, toward 0, so that a small
                // residual keeps its precision: 0 is the reference itself.
                let whole = decades.trunc();
                Some(scaling.apply(10f64.powf(decades - whole), whole as i64))
            }
            Conversion::Shift(shift) => Some(value + shift),
        }
    }
}

impl Level {
    /// Decibels per decade of a linear unit of `dimension` in this level,
    /// or why it has none: a level against a reference converts to and from
    /// its linear unit, and the level of a ratio, `dB`, alone or of a
    /// density, to none, as it doesn't say whether the ratio is of
    /// amplitudes or of powers (decisions/specs.md, "Arithmetic on
    /// quantities follows its operands' kinds, ...").
    fn multiplier_for(&self, dimension: &Dimension, registry: &Registry) -> Result<f64, String> {
        match &self.of {
            Some(of) if of == dimension => Ok(self
                .multiplier
                .expect("a level of a dimension has a multiplier")),
            Some(_) => Err("it is a level of another dimension".to_string()),
            None => Err(format!(
                "{} is the level of a ratio, which doesn't say whether the ratio is of \
                 amplitudes or of powers, and converts to no linear unit",
                registry.ratio_level
            )),
        }
    }
}

/// The conversion from `from` to `to`, or why there is none.
pub fn plan(from: &Unit, to: &Unit, registry: &Registry) -> Result<Conversion, Error> {
    let refused = |reason: &str| {
        Error(format!(
            "{:?} doesn't convert to {:?}: {reason}",
            from.text, to.text
        ))
    };
    let scaling = |a: Factor, b: Factor| Scaling::between(a, b).ok_or_else(|| refused(PAST_RANGE));
    match (&from.kind, &to.kind) {
        (Kind::Linear(a), Kind::Linear(b)) if a.dimension == b.dimension => {
            Ok(scale(scaling(a.factor, b.factor)?))
        }
        (Kind::Linear(_), Kind::Linear(_)) => Err(refused("they are of different dimensions")),
        (Kind::Absolute(a), Kind::Absolute(b)) if a == b => Ok(Conversion::Identity),
        (Kind::Absolute(index), _) | (_, Kind::Absolute(index)) => Err(refused(&format!(
            "{} alone is an absolute temperature, which converts to no other unit; its \
             differences are in {}",
            registry.dimensions[*index].unit,
            registry.dimensions[*index]
                .difference
                .as_deref()
                .expect("an absolute temperature has differences")
        ))),
        (Kind::Linear(a), Kind::Level(level)) => {
            match level.multiplier_for(&a.dimension, registry) {
                Ok(multiplier) => Ok(Conversion::ToLevel(
                    scaling(a.factor, level.reference)?,
                    multiplier,
                )),
                Err(reason) => Err(refused(&reason)),
            }
        }
        (Kind::Level(level), Kind::Linear(b)) => {
            match level.multiplier_for(&b.dimension, registry) {
                Ok(multiplier) => Ok(Conversion::FromLevel(
                    scaling(level.reference, b.factor)?,
                    multiplier,
                )),
                Err(reason) => Err(refused(&reason)),
            }
        }
        (Kind::Level(a), Kind::Level(b)) => match (&a.of, &b.of) {
            (Some(x), Some(y)) if x == y => {
                if a.reference == b.reference {
                    return Ok(Conversion::Identity);
                }
                let multiplier = a
                    .multiplier
                    .expect("a level of a dimension has a multiplier");
                Ok(Conversion::Shift(
                    multiplier * scaling(a.reference, b.reference)?.log10(1.0),
                ))
            }
            (None, None) if a.per == b.per && a.reference == b.reference => {
                Ok(Conversion::Identity)
            }
            (None, None) if a.per == b.per => Err(refused(&format!(
                "a density of {} converts to no other unit, as the level of a ratio doesn't say \
                 whether the ratio is of amplitudes or of powers",
                registry.ratio_level
            ))),
            _ => Err(refused("they are levels of different dimensions")),
        },
        (Kind::Slope(a), Kind::Slope(b)) if a.dimension == b.dimension => {
            Ok(scale(scaling(b.factor, a.factor)?))
        }
        (Kind::Slope(_), _) | (_, Kind::Slope(_)) => Err(refused(
            "a slope, a difference of levels per unit, converts only to a slope over a unit of \
             the same dimension",
        )),
    }
}

/// How a figure draws a value of `from` on an axis in `to` where `plan`
/// converts none: a ratio's value, of a unit of ratios alone, as `V/V` or
/// `W/W`, or a density of one, as `(W/W)/Hz`, onto an axis in the level of
/// a ratio over the same denominator, `dB` or `dB/Hz`, or back, at the
/// ratio's own power degree, 20 log10 of `V/V` and 10 log10 of `W/W`, as a
/// measurement type's plot of a gain in dB, which the type computes itself,
/// draws it. Only a figure draws so (`crate::plotted`); a spec's value in
/// dB and a linear value share no conversion.
pub fn plotted(from: &Unit, to: &Unit, registry: &Registry) -> Option<Conversion> {
    match (&from.kind, &to.kind) {
        (Kind::Linear(a), Kind::Level(level)) if level.of.is_none() => Some(Conversion::ToLevel(
            Scaling::between(a.factor, level.reference)?,
            level.drawn_multiplier(&a.dimension, registry)?,
        )),
        (Kind::Level(level), Kind::Linear(b)) if level.of.is_none() => Some(Conversion::FromLevel(
            Scaling::between(level.reference, b.factor)?,
            level.drawn_multiplier(&b.dimension, registry)?,
        )),
        _ => None,
    }
}

impl Level {
    /// Decibels per decade at which a figure draws a linear value of
    /// `dimension` on an axis in this level of a ratio (`plotted`): where
    /// the value over this level's denominator is a ratio, its own power
    /// degree's, 20 of `V/V` and of `(V/V)/Hz^(1/2)`'s amplitude, 10 of
    /// `W/W` and `(W/W)/Hz`; None otherwise.
    fn drawn_multiplier(&self, dimension: &Dimension, registry: &Registry) -> Option<f64> {
        let ratio = dimension.times(&self.per, Rational::ONE)?;
        if !ratio.is_ratio() {
            return None;
        }
        multiplier(dimension.degree(registry))
    }
}

fn scale(scaling: Scaling) -> Conversion {
    if scaling.is_identity() {
        Conversion::Identity
    } else {
        Conversion::Scale(scaling)
    }
}

/// The normative unit of `dimension`: the unit that the registry names for
/// it, a base dimension's, `K` for a temperature's, or a normative unit's
/// (`W` of `V*A` and of `kg*m^2/s^3`); else its ratios, each `X/X` for the
/// normative unit `X` of its key, then the composition's units, each to its
/// power, a negative one in the denominator, and a positive power of one
/// whose inverse a unit names as that unit's in the denominator (`Hz` for
/// `s`). It is the same for every spelling of a dimension: `V/(%/mm)` and
/// `V*m` are `V*m`.
pub fn normative(dimension: &Dimension, registry: &Registry) -> Result<String, String> {
    if dimension.is_none() {
        return Ok("1".to_string());
    }
    if let Some((_, symbol)) = registry.named.iter().find(|(d, _)| d == dimension) {
        return Ok(symbol.clone());
    }
    // A ratio alone, to no power, needs no parentheses: V/V.
    if dimension.base.is_empty()
        && let [(key, power)] = dimension.ratios.iter().collect::<Vec<_>>()[..]
        && *power == Rational::ONE
    {
        let unit = factor(normative(&ratio_of(key), registry)?);
        return Ok(format!("{unit}/{unit}"));
    }
    let mut numerator: Vec<String> = Vec::new();
    let mut denominator: Vec<String> = Vec::new();
    let mut place = |factor: String, power: Rational| {
        if power.num() > 0 {
            numerator.push(powered(factor, power));
        } else {
            denominator.push(powered(factor, -power));
        }
    };
    for (key, power) in &dimension.ratios {
        let unit = factor(normative(&ratio_of(key), registry)?);
        place(format!("({unit}/{unit})"), *power);
    }
    let exponents = dimension
        .base_exponents(registry.dimensions.len())
        .unwrap_or_else(|| {
            let mut base = dimension.clone();
            base.ratios.clear();
            base.base_exponents(registry.dimensions.len())
                .expect("a dimension without its ratios has none")
        });
    for (j, composing) in registry.composition.iter().enumerate() {
        let mut power = Rational::ZERO;
        for (i, exponent) in exponents.iter().enumerate() {
            power = power
                .checked_add(
                    exponent
                        .checked_mul(registry.inverse[i][j])
                        .ok_or(PAST_RANGE)?,
                )
                .ok_or(PAST_RANGE)?;
        }
        if power.is_zero() {
            continue;
        }
        match &composing.inverse {
            Some(inverse) if power.num() > 0 => place(inverse.clone(), -power),
            _ => place(composing.symbol.clone(), power),
        }
    }
    let text = if numerator.is_empty() {
        "1".to_string()
    } else {
        numerator.join("*")
    };
    match denominator.len() {
        0 => Ok(text),
        1 => Ok(format!("{text}/{}", denominator[0])),
        _ => Ok(format!("{text}/({})", denominator.join("*"))),
    }
}

/// The dimension of a ratio's key, of which it is a ratio.
fn ratio_of(key: &[(usize, i64)]) -> Dimension {
    Dimension {
        base: key
            .iter()
            .map(|&(i, n)| (i, Rational::integer(n)))
            .collect(),
        ratios: BTreeMap::new(),
    }
}

/// `unit` where a factor stands: in parentheses if it is a product or a
/// quotient.
fn factor(unit: String) -> String {
    if unit.contains(['*', '/']) {
        format!("({unit})")
    } else {
        unit
    }
}

/// `factor` to `power`, positive: itself at 1, else with its exponent.
fn powered(factor: String, power: Rational) -> String {
    if power == Rational::ONE {
        factor
    } else if power.is_integer() {
        format!("{factor}^{power}")
    } else {
        format!("{factor}^({power})")
    }
}

impl Kind {
    /// The linear dimension of a level's values, None for the level of a
    /// ratio; a slope's denominator's.
    pub fn level_dimension(&self) -> Option<&Dimension> {
        match self {
            Kind::Level(level) => level.of.as_ref(),
            Kind::Slope(per) => Some(&per.dimension),
            _ => None,
        }
    }
}
