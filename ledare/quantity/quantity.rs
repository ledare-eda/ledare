// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Quantities and their units (proposals/done/units.md, "The library";
//! decisions/specs.md, "Quantities and units"): the registry
//! (registry.txtpb, compiled in), the grammar of unit expressions
//! (expression.rs), dimensions, power degrees and conversions of the three
//! kinds (unit.rs), products, quotients and powers of unit expressions, and
//! the evaluator of expressions of quantities (evaluator.rs), which a file's
//! parser builds as a tree. Python reaches it through
//! `ledare.quantity._quantity`; there is no second implementation.
//!
//! Every function takes units as their expressions, as files write them, and
//! refuses one that the grammar or the registry doesn't read. Two units are
//! of the same dimension where a value converts from one to the other: `V`
//! and `mV`, `dBm` and `W`, `dBm/Hz` and `W/Hz`, `mK` and `K`, `dB/K` and
//! `dB/mK`, and, as like units cancel, `V/V`, `A/A`, `%` and `1`; not `V/V`
//! and `dB`, which doesn't say whether its ratio is of amplitudes or of
//! powers, `degC` and `K`, `LSB` and `A`. Every conversion increases with
//! the value, so that a comparison in one unit holds in the other.

pub mod evaluator;
mod expression;
mod rational;
mod registry;
mod unit;

use std::fmt;

use quantity_rust_proto::ledare::Quantity;

pub use rational::Rational;
use registry::registry;
use unit::{Kind, Unit};

/// The dimension option's word for a field whose dimension differs from
/// record to record.
pub const ANY: &str = "any";

/// Why a unit isn't read, or a value doesn't convert.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

