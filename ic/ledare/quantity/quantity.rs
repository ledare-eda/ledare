//! Quantities and their units (proposals/units.md, "The library";
//! decisions/specs.md, "Quantities and units"): the registry
//! (registry.txtpb, compiled in), the grammar of unit expressions
//! (expression.rs), dimensions, power degrees and conversions of the three
//! kinds (unit.rs), and products and quotients of unit expressions. Python
//! reaches it through `ic.ledare.quantity._quantity`; there is no second
//! implementation.
//!
//! Every function takes units as their expressions, as files write them, and
//! refuses one that the grammar or the registry doesn't read. Two units are
//! of the same dimension where a value converts from one to the other: `V`
//! and `mV`, `V/V` and `dB`, `dBm` and `W`, `mK` and `K`, `dB/K` and
//! `dB/mK`; not `V/V` and `1`, `V/V` and `W/W`, `degC` and `K`, `LSB` and
//! `A`. Every conversion increases with the value, so that a comparison in
//! one unit holds in the other.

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

/// Ok where `dimension` states a field's dimension: `any`, or a unit that
/// is no level, as a level's dimension is stated by its linear unit's.
pub fn check_dimension(dimension: &str) -> Result<(), Error> {
    if dimension == ANY {
        return Ok(());
    }
    match parse(dimension)?.kind {
        Kind::Level(_) => Err(Error(format!(
            "dimension {dimension:?} is a level: state its linear unit's, as \"V/V\" for dB or \
             \"W\" for dBm"
        ))),
        _ => Ok(()),
    }
}

/// Ok where a quantity in `unit` may stand in a field of `dimension`: a
/// unit of `dimension`, which is no level, or any unit where it is `any`.
pub fn of_dimension(unit: &str, dimension: &str) -> Result<(), Error> {
    check_dimension(dimension)?;
    if dimension == ANY {
        return check_unit(unit);
    }
    let (unit, of) = (parse(unit)?, parse(dimension)?);
    unit::plan(&unit, &of, registry())
        .map(|_| ())
        .map_err(|Error(reason)| {
            Error(format!(
                "{:?} is no unit of dimension {dimension:?}: {reason}",
                unit.text
            ))
        })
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

/// The normative unit of `unit`'s values, the same for every unit of its
/// dimension (`unit::normative`): the unit that the registry names for it,
/// as `W` of `V*A` and of `kg*m^2/s^3`, `A` of `uA`, `1` of `%`, `K` of
/// `mK`; else its composition, `V/V` of `mV/V`, `V*m` of `V/(%/mm)`,
/// `1/K` of `ppm/degC`, `V/Hz^(1/2)` of `nV/Hz^(1/2)`. A level's is its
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
                    "{unit:?} has no normative unit: it is a level of a ratio, whose unit \
                     says which, as V/V or W/W"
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

/// The product of the units `a` and `b`, as an expression: `a*b`, each in
/// parentheses where it is a quotient. An error where the product is no
/// unit, as a level's.
pub fn product(a: &str, b: &str) -> Result<String, Error> {
    let (a, b) = (parse(a)?, parse(b)?);
    let text = format!(
        "{}*{}",
        written(&a, matches!(a.expr, expression::Expr::Quotient(..))),
        written(&b, matches!(b.expr, expression::Expr::Quotient(..)))
    );
    check_unit(&text)?;
    Ok(text)
}

/// The quotient of the units `a` and `b`, as an expression, which keeps a
/// ratio as written: `V/V` over `%/mm` is `(V/V)/(%/mm)`, `dB` over `K` the
/// slope `dB/K`. An error where the quotient is no unit, as a level's
/// product.
pub fn quotient(a: &str, b: &str) -> Result<String, Error> {
    let (a, b) = (parse(a)?, parse(b)?);
    let text = format!(
        "{}/{}",
        written(&a, matches!(a.expr, expression::Expr::Quotient(..))),
        written(
            &b,
            matches!(
                b.expr,
                expression::Expr::Quotient(..) | expression::Expr::Product(_)
            )
        )
    );
    check_unit(&text)?;
    Ok(text)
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
