// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The units of a limit's bounds (decisions/specs.md, "A band about a
//! target states its kind, ..."), which the spec checker holds a spec to
//! where it knows them, the runner's planning where a target's files fix
//! them, and the expectation core where it makes a limit, so that all three
//! refuse alike and in one wording: a range's upper bound converts into its
//! lower bound's unit within its kind; a band is of a kind that its target
//! takes, its tolerance in a unit that the band takes about it; and a value
//! or a target of a compound unit with a logarithmic part takes no band.

use std::fmt;

/// `within`'s keyword of a band by difference, the target less to the
/// target plus a tolerance in a unit of its differences.
pub const ABSOLUTE: &str = "absolute";

/// `within`'s keyword of a band by difference whose width is a fraction of
/// its target's magnitude.
pub const RELATIVE: &str = "relative";

/// `within`'s keyword of a band by ratio, the target over a factor to the
/// target times it, or of a target in dB or a level, the target less to the
/// target plus a factor in dB.
pub const FACTOR: &str = "factor";

/// A band's kind, by the keyword of `within` that states it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Band {
    Absolute,
    Relative,
    Factor,
}

impl Band {
    /// The keyword of `within` that states it.
    pub fn keyword(self) -> &'static str {
        match self {
            Band::Absolute => ABSOLUTE,
            Band::Relative => RELATIVE,
            Band::Factor => FACTOR,
        }
    }
}

/// Why a limit's units are refused: a unit that the quantities' registry
/// doesn't read, or one of the rules above, in its words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    Unit(quantity::Error),
    Rule(String),
}