impl Error {
    fn unit(text: &str, reason: &str) -> Error {
        Error(format!("unit {text:?}: {reason}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn parse(unit: &str) -> Result<Unit, Error> {
    Unit::parse(unit, registry())
}

/// Ok where `unit` is a unit expression that the registry reads.
pub fn check_unit(unit: &str) -> Result<(), Error> {
    parse(unit).map(|_| ())
}

/// `value` in `from` converted to `to`: by its factor between units of a
/// dimension, to and from a level of it, between levels of one dimension,
/// and between slopes over units of one dimension. Zero converts to a level
/// of -inf, and a negative value to no level: an error.
pub fn convert(value: f64, from: &str, to: &str) -> Result<f64, Error> {
    let (from, to) = (parse(from)?, parse(to)?);
    unit::plan(&from, &to, registry())?
        .apply(value)
        .ok_or_else(|| {
            Error(format!(
                "{value} {} has no level in {}: a level is of a magnitude",
                from.text, to.text
            ))
        })
}

/// `value` in `from` where a figure on an axis in `to` draws it: converted
/// as `convert` converts it, and else a ratio's value, of a unit written as
/// a ratio of like units, onto an axis in `dB`, or back, at the power degree
/// of what it is a ratio of as written, 20 log10 of `V/V` and 10 log10 of
/// `W/W`, as a measurement type's plot of a gain in dB, which the type
/// computes itself, draws it (docs/measurement_types.md). Only figures draw
/// so, and read a unit's text so: a spec's value in dB and a linear value
/// share no conversion (`convert`).
pub fn plotted(value: f64, from: &str, to: &str) -> Result<f64, Error> {
    let (from, to) = (parse(from)?, parse(to)?);
    let registry = registry();
    let conversion = match unit::plan(&from, &to, registry) {
        Ok(conversion) => conversion,
        Err(error) => unit::plotted(&from, &to, registry).ok_or(error)?,
    };
    conversion.apply(value).ok_or_else(|| {
        Error(format!(
            "{value} {} has no level in {}: a level is of a magnitude",
            from.text, to.text
        ))
    })
}

/// The value of `quantity` in `unit`; an error where it lacks its value or
/// its unit.
pub fn value_in(quantity: &Quantity, unit: &str) -> Result<f64, Error> {
    match (quantity.value, &quantity.unit) {
        (Some(value), Some(from)) => convert(value, from, unit),
        (None, _) => Err(Error("a quantity without its value".to_string())),
        (_, None) => Err(Error("a quantity without its unit".to_string())),
    }
}

/// Whether a value in `a` converts to `b`.
pub fn same_dimension(a: &str, b: &str) -> Result<bool, Error> {
    let (a, b) = (parse(a)?, parse(b)?);
    Ok(unit::plan(&a, &b, registry()).is_ok())
}

/// Ok where `dimension` states a field's dimension and its kind: `any`, or
/// a unit that the registry reads, of any of the four kinds that a field
/// takes (`FieldKind`): linear, as `V/V`; `dB`; a level, as `dBm`; or a
/// compound with a logarithmic part, as `dB/K` or `dBm/Hz`.
pub fn check_dimension(dimension: &str) -> Result<(), Error> {
    if dimension == ANY {
        return Ok(());
    }
    check_unit(dimension)
}

/// Ok where `dimension` may be stated by a field of a measurement type's
/// result: as `check_dimension`, but no level, alone or of a density, as a
/// type gives a figure in its linear unit, which a spec holds to a limit in
/// the level.
pub fn check_result_dimension(dimension: &str) -> Result<(), Error> {
    check_dimension(dimension)?;
    if dimension != ANY && matches!(parse(dimension)?.kind, Kind::Level(_)) {
        return Err(Error(format!(
            "dimension {dimension:?} is a level, and a measurement type gives a figure in its \
             linear unit: state its linear unit's, as \"V/V\" for dB or \"W\" for dBm"
        )));
    }
    Ok(())
}

/// The kind of unit that a field's dimension states, which a quantity in
/// the field is of too (`of_dimension`), and by which the evaluator's
/// arithmetic goes (`evaluator`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum FieldKind {
    /// A linear unit, `degC` alone among them: `V`, `V/V`, `1`.
    Linear,
    /// `dB` alone, a ratio written as its logarithm.
    Decibel,
    /// A level against a reference: `dBm`, `dBV`.
    Level,
    /// A compound with a logarithmic part: a slope, `dB/K`, or a density,
    /// `dBm/Hz` and `dB/Hz`.
    Compound,
}

impl FieldKind {
    pub(crate) fn of(kind: &Kind) -> FieldKind {
        match kind {
            Kind::Linear(_) | Kind::Absolute(_) => FieldKind::Linear,
            Kind::Slope(_) => FieldKind::Compound,
            Kind::Level(_) if kind.per().is_some_and(|per| !per.is_none()) => FieldKind::Compound,
            Kind::Level(_) if kind.level_dimension().is_none() => FieldKind::Decibel,
            Kind::Level(_) => FieldKind::Level,
        }
    }

    /// What a field of this kind takes, as an error says it.
    fn takes(self) -> &'static str {
        match self {
            FieldKind::Linear => "linear units",
            FieldKind::Decibel => "dB alone",
            FieldKind::Level => "levels",
            FieldKind::Compound => "compound units with a logarithmic part",
        }
    }

    /// What a unit of this kind is, as an error says it.
    fn is(self) -> &'static str {
        match self {
            FieldKind::Linear => "a linear unit",
            FieldKind::Decibel => "a ratio in dB",
            FieldKind::Level => "a level",
            FieldKind::Compound => "a compound unit with a logarithmic part",
        }
    }
}

/// Ok where a quantity in `unit` may stand in a field of `dimension`: a
/// unit of the field's kind (`FieldKind`) that converts to it, or any unit
/// where it is `any`. So a field of `V/V` takes `V/V`, `mV/V`, `%` and `1`,
/// not `dB`;
/// one of `dB` takes `dB` alone; one of `dBm` takes `dBm` and `dBW`, not
/// `W`; and one of `dB/K` takes `dB/mK`, not `1/K`. Within its kind a file
/// chooses the unit, and nothing converts between kinds when it is read.
pub fn of_dimension(unit: &str, dimension: &str) -> Result<(), Error> {
    check_dimension(dimension)?;
    if dimension == ANY {
        return check_unit(unit);
    }
    let (unit, of) = (parse(unit)?, parse(dimension)?);
    let refused = |reason: &str| {
        Error(format!(
            "{:?} is no unit of dimension {dimension:?}: {reason}",
            unit.text
        ))
    };
    let (kind, field) = (FieldKind::of(&unit.kind), FieldKind::of(&of.kind));
    if kind != field {
        return Err(refused(&format!(
            "a field of {dimension:?} takes {}, and {:?} is {}",
            field.takes(),
            unit.text,
            kind.is()
        )));
    }
    unit::plan(&unit, &of, registry())
        .map(|_| ())
        .map_err(|Error(reason)| refused(&reason))
}

/// Whether a value in `unit` is a ratio's, which `amplitude_db` and
/// `power_db` convert to dB: a linear unit of no dimension, as `1`, `%`,
/// `V/V`, `F/F` or `(V/V)*(A/A)`.
pub fn is_ratio(unit: &str) -> Result<bool, Error> {
    Ok(unit::Conversion::ratio_to_level(&parse(unit)?, 20.0).is_some())
}

/// The unit of differences of values in `unit`, as margins, spreads and
/// tolerances: the level of a ratio, `dB`, for a level; `K` for `degC`
/// alone; `unit` itself for every other.
pub fn difference_unit(unit: &str) -> Result<String, Error> {
    let unit = parse(unit)?;
    let registry = registry();
    Ok(match unit.kind {
        Kind::Level(_) => registry.ratio_level.clone(),
        Kind::Absolute(index) => registry.dimensions[index]
            .difference
            .clone()
            .expect("an absolute temperature has differences"),
        Kind::Linear(_) | Kind::Slope(_) => unit.text,
    })
}

/// Whether a value of 0 in `unit` is none of the quantity, so that a value's
/// ratio to another means something, as a relative margin: true for linear
/// units, as `V`, `uA`, `%` and `LSB`, and for slopes; false for levels and
/// for `degC`.
pub fn has_true_zero(unit: &str) -> Result<bool, Error> {
    Ok(matches!(
        parse(unit)?.kind,
        Kind::Linear(_) | Kind::Slope(_)
    ))
}

/// What kind of unit `unit` is: `"level"` of a level alone or of a
/// density, as `dB`, `dBm` and `dBm/Hz`; `"slope"` of a difference of
/// levels per unit, as `dB/K`; `"absolute"` of an absolute temperature,
/// `degC` alone; `"linear"` of every other, as `V`, `K`, `V/V` and `LSB`.
/// What arithmetic on a statistic means depends on it, never on a
/// spelling.
pub fn kind(unit: &str) -> Result<&'static str, Error> {
    Ok(match parse(unit)?.kind {
        Kind::Level(_) => "level",
        Kind::Slope(_) => "slope",
        Kind::Absolute(_) => "absolute",
        Kind::Linear(_) => "linear",
    })
}

/// Whether `unit` is a compound with a logarithmic part, a slope, `dB/K`,
/// or a density, `dBm/Hz` and `dB/Hz`, which takes no arithmetic where a
/// level alone, `dB` or `dBm`, takes some: as a field's kind is
/// (`of_dimension`).
pub fn compound_logarithmic(unit: &str) -> Result<bool, Error> {
    Ok(FieldKind::of(&parse(unit)?.kind) == FieldKind::Compound)
}