impl From<quantity::Error> for Refused {
    fn from(error: quantity::Error) -> Refused {
        Refused::Unit(error)
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Unit(error) => error.fmt(f),
            Refused::Rule(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Refused {}

/// What a band's target is, by its unit, which decides which bands it
/// takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// Of a linear unit, as `V`, `1` or `V/V`: any band.
    Linear,
    /// In dB or a level alone, as `dBm`: a factor alone, in dB.
    Logarithmic,
    /// An absolute temperature, `degC`: an absolute band alone, in a unit
    /// of `K`.
    Temperature,
    /// Of a compound unit with a logarithmic part, a slope, as `dB/K`, or a
    /// density, as `dB/Hz`: none.
    Compound,
}

/// Whether `unit` is a compound unit with a logarithmic part: a slope, as
/// `dB/K` or `dB/%`, or a level over a unit, a density, as `dB/Hz` or
/// `dBm/Hz`; not a level alone, as `dB` or `dBm`, which the unit grammar
/// writes with no `/`, as a level stands alone or over a unit.
pub fn logarithmic_compound(unit: &str) -> Result<bool, quantity::Error> {
    Ok(match quantity::kind(unit)? {
        "slope" => true,
        "level" => unit.contains('/'),
        _ => false,
    })
}

/// What a target in `unit` is.
pub fn target(unit: &str) -> Result<Target, quantity::Error> {
    if logarithmic_compound(unit)? {
        return Ok(Target::Compound);
    }
    Ok(match quantity::kind(unit)? {
        "level" => Target::Logarithmic,
        "absolute" => Target::Temperature,
        _ => Target::Linear,
    })
}

/// Whether a value in `from` converts into `into` within its kind: between
/// linear units of one dimension by their scale, between levels of one
/// dimension, between slopes over units of one dimension and between units
/// of an absolute temperature; never between a level and a linear unit,
/// which a tolerance or a range's bound doesn't cross, nor between densities
/// of dB over different units, `dB/Hz` and `dB/kHz`, which no unit relates.
pub fn converts_within_kind(from: &str, into: &str) -> Result<bool, quantity::Error> {
    Ok(quantity::kind(from)? == quantity::kind(into)? && quantity::same_dimension(from, into)?)
}

/// Refuses a range whose upper bound, in `high_unit`, doesn't convert into
/// its lower bound's unit, `low_unit`, within its kind, as the range is
/// made in it.
pub fn between_units(label: &str, low_unit: &str, high_unit: &str) -> Result<(), Refused> {
    if !converts_within_kind(high_unit, low_unit)? {
        return Err(Refused::Rule(format!(
            "{label}: a range's bounds are in units of one kind that convert into each other, not \
             in {low_unit} and {high_unit}"
        )));
    }
    Ok(())
}

/// Refuses a value in `value_unit`, of `named`, held to a band: one of a
/// compound unit with a logarithmic part, whose unit names no tolerance.
pub fn band_value_unit(named: &str, value_unit: &str) -> Result<(), Refused> {
    if logarithmic_compound(value_unit)? {
        return Err(Refused::Rule(format!(
            "{named}: a value in {value_unit} takes no within, as a unit with a logarithmic part \
             over another names no tolerance: state the ends of its range, between(value, low, \
             high)"
        )));
    }
    Ok(())
}

/// Refuses `band` about a target in `target_unit` where the target doesn't
/// take it: a target in dB or a level takes a factor alone, a temperature
/// in `degC` an absolute band alone, and a compound unit with a
/// logarithmic part none.
pub fn band_target_unit(label: &str, band: Band, target_unit: &str) -> Result<(), Refused> {
    let keyword = band.keyword();
    match (target(target_unit)?, band) {
        (Target::Compound, _) => Err(Refused::Rule(format!(
            "{label}: a target in {target_unit} takes no within, as a unit with a logarithmic part \
             over another names no tolerance: state the ends of its range, between(value, low, \
             high)"
        ))),
        (Target::Logarithmic, Band::Absolute | Band::Relative) => Err(Refused::Rule(format!(
            "{label}: a band about a target in {target_unit} is a factor, with a tolerance in dB, \
             factor = q(\"0.05 dB\"), not {keyword}"
        ))),
        (Target::Temperature, Band::Relative | Band::Factor) => {
            let difference = quantity::difference_unit(target_unit)?;
            Err(Refused::Rule(format!(
                "{label}: a band about a target in {target_unit} is absolute, with a tolerance in \
                 {difference}, absolute = q(\"1 {difference}\"), not {keyword}, as a ratio of \
                 temperatures in {target_unit} depends on where their zero is"
            )))
        }
        _ => Ok(()),
    }
}

/// Refuses `band`'s tolerance in `tolerance_unit` about a target in
/// `target_unit`, of a kind that takes the band (`band_target_unit`), where
/// it isn't in a unit that the band takes there: an absolute tolerance in a
/// unit of the target's differences that converts into it, `K` of `degC`'s;
/// a fraction a number, of dimension `1`; and a factor a number of
/// dimension `1` about a linear target, and in dB about a target in dB or a
/// level.
pub fn band_tolerance_unit(
    label: &str,
    band: Band,
    target_unit: &str,
    tolerance_unit: &str,
) -> Result<(), Refused> {
    let by = tolerance_unit;
    match (band, target(target_unit)?) {
        (Band::Absolute, _) => {
            let difference = quantity::difference_unit(target_unit)?;
            if converts_within_kind(by, &difference)? {
                return Ok(());
            }
            if quantity::unspecified_ratio_level(by)? && !logarithmic_compound(by)? {
                return Err(Refused::Rule(format!(
                    "{label}: a tolerance in {by} bounds a ratio, a factor about a target in dB or \
                     a level, not an absolute band about a target in {target_unit}: hold the value \
                     and its target in dB, not the tolerance in {difference}"
                )));
            }
            Err(Refused::Rule(format!(
                "{label}: an absolute tolerance about a target in {target_unit} is in a unit of \
                 its differences, as {difference}, not in {by}"
            )))
        }
        (Band::Relative, _) => {
            if quantity::of_dimension(by, "1").is_ok() {
                return Ok(());
            }
            Err(Refused::Rule(format!(
                "{label}: a relative tolerance is a fraction of its target's magnitude, a number, \
                 not a value in {by}"
            )))
        }
        (Band::Factor, Target::Logarithmic) => {
            if quantity::unspecified_ratio_level(by)? && !logarithmic_compound(by)? {
                return Ok(());
            }
            Err(Refused::Rule(format!(
                "{label}: a factor about a target in {target_unit} is in dB, factor = q(\"0.05 \
                 dB\"), not in {by}"
            )))
        }
        (Band::Factor, _) => {
            if quantity::of_dimension(by, "1").is_ok() {
                return Ok(());
            }
            Err(Refused::Rule(format!(
                "{label}: a factor about a target in {target_unit} is a number of at least 1, \
                 factor = 1.1, not a value in {by}"
            )))
        }
    }
}

/// `band_target_unit` and, where the tolerance's unit is known,
/// `band_tolerance_unit`.
pub fn band_units(
    label: &str,
    band: Band,
    target_unit: &str,
    tolerance_unit: Option<&str>,
) -> Result<(), Refused> {
    band_target_unit(label, band, target_unit)?;
    match tolerance_unit {
        Some(by) => band_tolerance_unit(label, band, target_unit, by),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "bounds_tests.rs"]
mod tests;