/// The normative unit of `unit`'s values, the same for every unit of its
/// dimension (`unit::normative`): the unit that the registry names for it,
/// as `W` of `V*A` and of `kg*m^2/s^3`, `A` of `uA`, `K` of `mK`, `1` of
/// `%` and of `mV/V`; else its composition, `V*m` of `V/(%/mm)` and of
/// `(V/V)*V*m`, `1/K` of `ppm/degC`, `V/Hz^(1/2)` of `nV/Hz^(1/2)`. A
/// level's is its
/// linear unit's, `W` of `dBm`; a slope's is over its denominator's,
/// `dB/K` of `dB/mK`; `degC` is its own. `dB`, the level of a ratio whose
/// unit it doesn't say, has none, nor a unit whose composition the grammar's
/// bounds don't hold, as `g^34`: an error.
pub fn normative(unit: &str) -> Result<String, Error> {
    let registry = registry();
    let parsed = parse(unit)?;
    let of = |dimension: &unit::Dimension| {
        unit::normative(dimension, registry).map_err(|reason| Error::unit(unit, &reason))
    };
    let text = match &parsed.kind {
        Kind::Linear(linear) => of(&linear.dimension)?,
        Kind::Absolute(index) => registry.dimensions[*index].unit.clone(),
        Kind::Level(_) => match parsed.kind.level_dimension() {
            Some(dimension) => of(dimension)?,
            None => {
                return Err(Error(format!(
                    "{unit:?} has no normative unit: it is a level of a ratio, which doesn't \
                     say whether the ratio is of amplitudes or of powers"
                )));
            }
        },
        Kind::Slope(per) => {
            let per = of(&per.dimension)?;
            if per.contains(['*', '/']) {
                format!("{}/({per})", registry.ratio_level)
            } else {
                format!("{}/{per}", registry.ratio_level)
            }
        }
    };
    // A dimension that a unit reaches may need more than the grammar's
    // bounds to write, as g^34's V^34*A^34/(Hz^102*m^68).
    check_unit(&text).map_err(|Error(reason)| {
        Error(format!(
            "{unit:?} has no normative unit within the grammar's bounds: {reason}"
        ))
    })?;
    Ok(text)
}

/// Whether `unit` is a level of a ratio that doesn't say which, `dB`: of
/// amplitudes or of powers, so that it has no normative unit
/// (`normative`), where a level of a reference, `dBm`, has its linear
/// unit's, and a unit whose normative spelling passes the grammar's bounds,
/// as `g^34`, is still a dimension's. An error where `unit` isn't one.
pub fn unspecified_ratio_level(unit: &str) -> Result<bool, Error> {
    let parsed = parse(unit)?;
    Ok(matches!(parsed.kind, Kind::Level(_)) && parsed.kind.level_dimension().is_none())
}

/// The product of the units `a` and `b`, as an expression: `a*b`, each in
/// parentheses where it is a quotient; of a level over a unit, a slope or a
/// density, and a linear unit, the level over its denominator over the
/// other, `dB/K` times `s` being `dB/(K/s)`, as a level stands alone or
/// over a unit. An error where the product is no unit, as a level's, or
/// where the expression would read as another unit than the product means
/// (`composed`): `dB/K` times `K`, a difference of levels, isn't `dB/(K/K)`,
/// a slope over a ratio.
pub fn product(a: &str, b: &str) -> Result<String, Error> {
    let (a, b) = (parse(a)?, parse(b)?);
    let slope = |level: &expression::Expr, per: &expression::Expr, of: &Unit, by: &Unit| {
        let text = format!("{level}/({per}/{})", factor(by));
        let expected = of
            .kind
            .per()
            .zip(dimension_of(by))
            .and_then(|(per, by)| per.times(&by, -Rational::ONE));
        composed(
            &text,
            a.text.as_str(),
            "*",
            b.text.as_str(),
            expected.as_ref(),
        )
    };
    match (level_over(&a), level_over(&b)) {
        (Some((level, per)), None) => slope(level, per, &a, &b),
        (None, Some((level, per))) => slope(level, per, &b, &a),
        _ => {
            let text = format!(
                "{}*{}",
                written(&a, matches!(a.expr, expression::Expr::Quotient(..))),
                written(&b, matches!(b.expr, expression::Expr::Quotient(..)))
            );
            check_unit(&text)?;
            Ok(text)
        }
    }
}

/// The quotient of the units `a` and `b`, as an expression, which keeps a
/// ratio as written: `V/V` over `%/mm` is `(V/V)/(%/mm)`, `dB` over `K` the
/// slope `dB/K`, and a level over a unit, a slope or a density, over a
/// linear unit is the level over the product of the two, `dB/K` over `V/m`
/// being `dB/(K*(V/m))`, as a level stands alone or over a unit. An error
/// where the quotient is no unit, as a level's product, or where the
/// expression would read as another unit than the quotient means
/// (`composed`): `dB/(Hz*m)`, a slope, over `%/mm` isn't `dB/((Hz*m)*(%/mm))`,
/// which reads as a density, an absolute level per hertz.
pub fn quotient(a: &str, b: &str) -> Result<String, Error> {
    let (a, b) = (parse(a)?, parse(b)?);
    if let Some((level, per)) = level_over(&a) {
        let text = format!(
            "{level}/({per}*{})",
            written(&b, matches!(b.expr, expression::Expr::Quotient(..)))
        );
        let expected = a
            .kind
            .per()
            .zip(dimension_of(&b))
            .and_then(|(per, by)| per.times(&by, Rational::ONE));
        return composed(&text, &a.text, "/", &b.text, expected.as_ref());
    }
    if let Kind::Level(_) = a.kind {
        // A level alone over a unit: a density or a slope over it.
        let text = format!("{}/{}", a.text, factor(&b));
        let expected = dimension_of(&b);
        let built = parse(&text)?;
        if built.kind.per() != expected.as_ref() {
            return Err(Error(format!(
                "{} over {} has no unit: {text} reads as another",
                a.text, b.text
            )));
        }
        return Ok(text);
    }
    let text = format!(
        "{}/{}",
        written(&a, matches!(a.expr, expression::Expr::Quotient(..))),
        factor(&b)
    );
    check_unit(&text)?;
    Ok(text)
}

/// `text`, built of `a` and `b` by `operator`, where it reads as their
/// product or quotient means of a level over a unit: a difference of
/// levels, a slope, over `per`, the composed denominator; else an error,
/// where the grammar can't express it, as over a density's dimension,
/// which reads as an absolute level, or over none, which cancels.
fn composed(
    text: &str,
    a: &str,
    operator: &str,
    b: &str,
    per: Option<&unit::Dimension>,
) -> Result<String, Error> {
    let built = parse(text)?;
    match (&built.kind, per) {
        (Kind::Slope(linear), Some(per)) if &linear.dimension == per && !per.is_none() => {
            Ok(text.to_string())
        }
        _ => Err(Error(format!(
            "{a}{operator}{b} is a difference of levels per a unit, which no unit \
             writes here: {text} reads as another"
        ))),
    }
}

/// The dimension of a linear unit or of an absolute temperature, as in a
/// compound; None of a level or a slope.
fn dimension_of(unit: &Unit) -> Option<unit::Dimension> {
    match &unit.kind {
        Kind::Linear(linear) => Some(linear.dimension.clone()),
        Kind::Absolute(index) => Some(unit::Dimension::base(*index)),
        Kind::Level(_) | Kind::Slope(_) => None,
    }
}

/// The level of `unit`, a level over a unit, a slope or a density, and its
/// denominator, each as written; None of any other unit.
fn level_over(unit: &Unit) -> Option<(&expression::Expr, &expression::Expr)> {
    if !matches!(unit.kind, Kind::Slope(_) | Kind::Level(_)) {
        return None;
    }
    match unit.expr.ungrouped() {
        expression::Expr::Quotient(level, per) => Some((level, per)),
        _ => None,
    }
}

/// `unit` as a factor, after a solidus: in parentheses where it is a
/// product or a quotient.
fn factor(unit: &Unit) -> String {
    written(
        unit,
        matches!(
            unit.expr,
            expression::Expr::Quotient(..) | expression::Expr::Product(_)
        ),
    )
}

/// The unit of `unit`'s values without the prefix of its leading symbol, as
/// tables write a figure in it and prefix that symbol again to suit the
/// figure: `V` of `mV`, `m^2` of `um^2`, `V/(%/mm)` of `uV/(%/mm)`, a unit
/// without a prefix itself. None where its leading symbol takes no prefix
/// (`LSB`, `%`, `deg`, `1`) or its exponent isn't whole (`m^(1/2)`, whose
/// prefix the exponent would take a root of), or it is a level, a slope, an absolute
/// temperature or of no dimension (`V/V`, `mV/V`), on which a prefix would read
/// as another unit, as `mdBm` or `mV/V` of `V/V`, so that a table writes
/// those as recorded. The leading symbol is the expression's first, alone,
/// under an exponent, first in a product or of a quotient's numerator,
/// never in parentheses.
pub fn unprefixed(unit: &str) -> Result<Option<String>, Error> {
    let parsed = parse(unit)?;
    match &parsed.kind {
        Kind::Linear(linear) if !linear.dimension.is_none() => {}
        _ => return Ok(None),
    }
    let mut expr = parsed.expr;
    let Some((atom, exponent)) = leading(&mut expr) else {
        return Ok(None);
    };
    if !exponent.is_integer() || !registry().takes_prefixes(&atom.symbol) {
        return Ok(None);
    }
    atom.prefix = None;
    let text = expr.to_string();
    check_unit(&text)?;
    Ok(Some(text))
}

/// The leading symbol of `expr` (`unprefixed`), and the exponent that
/// applies to it.
fn leading(expr: &mut expression::Expr) -> Option<(&mut expression::Atom, Rational)> {
    match expr {
        expression::Expr::Atom(atom) => Some((atom, Rational::ONE)),
        expression::Expr::Power(base, exponent) => match base.as_mut() {
            expression::Expr::Atom(atom) => Some((atom, *exponent)),
            _ => None,
        },
        expression::Expr::Product(factors) => match factors.first_mut()? {
            expression::Expr::Product(_) | expression::Expr::Quotient(..) => None,
            first => leading(first),
        },
        expression::Expr::Quotient(numerator, _) => leading(numerator),
        expression::Expr::One | expression::Expr::Group(_) => None,
    }
}

/// `value` in `unit` as a table writes it: in `unit` with the engineering
/// prefix on its leading symbol (`unprefixed`) that puts the value in
/// [1, 1000), or [1, 1000^n) where the symbol's whole exponent n is above 1,
/// as 430 um^2 is, converted straight from `unit`. Where the symbol takes no
/// prefix, its exponent isn't whole, the unit is a level, a slope, an
/// absolute temperature or of no dimension, or the prefixed unit doesn't parse,
/// isn't of `unit`'s dimension, or doesn't put the value there, as past the
/// registry's prefixes or bounds, the value and `unit` as they are: 0.5 dBm
/// stays 0.5 dBm, 2 m^(1/2) stays 2 m^(1/2), and 1e308 km stays so.
pub fn with_prefix(value: f64, unit: &str) -> (f64, String) {
    prefixed(value, unit).unwrap_or_else(|| (value, unit.to_string()))
}

fn prefixed(value: f64, unit: &str) -> Option<(f64, String)> {
    if value == 0.0 || !value.is_finite() {
        return None;
    }
    let parsed = parse(unit).ok()?;
    match &parsed.kind {
        Kind::Linear(linear) if !linear.dimension.is_none() => {}
        _ => return None,
    }
    let registry = registry();
    let mut expr = parsed.expr.clone();
    let (atom, exponent) = leading(&mut expr)?;
    if !exponent.is_integer() || !registry.takes_prefixes(&atom.symbol) {
        return None;
    }
    let power = i32::try_from(exponent.num()).ok()?;
    let current = atom.prefix.as_ref().map_or(0, |prefix| prefix.exponent);
    let written = |prefix: Option<expression::Prefix>| {
        let mut expr = parsed.expr.clone();
        let (atom, _) = leading(&mut expr)?;
        atom.prefix = prefix;
        Some(expr.to_string())
    };
    // The value's decades in the unit without the prefix, which no
    // conversion computes, so that none overflows.
    let decades = value.abs().log10() + f64::from(current) * f64::from(power);
    let step = f64::from(3 * power);
    let first = 3 * (decades / step).floor() as i32;
    let top = 1000f64.powi(power);
    // The nearest multiple of 3, and those either side of it, where the
    // logarithm rounds across a decade.
    for exponent in [first, first - 3, first + 3] {
        let prefix = match exponent {
            0 => None,
            _ => match registry.prefix(exponent) {
                Some(prefix) => Some(prefix.clone()),
                None => continue,
            },
        };
        let text = written(prefix)?;
        let Ok(candidate) = parse(&text) else {
            continue;
        };
        if unit::plan(&parsed, &candidate, registry).is_err() {
            continue;
        }
        let Ok(shown) = convert(value, unit, &text) else {
            continue;
        };
        if shown.is_normal() && (1.0..top).contains(&shown.abs()) {
            return Some((shown, text));
        }
    }
    None
}

/// `unit` to the power `exponent`, as an expression: a symbol's exponent
/// times `exponent`, `V` to 2 being `V^2` and `Hz^(1/2)` to 2 `Hz`, and any
/// other unit in parentheses, `(V/A)^2`; `1` to the power 0, and the unit
/// over 1 to a negative power, `1/V^2`. A symbol of an absolute temperature
/// is a difference under an exponent, as in any compound, and is written as
/// its difference's where the power would leave it alone: `degC^2` to 1/2 is
/// `K`, not `degC`. The result is of the unit's dimension to `exponent`, or an
/// error; an error too for a level, a slope or an absolute temperature, which
/// have no powers, or where the exponent is past the grammar's bounds, as
/// `V^(333/1000)`, whose denominator is above 99.
pub fn power(unit: &str, exponent: Rational) -> Result<String, Error> {
    let parsed = parse(unit)?;
    let Kind::Linear(linear) = &parsed.kind else {
        return Err(Error(format!(
            "{unit:?} is a level, a slope or an absolute temperature, of no power"
        )));
    };
    let expected = linear
        .dimension
        .pow(exponent)
        .ok_or_else(|| Error::unit(unit, "a power past range"))?;
    let expr = parsed.expr.ungrouped();
    let text = if exponent.is_zero() || *expr == expression::Expr::One {
        "1".to_string()
    } else if exponent.num() < 0 {
        quotient("1", &power(unit, -exponent)?)?
    } else {
        let registry = registry();
        // A symbol as written, or an absolute temperature's as its
        // difference's, which it means in a compound.
        let symbol = |base: &expression::Expr| match base {
            expression::Expr::Atom(atom) => match registry.meaning(&atom.symbol) {
                registry::Meaning::Base(index) => registry.dimensions[*index]
                    .difference
                    .clone()
                    .unwrap_or_else(|| base.to_string()),
                _ => base.to_string(),
            },
            _ => base.to_string(),
        };
        let (base, of) = match expr {
            expression::Expr::Atom(_) => (symbol(expr), Rational::ONE),
            expression::Expr::Power(base, of)
                if matches!(base.ungrouped(), expression::Expr::Atom(_)) =>
            {
                (symbol(base.ungrouped()), *of)
            }
            _ => (format!("({expr})"), Rational::ONE),
        };
        let total = of
            .checked_mul(exponent)
            .ok_or_else(|| Error::unit(unit, "a power past range"))?;
        if total == Rational::ONE {
            base
        } else if total.is_integer() {
            format!("{base}^{total}")
        } else {
            format!("{base}^({total})")
        }
    };
    match parse(&text)?.kind {
        Kind::Linear(result) if result.dimension == expected => Ok(text),
        _ => Err(Error(format!(
            "{unit:?} to the power {exponent} would read as {text}, another unit"
        ))),
    }
}

/// The conversion of a value from `from` to `to`, which `convert` applies.
fn conversion(from: &str, to: &str) -> Result<unit::Conversion, Error> {
    unit::plan(&parse(from)?, &parse(to)?, registry())
}

/// `unit` as written, in parentheses where `wrapped`.
fn written(unit: &Unit, wrapped: bool) -> String {
    if wrapped {
        format!("({})", unit.text)
    } else {
        unit.text.clone()
    }
}

/// The power degree of `unit`, a linear unit or an absolute temperature:
/// how a power depends on it. An error for a level or a slope.
pub fn power_degree(unit: &str) -> Result<Rational, Error> {
    let registry = registry();
    let parsed = parse(unit)?;
    let dimension = match parsed.kind {
        Kind::Linear(linear) => linear.dimension,
        Kind::Absolute(index) => unit::Dimension::base(index),
        Kind::Level(_) | Kind::Slope(_) => {
            return Err(Error(format!(
                "{unit:?} is a level or a slope, of no power degree"
            )));
        }
    };
    dimension
        .degree(registry)
        .ok_or_else(|| Error(format!("{unit:?}: a power degree past range")))
}

#[cfg(test)]
#[path = "quantity_tests.rs"]
mod tests;
